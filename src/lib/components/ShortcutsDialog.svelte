<!--
  @component ShortcutsDialog
  使えるキーの一覧（メニューバーの「ヘルプ」→「キーボードショートカット」から開く。ADR-184）。
  キーの定義は`#lib/utils/keyboardShortcuts`。グローバルホットキーは、設定の今の割り当てを出す。
-->
<script lang="ts">
  import { useGlobalShortcutsQuery, useSettingsQuery } from '#lib/queries/settings.js';
  import { ui } from '#lib/stores/ui.svelte.js';
  import { KeyCaps, Modal } from '#lib/components/ui/index.js';
  import { shortcutKeySymbols } from '#lib/utils/globalShortcut.js';
  import { SHORTCUT_GROUPS, type ShortcutEntry } from '#lib/utils/keyboardShortcuts.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const settingsQuery = useSettingsQuery();
  // OSに登録できているかは、開いた時に調べる
  const globalShortcutsQuery = useGlobalShortcutsQuery(() => ui.isShortcutsDialogOpen);

  const isGlobalEnabled = $derived(settingsQuery.data?.globalShortcuts ?? false);
  const assignedGlobals = $derived(
    (globalShortcutsQuery.data ?? []).flatMap(({ action, shortcut, registered }) =>
      shortcut === null ? [] : [{ action, keys: shortcutKeySymbols(shortcut), registered }]
    )
  );

  function close() {
    ui.isShortcutsDialogOpen = false;
  }

  /** 表示する組み合わせ（続きのキーは、最初と最後だけ） */
  function shownCombos({ combos, isRange }: ShortcutEntry): (readonly string[])[] {
    return isRange ? [combos[0], combos[combos.length - 1]] : [...combos];
  }
</script>

<Modal open={ui.isShortcutsDialogOpen} onClose={close} title={m.shortcuts.title} class="max-w-4xl">
  <div class="groups">
    {#each SHORTCUT_GROUPS as group (group.id)}
      <section class="group">
        <h4 class="group-title">{m.shortcuts.groups[group.id]}</h4>
        <dl class="entries">
          {#each group.entries as entry (entry.id)}
            <div class="entry">
              <dt>{m.shortcuts.items[entry.id]}</dt>
              <dd>
                {#each shownCombos(entry) as keys, index (index)}
                  {#if index > 0}
                    <span class="joint">
                      {entry.isRange ? m.shortcuts.rangeTo : m.shortcuts.or}
                    </span>
                  {/if}
                  <KeyCaps {keys} />
                {/each}
              </dd>
            </div>
          {/each}
        </dl>
        {#if group.id === 'playback'}
          <p class="note">{m.shortcuts.note}</p>
        {/if}
      </section>
    {/each}

    <section class="group">
      <h4 class="group-title">{m.shortcuts.globalGroup}</h4>
      {#if !isGlobalEnabled}
        <p class="note">{m.shortcuts.globalDisabled}</p>
      {:else if assignedGlobals.length > 0}
        <dl class="entries">
          {#each assignedGlobals as { action, keys, registered } (action)}
            <div class="entry">
              <dt>
                {m.settings.globalShortcutActions[action]}
                {#if !registered}
                  <span class="block text-xs text-warning">
                    {m.settings.globalShortcutUnavailable}
                  </span>
                {/if}
              </dt>
              <dd><KeyCaps {keys} /></dd>
            </div>
          {/each}
        </dl>
      {:else if globalShortcutsQuery.isSuccess}
        <p class="note">{m.shortcuts.globalNone}</p>
      {/if}
    </section>
  </div>
</Modal>

<style>
  @reference "../../app.css";

  /* 幅があれば2段に分ける（まとまりの途中では分けない） */
  .groups {
    column-width: 22rem;
    column-gap: 2.5rem;
  }

  .group {
    @apply mb-6 break-inside-avoid;
  }

  .group-title {
    @apply m-0 mb-2 text-sm font-semibold text-text-primary;
  }

  .entries {
    @apply m-0;
  }

  .entry {
    @apply flex items-center justify-between gap-4 py-1 text-sm;
  }

  .entry dt {
    @apply text-text-secondary;
  }

  .entry dd {
    @apply m-0 flex shrink-0 items-center gap-1;
  }

  .joint {
    @apply text-xs text-text-dimmed;
  }

  .note {
    @apply m-0 mt-1 text-xs text-text-muted;
  }
</style>
