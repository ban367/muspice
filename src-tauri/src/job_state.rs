//! バックグラウンドの処理の「実行中・中止」の状態
//!
//! 時間のかかる処理（音量の解析・曲の解析・デバイスへの同期・形式の変換・ファイルの整理）は、
//! どれも「同時に実行できるのは1つ」「次の区切りで中止できる」の同じ決まりで動く。処理ごとに
//! 書くと、片方だけ欠ける（曲の解析だけ、パニックで「実行中」のまま戻らなかった）。
//!
//! 実行中の印は、`begin`が返すガードが持ち、ガードを破棄すると外れる（処理が失敗しても、
//! パニックしても外れる）。処理ごとの状態の型は、Tauriの状態として見分けるために、`JobState`を
//! 包んだ別々の型にする（`Deref`で、`JobState`の関数をそのまま呼べる）。

use std::sync::atomic::{AtomicBool, Ordering};

/// 「実行中・中止」の状態（同時に実行できるのは1つ）
#[derive(Default)]
pub struct JobState {
    running: AtomicBool,
    cancel: AtomicBool,
}

impl JobState {
    /// 処理を始める。すでに実行中ならNone
    ///
    /// 中止の要求は、始める時に取り消す。返したガードを破棄すると、実行中の印が外れる。
    pub fn begin(&self) -> Option<JobGuard<'_>> {
        self.running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        self.cancel.store(false, Ordering::SeqCst);
        Some(JobGuard { state: self })
    }

    /// 別のスレッドへ渡した処理の、実行中の印を引き継ぐ
    ///
    /// ガードは、状態を借りているため、スレッドをまたげない。始めた側は`JobGuard::hand_over`で
    /// 印を残したままガードを手放し、処理を行うスレッドが、ここでガードを作り直す（処理が終わった時・
    /// パニックした時に、印が外れる）。
    pub fn take_over(&self) -> JobGuard<'_> {
        JobGuard { state: self }
    }

    /// 実行中か
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// 実行中の処理を中止させる（実行中でなければ何もしない）
    pub fn request_cancel(&self) {
        if self.is_running() {
            self.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// 中止の要求（処理の区切りで確かめる）
    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    /// 中止を求められているか
    pub fn is_cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// 実行中の印（破棄すると外れる）
#[must_use = "dropping the guard marks the job as finished"]
pub struct JobGuard<'a> {
    state: &'a JobState,
}

impl JobGuard<'_> {
    /// 実行中の印を残したまま、ガードを手放す（処理を、別のスレッドへ渡す時。`JobState::take_over`）
    pub fn hand_over(self) {
        std::mem::forget(self);
    }
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        self.state.running.store(false, Ordering::SeqCst);
    }
}

/// `JobState`を包んだ、処理ごとの状態の型を作る（Tauriの状態として、処理ごとに見分ける）
macro_rules! job_state {
    ($(#[$meta:meta])* $visibility:vis struct $name:ident;) => {
        $(#[$meta])*
        #[derive(Default)]
        $visibility struct $name($crate::job_state::JobState);

        impl std::ops::Deref for $name {
            type Target = $crate::job_state::JobState;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    };
}

pub(crate) use job_state;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_only_one_job_runs_at_a_time() {
        let state = JobState::default();
        assert!(!state.is_running());

        let guard = state.begin().expect("the first job starts");
        assert!(state.is_running());
        assert!(state.begin().is_none());

        drop(guard);
        assert!(!state.is_running());
        assert!(state.begin().is_some());
    }

    #[test]
    fn test_cancel_is_requested_only_while_running_and_cleared_by_the_next_job() {
        let state = JobState::default();
        // 実行中でなければ、中止の要求は残さない（次の処理が、始めた直後に止まらない）
        state.request_cancel();
        assert!(!state.is_cancel_requested());

        let guard = state.begin().unwrap();
        state.request_cancel();
        assert!(state.is_cancel_requested());
        assert!(state.cancel_flag().load(Ordering::SeqCst));
        drop(guard);

        let _guard = state.begin().unwrap();
        assert!(!state.is_cancel_requested());
    }

    /// 処理がパニックしても、実行中の印が外れる（外れないと、再起動するまで、次の処理を始められない）
    #[test]
    fn test_running_is_cleared_when_the_job_panics() {
        let state = JobState::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = state.begin().unwrap();
            panic!("the job failed");
        }));
        assert!(result.is_err());
        assert!(!state.is_running());
    }

    /// 別のスレッドへ渡した処理も、そのスレッドが終わった時（パニックした時も）に、印が外れる
    #[test]
    fn test_a_job_handed_over_to_a_thread_is_cleared_by_that_thread() {
        job_state! {
            struct TestState;
        }
        let state = std::sync::Arc::new(TestState::default());
        state.begin().unwrap().hand_over();
        assert!(state.is_running());
        assert!(state.begin().is_none());

        let worker = std::sync::Arc::clone(&state);
        let joined = std::thread::spawn(move || {
            let _guard = worker.take_over();
            panic!("the job failed");
        })
        .join();
        assert!(joined.is_err());
        assert!(!state.is_running());
    }
}
