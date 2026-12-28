//! デバイスへの同期の差分の計算（デバイス上の配置と、コピー・削除・リネームの決定）
//!
//! 同期する曲・プレイリストと、デバイスの管理ファイル（`device_manifest`）を比べて、
//! 同期で行う処理（`SyncPlan`）を決める。ファイルシステムには触れない（デバイス上の
//! ファイルのサイズは、呼び出し側が渡す関数で調べる）。実行は`device_transfer`が行う。
//!
//! - 曲は、デバイスのフォルダの中の`Music`フォルダへ、デバイスごとの配置の書式（ファイルの整理と同じ
//!   書き方。既定は`アルバムアーティスト/アルバム/01 タイトル.拡張子`。ADR-111）でタグから配置する。
//!   一度決めたパスは管理ファイルに記録し、タグ・書式が変わらない限り変えない。プレイリストは
//!   `Playlists`フォルダへ書き出す（ADR-135）
//! - 削除・上書きするのは、管理ファイルに記録のあるファイルだけ。記録のないファイルが
//!   同じ場所にある場合は、別の名前（` (2)`を付ける）にする。ただし同じ場所に同じサイズの
//!   ファイルがある場合は、コピー済みとして扱う（管理ファイルをなくした場合や、ライブラリ内で
//!   ファイルを移動してトラックが登録し直された場合に、同じ曲をコピーし直さない）
//! - 元のファイルが変わったかは、コピーした時点のサイズ・更新日時（管理ファイルの記録）と
//!   比べて判定する
//! - 変換してコピーする曲（ADR-118）は、拡張子を`.m4a`にし、変換の設定（管理ファイルの`transcode`）も
//!   比べる。設定が変わった曲は、コピーし直す。コピーする容量は、ビットレートと長さから見積もる

use crate::device::PlaylistFormat;
use crate::device_manifest::{Manifest, ManifestExtra, ManifestFile, ManifestPlaylist};
use crate::file_organize::Template;
use crate::library_folder::is_dst_shift;
use crate::repository::TransferTrack;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// アーティスト・アルバムのタグがない曲を置くフォルダの名前
///
/// デバイス上のフォルダ名のため、表示の言語によらず固定にする（言語を切り替えても、
/// コピー済みの曲のパスが変わらないようにする）。ファイルの整理（`file_organize`）も同じ名前を使う。
pub(crate) const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub(crate) const UNKNOWN_ALBUM: &str = "Unknown Album";
pub(crate) const UNKNOWN_TITLE: &str = "Unknown Title";

/// 曲を置くフォルダ（デバイスのフォルダの直下。ADR-135）
///
/// 多くの機器（Android・カーオーディオ・DAPなど）が曲を探すフォルダの名前。表示の言語によらず固定にする。
pub const MUSIC_DIR: &str = "Music";

/// プレイリストのファイルを置くフォルダ（デバイスのフォルダの直下。`MUSIC_DIR`と並べる。ADR-135）
pub const PLAYLISTS_DIR: &str = "Playlists";

/// フォルダ名・ファイル名（拡張子を除く）の長さの上限
///
/// FAT32・exFATの上限（255文字）と、パス全体の長さに上限のある機器を考えて短めにする。
/// 連番（` (2)`）・拡張子・コピー中の一時ファイルの接尾辞を足しても255バイトに収まる。
const MAX_COMPONENT_CHARS: usize = 80;
const MAX_COMPONENT_BYTES: usize = 200;

/// FAT32・exFAT・Windowsでファイル名に使えない文字
const FORBIDDEN_CHARS: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Windowsでファイル名に使えない名前（拡張子が付いていても使えない）
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// 曲をAACに変換してコピーする時の設定（ADR-118）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transcode {
    /// AACのビットレート（kbps）
    pub bitrate_kbps: u32,
}

impl Transcode {
    /// 変換後のファイルの拡張子
    pub const EXTENSION: &'static str = "m4a";

    /// 管理ファイルに記録する、変換の設定（`aac-256`など）
    pub fn signature(self) -> String {
        format!("aac-{}", self.bitrate_kbps)
    }

    /// 変換後のファイルのサイズの見積もり（ビットレート×長さに、タグ・アルバムアートの分を足す）
    pub fn estimated_size(self, duration_seconds: Option<i32>, source_size: i64) -> i64 {
        /// タグ・アルバムアート・コンテナの分として足す大きさ
        const OVERHEAD_BYTES: i64 = 256 * 1024;
        match duration_seconds {
            Some(seconds) if seconds > 0 => {
                i64::from(self.bitrate_kbps) * 1000 / 8 * i64::from(seconds) + OVERHEAD_BYTES
            }
            // 長さが分からない曲は、元のサイズで見積もる（多めに見る）
            _ => source_size,
        }
    }
}

/// 同期元のトラックと、元のファイルの今の状態
#[derive(Debug, Clone, PartialEq)]
pub struct SourceTrack {
    pub track: TransferTrack,
    /// 元のファイルが見つからない場合はNone
    pub file: Option<SourceFile>,
    /// AACに変換してコピーするか（`path`の拡張子も`.m4a`にする。ADR-118）
    pub transcode: Option<Transcode>,
    /// デバイス上の配置（デバイスの書式から求めた、デバイスのフォルダからの場所。区切りは`/`。
    /// `track_relative_path`）
    pub path: String,
    /// 曲に添えてコピーするファイル（歌詞ファイル・フォルダの画像。ADR-112）
    pub extras: Vec<SourceExtra>,
}

/// 曲に添えるファイルの種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraKind {
    /// 曲と同じ名前の歌詞ファイル（`.lrc`）。デバイスでも、曲と同じ名前にする
    Lyrics,
    /// フォルダの画像（`cover.jpg`など）。デバイスでは、曲のフォルダに同じ名前で置く
    FolderImage,
}

/// 曲に添えてコピーするファイル
#[derive(Debug, Clone, PartialEq)]
pub struct SourceExtra {
    pub kind: ExtraKind,
    /// 元のファイルのパス
    pub source: String,
    pub file: SourceFile,
}

/// デバイスへコピーする、曲に添えるファイル
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraCopyOp {
    /// 元のファイルのパス
    pub source: String,
    /// コピー先（デバイスのフォルダからの相対パス）
    pub dest: String,
    pub size: i64,
    pub modified_at: Option<i64>,
    /// コピーできた後に空く容量（上書きするファイルの、デバイス上のサイズ）
    pub frees: i64,
}

/// 元のファイルのサイズと更新日時（UNIX時間の秒）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceFile {
    pub size: i64,
    pub modified_at: Option<i64>,
}

/// 同期するプレイリスト（`track_ids`は曲順）
#[derive(Debug, Clone, PartialEq)]
pub struct SourcePlaylist {
    pub id: String,
    pub name: String,
    pub track_ids: Vec<String>,
    /// 書き出す形式（デバイスの設定。拡張子だけが違う。ADR-138）
    pub format: PlaylistFormat,
}

/// デバイスへコピーするファイル
#[derive(Debug, Clone, PartialEq)]
pub struct CopyOp {
    pub track_id: String,
    /// 元のファイルのパス
    pub source: String,
    /// コピー先（デバイスのフォルダからの相対パス）
    pub dest: String,
    /// 元のファイルのサイズと更新日時
    pub size: i64,
    pub modified_at: Option<i64>,
    /// AACに変換してコピーするか（ADR-118）
    pub transcode: Option<Transcode>,
    /// デバイス上のファイルのサイズ（変換する曲は見積もり。変換しない曲は`size`と同じ）
    pub device_size: i64,
    /// コピーできた後に削除する、同じ曲の古いファイル（変換の設定を変えて拡張子が変わった曲。
    /// 変換に失敗した・中止した時に、デバイスに曲が1つもなくならないよう、先に消さない）
    pub replaces: Option<ManifestFile>,
    /// コピーできた後に空く容量（上書きするファイルか、`replaces`の、デバイス上のサイズ）
    pub frees: i64,
}

/// デバイス上で名前を変えるファイル（タグが変わって配置が変わった曲）
#[derive(Debug, Clone, PartialEq)]
pub struct RenameOp {
    /// 今の記録（`path`が変更前のパス）
    pub entry: ManifestFile,
    /// 変更後のパス
    pub to: String,
}

/// デバイスに書き出すプレイリスト
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistOp {
    pub playlist_id: String,
    /// 書き出し先（デバイスのフォルダからの相対パス。`Playlists/プレイリスト名.m3u8`）
    pub path: String,
    /// 曲順どおりの曲
    pub entries: Vec<PlaylistEntry>,
}

/// プレイリストの1曲
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistEntry {
    pub track_id: String,
    /// 長さ（秒）
    pub duration: Option<i32>,
    /// 表示名（`アーティスト - タイトル`）
    pub label: String,
}

/// 同期で行う処理
#[derive(Debug, Default, PartialEq)]
pub struct SyncPlan {
    /// デバイスから削除する曲（対象から外れた曲と、コピーし直して配置が変わる曲の古いファイル）
    pub to_delete: Vec<ManifestFile>,
    /// 削除するファイルの、デバイス上のサイズの合計
    pub delete_bytes: i64,
    /// デバイス上で名前を変える曲
    pub to_rename: Vec<RenameOp>,
    /// コピーする曲（アルバムの曲順）
    pub to_copy: Vec<CopyOp>,
    /// そのまま残す曲
    pub kept: Vec<ManifestFile>,
    /// 書き出すプレイリスト
    pub playlists: Vec<PlaylistOp>,
    /// 削除するプレイリストのファイル
    pub playlists_to_delete: Vec<ManifestPlaylist>,
    /// そのまま残すプレイリストのファイル（対象から外れたが、削除しない設定のもの）
    pub kept_playlists: Vec<ManifestPlaylist>,
    /// 元のファイルが見つからなかった曲数（デバイスにコピー済みなら、そのまま残す）
    pub missing_source_count: u32,
    /// 曲に添えるファイルのうち、コピーするもの・削除するもの・そのまま残すもの（ADR-112）
    pub extras_to_copy: Vec<ExtraCopyOp>,
    pub extras_to_delete: Vec<ManifestExtra>,
    pub kept_extras: Vec<ManifestExtra>,
    /// 削除する、曲に添えたファイルの、デバイス上のサイズの合計
    pub extra_delete_bytes: i64,
}

impl SyncPlan {
    /// コピーするファイルの、デバイス上のサイズの合計（変換する曲は見積もり）
    pub fn copy_bytes(&self) -> i64 {
        self.to_copy.iter().map(|op| op.device_size).sum()
    }

    /// 同期に要る空き容量（同期の途中で、いちばん多く使う時の、今より増える分）
    ///
    /// 削除はコピーより先に行うため、その分は始めに空く。上書き・置き換えでは、新しいファイルを
    /// 別名で書き終えてから古いファイルがなくなるため、その間は両方の分を使う。
    pub fn required_bytes(&self) -> i64 {
        let replaced: i64 = self
            .to_copy
            .iter()
            .filter(|op| op.replaces.is_some())
            .map(|op| op.frees)
            .sum();
        let mut used = replaced - self.delete_bytes - self.extra_delete_bytes;
        let mut peak = 0;
        let copies = self.to_copy.iter().map(|op| (op.device_size, op.frees));
        let extras = self.extras_to_copy.iter().map(|op| (op.size, op.frees));
        for (size, frees) in copies.chain(extras) {
            used += size;
            peak = peak.max(used);
            used -= frees;
        }
        peak
    }

    /// 削除する曲（先に削除する曲と、コピーできた後に削除する古いファイル）
    pub fn deleted_files(&self) -> impl Iterator<Item = &ManifestFile> {
        self.to_delete
            .iter()
            .chain(self.to_copy.iter().filter_map(|op| op.replaces.as_ref()))
    }

    /// コピーする曲のうち、変換する曲数
    pub fn transcode_count(&self) -> usize {
        self.to_copy
            .iter()
            .filter(|op| op.transcode.is_some())
            .count()
    }

    /// コピーする、曲に添えるファイルのサイズの合計
    pub fn extra_copy_bytes(&self) -> i64 {
        self.extras_to_copy.iter().map(|op| op.size).sum()
    }
}

/// 大文字・小文字を区別しないファイルシステム（FAT32・exFAT）で、同じパスかを比べるためのキー
pub fn path_key(path: &str) -> String {
    path.to_lowercase()
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// フォルダ名・ファイル名として使える形にする
///
/// - NFCにそろえる（濁点などを分けた形のままだと、表示できない機器がある）
/// - FAT32・exFAT・Windowsで使えない文字と制御文字を`_`にする
/// - 先頭のドット（隠しファイルになる）と、前後の空白・末尾のドット（Windowsで使えない）を除く
/// - 長すぎる名前を切り詰め、Windowsで使えない名前（`CON`など）には`_`を付ける
pub fn sanitize_component(name: &str) -> String {
    let replaced: String = name
        .nfc()
        .map(|c| {
            if c.is_control() || FORBIDDEN_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let is_trimmed = |c: char| c == '.' || c.is_whitespace();
    let trimmed = replaced.trim_matches(is_trimmed);

    let mut truncated = String::new();
    for c in trimmed.chars().take(MAX_COMPONENT_CHARS) {
        if truncated.len() + c.len_utf8() > MAX_COMPONENT_BYTES {
            break;
        }
        truncated.push(c);
    }
    // 切り詰めた位置が空白・ドットの場合は、末尾に残さない
    let result = truncated.trim_end_matches(is_trimmed);

    if result.is_empty() {
        return "_".to_string();
    }
    let base = result.split('.').next().unwrap_or(result).trim_end();
    if RESERVED_NAMES.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        format!("_{}", result)
    } else {
        result.to_string()
    }
}

/// 元のファイルの拡張子（小文字。英数字以外を含む場合・ない場合はNone）
fn source_extension(file_path: &str) -> Option<String> {
    let extension = Path::new(file_path).extension()?.to_str()?;
    (!extension.is_empty() && extension.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| extension.to_ascii_lowercase())
}

/// 曲のデバイス上の配置（デバイスのフォルダからの場所。区切りは`/`。ADR-111・ADR-135）
///
/// 曲は必ず`Music`フォルダの中に置き、その中の配置を書式で決める。書式は、ファイルの整理と同じ
/// 書き方（値のない項目・ファイル名に使える形の決まりも同じ。`file_organize::Template`）。`/`のない
/// 書式は、`Music`フォルダの直下に置く。拡張子は、元のファイルの拡張子を小文字にしたもの（変換して
/// コピーする曲は`m4a`。ADR-118）。
pub fn track_relative_path(
    track: &TransferTrack,
    template: &Template,
    transcode: Option<Transcode>,
) -> String {
    let extension = match transcode {
        Some(_) => Some(Transcode::EXTENSION.to_string()),
        None => source_extension(&track.file_path),
    };
    let components = template.components_with_extension(
        track,
        Path::new(&track.file_path),
        extension.as_deref(),
    );
    format!("{}/{}", MUSIC_DIR, components.join("/"))
}

/// プレイリストのデバイス上の場所（`Playlists/プレイリスト名.m3u8`。拡張子は形式による。ADR-135・ADR-138）
pub fn playlist_relative_path(name: &str, format: PlaylistFormat) -> String {
    format!(
        "{}/{}.{}",
        PLAYLISTS_DIR,
        sanitize_component(name),
        format.extension()
    )
}

/// パスを、拡張子の前と拡張子（ドットを含む）に分ける
fn split_extension(path: &str) -> (&str, &str) {
    let name_start = path.rfind('/').map_or(0, |i| i + 1);
    match path[name_start..].rfind('.') {
        Some(dot) if dot > 0 => path.split_at(name_start + dot),
        _ => (path, ""),
    }
}

/// `actual`が`desired`と同じか、`desired`に連番（` (2)`など）を付けたものか
///
/// 大文字・小文字の違いは同じとみなす（大文字・小文字を区別しないファイルシステムで、
/// 大文字・小文字だけの変更を別のファイルへのリネームとして扱わないため）。
fn is_same_or_numbered(actual: &str, desired: &str) -> bool {
    let (actual, desired) = (path_key(actual), path_key(desired));
    if actual == desired {
        return true;
    }
    let (stem, extension) = split_extension(&desired);
    actual
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_suffix(extension))
        .and_then(|middle| middle.strip_prefix(" ("))
        .and_then(|middle| middle.strip_suffix(')'))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// 空いているパスを返す（`desired`が空いていなければ、連番を付けたパスを順に試す）
fn unique_path(desired: &str, is_free: impl Fn(&str) -> bool) -> String {
    if is_free(desired) {
        return desired.to_string();
    }
    let (stem, extension) = split_extension(desired);
    let mut number = 2u32;
    loop {
        let candidate = format!("{} ({}){}", stem, number, extension);
        if is_free(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

/// 元のファイルが、コピーした時点から変わっていないか
///
/// サイズが同じで更新日時がちょうど1時間ずれた場合は、夏時間の切り替えによるずれ
/// （ライブラリが外付けドライブのFAT32にある場合など）とみなす。更新日時を取得できない
/// 場合は、サイズだけで判定する。
pub(crate) fn is_source_unchanged(entry: &ManifestFile, file: &SourceFile) -> bool {
    if entry.size != file.size {
        return false;
    }
    match (entry.modified_at, file.modified_at) {
        (Some(recorded), Some(current)) => recorded == current || is_dst_shift(recorded, current),
        _ => true,
    }
}

/// コピー済みのファイルが、今の変換の設定でコピーしたものか（どちらも変換しない場合を含む）
fn is_same_transcode(entry: &ManifestFile, source: &SourceTrack) -> bool {
    entry.transcode == source.transcode.map(Transcode::signature)
}

/// デバイス上のコピーが、そのまま使えるか（元のファイル・変換の設定が変わらず、デバイス上のファイルがある）
fn is_copy_current(
    entry: &ManifestFile,
    source: &SourceTrack,
    file: &SourceFile,
    device_file_size: &impl Fn(&str) -> Option<i64>,
) -> bool {
    is_source_unchanged(entry, file)
        && is_same_transcode(entry, source)
        && device_file_size(&entry.path) == Some(entry.device_size())
}

fn copy_op(source: &SourceTrack, file: &SourceFile, dest: String) -> CopyOp {
    CopyOp {
        track_id: source.track.id.clone(),
        source: source.track.file_path.clone(),
        dest,
        size: file.size,
        modified_at: file.modified_at,
        transcode: source.transcode,
        device_size: source.transcode.map_or(file.size, |transcode| {
            transcode.estimated_size(source.track.duration, file.size)
        }),
        replaces: None,
        frees: 0,
    }
}

/// プレイリストでの曲の表示名（`アーティスト - タイトル`。改行などの制御文字は空白にする）
fn track_label(track: &TransferTrack) -> String {
    let title = non_empty(&track.title)
        .or_else(|| {
            Path::new(&track.file_path)
                .file_stem()
                .and_then(|s| s.to_str())
        })
        .unwrap_or(UNKNOWN_TITLE);
    let label = match non_empty(&track.artist) {
        Some(artist) => format!("{} - {}", artist, title),
        None => title.to_string(),
    };
    label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// 同期する曲・プレイリストとデバイスの管理ファイルを比べて、同期で行う処理を決める
///
/// - `tracks`: 同期する曲（この順にコピーする）
/// - `playlists`: 書き出すプレイリスト
/// - `remove_unselected`: 対象から外れた曲・プレイリストを、デバイスから削除するか
/// - `device_file_size`: デバイス上のファイルのサイズ（相対パスを渡す。なければNone）
pub fn plan_sync(
    tracks: &[SourceTrack],
    playlists: &[SourcePlaylist],
    manifest: &Manifest,
    remove_unselected: bool,
    device_file_size: impl Fn(&str) -> Option<i64>,
) -> SyncPlan {
    let mut plan = SyncPlan::default();
    // 消す・上書きすると空く容量（ファイル以外のものがある場所は、空かない）
    let bytes_on_device = |path: &str| device_file_size(path).unwrap_or(0).max(0);
    let track_index: HashMap<&str, usize> = tracks
        .iter()
        .enumerate()
        .map(|(index, source)| (source.track.id.as_str(), index))
        .collect();

    // 使うことが決まったパス
    let mut claimed: HashSet<String> = HashSet::new();
    // 対象から外れた曲の記録（パスのキー → 管理ファイルでの位置）
    let mut stale: HashMap<String, usize> = HashMap::new();
    // 記録のあるトラック
    let mut recorded: HashSet<&str> = HashSet::new();
    // 新しいパスを決めるトラック: (トラックの位置, 今の記録の位置)
    let mut pending: Vec<(usize, Option<usize>)> = Vec::new();

    // 1. 管理ファイルの記録を、今の対象と比べる
    for (entry_index, entry) in manifest.files.iter().enumerate() {
        let key = path_key(&entry.path);
        // 同じパスの記録が重なっている場合は、最初の1件だけを使う
        if claimed.contains(&key) || stale.contains_key(&key) {
            continue;
        }
        let source = track_index
            .get(entry.track_id.as_str())
            // 同じトラックの記録が重なっている場合、2件目からは対象から外れた曲として扱う
            .filter(|_| recorded.insert(entry.track_id.as_str()))
            .map(|&index| (index, &tracks[index]));
        let Some((index, source)) = source else {
            stale.insert(key, entry_index);
            continue;
        };

        claimed.insert(key);
        let Some(file) = &source.file else {
            // 元のファイルが見つからない（ライブラリのドライブが外れているなど）: デバイス上の
            // コピーはそのまま残す
            plan.kept.push(entry.clone());
            plan.missing_source_count += 1;
            continue;
        };
        if !is_same_or_numbered(&entry.path, &source.path) {
            // タグが変わって配置が変わった（今のパスは、リネーム・削除するまで使ったままにする）
            pending.push((index, Some(entry_index)));
        } else if is_copy_current(entry, source, file, &device_file_size) {
            plan.kept.push(entry.clone());
        } else {
            // 元のファイル・変換の設定が変わったか、デバイス上のファイルがない・壊れている
            plan.to_copy.push(CopyOp {
                frees: bytes_on_device(&entry.path),
                ..copy_op(source, file, entry.path.clone())
            });
        }
    }

    // 2. 記録のないトラックと、配置が変わったトラックのパスを決める
    for (index, source) in tracks.iter().enumerate() {
        if recorded.contains(source.track.id.as_str()) {
            continue;
        }
        if source.file.is_some() {
            pending.push((index, None));
        } else {
            plan.missing_source_count += 1;
        }
    }
    pending.sort_by_key(|&(index, _)| index);

    for (index, entry_index) in pending {
        let source = &tracks[index];
        let Some(file) = &source.file else { continue };
        let desired = source.path.clone();
        let desired_key = path_key(&desired);

        // 同じ場所に同じサイズのファイルがある: コピー済みとして扱う（変換する曲は、変換後のサイズが
        // 分からないため、扱わない）
        if entry_index.is_none()
            && source.transcode.is_none()
            && !claimed.contains(&desired_key)
            && device_file_size(&desired) == Some(file.size)
        {
            stale.remove(&desired_key);
            claimed.insert(desired_key);
            plan.kept.push(ManifestFile {
                path: desired,
                track_id: source.track.id.clone(),
                size: file.size,
                modified_at: file.modified_at,
                device_size: None,
                transcode: None,
                device_modified_at: None,
            });
            continue;
        }

        // 管理外のファイルがある場所は避ける。対象から外れて削除する曲の場所は、削除の後に使う
        let dest = unique_path(&desired, |candidate| {
            let key = path_key(candidate);
            !claimed.contains(&key)
                && (device_file_size(candidate).is_none()
                    || (remove_unselected && stale.contains_key(&key)))
        });
        claimed.insert(path_key(&dest));

        match entry_index.map(|i| &manifest.files[i]) {
            // 変換の設定も同じ時だけ、名前を変える（変換の設定が変わると、拡張子も中身も変わる）
            Some(entry) if is_copy_current(entry, source, file, &device_file_size) => {
                plan.to_rename.push(RenameOp {
                    entry: entry.clone(),
                    to: dest,
                });
            }
            // 変換の設定が変わった: 新しい場所にコピー（変換）できてから、古いファイルを消す
            Some(entry) if !is_same_transcode(entry, source) => {
                let frees = bytes_on_device(&entry.path);
                plan.delete_bytes += frees;
                plan.to_copy.push(CopyOp {
                    replaces: Some(entry.clone()),
                    frees,
                    ..copy_op(source, file, dest)
                });
            }
            Some(entry) => {
                // 元のファイルも変わっている: 古いファイルを消して、新しい場所にコピーする
                plan.delete_bytes += bytes_on_device(&entry.path);
                plan.to_delete.push(entry.clone());
                plan.to_copy.push(copy_op(source, file, dest));
            }
            None => plan.to_copy.push(copy_op(source, file, dest)),
        }
    }
    plan.to_copy
        .sort_by_key(|op| track_index.get(op.track_id.as_str()).copied());

    // 3. 対象から外れた曲を削除する（削除しない設定なら、記録を残す）
    for (entry_index, entry) in manifest.files.iter().enumerate() {
        if stale.get(&path_key(&entry.path)) != Some(&entry_index) {
            continue;
        }
        if remove_unselected {
            plan.delete_bytes += bytes_on_device(&entry.path);
            plan.to_delete.push(entry.clone());
        } else {
            plan.kept.push(entry.clone());
        }
    }

    plan_extras(&mut plan, tracks, &track_index, manifest, &device_file_size);
    plan_playlists(
        &mut plan,
        tracks,
        &track_index,
        playlists,
        manifest,
        remove_unselected,
        device_file_size,
    );
    plan
}

/// 曲に添えるファイルの、デバイス上の場所（曲のデバイス上の場所から決める。置けない場合はNone）
///
/// 歌詞ファイルは、曲と同じ名前（拡張子だけを`.lrc`にする。連番の付いた曲は、連番も同じ）。
/// フォルダの画像は、曲のフォルダに元のファイルと同じ名前で置く（`Music`フォルダ・デバイスのフォルダの
/// 直下の曲には置かない。直下の画像は、どのアルバムの画像か分からないため）。
fn extra_dest(track_path: &str, extra: &SourceExtra) -> Option<String> {
    match extra.kind {
        ExtraKind::Lyrics => {
            let (stem, _) = split_extension(track_path);
            Some(format!(
                "{}.{}",
                stem,
                crate::file_organize::LYRICS_EXTENSION
            ))
        }
        ExtraKind::FolderImage => {
            let (folder, _) = track_path.rsplit_once('/')?;
            if folder.eq_ignore_ascii_case(MUSIC_DIR) {
                return None;
            }
            let name = Path::new(&extra.source).file_name()?.to_str()?;
            Some(format!("{}/{}", folder, sanitize_component(name)))
        }
    }
}

/// 曲に添えるファイル（歌詞ファイル・フォルダの画像）のコピー・削除を決める（ADR-112）
///
/// - 同期する曲の、同期した後の場所（コピー・名前の変更の先と、そのまま残す曲）に合わせて置く。
///   同じ場所になるファイル（同じフォルダの曲の画像）は、曲順で最初の曲のものを使う
/// - 記録があり、元のファイルが同じで変わっておらず、デバイス上にもある: そのまま残す。変わった・
///   デバイス上にない: 同じ場所にコピーし直す
/// - 記録がない: デバイス上になければコピーする。同じサイズのファイルがあれば、コピー済みとして記録する。
///   違うファイルがあれば、置かない（利用者が置いたファイルを上書きしない）
/// - 記録があるが、置く場所でなくなった（曲の場所が変わった・元のファイルがなくなった・コピーしない
///   設定にした）: 削除する。ただし、元のファイルが見つからない曲・対象から外れて残す曲の、歌詞ファイルと
///   同じフォルダの画像は残す（曲と一緒に残す）
fn plan_extras(
    plan: &mut SyncPlan,
    tracks: &[SourceTrack],
    track_index: &HashMap<&str, usize>,
    manifest: &Manifest,
    device_file_size: &impl Fn(&str) -> Option<i64>,
) {
    // 同期した後の、曲の場所（トラックID → 場所）
    let mut final_paths: HashMap<&str, &str> = HashMap::new();
    for op in &plan.to_copy {
        final_paths.insert(op.track_id.as_str(), op.dest.as_str());
    }
    for op in &plan.to_rename {
        final_paths.insert(op.entry.track_id.as_str(), op.to.as_str());
    }
    for entry in &plan.kept {
        final_paths
            .entry(entry.track_id.as_str())
            .or_insert(entry.path.as_str());
    }

    // 元のファイルがない・対象から外れたが、そのまま残す曲（添えたファイルも残す）
    let left_paths: Vec<&str> = plan
        .kept
        .iter()
        .filter(|entry| {
            track_index
                .get(entry.track_id.as_str())
                .is_none_or(|&index| tracks[index].file.is_none())
        })
        .map(|entry| entry.path.as_str())
        .collect();

    // 置く場所（パスのキー → 場所と元のファイル）
    let mut desired: Vec<(String, String, &SourceExtra)> = Vec::new();
    let mut claimed: HashSet<String> = HashSet::new();
    for source in tracks {
        let Some(track_path) = final_paths.get(source.track.id.as_str()) else {
            continue;
        };
        for extra in &source.extras {
            let Some(dest) = extra_dest(track_path, extra) else {
                continue;
            };
            let key = path_key(&dest);
            if claimed.insert(key.clone()) {
                desired.push((key, dest, extra));
            }
        }
    }

    let recorded: HashMap<String, &ManifestExtra> = manifest
        .extras
        .iter()
        .rev()
        .map(|entry| (path_key(&entry.path), entry))
        .collect();

    for (key, dest, extra) in desired {
        match recorded.get(&key) {
            Some(entry)
                if entry.source == extra.source
                    && is_extra_unchanged(entry, &extra.file)
                    && device_file_size(&entry.path) == Some(entry.size) =>
            {
                plan.kept_extras.push((*entry).clone());
            }
            Some(entry) => plan.extras_to_copy.push(ExtraCopyOp {
                frees: device_file_size(&entry.path).unwrap_or(0).max(0),
                ..extra_copy_op(extra, dest)
            }),
            None => match device_file_size(&dest) {
                None => plan.extras_to_copy.push(extra_copy_op(extra, dest)),
                Some(size) if size == extra.file.size => plan.kept_extras.push(ManifestExtra {
                    path: dest,
                    source: extra.source.clone(),
                    size,
                    modified_at: extra.file.modified_at,
                }),
                // 利用者が置いたファイル: 上書きしない
                Some(_) => {}
            },
        }
    }

    for (key, entry) in recorded {
        if claimed.contains(&key) {
            continue;
        }
        if belongs_to_left_track(&entry.path, &left_paths) {
            plan.kept_extras.push(entry.clone());
        } else {
            plan.extra_delete_bytes += device_file_size(&entry.path).unwrap_or(0).max(0);
            plan.extras_to_delete.push(entry.clone());
        }
    }
    // 管理ファイルの順を一定にする（記録の順）
    plan.extras_to_delete.sort_by(|a, b| a.path.cmp(&b.path));
}

/// 曲に添えたファイルが、そのまま残す曲（元のファイルがない・対象から外れた曲）のものか
///
/// 歌詞ファイルは、拡張子を除いた名前が同じ曲。画像は、同じフォルダの曲。
fn belongs_to_left_track(extra_path: &str, left_paths: &[&str]) -> bool {
    let is_lyrics = split_extension(extra_path)
        .1
        .eq_ignore_ascii_case(&format!(".{}", crate::file_organize::LYRICS_EXTENSION));
    if is_lyrics {
        let stem = path_key(split_extension(extra_path).0);
        left_paths
            .iter()
            .any(|path| path_key(split_extension(path).0) == stem)
    } else {
        let folder = extra_path
            .rsplit_once('/')
            .map(|(folder, _)| path_key(folder));
        left_paths
            .iter()
            .any(|path| path.rsplit_once('/').map(|(f, _)| path_key(f)) == folder)
    }
}

/// 曲に添えたファイルの元のファイルが、コピーした時点から変わっていないか（曲と同じ判定）
fn is_extra_unchanged(entry: &ManifestExtra, file: &SourceFile) -> bool {
    entry.size == file.size
        && match (entry.modified_at, file.modified_at) {
            (Some(recorded), Some(current)) => {
                recorded == current || is_dst_shift(recorded, current)
            }
            _ => true,
        }
}

fn extra_copy_op(extra: &SourceExtra, dest: String) -> ExtraCopyOp {
    ExtraCopyOp {
        source: extra.source.clone(),
        dest,
        size: extra.file.size,
        modified_at: extra.file.modified_at,
        frees: 0,
    }
}

/// プレイリストのファイルの書き出し・削除を決める
///
/// 書き出すプレイリストは毎回書き直す。名前を変えたプレイリストは、古いファイルを消して
/// 新しい名前で書き出す。
fn plan_playlists(
    plan: &mut SyncPlan,
    tracks: &[SourceTrack],
    track_index: &HashMap<&str, usize>,
    playlists: &[SourcePlaylist],
    manifest: &Manifest,
    remove_unselected: bool,
    device_file_size: impl Fn(&str) -> Option<i64>,
) {
    let selected: HashMap<&str, &SourcePlaylist> =
        playlists.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut claimed: HashSet<String> = HashSet::new();
    // 削除するファイルのパス（削除の後に、別のプレイリストが使える）
    let mut freed: HashSet<String> = HashSet::new();
    // 今のファイル名を使い続けるプレイリスト
    let mut assigned: HashMap<&str, String> = HashMap::new();

    for entry in &manifest.playlists {
        let key = path_key(&entry.path);
        if claimed.contains(&key) || freed.contains(&key) {
            continue;
        }
        match selected.get(entry.playlist_id.as_str()) {
            Some(playlist)
                if !assigned.contains_key(playlist.id.as_str())
                    && is_same_or_numbered(
                        &entry.path,
                        &playlist_relative_path(&playlist.name, playlist.format),
                    ) =>
            {
                claimed.insert(key);
                assigned.insert(playlist.id.as_str(), entry.path.clone());
            }
            None if !remove_unselected => {
                claimed.insert(key);
                plan.kept_playlists.push(entry.clone());
            }
            // 名前が変わったプレイリストと、対象から外れたプレイリスト
            _ => {
                freed.insert(key);
                plan.playlists_to_delete.push(entry.clone());
            }
        }
    }

    for playlist in playlists {
        let path = assigned.remove(playlist.id.as_str()).unwrap_or_else(|| {
            unique_path(
                &playlist_relative_path(&playlist.name, playlist.format),
                |candidate| {
                    let key = path_key(candidate);
                    !claimed.contains(&key)
                        && (device_file_size(candidate).is_none() || freed.contains(&key))
                },
            )
        });
        claimed.insert(path_key(&path));

        let entries = playlist
            .track_ids
            .iter()
            .filter_map(|track_id| track_index.get(track_id.as_str()))
            .map(|&index| {
                let track = &tracks[index].track;
                PlaylistEntry {
                    track_id: track.id.clone(),
                    duration: track.duration,
                    label: track_label(track),
                }
            })
            .collect();
        plan.playlists.push(PlaylistOp {
            playlist_id: playlist.id.clone(),
            path,
            entries,
        });
    }
}

/// プレイリストのファイル（拡張M3U、UTF-8）の内容を作る
///
/// デバイスにある曲だけを、プレイリストのファイルからの相対パスで書く。プレイリストのファイルは
/// `Playlists`フォルダに置くため、曲のパスは`../Music/アーティスト/...`になる（ADR-135）。
///
/// - `playlist_path`: プレイリストのファイルの、デバイスのフォルダからの相対パス
/// - `track_paths`: デバイスにある曲の、デバイスのフォルダからの相対パス（トラックID → パス）
pub fn build_m3u8(
    playlist_path: &str,
    entries: &[PlaylistEntry],
    track_paths: &HashMap<&str, &str>,
) -> String {
    // プレイリストのファイルのフォルダから、デバイスのフォルダへ戻る分
    let to_root = "../".repeat(playlist_path.matches('/').count());
    let mut content = String::from("#EXTM3U\r\n");
    for entry in entries {
        let Some(path) = track_paths.get(entry.track_id.as_str()) else {
            continue;
        };
        content.push_str(&format!(
            "#EXTINF:{},{}\r\n{}{}\r\n",
            entry.duration.unwrap_or(-1),
            entry.label,
            to_root,
            path
        ));
    }
    content
}

#[cfg(test)]
mod tests;
