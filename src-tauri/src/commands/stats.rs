//! お気に入り・レーティング・再生統計コマンド

use super::metadata_cmd::file_state_of;
use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::metadata::{update_file_rating, validate_rating};
use crate::models::{
    PlayCountUpdate, PlayHistoryEntry, PlayHistoryId, PlayStats, PlayStatsChange, RemovedPlays,
    Track,
};
use crate::state::AppState;
use crate::validation::validate_track_id;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State};

/// トラックをお気に入りにする・お気に入りから外す（複数のトラックをまとめて指定できる）
///
/// お気に入りはタグに持てないため、データベースだけに保存する。
/// 見つからないトラックがある場合は`NOT_FOUND`で、1曲も変えない。
#[tauri::command]
pub async fn set_favorite(
    track_ids: Vec<String>,
    favorite: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> AppResult<()> {
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    state.with_db(|db| crate::repository::set_tracks_favorite(db, &track_ids, favorite))?;
    crate::tray::refresh_favorite(&app);
    Ok(())
}

/// 評価を設定した結果（ADR-176）
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SetRatingResult {
    /// 評価を付けられたトラックのID（画面は、この曲の評価だけを書き換える）
    ///
    /// 処理の途中で、同じ曲に別の評価を付け直した場合、その曲は入らない（後から付けた方の結果に入る）。
    pub updated_track_ids: Vec<String>,
    /// 評価を付けられなかったトラックと、その理由
    pub failed_tracks: Vec<RatingFailure>,
}

/// 評価を付けられなかったトラック
#[derive(Debug, Clone, PartialEq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RatingFailure {
    pub track_id: String,
    pub error: AppError,
    /// 付け直す前の処理が書いた、今の評価（画面の評価を、これに合わせる）
    ///
    /// 同じ曲に先に付けていた処理が終わる前に付け直し、それが失敗した時だけ入る。先の処理の結果には
    /// この曲が入らないため、書いた評価を、こちらで返す。
    pub current_rating: Option<i32>,
}

/// 評価を設定（ファイルのタグへ書き込み、同じ値をデータベースに記録する。複数のトラックをまとめて指定できる）
///
/// `rating`は半分の星の単位（0〜10。0は評価を外す。7は星3.5。ADR-082）。
/// ファイルへ書き込めなかったトラックは、データベースも変えずに結果の`failedTracks`へ理由を入れ、
/// 残りのトラックを続ける。IDと評価の値が不正な場合は、1曲も変えずにエラーにする。
#[tauri::command]
pub async fn set_rating(
    track_ids: Vec<String>,
    rating: i32,
    app: AppHandle,
) -> AppResult<SetRatingResult> {
    if track_ids.is_empty() {
        return Err(AppError::Validation(
            "トラックIDが指定されていません".to_string(),
        ));
    }
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }
    validate_rating(rating)?;

    // 受け付けた順を、処理を始める前に記録する（ブロッキング処理用スレッドが始まる順は決まっていない）
    let request = RatingRequest::begin(&RATING_REQUESTS, track_ids);
    // ファイルへの書き込みはDBロックの外・ブロッキング処理用スレッドで行う
    run_blocking(move || {
        Ok(rate_tracks(
            app.state::<AppState>().inner(),
            request,
            rating,
        ))
    })
    .await
}

/// 受け付けた評価の番号（曲ごとに、最後のものだけを持つ）
struct RatingRequests {
    last_number: u64,
    latest: BTreeMap<String, u64>,
}

impl RatingRequests {
    const fn new() -> Self {
        Self {
            last_number: 0,
            latest: BTreeMap::new(),
        }
    }
}

static RATING_REQUESTS: Mutex<RatingRequests> = Mutex::new(RatingRequests::new());

/// 1回の`set_rating`で評価を付ける曲
///
/// 多くの曲にまとめて付けている間に、その中の1曲へ別の評価を付け直すと、後から付けた方が先に
/// 書き終わり、まとめて付けている方が、後からその曲を古い評価で上書きしてしまう。曲ごとに、
/// 最後に受け付けた評価だけを書くために、番号で見分ける。破棄すると、自分の番号を片付ける。
struct RatingRequest<'a> {
    requests: &'a Mutex<RatingRequests>,
    number: u64,
    /// 渡された順（同じIDは1つにする。再生履歴の一覧などで、同じ曲を2回選べる）
    track_ids: Vec<String>,
    /// 先に受け付けた処理が、まだ終わっていなかった曲（その処理の結果には入らなくなる）
    taken_over: HashSet<String>,
}

impl<'a> RatingRequest<'a> {
    fn begin(requests: &'a Mutex<RatingRequests>, mut track_ids: Vec<String>) -> Self {
        let mut seen = HashSet::new();
        track_ids.retain(|track_id| seen.insert(track_id.clone()));

        let mut locked = lock_requests(requests);
        locked.last_number += 1;
        let number = locked.last_number;
        let mut taken_over = HashSet::new();
        for track_id in &track_ids {
            if locked.latest.insert(track_id.clone(), number).is_some() {
                taken_over.insert(track_id.clone());
            }
        }
        drop(locked);
        Self {
            requests,
            number,
            track_ids,
            taken_over,
        }
    }

    /// この曲の評価を、後から付け直していないか
    fn is_latest(&self, track_id: &str) -> bool {
        lock_requests(self.requests).latest.get(track_id) == Some(&self.number)
    }
}

impl Drop for RatingRequest<'_> {
    fn drop(&mut self) {
        let mut locked = lock_requests(self.requests);
        for track_id in &self.track_ids {
            if locked.latest.get(track_id) == Some(&self.number) {
                locked.latest.remove(track_id);
            }
        }
    }
}

/// 番号の表のロックを取る（途中でパニックしたスレッドがあっても続ける。ADR-158）
fn lock_requests(requests: &Mutex<RatingRequests>) -> MutexGuard<'_, RatingRequests> {
    requests
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `set_rating`の本体（同期処理）: 1曲ずつ評価を付け、付けられなかった曲があっても残りを続ける
fn rate_tracks(state: &AppState, request: RatingRequest<'_>, rating: i32) -> SetRatingResult {
    let mut result = SetRatingResult::default();
    for track_id in &request.track_ids {
        // 同じ曲を書き換えている処理（ラウドネスの解析など）とは、DBへの記録まで重ねない
        // （1曲ずつ取り、記録したら外す）
        let _file = state.lock_track_file(track_id);
        if !request.is_latest(track_id) {
            continue;
        }
        match rate_track(state, track_id, rating) {
            Ok(()) => result.updated_track_ids.push(track_id.clone()),
            Err(error) => {
                log::warn!("Failed to set the rating of a track: {}", error);
                let current_rating = if request.taken_over.contains(track_id) {
                    state
                        .with_db(|db| crate::repository::find_track_by_id(db, track_id))
                        .ok()
                        .map(|track| track.rating)
                } else {
                    None
                };
                result.failed_tracks.push(RatingFailure {
                    track_id: track_id.clone(),
                    error,
                    current_rating,
                });
            }
        }
    }
    // 書いた後、ほかの曲を書いている間に付け直された曲は、画面に古い評価を反映させない
    result
        .updated_track_ids
        .retain(|track_id| request.is_latest(track_id));
    for failure in &mut result.failed_tracks {
        if !request.is_latest(&failure.track_id) {
            failure.current_rating = None;
        }
    }
    result
}

/// 1曲に評価を付ける（曲のファイルのロックを取ってから呼ぶ）
///
/// ファイルへ書き込めない場合はエラーにし、データベースも変えない。
fn rate_track(state: &AppState, track_id: &str, rating: i32) -> AppResult<()> {
    // CUEシートの曲は、データベースだけに記録する（1つのファイルに複数の曲があるため。ADR-123）
    if state.with_db(|db| crate::repository::is_cue_track(db, track_id))? {
        return state.with_db(|db| crate::repository::set_track_rating(db, track_id, rating));
    }
    let file_path =
        state.with_db(|db| crate::repository::find_file_path_by_track_id(db, track_id))?;
    let path = Path::new(&file_path);
    // 見つからない曲は、OSのエラーの文でなく、利用者が読める理由にする
    if !path.exists() {
        return Err(AppError::NotFound("ファイルが見つかりません".to_string()));
    }
    update_file_rating(path, rating)?;
    // 書き込み後のサイズと更新日時も記録し、再スキャンで自分の書き込みを変更として検出しないようにする
    let (file_size, file_modified_at) = file_state_of(path);

    state.with_transaction(|tx| {
        crate::repository::set_track_rating(tx, track_id, rating)?;
        if let Some(file_size) = file_size {
            crate::repository::set_track_file_state(tx, track_id, file_size, file_modified_at)?;
        }
        Ok(())
    })
}

/// 再生回数をインクリメントし、再生履歴に追加する（新しい再生回数と、最後に再生した日時を返す）
///
/// いつ数えるか（曲の半分か4分を聴いた時）は、フロントエンドの再生コントローラーが決める。
#[tauri::command]
pub async fn increment_play_count(
    track_id: String,
    state: State<'_, AppState>,
) -> AppResult<PlayCountUpdate> {
    validate_track_id(&track_id)?;

    state.with_db(|db| crate::repository::increment_track_play_count(db, &track_id))
}

/// スキップ回数をインクリメントする（新しいスキップ回数を返す）
///
/// いつ数えるか（再生回数に数える前に、別の曲へ移った時）は、フロントエンドの再生コントローラーが決める。
#[tauri::command]
pub async fn increment_skip_count(track_id: String, state: State<'_, AppState>) -> AppResult<i32> {
    validate_track_id(&track_id)?;

    state.with_db(|db| crate::repository::increment_track_skip_count(db, &track_id))
}

/// お気に入りトラック一覧を取得（最近お気に入りにした順。件数の上限はない）
#[tauri::command]
pub async fn get_favorite_tracks(state: State<'_, AppState>) -> AppResult<Vec<Track>> {
    state.with_db(|db| crate::repository::find_favorite_tracks(db))
}

/// 最も再生されたトラック一覧を取得
#[tauri::command]
pub async fn get_most_played_tracks(
    limit: Option<i32>,
    state: State<'_, AppState>,
) -> AppResult<Vec<Track>> {
    let limit = limit.unwrap_or(50);
    state.with_db(|db| crate::repository::find_most_played_tracks(db, limit))
}

/// 再生履歴を取得（新しい順。同じ曲が何度も出る。件数の上限はない）
///
/// 曲の情報は含めない（フロントエンドが、全曲の一覧からトラックIDで引く）。
#[tauri::command]
pub async fn get_play_history(state: State<'_, AppState>) -> AppResult<Vec<PlayHistoryEntry>> {
    state.with_db(|db| crate::repository::find_play_history(db))
}

/// 再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す（複数のトラックを
/// まとめて指定できる。ADR-183）
///
/// 再生履歴は消さない。戻り値を`restore_plays`へ渡すと、元に戻せる。
/// 見つからないトラックがある場合は`NOT_FOUND`で、1曲も変えない。
#[tauri::command]
pub async fn reset_play_counts(
    track_ids: Vec<String>,
    state: State<'_, AppState>,
) -> AppResult<RemovedPlays> {
    for track_id in &track_ids {
        validate_track_id(track_id)?;
    }

    state.with_db(|db| crate::repository::reset_play_stats(db, &track_ids))
}

/// 選んだ再生履歴を消し、その分の再生回数を減らす（その再生を、なかったことにする。ADR-183）
///
/// 戻り値を`restore_plays`へ渡すと、元に戻せる。すでにない履歴は飛ばす。
#[tauri::command]
pub async fn delete_play_history(
    entry_ids: Vec<PlayHistoryId>,
    state: State<'_, AppState>,
) -> AppResult<RemovedPlays> {
    state.with_db(|db| crate::repository::delete_play_history(db, &entry_ids))
}

/// 取り消した再生（再生回数のリセット・再生履歴の削除）を、元に戻す（ADR-183）
///
/// 取り消した後に再生した分は、残して足し合わせる。戻した曲の、変える前と後の値を返す。
#[tauri::command]
pub async fn restore_plays(
    removed: RemovedPlays,
    state: State<'_, AppState>,
) -> AppResult<Vec<PlayStatsChange>> {
    validate_removed_plays(&removed)?;

    state.with_db(|db| crate::repository::restore_plays(db, &removed))
}

/// 再生履歴をすべて消し、消した件数を返す（再生回数と、最後に再生した日時は変えない。ADR-183）
#[tauri::command]
pub async fn clear_play_history(state: State<'_, AppState>) -> AppResult<u32> {
    let deleted = state.with_db(|db| crate::repository::clear_play_history(db))?;
    crate::library::to_count(deleted)
}

/// 元に戻す内容を確かめる（日時は、そのままDBに保存するため、読めない値は受け取らない）
fn validate_removed_plays(removed: &RemovedPlays) -> AppResult<()> {
    let invalid = || AppError::Validation("不正な再生の記録です".to_string());
    let is_stored_date = |value: &str| crate::datetime::parse_stored(value).is_some();
    let is_valid_stats = |stats: &PlayStats| {
        stats.play_count >= 0
            && stats.skip_count >= 0
            && stats.last_played_at.as_deref().is_none_or(is_stored_date)
    };

    for entry in &removed.entries {
        validate_track_id(&entry.track_id)?;
        if !is_stored_date(&entry.played_at) {
            return Err(invalid());
        }
    }
    for change in &removed.changes {
        validate_track_id(&change.track_id)?;
        if !is_valid_stats(&change.before) || !is_valid_stats(&change.after) {
            return Err(invalid());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::extract_all_file_info;
    use crate::models::TrackCue;
    use crate::test_support::{TempDir, track};
    use std::path::PathBuf;
    use std::time::Duration;

    /// 実際のファイルとDBを持つ、評価の書き込みのテスト用の状態
    struct Fixture {
        state: AppState,
        dir: TempDir,
        requests: Mutex<RatingRequests>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                state: AppState::new(crate::db::open_in_memory()),
                dir: TempDir::new(),
                requests: Mutex::new(RatingRequests::new()),
            }
        }

        fn insert(&self, track: &Track) {
            // ファイルの更新日時を、実際のファイルと違う値で記録しておく
            self.state
                .with_db(|db| crate::repository::insert_track(db, track, Some(1)))
                .unwrap();
        }

        /// 音楽ファイルを作り、ライブラリに登録する（`exists`がfalseなら、登録だけする）
        fn add_track(&self, id: &str, exists: bool) -> PathBuf {
            let path = self.dir.path().join(format!("{id}.wav"));
            if exists {
                crate::metadata::test_images::write_wav(&path);
            }
            self.insert(&Track {
                format: "wav".to_string(),
                ..track(id, &path)
            });
            path
        }

        fn begin(&self, ids: &[&str]) -> RatingRequest<'_> {
            RatingRequest::begin(
                &self.requests,
                ids.iter().map(|id| id.to_string()).collect(),
            )
        }

        fn rate(&self, ids: &[&str], rating: i32) -> SetRatingResult {
            rate_tracks(&self.state, self.begin(ids), rating)
        }

        fn track(&self, id: &str) -> Track {
            self.state
                .with_db(|db| crate::repository::find_track_by_id(db, id))
                .unwrap()
        }
    }

    fn file_rating(path: &Path) -> i32 {
        extract_all_file_info(path).unwrap().rating
    }

    /// 選んだ曲すべてのタグとDBへ書き、書いた後のファイルの状態も記録する
    #[test]
    fn test_rate_tracks_writes_files_and_database() {
        let fixture = Fixture::new();
        let a = fixture.add_track("a", true);
        let b = fixture.add_track("b", true);

        // 同じ曲を2回渡しても、1曲として数える
        let result = fixture.rate(&["a", "b", "a"], 8);

        assert_eq!(result.updated_track_ids, ["a", "b"]);
        assert_eq!(result.failed_tracks, []);
        for (id, path) in [("a", &a), ("b", &b)] {
            assert_eq!(file_rating(path), 8);
            let track = fixture.track(id);
            assert_eq!(track.rating, 8);
            assert_eq!(
                track.file_size,
                std::fs::metadata(path).unwrap().len() as i64
            );
        }

        // 0は、評価を外す
        assert_eq!(fixture.rate(&["a"], 0).updated_track_ids, ["a"]);
        assert_eq!((file_rating(&a), fixture.track("a").rating), (0, 0));
        assert_eq!((file_rating(&b), fixture.track("b").rating), (8, 8));
        // 終わったら、番号の表に残さない
        assert!(lock_requests(&fixture.requests).latest.is_empty());
    }

    /// 付けられなかった曲は、DBも変えずに理由を返し、残りを続ける
    #[test]
    fn test_rate_tracks_reports_failures_and_continues() {
        let fixture = Fixture::new();
        fixture.add_track("missing", false);
        let broken = fixture.dir.path().join("broken.wav");
        std::fs::write(&broken, b"not a music file").unwrap();
        fixture.insert(&track("broken", &broken));
        fixture.add_track("a", true);

        let result = fixture.rate(&["missing", "broken", "unknown", "a"], 6);

        assert_eq!(result.updated_track_ids, ["a"]);
        let failed: Vec<&str> = result
            .failed_tracks
            .iter()
            .map(|failure| failure.track_id.as_str())
            .collect();
        assert_eq!(failed, ["missing", "broken", "unknown"]);
        assert_eq!(
            result.failed_tracks[0].error,
            AppError::NotFound("ファイルが見つかりません".to_string())
        );
        assert!(matches!(
            result.failed_tracks[1].error,
            AppError::Metadata(_)
        ));
        assert!(matches!(
            result.failed_tracks[2].error,
            AppError::NotFound(_)
        ));
        // 先に付けていた処理がないため、画面の評価は変えさせない
        assert!(
            result
                .failed_tracks
                .iter()
                .all(|failure| failure.current_rating.is_none())
        );
        assert_eq!(fixture.track("missing").rating, 0);
        assert_eq!(fixture.track("broken").rating, 0);
        assert_eq!(fixture.track("a").rating, 6);
    }

    /// CUEシートの曲は、DBだけに記録する（ファイルを書き換えない。ADR-123）
    #[test]
    fn test_rate_tracks_records_cue_tracks_only_in_the_database() {
        let fixture = Fixture::new();
        let source = fixture.dir.path().join("album.wav");
        crate::metadata::test_images::write_wav(&source);
        let before = std::fs::read(&source).unwrap();
        fixture.insert(&Track {
            cue: Some(TrackCue {
                source: source.to_string_lossy().into_owned(),
                start: 0,
                end: None,
            }),
            ..track("cue", fixture.dir.path().join("album.cue#01"))
        });
        fixture.add_track("a", true);

        let result = fixture.rate(&["cue", "a"], 10);

        assert_eq!(result.updated_track_ids, ["cue", "a"]);
        assert_eq!(fixture.track("cue").rating, 10);
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }

    /// まとめて付けている途中で付け直した曲は、後から付けた評価を残す
    #[test]
    fn test_rate_tracks_keeps_the_rating_given_later() {
        let fixture = Fixture::new();
        fixture.add_track("a", true);
        let b = fixture.add_track("b", true);

        // まだ書いていない曲を付け直した時: 先に受け付けた方は、その曲を飛ばす
        let bulk = fixture.begin(&["a", "b"]);
        assert_eq!(fixture.rate(&["b"], 10).updated_track_ids, ["b"]);
        let result = rate_tracks(&fixture.state, bulk, 6);
        assert_eq!(result.updated_track_ids, ["a"]);
        assert_eq!(result.failed_tracks, []);
        assert_eq!(fixture.track("a").rating, 6);
        assert_eq!((file_rating(&b), fixture.track("b").rating), (10, 10));
    }

    /// 書いた後、ほかの曲を書いている間に付け直された曲は、結果に入れない（画面を古い評価に戻さない）
    #[test]
    fn test_rate_tracks_leaves_out_tracks_rated_again_before_it_ends() {
        let fixture = Fixture::new();
        fixture.add_track("a", true);
        fixture.add_track("b", true);
        let bulk = fixture.begin(&["a", "b"]);

        std::thread::scope(|scope| {
            // 2曲目で待たせる
            let writing = fixture.state.lock_track_file("b");
            let state = &fixture.state;
            let running = scope.spawn(move || rate_tracks(state, bulk, 6));
            while fixture.track("a").rating != 6 {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(fixture.rate(&["a"], 10).updated_track_ids, ["a"]);
            drop(writing);

            assert_eq!(running.join().unwrap().updated_track_ids, ["b"]);
        });
        assert_eq!(fixture.track("a").rating, 10);
        assert_eq!(fixture.track("b").rating, 6);
    }

    /// まとめて付けている途中の付け直しが失敗したら、先に書いた評価を、付け直した方の結果で返す
    #[test]
    fn test_rate_tracks_reports_the_recorded_rating_when_rating_again_fails() {
        let fixture = Fixture::new();
        let a = fixture.add_track("a", true);
        fixture.add_track("b", true);
        let bulk = fixture.begin(&["a", "b"]);

        std::thread::scope(|scope| {
            // 2曲目で待たせる
            let writing = fixture.state.lock_track_file("b");
            let state = &fixture.state;
            let running = scope.spawn(move || rate_tracks(state, bulk, 6));
            while fixture.track("a").rating != 6 {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::fs::remove_file(&a).unwrap();
            let again = fixture.rate(&["a"], 10);
            assert_eq!(again.updated_track_ids, Vec::<String>::new());
            assert_eq!(again.failed_tracks[0].current_rating, Some(6));
            drop(writing);

            // 先の方の結果には入らない（付け直した方が返している）
            assert_eq!(running.join().unwrap().updated_track_ids, ["b"]);
        });
        assert_eq!(fixture.track("a").rating, 6);
    }

    /// 付け直しが失敗した後、終わる前にもう一度付け直された曲は、最後の処理に任せる
    #[test]
    fn test_rate_tracks_leaves_the_recorded_rating_to_the_last_request() {
        let fixture = Fixture::new();
        fixture.add_track("missing", false);
        fixture.add_track("a", true);
        fixture.add_track("b", true);
        let _first = fixture.begin(&["missing"]);
        let second = fixture.begin(&["missing", "a", "b"]);

        std::thread::scope(|scope| {
            // 3曲目で待たせる
            let writing = fixture.state.lock_track_file("b");
            let state = &fixture.state;
            let running = scope.spawn(move || rate_tracks(state, second, 6));
            while fixture.track("a").rating != 6 {
                std::thread::sleep(Duration::from_millis(5));
            }
            let third = fixture.begin(&["missing"]);
            drop(writing);

            let result = running.join().unwrap();
            assert_eq!(result.failed_tracks[0].track_id, "missing");
            assert_eq!(result.failed_tracks[0].current_rating, None);
            let result = rate_tracks(&fixture.state, third, 10);
            assert_eq!(result.failed_tracks[0].current_rating, Some(0));
        });
    }

    #[test]
    fn test_validate_removed_plays_rejects_unreadable_values() {
        let id = "a1000000-0000-4000-8000-000000000001";
        let day = "2026-10-01T10:00:00+00:00";
        let removed = |track_id: &str, played_at: &str, play_count: i32, last_played: &str| {
            let stats = PlayStats {
                play_count,
                skip_count: 0,
                last_played_at: Some(last_played.to_string()),
            };
            RemovedPlays {
                entries: vec![PlayHistoryEntry {
                    id: 1,
                    track_id: track_id.to_string(),
                    played_at: played_at.to_string(),
                }],
                changes: vec![PlayStatsChange {
                    track_id: track_id.to_string(),
                    before: stats,
                    after: PlayStats::default(),
                }],
            }
        };

        assert!(validate_removed_plays(&removed(id, day, 1, day)).is_ok());
        // SQLiteの既定値の形の日時も、DBにあれば戻せる
        assert!(validate_removed_plays(&removed(id, "2026-10-01 10:00:00", 1, day)).is_ok());
        for invalid in [
            removed("不正なID", day, 1, day),
            removed(id, "昨日", 1, day),
            removed(id, day, -1, day),
            removed(id, day, 1, "昨日"),
        ] {
            assert!(matches!(
                validate_removed_plays(&invalid),
                Err(AppError::Validation(_))
            ));
        }
    }
}
