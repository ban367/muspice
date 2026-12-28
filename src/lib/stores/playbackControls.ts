/**
 * ウィンドウの外からの再生の操作（`PlaybackControl`）の受け取り
 *
 * メニューバーの「再生」メニュー・OSのメディアキー・Dockのアイコンのメニュー・グローバルホットキー・
 * AppleScriptからの操作は、Rust側がイベントで送ってくる。操作そのものは、再生キューを持つ
 * プレーヤー（`Player.svelte`）が行う。
 *
 * AppleScriptは、アプリが起動していなくても、OSがアプリを起動して命令を渡してくる。ここで操作を
 * 受け取れるようになるまでの分は、Rust側が預かっている（ADR-186）。
 */
import { commands, events, type PlaybackControl } from '#lib/bindings.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import type { Track } from '#lib/types/models.js';
import { stopListening } from '#lib/utils/listen.js';
import { handleError } from './error.svelte.js';
import { playNow } from './player.svelte.js';

/**
 * 操作の受け取りを始める
 *
 * 操作は、届いたらすぐに行う。`run`が結果を待つもの（プレイリストの曲の取得）を返したら、その間に
 * 届いた操作は、済んでから届いた順に行う（「プレイリストを再生」の直後の「次の曲」が、前の曲に
 * 掛からないように）。
 * @param run - 操作を行う
 * @param restored - 前回の再生状態の復元が済むと解決する。それまでは、預かっている操作を受け取らない
 *   （復元した音量・キューで上書きされないように）
 * @returns 受け取りをやめる関数
 */
export function watchPlaybackControls(
  run: (control: PlaybackControl) => void | Promise<void>,
  restored: Promise<void>
): () => void {
  let stopped = false;
  /** 済むのを待っている操作（待っていなければnull） */
  let waiting: Promise<void> | null = null;

  function receive(control: PlaybackControl): void {
    const result = waiting ? waiting.then(() => run(control)) : run(control);
    if (!result) return;
    const current: Promise<void> = result
      .catch((error) => console.error('Failed to run a playback control:', error))
      .finally(() => {
        if (waiting === current) waiting = null;
      });
    waiting = current;
  }

  const listening = events.playbackControl.listen((event) => receive(event.payload));
  // 聞き始めた後に受け取る（受け取った後の操作は、イベントで届く）
  Promise.all([listening, restored])
    .then(async () => {
      if (!stopped) (await commands.takePendingPlaybackControls()).forEach(receive);
    })
    .catch((error) => console.error('Failed to subscribe to playback controls:', error));

  return () => {
    stopped = true;
    stopListening(listening);
  };
}

/** プレイリストを再生する（プレイリストの画面の「すべて再生」と同じ。画面は変えない） */
export function playPlaylist(playlistId: string): Promise<void> {
  return playFetched(commands.getPlaylistTracks(playlistId));
}

/** オートプレイリストを再生する（同上。曲は、その時の条件で求める） */
export function playSmartPlaylist(smartPlaylistId: string): Promise<void> {
  return playFetched(commands.getSmartPlaylistTracks(smartPlaylistId));
}

async function playFetched(fetching: Promise<Track[]>): Promise<void> {
  try {
    playNow(await fetching);
  } catch (error) {
    handleError(error, m.operations.fetchTracks);
  }
}
