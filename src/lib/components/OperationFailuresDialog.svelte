<!--
  @component OperationFailuresDialog
  一部が失敗した処理（ファイルの整理・タグの一括ツール・曲とファイルの削除・評価・
  「このアプリで開く」）の結果。
  できた数と、失敗した曲・理由の一覧を、閉じるまで出す（通知は数秒で消え、理由を読めないため。#537）。
-->
<script lang="ts">
  import { Modal } from '#lib/components/ui/index.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    title: string;
    /** 結果の要約（できた数と、できなかった数） */
    summary: string;
    /** 失敗した曲と理由（`場所: 理由`の形） */
    errors: string[];
    onClose: () => void;
  }

  let { title, summary, errors, onClose }: Props = $props();
</script>

<Modal open {onClose} {title} class="max-w-2xl">
  <p class="summary" role="status">{summary}</p>
  {#if errors.length > 0}
    <p class="list-label">{m.operationFailures.listLabel(errors.length)}</p>
    <ul class="failure-list">
      {#each errors as error, i (i)}
        <li class="failure-item">{error}</li>
      {/each}
    </ul>
  {/if}

  {#snippet footer()}
    <button type="button" class="btn-primary" onclick={onClose} data-autofocus>
      {m.common.close}
    </button>
  {/snippet}
</Modal>

<style>
  @reference "../../app.css";

  .summary {
    @apply text-sm text-text-primary m-0 mb-4;
  }

  .list-label {
    @apply text-xs text-text-muted m-0 mb-2;
  }

  /* 失敗が多い時は、一覧の中でスクロールする */
  .failure-list {
    @apply list-none m-0 p-0 max-h-72 overflow-y-auto border border-border rounded-md divide-y divide-border;
  }

  .failure-item {
    @apply px-3 py-2 text-xs text-text-secondary break-all;
  }
</style>
