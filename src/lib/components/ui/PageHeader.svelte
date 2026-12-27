<script lang="ts">
  /**
   * ページの見出し（アイコン・画面の名前・説明・右側の操作）
   *
   * ライブラリの画面は、`screen`に画面のIDを渡す（名前とアイコンは、`#lib/utils/libraryNav`の表から
   * 取る）。ほかの画面は、`title`と`icon`を渡す。
   */
  import type { Snippet } from 'svelte';
  import type { IconShape } from '#lib/utils/icons.js';
  import { libraryScreen, type LibraryScreenId } from '#lib/utils/libraryNav.js';
  import Icon from './Icon.svelte';

  type Props = (
    | { screen: LibraryScreenId; title?: undefined; icon?: undefined }
    | { screen?: undefined; title: string; icon: IconShape }
  ) & {
    /** 名前の下に出す説明 */
    description?: Snippet;
    /** 名前の後ろに並べるもの（曲数・ボタンなど） */
    children?: Snippet;
  };
  const { screen, title, icon, description, children }: Props = $props();

  const shown = $derived(
    screen
      ? { title: libraryScreen(screen).label(), icon: libraryScreen(screen).icon }
      : { title, icon }
  );
</script>

<div class="page-header">
  <Icon shape={shown.icon} class="w-6 h-6 text-primary shrink-0" />
  {#if description}
    <div class="min-w-0 flex-[1_1_16rem]">
      <h1 class="page-title">{shown.title}</h1>
      <p class="page-description">{@render description()}</p>
    </div>
  {:else}
    <h1 class="page-title">{shown.title}</h1>
  {/if}
  {@render children?.()}
</div>

<style>
  @reference "../../../app.css";

  /* 幅が狭い時は、右側の操作（検索欄など）を次の行へ送る */
  .page-header {
    @apply flex flex-wrap items-center gap-x-3 gap-y-2 p-4 border-b border-border;
  }

  .page-title {
    @apply text-xl font-bold text-text-primary m-0;
  }

  .page-description {
    @apply mt-1 mb-0 text-xs text-text-muted;
  }
</style>
