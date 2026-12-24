//! `library_folder`のテスト（行数が多いため、別のファイルに置く。ADR-168）

use super::*;

#[test]
fn test_parse_network_mount_points() {
    let macos = "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)
//user@nas._smb._tcp.local/Music on /Volumes/Music Share (smbfs, nodev, nosuid, mounted by user)
afp_abc@nas on /Volumes/Old (afpfs, nodev, nosuid, mounted by user)
nas:/export on /private/var/automount/nfs (nfs, nodev, nosuid, automounted)
/dev/disk4s1 on /Volumes/USB (msdos, local, nodev, nosuid, noowners)";
    assert_eq!(
        parse_network_mount_points(macos),
        [
            std::path::PathBuf::from("/Volumes/Music Share"),
            std::path::PathBuf::from("/Volumes/Old"),
            std::path::PathBuf::from("/private/var/automount/nfs"),
        ]
    );
    let linux = "/dev/sda1 on / type ext4 (rw,relatime)
//nas/music on /mnt/music type cifs (rw,relatime)";
    assert_eq!(
        parse_network_mount_points(linux),
        [std::path::PathBuf::from("/mnt/music")]
    );
    assert!(parse_network_mount_points("").is_empty());
}

use crate::test_support::TempDir;

fn setup_test_db() -> Connection {
    crate::db::open_in_memory()
}

fn folder_paths(conn: &Connection) -> Vec<String> {
    find_all_folders(conn)
        .unwrap()
        .into_iter()
        .map(|f| f.path)
        .collect()
}

fn disk(path: &str, size: i64, modified_at: i64) -> DiskFile {
    DiskFile {
        path: path.to_string(),
        size: Some(size),
        modified_at: Some(modified_at),
    }
}

fn track(id: &str, path: &str, size: i64, modified_at: Option<i64>) -> TrackFileState {
    TrackFileState {
        id: id.to_string(),
        file_path: path.to_string(),
        file_size: size,
        file_modified_at: modified_at,
        is_missing: false,
    }
}

/// 前の再スキャンで見つからない曲にしたトラック
fn missing_track(id: &str, path: &str, size: i64, modified_at: Option<i64>) -> TrackFileState {
    TrackFileState {
        is_missing: true,
        ..track(id, path, size, modified_at)
    }
}

/// 同じフォルダ・中のフォルダは重なり、隣のフォルダ（名前の先頭が同じものを含む）は重ならない
#[test]
fn test_folders_overlap() {
    let dir = TempDir::new();
    let music = dir.path().join("Music");
    let inner = music.join("Albums");
    let sibling = dir.path().join("Music2");
    for path in [&inner, &sibling] {
        std::fs::create_dir_all(path).unwrap();
    }

    assert!(folders_overlap(&music, &music));
    assert!(folders_overlap(&music, &inner));
    assert!(folders_overlap(&inner, &music));
    assert!(!folders_overlap(&music, &sibling));
    // 見つからないフォルダも、パスで比べる
    assert!(folders_overlap(
        Path::new("/Volumes/外付け/Music"),
        Path::new("/Volumes/外付け/Music/Live")
    ));

    // シンボリックリンクを解決したパスでも比べる
    #[cfg(unix)]
    {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&inner, &link).unwrap();
        assert!(folders_overlap(&link, &music));
        assert!(!folders_overlap(&link, &sibling));
    }
}

/// フォルダ自身と中のファイル・フォルダは中にあり、外側のフォルダ・隣のフォルダは中にない
#[test]
fn test_is_within_folder() {
    let dir = TempDir::new();
    let music = dir.path().join("Music");
    let inner = music.join("Albums");
    let sibling = dir.path().join("Music2");
    for path in [&inner, &sibling] {
        std::fs::create_dir_all(path).unwrap();
    }
    let file = inner.join("a.mp3");
    std::fs::write(&file, b"").unwrap();

    assert!(is_within_folder(&music, &music));
    assert!(is_within_folder(&inner, &music));
    assert!(is_within_folder(&file, &music));
    assert!(!is_within_folder(&music, &inner));
    assert!(!is_within_folder(&sibling, &music));
    // 見つからないファイルも、パスで比べる
    assert!(is_within_folder(
        Path::new("/Volumes/外付け/Music/a.mp3"),
        Path::new("/Volumes/外付け/Music")
    ));

    // シンボリックリンクを解決したパスでも比べる
    #[cfg(unix)]
    {
        let link = dir.path().join("link.mp3");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(is_within_folder(&link, &music));
        assert!(!is_within_folder(&link, &sibling));
    }
}

/// スキャンした日時を記録する
#[test]
fn test_mark_scanned() {
    let conn = setup_test_db();
    let folder_id = register_folder(&conn, "/music", &[]).unwrap().unwrap();
    conn.execute(
        "UPDATE library_folders SET last_scanned_at = NULL WHERE id = ?1",
        [&folder_id],
    )
    .unwrap();

    mark_scanned(&conn, &folder_id).unwrap();

    let scanned_at = find_folder(&conn, &folder_id).unwrap().last_scanned_at;
    let scanned_at = scanned_at.expect("the scan time should be recorded");
    assert!(
        crate::datetime::parse_rfc3339(&scanned_at).is_some(),
        "{scanned_at}"
    );
}

/// 走査で読み飛ばす場所は、読み込まないフォルダを、ライブラリフォルダからの絶対パスにしたもの
#[test]
fn test_scan_exclusions() {
    let conn = setup_test_db();
    let folder_id = register_folder(&conn, "/music", &["Podcasts".to_string()])
        .unwrap()
        .unwrap();
    add_exclusion(&conn, &folder_id, "Live/Bootlegs").unwrap();
    let other = register_folder(&conn, "/other", &["Skip".to_string()])
        .unwrap()
        .unwrap();

    let folder = find_folder(&conn, &folder_id).unwrap();
    let mut expected = vec![
        PathBuf::from("/music/Live/Bootlegs"),
        PathBuf::from("/music/Podcasts"),
    ];
    expected.sort();
    assert_eq!(
        scan_exclusions(&conn, &folder).unwrap(),
        ScanExclusions::new(expected)
    );
    // ほかのライブラリフォルダの除外は含めない
    let other = find_folder(&conn, &other).unwrap();
    assert_eq!(
        scan_exclusions(&conn, &other).unwrap(),
        ScanExclusions::new(vec![PathBuf::from("/other/Skip")])
    );
}

#[test]
fn test_normalize_folder_path() {
    assert_eq!(normalize_folder_path("/music/"), "/music");
    assert_eq!(normalize_folder_path("/music"), "/music");
    assert_eq!(normalize_folder_path("C:\\Music\\"), "C:\\Music");
    // ルートは区切り文字を残す
    assert_eq!(normalize_folder_path("/"), "/");
    assert_eq!(normalize_folder_path("C:\\"), "C:\\");
}

#[test]
fn test_track_path_prefix_does_not_match_sibling_folder() {
    let prefix = track_path_prefix("/music");
    assert!(format!("/music{}a.mp3", MAIN_SEPARATOR).starts_with(&prefix));
    assert!(!"/music2/a.mp3".starts_with(&prefix));
    // ルートには区切り文字を足さない
    assert_eq!(track_path_prefix("/"), "/");
}

#[test]
fn test_register_folder_merges_nested_folders() {
    let conn = setup_test_db();

    register_folder(&conn, "/music/jazz/", &[]).unwrap();
    register_folder(&conn, "/music/rock", &[]).unwrap();
    register_folder(&conn, "/other", &[]).unwrap();
    assert_eq!(
        folder_paths(&conn),
        ["/music/jazz", "/music/rock", "/other"]
    );

    // 登録済みのフォルダの中は登録しない
    register_folder(&conn, "/music/jazz/live", &[]).unwrap();
    assert_eq!(
        folder_paths(&conn),
        ["/music/jazz", "/music/rock", "/other"]
    );

    // 名前が前方一致するだけの別のフォルダは中とみなさない
    register_folder(&conn, "/music/jazz2", &[]).unwrap();
    assert_eq!(
        folder_paths(&conn),
        ["/music/jazz", "/music/jazz2", "/music/rock", "/other"]
    );

    // 登録済みのフォルダを含むフォルダは、中のフォルダの記録をまとめる
    register_folder(&conn, "/music", &[]).unwrap();
    assert_eq!(folder_paths(&conn), ["/music", "/other"]);
}

#[test]
fn test_register_same_folder_updates_scanned_at_only() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    let first = find_all_folders(&conn).unwrap().remove(0);

    conn.execute("UPDATE library_folders SET last_scanned_at = NULL", [])
        .unwrap();
    register_folder(&conn, "/music/", &[]).unwrap();

    let folders = find_all_folders(&conn).unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].id, first.id);
    assert!(folders[0].last_scanned_at.is_some());
}

fn exclusion_paths(conn: &Connection, folder_path: &str) -> Vec<String> {
    let folder = find_all_folders(conn)
        .unwrap()
        .into_iter()
        .find(|f| f.path == folder_path)
        .unwrap();
    find_exclusions(conn, &folder.id)
        .unwrap()
        .into_iter()
        .map(|e| e.path)
        .collect()
}

fn folder_id(conn: &Connection, folder_path: &str) -> String {
    find_all_folders(conn)
        .unwrap()
        .into_iter()
        .find(|f| f.path == folder_path)
        .unwrap()
        .id
}

/// 新しく登録する時だけ除外を記録し、フォルダの記録を消すと除外も消える
#[test]
fn test_register_folder_records_exclusions_only_when_new() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &["Music".to_string()]).unwrap();
    // 登録済みのフォルダをインポートし直しても、除外は変えない
    register_folder(&conn, "/music", &["Other".to_string()]).unwrap();
    register_folder(&conn, "/music/sub", &["Other".to_string()]).unwrap();
    assert_eq!(exclusion_paths(&conn, "/music"), ["Music"]);

    let id = folder_id(&conn, "/music");
    delete_folder(&conn, &id).unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM library_folder_exclusions",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn test_add_exclusion_merges_nested_and_rejects_inside() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    let id = folder_id(&conn, "/music");

    let added = add_exclusion(&conn, &id, "MusicBee/Podcasts").unwrap();
    assert_eq!(added.path, "MusicBee/Podcasts");
    assert_eq!(added.folder_id, id);
    add_exclusion(&conn, &id, "Music").unwrap();
    assert_eq!(
        exclusion_paths(&conn, "/music"),
        ["Music", "MusicBee/Podcasts"]
    );

    // すでに除外しているフォルダ（かその中）は足せない
    for inside in ["Music", "MusicBee/Podcasts/Show"] {
        assert!(matches!(
            add_exclusion(&conn, &id, inside),
            Err(AppError::Validation(_))
        ));
    }
    // 名前の先頭が同じだけのフォルダは、別のフォルダ
    add_exclusion(&conn, &id, "Music2").unwrap();
    // 除外しているフォルダを含むフォルダは、中の除外をまとめる
    add_exclusion(&conn, &id, "MusicBee").unwrap();
    assert_eq!(
        exclusion_paths(&conn, "/music"),
        ["Music", "Music2", "MusicBee"]
    );

    let music = find_exclusions(&conn, &id).unwrap().remove(0);
    assert_eq!(find_exclusion(&conn, &music.id).unwrap(), music);
    delete_exclusion(&conn, &music.id).unwrap();
    assert!(matches!(
        find_exclusion(&conn, &music.id),
        Err(AppError::NotFound(_))
    ));
    assert_eq!(exclusion_paths(&conn, "/music"), ["Music2", "MusicBee"]);
}

#[test]
fn test_relative_to_folder() {
    let dir = TempDir::new();
    let root = dir.path().join("music");
    fs::create_dir_all(root.join("MusicBee/Podcasts")).unwrap();
    let root_str = root.to_str().unwrap();

    assert_eq!(
        relative_to_folder(root_str, &root.join("MusicBee/Podcasts")).unwrap(),
        Path::new("MusicBee").join("Podcasts").to_str().unwrap()
    );
    // ライブラリフォルダそのもの・外のフォルダは選べない
    assert!(matches!(
        relative_to_folder(root_str, &root),
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        relative_to_folder(root_str, dir.path()),
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        relative_to_folder(root_str, &dir.path().join("music2")),
        Err(AppError::Validation(_))
    ));
}

/// ダイアログが、リンクをたどった後のパスを返した場合も、ライブラリフォルダの中として扱う
#[cfg(unix)]
#[test]
fn test_relative_to_folder_through_a_link() {
    let dir = TempDir::new();
    let real = dir.path().join("real");
    fs::create_dir_all(real.join("Podcasts")).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    let selected = fs::canonicalize(real.join("Podcasts")).unwrap();
    assert_eq!(
        relative_to_folder(link.to_str().unwrap(), &selected).unwrap(),
        "Podcasts"
    );
}

#[test]
fn test_default_exclusions_finds_known_app_folders() {
    let dir = TempDir::new();
    let root = dir.path();
    for folder in [
        "Music/Media.localized/Music",
        "musicbee/Podcasts",
        "GarageBand",
        "Logic",
        "Audio Music Apps",
        "iTunes/iTunes Media",
        "Artist/Album",
        // 既知のアプリのフォルダの中は、直下ではないため入れない
        "Artist/MusicBee",
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    // 同じ名前のファイルは入れない
    fs::write(root.join("Logic.txt"), b"").unwrap();

    assert_eq!(
        default_exclusions(root),
        [
            "Audio Music Apps",
            "GarageBand",
            "Logic",
            "Music",
            "iTunes",
            "musicbee"
        ]
    );
    assert!(default_exclusions(&root.join("none")).is_empty());
}

/// `Music`は、ミュージック（Music.app）の印がある時だけ入れる（自分の曲を入れた`Music`は読む）
#[test]
fn test_default_exclusions_checks_music_app_folder() {
    let dir = TempDir::new();
    let own = dir.path().join("drive");
    fs::create_dir_all(own.join("Music/Artist/Album")).unwrap();
    assert!(default_exclusions(&own).is_empty());

    let library = dir.path().join("home");
    fs::create_dir_all(library.join("Music/Music Library.musiclibrary")).unwrap();
    assert_eq!(default_exclusions(&library), ["Music"]);
}

#[test]
fn test_import_exclusions_for_registered_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &["Music".to_string()]).unwrap();

    // 登録済みのフォルダ（かその中）は、そのフォルダの除外を効かせ、記録は変えない
    for path in ["/music", "/music/", "/music/Artist"] {
        let exclusions = import_exclusions(&conn, path, &["Other".to_string()]).unwrap();
        assert_eq!(
            exclusions,
            ImportExclusions {
                scan: ScanExclusions::new(vec![PathBuf::from("/music/Music")]),
                to_register: Vec::new(),
            }
        );
    }
}

/// 新しく登録するフォルダは、既定の除外に、まとめる中のフォルダの除外を足す
#[test]
fn test_import_exclusions_for_new_folder_rebases_nested_exclusions() {
    let conn = setup_test_db();
    register_folder(&conn, "/home/Music/MusicBee", &["Podcasts".to_string()]).unwrap();
    // 利用者が登録したフォルダを含む既定の除外は、入れない
    register_folder(&conn, "/home/Music/Music/Media.localized/Music", &[]).unwrap();

    let defaults = ["Music".to_string(), "iTunes".to_string()];
    let exclusions = import_exclusions(&conn, "/home/Music", &defaults).unwrap();

    let podcasts = Path::new("MusicBee")
        .join("Podcasts")
        .to_str()
        .unwrap()
        .to_string();
    let mut expected = vec!["iTunes".to_string(), podcasts];
    expected.sort();
    assert_eq!(exclusions.to_register, expected);
    assert_eq!(
        exclusions.scan,
        ScanExclusions::new(
            expected
                .iter()
                .map(|path| Path::new("/home/Music").join(path))
                .collect()
        )
    );

    // 登録すると、中のフォルダの記録をまとめ、除外を引き継ぐ
    register_folder(&conn, "/home/Music", &exclusions.to_register).unwrap();
    assert_eq!(folder_paths(&conn), ["/home/Music"]);
    assert_eq!(exclusion_paths(&conn, "/home/Music"), expected);
}

fn music_folder_path(conn: &Connection) -> Option<String> {
    find_music_folder(conn).unwrap().map(|f| f.path)
}

/// 音楽フォルダの印は多くても1つで、移すとほかのフォルダの印は外れる
#[test]
fn test_set_and_clear_music_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    register_folder(&conn, "/other", &[]).unwrap();
    assert_eq!(music_folder_path(&conn), None);

    set_music_folder(&conn, &folder_id(&conn, "/music")).unwrap();
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/music"));
    set_music_folder(&conn, &folder_id(&conn, "/other")).unwrap();
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/other"));
    let marked: Vec<bool> = find_all_folders(&conn)
        .unwrap()
        .into_iter()
        .map(|f| f.is_music_folder)
        .collect();
    assert_eq!(marked, [false, true]);

    // ないフォルダは音楽フォルダにできず、今の音楽フォルダもそのまま
    assert!(matches!(
        set_music_folder(&conn, "00000000-0000-4000-8000-000000000000"),
        Err(AppError::NotFound(_))
    ));
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/other"));

    // 解除しても、ライブラリフォルダは残す
    clear_music_folder(&conn).unwrap();
    assert_eq!(music_folder_path(&conn), None);
    assert_eq!(folder_paths(&conn), ["/music", "/other"]);
}

/// 2つ目の印は、DBが受け付けない（部分一意インデックス）
#[test]
fn test_only_one_music_folder_can_be_marked() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    register_folder(&conn, "/other", &[]).unwrap();
    conn.execute(
        "UPDATE library_folders SET is_music_folder = 1 WHERE path = '/music'",
        [],
    )
    .unwrap();
    assert!(
        conn.execute(
            "UPDATE library_folders SET is_music_folder = 1 WHERE path = '/other'",
            []
        )
        .is_err()
    );
}

/// 音楽フォルダのライブラリフォルダを削除すると、未設定に戻る
#[test]
fn test_deleting_music_folder_clears_the_setting() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    let id = folder_id(&conn, "/music");
    set_music_folder(&conn, &id).unwrap();

    delete_folder(&conn, &id).unwrap();
    assert_eq!(music_folder_path(&conn), None);
}

/// 音楽フォルダを含むフォルダを登録すると、記録をまとめ、外のフォルダを音楽フォルダにする
#[test]
fn test_registering_outer_folder_moves_music_folder_outward() {
    let conn = setup_test_db();
    register_folder(&conn, "/home/Music/Muspice", &[]).unwrap();
    register_folder(&conn, "/home/Music/Downloads", &[]).unwrap();
    set_music_folder(&conn, &folder_id(&conn, "/home/Music/Muspice")).unwrap();

    let outer = register_folder(&conn, "/home/Music", &[]).unwrap();
    assert_eq!(outer, Some(folder_id(&conn, "/home/Music")));
    assert_eq!(folder_paths(&conn), ["/home/Music"]);
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/home/Music"));

    // 音楽フォルダを含まないフォルダをまとめても、印は付けない
    register_folder(&conn, "/other/a", &[]).unwrap();
    register_folder(&conn, "/other", &[]).unwrap();
    assert!(
        !find_folder_by_path(&conn, "/other")
            .unwrap()
            .unwrap()
            .is_music_folder
    );
}

/// 音楽フォルダがなければ、フォルダを登録して音楽フォルダにする（ほかのフォルダはそのまま）
#[test]
fn test_adopt_music_folder_registers_the_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/Volumes/NAS", &[]).unwrap();

    let adopted = adopt_music_folder(&conn, "/home/Music/Muspice/", &["iTunes".to_string()])
        .unwrap()
        .unwrap();

    assert_eq!(adopted.path, "/home/Music/Muspice");
    assert!(adopted.registered);
    assert_eq!(adopted.folder_id, folder_id(&conn, "/home/Music/Muspice"));
    assert_eq!(
        music_folder_path(&conn).as_deref(),
        Some("/home/Music/Muspice")
    );
    assert_eq!(folder_paths(&conn), ["/Volumes/NAS", "/home/Music/Muspice"]);
    assert_eq!(exclusion_paths(&conn, "/home/Music/Muspice"), ["iTunes"]);
}

/// すでに音楽フォルダがあれば、何も変えない
#[test]
fn test_adopt_music_folder_keeps_the_current_music_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/Volumes/NAS", &[]).unwrap();
    set_music_folder(&conn, &folder_id(&conn, "/Volumes/NAS")).unwrap();

    assert_eq!(
        adopt_music_folder(&conn, "/home/Music/Muspice", &[]).unwrap(),
        None
    );
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/Volumes/NAS"));
    assert_eq!(folder_paths(&conn), ["/Volumes/NAS"]);
}

/// 登録済みのフォルダの中なら、登録せずに、そのフォルダを音楽フォルダにする（入れ子にしない）
#[test]
fn test_adopt_music_folder_marks_the_outer_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/home/Music", &[]).unwrap();
    let outer = folder_id(&conn, "/home/Music");

    let adopted = adopt_music_folder(&conn, "/home/Music/Muspice", &[])
        .unwrap()
        .unwrap();

    assert_eq!(
        adopted,
        AdoptedMusicFolder {
            folder_id: outer,
            path: "/home/Music".to_string(),
            registered: false,
        }
    );
    assert_eq!(folder_paths(&conn), ["/home/Music"]);
    assert_eq!(music_folder_path(&conn).as_deref(), Some("/home/Music"));
}

/// 中にある登録済みのフォルダは、記録をまとめ、除外を引き継ぐ
#[test]
fn test_adopt_music_folder_merges_nested_folders() {
    let conn = setup_test_db();
    register_folder(&conn, "/home/Music/Muspice/Rock", &["Live".to_string()]).unwrap();

    let adopted = adopt_music_folder(&conn, "/home/Music/Muspice", &[])
        .unwrap()
        .unwrap();

    assert!(adopted.registered);
    assert_eq!(folder_paths(&conn), ["/home/Music/Muspice"]);
    let live = Path::new("Rock").join("Live").to_str().unwrap().to_string();
    assert_eq!(exclusion_paths(&conn, "/home/Music/Muspice"), [live]);
    assert_eq!(
        music_folder_path(&conn).as_deref(),
        Some("/home/Music/Muspice")
    );
}

#[test]
fn test_register_folder_returns_the_registered_folder() {
    let conn = setup_test_db();
    let id = register_folder(&conn, "/music", &[]).unwrap().unwrap();
    assert_eq!(id, folder_id(&conn, "/music"));
    // 同じフォルダは、そのフォルダのID。中のフォルダは、登録しない
    assert_eq!(register_folder(&conn, "/music/", &[]).unwrap(), Some(id));
    assert_eq!(register_folder(&conn, "/music/jazz", &[]).unwrap(), None);
}

#[test]
fn test_find_folder_by_path() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();

    assert_eq!(
        find_folder_by_path(&conn, "/music/")
            .unwrap()
            .map(|f| f.path),
        Some("/music".to_string())
    );
    assert_eq!(find_folder_by_path(&conn, "/music/jazz").unwrap(), None);
}

#[test]
fn test_find_and_delete_folder() {
    let conn = setup_test_db();
    register_folder(&conn, "/music", &[]).unwrap();
    let id = find_all_folders(&conn).unwrap()[0].id.clone();

    assert_eq!(find_folder(&conn, &id).unwrap().path, "/music");
    delete_folder(&conn, &id).unwrap();
    assert!(matches!(
        find_folder(&conn, &id),
        Err(AppError::NotFound(_))
    ));
}

/// 付け替えると、中の曲のパスの先頭と記録のパスが変わり、曲のID・統計・プレイリストへの登録・
/// 読み込まないフォルダ・音楽フォルダの印は残る
#[test]
fn test_relocate_folder_rewrites_track_paths() {
    let conn = setup_test_db();
    let folder_id = register_folder(&conn, "/old/music", &["Music".to_string()])
        .unwrap()
        .unwrap();
    set_music_folder(&conn, &folder_id).unwrap();
    conn.execute_batch(
        "INSERT INTO tracks (id, file_path, file_name, play_count, is_favorite, missing_since)
             VALUES ('t1', '/old/music/Artist/a.mp3', 'a.mp3', 3, 1, NULL),
                    ('t2', '/old/music/b.mp3', 'b.mp3', 0, 0, '2026-01-01T00:00:00Z'),
                    ('t3', '/old/music2/c.mp3', 'c.mp3', 0, 0, NULL);
             INSERT INTO playlists (id, name) VALUES ('p1', '通勤');
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('p1', 't1', 0);",
    )
    .unwrap();

    assert_eq!(
        relocate_folder(&conn, &folder_id, "/new/place/").unwrap(),
        2
    );

    let row = |id: &str| {
        conn.query_row(
            "SELECT file_path, file_name, play_count, is_favorite, missing_since IS NOT NULL
                 FROM tracks WHERE id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i32>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                ))
            },
        )
        .unwrap()
    };
    assert_eq!(
        row("t1"),
        (
            "/new/place/Artist/a.mp3".to_string(),
            "a.mp3".to_string(),
            3,
            true,
            false
        )
    );
    // 見つからない曲かどうかは、付け替えた後の再スキャンで確かめる
    assert_eq!(
        row("t2"),
        (
            "/new/place/b.mp3".to_string(),
            "b.mp3".to_string(),
            0,
            false,
            true
        )
    );
    // 名前が前方一致するだけの別のフォルダの曲は変えない
    assert_eq!(row("t3").0, "/old/music2/c.mp3");

    let folder = find_folder(&conn, &folder_id).unwrap();
    assert_eq!(folder.path, "/new/place");
    assert!(folder.is_music_folder);
    let exclusions: Vec<String> = find_exclusions(&conn, &folder_id)
        .unwrap()
        .into_iter()
        .map(|exclusion| exclusion.path)
        .collect();
    assert_eq!(exclusions, ["Music"]);
    let playlist_tracks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM playlist_tracks WHERE track_id = 't1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(playlist_tracks, 1);
}

/// 付け替えると、付け替えないほかの曲と同じパスになる曲を数える
#[test]
fn test_count_track_path_conflicts() {
    let conn = setup_test_db();
    conn.execute_batch(
        "INSERT INTO tracks (id, file_path, file_name) VALUES
                ('t1', '/old/a.mp3', 'a.mp3'),
                ('t2', '/old/sub/b.mp3', 'b.mp3'),
                ('t3', '/new/a.mp3', 'a.mp3'),
                ('t4', '/new/other.mp3', 'other.mp3'),
                ('t5', '/new/sub/b.mp3', 'b.mp3');",
    )
    .unwrap();

    assert_eq!(
        crate::repository::count_track_path_conflicts(&conn, "/old/", "/new/").unwrap(),
        2
    );
    assert_eq!(
        crate::repository::count_track_path_conflicts(&conn, "/old/", "/elsewhere/").unwrap(),
        0
    );
}

#[test]
fn test_plan_rescan_classifies_files() {
    let plan = plan_rescan(
        vec![
            disk("/m/new.mp3", 100, 10),
            disk("/m/same.mp3", 200, 20),
            disk("/m/resized.mp3", 301, 30),
            disk("/m/touched.mp3", 400, 41),
            disk("/m/legacy.mp3", 500, 50),
        ],
        vec![
            track("same", "/m/same.mp3", 200, Some(20)),
            track("resized", "/m/resized.mp3", 300, Some(30)),
            track("touched", "/m/touched.mp3", 400, Some(40)),
            track("legacy", "/m/legacy.mp3", 500, None),
            track("gone", "/m/gone.mp3", 600, Some(60)),
        ],
    );

    let paths = |files: &[DiskFile]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&plan.to_add), ["/m/new.mp3"]);
    assert_eq!(paths(&plan.to_update), ["/m/resized.mp3", "/m/touched.mp3"]);
    // 更新日時が未記録のトラックは、サイズが同じなら読み直さずに日時だけ記録する
    assert_eq!(plan.to_record_modified_at, [("legacy".to_string(), 50)]);
    assert_eq!(plan.to_mark_missing, ["gone"]);
    assert!(plan.to_restore.is_empty());
    assert!(!plan.missing_skipped);
}

/// ライブラリから削除した曲は、ファイルがあっても、再スキャンで追加しない（ほかの処理は変えない）
#[test]
fn test_skip_removed_drops_removed_tracks_from_the_files_to_add() {
    let mut plan = plan_rescan(
        vec![
            disk("/m/new.mp3", 100, 10),
            disk("/m/removed.mp3", 200, 20),
            disk("/m/touched.mp3", 400, 41),
        ],
        vec![track("touched", "/m/touched.mp3", 400, Some(40))],
    );
    let removed = HashSet::from(["/m/removed.mp3".to_string(), "/m/other.mp3".to_string()]);

    skip_removed(&mut plan, &removed);

    let paths = |files: &[DiskFile]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&plan.to_add), ["/m/new.mp3"]);
    assert_eq!(paths(&plan.to_update), ["/m/touched.mp3"]);
}

#[test]
fn test_plan_rescan_restores_and_keeps_missing_tracks() {
    let plan = plan_rescan(
        vec![
            disk("/m/back.mp3", 100, 10),
            disk("/m/back-changed.mp3", 201, 20),
            disk("/m/other.mp3", 300, 30),
        ],
        vec![
            // ファイルが同じ場所に戻った
            missing_track("back", "/m/back.mp3", 100, Some(10)),
            // 戻ったファイルの内容が変わっている場合は、読み直す
            missing_track("back-changed", "/m/back-changed.mp3", 200, Some(20)),
            // 見つからないままのトラックは、もう一度見つからない曲にはしない
            missing_track("still-gone", "/m/still-gone.mp3", 400, Some(40)),
            track("other", "/m/other.mp3", 300, Some(30)),
        ],
    );

    assert_eq!(plan.to_restore, ["back", "back-changed"]);
    assert_eq!(plan.to_update.len(), 1);
    assert_eq!(plan.to_update[0].path, "/m/back-changed.mp3");
    assert!(plan.to_mark_missing.is_empty());
    assert!(plan.to_add.is_empty());
}

#[test]
fn test_plan_rescan_treats_dst_shift_as_unchanged() {
    let tracks = vec![
        track("dst", "/m/dst.mp3", 100, Some(1_000_000)),
        track("dst-fat", "/m/dst-fat.mp3", 100, Some(1_000_000)),
        track("edited", "/m/edited.mp3", 100, Some(1_000_000)),
    ];
    let disk_files = vec![
        // 夏時間の切り替えでちょうど1時間ずれた（FAT系の2秒の精度を含む）
        disk("/m/dst.mp3", 100, 1_000_000 - 3600),
        disk("/m/dst-fat.mp3", 100, 1_000_000 + 3602),
        // 1時間と違うずれは、変更として読み直す
        disk("/m/edited.mp3", 100, 1_000_000 + 3700),
    ];

    let plan = plan_rescan(disk_files, tracks);

    assert_eq!(
        plan.to_record_modified_at,
        vec![
            ("dst".to_string(), 1_000_000 - 3600),
            ("dst-fat".to_string(), 1_000_000 + 3602)
        ]
    );
    let updated: Vec<&str> = plan.to_update.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(updated, ["/m/edited.mp3"]);
}

#[test]
fn test_plan_rescan_resized_legacy_track_is_reread() {
    let plan = plan_rescan(
        vec![disk("/m/a.mp3", 101, 10)],
        vec![track("a", "/m/a.mp3", 100, None)],
    );
    assert_eq!(plan.to_update.len(), 1);
    assert!(plan.to_record_modified_at.is_empty());
}

#[test]
fn test_plan_rescan_keeps_tracks_when_no_files_found() {
    // 外付けドライブの空のマウントポイントなどで、全曲を見つからない曲にしない
    let plan = plan_rescan(vec![], vec![track("a", "/m/a.mp3", 100, Some(1))]);
    assert!(plan.to_mark_missing.is_empty());
    assert!(plan.missing_skipped);

    // ライブラリにも曲がなければ、何もしないだけ
    let plan = plan_rescan(vec![], vec![]);
    assert!(!plan.missing_skipped);

    // すでに見つからない曲だけの場合も、何もしない
    let plan = plan_rescan(vec![], vec![missing_track("a", "/m/a.mp3", 100, Some(1))]);
    assert_eq!(plan, RescanPlan::default());
}

/// どのライブラリフォルダにも属さない曲だけにする（名前の先頭が同じだけのフォルダの曲も外の曲）
#[test]
fn test_outside_tracks() {
    let folders = [FolderRecord {
        id: "f".to_string(),
        path: "/music".to_string(),
        added_at: String::new(),
        last_scanned_at: None,
        is_music_folder: true,
    }];
    let tracks = vec![
        track("in", "/music/a.mp3", 1, None),
        track("sibling", "/music2/b.mp3", 1, None),
        track("downloads", "/Users/me/Downloads/c.mp3", 1, None),
    ];
    let ids: Vec<String> = outside_tracks(tracks, &folders)
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, ["sibling", "downloads"]);
}

/// ライブラリフォルダの外の曲は、登録済みの曲のファイルだけを確かめる
#[test]
fn test_plan_outside_rescan() {
    let tracks = vec![
        track("same", "/d/same.mp3", 100, Some(1)),
        track("changed", "/d/changed.mp3", 100, Some(1)),
        track("gone", "/d/gone.mp3", 100, Some(1)),
        track("unplugged", "/Volumes/USB/x.mp3", 100, Some(1)),
        missing_track("back", "/d/back.mp3", 100, Some(1)),
    ];
    let plan = plan_outside_rescan(tracks, |path| match path.to_str().unwrap() {
        "/d/same.mp3" | "/d/back.mp3" => OutsideFile::Present {
            size: Some(100),
            modified_at: Some(1),
        },
        "/d/changed.mp3" => OutsideFile::Present {
            size: Some(200),
            modified_at: Some(2),
        },
        "/d/gone.mp3" => OutsideFile::Missing,
        _ => OutsideFile::Unknown,
    });

    assert!(plan.to_add.is_empty());
    assert_eq!(
        plan.to_update
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        ["/d/changed.mp3"]
    );
    // フォルダの見つからない曲（外れたドライブ）は、見つからない曲にしない
    assert_eq!(plan.to_mark_missing, ["gone"]);
    assert_eq!(plan.to_restore, ["back"]);
    assert!(!plan.missing_skipped);
}

/// 確かめられるファイルが1つもなくても、フォルダがあれば見つからない曲にする
#[test]
fn test_plan_outside_rescan_marks_missing_without_any_file() {
    let plan = plan_outside_rescan(vec![track("gone", "/d/gone.mp3", 100, Some(1))], |_| {
        OutsideFile::Missing
    });
    assert_eq!(plan.to_mark_missing, ["gone"]);
    assert!(!plan.missing_skipped);
}

/// ファイルの状態: ある・フォルダはあるがファイルがない・フォルダもない
#[test]
fn test_outside_file_state() {
    let dir = TempDir::new();
    let file = dir.path().join("a.mp3");
    fs::write(&file, b"abc").unwrap();
    assert!(matches!(
        outside_file_state(&file),
        OutsideFile::Present { size: Some(3), .. }
    ));
    assert_eq!(
        outside_file_state(&dir.path().join("b.mp3")),
        OutsideFile::Missing
    );
    assert_eq!(
        outside_file_state(&dir.path().join("gone/c.mp3")),
        OutsideFile::Unknown
    );
}

#[test]
fn test_plan_rescan_treats_unreadable_metadata_as_unchanged() {
    let plan = plan_rescan(
        vec![DiskFile {
            path: "/m/a.mp3".to_string(),
            size: None,
            modified_at: None,
        }],
        vec![track("a", "/m/a.mp3", 100, Some(1))],
    );
    assert_eq!(plan, RescanPlan::default());
}
