//! デバイスの側で変えられたタグを調べて、選んだ曲だけをライブラリへ反映するコマンド（ADR-195）
//!
//! 同期の確認の画面（`DeviceSyncDialog`）が、差分の計算（`plan_device_sync`）の後に`scan_device_tags`を、
//! 同期（`run_device_sync`）の前に`import_device_tags`を呼ぶ。どちらも、同期と同時には実行しない
//! （`DeviceSyncState`。中止も`cancel_device_sync`で行う）。

use super::devices::{connected_manifest, prepare_sync, validate_device_id};
use super::import::create_track_from_file;
use super::metadata_cmd::{recorded_edit, validate_metadata_input};
use super::organize::{KeepOrganizedResult, keep_music_folder_organized};
use super::run_blocking;
use crate::device::DeviceSyncState;
use crate::device_manifest::{Manifest, write_manifest};
use crate::device_tags::{
    DeviceTagScan, accept_device_copy, entries_by_track, find_device_file, library_file_state,
};
use crate::error::{AppError, AppResult};
use crate::events::DeviceTagProgress;
use crate::library::to_count;
use crate::metadata::{compare_tags, copy_tag_differences, read_comparable_tags};
use crate::quit_guard::{self, Work};
use crate::state::AppState;
use crate::tag_history::{TagHistory, TagWriteKind, TagWriteRecorder};
use crate::validation::validate_track_id;
use serde::Serialize;
use specta::Type;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

/// 進捗を送る間隔（曲ごとに送ると、数千曲でイベントが多すぎる）
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// デバイスのタグを、ライブラリへ反映した結果
#[derive(Debug, Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTagImportResult {
    /// ライブラリのファイルへ反映した曲数
    pub imported_count: u32,
    /// そのうち、評価を反映した曲数（評価は「元に戻す」の対象にならない。ADR-178）
    pub rating_count: u32,
    /// 反映できなかった曲数と、その理由（`場所: 理由`）
    pub failed_count: u32,
    pub errors: Vec<String>,
    /// タグの書き込みを元に戻すためのID（`undo_tag_write`に渡す。記録がなければnull。ADR-178）
    pub undo_id: Option<String>,
    /// 音楽フォルダの曲を、書式どおりの場所へ移し直した結果（移し直さない場合はnull。ADR-071）
    pub organized: Option<KeepOrganizedResult>,
    /// 途中で中止された（それまでの曲は、反映したまま）
    pub cancelled: bool,
    #[serde(skip)]
    pub imported_track_ids: Vec<String>,
}

/// 進捗のイベントを、間隔を空けて送る関数を作る
fn progress_sender(app: &AppHandle, device_id: &str) -> impl FnMut(u32, u32) {
    let app = app.clone();
    let device_id = device_id.to_string();
    let mut last_sent: Option<Instant> = None;
    move |current, total| {
        let is_due = last_sent.is_none_or(|sent| sent.elapsed() >= PROGRESS_INTERVAL);
        if !is_due && current < total {
            return;
        }
        last_sent = Some(Instant::now());
        let event = DeviceTagProgress {
            device_id: device_id.clone(),
            current,
            total,
        };
        if let Err(e) = event.emit(&app) {
            log::warn!("Failed to emit the device tag progress event: {}", e);
        }
    }
}

fn sync_running() -> AppError {
    AppError::Busy(crate::error::reason::OTHER_SYNC_RUNNING.to_string())
}

/// デバイスの側で変えられて、ライブラリと違うタグを持つ曲を調べる（ライブラリは変えない）
///
/// コピーした後に変わったデバイスのファイルだけを読む。読んで同じだった曲は、次から読まないように、
/// デバイスの管理ファイルに記録する。`DeviceTagProgress`を送り、`cancel_device_sync`で中止できる。
/// デバイスが接続されていない場合は`NOT_FOUND`、同期などの実行中は`BUSY`。
#[tauri::command]
pub async fn scan_device_tags(
    device_id: String,
    app_handle: AppHandle,
) -> AppResult<DeviceTagScan> {
    validate_device_id(&device_id)?;

    run_blocking(move || {
        let sync_state = app_handle.state::<DeviceSyncState>();
        let _running = sync_state.begin().ok_or_else(sync_running)?;
        let state = app_handle.state::<AppState>();
        scan(
            state.inner(),
            &device_id,
            sync_state.cancel_flag(),
            &mut progress_sender(&app_handle, &device_id),
        )
    })
    .await
}

/// `scan_device_tags`の本体（同期処理）
fn scan(
    state: &AppState,
    device_id: &str,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(u32, u32),
) -> AppResult<DeviceTagScan> {
    let prepared = prepare_sync(state, device_id)?;
    let tracks = state.with_db(|db| crate::repository::find_transfer_tracks(db))?;
    let mut manifest = prepared.manifest;
    let (scan, learned) = crate::device_tags::scan_device_tags(
        &prepared.root,
        &mut manifest,
        &tracks,
        &prepared.plan,
        cancel,
        on_progress,
    );
    if learned {
        save_manifest(&prepared.root, &manifest);
    }
    log::info!(
        "Compared the tags with the device: {} differences={}, unreadable={}, cancelled={}",
        prepared.device.path,
        scan.differences.len(),
        scan.unreadable_count,
        scan.cancelled
    );
    Ok(scan)
}

/// 管理ファイルを保存する（失敗しても続ける。次に、もう一度読むか、コピーし直すだけ）
fn save_manifest(root: &Path, manifest: &Manifest) {
    if let Err(e) = write_manifest(root, manifest) {
        log::warn!("Failed to save the device manifest: {}", e);
    }
}

/// デバイスの側のタグを、選んだ曲のライブラリのファイルへ反映する（音声・画像は変えない）
///
/// 違う項目だけを、デバイスの値にする（デバイスに値のない項目は、取り除く）。反映できなかった曲は、
/// 結果の`errors`へ理由を入れて、残りを続ける。反映した曲は、音声をコピーし直さなくてよいように、
/// 管理ファイルの記録を直す。設定「音楽フォルダを整理された状態に保つ」がオンなら、音楽フォルダの中の
/// 曲を、書式どおりの場所へ移し直す（`organized`）。
///
/// `DeviceTagProgress`を送り、`cancel_device_sync`で中止できる（それまでの曲は、反映したまま）。
/// デバイスが接続されていない場合は`NOT_FOUND`、同期などの実行中は`BUSY`。
#[tauri::command]
pub async fn import_device_tags(
    device_id: String,
    track_ids: Vec<String>,
    app_handle: AppHandle,
) -> AppResult<DeviceTagImportResult> {
    validate_device_id(&device_id)?;
    if track_ids.is_empty() {
        return Err(AppError::Validation(
            "トラックIDが指定されていません".to_string(),
        ));
    }
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    run_blocking(move || {
        let sync_state = app_handle.state::<DeviceSyncState>();
        let _running = sync_state.begin_sync(&device_id).ok_or_else(sync_running)?;
        let _work = quit_guard::begin(&app_handle, Work::TagWrite);
        let state = app_handle.state::<AppState>();
        let history = app_handle.state::<TagHistory>();
        let mut recorder = history.recorder(TagWriteKind::Device);

        let result = import(
            state.inner(),
            &device_id,
            &track_ids,
            &mut recorder,
            sync_state.cancel_flag(),
            &mut progress_sender(&app_handle, &device_id),
        );
        // 途中で失敗しても、ファイルへ書き込んだ曲は戻せるように、先に記録を保存する
        let undo_id = recorder.finish();
        let mut result = result?;
        result.undo_id = undo_id;
        result.organized = keep_music_folder_organized(&app_handle, &result.imported_track_ids);
        Ok(result)
    })
    .await
}

/// `import_device_tags`の本体（同期処理）
fn import(
    state: &AppState,
    device_id: &str,
    track_ids: &[String],
    recorder: &mut TagWriteRecorder,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(u32, u32),
) -> AppResult<DeviceTagImportResult> {
    let device = state.with_db(|db| crate::device::find_device(db, device_id))?;
    let root = Path::new(&device.path);
    let mut manifest = connected_manifest(&device)?;
    let entries = entries_by_track(&manifest);
    let mut result = DeviceTagImportResult::default();
    let mut is_manifest_changed = false;

    let mut seen = HashSet::new();
    let track_ids: Vec<&String> = track_ids.iter().filter(|id| seen.insert(*id)).collect();
    let total = to_count(track_ids.len())?;
    for (current, track_id) in (0u32..).zip(track_ids) {
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            break;
        }
        on_progress(current, total);

        let imported = entries
            .get(track_id)
            .ok_or_else(|| AppError::NotFound("デバイスに、この曲がありません".to_string()))
            .and_then(|&index| import_track(state, root, &mut manifest, index, track_id, recorder));
        match imported {
            Ok(Some(imported)) => {
                result.imported_count += 1;
                result.rating_count += u32::from(imported.has_rating);
                is_manifest_changed |= imported.is_manifest_changed;
                result.imported_track_ids.push(track_id.clone());
            }
            // 調べた後に、同じになっていた
            Ok(None) => {}
            Err(e) => {
                let path =
                    state.with_db(|db| crate::repository::find_file_path_by_track_id(db, track_id));
                result.errors.push(match path {
                    Ok(path) => format!("{}: {}", path, e),
                    Err(_) => e.to_string(),
                });
                result.failed_count += 1;
            }
        }
        recorder.checkpoint();
    }
    if is_manifest_changed {
        save_manifest(root, &manifest);
    }
    log::info!(
        "Imported tags from the device: {} imported={}, failed={}, cancelled={}",
        device.path,
        result.imported_count,
        result.failed_count,
        result.cancelled
    );
    Ok(result)
}

/// 1曲に反映した内容
struct ImportedTrack {
    has_rating: bool,
    is_manifest_changed: bool,
}

/// 1曲のタグを、ライブラリのファイルとデータベースへ反映する（違いがなければNone）
fn import_track(
    state: &AppState,
    root: &Path,
    manifest: &mut Manifest,
    entry_index: usize,
    track_id: &str,
    recorder: &mut TagWriteRecorder,
) -> AppResult<Option<ImportedTrack>> {
    let entry = &mut manifest.files[entry_index];
    let (device_path, device_state) = find_device_file(root, entry)
        .ok_or_else(|| AppError::NotFound("デバイスの曲のファイルが見つかりません".to_string()))?;

    // 同じ曲を書き換えている処理が終わるまで待ってから、読んで、書く
    let _file = state.lock_track_file(track_id);
    let file_path =
        state.with_db(|db| crate::repository::find_file_path_by_track_id(db, track_id))?;
    let path = Path::new(&file_path);
    let not_found = || AppError::NotFound("ファイルが見つかりません".to_string());
    let before = library_file_state(path).ok_or_else(not_found)?;

    let device_tags = read_comparable_tags(&device_path)?;
    let differences = compare_tags(&read_comparable_tags(path)?, &device_tags);
    if differences.is_empty() {
        return Ok(None);
    }
    let edit = copy_tag_differences(path, &device_tags, &differences, validate_metadata_input)?;
    recorder.push(recorded_edit(track_id, path, edit));

    // ファイルを読み直して、データベースに同じ値を記録する（元に戻す時と同じ）
    let track = create_track_from_file(path)?;
    let after = library_file_state(path).ok_or_else(not_found)?;
    state.with_transaction(|tx| {
        crate::repository::update_track_by_file_path(tx, &track, after.modified_at)
    })?;

    // 書いた値を読み直して、同じになった曲だけ、コピーし直さなくてよいことにする
    let is_same = compare_tags(&read_comparable_tags(path)?, &device_tags).is_empty();
    let is_manifest_changed = is_same && accept_device_copy(entry, before, after, device_state);
    Ok(Some(ImportedTrack {
        has_rating: differences.rating.is_some(),
        is_manifest_changed,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::devices::test_fixture::Fixture;
    use super::*;
    use crate::device_manifest::{read_manifest, to_device_path};
    use crate::metadata::{TagField, read_file_tags, update_file_metadata, update_file_rating};
    use crate::models::{Metadata, Track};
    use crate::test_support::playback_fixture;
    use std::fs;
    use std::path::PathBuf;

    const TRACK_1: &str = "00000000-0000-0000-0000-000000000001";
    const TRACK_2: &str = "00000000-0000-0000-0000-000000000002";

    fn metadata(title: &str, number: i32) -> Metadata {
        Metadata {
            title: Some(title.to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            track_number: Some(number),
            comment: Some("comment".to_string()),
            ..Default::default()
        }
    }

    /// タグの付いた音楽ファイルを、ライブラリに置いて登録する
    fn add_tagged_track(fixture: &Fixture, id: &str, title: &str, number: i32) -> PathBuf {
        let path = fixture.library.join(format!("{id}.mp3"));
        fs::copy(playback_fixture("lame.mp3"), &path).unwrap();
        update_file_metadata(&path, &metadata(title, number), true).unwrap();
        let track = Track {
            id: id.to_string(),
            ..create_track_from_file(&path).unwrap()
        };
        fixture
            .state
            .with_db(|db| crate::repository::insert_track(db, &track, None))
            .unwrap();
        path
    }

    fn on_device(fixture: &Fixture, relative_path: &str) -> PathBuf {
        to_device_path(&fixture.device_root, relative_path)
    }

    fn scan_all(fixture: &Fixture, device_id: &str) -> DeviceTagScan {
        scan(
            &fixture.state,
            device_id,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap()
    }

    /// 反映して、結果と、元に戻すためのIDを返す
    fn import_all(
        fixture: &Fixture,
        device_id: &str,
        track_ids: &[&str],
    ) -> (DeviceTagImportResult, Option<String>) {
        let history = TagHistory::new(fixture.library.with_file_name("tag-history"));
        let mut recorder = history.recorder(TagWriteKind::Device);
        let track_ids: Vec<String> = track_ids.iter().map(|id| id.to_string()).collect();
        let result = import(
            &fixture.state,
            device_id,
            &track_ids,
            &mut recorder,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap();
        (result, recorder.finish())
    }

    /// 更新日時を、同期した後（1分後）にする（テストでは、コピーした直後に書き換えるため）
    fn touch_later(path: &Path) {
        let modified = fs::metadata(path).unwrap().modified().unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(modified + Duration::from_secs(60))
            .unwrap();
    }

    fn edit_file(path: &Path, metadata: &Metadata) {
        update_file_metadata(path, metadata, true).unwrap();
        touch_later(path);
    }

    /// デバイスで変えた曲だけが出て、選んだ曲だけが反映され、音声はコピーし直さない
    #[test]
    fn test_selected_tracks_take_the_tags_from_the_device() {
        let fixture = Fixture::new();
        let library_1 = add_tagged_track(&fixture, TRACK_1, "One", 1);
        let library_2 = add_tagged_track(&fixture, TRACK_2, "Two", 2);
        let device_id = fixture.register(true, &[]);
        assert_eq!(fixture.sync(&device_id).copied_count, 2);
        assert_eq!(scan_all(&fixture, &device_id), DeviceTagScan::default());

        let device_1 = on_device(&fixture, "Music/Artist/Album/01 One.mp3");
        let device_2 = on_device(&fixture, "Music/Artist/Album/02 Two.mp3");
        let edited = Metadata {
            title: Some("Uno".to_string()),
            comment: None,
            // 書き足して、ファイルのサイズも変える
            lyrics: Some("words ".repeat(2_000)),
            ..metadata("", 1)
        };
        update_file_rating(&device_1, 8).unwrap();
        edit_file(&device_1, &edited);
        edit_file(&device_2, &metadata("Dos", 2));

        let found = scan_all(&fixture, &device_id);
        assert_eq!(found.differences.len(), 2);
        let first = &found.differences[0];
        assert_eq!(
            (first.track_id.as_str(), first.title.as_deref()),
            (TRACK_1, Some("One"))
        );
        assert_eq!(
            first.fields.iter().map(|f| f.field).collect::<Vec<_>>(),
            [TagField::Title, TagField::Comment, TagField::Lyrics]
        );
        assert_eq!(first.fields[1].device, None);
        assert_eq!(first.rating.map(|r| (r.library, r.device)), Some((0, 8)));
        assert!(!first.library_changed);
        // サイズが変わった曲は、反映しなければ、ライブラリの曲で上書きされる
        assert!(first.lost_by_sync);

        let audio_before = fs::read(&library_2).unwrap();
        let (result, undo_id) = import_all(&fixture, &device_id, &[TRACK_1]);
        assert_eq!(
            (
                result.imported_count,
                result.rating_count,
                result.failed_count
            ),
            (1, 1, 0)
        );
        assert!(undo_id.is_some());
        let tags = read_file_tags(&library_1).unwrap();
        assert_eq!(tags.title.as_deref(), Some("Uno"));
        assert_eq!(tags.comment, None);
        let track = fixture
            .state
            .with_db(|db| crate::repository::find_track_by_id(db, TRACK_1))
            .unwrap();
        assert_eq!((track.title.as_deref(), track.rating), (Some("Uno"), 8));
        // 選ばなかった曲は、変えない
        assert_eq!(fs::read(&library_2).unwrap(), audio_before);

        // 反映した曲は、同じタグになったため、コピーし直さず、名前だけを変える
        let device_bytes = fs::read(&device_1).unwrap();
        let plan = fixture.plan(&device_id);
        assert_eq!(plan.rename_count, 1);
        assert!(
            !plan
                .copy_paths
                .iter()
                .any(|path| path.contains("Uno") || path.contains("One"))
        );
        fixture.sync(&device_id);
        assert_eq!(
            fs::read(on_device(&fixture, "Music/Artist/Album/01 Uno.mp3")).unwrap(),
            device_bytes
        );
        let rest = scan_all(&fixture, &device_id);
        assert!(rest.differences.iter().all(|d| d.track_id != TRACK_1));
    }

    /// ライブラリの側だけが変わった曲は出さず、両方が変わった曲は、印を付けて出す
    #[test]
    fn test_library_edits_are_left_to_the_sync() {
        let fixture = Fixture::new();
        let library_1 = add_tagged_track(&fixture, TRACK_1, "One", 1);
        let library_2 = add_tagged_track(&fixture, TRACK_2, "Two", 2);
        let device_id = fixture.register(true, &[]);
        fixture.sync(&device_id);

        let commented = |title: &str, number, comment: &str| Metadata {
            comment: Some(comment.to_string()),
            ..metadata(title, number)
        };
        edit_file(&library_1, &commented("One", 1, "library"));
        edit_file(&library_2, &commented("Two", 2, "library"));
        edit_file(
            &on_device(&fixture, "Music/Artist/Album/02 Two.mp3"),
            &commented("Two", 2, "device"),
        );

        let found = scan_all(&fixture, &device_id).differences;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].track_id, TRACK_2);
        assert!(found[0].library_changed);
        assert!(found[0].lost_by_sync);

        // 反映しても、ライブラリの側の変更（画像など）を送るため、コピーし直す
        let (result, _) = import_all(&fixture, &device_id, &[TRACK_2]);
        assert_eq!(result.imported_count, 1);
        assert_eq!(fixture.plan(&device_id).copy_count, 2);
        fixture.sync(&device_id);
        assert_eq!(scan_all(&fixture, &device_id), DeviceTagScan::default());
    }

    /// 更新日時の記録のない曲は、読んで比べて、同じなら記録する
    #[test]
    fn test_unrecorded_files_are_read_once() {
        let fixture = Fixture::new();
        let library = add_tagged_track(&fixture, TRACK_1, "One", 1);
        add_tagged_track(&fixture, TRACK_2, "Two", 2);
        let device_id = fixture.register(true, &[]);
        fixture.sync(&device_id);
        let forget = || {
            let mut manifest = read_manifest(&fixture.device_root).unwrap().unwrap();
            for entry in &mut manifest.files {
                entry.device_modified_at = None;
            }
            write_manifest(&fixture.device_root, &manifest).unwrap();
        };
        let recorded_count = || {
            let manifest = read_manifest(&fixture.device_root).unwrap().unwrap();
            manifest
                .files
                .iter()
                .filter(|entry| entry.device_modified_at.is_some())
                .count()
        };

        forget();
        assert_eq!(scan_all(&fixture, &device_id), DeviceTagScan::default());
        assert_eq!(recorded_count(), 2);

        // 記録がなく、ライブラリの側だけが変わったと分かる曲は、違いとして出さない
        forget();
        edit_file(&library, &metadata("Changed", 1));
        assert_eq!(scan_all(&fixture, &device_id), DeviceTagScan::default());
        assert_eq!(recorded_count(), 1);
    }

    /// 保存できない値の曲は、理由を返して、何も変えない。中止は、曲の前で止まる
    #[test]
    fn test_failures_are_reported_and_cancel_stops() {
        let fixture = Fixture::new();
        let library = add_tagged_track(&fixture, TRACK_1, "One", 1);
        let device_id = fixture.register(true, &[]);
        fixture.sync(&device_id);
        let device = on_device(&fixture, "Music/Artist/Album/01 One.mp3");
        edit_file(&device, &metadata(&"x".repeat(300), 1));

        let before = fs::read(&library).unwrap();
        let (result, undo_id) = import_all(&fixture, &device_id, &[TRACK_1, TRACK_2]);
        assert_eq!((result.imported_count, result.failed_count), (0, 2));
        assert_eq!(result.errors.len(), 2);
        assert!(result.errors[0].contains("255文字以内"));
        assert!(undo_id.is_none());
        assert_eq!(fs::read(&library).unwrap(), before);

        let cancelled = scan(
            &fixture.state,
            &device_id,
            &AtomicBool::new(true),
            &mut |_, _| {},
        )
        .unwrap();
        assert!(cancelled.cancelled);
        assert!(cancelled.differences.is_empty());
    }
}
