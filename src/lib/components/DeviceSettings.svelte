<!--
  @component DeviceSettings
  デバイスのページの「設定」タブ（ADR-196）。同期する内容・書き出し方と変換・配置（転送先のフォルダと書式）。

  変更はすぐに保存する（配置の書式だけは、「書式を適用」で保存する）。変えると、調べてあった差分は
  古くなる。同期している間は、変えられない（Rust側も断る）。
-->
<script lang="ts">
  import {
    useRelinkSyncDeviceMutation,
    useSyncSelectionSummaryQuery,
    useUpdateSyncDeviceMutation
  } from '#lib/queries/devices.js';
  import { usePlaylistsQuery } from '#lib/queries/playlists.js';
  import { useSmartPlaylistsQuery } from '#lib/queries/smartPlaylists.js';
  import { useConvertFormatsQuery } from '#lib/queries/convert.js';
  import { deviceSync } from '#lib/stores/deviceSync.svelte.js';
  import { showSuccess } from '#lib/stores/error.svelte.js';
  import { playlistSidebar } from '#lib/stores/playlistSidebar.svelte.js';
  import type {
    PlaylistFormat,
    SyncDevice,
    SyncDeviceConfig,
    TranscodeMode
  } from '#lib/types/models.js';
  import { AAC_BITRATES_KBPS, DEFAULT_DEVICE_TEMPLATE, DEVICE_MUSIC_DIR } from '#lib/bindings.js';
  import MusicFolderTemplateSetting from './MusicFolderTemplateSetting.svelte';
  import { deviceConfigOf, hasSyncSource } from '#lib/utils/devices.js';
  import { formatFileSize } from '#lib/utils/format.js';
  import { sortPlaylistItems } from '#lib/utils/playlistTree.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    device: SyncDevice;
    /** 配置の書式（入力中の値。「書式を適用」で保存する） */
    template: string;
    /** 入力中の書式が、保存済みの書式と違うか */
    isTemplateChanged: boolean;
  }

  let { device, template = $bindable(), isTemplateChanged }: Props = $props();

  const playlistsQuery = usePlaylistsQuery();
  const smartPlaylistsQuery = useSmartPlaylistsQuery();
  const updateMutation = useUpdateSyncDeviceMutation();
  const relinkMutation = useRelinkSyncDeviceMutation();
  // 同期する内容の曲数とサイズ（ライブラリの記録から求める見通し。ADR-113）
  const selectionQuery = useSyncSelectionSummaryQuery(() => device.id);
  // 転送する時の変換は、変換できる環境（macOS）でだけ出す（ADR-118）
  const convertFormatsQuery = useConvertFormatsQuery();
  const canTranscode = $derived((convertFormatsQuery.data?.length ?? 0) > 0);
  const transcodeModes: TranscodeMode[] = ['off', 'lossless', 'aboveBitrate'];
  const playlistFormats: PlaylistFormat[] = ['m3u8', 'm3u'];
  const playlists = $derived(playlistsQuery.data ?? []);
  // オートプレイリストは、サイドバーと同じ並び順で、プレイリストの前に出す（ADR-127）
  const smartPlaylists = $derived(
    sortPlaylistItems(smartPlaylistsQuery.data ?? [], playlistSidebar.smartSort)
  );
  const isSyncing = $derived(deviceSync.isSyncingDevice(device.id));

  /** 設定の一部を変えて保存する */
  function updateConfig(patch: Partial<SyncDeviceConfig>, onSuccess?: () => void) {
    deviceSync.markOutdated(device.id);
    updateMutation.mutate(
      { deviceId: device.id, config: deviceConfigOf(device, patch) },
      { onSuccess }
    );
  }

  function applyTemplate() {
    updateConfig({ pathTemplate: template.trim() }, () => showSuccess(m.devices.layoutApplied));
  }

  function togglePlaylist(playlistId: string, selected: boolean) {
    const others = device.playlistIds.filter((id) => id !== playlistId);
    updateConfig({ playlistIds: selected ? [...others, playlistId] : others });
  }

  function toggleSmartPlaylist(smartPlaylistId: string, selected: boolean) {
    const others = device.smartPlaylistIds.filter((id) => id !== smartPlaylistId);
    updateConfig({ smartPlaylistIds: selected ? [...others, smartPlaylistId] : others });
  }

  /** 転送先のフォルダを選び直す（マウント先が変わった場合など。ダイアログはRust側が開く） */
  async function handleRelink() {
    const { id } = device;
    try {
      const relinked = await relinkMutation.mutateAsync(id);
      // 選ばずに閉じた場合は、何もしない
      if (!relinked) return;
      deviceSync.markOutdated(id);
      showSuccess(m.devices.relinked);
    } catch {
      // 失敗はミューテーション内でトースト通知済み
    }
  }
</script>

{#if isSyncing}
  <p class="message-info m-0 mb-4">{m.devices.settingsLocked}</p>
{/if}

<!-- 同期している間は、中の入力欄とボタンを、まとめて使えなくする -->
<fieldset class="settings" disabled={isSyncing} aria-label={m.devices.tabs.settings}>
  <h2 id="device-source-title" class="source-title">{m.devices.sourceTitle}</h2>
  <!-- 選んだ内容の曲数とサイズ（コピー済みの曲・歌詞と画像を含めない、ライブラリでの合計） -->
  <p id="device-source-hint" class="hint source-hint">
    {#if !hasSyncSource(device)}
      <!-- 同期のボタンが押せない理由（ホバーの`title`だけにしない） -->
      <span class="text-warning">{m.devices.noSource}</span>
    {:else if selectionQuery.data}
      {m.devices.selectionSummary(
        selectionQuery.data.trackCount,
        formatFileSize(selectionQuery.data.totalBytes)
      )}
      {#if device.totalBytes !== null && selectionQuery.data.totalBytes > device.totalBytes}
        <span class="text-warning">
          · {m.devices.selectionTooLarge(formatFileSize(device.totalBytes))}
        </span>
      {/if}
    {:else}
      &nbsp;
    {/if}
  </p>

  <!-- 全曲か、選んだプレイリストかのどちらか一方で同期する（ADR-135） -->
  <div class="source-choice" role="radiogroup" aria-labelledby="device-source-title">
    <label class="option source-option">
      <input
        type="radio"
        name="device-source"
        class="option-checkbox mt-0.5"
        checked={device.syncAll}
        onchange={() => updateConfig({ syncAll: true })}
      />
      <span>
        <span class="block">{m.devices.syncAll}</span>
        <span class="hint block font-normal">{m.devices.syncAllHint}</span>
      </span>
    </label>
    <label class="option source-option">
      <input
        type="radio"
        name="device-source"
        class="option-checkbox mt-0.5"
        checked={!device.syncAll}
        onchange={() => updateConfig({ syncAll: false })}
      />
      {m.devices.syncPlaylists}
    </label>
  </div>

  <!-- 選ぶプレイリストは、「選んだプレイリスト」の時だけ出す -->
  {#if device.syncAll}
    <!-- 全曲の時は、すべてのプレイリストを書き出すため、選ぶものはない -->
  {:else if playlistsQuery.isPending || smartPlaylistsQuery.isPending}
    <p class="hint playlist-choice">{m.common.loading}</p>
  {:else if playlists.length === 0 && smartPlaylists.length === 0}
    <p class="hint playlist-choice">{m.devices.noPlaylists}</p>
  {:else}
    <ul class="playlist-list playlist-choice" aria-label={m.devices.syncPlaylists}>
      {#each smartPlaylists as smartPlaylist (smartPlaylist.id)}
        <li>
          <label class="option playlist-option">
            <input
              type="checkbox"
              class="option-checkbox"
              checked={device.smartPlaylistIds.includes(smartPlaylist.id)}
              onchange={(e) => toggleSmartPlaylist(smartPlaylist.id, e.currentTarget.checked)}
            />
            <span class="flex-1 truncate">{smartPlaylist.name}</span>
            <span class="hint shrink-0">{m.smartPlaylist.badge}</span>
          </label>
        </li>
      {/each}
      {#each playlists as playlist (playlist.id)}
        <li>
          <label class="option playlist-option">
            <input
              type="checkbox"
              class="option-checkbox"
              checked={device.playlistIds.includes(playlist.id)}
              onchange={(e) => togglePlaylist(playlist.id, e.currentTarget.checked)}
            />
            <span class="flex-1 truncate">{playlist.name}</span>
            <span class="hint shrink-0">{m.common.trackCount(playlist.tracks.length)}</span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}

  <label class="option remove-option">
    <input
      type="checkbox"
      class="option-checkbox"
      checked={device.removeUnselected}
      onchange={(e) => updateConfig({ removeUnselected: e.currentTarget.checked })}
    />
    {m.devices.removeUnselected}
  </label>
  <!-- 利用者が置いたファイルを消さないことは、項目名から分からないため添える -->
  <p class="hint option-hint">{m.devices.removeUnselectedHint}</p>

  <label class="option remove-option">
    <input
      type="checkbox"
      class="option-checkbox"
      checked={device.copyExtras}
      onchange={(e) => updateConfig({ copyExtras: e.currentTarget.checked })}
    />
    {m.devices.copyExtras}
  </label>

  <!-- 書き出すプレイリストの形式（中身は同じで、拡張子だけが違う。ADR-138） -->
  <div class="option select-option">
    <label for="device-playlist-format">{m.devices.playlistFormat}</label>
    <select
      id="device-playlist-format"
      class="form-input option-select"
      value={device.playlistFormat}
      onchange={(e) =>
        updateConfig({
          playlistFormat: e.currentTarget.value as PlaylistFormat
        })}
    >
      {#each playlistFormats as format (format)}
        <option value={format}>{m.devices.playlistFormats[format]}</option>
      {/each}
    </select>
  </div>

  <!-- 転送する時の変換（変換できる環境だけ。ADR-118） -->
  {#if canTranscode}
    <div class="option select-option">
      <label for="device-transcode">{m.devices.transcode}</label>
      <select
        id="device-transcode"
        class="form-input option-select"
        value={device.transcode.mode}
        onchange={(e) =>
          updateConfig({
            transcode: {
              ...device.transcode,
              mode: e.currentTarget.value as TranscodeMode
            }
          })}
      >
        {#each transcodeModes as mode (mode)}
          <option value={mode}>{m.devices.transcodeModes[mode]}</option>
        {/each}
      </select>
      {#if device.transcode.mode !== 'off'}
        <select
          class="form-input option-select"
          aria-label={m.devices.transcodeBitrate}
          value={String(device.transcode.bitrateKbps)}
          onchange={(e) =>
            updateConfig({
              transcode: { ...device.transcode, bitrateKbps: Number(e.currentTarget.value) }
            })}
        >
          {#each AAC_BITRATES_KBPS as bitrate (bitrate)}
            <option value={String(bitrate)}>{bitrate} kbps</option>
          {/each}
        </select>
      {/if}
    </div>
  {/if}

  <!-- デバイス上の配置の書式（例は、最近追加したアルバムの曲を、デバイスのフォルダからの場所で出す。
       曲は必ずMusicフォルダの中に置く。ADR-111・ADR-135） -->
  <h3 class="group-title layout-title">{m.devices.layoutTitle}</h3>
  <!-- 転送先のフォルダ（マウント先が変わった時・カードを初期化した時に選び直す。ダイアログはRust側が開く） -->
  <div class="destination">
    <span class="destination-label">{m.devices.destination}</span>
    <p class="destination-hint">{m.devices.destinationHint}</p>
    <div class="destination-row">
      <span class="destination-path" title={device.path}>{device.path}</span>
      <button
        type="button"
        class="btn-secondary text-sm shrink-0"
        onclick={handleRelink}
        disabled={relinkMutation.isPending}
      >
        {m.devices.relink}
      </button>
    </div>
  </div>
  <MusicFolderTemplateSetting
    bind:template
    id="device-template"
    label={m.devices.layoutTemplate}
    hint={m.devices.layoutTemplateHint}
    defaultTemplate={DEFAULT_DEVICE_TEMPLATE}
    examplePrefix={`${DEVICE_MUSIC_DIR}/`}
  />
  <button
    type="button"
    class="btn-primary text-sm"
    onclick={applyTemplate}
    disabled={!isTemplateChanged || updateMutation.isPending}
  >
    {m.devices.applyLayout}
  </button>
</fieldset>

<style>
  @reference "../../app.css";

  .settings {
    @apply min-w-0;
  }

  .settings:disabled {
    @apply opacity-60;
  }

  .source-title {
    @apply text-lg font-semibold text-text-primary m-0 mb-1;
  }

  .group-title {
    @apply text-sm font-semibold text-text-secondary m-0 mt-6 mb-1;
  }

  .source-hint {
    @apply mb-4;
  }

  /* 同期する内容（全曲か、選んだプレイリスト）の選択肢 */
  .source-choice {
    @apply flex flex-col gap-3;
  }

  .source-option {
    @apply items-start;
  }

  .remove-option {
    @apply mt-6;
  }

  /* 転送先のフォルダ（配置の書式の上。書式の項目と同じ見た目の名前と説明） */
  .destination {
    @apply mb-6;
  }

  .destination-label {
    @apply block text-sm font-medium text-text-primary mb-1;
  }

  .destination-hint {
    @apply text-xs text-text-muted m-0;
  }

  .destination-row {
    @apply flex items-center gap-3 mt-3;
  }

  .destination-path {
    @apply flex-1 min-w-0 truncate text-sm font-mono text-text-secondary;
  }

  .layout-title {
    @apply mt-8 mb-3;
  }

  .option {
    @apply flex items-center gap-2 text-sm font-medium text-text-primary cursor-pointer;
  }

  .option-checkbox {
    @apply w-4 h-4 shrink-0 accent-primary cursor-pointer;
  }

  .option-hint {
    @apply mt-1 ml-6;
  }

  /* 選ぶ項目（プレイリストの形式・転送する時の変換。項目名と、選ぶ欄を並べる） */
  .select-option {
    @apply mt-6 flex-wrap cursor-default;
  }

  .option-select {
    @apply w-auto;
  }

  .playlist-list {
    @apply list-none m-0 p-0 border border-border rounded-md divide-y divide-border;
  }

  .playlist-option {
    @apply px-3 py-2 font-normal;
  }

  .playlist-option:hover {
    @apply bg-surface-hover;
  }

  /* 選ぶプレイリストは、「選んだプレイリスト」の選択肢の下に字下げして出す（`.playlist-list`の余白より後に置く） */
  .playlist-choice {
    @apply mt-2 ml-6;
  }
</style>
