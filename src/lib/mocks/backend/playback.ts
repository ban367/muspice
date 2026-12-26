/**
 * ブラウザモック用のバックエンド: 再生エンジン
 *
 * Rustの`commands/playback.rs`のコマンドと、その中で使う関数。
 */
import { MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED } from '#lib/stores/playbackAids.svelte.js';
import { MOCK_OUTPUT_DEVICES } from '../playbackEngine';
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** イコライザのバンドの数（Rustの`EQ_BANDS`と同じ） */
const EQ_BAND_COUNT = 10;

/** `commands/playback.rs`のコマンド */
export function playbackHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'playbackPlay'
  | 'playbackSetNext'
  | 'playbackPause'
  | 'playbackResume'
  | 'playbackSeek'
  | 'playbackSetVolume'
  | 'playbackSetSpeed'
  | 'playbackSetShuffle'
  | 'playbackSetEqualizer'
  | 'playbackStop'
  | 'getOutputDevices'
  | 'setNowPlaying'
  | 'takePendingPlaybackControls'
> {
  return {
    playbackPlay: (trackId, token) => s.playbackEngine.play(trackId, token),
    playbackSetNext: (trackId, token) => {
      s.playbackEngine.setNext(trackId, token);
      return null;
    },
    playbackPause: () => {
      s.playbackEngine.pause();
      return null;
    },
    playbackResume: () => {
      s.playbackEngine.resume();
      return null;
    },
    playbackSeek: (position) => {
      if (position === null || !Number.isFinite(position) || position < 0) {
        fail('VALIDATION', '再生位置が正しくありません');
      }
      s.playbackEngine.seek(position);
      return null;
    },
    playbackSetVolume: (volume) => {
      if (volume === null || !Number.isFinite(volume)) {
        fail('VALIDATION', '音量が正しくありません');
      }
      return null;
    },
    // ブラウザには、スクリプトからの操作がない
    takePendingPlaybackControls: () => [],
    playbackSetSpeed: (speed) => {
      if (
        speed === null ||
        !Number.isFinite(speed) ||
        speed < MIN_PLAYBACK_SPEED ||
        speed > MAX_PLAYBACK_SPEED
      ) {
        fail(
          'VALIDATION',
          `再生速度は${MIN_PLAYBACK_SPEED}倍から${MAX_PLAYBACK_SPEED}倍の範囲で指定してください`
        );
      }
      s.playbackEngine.setSpeed(speed);
      return null;
    },
    // 音量の正規化は鳴らさないため、何もしない
    playbackSetShuffle: () => null,
    // ゲインとプリアンプは、範囲の外の値も受け取る（Rust側が範囲に収める）
    playbackSetEqualizer: (_enabled, gains) => {
      if (gains.length !== EQ_BAND_COUNT) {
        fail('VALIDATION', `イコライザのゲインは${EQ_BAND_COUNT}個で指定してください`);
      }
      return null;
    },
    playbackStop: () => {
      s.playbackEngine.stop();
      return null;
    },
    getOutputDevices: () => MOCK_OUTPUT_DEVICES,
    setNowPlaying: (update) => {
      if (update) {
        validateTrackId(update.trackId);
        // ライブラリにない曲は、前の曲の情報を残さない
        if (!s.tracks.some((track) => track.id === update.trackId)) {
          s.nowPlaying = null;
          fail('NOT_FOUND', '指定されたトラックが見つかりません');
        }
      }
      // 省かれた項目は、Rustと同じく、値なしにする
      s.nowPlaying = update ? { ...update, duration: update.duration ?? null } : null;
      return null;
    }
  };
}
