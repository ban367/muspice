<!--
  @component VolumeControl
  ミュートのボタンと音量のバー（プレーヤー・ミニプレーヤー）。音量は`player.volume`をそのまま使う。
  狭い所では、バーが縮む。
-->
<script lang="ts">
  import { VOLUME_STEP, changeVolume, player, toggleMute } from '#lib/stores/player.svelte.js';
  import { ratioAt } from '#lib/utils/sliderBar.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  /** スピーカーの形（ミュート・小さい音量・大きい音量） */
  const MUTED_ICON =
    'M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51C20.63 14.91 21 13.5 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3L3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06c1.38-.31 2.63-.95 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4L9.91 6.09 12 8.18V4z';
  const LOW_ICON =
    'M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02z';
  const HIGH_ICON =
    'M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02zM14 3.23v2.06c2.89.86 5 3.54 5 6.71s-2.11 5.85-5 6.71v2.06c4.01-.91 7-4.49 7-8.77s-2.99-7.86-7-8.77z';

  const isMuted = $derived(player.volume === 0);

  let volumeBar = $state<HTMLElement>();
  let isDragging = $state(false);

  /** 音量バーの位置に音量を合わせる */
  function setVolumeAt(clientX: number) {
    if (volumeBar) player.volume = ratioAt(volumeBar, clientX);
  }

  function handleKeydown(event: KeyboardEvent) {
    // Cmd/Ctrl+矢印は、ウィンドウ全体のショートカット（前へ・次へ・音量。`Player.svelte`）に任せる
    if (event.metaKey || event.ctrlKey) return;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowDown') {
      changeVolume(-VOLUME_STEP);
    } else if (event.key === 'ArrowRight' || event.key === 'ArrowUp') {
      changeVolume(VOLUME_STEP);
    }
  }
</script>

<svelte:window
  onmousemove={(event) => {
    if (isDragging) setVolumeAt(event.clientX);
  }}
  onmouseup={() => (isDragging = false)}
/>

<div class="volume-control">
  <button
    type="button"
    class="control-button small"
    onclick={toggleMute}
    title={isMuted ? m.player.unmuteTitle : m.player.muteTitle}
    aria-label={isMuted ? m.player.unmute : m.player.mute}
  >
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="currentColor"
    >
      <path d={isMuted ? MUTED_ICON : player.volume < 0.5 ? LOW_ICON : HIGH_ICON} />
    </svg>
  </button>
  <div
    bind:this={volumeBar}
    class="volume-bar"
    role="slider"
    title={m.player.volumeTitle}
    aria-label={m.player.volume}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(player.volume * 100)}
    tabindex="0"
    onclick={(event) => setVolumeAt(event.clientX)}
    onkeydown={handleKeydown}
    onmousedown={() => (isDragging = true)}
  >
    <div class="progress-fill-base" style="width: {player.volume * 100}%"></div>
    <div class="progress-handle" style="left: {player.volume * 100}%"></div>
  </div>
</div>

<style>
  @reference "../../app.css";

  .volume-control {
    @apply flex items-center gap-2 min-w-0;
  }

  .volume-bar {
    @apply w-20 min-w-8 h-1 bg-progress-bg rounded-full relative cursor-pointer;
  }

  .volume-bar:hover .progress-fill-base {
    @apply bg-secondary;
  }

  .volume-bar:hover .progress-handle {
    @apply opacity-100;
  }
</style>
