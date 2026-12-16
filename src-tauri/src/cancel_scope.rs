//! 実行中の処理の中止の印を、その処理を実行しているスレッドにだけ見せる仕組み（ADR-142）
//!
//! 取り込み・再スキャンの処理は、利用者が始めた操作のほかに、ほかの操作（形式の変換の後の登録・削除した
//! 曲を戻す・「このアプリで開く」・自動の再スキャンなど）も使う。利用者が「中止」を押した時に、押した対象の
//! 操作だけを止めるため、中止の印は、その操作を実行しているスレッドにだけ見せる（`CancelFlag::begin`が
//! 返す`CancelScope`がある間）。処理の側は、引数を受け取らずに`is_cancelled`で確かめる。
//!
//! 1つのスレッドで同時に持てる印は1つ（入れ子にしない）。処理を別のスレッドへ分けると、そのスレッドは
//! 印を見ない。

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

thread_local! {
    /// このスレッドで実行している処理の、中止の印（中止できる処理を実行している間だけある）
    static ACTIVE: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// 中止の印（Tauriの管理状態に持たせ、「中止」のコマンドが`request`を呼ぶ）
#[derive(Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    /// 中止できる処理を、今のスレッドで始める
    ///
    /// 前の中止の印は消す。返した値を破棄するまでの間、このスレッドの`is_cancelled`が、この印を確かめる。
    pub fn begin(&self) -> CancelScope {
        self.0.store(false, Ordering::SeqCst);
        ACTIVE.with_borrow_mut(|active| *active = Some(Arc::clone(&self.0)));
        CancelScope(())
    }

    /// 実行中の処理に、中止を頼む（実行中でなければ、次の`begin`で消える）
    pub fn request(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// 中止できる処理を実行している間、持っておく値（破棄すると、このスレッドから中止の印を外す）
pub struct CancelScope(());

impl Drop for CancelScope {
    fn drop(&mut self) {
        ACTIVE.with_borrow_mut(|active| *active = None);
    }
}

/// 今のスレッドで実行している処理が、中止を頼まれたか（中止できる処理でなければfalse）
pub fn is_cancelled() -> bool {
    ACTIVE.with_borrow(|active| {
        active
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::SeqCst))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中止の印は、`begin`から破棄までの間、始めたスレッドでだけ見える
    #[test]
    fn test_flag_is_seen_only_inside_the_scope_on_its_thread() {
        let flag = CancelFlag::default();
        flag.request();
        // 始めていない間は、見えない
        assert!(!is_cancelled());

        let scope = flag.begin();
        // 始めると、前の中止の印は消える
        assert!(!is_cancelled());
        flag.request();
        assert!(is_cancelled());
        // ほかのスレッドでは、見えない
        assert!(!std::thread::spawn(is_cancelled).join().unwrap());

        drop(scope);
        assert!(!is_cancelled());
    }
}
