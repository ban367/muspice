/**
 * 画面の、曲の一覧の検索とフィルタ（`TrackNarrowing`）を作る（ADR-187）
 */
import { onDestroy, untrack } from 'svelte';
import { TrackNarrowing } from '#lib/utils/trackNarrowing.svelte.js';
import { useMusicFolderQuery } from './musicFolder.js';

/**
 * 画面の、検索とフィルタの状態を作る（画面を離れると、なくなる）
 *
 * @param scope - 一覧を見分ける値（プレイリストのIDなど）。同じ画面のまま別の一覧へ移る画面が渡し、
 *   値が変わると絞り込みを解除する（前の一覧の検索で、次の一覧の曲が減って見えないように）
 */
export function useTrackNarrowing(scope?: () => unknown): TrackNarrowing {
  const musicFolderQuery = useMusicFolderQuery();
  const narrowing = new TrackNarrowing(() => musicFolderQuery.data?.folder?.path ?? null);
  onDestroy(() => narrowing.cancelPendingSearch());

  if (scope) {
    $effect.pre(() => {
      scope();
      untrack(() => narrowing.clear());
    });
  }
  return narrowing;
}
