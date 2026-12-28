/**
 * ブラウザモック用のバックエンド: お気に入り・評価・再生回数
 *
 * Rustの`commands/stats.rs`のコマンドと、その中で使う関数。
 */
import type {
  PlayHistoryEntry,
  PlayStats,
  PlayStatsChange,
  SetRatingResult,
  Track
} from '#lib/types/models.js';
import { compareAsc, fail, now, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

const DEFAULT_STATS_LIMIT = 50;

const NO_PLAYS: PlayStats = { playCount: 0, skipCount: 0, lastPlayedAt: null };

function playStatsOf({ playCount, skipCount, lastPlayedAt }: Track): PlayStats {
  return { playCount, skipCount, lastPlayedAt };
}

/** 曲の再生の記録を書き換え、変わった時だけ、前後の値を返す */
function changePlayStats(track: Track, after: PlayStats): PlayStatsChange[] {
  const before = playStatsOf(track);
  Object.assign(track, after);
  const changed =
    before.playCount !== after.playCount ||
    before.skipCount !== after.skipCount ||
    before.lastPlayedAt !== after.lastPlayedAt;
  return changed ? [{ trackId: track.id, before, after: { ...after } }] : [];
}

/** 日時の新しい方（値なしは、いちばん古い） */
function newer(a: string | null, b: string | null): string | null {
  return compareAsc(a, b) >= 0 ? a : b;
}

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
  | 'resetPlayCounts'
  | 'deletePlayHistory'
  | 'restorePlays'
  | 'clearPlayHistory'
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
    getPlayHistory: () => s.playHistory,
    resetPlayCounts: (trackIds) => {
      trackIds.forEach(validateTrackId);
      // 見つからないトラックがあれば、1曲も変えない
      const targets = [...new Set(trackIds)].map((id) => findTrack(s, id));
      return {
        entries: [],
        changes: targets.flatMap((track) => changePlayStats(track, { ...NO_PLAYS }))
      };
    },
    deletePlayHistory: (entryIds) => {
      const ids = new Set(entryIds);
      const history = s.playHistory;
      const entries = history.filter((entry) => ids.has(entry.id));
      s.playHistory = history.filter((entry) => !ids.has(entry.id));

      const deleted = new Map<string, PlayHistoryEntry[]>();
      for (const entry of entries) {
        deleted.set(entry.trackId, [...(deleted.get(entry.trackId) ?? []), entry]);
      }
      const changes = [...deleted].flatMap(([trackId, plays]) => {
        const track = findTrack(s, trackId);
        // 再生回数は、新しい方からその数だけの履歴を数えたものとみなす（リセットの前の履歴は数えない）
        const counted = history
          .filter((entry) => entry.trackId === trackId)
          .slice(0, track.playCount);
        const playCount = track.playCount - counted.filter((entry) => ids.has(entry.id)).length;
        const remaining = s.playHistory.find((entry) => entry.trackId === trackId);
        const isLastPlayDeleted = plays.some((entry) => entry.playedAt === track.lastPlayedAt);
        // 再生回数が0になった時に残る履歴は、リセットの前のもの
        const previousPlay = playCount === 0 ? null : (remaining?.playedAt ?? null);
        return changePlayStats(track, {
          playCount,
          skipCount: track.skipCount,
          lastPlayedAt: isLastPlayDeleted ? previousPlay : track.lastPlayedAt
        });
      });
      return { entries, changes };
    },
    restorePlays: ({ entries, changes }) => {
      const existing = new Set(s.playHistory.map((entry) => entry.id));
      const trackIds = new Set(s.tracks.map((track) => track.id));
      s.playHistory = [
        ...s.playHistory,
        ...entries.filter((entry) => !existing.has(entry.id) && trackIds.has(entry.trackId))
      ].sort((a, b) => compareAsc(b.playedAt, a.playedAt) || b.id - a.id);

      return changes.flatMap(({ trackId, before, after }) => {
        const track = s.tracks.find((candidate) => candidate.id === trackId);
        if (!track) return [];
        // 取り消した後に再生した分は残し、減らした回数を足す
        return changePlayStats(track, {
          playCount: track.playCount + before.playCount - after.playCount,
          skipCount: track.skipCount + before.skipCount - after.skipCount,
          lastPlayedAt: newer(track.lastPlayedAt, before.lastPlayedAt ?? null)
        });
      });
    },
    clearPlayHistory: () => {
      const count = s.playHistory.length;
      s.playHistory = [];
      return count;
    }
  };
}
