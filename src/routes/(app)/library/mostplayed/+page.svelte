<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { useMostPlayedTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // よく再生する曲を取得
  const mostPlayedQuery = useMostPlayedTracksQuery(50);
  const tracks = $derived(mostPlayedQuery.data ?? null);
  const isLoading = $derived(mostPlayedQuery.isLoading);
  const isError = $derived(mostPlayedQuery.isError);
  const error = $derived(mostPlayedQuery.error);

  // 一覧の中の検索とフィルタ
  const narrowing = useTrackNarrowing();
</script>

<div class="mostplayed-page">
  <!-- ヘッダー -->
  <PageHeader screen="mostPlayed">
    <TrackNarrowingControls {narrowing} />
  </PageHeader>

  <!-- トラックリスト -->
  <div class="track-list-container">
    <TrackList
      tracks={narrowing.apply(tracks)}
      {isLoading}
      {isError}
      {error}
      emptyMessage={m.library.noMostPlayed}
      emptyHint={m.library.noMostPlayedHint}
      viewId="mostplayed"
      defaultColumns={['title', 'artist', 'favorite', 'rating', 'playCount', 'duration']}
      defaultSort={{ field: 'playCount', direction: 'desc' }}
      {narrowing}
    />
  </div>
</div>

<style>
  @reference "../../../../app.css";
  .mostplayed-page {
    @apply flex flex-col h-full;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
