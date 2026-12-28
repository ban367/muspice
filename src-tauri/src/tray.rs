//! メニューバー（トレイ）への常駐
//!
//! 設定「メニューバーに常駐する」がオンの間、メニューバーにアイコンを出し、メインウィンドウを
//! 閉じてもアプリを終了しない（ウィンドウを隠すだけにして、再生を続ける）。アイコンのメニューから、
//! 再生中の曲の確認・再生の操作・お気に入りの切り替え・ウィンドウの表示・終了ができる。
//!
//! 再生中の曲と再生の操作の文言は、Dockのアイコンのメニュー（`dock_menu`。macOSだけ）と共有する。
//!
//! 再生キューと再生の制御はフロントエンドが持つため、再生の操作は`PlaybackControl`イベントで
//! フロントエンドへ送る（メニューバーの「再生」メニューと同じ）。ウィンドウを隠している間も、
//! WebViewは動き続ける（`tauri.conf.json`の`backgroundThrottling`を無効にしている）。

use crate::events::PlaybackControl;
use crate::settings::{Language, SettingsState};
use crate::state::AppState;
use std::sync::{Mutex, MutexGuard};
use tauri::image::Image;
use tauri::menu::{
    CheckMenuItem, CheckMenuItemBuilder, Menu, MenuBuilder, MenuItem, MenuItemBuilder,
};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

/// メインウィンドウのラベル
pub const MAIN_WINDOW: &str = "main";

/// トレイのアイコンのID
const TRAY_ID: &str = "main";

/// メニューの項目のID（`lib.rs`の`on_menu_event`から`handle_menu_event`へ渡る）
const ITEM_TOGGLE: &str = "tray_toggle";
const ITEM_NEXT: &str = "tray_next";
const ITEM_PREVIOUS: &str = "tray_previous";
const ITEM_FAVORITE: &str = "tray_favorite";
const ITEM_SHOW: &str = "tray_show";
const ITEM_QUIT: &str = "tray_quit";

/// メニューに出す曲名の長さの上限（文字数。長い曲名でメニューが広がりすぎないようにする）
const MAX_TITLE_CHARS: usize = 60;

/// メニューに出す、再生中の曲
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayNowPlaying {
    pub track_id: String,
    pub title: String,
    pub artist: Option<String>,
    pub playing: bool,
    /// お気に入りか
    pub favorite: bool,
}

/// メニューの文言
struct TrayLabels {
    not_playing: &'static str,
    play: &'static str,
    pause: &'static str,
    next: &'static str,
    previous: &'static str,
    favorite: &'static str,
    show: &'static str,
    quit: &'static str,
}

impl TrayLabels {
    fn for_language(language: Language) -> Self {
        match language {
            Language::Ja => Self {
                not_playing: "再生していません",
                play: "再生",
                pause: "一時停止",
                next: "次の曲",
                previous: "前の曲",
                favorite: "お気に入り",
                show: "ウィンドウを表示",
                quit: "Muspice を終了",
            },
            Language::En => Self {
                not_playing: "Not Playing",
                play: "Play",
                pause: "Pause",
                next: "Next Track",
                previous: "Previous Track",
                favorite: "Favorite",
                show: "Show Window",
                quit: "Quit Muspice",
            },
        }
    }
}

/// 再生中の曲と、再生の操作の項目の文言（Dockのアイコンのメニューと共有する）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackItemTexts {
    /// 再生中の曲（表示だけの項目）
    pub now_playing: String,
    pub toggle: &'static str,
    pub next: &'static str,
    pub previous: &'static str,
}

impl PlaybackItemTexts {
    fn new(now_playing: Option<&TrayNowPlaying>, labels: &TrayLabels) -> Self {
        Self {
            now_playing: now_playing_text(now_playing, labels),
            toggle: toggle_text(now_playing, labels),
            next: labels.next,
            previous: labels.previous,
        }
    }
}

/// 今の再生中の曲と言語での、再生中の曲と再生の操作の項目の文言
#[cfg(target_os = "macos")]
pub fn playback_item_texts<R: Runtime>(app: &AppHandle<R>) -> PlaybackItemTexts {
    let now_playing = app.state::<TrayState<R>>().lock_now_playing().clone();
    let labels = TrayLabels::for_language(crate::menu::current_language(app));
    PlaybackItemTexts::new(now_playing.as_ref(), &labels)
}

/// 曲に合わせて、後から変えるメニューの項目
struct TrackItems<R: Runtime> {
    now_playing: MenuItem<R>,
    toggle: MenuItem<R>,
    favorite: CheckMenuItem<R>,
}

impl<R: Runtime> TrackItems<R> {
    /// 再生中の曲に合わせる（メインスレッドで呼ぶ）
    fn update(&self, now_playing: Option<&TrayNowPlaying>, labels: &TrayLabels) {
        let texts = PlaybackItemTexts::new(now_playing, labels);
        let _ = self.now_playing.set_text(texts.now_playing);
        let _ = self.toggle.set_text(texts.toggle);
        let _ = self.favorite.set_enabled(now_playing.is_some());
        let _ = self.favorite.set_checked(is_favorite(now_playing));
    }
}

/// 表示中のトレイのアイコンと、後から変えるメニューの項目
struct ActiveTray<R: Runtime> {
    // 持っている間だけ、アイコンが表示される
    _icon: TrayIcon<R>,
    items: TrackItems<R>,
}

/// トレイの状態（Tauriの管理状態）
///
/// `active`は、メインスレッドでだけ触る（`apply_on_main_thread`・`refresh_menu_on_main_thread`）。
/// メニューの項目の書き換え（`MenuItem::set_text`）は、メインスレッド以外から呼ぶと、処理を
/// メインスレッドへ送って終わるまで待つ。ほかのスレッドが`active`のロックを持ったまま待つと、
/// 同じロックを取ろうとするメインスレッドと互いに待って止まるため。
pub struct TrayState<R: Runtime> {
    active: Mutex<Option<ActiveTray<R>>>,
    /// 最後に伝えられた、再生中の曲（アイコンを出し直した時・言語を変えた時に、メニューへ出す）
    now_playing: Mutex<Option<TrayNowPlaying>>,
}

impl<R: Runtime> Default for TrayState<R> {
    fn default() -> Self {
        Self {
            active: Mutex::new(None),
            now_playing: Mutex::new(None),
        }
    }
}

/// ロックを持ったままパニックしたスレッドがあっても、続ける（どちらも、値を丸ごと入れ替えるだけで、
/// 途中の状態にならない。黙って何もしないと、再起動するまで、アイコンの表示とメニューが変わらない。
/// ADR-158）
impl<R: Runtime> TrayState<R> {
    /// メインスレッドでだけ呼ぶ（`TrayState`の説明を参照）
    fn lock_active(&self) -> MutexGuard<'_, Option<ActiveTray<R>>> {
        self.active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_now_playing(&self) -> MutexGuard<'_, Option<TrayNowPlaying>> {
        self.now_playing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 再生中の曲のお気に入りを、今の反対にする操作（再生中の曲がなければNone）
    fn toggled_favorite(&self) -> Option<PlaybackControl> {
        self.lock_now_playing()
            .as_ref()
            .map(|track| PlaybackControl::SetFavorite {
                track_id: track.track_id.clone(),
                favorite: !track.favorite,
            })
    }

    /// 再生中の曲のお気に入りの状態を変える（変わったかを返す。その間に別の曲へ移っていたら、変えない）
    fn set_favorite(&self, track_id: &str, favorite: bool) -> bool {
        let mut now_playing = self.lock_now_playing();
        match now_playing.as_mut() {
            Some(track) if track.track_id == track_id && track.favorite != favorite => {
                track.favorite = favorite;
                true
            }
            _ => false,
        }
    }
}

/// 長い文字列を、上限の文字数で切る（切った場合は、末尾に「…」を付ける）
fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}

/// メニューの先頭に出す、再生中の曲の文言（「曲名 — アーティスト」。なければ「再生していません」）
fn now_playing_text(now_playing: Option<&TrayNowPlaying>, labels: &TrayLabels) -> String {
    match now_playing {
        None => labels.not_playing.to_string(),
        Some(track) => {
            let text = match track.artist.as_deref().filter(|artist| !artist.is_empty()) {
                Some(artist) => format!("{} — {}", track.title, artist),
                None => track.title.clone(),
            };
            truncate(&text, MAX_TITLE_CHARS)
        }
    }
}

/// 再生 / 一時停止の項目の文言（再生中は「一時停止」、それ以外は「再生」）
fn toggle_text(now_playing: Option<&TrayNowPlaying>, labels: &TrayLabels) -> &'static str {
    if now_playing.is_some_and(|track| track.playing) {
        labels.pause
    } else {
        labels.play
    }
}

/// 再生中の曲がお気に入りか（お気に入りの項目に、チェックを付けるか）
fn is_favorite(now_playing: Option<&TrayNowPlaying>) -> bool {
    now_playing.is_some_and(|track| track.favorite)
}

/// メニューバーのアイコン（22ptの2倍の大きさ。輪の中に、再生の三角形）
///
/// 色を持たないテンプレート画像として使う（不透明度だけを見て、メニューバーの明るさに合わせて
/// OSが塗る）。画像のファイルを持たずに、ここで描く。
fn tray_icon() -> Image<'static> {
    const SIZE: usize = 44;
    let center = (SIZE as f32 - 1.0) / 2.0;
    let outer = SIZE as f32 / 2.0 - 2.0;
    let inner = outer - 3.5;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let in_ring = distance <= outer && distance >= inner;
            // 再生の三角形（右向き。重心が輪の中心に来るよう、少し左へ寄せる）
            let px = dx + 2.0;
            let in_triangle = (-6.0..=10.0).contains(&px) && dy.abs() <= (10.0 - px) * 0.56;
            if in_ring || in_triangle {
                let index = (y * SIZE + x) * 4;
                rgba[index + 3] = 255;
            }
        }
    }
    Image::new_owned(rgba, SIZE as u32, SIZE as u32)
}

/// メニューを作る（後から変える項目も返す）
fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    labels: &TrayLabels,
    now_playing: Option<&TrayNowPlaying>,
) -> tauri::Result<(Menu<R>, TrackItems<R>)> {
    let texts = PlaybackItemTexts::new(now_playing, labels);
    let items = TrackItems {
        // 再生中の曲は、表示するだけ（選べない）
        now_playing: MenuItemBuilder::with_id("tray_now_playing", texts.now_playing)
            .enabled(false)
            .build(app)?,
        toggle: MenuItemBuilder::with_id(ITEM_TOGGLE, texts.toggle).build(app)?,
        // 今の状態が分かるように、お気に入りの曲ではチェックを付ける
        favorite: CheckMenuItemBuilder::with_id(ITEM_FAVORITE, labels.favorite)
            .enabled(now_playing.is_some())
            .checked(is_favorite(now_playing))
            .build(app)?,
    };

    let menu = MenuBuilder::new(app)
        .item(&items.now_playing)
        .separator()
        .item(&items.toggle)
        .item(&MenuItemBuilder::with_id(ITEM_NEXT, texts.next).build(app)?)
        .item(&MenuItemBuilder::with_id(ITEM_PREVIOUS, texts.previous).build(app)?)
        .separator()
        .item(&items.favorite)
        .separator()
        .item(&MenuItemBuilder::with_id(ITEM_SHOW, labels.show).build(app)?)
        .item(&MenuItemBuilder::with_id(ITEM_QUIT, labels.quit).build(app)?)
        .build()?;
    Ok((menu, items))
}

/// 設定に合わせて、トレイのアイコンを出す・消す（言語を変えた時も呼び、メニューを作り直す）
///
/// アイコンの作成・削除は、メインスレッドで行う（macOSのAppKitは、メニューバーの項目をメインスレッド
/// 以外から操作すると異常終了する。コマンドは別のスレッドで動くため、ここでメインスレッドへ渡す）。
pub fn apply<R: Runtime>(app: &AppHandle<R>, enabled: bool, language: Language) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || apply_on_main_thread(&handle, enabled, language))
    {
        log::error!("Failed to toggle the tray icon: {}", e);
    }
}

/// `apply`の本体（メインスレッドで呼ぶ）
fn apply_on_main_thread<R: Runtime>(app: &AppHandle<R>, enabled: bool, language: Language) {
    let state = app.state::<TrayState<R>>();
    let mut active = state.lock_active();
    // 作り直す場合も、いったん消す（メニューの文言を、今の言語にする）
    if active.take().is_some() {
        let _ = app.remove_tray_by_id(TRAY_ID);
        log::info!("Removed the tray icon");
    }
    if !enabled {
        return;
    }

    let labels = TrayLabels::for_language(language);
    let now_playing = state.lock_now_playing().clone();
    let built = build_menu(app, &labels, now_playing.as_ref()).and_then(|(menu, items)| {
        let icon = TrayIconBuilder::with_id(TRAY_ID)
            .icon_templated(tray_icon())
            .tooltip("Muspice")
            .menu(&menu)
            .show_menu_on_left_click(true)
            .build(app)?;
        Ok(ActiveTray { _icon: icon, items })
    });
    match built {
        Ok(tray) => {
            *active = Some(tray);
            log::info!("Showed the tray icon");
        }
        Err(e) => log::error!("Failed to create the tray icon: {}", e),
    }
}

/// 再生中の曲を、メニューへ反映する（`None`は、再生している曲がない）
///
/// どのスレッドからでも呼べる。メニューの書き換えはメインスレッドへ渡し、終わるのを待たない
/// （`TrayState`の説明のとおり、ロックを持ったままメインスレッドを待たないため）。
pub fn set_now_playing<R: Runtime>(app: &AppHandle<R>, now_playing: Option<TrayNowPlaying>) {
    let state = app.state::<TrayState<R>>();
    {
        let mut current = state.lock_now_playing();
        if *current == now_playing {
            return;
        }
        *current = now_playing;
    }
    refresh_menu(app);
}

/// 再生中の曲のお気に入りの状態を、DBから読み直してメニューへ反映する
///
/// お気に入りは、再生中の曲を伝え直さなくても変わるため、変えた側（`set_favorite`・ライブラリのXMLの
/// 取り込み）が、書き込んだ後に呼ぶ。どのスレッドからでも呼べる（`set_now_playing`と同じ）。
pub fn refresh_favorite<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<TrayState<R>>();
    let track_id = state
        .lock_now_playing()
        .as_ref()
        .map(|track| track.track_id.clone());
    let Some(track_id) = track_id else {
        return;
    };
    match app
        .state::<AppState>()
        .with_db(|db| crate::repository::find_track_by_id(db, &track_id))
    {
        Ok(track) if state.set_favorite(&track_id, track.is_favorite) => refresh_menu(app),
        Ok(_) => {}
        // 表示だけの問題のため、お気に入りの変更は成功のままにする
        Err(e) => log::warn!("Failed to read the favorite state for the tray menu: {}", e),
    }
}

/// メニューの項目を、最後に伝えられた再生中の曲に合わせる（終わるのを待たない）
fn refresh_menu<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || refresh_menu_on_main_thread(&handle)) {
        log::warn!("Failed to update the tray menu: {}", e);
    }
}

/// `refresh_menu`の本体（メインスレッドで呼ぶ）
///
/// 曲は、渡された時の値ではなく、実行する時の最新の値を読む（続けて伝えられた場合も、最後の曲になる）。
fn refresh_menu_on_main_thread<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<TrayState<R>>();
    let now_playing = state.lock_now_playing().clone();
    let active = state.lock_active();
    if let Some(tray) = active.as_ref() {
        let labels = TrayLabels::for_language(crate::menu::current_language(app));
        tray.items.update(now_playing.as_ref(), &labels);
    }
}

/// メニューバーに常駐する設定か（読めない場合は、常駐しない）
pub fn stays_in_menu_bar<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<SettingsState>()
        .and_then(|state| state.get().ok())
        .is_some_and(|settings| settings.stay_in_menu_bar)
}

/// メインウィンドウを表示して、前面に出す（隠している・最小化している場合も）
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 再生の操作を、フロントエンドへ送る
pub fn send_playback_control<R: Runtime>(app: &AppHandle<R>, control: PlaybackControl) {
    if let Err(e) = control.emit(app) {
        log::warn!("Failed to send playback control: {}", e);
    }
}

/// トレイのメニューの項目が選ばれた時の処理（トレイの項目でなければ`false`）
pub fn handle_menu_event(app: &AppHandle, id: &str) -> bool {
    let control = match id {
        ITEM_TOGGLE => PlaybackControl::Toggle,
        ITEM_NEXT => PlaybackControl::Next,
        ITEM_PREVIOUS => PlaybackControl::Previous,
        ITEM_FAVORITE => {
            // 項目のチェックは、押した時点で切り替わる。保存できるまでは、今の状態の表示へ戻しておく
            // （保存できたら、`set_favorite`が`refresh_favorite`で反映する）
            refresh_menu(app);
            match app.state::<TrayState<tauri::Wry>>().toggled_favorite() {
                Some(control) => control,
                // 押すまでの間に、再生中の曲がなくなった
                None => return true,
            }
        }
        ITEM_SHOW => {
            show_main_window(app);
            return true;
        }
        ITEM_QUIT => {
            crate::quit_guard::quit(app);
            return true;
        }
        _ => return false,
    };
    send_playback_control(app, control);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::poison;

    fn track(title: &str, artist: Option<&str>, playing: bool) -> TrayNowPlaying {
        TrayNowPlaying {
            track_id: "t1".to_string(),
            title: title.to_string(),
            artist: artist.map(str::to_string),
            playing,
            favorite: false,
        }
    }

    #[test]
    fn test_now_playing_text() {
        let labels = TrayLabels::for_language(Language::Ja);

        assert_eq!(now_playing_text(None, &labels), "再生していません");
        assert_eq!(
            now_playing_text(Some(&track("青い地平線", Some("Aoi Sora"), true)), &labels),
            "青い地平線 — Aoi Sora"
        );
        // アーティストがない・空の場合は、曲名だけ
        assert_eq!(
            now_playing_text(Some(&track("曲", None, true)), &labels),
            "曲"
        );
        assert_eq!(
            now_playing_text(Some(&track("曲", Some(""), false)), &labels),
            "曲"
        );
    }

    #[test]
    fn test_long_titles_are_truncated_by_characters() {
        let labels = TrayLabels::for_language(Language::Ja);
        let long = "あ".repeat(100);

        let text = now_playing_text(Some(&track(&long, Some("歌手"), true)), &labels);

        assert_eq!(text.chars().count(), MAX_TITLE_CHARS);
        assert!(text.ends_with('…'));
        assert_eq!(truncate("短い", 60), "短い");
    }

    #[test]
    fn test_toggle_text_follows_the_playing_state() {
        let ja = TrayLabels::for_language(Language::Ja);
        let en = TrayLabels::for_language(Language::En);

        assert_eq!(toggle_text(None, &ja), "再生");
        assert_eq!(toggle_text(Some(&track("曲", None, false)), &ja), "再生");
        assert_eq!(toggle_text(Some(&track("曲", None, true)), &ja), "一時停止");
        assert_eq!(toggle_text(Some(&track("曲", None, true)), &en), "Pause");
    }

    /// メニューバーのアイコンとDockのアイコンのメニューで、同じ文言を出す
    #[test]
    fn test_playback_item_texts() {
        let en = TrayLabels::for_language(Language::En);

        assert_eq!(
            PlaybackItemTexts::new(Some(&track("Song", Some("Artist"), true)), &en),
            PlaybackItemTexts {
                now_playing: "Song — Artist".to_string(),
                toggle: "Pause",
                next: "Next Track",
                previous: "Previous Track",
            }
        );
        let idle = PlaybackItemTexts::new(None, &en);
        assert_eq!(
            (idle.now_playing.as_str(), idle.toggle),
            ("Not Playing", "Play")
        );
    }

    /// お気に入りは、再生中の曲のものだけを反映する（読み直している間に、別の曲へ移った場合）
    #[test]
    fn test_favorite_follows_the_playing_track() {
        let state = TrayState::<tauri::Wry>::default();
        assert!(!state.set_favorite("t1", true));
        assert!(!is_favorite(state.lock_now_playing().as_ref()));

        *state.lock_now_playing() = Some(track("曲", None, true));
        assert!(!state.set_favorite("t2", true));
        assert!(!is_favorite(state.lock_now_playing().as_ref()));

        assert!(state.set_favorite("t1", true));
        assert!(is_favorite(state.lock_now_playing().as_ref()));
        // 変わらなければ、メニューを書き換えない
        assert!(!state.set_favorite("t1", true));
        assert!(state.set_favorite("t1", false));
        assert!(!is_favorite(state.lock_now_playing().as_ref()));
    }

    /// お気に入りの項目は、押した時に再生中だった曲を指定して、今の反対の状態を送る
    #[test]
    fn test_toggled_favorite_names_the_track() {
        let state = TrayState::<tauri::Wry>::default();
        assert_eq!(state.toggled_favorite(), None);

        *state.lock_now_playing() = Some(track("曲", None, true));
        let control = |favorite| {
            Some(PlaybackControl::SetFavorite {
                track_id: "t1".to_string(),
                favorite,
            })
        };
        assert_eq!(state.toggled_favorite(), control(true));
        state.set_favorite("t1", true);
        assert_eq!(state.toggled_favorite(), control(false));
    }

    /// ロックを持ったままパニックしたスレッドがあっても、再生中の曲を読み書きでき、アイコンも扱える
    #[test]
    fn test_state_recovers_poisoned_locks() {
        let state = TrayState::<tauri::Wry>::default();
        *state.lock_now_playing() = Some(track("曲", None, true));
        poison(&state.now_playing);
        poison(&state.active);

        assert_eq!(*state.lock_now_playing(), Some(track("曲", None, true)));
        *state.lock_now_playing() = Some(track("次の曲", None, true));
        assert_eq!(*state.lock_now_playing(), Some(track("次の曲", None, true)));
        assert!(state.lock_active().is_none());
    }

    #[test]
    fn test_tray_icon_is_a_ring_with_a_triangle() {
        let icon = tray_icon();
        let (width, height) = (icon.width() as usize, icon.height() as usize);
        let alpha = |x: usize, y: usize| icon.rgba()[(y * width + x) * 4 + 3];

        assert_eq!((width, height), (44, 44));
        // 角は透明、輪の上・三角形の中は不透明、輪と三角形の間は透明
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(22, 3), 255);
        assert_eq!(alpha(22, 22), 255);
        assert_eq!(alpha(22, 8), 0);
        // 色は持たない（不透明度だけ）
        assert!(icon.rgba().chunks(4).all(|pixel| pixel[..3] == [0, 0, 0]));
    }
}
