//! アプリを終了する前・ウィンドウを閉じる前の確認（ADR-193）
//!
//! 途中で終わると残りが行われない処理（取り込み・ファイルの整理・変換など）の間と、別のウィンドウの
//! 編集画面・設定に保存していない変更がある間は、終了してよいかを確かめる。
//!
//! - 処理は、`begin`が返す印を持っている間、実行中とみなす（`RunningWork`）
//! - 編集画面・設定は、保存していない変更があるかを、画面が知らせる（`set_window_close_guard`）。
//!   ある間は、閉じるボタン・⌘Wで閉じず、`WindowCloseBlocked`で画面に知らせて、画面が確かめる
//! - 終了は、macOSでは、どの経路（⌘Q・Dockの「終了」・ログアウトなど）でもOSがアプリに尋ねるため、
//!   そこで確かめる（`macos`）。メインウィンドウを閉じて終わる時と、メニューバーのアイコンの
//!   「終了」は、確かめることがある時だけ、同じ経路へ回す（`quit`）

#[cfg(target_os = "macos")]
mod macos;

use crate::commands::TRACK_EDITOR_WINDOW;
use crate::error::{AppError, AppResult};
use crate::events::WindowCloseBlocked;
use crate::menu::SETTINGS_WINDOW;
use crate::settings::Language;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

#[cfg(target_os = "macos")]
pub use macos::install;

/// 途中で終了すると、残りが行われない処理
///
/// 利用者が始めた、曲のファイルを書く処理だけを入れる。再スキャン・曲の解析は、終了しても次の起動や
/// 次の実行で続きから行われるため、確かめない。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Work {
    /// 曲の取り込み（音楽フォルダへのコピーを含む）
    Import,
    /// 音楽フォルダの変更（中の曲の読み込み・置き換え）
    MusicFolder,
    /// ファイルの整理（音楽フォルダへ集めるを含む）
    Organize,
    /// 形式の変換
    Convert,
    /// デバイスへの同期
    DeviceSync,
    /// タグ・アルバムアートの書き込み
    TagWrite,
    /// 音量の解析（結果をタグへ書く）
    LoudnessScan,
}

impl Work {
    fn label(self, language: Language) -> &'static str {
        match (language, self) {
            (Language::Ja, Self::Import) => "曲の取り込み",
            (Language::Ja, Self::MusicFolder) => "音楽フォルダの変更",
            (Language::Ja, Self::Organize) => "ファイルの整理",
            (Language::Ja, Self::Convert) => "形式の変換",
            (Language::Ja, Self::DeviceSync) => "デバイスへの同期",
            (Language::Ja, Self::TagWrite) => "タグの書き込み",
            (Language::Ja, Self::LoudnessScan) => "音量の解析",
            (Language::En, Self::Import) => "Importing songs",
            (Language::En, Self::MusicFolder) => "Changing the music folder",
            (Language::En, Self::Organize) => "Organizing files",
            (Language::En, Self::Convert) => "Converting songs",
            (Language::En, Self::DeviceSync) => "Syncing a device",
            (Language::En, Self::TagWrite) => "Writing tags",
            (Language::En, Self::LoudnessScan) => "Analyzing volume",
        }
    }
}

/// 保存していない変更を持ちうるウィンドウ
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum GuardedWindow {
    TrackEditor,
    Settings,
}

impl GuardedWindow {
    fn from_label(label: &str) -> Option<Self> {
        match label {
            TRACK_EDITOR_WINDOW => Some(Self::TrackEditor),
            SETTINGS_WINDOW => Some(Self::Settings),
            _ => None,
        }
    }

    fn label(self, language: Language) -> &'static str {
        match (language, self) {
            (Language::Ja, Self::TrackEditor) => "曲の情報",
            (Language::Ja, Self::Settings) => "設定",
            (Language::En, Self::TrackEditor) => "Song Info",
            (Language::En, Self::Settings) => "Settings",
        }
    }
}

/// 実行中の処理と、保存していない変更のあるウィンドウ（Tauriの状態として管理する）
#[derive(Default)]
pub struct QuitGuard {
    inner: Arc<Mutex<Blockers>>,
}

/// 終了の前に確かめること
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Blockers {
    /// 実行中の処理（同じ種類の処理が、2つ続けて動いていることもある）
    works: Vec<Work>,
    /// 保存していない変更のあるウィンドウ
    unsaved: BTreeSet<GuardedWindow>,
}

impl Blockers {
    fn is_empty(&self) -> bool {
        self.works.is_empty() && self.unsaved.is_empty()
    }
}

/// 処理の実行中の印（破棄すると外れる。失敗しても、パニックしても外れる）
#[must_use = "dropping the guard marks the work as finished"]
pub struct WorkGuard {
    inner: Arc<Mutex<Blockers>>,
    work: Work,
}

impl Drop for WorkGuard {
    fn drop(&mut self) {
        let mut blockers = lock(&self.inner);
        if let Some(index) = blockers.works.iter().position(|work| *work == self.work) {
            blockers.works.swap_remove(index);
        }
    }
}

/// 一覧を足し引きするだけで、途中の状態にならないため、ロックを持ったままパニックしたスレッドが
/// あっても続ける（ADR-158）
fn lock(inner: &Mutex<Blockers>) -> MutexGuard<'_, Blockers> {
    inner
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl QuitGuard {
    /// 処理を始めた印を付ける（返した印を持っている間、実行中とみなす）
    fn begin(&self, work: Work) -> WorkGuard {
        lock(&self.inner).works.push(work);
        WorkGuard {
            inner: Arc::clone(&self.inner),
            work,
        }
    }

    /// ウィンドウに、保存していない変更があるかを記録する
    fn set_unsaved(&self, window: GuardedWindow, unsaved: bool) {
        let mut blockers = lock(&self.inner);
        if unsaved {
            blockers.unsaved.insert(window);
        } else {
            blockers.unsaved.remove(&window);
        }
    }

    fn blockers(&self) -> Blockers {
        lock(&self.inner).clone()
    }
}

/// 途中で終了すると残りが行われない処理を始める（返した印を、処理が終わるまで持つ）
pub fn begin(app: &AppHandle, work: Work) -> WorkGuard {
    app.state::<QuitGuard>().begin(work)
}

/// 画面から知らされた、保存していない変更があるかを記録する（`set_window_close_guard`の本体）
pub fn set_window_unsaved(app: &AppHandle, label: &str, unsaved: bool) -> AppResult<()> {
    let window = GuardedWindow::from_label(label).ok_or_else(|| {
        AppError::Validation("このウィンドウでは、閉じる前の確認を使えません".to_string())
    })?;
    app.state::<QuitGuard>().set_unsaved(window, unsaved);
    Ok(())
}

/// 編集画面・設定のウィンドウを閉じる要求を受けて、止めるかを返す
///
/// 保存していない変更があれば止め、画面に知らせる（画面が、破棄するかを確かめてから閉じる）。
pub fn blocks_window_close(app: &AppHandle, label: &str) -> bool {
    let Some(window) = GuardedWindow::from_label(label) else {
        return false;
    };
    if !app
        .state::<QuitGuard>()
        .blockers()
        .unsaved
        .contains(&window)
    {
        return false;
    }
    let event = WindowCloseBlocked {
        window: label.to_string(),
    };
    if let Err(e) = event.emit(app) {
        // 画面に知らせられない時は、閉じられなくならないように、そのまま閉じる
        log::warn!("Failed to emit the blocked window close: {}", e);
        return false;
    }
    true
}

/// 閉じたウィンドウの、保存していない変更の記録を消す
pub fn forget_window(app: &AppHandle, label: &str) {
    if let Some(window) = GuardedWindow::from_label(label) {
        app.state::<QuitGuard>().set_unsaved(window, false);
    }
}

/// 終了の前に確かめることがあるか
pub fn needs_confirmation(app: &AppHandle) -> bool {
    !app.state::<QuitGuard>().blockers().is_empty()
}

/// アプリを終了する（確かめることがある時は、確かめてから）
pub fn quit(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if needs_confirmation(app) {
        macos::request_termination(app);
        return;
    }
    app.exit(0);
}

/// 確認のダイアログの文言
#[derive(Debug, PartialEq, Eq)]
struct ConfirmTexts {
    title: &'static str,
    message: String,
    quit: &'static str,
    cancel: &'static str,
}

fn confirm_texts(blockers: &Blockers, language: Language) -> ConfirmTexts {
    let (title, work_intro, unsaved_intro, quit, cancel) = match language {
        Language::Ja => (
            "Muspice を終了しますか？",
            "次の処理の途中です。終了すると、残りは行われません。",
            "保存していない変更があります。終了すると、失われます。",
            "終了",
            "キャンセル",
        ),
        Language::En => (
            "Quit Muspice?",
            "The following is still in progress. If you quit now, the rest won’t be done.",
            "You have unsaved changes. If you quit now, they will be lost.",
            "Quit",
            "Cancel",
        ),
    };
    let works: BTreeSet<Work> = blockers.works.iter().copied().collect();
    let sections = [
        section(work_intro, works.iter().map(|work| work.label(language))),
        section(
            unsaved_intro,
            blockers.unsaved.iter().map(|window| window.label(language)),
        ),
    ];
    ConfirmTexts {
        title,
        message: sections
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n"),
        quit,
        cancel,
    }
}

/// 説明と、その下に並べる項目（項目がなければNone）
fn section(intro: &str, items: impl Iterator<Item = &'static str>) -> Option<String> {
    let items: Vec<String> = items.map(|item| format!("• {}", item)).collect();
    (!items.is_empty()).then(|| format!("{}\n{}", intro, items.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_work_is_running_while_its_guard_is_held() {
        let guard = QuitGuard::default();
        assert!(guard.blockers().is_empty());

        let import = guard.begin(Work::Import);
        // 「このアプリで開く」の取り込みと、ダイアログの取り込みが続けて動くことがある
        let another = guard.begin(Work::Import);
        assert_eq!(guard.blockers().works, [Work::Import, Work::Import]);

        drop(import);
        assert_eq!(guard.blockers().works, [Work::Import]);
        drop(another);
        assert!(guard.blockers().is_empty());
    }

    /// 処理がパニックしても、実行中の印が外れる（外れないと、終了のたびに確かめることになる）
    #[test]
    fn test_work_is_cleared_when_it_panics() {
        let guard = QuitGuard::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _work = guard.begin(Work::Convert);
            panic!("the work failed");
        }));
        assert!(result.is_err());
        assert!(guard.blockers().is_empty());
    }

    #[test]
    fn test_unsaved_windows_are_recorded_and_forgotten() {
        let guard = QuitGuard::default();
        guard.set_unsaved(GuardedWindow::Settings, true);
        guard.set_unsaved(GuardedWindow::Settings, true);
        assert_eq!(
            guard.blockers().unsaved,
            BTreeSet::from([GuardedWindow::Settings])
        );
        guard.set_unsaved(GuardedWindow::Settings, false);
        assert!(guard.blockers().is_empty());

        // メインウィンドウは、保存していない変更を持たない
        assert_eq!(GuardedWindow::from_label(crate::tray::MAIN_WINDOW), None);
    }

    #[test]
    fn test_confirmation_lists_each_reason_once() {
        let guard = QuitGuard::default();
        let _organize = guard.begin(Work::Organize);
        let _imports = [guard.begin(Work::Import), guard.begin(Work::Import)];

        let texts = confirm_texts(&guard.blockers(), Language::Ja);
        assert_eq!(texts.title, "Muspice を終了しますか？");
        assert_eq!(
            texts.message,
            "次の処理の途中です。終了すると、残りは行われません。\n• 曲の取り込み\n• ファイルの整理"
        );

        guard.set_unsaved(GuardedWindow::TrackEditor, true);
        let texts = confirm_texts(&guard.blockers(), Language::En);
        assert_eq!(
            texts.message,
            "The following is still in progress. If you quit now, the rest won’t be done.\n\
             • Importing songs\n• Organizing files\n\n\
             You have unsaved changes. If you quit now, they will be lost.\n• Song Info"
        );
    }
}
