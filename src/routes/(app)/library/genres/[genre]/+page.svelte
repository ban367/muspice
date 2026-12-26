<script lang="ts">
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { useGroupTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  // URLからジャンル名を取得
  // SvelteKitがルートパラメータをデコード済みのため再デコードしない
  // （再デコードすると「100% Rock」のような'%'を含むジャンル名でURIErrorになる）
  const genreName = $derived(page.params.genre ?? '');

  // ジャンルの曲（カードから再生する時と同じ一覧・同じ並び。アーティスト → アルバムの順）
  const genreQuery = $derived(useGroupTracksQuery('genre', genreName));
  const tracks = $derived(genreQuery.data ?? null);
  const isLoading = $derived(genreQuery.isLoading);
  const isError = $derived(genreQuery.isError);
  const error = $derived(genreQuery.error);

  // 一覧の中の検索とフィルタ（別のジャンルへ移ったら、解除する）
  const narrowing = useTrackNarrowing(() => genreName);
  const shownTracks = $derived(narrowing.apply(tracks));
</script>

<div class="genre-detail-page">
  <!-- ジャンルヘッダー -->
  <div class="genre-header">
    <a href={resolve('library/genres')} class="back-link">
      <Icon name="chevronLeft" class="w-4 h-4" />
      {m.library.genreList}
    </a>
    <h1 class="genre-title">{genreName}</h1>
    {#if tracks && shownTracks}
      <span class="track-count">
        {narrowing.isActive
          ? m.library.filteredCount(shownTracks.length, tracks.length)
          : m.common.trackCount(tracks.length)}
      </span>
    {/if}
    <TrackNarrowingControls {narrowing} />
  </div>

  <!-- トラックリスト -->
  <div class="track-list-container">
    <TrackList
      tracks={shownTracks}
      {isLoading}
      {isError}
      {error}
      emptyMessage={m.library.noTracksInGenre}
      emptyHint={m.library.noTracksInGenreHint}
      viewId="genre"
      defaultColumns={['title', 'artist', 'album', 'favorite', 'rating', 'duration']}
      defaultSort={null}
      {narrowing}
    />
  </div>
</div>

<style>
  @reference "../../../../../app.css";
  .genre-detail-page {
    @apply flex flex-col h-full;
  }

  /* 幅が狭い時は、検索欄を次の行へ送る */
  .genre-header {
    @apply flex flex-wrap items-center gap-x-4 gap-y-2 p-4 border-b border-border;
  }

  .back-link {
    @apply flex items-center gap-1 text-sm text-text-muted hover:text-text-primary transition-colors;
  }

  .genre-title {
    @apply text-xl font-bold text-text-primary m-0;
  }

  .track-count {
    @apply text-sm text-text-muted;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
