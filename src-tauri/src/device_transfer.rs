//! デバイスへの同期の実行（削除・リネーム・コピー・プレイリストの書き出し）
//!
//! `device_sync::plan_sync`が決めた処理を、デバイスのフォルダに対して行う。
//!
//! - 順序は「削除 → リネーム → コピー → 曲に添えるファイル → プレイリスト」（削除で空いた容量と場所を
//!   先に使えるようにする）。曲に添えるファイル（歌詞ファイル・フォルダの画像。ADR-112）は、曲と
//!   一緒に削除し、曲のコピーの後にコピーする
//! - コピーは`std::fs::copy`を使わず、読み書きを自分で行う。macOSの`fs::copy`は拡張属性も
//!   コピーするため、FAT32・exFATでは`._`で始まるファイルができ、機器によっては曲として
//!   表示されてしまう。進捗の通知と、ファイルの途中での中止もできる
//! - コピーは別名（`copy_temp`）に書いてから置き換える（中断しても、壊れたファイルを曲として残さない）
//! - 変換してコピーする曲（ADR-118）は、デバイスの同じフォルダの一時的な名前に変換してから置き換える
//!   （`transcode::convert_file`。タグ・アルバムアートも写す）
//! - ファイル単位の失敗は記録して続ける。デバイスが外れた場合は中止する
//! - 管理ファイルは途中でも保存する（中止・取り外しの後、次の同期で続きから差分になる）。変換した曲は
//!   1曲ごとに保存する（記録のない変換済みの曲は、次の同期で引き継げず、別の名前でもう一度変換する）
//! - コピーしたファイルは、置き換える前にディスクへ書き出す（取り出さずに外した時に、記録だけがあって
//!   中身の欠けた曲を残さない。ADR-149）
//! - 前の同期が異常終了して残った、変換の途中のファイルは、次の同期の始めに消す

use crate::device_manifest::{
    Manifest, ManifestExtra, ManifestFile, ManifestPlaylist, create_temp_file,
    remove_file_if_exists, to_device_path, write_manifest,
};
use crate::device_sync::{CopyOp, ExtraCopyOp, SyncPlan, Transcode, build_m3u8, path_key};
use crate::error::{AppError, AppResult};
use crate::library::modified_at_of;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// コピーの読み書きの単位
const COPY_BUFFER_SIZE: usize = 1024 * 1024;

/// 管理ファイルを保存する間隔（コピーしたファイル数。変換した曲は、1曲ごとに保存する）
const MANIFEST_SAVE_INTERVAL: u32 = 50;

/// 変換の途中のファイルの名前（`.{UUID}.converting.m4a`）の、UUIDの後ろ
const CONVERTING_SUFFIX: &str = ".converting.";

/// Macの一時フォルダに置く、デコードした音声のフォルダ
const DECODE_TEMP_DIR: &str = "muspice-device-sync";

/// Macの一時フォルダに残った、デコードした音声を消すまでの時間（最後に書かれてから）
///
/// 1曲の変換は、これより短い。ほかで実行中の変換（別のMuspice・並行するテスト）のファイルを消さない。
const STALE_DECODE_AGE: Duration = Duration::from_secs(60 * 60);

/// 1つのファイルのコピー中に、進捗を通知する間隔
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);

/// コピーの進捗
#[derive(Debug, Clone, PartialEq)]
pub struct TransferProgress {
    /// コピーが済んだファイル数
    pub current: u32,
    /// コピーするファイルの総数
    pub total: u32,
    /// コピーが済んだバイト数と、コピーするバイト数の合計
    pub bytes_done: i64,
    pub bytes_total: i64,
    /// コピー中のファイル名
    pub current_file: String,
    /// コピー中のファイルを変換しているか（ADR-118）
    pub converting: bool,
}

/// 同期の実行結果
#[derive(Debug, Default, PartialEq)]
pub struct TransferOutcome {
    pub copied_count: u32,
    pub deleted_count: u32,
    pub renamed_count: u32,
    /// コピー・削除した、曲に添えるファイルの数
    pub extra_copied_count: u32,
    pub extra_deleted_count: u32,
    /// 書き出したプレイリスト数
    pub playlist_count: u32,
    /// 失敗したファイルと理由
    pub errors: Vec<String>,
    /// 途中で中止された
    pub cancelled: bool,
}

/// デバイスのフォルダと、実行中の管理ファイルの内容
struct Device<'a> {
    root: &'a Path,
    /// シンボリックリンクを解決したフォルダのパス（フォルダの外を指すパスの検出に使う）
    canonical_root: PathBuf,
    device_id: String,
    version: u32,
    /// コピー済みの曲（パスのキー → 記録）
    files: BTreeMap<String, ManifestFile>,
    /// 書き出し済みのプレイリスト（パスのキー → 記録）
    playlists: BTreeMap<String, ManifestPlaylist>,
    /// コピー済みの、曲に添えるファイル（パスのキー → 記録）
    extras: BTreeMap<String, ManifestExtra>,
}

impl Device<'_> {
    /// デバイスのフォルダの中のパスにする
    ///
    /// 親フォルダがシンボリックリンクなどでデバイスのフォルダの外を指す場合はエラーにする
    /// （管理ファイルの記録をもとに、フォルダの外のファイルを削除・上書きしない）。
    /// `create_parent`なら、親フォルダがなければ作る。
    fn resolve(&self, relative_path: &str, create_parent: bool) -> io::Result<PathBuf> {
        let path = to_device_path(self.root, relative_path);
        if let Some(parent) = path.parent() {
            if create_parent {
                // 作る前に、すでにある所までがフォルダの中かを確かめる（途中のリンクが
                // フォルダの外を指す場合に、リンク先にフォルダを作らない）
                if let Some(existing) = parent.ancestors().find(|dir| dir.exists()) {
                    self.ensure_inside(existing)?;
                }
                fs::create_dir_all(parent)?;
            }
            self.ensure_inside(parent)?;
        }
        Ok(path)
    }

    /// シンボリックリンクを解決したフォルダが、デバイスのフォルダの中か
    fn ensure_inside(&self, dir: &Path) -> io::Result<()> {
        if dir.canonicalize()?.starts_with(&self.canonical_root) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "デバイスのフォルダの外を指すパスです",
            ))
        }
    }

    /// 管理ファイルを保存する
    fn save(&self) -> AppResult<()> {
        let manifest = Manifest {
            version: self.version,
            device_id: self.device_id.clone(),
            files: self.files.values().cloned().collect(),
            playlists: self.playlists.values().cloned().collect(),
            extras: self.extras.values().cloned().collect(),
        };
        write_manifest(self.root, &manifest)
    }

    /// デバイスのフォルダが見つからなくなった（取り外された）場合のエラー
    fn ensure_connected(&self) -> AppResult<()> {
        if self.root.is_dir() {
            Ok(())
        } else {
            Err(AppError::Unavailable(
                crate::error::reason::DEVICE_LOST_DURING_SYNC.to_string(),
            ))
        }
    }

    /// 空になったフォルダを、デバイスのフォルダの手前まで削除する
    ///
    /// OSが作る表示用のファイル（`.DS_Store`など）だけが残るフォルダも、空として消す（ファイルの
    /// 整理と同じ決まり。Finderで開いたことのあるフォルダが、曲をすべて消した後も残らない）。
    fn remove_empty_parents(&self, file: &Path) {
        if let Some(dir) = file.parent() {
            crate::file_organize::remove_empty_folders(dir, self.root);
        }
    }
}

/// ファイルを別名で書いてから置き換える
///
/// 一時ファイルは、呼ぶたびに違う名前（`copy_temp::path_beside`）で、新しく作る（`create_new`。
/// リンクをたどらない）。置き換え（`rename`）も、置き換え先がリンクならリンク自体を置き換える。
/// `write`がfalseを返した（中止された）場合と失敗した場合は、一時ファイルを
/// 消す。置き換えたらtrueを返す。
///
/// 置き換える前に、ディスクへ書き出す（`sync_all`）。管理ファイルはディスクへ書き出してから置き換える
/// ため、曲を書き出さないと、取り出さずに外した時に、記録はあるのに中身の欠けた曲が残りうる
/// （大きさが同じだと、次の同期でも気づけない）。
fn write_atomically(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<bool>,
) -> io::Result<bool> {
    let temp = crate::copy_temp::path_beside(path);
    let result = create_temp_file(&temp).and_then(|mut file| {
        let completed = write(&mut file)?;
        if completed {
            file.flush()?;
            file.sync_all()?;
        }
        Ok(completed)
    });
    match result {
        Ok(true) => fs::rename(&temp, path).map(|()| true),
        other => {
            fs::remove_file(&temp).ok();
            other
        }
    }
}

/// ファイルをコピーする
///
/// 書き込んだバイト数を返す。途中で中止された場合はNone。
/// `on_bytes`には、書き込み済みのバイト数を渡す。
fn copy_file(
    source: &Path,
    dest: &Path,
    buffer: &mut [u8],
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(i64),
) -> io::Result<Option<i64>> {
    let mut reader = fs::File::open(source)?;
    let mut written: i64 = 0;
    let completed = write_atomically(dest, |writer| {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Ok(false);
            }
            let read = reader.read(buffer)?;
            if read == 0 {
                return Ok(true);
            }
            writer.write_all(&buffer[..read])?;
            written += read as i64;
            on_bytes(written);
        }
    })?;
    Ok(completed.then_some(written))
}

/// 進捗の通知に使うファイル名
fn display_name(relative_path: &str) -> String {
    relative_path
        .rsplit('/')
        .next()
        .unwrap_or(relative_path)
        .to_string()
}

/// 同期を実行する
///
/// - `manifest`: 同期を始める前の管理ファイル（`plan`を作ったときのもの）
/// - `cancel`: trueにすると、次のファイルの前（コピー中ならその途中）で中止する
/// - `on_progress`: コピーの進捗
///
/// デバイスが外れた場合と、最後の管理ファイルの保存に失敗した場合はエラーを返す。
pub fn execute_plan(
    root: &Path,
    manifest: Manifest,
    plan: &SyncPlan,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(TransferProgress),
) -> AppResult<TransferOutcome> {
    let canonical_root = root
        .canonicalize()
        .map_err(|e| AppError::Io(format!("デバイスのフォルダにアクセスできません: {}", e)))?;
    let mut device = Device {
        root,
        canonical_root,
        device_id: manifest.device_id,
        version: manifest.version,
        files: BTreeMap::new(),
        playlists: BTreeMap::new(),
        extras: BTreeMap::new(),
    };
    // 今の記録から始めて、済んだ処理を反映していく（同じパスの記録は最初の1件を使う）
    for entry in manifest.files {
        device.files.entry(path_key(&entry.path)).or_insert(entry);
    }
    for entry in manifest.playlists {
        device
            .playlists
            .entry(path_key(&entry.path))
            .or_insert(entry);
    }
    for entry in manifest.extras {
        device.extras.entry(path_key(&entry.path)).or_insert(entry);
    }
    // そのまま残す曲（コピー済みとして扱うことにした、記録のないファイルを含む）
    for entry in &plan.kept {
        device.files.insert(path_key(&entry.path), entry.clone());
    }
    for entry in &plan.kept_extras {
        device.extras.insert(path_key(&entry.path), entry.clone());
    }

    let mut outcome = TransferOutcome::default();
    let is_cancelled = || cancel.load(Ordering::SeqCst);

    // 前の同期が異常終了して残った、コピー・変換の途中のファイルを消す
    remove_stale_copies(&device, plan);
    if plan.to_copy.iter().any(|op| op.transcode.is_some()) {
        remove_stale_conversions(&device, plan);
        remove_stale_decodes(&decode_temp_dir(), STALE_DECODE_AGE);
    }

    // 1. 削除
    for entry in &plan.to_delete {
        if is_cancelled() {
            break;
        }
        let removed = device
            .resolve(&entry.path, false)
            .and_then(|path| remove_file_if_exists(&path).map(|()| path));
        match removed {
            Ok(path) => {
                device.remove_empty_parents(&path);
                device.files.remove(&path_key(&entry.path));
                outcome.deleted_count += 1;
            }
            // 親フォルダごとなくなっている場合も、削除済みとして扱う
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                device.files.remove(&path_key(&entry.path));
            }
            Err(e) => {
                device.ensure_connected()?;
                outcome
                    .errors
                    .push(format!("{}: 削除できませんでした（{}）", entry.path, e));
            }
        }
    }

    // 曲に添えたファイルの削除（曲と同じく、記録のあるファイルだけ）
    for entry in &plan.extras_to_delete {
        if is_cancelled() {
            break;
        }
        let removed = device
            .resolve(&entry.path, false)
            .and_then(|path| remove_file_if_exists(&path).map(|()| path));
        match removed {
            Ok(path) => {
                device.remove_empty_parents(&path);
                device.extras.remove(&path_key(&entry.path));
                outcome.extra_deleted_count += 1;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                device.extras.remove(&path_key(&entry.path));
            }
            Err(e) => {
                device.ensure_connected()?;
                outcome
                    .errors
                    .push(format!("{}: 削除できませんでした（{}）", entry.path, e));
            }
        }
    }

    // 2. リネーム
    for op in &plan.to_rename {
        if is_cancelled() {
            break;
        }
        let renamed = device.resolve(&op.entry.path, false).and_then(|from| {
            let to = device.resolve(&op.to, true)?;
            fs::rename(&from, to).map(|()| from)
        });
        match renamed {
            Ok(from) => {
                device.remove_empty_parents(&from);
                device.files.remove(&path_key(&op.entry.path));
                device.files.insert(
                    path_key(&op.to),
                    ManifestFile {
                        path: op.to.clone(),
                        ..op.entry.clone()
                    },
                );
                outcome.renamed_count += 1;
            }
            Err(e) => {
                device.ensure_connected()?;
                outcome.errors.push(format!(
                    "{}: 名前を変更できませんでした（{}）",
                    op.entry.path, e
                ));
            }
        }
    }
    if outcome.deleted_count > 0 || outcome.renamed_count > 0 || outcome.extra_deleted_count > 0 {
        device.save()?;
    }

    // 3. コピー
    let mut storage_full = copy_files(&mut device, plan, cancel, on_progress, &mut outcome)?;
    // 曲に添えるファイル（歌詞ファイル・フォルダの画像）。中止・容量が足りない場合はコピーしない
    if !is_cancelled() && !storage_full {
        storage_full = copy_extras(&mut device, &plan.extras_to_copy, cancel, &mut outcome)?;
    }
    outcome.cancelled = is_cancelled();

    // 4. プレイリスト（中止された場合と、容量が足りなくなった場合は書き出さない）
    if !outcome.cancelled && !storage_full {
        write_playlists(&mut device, plan, &mut outcome)?;
    }

    device.save()?;
    Ok(outcome)
}

/// 曲をコピーする
///
/// デバイスの容量が足りなくなって打ち切った場合はtrueを返す。
fn copy_files(
    device: &mut Device,
    plan: &SyncPlan,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(TransferProgress),
    outcome: &mut TransferOutcome,
) -> AppResult<bool> {
    let total = u32::try_from(plan.to_copy.len()).unwrap_or(u32::MAX);
    let bytes_total = plan.copy_bytes();
    let mut bytes_done: i64 = 0;
    let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
    let mut unsaved: u32 = 0;

    for (index, op) in plan.to_copy.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let progress = |bytes_done: i64| TransferProgress {
            current: u32::try_from(index).unwrap_or(u32::MAX),
            total,
            bytes_done,
            bytes_total,
            current_file: display_name(&op.dest),
            converting: op.transcode.is_some(),
        };
        on_progress(progress(bytes_done));

        let mut last_reported = Instant::now();
        let copied = copy_track(device, op, &mut buffer, cancel, &mut |written| {
            if last_reported.elapsed() >= PROGRESS_INTERVAL {
                last_reported = Instant::now();
                on_progress(progress(bytes_done + written));
            }
        });
        match copied {
            Ok(Some(entry)) => {
                device.files.insert(path_key(&entry.path), entry);
                outcome.copied_count += 1;
                unsaved += 1;
                // 変換の設定を変えた曲の古いファイルは、コピーできてから消す
                if let Some(old) = &op.replaces {
                    remove_replaced(device, old, outcome)?;
                }
            }
            // 途中で中止された
            Ok(None) => break,
            Err(e) => {
                device.ensure_connected()?;
                if e.kind() == io::ErrorKind::StorageFull {
                    outcome.errors.push(
                        "デバイスの空き容量が足りなくなったため、コピーを打ち切りました"
                            .to_string(),
                    );
                    return Ok(true);
                }
                outcome.errors.push(format!("{}: {}", op.source, e));
            }
        }
        bytes_done += op.device_size;

        // 変換した曲は、1曲ごとに保存する。変換しない曲は、記録がなくても、次の同期で「同じ場所に
        // 同じサイズのファイルがある」ことから引き継げるが、変換した曲は引き継げない（変換後の
        // サイズが分からない）。記録の前に止まると、別の名前でもう一度変換し、前のファイルが残る
        if unsaved >= MANIFEST_SAVE_INTERVAL || (unsaved > 0 && op.transcode.is_some()) {
            unsaved = 0;
            if let Err(e) = device.save() {
                device.ensure_connected()?;
                log::warn!("Failed to save the device manifest during sync: {}", e);
            }
        }
    }

    if !cancel.load(Ordering::SeqCst) {
        on_progress(TransferProgress {
            current: total,
            total,
            bytes_done: bytes_total,
            bytes_total,
            current_file: String::new(),
            converting: false,
        });
    }
    Ok(false)
}

/// 新しい場所にコピーできた曲の、古いファイルを削除する（`CopyOp::replaces`）
fn remove_replaced(
    device: &mut Device,
    old: &ManifestFile,
    outcome: &mut TransferOutcome,
) -> AppResult<()> {
    let removed = device
        .resolve(&old.path, false)
        .and_then(|path| remove_file_if_exists(&path).map(|()| path));
    match removed {
        Ok(path) => {
            device.remove_empty_parents(&path);
            device.files.remove(&path_key(&old.path));
            outcome.deleted_count += 1;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            device.files.remove(&path_key(&old.path));
        }
        Err(e) => {
            device.ensure_connected()?;
            outcome
                .errors
                .push(format!("{}: 削除できませんでした（{}）", old.path, e));
        }
    }
    Ok(())
}

/// 曲に添えるファイルをコピーする（小さいファイルのため、進捗は送らない）
///
/// デバイスの容量が足りなくなって打ち切った場合はtrueを返す。
fn copy_extras(
    device: &mut Device,
    ops: &[ExtraCopyOp],
    cancel: &AtomicBool,
    outcome: &mut TransferOutcome,
) -> AppResult<bool> {
    let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
    for op in ops {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let source = Path::new(&op.source);
        // 曲と同じく、コピーを始める前の更新日時を記録する（`copy_track`）
        let modified_at = fs::metadata(source)
            .ok()
            .and_then(|metadata| modified_at_of(&metadata))
            .or(op.modified_at);
        let copied = device
            .resolve(&op.dest, true)
            .and_then(|dest| copy_file(source, &dest, &mut buffer, cancel, &mut |_| {}));
        match copied {
            Ok(Some(written)) => {
                device.extras.insert(
                    path_key(&op.dest),
                    ManifestExtra {
                        path: op.dest.clone(),
                        source: op.source.clone(),
                        size: written,
                        modified_at,
                    },
                );
                outcome.extra_copied_count += 1;
            }
            Ok(None) => break,
            Err(e) => {
                device.ensure_connected()?;
                if e.kind() == io::ErrorKind::StorageFull {
                    outcome.errors.push(
                        "デバイスの空き容量が足りなくなったため、コピーを打ち切りました"
                            .to_string(),
                    );
                    return Ok(true);
                }
                outcome.errors.push(format!("{}: {}", op.source, e));
            }
        }
    }
    Ok(false)
}

/// 1曲をコピーし、管理ファイルに記録する内容を返す（途中で中止された場合はNone）
///
/// 元のファイルのサイズ・更新日時は、コピーを始める前に読んで記録する。コピーの間にタグが
/// 書き換えられると、デバイスには前の内容が入りうる。コピーの後に読むと、書き換えた後の状態を
/// 「コピー済み」と記録し、新しいタグが次の同期でも届かない（前の状態なら、次の同期でコピーし直す）。
fn copy_track(
    device: &Device,
    op: &CopyOp,
    buffer: &mut [u8],
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(i64),
) -> io::Result<Option<ManifestFile>> {
    let source = Path::new(&op.source);
    let source_state = fs::metadata(source)?;
    let dest = device.resolve(&op.dest, true)?;
    let written = match op.transcode {
        Some(transcode) => transcode_file(source, &dest, transcode, cancel)?,
        None => copy_file(source, &dest, buffer, cancel, on_bytes)?,
    };
    let Some(written) = written else {
        return Ok(None);
    };

    let modified_at = modified_at_of(&source_state).or(op.modified_at);
    // デバイスの側でタグが変えられたかを、後から見分けるために記録する（ADR-195）
    let device_modified_at = fs::metadata(&dest)
        .ok()
        .and_then(|metadata| modified_at_of(&metadata));
    Ok(Some(match op.transcode {
        // 変換した曲は、元のファイルのサイズと、デバイス上のサイズ・変換の設定を記録する
        Some(transcode) => ManifestFile {
            path: op.dest.clone(),
            track_id: op.track_id.clone(),
            size: i64::try_from(source_state.len()).unwrap_or(i64::MAX),
            modified_at,
            device_size: Some(written),
            transcode: Some(transcode.signature()),
            device_modified_at,
        },
        None => ManifestFile {
            path: op.dest.clone(),
            track_id: op.track_id.clone(),
            size: written,
            modified_at,
            device_size: None,
            transcode: None,
            device_modified_at,
        },
    }))
}

/// デコードした音声を置く、Macの一時フォルダ
fn decode_temp_dir() -> PathBuf {
    std::env::temp_dir().join(DECODE_TEMP_DIR)
}

/// ファイル名が、変換の途中のファイルの名前（`.{UUID}.converting.m4a`）か
fn is_conversion_temp(name: &str) -> bool {
    let extension = format!("{}{}", CONVERTING_SUFFIX, Transcode::EXTENSION);
    name.strip_prefix('.')
        .and_then(|rest| rest.strip_suffix(extension.as_str()))
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
}

/// 前の同期が異常終了して残った、変換の途中のファイルを、デバイスから消す
///
/// 見るのは、この同期で変換した曲を置くフォルダだけ（止まった曲は、次の同期で同じフォルダへ
/// もう一度変換する）。名前の形（`.{UUID}.converting.m4a`）が合うファイルだけを消す。
fn remove_stale_conversions(device: &Device, plan: &SyncPlan) {
    let dirs: std::collections::BTreeSet<PathBuf> = plan
        .to_copy
        .iter()
        .filter(|op| op.transcode.is_some())
        .filter_map(|op| device.resolve(&op.dest, false).ok())
        .filter_map(|dest| dest.parent().map(Path::to_path_buf))
        .collect();
    for dir in dirs {
        crate::copy_temp::remove_matching_files(&dir, is_conversion_temp, Duration::ZERO);
    }
}

/// 前の同期が異常終了して残った、コピーの途中のファイルを、デバイスから消す
///
/// 見るのは、この同期で書き込むフォルダだけ（止まったファイルは、次の同期で同じフォルダへ
/// もう一度コピーする）。
fn remove_stale_copies(device: &Device, plan: &SyncPlan) {
    let dests: Vec<PathBuf> = plan
        .to_copy
        .iter()
        .map(|op| &op.dest)
        .chain(plan.extras_to_copy.iter().map(|op| &op.dest))
        .chain(plan.playlists.iter().map(|op| &op.path))
        .filter_map(|dest| device.resolve(dest, false).ok())
        .collect();
    crate::copy_temp::remove_leftovers(dests.iter().map(PathBuf::as_path), Duration::ZERO);
}

/// 異常終了で残った、デコードした音声（`{UUID}.caf`。大きい）を、Macの一時フォルダから消す
///
/// 最後に書かれてから`min_age`より新しいファイルは、実行中の変換のものかもしれないため、消さない。
fn remove_stale_decodes(temp_dir: &Path, min_age: Duration) {
    let Ok(entries) = fs::read_dir(temp_dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let is_decode = path.extension().is_some_and(|extension| extension == "caf")
            && path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| uuid::Uuid::parse_str(stem).is_ok());
        let is_old = entry
            .metadata()
            .ok()
            .filter(|metadata| metadata.is_file())
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= min_age);
        if is_decode && is_old && fs::remove_file(&path).is_ok() {
            log::info!("Removed a leftover decoded file: {}", path.display());
        }
    }
}

/// 曲をAACに変換して、デバイスに書く（ADR-118）
///
/// デバイスの同じフォルダの一時的な名前（`.`で始まり、拡張子は`.m4a`。タグを書くために拡張子を
/// 残す）に変換してから、置き換える。デバイス上のファイルのサイズを返す（中止した場合はNone）。
/// デコードした音声の一時ファイルは、Macの一時フォルダに置く。
fn transcode_file(
    source: &Path,
    dest: &Path,
    transcode: Transcode,
    cancel: &AtomicBool,
) -> io::Result<Option<i64>> {
    let parent = dest.parent().unwrap_or(dest);
    let partial = parent.join(format!(
        ".{}{}{}",
        uuid::Uuid::new_v4(),
        CONVERTING_SUFFIX,
        Transcode::EXTENSION
    ));
    let temp_dir = decode_temp_dir();
    let converted = crate::transcode::convert_file(
        source,
        &partial,
        crate::transcode::ConvertFormat::Aac,
        transcode.bitrate_kbps,
        &temp_dir,
        cancel,
    );
    match converted {
        Ok(true) => {
            // 置き換える前に、ディスクへ書き出す（`write_atomically`と同じ）
            let replaced = fs::File::open(&partial)
                .and_then(|file| file.sync_all())
                .and_then(|()| fs::rename(&partial, dest));
            if let Err(e) = replaced {
                fs::remove_file(&partial).ok();
                return Err(e);
            }
            let size = fs::metadata(dest)?.len();
            Ok(Some(i64::try_from(size).unwrap_or(i64::MAX)))
        }
        // 中止した・失敗した場合は、`convert_file`が一時的なファイルを消す
        Ok(false) => Ok(None),
        // デバイスの空き容量がなくなった（埋め込みの画像が大きいなど、見積もりより大きくなった）:
        // 普通のコピーと同じく、コピーを打ち切る
        Err(_) if is_nearly_full(parent) => Err(io::Error::new(
            io::ErrorKind::StorageFull,
            crate::error::reason::DEVICE_STORAGE_FULL,
        )),
        Err(e) => Err(io::Error::other(format!("変換できませんでした（{}）", e))),
    }
}

/// デバイスの空き容量が、ほとんどないか（変換に失敗した理由が、容量の不足かを見分ける）
fn is_nearly_full(dir: &Path) -> bool {
    /// これより空き容量が少なければ、容量の不足とみなす
    const NEARLY_FULL_BYTES: u64 = 16 * 1024 * 1024;
    fs4::available_space(dir).is_ok_and(|free| free < NEARLY_FULL_BYTES)
}

/// プレイリストのファイルを削除・書き出しする
fn write_playlists(
    device: &mut Device,
    plan: &SyncPlan,
    outcome: &mut TransferOutcome,
) -> AppResult<()> {
    for entry in &plan.playlists_to_delete {
        let removed = device
            .resolve(&entry.path, false)
            .and_then(|path| remove_file_if_exists(&path).map(|()| path));
        match removed {
            Ok(path) => {
                // `Playlists`フォルダが空になったら消す
                device.remove_empty_parents(&path);
                device.playlists.remove(&path_key(&entry.path));
            }
            // 親フォルダごとなくなっている場合も、削除済みとして扱う
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                device.playlists.remove(&path_key(&entry.path));
            }
            Err(e) => {
                device.ensure_connected()?;
                outcome
                    .errors
                    .push(format!("{}: 削除できませんでした（{}）", entry.path, e));
            }
        }
    }

    // デバイスにある曲だけをプレイリストに書く
    let track_paths: HashMap<&str, &str> = device
        .files
        .values()
        .map(|file| (file.track_id.as_str(), file.path.as_str()))
        .collect();
    let mut written: Vec<ManifestPlaylist> = Vec::new();
    for op in &plan.playlists {
        let content = build_m3u8(&op.path, &op.entries, &track_paths);
        // `Playlists`フォルダがなければ作る（ADR-135）
        let result = device.resolve(&op.path, true).and_then(|path| {
            write_atomically(&path, |file| {
                file.write_all(content.as_bytes()).map(|()| true)
            })
        });
        match result {
            Ok(_) => written.push(ManifestPlaylist {
                path: op.path.clone(),
                playlist_id: op.playlist_id.clone(),
            }),
            Err(e) => {
                device.ensure_connected()?;
                outcome
                    .errors
                    .push(format!("{}: 書き出せませんでした（{}）", op.path, e));
            }
        }
    }

    for entry in written {
        device.playlists.insert(path_key(&entry.path), entry);
        outcome.playlist_count += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_manifest::{MANIFEST_DIR, read_manifest};
    use crate::device_sync::{PlaylistEntry, PlaylistOp, RenameOp};
    use crate::test_support::TempDir;

    /// フォルダの直下に残っている、書きかけのファイル
    fn part_files(dir: &Path) -> Vec<PathBuf> {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "part")
            })
            .collect()
    }

    /// 元のファイルを置くフォルダと、デバイスのフォルダ
    struct Fixture {
        _dir: TempDir,
        library: PathBuf,
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = TempDir::new();
            let library = dir.path().join("library");
            let root = dir.path().join("device");
            fs::create_dir_all(&library).unwrap();
            fs::create_dir_all(&root).unwrap();
            write_manifest(&root, &Manifest::new("device-1")).unwrap();
            Self {
                _dir: dir,
                library,
                root,
            }
        }

        /// 元のファイルを作り、コピーの処理を返す
        fn copy_op(&self, track_id: &str, dest: &str, content: &str) -> CopyOp {
            let source = self.library.join(format!("{}.mp3", track_id));
            fs::write(&source, content).unwrap();
            CopyOp {
                track_id: track_id.to_string(),
                source: source.to_str().unwrap().to_string(),
                dest: dest.to_string(),
                size: content.len() as i64,
                modified_at: Some(1),
                transcode: None,
                device_size: content.len() as i64,
                replaces: None,
                frees: 0,
            }
        }

        /// デバイスにファイルを置き、管理ファイルの記録を返す
        fn device_file(&self, track_id: &str, path: &str, content: &str) -> ManifestFile {
            let file = to_device_path(&self.root, path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
            ManifestFile {
                path: path.to_string(),
                track_id: track_id.to_string(),
                size: content.len() as i64,
                modified_at: Some(1),
                device_size: None,
                transcode: None,
                device_modified_at: None,
            }
        }

        fn manifest(&self, files: Vec<ManifestFile>) -> Manifest {
            Manifest {
                files,
                ..Manifest::new("device-1")
            }
        }

        fn execute(&self, manifest: Manifest, plan: &SyncPlan) -> TransferOutcome {
            execute_plan(
                &self.root,
                manifest,
                plan,
                &AtomicBool::new(false),
                &mut |_| {},
            )
            .unwrap()
        }

        fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(to_device_path(&self.root, path)).ok()
        }

        fn saved_paths(&self) -> Vec<String> {
            read_manifest(&self.root)
                .unwrap()
                .unwrap()
                .files
                .into_iter()
                .map(|f| f.path)
                .collect()
        }
    }

    #[test]
    fn test_copies_files_and_records_them() {
        let fixture = Fixture::new();
        let plan = SyncPlan {
            to_copy: vec![
                fixture.copy_op("t1", "Artist/Album/01 One.mp3", "one"),
                fixture.copy_op("t2", "Artist/Album/02 Two.mp3", "two!"),
            ],
            ..SyncPlan::default()
        };
        let mut progress: Vec<TransferProgress> = Vec::new();

        let outcome = execute_plan(
            &fixture.root,
            fixture.manifest(vec![]),
            &plan,
            &AtomicBool::new(false),
            &mut |p| progress.push(p),
        )
        .unwrap();

        assert_eq!(outcome.copied_count, 2);
        assert!(outcome.errors.is_empty() && !outcome.cancelled);
        assert_eq!(
            fixture.read("Artist/Album/01 One.mp3").as_deref(),
            Some("one")
        );
        assert_eq!(
            fixture.read("Artist/Album/02 Two.mp3").as_deref(),
            Some("two!")
        );
        // 一時ファイルは残らない
        assert_eq!(
            part_files(&fixture.root.join("Artist/Album")),
            [] as [PathBuf; 0]
        );

        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(saved.device_id, "device-1");
        assert_eq!(
            saved
                .files
                .iter()
                .map(|f| (f.path.as_str(), f.size))
                .collect::<Vec<_>>(),
            [
                ("Artist/Album/01 One.mp3", 3),
                ("Artist/Album/02 Two.mp3", 4)
            ]
        );

        // ファイルごとの開始と、最後に完了を通知する
        assert_eq!(progress.first().map(|p| (p.current, p.total)), Some((0, 2)));
        assert_eq!(progress.first().unwrap().current_file, "01 One.mp3");
        let last = progress.last().unwrap();
        assert_eq!((last.current, last.bytes_done, last.bytes_total), (2, 7, 7));
    }

    #[test]
    fn test_copies_and_deletes_extras() {
        let fixture = Fixture::new();
        // 曲と一緒に消す、古い歌詞ファイル（記録あり）
        let old_lyrics = to_device_path(&fixture.root, "Old/Album/01 Gone.lrc");
        fs::create_dir_all(old_lyrics.parent().unwrap()).unwrap();
        fs::write(&old_lyrics, "old").unwrap();
        let old_entry = ManifestExtra {
            path: "Old/Album/01 Gone.lrc".to_string(),
            source: "/music/gone.lrc".to_string(),
            size: 3,
            modified_at: Some(1),
        };
        let lyrics_source = fixture.library.join("one.lrc");
        fs::write(&lyrics_source, "[00:01.00]la").unwrap();
        let plan = SyncPlan {
            to_copy: vec![fixture.copy_op("t1", "Artist/Album/01 One.mp3", "one")],
            extras_to_copy: vec![ExtraCopyOp {
                source: lyrics_source.to_str().unwrap().to_string(),
                dest: "Artist/Album/01 One.lrc".to_string(),
                size: 12,
                modified_at: Some(1),
                frees: 0,
            }],
            extras_to_delete: vec![old_entry.clone()],
            ..SyncPlan::default()
        };
        let manifest = Manifest {
            extras: vec![old_entry],
            ..fixture.manifest(vec![])
        };

        let outcome = fixture.execute(manifest, &plan);

        assert_eq!(
            (outcome.extra_copied_count, outcome.extra_deleted_count),
            (1, 1)
        );
        assert_eq!(
            fixture.read("Artist/Album/01 One.lrc").as_deref(),
            Some("[00:01.00]la")
        );
        // 消した歌詞ファイルのフォルダは、空になったため消える
        assert!(!fixture.root.join("Old").exists());
        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(
            saved
                .extras
                .iter()
                .map(|e| (e.path.as_str(), e.size))
                .collect::<Vec<_>>(),
            [("Artist/Album/01 One.lrc", 12)]
        );
    }

    #[test]
    fn test_extras_are_not_copied_after_cancel() {
        let fixture = Fixture::new();
        let source = fixture.library.join("cover.jpg");
        fs::write(&source, "jpg").unwrap();
        let plan = SyncPlan {
            extras_to_copy: vec![ExtraCopyOp {
                source: source.to_str().unwrap().to_string(),
                dest: "Artist/Album/cover.jpg".to_string(),
                size: 3,
                modified_at: Some(1),
                frees: 0,
            }],
            ..SyncPlan::default()
        };
        let outcome = execute_plan(
            &fixture.root,
            fixture.manifest(vec![]),
            &plan,
            &AtomicBool::new(true),
            &mut |_| {},
        )
        .unwrap();
        assert!(outcome.cancelled);
        assert_eq!(outcome.extra_copied_count, 0);
        assert_eq!(fixture.read("Artist/Album/cover.jpg"), None);
    }

    #[test]
    fn test_deletes_managed_files_and_empty_folders_only() {
        let fixture = Fixture::new();
        let gone = fixture.device_file("t1", "Artist/Old Album/01 Gone.mp3", "gone");
        let kept = fixture.device_file("t2", "Artist/Album/01 Kept.mp3", "kept");
        let other = fixture.device_file("t3", "Other/Album/01 Removed.mp3", "removed");
        // ユーザーが自分で置いたファイル
        fs::write(fixture.root.join("Other").join("notes.txt"), "mine").unwrap();
        let plan = SyncPlan {
            to_delete: vec![gone.clone(), other.clone()],
            kept: vec![kept.clone()],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![gone, kept, other]), &plan);

        assert_eq!(outcome.deleted_count, 2);
        assert_eq!(fixture.read("Artist/Old Album/01 Gone.mp3"), None);
        assert_eq!(
            fixture.read("Artist/Album/01 Kept.mp3").as_deref(),
            Some("kept")
        );
        // 空になったフォルダは消し、他のファイルが残るフォルダは消さない
        assert!(!fixture.root.join("Artist").join("Old Album").exists());
        assert!(!fixture.root.join("Other").join("Album").exists());
        assert_eq!(fixture.read("Other/notes.txt").as_deref(), Some("mine"));
        assert_eq!(fixture.saved_paths(), ["Artist/Album/01 Kept.mp3"]);
    }

    #[test]
    fn test_delete_of_missing_file_drops_the_record() {
        let fixture = Fixture::new();
        let entry = ManifestFile {
            path: "Artist/Album/01 Gone.mp3".to_string(),
            track_id: "t1".to_string(),
            size: 4,
            modified_at: None,
            device_size: None,
            transcode: None,
            device_modified_at: None,
        };
        let plan = SyncPlan {
            to_delete: vec![entry.clone()],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![entry]), &plan);

        assert!(outcome.errors.is_empty());
        assert!(fixture.saved_paths().is_empty());
    }

    #[test]
    fn test_renames_files() {
        let fixture = Fixture::new();
        let entry = fixture.device_file("t1", "Artist/Album/01 Old.mp3", "song");
        let plan = SyncPlan {
            to_rename: vec![RenameOp {
                entry: entry.clone(),
                to: "New Artist/Album/01 New.mp3".to_string(),
            }],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![entry]), &plan);

        assert_eq!(outcome.renamed_count, 1);
        assert_eq!(
            fixture.read("New Artist/Album/01 New.mp3").as_deref(),
            Some("song")
        );
        assert!(!fixture.root.join("Artist").exists());
        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(saved.files.len(), 1);
        assert_eq!(saved.files[0].path, "New Artist/Album/01 New.mp3");
        assert_eq!(saved.files[0].track_id, "t1");
    }

    #[test]
    fn test_recopy_replaces_file_and_record() {
        let fixture = Fixture::new();
        let path = "Artist/Album/01 One.mp3";
        let old = fixture.device_file("t1", path, "old");
        let plan = SyncPlan {
            to_copy: vec![fixture.copy_op("t1", path, "new content")],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![old]), &plan);

        assert_eq!(outcome.copied_count, 1);
        assert_eq!(fixture.read(path).as_deref(), Some("new content"));
        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(saved.files.len(), 1);
        assert_eq!(saved.files[0].size, 11);
    }

    /// コピーの途中でタグが書き換えられた曲は、コピーを始める前の状態を記録する（次の同期でコピーし直す）
    #[test]
    fn test_source_replaced_during_copy_is_recorded_with_the_state_before_the_copy() {
        let fixture = Fixture::new();
        let op = fixture.copy_op("t1", "01 One.mp3", "old tags");
        let source = Path::new(&op.source);
        let set_modified_at = |path: &Path, seconds: u64| {
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        };
        set_modified_at(source, 1_000);
        let device = Device {
            root: &fixture.root,
            canonical_root: fixture.root.canonicalize().unwrap(),
            device_id: "device-1".to_string(),
            version: 1,
            files: BTreeMap::new(),
            playlists: BTreeMap::new(),
            extras: BTreeMap::new(),
        };

        // 1バイト書いたところで、サイズの同じ別の内容に置き換える（タグの保存と同じく、別のファイルを
        // 書いてから名前を変える）
        let mut is_replaced = false;
        let entry = copy_track(
            &device,
            &op,
            &mut [0u8; 1],
            &AtomicBool::new(false),
            &mut |_| {
                if !is_replaced {
                    is_replaced = true;
                    let edited = fixture.library.join("edited");
                    fs::write(&edited, "new tags").unwrap();
                    set_modified_at(&edited, 2_000);
                    fs::rename(&edited, source).unwrap();
                }
            },
        )
        .unwrap()
        .unwrap();

        assert_eq!(fixture.read("01 One.mp3").as_deref(), Some("old tags"));
        assert_eq!((entry.size, entry.modified_at), (8, Some(1_000)));
    }

    #[test]
    fn test_failed_copy_is_reported_and_others_continue() {
        let fixture = Fixture::new();
        let mut missing = fixture.copy_op("t1", "Artist/Album/01 Missing.mp3", "x");
        fs::remove_file(&missing.source).unwrap();
        missing.size = 1;
        let plan = SyncPlan {
            to_copy: vec![
                missing,
                fixture.copy_op("t2", "Artist/Album/02 Two.mp3", "two"),
            ],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![]), &plan);

        assert_eq!(outcome.copied_count, 1);
        assert_eq!(outcome.errors.len(), 1);
        assert_eq!(fixture.read("Artist/Album/01 Missing.mp3"), None);
        assert_eq!(
            part_files(&fixture.root.join("Artist/Album")),
            [] as [PathBuf; 0]
        );
        assert_eq!(fixture.saved_paths(), ["Artist/Album/02 Two.mp3"]);
    }

    #[test]
    fn test_cancel_stops_before_copy_and_keeps_records() {
        let fixture = Fixture::new();
        let kept = fixture.device_file("t0", "Artist/Album/00 Kept.mp3", "kept");
        let mut recorded = fixture.manifest(vec![kept.clone()]);
        recorded.playlists.push(ManifestPlaylist {
            path: "通勤.m3u8".to_string(),
            playlist_id: "p1".to_string(),
        });
        let plan = SyncPlan {
            to_copy: vec![fixture.copy_op("t1", "Artist/Album/01 One.mp3", "one")],
            kept: vec![kept],
            playlists: vec![PlaylistOp {
                playlist_id: "p1".to_string(),
                path: "通勤.m3u8".to_string(),
                entries: vec![],
            }],
            ..SyncPlan::default()
        };

        let outcome = execute_plan(
            &fixture.root,
            recorded.clone(),
            &plan,
            &AtomicBool::new(true),
            &mut |_| {},
        )
        .unwrap();

        assert!(outcome.cancelled);
        assert_eq!((outcome.copied_count, outcome.playlist_count), (0, 0));
        assert_eq!(fixture.read("Artist/Album/01 One.mp3"), None);
        // プレイリストは書き出さず、記録はそのまま残る
        assert_eq!(fixture.read("通勤.m3u8"), None);
        assert_eq!(read_manifest(&fixture.root).unwrap().unwrap(), recorded);
    }

    #[test]
    fn test_cancel_during_copy_removes_partial_file() {
        let fixture = Fixture::new();
        let op = fixture.copy_op("t1", "Artist/Album/01 One.mp3", "one");
        let dest = fixture.root.join("01 One.mp3");
        let cancel = AtomicBool::new(false);
        let mut buffer = [0u8; 1];

        // 1バイト書いたところで中止する
        let written = copy_file(
            Path::new(&op.source),
            &dest,
            &mut buffer,
            &cancel,
            &mut |_| cancel.store(true, Ordering::SeqCst),
        )
        .unwrap();

        assert_eq!(written, None);
        assert!(!dest.exists());
        assert_eq!(part_files(&fixture.root), [] as [PathBuf; 0]);
    }

    #[test]
    fn test_writes_and_deletes_playlists() {
        let fixture = Fixture::new();
        let on_device = fixture.device_file("t1", "Music/Artist/Album/01 One.mp3", "one");
        // `Playlists`フォルダを使う前の配置（デバイスのフォルダの直下）のプレイリスト
        fs::write(fixture.root.join("古い名前.m3u8"), "old").unwrap();
        let mut recorded = fixture.manifest(vec![on_device.clone()]);
        recorded.playlists.push(ManifestPlaylist {
            path: "古い名前.m3u8".to_string(),
            playlist_id: "p1".to_string(),
        });
        let entry = |track_id: &str, label: &str| PlaylistEntry {
            track_id: track_id.to_string(),
            duration: Some(60),
            label: label.to_string(),
        };
        let plan = SyncPlan {
            to_copy: vec![fixture.copy_op("t2", "Music/Artist/Album/02 Two.mp3", "two")],
            kept: vec![on_device],
            playlists: vec![PlaylistOp {
                playlist_id: "p1".to_string(),
                path: "Playlists/新しい名前.m3u8".to_string(),
                // t3はデバイスにないため、書き出さない
                entries: vec![
                    entry("t2", "Artist - Two"),
                    entry("t3", "x"),
                    entry("t1", "Artist - One"),
                ],
            }],
            playlists_to_delete: recorded.playlists.clone(),
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(recorded, &plan);

        assert_eq!(outcome.playlist_count, 1);
        assert_eq!(fixture.read("古い名前.m3u8"), None);
        // `Playlists`フォルダを作り、曲は`Playlists`フォルダからの相対パスで書く
        assert_eq!(
            fixture.read("Playlists/新しい名前.m3u8").as_deref(),
            Some(
                "#EXTM3U\r\n\
                 #EXTINF:60,Artist - Two\r\n../Music/Artist/Album/02 Two.mp3\r\n\
                 #EXTINF:60,Artist - One\r\n../Music/Artist/Album/01 One.mp3\r\n"
            )
        );
        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(
            saved.playlists,
            [ManifestPlaylist {
                path: "Playlists/新しい名前.m3u8".to_string(),
                playlist_id: "p1".to_string()
            }]
        );

        // 最後のプレイリストを消すと、空になった`Playlists`フォルダも消す
        let plan = SyncPlan {
            kept: saved.files.clone(),
            playlists_to_delete: saved.playlists.clone(),
            ..SyncPlan::default()
        };
        let outcome = fixture.execute(saved, &plan);
        assert!(outcome.errors.is_empty());
        assert!(!fixture.root.join("Playlists").exists());
        assert!(
            read_manifest(&fixture.root)
                .unwrap()
                .unwrap()
                .playlists
                .is_empty()
        );
    }

    #[test]
    fn test_adopted_files_are_recorded() {
        let fixture = Fixture::new();
        // 記録のないファイルを、コピー済みとして扱う
        let adopted = fixture.device_file("t1", "Artist/Album/01 One.mp3", "one");
        let plan = SyncPlan {
            kept: vec![adopted],
            ..SyncPlan::default()
        };

        fixture.execute(fixture.manifest(vec![]), &plan);

        assert_eq!(fixture.saved_paths(), ["Artist/Album/01 One.mp3"]);
    }

    #[test]
    fn test_fails_when_device_folder_is_missing() {
        let fixture = Fixture::new();
        let result = execute_plan(
            &fixture.root.join("unplugged"),
            fixture.manifest(vec![]),
            &SyncPlan::default(),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert!(matches!(result, Err(AppError::Io(_))));
    }

    #[cfg(unix)]
    #[test]
    fn test_refuses_paths_that_escape_through_symlink() {
        let fixture = Fixture::new();
        // デバイスのフォルダの中に、外のフォルダを指すシンボリックリンクがある
        let outside = fixture.library.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(&outside, fixture.root.join("link")).unwrap();
        let entry = ManifestFile {
            path: "link/secret.txt".to_string(),
            track_id: "t1".to_string(),
            size: 6,
            modified_at: None,
            device_size: None,
            transcode: None,
            device_modified_at: None,
        };
        let plan = SyncPlan {
            to_delete: vec![entry.clone()],
            to_copy: vec![
                fixture.copy_op("t2", "link/02 Two.mp3", "two"),
                // リンクの先にフォルダも作らない
                fixture.copy_op("t3", "link/Album/03 Three.mp3", "three"),
            ],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![entry]), &plan);

        assert_eq!((outcome.deleted_count, outcome.copied_count), (0, 0));
        assert_eq!(outcome.errors.len(), 3);
        assert!(outside.join("secret.txt").exists());
        assert!(!outside.join("02 Two.mp3").exists());
        assert!(!outside.join("Album").exists());
    }

    /// 前の同期が異常終了して残ったコピーの途中のファイルは、書き込むフォルダから消す。利用者が置いた
    /// `.part`のファイルには触れない
    #[test]
    fn test_removes_leftover_copies_and_keeps_users_part_files() {
        let fixture = Fixture::new();
        let song = to_device_path(&fixture.root, "Artist/Album/01 One.mp3");
        let playlist = to_device_path(&fixture.root, "Playlists/通勤.m3u8");
        let untouched = to_device_path(&fixture.root, "Other/Album/01 One.mp3");
        let leftovers = [&song, &playlist, &untouched].map(|dest| {
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let leftover = crate::copy_temp::path_beside(dest);
            fs::write(&leftover, "half").unwrap();
            leftover
        });
        let users_file = to_device_path(&fixture.root, "Artist/Album/01 One.mp3.part");
        fs::write(&users_file, "mine").unwrap();
        let plan = SyncPlan {
            to_copy: vec![fixture.copy_op("t1", "Artist/Album/01 One.mp3", "one")],
            playlists: vec![PlaylistOp {
                playlist_id: "p1".to_string(),
                path: "Playlists/通勤.m3u8".to_string(),
                entries: vec![],
            }],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![]), &plan);

        assert_eq!((outcome.copied_count, outcome.playlist_count), (1, 1));
        assert!(outcome.errors.is_empty());
        assert!(!leftovers[0].exists() && !leftovers[1].exists());
        // この同期で書き込まないフォルダは、見ない
        assert!(leftovers[2].exists());
        assert_eq!(fs::read_to_string(&users_file).unwrap(), "mine");
        assert_eq!(fs::read_to_string(&song).unwrap(), "one");
    }

    #[test]
    fn test_manifest_folder_is_kept() {
        let fixture = Fixture::new();
        fixture.execute(fixture.manifest(vec![]), &SyncPlan::default());
        assert!(fixture.root.join(MANIFEST_DIR).is_dir());
    }

    /// 変換の設定を変えた曲の古いファイルは、コピーできてから消す（できなければ残す）
    #[test]
    fn test_replaced_files_are_deleted_only_after_the_copy() {
        let fixture = Fixture::new();
        let old_one = fixture.device_file("t1", "Artist/Album/01 One.flac", "old one");
        let old_two = fixture.device_file("t2", "Artist/Album/02 Two.flac", "old two");
        let copied = CopyOp {
            replaces: Some(old_one.clone()),
            ..fixture.copy_op("t1", "Artist/Album/01 One.m4a", "new")
        };
        // 元のファイルがなくなっていて、コピーできない
        let failed = CopyOp {
            source: fixture
                .library
                .join("gone.mp3")
                .to_str()
                .unwrap()
                .to_string(),
            replaces: Some(old_two.clone()),
            ..fixture.copy_op("t2", "Artist/Album/02 Two.m4a", "x")
        };
        let plan = SyncPlan {
            to_copy: vec![copied, failed],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![old_one, old_two]), &plan);

        assert_eq!(outcome.copied_count, 1);
        assert_eq!(outcome.deleted_count, 1);
        assert_eq!(outcome.errors.len(), 1);
        assert_eq!(fixture.read("Artist/Album/01 One.flac"), None);
        assert_eq!(
            fixture.read("Artist/Album/01 One.m4a").as_deref(),
            Some("new")
        );
        assert_eq!(
            fixture.read("Artist/Album/02 Two.flac").as_deref(),
            Some("old two")
        );
        let mut saved = fixture.saved_paths();
        saved.sort();
        assert_eq!(
            saved,
            ["Artist/Album/01 One.m4a", "Artist/Album/02 Two.flac"]
        );
    }

    /// 変換してコピーする（`afconvert`のあるmacOSだけ。ADR-118）
    #[cfg(target_os = "macos")]
    #[test]
    fn test_transcodes_to_aac_and_records_the_setting() {
        if !crate::transcode::is_available() {
            return;
        }
        let fixture = Fixture::new();
        let source = fixture.library.join("t1.flac");
        fs::copy(crate::test_support::playback_fixture("flac.flac"), &source).unwrap();
        let source_size = fs::metadata(&source).unwrap().len() as i64;
        let transcode = Transcode { bitrate_kbps: 128 };
        let plan = SyncPlan {
            to_copy: vec![CopyOp {
                track_id: "t1".to_string(),
                source: source.to_str().unwrap().to_string(),
                dest: "Artist/Album/01 One.m4a".to_string(),
                size: source_size,
                modified_at: None,
                transcode: Some(transcode),
                device_size: 1000,
                replaces: None,
                frees: 0,
            }],
            ..SyncPlan::default()
        };
        let mut progress: Vec<TransferProgress> = Vec::new();

        let outcome = execute_plan(
            &fixture.root,
            fixture.manifest(vec![]),
            &plan,
            &AtomicBool::new(false),
            &mut |p| progress.push(p),
        )
        .unwrap();

        assert_eq!(outcome.copied_count, 1, "{:?}", outcome.errors);
        let dest = to_device_path(&fixture.root, "Artist/Album/01 One.m4a");
        assert_eq!(crate::transcode::is_lossless_source(&dest), Some(false));
        // 変換中の一時ファイルは残らない
        let names: Vec<String> = fs::read_dir(dest.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["01 One.m4a"]);
        assert!(progress.iter().any(|p| p.converting));

        let saved = read_manifest(&fixture.root).unwrap().unwrap();
        assert_eq!(saved.files.len(), 1);
        let entry = &saved.files[0];
        assert_eq!(entry.size, source_size);
        assert_eq!(
            entry.device_size,
            Some(fs::metadata(&dest).unwrap().len() as i64)
        );
        assert_eq!(entry.transcode.as_deref(), Some("aac-128"));
    }

    /// OSが作る表示用のファイルだけが残るフォルダは、空のフォルダとして消す（Finderで開いたことの
    /// あるフォルダ）。利用者のファイルが残るフォルダは消さない
    #[test]
    fn test_folders_left_with_only_os_files_are_removed() {
        let fixture = Fixture::new();
        let gone = fixture.device_file("t1", "Artist/Album/01 Gone.mp3", "gone");
        let other = fixture.device_file("t2", "Other/Album/01 Removed.mp3", "removed");
        fs::write(fixture.root.join("Artist/Album/.DS_Store"), "finder").unwrap();
        fs::write(fixture.root.join("Artist/.DS_Store"), "finder").unwrap();
        fs::write(fixture.root.join("Other/Album/.DS_Store"), "finder").unwrap();
        fs::write(fixture.root.join("Other/Album/notes.txt"), "mine").unwrap();
        fs::write(fixture.root.join(".DS_Store"), "finder").unwrap();
        let plan = SyncPlan {
            to_delete: vec![gone.clone(), other.clone()],
            ..SyncPlan::default()
        };

        let outcome = fixture.execute(fixture.manifest(vec![gone, other]), &plan);

        assert_eq!(outcome.deleted_count, 2);
        assert!(!fixture.root.join("Artist").exists());
        assert_eq!(
            fixture.read("Other/Album/notes.txt").as_deref(),
            Some("mine")
        );
        assert!(fixture.root.join("Other/Album/.DS_Store").exists());
        // デバイスのフォルダ自体は、消さない（中のファイルも触らない）
        assert!(fixture.root.join(".DS_Store").exists());
    }

    #[test]
    fn test_is_conversion_temp_matches_only_our_names() {
        let id = uuid::Uuid::new_v4();
        assert!(is_conversion_temp(&format!(".{id}.converting.m4a")));
        assert!(!is_conversion_temp(&format!("{id}.converting.m4a")));
        assert!(!is_conversion_temp(&format!(".{id}.converting.mp3")));
        assert!(!is_conversion_temp(".song.converting.m4a"));
        assert!(!is_conversion_temp("01 One.m4a"));
    }

    /// 前の同期が異常終了して残った変換の途中のファイルは、変換した曲を置くフォルダから消す
    #[test]
    fn test_removes_leftover_conversion_files_from_the_folders_it_converts_into() {
        let fixture = Fixture::new();
        let leftover = format!(".{}.converting.m4a", uuid::Uuid::new_v4());
        let album = fixture.root.join("Artist/Album");
        let untouched = fixture.root.join("Other/Album");
        for dir in [&album, &untouched] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join(&leftover), "half").unwrap();
        }
        // 利用者のファイル（名前の形が違う）と、同じ名前のフォルダ
        fs::write(album.join(".mine.converting.m4a"), "mine").unwrap();
        let folder = format!(".{}.converting.m4a", uuid::Uuid::new_v4());
        fs::create_dir_all(album.join(&folder)).unwrap();
        let transcoded = |dest: &str| CopyOp {
            transcode: Some(Transcode { bitrate_kbps: 128 }),
            ..fixture.copy_op("t1", dest, "source")
        };
        let plan = SyncPlan {
            // まだないフォルダへ変換する曲があっても、失敗しない
            to_copy: vec![
                transcoded("Artist/Album/01 One.m4a"),
                transcoded("New/Album/01 Two.m4a"),
            ],
            ..SyncPlan::default()
        };
        let device = Device {
            root: &fixture.root,
            canonical_root: fixture.root.canonicalize().unwrap(),
            device_id: "device-1".to_string(),
            version: 1,
            files: BTreeMap::new(),
            playlists: BTreeMap::new(),
            extras: BTreeMap::new(),
        };

        remove_stale_conversions(&device, &plan);

        assert!(!album.join(&leftover).exists());
        assert!(album.join(".mine.converting.m4a").exists());
        assert!(album.join(&folder).is_dir());
        // 変換した曲を置かないフォルダは、見ない
        assert!(untouched.join(&leftover).exists());
    }

    /// Macの一時フォルダに残ったデコード済みの音声は、古いものだけを消す
    #[test]
    fn test_removes_only_old_decoded_files() {
        let dir = TempDir::new();
        let decoded = dir.path().join(format!("{}.caf", uuid::Uuid::new_v4()));
        let other = dir.path().join("notes.caf");
        fs::write(&decoded, "pcm").unwrap();
        fs::write(&other, "mine").unwrap();

        // 書かれたばかりのファイルは、実行中の変換のものかもしれない
        remove_stale_decodes(dir.path(), Duration::from_secs(3600));
        assert!(decoded.exists());

        remove_stale_decodes(dir.path(), Duration::ZERO);
        assert!(!decoded.exists());
        assert!(other.exists());
        // フォルダがなくても、失敗しない
        remove_stale_decodes(&dir.path().join("missing"), Duration::ZERO);
    }

    /// 変換した曲は、1曲ごとに管理ファイルへ記録する（次の曲の途中で止まっても、記録が残る。
    /// 記録のない変換済みの曲は、次の同期で引き継げず、別の名前でもう一度変換する）
    #[cfg(target_os = "macos")]
    #[test]
    fn test_transcoded_tracks_are_recorded_one_by_one() {
        if !crate::transcode::is_available() {
            return;
        }
        let fixture = Fixture::new();
        let transcoded = |track_id: &str, dest: &str| {
            let source = fixture.library.join(format!("{track_id}.flac"));
            fs::copy(crate::test_support::playback_fixture("flac.flac"), &source).unwrap();
            CopyOp {
                track_id: track_id.to_string(),
                source: source.to_str().unwrap().to_string(),
                dest: dest.to_string(),
                size: fs::metadata(&source).unwrap().len() as i64,
                modified_at: None,
                transcode: Some(Transcode { bitrate_kbps: 128 }),
                device_size: 1000,
                replaces: None,
                frees: 0,
            }
        };
        let plan = SyncPlan {
            to_copy: vec![
                transcoded("t1", "Artist/Album/01 One.m4a"),
                transcoded("t2", "Artist/Album/02 Two.m4a"),
            ],
            ..SyncPlan::default()
        };
        // 2曲目を始める時点で、デバイスに保存されている記録
        let mut recorded_before_second: Option<Vec<String>> = None;

        let outcome = execute_plan(
            &fixture.root,
            fixture.manifest(vec![]),
            &plan,
            &AtomicBool::new(false),
            &mut |progress| {
                if progress.current == 1 && recorded_before_second.is_none() {
                    recorded_before_second = Some(fixture.saved_paths());
                }
            },
        )
        .unwrap();

        assert_eq!(outcome.copied_count, 2, "{:?}", outcome.errors);
        assert_eq!(
            recorded_before_second.as_deref(),
            Some(&["Artist/Album/01 One.m4a".to_string()][..])
        );
    }
}
