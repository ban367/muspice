<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import {
    useClearPlayHistoryMutation,
    usePlayHistoryQuery,
    useTracksQuery
  } from '#lib/queries/tracks.js';
  import { combineQueryStates } from '#lib/queries/shared.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import PlayHistoryList from '#lib/components/library/PlayHistoryList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import { confirmDestructive } from '#lib/utils/dialog.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // 再生履歴（再生した日時とトラックID）と、曲の情報を引くための全曲の一覧
  const historyQuery = usePlayHistoryQuery();
  const tracksQuery = useTracksQuery();
  const status = $derived(combineQueryStates(historyQuery, tracksQuery));

  // 一覧の中の検索とフィルタ（合う曲の履歴だけを出す。「すべて消す」は、絞り込みに関わらず全部を消す）
  const narrowing = useTrackNarrowing();

  const clearMutation = useClearPlayHistoryMutation();
  const count = $derived(historyQuery.data?.length ?? 0);

  /** 再生履歴をすべて消す（元に戻せないため、先に確かめる。失敗はミューテーション内でトースト通知する） */
  async function clearAll() {
    if (await confirmDestructive(m.library.clearPlayHistoryConfirm(count), m.common.delete)) {
      clearMutation.mutate();
    }
  }
</script>

<div class="history-page">
  <!-- ヘッダー -->
  <PageHeader screen="playHistory">
    <TrackNarrowingControls {narrowing} />
    {#if count > 0}
      <button
        type="button"
        class="btn-secondary ml-auto shrink-0"
        onclick={clearAll}
        disabled={clearMutation.isPending}
      >
        {m.library.clearPlayHistory}
      </button>
    {/if}
  </PageHeader>

  <!-- 再生履歴（日付ごと） -->
  <div class="track-list-container">
    <PlayHistoryList
      entries={historyQuery.data ?? null}
      tracks={narrowing.apply(tracksQuery.data ?? null)}
      isNarrowed={narrowing.isActive}
      isLoading={status.isLoading}
      isError={status.isError}
      error={status.error}
    />
  </div>
</div>

<style>
  @reference "../../../../app.css";
  .history-page {
    @apply flex flex-col h-full;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
