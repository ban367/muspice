<!--
  @component KeyCaps
  キーの組み合わせを、キーの形で並べる（設定のグローバルホットキー・キーボードショートカットの一覧）。
-->
<script lang="ts">
  interface Props {
    /** キーの名前か記号（押す順） */
    keys: readonly string[];
    /** キーの間に置く文字（省略すると、置かない） */
    separator?: string;
  }

  let { keys, separator }: Props = $props();
</script>

<span class="key-caps">
  {#each keys as key, index (index)}
    {#if separator && index > 0}<span class="text-text-dimmed">{separator}</span>{/if}<kbd>
      {key}
    </kbd>
  {/each}
</span>

<style>
  @reference "../../../app.css";

  .key-caps {
    @apply inline-flex items-center gap-1 whitespace-nowrap;
  }

  kbd {
    @apply px-1.5 py-0.5 bg-base-400 border border-border rounded text-xs text-text-primary;
    font-family: inherit;
  }
</style>
