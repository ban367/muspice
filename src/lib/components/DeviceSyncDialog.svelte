<!--
  @component DeviceSyncDialog
  デバイスへの同期のダイアログ。
  開くと差分（コピー・削除する曲数と必要な容量）を調べて表示し、確認の後に同期する。
  同期中は進捗を表示し、中止できる（閉じる操作は受け付けない）。

  差分の後に、デバイス側で変えられたタグも調べて、違う曲を一覧に出す（ADR-195）。チェックした曲のタグは、
  同期の前にMacの曲へ反映する。反映が済まなかった時は、デバイス側の変更を上書きしないように、同期を
  始めずに、残りを調べ直す。
-->
<script lang="ts">
  import ProgressBar from '#lib/components/ui/ProgressBar.svelte';
  import { useQueryClient } from '@tanstack/svelte-query';
  import { untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { events } from '#lib/bindings.js';
  import {
    cancelDeviceSync,
    useEjectSyncDeviceMutation,
    useImportDeviceTagsMutation,
    usePlanDeviceSyncMutation,
    useRunDeviceSyncMutation,
    useScanDeviceTagsMutation
  } from '#lib/queries/devices.js';
  import { showSuccess, toErrorMessage } from '#lib/stores/error.svelte.js';
  import { tagUndo } from '#lib/stores/tagUndo.svelte.js';
  import type {
    DeviceSyncPlan,
    DeviceSyncProgress,
    DeviceSyncResult,
    DeviceTagProgress,
    DeviceTagScan,
    SyncDevice
  } from '#lib/types/models.js';
  import DeviceTagDifferences from './DeviceTagDifferences.svelte';
  import { Modal } from '#lib/components/ui/index.js';
  import { isDeviceUpToDate, missingSpaceBytes, syncProgressPercent } from '#lib/utils/devices.js';
  import { setOf } from '#lib/utils/collections.js';
  import { formatFileSize } from '#lib/utils/format.js';
  import { listenWhile } from '#lib/utils/listen.js';
  import { progressPercent } from '#lib/utils/progress.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 表示するか */
    open: boolean;
    /** 同期するデバイス */
    device: SyncDevice;
    /** 閉じる操作があったときに呼ばれる */
    onClose: () => void;
  }

  let { open, device, onClose }: Props = $props();

  const planMutation = usePlanDeviceSyncMutation();
  const runMutation = useRunDeviceSyncMutation();
  const ejectMutation = useEjectSyncDeviceMutation();
  const scanMutation = useScanDeviceTagsMutation();
  const importMutation = useImportDeviceTagsMutation();
  const queryClient = useQueryClient();

  /** ドライブを取り出して閉じる（失敗はトーストで知らせ、開いたままにする） */
  async function ejectAndClose() {
    const name = device.name;
    try {
      await ejectMutation.mutateAsync(device.id);
      showSuccess(m.devices.ejected(name));
      onClose();
    } catch {
      // トーストで知らせ済み
    }
  }

  let plan = $state<DeviceSyncPlan | null>(null);
  let planError = $state('');
  let isSyncing = $state(false);
  let isStopping = $state(false);
  let progress = $state<DeviceSyncProgress | null>(null);
  let result = $state<DeviceSyncResult | null>(null);
  let syncError = $state('');

  /** デバイス側で変えられたタグを調べた結果（調べている間・調べられなかった時はnull） */
  let scan = $state.raw<DeviceTagScan | null>(null);
  let scanError = $state('');
  let isScanning = $state(false);
  let isStoppingScan = $state(false);
  /** タグの確認・反映の進捗 */
  let tagProgress = $state<DeviceTagProgress | null>(null);
  /** Macの曲へ反映する曲（チェックした曲） */
  const selectedTrackIds = new SvelteSet<string>();
  let isImporting = $state(false);
  /** 開いてからMacの曲へ反映した曲数と、そのうち評価を反映した曲数 */
  let importedCount = $state(0);
  let importedRatingCount = $state(0);
  /** 反映が済まず、同期を始めなかった理由 */
  let importFailure = $state.raw<{ summary: string; errors: string[] } | null>(null);
  /** 閉じてから知らせる、タグの書き込み（開いている間は、通知がダイアログの後ろに隠れるため） */
  let written: { count: number; undoId: string } | null = null;
  /** 今の確認の番号（閉じた後・調べ直した後に届いた、前の結果を捨てるため）と、実行中のタグの確認 */
  let currentCheck = 0;
  let runningScan: Promise<unknown> = Promise.resolve();

  const messages = $derived(m.devices.syncDialog);
  const tagMessages = $derived(m.devices.tagDifferences);
  /** タグの確認・反映が進んだ割合 */
  const tagPercent = $derived(
    tagProgress ? progressPercent(tagProgress.current, tagProgress.total) : 0
  );
  const percent = $derived(isImporting ? tagPercent : progress ? syncProgressPercent(progress) : 0);
  /** デバイス側で変えられた曲の一覧を出しているか（広い画面にする） */
  const hasDifferences = $derived(!result && !isSyncing && !!scan && scan.differences.length > 0);
  // コピーが済んだ後（プレイリストの書き出し・管理ファイルの保存）
  const isFinishing = $derived(progress !== null && progress.current >= progress.total);

  // 開いたときに差分を調べる（デバイスの一覧の読み直しでは調べ直さない）。閉じたら、確認を止める
  $effect(() => {
    if (!open) return;
    untrack(() => {
      progress = null;
      result = null;
      syncError = '';
      isStopping = false;
      importFailure = null;
      importedCount = 0;
      importedRatingCount = 0;
      selectedTrackIds.clear();
      void loadPlan(device.id);
    });
    return () => untrack(leave);
  });

  /** 閉じた時の後始末（タグの確認を止め、タグの書き込みを「元に戻す」を付けて知らせる） */
  function leave() {
    currentCheck++;
    if (isScanning) void stopScan();
    isScanning = false;
    if (written) tagUndo.notifyWritten(queryClient, written.count, written.undoId);
    written = null;
  }

  /** 差分と、デバイス側で変えられたタグを調べる */
  async function loadPlan(deviceId: string) {
    const check = ++currentCheck;
    plan = null;
    planError = '';
    scan = null;
    scanError = '';
    try {
      const loaded = await planMutation.mutateAsync(deviceId);
      if (check !== currentCheck) return;
      plan = loaded;
    } catch (error) {
      if (check === currentCheck) planError = messages.planFailed(toErrorMessage(error));
      return;
    }
    await scanTags(deviceId);
  }

  async function scanTags(deviceId: string) {
    const check = ++currentCheck;
    scan = null;
    scanError = '';
    tagProgress = null;
    isScanning = true;
    isStoppingScan = false;
    // 前に開いた時の確認が止まるのを待つ（同時には実行できない）
    await runningScan;
    if (check !== currentCheck) return;

    const running = listenWhile(
      events.deviceTagProgress,
      (payload) => {
        if (check === currentCheck && payload.deviceId === deviceId) tagProgress = payload;
      },
      () => scanMutation.mutateAsync(deviceId)
    );
    runningScan = running.catch(() => {});
    try {
      const scanned = await running;
      if (check !== currentCheck) return;
      scan = scanned;
      // 調べ直した時は、もう違いのない曲のチェックを外す
      const found = setOf(scanned.differences.map((difference) => difference.trackId));
      for (const id of selectedTrackIds) if (!found.has(id)) selectedTrackIds.delete(id);
    } catch (error) {
      if (check !== currentCheck) return;
      scanError = tagMessages.scanFailed(toErrorMessage(error));
      selectedTrackIds.clear();
    }
    isScanning = false;
  }

  async function stopScan() {
    isStoppingScan = true;
    try {
      await cancelDeviceSync();
    } catch {
      // 失敗はトースト通知済み。もう一度中止できるようにする
      isStoppingScan = false;
    }
  }

  /**
   * チェックした曲のタグを、Macの曲へ反映する
   *
   * @returns 同期へ進めるか（反映できなかった曲がある・中止した時は、進めない）
   */
  async function importTags(deviceId: string): Promise<boolean> {
    const trackIds = (scan?.differences ?? [])
      .map((difference) => difference.trackId)
      .filter((id) => selectedTrackIds.has(id));
    if (trackIds.length === 0) return true;

    tagProgress = null;
    isImporting = true;
    try {
      const imported = await listenWhile(
        events.deviceTagProgress,
        (payload) => {
          if (payload.deviceId === deviceId) tagProgress = payload;
        },
        () => importMutation.mutateAsync({ deviceId, trackIds })
      );
      importedCount += imported.importedCount;
      importedRatingCount += imported.ratingCount;
      if (imported.undoId !== null) {
        written = { count: imported.importedCount, undoId: imported.undoId };
      }
      if (imported.failedCount > 0) {
        importFailure = {
          summary: tagMessages.partiallyImported(imported.importedCount, imported.failedCount),
          errors: imported.errors
        };
        return false;
      }
      // 最後の曲を反映している間に中止を押した場合も、同期へ進まない
      if (imported.cancelled || isStopping) {
        importFailure = {
          summary: tagMessages.importStopped(imported.importedCount),
          errors: []
        };
        return false;
      }
      return true;
    } catch (error) {
      importFailure = { summary: tagMessages.importFailed(toErrorMessage(error)), errors: [] };
      return false;
    } finally {
      isImporting = false;
    }
  }

  async function startSync() {
    const deviceId = device.id;
    const importedBefore = importedCount;
    isSyncing = true;
    isStopping = false;
    progress = null;
    syncError = '';
    importFailure = null;

    try {
      if (await importTags(deviceId)) {
        result = await listenWhile(
          events.deviceSyncProgress,
          (payload) => {
            if (payload.deviceId === deviceId) progress = payload;
          },
          () => runMutation.mutateAsync(deviceId)
        );
      }
    } catch (error) {
      syncError = messages.failed(toErrorMessage(error));
    } finally {
      isSyncing = false;
    }
    // 同期が済まなかった時は、タグを反映した後の内容で、差分と残りの違いを調べ直す
    if (!result && (importFailure || importedCount > importedBefore)) void loadPlan(deviceId);
  }

  async function stopSync() {
    isStopping = true;
    try {
      await cancelDeviceSync();
    } catch {
      // 失敗はトースト通知済み。もう一度中止できるようにする
      isStopping = false;
    }
  }
</script>

{#snippet pathList(paths: string[], total: number)}
  <ul class="path-list">
    {#each paths as path, index (index)}
      <li>{path}</li>
    {/each}
  </ul>
  {#if total > paths.length}
    <p class="hint more-items">{messages.moreItems(total - paths.length)}</p>
  {/if}
{/snippet}

<!-- 反映・同期が済まなかった理由（差分を調べ直している間も出しておく） -->
{#snippet failures()}
  {#if importFailure}
    <div class="message-error notice" role="alert">
      <p class="m-0">{importFailure.summary}</p>
      {#if importFailure.errors.length > 0}
        <ul class="m-0 mt-2 pl-6 max-h-40 overflow-y-auto break-all">
          {#each importFailure.errors as error, i (i)}
            <li class="my-1">{error}</li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
  {#if syncError}
    <p class="message-error notice">{syncError}</p>
  {/if}
{/snippet}

<!-- デバイス側で変えられたタグ（調べている間の進捗・違う曲の一覧・調べられなかった理由） -->
{#snippet deviceTags()}
  {#if isScanning}
    <div class="scan">
      <div class="scan-status">
        <p class="hint" role="status">
          {#if isStoppingScan}
            {messages.stopping}
          {:else if tagProgress && tagProgress.total > 0}
            {tagMessages.scanningCount(tagProgress.current, tagProgress.total)}
          {:else}
            {tagMessages.scanning}
          {/if}
        </p>
        <button type="button" class="btn-link" onclick={stopScan} disabled={isStoppingScan}>
          {tagMessages.stopScan}
        </button>
      </div>
      <ProgressBar percent={tagPercent} label={tagMessages.scanning} />
    </div>
  {:else}
    {#if scan && scan.differences.length > 0}
      <DeviceTagDifferences differences={scan.differences} selectedIds={selectedTrackIds} />
    {/if}
    {#if scan && scan.unreadableCount > 0}
      <p class="hint mt-3">{tagMessages.unreadable(scan.unreadableCount)}</p>
    {/if}
    {#if scanError || scan?.cancelled}
      <div class="message-warning scan-problem">
        <span>{scanError || tagMessages.scanStopped}</span>
        <button type="button" class="btn-link" onclick={() => void scanTags(device.id)}>
          {tagMessages.scanAgain}
        </button>
      </div>
    {/if}
  {/if}
{/snippet}

<Modal
  {open}
  {onClose}
  title={messages.title(device.name)}
  dismissible={!isSyncing}
  class={hasDifferences ? 'max-w-3xl' : 'max-w-xl'}
>
  {#if result}
    <!-- 結果 -->
    <h4 class={['result-title', { cancelled: result.cancelled }]}>
      {result.cancelled ? messages.cancelled : messages.completed}
    </h4>
    {#if result.cancelled}
      <p class="hint cancelled-hint">{messages.cancelledHint}</p>
    {/if}
    <dl class="summary">
      <div class="summary-row">
        <dt>{messages.copied}</dt>
        <dd>{m.common.trackCount(result.copiedCount)}</dd>
      </div>
      <div class="summary-row">
        <dt>{messages.deleted}</dt>
        <dd>{m.common.trackCount(result.deletedCount)}</dd>
      </div>
      {#if result.renamedCount > 0}
        <div class="summary-row">
          <dt>{messages.renamed}</dt>
          <dd>{m.common.trackCount(result.renamedCount)}</dd>
        </div>
      {/if}
      {#if result.extraCopiedCount > 0 || result.extraDeletedCount > 0}
        <div class="summary-row">
          <dt>{messages.extras}</dt>
          <dd>{messages.extraCounts(result.extraCopiedCount, result.extraDeletedCount)}</dd>
        </div>
      {/if}
      {#if importedCount > 0}
        <div class="summary-row">
          <dt>{tagMessages.imported}</dt>
          <dd>{m.common.trackCount(importedCount)}</dd>
        </div>
      {/if}
      <div class="summary-row">
        <dt>{messages.playlistsWritten}</dt>
        <dd>{m.common.itemCount(result.playlistCount)}</dd>
      </div>
      {#if result.errorCount > 0}
        <div class="summary-row">
          <dt>{messages.errors}</dt>
          <dd class="text-error-light">{m.common.itemCount(result.errorCount)}</dd>
        </div>
      {/if}
    </dl>
    {#if importedRatingCount > 0}
      <p class="hint mt-2">{tagMessages.ratingNotUndoable}</p>
    {/if}
    {#if result.errors.length > 0}
      <div class="message-error notice text-left">
        <p class="font-semibold m-0 mb-2">{messages.errorDetails}</p>
        <ul class="m-0 pl-6 break-all">
          {#each result.errors as error, i (i)}
            <li class="my-1">{error}</li>
          {/each}
        </ul>
      </div>
    {/if}
  {:else if isSyncing}
    <!-- 進捗 -->
    <p class="text-center text-text-secondary mb-2" role="status">
      {#if isStopping}
        {messages.stopping}
      {:else if isImporting}
        {tagProgress
          ? tagMessages.importingCount(tagProgress.current, tagProgress.total)
          : tagMessages.importing}
      {:else if !progress}
        {messages.preparing}
      {:else if isFinishing}
        {messages.finishing}
      {:else if progress.converting}
        {messages.converting(progress.current + 1, progress.total)}
      {:else}
        {messages.copying(progress.current + 1, progress.total)}
      {/if}
    </p>
    <ProgressBar {percent} label={messages.title(device.name)} size="large" />
    <div class="mt-2 flex flex-col items-center gap-1">
      <p class="text-center text-primary font-semibold m-0">{percent}%</p>
      {#if progress && progress.bytesTotal > 0}
        <p class="hint text-center">
          {formatFileSize(progress.bytesDone)} / {formatFileSize(progress.bytesTotal)}
        </p>
      {/if}
      {#if progress?.currentFile}
        <p class="text-center text-text-dimmed text-xs m-0 max-w-full truncate">
          {progress.currentFile}
        </p>
      {/if}
    </div>
  {:else if plan}
    <!-- 同期の前の確認（変えられた曲の一覧がある時は、一覧が見えるように、2列に詰める） -->
    <dl class={['summary', { compact: hasDifferences }]}>
      <div class="summary-row">
        <dt>{messages.copy}</dt>
        <dd>{messages.countAndSize(plan.copyCount, formatFileSize(plan.copyBytes))}</dd>
      </div>
      <div class="summary-row">
        <dt>{messages.delete}</dt>
        <dd>{messages.countAndSize(plan.deleteCount, formatFileSize(plan.deleteBytes))}</dd>
      </div>
      {#if plan.renameCount > 0}
        <div class="summary-row">
          <dt>{messages.rename}</dt>
          <dd>{m.common.trackCount(plan.renameCount)}</dd>
        </div>
      {/if}
      <!-- 曲に添える歌詞ファイル・フォルダの画像（ADR-112。コピー・削除がある時だけ） -->
      {#if plan.extraCopyCount > 0 || plan.extraDeleteCount > 0}
        <div class="summary-row">
          <dt>{messages.extras}</dt>
          <dd>{messages.extraCounts(plan.extraCopyCount, plan.extraDeleteCount)}</dd>
        </div>
      {/if}
      <div class="summary-row">
        <dt>{messages.unchanged}</dt>
        <dd>{m.common.trackCount(plan.unchangedCount)}</dd>
      </div>
      <div class="summary-row">
        <dt>{messages.playlists}</dt>
        <dd>{m.common.itemCount(plan.playlistCount)}</dd>
      </div>
      <div class="summary-row">
        <dt>{messages.freeSpace}</dt>
        <dd>{formatFileSize(plan.freeBytes)}</dd>
      </div>
    </dl>
    <!-- 変換してコピーする曲（ADR-118） -->
    {#if plan.transcodeCount > 0}
      <p class="hint mt-2">{messages.transcodeCount(plan.transcodeCount)}</p>
    {/if}
    <!-- コピー・削除・名前を変える曲の、デバイス上の場所（開くと出す。ADR-113） -->
    {#if plan.copyCount + plan.deleteCount + plan.renameCount > 0}
      <details class="plan-details">
        <summary>{messages.showDetails}</summary>
        {#if plan.deleteCount > 0}
          <h5 class="list-title">{messages.delete}</h5>
          {@render pathList(plan.deletePaths, plan.deleteCount)}
        {/if}
        {#if plan.renameCount > 0}
          <h5 class="list-title">{messages.rename}</h5>
          {@render pathList(
            plan.renames.map((rename) => `${rename.from} → ${rename.to}`),
            plan.renameCount
          )}
        {/if}
        {#if plan.copyCount > 0}
          <h5 class="list-title">{messages.copy}</h5>
          {@render pathList(plan.copyPaths, plan.copyCount)}
        {/if}
      </details>
    {/if}
    {#if isDeviceUpToDate(plan) && scan?.differences.length === 0}
      <p class="hint notice">{messages.upToDate}</p>
    {/if}
    {#if plan.missingSourceCount > 0}
      <p class="message-warning notice">{messages.missingSources(plan.missingSourceCount)}</p>
    {/if}
    {#if !plan.hasEnoughSpace}
      <p class="message-error notice">
        {messages.notEnoughSpace(formatFileSize(missingSpaceBytes(plan)))}
      </p>
    {/if}
    {@render failures()}
    {@render deviceTags()}
  {:else}
    {#if planError}
      <p class="message-error plan-error">{planError}</p>
    {:else}
      <p class="text-center text-text-secondary m-0" role="status">{messages.planning}</p>
    {/if}
    {@render failures()}
  {/if}

  {#snippet footer()}
    {#if result}
      <!-- 同期の後に、そのままドライブを取り出せる（macOS。ADR-113） -->
      {#if device.ejectable && !result.cancelled}
        <button
          type="button"
          class="btn-secondary"
          onclick={ejectAndClose}
          disabled={ejectMutation.isPending}
        >
          {m.devices.eject}
        </button>
      {/if}
      <button type="button" class="btn-success" onclick={onClose} data-autofocus>
        {m.common.close}
      </button>
    {:else if isSyncing}
      <button type="button" class="btn-secondary" onclick={stopSync} disabled={isStopping}>
        {isStopping ? messages.stopping : messages.stop}
      </button>
    {:else}
      <button type="button" class="btn-secondary" onclick={onClose}>{m.common.cancel}</button>
      <button
        type="button"
        class="btn-primary"
        onclick={startSync}
        disabled={!plan || !plan.hasEnoughSpace || isScanning}
        data-autofocus
      >
        {selectedTrackIds.size > 0 && !isScanning ? tagMessages.start : messages.start}
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  @reference "../../app.css";

  .result-title {
    @apply text-xl font-semibold text-secondary text-center m-0 mb-4;
  }

  .result-title.cancelled {
    @apply text-text-primary;
  }

  /* 補足の文（`.hint`。app.css）の余白 */
  .cancelled-hint {
    @apply text-center mb-4;
  }

  .notice {
    @apply m-0 mt-4;
  }

  .plan-error {
    @apply m-0;
  }

  .summary {
    @apply flex flex-col gap-2 m-0;
  }

  .summary.compact {
    @apply grid grid-cols-2;
  }

  .summary-row {
    @apply flex justify-between py-2.5 px-4 bg-base-400 rounded-md;
  }

  .summary-row dt {
    @apply text-text-secondary;
  }

  .summary-row dd {
    @apply m-0 font-semibold text-text-primary;
  }

  .message-warning {
    @apply p-3 bg-warning/20 text-warning rounded-md text-sm;
  }

  /* デバイス側のタグの確認 */
  .scan {
    @apply mt-4;
  }

  .scan-status {
    @apply flex items-center justify-between gap-3 mb-2;
  }

  .scan-problem {
    @apply flex items-center justify-between gap-3 mt-4;
  }

  .btn-link {
    @apply flex-shrink-0 text-sm text-text-secondary underline underline-offset-2 cursor-pointer;
  }

  .btn-link:disabled {
    @apply opacity-50 cursor-default;
  }

  .plan-details {
    @apply mt-4 text-sm;
  }

  .plan-details summary {
    @apply cursor-pointer text-text-secondary;
  }

  .list-title {
    @apply text-xs font-semibold text-text-secondary m-0 mt-3 mb-1;
  }

  .path-list {
    @apply list-none m-0 p-0 max-h-40 overflow-y-auto border border-border rounded-md divide-y divide-border;
  }

  .path-list li {
    @apply px-3 py-1 text-xs font-mono text-text-primary break-all;
  }

  .more-items {
    @apply mt-1;
  }
</style>
