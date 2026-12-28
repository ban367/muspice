<!--
  転送先デバイスのページ: 見出し（接続の状態・同期のボタン）と、「同期」「設定」の2つのタブ（ADR-196）。
  名前の変更・取り出し・登録の解除は、サイドバーの右クリックのメニュー（`DeviceContextMenu`）に置く（ADR-137）。
-->
<script lang="ts">
  import { page } from '$app/state';
  import { useQueryClient } from '@tanstack/svelte-query';
  import { useSyncDevicesQuery } from '#lib/queries/devices.js';
  import { deviceSync } from '#lib/stores/deviceSync.svelte.js';
  import { showWarning } from '#lib/stores/error.svelte.js';
  import type { SyncDevice } from '#lib/types/models.js';
  import DeviceSettings from '#lib/components/DeviceSettings.svelte';
  import DeviceSyncPanel from '#lib/components/DeviceSyncPanel.svelte';
  import { hasSyncSource } from '#lib/utils/devices.js';
  import { formatDateTime, formatFileSize } from '#lib/utils/format.js';
  import { QueryState, Icon, TabPanel, Tabs } from '#lib/components/ui/index.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  type DeviceTab = 'sync' | 'settings';

  // URLからデバイスIDを取得
  const deviceId = $derived(page.params.id);

  const queryClient = useQueryClient();
  // デバイスの抜き差しを反映するため、開いている間は一定の間隔で読み直す
  const devicesQuery = useSyncDevicesQuery({ poll: true });
  const device = $derived(devicesQuery.data?.find((d: SyncDevice) => d.id === deviceId) ?? null);
  const hasSource = $derived(device !== null && hasSyncSource(device));
  const isSyncing = $derived(device !== null && deviceSync.isSyncingDevice(device.id));

  /** 同期のボタンが押せない理由を書いた要素（読み上げで、ボタンに結び付ける） */
  const syncBlockedReasonId = $derived(
    isSyncing
      ? undefined
      : !device?.connected
        ? 'device-disconnected-hint'
        : !hasSource
          ? 'device-source-hint'
          : undefined
  );

  let activeTab = $state<DeviceTab>('sync');
  const tabs = $derived<{ value: DeviceTab; label: string }[]>([
    { value: 'sync', label: m.devices.tabs.sync },
    { value: 'settings', label: m.devices.tabs.settings }
  ]);

  // 配置の書式（入力中の値。「設定」タブの「書式を適用」で保存する）
  let draftTemplate = $state('');
  const isTemplateChanged = $derived(
    device !== null && draftTemplate.trim() !== device.pathTemplate
  );

  // 別のデバイスを開いたら、書式の入力をそのデバイスの書式に戻し、開くタブを決める
  // （まだ同期していないデバイスは、同期する内容を選ぶことから始めるため、「設定」）
  let openedDeviceId: string | null = null;
  $effect(() => {
    if (!device || device.id === openedDeviceId) return;
    openedDeviceId = device.id;
    draftTemplate = device.pathTemplate;
    activeTab =
      device.lastSyncedAt !== null || deviceSync.deviceId === device.id ? 'sync' : 'settings';
  });

  /**
   * 書式を書き換えたまま適用していないかを確かめる（適用していなければ、知らせて「設定」タブを開く。
   * 入力した書式でなく、保存済みの書式で同期してしまうため）
   */
  function ensureLayoutApplied(): boolean {
    if (!isTemplateChanged) return true;
    showWarning(m.devices.layoutNotApplied);
    activeTab = 'settings';
    return false;
  }

  /** 「同期」タブを開いて、差分を調べる（同期している間は、開くだけ） */
  function openSync(current: SyncDevice) {
    if (!deviceSync.isSyncing && !ensureLayoutApplied()) return;
    activeTab = 'sync';
    void deviceSync.check(current.id);
  }

  function startSync(current: SyncDevice) {
    if (ensureLayoutApplied()) void deviceSync.start(queryClient, current);
  }
</script>

<div class="device-page">
  <!-- 取得に失敗した時は、「見つかりません」ではなく、失敗を出す（数秒おきの取り直しの失敗で、前の内容が
       ある時は、そのまま出す） -->
  <QueryState loading={devicesQuery.isPending} error={device ? null : devicesQuery.error}>
    {#if !device}
      <div class="centered">
        <h2>{m.devices.notFound}</h2>
        <p>{m.devices.notFoundHint}</p>
      </div>
    {:else}
      <div class="device-header">
        <div class="device-info">
          <div class={['device-icon', { connected: device.connected }]}>
            <Icon name="device" class="w-8 h-8" strokeWidth={1.5} />
          </div>
          <div class="device-details">
            <h1 class="device-name">{device.name}</h1>
            <p class="device-meta">
              <span class={['connection', { connected: device.connected }]}>
                {device.connected ? m.devices.connected : m.devices.disconnected}
              </span>
              {#if device.freeBytes !== null && device.totalBytes !== null}
                <span>
                  {m.devices.freeSpace(
                    formatFileSize(device.freeBytes),
                    formatFileSize(device.totalBytes)
                  )}
                </span>
              {/if}
              <span>
                {device.lastSyncedAt
                  ? m.devices.lastSynced(formatDateTime(device.lastSyncedAt))
                  : m.devices.neverSynced}
              </span>
            </p>
          </div>
        </div>
        <div class="device-actions">
          <button
            type="button"
            class="btn-sync"
            onclick={() => openSync(device)}
            disabled={!isSyncing && (!device.connected || !hasSource)}
            aria-describedby={syncBlockedReasonId}
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              class="w-5 h-5"
              fill="none"
              viewBox="0 0 24 24"
              stroke="currentColor"
              stroke-width="2"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M4 4v5h5M20 20v-5h-5M5.5 15a7 7 0 0011.9 2.5L20 15M4 9l2.6-2.5A7 7 0 0118.5 9"
              />
            </svg>
            {isSyncing ? m.devices.syncing : m.devices.sync}
          </button>
        </div>
      </div>

      {#if !device.connected}
        <p id="device-disconnected-hint" class="message-info disconnected-hint">
          {m.devices.disconnectedHint}
        </p>
      {/if}

      <Tabs bind:value={activeTab} {tabs} class="flex-1 min-h-0 flex flex-col">
        <TabPanel value="sync" class="flex-1 min-h-0">
          <DeviceSyncPanel
            {device}
            onCheck={() => openSync(device)}
            onStart={() => startSync(device)}
          />
        </TabPanel>
        <TabPanel value="settings" class="flex-1 min-h-0">
          <div class="settings-section">
            <DeviceSettings {device} bind:template={draftTemplate} {isTemplateChanged} />
          </div>
        </TabPanel>
      </Tabs>
    {/if}
  </QueryState>
</div>

<style>
  @reference "../../../../app.css";

  .device-page {
    @apply h-full flex flex-col;
  }

  .centered {
    @apply flex-1 flex flex-col items-center justify-center text-text-muted text-center p-8;
  }

  .centered h2 {
    @apply m-0 mb-2 text-2xl text-text-secondary;
  }

  .centered p {
    @apply m-0 text-text-dimmed;
  }

  .device-header {
    @apply flex flex-wrap items-center justify-between gap-4 px-6 py-4 rounded-lg mb-4;
    background: linear-gradient(135deg, var(--color-base-200) 0%, var(--color-base-300) 100%);
  }

  .device-info {
    @apply flex items-center gap-4 min-w-0;
  }

  .device-icon {
    @apply w-14 h-14 shrink-0 flex items-center justify-center rounded-lg bg-base-400 text-text-muted;
  }

  .device-icon.connected {
    @apply bg-primary/20 text-primary;
  }

  .device-details {
    @apply flex flex-col gap-1 min-w-0;
  }

  .device-name {
    @apply m-0 text-2xl font-bold text-text-primary truncate;
  }

  .device-meta {
    @apply m-0 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-text-muted;
  }

  /* 接続の状態 */
  .connection {
    @apply inline-flex items-center gap-1.5;
  }

  .connection::before {
    content: '';
    @apply w-2 h-2 rounded-full bg-text-dimmed;
  }

  .connection.connected {
    @apply text-success;
  }

  .connection.connected::before {
    @apply bg-success;
  }

  .device-actions {
    @apply flex flex-wrap items-center gap-2;
  }

  .btn-sync {
    @apply flex items-center gap-2 px-6 py-3 bg-success text-white border-none rounded-full text-sm font-semibold cursor-pointer transition-all;
  }

  .btn-sync:hover:not(:disabled) {
    @apply bg-success/80;
  }

  .btn-sync:disabled {
    @apply opacity-50 cursor-not-allowed;
  }

  /* 見出しと同じく、ページの幅いっぱいに使う（ほかのメインウィンドウの画面と同じ。ADR-137）。
     右は、重ねて出るスクロールバーが中身（一覧の枠・ボタン）にかからないよう、その幅の分も空ける（ADR-138） */
  .settings-section {
    @apply h-full overflow-y-auto pl-2 pr-5 pb-4;
    scrollbar-gutter: stable;
  }

  .disconnected-hint {
    @apply m-0 mb-4;
  }
</style>
