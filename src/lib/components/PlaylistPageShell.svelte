<!--
  @component PlaylistPageShell
  プレイリスト・オートプレイリストの画面の枠（読み込み中・見つからない時の表示と、見出しの下の一覧の場所）。

  曲がない時の表示は、呼ぶ側が`empty-playlist`のクラスで置く（文は、`hint`のクラスで小さくする）。
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { resolve } from '$app/paths';
  import QueryState from './ui/QueryState.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    loading: boolean;
    /** 一覧の取得の失敗（失敗していなければ、null・undefined。「見つかりません」と取り違えない） */
    error?: unknown;
    /** 見つからない時に出す文（見つかった時はnull） */
    notFound: { title: string; hint: string } | null;
    /** 見出し（`PlaylistPageHeader`） */
    header: Snippet;
    /** 曲の一覧（スクロールは、一覧の中で行う） */
    children: Snippet;
  }

  let { loading, error = null, notFound, header, children }: Props = $props();
</script>

<div class="playlist-detail-page">
  <QueryState {loading} {error}>
    {#if notFound}
      <div class="no-selection">
        <h2>{notFound.title}</h2>
        <p>{notFound.hint}</p>
        <a href={resolve('playlists')} class="back-link">{m.playlists.backToList}</a>
      </div>
    {:else}
      {@render header()}
      <div class="track-list">
        {@render children()}
      </div>
    {/if}
  </QueryState>
</div>

<style>
  @reference "../../app.css";

  .playlist-detail-page {
    @apply h-full flex flex-col;
  }

  .no-selection {
    @apply flex-1 flex flex-col items-center justify-center text-text-muted text-center p-8;
  }

  .no-selection h2 {
    @apply m-0 mb-2 text-2xl text-text-secondary;
  }

  .no-selection p {
    @apply m-0 text-text-dimmed;
  }

  .back-link {
    @apply mt-4 text-primary hover:underline;
  }

  /* 曲の一覧（スクロールは一覧の中で行う） */
  .track-list {
    @apply flex-1 min-h-0;
  }

  /* 曲がない時の表示（呼ぶ側が置く） */
  .track-list :global(.empty-playlist) {
    @apply flex flex-col items-center justify-center py-16 text-center text-text-muted;
  }

  .track-list :global(.empty-playlist p) {
    @apply m-1;
  }

  .track-list :global(.empty-playlist .hint) {
    @apply text-sm text-text-dimmed;
  }
</style>
