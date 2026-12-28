//! ライブラリフォルダ（インポートしたフォルダ）の記録と、再スキャンの差分の計算
//!
//! インポートしたフォルダを`library_folders`に記録し、再スキャンでフォルダ内の
//! ファイルの追加・削除・変更をライブラリに反映する。
//!
//! - トラックとフォルダの対応は、`tracks.file_path`がフォルダのパスで始まるかで判定する
//!   （トラックにフォルダのIDは持たせない）
//! - フォルダ同士は入れ子にしない。登録済みのフォルダの中をインポートしても新しく登録せず、
//!   登録済みのフォルダを含むフォルダをインポートした場合は、中のフォルダの記録をまとめる
//! - 再スキャンで、ファイルが見つからなくなったトラックは外さず、「見つからない曲」として残す
//!   （移動・改名されたファイルが見つかれば、同じ曲として結び付ける。`track_relink`）。
//!   ただしフォルダ自体が見つからない、または音楽ファイルが1件も見つからない場合は、
//!   見つからない曲にもしない（外付けドライブが外れている場合などに、全曲を見つからない曲にしないため）
//! - フォルダごとに、読み込まないフォルダ（除外）をフォルダからの相対パスで記録する
//!   （`library_folder_exclusions`）。新しく登録する時は、直下にある既知のアプリのフォルダを入れておく
//!   （ADR-062）
//! - フォルダの1つに、音楽フォルダ（新しい曲を置く宛先）の印を付けられる（`is_music_folder`。多くても1つ）。
//!   音楽フォルダは、いつもライブラリフォルダの一番上（ほかのフォルダの中にはしない）。フォルダの記録を
//!   消すと、印も消える（ADR-068）
//! - フォルダの場所は、別のパスへ付け替えられる（中の曲のパスの先頭を書き換え、曲のID・読み込まない
//!   フォルダ・音楽フォルダの印を保つ。ADR-072）

use crate::error::{AppError, AppResult, db_error};
use crate::library::ScanExclusions;
use crate::repository::TrackFileState;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use specta::Type;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use uuid::Uuid;

/// ライブラリフォルダ（一覧表示用）
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFolder {
    pub id: String,
    pub path: String,
    /// フォルダ内のトラック数
    pub track_count: u32,
    /// フォルダが今も存在するか（外付けドライブが外れている場合などはfalse）
    pub exists: bool,
    pub added_at: String,
    pub last_scanned_at: Option<String>,
    /// 読み込まないフォルダ（パス順）
    pub exclusions: Vec<FolderExclusion>,
    /// 音楽フォルダ（新しい曲を置く宛先）か
    pub is_music_folder: bool,
    /// ネットワーク上のボリューム（NASのSMB・AFP・NFSなど）にあるか（macOSだけで調べる。ADR-120）
    ///
    /// ほかの機器からの変更が、フォルダの監視に通知されないため、定期の再スキャンを勧めるのに使う。
    pub is_network: bool,
}

/// ネットワーク上のファイルシステムの種類（`mount`が出す名前）
#[cfg(any(target_os = "macos", test))]
const NETWORK_FILESYSTEMS: [&str; 7] = ["smbfs", "afpfs", "nfs", "nfs4", "webdav", "cifs", "ftp"];

/// `mount`の出力から、ネットワーク上のボリュームのマウント先を取り出す
///
/// macOSの形式（`装置 on マウント先 (種類, 設定...)`）と、Linuxの形式
/// （`装置 on マウント先 type 種類 (設定...)`）を読む。マウント先に空白があっても読める。
#[cfg(any(target_os = "macos", test))]
pub fn parse_network_mount_points(mount_output: &str) -> Vec<std::path::PathBuf> {
    mount_output
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(" on ")?;
            let (head, options) = rest.rsplit_once(" (")?;
            let (mount_point, fs_type) = match head.rsplit_once(" type ") {
                Some((mount_point, fs_type)) => (mount_point, fs_type),
                // macOSは、括弧の中の最初が種類
                None => (head, options.split([',', ')']).next()?),
            };
            NETWORK_FILESYSTEMS
                .contains(&fs_type.trim())
                .then(|| std::path::PathBuf::from(mount_point))
        })
        .collect()
}

/// 今マウントされている、ネットワーク上のボリュームのマウント先（macOSだけ。ほかでは空）
pub fn network_mount_points() -> Vec<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        match std::process::Command::new("/sbin/mount").output() {
            Ok(output) if output.status.success() => {
                parse_network_mount_points(&String::from_utf8_lossy(&output.stdout))
            }
            Ok(output) => {
                log::warn!("mount exited with {}", output.status);
                Vec::new()
            }
            Err(e) => {
                log::warn!("Failed to run mount: {}", e);
                Vec::new()
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// ライブラリフォルダの、読み込まないフォルダ（除外。一覧表示用）
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FolderExclusion {
    pub id: String,
    /// ライブラリフォルダからの相対パス
    pub path: String,
    /// 中にある、ライブラリの曲の数（除外する前に登録した曲。再スキャンでは変えない）
    pub track_count: u32,
}

/// ライブラリフォルダの一覧
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFolderList {
    pub folders: Vec<LibraryFolder>,
    /// どのライブラリフォルダにも属さないトラック数（フォルダの記録を始める前に
    /// インポートした曲など。同じフォルダをインポートし直すと登録される）
    pub unregistered_track_count: u32,
    /// 見つからない曲の数（ファイルが見つからなくなり、利用者が外すまで残しているトラック）
    pub missing_track_count: u32,
    /// 音楽フォルダの外にある曲の数（音楽フォルダが未設定ならnull。ADR-084）
    pub outside_music_folder_track_count: Option<u32>,
}

/// 再スキャンの結果
#[derive(Debug, Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RescanResult {
    /// 新しく追加したトラック数
    pub added_count: u32,
    /// 変更を読み直したトラック数
    pub updated_count: u32,
    /// 移動・改名されたファイルに結び付けたトラック数（見つからない曲を、同じ曲として引き継いだ）
    pub relinked_count: u32,
    /// ファイルが見つからなくなり、見つからない曲にしたトラック数（ライブラリからは外さない）
    pub missing_count: u32,
    /// ファイルが同じ場所に戻り、見つかる曲に戻したトラック数
    pub restored_count: u32,
    pub error_count: u32,
    pub errors: Vec<String>,
    /// 音楽ファイルが1件も見つからなかったため、見つからない曲にしなかった
    pub missing_skipped: bool,
    /// 利用者が途中で中止したか（`cancel_library_rescan`。それまでに読み込んだ分は残り、残りは次の
    /// 再スキャンで読み込む）
    pub cancelled: bool,
}

/// 記録しているライブラリフォルダ（DBの行）
#[derive(Debug, Clone, PartialEq)]
pub struct FolderRecord {
    pub id: String,
    pub path: String,
    pub added_at: String,
    pub last_scanned_at: Option<String>,
    pub is_music_folder: bool,
}

/// `FolderRecord`として読む列
const FOLDER_COLUMNS: &str = "id, path, added_at, last_scanned_at, is_music_folder";

fn folder_from_row(row: &rusqlite::Row) -> rusqlite::Result<FolderRecord> {
    Ok(FolderRecord {
        id: row.get(0)?,
        path: row.get(1)?,
        added_at: row.get(2)?,
        last_scanned_at: row.get(3)?,
        is_music_folder: row.get(4)?,
    })
}

/// フォルダのパスを記録用の形にそろえる（末尾の区切り文字を除く。ルートはそのまま）
pub fn normalize_folder_path(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    // "/"や"C:\\"のようなルートは区切り文字を除くと別の意味になるため、そのまま残す
    if trimmed.is_empty() || trimmed.ends_with(':') {
        path.to_string()
    } else {
        trimmed.to_string()
    }
}

/// フォルダ内のファイルのパスに共通する接頭辞（フォルダのパス＋区切り文字）
///
/// 単純な前方一致では`/Music`が`/Music2/a.mp3`にも一致するため、区切り文字まで含める。
pub fn track_path_prefix(folder_path: &str) -> String {
    if folder_path.ends_with(['/', '\\']) {
        folder_path.to_string()
    } else {
        format!("{}{}", folder_path, MAIN_SEPARATOR)
    }
}

/// `path`が`folder`自身か、その中にあるか（パスの要素単位で比較する）
fn is_same_or_within(path: &str, folder: &str) -> bool {
    Path::new(path).starts_with(Path::new(folder))
}

/// 2つのフォルダが重なるか（同じフォルダか、一方がもう一方の中にある）
///
/// シンボリックリンクを解決したパスと、解決する前のパスの両方で比べる（再スキャンはリンクを
/// たどるため、どちらで重なっても、同じファイルを2つのフォルダから取り込んでしまう）。見つからない
/// フォルダ（外れた外付けドライブのライブラリフォルダなど）は、解決する前のパスだけで比べる。
/// ファイルシステムを読むため、DBのロックの外で呼ぶ。
pub fn folders_overlap(a: &Path, b: &Path) -> bool {
    let resolved = |path: &Path| [Some(path.to_path_buf()), fs::canonicalize(path).ok()];
    let (a_paths, b_paths) = (resolved(a), resolved(b));
    a_paths.iter().flatten().any(|a| {
        b_paths
            .iter()
            .flatten()
            .any(|b| a.starts_with(b) || b.starts_with(a))
    })
}

/// `path`（ファイルかフォルダ）が、`folder`自身か、その中にあるか
///
/// `folders_overlap`と同じく、シンボリックリンクを解決したパスと、解決する前のパスの両方で比べる。
/// ファイルシステムを読むため、DBのロックの外で呼ぶ。
pub fn is_within_folder(path: &Path, folder: &Path) -> bool {
    let resolved = |path: &Path| [Some(path.to_path_buf()), fs::canonicalize(path).ok()];
    let (paths, folders) = (resolved(path), resolved(folder));
    paths.iter().flatten().any(|path| {
        folders
            .iter()
            .flatten()
            .any(|folder| path.starts_with(folder))
    })
}

/// 記録しているライブラリフォルダをパス順に取得する
pub fn find_all_folders(conn: &Connection) -> AppResult<Vec<FolderRecord>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {FOLDER_COLUMNS} FROM library_folders ORDER BY path"
        ))
        .map_err(db_error("クエリの準備"))?;

    stmt.query_map([], folder_from_row)
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("結果の取得"))
}

/// IDでライブラリフォルダを取得する
pub fn find_folder(conn: &Connection, folder_id: &str) -> AppResult<FolderRecord> {
    conn.query_row(
        &format!("SELECT {FOLDER_COLUMNS} FROM library_folders WHERE id = ?1"),
        [folder_id],
        folder_from_row,
    )
    .optional()
    .map_err(db_error("ライブラリフォルダの取得"))?
    .ok_or_else(|| AppError::NotFound("ライブラリフォルダが見つかりません".to_string()))
}

/// インポートしたフォルダを記録する（スキャンした日時も記録する）
///
/// - 登録済みのフォルダの中（または同じフォルダ）なら、新しく登録しない。同じフォルダの
///   場合はスキャンした日時だけ更新する
/// - 登録済みのフォルダを含むフォルダなら、中のフォルダの記録を消してまとめる。中のフォルダが
///   音楽フォルダなら、外のフォルダを音楽フォルダにする（音楽フォルダは、いつも一番上のフォルダ）
///
/// `exclusions`（フォルダからの相対パス）は、新しく登録する時だけ、読み込まないフォルダとして
/// 記録する（`import_exclusions`で求めた`to_register`を渡す）。
///
/// @returns 記録したフォルダ（同じフォルダを含む）のID。登録済みのフォルダの中ならNone
pub fn register_folder(
    conn: &Connection,
    folder_path: &str,
    exclusions: &[String],
) -> AppResult<Option<String>> {
    let path = normalize_folder_path(folder_path);
    let existing = find_all_folders(conn)?;

    if let Some(same) = existing.iter().find(|f| f.path == path) {
        mark_scanned(conn, &same.id)?;
        return Ok(Some(same.id.clone()));
    }
    if existing.iter().any(|f| is_same_or_within(&path, &f.path)) {
        return Ok(None);
    }

    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        // 中のフォルダの除外は、外のフォルダの除外として`exclusions`に入っている（記録は外部キーで消える）
        let mut is_music_folder = false;
        for nested in existing
            .iter()
            .filter(|f| is_same_or_within(&f.path, &path))
        {
            is_music_folder |= nested.is_music_folder;
            delete_folder(tx, &nested.id)?;
        }

        let folder_id = insert_folder(tx, &path, is_music_folder, exclusions)?;

        Ok(Some(folder_id))
    })
}

/// ライブラリフォルダの記録を足す（スキャンした日時は今。`exclusions`は、読み込まないフォルダとして記録する）
///
/// 呼び出し側のトランザクションの中で使う。`path`は`normalize_folder_path`を通したもの。
/// @returns 足した記録のID
fn insert_folder(
    conn: &Connection,
    path: &str,
    is_music_folder: bool,
    exclusions: &[String],
) -> AppResult<String> {
    let folder_id = Uuid::new_v4().to_string();
    let now = crate::datetime::now_rfc3339();
    conn.execute(
        "INSERT INTO library_folders (id, path, added_at, last_scanned_at, is_music_folder)
         VALUES (?1, ?2, ?3, ?3, ?4)",
        rusqlite::params![folder_id, path, now, is_music_folder],
    )
    .map_err(db_error("ライブラリフォルダの登録"))?;
    for exclusion in exclusions {
        insert_exclusion(conn, &folder_id, exclusion)?;
    }
    Ok(folder_id)
}

/// ライブラリフォルダの記録を、音楽フォルダにする`folder_path`だけにする（ADR-086）
///
/// ほかのライブラリフォルダの記録（読み込まないフォルダを含む）を消し、`folder_path`が未登録なら
/// `exclusions`（フォルダからの相対パス）と一緒に登録して、音楽フォルダの印を付ける。登録済みなら、
/// 記録（読み込まないフォルダを含む）はそのままで、印だけを付ける。
///
/// ひとまとまりで行い（`db::atomically`）、途中で失敗した時に、記録を半端に残さない。曲の削除などと
/// 一緒に行う時は、呼び出し側のトランザクションの中で呼ぶ。
/// @returns 音楽フォルダのID
pub fn replace_folders_with_music_folder(
    conn: &Connection,
    folder_path: &str,
    exclusions: &[String],
) -> AppResult<String> {
    let path = normalize_folder_path(folder_path);
    crate::db::atomically(conn, db_error("音楽フォルダの設定"), |conn| {
        let mut registered = None;
        for folder in find_all_folders(conn)? {
            if folder.path == path {
                registered = Some(folder.id);
            } else {
                delete_folder(conn, &folder.id)?;
            }
        }
        match registered {
            Some(folder_id) => {
                conn.execute(
                    "UPDATE library_folders SET is_music_folder = 1 WHERE id = ?1",
                    [&folder_id],
                )
                .map_err(db_error("音楽フォルダの設定"))?;
                Ok(folder_id)
            }
            None => insert_folder(conn, &path, true, exclusions),
        }
    })
}

/// 音楽フォルダの印を付けたフォルダ（`adopt_music_folder`）
#[derive(Debug, PartialEq)]
pub struct AdoptedMusicFolder {
    pub folder_id: String,
    pub path: String,
    /// 新しく登録したか（falseは、登録済みのフォルダに印を付けた）
    pub registered: bool,
}

/// 音楽フォルダがない時に、`folder_path`を音楽フォルダにする（起動時に、既定の音楽フォルダで使う。ADR-139）
///
/// `replace_folders_with_music_folder`と違い、ライブラリを置き換えない（曲と、ほかのライブラリフォルダの
/// 記録は変えない）。
///
/// - すでに音楽フォルダがあれば、何もしない
/// - `folder_path`が登録済みのフォルダか、その中なら、そのフォルダに印を付ける（ライブラリフォルダは入れ子に
///   しないため）
/// - それ以外は、登録して印を付ける。中にある登録済みのフォルダの記録は、まとめる（`register_folder`と同じ。
///   読み込まないフォルダは、`defaults`（`default_exclusions`）に、中のフォルダの除外を足して記録する）
///
/// @returns 印を付けたフォルダ（すでに音楽フォルダがあればNone）
pub fn adopt_music_folder(
    conn: &Connection,
    folder_path: &str,
    defaults: &[String],
) -> AppResult<Option<AdoptedMusicFolder>> {
    let path = normalize_folder_path(folder_path);
    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        if find_music_folder(tx)?.is_some() {
            return Ok(None);
        }
        let folders = find_all_folders(tx)?;
        let adopted = match folders.iter().find(|f| is_same_or_within(&path, &f.path)) {
            Some(outer) => AdoptedMusicFolder {
                folder_id: outer.id.clone(),
                path: outer.path.clone(),
                registered: false,
            },
            None => {
                let exclusions = import_exclusions(tx, &path, defaults)?.to_register;
                for nested in folders.iter().filter(|f| is_same_or_within(&f.path, &path)) {
                    delete_folder(tx, &nested.id)?;
                }
                AdoptedMusicFolder {
                    folder_id: insert_folder(tx, &path, false, &exclusions)?,
                    path,
                    registered: true,
                }
            }
        };
        tx.execute(
            "UPDATE library_folders SET is_music_folder = 1 WHERE id = ?1",
            [&adopted.folder_id],
        )
        .map_err(db_error("音楽フォルダの設定"))?;

        Ok(Some(adopted))
    })
}

/// パスで、ライブラリフォルダを取得する（末尾の区切り文字は区別しない）
pub fn find_folder_by_path(
    conn: &Connection,
    folder_path: &str,
) -> AppResult<Option<FolderRecord>> {
    let path = normalize_folder_path(folder_path);
    Ok(find_all_folders(conn)?.into_iter().find(|f| f.path == path))
}

/// 音楽フォルダ（印を付けたライブラリフォルダ。設定していなければNone）
pub fn find_music_folder(conn: &Connection) -> AppResult<Option<FolderRecord>> {
    conn.query_row(
        &format!("SELECT {FOLDER_COLUMNS} FROM library_folders WHERE is_music_folder = 1"),
        [],
        folder_from_row,
    )
    .optional()
    .map_err(db_error("音楽フォルダの取得"))
}

/// ライブラリフォルダを音楽フォルダにする（ほかのフォルダの印は外す。ファイルは動かさない）
///
/// アプリは、音楽フォルダを変える時にライブラリを置き換えるため（`replace_folders_with_music_folder`。
/// ADR-086）、印だけを移す操作は持たない。テストで、音楽フォルダの印がある状態を作るのに使う。
#[cfg(test)]
pub fn set_music_folder(conn: &Connection, folder_id: &str) -> AppResult<()> {
    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        clear_music_folder(tx)?;
        let updated = tx
            .execute(
                "UPDATE library_folders SET is_music_folder = 1 WHERE id = ?1",
                [folder_id],
            )
            .map_err(db_error("音楽フォルダの設定"))?;
        if updated == 0 {
            return Err(AppError::NotFound(
                "ライブラリフォルダが見つかりません".to_string(),
            ));
        }
        Ok(())
    })
}

/// 音楽フォルダの設定を外す（ライブラリフォルダの記録は残す。テストで、印を付け替えるのに使う）
///
/// アプリには、音楽フォルダの設定を外すだけの操作はない（#408。変える操作だけを持つ）。
#[cfg(test)]
pub fn clear_music_folder(conn: &Connection) -> AppResult<()> {
    conn.execute(
        "UPDATE library_folders SET is_music_folder = 0 WHERE is_music_folder = 1",
        [],
    )
    .map_err(db_error("音楽フォルダの解除"))?;
    Ok(())
}

/// ライブラリフォルダの記録を削除する（トラックは消さない）
pub fn delete_folder(conn: &Connection, folder_id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM library_folders WHERE id = ?1", [folder_id])
        .map_err(db_error("ライブラリフォルダの削除"))?;
    Ok(())
}

/// ライブラリフォルダの場所を付け替える（記録のパスと、中の曲のパスの先頭を、1つのトランザクションで書き換える）
///
/// 曲のID・お気に入り・再生回数・プレイリストへの登録と、読み込まないフォルダ（相対パスのため）・
/// 音楽フォルダの印は、そのまま保つ。付け替え先が、ほかのライブラリフォルダ・今の場所と重ならないこと、
/// 付け替えた曲のパスがほかの曲と同じにならないことは、呼び出し側が確かめる（`commands::library_folders`）。
///
/// @returns 付け替えた曲の数
pub fn relocate_folder(conn: &Connection, folder_id: &str, new_path: &str) -> AppResult<usize> {
    let folder = find_folder(conn, folder_id)?;
    let path = normalize_folder_path(new_path);

    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        let relocated = crate::repository::replace_track_path_prefix(
            tx,
            &track_path_prefix(&folder.path),
            &track_path_prefix(&path),
        )?;
        tx.execute(
            "UPDATE library_folders SET path = ?2 WHERE id = ?1",
            rusqlite::params![folder.id, path],
        )
        .map_err(db_error("ライブラリフォルダの更新"))?;

        Ok(relocated)
    })
}

/// スキャンした日時を記録する
pub fn mark_scanned(conn: &Connection, folder_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE library_folders SET last_scanned_at = ?2 WHERE id = ?1",
        rusqlite::params![folder_id, crate::datetime::now_rfc3339()],
    )
    .map_err(db_error("スキャン日時の記録"))?;
    Ok(())
}

/// 記録している、読み込まないフォルダ（DBの行）
#[derive(Debug, Clone, PartialEq)]
pub struct ExclusionRecord {
    pub id: String,
    pub folder_id: String,
    /// ライブラリフォルダからの相対パス
    pub path: String,
}

/// 読み込まないフォルダの絶対パス（ライブラリフォルダのパス＋相対パス）
pub fn excluded_path(folder_path: &str, relative: &str) -> PathBuf {
    Path::new(folder_path).join(relative)
}

/// ライブラリフォルダの、読み込まないフォルダをパス順に取得する
pub fn find_exclusions(conn: &Connection, folder_id: &str) -> AppResult<Vec<ExclusionRecord>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, folder_id, path FROM library_folder_exclusions
             WHERE folder_id = ?1 ORDER BY path",
        )
        .map_err(db_error("クエリの準備"))?;

    stmt.query_map([folder_id], |row| {
        Ok(ExclusionRecord {
            id: row.get(0)?,
            folder_id: row.get(1)?,
            path: row.get(2)?,
        })
    })
    .map_err(db_error("クエリの実行"))?
    .collect::<Result<Vec<_>, _>>()
    .map_err(db_error("結果の取得"))
}

/// IDで、読み込まないフォルダを取得する
pub fn find_exclusion(conn: &Connection, exclusion_id: &str) -> AppResult<ExclusionRecord> {
    conn.query_row(
        "SELECT id, folder_id, path FROM library_folder_exclusions WHERE id = ?1",
        [exclusion_id],
        |row| {
            Ok(ExclusionRecord {
                id: row.get(0)?,
                folder_id: row.get(1)?,
                path: row.get(2)?,
            })
        },
    )
    .optional()
    .map_err(db_error("読み込まないフォルダの取得"))?
    .ok_or_else(|| AppError::NotFound("読み込まないフォルダが見つかりません".to_string()))
}

/// ライブラリフォルダの走査で読み飛ばす場所（読み込まないフォルダを、絶対パスにしたもの）
pub fn scan_exclusions(conn: &Connection, folder: &FolderRecord) -> AppResult<ScanExclusions> {
    let excluded = find_exclusions(conn, &folder.id)?
        .iter()
        .map(|exclusion| excluded_path(&folder.path, &exclusion.path))
        .collect();
    Ok(ScanExclusions::new(excluded))
}

/// 読み込まないフォルダを記録する
fn insert_exclusion(
    conn: &Connection,
    folder_id: &str,
    relative: &str,
) -> AppResult<ExclusionRecord> {
    let record = ExclusionRecord {
        id: Uuid::new_v4().to_string(),
        folder_id: folder_id.to_string(),
        path: relative.to_string(),
    };
    conn.execute(
        "INSERT INTO library_folder_exclusions (id, folder_id, path) VALUES (?1, ?2, ?3)",
        rusqlite::params![record.id, record.folder_id, record.path],
    )
    .map_err(db_error("読み込まないフォルダの記録"))?;
    Ok(record)
}

/// ライブラリフォルダに、読み込まないフォルダを足す
///
/// - すでに除外しているフォルダ（かその中）なら、`VALIDATION`
/// - 除外しているフォルダを含むフォルダなら、中の除外をまとめる（記録を消す）
///
/// 中の曲には触れない（ライブラリから外すかは、利用者が選ぶ）。
pub fn add_exclusion(
    conn: &Connection,
    folder_id: &str,
    relative: &str,
) -> AppResult<ExclusionRecord> {
    let existing = find_exclusions(conn, folder_id)?;
    if existing
        .iter()
        .any(|exclusion| is_same_or_within(relative, &exclusion.path))
    {
        return Err(AppError::Validation(
            crate::error::reason::EXCLUSION_ALREADY_EXCLUDED.to_string(),
        ));
    }

    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        for nested in existing
            .iter()
            .filter(|exclusion| is_same_or_within(&exclusion.path, relative))
        {
            delete_exclusion(tx, &nested.id)?;
        }
        let added = insert_exclusion(tx, folder_id, relative)?;

        Ok(added)
    })
}

/// 読み込まないフォルダの記録を削除する（中の曲には触れない）
pub fn delete_exclusion(conn: &Connection, exclusion_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM library_folder_exclusions WHERE id = ?1",
        [exclusion_id],
    )
    .map_err(db_error("読み込まないフォルダの削除"))?;
    Ok(())
}

/// 選んだフォルダを、ライブラリフォルダからの相対パスにする（読み込まないフォルダを足す時）
///
/// ライブラリフォルダの中のフォルダだけを受け付ける（ライブラリフォルダそのもの・外のフォルダは
/// `VALIDATION`）。ダイアログが、リンクをたどった後のパスを返した場合に備えて、そのままで
/// 中にない時は、両方の実体のパスで比べる。
pub fn relative_to_folder(folder_path: &str, selected: &Path) -> AppResult<String> {
    let folder = Path::new(folder_path);
    let relative = match selected.strip_prefix(folder) {
        Ok(relative) => relative.to_path_buf(),
        Err(_) => {
            let real_folder = fs::canonicalize(folder).ok();
            let real_selected = fs::canonicalize(selected).ok();
            match (real_folder, real_selected) {
                (Some(real_folder), Some(real_selected)) => real_selected
                    .strip_prefix(&real_folder)
                    .map(Path::to_path_buf)
                    .map_err(|_| outside_folder_error())?,
                _ => return Err(outside_folder_error()),
            }
        }
    };
    if relative.as_os_str().is_empty() {
        return Err(AppError::Validation(
            crate::error::reason::EXCLUSION_IS_LIBRARY_FOLDER.to_string(),
        ));
    }
    relative
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::Validation("フォルダの名前を扱えません".to_string()))
}

fn outside_folder_error() -> AppError {
    AppError::Validation(crate::error::reason::EXCLUSION_OUTSIDE_LIBRARY.to_string())
}

/// ほかのアプリが管理するフォルダの名前（新しく登録するフォルダの直下にあれば、読み込まないフォルダに
/// 入れておく。大文字と小文字は区別しない）
///
/// 固定では読み飛ばさない（ミュージックのフォルダに自分の曲を置いている人もいるため、利用者が外せる）。
/// `Music`は、ほかの名前より一般的なため、ミュージック（Music.app）の印がある時だけ入れる
/// （`is_music_app_folder`）。
const APP_FOLDER_NAMES: &[&str] = &[
    "Music",
    "iTunes",
    "MusicBee",
    "GarageBand",
    "Logic",
    "Audio Music Apps",
];

/// ミュージック（Music.app）のフォルダか（ライブラリのパッケージか、メディアのフォルダがある）
fn is_music_app_folder(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let name = entry.file_name();
        let name = Path::new(&name);
        name == Path::new("Media.localized")
            || name
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("musiclibrary"))
    })
}

/// 新しく登録するフォルダの、既定の読み込まないフォルダ（直下にある、既知のアプリのフォルダ。名前順）
///
/// ファイルシステムを読むため、DBのロックの外で呼ぶ。フォルダを読めなければ空。
pub fn default_exclusions(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let known = APP_FOLDER_NAMES
                .iter()
                .find(|known| known.eq_ignore_ascii_case(&name))?;
            let path = entry.path();
            if !path.is_dir() || (*known == "Music" && !is_music_app_folder(&path)) {
                return None;
            }
            Some(name)
        })
        .collect();
    names.sort();
    names
}

/// フォルダのインポートで使う、読み込まないフォルダ
#[derive(Debug, Default, PartialEq)]
pub struct ImportExclusions {
    /// 走査で読み飛ばす場所
    pub scan: ScanExclusions,
    /// 新しく登録する時に記録する、読み込まないフォルダ（フォルダからの相対パス）。
    /// 登録済みのフォルダ（かその中）をインポートする場合は空（記録は変えない）
    pub to_register: Vec<String>,
}

/// フォルダのインポートで使う、読み込まないフォルダを求める
///
/// - 登録済みのフォルダ（かその中）なら、そのフォルダの除外を効かせる（除外したフォルダの中を
///   選んだ場合は、選んだものとして読む）
/// - 新しく登録するフォルダなら、`defaults`（`default_exclusions`）に、まとめる中のフォルダの
///   除外（外のフォルダからの相対パスに直す）を足す。登録済みのフォルダを含む既定の除外は
///   入れない（利用者が登録したフォルダを、読み込まない場所にしないため）
pub fn import_exclusions(
    conn: &Connection,
    folder_path: &str,
    defaults: &[String],
) -> AppResult<ImportExclusions> {
    let path = normalize_folder_path(folder_path);
    let folders = find_all_folders(conn)?;

    if let Some(registered) = folders.iter().find(|f| is_same_or_within(&path, &f.path)) {
        return Ok(ImportExclusions {
            scan: scan_exclusions(conn, registered)?,
            to_register: Vec::new(),
        });
    }

    let nested: Vec<&FolderRecord> = folders
        .iter()
        .filter(|f| is_same_or_within(&f.path, &path))
        .collect();
    let mut relative: Vec<String> = defaults
        .iter()
        .filter(|name| {
            let excluded = excluded_path(&path, name);
            !nested
                .iter()
                .any(|folder| Path::new(&folder.path).starts_with(&excluded))
        })
        .cloned()
        .collect();
    for folder in nested {
        for exclusion in find_exclusions(conn, &folder.id)? {
            let excluded = excluded_path(&folder.path, &exclusion.path);
            if let Some(rebased) = excluded
                .strip_prefix(&path)
                .ok()
                .and_then(Path::to_str)
                .filter(|rebased| !rebased.is_empty())
            {
                relative.push(rebased.to_string());
            }
        }
    }
    relative.sort();
    relative.dedup();

    Ok(new_folder_exclusions(&path, relative))
}

/// 新しく登録するフォルダの、読み込まないフォルダ（`relative`は、フォルダからの相対パス）
///
/// ほかのライブラリフォルダの記録を見ない。音楽フォルダを変えてライブラリを置き換える時は、ほかの
/// ライブラリフォルダの記録を消すため、`default_exclusions`だけを渡して使う（ADR-086）。
pub fn new_folder_exclusions(folder_path: &str, relative: Vec<String>) -> ImportExclusions {
    let path = normalize_folder_path(folder_path);
    ImportExclusions {
        scan: ScanExclusions::new(
            relative
                .iter()
                .map(|exclusion| excluded_path(&path, exclusion))
                .collect(),
        ),
        to_register: relative,
    }
}

/// ディスク上の音楽ファイル（再スキャンで見つかったもの）
#[derive(Debug, Clone, PartialEq)]
pub struct DiskFile {
    pub path: String,
    /// ファイルサイズと更新日時（UNIX時間の秒）。取得できなかった場合はNone
    pub size: Option<i64>,
    pub modified_at: Option<i64>,
}

/// 再スキャンで行う処理
#[derive(Debug, Default, PartialEq)]
pub struct RescanPlan {
    /// ライブラリにないファイル（読み込んで追加する）
    pub to_add: Vec<DiskFile>,
    /// サイズか更新日時が変わったファイル（読み直す）
    pub to_update: Vec<DiskFile>,
    /// 更新日時が未記録か、夏時間の切り替えでずれたトラック（読み直さず、日時だけ記録する）:
    /// (トラックID, 更新日時)
    pub to_record_modified_at: Vec<(String, i64)>,
    /// ファイルが見つからなくなったトラックのID（見つからない曲にする）
    pub to_mark_missing: Vec<String>,
    /// 見つからない曲にしていたが、ファイルが同じ場所に戻ったトラックのID
    pub to_restore: Vec<String>,
    /// 音楽ファイルが1件も見つからなかったため、見つからない曲にしなかった
    pub missing_skipped: bool,
}

/// 夏時間の切り替えで、更新日時をローカル時刻で記録するファイルシステム（FAT32など）の
/// 更新日時がずれる幅（秒）
const DST_SHIFT_SECONDS: i64 = 3600;

/// FAT系の更新日時の精度（2秒）を見込んだ許容差（秒）
const MTIME_TOLERANCE_SECONDS: i64 = 2;

/// 更新日時の違いが、夏時間の切り替えによるずれ（ちょうど1時間）か
pub(crate) fn is_dst_shift(recorded: i64, current: i64) -> bool {
    ((current - recorded).abs() - DST_SHIFT_SECONDS).abs() <= MTIME_TOLERANCE_SECONDS
}

/// 記録した更新日時と、今の更新日時が同じか（FAT系の精度と、夏時間の切り替えによるずれを見込む）
///
/// FAT系のファイルの更新日時は、書いた直後は細かい値で読めて、付け直した後は2秒の単位になる。
pub(crate) fn is_same_modified_at(recorded: i64, current: i64) -> bool {
    (current - recorded).abs() <= MTIME_TOLERANCE_SECONDS || is_dst_shift(recorded, current)
}

/// ディスク上のファイルとライブラリのトラックを比べて、再スキャンで行う処理を決める
///
/// 読み直すのはサイズか更新日時が変わったファイルだけにする（ファイルが変わっていない曲の、
/// DBだけで編集したメタデータを上書きしないため）。サイズ・更新日時を取得できなかった
/// ファイルは、変更なしとして扱う（ライブラリからも外さない）。
///
/// サイズが同じで更新日時がちょうど1時間ずれたファイルは、夏時間の切り替えによるずれ
/// （外付けドライブのFAT32など）とみなし、読み直さずに日時だけ記録する（夏時間の切り替えの
/// たびに、ドライブ上の全曲を読み直して編集を上書きしないため）。
///
/// ファイルが見つからないトラックは、見つからない曲にする（外さない）。ライブラリにないファイル
/// （`to_add`）が、見つからない曲の移動・改名の先かどうかは、ファイルを読んだ後に判定する
/// （`track_relink`）。
pub fn plan_rescan(disk_files: Vec<DiskFile>, tracks: Vec<TrackFileState>) -> RescanPlan {
    let mut plan = RescanPlan::default();
    let tracks_by_path: HashMap<&str, &TrackFileState> =
        tracks.iter().map(|t| (t.file_path.as_str(), t)).collect();
    let disk_paths: HashSet<&str> = disk_files.iter().map(|f| f.path.as_str()).collect();

    for file in &disk_files {
        let Some(track) = tracks_by_path.get(file.path.as_str()) else {
            plan.to_add.push(file.clone());
            continue;
        };
        if track.is_missing {
            plan.to_restore.push(track.id.clone());
        }
        let (Some(size), Some(modified_at)) = (file.size, file.modified_at) else {
            continue;
        };
        if size != track.file_size {
            plan.to_update.push(file.clone());
        } else {
            match track.file_modified_at {
                None => plan
                    .to_record_modified_at
                    .push((track.id.clone(), modified_at)),
                Some(recorded) if recorded == modified_at => {}
                Some(recorded) if is_dst_shift(recorded, modified_at) => plan
                    .to_record_modified_at
                    .push((track.id.clone(), modified_at)),
                Some(_) => plan.to_update.push(file.clone()),
            }
        }
    }

    // すでに見つからない曲にしているトラックは、そのままにする
    let missing: Vec<String> = tracks
        .iter()
        .filter(|t| !t.is_missing && !disk_paths.contains(t.file_path.as_str()))
        .map(|t| t.id.clone())
        .collect();
    if disk_files.is_empty() && !missing.is_empty() {
        plan.missing_skipped = true;
    } else {
        plan.to_mark_missing = missing;
    }

    plan
}

/// 再スキャンで追加するファイルから、ライブラリから削除した曲を除く（ADR-141）
///
/// 削除した曲（`removed`の場所）は、ファイルがあっても読み込み直さない（設定の一覧から戻せる）。
/// 登録済みの曲の場所は、記録にない（`repository::insert_track`が外す）ため、追加するファイルだけを見る。
pub fn skip_removed(plan: &mut RescanPlan, removed: &HashSet<String>) {
    if !removed.is_empty() {
        plan.to_add.retain(|file| !removed.contains(&file.path));
    }
}

/// どのライブラリフォルダにも属さない曲（ファイルを選ぶ・ドロップ・「このアプリで開く」で、コピーせずに
/// 取り込んだ曲など）だけにする
pub fn outside_tracks(
    tracks: Vec<TrackFileState>,
    folders: &[FolderRecord],
) -> Vec<TrackFileState> {
    let prefixes: Vec<String> = folders
        .iter()
        .map(|folder| track_path_prefix(&folder.path))
        .collect();
    tracks
        .into_iter()
        .filter(|track| {
            !prefixes
                .iter()
                .any(|prefix| track.file_path.starts_with(prefix.as_str()))
        })
        .collect()
}

/// ライブラリフォルダの外の曲の、ファイルの状態
#[derive(Debug, Clone, PartialEq)]
pub enum OutsideFile {
    /// ファイルがある（サイズ・更新日時は、取得できなかった場合はNone）
    Present {
        size: Option<i64>,
        modified_at: Option<i64>,
    },
    /// 曲のフォルダはあるが、ファイルがない
    Missing,
    /// 曲のフォルダが見つからない（外れたドライブなど。ファイルがあるかを確かめられない）
    Unknown,
}

/// ライブラリフォルダの外の曲を確かめて、再スキャンで行う処理を決める（ADR-084）
///
/// 登録済みの曲のファイルだけを確かめる（そのフォルダにある新しいファイルは追加しない。ダウンロード
/// フォルダなどの、関係のないファイルを取り込まないため）。変わったファイルは読み直し、見つからない
/// ファイルは見つからない曲にし、同じ場所に戻ったファイルは元に戻す（ライブラリフォルダの再スキャンと
/// 同じ決まり。`plan_rescan`）。曲のフォルダが見つからない曲は比べない（見つからない曲にもしない）。
/// ライブラリフォルダと違い、確かめられる曲のファイルが1つもなくても、見つからない曲にする
/// （フォルダがあることは確かめてある）。
pub fn plan_outside_rescan(
    tracks: Vec<TrackFileState>,
    file_of: impl Fn(&Path) -> OutsideFile,
) -> RescanPlan {
    let mut disk_files = Vec::new();
    let mut checked = Vec::new();
    for track in tracks {
        match file_of(Path::new(&track.file_path)) {
            OutsideFile::Present { size, modified_at } => {
                disk_files.push(DiskFile {
                    path: track.file_path.clone(),
                    size,
                    modified_at,
                });
                checked.push(track);
            }
            OutsideFile::Missing => checked.push(track),
            OutsideFile::Unknown => {}
        }
    }
    let disk_paths: HashSet<String> = disk_files.iter().map(|f| f.path.clone()).collect();
    let mut plan = plan_rescan(disk_files, checked.clone());
    if plan.missing_skipped {
        plan.missing_skipped = false;
        plan.to_mark_missing = checked
            .iter()
            .filter(|t| !t.is_missing && !disk_paths.contains(&t.file_path))
            .map(|t| t.id.clone())
            .collect();
    }
    plan
}

/// ライブラリフォルダの外の曲の、ファイルの状態を調べる
pub fn outside_file_state(path: &Path) -> OutsideFile {
    // CUEシートの曲（仮のパス）は、CUEシートと音声ファイルで確かめる（ADR-123）
    if let Some(virtual_path) = path.to_str().filter(|path| crate::cue::is_virtual(path)) {
        return match crate::cue::file_state(virtual_path) {
            Some((size, modified_at)) => OutsideFile::Present {
                size: Some(size),
                modified_at,
            },
            None if path.parent().is_some_and(Path::is_dir) => OutsideFile::Missing,
            None => OutsideFile::Unknown,
        };
    }
    match fs::metadata(path) {
        Ok(metadata) => OutsideFile::Present {
            size: Some(metadata.len() as i64),
            modified_at: crate::library::modified_at_of(&metadata),
        },
        Err(_) if path.parent().is_some_and(Path::is_dir) => OutsideFile::Missing,
        Err(_) => OutsideFile::Unknown,
    }
}

#[cfg(test)]
mod tests;
