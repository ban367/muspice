<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { useFavoriteTracksQuery } from '#lib/queries/tracks.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // お気に入りの曲を取得（最近お気に入りにした順）
  const favoritesQuery = useFavoriteTracksQuery();
  const tracks = $derived(favoritesQuery.data ?? null);
  const isLoading = $derived(favoritesQuery.isLoading);
  const isError = $derived(favoritesQuery.isError);
  const error = $derived(favoritesQuery.error);
</script>

<div class="favorites-page">
  <!-- ヘッダー -->
  <PageHeader screen="favorites" />

  <!-- トラックリスト（取得した順（最近お気に入りにした順）のまま並べる） -->
  <div class="track-list-container">
    <TrackList
      {tracks}
      {isLoading}
      {isError}
      {error}
      emptyMessage={m.library.noFavorites}
      emptyHint={m.library.noFavoritesHint}
      viewId="favorites"
      defaultSort={null}
    />
  </div>
</div>

<style>
  @reference "../../../../app.css";
  .favorites-page {
    @apply flex flex-col h-full;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
