/**
 * ブラウザモック用のバックエンド: ライブラリから削除した曲
 *
 * Rustの`commands/removed_tracks.rs`のコマンドと、その中で使う関数。
 */
import { mockTrack } from './import.js';
import { compareAsc, fail, UUID_PATTERN } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 削除した曲として記録されている場所か */
export const isRemovedPath = (s: MockState, filePath: string) =>
  s.removedTracks.some((removed) => removed.filePath === filePath);

/** 曲を登録した場所を、削除した曲の記録から外す（Rustの`removed_tracks::forget_path`） */
export function forgetRemovedPath(s: MockState, filePath: string): void {
  s.removedTracks = s.removedTracks.filter((removed) => removed.filePath !== filePath);
}

/** `commands/removed_tracks.rs`のコマンド */
export function removedTracksHandlers(
  s: MockState
): Pick<MockCommandHandlers, 'getRemovedTracks' | 'restoreRemovedTracks'> {
  return {
    // 新しく削除した順（同じ日時なら、場所の順）
    getRemovedTracks: () =>
      [...s.removedTracks].sort(
        (a, b) => compareAsc(b.removedAt, a.removedAt) || compareAsc(a.filePath, b.filePath)
      ),
    // 実ファイルは存在しないため、どの曲もファイルがあるものとして、新しい曲として登録する
    restoreRemovedTracks: (ids) => {
      if (ids.length === 0) fail('VALIDATION', '戻す曲が指定されていません');
      for (const id of ids) {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正な記録ID形式です');
      }
      const targets = s.removedTracks.filter((removed) => ids.includes(removed.id));
      s.removedTracks = s.removedTracks.filter((removed) => !ids.includes(removed.id));
      let restoredCount = 0;
      for (const [index, removed] of targets.entries()) {
        const separator = removed.filePath.lastIndexOf('/');
        const folder = removed.filePath.slice(0, separator);
        const fileName = removed.filePath.slice(separator + 1);
        if (!s.tracks.some((track) => track.filePath === removed.filePath)) {
          s.tracks.push({
            ...mockTrack(folder, fileName, index),
            title: removed.title,
            artist: removed.artist,
            album: removed.album
          });
        }
        restoredCount++;
      }
      if (restoredCount > 0) s.options.emit('libraryChanged', null);
      return { restoredCount, missingCount: 0, errorCount: 0, errors: [] };
    }
  };
}
