//! テストの共通の部品（ADR-165）
//!
//! テストは、曲のデータ・一時フォルダ・確認用のファイルの場所を、ここから作る。`Track`の全項目を
//! テストごとに書かない（項目を足した時に直すのは、ここだけになる）。テストが確かめる値だけを、
//! 構造体の更新の書き方で渡す:
//!
//! ```ignore
//! let track = Track {
//!     title: Some("曲".to_string()),
//!     ..test_support::track("t1", "/music/t1.mp3")
//! };
//! ```

use crate::models::Track;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// テスト用の一時フォルダ（破棄すると削除する）
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("failed to create a temporary folder");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// テスト用の曲を作る
///
/// 既定は、タグのない曲（タイトル・アーティスト・アルバムなどは値なし、サイズは1、形式は`mp3`、
/// 評価・再生回数は0、追加日時と更新日時は2026-01-01）。ファイル名は、`file_path`の最後の部分。
pub fn track(id: impl Into<String>, file_path: impl AsRef<Path>) -> Track {
    let file_path = file_path.as_ref();
    Track {
        id: id.into(),
        file_path: file_path
            .to_str()
            .expect("the test path is valid UTF-8")
            .to_string(),
        file_name: file_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_string(),
        title: None,
        artist: None,
        album: None,
        album_artist: None,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        duration: None,
        file_size: 1,
        format: "mp3".to_string(),
        bitrate: None,
        sample_rate: None,
        is_favorite: false,
        rating: 0,
        play_count: 0,
        skip_count: 0,
        last_played_at: None,
        created_at: DEFAULT_TIMESTAMP.to_string(),
        updated_at: DEFAULT_TIMESTAMP.to_string(),
        replay_gain: Default::default(),
        sort_tags: Default::default(),
        is_missing: false,
        compilation: false,
        details: Default::default(),
        embedded: Default::default(),
        cue: None,
    }
}

/// 曲をDBに登録する（アプリが曲を登録する時と同じ関数を通す）
///
/// テストで`INSERT INTO tracks`を直に書かない（列を足した時に、テストのSQLを直さずに済む）。
/// 再生回数・お気に入り・見つからない印など、登録の関数が書かない列を変えるテストは、登録した後に
/// `UPDATE`する。
pub fn insert_track(conn: &Connection, track: &Track) {
    crate::repository::insert_track(conn, track, None).expect("failed to insert a test track");
}

/// ロックを持ったままパニックしたスレッドを作り、ロックを壊す（壊れたロックを回復するテストに使う）
pub fn poison<T: Send>(mutex: &Mutex<T>) {
    let result = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let _guard = mutex.lock().expect("the lock is not poisoned yet");
                panic!("panic while holding the lock");
            })
            .join()
    });
    assert!(result.is_err());
    assert!(mutex.is_poisoned());
}

/// `track`の、追加日時と更新日時
pub const DEFAULT_TIMESTAMP: &str = "2026-01-01T00:00:00Z";

/// 再生の確認用のファイルを置いたフォルダ（`tests/fixtures/playback/`）
pub fn playback_fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/playback")
}

/// 再生の確認用のファイル（`tests/fixtures/playback/`の中）の場所
pub fn playback_fixture(name: &str) -> PathBuf {
    playback_fixtures_dir().join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_track_derives_the_file_name_from_the_path() {
        let plain = track("t1", "/music/Artist/01 Song.flac");
        assert_eq!(plain.id, "t1");
        assert_eq!(plain.file_path, "/music/Artist/01 Song.flac");
        assert_eq!(plain.file_name, "01 Song.flac");
        assert_eq!(plain.format, "mp3");
        assert_eq!(plain.created_at, DEFAULT_TIMESTAMP);

        // CUEシートの曲の、仮想のパス
        assert_eq!(track("c", "/Music/Album.cue#01").file_name, "Album.cue#01");
        // `Path`・`String`も渡せる
        let owned = track(format!("t{}", 2), Path::new("/music/a.mp3"));
        assert_eq!(
            (owned.id.as_str(), owned.file_name.as_str()),
            ("t2", "a.mp3")
        );
    }

    #[test]
    fn test_insert_track_stores_the_track() {
        let conn = crate::db::open_in_memory();
        let track = Track {
            title: Some("曲".to_string()),
            ..track("t1", "/music/t1.mp3")
        };
        insert_track(&conn, &track);

        let stored = crate::repository::find_track_by_id(&conn, "t1").unwrap();
        assert_eq!(stored.title.as_deref(), Some("曲"));
        assert_eq!(stored.file_name, "t1.mp3");
    }

    #[test]
    fn test_temp_dir_is_removed_on_drop() {
        let dir = TempDir::new();
        let path = dir.path().to_path_buf();
        assert!(path.is_dir());
        drop(dir);
        assert!(!path.exists());
    }
}
