/**
 * ライブラリのデータ（DB・設定）のバックアップ・復元のミューテーション
 *
 * 設定ウィンドウの「ライブラリ」で使う。保存先・復元するファイルはRust側のダイアログで選ぶ
 * （WebViewからパスを渡さない）。復元はアプリを再起動するため、キャッシュは読み直さない。
 * 自動のバックアップの、追加の保存先（ADR-180）の状態と操作も、ここに置く。
 */

import { createMutation, createQuery, useQueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type { BackupFolderStatus } from '#lib/types/models.js';
import { queryKeys } from './keys.js';
import { withErrorToast } from './shared.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** 追加の保存先へ作っている間に、状態を読み直す間隔（ミリ秒） */
const BACKUP_FOLDER_POLL_MS = 1000;

/**
 * ライブラリのデータをバックアップするミューテーション
 *
 * 保存した結果（ファイルと件数）を返す。選ばずに閉じた場合はnull。
 */
export function useExportLibraryBackupMutation() {
  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.exportLibraryBackup, () => commands.exportLibraryBackup())
  }));
}

/**
 * 復元するファイルを選ぶミューテーション
 *
 * 復元できるか（できなければ、その理由）と中身の件数を返す（選ばずに閉じた場合はnull）。復元できる
 * ファイルはRust側が預かる。復元する時は`useRestoreLibraryBackupMutation`、やめる時は
 * `cancelLibraryRestore`。
 */
export function usePlanLibraryRestoreMutation() {
  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.planLibraryRestore, () => commands.planLibraryRestore())
  }));
}

/**
 * 預かっているファイルから復元するミューテーション（成功すると、アプリが再起動する）
 */
export function useRestoreLibraryBackupMutation() {
  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.restoreLibraryBackup, () => commands.restoreLibraryBackup())
  }));
}

/** 預かっている復元するファイルを手放す（復元をやめた時。失敗しても画面は続ける） */
export function cancelLibraryRestore(): void {
  commands.cancelLibraryRestore().catch((error: unknown) => {
    console.error('Failed to release the pending restore file:', error);
  });
}

/**
 * 自動のバックアップの、追加の保存先の状態を取得するクエリ
 *
 * Rust側は記録から返すため、軽い（フォルダには触れない）。作っている間は1秒ごとに、ほかはウィンドウに
 * 戻った時に読み直す（自動のバックアップは、画面と関係なく1時間ごとに確かめるため）。
 */
export function useBackupFolderQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.backupFolder,
    queryFn: () => withErrorToast(m.operations.fetchBackupFolder, () => commands.getBackupFolder()),
    staleTime: 0,
    refetchOnWindowFocus: true,
    refetchInterval: ({ state }) => (state.data?.isRunning ? BACKUP_FOLDER_POLL_MS : false)
  }));
}

/**
 * 追加の保存先を選ぶミューテーション（選ばずに閉じた場合はnull。選んだら、すぐに作り始める）
 */
export function useChooseBackupFolderMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.chooseBackupFolder, () => commands.chooseBackupFolder()),
    onSuccess: (status: BackupFolderStatus | null) => {
      if (status) queryClient.setQueryData(queryKeys.backupFolder, status);
    }
  }));
}

/**
 * 追加の保存先を解除するミューテーション（フォルダにあるバックアップは消さない）
 */
export function useClearBackupFolderMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.clearBackupFolder, () => commands.clearBackupFolder()),
    onSuccess: (status: BackupFolderStatus) => {
      queryClient.setQueryData(queryKeys.backupFolder, status);
    }
  }));
}

/**
 * 追加の保存先をFinderで開くミューテーション
 */
export function useShowBackupFolderMutation() {
  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.showBackupFolder, () => commands.showBackupFolder())
  }));
}
