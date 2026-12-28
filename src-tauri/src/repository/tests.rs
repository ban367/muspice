//! `repository`のテスト（行数が多いため、別のファイルに置く。ADR-168）

use super::*;
use crate::models::VARIOUS_ARTISTS;
use rusqlite::Connection;

/// テスト用のインメモリDBを作成してスキーマを適用
fn setup_test_db() -> Connection {
    crate::db::open_in_memory()
}

/// テスト用のトラックをDBに挿入
fn insert_test_track(
    conn: &Connection,
    id: &str,
    title: &str,
    artist: &str,
    album: &str,
    genre: &str,
) {
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, title, artist, album, genre, year, format, file_size, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 2024, 'mp3', 1000, datetime('now'), datetime('now'))",
            rusqlite::params![
                id,
                format!("/test/{}.mp3", id),
                format!("{}.mp3", id),
                title,
                artist,
                album,
                genre
            ],
        )
        .expect("failed to insert a test track");
}

#[test]
fn test_track_details_are_stored_searched_and_read_with_analysis() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "クラシック");
    conn.execute("UPDATE tracks SET duration = 300 WHERE id = 't1'", [])
        .unwrap();

    // 編集画面の保存で、作曲者・グループ・コメント・BPMも記録する
    let metadata = Metadata {
        title: Some("曲".to_string()),
        composer: Some("ベートーヴェン".to_string()),
        grouping: Some("交響曲".to_string()),
        comment: Some("  ".to_string()),
        bpm: Some(96),
        ..Default::default()
    };
    update_track_metadata(&conn, "t1", &metadata).unwrap();
    let details = find_track_by_id(&conn, "t1").unwrap().details;
    assert_eq!(details.composer.as_deref(), Some("ベートーヴェン"));
    assert_eq!(details.grouping.as_deref(), Some("交響曲"));
    // 空白だけのコメントは、ないものとして記録する
    assert_eq!(details.comment, None);
    assert_eq!(details.bpm, Some(96));

    // 作曲者でも探せる（索引は、作曲者の変更で更新する）
    let found = search_tracks_by_query(&conn, "ベートーヴェン").unwrap();
    assert_eq!(
        found.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["t1"]
    );

    // 一括編集でも、値のある項目だけを変える
    let partial = Metadata {
        composer: Some("ブラームス".to_string()),
        ..Default::default()
    };
    update_track_metadata_partial(&conn, "t1", &partial, "2026-11-20T00:00:00Z").unwrap();
    let details = find_track_by_id(&conn, "t1").unwrap().details;
    assert_eq!(details.composer.as_deref(), Some("ブラームス"));
    assert_eq!(details.bpm, Some(96));

    // 曲の解析の結果（同じ長さの時だけ。キーは主音＋短調なら12）
    conn.execute(
            "INSERT INTO track_analysis (track_id, duration, bpm, key_pitch_class, key_mode, failed, analyzed_at)
             VALUES ('t1', 300, 127.5, 9, 1, 0, '2026-11-20T00:00:00Z')",
            [],
        )
        .unwrap();
    let details = find_track_by_id(&conn, "t1").unwrap().details;
    assert_eq!(details.analyzed_bpm, Some(127.5));
    assert_eq!(details.analyzed_key, Some(21));
    // 解析の後に長さが変わった曲は、解析していないものとして扱う
    conn.execute("UPDATE tracks SET duration = 301 WHERE id = 't1'", [])
        .unwrap();
    let details = find_track_by_id(&conn, "t1").unwrap().details;
    assert_eq!((details.analyzed_bpm, details.analyzed_key), (None, None));
}

#[test]
fn test_find_all_tracks_empty() {
    let conn = setup_test_db();
    let tracks = find_all_tracks(&conn).unwrap();
    assert!(tracks.is_empty());
}

#[test]
fn test_find_transfer_tracks_orders_by_album_and_track_number() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲2", "B", "アルバム", "ロック");
    insert_test_track(&conn, "t2", "曲1", "B", "アルバム", "ロック");
    insert_test_track(&conn, "t3", "曲", "A", "アルバム", "ロック");
    conn.execute("UPDATE tracks SET track_number = 2 WHERE id = 't1'", [])
        .unwrap();
    conn.execute(
        "UPDATE tracks SET track_number = 1, duration = 200 WHERE id = 't2'",
        [],
    )
    .unwrap();

    let tracks = find_transfer_tracks(&conn).unwrap();

    let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["t3", "t2", "t1"]);
    assert_eq!(tracks[1].file_path, "/test/t2.mp3");
    assert_eq!(tracks[1].track_number, Some(1));
    assert_eq!(tracks[1].duration, Some(200));
}

#[test]
fn test_find_recent_album_tracks_takes_first_track_of_each_album() {
    let conn = setup_test_db();
    insert_test_track(&conn, "old-2", "曲2", "A", "古いアルバム", "ロック");
    insert_test_track(&conn, "old-1", "曲1", "A", "古いアルバム", "ロック");
    insert_test_track(&conn, "new-2", "曲2", "B", "新しいアルバム", "ロック");
    insert_test_track(&conn, "new-1", "曲1", "B", "新しいアルバム", "ロック");
    // 同じ名前でも、アーティストが違えば別のアルバム
    insert_test_track(&conn, "other", "曲", "C", "古いアルバム", "ロック");
    insert_test_track(&conn, "gone", "曲", "D", "見つからない", "ロック");
    conn.execute_batch(
            "UPDATE tracks SET track_number = 2 WHERE id IN ('old-2', 'new-2');
             UPDATE tracks SET track_number = 1 WHERE id IN ('old-1', 'new-1');
             UPDATE tracks SET created_at = '2026-01-01' WHERE id LIKE 'old-%';
             UPDATE tracks SET created_at = '2026-01-02' WHERE id = 'other';
             UPDATE tracks SET created_at = '2026-03-01' WHERE id LIKE 'new-%';
             UPDATE tracks SET created_at = '2026-04-01', missing_since = '2026-04-02' WHERE id = 'gone';",
        )
        .unwrap();

    let ids = |limit| -> Vec<String> {
        find_recent_album_tracks(&conn, limit)
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect()
    };
    assert_eq!(ids(5), ["new-1", "other", "old-1"]);
    assert_eq!(ids(1), ["new-1"]);
}

/// アルバムのない曲は、アルバムの例に出さない。最初の曲は、ディスク番号のない曲を1枚目として決める
#[test]
fn test_find_recent_album_tracks_skips_tracks_without_album() {
    let conn = setup_test_db();
    insert_test_track(&conn, "disc2", "曲", "A", "アルバム", "ロック");
    insert_test_track(&conn, "disc1", "曲", "A", "アルバム", "ロック");
    insert_test_track(&conn, "single", "曲", "A", "", "ロック");
    conn.execute_batch(
        "UPDATE tracks SET album = NULL, created_at = '2026-05-01' WHERE id = 'single';
             UPDATE tracks SET disc_number = 2, track_number = 1 WHERE id = 'disc2';
             UPDATE tracks SET disc_number = NULL, track_number = 2 WHERE id = 'disc1';",
    )
    .unwrap();

    let ids: Vec<String> = find_recent_album_tracks(&conn, 5)
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, ["disc1"]);
}

/// ライブラリのXMLから取り込む項目の読み書き（お気に入りにした日時は、初めてお気に入りにした時だけ）
#[test]
fn test_track_stats_round_trip() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    let before = find_track_by_id(&conn, "t1").unwrap();
    let favorited_at = |conn: &Connection| -> Option<String> {
        conn.query_row(
            "SELECT favorited_at FROM tracks WHERE id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };

    let stats = crate::library_xml::TrackStats {
        play_count: 12,
        skip_count: 3,
        last_played_at: Some("2026-02-01T00:00:00+00:00".to_string()),
        created_at: "2025-01-01T00:00:00+00:00".to_string(),
        is_favorite: true,
    };
    update_track_stats(&conn, "t1", &stats).unwrap();
    assert_eq!(find_track_stats(&conn).unwrap()["t1"], stats);
    let first = favorited_at(&conn).expect("the favorited time should be recorded");

    // すでにお気に入りなら、日時を変えない。お気に入りでない値では、お気に入りを外さない
    update_track_stats(&conn, "t1", &stats).unwrap();
    assert_eq!(favorited_at(&conn), Some(first.clone()));
    let not_favorite = crate::library_xml::TrackStats {
        is_favorite: false,
        ..stats.clone()
    };
    update_track_stats(&conn, "t1", &not_favorite).unwrap();
    assert!(find_track_stats(&conn).unwrap()["t1"].is_favorite);
    assert_eq!(favorited_at(&conn), Some(first));

    // 再生統計と同じく、`updated_at`は変えない
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().updated_at,
        before.updated_at
    );
}

/// 形式を変換したファイルへの入れ替え: ファイルの項目だけを変え、お気に入り・再生回数・タグの内容は残す
#[test]
fn test_replace_track_file() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    conn.execute(
        "UPDATE tracks SET is_favorite = 1, play_count = 5, missing_since = '2026-01-01'
             WHERE id = 't1'",
        [],
    )
    .unwrap();
    let mut file = find_track_by_id(&conn, "t1").unwrap();
    file.file_path = "/test/t1.m4a".to_string();
    file.file_name = "t1.m4a".to_string();
    file.format = "m4a".to_string();
    file.bitrate = Some(256);
    file.file_size = 2000;
    file.title = Some("ファイルのタイトル".to_string());
    file.replay_gain = ReplayGain {
        track_gain: Some(-5.0),
        track_peak: Some(0.9),
        ..ReplayGain::default()
    };
    file.updated_at = "2026-06-01T00:00:00+00:00".to_string();

    replace_track_file(&conn, "t1", &file, Some(1_700_000_000)).unwrap();

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.file_path, "/test/t1.m4a");
    assert_eq!(
        (track.format.as_str(), track.file_size, track.bitrate),
        ("m4a", 2000, Some(256))
    );
    assert_eq!(track.replay_gain, file.replay_gain);
    assert!(!track.is_missing);
    assert!(track.is_favorite);
    assert_eq!(track.play_count, 5);
    assert_eq!(track.title.as_deref(), Some("曲A"));
    assert!(matches!(
        replace_track_file(&conn, "missing", &file, None),
        Err(AppError::NotFound(_))
    ));
}

/// ゲインとピークを記録する（4つの値で置き換え、`updated_at`は変えない）
#[test]
fn test_set_track_replay_gain() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    let before = find_track_by_id(&conn, "t1").unwrap();
    let values = ReplayGain {
        track_gain: Some(-6.5),
        track_peak: Some(0.0),
        album_gain: Some(-7.0),
        album_peak: Some(0.95),
    };

    set_track_replay_gain(&conn, "t1", &values).unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.replay_gain, values);
    assert_eq!(track.updated_at, before.updated_at);

    set_track_replay_gain(&conn, "t1", &ReplayGain::default()).unwrap();
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().replay_gain,
        ReplayGain::default()
    );
}

#[test]
fn test_find_all_tracks() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");

    let tracks = find_all_tracks(&conn).unwrap();
    assert_eq!(tracks.len(), 2);
}

#[test]
fn test_find_track_by_id() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.id, "t1");
    assert_eq!(track.title, Some("曲A".to_string()));
}

/// CUEシートの曲は、元の音声ファイル・範囲を持ち、ファイルを書き換える操作を断る（ADR-123）
#[test]
fn test_cue_tracks_keep_their_source_and_reject_file_writes() {
    let conn = setup_test_db();
    let create_test_track = |id: &str, path: &str| Track {
        title: Some("曲".to_string()),
        format: "FLAC".to_string(),
        ..crate::test_support::track(id, path)
    };
    let mut track = create_test_track("cue-1", "/Music/Album.cue#01");
    track.cue = Some(TrackCue {
        source: "/Music/Album.flac".to_string(),
        start: 0,
        end: Some(75 * 200),
    });
    insert_track(&conn, &track, None).unwrap();
    let normal = create_test_track("normal", "/Music/song.mp3");
    insert_track(&conn, &normal, None).unwrap();

    let stored = find_track_by_id(&conn, "cue-1").unwrap();
    assert_eq!(stored.cue, track.cue);
    assert!(find_track_by_id(&conn, "normal").unwrap().cue.is_none());
    assert_eq!(
        find_audio_path_by_track_id(&conn, "cue-1")
            .unwrap()
            .as_deref(),
        Some("/Music/Album.flac")
    );
    assert_eq!(
        find_audio_path_by_track_id(&conn, "normal")
            .unwrap()
            .as_deref(),
        Some("/Music/song.mp3")
    );
    assert!(is_cue_track(&conn, "cue-1").unwrap());
    assert!(!is_cue_track(&conn, "normal").unwrap());
    assert!(ensure_no_cue_tracks(&conn, &["normal".to_string()]).is_ok());
    assert!(matches!(
        ensure_no_cue_tracks(&conn, &["normal".to_string(), "cue-1".to_string()]),
        Err(AppError::Validation(_))
    ));

    // 読み直しても、評価（データベースだけに持つ）は変えない
    set_track_rating(&conn, "cue-1", 8).unwrap();
    update_track_by_file_path(&conn, &track, None).unwrap();
    assert_eq!(find_track_by_id(&conn, "cue-1").unwrap().rating, 8);

    // フォルダの付け替えでは、音声ファイルの場所も付け替える
    replace_track_path_prefix(&conn, "/Music/", "/Moved/").unwrap();
    let moved = find_track_by_id(&conn, "cue-1").unwrap();
    assert_eq!(moved.file_path, "/Moved/Album.cue#01");
    assert_eq!(moved.cue.unwrap().source, "/Moved/Album.flac");
    assert!(find_track_by_id(&conn, "normal").unwrap().cue.is_none());

    // 移動の先に結び付ける時は、新しい音声ファイルと区切りにする
    mark_track_missing(&conn, "cue-1", "2026-01-02T00:00:00Z").unwrap();
    let relinked_cue = TrackCue {
        source: "/Other/Album.wav".to_string(),
        start: 75,
        end: None,
    };
    relink_track(
        &conn,
        "cue-1",
        "/Other/Album.cue#01",
        "Album.cue#01",
        Some(5),
        Some(&relinked_cue),
    )
    .unwrap();
    let relinked = find_track_by_id(&conn, "cue-1").unwrap();
    assert!(!relinked.is_missing);
    assert_eq!(relinked.cue, Some(relinked_cue));
    assert_eq!(relinked.rating, 8);
    // ふつうのファイルに結び付けると、CUEシートの曲ではなくなる
    relink_track(&conn, "cue-1", "/Other/Album.wav", "Album.wav", None, None).unwrap();
    assert!(find_track_by_id(&conn, "cue-1").unwrap().cue.is_none());
}

#[test]
fn test_find_tracks_by_ids_returns_existing_tracks() {
    let conn = setup_test_db();
    // 1回のクエリの上限（500件）を超える数でも、まとめて取得できる
    let ids: Vec<String> = (0..1_200).map(|i| format!("track-{i}")).collect();
    for id in &ids {
        insert_test_track(&conn, id, "曲", "アーティスト", "アルバム", "ジャンル");
    }
    let mut requested = ids.clone();
    requested.push("missing".to_string());

    let tracks = find_tracks_by_ids(&conn, &requested).unwrap();

    assert_eq!(tracks.len(), 1_200);
    assert_eq!(tracks["track-1199"].file_name, "track-1199.mp3");
    assert!(!tracks.contains_key("missing"));
    assert!(find_tracks_by_ids(&conn, &[]).unwrap().is_empty());
}

#[test]
fn test_find_track_by_id_not_found() {
    let conn = setup_test_db();
    let result = find_track_by_id(&conn, "nonexistent");
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("見つかりません"));
}

#[test]
fn test_search_matches_each_field() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "夜に駆ける", "YOASOBI", "THE BOOK", "J-POP");
    insert_test_track(&conn, "t2", "群青", "YOASOBI", "THE BOOK 2", "J-POP");
    insert_test_track(&conn, "t3", "Lemon", "米津玄師", "BOOTLEG", "Rock");

    // アーティスト名で検索
    let tracks = search_tracks_by_query(&conn, "YOASOBI").unwrap();
    assert_eq!(tracks.len(), 2);

    // タイトルで検索
    let tracks = search_tracks_by_query(&conn, "Lemon").unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].artist, Some("米津玄師".to_string()));

    // アルバム・ジャンルで検索
    assert_eq!(search_tracks_by_query(&conn, "BOOTLEG").unwrap().len(), 1);
    assert_eq!(search_tracks_by_query(&conn, "J-POP").unwrap().len(), 2);

    // 空の検索語は何も返さない
    assert!(search_tracks_by_query(&conn, "  ").unwrap().is_empty());
}

#[test]
fn test_search_matches_in_the_middle_of_words() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "First Love",
        "宇多田ヒカル",
        "First Love",
        "J-POP",
    );
    insert_test_track(&conn, "t2", "Hey Jude", "The Beatles", "1", "Rock");
    insert_test_track(&conn, "t3", "夜に駆ける", "YOASOBI", "THE BOOK", "J-POP");

    // 区切りのない日本語の途中（3文字以上: 索引で探す）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ヒカル").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "駆ける").unwrap()),
        ["t3"]
    );
    // 単語の先頭・途中
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "beat").unwrap()),
        ["t2"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "atle").unwrap()),
        ["t2"]
    );
    // 3文字未満の検索語（索引では探せないため、走査する）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "宇多").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "夜").unwrap()),
        ["t3"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ey").unwrap()),
        ["t2"]
    );
    // 項目をまたいだ一致は起こさない（タイトルの終わりとアーティストの始まり）
    assert!(search_tracks_by_query(&conn, "judethe").unwrap().is_empty());
    assert!(search_tracks_by_query(&conn, "ey").unwrap().len() == 1);
    assert!(search_tracks_by_query(&conn, "eth").unwrap().is_empty());
}

#[test]
fn test_search_ignores_case_width_and_kana() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "First Love",
        "宇多田ヒカル",
        "First Love",
        "J-POP",
    );
    insert_test_track(&conn, "t2", "ｶﾌﾞﾄﾑｼ", "ａｉｋｏ", "桜の木の下", "J-POP");
    insert_test_track(
        &conn,
        "t3",
        "さくら",
        "ケツメイシ",
        "ケツノポリス4",
        "J-POP",
    );

    // 大文字と小文字
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "FIRST love").unwrap()),
        ["t1"]
    );
    // ひらがなとカタカナ（どちらで入力しても、どちらで書かれた曲も見つかる）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ひかる").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "サクラ").unwrap()),
        ["t3"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "けつめいし").unwrap()),
        ["t3"]
    );
    // 全角と半角（タグが全角の英字・半角のカタカナ）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "aiko").unwrap()),
        ["t2"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "カブトムシ").unwrap()),
        ["t2"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "かぶと").unwrap()),
        ["t2"]
    );
    // 検索語が全角の英字・半角のカタカナ
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ｆｉｒｓｔ").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ﾋｶﾙ").unwrap()),
        ["t1"]
    );
    // 2文字（走査）でも同じ
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ＡＩ").unwrap()),
        ["t2"]
    );
}

#[test]
fn test_search_requires_all_terms() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "Help!", "The Beatles", "Help!", "Rock");
    insert_test_track(&conn, "t2", "Hey Jude", "The Beatles", "1", "Rock");
    insert_test_track(&conn, "t3", "Help Me", "Other", "Album", "Pop");

    // 空白で区切った語を、すべて含む曲（項目が違ってもよい）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "beatles help").unwrap()),
        ["t1"]
    );
    // 全角の空白でも区切る。3文字未満の語が混ざる場合は、すべての語を走査で探す
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "beatles　he").unwrap()).len(),
        2
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "he me").unwrap()),
        ["t3"]
    );
    assert!(
        search_tracks_by_query(&conn, "beatles other")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn test_escape_like_pattern() {
    assert_eq!(escape_like_pattern("normal"), "normal");
    assert_eq!(escape_like_pattern("50%"), "50\\%");
    assert_eq!(escape_like_pattern("a_b"), "a\\_b");
    assert_eq!(escape_like_pattern("a\\b"), "a\\\\b");
}

/// 検索語の記号が、ワイルドカードや全文検索の構文として解釈されないことを検証する
#[test]
fn test_search_treats_symbols_literally() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "50%OFF",
        "アーティストX",
        "アルバム1",
        "ロック",
    );
    insert_test_track(
        &conn,
        "t2",
        "50XOFF",
        "アーティストY",
        "アルバム2",
        "ロック",
    );
    insert_test_track(&conn, "t3", "a_b", "アーティストZ", "アルバム3", "ロック");
    insert_test_track(&conn, "t4", "axb", "アーティストW", "アルバム4", "ロック");
    insert_test_track(
        &conn,
        "t5",
        "Rock \"n\" Roll",
        "AC-DC",
        "NOT OR AND",
        "ロック",
    );

    // `%`はリテラルとして扱われ、"50XOFF"にはマッチしない（索引・走査のどちらでも）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "50%O").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "0%").unwrap()),
        ["t1"]
    );
    // `_`もリテラルとして扱われ、"axb"にはマッチしない
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "a_b").unwrap()),
        ["t3"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "_b").unwrap()),
        ["t3"]
    );
    // 通常の検索語は部分一致する
    assert_eq!(search_tracks_by_query(&conn, "OFF").unwrap().len(), 2);

    // 全文検索の演算子・記号・二重引用符も、文字として探す
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "AC-DC").unwrap()),
        ["t5"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "NOT OR AND").unwrap()),
        ["t5"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "NOT AND").unwrap()),
        ["t5"]
    );
    assert!(
        search_tracks_by_query(&conn, "NOT roll*")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "\"n\" roll").unwrap()),
        ["t5"]
    );
    assert!(search_tracks_by_query(&conn, "roll*").unwrap().is_empty());
    assert!(
        search_tracks_by_query(&conn, "text:rock")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn test_search_finds_titles_with_apostrophes_and_quotes() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "Don't Stop Me Now", "Queen", "Jazz", "ロック");
    insert_test_track(
        &conn,
        "t2",
        "Dont Panic",
        "Coldplay",
        "Parachutes",
        "ロック",
    );
    insert_test_track(&conn, "t3", "\"Heroes\"", "David Bowie", "Heroes", "ロック");

    // アポストロフィを含む語（3文字以上は索引、3文字未満は走査）
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "don't").unwrap()),
        ["t1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "n'").unwrap()),
        ["t1"]
    );
    // 引用符を含む語
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "\"heroes\"").unwrap()),
        ["t3"]
    );
    // 記号を取り除かないため、記号のない曲名とは区別される
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "dont").unwrap()),
        ["t2"]
    );
    // SQLの記号も、文字として探す（どの曲にも一致せず、表も変わらない）
    assert!(
        search_tracks_by_query(&conn, "'; DROP TABLE tracks; --")
            .unwrap()
            .is_empty()
    );
    assert_eq!(find_all_tracks(&conn).unwrap().len(), 3);
}

#[test]
fn test_search_follows_updates_and_deletes() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "古いタイトル",
        "アーティスト",
        "アルバム",
        "ロック",
    );

    conn.execute(
        "UPDATE tracks SET title = '新しいタイトル' WHERE id = 't1'",
        [],
    )
    .unwrap();
    assert!(
        search_tracks_by_query(&conn, "古いタイトル")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        search_tracks_by_query(&conn, "新しいタイトル")
            .unwrap()
            .len(),
        1
    );

    // 検索の対象ではない項目の更新では、検索の結果は変わらない
    conn.execute("UPDATE tracks SET play_count = 5 WHERE id = 't1'", [])
        .unwrap();
    assert_eq!(
        search_tracks_by_query(&conn, "新しいタイトル")
            .unwrap()
            .len(),
        1
    );

    delete_track(&conn, "t1").unwrap();
    assert!(
        search_tracks_by_query(&conn, "新しいタイトル")
            .unwrap()
            .is_empty()
    );
    assert!(search_tracks_by_query(&conn, "新").unwrap().is_empty());
}

#[test]
fn test_find_file_path_by_track_id() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    let path = find_file_path_by_track_id(&conn, "t1").unwrap();
    assert_eq!(path, "/test/t1.mp3");
}

#[test]
fn test_find_favorite_tracks_newest_first() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");
    insert_test_track(&conn, "t3", "曲C", "アーティストZ", "アルバム3", "ジャズ");
    assert!(find_favorite_tracks(&conn).unwrap().is_empty());

    set_tracks_favorite(&conn, &["t1".to_string()], true).unwrap();
    // 後からお気に入りにした曲を先にする
    conn.execute(
        "UPDATE tracks SET favorited_at = '2026-01-01T00:00:00+00:00' WHERE id = 't1'",
        [],
    )
    .unwrap();
    set_tracks_favorite(&conn, &["t3".to_string()], true).unwrap();

    let tracks = find_favorite_tracks(&conn).unwrap();
    assert_eq!(track_ids(&tracks), vec!["t3", "t1"]);
    assert!(tracks.iter().all(|track| track.is_favorite));
}

#[test]
fn test_find_favorite_tracks_keeps_album_order_for_tracks_favorited_together() {
    let conn = setup_test_db();
    for (id, title) in [("t1", "曲C"), ("t2", "曲A"), ("t3", "曲B")] {
        insert_test_track(&conn, id, title, "アーティストX", "アルバム1", "ロック");
    }
    set_track_position(&conn, "t1", Some(1), Some(3), None);
    set_track_position(&conn, "t2", Some(1), Some(1), None);
    set_track_position(&conn, "t3", Some(1), Some(2), None);

    // アルバムをまとめてお気に入りにした場合は、アルバムの中の順に並べる
    let ids: Vec<String> = ["t1", "t2", "t3"].iter().map(|id| id.to_string()).collect();
    set_tracks_favorite(&conn, &ids, true).unwrap();

    let tracks = find_favorite_tracks(&conn).unwrap();
    assert_eq!(track_ids(&tracks), vec!["t2", "t3", "t1"]);
}

#[test]
fn test_set_tracks_favorite() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");
    let before = find_track_by_id(&conn, "t1").unwrap();
    let favorited_at = |conn: &Connection, id: &str| -> Option<String> {
        conn.query_row(
            "SELECT favorited_at FROM tracks WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .unwrap()
    };

    // 同じIDを2回渡しても、1曲として扱う
    let ids = vec!["t1".to_string(), "t2".to_string(), "t1".to_string()];
    set_tracks_favorite(&conn, &ids, true).unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert!(track.is_favorite);
    assert!(find_track_by_id(&conn, "t2").unwrap().is_favorite);
    // タグに書かない項目のため、更新日時は変えない
    assert_eq!(track.updated_at, before.updated_at);

    // すでにお気に入りの曲は、お気に入りにした日時を変えない
    conn.execute(
        "UPDATE tracks SET favorited_at = '2026-01-01T00:00:00+00:00' WHERE id = 't1'",
        [],
    )
    .unwrap();
    set_tracks_favorite(&conn, &ids, true).unwrap();
    assert_eq!(
        favorited_at(&conn, "t1").as_deref(),
        Some("2026-01-01T00:00:00+00:00")
    );

    // 外すと、お気に入りにした日時も消す
    set_tracks_favorite(&conn, &["t1".to_string()], false).unwrap();
    assert!(!find_track_by_id(&conn, "t1").unwrap().is_favorite);
    assert_eq!(favorited_at(&conn, "t1"), None);
    assert!(find_track_by_id(&conn, "t2").unwrap().is_favorite);

    // 何も渡さなければ、何もしない
    set_tracks_favorite(&conn, &[], true).unwrap();
}

#[test]
fn test_set_tracks_favorite_changes_nothing_when_a_track_is_missing() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    let ids = vec!["t1".to_string(), "nonexistent".to_string()];
    let result = set_tracks_favorite(&conn, &ids, true);

    assert!(matches!(result, Err(AppError::NotFound(_))));
    assert!(!find_track_by_id(&conn, "t1").unwrap().is_favorite);
}

/// is_favoriteに0/1以外が入っていても、お気に入りとして扱う
///
/// カラムに値域制約がないため、外部要因で異常値が入り得る前提で検証する。
#[test]
fn test_favorite_with_unexpected_value() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    conn.execute("UPDATE tracks SET is_favorite = 2 WHERE id = 't1'", [])
        .unwrap();

    assert!(find_track_by_id(&conn, "t1").unwrap().is_favorite);
    assert_eq!(find_favorite_tracks(&conn).unwrap().len(), 1);

    set_tracks_favorite(&conn, &["t1".to_string()], false).unwrap();
    let stored: i32 = conn
        .query_row(
            "SELECT is_favorite FROM tracks WHERE id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, 0);
}

#[test]
fn test_increment_track_play_count() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    let before = find_track_by_id(&conn, "t1").unwrap();

    // 戻り値は更新後の再生回数と、記録した最後に再生した日時
    assert_eq!(
        increment_track_play_count(&conn, "t1").unwrap().play_count,
        1
    );
    let update = increment_track_play_count(&conn, "t1").unwrap();
    assert_eq!(update.play_count, 2);

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.play_count, 2);
    assert_eq!(track.last_played_at, Some(update.last_played_at));
    // 再生統計だけの変更のため、`updated_at`は変えない
    assert_eq!(track.updated_at, before.updated_at);

    // 再生履歴も追加される
    let history_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM play_history WHERE track_id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(history_count, 2);

    // 存在しないトラックはNotFound（履歴も追加しない）
    let result = increment_track_play_count(&conn, "nonexistent");
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("トラックが見つかりません")
    );
}

/// 再生履歴を追加できなければ、再生回数も変えない
#[test]
fn test_increment_track_play_count_keeps_count_when_history_fails() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    conn.execute_batch(
        "CREATE TRIGGER fail_history BEFORE INSERT ON play_history
             BEGIN SELECT RAISE(ABORT, '追加できない'); END;",
    )
    .unwrap();

    let result = increment_track_play_count(&conn, "t1");
    assert!(matches!(result, Err(AppError::Database(_))));

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.play_count, 0);
    assert!(track.last_played_at.is_none());
}

#[test]
fn test_increment_track_skip_count() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    let before = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(before.skip_count, 0);

    // 戻り値は更新後のスキップ回数
    assert_eq!(increment_track_skip_count(&conn, "t1").unwrap(), 1);
    assert_eq!(increment_track_skip_count(&conn, "t1").unwrap(), 2);

    // 再生回数・最後に再生した日時・再生履歴・更新日時は変えない
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.skip_count, 2);
    assert_eq!(track.play_count, 0);
    assert!(track.last_played_at.is_none());
    assert_eq!(track.updated_at, before.updated_at);
    assert!(find_play_history(&conn).unwrap().is_empty());

    let result = increment_track_skip_count(&conn, "nonexistent");
    assert!(matches!(result, Err(AppError::NotFound(_))));
}

#[test]
fn test_increment_counts_stop_at_the_limit() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    conn.execute(
        "UPDATE tracks SET play_count = ?1 - 1, skip_count = ?1 WHERE id = 't1'",
        [MAX_PLAY_COUNT],
    )
    .unwrap();

    assert_eq!(
        increment_track_play_count(&conn, "t1").unwrap().play_count,
        i32::MAX
    );
    assert_eq!(
        increment_track_play_count(&conn, "t1").unwrap().play_count,
        i32::MAX
    );
    assert_eq!(increment_track_skip_count(&conn, "t1").unwrap(), i32::MAX);

    // 上限で止めた後も、一覧を読める（再生履歴は再生ごとに追加する）
    let tracks = find_all_tracks(&conn).unwrap();
    assert_eq!(
        (tracks[0].play_count, tracks[0].skip_count),
        (i32::MAX, i32::MAX)
    );
    assert_eq!(find_play_history(&conn).unwrap().len(), 2);
}

/// 曲の再生回数・スキップ回数・最後に再生した日時
fn play_stats(conn: &Connection, id: &str) -> (i32, i32, Option<String>) {
    let track = find_track_by_id(conn, id).unwrap();
    (track.play_count, track.skip_count, track.last_played_at)
}

fn set_play_stats(conn: &Connection, id: &str, plays: i32, skips: i32, last: Option<&str>) {
    conn.execute(
        "UPDATE tracks SET play_count = ?1, skip_count = ?2, last_played_at = ?3 WHERE id = ?4",
        rusqlite::params![plays, skips, last, id],
    )
    .unwrap();
}

/// 再生履歴に加え、そのIDを返す
fn insert_play(conn: &Connection, track_id: &str, played_at: &str) -> PlayHistoryId {
    conn.execute(
        "INSERT INTO play_history (track_id, played_at) VALUES (?1, ?2)",
        [track_id, played_at],
    )
    .unwrap();
    PlayHistoryId(conn.last_insert_rowid())
}

const DAY1: &str = "2026-10-01T10:00:00+00:00";
const DAY2: &str = "2026-10-02T10:00:00+00:00";
const DAY3: &str = "2026-10-03T10:00:00+00:00";

#[test]
fn test_reset_play_stats_keeps_history_and_can_be_restored() {
    let conn = setup_test_db();
    for id in ["t1", "t2", "t3"] {
        insert_test_track(&conn, id, "曲", "アーティスト", "アルバム", "ロック");
    }
    set_play_stats(&conn, "t1", 5, 2, Some(DAY2));
    set_play_stats(&conn, "t2", 0, 3, None);
    insert_play(&conn, "t1", DAY2);
    let before = find_track_by_id(&conn, "t1").unwrap();

    // 同じIDが2回渡されても1曲として扱い、もとから再生していない曲（t3）は結果に入れない
    let ids = ["t1", "t2", "t3", "t1"].map(String::from);
    let removed = reset_play_stats(&conn, &ids).unwrap();
    let changed: Vec<&str> = removed
        .changes
        .iter()
        .map(|change| change.track_id.as_str())
        .collect();
    assert_eq!(changed, vec!["t1", "t2"]);
    assert!(removed.entries.is_empty());
    assert_eq!(play_stats(&conn, "t1"), (0, 0, None));
    assert_eq!(play_stats(&conn, "t2"), (0, 0, None));
    // 再生履歴は残し、更新日時は変えない
    assert_eq!(find_play_history(&conn).unwrap().len(), 1);
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().updated_at,
        before.updated_at
    );

    // リセットの後の再生は、元に戻しても残す
    let played = increment_track_play_count(&conn, "t1").unwrap();
    let restored = restore_plays(&conn, &removed).unwrap();
    assert_eq!(restored.len(), 2);
    assert_eq!(play_stats(&conn, "t1"), (6, 2, Some(played.last_played_at)));
    assert_eq!(play_stats(&conn, "t2"), (0, 3, None));
}

#[test]
fn test_reset_play_stats_changes_nothing_when_a_track_is_missing() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    set_play_stats(&conn, "t1", 5, 2, Some(DAY2));

    let ids = ["t1", "nonexistent"].map(String::from);
    assert!(matches!(
        reset_play_stats(&conn, &ids),
        Err(AppError::NotFound(_))
    ));
    assert_eq!(play_stats(&conn, "t1"), (5, 2, Some(DAY2.to_string())));
}

#[test]
fn test_delete_play_history_takes_the_plays_back() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    let first = insert_play(&conn, "t1", DAY1);
    let second = insert_play(&conn, "t1", DAY2);
    let third = insert_play(&conn, "t1", DAY3);
    // 履歴にない再生（XMLから取り込んだ回数）も含む
    set_play_stats(&conn, "t1", 10, 1, Some(DAY3));

    // 途中の履歴: 回数だけが減る。ない履歴・2回渡したIDは飛ばす
    let removed = delete_play_history(&conn, &[second, second, PlayHistoryId(999)]).unwrap();
    assert_eq!(removed.entries.len(), 1);
    assert_eq!(play_stats(&conn, "t1"), (9, 1, Some(DAY3.to_string())));

    // 最後の再生: 最後に再生した日時も、残る履歴まで戻る
    let last = delete_play_history(&conn, &[third]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (8, 1, Some(DAY1.to_string())));

    // 消した順と逆に戻すと、履歴（IDを含む）も回数も元どおり
    restore_plays(&conn, &last).unwrap();
    restore_plays(&conn, &removed).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (10, 1, Some(DAY3.to_string())));
    let ids: Vec<i64> = find_play_history(&conn)
        .unwrap()
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(ids, vec![third.0, second.0, first.0]);

    // 履歴をすべて消すと、最後に再生した日時は分からなくなる（履歴にない再生の回数は残る）
    delete_play_history(&conn, &[first, second, third]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (7, 1, None));
}

/// 再生回数をリセットした後は、リセットの後の再生の履歴を消した時だけ、回数が減る
#[test]
fn test_delete_play_history_after_reset() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    let old = insert_play(&conn, "t1", DAY1);
    let older = insert_play(&conn, "t1", DAY2);
    set_play_stats(&conn, "t1", 2, 0, Some(DAY2));
    reset_play_stats(&conn, &["t1".to_string()]).unwrap();
    let played = increment_track_play_count(&conn, "t1").unwrap();
    let last_played = Some(played.last_played_at);

    // リセットの前の履歴: 回数は減らない。元に戻しても増えない
    let removed = delete_play_history(&conn, &[old]).unwrap();
    assert!(removed.changes.is_empty());
    assert_eq!(play_stats(&conn, "t1"), (1, 0, last_played.clone()));
    restore_plays(&conn, &removed).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (1, 0, last_played.clone()));
    assert_eq!(find_play_history(&conn).unwrap().len(), 3);

    // リセットの後の履歴: 古い履歴が残っていても、回数が減り、再生していない状態に戻る
    let newest = PlayHistoryId(find_play_history(&conn).unwrap()[0].id);
    let removed = delete_play_history(&conn, &[newest]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (0, 0, None));
    restore_plays(&conn, &removed).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (1, 0, last_played));

    // まとめて消しても、数えている分だけが減る
    delete_play_history(&conn, &[old, older, newest]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (0, 0, None));
}

/// 最後に再生した日時が、消した履歴の日時と違えば（XMLから取り込んだ日時など）、変えない
#[test]
fn test_delete_play_history_keeps_a_later_last_played_date() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    let play = insert_play(&conn, "t1", DAY1);
    set_play_stats(&conn, "t1", 4, 0, Some(DAY3));

    delete_play_history(&conn, &[play]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (3, 0, Some(DAY3.to_string())));

    // 再生回数が0の曲（リセットの後に、XMLから日時だけを取り込んだ曲）で、数えていない履歴を消した時も、変えない
    let play = insert_play(&conn, "t1", DAY1);
    set_play_stats(&conn, "t1", 0, 0, Some(DAY3));
    let removed = delete_play_history(&conn, &[play]).unwrap();
    assert!(removed.changes.is_empty());
    assert_eq!(play_stats(&conn, "t1"), (0, 0, Some(DAY3.to_string())));

    // 数えている履歴を消して、再生回数が0になった時も同じ
    let play = insert_play(&conn, "t1", DAY1);
    set_play_stats(&conn, "t1", 1, 0, Some(DAY3));
    delete_play_history(&conn, &[play]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (0, 0, Some(DAY3.to_string())));
}

#[test]
fn test_restore_plays_skips_tracks_no_longer_in_the_library() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    let play = insert_play(&conn, "t1", DAY1);
    set_play_stats(&conn, "t1", 1, 0, Some(DAY1));
    let removed = delete_play_history(&conn, &[play]).unwrap();
    assert_eq!(play_stats(&conn, "t1"), (0, 0, None));

    conn.execute("DELETE FROM tracks WHERE id = 't1'", [])
        .unwrap();
    assert!(restore_plays(&conn, &removed).unwrap().is_empty());
    assert!(find_play_history(&conn).unwrap().is_empty());
}

#[test]
fn test_clear_play_history_keeps_play_counts() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティスト", "アルバム", "ロック");
    insert_play(&conn, "t1", DAY1);
    insert_play(&conn, "t1", DAY2);
    set_play_stats(&conn, "t1", 2, 1, Some(DAY2));

    assert_eq!(clear_play_history(&conn).unwrap(), 2);
    assert!(find_play_history(&conn).unwrap().is_empty());
    assert_eq!(play_stats(&conn, "t1"), (2, 1, Some(DAY2.to_string())));
    assert_eq!(clear_play_history(&conn).unwrap(), 0);
}

#[test]
fn test_find_play_history_returns_every_play_newest_first() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");
    assert!(find_play_history(&conn).unwrap().is_empty());

    for (track_id, played_at) in [
        ("t1", "2026-10-01T10:00:00+00:00"),
        ("t2", "2026-10-02T09:00:00+00:00"),
        ("t1", "2026-10-02T09:05:00+00:00"),
        // 同じ日時なら、後から記録したほうを先にする
        ("t2", "2026-10-02T09:05:00+00:00"),
    ] {
        conn.execute(
            "INSERT INTO play_history (track_id, played_at) VALUES (?1, ?2)",
            [track_id, played_at],
        )
        .unwrap();
    }

    let history = find_play_history(&conn).unwrap();
    let plays: Vec<(&str, &str)> = history
        .iter()
        .map(|entry| (entry.track_id.as_str(), &entry.played_at[..16]))
        .collect();
    assert_eq!(
        plays,
        vec![
            ("t2", "2026-10-02T09:05"),
            ("t1", "2026-10-02T09:05"),
            ("t2", "2026-10-02T09:00"),
            ("t1", "2026-10-01T10:00"),
        ]
    );
    // 行を見分けるIDは、すべて違う
    let mut ids: Vec<i64> = history.iter().map(|entry| entry.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4);

    // 再生回数に数えると、履歴の先頭に加わる
    increment_track_play_count(&conn, "t1").unwrap();
    let history = find_play_history(&conn).unwrap();
    assert_eq!(history.len(), 5);
    assert_eq!(history[0].track_id, "t1");

    // ライブラリから外した曲の履歴は消える
    conn.execute("DELETE FROM tracks WHERE id = 't1'", [])
        .unwrap();
    let history = find_play_history(&conn).unwrap();
    assert!(history.iter().all(|entry| entry.track_id == "t2"));
    assert_eq!(history.len(), 2);
}

#[test]
fn test_find_most_played_tracks() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");

    conn.execute("UPDATE tracks SET play_count = 10 WHERE id = 't1'", [])
        .unwrap();
    conn.execute("UPDATE tracks SET play_count = 5 WHERE id = 't2'", [])
        .unwrap();

    let tracks = find_most_played_tracks(&conn, 10).unwrap();
    assert_eq!(tracks.len(), 2);
    // play_countの降順
    assert_eq!(tracks[0].id, "t1");
    assert_eq!(tracks[0].play_count, 10);

    // 同じ回数なら、最近再生した曲を先にする
    insert_test_track(&conn, "t3", "曲C", "アーティストZ", "アルバム3", "ジャズ");
    conn.execute(
            "UPDATE tracks SET play_count = 5, last_played_at = '2026-10-02T00:00:00+00:00' WHERE id = 't3'",
            [],
        )
        .unwrap();
    conn.execute(
        "UPDATE tracks SET last_played_at = '2026-10-01T00:00:00+00:00' WHERE id = 't2'",
        [],
    )
    .unwrap();
    let tracks = find_most_played_tracks(&conn, 10).unwrap();
    assert_eq!(track_ids(&tracks), vec!["t1", "t3", "t2"]);
}

/// 一覧の集計のテスト用に、ディスク番号・トラック番号・長さを設定する
fn set_track_position(
    conn: &Connection,
    id: &str,
    disc_number: Option<i32>,
    track_number: Option<i32>,
    duration: Option<i32>,
) {
    conn.execute(
        "UPDATE tracks SET disc_number = ?2, track_number = ?3, duration = ?4 WHERE id = ?1",
        rusqlite::params![id, disc_number, track_number, duration],
    )
    .unwrap();
}

fn track_ids(tracks: &[Track]) -> Vec<&str> {
    tracks.iter().map(|t| t.id.as_str()).collect()
}

#[test]
fn test_find_all_tracks_has_no_limit() {
    let conn = setup_test_db();
    conn.execute_batch("BEGIN").unwrap();
    for i in 0..1500 {
        insert_test_track(
            &conn,
            &format!("t{i}"),
            "曲",
            "アーティスト",
            "アルバム",
            "ロック",
        );
    }
    conn.execute_batch("COMMIT").unwrap();

    assert_eq!(find_all_tracks(&conn).unwrap().len(), 1500);
    // 走査（3文字未満）と索引（3文字以上）のどちらの検索でも、すべて返す
    assert_eq!(search_tracks_by_query(&conn, "曲").unwrap().len(), 1500);
    assert_eq!(
        search_tracks_by_query(&conn, "アーティスト").unwrap().len(),
        1500
    );
    assert_eq!(find_genre_tracks(&conn, "ロック").unwrap().len(), 1500);

    conn.execute("UPDATE tracks SET is_favorite = 1", [])
        .unwrap();
    assert_eq!(find_favorite_tracks(&conn).unwrap().len(), 1500);
}

#[test]
fn test_find_album_summaries() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストY", "beta", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "beta", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストY", "Alpha", "ポップ");
    set_track_position(&conn, "t1", Some(1), Some(2), Some(100));
    set_track_position(&conn, "t2", Some(1), Some(1), Some(50));
    set_track_position(&conn, "t3", None, None, None);
    set_year_and_added_at(&conn, "t1", Some(2019), "2026-10-02T00:00:00+00:00");
    set_year_and_added_at(&conn, "t2", Some(2019), "2026-10-01T00:00:00+00:00");
    set_year_and_added_at(&conn, "t3", None, "2026-10-03T00:00:00+00:00");
    // アルバムのない曲は一覧に含めない
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, format, file_size) VALUES ('t4', '/test/t4.mp3', 't4.mp3', 'mp3', 1)",
            [],
        )
        .unwrap();

    let albums = find_album_summaries(&conn).unwrap();

    // 大文字・小文字を区別しない名前の順
    assert_eq!(
        albums,
        [
            AlbumSummary {
                name: "Alpha".to_string(),
                sort_name: None,
                artist: Some("アーティストY".to_string()),
                artist_sort_name: None,
                year: None,
                added_at: "2026-10-03T00:00:00+00:00".to_string(),
                track_count: 1,
                total_duration: 0,
                representative_track_id: "t3".to_string(),
            },
            // 代表の曲は、アルバムの最初の曲（トラック番号の順）
            AlbumSummary {
                name: "beta".to_string(),
                sort_name: None,
                artist: Some("アーティストY".to_string()),
                artist_sort_name: None,
                year: Some(2019),
                // 追加した日時は、アルバムの曲のうち最も新しいもの
                added_at: "2026-10-02T00:00:00+00:00".to_string(),
                track_count: 2,
                total_duration: 150,
                representative_track_id: "t2".to_string(),
            },
        ]
    );
}

/// アルバムの並び順のテスト用に、年と追加した日時を設定する
fn set_year_and_added_at(conn: &Connection, id: &str, year: Option<i32>, created_at: &str) {
    conn.execute(
        "UPDATE tracks SET year = ?2, created_at = ?3 WHERE id = ?1",
        rusqlite::params![id, year, created_at],
    )
    .unwrap();
}

/// アルバムの年は、曲の年のうち最も多いもの（同じ数なら古い方。年のない曲は数えない。ADR-177）
#[test]
fn test_album_year_is_the_most_common_year_of_its_tracks() {
    let conn = setup_test_db();
    let albums = [
        // 後から足した曲の年が違っても、多い方の年になる
        ("多数", vec![Some(2001), Some(1999), Some(2001)]),
        ("同数", vec![Some(2005), Some(1998), Some(1998), Some(2005)]),
        ("年のない曲あり", vec![None, None, Some(2010)]),
        ("年なし", vec![None, None]),
    ];
    for (album, years) in &albums {
        for (index, year) in years.iter().enumerate() {
            let id = format!("{album}-{index}");
            insert_test_track(&conn, &id, "曲", "アーティスト", album, "ロック");
            set_year_and_added_at(&conn, &id, *year, "2026-10-01T00:00:00+00:00");
        }
    }

    let summaries = find_album_summaries(&conn).unwrap();
    let year_of = |name: &str| {
        summaries
            .iter()
            .find(|album| album.name == name)
            .unwrap()
            .year
    };
    assert_eq!(year_of("多数"), Some(2001));
    assert_eq!(year_of("同数"), Some(1998));
    assert_eq!(year_of("年のない曲あり"), Some(2010));
    assert_eq!(year_of("年なし"), None);
}

fn set_compilation(conn: &Connection, id: &str) {
    conn.execute(
        "UPDATE tracks SET compilation = 1 WHERE id = ?1",
        rusqlite::params![id],
    )
    .unwrap();
}

/// コンピレーションの印があり、アルバムアーティストのない曲は「Various Artists」のアルバムにまとめる（ADR-093）
#[test]
fn test_compilation_tracks_are_grouped_as_various_artists() {
    let conn = setup_test_db();
    // 曲のアーティストが違うコンピレーション（アルバムアーティストなし）
    insert_test_track(&conn, "c1", "曲1", "アーティストA", "ベスト", "ポップ");
    insert_test_track(&conn, "c2", "曲2", "アーティストB", "ベスト", "ポップ");
    set_compilation(&conn, "c1");
    set_compilation(&conn, "c2");
    set_sort_tags(&conn, "c1", Some("あーてぃすとえー"), None, None);
    set_track_position(&conn, "c1", None, Some(1), Some(100));
    set_track_position(&conn, "c2", None, Some(2), Some(200));
    // 印があっても、アルバムアーティストのある曲は、アルバムアーティストでまとめる
    insert_test_track(&conn, "d1", "曲1", "アーティストA", "ミックス", "ポップ");
    insert_test_track(&conn, "d2", "曲2", "アーティストB", "ミックス", "ポップ");
    for id in ["d1", "d2"] {
        set_compilation(&conn, id);
        set_album_artist(&conn, id, "DJ X");
    }
    // 印のない曲は、これまでどおり曲のアーティストでまとめる
    insert_test_track(&conn, "s1", "曲1", "アーティストA", "ソロ", "ポップ");

    let albums = find_album_summaries(&conn).unwrap();
    let summary: Vec<(&str, Option<&str>, i32, Option<&str>)> = albums
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.artist.as_deref(),
                a.track_count,
                a.artist_sort_name.as_deref(),
            )
        })
        .collect();
    // コンピレーションの読みは、曲のアーティストの読みを使わない
    assert_eq!(
        summary,
        [
            ("ソロ", Some("アーティストA"), 1, None),
            ("ベスト", Some(VARIOUS_ARTISTS), 2, None),
            ("ミックス", Some("DJ X"), 2, None),
        ]
    );

    assert_eq!(
        track_ids(&find_album_tracks(&conn, "ベスト", Some(VARIOUS_ARTISTS)).unwrap()),
        ["c1", "c2"]
    );
    let groups = find_album_artist_albums(&conn, Some(VARIOUS_ARTISTS)).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].artist.as_deref(), Some(VARIOUS_ARTISTS));
    assert_eq!(track_ids(&groups[0].tracks), ["c1", "c2"]);

    // アーティストの一覧: コンピレーションの曲は、曲のアーティストではなく「Various Artists」に入る
    let artists = find_artist_summaries(&conn).unwrap();
    let counts: Vec<(&str, i32, i32)> = artists
        .iter()
        .map(|a| (a.name.as_str(), a.album_count, a.track_count))
        .collect();
    assert_eq!(
        counts,
        [
            ("DJ X", 1, 2),
            ("Various Artists", 1, 2),
            ("アーティストA", 1, 1),
        ]
    );
    let various = find_artist_albums(&conn, VARIOUS_ARTISTS).unwrap();
    assert_eq!(various.len(), 1);
    assert_eq!(various[0].artist.as_deref(), Some(VARIOUS_ARTISTS));
    assert_eq!(
        track_ids(&find_artist_albums(&conn, "アーティストA").unwrap()[0].tracks),
        ["s1"]
    );
}

/// まとめるアーティストのSQLの式は、`Track::group_artist`・`VARIOUS_ARTISTS`と同じ規則にする
#[test]
fn test_album_artist_expression_uses_the_various_artists_name() {
    assert!(ALBUM_ARTIST.contains(&format!("'{VARIOUS_ARTISTS}'")));
    assert!(GROUP_ALBUM_ARTIST.contains(&format!("'{VARIOUS_ARTISTS}'")));
}

#[test]
fn test_find_album_tracks_orders_by_disc_and_track_number() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t4", "曲D", "アーティストX", "アルバム2", "ロック");
    set_track_position(&conn, "t1", Some(2), Some(1), None);
    set_track_position(&conn, "t2", Some(1), Some(2), None);
    // ディスク番号のない曲は、ディスク1として並べる
    set_track_position(&conn, "t3", None, Some(1), None);

    let tracks = find_album_tracks(&conn, "アルバム1", Some("アーティストX")).unwrap();

    assert_eq!(track_ids(&tracks), ["t3", "t2", "t1"]);
    assert!(
        find_album_tracks(&conn, "ないアルバム", Some("アーティストX"))
            .unwrap()
            .is_empty()
    );
    assert!(
        find_album_tracks(&conn, "アルバム1", Some("別のアーティスト"))
            .unwrap()
            .is_empty()
    );
}

fn set_album_artist(conn: &Connection, id: &str, album_artist: &str) {
    conn.execute(
        "UPDATE tracks SET album_artist = ?2 WHERE id = ?1",
        rusqlite::params![id, album_artist],
    )
    .unwrap();
}

/// 並び順に使う値（ソート用のタグ）を、テストのトラックに入れる（値のない項目はNone）
fn set_sort_tags(
    conn: &Connection,
    id: &str,
    artist_sort: Option<&str>,
    album_sort: Option<&str>,
    album_artist_sort: Option<&str>,
) {
    conn.execute(
        "UPDATE tracks SET artist_sort = ?2, album_sort = ?3, album_artist_sort = ?4
             WHERE id = ?1",
        rusqlite::params![id, artist_sort, album_sort, album_artist_sort],
    )
    .unwrap();
}

/// アーティストの一覧は、読み（ソート用のタグ）があれば読みの順に並べる
#[test]
fn test_artist_summaries_are_ordered_by_sort_tags() {
    let conn = setup_test_db();
    // 文字コードの順では 中 < 椎 だが、読みの順では しいな < なかじま
    insert_test_track(&conn, "n1", "曲", "中島みゆき", "アルバムN", "ポップ");
    set_sort_tags(&conn, "n1", Some("なかじまみゆき"), None, None);
    insert_test_track(&conn, "s1", "曲", "椎名林檎", "アルバムS", "ポップ");
    set_sort_tags(&conn, "s1", Some("シイナリンゴ"), None, None);
    // 読みのないアーティストは、名前で並べる
    insert_test_track(&conn, "a1", "曲", "aiko", "アルバムA", "ポップ");
    insert_test_track(&conn, "z1", "曲", "ZARD", "アルバムZ", "ポップ");

    let artists = find_artist_summaries(&conn).unwrap();

    let names: Vec<(&str, Option<&str>)> = artists
        .iter()
        .map(|a| (a.name.as_str(), a.sort_name.as_deref()))
        .collect();
    // ひらがなとカタカナ・大文字と小文字は区別しない
    assert_eq!(
        names,
        [
            ("aiko", None),
            ("ZARD", None),
            ("椎名林檎", Some("シイナリンゴ")),
            ("中島みゆき", Some("なかじまみゆき")),
        ]
    );
}

/// まとめたアーティストの読みは、アルバムアーティストの読み（なければ、同じ名前の曲のアーティストの読み）
#[test]
fn test_artist_sort_name_follows_the_grouping_artist() {
    let conn = setup_test_db();
    // アルバムアーティストでまとめた曲: 曲のアーティストの読みは使わない
    insert_test_track(&conn, "c1", "曲1", "椎名林檎", "Compilation", "ポップ");
    set_album_artist(&conn, "c1", "Various Artists");
    set_sort_tags(&conn, "c1", Some("しいなりんご"), None, None);
    // アルバムアーティストの読みがある
    insert_test_track(&conn, "t1", "曲", "東京事変", "教育", "ロック");
    set_album_artist(&conn, "t1", "東京事変");
    set_sort_tags(
        &conn,
        "t1",
        Some("曲のアーティストの読み"),
        None,
        Some("とうきょうじへん"),
    );
    // アルバムアーティストの読みがなく、曲のアーティストが同じ名前
    insert_test_track(&conn, "u1", "曲", "宇多田ヒカル", "First Love", "ポップ");
    set_album_artist(&conn, "u1", "宇多田ヒカル");
    set_sort_tags(&conn, "u1", Some("うただひかる"), None, None);
    // 読みは、アーティストの曲のうち最初に見つかったものを使う
    insert_test_track(&conn, "k1", "曲1", "中島みゆき", "アルバムK", "ポップ");
    insert_test_track(&conn, "k2", "曲2", "中島みゆき", "アルバムK", "ポップ");
    set_sort_tags(&conn, "k2", Some("なかじまみゆき"), None, None);

    let artists = find_artist_summaries(&conn).unwrap();

    let names: Vec<(&str, Option<&str>)> = artists
        .iter()
        .map(|a| (a.name.as_str(), a.sort_name.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("Various Artists", None),
            ("宇多田ヒカル", Some("うただひかる")),
            ("東京事変", Some("とうきょうじへん")),
            ("中島みゆき", Some("なかじまみゆき")),
        ]
    );

    // アルバムの一覧にも、まとめたアーティストの読みを同じ規則で入れる
    let albums = find_album_summaries(&conn).unwrap();
    let artist_sorts: Vec<(&str, Option<&str>)> = albums
        .iter()
        .map(|a| (a.name.as_str(), a.artist_sort_name.as_deref()))
        .collect();
    assert_eq!(
        artist_sorts,
        [
            ("Compilation", None),
            ("First Love", Some("うただひかる")),
            ("アルバムK", Some("なかじまみゆき")),
            ("教育", Some("とうきょうじへん")),
        ]
    );
}

/// アルバムの一覧・アーティストのアルバムは、読み（ソート用のタグ）があれば読みの順に並べる
#[test]
fn test_albums_are_ordered_by_sort_tags() {
    let conn = setup_test_db();
    // 文字コードの順では 加 < 無 < 勝 ではない（勝 < 加 < 無）が、読みの順では かるき < しょうそ < むざい
    insert_test_track(&conn, "m1", "曲1", "椎名林檎", "無罪モラトリアム", "ロック");
    insert_test_track(&conn, "m2", "曲2", "椎名林檎", "無罪モラトリアム", "ロック");
    // 読みは、アルバムの曲のうち最初に見つかったものを使う
    set_sort_tags(&conn, "m2", None, Some("むざいもらとりあむ"), None);
    insert_test_track(&conn, "s1", "曲", "椎名林檎", "勝訴ストリップ", "ロック");
    set_sort_tags(&conn, "s1", None, Some("しょうそすとりっぷ"), None);
    insert_test_track(
        &conn,
        "k1",
        "曲",
        "椎名林檎",
        "加爾基 精液 栗ノ花",
        "ロック",
    );
    set_sort_tags(&conn, "k1", None, Some("カルキ ザーメン クリノハナ"), None);
    // 読みのないアルバムは、名前で並べる
    insert_test_track(&conn, "b1", "曲", "椎名林檎", "Best", "ロック");

    let expected = [
        ("Best", None),
        ("加爾基 精液 栗ノ花", Some("カルキ ザーメン クリノハナ")),
        ("勝訴ストリップ", Some("しょうそすとりっぷ")),
        ("無罪モラトリアム", Some("むざいもらとりあむ")),
    ];

    let albums = find_album_summaries(&conn).unwrap();
    let names: Vec<(&str, Option<&str>)> = albums
        .iter()
        .map(|a| (a.name.as_str(), a.sort_name.as_deref()))
        .collect();
    assert_eq!(names, expected);

    let groups = find_artist_albums(&conn, "椎名林檎").unwrap();
    let names: Vec<(&str, Option<&str>)> = groups
        .iter()
        .map(|a| (a.name.as_str(), a.sort_name.as_deref()))
        .collect();
    assert_eq!(names, expected);

    // アーティストの代表の曲は、読みの順で最初のアルバムの最初の曲
    let artists = find_artist_summaries(&conn).unwrap();
    assert_eq!(artists[0].representative_track_id, "b1");
    conn.execute("DELETE FROM tracks WHERE id = 'b1'", [])
        .unwrap();
    let artists = find_artist_summaries(&conn).unwrap();
    assert_eq!(artists[0].representative_track_id, "k1");
}

/// 編集で、並び順に使う値を保存する（1曲の編集はすべて置き換え、一括編集は値のある項目だけ）
#[test]
fn test_metadata_updates_store_sort_tags() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "椎名林檎", "アルバム", "ロック");

    let metadata = Metadata {
        title: Some("曲".to_string()),
        artist: Some("椎名林檎".to_string()),
        title_sort: Some("きょく".to_string()),
        artist_sort: Some("しいなりんご".to_string()),
        album_sort: Some("あるばむ".to_string()),
        album_artist_sort: Some("しいなりんご".to_string()),
        ..Default::default()
    };
    update_track_metadata(&conn, "t1", &metadata).unwrap();
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().sort_tags,
        metadata.sort_tags()
    );

    // 一括編集: 値のある項目だけを変える
    let partial = Metadata {
        artist_sort: Some("シイナリンゴ".to_string()),
        ..Default::default()
    };
    update_track_metadata_partial(&conn, "t1", &partial, "2026-01-01T00:00:00+00:00").unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(
        track.sort_tags,
        SortTags {
            artist: Some("シイナリンゴ".to_string()),
            ..metadata.sort_tags()
        }
    );
    assert_eq!(track.updated_at, "2026-01-01T00:00:00+00:00");

    // 1曲の編集: 値のない項目は空にする
    let cleared = Metadata {
        title: Some("曲".to_string()),
        ..Default::default()
    };
    update_track_metadata(&conn, "t1", &cleared).unwrap();
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().sort_tags,
        SortTags::default()
    );
}

#[test]
fn test_albums_are_grouped_by_album_artist_and_name() {
    let conn = setup_test_db();
    // 別のアーティストの、同じ名前のアルバム
    insert_test_track(
        &conn,
        "a1",
        "曲",
        "アーティストA",
        "Greatest Hits",
        "ロック",
    );
    insert_test_track(
        &conn,
        "b1",
        "曲",
        "アーティストB",
        "Greatest Hits",
        "ロック",
    );
    // コンピレーション（曲ごとのアーティストが違い、アルバムアーティストが同じ）
    insert_test_track(&conn, "c1", "曲1", "アーティストA", "Compilation", "ロック");
    insert_test_track(&conn, "c2", "曲2", "アーティストB", "Compilation", "ロック");
    set_album_artist(&conn, "c1", "Various Artists");
    set_album_artist(&conn, "c2", "Various Artists");
    // フィーチャリング（アルバムアーティストは主のアーティスト）
    insert_test_track(&conn, "f1", "曲1", "アーティストA", "Album", "ロック");
    insert_test_track(
        &conn,
        "f2",
        "曲2",
        "アーティストA feat. B",
        "Album",
        "ロック",
    );
    set_album_artist(&conn, "f1", "アーティストA");
    set_album_artist(&conn, "f2", "アーティストA");
    // アルバムアーティストも曲のアーティストもないアルバム
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, album, format, file_size) VALUES ('n1', '/test/n1.mp3', 'n1.mp3', 'No Artist', 'mp3', 1)",
            [],
        )
        .unwrap();

    let albums = find_album_summaries(&conn).unwrap();

    let summary: Vec<(&str, Option<&str>, i32)> = albums
        .iter()
        .map(|a| (a.name.as_str(), a.artist.as_deref(), a.track_count))
        .collect();
    assert_eq!(
        summary,
        [
            ("Album", Some("アーティストA"), 2),
            ("Compilation", Some("Various Artists"), 2),
            ("Greatest Hits", Some("アーティストA"), 1),
            ("Greatest Hits", Some("アーティストB"), 1),
            ("No Artist", None, 1),
        ]
    );

    // アルバムの曲は、アルバムをまとめたアーティストで取得する
    let compilation = find_album_tracks(&conn, "Compilation", Some("Various Artists")).unwrap();
    assert_eq!(track_ids(&compilation), ["c1", "c2"]);
    let hits_b = find_album_tracks(&conn, "Greatest Hits", Some("アーティストB")).unwrap();
    assert_eq!(track_ids(&hits_b), ["b1"]);
    let no_artist = find_album_tracks(&conn, "No Artist", None).unwrap();
    assert_eq!(track_ids(&no_artist), ["n1"]);
    // 曲のアーティストでは取得しない（アルバムアーティストがある曲）
    assert!(
        find_album_tracks(&conn, "Compilation", Some("アーティストA"))
            .unwrap()
            .is_empty()
    );

    // アルバムアーティストのアルバム: アルバムの一覧の1件と同じまとまりで、まとめたアーティストの下に入る
    let album_artist_albums = |artist: Option<&str>| -> Vec<(String, Vec<String>)> {
        find_album_artist_albums(&conn, artist)
            .unwrap()
            .into_iter()
            .map(|album| {
                let ids = album.tracks.iter().map(|track| track.id.clone()).collect();
                (album.name, ids)
            })
            .collect()
    };
    assert_eq!(
        album_artist_albums(Some("アーティストA")),
        [
            (
                "Album".to_string(),
                vec!["f1".to_string(), "f2".to_string()]
            ),
            ("Greatest Hits".to_string(), vec!["a1".to_string()]),
        ]
    );
    assert_eq!(
        album_artist_albums(Some("Various Artists")),
        [(
            "Compilation".to_string(),
            vec!["c1".to_string(), "c2".to_string()]
        )]
    );
    assert_eq!(
        album_artist_albums(None),
        [("No Artist".to_string(), vec!["n1".to_string()])]
    );
    // コンピレーションに参加しただけのアーティストには入らない
    assert_eq!(
        album_artist_albums(Some("アーティストB")),
        [("Greatest Hits".to_string(), vec!["b1".to_string()])]
    );
}

#[test]
fn test_artists_are_grouped_by_album_artist() {
    let conn = setup_test_db();
    insert_test_track(&conn, "a1", "曲", "アーティストA", "Solo", "ロック");
    insert_test_track(&conn, "c1", "曲1", "アーティストA", "Compilation", "ロック");
    insert_test_track(&conn, "c2", "曲2", "アーティストB", "Compilation", "ロック");
    set_album_artist(&conn, "c1", "Various Artists");
    set_album_artist(&conn, "c2", "Various Artists");
    insert_test_track(&conn, "f1", "曲", "アーティストA feat. B", "Solo", "ロック");
    set_album_artist(&conn, "f1", "アーティストA");

    let artists = find_artist_summaries(&conn).unwrap();

    // コンピレーションの参加アーティスト（B）・フィーチャリングの表記は、一覧に並ばない
    let summary: Vec<(&str, i32, i32)> = artists
        .iter()
        .map(|a| (a.name.as_str(), a.album_count, a.track_count))
        .collect();
    assert_eq!(
        summary,
        [("Various Artists", 1, 2), ("アーティストA", 1, 2)]
    );

    // 曲ごとのアーティストが違う曲も、アルバムアーティストのアルバムに入る
    let albums = find_artist_albums(&conn, "アーティストA").unwrap();
    assert_eq!(albums.len(), 1);
    assert_eq!(track_ids(&albums[0].tracks), ["a1", "f1"]);
    assert_eq!(
        albums[0].tracks[1].artist.as_deref(),
        Some("アーティストA feat. B")
    );
    assert_eq!(
        albums[0].tracks[1].album_artist.as_deref(),
        Some("アーティストA")
    );
    let various = find_artist_albums(&conn, "Various Artists").unwrap();
    assert_eq!(track_ids(&various[0].tracks), ["c1", "c2"]);
    assert!(
        find_artist_albums(&conn, "アーティストB")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn test_search_matches_album_artist() {
    let conn = setup_test_db();
    insert_test_track(&conn, "c1", "曲1", "アーティストA", "Compilation", "ロック");
    insert_test_track(&conn, "x1", "曲2", "アーティストB", "Other", "ロック");
    set_album_artist(&conn, "c1", "Various Artists");

    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "Various").unwrap()),
        ["c1"]
    );
    assert_eq!(
        track_ids(&search_tracks_by_query(&conn, "ar").unwrap()),
        ["c1"]
    );
}

#[test]
fn test_insert_and_update_record_album_artist() {
    let conn = setup_test_db();
    let mut track = Track {
        title: Some("曲".to_string()),
        artist: Some("アーティストA".to_string()),
        album: Some("アルバム".to_string()),
        album_artist: Some("Various Artists".to_string()),
        ..crate::test_support::track("t1", "/test/t1.mp3")
    };
    track.sort_tags = SortTags {
        title: Some("きょく".to_string()),
        artist: Some("あーてぃすとえー".to_string()),
        album: Some("あるばむ".to_string()),
        album_artist: Some("ゔぁりあす".to_string()),
    };
    insert_track(&conn, &track, None).unwrap();

    let saved = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(saved.album_artist.as_deref(), Some("Various Artists"));
    assert_eq!(saved.sort_tags, track.sort_tags);

    // ファイルを読み直した時は、タグの内容にする（タグがなくなった場合は消す）
    track.album_artist = None;
    track.sort_tags = SortTags {
        artist: Some("よみなおしたよみ".to_string()),
        ..Default::default()
    };
    update_track_by_file_path(&conn, &track, None).unwrap();
    let updated = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(updated.album_artist, None);
    assert_eq!(updated.sort_tags, track.sort_tags);
}

#[test]
fn test_update_track_metadata_sets_every_library_field() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティストA", "アルバム", "ロック");
    set_album_artist(&conn, "t1", "Various Artists");
    set_track_position(&conn, "t1", Some(2), Some(7), None);
    let mut metadata = Metadata {
        title: Some("新しいタイトル".to_string()),
        artist: Some("アーティストA".to_string()),
        album: Some("アルバム".to_string()),
        album_artist: Some("アーティストA".to_string()),
        track_number: Some(3),
        disc_number: Some(1),
        // データベースに保存しない項目は、渡しても無視する
        composer: Some("作曲者".to_string()),
        lyrics: Some("歌詞".to_string()),
        ..Default::default()
    };

    update_track_metadata(&conn, "t1", &metadata).unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.title.as_deref(), Some("新しいタイトル"));
    assert_eq!(track.album_artist.as_deref(), Some("アーティストA"));
    assert_eq!(track.track_number, Some(3));
    assert_eq!(track.disc_number, Some(1));
    // 値のない項目（ジャンル）は空にする
    assert_eq!(track.genre, None);

    // 編集画面はすべての項目の値を渡すため、空にした項目は空になる
    metadata.album_artist = None;
    metadata.track_number = None;
    metadata.disc_number = None;
    update_track_metadata(&conn, "t1", &metadata).unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.album_artist, None);
    assert_eq!(track.track_number, None);
    assert_eq!(track.disc_number, None);

    let partial = Metadata {
        title: None,
        artist: None,
        album: None,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        album_artist: Some("Various Artists".to_string()),
        composer: None,
        ..Default::default()
    };
    update_track_metadata_partial(&conn, "t1", &partial, "2026-01-02T00:00:00Z").unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.album_artist.as_deref(), Some("Various Artists"));
    // 一括編集は、値のある項目だけを変える
    assert_eq!(track.title.as_deref(), Some("新しいタイトル"));
    assert_eq!(track.disc_number, None);

    let numbers = Metadata {
        track_number: Some(5),
        disc_number: Some(2),
        ..Default::default()
    };
    update_track_metadata_partial(&conn, "t1", &numbers, "2026-01-03T00:00:00Z").unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.track_number, Some(5));
    assert_eq!(track.disc_number, Some(2));
    assert_eq!(track.album_artist.as_deref(), Some("Various Artists"));
}

#[test]
fn test_missing_tracks_are_kept_and_can_be_restored() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲1", "アーティスト", "アルバム", "ロック");
    insert_test_track(&conn, "t2", "曲2", "アーティスト", "アルバム", "ロック");
    conn.execute("UPDATE tracks SET play_count = 7 WHERE id = 't1'", [])
        .unwrap();

    assert_eq!(
        mark_track_missing(&conn, "t1", "2026-01-02T00:00:00Z").unwrap(),
        1
    );
    // すでに見つからない曲なら、日時を上書きしない
    assert_eq!(
        mark_track_missing(&conn, "t1", "2026-01-03T00:00:00Z").unwrap(),
        0
    );

    // 見つからない曲は外さず、一覧にも残す
    let tracks = find_all_tracks(&conn).unwrap();
    assert_eq!(tracks.len(), 2);
    let t1 = tracks.iter().find(|t| t.id == "t1").unwrap();
    assert!(t1.is_missing);
    assert_eq!(t1.play_count, 7);
    assert!(!tracks.iter().find(|t| t.id == "t2").unwrap().is_missing);
    assert_eq!(count_missing_tracks(&conn).unwrap(), 1);
    let states = find_track_file_states_under(&conn, "/test/").unwrap();
    assert!(states.iter().find(|t| t.id == "t1").unwrap().is_missing);

    let missing = find_missing_tracks(&conn).unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].id, "t1");
    assert_eq!(missing[0].file_name, "t1.mp3");
    assert_eq!(missing[0].title.as_deref(), Some("曲1"));

    // ファイルが同じ場所に戻った
    assert_eq!(restore_missing_track(&conn, "t1").unwrap(), 1);
    assert_eq!(restore_missing_track(&conn, "t1").unwrap(), 0);
    assert!(!find_track_by_id(&conn, "t1").unwrap().is_missing);

    // インポートで登録済みのファイルを見つけた
    mark_track_missing(&conn, "t2", "2026-01-02T00:00:00Z").unwrap();
    assert_eq!(
        restore_missing_track_by_file_path(&conn, "/test/t2.mp3").unwrap(),
        1
    );
    assert_eq!(count_missing_tracks(&conn).unwrap(), 0);
}

#[test]
fn test_relink_track_keeps_id_stats_and_playlists() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲1", "アーティスト", "アルバム", "ロック");
    conn.execute(
        "UPDATE tracks SET play_count = 7, is_favorite = 1, rating = 4 WHERE id = 't1'",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO playlists (id, name) VALUES ('p1', 'プレイリスト')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('p1', 't1', 0)",
        [],
    )
    .unwrap();
    mark_track_missing(&conn, "t1", "2026-01-02T00:00:00Z").unwrap();

    relink_track(
        &conn,
        "t1",
        "/test/moved/renamed.mp3",
        "renamed.mp3",
        Some(99),
        None,
    )
    .unwrap();

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.file_path, "/test/moved/renamed.mp3");
    assert_eq!(track.file_name, "renamed.mp3");
    assert!(!track.is_missing);
    // お気に入り・再生回数・評価・タグの内容は変えない
    assert_eq!(track.play_count, 7);
    assert!(track.is_favorite);
    assert_eq!(track.rating, 4);
    assert_eq!(track.title.as_deref(), Some("曲1"));
    // プレイリストへの登録も残る
    let in_playlist: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM playlist_tracks WHERE track_id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(in_playlist, 1);
    let states = find_track_file_states_under(&conn, "/test/").unwrap();
    assert_eq!(states[0].file_modified_at, Some(99));

    assert!(matches!(
        relink_track(&conn, "missing", "/test/x.mp3", "x.mp3", None, None),
        Err(AppError::NotFound(_))
    ));
}

#[test]
fn test_delete_missing_tracks_removes_only_missing_tracks() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲1", "アーティスト", "アルバム", "ロック");
    insert_test_track(&conn, "t2", "曲2", "アーティスト", "アルバム", "ロック");
    insert_test_track(&conn, "t3", "曲3", "アーティスト", "アルバム", "ロック");
    mark_track_missing(&conn, "t1", "2026-01-02T00:00:00Z").unwrap();
    mark_track_missing(&conn, "t3", "2026-01-02T00:00:00Z").unwrap();

    assert_eq!(delete_missing_tracks(&conn).unwrap(), 2);

    assert_eq!(track_ids(&find_all_tracks(&conn).unwrap()), ["t2"]);
    assert_eq!(delete_missing_tracks(&conn).unwrap(), 0);
}

#[test]
fn test_update_track_by_file_path_restores_missing_track() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲1", "アーティスト", "アルバム", "ロック");
    mark_track_missing(&conn, "t1", "2026-01-02T00:00:00Z").unwrap();
    let mut track = find_track_by_id(&conn, "t1").unwrap();
    track.title = Some("読み直したタイトル".to_string());

    // ファイルを読み直せたトラックは、見つかる曲に戻す
    update_track_by_file_path(&conn, &track, Some(1)).unwrap();

    let updated = find_track_by_id(&conn, "t1").unwrap();
    assert!(!updated.is_missing);
    assert_eq!(updated.title.as_deref(), Some("読み直したタイトル"));
}

#[test]
fn test_find_artist_summaries() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "beta", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "Alpha", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "Alpha", "ロック");
    insert_test_track(&conn, "t4", "曲D", "アーティストY", "beta", "ポップ");
    set_track_position(&conn, "t1", None, Some(1), Some(10));
    set_track_position(&conn, "t2", None, Some(2), Some(20));
    set_track_position(&conn, "t3", None, Some(1), Some(30));
    // アルバムのない曲は、1つのアルバムとして数える
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, artist, format, file_size) VALUES ('t5', '/test/t5.mp3', 't5.mp3', 'アーティストX', 'mp3', 1)",
            [],
        )
        .unwrap();

    let artists = find_artist_summaries(&conn).unwrap();

    assert_eq!(
        artists,
        [
            // 代表の曲は、名前の順で最初のアルバム（Alpha）の最初の曲
            ArtistSummary {
                name: "アーティストX".to_string(),
                sort_name: None,
                album_count: 3,
                track_count: 4,
                total_duration: 60,
                representative_track_id: "t3".to_string(),
            },
            ArtistSummary {
                name: "アーティストY".to_string(),
                sort_name: None,
                album_count: 1,
                track_count: 1,
                total_duration: 0,
                representative_track_id: "t4".to_string(),
            },
        ]
    );
}

/// 曲のアーティストが複数ある曲は、それぞれのアーティストに入る（アルバムアーティストがあれば、そちら）
#[test]
fn test_find_artist_summaries_lists_each_of_multiple_artists() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "曲A",
        "アーティストX; ゲストY",
        "Duets",
        "ロック",
    );
    insert_test_track(
        &conn,
        "t2",
        "曲B",
        "アーティストX;ゲストY",
        "Duets",
        "ロック",
    );
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "Solo", "ロック");
    // アルバムアーティストのある曲は、曲のアーティストが複数でも、アルバムアーティストだけに入る
    insert_test_track(
        &conn,
        "t4",
        "曲D",
        "ゲストY; ゲストZ",
        "Compilation",
        "ポップ",
    );
    set_album_artist(&conn, "t4", "Various Artists");
    set_track_position(&conn, "t1", None, Some(1), Some(10));
    set_track_position(&conn, "t2", None, Some(2), Some(20));
    set_track_position(&conn, "t3", None, Some(1), Some(40));
    // 読みは、同じ数だけ区切って書かれている場合に、順に対応させる
    conn.execute(
        "UPDATE tracks SET artist_sort = 'えっくす; わい' WHERE id = 't1'",
        [],
    )
    .unwrap();

    let artists = find_artist_summaries(&conn).unwrap();
    let summary = |name: &str| artists.iter().find(|artist| artist.name == name).unwrap();

    assert_eq!(artists.len(), 3);
    // 書き方（`; `・`;`）が違っても、同じアルバムとして数える…のではなく、まとめるアーティストの
    // 文字列が違うアルバムは別に数える（アルバムの一覧と同じ）
    assert_eq!(summary("アーティストX").track_count, 3);
    assert_eq!(summary("アーティストX").album_count, 3);
    assert_eq!(summary("アーティストX").total_duration, 70);
    assert_eq!(
        summary("アーティストX").sort_name.as_deref(),
        Some("えっくす")
    );
    assert_eq!(summary("ゲストY").track_count, 2);
    assert_eq!(summary("ゲストY").album_count, 2);
    assert_eq!(summary("ゲストY").sort_name.as_deref(), Some("わい"));
    assert_eq!(summary("ゲストY").representative_track_id, "t1");
    assert_eq!(summary("Various Artists").track_count, 1);
    assert!(artists.iter().all(|artist| artist.name != "ゲストZ"));

    // アーティストの詳細: そのアーティストの曲がある、アルバムをまとめるアーティストごとのアルバム
    let albums = find_artist_albums(&conn, "ゲストY").unwrap();
    let listed: Vec<(&str, Option<&str>, Vec<&str>)> = albums
        .iter()
        .map(|album| {
            (
                album.name.as_str(),
                album.artist.as_deref(),
                track_ids(&album.tracks),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Duets", Some("アーティストX; ゲストY"), vec!["t1"]),
            ("Duets", Some("アーティストX;ゲストY"), vec!["t2"]),
        ]
    );
    // アルバムの`artist`は、アルバムの曲を取得する時の値
    assert_eq!(
        track_ids(&find_album_tracks(&conn, "Duets", Some("アーティストX; ゲストY")).unwrap()),
        ["t1"]
    );
    // 値の一部・コンピレーションの曲のアーティストでは、見つからない
    assert!(find_artist_albums(&conn, "ゲスト").unwrap().is_empty());
    assert!(find_artist_albums(&conn, "ゲストZ").unwrap().is_empty());
    assert_eq!(
        find_artist_albums(&conn, "Various Artists").unwrap().len(),
        1
    );

    // アルバムアーティストのアルバムは、複数のアーティストを分けない（まとめたアーティストの文字列で取得する）
    let duets = find_album_artist_albums(&conn, Some("アーティストX; ゲストY")).unwrap();
    assert_eq!(duets.len(), 1);
    assert_eq!(track_ids(&duets[0].tracks), ["t1"]);
    assert!(
        find_album_artist_albums(&conn, Some("ゲストY"))
            .unwrap()
            .is_empty()
    );
}

/// ジャンルが複数ある曲は、それぞれのジャンルに入り、絞り込みでも値ごとに一致する
#[test]
fn test_multiple_genres_are_listed_and_filtered_by_each_value() {
    let conn = setup_test_db();
    insert_test_track(
        &conn,
        "t1",
        "曲A",
        "アーティストX",
        "アルバム1",
        "Rock; Pop",
    );
    insert_test_track(
        &conn,
        "t2",
        "曲B",
        "アーティストY; ゲスト",
        "アルバム2",
        "Pop",
    );
    insert_test_track(
        &conn,
        "t3",
        "曲C",
        "アーティストZ",
        "アルバム3",
        "Jazz;Rock",
    );
    conn.execute("UPDATE tracks SET duration = 10", []).unwrap();

    let genres = find_genre_summaries(&conn).unwrap();
    assert_eq!(
        genres
            .iter()
            .map(|genre| (genre.name.as_str(), genre.track_count, genre.total_duration))
            .collect::<Vec<_>>(),
        [("Jazz", 1, 10), ("Pop", 2, 20), ("Rock", 2, 20)]
    );
    // 代表の曲は、そのジャンルの曲の最初の曲
    let rock = find_genre_tracks(&conn, "Rock").unwrap();
    assert_eq!(track_ids(&rock), ["t1", "t3"]);
    assert_eq!(genres[2].representative_track_id, "t1");
    assert!(find_genre_tracks(&conn, "Rock; Pop").unwrap().is_empty());

    assert_eq!(find_unique_genres(&conn).unwrap(), ["Jazz", "Pop", "Rock"]);
    assert_eq!(
        find_unique_artists(&conn).unwrap(),
        ["アーティストX", "アーティストY", "アーティストZ", "ゲスト"]
    );

    let mut pop: Vec<String> = track_ids(&find_genre_tracks(&conn, "Pop").unwrap())
        .into_iter()
        .map(str::to_string)
        .collect();
    pop.sort();
    assert_eq!(pop, ["t1", "t2"]);
}

#[test]
fn test_find_artist_albums() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "beta", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "Alpha", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "Alpha", "ロック");
    insert_test_track(&conn, "t4", "曲D", "アーティストY", "Alpha", "ポップ");
    set_track_position(&conn, "t2", None, Some(2), Some(20));
    set_track_position(&conn, "t3", None, Some(1), Some(30));
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, artist, format, file_size) VALUES ('t5', '/test/t5.mp3', 't5.mp3', 'アーティストX', 'mp3', 1)",
            [],
        )
        .unwrap();

    let albums = find_artist_albums(&conn, "アーティストX").unwrap();

    let names: Vec<&str> = albums.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "beta", UNKNOWN_ALBUM]);
    assert_eq!(track_ids(&albums[0].tracks), ["t3", "t2"]);
    assert_eq!(albums[0].track_count, 2);
    assert_eq!(albums[0].total_duration, 50);
    assert_eq!(albums[0].representative_track_id, "t3");
    assert_eq!(albums[0].artist.as_deref(), Some("アーティストX"));
    assert_eq!(track_ids(&albums[2].tracks), ["t5"]);

    // 一覧の件数・代表の曲と一致する
    let summary = &find_artist_summaries(&conn).unwrap()[0];
    assert_eq!(summary.album_count as usize, albums.len());
    assert_eq!(
        summary.representative_track_id,
        albums[0].representative_track_id
    );
    assert!(find_artist_albums(&conn, "いない").unwrap().is_empty());
}

#[test]
fn test_find_genre_summaries_and_tracks() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストY", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム2", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t4", "曲D", "アーティストY", "アルバム2", "ポップ");
    set_track_position(&conn, "t1", None, None, Some(10));
    set_track_position(&conn, "t2", None, None, Some(20));
    set_track_position(&conn, "t3", None, None, Some(30));

    let genres = find_genre_summaries(&conn).unwrap();

    assert_eq!(
        genres,
        [
            TagValueSummary {
                name: "ポップ".to_string(),
                track_count: 1,
                total_duration: 0,
                representative_track_id: "t4".to_string(),
            },
            // 代表の曲は、アーティスト → アルバムの順で最初の曲
            TagValueSummary {
                name: "ロック".to_string(),
                track_count: 3,
                total_duration: 60,
                representative_track_id: "t3".to_string(),
            },
        ]
    );

    let tracks = find_genre_tracks(&conn, "ロック").unwrap();
    assert_eq!(track_ids(&tracks), ["t3", "t2", "t1"]);
    assert!(find_genre_tracks(&conn, "ないジャンル").unwrap().is_empty());
}

#[test]
fn test_genre_summaries_are_sorted_by_normalized_name() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ろっく");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム1", "パンク");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "アルバム1", "Jazz");
    insert_test_track(&conn, "t4", "曲D", "アーティストX", "アルバム1", "Ｂlues");

    let names: Vec<String> = find_genre_summaries(&conn)
        .unwrap()
        .into_iter()
        .map(|genre| genre.name)
        .collect();

    // 全角と半角・ひらがなとカタカナをそろえた順（文字コードのままなら、全角の「Ｂ」とカタカナが後ろになる）
    assert_eq!(names, ["Ｂlues", "Jazz", "パンク", "ろっく"]);
}

/// 作曲者は、ジャンルと同じく、複数ある曲をそれぞれの作曲者に入れる（ADR-189）
#[test]
fn test_find_composer_summaries_and_tracks() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストY", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム2", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t4", "曲D", "アーティストZ", "アルバム1", "ロック");
    for (id, composer) in [
        ("t1", "Lennon; McCartney"),
        ("t2", "McCartney"),
        // 名前の一部が同じだけの作曲者は、別の作曲者
        ("t3", "McCartney Jr."),
    ] {
        conn.execute(
            "UPDATE tracks SET composer = ?2, duration = 10 WHERE id = ?1",
            [id, composer],
        )
        .unwrap();
    }

    let summary = |name: &str, track_count, representative: &str| TagValueSummary {
        name: name.to_string(),
        track_count,
        total_duration: track_count * 10,
        representative_track_id: representative.to_string(),
    };
    // 作曲者のない曲（t4）は、一覧に入らない
    assert_eq!(
        find_composer_summaries(&conn).unwrap(),
        [
            summary("Lennon", 1, "t1"),
            summary("McCartney", 2, "t2"),
            summary("McCartney Jr.", 1, "t3"),
        ]
    );

    let tracks = find_composer_tracks(&conn, "McCartney").unwrap();
    assert_eq!(track_ids(&tracks), ["t2", "t1"]);
    // 分ける前の文字列では、引けない（一覧に出る名前ではない）
    assert!(
        find_composer_tracks(&conn, "Lennon; McCartney")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn test_find_unique_artists() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム2", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストY", "アルバム1", "ポップ");

    let artists = find_unique_artists(&conn).unwrap();
    assert_eq!(artists.len(), 2);
    assert!(artists.contains(&"アーティストX".to_string()));
    assert!(artists.contains(&"アーティストY".to_string()));
}

#[test]
fn test_find_unique_albums() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t3", "曲C", "アーティストY", "アルバム2", "ポップ");

    let albums = find_unique_albums(&conn).unwrap();
    assert_eq!(albums.len(), 2);
}

#[test]
fn test_find_unique_genres() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");

    let genres = find_unique_genres(&conn).unwrap();
    assert_eq!(genres.len(), 2);
}

#[test]
fn test_map_track_row_is_favorite_conversion() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    // is_favorite = 0 → false
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert!(!track.is_favorite);

    // is_favorite = 1 → true
    conn.execute("UPDATE tracks SET is_favorite = 1 WHERE id = 't1'", [])
        .unwrap();
    let track = find_track_by_id(&conn, "t1").unwrap();
    assert!(track.is_favorite);
}

/// 部分更新用の空メタデータを作成
fn empty_metadata() -> Metadata {
    Metadata {
        title: None,
        artist: None,
        album: None,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        album_artist: None,
        composer: None,
        ..Default::default()
    }
}

#[test]
fn test_track_exists() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    assert!(track_exists(&conn, "t1").unwrap());
    assert!(!track_exists(&conn, "nonexistent").unwrap());
}

#[test]
fn test_update_track_metadata_partial_updates_only_some_fields() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    // titleのみ更新（他フィールドは不変であること）
    let metadata = Metadata {
        title: Some("新タイトル".to_string()),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &metadata, "2026-01-01T00:00:00+00:00").unwrap();

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.title, Some("新タイトル".to_string()));
    assert_eq!(track.artist, Some("アーティストX".to_string()));
    assert_eq!(track.album, Some("アルバム1".to_string()));
    assert_eq!(track.genre, Some("ロック".to_string()));
    assert_eq!(track.updated_at, "2026-01-01T00:00:00+00:00");
}

/// コンピレーションの印: 1曲の編集は渡した値（ないものは外す）、一括編集は選んだ時だけ変える
#[test]
fn test_update_track_metadata_records_the_compilation_flag() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲", "アーティストA", "アルバム", "ロック");
    let compilation = |conn: &Connection| find_track_by_id(conn, "t1").unwrap().compilation;

    let metadata = Metadata {
        title: Some("曲".to_string()),
        compilation: Some(true),
        ..Default::default()
    };
    update_track_metadata(&conn, "t1", &metadata).unwrap();
    assert!(compilation(&conn));
    // 一括編集で、印を選んでいない時は変えない
    let partial = Metadata {
        genre: Some("ポップ".to_string()),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &partial, "2026-01-01T00:00:00+00:00").unwrap();
    assert!(compilation(&conn));
    let off = Metadata {
        compilation: Some(false),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &off, "2026-01-01T00:00:00+00:00").unwrap();
    assert!(!compilation(&conn));
    let on = Metadata {
        compilation: Some(true),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &on, "2026-01-01T00:00:00+00:00").unwrap();
    assert!(compilation(&conn));
    // 1曲の編集で印を外す（編集画面は、外した印をNoneで渡す）
    let cleared = Metadata {
        title: Some("曲".to_string()),
        ..Default::default()
    };
    update_track_metadata(&conn, "t1", &cleared).unwrap();
    assert!(!compilation(&conn));
}

/// アルバムアート・歌詞があるかの印（埋め込みのアート・歌詞・フォルダの画像・歌詞ファイル。ADR-192）
fn content_flags(conn: &Connection, id: &str) -> (bool, bool, Option<bool>, Option<bool>) {
    conn.query_row(
        "SELECT embedded_art, embedded_lyrics, folder_art, lyrics_file FROM tracks WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )
    .unwrap()
}

/// 埋め込みの印は、ファイルを読む・書く時に変わり、フォルダの印は、ファイルを移すと空に戻る
#[test]
fn test_album_art_and_lyrics_flags_follow_writes() {
    let conn = setup_test_db();
    let mut track = Track {
        embedded: EmbeddedContent {
            art: true,
            lyrics: true,
        },
        ..crate::test_support::track("t1", "/test/t1.mp3")
    };
    insert_track(&conn, &track, None).unwrap();
    assert_eq!(content_flags(&conn, "t1"), (true, true, None, None));
    // 読み書きの往復で失わない
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().embedded,
        track.embedded
    );

    let both = Sidecars {
        folder_art: true,
        lyrics_file: false,
    };
    set_track_sidecars(&conn, "t1", both).unwrap();
    set_track_embedded_art(&conn, "t1", false).unwrap();
    let recorded = (Some(true), Some(false));
    let flags = |art, lyrics| (art, lyrics, recorded.0, recorded.1);
    assert_eq!(content_flags(&conn, "t1"), flags(false, true));

    // 1曲の編集は渡した値（ない・空なら、歌詞なし）、一括編集は歌詞を入れた時だけ変える
    let now = "2026-01-01T00:00:00+00:00";
    update_track_metadata(&conn, "t1", &empty_metadata()).unwrap();
    assert_eq!(content_flags(&conn, "t1"), flags(false, false));
    let lyrics = |text: &str| Metadata {
        lyrics: Some(text.to_string()),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &lyrics("歌詞"), now).unwrap();
    assert_eq!(content_flags(&conn, "t1"), flags(false, true));
    let genre = Metadata {
        genre: Some("ポップ".to_string()),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &genre, now).unwrap();
    assert_eq!(content_flags(&conn, "t1"), flags(false, true));
    update_track_metadata_partial(&conn, "t1", &lyrics("  "), now).unwrap();
    assert_eq!(content_flags(&conn, "t1"), flags(false, false));

    // ファイルの読み直しは、埋め込みの印だけを変える
    update_track_by_file_path(&conn, &track, None).unwrap();
    assert_eq!(content_flags(&conn, "t1"), flags(true, true));

    // 移したファイルは、埋め込みはそのままで、フォルダの印を確かめ直すまで空にする
    relink_track(&conn, "t1", "/test/b/t1.mp3", "t1.mp3", None, None).unwrap();
    assert_eq!(content_flags(&conn, "t1"), (true, true, None, None));

    // ファイルの入れ替えは、埋め込みの印も新しいファイルのものにする
    set_track_sidecars(&conn, "t1", both).unwrap();
    track.file_path = "/test/c/t1.m4a".to_string();
    track.embedded.lyrics = false;
    replace_track_file(&conn, "t1", &track, None).unwrap();
    assert_eq!(content_flags(&conn, "t1"), (true, false, None, None));

    set_track_sidecars(&conn, "t1", both).unwrap();
    track.file_path = "/test/d/t1.m4a".to_string();
    track.embedded.art = false;
    relink_track_to_file(&conn, "t1", &track, None).unwrap();
    assert_eq!(content_flags(&conn, "t1"), (false, false, None, None));
}

/// 文字列の項目に空の値を渡すと、その項目を空（NULL）にする
#[test]
fn test_update_track_metadata_partial_clears_fields_with_empty_values() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    set_album_artist(&conn, "t1", "Various Artists");

    let metadata = Metadata {
        genre: Some(String::new()),
        album_artist: Some(String::new()),
        ..empty_metadata()
    };
    update_track_metadata_partial(&conn, "t1", &metadata, "2026-01-01T00:00:00+00:00").unwrap();

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.genre, None);
    assert_eq!(track.album_artist, None);
    // 渡していない項目は変えない
    assert_eq!(track.title, Some("曲A".to_string()));
    assert_eq!(track.album, Some("アルバム1".to_string()));
    // 空にしたジャンルは、ジャンルの一覧から消える
    assert!(find_genre_summaries(&conn).unwrap().is_empty());
}

#[test]
fn test_update_track_metadata_partial_not_found() {
    let conn = setup_test_db();

    // 存在しないID + 更新フィールドあり → NotFound
    let metadata = Metadata {
        title: Some("新タイトル".to_string()),
        ..empty_metadata()
    };
    let result =
        update_track_metadata_partial(&conn, "nonexistent", &metadata, "2026-01-01T00:00:00+00:00");
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("トラックが見つかりません")
    );

    // 存在しないID + 更新フィールドなし → NotFound
    let result = update_track_metadata_partial(
        &conn,
        "nonexistent",
        &empty_metadata(),
        "2026-01-01T00:00:00+00:00",
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("トラックが見つかりません")
    );
}

/// 存在しないfile_pathへの更新は成功扱いにせずエラーにする
#[test]
fn test_update_track_by_file_path_not_found() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    let mut track = find_track_by_id(&conn, "t1").unwrap();
    track.title = Some("新タイトル".to_string());

    // 既存パスなら更新される
    update_track_by_file_path(&conn, &track, None).unwrap();
    assert_eq!(
        find_track_by_id(&conn, "t1").unwrap().title,
        Some("新タイトル".to_string())
    );

    // 存在しないパスならNotFound
    track.file_path = "/test/unknown.mp3".to_string();
    let result = update_track_by_file_path(&conn, &track, None);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("更新対象のトラックが見つかりません")
    );
}

#[test]
fn test_find_all_file_paths() {
    let conn = setup_test_db();
    assert!(find_all_file_paths(&conn).unwrap().is_empty());

    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");

    let paths = find_all_file_paths(&conn).unwrap();
    assert_eq!(paths.len(), 2);
    assert!(paths.contains("/test/t1.mp3"));
    assert!(paths.contains("/test/t2.mp3"));
    assert!(!paths.contains("/test/unknown.mp3"));
}

#[test]
fn test_find_track_paths() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    insert_test_track(&conn, "t2", "曲B", "アーティストY", "アルバム2", "ポップ");

    let paths = find_track_paths(&conn).unwrap();
    assert_eq!(paths.len(), 2);
    assert!(paths.contains(&("t1".to_string(), "/test/t1.mp3".to_string())));
    assert!(paths.contains(&("t2".to_string(), "/test/t2.mp3".to_string())));
}

/// ファイルから読み直した内容での更新は、評価をファイルの値にし、
/// タグで持てないお気に入り・再生回数は変えない
#[test]
fn test_update_track_by_file_path_takes_rating_from_file() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    conn.execute(
        "UPDATE tracks SET rating = 2, is_favorite = 1, play_count = 7 WHERE id = 't1'",
        [],
    )
    .unwrap();

    // ファイルから作ったトラック（評価はタグの値、お気に入り・再生回数は初期値）
    let mut from_file = find_track_by_id(&conn, "t1").unwrap();
    from_file.rating = 5;
    from_file.is_favorite = false;
    from_file.play_count = 0;
    from_file.track_number = Some(3);
    update_track_by_file_path(&conn, &from_file, None).unwrap();

    let track = find_track_by_id(&conn, "t1").unwrap();
    assert_eq!(track.rating, 5);
    assert_eq!(track.track_number, Some(3));
    assert!(track.is_favorite);
    assert_eq!(track.play_count, 7);

    // 新規の登録でも、ファイルの評価を記録する
    from_file.id = "t2".to_string();
    from_file.file_path = "/test/t2.mp3".to_string();
    from_file.rating = 3;
    insert_track(&conn, &from_file, None).unwrap();
    assert_eq!(find_track_by_id(&conn, "t2").unwrap().rating, 3);
}

#[test]
fn test_set_track_rating() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");

    set_track_rating(&conn, "t1", 4).unwrap();
    assert_eq!(find_track_by_id(&conn, "t1").unwrap().rating, 4);

    // 存在しないID → NotFound
    assert!(matches!(
        set_track_rating(&conn, "nonexistent", 3),
        Err(AppError::NotFound(_))
    ));
}

/// 任意のパスでトラックを挿入する（フォルダ単位の操作のテスト用）
fn insert_track_at(conn: &Connection, id: &str, path: &str, modified_at: Option<i64>) {
    conn.execute(
            "INSERT INTO tracks (id, file_path, file_name, format, file_size, file_modified_at, created_at, updated_at)
             VALUES (?1, ?2, 'f.mp3', 'mp3', 1000, ?3, datetime('now'), datetime('now'))",
            rusqlite::params![id, path, modified_at],
        )
        .expect("failed to insert a test track");
}

#[test]
fn test_tracks_under_prefix_are_case_sensitive_and_exclude_siblings() {
    let conn = setup_test_db();
    insert_track_at(&conn, "a", "/music/a.mp3", Some(10));
    insert_track_at(&conn, "b", "/music/sub/b.mp3", None);
    insert_track_at(&conn, "c", "/music2/c.mp3", None);
    insert_track_at(&conn, "d", "/Music/d.mp3", None);
    insert_track_at(&conn, "e", "/music/日本語/e.mp3", None);
    // 範囲の境界（区切り文字の前後の文字）
    insert_track_at(&conn, "f", "/music0/f.mp3", None);
    insert_track_at(&conn, "g", "/music.mp3", None);

    let mut ids: Vec<String> = find_track_file_states_under(&conn, "/music/")
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    ids.sort();
    assert_eq!(ids, ["a", "b", "e"]);
    assert_eq!(count_tracks_under(&conn, "/music/").unwrap(), 3);
    assert_eq!(count_all_tracks(&conn).unwrap(), 7);

    let state = find_track_file_states_under(&conn, "/music/")
        .unwrap()
        .into_iter()
        .find(|t| t.id == "a")
        .unwrap();
    assert_eq!(state.file_size, 1000);
    assert_eq!(state.file_modified_at, Some(10));
}

#[test]
fn test_prefix_upper_bound() {
    assert_eq!(prefix_upper_bound("/music/"), "/music0");
    assert_eq!(prefix_upper_bound("C:\\Music\\"), "C:\\Music]");
    // ASCII以外の文字も、次のコードポイントの文字にする（U+697D → U+697E）
    assert_eq!(prefix_upper_bound("/音楽"), "/音\u{697E}");
}

#[test]
fn test_tracks_under_prefix_use_file_path_index() {
    let conn = setup_test_db();
    let plan: String = conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM tracks WHERE file_path >= ?1 AND file_path < ?2",
                ["/music/", "/music0"],
                |row| row.get(3),
            )
            .unwrap();
    assert!(plan.contains("INDEX"), "インデックスを使わない: {}", plan);
}

#[test]
fn test_delete_tracks_under_cascades_to_playlists() {
    let conn = setup_test_db();
    insert_track_at(&conn, "a", "/music/a.mp3", None);
    insert_track_at(&conn, "c", "/other/c.mp3", None);
    conn.execute(
        "INSERT INTO playlists (id, name) VALUES ('p', 'プレイリスト')",
        [],
    )
    .unwrap();
    conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('p', 'a', 0), ('p', 'c', 1)",
            [],
        )
        .unwrap();

    assert_eq!(delete_tracks_under(&conn, "/music/").unwrap(), 1);
    assert_eq!(count_all_tracks(&conn).unwrap(), 1);
    let remaining: i64 = conn
        .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(remaining, 1);
}

#[test]
fn test_insert_and_update_record_file_modified_at() {
    let conn = setup_test_db();
    insert_test_track(&conn, "t1", "曲A", "アーティストX", "アルバム1", "ロック");
    let mut track = find_track_by_id(&conn, "t1").unwrap();

    update_track_by_file_path(&conn, &track, Some(123)).unwrap();
    let modified_at = |conn: &Connection| -> Option<i64> {
        conn.query_row(
            "SELECT file_modified_at FROM tracks WHERE id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(modified_at(&conn), Some(123));

    set_track_file_modified_at(&conn, "t1", 456).unwrap();
    assert_eq!(modified_at(&conn), Some(456));

    set_track_file_state(&conn, "t1", 2048, Some(999)).unwrap();
    assert_eq!(modified_at(&conn), Some(999));
    assert_eq!(find_track_by_id(&conn, "t1").unwrap().file_size, 2048);

    track.id = "t2".to_string();
    track.file_path = "/test/t2.mp3".to_string();
    track.replay_gain = ReplayGain {
        track_gain: Some(1.5),
        track_peak: Some(0.5),
        album_gain: None,
        album_peak: Some(0.75),
    };
    insert_track(&conn, &track, Some(789)).unwrap();
    assert_eq!(
        find_track_by_id(&conn, "t2").unwrap().replay_gain,
        track.replay_gain
    );
    let inserted: Option<i64> = conn
        .query_row(
            "SELECT file_modified_at FROM tracks WHERE id = 't2'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(inserted, Some(789));
}
