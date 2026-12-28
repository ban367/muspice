/**
 * 選んでいる曲のコピー（⌘C・メニューバーの「編集」→「コピー」。ADR-190）
 *
 * 「コピー」はOSが用意する項目で、文字の選択があればその文字を、なければここで、一覧で選んでいる曲を
 * コピーする。どちらも、ページには`copy`のイベントとして届く。
 */

import type { Attachment } from 'svelte/attachments';
import type { Track } from '#lib/types/models.js';
import { copyTracks } from '#lib/utils/trackActions.js';
import { isEditingField, isMenuBlocked, selectedTracks } from './menuCommands.js';
import { ui } from './ui.svelte.js';

/** 自分の選択を持つ一覧（右サイドバーのパネル）と、選んでいる曲を返す関数 */
const sources = new Map<Element, () => readonly Track[]>();

/**
 * 一覧にフォーカスがある間は、画面の一覧で選んでいる曲の代わりに、この一覧で選んでいる曲をコピーする
 *
 * 選択を`followSelectedTrack`で出さない一覧（右サイドバーのパネル）の、フォーカスを受ける要素に付ける。
 * @param tracks - 選んでいる曲を返す関数（選んでいなければ空）
 */
export function copySource(tracks: () => readonly Track[]): Attachment<HTMLElement> {
  return (element) => {
    sources.set(element, tracks);
    return () => {
      sources.delete(element);
    };
  };
}

/** コピーする曲（文字のコピーに任せる時・曲を選んでいない時は空） */
function tracksToCopy(): readonly Track[] {
  if (isMenuBlocked() || isEditingField()) return [];
  // 文字（曲名・歌詞など）を選んでいる時は、その文字をコピーする
  const selection = document.getSelection();
  if (selection !== null && !selection.isCollapsed) return [];

  for (let element = document.activeElement; element; element = element.parentElement) {
    const source = sources.get(element);
    if (source) return source();
  }
  // Now Playingの画面を重ねている間は、選んでいる曲が見えない
  return ui.isNowPlayingOpen ? [] : selectedTracks();
}

/** 曲のコピーの受け取りを始める（メインウィンドウのレイアウトで1回呼ぶ。戻り値で終える） */
export function watchTrackCopy(): () => void {
  const handleCopy = (event: Event) => {
    const tracks = tracksToCopy();
    if (tracks.length === 0) return;
    event.preventDefault();
    // このイベントの後に、WebViewがペーストボードを空にするため、Rust側で書くのはその後にする
    setTimeout(() => void copyTracks(tracks), 0);
  };
  document.addEventListener('copy', handleCopy);
  return () => document.removeEventListener('copy', handleCopy);
}
