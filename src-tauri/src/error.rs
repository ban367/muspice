//! アプリケーション共通のエラー型
//!
//! Tauriコマンドの戻り値として `{ code, message }` 形式でシリアライズされ、
//! フロントエンド（`src/lib/stores/error.svelte.ts`）はcodeでエラーを分類する。
//! messageはユーザー向けの日本語メッセージを保持する。
//!
//! フロントエンドがmessageをそのまま出すのは、利用者向けに書いた文だけを持つコード
//! （`NOT_FOUND`・`VALIDATION`・`BUSY`・`UNAVAILABLE`）。ほかのコードのmessageは、OSやSQLiteの
//! エラーを含むことがあるため、コードごとの汎用の文に置き換える（messageはログに残る）。
//! 利用者が読んで動ける理由（何が実行中か・デバイスが外れた）は、`Io`などではなく
//! `Busy`・`Unavailable`で返す。
//!
//! ロックを取れない、というエラーはない。`Mutex`を持ったままパニックしたスレッドがあっても、
//! 回復して続ける（`AppState::with_db`・`Held`など。ADR-158）。

use serde::Serialize;
use thiserror::Error;

/// アプリケーション全体で使用するエラー型
///
/// serdeのadjacently tagged表現により `{ "code": "DATABASE", "message": "..." }`
/// 形式でシリアライズされる。specta::Typeによりコードのリテラル型union
/// としてTypeScriptへエクスポートされる。
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, specta::Type)]
#[serde(tag = "code", content = "message", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppError {
    /// データベース操作の失敗
    #[error("{0}")]
    Database(String),
    /// 対象（トラック・プレイリスト・ファイル等）が見つからない
    #[error("{0}")]
    NotFound(String),
    /// 入力バリデーションエラー
    #[error("{0}")]
    Validation(String),
    /// ファイルI/Oエラー
    #[error("{0}")]
    Io(String),
    /// メタデータの抽出・書き込みエラー
    #[error("{0}")]
    Metadata(String),
    /// 再生エンジンのエラー（デコードできない・出力デバイスを使えない）
    #[error("{0}")]
    Playback(String),
    /// アプリのほかの処理が実行中のため、今はできない
    ///
    /// messageは、何が実行中かを書いた利用者向けの文で、フロントエンドはそのまま出す
    /// （`Database`・`Io`は、技術的な失敗で、汎用の文になる）。
    #[error("{0}")]
    Busy(String),
    /// デバイス・ドライブが、今は使えない状態にある（外れた・ほかのアプリが使っている）
    ///
    /// messageは、理由を書いた利用者向けの文で、フロントエンドはそのまま出す
    /// （`Io`は、OSのエラーを含む技術的な失敗で、汎用の文になる）。
    #[error("{0}")]
    Unavailable(String),
}

/// アプリケーション共通のResult型
pub type AppResult<T> = Result<T, AppError>;

/// SQLの失敗を、操作の名前を付けた`Database`のエラーにする関数を返す（`.map_err(db_error("曲の取得"))`）
///
/// メッセージは「{操作}に失敗しました: {SQLiteのエラー}」。
pub fn db_error(operation: &'static str) -> impl Fn(rusqlite::Error) -> AppError + Copy {
    move |e| AppError::Database(format!("{operation}に失敗しました: {e}"))
}

/// 英語の表示でも理由を出すエラーの文を定義する（定数と、bindingsへ出す一覧を作る）
macro_rules! translatable_reasons {
    ($($name:ident = $key:literal => $text:literal;)*) => {
        /// 英語の表示でも理由を出す、エラーの文（日本語。ADR-151）
        ///
        /// 利用者が画面で直せる理由だけを置く。フロントエンドは、エラーのmessageがこの文で始まる時に、
        /// 英語の表示では、キーに対応する英語の文（`en.ts`の`errors.byReason`）を出す。文の後ろに
        /// 値を足してよい（`format!("{}（{}MBまで）", reason::IMAGE_TOO_LARGE, …)`。英語では値は出ない）。
        /// ここにない文は、英語ではコードごとの汎用の文になる。
        pub mod reason {
            $(pub const $name: &str = $text;)*
        }

        /// 英語の表示でも理由を出すエラーの文の一覧（キー, 日本語の文）
        pub const TRANSLATABLE_REASONS: &[(&str, &str)] = &[$(($key, $text),)*];
    };
}

translatable_reasons! {
    CONVERSION_RUNNING = "conversionRunning" => "形式の変換を実行中です";
    LOUDNESS_SCAN_RUNNING = "loudnessScanRunning" => "音量の解析を実行中です";
    ORGANIZE_RUNNING = "organizeRunning" => "ファイルの整理を実行中です";
    OTHER_SYNC_RUNNING = "otherSyncRunning" => "他のデバイスへの同期が実行中です";
    EJECT_DURING_SYNC = "ejectDuringSync" => "同期の実行中は、デバイスを取り出せません";
    DEVICE_SYNCING = "deviceSyncing" => "このデバイスは同期中のため、変更できません。同期が終わってから、もう一度お試しください";
    ANALYSIS_RUNNING = "analysisRunning" => "曲の解析を実行中です。中止してから削除してください";
    DEVICE_LOST_DURING_SYNC = "deviceLostDuringSync" => "デバイスが見つからなくなったため、同期を中止しました";
    EJECT_FAILED = "ejectFailed" => "デバイスを取り出せませんでした（ほかのアプリがデバイスのファイルを開いている可能性があります）";
    DEVICE_NOT_REGISTERED_HERE = "deviceNotRegisteredHere" => "デバイスが見つかりません（取り外されたか、同じ名前の別のドライブが接続されています）";
    DEVICE_ALREADY_EJECTED = "deviceAlreadyEjected" => "デバイスが見つかりません（すでに取り出されている可能性があります）";
    SYNC_NOTHING_SELECTED = "syncNothingSelected" => "同期する対象（全曲またはプレイリスト）を選択してください";
    DEVICE_STORAGE_FULL = "deviceStorageFull" => "デバイスの空き容量が足りません";
    DEVICE_FOLDER_IN_USE = "deviceFolderInUse" => "このフォルダは別のデバイスの転送先として使われています";
    DEVICE_FOLDER_OVERLAPS_LIBRARY = "deviceFolderOverlapsLibrary" => "ライブラリフォルダと重なるフォルダは、転送先にできません";
    DEVICE_TEMPLATE_UNREADABLE = "deviceTemplateUnreadable" => "デバイスの配置の書式を読めません。デバイスのページで、書式を直してください";
    DEVICE_NAME_EMPTY = "deviceNameEmpty" => "デバイス名を入力してください";
    DEVICE_MANIFEST_NEWER = "deviceManifestNewer" => "デバイスの管理ファイルが新しいバージョンのMuspiceで作られているため、同期できません";
    TEMPLATE_EMPTY = "templateEmpty" => "書式を入力してください";
    TEMPLATE_TOO_LONG = "templateTooLong" => "書式が長すぎます";
    TEMPLATE_NO_FILE_NAME = "templateNoFileName" => "最後の「/」の後ろに、ファイル名の書式を入れてください";
    TEMPLATE_NO_FIELD = "templateNoField" => "ファイル名（最後の「/」より後ろ）に、項目（%title%など）を入れてください";
    TEMPLATE_UNCLOSED_PERCENT = "templateUnclosedPercent" => "「%」が閉じられていません";
    TEMPLATE_UNKNOWN_FIELD = "templateUnknownField" => "使えない項目です";
    TEMPLATE_NESTED_BRACKET = "templateNestedBracket" => "「[」の中に「[」は書けません";
    TEMPLATE_UNMATCHED_BRACKET = "templateUnmatchedBracket" => "「]」に対応する「[」がありません";
    TEMPLATE_UNCLOSED_BRACKET = "templateUnclosedBracket" => "「[」が閉じられていません";
    RULES_TOO_MANY = "rulesTooMany" => "条件が多すぎます（50個まで）";
    RULE_LIMIT_OUT_OF_RANGE = "ruleLimitOutOfRange" => "曲数の上限は1から100000の範囲で指定してください";
    RULE_VALUE_EMPTY = "ruleValueEmpty" => "条件の値を入力してください";
    RULE_VALUE_TOO_LONG = "ruleValueTooLong" => "条件の値が長すぎます（255文字まで）";
    RULE_NUMBER_OUT_OF_RANGE = "ruleNumberOutOfRange" => "条件の数値が範囲の外です";
    RULE_RANGE_ORDER = "ruleRangeOrder" => "範囲の条件は、小さい値と大きい値の順に指定してください";
    RULE_DAYS_OUT_OF_RANGE = "ruleDaysOutOfRange" => "日数は1から36500の範囲で指定してください";
    RULE_PLAYLIST_MISSING = "rulePlaylistMissing" => "条件にしたプレイリストが見つかりません";
    RULE_REFERS_TO_ITSELF = "ruleRefersToItself" => "オートプレイリストの条件に、そのオートプレイリスト自身は使えません";
    RULE_SMART_PLAYLIST_MISSING = "ruleSmartPlaylistMissing" => "条件にしたオートプレイリストが見つかりません";
    RULE_CIRCULAR = "ruleCircular" => "条件にしたオートプレイリストが、このオートプレイリストを条件にしています（互いを条件にはできません）";
    PLAYLIST_NAME_EMPTY = "playlistNameEmpty" => "プレイリスト名を入力してください";
    PLAYLIST_NAME_TOO_LONG = "playlistNameTooLong" => "プレイリスト名は100文字以内で入力してください";
    PLAYLIST_NAME_INVALID_CHARS = "playlistNameInvalidChars" => "プレイリスト名に使用できない文字が含まれています";
    FOLDER_NAME_EMPTY = "folderNameEmpty" => "フォルダ名を入力してください";
    FOLDER_NAME_TOO_LONG = "folderNameTooLong" => "フォルダ名は100文字以内で入力してください";
    DESCRIPTION_TOO_LONG = "descriptionTooLong" => "説明は1000文字以内で入力してください";
    IMAGE_NOT_JPEG_OR_PNG = "imageNotJpegOrPng" => "JPEGまたはPNGの画像を選んでください";
    IMAGE_TOO_LARGE = "imageTooLarge" => "画像が大きすぎます";
    YEAR_OUT_OF_RANGE = "yearOutOfRange" => "年は1000から9999の範囲で指定してください";
    DATE_INVALID = "dateInvalid" => "日付は、1999・1999-05・1999-05-03のように、年・年月・年月日で指定してください";
    BPM_OUT_OF_RANGE = "bpmOutOfRange" => "BPMは1から999の範囲で指定してください";
    RATING_INVALID = "ratingInvalid" => "評価は、星0から5までを0.5刻みで指定してください";
    MUSIC_FOLDER_NOT_REMOVABLE = "musicFolderNotRemovable" => "音楽フォルダは削除できません。ほかのフォルダにするには、音楽フォルダを変更してください";
    EXCLUSION_OUTSIDE_LIBRARY = "exclusionOutsideLibrary" => "ライブラリフォルダの中のフォルダを選んでください";
    EXCLUSION_IS_LIBRARY_FOLDER = "exclusionIsLibraryFolder" => "ライブラリフォルダそのものは、読み込まないフォルダにできません";
    EXCLUSION_ALREADY_EXCLUDED = "exclusionAlreadyExcluded" => "すでに読み込まないフォルダです（または、その中のフォルダです）";
    MUSIC_FOLDER_NOT_SET = "musicFolderNotSet" => "音楽フォルダが設定されていません";
    MUSIC_FOLDER_DRIVE_FULL = "musicFolderDriveFull" => "音楽フォルダのドライブの空き容量が足りません";
    IMPORT_NO_MUSIC_FILES = "importNoMusicFiles" => "インポートできる音楽ファイルがありません";
    IMPORT_CHOICE_PENDING = "importChoicePending" => "取り込み方（参照かコピーか）を選んでいるフォルダがあります。先に選ぶか、やめてから取り込んでください";
    LIBRARY_XML_NO_TRACKS = "libraryXmlNoTracks" => "このファイルには、取り込める曲がありません（iTunes形式のライブラリのXMLを選んでください）";
    BACKUP_FOLDER_IN_APP_DATA = "backupFolderInAppData" => "アプリのデータのフォルダの中は、追加の保存先にできません";
    BACKUP_FOLDER_MISSING = "backupFolderMissing" => "追加の保存先のフォルダが見つかりません（ドライブの接続を確かめてください）";
    LOCATE_FILE_IN_LIBRARY = "locateFileInLibrary" => "選んだファイルは、ほかの曲としてライブラリにあります";
    LOCATE_FILE_UNSUPPORTED = "locateFileUnsupported" => "選んだファイルは、対応している音楽ファイルではありません";
    LOCATE_FILE_ALREADY_FOUND = "locateFileAlreadyFound" => "この曲のファイルは見つかっています";
    CUE_TRACK_READ_ONLY = "cueTrackReadOnly" => "CUEシートの曲は、ファイルを書き換える操作（タグ・アルバムアートの編集、ファイルの整理、形式の変換、音量の解析）に対応していません";
    CUE_TRACK_NOT_LOCATABLE = "cueTrackNotLocatable" => "CUEシートの曲は、ファイルの場所を指定できません。「フォルダから探す」か、CUEシートのあるフォルダの再スキャンで結び付け直してください";
}

/// bindingsへ出す、英語の表示でも理由を出すエラーの文（キー → 日本語の文）
pub fn translatable_errors() -> std::collections::BTreeMap<&'static str, &'static str> {
    TRANSLATABLE_REASONS.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serialize_as_code_and_message() {
        let error = AppError::NotFound("指定されたトラックが見つかりません".to_string());
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["code"], "NOT_FOUND");
        assert_eq!(json["message"], "指定されたトラックが見つかりません");
    }

    /// 利用者向けの文を持つコード
    #[test]
    fn test_serialize_busy_and_unavailable_codes() {
        let busy = serde_json::to_value(AppError::Busy("形式の変換を実行中です".to_string()));
        assert_eq!(busy.unwrap()["code"], "BUSY");
        let unavailable = AppError::Unavailable("デバイスが見つかりません".to_string());
        let json = serde_json::to_value(&unavailable).unwrap();
        assert_eq!(json["code"], "UNAVAILABLE");
        assert_eq!(json["message"], "デバイスが見つかりません");
    }

    /// 操作の名前とSQLiteのエラーを、1つのメッセージにする
    #[test]
    fn test_db_error_names_the_operation() {
        let error = db_error("曲の取得")(rusqlite::Error::QueryReturnedNoRows);
        assert_eq!(
            error,
            AppError::Database(format!(
                "曲の取得に失敗しました: {}",
                rusqlite::Error::QueryReturnedNoRows
            ))
        );
    }

    #[test]
    fn test_display_keeps_message() {
        let error = AppError::Database("クエリの実行に失敗しました: xxx".to_string());
        assert_eq!(error.to_string(), "クエリの実行に失敗しました: xxx");
    }

    /// 英語にする文は、キーも文も重ならず、ほかの文の書き出しにもならない（フロントエンドは、
    /// messageの書き出しで見分ける）
    #[test]
    fn test_translatable_reasons_can_be_told_apart() {
        for (index, (key, text)) in TRANSLATABLE_REASONS.iter().enumerate() {
            assert!(!text.is_empty());
            for (other_key, other_text) in &TRANSLATABLE_REASONS[index + 1..] {
                assert_ne!(key, other_key);
                assert!(
                    !text.starts_with(other_text) && !other_text.starts_with(text),
                    "{text} / {other_text}"
                );
            }
        }
        assert_eq!(translatable_errors().len(), TRANSLATABLE_REASONS.len());
    }
}
