//! アプリのデリゲート（macOS）に、メソッドを足す
//!
//! OSがアプリに尋ねること（Dockのアイコンのメニュー・終了してよいか）は、アプリのデリゲートの
//! メソッドで答える。デリゲートはTauriの土台（tao）が持っているため、差し替えず、taoが実装して
//! いないメソッドだけを、そのクラスへ足す（Objective-Cの公開のAPI `class_addMethod`。ADR-182）。

use objc2::MainThreadMarker;
use objc2::ffi;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2_app_kit::NSApplication;
use std::ffi::CStr;
use std::ptr;

/// デリゲートのクラスに、メソッドを足す（起動時に、メインスレッドで呼ぶ）
///
/// 足したらtrue。メインスレッドでない・デリゲートがない・すでに実装されている場合は、何も変えずに
/// falseを返し、ログに残す（taoが実装するようになった時に、その動きを変えない）。
///
/// # Safety
///
/// `method`は、`command`に対してOSが渡す引数を受け取り、`types`（Objective-Cの型の表記）どおりの値を
/// 返す関数であること。
pub unsafe fn add_method(command: Sel, method: Imp, types: &CStr) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("Cannot extend the application delegate outside the main thread");
        return false;
    };
    let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else {
        log::error!("The application has no delegate; cannot add {:?}", command);
        return false;
    };
    let delegate: &AnyObject = delegate.as_ref();
    // SAFETY: 呼び出し側が、`method`と`types`が合うことを保証する
    let added = unsafe { add_class_method(delegate.class(), command, method, types) };
    if !added {
        log::warn!("The application delegate already provides {:?}", command);
    }
    added
}

/// クラスにメソッドを足す（すでにあれば、変えずにfalseを返す）
///
/// # Safety
///
/// `add_method`と同じ。
pub unsafe fn add_class_method(class: &AnyClass, command: Sel, method: Imp, types: &CStr) -> bool {
    // SAFETY: 登録済みのクラスと、有効な文字列を渡す。`class_addMethod`は、すでにあるメソッドを
    // 置き換えない
    unsafe {
        ffi::class_addMethod(
            ptr::from_ref(class).cast_mut(),
            command,
            method,
            types.as_ptr(),
        )
    }
    .as_bool()
}
