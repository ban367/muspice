//! 曲のファイルを、アプリの外（Finderなど）へドラッグする（macOS。ADR-191）
//!
//! 曲のドラッグは、画面（HTML5のドラッグ&ドロップ）が始める（ADR-018）。HTML5では、ファイルを
//! 渡せない。そこで、ドラッグが始まった後に、OSのドラッグ用のペーストボードへ、Rust側で曲の
//! ファイルを入れる。画面からは曲のIDだけを受け取り、ファイルの場所はRust側で調べる（ADR-005）。
//!
//! ただし、ペーストボードにファイルがあると、WebKitは、画面が入れたデータ（曲のID）を画面に
//! 見せなくなり、ドロップの前にすべてのファイルを確かめに行く。プレイリストへの追加などの、
//! アプリの中のドラッグが動かなくなるため、ドラッグの内容を2つに分ける。
//!
//! - OSのドラッグ用のペーストボード: 曲のファイルと曲名（ほかのアプリが読む）
//! - アプリ専用のペーストボード: 画面が入れた元のデータ（自分の画面が読む）
//!
//! 自分の画面の上では、OSがWebViewに渡すドラッグの情報（`NSDraggingInfo`）を、アプリ専用の
//! ペーストボードを返すもの（`PageDraggingInfo`）に差し替える。そのために、WebViewのクラスの、
//! ドラッグを受け取るメソッドを包む。ファイルを入れていないドラッグ・ほかのアプリからの
//! ドラッグは、そのまま通す。
//!
//! 外のアプリへ許す操作は、WebKitが「コピー」だけに限っている（曲のファイルが移動されることは
//! ない）。準備の時に確かめ、違っていれば、この機能を使わない。

#[cfg(target_os = "macos")]
mod macos;

use crate::error::AppResult;
use crate::track_copy::CopyContent;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::AppHandle;

/// 今のドラッグの番号（ドラッグの始まりと終わりに進める）
///
/// ファイルの場所を調べている間に、ドラッグが終わる・次のドラッグが始まることがある。番号が
/// 変わっていれば、調べた内容を捨てる（別のドラッグに、曲のファイルを入れない）。
static CURRENT: AtomicU64 = AtomicU64::new(0);

/// 曲のドラッグが始まったことを記録し、その番号を返す
pub fn begin() -> u64 {
    CURRENT.fetch_add(1, Ordering::SeqCst) + 1
}

/// 今のドラッグに、曲のファイルを入れる（`drag`は`begin`の番号。もう終わっていれば、何もしない）
#[cfg(target_os = "macos")]
pub fn attach(app: &AppHandle, drag: u64, content: CopyContent) -> AppResult<()> {
    use crate::error::AppError;

    // 見つからない曲だけのドラッグは、渡すファイルがない
    if content.files.is_empty() {
        return Ok(());
    }
    app.run_on_main_thread(move || macos::attach(drag, content))
        .map_err(|e| AppError::Io(format!("曲のファイルをドラッグできません: {}", e)))
}

#[cfg(not(target_os = "macos"))]
pub fn attach(_app: &AppHandle, _drag: u64, _content: CopyContent) -> AppResult<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
pub use macos::install;
