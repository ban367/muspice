//! 自動のバックアップの、追加の保存先（利用者が選んだフォルダ。ADR-180）
//!
//! 自動のバックアップは、アプリのデータの`backups/`へ作る（`backup`）。追加の保存先を選んである時は、
//! `backups/`のいちばん新しい自動のバックアップを、そのフォルダにも写す。DBと同じディスクが壊れた時に、
//! 一緒に失わないようにするため。
//!
//! - **DBのロックを持たない**: 手元に作り終えたファイルを写すだけで、DBには触れない
//! - **ほかの処理を待たせない**: 外付けドライブ・ネットワーク上のフォルダは、応答しなくなることがある。
//!   フォルダに触れる処理は、専用のスレッドだけで行う。設定の画面に出す状態は、記録から返す
//! - **消すのは、このMacのこのアプリが、ここへ写したと確かめられるファイルだけ**: 名前と、中に書いた印
//!   （`backup_meta`の`kind`・`machine_id`）の両方を見る。確かめられないファイルは残す
//! - **書きかけのファイルは、別の名前にする**: `.`で始まり`.partial`で終わる名前に書き、書き終えたら
//!   名前を変える。途中で終わったものは、次に写す時に消す
//!
//! フォルダの場所と、写した記録は、アプリデータの`backup-folder.json`に持つ（`settings.json`には入れない。
//! 設定は、バックアップに含めて別のMacへ移すため）。

use crate::backup::{AUTO_BACKUP_KEEP, AutoBackup, BACKUP_EXTENSION, META_TABLE};
use crate::error::{AppError, AppResult};
use crate::settings::Language;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OpenFlags};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;

/// アプリデータの中の、追加の保存先の記録のファイル名
pub const RECORD_FILE_NAME: &str = "backup-folder.json";

/// 作れていないことを、通知で知らせるまでの時間（続けて失敗している長さ）
const OVERDUE_AFTER: SignedDuration = SignedDuration::from_hours(7 * 24);

/// 写し始めてから、応答がないと見なすまでの時間
///
/// 数十MBのファイルを写す時間としては、十分に長い。過ぎても、写す処理は止めない（進んでいれば、いつか
/// 終わる。止まったドライブでは、止める手段がない）。
const UNRESPONSIVE_AFTER: SignedDuration = SignedDuration::from_mins(30);

/// 一度に写す大きさ（この単位で、保存先が変えられていないかを確かめる）
const COPY_CHUNK_BYTES: usize = 1024 * 1024;

/// ファイル名の先頭（この後ろに、Macを見分ける値と日時が続く）
const FILE_PREFIX: &str = "Muspice-auto-";

/// 書きかけのファイルの名前の終わり
const PARTIAL_SUFFIX: &str = ".partial";

/// 写す前に印を書く、手元の一時ファイルの名前の先頭（`backups/`に置く）
const STAGED_PREFIX: &str = ".folder-copy-";

/// Macを見分ける値の長さ（16進数）
const MACHINE_ID_LENGTH: usize = 12;

/// 中に書く印のキーと、自動のバックアップを表す値
const META_KIND: &str = "kind";
const META_KIND_AUTO: &str = "auto";
const META_MACHINE_ID: &str = "machine_id";

/// 追加の保存先に、作れなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum BackupFolderProblem {
    /// フォルダが見つからない（ドライブが外れている・ネットワークにつながっていない）
    NotFound,
    /// フォルダに書き込めない（アクセス権がない・読み取り専用）
    NotWritable,
    /// 空き容量が足りない
    NoSpace,
    /// フォルダが応答しない（書き込みが終わらない）
    NotResponding,
    /// そのほか（内容はログに残す）
    Other,
}

/// 続けて作れていないこと
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BackupFolderFailure {
    pub problem: BackupFolderProblem,
    /// いつから作れていないか（続けて失敗した、最初の日時。RFC 3339）
    pub since: String,
}

/// 追加の保存先の状態（設定の画面に出す）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BackupFolderStatus {
    /// 選んであるフォルダ（なければnull）
    pub folder: Option<String>,
    /// このフォルダに最後に作れた日時（RFC 3339。まだ作れていなければnull）
    pub last_backup_at: Option<String>,
    /// 今、作っているか
    pub is_running: bool,
    /// 作れていない場合、その理由（最後に作れていればnull）
    pub failure: Option<BackupFolderFailure>,
}

/// 続けて作れていないことの記録
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FailureRecord {
    problem: BackupFolderProblem,
    since: String,
    /// 通知で知らせたか（1回だけ知らせる）
    #[serde(default)]
    notified: bool,
}

/// 追加の保存先の記録（`backup-folder.json`）
///
/// 読めない値の項目は、ないものとして扱う（新しい版が保存した値が1つあるだけで、選んだフォルダを
/// 失わない。`settings.json`と同じ考え方）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderRecord {
    /// 選んだフォルダ
    #[serde(default, deserialize_with = "readable_or_default")]
    folder: Option<PathBuf>,
    /// このMacを見分ける値（ランダム。ファイル名と、中の印に入れる）
    #[serde(default, deserialize_with = "readable_or_default")]
    machine_id: String,
    /// `machine_id`を決めたMac（OSが返す値。このファイルの外には出さない）
    #[serde(default, deserialize_with = "readable_or_default")]
    host_id: Option<String>,
    /// 最後に作れた日時
    #[serde(default, deserialize_with = "readable_or_default")]
    last_backup_at: Option<String>,
    /// 最後に写した、手元のバックアップの日時（ファイル名の`20261225-093000`）
    #[serde(default, deserialize_with = "readable_or_default")]
    last_source: Option<String>,
    #[serde(default, deserialize_with = "readable_or_default")]
    failure: Option<FailureRecord>,
}

fn readable_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl FolderRecord {
    /// 記録を、このMacで使える形にする
    ///
    /// 記録を作ったMacと今のMacが違えば（アプリのデータを別のMacへ写した時）、見分ける値を作り直す。
    /// 同じ値のままだと、2台が同じフォルダを使った時に、互いの世代を消し合うため。
    fn normalize(&mut self, host_id: Option<String>) {
        let is_other_mac = matches!((&self.host_id, &host_id), (Some(a), Some(b)) if a != b);
        if is_other_mac || !is_machine_id(&self.machine_id) {
            self.machine_id = new_machine_id();
            self.last_source = None;
        }
        self.host_id = host_id.or(self.host_id.take());
        if !self
            .folder
            .as_ref()
            .is_some_and(|folder| folder.is_absolute())
        {
            self.folder = None;
        }
        let has_since = self
            .failure
            .as_ref()
            .is_some_and(|failure| crate::datetime::parse_rfc3339(&failure.since).is_some());
        if !has_since {
            self.failure = None;
        }
    }

    /// 作れなかったことを記録し、通知で知らせる時ならtrueを返す（続けて失敗している間に1回だけ）
    fn record_failure(&mut self, problem: BackupFolderProblem, now: Timestamp) -> bool {
        let failure = self.failure.get_or_insert_with(|| FailureRecord {
            problem,
            since: crate::datetime::to_rfc3339(now),
            notified: false,
        });
        failure.problem = problem;
        let is_overdue = crate::datetime::parse_rfc3339(&failure.since)
            .is_some_and(|since| now.duration_since(since) >= OVERDUE_AFTER);
        let should_notify = is_overdue && !failure.notified;
        failure.notified |= should_notify;
        should_notify
    }
}

fn new_machine_id() -> String {
    let mut id = Uuid::new_v4().simple().to_string();
    id.truncate(MACHINE_ID_LENGTH);
    id
}

fn is_machine_id(value: &str) -> bool {
    value.len() == MACHINE_ID_LENGTH
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// このMacを表す、OSが返す値（取れなければNone）
#[cfg(target_os = "macos")]
fn host_id() -> Option<String> {
    let mut id = [0u8; 16];
    let timeout = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    // SAFETY: `id`は、書き込まれる16バイトの領域。`timeout`は、呼び出しの間だけ読まれる
    let result = unsafe { libc::gethostuuid(id.as_mut_ptr(), &timeout) };
    (result == 0).then(|| Uuid::from_bytes(id).to_string())
}

#[cfg(not(target_os = "macos"))]
fn host_id() -> Option<String> {
    None
}

/// 写している処理
struct Run {
    id: Uuid,
    /// 写している、手元のバックアップの日時
    source: String,
    started_at: Timestamp,
    /// 保存先を変えた・解除した時に立てる（写す処理は、気付いたところでやめる）
    cancel: Arc<AtomicBool>,
}

struct Inner {
    record: FolderRecord,
    run: Option<Run>,
}

/// 追加の保存先（Tauriの管理状態）
pub struct BackupFolderState {
    path: PathBuf,
    inner: Mutex<Inner>,
}

/// 写す処理に要るもの
struct CopyJob {
    id: Uuid,
    source: AutoBackup,
    folder: PathBuf,
    machine_id: String,
    cancel: Arc<AtomicBool>,
}

/// 追加の保存先を確かめて、次にすること
enum NextStep {
    Nothing,
    Copy(CopyJob),
    /// 続けて作れていないことを、通知で知らせる（このフォルダに）
    Notify(PathBuf),
}

impl BackupFolderState {
    /// 記録を読み込む（ない・読めない場合は、保存先を選んでいない状態）
    pub fn load(path: PathBuf) -> Self {
        Self::load_on(path, host_id())
    }

    fn load_on(path: PathBuf, host_id: Option<String>) -> Self {
        let stored = match fs::read_to_string(&path) {
            Ok(json) => serde_json::from_str::<FolderRecord>(&json)
                .inspect_err(|e| log::warn!("Cannot parse the backup folder record: {}", e))
                .ok(),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                log::warn!("Cannot read the backup folder record: {}", e);
                None
            }
        };
        let mut record = stored.clone().unwrap_or_default();
        record.normalize(host_id);
        // 見分ける値を作り直した時は、すぐに保存する（次の起動で、また別の値にしない）
        if stored.is_some_and(|stored| stored != record)
            && let Err(e) = write_record(&path, &record)
        {
            log::warn!("Cannot save the backup folder record: {}", e);
        }
        Self {
            path,
            inner: Mutex::new(Inner { record, run: None }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 今の状態（フォルダには触れない）
    pub fn status(&self) -> BackupFolderStatus {
        let inner = self.lock();
        BackupFolderStatus {
            folder: inner
                .record
                .folder
                .as_ref()
                .map(|folder| folder.to_string_lossy().into_owned()),
            last_backup_at: inner.record.last_backup_at.clone(),
            is_running: inner.run.is_some(),
            failure: inner
                .record
                .failure
                .as_ref()
                .map(|failure| BackupFolderFailure {
                    problem: failure.problem,
                    since: failure.since.clone(),
                }),
        }
    }

    /// 選んであるフォルダ
    pub fn folder(&self) -> Option<PathBuf> {
        self.lock().record.folder.clone()
    }

    /// 追加の保存先を変える（Noneで解除する）
    ///
    /// 前のフォルダに写している途中なら、やめさせる。前のフォルダにあるバックアップは消さない。
    /// 同じフォルダを選び直した時は、記録を残し、いちばん新しいバックアップがあるかを確かめ直させる。
    pub fn set_folder(&self, folder: Option<PathBuf>) -> AppResult<()> {
        let mut inner = self.lock();
        let is_same = folder == inner.record.folder;
        let record = FolderRecord {
            folder,
            last_source: None,
            last_backup_at: inner.record.last_backup_at.clone().filter(|_| is_same),
            failure: inner.record.failure.clone().filter(|_| is_same),
            machine_id: inner.record.machine_id.clone(),
            host_id: inner.record.host_id.clone(),
        };
        write_record(&self.path, &record)
            .map_err(|e| AppError::Io(format!("バックアップの保存先を保存できません: {}", e)))?;
        inner.record = record;
        if !is_same && let Some(run) = inner.run.take() {
            run.cancel.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// `latest`（手元のいちばん新しい自動のバックアップ）を写すかを決める
    ///
    /// すでに写してあれば、フォルダには触れない（1時間ごとの確認で、ドライブを起こさない）。写している
    /// 途中なら、重ねて始めない。長く終わらなければ、応答がないものとして記録する。
    fn next_step(&self, latest: AutoBackup, now: Timestamp) -> NextStep {
        let mut inner = self.lock();
        let Some(folder) = inner.record.folder.clone() else {
            return NextStep::Nothing;
        };
        if let Some(run) = &inner.run {
            if now.duration_since(run.started_at) < UNRESPONSIVE_AFTER {
                return NextStep::Nothing;
            }
            log::warn!("The backup folder is not responding: {}", folder.display());
            let should_notify = inner
                .record
                .record_failure(BackupFolderProblem::NotResponding, now);
            self.save(&inner.record);
            return if should_notify {
                NextStep::Notify(folder)
            } else {
                NextStep::Nothing
            };
        }
        if inner.record.last_source.as_deref() == Some(latest.timestamp.as_str()) {
            return NextStep::Nothing;
        }
        let run = Run {
            id: Uuid::new_v4(),
            source: latest.timestamp.clone(),
            started_at: now,
            cancel: Arc::default(),
        };
        let job = CopyJob {
            id: run.id,
            source: latest,
            folder,
            machine_id: inner.record.machine_id.clone(),
            cancel: run.cancel.clone(),
        };
        inner.run = Some(run);
        NextStep::Copy(job)
    }

    /// 写し終えた・写せなかったことを記録する（通知で知らせる時は、そのフォルダを返す）
    ///
    /// 写している間に保存先を変えた・解除した場合は、記録しない。
    fn finish(
        &self,
        run_id: Uuid,
        result: Result<(), CopyError>,
        now: Timestamp,
    ) -> Option<PathBuf> {
        let mut inner = self.lock();
        let run = inner.run.take_if(|run| run.id == run_id)?;
        let should_notify = match result {
            Ok(()) => {
                inner.record.last_backup_at = Some(crate::datetime::to_rfc3339(now));
                inner.record.last_source = Some(run.source);
                inner.record.failure = None;
                false
            }
            Err(error) => {
                log::warn!("Cannot copy the backup to the folder: {}", error.detail);
                inner.record.record_failure(error.problem, now)
            }
        };
        self.save(&inner.record);
        inner.record.folder.clone().filter(|_| should_notify)
    }

    /// 記録を保存する（失敗しても、起動している間は、持っている記録で続ける）
    fn save(&self, record: &FolderRecord) {
        if let Err(e) = write_record(&self.path, record) {
            log::warn!("Cannot save the backup folder record: {}", e);
        }
    }
}

fn write_record(path: &Path, record: &FolderRecord) -> io::Result<()> {
    let json = serde_json::to_string_pretty(record)?;
    crate::atomic_file::replace_file(path, &path.with_extension("json.tmp"), json.as_bytes())
}

/// 追加の保存先に、いちばん新しい自動のバックアップがなければ、別スレッドで写し始める
///
/// `latest`は、手元（`backups/`）のいちばん新しい自動のバックアップ。写し終わるのを待たない。
pub fn check(app: &AppHandle, latest: AutoBackup) {
    let state = app.state::<BackupFolderState>();
    let job = match state.next_step(latest, Timestamp::now()) {
        NextStep::Nothing => return,
        NextStep::Notify(folder) => return notify_overdue(app, &folder),
        NextStep::Copy(job) => job,
    };

    let run_id = job.id;
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("backup-folder".to_string())
        .spawn(move || {
            // パニックしても、写している途中のままにしない（次の確認で、やり直せるようにする）
            let result = catch_unwind(AssertUnwindSafe(|| copy_to_folder(&job)))
                .unwrap_or_else(|_| Err(CopyError::other("the copy panicked")));
            if result.is_ok() {
                log::info!("Copied automatic backup to {}", job.folder.display());
            }
            let overdue =
                worker
                    .state::<BackupFolderState>()
                    .finish(run_id, result, Timestamp::now());
            if let Some(folder) = overdue {
                notify_overdue(&worker, &folder);
            }
        });
    if let Err(e) = spawned {
        let error = CopyError::other(format!("cannot start the thread: {}", e));
        state.finish(run_id, Err(error), Timestamp::now());
    }
}

/// 続けて作れていないことを、OSの通知で知らせる
fn notify_overdue(app: &AppHandle, folder: &Path) {
    let (title, body) = overdue_message(crate::menu::current_language(app), folder);
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        log::warn!("Failed to show the backup folder notification: {}", e);
    }
}

fn overdue_message(language: Language, folder: &Path) -> (&'static str, String) {
    let folder = folder.display();
    match language {
        Language::Ja => (
            "バックアップを作れていません",
            format!(
                "追加の保存先「{folder}」に、7日以上、自動のバックアップを作れていません。設定の「ライブラリ」で確かめてください。"
            ),
        ),
        Language::En => (
            "Backups are not being saved",
            format!(
                "No automatic backup has been saved to the additional folder \"{folder}\" for 7 days or more. Check \"Library\" in Settings."
            ),
        ),
    }
}

/// 写せなかった理由
#[derive(Debug)]
struct CopyError {
    problem: BackupFolderProblem,
    /// ログに残す内容（英語）
    detail: String,
}

impl CopyError {
    fn other(detail: impl Into<String>) -> Self {
        Self {
            problem: BackupFolderProblem::Other,
            detail: detail.into(),
        }
    }

    /// 保存先のフォルダの読み書きの失敗を、理由に分ける
    fn in_folder(folder: &Path, operation: &str, error: &io::Error) -> Self {
        let problem = match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => BackupFolderProblem::NoSpace,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
                BackupFolderProblem::NotWritable
            }
            // 書いている途中で、ドライブが外れた
            _ if !folder.is_dir() => BackupFolderProblem::NotFound,
            _ => BackupFolderProblem::Other,
        };
        Self {
            problem,
            detail: format!("{} in {}: {}", operation, folder.display(), error),
        }
    }
}

/// 自動のバックアップを、追加の保存先へ写し、古い世代を消す
fn copy_to_folder(job: &CopyJob) -> Result<(), CopyError> {
    let folder = &job.folder;
    // なければ作らない（外れたドライブの場所に、フォルダを作ってしまわない）
    if !folder.is_dir() {
        return Err(CopyError {
            problem: BackupFolderProblem::NotFound,
            detail: format!("the folder is not found: {}", folder.display()),
        });
    }
    remove_leftovers(folder, |name| is_partial_name(name, &job.machine_id));

    let name = file_name(&job.machine_id, &job.source.timestamp);
    let target = folder.join(&name);
    match fs::symlink_metadata(&target) {
        // 写した後、記録する前に終わっていた
        Ok(_) if is_own_backup(&target, &job.machine_id) => {}
        Ok(_) => {
            return Err(CopyError::other(format!(
                "an unknown file has the same name: {}",
                target.display()
            )));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let staged = stage_marked_copy(job)?;
            let partial = folder.join(format!(".{}.{}{}", name, job.id.simple(), PARTIAL_SUFFIX));
            let written = write_file(&staged.0, &partial, &job.cancel)
                .and_then(|()| fs::rename(&partial, &target));
            if let Err(e) = written {
                fs::remove_file(&partial).ok();
                return Err(CopyError::in_folder(folder, "writing a backup", &e));
            }
            crate::atomic_file::sync_dir(folder);
        }
        Err(e) => return Err(CopyError::in_folder(folder, "checking a backup", &e)),
    }
    if !job.cancel.load(Ordering::Relaxed) {
        prune(folder, &job.machine_id);
    }
    Ok(())
}

/// 途中で終わった時も消す、一時ファイル
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

/// 自動のバックアップを手元で写し、このMacのこのアプリが作った印を書く
///
/// 壊れている場合は写さない（壊れたバックアップで、保存先の良い世代を押し出さない）。
fn stage_marked_copy(job: &CopyJob) -> Result<TempFile, CopyError> {
    let source = &job.source.path;
    let dir = source.parent().unwrap_or(source);
    remove_leftovers(dir, |name| name.starts_with(STAGED_PREFIX));
    let staged = TempFile(dir.join(format!(
        "{}{}{}",
        STAGED_PREFIX,
        job.id.simple(),
        PARTIAL_SUFFIX
    )));
    fs::copy(source, &staged.0)
        .map_err(|e| CopyError::other(format!("cannot copy {}: {}", source.display(), e)))?;
    mark_as_auto_backup(&staged.0, &job.machine_id)
        .map_err(|e| CopyError::other(format!("cannot mark {}: {}", source.display(), e)))?;
    Ok(staged)
}

fn mark_as_auto_backup(path: &Path, machine_id: &str) -> rusqlite::Result<()> {
    let conn = Connection::open(path)?;
    let check: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    if check != "ok" {
        return Err(rusqlite::Error::InvalidQuery);
    }
    conn.execute(
        &format!("INSERT OR REPLACE INTO {META_TABLE} (key, value) VALUES (?1, ?2), (?3, ?4)"),
        [META_KIND, META_KIND_AUTO, META_MACHINE_ID, machine_id],
    )?;
    conn.close().map_err(|(_, e)| e)
}

/// ファイルを写し、ディスクへ書き出す（`cancel`が立ったら、途中でやめて失敗にする）
fn write_file(source: &Path, dest: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let mut from = File::open(source)?;
    let mut to = OpenOptions::new().write(true).create_new(true).open(dest)?;
    let mut buffer = vec![0u8; COPY_CHUNK_BYTES];
    let ensure_not_cancelled = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("the backup folder was changed"));
        }
        Ok(())
    };
    let mut written = 0u64;
    loop {
        ensure_not_cancelled()?;
        let read = from.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        to.write_all(&buffer[..read])?;
        written += read as u64;
    }
    sync_file(&to)?;
    if to.metadata()?.len() != written {
        return Err(io::Error::other("the written file has a different size"));
    }
    ensure_not_cancelled()
}

/// ファイルをディスクへ書き出す
///
/// macOSの`sync_all`（`F_FULLFSYNC`）は、ネットワーク上のフォルダの種類によっては使えない。その時は、
/// 普通の`fsync`で書き出す（SQLiteと同じ）。
fn sync_file(file: &File) -> io::Result<()> {
    let result = file.sync_all();
    #[cfg(unix)]
    if result.is_err() {
        use std::os::fd::AsRawFd;
        // SAFETY: 開いているファイルの番号を渡すだけで、メモリには触れない
        if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
            return Ok(());
        }
    }
    result
}

/// 追加の保存先に作るファイルの名前（`Muspice-auto-1a2b3c4d5e6f-20261225-093000.muspicebackup`）
fn file_name(machine_id: &str, timestamp: &str) -> String {
    format!("{FILE_PREFIX}{machine_id}-{timestamp}.{BACKUP_EXTENSION}")
}

/// このMacが作った自動のバックアップの名前か
fn is_own_name(name: &str, machine_id: &str) -> bool {
    name.strip_prefix(FILE_PREFIX)
        .and_then(|rest| rest.strip_prefix(machine_id))
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_suffix(BACKUP_EXTENSION))
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(crate::backup::is_backup_timestamp)
}

/// このMacが書きかけたファイルの名前か
fn is_partial_name(name: &str, machine_id: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|rest| rest.strip_prefix(FILE_PREFIX))
        .and_then(|rest| rest.strip_prefix(machine_id))
        .is_some_and(|rest| rest.starts_with('-') && rest.ends_with(PARTIAL_SUFFIX))
}

/// このMacのこのアプリが、自動で作ったバックアップか（名前ではなく、中に書いた印で確かめる）
///
/// 読めないファイル・途中で切れたファイルは、確かめられないためfalse。
fn is_own_backup(path: &Path, machine_id: &str) -> bool {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }
    let read_marks = || -> rusqlite::Result<bool> {
        let conn = open_without_lock(path)?;
        let mark = |key: &str| {
            conn.query_row(
                &format!("SELECT value FROM {META_TABLE} WHERE key = ?1"),
                [key],
                |row| row.get::<_, String>(0),
            )
        };
        Ok(mark(META_KIND)? == META_KIND_AUTO && mark(META_MACHINE_ID)? == machine_id)
    };
    read_marks().unwrap_or(false)
}

/// ファイルのロックを使わずに、読むだけの接続を開く
///
/// ネットワーク上のフォルダでは、ロックを使えず、SQLiteで開けないことがある。書き終えたバックアップは
/// 変わらないため、ロックは要らない。
fn open_without_lock(path: &Path) -> rusqlite::Result<Connection> {
    let mut uri = String::from("file:");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'/' | b'-' | b'_' | b'.' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri.push_str("?immutable=1");
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI,
    )
}

/// 途中で終わった時に残った、書きかけのファイルを消す（消せなくても続ける）
fn remove_leftovers(dir: &Path, is_leftover: impl Fn(&str) -> bool) {
    for name in file_names(dir) {
        if is_leftover(&name)
            && let Err(e) = fs::remove_file(dir.join(&name))
        {
            log::warn!("Cannot remove an unfinished backup {}: {}", name, e);
        }
    }
}

fn file_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// このMacが作った古い世代を消す（新しい`AUTO_BACKUP_KEEP`件を残す）
///
/// 中の印を確かめられたファイルだけを数え、消す。消せなくても、バックアップは作れているため、失敗に
/// しない（次に作った時に、また消す）。
fn prune(folder: &Path, machine_id: &str) {
    let keep = AUTO_BACKUP_KEEP as usize;
    let mut names: Vec<String> = file_names(folder)
        .into_iter()
        .filter(|name| is_own_name(name, machine_id))
        .collect();
    if names.len() <= keep {
        return;
    }
    // 日時は桁をそろえてあるため、名前の順が日時の順
    names.sort_by(|a, b| b.cmp(a));
    let outdated = names
        .iter()
        .map(|name| folder.join(name))
        .filter(|path| is_own_backup(path, machine_id))
        .skip(keep);
    for path in outdated {
        if let Err(e) = fs::remove_file(&path) {
            log::warn!("Cannot remove an old backup {}: {}", path.display(), e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{BackupKind, BackupMeta, create_backup_in, inspect_backup, write_backup};
    use crate::test_support::TempDir;

    /// 手元の`backups/`・追加の保存先・記録の置き場所
    struct Setup {
        dir: TempDir,
        state: BackupFolderState,
    }

    impl Setup {
        /// 追加の保存先を選んだ状態
        fn new() -> Self {
            let dir = TempDir::new();
            fs::create_dir_all(dir.path().join("app/backups")).unwrap();
            let state = load(dir.path(), Some("mac-1"));
            let setup = Self { dir, state };
            // 名前に、URIで特別な意味を持つ文字を含むフォルダ
            fs::create_dir(setup.folder()).unwrap();
            setup.state.set_folder(Some(setup.folder())).unwrap();
            setup
        }

        fn backups(&self) -> PathBuf {
            self.dir.path().join("app/backups")
        }

        fn folder(&self) -> PathBuf {
            self.dir.path().join("外付け 50% #1?")
        }

        fn machine_id(&self) -> String {
            self.state.lock().record.machine_id.clone()
        }

        /// 手元に、自動のバックアップを作る
        fn local_backup(&self, timestamp: &str) -> AutoBackup {
            let path = self
                .backups()
                .join(format!("auto-{timestamp}.muspicebackup"));
            write_backup(&crate::db::open_in_memory(), &path, &meta()).unwrap();
            AutoBackup {
                path,
                timestamp: timestamp.to_string(),
            }
        }

        /// 確かめて、写す（`check`の、スレッドを使わない形）。通知するフォルダを返す
        fn run(&self, latest: &AutoBackup, now: Timestamp) -> Option<PathBuf> {
            match self.state.next_step(latest.clone(), now) {
                NextStep::Nothing => None,
                NextStep::Notify(folder) => Some(folder),
                NextStep::Copy(job) => self.state.finish(job.id, copy_to_folder(&job), now),
            }
        }

        fn copied_path(&self, timestamp: &str) -> PathBuf {
            self.folder().join(file_name(&self.machine_id(), timestamp))
        }

        fn problem(&self) -> Option<BackupFolderProblem> {
            self.state.status().failure.map(|failure| failure.problem)
        }
    }

    fn load(dir: &Path, host_id: Option<&str>) -> BackupFolderState {
        BackupFolderState::load_on(
            dir.join("app").join(RECORD_FILE_NAME),
            host_id.map(str::to_string),
        )
    }

    fn meta() -> BackupMeta<'static> {
        BackupMeta {
            app_version: "0.1.0",
            settings_json: Some("{}"),
        }
    }

    fn at(value: &str) -> Timestamp {
        value.parse().unwrap()
    }

    fn sorted_names(dir: &Path) -> Vec<String> {
        let mut names = file_names(dir);
        names.sort();
        names
    }

    /// `machine_id`のMacが作った印の付いたバックアップを作る
    fn marked_backup(path: &Path, machine_id: &str) {
        write_backup(&crate::db::open_in_memory(), path, &meta()).unwrap();
        mark_as_auto_backup(path, machine_id).unwrap();
    }

    /// 手元のバックアップを写し、復元できるファイルにする。写し終えたら、次の日まで触れない
    #[test]
    fn test_copies_the_latest_backup_to_the_folder() {
        let setup = Setup::new();
        let latest = setup.local_backup("20261225-093000");
        let original = fs::read(&latest.path).unwrap();
        assert_eq!(setup.state.status().last_backup_at, None);

        assert_eq!(setup.run(&latest, at("2026-12-25T01:00:00Z")), None);

        let copied = setup.copied_path("20261225-093000");
        assert_eq!(
            sorted_names(&setup.folder()),
            [copied.file_name().unwrap().to_str().unwrap()]
        );
        let info = inspect_backup(&copied).unwrap();
        assert!(info.includes_settings);
        assert!(is_own_backup(&copied, &setup.machine_id()));
        // 手元のファイルは変えず、一時ファイルを残さない
        assert_eq!(fs::read(&latest.path).unwrap(), original);
        assert_eq!(
            sorted_names(&setup.backups()),
            ["auto-20261225-093000.muspicebackup"]
        );
        let status = setup.state.status();
        assert_eq!(
            status.last_backup_at.as_deref(),
            Some("2026-12-25T01:00:00+00:00")
        );
        assert!(!status.is_running && status.failure.is_none());

        // 写してあるものは、フォルダを確かめ直さない（起動し直しても同じ）
        let restarted = load(setup.dir.path(), Some("mac-1"));
        for state in [&setup.state, &restarted] {
            assert!(matches!(
                state.next_step(latest.clone(), at("2026-12-25T02:00:00Z")),
                NextStep::Nothing
            ));
        }
        // 次の日の分は写す
        let next = setup.local_backup("20261226-093000");
        setup.run(&next, at("2026-12-26T01:00:00Z"));
        assert_eq!(sorted_names(&setup.folder()).len(), 2);
    }

    /// 消すのは、このMacが作ったと、名前と中の印の両方で確かめられる古い世代だけ
    #[test]
    fn test_prune_removes_only_verified_backups_of_this_mac() {
        let setup = Setup::new();
        let folder = setup.folder();
        let machine_id = setup.machine_id();
        let other_mac = "0123456789ab";
        for day in 1..=8 {
            marked_backup(
                &setup.copied_path(&format!("202612{day:02}-120000")),
                &machine_id,
            );
            marked_backup(
                &folder.join(file_name(other_mac, &format!("202612{day:02}-120000"))),
                other_mac,
            );
        }
        // 名前はこのMacのものだが、中身を確かめられないもの（どれも、残す世代より古い）
        let text = setup.copied_path("20261101-120000");
        fs::write(&text, "x".repeat(4096)).unwrap();
        let unmarked = setup.copied_path("20261102-120000");
        write_backup(&crate::db::open_in_memory(), &unmarked, &meta()).unwrap();
        let from_other_mac = setup.copied_path("20261103-120000");
        marked_backup(&from_other_mac, other_mac);
        let truncated = setup.copied_path("20261104-120000");
        marked_backup(&truncated, &machine_id);
        let bytes = fs::read(&truncated).unwrap();
        fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
        // 中の印はこのMacのものだが、利用者が名前を変えたもの
        let renamed = folder.join("年末のバックアップ.muspicebackup");
        marked_backup(&renamed, &machine_id);
        // 手動のバックアップと、アプリのデータの自動のバックアップを利用者が写したもの
        let manual = folder.join("Muspiceのバックアップ 2026-01-01.muspicebackup");
        write_backup(&crate::db::open_in_memory(), &manual, &meta()).unwrap();
        let copied_by_user = folder.join("auto-20260101-120000.muspicebackup");
        write_backup(&crate::db::open_in_memory(), &copied_by_user, &meta()).unwrap();

        let latest = setup.local_backup("20261225-093000");
        setup.run(&latest, at("2026-12-25T01:00:00Z"));

        for day in 1..=8 {
            let timestamp = format!("202612{day:02}-120000");
            // このMacの分は、今回の1つと合わせて7世代を残す
            assert_eq!(setup.copied_path(&timestamp).exists(), day >= 3, "{day}");
            assert!(folder.join(file_name(other_mac, &timestamp)).exists());
        }
        assert!(setup.copied_path("20261225-093000").exists());
        for kept in [
            text,
            unmarked,
            from_other_mac,
            truncated,
            renamed,
            manual,
            copied_by_user,
        ] {
            assert!(kept.exists(), "{}", kept.display());
        }
    }

    /// フォルダが見つからない間は、フォルダを作らずに記録し、見つかったら写す
    #[test]
    fn test_retries_while_the_folder_is_missing() {
        let setup = Setup::new();
        let latest = setup.local_backup("20261225-093000");
        fs::remove_dir(setup.folder()).unwrap();

        setup.run(&latest, at("2026-12-25T01:00:00Z"));
        assert!(!setup.folder().exists());
        setup.run(&latest, at("2026-12-25T02:00:00Z"));
        assert_eq!(
            setup.state.status().failure,
            Some(BackupFolderFailure {
                problem: BackupFolderProblem::NotFound,
                // 続けて失敗した、最初の日時
                since: "2026-12-25T01:00:00+00:00".to_string(),
            })
        );

        fs::create_dir(setup.folder()).unwrap();
        setup.run(&latest, at("2026-12-25T03:00:00Z"));
        assert!(setup.copied_path("20261225-093000").exists());
        assert_eq!(setup.problem(), None);
    }

    /// 7日続けて作れていなければ、1回だけ知らせる（起動し直しても、重ねて知らせない）
    #[test]
    fn test_notifies_once_after_seven_days_of_failures() {
        let setup = Setup::new();
        let latest = setup.local_backup("20261225-093000");
        fs::remove_dir(setup.folder()).unwrap();

        assert_eq!(setup.run(&latest, at("2026-12-01T00:00:00Z")), None);
        assert_eq!(setup.run(&latest, at("2026-12-07T23:00:00Z")), None);
        assert_eq!(
            setup.run(&latest, at("2026-12-08T00:00:00Z")),
            Some(setup.folder())
        );
        assert_eq!(setup.run(&latest, at("2026-12-08T01:00:00Z")), None);
        let restarted = Setup {
            state: load(setup.dir.path(), Some("mac-1")),
            dir: setup.dir,
        };
        assert_eq!(restarted.run(&latest, at("2026-12-20T00:00:00Z")), None);

        // 作れたら、数え直す
        fs::create_dir(restarted.folder()).unwrap();
        assert_eq!(restarted.run(&latest, at("2026-12-21T00:00:00Z")), None);
        fs::remove_dir_all(restarted.folder()).unwrap();
        let next = restarted.local_backup("20261226-093000");
        assert_eq!(restarted.run(&next, at("2026-12-22T00:00:00Z")), None);
        assert_eq!(
            restarted.run(&next, at("2026-12-29T00:00:00Z")),
            Some(restarted.folder())
        );
    }

    /// 写し終わらない間は、重ねて始めない。長く終わらなければ、応答がないものとして知らせる
    #[test]
    fn test_unresponsive_folder_is_reported_without_starting_again() {
        let setup = Setup::new();
        let latest = setup.local_backup("20261225-093000");
        let NextStep::Copy(job) = setup
            .state
            .next_step(latest.clone(), at("2026-12-01T00:00:00Z"))
        else {
            panic!("the copy should start");
        };
        assert!(setup.state.status().is_running);

        assert_eq!(setup.run(&latest, at("2026-12-01T00:10:00Z")), None);
        assert_eq!(setup.problem(), None);
        assert_eq!(setup.run(&latest, at("2026-12-01T01:00:00Z")), None);
        assert_eq!(setup.problem(), Some(BackupFolderProblem::NotResponding));
        assert_eq!(
            setup.run(&latest, at("2026-12-08T01:00:00Z")),
            Some(setup.folder())
        );
        assert_eq!(setup.run(&latest, at("2026-12-08T02:00:00Z")), None);

        // 遅れて終わったら、作れたことにする
        setup
            .state
            .finish(job.id, copy_to_folder(&job), at("2026-12-08T03:00:00Z"));
        let status = setup.state.status();
        assert!(!status.is_running && status.failure.is_none());
        assert!(status.last_backup_at.is_some());
    }

    /// 保存先を変えたら、前のフォルダに写すのをやめ、その結果は記録しない
    #[test]
    fn test_changing_the_folder_cancels_the_running_copy() {
        let setup = Setup::new();
        let first = setup.local_backup("20261224-093000");
        setup.run(&first, at("2026-12-24T01:00:00Z"));
        let latest = setup.local_backup("20261225-093000");
        let NextStep::Copy(job) = setup
            .state
            .next_step(latest.clone(), at("2026-12-25T01:00:00Z"))
        else {
            panic!("the copy should start");
        };

        let other = setup.dir.path().join("other");
        fs::create_dir(&other).unwrap();
        setup.state.set_folder(Some(other.clone())).unwrap();
        // 前のフォルダに作った日時は、引き継がない
        assert_eq!(
            setup.state.status(),
            BackupFolderStatus {
                folder: Some(other.to_string_lossy().into_owned()),
                last_backup_at: None,
                is_running: false,
                failure: None,
            }
        );
        // 前のコピーが止まったままでも、新しい保存先に写せる
        setup.run(&latest, at("2026-12-25T01:01:00Z"));
        assert_eq!(file_names(&other).len(), 1);

        let result = copy_to_folder(&job);
        assert!(result.is_err());
        let before = setup.state.status();
        assert_eq!(
            setup
                .state
                .finish(job.id, result, at("2026-12-25T01:02:00Z")),
            None
        );
        assert_eq!(setup.state.status(), before);

        // 解除しても、フォルダにあるバックアップは消さない。前のフォルダにも、書きかけは残らない
        setup.state.set_folder(None).unwrap();
        assert_eq!(setup.state.status().folder, None);
        assert_eq!(file_names(&other).len(), 1);
        assert_eq!(
            sorted_names(&setup.folder()),
            [file_name(&setup.machine_id(), "20261224-093000")]
        );
        assert!(matches!(
            setup.state.next_step(latest, at("2026-12-25T02:00:00Z")),
            NextStep::Nothing
        ));
    }

    /// 途中で終わった時の書きかけのファイルは、次に写す時に消す（ほかのMacの分は残す）
    #[test]
    fn test_unfinished_copies_of_this_mac_are_removed() {
        let setup = Setup::new();
        let folder = setup.folder();
        let own = folder.join(format!(
            ".{}.0123.partial",
            file_name(&setup.machine_id(), "20261220-093000")
        ));
        let other = folder.join(format!(
            ".{}.0123.partial",
            file_name("0123456789ab", "20261220-093000")
        ));
        let staged = setup.backups().join(".folder-copy-0123.partial");
        for path in [&own, &other, &staged] {
            fs::write(path, "partial").unwrap();
        }

        let latest = setup.local_backup("20261225-093000");
        setup.run(&latest, at("2026-12-25T01:00:00Z"));

        assert!(!own.exists());
        assert!(!staged.exists());
        assert!(other.exists());
        assert!(setup.copied_path("20261225-093000").exists());
    }

    /// 手元のバックアップが壊れていれば写さない。同じ名前の、確かめられないファイルは置き換えない
    #[test]
    fn test_damaged_source_and_unknown_file_are_not_touched() {
        let setup = Setup::new();
        let damaged = setup.local_backup("20261224-093000");
        let bytes = fs::read(&damaged.path).unwrap();
        fs::write(&damaged.path, &bytes[..bytes.len() / 2]).unwrap();
        setup.run(&damaged, at("2026-12-24T01:00:00Z"));
        assert_eq!(setup.problem(), Some(BackupFolderProblem::Other));
        assert!(file_names(&setup.folder()).is_empty());
        assert_eq!(file_names(&setup.backups()).len(), 1);

        let latest = setup.local_backup("20261225-093000");
        let existing = setup.copied_path("20261225-093000");
        fs::write(&existing, "unknown").unwrap();
        setup.run(&latest, at("2026-12-25T01:00:00Z"));
        assert_eq!(setup.problem(), Some(BackupFolderProblem::Other));
        assert_eq!(fs::read_to_string(&existing).unwrap(), "unknown");

        // このMacが写したものと確かめられれば、写し終えていたことにする
        fs::remove_file(&existing).unwrap();
        marked_backup(&existing, &setup.machine_id());
        setup.run(&latest, at("2026-12-25T02:00:00Z"));
        assert_eq!(setup.problem(), None);
    }

    /// 復元の前の退避などは、写す対象にしない（自動のバックアップだけを写す）
    #[test]
    fn test_only_auto_backups_are_copied() {
        let setup = Setup::new();
        create_backup_in(
            &setup.backups(),
            BackupKind::BeforeRestore,
            &crate::db::open_in_memory(),
            &meta(),
        )
        .unwrap();
        assert_eq!(crate::backup::latest_auto_backup(&setup.backups()), None);
    }

    #[test]
    fn test_folder_errors_are_classified() {
        let dir = TempDir::new();
        let missing = dir.path().join("missing");
        let problem = |folder: &Path, kind: ErrorKind| {
            CopyError::in_folder(folder, "writing", &io::Error::from(kind)).problem
        };
        assert_eq!(
            problem(dir.path(), ErrorKind::StorageFull),
            BackupFolderProblem::NoSpace
        );
        for kind in [ErrorKind::PermissionDenied, ErrorKind::ReadOnlyFilesystem] {
            assert_eq!(problem(dir.path(), kind), BackupFolderProblem::NotWritable);
        }
        assert_eq!(
            problem(dir.path(), ErrorKind::Other),
            BackupFolderProblem::Other
        );
        // 書いている途中で外れた
        assert_eq!(
            problem(&missing, ErrorKind::Other),
            BackupFolderProblem::NotFound
        );
    }

    /// アプリのデータを別のMacへ写したら、見分ける値を作り直す（互いの世代を消し合わない）
    #[test]
    fn test_machine_id_is_renewed_on_another_mac() {
        let setup = Setup::new();
        let latest = setup.local_backup("20261225-093000");
        setup.run(&latest, at("2026-12-25T01:00:00Z"));
        let first_id = setup.machine_id();
        assert!(is_machine_id(&first_id));

        let id_on = |host: Option<&str>| {
            load(setup.dir.path(), host)
                .lock()
                .record
                .machine_id
                .clone()
        };
        // 同じMac・OSから値を取れない時は、変えない
        assert_eq!(id_on(Some("mac-1")), first_id);
        assert_eq!(id_on(None), first_id);

        let moved = load(setup.dir.path(), Some("mac-2"));
        assert_eq!(moved.status().folder, setup.state.status().folder);
        let moved_id = moved.lock().record.machine_id.clone();
        assert_ne!(moved_id, first_id);
        // 新しい値でも、いちばん新しいバックアップを写す
        assert!(matches!(
            moved.next_step(latest, at("2026-12-25T02:00:00Z")),
            NextStep::Copy(_)
        ));
        // 作り直した値は保存してあり、次の起動で変わらない
        assert_eq!(id_on(Some("mac-2")), moved_id);
    }

    /// 読めない値の項目だけを、ないものとして扱う（選んだフォルダは失わない）
    #[test]
    fn test_unreadable_record_values_are_ignored() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.path().join("app")).unwrap();
        let path = dir.path().join("app").join(RECORD_FILE_NAME);
        assert_eq!(load(dir.path(), None).status().folder, None);
        // 選ぶまで、記録は作らない
        assert!(!path.exists());

        fs::write(
            &path,
            r#"{ "folder": "/Volumes/Backup", "machineId": "../../evil", "lastBackupAt": 5,
                 "failure": { "problem": "futureProblem", "since": "2026-12-01T00:00:00Z" },
                 "futureItem": true }"#,
        )
        .unwrap();
        let state = load(dir.path(), None);
        assert_eq!(
            state.status(),
            BackupFolderStatus {
                folder: Some("/Volumes/Backup".to_string()),
                last_backup_at: None,
                is_running: false,
                failure: None,
            }
        );
        assert!(is_machine_id(&state.lock().record.machine_id));

        fs::write(&path, "{ broken").unwrap();
        assert_eq!(load(dir.path(), None).status().folder, None);
    }

    /// 名前から、このMacの自動のバックアップと、書きかけのファイルを見分ける
    #[test]
    fn test_own_names() {
        let id = "1a2b3c4d5e6f";
        let name = file_name(id, "20261225-093000");
        assert_eq!(
            name,
            "Muspice-auto-1a2b3c4d5e6f-20261225-093000.muspicebackup"
        );
        assert!(is_own_name(&name, id));
        assert!(!is_own_name(&name, "0123456789ab"));
        for other in [
            "auto-20261225-093000.muspicebackup",
            "Muspice-auto-1a2b3c4d5e6f-20261225-093000 2.muspicebackup",
            "Muspice-auto-1a2b3c4d5e6f-2026-12-25-0930.muspicebackup",
            "Muspice-auto-1a2b3c4d5e6f-20261225-093000.muspicebackup.partial",
            ".Muspice-auto-1a2b3c4d5e6f-20261225-093000.muspicebackup",
        ] {
            assert!(!is_own_name(other, id), "{other}");
        }
        assert!(is_partial_name(&format!(".{name}.0123.partial"), id));
        assert!(!is_partial_name(
            &format!(".{name}.0123.partial"),
            "0123456789ab"
        ));
        assert!(!is_partial_name(&name, id));
    }

    /// OSから、このMacを表す値を取れて、呼ぶたびに同じ
    #[cfg(target_os = "macos")]
    #[test]
    fn test_host_id_is_stable() {
        let id = host_id();
        assert!(id.is_some());
        assert_eq!(id, host_id());
    }
}
