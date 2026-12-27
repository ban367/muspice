/**
 * メニューバーの、メインウィンドウで行う操作（Rustの`MenuCommand`。ADR-109）
 *
 * Rust側のメニュー（`menu.rs`）が送る操作を、メインウィンドウの画面で行う。メニューのキー（⌘N・⌘Fなど）は、
 * 入力欄にフォーカスがあってもメニューが受け取るため、ダイアログ（`<dialog>`）を開いている間・
 * 曲の情報の編集画面を開いている間は何もしない。
 */

import { tick } from 'svelte';
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { events, type MenuCommand } from '#lib/bindings.js';
import { miniPlayer } from '#lib/stores/miniPlayer.svelte.js';
import { smartPlaylistDialog } from '#lib/stores/smartPlaylist.svelte.js';
import { ui } from '#lib/stores/ui.svelte.js';
import type { Track } from '#lib/types/models.js';
import { isGlobalShortcutBlocked } from '#lib/utils/globalShortcuts.js';
import { editTracks, runFileLocationAction } from '#lib/utils/trackActions.js';
import { reportError } from '#lib/utils/errorLog.js';
import { artistsOf, goToAlbum, goToArtist } from '#lib/utils/libraryReveal.js';
import { stopListening } from '#lib/utils/listen.js';

/** 画面の部品が受け持つ操作（部品を表示している間だけ、`provideMenuCommand`で登録する） */
interface ProvidedCommands {
  newPlaylist: () => unknown;
  reloadLibrary: () => unknown;
  /** 選んでいる曲（空でない）に、評価を付ける */
  setRating: (tracks: readonly Track[], rating: number) => unknown;
}

const providers: Partial<ProvidedCommands> = {};

/** 一覧の検索欄に付ける印（`SearchBox`の入力欄） */
export const LIBRARY_SEARCH_ATTRIBUTE = 'data-library-search';

/**
 * 操作を受け持つ部品を登録する（新規プレイリストはサイドバーのプレイリストの一覧、ライブラリの再読み込みと
 * 評価はメインウィンドウのレイアウト（曲のキャッシュを持つ））
 *
 * @returns 登録を外す関数（部品を閉じる時に呼ぶ）
 */
export function provideMenuCommand<T extends keyof ProvidedCommands>(
  type: T,
  run: ProvidedCommands[T]
): () => void {
  providers[type] = run;
  return () => {
    if (providers[type] === run) delete providers[type];
  };
}

/** メニューの操作の受け取りを始める（メインウィンドウのレイアウトで1回呼ぶ。戻り値で終える） */
export function watchMenuCommands(): () => void {
  const listening = events.menuCommand.listen(({ payload }) => {
    runMenuCommand(payload).catch((error) => reportError(error, 'Menu command failed'));
  });
  return () => stopListening(listening);
}

/**
 * ダイアログ・編集画面を開いていて、メニューの操作を受け付けない時
 *
 * メニューバーの項目のうち、メインウィンドウでダイアログを開く・表示を切り替えるもの（インポート・
 * About・ミニプレーヤー）も、これを見る（開いているダイアログの上に、別のダイアログを重ねない）。
 */
export function isMenuBlocked(): boolean {
  return ui.isTrackEditorOpen || document.querySelector('dialog[open]') !== null;
}

/** メニューの操作を行う */
export async function runMenuCommand(command: MenuCommand): Promise<void> {
  if (isMenuBlocked()) return;
  switch (command.type) {
    case 'newPlaylist':
      await showNormalView();
      await providers.newPlaylist?.();
      break;
    case 'newSmartPlaylist':
      await showNormalView();
      smartPlaylistDialog.openNew();
      break;
    case 'find':
      await showNormalView();
      await focusLibrarySearch();
      break;
    case 'editTrackInfo':
      await editSelectedTracks();
      break;
    case 'showInFinder':
      await showSelectedTrackInFinder();
      break;
    case 'goToAlbum':
    case 'goToArtist':
      await goToSelectedTrackGroup(command.type);
      break;
    case 'setRating':
      await rateSelectedTracks(command.rating);
      break;
    case 'reloadLibrary':
      await providers.reloadLibrary?.();
      break;
    case 'showShortcuts':
      await showNormalView();
      ui.isShortcutsDialogOpen = true;
      break;
  }
}

/** ミニプレーヤーの間は、通常の表示に戻す（入力欄・ダイアログを、小さな表示に出さない） */
async function showNormalView(): Promise<void> {
  if (miniPlayer.isActive) await miniPlayer.exit();
}

/**
 * 一覧で選んでいる曲（`followSelectedTrack`で一覧が出している曲。選んでいなければ空）
 *
 * ミニプレーヤーの間は、選んでいる曲が見えないため、空にする。
 */
export function selectedTracks(): readonly Track[] {
  const selected = ui.selectedTrack;
  if (miniPlayer.isActive || selected === null || selected.count === 0) return [];
  return selected.tracks ?? [selected.track];
}

/** 「曲の情報を編集...」: 選んでいる曲（一覧の順）の編集画面を開く（右クリックのメニューと同じ操作） */
async function editSelectedTracks(): Promise<void> {
  // 1曲の編集では、一覧の並びも渡す（編集画面から前後の曲へ移れる。ADR-119）
  await editTracks(selectedTracks(), ui.selectedTrack?.listTracks ?? []);
}

/**
 * 「ファイルの場所を開く」: 最後に選んだ曲のファイルを、Finderで表示する
 *
 * 右クリックのメニューと同じ操作（見つからない曲は、ファイルを選ぶダイアログで場所を指定する。
 * 見つからないCUEシートの曲は、できない理由を知らせる）。
 */
async function showSelectedTrackInFinder(): Promise<void> {
  if (selectedTracks().length === 0) return;
  const track = ui.selectedTrack?.track;
  if (!track) return;
  await runFileLocationAction(track);
}

/**
 * 「アルバムへ移動」・「アーティストへ移動」: 最後に選んだ曲のアルバム・アーティストの画面を開く
 * （複数のアーティストの曲は、最初のアーティスト。ほかは、右クリックのメニューから選ぶ。ADR-110）
 */
async function goToSelectedTrackGroup(type: 'goToAlbum' | 'goToArtist'): Promise<void> {
  if (selectedTracks().length === 0) return;
  const track = ui.selectedTrack?.track;
  if (!track) return;
  if (type === 'goToAlbum') {
    await goToAlbum(track);
    return;
  }
  const artist = artistsOf(track)[0];
  if (artist !== undefined) await goToArtist(artist);
}

/**
 * 「評価」: 選んでいる曲すべてに、評価を付ける（右クリックのメニューと同じ操作。ADR-176）
 *
 * 確かめる画面を挟まずにファイルへ書くため、選んでいる曲が見えていない時（Now Playingの画面を
 * 重ねている間・ミニプレーヤーの間）と、入力欄にフォーカスがある時（メニューのキーは、入力中でも届く）は、
 * 何もしない。
 */
async function rateSelectedTracks(rating: number): Promise<void> {
  if (ui.isNowPlayingOpen || isEditingField()) return;
  const tracks = selectedTracks();
  if (tracks.length > 0) await providers.setRating?.(tracks, rating);
}

/** 入力の部品にフォーカスがあるか（プレーヤーのCmd付きのキーと、同じ決まりで見分ける） */
export function isEditingField(): boolean {
  return isGlobalShortcutBlocked(
    { defaultPrevented: false, ctrlKey: false, metaKey: true },
    document.activeElement as HTMLElement | null
  );
}

/**
 * 「検索」: 表示中の画面の検索欄へ移る（検索欄のない画面では、曲の画面を開いてから）
 *
 * 検索欄の文字は選んだ状態にして、そのまま打ち直せるようにする。
 */
export async function focusLibrarySearch(): Promise<void> {
  // Now Playingの画面を開いていたら、検索欄が見えるように閉じる
  ui.isNowPlayingOpen = false;
  let input = findLibrarySearch();
  if (input === null) {
    await goto(resolve('library/songs'));
    await tick();
    input = findLibrarySearch();
  }
  input?.focus();
  input?.select();
}

function findLibrarySearch(): HTMLInputElement | null {
  return document.querySelector<HTMLInputElement>(`input[${LIBRARY_SEARCH_ATTRIBUTE}]`);
}
