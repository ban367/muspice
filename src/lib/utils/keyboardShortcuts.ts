/**
 * 使えるキーの一覧と、ウィンドウの中のキー操作の定義（ADR-184）
 *
 * 一覧と実際のキーがずれないように、キーは1か所の定義から取る:
 * - プレーヤーのキー（Space・⌘←など）: `PLAYER_SHORTCUTS`。`Player.svelte`のキー操作も、これで操作を決める
 * - メニューバーの項目のキー: Rustの`menu.rs`が割り当てるものを、`bindings.ts`の`MENU_SHORTCUTS`へ書き出す
 * - 一覧の中のキー（矢印・Enterなど）: 部品ごとに扱うため、`SHORTCUT_GROUPS`に書く
 */

import { MENU_SHORTCUTS, type PlaybackControl } from '#lib/bindings.js';
import type { Messages } from '#lib/i18n/messages/ja.js';
import { keyLabel, modifierSymbols, type ModifierName } from './globalShortcut.js';

/** プレーヤーのキーで行う操作（`revealCurrentTrack`以外は、メニューバーの「再生」と同じ操作） */
export type PlayerShortcutAction =
  | Extract<
      PlaybackControl['type'],
      | 'toggle'
      | 'previous'
      | 'next'
      | 'volumeUp'
      | 'volumeDown'
      | 'toggleMute'
      | 'toggleShuffle'
      | 'toggleRepeat'
    >
  | 'revealCurrentTrack';

interface PlayerShortcut {
  action: PlayerShortcutAction;
  /** `KeyboardEvent.code` */
  code: string;
  /** 一緒に押す修飾キー（command: ⌘かCtrl、none: 修飾キーなし、any: 修飾キーを見ない） */
  modifier: 'command' | 'none' | 'any';
}

/** プレーヤーのキー（ウィンドウの中で、入力欄などにフォーカスがない時に使える） */
export const PLAYER_SHORTCUTS: readonly PlayerShortcut[] = [
  { action: 'toggle', code: 'Space', modifier: 'any' },
  { action: 'previous', code: 'ArrowLeft', modifier: 'command' },
  { action: 'next', code: 'ArrowRight', modifier: 'command' },
  { action: 'volumeUp', code: 'ArrowUp', modifier: 'command' },
  { action: 'volumeDown', code: 'ArrowDown', modifier: 'command' },
  { action: 'toggleMute', code: 'KeyM', modifier: 'none' },
  { action: 'toggleShuffle', code: 'KeyS', modifier: 'none' },
  { action: 'toggleRepeat', code: 'KeyR', modifier: 'none' },
  { action: 'revealCurrentTrack', code: 'KeyL', modifier: 'command' }
];

/** 押したキーで行う、プレーヤーの操作（ない場合はnull） */
export function playerShortcutFor(
  event: Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'metaKey' | 'altKey'>
): PlayerShortcutAction | null {
  const withCommand = event.ctrlKey || event.metaKey;
  const plain = !withCommand && !event.altKey;
  const shortcut = PLAYER_SHORTCUTS.find(
    ({ code, modifier }) =>
      code === event.code &&
      (modifier === 'any' ||
        (modifier === 'command' && withCommand) ||
        (modifier === 'none' && plain))
  );
  return shortcut?.action ?? null;
}

/** プレーヤーの操作のキーを、表示する文字にする（例: `['⌘', '←']`） */
export function playerShortcutKeys(action: PlayerShortcutAction): string[] {
  const shortcut = PLAYER_SHORTCUTS.find((candidate) => candidate.action === action);
  if (!shortcut) return [];
  const label = keyLabel(shortcut.code) ?? shortcut.code;
  return shortcut.modifier === 'command' ? ['⌘', label] : [label];
}

/** メニューのキーの書き方（Tauriのaccelerator）の修飾キーと、macOSでの修飾キー */
const ACCELERATOR_MODIFIERS: Record<string, ModifierName> = {
  CmdOrCtrl: 'super',
  Ctrl: 'control',
  Alt: 'alt',
  Shift: 'shift'
};

/** メニューのキー（`Alt+CmdOrCtrl+N`の形）を、表示する文字にする（例: `['⌥', '⌘', 'N']`） */
export function acceleratorKeys(accelerator: string): string[] {
  const parts = accelerator.split('+');
  const key = parts.pop() ?? '';
  const modifiers = parts.map((part) => ACCELERATOR_MODIFIERS[part]);
  return [...modifierSymbols(modifiers), key];
}

/** 一覧の項目のID（文言は`m.shortcuts.items`） */
export type ShortcutId = keyof Messages['shortcuts']['items'];

/** 一覧の1つの項目 */
export interface ShortcutEntry {
  id: ShortcutId;
  /** キーの組み合わせ（複数あれば、どれでも使える） */
  combos: readonly (readonly string[])[];
  /** 続きのキー（評価の0〜5）で、最初と最後だけを表示するか */
  isRange?: boolean;
}

/** 一覧のまとまり（見出しは`m.shortcuts.groups`） */
export interface ShortcutGroup {
  id: keyof Messages['shortcuts']['groups'];
  entries: readonly ShortcutEntry[];
}

const menu = (id: keyof typeof MENU_SHORTCUTS) => acceleratorKeys(MENU_SHORTCUTS[id]);
const player = playerShortcutKeys;

/** 使えるキーの一覧（2段に分けた時に、左右の高さがそろう並び。グローバルホットキーは、設定から出すため含まない） */
export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  {
    id: 'playback',
    entries: [
      { id: 'toggle', combos: [player('toggle')] },
      { id: 'previous', combos: [player('previous')] },
      { id: 'next', combos: [player('next')] },
      { id: 'volumeUp', combos: [player('volumeUp')] },
      { id: 'volumeDown', combos: [player('volumeDown')] },
      { id: 'toggleMute', combos: [player('toggleMute')] },
      { id: 'toggleShuffle', combos: [player('toggleShuffle')] },
      { id: 'toggleRepeat', combos: [player('toggleRepeat')] }
    ]
  },
  {
    id: 'list',
    entries: [
      { id: 'moveSelection', combos: [['↑'], ['↓'], ['←'], ['→']] },
      { id: 'moveToEnds', combos: [['Home'], ['End']] },
      {
        id: 'extendSelection',
        combos: [
          ['⇧', '↑'],
          ['⇧', '↓']
        ]
      },
      { id: 'selectAll', combos: [['⌘', 'A']] },
      { id: 'copyTracks', combos: [['⌘', 'C']] },
      { id: 'activate', combos: [['Enter']] },
      { id: 'removeFromList', combos: [['Delete']] },
      { id: 'showInFinder', combos: [menu('show_in_finder')] },
      {
        id: 'rate',
        combos: [
          menu('rate_0'),
          menu('rate_1'),
          menu('rate_2'),
          menu('rate_3'),
          menu('rate_4'),
          menu('rate_5')
        ],
        isRange: true
      }
    ]
  },
  {
    id: 'navigation',
    entries: [
      { id: 'find', combos: [menu('find')] },
      { id: 'revealCurrentTrack', combos: [player('revealCurrentTrack')] },
      { id: 'closeNowPlaying', combos: [['Esc']] },
      { id: 'expandTree', combos: [['→'], ['←']] }
    ]
  },
  {
    id: 'editing',
    entries: [
      { id: 'newPlaylist', combos: [menu('new_playlist')] },
      { id: 'newSmartPlaylist', combos: [menu('new_smart_playlist')] },
      { id: 'importFolder', combos: [menu('import_folder')] },
      { id: 'importFiles', combos: [menu('import_files')] },
      { id: 'editTrackInfo', combos: [menu('edit_track_info')] },
      {
        id: 'editAdjacentTrack',
        combos: [
          ['⌘', '['],
          ['⌘', ']']
        ]
      }
    ]
  },
  {
    id: 'window',
    entries: [
      { id: 'toggleSidebar', combos: [menu('toggle_sidebar')] },
      { id: 'toggleMiniPlayer', combos: [menu('toggle_mini_player')] },
      { id: 'toggleFullscreen', combos: [menu('toggle_fullscreen')] },
      { id: 'settings', combos: [menu('settings')] },
      { id: 'showShortcuts', combos: [menu('show_shortcuts')] }
    ]
  }
];
