<!--
  @component TreeBrowsePage
  左に木の形の一覧、右にその項目の曲の一覧を出す画面（フォルダ別・年代別）。
  曲の一覧の中は、検索とフィルタで絞り込める（木は絞り込まない。別の項目を選んでも、条件は残す）。
  木と、選んだ項目の曲は、呼び出し側が全曲の一覧から計算して渡す。
-->
<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { libraryScreen, type LibraryScreenId } from '#lib/utils/libraryNav.js';
  import type { Track } from '#lib/types/models.js';
  import type { TreeNode } from '#lib/utils/libraryViews.js';
  import type { TrackColumnId } from '#lib/utils/trackColumns.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from './TrackList.svelte';
  import TrackNarrowingControls from './TrackNarrowingControls.svelte';
  import TreeBrowser from './TreeBrowser.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 見出しに出す画面（名前とアイコンは、`libraryNav`の表から取る） */
    screen: LibraryScreenId;
    /** 木の根の項目（取得するまではnull） */
    nodes: TreeNode[] | null;
    selectedKey: string | null;
    onSelect: (key: string) => void;
    /** 選んだ項目の曲（選んでいなければnull） */
    tracks: Track[] | null;
    isLoading?: boolean;
    isError?: boolean;
    error?: Error | null;
    /** 最初から開いておく項目のキー */
    initiallyExpanded?: readonly string[];
    /** 曲の一覧の、列と並び順を覚える単位 */
    viewId: string;
    defaultColumns: readonly TrackColumnId[];
    /** 何も選んでいない時の案内 */
    prompt: string;
  }

  let {
    screen,
    nodes,
    selectedKey,
    onSelect,
    tracks,
    isLoading = false,
    isError = false,
    error = null,
    initiallyExpanded,
    viewId,
    defaultColumns,
    prompt
  }: Props = $props();

  const narrowing = useTrackNarrowing();
  const shownTracks = $derived(narrowing.apply(tracks));
</script>

<div class="tree-page">
  <PageHeader {screen}>
    {#if tracks && shownTracks}
      <span class="text-sm text-text-muted">
        {narrowing.isActive
          ? m.library.filteredCount(shownTracks.length, tracks.length)
          : m.common.trackCount(tracks.length)}
      </span>
      <TrackNarrowingControls {narrowing} />
    {/if}
  </PageHeader>

  {#if isLoading}
    <div class="empty-state">
      <div class="spinner"></div>
      <p>{m.common.loading}</p>
    </div>
  {:else if isError}
    <div class="empty-state text-error">
      <p>{m.common.errorOccurred}</p>
      <p class="text-sm text-text-muted">{error?.message || m.common.unknownError}</p>
    </div>
  {:else if !nodes || nodes.length === 0}
    <div class="empty-state">
      <p>{m.library.emptyLibrary}</p>
      <p class="text-sm text-text-dimmed">{m.library.emptyLibraryHint}</p>
    </div>
  {:else}
    <div class="panes">
      <div class="tree-pane">
        <TreeBrowser
          {nodes}
          {selectedKey}
          {onSelect}
          label={libraryScreen(screen).label()}
          {initiallyExpanded}
        />
      </div>
      <div class="track-pane">
        {#if shownTracks}
          <!-- 項目を切り替えたら、選択ごと作り直す -->
          {#key selectedKey}
            <TrackList
              tracks={shownTracks}
              {viewId}
              {defaultColumns}
              defaultSort={null}
              {narrowing}
            />
          {/key}
        {:else}
          <div class="empty-state">
            <p>{prompt}</p>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  @reference "../../../app.css";

  .tree-page {
    @apply flex flex-col h-full;
  }

  .panes {
    @apply flex flex-1 min-h-0;
  }

  .tree-pane {
    @apply w-64 shrink-0 min-h-0 border-r border-border;
  }

  .track-pane {
    @apply flex-1 min-w-0 min-h-0 px-4;
  }
</style>
