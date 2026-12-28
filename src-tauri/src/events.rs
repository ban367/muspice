//! バックエンドからフロントエンドへ送るイベント
//!
//! tauri-spectaの型付きイベントとして定義し、`src/lib/bindings.ts`の`events`に
//! 型付きのリスナー（例: `events.importProgress.listen(...)`）が生成される。
//! イベント名は型名のケバブケース（例: `ImportProgress` → `import-progress`）。
//! 新しいイベントを追加したら`lib.rs`の`collect_events!`にも登録すること
//! （未登録のまま`emit`するとパニックする）。

use crate::error::AppError;
use crate::settings::Settings;
use serde::Serialize;
use specta::Type;
use tauri_specta::Event;

/// インポートの段階
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ImportPhase {
    /// ファイルを読んで登録する（音楽フォルダへコピーする曲は、コピー先を決めるために読む）
    Reading,
    /// 音楽フォルダへコピーして登録する
    Copying,
}

/// インポートの進捗
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub phase: ImportPhase,
    /// 処理済みファイル数（段階ごとに数え直す）
    pub current: u32,
    /// 総ファイル数
    pub total: u32,
    /// 現在処理中のファイル名
    pub current_file: String,
}

/// 形式の変換の進捗
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct ConvertProgress {
    /// 変換が済んだ（失敗した分を含む）曲の数
    pub current: u32,
    /// 変換する曲の総数
    pub total: u32,
    /// 変換が済んだファイルの名前
    pub current_file: String,
}

/// ファイルの整理（音楽フォルダへ集めるを含む）の進捗
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeProgress {
    /// 移し始めた曲の数（移している曲を含む）
    pub current: u32,
    /// 移す曲の総数
    pub total: u32,
    /// 移している曲のファイル名
    pub current_file: String,
}

/// 音量（ラウドネス）の解析の進捗
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct LoudnessScanProgress {
    /// 読み終わった曲の数
    pub current: u32,
    /// 読む曲の総数（アルバムのゲインのために読む曲を含む）
    pub total: u32,
    /// 読み終わったファイルの名前
    pub current_file: String,
}

/// 音量（ラウドネス）の解析が終わった（中断した場合を含む）
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct LoudnessScanFinished(pub crate::loudness_scan::LoudnessScanResult);

/// 曲の解析（テンポ・キー）の状態が変わった（始めた・1曲を解析した・終わった・止めた）
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct MusicAnalysisProgress(pub crate::music_analysis::MusicAnalysisStatus);

/// ライブラリフォルダの再スキャンの進捗
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanProgress {
    /// 読み込み済みファイル数（追加・変更のあったファイルのみ数える）
    pub current: u32,
    /// 読み込むファイルの総数
    pub total: u32,
    /// 現在処理中のファイル名
    pub current_file: String,
}

/// デバイスへの同期の進捗（コピー中のファイル）
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSyncProgress {
    /// 同期しているデバイス
    pub device_id: String,
    /// コピーが済んだファイル数
    pub current: u32,
    /// コピーするファイルの総数
    pub total: u32,
    /// コピーが済んだバイト数と、コピーするバイト数の合計
    #[specta(type = specta_typescript::Number)]
    pub bytes_done: i64,
    #[specta(type = specta_typescript::Number)]
    pub bytes_total: i64,
    /// コピー中のファイル名
    pub current_file: String,
    /// コピー中のファイルを変換しているか（ADR-118）
    pub converting: bool,
}

/// デバイスのタグの確認（`scan_device_tags`）・ライブラリへの反映（`import_device_tags`）の進捗（ADR-195）
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct DeviceTagProgress {
    pub device_id: String,
    /// 済んだ曲数
    pub current: u32,
    /// 読む・反映する曲数
    pub total: u32,
}

/// 再スキャン・ライブラリフォルダの削除で、ライブラリのトラックが変わった
///
/// 設定ウィンドウでの操作を、メインウィンドウの一覧（Queryのキャッシュ）に反映する。
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct LibraryChanged;

/// ライブラリを置き換えた（音楽フォルダの変更。ADR-086）: メインウィンドウの再生キューをクリアさせる
///
/// 前のライブラリの曲がキューに残らないよう、再生中の曲も止める（キューの「クリア」と同じ。#412）。
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ClearPlayQueue;

/// 曲のタグ・アルバムアートを書き換えた（編集画面のウィンドウでの保存。ADR-094）
///
/// 編集画面は別のウィンドウのため、メインウィンドウの一覧（Queryのキャッシュ）と、表示中の
/// アルバムアートに反映させる。曲の場所が変わった場合（音楽フォルダの整理）は、`LibraryChanged`も送る。
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct TracksEdited {
    /// 書き換えた曲
    pub track_ids: Vec<String>,
    /// アルバムアートを書き換えたか（表示中の画像を読み直させる）
    pub album_art: bool,
}

/// 曲の情報の編集画面（別のウィンドウ）で、タグを書き込んだ（ADR-178）
///
/// 編集画面は保存すると閉じるため、メインウィンドウが、「元に戻す」の付いた通知を出す。書き込みを
/// 記録できなかった時（元に戻せない時）は送らない。
#[derive(Debug, Clone, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct TagsWritten {
    /// 元に戻すためのID（`undo_tag_write`に渡す）
    pub undo_id: String,
    /// 書き込んだ曲の数
    pub track_count: u32,
}

/// 曲の情報の編集画面（別のウィンドウ）を開いた・閉じた（ADR-094）
///
/// 開いている間、メインウィンドウは画面に覆いを重ねて、操作を受け付けない。
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TrackEditorChanged {
    pub open: bool,
}

/// 保存していない変更があるため、ウィンドウを閉じるのを止めた（ADR-193）
///
/// `window`（ウィンドウのラベル）の画面が、破棄するかを確かめてから閉じる。
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct WindowCloseBlocked {
    pub window: String,
}

/// メニュー「Muspice について」: Aboutダイアログを表示する
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ShowAboutDialog;

/// メニュー「フォルダをインポート...」: インポートダイアログを開く
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct OpenImportDialog;

/// メニュー「ファイルをインポート...」: インポートダイアログを開き、ファイルを選ぶダイアログを出す
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ImportFilesRequested;

/// 「このアプリで開く」などで開かれたファイルのインポートが済んだ
///
/// フロントエンドは、`take_opened_files`で曲を受け取って再生する（`opened_files`）。
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct TracksOpened;

/// メニュー「サイドバーを表示/隠す」: サイドバーの表示を切り替える
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ToggleSidebar;

/// メニュー「ミニプレーヤー」: ミニプレーヤー（小さな表示）と通常の表示を切り替える
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct ToggleMiniPlayer;

/// メニューバーの、メインウィンドウで行う操作（ADR-109）
///
/// 操作はフロントエンド（`stores/menuCommands.ts`）が行う。ダイアログを開いている間は何もしない。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type, Event)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MenuCommand {
    /// 「新規プレイリスト...」: プレイリストの名前の入力を開く
    NewPlaylist,
    /// 「新規オートプレイリスト...」: オートプレイリストの編集画面を開く
    NewSmartPlaylist,
    /// 「検索」: 表示中の画面の検索欄へ移る（検索欄のない画面では、曲の画面を開いてから）
    Find,
    /// 「曲の情報を編集...」: 一覧で選んでいる曲の、曲の情報の編集画面を開く
    EditTrackInfo,
    /// 「ファイルの場所を開く」: 一覧で最後に選んだ曲のファイルを、Finderで表示する
    ShowInFinder,
    /// 「アルバムへ移動」: 一覧で最後に選んだ曲の、アルバムの画面を開く（ADR-110）
    GoToAlbum,
    /// 「アーティストへ移動」: 一覧で最後に選んだ曲の、アーティストの画面を開く（複数のアーティストの曲は、
    /// 最初のアーティスト）
    GoToArtist,
    /// 「評価」: 一覧で選んでいる曲すべてに、評価を付ける（半分の星の単位。0は評価を外す。ADR-176）
    SetRating { rating: i32 },
    /// 「ライブラリの再読み込み...」: 確かめてから、すべての曲の情報をファイルから読み込み直す（ADR-128）
    ReloadLibrary,
    /// 「キーボードショートカット」: 使えるキーの一覧を開く（ADR-184）
    ShowShortcuts,
}

/// 設定が保存された（設定ウィンドウでの変更をメインウィンドウに反映する）
#[derive(Debug, Clone, Serialize, Type, Event)]
pub struct SettingsChanged(pub Settings);

/// 再生エンジン（`playback`）からの通知
///
/// `token`は、フロントエンドが再生する曲ごとに振った番号（`playback_play` / `playback_set_next`で
/// 渡したもの）。曲を切り替えた後に届いた、前の曲の通知を見分けるために使う。
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlaybackEvent {
    /// 続けて再生する曲（`playback_set_next`で用意した曲）へ、切れ目なく切り替わった
    Advanced {
        token: u32,
        /// 曲の長さ（秒。ファイルから分からない場合はnull）
        duration: Option<f64>,
    },
    /// 再生位置（再生中に一定の間隔で届く。シークの直後にも届く）
    Position {
        token: u32,
        /// 曲の頭からの秒数
        position: f64,
    },
    /// 曲が最後まで鳴り終わり、続けて再生する曲がなかった
    Ended { token: u32 },
    /// 使っていた出力デバイスが外れたため、一時停止した（ADR-179）
    ///
    /// 止まった位置は、この直前の`Position`で届く。再開すると、その時に使えるデバイスで、
    /// 止まった位置から続ける。一時停止中・停止中に外れた時は、届かない。
    DeviceLost { token: u32 },
    /// 再生を続けられなくなった（ファイルを読めない・出力デバイスを使えないなど）。再生は止まっている
    Failed { token: u32, error: AppError },
}

/// 再生の操作の要求（メニューバーの「再生」メニュー・メニューバーとDockのアイコンのメニューと、OSの
/// メディアキー・コントロールセンター・AppleScriptなどから）
///
/// 再生キューと再生の制御はフロントエンドが持つため、操作はフロントエンド（`Player.svelte`）が
/// 行う。ウィンドウの中のキー操作と同じ動きになる。
// `Play`・`Pause`・`Seek`・`SetVolume`・`PlayPlaylist`・`PlaySmartPlaylist`は、OSからの操作（メディアキー・
// AppleScriptなど）だけが使い、対応していないOS（macOS以外）では作られない
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlaybackControl {
    /// 再生と一時停止を切り替える
    Toggle,
    /// 再生する（再生中なら何もしない）
    Play,
    /// 一時停止する（一時停止中なら何もしない）
    Pause,
    /// 次の曲へ進む
    Next,
    /// 前の曲へ戻る（3秒以上再生していれば、再生中の曲の頭へ）
    Previous,
    /// 再生中の曲の、指定した位置へ移動する
    Seek {
        /// 曲の頭からの秒数
        position: f64,
    },
    /// 音量を1段階上げる・下げる
    VolumeUp,
    VolumeDown,
    /// 音量を、指定した値にする
    SetVolume {
        /// 音量（0〜100）
        percent: u8,
    },
    /// ミュートを切り替える
    ToggleMute,
    /// シャッフルを切り替える
    ToggleShuffle,
    /// リピートを切り替える（オフ → 全曲 → 1曲）
    ToggleRepeat,
    /// 曲をお気に入りにする・お気に入りから外す
    SetFavorite {
        /// 操作した時に再生中だった曲（届くまでに次の曲へ移っても、操作した曲を変える）
        track_id: String,
        favorite: bool,
    },
    /// プレイリストを再生する（画面の「すべて再生」と同じく、再生中の曲の次に入れて再生する）
    PlayPlaylist {
        playlist_id: String,
    },
    /// オートプレイリストを再生する（同上）
    PlaySmartPlaylist {
        smart_playlist_id: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// フロントエンド（`playback.svelte.ts`）は`type`で通知を見分ける
    #[test]
    fn test_playback_event_is_tagged_with_type() {
        let advanced = serde_json::to_value(PlaybackEvent::Advanced {
            token: 3,
            duration: Some(12.5),
        })
        .unwrap();
        assert_eq!(
            advanced,
            serde_json::json!({ "type": "advanced", "token": 3, "duration": 12.5 })
        );

        let failed = serde_json::to_value(PlaybackEvent::Failed {
            token: 4,
            error: AppError::Playback("再生できません".to_string()),
        })
        .unwrap();
        assert_eq!(
            failed,
            serde_json::json!({
                "type": "failed",
                "token": 4,
                "error": { "code": "PLAYBACK", "message": "再生できません" }
            })
        );
    }

    /// フロントエンド（`Player.svelte`）は`type`で操作を見分ける
    #[test]
    fn test_playback_control_is_tagged_with_type() {
        assert_eq!(
            serde_json::to_value(PlaybackControl::ToggleMute).unwrap(),
            serde_json::json!({ "type": "toggleMute" })
        );
        assert_eq!(
            serde_json::to_value(PlaybackControl::Seek { position: 42.5 }).unwrap(),
            serde_json::json!({ "type": "seek", "position": 42.5 })
        );
        assert_eq!(
            serde_json::to_value(PlaybackControl::SetFavorite {
                track_id: "t1".to_string(),
                favorite: true,
            })
            .unwrap(),
            serde_json::json!({ "type": "setFavorite", "trackId": "t1", "favorite": true })
        );
        assert_eq!(
            serde_json::to_value(PlaybackControl::SetVolume { percent: 40 }).unwrap(),
            serde_json::json!({ "type": "setVolume", "percent": 40 })
        );
        assert_eq!(
            serde_json::to_value(PlaybackControl::PlaySmartPlaylist {
                smart_playlist_id: "s1".to_string(),
            })
            .unwrap(),
            serde_json::json!({ "type": "playSmartPlaylist", "smartPlaylistId": "s1" })
        );
    }
}
