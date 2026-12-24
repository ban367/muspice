<script lang="ts">
  /**
   * アイコン（24×24の枠。色は、文字の色（`currentColor`））
   *
   * 形は、名前（`name`。`#lib/utils/icons`の表）か、形そのもの（`shape`。画面ごとの表が持つ形）で渡す。
   * 大きさは、`class`（`w-4 h-4`など）か`size`（px）で決める。飾りとして描く（読み上げない）ため、
   * 意味は、置く側のボタンの`aria-label`などで伝える。
   */
  import type { ClassValue } from 'svelte/elements';
  import { ICONS, type IconName, type IconShape } from '#lib/utils/icons.js';

  type Props = ({ name: IconName; shape?: undefined } | { name?: undefined; shape: IconShape }) & {
    class?: ClassValue;
    /** 幅と高さ（px。省略時は、`class`や置く側のスタイルで決める） */
    size?: number;
    /** 線の太さ（線で描く形だけ。省略時は2） */
    strokeWidth?: number;
    /** 線で描く形の、中も塗るか（お気に入りのハートなど、オンの印） */
    filled?: boolean;
  };
  const { name, shape, class: className, size, strokeWidth = 2, filled = false }: Props = $props();

  const icon = $derived<IconShape>(shape ?? ICONS[name]);
</script>

<svg
  xmlns="http://www.w3.org/2000/svg"
  class={className}
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={icon.solid || filled ? 'currentColor' : 'none'}
  stroke={icon.solid ? undefined : 'currentColor'}
  stroke-width={icon.solid ? undefined : strokeWidth}
  stroke-linecap={icon.rounded ? 'round' : undefined}
  stroke-linejoin={icon.rounded ? 'round' : undefined}
  aria-hidden="true"
>
  {#each icon.paths ?? [] as d (d)}
    <path {d} />
  {/each}
  {#each icon.circles ?? [] as [cx, cy, r] (`${cx},${cy},${r}`)}
    <circle {cx} {cy} {r} />
  {/each}
  {#each icon.rects ?? [] as [x, y, width, height, rx] (`${x},${y}`)}
    <rect {x} {y} {width} {height} {rx} />
  {/each}
</svg>
