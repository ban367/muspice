mod ai_shuffle;
mod album_art;
mod ape_tag;
#[cfg(target_os = "macos")]
mod app_delegate;
mod atomic_file;
mod backup;
mod backup_folder;
mod cancel_scope;
mod commands;
mod copy_temp;
mod cue;
mod datetime;
mod db;
mod device;
mod device_manifest;
mod device_sync;
mod device_tags;
mod device_transfer;
mod diagnostics;
#[cfg(target_os = "macos")]
mod dock_menu;
mod dropped_files;
mod error;
mod events;
mod fd_limit;
mod file_organize;
mod global_shortcuts;
mod held;
mod job_state;
mod library;
mod library_export;
mod library_folder;
mod library_sync;
mod library_xml;
mod loudness;
mod loudness_scan;
mod lyrics;
mod m3u;
mod media_controls;
mod menu;
mod metadata;
mod mini_player;
mod models;
mod multi_value;
mod music_analysis;
mod music_folder_copy;
mod ogg_flac;
mod opened_files;
mod own_writes;
mod playback;
mod playback_state;
mod playlist;
mod playlist_export;
mod quit_guard;
mod rating_tag;
mod removed_tracks;
mod repository;
mod resume_positions;
// 使うのはスクリプトを受け取れるOS（macOS）だけで、ほかのOSでは状態を持つだけになる
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod scripting;
mod search_text;
mod settings;
mod sidecar;
mod smart_playlist;
mod startup;
mod state;
mod tag_history;
#[cfg(test)]
mod test_support;
mod track_copy;
mod track_drag;
mod track_notification;
mod track_relink;
mod transcode;
mod trash;
mod tray;
mod validation;
mod vorbis_tag;

use commands::{
    add_library_folder_exclusion, add_tracks_to_playlist, apply_metadata_changes,
    attach_files_to_drag, can_move_to_trash, cancel_conversion, cancel_device_sync,
    cancel_file_organize, cancel_import, cancel_library_folder_relocation, cancel_library_rescan,
    cancel_library_restore, cancel_loudness_scan, cancel_music_folder_change,
    cancel_pending_import, clear_resume_position, confirm_music_folder_change, convert_tracks,
    copy_tracks, count_smart_playlist_tracks, create_playlist, create_playlist_folder,
    create_playlist_with_tracks, create_smart_playlist, delete_playlist, delete_playlist_folder,
    delete_tracks_command, delete_tracks_with_files_command, eject_sync_device,
    export_all_playlists_m3u, export_library, export_library_backup, export_playlist_m3u,
    find_missing_tracks_in_folder, get_album_art_info, get_album_artist_albums, get_album_tracks,
    get_albums, get_all_tracks, get_artist_albums, get_artists, get_composer_tracks, get_composers,
    get_convert_formats, get_favorite_tracks, get_genre_tracks, get_genres, get_global_shortcuts,
    get_library_folders, get_loudness_scan_status, get_most_played_tracks, get_music_folder,
    get_output_devices, get_play_history, get_playback_state, get_playlist_folders,
    get_playlist_tracks, get_playlists, get_removed_tracks, get_resume_positions, get_settings,
    get_sync_devices, get_sync_selection_summary, get_tag_write_history, get_track_editor_position,
    get_track_editor_tracks, get_track_lyrics, get_track_tags, get_unique_albums,
    get_unique_artists, get_unique_genres, import_dropped_files, import_files, import_folder,
    import_library_xml, import_m3u_playlists, import_pending_folders, increment_play_count,
    increment_skip_count, locate_track_file, log_frontend_message, move_playlist,
    move_track_editor, open_project_page, open_track_editor, organize_files, pick_album_art,
    pick_music_folder, plan_conversion, plan_device_sync, plan_file_organize,
    plan_library_folder_relocation, plan_library_restore, playback_pause, playback_play,
    playback_resume, playback_seek, playback_set_equalizer, playback_set_next,
    playback_set_shuffle, playback_set_speed, playback_set_volume, playback_stop,
    preview_music_folder_template, refresh_library_metadata, register_sync_device,
    relink_sync_device, relocate_library_folder, remove_album_art, remove_excluded_tracks,
    remove_library_folder, remove_library_folder_exclusion, remove_missing_tracks,
    remove_sync_device, remove_tracks_from_playlist, rename_playlist, rename_playlist_folder,
    reorder_playlist_folders, reorder_playlist_tracks, reorder_playlists, rescan_library_folder,
    rescan_outside_tracks, reshuffle_smart_playlists, restore_library_backup,
    restore_playlist_tracks, restore_removed_tracks, run_device_sync, save_playback_state,
    save_resume_position, save_settings, search_tracks, set_album_art, set_favorite,
    set_mini_player, set_music_folder, set_now_playing, set_playlist_description, set_rating,
    set_window_close_guard, show_in_folder, start_loudness_scan, take_opened_files,
    take_pending_playback_controls, take_startup_notices, undo_tag_write,
    update_multiple_tracks_metadata, update_smart_playlist, update_sync_device,
    update_track_metadata,
};
use commands::{choose_backup_folder, clear_backup_folder, get_backup_folder, show_backup_folder};
use commands::{clear_play_history, delete_play_history, reset_play_counts, restore_plays};
use commands::{
    delete_music_analysis, get_music_analysis_status, pick_ai_shuffle_track, start_music_analysis,
    stop_music_analysis,
};
use commands::{
    delete_smart_playlist, export_smart_playlist_m3u, get_smart_playlist_tracks,
    get_smart_playlists, reorder_smart_playlists, save_smart_playlist_as_playlist,
    update_smart_playlist_info,
};
use commands::{import_device_tags, scan_device_tags};
use state::AppState;
use std::path::PathBuf;
use tauri::Manager;
use tauri::webview::WebviewWindowBuilder;
use tauri_specta::Event;

/// tauri-spectaビルダーを構築する
///
/// コマンド一覧はここで一元管理され、TypeScriptバインディング
/// （`src/lib/bindings.ts`）はデバッグビルド起動時に自動生成される。
fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        // エラーは{code, message}のAppErrorをthrowする（フロントのhandleErrorと整合）
        .error_handling(tauri_specta::ErrorHandlingMode::Throw)
        .commands(tauri_specta::collect_commands![
            import_folder,
            import_files,
            import_dropped_files,
            import_pending_folders,
            cancel_pending_import,
            cancel_import,
            take_opened_files,
            take_startup_notices,
            set_window_close_guard,
            log_frontend_message,
            get_library_folders,
            remove_library_folder,
            plan_library_folder_relocation,
            relocate_library_folder,
            cancel_library_folder_relocation,
            rescan_library_folder,
            rescan_outside_tracks,
            cancel_library_rescan,
            remove_missing_tracks,
            locate_track_file,
            find_missing_tracks_in_folder,
            get_removed_tracks,
            restore_removed_tracks,
            add_library_folder_exclusion,
            remove_excluded_tracks,
            remove_library_folder_exclusion,
            get_music_folder,
            set_music_folder,
            confirm_music_folder_change,
            cancel_music_folder_change,
            pick_music_folder,
            preview_music_folder_template,
            get_sync_devices,
            register_sync_device,
            update_sync_device,
            relink_sync_device,
            remove_sync_device,
            plan_device_sync,
            run_device_sync,
            scan_device_tags,
            import_device_tags,
            cancel_device_sync,
            get_sync_selection_summary,
            eject_sync_device,
            get_settings,
            save_settings,
            get_global_shortcuts,
            set_mini_player,
            export_library_backup,
            plan_library_restore,
            restore_library_backup,
            cancel_library_restore,
            get_backup_folder,
            choose_backup_folder,
            clear_backup_folder,
            show_backup_folder,
            get_all_tracks,
            search_tracks,
            get_unique_artists,
            get_unique_albums,
            get_unique_genres,
            get_albums,
            get_album_tracks,
            get_artists,
            get_artist_albums,
            get_album_artist_albums,
            get_genres,
            get_genre_tracks,
            get_composers,
            get_composer_tracks,
            get_track_tags,
            get_track_lyrics,
            update_track_metadata,
            update_multiple_tracks_metadata,
            apply_metadata_changes,
            get_tag_write_history,
            undo_tag_write,
            plan_file_organize,
            organize_files,
            cancel_file_organize,
            get_convert_formats,
            plan_conversion,
            convert_tracks,
            cancel_conversion,
            get_loudness_scan_status,
            start_loudness_scan,
            cancel_loudness_scan,
            get_music_analysis_status,
            start_music_analysis,
            stop_music_analysis,
            delete_music_analysis,
            pick_ai_shuffle_track,
            get_album_art_info,
            pick_album_art,
            set_album_art,
            remove_album_art,
            open_track_editor,
            get_track_editor_tracks,
            get_track_editor_position,
            move_track_editor,
            create_playlist,
            get_smart_playlists,
            create_smart_playlist,
            update_smart_playlist,
            update_smart_playlist_info,
            reorder_smart_playlists,
            delete_smart_playlist,
            get_smart_playlist_tracks,
            count_smart_playlist_tracks,
            reshuffle_smart_playlists,
            save_smart_playlist_as_playlist,
            export_smart_playlist_m3u,
            get_playlists,
            get_playlist_tracks,
            delete_playlist,
            rename_playlist,
            add_tracks_to_playlist,
            remove_tracks_from_playlist,
            restore_playlist_tracks,
            reorder_playlist_tracks,
            create_playlist_with_tracks,
            set_playlist_description,
            get_playlist_folders,
            create_playlist_folder,
            rename_playlist_folder,
            delete_playlist_folder,
            move_playlist,
            reorder_playlists,
            reorder_playlist_folders,
            import_m3u_playlists,
            export_playlist_m3u,
            export_all_playlists_m3u,
            import_library_xml,
            export_library,
            save_playback_state,
            get_playback_state,
            get_resume_positions,
            save_resume_position,
            clear_resume_position,
            playback_play,
            playback_set_next,
            playback_pause,
            playback_resume,
            playback_seek,
            playback_set_volume,
            take_pending_playback_controls,
            playback_set_speed,
            playback_set_equalizer,
            playback_set_shuffle,
            playback_stop,
            get_output_devices,
            set_now_playing,
            show_in_folder,
            copy_tracks,
            attach_files_to_drag,
            open_project_page,
            set_favorite,
            set_rating,
            increment_play_count,
            increment_skip_count,
            get_favorite_tracks,
            get_most_played_tracks,
            get_play_history,
            reset_play_counts,
            delete_play_history,
            restore_plays,
            clear_play_history,
            delete_tracks_command,
            delete_tracks_with_files_command,
            can_move_to_trash,
            refresh_library_metadata
        ])
        .events(tauri_specta::collect_events![
            events::ImportProgress,
            events::LibraryScanProgress,
            events::ConvertProgress,
            events::OrganizeProgress,
            events::LoudnessScanProgress,
            events::LoudnessScanFinished,
            events::MusicAnalysisProgress,
            events::DeviceSyncProgress,
            events::DeviceTagProgress,
            events::LibraryChanged,
            events::ClearPlayQueue,
            events::TracksEdited,
            events::TagsWritten,
            events::TrackEditorChanged,
            events::WindowCloseBlocked,
            events::ShowAboutDialog,
            events::OpenImportDialog,
            events::ImportFilesRequested,
            events::TracksOpened,
            events::ToggleSidebar,
            events::ToggleMiniPlayer,
            events::MenuCommand,
            events::SettingsChanged,
            events::PlaybackEvent,
            events::PlaybackControl
        ])
        // 設定の値の範囲（フロントの設定画面・モックと共有する）
        .constant("DEFAULT_ACCENT_COLOR", settings::DEFAULT_ACCENT_COLOR)
        .constant("MIN_CROSSFADE_SECONDS", settings::MIN_CROSSFADE_SECONDS)
        .constant("MAX_CROSSFADE_SECONDS", settings::MAX_CROSSFADE_SECONDS)
        .constant(
            "DEFAULT_CROSSFADE_SECONDS",
            settings::DEFAULT_CROSSFADE_SECONDS,
        )
        .constant("AAC_BITRATES_KBPS", transcode::AAC_BITRATES_KBPS)
        .constant("TRANSLATABLE_ERRORS", error::translatable_errors())
        .constant(
            "DEFAULT_AAC_BITRATE_KBPS",
            transcode::DEFAULT_AAC_BITRATE_KBPS,
        )
        .constant(
            "MAX_NORMALIZATION_PREAMP_DB",
            settings::MAX_NORMALIZATION_PREAMP_DB,
        )
        .constant("LIBRARY_SCAN_INTERVALS", settings::LIBRARY_SCAN_INTERVALS)
        .constant(
            "DEFAULT_MUSIC_FOLDER_TEMPLATE",
            settings::DEFAULT_MUSIC_FOLDER_TEMPLATE,
        )
        .constant("DEFAULT_DEVICE_TEMPLATE", device::DEFAULT_DEVICE_TEMPLATE)
        // デバイス上の、曲とプレイリストを置くフォルダ（ADR-135）
        .constant("DEVICE_MUSIC_DIR", device_sync::MUSIC_DIR)
        .constant("DEVICE_PLAYLISTS_DIR", device_sync::PLAYLISTS_DIR)
        .constant("AUTO_BACKUP_KEEP", backup::AUTO_BACKUP_KEEP)
        // メニューバーの項目のキー（キーボードショートカットの一覧に使う。ADR-184）
        .constant("MENU_SHORTCUTS", menu::menu_shortcuts())
        // AIシャッフルで避ける曲（キューの今の位置の前後の件数。フロントが渡す）
        .constant("AI_SHUFFLE_EXCLUSION_WINDOW", ai_shuffle::EXCLUSION_WINDOW)
}

/// このクレートのログの対象（target）の先頭（クレートの名前。`Cargo.toml`の`[lib] name`）
const OWN_LOG_TARGET: &str = env!("CARGO_CRATE_NAME");

/// ログファイル1つあたりの上限（超えたら日時付きの名前に変えて新しいファイルに切り替える）
const LOG_MAX_FILE_SIZE: u128 = 5 * 1024 * 1024;
/// 切り替えた古いログファイルを残す数
const LOG_KEEP_ROTATED_FILES: usize = 4;

/// このクレートのログを出すレベル
///
/// デバッグビルドでは`log::debug!`も出す（開発中に、握りつぶした失敗の理由などを追えるようにする）。
/// リリースビルドは、依存クレートと同じ`Info`まで（ADR-167）
const OWN_LOG_LEVEL: log::LevelFilter = if cfg!(debug_assertions) {
    log::LevelFilter::Debug
} else {
    log::LevelFilter::Info
};

/// ログプラグインを構築する
///
/// `log`クレートのロガーとして登録し、アプリ・Tauri・依存クレートのログを標準出力と
/// OS標準のログフォルダ（例: macOSは`~/Library/Logs/<identifier>`）に出力する。
/// プラグインのJS API（`log:default`）はcapabilityに追加せず、WebViewには公開しない（ADR-005）
fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

    tauri_plugin_log::Builder::new()
        // 依存クレートのdebugのログは量が多いため、どのビルドでも出さない
        .level(log::LevelFilter::Info)
        // ログの対象（target）の既定はモジュールのパス（`muspice_lib::…`）。このクレートだけレベルを変える
        .level_for(OWN_LOG_TARGET, OWN_LOG_LEVEL)
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(TargetKind::LogDir { file_name: None }),
        ])
        // 再生エンジンのデコーダー（symphonia）は、曲を開くたびに形式の情報などをinfo・warnで
        // 出すため、エラーだけを残す（再生できない場合の理由は、再生エンジンがログに残す）
        .filter(|metadata| {
            !metadata.target().starts_with("symphonia") || metadata.level() <= log::Level::Error
        })
        .max_file_size(LOG_MAX_FILE_SIZE)
        .rotation_strategy(RotationStrategy::KeepSome(LOG_KEEP_ROTATED_FILES))
        // 既定はUTCのため、ログの時刻とファイル名をローカル時刻にする
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .build()
}

/// ウィンドウの状態（サイズ・位置・最大化・フルスクリーン）を記憶するプラグインを構築する
///
/// 終了時にアプリの設定フォルダの`.window-state.json`へ保存し、次にウィンドウを開く時に復元する
/// （保存した位置のモニターが見つからない場合、位置はOSに任せる）。記憶がない初回は、ウィンドウを
/// 作る時の大きさ（メインウィンドウは`tauri.conf.json`）で開く。対象はメインウィンドウと、曲の情報の
/// 編集画面で、設定ウィンドウは毎回同じ大きさで開く。
/// プラグインのJS API（`window-state:default`）はcapabilityに追加せず、WebViewには公開しない（ADR-005）
fn window_state_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_window_state::StateFlags;

    tauri_plugin_window_state::Builder::new()
        .with_state_flags(
            StateFlags::SIZE
                | StateFlags::POSITION
                | StateFlags::MAXIMIZED
                | StateFlags::FULLSCREEN,
        )
        .with_denylist(&[menu::SETTINGS_WINDOW])
        .build()
}

/// アプリケーションデータディレクトリを用意する（なければ作る）
fn prepare_app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, startup::StartupFailure> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| startup::StartupFailure::DataDir(e.to_string()))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| startup::StartupFailure::DataDir(format!("{}: {}", dir.display(), e)))?;
    Ok(dir)
}

/// TypeScriptエクスポート設定
fn typescript_exporter() -> specta_typescript::Typescript {
    specta_typescript::Typescript::default()
}

/// TypeScriptバインディングの出力先
///
/// 実行時のカレントディレクトリに依存しないよう、コンパイル時に確定する
/// クレートルート（`CARGO_MANIFEST_DIR`）を基点に解決する。
#[cfg(any(debug_assertions, test))]
fn bindings_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/lib/bindings.ts")
}

/// TypeScriptバインディングを書き出す（中身が変わらない時は、ファイルを書き直さない）
///
/// 作ったものの一部を直す（`received_shape_aliases`）ため、いったん別の場所へ書き出してから、
/// 直したものを出力先へ書く（出力先へ直に書くと、開発サーバーが、直す前の中身を読むことがある）。
#[cfg(any(debug_assertions, test))]
fn export_bindings(builder: &tauri_specta::Builder<tauri::Wry>) -> std::io::Result<()> {
    let staging = std::env::temp_dir().join(format!("muspice-bindings-{}.ts", std::process::id()));
    let exported = builder
        .export(typescript_exporter(), &staging)
        .map_err(|e| std::io::Error::other(e.to_string()))
        .and_then(|()| std::fs::read_to_string(&staging));
    // 残っても害はないため、消せなくても続ける
    let _ = std::fs::remove_file(&staging);
    let bindings = received_shape_aliases(&exported?);

    let path = bindings_path();
    if std::fs::read_to_string(&path).ok().as_deref() != Some(bindings.as_str()) {
        std::fs::write(&path, bindings)?;
    }
    Ok(())
}

/// 送る形と受ける形に分かれた型の、元の名前を、受ける形（Rustが書き出す形）にする
///
/// specta（2.0.0-rc.29〜）は、`Option`の項目を持つ型などを、Rustが書き出す形（`Track_Serialize`。
/// すべてのキーがある）と、Rustが読み込む形（`Track_Deserialize`。`Option`の項目は省ける）に分け、
/// 元の名前を、その2つの和（`Track = Track_Serialize | Track_Deserialize`）にする。フロントエンドが
/// 持つ値は、Rustから受け取ったものなので、元の名前は受ける形にする（和のままだと、受け取った値の
/// 項目を読むたびに、省かれた場合を確かめることになる）。コマンドの引数は、作られた時点で
/// `…_Deserialize`の型になっており、受ける形の値をそのまま渡せる（ADR-173）。
#[cfg(any(debug_assertions, test))]
fn received_shape_aliases(bindings: &str) -> String {
    let mut output = String::with_capacity(bindings.len());
    for line in bindings.split_inclusive('\n') {
        let narrowed = line
            .strip_prefix("export type ")
            .and_then(|rest| rest.split_once(" = "))
            .filter(|(name, shapes)| {
                shapes.trim_end() == format!("{name}_Serialize | {name}_Deserialize;")
            })
            .map(|(name, _)| format!("export type {name} = {name}_Serialize;\n"));
        output.push_str(narrowed.as_deref().unwrap_or(line));
    }
    output
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // panicの内容を、ログファイルにも残す（ログのプラグインを登録した後のpanicが対象。ADR-089）
    diagnostics::install_panic_hook();

    // スクリプトの命令を受け取るクラスは、OSが辞書を読む前に登録する（ADR-186）
    #[cfg(target_os = "macos")]
    scripting::register();

    let builder = specta_builder();

    // デバッグビルド時にTypeScriptバインディングを自動生成する
    #[cfg(debug_assertions)]
    export_bindings(&builder).expect("Failed to export TypeScript bindings");

    // WebViewに公開するプラグインはdialogのみ。ファイルアクセスやURL/フォルダを開く処理は
    // Rust側のコマンドで行い、WebViewから任意のパスやURLを扱えないようにする
    // （tauri-plugin-openerはRust側の自由関数のみを使うためプラグイン登録しない）
    tauri::Builder::default()
        // 他のプラグインの初期化中のログも記録できるよう、最初に登録する
        .plugin(log_plugin())
        // メインウィンドウを作る前に登録し、作った時点で前回の大きさ・位置に戻す
        .plugin(window_state_plugin())
        .plugin(tauri_plugin_dialog::init())
        // グローバルホットキーと通知は、Rust側だけで使う（capabilityに追加せず、WebViewには公開しない）
        .plugin(global_shortcuts::plugin())
        .plugin(tauri_plugin_notification::init())
        // アルバムアートは`<img>`から`albumart://`で直接読み込む（IPCでbase64を渡さない）
        .register_asynchronous_uri_scheme_protocol(album_art::SCHEME, |ctx, request, responder| {
            album_art::handle_request(ctx.app_handle().clone(), request, responder);
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            // 型付きイベントを登録する。登録できないのは、イベントの名前の重なりなど、作りの誤りだけ
            // （登録しないまま続けると、最初の送信でパニックするため、起動を止める）
            builder.mount_events(app)?;

            log::info!("Application started");

            // フォルダの監視が、監視できるフォルダの数を上限から決めるため、監視を始める前に引き上げる
            match fd_limit::raise() {
                Ok(Some((from, to))) => {
                    log::info!("Raised the open file limit from {} to {}", from, to)
                }
                Ok(None) => {}
                Err(e) => log::warn!("Failed to raise the open file limit: {}", e),
            }

            // アプリケーションデータディレクトリを用意する（なければ作る）。用意できない・DBを
            // 開けない時は、落とさずに、理由をダイアログで知らせて終了する（ADR-088）
            let app_data_dir = match prepare_app_data_dir(app.handle()) {
                Ok(dir) => dir,
                Err(failure) => {
                    startup::report_failure(app.handle(), &failure, None, Default::default());
                    return Ok(());
                }
            };
            let mut startup_notices = Vec::new();

            // バックアップからの復元を用意してあれば、DBと設定を開く前に置き換える（ADR-073）
            let restored_from_backup = match backup::apply_staged_restore(&app_data_dir) {
                Ok(true) => {
                    log::info!("Restored library data from backup");
                    true
                }
                Ok(false) => false,
                Err(e) => {
                    log::error!("Failed to restore from backup: {}", e);
                    startup_notices.push(startup::StartupNotice::RestoreFailed {
                        detail: e.to_string(),
                    });
                    false
                }
            };

            // データベースを開く。壊れていれば別の名前で残し、空のライブラリで起動して知らせる
            let conn = match startup::open_database(&app_data_dir) {
                Ok(opened) => {
                    if let Some(quarantined) = opened.quarantined {
                        startup_notices.push(startup::StartupNotice::DatabaseQuarantined {
                            quarantined_path: quarantined.to_string_lossy().into_owned(),
                            has_backups: backup::has_backups(&app_data_dir),
                        });
                    }
                    opened.conn
                }
                Err(failure) => {
                    // 設定は、まだ読んでいない（管理状態にない）ため、言語だけファイルから読む
                    let language =
                        settings::load_settings(&app_data_dir.join("settings.json")).language;
                    startup::report_failure(app.handle(), &failure, Some(&app_data_dir), language);
                    return Ok(());
                }
            };
            app.manage(startup::StartupNotices::new(startup_notices));
            // 画面（WebView）で起きたエラーを、ログファイルに残す時の、量の制限
            app.manage(diagnostics::FrontendLogLimiter::default());

            log::info!("Database initialized");

            // アプリケーション状態を作成して管理
            let app_state = AppState::new(conn);
            app.manage(app_state);
            // 音楽フォルダがなければ、既定の音楽フォルダを作って音楽フォルダにする（ライブラリの
            // 未指定を起こさない。ライブラリフォルダの監視を始める前に行う。ADR-139）
            commands::ensure_music_folder(app.handle());

            // 設定を読み込む（ない・壊れている場合は既定値）
            let settings_state = settings::SettingsState::load(app_data_dir.join("settings.json"));
            let initial_settings = settings_state.get().unwrap_or_default();
            let playback_options = playback::PlaybackOptions::from(&initial_settings);
            app.manage(settings_state);

            // メニューバーへの常駐・グローバルホットキー・曲の変更の通知（どれも設定でオンにした時だけ）
            app.manage(tray::TrayState::<tauri::Wry>::default());
            app.manage(global_shortcuts::GlobalShortcutState::default());
            app.manage(track_notification::TrackNotifier::default());
            tray::apply(
                app.handle(),
                initial_settings.stay_in_menu_bar,
                initial_settings.language,
            );
            // Dockのアイコンのメニュー（再生中の曲と再生の操作。常駐の設定によらず出す）
            #[cfg(target_os = "macos")]
            dock_menu::install(app.handle());
            // 処理の途中・保存していない変更がある時に、終了してよいかを確かめる
            #[cfg(target_os = "macos")]
            quit_guard::install(app.handle());
            // 曲のファイルを、ウィンドウの外（Finderなど）へドラッグできるようにする
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window(tray::MAIN_WINDOW) {
                track_drag::install(app.handle(), &window);
            }
            global_shortcuts::apply(
                app.handle(),
                initial_settings.global_shortcuts,
                &initial_settings.global_shortcut_keys,
            );

            // ミニプレーヤー: 前回、小さな表示のまま終了していたら、ウィンドウを元の大きさに戻す
            let mini_player =
                mini_player::MiniPlayerState::new(app_data_dir.join("mini-player.json"));
            if let Some(window) = app.get_webview_window(tray::MAIN_WINDOW) {
                mini_player::recover(&window, &mini_player);
            }
            app.manage(mini_player);

            // 前回の再生状態（音量・再生キューなど）を読み込む（ない・壊れている場合は空）
            let playback_state =
                playback_state::PlaybackStateStore::load(app_data_dir.join("playback-state.json"));
            // バックアップから復元した時は、前のライブラリの曲をキューに残さない（#412）
            if restored_from_backup && let Err(e) = playback_state.clear_queue() {
                log::warn!("Failed to clear the play queue after restoring: {}", e);
            }
            // AppleScriptからの操作（再生中の曲・音量を持っておく。受け付け始めるのは、準備が済んだ後）
            app.manage(scripting::Scripting::new(playback_state.volume()));
            app.manage(playback_state);

            // 長い曲の、続きから再生する位置（ADR-188）
            app.manage(resume_positions::ResumePositionStore::load(
                app_data_dir.join("resume-positions.json"),
            ));

            // タグの書き込みの記録（後から元に戻すため。使う時に読む。ADR-178）
            app.manage(tag_history::TagHistory::new(
                app_data_dir.join("tag-history"),
            ));

            // 再生エンジン（スレッドを始めるだけで、出力は最初に再生するときに開く）
            let playback_events = app.handle().clone();
            app.manage(playback::PlaybackEngine::start(
                playback_options,
                move |event| {
                    if let Err(e) = event.emit(&playback_events) {
                        log::warn!("Cannot emit playback engine event: {}", e);
                    }
                },
            ));

            // OSのメディアキー・Now Playing（OSからの操作を受け取り始める。対応していないOSでは
            // 何もしない）
            app.manage(media_controls::MediaControls::start(app.handle()));

            // ライブラリフォルダの変更の自動反映（設定に応じて、起動時の再スキャン・定期的な
            // 再スキャン・フォルダの監視を別スレッドで始める）
            app.manage(library_sync::LibrarySync::default());
            library_sync::start(app.handle());

            // デバイスへの同期の実行状態（同時に実行する同期は1つだけ）
            app.manage(device::DeviceSyncState::default());
            app.manage(loudness_scan::LoudnessScanState::default());
            // 曲の解析（テンポ・キー）の実行状態。前回の起動で途中だったら、続きから再開する
            app.manage(music_analysis::MusicAnalysisState::default());
            music_analysis::resume(app.handle());
            app.manage(commands::ConvertState::default());
            app.manage(commands::OrganizeState::default());
            // ライブラリフォルダの付け替え先（選んでから、付け替えるかを決めるまで預かる）
            app.manage(commands::PendingRelocation::default());
            // 曲の情報の編集画面（別のウィンドウ）で扱う曲と、選んだまだ書き込んでいない画像
            app.manage(commands::TrackEditorState::default());
            app.manage(commands::PendingAlbumArt::default());
            // 音楽フォルダの変更先（選んでから、ライブラリを置き換えるかを決めるまで預かる）
            app.manage(commands::PendingMusicFolder::default());
            // 設定ウィンドウで選んで、「適用」を待っている音楽フォルダ
            app.manage(commands::PickedMusicFolder::default());
            // 復元するバックアップ（選んでから、復元するかを決めるまで預かる）と、自動のバックアップ
            app.manage(commands::PendingRestore::default());
            app.manage(backup_folder::BackupFolderState::load(
                app_data_dir.join(backup_folder::RECORD_FILE_NAME),
            ));
            backup::start(app.handle());

            // ウィンドウへのドロップ・「このアプリで開く」で渡されたファイルの受け取り。
            // 起動と一緒に開かれたファイル（ここまでの間に届いた分・起動時の引数）は、ここで開く
            app.manage(dropped_files::DroppedFiles::default());
            app.manage(commands::PendingImport::default());
            app.manage(commands::ImportCancel::default());
            app.manage(commands::RescanCancel::default());
            app.manage(opened_files::OpenedFilesState::default());
            opened_files::open_startup_paths(app.handle());

            // メニューバーを構築（設定の言語に合わせる。言語を変えると`save_settings`が作り直す）
            let menu = menu::build_menu(app.handle(), menu::current_language(app.handle()))?;
            app.set_menu(menu)?;

            log::info!("Menu bar initialized");

            // 必要な状態がそろってから、スクリプトの命令を受け付け始める
            #[cfg(target_os = "macos")]
            scripting::install(app.handle());

            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                "settings" => {
                    // 設定ウィンドウを開く（既存なら前面に）
                    if let Some(window) = app.get_webview_window(menu::SETTINGS_WINDOW) {
                        let _ = window.set_focus();
                    } else {
                        let _ = WebviewWindowBuilder::new(
                            app,
                            menu::SETTINGS_WINDOW,
                            tauri::WebviewUrl::App("/settings".into()),
                        )
                        .title(menu::settings_window_title(menu::current_language(app)))
                        .inner_size(menu::SETTINGS_WINDOW_SIZE.0, menu::SETTINGS_WINDOW_SIZE.1)
                        .resizable(true)
                        .build();
                    }
                }
                // メインウィンドウでダイアログを開く項目は、メインウィンドウを前面に出してから送る
                // （編集画面を開いている間は送らない。`menu::send_to_main_window`）
                "about" => {
                    // Aboutダイアログを表示するイベントをフロントエンドに送信
                    menu::send_to_main_window(app, events::ShowAboutDialog);
                }
                "import_folder" => {
                    // インポートダイアログを開くイベントをフロントエンドに送信
                    menu::send_to_main_window(app, events::OpenImportDialog);
                }
                "import_files" => {
                    // ファイルを選ぶダイアログは、フロントエンドがコマンドで開く（進み具合を表示するため）
                    menu::send_to_main_window(app, events::ImportFilesRequested);
                }
                "toggle_sidebar" => {
                    // サイドバー切替イベントをフロントエンドに送信
                    let _ = events::ToggleSidebar.emit(app);
                }
                "toggle_mini_player" => {
                    // ミニプレーヤーの切り替えは、フロントエンドが行う（画面も切り替えるため）
                    menu::send_to_main_window(app, events::ToggleMiniPlayer);
                }
                "toggle_fullscreen" => {
                    // フルスクリーン切替
                    if let Some(window) = app.get_webview_window("main")
                        && let Ok(is_fullscreen) = window.is_fullscreen()
                    {
                        let _ = window.set_fullscreen(!is_fullscreen);
                    }
                }
                "open_github" => {
                    // GitHubを開く
                    let _ = tauri_plugin_opener::open_url(commands::PROJECT_URL, None::<&str>);
                }
                "open_log_folder" => {
                    // ログのフォルダを開く（不具合の報告に、ログを添えられるようにする）
                    if let Err(e) = commands::open_log_folder(app) {
                        log::warn!("Cannot open the log folder: {}", e);
                    }
                }
                _ => {
                    // メニューバーのアイコンのメニュー
                    if tray::handle_menu_event(app, id) {
                        return;
                    }
                    // 「再生」メニュー: 再生の操作をフロントエンドに送信
                    if let Some(control) = menu::playback_control(id) {
                        let _ = control.emit(app);
                    }
                    // メインウィンドウで行う操作（新規プレイリスト・検索・「曲」メニューなど）
                    if let Some(command) = menu::menu_command(id) {
                        menu::send_menu_command(app, command);
                    }
                }
            }
        })
        // 起動の途中で失敗した時も、ウィンドウを閉じる処理が使うため、`setup`より前に置く
        .manage(quit_guard::QuitGuard::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                quit_guard::forget_window(window.app_handle(), window.label());
                // 曲の情報の編集画面を閉じたら、メインウィンドウを操作できるように戻す
                if window.label() == commands::TRACK_EDITOR_WINDOW {
                    commands::on_track_editor_closed(window.app_handle());
                }
            }
            // 編集画面を開いている間に、メインウィンドウを押した・アプリを前面に出した時は、
            // 編集画面へ戻す（編集画面を閉じるまで、メインウィンドウを操作させない）
            if let tauri::WindowEvent::Focused(true) = event
                && window.label() == tray::MAIN_WINDOW
            {
                commands::focus_track_editor(window.app_handle());
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if window.label() != tray::MAIN_WINDOW {
                    // 編集画面・設定は、保存していない変更があれば、画面が確かめてから閉じる
                    if quit_guard::blocks_window_close(app, window.label()) {
                        api.prevent_close();
                    }
                } else if tray::stays_in_menu_bar(app) {
                    // メニューバーに常駐している間は、メインウィンドウを閉じても終了せず、隠すだけにする
                    // （再生を続ける。アイコンのメニューから、もう一度表示できる）
                    api.prevent_close();
                    let _ = window.hide();
                } else if quit_guard::needs_confirmation(app) {
                    // 閉じるとアプリが終わるため、終了と同じく確かめる
                    api.prevent_close();
                    quit_guard::quit(app);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Failed to build the Tauri application")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            match event {
                // Dockのアイコンを押した時に、隠してあるメインウィンドウを表示する
                tauri::RunEvent::Reopen {
                    has_visible_windows: false,
                    ..
                } => tray::show_main_window(app),
                // Finderの「このアプリで開く」・Dockのアイコンへのドロップで、ファイルが開かれた
                tauri::RunEvent::Opened { urls } => {
                    let paths = urls
                        .iter()
                        .filter_map(|url| url.to_file_path().ok())
                        .collect();
                    opened_files::open_paths(app, paths);
                }
                _ => {}
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}

#[cfg(test)]
mod tests {
    /// TypeScriptバインディングを生成する（`cargo test`でも再生成可能にする）
    ///
    /// エクスポートが壊れた場合（Type未実装の型の混入等）はこのテストが失敗する。
    #[test]
    fn export_typescript_bindings() {
        super::export_bindings(&super::specta_builder())
            .expect("Failed to export TypeScript bindings");
    }

    #[test]
    fn test_received_shape_aliases_narrow_only_the_split_types() {
        let bindings = "export type Track = Track_Serialize | Track_Deserialize;\n\
            export type Track_Serialize = {\n\tid: string,\n};\n\
            export type Either = A_Serialize | B_Deserialize;\n\
            export type Theme = \"dark\" | \"light\";\n\
            export type Last = Last_Serialize | Last_Deserialize;";

        assert_eq!(
            super::received_shape_aliases(bindings),
            "export type Track = Track_Serialize;\n\
            export type Track_Serialize = {\n\tid: string,\n};\n\
            export type Either = A_Serialize | B_Deserialize;\n\
            export type Theme = \"dark\" | \"light\";\n\
            export type Last = Last_Serialize;\n"
        );
    }

    /// ログのレベルを変える対象が、このクレートのログの対象（モジュールのパスの先頭）と同じ
    ///
    /// 食い違うと、デバッグビルドでも`log::debug!`が出ない。
    #[test]
    fn own_log_target_is_this_crate() {
        let crate_name = module_path!().split("::").next();

        assert_eq!(crate_name, Some(super::OWN_LOG_TARGET));
    }
}
