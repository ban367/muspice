<!--
  @component ShuffleButton
  シャッフルを切り替えるボタン（プレーヤー・ミニプレーヤー）。
-->
<script lang="ts">
  import { player, toggleShuffle } from '#lib/stores/player.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 余白を詰めるか（ミニプレーヤー） */
    small?: boolean;
  }

  let { small = false }: Props = $props();
</script>

<button
  type="button"
  class={['control-button', { active: player.isShuffleEnabled, small }]}
  onclick={toggleShuffle}
  title={m.player.shuffleTitle}
  aria-label={m.player.shuffle}
  aria-pressed={player.isShuffleEnabled}
>
  <svg
    xmlns="http://www.w3.org/2000/svg"
    width="18"
    height="18"
    viewBox="0 0 24 24"
    fill="currentColor"
  >
    <path
      d="M10.59 9.17L5.41 4 4 5.41l5.17 5.17 1.42-1.41zM14.5 4l2.04 2.04L4 18.59 5.41 20 17.96 7.46 20 9.5V4h-5.5zm.33 9.41l-1.41 1.41 3.13 3.13L14.5 20H20v-5.5l-2.04 2.04-3.13-3.13z"
    />
  </svg>
</button>
