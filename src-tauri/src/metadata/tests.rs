//! `metadata`のテスト（行数が多いため、別のファイルに置く。ADR-168）

use super::test_images::{jpeg, png};
use super::*;

#[test]
fn test_extract_all_file_info_nonexistent_file() {
    let result = extract_all_file_info(Path::new("nonexistent.mp3"));
    assert!(result.is_err());
}

#[test]
fn test_parse_gain_db() {
    assert_eq!(parse_gain_db("-6.48 dB"), Some(-6.48));
    assert_eq!(parse_gain_db("+1.20 dB"), Some(1.2));
    assert_eq!(parse_gain_db(" -3.5dB "), Some(-3.5));
    assert_eq!(parse_gain_db("2"), Some(2.0));
    // 壊れた値・ありえない値は無視する
    assert_eq!(parse_gain_db("loud"), None);
    assert_eq!(parse_gain_db("NaN dB"), None);
    assert_eq!(parse_gain_db("-120 dB"), None);
}

#[test]
fn test_parse_peak() {
    assert_eq!(parse_peak("0.988769"), Some(0.988769));
    assert_eq!(parse_peak("1.2"), Some(1.2));
    // 無音の曲のピーク（音量の解析が書く値）
    assert_eq!(parse_peak("0.000000"), Some(0.0));
    assert_eq!(parse_peak("0"), Some(0.0));
    assert_eq!(parse_peak("-1"), None);
    assert_eq!(parse_peak("peak"), None);
}

#[test]
fn test_parse_r128_gain_converts_to_replay_gain_reference() {
    // -6 dB（R128の基準） = -1 dB（ReplayGainの基準）
    assert_eq!(parse_r128_gain("-1536"), Some(-1.0));
    assert_eq!(parse_r128_gain("0"), Some(5.0));
    assert_eq!(parse_r128_gain("-6.5"), None);
}

#[test]
fn test_extract_replay_gain_prefers_replay_gain_over_r128() {
    use lofty::tag::{ItemValue, TagItem, TagType};

    let mut tag = Tag::new(TagType::VorbisComments);
    let mut set = |key: ItemKey, value: &str| {
        tag.insert(TagItem::new(key, ItemValue::Text(value.to_string())));
    };
    set(ItemKey::ReplayGainTrackGain, "-7.00 dB");
    set(ItemKey::ReplayGainTrackPeak, "0.95");
    set(ItemKey::R128TrackGain, "-512");
    set(ItemKey::R128AlbumGain, "-1024");

    assert_eq!(
        extract_replay_gain(&tag),
        ReplayGain {
            track_gain: Some(-7.0),
            track_peak: Some(0.95),
            // アルバムはReplayGainのタグがないため、R128から変換する（-4 + 5 = 1 dB）
            album_gain: Some(1.0),
            album_peak: None,
        }
    );
}

#[test]
fn test_apply_metadata_clears_missing_fields_only_when_asked() {
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title("Old Title".to_string());
    tag.set_artist("Old Artist".to_string());
    tag.set_genre("Rock".to_string());

    let metadata = Metadata {
        title: Some("New Title".to_string()),
        artist: None,
        album: None,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        album_artist: None,
        composer: None,
        ..Default::default()
    };

    // 一括編集: 値がない項目は変えない
    apply_metadata(&mut tag, &metadata, false);
    assert_eq!(tag.title().as_deref(), Some("New Title"));
    assert_eq!(tag.artist().as_deref(), Some("Old Artist"));
    assert_eq!(tag.genre().as_deref(), Some("Rock"));

    // 1曲の編集: 空にした項目はタグから取り除く
    apply_metadata(&mut tag, &metadata, true);
    assert_eq!(tag.title().as_deref(), Some("New Title"));
    assert_eq!(tag.artist(), None);
    assert_eq!(tag.genre(), None);
}

/// 編集画面のすべての項目に値を入れたメタデータ
pub(super) fn full_metadata() -> Metadata {
    Metadata {
        title: Some("タイトル".to_string()),
        artist: Some("アーティスト".to_string()),
        album: Some("アルバム".to_string()),
        genre: Some("Jazz".to_string()),
        year: Some(2021),
        track_number: Some(3),
        disc_number: Some(1),
        album_artist: Some("アルバムアーティスト".to_string()),
        composer: Some("作曲者".to_string()),
        track_total: Some(12),
        disc_total: Some(2),
        grouping: Some("グループ".to_string()),
        bpm: Some(128),
        compilation: Some(true),
        comment: Some("コメント\n2行目".to_string()),
        lyrics: Some("歌詞の1行目\n歌詞の2行目".to_string()),
        title_sort: Some("たいとる".to_string()),
        artist_sort: Some("あーてぃすと".to_string()),
        album_sort: Some("あるばむ".to_string()),
        album_artist_sort: Some("あるばむあーてぃすと".to_string()),
        release_date: Some("2021-04-05".to_string()),
        lyricist: Some("作詞者A; 作詞者B".to_string()),
        conductor: Some("指揮者".to_string()),
        remixer: Some("リミキサー".to_string()),
        label: Some("レーベル".to_string()),
        original_date: Some("1987-06-05".to_string()),
        copyright: Some("℗ 2021 Label; All rights reserved".to_string()),
        work: Some("交響曲第9番".to_string()),
        movement: Some("第4楽章".to_string()),
    }
}

/// 読み書きを確かめる形式（タグの種類が違うもの）のファイルを、一時フォルダに用意する
///
/// WAV（ID3v2）は生成し、MP3（ID3v2）・M4A（MP4）・FLAC / Ogg Vorbis / Opus / Oggの中のFLAC
/// （Vorbisコメント）・WavPack / APE（APEv2）は、再生エンジンのテスト用のファイルを写す。
pub(super) fn tag_test_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let fixtures = crate::test_support::playback_fixtures_dir();
    let mut files = vec![dir.join("generated.wav")];
    write_test_wav(&files[0]);
    for name in [
        "lame.mp3",
        "flac.flac",
        "apple_aac.m4a",
        "vorbis.ogg",
        "opus.opus",
        "ogg_flac.ogg",
        "wavpack.wv",
        "monkey.ape",
    ] {
        let file = dir.join(name);
        std::fs::copy(fixtures.join(name), &file).unwrap();
        files.push(file);
    }
    files
}

/// 編集画面のすべての項目を書き込み、読み直して同じ値を取得できる（タグの種類ごと）
#[test]
fn test_every_editor_field_round_trips_in_every_tag_type() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    for file in tag_test_files(&dir) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let metadata = full_metadata();

        update_file_metadata(&file, &metadata, true).unwrap();
        assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");
        // 取り込みで読む項目（一覧に使う項目）も、同じ値になる
        let library = extract_all_file_info(&file).unwrap().metadata;
        assert_eq!(library.track_number, Some(3), "{name}");
        assert_eq!(library.disc_number, Some(1), "{name}");
        assert_eq!(
            library.album_artist.as_deref(),
            Some("アルバムアーティスト"),
            "{name}"
        );
        assert_eq!(library.sort_tags(), metadata.sort_tags(), "{name}");
        // コンピレーションの印も、取り込みで読む（アルバムのまとめ方に使う。ADR-093）
        assert_eq!(library.compilation, Some(true), "{name}");
        // 一括編集: 値のある項目だけを変える
        let partial = Metadata {
            composer: Some("別の作曲者".to_string()),
            compilation: Some(false),
            ..Default::default()
        };
        update_file_metadata(&file, &partial, false).unwrap();
        let expected = Metadata {
            composer: Some("別の作曲者".to_string()),
            compilation: None,
            ..metadata.clone()
        };
        assert_eq!(read_file_tags(&file).unwrap(), expected, "{name}");

        // 空の値は、その項目だけをタグから取り除く（タグの一括ツールで、置換の結果が空になった場合）
        let removal = Metadata {
            genre: Some(String::new()),
            album_artist: Some(String::new()),
            artist_sort: Some(String::new()),
            ..Default::default()
        };
        update_file_metadata(&file, &removal, false).unwrap();
        let expected = Metadata {
            genre: None,
            album_artist: None,
            artist_sort: None,
            ..expected
        };
        assert_eq!(read_file_tags(&file).unwrap(), expected, "{name}");

        // 1曲の編集: 空にした項目は、タグから取り除く
        let cleared = Metadata {
            title: Some("タイトルだけ".to_string()),
            ..Default::default()
        };
        update_file_metadata(&file, &cleared, true).unwrap();
        assert_eq!(read_file_tags(&file).unwrap(), cleared, "{name}");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 日付は、年・年月・年月日だけを受け付ける
#[test]
fn test_parse_date_accepts_partial_dates_only() {
    for valid in ["1999", "1999-05", "1999-05-03", "2024-02-29"] {
        assert_eq!(
            parse_date(valid).and_then(date_text).as_deref(),
            Some(valid)
        );
    }
    for invalid in [
        "",
        "99",
        "0999",
        "1999-5",
        "1999-13",
        "1999-00",
        "2023-02-29",
        "1999-05-03-01",
        "1999/05/03",
        "1999-05-03T00:00:00",
        "1999-",
        "+999",
        "１９９９",
    ] {
        assert!(parse_date(invalid).is_none(), "{invalid}");
        assert!(
            validate_metadata(&Metadata {
                original_date: Some(invalid.to_string()),
                ..Default::default()
            })
            .is_err(),
            "{invalid}"
        );
    }
}

/// 発売日は、年と同じ項目の月日まで書き換える。同じ日付なら、時刻を残す
#[test]
fn test_release_date_shares_the_tag_with_the_year() {
    let date = |tag: &Tag| tag.get_string(ItemKey::RecordingDate).map(str::to_string);
    let written = |tag: &mut Tag, release_date: Option<&str>, year: Option<i32>| {
        let metadata = Metadata {
            release_date: release_date.map(str::to_string),
            year,
            ..Default::default()
        };
        apply_metadata(tag, &metadata, true);
    };
    let mut tag = Tag::new(TagType::Mp4Ilst);
    let purchased = "2004-06-15T07:00:00";
    tag.insert_text(ItemKey::RecordingDate, purchased.to_string());
    let shown = editor_metadata(&tag);
    assert_eq!(shown.release_date.as_deref(), Some("2004-06-15"));
    assert_eq!(shown.year, Some(2004));

    written(&mut tag, Some("2004-06-15"), Some(2004));
    assert_eq!(date(&tag).as_deref(), Some(purchased));
    // 月日を消した入力（年だけ）は、年だけにする
    written(&mut tag, Some("2004"), Some(2004));
    assert_eq!(date(&tag).as_deref(), Some("2004"));
    written(&mut tag, Some("1999-05"), Some(2004));
    assert_eq!(date(&tag).as_deref(), Some("1999-05"));
    // 年だけを渡した時は、月日を残す
    written(&mut tag, Some("1999-05-03"), None);
    written(&mut tag, None, Some(2001));
    assert_eq!(date(&tag).as_deref(), Some("2001-05-03"));
    written(&mut tag, None, None);
    assert_eq!(date(&tag), None);

    // 正しくない月日は、画面に出さない
    tag.insert_text(ItemKey::RecordingDate, "1999-00-00".to_string());
    assert_eq!(editor_metadata(&tag).release_date.as_deref(), Some("1999"));
}

/// ほかのアプリが書いた、画面に出さない値を、保存で消さない
#[test]
fn test_saving_unchanged_details_keeps_the_values_of_other_apps() {
    let text = |key: ItemKey, value: &str| TagItem::new(key, ItemValue::Text(value.to_string()));
    let mut tag = Tag::new(TagType::VorbisComments);
    for item in [
        // Picardは、`ORIGINALDATE`と`ORIGINALYEAR`の両方を書く
        text(ItemKey::OriginalReleaseDate, "1987"),
        text(ItemKey::OriginalReleaseDate, "1987-06-05"),
        text(ItemKey::Conductor, "A"),
        text(ItemKey::Conductor, "B"),
        text(ItemKey::Publisher, "Publisher"),
        text(ItemKey::Composer, "Composer 1"),
        text(ItemKey::Composer, "Composer 2"),
        // 画面に出すのは、最初の値だけの項目
        text(ItemKey::Work, "Work 1"),
        text(ItemKey::Work, "Work 2"),
    ] {
        tag.push(item);
    }
    let shown = editor_metadata(&tag);
    assert_eq!(shown.original_date.as_deref(), Some("1987-06-05"));
    assert_eq!(shown.conductor.as_deref(), Some("A; B"));
    assert_eq!(shown.label.as_deref(), Some("Publisher"));
    assert_eq!(shown.composer.as_deref(), Some("Composer 1; Composer 2"));

    let before: Vec<TagItem> = tag.items().cloned().collect();
    apply_metadata(&mut tag, &shown, true);
    assert_eq!(tag.items().cloned().collect::<Vec<_>>(), before);

    // 変えた項目は、画面に出していた項目へ書く
    let edited = Metadata {
        label: Some("New Label".to_string()),
        original_date: Some("1986".to_string()),
        ..shown
    };
    apply_metadata(&mut tag, &edited, true);
    assert_eq!(tag.get_string(ItemKey::Publisher), Some("New Label"));
    assert_eq!(tag.get_string(ItemKey::Label), None);
    assert_eq!(
        tag.get_strings(ItemKey::OriginalReleaseDate)
            .collect::<Vec<_>>(),
        ["1986"]
    );

    // 日付として読めない値は、画面に出せないため、空のまま保存しても取り除かない
    tag.insert_text(ItemKey::OriginalReleaseDate, "Spring 1987".to_string());
    assert_eq!(editor_metadata(&tag).original_date, None);
    apply_metadata(&mut tag, &Metadata::default(), true);
    assert_eq!(
        tag.get_string(ItemKey::OriginalReleaseDate),
        Some("Spring 1987")
    );
    assert_eq!(tag.get_string(ItemKey::Publisher), None);
}

/// アーティスト・ジャンル・作曲者は、同じ項目が複数あるタグと、`;`で区切った値を、複数の値として読む
#[test]
fn test_reads_multiple_artists_genres_and_composers() {
    let mut tag = Tag::new(TagType::VorbisComments);
    for artist in ["Artist A", "Artist B"] {
        tag.push(TagItem::new(
            ItemKey::TrackArtist,
            ItemValue::Text(artist.to_string()),
        ));
    }
    for composer in ["Composer A", "Composer B"] {
        tag.push(TagItem::new(
            ItemKey::Composer,
            ItemValue::Text(composer.to_string()),
        ));
    }
    tag.insert_text(ItemKey::Genre, "Rock;Pop".to_string());
    let metadata = library_metadata(&tag);
    assert_eq!(metadata.artist.as_deref(), Some("Artist A; Artist B"));
    assert_eq!(metadata.genre.as_deref(), Some("Rock; Pop"));
    assert_eq!(metadata.composer.as_deref(), Some("Composer A; Composer B"));

    // 複数の値でない項目は、そのまま（`/`・`,`・`&`では分けない）
    let mut tag = Tag::new(TagType::Id3v2);
    tag.insert_text(ItemKey::TrackArtist, "AC/DC".to_string());
    tag.insert_text(ItemKey::Genre, "Rock, Pop & Soul".to_string());
    tag.insert_text(ItemKey::Composer, "Lennon/McCartney".to_string());
    let metadata = library_metadata(&tag);
    assert_eq!(metadata.artist.as_deref(), Some("AC/DC"));
    assert_eq!(metadata.genre.as_deref(), Some("Rock, Pop & Soul"));
    assert_eq!(metadata.composer.as_deref(), Some("Lennon/McCartney"));
    assert_eq!(library_metadata(&Tag::new(TagType::Id3v2)).artist, None);
}

/// アーティスト・ジャンルを書き換える時は、タグに書かれていた形（1つの値に`;`で区切る・
/// 値ごとの項目）を保つ
#[test]
fn test_multi_value_fields_keep_the_form_of_the_tag() {
    let strings = |tag: &Tag, key: ItemKey| -> Vec<String> {
        tag.get_strings(key).map(str::to_string).collect()
    };
    let apply = |tag: &mut Tag, value: &str| {
        apply_multi_value(tag, ItemKey::Genre, &Some(value.to_string()), true);
    };

    // 1つの値に`;`で区切って書かれていたタグ
    let mut tag = Tag::new(TagType::VorbisComments);
    tag.insert_text(ItemKey::Genre, "Rock;Pop".to_string());
    // 同じ値なら、タグを変えない（書かれていた文字列のまま）
    apply(&mut tag, "Rock; Pop");
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock;Pop"]);
    // 値を変えると、同じ形（1つの値）で書く
    apply(&mut tag, "Rock; Pop; Jazz");
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock; Pop; Jazz"]);

    // 値ごとの項目だったタグは、値ごとの項目のまま
    let mut tag = Tag::new(TagType::VorbisComments);
    for genre in ["Rock", "Pop"] {
        tag.push(TagItem::new(
            ItemKey::Genre,
            ItemValue::Text(genre.to_string()),
        ));
    }
    apply(&mut tag, "Rock;Pop");
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock", "Pop"]);
    apply(&mut tag, "Rock; Jazz ; Rock");
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock", "Jazz"]);

    // 1つの値だったタグを複数にした時は、値ごとの項目として書く
    let mut tag = Tag::new(TagType::Id3v2);
    tag.insert_text(ItemKey::Genre, "Rock".to_string());
    apply(&mut tag, "Rock; Pop");
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock", "Pop"]);
    // 1つの値に戻すと、1つの項目（渡された文字列のまま）
    apply(&mut tag, "AC/DC, Live");
    assert_eq!(strings(&tag, ItemKey::Genre), ["AC/DC, Live"]);

    // 空の値・`;`だけの値は、項目を取り除く。値がなければ、`clear_missing`の時だけ取り除く
    apply(&mut tag, " ; ");
    assert!(strings(&tag, ItemKey::Genre).is_empty());
    tag.insert_text(ItemKey::Genre, "Rock".to_string());
    apply_multi_value(&mut tag, ItemKey::Genre, &None, false);
    assert_eq!(strings(&tag, ItemKey::Genre), ["Rock"]);
    apply_multi_value(&mut tag, ItemKey::Genre, &None, true);
    assert!(strings(&tag, ItemKey::Genre).is_empty());
}

/// 複数のアーティスト・ジャンルを書き込み、読み直して同じ値を取得できる（タグの種類ごと）
#[test]
fn test_multiple_artists_and_genres_round_trip_in_every_tag_type() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    for file in tag_test_files(&dir) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let items = |key: ItemKey| -> Vec<String> {
            let tagged = read_tagged_file(&file, ParseOptions::new()).unwrap();
            let tag = tagged.primary_tag().unwrap();
            tag.get_strings(key).map(str::to_string).collect()
        };
        let metadata = Metadata {
            title: Some("タイトル".to_string()),
            artist: Some("宇多田ヒカル; AC/DC; Earth, Wind & Fire".to_string()),
            genre: Some("Rock; J-Pop".to_string()),
            ..Default::default()
        };

        update_file_metadata(&file, &metadata, true).unwrap();
        assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");
        let library = extract_all_file_info(&file).unwrap().metadata;
        assert_eq!(library.artist, metadata.artist, "{name}");
        assert_eq!(library.genre, metadata.genre, "{name}");
        // タグには、値ごとの項目として書かれる
        assert_eq!(
            items(ItemKey::TrackArtist),
            ["宇多田ヒカル", "AC/DC", "Earth, Wind & Fire"],
            "{name}"
        );
        assert_eq!(items(ItemKey::Genre), ["Rock", "J-Pop"], "{name}");

        // ほかの項目を変えても、複数の値はそのまま
        let partial = Metadata {
            album: Some("アルバム".to_string()),
            ..Default::default()
        };
        update_file_metadata(&file, &partial, false).unwrap();
        assert_eq!(items(ItemKey::Genre), ["Rock", "J-Pop"], "{name}");
        // 評価を書いても、そのまま
        update_file_rating(&file, 4).unwrap();
        assert_eq!(
            read_file_tags(&file).unwrap().artist,
            metadata.artist,
            "{name}"
        );

        // 1つの値に戻す
        let single = Metadata {
            artist: Some("ZARD".to_string()),
            genre: Some("J-Pop".to_string()),
            ..Default::default()
        };
        update_file_metadata(&file, &single, false).unwrap();
        assert_eq!(items(ItemKey::TrackArtist), ["ZARD"], "{name}");
        assert_eq!(items(ItemKey::Genre), ["J-Pop"], "{name}");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 評価を書き込み・書き換え・取り除きでき、ほかのタグは変わらない（タグの種類ごと）
#[test]
fn test_rating_round_trips_in_every_tag_type() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    for file in tag_test_files(&dir) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let metadata = full_metadata();
        update_file_metadata(&file, &metadata, true).unwrap();
        assert_eq!(extract_all_file_info(&file).unwrap().rating, 0, "{name}");

        // 評価は半分の星の単位（7は星3.5）
        for rating in [8, 7, 1, 3, 5, 9, 10, 2, 0] {
            update_file_rating(&file, rating).unwrap();
            assert_eq!(
                extract_all_file_info(&file).unwrap().rating,
                rating,
                "{name} {rating}"
            );
            assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");
        }

        // 半分の星の評価は、ほかの項目だけを保存しても変わらない（loftyの汎用タグでは、
        // 整数の星に書き換わっていた）
        update_file_rating(&file, 7).unwrap();
        let title_only = Metadata {
            title: Some("別のタイトル".to_string()),
            ..Default::default()
        };
        update_file_metadata(&file, &title_only, false).unwrap();
        assert_eq!(extract_all_file_info(&file).unwrap().rating, 7, "{name}");
        update_file_metadata(&file, &metadata, true).unwrap();
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 半分の星を、MusicBee・MediaMonkeyと同じ値でファイルに書く（ADR-082）
#[test]
fn test_half_star_ratings_are_written_like_musicbee() {
    use lofty::mp4::{AtomData, AtomIdent, Mp4File};

    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = crate::test_support::playback_fixtures_dir();
    let options = ParseOptions::new().read_properties(false);

    // MP3: `POPM`に186（MusicBeeの書き手）。ほかの項目を保存しても変わらない
    let mp3 = dir.join("lame.mp3");
    std::fs::copy(fixtures.join("lame.mp3"), &mp3).unwrap();
    update_file_rating(&mp3, 7).unwrap();
    update_file_metadata(
        &mp3,
        &Metadata {
            title: Some("タイトル".to_string()),
            ..Default::default()
        },
        false,
    )
    .unwrap();
    let popm = |path: &Path| {
        let file =
            MpegFile::read_from(&mut BufReader::new(File::open(path).unwrap()), options).unwrap();
        file.id3v2()
            .unwrap()
            .into_iter()
            .find_map(|frame| match frame {
                lofty::id3::v2::Frame::Popularimeter(popm) => {
                    Some((popm.email.to_string(), popm.rating))
                }
                _ => None,
            })
    };
    assert_eq!(popm(&mp3), Some(("MusicBee".to_string(), 186)));
    // 整数の星は、今までと同じ値（Windows Media Playerと同じ）
    update_file_rating(&mp3, 8).unwrap();
    assert_eq!(popm(&mp3), Some(("MusicBee".to_string(), 196)));

    // ID3v2.3のタグも、v2.3のまま半分の星を書く
    let mp3_v23 = dir.join("v23.mp3");
    std::fs::copy(fixtures.join("lame.mp3"), &mp3_v23).unwrap();
    {
        let mut tagged = read_tagged_file(&mp3_v23, ParseOptions::new()).unwrap();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("v2.3".to_string());
        tagged.insert_tag(tag);
        let tag = tagged.tag(TagType::Id3v2).unwrap().clone();
        lofty::tag::TagExt::save_to_path(&tag, &mp3_v23, WriteOptions::default().use_id3v23(true))
            .unwrap();
    }
    update_file_rating(&mp3_v23, 9).unwrap();
    assert_eq!(
        id3v2_version(&mp3_v23, FileType::Mpeg),
        Some(Id3v2Version::V3)
    );
    assert_eq!(popm(&mp3_v23), Some(("MusicBee".to_string(), 242)));
    assert_eq!(extract_all_file_info(&mp3_v23).unwrap().rating, 9);

    // M4A: `rate`に70（文字列。loftyと同じ）
    let m4a = dir.join("apple_aac.m4a");
    std::fs::copy(fixtures.join("apple_aac.m4a"), &m4a).unwrap();
    update_file_rating(&m4a, 7).unwrap();
    update_file_metadata(
        &m4a,
        &Metadata {
            title: Some("タイトル".to_string()),
            ..Default::default()
        },
        false,
    )
    .unwrap();
    let file = Mp4File::read_from(&mut BufReader::new(File::open(&m4a).unwrap()), options).unwrap();
    let rate = file
        .ilst()
        .unwrap()
        .get(&AtomIdent::Fourcc(*b"rate"))
        .and_then(|atom| atom.data().next().cloned());
    assert_eq!(rate, Some(AtomData::UTF8("70".to_string())));
    assert_eq!(extract_all_file_info(&m4a).unwrap().rating, 7);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// ゲインとピークを書き込み、読み直して同じ値を取得できる（タグの種類ごと）
#[test]
fn test_replay_gain_round_trips_in_every_tag_type() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    for file in tag_test_files(&dir) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let is_opus = name.ends_with(".opus");
        let metadata = full_metadata();
        update_file_metadata(&file, &metadata, true).unwrap();
        update_file_rating(&file, 4).unwrap();

        // 曲のゲインとピークだけを書く
        let track_only = ReplayGain {
            track_gain: Some(-6.484),
            track_peak: Some(0.9887694),
            ..ReplayGain::default()
        };
        let (written, saved) = update_file_replay_gain(&file, &track_only).unwrap();
        assert!(saved, "{name}");
        // 同じ値をもう一度書いても、ファイルを変えない
        let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
        assert_eq!(
            update_file_replay_gain(&file, &track_only).unwrap(),
            (written.clone(), false),
            "{name}"
        );
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            modified,
            "{name}"
        );
        if is_opus {
            // Opusは、R128のタグ（1/256 dB刻み。ピークはない）で書く
            let gain = written.track_gain.unwrap();
            assert!((gain + 6.484).abs() < 1.0 / 256.0, "{name}: {gain}");
            assert_eq!(written.track_peak, None, "{name}");
        } else {
            // タグに書く桁（ゲインは小数2桁、ピークは小数6桁）に丸めた値を読む
            assert_eq!(written.track_gain, Some(-6.48), "{name}");
            assert_eq!(written.track_peak, Some(0.988769), "{name}");
        }
        assert_eq!(
            (written.album_gain, written.album_peak),
            (None, None),
            "{name}"
        );

        // アルバムのゲインとピークを足す（曲のゲインは変えない）
        let album_only = ReplayGain {
            album_gain: Some(2.5),
            album_peak: Some(1.0),
            ..ReplayGain::default()
        };
        let (both, saved) = update_file_replay_gain(&file, &album_only).unwrap();
        assert!(saved, "{name}");
        assert_eq!(both.track_gain, written.track_gain, "{name}");
        assert_eq!(both.track_peak, written.track_peak, "{name}");
        assert_eq!(both.album_gain, Some(2.5), "{name}");
        assert_eq!(both.album_peak, (!is_opus).then_some(1.0), "{name}");

        // 取り込みで読む値と同じで、ほかの項目・評価は変わらない
        let info = extract_all_file_info(&file).unwrap();
        assert_eq!(info.replay_gain, both, "{name}");
        assert_eq!(info.rating, 4, "{name}");
        assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");
        assert_eq!(read_file_replay_gain(&file).unwrap(), both, "{name}");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_opus_replay_gain_tags_are_replaced_by_r128() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let fixtures = crate::test_support::playback_fixtures_dir();
    let file = dir.join("opus.opus");
    std::fs::copy(fixtures.join("opus.opus"), &file).unwrap();
    // ほかのアプリが、Opusの決まりにない`REPLAYGAIN_*`を書いていたファイル
    modify_file_tag(&file, |tag| {
        tag.insert_text(ItemKey::ReplayGainTrackGain, "-1.00 dB".to_string());
        tag.insert_text(ItemKey::ReplayGainTrackPeak, "0.5".to_string());
        tag.insert_text(ItemKey::ReplayGainAlbumGain, "-2.00 dB".to_string());
    })
    .unwrap();
    assert_eq!(read_file_replay_gain(&file).unwrap().track_gain, Some(-1.0));

    // 曲のゲインだけを書く: 曲の`REPLAYGAIN_*`は取り除き、アルバムの分は残す
    let values = ReplayGain {
        track_gain: Some(-8.0),
        track_peak: Some(0.9),
        ..ReplayGain::default()
    };
    let (written, saved) = update_file_replay_gain(&file, &values).unwrap();
    assert!(saved);

    assert_eq!(written.track_gain, Some(-8.0));
    assert_eq!(written.track_peak, None);
    assert_eq!(written.album_gain, Some(-2.0));
    // ピークは書けないが、同じゲインをもう一度書く時は、ファイルを変えない
    assert_eq!(
        update_file_replay_gain(&file, &values).unwrap(),
        (written, false)
    );

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_replay_gain_values_are_formatted_for_tags() {
    assert_eq!(format_gain_db(-6.484), "-6.48 dB");
    assert_eq!(format_gain_db(1.2), "+1.20 dB");
    assert_eq!(format_gain_db(0.0), "+0.00 dB");
    assert_eq!(parse_gain_db(&format_gain_db(1.2)), Some(1.2));
    assert_eq!(format_peak(0.9887694), "0.988769");
    assert_eq!(format_peak(1.0), "1.000000");
    // R128: -23 LUFSが基準（ReplayGainより5 dB低い）のQ7.8
    assert_eq!(format_r128_gain(5.0), "0");
    assert_eq!(format_r128_gain(-1.0), "-1536");
    assert_eq!(parse_r128_gain(&format_r128_gain(-7.25)), Some(-7.25));
    assert_eq!(format_r128_gain(1000.0), "32767");

    // 数でない値は、書き込まない
    let invalid = ReplayGain {
        track_gain: Some(f64::NAN),
        ..ReplayGain::default()
    };
    assert!(matches!(
        update_file_replay_gain(Path::new("/missing.flac"), &invalid),
        Err(AppError::Validation(_))
    ));
}

fn embedded(data: Vec<u8>, mime_type: &str) -> EmbeddedPicture {
    EmbeddedPicture {
        data,
        mime_type: mime_type.to_string(),
    }
}

#[test]
fn test_sniff_image_mime_type_and_dimensions() {
    assert_eq!(sniff_image_mime_type(&jpeg(4, 3)), Some("image/jpeg"));
    assert_eq!(sniff_image_mime_type(&png(4, 3)), Some("image/png"));
    assert_eq!(sniff_image_mime_type(b"GIF89a"), None);
    assert_eq!(sniff_image_mime_type(b""), None);

    assert_eq!(image_dimensions(&jpeg(1200, 900)), Some((1200, 900)));
    assert_eq!(image_dimensions(&png(500, 700)), Some((500, 700)));
    // 途中で切れた画像・画像ではないデータは、大きさを読めない
    assert_eq!(image_dimensions(&jpeg(1200, 900)[..8]), None);
    assert_eq!(image_dimensions(&png(500, 700)[..12]), None);
    assert_eq!(image_dimensions(b"not an image"), None);
}

/// 画像を埋め込み・置き換え・取り除きでき、ほかのタグは変わらない（タグの種類ごと）
#[test]
fn test_album_art_round_trips_in_every_tag_type() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    for file in tag_test_files(&dir) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let metadata = full_metadata();
        update_file_metadata(&file, &metadata, true).unwrap();
        assert!(extract_album_art(&file).unwrap().is_none(), "{name}");
        // 埋め込みの画像がないファイルは、書き換えない
        assert!(!remove_file_album_art(&file).unwrap(), "{name}");

        // 埋め込む
        set_file_album_art(&file, &embedded(jpeg(600, 600), "image/jpeg")).unwrap();
        let art = extract_album_art(&file).unwrap().unwrap();
        assert_eq!(art.data, jpeg(600, 600), "{name}");
        assert_eq!(art.mime_type, "image/jpeg", "{name}");

        // 置き換える（画像は増えない。種類は中身で決める）
        set_file_album_art(&file, &embedded(png(800, 800), "image/jpeg")).unwrap();
        let art = extract_album_art(&file).unwrap().unwrap();
        assert_eq!(art.data, png(800, 800), "{name}");
        assert_eq!(art.mime_type, "image/png", "{name}");
        let tagged = read_tagged_file(&file, ParseOptions::new()).unwrap();
        assert_eq!(tagged.primary_tag().unwrap().pictures().len(), 1, "{name}");

        // ほかのタグは変わらない
        assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");

        // 取り除く
        assert!(remove_file_album_art(&file).unwrap(), "{name}");
        assert!(extract_album_art(&file).unwrap().is_none(), "{name}");
        assert_eq!(read_file_tags(&file).unwrap(), metadata, "{name}");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 埋め込む時は表示している画像（フロントカバー）だけを置き換え、取り除く時はすべて取り除く
#[test]
fn test_album_art_replaces_front_cover_and_removes_all_pictures() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);

    // 裏ジャケット・フロントカバーの順に入っているファイル
    modify_file_tag(&file, |tag| {
        for (pic_type, data) in [
            (PictureType::CoverBack, jpeg(10, 10)),
            (PictureType::CoverFront, jpeg(20, 20)),
        ] {
            tag.push_picture(
                Picture::unchecked(data)
                    .pic_type(pic_type)
                    .mime_type(MimeType::Jpeg)
                    .build(),
            );
        }
    })
    .unwrap();
    assert_eq!(
        extract_album_art(&file).unwrap().unwrap().data,
        jpeg(20, 20)
    );

    set_file_album_art(&file, &embedded(png(30, 30), "image/png")).unwrap();
    assert_eq!(extract_album_art(&file).unwrap().unwrap().data, png(30, 30));
    let tagged = read_tagged_file(&file, ParseOptions::new()).unwrap();
    let pictures = tagged.primary_tag().unwrap().pictures();
    assert_eq!(pictures.len(), 2);
    assert_eq!(pictures[0].pic_type(), PictureType::CoverBack);
    assert_eq!(pictures[0].data(), jpeg(10, 10));

    assert!(remove_file_album_art(&file).unwrap());
    let tagged = read_tagged_file(&file, ParseOptions::new()).unwrap();
    assert!(tagged.tags().iter().all(|tag| tag.pictures().is_empty()));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_set_file_album_art_rejects_unusable_images() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    let before = std::fs::read(&file).unwrap();

    // JPEGでもPNGでもないデータ
    let error = set_file_album_art(&file, &embedded(b"GIF89a....".to_vec(), "image/gif"));
    assert!(matches!(error, Err(AppError::Validation(_))));
    // 大きすぎる画像
    let mut huge = jpeg(10, 10);
    huge.resize(MAX_ALBUM_ART_BYTES as usize + 1, 0);
    let error = set_file_album_art(&file, &embedded(huge, "image/jpeg"));
    assert!(matches!(error, Err(AppError::Validation(_))));

    // ファイルは書き換えない
    assert_eq!(std::fs::read(&file).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_read_file_tags_of_a_file_without_tags_or_missing() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);

    assert_eq!(read_file_tags(&file).unwrap(), Metadata::default());
    assert!(read_file_tags(&dir.join("missing.wav")).is_err());

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 実際のファイルへすべての項目を書き込み、ほかのツール（ffprobeなど）で読めるか確かめる
/// （手動で実行する）
///
/// `TAG_TEST_DIR=<音楽ファイルを置いたフォルダ> cargo test write_tags_to_real_files -- --ignored`
#[test]
#[ignore = "needs real files (set TAG_TEST_DIR; the files are rewritten)"]
fn write_tags_to_real_files() {
    let dir = std::env::var("TAG_TEST_DIR").expect("set TAG_TEST_DIR");
    let metadata = full_metadata();
    for entry in std::fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().path();
        if !file.is_file() {
            continue;
        }
        update_file_metadata(&file, &metadata, true).unwrap();
        let read = read_file_tags(&file).unwrap();
        println!("{}: {}", file.display(), read == metadata);
        assert_eq!(read, metadata, "{}", file.display());
    }
}

/// 実際のファイルへ複数のアーティスト・ジャンルを書き込み、ほかのツール（ffprobeなど）で
/// 読めるか確かめる（手動で実行する）
///
/// `TAG_TEST_DIR=<音楽ファイルを置いたフォルダ> cargo test write_multiple_values_to_real_files -- --ignored`
#[test]
#[ignore = "needs real files (set TAG_TEST_DIR; the files are rewritten)"]
fn write_multiple_values_to_real_files() {
    let dir = std::env::var("TAG_TEST_DIR").expect("set TAG_TEST_DIR");
    let metadata = Metadata {
        artist: Some("Artist A; Artist B".to_string()),
        genre: Some("Rock; Pop".to_string()),
        ..Default::default()
    };
    for entry in std::fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().path();
        if !file.is_file() {
            continue;
        }
        let before = read_file_tags(&file).unwrap();
        update_file_metadata(&file, &metadata, false).unwrap();
        let read = read_file_tags(&file).unwrap();
        println!(
            "{}: {:?} / {:?} -> {:?} / {:?}",
            file.display(),
            before.artist,
            before.genre,
            read.artist,
            read.genre
        );
        assert_eq!(read.artist, metadata.artist, "{}", file.display());
        assert_eq!(read.genre, metadata.genre, "{}", file.display());
    }
}

/// 実際のファイルへ画像を埋め込み・取り除き、ほかのツール（ffprobeなど）で読めるか確かめる
/// （手動で実行する）
///
/// `TAG_TEST_DIR=<音楽ファイルを置いたフォルダ> ART_TEST_IMAGE=<画像> ART_TEST_STEP=<embed|remove>
/// cargo test write_album_art_to_real_files -- --ignored`
#[test]
#[ignore = "needs real files (set TAG_TEST_DIR; the files are rewritten)"]
fn write_album_art_to_real_files() {
    let dir = std::env::var("TAG_TEST_DIR").expect("set TAG_TEST_DIR");
    let step = std::env::var("ART_TEST_STEP").unwrap_or_else(|_| "embed".to_string());
    let image = (step == "embed").then(|| {
        let path = std::env::var("ART_TEST_IMAGE").expect("set ART_TEST_IMAGE");
        let data = std::fs::read(path).unwrap();
        let mime_type = sniff_image_mime_type(&data).expect("the image must be a JPEG or a PNG");
        embedded(data, mime_type)
    });
    for entry in std::fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().path();
        if !file.is_file() {
            continue;
        }
        let before = read_file_tags(&file).unwrap();
        match &image {
            Some(image) => {
                set_file_album_art(&file, image).unwrap();
                let art = extract_album_art(&file).unwrap().unwrap();
                assert_eq!(art.data, image.data, "{}", file.display());
                assert_eq!(art.mime_type, image.mime_type, "{}", file.display());
            }
            None => {
                remove_file_album_art(&file).unwrap();
                assert!(extract_album_art(&file).unwrap().is_none());
            }
        }
        assert_eq!(read_file_tags(&file).unwrap(), before, "{}", file.display());
        println!("{}: {step}", file.display());
    }
}

/// 最小のWAVファイル（無音）を作る
pub(super) fn write_test_wav(path: &Path) {
    super::test_images::write_wav(path);
}

/// その形式の既定のタグがなく、別の種類のタグだけがあるファイルに評価を書いても、
/// 元のタグの内容を読める（WAVのRIFF INFOだけを持つファイル。ffmpegなどが書く形）
#[test]
fn test_rating_write_keeps_fields_of_other_tag_type() {
    use lofty::tag::TagExt;

    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    let mut info_tag = Tag::new(TagType::RiffInfo);
    info_tag.set_title("Info Title".to_string());
    info_tag.set_artist("Info Artist".to_string());
    info_tag
        .save_to_path(&file, WriteOptions::default())
        .unwrap();
    let before = extract_all_file_info(&file).unwrap();
    assert_eq!(before.metadata.title.as_deref(), Some("Info Title"));

    update_file_rating(&file, 3).unwrap();

    // 評価は既定のタグ（ID3v2）に書く。既定のタグが優先して読まれても、元の内容が残る
    let after = extract_all_file_info(&file).unwrap();
    assert_eq!(after.rating, 3);
    assert_eq!(after.metadata.title.as_deref(), Some("Info Title"));
    assert_eq!(after.metadata.artist.as_deref(), Some("Info Artist"));

    std::fs::remove_dir_all(&dir).ok();
}

/// フォルダの中のファイルの名前（並べ替えたもの）
fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// タグは写しに書いてから置き換え、一時ファイルを残さない
#[test]
fn test_tags_are_written_to_a_copy_and_then_replace_the_file() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    #[cfg(unix)]
    let before = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&file).unwrap());

    update_file_rating(&file, 3).unwrap();

    assert_eq!(extract_all_file_info(&file).unwrap().rating, 3);
    assert_eq!(file_names(&dir), ["a.wav"]);
    // 元のファイルへ直接は書かず、書き込んだ写しで置き換えている
    #[cfg(unix)]
    assert_ne!(
        std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&file).unwrap()),
        before
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 書いている途中で失敗しても、元のファイルはそのまま残り、写しも残らない
#[test]
fn test_failed_write_leaves_the_original_file_and_no_copy() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    let original = std::fs::read(&file).unwrap();

    let result = write_atomically(&file, |temp| {
        // 書きかけの状態（切り詰めた後）で失敗する
        std::fs::write(temp, b"partial").unwrap();
        Err(AppError::Metadata("書き込みに失敗".to_string()))
    });

    assert!(matches!(result, Err(AppError::Metadata(_))));
    assert_eq!(std::fs::read(&file).unwrap(), original);
    assert_eq!(file_names(&dir), ["a.wav"]);
    std::fs::remove_dir_all(&dir).ok();
}

/// シンボリックリンクで登録した曲は、リンクの先のファイルを書き換え、リンクは残す
#[cfg(unix)]
#[test]
fn test_writing_through_a_symlink_keeps_the_link() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    let real = dir.join("real");
    let links = dir.join("links");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::create_dir_all(&links).unwrap();
    let file = real.join("a.wav");
    write_test_wav(&file);
    let link = links.join("a.wav");
    std::os::unix::fs::symlink(&file, &link).unwrap();

    update_file_rating(&link, 4).unwrap();

    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(extract_all_file_info(&file).unwrap().rating, 4);
    assert_eq!(file_names(&real), ["a.wav"]);
    assert_eq!(file_names(&links), ["a.wav"]);
    std::fs::remove_dir_all(&dir).ok();
}

/// 書き換える時の一時ファイルは、同じフォルダの隠しファイルで、拡張子は元のまま
#[test]
fn test_temporary_copy_is_hidden_next_to_the_file() {
    let temp = temp_path_for(Path::new("/music/Album/01 Song.flac"));
    assert_eq!(temp.parent(), Some(Path::new("/music/Album")));
    let name = temp.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(".muspice-"), "{name}");
    assert_eq!(temp.extension().and_then(|e| e.to_str()), Some("flac"));
    assert!(crate::library::is_always_skipped(temp.file_name().unwrap()));
}

/// 名前の長さが上限（255バイト）の曲にも、タグを書ける（一時ファイルの名前に、元の名前を含めない）
#[test]
fn test_tags_can_be_written_to_a_file_with_the_longest_name() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // 日本語（1文字3バイト）で、拡張子を含めて255バイトの名前
    let file = dir.join(format!("{}.wav", "あ".repeat(83) + "ab"));
    assert_eq!(file.file_name().unwrap().len(), 255);
    write_test_wav(&file);

    update_file_rating(&file, 4).unwrap();

    assert_eq!(extract_all_file_info(&file).unwrap().rating, 4);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

/// 拡張子と中身が違うファイルも、中身から形式を判定して読み書きできる
#[test]
fn test_file_type_is_detected_from_content() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // 中身はWAVで、拡張子がflacのファイル
    let file = dir.join("a.flac");
    write_test_wav(&file);

    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.sample_rate, Some(8000));
    // タグはないが、オーディオの情報（ビット深度・チャンネル数）は中身から読む
    assert_eq!(
        (info.details.bit_depth, info.details.channels),
        (Some(16), Some(1))
    );

    update_file_rating(&file, 5).unwrap();
    assert_eq!(extract_all_file_info(&file).unwrap().rating, 5);

    std::fs::remove_dir_all(&dir).ok();
}

/// ファイルへ書き込んだメタデータと評価を、読み直して取得できる
#[test]
fn test_file_metadata_and_rating_round_trip() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.wav");
    write_test_wav(&file);

    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.metadata.title, None);
    assert_eq!(info.rating, 0);

    let metadata = Metadata {
        title: Some("Title".to_string()),
        artist: Some("Artist".to_string()),
        album: Some("Album".to_string()),
        genre: Some("Jazz".to_string()),
        year: None,
        track_number: None,
        disc_number: None,
        album_artist: None,
        composer: None,
        ..Default::default()
    };
    update_file_metadata(&file, &metadata, true).unwrap();
    update_file_rating(&file, 4).unwrap();

    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.metadata.title.as_deref(), Some("Title"));
    assert_eq!(info.metadata.artist.as_deref(), Some("Artist"));
    assert_eq!(info.metadata.album.as_deref(), Some("Album"));
    assert_eq!(info.metadata.genre.as_deref(), Some("Jazz"));
    assert_eq!(info.rating, 4);

    // 評価を外しても、他の項目は残る
    update_file_rating(&file, 0).unwrap();
    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.rating, 0);
    assert_eq!(info.metadata.title.as_deref(), Some("Title"));

    // 値がある項目だけを書き込む
    let partial = Metadata {
        title: None,
        artist: Some("Other".to_string()),
        ..metadata.clone()
    };
    update_file_metadata(&file, &partial, false).unwrap();
    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.metadata.title.as_deref(), Some("Title"));
    assert_eq!(info.metadata.artist.as_deref(), Some("Other"));

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 埋め込みのアルバムアート・歌詞があるか（オートプレイリストの条件に使う。ADR-192）
#[test]
fn test_embedded_content_follows_the_file() {
    let dir = crate::test_support::TempDir::new();
    let file = dir.path().join("a.wav");
    write_test_wav(&file);
    let embedded_flags = || {
        let embedded = extract_all_file_info(&file).unwrap().embedded;
        (embedded.art, embedded.lyrics)
    };
    assert_eq!(embedded_flags(), (false, false));

    set_file_album_art(&file, &embedded(jpeg(8, 8), "image/jpeg")).unwrap();
    assert_eq!(embedded_flags(), (true, false));

    let lyrics = |text: &str| Metadata {
        lyrics: Some(text.to_string()),
        ..Metadata::default()
    };
    update_file_metadata(&file, &lyrics("一行目\n二行目"), false).unwrap();
    assert_eq!(embedded_flags(), (true, true));

    assert!(remove_file_album_art(&file).unwrap());
    update_file_metadata(&file, &lyrics(""), false).unwrap();
    assert_eq!(embedded_flags(), (false, false));
}

#[test]
fn test_validate_rating() {
    assert!(validate_rating(0).is_ok());
    assert!(validate_rating(7).is_ok());
    assert!(validate_rating(10).is_ok());
    assert!(validate_rating(-1).is_err());
    assert!(validate_rating(11).is_err());
}

#[test]
fn test_validate_metadata_valid() {
    let metadata = Metadata {
        title: Some("Test Title".to_string()),
        artist: Some("Test Artist".to_string()),
        album: Some("Test Album".to_string()),
        genre: Some("Rock".to_string()),
        year: Some(2023),
        track_number: Some(1),
        disc_number: Some(1),
        album_artist: None,
        composer: None,
        ..Default::default()
    };

    assert!(validate_metadata(&metadata).is_ok());
}

#[test]
fn test_validate_metadata_invalid_year() {
    let metadata = Metadata {
        title: None,
        artist: None,
        album: None,
        genre: None,
        year: Some(999),
        track_number: None,
        disc_number: None,
        album_artist: None,
        composer: None,
        ..Default::default()
    };

    assert!(validate_metadata(&metadata).is_err());
}

#[test]
fn test_validate_metadata_checks_numbers_and_bpm() {
    assert!(validate_metadata(&full_metadata()).is_ok());
    for invalid in [
        Metadata {
            track_total: Some(0),
            ..Default::default()
        },
        Metadata {
            disc_number: Some(1000),
            ..Default::default()
        },
        Metadata {
            disc_total: Some(-1),
            ..Default::default()
        },
        Metadata {
            bpm: Some(0),
            ..Default::default()
        },
        Metadata {
            bpm: Some(1000),
            ..Default::default()
        },
    ] {
        assert!(
            matches!(validate_metadata(&invalid), Err(AppError::Validation(_))),
            "{invalid:?}"
        );
    }
}

#[test]
fn test_validate_metadata_invalid_track_number() {
    let metadata = Metadata {
        title: None,
        artist: None,
        album: None,
        genre: None,
        year: None,
        track_number: Some(1000),
        disc_number: None,
        album_artist: None,
        composer: None,
        ..Default::default()
    };

    assert!(validate_metadata(&metadata).is_err());
}

/// テスト用の一時フォルダ（消すのは呼び出し側）
pub(super) fn temp_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 再生エンジンのテスト用のファイルを、一時フォルダに写す
pub(super) fn copy_fixture(dir: &Path, name: &str) -> std::path::PathBuf {
    let fixtures = crate::test_support::playback_fixtures_dir();
    let file = dir.join(name);
    std::fs::copy(fixtures.join(name), &file).unwrap();
    file
}

/// オーディオブック（`.m4b`）は、`.m4a`と同じくタグを読み書きでき、章・種類の印・音声はそのまま残る
/// （ADR-188）
#[test]
fn test_m4b_keeps_chapters_and_audio_after_writing_tags() {
    let dir = crate::test_support::TempDir::new();
    let file = copy_fixture(dir.path(), "chapters.m4b");
    let decode = || {
        let mut decoder = crate::playback::TrackDecoder::open(&file).unwrap();
        let mut samples = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            samples.extend_from_slice(chunk);
        }
        samples
    };
    let contains = |name: &[u8]| {
        let bytes = std::fs::read(&file).unwrap();
        bytes.windows(name.len()).any(|window| window == name)
    };

    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.metadata.title.as_deref(), Some("Chapter Test"));
    assert_eq!(info.duration, Some(3));
    let samples = decode();
    // 章の文字のトラックではなく、音声のトラックを再生する（3秒・22050Hz）
    assert_eq!(samples.len(), 66_150);

    let metadata = full_metadata();
    update_file_metadata(&file, &metadata, true).unwrap();
    update_file_rating(&file, 7).unwrap();

    assert_eq!(read_file_tags(&file).unwrap(), metadata);
    assert_eq!(extract_all_file_info(&file).unwrap().rating, 7);
    // Neroの章（`chpl`）と、種類の印（`stik`。オーディオブック）
    assert!(contains(b"chpl") && contains(b"stik"));
    assert_eq!(decode(), samples);
}

/// DRMで保護されたファイルは、再生できないため、理由を付けて取り込まない
#[test]
fn test_drm_protected_files_are_rejected_with_a_reason() {
    let dir = crate::test_support::TempDir::new();
    let file = copy_fixture(dir.path(), "chapters.m4b");
    // 音声の形式の名前を、保護されたものの名前に書き換える
    let mut bytes = std::fs::read(&file).unwrap();
    let at = bytes.windows(4).position(|name| name == b"mp4a").unwrap();
    bytes[at..at + 4].copy_from_slice(b"drms");
    std::fs::write(&file, bytes).unwrap();

    let error = extract_all_file_info(&file).err().unwrap();
    assert!(error.to_string().contains("DRM"), "{error}");
}

pub(super) fn read_mpeg(file: &Path) -> MpegFile {
    let mut reader = BufReader::new(File::open(file).unwrap());
    MpegFile::read_from(&mut reader, ParseOptions::new().read_properties(false)).unwrap()
}

/// タイトルだけを書いた、ID3v2.3のタグとID3v1のタグを持つMP3を作る
pub(super) fn write_mp3_with_id3v23_and_id3v1(dir: &Path) -> std::path::PathBuf {
    use lofty::id3::v1::Id3v1Tag;

    let file = copy_fixture(dir, "lame.mp3");
    let mut mpeg = read_mpeg(&file);
    mpeg.remove_id3v2();
    mpeg.remove_id3v1();
    let mut id3v2 = Id3v2Tag::new();
    id3v2.set_title("Old Title".to_string());
    mpeg.set_id3v2(id3v2);
    let mut id3v1 = Id3v1Tag::new();
    id3v1.set_title("Old Title".to_string());
    mpeg.set_id3v1(id3v1);
    mpeg.save_to_path(&file, WriteOptions::default().use_id3v23(true))
        .unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));
    file
}

/// ID3v2.3のタグは、書いた後もv2.3のまま（評価・タグ・画像・ゲインのどれを書いても）
#[test]
fn test_id3v23_tags_keep_their_version() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);

    update_file_rating(&file, 4).unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));
    update_file_metadata(
        &file,
        &Metadata {
            title: Some("New Title".to_string()),
            artist: Some("A; B".to_string()),
            ..Default::default()
        },
        true,
    )
    .unwrap();
    set_file_album_art(
        &file,
        &EmbeddedPicture {
            data: jpeg(8, 8),
            mime_type: "image/jpeg".to_string(),
        },
    )
    .unwrap();
    update_file_replay_gain(
        &file,
        &ReplayGain {
            track_gain: Some(-6.0),
            track_peak: Some(0.5),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));

    // v2.3で書いた値も、読み戻せる。複数のアーティストは、`; `でつないだ1つの値で書く
    let info = extract_all_file_info(&file).unwrap();
    assert_eq!(info.metadata.title.as_deref(), Some("New Title"));
    assert_eq!(info.metadata.artist.as_deref(), Some("A; B"));
    let id3v2 = read_mpeg(&file).id3v2().cloned().unwrap();
    let artists: Vec<String> = Tag::from(id3v2)
        .get_strings(ItemKey::TrackArtist)
        .map(str::to_string)
        .collect();
    assert_eq!(artists, ["A; B"]);
    assert_eq!(info.rating, 4);
    assert_eq!(info.replay_gain.track_gain, Some(-6.0));
    assert!(extract_album_art(&file).unwrap().is_some());

    std::fs::remove_dir_all(&dir).ok();
}

/// v2.3にない項目（並び順）を書く場合は、v2.4で書く（v2.3で書くと、並び順が消えるため）
#[test]
fn test_id3v23_tags_with_sort_order_are_written_as_v24() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);
    let metadata = Metadata {
        title: Some("New Title".to_string()),
        title_sort: Some("Title, New".to_string()),
        artist_sort: Some("Artist, The".to_string()),
        ..Default::default()
    };

    update_file_metadata(&file, &metadata, true).unwrap();

    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V4));
    let read = read_file_tags(&file).unwrap();
    assert_eq!(read.title_sort.as_deref(), Some("Title, New"));
    assert_eq!(read.artist_sort.as_deref(), Some("Artist, The"));

    std::fs::remove_dir_all(&dir).ok();
}

/// v2.3で書くと月や日が落ちる日付は、v2.4で書く（年だけ・年月日の発売日は、v2.3のまま）
#[test]
fn test_id3v23_tags_with_partial_dates_are_written_as_v24() {
    for (release_date, original_date, version) in [
        ("1999-05-03", Some("1987"), Id3v2Version::V3),
        ("1999", None, Id3v2Version::V3),
        ("1999-05", None, Id3v2Version::V4),
        ("1999", Some("1987-06-05"), Id3v2Version::V4),
    ] {
        let dir = temp_dir();
        let file = write_mp3_with_id3v23_and_id3v1(&dir);
        let metadata = Metadata {
            release_date: Some(release_date.to_string()),
            original_date: original_date.map(str::to_string),
            conductor: Some("A; B".to_string()),
            work: Some("Work".to_string()),
            movement: Some("Movement".to_string()),
            ..Default::default()
        };

        update_file_metadata(&file, &metadata, true).unwrap();

        let case = format!("{release_date} / {original_date:?}");
        assert_eq!(
            id3v2_version(&file, FileType::Mpeg),
            Some(version),
            "{case}"
        );
        let expected = Metadata {
            year: Some(1999),
            ..metadata
        };
        assert_eq!(read_file_tags(&file).unwrap(), expected, "{case}");
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// ID3v2のタグがなかったファイルは、v2.4で書く
#[test]
fn test_new_id3v2_tags_are_written_as_v24() {
    let dir = temp_dir();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    assert_eq!(id3v2_version(&file, FileType::Wav), None);

    update_file_rating(&file, 2).unwrap();

    assert_eq!(id3v2_version(&file, FileType::Wav), Some(Id3v2Version::V4));
    std::fs::remove_dir_all(&dir).ok();
}

/// 編集した内容は、既定のタグ（ID3v2）だけでなく、ファイルにあるほかのタグ（ID3v1）にも書く
#[test]
fn test_edits_are_mirrored_to_the_id3v1_tag() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);

    update_file_metadata(
        &file,
        &Metadata {
            title: Some("New Title".to_string()),
            // 複数の値は、`; `でつないだ1つの値で書く（ID3v1は最初の値しか持てない）
            artist: Some("A; B".to_string()),
            album: Some("New Album".to_string()),
            year: Some(2001),
            ..Default::default()
        },
        true,
    )
    .unwrap();

    let mpeg = read_mpeg(&file);
    let id3v1 = mpeg.id3v1().expect("the ID3v1 tag should remain");
    assert_eq!(id3v1.title.as_deref(), Some("New Title"));
    assert_eq!(id3v1.artist.as_deref(), Some("A; B"));
    assert_eq!(id3v1.album.as_deref(), Some("New Album"));
    assert_eq!(id3v1.year, Some(2001));
    // ファイルになかった種類のタグ（APEv2）は作らない
    assert!(mpeg.ape().is_none());

    // 値を消した項目は、ID3v1からも消える
    update_file_metadata(
        &file,
        &Metadata {
            title: Some("New Title".to_string()),
            ..Default::default()
        },
        true,
    )
    .unwrap();
    let mpeg = read_mpeg(&file);
    let id3v1 = mpeg.id3v1().unwrap();
    assert_eq!(id3v1.title.as_deref(), Some("New Title"));
    assert_eq!(id3v1.artist, None);

    std::fs::remove_dir_all(&dir).ok();
}

/// RIFF INFOだけを持っていたWAVも、編集した内容がRIFF INFOに残る（ID3v2を作った後も）
#[test]
fn test_edits_are_mirrored_to_the_riff_info_of_a_wav() {
    use lofty::tag::TagExt;

    let dir = temp_dir();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    let mut info_tag = Tag::new(TagType::RiffInfo);
    info_tag.set_title("Info Title".to_string());
    info_tag.set_artist("Info Artist".to_string());
    info_tag
        .save_to_path(&file, WriteOptions::default())
        .unwrap();

    for title in ["First Edit", "Second Edit"] {
        update_file_metadata(
            &file,
            &Metadata {
                title: Some(title.to_string()),
                artist: Some("Info Artist; Other".to_string()),
                ..Default::default()
            },
            true,
        )
        .unwrap();

        let mut reader = BufReader::new(File::open(&file).unwrap());
        let wav = WavFile::read_from(&mut reader, ParseOptions::new()).unwrap();
        let info: Tag = wav
            .riff_info()
            .cloned()
            .expect("the RIFF INFO chunk should remain")
            .into();
        assert_eq!(info.title().as_deref(), Some(title));
        let artists: Vec<&str> = info.get_strings(ItemKey::TrackArtist).collect();
        assert_eq!(artists, ["Info Artist; Other"]);
        assert!(wav.id3v2().is_some());
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// 空のタイトル・アルバム・作曲者など（Vorbisコメントの`TITLE=`など）は、タグがないものとして読む
#[test]
fn test_blank_text_fields_are_treated_as_missing() {
    let tag = {
        let mut tag = Tag::new(TagType::VorbisComments);
        tag.push(TagItem::new(
            ItemKey::TrackTitle,
            ItemValue::Text(String::new()),
        ));
        tag.push(TagItem::new(
            ItemKey::AlbumTitle,
            ItemValue::Text("  ".to_string()),
        ));
        // 複数の値を持てる項目も同じ
        for key in [ItemKey::Composer, ItemKey::TrackArtist] {
            tag.push(TagItem::new(key, ItemValue::Text(" ".to_string())));
        }
        tag
    };
    let metadata = library_metadata(&tag);
    assert_eq!(metadata.title, None);
    assert_eq!(metadata.album, None);
    assert_eq!(metadata.composer, None);
    assert_eq!(metadata.artist, None);

    // ファイルに書いた空の`TITLE=`も、読み取りではタイトルなし
    let dir = temp_dir();
    let file = copy_fixture(&dir, "flac.flac");
    let mut tagged_file = read_tagged_file(&file, ParseOptions::new()).unwrap();
    let mut empty = Tag::new(TagType::VorbisComments);
    empty.push(TagItem::new(
        ItemKey::TrackTitle,
        ItemValue::Text(String::new()),
    ));
    tagged_file.insert_tag(empty);
    save_tagged_file(&tagged_file, &file).unwrap();
    assert_eq!(extract_all_file_info(&file).unwrap().metadata.title, None);

    std::fs::remove_dir_all(&dir).ok();
}

/// ピーク0（無音の曲）を書いた後も、ピーク0として読み戻せる（再解析で「変更あり」にならない）
#[test]
fn test_zero_peak_round_trips() {
    let dir = temp_dir();
    let file = copy_fixture(&dir, "flac.flac");
    let values = ReplayGain {
        track_gain: Some(12.0),
        track_peak: Some(0.0),
        album_gain: Some(12.0),
        album_peak: Some(0.0),
    };

    let (written, changed) = update_file_replay_gain(&file, &values).unwrap();
    assert!(changed);
    assert_eq!(written, values);
    // 同じ値を書き直しても、ファイルを変えない
    assert!(!update_file_replay_gain(&file, &values).unwrap().1);

    std::fs::remove_dir_all(&dir).ok();
}

/// 埋め込みの画像の種類は中身で判定する（タグに`image/jpg`などと書かれていても`image/jpeg`）
#[test]
fn test_embedded_picture_type_is_sniffed_from_the_data() {
    let picture = |data: Vec<u8>, mime_type: &str| {
        Picture::unchecked(data)
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::from_str(mime_type))
            .build()
    };
    assert_eq!(
        picture_mime_type(&picture(jpeg(4, 4), "image/jpg")),
        "image/jpeg"
    );
    assert_eq!(picture_mime_type(&picture(png(4, 4), "JPG")), "image/png");
    // 中身で判定できない画像は、タグに書かれた種類（小文字にする）
    assert_eq!(
        picture_mime_type(&picture(b"GIF89a".to_vec(), "IMAGE/GIF")),
        "image/gif"
    );
    // とても大きな画像は、表示しない
    let mut huge = jpeg(4, 4);
    huge.resize(MAX_DISPLAYED_ART_BYTES, 0);
    assert!(embedded_picture(&picture(huge.clone(), "image/jpeg")).is_some());
    huge.push(0);
    assert!(embedded_picture(&picture(huge, "image/jpeg")).is_none());

    // 画像の種類の一覧にない種類は、そのまま使わない（タグの文字列を、配信の種類にしない）
    for tagged in ["text/html", "image/svg+xml", "application/javascript", ""] {
        assert_eq!(
            picture_mime_type(&picture(b"<html>".to_vec(), tagged)),
            "application/octet-stream",
            "{tagged}"
        );
    }

    // ファイルから読んだ画像も同じ
    let dir = temp_dir();
    let file = copy_fixture(&dir, "lame.mp3");
    modify_file_tag(&file, |tag| {
        tag.push_picture(picture(jpeg(4, 4), "image/jpg"));
    })
    .unwrap();
    let art = extract_album_art(&file).unwrap().unwrap();
    assert_eq!(art.mime_type, "image/jpeg");

    std::fs::remove_dir_all(&dir).ok();
}

/// 歌詞の入ったLyrics3v2のタグ（と、ID3v2・ID3v1のタグ）を持つMP3を作る
fn write_mp3_with_lyrics3v2(dir: &Path) -> std::path::PathBuf {
    use lofty::id3::lyrics3::v2::Lyrics3v2Tag;
    use lofty::id3::v1::Id3v1Tag;

    let file = copy_fixture(dir, "lame.mp3");
    let mut mpeg = read_mpeg(&file);
    mpeg.remove_id3v2();
    mpeg.remove_id3v1();
    let mut id3v2 = Id3v2Tag::new();
    id3v2.set_title("Old Title".to_string());
    mpeg.set_id3v2(id3v2);
    let mut id3v1 = Id3v1Tag::new();
    id3v1.set_title("Old Title".to_string());
    mpeg.set_id3v1(id3v1);
    let mut lyrics3 = Lyrics3v2Tag::new();
    lyrics3.lyrics = Some("[00:01]First line\r\n[00:05]Second line".to_string());
    lyrics3.info = Some("Ripped by another app".to_string());
    mpeg.set_lyrics3v2(lyrics3);
    mpeg.save_to_path(&file, WriteOptions::default()).unwrap();
    file
}

/// Lyrics3のタグは、書き換えない（タグ・評価・画像・ゲインのどれを書いても、歌詞が残る）
///
/// lofty 0.26から、Lyrics3のタグを読むようになった。ほかのタグと同じに、既定のタグの内容で
/// 作り直すと、Lyrics3にだけ入っている歌詞が消える。
#[test]
fn test_lyrics3_tags_are_left_untouched() {
    let dir = temp_dir();
    let file = write_mp3_with_lyrics3v2(&dir);
    let lyrics3 = |file: &Path| read_mpeg(file).lyrics3v2().cloned();
    let before = lyrics3(&file).expect("the fixture has a Lyrics3v2 tag");
    assert!(before.lyrics.is_some());

    update_file_metadata(
        &file,
        &Metadata {
            title: Some("New Title".to_string()),
            ..Default::default()
        },
        true,
    )
    .unwrap();
    assert_eq!(lyrics3(&file), Some(before.clone()));
    update_file_rating(&file, 4).unwrap();
    assert_eq!(lyrics3(&file), Some(before.clone()));
    set_file_album_art(
        &file,
        &EmbeddedPicture {
            data: jpeg(8, 8),
            mime_type: "image/jpeg".to_string(),
        },
    )
    .unwrap();
    assert_eq!(lyrics3(&file), Some(before.clone()));
    assert!(remove_file_album_art(&file).unwrap());
    assert_eq!(lyrics3(&file), Some(before));

    // 既定のタグ（ID3v2）と、ID3v1には、書いた内容が入る
    let mpeg = read_mpeg(&file);
    assert_eq!(mpeg.id3v2().unwrap().title().as_deref(), Some("New Title"));
    assert_eq!(mpeg.id3v1().unwrap().title().as_deref(), Some("New Title"));
}

/// 既定のタグ（ID3v2）がないMP3でも、Lyrics3からは、曲名・歌詞を読まない
///
/// 既定のタグがない時は、ファイルのほかのタグを代わりに読む。lofty 0.26から、Lyrics3がその
/// 候補に入るため、外している（Lyrics3は、仕様でID3v1と組になっており、loftyも、ID3v1のない
/// ファイルへは書けない）。
#[test]
fn test_lyrics3_is_not_read_in_place_of_the_primary_tag() {
    use lofty::id3::lyrics3::v2::Lyrics3v2Tag;
    use lofty::id3::v1::Id3v1Tag;

    let dir = temp_dir();
    let file = copy_fixture(&dir, "lame.mp3");
    let mut mpeg = read_mpeg(&file);
    mpeg.remove_id3v2();
    mpeg.remove_id3v1();
    let mut id3v1 = Id3v1Tag::new();
    id3v1.set_title("V1 Title".to_string());
    mpeg.set_id3v1(id3v1);
    let mut lyrics3 = Lyrics3v2Tag::new();
    lyrics3.lyrics = Some("Only in Lyrics3".to_string());
    lyrics3.extended_track_title = Some("Lyrics3 Title".to_string());
    mpeg.set_lyrics3v2(lyrics3.clone());
    mpeg.save_to_path(&file, WriteOptions::default()).unwrap();
    // 保存は、持っているタグを書くだけで、ファイルにあったID3v2は消さない
    lofty::tag::TagType::Id3v2
        .remove_from_path(&file, WriteOptions::default())
        .unwrap();
    let written = read_mpeg(&file);
    assert!(written.id3v2().is_none());
    assert_eq!(written.lyrics3v2(), Some(&lyrics3));

    // 曲名は、ID3v1から読む。歌詞は、ない
    assert_eq!(
        read_file_tags(&file).unwrap().title.as_deref(),
        Some("V1 Title")
    );
    assert_eq!(read_file_lyrics(&file).unwrap(), None);

    // 書く時も、新しく作る既定のタグへ、Lyrics3の内容を引き継がない
    update_file_rating(&file, 4).unwrap();
    let mpeg = read_mpeg(&file);
    assert_eq!(mpeg.id3v2().unwrap().title().as_deref(), Some("V1 Title"));
    assert_eq!(read_file_lyrics(&file).unwrap(), None);
    assert_eq!(mpeg.lyrics3v2(), Some(&lyrics3));
}

/// MP4のタグが、どの長さだけ縮んでも書ける
///
/// lofty 0.25.5は、タグ（`ilst`）がちょうど8バイト縮むと、空きを埋めるatomを書く所でpanicした
/// （lofty-rs#758。そのため、0.25.4に留めていた）。
#[test]
fn test_mp4_tags_can_shrink_by_any_length() {
    let dir = temp_dir();
    let file = copy_fixture(&dir, "apple_aac.m4a");
    let write_title = |length: usize| {
        let title = "a".repeat(length);
        update_file_metadata(
            &file,
            &Metadata {
                title: Some(title.clone()),
                ..Default::default()
            },
            false,
        )
        .unwrap();
        assert_eq!(
            extract_all_file_info(&file).unwrap().metadata.title,
            Some(title)
        );
    };

    for shrink in 1..=16 {
        write_title(40);
        write_title(40 - shrink);
    }
    // 再生時間も読める（タグの後ろの音声のデータを壊していない）
    assert!(extract_all_file_info(&file).unwrap().duration.is_some());
}
