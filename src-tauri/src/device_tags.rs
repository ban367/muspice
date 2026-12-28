//! デバイスの側で変えられたタグを見つける処理（ADR-195）
//!
//! 同期は、ライブラリ → デバイスの一方向で、デバイスの側の変更は見ない（`device_sync`）。DAP・車載機器・
//! ほかのアプリで、デバイスの曲のタグを直した時に、その値をライブラリへ反映できるように、同期の前に、
//! コピー済みの曲のタグをライブラリのファイルと比べる。反映（ライブラリのファイルへの書き込み）は、
//! 利用者が選んだ曲だけを、`commands::device_tags`が行う。
//!
//! - 読むのは、**コピーした後に変わったファイルだけ**（管理ファイルに記録した、デバイス上のサイズと
//!   更新日時で見分ける）。数千曲のカードで、開くたびに全曲を読まないため
//! - ライブラリの側だけが変わった曲は、違いとして出さない（同期でデバイスへ送る、いつもの差分のため）
//! - 記録のない曲（前の版でコピーした曲など）は、ライブラリの側が変わっていない時だけ、読んで比べる。
//!   同じだった曲は、更新日時を記録して、次からは読まない

use crate::device_manifest::{Manifest, ManifestFile, to_device_path};
use crate::device_sync::{SourceFile, SyncPlan, is_source_unchanged, path_key};
use crate::library::modified_at_of;
use crate::library_folder::is_same_modified_at;
use crate::metadata::{
    RatingDifference, TagDifferences, TagValueDifference, compare_tags, read_comparable_tags,
};
use crate::repository::TransferTrack;
use serde::Serialize;
use specta::Type;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// ライブラリとデバイスで、タグが違う曲
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTagDifference {
    pub track_id: String,
    /// ライブラリの側の値（一覧に出す）
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// デバイス上の場所（デバイスのフォルダからの相対パス）
    pub device_path: String,
    /// 値の違う項目（画面に出す順）
    pub fields: Vec<TagValueDifference>,
    pub rating: Option<RatingDifference>,
    /// ライブラリの側のファイルも、コピーした後に変わっているか
    pub library_changed: bool,
    /// 反映しない時、この同期で、デバイスの側の変更がなくなるか（ライブラリの曲で上書きするか、曲を消す）
    pub lost_by_sync: bool,
}

/// デバイスの曲のタグを調べた結果
#[derive(Debug, Clone, Default, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTagScan {
    /// タグが違う曲（ライブラリのアルバムの曲順）
    pub differences: Vec<DeviceTagDifference>,
    /// タグを読めず、比べられなかった曲数
    pub unreadable_count: u32,
    /// 途中で中止された（`differences`は、中止するまでに見つけた分）
    pub cancelled: bool,
}

/// ファイルのサイズと更新日時（通常のファイルでなければNone。リンクはたどらない）
fn device_file_state(path: &Path) -> Option<SourceFile> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| file_state(&metadata))
}

/// ライブラリのファイルのサイズと更新日時（見つからなければNone）
pub fn library_file_state(path: &Path) -> Option<SourceFile> {
    fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| file_state(&metadata))
}

fn file_state(metadata: &fs::Metadata) -> SourceFile {
    SourceFile {
        size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        modified_at: modified_at_of(metadata),
    }
}

/// 管理ファイルに記録した曲の、デバイス上のファイル（なければNone）
///
/// 途中のフォルダがリンクで、デバイスのフォルダの外を指す場合も、ないものとして扱う（外のファイルの
/// タグを、デバイスの曲のものとして読まない）。
pub fn find_device_file(root: &Path, entry: &ManifestFile) -> Option<(PathBuf, SourceFile)> {
    let path = to_device_path(root, &entry.path);
    let state = device_file_state(&path)?;
    let is_inside = || -> io::Result<bool> {
        let parent = path.parent().unwrap_or(root);
        Ok(parent.canonicalize()?.starts_with(root.canonicalize()?))
    };
    is_inside().ok()?.then_some((path, state))
}

/// デバイス上のファイルが、コピーした後に変わったか
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceChange {
    Unchanged,
    Changed,
    /// 更新日時の記録がなく、サイズは同じ（読まないと分からない）
    Unknown,
}

fn device_change(entry: &ManifestFile, state: SourceFile) -> DeviceChange {
    if state.size != entry.device_size() {
        return DeviceChange::Changed;
    }
    match (entry.device_modified_at, state.modified_at) {
        (Some(recorded), Some(current)) if is_same_modified_at(recorded, current) => {
            DeviceChange::Unchanged
        }
        (Some(_), Some(_)) => DeviceChange::Changed,
        _ => DeviceChange::Unknown,
    }
}

/// タグを読んで比べる曲
struct Candidate<'a> {
    track: &'a TransferTrack,
    /// 管理ファイルでの位置
    entry_index: usize,
    device_path: PathBuf,
    device_state: SourceFile,
    library_changed: bool,
}

/// 曲ごとの、管理ファイルの記録（同じ曲の記録が重なっている場合は、最初の1件。`plan_sync`と同じ）
pub fn entries_by_track(manifest: &Manifest) -> HashMap<String, usize> {
    let mut entries = HashMap::new();
    for (index, entry) in manifest.files.iter().enumerate() {
        entries.entry(entry.track_id.clone()).or_insert(index);
    }
    entries
}

/// タグを読んで比べる曲を選ぶ（ファイルの中身は読まない。ライブラリのアルバムの曲順）
fn find_candidates<'a>(
    root: &Path,
    manifest: &Manifest,
    tracks: &'a [TransferTrack],
    cancel: &AtomicBool,
) -> Vec<Candidate<'a>> {
    let entries = entries_by_track(manifest);
    tracks
        .iter()
        .take_while(|_| !cancel.load(Ordering::SeqCst))
        .filter_map(|track| {
            let entry_index = *entries.get(&track.id)?;
            let entry = &manifest.files[entry_index];
            // 変わっていない曲が多いため、先に、サイズと更新日時だけで外す
            let state = device_file_state(&to_device_path(root, &entry.path))?;
            let change = device_change(entry, state);
            if change == DeviceChange::Unchanged {
                return None;
            }
            // ライブラリのファイルが見つからない曲は、反映する先がない
            let library = library_file_state(Path::new(&track.file_path))?;
            let library_changed = !is_source_unchanged(entry, &library);
            if change == DeviceChange::Unknown && library_changed {
                // デバイスの側が変わった手がかりがない: ライブラリの側の変更として、同期で送る
                return None;
            }
            let (device_path, device_state) = find_device_file(root, entry)?;
            Some(Candidate {
                track,
                entry_index,
                device_path,
                device_state,
                library_changed,
            })
        })
        .collect()
}

/// デバイスの側のタグが、ライブラリと違う曲を調べる
///
/// 読んで同じだった曲は、`manifest`に更新日時を記録する（次からは読まない）。
///
/// - `tracks`: ライブラリの曲（同期する対象から外れた曲も含む。消す前に、変更を反映できるように）
/// - `plan`: この同期で行う処理（反映しない時に、デバイスの側の変更がなくなるかを決める）
/// - `cancel`: trueにすると、次の曲の前で中止する
/// - `on_progress`: 済んだ曲数と、調べる曲数
///
/// @returns 調べた結果と、`manifest`を変えたか
pub fn scan_device_tags(
    root: &Path,
    manifest: &mut Manifest,
    tracks: &[TransferTrack],
    plan: &SyncPlan,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(u32, u32),
) -> (DeviceTagScan, bool) {
    let mut scan = DeviceTagScan::default();
    let mut learned = false;
    let lost_paths: HashSet<String> = plan
        .to_copy
        .iter()
        .map(|op| path_key(&op.dest))
        .chain(plan.deleted_files().map(|entry| path_key(&entry.path)))
        .collect();

    let candidates = find_candidates(root, manifest, tracks, cancel);
    let total = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
    for (current, candidate) in (0u32..).zip(&candidates) {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        on_progress(current, total);
        let track = candidate.track;
        let differences = read_comparable_tags(Path::new(&track.file_path)).and_then(|library| {
            Ok(compare_tags(
                &library,
                &read_comparable_tags(&candidate.device_path)?,
            ))
        });
        let entry = &mut manifest.files[candidate.entry_index];
        match differences {
            Ok(differences) if differences.is_empty() => {
                // サイズが違う曲は、同期でコピーし直すため、記録しない
                if candidate.device_state.size == entry.device_size()
                    && candidate.device_state.modified_at.is_some()
                {
                    entry.device_modified_at = candidate.device_state.modified_at;
                    learned = true;
                }
            }
            Ok(TagDifferences { fields, rating }) => {
                scan.differences.push(DeviceTagDifference {
                    track_id: track.id.clone(),
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    lost_by_sync: lost_paths.contains(&path_key(&entry.path)),
                    device_path: entry.path.clone(),
                    fields,
                    rating,
                    library_changed: candidate.library_changed,
                });
            }
            Err(e) => {
                log::warn!(
                    "Failed to compare the tags with the device file {}: {}",
                    entry.path,
                    e
                );
                scan.unreadable_count += 1;
            }
        }
    }
    scan.cancelled = cancel.load(Ordering::SeqCst);
    if !scan.cancelled {
        on_progress(total, total);
    }
    (scan, learned)
}

/// デバイスのタグを反映した曲の記録を、コピーし直さなくてよい形にする
///
/// タグが同じになったため、音声ごとコピーし直さず、今のデバイス上のファイルをそのまま使う。
/// `library_before`は、反映する前のライブラリのファイル。コピーした後にライブラリの側も変わっていた
/// 曲は、タグ以外（画像・音声）も違うかもしれないため、変えない（同期でコピーし直す）。
///
/// @returns 記録を変えたか
pub fn accept_device_copy(
    entry: &mut ManifestFile,
    library_before: SourceFile,
    library_after: SourceFile,
    device: SourceFile,
) -> bool {
    if !is_source_unchanged(entry, &library_before) {
        return false;
    }
    entry.size = library_after.size;
    entry.modified_at = library_after.modified_at;
    entry.device_size = (device.size != library_after.size).then_some(device.size);
    entry.device_modified_at = device.modified_at;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> ManifestFile {
        ManifestFile {
            path: "Music/a.mp3".to_string(),
            track_id: "t1".to_string(),
            size: 100,
            modified_at: Some(1_000),
            device_size: None,
            transcode: None,
            device_modified_at: Some(50_000),
        }
    }

    fn state(size: i64, modified_at: i64) -> SourceFile {
        SourceFile {
            size,
            modified_at: Some(modified_at),
        }
    }

    /// デバイスの側の変更は、サイズと更新日時で見分ける（FAT系の精度と夏時間のずれは、変更としない）
    #[test]
    fn test_device_change_uses_the_recorded_size_and_time() {
        assert_eq!(
            device_change(&entry(), state(100, 50_002)),
            DeviceChange::Unchanged
        );
        assert_eq!(
            device_change(&entry(), state(100, 53_600)),
            DeviceChange::Unchanged
        );
        assert_eq!(
            device_change(&entry(), state(100, 50_100)),
            DeviceChange::Changed
        );
        assert_eq!(
            device_change(&entry(), state(101, 50_000)),
            DeviceChange::Changed
        );
        let unrecorded = ManifestFile {
            device_modified_at: None,
            ..entry()
        };
        assert_eq!(
            device_change(&unrecorded, state(100, 50_000)),
            DeviceChange::Unknown
        );
    }

    /// ライブラリの側も変わっていた曲は、コピーし直すため、記録を変えない
    #[test]
    fn test_accepting_the_device_copy_requires_an_unchanged_library_file() {
        let mut recorded = entry();
        assert!(!accept_device_copy(
            &mut recorded,
            state(100, 2_000),
            state(120, 3_000),
            state(110, 60_000)
        ));
        assert_eq!(recorded, entry());

        assert!(accept_device_copy(
            &mut recorded,
            state(100, 1_000),
            state(120, 3_000),
            state(110, 60_000)
        ));
        assert_eq!((recorded.size, recorded.modified_at), (120, Some(3_000)));
        assert_eq!(recorded.device_size(), 110);
        assert_eq!(recorded.device_modified_at, Some(60_000));
    }
}
