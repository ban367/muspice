<!--
  @component LoudnessScanProgress
  音量の解析の進み具合（読み終わった曲数の棒と、読み終わったファイルの名前）。
  設定ウィンドウの「音量の解析」と、選んだ曲の解析の画面で使う。
-->
<script lang="ts">
  import ProgressBar from '#lib/components/ui/ProgressBar.svelte';
  import { progressPercent } from '#lib/utils/progress.js';
  import { loudnessScan } from '#lib/stores/loudnessScan.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const progress = $derived(loudnessScan.progress);
  const percent = $derived(progress ? progressPercent(progress.current, progress.total) : 0);
</script>

<div class="scan-progress" role="status">
  <ProgressBar {percent} label={m.loudnessScan.title} />
  <p class="status">
    {#if loudnessScan.isCancelling}
      {m.loudnessScan.cancelling}
    {:else if progress}
      {m.loudnessScan.progress(progress.current, progress.total)}
      {#if progress.currentFile}
        <span class="file">{progress.currentFile}</span>
      {/if}
    {:else}
      {m.loudnessScan.preparing}
    {/if}
  </p>
</div>

<style>
  @reference "../../app.css";

  .scan-progress {
    @apply mt-3;
  }

  .status {
    @apply mt-2 mb-0 text-xs text-text-muted truncate;
  }

  .file {
    @apply ml-2 text-text-dimmed;
  }
</style>
