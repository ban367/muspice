//! ライブラリから削除した曲の記録（ADR-141）
//!
//! 「ライブラリから削除」（ファイルは残す）した曲の場所を`removed_tracks`に記録し、再スキャン・フォルダの
//! 監視・フォルダの取り込みで、読み込み直さないようにする。記録がないと、ライブラリフォルダの中の曲は、
//! 次の起動・再スキャンで新しい曲として戻る（再生回数・お気に入り・プレイリストへの登録は失ったまま）。
//!
//! - 記録するのは場所（`file_path`。CUEシートの曲は仮のパス）と、一覧に出すための題名・アーティスト・
//!   アルバムの写し
//! - 曲を登録した場所（利用者がファイルを選んで取り込んだ・「戻す」を押した・コピーして取り込んだ）は、
//!   記録から外す（`repository::insert_track`などが`forget_path`を呼ぶ。登録済みの曲の場所は、記録に残さない）
//! - WebViewへは記録のIDを渡し、戻す時はIDで指す（パスを受け取らない）

use crate::error::{AppResult, db_error};
use rusqlite::Connection;
use serde::Serialize;
use specta::Type;
use std::collections::HashSet;
use uuid::Uuid;

/// ライブラリから削除した曲（画面に出す）
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovedTrack {
    pub id: String,
    /// 曲のファイルの場所（CUEシートの曲は、CUEシートの場所と曲の番号）
    pub file_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// 削除した日時（RFC 3339）
    pub removed_at: String,
}

/// 記録する曲（削除する前の曲から作る）
#[derive(Debug, Clone, PartialEq)]
pub struct RemovedTrackSource {
    pub file_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

/// 削除した曲を記録する（同じ場所の記録があれば、置き換える）
pub fn record(conn: &Connection, tracks: &[RemovedTrackSource], removed_at: &str) -> AppResult<()> {
    let mut statement = conn
        .prepare(
            "INSERT INTO removed_tracks (id, file_path, title, artist, album, removed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(file_path) DO UPDATE SET
                 title = excluded.title, artist = excluded.artist, album = excluded.album,
                 removed_at = excluded.removed_at",
        )
        .map_err(db_error("削除した曲の記録の準備"))?;
    for track in tracks {
        statement
            .execute(rusqlite::params![
                Uuid::new_v4().to_string(),
                track.file_path,
                track.title,
                track.artist,
                track.album,
                removed_at
            ])
            .map_err(db_error("削除した曲の記録"))?;
    }
    Ok(())
}

/// 削除した曲を、新しく削除した順に取得する
pub fn find_all(conn: &Connection) -> AppResult<Vec<RemovedTrack>> {
    let mut statement = conn
        .prepare(
            "SELECT id, file_path, title, artist, album, removed_at FROM removed_tracks
             ORDER BY removed_at DESC, file_path",
        )
        .map_err(db_error("クエリの準備"))?;
    statement
        .query_map([], |row| {
            Ok(RemovedTrack {
                id: row.get(0)?,
                file_path: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                removed_at: row.get(5)?,
            })
        })
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("結果の取得"))
}

/// 削除した曲の場所をすべて取得する（再スキャン・取り込みで、読み込まないファイルを決める）
pub fn find_paths(conn: &Connection) -> AppResult<HashSet<String>> {
    let mut statement = conn
        .prepare("SELECT file_path FROM removed_tracks")
        .map_err(db_error("クエリの準備"))?;
    statement
        .query_map([], |row| row.get(0))
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<HashSet<String>, _>>()
        .map_err(db_error("結果の取得"))
}

/// 削除した曲の数（テスト用）
#[cfg(test)]
pub fn count(conn: &Connection) -> AppResult<u32> {
    conn.query_row("SELECT COUNT(*) FROM removed_tracks", [], |row| row.get(0))
        .map_err(db_error("削除した曲の数の取得"))
}

/// 記録を外し、その曲の場所を返す（「戻す」。なくなっていた記録は飛ばす）
pub fn take(conn: &Connection, ids: &[String]) -> AppResult<Vec<String>> {
    let mut paths = Vec::new();
    for id in ids {
        let path = conn
            .query_row(
                "DELETE FROM removed_tracks WHERE id = ?1 RETURNING file_path",
                [id],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })
            .map_err(db_error("削除した曲の記録の取り消し"))?;
        paths.extend(path);
    }
    Ok(paths)
}

/// 曲を登録した場所を、記録から外す（登録済みの曲の場所は、記録に残さない）
pub fn forget_path(conn: &Connection, file_path: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM removed_tracks WHERE file_path = ?1",
        [file_path],
    )
    .map_err(db_error("削除した曲の記録の取り消し"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(path: &str, title: &str) -> RemovedTrackSource {
        RemovedTrackSource {
            file_path: path.to_string(),
            title: Some(title.to_string()),
            artist: Some("Artist".to_string()),
            album: None,
        }
    }

    /// 記録した曲は、新しく削除した順に返す。同じ場所をもう一度記録すると、置き換える
    #[test]
    fn test_record_lists_newest_first_and_replaces_the_same_path() {
        let conn = crate::db::open_in_memory();
        record(&conn, &[source("/m/a.mp3", "A")], "2026-12-01T00:00:00Z").unwrap();
        record(
            &conn,
            &[source("/m/b.mp3", "B"), source("/m/a.mp3", "A2")],
            "2026-12-02T00:00:00Z",
        )
        .unwrap();

        let tracks = find_all(&conn).unwrap();
        assert_eq!(
            tracks
                .iter()
                .map(|track| (track.file_path.as_str(), track.title.as_deref()))
                .collect::<Vec<_>>(),
            [("/m/a.mp3", Some("A2")), ("/m/b.mp3", Some("B"))]
        );
        assert_eq!(count(&conn).unwrap(), 2);
        assert_eq!(
            find_paths(&conn).unwrap(),
            HashSet::from(["/m/a.mp3".to_string(), "/m/b.mp3".to_string()])
        );
    }

    /// 「戻す」は記録を外して場所を返し、ない記録は飛ばす。登録した場所も、記録から外す
    #[test]
    fn test_take_and_forget_remove_records() {
        let conn = crate::db::open_in_memory();
        record(
            &conn,
            &[source("/m/a.mp3", "A"), source("/m/b.mp3", "B")],
            "2026-12-01T00:00:00Z",
        )
        .unwrap();
        let ids: Vec<String> = find_all(&conn).unwrap().into_iter().map(|t| t.id).collect();

        let taken = take(&conn, &[ids[0].clone(), "missing".to_string()]).unwrap();
        assert_eq!(taken, ["/m/a.mp3"]);
        assert_eq!(count(&conn).unwrap(), 1);

        forget_path(&conn, "/m/b.mp3").unwrap();
        forget_path(&conn, "/m/none.mp3").unwrap();
        assert_eq!(count(&conn).unwrap(), 0);
    }
}
