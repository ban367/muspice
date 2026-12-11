<!--
  @component RemovedTracksDialog
  設定の「ライブラリ」で開く、ライブラリから削除した曲（ファイルは残して、ライブラリからだけ外した曲）の一覧。
  再スキャン・フォルダの取り込みは、この一覧の曲を読み込み直さない。「戻す」で、ライブラリへ登録し直す
  （新しい曲として登録する。ADR-141）。
-->
<script lang="ts">
  import { useRestoreRemovedTracksMutation } from '#lib/queries/removedTracks.js';
  import { showSuccess, showWarning } from '#lib/stores/error.svelte.js';
  import type { RemovedTrack, RestoreRemovedResult } from '#lib/types/models.js';
  import { Modal } from '#lib/components/ui/index.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    open: boolean;
    tracks: RemovedTrack[];
    /** 再スキャン中か（戻す操作を止める） */
    isScanning: boolean;
    onClose: () => void;
  }

  let { open, tracks, isScanning, onClose }: Props = $props();

  const restoreMutation = useRestoreRemovedTracksMutation();
  const isBusy = $derived(isScanning || restoreMutation.isPending);

  /** パスの最後の部分（ファイル名。CUEシートの曲は、CUEシートの名前と曲の番号） */
  function fileNameOf(path: string): string {
    return path.split(/[\\/]/).pop() || path;
  }

  /** アーティストとアルバム（どちらもなければ空） */
  function detailOf(track: RemovedTrack): string {
    return [track.artist, track.album].filter((value) => value).join(' - ');
  }

  function notify(result: RestoreRemovedResult) {
    const notes = [];
    if (result.missingCount > 0) notes.push(m.removedTracks.restoreMissing(result.missingCount));
    if (result.errorCount > 0) notes.push(m.removedTracks.restoreErrors(result.errorCount));
    const message = [m.removedTracks.restored(result.restoredCount), ...notes].join(' ');
    if (notes.length > 0) showWarning(message);
    else showSuccess(message);
  }

  async function restore(ids: string[]) {
    if (ids.length === 0 || isBusy) return;
    try {
      notify(await restoreMutation.mutateAsync(ids));
    } catch {
      // 失敗はミューテーション内でトースト通知済み
    }
  }

  function close() {
    if (!restoreMutation.isPending) onClose();
  }
</script>

<Modal
  {open}
  onClose={close}
  title={m.removedTracks.title}
  dismissible={!restoreMutation.isPending}
  class="max-w-lg"
>
  <p class="text-sm mb-2 m-0">{m.removedTracks.hint}</p>
  <p class="text-xs text-text-muted mb-4 m-0">{m.removedTracks.restoreHint}</p>

  {#if tracks.length === 0}
    <p class="empty-message">{m.removedTracks.empty}</p>
  {:else}
    <ul class="removed-list">
      {#each tracks as track (track.id)}
        <li class="removed-item">
          <div class="removed-info">
            <p class="removed-title">{track.title || fileNameOf(track.filePath)}</p>
            {#if detailOf(track)}
              <p class="removed-detail">{detailOf(track)}</p>
            {/if}
            <p class="removed-path" title={track.filePath}>{track.filePath}</p>
          </div>
          <button
            type="button"
            class="btn-secondary text-xs shrink-0"
            onclick={() => restore([track.id])}
            disabled={isBusy}
          >
            {m.removedTracks.restore}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      class="btn-secondary mr-auto"
      onclick={() => restore(tracks.map((track) => track.id))}
      disabled={isBusy || tracks.length === 0}
    >
      {m.removedTracks.restoreAll}
    </button>
    <button
      type="button"
      class="btn-primary"
      onclick={close}
      disabled={restoreMutation.isPending}
      data-autofocus
    >
      {m.common.close}
    </button>
  {/snippet}
</Modal>

<style>
  @reference "../../app.css";

  .empty-message {
    @apply text-sm text-text-muted p-4 border border-dashed border-border rounded-md m-0;
  }

  /* 曲が多い時は、一覧の中でスクロールする */
  .removed-list {
    @apply list-none m-0 p-0 max-h-80 overflow-y-auto border border-border rounded-md divide-y divide-border;
  }

  .removed-item {
    @apply flex items-center gap-3 px-3 py-2;
  }

  .removed-info {
    @apply flex-1 min-w-0;
  }

  .removed-title {
    @apply text-sm text-text-primary truncate m-0;
  }

  .removed-detail {
    @apply text-xs text-text-secondary truncate mt-0.5 m-0;
  }

  .removed-path {
    @apply text-xs text-text-muted truncate mt-0.5 m-0 font-mono;
  }
</style>
