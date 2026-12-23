<script lang="ts">
  /**
   * 線で描くアイコン（24×24の枠。サイドバーの項目・ページの見出し）
   *
   * 形は、`#lib/utils/libraryNav`の表に置く。色は、文字の色（`currentColor`）。
   */
  import type { NavIconShape } from '#lib/utils/libraryNav.js';

  interface Props {
    icon: NavIconShape;
    class?: string;
  }
  const { icon, class: className = '' }: Props = $props();
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  class={className}
  fill="none"
  viewBox="0 0 24 24"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap={icon.rounded ? 'round' : undefined}
  stroke-linejoin={icon.rounded ? 'round' : undefined}
  aria-hidden="true"
>
  {#each icon.paths as d (d)}
    <path {d} />
  {/each}
  {#each icon.circles ?? [] as [cx, cy, r] (`${cx},${cy},${r}`)}
    <circle {cx} {cy} {r} />
  {/each}
</svg>
