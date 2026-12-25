<!--
  @component MiniPlayer
  ミニプレーヤー（メインウィンドウの小さな表示）。アルバムアート・曲名・基本の操作だけを出し、
  お気に入り・評価・シャッフル・リピート・音量は、ポインタを置いた時と、キーボードで中へ移った時に
  出す（`extra`。見えない間も、キーボードと読み上げでは、いつもたどれる。ADR-182）。

  ウィンドウの大きさは`miniPlayer`（`set_mini_player`）が変える。この部品は、ウィンドウいっぱいに
  重ねて表示する（下では、通常の画面とプレーヤーが動き続ける。再生の制御はそちらが持つ）。
-->
<script lang="ts">
  import { player } from '#lib/stores/player.svelte.js';
  import { formatDuration } from '#lib/utils/format.js';
  import {
    seekPlayback,
    skipToNextTrack,
    skipToPreviousTrack,
    togglePlayback
  } from '#lib/stores/playback.svelte.js';
  import { miniPlayer } from '#lib/stores/miniPlayer.svelte.js';
  import { albumArtUrl } from '#lib/utils/albumArt.js';
  import { ratioAt } from '#lib/utils/sliderBar.js';
  import AlbumArt from './AlbumArt.svelte';
  import CurrentTrackMarks from './CurrentTrackMarks.svelte';
  import MarqueeText from './MarqueeText.svelte';
  import RepeatButton from './RepeatButton.svelte';
  import ShuffleButton from './ShuffleButton.svelte';
  import VolumeControl from './VolumeControl.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  const track = $derived(player.currentTrack);

  /**
   * キーボードで中へ移っているか（隠している操作を出す）
   *
   * 押した時のフォーカスでは出さない（ポインタを離した後も、出たままになるため）。CSSの
   * `:has(:focus-visible)`は、フォーカスが移っても描き直されないことがあるため、使わない。
   */
  let hasKeyboardFocus = $state(false);

  /** 進行バーを押した位置へ移る */
  function seekTo(event: MouseEvent) {
    if (player.duration <= 0) return;
    seekPlayback(ratioAt(event.currentTarget as HTMLElement, event.clientX) * player.duration);
  }

  function handleProgressKeydown(event: KeyboardEvent) {
    // Cmd/Ctrl+矢印は、ウィンドウ全体のショートカット（前へ・次へ・音量。`Player.svelte`）に任せる
    if (event.metaKey || event.ctrlKey) return;
    if (event.key === 'ArrowLeft') seekPlayback(player.currentTime - 5);
    else if (event.key === 'ArrowRight') seekPlayback(player.currentTime + 5);
  }
</script>

<section
  class={['mini-player', { 'keyboard-focus': hasKeyboardFocus }]}
  aria-label={m.miniPlayer.title}
  onfocusin={(event) => (hasKeyboardFocus = (event.target as Element).matches(':focus-visible'))}
  onfocusout={() => (hasKeyboardFocus = false)}
>
  <div class="art">
    <AlbumArt
      src={track ? albumArtUrl(track.id) : null}
      alt={m.common.albumArt}
      rounded="md"
      placeholderType="music"
    />
  </div>

  <div class="body">
    <div class="header">
      <div class="titles">
        {#if track}
          <MarqueeText text={track.title || track.fileName} class="mini-title" />
          <!-- アーティスト名と、お気に入り・評価を、同じ場所で入れ替える -->
          <div class="subline">
            <div class="artist">
              <MarqueeText text={track.artist || m.common.unknownArtist} class="mini-artist" />
            </div>
            <div class="extra marks">
              <CurrentTrackMarks {track} size="small" />
            </div>
          </div>
        {:else}
          <span class="mini-title">{m.player.noTrack}</span>
        {/if}
      </div>
      <div class="window-buttons">
        <button
          type="button"
          class={['icon-button', { active: miniPlayer.alwaysOnTop }]}
          onclick={() => miniPlayer.setAlwaysOnTop(!miniPlayer.alwaysOnTop)}
          title={m.miniPlayer.alwaysOnTop}
          aria-label={m.miniPlayer.alwaysOnTop}
          aria-pressed={miniPlayer.alwaysOnTop}
        >
          <svg
            xmlns="http://www.w3.org/2000/svg"
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="currentColor"
          >
            <path d="M16 12V4h1V2H7v2h1v8l-2 2v2h5.2v6h1.6v-6H18v-2l-2-2z" />
          </svg>
        </button>
        <button
          type="button"
          class="icon-button"
          onclick={() => miniPlayer.exit()}
          title={m.miniPlayer.exitTitle}
          aria-label={m.miniPlayer.exit}
        >
          <svg
            xmlns="http://www.w3.org/2000/svg"
            width="14"
            height="14"
            fill="none"
            viewBox="0 0 24 24"
            stroke="currentColor"
          >
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="2"
              d="M4 8V4m0 0h4M4 4l5 5m11-1V4m0 0h-4m4 0l-5 5M4 16v4m0 0h4m-4 0l5-5m11 5l-5-5m5 5v-4m0 4h-4"
            />
          </svg>
        </button>
      </div>
    </div>

    <div class="controls">
      <button
        type="button"
        class="icon-button"
        onclick={skipToPreviousTrack}
        disabled={!track}
        title={m.player.previous}
        aria-label={m.player.previous}
      >
        <Icon name="previous" size={18} />
      </button>
      <button
        type="button"
        class="icon-button play"
        onclick={togglePlayback}
        disabled={!track}
        title={player.isPlaying ? m.player.pause : m.player.play}
        aria-label={player.isPlaying ? m.player.pause : m.player.play}
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          width="20"
          height="20"
          viewBox="0 0 24 24"
          fill="currentColor"
        >
          <path d={player.isPlaying ? 'M6 19h4V5H6v14zm8-14v14h4V5h-4z' : 'M8 5v14l11-7z'} />
        </svg>
      </button>
      <button
        type="button"
        class="icon-button"
        onclick={skipToNextTrack}
        disabled={!track}
        title={m.player.next}
        aria-label={m.player.next}
      >
        <Icon name="next" size={18} />
      </button>
      <div class="extra modes">
        <ShuffleButton small />
        <RepeatButton small />
      </div>
      <div class="extra volume">
        <VolumeControl />
      </div>
    </div>

    <div class="timeline">
      <span class="time">{formatDuration(player.currentTime, '0:00')}</span>
      <div
        class="progress"
        role="slider"
        aria-label={m.player.seek}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(player.progress)}
        tabindex="0"
        onclick={seekTo}
        onkeydown={handleProgressKeydown}
      >
        <div class="progress-fill" style="width: {player.progress}%"></div>
      </div>
      <span class="time">{formatDuration(player.duration, '0:00')}</span>
    </div>
  </div>
</section>

<style>
  @reference "../../app.css";

  /* ウィンドウいっぱいに重ねる（通常の画面・プレーヤー・右サイドバーより手前） */
  .mini-player {
    /* 音量のバーのドラッグで、曲名・時間の文字を選択しない */
    @apply fixed inset-0 flex items-center gap-3 p-3 bg-base-200 text-text-primary select-none;
    z-index: 60;
  }

  .art {
    @apply h-full aspect-square shrink-0 rounded-md overflow-hidden bg-base-300;
    max-height: 6.5rem;
  }

  .body {
    @apply flex-1 min-w-0 h-full flex flex-col justify-between;
  }

  .header {
    @apply flex items-start gap-2;
  }

  .titles {
    @apply flex-1 min-w-0;
  }

  :global(.mini-title) {
    @apply text-sm font-semibold text-text-primary;
  }

  :global(.mini-artist) {
    @apply text-xs text-text-secondary;
  }

  /* アーティスト名と、お気に入り・評価を重ねて置く（入れ替えても、ほかの位置が動かない） */
  .subline {
    @apply grid items-center;
  }

  .subline > * {
    @apply min-w-0;
    grid-area: 1 / 1;
  }

  .artist {
    @apply transition-opacity duration-150;
  }

  /* 普段は隠す操作（場所は空けておき、出した時に、ほかの位置が動かない） */
  .extra {
    @apply opacity-0 transition-opacity duration-150;
  }

  /* ポインタを置いた時と、キーボードで中へ移った時に出す。`:active`は、音量のバーを押したまま
     ウィンドウの外へ出た間も、出しておくため */
  .mini-player:is(:hover, :active, .keyboard-focus) .extra {
    @apply opacity-100;
  }

  .mini-player:is(:hover, :active, .keyboard-focus) .artist {
    /* 見えない間も重なっているため、下のお気に入り・評価を押せるようにする */
    @apply opacity-0 pointer-events-none;
  }

  .window-buttons {
    @apply flex items-center gap-0.5 shrink-0;
  }

  .controls {
    @apply flex items-center gap-1;
  }

  .modes {
    @apply flex items-center ml-1;
  }

  .volume {
    @apply flex justify-end flex-1 min-w-0;
  }

  .icon-button {
    @apply flex items-center justify-center p-1.5 bg-transparent border-none rounded-full text-text-secondary cursor-pointer transition-colors;
  }

  .icon-button:hover:not(:disabled) {
    @apply bg-surface-active text-text-primary;
  }

  .icon-button:disabled {
    @apply opacity-30 cursor-not-allowed;
  }

  .icon-button.active {
    @apply text-primary;
  }

  .icon-button.play {
    @apply bg-text-primary text-base-100 mx-1;
  }

  .icon-button.play:hover:not(:disabled) {
    @apply bg-text-primary text-base-100 opacity-90;
  }

  .timeline {
    @apply flex items-center gap-2;
  }

  .time {
    @apply text-[0.7rem] leading-none text-text-muted tabular-nums whitespace-nowrap;
  }

  .progress {
    @apply relative h-1.5 flex-1 min-w-0 rounded-full bg-base-400 cursor-pointer overflow-hidden;
  }

  .progress-fill {
    @apply h-full bg-primary;
  }
</style>
