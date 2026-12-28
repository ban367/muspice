//! システム関連コマンド

use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::track_copy::{CopiedTracks, CopyContent, write_to_clipboard};
use crate::track_drag;
use crate::validation::validate_track_id;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State, WebviewWindow};

/// トラックのファイルをシステムのファイルマネージャーで表示
///
/// WebViewから任意のパスを指定できないよう、トラックIDからDB上のパスを解決する。
#[tauri::command]
pub async fn show_in_folder(track_id: String, state: State<'_, AppState>) -> AppResult<()> {
    // トラックIDをバリデーション
    validate_track_id(&track_id)?;

    let file_path =
        state.with_db(|db| crate::repository::find_file_path_by_track_id(db, &track_id))?;
    // CUEシートの曲（仮のパス）は、CUEシートのファイルを見せる（ADR-123）
    let file_path = crate::cue::parse_virtual(&file_path)
        .map_or_else(|| PathBuf::from(&file_path), |(cue_path, _)| cue_path);
    let file_path = file_path.as_path();

    if !file_path.exists() {
        return Err(AppError::NotFound("ファイルが見つかりません".to_string()));
    }

    // OSごとのファイルマネージャー起動とファイル選択はopenerに任せる
    // （LinuxはFileManager1非対応の環境でもXDGポータル経由でフォルダを開く）
    tauri_plugin_opener::reveal_item_in_dir(file_path)
        .map_err(|e| AppError::Io(format!("ファイルマネージャーを開けませんでした: {}", e)))
}

/// 曲のファイルと曲名を、OSのペーストボードへコピーする（macOS。ADR-190）
///
/// `track_ids`は、コピーする順。見つからない曲は曲名だけをコピーし、その数を結果で返す。
/// ライブラリにない曲は飛ばす（1曲もなければ、ペーストボードを変えずに`NOT_FOUND`）。
#[tauri::command]
pub async fn copy_tracks(track_ids: Vec<String>, app: AppHandle) -> AppResult<CopiedTracks> {
    run_blocking(move || {
        let content = copy_content(&app, &track_ids)?;
        let result = content.result.clone();
        write_to_clipboard(&app, content)?;
        Ok(result)
    })
    .await
}

/// 始めたばかりの曲のドラッグに、曲のファイルと曲名を入れる（macOS。ADR-191）
///
/// 入れたものは、ウィンドウの外（Finderなど）へ落とした時に使われる。ドラッグがもう終わっていれば、
/// 何もしない。
#[tauri::command]
pub async fn attach_files_to_drag(track_ids: Vec<String>, app: AppHandle) -> AppResult<()> {
    let drag = track_drag::begin();
    run_blocking(move || track_drag::attach(&app, drag, copy_content(&app, &track_ids)?)).await
}

/// ペーストボードへ入れる、曲のファイルと曲名（`track_ids`の順）
///
/// ライブラリにない曲は飛ばす（1曲もなければ`NOT_FOUND`）。
fn copy_content(app: &AppHandle, track_ids: &[String]) -> AppResult<CopyContent> {
    for track_id in track_ids {
        validate_track_id(track_id)?;
    }
    let found = app
        .state::<AppState>()
        .with_db(|db| crate::repository::find_tracks_by_ids(db, track_ids))?;
    if found.is_empty() {
        return Err(AppError::NotFound("曲が見つかりません".to_string()));
    }
    Ok(CopyContent::new(
        track_ids.iter().filter_map(|id| found.get(id)),
    ))
}

/// プロジェクトのページ（GitHub）のURL
pub const PROJECT_URL: &str = "https://github.com/ban367/muspice";

/// プロジェクトのページを既定のブラウザで開く
///
/// WebViewから任意のURLを開けないよう、開く先は固定のURLに限る。
#[tauri::command]
pub async fn open_project_page() -> AppResult<()> {
    tauri_plugin_opener::open_url(PROJECT_URL, None::<&str>)
        .map_err(|e| AppError::Io(format!("ブラウザを開けませんでした: {}", e)))
}

/// 起動の途中で起きた、画面で知らせる問題を受け取る（受け取った分は、Rust側が手放す）
///
/// ライブラリのDBを開けずに空のライブラリで起動した・用意してあった復元を当てられなかった、など
/// （ADR-088）。メインウィンドウが、起動した時に1回呼ぶ。
#[tauri::command]
pub fn take_startup_notices(
    notices: State<'_, crate::startup::StartupNotices>,
) -> AppResult<Vec<crate::startup::StartupNotice>> {
    Ok(notices.take())
}

/// このウィンドウに、保存していない変更があるかを知らせる（曲の情報の編集画面・設定。ADR-193）
///
/// `unsaved`がtrueの間は、閉じるボタン・⌘Wで閉じずに`WindowCloseBlocked`を送り（画面が、破棄するかを
/// 確かめる）、アプリを終了する時も確かめる。画面は、変更がなくなった時と、ウィンドウを閉じる前に
/// falseを渡す。ほかのウィンドウからは`VALIDATION`。
#[tauri::command]
pub fn set_window_close_guard(unsaved: bool, window: WebviewWindow) -> AppResult<()> {
    crate::quit_guard::set_window_unsaved(window.app_handle(), window.label(), unsaved)
}

/// 画面（WebView）で起きたエラー・警告を、ログファイルに残す（ADR-089）
///
/// リリースビルドでは、WebViewのコンソールを見られないため、画面の`handleError`・受け止められなかった
/// エラーなどを、ここへ送る。文は1行にして切り、短い時間に多すぎる分は書かない
/// （`diagnostics::FrontendLogLimiter`）。書き込む先は、アプリのログだけ（WebViewから場所を選べない）。
#[tauri::command]
pub fn log_frontend_message(
    level: crate::diagnostics::FrontendLogLevel,
    message: String,
    limiter: State<'_, crate::diagnostics::FrontendLogLimiter>,
) -> AppResult<()> {
    limiter.log(level, &message);
    Ok(())
}

/// ログのフォルダを、システムのファイルマネージャーで開く（メニューの「ログのフォルダを開く」）
pub fn open_log_folder<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> AppResult<()> {
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|e| AppError::Io(format!("ログのフォルダを取得できません: {}", e)))?;
    tauri_plugin_opener::open_path(&dir, None::<&str>)
        .map_err(|e| AppError::Io(format!("ログのフォルダを開けませんでした: {}", e)))
}
