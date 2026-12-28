<!--
  @component TagWriteHistory
  直近のタグの書き込みの一覧（タグの一括ツールの「直近の書き込み」のタブ。ADR-178）。

  1曲の編集・複数の曲の編集・タグの一括ツールでの書き込み（直近の10回）を、新しい順に出し、
  「元に戻す」で、書き込む前の値に戻す。元に戻した操作も一覧に入る（もう一度「元に戻す」で、やり直せる）。
-->
<script lang="ts">
  import { useQueryClient } from '@tanstack/svelte-query';
  import { useTagWriteHistoryQuery } from '#lib/queries/tagHistory.js';
  import { toErrorMessage } from '#lib/stores/error.svelte.js';
  import { tagUndo } from '#lib/stores/tagUndo.svelte.js';
  import { formatDateTime } from '#lib/utils/format.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const queryClient = useQueryClient();
  const historyQuery = useTagWriteHistoryQuery();
</script>

<p class="hint">{m.tagUndo.hint}</p>

{#if historyQuery.isPending}
  <p class="empty-message" role="status">{m.common.loading}</p>
{:else if historyQuery.isError}
  <div class="message-error" role="alert">{toErrorMessage(historyQuery.error)}</div>
{:else if historyQuery.data.length === 0}
  <p class="empty-message">{m.tagUndo.empty}</p>
{:else}
  <ul class="history-list" aria-label={m.tagTools.tabs.history}>
    {#each historyQuery.data as write (write.id)}
      {const date = $derived(formatDateTime(write.createdAt))}
      <li class="history-item">
        <div class="flex-1 min-w-0">
          <p class="history-title">
            <span>{m.tagUndo.kinds[write.kind]}</span>
            <time class="history-date" datetime={write.createdAt}>{date}</time>
          </p>
          <p class="history-detail" title={write.firstFileName}>
            {m.tagUndo.tracks(write.firstFileName, write.trackCount)}
          </p>
          {#if write.fields.length > 0}
            <p class="history-fields">
              {m.tagUndo.fields(write.fields.map((field) => m.fields[field]))}
            </p>
          {/if}
        </div>
        <button
          type="button"
          class="btn-secondary text-xs shrink-0"
          onclick={() => tagUndo.undo(queryClient, write.id)}
          disabled={tagUndo.isRunning}
          aria-label={m.tagUndo.undoWrite(date)}
        >
          {m.common.undo}
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  @reference "../../app.css";

  .hint {
    @apply mt-0 mb-3;
  }

  .empty-message {
    @apply text-sm text-text-muted p-4 border border-dashed border-border rounded-md m-0;
  }

  .history-list {
    @apply list-none m-0 p-0 max-h-96 overflow-y-auto border border-border rounded-md divide-y divide-border;
  }

  .history-item {
    @apply flex items-center gap-3 px-3 py-2;
  }

  .history-title {
    @apply flex items-baseline gap-2 text-sm text-text-primary m-0;
  }

  .history-date {
    @apply text-xs text-text-muted;
  }

  .history-detail {
    @apply text-xs text-text-secondary truncate mt-0.5 m-0;
  }

  .history-fields {
    @apply text-xs text-text-muted mt-0.5 m-0;
  }
</style>
