//! メニューバーと設定ウィンドウのタイトル（設定の言語に合わせる）
//!
//! 項目とキーは、macOSのアプリの慣習（ミュージックなど）にそろえる（ADR-109）。

use crate::commands;
use crate::events::{MenuCommand, PlaybackControl};
use crate::settings::{Language, SettingsState};
use crate::tray;
use std::collections::BTreeMap;
use tauri::menu::{
    HELP_SUBMENU_ID, Menu, MenuBuilder, MenuItem, MenuItemBuilder, SubmenuBuilder,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

/// 設定ウィンドウのラベル
pub const SETTINGS_WINDOW: &str = "settings";

/// 設定ウィンドウを開く時の大きさ（幅・高さ。論理ピクセル）
///
/// 左の項目の一覧（約190px）を除いた領域に、内容の幅（最大576pxと余白）が入り、
/// 13インチの画面（メニューバーとDockを除いて、高さ約700px）にも収まる大きさにする。
pub const SETTINGS_WINDOW_SIZE: (f64, f64) = (900.0, 680.0);

/// 「再生」メニューの項目（項目のIDと、選んだときにフロントエンドへ送る操作）
///
/// キーは割り当てない。ウィンドウの中のキー操作（`Player.svelte`。スペースで再生 / 一時停止など）と
/// 同じキーをメニューに割り当てると、検索欄などへの入力中でもメニューが先に受け取ってしまう。
const PLAYBACK_ITEMS: [(&str, PlaybackControl); 8] = [
    ("playback_toggle", PlaybackControl::Toggle),
    ("playback_next", PlaybackControl::Next),
    ("playback_previous", PlaybackControl::Previous),
    ("playback_volume_up", PlaybackControl::VolumeUp),
    ("playback_volume_down", PlaybackControl::VolumeDown),
    ("playback_toggle_mute", PlaybackControl::ToggleMute),
    ("playback_toggle_shuffle", PlaybackControl::ToggleShuffle),
    ("playback_toggle_repeat", PlaybackControl::ToggleRepeat),
];

/// 「再生」メニューの中で、前に区切り線を入れる項目（曲の移動・音量・再生の順のまとまりに分ける）
const PLAYBACK_GROUP_STARTS: [&str; 2] = ["playback_volume_up", "playback_toggle_shuffle"];

/// メインウィンドウで行う操作の項目（項目のIDと、キーと、選んだときにフロントエンドへ送る操作）
///
/// キーは、どれも⌘（macOS以外ではCtrl）付きにする。入力欄で使うキー（⌘A・⌘C・⌘Zなど）と重ならず、
/// 入力中にメニューが受け取っても困らない（ダイアログを開いている間は、フロントエンドが何もしない）。
/// キーが空の項目には、キーを割り当てない。
const MENU_COMMAND_ITEMS: [(&str, &str, MenuCommand); 15] = [
    ("new_playlist", "CmdOrCtrl+N", MenuCommand::NewPlaylist),
    (
        "new_smart_playlist",
        "Alt+CmdOrCtrl+N",
        MenuCommand::NewSmartPlaylist,
    ),
    ("find", "CmdOrCtrl+F", MenuCommand::Find),
    ("edit_track_info", "CmdOrCtrl+I", MenuCommand::EditTrackInfo),
    (
        "show_in_finder",
        "Shift+CmdOrCtrl+R",
        MenuCommand::ShowInFinder,
    ),
    ("go_to_album", "", MenuCommand::GoToAlbum),
    ("go_to_artist", "", MenuCommand::GoToArtist),
    (
        "rate_0",
        "Alt+CmdOrCtrl+0",
        MenuCommand::SetRating { rating: 0 },
    ),
    (
        "rate_1",
        "Alt+CmdOrCtrl+1",
        MenuCommand::SetRating { rating: 2 },
    ),
    (
        "rate_2",
        "Alt+CmdOrCtrl+2",
        MenuCommand::SetRating { rating: 4 },
    ),
    (
        "rate_3",
        "Alt+CmdOrCtrl+3",
        MenuCommand::SetRating { rating: 6 },
    ),
    (
        "rate_4",
        "Alt+CmdOrCtrl+4",
        MenuCommand::SetRating { rating: 8 },
    ),
    (
        "rate_5",
        "Alt+CmdOrCtrl+5",
        MenuCommand::SetRating { rating: 10 },
    ),
    ("reload_library", "", MenuCommand::ReloadLibrary),
    ("show_shortcuts", "CmdOrCtrl+/", MenuCommand::ShowShortcuts),
];

/// そのほかの、キーを割り当てた項目（項目のIDと、キー。選んだときの処理は、`lib.rs`の`on_menu_event`）
const KEYED_ITEMS: [(&str, &str); 6] = [
    ("settings", "CmdOrCtrl+,"),
    ("import_folder", "CmdOrCtrl+O"),
    ("import_files", "Shift+CmdOrCtrl+O"),
    ("toggle_fullscreen", "Ctrl+CmdOrCtrl+F"),
    ("toggle_sidebar", "CmdOrCtrl+\\"),
    ("toggle_mini_player", "Shift+CmdOrCtrl+M"),
];

/// 「曲」→「評価」の、星の項目（項目のIDと、星の文字。言語によらず同じ）
const RATING_STAR_ITEMS: [(&str, &str); 5] = [
    ("rate_1", "★"),
    ("rate_2", "★★"),
    ("rate_3", "★★★"),
    ("rate_4", "★★★★"),
    ("rate_5", "★★★★★"),
];

/// 「再生」メニューの項目のIDから、フロントエンドへ送る操作を決める（ほかの項目は`None`）
pub fn playback_control(id: &str) -> Option<PlaybackControl> {
    PLAYBACK_ITEMS
        .iter()
        .find(|(item_id, _)| *item_id == id)
        .map(|(_, control)| control.clone())
}

/// メインウィンドウで行う操作の項目のIDから、フロントエンドへ送る操作を決める（ほかの項目は`None`）
pub fn menu_command(id: &str) -> Option<MenuCommand> {
    MENU_COMMAND_ITEMS
        .iter()
        .find(|(item_id, _, _)| *item_id == id)
        .map(|(_, _, command)| *command)
}

/// キーを割り当てた項目の、IDとキーの対応（キーボードショートカットの一覧に使う。ADR-184）
///
/// OSが用意する項目（コピー・しまうなど）は含まない（キーは、Tauriが決める）。
pub fn menu_shortcuts() -> BTreeMap<&'static str, &'static str> {
    MENU_COMMAND_ITEMS
        .iter()
        .map(|(id, key, _)| (*id, *key))
        .chain(KEYED_ITEMS)
        .filter(|(_, key)| !key.is_empty())
        .collect()
}

/// メインウィンドウで行う操作を、フロントエンドへ送る
///
/// 曲の情報の編集画面を開いている間は、メインウィンドウが操作を受け付けないため、送らずに編集画面を
/// 前面に出す（ADR-094）。ほかのウィンドウ（設定など）を前面にしている時・メインウィンドウを隠している時・
/// 最小化している時は、メインウィンドウを前面に出してから送る。
///
/// 評価だけは、メインウィンドウを前面にしていない時は送らない。確かめる画面を挟まずにファイルへ
/// 書くため、選んでいる曲が見えていない所（設定の入力欄など）で押したキーで、書き換えない（ADR-176）。
pub fn send_menu_command<R: Runtime>(app: &AppHandle<R>, command: MenuCommand) {
    if matches!(command, MenuCommand::SetRating { .. }) && !is_main_window_focused(app) {
        return;
    }
    send_to_main_window(app, command);
}

/// メインウィンドウを前面にして、操作しているか
fn is_main_window_focused<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(tray::MAIN_WINDOW)
        .is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// メインウィンドウで画面を開く・表示を切り替えるイベントを、フロントエンドへ送る
///
/// メニューバーの「フォルダをインポート...」「ファイルをインポート...」「Muspice について」
/// 「ミニプレーヤー」と、メインウィンドウで行う操作（`send_menu_command`）が使う。
///
/// - 曲の情報の編集画面を開いている間は、送らずに編集画面を前面に出す（メインウィンドウは、覆いを重ねて
///   操作を受け付けない。その上にダイアログを開かない。ADR-094）
/// - メインウィンドウにOSのダイアログ（ファイルを選ぶ・削除の確認など）を出している間は、送らない
///   （ダイアログの後ろで、別の画面が開いてしまう。アプリの中のダイアログは、画面の側が確かめる。ADR-156）
/// - ほかは、メインウィンドウを前面に出してから送る（メニューバーに常駐して隠している間・最小化している間に
///   選ぶと、見えない所でダイアログが開いてしまう）
pub fn send_to_main_window<R: Runtime, E: Event + serde::Serialize + Clone>(
    app: &AppHandle<R>,
    event: E,
) {
    if app
        .get_webview_window(commands::TRACK_EDITOR_WINDOW)
        .is_some()
    {
        commands::focus_track_editor(app);
        return;
    }
    tray::show_main_window(app);
    if has_system_dialog(app) {
        return;
    }
    if let Err(e) = event.emit(app) {
        log::warn!("Failed to send a menu event to the main window: {}", e);
    }
}

/// メインウィンドウに、OSのダイアログを出しているか（メインスレッドから呼ぶ）
///
/// OSのダイアログは、Rust側のコマンド（ファイルを選ぶ）と画面（削除の確認）の両方が開く。開く側に印を
/// 持たせず、ウィンドウにシートが付いているかをOSに尋ねる。
#[cfg(target_os = "macos")]
fn has_system_dialog<R: Runtime>(app: &AppHandle<R>) -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSWindow};

    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    // ウィンドウに付けずに出したダイアログ
    if NSApplication::sharedApplication(mtm)
        .modalWindow()
        .is_some()
    {
        return true;
    }
    let Some(window) = app
        .get_webview_window(tray::MAIN_WINDOW)
        .and_then(|window| window.ns_window().ok())
    else {
        return false;
    };
    // SAFETY: Tauriが返す、メインウィンドウの`NSWindow`。メインスレッドで、この間だけ使う
    unsafe { window.cast::<NSWindow>().as_ref() }
        .is_some_and(|window| window.attachedSheet().is_some())
}

#[cfg(not(target_os = "macos"))]
fn has_system_dialog<R: Runtime>(_app: &AppHandle<R>) -> bool {
    false
}

/// メニューの文言
struct MenuLabels {
    about: &'static str,
    settings: &'static str,
    services: &'static str,
    hide: &'static str,
    hide_others: &'static str,
    show_all: &'static str,
    quit: &'static str,
    file: &'static str,
    new_playlist: &'static str,
    new_smart_playlist: &'static str,
    import_folder: &'static str,
    import_files: &'static str,
    reload_library: &'static str,
    close_window: &'static str,
    edit: &'static str,
    undo: &'static str,
    redo: &'static str,
    cut: &'static str,
    copy: &'static str,
    paste: &'static str,
    select_all: &'static str,
    find: &'static str,
    song: &'static str,
    edit_track_info: &'static str,
    show_in_finder: &'static str,
    go_to_album: &'static str,
    go_to_artist: &'static str,
    rating: &'static str,
    no_rating: &'static str,
    view: &'static str,
    toggle_fullscreen: &'static str,
    toggle_sidebar: &'static str,
    toggle_mini_player: &'static str,
    playback: &'static str,
    /// 「再生」メニューの項目（`PLAYBACK_ITEMS`と同じ順）
    playback_items: [&'static str; PLAYBACK_ITEMS.len()],
    window: &'static str,
    minimize: &'static str,
    zoom: &'static str,
    bring_all_to_front: &'static str,
    help: &'static str,
    show_shortcuts: &'static str,
    open_github: &'static str,
    open_log_folder: &'static str,
}

impl MenuLabels {
    fn for_language(language: Language) -> Self {
        match language {
            Language::Ja => Self {
                about: "Muspice について",
                settings: "設定...",
                services: "サービス",
                hide: "Muspice を隠す",
                hide_others: "ほかを隠す",
                show_all: "すべてを表示",
                quit: "Muspice を終了",
                file: "ファイル",
                new_playlist: "新規プレイリスト...",
                new_smart_playlist: "新規オートプレイリスト...",
                import_folder: "フォルダをインポート...",
                import_files: "ファイルをインポート...",
                reload_library: "ライブラリの再読み込み...",
                close_window: "ウインドウを閉じる",
                edit: "編集",
                undo: "取り消す",
                redo: "やり直す",
                cut: "カット",
                copy: "コピー",
                paste: "ペースト",
                select_all: "すべてを選択",
                find: "検索",
                song: "曲",
                edit_track_info: "曲の情報を編集...",
                show_in_finder: "ファイルの場所を開く",
                go_to_album: "アルバムへ移動",
                go_to_artist: "アーティストへ移動",
                rating: "評価",
                no_rating: "なし",
                view: "表示",
                toggle_fullscreen: "フルスクリーン切替",
                toggle_sidebar: "サイドバーを表示/隠す",
                toggle_mini_player: "ミニプレーヤー",
                playback: "再生",
                playback_items: [
                    "再生 / 一時停止",
                    "次の曲",
                    "前の曲",
                    "音量を上げる",
                    "音量を下げる",
                    "ミュートの切り替え",
                    "シャッフルの切り替え",
                    "リピートの切り替え",
                ],
                window: "ウインドウ",
                minimize: "しまう",
                zoom: "拡大/縮小",
                bring_all_to_front: "すべてを手前に移動",
                help: "ヘルプ",
                show_shortcuts: "キーボードショートカット",
                open_github: "GitHub を開く",
                open_log_folder: "ログのフォルダを開く",
            },
            Language::En => Self {
                about: "About Muspice",
                settings: "Settings...",
                services: "Services",
                hide: "Hide Muspice",
                hide_others: "Hide Others",
                show_all: "Show All",
                quit: "Quit Muspice",
                file: "File",
                new_playlist: "New Playlist...",
                new_smart_playlist: "New Auto Playlist...",
                import_folder: "Import Folder...",
                import_files: "Import Files...",
                reload_library: "Reload Library...",
                close_window: "Close Window",
                edit: "Edit",
                undo: "Undo",
                redo: "Redo",
                cut: "Cut",
                copy: "Copy",
                paste: "Paste",
                select_all: "Select All",
                find: "Find",
                song: "Song",
                edit_track_info: "Edit Song Info...",
                show_in_finder: "Show in Finder",
                go_to_album: "Go to Album",
                go_to_artist: "Go to Artist",
                rating: "Rating",
                no_rating: "None",
                view: "View",
                toggle_fullscreen: "Toggle Full Screen",
                toggle_sidebar: "Show/Hide Sidebar",
                toggle_mini_player: "Mini Player",
                playback: "Playback",
                playback_items: [
                    "Play/Pause",
                    "Next Track",
                    "Previous Track",
                    "Increase Volume",
                    "Decrease Volume",
                    "Toggle Mute",
                    "Toggle Shuffle",
                    "Toggle Repeat",
                ],
                window: "Window",
                minimize: "Minimize",
                zoom: "Zoom",
                bring_all_to_front: "Bring All to Front",
                help: "Help",
                show_shortcuts: "Keyboard Shortcuts",
                open_github: "Open GitHub",
                open_log_folder: "Show Log Folder",
            },
        }
    }
}

/// 設定ウィンドウのタイトル
pub fn settings_window_title(language: Language) -> &'static str {
    match language {
        Language::Ja => "設定",
        Language::En => "Settings",
    }
}

/// 保存されている設定の言語（読めない場合は既定値）
pub fn current_language<R: Runtime>(app: &AppHandle<R>) -> Language {
    app.try_state::<SettingsState>()
        .and_then(|state| state.get().ok())
        .map(|settings| settings.language)
        .unwrap_or_default()
}

/// 項目を作る（キーは`MENU_COMMAND_ITEMS`・`KEYED_ITEMS`から）
fn keyed_item<R: Runtime>(app: &AppHandle<R>, id: &str, label: &str) -> tauri::Result<MenuItem<R>> {
    let mut builder = MenuItemBuilder::with_id(id, label);
    if let Some(accelerator) = menu_shortcuts().get(id) {
        builder = builder.accelerator(*accelerator);
    }
    builder.build(app)
}

/// メニューバーを作る（項目のIDは言語によらず同じ。`lib.rs`の`on_menu_event`が使う）
pub fn build_menu<R: Runtime>(app: &AppHandle<R>, language: Language) -> tauri::Result<Menu<R>> {
    let labels = MenuLabels::for_language(language);

    // ほかのmacOSのアプリと同じ並び（隠す・ほかを隠す・すべてを表示はOSが動かす）
    let app_menu = SubmenuBuilder::new(app, "Muspice")
        .about_with_text(labels.about, None)
        .separator()
        .item(&keyed_item(app, "settings", labels.settings)?)
        .separator()
        .services_with_text(labels.services)
        .separator()
        .hide_with_text(labels.hide)
        .hide_others_with_text(labels.hide_others)
        .show_all_with_text(labels.show_all)
        .separator()
        .quit_with_text(labels.quit)
        .build()?;

    let file_menu = SubmenuBuilder::new(app, labels.file)
        .item(&keyed_item(app, "new_playlist", labels.new_playlist)?)
        .item(&keyed_item(
            app,
            "new_smart_playlist",
            labels.new_smart_playlist,
        )?)
        .separator()
        .item(&keyed_item(app, "import_folder", labels.import_folder)?)
        .item(&keyed_item(app, "import_files", labels.import_files)?)
        .item(&keyed_item(app, "reload_library", labels.reload_library)?)
        .separator()
        .close_window_with_text(labels.close_window)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, labels.edit)
        .undo_with_text(labels.undo)
        .redo_with_text(labels.redo)
        .separator()
        .cut_with_text(labels.cut)
        .copy_with_text(labels.copy)
        .paste_with_text(labels.paste)
        .select_all_with_text(labels.select_all)
        .separator()
        .item(&keyed_item(app, "find", labels.find)?)
        .build()?;

    let mut rating_menu = SubmenuBuilder::new(app, labels.rating)
        .item(&keyed_item(app, "rate_0", labels.no_rating)?)
        .separator();
    for (id, stars) in RATING_STAR_ITEMS {
        rating_menu = rating_menu.item(&keyed_item(app, id, stars)?);
    }
    let rating_menu = rating_menu.build()?;

    // 一覧で選んでいる曲への操作（右クリックのメニューと同じ。選んでいなければ何もしない）
    let song_menu = SubmenuBuilder::new(app, labels.song)
        .item(&keyed_item(app, "edit_track_info", labels.edit_track_info)?)
        .item(&keyed_item(app, "show_in_finder", labels.show_in_finder)?)
        .separator()
        .item(&rating_menu)
        .separator()
        .item(&keyed_item(app, "go_to_album", labels.go_to_album)?)
        .item(&keyed_item(app, "go_to_artist", labels.go_to_artist)?)
        .build()?;

    let view_menu = SubmenuBuilder::new(app, labels.view)
        .item(&keyed_item(
            app,
            "toggle_fullscreen",
            labels.toggle_fullscreen,
        )?)
        .separator()
        .item(&keyed_item(app, "toggle_sidebar", labels.toggle_sidebar)?)
        .item(&keyed_item(
            app,
            "toggle_mini_player",
            labels.toggle_mini_player,
        )?)
        .build()?;

    let mut playback_menu = SubmenuBuilder::new(app, labels.playback);
    for ((id, _), label) in PLAYBACK_ITEMS.iter().zip(labels.playback_items) {
        if PLAYBACK_GROUP_STARTS.contains(id) {
            playback_menu = playback_menu.separator();
        }
        playback_menu = playback_menu.item(&MenuItemBuilder::with_id(*id, label).build(app)?);
    }
    let playback_menu = playback_menu.build()?;

    // macOSの「ウインドウ」メニュー（IDで、OSがウインドウの一覧などを足すメニューにする）
    let window_menu = SubmenuBuilder::with_id(app, WINDOW_SUBMENU_ID, labels.window)
        .minimize_with_text(labels.minimize)
        .maximize_with_text(labels.zoom)
        .separator()
        .bring_all_to_front_with_text(labels.bring_all_to_front)
        .build()?;

    // macOSの「ヘルプ」メニュー（IDで、OSが項目の検索の欄を足すメニューにする）
    let help_menu = SubmenuBuilder::with_id(app, HELP_SUBMENU_ID, labels.help)
        .item(&MenuItemBuilder::with_id("about", labels.about).build(app)?)
        .item(&keyed_item(app, "show_shortcuts", labels.show_shortcuts)?)
        .separator()
        .item(&MenuItemBuilder::with_id("open_github", labels.open_github).build(app)?)
        .item(&MenuItemBuilder::with_id("open_log_folder", labels.open_log_folder).build(app)?)
        .build()?;

    MenuBuilder::new(app)
        .items(&[
            &app_menu,
            &file_menu,
            &edit_menu,
            &song_menu,
            &view_menu,
            &playback_menu,
            &window_menu,
            &help_menu,
        ])
        .build()
}

/// 言語に合わせて、メニューバーと設定ウィンドウのタイトルを作り直す（言語を変えて保存したときに呼ぶ）
pub fn apply_language<R: Runtime>(app: &AppHandle<R>, language: Language) {
    match build_menu(app, language) {
        Ok(menu) => {
            if let Err(e) = app.set_menu(menu) {
                log::error!("Failed to rebuild the menu bar: {}", e);
            }
        }
        Err(e) => log::error!("Failed to build the menu bar: {}", e),
    }
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW)
        && let Err(e) = window.set_title(settings_window_title(language))
    {
        log::warn!("Failed to change the settings window title: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_playback_control_maps_menu_items_to_controls() {
        assert_eq!(
            playback_control("playback_toggle"),
            Some(PlaybackControl::Toggle)
        );
        assert_eq!(
            playback_control("playback_toggle_repeat"),
            Some(PlaybackControl::ToggleRepeat)
        );
        // ほかのメニューの項目は、再生の操作ではない
        assert_eq!(playback_control("toggle_sidebar"), None);
        assert_eq!(playback_control(""), None);
    }

    #[test]
    fn test_playback_items_have_unique_ids_and_labels_in_every_language() {
        let mut ids: Vec<&str> = PLAYBACK_ITEMS.iter().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PLAYBACK_ITEMS.len());

        for start in PLAYBACK_GROUP_STARTS {
            assert!(playback_control(start).is_some());
        }
        for language in [Language::Ja, Language::En] {
            let labels = MenuLabels::for_language(language);
            assert!(labels.playback_items.iter().all(|label| !label.is_empty()));
        }
    }

    #[test]
    fn test_menu_command_maps_menu_items_to_commands() {
        assert_eq!(menu_command("new_playlist"), Some(MenuCommand::NewPlaylist));
        assert_eq!(
            menu_command("new_smart_playlist"),
            Some(MenuCommand::NewSmartPlaylist)
        );
        assert_eq!(menu_command("find"), Some(MenuCommand::Find));
        assert_eq!(
            menu_command("edit_track_info"),
            Some(MenuCommand::EditTrackInfo)
        );
        assert_eq!(
            menu_command("show_in_finder"),
            Some(MenuCommand::ShowInFinder)
        );
        assert_eq!(menu_command("go_to_album"), Some(MenuCommand::GoToAlbum));
        assert_eq!(menu_command("go_to_artist"), Some(MenuCommand::GoToArtist));
        assert_eq!(
            menu_command("reload_library"),
            Some(MenuCommand::ReloadLibrary)
        );
        assert_eq!(
            menu_command("show_shortcuts"),
            Some(MenuCommand::ShowShortcuts)
        );
        // 評価は、半分の星の単位で送る（ADR-082）
        assert_eq!(
            menu_command("rate_0"),
            Some(MenuCommand::SetRating { rating: 0 })
        );
        for (stars, (id, label)) in (1..).zip(RATING_STAR_ITEMS) {
            assert_eq!(
                menu_command(id),
                Some(MenuCommand::SetRating { rating: stars * 2 })
            );
            assert_eq!(label.chars().count(), stars as usize);
        }
        // ほかのメニューの項目・「再生」メニューの項目は、メインウィンドウの操作ではない
        assert_eq!(menu_command("import_folder"), None);
        assert_eq!(menu_command("playback_toggle"), None);
        assert_eq!(menu_command(""), None);
    }

    #[test]
    fn test_menu_command_items_have_unique_ids_and_keys() {
        let mut ids: Vec<&str> = MENU_COMMAND_ITEMS.iter().map(|(id, _, _)| *id).collect();
        // 「再生」メニューの項目・そのほかのキーのある項目と、IDが重ならない
        ids.extend(PLAYBACK_ITEMS.iter().map(|(id, _)| *id));
        ids.extend(KEYED_ITEMS.iter().map(|(id, _)| *id));
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);

        // キーのない項目（空）は、対応に含めない
        let shortcuts = menu_shortcuts();
        assert_eq!(shortcuts.get("find"), Some(&"CmdOrCtrl+F"));
        assert_eq!(shortcuts.get("settings"), Some(&"CmdOrCtrl+,"));
        assert_eq!(shortcuts.get("reload_library"), None);
        // 同じキーは、修飾キーを書く順が違っても、重なりとして見つける
        let mut keys: Vec<Vec<&str>> = shortcuts
            .values()
            .map(|key| {
                let mut parts: Vec<&str> = key.split('+').collect();
                parts.sort_unstable();
                parts
            })
            .collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
