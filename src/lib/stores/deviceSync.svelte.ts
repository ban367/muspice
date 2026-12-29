/**
 * デバイスへの同期の状態（同期の前の確認・進捗・結果。ADR-196）
 *
 * 確認・同期はRust側で進み、進捗がイベントで届く。デバイスのページを離れても続き、同期が終わると
 * 通知が出る。同時に扱うデバイスは1台だけ（Rust側も、実行できる同期は1つ）。
 *
 * 流れ: `check`（差分と、デバイス側で変えられたタグを調べる）→ 利用者が反映する曲を選ぶ →
 * `start`（選んだ曲のタグをMacの曲へ反映 → 同期）→ 結果。反映が済まなかった時は、デバイス側の変更を
 * 上書きしないように、同期を始めずに、残りを調べ直す（ADR-195）。
 */
import type { QueryClient } from '@tanstack/svelte-query';
import { SvelteSet } from 'svelte/reactivity';
import { events } from '#lib/bindings.js';
import type {
  DeviceSyncPlan,
  DeviceSyncProgress,
  DeviceSyncResult,
  DeviceTagProgress,
  DeviceTagScan,
  SyncDevice
} from '#lib/types/models.js';
import {
  cancelDeviceSync,
  importDeviceTags,
  planDeviceSync,
  runDeviceSync,
  scanDeviceTags
} from '#lib/queries/devices.js';
import { onSyncContentsChanged } from '#lib/queries/invalidation.js';
import { handleError, showSuccess, showWarning, toErrorMessage } from '#lib/stores/error.svelte.js';
import { tagUndo } from '#lib/stores/tagUndo.svelte.js';
import { setOf } from '#lib/utils/collections.js';
import { syncProgressPercent } from '#lib/utils/devices.js';
import { stopListening } from '#lib/utils/listen.js';
import { progressPercent } from '#lib/utils/progress.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** タグを反映できず、同期を始めなかった理由 */
interface ImportFailure {
  summary: string;
  errors: string[];
}

class DeviceSyncState {
  /** 確認・同期しているデバイス（まだ調べていない間はnull） */
  deviceId = $state<string | null>(null);

  /** 差分を調べているか */
  isPlanning = $state(false);
  plan = $state.raw<DeviceSyncPlan | null>(null);
  planError = $state('');
  /** 調べた後に、ライブラリか同期する内容が変わったか（もう一度調べるまで、同期を始めない） */
  isOutdated = $state(false);

  /** デバイス側で変えられたタグを調べているか */
  isScanning = $state(false);
  /** タグの確認を止めるように頼んでから、止まるまでの間 */
  isStoppingScan = $state(false);
  /** デバイス側で変えられたタグ（調べている間・調べられなかった時はnull） */
  scan = $state.raw<DeviceTagScan | null>(null);
  scanError = $state('');
  /** タグの確認・反映の進捗 */
  tagProgress = $state.raw<DeviceTagProgress | null>(null);
  /** Macの曲へ反映する曲（チェックした曲） */
  readonly selectedTrackIds = new SvelteSet<string>();

  /** 同期しているか（その前の、タグの反映を含む） */
  isSyncing = $state(false);
  isImporting = $state(false);
  /** 同期の中止を頼んでから、止まるまでの間 */
  isStopping = $state(false);
  progress = $state.raw<DeviceSyncProgress | null>(null);
  result = $state.raw<DeviceSyncResult | null>(null);
  syncError = $state('');
  importFailure = $state.raw<ImportFailure | null>(null);
  /** 今の確認の後に、Macの曲へ反映した曲数と、そのうち評価を反映した曲数 */
  importedCount = $state(0);
  importedRatingCount = $state(0);

  /** 今の確認の番号（やめた・調べ直した後に届いた、前の結果を捨てるため）と、実行中のタグの確認 */
  #currentCheck = 0;
  #runningScan: Promise<unknown> = Promise.resolve();

  /** タグの確認・反映が進んだ割合 */
  get tagPercent(): number {
    return this.tagProgress ? progressPercent(this.tagProgress.current, this.tagProgress.total) : 0;
  }

  /** 同期（その前の、タグの反映）が進んだ割合 */
  get percent(): number {
    if (this.isImporting) return this.tagPercent;
    return this.progress ? syncProgressPercent(this.progress) : 0;
  }

  /** 同期を始められるか */
  get canStart(): boolean {
    return (
      this.plan !== null &&
      this.plan.hasEnoughSpace &&
      this.result === null &&
      !this.isOutdated &&
      !this.isScanning &&
      !this.isSyncing
    );
  }

  /** そのデバイスを同期しているか（この間は、設定・登録を変えられない） */
  isSyncingDevice(deviceId: string): boolean {
    return this.isSyncing && this.deviceId === deviceId;
  }

  /** そのデバイスを読み書きしているか（この間は、取り出せない） */
  isUsingDevice(deviceId: string): boolean {
    return this.deviceId === deviceId && (this.isPlanning || this.isScanning || this.isSyncing);
  }

  /**
   * 進捗の通知と、同期する内容の変更を受け取り始める（メインウィンドウを表示している間、呼んでおく）
   * @returns 受け取るのをやめる関数
   */
  watch(): () => void {
    const unlistenSync = events.deviceSyncProgress.listen(({ payload }) => {
      if (this.isSyncingDevice(payload.deviceId)) this.progress = payload;
    });
    const unlistenTags = events.deviceTagProgress.listen(({ payload }) => {
      if (payload.deviceId === this.deviceId && (this.isScanning || this.isImporting)) {
        this.tagProgress = payload;
      }
    });
    const stopWatchingContents = onSyncContentsChanged(() => {
      if (this.deviceId !== null) this.markOutdated(this.deviceId);
    });
    return () => {
      stopListening(unlistenSync, unlistenTags);
      stopWatchingContents();
    };
  }

  /** 差分と、デバイス側で変えられたタグを調べる（前の結果は消す。チェックは、違いが残る曲だけ残す） */
  async check(deviceId: string): Promise<void> {
    if (this.isSyncing) return;
    if (this.deviceId !== deviceId) this.selectedTrackIds.clear();
    this.deviceId = deviceId;
    this.#clearOutcome();
    await this.#load(deviceId);
  }

  /** デバイス側で変えられたタグだけを、もう一度調べる */
  async scanAgain(): Promise<void> {
    if (this.deviceId === null || this.isSyncing || this.isScanning) return;
    await this.#scanTags(this.deviceId);
  }

  /** タグの確認を途中でやめる（差分は残り、そのまま同期を始められる） */
  async stopScan(): Promise<void> {
    if (!this.isScanning || this.isStoppingScan) return;
    this.isStoppingScan = true;
    try {
      await cancelDeviceSync();
    } catch (error) {
      this.isStoppingScan = false;
      handleError(error, m.operations.cancelDeviceSync);
    }
  }

  /**
   * 確認の内容が古くなったことを記録する（調べた後に、ライブラリ・同期する内容・デバイスが変わった）
   *
   * 同期の中身は、Rust側が始める時に求め直す。確かめた内容と違うまま始めると、一覧になかった曲が
   * デバイスから消えたり、Macで直したばかりのタグがデバイスの値で上書きされたりするため、調べ直させる。
   */
  markOutdated(deviceId: string): void {
    if (this.deviceId !== deviceId || this.isSyncing || this.result) return;
    if (this.isPlanning || this.plan) this.isOutdated = true;
  }

  /** 確認・結果を片付けて、調べる前の状態に戻す（同期の間は、何もしない） */
  discard(deviceId: string): void {
    if (this.deviceId !== deviceId || this.isSyncing) return;
    this.#currentCheck++;
    void this.stopScan();
    this.deviceId = null;
    this.isPlanning = false;
    this.plan = null;
    this.planError = '';
    this.isOutdated = false;
    this.isScanning = false;
    this.scan = null;
    this.scanError = '';
    this.selectedTrackIds.clear();
    this.#clearOutcome();
  }

  /** チェックした曲のタグをMacの曲へ反映してから、同期する（終わるまで待つ。結果は、通知にも出す） */
  async start(queryClient: QueryClient, device: Pick<SyncDevice, 'id' | 'name'>): Promise<void> {
    const { id: deviceId, name } = device;
    if (this.deviceId !== deviceId || !this.canStart) return;
    this.isSyncing = true;
    this.isStopping = false;
    this.progress = null;
    this.syncError = '';
    this.importFailure = null;
    /** 反映した書き込み（「元に戻す」は、同期が終わってから出す。途中で戻すと、戻した値で同期するため） */
    let written: { count: number; undoId: string } | null = null;

    try {
      const imported = await this.#importTags(queryClient, deviceId);
      if (imported.undoId !== null) {
        written = { count: imported.count, undoId: imported.undoId };
      }
      if (!this.importFailure) this.result = await runDeviceSync(queryClient, deviceId);
    } catch (error) {
      this.syncError = m.devices.syncView.failed(toErrorMessage(error));
    } finally {
      this.isSyncing = false;
      this.isStopping = false;
      this.progress = null;
    }
    this.#notifyFinished(name);
    if (written) tagUndo.notifyWritten(queryClient, written.count, written.undoId);

    // 同期が済まなかった時は、タグを反映した後の内容で、差分と残りの違いを調べ直す
    if (!this.result && (this.importFailure || written)) await this.#load(deviceId);
  }

  /** 同期（その前の、タグの反映）を中止する */
  async stop(): Promise<void> {
    if (!this.isSyncing || this.isStopping) return;
    this.isStopping = true;
    try {
      await cancelDeviceSync();
    } catch (error) {
      this.isStopping = false;
      handleError(error, m.operations.cancelDeviceSync);
    }
  }

  #clearOutcome(): void {
    this.progress = null;
    this.result = null;
    this.syncError = '';
    this.importFailure = null;
    this.importedCount = 0;
    this.importedRatingCount = 0;
  }

  async #load(deviceId: string): Promise<void> {
    const check = ++this.#currentCheck;
    // 前のタグの確認は、結果を使わないため止める
    void this.stopScan();
    this.isScanning = false;
    this.isPlanning = true;
    this.isOutdated = false;
    this.plan = null;
    this.planError = '';
    this.scan = null;
    this.scanError = '';
    try {
      const plan = await planDeviceSync(deviceId);
      if (check !== this.#currentCheck) return;
      this.plan = plan;
    } catch (error) {
      if (check !== this.#currentCheck) return;
      this.planError = m.devices.syncView.planFailed(toErrorMessage(error));
      return;
    } finally {
      if (check === this.#currentCheck) this.isPlanning = false;
    }
    await this.#scanTags(deviceId);
  }

  async #scanTags(deviceId: string): Promise<void> {
    const check = ++this.#currentCheck;
    this.scan = null;
    this.scanError = '';
    this.tagProgress = null;
    this.isScanning = true;
    this.isStoppingScan = false;
    // 前の確認が止まるのを待つ（同時には実行できない）
    await this.#runningScan;
    if (check !== this.#currentCheck) return;

    const running = scanDeviceTags(deviceId);
    this.#runningScan = running.catch(() => {});
    try {
      const scan = await running;
      if (check !== this.#currentCheck) return;
      this.scan = scan;
      // 調べ直した時は、もう違いのない曲のチェックを外す
      const found = setOf(scan.differences.map((difference) => difference.trackId));
      for (const id of this.selectedTrackIds) {
        if (!found.has(id)) this.selectedTrackIds.delete(id);
      }
    } catch (error) {
      if (check !== this.#currentCheck) return;
      this.scanError = m.devices.tagDifferences.scanFailed(toErrorMessage(error));
      this.selectedTrackIds.clear();
    }
    this.isScanning = false;
    this.isStoppingScan = false;
  }

  /**
   * チェックした曲のタグを、Macの曲へ反映する
   *
   * 反映できなかった曲がある・中止した時は、`importFailure`に理由を入れる（同期へ進まない）。
   */
  async #importTags(
    queryClient: QueryClient,
    deviceId: string
  ): Promise<{ count: number; undoId: string | null }> {
    const trackIds = (this.scan?.differences ?? [])
      .map((difference) => difference.trackId)
      .filter((id) => this.selectedTrackIds.has(id));
    if (trackIds.length === 0) return { count: 0, undoId: null };

    const messages = m.devices.tagDifferences;
    this.tagProgress = null;
    this.isImporting = true;
    try {
      const imported = await importDeviceTags(queryClient, deviceId, trackIds);
      const { importedCount, failedCount } = imported;
      this.importedCount += importedCount;
      this.importedRatingCount += imported.ratingCount;
      if (failedCount > 0) {
        this.importFailure = {
          summary: messages.partiallyImported(importedCount, failedCount),
          errors: imported.errors
        };
      } else if (imported.cancelled || this.isStopping) {
        // 最後の曲を反映している間に中止を押した場合も、同期へ進まない
        this.importFailure = { summary: messages.importStopped(importedCount), errors: [] };
      }
      return { count: importedCount, undoId: imported.undoId };
    } catch (error) {
      this.importFailure = { summary: messages.importFailed(toErrorMessage(error)), errors: [] };
      return { count: 0, undoId: null };
    } finally {
      this.isImporting = false;
    }
  }

  /** 終わったこと（始めなかった・失敗したことも）を知らせる（ほかの画面を見ていることがあるため） */
  #notifyFinished(name: string): void {
    const messages = m.devices.syncView;
    if (!this.result) {
      const reason = this.importFailure?.summary ?? this.syncError;
      showWarning(messages.failedNotice(name, reason));
    } else if (this.result.cancelled) {
      showWarning(messages.cancelledNotice(name));
    } else if (this.result.errorCount > 0) {
      showWarning(messages.errorsNotice(name, this.result.errorCount));
    } else {
      showSuccess(messages.completedNotice(name));
    }
  }
}

/** デバイスへの同期（デバイスのページの「同期」タブが使い、サイドバーにも進み具合を出す） */
export const deviceSync = new DeviceSyncState();
