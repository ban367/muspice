<!--
  @component BackupFolderSettings
  設定の「ライブラリ」の、自動のバックアップの追加の保存先（ADR-180）の表示と変更。

  フォルダはRust側のダイアログで選ぶ（WebViewからパスを渡さない）。選ぶ・解除は、設定の「適用」を待たずに、
  すぐに反映する（ライブラリフォルダの操作と同じ）。最後に作れた日時と、作れなかった理由を出す。
-->
<script lang="ts">
  import { AUTO_BACKUP_KEEP } from '#lib/bindings.js';
  import {
    useBackupFolderQuery,
    useChooseBackupFolderMutation,
    useClearBackupFolderMutation,
    useShowBackupFolderMutation
  } from '#lib/queries/backup.js';
  import { useSettingsQuery } from '#lib/queries/settings.js';
  import { showSuccess } from '#lib/stores/error.svelte.js';
  import { formatDateTime } from '#lib/utils/format.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const statusQuery = useBackupFolderQuery();
  const settingsQuery = useSettingsQuery();
  const chooseMutation = useChooseBackupFolderMutation();
  const clearMutation = useClearBackupFolderMutation();
  const showMutation = useShowBackupFolderMutation();

  const status = $derived(statusQuery.data);
  /** 自動のバックアップがオフで、追加の保存先にも作らないか（保存した設定で決まる） */
  const isDisabled = $derived(settingsQuery.data?.autoBackup === false);
  // Finderで開く操作は、止まったドライブでは終わらないことがあるため、ほかの操作を止めない
  const isBusy = $derived(chooseMutation.isPending || clearMutation.isPending);

  // 失敗は、どれもミューテーション内でトースト通知済み
  async function clear() {
    try {
      await clearMutation.mutateAsync();
      showSuccess(m.backup.folderCleared);
    } catch {
      // 通知済み
    }
  }
</script>

<div class="backup-folder">
  <p class="setting-label">{m.backup.folderTitle}</p>
  <p class="setting-description">{m.backup.folderHint(AUTO_BACKUP_KEEP)}</p>

  {#if status}
    <div class="backup-folder-row">
      <div class="min-w-0">
        {#if status.folder}
          <p class="folder-path" title={status.folder}>{status.folder}</p>
          <p class="folder-status" role="status">
            {#if status.isRunning && status.failure?.problem !== 'notResponding'}
              {m.backup.folderRunning}
            {:else if status.lastBackupAt}
              {m.backup.folderLastBackup(formatDateTime(status.lastBackupAt))}
            {:else}
              {m.backup.folderNoBackup}
            {/if}
          </p>
          {#if isDisabled}
            <p class="folder-status">{m.backup.folderDisabled}</p>
          {:else if status.failure}
            <p class="folder-failure">
              {m.backup.folderFailure(
                m.backup.folderProblems[status.failure.problem],
                formatDateTime(status.failure.since)
              )}
            </p>
          {/if}
        {:else}
          <p class="not-set">{m.backup.folderNotSet}</p>
        {/if}
      </div>
      <div class="backup-folder-actions">
        <button
          type="button"
          class="btn-secondary text-xs"
          onclick={() => chooseMutation.mutate()}
          disabled={isBusy}
        >
          {status.folder ? m.backup.folderChange : m.backup.folderPick}
        </button>
        {#if status.folder}
          <button
            type="button"
            class="btn-secondary text-xs"
            onclick={() => showMutation.mutate()}
            disabled={showMutation.isPending}
          >
            {m.backup.folderShow}
          </button>
          <button type="button" class="btn-secondary text-xs" onclick={clear} disabled={isBusy}>
            {m.backup.folderClear}
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  @reference "../../app.css";

  .backup-folder {
    @apply mt-6;
  }

  /* 場所は長いことが多いため、操作は場所の下に並べる（音楽フォルダと同じ） */
  .backup-folder-row {
    @apply flex flex-col gap-3 mt-3 p-3 border border-border rounded-md;
  }

  .folder-path {
    @apply text-sm text-text-primary truncate m-0 font-mono;
  }

  .folder-status {
    @apply text-xs text-text-muted mt-1 m-0;
  }

  .folder-failure {
    @apply text-xs text-error-light mt-1 m-0;
  }

  .not-set {
    @apply text-sm text-text-muted m-0;
  }

  .backup-folder-actions {
    @apply flex flex-wrap gap-2;
  }
</style>
