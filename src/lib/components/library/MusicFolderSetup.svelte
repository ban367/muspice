<!--
  @component MusicFolderSetup
  ライブラリが空の画面の、音楽フォルダ（新しい曲を置く宛先）の案内。

  音楽フォルダは、起動時に用意する（初めは、OSの音楽フォルダの中の`Muspice`。ADR-139）。その場所と、
  曲を足す方法を出す。「フォルダを変更...」では、音楽を置いているフォルダ（Rust側のダイアログ）を、すぐに
  音楽フォルダにする（ライブラリが空のため、置き換えの確認は出ない）。中の曲の読み込みは、
  インポートダイアログに表示する（`importer.setMusicFolder`）。既定の音楽フォルダを用意できなかった場合は、
  フォルダを選ぶよう案内する。
-->
<script lang="ts">
  import { useMusicFolderQuery } from '#lib/queries/musicFolder.js';
  import { importer } from '#lib/stores/importer.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const musicFolderQuery = useMusicFolderQuery();
  const info = $derived(musicFolderQuery.data);
</script>

{#if info}
  <div class="music-folder-setup">
    {#if info.folder}
      <p class="setup-title">{m.musicFolder.emptyFolder(info.folder.path)}</p>
      <p class="setup-hint">{m.musicFolder.emptyFolderHint}</p>
    {:else}
      <p class="setup-title">{m.musicFolder.notReady}</p>
    {/if}
    <div class="setup-actions">
      <button
        type="button"
        class={info.folder ? 'btn-secondary' : 'btn-primary'}
        onclick={() => importer.setMusicFolder('pick')}
        disabled={importer.isImporting}
      >
        {info.folder ? m.musicFolder.change : m.musicFolder.pick}
      </button>
    </div>
  </div>
{/if}

<style>
  @reference "../../../app.css";

  .music-folder-setup {
    @apply mt-8 w-full max-w-md p-5 rounded-lg border border-border bg-base-200 text-left;
  }

  .setup-title {
    @apply m-0 text-sm font-medium text-text-primary;
  }

  .setup-hint {
    @apply mt-1 mb-0 text-xs text-text-muted;
  }

  .setup-actions {
    @apply flex flex-wrap gap-2 mt-4;
  }
</style>
