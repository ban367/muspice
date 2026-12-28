//! 長い曲の、続きから再生する位置の保存（ADR-188）
//!
//! 曲ごとの再生位置を、アプリデータ配下の`resume-positions.json`に保存する。どの曲の位置を覚えるか・
//! いつ保存するか・いつ消すかは、再生キューを持つフロントエンドが決める（`resumePositions.ts`）。
//!
//! 覚えるのは長い曲だけのため、数は少ない。最近保存したものから`MAX_POSITIONS`件だけを残す。
//! ライブラリから外した曲の分は、古いものから消えていくため、ここでは消さない。

use crate::error::{AppError, AppResult};
use crate::validation::validate_track_id;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 残しておく曲の数の上限（超えたら、保存した日時の古いものから消す）
const MAX_POSITIONS: usize = 1_000;

/// 1曲の、続きから再生する位置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResumePosition {
    pub track_id: String,
    /// 続きから再生する位置（秒）
    pub position: f64,
    /// この位置までに聴いた時間の合計（秒。再生回数に数えるかを、続きから数える）
    pub listened: f64,
}

/// 覚えている位置と保存先（Tauriの管理状態）
pub struct ResumePositionStore {
    path: PathBuf,
    /// 保存した順（後ろほど新しい）
    current: Mutex<Vec<ResumePosition>>,
}

impl ResumePositionStore {
    /// 保存先から読み込んで作成する（ない・読めない・壊れている場合は、何も覚えていない状態）
    pub fn load(path: PathBuf) -> Self {
        let current = Mutex::new(load_positions(&path));
        Self { path, current }
    }

    /// 覚えている位置をすべて返す
    pub fn all(&self) -> Vec<ResumePosition> {
        self.lock().clone()
    }

    /// 曲の位置を保存する（前に保存した位置は置き換える）
    pub fn save(&self, position: ResumePosition) -> AppResult<()> {
        validate(&position)?;
        self.update(|positions| {
            positions.retain(|saved| saved.track_id != position.track_id);
            positions.push(position);
            let excess = positions.len().saturating_sub(MAX_POSITIONS);
            positions.drain(..excess);
        })
    }

    /// 曲の位置を消す（次は頭から再生する）
    pub fn clear(&self, track_id: &str) -> AppResult<()> {
        validate_track_id(track_id)?;
        self.update(|positions| positions.retain(|saved| saved.track_id != track_id))
    }

    /// 書き換えた内容をファイルへ保存する（変わらなければ、書かない）
    fn update(&self, change: impl FnOnce(&mut Vec<ResumePosition>)) -> AppResult<()> {
        let mut current = self.lock();
        let mut next = current.clone();
        change(&mut next);
        if *current == next {
            return Ok(());
        }
        write_positions(&self.path, &next)?;
        *current = next;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<ResumePosition>> {
        self.current
            .lock()
            // ロックを持ったままパニックしたスレッドがあっても、続ける（`SettingsState::get`と同じ）
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 値を検証する（トラックIDの形式と、0以上の秒数）
fn validate(position: &ResumePosition) -> AppResult<()> {
    validate_track_id(&position.track_id)?;
    let is_seconds = |value: f64| value.is_finite() && value >= 0.0;
    if !is_seconds(position.position) || !is_seconds(position.listened) {
        return Err(AppError::Validation(
            "再生位置が正しくありません".to_string(),
        ));
    }
    Ok(())
}

/// ファイルから読み込む（正しくない値の曲は、その曲だけを除く）
fn load_positions(path: &Path) -> Vec<ResumePosition> {
    let json = match fs::read_to_string(path) {
        Ok(json) => json,
        Err(e) if e.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            log::warn!("Failed to read the resume positions file: {}", e);
            return Vec::new();
        }
    };
    match serde_json::from_str::<Vec<ResumePosition>>(&json) {
        Ok(positions) => positions
            .into_iter()
            .filter(|position| validate(position).is_ok())
            .collect(),
        Err(e) => {
            log::warn!(
                "Ignoring the saved resume positions because the file cannot be parsed: {}",
                e
            );
            Vec::new()
        }
    }
}

/// ファイルに保存する（書きかけのファイルを残さない。`atomic_file::replace_file`）
fn write_positions(path: &Path, positions: &[ResumePosition]) -> AppResult<()> {
    let json = serde_json::to_string(positions)
        .map_err(|e| AppError::Io(format!("再生位置の変換に失敗しました: {}", e)))?;
    crate::atomic_file::replace_file(path, &path.with_extension("json.tmp"), json.as_bytes())
        .map_err(|e| AppError::Io(format!("再生位置の保存に失敗しました: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用のトラックID（UUIDの形式）
    fn id(n: usize) -> String {
        format!("00000000-0000-4000-8000-{:012}", n)
    }

    fn at(n: usize, position: f64) -> ResumePosition {
        ResumePosition {
            track_id: id(n),
            position,
            listened: position / 2.0,
        }
    }

    fn temp_store() -> (crate::test_support::TempDir, PathBuf) {
        let dir = crate::test_support::TempDir::new();
        let path = dir.path().join("resume-positions.json");
        (dir, path)
    }

    #[test]
    fn test_positions_survive_a_restart() {
        let (_dir, path) = temp_store();
        let store = ResumePositionStore::load(path.clone());
        assert!(store.all().is_empty());

        store.save(at(1, 100.5)).unwrap();
        store.save(at(2, 200.0)).unwrap();
        // 同じ曲は置き換え、新しいものとして後ろへ移す
        store.save(at(1, 300.0)).unwrap();

        let store = ResumePositionStore::load(path);
        assert_eq!(store.all(), [at(2, 200.0), at(1, 300.0)]);
    }

    #[test]
    fn test_clear_forgets_only_the_given_track() {
        let (_dir, path) = temp_store();
        let store = ResumePositionStore::load(path.clone());
        store.save(at(1, 100.0)).unwrap();
        store.save(at(2, 200.0)).unwrap();

        store.clear(&id(1)).unwrap();
        // 覚えていない曲を消しても、エラーにしない
        store.clear(&id(3)).unwrap();

        assert_eq!(ResumePositionStore::load(path).all(), [at(2, 200.0)]);
    }

    #[test]
    fn test_only_the_newest_positions_are_kept() {
        let (_dir, path) = temp_store();
        let positions: Vec<_> = (0..MAX_POSITIONS).map(|n| at(n, 60.0)).collect();
        write_positions(&path, &positions).unwrap();

        let store = ResumePositionStore::load(path);
        store.save(at(MAX_POSITIONS, 60.0)).unwrap();

        let saved = store.all();
        assert_eq!(saved.len(), MAX_POSITIONS);
        assert_eq!(saved.first(), Some(&at(1, 60.0)));
        assert_eq!(saved.last(), Some(&at(MAX_POSITIONS, 60.0)));
    }

    #[test]
    fn test_invalid_values_are_rejected() {
        let (_dir, path) = temp_store();
        let store = ResumePositionStore::load(path.clone());
        for position in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                store.save(at(1, position)),
                Err(AppError::Validation(_))
            ));
        }
        assert!(
            store
                .save(ResumePosition {
                    track_id: "../x".to_string(),
                    ..at(1, 1.0)
                })
                .is_err()
        );
        assert!(store.clear("../x").is_err());
        assert!(!path.exists());
    }

    #[test]
    fn test_broken_files_and_entries_are_ignored() {
        let (_dir, path) = temp_store();
        fs::write(&path, "{ broken").unwrap();
        assert!(ResumePositionStore::load(path.clone()).all().is_empty());

        // 正しくない値の曲だけを除く
        let json = serde_json::to_string(&[at(1, 100.0), at(2, -5.0)]).unwrap();
        fs::write(&path, json).unwrap();
        assert_eq!(ResumePositionStore::load(path).all(), [at(1, 100.0)]);
    }
}
