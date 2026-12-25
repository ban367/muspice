/**
 * ブラウザモック用のバックエンド: お気に入り・評価・再生回数
 *
 * Rustの`commands/stats.rs`のコマンドと、その中で使う関数。
 */
import type { SetRatingResult } from '#lib/types/models.js';
import { compareAsc, fail, now, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

const DEFAULT_STATS_LIMIT = 50;

/** `commands/stats.rs`のコマンド */
export function statsHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'setFavorite'
  | 'setRating'
  | 'incrementPlayCount'
  | 'incrementSkipCount'
  | 'getFavoriteTracks'
  | 'getMostPlayedTracks'
  | 'getPlayHistory'
> {
  return {
    setFavorite: (trackIds, favorite) => {
      trackIds.forEach(validateTrackId);
      // 見つからないトラックがあれば、1曲も変えない
      const targets = [...new Set(trackIds)].map((id) => findTrack(s, id));
      const timestamp = now();
      for (const track of targets) {
        if (favorite) {
          // すでにお気に入りの曲は、お気に入りにした日時を変えない
          if (!track.isFavorite || !s.favoritedAt.has(track.id))
            s.favoritedAt.set(track.id, timestamp);
        } else {
          s.favoritedAt.delete(track.id);
        }
        track.isFavorite = favorite;
      }
      return null;
    },
    setRating: (trackIds, rating) => {
      if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
      trackIds.forEach(validateTrackId);
      // 評価は半分の星の単位（0〜10。ADR-082）
      if (!Number.isInteger(rating) || rating < 0 || rating > 10) {
        fail('VALIDATION', '評価は、星0から5までを0.5刻みで指定してください');
      }
      const result: SetRatingResult = { updatedTrackIds: [], failedTracks: [] };
      for (const trackId of new Set(trackIds)) {
        const track = s.tracks.find((t) => t.id === trackId);
        // 付けられない曲は、理由を結果に入れて、残りを続ける。CUEシートの曲は、ファイルに書かない
        // ため、見つからなくても付けられる（ADR-123）
        if (!track || (track.isMissing && track.cue === null)) {
          result.failedTracks.push({
            trackId,
            error: {
              code: 'NOT_FOUND',
              message: track ? 'ファイルが見つかりません' : '指定されたトラックが見つかりません'
            },
            // モックは1回ずつ処理を終えるため、先に付けていた処理は残っていない
            currentRating: null
          });
          continue;
        }
        track.rating = rating;
        track.updatedAt = now();
        result.updatedTrackIds.push(trackId);
      }
      return result;
    },
    incrementPlayCount: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(s, trackId);
      const timestamp = now();
      track.playCount += 1;
      track.lastPlayedAt = timestamp;
      track.updatedAt = timestamp;
      const lastId = s.playHistory.reduce((max, entry) => Math.max(max, entry.id), 0);
      s.playHistory = [{ id: lastId + 1, trackId, playedAt: timestamp }, ...s.playHistory];
      return { playCount: track.playCount, lastPlayedAt: timestamp };
    },
    incrementSkipCount: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(s, trackId);
      track.skipCount += 1;
      return track.skipCount;
    },
    getFavoriteTracks: () =>
      s.tracks
        .filter((track) => track.isFavorite)
        // 最近お気に入りにした順（まとめてお気に入りにした曲は、アルバムの中の順）
        .sort(
          (a, b) =>
            compareAsc(s.favoritedAt.get(b.id) ?? null, s.favoritedAt.get(a.id) ?? null) ||
            compareAsc(a.album, b.album) ||
            (a.trackNumber ?? 0) - (b.trackNumber ?? 0)
        ),
    getMostPlayedTracks: (limit) =>
      s.tracks
        .filter((track) => track.playCount > 0)
        // 同じ回数なら、最近再生した曲を先にする
        .sort((a, b) => b.playCount - a.playCount || compareAsc(b.lastPlayedAt, a.lastPlayedAt))
        .slice(0, limit ?? DEFAULT_STATS_LIMIT),
    getPlayHistory: () => s.playHistory
  };
}
