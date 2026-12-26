//! AppleScriptからの操作（ADR-186）
//!
//! スクリプト（スクリプトエディタ・「ショートカット」の「AppleScriptを実行」・`osascript`など）から、
//! 再生の操作・プレイリストの再生・再生中の曲の取得ができるようにする。用語は、辞書
//! （`scripting/Muspice.sdef`）に書く。ファイル・ライブラリを変える命令は入れない。
//!
//! - 操作は、メディアキー・メニューと同じく`PlaybackControl`でフロントエンドへ送る（再生キューと
//!   再生の制御は、フロントエンドが持つ）
//! - 再生中の曲・状態・音量は、フロントエンドが伝えてくる内容をここに持っておき、すぐに答える
//! - アプリが起動していない時にスクリプトが動くと、OSがアプリを起動してから命令を渡してくる。
//!   フロントエンドが操作を受け取れるようになるまでの分は預かり、準備ができた時に渡す
//!   （`take_pending_playback_controls`）
//!
//! OSとのやり取り（`macos`）は、macOSだけにある。

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{install, register};

use crate::error::AppResult;
use crate::events::PlaybackControl;
use crate::media_controls::NowPlaying;
use crate::models::Track;
use crate::settings::Language;
use rusqlite::Connection;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use unicode_normalization::UnicodeNormalization;

/// フロントエンドの準備ができるまでに預かる操作の数の上限（繰り返すスクリプトで増え続けないように）
const MAX_PENDING: usize = 100;

/// スクリプトへ渡す、再生中の曲
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptTrack {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    /// 曲の長さ（秒）
    pub duration: Option<f64>,
}

/// 再生の状態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerState {
    /// 再生する曲がない
    Stopped,
    Playing,
    Paused,
}

/// フロントエンドから伝えられた、再生中の曲と再生位置
#[derive(Debug, Clone)]
struct Current {
    track: ScriptTrack,
    playing: bool,
    /// 伝えられた時点の再生位置（秒）
    position: f64,
    /// 再生速度（倍）
    speed: f64,
    /// 伝えられた時刻
    at: Instant,
}

impl Current {
    /// 伝えられてから`elapsed`たった時の再生位置（秒）
    ///
    /// フロントエンドは、OSのNow Playingと同じく、曲・状態・速度が変わった時と、位置がずれた時に
    /// だけ伝えてくる。その間の位置は、伝えられた速度で進むものとして計算する。
    fn position_after(&self, elapsed: Duration) -> f64 {
        let position = if self.playing {
            self.position + elapsed.as_secs_f64() * self.speed
        } else {
            self.position
        };
        self.track
            .duration
            .map_or(position, |duration| position.min(duration))
    }
}

struct Inner {
    /// フロントエンドが、操作を受け取れるようになったか
    ready: bool,
    /// 準備ができるまでに届いた操作（届いた順）
    pending: Vec<PlaybackControl>,
    /// 音量（0〜100）
    volume: u8,
    current: Option<Current>,
}

/// スクリプトとのやり取りの状態（Tauriの管理状態）
pub struct Scripting {
    inner: Mutex<Inner>,
}

impl Scripting {
    /// @param volume - 保存してある音量（0.0〜1.0。フロントエンドが復元する値）
    pub fn new(volume: f32) -> Self {
        Self {
            inner: Mutex::new(Inner {
                ready: false,
                pending: Vec::new(),
                volume: to_percent(volume),
                current: None,
            }),
        }
    }

    /// ロックを持ったままパニックしたスレッドがあっても、続ける（どの値も、丸ごと入れ替えるか
    /// 足すだけで、途中の状態にならない。ADR-158）
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// フロントエンドが操作を受け取れるようになった: 預かっている操作を渡す
    pub fn take_pending(&self) -> Vec<PlaybackControl> {
        let mut inner = self.lock();
        inner.ready = true;
        std::mem::take(&mut inner.pending)
    }

    /// 準備ができていれば操作をそのまま返し、まだなら預かる（`None`）
    fn hold_until_ready(&self, control: PlaybackControl) -> Option<PlaybackControl> {
        let mut inner = self.lock();
        if inner.ready {
            return Some(control);
        }
        if inner.pending.len() < MAX_PENDING {
            inner.pending.push(control);
        } else {
            log::warn!("Too many script commands before the frontend is ready; ignoring one");
        }
        None
    }

    /// フロントエンドが、再生エンジンの音量（0.0〜1.0）を変えた
    ///
    /// 準備ができるまでは、保存してある音量を復元する前の値が届くため、使わない。
    pub fn set_volume(&self, volume: f32) {
        let mut inner = self.lock();
        if inner.ready {
            inner.volume = to_percent(volume);
        }
    }

    /// スクリプトが音量（0〜100）を変えた: 送る操作を返す
    ///
    /// フロントエンドの反映を待たずに値も変える（続けて読んだ時に、変えた後の値を返す。少しずつ
    /// 上げ下げするスクリプトのため）。
    fn change_volume(&self, percent: i64) -> PlaybackControl {
        let percent = percent.clamp(0, 100) as u8;
        self.lock().volume = percent;
        PlaybackControl::SetVolume { percent }
    }

    fn volume(&self) -> u8 {
        self.lock().volume
    }

    /// フロントエンドが、プレーヤーバーの状態を伝えてきた（`None`は、再生している曲がない）
    pub fn set_now_playing(&self, now_playing: Option<(&Track, NowPlaying)>) {
        let current = now_playing.map(|(track, now_playing)| Current {
            track: ScriptTrack {
                id: track.id.clone(),
                name: now_playing.title,
                artist: now_playing.artist.unwrap_or_default(),
                album_artist: track.album_artist.clone().unwrap_or_default(),
                album: now_playing.album.unwrap_or_default(),
                duration: now_playing.duration,
            },
            playing: now_playing.playing,
            position: now_playing.position,
            speed: now_playing.speed,
            at: Instant::now(),
        });
        self.lock().current = current;
    }

    fn player_state(&self) -> PlayerState {
        match &self.lock().current {
            None => PlayerState::Stopped,
            Some(current) if current.playing => PlayerState::Playing,
            Some(_) => PlayerState::Paused,
        }
    }

    /// 今の再生位置（秒。再生する曲がなければ`None`）
    fn player_position(&self) -> Option<f64> {
        self.lock()
            .current
            .as_ref()
            .map(|current| current.position_after(current.at.elapsed()))
    }

    fn current_track(&self) -> Option<ScriptTrack> {
        self.lock()
            .current
            .as_ref()
            .map(|current| current.track.clone())
    }
}

/// 音量（0.0〜1.0）を、スクリプトの値（0〜100）にする
fn to_percent(volume: f32) -> u8 {
    (volume.clamp(0.0, 1.0) * 100.0).round() as u8
}

/// 操作をフロントエンドへ送る（準備ができていなければ、預かる）
fn send(app: &AppHandle, control: PlaybackControl) {
    if let Some(control) = app.state::<Scripting>().hold_until_ready(control) {
        crate::tray::send_playback_control(app, control);
    }
}

/// 名前の合うプレイリスト・オートプレイリストを再生する操作（見つからなければ`None`）
///
/// 同じ名前のものを先に探し、なければ、大文字・小文字と文字の合成の違いを無視して探す
/// （AppleScriptの文字列の比較と同じく、大文字・小文字を区別しない）。どちらでも、プレイリストを
/// オートプレイリストより先にする。
fn find_playlist(conn: &Connection, name: &str) -> AppResult<Option<PlaybackControl>> {
    let playlists = crate::playlist::get_playlist_names(conn)?;
    let smart_playlists = crate::smart_playlist::get_smart_playlist_names(conn)?;
    let folded = fold(name);

    let find = |matches: &dyn Fn(&str) -> bool| {
        let id_in = |names: &[(String, String)]| {
            names
                .iter()
                .find(|(_, name)| matches(name))
                .map(|(id, _)| id.clone())
        };
        id_in(&playlists)
            .map(|playlist_id| PlaybackControl::PlayPlaylist { playlist_id })
            .or_else(|| {
                id_in(&smart_playlists).map(|smart_playlist_id| {
                    PlaybackControl::PlaySmartPlaylist { smart_playlist_id }
                })
            })
    };
    Ok(find(&|candidate| candidate == name)
        .or_else(|| find(&|candidate| fold(candidate) == folded)))
}

/// 大文字・小文字と、文字の合成（NFC・NFD）の違いをなくす
fn fold(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

/// スクリプトへ返すエラーの文言（スクリプトを動かした画面に出る）
#[derive(Debug, Clone, PartialEq, Eq)]
enum ScriptError {
    /// 名前の合うプレイリストがない
    PlaylistNotFound(String),
    /// プレイリストの名前が渡されていない
    PlaylistNameMissing,
    /// 起動の準備ができていない・ライブラリを読めない
    Unavailable,
}

impl ScriptError {
    /// AppleScriptのエラーの番号（OSの決まった値）
    fn number(&self) -> isize {
        match self {
            // errAENoSuchObject
            Self::PlaylistNotFound(_) => -1728,
            // errAEParamMissed
            Self::PlaylistNameMissing => -1715,
            // errAEEventFailed
            Self::Unavailable => -10000,
        }
    }

    fn message(&self, language: Language) -> String {
        match (self, language) {
            (Self::PlaylistNotFound(name), Language::Ja) => {
                format!("プレイリスト「{name}」が見つかりません")
            }
            (Self::PlaylistNotFound(name), Language::En) => {
                format!("The playlist “{name}” was not found")
            }
            (Self::PlaylistNameMissing, Language::Ja) => {
                "プレイリストの名前を指定してください".to_string()
            }
            (Self::PlaylistNameMissing, Language::En) => "Specify a playlist name".to_string(),
            (Self::Unavailable, Language::Ja) => "ライブラリを読み込めません".to_string(),
            (Self::Unavailable, Language::En) => "The library is not available".to_string(),
        }
    }
}

#[cfg(test)]
mod tests;
