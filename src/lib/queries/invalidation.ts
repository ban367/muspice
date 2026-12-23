/**
 * 「何が変わったか」ごとの、キャッシュの無効化
 *
 * 無効化するキーを、ミューテーションごとに手で並べると、同じ出来事（プレイリストを消した・
 * オートプレイリストを消した）で、並べるキーが食い違う。複数のミューテーション・複数のモジュールが
 * 同じ出来事を扱うものは、ここに置いて、呼ぶ側はそれを呼ぶ。
 */
import type { QueryClient } from '@tanstack/svelte-query';
import { queryKeys } from './keys.js';

/**
 * デバイスが同期する対象（プレイリスト・オートプレイリスト）が消えた時
 *
 * DBは、外部キーで、デバイスの選択（`sync_device_playlists`・`sync_device_smart_playlists`）からも
 * 外す。キャッシュのデバイスの一覧に、消したIDが残っていると、デバイスの画面で別の項目を切り替えた時に、
 * 消したIDごと保存しようとして失敗する。デバイスの一覧と、同期する内容の見通しを取り直す。
 */
export function invalidateDeviceSelections(queryClient: QueryClient): void {
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncSelectionSummaries });
}
