//! ライブラリから削除した曲の一覧と、ライブラリへ戻す操作のコマンド（ADR-141）

use super::import::import_audio_files;
use super::library_folders::notify_library_changed;
use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::library::{DuplicateAction, to_count};
use crate::removed_tracks::RemovedTrack;
use crate::state::AppState;
use crate::validation::validate_removed_track_id;
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

/// 削除した曲を、ライブラリへ戻した結果
#[derive(Debug, Default, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRemovedResult {
    /// ライブラリへ戻した曲の数（戻す前に、ほかの操作で登録されていた曲を含む）
    pub restored_count: u32,
    /// ファイルが見つからなかった曲の数（記録は外す。ファイルが戻れば、再スキャンで読み込む）
    pub missing_count: u32,
    /// ファイルを読めなかった曲の数と、その内容
    pub error_count: u32,
    pub errors: Vec<String>,
}

/// ライブラリから削除した曲の一覧（新しく削除した順）
#[tauri::command]
#[specta::specta]
pub async fn get_removed_tracks(state: State<'_, AppState>) -> AppResult<Vec<RemovedTrack>> {
    state.with_db(|db| crate::removed_tracks::find_all(db))
}

/// ライブラリから削除した曲を、ライブラリへ戻す
///
/// 記録を外し、ファイルを読んで登録する（新しい曲として登録する。再生回数・お気に入り・プレイリストへの
/// 登録は、削除した時に失われている）。ファイルが見つからない曲は、記録だけを外す。戻した曲があれば
/// `LibraryChanged`を送る。
#[tauri::command]
#[specta::specta]
pub async fn restore_removed_tracks(
    ids: Vec<String>,
    app: AppHandle,
) -> AppResult<RestoreRemovedResult> {
    if ids.is_empty() {
        return Err(AppError::Validation(
            "戻す曲が指定されていません".to_string(),
        ));
    }
    for id in &ids {
        validate_removed_track_id(id)?;
    }
    run_blocking(move || {
        let state = app.state::<AppState>();
        let result = restore(state.inner(), &ids)?;
        log::info!(
            "Restored removed tracks: restored={}, missing={}, errors={}",
            result.restored_count,
            result.missing_count,
            result.error_count
        );
        if result.restored_count > 0 {
            notify_library_changed(&app);
        }
        Ok(result)
    })
    .await
}

/// 曲のファイルがあるか（CUEシートの曲は、CUEシートと音声ファイル）
fn file_exists(path: &str) -> bool {
    if crate::cue::is_virtual(path) {
        crate::cue::file_state(path).is_some()
    } else {
        Path::new(path).is_file()
    }
}

/// `restore_removed_tracks`の本体（同期処理）
fn restore(state: &AppState, ids: &[String]) -> AppResult<RestoreRemovedResult> {
    // 再スキャン・取り込みと同じファイルを同時に登録しないよう、終わるまで待ってから始める
    let _scan = state.lock_library_scan();
    let paths = state.with_transaction(|tx| crate::removed_tracks::take(tx, ids))?;
    // ファイルの確認は、DBのロックの外で行う
    let (found, missing): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|path| file_exists(path));
    let files: Vec<PathBuf> = found.iter().map(PathBuf::from).collect();

    let imported = import_audio_files(&files, DuplicateAction::Skip, state, &|_| {})?;
    Ok(RestoreRemovedResult {
        restored_count: imported.imported_count + imported.relinked_count + imported.skipped_count,
        missing_count: to_count(missing.len())?,
        error_count: imported.error_count,
        errors: imported.errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_manifest::test_support::TempDir;
    use crate::library::remove_tracks;
    use std::fs;

    /// テスト用の音楽ファイル（タグのない無音のWAV）を作る
    fn write_wav(path: &Path) {
        let data_len: u32 = 1600;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&16000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
        fs::write(path, bytes).unwrap();
    }

    fn track_paths(state: &AppState) -> Vec<String> {
        let mut paths: Vec<String> = state
            .with_db(|db| crate::repository::find_all_tracks(db))
            .unwrap()
            .into_iter()
            .map(|track| track.file_path)
            .collect();
        paths.sort();
        paths
    }

    /// 曲を取り込んで、ライブラリから削除する（削除した曲として記録する）。記録を返す
    fn import_and_remove(state: &AppState, files: &[PathBuf]) -> Vec<RemovedTrack> {
        import_audio_files(files, DuplicateAction::Skip, state, &|_| {}).unwrap();
        let ids: Vec<String> = state
            .with_db(|db| crate::repository::find_all_tracks(db))
            .unwrap()
            .into_iter()
            .map(|track| track.id)
            .collect();
        state
            .with_db(|db| remove_tracks(db, &ids, &|_| true))
            .unwrap();
        assert!(track_paths(state).is_empty());
        state
            .with_db(|db| crate::removed_tracks::find_all(db))
            .unwrap()
    }

    /// 戻した曲は、ライブラリに登録して記録を外す。ファイルがなくなった曲は、記録だけを外す
    #[test]
    fn test_restore_registers_the_tracks_and_drops_the_records() {
        let dir = TempDir::new();
        let (a, b) = (dir.path().join("a.wav"), dir.path().join("b.wav"));
        write_wav(&a);
        write_wav(&b);
        let state = AppState::new(crate::db::open_in_memory());
        let removed = import_and_remove(&state, &[a.clone(), b.clone()]);
        assert_eq!(removed.len(), 2);
        fs::remove_file(&b).unwrap();

        let ids: Vec<String> = removed.into_iter().map(|track| track.id).collect();
        let result = restore(&state, &ids).unwrap();

        assert_eq!(
            result,
            RestoreRemovedResult {
                restored_count: 1,
                missing_count: 1,
                ..RestoreRemovedResult::default()
            }
        );
        assert_eq!(track_paths(&state), [a.to_str().unwrap()]);
        assert_eq!(
            state
                .with_db(|db| crate::removed_tracks::count(db))
                .unwrap(),
            0
        );
        // 記録のないIDは、何もしない
        assert_eq!(
            restore(&state, &ids).unwrap(),
            RestoreRemovedResult::default()
        );
    }

    /// ファイルを選んで取り込んだ曲（利用者が選んだもの）は、削除した曲でも取り込み、記録を外す
    #[test]
    fn test_importing_a_removed_file_explicitly_forgets_the_record() {
        let dir = TempDir::new();
        let a = dir.path().join("a.wav");
        write_wav(&a);
        let state = AppState::new(crate::db::open_in_memory());
        import_and_remove(&state, std::slice::from_ref(&a));

        let result = import_audio_files(
            std::slice::from_ref(&a),
            DuplicateAction::Skip,
            &state,
            &|_| {},
        )
        .unwrap();

        assert_eq!(result.imported_count, 1);
        assert_eq!(
            state
                .with_db(|db| crate::removed_tracks::count(db))
                .unwrap(),
            0
        );
    }
}
