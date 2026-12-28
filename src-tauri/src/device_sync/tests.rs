//! `device_sync`のテスト（行数が多いため、別のファイルに置く。ADR-168）

use super::*;

fn transfer_track(id: &str, artist: &str, album: &str, number: i32, title: &str) -> TransferTrack {
    TransferTrack {
        id: id.to_string(),
        file_path: format!("/music/{}.mp3", id),
        title: Some(title.to_string()),
        artist: Some(artist.to_string()),
        album: Some(album.to_string()),
        album_artist: None,
        compilation: false,
        genre: None,
        year: None,
        track_number: Some(number),
        disc_number: None,
        duration: Some(180),
        file_size: 100,
        bitrate: Some(320),
    }
}

/// 曲のアーティストで分ける配置の書式（曲のアーティスト/アルバム/曲名）
fn by_artist() -> Template {
    Template::parse("%artist%/%album%/[%disc%-]%track% %title%").unwrap()
}

/// 元のファイルが見つかるトラック（サイズ100・更新日時10。配置は曲のアーティストで分ける書式）
fn source(id: &str, artist: &str, album: &str, number: i32, title: &str) -> SourceTrack {
    let track = transfer_track(id, artist, album, number, title);
    SourceTrack {
        path: track_relative_path(&track, &by_artist(), None),
        track,
        file: Some(SourceFile {
            size: 100,
            modified_at: Some(10),
        }),
        transcode: None,
        extras: Vec::new(),
    }
}

fn entry(path: &str, track_id: &str) -> ManifestFile {
    ManifestFile {
        path: path.to_string(),
        track_id: track_id.to_string(),
        size: 100,
        modified_at: Some(10),
        device_size: None,
        transcode: None,
        device_modified_at: None,
    }
}

fn manifest(files: Vec<ManifestFile>) -> Manifest {
    Manifest {
        files,
        ..Manifest::new("device-1")
    }
}

/// デバイス上のファイル（パス → サイズ）から、サイズを調べる関数を作る
fn device(files: &[(&str, i64)]) -> impl Fn(&str) -> Option<i64> {
    let files: HashMap<String, i64> = files
        .iter()
        .map(|(path, size)| (path_key(path), *size))
        .collect();
    move |path| files.get(&path_key(path)).copied()
}

fn copy_dests(plan: &SyncPlan) -> Vec<&str> {
    plan.to_copy.iter().map(|op| op.dest.as_str()).collect()
}

fn paths(files: &[ManifestFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

#[test]
fn test_sanitize_component() {
    assert_eq!(sanitize_component("AC/DC"), "AC_DC");
    assert_eq!(
        sanitize_component("What? <Live>: \"A|B\"*"),
        "What_ _Live__ _A_B__"
    );
    assert_eq!(sanitize_component("a\tb\nc"), "a_b_c");
    // 先頭のドットと、前後の空白・末尾のドットを除く
    assert_eq!(
        sanitize_component("...And Justice for All"),
        "And Justice for All"
    );
    assert_eq!(sanitize_component("  R.E.M.  "), "R.E.M");
    assert_eq!(sanitize_component(" . "), "_");
    assert_eq!(sanitize_component(""), "_");
    // Windowsで使えない名前
    assert_eq!(sanitize_component("CON"), "_CON");
    assert_eq!(sanitize_component("nul.live"), "_nul.live");
    assert_eq!(sanitize_component("Console"), "Console");
}

#[test]
fn test_sanitize_component_normalizes_to_nfc() {
    // 「か」+ 濁点（NFD）を「が」（NFC）にそろえる
    assert_eq!(sanitize_component("か\u{3099}"), "が");
}

#[test]
fn test_sanitize_component_truncates_long_names() {
    let ascii = sanitize_component(&"a".repeat(300));
    assert_eq!(ascii.chars().count(), MAX_COMPONENT_CHARS);

    // マルチバイト文字はバイト数の上限で切る（文字の途中では切らない）
    let japanese = sanitize_component(&"あ".repeat(300));
    assert!(japanese.len() <= MAX_COMPONENT_BYTES);
    assert_eq!(japanese.chars().count(), MAX_COMPONENT_BYTES / 3);

    // 切り詰めた位置の空白は残さない
    let spaced = sanitize_component(&format!("{} tail", "a".repeat(MAX_COMPONENT_CHARS - 1)));
    assert_eq!(spaced, "a".repeat(MAX_COMPONENT_CHARS - 1));
}

#[test]
fn test_track_relative_path() {
    let by_artist = by_artist();
    let mut track = transfer_track("t1", "Artist", "Album", 3, "Title");
    assert_eq!(
        track_relative_path(&track, &by_artist, None),
        "Music/Artist/Album/03 Title.mp3"
    );

    track.disc_number = Some(2);
    assert_eq!(
        track_relative_path(&track, &by_artist, None),
        "Music/Artist/Album/2-03 Title.mp3"
    );

    // 拡張子は小文字にする
    track.file_path = "/music/Song.FLAC".to_string();
    track.disc_number = None;
    track.track_number = None;
    assert_eq!(
        track_relative_path(&track, &by_artist, None),
        "Music/Artist/Album/Title.flac"
    );
}

#[test]
fn test_track_relative_path_uses_album_artist_by_default() {
    let template = Template::parse(crate::device::DEFAULT_DEVICE_TEMPLATE).unwrap();
    // アルバムアーティストのある曲は、アルバムアーティストのフォルダ（フィーチャリングの曲も同じ）
    let mut track = transfer_track("t1", "Band feat. Guest", "Album", 3, "Title");
    track.album_artist = Some("Band".to_string());
    assert_eq!(
        track_relative_path(&track, &template, None),
        "Music/Band/Album/03 Title.mp3"
    );

    // アルバムアーティストのないコンピレーションは、Various Artists（一覧のまとめ方と同じ）
    let mut track = transfer_track("t2", "Someone", "Hits", 1, "Song");
    track.compilation = true;
    assert_eq!(
        track_relative_path(&track, &template, None),
        "Music/Various Artists/Hits/01 Song.mp3"
    );
    // 曲のアーティストで分ける書式では、曲のアーティストのフォルダ
    assert_eq!(
        track_relative_path(&track, &by_artist(), None),
        "Music/Someone/Hits/01 Song.mp3"
    );

    // `/`のない書式は、`Music`フォルダの直下
    let flat = Template::parse("%artist% - %title%").unwrap();
    assert_eq!(
        track_relative_path(&track, &flat, None),
        "Music/Someone - Song.mp3"
    );
}

#[test]
fn test_playlist_relative_path() {
    assert_eq!(
        playlist_relative_path("通勤", PlaylistFormat::M3u8),
        "Playlists/通勤.m3u8"
    );
    assert_eq!(
        playlist_relative_path("Road/Trip", PlaylistFormat::M3u8),
        "Playlists/Road_Trip.m3u8"
    );
    // `.m3u`の形式は、拡張子だけが違う（ADR-138）
    assert_eq!(
        playlist_relative_path("通勤", PlaylistFormat::M3u),
        "Playlists/通勤.m3u"
    );
}

/// 曲に添えるファイルのある、元のファイルが見つかるトラック
fn source_with_extras(id: &str, album: &str, number: i32, extras: Vec<SourceExtra>) -> SourceTrack {
    SourceTrack {
        extras,
        ..source(id, "Artist", album, number, id)
    }
}

fn extra(kind: ExtraKind, source: &str, size: i64) -> SourceExtra {
    SourceExtra {
        kind,
        source: source.to_string(),
        file: SourceFile {
            size,
            modified_at: Some(10),
        },
    }
}

fn extra_entry(path: &str, source: &str, size: i64) -> ManifestExtra {
    ManifestExtra {
        path: path.to_string(),
        source: source.to_string(),
        size,
        modified_at: Some(10),
    }
}

#[test]
fn test_plan_copies_lyrics_and_one_folder_image_per_folder() {
    let tracks = vec![
        source_with_extras(
            "t1",
            "Album",
            1,
            vec![
                extra(ExtraKind::Lyrics, "/music/t1.lrc", 5),
                extra(ExtraKind::FolderImage, "/music/Album/Cover.JPG", 50),
            ],
        ),
        // 同じフォルダの2曲目の画像は、1曲目のものと同じ場所になるため、コピーしない
        source_with_extras(
            "t2",
            "Album",
            2,
            vec![extra(ExtraKind::FolderImage, "/music/Other/folder.jpg", 60)],
        ),
    ];
    let plan = plan_sync(&tracks, &[], &manifest(vec![]), true, device(&[]));

    let mut dests: Vec<&str> = plan
        .extras_to_copy
        .iter()
        .map(|op| op.dest.as_str())
        .collect();
    dests.sort_unstable();
    assert_eq!(
        dests,
        [
            "Music/Artist/Album/01 t1.lrc",
            "Music/Artist/Album/Cover.JPG",
            "Music/Artist/Album/folder.jpg"
        ]
    );
    assert_eq!(plan.extra_copy_bytes(), 5 + 50 + 60);
}

#[test]
fn test_plan_does_not_place_folder_images_directly_in_music_folder() {
    // `/`のない書式の曲（`Music`フォルダの直下）には、フォルダの画像を置かない（歌詞は置く）
    let template = Template::parse("%artist% - %title%").unwrap();
    let mut track = source_with_extras(
        "t1",
        "Album",
        1,
        vec![
            extra(ExtraKind::Lyrics, "/music/t1.lrc", 5),
            extra(ExtraKind::FolderImage, "/music/cover.jpg", 50),
        ],
    );
    track.path = track_relative_path(&track.track, &template, None);
    let plan = plan_sync(&[track], &[], &manifest(vec![]), true, device(&[]));

    let dests: Vec<&str> = plan
        .extras_to_copy
        .iter()
        .map(|op| op.dest.as_str())
        .collect();
    assert_eq!(dests, ["Music/Artist - t1.lrc"]);
}

#[test]
fn test_plan_keeps_unchanged_extras_and_recopies_changed_ones() {
    let tracks = vec![source_with_extras(
        "t1",
        "Album",
        1,
        vec![
            extra(ExtraKind::Lyrics, "/music/t1.lrc", 5),
            extra(ExtraKind::FolderImage, "/music/cover.jpg", 70),
        ],
    )];
    let files = vec![entry("Music/Artist/Album/01 t1.mp3", "t1")];
    let on_device = [
        ("Music/Artist/Album/01 t1.mp3", 100),
        ("Music/Artist/Album/01 t1.lrc", 5),
        ("Music/Artist/Album/cover.jpg", 50),
    ];
    let manifest = Manifest {
        extras: vec![
            extra_entry("Music/Artist/Album/01 t1.lrc", "/music/t1.lrc", 5),
            // 元の画像が差し替えられた（サイズが変わった）
            extra_entry("Music/Artist/Album/cover.jpg", "/music/cover.jpg", 50),
        ],
        ..manifest(files)
    };

    let plan = plan_sync(&tracks, &[], &manifest, true, device(&on_device));

    assert_eq!(
        plan.kept_extras
            .iter()
            .map(|e| e.path.as_str())
            .collect::<Vec<_>>(),
        ["Music/Artist/Album/01 t1.lrc"]
    );
    assert_eq!(
        plan.extras_to_copy
            .iter()
            .map(|op| op.dest.as_str())
            .collect::<Vec<_>>(),
        ["Music/Artist/Album/cover.jpg"]
    );
    assert!(plan.extras_to_delete.is_empty());
}

#[test]
fn test_plan_does_not_overwrite_unmanaged_extras_and_adopts_same_size() {
    let tracks = vec![source_with_extras(
        "t1",
        "Album",
        1,
        vec![
            extra(ExtraKind::Lyrics, "/music/t1.lrc", 5),
            extra(ExtraKind::FolderImage, "/music/cover.jpg", 70),
        ],
    )];
    // 記録のないファイル: 同じサイズの歌詞はコピー済みとして記録し、違う画像は上書きしない
    let on_device = [
        ("Music/Artist/Album/01 t1.lrc", 5),
        ("Music/Artist/Album/cover.jpg", 999),
    ];
    let plan = plan_sync(&tracks, &[], &manifest(vec![]), true, device(&on_device));

    assert_eq!(
        plan.kept_extras
            .iter()
            .map(|e| e.path.as_str())
            .collect::<Vec<_>>(),
        ["Music/Artist/Album/01 t1.lrc"]
    );
    assert!(plan.extras_to_copy.is_empty());
}

#[test]
fn test_plan_deletes_extras_of_removed_tracks_but_keeps_those_of_left_tracks() {
    // t1は同期する曲で、歌詞ファイルがなくなった。t2は対象から外れた（残す設定）
    let tracks = vec![source("t1", "Artist", "Album", 1, "t1")];
    let files = vec![
        entry("Music/Artist/Album/01 t1.mp3", "t1"),
        entry("Music/Artist/Other/01 t2.mp3", "t2"),
    ];
    let on_device = [
        ("Music/Artist/Album/01 t1.mp3", 100),
        ("Music/Artist/Album/01 t1.lrc", 5),
        ("Music/Artist/Other/01 t2.mp3", 100),
        ("Music/Artist/Other/01 t2.lrc", 5),
        ("Music/Artist/Other/cover.jpg", 50),
    ];
    let manifest = Manifest {
        extras: vec![
            extra_entry("Music/Artist/Album/01 t1.lrc", "/music/t1.lrc", 5),
            extra_entry("Music/Artist/Other/01 t2.lrc", "/music/t2.lrc", 5),
            extra_entry("Music/Artist/Other/cover.jpg", "/music/cover.jpg", 50),
        ],
        ..manifest(files)
    };

    let plan = plan_sync(&tracks, &[], &manifest, false, device(&on_device));

    assert_eq!(
        plan.extras_to_delete
            .iter()
            .map(|e| e.path.as_str())
            .collect::<Vec<_>>(),
        ["Music/Artist/Album/01 t1.lrc"]
    );
    let mut kept: Vec<&str> = plan.kept_extras.iter().map(|e| e.path.as_str()).collect();
    kept.sort_unstable();
    assert_eq!(
        kept,
        [
            "Music/Artist/Other/01 t2.lrc",
            "Music/Artist/Other/cover.jpg"
        ]
    );
    assert_eq!(plan.extra_delete_bytes, 5);
}

#[test]
fn test_plan_moves_lyrics_with_renamed_tracks() {
    // 配置が変わって名前を変える曲の歌詞ファイルは、古い場所を消し、新しい場所へコピーする
    let mut tracks = vec![source_with_extras(
        "t1",
        "New Album",
        1,
        vec![extra(ExtraKind::Lyrics, "/music/t1.lrc", 5)],
    )];
    tracks[0].track.album = Some("New Album".to_string());
    let files = vec![entry("Music/Artist/Album/01 t1.mp3", "t1")];
    let on_device = [
        ("Music/Artist/Album/01 t1.mp3", 100),
        ("Music/Artist/Album/01 t1.lrc", 5),
    ];
    let manifest = Manifest {
        extras: vec![extra_entry(
            "Music/Artist/Album/01 t1.lrc",
            "/music/t1.lrc",
            5,
        )],
        ..manifest(files)
    };

    let plan = plan_sync(&tracks, &[], &manifest, true, device(&on_device));

    assert_eq!(plan.to_rename[0].to, "Music/Artist/New Album/01 t1.mp3");
    assert_eq!(
        plan.extras_to_copy[0].dest,
        "Music/Artist/New Album/01 t1.lrc"
    );
    assert_eq!(
        plan.extras_to_delete[0].path,
        "Music/Artist/Album/01 t1.lrc"
    );
}

#[test]
fn test_plan_renames_tracks_when_the_template_changes() {
    // 曲のアーティストで分ける書式でコピー済みの曲（元のファイルは変わっていない）
    let mut track = transfer_track("t1", "Someone", "Hits", 1, "Song");
    track.compilation = true;
    let files = vec![entry("Music/Someone/Hits/01 Song.mp3", "t1")];
    let on_device = [("Music/Someone/Hits/01 Song.mp3", 100)];
    let template = Template::parse(crate::device::DEFAULT_DEVICE_TEMPLATE).unwrap();
    let tracks = vec![SourceTrack {
        path: track_relative_path(&track, &template, None),
        track,
        file: Some(SourceFile {
            size: 100,
            modified_at: Some(10),
        }),
        transcode: None,
        extras: Vec::new(),
    }];

    let plan = plan_sync(&tracks, &[], &manifest(files), true, device(&on_device));
    assert!(plan.to_copy.is_empty());
    assert_eq!(plan.to_rename.len(), 1);
    assert_eq!(
        plan.to_rename[0].to,
        "Music/Various Artists/Hits/01 Song.mp3"
    );
}

#[test]
fn test_track_relative_path_falls_back_for_missing_tags() {
    let track = TransferTrack {
        id: "t1".to_string(),
        file_path: "/music/untagged song.m4a".to_string(),
        title: None,
        artist: Some("  ".to_string()),
        album: None,
        album_artist: None,
        compilation: false,
        genre: None,
        year: None,
        track_number: None,
        disc_number: None,
        duration: None,
        file_size: 0,
        bitrate: None,
    };
    assert_eq!(
        track_relative_path(&track, &by_artist(), None),
        "Music/Unknown Artist/Unknown Album/untagged song.m4a"
    );
}

#[test]
fn test_is_same_or_numbered() {
    assert!(is_same_or_numbered("A/B/01 T.mp3", "A/B/01 T.mp3"));
    assert!(is_same_or_numbered("A/B/01 T (2).mp3", "A/B/01 T.mp3"));
    assert!(is_same_or_numbered("A/B/01 T (13).mp3", "A/B/01 T.mp3"));
    // 大文字・小文字だけの違いは同じとみなす
    assert!(is_same_or_numbered("a/b/01 t.mp3", "A/B/01 T.mp3"));

    assert!(!is_same_or_numbered("A/B/01 T (x).mp3", "A/B/01 T.mp3"));
    assert!(!is_same_or_numbered("A/B/01 T ().mp3", "A/B/01 T.mp3"));
    assert!(!is_same_or_numbered("A/B/01 T.flac", "A/B/01 T.mp3"));
    assert!(!is_same_or_numbered("A/B/02 T.mp3", "A/B/01 T.mp3"));
}

#[test]
fn test_plan_copies_new_tracks_in_order() {
    let tracks = vec![
        source("t1", "Artist", "Album", 1, "One"),
        source("t2", "Artist", "Album", 2, "Two"),
    ];
    let plan = plan_sync(&tracks, &[], &manifest(vec![]), true, device(&[]));

    assert_eq!(
        copy_dests(&plan),
        [
            "Music/Artist/Album/01 One.mp3",
            "Music/Artist/Album/02 Two.mp3"
        ]
    );
    assert_eq!(plan.to_copy[0].source, "/music/t1.mp3");
    assert_eq!(plan.copy_bytes(), 200);
    assert!(plan.to_delete.is_empty() && plan.to_rename.is_empty() && plan.kept.is_empty());
}

#[test]
fn test_plan_keeps_unchanged_tracks() {
    let tracks = vec![source("t1", "Artist", "Album", 1, "One")];
    let path = "Music/Artist/Album/01 One.mp3";
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![entry(path, "t1")]),
        true,
        device(&[(path, 100)]),
    );

    assert_eq!(paths(&plan.kept), [path]);
    assert!(plan.to_copy.is_empty() && plan.to_delete.is_empty());
}

#[test]
fn test_plan_recopies_changed_source_and_broken_device_file() {
    let mut changed = source("t1", "Artist", "Album", 1, "One");
    changed.file = Some(SourceFile {
        size: 120,
        modified_at: Some(99),
    });
    let tracks = vec![
        changed,
        source("t2", "Artist", "Album", 2, "Two"),
        source("t3", "Artist", "Album", 3, "Three"),
    ];
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![
            entry("Music/Artist/Album/01 One.mp3", "t1"),
            entry("Music/Artist/Album/02 Two.mp3", "t2"),
            entry("Music/Artist/Album/03 Three.mp3", "t3"),
        ]),
        true,
        // t2はデバイスから消えていて、t3は途中までしか書かれていない
        device(&[
            ("Music/Artist/Album/01 One.mp3", 100),
            ("Music/Artist/Album/03 Three.mp3", 40),
        ]),
    );

    // 同じ場所にコピーし直す（削除はしない）
    assert_eq!(
        copy_dests(&plan),
        [
            "Music/Artist/Album/01 One.mp3",
            "Music/Artist/Album/02 Two.mp3",
            "Music/Artist/Album/03 Three.mp3"
        ]
    );
    assert_eq!(plan.to_copy[0].size, 120);
    assert!(plan.to_delete.is_empty() && plan.kept.is_empty());
}

#[test]
fn test_plan_treats_dst_shift_of_source_as_unchanged() {
    let mut shifted = source("t1", "Artist", "Album", 1, "One");
    shifted.file = Some(SourceFile {
        size: 100,
        modified_at: Some(10 + 3600),
    });
    let path = "Music/Artist/Album/01 One.mp3";
    let plan = plan_sync(
        &[shifted],
        &[],
        &manifest(vec![entry(path, "t1")]),
        true,
        device(&[(path, 100)]),
    );
    assert!(plan.to_copy.is_empty());
    assert_eq!(plan.kept.len(), 1);
}

#[test]
fn test_plan_removes_unselected_tracks_only_when_enabled() {
    let tracks = vec![source("t1", "Artist", "Album", 1, "One")];
    let files = vec![
        entry("Music/Artist/Album/01 One.mp3", "t1"),
        entry("Music/Artist/Album/02 Two.mp3", "t2"),
    ];
    let on_device = [
        ("Music/Artist/Album/01 One.mp3", 100),
        ("Music/Artist/Album/02 Two.mp3", 100),
    ];

    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(files.clone()),
        true,
        device(&on_device),
    );
    assert_eq!(paths(&plan.to_delete), ["Music/Artist/Album/02 Two.mp3"]);
    assert_eq!(plan.delete_bytes, 100);
    assert_eq!(paths(&plan.kept), ["Music/Artist/Album/01 One.mp3"]);

    // 削除しない設定では、記録を残す
    let plan = plan_sync(&tracks, &[], &manifest(files), false, device(&on_device));
    assert!(plan.to_delete.is_empty());
    assert_eq!(
        paths(&plan.kept),
        [
            "Music/Artist/Album/01 One.mp3",
            "Music/Artist/Album/02 Two.mp3"
        ]
    );
}

/// AACに変換してコピーする曲（配置は曲のアーティストで分ける書式。拡張子は`.m4a`）
fn transcoded(id: &str, title: &str, bitrate_kbps: u32) -> SourceTrack {
    let mut track = source(id, "Artist", "Album", 1, title);
    track.transcode = Some(Transcode { bitrate_kbps });
    track.path = track_relative_path(&track.track, &by_artist(), track.transcode);
    track
}

/// 変換してコピーした記録（デバイス上のサイズは`device_size`）
fn transcoded_entry(
    path: &str,
    track_id: &str,
    bitrate_kbps: u32,
    device_size: i64,
) -> ManifestFile {
    ManifestFile {
        device_size: Some(device_size),
        transcode: Some(Transcode { bitrate_kbps }.signature()),
        ..entry(path, track_id)
    }
}

#[test]
fn test_plan_transcodes_with_m4a_paths_and_estimated_sizes() {
    let tracks = vec![transcoded("t1", "One", 256)];
    let plan = plan_sync(&tracks, &[], &manifest(vec![]), true, device(&[]));

    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One.m4a"]);
    let op = &plan.to_copy[0];
    assert_eq!(op.transcode, Some(Transcode { bitrate_kbps: 256 }));
    // 元のファイルのサイズと、ビットレート×長さ（180秒）からの見積もり
    assert_eq!(op.size, 100);
    assert_eq!(op.device_size, 256 * 1000 / 8 * 180 + 256 * 1024);
    assert_eq!(plan.copy_bytes(), op.device_size);
    assert_eq!(plan.transcode_count(), 1);
}

#[test]
fn test_plan_keeps_transcoded_copies_until_the_setting_changes() {
    let path = "Music/Artist/Album/01 One.m4a";
    let recorded = manifest(vec![transcoded_entry(path, "t1", 256, 5000)]);
    let on_device = [(path, 5000)];

    // 元のファイル・設定が変わらず、デバイス上のサイズが記録と同じなら、そのまま
    let plan = plan_sync(
        &[transcoded("t1", "One", 256)],
        &[],
        &recorded,
        true,
        device(&on_device),
    );
    assert_eq!(paths(&plan.kept), [path]);
    assert!(plan.to_copy.is_empty());

    // ビットレートを変えた: 同じ場所に変換し直す
    let plan = plan_sync(
        &[transcoded("t1", "One", 128)],
        &[],
        &recorded,
        true,
        device(&on_device),
    );
    assert_eq!(copy_dests(&plan), [path]);
    assert!(plan.to_delete.is_empty() && plan.kept.is_empty());

    // 変換しない設定にした: 名前を変えずに、元のファイルをコピーしてから変換したファイルを消す
    let plan = plan_sync(
        &[source("t1", "Artist", "Album", 1, "One")],
        &[],
        &recorded,
        true,
        device(&on_device),
    );
    assert!(plan.to_rename.is_empty() && plan.to_delete.is_empty());
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One.mp3"]);
    assert_eq!(
        plan.to_copy[0].replaces.as_ref().map(|e| e.path.as_str()),
        Some(path)
    );
    assert_eq!(
        paths(&plan.deleted_files().cloned().collect::<Vec<_>>()),
        [path]
    );
}

#[test]
fn test_plan_does_not_rename_original_copies_into_transcoded_ones() {
    // 変換しないでコピーした曲を、変換する設定にした
    let old = "Music/Artist/Album/01 One.mp3";
    let plan = plan_sync(
        &[transcoded("t1", "One", 256)],
        &[],
        &manifest(vec![entry(old, "t1")]),
        true,
        device(&[(old, 100)]),
    );
    assert!(plan.to_rename.is_empty() && plan.to_delete.is_empty());
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One.m4a"]);
    assert_eq!(
        plan.to_copy[0].replaces.as_ref().map(|e| e.path.as_str()),
        Some(old)
    );
    assert_eq!(plan.delete_bytes, 100);

    // タグだけが変わった変換済みの曲は、名前を変える
    let recorded = "Music/Artist/Album/01 Old.m4a";
    let plan = plan_sync(
        &[transcoded("t1", "New", 256)],
        &[],
        &manifest(vec![transcoded_entry(recorded, "t1", 256, 5000)]),
        true,
        device(&[(recorded, 5000)]),
    );
    assert_eq!(plan.to_rename.len(), 1);
    assert_eq!(plan.to_rename[0].to, "Music/Artist/Album/01 New.m4a");
}

#[test]
fn test_plan_does_not_adopt_unmanaged_files_for_transcoded_tracks() {
    // 記録のない同じ名前・元と同じサイズのファイルは、変換したものか分からないため、使わない
    let desired = "Music/Artist/Album/01 One.m4a";
    let plan = plan_sync(
        &[transcoded("t1", "One", 256)],
        &[],
        &manifest(vec![]),
        true,
        device(&[(desired, 100)]),
    );
    assert!(plan.kept.is_empty());
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One (2).m4a"]);
}

#[test]
fn test_plan_renames_when_tags_change() {
    // タイトルを変えた（元のファイルは変わっていない）
    let tracks = vec![source("t1", "Artist", "Album", 1, "New Title")];
    let old = "Music/Artist/Album/01 Old Title.mp3";
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![entry(old, "t1")]),
        true,
        device(&[(old, 100)]),
    );

    assert_eq!(plan.to_rename.len(), 1);
    assert_eq!(plan.to_rename[0].entry.path, old);
    assert_eq!(plan.to_rename[0].to, "Music/Artist/Album/01 New Title.mp3");
    assert!(plan.to_copy.is_empty() && plan.to_delete.is_empty());
}

#[test]
fn test_plan_recopies_to_new_path_when_tags_and_file_change() {
    // タグをファイルに書き込んだ（配置も元のファイルも変わった）
    let mut edited = source("t1", "Artist", "Album", 1, "New Title");
    edited.file = Some(SourceFile {
        size: 130,
        modified_at: Some(50),
    });
    let old = "Music/Artist/Album/01 Old Title.mp3";
    let plan = plan_sync(
        &[edited],
        &[],
        &manifest(vec![entry(old, "t1")]),
        true,
        device(&[(old, 100)]),
    );

    assert_eq!(paths(&plan.to_delete), [old]);
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 New Title.mp3"]);
    assert!(plan.to_rename.is_empty());
}

#[test]
fn test_plan_ignores_case_only_tag_change() {
    let tracks = vec![source("t1", "The Artist", "Album", 1, "One")];
    let old = "Music/the artist/Album/01 One.mp3";
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![entry(old, "t1")]),
        true,
        device(&[(old, 100)]),
    );
    assert_eq!(paths(&plan.kept), [old]);
    assert!(plan.to_rename.is_empty() && plan.to_copy.is_empty());
}

#[test]
fn test_plan_numbers_colliding_paths_and_keeps_them_stable() {
    // 同じタグの別のトラック（大文字・小文字だけが違うものを含む）
    let tracks = vec![
        source("t1", "Artist", "Album", 1, "Same"),
        source("t2", "Artist", "Album", 1, "Same"),
        source("t3", "ARTIST", "Album", 1, "same"),
    ];
    let plan = plan_sync(&tracks, &[], &manifest(vec![]), true, device(&[]));
    assert_eq!(
        copy_dests(&plan),
        [
            "Music/Artist/Album/01 Same.mp3",
            "Music/Artist/Album/01 Same (2).mp3",
            "Music/ARTIST/Album/01 same (3).mp3"
        ]
    );

    // 次の同期では、連番の付いたパスをそのまま使う（t1が対象から外れても詰めない）
    let files = vec![
        entry("Music/Artist/Album/01 Same.mp3", "t1"),
        entry("Music/Artist/Album/01 Same (2).mp3", "t2"),
    ];
    let on_device = [
        ("Music/Artist/Album/01 Same.mp3", 100),
        ("Music/Artist/Album/01 Same (2).mp3", 100),
    ];
    let plan = plan_sync(
        &tracks[1..2],
        &[],
        &manifest(files),
        true,
        device(&on_device),
    );
    assert_eq!(paths(&plan.kept), ["Music/Artist/Album/01 Same (2).mp3"]);
    assert_eq!(paths(&plan.to_delete), ["Music/Artist/Album/01 Same.mp3"]);
    assert!(plan.to_copy.is_empty() && plan.to_rename.is_empty());
}

#[test]
fn test_plan_avoids_unmanaged_files() {
    // ユーザーが自分で置いたファイル（サイズが違う）は上書きしない
    let tracks = vec![source("t1", "Artist", "Album", 1, "One")];
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![]),
        true,
        device(&[("Music/Artist/Album/01 One.mp3", 999)]),
    );
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One (2).mp3"]);
    assert!(plan.to_delete.is_empty());
}

#[test]
fn test_plan_adopts_same_size_file_at_same_path() {
    let tracks = vec![
        source("t1", "Artist", "Album", 1, "One"),
        source("new-id", "Artist", "Album", 2, "Two"),
    ];
    let plan = plan_sync(
        &tracks,
        &[],
        // t1は記録がなく（管理ファイルをなくした）、2曲目はトラックが登録し直された
        &manifest(vec![entry("Music/Artist/Album/02 Two.mp3", "old-id")]),
        true,
        device(&[
            ("Music/Artist/Album/01 One.mp3", 100),
            ("Music/Artist/Album/02 Two.mp3", 100),
        ]),
    );

    assert!(plan.to_copy.is_empty() && plan.to_delete.is_empty());
    let mut kept: Vec<(&str, &str)> = plan
        .kept
        .iter()
        .map(|f| (f.path.as_str(), f.track_id.as_str()))
        .collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            ("Music/Artist/Album/01 One.mp3", "t1"),
            ("Music/Artist/Album/02 Two.mp3", "new-id")
        ]
    );
}

#[test]
fn test_plan_reuses_path_of_removed_track() {
    // 対象から外れた曲と同じ場所に、サイズの違う別の曲を置く（削除の後にコピーする）
    let mut replacement = source("t2", "Artist", "Album", 1, "One");
    replacement.file = Some(SourceFile {
        size: 150,
        modified_at: Some(20),
    });
    let path = "Music/Artist/Album/01 One.mp3";
    let files = vec![entry(path, "t1")];

    let plan = plan_sync(
        std::slice::from_ref(&replacement),
        &[],
        &manifest(files.clone()),
        true,
        device(&[(path, 100)]),
    );
    assert_eq!(paths(&plan.to_delete), [path]);
    assert_eq!(copy_dests(&plan), [path]);

    // 削除しない設定では、残す曲の場所を避ける
    let plan = plan_sync(
        &[replacement],
        &[],
        &manifest(files),
        false,
        device(&[(path, 100)]),
    );
    assert_eq!(copy_dests(&plan), ["Music/Artist/Album/01 One (2).mp3"]);
    assert_eq!(paths(&plan.kept), [path]);
}

#[test]
fn test_plan_keeps_device_copy_when_source_is_missing() {
    let mut unplugged = source("t1", "Artist", "Album", 1, "One");
    unplugged.file = None;
    let mut never_copied = source("t2", "Artist", "Album", 2, "Two");
    never_copied.file = None;
    let path = "Music/Artist/Album/01 One.mp3";

    let plan = plan_sync(
        &[unplugged, never_copied],
        &[],
        &manifest(vec![entry(path, "t1")]),
        true,
        device(&[(path, 100)]),
    );

    assert_eq!(plan.missing_source_count, 2);
    assert_eq!(paths(&plan.kept), [path]);
    assert!(plan.to_copy.is_empty() && plan.to_delete.is_empty());
}

#[test]
fn test_plan_ignores_duplicate_manifest_entries() {
    let tracks = vec![source("t1", "Artist", "Album", 1, "One")];
    let path = "Music/Artist/Album/01 One.mp3";
    let plan = plan_sync(
        &tracks,
        &[],
        &manifest(vec![
            entry(path, "t1"),
            // 同じパスの記録と、同じトラックの別のパスの記録
            entry(path, "t9"),
            entry("Music/Artist/Album/01 One (2).mp3", "t1"),
        ]),
        true,
        device(&[(path, 100), ("Music/Artist/Album/01 One (2).mp3", 100)]),
    );

    assert_eq!(paths(&plan.kept), [path]);
    assert_eq!(
        paths(&plan.to_delete),
        ["Music/Artist/Album/01 One (2).mp3"]
    );
}

fn playlist(id: &str, name: &str, track_ids: &[&str]) -> SourcePlaylist {
    SourcePlaylist {
        id: id.to_string(),
        name: name.to_string(),
        track_ids: track_ids.iter().map(|id| id.to_string()).collect(),
        format: PlaylistFormat::M3u8,
    }
}

fn playlist_entry(path: &str, playlist_id: &str) -> ManifestPlaylist {
    ManifestPlaylist {
        path: path.to_string(),
        playlist_id: playlist_id.to_string(),
    }
}

#[test]
fn test_plan_playlists_names_files() {
    let tracks = vec![
        source("t1", "Artist", "Album", 1, "One"),
        source("t2", "Artist", "Album", 2, "Two"),
    ];
    let playlists = vec![
        playlist("p1", "通勤", &["t2", "t1", "not-selected"]),
        playlist("p2", "通勤", &[]),
        playlist("p3", "Road/Trip", &["t1"]),
    ];
    let plan = plan_sync(&tracks, &playlists, &manifest(vec![]), true, device(&[]));

    let files: Vec<&str> = plan.playlists.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(
        files,
        [
            "Playlists/通勤.m3u8",
            "Playlists/通勤 (2).m3u8",
            "Playlists/Road_Trip.m3u8"
        ]
    );
    // 曲順どおりで、同期する曲にないトラックは含めない
    let ids: Vec<&str> = plan.playlists[0]
        .entries
        .iter()
        .map(|e| e.track_id.as_str())
        .collect();
    assert_eq!(ids, ["t2", "t1"]);
    assert_eq!(plan.playlists[0].entries[0].label, "Artist - Two");
}

#[test]
fn test_plan_playlists_handles_rename_and_removal() {
    let playlists = vec![
        playlist("p1", "通勤", &[]),
        playlist("p2", "新しい名前", &[]),
    ];
    let mut recorded = manifest(vec![]);
    recorded.playlists = vec![
        playlist_entry("Playlists/通勤.m3u8", "p1"),
        playlist_entry("Playlists/古い名前.m3u8", "p2"),
        playlist_entry("Playlists/外した.m3u8", "p3"),
    ];
    let on_device = [
        ("Playlists/通勤.m3u8", 10),
        ("Playlists/古い名前.m3u8", 10),
        ("Playlists/外した.m3u8", 10),
    ];

    let plan = plan_sync(&[], &playlists, &recorded, true, device(&on_device));
    let files: Vec<&str> = plan.playlists.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(files, ["Playlists/通勤.m3u8", "Playlists/新しい名前.m3u8"]);
    let deleted: Vec<&str> = plan
        .playlists_to_delete
        .iter()
        .map(|p| p.path.as_str())
        .collect();
    assert_eq!(
        deleted,
        ["Playlists/古い名前.m3u8", "Playlists/外した.m3u8"]
    );

    // 削除しない設定では、対象から外れたプレイリストは残す（名前を変えたものは消す）
    let plan = plan_sync(&[], &playlists, &recorded, false, device(&on_device));
    let deleted: Vec<&str> = plan
        .playlists_to_delete
        .iter()
        .map(|p| p.path.as_str())
        .collect();
    assert_eq!(deleted, ["Playlists/古い名前.m3u8"]);
    assert_eq!(
        plan.kept_playlists,
        [playlist_entry("Playlists/外した.m3u8", "p3")]
    );
}

#[test]
fn test_plan_moves_files_of_the_layout_without_music_folder() {
    // `Music`・`Playlists`フォルダを使う前の配置（デバイスのフォルダの直下）でコピーした曲は、
    // コピーし直さずに`Music`フォルダへ移し、プレイリストは`Playlists`フォルダに書き直す
    let tracks = vec![source("t1", "Artist", "Album", 1, "One")];
    let old = "Artist/Album/01 One.mp3";
    let mut recorded = manifest(vec![entry(old, "t1")]);
    recorded.playlists = vec![playlist_entry("通勤.m3u8", "p1")];
    let playlists = vec![playlist("p1", "通勤", &["t1"])];

    let plan = plan_sync(
        &tracks,
        &playlists,
        &recorded,
        true,
        device(&[(old, 100), ("通勤.m3u8", 10)]),
    );

    assert!(plan.to_copy.is_empty() && plan.to_delete.is_empty());
    assert_eq!(plan.to_rename.len(), 1);
    assert_eq!(plan.to_rename[0].to, "Music/Artist/Album/01 One.mp3");
    assert_eq!(
        plan.playlists_to_delete,
        [playlist_entry("通勤.m3u8", "p1")]
    );
    assert_eq!(plan.playlists[0].path, "Playlists/通勤.m3u8");
}

#[test]
fn test_plan_playlists_rewrites_files_when_the_format_changes() {
    // `.m3u8`で書き出したプレイリストを`.m3u`にした: 古いファイルを消し、`.m3u`で書き出す
    let mut recorded = manifest(vec![]);
    recorded.playlists = vec![playlist_entry("Playlists/通勤.m3u8", "p1")];
    let playlists = vec![SourcePlaylist {
        format: PlaylistFormat::M3u,
        ..playlist("p1", "通勤", &[])
    }];

    let plan = plan_sync(
        &[],
        &playlists,
        &recorded,
        true,
        device(&[("Playlists/通勤.m3u8", 10)]),
    );

    assert_eq!(plan.playlists[0].path, "Playlists/通勤.m3u");
    assert_eq!(
        plan.playlists_to_delete,
        [playlist_entry("Playlists/通勤.m3u8", "p1")]
    );
}

#[test]
fn test_plan_playlists_avoids_unmanaged_files() {
    let playlists = vec![playlist("p1", "通勤", &[])];
    let plan = plan_sync(
        &[],
        &playlists,
        &manifest(vec![]),
        true,
        device(&[("Playlists/通勤.m3u8", 10)]),
    );
    assert_eq!(plan.playlists[0].path, "Playlists/通勤 (2).m3u8");
}

#[test]
fn test_build_m3u8() {
    let entries = vec![
        PlaylistEntry {
            track_id: "t1".to_string(),
            duration: Some(215),
            label: "Artist - One".to_string(),
        },
        PlaylistEntry {
            track_id: "not-on-device".to_string(),
            duration: Some(100),
            label: "Artist - Missing".to_string(),
        },
        PlaylistEntry {
            track_id: "t2".to_string(),
            duration: None,
            label: "Two".to_string(),
        },
    ];
    let track_paths = HashMap::from([
        ("t1", "Music/Artist/Album/01 One.mp3"),
        ("t2", "Music/Unknown Artist/Unknown Album/Two.flac"),
    ]);

    // `Playlists`フォルダのプレイリストからは、デバイスのフォルダへ戻ってから`Music`フォルダを指す
    assert_eq!(
        build_m3u8("Playlists/通勤.m3u8", &entries, &track_paths),
        "#EXTM3U\r\n\
             #EXTINF:215,Artist - One\r\n../Music/Artist/Album/01 One.mp3\r\n\
             #EXTINF:-1,Two\r\n../Music/Unknown Artist/Unknown Album/Two.flac\r\n"
    );
    // デバイスのフォルダの直下のプレイリストなら、`..`を付けない
    assert_eq!(
        build_m3u8("通勤.m3u8", &entries[..1], &track_paths),
        "#EXTM3U\r\n#EXTINF:215,Artist - One\r\nMusic/Artist/Album/01 One.mp3\r\n"
    );
}

#[test]
fn test_track_label_replaces_control_characters() {
    let mut track = transfer_track("t1", "Artist", "Album", 1, "Line1\nLine2");
    assert_eq!(track_label(&track), "Artist - Line1 Line2");
    track.artist = None;
    assert_eq!(track_label(&track), "Line1 Line2");
}

#[test]
fn test_required_bytes_counts_the_most_space_used_during_the_sync() {
    let overwritten = "Music/Artist/Album/01 One.mp3";
    let changed = SourceTrack {
        file: Some(SourceFile {
            size: 120,
            modified_at: Some(99),
        }),
        ..source("t1", "Artist", "Album", 1, "One")
    };

    // 上書き: 新しいファイルを書き終えるまで、古いファイルも残る
    let plan = plan_sync(
        std::slice::from_ref(&changed),
        &[],
        &manifest(vec![entry(overwritten, "t1")]),
        true,
        device(&[(overwritten, 100)]),
    );
    assert_eq!(copy_dests(&plan), [overwritten]);
    assert_eq!(plan.required_bytes(), 120);

    // 2曲目の前に、1曲目の古いファイルの分が空く（合計の240にはならない）
    let second = "Music/Artist/Album/02 Two.mp3";
    let changed_second = SourceTrack {
        file: changed.file,
        ..source("t2", "Artist", "Album", 2, "Two")
    };
    let files = vec![entry(overwritten, "t1"), entry(second, "t2")];
    let on_device = [(overwritten, 100), (second, 100)];
    let plan = plan_sync(
        &[changed.clone(), changed_second],
        &[],
        &manifest(files.clone()),
        true,
        device(&on_device),
    );
    assert_eq!(plan.required_bytes(), 140);

    // 削除は先に行うため、始めに空く
    let plan = plan_sync(&[changed], &[], &manifest(files), true, device(&on_device));
    assert_eq!(plan.delete_bytes, 100);
    assert_eq!(plan.required_bytes(), 20);
}

#[test]
fn test_required_bytes_does_not_free_replaced_files_before_the_copy() {
    // 変換の設定が変わった曲は、変換できてから古いファイルを消す
    let old = "Music/Artist/Album/01 One.mp3";
    let on_device = [(old, 100_000_000)];
    let plan = plan_sync(
        &[transcoded("t1", "One", 256)],
        &[],
        &manifest(vec![entry(old, "t1")]),
        true,
        device(&on_device),
    );
    assert_eq!(plan.delete_bytes, 100_000_000);
    assert!(plan.to_copy[0].device_size > 0);
    assert_eq!(plan.required_bytes(), plan.to_copy[0].device_size);
}

#[test]
fn test_plan_does_not_count_folders_as_freed_space() {
    // 記録された場所に、ファイルではないもの（サイズは-1で渡される）がある
    let plan = plan_sync(
        &[],
        &[],
        &manifest(vec![entry("Music/Artist/Album/01 One.mp3", "t1")]),
        true,
        device(&[("Music/Artist/Album/01 One.mp3", -1)]),
    );
    assert_eq!(plan.to_delete.len(), 1);
    assert_eq!((plan.delete_bytes, plan.required_bytes()), (0, 0));
}
