//! Tauriコマンドハンドラーモジュール
//!
//! 各ドメインごとにサブモジュールに分割されたコマンドをフラットにre-exportする。
//! lib.rsのuse文を変更不要にするため、全コマンドをここから公開する。

use crate::error::{AppError, AppResult};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

mod ai;
mod album_art;
mod backup;
mod convert;
mod device_tags;
mod devices;
mod import;
mod library_export;
mod library_folders;
mod library_xml;
mod loudness;
mod m3u;
mod metadata_cmd;
mod missing_tracks;
mod music_folder;
mod organize;
mod playback;
mod player;
mod playlist_cmd;
mod removed_tracks;
mod settings;
mod smart_playlist_cmd;
mod stats;
mod system;
mod track_editor;
mod tracks;

// インポート関連
pub use import::{
    ImportCancel, PendingImport, cancel_import, cancel_pending_import, import_dropped_files,
    import_files, import_folder, import_pending_folders, take_opened_files,
};
pub(crate) use import::{
    ImportRun, ImportTargets, ScannedImportFolder, copy_destination, import_and_notify,
};

// ライブラリフォルダ（インポートしたフォルダ）の一覧・削除・場所の付け替え・再スキャン・
// 読み込まないフォルダと、見つからない曲の削除
pub use library_folders::{
    PendingRelocation, RescanCancel, add_library_folder_exclusion,
    cancel_library_folder_relocation, cancel_library_rescan, get_library_folders,
    plan_library_folder_relocation, relocate_library_folder, remove_excluded_tracks,
    remove_library_folder, remove_library_folder_exclusion, remove_missing_tracks,
    rescan_library_folder, rescan_outside_tracks,
};
// 見つからない曲の場所の指定と、フォルダから探して結び付け直す（ADR-117）
pub use missing_tracks::{find_missing_tracks_in_folder, locate_track_file};
// ライブラリから削除した曲の一覧と、ライブラリへ戻す操作（ADR-141）
pub use removed_tracks::{get_removed_tracks, restore_removed_tracks};
// 自動の再スキャン（`library_sync`）が使う
pub(crate) use library_folders::{rescan_folder, rescan_outside};

// 音楽フォルダ（新しい曲を置く宛先）の設定と、書式の例
pub use music_folder::{
    PendingMusicFolder, PickedMusicFolder, cancel_music_folder_change, confirm_music_folder_change,
    get_music_folder, pick_music_folder, preview_music_folder_template, set_music_folder,
};
// 起動時に、音楽フォルダを用意する（ADR-139）
pub(crate) use music_folder::ensure_music_folder;

// 転送先デバイス（SDカードなどのフォルダ）の登録・設定・同期
pub use devices::{
    cancel_device_sync, eject_sync_device, get_sync_devices, get_sync_selection_summary,
    plan_device_sync, register_sync_device, relink_sync_device, remove_sync_device,
    run_device_sync, update_sync_device,
};
// デバイスの側で変えられたタグの確認と、ライブラリへの反映（ADR-195）
pub use device_tags::{import_device_tags, scan_device_tags};

// トラック取得・検索・フィルタリング・一覧（アルバム・アーティスト・ジャンル・作曲者）・削除
pub use tracks::{
    can_move_to_trash, delete_tracks_command, delete_tracks_with_files_command,
    get_album_artist_albums, get_album_tracks, get_albums, get_all_tracks, get_artist_albums,
    get_artists, get_composer_tracks, get_composers, get_genre_tracks, get_genres,
    get_unique_albums, get_unique_artists, get_unique_genres, search_tracks,
};

// メタデータ編集
pub use metadata_cmd::{
    apply_metadata_changes, get_tag_write_history, get_track_lyrics, get_track_tags,
    refresh_library_metadata, undo_tag_write, update_multiple_tracks_metadata,
    update_track_metadata,
};

// 形式の変換
pub use convert::{
    ConvertState, cancel_conversion, convert_tracks, get_convert_formats, plan_conversion,
};

// 音量（ラウドネス）の解析
pub use loudness::{cancel_loudness_scan, get_loudness_scan_status, start_loudness_scan};

// 曲の解析（テンポ・キー）と、AIシャッフルの選曲
pub use ai::{
    delete_music_analysis, get_music_analysis_status, pick_ai_shuffle_track, start_music_analysis,
    stop_music_analysis,
};

// ファイルの整理（タグに基づくリネーム・移動）
pub use organize::{OrganizeState, cancel_file_organize, organize_files, plan_file_organize};

// アルバムアートの編集（画像の選択・埋め込み・取り除き）と、情報の取得
pub use album_art::{
    PendingAlbumArt, get_album_art_info, pick_album_art, remove_album_art, set_album_art,
};

// 曲の情報の編集画面（別のウィンドウ。ADR-094）
pub use track_editor::{
    TRACK_EDITOR_WINDOW, TrackEditorState, focus_track_editor, get_track_editor_position,
    get_track_editor_tracks, move_track_editor, on_track_editor_closed, open_track_editor,
};

// プレイリスト管理
pub use playlist_cmd::{
    add_tracks_to_playlist, create_playlist, create_playlist_folder, create_playlist_with_tracks,
    delete_playlist, delete_playlist_folder, get_playlist_folders, get_playlist_tracks,
    get_playlists, move_playlist, remove_tracks_from_playlist, rename_playlist,
    rename_playlist_folder, reorder_playlist_folders, reorder_playlist_tracks, reorder_playlists,
    restore_playlist_tracks, set_playlist_description,
};

// オートプレイリスト（条件で曲を集めるプレイリスト。ADR-127）
pub use smart_playlist_cmd::{
    count_smart_playlist_tracks, create_smart_playlist, delete_smart_playlist,
    get_smart_playlist_tracks, get_smart_playlists, reorder_smart_playlists,
    reshuffle_smart_playlists, save_smart_playlist_as_playlist, update_smart_playlist,
    update_smart_playlist_info,
};

// ライブラリのXML（iTunes形式）の取り込み
pub use library_export::export_library;
pub use library_xml::import_library_xml;

// プレイリストのM3Uの読み込み・書き出し
pub use m3u::{
    export_all_playlists_m3u, export_playlist_m3u, export_smart_playlist_m3u, import_m3u_playlists,
};

// 再生状態・続きから再生する位置の保存と復元
pub use player::{
    clear_resume_position, get_playback_state, get_resume_positions, save_playback_state,
    save_resume_position,
};

// 再生エンジンと、OSのNow Playing
pub use playback::{
    get_output_devices, playback_pause, playback_play, playback_resume, playback_seek,
    playback_set_equalizer, playback_set_next, playback_set_shuffle, playback_set_speed,
    playback_set_volume, playback_stop, set_now_playing, take_pending_playback_controls,
};

// 統計（お気に入り・レーティング・再生回数・スキップ回数・再生履歴）
pub use stats::{
    clear_play_history, delete_play_history, get_favorite_tracks, get_most_played_tracks,
    get_play_history, increment_play_count, increment_skip_count, reset_play_counts, restore_plays,
    set_favorite, set_rating,
};

// 設定
pub use settings::{get_global_shortcuts, get_settings, save_settings, set_mini_player};

// システム
pub use system::{
    PROJECT_URL, attach_files_to_drag, copy_tracks, log_frontend_message, open_log_folder,
    open_project_page, set_window_close_guard, show_in_folder, take_startup_notices,
};

// ライブラリのデータ（DB・設定）のバックアップと復元
pub use backup::{
    PendingRestore, cancel_library_restore, choose_backup_folder, clear_backup_folder,
    export_library_backup, get_backup_folder, plan_library_restore, restore_library_backup,
    show_backup_folder,
};

/// ライブラリが変わったこと（`LibraryChanged`）を、すべてのウィンドウに知らせる
///
/// 曲の一覧・プレイリストなどのキャッシュを取り直させる。知らせられなくても、操作は成功として扱う
/// （ログに残す）。イベントを直に送らず、ここを呼ぶ。
pub(crate) fn notify_library_changed(app: &AppHandle) {
    use tauri_specta::Event;
    if let Err(e) = crate::events::LibraryChanged.emit(app) {
        log::warn!("Failed to emit library change event: {}", e);
    }
}

/// ファイルを選ぶダイアログ（メインウィンドウがあれば、その上に出す）
///
/// 読み書きするファイルはRust側のダイアログで選び、WebViewからはパスを受け取らない（ADR-005）。
fn file_dialog(app: &AppHandle) -> FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file();
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

/// フォルダを選ぶダイアログを開き、選んだフォルダを返す（選ばずに閉じた場合はNone）
///
/// フォルダもRust側のダイアログで選び、WebViewからはパスを受け取らない（ADR-065）。ダイアログ
/// （タイトル・開く場所・上に出すウィンドウ）は、呼び出し側が作る。ダイアログを開いている間は
/// スレッドを止めるため、ブロッキング処理用のスレッド（`run_blocking`）から呼ぶ。
fn pick_folder(dialog: FileDialogBuilder<tauri::Wry>) -> AppResult<Option<PathBuf>> {
    let Some(folder) = dialog.blocking_pick_folder() else {
        return Ok(None);
    };
    let path = folder
        .into_path()
        .map_err(|e| AppError::Io(format!("選んだフォルダを扱えません: {}", e)))?;
    if !path.is_absolute() || !path.is_dir() {
        return Err(AppError::NotFound(format!(
            "フォルダが見つかりません: {}",
            path.display()
        )));
    }
    Ok(Some(path))
}

/// 保存のダイアログで選んだパスに拡張子を補ったパスを、保存先にする
///
/// ダイアログが上書きを確かめたのは、選んだパスだけ。拡張子を補ったパスに別のファイルがある場合は、
/// 確かめずに置き換えないよう`VALIDATION`にする（選び直してもらう）。
/// @param chosen - ダイアログで選んだパス
/// @param completed - 拡張子を補ったパス（補う必要がなければ`chosen`と同じ）
fn completed_save_path(chosen: &Path, completed: PathBuf) -> AppResult<PathBuf> {
    // リンク切れのシンボリックリンクも、あるものとして扱う（たどった先へ書かない）
    if completed != chosen && std::fs::symlink_metadata(&completed).is_ok() {
        let name = completed
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Err(AppError::Validation(format!(
            "同じ名前のファイル（{}）があります。別の名前で保存してください",
            name
        )));
    }
    Ok(completed)
}

/// CUEシートの曲を含む操作を断る（ファイルを書き換える操作の前に呼ぶ。ADR-123）
fn reject_cue_tracks(app: &AppHandle, track_ids: &[String]) -> AppResult<()> {
    app.state::<crate::state::AppState>()
        .with_db(|db| crate::repository::ensure_no_cue_tracks(db, track_ids))
}

/// 重い同期処理をブロッキング処理用のスレッドで実行する
///
/// ファイルI/O・タグ解析・大量のDB書き込みをasyncコマンド内で直接行うと、
/// Tauriの非同期ランタイムのワーカースレッドを占有し、他のコマンドの応答が遅れる。
/// クロージャは`'static`である必要があるため、状態が必要な場合は
/// `AppHandle`を移動して`app.state::<AppState>()`で取得する。
async fn run_blocking<T, F>(f: F) -> AppResult<T>
where
    F: FnOnce() -> AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Io(format!("バックグラウンド処理が異常終了しました: {}", e)))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    /// 拡張子を補ったパスに別のファイルがあれば、確かめずに置き換えない
    #[test]
    fn test_completed_save_path_does_not_overwrite_unconfirmed_files() {
        let dir = TempDir::new();
        let chosen = dir.path().join("list.txt");
        let completed = dir.path().join("list.txt.m3u8");

        assert_eq!(
            completed_save_path(&chosen, completed.clone()).unwrap(),
            completed
        );
        std::fs::write(&completed, "前からあるファイル").unwrap();
        assert!(matches!(
            completed_save_path(&chosen, completed.clone()),
            Err(AppError::Validation(_))
        ));
        // ダイアログで選んだパスそのもの（上書きを確かめた）なら、そのまま
        assert_eq!(
            completed_save_path(&completed, completed.clone()).unwrap(),
            completed
        );
    }
}
