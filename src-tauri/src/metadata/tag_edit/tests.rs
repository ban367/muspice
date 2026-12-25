//! タグの書き込みを元に戻す処理のテスト（ADR-178）
//!
//! 実際のファイル（一時フォルダに作った写し）に書き込んで、確かめる。

use super::*;
use crate::metadata::tests::{
    copy_fixture, full_metadata, read_mpeg, tag_test_files, temp_dir,
    write_mp3_with_id3v23_and_id3v1, write_test_wav,
};
use crate::metadata::{
    EmbeddedPicture, extract_album_art, extract_all_file_info, id3v2_version, read_file_tags,
    save_tagged_file, set_file_album_art, test_images::jpeg, update_file_metadata,
    update_file_rating, update_file_replay_gain,
};
use crate::models::{Metadata, ReplayGain};
use lofty::file::FileType;
use lofty::id3::v2::Id3v2Version;
use lofty::tag::Accessor;

/// 記録のファイルと同じ形（JSON）に書いて、読み直す
fn reloaded(edit: &TagEdit) -> TagEdit {
    let reloaded = serde_json::from_slice(&serde_json::to_vec(edit).unwrap()).unwrap();
    assert_eq!(edit, &reloaded);
    reloaded
}

/// 既定のタグの全項目（編集画面にない項目・評価も含む）
fn primary_items(file: &Path) -> Vec<TagValue> {
    let tagged = read_tagged_file(file, ParseOptions::new()).unwrap();
    let items = tagged
        .primary_tag()
        .into_iter()
        .flat_map(Tag::items)
        .cloned()
        .map(TagValue)
        .collect();
    // 形式によって、書くたびに項目の順が変わる
    sorted(items)
}

/// 既定のタグを、そのまま書き換える（ほかのアプリが書いたタグを作る）
fn write_primary(file: &Path, change: impl FnOnce(&mut Tag)) {
    let mut tagged = read_tagged_file(file, ParseOptions::new()).unwrap();
    change(ensure_primary_tag(&mut tagged).unwrap());
    save_tagged_file(&tagged, file).unwrap();
}

fn text(key: ItemKey, value: &str) -> TagItem {
    TagItem::new(key, ItemValue::Text(value.to_string()))
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap().to_string_lossy().into_owned()
}

/// すべての項目が`full_metadata`と違う値
fn other_metadata() -> Metadata {
    Metadata {
        title: Some("Another Title".to_string()),
        artist: Some("Artist C".to_string()),
        album: Some("Another Album".to_string()),
        genre: Some("Rock; J-Pop; Live".to_string()),
        year: Some(1999),
        track_number: Some(7),
        disc_number: Some(2),
        album_artist: Some("Various".to_string()),
        composer: Some("Composer".to_string()),
        track_total: Some(8),
        disc_total: Some(3),
        grouping: Some("Group".to_string()),
        bpm: Some(90),
        compilation: Some(false),
        comment: Some("Comment".to_string()),
        lyrics: Some("Lyrics".to_string()),
        title_sort: Some("a".to_string()),
        artist_sort: Some("b".to_string()),
        album_sort: Some("c".to_string()),
        album_artist_sort: Some("d".to_string()),
        release_date: Some("1999-12".to_string()),
        lyricist: Some("Lyricist".to_string()),
        conductor: Some("Conductor A; Conductor B".to_string()),
        remixer: Some("Remixer".to_string()),
        label: Some("Label".to_string()),
        original_date: Some("1970".to_string()),
        copyright: Some("Copyright".to_string()),
        work: Some("Work".to_string()),
        movement: Some("Movement".to_string()),
    }
}

/// すべての項目が、どの種類のタグでも元の値に戻る（複数の値・総数・評価・画像・ゲインも変わらない）
#[test]
fn test_every_field_is_restored_in_every_tag_type() {
    let dir = temp_dir();
    for file in tag_test_files(&dir) {
        let name = name_of(&file);
        let original = Metadata {
            artist: Some("宇多田ヒカル; AC/DC".to_string()),
            genre: Some("Rock; J-Pop".to_string()),
            ..full_metadata()
        };
        update_file_metadata(&file, &original, true).unwrap();
        update_file_rating(&file, 4).unwrap();
        update_file_replay_gain(
            &file,
            &ReplayGain {
                track_gain: Some(-6.0),
                ..Default::default()
            },
        )
        .unwrap();
        let picture = EmbeddedPicture {
            data: jpeg(8, 8),
            mime_type: "image/jpeg".to_string(),
        };
        set_file_album_art(&file, &picture).unwrap();
        let before = primary_items(&file);

        let edit = reloaded(&update_file_metadata(&file, &other_metadata(), true).unwrap());
        assert_eq!(edit.changed_fields(), TagField::ALL, "{name}");
        assert_ne!(primary_items(&file), before, "{name}");
        let written = primary_items(&file);

        let undo = undo_file_edit(&file, &edit).unwrap();
        assert_eq!(undo.restored, TagField::ALL, "{name}");
        assert!(
            undo.changed.is_empty() && undo.remaining.is_none(),
            "{name}"
        );
        assert!(!undo.is_untitled, "{name}");
        assert_eq!(primary_items(&file), before, "{name}");
        assert_eq!(read_file_tags(&file).unwrap(), original, "{name}");
        let info = extract_all_file_info(&file).unwrap();
        assert_eq!(info.rating, 4, "{name}");
        assert_eq!(info.replay_gain.track_gain, Some(-6.0), "{name}");
        assert!(extract_album_art(&file).unwrap().is_some(), "{name}");

        // 元に戻した書き込みも、元に戻せる（戻す前の値を失わない）
        let redo = undo_file_edit(&file, &reloaded(&undo.edit)).unwrap();
        assert!(redo.remaining.is_none(), "{name}");
        assert_eq!(primary_items(&file), written, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 値がなかった項目は、タグから取り除く（空の値を残さない）
#[test]
fn test_fields_without_a_value_are_removed_again() {
    let dir = temp_dir();
    for file in tag_test_files(&dir) {
        let name = name_of(&file);
        update_file_metadata(&file, &Metadata::default(), true).unwrap();
        update_file_rating(&file, 3).unwrap();
        let before = primary_items(&file);

        let edit = reloaded(&update_file_metadata(&file, &full_metadata(), true).unwrap());
        assert_eq!(edit.changed_fields(), TagField::ALL, "{name}");
        assert!(edit.adds_title(), "{name}");
        let undo = undo_file_edit(&file, &edit).unwrap();

        assert!(undo.remaining.is_none() && undo.is_untitled, "{name}");
        assert_eq!(primary_items(&file), before, "{name}");
        assert_eq!(
            read_file_tags(&file).unwrap(),
            Metadata::default(),
            "{name}"
        );
        assert_eq!(extract_all_file_info(&file).unwrap().rating, 3, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 値を取り除いた書き込みも、元の値に戻る
#[test]
fn test_removed_values_come_back() {
    let dir = temp_dir();
    for file in tag_test_files(&dir) {
        let name = name_of(&file);
        update_file_metadata(&file, &full_metadata(), true).unwrap();
        let before = primary_items(&file);

        let edit = reloaded(&update_file_metadata(&file, &Metadata::default(), true).unwrap());
        assert_eq!(edit.changed_fields(), TagField::ALL, "{name}");
        undo_file_edit(&file, &edit).unwrap();

        assert_eq!(primary_items(&file), before, "{name}");
        assert_eq!(read_file_tags(&file).unwrap(), full_metadata(), "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 画面に出す値では落ちる内容（月日・`01`・数字でない番号・2つ目のコメント・値の区切り方）も戻る
#[test]
fn test_details_not_shown_in_the_editor_are_restored() {
    let dir = temp_dir();
    for name in ["flac.flac", "vorbis.ogg", "opus.opus", "ogg_flac.ogg"] {
        let file = copy_fixture(&dir, name);
        write_primary(&file, |tag| {
            for field in TagField::ALL {
                for key in field.keys() {
                    tag.remove_key(*key);
                }
            }
            for (key, value) in [
                (ItemKey::TrackTitle, "Title"),
                (ItemKey::TrackArtist, "A;B"),
                (ItemKey::Genre, "Rock"),
                (ItemKey::Genre, "Pop"),
                (ItemKey::RecordingDate, "2001-05-06"),
                (ItemKey::TrackNumber, "A1"),
                (ItemKey::TrackTotal, "09"),
                (ItemKey::DiscNumber, "01"),
                (ItemKey::Comment, "First"),
                (ItemKey::Comment, "Second"),
                (ItemKey::Bpm, "128.5"),
                (ItemKey::FlagCompilation, "0"),
            ] {
                tag.push(text(key, value));
            }
        });
        let before = primary_items(&file);

        // 1曲の編集（すべての項目を書き直す）
        let edit = reloaded(&update_file_metadata(&file, &full_metadata(), true).unwrap());
        assert_ne!(primary_items(&file), before, "{name}");
        undo_file_edit(&file, &edit).unwrap();
        assert_eq!(primary_items(&file), before, "{name}");

        // 1つの項目だけの編集（ほかの項目は、記録にも入らない）
        let year = Metadata {
            year: Some(1999),
            ..Metadata::default()
        };
        let edit = reloaded(&update_file_metadata(&file, &year, false).unwrap());
        assert_eq!(edit.changed_fields(), [TagField::Year], "{name}");
        assert_eq!(edit.fields.len(), 1, "{name}");
        undo_file_edit(&file, &edit).unwrap();
        assert_eq!(primary_items(&file), before, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 書き方だけがそろった項目は、変えた項目として出さない（元には戻す）
#[test]
fn test_changed_fields_leave_out_rewritten_values() {
    let dir = temp_dir();
    let file = copy_fixture(&dir, "flac.flac");
    write_primary(&file, |tag| {
        tag.insert_text(ItemKey::TrackTitle, "Title".to_string());
        tag.insert_text(ItemKey::TrackNumber, "01".to_string());
    });
    let before = primary_items(&file);
    let metadata = Metadata {
        title: Some("New".to_string()),
        ..read_file_tags(&file).unwrap()
    };

    let edit = update_file_metadata(&file, &metadata, true).unwrap();
    assert_eq!(edit.changed_fields(), [TagField::Title]);
    assert_ne!(primary_items(&file), before);
    undo_file_edit(&file, &edit).unwrap();
    assert_eq!(primary_items(&file), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ID3v2の、説明・言語の付いたコメントと歌詞が、すべて戻る
#[test]
fn test_id3v2_comments_with_descriptions_are_restored() {
    let dir = temp_dir();
    let file = copy_fixture(&dir, "lame.mp3");
    write_primary(&file, |tag| {
        for (key, description, lang, value) in [
            (ItemKey::Comment, "", *b"eng", "Comment"),
            (ItemKey::Comment, "", *b"jpn", "コメント"),
            (ItemKey::Comment, "Note", *b"eng", "Note"),
            (ItemKey::UnsyncLyrics, "", *b"jpn", "歌詞"),
            (ItemKey::UnsyncLyrics, "Translation", *b"eng", "Lyrics"),
        ] {
            let mut item = text(key, value);
            item.set_description(description.to_string());
            item.set_lang(lang);
            tag.push(item);
        }
        tag.insert_text(ItemKey::RecordingDate, "2001-05-06T07:08".to_string());
    });
    let before = primary_items(&file);

    let edit = reloaded(&update_file_metadata(&file, &full_metadata(), true).unwrap());
    let undo = undo_file_edit(&file, &edit).unwrap();

    assert!(undo.remaining.is_none());
    assert_eq!(primary_items(&file), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 書き込みの後に変わった項目は、そのままにする（ほかの項目は戻し、残りは後でもう一度戻せる）
#[test]
fn test_fields_changed_after_the_write_are_kept() {
    let dir = temp_dir();
    for file in tag_test_files(&dir) {
        let name = name_of(&file);
        let title_and_album = |title: &str, album: &str| Metadata {
            title: Some(title.to_string()),
            album: Some(album.to_string()),
            ..Metadata::default()
        };
        let album = |album: &str| Metadata {
            album: Some(album.to_string()),
            ..Metadata::default()
        };
        let shown = || {
            let tags = read_file_tags(&file).unwrap();
            (tags.title.unwrap(), tags.album.unwrap())
        };
        let pair = |title: &str, album: &str| (title.to_string(), album.to_string());

        update_file_metadata(&file, &title_and_album("T0", "A0"), true).unwrap();
        let edit = update_file_metadata(&file, &title_and_album("T1", "A1"), false).unwrap();
        // 書き込みの後の、ほかの編集（評価と、アルバム）
        update_file_rating(&file, 5).unwrap();
        update_file_metadata(&file, &album("A2"), false).unwrap();

        let undo = undo_file_edit(&file, &edit).unwrap();
        assert_eq!(undo.restored, [TagField::Title], "{name}");
        assert_eq!(undo.changed, [TagField::Album], "{name}");
        assert_eq!(shown(), pair("T0", "A2"), "{name}");
        assert_eq!(extract_all_file_info(&file).unwrap().rating, 5, "{name}");

        // 変わったままなら、もう一度戻しても、ファイルに触れない
        let remaining = reloaded(&undo.remaining.unwrap());
        let bytes = std::fs::read(&file).unwrap();
        let undo = undo_file_edit(&file, &remaining).unwrap();
        assert_eq!(undo.changed, [TagField::Album], "{name}");
        assert!(undo.restored.is_empty() && undo.edit.is_empty(), "{name}");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{name}");

        // 後の変更を取り消した後なら、残りも戻せる
        update_file_metadata(&file, &album("A1"), false).unwrap();
        let undo = undo_file_edit(&file, &remaining).unwrap();
        assert!(undo.remaining.is_none(), "{name}");
        assert_eq!(shown(), pair("T0", "A0"), "{name}");
        // すでに元の値の時は、戻したものとして扱う（ファイルに触れない）
        let bytes = std::fs::read(&file).unwrap();
        let undo = undo_file_edit(&file, &remaining).unwrap();
        assert_eq!(undo.restored, [TagField::Album], "{name}");
        assert!(undo.remaining.is_none() && undo.edit.is_empty(), "{name}");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 続けて行った書き込みは、新しいものから順に戻せる
#[test]
fn test_consecutive_writes_are_undone_from_the_latest() {
    let dir = temp_dir();
    let file = copy_fixture(&dir, "lame.mp3");
    let title = |title: &str| Metadata {
        title: Some(title.to_string()),
        ..Metadata::default()
    };
    let shown = || read_file_tags(&file).unwrap().title.unwrap();
    update_file_metadata(&file, &title("T0"), true).unwrap();
    let first = update_file_metadata(&file, &title("T1"), false).unwrap();
    let second = update_file_metadata(&file, &title("T2"), false).unwrap();

    // 先の書き込みは、後の書き込みを戻すまで戻せない（後の値を失わない）
    assert_eq!(
        undo_file_edit(&file, &first).unwrap().changed,
        [TagField::Title]
    );
    assert_eq!(shown(), "T2");
    undo_file_edit(&file, &second).unwrap();
    assert_eq!(shown(), "T1");
    undo_file_edit(&file, &first).unwrap();
    assert_eq!(shown(), "T0");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ファイルの末尾の、ID3v1のタグ（128バイト）
fn id3v1_bytes(file: &Path) -> Vec<u8> {
    let bytes = std::fs::read(file).unwrap();
    bytes[bytes.len() - 128..].to_vec()
}

/// ID3v1の中の、文字コードの違う文字（Shift_JISの日本語など）も、元のバイト列に戻る
///
/// 書き込みの時は、既定のタグの内容で作り直され、Latin-1にない文字は`?`になる（ADR-075）。
#[test]
fn test_id3v1_bytes_are_restored() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);
    let mut bytes = std::fs::read(&file).unwrap();
    let start = bytes.len() - 128;
    assert_eq!(&bytes[start..start + 3], b"TAG");
    // 「日本」「曲」のShift_JIS
    bytes[start + 3..start + 33].fill(0);
    bytes[start + 3..start + 7].copy_from_slice(&[0x93, 0xfa, 0x96, 0x7b]);
    bytes[start + 33..start + 63].fill(0);
    bytes[start + 33..start + 35].copy_from_slice(&[0x8b, 0xc8]);
    bytes[start + 93..start + 97].copy_from_slice(b"1998");
    std::fs::write(&file, &bytes).unwrap();
    let before = id3v1_bytes(&file);

    let metadata = Metadata {
        title: Some("新しいタイトル".to_string()),
        ..Metadata::default()
    };
    let edit = reloaded(&update_file_metadata(&file, &metadata, false).unwrap());
    assert_ne!(id3v1_bytes(&file), before);
    let undo = undo_file_edit(&file, &edit).unwrap();

    assert!(undo.remaining.is_none());
    assert_eq!(id3v1_bytes(&file), before);
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));

    // 書き込みの後にID3v1も変わっていれば、元の内容へは戻さず、既定のタグに合わせる
    let edit = update_file_metadata(&file, &metadata, false).unwrap();
    let artist = Metadata {
        artist: Some("Later".to_string()),
        ..Metadata::default()
    };
    update_file_metadata(&file, &artist, false).unwrap();
    undo_file_edit(&file, &edit).unwrap();
    let mpeg = read_mpeg(&file);
    let id3v1 = mpeg.id3v1().unwrap();
    assert_eq!(id3v1.title.as_deref(), Some("Old Title"));
    assert_eq!(id3v1.artist.as_deref(), Some("Later"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 並び順を足してID3v2.4になったタグは、元に戻すとv2.3に戻る
#[test]
fn test_id3v23_version_is_restored() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);
    let before = primary_items(&file);
    let metadata = Metadata {
        title: Some("New Title".to_string()),
        artist: Some("A; B".to_string()),
        title_sort: Some("Title, New".to_string()),
        ..Default::default()
    };

    let edit = reloaded(&update_file_metadata(&file, &metadata, true).unwrap());
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V4));
    let undo = undo_file_edit(&file, &edit).unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));
    assert_eq!(primary_items(&file), before);

    // やり直すと、またv2.4になり、もう一度戻せる
    let redo = undo_file_edit(&file, &undo.edit).unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V4));
    assert_eq!(read_file_tags(&file).unwrap(), metadata);
    undo_file_edit(&file, &redo.edit).unwrap();
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));
    assert_eq!(primary_items(&file), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 書き込みの後に、ほかの項目が変わっていれば、v2.4のままにする（v2.3で表せない値を落とさない）
#[test]
fn test_id3v24_is_kept_if_other_items_were_added_later() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);
    let metadata = Metadata {
        title_sort: Some("Title".to_string()),
        ..Default::default()
    };
    let edit = reloaded(&update_file_metadata(&file, &metadata, false).unwrap());
    // ほかのアプリが、年と月だけの日付を書いた
    write_primary(&file, |tag| {
        tag.insert_text(ItemKey::RecordingDate, "2001-05".to_string());
    });

    let undo = undo_file_edit(&file, &edit).unwrap();

    assert!(undo.remaining.is_none());
    assert_eq!(read_file_tags(&file).unwrap().title_sort, None);
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V4));
    assert!(primary_items(&file).contains(&TagValue(text(ItemKey::RecordingDate, "2001-05"))));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ID3v2.3の複数の値（`; `でつないだ1つの値）も、書き込んだ値と同じと見分けて、元に戻せる
#[test]
fn test_joined_values_of_id3v23_are_recognized() {
    let dir = temp_dir();
    let file = write_mp3_with_id3v23_and_id3v1(&dir);
    let artist = |artist: &str| Metadata {
        artist: Some(artist.to_string()),
        ..Metadata::default()
    };
    update_file_metadata(&file, &artist("A"), false).unwrap();

    let edit = reloaded(&update_file_metadata(&file, &artist("B; C"), false).unwrap());
    let undo = undo_file_edit(&file, &edit).unwrap();

    assert_eq!(undo.restored, [TagField::Artist]);
    assert_eq!(read_file_tags(&file).unwrap().artist.as_deref(), Some("A"));
    assert_eq!(id3v2_version(&file, FileType::Mpeg), Some(Id3v2Version::V3));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// RIFF INFOだけを持っていたWAVの、RIFF INFOにしかない項目も戻る
#[test]
fn test_riff_info_only_items_are_restored() {
    use lofty::config::WriteOptions;
    use lofty::tag::TagExt;

    let dir = temp_dir();
    let file = dir.join("a.wav");
    write_test_wav(&file);
    let mut info = Tag::new(TagType::RiffInfo);
    info.set_title("Info Title".to_string());
    info.set_artist("Info Artist".to_string());
    info.insert_text(ItemKey::OriginalMediaType, "CD".to_string());
    info.insert_text(ItemKey::EncodedBy, "Someone".to_string());
    info.save_to_path(&file, WriteOptions::default()).unwrap();
    let riff_info = || {
        let tagged = read_tagged_file(&file, ParseOptions::new()).unwrap();
        let tag = tagged.tag(TagType::RiffInfo).unwrap();
        sorted(tag.items().cloned().map(TagValue).collect())
    };
    let before = riff_info();
    let shown = read_file_tags(&file).unwrap();

    let edit = reloaded(&update_file_metadata(&file, &full_metadata(), true).unwrap());
    assert_ne!(riff_info(), before);
    let undo = undo_file_edit(&file, &edit).unwrap();

    assert!(undo.remaining.is_none());
    assert_eq!(riff_info(), before);
    assert_eq!(read_file_tags(&file).unwrap(), shown);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 読めない記録（知らない項目・知らないタグの種類・値のない項目）は、読み込みで失敗する
#[test]
fn test_unknown_records_are_rejected() {
    let field = |value: &str| {
        serde_json::from_str::<TagEdit>(&format!(
            r#"{{"fields":[{{"field":"title","before":[{value}],"after":[]}}]}}"#
        ))
    };
    assert!(field(r#"{"key":"TrackTitle","text":"A"}"#).is_ok());
    assert!(field(r#"{"key":"NoSuchKey","text":"A"}"#).is_err());
    assert!(field(r#"{"key":"TrackTitle"}"#).is_err());
    assert!(field(r#"{"key":"TrackTitle","text":"A","locator":"B"}"#).is_err());
    assert!(
        serde_json::from_str::<TagEdit>(
            r#"{"fields":[],"otherTags":[{"tag_type":"Nope","before":[],"after":[]}]}"#
        )
        .is_err()
    );
}
