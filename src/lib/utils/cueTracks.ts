/**
 * CUEシートの曲（アルバム1ファイルの中の曲。ADR-123）の、操作での扱い
 *
 * CUEシートの曲は、ファイルを書き換える操作（曲の情報の編集・タグの一括ツール・ファイルの整理・
 * 形式の変換・音量の解析）に対応していない。選択に混ざっている時は、CUEシートの曲を除いて実行し、
 * 除いた数を知らせる（1曲混ざっただけで、選択の全部に使えなくしない）。
 */
import type { Track } from '#lib/types/models.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { showSuccess } from '#lib/stores/error.svelte.js';

/** ファイルを書き換える操作の対象にできる曲（CUEシートの曲を除く。順は変えない） */
export function rewritableTracks<T extends Pick<Track, 'cue'>>(tracks: readonly T[]): T[] {
  return tracks.filter((track) => !track.cue);
}

/**
 * 選んだ曲から、CUEシートの曲を除いたことを知らせる（除いた曲がなければ、何もしない）
 *
 * @param selectedCount - 選んだ曲の数
 * @param rewritableCount - そのうち、操作の対象にした曲の数
 */
export function notifyCueTracksSkipped(selectedCount: number, rewritableCount: number): void {
  const skipped = selectedCount - rewritableCount;
  if (skipped > 0) {
    showSuccess(m.notices.cueTracksSkipped(skipped));
  }
}
