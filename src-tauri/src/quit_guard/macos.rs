//! 終了してよいかをOSに答える（macOS）
//!
//! ⌘Q・Dockの「終了」・ログアウト・再起動は、どれもOSが`terminate:`を送り、アプリのデリゲートの
//! `applicationShouldTerminate:`で、終了してよいかを尋ねる。taoはこのメソッドを実装していないため、
//! デリゲートへ足す（`app_delegate`）。Tauriの`RunEvent::ExitRequested`は、この経路では届かない。
//!
//! 確認は、OSのダイアログを出して、その場で答えを待つ。待つ間も、メインスレッドのイベントは処理され、
//! 実行中の処理と画面は動き続ける。ただし、taoのイベントの処理の中で待つと、次のイベントを処理できない
//! ため、アプリの側から終了を始める時は、その処理が終わってから`terminate:`を送る（`request_termination`）。

use super::QuitGuard;
use super::texts::{ConfirmTexts, confirm_texts};
use crate::app_delegate;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSApplicationTerminateReply,
};
use objc2_foundation::{NSObjectNSDelayedPerforming, NSString};
use std::cell::Cell;
use std::ffi::CStr;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

/// `applicationShouldTerminate:`の関数の型（デリゲート・セレクター・アプリを受け取り、答えを返す）
type ShouldTerminateMethod =
    unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> NSApplicationTerminateReply;

/// `ShouldTerminateMethod`の、Objective-Cの型の表記（戻り値はNSUInteger）
const SHOULD_TERMINATE_TYPES: &CStr = c"Q@:@";

/// 確認に使うアプリ（`install`で入れる）
static APP: OnceLock<AppHandle> = OnceLock::new();

thread_local! {
    /// 確認のダイアログを出しているか（メインスレッドだけで使う）
    static CONFIRMING: Cell<bool> = const { Cell::new(false) };
}

/// 終了の前の確認を始める（起動時に、メインスレッドで1回だけ呼ぶ）
///
/// 足せない場合は、ログに残して続ける（確かめずに終了するだけで、ほかの動きは変わらない）。
pub fn install(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        log::error!("The quit confirmation is already installed");
        return;
    }
    // SAFETY: `SHOULD_TERMINATE_TYPES`は、`should_terminate_method`の関数の型と同じ
    if unsafe {
        app_delegate::add_method(
            sel!(applicationShouldTerminate:),
            should_terminate_method(),
            SHOULD_TERMINATE_TYPES,
        )
    } {
        log::info!("Installed the quit confirmation");
    }
}

/// デリゲートに足すメソッド
fn should_terminate_method() -> Imp {
    // SAFETY: 関数のポインターどうしの変換。OSは、`SHOULD_TERMINATE_TYPES`の型で呼ぶ
    unsafe { std::mem::transmute::<ShouldTerminateMethod, Imp>(application_should_terminate) }
}

/// OSの終了の経路（`terminate:`）で、アプリを終了する
///
/// taoのイベントの処理（メニューの操作・ウィンドウを閉じる要求）の中から呼ばれるため、その処理が
/// 終わってから送る。
pub fn request_termination(app: &AppHandle) {
    let requested = app.run_on_main_thread(|| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        // 確かめている間に送ると、ダイアログを閉じた後に届き、もう一度確かめることになる
        if CONFIRMING.get() {
            return;
        }
        let application = NSApplication::sharedApplication(mtm);
        // SAFETY: `terminate:`は、引数（送り手）にnilを渡せる、`NSApplication`のメソッド
        unsafe {
            application.performSelector_withObject_afterDelay(sel!(terminate:), None, 0.0);
        }
    });
    if let Err(e) = requested {
        log::error!("Failed to request the termination: {}", e);
    }
}

/// `applicationShouldTerminate:`の本体（OSが、終了する前に、メインスレッドで呼ぶ）
unsafe extern "C-unwind" fn application_should_terminate(
    _delegate: &AnyObject,
    _command: Sel,
    _application: &AnyObject,
) -> NSApplicationTerminateReply {
    let (Some(app), Some(mtm)) = (APP.get(), MainThreadMarker::new()) else {
        return NSApplicationTerminateReply::TerminateNow;
    };
    let blockers = app.state::<QuitGuard>().blockers();
    if blockers.is_empty() {
        return NSApplicationTerminateReply::TerminateNow;
    }
    // 確かめている間の、2回目の要求（⌘Qをもう一度押したなど）
    if CONFIRMING.replace(true) {
        return NSApplicationTerminateReply::TerminateCancel;
    }
    log::info!("Asking before quitting: {:?}", blockers);
    let texts = confirm_texts(&blockers, crate::menu::current_language(app));
    let confirmed = confirm(&texts, mtm);
    CONFIRMING.set(false);
    log::info!("Quit confirmation: confirmed={}", confirmed);
    if confirmed {
        NSApplicationTerminateReply::TerminateNow
    } else {
        NSApplicationTerminateReply::TerminateCancel
    }
}

/// 終了してよいかを確かめるダイアログを出し、答えを待つ（終了するならtrue）
fn confirm(texts: &ConfirmTexts, mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(texts.title));
    alert.setInformativeText(&NSString::from_str(&texts.message));
    // 弾みで押したReturnで終了しないように、「終了」にはキーを割り当てない。Escは「キャンセル」にする
    let quit = alert.addButtonWithTitle(&NSString::from_str(texts.quit));
    quit.setKeyEquivalent(&NSString::new());
    quit.setHasDestructiveAction(true);
    let cancel = alert.addButtonWithTitle(&NSString::from_str(texts.cancel));
    cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));

    // メニューバーのアイコン・Dockから終了した時は、ほかのアプリが前面にある
    #[expect(
        deprecated,
        reason = "代わりの`activate`はmacOS 14からで、ほかのアプリが譲らないと前面に出ない"
    )]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    alert.runModal() == NSAlertFirstButtonReturn
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::rc::Retained;
    use objc2::runtime::{ClassBuilder, NSObject};
    use objc2::{ClassType, msg_send};

    /// 足したメソッドは、準備ができていない間は、終了してよいと答える
    #[test]
    fn test_allows_termination_before_installation() {
        let class = ClassBuilder::new(c"MuspiceQuitGuardTestDelegate", NSObject::class())
            .unwrap()
            .register();
        // SAFETY: `SHOULD_TERMINATE_TYPES`は、`should_terminate_method`の関数の型と同じ
        assert!(unsafe {
            app_delegate::add_class_method(
                class,
                sel!(applicationShouldTerminate:),
                should_terminate_method(),
                SHOULD_TERMINATE_TYPES,
            )
        });

        // SAFETY: `NSObject`を継承したクラスの`new`と、上で足したメソッド（準備の前は、`APP`を見るだけ）
        let reply: NSApplicationTerminateReply = unsafe {
            let delegate: Retained<AnyObject> = msg_send![class, new];
            msg_send![&*delegate, applicationShouldTerminate: &*delegate]
        };
        assert_eq!(reply, NSApplicationTerminateReply::TerminateNow);
    }
}
