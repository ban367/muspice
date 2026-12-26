use super::*;
use crate::media_controls::NowPlayingUpdate;
use crate::smart_playlist::{MatchMode, SmartRules};

fn track() -> Track {
    Track {
        file_name: "song.flac".to_string(),
        title: Some("Song".to_string()),
        artist: Some("Artist".to_string()),
        duration: Some(200),
        ..crate::test_support::track("t1", "/music/song.flac")
    }
}

fn update(playing: bool, position: f64) -> NowPlayingUpdate {
    NowPlayingUpdate {
        track_id: "t1".to_string(),
        playing,
        position,
        duration: None,
        speed: 2.0,
    }
}

fn playing(scripting: &Scripting, playing: bool, position: f64) {
    let track = track();
    let now_playing = NowPlaying::new(&update(playing, position), &track);
    scripting.set_now_playing(Some((&track, now_playing)));
}

/// フロントエンドの準備ができるまでの操作は、届いた順に預かって渡す（アプリが起動していない時の
/// スクリプトの命令を、取りこぼさない）
#[test]
fn test_holds_controls_until_the_frontend_is_ready() {
    let scripting = Scripting::new(1.0);
    assert_eq!(scripting.hold_until_ready(PlaybackControl::Play), None);
    assert_eq!(
        scripting.hold_until_ready(scripting.change_volume(30)),
        None
    );

    assert_eq!(
        scripting.take_pending(),
        [
            PlaybackControl::Play,
            PlaybackControl::SetVolume { percent: 30 }
        ]
    );
    // 準備ができた後は、預からずに送る
    assert_eq!(
        scripting.hold_until_ready(PlaybackControl::Next),
        Some(PlaybackControl::Next)
    );
    assert_eq!(scripting.take_pending(), []);
}

#[test]
fn test_limits_the_number_of_held_controls() {
    let scripting = Scripting::new(1.0);
    for _ in 0..MAX_PENDING + 5 {
        scripting.hold_until_ready(PlaybackControl::Next);
    }
    assert_eq!(scripting.take_pending().len(), MAX_PENDING);
}

#[test]
fn test_volume_follows_the_script_and_the_frontend() {
    let scripting = Scripting::new(0.35);
    assert_eq!(scripting.volume(), 35);
    // 復元する前の音量は、使わない
    scripting.set_volume(1.0);
    assert_eq!(scripting.volume(), 35);

    scripting.take_pending();
    scripting.set_volume(0.8);
    assert_eq!(scripting.volume(), 80);

    // 範囲の外の値は、0か100にする。フロントエンドの反映を待たずに、変えた後の値を返す
    assert_eq!(
        scripting.change_volume(150),
        PlaybackControl::SetVolume { percent: 100 }
    );
    assert_eq!(scripting.volume(), 100);
    assert_eq!(
        scripting.change_volume(-1),
        PlaybackControl::SetVolume { percent: 0 }
    );
    assert_eq!(scripting.volume(), 0);
}

#[test]
fn test_answers_the_current_track_and_state() {
    let scripting = Scripting::new(1.0);
    assert_eq!(scripting.player_state(), PlayerState::Stopped);
    assert_eq!(scripting.player_position(), None);
    assert_eq!(scripting.current_track(), None);

    playing(&scripting, false, 12.5);
    assert_eq!(scripting.player_state(), PlayerState::Paused);
    assert_eq!(scripting.player_position(), Some(12.5));
    assert_eq!(
        scripting.current_track(),
        Some(ScriptTrack {
            id: "t1".to_string(),
            name: "Song".to_string(),
            artist: "Artist".to_string(),
            // ない値は、空の文字列
            album_artist: String::new(),
            album: String::new(),
            duration: Some(200.0),
        })
    );

    playing(&scripting, true, 0.0);
    assert_eq!(scripting.player_state(), PlayerState::Playing);

    scripting.set_now_playing(None);
    assert_eq!(scripting.player_state(), PlayerState::Stopped);
}

/// 再生中の位置は、伝えられた時点から、再生速度で進む（曲の長さを超えない）
#[test]
fn test_position_advances_while_playing() {
    let scripting = Scripting::new(1.0);
    let after = |seconds| {
        let inner = scripting.lock();
        inner
            .current
            .as_ref()
            .unwrap()
            .position_after(Duration::from_secs(seconds))
    };

    playing(&scripting, true, 10.0);
    assert_eq!(after(5), 20.0);
    assert_eq!(after(500), 200.0);

    playing(&scripting, false, 10.0);
    assert_eq!(after(5), 10.0);
}

#[test]
fn test_finds_a_playlist_by_name() {
    let conn = crate::db::open_in_memory();
    let playlist = |name: &str| {
        crate::playlist::create_playlist(&conn, name)
            .map(|playlist| PlaybackControl::PlayPlaylist {
                playlist_id: playlist.id,
            })
            .unwrap()
    };
    let smart = |name: &str| {
        let rules = SmartRules {
            match_mode: MatchMode::All,
            rules: Vec::new(),
            ..SmartRules::unreadable()
        };
        crate::smart_playlist::create_smart_playlist(&conn, name, &rules)
            .map(|smart| PlaybackControl::PlaySmartPlaylist {
                smart_playlist_id: smart.id,
            })
            .unwrap()
    };
    let find = |name: &str| find_playlist(&conn, name).unwrap();

    let drive = playlist("Drive");
    let shared = playlist("Mix");
    let smart_mix = smart("Mix");
    let lower_mix = smart("mix");
    let morning = smart("モーニング");

    assert_eq!(find("Drive"), Some(drive.clone()));
    assert_eq!(find("モーニング"), Some(morning.clone()));
    // 同じ名前なら、プレイリストを先にする
    assert_eq!(find("Mix"), Some(shared));
    assert_ne!(find("Mix"), Some(smart_mix));
    // 大文字・小文字まで同じものを、先に選ぶ
    assert_eq!(find("mix"), Some(lower_mix));
    // 大文字・小文字と、文字の合成（NFD）の違いは無視する
    assert_eq!(find("DRIVE"), Some(drive));
    assert_eq!(find("モーニンク\u{3099}"), Some(morning));
    assert_eq!(find("Driv"), None);
}

#[test]
fn test_errors_are_shown_in_the_language_of_the_app() {
    let error = ScriptError::PlaylistNotFound("Drive".to_string());
    assert_eq!(error.number(), -1728);
    assert_eq!(
        error.message(Language::Ja),
        "プレイリスト「Drive」が見つかりません"
    );
    assert_eq!(
        error.message(Language::En),
        "The playlist “Drive” was not found"
    );
}
