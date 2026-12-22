//! アプリケーション共通のエラー型
//!
//! Tauriコマンドの戻り値として `{ code, message }` 形式でシリアライズされ、
//! フロントエンド（`src/lib/stores/error.svelte.ts`）はcodeでエラーを分類する。
//! messageはユーザー向けの日本語メッセージを保持する。
//!
//! フロントエンドがmessageをそのまま出すのは、利用者向けに書いた文だけを持つコード
//! （`NOT_FOUND`・`VALIDATION`・`BUSY`・`UNAVAILABLE`）。ほかのコードのmessageは、OSやSQLiteの
//! エラーを含むことがあるため、コードごとの汎用の文に置き換える（messageはログに残る）。
//! 利用者が読んで動ける理由（何が実行中か・デバイスが外れた）は、`Lock`・`Io`ではなく
//! `Busy`・`Unavailable`で返す。

use serde::Serialize;
use thiserror::Error;

/// アプリケーション全体で使用するエラー型
///
/// serdeのadjacently tagged表現により `{ "code": "LOCK", "message": "..." }`
/// 形式でシリアライズされる。specta::Typeによりコードのリテラル型union
/// としてTypeScriptへエクスポートされる。
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, specta::Type)]
#[serde(tag = "code", content = "message", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppError {
    /// ロック取得の失敗（DBロック・ステートロック）
    #[error("{0}")]
    Lock(String),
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
    /// （`Lock`は、ロックを取れなかったなどの技術的な失敗で、汎用の文になる）。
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

    #[test]
    fn test_serialize_lock_code() {
        let error = AppError::Lock("データベースロックの取得に失敗しました".to_string());
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["code"], "LOCK");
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
}
