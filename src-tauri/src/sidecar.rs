//! 曲のファイルの外にある、アルバムアート・歌詞のファイル（`cover.jpg`・`曲名.lrc`など）の印（ADR-192）
//!
//! オートプレイリストの「アルバムアートがある」「歌詞がある」の条件は、SQLで曲を選ぶため、あるか
//! どうかを`tracks`に持つ。ファイルに埋め込まれたもの（`embedded_art`・`embedded_lyrics`）は、タグを
//! 読む時・書く時に記録する。フォルダにあるもの（`folder_art`・`lyrics_file`）は、曲のファイルが
//! 変わらなくても増えたり消えたりするため、ここで、曲のフォルダの中身と比べて合わせる。
//!
//! - 登録した・移した曲の印は、まだ確かめていない（NULL）。取り込みなどの処理の最後に、
//!   `refresh_unchecked`で確かめる（アプリの書いた変更では、監視は再スキャンしないため。`own_writes`）
//! - 再スキャンは、そのフォルダの曲をすべて確かめ直す（`refresh`）。フォルダごとに1回だけ中身を読む
//! - 読めないフォルダ（外れたドライブなど）の曲と、見つからない曲の印は、変えない
//!
//! 「ある」の決まりは、表示（`album_art`・`lyrics`）と同じにする。

use crate::error::AppResult;
use crate::repository::{SidecarState, Sidecars};
use crate::state::AppState;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// 1つのトランザクションで書き換える曲の数
const BATCH_SIZE: usize = 500;

/// 1つのフォルダにある、アルバムアート・歌詞のファイル
struct FolderSidecars {
    /// アルバムアートとして表示できる画像があるか
    art: bool,
    /// 読める歌詞ファイルの名前（拡張子を除く）
    lyrics: HashSet<OsString>,
}

impl FolderSidecars {
    /// フォルダの中身を読む（読めなければNone）
    fn read(dir: &Path) -> Option<Self> {
        let paths = crate::file_organize::list_dir(dir).ok()?;
        Some(Self {
            art: crate::album_art::preferred_folder_image(&paths).is_some(),
            lyrics: paths
                .iter()
                .filter(|path| crate::lyrics::is_readable_lrc_file(path))
                .filter_map(|path| path.file_stem().map(OsString::from))
                .collect(),
        })
    }

    /// このフォルダにある曲の印
    fn of(&self, track: &SidecarState) -> Sidecars {
        Sidecars {
            folder_art: self.art,
            // CUEシートの曲には、歌詞を読まない（曲ごとの歌詞のファイルがない。ADR-123）
            lyrics_file: !track.is_cue
                && Path::new(&track.audio_path)
                    .file_stem()
                    .is_some_and(|stem| self.lyrics.contains(stem)),
        }
    }
}

/// 条件（`applies`）に合う曲の印を、フォルダの中身と比べて、違う分だけ書き換える
///
/// @returns 印を書き換えた曲の数
pub fn refresh(state: &AppState, applies: impl Fn(&SidecarState) -> bool) -> AppResult<usize> {
    let mut tracks = state.with_db(|db| crate::repository::find_sidecar_states(db))?;
    tracks.retain(applies);
    check(state, tracks)
}

/// まだ確かめていない曲（登録した・移した曲）と、同じフォルダのほかの曲の印を記録する
///
/// 同じフォルダのほかの曲も見るのは、曲と一緒に、フォルダの画像を移す・コピーすることがあるため。
/// 取り込みなどの本体は済んでいるため、失敗してもログに残すだけにする（次の再スキャンで確かめる）。
pub fn refresh_unchecked(state: &AppState) {
    let refreshed = state
        .with_db(|db| crate::repository::find_sidecar_states(db))
        .and_then(|mut tracks| {
            let folders: HashSet<PathBuf> = tracks
                .iter()
                .filter(|track| track.recorded.is_none())
                .filter_map(|track| folder_of(track).map(Path::to_path_buf))
                .collect();
            tracks.retain(|track| folder_of(track).is_some_and(|dir| folders.contains(dir)));
            check(state, tracks)
        });
    if let Err(e) = refreshed {
        log::warn!("Failed to check folder images and lyrics files: {}", e);
    }
}

/// 曲の音声ファイルのあるフォルダ
fn folder_of(track: &SidecarState) -> Option<&Path> {
    Path::new(&track.audio_path).parent()
}

/// 曲の印を、フォルダの中身と比べて、違う分だけ書き換える（フォルダを読む間は、DBのロックを持たない）
fn check(state: &AppState, tracks: Vec<SidecarState>) -> AppResult<usize> {
    let mut folders: HashMap<PathBuf, Option<FolderSidecars>> = HashMap::new();
    let mut changed: Vec<(String, Sidecars)> = Vec::new();
    for track in tracks {
        let Some(dir) = folder_of(&track) else {
            continue;
        };
        if !folders.contains_key(dir) {
            folders.insert(dir.to_path_buf(), FolderSidecars::read(dir));
        }
        let Some(Some(folder)) = folders.get(dir) else {
            continue;
        };
        let found = folder.of(&track);
        if track.recorded != Some(found) {
            changed.push((track.id, found));
        }
    }
    for chunk in changed.chunks(BATCH_SIZE) {
        state.with_transaction(|tx| {
            chunk.iter().try_for_each(|(track_id, sidecars)| {
                crate::repository::set_track_sidecars(tx, track_id, *sidecars)
            })
        })?;
    }
    Ok(changed.len())
}

/// アルバムアート・歌詞のファイルの名前か（ライブラリフォルダの監視で、再スキャンするかを決める）
pub fn is_sidecar_name(path: &Path) -> bool {
    crate::album_art::is_folder_image(path) || crate::lyrics::is_lrc_name(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::test_images;
    use crate::models::{Track, TrackCue};
    use crate::test_support::{TempDir, insert_track, track};
    use std::fs;

    fn state_with(tracks: &[Track]) -> AppState {
        let state = AppState::new(crate::db::open_in_memory());
        state
            .with_db(|db| {
                tracks.iter().for_each(|track| insert_track(db, track));
                Ok(())
            })
            .unwrap();
        state
    }

    /// 曲の印（`id`の順）
    fn recorded(state: &AppState) -> Vec<(String, Option<(bool, bool)>)> {
        let mut tracks: Vec<_> = state
            .with_db(|db| crate::repository::find_sidecar_states(db))
            .unwrap()
            .into_iter()
            .map(|track| {
                let recorded = track
                    .recorded
                    .map(|sidecars| (sidecars.folder_art, sidecars.lyrics_file));
                (track.id, recorded)
            })
            .collect();
        tracks.sort();
        tracks
    }

    /// 登録した曲は、確かめるまで印がなく、確かめると、フォルダの画像・同じ名前の歌詞ファイルの有無になる
    #[test]
    fn test_refresh_records_images_and_lyrics_next_to_tracks() {
        let dir = TempDir::new();
        let with_art = dir.path().join("with-art");
        let plain = dir.path().join("plain");
        fs::create_dir_all(&with_art).unwrap();
        fs::create_dir_all(&plain).unwrap();
        fs::write(with_art.join("Cover.JPG"), test_images::jpeg(4, 4)).unwrap();
        fs::write(with_art.join("a.LRC"), "[00:01.00]歌詞").unwrap();
        // 中身が画像ではない・空の歌詞ファイル・ほかの曲の歌詞ファイルは、数えない
        fs::write(plain.join("cover.png"), "not an image").unwrap();
        fs::write(plain.join("c.lrc"), "").unwrap();
        fs::write(plain.join("other.lrc"), "歌詞").unwrap();

        let state = state_with(&[
            track("a", with_art.join("a.mp3")),
            track("b", with_art.join("b.mp3")),
            track("c", plain.join("c.mp3")),
        ]);
        let id = |id: &str, recorded| (id.to_string(), recorded);
        assert_eq!(
            recorded(&state),
            [id("a", None), id("b", None), id("c", None)]
        );

        refresh_unchecked(&state);
        let expected = [
            id("a", Some((true, true))),
            id("b", Some((true, false))),
            id("c", Some((false, false))),
        ];
        assert_eq!(recorded(&state), expected);
        // 変わっていなければ、書き換えない
        assert_eq!(refresh(&state, |_| true).unwrap(), 0);

        // 後から消した・足したファイルは、確かめ直すと反映される（確かめた曲だけのフォルダは
        // `refresh_unchecked`では見ない）
        fs::remove_file(with_art.join("Cover.JPG")).unwrap();
        fs::write(plain.join("c.lrc"), "歌詞").unwrap();
        refresh_unchecked(&state);
        assert_eq!(recorded(&state), expected);
        assert_eq!(refresh(&state, |track| track.id != "b").unwrap(), 2);
        assert_eq!(
            recorded(&state),
            [
                id("a", Some((false, true))),
                id("b", Some((true, false))),
                id("c", Some((false, true))),
            ]
        );
    }

    /// 曲を足したフォルダは、前からある曲の印も確かめ直す（画像が、足した曲と一緒に来ることがある）
    #[test]
    fn test_refresh_unchecked_covers_other_tracks_in_the_same_folder() {
        let dir = TempDir::new();
        let state = state_with(&[track("old", dir.path().join("old.mp3"))]);
        refresh_unchecked(&state);
        assert_eq!(
            recorded(&state),
            [("old".to_string(), Some((false, false)))]
        );

        fs::write(dir.path().join("cover.jpg"), test_images::jpeg(4, 4)).unwrap();
        state
            .with_db(|db| {
                insert_track(db, &track("new", dir.path().join("new.mp3")));
                Ok(())
            })
            .unwrap();
        refresh_unchecked(&state);
        assert_eq!(
            recorded(&state),
            [
                ("new".to_string(), Some((true, false))),
                ("old".to_string(), Some((true, false))),
            ]
        );
    }

    /// 読めないフォルダの曲・見つからない曲の印は変えず、CUEシートの曲は、音声ファイルのフォルダの画像だけを見る
    #[test]
    fn test_refresh_skips_unreadable_folders_and_reads_cue_sources() {
        let dir = TempDir::new();
        let audio = dir.path().join("audio");
        fs::create_dir_all(&audio).unwrap();
        fs::write(audio.join("folder.png"), test_images::png(4, 4)).unwrap();
        fs::write(audio.join("album.lrc"), "歌詞").unwrap();

        let state = state_with(&[
            Track {
                cue: Some(TrackCue {
                    source: audio.join("album.flac").to_string_lossy().into_owned(),
                    start: 0,
                    end: None,
                }),
                ..track("cue", dir.path().join("album.cue#01"))
            },
            track("gone", dir.path().join("gone/a.mp3")),
            track("missing", audio.join("missing.mp3")),
        ]);
        state
            .with_db(|db| crate::repository::mark_track_missing(db, "missing", "2026-12-28"))
            .unwrap();

        assert_eq!(refresh(&state, |_| true).unwrap(), 1);
        assert_eq!(
            recorded(&state),
            [
                ("cue".to_string(), Some((true, false))),
                ("gone".to_string(), None),
            ]
        );
    }

    #[test]
    fn test_sidecar_names() {
        for name in ["cover.jpg", "Folder.PNG", "曲.lrc", "曲.LRC"] {
            assert!(is_sidecar_name(Path::new(name)), "{name}");
        }
        for name in ["photo.jpg", "cover.gif", "曲.mp3", "曲.txt", "lrc"] {
            assert!(!is_sidecar_name(Path::new(name)), "{name}");
        }
    }
}
