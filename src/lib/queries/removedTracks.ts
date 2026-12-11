/**
 * ライブラリから削除した曲（ファイルは残して、ライブラリからだけ外した曲）のクエリ・ミューテーション（ADR-141）
 *
 * 設定ウィンドウの「ライブラリ」で使う。削除はメインウィンドウで行うため、設定ウィンドウは、ウィンドウに
 * 戻ったときと、ライブラリが変わった時（`LibraryChanged`）に読み直す（`LibraryFolderSettings`。staleTimeを
 * 設けない）。
 */

import { createMutation, createQuery, useQueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import { queryKeys } from './keys.js';
import { withErrorToast } from './shared.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** ライブラリから削除した曲の一覧（新しく削除した順）を取得するクエリ */
export function useRemovedTracksQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.removedTracks,
    queryFn: () =>
      withErrorToast(m.operations.fetchRemovedTracks, () => commands.getRemovedTracks())
  }));
}

/**
 * ライブラリから削除した曲を、ライブラリへ戻すミューテーション
 *
 * 記録のIDを渡す（パスは渡さない）。戻した結果を返す。メインウィンドウの一覧は、Rustが送る
 * `LibraryChanged`イベントで更新される。
 */
export function useRestoreRemovedTracksMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (ids: string[]) =>
      withErrorToast(m.operations.restoreRemovedTracks, () => commands.restoreRemovedTracks(ids)),
    // 途中で失敗しても、記録が外れた曲があるため、読み直す
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.removedTracks });
      void queryClient.invalidateQueries({ queryKey: queryKeys.libraryFolders });
    }
  }));
}
