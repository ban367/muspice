<!--
  @component DeviceTagDifferences
  デバイス側で変えられたタグの一覧（デバイスのページの「同期」タブに出す。ADR-195）。

  - 行のチェックボックスと「すべて選択」で、Macの曲へ反映する曲を選ぶ（Shift+クリックで、前に押した行から
    まとめて付け外しする）
  - 選んだ行の、違う項目のMacとデバイスの値を、一覧の横に並べて出す（幅が足りない時は、一覧の下）。
    選ぶまでは、先頭の曲の内容を出す

  高さは、置いた所の残りを使う（足りない時は、最小の高さで止める）。曲が多い（デバイスで全曲のタグを
  直した）場合もあるため、一覧は`VirtualList`で描画する。
-->
<script lang="ts">
  import { tick } from 'svelte';
  import type { SvelteSet } from 'svelte/reactivity';
  import type { DeviceTagDifference } from '#lib/types/models.js';
  import { VirtualList } from '#lib/components/ui/index.js';
  import { tagDifferenceRows, tagDifferenceTitle, trackIdsBetween } from '#lib/utils/deviceTags.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    differences: DeviceTagDifference[];
    /** チェックした曲のID（このコンポーネントが書き換える） */
    selectedIds: SvelteSet<string>;
  }

  let { differences, selectedIds }: Props = $props();

  /** 行の高さ（px） */
  const ROW_HEIGHT = 52;

  const detailId = $props.id();

  /** 内容を出す曲（選ぶまで・一覧から消えた時は、先頭の曲） */
  let activeId = $state<string | null>(null);
  let detailElement = $state<HTMLElement>();
  /** Shift+クリックの範囲の起点（最後にチェックを変えた曲） */
  let anchorId: string | null = null;

  const messages = $derived(m.devices.tagDifferences);
  const active = $derived(differences.find((item) => item.trackId === activeId) ?? differences[0]);
  const selectedCount = $derived(
    differences.filter((item) => selectedIds.has(item.trackId)).length
  );

  function setSelected(trackIds: string[], isSelected: boolean) {
    for (const id of trackIds) {
      if (isSelected) selectedIds.add(id);
      else selectedIds.delete(id);
    }
  }

  function toggleTrack(event: MouseEvent & { currentTarget: HTMLInputElement }, trackId: string) {
    const trackIds = event.shiftKey ? trackIdsBetween(differences, anchorId, trackId) : [trackId];
    setSelected(trackIds, event.currentTarget.checked);
    anchorId = trackId;
  }

  function toggleAll(event: Event & { currentTarget: HTMLInputElement }) {
    setSelected(
      differences.map((item) => item.trackId),
      event.currentTarget.checked
    );
    anchorId = null;
  }

  /** 曲の内容を出す（一覧の下に出る時のために、見える位置まで動かす） */
  async function showDetail(trackId: string) {
    activeId = trackId;
    await tick();
    detailElement?.scrollTo({ top: 0 });
    detailElement?.scrollIntoView({ block: 'nearest' });
  }

  /** 違う項目の名前（行の2段目） */
  const fieldNames = (difference: DeviceTagDifference) =>
    m.tagUndo.fields(tagDifferenceRows(difference).map((row) => m.fields[row.field]));
</script>

{#snippet value(text: string | null)}
  {#if text === null}
    <span class="no-value">{messages.noValue}</span>
  {:else}
    {text}
  {/if}
{/snippet}

<section class="tag-differences" aria-labelledby="{detailId}-title">
  <h2 id="{detailId}-title" class="title">{messages.title}</h2>
  <p class="hint mb-2">{messages.hint}</p>

  <div class="toolbar">
    <label class="select-all">
      <input
        type="checkbox"
        class="w-4 h-4"
        checked={selectedCount === differences.length}
        indeterminate={selectedCount > 0 && selectedCount < differences.length}
        onchange={toggleAll}
      />
      {messages.selectAll}
    </label>
    <span class="text-sm text-text-muted" role="status">
      {messages.selectedCount(selectedCount, differences.length)}
    </span>
  </div>

  <div class="columns">
    <div class="list">
      <VirtualList
        items={differences}
        getKey={(item) => item.trackId}
        estimatedRowHeight={ROW_HEIGHT}
        role="list"
        aria-labelledby="{detailId}-title"
      >
        {#snippet row(item)}
          {const title = $derived(tagDifferenceTitle(item))}
          {const isActive = $derived(item.trackId === active?.trackId)}
          <div role="listitem" class={['row', { active: isActive }]} style="height: {ROW_HEIGHT}px">
            <label class="row-check">
              <input
                type="checkbox"
                class="w-4 h-4"
                checked={selectedIds.has(item.trackId)}
                onclick={(event) => toggleTrack(event, item.trackId)}
                aria-label={messages.selectTrack(title)}
              />
            </label>
            <button
              type="button"
              class="row-body"
              aria-current={isActive ? 'true' : undefined}
              aria-controls={detailId}
              onclick={() => showDetail(item.trackId)}
            >
              <span class="row-line">
                <span class="row-title">{title}</span>
                {#if item.artist}
                  <span class="row-artist">{item.artist}</span>
                {/if}
              </span>
              <span class="row-line">
                <span class="row-fields">{fieldNames(item)}</span>
                {#if item.libraryChanged}
                  <span class="badge">{messages.libraryChanged}</span>
                {/if}
              </span>
            </button>
          </div>
        {/snippet}
      </VirtualList>
    </div>

    {#if active}
      <!-- 選んだ曲の、違う項目 -->
      <div
        bind:this={detailElement}
        id={detailId}
        class="detail"
        role="region"
        aria-label={tagDifferenceTitle(active)}
      >
        <p class="detail-title">
          {tagDifferenceTitle(active)}
          <span class="detail-path">{active.devicePath}</span>
        </p>
        {#if active.libraryChanged}
          <p class="hint mb-2">{messages.libraryChangedHint}</p>
        {/if}
        {#if active.lostBySync && !selectedIds.has(active.trackId)}
          <p class="hint mb-2">{messages.lostHint}</p>
        {/if}
        <table class="values">
          <thead>
            <tr>
              <th scope="col">{messages.field}</th>
              <th scope="col">{messages.library}</th>
              <th scope="col">{messages.device}</th>
            </tr>
          </thead>
          <tbody>
            {#each tagDifferenceRows(active) as row (row.field)}
              <tr>
                <th scope="row">{m.fields[row.field]}</th>
                <td><div class="cell">{@render value(row.library)}</div></td>
                <td class="device"><div class="cell">{@render value(row.device)}</div></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
</section>

<style>
  @reference "../../app.css";

  /* 置いた所の残りの高さを使う。横に並べるかは、画面でなく、この部品の幅で決める（左右のサイドバーの
     開閉で、幅が変わるため） */
  .tag-differences {
    @apply flex-1 flex flex-col;
    container-type: inline-size;
  }

  .columns {
    @apply flex-1 grid gap-3;
    grid-template-rows: minmax(13rem, 1fr) auto;
  }

  @container (min-width: 44rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      grid-template-rows: minmax(13rem, 1fr);
    }

    /* 一覧と同じ高さで止め、中でスクロールする */
    .columns .detail {
      @apply overflow-y-auto;
      contain: size;
    }
  }

  .title {
    @apply m-0 mb-1 text-sm font-semibold text-text-primary;
  }

  .toolbar {
    @apply flex items-center justify-between gap-3 px-3 py-2;
  }

  .select-all {
    @apply flex items-center gap-3 text-sm text-text-secondary cursor-pointer;
  }

  /* Shift+クリックで、行の文字を選択しない */
  .list {
    @apply min-h-0 select-none border border-border rounded-md overflow-hidden;
    contain: size;
  }

  .row {
    @apply flex items-stretch border-b border-border;
  }

  .row:hover {
    @apply bg-base-300;
  }

  .row.active {
    @apply bg-primary/15;
  }

  /* チェックを付ける範囲を広げる（行の左の端まで） */
  .row-check {
    @apply flex items-center px-3 cursor-pointer;
  }

  .row-body {
    @apply flex flex-1 flex-col justify-center gap-0.5 min-w-0 pr-3 text-left cursor-pointer;
  }

  .row-line {
    @apply flex items-baseline gap-2 min-w-0;
  }

  .row-title {
    @apply truncate text-sm font-medium text-text-primary;
  }

  .row-artist {
    @apply truncate text-xs text-text-muted;
  }

  .row-fields {
    @apply flex-1 truncate text-xs text-text-secondary;
  }

  .badge {
    @apply flex-shrink-0 px-1.5 text-xs text-warning bg-warning/20 rounded;
  }

  .detail {
    @apply p-3 bg-base-200 rounded-md;
  }

  .detail-title {
    @apply m-0 mb-2 text-sm font-semibold text-text-primary;
  }

  .detail-path {
    @apply block text-xs font-normal font-mono text-text-muted break-all;
  }

  .values {
    @apply w-full text-sm border-collapse table-fixed;
  }

  .values th {
    @apply py-1 pr-3 text-left align-top text-xs font-semibold text-text-muted;
  }

  .values th:first-child {
    @apply w-36;
  }

  .values td {
    @apply py-1 pr-3 align-top text-text-secondary;
  }

  .values td.device {
    @apply text-text-primary font-medium;
  }

  /* 歌詞などの長い値は、中でスクロールする */
  .cell {
    @apply max-h-32 overflow-y-auto whitespace-pre-wrap break-words;
  }

  .no-value {
    @apply font-normal text-text-dimmed;
  }
</style>
