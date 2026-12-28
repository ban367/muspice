/**
 * 転送先デバイス（SDカードなどのフォルダ）のクエリ・ミューテーション
 *
 * デバイスの一覧には、接続されているか（転送先のフォルダに管理ファイルがあるか）と
 * 空き容量が含まれる。どちらもアプリの外で変わるため、ウィンドウに戻ったとき
 * （`Sidebar`）と、デバイスのページを開いている間は一定の間隔で読み直す。
 */

import {
  createMutation,
  createQuery,
  useQueryClient,
  type QueryClient
} from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type {
  DeviceSyncPlan,
  DeviceSyncResult,
  DeviceTagImportResult,
  DeviceTagScan,
  SyncDevice,
  SyncDeviceConfig
} from '#lib/types/models.js';
import { queryKeys } from './keys.js';
import { invalidateTagQueries, invalidateTrackListQueries } from './invalidation.js';
import { withErrorToast } from './shared.js';
import { notifyNotOrganized } from './tracks.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** デバイスのページを開いている間に、接続の状態を読み直す間隔（ms） */
const CONNECTION_POLL_INTERVAL_MS = 5000;

/** ほかの画面の間に（サイドバーが）接続の状態を読み直す間隔（ms。抜き差しを知らせるため。ADR-113） */
const BACKGROUND_POLL_INTERVAL_MS = 15000;

/** ロールバック用に直前のデバイス一覧を保持するコンテキスト */
interface DevicesSnapshot {
  previousDevices: SyncDevice[] | undefined;
}

/** デバイスの設定の更新内容 */
interface UpdateDeviceVariables {
  deviceId: string;
  config: SyncDeviceConfig;
}

/**
 * 転送先デバイスの一覧を取得するクエリ
 *
 * @param options.poll 一定の間隔で読み直す（デバイスの抜き差しを反映する。デバイスのページ用）
 */
export function useSyncDevicesQuery(options: { poll?: boolean | 'background' } = {}) {
  return createQuery(() => ({
    queryKey: queryKeys.syncDevices,
    queryFn: () => withErrorToast(m.operations.fetchDevices, () => commands.getSyncDevices()),
    ...(options.poll === true
      ? { refetchInterval: CONNECTION_POLL_INTERVAL_MS, refetchOnMount: 'always' as const }
      : options.poll === 'background'
        ? { refetchInterval: BACKGROUND_POLL_INTERVAL_MS }
        : {})
  }));
}

/**
 * 同期する内容の曲数と、ライブラリでのサイズの合計（デバイスのページの見通し。ADR-113）
 *
 * デバイスに触れずにライブラリの記録から求める。設定を変えた時（`useUpdateSyncDeviceMutation`）と、
 * ライブラリ・プレイリスト・評価・お気に入りが変わった時（`queryKeys.syncSelectionSummaries`の無効化）に取り直す。
 */
export function useSyncSelectionSummaryQuery(deviceId: () => string) {
  return createQuery(() => ({
    queryKey: queryKeys.syncSelectionSummary(deviceId()),
    queryFn: () =>
      withErrorToast(m.operations.fetchDevices, () => commands.getSyncSelectionSummary(deviceId()))
  }));
}

/**
 * デバイスのドライブを取り出すミューテーション（macOS。`SyncDevice.ejectable`の時だけ使う）
 */
export function useEjectSyncDeviceMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (deviceId: string) =>
      withErrorToast(m.operations.ejectDevice, () => commands.ejectSyncDevice(deviceId)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices })
  }));
}

/**
 * フォルダを選ぶダイアログ（Rust側が開く）を開き、選んだフォルダを転送先デバイスとして
 * 登録するミューテーション（選ばずに閉じた場合はnullを返す）
 */
export function useRegisterSyncDeviceMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.registerDevice, () => commands.registerSyncDevice()),
    onSuccess: (device: SyncDevice | null) => {
      if (device) return queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
    }
  }));
}

/**
 * デバイスの設定（名前と同期する対象）を更新するミューテーション（Optimistic Update付き）
 */
export function useUpdateSyncDeviceMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ deviceId, config }: UpdateDeviceVariables) =>
      withErrorToast(m.operations.updateDevice, () => commands.updateSyncDevice(deviceId, config)),
    onMutate: async ({ deviceId, config }: UpdateDeviceVariables): Promise<DevicesSnapshot> => {
      // 進行中のクエリをキャンセル（後から古い結果で上書きされるのを防ぐ）
      await queryClient.cancelQueries({ queryKey: queryKeys.syncDevices });
      const previousDevices = queryClient.getQueryData<SyncDevice[]>(queryKeys.syncDevices);
      if (previousDevices) {
        queryClient.setQueryData<SyncDevice[]>(
          queryKeys.syncDevices,
          previousDevices.map((device) =>
            device.id === deviceId ? { ...device, ...config } : device
          )
        );
      }
      return { previousDevices };
    },
    onError: (
      _error: unknown,
      _variables: UpdateDeviceVariables,
      context: DevicesSnapshot | undefined
    ) => {
      if (context?.previousDevices) {
        queryClient.setQueryData(queryKeys.syncDevices, context.previousDevices);
      }
    },
    onSettled: (_data: unknown, _error: unknown, { deviceId }: UpdateDeviceVariables) =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices }),
        // 同期する内容が変わったら、見通しも取り直す
        queryClient.invalidateQueries({ queryKey: queryKeys.syncSelectionSummary(deviceId) })
      ])
  }));
}

/**
 * フォルダを選ぶダイアログ（Rust側が開く）を開き、デバイスの転送先をそのフォルダに変える
 * ミューテーション（選ばずに閉じた場合はnullを返す）
 */
export function useRelinkSyncDeviceMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (deviceId: string) =>
      withErrorToast(m.operations.relinkDevice, () => commands.relinkSyncDevice(deviceId)),
    onSuccess: (device: SyncDevice | null) => {
      if (device) return queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
    }
  }));
}

/**
 * デバイスの登録を解除するミューテーション（デバイス上のファイルは消さない）
 */
export function useRemoveSyncDeviceMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (deviceId: string) =>
      withErrorToast(m.operations.removeDevice, () => commands.removeSyncDevice(deviceId)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices })
  }));
}

/**
 * 同期で行う処理の件数と必要な容量を調べる
 *
 * 結果は同期の前の確認にだけ使うため、キャッシュしない。ここから下の関数は、画面を離れても続く
 * 同期の状態（`#lib/stores/deviceSync.svelte`）が使い、エラーもそこで画面と通知に出す。
 */
export function planDeviceSync(deviceId: string): Promise<DeviceSyncPlan> {
  return commands.planDeviceSync(deviceId);
}

/** デバイスへ同期する */
export async function runDeviceSync(
  queryClient: QueryClient,
  deviceId: string
): Promise<DeviceSyncResult> {
  try {
    return await commands.runDeviceSync(deviceId);
  } finally {
    // 失敗・中止した場合も途中までは反映されているため、空き容量などを読み直す
    void queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
  }
}

/** デバイスの側で変えられたタグを調べる（ADR-195） */
export function scanDeviceTags(deviceId: string): Promise<DeviceTagScan> {
  return commands.scanDeviceTags(deviceId);
}

/**
 * 選んだ曲のデバイス側のタグを、ライブラリの曲へ反映する（ADR-195）
 *
 * 反映できなかった曲は結果の`failedCount`・`errors`で返る（残りは反映される）。
 */
export async function importDeviceTags(
  queryClient: QueryClient,
  deviceId: string,
  trackIds: string[]
): Promise<DeviceTagImportResult> {
  const result = await commands.importDeviceTags(deviceId, trackIds);
  if (result.importedCount > 0) {
    invalidateTrackListQueries(queryClient);
    invalidateTagQueries(queryClient);
    notifyNotOrganized(result.organized);
  }
  return result;
}

/** 実行中の同期（デバイス側のタグの確認・反映も含む）を中止する */
export function cancelDeviceSync(): Promise<null> {
  return commands.cancelDeviceSync();
}
