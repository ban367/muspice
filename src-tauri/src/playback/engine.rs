//! 再生エンジン本体
//!
//! エンジンは1つのスレッドで動き、コマンド（再生・一時停止・シークなど）を順に処理しながら、
//! デコードした音声を出力のリングバッファへ書き続ける。
//!
//! ```text
//! コマンド → [エンジンのスレッド] デコード → 変換（ステレオ・出力のレート）
//!                                   → 音量の正規化・クロスフェード → リングバッファ
//!                                                                     ↓
//!   [出力のコールバック] 再生速度 → イコライザ → クロスフィード → 音量・一時停止 → リミッター → デバイス
//! ```
//!
//! 再生キューはフロントエンドが持つ。エンジンが持つのは「再生中の曲」と「続けて再生する曲」
//! （`set_next`）だけで、再生中の曲のデコードが終わると、続けて再生する曲の音声をそのまま
//! 続けて書く（ギャップレス再生）。続けて再生する曲がなければ、鳴り終わった時点で`Ended`を送る。
//!
//! 続けて再生する曲のデコーダーは、別のスレッドで開き、開き終えたらコマンド（`NextOpened`）で
//! エンジンへ渡す。開くのに時間がかかっても（大きなファイル・回転の止まっていたディスク・
//! ネットワーク上のファイル）、エンジンのスレッドは再生中の曲のデコードを続けられる。
//!
//! リングバッファには約0.5秒分の音声がたまっているため、「デコードしている位置」と
//! 「鳴っている位置」はずれる。鳴っている位置は、出力のコールバックが取り出したフレーム数
//! （`RenderShared::frames_read`）と、曲ごとの書き始めの位置（`Segment`）から求める。
//!
//! 音量の正規化（曲ごとの倍率）とクロスフェード（前の曲の終わりと次の曲の頭を重ねる）は、
//! リングバッファへ書く前にここでかける。イコライザ・クロスフィード・リミッターは、出力のコールバックで
//! かける（`effects`）。

use super::block_decoder::catch_panic;
use super::convert::{Converter, OUTPUT_CHANNELS};
use super::decoder::{TrackDecoder, TrackRegion};
use super::effects::{EQ_BANDS, EffectParams};
use super::normalization::{Normalization, normalization_gain};
use super::output::{CpalBackend, OutputBackend, OutputEvent, OutputHandle};
use super::render::{RenderShared, Renderer};
use super::stretch::{MAX_SPEED, MIN_SPEED};
use crate::error::{AppError, AppResult};
use crate::events::PlaybackEvent;
use crate::models::ReplayGain;
use crate::settings::{CrossfeedLevel, MAX_CROSSFADE_SECONDS, Settings};
use serde::Serialize;
use specta::Type;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

/// リングバッファにためる音声の長さ（秒）
///
/// 長いほどデコードの遅れ（ディスクの待ちなど）に強いが、続けて再生する曲の変更が
/// 間に合わなくなる時間も長くなる。音量・一時停止・シークは、たまっている分を待たずに効く。
const BUFFER_SECONDS: f64 = 0.5;

/// 再生中に、リングバッファの補充と再生位置の確認をする間隔
const TICK: Duration = Duration::from_millis(10);

/// 続けてパニックした回数がこの数を超えたら、再生エンジンのスレッドを終える
/// （止めても直らない状態で、パニックと復帰を繰り返さない）
const MAX_CONSECUTIVE_PANICS: u32 = 3;

/// 再生位置を通知する間隔
const POSITION_INTERVAL: Duration = Duration::from_millis(250);

/// 一時停止・再生の終了から、出力を止めるまでの時間（音量を下げきる・最後の音を鳴らしきるのを待つ）
const OUTPUT_STOP_DELAY: Duration = Duration::from_millis(200);

/// 何も再生しなくなってから、出力を閉じるまでの時間（すぐ次の曲を再生する場合に、開き直さない）
const OUTPUT_CLOSE_DELAY: Duration = Duration::from_secs(3);

/// 出力先が変わってから、使っていたデバイスが外れていないことを確かめる時間
///
/// 既定のデバイスが切り替わった通知は、デバイスの一覧から外れるより先に届くことがある。
/// この間は音を出さず、外れなければ、新しい出力先で続ける。
const DEVICE_CHECK_TIME: Duration = Duration::from_millis(300);

/// 使っていたデバイスが外れていないかを確かめる間隔
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_millis(50);

/// これより短い時間しか残っていなければ、クロスフェードせずに切れ目なく続ける（秒）
const MIN_CROSSFADE_SECONDS: f64 = 0.05;

/// 設定のうち、再生エンジンが使うもの
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackOptions {
    /// 出力デバイスのID（Noneは、OSの既定のデバイス）
    pub output_device_id: Option<String>,
    /// 音量の正規化（単位と、プリアンプ）
    pub normalization: Normalization,
    /// クロスフェードの秒数（0でクロスフェードしない）
    pub crossfade_seconds: u8,
    /// 同じアルバムの続きの曲では、クロスフェードせずに切れ目なく続ける
    pub crossfade_skip_album_tracks: bool,
    /// クロスフィードの強さ（Noneは、クロスフィードしない）
    pub crossfeed: Option<CrossfeedLevel>,
}

impl From<&Settings> for PlaybackOptions {
    fn from(settings: &Settings) -> Self {
        Self {
            output_device_id: settings.output_device_id.clone(),
            normalization: Normalization::from(settings),
            crossfade_seconds: if settings.crossfade_enabled {
                settings.crossfade_seconds
            } else {
                0
            },
            crossfade_skip_album_tracks: settings.crossfade_skip_album_tracks,
            crossfeed: settings
                .crossfeed_enabled
                .then_some(settings.crossfeed_level),
        }
    }
}

/// 再生する曲
#[derive(Debug, Clone)]
pub struct PlayRequest {
    /// フロントエンドが曲ごとに振る番号（イベントがどの再生のものかを区別する）
    ///
    /// 新しい要求ほど大きい番号を振る。コマンドは別々のスレッドから届くため、続けて出した
    /// 再生の要求が逆の順で届くことがある。その場合に、古い要求で新しい再生を止めないようにする。
    pub token: u32,
    /// 音声ファイルのパス
    pub path: PathBuf,
    /// 曲の範囲（CUEシートの曲。ファイルの一部だけを鳴らす。ふつうの曲はNone。ADR-123）
    pub region: Option<TrackRegion>,
    /// 再生を始める位置（秒。曲の中の位置で、0は頭から。続けて再生する曲は、いつも頭から）
    pub start_seconds: f64,
    /// 音量の正規化に使うゲインとピーク（タグから読んだもの）
    pub replay_gain: ReplayGain,
    /// アルバムの中の位置（アルバム名のない曲はNone。同じアルバムの続きの曲を見分ける）
    pub album: Option<AlbumPosition>,
}

/// アルバムの中の、曲の位置
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumPosition {
    /// アルバムをまとめるアーティスト（`Track::group_artist`）
    pub artist: Option<String>,
    /// アルバム名
    pub name: String,
    pub disc_number: Option<i32>,
    pub track_number: Option<i32>,
}

impl AlbumPosition {
    /// `next`が、同じアルバムの曲順の次の曲か（同じディスクの次の番号、または次のディスクの1曲目）
    ///
    /// 曲番号のない曲は、続きかどうかが分からないため、続きとしない。ディスク番号のない曲は1枚目とする。
    pub fn is_followed_by(&self, next: &AlbumPosition) -> bool {
        if (&self.artist, &self.name) != (&next.artist, &next.name) {
            return false;
        }
        let (Some(track), Some(next_track)) = (self.track_number, next.track_number) else {
            return false;
        };
        let (disc, next_disc) = (self.disc_number.unwrap_or(1), next.disc_number.unwrap_or(1));
        (next_disc == disc && next_track == track + 1) || (next_disc == disc + 1 && next_track == 1)
    }
}

/// 再生を始めた曲の情報
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackTrackInfo {
    /// 曲の長さ（秒。ファイルから分からない場合はnull）
    pub duration: Option<f64>,
    /// 再生を始めた位置（秒。頭からなら0）
    pub position: f64,
}

/// エンジンのスレッドへ送るコマンド
enum Command {
    Play {
        request: PlayRequest,
        reply: SyncSender<AppResult<PlaybackTrackInfo>>,
    },
    SetNext {
        request: Option<PlayRequest>,
        reply: SyncSender<AppResult<()>>,
    },
    /// 続けて再生する曲のデコーダーを、別のスレッドで開き終えた（`id`は、開く要求の番号）
    NextOpened {
        id: u64,
        result: AppResult<TrackDecoder>,
    },
    Pause,
    Resume,
    Seek(f64),
    SetVolume(f32),
    SetSpeed(f32),
    Stop,
    SetOutputDevice(Option<String>),
    SetNormalization(Normalization),
    /// シャッフルモードか（音量の正規化の自動で、トラック単位とアルバム単位を選ぶ）
    SetShuffle(bool),
    SetCrossfade(u8),
    /// 同じアルバムの続きの曲では、クロスフェードしない
    SetCrossfadeSkipAlbumTracks(bool),
    /// 出力からの通知（`generation`は、通知した出力を開いたときの番号）
    Output {
        generation: u64,
        event: OutputEvent,
    },
    Shutdown,
}

/// 再生エンジン（エンジンのスレッドへコマンドを送る窓口）
pub struct PlaybackEngine {
    commands: Sender<Command>,
    /// イコライザ・クロスフィードの設定（出力のコールバックが直接読む）
    effects: Arc<EffectParams>,
}

impl PlaybackEngine {
    /// エンジンのスレッドを始める（出力は、最初に再生するときに開く）
    ///
    /// - `options`: 設定のうち、再生エンジンが使うもの
    /// - `emit`: エンジンからの通知（再生位置・曲の切り替わりなど）を受け取る
    pub fn start(options: PlaybackOptions, emit: impl Fn(PlaybackEvent) + Send + 'static) -> Self {
        Self::start_with_backend(Box::new(CpalBackend), options, Box::new(emit))
    }

    fn start_with_backend(
        backend: Box<dyn OutputBackend>,
        options: PlaybackOptions,
        emit: Box<dyn Fn(PlaybackEvent) + Send>,
    ) -> Self {
        let (commands, receiver) = mpsc::channel();
        let effects = Arc::new(EffectParams::default());
        effects.set_crossfeed(options.crossfeed);
        let engine_commands = commands.clone();
        let engine_effects = effects.clone();
        let spawned = thread::Builder::new()
            .name("playback-engine".to_string())
            .spawn(move || {
                Engine::new(backend, options, engine_effects, emit, engine_commands).run(receiver)
            });
        if let Err(e) = spawned {
            // スレッドがなければコマンドは届かず、各操作が「停止しています」のエラーを返す
            log::error!("Cannot start the playback engine thread: {}", e);
        }
        Self { commands, effects }
    }

    /// 曲を頭から再生する（再生中の曲は止める）
    pub fn play(&self, request: PlayRequest) -> AppResult<PlaybackTrackInfo> {
        self.request(|reply| Command::Play { request, reply })
    }

    /// 再生中の曲に続けて再生する曲を用意する（Noneで取り消す）
    ///
    /// 結果（開けなかった場合のエラー）は、ファイルを開き終えてから返る。開いている間も、
    /// 再生中の曲は途切れない。開き終える前に別の曲を用意した・再生を止めた場合は、成功を返す。
    pub fn set_next(&self, request: Option<PlayRequest>) -> AppResult<()> {
        self.request(|reply| Command::SetNext { request, reply })
    }

    pub fn pause(&self) -> AppResult<()> {
        self.send(Command::Pause)
    }

    pub fn resume(&self) -> AppResult<()> {
        self.send(Command::Resume)
    }

    /// 再生中の曲の、指定した位置（秒）へ移動する
    pub fn seek(&self, seconds: f64) -> AppResult<()> {
        self.send(Command::Seek(seconds))
    }

    /// 音量（0.0〜1.0）を設定する
    pub fn set_volume(&self, volume: f32) -> AppResult<()> {
        self.send(Command::SetVolume(volume))
    }

    /// 再生速度（倍。0.5〜2.0。音程は変えない）を設定する
    pub fn set_speed(&self, speed: f32) -> AppResult<()> {
        self.send(Command::SetSpeed(speed))
    }

    /// 再生を止める
    pub fn stop(&self) -> AppResult<()> {
        self.send(Command::Stop)
    }

    /// 出力デバイスを変える（Noneは、OSの既定のデバイス）。再生中なら、同じ位置から続ける
    #[cfg(test)]
    pub fn set_output_device(&self, device_id: Option<String>) -> AppResult<()> {
        self.send(Command::SetOutputDevice(device_id))
    }

    /// 設定の変更を反映する（出力デバイス・音量の正規化・クロスフェード・クロスフィード）
    ///
    /// 出力デバイスが変わっていれば、再生中の曲を同じ位置から続ける。音量の正規化は、
    /// 再生中の曲にもすぐに（バッファにたまっている分の後から）効く。
    pub fn apply_options(&self, options: PlaybackOptions) -> AppResult<()> {
        // クロスフィードは、出力のコールバックが直接読む（すぐに効く）
        self.effects.set_crossfeed(options.crossfeed);
        self.send(Command::SetOutputDevice(options.output_device_id))?;
        self.send(Command::SetNormalization(options.normalization))?;
        self.send(Command::SetCrossfade(options.crossfade_seconds))?;
        self.send(Command::SetCrossfadeSkipAlbumTracks(
            options.crossfade_skip_album_tracks,
        ))
    }

    /// シャッフルモードかを伝える（音量の正規化が自動の時に、トラック単位とアルバム単位を選ぶのに使う。
    /// 再生中の曲にも、すぐに（バッファにたまっている分の後から）効く）
    pub fn set_shuffle(&self, shuffle: bool) -> AppResult<()> {
        self.send(Command::SetShuffle(shuffle))
    }

    /// イコライザの設定を変える（`gains`は、バンドごとのゲイン（dB）、`preamp_db`は全体の音量（dB）。すぐに効く）
    pub fn set_equalizer(&self, enabled: bool, gains: &[f32; EQ_BANDS], preamp_db: f32) {
        self.effects.set_equalizer_preamp(preamp_db);
        self.effects.set_equalizer(enabled, gains);
    }

    fn send(&self, command: Command) -> AppResult<()> {
        self.commands.send(command).map_err(|_| engine_stopped())
    }

    /// コマンドを送り、エンジンのスレッドでの処理の結果を待つ
    fn request<T>(
        &self,
        command: impl FnOnce(SyncSender<AppResult<T>>) -> Command,
    ) -> AppResult<T> {
        let (reply, result) = mpsc::sync_channel(1);
        self.send(command(reply))?;
        result.recv().map_err(|_| engine_stopped())?
    }
}

impl Drop for PlaybackEngine {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
    }
}

fn engine_stopped() -> AppError {
    AppError::Playback("再生エンジンが停止しています".to_string())
}

/// ファイルを開いてデコーダーを作る関数（テストでは、開くのに時間がかかるものに差し替える）
type OpenDecoder = Arc<dyn Fn(&Path) -> AppResult<TrackDecoder> + Send + Sync>;

/// デコーダーを開き、曲の範囲があれば、その範囲だけを返すようにする
fn open_track(
    open: &OpenDecoder,
    path: &Path,
    region: Option<TrackRegion>,
) -> AppResult<TrackDecoder> {
    let decoder = open(path)?;
    match region {
        Some(region) => decoder.with_region(region),
        None => Ok(decoder),
    }
}

/// 開いたばかりのデコーダーを、再生を始める位置（秒）へ移し、移した位置を返す
///
/// 覚えていた位置が、今のファイルの長さを超えている（短いファイルに差し替えた）・そこへ移動できない場合は、
/// 頭から再生する（再生できない曲にしない）。
fn seek_to_start(decoder: &mut TrackDecoder, seconds: f64) -> AppResult<f64> {
    let is_inside = decoder
        .duration_seconds()
        .is_none_or(|duration| seconds < duration);
    if seconds <= 0.0 || !is_inside {
        return Ok(0.0);
    }
    decoder.seek(seconds).or_else(|e| {
        log::warn!("Cannot start playback from the saved position: {}", e);
        decoder.seek(0.0)
    })
}

/// `set_next`の結果を返す先
///
/// 結果を返さずに捨てた場合（開き終える前に、別の曲を用意した・再生を止めた）は、成功を返す
/// （フロントエンドは、最後に伝えた曲の結果だけを使う）。
struct NextReply(Option<SyncSender<AppResult<()>>>);

impl NextReply {
    fn send(mut self, result: AppResult<()>) {
        if let Some(reply) = self.0.take() {
            let _ = reply.send(result);
        }
    }
}

impl Drop for NextReply {
    fn drop(&mut self) {
        if let Some(reply) = self.0.take() {
            let _ = reply.send(Ok(()));
        }
    }
}

/// 続けて再生する曲のデコーダーを、別のスレッドで開いている途中の要求
struct OpeningNext {
    /// 開く要求ごとに振る番号（開き終えた通知が、今の要求のものかを見分ける）
    id: u64,
    request: PlayRequest,
    reply: NextReply,
}

/// 開いているデコーダーと、その曲
struct Deck {
    token: u32,
    path: PathBuf,
    region: Option<TrackRegion>,
    decoder: TrackDecoder,
    replay_gain: ReplayGain,
    album: Option<AlbumPosition>,
    /// 音量の正規化の倍率（設定と`replay_gain`から決まる）
    gain: f32,
    /// 最後に書いた音声にかけた倍率（`gain`が変わった直後は、ここから滑らかに変える）
    applied_gain: f32,
}

/// クロスフェードの途中の状態
///
/// `current`（前の曲）の残りと、`incoming`（次の曲）の頭を、それぞれデコードして重ねる。
/// 前の曲が終わったら、`incoming`が`current`になる。
struct Fade {
    incoming: Deck,
    /// 次の曲の変換器（前の曲の変換器は、`Engine::converter`のまま使う）
    converter: Converter,
    /// 変換済みで、まだ重ねていない音声
    outgoing_samples: Vec<f32>,
    incoming_samples: Vec<f32>,
    outgoing_finished: bool,
    incoming_finished: bool,
    /// 次の曲が、重なりの途中でデコードに失敗した（重なりがまだ鳴っていない時）: そのエラー。
    /// 前の曲は最後まで鳴らし、次の曲は書けた所までで終える（`Engine::deferred_failure`）
    incoming_error: Option<AppError>,
    /// 重ね終えたフレーム数と、重ねる長さ（フレーム）
    mixed_frames: u64,
    total_frames: u64,
}

/// 重ね始めてから`frame`フレーム目の、前の曲・次の曲にかける音量（等パワー）
///
/// 2つの曲を重ねたときに合計の大きさが途中で下がらないよう、前の曲はcos、次の曲はsinで
/// 変える（2乗の和が常に1になる）。`total_frames`は、重ねる長さ。
fn crossfade_gains(frame: u64, total_frames: u64) -> (f32, f32) {
    let progress = (frame as f32 + 0.5) / total_frames as f32;
    let angle = progress.min(1.0) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// リングバッファへ書いた音声のうち、1つの曲の範囲
#[derive(Debug, Clone)]
struct Segment {
    token: u32,
    path: PathBuf,
    region: Option<TrackRegion>,
    replay_gain: ReplayGain,
    album: Option<AlbumPosition>,
    /// この曲の音声を書き始めた位置（リングバッファへ書いたフレーム数の合計）
    start_frame: u64,
    /// 書き始めた位置の、曲の中での位置（秒。シークした場合は0以外）
    base_seconds: f64,
    duration: Option<f64>,
}

/// 開いている出力
struct Output {
    handle: Box<dyn OutputHandle>,
    producer: rtrb::Producer<f32>,
    shared: Arc<RenderShared>,
    sample_rate: u32,
    /// 出力が動いているか（コールバックが呼ばれているか）
    running: bool,
    /// リングバッファへ書いたフレーム数の合計
    pushed_frames: u64,
    /// 音声を捨てさせた位置（シーク・曲の切り替えのたびに、その時点の`pushed_frames`にする）
    discarded_until: u64,
    /// 捨てさせた音声が読み捨てられた後、リングバッファがいっぱいになるまで書けたか
    /// （再生の開始・シークの直後はfalse）
    filled: bool,
    /// ログに出した音切れの回数
    reported_underruns: u64,
}

impl Output {
    /// リングバッファにたまっている音声を捨てさせる（シーク・曲の切り替え）
    fn discard_buffered(&mut self) {
        self.shared.discard_until(self.pushed_frames);
        self.discarded_until = self.pushed_frames;
        self.filled = false;
    }
}

/// 出力先が変わった後の、使っていたデバイスが外れていないかの確認（`DEVICE_CHECK_TIME`の間）
struct DeviceCheck {
    /// 使っていたデバイスのID
    device_id: String,
    /// 次に確かめる時刻
    next_at: Instant,
    /// 外れていなければ、出力を開き直して続ける時刻
    resume_at: Instant,
}

/// エンジンのスレッドの状態
struct Engine {
    backend: Box<dyn OutputBackend>,
    emit: Box<dyn Fn(PlaybackEvent) + Send>,
    /// 出力からの通知を、自分自身へコマンドとして送る
    commands: Sender<Command>,
    device_id: Option<String>,
    volume: f32,
    /// 再生速度（倍。出力のコールバックで反映する。再生位置・曲の長さは、元の曲の時間のまま）
    speed: f32,
    paused: bool,
    output: Option<Output>,
    /// 再生中・一時停止中の曲を残したまま、出力を閉じているなら、その曲の再生位置（秒）
    ///
    /// 使っていたデバイスが外れた時（再開で、その時に使えるデバイスを開く）と、`device_check`の間。
    held_position: Option<f64>,
    /// 出力先が変わり、使っていたデバイスが外れていないかを確かめている途中なら、その状態
    device_check: Option<DeviceCheck>,
    /// 出力を開くたびに増やす番号（閉じた出力からの遅れた通知を無視する）
    output_generation: u64,
    /// デコードしている曲（鳴っている曲か、その続きの曲）
    current: Option<Deck>,
    /// `current`のデコードが終わり、続けて再生する曲もない（鳴り終わるのを待っている）
    decode_finished: bool,
    /// 続けて再生する曲（デコーダーを開いて、頭から読める状態で待つ）
    next: Option<Deck>,
    /// 続けて再生する曲のデコーダーを、別のスレッドで開いている途中なら、その要求
    /// （開き終えたら`next`になる。`next`と同時には持たない）
    opening: Option<OpeningNext>,
    /// 開く要求に最後に振った番号
    last_open_id: u64,
    open_decoder: OpenDecoder,
    /// クロスフェードの途中なら、その状態
    fade: Option<Fade>,
    /// `current`の変換器
    converter: Option<Converter>,
    /// 変換した音声のうち、リングバッファへまだ書いていない分（`pending_offset`から後ろ）
    pending: Vec<f32>,
    pending_offset: usize,
    /// リングバッファに音声が残っている曲（先頭が、鳴っている曲）
    segments: VecDeque<Segment>,
    /// 音声の終わりの位置（続けて再生する曲がない場合。ここまで鳴ったら`Ended`）
    end_frame: Option<u64>,
    /// まだ鳴っていない、続けて再生する曲のデコードに失敗した: その曲の番号とエラー
    ///
    /// 前の曲は最後まで鳴らし、失敗した曲は書けた所までで終える（`end_frame`）。そこまで鳴ったら、
    /// `Ended`の代わりに`Failed`を送る（フロントエンドには、その曲を直接再生して失敗した時と同じに見える）
    deferred_failure: Option<(u32, AppError)>,
    /// `play`の途中か（途中で再生できなくなった場合は、`Failed`を送らずに`play`の結果として返す。
    /// 送ると、コマンドの結果と合わせて、同じ失敗が2回知らされる）
    in_play: bool,
    /// `play`の途中で再生できなくなった時のエラー
    failure_in_play: Option<AppError>,
    last_position_at: Instant,
    /// 再生していない状態（一時停止・何も再生していない）になった時刻
    idle_since: Option<Instant>,
    /// これまでに受け取った再生の要求のうち、最も新しいものの番号
    latest_play_token: Option<u32>,
    /// イコライザの設定（開いた出力の`Renderer`へ渡す）
    effects: Arc<EffectParams>,
    normalization: Normalization,
    /// シャッフルモードか（フロントエンドが伝える。音量の正規化の自動で使う）
    shuffle: bool,
    /// クロスフェードの秒数（0でクロスフェードしない）
    crossfade_seconds: f64,
    /// 同じアルバムの続きの曲では、クロスフェードしない
    crossfade_skip_album_tracks: bool,
}

impl Engine {
    fn new(
        backend: Box<dyn OutputBackend>,
        options: PlaybackOptions,
        effects: Arc<EffectParams>,
        emit: Box<dyn Fn(PlaybackEvent) + Send>,
        commands: Sender<Command>,
    ) -> Self {
        Self {
            backend,
            emit,
            commands,
            device_id: options.output_device_id,
            effects,
            normalization: options.normalization,
            shuffle: false,
            crossfade_seconds: f64::from(options.crossfade_seconds.min(MAX_CROSSFADE_SECONDS)),
            crossfade_skip_album_tracks: options.crossfade_skip_album_tracks,
            fade: None,
            volume: 1.0,
            speed: 1.0,
            paused: false,
            output: None,
            held_position: None,
            device_check: None,
            output_generation: 0,
            current: None,
            decode_finished: false,
            next: None,
            opening: None,
            last_open_id: 0,
            open_decoder: Arc::new(TrackDecoder::open),
            converter: None,
            pending: Vec::new(),
            pending_offset: 0,
            segments: VecDeque::new(),
            end_frame: None,
            deferred_failure: None,
            in_play: false,
            failure_in_play: None,
            last_position_at: Instant::now(),
            // 何も再生していない状態で始める（最初に再生するまで、定期的な処理で起きない）
            idle_since: Some(Instant::now()),
            latest_play_token: None,
        }
    }

    fn run(mut self, commands: Receiver<Command>) {
        let mut consecutive_panics = 0;
        loop {
            let command = match self.wait_duration() {
                Some(timeout) => match commands.recv_timeout(timeout) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match commands.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                },
            };
            // 処理の途中でパニックしても、スレッドを終わらせない（スレッドが終わると、以後の再生の
            // コマンドは、アプリを再起動するまですべて失敗する）。デコーダーのパニックは
            // `TrackDecoder`が受け止めるため、ここへ来るのは、それ以外の場所でのパニック
            let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.step(command, &commands)
            }));
            match step {
                Ok(true) => consecutive_panics = 0,
                Ok(false) => return,
                Err(_) => {
                    consecutive_panics += 1;
                    if consecutive_panics > MAX_CONSECUTIVE_PANICS {
                        log::error!("The playback engine keeps panicking; stopping the engine");
                        return;
                    }
                    self.recover_from_panic();
                }
            }
        }
    }

    /// コマンドを1つ（と、たまっているコマンド）処理し、定期的な処理を行う（falseを返したら、
    /// スレッドを終える）
    fn step(&mut self, command: Option<Command>, commands: &Receiver<Command>) -> bool {
        if let Some(command) = command {
            if !self.handle(command) {
                return false;
            }
            // たまっているコマンドを先に片付ける（シークバーのドラッグなど）
            while let Ok(command) = commands.try_recv() {
                if !self.handle(command) {
                    return false;
                }
            }
        }
        self.tick();
        true
    }

    /// 処理の途中でパニックした: 再生を止めて知らせ、次のコマンドを待つ
    ///
    /// パニックした時点の状態は、途中まで書き換わっていることがある。再生を止めると、曲・変換器・
    /// 書き込み待ちの音声をすべて手放すため、次の`play`は、まっさらな状態から始まる。
    fn recover_from_panic(&mut self) {
        log::error!("The playback engine panicked; stopping playback");
        self.in_play = false;
        self.failure_in_play = None;
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.fail(AppError::Playback(
                "再生中に問題が起きたため、再生を止めました".to_string(),
            ));
        }));
        if stopped.is_err() {
            log::error!("Cannot stop playback after a panic");
        }
    }

    /// 次にコマンドを待つ時間（Noneは、コマンドが届くまで待つ）
    fn wait_duration(&self) -> Option<Duration> {
        let Some(idle_since) = self.idle_since else {
            return Some(TICK);
        };
        let output = self.output.as_ref()?;
        let deadline = if output.running {
            OUTPUT_STOP_DELAY
        } else if self.segments.is_empty() {
            OUTPUT_CLOSE_DELAY
        } else {
            return None;
        };
        Some(deadline.saturating_sub(idle_since.elapsed()))
    }

    /// コマンドを処理する（falseを返したら、スレッドを終える）
    fn handle(&mut self, command: Command) -> bool {
        match command {
            Command::Play { request, reply } => {
                let result = self.play(request);
                match &result {
                    Ok(_) => {}
                    // 新しい要求を先に受け取っていた（設計どおりの取り消し）
                    Err(e) if *e == superseded() => log::info!("{}", e),
                    Err(AppError::NotFound(e)) => log::warn!("Cannot start playback: {}", e),
                    Err(e) => log::error!("Cannot start playback: {}", e),
                }
                let _ = reply.send(result);
            }
            Command::SetNext { request, reply } => {
                self.set_next(request, NextReply(Some(reply)));
            }
            Command::NextOpened { id, result } => self.next_opened(id, result),
            Command::Pause => {
                if !self.segments.is_empty() && !self.paused {
                    self.set_paused(true);
                    self.idle_since = Some(Instant::now());
                    // 確かめている途中なら、出力は再開で開く
                    self.device_check = None;
                    self.report_position(true);
                }
            }
            Command::Resume => {
                if !self.segments.is_empty() && self.paused {
                    self.set_paused(false);
                    self.idle_since = None;
                    if self.held_position.is_some() {
                        // デバイスが外れて、出力を閉じていた: 今使えるデバイスで開いて続ける
                        self.reopen_output();
                    } else {
                        // 出力を動かす前に、鳴らす音声を書いておく（一時停止中に出力を開き直した
                        // 場合は、リングバッファが空のため）
                        self.pump();
                        self.start_output();
                    }
                }
            }
            Command::Seek(seconds) => {
                if self.held_position.is_some() {
                    self.move_held_position(seconds);
                } else if !self.segments.is_empty() {
                    match self.reposition(seconds) {
                        Ok(()) => self.report_position(true),
                        Err(e) => self.fail(e),
                    }
                }
            }
            Command::SetVolume(volume) => {
                self.volume = volume.clamp(0.0, 1.0);
                if let Some(output) = &self.output {
                    output.shared.set_volume(self.volume);
                }
            }
            Command::SetSpeed(speed) => {
                self.speed = speed.clamp(MIN_SPEED, MAX_SPEED);
                if let Some(output) = &self.output {
                    output.shared.set_speed(self.speed);
                }
            }
            Command::Stop => self.stop_playback(),
            Command::SetOutputDevice(device_id) => {
                if self.device_id != device_id {
                    self.device_id = device_id;
                    self.device_check = None;
                    // デバイスが外れて一時停止しているなら、再開した時に開く
                    if !(self.paused && self.held_position.is_some()) {
                        self.reopen_output();
                    }
                }
            }
            Command::SetNormalization(normalization) => {
                self.normalization = normalization;
                self.update_gains();
            }
            Command::SetShuffle(shuffle) => {
                if shuffle != self.shuffle {
                    self.shuffle = shuffle;
                    self.update_gains();
                }
            }
            Command::SetCrossfade(seconds) => {
                self.crossfade_seconds = f64::from(seconds.min(MAX_CROSSFADE_SECONDS));
            }
            Command::SetCrossfadeSkipAlbumTracks(skip) => {
                self.crossfade_skip_album_tracks = skip;
            }
            Command::Output { generation, event } => {
                if generation == self.output_generation {
                    self.handle_output_event(event);
                }
            }
            Command::Shutdown => return false,
        }
        true
    }

    /// 定期的な処理: 外れたデバイスの確認、リングバッファの補充、鳴っている曲の確認、
    /// 再生位置の通知、使っていない出力の停止
    fn tick(&mut self) {
        self.continue_device_check();
        self.pump();
        self.log_underruns();
        self.update_audible();
        self.report_position(false);
        self.release_idle_output();
    }

    // ---------- コマンド ----------

    fn play(&mut self, request: PlayRequest) -> AppResult<PlaybackTrackInfo> {
        self.in_play = true;
        self.failure_in_play = None;
        let result = self.start_playing(request);
        self.in_play = false;
        match self.failure_in_play.take() {
            // 出力を動かせなかった・最初のデコードに失敗した（`fail`が再生を止めている）
            Some(error) => Err(error),
            None => result,
        }
    }

    /// `play`の本体（途中で再生できなくなった場合は、`fail`が`failure_in_play`に残す）
    fn start_playing(&mut self, request: PlayRequest) -> AppResult<PlaybackTrackInfo> {
        if self
            .latest_play_token
            .is_some_and(|latest| request.token < latest)
        {
            return Err(superseded());
        }
        self.latest_play_token = Some(request.token);

        // 続けて再生する曲として用意していた曲なら、開いてあるデコーダーをそのまま使う
        let prepared = self
            .next
            .take()
            .filter(|next| next.path == request.path && next.region == request.region);
        self.stop_playback();

        let mut decoder = match prepared {
            Some(deck) => deck.decoder,
            None => open_track(&self.open_decoder, &request.path, request.region)?,
        };
        let position = seek_to_start(&mut decoder, request.start_seconds)?;
        let gain = self.gain_of(&request.replay_gain);
        let deck = Deck::new(request, decoder, gain);
        if self.output.is_none() {
            self.open_output()?;
        }
        let output = self.output.as_ref().ok_or_else(output_closed)?;
        let converter = Converter::new(
            deck.decoder.sample_rate(),
            deck.decoder.channels(),
            output.sample_rate,
        )?;
        let info = PlaybackTrackInfo {
            duration: deck.decoder.duration_seconds(),
            position,
        };

        self.segments
            .push_back(deck.segment(output.pushed_frames, position));
        self.current = Some(deck);
        self.converter = Some(converter);
        self.set_paused(false);
        self.idle_since = None;
        // 出力を動かす前に、鳴らす音声を書いておく
        self.pump();
        self.start_output();
        if self.segments.is_empty() && self.failure_in_play.is_none() {
            return Err(AppError::Playback("音声の出力を開始できません".to_string()));
        }
        Ok(info)
    }

    fn set_next(&mut self, request: Option<PlayRequest>, reply: NextReply) {
        let Some(request) = request else {
            self.next = None;
            self.opening = None;
            reply.send(Ok(()));
            return;
        };
        if self.segments.is_empty()
            || self
                .latest_play_token
                .is_some_and(|latest| request.token < latest)
        {
            // 何も再生していない（再生の開始に失敗した直後など）か、前の再生についての遅れた要求
            reply.send(Ok(()));
            return;
        }
        // 同じ曲をすでに用意していれば、番号だけを付け替える
        if let Some(next) = self
            .next
            .as_mut()
            .filter(|next| next.path == request.path && next.region == request.region)
        {
            next.token = request.token;
            reply.send(Ok(()));
            return;
        }
        // 同じ曲を開いている途中なら、開き終えるのを待って、この要求の曲として用意する
        // （前の要求には、成功を返す）
        if let Some(opening) = self.opening.as_mut().filter(|opening| {
            opening.request.path == request.path && opening.request.region == request.region
        }) {
            opening.request = request;
            opening.reply = reply;
            return;
        }
        self.next = None;
        self.open_next(request, reply);
    }

    /// 続けて再生する曲のデコーダーを、別のスレッドで開き始める（開き終えたら`NextOpened`が届く）
    ///
    /// 開いている途中の要求があれば、取り消す（その結果は、届いても捨てる）。
    fn open_next(&mut self, request: PlayRequest, reply: NextReply) {
        self.last_open_id += 1;
        let id = self.last_open_id;
        let open = self.open_decoder.clone();
        let path = request.path.clone();
        let region = request.region;
        let commands = self.commands.clone();
        let spawned = thread::Builder::new()
            .name("playback-open-next".to_string())
            .spawn(move || {
                // 壊れたファイルでパニックしても、結果（エラー）は必ず届ける
                let result = catch_panic(|| open_track(&open, &path, region));
                // エンジンのスレッドが終わっていれば、届かなくてよい
                let _ = commands.send(Command::NextOpened { id, result });
            });
        match spawned {
            Ok(_) => self.opening = Some(OpeningNext { id, request, reply }),
            Err(e) => {
                self.opening = None;
                reply.send(Err(AppError::Playback(format!(
                    "続けて再生する曲を準備できません: {}",
                    e
                ))));
            }
        }
    }

    /// 続けて再生する曲のデコーダーを開き終えた: 今の要求のものなら、続けて再生する曲にする
    fn next_opened(&mut self, id: u64, result: AppResult<TrackDecoder>) {
        // 開いている間に、別の曲を用意した・再生を止めた: 開いたデコーダーは捨てる
        let Some(opening) = self.opening.take_if(|opening| opening.id == id) else {
            return;
        };
        let decoder = match result {
            Ok(decoder) => decoder,
            Err(e) => {
                log::warn!("Cannot open the next track: {}", e);
                opening.reply.send(Err(e));
                return;
            }
        };
        let gain = self.gain_of(&opening.request.replay_gain);
        let deck = Deck::new(opening.request, decoder, gain);
        if self.decode_finished && self.deferred_failure.is_none() && self.output.is_some() {
            // 再生中の曲のデコードは終わっている（鳴り終わるのを待っている）ため、すぐに続ける
            self.start_next(deck);
        } else {
            // デコードの途中か、失敗した曲が鳴り終わるのを待っている（失敗を知らせた時に、手放す）。
            // デバイスが外れて出力を閉じている間も、再開するまで持っておく
            self.next = Some(deck);
        }
        opening.reply.send(Ok(()));
    }

    /// 再生を止め、再生中の曲・続けて再生する曲を手放す（出力は、しばらく開いたままにする）
    fn stop_playback(&mut self) {
        if let Some(output) = &mut self.output {
            output.discard_buffered();
        }
        self.current = None;
        self.next = None;
        self.opening = None;
        self.fade = None;
        self.converter = None;
        self.decode_finished = false;
        self.pending.clear();
        self.pending_offset = 0;
        self.segments.clear();
        self.end_frame = None;
        self.deferred_failure = None;
        self.held_position = None;
        self.device_check = None;
        self.set_paused(false);
        self.idle_since = Some(Instant::now());
    }

    /// 鳴っている曲を再生できなくなった: 再生を止め、フロントエンドへ知らせる
    ///
    /// `play`の途中なら、知らせずに`play`の結果として返す（`failure_in_play`）。
    fn fail(&mut self, error: AppError) {
        let token = self.segments.front().map(|segment| segment.token);
        log::error!("Cannot continue playback: {}", error);
        self.stop_playback();
        if self.in_play {
            self.failure_in_play.get_or_insert(error);
            return;
        }
        if let Some(token) = token {
            (self.emit)(PlaybackEvent::Failed { token, error });
        }
    }

    /// デコードしている曲（`current`）のデコードに失敗した
    ///
    /// 鳴っている曲なら、再生を止めて知らせる（`fail`）。まだ鳴っていない、続けて再生する曲なら、
    /// 前の曲は最後まで鳴らし、失敗した曲は書けた所までで終える（`deferred_failure`）。
    fn fail_decoding(&mut self, error: AppError) {
        let token = self.current.as_ref().map(|deck| deck.token);
        match token {
            Some(token)
                if self
                    .segments
                    .front()
                    .is_some_and(|front| front.token != token) =>
            {
                log::warn!(
                    "Failed to decode the next track; playing the current track to the end: {}",
                    error
                );
                // 変換器に残っている、失敗した曲の音声を出し切る
                if let Some(converter) = &mut self.converter
                    && let Err(e) = converter.flush(&mut self.pending)
                {
                    log::warn!("Cannot flush the resampler at the end of the track: {}", e);
                }
                self.end_with_failure(token, error);
            }
            _ => self.fail(error),
        }
    }

    /// まだ鳴っていない曲（`token`）が失敗した: 書いた所までで終え、鳴り終わった時に`Failed`を送る
    fn end_with_failure(&mut self, token: u32, error: AppError) {
        self.decode_finished = true;
        self.end_frame = Some(self.write_position());
        self.deferred_failure = Some((token, error));
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if let Some(output) = &self.output {
            output.shared.set_paused(paused);
        }
    }

    // ---------- デコードとリングバッファへの書き込み ----------

    /// リングバッファが埋まるまで、デコードした音声を書く
    fn pump(&mut self) {
        loop {
            let Some(output) = &mut self.output else {
                return;
            };
            // 変換済みの音声を書く（フレームの途中で切らないよう、偶数個ずつ）
            if self.pending_offset < self.pending.len() {
                let slots = output.producer.slots() / OUTPUT_CHANNELS * OUTPUT_CHANNELS;
                let count = slots.min(self.pending.len() - self.pending_offset);
                let chunk = &self.pending[self.pending_offset..self.pending_offset + count];
                let (written, _) = output.producer.push_partial_slice(chunk);
                output.pushed_frames += (written.len() / OUTPUT_CHANNELS) as u64;
                self.pending_offset += written.len();
                if self.pending_offset < self.pending.len() {
                    // リングバッファがいっぱい（捨てさせた古い音声で埋まっている間は、数えない）
                    if !output.filled && output.shared.frames_read() >= output.discarded_until {
                        output.filled = true;
                        output.reported_underruns = output.shared.underruns();
                    }
                    return;
                }
            }
            self.pending.clear();
            self.pending_offset = 0;

            if self.decode_finished {
                return;
            }
            if self.fade.is_some() {
                if let Err(e) = self.pump_fade() {
                    self.fail(e);
                    return;
                }
                continue;
            }
            // クロスフェードを始める位置に来ていれば始め、手前なら、その位置でかたまりを区切る
            let limit = match self.crossfade_plan() {
                Some((seconds, 0)) => {
                    self.begin_fade(seconds);
                    continue;
                }
                Some((_, frames_until_start)) => Some(frames_until_start),
                None => None,
            };
            let (Some(deck), Some(converter)) = (&mut self.current, &mut self.converter) else {
                return;
            };
            let result = match deck.decoder.next_chunk_limited(limit) {
                Ok(Some(samples)) => {
                    let start = self.pending.len();
                    let result = converter.process(samples, &mut self.pending);
                    apply_gain(
                        &mut self.pending[start..],
                        &mut deck.applied_gain,
                        deck.gain,
                    );
                    result
                }
                Ok(None) => {
                    self.finish_current_decode();
                    Ok(())
                }
                Err(e) => Err(e),
            };
            if let Err(e) = result {
                self.fail_decoding(e);
                return;
            }
        }
    }

    // ---------- クロスフェード ----------

    /// 曲の音量を補正する倍率（設定と、シャッフルモードかから決める）
    fn gain_of(&self, replay_gain: &ReplayGain) -> f32 {
        normalization_gain(replay_gain, self.normalization, self.shuffle)
    }

    /// 開いている曲の倍率を決め直す（次に書く音声から、滑らかに変わる）
    fn update_gains(&mut self) {
        let (normalization, shuffle) = (self.normalization, self.shuffle);
        let decks = [
            self.current.as_mut(),
            self.next.as_mut(),
            self.fade.as_mut().map(|fade| &mut fade.incoming),
        ];
        for deck in decks.into_iter().flatten() {
            deck.gain = normalization_gain(&deck.replay_gain, normalization, shuffle);
        }
    }

    /// 次の曲へクロスフェードする場合に、重ねる長さ（秒）と、始めるまでに書く前の曲のフレーム数
    /// （前の曲のサンプルレートでの数。0なら、今から始める）を返す
    ///
    /// 重ねる長さは、設定の秒数を上限に、どちらの曲も長さの半分まで、かつ前の曲の残りまで。
    /// 同じ曲の繰り返し（1曲リピート）と、長さの分からない曲は、クロスフェードせずに切れ目なく続ける。
    /// 設定がオンなら、同じアルバムの続きの曲（`AlbumPosition::is_followed_by`）も、切れ目なく続ける。
    fn crossfade_plan(&self) -> Option<(f64, u64)> {
        if self.crossfade_seconds <= 0.0 {
            return None;
        }
        let (current, next) = (self.current.as_ref()?, self.next.as_ref()?);
        if current.path == next.path && current.region == next.region {
            return None;
        }
        if self.crossfade_skip_album_tracks
            && let (Some(album), Some(next_album)) = (&current.album, &next.album)
            && album.is_followed_by(next_album)
        {
            return None;
        }
        let duration = current.decoder.duration_seconds()?;
        let remaining = current.decoder.remaining_seconds()?;
        let mut length = self.crossfade_seconds.min(duration / 2.0);
        if let Some(next_duration) = next.decoder.duration_seconds() {
            length = length.min(next_duration / 2.0);
        }
        if remaining <= MIN_CROSSFADE_SECONDS {
            // 続けて再生する曲が届くのが遅かった（残りがほとんどない）: 切れ目なく続ける
            return None;
        }
        let frames_until_start =
            ((remaining - length).max(0.0) * f64::from(current.decoder.sample_rate())).round();
        Some((remaining.min(length), frames_until_start as u64))
    }

    /// 続けて再生する曲を、前の曲の残り（`seconds`秒）に重ねて書き始める
    fn begin_fade(&mut self, seconds: f64) {
        let Some(output_rate) = self.output.as_ref().map(|output| output.sample_rate) else {
            return;
        };
        let Some(incoming) = self.next.take() else {
            return;
        };
        let converter = match Converter::new(
            incoming.decoder.sample_rate(),
            incoming.decoder.channels(),
            output_rate,
        ) {
            Ok(converter) => converter,
            Err(e) => {
                // 続けて再生できない曲: 続きがないものとして再生中の曲を終える
                // （フロントエンドが次の曲を通常の手順で再生し、そこでエラーを通知する）
                log::warn!("Cannot prepare the next track: {}", e);
                return;
            }
        };
        // 重なりの始まりが、次の曲の始まり（ここが鳴った時点で、曲が切り替わったと通知する）
        let start_frame = self.write_position();
        self.segments.push_back(incoming.segment(start_frame, 0.0));
        self.fade = Some(Fade {
            incoming,
            converter,
            outgoing_samples: Vec::new(),
            incoming_samples: Vec::new(),
            outgoing_finished: false,
            incoming_finished: false,
            incoming_error: None,
            mixed_frames: 0,
            total_frames: ((seconds * f64::from(output_rate)).round() as u64).max(1),
        });
    }

    /// クロスフェードの続きを書く: 前の曲の残りと次の曲の頭をデコードし、重ねて`pending`へ足す
    ///
    /// デコードの失敗は、鳴っている曲のものだけをエラーとして返す（`pump`が再生を止める）。
    /// 重なりが鳴る前の次の曲の失敗は、前の曲を最後まで鳴らしてから知らせ（`incoming_error`）、
    /// 重なりが鳴っている間の前の曲の失敗は、前の曲がそこで終わったものとして次の曲を続ける。
    fn pump_fade(&mut self) -> AppResult<()> {
        let audible = self.segments.front().map(|segment| segment.token);
        let (Some(fade), Some(outgoing), Some(converter)) =
            (&mut self.fade, &mut self.current, &mut self.converter)
        else {
            return Ok(());
        };

        // 短い方の音声を、1かたまり分デコードする
        if !fade.outgoing_finished && fade.outgoing_samples.len() <= fade.incoming_samples.len() {
            let start = fade.outgoing_samples.len();
            let decoded = match outgoing.decoder.next_chunk() {
                Ok(Some(samples)) => converter
                    .process(samples, &mut fade.outgoing_samples)
                    .map(|()| false),
                Ok(None) => converter.flush(&mut fade.outgoing_samples).map(|()| true),
                Err(e) => Err(e),
            };
            match decoded {
                Ok(finished) => fade.outgoing_finished = finished,
                // 重なりがまだ鳴っていない（前の曲が鳴っている）: 前の曲の失敗として止める
                Err(e) if audible == Some(outgoing.token) => return Err(e),
                Err(e) => {
                    log::warn!(
                        "Failed to decode the previous track; playing only the next track for the rest of the crossfade: {}",
                        e
                    );
                    fade.outgoing_finished = true;
                }
            }
            apply_gain(
                &mut fade.outgoing_samples[start..],
                &mut outgoing.applied_gain,
                outgoing.gain,
            );
        } else if !fade.incoming_finished {
            let start = fade.incoming_samples.len();
            let decoded = match fade.incoming.decoder.next_chunk() {
                Ok(Some(samples)) => fade
                    .converter
                    .process(samples, &mut fade.incoming_samples)
                    .map(|()| false),
                Ok(None) => Ok(true),
                Err(e) => Err(e),
            };
            match decoded {
                Ok(finished) => fade.incoming_finished = finished,
                // 重なりが鳴っている（次の曲が、鳴っている曲になっている）: 次の曲の失敗として止める
                Err(e) if audible == Some(fade.incoming.token) => return Err(e),
                Err(e) => {
                    log::warn!(
                        "Failed to decode the next track; playing the current track to the end: {}",
                        e
                    );
                    fade.incoming_finished = true;
                    fade.incoming_error = Some(e);
                }
            }
            let incoming = &mut fade.incoming;
            apply_gain(
                &mut fade.incoming_samples[start..],
                &mut incoming.applied_gain,
                incoming.gain,
            );
        }
        if fade.incoming_finished && fade.incoming_samples.len() < fade.outgoing_samples.len() {
            // 次の曲が重なりの途中で終わった（ごく短い曲）: 残りは無音として重ねる
            fade.incoming_samples
                .resize(fade.outgoing_samples.len(), 0.0);
        }
        if fade.outgoing_finished && fade.outgoing_samples.len() < fade.incoming_samples.len() {
            // 前の曲が予定より早く終わった（長さの情報より短いファイル）: 残りは無音として重ね、
            // 次の曲のフェードインを、重なりの終わりまで続ける
            fade.outgoing_samples
                .resize(fade.incoming_samples.len(), 0.0);
        }

        // 両方にある分を重ねる
        let samples = fade.outgoing_samples.len().min(fade.incoming_samples.len());
        let frames = samples / OUTPUT_CHANNELS;
        for frame in 0..frames {
            let (fade_out, fade_in) =
                crossfade_gains(fade.mixed_frames + frame as u64, fade.total_frames);
            for channel in 0..OUTPUT_CHANNELS {
                let index = frame * OUTPUT_CHANNELS + channel;
                self.pending.push(
                    fade.outgoing_samples[index] * fade_out
                        + fade.incoming_samples[index] * fade_in,
                );
            }
        }
        fade.outgoing_samples.drain(..frames * OUTPUT_CHANNELS);
        fade.incoming_samples.drain(..frames * OUTPUT_CHANNELS);
        fade.mixed_frames += frames as u64;

        // 前の曲が終わり、重なりの長さまで重ね終えたら（次の曲が先に終わった場合も）、
        // 次の曲を、通常の再生へ切り替える（どちらの音声も、重ね終えて残っていない）
        if fade.outgoing_finished
            && fade.outgoing_samples.is_empty()
            && (fade.mixed_frames >= fade.total_frames || fade.incoming_finished)
            && let Some(fade) = self.fade.take()
        {
            let failed = fade
                .incoming_error
                .map(|error| (fade.incoming.token, error));
            self.current = Some(fade.incoming);
            self.converter = Some(fade.converter);
            if let Some((token, error)) = failed {
                // 次の曲は、重なりの途中までで終える（重ねた分は、書いてある）
                self.end_with_failure(token, error);
            }
        }
        Ok(())
    }

    /// デコードが出力に間に合わず、音が途切れていたらログに残す
    ///
    /// 再生の開始・シークの直後（バッファがたまる前）と、曲の終わり（書く音声がもうない）は、
    /// バッファが空になるのが正常なため数えない。
    fn log_underruns(&mut self) {
        let Some(output) = &mut self.output else {
            return;
        };
        if !output.filled || self.decode_finished {
            return;
        }
        let underruns = output.shared.underruns();
        if underruns > output.reported_underruns {
            log::warn!(
                "Audio output underrun: decoding could not keep up ({} times)",
                underruns - output.reported_underruns
            );
            output.reported_underruns = underruns;
        }
    }

    /// これから書く音声の位置（リングバッファへ書いた数に、まだ書いていない分を足したフレーム数）
    fn write_position(&self) -> u64 {
        let pushed = self
            .output
            .as_ref()
            .map_or(0, |output| output.pushed_frames);
        pushed + ((self.pending.len() - self.pending_offset) / OUTPUT_CHANNELS) as u64
    }

    /// デコードしていた曲が終わった: 続けて再生する曲があれば、切れ目なく続ける
    fn finish_current_decode(&mut self) {
        match self.next.take() {
            Some(next) => self.start_next(next),
            None => {
                // 変換器の中に残っている音声を出し切り、鳴り終わるのを待つ
                if let Some(converter) = &mut self.converter
                    && let Err(e) = converter.flush(&mut self.pending)
                {
                    log::warn!("Cannot flush the resampler at the end of the track: {}", e);
                }
                self.decode_finished = true;
                self.end_frame = Some(self.write_position());
            }
        }
    }

    /// `deck`の音声を、これまでに書いた音声に続けて書き始める
    fn start_next(&mut self, deck: Deck) {
        let Some(output_rate) = self.output.as_ref().map(|output| output.sample_rate) else {
            return;
        };
        let (rate, channels) = (deck.decoder.sample_rate(), deck.decoder.channels());
        // 形式が同じなら変換器を使い回す（変換器の中の、前の曲の終わりと切れ目なくつながる）
        let reusable = self
            .converter
            .as_ref()
            .is_some_and(|converter| converter.matches(rate, channels, output_rate));
        if !reusable {
            if let Some(converter) = &mut self.converter
                && let Err(e) = converter.flush(&mut self.pending)
            {
                log::warn!("Cannot flush the resampler at the end of the track: {}", e);
            }
            match Converter::new(rate, channels, output_rate) {
                Ok(converter) => self.converter = Some(converter),
                Err(e) => {
                    // 続けて再生できない曲: 続きがないものとして再生中の曲を終える
                    // （フロントエンドが次の曲を通常の手順で再生し、そこでエラーを通知する）
                    log::warn!("Cannot prepare the next track: {}", e);
                    self.decode_finished = true;
                    self.end_frame = Some(self.write_position());
                    return;
                }
            }
        }
        let start_frame = self.write_position();
        self.segments.push_back(deck.segment(start_frame, 0.0));
        self.current = Some(deck);
        self.decode_finished = false;
        self.end_frame = None;
    }

    /// 鳴っている曲の中の、指定した位置（秒）から書き直す（シーク・出力の開き直し）
    ///
    /// 持っているデッキ（デコードしている曲と、クロスフェードで重ね始めていた曲）から、鳴っている曲と
    /// その次の曲を、番号で探す。鳴っている曲のデッキがなければ（デコードを終えていた）、開き直す。
    /// 次の曲は、頭から用意し直して続けて再生する曲にし、ほかのデッキは手放す。
    fn reposition(&mut self, seconds: f64) -> AppResult<()> {
        let Some(front) = self.segments.front().cloned() else {
            return Ok(());
        };
        let output = self.output.as_mut().ok_or_else(output_closed)?;
        output.discard_buffered();
        let output_rate = output.sample_rate;
        self.pending.clear();
        self.pending_offset = 0;
        // 失敗した次の曲は、頭から用意し直す（もう一度失敗すれば、その時に知らせる）
        self.deferred_failure = None;

        // 書き始めていた曲を、続けて再生する曲として用意し直すか（その後に別の曲が伝えられて、
        // 用意している・開いている途中なら、そちらを使う）
        let keep_upcoming = self.next.is_none() && self.opening.is_none();
        let upcoming_token = self.segments.get(1).map(|segment| segment.token);

        let mut decks: Vec<(Deck, Option<Converter>)> = Vec::new();
        if let Some(current) = self.current.take() {
            decks.push((current, self.converter.take()));
        }
        if let Some(fade) = self.fade.take() {
            decks.push((fade.incoming, Some(fade.converter)));
        }
        let mut audible = None;
        for (mut deck, converter) in decks {
            if deck.token == front.token {
                audible = Some((deck, converter));
            } else if keep_upcoming
                && Some(deck.token) == upcoming_token
                && deck.decoder.seek(0.0).is_ok()
            {
                self.next = Some(deck);
            }
        }

        let (mut deck, converter) = match audible {
            Some(found) => found,
            None => {
                // 鳴っている曲のデコードは終わり、続きの曲を書き始めていた。鳴っている曲を開き直す。
                // 開き直すのは、このスレッドで待つ（たまっていた音声は捨てたため、開く間は
                // シークの待ち時間になるだけで、鳴っている音声は途切れない）
                let request = PlayRequest {
                    token: front.token,
                    path: front.path.clone(),
                    region: front.region,
                    start_seconds: 0.0,
                    replay_gain: front.replay_gain.clone(),
                    album: front.album.clone(),
                };
                let decoder = open_track(&self.open_decoder, &front.path, front.region)?;
                let gain = self.gain_of(&request.replay_gain);
                (Deck::new(request, decoder, gain), None)
            }
        };
        let position = deck.decoder.seek(seconds)?;
        let (rate, channels) = (deck.decoder.sample_rate(), deck.decoder.channels());
        self.converter = Some(match converter {
            Some(mut converter) if converter.matches(rate, channels, output_rate) => {
                converter.reset();
                converter
            }
            _ => Converter::new(rate, channels, output_rate)?,
        });

        // シークの後は、倍率を途中から滑らかに変える必要がない
        deck.applied_gain = deck.gain;
        self.current = Some(deck);

        let start_frame = self
            .output
            .as_ref()
            .ok_or_else(output_closed)?
            .pushed_frames;
        self.segments.clear();
        self.segments.push_back(Segment {
            start_frame,
            base_seconds: position,
            ..front
        });
        self.decode_finished = false;
        self.end_frame = None;
        Ok(())
    }

    // ---------- 鳴っている位置 ----------

    /// 取り出されたフレーム数から、鳴っている曲の切り替わりを確かめて知らせる
    fn advance_audible(&mut self) {
        let Some(output) = &self.output else {
            return;
        };
        let frames_read = output.shared.frames_read();

        let mut advanced = false;
        while self.segments.len() > 1 && frames_read >= self.segments[1].start_frame {
            self.segments.pop_front();
            let front = &self.segments[0];
            (self.emit)(PlaybackEvent::Advanced {
                token: front.token,
                duration: front.duration,
            });
            advanced = true;
        }
        if advanced {
            self.report_position(true);
        }
    }

    /// 取り出されたフレーム数から、鳴っている曲の切り替わりと、再生の終わりを確かめる
    fn update_audible(&mut self) {
        self.advance_audible();
        let Some(output) = &self.output else {
            return;
        };
        let frames_read = output.shared.frames_read();

        if let Some(end_frame) = self.end_frame
            && frames_read >= end_frame
            && self.pending_offset >= self.pending.len()
            && let Some(token) = self.segments.front().map(|segment| segment.token)
        {
            // デコードに失敗した曲が、書けた所まで鳴り終わった: `Ended`の代わりに`Failed`を送る
            let failure = self
                .deferred_failure
                .take()
                .filter(|(failed, _)| *failed == token);
            self.stop_playback();
            (self.emit)(match failure {
                Some((token, error)) => PlaybackEvent::Failed { token, error },
                None => PlaybackEvent::Ended { token },
            });
        }
    }

    /// 鳴っている曲の番号と、再生位置（秒）
    fn position(&self) -> Option<(u32, f64)> {
        let front = self.segments.front()?;
        if let Some(position) = self.held_position {
            return Some((front.token, position));
        }
        let output = self.output.as_ref()?;
        let played = output
            .shared
            .frames_read()
            .saturating_sub(front.start_frame);
        let mut position = front.base_seconds + played as f64 / f64::from(output.sample_rate);
        if let Some(duration) = front.duration {
            position = position.min(duration);
        }
        Some((front.token, position))
    }

    /// 再生位置を通知する（`force`がfalseなら、再生中に一定の間隔で）
    fn report_position(&mut self, force: bool) {
        if !force && (self.paused || self.last_position_at.elapsed() < POSITION_INTERVAL) {
            return;
        }
        if let Some((token, position)) = self.position() {
            (self.emit)(PlaybackEvent::Position { token, position });
            self.last_position_at = Instant::now();
        }
    }

    // ---------- 出力 ----------

    fn open_output(&mut self) -> AppResult<()> {
        self.output_generation += 1;
        let generation = self.output_generation;
        let commands = self.commands.clone();
        let effects = self.effects.clone();
        let shared = RenderShared::new(self.volume, self.paused);
        shared.set_speed(self.speed);
        let event_shared = shared.clone();

        let mut link = None;
        let handle = self.backend.open(
            self.device_id.as_deref(),
            &mut |sample_rate| {
                let frames = ((f64::from(sample_rate) * BUFFER_SECONDS) as usize).max(1024);
                let (producer, consumer) = rtrb::RingBuffer::new(frames * OUTPUT_CHANNELS);
                link = Some((producer, sample_rate));
                Renderer::new(consumer, shared.clone(), sample_rate).with_effects(effects.clone())
            },
            Box::new(move |event| {
                // OSの既定のデバイスで開いた出力は、外れると、OSが次の既定のデバイスへつなぎ替える。
                // エンジンが出力を閉じるまでの間に、そこから音が出続けないよう、先に音を止める
                event_shared.set_paused(true);
                let _ = commands.send(Command::Output { generation, event });
            }),
        )?;
        let (producer, sample_rate) = link.ok_or_else(output_closed)?;
        self.output = Some(Output {
            handle,
            producer,
            shared,
            sample_rate,
            running: false,
            pushed_frames: 0,
            discarded_until: 0,
            filled: false,
            reported_underruns: 0,
        });
        Ok(())
    }

    /// 出力を動かす。動かせなければ、出力を開き直してやり直す（デバイスが外れていた場合など）
    fn start_output(&mut self) {
        if let Err(e) = self.try_start_output() {
            log::warn!("Reopening the audio output: {}", e);
            self.reopen_output();
        }
    }

    fn try_start_output(&mut self) -> AppResult<()> {
        let output = self.output.as_mut().ok_or_else(output_closed)?;
        if !output.running {
            output.handle.start()?;
            output.running = true;
        }
        Ok(())
    }

    /// 出力から、出力先の変更・デバイスが外れたことの通知が届いた
    ///
    /// 使っていたデバイスが外れたら、一時停止する（ほかのデバイスから、いきなり音を出さない）。
    /// 利用者が出力先を切り替えただけなら（使っていたデバイスは残っている）、続ける。
    fn handle_output_event(&mut self, event: OutputEvent) {
        if self.segments.is_empty() {
            // 再生していなければ、次に再生するときに開く
            self.output = None;
            return;
        }
        // 確かめている途中に届いた通知では、出力はもう閉じている
        let device_id = match (&self.device_check, &self.output) {
            (Some(check), _) => Some(check.device_id.clone()),
            (None, Some(output)) => output.handle.device_id().map(str::to_string),
            // 外れて一時停止した後に、同じ出力から遅れて届いた
            (None, None) => return,
        };
        let is_lost = event == OutputEvent::DeviceLost
            || device_id
                .as_deref()
                .is_some_and(|id| !self.backend.is_available(id));
        if is_lost {
            self.pause_for_lost_device();
        } else if self.device_check.is_some() {
            // 続けて変わった: 今の確認を続ける
        } else if let Some(device_id) = device_id.filter(|_| !self.paused) {
            let now = Instant::now();
            self.hold_output();
            self.device_check = Some(DeviceCheck {
                device_id,
                next_at: now + DEVICE_CHECK_INTERVAL,
                resume_at: now + DEVICE_CHECK_TIME,
            });
        } else {
            self.reopen_output();
        }
    }

    /// 出力先が変わった後の確認を進める: 使っていたデバイスが外れたら一時停止し、
    /// 確かめる時間が過ぎたら、出力を開き直して続ける
    fn continue_device_check(&mut self) {
        let now = Instant::now();
        let Some(check) = self
            .device_check
            .as_mut()
            .filter(|check| now >= check.next_at)
        else {
            return;
        };
        check.next_at = now + DEVICE_CHECK_INTERVAL;
        if !self.backend.is_available(&check.device_id) {
            self.pause_for_lost_device();
        } else if now >= check.resume_at {
            self.reopen_output();
        }
    }

    /// 使っていたデバイスが外れた: 出力を閉じて一時停止し、再生中だったなら知らせる
    ///
    /// 出力は、再開した時に開く。デバイスが戻っても、自動では再開しない。
    fn pause_for_lost_device(&mut self) {
        self.hold_output();
        self.device_check = None;
        if self.paused {
            return;
        }
        log::info!("Paused because the output device was lost");
        self.set_paused(true);
        self.idle_since = Some(Instant::now());
        self.report_position(true);
        if let Some(token) = self.segments.front().map(|segment| segment.token) {
            (self.emit)(PlaybackEvent::DeviceLost { token });
        }
    }

    /// 再生中の曲を残したまま出力を閉じ、鳴っていた位置を覚えておく
    fn hold_output(&mut self) {
        // 次の曲へ切り替わった直後なら、先に知らせておく（位置を、前の曲の終わりとして覚えない）
        self.advance_audible();
        self.held_position = Some(self.position().map_or(0.0, |(_, position)| position));
        self.output = None;
    }

    /// 出力を閉じている間のシーク: 再開する位置だけを動かす
    fn move_held_position(&mut self, seconds: f64) {
        let duration = self.segments.front().and_then(|front| front.duration);
        self.held_position = Some(seconds.clamp(0.0, duration.unwrap_or(f64::MAX).max(0.0)));
        self.report_position(true);
    }

    /// 出力を開き直し、鳴っていた曲を同じ位置から続ける（出力先・デバイスの設定が変わった場合）
    fn reopen_output(&mut self) {
        let position = self.position().map_or(0.0, |(_, position)| position);
        let check = self.device_check.take();
        self.held_position = None;
        self.output = None;
        if self.segments.is_empty() {
            // 再生していなければ、次に再生するときに開く
            return;
        }
        let reopened = self
            .open_output()
            .and_then(|()| self.reposition(position))
            .and_then(|()| {
                if self.paused {
                    return Ok(());
                }
                // 開いている間（0.2秒ほど）に外れていたら、鳴らさずに一時停止する
                if check.is_some_and(|check| !self.backend.is_available(&check.device_id)) {
                    self.pause_for_lost_device();
                    return Ok(());
                }
                self.pump();
                self.try_start_output()
            });
        if let Err(e) = reopened {
            self.fail(e);
        }
    }

    /// 再生していない間は出力を止め、何も再生しない状態が続いたら閉じる
    ///
    /// 出力を動かしたままにすると、無音を出しているだけでもOSがスリープしなくなる。
    fn release_idle_output(&mut self) {
        let Some(idle_since) = self.idle_since else {
            return;
        };
        let idle = idle_since.elapsed();
        if let Some(output) = &mut self.output
            && output.running
            && idle >= OUTPUT_STOP_DELAY
        {
            if let Err(e) = output.handle.stop() {
                log::warn!("{}", e);
            }
            output.running = false;
        }
        if self.segments.is_empty() && idle >= OUTPUT_CLOSE_DELAY {
            self.output = None;
        }
    }
}

/// より新しい再生の要求を先に受け取っていた場合のエラー（フロントエンドは、古い要求の結果を捨てる）
fn superseded() -> AppError {
    AppError::Playback("新しい再生の要求があったため、取り消しました".to_string())
}

impl Deck {
    /// デコーダーを開いた曲から、デッキを作る（`gain`は、音量の正規化の倍率）
    fn new(request: PlayRequest, decoder: TrackDecoder, gain: f32) -> Self {
        Self {
            token: request.token,
            path: request.path,
            region: request.region,
            decoder,
            replay_gain: request.replay_gain,
            album: request.album,
            gain,
            applied_gain: gain,
        }
    }

    /// この曲の音声を`start_frame`から書き始める時の、書いた範囲の記録
    fn segment(&self, start_frame: u64, base_seconds: f64) -> Segment {
        Segment {
            token: self.token,
            path: self.path.clone(),
            region: self.region,
            replay_gain: self.replay_gain.clone(),
            album: self.album.clone(),
            start_frame,
            base_seconds,
            duration: self.decoder.duration_seconds(),
        }
    }
}

/// サンプル（ステレオのインターリーブ）に、音量の正規化の倍率をかける
///
/// 倍率が変わった直後（設定を変えた時）は、このかたまりの中で前の倍率から滑らかに変える。
fn apply_gain(samples: &mut [f32], applied: &mut f32, target: f32) {
    if samples.is_empty() {
        return;
    }
    let from = std::mem::replace(applied, target);
    if from == target {
        if target != 1.0 {
            samples.iter_mut().for_each(|sample| *sample *= target);
        }
        return;
    }
    let frames = samples.len() / OUTPUT_CHANNELS;
    for (index, frame) in samples
        .as_chunks_mut::<OUTPUT_CHANNELS>()
        .0
        .iter_mut()
        .enumerate()
    {
        let gain = from + (target - from) * (index + 1) as f32 / frames as f32;
        frame.iter_mut().for_each(|sample| *sample *= gain);
    }
}

fn output_closed() -> AppError {
    AppError::Playback("音声の出力を準備できません".to_string())
}

#[cfg(test)]
mod tests;
