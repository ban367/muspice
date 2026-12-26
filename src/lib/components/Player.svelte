<script lang="ts">
  import { idSetOf } from '#lib/utils/collections.js';
  import {
    VOLUME_STEP,
    changeVolume,
    player,
    toggleAiShuffle,
    toggleMute,
    toggleRepeat,
    toggleShuffle
  } from '#lib/stores/player.svelte.js';
  import { formatDuration } from '#lib/utils/format.js';
  import {
    createPlaybackController,
    type PlaybackController
  } from '#lib/stores/playback.svelte.js';
  import { useQueryClient } from '@tanstack/svelte-query';
  import { useSettingsQuery } from '#lib/queries/settings.js';
  import { useSmartPlaylistsQuery } from '#lib/queries/smartPlaylists.js';
  import { resolveAutoDjSource, watchAutoDj } from '#lib/stores/autoDj.svelte.js';
  import { watchAiShuffle } from '#lib/stores/aiShuffle.svelte.js';
  import PlaybackAidsMenu from './PlaybackAidsMenu.svelte';
  import RepeatButton from './RepeatButton.svelte';
  import ShuffleButton from './ShuffleButton.svelte';
  import VolumeControl from './VolumeControl.svelte';
  import { miniPlayer } from '#lib/stores/miniPlayer.svelte.js';
  import { useFavoriteTracksQuery, useSetFavoriteMutation } from '#lib/queries/tracks.js';
  import type { PlaybackControl } from '#lib/bindings.js';
  import {
    playPlaylist,
    playSmartPlaylist,
    watchPlaybackControls
  } from '#lib/stores/playbackControls.js';
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { ui } from '#lib/stores/ui.svelte.js';
  import AlbumArt from './AlbumArt.svelte';
  import { albumArtUrl } from '#lib/utils/albumArt.js';
  import { isGlobalShortcutBlocked } from '#lib/utils/globalShortcuts.js';
  import { ratioAt } from '#lib/utils/sliderBar.js';
  import MarqueeText from './MarqueeText.svelte';
  import ContextMenu from './ContextMenu.svelte';
  import FavoriteButton from './library/FavoriteButton.svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  let progressBar = $state<HTMLElement>();
  let isDraggingProgress = $state(false);

  // 再生の制御（エンジンの操作・キュー遷移・リピート・イコライザの設定の送信）はコントローラーに委ねる
  let playback: PlaybackController | null = null;

  // 再生の設定（サウンドのパネル・設定ウィンドウで変えると更新される。音量の正規化・クロスフェード・
  // 出力デバイスは、保存した時点でRust側が再生エンジンへ伝える）
  const settingsQuery = useSettingsQuery();
  // Auto DJの曲の元がオートプレイリストかを見分ける（設定はIDだけを持つ）
  const smartPlaylistsQuery = useSmartPlaylistsQuery();
  // 再生回数・スキップ回数を記録した時に、曲の一覧・再生履歴のキャッシュへ反映する
  const queryClient = useQueryClient();

  onMount(() => {
    const controller = createPlaybackController({
      gapless: () => settingsQuery.data?.gaplessPlayback ?? true,
      crossfadeSeconds: () =>
        settingsQuery.data?.crossfadeEnabled ? settingsQuery.data.crossfadeSeconds : 0,
      queryClient
    });
    playback = controller;
    // Auto DJ（再生キューの最後の曲になったら、曲を足す）
    const stopAutoDj = watchAutoDj({
      enabled: () => settingsQuery.data?.autoDj ?? false,
      source: () =>
        resolveAutoDjSource(
          settingsQuery.data?.autoDjPlaylistId ?? null,
          smartPlaylistsQuery.data?.map((smartPlaylist) => smartPlaylist.id)
        ),
      queryClient
    });
    // AIシャッフル（曲が始まるたびに、選び方に合う曲を次に足す）
    const stopAiShuffle = watchAiShuffle();

    // メニューバーの「再生」メニューと、OSのメディアキー・コントロールセンター・AppleScriptなどからの操作
    const stopControls = watchPlaybackControls(handlePlaybackControl, controller.restored);

    return () => {
      stopControls();
      stopAutoDj();
      stopAiShuffle();
      controller.destroy();
      playback = null;
    };
  });

  // 再生中トラックのアルバムアート
  const currentArtUrl = $derived(albumArtUrl(player.currentTrack?.id));

  // 再生中の曲がお気に入りかどうか。再生キューの曲は、キューに入れた時点の内容のため、
  // お気に入りの一覧（変更のたびに取り直される）から調べる
  const favoritesQuery = useFavoriteTracksQuery();
  const favoriteIds = $derived(idSetOf(favoritesQuery.data ?? []));
  // メニューバーのアイコンのメニューからの、お気に入りの切り替え
  const setFavoriteMutation = useSetFavoriteMutation();

  /**
   * 進行バーの位置へシーク
   */
  function seekTo(clientX: number) {
    if (!progressBar || !player.duration) return;
    playback?.seek(ratioAt(progressBar, clientX) * player.duration);
  }

  function startDraggingProgress() {
    isDraggingProgress = true;
    playback?.setScrubbing(true);
  }

  function onDragProgress(event: MouseEvent) {
    if (isDraggingProgress) seekTo(event.clientX);
  }

  function stopDraggingProgress() {
    if (!isDraggingProgress) return;
    isDraggingProgress = false;
    playback?.setScrubbing(false);
  }

  /**
   * メニューバーの「再生」メニューと、OSのメディアキー・コントロールセンター・AppleScriptなどからの
   * 操作を行う（ウィンドウの中のキー操作と同じ動き）
   * @returns 済むまで、続く操作を待たせるもの（なければundefined）
   */
  function handlePlaybackControl(control: PlaybackControl): void | Promise<void> {
    switch (control.type) {
      case 'toggle':
        void playback?.togglePlayPause();
        break;
      case 'play':
        if (!player.isPlaying) void playback?.togglePlayPause();
        break;
      case 'pause':
        if (player.isPlaying) void playback?.togglePlayPause();
        break;
      case 'next':
        playback?.next();
        break;
      case 'previous':
        playback?.previous();
        break;
      case 'seek':
        if (control.position !== null) playback?.seek(control.position);
        break;
      case 'volumeUp':
        changeVolume(VOLUME_STEP);
        break;
      case 'volumeDown':
        changeVolume(-VOLUME_STEP);
        break;
      case 'setVolume':
        player.volume = control.percent / 100;
        break;
      case 'toggleMute':
        toggleMute();
        break;
      case 'toggleShuffle':
        toggleShuffle();
        break;
      case 'toggleRepeat':
        toggleRepeat();
        break;
      case 'setFavorite':
        // 届くまでに次の曲へ移ることがあるため、再生中の曲ではなく、操作した曲を変える
        setFavoriteMutation.mutate({ trackIds: [control.trackId], favorite: control.favorite });
        break;
      case 'playPlaylist':
        return playPlaylist(control.playlistId);
      case 'playSmartPlaylist':
        return playSmartPlaylist(control.smartPlaylistId);
    }
  }

  /**
   * 再生中の曲を、一覧の中で表示する（その行までスクロールして選ぶ）
   *
   * 開いている画面の一覧にその曲があればそこで、なければ全曲の一覧へ移動して表示する。
   */
  /** 再生中の曲の右クリックのメニュー（曲の一覧と同じメニュー。アルバム・アーティストへの移動など） */
  let trackMenu = $state<{ x: number; y: number } | null>(null);

  function openTrackMenu(event: MouseEvent) {
    event.preventDefault();
    if (player.currentTrack) trackMenu = { x: event.clientX, y: event.clientY };
  }

  async function revealCurrentTrack() {
    const track = player.currentTrack;
    if (!track) return;
    // Now Playingの画面を開いていたら、一覧が見えるように閉じる
    ui.isNowPlayingOpen = false;
    ui.revealTrackId = track.id;
    // 開いている画面の一覧（`TrackList`）が、その曲を見つければ受け取る
    await tick();
    if (ui.revealTrackId !== null && page.url.pathname !== '/library/songs') {
      await goto(resolve('library/songs'));
    }
  }

  /**
   * グローバルキーボードショートカットを処理
   *
   * フォーカスのある要素がキーを使う場合（入力欄・ボタン・メニューなど）は行わない（`isGlobalShortcutBlocked`）
   */
  function handleGlobalKeydown(event: KeyboardEvent) {
    const target = event.target instanceof HTMLElement ? event.target : null;
    if (isGlobalShortcutBlocked(event, target)) return;

    const withModifier = event.ctrlKey || event.metaKey;
    const plain = !event.ctrlKey && !event.metaKey && !event.altKey;

    switch (event.code) {
      case 'Space':
        event.preventDefault();
        void playback?.togglePlayPause();
        break;
      case 'ArrowLeft':
        if (withModifier) {
          event.preventDefault();
          playback?.previous();
        }
        break;
      case 'ArrowRight':
        if (withModifier) {
          event.preventDefault();
          playback?.next();
        }
        break;
      case 'ArrowUp':
        if (withModifier) {
          event.preventDefault();
          changeVolume(VOLUME_STEP);
        }
        break;
      case 'ArrowDown':
        if (withModifier) {
          event.preventDefault();
          changeVolume(-VOLUME_STEP);
        }
        break;
      case 'KeyL':
        if (withModifier) {
          event.preventDefault();
          void revealCurrentTrack();
        }
        break;
      case 'KeyM':
        if (plain) {
          event.preventDefault();
          toggleMute();
        }
        break;
      case 'KeyS':
        if (plain) {
          event.preventDefault();
          toggleShuffle();
        }
        break;
      case 'KeyR':
        if (plain) {
          event.preventDefault();
          toggleRepeat();
        }
        break;
    }
  }
</script>

<svelte:window
  onmousemove={onDragProgress}
  onmouseup={stopDraggingProgress}
  onkeydown={handleGlobalKeydown}
/>

<!-- プレイヤーUI -->
<div class="player-container">
  {#if player.currentTrack}
    <!-- トラック情報 -->
    <div class="flex items-center gap-3 min-w-0">
      <!-- アルバムアートのクリックで、Now Playingの画面（大きなアルバムアートと歌詞）を開閉する -->
      <button
        type="button"
        class="album-art"
        onclick={() => (ui.isNowPlayingOpen = !ui.isNowPlayingOpen)}
        title={ui.isNowPlayingOpen ? m.nowPlaying.close : m.nowPlaying.open}
        aria-label={ui.isNowPlayingOpen ? m.nowPlaying.close : m.nowPlaying.open}
        aria-pressed={ui.isNowPlayingOpen}
      >
        <AlbumArt src={currentArtUrl} alt={m.common.albumArt} placeholderType="music" />
      </button>
      <!-- 曲の情報のクリックで、再生中の曲を一覧で表示する。右クリックで曲のメニューを開く -->
      <button
        type="button"
        class="track-info"
        onclick={revealCurrentTrack}
        oncontextmenu={openTrackMenu}
        title={m.player.revealCurrentTrack}
      >
        <div class="min-w-0">
          <MarqueeText
            text={player.currentTrack.title || player.currentTrack.fileName}
            class="text-sm font-semibold mb-0.5"
          />
          <MarqueeText
            text={`${player.currentTrack.artist || m.common.unknownArtist}${player.currentTrack.album ? ' • ' + player.currentTrack.album : ''}`}
            class="text-xs text-text-secondary"
          />
        </div>
      </button>
      <FavoriteButton
        trackId={player.currentTrack.id}
        isFavorite={favoriteIds.has(player.currentTrack.id)}
        size="medium"
      />
    </div>

    <!-- 再生コントロール -->
    <div class="flex flex-col items-center gap-2">
      <!-- 再生ボタンを真ん中に置き、左右にほかのボタンを並べる（左右のボタンの数は違う） -->
      <div class="controls-row">
        <div class="controls-side justify-end">
          <button
            class={['control-button', { active: player.isAiShuffleEnabled }]}
            onclick={toggleAiShuffle}
            title={m.player.aiShuffleTitle}
            aria-label={m.player.aiShuffle}
            aria-pressed={player.isAiShuffleEnabled}
          >
            <Icon name="sparkles" size={18} />
          </button>

          <ShuffleButton />

          <button
            class="control-button"
            onclick={() => playback?.previous()}
            disabled={!player.hasPreviousTrack}
            title={m.player.previousTitle}
            aria-label={m.player.previous}
          >
            <Icon name="previous" size={20} />
          </button>
        </div>

        <button
          class="play-pause-button"
          onclick={() => playback?.togglePlayPause()}
          title={player.isPlaying ? m.player.pauseTitle : m.player.playTitle}
          aria-label={player.isPlaying ? m.player.pause : m.player.play}
        >
          {#if player.isPlaying}
            <svg
              xmlns="http://www.w3.org/2000/svg"
              width="28"
              height="28"
              viewBox="0 0 24 24"
              fill="currentColor"
            >
              <rect x="6" y="4" width="4" height="16" />
              <rect x="14" y="4" width="4" height="16" />
            </svg>
          {:else}
            <Icon name="play" size={28} />
          {/if}
        </button>

        <div class="controls-side justify-start">
          <button
            class="control-button"
            onclick={() => playback?.next()}
            disabled={!player.hasNextTrack}
            title={m.player.nextTitle}
            aria-label={m.player.next}
          >
            <Icon name="next" size={20} />
          </button>

          <RepeatButton />
        </div>
      </div>

      <!-- 進行バー -->
      <div class="flex items-center gap-2 w-full max-w-[600px]">
        <span class="text-[0.7rem] text-text-secondary min-w-[35px] text-center">
          {formatDuration(player.currentTime, '0:00')}
        </span>
        <div
          bind:this={progressBar}
          class="progress-bar-base flex-1"
          role="slider"
          aria-label={m.player.seek}
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={player.progress}
          tabindex="0"
          onclick={(e) => seekTo(e.clientX)}
          onkeydown={(e) => {
            // Cmd/Ctrl+矢印は、ウィンドウ全体のショートカット（前へ・次へ・音量）に任せる
            if (e.metaKey || e.ctrlKey) return;
            if (e.key === 'ArrowLeft') {
              playback?.seekBy(-5);
            } else if (e.key === 'ArrowRight') {
              playback?.seekBy(5);
            }
          }}
          onmousedown={startDraggingProgress}
        >
          <div class="progress-fill-base" style="width: {player.progress}%"></div>
          <div class="progress-handle" style="left: {player.progress}%"></div>
        </div>
        <span class="text-[0.7rem] text-text-secondary min-w-[35px] text-center">
          {formatDuration(player.duration, '0:00')}
        </span>
      </div>
    </div>

    <!-- 右側コントロール -->
    <div class="flex items-center justify-end gap-3">
      <PlaybackAidsMenu />
      <button
        class="control-button small"
        onclick={() => miniPlayer.toggle()}
        title={m.miniPlayer.enter}
        aria-label={m.miniPlayer.enter}
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          width="18"
          height="18"
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
        >
          <path
            stroke-linecap="round"
            stroke-linejoin="round"
            stroke-width="2"
            d="M4 5h16a1 1 0 011 1v12a1 1 0 01-1 1H4a1 1 0 01-1-1V6a1 1 0 011-1zm8 7h7v5h-7z"
          />
        </svg>
      </button>
      <VolumeControl />
    </div>
  {:else}
    <div class="col-span-3 flex items-center justify-center gap-3 text-text-dimmed py-4">
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width="24"
        height="24"
        viewBox="0 0 24 24"
        fill="currentColor"
        class="opacity-50"
      >
        <path
          d="M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3h-6z"
        />
      </svg>
      <span>{m.player.noTrack}</span>
    </div>
  {/if}
</div>

{#if trackMenu && player.currentTrack}
  <ContextMenu
    x={trackMenu.x}
    y={trackMenu.y}
    track={player.currentTrack}
    onClose={() => (trackMenu = null)}
  />
{/if}

<style>
  @reference "../../app.css";

  /* プレイヤーコンテナ */
  /* 高さは固定する（曲がある時・ない時で変えない。サイドバーなどが、同じ高さだけ下を空ける） */
  .player-container {
    @apply fixed bottom-0 left-0 right-0 z-50 h-player-height
           px-6 py-3 grid items-center gap-4
           border-t border-border text-text-primary
           grid-cols-(--grid-player) bg-linear-to-t from-base-100 to-base-300
           shadow-[0_-4px_20px_rgba(0,0,0,0.5)];
  }

  /* アルバムアート */
  /* 曲の情報（クリックで、再生中の曲を一覧で表示する） */
  .track-info {
    @apply flex items-center gap-3 min-w-0 p-0 bg-transparent border-none text-left text-inherit cursor-pointer rounded-md;
  }

  .album-art {
    @apply w-14 h-14 p-0 border-none rounded-md overflow-hidden shrink-0 bg-base-300 cursor-pointer transition-opacity;
  }

  .album-art:hover {
    @apply opacity-80;
  }

  /* 再生ボタンの行（再生ボタンを真ん中にし、左右のまとまりを、それぞれ再生ボタンの側へ寄せる） */
  .controls-row {
    @apply grid items-center gap-3;
    grid-template-columns: 1fr auto 1fr;
  }

  .controls-side {
    @apply flex items-center gap-3;
  }

  /* 再生/一時停止ボタン（背景と反対の色: ダークでは白地に黒、ライトでは黒地に白） */
  .play-pause-button {
    @apply bg-text-primary text-base-100 p-2.5 rounded-full cursor-pointer
           flex items-center justify-center transition-transform duration-150 border-none;
  }

  .play-pause-button:hover {
    @apply scale-105;
  }
</style>
