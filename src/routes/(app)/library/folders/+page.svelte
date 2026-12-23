<!--
  フォルダ別の画面。ライブラリフォルダの中のフォルダをたどり、その中（下のフォルダを含む）の
  曲を表示する。木と曲は、取得済みの全曲の一覧の場所（パス）から計算する。
-->
<script lang="ts">
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import { useLibraryFoldersQuery } from '#lib/queries/libraryFolders.js';
  import { combineQueryStates } from '#lib/queries/shared.js';
  import TreeBrowsePage from '#lib/components/library/TreeBrowsePage.svelte';
  import { buildFolderTree, tracksInFolder } from '#lib/utils/libraryViews.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const tracksQuery = useTracksQuery();
  const foldersQuery = useLibraryFoldersQuery();
  const queryState = $derived(combineQueryStates(tracksQuery, foldersQuery));

  const allTracks = $derived(tracksQuery.data ?? null);
  const libraryFolders = $derived(foldersQuery.data?.folders.map((folder) => folder.path) ?? null);
  const nodes = $derived(
    allTracks && libraryFolders ? buildFolderTree(allTracks, libraryFolders) : null
  );

  let selectedKey = $state<string | null>(null);
  const tracks = $derived(
    allTracks && selectedKey !== null ? tracksInFolder(allTracks, selectedKey) : null
  );
</script>

<TreeBrowsePage
  screen="folders"
  {nodes}
  {selectedKey}
  onSelect={(key) => (selectedKey = key)}
  {tracks}
  isLoading={queryState.isLoading}
  isError={queryState.isError}
  error={queryState.error}
  initiallyExpanded={nodes?.map((node) => node.key)}
  viewId="folders"
  defaultColumns={['title', 'artist', 'album', 'duration']}
  prompt={m.library.selectFolder}
/>
