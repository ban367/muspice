/**
 * ブラウザモック用のバックエンド: 再生状態の保存
 *
 * Rustの`commands/player.rs`のコマンドと、その中で使う関数。
 */
import type { ResumePosition, Track } from '#lib/types/models.js';
import { validateSeconds, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 再生状態を保存するキー（`storage`を渡した場合） */
export const PLAYBACK_STATE_KEY = 'muspice-mock:playback-state';

/** 続きから再生する位置を保存するキー（`storage`を渡した場合） */
export const RESUME_POSITIONS_KEY = 'muspice-mock:resume-positions';

/** 続きから再生する位置を書き換えて、`storage`へ保存する */
function updateResumePositions(s: MockState, positions: ResumePosition[]): void {
  s.resumePositions = positions;
  s.options.storage?.setItem(RESUME_POSITIONS_KEY, JSON.stringify(positions));
}

/** 保存してある再生キューを空にする（Rustの`PlaybackStateStore::clear_queue`。音量などは残す） */
export function clearSavedQueue(s: MockState): void {
  s.playbackState = {
    ...s.playbackState,
    currentIndex: null,
    trackIds: [],
    originalTrackIds: null
  };
  s.options.storage?.setItem(PLAYBACK_STATE_KEY, JSON.stringify(s.playbackState));
}

/** `commands/player.rs`のコマンド */
export function playerHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'savePlaybackState'
  | 'getPlaybackState'
  | 'getResumePositions'
  | 'saveResumePosition'
  | 'clearResumePosition'
> {
  return {
    getResumePositions: () => s.resumePositions,
    saveResumePosition: (position) => {
      validateTrackId(position.trackId);
      validateSeconds(position.position);
      validateSeconds(position.listened);
      const others = s.resumePositions.filter((saved) => saved.trackId !== position.trackId);
      updateResumePositions(s, [...others, position]);
      return null;
    },
    clearResumePosition: (trackId) => {
      validateTrackId(trackId);
      updateResumePositions(
        s,
        s.resumePositions.filter((saved) => saved.trackId !== trackId)
      );
      return null;
    },
    savePlaybackState: (cursor, queue) => {
      if (queue) {
        [...queue.trackIds, ...(queue.originalTrackIds ?? [])].forEach(validateTrackId);
      }
      const trackIds = queue?.trackIds ?? s.playbackState.trackIds;
      const volume = cursor.volume;
      // 省かれた項目は、Rustと同じく、値なしにする
      const currentIndex = cursor.currentIndex ?? null;
      s.playbackState = {
        volume: volume !== null && Number.isFinite(volume) ? Math.max(0, Math.min(volume, 1)) : 1,
        shuffle: cursor.shuffle,
        aiShuffle: cursor.aiShuffle,
        repeat: cursor.repeat,
        // キューの外を指す位置は「何も再生していない」にする
        currentIndex: currentIndex !== null && currentIndex < trackIds.length ? currentIndex : null,
        trackIds,
        originalTrackIds: queue
          ? (queue.originalTrackIds ?? null)
          : s.playbackState.originalTrackIds
      };
      s.options.storage?.setItem(PLAYBACK_STATE_KEY, JSON.stringify(s.playbackState));
      return null;
    },
    getPlaybackState: () => {
      // 再生できる曲（ライブラリにあり、ファイルが見つかる曲）だけを残す
      const playable = new Map(
        s.tracks.filter((track) => !track.isMissing).map((track) => [track.id, track])
      );
      const queue: Track[] = [];
      let currentIndex: number | null = null;
      s.playbackState.trackIds.forEach((id, index) => {
        const track = playable.get(id);
        if (!track) return;
        // 再生していた曲（なくなっていれば、その次に残っている曲）の、除いた後の位置
        if (
          currentIndex === null &&
          s.playbackState.currentIndex !== null &&
          index >= s.playbackState.currentIndex
        ) {
          currentIndex = queue.length;
        }
        queue.push(track);
      });
      // 再生していた曲と、その後ろの曲がすべてなくなっていた: 前に残っている最後の曲を指す
      if (currentIndex === null && s.playbackState.currentIndex !== null && queue.length > 0) {
        currentIndex = queue.length - 1;
      }
      return {
        volume: s.playbackState.volume,
        shuffle: s.playbackState.shuffle,
        aiShuffle: s.playbackState.aiShuffle ?? false,
        repeat: s.playbackState.repeat,
        queue,
        originalTrackIds:
          s.playbackState.originalTrackIds?.filter((id) => playable.has(id)) ?? null,
        currentIndex
      };
    }
  };
}
