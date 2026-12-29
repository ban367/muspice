<!--
  @component DeviceSyncPanel
  デバイスのページの「同期」タブ（ADR-196）。同期の前の確認・進捗・結果を、順に表示する。

  状態と処理は`#lib/stores/deviceSync.svelte`が持つ（ページを離れても、同期が続くため）。差分は、
  見出しの「同期」ボタンを押した時に調べる（タブを開いただけでは、デバイスを読まない）。差分の後に、
  デバイス側で変えられたタグも調べて一覧に出し、チェックした曲のタグを、同期の前にMacの曲へ反映する
  （ADR-195）。
-->
<script lang="ts">
  import { useEjectSyncDeviceMutation } from '#lib/queries/devices.js';
  import { deviceSync } from '#lib/stores/deviceSync.svelte.js';
  import { showSuccess } from '#lib/stores/error.svelte.js';
  import type { SyncDevice } from '#lib/types/models.js';
  import DeviceTagDifferences from './DeviceTagDifferences.svelte';
  import { ProgressBar } from '#lib/components/ui/index.js';
  import { hasSyncSource, isDeviceUpToDate, missingSpaceBytes } from '#lib/utils/devices.js';
  import { formatFileSize } from '#lib/utils/format.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    device: SyncDevice;
    /** 差分を調べ直す操作があったときに呼ばれる */
    onCheck: () => void;
    /** 同期を始める操作があったときに呼ばれる */
    onStart: () => void;
  }

  let { device, onCheck, onStart }: Props = $props();

  const ejectMutation = useEjectSyncDeviceMutation();

  const messages = $derived(m.devices.syncView);
  const tagMessages = $derived(m.devices.tagDifferences);

  const deviceId = $derived(device.id);
  /** 確認・同期しているのが、このデバイスか（ほかのデバイスの内容は出さない） */
  const isCurrent = $derived(deviceSync.deviceId === deviceId);
  const plan = $derived(deviceSync.plan);
  const progress = $derived(deviceSync.progress);
  const result = $derived(deviceSync.result);
  const scan = $derived(deviceSync.scan);
  /** このまま同期すると、デバイス側の変更がなくなる曲の数（チェックしていない曲のうち） */
  const lostCount = $derived(
    (scan?.differences ?? []).filter(
      (item) => item.lostBySync && !deviceSync.selectedTrackIds.has(item.trackId)
    ).length
  );
  // コピーが済んだ後（プレイリストの書き出し・管理ファイルの保存）
  const isFinishing = $derived(progress !== null && progress.current >= progress.total);

  // 結果は、見た後にページを離れたら片付ける（次に開いた時に、前の同期の結果を出さない）
  $effect(() => {
    const id = deviceId;
    return () => {
      if (deviceSync.result) deviceSync.discard(id);
    };
  });

  async function eject() {
    const { id, name } = device;
    try {
      await ejectMutation.mutateAsync(id);
      showSuccess(m.devices.ejected(name));
    } catch {
      // トーストで知らせ済み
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
    <p class="hint mt-1">{messages.moreItems(total - paths.length)}</p>
  {/if}
{/snippet}

{#snippet summaryRow(label: string, text: string, isError = false)}
  <div class="summary-row">
    <dt>{label}</dt>
    <dd class={{ 'text-error-light': isError }}>{text}</dd>
  </div>
{/snippet}

<!-- 反映・同期が済まなかった理由（差分を調べ直している間も出しておく） -->
{#snippet failures()}
  {#if deviceSync.importFailure}
    <div class="message-error" role="alert">
      <p class="m-0">{deviceSync.importFailure.summary}</p>
      {#if deviceSync.importFailure.errors.length > 0}
        <ul class="error-list">
          {#each deviceSync.importFailure.errors as error, i (i)}
            <li>{error}</li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
  {#if deviceSync.syncError}
    <p class="message-error m-0" role="alert">{deviceSync.syncError}</p>
  {/if}
{/snippet}

<!-- デバイス側で変えられたタグ（調べている間の進捗・違う曲の一覧・調べられなかった理由） -->
{#snippet deviceTags()}
  {#if deviceSync.isScanning}
    <div>
      <div class="flex items-center justify-between gap-3 mb-2">
        <p class="hint" role="status">
          {#if deviceSync.isStoppingScan}
            {messages.stopping}
          {:else if deviceSync.tagProgress && deviceSync.tagProgress.total > 0}
            {tagMessages.scanningCount(
              deviceSync.tagProgress.current,
              deviceSync.tagProgress.total
            )}
          {:else}
            {tagMessages.scanning}
          {/if}
        </p>
        <button
          type="button"
          class="btn-link"
          onclick={() => void deviceSync.stopScan()}
          disabled={deviceSync.isStoppingScan}
        >
          {tagMessages.stopScan}
        </button>
      </div>
      <ProgressBar percent={deviceSync.tagPercent} label={tagMessages.scanning} />
    </div>
  {:else}
    {#if deviceSync.scanError || scan?.cancelled}
      <div class="message-warning problem">
        <span>{deviceSync.scanError || tagMessages.scanStopped}</span>
        <button type="button" class="btn-link" onclick={() => void deviceSync.scanAgain()}>
          {tagMessages.scanAgain}
        </button>
      </div>
    {/if}
    {#if scan && scan.unreadableCount > 0}
      <p class="hint">{tagMessages.unreadable(scan.unreadableCount)}</p>
    {/if}
    {#if scan && scan.differences.length > 0}
      <DeviceTagDifferences
        differences={scan.differences}
        selectedIds={deviceSync.selectedTrackIds}
      />
    {/if}
  {/if}
{/snippet}

<div class="sync-panel">
  <div class="sync-body">
    {#if !isCurrent}
      <!-- 差分を調べる前 -->
      <p class="empty">
        {#if deviceSync.isSyncing}
          {messages.otherDevice}
        {:else if !hasSyncSource(device)}
          {messages.noSource}
        {:else}
          {messages.idle}
        {/if}
      </p>
    {:else if deviceSync.isSyncing}
      <!-- 進捗 -->
      <div class="sync-progress">
        <p class="m-0 text-text-secondary" role="status">
          {#if deviceSync.isStopping}
            {messages.stopping}
          {:else if deviceSync.isImporting}
            {deviceSync.tagProgress
              ? tagMessages.importingCount(
                  deviceSync.tagProgress.current,
                  deviceSync.tagProgress.total
                )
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
        <ProgressBar
          percent={deviceSync.percent}
          label={messages.title(device.name)}
          size="large"
        />
        <p class="m-0 text-primary font-semibold">{deviceSync.percent}%</p>
        {#if progress && progress.bytesTotal > 0}
          <p class="hint">
            {formatFileSize(progress.bytesDone)} / {formatFileSize(progress.bytesTotal)}
          </p>
        {/if}
        {#if progress?.currentFile}
          <p class="m-0 max-w-full truncate text-xs text-text-dimmed">{progress.currentFile}</p>
        {/if}
      </div>
    {:else if result}
      <!-- 結果 -->
      <div>
        <h2 class={['result-title', { cancelled: result.cancelled }]}>
          {result.cancelled ? messages.cancelled : messages.completed}
        </h2>
        {#if result.cancelled}
          <p class="hint mt-1">{messages.cancelledHint}</p>
        {/if}
      </div>
      <dl class="summary">
        {@render summaryRow(messages.copied, m.common.trackCount(result.copiedCount))}
        {@render summaryRow(messages.deleted, m.common.trackCount(result.deletedCount))}
        {#if result.renamedCount > 0}
          {@render summaryRow(messages.renamed, m.common.trackCount(result.renamedCount))}
        {/if}
        {#if result.extraCopiedCount > 0 || result.extraDeletedCount > 0}
          {@render summaryRow(
            messages.extras,
            messages.extraCounts(result.extraCopiedCount, result.extraDeletedCount)
          )}
        {/if}
        {#if deviceSync.importedCount > 0}
          {@render summaryRow(tagMessages.imported, m.common.trackCount(deviceSync.importedCount))}
        {/if}
        {@render summaryRow(messages.playlistsWritten, m.common.itemCount(result.playlistCount))}
        {#if result.errorCount > 0}
          {@render summaryRow(messages.errors, m.common.itemCount(result.errorCount), true)}
        {/if}
      </dl>
      {#if deviceSync.importedRatingCount > 0}
        <p class="hint">{tagMessages.ratingNotUndoable}</p>
      {/if}
      {#if result.errors.length > 0}
        <div class="message-error">
          <p class="font-semibold m-0">{messages.errorDetails}</p>
          <ul class="error-list">
            {#each result.errors as error, i (i)}
              <li>{error}</li>
            {/each}
          </ul>
        </div>
      {/if}
    {:else if plan}
      <!-- 同期の前の確認 -->
      {#if deviceSync.isOutdated}
        <div class="message-warning problem" role="status">
          <span>{messages.outdated}</span>
          <button type="button" class="btn-link" onclick={onCheck} disabled={!device.connected}>
            {messages.checkAgain}
          </button>
        </div>
      {/if}
      <dl class="summary">
        {@render summaryRow(
          messages.copy,
          messages.countAndSize(plan.copyCount, formatFileSize(plan.copyBytes))
        )}
        {@render summaryRow(
          messages.delete,
          messages.countAndSize(plan.deleteCount, formatFileSize(plan.deleteBytes))
        )}
        {#if plan.renameCount > 0}
          {@render summaryRow(messages.rename, m.common.trackCount(plan.renameCount))}
        {/if}
        <!-- 曲に添える歌詞ファイル・フォルダの画像（ADR-112。コピー・削除がある時だけ） -->
        {#if plan.extraCopyCount > 0 || plan.extraDeleteCount > 0}
          {@render summaryRow(
            messages.extras,
            messages.extraCounts(plan.extraCopyCount, plan.extraDeleteCount)
          )}
        {/if}
        {@render summaryRow(messages.unchanged, m.common.trackCount(plan.unchangedCount))}
        {@render summaryRow(messages.playlists, m.common.itemCount(plan.playlistCount))}
        {@render summaryRow(messages.freeSpace, formatFileSize(plan.freeBytes))}
      </dl>
      <!-- 変換してコピーする曲（ADR-118） -->
      {#if plan.transcodeCount > 0}
        <p class="hint">{messages.transcodeCount(plan.transcodeCount)}</p>
      {/if}
      <!-- コピー・削除・名前を変える曲の、デバイス上の場所（開くと出す。ADR-113） -->
      {#if plan.copyCount + plan.deleteCount + plan.renameCount > 0}
        <details class="text-sm">
          <summary class="cursor-pointer text-text-secondary">{messages.showDetails}</summary>
          {#if plan.deleteCount > 0}
            <h3 class="list-title">{messages.delete}</h3>
            {@render pathList(plan.deletePaths, plan.deleteCount)}
          {/if}
          {#if plan.renameCount > 0}
            <h3 class="list-title">{messages.rename}</h3>
            {@render pathList(
              plan.renames.map((rename) => `${rename.from} → ${rename.to}`),
              plan.renameCount
            )}
          {/if}
          {#if plan.copyCount > 0}
            <h3 class="list-title">{messages.copy}</h3>
            {@render pathList(plan.copyPaths, plan.copyCount)}
          {/if}
        </details>
      {/if}
      {#if !deviceSync.isOutdated && isDeviceUpToDate(plan) && scan?.differences.length === 0}
        <p class="hint">{messages.upToDate}</p>
      {/if}
      {#if plan.missingSourceCount > 0}
        <p class="message-warning m-0">{messages.missingSources(plan.missingSourceCount)}</p>
      {/if}
      {#if !plan.hasEnoughSpace}
        <p class="message-error m-0">
          {messages.notEnoughSpace(formatFileSize(missingSpaceBytes(plan)))}
        </p>
      {/if}
      {@render failures()}
      {@render deviceTags()}
    {:else}
      {#if deviceSync.planError}
        <p class="message-error m-0" role="alert">{deviceSync.planError}</p>
      {:else}
        <p class="empty" role="status">{messages.planning}</p>
      {/if}
      {@render failures()}
    {/if}
  </div>

  {#if isCurrent}
    {#if deviceSync.isSyncing}
      <div class="sync-actions">
        <button
          type="button"
          class="btn-secondary"
          onclick={() => void deviceSync.stop()}
          disabled={deviceSync.isStopping}
        >
          {deviceSync.isStopping ? messages.stopping : messages.stop}
        </button>
      </div>
    {:else if result}
      <!-- 同期の後に、そのままドライブを取り出せる（macOS。ADR-113） -->
      {#if device.ejectable && !result.cancelled}
        <div class="sync-actions">
          <button
            type="button"
            class="btn-secondary"
            onclick={eject}
            disabled={ejectMutation.isPending}
          >
            {m.devices.eject}
          </button>
        </div>
      {/if}
    {:else if plan}
      <div class="sync-actions">
        {#if lostCount > 0}
          <p class="lost-warning">{tagMessages.lostCount(lostCount)}</p>
        {/if}
        <button
          type="button"
          class="btn-primary"
          onclick={onStart}
          disabled={!device.connected || !deviceSync.canStart}
        >
          {deviceSync.selectedTrackIds.size > 0 && !deviceSync.isScanning
            ? tagMessages.start
            : messages.start}
        </button>
      </div>
    {/if}
  {/if}
</div>

<style>
  @reference "../../app.css";

  .sync-panel {
    @apply h-full flex flex-col;
  }

  /* 変えられた曲の一覧が、残りの高さを使う。高さが足りない時は、一覧を最小の高さで止め、全体をスクロールする。
     右は、重ねて出るスクロールバーが中身にかからないよう、その幅の分も空ける（ADR-138） */
  .sync-body {
    @apply flex-1 min-h-0 flex flex-col gap-4 overflow-y-auto pl-2 pr-5 pb-4;
    scrollbar-gutter: stable;
  }

  .sync-body > :global(*) {
    @apply shrink-0;
  }

  .sync-actions {
    @apply shrink-0 flex items-center justify-end gap-4 pl-2 pr-5 py-3 border-t border-border;
  }

  .sync-actions > button {
    @apply shrink-0;
  }

  .lost-warning {
    @apply flex-1 m-0 text-sm text-warning;
  }

  .empty {
    @apply m-0 py-12 text-center text-sm text-text-muted;
  }

  .sync-progress {
    @apply w-full max-w-xl mx-auto py-8 flex flex-col items-center gap-2 text-center;
  }

  .result-title {
    @apply m-0 text-xl font-semibold text-secondary;
  }

  .result-title.cancelled {
    @apply text-text-primary;
  }

  .summary {
    @apply m-0 grid gap-2;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
  }

  .summary-row {
    @apply flex flex-col gap-0.5 py-2 px-3 bg-base-200 rounded-md text-sm;
  }

  .summary-row dt {
    @apply text-xs text-text-muted;
  }

  .summary-row dd {
    @apply m-0 font-semibold;
  }

  .problem {
    @apply flex items-center justify-between gap-3;
  }

  .btn-link {
    @apply shrink-0 text-sm text-text-secondary underline underline-offset-2 cursor-pointer;
  }

  .btn-link:disabled {
    @apply opacity-50 cursor-default;
  }

  .error-list {
    @apply m-0 mt-2 pl-6 flex flex-col gap-1 break-all;
  }

  .list-title {
    @apply text-xs font-semibold text-text-secondary m-0 mt-3 mb-1;
  }

  .path-list {
    @apply list-none m-0 p-0 max-h-60 overflow-y-auto border border-border rounded-md divide-y divide-border;
  }

  .path-list li {
    @apply px-3 py-1 text-xs font-mono text-text-primary break-all;
  }
</style>
