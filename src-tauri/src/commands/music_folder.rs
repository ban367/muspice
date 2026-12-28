//! 音楽フォルダ（新しい曲を置く宛先）の設定のコマンド
//!
//! 音楽フォルダは、ライブラリフォルダの1つに付けた印（`library_folders.is_music_folder`。ADR-068）。
//! 音楽フォルダを変えると、ライブラリをそのフォルダの中身に置き換える（ADR-086）。新しいフォルダの外の
//! 曲と、ほかのライブラリフォルダの記録を外し（ファイルは消さない）、新しいフォルダを登録して中の曲を
//! 読み込む。新しいフォルダの中にある登録済みの曲は、記録（再生回数など）を残す。
//!
//! 設定ウィンドウでは、フォルダを選ぶだけでは変えず、設定の「適用」で変える（#408）。「フォルダを変更...」は
//! `pick_music_folder`でダイアログを開いて選んだフォルダを預かり（`PickedMusicFolder`）、「適用」で
//! `set_music_folder(Picked)`を呼ぶ。
//!
//! 外す曲がある時は、選んだフォルダを預かり（`PendingMusicFolder`）、画面で確かめてから置き換える。
//! その時は、通常のプレイリストも消し、選ばれれば、ライブラリのデータを`backups/`へ書き出してから
//! 置き換える。外す曲がない時（新しいフォルダが今の曲をすべて含む時）は、確かめずに音楽フォルダにする。
//! 音楽フォルダの書式は、設定（`Settings::music_folder_template`）に持つ。
//!
//! 既定の音楽フォルダは、OSの音楽フォルダの中の専用のフォルダ（`~/Music/Muspice`。ADR-083）。音楽フォルダが
//! ない状態（ライブラリの未指定）は起こさない: 起動時に音楽フォルダがなければ、既定の音楽フォルダを作って
//! 音楽フォルダにし（`ensure_music_folder`）、音楽フォルダのライブラリフォルダは削除できない（ADR-139）。

use super::import::{FolderRegistration, ScannedImportFolder, import_scanned_folder};
use super::notify_library_changed;
use super::{pick_folder, run_blocking};
use crate::backup::{BackupKind, BackupMeta, backups_dir, create_backup_in, settings_json};
use crate::error::{AppError, AppResult};
use crate::events::{ClearPlayQueue, ImportProgress};
use crate::file_organize::Template;
use crate::library::{DuplicateAction, ImportResult};
use crate::library_folder::{
    AdoptedMusicFolder, adopt_music_folder, default_exclusions, find_folder_by_path,
    find_music_folder, normalize_folder_path, track_path_prefix,
};
use crate::library_sync::LibrarySync;
use crate::models::Track;
use crate::quit_guard::{self, Work};
use crate::settings::{Language, SettingsState};
use crate::state::AppState;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::Event;

/// 書式の例に出す曲の数
const TEMPLATE_EXAMPLE_COUNT: u32 = 5;

/// 既定の音楽フォルダの名前（OSの音楽フォルダの中に作る。ADR-083）
const DEFAULT_MUSIC_FOLDER_NAME: &str = "Muspice";

/// 開発のビルドの、既定の音楽フォルダの名前（ADR-166）
const DEV_MUSIC_FOLDER_NAME: &str = "Muspice Dev";

/// 開発のビルドの`identifier`の終わり（`tauri.dev.conf.json`が、普段使いの`identifier`に足す）
const DEV_IDENTIFIER_SUFFIX: &str = ".dev";

/// 既定の音楽フォルダの名前を、アプリの`identifier`から決める
///
/// 開発のビルド（`npm run tauri dev`）は、別の`identifier`で起動して、アプリのデータを普段使いと
/// 分ける。既定の音楽フォルダも分けないと、開発のビルドが、最初の起動で普段使いの音楽フォルダを
/// 音楽フォルダにして、そのファイルを読み書きする。
fn default_music_folder_name(identifier: &str) -> &'static str {
    if identifier.ends_with(DEV_IDENTIFIER_SUFFIX) {
        DEV_MUSIC_FOLDER_NAME
    } else {
        DEFAULT_MUSIC_FOLDER_NAME
    }
}

/// 音楽フォルダ（印を付けたライブラリフォルダ）
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MusicFolder {
    /// ライブラリフォルダのID
    pub id: String,
    pub path: String,
    /// フォルダが今も存在するか（外付けドライブが外れている場合などはfalse）
    pub exists: bool,
}

/// 音楽フォルダの設定（画面に出す）
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MusicFolderInfo {
    /// 音楽フォルダ（起動時に用意するため、いつもある。既定の音楽フォルダを用意できなかった場合（OSの音楽
    /// フォルダが見つからない・作れない）だけnull。ADR-139）
    pub folder: Option<MusicFolder>,
    /// 既定の音楽フォルダ（OSの音楽フォルダの中の`Muspice`。まだないこともある。OSの音楽フォルダが
    /// 見つからなければnull）
    pub default_folder: Option<String>,
}

/// 音楽フォルダにするフォルダの選び方
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MusicFolderSource {
    /// 既定の音楽フォルダ（`~/Music/Muspice`。なければ作る。パスはRust側で求める）
    Default,
    /// ダイアログで選ぶ（ライブラリが空の画面。選んだらすぐに変える）
    Pick,
    /// `pick_music_folder`で選んで預かったフォルダ（設定ウィンドウの「適用」）
    Picked,
}

/// ライブラリを置き換えた結果（ADR-086）
#[derive(Debug, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryReplaced {
    /// ライブラリから外した曲の数（ファイルは消していない）
    pub removed_track_count: u32,
    /// 消した通常のプレイリストの数
    pub removed_playlist_count: u32,
    /// 置き換える前に書き出したバックアップ（書き出さなかった場合はnull）
    pub backup_path: Option<String>,
}

/// 音楽フォルダを選んだ結果
#[derive(Debug, PartialEq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MusicFolderChange {
    /// 音楽フォルダにした
    Set {
        path: String,
        /// 中の曲を読み込んだ結果（登録済みのライブラリフォルダに、印を移しただけの場合はnull）
        imported: Option<ImportResult>,
        /// ライブラリを置き換えた結果（外す曲がなく、確かめずに音楽フォルダにした場合はnull）
        replaced: Option<LibraryReplaced>,
    },
    /// 外す曲があるため、置き換える前に確かめる（選んだフォルダを預かった。置き換えるなら
    /// `confirm_music_folder_change`、やめるなら`cancel_music_folder_change`）
    ConfirmReplace {
        path: String,
        /// ライブラリから外す曲の数（新しいフォルダの外の曲）
        #[serde(rename = "removedTrackCount")]
        removed_track_count: u32,
        /// 残る曲の数（新しいフォルダの中にある登録済みの曲）
        #[serde(rename = "keptTrackCount")]
        kept_track_count: u32,
        /// 消す通常のプレイリストの数
        #[serde(rename = "playlistCount")]
        playlist_count: u32,
    },
}

crate::held::held_state! {
    /// 置き換えを確かめる間、預かっている音楽フォルダ（Tauriの管理状態。多くても1つ）
    pub struct PendingMusicFolder(PendingChange);
}

crate::held::held_state! {
    /// 設定ウィンドウの「フォルダを変更...」で選んで、「適用」を待っているフォルダ（Tauriの管理状態）
    ///
    /// 置き換えの確認でやめた後も、もう一度「適用」できるよう、音楽フォルダにするか、選び直すまで持つ。
    pub struct PickedMusicFolder(PathBuf);
}

/// 預かっている音楽フォルダ
pub struct PendingChange {
    folder: PathBuf,
    /// 置き換える時に、フォルダを作るか（預かった時になかった、既定の音楽フォルダ）。預かった時に
    /// あったフォルダは、置き換える時になくなっていたら、作り直さずにやめる
    create_if_missing: bool,
}

impl PendingChange {
    /// 確認を求めた時の、フォルダの状態を覚える
    fn new(folder: PathBuf, is_default: bool) -> Self {
        let create_if_missing = is_default && !folder.is_dir();
        Self {
            folder,
            create_if_missing,
        }
    }
}

/// 置き換える前に、ライブラリのデータを書き出す関数（書き出したファイルを返す）
type BackupWriter<'a> = &'a dyn Fn(&Connection) -> AppResult<PathBuf>;

/// 音楽フォルダを変える時の、置き換えの扱い
enum ChangeMode<'a> {
    /// 外す曲があれば、置き換えずに確認を求める（`ConfirmReplace`を返す）。なければ音楽フォルダにする
    AskIfRemoving,
    /// 確かめた後に置き換える（通常のプレイリストも消す）。`backup`があれば、置き換える前に呼んで
    /// ライブラリのデータを書き出す（書き出したファイルを返す）
    Replace { backup: Option<BackupWriter<'a>> },
}

/// 起動時に、音楽フォルダを用意する（ライブラリの未指定を起こさない。ADR-139）
///
/// 音楽フォルダがなければ（初めての起動・DBを作り直した・音楽フォルダのないバックアップを復元した）、
/// 既定の音楽フォルダ（`~/Music/Muspice`。なければ作る）を音楽フォルダにする。ライブラリは置き換えない
/// （`adopt_music_folder`。既定の音楽フォルダが登録済みのライブラリフォルダの中なら、そのフォルダを音楽
/// フォルダにする）。すでにあったフォルダを新しく登録した場合は、中の曲を読み込むため、別のスレッドで
/// 再スキャンする。
///
/// 起動を止めないよう、失敗（OSの音楽フォルダが見つからない・フォルダを作れないなど）はログに残すだけにする
/// （画面は、音楽フォルダを選ぶ入口を出す）。DBを開いた後、ライブラリフォルダの監視を始める前に呼ぶ。
pub fn ensure_music_folder(app: &AppHandle) {
    let Some(folder) = default_music_folder(app) else {
        log::error!(
            "Cannot prepare the default music folder: the system music folder was not found"
        );
        return;
    };
    let folder_id = match ensure_music_folder_in(app.state::<AppState>().inner(), &folder) {
        Ok(Some(folder_id)) => folder_id,
        Ok(None) => return,
        Err(e) => {
            log::error!(
                "Failed to prepare the default music folder ({}): {}",
                folder.display(),
                e
            );
            return;
        }
    };
    log::info!(
        "Registered the existing default music folder; scanning it: {}",
        folder.display()
    );
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("music-folder-scan".to_string())
        .spawn(move || {
            let state = app.state::<AppState>();
            if let Err(e) = super::rescan_folder(&folder_id, state.inner(), &app, false) {
                log::warn!("Failed to scan the default music folder: {}", e);
            }
        });
    if let Err(e) = spawned {
        log::error!("Failed to spawn thread (music-folder-scan): {}", e);
    }
}

/// `ensure_music_folder`の本体（同期処理）
///
/// 音楽フォルダがあれば、何もしない（`folder`も作らない）。作った`folder`を音楽フォルダにしなかった
/// 場合（登録済みのフォルダの中だった・失敗した）は、空のフォルダを残さない。
///
/// @returns 中の曲を読み込む必要があるライブラリフォルダのID（すでにあったフォルダを新しく登録した場合）
fn ensure_music_folder_in(state: &AppState, folder: &Path) -> AppResult<Option<String>> {
    if state.with_db(|db| find_music_folder(db))?.is_some() {
        return Ok(None);
    }
    let path = folder
        .to_str()
        .map(normalize_folder_path)
        .ok_or_else(|| AppError::Validation("フォルダの名前を扱えません".to_string()))?;

    let _scan = state.lock_library_scan();
    reject_device_overlap(state, folder)?;
    let created = create_default_folder(folder)?;
    // フォルダを読むため、DBのロックの外で求める
    let defaults = default_exclusions(folder);
    let adopted = state.with_db(|db| adopt_music_folder(db, &path, &defaults));
    if created
        && !matches!(
            adopted,
            Ok(Some(AdoptedMusicFolder {
                registered: true,
                ..
            }))
        )
    {
        let _ = std::fs::remove_dir(folder);
    }
    let Some(adopted) = adopted? else {
        return Ok(None);
    };
    log::info!("Set the music folder: {}", adopted.path);
    Ok((adopted.registered && !created).then_some(adopted.folder_id))
}

/// 音楽フォルダの設定と、既定の音楽フォルダ（候補）を取得
///
/// フォルダの存在確認は、外れたネットワークドライブなどで時間がかかることがあるため、
/// ブロッキング処理用スレッドで行う。
#[tauri::command]
pub async fn get_music_folder(app_handle: AppHandle) -> AppResult<MusicFolderInfo> {
    run_blocking(move || {
        let record = app_handle
            .state::<AppState>()
            .with_db(|db| find_music_folder(db))?;
        Ok(MusicFolderInfo {
            folder: record.map(|record| MusicFolder {
                exists: Path::new(&record.path).is_dir(),
                id: record.id,
                path: record.path,
            }),
            default_folder: default_music_folder(&app_handle)
                .and_then(|path| path.to_str().map(str::to_string)),
        })
    })
    .await
}

/// 音楽フォルダを選ぶ
///
/// 既定の音楽フォルダ（なければ作る）か、ダイアログ（Rust側で、呼び出したウィンドウの上に出す。
/// ADR-065）で選んだフォルダを、音楽フォルダにし、ライブラリをそのフォルダの中身に置き換える（ADR-086）。
///
/// - 新しいフォルダの外に曲があれば、置き換えずに`ConfirmReplace`を返す（フォルダを預かる）
/// - なければ、ほかのライブラリフォルダの記録を外し、新しいフォルダを音楽フォルダにする。登録済みの
///   ライブラリフォルダなら印を付けるだけ（読み込み直さない）。それ以外は、空でもライブラリフォルダと
///   して登録し、中の曲を読み込む（`ImportProgress`を送る）。直下の既知のアプリのフォルダは、読み込まない
///   フォルダに入れる（ADR-062）
/// - 今の音楽フォルダを選んだ場合は、何もしない
/// - 転送先デバイスのフォルダと重なるフォルダは、音楽フォルダにできない（`VALIDATION`。ADR-065）
///
/// @returns 結果（ダイアログで選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn set_music_folder(
    source: MusicFolderSource,
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<MusicFolderChange>> {
    run_blocking(move || {
        let state = app_handle.state::<AppState>();
        let pending = app_handle.state::<PendingMusicFolder>();
        // 前に預けたまま、決めずに終わったものは手放す
        pending.take();
        let (folder, is_default) = match source {
            MusicFolderSource::Default => (
                default_music_folder(&app_handle).ok_or_else(|| {
                    AppError::NotFound("OSの音楽フォルダが見つかりません".to_string())
                })?,
                true,
            ),
            MusicFolderSource::Pick => {
                let Some(folder) = pick_folder_with_dialog(&app_handle, &window)? else {
                    return Ok(None);
                };
                (folder, false)
            }
            MusicFolderSource::Picked => (
                app_handle
                    .state::<PickedMusicFolder>()
                    .get()
                    .ok_or_else(|| {
                        AppError::Validation(
                            "音楽フォルダにするフォルダが選ばれていません".to_string(),
                        )
                    })?,
                false,
            ),
        };

        let _work = quit_guard::begin(&app_handle, Work::MusicFolder);
        let change = change_music_folder(
            state.inner(),
            &folder,
            is_default,
            ChangeMode::AskIfRemoving,
            &|progress| emit_progress(&app_handle, progress),
        )?;
        match &change {
            MusicFolderChange::ConfirmReplace { .. } => {
                pending.hold(PendingChange::new(folder, is_default));
            }
            MusicFolderChange::Set { .. } => {
                app_handle.state::<PickedMusicFolder>().clear();
                after_change(&app_handle);
            }
        }
        Ok(Some(change))
    })
    .await
}

/// 音楽フォルダにするフォルダを、ダイアログで選んで預かる（設定ウィンドウの「フォルダを変更...」。#408）
///
/// まだ音楽フォルダにはしない（設定の「適用」で`set_music_folder(Picked)`を呼ぶ）。選び直すと置き換える。
///
/// @returns 選んだフォルダ（画面に出す。ダイアログで選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn pick_music_folder(
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<String>> {
    run_blocking(move || {
        let Some(folder) = pick_folder_with_dialog(&app_handle, &window)? else {
            return Ok(None);
        };
        let path = folder
            .to_str()
            .map(normalize_folder_path)
            .ok_or_else(|| AppError::Validation("フォルダの名前を扱えません".to_string()))?;
        // 音楽フォルダにできないフォルダは、選んだ時に知らせる（「適用」の時にも確かめる）
        reject_device_overlap(app_handle.state::<AppState>().inner(), &folder)?;
        app_handle.state::<PickedMusicFolder>().hold(folder);
        Ok(Some(path))
    })
    .await
}

/// 音楽フォルダにするフォルダを選ぶダイアログ（呼び出したウィンドウの上に出す。ADR-065）
///
/// 今の音楽フォルダ（なければOSの音楽フォルダ）を開いた状態で出す。選ばずに閉じた場合はNone。
fn pick_folder_with_dialog(
    app_handle: &AppHandle,
    window: &WebviewWindow,
) -> AppResult<Option<PathBuf>> {
    let title = match crate::menu::current_language(app_handle) {
        Language::Ja => "音楽フォルダを選択",
        Language::En => "Select a Music Folder",
    };
    let current = app_handle
        .state::<AppState>()
        .with_db(|db| find_music_folder(db))?
        .map(|folder| PathBuf::from(folder.path))
        .filter(|path| path.is_dir());
    let mut dialog = app_handle
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title);
    if let Some(directory) = current.or_else(|| system_music_folder(app_handle)) {
        dialog = dialog.set_directory(directory);
    }
    pick_folder(dialog)
}

/// 預かっている音楽フォルダで、ライブラリを置き換える（`set_music_folder`が`ConfirmReplace`を返した後）
///
/// `backup`がtrueなら、置き換える前に、ライブラリのデータ（DB・設定）を`backups/`へ書き出す
/// （設定の「バックアップ」の復元で戻せる）。新しいフォルダの外の曲・ほかのライブラリフォルダの記録・
/// 通常のプレイリストを外し、新しいフォルダを音楽フォルダにして中の曲を読み込む。
#[tauri::command]
pub async fn confirm_music_folder_change(
    backup: bool,
    app_handle: AppHandle,
) -> AppResult<MusicFolderChange> {
    run_blocking(move || {
        let pending = app_handle
            .state::<PendingMusicFolder>()
            .take()
            .ok_or_else(|| {
                AppError::NotFound("置き換える音楽フォルダが選ばれていません".to_string())
            })?;
        let _work = quit_guard::begin(&app_handle, Work::MusicFolder);
        let write_backup = |db: &Connection| backup_before_change(&app_handle, db);
        let change = change_music_folder(
            app_handle.state::<AppState>().inner(),
            &pending.folder,
            pending.create_if_missing,
            ChangeMode::Replace {
                backup: backup.then_some(&write_backup as BackupWriter),
            },
            &|progress| emit_progress(&app_handle, progress),
        );
        // 途中で失敗した場合も、外した曲・読み込んだ曲があるため、画面に反映させる
        after_change(&app_handle);
        if matches!(
            change,
            Ok(MusicFolderChange::Set {
                replaced: Some(_),
                ..
            })
        ) {
            clear_play_queue(&app_handle);
        }
        change
    })
    .await
}

/// ライブラリを置き換えた後に、再生キューを空にする（前のライブラリの曲を残さない。#412）
///
/// 保存してあるキューを空にし、メインウィンドウに`ClearPlayQueue`を送って、再生中の曲も止めさせる。
fn clear_play_queue(app: &AppHandle) {
    if let Err(e) = app
        .state::<crate::playback_state::PlaybackStateStore>()
        .clear_queue()
    {
        log::warn!("Failed to clear the saved play queue: {}", e);
    }
    if let Err(e) = ClearPlayQueue.emit(app) {
        log::warn!("Failed to emit the clear play queue event: {}", e);
    }
}

/// 預かっている音楽フォルダを手放す（置き換えをやめた）
#[tauri::command]
pub fn cancel_music_folder_change(pending: tauri::State<'_, PendingMusicFolder>) -> AppResult<()> {
    pending.take();
    Ok(())
}

/// 音楽フォルダの書式の例（最近追加したアルバムの最初の曲を、書式に当てはめた、音楽フォルダからの場所）
///
/// 書式が読めない場合は`VALIDATION`。ライブラリに曲がなければ空。
#[tauri::command]
pub async fn preview_music_folder_template(
    template: String,
    app_handle: AppHandle,
) -> AppResult<Vec<String>> {
    let template = Template::parse(&template)?;
    run_blocking(move || {
        let tracks = app_handle.state::<AppState>().with_db(|db| {
            crate::repository::find_recent_album_tracks(db, TEMPLATE_EXAMPLE_COUNT)
        })?;
        Ok(template_examples(&template, &tracks))
    })
    .await
}

/// 新しいフォルダの曲の読み込みの進み具合を送る
fn emit_progress(app: &AppHandle, progress: ImportProgress) {
    if let Err(e) = progress.emit(app) {
        log::warn!("Failed to emit progress event: {}", e);
    }
}

/// 音楽フォルダを変えた後に、監視と画面に反映させる
fn after_change(app: &AppHandle) {
    // 新しく登録したフォルダを監視し、外したフォルダは監視しない（監視が有効な場合）
    app.state::<LibrarySync>().refresh_watches(app);
    // 曲・プレイリストの一覧と、両方のウィンドウの音楽フォルダの表示に反映させる
    notify_library_changed(app);
}

/// 置き換える前に、ライブラリのデータ（DB・設定）を`backups/`へ書き出す
fn backup_before_change(app: &AppHandle, db: &Connection) -> AppResult<PathBuf> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Io(format!("アプリのデータのフォルダを取得できません: {}", e)))?;
    let settings_json = settings_json(&app.state::<SettingsState>().get()?)?;
    let version = app.package_info().version.to_string();
    let meta = BackupMeta {
        app_version: &version,
        settings_json: Some(&settings_json),
    };
    let path = create_backup_in(
        &backups_dir(&app_data_dir),
        BackupKind::BeforeMusicFolderChange,
        db,
        &meta,
    )?;
    log::info!(
        "Backed up the library before changing the music folder: {}",
        path.display()
    );
    Ok(path)
}

/// OSの音楽フォルダ（見つからなければNone。既定の音楽フォルダと、ダイアログの最初の場所に使う）
fn system_music_folder(app: &AppHandle) -> Option<PathBuf> {
    app.path().audio_dir().ok().filter(|path| path.is_dir())
}

/// 既定の音楽フォルダ（OSの音楽フォルダの中の`Muspice`。開発のビルドでは`Muspice Dev`。OSの音楽
/// フォルダが見つからなければNone）
fn default_music_folder(app: &AppHandle) -> Option<PathBuf> {
    let name = default_music_folder_name(&app.config().identifier);
    system_music_folder(app).map(|folder| folder.join(name))
}

/// 既定の音楽フォルダを作る
///
/// @returns 新しく作ったか（すでにあれば false）
fn create_default_folder(folder: &Path) -> AppResult<bool> {
    if folder.is_dir() {
        return Ok(false);
    }
    std::fs::create_dir(folder).map_err(|e| {
        AppError::Io(format!(
            "音楽フォルダ（{}）を作れませんでした: {}",
            folder.display(),
            e
        ))
    })?;
    Ok(true)
}

/// 転送先デバイスのフォルダと重なるフォルダなら、`VALIDATION`（音楽フォルダにできない）
///
/// デバイスのフォルダと重なる場所を音楽フォルダにすると、同期がライブラリの曲のファイルを消したり
/// 動かしたりし、再スキャンがデバイス上のコピーを別の曲として取り込む（デバイスの登録の側の検査と
/// 対になる。ADR-065）。重なりはファイルシステムを読む（リンクを解決する）ため、DBのロックの外で比べる。
fn reject_device_overlap(state: &AppState, folder: &Path) -> AppResult<()> {
    let devices = state.with_db(|db| crate::device::find_all_devices(db))?;
    match crate::device::find_overlapping_device(&devices, folder) {
        Some(device) => Err(AppError::Validation(format!(
            "転送先デバイス「{}」のフォルダと重なるフォルダは、音楽フォルダにできません",
            device.name
        ))),
        None => Ok(()),
    }
}

/// 音楽フォルダを変える前の、ライブラリの見通し
struct ReplacementPlan {
    /// 今の音楽フォルダと同じフォルダか
    is_current: bool,
    removed_track_count: u32,
    kept_track_count: u32,
    playlist_count: u32,
}

/// 音楽フォルダを`path`に変えた時に、外す曲・残る曲・消すプレイリストの数を求める
fn plan_replacement(conn: &Connection, path: &str) -> AppResult<ReplacementPlan> {
    let is_current = find_music_folder(conn)?.is_some_and(|folder| folder.path == path);
    let total = crate::repository::count_all_tracks(conn)?;
    let kept = crate::repository::count_tracks_under(conn, &track_path_prefix(path))?;
    Ok(ReplacementPlan {
        is_current,
        removed_track_count: total.saturating_sub(kept),
        kept_track_count: kept,
        playlist_count: crate::playlist::count_playlists(conn)?,
    })
}

/// フォルダを音楽フォルダにし、ライブラリをそのフォルダの中身に置き換える（同期処理）
///
/// `create_if_missing`なら、フォルダがなければ作る（既定の音楽フォルダを、初めて選んだ時。確認を
/// 求める場合は作らない。音楽フォルダにできなかった場合は、空のフォルダを残さない）。それ以外は、
/// フォルダがなければ`NOT_FOUND`（選んだ後・確認を求めた後に、なくなったフォルダへは置き換えない）。
fn change_music_folder(
    state: &AppState,
    folder: &Path,
    create_if_missing: bool,
    mode: ChangeMode,
    on_progress: &dyn Fn(ImportProgress),
) -> AppResult<MusicFolderChange> {
    let path = folder
        .to_str()
        .map(normalize_folder_path)
        .ok_or_else(|| AppError::Validation("フォルダの名前を扱えません".to_string()))?;

    // 自動の再スキャン・インポートと同時に曲を外したり登録したりしないよう、終わるまで待ってから始める
    let _scan = state.lock_library_scan();
    let plan = state.with_db(|db| plan_replacement(db, &path))?;
    if plan.is_current {
        return Ok(MusicFolderChange::Set {
            path,
            imported: None,
            replaced: None,
        });
    }
    reject_device_overlap(state, folder)?;
    let backup = match mode {
        ChangeMode::AskIfRemoving if plan.removed_track_count > 0 => {
            return Ok(MusicFolderChange::ConfirmReplace {
                path,
                removed_track_count: plan.removed_track_count,
                kept_track_count: plan.kept_track_count,
                playlist_count: plan.playlist_count,
            });
        }
        ChangeMode::AskIfRemoving => None,
        ChangeMode::Replace { backup } => Some(backup),
    };
    // 選んだ後・確認を求めた後に見つからなくなったフォルダ（外れたドライブ・動かしたフォルダなど）へは、
    // 置き換えない（バックアップも書かない）。初めて選んだ既定のフォルダは、この後で作る
    if !create_if_missing && !folder.is_dir() {
        return Err(AppError::NotFound(format!(
            "音楽フォルダにするフォルダ（{}）が見つかりません",
            folder.display()
        )));
    }
    let replace = backup.is_some();
    let backup_path = match backup.flatten() {
        Some(write) => Some(state.with_db(|db| write(db))?),
        None => None,
    };

    let created = create_if_missing && create_default_folder(folder)?;
    let applied = apply_change(state, &path, replace, on_progress);
    crate::sidecar::refresh_unchecked(state);
    if created && applied.is_err() {
        let _ = std::fs::remove_dir(folder);
    }
    let (imported, removed_track_count, removed_playlist_count) = applied?;
    Ok(MusicFolderChange::Set {
        path,
        imported,
        replaced: replace.then(|| LibraryReplaced {
            removed_track_count,
            removed_playlist_count,
            backup_path: backup_path.map(|path| path.to_string_lossy().into_owned()),
        }),
    })
}

/// ライブラリを`path`の中身にする（`change_music_folder`の後半。呼び出し側がスキャンのロックを持つ）
///
/// 新しいフォルダの外の曲と、ほかのライブラリフォルダの記録（読み込まないフォルダを含む）を外し、
/// `delete_playlists`なら通常のプレイリストも消す。新しいフォルダが登録済みなら印を付け、なければ登録して
/// 中の曲を読み込む（登録済みの曲は読み飛ばし、記録を残す）。
///
/// 未登録のフォルダは、**何かを消す前に**走査する。読めなければ（外れたドライブなど）、ライブラリを
/// 変えずにエラーを返す。曲・プレイリスト・ライブラリフォルダの削除と、新しいフォルダの登録・音楽
/// フォルダの印は、1つのトランザクションで行う。その後の曲の読み込みが途中で失敗しても、新しい
/// フォルダは音楽フォルダとして残り、再スキャンで続きを読み込める。
///
/// @returns 読み込んだ結果・外した曲の数・消したプレイリストの数
fn apply_change(
    state: &AppState,
    path: &str,
    delete_playlists: bool,
    on_progress: &dyn Fn(ImportProgress),
) -> AppResult<(Option<ImportResult>, u32, u32)> {
    let is_registered = state.with_db(|db| Ok(find_folder_by_path(db, path)?.is_some()))?;
    let scanned = if is_registered {
        None
    } else {
        Some(ScannedImportFolder::scan_as_only_folder(
            state,
            Path::new(path),
        )?)
    };
    let exclusions = scanned
        .as_ref()
        .map(ScannedImportFolder::exclusions_to_register)
        .unwrap_or_default();

    let (removed_tracks, removed_playlists) = state.with_transaction(|tx| {
        // 走査していないのに、登録が外れていた（確かめた後に、ほかの操作で記録が消えた）場合は、
        // 中の曲を読み込めないため、何も変えずにやめる（トランザクションは取り消される）
        if scanned.is_none() && find_folder_by_path(tx, path)?.is_none() {
            return Err(AppError::NotFound(
                "ライブラリフォルダが見つかりません。もう一度選び直してください".to_string(),
            ));
        }
        let removed_tracks =
            crate::repository::delete_tracks_outside(tx, &track_path_prefix(path))?;
        let removed_playlists = if delete_playlists {
            crate::playlist::delete_all_playlists(tx)?
        } else {
            0
        };
        crate::library_folder::replace_folders_with_music_folder(tx, path, exclusions)?;
        let removed_tracks = u32::try_from(removed_tracks)
            .map_err(|_| AppError::Database("曲の数が多すぎます".to_string()))?;
        Ok((removed_tracks, removed_playlists))
    })?;

    let Some(scanned) = scanned else {
        return Ok((None, removed_tracks, removed_playlists));
    };
    let (imported, _) = import_scanned_folder(
        &scanned,
        DuplicateAction::Skip,
        state,
        on_progress,
        FolderRegistration::Always,
    )?;
    Ok((Some(imported), removed_tracks, removed_playlists))
}

/// 曲を書式に当てはめた、音楽フォルダからの場所（区切りは`/`）
fn template_examples(template: &Template, tracks: &[Track]) -> Vec<String> {
    tracks
        .iter()
        .map(|track| {
            template
                .components(track, Path::new(&track.file_path))
                .join("/")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_folder::{find_all_folders, find_exclusions, register_folder};
    use crate::metadata::test_images::write_wav;
    use crate::test_support::TempDir;
    use std::fs;

    fn test_state() -> AppState {
        AppState::new(crate::db::open_in_memory())
    }

    /// 確認を求める扱いで変える（外す曲がない時の、画面からの最初の操作）
    fn change(state: &AppState, folder: &Path) -> MusicFolderChange {
        change_music_folder(state, folder, false, ChangeMode::AskIfRemoving, &|_| {}).unwrap()
    }

    /// 確かめた後に置き換える（バックアップは書かない）
    fn replace(state: &AppState, folder: &Path) -> MusicFolderChange {
        change_music_folder(
            state,
            folder,
            false,
            ChangeMode::Replace { backup: None },
            &|_| {},
        )
        .unwrap()
    }

    fn music_folder_path(state: &AppState) -> Option<String> {
        state
            .with_db(|db| find_music_folder(db))
            .unwrap()
            .map(|folder| folder.path)
    }

    fn folder_paths(state: &AppState) -> Vec<String> {
        state
            .with_db(|db| find_all_folders(db))
            .unwrap()
            .into_iter()
            .map(|folder| folder.path)
            .collect()
    }

    /// 登録してある曲の（ファイル名, 再生回数）を、名前の順に返す
    fn tracks(state: &AppState) -> Vec<(String, i64)> {
        state
            .with_db(|db| {
                let mut statement = db
                    .prepare("SELECT file_name, play_count FROM tracks ORDER BY file_name")
                    .unwrap();
                let rows = statement
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                Ok(rows)
            })
            .unwrap()
    }

    /// 通常のプレイリストを作り、登録してある曲をすべて入れる（ID を返す）
    fn create_playlist_with_all_tracks(state: &AppState, name: &str) -> String {
        state
            .with_db(|db| {
                let playlist = crate::playlist::create_playlist(db, name)?;
                let ids: Vec<String> = db
                    .prepare("SELECT id FROM tracks")
                    .unwrap()
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                crate::playlist::add_tracks_to_playlist(db, &playlist.id, &ids)?;
                Ok(playlist.id)
            })
            .unwrap()
    }

    /// プレイリストの名前を、名前の順に返す
    fn playlist_names(state: &AppState) -> Vec<String> {
        state
            .with_db(|db| {
                let mut statement = db
                    .prepare("SELECT name FROM playlists ORDER BY name")
                    .unwrap();
                let rows = statement
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                Ok(rows)
            })
            .unwrap()
    }

    fn path_str(path: &Path) -> String {
        path.to_str().unwrap().to_string()
    }

    /// 既定の音楽フォルダは、なければ作って音楽フォルダにする（すでにあれば、そのまま使う）
    /// 開発のビルドは、普段使いとは別の、既定の音楽フォルダを使う
    #[test]
    fn test_default_music_folder_name_differs_for_the_dev_identifier() {
        assert_eq!(default_music_folder_name("com.ban367.muspice"), "Muspice");
        assert_eq!(
            default_music_folder_name("com.ban367.muspice.dev"),
            "Muspice Dev"
        );
        // `tauri.dev.conf.json`の`identifier`と、ここでの見分け方が食い違わない
        let dev_config: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tauri.dev.conf.json"
        )))
        .unwrap();
        let identifier = dev_config["identifier"].as_str().unwrap();
        assert_eq!(default_music_folder_name(identifier), DEV_MUSIC_FOLDER_NAME);
    }

    #[test]
    fn test_default_folder_is_created_and_set() {
        let dir = TempDir::new();
        let state = test_state();
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);

        let result =
            change_music_folder(&state, &folder, true, ChangeMode::AskIfRemoving, &|_| {}).unwrap();

        assert!(matches!(result, MusicFolderChange::Set { .. }));
        assert!(folder.is_dir());
        assert_eq!(music_folder_path(&state), Some(path_str(&folder)));
        // 2回目は作らない（中のファイルも、そのまま）
        fs::write(folder.join("memo.txt"), b"memo").unwrap();
        assert!(!create_default_folder(&folder).unwrap());
        assert!(folder.join("memo.txt").exists());
    }

    /// 起動時に音楽フォルダがなければ、既定のフォルダを作って音楽フォルダにする（作ったフォルダは空のため、
    /// 読み込まない）。次の起動では、何もしない
    #[test]
    fn test_startup_creates_and_sets_the_default_folder() {
        let dir = TempDir::new();
        let state = test_state();
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);

        assert_eq!(ensure_music_folder_in(&state, &folder).unwrap(), None);
        assert!(folder.is_dir());
        assert_eq!(music_folder_path(&state), Some(path_str(&folder)));

        fs::remove_dir(&folder).unwrap();
        assert_eq!(ensure_music_folder_in(&state, &folder).unwrap(), None);
        // 音楽フォルダがある時は、フォルダを作り直さない（見つからないフォルダとして出す）
        assert!(!folder.exists());
        assert_eq!(folder_paths(&state), [path_str(&folder)]);
    }

    /// 起動時に、すでにあった既定のフォルダを登録した時は、中の曲を読み込むフォルダとして返す
    #[test]
    fn test_startup_scans_an_existing_default_folder() {
        let dir = TempDir::new();
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);
        fs::create_dir_all(&folder).unwrap();
        write_wav(&folder.join("a.wav"));
        let state = test_state();

        let folder_id = ensure_music_folder_in(&state, &folder).unwrap();

        let music_folder = state.with_db(|db| find_music_folder(db)).unwrap().unwrap();
        assert_eq!(folder_id, Some(music_folder.id));
        assert_eq!(music_folder.path, path_str(&folder));
        assert!(folder.join("a.wav").exists());
    }

    /// 起動時に音楽フォルダがあれば、既定のフォルダを作らず、何も変えない
    #[test]
    fn test_startup_keeps_the_current_music_folder() {
        let dir = TempDir::new();
        let nas = dir.path().join("NAS");
        fs::create_dir_all(&nas).unwrap();
        let state = test_state();
        change(&state, &nas);
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);

        assert_eq!(ensure_music_folder_in(&state, &folder).unwrap(), None);
        assert!(!folder.exists());
        assert_eq!(music_folder_path(&state), Some(path_str(&nas)));
    }

    /// 起動時に、既定のフォルダが登録済みのフォルダの中なら、そのフォルダを音楽フォルダにし、作ったフォルダを消す
    #[test]
    fn test_startup_marks_the_folder_that_contains_the_default_folder() {
        let dir = TempDir::new();
        let state = test_state();
        state
            .with_db(|db| register_folder(db, &path_str(dir.path()), &[]))
            .unwrap();
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);

        assert_eq!(ensure_music_folder_in(&state, &folder).unwrap(), None);
        assert!(!folder.exists());
        assert_eq!(music_folder_path(&state), Some(path_str(dir.path())));
        assert_eq!(folder_paths(&state), [path_str(dir.path())]);
    }

    /// 外す曲がある時は、確認を求め、何も変えない（既定の音楽フォルダも、まだ作らない）
    #[test]
    fn test_asks_before_removing_tracks() {
        let dir = TempDir::new();
        let old = dir.path().join("old");
        fs::create_dir_all(&old).unwrap();
        write_wav(&old.join("a.wav"));
        let state = test_state();
        change(&state, &old);
        create_playlist_with_all_tracks(&state, "Drive");
        let folder = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);

        let result =
            change_music_folder(&state, &folder, true, ChangeMode::AskIfRemoving, &|_| {}).unwrap();

        assert_eq!(
            result,
            MusicFolderChange::ConfirmReplace {
                path: path_str(&folder),
                removed_track_count: 1,
                kept_track_count: 0,
                playlist_count: 1,
            }
        );
        assert!(!folder.exists());
        assert_eq!(music_folder_path(&state), Some(path_str(&old)));
        assert_eq!(tracks(&state).len(), 1);
    }

    /// 置き換えると、新しいフォルダの外の曲・ほかのライブラリフォルダ・通常のプレイリストを外し、
    /// 新しいフォルダの曲を読み込む（オートプレイリストは残し、ファイルは消さない）
    #[test]
    fn test_replace_removes_tracks_folders_and_regular_playlists() {
        let dir = TempDir::new();
        let old = dir.path().join("old");
        let other = dir.path().join("other");
        let new = dir.path().join("new");
        for folder in [&old, &other, &new] {
            fs::create_dir_all(folder).unwrap();
        }
        write_wav(&old.join("a.wav"));
        write_wav(&new.join("b.wav"));
        let state = test_state();
        change(&state, &old);
        state
            .with_db(|db| register_folder(db, &path_str(&other), &[]))
            .unwrap();
        create_playlist_with_all_tracks(&state, "Drive");
        state
            .with_db(|db| {
                crate::playlist::create_playlist_folder(db, "Car")?;
                crate::smart_playlist::create_smart_playlist(
                    db,
                    "自動",
                    &crate::smart_playlist::SmartRules::unreadable(),
                )
                .map(|_| ())
            })
            .unwrap();
        let backups = dir.path().join("backups");
        let write_backup = |db: &Connection| {
            let meta = BackupMeta {
                app_version: "test",
                settings_json: None,
            };
            create_backup_in(&backups, BackupKind::BeforeMusicFolderChange, db, &meta)
        };

        let result = change_music_folder(
            &state,
            &new,
            false,
            ChangeMode::Replace {
                backup: Some(&write_backup),
            },
            &|_| {},
        )
        .unwrap();

        let MusicFolderChange::Set {
            imported: Some(imported),
            replaced: Some(replaced),
            ..
        } = result
        else {
            panic!("not replaced: {:?}", result);
        };
        assert_eq!(imported.imported_count, 1);
        assert_eq!(replaced.removed_track_count, 1);
        assert_eq!(replaced.removed_playlist_count, 1);
        let backup = PathBuf::from(replaced.backup_path.unwrap());
        assert!(backup.is_file() && backup.starts_with(&backups));
        assert_eq!(tracks(&state), [("b.wav".to_string(), 0)]);
        assert_eq!(folder_paths(&state), [path_str(&new)]);
        assert_eq!(music_folder_path(&state), Some(path_str(&new)));
        // プレイリストとフォルダはすべて消え、オートプレイリストは残る
        assert!(playlist_names(&state).is_empty());
        let folders = state
            .with_db(|db| crate::playlist::get_playlist_folders(db))
            .unwrap();
        assert!(folders.is_empty());
        let smart = state
            .with_db(|db| crate::smart_playlist::get_all_smart_playlists(db))
            .unwrap();
        assert_eq!(smart[0].name, "自動");
        assert!(old.join("a.wav").exists());
    }

    /// 確かめた後に新しいフォルダが読めなくなった（外れたドライブなど）場合は、何も消さない
    #[test]
    fn test_replace_keeps_the_library_when_the_new_folder_is_gone() {
        let dir = TempDir::new();
        let old = dir.path().join("old");
        let other = dir.path().join("other");
        let new = dir.path().join("new");
        for folder in [&old, &other, &new] {
            fs::create_dir_all(folder).unwrap();
        }
        write_wav(&old.join("a.wav"));
        let state = test_state();
        change(&state, &old);
        state
            .with_db(|db| register_folder(db, &path_str(&other), &["Podcasts".to_string()]))
            .unwrap();
        create_playlist_with_all_tracks(&state, "Drive");
        assert!(matches!(
            change(&state, &new),
            MusicFolderChange::ConfirmReplace { .. }
        ));
        fs::remove_dir_all(&new).unwrap();
        let backups = dir.path().join("backups");
        let write_backup = |db: &Connection| {
            let meta = BackupMeta {
                app_version: "test",
                settings_json: None,
            };
            create_backup_in(&backups, BackupKind::BeforeMusicFolderChange, db, &meta)
        };

        let result = change_music_folder(
            &state,
            &new,
            false,
            ChangeMode::Replace {
                backup: Some(&write_backup),
            },
            &|_| {},
        );

        assert!(matches!(result, Err(AppError::NotFound(_))), "{result:?}");
        assert_eq!(tracks(&state), [("a.wav".to_string(), 0)]);
        assert_eq!(folder_paths(&state), [path_str(&old), path_str(&other)]);
        assert_eq!(music_folder_path(&state), Some(path_str(&old)));
        assert_eq!(playlist_names(&state), ["Drive"]);
        // 読み込まないフォルダの記録も残り、バックアップは書かない
        let exclusions = state
            .with_db(|db| {
                let other = find_folder_by_path(db, &path_str(&other))?.unwrap();
                find_exclusions(db, &other.id)
            })
            .unwrap();
        assert_eq!(exclusions.len(), 1);
        assert!(!backups.exists());
    }

    /// 確認を求めた時にあった既定の音楽フォルダが、置き換える時になくなっていたら、作り直さずに
    /// やめる（何も消さない）。確認を求めた時になかった既定のフォルダは、置き換える時に作る
    #[test]
    fn test_default_folder_is_recreated_only_when_it_was_missing_at_first() {
        let dir = TempDir::new();
        let music = dir.path().join("Music");
        let folder = music.join(DEFAULT_MUSIC_FOLDER_NAME);
        fs::create_dir_all(&folder).unwrap();
        write_wav(&music.join("a.wav"));
        write_wav(&folder.join("b.wav"));
        let state = test_state();
        change(&state, &music);
        create_playlist_with_all_tracks(&state, "Drive");

        // 預かった時にあったフォルダ（中に曲がある）が、確かめている間になくなった
        let pending = PendingChange::new(folder.clone(), true);
        assert!(!pending.create_if_missing);
        fs::remove_dir_all(&folder).unwrap();
        let result = change_music_folder(
            &state,
            &pending.folder,
            pending.create_if_missing,
            ChangeMode::Replace { backup: None },
            &|_| {},
        );

        assert!(matches!(result, Err(AppError::NotFound(_))), "{result:?}");
        assert!(!folder.exists());
        assert_eq!(tracks(&state).len(), 2);
        assert_eq!(folder_paths(&state), [path_str(&music)]);
        assert_eq!(music_folder_path(&state), Some(path_str(&music)));
        assert_eq!(playlist_names(&state), ["Drive"]);

        // 預かった時になかった既定のフォルダ（初めて選んだ）は、置き換える時に作る
        let pending = PendingChange::new(folder.clone(), true);
        assert!(pending.create_if_missing);
        let result = change_music_folder(
            &state,
            &pending.folder,
            pending.create_if_missing,
            ChangeMode::Replace { backup: None },
            &|_| {},
        )
        .unwrap();

        assert!(matches!(result, MusicFolderChange::Set { .. }));
        assert!(folder.is_dir());
        assert_eq!(music_folder_path(&state), Some(path_str(&folder)));
        // ダイアログで選んだフォルダは、なくても作らない
        assert!(!PendingChange::new(dir.path().join("picked"), false).create_if_missing);
    }

    /// 新しいフォルダを走査できない場合（フォルダではなくファイルだった・読めない）も、何も消さない。
    /// 外す曲がなく、確かめずに音楽フォルダにする経路でも同じ
    #[test]
    fn test_unreadable_new_folder_changes_nothing() {
        let dir = TempDir::new();
        let old = dir.path().join("old");
        fs::create_dir_all(&old).unwrap();
        write_wav(&old.join("a.wav"));
        let state = test_state();
        change(&state, &old);
        create_playlist_with_all_tracks(&state, "Drive");
        let missing = dir.path().join("missing");

        // 走査が失敗する（`apply_change`を直接呼び、フォルダがあるかの確認を通さない）
        for delete_playlists in [true, false] {
            let result = apply_change(&state, &path_str(&missing), delete_playlists, &|_| {});
            assert!(matches!(result, Err(AppError::Io(_))), "{result:?}");
            assert_eq!(tracks(&state), [("a.wav".to_string(), 0)]);
            assert_eq!(folder_paths(&state), [path_str(&old)]);
            assert_eq!(music_folder_path(&state), Some(path_str(&old)));
            assert_eq!(playlist_names(&state), ["Drive"]);
        }

        // 確かめずに音楽フォルダにする経路（ライブラリが空）でも、ほかのライブラリフォルダの記録を消さない
        let empty = test_state();
        empty
            .with_db(|db| register_folder(db, &path_str(&old), &[]))
            .unwrap();
        let result =
            change_music_folder(&empty, &missing, false, ChangeMode::AskIfRemoving, &|_| {});
        assert!(matches!(result, Err(AppError::NotFound(_))), "{result:?}");
        assert_eq!(folder_paths(&empty), [path_str(&old)]);
    }

    /// 置き換えの後、新しいフォルダは、曲を読み込む前から音楽フォルダとして登録されている
    /// （読み込みが途中で失敗しても、再スキャンで続きを読み込める）
    #[test]
    fn test_new_folder_is_registered_with_the_mark_in_one_step() {
        let dir = TempDir::new();
        let new = dir.path().join("new");
        fs::create_dir_all(new.join("MusicBee")).unwrap();
        write_wav(&new.join("b.wav"));
        let state = test_state();
        let conn = crate::db::open_in_memory();
        conn.execute(
            "INSERT INTO library_folders (id, path, added_at, is_music_folder)
             VALUES ('f1', '/elsewhere', '2026-01-01T00:00:00Z', 1)",
            [],
        )
        .unwrap();

        let id = crate::library_folder::replace_folders_with_music_folder(
            &conn,
            &path_str(&new),
            &["MusicBee".to_string()],
        )
        .unwrap();

        let folders = find_all_folders(&conn).unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].id, id);
        assert!(folders[0].is_music_folder);
        assert_eq!(find_exclusions(&conn, &id).unwrap().len(), 1);

        // アプリの経路でも、既知のアプリのフォルダを読み込まないフォルダとして記録する
        let MusicFolderChange::Set { imported, .. } = change(&state, &new) else {
            panic!("not set as the music folder");
        };
        assert_eq!(imported.unwrap().imported_count, 1);
        let exclusions = state
            .with_db(|db| {
                let folder = find_music_folder(db)?.unwrap();
                find_exclusions(db, &folder.id)
            })
            .unwrap();
        assert_eq!(exclusions.len(), 1);
        assert_eq!(exclusions[0].path, "MusicBee");
    }

    /// 前のライブラリフォルダの中のフォルダに変えると、中の曲は記録（再生回数など）を残す
    #[test]
    fn test_replace_keeps_tracks_inside_the_new_folder() {
        let dir = TempDir::new();
        let inner = dir.path().join(DEFAULT_MUSIC_FOLDER_NAME);
        fs::create_dir_all(&inner).unwrap();
        write_wav(&dir.path().join("x.wav"));
        write_wav(&inner.join("y.wav"));
        let state = test_state();
        change(&state, dir.path());
        state
            .with_db(|db| {
                db.execute("UPDATE tracks SET play_count = 3", [])
                    .map_err(|e| AppError::Database(e.to_string()))
            })
            .unwrap();
        // `~/Music`の中の`Muspice`のように、ライブラリフォルダの中のフォルダも選べる
        assert!(matches!(
            change(&state, &inner),
            MusicFolderChange::ConfirmReplace {
                removed_track_count: 1,
                kept_track_count: 1,
                ..
            }
        ));

        replace(&state, &inner);

        assert_eq!(tracks(&state), [("y.wav".to_string(), 3)]);
        assert_eq!(folder_paths(&state), [path_str(&inner)]);
        assert_eq!(music_folder_path(&state), Some(path_str(&inner)));
    }

    /// 外す曲がない時（新しいフォルダが今の曲をすべて含む時）は、確かめずに音楽フォルダにし、
    /// プレイリストを残す
    #[test]
    fn test_outer_folder_keeps_playlists_without_confirmation() {
        let dir = TempDir::new();
        let inner = dir.path().join("Downloads");
        fs::create_dir_all(&inner).unwrap();
        write_wav(&inner.join("a.wav"));
        let state = test_state();
        change(&state, &inner);
        create_playlist_with_all_tracks(&state, "Drive");

        let result = change(&state, dir.path());

        let MusicFolderChange::Set {
            imported: Some(_),
            replaced: None,
            ..
        } = result
        else {
            panic!("not set as the music folder without asking: {:?}", result);
        };
        assert_eq!(tracks(&state), [("a.wav".to_string(), 0)]);
        assert_eq!(folder_paths(&state), [path_str(dir.path())]);
        assert_eq!(playlist_names(&state), ["Drive"]);
    }

    /// 空のフォルダも、ライブラリフォルダとして登録して音楽フォルダにする
    #[test]
    fn test_empty_folder_becomes_music_folder() {
        let dir = TempDir::new();
        let state = test_state();

        let result = change(&state, dir.path());

        assert_eq!(
            result,
            MusicFolderChange::Set {
                path: path_str(dir.path()),
                imported: Some(ImportResult::default()),
                replaced: None,
            }
        );
        assert_eq!(folder_paths(&state), [path_str(dir.path())]);
        assert_eq!(music_folder_path(&state), Some(path_str(dir.path())));
    }

    /// OSの音楽フォルダのような構成では、曲を読み込み、ほかのアプリのフォルダは除外の一覧に入れる
    #[test]
    fn test_music_folder_imports_tracks_and_records_app_folder_exclusions() {
        let dir = TempDir::new();
        let music = dir.path().join("Music");
        for path in [
            "Artist/Album/01.wav",
            "Music/Media.localized/Music/a.wav",
            "MusicBee/Podcasts/b.wav",
            "GarageBand/c.wav",
        ] {
            let path = music.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_wav(&path);
        }
        fs::create_dir_all(music.join("Music/Music Library.musiclibrary")).unwrap();
        let state = test_state();
        let progress = std::cell::RefCell::new(Vec::new());

        let result =
            change_music_folder(&state, &music, false, ChangeMode::AskIfRemoving, &|event| {
                progress.borrow_mut().push(event.current_file);
            })
            .unwrap();

        let MusicFolderChange::Set {
            imported: Some(imported),
            ..
        } = result
        else {
            panic!("not set as the music folder: {:?}", result);
        };
        assert_eq!(imported.imported_count, 1);
        assert_eq!(*progress.borrow(), ["01.wav"]);
        assert_eq!(music_folder_path(&state), Some(path_str(&music)));
        let exclusions: Vec<String> = state
            .with_db(|db| {
                let folder = find_music_folder(db)?.unwrap();
                find_exclusions(db, &folder.id)
            })
            .unwrap()
            .into_iter()
            .map(|exclusion| exclusion.path)
            .collect();
        assert_eq!(exclusions, ["GarageBand", "Music", "MusicBee"]);
    }

    /// 登録済みのライブラリフォルダを選ぶと、印を付けるだけで読み込み直さない（ほかのフォルダの記録は外す）
    #[test]
    fn test_registered_folder_only_moves_the_mark() {
        let dir = TempDir::new();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        // 登録した後に置いた曲は、印を付けるだけでは読まない
        let state = test_state();
        change(&state, &first);
        state
            .with_db(|db| register_folder(db, second.to_str().unwrap(), &[]))
            .unwrap();
        write_wav(&second.join("later.wav"));

        let result = change(&state, &second);

        assert_eq!(
            result,
            MusicFolderChange::Set {
                path: path_str(&second),
                imported: None,
                replaced: None,
            }
        );
        assert_eq!(music_folder_path(&state), Some(path_str(&second)));
        assert_eq!(folder_paths(&state), [path_str(&second)]);
        assert!(tracks(&state).is_empty());
    }

    /// 今の音楽フォルダを選んだ場合は、何もしない
    #[test]
    fn test_current_music_folder_changes_nothing() {
        let dir = TempDir::new();
        let state = test_state();
        change(&state, dir.path());
        state
            .with_db(|db| register_folder(db, "/Volumes/Other", &[]))
            .unwrap();

        let result = replace(&state, dir.path());

        assert_eq!(
            result,
            MusicFolderChange::Set {
                path: path_str(dir.path()),
                imported: None,
                replaced: None,
            }
        );
        assert_eq!(folder_paths(&state).len(), 2);
    }

    /// 転送先デバイスのフォルダと重なるフォルダ（同じ・中・外側）は、音楽フォルダにできない（起動時の
    /// 既定の音楽フォルダも同じ。フォルダも作らない）
    #[test]
    fn test_folder_overlapping_a_device_cannot_be_the_music_folder() {
        let dir = TempDir::new();
        let device = dir.path().join("SD/Player");
        fs::create_dir_all(device.join("Music")).unwrap();
        write_wav(&device.join("Music/a.wav"));
        let state = test_state();
        state
            .with_db(|db| {
                crate::device::insert_device(
                    db,
                    "00000000-0000-4000-8000-000000000001",
                    "SD",
                    &path_str(&device),
                )
            })
            .unwrap();

        for folder in [device.clone(), device.join("Music"), dir.path().join("SD")] {
            let result =
                change_music_folder(&state, &folder, false, ChangeMode::AskIfRemoving, &|_| {});
            assert!(
                matches!(&result, Err(AppError::Validation(message)) if message.contains("SD")),
                "{}: {:?}",
                folder.display(),
                result
            );
        }
        let default_folder = device.join(DEFAULT_MUSIC_FOLDER_NAME);
        assert!(matches!(
            ensure_music_folder_in(&state, &default_folder),
            Err(AppError::Validation(_))
        ));
        assert!(!default_folder.exists());
        assert_eq!(music_folder_path(&state), None);
        assert!(tracks(&state).is_empty());

        // 重ならないフォルダは、音楽フォルダにできる
        let other = dir.path().join("Music");
        fs::create_dir_all(&other).unwrap();
        change(&state, &other);
        assert_eq!(music_folder_path(&state), Some(path_str(&other)));
    }

    /// 選んだフォルダは、もう一度「適用」できるよう、手放すまで持つ（選び直すと置き換える）
    #[test]
    fn test_picked_music_folder_is_kept_until_cleared() {
        let picked = PickedMusicFolder::default();
        assert!(picked.get().is_none());
        picked.hold(PathBuf::from("/a"));
        picked.hold(PathBuf::from("/b"));
        assert_eq!(picked.get(), Some(PathBuf::from("/b")));
        assert_eq!(picked.get(), Some(PathBuf::from("/b")));
        picked.clear();
        assert!(picked.get().is_none());
    }

    /// 預かった音楽フォルダは、取り出すと手放す
    #[test]
    fn test_pending_music_folder_is_taken_once() {
        let pending = PendingMusicFolder::default();
        pending.hold(PendingChange::new(PathBuf::from("/m"), false));
        assert!(pending.take().is_some());
        assert!(pending.take().is_none());
    }

    #[test]
    fn test_template_examples_are_relative_paths() {
        let track = |file_path: &str, album_artist: Option<&str>, disc: Option<i32>| Track {
            title: Some("Song".to_string()),
            artist: Some("Artist".to_string()),
            album: Some("Album".to_string()),
            album_artist: album_artist.map(str::to_string),
            track_number: Some(3),
            disc_number: disc,
            duration: Some(200),
            file_size: 4,
            ..crate::test_support::track("a1000000-0000-4000-8000-000000000001", file_path)
        };
        let template = Template::parse(crate::settings::DEFAULT_MUSIC_FOLDER_TEMPLATE).unwrap();

        assert_eq!(
            template_examples(
                &template,
                &[
                    track("/m/a.flac", Some("Various"), Some(1)),
                    track("/m/b.mp3", None, None),
                ]
            ),
            ["Various/Album/1-03 Song.flac", "Artist/Album/03 Song.mp3"]
        );
    }
}
