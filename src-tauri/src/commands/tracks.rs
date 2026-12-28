//! トラック取得・検索・フィルタリング・一覧（アルバム・アーティスト・ジャンル）コマンド

use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::library::{DeleteResult, delete_tracks_with_files, discard_track_file, remove_tracks};
use crate::models::{AlbumGroup, AlbumSummary, ArtistSummary, TagValueSummary, Track};
use crate::state::AppState;
use crate::validation::validate_track_id;
use tauri::{AppHandle, Manager, State};

/// すべてのトラックを取得
#[tauri::command]
pub async fn get_all_tracks(state: State<'_, AppState>) -> AppResult<Vec<Track>> {
    state.with_db(|db| crate::repository::find_all_tracks(db))
}

/// トラックを検索（部分一致。大文字と小文字・全角と半角・ひらがなとカタカナを同じとみなす）
///
/// 検索語の記号（`'`・`"`・`%`など）は取り除かず、文字として探す（`Don't`のような曲名も探せる）。
/// 値はプレースホルダーで渡すため、SQLとして解釈されることはない（`repository::search_tracks_by_query`）。
#[tauri::command]
pub async fn search_tracks(query: String, state: State<'_, AppState>) -> AppResult<Vec<Track>> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }

    state.with_db(|db| crate::repository::search_tracks_by_query(db, &query))
}

/// ユニークなアーティスト一覧を取得
#[tauri::command]
pub async fn get_unique_artists(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.with_db(|db| crate::repository::find_unique_artists(db))
}

/// ユニークなアルバム一覧を取得
#[tauri::command]
pub async fn get_unique_albums(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.with_db(|db| crate::repository::find_unique_albums(db))
}

/// ユニークなジャンル一覧を取得
#[tauri::command]
pub async fn get_unique_genres(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.with_db(|db| crate::repository::find_unique_genres(db))
}

/// アルバムの一覧を取得（曲は含めない）
#[tauri::command]
pub async fn get_albums(state: State<'_, AppState>) -> AppResult<Vec<AlbumSummary>> {
    state.with_db(|db| crate::repository::find_album_summaries(db))
}

/// アルバムの曲を取得
///
/// `artist`は、アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）。
#[tauri::command]
pub async fn get_album_tracks(
    album: String,
    artist: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<Vec<Track>> {
    state.with_db(|db| crate::repository::find_album_tracks(db, &album, artist.as_deref()))
}

/// アーティストの一覧を取得（アルバムと曲は含めない）
#[tauri::command]
pub async fn get_artists(state: State<'_, AppState>) -> AppResult<Vec<ArtistSummary>> {
    state.with_db(|db| crate::repository::find_artist_summaries(db))
}

/// アーティストのアルバムと曲を取得
#[tauri::command]
pub async fn get_artist_albums(
    artist: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<AlbumGroup>> {
    state.with_db(|db| crate::repository::find_artist_albums(db, &artist))
}

/// アルバムアーティストのアルバムと曲を取得（アルバムの画面のリスト表示）
///
/// `artist`は、アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）。
#[tauri::command]
pub async fn get_album_artist_albums(
    artist: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<Vec<AlbumGroup>> {
    state.with_db(|db| crate::repository::find_album_artist_albums(db, artist.as_deref()))
}

/// ジャンルの一覧を取得（曲は含めない）
#[tauri::command]
pub async fn get_genres(state: State<'_, AppState>) -> AppResult<Vec<TagValueSummary>> {
    state.with_db(|db| crate::repository::find_genre_summaries(db))
}

/// ジャンルの曲を取得
#[tauri::command]
pub async fn get_genre_tracks(genre: String, state: State<'_, AppState>) -> AppResult<Vec<Track>> {
    state.with_db(|db| crate::repository::find_genre_tracks(db, &genre))
}

/// 作曲者の一覧を取得（曲は含めない）
#[tauri::command]
pub async fn get_composers(state: State<'_, AppState>) -> AppResult<Vec<TagValueSummary>> {
    state.with_db(|db| crate::repository::find_composer_summaries(db))
}

/// 作曲者の曲を取得
#[tauri::command]
pub async fn get_composer_tracks(
    composer: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<Track>> {
    state.with_db(|db| crate::repository::find_composer_tracks(db, &composer))
}

/// トラックをライブラリから削除（データベースのみ）
///
/// ファイルは削除せず、データベースからのみ削除する。削除した曲の場所は記録し、再スキャン・フォルダの
/// 取り込みで読み込み直さない（`get_removed_tracks`の一覧から、`restore_removed_tracks`で戻せる。ADR-141）。
#[tauri::command]
pub async fn delete_tracks_command(
    track_ids: Vec<String>,
    state: State<'_, AppState>,
) -> AppResult<u32> {
    if track_ids.is_empty() {
        return Err(AppError::Validation(
            "削除するトラックが指定されていません".to_string(),
        ));
    }

    // 各トラックIDをバリデーション
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    state.with_db(|db| remove_tracks(db, &track_ids, &|_| true))
}

/// 曲と一緒に削除するファイルを、ゴミ箱へ移すか（macOSだけ。ほかのOSでは完全に削除する）
///
/// 画面は、削除の確認の文言を合わせる。
#[tauri::command]
pub async fn can_move_to_trash() -> AppResult<bool> {
    Ok(crate::trash::is_available())
}

/// トラックをライブラリとファイルシステムから削除
///
/// ファイルは、macOSではゴミ箱へ移し、ほかのOSでは完全に削除する（`can_move_to_trash`）。
#[tauri::command]
pub async fn delete_tracks_with_files_command(
    track_ids: Vec<String>,
    app: AppHandle,
) -> AppResult<DeleteResult> {
    if track_ids.is_empty() {
        return Err(AppError::Validation(
            "削除するトラックが指定されていません".to_string(),
        ));
    }

    // 各トラックIDをバリデーション
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    // ファイル削除を伴うため、ブロッキング処理用スレッドで実行する
    run_blocking(move || {
        delete_tracks_with_files(
            app.state::<AppState>().inner(),
            &track_ids,
            &discard_track_file,
        )
    })
    .await
}
