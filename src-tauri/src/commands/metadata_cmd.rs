//! メタデータ編集関連コマンド
//!
//! メタデータ（タイトルなど）と評価は、音楽ファイルのタグを正とする。編集は常にファイルへ
//! 書き込み、データベースには同じ値を記録する（一覧・検索のため）。ファイルへ書き込めない
//! 場合はエラーにし、データベースも変えない。

use super::import::create_track_from_file;
use super::organize::{KeepOrganizedResult, keep_music_folder_organized};
use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::library::{get_default_title, to_count};
use crate::metadata::{TagEdit, TagField, undo_file_edit, update_file_metadata, validate_metadata};
use crate::models::{Metadata, Track};
use crate::multi_value;
use crate::quit_guard::{self, Work};
use crate::state::AppState;
use crate::tag_history::{
    TagHistory, TagWriteEntry, TagWriteKind, TagWriteRecorder, TagWriteSummary, TrackTagEdit,
};
use crate::validation::{validate_string_length, validate_track_id};
use std::path::Path;
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event;

/// 1回のトランザクションで書き込むトラック数（インポートと同じ）
const BATCH_SIZE: usize = 50;

/// メタデータの内容と各フィールドの長さをまとめてバリデーション
/// コメントの長さの上限（文字数）
const MAX_COMMENT_LENGTH: usize = 2_000;

/// 歌詞の長さの上限（文字数）
const MAX_LYRICS_LENGTH: usize = 50_000;

/// 入力を、ファイルから読み直した時と同じ値にそろえる（データベースに、同じ値を記録するため）
///
/// - アーティスト・ジャンル・作曲者: 複数の値の形にする（`A ;B` → `A; B`。`multi_value::display`）。
///   複数の値でない入力は、そのまま
/// - 年: 発売日があれば、その年にする（同じタグの項目のため。ADR-185）
fn normalize_metadata(mut metadata: Metadata) -> Metadata {
    for value in [
        &mut metadata.artist,
        &mut metadata.genre,
        &mut metadata.composer,
    ] {
        if let Some(text) = value
            && text.contains(multi_value::SEPARATOR)
        {
            *text = multi_value::join(&multi_value::split(text));
        }
    }
    if let Some(date) = &metadata.release_date {
        metadata.year = date.get(..4).and_then(|year| year.parse().ok());
    }
    metadata
}

pub(super) fn validate_metadata_input(metadata: &Metadata) -> AppResult<()> {
    validate_metadata(metadata)?;
    validate_string_length(&metadata.title, "タイトル", 255)?;
    validate_string_length(&metadata.artist, "アーティスト", 255)?;
    validate_string_length(&metadata.album, "アルバム", 255)?;
    validate_string_length(&metadata.genre, "ジャンル", 100)?;
    validate_string_length(&metadata.album_artist, "アルバムアーティスト", 255)?;
    validate_string_length(&metadata.composer, "作曲者", 255)?;
    validate_string_length(&metadata.grouping, "グループ", 255)?;
    validate_string_length(&metadata.comment, "コメント", MAX_COMMENT_LENGTH)?;
    validate_string_length(&metadata.lyrics, "歌詞", MAX_LYRICS_LENGTH)?;
    for (value, name) in [
        (&metadata.title_sort, "タイトルの読み"),
        (&metadata.artist_sort, "アーティストの読み"),
        (&metadata.album_sort, "アルバムの読み"),
        (&metadata.album_artist_sort, "アルバムアーティストの読み"),
        (&metadata.lyricist, "作詞者"),
        (&metadata.conductor, "指揮者"),
        (&metadata.remixer, "リミキサー"),
        (&metadata.label, "レーベル"),
        (&metadata.copyright, "著作権"),
        (&metadata.work, "作品名"),
        (&metadata.movement, "楽章名"),
    ] {
        validate_string_length(value, name, 255)?;
    }
    Ok(())
}

/// トラックのタグ（編集画面で扱うすべての項目）を、ファイルから読む
///
/// 作曲者・コメント・歌詞などはデータベースに保存していないため、編集画面を開く時に呼ぶ。
/// ファイルが見つからない・読めない場合はエラー（その曲は、タグを書き込むこともできない）。
#[tauri::command]
pub async fn get_track_tags(track_id: String, state: State<'_, AppState>) -> AppResult<Metadata> {
    validate_track_id(&track_id)?;

    let file_path =
        state.with_db(|db| crate::repository::find_file_path_by_track_id(db, &track_id))?;

    run_blocking(move || crate::metadata::read_file_tags(Path::new(&file_path))).await
}

/// 曲の歌詞を取得（曲と同じ名前の`.lrc`ファイルを優先し、なければ埋め込みの歌詞。どちらもなければnull）
///
/// 時刻付きの歌詞は、LRC形式の文字列のまま返す（解釈はフロントエンドが行う）。
#[tauri::command]
pub async fn get_track_lyrics(
    track_id: String,
    state: State<'_, AppState>,
) -> AppResult<Option<crate::lyrics::TrackLyrics>> {
    validate_track_id(&track_id)?;

    let file_path =
        state.with_db(|db| crate::repository::find_file_path_by_track_id(db, &track_id))?;
    // CUEシートの曲には、歌詞を読まない（曲ごとの歌詞のファイル・タグがない。ADR-123）
    if crate::cue::is_virtual(&file_path) {
        return Ok(None);
    }

    run_blocking(move || crate::lyrics::read_track_lyrics(Path::new(&file_path))).await
}

/// 書き込み後のファイルのサイズと更新日時を取得する
///
/// データベースに記録し、再スキャンで自分の書き込みを変更として検出しないようにする。
pub(super) fn file_state_of(path: &Path) -> (Option<i64>, Option<i64>) {
    (
        crate::library::get_file_size(path).ok(),
        crate::library::get_file_modified_at(path),
    )
}

/// トラックのメタデータを更新（ファイルのタグとデータベース）
///
/// 編集画面のすべての項目を反映する。値のない項目は、タグからも取り除く。
/// 設定「音楽フォルダを整理された状態に保つ」がオンで、音楽フォルダの中の曲なら、保存した後に
/// 書式どおりの場所へ移し直す（ADR-071）。
///
/// @returns 移し直した結果（移し直さない場合はnull）
#[tauri::command]
pub async fn update_track_metadata(
    track_id: String,
    metadata: Metadata,
    app: AppHandle,
) -> AppResult<Option<KeepOrganizedResult>> {
    validate_track_id(&track_id)?;
    validate_metadata_input(&metadata)?;
    super::reject_cue_tracks(&app, std::slice::from_ref(&track_id))?;
    let metadata = normalize_metadata(metadata);

    // ファイルへの書き込み（ファイルI/OのためDBロック外・ブロッキング処理用スレッドで実行）と、
    // データベースへの記録を、同じ曲を書き換えている処理（ラウドネスの解析など）と重ねない
    let writer = app.clone();
    let written_id = track_id.clone();
    let undo_id = run_blocking(move || {
        let state = writer.state::<AppState>();
        let history = writer.state::<TagHistory>();
        let _file = state.lock_track_file(&written_id);
        let file_path =
            state.with_db(|db| crate::repository::find_file_path_by_track_id(db, &written_id))?;
        let path = Path::new(&file_path);
        let edit = update_file_metadata(path, &metadata, true)?;
        let mut recorder = history.recorder(TagWriteKind::Single);
        recorder.push(recorded_edit(&written_id, path, edit));
        let undo_id = recorder.finish();
        let (file_size, file_modified_at) = file_state_of(path);

        // データベースのメタデータと、ファイルのサイズ・更新日時を1つのトランザクションで更新する
        // （片方だけ反映されると、次の再スキャンで自分の書き込みを外部の変更として読み直すため）
        state.with_transaction(|tx| {
            crate::repository::update_track_metadata(tx, &written_id, &metadata)?;
            if let Some(file_size) = file_size {
                crate::repository::set_track_file_state(
                    tx,
                    &written_id,
                    file_size,
                    file_modified_at,
                )?;
            }
            Ok(())
        })?;
        Ok(undo_id)
    })
    .await?;
    notify_tracks_edited(&app, std::slice::from_ref(&track_id));

    // ファイルの移動はブロッキング処理用スレッドで行う
    run_blocking(move || {
        let organized = keep_music_folder_organized(&app, &[track_id]);
        notify_tags_written(&app, undo_id, 1);
        Ok(organized)
    })
    .await
}

/// 書き込めた曲の記録を作る（後から元に戻すため。ADR-178）
pub(super) fn recorded_edit(track_id: &str, path: &Path, edit: TagEdit) -> TrackTagEdit {
    TrackTagEdit {
        track_id: track_id.to_string(),
        file_path: path.to_string_lossy().into_owned(),
        // タイトルのない曲は、ファイル名をタイトルにしている（取り込みと同じ）
        untitled_name: edit.adds_title().then(|| get_default_title(path)),
        edit,
    }
}

/// 編集画面でタグを書き込んだことを、メインウィンドウに知らせる（「元に戻す」の付いた通知を出させる）
///
/// 記録できなかった時（`undo_id`がNone）は、元に戻せないため知らせない。
fn notify_tags_written(app: &AppHandle, undo_id: Option<String>, track_count: u32) {
    let Some(undo_id) = undo_id else { return };
    let event = crate::events::TagsWritten {
        undo_id,
        track_count,
    };
    if let Err(e) = event.emit(app) {
        log::warn!("Failed to emit the tag write event: {}", e);
    }
}

/// タグを書き換えた曲を、ほかのウィンドウ（メインウィンドウの一覧）に知らせる（ADR-094）
fn notify_tracks_edited(app: &AppHandle, track_ids: &[String]) {
    if track_ids.is_empty() {
        return;
    }
    let event = crate::events::TracksEdited {
        track_ids: track_ids.to_vec(),
        album_art: false,
    };
    if let Err(e) = event.emit(app) {
        log::warn!("Failed to emit the tag edit event: {}", e);
    }
}

/// 一括編集の結果
#[derive(Debug, Clone, Default, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BulkUpdateResult {
    /// ファイルとデータベースを更新できたトラック数
    pub updated_count: u32,
    /// 更新できなかったトラック数（ファイルが見つからない・書き込めないなど）
    pub failed_count: u32,
    /// 更新できなかったトラックの理由（ファイルごと）
    pub errors: Vec<String>,
    /// 音楽フォルダの曲を、書式どおりの場所へ移し直した結果（移し直さない場合はnull。ADR-071）
    pub organized: Option<KeepOrganizedResult>,
    /// この書き込みを元に戻すためのID（`undo_tag_write`に渡す。記録できなかった時はnull。ADR-178）
    pub undo_id: Option<String>,
    /// 更新できたトラックのID（移し直す曲を決めるために使う。画面には渡さない）
    #[serde(skip)]
    pub updated_track_ids: Vec<String>,
}

/// 複数トラックのメタデータを一括更新（ファイルのタグとデータベース）
///
/// 値がある項目だけを変える。ファイルへ書き込めなかったトラックは、データベースも変えずに
/// 結果の`errors`へ理由を入れ、残りのトラックの更新を続ける。設定「音楽フォルダを整理された状態に
/// 保つ」がオンなら、更新できた音楽フォルダの中の曲を、書式どおりの場所へ移し直す（`organized`）。
#[tauri::command]
pub async fn update_multiple_tracks_metadata(
    track_ids: Vec<String>,
    metadata: Metadata,
    app: AppHandle,
) -> AppResult<BulkUpdateResult> {
    if track_ids.is_empty() {
        return Err(AppError::Validation(
            "トラックIDが指定されていません".to_string(),
        ));
    }

    // 各トラックIDをバリデーション
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    validate_metadata_input(&metadata)?;
    super::reject_cue_tracks(&app, &track_ids)?;
    let metadata = normalize_metadata(metadata);

    // ファイルの書き込みとバッチ書き込みはブロッキング処理用スレッドで行う
    run_blocking(move || {
        let _work = quit_guard::begin(&app, Work::TagWrite);
        let updates: Vec<(&String, &Metadata)> =
            track_ids.iter().map(|id| (id, &metadata)).collect();
        let mut result = update_each_recorded(&app, TagWriteKind::Bulk, &updates)?;
        notify_tracks_edited(&app, &result.updated_track_ids);
        result.organized = keep_music_folder_organized(&app, &result.updated_track_ids);
        notify_tags_written(&app, result.undo_id.clone(), result.updated_count);
        Ok(result)
    })
    .await
}

/// 曲ごとのメタデータの変更（タグの一括ツール）
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackMetadataChange {
    pub track_id: String,
    /// 変える項目（値がある項目だけを変える。文字列の項目は、空の値で項目を取り除く）
    pub metadata: Metadata,
}

/// 曲ごとに違う値で、メタデータをまとめて更新（ファイルのタグとデータベース）
///
/// タグの一括ツール（ファイル名からの推定・連番の振り直し・検索と置換）が、確認した変更を
/// 書き込むために使う。扱いは`update_multiple_tracks_metadata`と同じで、値がある項目だけを変え、
/// ファイルへ書き込めなかったトラックは結果の`errors`へ理由を入れて残りを続ける。
/// 文字列の項目に空の値を渡すと、その項目をタグから取り除く。音楽フォルダの曲の移し直しも、
/// `update_multiple_tracks_metadata`と同じ。
#[tauri::command]
pub async fn apply_metadata_changes(
    changes: Vec<TrackMetadataChange>,
    app: AppHandle,
) -> AppResult<BulkUpdateResult> {
    if changes.is_empty() {
        return Err(AppError::Validation("変更が指定されていません".to_string()));
    }

    // 1件でも不正な入力があれば、何も書き込まない
    for change in &changes {
        validate_track_id(&change.track_id)?;
        validate_metadata_input(&change.metadata)?;
    }
    let changed_ids: Vec<String> = changes
        .iter()
        .map(|change| change.track_id.clone())
        .collect();
    super::reject_cue_tracks(&app, &changed_ids)?;

    let changes: Vec<TrackMetadataChange> = changes
        .into_iter()
        .map(|change| TrackMetadataChange {
            track_id: change.track_id,
            metadata: normalize_metadata(change.metadata),
        })
        .collect();

    run_blocking(move || {
        let _work = quit_guard::begin(&app, Work::TagWrite);
        let updates: Vec<(&String, &Metadata)> = changes
            .iter()
            .map(|change| (&change.track_id, &change.metadata))
            .collect();
        let mut result = update_each_recorded(&app, TagWriteKind::Tools, &updates)?;
        result.organized = keep_music_folder_organized(&app, &result.updated_track_ids);
        Ok(result)
    })
    .await
}

/// トラックごとのメタデータを書き込み、元に戻すための記録を残す
fn update_each_recorded(
    app: &AppHandle,
    kind: TagWriteKind,
    updates: &[(&String, &Metadata)],
) -> AppResult<BulkUpdateResult> {
    let history = app.state::<TagHistory>();
    let mut recorder = history.recorder(kind);
    let result = update_each_blocking(app.state::<AppState>().inner(), updates, &mut recorder);
    // 途中で失敗しても、ファイルへ書き込んだ曲は戻せるように、先に記録を保存する
    let undo_id = recorder.finish();
    result.map(|result| BulkUpdateResult { undo_id, ..result })
}

/// 一括編集・タグの一括ツールの本体（同期処理）: トラックごとのメタデータを書き込む
fn update_each_blocking(
    state: &AppState,
    updates: &[(&String, &Metadata)],
    recorder: &mut TagWriteRecorder,
) -> AppResult<BulkUpdateResult> {
    let mut result = BulkUpdateResult::default();

    for chunk in updates.chunks(BATCH_SIZE) {
        // 1. ロック外: ファイルへ書き込む（書き込めたトラックだけをデータベースに反映する）
        // （トラックID, メタデータ, ファイルのサイズ, ファイルの更新日時）
        let mut written: Vec<(&String, &Metadata, Option<i64>, Option<i64>)> = Vec::new();

        for &(track_id, metadata) in chunk {
            // 同じ曲を書き換えている処理が終わるまで待つ（1曲ずつ取り、書き込んだら外す）
            let _file = state.lock_track_file(track_id);
            let file_path =
                state.with_db(|db| crate::repository::find_file_path_by_track_id(db, track_id));
            let outcome = file_path.and_then(|file_path| {
                let path = Path::new(&file_path);
                update_file_metadata(path, metadata, false)
                    .map(|edit| {
                        recorder.push(recorded_edit(track_id, path, edit));
                        file_state_of(path)
                    })
                    .map_err(|e| AppError::Metadata(format!("{}: {}", file_path, e)))
            });
            match outcome {
                Ok((file_size, file_modified_at)) => {
                    written.push((track_id, metadata, file_size, file_modified_at))
                }
                Err(e) => {
                    result.errors.push(e.to_string());
                    result.failed_count += 1;
                }
            }
        }

        recorder.checkpoint();
        if written.is_empty() {
            continue;
        }

        // 2. ロック内: バッチをまとめて書き込む
        state.with_transaction(|tx| {
            let now = crate::datetime::now_rfc3339();
            for (track_id, metadata, file_size, file_modified_at) in &written {
                crate::repository::update_track_metadata_partial(tx, track_id, metadata, &now)?;
                if let Some(file_size) = file_size {
                    crate::repository::set_track_file_state(
                        tx,
                        track_id,
                        *file_size,
                        *file_modified_at,
                    )?;
                }
            }

            Ok(())
        })?;
        result.updated_count += to_count(written.len())?;
        result
            .updated_track_ids
            .extend(written.iter().map(|(track_id, ..)| (*track_id).clone()));
    }

    Ok(result)
}

/// タグを元に戻せなかった理由
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TagUndoFailureReason {
    /// 書き込みの後に、値が変わっていた（`fields`の項目。ほかの項目は戻した）
    Changed,
    /// 曲がライブラリにない
    NotInLibrary,
    /// ファイルが見つからない
    FileMissing,
    /// ファイルを読めない・書き込めない（`detail`に理由）
    WriteFailed,
}

/// 元に戻せなかった曲（または、その一部の項目）
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TagUndoFailure {
    pub file_path: String,
    pub reason: TagUndoFailureReason,
    pub fields: Vec<TagField>,
    pub detail: Option<String>,
}

/// タグの書き込みを元に戻した結果
#[derive(Debug, Clone, Default, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TagUndoResult {
    /// 1つ以上の項目を元に戻せた曲の数
    pub restored_count: u32,
    /// 戻せなかった曲・項目
    pub failures: Vec<TagUndoFailure>,
    /// 音楽フォルダの曲を、書式どおりの場所へ移し直した結果（移し直さない場合はnull。ADR-071）
    pub organized: Option<KeepOrganizedResult>,
    #[serde(skip)]
    pub restored_track_ids: Vec<String>,
}

/// タグの書き込みの記録の一覧（新しい順。直近の10回分。ADR-178）
#[tauri::command]
pub async fn get_tag_write_history(app: AppHandle) -> AppResult<Vec<TagWriteSummary>> {
    run_blocking(move || Ok(app.state::<TagHistory>().list())).await
}

/// 記録したタグの書き込みを、元に戻す（ADR-178）
///
/// 今の値が、書き込んだ値と同じ項目だけを戻す。書き込みの後に変わった項目・戻せなかった曲は、
/// 結果の`failures`で返し、記録に残す（後から、もう一度戻せる）。元に戻した書き込みも記録する。
/// 一覧の更新は、呼び出したメインウィンドウが行う。
#[tauri::command]
pub async fn undo_tag_write(id: String, app: AppHandle) -> AppResult<TagUndoResult> {
    run_blocking(move || {
        let _work = quit_guard::begin(&app, Work::TagWrite);
        let mut result = undo_tag_write_blocking(
            app.state::<AppState>().inner(),
            app.state::<TagHistory>().inner(),
            &id,
        )?;
        result.organized = keep_music_folder_organized(&app, &result.restored_track_ids);
        Ok(result)
    })
    .await
}

/// `undo_tag_write`の本体（同期処理）
fn undo_tag_write_blocking(
    state: &AppState,
    history: &TagHistory,
    id: &str,
) -> AppResult<TagUndoResult> {
    let _undoing = history.begin_undo();
    let entry = history.load(id)?;
    let mut recorder = history.recorder(TagWriteKind::Undo);
    let mut result = TagUndoResult::default();
    let mut remaining = Vec::new();

    // 同じ曲が2回入っていても元へ戻るように、書き込んだ順の逆に戻す
    for record in entry.tracks.iter().rev() {
        let (kept, failure) = undo_track(state, record, &mut recorder, &mut result);
        remaining.extend(kept);
        result.failures.extend(failure);
        recorder.checkpoint();
    }

    remaining.reverse();
    let remaining = TagWriteEntry {
        tracks: remaining,
        ..entry
    };
    history.finish_undo(recorder, id, remaining);
    Ok(result)
}

/// 1曲の書き込みを元に戻す（記録に残す分と、戻せなかった理由を返す）
fn undo_track(
    state: &AppState,
    record: &TrackTagEdit,
    recorder: &mut TagWriteRecorder,
    result: &mut TagUndoResult,
) -> (Option<TrackTagEdit>, Option<TagUndoFailure>) {
    let track_id = &record.track_id;
    let failure = |file_path: &str, reason, fields, detail| {
        Some(TagUndoFailure {
            file_path: file_path.to_string(),
            reason,
            fields,
            detail,
        })
    };
    let _file = state.lock_track_file(track_id);
    let current = match state.with_db(|db| crate::repository::find_track_by_id(db, track_id)) {
        Ok(track) => track,
        Err(e) => {
            let (reason, detail) = match e {
                AppError::NotFound(_) => (TagUndoFailureReason::NotInLibrary, None),
                e => (TagUndoFailureReason::WriteFailed, Some(e.to_string())),
            };
            return (
                Some(record.clone()),
                failure(&record.file_path, reason, Vec::new(), detail),
            );
        }
    };
    let file_path = current.file_path.as_str();
    let path = Path::new(file_path);
    if !path.exists() {
        let reason = TagUndoFailureReason::FileMissing;
        return (
            Some(record.clone()),
            failure(file_path, reason, Vec::new(), None),
        );
    }
    let undo = match undo_file_edit(path, &record.edit) {
        Ok(undo) => undo,
        Err(e) => {
            let reason = TagUndoFailureReason::WriteFailed;
            return (
                Some(record.clone()),
                failure(file_path, reason, Vec::new(), Some(e.to_string())),
            );
        }
    };

    let kept = undo.remaining.map(|edit| TrackTagEdit {
        edit,
        ..record.clone()
    });
    recorder.push(recorded_edit(track_id, path, undo.edit));
    if !undo.restored.is_empty() {
        // ファイルを読み直して、データベースに反映する（ほかのアプリが変えた項目も、ここでそろう）
        let saved = create_track_from_file(path).and_then(|mut track| {
            if undo.is_untitled {
                let untitled = if undo.restored.contains(&TagField::Title) {
                    record.untitled_name.clone()
                } else {
                    current.title.clone()
                };
                track.title = untitled.or(track.title);
            }
            let modified_at = crate::library::get_file_modified_at(path);
            state.with_transaction(|tx| {
                crate::repository::update_track_by_file_path(tx, &track, modified_at)
            })
        });
        result.restored_count += 1;
        result.restored_track_ids.push(track_id.clone());
        if let Err(e) = saved {
            // ファイルは戻っている（次の再スキャンで反映される）
            let reason = TagUndoFailureReason::WriteFailed;
            return (
                kept,
                failure(file_path, reason, Vec::new(), Some(e.to_string())),
            );
        }
    }
    let changed = (!undo.changed.is_empty())
        .then(|| failure(file_path, TagUndoFailureReason::Changed, undo.changed, None))
        .flatten();
    (kept, changed)
}

/// メタデータ更新の結果
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RefreshMetadataResult {
    pub updated_count: i32,
    pub skipped_count: i32,
    pub error_count: i32,
    pub errors: Vec<String>,
}

/// ライブラリ全体のメタデータを更新
///
/// 全トラックのファイルを読み直し、タグの内容（タイトルなど・評価・トラック番号・
/// ReplayGain）と長さなどをデータベースに反映する。お気に入り・再生回数は変えない。
#[tauri::command]
pub async fn refresh_library_metadata(app: AppHandle) -> AppResult<RefreshMetadataResult> {
    // 全ファイルの読み取りとバッチ書き込みはブロッキング処理用スレッドで行う
    run_blocking(move || refresh_library_metadata_blocking(app.state::<AppState>().inner())).await
}

/// `refresh_library_metadata`の本体（同期処理）
///
/// 再スキャン・インポートと同じ曲を同時に書き換えないよう、終わるまで待ってから始める。
fn refresh_library_metadata_blocking(state: &AppState) -> AppResult<RefreshMetadataResult> {
    let _scan = state.lock_library_scan();
    let mut updated_count = 0;
    let mut skipped_count = 0;
    let mut error_count = 0;
    let mut errors = Vec::new();

    // 全トラックのファイルパスを取得
    let tracks = state.with_db(|db| crate::repository::find_track_paths(db))?;

    let total_tracks = tracks.len();
    log::info!("Starting metadata update: {} tracks", total_tracks);

    // バッチ処理で更新
    //
    // ファイル読み取り（メタデータ抽出）はDBロックの外で行い、
    // ロックはバッチ単位の書き込みの間だけ保持する。
    for (batch_idx, chunk) in tracks.chunks(BATCH_SIZE).enumerate() {
        // 1. ロック外: ファイルからトラック情報を読み直す
        // （トラック, ファイルの更新日時）
        let mut pending: Vec<(Track, Option<i64>)> = Vec::new();

        for (_, file_path) in chunk {
            let path = Path::new(file_path);

            // ファイルが存在しない場合はスキップ
            if !path.exists() {
                skipped_count += 1;
                continue;
            }

            match create_track_from_file(path) {
                Ok(track) => pending.push((track, crate::library::get_file_modified_at(path))),
                Err(e) => {
                    errors.push(format!("{}: {}", file_path, e));
                    error_count += 1;
                }
            }
        }

        // 2. ロック内: バッチをまとめて書き込む
        if !pending.is_empty() {
            state.with_transaction(|tx| {
                for (track, modified_at) in &pending {
                    match crate::repository::update_track_by_file_path(tx, track, *modified_at) {
                        Ok(()) => updated_count += 1,
                        Err(e) => {
                            errors.push(format!("{}: DB更新失敗 - {}", track.file_path, e));
                            error_count += 1;
                        }
                    }
                }

                Ok(())
            })?;
        }

        let processed = batch_idx * BATCH_SIZE + chunk.len();
        log::info!(
            "Metadata update progress: {}/{} tracks processed",
            processed,
            total_tracks
        );
    }

    log::info!(
        "Metadata update finished: updated={}, skipped={}, errors={}",
        updated_count,
        skipped_count,
        error_count
    );

    // フォルダの画像・歌詞ファイルの有無も、確かめ直す（失敗しても、曲の更新は済んでいる）
    if let Err(e) = crate::sidecar::refresh(state, |_| true) {
        log::warn!("Failed to check folder images and lyrics files: {}", e);
    }

    if updated_count > 0 {
        // ファイルの画像が差し替わった可能性があるため、アルバムアートを読み直させる
        state.clear_album_art_cache();
    }

    Ok(RefreshMetadataResult {
        updated_count,
        skipped_count,
        error_count,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_metadata_joins_multiple_values() {
        let input = Metadata {
            title: Some("A ;B".to_string()),
            artist: Some("A ;B;; A".to_string()),
            genre: Some(" Rock".to_string()),
            composer: Some("C;D".to_string()),
            album: Some("X;Y".to_string()),
            ..Default::default()
        };
        let normalized = normalize_metadata(input);
        // 複数の値を持てる項目だけ、その形にそろえる（複数の値でない入力は、そのまま）
        assert_eq!(normalized.artist.as_deref(), Some("A; B"));
        assert_eq!(normalized.composer.as_deref(), Some("C; D"));
        assert_eq!(normalized.genre.as_deref(), Some(" Rock"));
        assert_eq!(normalized.title.as_deref(), Some("A ;B"));
        assert_eq!(normalized.album.as_deref(), Some("X;Y"));
        // `;`だけの入力は、空（項目を取り除く指定）になる
        let empty = normalize_metadata(Metadata {
            genre: Some(" ; ".to_string()),
            ..Default::default()
        });
        assert_eq!(empty.genre.as_deref(), Some(""));
    }

    /// 年は、発売日（同じタグの項目）の年にそろえる
    #[test]
    fn test_normalize_metadata_takes_the_year_from_the_release_date() {
        let normalized = normalize_metadata(Metadata {
            year: Some(2020),
            release_date: Some("1999-05-03".to_string()),
            ..Default::default()
        });
        assert_eq!(normalized.year, Some(1999));

        let year_only = normalize_metadata(Metadata {
            year: Some(2020),
            ..Default::default()
        });
        assert_eq!(year_only.year, Some(2020));
    }

    /// 実際のファイルとDBを持つ、曲ごとの書き込みのテスト用の状態
    struct Fixture {
        state: AppState,
        dir: std::path::PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let conn = crate::db::open_in_memory();
            let dir =
                std::env::temp_dir().join(format!("muspice-meta-cmd-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self {
                state: AppState::new(conn),
                dir,
            }
        }

        /// 音楽ファイルを作り、ライブラリに登録する（`exists`がfalseなら、登録だけする）
        fn add_track(&self, id: &str, exists: bool) -> std::path::PathBuf {
            let path = self.dir.join(format!("{id}.wav"));
            if exists {
                crate::metadata::test_images::write_wav(&path);
            }
            self.state
                .with_db(|db| {
                    let track = crate::models::Track {
                        title: Some(id.to_string()),
                        artist: Some("元のアーティスト".to_string()),
                        genre: Some("Rock".to_string()),
                        format: "wav".to_string(),
                        ..crate::test_support::track(id, &path)
                    };
                    // ファイルの更新日時を、実際のファイルと違う値で記録しておく
                    crate::repository::insert_track(db, &track, Some(1))
                })
                .unwrap();
            path
        }

        fn track(&self, id: &str) -> Track {
            self.state
                .with_db(|db| crate::repository::find_track_by_id(db, id))
                .unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// 記録を残さずに（保存しない記録へ）書き込む
    fn write_each(
        state: &AppState,
        updates: &[(&String, &Metadata)],
    ) -> AppResult<BulkUpdateResult> {
        let history = TagHistory::new(std::env::temp_dir().join("muspice-unused-tag-history"));
        update_each_blocking(state, updates, &mut history.recorder(TagWriteKind::Bulk))
    }

    /// 同じ曲を書き換えている処理（ラウドネスの解析など）があれば、終わるまで待ってから書く
    #[test]
    fn test_update_each_waits_for_another_writer_of_the_same_track() {
        let fixture = Fixture::new();
        let path = fixture.add_track("a", true);
        let id = "a".to_string();
        let metadata = Metadata {
            title: Some("Edited".to_string()),
            ..Metadata::default()
        };
        let (sender, done) = std::sync::mpsc::channel();

        std::thread::scope(|scope| {
            let writing = fixture.state.lock_track_file("a");
            let (state, id, metadata) = (&fixture.state, &id, &metadata);
            scope.spawn(move || {
                write_each(state, &[(id, metadata)]).unwrap();
                sender.send(()).unwrap();
            });
            // 印を持っている間は、ファイルを読まずに待つ
            assert!(
                done.recv_timeout(std::time::Duration::from_millis(200))
                    .is_err()
            );
            assert_eq!(crate::metadata::read_file_tags(&path).unwrap().title, None);
            drop(writing);
            done.recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
        });
        assert_eq!(
            crate::metadata::read_file_tags(&path)
                .unwrap()
                .title
                .as_deref(),
            Some("Edited")
        );
        assert_eq!(fixture.track("a").title.as_deref(), Some("Edited"));
    }

    /// 曲ごとに違う値を、ファイルのタグとDBへ書き込む（値のある項目だけを変える）
    #[test]
    fn test_update_each_writes_different_values_per_track() {
        let fixture = Fixture::new();
        let a = fixture.add_track("a", true);
        let b = fixture.add_track("b", true);
        let id_a = "a".to_string();
        let id_b = "b".to_string();
        let change_a = Metadata {
            title: Some("曲A".to_string()),
            track_number: Some(1),
            track_total: Some(2),
            ..Default::default()
        };
        let change_b = Metadata {
            title: Some("曲B".to_string()),
            track_number: Some(2),
            track_total: Some(2),
            // 空の値は、その項目を取り除く
            genre: Some(String::new()),
            ..Default::default()
        };

        let result = write_each(&fixture.state, &[(&id_a, &change_a), (&id_b, &change_b)]).unwrap();

        assert_eq!((result.updated_count, result.failed_count), (2, 0));
        // 更新できた曲（音楽フォルダの曲を移し直す対象を決める）
        assert_eq!(result.updated_track_ids, [id_a.clone(), id_b.clone()]);
        let tags_a = crate::metadata::read_file_tags(&a).unwrap();
        assert_eq!(tags_a.title.as_deref(), Some("曲A"));
        assert_eq!(
            (tags_a.track_number, tags_a.track_total),
            (Some(1), Some(2))
        );
        let tags_b = crate::metadata::read_file_tags(&b).unwrap();
        assert_eq!(tags_b.title.as_deref(), Some("曲B"));
        assert_eq!(tags_b.track_number, Some(2));
        assert_eq!(tags_b.genre, None);

        let track_a = fixture.track("a");
        assert_eq!(track_a.title.as_deref(), Some("曲A"));
        assert_eq!(track_a.track_number, Some(1));
        // 渡していない項目は変えない
        assert_eq!(track_a.artist.as_deref(), Some("元のアーティスト"));
        assert_eq!(track_a.genre.as_deref(), Some("Rock"));
        // 書き込み後のファイルのサイズを記録する（再スキャンで変更とみなさない）
        assert_eq!(
            track_a.file_size,
            std::fs::metadata(&a).unwrap().len() as i64
        );
        let track_b = fixture.track("b");
        assert_eq!(track_b.title.as_deref(), Some("曲B"));
        assert_eq!(track_b.genre, None);
    }

    /// ファイルへ書き込めなかったトラックは、DBも変えずに理由を返し、残りを続ける
    #[test]
    fn test_update_each_reports_tracks_that_cannot_be_written() {
        let fixture = Fixture::new();
        fixture.add_track("missing", false);
        fixture.add_track("a", true);
        let ids = [
            "missing".to_string(),
            "a".to_string(),
            "unknown".to_string(),
        ];
        let change = Metadata {
            title: Some("新しいタイトル".to_string()),
            ..Default::default()
        };
        let updates: Vec<(&String, &Metadata)> = ids.iter().map(|id| (id, &change)).collect();

        let result = write_each(&fixture.state, &updates).unwrap();

        assert_eq!((result.updated_count, result.failed_count), (1, 2));
        assert_eq!(result.updated_track_ids.len(), 1);
        assert!(result.errors[0].contains("missing.wav"));
        assert_eq!(fixture.track("a").title.as_deref(), Some("新しいタイトル"));
        assert_eq!(fixture.track("missing").title.as_deref(), Some("missing"));
    }

    /// 記録を残して書き込み、元に戻すためのIDを返す
    fn write_recorded(
        fixture: &Fixture,
        history: &TagHistory,
        updates: &[(&str, Metadata)],
    ) -> String {
        let updates: Vec<(String, &Metadata)> = updates
            .iter()
            .map(|(id, metadata)| (id.to_string(), metadata))
            .collect();
        let updates: Vec<(&String, &Metadata)> = updates
            .iter()
            .map(|(id, metadata)| (id, *metadata))
            .collect();
        let mut recorder = history.recorder(TagWriteKind::Tools);
        let result = update_each_blocking(&fixture.state, &updates, &mut recorder).unwrap();
        assert_eq!(result.failed_count, 0);
        recorder.finish().expect("the write should be recorded")
    }

    fn title(title: &str) -> Metadata {
        Metadata {
            title: Some(title.to_string()),
            ..Metadata::default()
        }
    }

    fn file_title(path: &Path) -> Option<String> {
        crate::metadata::read_file_tags(path).unwrap().title
    }

    /// 書き込みを元に戻すと、ファイルのタグと一覧の値が戻り、戻した操作も記録に残る
    #[test]
    fn test_undo_restores_files_and_library() {
        let fixture = Fixture::new();
        let history = TagHistory::new(fixture.dir.join("tag-history"));
        let (a, b) = (fixture.add_track("a", true), fixture.add_track("b", true));
        let original = Metadata {
            artist: Some("A; B".to_string()),
            genre: Some("Rock".to_string()),
            track_number: Some(3),
            track_total: Some(12),
            ..title("元のタイトル")
        };
        write_recorded(&fixture, &history, &[("a", original.clone())]);
        let change = Metadata {
            artist: Some("C".to_string()),
            genre: Some(String::new()),
            track_number: Some(1),
            track_total: Some(2),
            ..title("新しいタイトル")
        };
        let id = write_recorded(&fixture, &history, &[("a", change.clone()), ("b", change)]);
        assert_eq!(history.list()[0].track_count, 2);

        let result = undo_tag_write_blocking(&fixture.state, &history, &id).unwrap();

        assert_eq!(result.restored_count, 2);
        assert!(result.failures.is_empty());
        assert_eq!(result.restored_track_ids.len(), 2);
        assert_eq!(crate::metadata::read_file_tags(&a).unwrap(), original);
        assert_eq!(
            crate::metadata::read_file_tags(&b).unwrap(),
            Metadata::default()
        );
        let track = fixture.track("a");
        assert_eq!(track.title.as_deref(), Some("元のタイトル"));
        assert_eq!(track.artist.as_deref(), Some("A; B"));
        assert_eq!(track.genre.as_deref(), Some("Rock"));
        assert_eq!(track.track_number, Some(3));
        // 書き込み後のファイルのサイズを記録する（再スキャンで変更とみなさない）
        assert_eq!(track.file_size, std::fs::metadata(&a).unwrap().len() as i64);
        // タイトルのなかった曲は、ファイル名のタイトルに戻る
        assert_eq!(fixture.track("b").title.as_deref(), Some("b"));

        // 戻した記録は消え、戻した操作の記録が残る。それを戻すと、やり直しになる
        assert!(matches!(
            undo_tag_write_blocking(&fixture.state, &history, &id),
            Err(AppError::NotFound(_))
        ));
        let latest = history.list().swap_remove(0);
        assert_eq!((latest.kind, latest.track_count), (TagWriteKind::Undo, 2));
        undo_tag_write_blocking(&fixture.state, &history, &latest.id).unwrap();
        assert_eq!(file_title(&a).as_deref(), Some("新しいタイトル"));
        assert_eq!(fixture.track("b").artist.as_deref(), Some("C"));
    }

    /// 書き込みの後にファイルが移っていても（音楽フォルダの自動の整理）、IDで見つけて戻す
    #[test]
    fn test_undo_finds_moved_files_by_id() {
        let fixture = Fixture::new();
        let history = TagHistory::new(fixture.dir.join("tag-history"));
        let old = fixture.add_track("a", true);
        let id = write_recorded(&fixture, &history, &[("a", title("New"))]);
        let moved = fixture.dir.join("01 New.wav");
        std::fs::rename(&old, &moved).unwrap();
        fixture
            .state
            .with_db(|db| {
                db.execute(
                    "UPDATE tracks SET file_path = ?1 WHERE id = 'a'",
                    [moved.to_str().unwrap()],
                )
                .map_err(crate::error::db_error("テスト"))
            })
            .unwrap();
        // 元の場所には、別の曲のファイルがある
        crate::metadata::test_images::write_wav(&old);
        let other = std::fs::read(&old).unwrap();

        let result = undo_tag_write_blocking(&fixture.state, &history, &id).unwrap();

        assert_eq!(result.restored_count, 1);
        assert_eq!(file_title(&moved), None);
        assert_eq!(std::fs::read(&old).unwrap(), other);
        // 移った後のファイル名（`01 New`）でなく、書き込む前のタイトルに戻る
        assert_eq!(fixture.track("a").title.as_deref(), Some("a"));
    }

    /// 戻せなかった曲・項目は、理由を返して記録に残し、後からもう一度戻せる
    #[test]
    fn test_undo_reports_and_keeps_what_was_not_restored() {
        let fixture = Fixture::new();
        let history = TagHistory::new(fixture.dir.join("tag-history"));
        let a = fixture.add_track("a", true);
        let missing = fixture.add_track("missing", true);
        let removed = fixture.add_track("removed", true);
        let broken = fixture.add_track("broken", true);
        let change = Metadata {
            album: Some("アルバム".to_string()),
            ..title("New")
        };
        let id = write_recorded(
            &fixture,
            &history,
            &["a", "missing", "removed", "broken"].map(|id| (id, change.clone())),
        );
        // 書き込みの後の、ほかの変更
        write_recorded(&fixture, &history, &[("a", title("Later"))]);
        let elsewhere = fixture.dir.join("elsewhere.bin");
        std::fs::rename(&missing, &elsewhere).unwrap();
        let broken_bytes = std::fs::read(&broken).unwrap();
        std::fs::write(&broken, b"not a music file").unwrap();
        fixture
            .state
            .with_db(|db| crate::repository::delete_track(db, "removed"))
            .unwrap();

        let result = undo_tag_write_blocking(&fixture.state, &history, &id).unwrap();

        assert_eq!(result.restored_count, 1);
        let failure_of = |path: &Path| {
            result
                .failures
                .iter()
                .find(|failure| Path::new(&failure.file_path) == path)
                .unwrap()
        };
        assert_eq!(result.failures.len(), 4);
        assert_eq!(failure_of(&a).reason, TagUndoFailureReason::Changed);
        assert_eq!(failure_of(&a).fields, [TagField::Title]);
        assert_eq!(
            failure_of(&missing).reason,
            TagUndoFailureReason::FileMissing
        );
        assert_eq!(
            failure_of(&removed).reason,
            TagUndoFailureReason::NotInLibrary
        );
        assert_eq!(
            failure_of(&broken).reason,
            TagUndoFailureReason::WriteFailed
        );
        assert!(failure_of(&broken).detail.is_some());
        // 後から変えたタイトルは残り、変えていないアルバムだけが戻る
        let tags = crate::metadata::read_file_tags(&a).unwrap();
        assert_eq!((tags.title.as_deref(), tags.album), (Some("Later"), None));
        assert_eq!(fixture.track("a").title.as_deref(), Some("Later"));
        // ライブラリにない曲のファイルには触れない
        assert_eq!(file_title(&removed).as_deref(), Some("New"));

        // ファイルが戻った後は、残りを戻せる（`a`のアルバムは、もう記録にない）
        let entry = history.load(&id).unwrap();
        assert_eq!(entry.tracks.len(), 4);
        assert_eq!(entry.tracks[0].edit.changed_fields(), [TagField::Title]);
        std::fs::rename(&elsewhere, &missing).unwrap();
        std::fs::write(&broken, broken_bytes).unwrap();
        let result = undo_tag_write_blocking(&fixture.state, &history, &id).unwrap();
        assert_eq!((result.restored_count, result.failures.len()), (2, 2));
        assert_eq!(file_title(&missing), None);
        assert_eq!(file_title(&broken), None);
    }

    /// 同じ曲を2回書き換えた記録も、最初の値まで戻る
    #[test]
    fn test_undo_goes_back_in_reverse_order() {
        let fixture = Fixture::new();
        let history = TagHistory::new(fixture.dir.join("tag-history"));
        let a = fixture.add_track("a", true);
        write_recorded(&fixture, &history, &[("a", title("T0"))]);
        let id = write_recorded(
            &fixture,
            &history,
            &[("a", title("T1")), ("a", title("T2"))],
        );

        let result = undo_tag_write_blocking(&fixture.state, &history, &id).unwrap();

        assert!(result.failures.is_empty());
        assert_eq!(file_title(&a).as_deref(), Some("T0"));
        // やり直しも、最後の値まで進む
        let redo = history.list().swap_remove(0).id;
        undo_tag_write_blocking(&fixture.state, &history, &redo).unwrap();
        assert_eq!(file_title(&a).as_deref(), Some("T2"));
    }

    /// 記録を保存できない時も、タグの書き込みは行う（元に戻すためのIDだけがない）
    #[test]
    fn test_tags_are_written_even_if_the_history_cannot_be_saved() {
        let fixture = Fixture::new();
        let blocked = fixture.dir.join("blocked");
        std::fs::write(&blocked, "a file, not a folder").unwrap();
        let history = TagHistory::new(blocked);
        let a = fixture.add_track("a", true);
        let (id, change) = ("a".to_string(), title("New"));

        let mut recorder = history.recorder(TagWriteKind::Bulk);
        let result =
            update_each_blocking(&fixture.state, &[(&id, &change)], &mut recorder).unwrap();

        assert_eq!((result.updated_count, result.failed_count), (1, 0));
        assert_eq!(recorder.finish(), None);
        assert_eq!(file_title(&a).as_deref(), Some("New"));
    }

    /// ファイルから読み直した後は、アルバムアートのキャッシュを消す
    #[test]
    fn test_refresh_library_metadata_clears_album_art_cache() {
        let fixture = Fixture::new();
        let a = fixture.add_track("a", true);
        fixture.add_track("missing", false);
        // キャッシュに記録させる
        crate::album_art::picture_for_track(&fixture.state, "a", &a.to_string_lossy());
        let cached = || fixture.state.album_art_cache.lock().unwrap().get("a");
        assert!(cached().is_some());

        let result = refresh_library_metadata_blocking(&fixture.state).unwrap();

        assert_eq!((result.updated_count, result.skipped_count), (1, 1));
        assert!(cached().is_none());
    }

    /// 再スキャン・インポートの途中は、終わるまで待ってから読み直す
    #[test]
    fn test_refresh_library_metadata_waits_for_library_scan() {
        let fixture = Fixture::new();
        fixture.add_track("a", true);

        std::thread::scope(|scope| {
            let scan = fixture.state.lock_library_scan();
            let refresh = scope.spawn(|| refresh_library_metadata_blocking(&fixture.state));
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert!(!refresh.is_finished(), "スキャンの途中に読み直している");

            drop(scan);
            let result = refresh.join().unwrap().unwrap();
            assert_eq!(result.updated_count, 1);
        });
    }
}
