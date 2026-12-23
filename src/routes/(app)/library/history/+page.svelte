<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { usePlayHistoryQuery, useTracksQuery } from '#lib/queries/tracks.js';
  import { combineQueryStates } from '#lib/queries/shared.js';
  import PlayHistoryList from '#lib/components/library/PlayHistoryList.svelte';

  // 再生履歴（再生した日時とトラックID）と、曲の情報を引くための全曲の一覧
  const historyQuery = usePlayHistoryQuery();
  const tracksQuery = useTracksQuery();
  const status = $derived(combineQueryStates(historyQuery, tracksQuery));
</script>

<div class="history-page">
  <!-- ヘッダー -->
  <PageHeader screen="playHistory" />

  <!-- 再生履歴（日付ごと） -->
  <div class="track-list-container">
    <PlayHistoryList
      entries={historyQuery.data ?? null}
      tracks={tracksQuery.data ?? null}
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
