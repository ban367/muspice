<!--
  @component SearchBox
  一覧の検索欄（ライブラリの見出し・曲の一覧の見出しで使う）。
  検索語は呼び出し側が持つ（入力のたびに`onInput`で渡し、`value`で返してもらう）。
  メニューバーの「検索」（⌘F）は、この欄へ移る（`stores/menuCommands.ts`）。画面に1つだけ置く。
-->
<script lang="ts">
  import { Icon } from '#lib/components/ui/index.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    value: string;
    onInput?: (value: string) => void;
    onClear?: () => void;
    /** 欄に出す文（省略時は「検索...」） */
    placeholder?: string;
  }

  let { value, onInput, onClear, placeholder }: Props = $props();
</script>

<div class="search-box">
  <Icon name="search" class="absolute left-3 w-4 h-4 text-text-dimmed" />
  <input
    type="text"
    data-library-search
    placeholder={placeholder ?? m.library.search}
    aria-label={placeholder ?? m.library.search}
    {value}
    oninput={(event) => onInput?.(event.currentTarget.value)}
    class="search-input"
  />
  {#if value}
    <button
      type="button"
      onclick={() => onClear?.()}
      class="search-clear"
      aria-label={m.library.clearSearch}
    >
      ✕
    </button>
  {/if}
</div>

<style>
  @reference "../../../app.css";

  .search-box {
    @apply relative flex items-center min-w-0;
  }

  .search-input {
    @apply w-56 min-w-0 py-2 pl-9 pr-8 bg-base-400 border border-border rounded-md text-sm text-text-primary transition-all duration-200;
  }

  .search-input:focus {
    @apply outline-none border-primary w-72;
  }

  .search-input::placeholder {
    @apply text-text-dimmed;
  }

  .search-clear {
    @apply absolute right-2 p-1 text-text-dimmed hover:text-text-primary bg-transparent border-none cursor-pointer;
  }
</style>
