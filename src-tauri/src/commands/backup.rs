//! ライブラリのデータ（DB・設定）のバックアップ・復元のコマンド（ADR-073）
//!
//! 保存先・復元するファイルは、Rust側のダイアログで選ぶ（WebViewからパスを受け取らない。ADR-065）。
//! 復元は、選んだファイルを調べて預かり（`PendingRestore`）、画面で確かめてから行う。
//! 自動のバックアップの追加の保存先（ADR-180）も、Rust側のダイアログで選ぶ。

use super::{completed_save_path, pick_folder, run_blocking};
use crate::backup::{
    BACKUP_EXTENSION, BackupKind, BackupMeta, BackupProblem, backups_dir, create_backup_in,
    discard_staged_restore, inspect_backup, settings_json, stage_restore, write_backup,
};
use crate::backup_folder::{BackupFolderState, BackupFolderStatus};
use crate::error::{AppError, AppResult, reason};
use crate::settings::{Language, SettingsState};
use crate::state::AppState;
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// ダイアログの文言（設定の言語に合わせる）
struct Labels {
    save_title: &'static str,
    restore_title: &'static str,
    folder_title: &'static str,
    filter: &'static str,
    /// 保存するファイルの、既定の名前（日付の前）
    file_name: &'static str,
}

impl Labels {
    fn for_language(language: Language) -> Self {
        match language {
            Language::Ja => Self {
                save_title: "ライブラリのバックアップを保存",
                restore_title: "復元するバックアップを選択",
                folder_title: "自動のバックアップの追加の保存先を選択",
                filter: "Muspiceのバックアップ",
                file_name: "Muspiceのバックアップ",
            },
            Language::En => Self {
                save_title: "Save a Library Backup",
                restore_title: "Select a Backup to Restore",
                folder_title: "Select an Additional Folder for Automatic Backups",
                filter: "Muspice Backups",
                file_name: "Muspice Backup",
            },
        }
    }
}

/// バックアップを保存した結果
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BackupSaved {
    /// 保存したファイル
    pub path: String,
    pub track_count: u32,
    pub playlist_count: u32,
}

/// 復元するファイルを選んだ結果
#[derive(Debug, PartialEq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RestorePlan {
    /// 復元できる（選んだファイルを預かる。復元するなら`restore_library_backup`、やめるなら
    /// `cancel_library_restore`）
    Ready {
        #[serde(rename = "fileName")]
        file_name: String,
        /// 作った日時（RFC 3339。DBのファイルそのものなど、分からなければnull）
        #[serde(rename = "createdAt")]
        created_at: Option<String>,
        #[serde(rename = "trackCount")]
        track_count: u32,
        #[serde(rename = "playlistCount")]
        playlist_count: u32,
        #[serde(rename = "libraryFolderCount")]
        library_folder_count: u32,
        /// 設定を含むか（含まなければ、設定は今のまま）
        #[serde(rename = "includesSettings")]
        includes_settings: bool,
    },
    /// Muspiceのバックアップ（DB）ではない
    NotBackup {
        #[serde(rename = "fileName")]
        file_name: String,
    },
    /// ファイルが壊れている
    Damaged {
        #[serde(rename = "fileName")]
        file_name: String,
    },
    /// 新しい版のアプリが作った、この版では復元できないバックアップ
    NewerFormat {
        #[serde(rename = "fileName")]
        file_name: String,
    },
}

crate::held::held_state! {
    /// 復元するファイルを選んでから、復元するかを決めるまで預かっているファイル（Tauriの管理状態。多くても1つ）
    pub struct PendingRestore(PathBuf);
}

/// アプリのデータのフォルダ
fn app_data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::Io(format!("アプリのデータのフォルダを取得できません: {}", e)))
}

/// 今の設定（バックアップに書く形）
fn current_settings_json(app: &AppHandle) -> AppResult<String> {
    settings_json(&app.state::<SettingsState>().get()?)
}

/// ライブラリのデータ（DB・設定）を、保存先を選ぶダイアログ（Rust側。呼び出したウィンドウの上に出す）で
/// 選んだファイルへバックアップする
///
/// 拡張子がなければ`.muspicebackup`を付ける。曲のファイルは含まない。
/// @returns 保存した結果（選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn export_library_backup(
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<BackupSaved>> {
    run_blocking(move || {
        let labels = Labels::for_language(crate::menu::current_language(&app_handle));
        let file_name = format!(
            "{} {}.{BACKUP_EXTENSION}",
            labels.file_name,
            jiff::ZonedDateTime::now().strftime("%Y-%m-%d")
        );
        let Some(file) = app_handle
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(labels.save_title)
            .add_filter(labels.filter, &[BACKUP_EXTENSION])
            .set_file_name(file_name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|e| AppError::Io(format!("保存先を扱えません: {}", e)))?;
        let path = completed_save_path(&path, with_backup_extension(path.clone()))?;
        save_backup(&app_handle, &path).map(Some)
    })
    .await
}

/// `export_library_backup`のダイアログの後の処理
fn save_backup(app: &AppHandle, path: &Path) -> AppResult<BackupSaved> {
    let settings = current_settings_json(app)?;
    let version = app.package_info().version.to_string();
    let meta = BackupMeta {
        app_version: &version,
        settings_json: Some(&settings),
    };
    app.state::<AppState>()
        .with_db(|db| write_backup(db, path, &meta))?;
    let info = inspect_backup(path)
        .map_err(|_| AppError::Io("保存したバックアップを読めません".to_string()))?;
    log::info!("Saved backup: {}", path.display());
    Ok(BackupSaved {
        path: path.to_string_lossy().into_owned(),
        track_count: info.track_count,
        playlist_count: info.playlist_count,
    })
}

/// 拡張子がなければ`.muspicebackup`を付ける（ほかの拡張子は、利用者が付けたものとして残す）
fn with_backup_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(format!(".{BACKUP_EXTENSION}"));
    PathBuf::from(name)
}

/// 復元するファイルを選ぶダイアログ（Rust側。呼び出したウィンドウの上に、アプリのバックアップのフォルダを
/// 開いた状態で出す）を開き、復元できるかと、中身の件数を返す
///
/// Muspiceのバックアップのほか、DBのファイルそのもの（Time Machineから取り出した`muspice.db`など）も
/// 選べる（設定は含まない）。復元できるファイルなら預かる（`Ready`）。
/// @returns 選んだ結果（選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn plan_library_restore(
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<RestorePlan>> {
    run_blocking(move || {
        let pending = app_handle.state::<PendingRestore>();
        // 前に選んだファイルは手放す（選び直したファイルだけを復元する）
        pending.take();

        let labels = Labels::for_language(crate::menu::current_language(&app_handle));
        let mut dialog = app_handle
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(labels.restore_title)
            .add_filter(labels.filter, &[BACKUP_EXTENSION, "db"]);
        let backups = backups_dir(&app_data_dir(&app_handle)?);
        if backups.is_dir() {
            dialog = dialog.set_directory(backups);
        }
        let Some(file) = dialog.blocking_pick_file() else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|e| AppError::Io(format!("選んだファイルを扱えません: {}", e)))?;
        if !path.is_file() {
            return Err(AppError::NotFound(format!(
                "ファイルが見つかりません: {}",
                path.display()
            )));
        }

        let plan = plan_restore(&path);
        if matches!(plan, RestorePlan::Ready { .. }) {
            pending.hold(path);
        }
        Ok(Some(plan))
    })
    .await
}

/// 選んだファイルを調べ、復元できるかを返す
fn plan_restore(path: &Path) -> RestorePlan {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match inspect_backup(path) {
        Ok(info) => RestorePlan::Ready {
            file_name,
            created_at: info.created_at,
            track_count: info.track_count,
            playlist_count: info.playlist_count,
            library_folder_count: info.library_folder_count,
            includes_settings: info.includes_settings,
        },
        Err(BackupProblem::NotBackup) => RestorePlan::NotBackup { file_name },
        Err(BackupProblem::Damaged) => RestorePlan::Damaged { file_name },
        Err(BackupProblem::NewerFormat) => RestorePlan::NewerFormat { file_name },
    }
}

/// 預かっているファイル（`plan_library_restore`で選んだもの）から、ライブラリのデータを復元し、アプリを再起動する
///
/// 復元するDB（と設定）を用意し、今のDBと設定をアプリのバックアップのフォルダへ退避してから、
/// 再起動を求める（DBは、次の起動で開く前に置き換える）。インポート・再スキャンが終わるのを待ってから行う。
/// 預かっているファイルがなければ`NOT_FOUND`。
#[tauri::command]
pub async fn restore_library_backup(app_handle: AppHandle) -> AppResult<()> {
    run_blocking(move || {
        let source = app_handle
            .state::<PendingRestore>()
            .take()
            .ok_or_else(|| AppError::NotFound("復元するファイルが選ばれていません".to_string()))?;
        let app_data = app_data_dir(&app_handle)?;
        let state = app_handle.state::<AppState>();
        {
            // 取り込み・再スキャン・ファイルの整理の途中で再起動しないよう、終わるまで待つ
            let _scan = state.lock_library_scan();
            let settings = current_settings_json(&app_handle)?;
            let version = app_handle.package_info().version.to_string();
            let meta = BackupMeta {
                app_version: &version,
                settings_json: Some(&settings),
            };
            let saved = stage_restore_keeping_current(state.inner(), &source, &app_data, &meta)?;
            log::info!(
                "Moved the current library aside before restoring: {}",
                saved.display()
            );
        }
        log::info!(
            "Prepared restore from backup; restarting: {}",
            source.display()
        );
        app_handle.request_restart();
        Ok(())
    })
    .await
}

/// 復元を用意し、今のライブラリのデータを`backups/`へ退避する（`restore_library_backup`の本体）
///
/// 先に復元を用意する。退避の後の世代の整理（`prune_backups`）は、いちばん古い「復元前の退避」を消す。
/// 復元の元にそのファイルを選んだ時に、退避を先に行うと、元のファイルが消えて復元できなくなる
/// （戻りたかった時点のバックアップを失う）。退避できなかった場合は、用意した復元を捨てる（今のデータを
/// 残さずに、次の起動で置き換えない）。
///
/// @returns 退避したファイル
fn stage_restore_keeping_current(
    state: &AppState,
    source: &Path,
    app_data: &Path,
    meta: &BackupMeta,
) -> AppResult<PathBuf> {
    stage_restore(source, app_data)?;
    state
        .with_db(|db| create_backup_in(&backups_dir(app_data), BackupKind::BeforeRestore, db, meta))
        .inspect_err(|_| discard_staged_restore(app_data))
}

/// 預かっている復元するファイルを手放す（預かっていなければ、何もしない）
#[tauri::command]
pub fn cancel_library_restore(pending: tauri::State<'_, PendingRestore>) -> AppResult<()> {
    pending.take();
    Ok(())
}

/// 自動のバックアップの、追加の保存先の状態（フォルダには触れず、記録から返す）
#[tauri::command]
pub async fn get_backup_folder(
    state: State<'_, BackupFolderState>,
) -> AppResult<BackupFolderStatus> {
    Ok(state.status())
}

/// 自動のバックアップの追加の保存先を、フォルダを選ぶダイアログ（Rust側。呼び出したウィンドウの上に出す）で
/// 選ぶ
///
/// 選んだら、すぐにそのフォルダへ作り始める（終わるのは待たない。設定`autoBackup`がオフなら作らない）。
/// アプリのデータのフォルダの中は`VALIDATION`。
/// @returns 選んだ後の状態（選ばずに閉じた場合はnull）
#[tauri::command]
pub async fn choose_backup_folder(
    window: WebviewWindow,
    app_handle: AppHandle,
) -> AppResult<Option<BackupFolderStatus>> {
    run_blocking(move || {
        let labels = Labels::for_language(crate::menu::current_language(&app_handle));
        let dialog = app_handle
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(labels.folder_title);
        let Some(folder) = pick_folder(dialog)? else {
            return Ok(None);
        };
        ensure_outside_app_data(&folder, &app_data_dir(&app_handle)?)?;

        let state = app_handle.state::<BackupFolderState>();
        state.set_folder(Some(folder))?;
        // 選んだことは保存できているため、作れなくても失敗にしない（次の確認の時に、やり直す）
        if let Err(e) = crate::backup::check_auto_backup(&app_handle) {
            log::warn!("Automatic backup failed: {}", e);
        }
        Ok(Some(state.status()))
    })
    .await
}

/// 追加の保存先が、アプリのデータのフォルダの中ではないことを確かめる（同じ場所に作っても、守りにならない）
fn ensure_outside_app_data(folder: &Path, app_data_dir: &Path) -> AppResult<()> {
    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if resolve(folder).starts_with(resolve(app_data_dir)) {
        return Err(AppError::Validation(
            reason::BACKUP_FOLDER_IN_APP_DATA.to_string(),
        ));
    }
    Ok(())
}

/// 自動のバックアップの追加の保存先を解除する（フォルダにあるバックアップは消さない）
#[tauri::command]
pub async fn clear_backup_folder(
    state: State<'_, BackupFolderState>,
) -> AppResult<BackupFolderStatus> {
    state.set_folder(None)?;
    Ok(state.status())
}

/// 自動のバックアップの追加の保存先を、システムのファイルマネージャーで開く
///
/// 選んでいない・フォルダが見つからない場合は`NOT_FOUND`。
#[tauri::command]
pub async fn show_backup_folder(app_handle: AppHandle) -> AppResult<()> {
    // 止まったドライブでは、フォルダを確かめるだけでも戻らないことがある
    run_blocking(move || {
        let folder = app_handle
            .state::<BackupFolderState>()
            .folder()
            .filter(|folder| folder.is_dir())
            .ok_or_else(|| AppError::NotFound(reason::BACKUP_FOLDER_MISSING.to_string()))?;
        tauri_plugin_opener::open_path(&folder, None::<&str>)
            .map_err(|e| AppError::Io(format!("フォルダを開けませんでした: {}", e)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use rusqlite::Connection;
    use std::fs;

    #[test]
    fn test_with_backup_extension() {
        assert_eq!(
            with_backup_extension(PathBuf::from("/b/Backup")),
            PathBuf::from("/b/Backup.muspicebackup")
        );
        assert_eq!(
            with_backup_extension(PathBuf::from("/b/Backup.muspicebackup")),
            PathBuf::from("/b/Backup.muspicebackup")
        );
        assert_eq!(
            with_backup_extension(PathBuf::from("/b/library.db")),
            PathBuf::from("/b/library.db")
        );
    }

    /// 選んだファイルの中身を、復元できるか（できなければ理由）として返す
    #[test]
    fn test_plan_restore_describes_the_file() {
        let dir = TempDir::new();
        let backup = dir.path().join("a.muspicebackup");
        let conn = crate::db::open_in_memory();
        conn.execute_batch(
            "INSERT INTO tracks (id, file_path, file_name) VALUES ('t1', '/m/a.mp3', 'a.mp3');
             INSERT INTO library_folders (id, path) VALUES ('f1', '/m');",
        )
        .unwrap();
        let meta = BackupMeta {
            app_version: "0.1.0",
            settings_json: Some("{}"),
        };
        write_backup(&conn, &backup, &meta).unwrap();

        let RestorePlan::Ready {
            file_name,
            created_at,
            track_count,
            playlist_count,
            library_folder_count,
            includes_settings,
        } = plan_restore(&backup)
        else {
            panic!("the restore should be possible");
        };
        assert_eq!(file_name, "a.muspicebackup");
        assert!(created_at.is_some());
        assert_eq!(
            (
                track_count,
                playlist_count,
                library_folder_count,
                includes_settings
            ),
            (1, 0, 1, true)
        );

        let text = dir.path().join("notes.txt");
        fs::write(&text, "x".repeat(4096)).unwrap();
        assert_eq!(
            plan_restore(&text),
            RestorePlan::NotBackup {
                file_name: "notes.txt".to_string()
            }
        );
        Connection::open(&backup)
            .unwrap()
            .execute(
                "UPDATE backup_meta SET value = '2' WHERE key = 'format_version'",
                [],
            )
            .unwrap();
        assert_eq!(
            plan_restore(&backup),
            RestorePlan::NewerFormat {
                file_name: "a.muspicebackup".to_string()
            }
        );
    }

    /// アプリのデータのフォルダと、その中は、追加の保存先にできない
    #[test]
    fn test_backup_folder_must_be_outside_app_data() {
        let dir = TempDir::new();
        let app_data = dir.path().join("app");
        let backups = backups_dir(&app_data);
        let outside = dir.path().join("app data copy");
        fs::create_dir_all(&backups).unwrap();
        fs::create_dir_all(&outside).unwrap();

        for folder in [&app_data, &backups] {
            assert!(matches!(
                ensure_outside_app_data(folder, &app_data),
                Err(AppError::Validation(_))
            ));
        }
        assert!(ensure_outside_app_data(&outside, &app_data).is_ok());
        // アプリのデータを含むフォルダは、選べる
        assert!(ensure_outside_app_data(dir.path(), &app_data).is_ok());
    }

    fn meta() -> BackupMeta<'static> {
        BackupMeta {
            app_version: "0.1.0",
            settings_json: None,
        }
    }

    /// 上限まである「復元前の退避」を作る（いちばん古いものにだけ、曲が1つ入っている）。古い順に返す
    fn saved_backups(app_data: &Path) -> Vec<PathBuf> {
        let backups = backups_dir(app_data);
        fs::create_dir_all(&backups).unwrap();
        let paths: Vec<PathBuf> = (1..=BackupKind::BeforeRestore.keep())
            .map(|day| {
                backups.join(format!(
                    "before-restore-202610{day:02}-120000.muspicebackup"
                ))
            })
            .collect();
        let oldest = crate::db::open_in_memory();
        oldest
            .execute_batch(
                "INSERT INTO tracks (id, file_path, file_name) VALUES ('t1', '/m/a.mp3', 'a.mp3');",
            )
            .unwrap();
        write_backup(&oldest, &paths[0], &meta()).unwrap();
        for path in &paths[1..] {
            write_backup(&crate::db::open_in_memory(), path, &meta()).unwrap();
        }
        paths
    }

    /// いちばん古い「復元前の退避」から復元しても、退避の後の世代の整理で、復元の元を失わない
    #[test]
    fn test_restoring_the_oldest_saved_backup_survives_pruning() {
        let dir = TempDir::new();
        let app_data = dir.path();
        let saved_before = saved_backups(app_data);
        let state = AppState::new(crate::db::open_in_memory());

        let saved =
            stage_restore_keeping_current(&state, &saved_before[0], app_data, &meta()).unwrap();

        assert!(saved.is_file());
        // 復元の元は、世代の整理で消える。復元は、その前に用意してある
        assert!(!saved_before[0].exists());
        assert!(crate::backup::apply_staged_restore(app_data).unwrap());
        let restored = Connection::open(app_data.join("muspice.db")).unwrap();
        let tracks: i64 = restored
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tracks, 1);
    }

    /// 今のライブラリのデータを退避できなかった時は、用意した復元を捨てる（次の起動で置き換えない）
    #[test]
    fn test_staged_restore_is_discarded_when_the_current_library_cannot_be_saved() {
        let dir = TempDir::new();
        let app_data = dir.path();
        let backup = dir.path().join("a.muspicebackup");
        write_backup(&crate::db::open_in_memory(), &backup, &meta()).unwrap();
        // バックアップのフォルダの場所にファイルがあり、退避を書けない
        fs::write(backups_dir(app_data), "").unwrap();
        let state = AppState::new(crate::db::open_in_memory());

        assert!(stage_restore_keeping_current(&state, &backup, app_data, &meta()).is_err());

        assert!(backup.is_file());
        assert!(!crate::backup::apply_staged_restore(app_data).unwrap());
    }

    /// 預かったファイルは、取り出すと手放す
    #[test]
    fn test_pending_restore_is_taken_once() {
        let pending = PendingRestore::default();
        pending.hold(PathBuf::from("/b/a.muspicebackup"));
        assert_eq!(pending.take(), Some(PathBuf::from("/b/a.muspicebackup")));
        assert_eq!(pending.take(), None);
    }
}
