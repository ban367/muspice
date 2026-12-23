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
                    self.report_position(true);
                }
            }
            Command::Resume => {
                if !self.segments.is_empty() && self.paused {
                    self.set_paused(false);
                    self.idle_since = None;
                    // 出力を動かす前に、鳴らす音声を書いておく（一時停止中に出力を開き直した場合は、
                    // リングバッファが空のため）
                    self.pump();
                    self.start_output();
                }
            }
            Command::Seek(seconds) => {
                if !self.segments.is_empty() {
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
                    self.reopen_output();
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
                    match event {
                        OutputEvent::DeviceChanged => self.reopen_output(),
                    }
                }
            }
            Command::Shutdown => return false,
        }
        true
    }

    /// 定期的な処理: リングバッファの補充、鳴っている曲の確認、再生位置の通知、使っていない出力の停止
    fn tick(&mut self) {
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

        let decoder = match prepared {
            Some(deck) => deck.decoder,
            None => open_track(&self.open_decoder, &request.path, request.region)?,
        };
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
        };

        self.segments
            .push_back(deck.segment(output.pushed_frames, 0.0));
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
        if self.decode_finished && self.deferred_failure.is_none() {
            // 再生中の曲のデコードは終わっている（鳴り終わるのを待っている）ため、すぐに続ける
            self.start_next(deck);
        } else {
            // デコードの途中か、失敗した曲が鳴り終わるのを待っている（失敗を知らせた時に、手放す）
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

    /// 取り出されたフレーム数から、鳴っている曲の切り替わりと、再生の終わりを確かめる
    fn update_audible(&mut self) {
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
        let (volume, speed, paused) = (self.volume, self.speed, self.paused);
        let effects = self.effects.clone();

        let mut link = None;
        let handle = self.backend.open(
            self.device_id.as_deref(),
            &mut |sample_rate| {
                let frames = ((f64::from(sample_rate) * BUFFER_SECONDS) as usize).max(1024);
                let (producer, consumer) = rtrb::RingBuffer::new(frames * OUTPUT_CHANNELS);
                let shared = RenderShared::new(volume, paused);
                shared.set_speed(speed);
                link = Some((producer, shared.clone(), sample_rate));
                Renderer::new(consumer, shared, sample_rate).with_effects(effects.clone())
            },
            Box::new(move |event| {
                let _ = commands.send(Command::Output { generation, event });
            }),
        )?;
        let (producer, shared, sample_rate) = link.ok_or_else(output_closed)?;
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

    /// 出力を開き直し、鳴っていた曲を同じ位置から続ける（出力先・デバイスの設定が変わった場合）
    fn reopen_output(&mut self) {
        let position = self.position().map_or(0.0, |(_, position)| position);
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
                    Ok(())
                } else {
                    self.pump();
                    self.try_start_output()
                }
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
mod tests {
    use super::super::block_decoder::BlockSource;
    use super::super::decoder::tests::{temp_dir, wav_sample, write_wav, write_wav_samples};
    use super::*;
    use crate::settings::VolumeNormalization;
    use std::sync::Mutex;

    /// テスト用の出力のサンプルレート
    const RATE: u32 = 8_000;

    /// 音声デバイスの代わりに、テストから音声を取り出せる出力
    #[derive(Default)]
    struct FakeOutput {
        renderer: Option<Renderer>,
        on_event: Option<Box<dyn FnMut(OutputEvent) + Send>>,
        running: bool,
        /// 出力を開いた回数と、最後に開いたときのデバイス
        opened: usize,
        device_id: Option<String>,
        sample_rate: u32,
        /// 次に出力を動かすときに失敗させる
        fail_next_start: bool,
        /// 出力を動かすたびに失敗させる（デバイスが使えない）
        fail_all_starts: bool,
        /// イコライザとリミッターをつないだままにする（既定では外す。リミッターは音声を
        /// 先読みの時間だけ遅らせるため、取り出した音声の位置を確かめにくい）
        keep_effects: bool,
    }

    struct FakeBackend(Arc<Mutex<FakeOutput>>);

    impl OutputBackend for FakeBackend {
        fn open(
            &mut self,
            device_id: Option<&str>,
            make_renderer: &mut dyn FnMut(u32) -> Renderer,
            on_event: Box<dyn FnMut(OutputEvent) + Send>,
        ) -> AppResult<Box<dyn OutputHandle>> {
            let mut output = self.0.lock().unwrap();
            let renderer = make_renderer(output.sample_rate);
            output.renderer = Some(if output.keep_effects {
                renderer
            } else {
                renderer.without_effects()
            });
            output.on_event = Some(on_event);
            output.running = false;
            output.opened += 1;
            output.device_id = device_id.map(str::to_string);
            Ok(Box::new(FakeHandle(self.0.clone())))
        }
    }

    struct FakeHandle(Arc<Mutex<FakeOutput>>);

    impl OutputHandle for FakeHandle {
        fn start(&mut self) -> AppResult<()> {
            let mut output = self.0.lock().unwrap();
            if output.fail_all_starts || std::mem::take(&mut output.fail_next_start) {
                return Err(AppError::Playback("start failed".to_string()));
            }
            output.running = true;
            Ok(())
        }

        fn stop(&mut self) -> AppResult<()> {
            self.0.lock().unwrap().running = false;
            Ok(())
        }
    }

    /// 途中で読めなくなる曲の、1ブロックのフレーム数
    const BLOCK_FRAMES: u64 = 400;

    /// 途中で読めなくなる曲の音声の値（ほかの曲と見分けるため、一定の値）
    const FAILING_VALUE: f32 = 0.25;

    /// 頭から`readable_blocks`ブロックまで読めて、その後で読めなくなる曲（ファイルの読み取りの失敗）
    struct FailingSource {
        readable_blocks: usize,
        total_frames: u64,
    }

    impl BlockSource for FailingSource {
        fn sample_rate(&self) -> u32 {
            RATE
        }

        fn channels(&self) -> usize {
            1
        }

        fn total_frames(&self) -> u64 {
            self.total_frames
        }

        fn block_range(&mut self, index: usize) -> AppResult<Option<(u64, u64)>> {
            if index >= self.readable_blocks {
                return Err(AppError::Playback("read failed".to_string()));
            }
            let start = index as u64 * BLOCK_FRAMES;
            Ok((start < self.total_frames)
                .then(|| (start, BLOCK_FRAMES.min(self.total_frames - start))))
        }

        fn find_block(&mut self, frame: u64) -> AppResult<Option<usize>> {
            Ok((frame < self.total_frames).then_some((frame / BLOCK_FRAMES) as usize))
        }

        fn decode_block(&mut self, index: usize, out: &mut Vec<f32>) -> AppResult<()> {
            let (_, frames) = self.block_range(index)?.expect("there should be a block");
            out.clear();
            out.resize(frames as usize, FAILING_VALUE);
            Ok(())
        }
    }

    /// 既定の設定（既定の出力デバイス・音量の正規化なし・クロスフェードなし）
    fn options() -> PlaybackOptions {
        PlaybackOptions {
            output_device_id: None,
            normalization: Normalization::OFF,
            crossfade_seconds: 0,
            crossfade_skip_album_tracks: true,
            crossfeed: None,
        }
    }

    fn request(token: u32, path: &Path) -> PlayRequest {
        PlayRequest {
            token,
            path: path.to_path_buf(),
            region: None,
            replay_gain: ReplayGain::default(),
            album: None,
        }
    }

    /// エンジンをスレッドなしで動かす（コマンドの処理と定期的な処理を、テストから順に呼ぶ）
    struct Harness {
        engine: Engine,
        output: Arc<Mutex<FakeOutput>>,
        events: Arc<Mutex<Vec<PlaybackEvent>>>,
        commands: Receiver<Command>,
        /// イコライザの設定（`PlaybackEngine::set_equalizer`が書くもの）
        effects: Arc<EffectParams>,
        dir: PathBuf,
    }

    impl Harness {
        fn new() -> Self {
            Self::with_options(options())
        }

        fn with_options(options: PlaybackOptions) -> Self {
            let output = Arc::new(Mutex::new(FakeOutput {
                sample_rate: RATE,
                ..FakeOutput::default()
            }));
            let events = Arc::new(Mutex::new(Vec::new()));
            let (sender, commands) = mpsc::channel();
            let sink = events.clone();
            let effects = Arc::new(EffectParams::default());
            let engine = Engine::new(
                Box::new(FakeBackend(output.clone())),
                options,
                effects.clone(),
                Box::new(move |event| sink.lock().unwrap().push(event)),
                sender,
            );
            Self {
                engine,
                output,
                events,
                commands,
                effects,
                dir: temp_dir("engine"),
            }
        }

        /// 長さ`frames`のWAV（出力と同じサンプルレート・モノラル）を作る
        fn track(&self, name: &str, frames: u32) -> PathBuf {
            self.track_with_rate(name, RATE, frames)
        }

        fn track_with_rate(&self, name: &str, rate: u32, frames: u32) -> PathBuf {
            let path = self.dir.join(name);
            write_wav(&path, rate, 1, frames);
            path
        }

        fn play(&mut self, token: u32, path: &Path) -> AppResult<PlaybackTrackInfo> {
            let result = self.engine.play(request(token, path));
            self.engine.tick();
            result
        }

        /// 続けて再生する曲を伝え、別のスレッドで開くなら開き終えるのを待って、結果を返す
        fn set_next(&mut self, token: u32, path: &Path) -> AppResult<()> {
            self.set_next_request(Some(request(token, path)))
        }

        fn set_next_request(&mut self, request: Option<PlayRequest>) -> AppResult<()> {
            let result = self.send_next(request);
            if self.engine.opening.is_some() {
                self.wait_opened();
            }
            result.try_recv().expect("no result was returned")
        }

        /// 続けて再生する曲を伝える（開き終えるのを待たない。結果は、返り値から受け取る）
        fn send_next(&mut self, request: Option<PlayRequest>) -> Receiver<AppResult<()>> {
            let (reply, result) = mpsc::sync_channel(1);
            self.send(Command::SetNext { request, reply });
            result
        }

        /// 別のスレッドで開いていた曲を開き終えるのを待ち、エンジンに受け取らせる
        fn wait_opened(&mut self) {
            loop {
                let command = self
                    .commands
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the opened notification did not arrive");
                let opened = matches!(command, Command::NextOpened { .. });
                self.send(command);
                if opened {
                    return;
                }
            }
        }

        /// 開くと、頭から`readable_frames`フレームまで読めて、その後で読めなくなる曲を作る
        /// （長さは`total_frames`。ほかのファイルは、そのまま開く）
        fn failing_track(
            &mut self,
            name: &str,
            readable_frames: u64,
            total_frames: u64,
        ) -> PathBuf {
            let failing = self.dir.join(name);
            let path = failing.clone();
            let readable_blocks = (readable_frames / BLOCK_FRAMES) as usize;
            self.engine.open_decoder = Arc::new(move |path: &Path| {
                if path == failing {
                    TrackDecoder::from_block_source(Box::new(FailingSource {
                        readable_blocks,
                        total_frames,
                    }))
                } else {
                    TrackDecoder::open(path)
                }
            });
            path
        }

        /// `path`を開くのを、返した送り口から送るまで（送り口を捨てるまで）待たせる
        fn hold_opening(&mut self, path: &Path) -> Sender<()> {
            let (release, released) = mpsc::channel::<()>();
            let released = Mutex::new(released);
            let held = path.to_path_buf();
            self.engine.open_decoder = Arc::new(move |path: &Path| {
                if path == held {
                    let _ = released.lock().unwrap().recv();
                }
                TrackDecoder::open(path)
            });
            release
        }

        /// 出力のコールバックで、音声が途切れた回数
        fn underruns(&self) -> u64 {
            self.engine.output.as_ref().unwrap().shared.underruns()
        }

        fn send(&mut self, command: Command) {
            assert!(self.engine.handle(command));
            self.engine.tick();
        }

        /// 出力のコールバックの代わりに`frames`フレームを取り出し、左チャンネルの値を返す
        /// （取り出せた分だけ。出力が止まっていれば空）
        fn render(&mut self, frames: usize) -> Vec<f32> {
            let mut played = Vec::new();
            // エンジンがリングバッファを補充しながら、少しずつ取り出す。
            // 続けて何も取り出せなくなったら（再生の終わり・一時停止）やめる
            let mut stalled = 0;
            while played.len() < frames && stalled < 3 {
                let want = (frames - played.len()).min(100);
                {
                    let mut output = self.output.lock().unwrap();
                    if !output.running {
                        break;
                    }
                    let renderer = output.renderer.as_mut().unwrap();
                    let mut buffer = vec![0.0f32; want * 2];
                    // 読み捨て（シークなど）の分を除いた、鳴らしたフレームだけを数える
                    renderer.render(&mut [], 2);
                    let before = renderer.frames_read();
                    renderer.render(&mut buffer, 2);
                    let read = (renderer.frames_read() - before) as usize;
                    played.extend(
                        buffer
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .take(read)
                            .map(|frame| frame[0]),
                    );
                    stalled = if read == 0 { stalled + 1 } else { 0 };
                }
                self.engine.tick();
            }
            played
        }

        /// 出力のコールバックの代わりに`frames`フレームを取り出す（取り出した音声は確かめない。
        /// 再生速度を変えている間は、取り出したフレーム数と出力のフレーム数が一致しないため）
        fn pump(&mut self, frames: usize) {
            for _ in 0..frames / 100 {
                {
                    let mut output = self.output.lock().unwrap();
                    if !output.running {
                        break;
                    }
                    let renderer = output.renderer.as_mut().unwrap();
                    renderer.render(&mut [0.0f32; 200], 2);
                }
                self.engine.tick();
            }
        }

        /// 出力からの通知（デバイスの変更など）を起こし、エンジンに処理させる
        fn fire_output_event(&mut self, event: OutputEvent) {
            let mut on_event = self.output.lock().unwrap().on_event.take().unwrap();
            on_event(event);
            while let Ok(command) = self.commands.try_recv() {
                assert!(self.engine.handle(command));
            }
            self.engine.tick();
        }

        fn take_events(&self) -> Vec<PlaybackEvent> {
            std::mem::take(&mut self.events.lock().unwrap())
        }

        /// 再生位置の通知を除いたイベント
        fn take_transitions(&self) -> Vec<PlaybackEvent> {
            self.take_events()
                .into_iter()
                .filter(|event| !matches!(event, PlaybackEvent::Position { .. }))
                .collect()
        }

        fn position(&self) -> f64 {
            self.engine
                .position()
                .map_or(-1.0, |(_, position)| position)
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn expected(frame: u32) -> f32 {
        f32::from(wav_sample(frame, 0)) / 32768.0
    }

    /// `played`の`index`番目が、曲の`frame`番目のサンプルか
    fn assert_sample(played: &[f32], index: usize, frame: u32) {
        assert!(
            (played[index] - expected(frame)).abs() < 1e-4,
            "index {index}: {} vs frame {frame} ({})",
            played[index],
            expected(frame)
        );
    }

    #[test]
    fn test_plays_a_track_to_the_end() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 4_000);

        let info = harness.play(1, &path).unwrap();
        assert_eq!(info.duration, Some(0.5));
        assert!(harness.output.lock().unwrap().running);

        let played = harness.render(3_000);
        assert_eq!(played.len(), 3_000);
        // 音量は頭の15msで上がりきるため、その後はファイルのとおりの音が出る
        assert_sample(&played, 1_000, 1_000);
        assert_sample(&played, 2_999, 2_999);
        assert!((harness.position() - 0.375).abs() < 1e-9);
        assert!(harness.take_transitions().is_empty());

        // 残りを鳴らしきると、終わりを通知して止まる
        let rest = harness.render(2_000);
        assert_eq!(rest.len(), 1_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
        assert!(harness.engine.position().is_none());
    }

    /// CUEシートの曲は、ファイルの範囲だけを鳴らして終わる（ADR-123）
    #[test]
    fn test_plays_only_the_region_of_a_cue_track() {
        let mut harness = Harness::new();
        let path = harness.track("album.wav", 24_000);
        // 1秒から2秒まで（8000Hzで、8000〜15999フレーム目）
        let info = harness
            .engine
            .play(PlayRequest {
                region: Some(TrackRegion {
                    start: 75,
                    end: Some(150),
                }),
                ..request(1, &path)
            })
            .unwrap();
        harness.engine.tick();
        assert_eq!(info.duration, Some(1.0));

        let played = harness.render(10_000);
        assert_eq!(played.len(), 8_000);
        assert_sample(&played, 1_000, 9_000);
        assert_sample(&played, 7_999, 15_999);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
    }

    #[test]
    fn test_reports_position_while_playing() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(7, &path).unwrap();
        harness.take_events();

        harness.render(800);
        harness.engine.last_position_at = Instant::now() - POSITION_INTERVAL;
        harness.engine.tick();

        assert_eq!(
            harness.take_events(),
            vec![PlaybackEvent::Position {
                token: 7,
                position: 0.1
            }]
        );
    }

    #[test]
    fn test_next_track_follows_without_a_gap() {
        let mut harness = Harness::new();
        // 1曲目はリングバッファ（0.5秒）より長い（続けて再生する曲を用意する時点で、デコードの途中）
        let first = harness.track("a.wav", 6_000);
        let second = harness.track("b.wav", 3_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        assert!(!harness.engine.decode_finished);

        // 1曲目の終わりの手前までは、切り替わらない
        let played = harness.render(5_990);
        assert_eq!(played.len(), 5_990);
        assert!(harness.take_transitions().is_empty());

        // 1曲目の最後のサンプルの直後に、2曲目の最初のサンプルが続く
        let played = harness.render(1_010);
        assert_eq!(played.len(), 1_010);
        assert_sample(&played, 9, 5_999);
        assert_sample(&played, 10, 0);
        assert_sample(&played, 1_009, 999);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Advanced {
                token: 2,
                duration: Some(0.375)
            }]
        );
        assert!((harness.position() - 0.125).abs() < 1e-9);

        // 2曲目の終わりで止まる
        assert_eq!(harness.render(5_000).len(), 2_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 2 }]
        );
    }

    #[test]
    fn test_next_track_with_a_different_rate_follows() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 2_000);
        // 出力の2倍のサンプルレート・0.25秒
        let second = harness.track_with_rate("b.wav", RATE * 2, 4_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        // 2曲目は出力のレートへ変換され、0.25秒（2,000フレーム）になる
        assert_eq!(harness.render(10_000).len(), 4_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(0.25)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    /// 専用のデコーダーで読む形式（WavPack・APE）も、続けて切れ目なく再生する
    #[test]
    fn test_block_format_tracks_follow_each_other() {
        let fixture = crate::test_support::playback_fixture;
        let mut harness = Harness::new();
        // どちらも0.5秒（44.1kHz。出力のレートへ変換される）
        harness.play(1, &fixture("wavpack.wv")).unwrap();
        harness.set_next(2, &fixture("monkey.ape")).unwrap();

        // 2曲分の長さ（1秒）を、途切れずに取り出せる
        assert_eq!(harness.render(20_000).len(), RATE as usize);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(0.5)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    #[test]
    fn test_next_track_set_after_decoding_finished_still_follows() {
        let mut harness = Harness::new();
        // リングバッファ（0.5秒）より短い曲は、再生を始めた時点でデコードが終わっている
        let first = harness.track("a.wav", 1_000);
        let second = harness.track("b.wav", 1_000);
        harness.play(1, &first).unwrap();
        assert!(harness.engine.decode_finished);

        harness.set_next(2, &second).unwrap();
        let played = harness.render(5_000);

        assert_eq!(played.len(), 2_000);
        assert_sample(&played, 999, 999);
        assert_sample(&played, 1_000, 0);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(0.125)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    #[test]
    fn test_clearing_next_ends_after_the_current_track() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 6_000);
        let second = harness.track("b.wav", 1_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        assert!(harness.set_next_request(None).is_ok());

        assert_eq!(harness.render(10_000).len(), 6_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
    }

    #[test]
    fn test_play_replaces_the_current_track_immediately() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.render(1_000);

        harness.play(2, &second).unwrap();
        let played = harness.render(1_000);

        // バッファにたまっていた1曲目の音声は出ず、2曲目の頭から鳴る
        assert_eq!(played.len(), 1_000);
        assert_sample(&played, 500, 500);
        assert!((harness.position() - 0.125).abs() < 1e-9);
        assert!(harness.take_transitions().is_empty());
    }

    // 開いているファイルを消せるのはUnixだけ
    #[cfg(unix)]
    #[test]
    fn test_play_reuses_the_prepared_next_track() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        // 用意した後でファイルが消えても、開いてあるデコーダーで再生できる
        std::fs::remove_file(&second).unwrap();

        assert!(harness.play(3, &second).is_ok());
        let played = harness.render(600);
        assert_sample(&played, 500, 500);
    }

    /// 続けて再生する曲を開くのに時間がかかっても、再生中の曲は途切れない
    #[test]
    fn test_slow_opening_of_the_next_track_does_not_interrupt_the_playing_track() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 16_000); // 2秒
        let second = harness.track("b.wav", 8_000);
        harness.play(1, &first).unwrap();
        let release = harness.hold_opening(&second);
        let result = harness.send_next(Some(request(2, &second)));

        // 開いている間（リングバッファの0.5秒より長く）も、1曲目が途切れずに鳴る
        let played = harness.render(12_000);
        assert_eq!(played.len(), 12_000);
        assert_sample(&played, 6_000, 6_000);
        assert_sample(&played, 11_999, 11_999);
        assert_eq!(harness.underruns(), 0);
        // 結果は、開き終えてから返る
        assert!(result.try_recv().is_err());

        // 開き終えると、1曲目の終わりから切れ目なく続ける
        release.send(()).unwrap();
        harness.wait_opened();
        assert_eq!(result.try_recv(), Ok(Ok(())));
        let played = harness.render(8_000);
        assert_eq!(played.len(), 8_000);
        assert_sample(&played, 3_999, 15_999);
        assert_sample(&played, 4_000, 0);
        assert_sample(&played, 7_999, 3_999);
        assert_eq!(harness.underruns(), 0);
        assert_eq!(harness.render(20_000).len(), 4_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(1.0)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    /// 再生中の曲が鳴り終わるまでに開き終えなかった曲は、続けて再生しない
    /// （終わりの通知を受けたフロントエンドが、通常の手順で再生する）
    #[test]
    fn test_next_track_opened_after_the_end_is_discarded() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 1_000);
        let second = harness.track("b.wav", 1_000);
        harness.play(1, &first).unwrap();
        let release = harness.hold_opening(&second);
        let result = harness.send_next(Some(request(2, &second)));

        assert_eq!(harness.render(5_000).len(), 1_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
        // 取り消した要求には、成功を返す
        assert_eq!(result.try_recv(), Ok(Ok(())));

        release.send(()).unwrap();
        harness.wait_opened();
        assert!(harness.engine.next.is_none() && harness.engine.segments.is_empty());
        assert_eq!(harness.render(1_000).len(), 0);
        assert!(harness.take_transitions().is_empty());
    }

    /// 開いている間に別の曲を伝えた・再生を止めた場合、前の曲を開いた結果は捨てる
    #[test]
    fn test_opened_decoder_for_an_earlier_request_is_discarded() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 4_000);
        let third = harness.track("c.wav", 2_000);
        harness.play(1, &first).unwrap();
        let release = harness.hold_opening(&second);
        let stale = harness.send_next(Some(request(2, &second)));

        // 開いている間に、別の曲を伝えた
        harness.set_next(3, &third).unwrap();
        assert_eq!(stale.try_recv(), Ok(Ok(())));
        release.send(()).unwrap();
        harness.wait_opened();
        assert_eq!(harness.engine.next.as_ref().map(|next| next.token), Some(3));

        // 1曲目に続くのは、後から伝えた曲
        let played = harness.render(20_000);
        assert_eq!(played.len(), 8_000 + 2_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 3,
                    duration: Some(0.25)
                },
                PlaybackEvent::Ended { token: 3 }
            ]
        );

        // 開いている間に、再生を止めた
        harness.play(4, &first).unwrap();
        let release = harness.hold_opening(&second);
        let stopped = harness.send_next(Some(request(5, &second)));
        harness.send(Command::Stop);
        assert_eq!(stopped.try_recv(), Ok(Ok(())));
        release.send(()).unwrap();
        harness.wait_opened();
        assert!(harness.engine.next.is_none());
    }

    /// 続けて再生する曲を開く途中でパニックしても、エラーを返し、再生は続く
    #[test]
    fn test_panic_while_opening_the_next_track_is_reported() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.engine.open_decoder = Arc::new(|_: &Path| panic!("panic on a corrupted file"));

        // パニックの内容を、テストの出力に出さない
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let result = harness.set_next(2, &second);
        std::panic::set_hook(hook);

        assert!(matches!(result, Err(AppError::Playback(_))));
        assert!(harness.engine.next.is_none() && harness.engine.opening.is_none());
        assert_eq!(harness.render(100).len(), 100);
    }

    /// 開いている途中の曲をもう一度伝えたら、開き直さずに、後の要求の番号で用意する
    #[test]
    fn test_same_track_requested_again_while_opening_takes_the_new_token() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 4_000);
        harness.play(1, &first).unwrap();
        let release = harness.hold_opening(&second);
        let earlier = harness.send_next(Some(request(2, &second)));
        let later = harness.send_next(Some(request(3, &second)));
        assert_eq!(earlier.try_recv(), Ok(Ok(())));

        release.send(()).unwrap();
        harness.wait_opened();
        assert_eq!(later.try_recv(), Ok(Ok(())));
        harness.render(20_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 3,
                    duration: Some(0.5)
                },
                PlaybackEvent::Ended { token: 3 }
            ]
        );
    }

    #[test]
    fn test_requests_that_arrive_out_of_order_do_not_replace_newer_ones() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 8_000);
        // 2曲を続けて選び、後から選んだ曲（番号2）の要求が先に届いた
        harness.play(2, &second).unwrap();
        assert!(matches!(
            harness.play(1, &first),
            Err(AppError::Playback(_))
        ));
        // 前の再生のための「続けて再生する曲」も無視する
        harness.set_next(1, &first).unwrap();
        assert!(harness.engine.next.is_none());

        // 後から選んだ曲が鳴り続ける
        let played = harness.render(1_000);
        assert_sample(&played, 999, 999);
        assert_eq!(harness.engine.position().map(|(token, _)| token), Some(2));
    }

    #[test]
    fn test_seek_moves_within_the_track() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(1_000);
        harness.take_events();

        harness.send(Command::Seek(0.5));
        assert_eq!(
            harness.take_events(),
            vec![PlaybackEvent::Position {
                token: 1,
                position: 0.5
            }]
        );

        let played = harness.render(1_000);
        assert_eq!(played.len(), 1_000);
        assert_sample(&played, 500, 4_500);
        assert!((harness.position() - 0.625).abs() < 1e-9);

        // 終わりまで鳴らすと、曲の長さどおりに終わる
        assert_eq!(harness.render(10_000).len(), 3_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
    }

    #[test]
    fn test_seek_back_after_the_next_track_was_buffered() {
        let mut harness = Harness::new();
        // 1曲目はリングバッファより短いため、再生を始めた時点で2曲目の音声も書かれている
        let first = harness.track("a.wav", 2_000);
        let second = harness.track("b.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        assert_eq!(harness.engine.segments.len(), 2);

        // 鳴っているのは1曲目のため、シークは1曲目の中で行う
        harness.send(Command::Seek(0.125));
        let played = harness.render(1_200);

        assert_sample(&played, 500, 1_500);
        // その後、2曲目へ頭から続く
        assert_sample(&played, 1_000, 0);
        assert_sample(&played, 1_199, 199);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Advanced {
                token: 2,
                duration: Some(1.0)
            }]
        );
    }

    #[test]
    fn test_seek_to_the_end_finishes_the_track() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(100);

        harness.send(Command::Seek(99.0));
        harness.render(100);

        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 1 }]
        );
    }

    #[test]
    fn test_pause_and_resume_keep_the_position() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(1_000);

        harness.send(Command::Pause);
        // 音量を下げきる分（15ms）だけ進んで止まる
        let faded = harness.render(1_000).len();
        assert!(faded <= 130, "{faded}");
        let paused_at = harness.position();
        assert_eq!(harness.render(1_000).len(), 0);
        assert_eq!(harness.position(), paused_at);

        // しばらくすると出力を止める（OSのスリープを妨げない）が、曲は保ったまま
        harness.engine.idle_since = Some(Instant::now() - OUTPUT_STOP_DELAY);
        harness.engine.tick();
        assert!(!harness.output.lock().unwrap().running);
        assert_eq!(harness.position(), paused_at);

        harness.send(Command::Resume);
        assert!(harness.output.lock().unwrap().running);
        let played = harness.render(500);
        assert_eq!(played.len(), 500);
        assert_sample(&played, 499, 1_000 + faded as u32 + 499);
    }

    #[test]
    fn test_seek_while_paused_resumes_from_the_new_position() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(500);
        harness.send(Command::Pause);
        harness.render(500);
        harness.engine.idle_since = Some(Instant::now() - OUTPUT_STOP_DELAY);
        harness.engine.tick();

        harness.send(Command::Seek(0.75));
        assert_eq!(harness.position(), 0.75);

        harness.send(Command::Resume);
        let played = harness.render(400);
        assert_sample(&played, 399, 6_399);
    }

    #[test]
    fn test_stop_discards_everything_and_closes_the_output_later() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(500);

        harness.send(Command::Stop);
        assert!(harness.engine.position().is_none());
        assert_eq!(harness.render(500).len(), 0);
        assert!(harness.take_transitions().is_empty());

        // すぐに次の曲を再生する場合は、開いたままの出力を使う
        harness.play(2, &path).unwrap();
        assert_eq!(harness.output.lock().unwrap().opened, 1);
        harness.send(Command::Stop);

        // 何も再生しない状態が続くと、出力を閉じる
        harness.engine.idle_since = Some(Instant::now() - OUTPUT_CLOSE_DELAY);
        harness.engine.tick();
        assert!(harness.engine.output.is_none());
        harness.play(3, &path).unwrap();
        assert_eq!(harness.output.lock().unwrap().opened, 2);
    }

    #[test]
    fn test_play_reports_files_that_cannot_be_opened() {
        let mut harness = Harness::new();
        let playing = harness.track("a.wav", 8_000);
        harness.play(1, &playing).unwrap();

        let missing = harness.dir.join("missing.wav");
        assert!(matches!(
            harness.play(2, &missing),
            Err(AppError::NotFound(_))
        ));
        // 再生中だった曲は止まる（選んだ曲を再生できなかったのに、前の曲が鳴り続けない）
        assert!(harness.engine.position().is_none());
        assert_eq!(harness.render(100).len(), 0);

        // 続けて再生する曲を開けない場合は、エラーを返すだけで再生は続く
        harness.play(3, &playing).unwrap();
        assert!(harness.set_next(4, &missing).is_err());
        assert_eq!(harness.render(100).len(), 100);
    }

    #[test]
    fn test_decode_failure_stops_playback_and_notifies() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(100);

        harness
            .engine
            .fail(AppError::Playback("broken".to_string()));

        assert!(matches!(
            harness.take_transitions().as_slice(),
            [PlaybackEvent::Failed { token: 1, .. }]
        ));
        assert!(harness.engine.position().is_none());
    }

    #[test]
    fn test_next_track_that_fails_while_decoding_lets_the_playing_track_finish() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 8_000);
        // 2曲目は、頭の400フレームだけ読めて、その後で読めなくなる
        let second = harness.failing_track("b.wv", 400, 8_000);
        let third = harness.track("c.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        // 2曲目のデコードに失敗しても、1曲目は最後まで鳴る
        let mut played = harness.render(8_000);
        assert_eq!(played.len(), 8_000);
        assert_sample(&played, 7_999, 7_999);
        assert!(matches!(
            harness.take_transitions().as_slice(),
            [PlaybackEvent::Advanced { token: 2, .. }]
        ));
        // 2曲目が鳴り始めた後に伝えられた次の曲は、2曲目の失敗を知らせる前に続けない
        harness.set_next(3, &third).unwrap();

        // 2曲目は読めた所まで鳴り、鳴り終えた時に失敗を知らせる（1曲目の失敗にはしない）
        played.extend(harness.render(20_000));
        assert_eq!(played.len(), 8_000 + 400);
        assert!(
            played[8_000..]
                .iter()
                .all(|sample| (sample - FAILING_VALUE).abs() < 1e-6)
        );
        let transitions = harness.take_transitions();
        assert!(
            matches!(
                transitions.as_slice(),
                [PlaybackEvent::Failed { token: 2, .. }]
            ),
            "{transitions:?}"
        );
        assert!(harness.engine.position().is_none());
    }

    #[test]
    fn test_next_track_that_fails_during_a_crossfade_lets_the_playing_track_finish() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000); // 2秒
        // 2曲目（2秒）は、重なり（1秒）の途中、頭の800フレームの後で読めなくなる
        let second = harness.failing_track("b.wv", 800, 16_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        let played = harness.render(40_000);
        // 1曲目は、終わりまで（フェードアウトしながら）鳴る
        assert_eq!(played.len(), 16_000);
        // 重なりの頭は1曲目と2曲目を重ねたもの、2曲目が読めなくなった後は1曲目だけ
        let (fade_out, fade_in) = crossfade_gains(100, 8_000);
        let wanted = expected(8_100) * fade_out + FAILING_VALUE * fade_in;
        assert!((played[8_100] - wanted).abs() < 1e-4, "{}", played[8_100]);
        let (fade_out, _) = crossfade_gains(4_000, 8_000);
        assert!((played[12_000] - expected(12_000) * fade_out).abs() < 1e-4);
        let transitions = harness.take_transitions();
        assert!(
            matches!(
                transitions.as_slice(),
                [
                    PlaybackEvent::Advanced { token: 2, .. },
                    PlaybackEvent::Failed { token: 2, .. }
                ]
            ),
            "{transitions:?}"
        );
    }

    #[test]
    fn test_playing_track_that_fails_later_is_reported_once() {
        let mut harness = Harness::new();
        // 再生を始めてから（リングバッファの0.5秒の先で）読めなくなる
        let path = harness.failing_track("a.wv", 6_000, 8_000);
        harness.play(1, &path).unwrap();

        harness.render(8_000);
        let transitions = harness.take_transitions();
        assert!(
            matches!(
                transitions.as_slice(),
                [PlaybackEvent::Failed { token: 1, .. }]
            ),
            "{transitions:?}"
        );
        assert!(harness.engine.position().is_none());
    }

    #[test]
    fn test_track_that_fails_while_starting_is_reported_only_by_the_result() {
        let mut harness = Harness::new();
        // 最初にリングバッファへ書く間に、読めなくなる
        let path = harness.failing_track("a.wv", 400, 8_000);

        assert!(harness.play(1, &path).is_err());
        // コマンドの結果で返すため、`Failed`は送らない（同じ失敗を2回知らせない）
        assert!(harness.take_transitions().is_empty());
        assert!(harness.engine.position().is_none());
    }

    #[test]
    fn test_output_that_cannot_start_is_reported_only_by_the_result() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.output.lock().unwrap().fail_all_starts = true;

        assert!(matches!(harness.play(1, &path), Err(AppError::Playback(_))));
        // 開き直してやり直しても動かない。結果で返すため、`Failed`は送らない
        assert_eq!(harness.output.lock().unwrap().opened, 2);
        assert!(harness.take_transitions().is_empty());
        assert!(harness.engine.position().is_none());
    }

    #[test]
    fn test_engine_sleeps_until_the_first_command() {
        let harness = Harness::new();
        // 何も再生していない間は、定期的な処理で起きない（コマンドが届くまで待つ）
        assert_eq!(harness.engine.wait_duration(), None);
    }

    #[test]
    fn test_resume_after_the_output_was_reopened_while_paused_starts_with_audio() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 16_000);
        harness.play(1, &path).unwrap();
        harness.render(1_000);
        harness.send(Command::Pause);
        harness.render(500);

        // 一時停止中に出力先が変わり、出力を開き直した（定期的な処理は動かない。エンジンは待っている）
        let mut on_event = harness.output.lock().unwrap().on_event.take().unwrap();
        on_event(OutputEvent::DeviceChanged);
        while let Ok(command) = harness.commands.try_recv() {
            assert!(harness.engine.handle(command));
        }
        assert_eq!(harness.output.lock().unwrap().opened, 2);
        assert_eq!(harness.engine.wait_duration(), None);

        // 再開した直後に出力のコールバックが呼ばれても、鳴らす音声がある（音が途切れない）
        assert!(harness.engine.handle(Command::Resume));
        let underruns = harness.underruns();
        {
            let mut output = harness.output.lock().unwrap();
            assert!(output.running);
            output
                .renderer
                .as_mut()
                .unwrap()
                .render(&mut [0.0; 200 * 2], 2);
        }
        assert_eq!(harness.underruns(), underruns);
    }

    #[test]
    fn test_volume_is_applied_to_the_output() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.send(Command::SetVolume(0.5));
        harness.play(1, &path).unwrap();

        let played = harness.render(1_000);
        assert!((played[999] - expected(999) * 0.5).abs() < 1e-4);

        // 範囲外の値は丸める
        harness.send(Command::SetVolume(7.0));
        let played = harness.render(1_000);
        assert_sample(&played, 999, 1_999);
    }

    /// 再生速度を変えると、曲の中の位置が速さの分だけ進み、曲の切り替わりと終わりも早く来る
    #[test]
    fn test_speed_changes_how_fast_the_tracks_advance() {
        let mut harness = Harness::new();
        // 2秒の曲と、1秒の曲
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 8_000);
        harness.send(Command::SetSpeed(2.0));
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        // 0.5秒分を出力すると、曲は1秒進む
        harness.pump(4_000);
        assert!(
            (harness.position() - 1.0).abs() < 0.1,
            "{}",
            harness.position()
        );
        assert!(harness.take_transitions().is_empty());

        // さらに0.5秒ほどで1曲目が終わり、2曲目へ切れ目なく切り替わる
        harness.pump(4_400);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Advanced {
                token: 2,
                duration: Some(1.0)
            }]
        );
        assert!(harness.position() < 0.3, "{}", harness.position());

        // 2曲目（1秒）も、0.5秒ほどで終わる
        harness.pump(4_400);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 2 }]
        );
    }

    /// 遅くした時も、曲の中の位置は速さの分だけ進む。範囲の外の値は、範囲の中に収める
    #[test]
    fn test_slow_speed_advances_the_position_slowly() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 16_000);
        harness.send(Command::SetSpeed(0.01));
        harness.play(1, &path).unwrap();

        // 1秒分を出力すると、曲は0.5秒進む（0.5倍より遅くはならない）
        harness.pump(8_000);
        assert!(
            (harness.position() - 0.5).abs() < 0.1,
            "{}",
            harness.position()
        );
    }

    /// 1倍に戻すと、元の音声がそのまま出る
    #[test]
    fn test_normal_speed_after_a_speed_change_plays_the_original_samples() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 16_000);
        harness.send(Command::SetSpeed(1.5));
        harness.play(1, &path).unwrap();
        harness.pump(2_000);

        harness.send(Command::SetSpeed(1.0));
        // 再生速度の変更の中に残っている音声を、出し切らせる（長くても2区間ほど。0.2秒より短い）
        harness.pump(2_000);
        let start = (harness.position() * f64::from(RATE)).round() as u32;
        let played = harness.render(500);
        assert_eq!(played.len(), 500);
        assert_sample(&played, 0, start);
        assert_sample(&played, 499, start + 499);
    }

    /// 出力を開き直しても（出力先の変更など）、再生速度は保たれる
    #[test]
    fn test_speed_is_kept_when_the_output_is_reopened() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 32_000);
        harness.send(Command::SetSpeed(2.0));
        harness.play(1, &path).unwrap();
        harness.pump(2_000);
        let before = harness.position();

        harness.fire_output_event(OutputEvent::DeviceChanged);
        harness.pump(4_000);
        // 開き直した後の0.5秒で、曲は1秒ほど進む
        let advanced = harness.position() - before;
        assert!((advanced - 1.0).abs() < 0.15, "{advanced}");
    }

    #[test]
    fn test_output_change_reopens_and_continues_from_the_same_position() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(2_000);

        // 出力先が変わり、サンプルレートも変わった
        harness.output.lock().unwrap().sample_rate = RATE * 2;
        harness.fire_output_event(OutputEvent::DeviceChanged);

        assert_eq!(harness.output.lock().unwrap().opened, 2);
        assert!(harness.output.lock().unwrap().running);
        assert!((harness.position() - 0.25).abs() < 1e-9);
        // 新しいレート（2倍）で、続きから鳴る
        assert_eq!(harness.render(2_000).len(), 2_000);
        assert!((harness.position() - 0.375).abs() < 1e-9);
        assert!(harness.take_transitions().is_empty());
    }

    #[test]
    fn test_stale_output_event_is_ignored() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();

        // 閉じた出力からの遅れた通知では、開き直さない
        harness.send(Command::Output {
            generation: 0,
            event: OutputEvent::DeviceChanged,
        });
        assert_eq!(harness.output.lock().unwrap().opened, 1);
    }

    #[test]
    fn test_changing_the_output_device_reopens_the_output() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(1_000);

        harness.send(Command::SetOutputDevice(Some("usb-dac".to_string())));

        let (opened, device_id) = {
            let output = harness.output.lock().unwrap();
            (output.opened, output.device_id.clone())
        };
        assert_eq!((opened, device_id.as_deref()), (2, Some("usb-dac")));
        let played = harness.render(500);
        assert_sample(&played, 499, 1_499);

        // 同じデバイスを選び直しても、開き直さない
        harness.send(Command::SetOutputDevice(Some("usb-dac".to_string())));
        assert_eq!(harness.output.lock().unwrap().opened, 2);
    }

    #[test]
    fn test_output_that_fails_to_start_is_reopened() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 8_000);
        harness.play(1, &path).unwrap();
        harness.render(1_000);
        harness.send(Command::Pause);
        harness.render(500);
        harness.engine.idle_since = Some(Instant::now() - OUTPUT_STOP_DELAY);
        harness.engine.tick();
        let paused_at = harness.position();

        // 止めている間にデバイスが外れ、再開で出力を動かせない
        harness.output.lock().unwrap().fail_next_start = true;
        harness.send(Command::Resume);

        assert_eq!(harness.output.lock().unwrap().opened, 2);
        assert!(harness.output.lock().unwrap().running);
        assert!((harness.position() - paused_at).abs() < 1e-9);
        assert_eq!(harness.render(500).len(), 500);
    }

    #[test]
    fn test_engine_thread_plays_through_the_public_api() {
        let output = Arc::new(Mutex::new(FakeOutput {
            sample_rate: RATE,
            ..FakeOutput::default()
        }));
        let (events, received) = mpsc::channel();
        let engine = PlaybackEngine::start_with_backend(
            Box::new(FakeBackend(output.clone())),
            options(),
            Box::new(move |event| {
                let _ = events.send(event);
            }),
        );
        let dir = temp_dir("engine-thread");
        let path = dir.join("a.wav");
        write_wav(&path, RATE, 1, 800);
        let next = dir.join("b.wav");
        write_wav(&next, RATE, 1, 400);

        let info = engine.play(request(5, &path)).unwrap();
        assert_eq!(info.duration, Some(0.1));
        engine.set_volume(0.8).unwrap();
        // 続けて再生する曲は、別のスレッドで開き終えてから結果が返る
        assert!(
            engine
                .set_next(Some(request(6, &dir.join("missing.wav"))))
                .is_err()
        );
        engine.set_next(Some(request(7, &next))).unwrap();

        // 出力のコールバックの代わりに音声を取り出し、終わりの通知を待つ
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut transitions = Vec::new();
        loop {
            if let Some(renderer) = output.lock().unwrap().renderer.as_mut() {
                renderer.render(&mut [0.0f32; 512], 2);
            }
            match received.recv_timeout(Duration::from_millis(5)) {
                Ok(PlaybackEvent::Position { .. }) | Err(RecvTimeoutError::Timeout)
                    if Instant::now() < deadline => {}
                Ok(event @ PlaybackEvent::Ended { .. }) => {
                    transitions.push(event);
                    break;
                }
                Ok(event) if Instant::now() < deadline => transitions.push(event),
                _ => break,
            }
        }
        assert_eq!(
            transitions,
            vec![
                PlaybackEvent::Advanced {
                    token: 7,
                    duration: Some(0.05)
                },
                PlaybackEvent::Ended { token: 7 }
            ]
        );

        // 終了すると、スレッドも終わる（コマンドがエラーになる）
        let commands = engine.commands.clone();
        drop(engine);
        let deadline = Instant::now() + Duration::from_secs(10);
        while commands.send(Command::Pause).is_ok() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(commands.send(Command::Pause).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// エンジンのスレッドの中でパニックしても、スレッドは終わらず、再生を止めて知らせる
    /// （次の再生のコマンドを受け付ける）
    #[test]
    fn test_engine_thread_survives_a_panic() {
        let output = Arc::new(Mutex::new(FakeOutput {
            sample_rate: RATE,
            ..FakeOutput::default()
        }));
        let (events, received) = mpsc::channel();
        // 立てると、次の通知でパニックする（1回だけ）
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let panic_once = armed.clone();
        let engine = PlaybackEngine::start_with_backend(
            Box::new(FakeBackend(output.clone())),
            options(),
            Box::new(move |event| {
                if panic_once.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    panic!("panic in the engine thread");
                }
                let _ = events.send(event);
            }),
        );
        let dir = temp_dir("engine-panic");
        let path = dir.join("a.wav");
        write_wav(&path, RATE, 1, 80_000);
        engine.play(request(5, &path)).unwrap();

        // パニックの内容を、テストの出力に出さない
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        armed.store(true, std::sync::atomic::Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(10);
        let failed = loop {
            if let Some(renderer) = output.lock().unwrap().renderer.as_mut() {
                renderer.render(&mut [0.0f32; 512], 2);
            }
            match received.recv_timeout(Duration::from_millis(5)) {
                Ok(PlaybackEvent::Failed { token, .. }) => break Some(token),
                _ if Instant::now() < deadline => {}
                _ => break None,
            }
        };
        std::panic::set_hook(hook);
        assert_eq!(failed, Some(5));

        // スレッドは生きていて、次の曲を再生できる
        let info = engine.play(request(6, &path)).unwrap();
        assert_eq!(info.duration, Some(10.0));
        drop(engine);
        std::fs::remove_dir_all(dir).unwrap();
    }

    // ---------- 音量の正規化 ----------

    /// トラックのゲインだけを持つReplayGain
    fn track_gain(db: f64) -> ReplayGain {
        ReplayGain {
            track_gain: Some(db),
            ..ReplayGain::default()
        }
    }

    fn from_db(db: f64) -> f32 {
        10f64.powf(db / 20.0) as f32
    }

    #[test]
    fn test_normalization_scales_each_track_by_its_gain() {
        let mut harness = Harness::with_options(PlaybackOptions {
            normalization: VolumeNormalization::Track.into(),
            ..options()
        });
        let first = harness.track("a.wav", 2_000);
        let second = harness.track("b.wav", 2_000);
        harness
            .engine
            .play(PlayRequest {
                replay_gain: track_gain(-6.0),
                ..request(1, &first)
            })
            .unwrap();
        harness
            .set_next_request(Some(PlayRequest {
                replay_gain: track_gain(-12.0),
                ..request(2, &second)
            }))
            .unwrap();

        let played = harness.render(4_000);

        // 曲ごとの倍率がかかり、曲の切れ目で切り替わる
        assert!((played[1_500] - expected(1_500) * from_db(-6.0)).abs() < 1e-4);
        assert!((played[1_999] - expected(1_999) * from_db(-6.0)).abs() < 1e-4);
        assert!((played[2_500] - expected(500) * from_db(-12.0)).abs() < 1e-4);
    }

    #[test]
    fn test_normalization_mode_change_applies_to_the_playing_track() {
        let mut harness = Harness::new();
        let path = harness.track("a.wav", 16_000);
        harness
            .engine
            .play(PlayRequest {
                replay_gain: track_gain(-6.0),
                ..request(1, &path)
            })
            .unwrap();
        // オフの間は、そのままの音量
        let played = harness.render(1_000);
        assert_sample(&played, 999, 999);

        harness.send(Command::SetNormalization(VolumeNormalization::Track.into()));
        // バッファにたまっていた分（0.5秒）の後から、新しい倍率になる（途中は滑らかに変わる）
        let played = harness.render(9_000);
        assert_sample(&played, 1_000, 2_000);
        let scaled = played[8_999] / expected(9_999);
        assert!((scaled - from_db(-6.0)).abs() < 1e-3, "{scaled}");
        let changing: Vec<f32> = (4_000..8_000)
            .map(|index| played[index] / expected(1_000 + index as u32))
            .collect();
        assert!(changing.windows(2).all(|pair| pair[1] <= pair[0] + 1e-4));
        assert!(
            changing
                .windows(2)
                .all(|pair| (pair[0] - pair[1]).abs() < 0.01)
        );

        // シークの後は、すぐに新しい倍率で鳴る
        harness.send(Command::SetNormalization(Normalization::OFF));
        harness.send(Command::Seek(0.5));
        let played = harness.render(500);
        assert_sample(&played, 400, 4_400);
    }

    #[test]
    fn test_auto_normalization_follows_the_shuffle_mode() {
        let mut harness = Harness::with_options(PlaybackOptions {
            normalization: VolumeNormalization::Auto.into(),
            ..options()
        });
        let path = harness.track("a.wav", 16_000);
        harness
            .engine
            .play(PlayRequest {
                replay_gain: ReplayGain {
                    track_gain: Some(-6.0),
                    album_gain: Some(-12.0),
                    ..ReplayGain::default()
                },
                ..request(1, &path)
            })
            .unwrap();
        // シャッフルモードでない間は、アルバム単位
        let played = harness.render(1_000);
        let scaled = played[999] / expected(999);
        assert!((scaled - from_db(-12.0)).abs() < 1e-3, "{scaled}");

        // シャッフルモードにすると、バッファにたまっていた分の後から、トラック単位になる
        harness.send(Command::SetShuffle(true));
        let played = harness.render(9_000);
        let scaled = played[8_999] / expected(9_999);
        assert!((scaled - from_db(-6.0)).abs() < 1e-3, "{scaled}");
    }

    // ---------- クロスフェード ----------

    /// クロスフェードの秒数を指定したハーネス
    fn crossfading(seconds: u8) -> Harness {
        Harness::with_options(PlaybackOptions {
            crossfade_seconds: seconds,
            ..options()
        })
    }

    #[test]
    fn test_crossfade_overlaps_the_end_and_the_start_with_equal_power() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000); // 2秒
        let second = harness.track("b.wav", 24_000); // 3秒
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        // 1曲目の終わりの1秒（8,000フレーム）前までは、1曲目だけ
        let played = harness.render(7_990);
        assert_sample(&played, 7_989, 7_989);
        assert!(harness.take_transitions().is_empty());

        // 重なりが鳴り始めた時点で、曲が切り替わったと通知する
        let mut played = [played, harness.render(20)].concat();
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Advanced {
                token: 2,
                duration: Some(3.0)
            }]
        );
        played.extend(harness.render(40_000));

        // 重なった分（1秒）だけ、全体が短くなる
        assert_eq!(played.len(), 16_000 + 24_000 - 8_000);
        // 重なりの間は、1曲目をcos・2曲目をsinの音量で足したもの
        for index in [0usize, 1, 2_000, 4_000, 7_999] {
            let (fade_out, fade_in) = crossfade_gains(index as u64, 8_000);
            let wanted =
                expected(8_000 + index as u32) * fade_out + expected(index as u32) * fade_in;
            assert!(
                (played[8_000 + index] - wanted).abs() < 1e-4,
                "{index}: {} vs {wanted}",
                played[8_000 + index]
            );
        }
        // 真ん中では、どちらも同じ音量（約0.707）
        let (fade_out, fade_in) = crossfade_gains(4_000, 8_000);
        assert!((fade_out - fade_in).abs() < 1e-3 && (fade_out - 0.707).abs() < 1e-3);
        // 重なりの後は、2曲目だけ
        assert_sample(&played, 16_000, 8_000);
        assert_sample(&played, 31_999, 23_999);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 2 }]
        );
    }

    fn album_track(disc_number: Option<i32>, track_number: Option<i32>) -> AlbumPosition {
        AlbumPosition {
            artist: Some("Artist".to_string()),
            name: "Album".to_string(),
            disc_number,
            track_number,
        }
    }

    #[test]
    fn test_album_position_is_followed_by_the_next_track_in_order() {
        let first = album_track(Some(1), Some(3));
        assert!(first.is_followed_by(&album_track(Some(1), Some(4))));
        // 次のディスクの1曲目も続き
        assert!(first.is_followed_by(&album_track(Some(2), Some(1))));
        // ディスク番号のない曲は1枚目
        assert!(album_track(None, Some(3)).is_followed_by(&album_track(Some(1), Some(4))));
        // 番号が飛ぶ・戻る・同じ曲は続きではない
        assert!(!first.is_followed_by(&album_track(Some(1), Some(5))));
        assert!(!first.is_followed_by(&album_track(Some(1), Some(2))));
        assert!(!first.is_followed_by(&album_track(Some(2), Some(2))));
        // 曲番号のない曲は、分からないため続きとしない
        assert!(!album_track(Some(1), None).is_followed_by(&album_track(Some(1), None)));
        // 別のアルバム（名前・アーティストの違い）
        let other_name = AlbumPosition {
            name: "Other".to_string(),
            ..album_track(Some(1), Some(4))
        };
        let other_artist = AlbumPosition {
            artist: None,
            ..album_track(Some(1), Some(4))
        };
        assert!(!first.is_followed_by(&other_name));
        assert!(!first.is_followed_by(&other_artist));
    }

    #[test]
    fn test_crossfade_is_skipped_between_consecutive_album_tracks() {
        let play_album_tracks = |skip: bool| {
            let mut harness = Harness::with_options(PlaybackOptions {
                crossfade_seconds: 1,
                crossfade_skip_album_tracks: skip,
                ..options()
            });
            let first = harness.track("a.wav", 16_000); // 2秒
            let second = harness.track("b.wav", 24_000); // 3秒
            harness
                .engine
                .play(PlayRequest {
                    album: Some(album_track(Some(1), Some(1))),
                    ..request(1, &first)
                })
                .unwrap();
            harness.engine.tick();
            harness
                .set_next_request(Some(PlayRequest {
                    album: Some(album_track(Some(1), Some(2))),
                    ..request(2, &second)
                }))
                .unwrap();
            harness.render(60_000).len()
        };
        // 続きの曲は重ねず、切れ目なく続ける（全体の長さは2曲の合計）
        assert_eq!(play_album_tracks(true), 16_000 + 24_000);
        // 設定がオフなら、ほかの曲と同じく重ねる（重なった1秒だけ短くなる）
        assert_eq!(play_album_tracks(false), 16_000 + 24_000 - 8_000);
    }

    #[test]
    fn test_seek_while_three_tracks_are_buffered_moves_within_the_playing_track() {
        // 2曲目が短い（0.25秒）ため、1曲目が鳴っている間に、2曲目から3曲目への重なりまで書かれる
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 8_000);
        let second = harness.track("b.wav", 2_000);
        let third = harness.track("c.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        for _ in 0..100 {
            if harness.engine.fade.is_some() {
                break;
            }
            harness.render(100);
        }
        harness.set_next(3, &third).unwrap();
        for _ in 0..100 {
            if harness.engine.segments.len() == 3 {
                break;
            }
            harness.render(100);
        }
        assert_eq!(harness.engine.segments.len(), 3);
        assert!(harness.take_transitions().is_empty());

        // 鳴っているのは1曲目: 1曲目の中で移動し、続けて2曲目を頭から鳴らす
        harness.send(Command::Seek(0.2));
        assert!((harness.position() - 0.2).abs() < 1e-9);
        let played = harness.render(40_000);
        // シークの直後は音量を短く立ち上げるため、少し後で確かめる（1曲目の0.2秒から鳴っている）
        assert_sample(&played, 500, 2_100);
        // 1曲目の残り（0.8秒）と2曲目（0.25秒）を、2曲目の半分（0.125秒）重ねた長さ
        assert_eq!(played.len(), 6_400 + 2_000 - 1_000);
        let transitions = harness.take_transitions();
        assert!(
            matches!(
                transitions.as_slice(),
                [
                    PlaybackEvent::Advanced { token: 2, .. },
                    PlaybackEvent::Ended { token: 2 }
                ]
            ),
            "{transitions:?}"
        );
    }

    #[test]
    fn test_crossfade_is_limited_to_half_of_each_track() {
        // 設定は5秒だが、2曲目が0.5秒しかないため、重ねるのは0.25秒（2,000フレーム）まで
        let mut harness = crossfading(5);
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 4_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        let played = harness.render(40_000);

        assert_eq!(played.len(), 16_000 + 4_000 - 2_000);
        assert_sample(&played, 13_999, 13_999);
        assert_sample(&played, 16_000, 2_000);
    }

    #[test]
    fn test_crossfade_between_different_sample_rates() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000);
        // 出力の2倍のサンプルレート・2秒
        let second = harness.track_with_rate("b.wav", RATE * 2, 32_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        let played = harness.render(60_000);

        // 2曲目は出力のレート（16,000フレーム）になり、1秒重なる
        assert_eq!(played.len(), 16_000 + 16_000 - 8_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(2.0)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    #[test]
    fn test_repeating_the_same_track_joins_without_crossfade() {
        let mut harness = crossfading(1);
        let path = harness.track("a.wav", 16_000);
        harness.play(1, &path).unwrap();
        // 1曲リピート: 同じ曲を続けて再生する
        harness.set_next(2, &path).unwrap();

        let played = harness.render(40_000);

        assert_eq!(played.len(), 32_000);
        assert_sample(&played, 15_999, 15_999);
        assert_sample(&played, 16_000, 0);
    }

    #[test]
    fn test_crossfade_uses_the_remaining_time_when_the_next_track_arrives_late() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 24_000);
        harness.play(1, &first).unwrap();
        // 残りが0.5秒を切ってから、続けて再生する曲が届く
        // （デコードは、鳴っている位置より0.5秒（バッファの分）先まで進んでいる）
        let mut played = harness.render(9_000);
        harness.set_next(2, &second).unwrap();
        played.extend(harness.render(40_000));

        let overlap = 16_000 + 24_000 - played.len();
        assert!((2_000..=3_100).contains(&overlap), "{overlap}");
        // 重なりの前後は、それぞれの曲だけ
        assert_sample(&played, 16_000 - overlap - 1, 16_000 - overlap as u32 - 1);
        assert_sample(&played, 16_000, overlap as u32);
    }

    /// 前の曲がファイルの長さの情報より早く終わっても、次の曲のフェードインは最後までかける
    #[test]
    fn test_crossfade_keeps_fading_in_when_the_previous_track_ends_early() {
        let mut harness = crossfading(1);
        // 長さの情報は2秒だが、1.5秒（12,000フレーム）で切れているファイル
        let first = harness.track("a.wav", 16_000);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&first)
            .unwrap()
            .set_len(44 + 12_000 * 2)
            .unwrap();
        let second = harness.track("b.wav", 24_000); // 3秒
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();

        let played = harness.render(40_000);

        // 重なりは、長さの情報のとおり1曲目の1秒の位置から1秒（8,000フレーム）の予定で始まり、
        // 1曲目はその途中（4,000フレーム目）で終わる。2曲目は最後まで鳴る
        assert_eq!(played.len(), 8_000 + 24_000);
        // 1曲目が終わった後も、2曲目の音量は重なりの終わりまで少しずつ上がる
        for index in [4_000usize, 5_000, 6_000, 7_000, 7_999] {
            let (_, fade_in) = crossfade_gains(index as u64, 8_000);
            let wanted = expected(index as u32) * fade_in;
            assert!(
                (played[8_000 + index] - wanted).abs() < 1e-4,
                "{index}: {} vs {wanted}",
                played[8_000 + index]
            );
        }
        // 重なりの後は、2曲目だけを元の音量で
        assert_sample(&played, 16_000, 8_000);
        assert_sample(&played, 31_999, 23_999);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(3.0)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    #[test]
    fn test_seek_during_the_crossfade_continues_in_the_new_track() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 24_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        // 重なりの途中まで鳴らす（鳴っている曲は、2曲目に切り替わっている）
        harness.render(10_000);
        assert_eq!(harness.take_transitions().len(), 1);

        harness.send(Command::Seek(1.0));
        let played = harness.render(1_000);

        // 1曲目は止まり、2曲目だけが通常の音量で鳴る
        assert_sample(&played, 500, 8_500);
        assert!((harness.position() - 1.125).abs() < 1e-9);
        assert_eq!(harness.render(40_000).len(), 24_000 - 9_000);
        assert_eq!(
            harness.take_transitions(),
            vec![PlaybackEvent::Ended { token: 2 }]
        );
    }

    #[test]
    fn test_seek_before_the_crossfade_is_heard_stays_in_the_playing_track() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 24_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        // 重なりの直前まで鳴らす（重なりの頭は、もうバッファに書かれている）
        harness.render(7_500);
        assert!(harness.engine.fade.is_some());

        // 鳴っているのは1曲目のため、シークは1曲目の中で行う
        harness.send(Command::Seek(0.25));
        let played = harness.render(1_000);
        assert_sample(&played, 500, 2_500);
        assert!(harness.take_transitions().is_empty());

        // その後、あらためて2曲目へクロスフェードする
        let rest = harness.render(40_000);
        assert_eq!(rest.len(), 16_000 - 3_000 + 24_000 - 8_000);
        assert_eq!(
            harness.take_transitions(),
            vec![
                PlaybackEvent::Advanced {
                    token: 2,
                    duration: Some(3.0)
                },
                PlaybackEvent::Ended { token: 2 }
            ]
        );
    }

    #[test]
    fn test_play_during_the_crossfade_switches_immediately() {
        let mut harness = crossfading(1);
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 24_000);
        let third = harness.track("c.wav", 8_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        harness.render(10_000);
        harness.take_events();

        // 手動で曲を選んだ時は、クロスフェードせずにすぐ切り替える
        harness.play(3, &third).unwrap();
        let played = harness.render(1_000);

        assert_sample(&played, 500, 500);
        assert!(harness.engine.fade.is_none());
        assert!(harness.take_transitions().is_empty());
    }

    #[test]
    fn test_crossfade_setting_can_be_changed_while_playing() {
        let mut harness = Harness::new();
        let first = harness.track("a.wav", 16_000);
        let second = harness.track("b.wav", 24_000);
        harness.play(1, &first).unwrap();
        harness.set_next(2, &second).unwrap();
        harness.render(1_000);

        // 範囲外の値は、上限（12秒）に丸める。重ねるのは、曲の長さの半分（1秒）まで
        harness.send(Command::SetCrossfade(200));
        assert_eq!(harness.engine.crossfade_seconds, 12.0);

        assert_eq!(harness.render(50_000).len(), 39_000 - 8_000);
    }

    // ---------- イコライザ・リミッター ----------

    #[test]
    fn test_output_is_limited_when_the_gain_boosts_past_full_scale() {
        let mut harness = Harness::with_options(PlaybackOptions {
            normalization: VolumeNormalization::Track.into(),
            ..options()
        });
        harness.output.lock().unwrap().keep_effects = true;
        let path = harness.track("a.wav", 16_000);
        // ピークの情報がなく、+12dB（約4倍）上げる曲: そのままでは最大を大きく超える
        harness
            .engine
            .play(PlayRequest {
                replay_gain: track_gain(12.0),
                ..request(1, &path)
            })
            .unwrap();

        let mut output = harness.output.lock().unwrap();
        let mut buffer = vec![0.0f32; 4_000 * 2];
        output.renderer.as_mut().unwrap().render(&mut buffer, 2);

        // 元の音（最大0.12）が4倍になり、最大を超える分はリミッターが抑える
        let peak = buffer
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak > 0.4 && peak <= 1.0, "{peak}");
    }

    #[test]
    fn test_equalizer_settings_reach_the_output() {
        let mut harness = Harness::new();
        harness.output.lock().unwrap().keep_effects = true;
        // 1kHzの正弦波（出力と同じサンプルレートでは、8フレームで1周期）
        let path = harness.dir.join("sine.wav");
        let sine: Vec<i16> = (0..32_000)
            .map(|frame| {
                let phase = 2.0 * std::f64::consts::PI * f64::from(frame) / 8.0;
                (phase.sin() * 8_000.0) as i16
            })
            .collect();
        write_wav_samples(&path, RATE, 1, &sine);
        harness.play(1, &path).unwrap();
        let effects = harness.effects.clone();

        // 取り出した音声の大きさ（2乗の平均）
        let mut power = |frames: usize| {
            let played = harness.render(frames);
            assert_eq!(played.len(), frames);
            played.iter().map(|sample| sample * sample).sum::<f32>() / frames as f32
        };
        // 音量が上がりきるまで流してから測る
        power(400);
        let flat = power(1_600);

        // 1kHzのバンドを-12dBにすると、大きさ（2乗）は約1/16になる
        let mut gains = [0.0; EQ_BANDS];
        gains[5] = -12.0;
        effects.set_equalizer(true, &gains);
        // ゲインが目標に届くまで（0.1秒）流してから測る
        power(1_600);
        let cut = power(1_600);

        let ratio = cut / flat;
        assert!((0.055..0.07).contains(&ratio), "{ratio}");
    }

    #[test]
    fn test_options_are_taken_from_the_settings() {
        let settings = Settings {
            output_device_id: Some("usb-dac".to_string()),
            volume_normalization_enabled: true,
            volume_normalization: VolumeNormalization::Album,
            normalization_preamp_db: -3,
            normalization_untagged_preamp_db: -5,
            normalization_prevent_clipping: false,
            crossfade_enabled: true,
            crossfade_seconds: 7,
            ..Settings::default()
        };

        assert_eq!(
            PlaybackOptions::from(&settings),
            PlaybackOptions {
                output_device_id: Some("usb-dac".to_string()),
                normalization: Normalization {
                    mode: Some(VolumeNormalization::Album),
                    preamp_db: -3.0,
                    untagged_preamp_db: -5.0,
                    prevent_clipping: false,
                },
                crossfade_seconds: 7,
                crossfade_skip_album_tracks: true,
                crossfeed: None,
            }
        );
        // クロスフィードは、オンの時だけ強さを渡す
        let crossfeed = Settings {
            crossfeed_enabled: true,
            crossfeed_level: CrossfeedLevel::Strong,
            ..Settings::default()
        };
        assert_eq!(
            PlaybackOptions::from(&crossfeed).crossfeed,
            Some(CrossfeedLevel::Strong)
        );
        // 正規化がオフの間は、覚えている単位を使わない
        let normalization_off = Settings {
            volume_normalization_enabled: false,
            ..settings.clone()
        };
        assert_eq!(
            PlaybackOptions::from(&normalization_off).normalization.mode,
            None
        );
        // オフの間は、覚えている秒数を使わない
        let disabled = Settings {
            crossfade_enabled: false,
            ..settings
        };
        assert_eq!(PlaybackOptions::from(&disabled).crossfade_seconds, 0);
    }

    /// 実際の出力デバイスで再生する（手動の確認用。音量を0にするため、音は出ない）
    ///
    /// ```text
    /// PLAYBACK_TEST_FILES=a.flac:b.mp3 cargo test real_output -- --ignored --nocapture
    /// ```
    ///
    /// 1曲目を再生し、2曲目以降を続けて再生する曲として順に渡す。途中でシーク・一時停止・
    /// 出力デバイスの切り替え（`PLAYBACK_TEST_DEVICE`にデバイスのIDを指定した場合）を行い、
    /// 通知の内容と、かかった時間（実時間で再生されたか）を表示する。
    /// `PLAYBACK_TEST_PLAIN=1`を指定すると、途中の操作をせずに最後まで再生する（長時間の再生の確認用）。
    /// `PLAYBACK_TEST_CROSSFADE`に、クロスフェードの秒数を指定できる。
    /// `PLAYBACK_TEST_SPEED`に、再生速度（倍）を指定できる（かかる時間が、速さの分だけ変わる）。
    #[test]
    #[ignore = "plays through the real output device (set PLAYBACK_TEST_FILES)"]
    fn real_output_plays_files_in_real_time() {
        let files: Vec<PathBuf> = std::env::var("PLAYBACK_TEST_FILES")
            .expect("set PLAYBACK_TEST_FILES to the files to play, separated by colons")
            .split(':')
            .map(PathBuf::from)
            .collect();
        // エンジンのログ（出力の開き直し・音切れなど）も表示する
        struct StderrLogger;
        impl log::Log for StderrLogger {
            fn enabled(&self, _: &log::Metadata) -> bool {
                true
            }
            fn log(&self, record: &log::Record) {
                eprintln!("[{}] {}", record.level(), record.args());
            }
            fn flush(&self) {}
        }
        let _ = log::set_logger(&StderrLogger);
        log::set_max_level(log::LevelFilter::Info);
        println!(
            "出力デバイス: {:#?}",
            super::super::output::list_output_devices()
        );

        let (events, received) = mpsc::channel();
        let options = PlaybackOptions {
            crossfade_seconds: std::env::var("PLAYBACK_TEST_CROSSFADE")
                .map_or(0, |seconds| seconds.parse().unwrap()),
            ..options()
        };
        let engine = PlaybackEngine::start(options, move |event| {
            let _ = events.send(event);
        });
        engine.set_volume(0.0).unwrap();
        if let Ok(speed) = std::env::var("PLAYBACK_TEST_SPEED") {
            engine.set_speed(speed.parse().unwrap()).unwrap();
        }

        let started = Instant::now();
        let elapsed = || format!("{:7.3}s", started.elapsed().as_secs_f64());
        let info = engine.play(request(0, &files[0])).unwrap();
        println!("{} play 0: {:?}", elapsed(), info);
        let mut next = 1;
        let mut queue_next = |engine: &PlaybackEngine| {
            if let Some(path) = files.get(next) {
                let result = engine.set_next(Some(request(next as u32, path)));
                println!("{} set_next {next}: {:?}", elapsed(), result);
                next += 1;
            }
        };
        queue_next(&engine);

        // 再生を始めて1秒後にシーク、2秒後に一時停止（1秒間）、4秒後にデバイスの切り替え
        let mut steps = if std::env::var("PLAYBACK_TEST_PLAIN").is_ok() {
            Vec::new()
        } else {
            vec![
                (Duration::from_secs(1), "seek"),
                (Duration::from_secs(2), "pause"),
                (Duration::from_secs(3), "resume"),
                (Duration::from_secs(4), "device"),
            ]
        };
        let mut last_event = Instant::now();
        let mut last_position = Instant::now() - Duration::from_secs(1);
        loop {
            if let Some((at, step)) = steps.first().copied()
                && started.elapsed() >= at
            {
                steps.remove(0);
                match step {
                    "seek" => {
                        // 終わりの3秒前へ
                        let position = (info.duration.unwrap_or(10.0) - 3.0).max(0.0);
                        println!("{} seek {position}", elapsed());
                        engine.seek(position).unwrap();
                    }
                    "pause" => {
                        println!("{} pause", elapsed());
                        engine.pause().unwrap();
                    }
                    "resume" => {
                        println!("{} resume", elapsed());
                        engine.resume().unwrap();
                    }
                    _ => {
                        if let Ok(device) = std::env::var("PLAYBACK_TEST_DEVICE") {
                            println!("{} set_output_device {device}", elapsed());
                            engine.set_output_device(Some(device)).unwrap();
                        }
                    }
                }
            }
            let event = received.recv_timeout(Duration::from_millis(20));
            if event.is_ok() {
                last_event = Instant::now();
            }
            match event {
                Ok(PlaybackEvent::Position { token, position }) => {
                    // 再生位置は、1秒ごとに表示する
                    if last_position.elapsed() >= Duration::from_secs(1) {
                        println!("{} position {token}: {position:.3}", elapsed());
                        last_position = Instant::now();
                    }
                }
                Ok(PlaybackEvent::Advanced { token, duration }) => {
                    println!("{} advanced {token}: {duration:?}", elapsed());
                    queue_next(&engine);
                }
                Ok(PlaybackEvent::Ended { token }) => {
                    println!("{} ended {token}", elapsed());
                    break;
                }
                Ok(PlaybackEvent::Failed { token, error }) => {
                    panic!("{} failed {token}: {error}", elapsed());
                }
                // 一時停止の間（1秒）を除き、再生位置の通知が届き続ける
                Err(_) => assert!(
                    last_event.elapsed() < Duration::from_secs(10),
                    "エンジンからの通知が止まった"
                ),
            }
        }
    }
}
