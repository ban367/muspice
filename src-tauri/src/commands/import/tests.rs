//! `commands::import`のテスト（行数が多いため、別のファイルに置く。ADR-168）

use super::*;
use crate::metadata::test_images::write_wav;
use std::cell::RefCell;

/// CUEシートの曲を、取り込み・再スキャンで曲ごとに扱う（ADR-123）
#[test]
fn test_cue_sheet_tracks_are_imported_and_rescanned() {
    use crate::playback::test_audio::write_wav;
    use std::fs;
    let dir = crate::test_support::TempDir::new();
    let album = dir.path().join("Album");
    fs::create_dir_all(&album).unwrap();
    // 7500Hzで4秒（1/75秒が100フレーム）
    write_wav(&album.join("Album.wav"), 7_500, 1, 30_000);
    let cue = album.join("Album.cue");
    fs::write(
            &cue,
            "PERFORMER \"Artist\"\nTITLE \"Album\"\nREM DATE 2001\nFILE \"Album.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Two\"\n    PERFORMER \"Guest\"\n    INDEX 01 00:01:00\n",
        )
        .unwrap();
    let state = test_state();

    let scanned =
        crate::library::scan_directory(dir.path(), &crate::library::ScanExclusions::default())
            .unwrap();
    assert_eq!(
        scanned.audio_files,
        [
            PathBuf::from(crate::cue::virtual_path(&cue, 1)),
            PathBuf::from(crate::cue::virtual_path(&cue, 2))
        ]
    );
    let result =
        import_audio_files(&scanned.audio_files, DuplicateAction::Skip, &state, &|_| {}).unwrap();
    assert_eq!(result.imported_count, 2);

    let tracks = state
        .with_db(|db| crate::repository::find_all_tracks(db))
        .unwrap();
    let by_title = |title: &str| {
        tracks
            .iter()
            .find(|track| track.title.as_deref() == Some(title))
            .unwrap()
            .clone()
    };
    let (one, two) = (by_title("One"), by_title("Two"));
    assert_eq!(one.file_path, crate::cue::virtual_path(&cue, 1));
    assert_eq!(one.artist.as_deref(), Some("Artist"));
    assert_eq!(two.artist.as_deref(), Some("Guest"));
    assert_eq!(one.album.as_deref(), Some("Album"));
    assert_eq!(one.album_artist.as_deref(), Some("Artist"));
    assert_eq!(one.year, Some(2001));
    assert_eq!((one.track_number, two.track_number), (Some(1), Some(2)));
    assert_eq!((one.duration, two.duration), (Some(1), Some(3)));
    let cue_of = |track: &Track| track.cue.clone().unwrap();
    assert_eq!(
        cue_of(&one).source,
        album.join("Album.wav").to_string_lossy()
    );
    assert_eq!((cue_of(&one).start, cue_of(&one).end), (0, Some(75)));
    assert_eq!((cue_of(&two).start, cue_of(&two).end), (75, None));

    // 変わっていなければ、再スキャンで何もしない
    let plan = |state: &AppState| {
        let disk_files =
            crate::library::scan_directory(dir.path(), &crate::library::ScanExclusions::default())
                .unwrap()
                .audio_files
                .iter()
                .filter_map(|path| super::super::library_folders::disk_file_of(path))
                .collect();
        let tracks = state
            .with_db(|db| {
                crate::repository::find_track_file_states_under(
                    db,
                    &crate::library_folder::track_path_prefix(&dir.path().to_string_lossy()),
                )
            })
            .unwrap();
        crate::library_folder::plan_rescan(disk_files, tracks)
    };
    let unchanged = plan(&state);
    assert!(unchanged.to_add.is_empty() && unchanged.to_update.is_empty());
    assert!(unchanged.to_mark_missing.is_empty());
    // 取り込みで、CUEシートの更新日時を記録している
    assert!(unchanged.to_record_modified_at.is_empty());

    // フォルダを移した後に取り込むと、見つからない曲を移動の先に結び付け、音声ファイルの場所も変える
    let moved = dir.path().join("Moved");
    fs::rename(&album, &moved).unwrap();
    let moved_cue = moved.join("Album.cue");
    state
        .with_db(|db| {
            for track in [&one, &two] {
                crate::repository::mark_track_missing(db, &track.id, "2026-01-02T00:00:00Z")?;
            }
            Ok(())
        })
        .unwrap();
    let moved_files = [
        PathBuf::from(crate::cue::virtual_path(&moved_cue, 1)),
        PathBuf::from(crate::cue::virtual_path(&moved_cue, 2)),
    ];
    let relinked =
        import_audio_files(&moved_files, DuplicateAction::Skip, &state, &|_| {}).unwrap();
    assert_eq!(relinked.relinked_count, 2);
    let two_after = state
        .with_db(|db| crate::repository::find_track_by_id(db, &two.id))
        .unwrap();
    assert!(!two_after.is_missing);
    assert_eq!(two_after.file_path, crate::cue::virtual_path(&moved_cue, 2));
    assert_eq!(
        cue_of(&two_after).source,
        moved.join("Album.wav").to_string_lossy()
    );
    assert_eq!(cue_of(&two_after).start, 75);
    fs::rename(&moved, &album).unwrap();
    state
        .with_db(|db| {
            for (track, file_path) in [(&one, &one.file_path), (&two, &two.file_path)] {
                crate::repository::relink_track(
                    db,
                    &track.id,
                    file_path,
                    &track.file_name,
                    None,
                    track.cue.as_ref(),
                )?;
            }
            Ok(())
        })
        .unwrap();

    // CUEシートを消すと、どちらの曲も見つからない曲になる
    fs::remove_file(&cue).unwrap();
    let removed = plan(&state);
    assert_eq!(removed.to_mark_missing.len(), 2);
    assert_eq!(removed.to_add.len(), 1);
}

/// 名前をUTF-8として扱えないファイルは、そのファイルだけを取り込めなかったものとして、続ける
#[cfg(unix)]
#[test]
fn test_a_file_name_that_is_not_utf8_does_not_stop_the_import() {
    use std::os::unix::ffi::OsStringExt;
    let dir = crate::test_support::TempDir::new();
    let readable = dir.path().join("a.wav");
    crate::playback::test_audio::write_wav(&readable, 8_000, 1, 8_000);
    // ファイルは作らない（名前を文字列にできないことだけを確かめる。macOSは、UTF-8でない
    // 名前のファイルを作れない）
    let unreadable = dir.path().join(std::ffi::OsString::from_vec(vec![
        b'b', 0xff, b'.', b'w', b'a', b'v',
    ]));
    let state = test_state();

    let result = import_audio_files(
        &[unreadable, readable.clone()],
        DuplicateAction::Skip,
        &state,
        &|_| {},
    )
    .unwrap();

    assert_eq!(result.imported_count, 1);
    assert_eq!(result.error_count, 1);
    assert_eq!(result.errors.len(), 1);
    let paths = state
        .with_db(|db| crate::repository::find_all_file_paths(db))
        .unwrap();
    assert!(paths.contains(readable.to_str().unwrap()));
}

fn test_state() -> AppState {
    let conn = crate::db::open_in_memory();
    AppState::new(conn)
}

fn pending_files(name: &str) -> PendingTargets {
    PendingTargets {
        files: vec![PathBuf::from(name)],
        folders: Vec::new(),
    }
}

/// 預かっている間に新しく預けようとしても、先に預かったものを置き換えない
#[test]
fn test_pending_import_is_not_replaced_silently() {
    let pending = PendingImport::default();
    pending.hold_new(pending_files("/first.mp3")).unwrap();

    assert!(matches!(
        pending.hold_new(pending_files("/second.mp3")),
        Err(AppError::Validation(_))
    ));
    let taken = pending.take().unwrap();
    assert_eq!(taken.files, [PathBuf::from("/first.mp3")]);

    // 取り出してから預かり直すまでの間に新しく預かったものは、置き換えない
    pending.hold_new(pending_files("/second.mp3")).unwrap();
    pending.hold_again(taken);
    assert_eq!(
        pending.take().unwrap().files,
        [PathBuf::from("/second.mp3")]
    );
    // 何も預かっていなければ、預かり直す
    pending.hold_again(pending_files("/first.mp3"));
    assert!(pending.take().is_some());
}

/// 音楽ファイル（WAV）を2つ、フォルダ（中にWAVが1つ）を1つ、音楽ではないファイルを1つ作る
fn fixture() -> (PathBuf, [PathBuf; 4]) {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", Uuid::new_v4()));
    let album = dir.join("album");
    std::fs::create_dir_all(&album).unwrap();
    let first = dir.join("first.wav");
    let second = dir.join("second.WAV");
    let cover = dir.join("cover.jpg");
    write_wav(&first);
    write_wav(&second);
    write_wav(&album.join("inside.wav"));
    std::fs::write(&cover, b"not music").unwrap();
    (dir, [first, second, album, cover])
}

fn track_paths(state: &AppState) -> Vec<String> {
    let mut paths: Vec<String> = state
        .with_db(|db| crate::repository::find_all_tracks(db))
        .unwrap()
        .into_iter()
        .map(|track| track.file_path)
        .collect();
    paths.sort();
    paths
}

fn folder_paths(state: &AppState) -> Vec<String> {
    state
        .with_db(|db| crate::library_folder::find_all_folders(db))
        .unwrap()
        .into_iter()
        .map(|folder| folder.path)
        .collect()
}

#[test]
fn test_targets_are_split_into_audio_files_and_folders() {
    let (dir, [first, second, album, cover]) = fixture();

    let targets = ImportTargets::from_paths(&[
        first.clone(),
        cover.clone(),
        album.clone(),
        second.clone(),
        first.clone(),
        dir.join("missing.wav"),
    ]);
    // 音楽ではないファイル・ないファイル・重複は除く（拡張子の大文字と小文字は区別しない）
    assert_eq!(targets.files, vec![first, second]);
    assert_eq!(targets.folders, vec![album]);
    assert!(!targets.is_empty());
    assert!(ImportTargets::from_paths(&[cover, dir.join("missing.wav")]).is_empty());

    std::fs::remove_dir_all(&dir).unwrap();
}

/// ファイルを選んだインポートは、曲だけを登録する（フォルダは、ライブラリフォルダにしない）
#[test]
fn test_importing_files_registers_only_the_tracks() {
    let (dir, [first, second, _album, cover]) = fixture();
    let state = test_state();
    let progress = RefCell::new(Vec::new());
    let targets = ImportTargets::from_paths(&[first.clone(), cover, second.clone()]);

    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|event| {
        progress
            .borrow_mut()
            .push((event.current, event.total, event.current_file));
    })
    .unwrap();

    assert_eq!((result.imported_count, result.skipped_count), (2, 0));
    assert_eq!(
        track_paths(&state),
        [first.to_str().unwrap(), second.to_str().unwrap()]
    );
    // 同じフォルダにある、選んでいない曲（album/inside.wav）は登録しない
    assert!(folder_paths(&state).is_empty());
    assert_eq!(
        *progress.borrow(),
        [
            (1, 2, "first.wav".to_string()),
            (2, 2, "second.WAV".to_string())
        ]
    );

    // もう一度インポートすると、登録済みとしてスキップする
    let again = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();
    assert_eq!((again.imported_count, again.skipped_count), (0, 2));
    // 「このアプリで開く」では、開いた順に曲を受け取る
    let opened = state
        .with_db(|db| {
            crate::repository::find_tracks_by_file_paths(
                db,
                &[
                    second.to_str().unwrap().to_string(),
                    "/no/such/file.wav".to_string(),
                    first.to_str().unwrap().to_string(),
                ],
            )
        })
        .unwrap();
    assert_eq!(
        opened
            .iter()
            .map(|track| track.file_name.as_str())
            .collect::<Vec<_>>(),
        ["second.WAV", "first.wav"]
    );

    std::fs::remove_dir_all(&dir).unwrap();
}

/// フォルダを選んだインポート（`import_folder`）は、中の曲を登録し、フォルダを記録する
#[test]
fn test_importing_a_folder_registers_its_tracks_and_the_folder() {
    let (dir, [_first, _second, album, _cover]) = fixture();
    let state = test_state();
    let targets = ImportTargets::from_paths(std::slice::from_ref(&album));

    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();

    assert_eq!(result.imported_count, 1);
    assert_eq!(
        track_paths(&state),
        [album.join("inside.wav").to_str().unwrap()]
    );
    assert_eq!(folder_paths(&state), [album.to_str().unwrap()]);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// ライブラリから削除した曲は、フォルダの取り込みでは読み込み直さず、数を知らせる。ファイルを
/// 選んで取り込めば、取り込む（記録も外れる）
#[test]
fn test_importing_a_folder_skips_tracks_removed_from_the_library() {
    let (dir, [_first, _second, album, _cover]) = fixture();
    let state = test_state();
    let targets = ImportTargets::from_paths(std::slice::from_ref(&album));
    import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();
    let ids: Vec<String> = state
        .with_db(|db| crate::repository::find_all_tracks(db))
        .unwrap()
        .into_iter()
        .map(|track| track.id)
        .collect();
    state
        .with_db(|db| crate::library::remove_tracks(db, &ids, &|_| true))
        .unwrap();

    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();

    assert_eq!(
        (result.imported_count, result.removed_skipped_count),
        (0, 1)
    );
    assert!(track_paths(&state).is_empty());

    // 音楽フォルダへコピーする取り込みでも、読み込み直さない
    let copy = music_folder(&state, &dir);
    let report = import_copying(&state, &[], std::slice::from_ref(&album), &copy);
    assert_eq!(
        (
            report.result.copied_count,
            report.result.removed_skipped_count
        ),
        (0, 1)
    );

    // ファイルを選んだ時は、利用者が選んだものとして取り込む
    let file = album.join("inside.wav");
    let picked = ImportTargets::from_paths(std::slice::from_ref(&file));
    let result = import_targets(&state, &picked, DuplicateAction::Skip, &|_| {}).unwrap();
    assert_eq!(result.imported_count, 1);
    assert_eq!(track_paths(&state), [file.to_str().unwrap()]);
    let removed = state
        .with_db(|db| crate::removed_tracks::find_paths(db))
        .unwrap();
    assert!(removed.is_empty());

    std::fs::remove_dir_all(&dir).unwrap();
}

/// ファイルとフォルダを一緒に渡すと、フォルダの方はライブラリフォルダとして記録する
#[test]
fn test_importing_a_folder_with_files_registers_the_folder() {
    let (dir, [first, _second, album, _cover]) = fixture();
    let state = test_state();
    let targets = ImportTargets::from_paths(&[first, album.clone()]);

    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();

    assert_eq!(result.imported_count, 2);
    assert_eq!(track_paths(&state).len(), 2);
    assert_eq!(folder_paths(&state), [album.to_str().unwrap()]);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// フォルダのインポートは、読み飛ばす場所を読まず、直下の既知のアプリのフォルダを、
/// 読み込まないフォルダとして記録する
#[test]
fn test_importing_a_folder_skips_hidden_package_and_app_folders() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", Uuid::new_v4()));
    let music = dir.join("Music");
    for path in [
        "Artist/Album/01.wav",
        "Artist/Album/._01.wav",
        ".Trashes/501/a.wav",
        "Projects/Song.band/Media/b.wav",
        "Music/Media.localized/Music/c.wav",
        "MusicBee/Podcasts/Show/d.wav",
    ] {
        let path = music.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_wav(&path);
    }
    let state = test_state();
    let targets = ImportTargets::from_paths(std::slice::from_ref(&music));

    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();

    assert_eq!((result.imported_count, result.error_count), (1, 0));
    assert_eq!(
        track_paths(&state),
        [music.join("Artist/Album/01.wav").to_str().unwrap()]
    );
    assert_eq!(folder_paths(&state), [music.to_str().unwrap()]);
    let exclusions: Vec<String> = state
        .with_db(|db| {
            let folder = crate::library_folder::find_all_folders(db)?.remove(0);
            crate::library_folder::find_exclusions(db, &folder.id)
        })
        .unwrap()
        .into_iter()
        .map(|exclusion| exclusion.path)
        .collect();
    assert_eq!(exclusions, ["Music", "MusicBee"]);

    std::fs::remove_dir_all(&dir).unwrap();
}

/// 音楽フォルダ（ライブラリフォルダとして登録する）と、コピーの宛先
fn music_folder(state: &AppState, dir: &Path) -> CopyDestination {
    let folder = dir.join("Music");
    std::fs::create_dir_all(&folder).unwrap();
    state
        .with_db(|db| crate::library_folder::register_folder(db, folder.to_str().unwrap(), &[]))
        .unwrap();
    CopyDestination {
        folder,
        template: Template::parse(crate::settings::DEFAULT_MUSIC_FOLDER_TEMPLATE).unwrap(),
    }
}

/// 音楽フォルダへコピーして取り込む（取り込んだ結果でなければ、テストを失敗させる）
fn import_copying(
    state: &AppState,
    files: &[PathBuf],
    folders: &[PathBuf],
    copy: &CopyDestination,
) -> ImportReport {
    let folders: Vec<ScannedImportFolder> = folders
        .iter()
        .map(|folder| ScannedImportFolder::scan(state, folder).unwrap())
        .collect();
    match import_scanned(
        state,
        files,
        &folders,
        DuplicateAction::Skip,
        Some(copy),
        &|_| {},
    )
    .unwrap()
    {
        ImportRun::Imported(report) => report,
        _ => panic!("not imported"),
    }
}

/// ファイルは、音楽フォルダへ書式どおりにコピーし、コピー先の曲を登録する（元のファイルは残す）
#[test]
fn test_copying_files_places_them_in_the_music_folder() {
    let (dir, [first, _second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    let progress = RefCell::new(Vec::new());

    let folders: [ScannedImportFolder; 0] = [];
    let ImportRun::Imported(report) = import_scanned(
        &state,
        std::slice::from_ref(&first),
        &folders,
        DuplicateAction::Skip,
        Some(&copy),
        &|event| {
            progress
                .borrow_mut()
                .push((event.phase, event.current, event.total));
        },
    )
    .unwrap() else {
        panic!("not imported");
    };

    // タグのない曲は、アーティスト・アルバムが既定の名前で、タイトルはファイル名
    let target = copy.folder.join("Unknown Artist/Unknown Album/first.wav");
    assert!(target.is_file());
    assert!(first.is_file());
    assert_eq!(
        (report.result.imported_count, report.result.copied_count),
        (1, 1)
    );
    assert_eq!(track_paths(&state), [target.to_str().unwrap()]);
    assert_eq!(report.placed, HashMap::from([(first, target)]));
    assert_eq!(
        *progress.borrow(),
        [(ImportPhase::Reading, 1, 1), (ImportPhase::Copying, 1, 1)]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 取り込んだ曲には、フォルダの画像・歌詞ファイルがあるかを記録する（コピーした場合は、コピー先で見る。ADR-192）
#[test]
fn test_importing_records_folder_images_and_lyrics_files() {
    for copies in [false, true] {
        let dir = crate::test_support::TempDir::new();
        let album = dir.path().join("album");
        std::fs::create_dir_all(&album).unwrap();
        crate::metadata::test_images::write_wav(&album.join("1.wav"));
        crate::metadata::test_images::write_wav(&album.join("2.wav"));
        std::fs::write(album.join("1.lrc"), "[00:01.00]歌詞").unwrap();
        let cover = crate::metadata::test_images::jpeg(8, 8);
        std::fs::write(album.join("cover.jpg"), cover).unwrap();
        let state = test_state();

        if copies {
            let copy = music_folder(&state, dir.path());
            import_copying(&state, &[], &[album], &copy);
        } else {
            let folders = [ScannedImportFolder::scan(&state, &album).unwrap()];
            import_scanned(&state, &[], &folders, DuplicateAction::Skip, None, &|_| {}).unwrap();
        }

        let mut found: Vec<_> = state
            .with_db(|db| crate::repository::find_sidecar_states(db))
            .unwrap()
            .into_iter()
            .map(|track| {
                let recorded = track.recorded.unwrap();
                let name = Path::new(&track.file_path).file_name().unwrap().to_owned();
                (name, recorded.folder_art, recorded.lyrics_file)
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            [("1.wav".into(), true, true), ("2.wav".into(), true, false)],
            "copies: {copies}"
        );
    }
}

/// 途中のバッチを登録できなかった場合も、それまでに登録した曲のフォルダの画像はコピーする
#[test]
fn test_folder_images_are_copied_for_tracks_registered_before_a_failure() {
    let dir = std::env::temp_dir().join(format!("muspice-test-{}", Uuid::new_v4()));
    let state = test_state();
    let copy = music_folder(&state, &dir);
    let tagged = |path: &Path, album: &str| {
        write_wav(path);
        let metadata = crate::models::Metadata {
            artist: Some("Artist".to_string()),
            album: Some(album.to_string()),
            ..Default::default()
        };
        crate::metadata::update_file_metadata(path, &metadata, false).unwrap();
    };
    // アルバムA（1曲と画像。1つ目のバッチ）と、アルバムB（50曲。2つ目のバッチにかかる）
    let album_a = dir.join("A");
    let album_b = dir.join("B");
    std::fs::create_dir_all(&album_a).unwrap();
    std::fs::create_dir_all(&album_b).unwrap();
    let mut files = vec![album_a.join("a.wav")];
    tagged(&files[0], "Album A");
    std::fs::write(
        album_a.join("cover.jpg"),
        crate::metadata::test_images::jpeg(4, 4),
    )
    .unwrap();
    for index in 0..50 {
        let file = album_b.join(format!("b{index:02}.wav"));
        tagged(&file, "Album B");
        files.push(file);
    }

    // 2つ目のバッチのコピーを始めた所で、トランザクションを開いておき、登録を失敗させる
    let blocked = std::cell::Cell::new(false);
    let folders: [ScannedImportFolder; 0] = [];
    let imported = import_scanned(
        &state,
        &files,
        &folders,
        DuplicateAction::Skip,
        Some(&copy),
        &|event| {
            if event.phase == ImportPhase::Copying && event.current == 51 && !blocked.get() {
                blocked.set(true);
                state
                    .with_db(|db| {
                        db.execute_batch("BEGIN").unwrap();
                        Ok(())
                    })
                    .unwrap();
            }
        },
    );

    assert!(imported.is_err());
    state
        .with_db(|db| {
            db.execute_batch("ROLLBACK").unwrap();
            Ok(())
        })
        .unwrap();
    // 1つ目のバッチ（アルバムAとアルバムBの49曲）は登録したまま、アルバムAの画像もコピーした
    assert_eq!(track_paths(&state).len(), 50);
    assert!(copy.folder.join("Artist/Album A/cover.jpg").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 同じファイルをもう一度取り込むと、コピーせずに、コピー済みの曲として扱う
#[test]
fn test_copying_the_same_file_again_skips_it() {
    let (dir, [first, _second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    import_copying(&state, std::slice::from_ref(&first), &[], &copy);

    let again = import_copying(&state, std::slice::from_ref(&first), &[], &copy);

    let target = copy.folder.join("Unknown Artist/Unknown Album/first.wav");
    assert_eq!(
        (
            again.result.imported_count,
            again.result.skipped_count,
            again.result.copied_count
        ),
        (0, 1, 0)
    );
    assert!(again.result.not_copied.is_empty());
    assert_eq!(again.placed, HashMap::from([(first, target.clone())]));
    assert_eq!(track_paths(&state), [target.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// コピー先に別のファイルがある曲は、上書きせず、取り込まずに知らせる
#[test]
fn test_copying_never_overwrites_and_reports_skipped_tracks() {
    let (dir, [first, second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    let taken = copy.folder.join("Unknown Artist/Unknown Album/first.wav");
    std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
    std::fs::write(&taken, b"another song").unwrap();

    let report = import_copying(&state, &[first.clone(), second.clone()], &[], &copy);

    assert_eq!(std::fs::read(&taken).unwrap(), b"another song");
    assert_eq!(
        report.result.not_copied,
        [crate::music_folder_copy::NotCopied {
            source: first.to_str().unwrap().to_string(),
            target: Path::new("Unknown Artist/Unknown Album/first.wav")
                .to_string_lossy()
                .into_owned(),
            reason: crate::music_folder_copy::NotCopiedReason::TargetExists,
        }]
    );
    // もう一方の曲は、コピーして取り込む
    assert_eq!(
        track_paths(&state),
        [copy
            .folder
            .join("Unknown Artist/Unknown Album/second.WAV")
            .to_str()
            .unwrap()]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ライブラリフォルダの中の曲・登録済みの曲は、コピーせずに参照する
#[test]
fn test_tracks_already_in_the_library_are_not_copied() {
    let (dir, [first, second, album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    // ライブラリフォルダの中の、まだ登録していない曲
    state
        .with_db(|db| crate::library_folder::register_folder(db, album.to_str().unwrap(), &[]))
        .unwrap();
    let inside = album.join("inside.wav");
    // 参照して登録済みの曲
    import_targets(
        &state,
        &ImportTargets::from_paths(std::slice::from_ref(&second)),
        DuplicateAction::Skip,
        &|_| {},
    )
    .unwrap();

    let report = import_copying(&state, &[first, second.clone(), inside.clone()], &[], &copy);

    assert_eq!(
        (
            report.result.imported_count,
            report.result.skipped_count,
            report.result.copied_count
        ),
        (2, 1, 1)
    );
    let mut expected = vec![
        copy.folder
            .join("Unknown Artist/Unknown Album/first.wav")
            .to_str()
            .unwrap()
            .to_string(),
        second.to_str().unwrap().to_string(),
        inside.to_str().unwrap().to_string(),
    ];
    expected.sort();
    assert_eq!(track_paths(&state), expected);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// フォルダをコピーして取り込む時は、フォルダをライブラリフォルダとして記録しない
#[test]
fn test_copying_a_folder_does_not_register_it() {
    let (dir, [_first, _second, album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);

    let report = import_copying(&state, &[], std::slice::from_ref(&album), &copy);

    assert_eq!(report.result.copied_count, 1);
    assert_eq!(
        track_paths(&state),
        [copy
            .folder
            .join("Unknown Artist/Unknown Album/inside.wav")
            .to_str()
            .unwrap()]
    );
    assert_eq!(folder_paths(&state), [copy.folder.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 音楽フォルダが見つからない時は、何も取り込まない（黙って参照に切り替えない）
#[test]
fn test_missing_music_folder_imports_nothing() {
    let (dir, [first, _second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = CopyDestination {
        folder: dir.join("Unplugged/Music"),
        template: Template::parse(crate::settings::DEFAULT_MUSIC_FOLDER_TEMPLATE).unwrap(),
    };

    let run = import_scanned(
        &state,
        &[first],
        &[],
        DuplicateAction::Skip,
        Some(&copy),
        &|_| {},
    )
    .unwrap();

    assert!(matches!(&run, ImportRun::MusicFolderMissing(path) if Path::new(path) == copy.folder));
    assert!(track_paths(&state).is_empty());
    assert!(!copy.folder.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// コピーした曲が見つからない曲と同じ曲なら、新しい曲として登録せず、その曲に結び付ける
#[test]
fn test_copied_track_relinks_a_missing_track() {
    let (dir, [first, _second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    // 外付けドライブにあった同じ曲（今は見つからない）
    let old = dir.join("Unplugged/first.wav");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::copy(&first, &old).unwrap();
    import_targets(
        &state,
        &ImportTargets::from_paths(std::slice::from_ref(&old)),
        DuplicateAction::Skip,
        &|_| {},
    )
    .unwrap();
    let id = state
        .with_db(|db| crate::repository::find_all_tracks(db))
        .unwrap()[0]
        .id
        .clone();
    std::fs::remove_file(&old).unwrap();
    state
        .with_db(|db| {
            db.execute(
                "UPDATE tracks SET missing_since = '2026-01-01T00:00:00Z'",
                [],
            )
            .map_err(|e| AppError::Database(e.to_string()))
        })
        .unwrap();

    let report = import_copying(&state, std::slice::from_ref(&first), &[], &copy);

    assert_eq!(
        (
            report.result.imported_count,
            report.result.relinked_count,
            report.result.copied_count
        ),
        (0, 1, 1)
    );
    let tracks = state
        .with_db(|db| crate::repository::find_all_tracks(db))
        .unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, id);
    assert_eq!(
        Path::new(&tracks[0].file_path),
        copy.folder.join("Unknown Artist/Unknown Album/first.wav")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 預かるフォルダの内容: 曲の数・大きさと、そのうちコピーする曲（ライブラリにある曲は除く）
#[test]
fn test_pending_summary_counts_tracks_to_copy() {
    let (dir, [first, second, album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    // 登録済みの曲（ドロップしたファイルの1つ）
    import_targets(
        &state,
        &ImportTargets::from_paths(std::slice::from_ref(&second)),
        DuplicateAction::Skip,
        &|_| {},
    )
    .unwrap();
    let folders = [ScannedImportFolder::scan(&state, &album).unwrap()];
    let size = std::fs::metadata(&first).unwrap().len() as i64;

    let summary = summarize_pending(&state, &[first, second], &folders, &copy).unwrap();

    assert_eq!(
        summary,
        PendingFolderImport {
            folders: vec![album.to_str().unwrap().to_string()],
            track_count: 3,
            total_bytes: size * 3,
            copy_count: 2,
            copy_bytes: size * 2,
            music_folder: copy.folder.to_str().unwrap().to_string(),
            music_folder_exists: true,
            free_bytes: summary.free_bytes,
            reference_blocked_by: None,
        }
    );
    assert!(summary.free_bytes.is_some_and(|free| free > 0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 中止を頼むと、次の曲の前で止まる。読んだ曲は登録し、フォルダはライブラリフォルダとして記録しない
#[test]
fn test_cancelling_a_reference_import_keeps_what_was_read_and_skips_the_folder() {
    let (dir, _) = fixture();
    let state = test_state();
    let cancel = ImportCancel::default();
    let targets = ImportTargets::from_paths(std::slice::from_ref(&dir));

    let scope = cancel.begin();
    let result = import_targets(&state, &targets, DuplicateAction::Skip, &|event| {
        // 1曲目を読み始めた時に、中止を頼む
        if event.current == 1 {
            cancel.request();
        }
    })
    .unwrap();
    drop(scope);

    assert!(result.cancelled);
    assert_eq!(result.imported_count, 1);
    assert_eq!(track_paths(&state).len(), 1);
    assert!(folder_paths(&state).is_empty());

    // 中止できる取り込みの外では、中止の印を見ない（前の中止が、次の取り込みを止めない）
    let again = import_targets(&state, &targets, DuplicateAction::Skip, &|_| {}).unwrap();
    assert!(!again.cancelled);
    assert_eq!((again.imported_count, again.skipped_count), (2, 1));
    assert_eq!(folder_paths(&state), [dir.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// コピーの途中で中止を頼むと、コピーした曲だけを登録して止まる
#[test]
fn test_cancelling_a_copy_import_keeps_the_copied_tracks() {
    let (dir, [first, second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    let cancel = ImportCancel::default();
    let folders: [ScannedImportFolder; 0] = [];

    let scope = cancel.begin();
    let ImportRun::Imported(report) = import_scanned(
        &state,
        &[first.clone(), second.clone()],
        &folders,
        DuplicateAction::Skip,
        Some(&copy),
        &|event| {
            // 1曲目をコピーし始めた時に、中止を頼む
            if event.phase == ImportPhase::Copying && event.current == 1 {
                cancel.request();
            }
        },
    )
    .unwrap() else {
        panic!("not imported");
    };
    drop(scope);

    assert!(report.result.cancelled);
    assert_eq!(
        (report.result.imported_count, report.result.copied_count),
        (1, 1)
    );
    assert_eq!(track_paths(&state).len(), 1);
    assert!(first.is_file() && second.is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// 曲を読んでいる間（コピーの前）に中止を頼むと、何もコピーしない
#[test]
fn test_cancelling_a_copy_import_while_reading_copies_nothing() {
    let (dir, [first, second, _album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    let cancel = ImportCancel::default();
    let folders: [ScannedImportFolder; 0] = [];

    let scope = cancel.begin();
    let ImportRun::Imported(report) = import_scanned(
        &state,
        &[first, second],
        &folders,
        DuplicateAction::Skip,
        Some(&copy),
        &|event| {
            if event.phase == ImportPhase::Reading && event.current == 1 {
                cancel.request();
            }
        },
    )
    .unwrap() else {
        panic!("not imported");
    };
    drop(scope);

    assert!(report.result.cancelled);
    assert_eq!(report.result.imported_count, 0);
    assert!(track_paths(&state).is_empty());
    assert_eq!(std::fs::read_dir(&copy.folder).unwrap().count(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// フォルダを、転送先デバイスとして記録する
fn register_device(state: &AppState, name: &str, folder: &Path) {
    state
        .with_db(|db| {
            crate::device::insert_device(
                db,
                &Uuid::new_v4().to_string(),
                name,
                folder.to_str().unwrap(),
            )
        })
        .unwrap();
}

/// 転送先デバイスのフォルダの中のファイル・重なるフォルダは、参照では取り込まない（何も登録しない）
#[test]
fn test_reference_import_is_refused_for_places_overlapping_a_device() {
    let (dir, [first, _second, album, _cover]) = fixture();
    let state = test_state();
    let import = |paths: &[PathBuf]| {
        import_targets(
            &state,
            &ImportTargets::from_paths(paths),
            DuplicateAction::Skip,
            &|_| {},
        )
    };

    // デバイスのフォルダそのもの・デバイスのフォルダの中のファイル
    register_device(&state, "SD", &album);
    for paths in [vec![album.clone()], vec![album.join("inside.wav")]] {
        let error = import(&paths).unwrap_err();
        assert!(matches!(&error, AppError::Validation(message) if message.contains("SD")));
    }
    // デバイスを含むフォルダ（再スキャンが、デバイス上のコピーを取り込んでしまう）
    assert!(matches!(
        import(std::slice::from_ref(&dir)),
        Err(AppError::Validation(_))
    ));
    assert!(track_paths(&state).is_empty());
    assert!(folder_paths(&state).is_empty());

    // デバイスの外のファイルは、取り込める
    assert_eq!(
        import(std::slice::from_ref(&first)).unwrap().imported_count,
        1
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// デバイスのフォルダの曲も、音楽フォルダへコピーする取り込みならできる（デバイスの上の曲は、
/// ライブラリの曲にならない）。取り込み方を選ぶ画面には、参照できない理由を渡す
#[test]
fn test_copy_import_from_a_device_copies_the_tracks() {
    let (dir, [_first, _second, album, _cover]) = fixture();
    let state = test_state();
    let copy = music_folder(&state, &dir);
    register_device(&state, "SD", &album);
    let folders = [ScannedImportFolder::scan(&state, &album).unwrap()];

    let summary = summarize_pending(&state, &[], &folders, &copy).unwrap();
    assert_eq!(summary.reference_blocked_by.as_deref(), Some("SD"));

    let report = import_copying(&state, &[], std::slice::from_ref(&album), &copy);

    assert_eq!(report.result.copied_count, 1);
    let target = copy.folder.join("Unknown Artist/Unknown Album/inside.wav");
    assert_eq!(track_paths(&state), [target.to_str().unwrap()]);
    assert!(album.join("inside.wav").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}
