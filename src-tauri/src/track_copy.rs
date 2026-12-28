//! 曲のコピー（⌘C・右クリックのメニューの「コピー」。macOS）
//!
//! 選んだ曲のファイルと曲名を、OSのペーストボードへ入れる（ADR-190）。Finderに貼ればファイルが
//! コピーされ、文字の欄に貼れば曲名の一覧が入る。
//!
//! WebViewからは曲のIDだけを受け取り、ファイルの場所はRust側で調べる（ADR-005）。

use crate::error::{AppError, AppResult};
use crate::models::Track;
use serde::Serialize;
use std::collections::HashSet;
use tauri::AppHandle;

/// コピーした曲の数
#[derive(Debug, Default, Serialize, Clone, PartialEq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CopiedTracks {
    /// ファイルと曲名をコピーした曲の数
    pub copied_count: u32,
    /// ファイルが見つからず、曲名だけをコピーした曲の数
    pub missing_count: u32,
}

/// ペーストボードへ入れる内容
#[derive(Debug, Default, PartialEq)]
pub struct CopyContent {
    /// ファイルのパス（曲の順。同じファイルは1回だけ）
    pub files: Vec<String>,
    /// 曲名の一覧（1行に1曲。`アーティスト - 曲名`）
    pub text: String,
    pub result: CopiedTracks,
}

impl CopyContent {
    /// 曲（コピーする順）から、入れる内容を作る
    ///
    /// - 見つからない曲は、曲名だけを入れる。見つからないかは、再スキャンなどで付けた印で決め、
    ///   ここではファイルを確かめない（ネットワーク上の大きなライブラリで、待たせないため）
    /// - CUEシートの曲は、音声ファイルとCUEシートの両方を入れる（片方だけでは、曲に分けて使えない）
    pub fn new<'a>(tracks: impl IntoIterator<Item = &'a Track>) -> Self {
        let mut content = Self::default();
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        for track in tracks {
            names.push(crate::m3u::track_label(track));
            if track.is_missing {
                content.result.missing_count += 1;
                continue;
            }
            content.result.copied_count += 1;
            for file in track_files(track) {
                if seen.insert(file.clone()) {
                    content.files.push(file);
                }
            }
        }
        content.text = names.join("\n");
        content
    }
}

/// 曲のファイル（CUEシートの曲は、音声ファイルとCUEシート）
fn track_files(track: &Track) -> Vec<String> {
    match (&track.cue, crate::cue::parse_virtual(&track.file_path)) {
        (Some(cue), Some((sheet, _))) => {
            vec![cue.source.clone(), sheet.to_string_lossy().into_owned()]
        }
        _ => vec![track.file_path.clone()],
    }
}

/// OSのペーストボード（⌘Cでコピーした内容）を、渡した内容に置き換える
#[cfg(target_os = "macos")]
pub fn write_to_clipboard(app: &AppHandle, content: CopyContent) -> AppResult<()> {
    // AppKitのクラスのため、メインスレッドで書く（コマンドは別のスレッドで動く）
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
        let _ = sender.send(macos::write(&pasteboard, &content));
    })
    .map_err(|e| AppError::Io(format!("コピーできませんでした: {}", e)))?;
    match receiver.recv() {
        Ok(true) => Ok(()),
        _ => Err(AppError::Io("コピーできませんでした".to_string())),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn write_to_clipboard(_app: &AppHandle, _content: CopyContent) -> AppResult<()> {
    Err(AppError::Validation(
        "曲のコピーは、macOSでだけ使えます".to_string(),
    ))
}

#[cfg(target_os = "macos")]
pub use macos::write as write_to_pasteboard;

#[cfg(target_os = "macos")]
mod macos {
    use super::CopyContent;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{
        NSPasteboard, NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypeString,
        NSPasteboardWriting,
    };
    use objc2_foundation::{NSArray, NSString, NSURL};

    /// ペーストボードの内容を置き換える（書けなければfalse）
    ///
    /// ファイルは、Finderと同じく1つずつ別の項目にする。曲名は、最初の項目にまとめて入れる
    /// （見つからない曲・同じファイルの曲があると、ファイルと曲の数が合わないため）。
    pub fn write(pasteboard: &NSPasteboard, content: &CopyContent) -> bool {
        // SAFETY: AppKitが定義している定数（ペーストボードの種類）を読むだけ
        let (file_url_type, string_type) =
            unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypeString) };

        let mut items: Vec<Retained<NSPasteboardItem>> = Vec::new();
        for path in &content.files {
            // フォルダかどうかを渡すと、ファイルを確かめに行かない（ネットワーク上の曲で待たせない）
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), false);
            let Some(url) = url.absoluteString() else {
                return false;
            };
            let item = NSPasteboardItem::new();
            if !item.setString_forType(&url, file_url_type) {
                return false;
            }
            items.push(item);
        }
        // 見つからない曲だけの時は、曲名だけの項目にする
        if items.is_empty() {
            items.push(NSPasteboardItem::new());
        }
        if !items[0].setString_forType(&NSString::from_str(&content.text), string_type) {
            return false;
        }

        let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = items
            .into_iter()
            .map(ProtocolObject::from_retained)
            .collect();
        pasteboard.clearContents();
        pasteboard.writeObjects(&NSArray::from_retained_slice(&objects))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::TrackCue;
    use crate::test_support::track;

    fn named(path: &str, artist: Option<&str>, title: Option<&str>) -> Track {
        Track {
            artist: artist.map(str::to_string),
            title: title.map(str::to_string),
            ..track(path, path)
        }
    }

    #[test]
    fn test_content_has_files_and_names_in_order() {
        let tracks = [
            named("/music/b.mp3", Some("B"), Some("2曲目")),
            named("/music/a.mp3", None, Some("1曲目")),
        ];
        assert_eq!(
            CopyContent::new(&tracks),
            CopyContent {
                files: vec!["/music/b.mp3".to_string(), "/music/a.mp3".to_string()],
                text: "B - 2曲目\n1曲目".to_string(),
                result: CopiedTracks {
                    copied_count: 2,
                    missing_count: 0,
                },
            }
        );
    }

    #[test]
    fn test_missing_tracks_have_only_names() {
        let mut missing = named("/music/a.mp3", Some("A"), Some("ない曲"));
        missing.is_missing = true;
        let content = CopyContent::new([&missing, &named("/music/b.mp3", None, Some("ある曲"))]);
        assert_eq!(content.files, ["/music/b.mp3"]);
        assert_eq!(content.text, "A - ない曲\nある曲");
        assert_eq!(
            content.result,
            CopiedTracks {
                copied_count: 1,
                missing_count: 1
            }
        );
    }

    #[test]
    fn test_cue_tracks_share_the_audio_file_and_the_sheet() {
        let cue_track = |number| Track {
            cue: Some(TrackCue {
                source: "/music/album.flac".to_string(),
                start: 0,
                end: None,
            }),
            ..named(
                &crate::cue::virtual_path(std::path::Path::new("/music/album.cue"), number),
                None,
                Some("曲"),
            )
        };
        let content = CopyContent::new(&[cue_track(1), cue_track(2)]);
        assert_eq!(content.files, ["/music/album.flac", "/music/album.cue"]);
        assert_eq!(content.text, "曲\n曲");
        assert_eq!(content.result.copied_count, 2);
    }

    /// 使い捨ての名前のペーストボードに書き、ほかのアプリと同じ方法で読む
    #[cfg(target_os = "macos")]
    #[test]
    fn test_writes_files_and_names_to_the_pasteboard() {
        use objc2_app_kit::{NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeString};
        use objc2_foundation::NSURL;

        let read = |content: &CopyContent| {
            let pasteboard = NSPasteboard::pasteboardWithUniqueName();
            assert!(macos::write(&pasteboard, content));
            // SAFETY: AppKitが定義している定数を読むだけ
            let (file_url_type, string_type) =
                unsafe { (NSPasteboardTypeFileURL, NSPasteboardTypeString) };
            let files: Vec<String> = pasteboard
                .pasteboardItems()
                .iter()
                .flatten()
                .filter_map(|item| item.stringForType(file_url_type))
                .filter_map(|url| NSURL::URLWithString(&url)?.path())
                .map(|path| path.to_string())
                .collect();
            let text = pasteboard.stringForType(string_type).unwrap().to_string();
            (files, text)
        };

        let content = CopyContent {
            files: vec![
                "/music/日本語 #1 100%.mp3".to_string(),
                "/music/b.mp3".to_string(),
            ],
            text: "A - 1\nB - 2".to_string(),
            ..Default::default()
        };
        assert_eq!(
            read(&content),
            (content.files.clone(), content.text.clone())
        );

        // 見つからない曲だけの時は、曲名だけが入る
        let names_only = CopyContent {
            text: "A - 1".to_string(),
            ..Default::default()
        };
        assert_eq!(read(&names_only), (Vec::new(), "A - 1".to_string()));
    }
}
