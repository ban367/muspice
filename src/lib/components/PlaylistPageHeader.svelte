<!--
  @component PlaylistPageHeader
  プレイリスト・オートプレイリストの画面の見出し（アイコン・名前・曲数と合計時間・説明・操作のボタン）。

  2つの画面（`playlists/[id]`・`smart-playlists/[id]`）は、別の枠組み（ADR-127）だが、見出しの
  見た目は同じにする。操作のボタンは、呼ぶ側が`actions`に並べる（クラスは、ここで決める）:
  `btn-play-all`（すべて再生）、`btn-action`（文字のボタン）、`btn-round`（アイコンのボタン。削除は
  `btn-delete`も付ける）、アイコンは`icon-play`・`icon-action`。
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import PlaylistIcon from './PlaylistIcon.svelte';
  import { formatTotalDuration } from '#lib/utils/format.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    name: string;
    description?: string | null;
    trackCount: number;
    /** 曲の長さの合計（秒） */
    duration: number;
    /** オートプレイリストか（アイコンと色を変えて見分ける） */
    smart?: boolean;
    /** 説明の下に出すもの（オートプレイリストの条件の説明） */
    details?: Snippet;
    /** 操作のボタン */
    actions: Snippet;
    /** 操作のボタンの下に出す、曲の一覧の検索とフィルタ（`TrackNarrowingControls`） */
    search?: Snippet;
  }

  let {
    name,
    description = null,
    trackCount,
    duration,
    smart = false,
    details,
    actions,
    search
  }: Props = $props();
</script>

<div class="playlist-header">
  <div class="playlist-info">
    <div class={['playlist-icon playlist-tile', { smart }]}>
      <PlaylistIcon {smart} class="w-10 h-10 text-white" />
    </div>
    <div class="playlist-details">
      <h1 class="playlist-title">{name}</h1>
      <p class="playlist-meta">
        {m.common.trackCountAndDuration(trackCount, formatTotalDuration(duration))}
      </p>
      {#if description}
        <p class="playlist-description">{description}</p>
      {/if}
      {@render details?.()}
    </div>
  </div>
  <div class="playlist-side">
    <div class="playlist-actions">
      {@render actions()}
    </div>
    {#if search}
      <div class="playlist-search">{@render search()}</div>
    {/if}
  </div>
</div>

<style>
  @reference "../../app.css";

  /* 幅が狭い時（右サイドバーのパネルを並べている時など）は、操作と検索欄を次の行へ送る */
  .playlist-header {
    @apply flex flex-wrap items-center justify-between gap-4 p-6 rounded-lg mb-4;
    background: linear-gradient(135deg, var(--color-base-200) 0%, var(--color-base-300) 100%);
  }

  .playlist-info {
    @apply flex flex-[1_1_14rem] items-center gap-4 min-w-0;
  }

  .playlist-icon {
    @apply w-20 h-20 shrink-0 flex items-center justify-center rounded-lg;
  }

  .playlist-details {
    @apply flex flex-col gap-1 min-w-0;
  }

  .playlist-title {
    @apply m-0 text-2xl font-bold text-text-primary;
  }

  .playlist-meta {
    @apply m-0 text-sm text-text-muted;
  }

  /* 説明（長い場合は、3行までにする） */
  .playlist-description {
    @apply m-0 text-sm text-text-secondary whitespace-pre-line break-words;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }

  .playlist-side {
    @apply flex flex-col gap-2 ml-auto max-w-full;
    min-width: min(20rem, 100%);
  }

  .playlist-actions {
    @apply flex flex-wrap items-center justify-end gap-2;
  }

  /* 幅はボタンの並びに合わせる（検索欄は、フォーカスすると広がる。それで次の行へ送られないように） */
  .playlist-search {
    @apply flex w-0 min-w-full;
  }

  /* 操作のボタン（呼ぶ側が`actions`に並べる） */
  .playlist-actions :global(.btn-play-all) {
    @apply flex items-center gap-2 px-6 py-3 bg-success text-white border-none rounded-full text-sm font-semibold cursor-pointer transition-all;
  }

  .playlist-actions :global(.btn-play-all:hover:not(:disabled)) {
    @apply bg-success/80 scale-102;
  }

  .playlist-actions :global(.btn-play-all:disabled),
  .playlist-actions :global(.btn-action:disabled),
  .playlist-actions :global(.btn-round:disabled) {
    @apply opacity-50 cursor-not-allowed;
  }

  .playlist-actions :global(.btn-action) {
    @apply h-10 px-4 bg-transparent border border-border rounded-full text-sm text-text-secondary cursor-pointer transition-colors whitespace-nowrap;
  }

  .playlist-actions :global(.btn-action:hover:not(:disabled)) {
    @apply bg-surface-hover text-text-primary;
  }

  .playlist-actions :global(.btn-round) {
    @apply flex items-center justify-center w-10 h-10 p-0 bg-transparent border border-border rounded-full text-text-muted cursor-pointer transition-all;
  }

  .playlist-actions :global(.btn-round:hover:not(:disabled)) {
    @apply bg-surface-hover text-text-primary;
  }

  .playlist-actions :global(.btn-round.btn-delete:hover) {
    @apply bg-error/10 border-error text-error;
  }

  .playlist-actions :global(.icon-play),
  .playlist-actions :global(.icon-action) {
    @apply w-5 h-5;
  }
</style>
