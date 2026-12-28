//! ライブラリフォルダの変更の自動反映
//!
//! 設定に応じて、次のタイミングでライブラリフォルダを再スキャンする（手動の再スキャンと同じ処理）。
//!
//! - アプリの起動時（自動反映のどちらかが有効な場合。起動直後の表示を妨げないよう少し待つ）
//! - 一定の間隔ごと（`library_scan_interval_minutes`）
//! - フォルダ内のファイルの変更の通知を受けたとき（`watch_library_folders`）。
//!   短時間に続いた変更はまとめて、変更のあったフォルダだけを再スキャンする。読み飛ばす場所
//!   （隠しフォルダ・ゴミ箱・パッケージ・読み込まないフォルダ）の中だけの変更では、再スキャンしない
//!   OSが変更を取りこぼしたかもしれないという通知を受けたときは、すべてのフォルダを再スキャンする
//!
//! フォルダが見つからない場合（外付けドライブが外れているなど）は何もしない。
//! ライブラリが変わった場合は、再スキャンの処理が`LibraryChanged`イベントを送る。
//!
//! どのライブラリフォルダにも属さない曲（ファイルを選んで取り込んだ曲など）も、同じタイミングで
//! ファイルを確かめる（`rescan_outside`。ADR-084）。監視は、それらの曲のフォルダを、中のフォルダを
//! 含めずに行う。確かめるのは登録済みの曲だけで、そのフォルダの新しいファイルは取り込まない。

use crate::commands::{rescan_folder, rescan_outside};
use crate::error::AppResult;
use crate::library::{ScanExclusions, is_supported_audio_file};
use crate::library_folder::{
    FolderRecord, find_all_folders, outside_tracks, scan_exclusions, track_path_prefix,
};
use crate::repository::{count_tracks_under, find_all_track_file_states};
use crate::settings::{Settings, SettingsState};
use crate::sidecar::is_sidecar_name;
use crate::state::AppState;
use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, Debouncer, new_debouncer};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// フォルダの変更の通知をまとめる時間（この間に続いた変更は1回の再スキャンにする）
const WATCH_DEBOUNCE: Duration = Duration::from_secs(3);

/// 起動時の再スキャンを始めるまでの待ち時間
const STARTUP_SCAN_DELAY: Duration = Duration::from_secs(5);

/// ライブラリフォルダの自動反映（Tauriの状態として管理する）
#[derive(Default)]
pub struct LibrarySync {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// 定期的な再スキャンの間隔（分。0は再スキャンしない）
    interval_minutes: u32,
    /// 定期的な再スキャンのスレッドへの送信側（落とすとスレッドが止まる）
    timer: Option<mpsc::Sender<()>>,
    /// 設定でフォルダの監視が有効か
    watch_enabled: bool,
    /// フォルダの監視（落とすと止まる。有効でも、作れなかった場合はない）
    watcher: Option<Debouncer<RecommendedWatcher>>,
    /// 監視しているフォルダ（ライブラリフォルダ。中のフォルダも含めて監視する）
    watched: HashSet<PathBuf>,
    /// 監視している、ライブラリフォルダの外の曲のフォルダ（中のフォルダは含めない）
    watched_outside: HashSet<PathBuf>,
}

impl LibrarySync {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        // 守るのは監視・タイマーの持ち主だけのため、途中でパニックしたスレッドがあっても続ける
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 保存されている設定を反映する（定期的な再スキャンとフォルダの監視を、必要に応じて開始・停止する）
    ///
    /// 設定は呼んだ時点の保存済みの値を読む（設定の保存が続き、反映の順序が入れ替わっても、
    /// 最後に保存した設定になる）。監視を始めるときは、フォルダの数によって時間がかかるため、
    /// 非同期処理の中では呼ばない。
    pub fn apply_saved_settings(&self, app: &AppHandle) {
        let mut inner = self.lock();
        let settings = match app.state::<SettingsState>().get() {
            Ok(settings) => settings,
            Err(e) => {
                log::error!(
                    "Cannot load settings; leaving library folder auto-sync unchanged: {}",
                    e
                );
                return;
            }
        };
        apply_settings(app, &mut inner, &settings);
    }

    /// 監視するフォルダを、記録しているライブラリフォルダに合わせる
    ///
    /// フォルダの追加・削除の後と、定期的な再スキャンのたびに呼ぶ（外れていた外付けドライブが
    /// つながった場合など、監視を始めた時点で見つからなかったフォルダも監視する）。
    /// 監視を作れていなければ作り直す。時間がかかることがあるため、非同期処理の中では呼ばない。
    pub fn refresh_watches(&self, app: &AppHandle) {
        let mut inner = self.lock();
        if inner.watch_enabled {
            ensure_watching(app, &mut inner);
        }
    }
}

/// 設定を反映する（`LibrarySync::apply_saved_settings`の本体）
fn apply_settings(app: &AppHandle, inner: &mut Inner, settings: &Settings) {
    if inner.interval_minutes != settings.library_scan_interval_minutes {
        // 前のスレッドは送信側を落とすと止まる
        inner.timer = None;
        inner.interval_minutes = settings.library_scan_interval_minutes;
        if inner.interval_minutes > 0 {
            let interval = Duration::from_secs(u64::from(inner.interval_minutes) * 60);
            inner.timer = Some(spawn_timer(app.clone(), interval));
            log::info!(
                "Rescanning library folders every {} minutes",
                inner.interval_minutes
            );
        }
    }

    inner.watch_enabled = settings.watch_library_folders;
    if inner.watch_enabled {
        ensure_watching(app, inner);
    } else if inner.watcher.take().is_some() {
        inner.watched.clear();
        log::info!("Stopped watching library folders");
    }
}

/// 監視を（なければ作って）記録しているライブラリフォルダに合わせる
///
/// 監視を作れなかった場合（OSの監視の数の上限など）は、次に呼ばれたとき（フォルダの追加・削除、
/// 定期的な再スキャン、設定の保存）に作り直す。
fn ensure_watching(app: &AppHandle, inner: &mut Inner) {
    if inner.watcher.is_none() {
        inner.watcher = create_watcher(app);
        inner.watched.clear();
        inner.watched_outside.clear();
    }
    update_watches(app, inner);
}

/// アプリの起動時に呼ぶ: 設定を反映し、自動反映が有効なら全フォルダを再スキャンする
///
/// 起動を遅らせないよう、別スレッドで行う。
pub fn start(app: &AppHandle) {
    let app = app.clone();
    spawn_named("library-sync-start", move || {
        let settings = match app.state::<SettingsState>().get() {
            Ok(settings) => settings,
            Err(e) => {
                log::error!(
                    "Cannot load settings; not starting library folder auto-sync: {}",
                    e
                );
                return;
            }
        };
        app.state::<LibrarySync>().apply_saved_settings(&app);
        if settings.auto_sync_enabled() {
            thread::sleep(STARTUP_SCAN_DELAY);
            rescan_all_folders(&app, "startup");
        }
    });
}

/// 名前付きのスレッドを起動する（失敗はログに残す）
fn spawn_named(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = thread::Builder::new().name(name.to_string()).spawn(f) {
        log::error!("Failed to spawn thread ({}): {}", name, e);
    }
}

/// 一定の間隔で全フォルダを再スキャンするスレッドを起動する
///
/// 返す送信側を落とす（設定が変わる）と、待っている間にスレッドが止まる。
fn spawn_timer(app: AppHandle, interval: Duration) -> mpsc::Sender<()> {
    let (stop, stopped) = mpsc::channel::<()>();
    spawn_named("library-scan-timer", move || {
        while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(interval) {
            app.state::<LibrarySync>().refresh_watches(&app);
            rescan_all_folders(&app, "periodic");
        }
    });
    stop
}

/// 変更の通知から決まる、再スキャンの対象
#[derive(Debug, PartialEq)]
enum WatchAction {
    /// 変更のあったパス（そのパスのあるフォルダだけを再スキャンする）
    Changed(Vec<PathBuf>),
    /// 監視しているすべて
    All,
}

/// 変更の通知から、再スキャンの対象を決める
///
/// OSが変更を取りこぼしたかもしれない時（`Rescan`。通知が多すぎてあふれた時など）は、どのパスが
/// 変わったかが分からないため、すべてを確かめる。今後足される種類の通知も、同じに扱う。
fn watch_action(batch: DebouncedEventBatch) -> WatchAction {
    match batch {
        DebouncedEventBatch::Events(events) => {
            WatchAction::Changed(events.into_iter().map(|event| event.path).collect())
        }
        _ => WatchAction::All,
    }
}

/// フォルダの監視を作る（変更の通知はまとめてから、変更のあったフォルダを再スキャンする）
fn create_watcher(app: &AppHandle) -> Option<Debouncer<RecommendedWatcher>> {
    let ignored = app_directories(app);
    let handler_app = app.clone();
    let handler = move |result: DebounceEventResult| match result.map(watch_action) {
        Ok(WatchAction::Changed(paths)) => rescan_changed_folders(&handler_app, &paths, &ignored),
        Ok(WatchAction::All) => {
            log::warn!("The folder watcher may have missed changes; rescanning all folders");
            rescan_all_folders(&handler_app, "missed file changes");
        }
        Err(e) => log::warn!("Folder watcher error: {}", e),
    };

    match new_debouncer(WATCH_DEBOUNCE, handler) {
        Ok(watcher) => {
            log::info!("Started watching library folders");
            Some(watcher)
        }
        Err(e) => {
            log::error!("Failed to start the folder watcher: {}", e);
            None
        }
    }
}

/// 監視するフォルダを、記録しているライブラリフォルダ（今見つかるもの）に合わせる
fn update_watches(app: &AppHandle, inner: &mut Inner) {
    let Some(watcher) = inner.watcher.as_mut() else {
        return;
    };
    let folders = match app.state::<AppState>().with_db(|db| find_all_folders(db)) {
        Ok(folders) => folders,
        Err(e) => {
            log::error!("Failed to get library folders to watch: {}", e);
            return;
        }
    };
    let wanted: HashSet<PathBuf> = folders
        .into_iter()
        .map(|folder| PathBuf::from(folder.path))
        .filter(|path| path.is_dir())
        .collect();

    for path in inner.watched.difference(&wanted) {
        // 外れたドライブなどは、OSの側で監視が終わっていることがある
        if let Err(e) = watcher.watcher().unwatch(path) {
            log::debug!("Failed to unwatch folder: {}: {}", path.display(), e);
        }
    }
    let mut watched = HashSet::new();
    for path in wanted {
        if inner.watched.contains(&path) {
            watched.insert(path);
            continue;
        }
        match watcher.watcher().watch(&path, RecursiveMode::Recursive) {
            Ok(()) => {
                log::info!("Watching folder: {}", path.display());
                watched.insert(path);
            }
            Err(e) => log::warn!("Failed to watch folder: {}: {}", path.display(), e),
        }
    }
    inner.watched = watched;

    // ライブラリフォルダの外の曲のフォルダ（中のフォルダは含めない）
    let wanted_outside = outside_track_folders(app);
    for path in inner.watched_outside.difference(&wanted_outside) {
        if let Err(e) = watcher.watcher().unwatch(path) {
            log::debug!("Failed to unwatch folder: {}: {}", path.display(), e);
        }
    }
    let mut watched_outside = HashSet::new();
    for path in wanted_outside {
        if inner.watched_outside.contains(&path) {
            watched_outside.insert(path);
            continue;
        }
        match watcher.watcher().watch(&path, RecursiveMode::NonRecursive) {
            Ok(()) => {
                log::debug!(
                    "Watching folder of tracks outside library folders: {}",
                    path.display()
                );
                watched_outside.insert(path);
            }
            Err(e) => log::warn!("Failed to watch folder: {}: {}", path.display(), e),
        }
    }
    inner.watched_outside = watched_outside;
}

/// ライブラリフォルダの外の曲がある、今見つかるフォルダ
fn outside_track_folders(app: &AppHandle) -> HashSet<PathBuf> {
    let tracks = app.state::<AppState>().with_db(|db| {
        let folders = find_all_folders(db)?;
        Ok(outside_tracks(find_all_track_file_states(db)?, &folders))
    });
    match tracks {
        Ok(tracks) => tracks
            .iter()
            .filter_map(|track| Path::new(&track.file_path).parent().map(Path::to_path_buf))
            .collect::<HashSet<_>>()
            .into_iter()
            .filter(|path| path.is_dir())
            .collect(),
        Err(e) => {
            log::error!(
                "Failed to get tracks outside library folders to watch: {}",
                e
            );
            HashSet::new()
        }
    }
}

/// アプリのデータ（DB・ログなど）のフォルダ
///
/// ライブラリフォルダの中にあると、再スキャンでの書き込みが変更の通知になり、
/// 再スキャンを繰り返してしまうため、これらの中の変更は無視する。
fn app_directories(app: &AppHandle) -> Vec<PathBuf> {
    let path = app.path();
    [
        path.app_data_dir(),
        path.app_local_data_dir(),
        path.app_config_dir(),
        path.app_cache_dir(),
        path.app_log_dir(),
    ]
    .into_iter()
    .filter_map(Result::ok)
    .collect()
}

/// ライブラリに影響しうる変更か
///
/// - 音楽ファイル（追加・変更・削除）
/// - フォルダの画像（`cover.jpg`など）・歌詞ファイル（`.lrc`）（あるかどうかを、オートプレイリストの
///   条件に使う。ADR-192）
/// - 今あるフォルダ（移動・コピーされてきたフォルダ）
/// - なくなったパスのうち、ライブラリの曲を含むもの（フォルダごと消された・移された場合）
///
/// なくなった一時ファイル・ほかの画像などで再スキャン（フォルダ全体の走査）をしないよう、
/// なくなったパスは曲を含む場合だけにする。
fn is_relevant_change(
    path: &Path,
    ignored: &[PathBuf],
    has_tracks_under: impl Fn(&Path) -> bool,
) -> bool {
    if ignored.iter().any(|dir| path.starts_with(dir)) {
        return false;
    }
    if is_track_file(path) || is_sidecar_name(path) {
        return true;
    }
    if path.exists() {
        return path.is_dir();
    }
    has_tracks_under(path)
}

/// 曲を作るファイルか（音楽ファイル。CUEシート（曲の区切り）の変更も、そのフォルダの曲を変える。ADR-123）
fn is_track_file(path: &Path) -> bool {
    is_supported_audio_file(path)
        || path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("cue"))
}

/// パスの下にライブラリの曲があるか（なくなったフォルダの判定に使う。調べられない場合はtrue）
fn has_tracks_under(app: &AppHandle, path: &Path) -> bool {
    let Some(path) = path.to_str() else {
        return true;
    };
    app.state::<AppState>()
        .with_db(|db| count_tracks_under(db, &track_path_prefix(path)))
        .map_or(true, |count| count > 0)
}

/// パスが、フォルダの中の、読み飛ばす場所（隠しフォルダ・ゴミ箱・パッケージ・読み込まないフォルダ）の
/// 外にあるか
///
/// ほかのアプリが書き込み続けるフォルダ（ミュージックのライブラリなど）を、読み込まないフォルダに
/// していれば、その変更で再スキャンしないため。
fn is_change_in(folder: &FolderRecord, exclusions: &ScanExclusions, path: &Path) -> bool {
    let root = Path::new(&folder.path);
    path.starts_with(root) && !exclusions.skips(root, path)
}

/// 通知を受けたパスから、アプリ自身が書いた変更（`own_writes`）と、アプリが作ったフォルダを除く
///
/// アプリが書いた変更は、DBにも記録してあり、再スキャンしても変わらない（ラウドネスの解析・タグの
/// 一括ツールのように続けて書く間、フォルダ全体の走査を繰り返さない）。
fn external_changes(paths: &[PathBuf]) -> Vec<&PathBuf> {
    let external: Vec<&PathBuf> = paths
        .iter()
        .filter(|path| !crate::own_writes::is_own_change(path) && !is_own_folder(path))
        .collect();
    if external.len() < paths.len() {
        log::debug!(
            "Ignored {} change notifications for files and folders written by the app",
            paths.len() - external.len()
        );
    }
    external
}

/// アプリが作ったフォルダの通知か（下にある曲のファイルが、どれもアプリの書いた変更のまま）
///
/// ファイルの整理・音楽フォルダへのコピーは、移す先・コピー先のフォルダを作る。今あるフォルダの通知は、
/// 中の曲を1つずつ通知しないこと（ほかのアプリがフォルダごと移した時など）があるため再スキャンの対象に
/// する（`is_relevant_change`）が、下の曲がすべてアプリの書いたものなら、再スキャンしても変わらない。
/// 曲ではないファイル（画像・歌詞など）は見ない。読めない所・シンボリックリンクがあれば、アプリが
/// 作ったフォルダとはみなさない（これまでどおり再スキャンする）。
fn is_own_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
        && has_only_own_tracks(path)
}

/// フォルダの下（中のフォルダを含む）の曲のファイルが、どれもアプリの書いた変更のままか
fn has_only_own_tracks(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        let Ok(entry) = entry else {
            return false;
        };
        let Ok(file_type) = entry.file_type() else {
            return false;
        };
        let path = entry.path();
        if file_type.is_dir() {
            has_only_own_tracks(&path)
        } else if file_type.is_symlink() {
            false
        } else {
            !is_track_file(&path) || crate::own_writes::is_own_change(&path)
        }
    })
}

/// 変更の通知を受けたパスのうち、ライブラリに影響しうるものがあるフォルダを再スキャンする
///
/// 再スキャンは、変更のあったパスの下だけでなく、フォルダ全体を対象にする（移動・改名されたファイルを、
/// 見つからない曲と対応付けるため。移動元と移動先の通知が別々にまとまることがある）。
fn rescan_changed_folders(app: &AppHandle, paths: &[PathBuf], ignored: &[PathBuf]) {
    let paths = external_changes(paths);
    if paths.is_empty() {
        return;
    }
    // なくなったパスの判定（DBへの問い合わせ）は、読み飛ばす場所の外のものだけにする
    let has_tracks_under = |path: &Path| has_tracks_under(app, path);
    rescan_folders(app, "file change", |folder, exclusions| {
        paths.iter().any(|path| {
            is_change_in(folder, exclusions, path)
                && is_relevant_change(path, ignored, has_tracks_under)
        })
    });

    // ライブラリフォルダの外の音楽ファイルの変更（外の曲のフォルダの監視から届く）
    let folders = match app.state::<AppState>().with_db(|db| find_all_folders(db)) {
        Ok(folders) => folders,
        Err(e) => {
            log::error!("Failed to get library folders: {}", e);
            return;
        }
    };
    if paths
        .iter()
        .any(|path| is_outside_change(&folders, ignored, path))
    {
        rescan_outside_quietly(app, "file change");
    }
}

/// ライブラリフォルダの外の、音楽ファイル（と、フォルダの画像・歌詞ファイル）の変更か
///
/// アプリのデータのフォルダの中は除く。
fn is_outside_change(folders: &[FolderRecord], ignored: &[PathBuf], path: &Path) -> bool {
    (is_supported_audio_file(path) || is_sidecar_name(path))
        && !ignored.iter().any(|dir| path.starts_with(dir))
        && !folders
            .iter()
            .any(|folder| path.starts_with(Path::new(&folder.path)))
}

/// すべてのライブラリフォルダと、ライブラリフォルダの外の曲を再スキャンする
fn rescan_all_folders(app: &AppHandle, reason: &str) {
    rescan_folders(app, reason, |_, _| true);
    rescan_outside_quietly(app, reason);
}

/// ライブラリフォルダの外の曲を確かめる（失敗はログに残す）
fn rescan_outside_quietly(app: &AppHandle, reason: &str) {
    let state = app.state::<AppState>();
    if let Err(e) = rescan_outside(state.inner(), app) {
        log::warn!(
            "Failed to rescan tracks outside library folders ({}): {}",
            reason,
            e
        );
    }
}

/// 条件に合うライブラリフォルダを再スキャンする（条件には、フォルダの読み飛ばす場所も渡す）
fn rescan_folders(
    app: &AppHandle,
    reason: &str,
    filter: impl Fn(&FolderRecord, &ScanExclusions) -> bool,
) {
    let folders = app.state::<AppState>().with_db(|db| {
        find_all_folders(db)?
            .into_iter()
            .map(|folder| {
                let exclusions = scan_exclusions(db, &folder)?;
                Ok((folder, exclusions))
            })
            .collect::<AppResult<Vec<_>>>()
    });
    let folders = match folders {
        Ok(folders) => folders,
        Err(e) => {
            log::error!("Failed to get library folders: {}", e);
            return;
        }
    };
    for (folder, _) in folders
        .iter()
        .filter(|(folder, exclusions)| filter(folder, exclusions))
    {
        rescan_quietly(app, folder, reason);
    }
}

/// フォルダを再スキャンする（見つからないフォルダは飛ばし、失敗はログに残す）
fn rescan_quietly(app: &AppHandle, folder: &FolderRecord, reason: &str) {
    if !Path::new(&folder.path).is_dir() {
        log::info!(
            "Skipped rescan because the folder was not found ({}): {}",
            reason,
            folder.path
        );
        return;
    }
    let state = app.state::<AppState>();
    if let Err(e) = rescan_folder(&folder.id, state.inner(), app, false) {
        log::warn!(
            "Failed to auto-rescan library folder ({}): {}: {}",
            reason,
            folder.path,
            e
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(path: &str) -> FolderRecord {
        FolderRecord {
            id: path.to_string(),
            path: path.to_string(),
            added_at: String::new(),
            last_scanned_at: None,
            is_music_folder: false,
        }
    }

    #[test]
    fn test_watch_action_rescans_everything_when_changes_were_missed() {
        use notify_debouncer_mini::{DebouncedEvent, DebouncedEventKind};

        let events = vec![
            DebouncedEvent::new(PathBuf::from("/music/a.flac"), DebouncedEventKind::Any),
            DebouncedEvent::new(PathBuf::from("/music/b.flac"), DebouncedEventKind::Any),
        ];

        assert_eq!(
            watch_action(DebouncedEventBatch::Events(events)),
            WatchAction::Changed(vec![
                PathBuf::from("/music/a.flac"),
                PathBuf::from("/music/b.flac")
            ])
        );
        assert_eq!(watch_action(DebouncedEventBatch::Rescan), WatchAction::All);
    }

    #[test]
    fn test_is_change_in_matches_whole_components() {
        let none = ScanExclusions::default();
        let change_in = |folder_path: &str, path: &str| {
            is_change_in(&folder(folder_path), &none, Path::new(path))
        };

        assert!(change_in("/music/rock", "/music/rock/album/01.mp3"));
        // 名前の先頭が同じだけのフォルダは含まない
        assert!(!change_in("/music/jazz", "/music/jazz-live/01.mp3"));
    }

    /// 読み飛ばす場所（読み込まないフォルダ・隠しフォルダ・パッケージ）の中の変更では、再スキャンしない
    #[test]
    fn test_is_change_in_ignores_skipped_locations() {
        let music = folder("/music");
        let exclusions = ScanExclusions::new(vec![PathBuf::from("/music/Music")]);
        let change_in = |path: &str| is_change_in(&music, &exclusions, Path::new(path));

        assert!(change_in("/music/Artist/01.mp3"));
        assert!(change_in("/music/Artist"));
        assert!(!change_in("/music/Music/Media.localized/Music/a.m4a"));
        assert!(!change_in("/music/Music"));
        assert!(!change_in("/music/GarageBand/Song.band/Media/b.aif"));
        assert!(!change_in("/music/Artist/.DS_Store"));
        assert!(!change_in("/music/Artist/._01.mp3"));
    }

    /// ライブラリフォルダの外の音楽ファイルの変更だけを、外の曲の確認のきっかけにする
    #[test]
    fn test_is_outside_change() {
        let folders = [folder("/music")];
        let ignored = [PathBuf::from("/app/data")];
        let outside = |path: &str| is_outside_change(&folders, &ignored, Path::new(path));

        assert!(outside("/Users/me/Downloads/new.mp3"));
        assert!(outside("/Users/me/Downloads/cover.jpg"));
        assert!(!outside("/Users/me/Downloads/notes.txt"));
        assert!(!outside("/music/Artist/01.mp3"));
        assert!(!outside("/app/data/backup.flac"));
    }

    /// アプリが書いた変更の通知は除き、ほかのアプリの変更は残す
    #[test]
    fn test_own_writes_are_not_rescanned() {
        let dir = crate::test_support::TempDir::new();
        let tagged = dir.path().join("tagged.mp3");
        let external = dir.path().join("external.mp3");
        std::fs::write(&tagged, "tags written by the app").unwrap();
        std::fs::write(&external, "added by another app").unwrap();
        crate::own_writes::record(&tagged);

        let paths = vec![tagged.clone(), external.clone()];
        assert_eq!(external_changes(&paths), vec![&external]);

        // アプリが書いた後に、ほかのアプリが書き換えた場合は、再スキャンする
        std::fs::write(&tagged, "edited again by another app").unwrap();
        assert_eq!(external_changes(&paths), vec![&tagged, &external]);
    }

    /// アプリが作ったフォルダ（下の曲がすべてアプリの書いたもの）の通知は除き、ほかの曲があれば残す
    #[test]
    fn test_own_created_folders_are_not_rescanned() {
        let dir = crate::test_support::TempDir::new();
        let organized = dir.path().join("Organized");
        let album = organized.join("Artist").join("Album");
        std::fs::create_dir_all(&album).unwrap();
        let moved = [album.join("01 A.mp3"), album.join("02 B.flac")];
        for path in &moved {
            std::fs::write(path, "moved by the app").unwrap();
            crate::own_writes::record(path);
        }
        // 曲ではないファイル（一緒に移した画像・歌詞）は見ない。空のフォルダも、曲がないため除く
        std::fs::write(album.join("cover.jpg"), "image").unwrap();
        std::fs::write(album.join("01 A.lrc"), "lyrics").unwrap();
        std::fs::create_dir(organized.join("Empty")).unwrap();

        let folders = vec![organized.clone(), album.clone(), organized.join("Empty")];
        assert!(external_changes(&folders).is_empty());

        // アプリが書いていない曲（CUEシートを含む）が1つでもあれば、そのフォルダと上のフォルダは残す
        let cue = album.join("Live.cue");
        std::fs::write(&cue, "FILE \"Live.flac\" WAVE").unwrap();
        assert_eq!(external_changes(&folders), vec![&organized, &album]);
        std::fs::remove_file(&cue).unwrap();
        std::fs::write(album.join("03 C.mp3"), "added by another app").unwrap();
        assert_eq!(external_changes(&folders), vec![&organized, &album]);
    }

    /// シンボリックリンク・ファイルの通知は、フォルダとして扱わない
    #[cfg(unix)]
    #[test]
    fn test_own_folder_check_does_not_follow_links() {
        let dir = crate::test_support::TempDir::new();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let inner = dir.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        std::os::unix::fs::symlink(&target, inner.join("linked")).unwrap();
        let file = dir.path().join("note.txt");
        std::fs::write(&file, "text").unwrap();

        assert!(!is_own_folder(&link));
        assert!(!is_own_folder(&inner));
        assert!(!is_own_folder(&file));
        assert!(!is_own_folder(&dir.path().join("missing")));
        assert!(is_own_folder(&target));
    }

    #[test]
    fn test_is_relevant_change() {
        let dir = std::env::temp_dir().join(format!("muspice-sync-test-{}", std::process::id()));
        let app_data = dir.join("app-data");
        fs::create_dir_all(&app_data).unwrap();
        let photo = dir.join("photo.jpg");
        fs::write(&photo, b"").unwrap();
        let song = dir.join("01.flac");
        fs::write(&song, b"").unwrap();
        let ignored = [app_data.clone()];
        // ライブラリの曲を含むパス（なくなったフォルダの判定に使う）
        let removed_album = dir.join("removed-album");
        let has_tracks_under = |path: &Path| path == removed_album;
        let relevant = |path: &Path| is_relevant_change(path, &ignored, has_tracks_under);

        // 音楽ファイル（なくなったものも）・今あるフォルダは含める
        assert!(relevant(&song));
        assert!(relevant(&dir.join("removed.mp3")));
        // CUEシート（ADR-123）
        assert!(relevant(&dir.join("album.cue")));
        assert!(relevant(&dir));
        // なくなったパスは、ライブラリの曲を含む場合だけ含める（一時ファイルでは再スキャンしない）
        assert!(relevant(&removed_album));
        assert!(!relevant(&dir.join("download.part")));
        assert!(!relevant(&dir.join("removed-empty-folder")));
        // フォルダの画像・歌詞ファイル（なくなったものも。ADR-192）
        assert!(relevant(&dir.join("cover.jpg")));
        assert!(relevant(&dir.join("01.lrc")));
        // ほかの、今あるファイルは含めない
        assert!(!relevant(&photo));
        // アプリのデータの中の変更は含めない（DBの書き込みで再スキャンを繰り返さない）
        assert!(!relevant(&app_data.join("muspice.db-journal")));
        assert!(!relevant(&app_data));

        fs::remove_dir_all(&dir).ok();
    }
}
