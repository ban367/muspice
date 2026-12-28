<!--
  @component RepeatButton
  リピート（オフ → 全曲 → 1曲）を切り替えるボタン（プレーヤー・ミニプレーヤー）。
-->
<script lang="ts">
  import { player, toggleRepeat } from '#lib/stores/player.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 余白を詰めるか（ミニプレーヤー） */
    small?: boolean;
  }

  let { small = false }: Props = $props();

  /** 矢印の輪（1曲リピートでは、中に「1」を足す） */
  const LOOP = 'M7 7h10v3l4-4-4-4v3H5v6h2V7zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2v4z';
  const ONE = 'M12 12v4h-1v-3h-1v-1h2z';
</script>

<button
  type="button"
  class={['control-button', { active: player.repeatMode !== 'off', small }]}
  onclick={toggleRepeat}
  title={m.player.repeatTitle(m.player.repeatModes[player.repeatMode])}
  aria-label={m.player.repeat(m.player.repeatModes[player.repeatMode])}
>
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width="18"
    height="18"
    viewBox="0 0 24 24"
    fill="currentColor"
  >
    <path d={player.repeatMode === 'one' ? LOOP + ONE : LOOP} />
  </svg>
  {#if player.repeatMode === 'one'}
    <span class="absolute bottom-0.5 right-0.5 text-[0.5rem] font-bold">1</span>
  {/if}
</button>
