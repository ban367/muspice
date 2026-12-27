//! 再生エンジン（`playback`）と、OSのNow Playing（`media_controls`）のコマンド
//!
//! 再生キューはフロントエンドが持ち、ここでは「この曲を再生する」「続けてこの曲を再生する」を
//! エンジンへ伝える。ファイルのパスはWebViewから受け取らず、トラックIDからDBで解決する。
//! 再生位置・曲の切り替わり・終了は、`PlaybackEvent`でフロントエンドへ伝わる。

use super::run_blocking;
use crate::error::{AppError, AppResult};
use crate::events::PlaybackControl;
use crate::media_controls::{MediaControls, NowPlaying, NowPlayingUpdate};
use crate::playback::{
    AlbumPosition, MAX_SPEED, MIN_SPEED, OutputDevice, PlayRequest, PlaybackEngine,
    PlaybackTrackInfo, TrackRegion,
};
use crate::scripting::Scripting;
use crate::state::AppState;
use crate::validation::validate_track_id;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

/// 再生位置（秒）として受け入れられる値か確かめる
fn validate_position(position: f64) -> AppResult<()> {
    if !position.is_finite() || position < 0.0 {
        return Err(AppError::Validation(
            "再生位置が正しくありません".to_string(),
        ));
    }
    Ok(())
}

/// トラックIDから、再生するファイルと、音量の正規化・クロスフェードの判断に使う値を決める
fn play_request(
    state: &AppState,
    track_id: &str,
    token: u32,
    start_seconds: f64,
) -> AppResult<PlayRequest> {
    validate_track_id(track_id)?;
    let track = state.with_db(|db| crate::repository::find_track_by_id(db, track_id))?;
    let album = track
        .album
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .map(|name| AlbumPosition {
            artist: track.group_artist().map(str::to_string),
            name: name.to_string(),
            disc_number: track.disc_number,
            track_number: track.track_number,
        });
    // CUEシートの曲は、元の音声ファイルの範囲を鳴らす（ADR-123）
    let (path, region) = match &track.cue {
        Some(cue) => (
            PathBuf::from(&cue.source),
            Some(TrackRegion {
                start: u64::try_from(cue.start).unwrap_or(0),
                end: cue.end.and_then(|end| u64::try_from(end).ok()),
            }),
        ),
        None => (PathBuf::from(&track.file_path), None),
    };
    Ok(PlayRequest {
        token,
        path,
        region,
        start_seconds,
        replay_gain: track.replay_gain,
        album,
    })
}

/// トラックを再生する（再生中の曲は止める）
///
/// `position`は、再生を始める位置（秒。0で頭から。長い曲の続きから再生する時に使う）。曲の長さを超える
/// 位置・移動できない位置では、頭から再生する（実際に始めた位置を返す）。
/// `token`は、フロントエンドが再生ごとに振る番号。この曲についての`PlaybackEvent`に付いて返る。
#[tauri::command]
pub async fn playback_play(
    track_id: String,
    token: u32,
    position: f64,
    app: AppHandle,
) -> AppResult<PlaybackTrackInfo> {
    validate_position(position)?;
    // ファイルを開く・出力デバイスを開くのに時間がかかる場合があるため、別スレッドで待つ
    run_blocking(move || {
        let request = play_request(&app.state::<AppState>(), &track_id, token, position)?;
        app.state::<PlaybackEngine>().play(request)
    })
    .await
}

/// 再生中の曲に続けて再生するトラックを用意する（nullで取り消す）
///
/// 用意しておくと、再生中の曲の終わりから切れ目なく続けて再生し（ギャップレス再生）、
/// 切り替わった時点で`PlaybackEvent`の`advanced`が届く。
#[tauri::command]
pub async fn playback_set_next(
    track_id: Option<String>,
    token: u32,
    app: AppHandle,
) -> AppResult<()> {
    run_blocking(move || {
        let request = track_id
            .map(|track_id| play_request(&app.state::<AppState>(), &track_id, token, 0.0))
            .transpose()?;
        app.state::<PlaybackEngine>().set_next(request)
    })
    .await
}

/// 再生を一時停止する
#[tauri::command]
pub async fn playback_pause(engine: State<'_, PlaybackEngine>) -> AppResult<()> {
    engine.pause()
}

/// 一時停止した再生を再開する
#[tauri::command]
pub async fn playback_resume(engine: State<'_, PlaybackEngine>) -> AppResult<()> {
    engine.resume()
}

/// 再生中の曲の、指定した位置（秒）へ移動する
#[tauri::command]
pub async fn playback_seek(position: f64, engine: State<'_, PlaybackEngine>) -> AppResult<()> {
    validate_position(position)?;
    engine.seek(position)
}

/// 音量（0.0〜1.0）を設定する
#[tauri::command]
pub async fn playback_set_volume(
    volume: f32,
    engine: State<'_, PlaybackEngine>,
    scripting: State<'_, Scripting>,
) -> AppResult<()> {
    if !volume.is_finite() {
        return Err(AppError::Validation("音量が正しくありません".to_string()));
    }
    // スクリプトから読まれた時に、今の音量を答える
    scripting.set_volume(volume);
    engine.set_volume(volume)
}

/// フロントエンドが再生の操作（`PlaybackControl`）を受け取れるようになったことを伝え、それまでに
/// スクリプトから届いて預かっている操作を受け取る（届いた順。受け取った分は手放す）
///
/// スクリプトは、アプリが起動していなくても、OSがアプリを起動して命令を渡してくる（ADR-186）。
/// フロントエンドは、通知を聞き始めて、前回の再生状態を復元した後に、1回呼ぶ。
#[tauri::command]
pub async fn take_pending_playback_controls(
    scripting: State<'_, Scripting>,
) -> AppResult<Vec<PlaybackControl>> {
    Ok(scripting.take_pending())
}

/// 再生速度（倍。0.5〜2.0）を設定する（音程は変えない。再生中の音にすぐに効く）
///
/// 再生位置・曲の長さ・シークは、速度を変えても元の曲の時間のまま。速度は保存しない
/// （起動のたびに1倍。ADR-049）。
#[tauri::command]
pub async fn playback_set_speed(speed: f32, engine: State<'_, PlaybackEngine>) -> AppResult<()> {
    if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&speed) {
        return Err(AppError::Validation(format!(
            "再生速度は{}倍から{}倍の範囲で指定してください",
            MIN_SPEED, MAX_SPEED
        )));
    }
    engine.set_speed(speed)
}

/// 再生を止める（再生中の曲・続けて再生する曲を手放す）
#[tauri::command]
pub async fn playback_stop(engine: State<'_, PlaybackEngine>) -> AppResult<()> {
    engine.stop()
}

/// シャッフルモードかを伝える（音量の正規化が自動の時に、トラック単位とアルバム単位を選ぶのに使う）
///
/// シャッフルモードはフロントエンドが持っており、起動時と切り替えのたびに送る。
#[tauri::command]
pub async fn playback_set_shuffle(
    shuffle: bool,
    engine: State<'_, PlaybackEngine>,
) -> AppResult<()> {
    engine.set_shuffle(shuffle)
}

/// イコライザの設定を変える（再生中の音にすぐに効く）
///
/// `gains`は、バンドごとのゲイン（dB。31Hz〜16kHzの10個。範囲外の値は-12〜12に収める）。
/// `preamp`は、全体の音量（dB。範囲外の値は-12〜12に収める）。
/// 設定はフロントエンドが保存しており（`equalizer.svelte.ts`）、起動時と変更のたびに送る。
#[tauri::command]
pub async fn playback_set_equalizer(
    enabled: bool,
    gains: Vec<f32>,
    preamp: f32,
    engine: State<'_, PlaybackEngine>,
) -> AppResult<()> {
    let gains: [f32; crate::playback::EQ_BANDS] = gains.try_into().map_err(|_| {
        AppError::Validation(format!(
            "イコライザのゲインは{}個で指定してください",
            crate::playback::EQ_BANDS
        ))
    })?;
    engine.set_equalizer(enabled, &gains, preamp);
    Ok(())
}

/// 出力デバイスの一覧を取得する
#[tauri::command]
pub async fn get_output_devices() -> AppResult<Vec<OutputDevice>> {
    run_blocking(crate::playback::list_output_devices).await
}

/// プレーヤーバーの状態（曲・再生中かどうか・再生位置）を、OSへ伝える（nullは、再生している曲がない）
///
/// OSのNow Playing（macOSのコントロールセンターなど）に表示され、メディアキーの操作が
/// このアプリへ届くようになる。対応していないOSでは何もしない。
/// フロントエンドは、前の呼び出しの結果を待ってから次を呼ぶ（順番が入れ替わらないようにする）。
#[tauri::command]
pub async fn set_now_playing(update: Option<NowPlayingUpdate>, app: AppHandle) -> AppResult<()> {
    // 曲の情報をDBから読み、曲が変わったときはアルバムアートをファイルから読む
    run_blocking(move || {
        announce_now_playing(&app, update.as_ref());
        app.state::<MediaControls>()
            .set(&app.state::<AppState>(), update)
    })
    .await
}

/// 再生中の曲を、メニューバーとDockのアイコンのメニュー・スクリプトへの答えへ反映し、曲が変わっていたら
/// 通知する
///
/// OSのNow Playing（macOSだけ）とは別に、どのOSでも行う。曲の情報を読めない場合（ライブラリから
/// 外した曲など）は、再生している曲がないものとして扱う。
fn announce_now_playing(app: &AppHandle, update: Option<&NowPlayingUpdate>) {
    let track = update.and_then(|update| {
        validate_track_id(&update.track_id).ok()?;
        app.state::<AppState>()
            .with_db(|db| crate::repository::find_track_by_id(db, &update.track_id))
            .ok()
    });
    let playing = update.is_some_and(|update| update.playing);

    app.state::<Scripting>().set_now_playing(
        update
            .zip(track.as_ref())
            .map(|(update, track)| (track, NowPlaying::new(update, track))),
    );
    crate::tray::set_now_playing(
        app,
        track.as_ref().map(|track| crate::tray::TrayNowPlaying {
            track_id: track.id.clone(),
            title: track
                .title
                .clone()
                .unwrap_or_else(|| track.file_name.clone()),
            artist: track.artist.clone(),
            playing,
            favorite: track.is_favorite,
        }),
    );

    let changed = app
        .state::<crate::track_notification::TrackNotifier>()
        .observe(track.as_ref().map(|track| track.id.as_str()), playing);
    if changed && let Some(track) = &track {
        crate::track_notification::notify_track_change(app, track);
    }
}
