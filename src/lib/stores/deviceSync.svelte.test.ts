import { QueryClient } from '@tanstack/svelte-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  DeviceSyncPlan,
  DeviceSyncProgress,
  DeviceSyncResult,
  DeviceTagDifference,
  DeviceTagImportResult,
  DeviceTagProgress,
  DeviceTagScan
} from '#lib/types/models.js';

type Listener<T> = (event: { payload: T }) => void;

/** 進捗の通知を聞いている関数 */
const syncListeners = new Set<Listener<DeviceSyncProgress>>();
const tagListeners = new Set<Listener<DeviceTagProgress>>();

vi.mock('#lib/bindings.js', () => {
  const event = <T>(listeners: () => Set<Listener<T>>) => ({
    listen: vi.fn(async (listener: Listener<T>) => {
      listeners().add(listener);
      return () => listeners().delete(listener);
    })
  });
  return {
    // エラーの文の変換（`toErrorMessage`）が読む、英語でも理由を出す文の一覧
    TRANSLATABLE_ERRORS: {},
    commands: {
      planDeviceSync: vi.fn(),
      runDeviceSync: vi.fn(),
      scanDeviceTags: vi.fn(),
      importDeviceTags: vi.fn(),
      cancelDeviceSync: vi.fn()
    },
    events: {
      deviceSyncProgress: event(() => syncListeners),
      deviceTagProgress: event(() => tagListeners)
    }
  };
});

import { commands } from '#lib/bindings.js';
import { invalidateSyncSummaries } from '#lib/queries/invalidation.js';
import { deviceSync } from './deviceSync.svelte.js';
import { notifications } from './error.svelte.js';

const CARD = { id: 'card', name: 'SDカード' };

const PLAN: DeviceSyncPlan = {
  copyCount: 2,
  copyBytes: 200,
  deleteCount: 0,
  deleteBytes: 0,
  renameCount: 0,
  unchangedCount: 1,
  playlistCount: 0,
  transcodeCount: 0,
  missingSourceCount: 0,
  extraCopyCount: 0,
  extraCopyBytes: 0,
  extraDeleteCount: 0,
  freeBytes: 1000,
  requiredBytes: 200,
  hasEnoughSpace: true,
  copyPaths: [],
  deletePaths: [],
  renames: []
};

const RESULT: DeviceSyncResult = {
  copiedCount: 2,
  deletedCount: 0,
  renamedCount: 0,
  extraCopiedCount: 0,
  extraDeletedCount: 0,
  playlistCount: 0,
  errorCount: 0,
  errors: [],
  cancelled: false
};

const IMPORTED: DeviceTagImportResult = {
  importedCount: 1,
  ratingCount: 0,
  failedCount: 0,
  errors: [],
  undoId: 'w1',
  organized: null,
  cancelled: false
};

function difference(trackId: string): DeviceTagDifference {
  return {
    trackId,
    title: trackId,
    artist: null,
    album: null,
    devicePath: `Music/${trackId}.mp3`,
    fields: [{ field: 'title', library: 'a', device: 'b' }],
    rating: null,
    libraryChanged: false,
    lostBySync: true
  };
}

function scanOf(...trackIds: string[]): DeviceTagScan {
  return { differences: trackIds.map(difference), unreadableCount: 0, cancelled: false };
}

const appError = (message: string) => ({ code: 'INTERNAL', message });

/** 非同期の処理（通知を聞き始める・コマンドの結果待ち）が進むのを待つ */
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

const messages = () => notifications.items.map((item) => item.message);

let queryClient: QueryClient;
let stopWatching: () => void;

beforeEach(async () => {
  vi.clearAllMocks();
  notifications.clear();
  vi.mocked(commands.planDeviceSync).mockResolvedValue(PLAN);
  vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf());
  vi.mocked(commands.importDeviceTags).mockResolvedValue(IMPORTED);
  vi.mocked(commands.runDeviceSync).mockResolvedValue(RESULT);
  vi.mocked(commands.cancelDeviceSync).mockResolvedValue(null);
  vi.spyOn(console, 'error').mockImplementation(() => {});
  queryClient = new QueryClient();
  stopWatching = deviceSync.watch();
  await flush();
});

afterEach(() => {
  stopWatching();
  if (deviceSync.deviceId) deviceSync.discard(deviceSync.deviceId);
});

describe('同期の前の確認', () => {
  it('差分を調べた後に、デバイス側のタグを調べる。タグを調べている間は、始められない', async () => {
    const scanning = Promise.withResolvers<DeviceTagScan>();
    vi.mocked(commands.scanDeviceTags).mockReturnValue(scanning.promise);

    const checking = deviceSync.check('card');
    expect(deviceSync.isPlanning).toBe(true);
    await flush();

    expect(deviceSync.plan).toEqual(PLAN);
    expect(deviceSync.isScanning).toBe(true);
    expect(deviceSync.canStart).toBe(false);
    for (const listener of tagListeners) {
      listener({ payload: { deviceId: 'other', current: 9, total: 10 } });
      listener({ payload: { deviceId: 'card', current: 1, total: 4 } });
    }
    expect(deviceSync.tagPercent).toBe(25);

    scanning.resolve(scanOf('a'));
    await checking;
    expect(deviceSync.scan?.differences).toHaveLength(1);
    expect(deviceSync.canStart).toBe(true);
  });

  it('差分を調べられなければ、理由を出し、タグは調べない', async () => {
    vi.mocked(commands.planDeviceSync).mockRejectedValue(appError('読めません'));

    await deviceSync.check('card');

    expect(deviceSync.planError).toContain('差分を確認できませんでした');
    expect(commands.scanDeviceTags).not.toHaveBeenCalled();
    expect(deviceSync.canStart).toBe(false);
  });

  it('タグを調べられなくても、同期は始められる', async () => {
    vi.mocked(commands.scanDeviceTags).mockRejectedValue(appError('読めません'));

    await deviceSync.check('card');

    expect(deviceSync.scanError).toContain('デバイス側のタグを確認できませんでした');
    expect(deviceSync.canStart).toBe(true);
  });

  it('空き容量が足りなければ、始められない', async () => {
    vi.mocked(commands.planDeviceSync).mockResolvedValue({ ...PLAN, hasEnoughSpace: false });

    await deviceSync.check('card');
    expect(deviceSync.canStart).toBe(false);
    await deviceSync.start(queryClient, CARD);

    expect(commands.runDeviceSync).not.toHaveBeenCalled();
  });

  it('調べ直すと、違いが残る曲のチェックだけを引き継ぐ', async () => {
    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('a', 'b'));
    await deviceSync.check('card');
    deviceSync.selectedTrackIds.add('a').add('b');

    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('b', 'c'));
    await deviceSync.check('card');

    expect([...deviceSync.selectedTrackIds]).toEqual(['b']);
  });

  it('別のデバイスを調べ始めたら、前のタグの確認を止めて待ち、前の結果は使わない', async () => {
    const first = Promise.withResolvers<DeviceTagScan>();
    vi.mocked(commands.scanDeviceTags).mockReturnValueOnce(first.promise);
    const checkingFirst = deviceSync.check('card');
    await flush();
    deviceSync.selectedTrackIds.add('a');

    vi.mocked(commands.scanDeviceTags).mockResolvedValueOnce(scanOf('z'));
    const checkingSecond = deviceSync.check('walkman');
    await flush();
    expect(commands.cancelDeviceSync).toHaveBeenCalledTimes(1);
    // 前の確認が止まるまで、次の確認を始めない（Rust側は、同時に1つだけ）
    expect(commands.scanDeviceTags).toHaveBeenCalledTimes(1);

    first.resolve({ ...scanOf('a'), cancelled: true });
    await Promise.all([checkingFirst, checkingSecond]);

    expect(commands.scanDeviceTags).toHaveBeenLastCalledWith('walkman');
    expect(deviceSync.deviceId).toBe('walkman');
    expect(deviceSync.scan?.differences.map((item) => item.trackId)).toEqual(['z']);
    expect(deviceSync.selectedTrackIds.size).toBe(0);
    expect(deviceSync.isScanning).toBe(false);
  });

  it('タグの確認の中止に失敗したら、知らせて、もう一度中止できるようにする', async () => {
    const scanning = Promise.withResolvers<DeviceTagScan>();
    vi.mocked(commands.scanDeviceTags).mockReturnValue(scanning.promise);
    vi.mocked(commands.cancelDeviceSync).mockRejectedValueOnce(appError('失敗'));
    const checking = deviceSync.check('card');
    await flush();

    await deviceSync.stopScan();
    expect(deviceSync.isStoppingScan).toBe(false);
    expect(notifications.items).toHaveLength(1);

    await deviceSync.stopScan();
    expect(deviceSync.isStoppingScan).toBe(true);
    scanning.resolve({ ...scanOf(), cancelled: true });
    await checking;
    expect(deviceSync.isStoppingScan).toBe(false);
  });
});

describe('確認の後の変更', () => {
  it('同期する内容が変わったら、調べ直すまで始められない', async () => {
    await deviceSync.check('card');

    invalidateSyncSummaries(queryClient);
    expect(deviceSync.isOutdated).toBe(true);
    await deviceSync.start(queryClient, CARD);
    expect(commands.runDeviceSync).not.toHaveBeenCalled();

    await deviceSync.check('card');
    expect(deviceSync.canStart).toBe(true);
  });

  it('差分を調べている間の変更にも気づく', async () => {
    const planning = Promise.withResolvers<DeviceSyncPlan>();
    vi.mocked(commands.planDeviceSync).mockReturnValue(planning.promise);
    const checking = deviceSync.check('card');

    deviceSync.markOutdated('card');
    planning.resolve(PLAN);
    await checking;

    expect(deviceSync.isOutdated).toBe(true);
  });

  it('ほかのデバイスの設定の変更では、古くしない', async () => {
    await deviceSync.check('card');

    deviceSync.markOutdated('walkman');

    expect(deviceSync.isOutdated).toBe(false);
  });

  it('受け取るのをやめたら、変更を見ない', async () => {
    await deviceSync.check('card');
    stopWatching();

    invalidateSyncSummaries(queryClient);

    expect(deviceSync.isOutdated).toBe(false);
  });
});

describe('同期', () => {
  it('同期して、進捗を受け取り、終わったら名前を付けて知らせる', async () => {
    await deviceSync.check('card');
    const running = Promise.withResolvers<DeviceSyncResult>();
    vi.mocked(commands.runDeviceSync).mockReturnValue(running.promise);
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');

    const syncing = deviceSync.start(queryClient, CARD);
    await flush();
    expect(deviceSync.isSyncingDevice('card')).toBe(true);
    expect(deviceSync.isSyncingDevice('walkman')).toBe(false);
    expect(commands.importDeviceTags).not.toHaveBeenCalled();
    for (const listener of syncListeners) {
      listener({
        payload: {
          deviceId: 'card',
          current: 1,
          total: 2,
          bytesDone: 50,
          bytesTotal: 200,
          currentFile: 'a.mp3',
          converting: false
        }
      });
    }
    expect(deviceSync.percent).toBe(25);
    // 同期の間は、別のデバイスを調べない・片付けない
    await deviceSync.check('walkman');
    deviceSync.discard('card');
    expect(deviceSync.deviceId).toBe('card');

    running.resolve(RESULT);
    await syncing;
    expect(deviceSync.isSyncing).toBe(false);
    expect(deviceSync.result).toEqual(RESULT);
    // 終わった確認のまま、もう一度は始められない
    expect(deviceSync.canStart).toBe(false);
    expect(messages()).toEqual(['「SDカード」への同期が完了しました']);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: ['syncDevices'] });
  });

  it('チェックした曲のタグを先に反映し、終わってから「元に戻す」を付けて知らせる', async () => {
    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('a', 'b'));
    await deviceSync.check('card');
    deviceSync.selectedTrackIds.add('b');

    await deviceSync.start(queryClient, CARD);

    expect(commands.importDeviceTags).toHaveBeenCalledWith('card', ['b']);
    expect(vi.mocked(commands.importDeviceTags).mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(commands.runDeviceSync).mock.invocationCallOrder[0]
    );
    expect(deviceSync.importedCount).toBe(1);
    expect(notifications.items.map((item) => item.action?.label)).toEqual([undefined, '元に戻す']);
    // 自分の反映では、確認を古くしない（調べ直しも要らない）
    expect(deviceSync.isOutdated).toBe(false);
    expect(commands.planDeviceSync).toHaveBeenCalledTimes(1);
  });

  it('反映できない曲があれば、同期を始めずに、残りを調べ直す', async () => {
    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('a', 'b'));
    await deviceSync.check('card');
    deviceSync.selectedTrackIds.add('a').add('b');
    vi.mocked(commands.importDeviceTags).mockResolvedValue({
      ...IMPORTED,
      failedCount: 1,
      errors: ['b: 書けません']
    });
    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('b'));

    await deviceSync.start(queryClient, CARD);

    expect(commands.runDeviceSync).not.toHaveBeenCalled();
    expect(deviceSync.importFailure?.errors).toEqual(['b: 書けません']);
    expect(deviceSync.result).toBeNull();
    expect(commands.planDeviceSync).toHaveBeenCalledTimes(2);
    expect([...deviceSync.selectedTrackIds]).toEqual(['b']);
    expect(deviceSync.canStart).toBe(true);
    expect(messages()[0]).toContain('同期は、まだ始めていません');
  });

  it('反映している間に中止したら、同期を始めない', async () => {
    vi.mocked(commands.scanDeviceTags).mockResolvedValue(scanOf('a'));
    await deviceSync.check('card');
    deviceSync.selectedTrackIds.add('a');
    const importing = Promise.withResolvers<DeviceTagImportResult>();
    vi.mocked(commands.importDeviceTags).mockReturnValue(importing.promise);

    const syncing = deviceSync.start(queryClient, CARD);
    expect(deviceSync.isImporting).toBe(true);
    await deviceSync.stop();
    // 最後の曲を反映した後に止まった（`cancelled`が付かない）
    importing.resolve(IMPORTED);
    await syncing;

    expect(commands.runDeviceSync).not.toHaveBeenCalled();
    expect(deviceSync.importFailure?.summary).toContain('タグの反映を中止しました');
    expect(deviceSync.isStopping).toBe(false);
  });

  it('同期に失敗したら、理由を出して知らせる', async () => {
    await deviceSync.check('card');
    vi.mocked(commands.runDeviceSync).mockRejectedValue(appError('カードが外れました'));

    await deviceSync.start(queryClient, CARD);

    expect(deviceSync.syncError).toContain('同期に失敗しました');
    expect(messages()).toHaveLength(1);
    expect(messages()[0]).toContain('SDカード');
    expect(deviceSync.isSyncing).toBe(false);
    // 差分は残り、もう一度始められる
    expect(deviceSync.canStart).toBe(true);
  });

  it.each([
    [{ cancelled: true }, '「SDカード」への同期を中止しました'],
    [{ errorCount: 2 }, '「SDカード」への同期が終わりました（エラー2件']
  ])('中止・エラーの結果は、完了とは別の文で知らせる（%o）', async (overrides, message) => {
    await deviceSync.check('card');
    vi.mocked(commands.runDeviceSync).mockResolvedValue({ ...RESULT, ...overrides });

    await deviceSync.start(queryClient, CARD);

    expect(messages()[0]).toContain(message);
    expect(notifications.items[0].type).toBe('warning');
  });

  it('中止に失敗したら、知らせて、もう一度中止できるようにする', async () => {
    await deviceSync.check('card');
    const running = Promise.withResolvers<DeviceSyncResult>();
    vi.mocked(commands.runDeviceSync).mockReturnValue(running.promise);
    vi.mocked(commands.cancelDeviceSync).mockRejectedValueOnce(appError('失敗'));

    const syncing = deviceSync.start(queryClient, CARD);
    await deviceSync.stop();
    expect(deviceSync.isStopping).toBe(false);
    expect(notifications.items).toHaveLength(1);

    running.resolve(RESULT);
    await syncing;
  });

  it('片付けると、調べる前の状態に戻る', async () => {
    await deviceSync.check('card');
    await deviceSync.start(queryClient, CARD);

    deviceSync.discard('walkman');
    expect(deviceSync.result).not.toBeNull();
    deviceSync.discard('card');

    expect(deviceSync.deviceId).toBeNull();
    expect(deviceSync.plan).toBeNull();
    expect(deviceSync.result).toBeNull();
  });
});
