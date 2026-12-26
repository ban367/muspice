<!--
  最近追加した曲の画面。追加した日時の新しい順に、アルバムのカードを並べる
  （アルバムのない曲は、1曲で1枚のカード）。項目は、取得済みの全曲の一覧から計算する。

  - アルバムのカード: ダブルクリック・Enter・再生ボタンでアルバムを再生する
  - 曲のカード（アルバムのない曲）: ダブルクリック・Enter・再生ボタンで、その曲を再生する
  - キーボード: ほかのグリッド（`LibraryGrid`）と同じく、矢印キー・Home・Endで現在位置を移す
  - 選んだアルバムの曲は、グリッドの下の領域に出す（`AlbumDetail`。ほかのグリッドと同じ。ADR-097）。
    曲のカード（アルバムのない曲）は、中身がないため出さない
  - 検索とフィルタに合う曲を、1曲でも含むカードだけに絞り込める（ADR-187。カードの曲数・再生は、
    アルバムの全体のまま）
  - カードは、サイドバーのプレイリストへドラッグできる（アルバムはその曲すべて、曲のカードはその曲を追加する）
-->
<script lang="ts">
  import { PageHeader, Icon } from '#lib/components/ui/index.js';
  import { tick } from 'svelte';
  import { useQueryClient } from '@tanstack/svelte-query';
  import type { AlbumSummary } from '#lib/types/models.js';
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import { playNow } from '#lib/stores/player.svelte.js';
  import { GRID_CARD_GAP, ui } from '#lib/stores/ui.svelte.js';
  import { albumArtUrl } from '#lib/utils/albumArt.js';
  import { formatDate } from '#lib/utils/format.js';
  import { playGroup } from '#lib/utils/groupPlayback.js';
  import { recentItemKey, recentlyAdded, type RecentItem } from '#lib/utils/libraryViews.js';
  import { setOf } from '#lib/utils/collections.js';
  import { openableListAction } from '#lib/utils/listNavigation.js';
  import { startTrackDrag, startTrackGroupDrag } from '#lib/utils/trackDrag.js';
  import { VirtualList } from '#lib/components/ui/index.js';
  import AlbumArt from '#lib/components/AlbumArt.svelte';
  import ContextMenu from '#lib/components/ContextMenu.svelte';
  import GroupContextMenu from '#lib/components/GroupContextMenu.svelte';
  import MarqueeText from '#lib/components/MarqueeText.svelte';
  import CardSizeSlider from '#lib/components/library/CardSizeSlider.svelte';
  import AlbumDetail from '#lib/components/library/AlbumDetail.svelte';
  import GridDetailSplit from '#lib/components/library/GridDetailSplit.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // カードの、アルバムアートを除いた高さの見積もり（描画した後は、実測した高さを使う）
  const ESTIMATED_CARD_EXTRA_HEIGHT = 68;

  const queryClient = useQueryClient();
  const tracksQuery = useTracksQuery();
  const allItems = $derived(tracksQuery.data ? recentlyAdded(tracksQuery.data) : []);

  // 検索とフィルタ（合う曲を1曲でも含むカードを、そのまま出す）
  const narrowing = useTrackNarrowing();
  const items = $derived.by(() => {
    if (!narrowing.isActive || !tracksQuery.data) return allItems;
    const matched = setOf(narrowing.apply(tracksQuery.data).map(recentItemKey));
    return allItems.filter((item) => matched.has(item.key));
  });

  /** アルバムの項目を、アルバムの一覧の1件と同じ形にする（メニューと中身の領域に渡す。使わない値は、値なしにする） */
  const toAlbum = (item: RecentItem): AlbumSummary => ({
    name: item.name,
    sortName: null,
    artist: item.artist,
    artistSortName: null,
    year: null,
    addedAt: item.addedAt,
    trackCount: item.trackCount,
    totalDuration: item.totalDuration,
    representativeTrackId: item.representativeTrackId
  });

  let contextMenu = $state<{ x: number; y: number; item: RecentItem } | null>(null);

  function play(item: RecentItem) {
    if (item.track) playNow([item.track]);
    else void playGroup(queryClient, 'album', item.name, item.artist);
  }

  /** カードのドラッグを始める（アルバムは、落とした時にアルバムの曲すべてを取得する） */
  function handleDragStart(event: DragEvent, item: RecentItem) {
    const label = { label: item.name, detail: m.common.trackCount(item.trackCount) };
    if (item.track) startTrackDrag(event, [item.track.id], label);
    else
      startTrackGroupDrag(
        event,
        { type: 'album', name: item.name, albumArtist: item.artist },
        label
      );
  }

  // 見えている項目だけを描画する一覧
  let virtualList = $state<VirtualList<RecentItem>>();

  // キーボードで移動する時の現在位置（項目のキー。クリックした項目もここに入る）
  let activeKey = $state<string | null>(null);

  /**
   * 一覧のキーボード操作（`LibraryGrid`と同じ）
   *
   * 矢印キー・Home・Endで現在位置を移し、Enterでダブルクリックと同じく再生する。
   */
  function handleKeydown(event: KeyboardEvent) {
    const current = items.findIndex((item) => item.key === activeKey);
    const columns = virtualList?.getColumns() ?? 1;
    const action = openableListAction(event, current, items.length, columns);
    if (action === null) return;

    const item = items[action.index];
    if (action.type === 'open') {
      play(item);
      return;
    }
    // 既定の動作（一覧のスクロール）は止めてあるため、移動先の項目を見える位置へ出す
    activeKey = item.key;
    virtualList?.scrollToIndex(action.index);
  }

  /** グリッドの下に曲を出すアルバム（選んだアルバムのカード。曲のカードは出さない） */
  const detailItem = $derived(
    activeKey === null
      ? null
      : (items.find((item) => item.key === activeKey && item.kind === 'album') ?? null)
  );

  // 中身の領域を開いた時は、グリッドが低くなった後に、選んだカードを見える位置へ出す（`LibraryGrid`と同じ）
  let isDetailOpen = false;
  $effect(() => {
    const isOpen = detailItem !== null;
    if (isOpen === isDetailOpen) return;
    isDetailOpen = isOpen;
    if (!isOpen) return;
    const key = activeKey;
    void tick().then(() => {
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          const index = items.findIndex((item) => item.key === key);
          if (index >= 0) virtualList?.scrollToIndex(index);
        })
      );
    });
  });

  function handleContextMenu(event: MouseEvent, item: RecentItem) {
    event.preventDefault();
    contextMenu = { x: event.clientX, y: event.clientY, item };
  }
</script>

<div class="recent-page">
  <PageHeader screen="recentlyAdded">
    <TrackNarrowingControls {narrowing} />
    <CardSizeSlider />
  </PageHeader>

  <div class="grid-container">
    {#if tracksQuery.isLoading}
      <div class="empty-state">
        <div class="spinner"></div>
        <p>{m.common.loading}</p>
      </div>
    {:else if tracksQuery.isError}
      <div class="empty-state text-error">
        <p>{m.common.errorOccurred}</p>
        <p class="text-sm text-text-muted">
          {tracksQuery.error?.message || m.common.unknownError}
        </p>
      </div>
    {:else if items.length === 0}
      <div class="empty-state">
        <p>{narrowing.isActive ? m.library.noMatches : m.library.emptyLibrary}</p>
        <p class="text-sm text-text-dimmed">
          {narrowing.isActive ? m.library.noMatchesInListHint : m.library.emptyLibraryHint}
        </p>
      </div>
    {:else}
      <GridDetailSplit detail={detailItem ? detailPane : undefined}>
        {#snippet grid()}
          <!-- 一覧がフォーカスを受けてキー操作を扱い、現在位置のカードを枠で示す -->
          <VirtualList
            bind:this={virtualList}
            {items}
            getKey={(item) => item.key}
            estimatedRowHeight={ui.gridCardSize + ESTIMATED_CARD_EXTRA_HEIGHT}
            minColumnWidth={ui.gridCardWidth}
            gap={GRID_CARD_GAP}
            overscan={2}
            scrollerClass="p-3"
            class="outline-none justify-items-center"
            role="listbox"
            aria-label={m.library.recentlyAdded}
            tabindex={0}
            onkeydown={handleKeydown}
          >
            {#snippet row(item)}
              <!-- svelte-ignore a11y_interactive_supports_focus -->
              <div
                class={['grid-item', { active: item.key === activeKey }]}
                role="option"
                aria-selected={item.key === activeKey}
                draggable="true"
                onpointerdown={() => (activeKey = item.key)}
                ondragstart={(event) => handleDragStart(event, item)}
              >
                <!-- キー操作は一覧（listbox）で受けるため、カードはフォーカスを受けない -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <!-- 幅を決めておく（決めないと、長い名前の幅までカードが広がり、隣の列に重なる） -->
                <div
                  class="grid-card"
                  style="width: {ui.gridCardWidth}px;"
                  ondblclick={() => play(item)}
                  oncontextmenu={(event) => handleContextMenu(event, item)}
                >
                  <div class="grid-card-art">
                    <AlbumArt
                      src={albumArtUrl(item.representativeTrackId)}
                      alt={item.name}
                      placeholderType={item.kind === 'album' ? 'disc' : 'music'}
                    />
                    <div class="play-overlay">
                      <button
                        class="play-button-circle"
                        onclick={(event) => {
                          event.stopPropagation();
                          play(item);
                        }}
                        title={item.kind === 'album' ? m.library.playAlbum : m.common.play}
                      >
                        <Icon name="play" />
                      </button>
                    </div>
                  </div>
                  <div class="text-center">
                    <MarqueeText text={item.name} class="grid-card-title" />
                    <MarqueeText
                      text={item.artist || m.common.unknownArtist}
                      class="grid-card-subtitle"
                    />
                    <p class="added-at">{formatDate(item.addedAt)}</p>
                  </div>
                </div>
              </div>
            {/snippet}
          </VirtualList>
        {/snippet}
      </GridDetailSplit>
    {/if}
  </div>
</div>

<!-- グリッドの下に出す、選んだアルバムの曲 -->
{#snippet detailPane()}
  {#if detailItem}
    <AlbumDetail album={toAlbum(detailItem)} onClose={() => (activeKey = null)} />
  {/if}
{/snippet}

{#if contextMenu?.item.kind === 'album'}
  <GroupContextMenu
    x={contextMenu.x}
    y={contextMenu.y}
    group={toAlbum(contextMenu.item)}
    type="album"
    onClose={() => (contextMenu = null)}
  />
{:else if contextMenu?.item.track}
  <ContextMenu
    x={contextMenu.x}
    y={contextMenu.y}
    track={contextMenu.item.track}
    onClose={() => (contextMenu = null)}
  />
{/if}

<style>
  @reference "../../../../app.css";

  .recent-page {
    @apply flex flex-col h-full;
  }

  /* 余白は、スクロールする領域（VirtualList）の中に付ける（カードの影が端で切れないように） */
  .grid-container {
    @apply flex-1 min-h-0;
  }

  .added-at {
    @apply m-0 mt-0.5 text-[0.6875rem] leading-tight text-text-dimmed;
  }
</style>
