<script lang="ts">
  import { QueryClientProvider } from '@tanstack/svelte-query';
  import { Toast } from '#lib/components/ui/index.js';
  import SettingsSync from '#lib/components/SettingsSync.svelte';
  import { restoreTheme } from '#lib/utils/theme.js';
  import { restoreLanguage } from '#lib/i18n/i18n.svelte.js';
  import { createSubWindowQueryClient } from '#lib/queries/shared.js';
  import '../../app.css';

  // 設定を読み込むまでの間も、前回の言語・テーマで表示する
  restoreLanguage();
  restoreTheme();

  let { children } = $props();

  // 設定ウィンドウはメインウィンドウとは別のWebViewのため、独自のQueryClientを持つ
  const queryClient = createSubWindowQueryClient({ refetchOnWindowFocus: true });
</script>

<QueryClientProvider client={queryClient}>
  <!-- 保存済みの言語・テーマ・アクセントカラーを反映し、ほかのウィンドウで保存した設定（メインウィンドウの
       サウンドのパネル・プレーヤーのメニュー）を、キャッシュへ反映する。設定画面は、そのうちメインウィンドウで
       変える項目だけを、編集中の設定へ取り込む（`SETTINGS_EDITED_IN_MAIN_WINDOW`。「適用」で古い値に戻さない） -->
  <SettingsSync />
  <Toast />
  <div class="settings-layout">
    {@render children()}
  </div>
</QueryClientProvider>

<style>
  @reference "../../app.css";

  .settings-layout {
    @apply h-screen bg-base-100 text-text-primary overflow-hidden;
  }
</style>
