//! Dockのアイコンのメニュー（macOS。ADR-182）
//!
//! Dockのアイコンを右クリックした時のメニューに、再生中の曲（表示だけ）・再生 / 一時停止・次の曲・
//! 前の曲を足す（ウィンドウの一覧・「オプション」・「終了」などは、OSが出す）。文言は、メニューバーの
//! アイコンのメニュー（`tray`）と共有し、操作も同じく`PlaybackControl`でフロントエンドへ送る。
//!
//! メニューは、アプリのデリゲートの`applicationDockMenu:`で渡す（デリゲートへの足し方は
//! `app_delegate`）。
//!
//! OSは、メニューを開くたびに`applicationDockMenu:`を呼ぶ。そのたびに今の内容で作るため、曲が
//! 変わった時・言語を変えた時に、書き換えなくてよい。

use crate::app_delegate;
use crate::events::PlaybackControl;
use crate::tray::{self, PlaybackItemTexts};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, NSObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use std::cell::Cell;
use std::ffi::CStr;
use std::ptr;
use tauri::AppHandle;

/// メニューの操作の項目（並び順。項目のタグは、この中の位置）
const CONTROLS: [PlaybackControl; 3] = [
    PlaybackControl::Toggle,
    PlaybackControl::Next,
    PlaybackControl::Previous,
];

/// `applicationDockMenu:`の関数の型（デリゲート・セレクター・アプリを受け取り、メニューを返す）
type DockMenuMethod = unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> *mut NSMenu;

/// `DockMenuMethod`の、Objective-Cの型の表記（戻り値・デリゲート・セレクター・アプリ）
const DOCK_MENU_TYPES: &CStr = c"@@:@";

thread_local! {
    /// 項目の操作を受け取るオブジェクト（メインスレッドだけで使う）
    static TARGET: Cell<Option<&'static DockMenuTarget>> = const { Cell::new(None) };
}

define_class!(
    // SAFETY:
    // - `NSObject`は、継承に条件がない
    // - `DockMenuTarget`は、`Drop`を実装しない
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = AppHandle]
    struct DockMenuTarget;

    impl DockMenuTarget {
        /// 項目が選ばれた
        #[unsafe(method(performDockMenuItem:))]
        fn perform(&self, item: &NSMenuItem) {
            if let Some(control) = control_for_tag(item.tag()) {
                tray::send_playback_control(self.ivars(), control);
            }
        }
    }
);

impl DockMenuTarget {
    fn new(app: AppHandle, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(app);
        // SAFETY: `NSObject`の`init`を呼ぶだけ（引数はない）
        unsafe { msg_send![super(this), init] }
    }
}

/// 項目のタグから、送る操作を求める
fn control_for_tag(tag: isize) -> Option<PlaybackControl> {
    CONTROLS.get(usize::try_from(tag).ok()?).cloned()
}

/// 操作の項目の文言
fn control_title(control: &PlaybackControl, texts: &PlaybackItemTexts) -> &'static str {
    match control {
        PlaybackControl::Next => texts.next,
        PlaybackControl::Previous => texts.previous,
        _ => texts.toggle,
    }
}

/// Dockのアイコンのメニューを足す（起動時に、メインスレッドで1回だけ呼ぶ）
///
/// 足せない場合は、ログに残して続ける（メニューに再生の項目が出ないだけで、ほかの動きは変わらない）。
pub fn install(app: &AppHandle) {
    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("Cannot add the Dock menu outside the main thread");
        return;
    };

    // メニューの項目は、操作を受け取るオブジェクトを持ち続けない（弱い参照）ため、終了まで残す
    let target = Retained::into_raw(DockMenuTarget::new(app.clone(), mtm));
    // SAFETY: 直前に作ったオブジェクトで、参照を手放していないため、解放されない
    TARGET.set(Some(unsafe { &*target }));

    // SAFETY: `DOCK_MENU_TYPES`は、`dock_menu_method`の関数の型と同じ
    if unsafe {
        app_delegate::add_method(
            sel!(applicationDockMenu:),
            dock_menu_method(),
            DOCK_MENU_TYPES,
        )
    } {
        log::info!("Added the Dock menu");
    }
}

/// デリゲートに足すメソッド
fn dock_menu_method() -> Imp {
    // SAFETY: 関数のポインターどうしの変換。OSは、`DOCK_MENU_TYPES`の型で呼ぶ
    unsafe { std::mem::transmute::<DockMenuMethod, Imp>(application_dock_menu) }
}

/// `applicationDockMenu:`の本体（OSが、Dockのアイコンのメニューを開く時に、メインスレッドで呼ぶ）
unsafe extern "C-unwind" fn application_dock_menu(
    _delegate: &AnyObject,
    _command: Sel,
    _application: &AnyObject,
) -> *mut NSMenu {
    match TARGET.get() {
        Some(target) => Retained::autorelease_return(build_menu(target)),
        None => ptr::null_mut(),
    }
}

/// 今の再生中の曲と言語で、メニューを作る
fn build_menu(target: &DockMenuTarget) -> Retained<NSMenu> {
    let mtm = target.mtm();
    let texts = tray::playback_item_texts(target.ivars());
    let menu = NSMenu::new(mtm);

    // 再生中の曲は、表示するだけ（操作のない項目は、OSが選べない表示にする）
    menu.addItem(&menu_item(&texts.now_playing, None, mtm));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for (tag, control) in (0..).zip(CONTROLS) {
        let item = menu_item(
            control_title(&control, &texts),
            Some(sel!(performDockMenuItem:)),
            mtm,
        );
        // SAFETY: `performDockMenuItem:`を実装したオブジェクトで、終了まで解放されない
        unsafe { item.setTarget(Some(target)) };
        item.setTag(tag);
        menu.addItem(&item);
    }
    menu
}

fn menu_item(title: &str, action: Option<Sel>, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    // SAFETY: `action`は、引数が送り手だけのセレクター（`performDockMenuItem:`）か、なし
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::new(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::ClassType;
    use objc2::runtime::{AnyClass, ClassBuilder};

    fn add_dock_menu_method(class: &AnyClass) -> bool {
        // SAFETY: `DOCK_MENU_TYPES`は、`dock_menu_method`の関数の型と同じ
        unsafe {
            app_delegate::add_class_method(
                class,
                sel!(applicationDockMenu:),
                dock_menu_method(),
                DOCK_MENU_TYPES,
            )
        }
    }

    /// 項目のタグから、その項目の操作を送る（範囲の外は、何も送らない）
    #[test]
    fn test_items_send_the_control_of_their_title() {
        let texts = PlaybackItemTexts {
            now_playing: "曲".to_string(),
            toggle: "一時停止",
            next: "次の曲",
            previous: "前の曲",
        };
        let items: Vec<_> = (0..)
            .map_while(control_for_tag)
            .map(|control| (control_title(&control, &texts), control))
            .collect();

        assert_eq!(
            items,
            [
                ("一時停止", PlaybackControl::Toggle),
                ("次の曲", PlaybackControl::Next),
                ("前の曲", PlaybackControl::Previous),
            ]
        );
        assert_eq!(control_for_tag(-1), None);
    }

    /// デリゲートのクラスにメソッドを足し、すでにあるものは変えない
    #[test]
    fn test_adds_the_dock_menu_method_only_once() {
        let class = ClassBuilder::new(c"MuspiceDockMenuTestDelegate", NSObject::class())
            .unwrap()
            .register();
        assert!(!class.responds_to(sel!(applicationDockMenu:)));

        assert!(add_dock_menu_method(class));
        assert!(class.instance_method(sel!(applicationDockMenu:)).is_some());

        assert!(!add_dock_menu_method(class));
    }

    /// 足したメソッドは、準備ができていない間は、メニューなし（nil）を返す
    #[test]
    fn test_returns_no_menu_before_installation() {
        let class = ClassBuilder::new(c"MuspiceDockMenuTestEarlyDelegate", NSObject::class())
            .unwrap()
            .register();
        assert!(add_dock_menu_method(class));

        // SAFETY: `NSObject`を継承したクラスの`new`と、上で足したメソッド（どのスレッドでも、
        // 準備の前は`TARGET`を見るだけ）
        let menu: Option<Retained<AnyObject>> = unsafe {
            let delegate: Retained<AnyObject> = msg_send![class, new];
            msg_send![&*delegate, applicationDockMenu: &*delegate]
        };
        assert!(menu.is_none());
    }
}
