//! AppleScriptからの操作: OSとのやり取り（Cocoa Scripting）
//!
//! OSは、辞書（`scripting/Muspice.sdef`）を読んで、スクリプトの命令と項目を次へ渡してくる（どれも
//! メインスレッドで呼ばれる）。
//!
//! - 命令（`play`など）: `MuspiceScriptCommand`（`NSScriptCommand`のサブクラス）。命令は、
//!   辞書のコードで見分ける
//! - アプリの項目（`player state`など）: `NSApplication`に足したメソッド（Objective-Cの公開のAPI
//!   `class_addMethod`。Dockのメニューと同じ方法。ADR-182）
//! - `current track`: `MuspiceScriptTrack`

use super::{PlayerState, ScriptError, ScriptTrack, Scripting, find_playlist, send};
use crate::error::AppResult;
use crate::events::PlaybackControl;
use crate::state::AppState;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, NSObject, Sel};
use objc2::{AnyThread, ClassType, DefinedClass, Message, define_class, ffi, msg_send, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSNumber, NSPropertySpecifier, NSScriptClassDescription, NSScriptCommand,
    NSScriptObjectSpecifier, NSString,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

/// 命令を受け取った時に使うアプリ（起動の準備が済むまでは、値がない）
static APP: OnceLock<AppHandle> = OnceLock::new();

/// 辞書の`current track`のキー（`NSApplication`に足すメソッドの名前）
const CURRENT_TRACK_KEY: &str = "muspiceCurrentTrack";

thread_local! {
    /// 結果を待っている命令（メインスレッドだけで使う）
    static SUSPENDED: RefCell<HashMap<u64, Retained<ScriptCommand>>> = RefCell::new(HashMap::new());
    /// 次に待つ命令の番号
    static NEXT_SUSPENDED: Cell<u64> = const { Cell::new(0) };
}

/// 4文字のコード（辞書の`code`）の値
const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

/// 命令
#[derive(Debug, PartialEq)]
enum Command {
    /// 再生の操作を送る
    Control(PlaybackControl),
    /// 名前で指定したプレイリストを再生する
    PlayPlaylist,
}

impl Command {
    /// 辞書のコード（8文字のうち、後ろの4文字）から求める
    fn from_code(event_code: u32) -> Option<Self> {
        const PLAY: u32 = code(b"Play");
        const PAUSE: u32 = code(b"Paus");
        const PLAY_PAUSE: u32 = code(b"PlPs");
        const NEXT: u32 = code(b"Next");
        const PREVIOUS: u32 = code(b"Prev");
        const PLAY_PLAYLIST: u32 = code(b"PlPl");
        Some(match event_code {
            PLAY => Self::Control(PlaybackControl::Play),
            PAUSE => Self::Control(PlaybackControl::Pause),
            PLAY_PAUSE => Self::Control(PlaybackControl::Toggle),
            NEXT => Self::Control(PlaybackControl::Next),
            PREVIOUS => Self::Control(PlaybackControl::Previous),
            PLAY_PLAYLIST => Self::PlayPlaylist,
            _ => return None,
        })
    }
}

/// `player state`の値のコード
fn state_code(state: PlayerState) -> u32 {
    match state {
        PlayerState::Stopped => code(b"kPSS"),
        PlayerState::Playing => code(b"kPSP"),
        PlayerState::Paused => code(b"kPSp"),
    }
}

define_class!(
    // SAFETY:
    // - `NSScriptCommand`のサブクラスは、`performDefaultImplementation`だけを上書きする
    // - `ScriptCommand`は、`Drop`を実装しない
    #[unsafe(super(NSScriptCommand))]
    #[name = "MuspiceScriptCommand"]
    struct ScriptCommand;

    impl ScriptCommand {
        /// 命令を行う（どの命令も、値を返さない）
        #[unsafe(method_id(performDefaultImplementation))]
        fn perform(&self) -> Option<Retained<AnyObject>> {
            self.run();
            None
        }
    }
);

impl ScriptCommand {
    fn run(&self) {
        let Some(app) = ready_app() else {
            self.fail(&ScriptError::Unavailable);
            return;
        };
        match Command::from_code(self.commandDescription().appleEventCode()) {
            Some(Command::Control(control)) => send(app, control),
            Some(Command::PlayPlaylist) => self.play_playlist(app),
            None => log::warn!("Unknown script command"),
        }
    }

    /// スクリプトへエラーを返す
    fn fail(&self, error: &ScriptError) {
        let language = APP
            .get()
            .map(crate::menu::current_language)
            .unwrap_or_default();
        self.setScriptErrorNumber(error.number());
        self.setScriptErrorString(Some(&NSString::from_str(&error.message(language))));
    }

    /// 名前で指定したプレイリストを再生する
    ///
    /// プレイリストはDBで探す。ほかの処理がDBを使っている間に、画面（メインスレッド）を止めないよう、
    /// 別のスレッドで探し、その間は命令の結果を待たせる。
    fn play_playlist(&self, app: &AppHandle) {
        let name = self
            .directParameter()
            .and_then(|parameter| parameter.downcast::<NSString>().ok())
            .map(|name| name.to_string());
        let Some(name) = name else {
            self.fail(&ScriptError::PlaylistNameMissing);
            return;
        };

        self.suspendExecution();
        let id = NEXT_SUSPENDED.get();
        NEXT_SUSPENDED.set(id.wrapping_add(1));
        SUSPENDED.with_borrow_mut(|suspended| suspended.insert(id, self.retain()));

        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let found = app
                .state::<AppState>()
                .with_db(|db| find_playlist(db, &name));
            let handle = app.clone();
            if let Err(e) = app.run_on_main_thread(move || resume(&handle, id, name, found)) {
                log::error!("Failed to answer a script command: {}", e);
            }
        });
    }
}

/// 待たせていた命令の結果を返す（メインスレッドで呼ぶ）
fn resume(app: &AppHandle, id: u64, name: String, found: AppResult<Option<PlaybackControl>>) {
    let Some(command) = SUSPENDED.with_borrow_mut(|suspended| suspended.remove(&id)) else {
        return;
    };
    match found {
        Ok(Some(control)) => send(app, control),
        Ok(None) => command.fail(&ScriptError::PlaylistNotFound(name)),
        Err(e) => {
            log::error!("Failed to find a playlist for a script: {}", e);
            command.fail(&ScriptError::Unavailable);
        }
    }
    // SAFETY: どの命令も、値を返さない（辞書に結果の型がない）
    unsafe { command.resumeExecutionWithResult(None) };
}

define_class!(
    // SAFETY:
    // - `NSObject`は、継承に条件がない
    // - `ScriptTrackObject`は、`Drop`を実装しない
    #[unsafe(super(NSObject))]
    #[name = "MuspiceScriptTrack"]
    #[ivars = ScriptTrack]
    struct ScriptTrackObject;

    // 辞書の`track`の項目（`cocoa`のキーと同じ名前）
    impl ScriptTrackObject {
        #[unsafe(method_id(trackID))]
        fn track_id(&self) -> Retained<NSString> {
            NSString::from_str(&self.ivars().id)
        }

        #[unsafe(method_id(name))]
        fn name(&self) -> Retained<NSString> {
            NSString::from_str(&self.ivars().name)
        }

        #[unsafe(method_id(artist))]
        fn artist(&self) -> Retained<NSString> {
            NSString::from_str(&self.ivars().artist)
        }

        #[unsafe(method_id(albumArtist))]
        fn album_artist(&self) -> Retained<NSString> {
            NSString::from_str(&self.ivars().album_artist)
        }

        #[unsafe(method_id(album))]
        fn album(&self) -> Retained<NSString> {
            NSString::from_str(&self.ivars().album)
        }

        #[unsafe(method_id(duration))]
        fn duration(&self) -> Option<Retained<NSNumber>> {
            self.ivars().duration.map(NSNumber::new_f64)
        }

        /// `get current track`の結果として、スクリプトへ渡す指し方（「アプリの`current track`」）
        #[unsafe(method_id(objectSpecifier))]
        fn object_specifier(&self) -> Option<Retained<NSScriptObjectSpecifier>> {
            current_track_specifier()
        }
    }
);

/// アプリの`current track`を指すもの
fn current_track_specifier() -> Option<Retained<NSScriptObjectSpecifier>> {
    // SAFETY: 登録済みのクラスを渡す
    let application =
        unsafe { NSScriptClassDescription::classDescriptionForClass(NSApplication::class()) }?;
    let specifier = NSPropertySpecifier::initWithContainerClassDescription_containerSpecifier_key(
        NSPropertySpecifier::alloc(),
        &application,
        None,
        &NSString::from_str(CURRENT_TRACK_KEY),
    );
    Some(Retained::into_super(specifier))
}

impl ScriptTrackObject {
    fn new(track: ScriptTrack) -> Retained<Self> {
        let this = Self::alloc().set_ivars(track);
        // SAFETY: `NSObject`の`init`を呼ぶだけ（引数はない）
        unsafe { msg_send![super(this), init] }
    }
}

/// 起動の準備が済んでいれば、アプリを返す
fn ready_app() -> Option<&'static AppHandle> {
    APP.get()
}

/// スクリプトとのやり取りの状態を読む（起動の準備が済んでいなければ`None`）
fn read<T>(get: impl FnOnce(&Scripting) -> T) -> Option<T> {
    Some(get(&ready_app()?.state::<Scripting>()))
}

type Getter = unsafe extern "C-unwind" fn(&AnyObject, Sel) -> *mut AnyObject;
type Setter = unsafe extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject);

/// 項目の値として返す（`None`は、スクリプトでは`missing value`になる）
fn answer(value: Option<Retained<impl Message>>) -> *mut AnyObject {
    value.map_or(ptr::null_mut(), |value| {
        Retained::autorelease_return(value).cast()
    })
}

/// `player state`
unsafe extern "C-unwind" fn player_state(_app: &AnyObject, _command: Sel) -> *mut AnyObject {
    let state = read(Scripting::player_state).unwrap_or(PlayerState::Stopped);
    answer(Some(NSNumber::new_u32(state_code(state))))
}

/// `player position`
unsafe extern "C-unwind" fn player_position(_app: &AnyObject, _command: Sel) -> *mut AnyObject {
    let position = read(Scripting::player_position).flatten();
    answer(position.map(NSNumber::new_f64))
}

/// `sound volume`
unsafe extern "C-unwind" fn sound_volume(_app: &AnyObject, _command: Sel) -> *mut AnyObject {
    answer(read(Scripting::volume).map(NSNumber::new_u8))
}

/// `set sound volume to`
unsafe extern "C-unwind" fn set_sound_volume(
    _app: &AnyObject,
    _command: Sel,
    value: *mut AnyObject,
) {
    // SAFETY: OSが渡す値（辞書の型に直した`NSNumber`か、nil）で、この呼び出しの間は解放されない
    let percent = unsafe { value.as_ref() }
        .and_then(|value| value.downcast_ref::<NSNumber>())
        .map(NSNumber::as_i64);
    if let (Some(percent), Some(app)) = (percent, ready_app()) {
        let control = app.state::<Scripting>().change_volume(percent);
        send(app, control);
    }
}

/// `current track`
unsafe extern "C-unwind" fn current_track(_app: &AnyObject, _command: Sel) -> *mut AnyObject {
    let track = read(Scripting::current_track).flatten();
    answer(track.map(ScriptTrackObject::new))
}

/// OSが辞書を読む前に、命令と曲のクラスを登録し、アプリの項目を足す（起動の始めに1回呼ぶ）
pub fn register() {
    // クラスは、最初に使った時に登録される
    let _ = ScriptCommand::class();
    let _ = ScriptTrackObject::class();

    let class = NSApplication::class();
    let getters: [(Sel, Getter); 4] = [
        (sel!(muspicePlayerState), player_state),
        (sel!(muspicePlayerPosition), player_position),
        (sel!(muspiceSoundVolume), sound_volume),
        (sel!(muspiceCurrentTrack), current_track),
    ];
    for (name, getter) in getters {
        // SAFETY: 関数のポインターどうしの変換。OSは、下で渡す型（引数なし、戻り値がオブジェクト）で呼ぶ
        let method = unsafe { std::mem::transmute::<Getter, Imp>(getter) };
        add_method(class, name, method, c"@@:");
    }
    // SAFETY: 関数のポインターどうしの変換。OSは、下で渡す型（引数がオブジェクト1つ、戻り値なし）で呼ぶ
    let setter = unsafe { std::mem::transmute::<Setter, Imp>(set_sound_volume) };
    add_method(class, sel!(setMuspiceSoundVolume:), setter, c"v@:@");
}

fn add_method(class: &AnyClass, name: Sel, method: Imp, types: &CStr) {
    // SAFETY: 登録済みのクラスと、`method`の型に合う静的な文字列を渡す。`class_addMethod`は、
    // すでにあるメソッドを置き換えない（名前に`muspice`を付けているため、OSのものとは重ならない）
    unsafe {
        ffi::class_addMethod(
            ptr::from_ref(class).cast_mut(),
            name,
            method,
            types.as_ptr(),
        );
    }
}

/// スクリプトの命令を受け付け始める（起動の準備が済んだ時に、1回呼ぶ）
pub fn install(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        log::warn!("Scripting is already installed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DICTIONARY: &str = include_str!("../../scripting/Muspice.sdef");

    /// 辞書の要素（`<名前 `で始まる開始タグ）の、属性の値
    fn attributes(element: &str, attribute: &str) -> Vec<String> {
        DICTIONARY
            .split(&format!("<{element} "))
            .skip(1)
            .filter_map(|rest| {
                let tag = &rest[..rest.find('>')?];
                let value = tag.split_once(&format!("{attribute}=\""))?.1;
                Some(value[..value.find('"')?].to_string())
            })
            .collect()
    }

    fn four(text: &str) -> u32 {
        code(text.as_bytes().try_into().unwrap())
    }

    /// 辞書の命令のコードが、すべて命令に対応する
    #[test]
    fn test_every_command_in_the_dictionary_is_handled() {
        let commands: Vec<_> = attributes("command", "name")
            .into_iter()
            .zip(attributes("command", "code"))
            .map(|(name, code)| {
                let (class, event) = code.split_at(4);
                assert_eq!(class, "Musp");
                (name, Command::from_code(four(event)).unwrap())
            })
            .collect();

        assert_eq!(
            commands,
            [
                ("play", Command::Control(PlaybackControl::Play)),
                ("pause", Command::Control(PlaybackControl::Pause)),
                ("playpause", Command::Control(PlaybackControl::Toggle)),
                ("next track", Command::Control(PlaybackControl::Next)),
                (
                    "previous track",
                    Command::Control(PlaybackControl::Previous)
                ),
                ("play playlist", Command::PlayPlaylist),
            ]
            .map(|(name, command)| (name.to_string(), command))
        );
        assert_eq!(Command::from_code(code(b"none")), None);
    }

    /// 辞書の`player state`の値が、返すコードと同じ
    #[test]
    fn test_player_states_match_the_dictionary() {
        let states: Vec<_> = attributes("enumerator", "name")
            .into_iter()
            .zip(attributes("enumerator", "code"))
            .map(|(name, code)| (name, four(&code)))
            .collect();

        assert_eq!(
            states,
            [
                ("stopped", PlayerState::Stopped),
                ("playing", PlayerState::Playing),
                ("paused", PlayerState::Paused),
            ]
            .map(|(name, state)| (name.to_string(), state_code(state)))
        );
    }

    /// 辞書のクラスと項目のキーが、登録したクラスとメソッドにある
    #[test]
    fn test_every_property_in_the_dictionary_is_implemented() {
        register();

        for name in attributes("cocoa", "class") {
            let name = std::ffi::CString::new(name).unwrap();
            assert!(AnyClass::get(&name).is_some(), "{name:?} is not registered");
        }
        for key in attributes("cocoa", "key") {
            let method = Sel::register(&std::ffi::CString::new(key.clone()).unwrap());
            let class = if key.starts_with("muspice") || key == "isActive" {
                NSApplication::class()
            } else {
                ScriptTrackObject::class()
            };
            assert!(
                class.instance_method(method).is_some(),
                "{key} is not implemented"
            );
        }
        assert!(
            NSApplication::class()
                .instance_method(sel!(setMuspiceSoundVolume:))
                .is_some()
        );
        assert!(attributes("cocoa", "key").contains(&CURRENT_TRACK_KEY.to_string()));
    }

    /// 辞書のキーで曲の項目を読む（OSと同じく、メソッドを名前で呼ぶ）
    macro_rules! text {
        ($track:expr, $key:ident) => {{
            // SAFETY: 引数がなく、文字列を返すメソッド
            let value: Retained<NSString> = unsafe { msg_send![&*$track, $key] };
            value.to_string()
        }};
    }

    fn duration(track: &ScriptTrackObject) -> Option<f64> {
        // SAFETY: 引数がなく、数値かnilを返すメソッド
        let value: Option<Retained<NSNumber>> = unsafe { msg_send![track, duration] };
        value.map(|value| value.as_f64())
    }

    /// `current track`の項目は、曲の情報を返す（分からない長さは値なし）
    #[test]
    fn test_track_object_answers_the_track() {
        let track = ScriptTrackObject::new(ScriptTrack {
            id: "t1".to_string(),
            name: "曲".to_string(),
            artist: String::new(),
            album_artist: "Various".to_string(),
            album: "Album".to_string(),
            duration: Some(12.5),
        });
        assert_eq!(text!(track, trackID), "t1");
        assert_eq!(text!(track, name), "曲");
        assert_eq!(text!(track, artist), "");
        assert_eq!(text!(track, albumArtist), "Various");
        assert_eq!(text!(track, album), "Album");
        assert_eq!(duration(&track), Some(12.5));

        let unknown = ScriptTrackObject::new(ScriptTrack {
            duration: None,
            ..track.ivars().clone()
        });
        assert_eq!(duration(&unknown), None);
    }
}
