//! 再生状態の保存・復元
//!
//! 再生そのものは、再生エンジンのコマンド（`playback.rs`）で行う。

use super::run_blocking;
use crate::error::AppResult;
use crate::playback_state::{
    PlaybackCursor, PlaybackQueue, PlaybackStateStore, RestoredPlaybackState,
};
use crate::resume_positions::{ResumePosition, ResumePositionStore};
use crate::state::AppState;
use tauri::{AppHandle, Manager};

/// 再生状態（音量・シャッフル・リピート・再生キュー・再生していた曲）を保存する
///
/// `queue`は、キューが変わった時だけ渡す（nullなら、保存してあるキューから変えない）。
/// 再生位置は含めない（長い曲の位置は`save_resume_position`）。
#[tauri::command]
pub async fn save_playback_state(
    cursor: PlaybackCursor,
    queue: Option<PlaybackQueue>,
    app: AppHandle,
) -> AppResult<()> {
    // キューが数万曲の場合は、検証とファイルへの書き込みに時間がかかる
    run_blocking(move || app.state::<PlaybackStateStore>().save(cursor, queue)).await
}

/// 保存してある再生状態を取得する（起動時の復元用）
///
/// ライブラリからなくなった曲・ファイルが見つからない曲は、キューから除いて返す。
#[tauri::command]
pub async fn get_playback_state(app: AppHandle) -> AppResult<RestoredPlaybackState> {
    run_blocking(move || {
        let store = app.state::<PlaybackStateStore>();
        app.state::<AppState>().with_db(|db| store.restore(db))
    })
    .await
}

/// 続きから再生する位置を、覚えている曲すべてについて取得する（起動時に1回。ADR-188）
#[tauri::command]
pub async fn get_resume_positions(app: AppHandle) -> AppResult<Vec<ResumePosition>> {
    Ok(app.state::<ResumePositionStore>().all())
}

/// 曲を次に再生する時に、続きから始める位置を保存する
///
/// どの曲の位置を覚えるか・いつ保存するかは、フロントエンドが決める（`resumePositions.ts`）。
#[tauri::command]
pub async fn save_resume_position(position: ResumePosition, app: AppHandle) -> AppResult<()> {
    run_blocking(move || app.state::<ResumePositionStore>().save(position)).await
}

/// 続きから再生する位置を消す（次は頭から再生する。最後まで聴いた曲・頭へ戻した曲）
#[tauri::command]
pub async fn clear_resume_position(track_id: String, app: AppHandle) -> AppResult<()> {
    run_blocking(move || app.state::<ResumePositionStore>().clear(&track_id)).await
}
