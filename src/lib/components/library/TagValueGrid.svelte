<!--
  @component TagValueGrid
  値ごとに曲をまとめた一覧（ジャンル・作曲者）のグリッド/リスト表示コンポーネント。
  LibraryGridを使用して共通ロジックを委譲し、固有の表示（カラーグラデーション）をSnippetで実装。
-->
<script lang="ts">
  import { useQueryClient } from '@tanstack/svelte-query';
  import type { TagValueSummary } from '#lib/types/models.js';
  import { useTagValuesQuery } from '#lib/queries/tracks.js';
  import { playGroup } from '#lib/utils/groupPlayback.js';
  import { TAG_VALUE_SCREENS, tagValuePath, type TagValueType } from '#lib/utils/tagValues.js';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import LibraryGrid from './LibraryGrid.svelte';
  import MarqueeText from '../MarqueeText.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  // Props
  interface Props {
    type: TagValueType;
    displayMode?: 'grid' | 'list';
  }

  let { type, displayMode = 'grid' }: Props = $props();

  const screen = $derived(TAG_VALUE_SCREENS[type]);
  const text = $derived(screen.text());

  // クエリ
  const queryClient = useQueryClient();
  const query = $derived(useTagValuesQuery(type));
  const allValues = $derived(query.data ?? []);

  // LibraryGridコンポーネントの参照
  let libraryGrid: LibraryGrid<TagValueSummary>;

  // カードの最小の幅（px）
  const MIN_CARD_WIDTH = 160;
  // カード・リスト表示の行の高さの見積もり
  const ESTIMATED_CARD_HEIGHT = 100;
  const ESTIMATED_LIST_ROW_HEIGHT = 52;

  /**
   * 見えている項目だけを描画するか
   *
   * 作曲者は数千になることがあるため、見えている項目だけを描画する（カードの高さをそろえるため、名前は
   * 2行までにする）。ジャンルは数が少ないため、すべて描画して、名前を省略せずに出す。
   */
  const isVirtualized = $derived(type === 'composer');

  // 値ごとの色を生成
  const CARD_COLORS = [
    { bg: 'linear-gradient(135deg, #e91e63, #9c27b0)', solid: '#e91e63' },
    { bg: 'linear-gradient(135deg, #2196f3, #00bcd4)', solid: '#2196f3' },
    { bg: 'linear-gradient(135deg, #4caf50, #8bc34a)', solid: '#4caf50' },
    { bg: 'linear-gradient(135deg, #ff9800, #ff5722)', solid: '#ff9800' },
    { bg: 'linear-gradient(135deg, #9c27b0, #673ab7)', solid: '#9c27b0' },
    { bg: 'linear-gradient(135deg, #00bcd4, #009688)', solid: '#00bcd4' },
    { bg: 'linear-gradient(135deg, #f44336, #e91e63)', solid: '#f44336' },
    { bg: 'linear-gradient(135deg, #3f51b5, #2196f3)', solid: '#3f51b5' },
    { bg: 'linear-gradient(135deg, #ff5722, #ffc107)', solid: '#ff5722' },
    { bg: 'linear-gradient(135deg, #795548, #607d8b)', solid: '#795548' }
  ];

  // 値の位置（検索で絞り込んでも、同じ色のままにする）
  const positions = $derived(new Map(allValues.map((value, index) => [value.name, index])));

  function colorOf(value: TagValueSummary) {
    return CARD_COLORS[(positions.get(value.name) ?? 0) % CARD_COLORS.length];
  }

  // クリック（値の曲の画面に遷移）
  function handleOpen(value: TagValueSummary) {
    void goto(resolve(tagValuePath(type, value.name)));
  }

  // ダブルクリック（すべて再生）
  function handlePlay(value: TagValueSummary) {
    void playGroup(queryClient, type, value.name);
  }

  // 再生ボタンクリック
  function handlePlayClick(event: MouseEvent, value: TagValueSummary) {
    event.stopPropagation();
    handlePlay(value);
  }

  // 絞り込みの対象（名前）
  const searchFields = (value: TagValueSummary) => [value.name];
</script>

<LibraryGrid
  bind:this={libraryGrid}
  items={allValues}
  isLoading={query.isLoading}
  isError={query.isError}
  {displayMode}
  itemLabel={text.title}
  emptyMessage={text.empty}
  emptyHint={text.emptyHint}
  {searchFields}
  minCardWidth={MIN_CARD_WIDTH}
  estimatedCardHeight={ESTIMATED_CARD_HEIGHT}
  estimatedRowHeight={ESTIMATED_LIST_ROW_HEIGHT}
  virtualized={isVirtualized}
  groupType={type}
  onOpen={handleOpen}
>
  {#snippet emptyIcon()}
    <Icon name={screen.icon} strokeWidth={1.5} />
  {/snippet}

  {#snippet gridCard(value)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class={['value-card', { 'fixed-height': isVirtualized }]}
      style="background: {colorOf(value).bg}"
      onclick={() => handleOpen(value)}
      ondblclick={() => handlePlay(value)}
      oncontextmenu={(e) => libraryGrid.handleContextMenu(e, value)}
    >
      <div class="value-content">
        <h3 class="value-name" title={isVirtualized ? value.name : undefined}>{value.name}</h3>
        <p class="value-meta">{m.common.trackCount(value.trackCount)}</p>
      </div>
      <div class="value-play-overlay">
        <button
          class="value-play-button"
          onclick={(e) => handlePlayClick(e, value)}
          title={text.play}
        >
          <Icon name="play" />
        </button>
      </div>
    </div>
  {/snippet}

  {#snippet listRow(value)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="list-row"
      onclick={() => handleOpen(value)}
      ondblclick={() => handlePlay(value)}
      oncontextmenu={(e) => libraryGrid.handleContextMenu(e, value)}
    >
      <div class="list-color-bar" style="background: {colorOf(value).solid}"></div>
      <div class="list-info">
        <MarqueeText text={value.name} class="list-title" />
        <span class="list-meta">{m.common.trackCount(value.trackCount)}</span>
      </div>
      <button class="list-play-btn" onclick={(e) => handlePlayClick(e, value)} title={text.play}>
        <Icon name="play" />
      </button>
    </div>
  {/snippet}
</LibraryGrid>

<style>
  @reference "../../../app.css";
  .value-card {
    @apply relative rounded-lg p-4 cursor-pointer transition-all duration-200 min-h-[100px] flex items-end overflow-hidden;
  }

  /* 高さをそろえるカード: 名前は2行までにし、その分の高さを取る */
  .value-card.fixed-height {
    @apply h-[116px];
  }

  .value-card.fixed-height .value-name {
    @apply line-clamp-2;
  }

  .value-card::before {
    content: '';
    @apply absolute inset-0 bg-black/20 opacity-0 transition-opacity duration-200;
  }

  .value-card:hover::before {
    @apply opacity-100;
  }

  .value-card:hover {
    @apply -translate-y-0.5;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.3);
  }

  .value-content {
    @apply relative z-10;
  }

  .value-name {
    @apply text-xl font-bold text-white m-0;
    text-shadow: 0 2px 4px rgba(0, 0, 0, 0.3);
    word-break: break-word;
  }

  .value-meta {
    @apply text-sm text-white/80 mt-1.5 m-0;
  }

  .value-play-overlay {
    @apply absolute top-3 right-3 opacity-0 transition-opacity duration-200 z-20;
  }

  .value-card:hover .value-play-overlay {
    @apply opacity-100;
  }

  .value-play-button {
    @apply w-10 h-10 border-none rounded-full flex items-center justify-center cursor-pointer transition-transform duration-150;
    background: rgba(255, 255, 255, 0.9);
    color: #000;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2);
  }

  .value-play-button:hover {
    @apply scale-110 bg-white;
  }

  .value-play-button :global(svg) {
    @apply w-5 h-5 ml-0.5;
  }

  .list-row {
    @apply grid gap-3 px-3 py-2.5 items-center rounded-md cursor-pointer transition-colors duration-100;
    grid-template-columns: 0.5rem 1fr 2.5rem;
  }

  .list-row:hover {
    @apply bg-surface-hover;
  }

  .list-color-bar {
    @apply w-1 h-8 rounded-full;
  }

  .list-info {
    @apply flex flex-col gap-0.5 min-w-0;
  }

  .list-meta {
    @apply text-xs text-text-muted;
  }

  .list-play-btn {
    @apply w-8 h-8 flex items-center justify-center bg-transparent border-none rounded-full text-text-muted cursor-pointer transition-all duration-150 opacity-0;
  }

  .list-row:hover .list-play-btn {
    @apply opacity-100;
  }

  .list-play-btn:hover {
    @apply bg-primary text-primary-content;
  }

  .list-play-btn :global(svg) {
    @apply w-4 h-4;
  }
</style>
