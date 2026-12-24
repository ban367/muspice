/**
 * ブラウザモック用のバックエンド: ファイルの整理
 *
 * Rustの`commands/organize.rs`のコマンドと、その中で使う関数。
 */
import type { OrganizeDestination } from '#lib/types/models.js';
import { parseOrganizeTemplate, planOrganize } from '../fileOrganize';
import { COPY_SPACE_MARGIN_BYTES } from './import.js';
import { fail, validateTrackId } from './shared.js';
import type { MockLibraryFolder, MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** ファイルの整理の1曲あたりの処理時間（進捗表示・中止の確認用） */
const ORGANIZE_STEP_MS = 200;

/**
 * 選んだ曲（選んだ順）の、ファイルの整理の計画（Rustの`commands/organize.rs`の`build_plan`）
 *
 * 音楽フォルダへ集める時は、設定の音楽フォルダの書式を使う（`templateText`は使わない）。
 */
function organizePlan(
  s: MockState,
  trackIds: string[],
  templateText: string,
  organizeDestination: OrganizeDestination
) {
  if (trackIds.length === 0) fail('VALIDATION', '整理する曲が指定されていません');
  trackIds.forEach(validateTrackId);
  let musicFolder: MockLibraryFolder | null = null;
  if (organizeDestination === 'musicFolder') {
    musicFolder = s.libraryFolders.find((folder) => folder.isMusicFolder) ?? null;
    if (!musicFolder) fail('NOT_FOUND', '音楽フォルダが設定されていません');
    if (!musicFolder.exists) {
      fail('NOT_FOUND', `音楽フォルダが見つかりません: ${musicFolder.path}`);
    }
  }
  const template = parseOrganizeTemplate(
    musicFolder ? s.settings.musicFolderTemplate : templateText
  );
  const selected = [...new Set(trackIds)]
    .map((id) => s.tracks.find((track) => track.id === id))
    .filter((track) => track !== undefined);
  const plan = planOrganize(
    selected,
    s.libraryFolders.map((folder) => folder.path),
    template,
    s.tracks,
    musicFolder?.path ?? null
  );
  const copies = plan.moves.filter((move) => move.copy);
  const copyBytes = copies.reduce(
    (sum, move) => sum + (s.tracks.find((track) => track.id === move.trackId)?.fileSize ?? 0),
    0
  );
  return { ...plan, copyCount: copies.length, copyBytes, musicFolder };
}

/** `commands/organize.rs`のコマンド */
export function organizeHandlers(
  s: MockState
): Pick<MockCommandHandlers, 'planFileOrganize' | 'organizeFiles' | 'cancelFileOrganize'> {
  return {
    planFileOrganize: (trackIds, template, organizeDestination) => {
      const plan = organizePlan(s, trackIds, template, organizeDestination);
      return {
        entries: plan.entries,
        copyCount: plan.copyCount,
        copyBytes: plan.copyBytes,
        freeBytes: plan.musicFolder ? s.musicFolderFreeBytes : null
      };
    },
    // 実ファイルは存在しないため、動かせる曲は常に移せたものとして扱う（1曲ごとに進み具合を送り、
    // 中止されたら次の曲の前で止まる）
    organizeFiles: async (trackIds, template, organizeDestination) => {
      if (s.isOrganizing) fail('BUSY', 'ファイルの整理を実行中です');
      const { entries, moves, copyBytes, musicFolder } = organizePlan(
        s,
        trackIds,
        template,
        organizeDestination
      );
      if (
        musicFolder &&
        copyBytes > 0 &&
        copyBytes + COPY_SPACE_MARGIN_BYTES > s.musicFolderFreeBytes
      ) {
        fail(
          'VALIDATION',
          `音楽フォルダのドライブの空き容量が足りません（必要: ${copyBytes}バイト、空き: ${s.musicFolderFreeBytes}バイト）`
        );
      }
      s.isOrganizing = true;
      s.organizeCancelled = false;
      let movedCount = 0;
      try {
        for (const [index, move] of moves.entries()) {
          if (s.organizeCancelled) break;
          const track = s.tracks.find((t) => t.id === move.trackId);
          if (!track) continue;
          s.options.emit('organizeProgress', {
            current: index + 1,
            total: moves.length,
            currentFile: track.fileName
          });
          await s.sleep(ORGANIZE_STEP_MS);
          if (move.copy) s.musicFolderFreeBytes -= track.fileSize;
          track.filePath = move.to;
          track.fileName = move.to.slice(move.to.lastIndexOf('/') + 1);
          movedCount++;
        }
      } finally {
        s.isOrganizing = false;
      }
      if (movedCount > 0) s.options.emit('libraryChanged', null);
      return {
        movedCount,
        skippedCount: entries.filter(
          (entry) => entry.status !== 'move' && entry.status !== 'unchanged'
        ).length,
        failedCount: 0,
        errors: [],
        cancelled: s.organizeCancelled
      };
    },
    cancelFileOrganize: () => {
      if (s.isOrganizing) s.organizeCancelled = true;
      return null;
    }
  };
}
