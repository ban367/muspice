//! プレイリストのデータの読み書き
//!
//! どの関数も`AppResult`を返す。プレイリスト・曲・フォルダが見つからない場合は`NotFound`、
//! SQLの失敗は`Database`（操作の名前を付けたメッセージ）。コマンド層は、そのまま返す。

use crate::error::{AppError, AppResult, db_error};
use crate::models::{Playlist, PlaylistFolder, PlaylistTrack, Track};
use crate::repository::{TRACK_COLUMNS, query_tracks};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// プレイリストが見つからない時のメッセージ
const PLAYLIST_NOT_FOUND: &str = "プレイリストが見つかりません";
/// 曲が見つからない時のメッセージ
const TRACK_NOT_FOUND: &str = "トラックが見つかりません";
/// プレイリストのフォルダが見つからない時のメッセージ
const FOLDER_NOT_FOUND: &str = "フォルダが見つかりません";

/// プレイリストを作成
pub fn create_playlist(conn: &Connection, name: &str) -> AppResult<Playlist> {
    insert_playlist(conn, name).map_err(db_error("プレイリストの作成"))
}

fn insert_playlist(conn: &Connection, name: &str) -> rusqlite::Result<Playlist> {
    let id = Uuid::new_v4().to_string();
    let now = crate::datetime::now_rfc3339();
    // 手動の並び順では、いちばん後ろに置く
    let position = next_position(conn, "playlists")?;

    conn.execute(
        "INSERT INTO playlists (id, name, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![id, name, position, now],
    )?;

    Ok(Playlist {
        id,
        name: name.to_string(),
        description: None,
        tracks: Vec::new(),
        folder_id: None,
        position,
        created_at: now.clone(),
        updated_at: now,
    })
}

/// 手動の並び順で、いちばん後ろになる位置（表の名前は、固定の文字列だけを渡す。
/// オートプレイリストの表でも使う）
pub(crate) fn next_position(conn: &Connection, table: &str) -> rusqlite::Result<i32> {
    conn.query_row(
        &format!("SELECT COALESCE(MAX(position), -1) + 1 FROM {table}"),
        [],
        |row| row.get(0),
    )
}

/// 行があることを確かめる（なければ`not_found`のメッセージの`NotFound`。表の名前は、固定の文字列だけを渡す）
fn ensure_exists(conn: &Connection, table: &str, id: &str, not_found: &str) -> AppResult<()> {
    let exists = conn
        .prepare_cached(&format!("SELECT 1 FROM {table} WHERE id = ?1"))
        .and_then(|mut stmt| stmt.exists([id]))
        .map_err(db_error("存在の確認"))?;
    if exists {
        Ok(())
    } else {
        Err(AppError::NotFound(not_found.to_string()))
    }
}

/// プレイリストがあるか（オートプレイリストの条件の検証に使う）
pub fn playlist_exists(conn: &Connection, playlist_id: &str) -> AppResult<bool> {
    conn.prepare_cached("SELECT 1 FROM playlists WHERE id = ?1")
        .and_then(|mut stmt| stmt.exists([playlist_id]))
        .map_err(db_error("プレイリストの取得"))
}

/// 曲がすべてあることを確かめる（1曲でもなければ`NotFound`）
fn ensure_tracks_exist(conn: &Connection, track_ids: &[String]) -> AppResult<()> {
    track_ids
        .iter()
        .try_for_each(|track_id| ensure_exists(conn, "tracks", track_id, TRACK_NOT_FOUND))
}

/// プレイリストの名前を取得する
pub fn get_playlist_name(conn: &Connection, playlist_id: &str) -> AppResult<String> {
    conn.query_row(
        "SELECT name FROM playlists WHERE id = ?1",
        [playlist_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(db_error("プレイリストの取得"))?
    .ok_or_else(|| AppError::NotFound(PLAYLIST_NOT_FOUND.to_string()))
}

/// 曲を入れた状態で、プレイリストを作る（M3Uの読み込み用）
///
/// 同じ名前のプレイリストがある場合は、番号を付けた名前にする（`m3u::unique_playlist_name`）。
/// ひとまとまりで行い（`db::atomically`）、見つからない曲がある場合（`NotFound`）・途中で失敗した
/// 場合は何も作らない。`track_ids`には、同じトラックを2回含めない。
///
/// トランザクションの中からも呼べる（ライブラリのXMLの取り込みは、曲の値と、すべてのプレイリストを
/// 1つのトランザクションで書く。途中で失敗した場合に、作ったプレイリストだけが残らないようにする）。
pub fn create_playlist_with_tracks(
    conn: &Connection,
    name: &str,
    track_ids: &[String],
) -> AppResult<Playlist> {
    let database = db_error("プレイリストの作成");
    crate::db::atomically(conn, database, |conn| {
        ensure_tracks_exist(conn, track_ids)?;

        let existing: Vec<String> = conn
            .prepare("SELECT name FROM playlists")
            .and_then(|mut stmt| stmt.query_map([], |row| row.get(0))?.collect())
            .map_err(database)?;
        let name = crate::m3u::unique_playlist_name(name, &existing);

        let mut playlist = create_playlist(conn, &name)?;
        insert_playlist_tracks(conn, &mut playlist, track_ids).map_err(database)?;
        Ok(playlist)
    })
}

/// 渡した曲を入れた状態で、プレイリストを作る（再生キューの保存用）
///
/// 名前はそのまま使う。同じ曲は、最初の1回だけを入れる（プレイリストには、同じ曲を2回入れない）。
/// ひとまとまりで行い、見つからない曲がある場合は何も作らない（`NotFound`）。
pub fn create_playlist_from_tracks(
    conn: &Connection,
    name: &str,
    track_ids: &[String],
) -> AppResult<Playlist> {
    let mut seen = HashSet::new();
    let unique: Vec<String> = track_ids
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect();

    let database = db_error("プレイリストの作成");
    ensure_tracks_exist(conn, &unique)?;
    crate::db::atomically(conn, database, |tx| {
        let mut playlist = create_playlist(tx, name)?;
        insert_playlist_tracks(tx, &mut playlist, &unique).map_err(database)?;

        Ok(playlist)
    })
}

/// 作ったばかりのプレイリストに、曲を渡した順に入れる（`track_ids`には、同じトラックを2回含めない）
fn insert_playlist_tracks(
    conn: &Connection,
    playlist: &mut Playlist,
    track_ids: &[String],
) -> rusqlite::Result<()> {
    let mut insert = conn.prepare(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (position, track_id) in track_ids.iter().enumerate() {
        insert.execute(rusqlite::params![
            playlist.id,
            track_id,
            position as i32,
            playlist.created_at
        ])?;
        playlist.tracks.push(PlaylistTrack {
            track_id: track_id.clone(),
            position: position as i32,
            added_at: playlist.created_at.clone(),
        });
    }
    Ok(())
}

/// すべてのプレイリストを取得
///
/// プレイリストごとにトラックを問い合わせるとN+1クエリになるため、
/// 全プレイリストのトラックを1クエリで取得してから割り当てる。
pub fn get_all_playlists(conn: &Connection) -> AppResult<Vec<Playlist>> {
    query_all_playlists(conn).map_err(db_error("プレイリストの取得"))
}

fn query_all_playlists(conn: &Connection) -> rusqlite::Result<Vec<Playlist>> {
    // 1. 全プレイリストのトラックをまとめて取得し、プレイリストIDごとに分配する
    let mut tracks_by_playlist: HashMap<String, Vec<PlaylistTrack>> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT playlist_id, track_id, position, added_at FROM playlist_tracks
             ORDER BY playlist_id, position",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                PlaylistTrack {
                    track_id: row.get(1)?,
                    position: row.get(2)?,
                    added_at: row.get(3)?,
                },
            ))
        })?;

        for row in rows {
            let (playlist_id, track) = row?;
            tracks_by_playlist
                .entry(playlist_id)
                .or_default()
                .push(track);
        }
    }

    // 2. プレイリスト本体を取得し、対応するトラックを割り当てる
    let mut stmt = conn.prepare(
        "SELECT id, name, description, created_at, updated_at, folder_id, position
         FROM playlists ORDER BY created_at DESC",
    )?;

    let playlists = stmt
        .query_map([], |row| {
            let playlist_id: String = row.get(0)?;
            let tracks = tracks_by_playlist.remove(&playlist_id).unwrap_or_default();

            Ok(Playlist {
                id: playlist_id,
                name: row.get(1)?,
                description: row.get(2)?,
                tracks,
                folder_id: row.get(5)?,
                position: row.get(6)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(playlists)
}

/// すべてのプレイリストの、IDと名前（手動の並び順）
pub fn get_playlist_names(conn: &Connection) -> AppResult<Vec<(String, String)>> {
    let database = db_error("プレイリストの取得");
    let mut stmt = conn
        .prepare("SELECT id, name FROM playlists ORDER BY position, created_at")
        .map_err(database)?;
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .and_then(|rows| rows.collect())
        .map_err(database)
}

/// プレイリストの曲を取得（プレイリストの中の並び順）
///
/// プレイリストが見つからない場合は、空の一覧を返す。
pub fn get_playlist_tracks(conn: &Connection, playlist_id: &str) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks
         JOIN playlist_tracks ON playlist_tracks.track_id = tracks.id
         WHERE playlist_tracks.playlist_id = ?1
         ORDER BY playlist_tracks.position",
        TRACK_COLUMNS
    );
    query_tracks(conn, &sql, &[&playlist_id])
}

/// プレイリストの曲のID（プレイリストの中の並び順）
///
/// `get_all_playlists`で取得したプレイリストから求める（デバイスへの転送・ライブラリの書き出し用）。
pub fn playlist_track_ids(playlist: &Playlist) -> Vec<String> {
    playlist
        .tracks
        .iter()
        .map(|track| track.track_id.clone())
        .collect()
}

/// プレイリストに複数のトラックを、渡した順に追加する
///
/// すでに入っているトラック（同じIDを2回渡した場合の2回目を含む）は飛ばす。
/// 1つのトランザクションで行い、見つからないプレイリスト・曲がある場合（`NotFound`）と、途中で
/// 失敗した場合は1曲も追加しない。追加したトラック数を返す。
///
/// プレイリストの確認・最後の位置の取得は1回だけ行い、曲ごとの文は使い回す（多くの曲を一度に
/// 追加しても、曲ごとに準備し直さない）。
pub fn add_tracks_to_playlist(
    conn: &Connection,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<usize> {
    let database = db_error("トラックの追加");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

        let mut next_position: i32 = tx
        .query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |row| row.get(0),
        )
        .map_err(database)?;
        let now = crate::datetime::now_rfc3339();

        let mut added = 0;
        {
            // すでに入っている曲は、主キー（プレイリストと曲）が同じため入らない
            let mut insert = tx
            .prepare(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(database)?;
            for track_id in track_ids {
                ensure_exists(tx, "tracks", track_id, TRACK_NOT_FOUND)?;
                let inserted = insert
                    .execute(rusqlite::params![playlist_id, track_id, next_position, now])
                    .map_err(database)?;
                if inserted > 0 {
                    next_position += 1;
                    added += 1;
                }
            }
        }

        if added > 0 {
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
                rusqlite::params![now, playlist_id],
            )
            .map_err(database)?;
        }

        Ok(added)
    })
}

/// プレイリストから複数のトラックを外す
///
/// 入っていないトラックは飛ばす。1つのトランザクションで行い、外したトラック数を返す。
/// プレイリストがなければ`NotFound`。
pub fn remove_tracks_from_playlist(
    conn: &Connection,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<usize> {
    let database = db_error("トラックの削除");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

        let mut removed = 0;
        {
            let mut delete = tx
                .prepare("DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2")
                .map_err(database)?;
            for track_id in track_ids {
                removed += delete
                    .execute(rusqlite::params![playlist_id, track_id])
                    .map_err(database)?;
            }
        }

        if removed > 0 {
            // position値を再計算して連番にする
            renumber_positions(tx, playlist_id).map_err(database)?;
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
                rusqlite::params![crate::datetime::now_rfc3339(), playlist_id],
            )
            .map_err(database)?;
        }

        Ok(removed)
    })
}

/// 外した曲を、プレイリストの元の位置へ戻す（「元に戻す」。ADR-145）
///
/// `entries`は、外す前の位置と追加日時。位置の小さい順に、その位置へ入れる（後ろの曲は1つずつ
/// ずれ、プレイリストの長さより後ろの位置は末尾になる）。外した後にプレイリストが変わって
/// いなければ、元の並びに戻る。変わっていた時は、今の並びの、元の位置に近い所へ入る。
///
/// すでに入っている曲（同じ曲を2回渡した場合の2回目を含む）と、ライブラリにもうない曲は飛ばす。
/// 1つのトランザクションで行い、戻した曲数を返す。プレイリストがなければ`NotFound`。
pub fn restore_playlist_tracks(
    conn: &Connection,
    playlist_id: &str,
    entries: &[PlaylistTrack],
) -> AppResult<usize> {
    let database = db_error("トラックの復元");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

        let mut order = playlist_track_order(tx, playlist_id).map_err(database)?;
        let mut present: HashSet<String> = order.iter().cloned().collect();
        let mut sorted: Vec<&PlaylistTrack> = entries.iter().collect();
        sorted.sort_by_key(|entry| entry.position);

        let mut restored = 0;
        {
            let mut track_exists = tx
                .prepare("SELECT 1 FROM tracks WHERE id = ?1")
                .map_err(database)?;
            // 位置は、後でまとめて振り直す（ここでは、入れる場所の位置を仮に入れる）
            let mut insert = tx
                .prepare(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(database)?;
            for entry in sorted {
                if present.contains(&entry.track_id)
                    || !track_exists.exists([&entry.track_id]).map_err(database)?
                {
                    continue;
                }
                let index = usize::try_from(entry.position)
                    .unwrap_or(0)
                    .min(order.len());
                insert
                    .execute(rusqlite::params![
                        playlist_id,
                        entry.track_id,
                        index as i32,
                        entry.added_at
                    ])
                    .map_err(database)?;
                order.insert(index, entry.track_id.clone());
                present.insert(entry.track_id.clone());
                restored += 1;
            }
        }

        if restored > 0 {
            write_positions(tx, playlist_id, &order).map_err(database)?;
            tx.execute(
                "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
                rusqlite::params![crate::datetime::now_rfc3339(), playlist_id],
            )
            .map_err(database)?;
        }

        Ok(restored)
    })
}

/// プレイリストの曲のIDを、並び順で返す
fn playlist_track_order(conn: &Connection, playlist_id: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")?
        .query_map([playlist_id], |row| row.get(0))?
        .collect()
}

/// プレイリストの曲の位置を、今の順のまま0からの連番に振り直す（曲を外した後。1つの文で行う）
fn renumber_positions(conn: &Connection, playlist_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlist_tracks SET position = numbered.new_position
         FROM (
             SELECT track_id, ROW_NUMBER() OVER (ORDER BY position) - 1 AS new_position
             FROM playlist_tracks WHERE playlist_id = ?1
         ) AS numbered
         WHERE playlist_tracks.playlist_id = ?1 AND playlist_tracks.track_id = numbered.track_id",
        [playlist_id],
    )?;
    Ok(())
}

/// プレイリストの名前を変更
pub fn rename_playlist(conn: &Connection, playlist_id: &str, name: &str) -> AppResult<()> {
    ensure_exists(conn, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;
    conn.execute(
        "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![name, crate::datetime::now_rfc3339(), playlist_id],
    )
    .map_err(db_error("プレイリスト名の変更"))?;
    Ok(())
}

/// プレイリストの説明を変更（値なし・空の文字列は、説明なし）
pub fn set_playlist_description(
    conn: &Connection,
    playlist_id: &str,
    description: Option<&str>,
) -> AppResult<()> {
    ensure_exists(conn, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

    let description = description.map(str::trim).filter(|text| !text.is_empty());
    conn.execute(
        "UPDATE playlists SET description = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![description, crate::datetime::now_rfc3339(), playlist_id],
    )
    .map_err(db_error("説明の変更"))?;
    Ok(())
}

/// プレイリストのフォルダを取得（手動の並び順。同じ位置なら、作った順）
pub fn get_playlist_folders(conn: &Connection) -> AppResult<Vec<PlaylistFolder>> {
    conn.prepare(
        "SELECT id, name, position, created_at FROM playlist_folders
         ORDER BY position, created_at, id",
    )
    .and_then(|mut stmt| {
        stmt.query_map([], |row| {
            Ok(PlaylistFolder {
                id: row.get(0)?,
                name: row.get(1)?,
                position: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?
        .collect()
    })
    .map_err(db_error("フォルダの取得"))
}

/// プレイリストのフォルダを作成（手動の並び順では、いちばん後ろに置く）
pub fn create_playlist_folder(conn: &Connection, name: &str) -> AppResult<PlaylistFolder> {
    let database = db_error("フォルダの作成");
    let folder = PlaylistFolder {
        id: Uuid::new_v4().to_string(),
        name: name.to_string(),
        position: next_position(conn, "playlist_folders").map_err(database)?,
        created_at: crate::datetime::now_rfc3339(),
    };
    conn.execute(
        "INSERT INTO playlist_folders (id, name, position, created_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![folder.id, folder.name, folder.position, folder.created_at],
    )
    .map_err(database)?;
    Ok(folder)
}

/// プレイリストのフォルダの名前を変更
pub fn rename_playlist_folder(conn: &Connection, folder_id: &str, name: &str) -> AppResult<()> {
    ensure_exists(conn, "playlist_folders", folder_id, FOLDER_NOT_FOUND)?;
    conn.execute(
        "UPDATE playlist_folders SET name = ?1 WHERE id = ?2",
        [name, folder_id],
    )
    .map_err(db_error("フォルダ名の変更"))?;
    Ok(())
}

/// プレイリストのフォルダを削除（中のプレイリストは消さず、フォルダの外へ出す）
pub fn delete_playlist_folder(conn: &Connection, folder_id: &str) -> AppResult<()> {
    let database = db_error("フォルダの削除");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlist_folders", folder_id, FOLDER_NOT_FOUND)?;

        tx.execute(
            "UPDATE playlists SET folder_id = NULL WHERE folder_id = ?1",
            [folder_id],
        )
        .map_err(database)?;
        tx.execute("DELETE FROM playlist_folders WHERE id = ?1", [folder_id])
            .map_err(database)?;

        Ok(())
    })
}

/// プレイリストを、フォルダへ移す（`folder_id`が値なしなら、フォルダの外へ出す）
///
/// 手動の並び順では、移した先のいちばん後ろに置く。
pub fn move_playlist(
    conn: &Connection,
    playlist_id: &str,
    folder_id: Option<&str>,
) -> AppResult<()> {
    let database = db_error("プレイリストの移動");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;
        if let Some(folder_id) = folder_id {
            ensure_exists(tx, "playlist_folders", folder_id, FOLDER_NOT_FOUND)?;
        }

        let position = next_position(tx, "playlists").map_err(database)?;
        tx.execute(
            "UPDATE playlists SET folder_id = ?1, position = ?2 WHERE id = ?3",
            rusqlite::params![folder_id, position, playlist_id],
        )
        .map_err(database)?;

        Ok(())
    })
}

/// プレイリストの手動の並び順を変更（渡した順に、位置を振り直す）
///
/// 並び順は同じフォルダの中で比べるため、1つのフォルダ（またはフォルダの外）のプレイリストを渡す。
/// 見つからないプレイリストは無視する。
pub fn reorder_playlists(conn: &Connection, playlist_ids: &[String]) -> AppResult<()> {
    set_positions(conn, "playlists", playlist_ids).map_err(db_error("プレイリストの並び替え"))
}

/// プレイリストのフォルダの手動の並び順を変更（渡した順に、位置を振り直す）
pub fn reorder_playlist_folders(conn: &Connection, folder_ids: &[String]) -> AppResult<()> {
    set_positions(conn, "playlist_folders", folder_ids).map_err(db_error("フォルダの並び替え"))
}

/// 渡した順に、位置を振り直す（表の名前は、固定の文字列だけを渡す。オートプレイリストの表でも使う）
pub(crate) fn set_positions(
    conn: &Connection,
    table: &str,
    ids: &[String],
) -> rusqlite::Result<()> {
    crate::db::atomically(conn, std::convert::identity, |tx| {
        {
            let mut update =
                tx.prepare(&format!("UPDATE {table} SET position = ?1 WHERE id = ?2"))?;
            for (position, id) in ids.iter().enumerate() {
                update.execute(rusqlite::params![position as i32, id])?;
            }
        }
        Ok(())
    })
}

/// プレイリストを削除
pub fn delete_playlist(conn: &Connection, playlist_id: &str) -> AppResult<()> {
    let database = db_error("プレイリストの削除");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

        // まずプレイリスト内のトラックを削除してから、プレイリスト自体を削除する
        tx.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
        )
        .map_err(database)?;
        tx.execute("DELETE FROM playlists WHERE id = ?1", [playlist_id])
            .map_err(database)?;

        Ok(())
    })
}

/// プレイリストの数
pub fn count_playlists(conn: &Connection) -> AppResult<u32> {
    conn.query_row("SELECT COUNT(*) FROM playlists", [], |row| row.get(0))
        .map_err(db_error("プレイリストの数の取得"))
}

/// プレイリストとプレイリストのフォルダを、すべて削除する
///
/// 音楽フォルダを変えて、ライブラリを置き換える時に、曲の削除と同じトランザクションの中で呼ぶ
/// （ADR-086）。オートプレイリスト（`smart_playlist`）は、条件で曲が決まり、曲に結び付かないため
/// 残す（別の表のため、ここでは触らない）。削除したプレイリストの数を返す。
pub fn delete_all_playlists(conn: &Connection) -> AppResult<u32> {
    let database = db_error("プレイリストの削除");
    crate::db::atomically(conn, database, |conn| {
        // 曲の行・転送先デバイスの選択は、外部キーのCASCADEで消える
        let removed = conn
            .execute("DELETE FROM playlists", [])
            .map_err(database)?;
        conn.execute("DELETE FROM playlist_folders", [])
            .map_err(database)?;
        u32::try_from(removed)
            .map_err(|_| AppError::Database("プレイリストの数が多すぎます".into()))
    })
}

/// プレイリスト内のトラックを並び替え（渡した順に、位置を振り直す）
pub fn reorder_playlist_tracks(
    conn: &Connection,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()> {
    let database = db_error("トラックの並び替え");
    crate::db::atomically(conn, database, |tx| {
        ensure_exists(tx, "playlists", playlist_id, PLAYLIST_NOT_FOUND)?;

        write_positions(tx, playlist_id, track_ids).map_err(database)?;

        tx.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            rusqlite::params![crate::datetime::now_rfc3339(), playlist_id],
        )
        .map_err(database)?;

        Ok(())
    })
}

/// 渡した順に、曲の位置を0から振る（プレイリストに入っていない曲は、何も変えない）
fn write_positions(
    conn: &Connection,
    playlist_id: &str,
    track_ids: &[String],
) -> rusqlite::Result<()> {
    let mut update = conn.prepare(
        "UPDATE playlist_tracks SET position = ?1
         WHERE playlist_id = ?2 AND track_id = ?3",
    )?;
    for (index, track_id) in track_ids.iter().enumerate() {
        update.execute(rusqlite::params![index as i32, playlist_id, track_id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn setup_test_db() -> Connection {
        crate::db::open_in_memory()
    }

    fn insert_test_track(conn: &Connection, id: &str) {
        let track = crate::models::Track {
            title: Some("Test Track".to_string()),
            file_size: 0,
            ..crate::test_support::track(id, format!("/test/{id}.mp3"))
        };
        crate::test_support::insert_track(conn, &track);
    }

    /// プレイリストに1曲を追加する（追加したらtrue）
    fn add_track_to_playlist(
        conn: &Connection,
        playlist_id: &str,
        track_id: &str,
    ) -> AppResult<bool> {
        add_tracks_to_playlist(conn, playlist_id, &[track_id.to_string()]).map(|added| added > 0)
    }

    /// 名前の変更・取得。ないプレイリストは`NotFound`
    #[test]
    fn test_rename_and_get_playlist_name() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "通勤").unwrap();

        rename_playlist(&conn, &playlist.id, "帰宅").unwrap();
        assert_eq!(get_playlist_name(&conn, &playlist.id).unwrap(), "帰宅");

        assert!(matches!(
            rename_playlist(&conn, "missing", "名前"),
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(
            get_playlist_name(&conn, "missing"),
            Err(AppError::NotFound(_))
        ));
    }

    /// 読み込み用のプレイリストの作成: 同じ名前には番号を付け、見つからない曲があれば作らない
    #[test]
    fn test_create_playlist_with_tracks() {
        let conn = setup_test_db();
        for id in ["track1", "track2"] {
            insert_test_track(&conn, id);
        }
        create_playlist(&conn, "読み込み").unwrap();

        let ids = ["track2", "track1"].map(String::from);
        let playlist = create_playlist_with_tracks(&conn, "読み込み", &ids).unwrap();
        assert_ne!(playlist.name, "読み込み");
        let order: Vec<&str> = playlist
            .tracks
            .iter()
            .map(|t| t.track_id.as_str())
            .collect();
        assert_eq!(order, ["track2", "track1"]);

        // 見つからない曲は、外部キーの違反（DATABASE）ではなく`NotFound`
        let with_missing = ["track1", "missing"].map(String::from);
        assert!(matches!(
            create_playlist_with_tracks(&conn, "だめ", &with_missing),
            Err(AppError::NotFound(_))
        ));
        assert_eq!(get_all_playlists(&conn).unwrap().len(), 2);
    }

    /// 曲を外した後の位置は、今の順のまま0からの連番になる（間の空いた位置からも）
    #[test]
    fn test_positions_are_renumbered_in_order() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        for (id, position) in [("track1", 10), ("track2", 4), ("track3", 7), ("track4", 20)] {
            insert_test_track(&conn, id);
            conn.execute(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                rusqlite::params![playlist.id, id, position],
            )
            .unwrap();
        }

        remove_tracks_from_playlist(&conn, &playlist.id, &["track3".to_string()]).unwrap();

        let playlists = get_all_playlists(&conn).unwrap();
        let order: Vec<(&str, i32)> = playlists[0]
            .tracks
            .iter()
            .map(|t| (t.track_id.as_str(), t.position))
            .collect();
        assert_eq!(order, [("track2", 0), ("track1", 1), ("track4", 2)]);
    }

    /// 多くの曲を追加しても、曲の確認・追加の文は準備し直さない（使い回す）
    #[test]
    fn test_adding_many_tracks_appends_after_the_last_position() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        let ids: Vec<String> = (0..200).map(|index| format!("track{index}")).collect();
        for id in &ids {
            insert_test_track(&conn, id);
        }
        assert_eq!(
            add_tracks_to_playlist(&conn, &playlist.id, &ids[..100]).unwrap(),
            100
        );
        assert_eq!(
            add_tracks_to_playlist(&conn, &playlist.id, &ids).unwrap(),
            100
        );

        let playlists = get_all_playlists(&conn).unwrap();
        let positions: Vec<i32> = playlists[0].tracks.iter().map(|t| t.position).collect();
        assert_eq!(positions, (0..200).collect::<Vec<_>>());
        assert!(matches!(
            add_tracks_to_playlist(&conn, "missing", &ids[..1]),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn test_create_playlist() {
        let conn = setup_test_db();
        let result = create_playlist(&conn, "My Playlist");

        assert!(result.is_ok());
        let playlist = result.unwrap();
        assert_eq!(playlist.name, "My Playlist");
        assert!(playlist.tracks.is_empty());
    }

    #[test]
    fn test_get_all_playlists() {
        let conn = setup_test_db();
        create_playlist(&conn, "Playlist 1").unwrap();
        create_playlist(&conn, "Playlist 2").unwrap();

        let playlists = get_all_playlists(&conn).unwrap();
        assert_eq!(playlists.len(), 2);
    }

    /// 複数プレイリストのトラックを一括取得しても、正しい所属先に割り当てられること
    #[test]
    fn test_get_all_playlists_assigns_tracks_to_correct_playlist() {
        let conn = setup_test_db();
        let playlist_a = create_playlist(&conn, "Playlist A").unwrap();
        let playlist_b = create_playlist(&conn, "Playlist B").unwrap();
        let playlist_empty = create_playlist(&conn, "Playlist Empty").unwrap();

        for id in ["track1", "track2", "track3"] {
            insert_test_track(&conn, id);
        }

        add_track_to_playlist(&conn, &playlist_a.id, "track1").unwrap();
        add_track_to_playlist(&conn, &playlist_a.id, "track2").unwrap();
        add_track_to_playlist(&conn, &playlist_b.id, "track3").unwrap();

        let playlists = get_all_playlists(&conn).unwrap();
        let find = |id: &str| {
            playlists
                .iter()
                .find(|p| p.id == id)
                .expect("the playlist should exist")
        };

        // それぞれ自分のトラックだけを持ち、position順に並ぶ
        let a = find(&playlist_a.id);
        assert_eq!(
            a.tracks
                .iter()
                .map(|t| t.track_id.as_str())
                .collect::<Vec<_>>(),
            vec!["track1", "track2"]
        );

        let b = find(&playlist_b.id);
        assert_eq!(
            b.tracks
                .iter()
                .map(|t| t.track_id.as_str())
                .collect::<Vec<_>>(),
            vec!["track3"]
        );

        // トラックを持たないプレイリストは空になる
        assert!(find(&playlist_empty.id).tracks.is_empty());
    }

    #[test]
    fn test_add_track_to_playlist() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        insert_test_track(&conn, "track1");

        let result = add_track_to_playlist(&conn, &playlist.id, "track1");
        assert!(result.unwrap());

        let playlists = get_all_playlists(&conn).unwrap();
        assert_eq!(playlists[0].tracks.len(), 1);
        assert_eq!(playlists[0].tracks[0].track_id, "track1");
    }

    /// 今の位置を読めない場合は、先頭の位置に追加せず、エラーを返す
    #[test]
    fn test_add_track_to_playlist_fails_when_positions_cannot_be_read() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        insert_test_track(&conn, "track1");
        insert_test_track(&conn, "track2");
        // i32に収まらない位置
        conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, 'track1', 3000000000)",
            [&playlist.id],
        )
        .unwrap();

        assert!(add_track_to_playlist(&conn, &playlist.id, "track2").is_err());
        let added: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE track_id = 'track2'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(added, 0);
    }

    /// 渡した順に追加し、すでに入っているトラックは飛ばして、追加した数を返す
    #[test]
    fn test_add_tracks_to_playlist_keeps_order_and_skips_existing() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        for id in ["track1", "track2", "track3", "track4"] {
            insert_test_track(&conn, id);
        }
        add_track_to_playlist(&conn, &playlist.id, "track2").unwrap();

        let ids = ["track3", "track2", "track1", "track3"].map(String::from);
        let added = add_tracks_to_playlist(&conn, &playlist.id, &ids).unwrap();
        assert_eq!(added, 2);

        let playlists = get_all_playlists(&conn).unwrap();
        let order: Vec<(&str, i32)> = playlists[0]
            .tracks
            .iter()
            .map(|t| (t.track_id.as_str(), t.position))
            .collect();
        assert_eq!(order, [("track2", 0), ("track3", 1), ("track1", 2)]);
    }

    /// 途中のトラックが見つからない場合は、1曲も追加しない
    #[test]
    fn test_add_tracks_to_playlist_rolls_back_on_missing_track() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        insert_test_track(&conn, "track1");

        let ids = ["track1", "missing"].map(String::from);
        let result = add_tracks_to_playlist(&conn, &playlist.id, &ids);
        assert!(matches!(result, Err(AppError::NotFound(_))));

        let playlists = get_all_playlists(&conn).unwrap();
        assert!(playlists[0].tracks.is_empty());
    }

    /// 複数の曲をまとめて外し、残った曲の位置を詰める（入っていない曲は飛ばす）
    #[test]
    fn test_remove_tracks_from_playlist() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        for id in ["track1", "track2", "track3", "track4"] {
            insert_test_track(&conn, id);
            add_track_to_playlist(&conn, &playlist.id, id).unwrap();
        }
        insert_test_track(&conn, "other");

        let ids = ["track3", "track1", "other"].map(String::from);
        let removed = remove_tracks_from_playlist(&conn, &playlist.id, &ids).unwrap();
        assert_eq!(removed, 2);

        let playlists = get_all_playlists(&conn).unwrap();
        let rest: Vec<(&str, i32)> = playlists[0]
            .tracks
            .iter()
            .map(|t| (t.track_id.as_str(), t.position))
            .collect();
        assert_eq!(rest, [("track2", 0), ("track4", 1)]);

        // 1曲も外さなかった場合は0。プレイリストがなければ、見つからない
        assert_eq!(
            remove_tracks_from_playlist(&conn, &playlist.id, &ids[2..]).unwrap(),
            0
        );
        assert!(matches!(
            remove_tracks_from_playlist(&conn, "missing", &ids),
            Err(AppError::NotFound(_))
        ));
    }

    /// プレイリストの曲の並び（IDと位置）
    fn positions(conn: &Connection, playlist_id: &str) -> Vec<(String, i32)> {
        get_all_playlists(conn)
            .unwrap()
            .into_iter()
            .find(|playlist| playlist.id == playlist_id)
            .unwrap()
            .tracks
            .into_iter()
            .map(|entry| (entry.track_id, entry.position))
            .collect()
    }

    /// 外した曲を戻すと、並びと追加日時が、外す前と同じになる
    #[test]
    fn test_restore_playlist_tracks_puts_them_back_in_place() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        let ids = ["track1", "track2", "track3", "track4", "track5"];
        for id in ids {
            insert_test_track(&conn, id);
            add_track_to_playlist(&conn, &playlist.id, id).unwrap();
        }
        conn.execute(
            "UPDATE playlist_tracks SET added_at = '2020-01-02T03:04:05+00:00'
             WHERE track_id = 'track4'",
            [],
        )
        .unwrap();
        let before = get_all_playlists(&conn).unwrap().remove(0).tracks;

        // 離れた位置の曲（先頭・途中・末尾）を外して、順を変えて渡す
        let removed_ids = ["track5", "track1", "track4"].map(String::from);
        let entries: Vec<PlaylistTrack> = removed_ids
            .iter()
            .map(|id| before.iter().find(|entry| &entry.track_id == id).unwrap())
            .cloned()
            .collect();
        remove_tracks_from_playlist(&conn, &playlist.id, &removed_ids).unwrap();

        assert_eq!(
            restore_playlist_tracks(&conn, &playlist.id, &entries).unwrap(),
            3
        );
        let after = get_all_playlists(&conn).unwrap().remove(0).tracks;
        let key = |tracks: &[PlaylistTrack]| -> Vec<(String, i32, String)> {
            tracks
                .iter()
                .map(|entry| {
                    (
                        entry.track_id.clone(),
                        entry.position,
                        entry.added_at.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(key(&after), key(&before));

        // もう一度戻しても、何も変わらない（すでに入っている曲は飛ばす）
        assert_eq!(
            restore_playlist_tracks(&conn, &playlist.id, &entries).unwrap(),
            0
        );
        assert_eq!(positions(&conn, &playlist.id).len(), 5);
    }

    /// 外した後にプレイリストが変わっていても、位置は連番のままで、なくなった曲は飛ばす
    #[test]
    fn test_restore_playlist_tracks_after_the_playlist_changed() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        for id in ["track1", "track2", "track3", "gone"] {
            insert_test_track(&conn, id);
            add_track_to_playlist(&conn, &playlist.id, id).unwrap();
        }
        let before = get_all_playlists(&conn).unwrap().remove(0).tracks;
        let entries: Vec<PlaylistTrack> = before
            .iter()
            .filter(|entry| entry.track_id != "track1")
            .cloned()
            .collect();
        let removed_ids = ["track2", "track3", "gone"].map(String::from);
        remove_tracks_from_playlist(&conn, &playlist.id, &removed_ids).unwrap();

        // 外した後に、1曲はライブラリから消え、1曲は入れ直され、プレイリストは短くなった
        conn.execute("DELETE FROM tracks WHERE id = 'gone'", [])
            .unwrap();
        add_track_to_playlist(&conn, &playlist.id, "track3").unwrap();
        remove_tracks_from_playlist(&conn, &playlist.id, &["track1".to_string()]).unwrap();

        assert_eq!(
            restore_playlist_tracks(&conn, &playlist.id, &entries).unwrap(),
            1
        );
        // track2は、元の位置（1）へ。プレイリストが短い分は末尾になる
        assert_eq!(
            positions(&conn, &playlist.id),
            [("track3".to_string(), 0), ("track2".to_string(), 1)]
        );

        assert!(matches!(
            restore_playlist_tracks(&conn, "missing", &entries),
            Err(AppError::NotFound(_))
        ));
    }

    /// 渡した曲でプレイリストを作る（同じ曲は最初の1回だけ。見つからない曲があれば作らない）
    #[test]
    fn test_create_playlist_from_tracks() {
        let conn = setup_test_db();
        for id in ["track1", "track2", "track3"] {
            insert_test_track(&conn, id);
        }
        create_playlist(&conn, "キュー").unwrap();

        let ids = ["track2", "track1", "track2", "track3"].map(String::from);
        let playlist = create_playlist_from_tracks(&conn, "キュー", &ids).unwrap();

        // 同じ名前があっても、番号は付けない
        assert_eq!(playlist.name, "キュー");
        let saved = get_all_playlists(&conn).unwrap();
        let saved = saved.iter().find(|p| p.id == playlist.id).unwrap();
        let order: Vec<&str> = saved.tracks.iter().map(|t| t.track_id.as_str()).collect();
        assert_eq!(order, ["track2", "track1", "track3"]);

        let with_missing = ["track1", "missing"].map(String::from);
        assert!(matches!(
            create_playlist_from_tracks(&conn, "だめ", &with_missing),
            Err(AppError::NotFound(_))
        ));
        assert_eq!(get_all_playlists(&conn).unwrap().len(), 2);
    }

    #[test]
    fn test_set_playlist_description() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        let description =
            |conn: &Connection| get_all_playlists(conn).unwrap()[0].description.clone();

        set_playlist_description(&conn, &playlist.id, Some("  朝の通勤用  ")).unwrap();
        assert_eq!(description(&conn).as_deref(), Some("朝の通勤用"));

        // 空の文字列・値なしは、説明なし
        set_playlist_description(&conn, &playlist.id, Some("   ")).unwrap();
        assert_eq!(description(&conn), None);
        set_playlist_description(&conn, &playlist.id, Some("説明")).unwrap();
        set_playlist_description(&conn, &playlist.id, None).unwrap();
        assert_eq!(description(&conn), None);

        assert!(matches!(
            set_playlist_description(&conn, "missing", Some("説明")),
            Err(AppError::NotFound(_))
        ));
    }

    /// フォルダを作り、プレイリストを出し入れできる。フォルダを消しても、プレイリストは残る
    #[test]
    fn test_playlist_folders() {
        let conn = setup_test_db();
        let commute = create_playlist(&conn, "通勤").unwrap();
        let drive = create_playlist(&conn, "ドライブ").unwrap();
        let folder = create_playlist_folder(&conn, "外出").unwrap();
        let other = create_playlist_folder(&conn, "家").unwrap();
        assert_eq!((folder.position, other.position), (0, 1));
        let folder_of = |conn: &Connection, id: &str| {
            get_all_playlists(conn)
                .unwrap()
                .into_iter()
                .find(|p| p.id == id)
                .unwrap()
                .folder_id
        };

        // 作ったばかりのプレイリストは、フォルダの外
        assert_eq!(folder_of(&conn, &commute.id), None);
        move_playlist(&conn, &commute.id, Some(&folder.id)).unwrap();
        move_playlist(&conn, &drive.id, Some(&folder.id)).unwrap();
        assert_eq!(folder_of(&conn, &commute.id), Some(folder.id.clone()));

        rename_playlist_folder(&conn, &folder.id, "おでかけ").unwrap();
        move_playlist(&conn, &drive.id, None).unwrap();
        assert_eq!(folder_of(&conn, &drive.id), None);
        let folders = get_playlist_folders(&conn).unwrap();
        assert_eq!(
            folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["おでかけ", "家"]
        );

        // ないプレイリスト・ないフォルダへは移せない
        for (playlist_id, folder_id) in [
            ("missing", Some(folder.id.as_str())),
            (&commute.id, Some("missing")),
        ] {
            assert!(matches!(
                move_playlist(&conn, playlist_id, folder_id),
                Err(AppError::NotFound(_))
            ));
        }

        delete_playlist_folder(&conn, &folder.id).unwrap();
        assert_eq!(get_playlist_folders(&conn).unwrap().len(), 1);
        assert_eq!(get_all_playlists(&conn).unwrap().len(), 2);
        assert_eq!(folder_of(&conn, &commute.id), None);
        assert!(matches!(
            delete_playlist_folder(&conn, &folder.id),
            Err(AppError::NotFound(_))
        ));
    }

    /// 手動の並び順: 新しいものはいちばん後ろ。渡した順に並べ替えられる
    #[test]
    fn test_manual_order_of_playlists_and_folders() {
        let conn = setup_test_db();
        let ids: Vec<String> = ["A", "B", "C"]
            .iter()
            .map(|name| create_playlist(&conn, name).unwrap().id)
            .collect();
        let names_by_position = |conn: &Connection| {
            let mut playlists = get_all_playlists(conn).unwrap();
            playlists.sort_by_key(|p| p.position);
            playlists.into_iter().map(|p| p.name).collect::<Vec<_>>()
        };
        assert_eq!(names_by_position(&conn), ["A", "B", "C"]);

        reorder_playlists(
            &conn,
            &[
                ids[2].clone(),
                ids[0].clone(),
                "missing".to_string(),
                ids[1].clone(),
            ],
        )
        .unwrap();
        assert_eq!(names_by_position(&conn), ["C", "A", "B"]);

        // フォルダへ移すと、いちばん後ろになる。新しいプレイリストも、いちばん後ろ
        let folder = create_playlist_folder(&conn, "F").unwrap();
        move_playlist(&conn, &ids[2], Some(&folder.id)).unwrap();
        create_playlist(&conn, "D").unwrap();
        assert_eq!(names_by_position(&conn), ["A", "B", "C", "D"]);

        let second = create_playlist_folder(&conn, "G").unwrap();
        reorder_playlist_folders(&conn, &[second.id.clone(), folder.id.clone()]).unwrap();
        let folders = get_playlist_folders(&conn).unwrap();
        assert_eq!(
            folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            ["G", "F"]
        );
    }

    #[test]
    fn test_reorder_playlist_tracks() {
        let conn = setup_test_db();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        insert_test_track(&conn, "track1");
        insert_test_track(&conn, "track2");
        insert_test_track(&conn, "track3");

        add_track_to_playlist(&conn, &playlist.id, "track1").unwrap();
        add_track_to_playlist(&conn, &playlist.id, "track2").unwrap();
        add_track_to_playlist(&conn, &playlist.id, "track3").unwrap();

        // 順序を変更: track3, track1, track2
        let new_order = vec![
            "track3".to_string(),
            "track1".to_string(),
            "track2".to_string(),
        ];
        let result = reorder_playlist_tracks(&conn, &playlist.id, &new_order);
        assert!(result.is_ok());

        let playlists = get_all_playlists(&conn).unwrap();
        assert_eq!(playlists[0].tracks[0].track_id, "track3");
        assert_eq!(playlists[0].tracks[1].track_id, "track1");
        assert_eq!(playlists[0].tracks[2].track_id, "track2");
    }

    /// プレイリストの曲を、曲の情報とあわせて並び順どおりに取得できること
    #[test]
    fn test_get_playlist_tracks_returns_tracks_in_playlist_order() {
        // 曲の全項目を読むため、実際のスキーマを使う
        let conn = crate::db::open_in_memory();
        let playlist = create_playlist(&conn, "Test Playlist").unwrap();
        let other = create_playlist(&conn, "Other Playlist").unwrap();
        for id in ["track1", "track2", "track3"] {
            conn.execute(
                "INSERT INTO tracks (id, file_path, file_name, title, file_size, format)
                 VALUES (?1, ?2, ?3, ?1, 0, 'mp3')",
                rusqlite::params![id, format!("/test/{id}.mp3"), format!("{id}.mp3")],
            )
            .unwrap();
        }
        add_tracks_to_playlist(
            &conn,
            &playlist.id,
            &["track1".to_string(), "track2".to_string()],
        )
        .unwrap();
        add_tracks_to_playlist(&conn, &other.id, &["track3".to_string()]).unwrap();
        reorder_playlist_tracks(
            &conn,
            &playlist.id,
            &["track2".to_string(), "track1".to_string()],
        )
        .unwrap();

        let tracks = get_playlist_tracks(&conn, &playlist.id).unwrap();

        let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["track2", "track1"]);
        assert_eq!(tracks[0].title.as_deref(), Some("track2"));
        assert_eq!(tracks[0].file_path, "/test/track2.mp3");

        // 見つからないプレイリストは、空の一覧
        assert!(get_playlist_tracks(&conn, "missing").unwrap().is_empty());
    }

    #[test]
    fn test_playlist_track_ids_keep_the_order() {
        let conn = setup_test_db();
        for id in ["track1", "track3"] {
            insert_test_track(&conn, id);
        }
        let manual = create_playlist(&conn, "通勤").unwrap();
        add_tracks_to_playlist(
            &conn,
            &manual.id,
            &["track3".to_string(), "track1".to_string()],
        )
        .unwrap();

        let playlists = get_all_playlists(&conn).unwrap();
        assert_eq!(playlist_track_ids(&playlists[0]), ["track3", "track1"]);
    }
}
