<!--
  @component QueryState
  取得の状態（読み込み中・失敗）を出し、どちらでもなければ中身を出す。

  取得に失敗した時に、空の時の文（「ありません」「見つかりません」）を出さないために使う
  （失敗と、本当にないことを、取り違えない）。空の時の表示は、中身の側で書く。
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { toErrorMessage } from '#lib/stores/error.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 読み込み中か */
    loading: boolean;
    /** 取得の失敗（失敗していなければ、null・undefined） */
    error?: unknown;
    children: Snippet;
  }

  let { loading, error = null, children }: Props = $props();
</script>

{#if loading}
  <div class="query-state">{m.common.loading}</div>
{:else if error !== null && error !== undefined}
  <div class="query-state" role="alert">
    <h2>{m.common.loadFailed}</h2>
    <p>{toErrorMessage(error)}</p>
  </div>
{:else}
  {@render children()}
{/if}

<style>
  @reference "../../../app.css";

  .query-state {
    @apply flex-1 h-full flex flex-col items-center justify-center text-text-muted text-center p-8;
  }

  .query-state h2 {
    @apply m-0 mb-2 text-2xl text-text-secondary;
  }

  .query-state p {
    @apply m-0 text-text-dimmed;
  }
</style>
