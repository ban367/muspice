/**
 * タグの書き込みの記録と、元に戻す操作（ADR-178）
 *
 * タグの書き込み（1曲の編集・複数の曲の編集・タグの一括ツール）は、Rust側が直近の10回分を
 * 記録する。評価とアルバムアートの変更は、記録しない。
 */
import { createQuery, type QueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type { TagUndoResult } from '#lib/types/models.js';
import { queryKeys } from './keys.js';
import { invalidateTagQueries, invalidateTrackListQueries } from './invalidation.js';
import { notifyNotOrganized } from './tracks.js';

/**
 * 直近のタグの書き込みの一覧を取得するクエリ（新しい順。タグの一括ツールの画面に出す）
 *
 * ほかのウィンドウ（曲の情報の編集画面）での書き込みでも増えるため、開くたびに取り直す。失敗は、
 * 画面の中に表示する。
 */
export function useTagWriteHistoryQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.tagWriteHistory,
    queryFn: () => commands.getTagWriteHistory(),
    staleTime: 0,
    gcTime: 0,
    refetchOnMount: 'always' as const,
    retry: false
  }));
}

/**
 * タグの書き込みを元に戻し、曲の一覧と、書き込みの一覧を取り直す
 *
 * 通知の「元に戻す」からも呼ぶため、ミューテーションではなく関数にしている（書き込んだ画面を閉じた
 * 後でも押せる）。戻せなかった曲・項目は、結果の`failures`で返る（表示は`#lib/stores/tagUndo`）。
 */
export async function undoTagWrite(queryClient: QueryClient, id: string): Promise<TagUndoResult> {
  try {
    const result = await commands.undoTagWrite(id);
    notifyNotOrganized(result.organized);
    return result;
  } finally {
    // 途中で失敗した時も、それまでに戻した曲がある
    invalidateTrackListQueries(queryClient);
    invalidateTagQueries(queryClient);
    void queryClient.invalidateQueries({ queryKey: queryKeys.tagWriteHistory });
  }
}
