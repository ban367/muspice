//! 画面で確かめる間、Rust側が預かる値（ADR-158）
//!
//! ファイル・フォルダを選ぶダイアログはRust側で開き、選んだ場所はWebViewへ渡さずに預かる
//! （ADR-065）。預かる値は、多くても1つ。Tauriの管理状態は型で見分けるため、用途ごとに
//! `held_state!`で型を作る。

use std::sync::{Mutex, MutexGuard};

/// 預かっている値（多くても1つ）
///
/// ロックを持ったままパニックしたスレッドがあっても、続ける（持っているのは値だけで、途中の
/// 状態にならない。黙って何もしないと、選んだものが預からずに消える）。
pub struct Held<T>(Mutex<Option<T>>);

impl<T> Default for Held<T> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T> Held<T> {
    fn lock(&self) -> MutexGuard<'_, Option<T>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 預かる（すでに預かっている値は、置き換える）
    pub fn hold(&self, value: T) {
        *self.lock() = Some(value);
    }

    /// 何も預かっていない時だけ預かる（預かったらtrue。預かっている値は、置き換えない）
    pub fn hold_if_empty(&self, value: T) -> bool {
        let mut held = self.lock();
        if held.is_some() {
            return false;
        }
        *held = Some(value);
        true
    }

    /// 預かっている値を取り出す（預かっていなければNone。取り出すと、空になる）
    pub fn take(&self) -> Option<T> {
        self.lock().take()
    }

    /// 預かっている値を手放す
    pub fn clear(&self) {
        *self.lock() = None;
    }

    /// 預かっている値を、取り出さずに読む
    pub fn read<R>(&self, read: impl FnOnce(Option<&T>) -> R) -> R {
        read(self.lock().as_ref())
    }
}

impl<T: Clone> Held<T> {
    /// 預かっている値の写しを返す（預かったままにする）
    pub fn get(&self) -> Option<T> {
        self.read(|held| held.cloned())
    }
}

/// 預かる値の型を作る（`Held`と同じ操作を持つ、別の型）
///
/// ```ignore
/// held_state! {
///     /// 復元するファイル
///     pub struct PendingRestore(PathBuf);
/// }
/// ```
macro_rules! held_state {
    ($(#[$meta:meta])* $visibility:vis struct $name:ident($value:ty);) => {
        $(#[$meta])*
        #[derive(Default)]
        $visibility struct $name($crate::held::Held<$value>);

        impl std::ops::Deref for $name {
            type Target = $crate::held::Held<$value>;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    };
}

pub(crate) use held_state;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    held_state! {
        /// テスト用
        struct TestHeld(String);
    }

    #[test]
    fn test_hold_replaces_and_take_empties() {
        let held = TestHeld::default();
        assert_eq!(held.take(), None);

        held.hold("a".to_string());
        held.hold("b".to_string());
        assert_eq!(held.get().as_deref(), Some("b"));
        assert_eq!(held.take().as_deref(), Some("b"));
        assert_eq!(held.take(), None);
    }

    #[test]
    fn test_hold_if_empty_keeps_the_held_value() {
        let held = TestHeld::default();
        assert!(held.hold_if_empty("a".to_string()));
        assert!(!held.hold_if_empty("b".to_string()));
        assert_eq!(held.get().as_deref(), Some("a"));

        held.clear();
        assert!(held.hold_if_empty("c".to_string()));
        assert_eq!(held.read(|value| value.map(String::len)), Some(1));
    }

    #[test]
    fn test_recovers_after_a_panic_while_locked() {
        let held = Arc::new(Held::<String>::default());
        held.hold("a".to_string());

        let other = Arc::clone(&held);
        let result = std::thread::spawn(move || {
            other.read(|_| panic!("panic while holding the lock"));
        })
        .join();
        assert!(result.is_err());
        assert!(held.0.is_poisoned());

        // 壊れたロックでも、預かっている値を読めて、預かり直せる
        assert_eq!(held.get().as_deref(), Some("a"));
        held.hold("b".to_string());
        assert_eq!(held.take().as_deref(), Some("b"));
    }
}
