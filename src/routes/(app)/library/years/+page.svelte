<!--
  年代別の画面。年代 → 年をたどり、その年代・年の曲を表示する。
  木と曲は、取得済みの全曲の一覧から計算する。
-->
<script lang="ts">
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import TreeBrowsePage from '#lib/components/library/TreeBrowsePage.svelte';
  import { buildYearTree, tracksInYear } from '#lib/utils/libraryViews.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const tracksQuery = useTracksQuery();
  const allTracks = $derived(tracksQuery.data ?? null);
  const nodes = $derived(
    allTracks
      ? buildYearTree(allTracks, { decade: m.library.decade, unknown: m.library.unknownYear })
      : null
  );

  let selectedKey = $state<string | null>(null);
  const tracks = $derived(
    allTracks && selectedKey !== null ? tracksInYear(allTracks, selectedKey) : null
  );
</script>

<TreeBrowsePage
  screen="years"
  {nodes}
  {selectedKey}
  onSelect={(key) => (selectedKey = key)}
  {tracks}
  isLoading={tracksQuery.isLoading}
  isError={tracksQuery.isError}
  error={tracksQuery.error}
  viewId="years"
  defaultColumns={['title', 'artist', 'album', 'year', 'duration']}
  prompt={m.library.selectYear}
/>
