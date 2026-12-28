//! データアクセス層
//!
//! commands.rsで重複していたTrackマッピングコードとSQLクエリを集約する。
//! 全てのデータベース読み取り操作はこのモジュールを経由する。

use crate::error::{AppError, AppResult, db_error};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row};

use crate::models::{
    AlbumGroup, AlbumSummary, ArtistSummary, EmbeddedContent, MAX_PLAY_COUNT, Metadata,
    PlayHistoryEntry, PlayHistoryId, PlayStats, PlayStatsChange, RemovedPlays, ReplayGain,
    SortTags, TagValueSummary, Track, TrackCue, TrackDetails,
};
use crate::track_relink::MissingTrack;

/// アルバムの中の曲の並び（ディスク番号 → トラック番号 → タイトル）
const ALBUM_TRACK_ORDER: &str = "COALESCE(disc_number, 1), track_number, title";

/// アーティストの詳細で、アルバムのない曲をまとめるアルバムの名前
const UNKNOWN_ALBUM: &str = "不明なアルバム";

/// 曲のアーティストより先に使う、まとめるアルバムアーティスト（アルバムアーティスト。なければ、
/// コンピレーションの曲は「Various Artists」（`models::VARIOUS_ARTISTS`）。ADR-093）
///
/// これがNULLの曲は、曲のアーティストでまとめる（アーティストの一覧では、複数のアーティストに分ける）。
const GROUP_ALBUM_ARTIST: &str =
    "COALESCE(album_artist, CASE WHEN compilation = 1 THEN 'Various Artists' END)";

/// アルバム・アーティストの一覧をまとめるアーティスト（`GROUP_ALBUM_ARTIST`。なければ曲のアーティスト）
///
/// `Track::group_artist`と同じ規則にする。`db.rs`のインデックス（`idx_tracks_group_artist`）も、
/// この式で作る（式が同じでないと、インデックスが使われない）。
pub(crate) const ALBUM_ARTIST: &str =
    "COALESCE(album_artist, CASE WHEN compilation = 1 THEN 'Various Artists' END, artist)";

/// まとめたアーティスト（`ALBUM_ARTIST`）の、並び順に使う値
///
/// アルバムアーティストでまとめた曲は、アルバムアーティストの読み（なければ、同じ名前の
/// 曲のアーティストの読み）。コンピレーションとしてまとめた曲は、なし（「Various Artists」の名前で並べる）。
/// 曲のアーティストでまとめた曲は、曲のアーティストの読み。
const ALBUM_ARTIST_SORT: &str = "CASE
        WHEN album_artist IS NULL AND compilation = 1 THEN NULL
        WHEN album_artist IS NULL THEN artist_sort
        ELSE COALESCE(album_artist_sort, CASE WHEN artist = album_artist THEN artist_sort END)
    END";

/// 一覧を並べる時に比べる文字列（並び順に使う値。なければ名前）
///
/// 大文字と小文字・全角と半角・ひらがなとカタカナの違いを無視する。画面に出す一覧は、
/// フロントエンドが言語に合わせた比較（`Intl.Collator`）で並べ直す（ADR-036）。ここでの並びは、
/// 代表の曲を選ぶ時と、フロントエンドを通さない利用のためのもの。
fn sort_key(sort_name: Option<&str>, name: &str) -> String {
    crate::search_text::normalize(sort_name.unwrap_or(name))
}

/// 編集で渡された文字列の値を、保存する値にする（空の値は、項目を空にする指定のためNULL）
fn stored_text(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

/// 編集で渡されたコメントを、保存する値にする（空白だけの値は、タグを読む時と同じく、ないものとする）
fn stored_comment(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.trim().is_empty())
}

/// 編集で渡された歌詞があるか（空白だけの歌詞は、タグを読む時と同じく、ないものとする）
fn has_lyrics(metadata: &Metadata) -> bool {
    metadata
        .lyrics
        .as_deref()
        .is_some_and(|lyrics| !lyrics.trim().is_empty())
}

/// 曲の解析で求めたテンポ（BPM。REAL）を返すSQLの式（`TRACK_COLUMNS`とオートプレイリストの条件で使う）
///
/// 失敗した解析と、解析したあとで長さが変わった（ファイルを置き換えた）曲の古い解析は使わない。
/// `id`は、曲（`tracks`の行）のID。
macro_rules! analyzed_bpm_sql {
    () => {
        "(SELECT a.bpm FROM track_analysis a WHERE a.track_id = id AND a.failed = 0
        AND a.duration IS (SELECT t2.duration FROM tracks t2 WHERE t2.id = a.track_id))"
    };
}
pub(crate) use analyzed_bpm_sql;

/// 曲の解析で求めたキー（主音の音名 + 12 × 調（0は長調・1は短調）。0〜23）を返すSQLの式
///
/// 使わない解析は、`analyzed_bpm_sql`と同じ。
macro_rules! analyzed_key_sql {
    () => {
        "(SELECT a.key_pitch_class + 12 * a.key_mode FROM track_analysis a
        WHERE a.track_id = id AND a.failed = 0 AND a.key_pitch_class IS NOT NULL
        AND a.duration IS (SELECT t2.duration FROM tracks t2 WHERE t2.id = a.track_id))"
    };
}
pub(crate) use analyzed_key_sql;

/// SELECTで使用するトラックカラム列挙
///
/// `Track`で値なしにできない項目（大きさ・形式・日時・お気に入り・評価・再生回数など）の列は、
/// 表で`NOT NULL`にしてある（`db::schema_sql`）。
pub const TRACK_COLUMNS: &str = concat!(
    "id, file_path, file_name, title, artist, album, genre, year,
    track_number, disc_number, duration, file_size, format, bitrate,
    sample_rate, is_favorite, rating, play_count,
    last_played_at, created_at, updated_at,
    replay_gain_track_gain, replay_gain_track_peak, replay_gain_album_gain, replay_gain_album_peak,
    album_artist, missing_since IS NOT NULL, skip_count,
    title_sort, artist_sort, album_sort, album_artist_sort, compilation,
    composer, grouping, comment, bpm, bit_depth, channels, ",
    analyzed_bpm_sql!(),
    ", ",
    analyzed_key_sql!(),
    ", cue_source, cue_start, cue_end, embedded_art, embedded_lyrics"
);

/// SQLiteの行からTrack構造体にマッピングする
///
/// TRACK_COLUMNSの順序に依存する。is_favoriteはi32→bool変換を行う。
pub fn map_track_row(row: &Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        file_path: row.get(1)?,
        file_name: row.get(2)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        album: row.get(5)?,
        album_artist: row.get(25)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track_number: row.get(8)?,
        disc_number: row.get(9)?,
        duration: row.get(10)?,
        file_size: row.get(11)?,
        format: row.get(12)?,
        bitrate: row.get(13)?,
        sample_rate: row.get(14)?,
        is_favorite: row.get::<_, i32>(15)? != 0,
        rating: row.get(16)?,
        play_count: row.get(17)?,
        skip_count: row.get(27)?,
        last_played_at: row.get(18)?,
        created_at: row.get(19)?,
        updated_at: row.get(20)?,
        replay_gain: ReplayGain {
            track_gain: row.get(21)?,
            track_peak: row.get(22)?,
            album_gain: row.get(23)?,
            album_peak: row.get(24)?,
        },
        sort_tags: SortTags {
            title: row.get(28)?,
            artist: row.get(29)?,
            album: row.get(30)?,
            album_artist: row.get(31)?,
        },
        is_missing: row.get(26)?,
        compilation: row.get::<_, i32>(32)? != 0,
        details: TrackDetails {
            composer: row.get(33)?,
            grouping: row.get(34)?,
            comment: row.get(35)?,
            bpm: row.get(36)?,
            bit_depth: row.get(37)?,
            channels: row.get(38)?,
            analyzed_bpm: row.get(39)?,
            analyzed_key: row.get(40)?,
        },
        cue: row
            .get::<_, Option<String>>(41)?
            .map(|source| -> rusqlite::Result<TrackCue> {
                Ok(TrackCue {
                    source,
                    start: row.get::<_, Option<i64>>(42)?.unwrap_or(0),
                    end: row.get(43)?,
                })
            })
            .transpose()?,
        embedded: EmbeddedContent {
            art: row.get(44)?,
            lyrics: row.get(45)?,
        },
    })
}

/// 最近追加したアルバム（アルバムアーティスト・アルバムごと）の、最初の曲を、新しいアルバムの順に取得
///
/// 音楽フォルダの書式の例に使う。見つからない曲と、アルバムのない曲は除く（`PARTITION BY`は
/// NULLを1つの区画にまとめるため、除かないとアルバムのない曲がアルバムの例に出る）。最初の曲は、
/// アルバムの中の曲の並び（`ALBUM_TRACK_ORDER`）で決める。
pub fn find_recent_album_tracks(conn: &Connection, limit: u32) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {TRACK_COLUMNS} FROM (
            SELECT *,
                ROW_NUMBER() OVER (
                    PARTITION BY album, {ALBUM_ARTIST}
                    ORDER BY {ALBUM_TRACK_ORDER}, file_path
                ) AS album_position,
                MAX(created_at) OVER (PARTITION BY album, {ALBUM_ARTIST}) AS album_added_at
            FROM tracks
            WHERE missing_since IS NULL AND album IS NOT NULL
         )
         WHERE album_position = 1
         ORDER BY album_added_at DESC, file_path
         LIMIT ?1"
    );
    query_tracks(conn, &sql, &[&limit])
}

/// 全トラックを取得（作成日時の降順）
///
/// 件数の上限はない（一覧は、フロントが見えている行だけを描画する）。
pub fn find_all_tracks(conn: &Connection) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks ORDER BY created_at DESC",
        TRACK_COLUMNS
    );
    query_tracks(conn, &sql, &[])
}

/// IDでトラックを1件取得
pub fn find_track_by_id(conn: &Connection, track_id: &str) -> AppResult<Track> {
    let sql = format!("SELECT {} FROM tracks WHERE id = ?1", TRACK_COLUMNS);
    let mut stmt = conn.prepare(&sql).map_err(db_error("クエリの準備"))?;

    stmt.query_row([track_id], map_track_row)
        .optional()
        .map_err(db_error("トラックの取得"))?
        .ok_or_else(|| AppError::NotFound("指定されたトラックが見つかりません".to_string()))
}

/// trigramの索引で探せる語の、最小の文字数
const TRIGRAM_MIN_CHARS: usize = 3;

/// テキスト検索（タイトル・アーティスト・アルバム・ジャンル・アルバムアーティストの部分一致）
///
/// 検索語を空白で区切り、すべての語をどこかに含む曲を返す（語の途中の一致を含む）。
/// 大文字と小文字・全角と半角・ひらがなとカタカナの違いは同じとみなす（`search_text`）。
///
/// - すべての語が3文字以上: 全文検索の索引（FTS5のtrigram）で探す
/// - 3文字未満の語がある: 索引では探せないため、検索用の文字列を`LIKE`で走査する
pub fn search_tracks_by_query(conn: &Connection, query: &str) -> AppResult<Vec<Track>> {
    let terms = crate::search_text::query_terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }

    let uses_index = terms
        .iter()
        .all(|term| term.chars().count() >= TRIGRAM_MIN_CHARS);
    let (condition, params): (String, Vec<String>) = if uses_index {
        // 語をフレーズ（二重引用符で囲む。中の二重引用符は重ねる）にして、ANDでつなぐ
        let fts_query = terms
            .iter()
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        ("tracks_fts MATCH ?1".to_string(), vec![fts_query])
    } else {
        let condition = (1..=terms.len())
            .map(|index| format!("text LIKE ?{index} ESCAPE '\\'"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let patterns = terms
            .iter()
            .map(|term| format!("%{}%", escape_like_pattern(term)))
            .collect();
        (condition, patterns)
    };

    let sql = format!(
        "SELECT {} FROM tracks
         WHERE rowid IN (SELECT rowid FROM tracks_fts WHERE {})
         ORDER BY created_at DESC",
        TRACK_COLUMNS, condition
    );
    let params: Vec<&dyn rusqlite::ToSql> = params
        .iter()
        .map(|param| param as &dyn rusqlite::ToSql)
        .collect();
    query_tracks(conn, &sql, &params)
}

/// LIKEパターンのワイルドカード（`%`・`_`）をエスケープする
///
/// エスケープ文字は`\`とし、SQL側で`ESCAPE '\'`を指定する。
/// これがないと「50%」のような検索語で`%`が任意文字列として解釈される。
fn escape_like_pattern(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 1回のクエリで指定するトラックIDの数（SQLiteの変数の数の上限より十分に小さくする）
const TRACKS_BY_ID_CHUNK: usize = 500;

/// トラックIDの一覧から、トラックをまとめて取得する（見つからないIDは、結果に含めない）
///
/// 再生キューの復元など、多くのIDを1曲ずつ引くと遅い場合に使う。
pub fn find_tracks_by_ids(
    conn: &Connection,
    track_ids: &[String],
) -> AppResult<HashMap<String, Track>> {
    let mut tracks = HashMap::with_capacity(track_ids.len());
    for chunk in track_ids.chunks(TRACKS_BY_ID_CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT {} FROM tracks WHERE id IN ({})",
            TRACK_COLUMNS, placeholders
        );
        let params: Vec<&dyn rusqlite::ToSql> =
            chunk.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
        for track in query_tracks(conn, &sql, &params)? {
            tracks.insert(track.id.clone(), track);
        }
    }
    Ok(tracks)
}

/// ファイルパスの一覧から、トラックを取得する（渡した順。登録されていないパスは、結果に含めない）
///
/// 「このアプリで開く」で開いたファイルを、開いた順に再生するのに使う。
pub fn find_tracks_by_file_paths(
    conn: &Connection,
    file_paths: &[String],
) -> AppResult<Vec<Track>> {
    let sql = format!("SELECT {} FROM tracks WHERE file_path = ?1", TRACK_COLUMNS);
    let mut stmt = conn.prepare(&sql).map_err(db_error("クエリの準備"))?;

    let mut tracks = Vec::with_capacity(file_paths.len());
    for file_path in file_paths {
        if let Some(track) = stmt
            .query_row([file_path], map_track_row)
            .optional()
            .map_err(db_error("トラックの取得"))?
        {
            tracks.push(track);
        }
    }
    Ok(tracks)
}

/// トラックIDからファイルパスを取得
pub fn find_file_path_by_track_id(conn: &Connection, track_id: &str) -> AppResult<String> {
    try_find_file_path_by_track_id(conn, track_id)?
        .ok_or_else(|| AppError::NotFound("指定されたトラックが見つかりません".to_string()))
}

/// トラックIDからファイルパスを取得（存在しない場合はNone）
pub fn find_audio_path_by_track_id(conn: &Connection, track_id: &str) -> AppResult<Option<String>> {
    conn.query_row(
        "SELECT COALESCE(cue_source, file_path) FROM tracks WHERE id = ?1",
        [track_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(db_error("トラックの取得"))
}

/// 曲がCUEシートの曲か（見つからない曲はfalse。ADR-123）
pub fn is_cue_track(conn: &Connection, track_id: &str) -> AppResult<bool> {
    conn.query_row(
        "SELECT cue_source IS NOT NULL FROM tracks WHERE id = ?1",
        [track_id],
        |row| row.get(0),
    )
    .optional()
    .map(|found| found.unwrap_or(false))
    .map_err(db_error("トラックの取得"))
}

/// CUEシートの曲を含まないことを確かめる（ファイルを書き換える操作の前に呼ぶ。ADR-123）
///
/// 1つのファイルに複数の曲があるため、タグ・アルバムアートの書き込み・ファイルの整理・形式の変換・
/// 音量の解析には対応しない。
pub fn ensure_no_cue_tracks(conn: &Connection, track_ids: &[String]) -> AppResult<()> {
    for track_id in track_ids {
        if is_cue_track(conn, track_id)? {
            return Err(AppError::Validation(
                crate::error::reason::CUE_TRACK_READ_ONLY.to_string(),
            ));
        }
    }
    Ok(())
}

/// トラックIDから、ファイルのパスを取得（存在しない場合はNone）
///
/// CUEシートの曲は、仮のパス（`cue::virtual_path`）を返す。元の音声ファイルは`find_audio_path_by_track_id`。
pub fn try_find_file_path_by_track_id(
    conn: &Connection,
    track_id: &str,
) -> AppResult<Option<String>> {
    let mut stmt = conn
        .prepare("SELECT file_path FROM tracks WHERE id = ?1")
        .map_err(db_error("クエリの準備"))?;

    stmt.query_row([track_id], |row| row.get(0))
        .optional()
        .map_err(db_error("トラックの取得"))
}

/// お気に入りトラックを取得
pub fn find_favorite_tracks(conn: &Connection) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks WHERE is_favorite != 0
         ORDER BY favorited_at DESC, album, {ALBUM_TRACK_ORDER}",
        TRACK_COLUMNS
    );
    query_tracks(conn, &sql, &[])
}

/// 最も再生されたトラックを取得（再生回数の多い順。同じ回数なら、最近再生した曲を先にする）
pub fn find_most_played_tracks(conn: &Connection, limit: i32) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks WHERE play_count > 0
         ORDER BY play_count DESC, last_played_at DESC LIMIT ?1",
        TRACK_COLUMNS
    );
    query_tracks(conn, &sql, &[&limit])
}

/// `id, track_id, played_at`の行を、再生履歴の1件にする
fn map_play_history_row(row: &Row) -> rusqlite::Result<PlayHistoryEntry> {
    Ok(PlayHistoryEntry {
        id: row.get(0)?,
        track_id: row.get(1)?,
        played_at: row.get(2)?,
    })
}

/// 再生履歴を取得（新しい順。同じ曲が何度も出る）
///
/// 件数の上限はない（履歴は消さずに残し、一覧は、フロントが見えている行だけを描画する）。
/// 曲の情報は含めない（1件あたりを小さくし、曲はフロントが全曲の一覧から引く）。
pub fn find_play_history(conn: &Connection) -> AppResult<Vec<PlayHistoryEntry>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, track_id, played_at FROM play_history
             ORDER BY played_at DESC, id DESC",
        )
        .map_err(db_error("クエリの準備"))?;

    let entries = stmt
        .query_map([], map_play_history_row)
        .map_err(db_error("再生履歴の取得"))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_error("再生履歴の読み取り"))?;

    Ok(entries)
}

/// すべてのトラックの、IDとファイルのパスを取得する（M3U・ライブラリのXMLの突き合わせ、ファイルへの
/// タグの書き出し）
pub fn find_track_paths(conn: &Connection) -> AppResult<Vec<(String, String)>> {
    let mut stmt = conn
        .prepare("SELECT id, file_path FROM tracks")
        .map_err(db_error("クエリの準備"))?;
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(db_error("トラックの取得"))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_error("トラックの読み取り"))
}

/// AIシャッフルの選曲に使う、トラックの項目（`ai_shuffle::load_candidates`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionFields {
    pub id: String,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub play_count: i32,
    pub last_played_at: Option<String>,
}

/// 見つからない曲を除くすべてのトラックの、選曲に使う項目を取得する（AIシャッフル）
pub fn find_selection_fields(conn: &Connection) -> AppResult<Vec<SelectionFields>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, artist, genre, year, play_count, last_played_at FROM tracks
             WHERE missing_since IS NULL",
        )
        .map_err(db_error("クエリの準備"))?;
    stmt.query_map([], |row| {
        Ok(SelectionFields {
            id: row.get(0)?,
            artist: row.get(1)?,
            genre: row.get(2)?,
            year: row.get(3)?,
            play_count: row.get(4)?,
            last_played_at: row.get(5)?,
        })
    })
    .map_err(db_error("トラックの取得"))?
    .collect::<rusqlite::Result<Vec<_>>>()
    .map_err(db_error("トラックの読み取り"))
}

/// すべてのトラックの、ライブラリのXMLから取り込む項目（再生回数・日時など）の今の値を取得する
pub fn find_track_stats(
    conn: &Connection,
) -> AppResult<HashMap<String, crate::library_xml::TrackStats>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, play_count, skip_count, last_played_at, created_at, is_favorite
             FROM tracks",
        )
        .map_err(db_error("クエリの準備"))?;
    stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            crate::library_xml::TrackStats {
                play_count: row.get(1)?,
                skip_count: row.get(2)?,
                last_played_at: row.get(3)?,
                created_at: row.get(4)?,
                is_favorite: row.get::<_, i32>(5)? != 0,
            },
        ))
    })
    .map_err(db_error("トラックの取得"))?
    .collect::<rusqlite::Result<HashMap<_, _>>>()
    .map_err(db_error("トラックの読み取り"))
}

/// トラックの、ライブラリのXMLから取り込む項目を書き換える
///
/// お気に入りにする場合は、お気に入りにした日時も記録する（すでにお気に入りなら、元の日時のまま）。
/// 再生統計と同じく、`updated_at`は変えない。
pub fn update_track_stats(
    conn: &Connection,
    track_id: &str,
    stats: &crate::library_xml::TrackStats,
) -> AppResult<()> {
    let now = crate::datetime::now_rfc3339();
    conn.execute(
        "UPDATE tracks SET
            play_count = ?2,
            skip_count = ?3,
            last_played_at = ?4,
            created_at = ?5,
            favorited_at = CASE
                WHEN ?6 = 0 THEN favorited_at
                WHEN is_favorite != 0 AND favorited_at IS NOT NULL THEN favorited_at
                ELSE ?7
            END,
            is_favorite = CASE WHEN ?6 = 0 THEN is_favorite ELSE 1 END
         WHERE id = ?1",
        rusqlite::params![
            track_id,
            stats.play_count,
            stats.skip_count,
            stats.last_played_at,
            stats.created_at,
            i32::from(stats.is_favorite),
            now
        ],
    )
    .map_err(db_error("再生統計の更新"))?;
    Ok(())
}

/// 共通のトラッククエリ実行ヘルパー
pub(crate) fn query_tracks(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> AppResult<Vec<Track>> {
    query_rows(conn, sql, params, map_track_row)
}

/// 一覧の集計に使う行を読む（列は呼び出し側のSQLで決める）
fn query_rows<T>(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
    map_row: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> AppResult<Vec<T>> {
    let mut stmt = conn.prepare(sql).map_err(db_error("クエリの準備"))?;

    let rows = stmt
        .query_map(params, map_row)
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("結果の取得"))?;

    Ok(rows)
}

/// アルバムの一覧を取得（アルバム名の順。曲は含めない）
///
/// 「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる。同じ名前でも
/// アーティストが違うアルバムは別のアルバムにし、アルバムアーティストが同じ曲は、
/// 曲ごとのアーティストが違っても1つのアルバムにする。
/// 代表の曲は、アルバムの最初の曲（`ALBUM_TRACK_ORDER`の順）。
pub fn find_album_summaries(conn: &Connection) -> AppResult<Vec<AlbumSummary>> {
    /// 集計に使う、1曲の項目
    struct AlbumTrack {
        album: String,
        artist: Option<String>,
        id: String,
        duration: Option<i32>,
        album_sort: Option<String>,
        artist_sort: Option<String>,
        year: Option<i32>,
        created_at: String,
    }

    let sql = format!(
        "SELECT album, {ALBUM_ARTIST} AS group_artist, id, duration, album_sort, {ALBUM_ARTIST_SORT},
                year, created_at
         FROM tracks
         WHERE album IS NOT NULL
         ORDER BY album, group_artist, {ALBUM_TRACK_ORDER}"
    );
    let rows = query_rows(conn, &sql, &[], |row| {
        Ok(AlbumTrack {
            album: row.get(0)?,
            artist: row.get(1)?,
            id: row.get(2)?,
            duration: row.get(3)?,
            album_sort: row.get(4)?,
            artist_sort: row.get(5)?,
            year: row.get(6)?,
            created_at: row.get(7)?,
        })
    })?;

    // 同じアルバムの曲は続けて並ぶため、続いている行をまとめる
    let mut albums: Vec<AlbumSummary> = rows
        .chunk_by(|a, b| a.album == b.album && a.artist == b.artist)
        .map(|tracks| {
            let first = &tracks[0];
            AlbumSummary {
                name: first.album.clone(),
                // 並び順に使う値は、アルバムの曲のうち最初に見つかったものを使う
                sort_name: tracks.iter().find_map(|track| track.album_sort.clone()),
                artist: first.artist.clone(),
                artist_sort_name: tracks.iter().find_map(|track| track.artist_sort.clone()),
                year: most_common_year(tracks.iter().filter_map(|track| track.year)),
                // 日時は書式のそろった文字列のため、そのまま比べられる
                added_at: tracks
                    .iter()
                    .map(|track| &track.created_at)
                    .max()
                    .cloned()
                    .unwrap_or_default(),
                track_count: tracks.len() as i32,
                total_duration: tracks.iter().filter_map(|track| track.duration).sum(),
                representative_track_id: first.id.clone(),
            }
        })
        .collect();

    // 同じ並びのアルバムは、アーティスト名の順（上のSQLの順）のまま並べる
    albums.sort_by_cached_key(|a| sort_key(a.sort_name.as_deref(), &a.name));
    Ok(albums)
}

/// 最も多い年（同じ数なら古い方。年が1つもなければNone）
///
/// アルバムの中で年が違う時に、アルバムの年を決める（後から足した曲・タグの誤りが少しあっても、
/// ほかの曲の年になる）。
fn most_common_year(years: impl Iterator<Item = i32>) -> Option<i32> {
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for year in years {
        *counts.entry(year).or_default() += 1;
    }
    counts
        .into_iter()
        .min_by_key(|&(year, count)| (Reverse(count), year))
        .map(|(year, _)| year)
}

/// アルバムの曲を取得（`ALBUM_TRACK_ORDER`の順）
///
/// `artist`は、アルバムをまとめたアーティスト（`AlbumSummary::artist`。アルバムアーティストも
/// 曲のアーティストもないアルバムはNone）。
pub fn find_album_tracks(
    conn: &Connection,
    album: &str,
    artist: Option<&str>,
) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks WHERE album = ?1 AND {ALBUM_ARTIST} IS ?2
         ORDER BY {ALBUM_TRACK_ORDER}",
        TRACK_COLUMNS
    );
    query_tracks(conn, &sql, &[&album, &artist])
}

/// アーティストの一覧を取得（アーティスト名の順。アルバムと曲は含めない）
///
/// アルバムアーティスト（なければ曲のアーティスト）でまとめる。コンピレーションの曲は、
/// 曲ごとのアーティストではなく、アルバムアーティスト（「Various Artists」など。アルバムアーティストの
/// ないコンピレーションの曲は「Various Artists」）に入る。
/// 曲のアーティストが複数ある曲（アルバムアーティストなし）は、それぞれのアーティストに入る。
/// 代表の曲は、名前の順で最初のアルバムの最初の曲（詳細のアルバムの並び順（ADR-177）を変えても、変わらない）。
pub fn find_artist_summaries(conn: &Connection) -> AppResult<Vec<ArtistSummary>> {
    let sql = format!(
        "SELECT {GROUP_ALBUM_ARTIST}, artist, {ALBUM_ARTIST} AS group_artist, COALESCE(album, ?1) AS album_name,
                id, duration, {ALBUM_ARTIST_SORT}, album_sort
         FROM tracks
         WHERE {ALBUM_ARTIST} IS NOT NULL
         ORDER BY group_artist, album_name, {ALBUM_TRACK_ORDER}"
    );
    let rows = query_rows(conn, &sql, &[&UNKNOWN_ALBUM], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<i32>>(5)?,
            row.get::<_, Option<String>>(6)?,
            row.get::<_, Option<String>>(7)?,
        ))
    })?;

    /// 集計の途中のアーティスト
    struct Accumulator {
        summary: ArtistSummary,
        /// 最後に数えたアルバム（まとめるアーティストと、アルバム名）
        current_album: Option<(String, String)>,
        /// 代表の曲を選んだアルバムの並び（アルバム名の順。`sort_key`）
        representative_album: Option<String>,
    }

    // 同じアルバム（まとめるアーティスト・アルバム名が同じ）の曲は続けて並ぶため、
    // アーティストごとに、前に数えたアルバムと比べて数える
    let mut artists: Vec<Accumulator> = Vec::new();
    let mut index_by_name: HashMap<String, usize> = HashMap::new();
    for (album_artist, artist, group_artist, album, id, duration, sort_name, album_sort) in rows {
        // 一覧に出すアーティストと、その並び順に使う値
        let listed: Vec<(String, Option<String>)> = if album_artist.is_some() {
            vec![(group_artist.clone(), sort_name)]
        } else {
            let names = crate::multi_value::split(artist.as_deref().unwrap_or_default());
            // 読みも同じ数だけ区切って書かれていれば、順に対応させる
            let sort_names = sort_name
                .map(|sort_name| crate::multi_value::split(&sort_name))
                .filter(|sort_names| sort_names.len() == names.len());
            names
                .into_iter()
                .enumerate()
                .map(|(position, name)| {
                    let sort_name = sort_names
                        .as_ref()
                        .map(|sort_names| sort_names[position].clone());
                    (name, sort_name)
                })
                .collect()
        };

        for (name, sort_name) in listed {
            let position = *index_by_name.entry(name.clone()).or_insert_with(|| {
                artists.push(Accumulator {
                    summary: ArtistSummary {
                        name,
                        sort_name: None,
                        album_count: 0,
                        track_count: 0,
                        total_duration: 0,
                        representative_track_id: String::new(),
                    },
                    current_album: None,
                    representative_album: None,
                });
                artists.len() - 1
            });
            let accumulator = &mut artists[position];
            let summary = &mut accumulator.summary;

            summary.track_count += 1;
            summary.total_duration += duration.unwrap_or(0);
            // 並び順に使う値は、アーティストの曲のうち最初に見つかったものを使う
            if summary.sort_name.is_none() {
                summary.sort_name = sort_name;
            }
            let album_key = (group_artist.clone(), album.clone());
            if accumulator.current_album.as_ref() != Some(&album_key) {
                summary.album_count += 1;
                let album_order = sort_key(album_sort.as_deref(), &album);
                if accumulator
                    .representative_album
                    .as_ref()
                    .is_none_or(|best| album_order < *best)
                {
                    summary.representative_track_id = id.clone();
                    accumulator.representative_album = Some(album_order);
                }
                accumulator.current_album = Some(album_key);
            }
        }
    }

    let mut artists: Vec<ArtistSummary> = artists
        .into_iter()
        .map(|accumulator| accumulator.summary)
        .collect();
    artists.sort_by_cached_key(|a| sort_key(a.sort_name.as_deref(), &a.name));
    Ok(artists)
}

/// アーティストのアルバムと曲を取得（アルバム名の順。曲は`ALBUM_TRACK_ORDER`の順）
///
/// `artist`は、アルバムアーティスト（なければ、コンピレーションの曲は「Various Artists」、ほかの曲は
/// 曲のアーティスト。複数ある曲は、そのどれか）。
/// 曲ごとのアーティストが違う曲も、アルバムアーティストが一致すれば含める。
/// アルバムのない曲は、`UNKNOWN_ALBUM`という名前のアルバムにまとめる。
/// アルバムの`artist`は、そのアルバムをまとめるアーティスト（複数のアーティストの曲のアルバムでは、
/// `A; B`の形。`find_album_tracks`に渡す値）。
pub fn find_artist_albums(conn: &Connection, artist: &str) -> AppResult<Vec<AlbumGroup>> {
    let sql = format!(
        "SELECT {} FROM tracks
         WHERE {GROUP_ALBUM_ARTIST} = ?1
            OR ({GROUP_ALBUM_ARTIST} IS NULL AND multi_value_contains(artist, ?1))
         ORDER BY COALESCE(album, ?2), {ALBUM_ARTIST}, {ALBUM_TRACK_ORDER}",
        TRACK_COLUMNS
    );
    let tracks = query_tracks(conn, &sql, &[&artist, &UNKNOWN_ALBUM])?;
    Ok(group_album_tracks(tracks))
}

/// アルバムアーティストのアルバムと曲を取得（アルバム名の順。曲は`ALBUM_TRACK_ORDER`の順）
///
/// `artist`は、アルバムをまとめたアーティスト（`AlbumSummary::artist`。アルバムアーティストも
/// 曲のアーティストもないアルバムはNone）。アルバムの画面のリスト表示で使う。`find_artist_albums`と
/// 違い、曲のアーティストが複数ある曲を分けず（`A; B`のアルバムは`A; B`だけに入る）、アルバムのない曲は
/// 含めない。どのアルバムも、`find_album_summaries`の1件と同じく、まとめたアーティストの下に1回だけ入る。
pub fn find_album_artist_albums(
    conn: &Connection,
    artist: Option<&str>,
) -> AppResult<Vec<AlbumGroup>> {
    let sql = format!(
        "SELECT {} FROM tracks
         WHERE album IS NOT NULL AND {ALBUM_ARTIST} IS ?1
         ORDER BY album, {ALBUM_TRACK_ORDER}",
        TRACK_COLUMNS
    );
    let tracks = query_tracks(conn, &sql, &[&artist])?;
    Ok(group_album_tracks(tracks))
}

/// 曲を、アルバムごとにまとめる（アルバム名の順に並べ直す）
///
/// 曲は、同じアルバム（アルバム名・まとめるアーティストが同じ）の曲が続けて、アルバムの中の順に
/// 並んでいること。アルバムのない曲は、`UNKNOWN_ALBUM`という名前のアルバムにまとめる。
fn group_album_tracks(tracks: Vec<Track>) -> Vec<AlbumGroup> {
    // 同じアルバムの曲は続けて並ぶため、前の行と比べてまとめる
    let mut albums: Vec<AlbumGroup> = Vec::new();
    for track in tracks {
        let album_name = track.album.as_deref().unwrap_or(UNKNOWN_ALBUM);
        let group_artist = track.group_artist().map(str::to_string);
        match albums.last_mut() {
            Some(last) if last.name == album_name && last.artist == group_artist => {
                last.track_count += 1;
                last.total_duration += track.duration.unwrap_or(0);
                if last.sort_name.is_none() {
                    last.sort_name = track.sort_tags.album.clone();
                }
                last.tracks.push(track);
            }
            _ => albums.push(AlbumGroup {
                name: album_name.to_string(),
                sort_name: track.sort_tags.album.clone(),
                artist: group_artist,
                track_count: 1,
                total_duration: track.duration.unwrap_or(0),
                representative_track_id: track.id.clone(),
                tracks: vec![track],
            }),
        }
    }

    albums.sort_by_cached_key(|a| sort_key(a.sort_name.as_deref(), &a.name));
    albums
}

/// ジャンル・作曲者の曲の並び（アルバムをまとめるアーティスト → アルバム → アルバムの中の並び）
fn tag_value_track_order() -> String {
    format!("{ALBUM_ARTIST}, album, {ALBUM_TRACK_ORDER}")
}

/// 値ごとに曲をまとめる一覧（ジャンル・作曲者）の、`tracks`の列
#[derive(Debug, Clone, Copy)]
enum TagValueColumn {
    Genre,
    Composer,
}

impl TagValueColumn {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Genre => "genre",
            Self::Composer => "composer",
        }
    }
}

/// ジャンルの一覧を取得（ジャンル名の順。曲は含めない）
pub fn find_genre_summaries(conn: &Connection) -> AppResult<Vec<TagValueSummary>> {
    find_tag_value_summaries(conn, TagValueColumn::Genre)
}

/// ジャンルの曲を取得（アーティスト → アルバム → アルバムの中の並び）
///
/// ジャンルが複数ある曲は、そのどれかが`genre`なら含める。
pub fn find_genre_tracks(conn: &Connection, genre: &str) -> AppResult<Vec<Track>> {
    find_tag_value_tracks(conn, TagValueColumn::Genre, genre)
}

/// 作曲者の一覧を取得（作曲者の名前の順。曲は含めない）
pub fn find_composer_summaries(conn: &Connection) -> AppResult<Vec<TagValueSummary>> {
    find_tag_value_summaries(conn, TagValueColumn::Composer)
}

/// 作曲者の曲を取得（アーティスト → アルバム → アルバムの中の並び）
///
/// 作曲者が複数ある曲は、そのどれかが`composer`なら含める。
pub fn find_composer_tracks(conn: &Connection, composer: &str) -> AppResult<Vec<Track>> {
    find_tag_value_tracks(conn, TagValueColumn::Composer, composer)
}

/// 列の値ごとに曲をまとめた一覧を取得（値の名前の順。曲は含めない）
///
/// 値が複数ある曲は、それぞれの値に入る。
/// 代表の曲は、その値の最初の曲（`find_tag_value_tracks`の順）。
fn find_tag_value_summaries(
    conn: &Connection,
    column: TagValueColumn,
) -> AppResult<Vec<TagValueSummary>> {
    let column = column.as_sql();
    let sql = format!(
        "SELECT {column}, id, duration FROM tracks WHERE {column} IS NOT NULL
         ORDER BY {}",
        tag_value_track_order()
    );
    let rows = query_rows(conn, &sql, &[], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<i32>>(2)?,
        ))
    })?;

    let mut summaries: Vec<TagValueSummary> = Vec::new();
    let mut index_by_name: HashMap<String, usize> = HashMap::new();
    for (text, id, duration) in rows {
        for name in crate::multi_value::split(&text) {
            let position = *index_by_name.entry(name.clone()).or_insert_with(|| {
                summaries.push(TagValueSummary {
                    name,
                    track_count: 0,
                    total_duration: 0,
                    // 曲は`find_tag_value_tracks`の順に並んでいるため、最初に見つかった曲が代表の曲
                    representative_track_id: id.clone(),
                });
                summaries.len() - 1
            });
            summaries[position].track_count += 1;
            summaries[position].total_duration += duration.unwrap_or(0);
        }
    }

    // アルバム・アーティストの一覧と同じく、正規化した名前の順にする
    summaries.sort_by_cached_key(|a| sort_key(None, &a.name));
    Ok(summaries)
}

/// 列の値のどれかが`value`の曲を取得（アーティスト → アルバム → アルバムの中の並び）
fn find_tag_value_tracks(
    conn: &Connection,
    column: TagValueColumn,
    value: &str,
) -> AppResult<Vec<Track>> {
    let sql = format!(
        "SELECT {} FROM tracks WHERE multi_value_contains({}, ?1) ORDER BY {}",
        TRACK_COLUMNS,
        column.as_sql(),
        tag_value_track_order()
    );
    query_tracks(conn, &sql, &[&value])
}

/// トラックのメタデータ（一覧・検索・並び替え・まとめ方に使う項目）を、編集画面の値で更新
///
/// 対象トラックが存在しない場合はエラーを返す。
pub fn update_track_metadata(
    conn: &Connection,
    track_id: &str,
    metadata: &Metadata,
) -> AppResult<()> {
    let now = crate::datetime::now_rfc3339();

    let rows_affected = conn
        .execute(
            // 編集画面はすべての項目の値を渡すため、値のない項目は空にする
            "UPDATE tracks SET
                title = ?1,
                artist = ?2,
                album = ?3,
                genre = ?4,
                year = ?5,
                album_artist = ?6,
                track_number = ?7,
                disc_number = ?8,
                title_sort = ?9,
                artist_sort = ?10,
                album_sort = ?11,
                album_artist_sort = ?12,
                compilation = ?13,
                composer = ?14,
                grouping = ?15,
                comment = ?16,
                bpm = ?17,
                embedded_lyrics = ?18,
                updated_at = ?19
             WHERE id = ?20",
            rusqlite::params![
                stored_text(&metadata.title),
                stored_text(&metadata.artist),
                stored_text(&metadata.album),
                stored_text(&metadata.genre),
                metadata.year,
                stored_text(&metadata.album_artist),
                metadata.track_number,
                metadata.disc_number,
                stored_text(&metadata.title_sort),
                stored_text(&metadata.artist_sort),
                stored_text(&metadata.album_sort),
                stored_text(&metadata.album_artist_sort),
                metadata.compilation == Some(true),
                stored_text(&metadata.composer),
                stored_text(&metadata.grouping),
                stored_comment(&metadata.comment),
                metadata.bpm,
                has_lyrics(metadata),
                now,
                track_id,
            ],
        )
        .map_err(db_error("メタデータの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(
            "指定されたトラックが見つかりません".to_string(),
        ));
    }

    Ok(())
}

/// トラックの存在を確認
pub fn track_exists(conn: &Connection, track_id: &str) -> AppResult<bool> {
    let mut stmt = conn
        .prepare("SELECT 1 FROM tracks WHERE id = ?1")
        .map_err(db_error("クエリの準備"))?;

    stmt.exists([track_id]).map_err(db_error("トラックの確認"))
}

/// トラックのメタデータを部分更新（Someのフィールドのみ・一括編集用）
///
/// 文字列の項目は、空の値を渡すと項目を空にする（タグの一括ツールで、置換の結果が空になった場合）。
/// 対象トラックが存在しない場合はエラーを返す。
/// 更新するフィールドがない場合は何もしない。
pub fn update_track_metadata_partial(
    conn: &Connection,
    track_id: &str,
    metadata: &Metadata,
    now: &str,
) -> AppResult<()> {
    let mut update_parts = Vec::new();
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    // 文字列の項目: 値のある項目だけを変える（空の値は、項目を空にする）
    for (column, value) in [
        ("title = ?", &metadata.title),
        ("artist = ?", &metadata.artist),
        ("album = ?", &metadata.album),
        ("genre = ?", &metadata.genre),
        ("album_artist = ?", &metadata.album_artist),
        ("title_sort = ?", &metadata.title_sort),
        ("artist_sort = ?", &metadata.artist_sort),
        ("album_sort = ?", &metadata.album_sort),
        ("album_artist_sort = ?", &metadata.album_artist_sort),
        ("composer = ?", &metadata.composer),
        ("grouping = ?", &metadata.grouping),
    ] {
        if value.is_some() {
            update_parts.push(column);
            params.push(Box::new(stored_text(value).map(str::to_string)));
        }
    }
    // コメントは、前後の空白も内容として残す（空の値は、項目を空にする）
    if metadata.comment.is_some() {
        update_parts.push("comment = ?");
        params.push(Box::new(
            stored_comment(&metadata.comment).map(str::to_string),
        ));
    }

    for (column, value) in [
        ("year = ?", metadata.year),
        ("track_number = ?", metadata.track_number),
        ("disc_number = ?", metadata.disc_number),
        ("bpm = ?", metadata.bpm),
    ] {
        if value.is_some() {
            update_parts.push(column);
            params.push(Box::new(value));
        }
    }

    // 歌詞はDBに持たず、埋め込みの歌詞があるかだけを記録する（ADR-192）
    if metadata.lyrics.is_some() {
        update_parts.push("embedded_lyrics = ?");
        params.push(Box::new(has_lyrics(metadata)));
    }

    // コンピレーションの印: 付ける・外すを選んだ時だけ変える
    if let Some(compilation) = metadata.compilation {
        update_parts.push("compilation = ?");
        params.push(Box::new(compilation));
    }

    if update_parts.is_empty() {
        // 更新するフィールドがない場合も存在チェックのみ行う
        if !track_exists(conn, track_id)? {
            return Err(AppError::NotFound(format!(
                "トラックが見つかりません: {}",
                track_id
            )));
        }
        return Ok(());
    }

    update_parts.push("updated_at = ?");
    params.push(Box::new(now.to_string()));

    let sql = format!("UPDATE tracks SET {} WHERE id = ?", update_parts.join(", "));
    params.push(Box::new(track_id.to_string()));

    let params_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();

    // 更新行数で存在判定する（事前チェックだと確認後の削除との競合を検出できない）
    let rows_affected = conn
        .execute(&sql, params_refs.as_slice())
        .map_err(db_error("メタデータの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!(
            "トラックが見つかりません: {}",
            track_id
        )));
    }

    Ok(())
}

/// トラックを新規挿入
///
/// `file_modified_at`はファイルの更新日時（UNIX時間の秒）。再スキャンで変更の検出に使う。
/// 登録した場所は、ライブラリから削除した曲の記録（`removed_tracks`）から外す。再スキャン・フォルダの
/// 取り込みは、記録のある場所を読み込まないため、ここへ来るのは、利用者が選んで取り込んだ・戻した曲。
pub fn insert_track(
    conn: &Connection,
    track: &Track,
    file_modified_at: Option<i64>,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO tracks (
            id, file_path, file_name, title, artist, album, genre, year,
            track_number, disc_number, duration, file_size, format, bitrate, sample_rate, created_at, updated_at,
            file_modified_at,
            replay_gain_track_gain, replay_gain_track_peak, replay_gain_album_gain, replay_gain_album_peak,
            rating, album_artist,
            title_sort, artist_sort, album_sort, album_artist_sort, compilation,
            composer, grouping, comment, bpm, bit_depth, channels,
            cue_source, cue_start, cue_end, embedded_art, embedded_lyrics
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                  ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38,
                  ?39, ?40)",
        rusqlite::params![
            track.id,
            track.file_path,
            track.file_name,
            track.title,
            track.artist,
            track.album,
            track.genre,
            track.year,
            track.track_number,
            track.disc_number,
            track.duration,
            track.file_size,
            track.format,
            track.bitrate,
            track.sample_rate,
            track.created_at,
            track.updated_at,
            file_modified_at,
            track.replay_gain.track_gain,
            track.replay_gain.track_peak,
            track.replay_gain.album_gain,
            track.replay_gain.album_peak,
            track.rating,
            track.album_artist,
            track.sort_tags.title,
            track.sort_tags.artist,
            track.sort_tags.album,
            track.sort_tags.album_artist,
            track.compilation,
            track.details.composer,
            track.details.grouping,
            track.details.comment,
            track.details.bpm,
            track.details.bit_depth,
            track.details.channels,
            track.cue.as_ref().map(|cue| &cue.source),
            track.cue.as_ref().map(|cue| cue.start),
            track.cue.as_ref().and_then(|cue| cue.end),
            track.embedded.art,
            track.embedded.lyrics,
        ],
    )
    .map_err(db_error("トラックの保存"))?;
    // 登録した場所は、ライブラリから削除した曲の記録から外す（ADR-141）
    crate::removed_tracks::forget_path(conn, &track.file_path)
}

/// file_pathをキーに既存トラックを、ファイルから読んだ内容で更新する
/// （重複時の置き換え・再スキャンで変更を読み直した時・「メタデータを更新」）
///
/// 対象が存在しない場合はエラーを返す（更新したつもりで実際は無変更、を防ぐ）。
/// ファイルを読めたため、見つからない曲にしていた場合は元に戻す。
/// 評価はファイルのタグの値にする。タグで持てないお気に入り・再生回数などは変えない。
pub fn update_track_by_file_path(
    conn: &Connection,
    track: &Track,
    file_modified_at: Option<i64>,
) -> AppResult<()> {
    let rows_affected = conn.execute(
        "UPDATE tracks SET
            file_name = ?2, title = ?3, artist = ?4, album = ?5, genre = ?6, year = ?7,
            track_number = ?8, disc_number = ?9, duration = ?10, file_size = ?11, format = ?12, bitrate = ?13, sample_rate = ?14,
            updated_at = ?15, file_modified_at = ?16,
            replay_gain_track_gain = ?17, replay_gain_track_peak = ?18,
            replay_gain_album_gain = ?19, replay_gain_album_peak = ?20,
            rating = CASE WHEN ?34 IS NULL THEN ?21 ELSE rating END,
            album_artist = ?22,
            title_sort = ?23, artist_sort = ?24, album_sort = ?25, album_artist_sort = ?26,
            compilation = ?27,
            composer = ?28, grouping = ?29, comment = ?30, bpm = ?31, bit_depth = ?32,
            channels = ?33,
            cue_source = ?34, cue_start = ?35, cue_end = ?36,
            embedded_art = ?37, embedded_lyrics = ?38,
            missing_since = NULL
        WHERE file_path = ?1",
        rusqlite::params![
            track.file_path,
            track.file_name,
            track.title,
            track.artist,
            track.album,
            track.genre,
            track.year,
            track.track_number,
            track.disc_number,
            track.duration,
            track.file_size,
            track.format,
            track.bitrate,
            track.sample_rate,
            track.updated_at,
            file_modified_at,
            track.replay_gain.track_gain,
            track.replay_gain.track_peak,
            track.replay_gain.album_gain,
            track.replay_gain.album_peak,
            track.rating,
            track.album_artist,
            track.sort_tags.title,
            track.sort_tags.artist,
            track.sort_tags.album,
            track.sort_tags.album_artist,
            track.compilation,
            track.details.composer,
            track.details.grouping,
            track.details.comment,
            track.details.bpm,
            track.details.bit_depth,
            track.details.channels,
            track.cue.as_ref().map(|cue| &cue.source),
            track.cue.as_ref().map(|cue| cue.start),
            track.cue.as_ref().and_then(|cue| cue.end),
            track.embedded.art,
            track.embedded.lyrics,
        ],
    )
    .map_err(db_error("トラックの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!(
            "更新対象のトラックが見つかりません: {}",
            track.file_path
        )));
    }

    Ok(())
}

/// 登録済みの全ファイルパスを取得する
///
/// インポート時の重複判定に使用する。ファイルごとにクエリを発行する代わりに
/// 一度だけ取得することで、DBロックの保持時間とクエリ回数を削減する。
pub fn find_all_file_paths(conn: &Connection) -> AppResult<HashSet<String>> {
    let mut stmt = conn
        .prepare("SELECT file_path FROM tracks")
        .map_err(db_error("クエリの準備"))?;

    let paths = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(db_error("結果の取得"))?;

    Ok(paths)
}

/// デバイスへの転送に使うトラックの情報（ファイルのパスと、デバイス上の配置の書式に使うタグ）
#[derive(Debug, Clone, PartialEq)]
pub struct TransferTrack {
    pub id: String,
    pub file_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub compilation: bool,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub duration: Option<i32>,
    /// ライブラリに記録したファイルのサイズ（同期する内容の見通しに使う）
    pub file_size: i64,
    /// ビットレート（kbps。転送する時に変換するかを決めるのに使う。ADR-118）
    pub bitrate: Option<i32>,
}

/// デバイスへの転送用に、全トラックを取得する（件数の上限なし）
///
/// 一覧表示用の`find_all_tracks`と違い、転送に要る列だけを読み、アルバムの曲順に並べる（この順に
/// コピーする。フォルダに書き込んだ順に再生する機器があるため）。アルバムは、一覧と同じく
/// アルバムをまとめたアーティストで分ける（コンピレーションの曲を、アルバムの曲順に続けてコピーする）。
pub fn find_transfer_tracks(conn: &Connection) -> AppResult<Vec<TransferTrack>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT id, file_path, title, artist, album, album_artist, compilation, genre, year,
                    track_number, disc_number, duration, file_size, bitrate
             FROM tracks
             WHERE cue_source IS NULL
             ORDER BY {}, album, disc_number, track_number, title, id",
            ALBUM_ARTIST
        ))
        .map_err(db_error("クエリの準備"))?;

    stmt.query_map([], |row| {
        Ok(TransferTrack {
            id: row.get(0)?,
            file_path: row.get(1)?,
            title: row.get(2)?,
            artist: row.get(3)?,
            album: row.get(4)?,
            album_artist: row.get(5)?,
            compilation: row.get::<_, Option<i32>>(6)?.unwrap_or(0) != 0,
            genre: row.get(7)?,
            year: row.get(8)?,
            track_number: row.get(9)?,
            disc_number: row.get(10)?,
            duration: row.get(11)?,
            file_size: row.get::<_, Option<i64>>(12)?.unwrap_or(0),
            bitrate: row.get(13)?,
        })
    })
    .map_err(db_error("クエリの実行"))?
    .collect::<Result<Vec<_>, _>>()
    .map_err(db_error("結果の取得"))
}

/// 再スキャンで変更を検出するための、トラックのファイルの状態
#[derive(Debug, Clone, PartialEq)]
pub struct TrackFileState {
    pub id: String,
    pub file_path: String,
    pub file_size: i64,
    /// ファイルの更新日時（UNIX時間の秒）。記録前に登録したトラックはNone
    pub file_modified_at: Option<i64>,
    /// 前の再スキャンでファイルが見つからず、見つからない曲にしているか
    pub is_missing: bool,
}

/// 接頭辞で始まる文字列の範囲の上限（接頭辞の最後の文字を、次に大きい文字にしたもの）
///
/// `file_path`は二分比較（BINARY）のため、接頭辞で始まるパスはちょうど`[接頭辞, 上限)`の
/// 範囲になる。`LIKE`（ASCIIの大文字・小文字を区別しない）や`substr`（インデックスを使えない）の
/// 代わりに、この範囲で`file_path`のインデックス（UNIQUE）を使って検索する。
fn prefix_upper_bound(prefix: &str) -> String {
    let mut chars: Vec<char> = prefix.chars().collect();
    if let Some(last) = chars.pop() {
        let next = (u32::from(last) + 1..=u32::from(char::MAX))
            .find_map(char::from_u32)
            .unwrap_or(char::MAX);
        chars.push(next);
    }
    chars.into_iter().collect()
}

/// すべてのトラックの、ファイルの状態（ライブラリフォルダの外の曲の再スキャンに使う。ADR-084）
pub fn find_all_track_file_states(conn: &Connection) -> AppResult<Vec<TrackFileState>> {
    query_rows(
        conn,
        "SELECT id, file_path, file_size, file_modified_at, missing_since IS NOT NULL FROM tracks",
        &[],
        |row| {
            Ok(TrackFileState {
                id: row.get(0)?,
                file_path: row.get(1)?,
                file_size: row.get(2)?,
                file_modified_at: row.get(3)?,
                is_missing: row.get(4)?,
            })
        },
    )
}

/// 指定した接頭辞（フォルダのパス＋区切り文字）で始まるパスのトラックを取得する
pub fn find_track_file_states_under(
    conn: &Connection,
    path_prefix: &str,
) -> AppResult<Vec<TrackFileState>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, file_path, file_size, file_modified_at, missing_since IS NOT NULL
             FROM tracks
             WHERE file_path >= ?1 AND file_path < ?2",
        )
        .map_err(db_error("クエリの準備"))?;

    stmt.query_map([path_prefix, &prefix_upper_bound(path_prefix)], |row| {
        Ok(TrackFileState {
            id: row.get(0)?,
            file_path: row.get(1)?,
            file_size: row.get(2)?,
            file_modified_at: row.get(3)?,
            is_missing: row.get(4)?,
        })
    })
    .map_err(db_error("クエリの実行"))?
    .collect::<Result<Vec<_>, _>>()
    .map_err(db_error("結果の取得"))
}

/// ファイルが見つからなくなったトラックを、見つからない曲にする（すでに見つからない曲なら何もしない）
///
/// トラックは外さない（お気に入り・再生回数・プレイリストへの登録を残す）。
pub fn mark_track_missing(conn: &Connection, track_id: &str, now: &str) -> AppResult<usize> {
    conn.execute(
        "UPDATE tracks SET missing_since = ?2 WHERE id = ?1 AND missing_since IS NULL",
        rusqlite::params![track_id, now],
    )
    .map_err(db_error("トラックの状態の記録"))
}

/// ファイルが同じ場所に戻ったトラックを、見つかる曲に戻す
pub fn restore_missing_track(conn: &Connection, track_id: &str) -> AppResult<usize> {
    conn.execute(
        "UPDATE tracks SET missing_since = NULL WHERE id = ?1 AND missing_since IS NOT NULL",
        [track_id],
    )
    .map_err(db_error("トラックの状態の記録"))
}

/// ファイルが見つかったパスのトラックを、見つかる曲に戻す（インポートで登録済みのファイルを見つけた時）
pub fn restore_missing_track_by_file_path(conn: &Connection, file_path: &str) -> AppResult<usize> {
    conn.execute(
        "UPDATE tracks SET missing_since = NULL
         WHERE file_path = ?1 AND missing_since IS NOT NULL",
        [file_path],
    )
    .map_err(db_error("トラックの状態の記録"))
}

/// 見つからない曲をすべて取得する（移動・改名されたファイルの対応付けの候補）
pub fn find_missing_tracks(conn: &Connection) -> AppResult<Vec<MissingTrack>> {
    query_rows(
        conn,
        "SELECT id, file_name, file_size, file_modified_at, title, artist, album,
                track_number, disc_number, duration
         FROM tracks WHERE missing_since IS NOT NULL",
        &[],
        |row| {
            Ok(MissingTrack {
                id: row.get(0)?,
                file_name: row.get(1)?,
                file_size: row.get(2)?,
                file_modified_at: row.get(3)?,
                title: row.get(4)?,
                artist: row.get(5)?,
                album: row.get(6)?,
                track_number: row.get(7)?,
                disc_number: row.get(8)?,
                duration: row.get(9)?,
            })
        },
    )
}

/// 曲を、移動・改名された先のファイルに結び付ける
///
/// 再スキャンで見つかった、見つからない曲の移動・改名の先と、ファイルの整理（`file_organize`）で
/// アプリが移した先に使う。パス・ファイルの更新日時と、CUEシートの曲の音声ファイルと区切り
/// （`cue`。CUEシートのフォルダを移した時は、音声ファイルの場所も変わる。ADR-123）だけを変え、
/// 見つかる曲に戻す。フォルダが変わるため、フォルダの画像・歌詞ファイルの印は、確かめ直すまで空にする
/// （`sidecar`）。トラックのID・お気に入り・再生回数・プレイリストへの登録などは変えない
/// （同じファイルのため、タグの内容も読み直さない）。
pub fn relink_track(
    conn: &Connection,
    track_id: &str,
    file_path: &str,
    file_name: &str,
    file_modified_at: Option<i64>,
    cue: Option<&TrackCue>,
) -> AppResult<()> {
    let rows_affected = conn
        .execute(
            "UPDATE tracks SET file_path = ?2, file_name = ?3, file_modified_at = ?4,
                 cue_source = ?5, cue_start = ?6, cue_end = ?7,
                 folder_art = NULL, lyrics_file = NULL, missing_since = NULL
             WHERE id = ?1",
            rusqlite::params![
                track_id,
                file_path,
                file_name,
                file_modified_at,
                cue.map(|cue| cue.source.as_str()),
                cue.map(|cue| cue.start),
                cue.and_then(|cue| cue.end)
            ],
        )
        .map_err(db_error("トラックのパスの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!(
            "結び付けるトラックが見つかりません: {}",
            track_id
        )));
    }
    // 曲の場所になった所は、ライブラリから削除した曲の記録から外す（ADR-141）
    crate::removed_tracks::forget_path(conn, file_path)
}

/// 見つからない曲を、利用者が選んだファイルに結び付ける（「ファイルの場所を指定」。ADR-117）
///
/// パス・ファイルの更新日時と、選んだファイルから読んだ大きさ・形式・長さ・ビットレート・
/// サンプルレート・ビット深度・チャンネル数・埋め込みのアートと歌詞の有無（`file`）を変え、見つかる曲に戻す。タグの内容（ライブラリでの値）・評価・
/// お気に入り・再生回数・プレイリストへの登録は変えない（別の版のファイルを選んでも、
/// ライブラリで編集した値を残す）。
pub fn relink_track_to_file(
    conn: &Connection,
    track_id: &str,
    file: &Track,
    file_modified_at: Option<i64>,
) -> AppResult<()> {
    let rows_affected = conn
        .execute(
            "UPDATE tracks SET file_path = ?2, file_name = ?3, file_modified_at = ?4,
                 file_size = ?5, format = ?6, duration = ?7, bitrate = ?8, sample_rate = ?9,
                 bit_depth = ?10, channels = ?11, embedded_art = ?12, embedded_lyrics = ?13,
                 folder_art = NULL, lyrics_file = NULL, cue_source = NULL, cue_start = NULL,
                 cue_end = NULL, missing_since = NULL
             WHERE id = ?1",
            rusqlite::params![
                track_id,
                file.file_path,
                file.file_name,
                file_modified_at,
                file.file_size,
                file.format,
                file.duration,
                file.bitrate,
                file.sample_rate,
                file.details.bit_depth,
                file.details.channels,
                file.embedded.art,
                file.embedded.lyrics,
            ],
        )
        .map_err(db_error("トラックのパスの更新"))?;
    if rows_affected == 0 {
        return Err(AppError::NotFound(format!(
            "結び付けるトラックが見つかりません: {}",
            track_id
        )));
    }
    crate::removed_tracks::forget_path(conn, &file.file_path)
}

/// 見つかる曲（見つからない曲を除く）のファイルの場所をすべて取得する
///
/// フォルダから見つからない曲を探す時に、ほかの曲として登録済みのファイルを候補から外すのに使う。
pub fn find_present_file_paths(conn: &Connection) -> AppResult<HashSet<String>> {
    let mut stmt = conn
        .prepare("SELECT file_path FROM tracks WHERE missing_since IS NULL")
        .map_err(db_error("クエリの準備"))?;
    stmt.query_map([], |row| row.get::<_, String>(0))
        .and_then(|rows| rows.collect())
        .map_err(db_error("ファイルの場所の取得"))
}

/// 見つからない曲の数
pub fn count_missing_tracks(conn: &Connection) -> AppResult<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM tracks WHERE missing_since IS NOT NULL",
        [],
        |row| row.get(0),
    )
    .map_err(db_error("トラック数の取得"))
}

/// 見つからない曲をすべてライブラリから外す（外した件数を返す）
///
/// プレイリスト・再生履歴の関連レコードは外部キーのCASCADEで消える。
pub fn delete_missing_tracks(conn: &Connection) -> AppResult<usize> {
    conn.execute("DELETE FROM tracks WHERE missing_since IS NOT NULL", [])
        .map_err(db_error("トラックの削除"))
}

/// 指定した接頭辞（フォルダのパス＋区切り文字）で始まるパスのトラック数
pub fn count_tracks_under(conn: &Connection, path_prefix: &str) -> AppResult<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM tracks WHERE file_path >= ?1 AND file_path < ?2",
        [path_prefix, &prefix_upper_bound(path_prefix)],
        |row| row.get(0),
    )
    .map_err(db_error("トラック数の取得"))
}

/// 全トラック数
pub fn count_all_tracks(conn: &Connection) -> AppResult<u32> {
    conn.query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .map_err(db_error("トラック数の取得"))
}

/// 指定した接頭辞（フォルダのパス＋区切り文字）で始まるパスのトラックを削除する
///
/// 削除した件数を返す。プレイリスト・再生履歴の関連レコードは外部キーのCASCADEで消える。
pub fn delete_tracks_under(conn: &Connection, path_prefix: &str) -> AppResult<usize> {
    conn.execute(
        "DELETE FROM tracks WHERE file_path >= ?1 AND file_path < ?2",
        [path_prefix, &prefix_upper_bound(path_prefix)],
    )
    .map_err(db_error("トラックの削除"))
}

/// 指定した接頭辞（フォルダのパス＋区切り文字）で始まらないパスのトラックを削除する
///
/// 音楽フォルダを変えて、ライブラリをそのフォルダの中身に置き換える時に使う（ADR-086）。
/// 削除した件数を返す。プレイリスト・再生履歴の関連レコードは外部キーのCASCADEで消える。
pub fn delete_tracks_outside(conn: &Connection, path_prefix: &str) -> AppResult<usize> {
    conn.execute(
        "DELETE FROM tracks WHERE NOT (file_path >= ?1 AND file_path < ?2)",
        [path_prefix, &prefix_upper_bound(path_prefix)],
    )
    .map_err(db_error("トラックの削除"))
}

/// 接頭辞（フォルダのパス＋区切り文字）で始まるパスのトラックの、パスの先頭を`to_prefix`に付け替える
///
/// ライブラリフォルダの場所の付け替えに使う。パスだけを変え、トラックのID・お気に入り・再生回数・
/// プレイリストへの登録などは変えない（ファイル名・ファイルの更新日時も変えない。ファイルは、付け替えた
/// 後の再スキャンで確かめる）。CUEシートの曲の音声ファイルの場所（`cue_source`）も、同じ接頭辞で
/// 始まれば付け替える（ADR-123）。付け替えた件数を返す。付け替えた先が、ほかのトラックのパスと同じになる
/// 場合はUNIQUE制約で失敗するため、先に`count_track_path_conflicts`で確かめる（`to_prefix`は、
/// `from_prefix`と重ならないこと）。
pub fn replace_track_path_prefix(
    conn: &Connection,
    from_prefix: &str,
    to_prefix: &str,
) -> AppResult<usize> {
    // length・substrは文字単位で数える（接頭辞の文字数の分を除く）
    conn.execute(
        "UPDATE tracks SET file_path = ?3 || substr(file_path, length(?1) + 1),
             cue_source = CASE WHEN cue_source >= ?1 AND cue_source < ?2
                 THEN ?3 || substr(cue_source, length(?1) + 1) ELSE cue_source END
         WHERE file_path >= ?1 AND file_path < ?2",
        [from_prefix, &prefix_upper_bound(from_prefix), to_prefix],
    )
    .map_err(db_error("トラックのパスの更新"))
}

/// パスの先頭を付け替えると、ほかのトラック（付け替えないトラック）と同じパスになるトラックの数
///
/// `replace_track_path_prefix`の前に確かめる（フォルダの外から取り込んだ曲が、付け替え先にある場合など）。
pub fn count_track_path_conflicts(
    conn: &Connection,
    from_prefix: &str,
    to_prefix: &str,
) -> AppResult<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM tracks AS moved
         JOIN tracks AS existing
           ON existing.file_path = ?3 || substr(moved.file_path, length(?1) + 1)
         WHERE moved.file_path >= ?1 AND moved.file_path < ?2
           AND NOT (existing.file_path >= ?1 AND existing.file_path < ?2)",
        [from_prefix, &prefix_upper_bound(from_prefix), to_prefix],
        |row| row.get(0),
    )
    .map_err(db_error("トラックのパスの確認"))
}

/// 曲のファイルを、形式を変換したファイルに入れ替える（曲のIDは変えない）
///
/// 場所・ファイル名・形式・ビットレート・サンプルレート・長さ・大きさ・更新日時と、ゲインとピーク
/// （変換後のファイルのタグから読んだ値）を書き換え、見つかる曲に戻す。お気に入り・再生回数・
/// プレイリストへの登録と、タイトルなどのタグの内容は変えない（タグは、変換後のファイルへ写してある）。
/// @param file - 変換後のファイルから読んだ内容
pub fn replace_track_file(
    conn: &Connection,
    track_id: &str,
    file: &Track,
    file_modified_at: Option<i64>,
) -> AppResult<()> {
    let rows_affected = conn
        .execute(
            "UPDATE tracks SET file_path = ?2, file_name = ?3, format = ?4, bitrate = ?5,
                 sample_rate = ?6, duration = ?7, file_size = ?8, file_modified_at = ?9,
                 replay_gain_track_gain = ?10, replay_gain_track_peak = ?11,
                 replay_gain_album_gain = ?12, replay_gain_album_peak = ?13,
                 updated_at = ?14, embedded_art = ?15, embedded_lyrics = ?16,
                 folder_art = NULL, lyrics_file = NULL, missing_since = NULL
             WHERE id = ?1",
            rusqlite::params![
                track_id,
                file.file_path,
                file.file_name,
                file.format,
                file.bitrate,
                file.sample_rate,
                file.duration,
                file.file_size,
                file_modified_at,
                file.replay_gain.track_gain,
                file.replay_gain.track_peak,
                file.replay_gain.album_gain,
                file.replay_gain.album_peak,
                file.updated_at,
                file.embedded.art,
                file.embedded.lyrics,
            ],
        )
        .map_err(db_error("トラックのファイルの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!(
            "トラックが見つかりません: {}",
            track_id
        )));
    }
    Ok(())
}

/// 音量の情報が欠けている曲の数（見つからない曲を除く）
///
/// 曲のゲインがない曲と、アルバムのタグがあるのにアルバムのゲインがない曲を数える
/// （「タグのない曲」の解析で、ゲインを書く曲。`loudness_scan::plan_units`と同じ考え方）。
pub fn count_tracks_without_replay_gain(conn: &Connection) -> AppResult<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM tracks
         WHERE missing_since IS NULL AND cue_source IS NULL
           AND (replay_gain_track_gain IS NULL
                OR (album IS NOT NULL AND album != '' AND replay_gain_album_gain IS NULL))",
        [],
        |row| row.get(0),
    )
    .map_err(db_error("曲数の取得"))
}

/// 音量の正規化に使うゲインとピークを記録する（ラウドネスを解析して、ファイルのタグへ書き込んだ後）
///
/// 渡した4つの値で置き換える（ファイルのタグから読み直した値を渡す）。再生統計と同じく、
/// `updated_at`は変えない（`updated_at`は、曲の情報（編集画面の項目・評価）かファイルを変えた時だけ変える）。
pub fn set_track_replay_gain(
    conn: &Connection,
    track_id: &str,
    replay_gain: &ReplayGain,
) -> AppResult<()> {
    conn.execute(
        "UPDATE tracks SET replay_gain_track_gain = ?2, replay_gain_track_peak = ?3,
             replay_gain_album_gain = ?4, replay_gain_album_peak = ?5
         WHERE id = ?1",
        rusqlite::params![
            track_id,
            replay_gain.track_gain,
            replay_gain.track_peak,
            replay_gain.album_gain,
            replay_gain.album_peak
        ],
    )
    .map_err(db_error("音量の情報の記録"))?;
    Ok(())
}

/// ファイルのサイズと更新日時を記録する（アプリがファイルにタグを書き込んだ後）
pub fn set_track_file_state(
    conn: &Connection,
    track_id: &str,
    file_size: i64,
    file_modified_at: Option<i64>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE tracks SET file_size = ?2, file_modified_at = ?3 WHERE id = ?1",
        rusqlite::params![track_id, file_size, file_modified_at],
    )
    .map_err(db_error("ファイルの状態の記録"))?;
    Ok(())
}

/// 埋め込みのアルバムアートがあるかを記録する（アプリがファイルの画像を書き換えた後。ADR-192）
pub fn set_track_embedded_art(
    conn: &Connection,
    track_id: &str,
    embedded_art: bool,
) -> AppResult<()> {
    conn.execute(
        "UPDATE tracks SET embedded_art = ?2 WHERE id = ?1",
        rusqlite::params![track_id, embedded_art],
    )
    .map_err(db_error("アルバムアートの有無の記録"))?;
    Ok(())
}

/// 曲のフォルダにある、アルバムアート・歌詞のファイルの有無（ADR-192）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sidecars {
    /// フォルダの画像（`cover.jpg`など）
    pub folder_art: bool,
    /// 曲と同じ名前の歌詞ファイル（`.lrc`）
    pub lyrics_file: bool,
}

/// 曲のフォルダの画像・歌詞ファイルの印を確かめるための、曲の場所と今の印
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarState {
    pub id: String,
    pub file_path: String,
    /// 音声ファイルの場所（CUEシートの曲は、元の音声ファイル。ほかの曲は`file_path`と同じ）
    pub audio_path: String,
    pub is_cue: bool,
    /// 記録してある印（まだ確かめていない曲はNone）
    pub recorded: Option<Sidecars>,
}

/// すべての曲（見つからない曲を除く）の、フォルダの画像・歌詞ファイルの印（ADR-192）
pub fn find_sidecar_states(conn: &Connection) -> AppResult<Vec<SidecarState>> {
    query_rows(
        conn,
        "SELECT id, file_path, COALESCE(cue_source, file_path), cue_source IS NOT NULL,
             folder_art, lyrics_file
         FROM tracks WHERE missing_since IS NULL",
        &[],
        |row| {
            let folder_art: Option<bool> = row.get(4)?;
            let lyrics_file: Option<bool> = row.get(5)?;
            Ok(SidecarState {
                id: row.get(0)?,
                file_path: row.get(1)?,
                audio_path: row.get(2)?,
                is_cue: row.get(3)?,
                recorded: folder_art
                    .zip(lyrics_file)
                    .map(|(folder_art, lyrics_file)| Sidecars {
                        folder_art,
                        lyrics_file,
                    }),
            })
        },
    )
}

/// フォルダの画像・歌詞ファイルの印を記録する（ADR-192）
pub fn set_track_sidecars(conn: &Connection, track_id: &str, sidecars: Sidecars) -> AppResult<()> {
    conn.execute(
        "UPDATE tracks SET folder_art = ?2, lyrics_file = ?3 WHERE id = ?1",
        rusqlite::params![track_id, sidecars.folder_art, sidecars.lyrics_file],
    )
    .map_err(db_error("アルバムアート・歌詞のファイルの記録"))?;
    Ok(())
}

/// ファイルの更新日時を記録する（記録前に登録したトラックの補完用）
pub fn set_track_file_modified_at(
    conn: &Connection,
    track_id: &str,
    file_modified_at: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE tracks SET file_modified_at = ?2 WHERE id = ?1",
        rusqlite::params![track_id, file_modified_at],
    )
    .map_err(db_error("ファイルの更新日時の記録"))?;
    Ok(())
}

/// トラックを1件削除（削除された行数を返す）
///
/// ON DELETE CASCADEにより、playlist_tracksとplay_historyの関連レコードも自動削除される。
pub fn delete_track(conn: &Connection, track_id: &str) -> AppResult<usize> {
    conn.execute("DELETE FROM tracks WHERE id = ?1", [track_id])
        .map_err(db_error("トラックの削除"))
}

/// トラックをお気に入りにする・お気に入りから外す（複数のトラックをまとめて）
///
/// お気に入りにした日時も記録する（すでにお気に入りの曲は、元の日時のまま）。再生統計と同じく
/// タグには書かず、`updated_at`も変えない。
/// 見つからないトラックがある場合は`NotFound`で、1曲も変えない。
pub fn set_tracks_favorite(
    conn: &Connection,
    track_ids: &[String],
    favorite: bool,
) -> AppResult<()> {
    // 同じIDが2回渡されても、1曲として数える
    let mut unique_ids: Vec<&str> = track_ids.iter().map(String::as_str).collect();
    unique_ids.sort_unstable();
    unique_ids.dedup();

    let now = crate::datetime::now_rfc3339();
    let favorite_value = i32::from(favorite);

    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        let mut updated = 0;
        for chunk in unique_ids.chunks(TRACKS_BY_ID_CHUNK) {
            let placeholders = vec!["?"; chunk.len()].join(", ");
            // is_favoriteに値域制約はないため、0以外はすべて「お気に入り」とみなす
            let sql = format!(
                "UPDATE tracks SET
                favorited_at = CASE
                    WHEN ?1 = 0 THEN NULL
                    WHEN is_favorite != 0 AND favorited_at IS NOT NULL THEN favorited_at
                    ELSE ?2
                END,
                is_favorite = ?1
             WHERE id IN ({placeholders})"
            );
            let mut params: Vec<&dyn rusqlite::ToSql> = vec![&favorite_value, &now];
            params.extend(chunk.iter().map(|id| id as &dyn rusqlite::ToSql));
            updated += tx
                .execute(&sql, params.as_slice())
                .map_err(db_error("お気に入りの更新"))?;
        }

        if updated != unique_ids.len() {
            // 失敗として返すため、ここまでの変更は取り消される
            return Err(AppError::NotFound("トラックが見つかりません".to_string()));
        }

        Ok(())
    })
}

/// レーティングを設定（ファイルのタグへ書き込んだ後に、同じ値を記録する）
///
/// 対象トラックが存在しない場合はエラーを返す。
pub fn set_track_rating(conn: &Connection, track_id: &str, rating: i32) -> AppResult<()> {
    let now = crate::datetime::now_rfc3339();

    let rows_affected = conn
        .execute(
            "UPDATE tracks SET rating = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![rating, now, track_id],
        )
        .map_err(db_error("レーティングの更新"))?;

    if rows_affected == 0 {
        return Err(AppError::NotFound(
            "指定されたトラックが見つかりません".to_string(),
        ));
    }

    Ok(())
}

/// 再生回数をインクリメントして再生履歴に追加し、新しい再生回数を返す
///
/// 再生回数は上限（`MAX_PLAY_COUNT`）で止める（再生履歴には追加する）。再生統計だけの変更のため、
/// `updated_at`は変えない（スキップ回数・お気に入りと同じ）。
/// 2つの書き込みは1つのトランザクションで行い、片方だけを記録しない。
pub fn increment_track_play_count(
    conn: &Connection,
    track_id: &str,
) -> AppResult<crate::models::PlayCountUpdate> {
    let now = crate::datetime::now_rfc3339();

    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        // 再生回数をインクリメントし、更新後の値をそのまま受け取る
        let new_count: i32 = tx
            .query_row(
                "UPDATE tracks SET
                play_count = MIN(play_count + 1, ?3),
                last_played_at = ?1
             WHERE id = ?2
             RETURNING play_count",
                rusqlite::params![now, track_id, MAX_PLAY_COUNT],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error("再生回数の更新"))?
            .ok_or_else(|| AppError::NotFound("トラックが見つかりません".to_string()))?;

        // 再生履歴に追加
        tx.execute(
            "INSERT INTO play_history (track_id, played_at) VALUES (?1, ?2)",
            rusqlite::params![track_id, now],
        )
        .map_err(db_error("再生履歴の追加"))?;

        Ok(crate::models::PlayCountUpdate {
            play_count: new_count,
            last_played_at: now,
        })
    })
}

/// スキップ回数をインクリメントし、新しいスキップ回数を返す
///
/// スキップ回数は上限（`MAX_PLAY_COUNT`）で止める。再生統計だけの変更のため、`updated_at`は変えない。
pub fn increment_track_skip_count(conn: &Connection, track_id: &str) -> AppResult<i32> {
    conn.query_row(
        "UPDATE tracks SET skip_count = MIN(skip_count + 1, ?2)
         WHERE id = ?1
         RETURNING skip_count",
        rusqlite::params![track_id, MAX_PLAY_COUNT],
        |row| row.get(0),
    )
    .optional()
    .map_err(db_error("スキップ回数の更新"))?
    .ok_or_else(|| AppError::NotFound("トラックが見つかりません".to_string()))
}

/// 曲の再生の記録を読む（ライブラリにない曲は`None`）
fn find_play_stats(conn: &Connection, track_id: &str) -> AppResult<Option<PlayStats>> {
    conn.prepare_cached("SELECT play_count, skip_count, last_played_at FROM tracks WHERE id = ?1")
        .and_then(|mut stmt| {
            stmt.query_row([track_id], |row| {
                Ok(PlayStats {
                    play_count: row.get(0)?,
                    skip_count: row.get(1)?,
                    last_played_at: row.get(2)?,
                })
            })
            .optional()
        })
        .map_err(db_error("再生回数の取得"))
}

/// 曲の再生の記録を書く（再生統計だけの変更のため、`updated_at`は変えない）
fn write_play_stats(conn: &Connection, track_id: &str, stats: &PlayStats) -> AppResult<()> {
    conn.prepare_cached(
        "UPDATE tracks SET play_count = ?1, skip_count = ?2, last_played_at = ?3 WHERE id = ?4",
    )
    .and_then(|mut stmt| {
        stmt.execute(rusqlite::params![
            stats.play_count,
            stats.skip_count,
            stats.last_played_at,
            track_id
        ])
    })
    .map_err(db_error("再生回数の更新"))?;
    Ok(())
}

/// 再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す（ADR-183）
///
/// 再生履歴は消さない。もとから再生もスキップもしていない曲は、結果に入れない。見つからない曲が
/// あれば`NotFound`で、1曲も変えない。
pub fn reset_play_stats(conn: &Connection, track_ids: &[String]) -> AppResult<RemovedPlays> {
    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        let mut changes = Vec::new();
        for track_id in track_ids {
            let before = find_play_stats(tx, track_id)?
                .ok_or_else(|| AppError::NotFound("トラックが見つかりません".to_string()))?;
            let after = PlayStats::default();
            // 同じIDが2回渡された時の2回目も、ここで飛ばす
            if before == after {
                continue;
            }
            write_play_stats(tx, track_id, &after)?;
            changes.push(PlayStatsChange {
                track_id: track_id.clone(),
                before,
                after,
            });
        }
        Ok(RemovedPlays {
            entries: Vec::new(),
            changes,
        })
    })
}

/// 再生履歴を消し、その分の再生回数を減らす（その再生を、なかったことにする。ADR-183）
///
/// - 再生回数は、曲の履歴を新しい方から再生回数の数だけ数えたものとみなし、その中で消した件数だけ
///   減らす。再生回数をリセットした後に、リセットの前の履歴を消しても、リセットの後の回数は減らない
///   （履歴より回数が多い曲（XMLから取り込んだ回数など）は、消した件数だけ減る）
/// - 最後に再生した日時は、その再生を消した時だけ、残る履歴の新しい日時にする（なければ値なし）
/// - スキップ回数は変えない
///
/// すでにない履歴は飛ばす。
pub fn delete_play_history(conn: &Connection, ids: &[PlayHistoryId]) -> AppResult<RemovedPlays> {
    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        let database = db_error("再生履歴の削除");
        // 曲ごとの、消す履歴
        let mut deleted: BTreeMap<String, BTreeMap<i64, PlayHistoryEntry>> = BTreeMap::new();
        {
            let mut select = tx
                .prepare("SELECT id, track_id, played_at FROM play_history WHERE id = ?1")
                .map_err(database)?;
            for id in ids {
                let entry = select
                    .query_row([id.0], map_play_history_row)
                    .optional()
                    .map_err(database)?;
                if let Some(entry) = entry {
                    deleted
                        .entry(entry.track_id.clone())
                        .or_default()
                        .insert(entry.id, entry);
                }
            }
        }

        let mut removed = RemovedPlays::default();
        for (track_id, entries) in deleted {
            let change = delete_track_plays(tx, &track_id, &entries)?;
            removed.changes.extend(change);
            removed.entries.extend(entries.into_values());
        }
        Ok(removed)
    })
}

/// 1曲の再生履歴を消し、曲の再生の記録が変われば、変える前と後の値を返す（`delete_play_history`の1曲分）
fn delete_track_plays(
    conn: &Connection,
    track_id: &str,
    entries: &BTreeMap<i64, PlayHistoryEntry>,
) -> AppResult<Option<PlayStatsChange>> {
    let database = db_error("再生履歴の削除");
    // 履歴の曲は、外部キーで必ずある
    let Some(before) = find_play_stats(conn, track_id)? else {
        return Ok(None);
    };

    // 再生回数に数えている履歴（新しい方から、再生回数の数だけ）のうち、消す件数
    let counted_ids: Vec<i64> = conn
        .prepare_cached(
            "SELECT id FROM play_history WHERE track_id = ?1
             ORDER BY played_at DESC, id DESC LIMIT ?2",
        )
        .and_then(|mut stmt| {
            // 負の値（壊れたDB）は、SQLiteでは「上限なし」になるため、0にする
            stmt.query_map(
                rusqlite::params![track_id, before.play_count.max(0)],
                |row| row.get(0),
            )?
            .collect()
        })
        .map_err(database)?;
    let deleted_count = counted_ids
        .iter()
        .filter(|id| entries.contains_key(id))
        .count();

    let mut delete = conn
        .prepare_cached("DELETE FROM play_history WHERE id = ?1")
        .map_err(database)?;
    for id in entries.keys() {
        delete.execute([id]).map_err(database)?;
    }

    // 数えている履歴は、多くても再生回数の数だけのため、負にならない
    let play_count = before.play_count - i32::try_from(deleted_count).unwrap_or(0);
    let is_last_play_deleted = entries
        .values()
        .any(|entry| before.last_played_at.as_ref() == Some(&entry.played_at));
    let last_played_at = if !is_last_play_deleted {
        before.last_played_at.clone()
    } else if play_count == 0 {
        // 残る履歴は、リセットの前のもの
        None
    } else {
        conn.prepare_cached("SELECT MAX(played_at) FROM play_history WHERE track_id = ?1")
            .and_then(|mut stmt| stmt.query_row([track_id], |row| row.get(0)))
            .map_err(database)?
    };

    let after = PlayStats {
        play_count,
        skip_count: before.skip_count,
        last_played_at,
    };
    if after == before {
        return Ok(None);
    }
    write_play_stats(conn, track_id, &after)?;
    Ok(Some(PlayStatsChange {
        track_id: track_id.to_string(),
        before,
        after,
    }))
}

/// 取り消した再生を、元に戻す（通知の「元に戻す」。ADR-183）
///
/// 取り消した後に再生・スキップした分は、残して足し合わせる（減らした回数を、今の回数に足す。
/// 最後に再生した日時は、新しい方）。ライブラリにもうない曲と、すでにある履歴は飛ばす。
/// 戻した曲の、変える前と後の値を返す。
pub fn restore_plays(conn: &Connection, removed: &RemovedPlays) -> AppResult<Vec<PlayStatsChange>> {
    crate::db::atomically(conn, db_error("トランザクション"), |tx| {
        {
            let database = db_error("再生履歴の復元");
            let mut insert = tx
                .prepare(
                    "INSERT OR IGNORE INTO play_history (id, track_id, played_at)
                     SELECT ?1, id, ?3 FROM tracks WHERE id = ?2",
                )
                .map_err(database)?;
            for entry in &removed.entries {
                insert
                    .execute(rusqlite::params![entry.id, entry.track_id, entry.played_at])
                    .map_err(database)?;
            }
        }

        let mut changes = Vec::new();
        for change in &removed.changes {
            let Some(current) = find_play_stats(tx, &change.track_id)? else {
                continue;
            };
            let restored = PlayStats {
                play_count: restored_count(
                    current.play_count,
                    change.before.play_count,
                    change.after.play_count,
                ),
                skip_count: restored_count(
                    current.skip_count,
                    change.before.skip_count,
                    change.after.skip_count,
                ),
                last_played_at: newer_stored(
                    current.last_played_at.clone(),
                    change.before.last_played_at.clone(),
                ),
            };
            write_play_stats(tx, &change.track_id, &restored)?;
            changes.push(PlayStatsChange {
                track_id: change.track_id.clone(),
                before: current,
                after: restored,
            });
        }
        Ok(changes)
    })
}

/// 減らした分（`before - after`）を、今の回数に足す（上限で止める）
fn restored_count(current: i32, before: i32, after: i32) -> i32 {
    current.saturating_add(before.saturating_sub(after).max(0))
}

/// DBに保存する日時のうち、新しい方（片方しかなければ、その値）
fn newer_stored(a: Option<String>, b: Option<String>) -> Option<String> {
    let parsed = |value: &Option<String>| value.as_deref().and_then(crate::datetime::parse_stored);
    if parsed(&b) > parsed(&a) { b } else { a }
}

/// 再生履歴をすべて消し、消した件数を返す（再生回数・最後に再生した日時は変えない。ADR-183）
pub fn clear_play_history(conn: &Connection) -> AppResult<usize> {
    conn.execute("DELETE FROM play_history", [])
        .map_err(db_error("再生履歴の削除"))
}

/// ユニークなアーティスト一覧を取得（複数ある曲は、それぞれの値）
pub fn find_unique_artists(conn: &Connection) -> AppResult<Vec<String>> {
    find_unique_values(conn, "artist").map(split_unique_values)
}

/// ユニークなアルバム一覧を取得
pub fn find_unique_albums(conn: &Connection) -> AppResult<Vec<String>> {
    find_unique_values(conn, "album")
}

/// ユニークなジャンル一覧を取得（複数ある曲は、それぞれの値）
pub fn find_unique_genres(conn: &Connection) -> AppResult<Vec<String>> {
    find_unique_values(conn, "genre").map(split_unique_values)
}

/// 複数の値を持つ項目の文字列の一覧を、値ごとに分けて、重複を除いて並べる
fn split_unique_values(texts: Vec<String>) -> Vec<String> {
    let mut values: Vec<String> = texts
        .iter()
        .flat_map(|text| crate::multi_value::split(text))
        .collect();
    values.sort();
    values.dedup();
    values
}

/// 指定カラムのユニーク値一覧を取得する共通ヘルパー
fn find_unique_values(conn: &Connection, column: &str) -> AppResult<Vec<String>> {
    let sql = format!(
        "SELECT DISTINCT {} FROM tracks WHERE {} IS NOT NULL ORDER BY {}",
        column, column, column
    );

    let mut stmt = conn.prepare(&sql).map_err(db_error("クエリの準備"))?;

    let values = stmt
        .query_map([], |row| row.get(0))
        .map_err(db_error("クエリの実行"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error("結果の取得"))?;

    Ok(values)
}

#[cfg(test)]
mod tests;
