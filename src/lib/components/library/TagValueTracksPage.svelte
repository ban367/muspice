<!--
  @component TagValueTracksPage
  1つの値（ジャンル・作曲者）の曲の画面（両方の画面で共通。違いは`#lib/utils/tagValues`）。
-->
<script lang="ts">
  import { resolve } from '$app/paths';
  import { useGroupTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import { TAG_VALUE_SCREENS, type TagValueType } from '#lib/utils/tagValues.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';
  import TrackList from './TrackList.svelte';
  import TrackNarrowingControls from './TrackNarrowingControls.svelte';

  interface Props {
    type: TagValueType;
    /** 値（ジャンル・作曲者の名前） */
    name: string;
  }

  let { type, name }: Props = $props();

  const screen = $derived(TAG_VALUE_SCREENS[type]);
  const text = $derived(screen.text());

  // 値の曲（カードから再生する時と同じ一覧・同じ並び。アーティスト → アルバムの順）
  const query = $derived(useGroupTracksQuery(type, name));
  const tracks = $derived(query.data ?? null);

  // 一覧の中の検索とフィルタ（別の値へ移ったら、解除する）
  const narrowing = useTrackNarrowing(() => name);
  const shownTracks = $derived(narrowing.apply(tracks));
</script>

<div class="tag-value-page">
  <div class="tag-value-header">
    <a href={resolve(screen.route)} class="back-link">
      <Icon name="chevronLeft" class="w-4 h-4" />
      {text.backToList}
    </a>
    <h1 class="tag-value-title">{name}</h1>
    {#if tracks && shownTracks}
      <span class="track-count">
        {narrowing.isActive
          ? m.library.filteredCount(shownTracks.length, tracks.length)
          : m.common.trackCount(tracks.length)}
      </span>
    {/if}
    <TrackNarrowingControls {narrowing} />
  </div>

  <!-- トラックリスト（列と並び順は、ジャンル・作曲者のそれぞれで覚える） -->
  <div class="track-list-container">
    {#key type}
      <TrackList
        tracks={shownTracks}
        isLoading={query.isLoading}
        isError={query.isError}
        error={query.error}
        emptyMessage={text.noTracks}
        emptyHint={text.noTracksHint}
        viewId={type}
        defaultColumns={['title', 'artist', 'album', 'favorite', 'rating', 'duration']}
        defaultSort={null}
        {narrowing}
      />
    {/key}
  </div>
</div>

<style>
  @reference "../../../app.css";
  .tag-value-page {
    @apply flex flex-col h-full;
  }

  /* 幅が狭い時は、検索欄を次の行へ送る */
  .tag-value-header {
    @apply flex flex-wrap items-center gap-x-4 gap-y-2 p-4 border-b border-border;
  }

  .back-link {
    @apply flex items-center gap-1 text-sm text-text-muted hover:text-text-primary transition-colors;
  }

  .tag-value-title {
    @apply text-xl font-bold text-text-primary m-0;
  }

  .track-count {
    @apply text-sm text-text-muted;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
