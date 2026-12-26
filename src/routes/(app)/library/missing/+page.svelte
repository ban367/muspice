<!--
  見つからない曲の画面（ADR-117）。再スキャンでファイルが見つからなくなった曲を並べる。
  曲は、取得済みの全曲の一覧から選ぶ（`Track.isMissing`）。曲の右クリックの「ファイルの場所を指定...」で
  1曲ずつ、「フォルダから探す...」で選んだフォルダの中から、結び付け直す（Rust側のダイアログで選ぶ）。
  結び付け直せない曲は、まとめてライブラリから外せる。
-->
<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import {
    useFindMissingTracksInFolderMutation,
    useRemoveMissingTracksMutation
  } from '#lib/queries/libraryFolders.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import { confirmDestructive } from '#lib/utils/dialog.svelte.js';
  import { showSuccess } from '#lib/stores/error.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const tracksQuery = useTracksQuery();
  const tracks = $derived(tracksQuery.data?.filter((track) => track.isMissing) ?? null);

  // 一覧の中の検索とフィルタ（見出しの曲数と「ライブラリから外す...」は、絞り込みに関わらず全部を指す）
  const narrowing = useTrackNarrowing();

  const findMutation = useFindMissingTracksInFolderMutation();
  const removeMutation = useRemoveMissingTracksMutation();
  const isBusy = $derived(findMutation.isPending || removeMutation.isPending);

  function findInFolder() {
    // 失敗はミューテーション内でトースト通知する
    findMutation.mutate();
  }

  async function removeAll() {
    const count = tracks?.length ?? 0;
    if (count === 0) return;
    if (
      !(await confirmDestructive(m.library.removeMissingConfirm(count), m.library.removeMissingOk))
    ) {
      return;
    }
    try {
      const removed = await removeMutation.mutateAsync();
      showSuccess(m.libraryFolders.missingRemoved(removed));
    } catch {
      // 失敗はミューテーション内でトースト通知済み
    }
  }
</script>

<div class="missing-page">
  <!-- ヘッダー -->
  <PageHeader screen="missing">
    {#snippet description()}
      {#if tracks && tracks.length > 0}
        {m.library.missingCount(tracks.length)} ·
      {/if}
      {m.library.missingDescription}
    {/snippet}
    {#if tracks && tracks.length > 0}
      <div class="actions">
        <button type="button" class="btn-secondary" onclick={findInFolder} disabled={isBusy}>
          {findMutation.isPending ? m.library.findingInFolder : m.library.findInFolder}
        </button>
        <button type="button" class="btn-secondary" onclick={removeAll} disabled={isBusy}>
          {m.library.removeMissing}
        </button>
      </div>
    {/if}
    <TrackNarrowingControls {narrowing} />
  </PageHeader>

  <!-- トラックリスト（元の場所の列を出す） -->
  <div class="track-list-container">
    <TrackList
      tracks={narrowing.apply(tracks)}
      isLoading={tracksQuery.isLoading}
      isError={tracksQuery.isError}
      error={tracksQuery.error}
      emptyMessage={m.library.noMissing}
      emptyHint={m.library.noMissingHint}
      viewId="missing"
      defaultColumns={['title', 'artist', 'album', 'duration', 'filePath']}
      defaultSort={null}
      label={m.library.missing}
      {narrowing}
    />
  </div>
</div>

<style>
  @reference "../../../../app.css";
  .missing-page {
    @apply flex flex-col h-full;
  }

  .actions {
    @apply flex items-center gap-2 ml-auto shrink-0;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
