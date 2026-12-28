//! 終了の前の確認のダイアログの文言

use super::{Blockers, GuardedWindow, Work};
use crate::settings::Language;
use std::collections::BTreeSet;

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

impl GuardedWindow {
    fn label(self, language: Language) -> &'static str {
        match (language, self) {
            (Language::Ja, Self::TrackEditor) => "曲の情報",
            (Language::Ja, Self::Settings) => "設定",
            (Language::En, Self::TrackEditor) => "Song Info",
            (Language::En, Self::Settings) => "Settings",
        }
    }
}

/// 確認のダイアログの文言
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ConfirmTexts {
    pub title: &'static str,
    pub message: String,
    pub quit: &'static str,
    pub cancel: &'static str,
}

/// 終了の前に確かめることを並べた、ダイアログの文言を作る
pub(super) fn confirm_texts(blockers: &Blockers, language: Language) -> ConfirmTexts {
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
    use crate::quit_guard::QuitGuard;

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
