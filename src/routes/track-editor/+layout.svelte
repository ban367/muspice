<!--
  曲の情報の編集画面のウィンドウ（`track-editor`。Rustの`open_track_editor`が開く。ADR-094）
-->
<script lang="ts">
  import { QueryClientProvider } from '@tanstack/svelte-query';
  import { Toast } from '#lib/components/ui/index.js';
  import SettingsSync from '#lib/components/SettingsSync.svelte';
  import { restoreTheme } from '#lib/utils/theme.js';
  import { restoreLanguage } from '#lib/i18n/i18n.svelte.js';
  import { createSubWindowQueryClient } from '#lib/queries/shared.js';
  import '../../app.css';

  // メインウィンドウと同じ言語・テーマで表示する
  restoreLanguage();
  restoreTheme();

  let { children } = $props();

  // 編集画面はメインウィンドウとは別のWebViewのため、独自のQueryClientを持つ
  const queryClient = createSubWindowQueryClient({ refetchOnWindowFocus: false });
</script>

<QueryClientProvider client={queryClient}>
  <!-- アクセントカラーも反映する（`restoreTheme`は、配色だけを戻す）。このウィンドウは、イベントを受け取る
       権限を持たないため（`capabilities/track-editor.json`）、開いた時の設定だけを反映する -->
  <SettingsSync live={false} />
  <Toast />
  {@render children()}
</QueryClientProvider>
