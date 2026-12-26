import { afterEach, describe, expect, it, vi } from 'vitest';
import { MENU_SHORTCUTS } from '#lib/bindings.js';
import { en } from '#lib/i18n/messages/en.js';
import { ja } from '#lib/i18n/messages/ja.js';
import { makeTrack } from '#lib/testing/factories.js';
import { handleTrackListKeydown, TrackSelection } from './trackSelection.svelte.js';
import {
  acceleratorKeys,
  PLAYER_SHORTCUTS,
  playerShortcutFor,
  playerShortcutKeys,
  SHORTCUT_GROUPS,
  type PlayerShortcutAction,
  type ShortcutId
} from './keyboardShortcuts.js';

/** キーの入力（使うプロパティだけを持つ） */
function press(code: string, modifiers: { meta?: boolean; ctrl?: boolean; alt?: boolean } = {}) {
  return {
    code,
    metaKey: modifiers.meta ?? false,
    ctrlKey: modifiers.ctrl ?? false,
    altKey: modifiers.alt ?? false
  };
}

const entries = SHORTCUT_GROUPS.flatMap((group) => group.entries);
/** 一覧に出しているキー（`⌘F`の形） */
const listed = entries.flatMap((entry) => entry.combos.map((keys) => keys.join('')));

/** 一覧の項目のキー（`⌘F`の形） */
function combosOf(id: ShortcutId): string[] {
  return (entries.find((entry) => entry.id === id)?.combos ?? []).map((keys) => keys.join(''));
}

describe('playerShortcutFor', () => {
  it('Spaceは、修飾キーに関わらず再生・一時停止する', () => {
    expect(playerShortcutFor(press('Space'))).toBe('toggle');
    expect(playerShortcutFor(press('Space', { alt: true }))).toBe('toggle');
  });

  it('矢印とLは、⌘かCtrlと一緒の時だけ操作になる', () => {
    const expected: [string, PlayerShortcutAction][] = [
      ['ArrowLeft', 'previous'],
      ['ArrowRight', 'next'],
      ['ArrowUp', 'volumeUp'],
      ['ArrowDown', 'volumeDown'],
      ['KeyL', 'revealCurrentTrack']
    ];
    for (const [code, action] of expected) {
      expect(playerShortcutFor(press(code, { meta: true }))).toBe(action);
      expect(playerShortcutFor(press(code, { ctrl: true }))).toBe(action);
      expect(playerShortcutFor(press(code))).toBeNull();
    }
  });

  it('M・S・Rは、修飾キーのない時だけ操作になる', () => {
    const expected: [string, PlayerShortcutAction][] = [
      ['KeyM', 'toggleMute'],
      ['KeyS', 'toggleShuffle'],
      ['KeyR', 'toggleRepeat']
    ];
    for (const [code, action] of expected) {
      expect(playerShortcutFor(press(code))).toBe(action);
      for (const modifier of ['meta', 'ctrl', 'alt']) {
        expect(playerShortcutFor(press(code, { [modifier]: true }))).toBeNull();
      }
    }
  });

  it('割り当てのないキーは、操作にならない', () => {
    expect(playerShortcutFor(press('KeyQ'))).toBeNull();
    expect(playerShortcutFor(press('KeyQ', { meta: true }))).toBeNull();
  });
});

describe('acceleratorKeys', () => {
  it('メニューのキーを、macOSの記号の順（⌃⌥⇧⌘）に並べる', () => {
    expect(acceleratorKeys('CmdOrCtrl+F')).toEqual(['⌘', 'F']);
    expect(acceleratorKeys('Alt+CmdOrCtrl+N')).toEqual(['⌥', '⌘', 'N']);
    expect(acceleratorKeys('CmdOrCtrl+Shift+M')).toEqual(['⇧', '⌘', 'M']);
    expect(acceleratorKeys('Ctrl+CmdOrCtrl+F')).toEqual(['⌃', '⌘', 'F']);
    expect(acceleratorKeys('CmdOrCtrl+\\')).toEqual(['⌘', '\\']);
  });
});

describe('SHORTCUT_GROUPS', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('メニューバーでキーを割り当てた項目を、すべて載せる', () => {
    for (const [id, accelerator] of Object.entries(MENU_SHORTCUTS)) {
      expect(listed, id).toContain(acceleratorKeys(accelerator).join(''));
    }
  });

  it('プレーヤーのキーを、すべて載せる', () => {
    for (const { action } of PLAYER_SHORTCUTS) {
      expect(combosOf(action), action).toEqual([playerShortcutKeys(action).join('')]);
    }
  });

  it('同じキーを、2つの操作に載せない（←→は、一覧の種類で意味が変わる）', () => {
    const keys = listed.filter((combo) => combo !== '←' && combo !== '→');
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('文言のある項目を、すべて1回ずつ載せる', () => {
    expect(entries.map((entry) => entry.id).sort()).toEqual(Object.keys(ja.shortcuts.items).sort());
  });

  it('一覧の中のキーは、曲の一覧のキー操作が扱う', () => {
    // Node環境には`Element`がない（キー操作は、押した場所が入力欄・ボタンかを調べる）
    vi.stubGlobal('Element', class {});
    /** 表示する文字と、`KeyboardEvent.key` */
    const KEY_NAMES: Record<string, string> = {
      '↑': 'ArrowUp',
      '↓': 'ArrowDown',
      '←': 'ArrowLeft',
      '→': 'ArrowRight',
      A: 'a'
    };
    const tracks = ['a', 'b', 'c', 'd'].map((id) => makeTrack(id));
    const ids: ShortcutId[] = [
      'moveSelection',
      'moveToEnds',
      'extendSelection',
      'selectAll',
      'activate'
    ];
    for (const entry of entries.filter(({ id }) => ids.includes(id))) {
      for (const combo of entry.combos) {
        const selection = new TrackSelection(() => tracks);
        selection.selectOnly('b');
        const key = combo[combo.length - 1];
        const event = {
          key: KEY_NAMES[key] ?? key,
          target: null,
          currentTarget: null,
          defaultPrevented: false,
          isComposing: false,
          altKey: false,
          ctrlKey: false,
          metaKey: combo.includes('⌘'),
          shiftKey: combo.includes('⇧'),
          preventDefault() {
            event.defaultPrevented = true;
          }
        };
        handleTrackListKeydown(event as unknown as KeyboardEvent, selection, {
          columns: () => 2,
          onActivate: () => {}
        });
        expect(event.defaultPrevented, `${entry.id}: ${combo.join('')}`).toBe(true);
      }
    }
  });
});

describe('ツールチップのキーの表記', () => {
  it.each([
    ['日本語', ja],
    ['英語', en]
  ])('%sの文言のキーが、定義と同じ', (_, messages) => {
    const { player, miniPlayer, sidebar } = messages;
    const titles: [string, string[]][] = [
      [player.playTitle, playerShortcutKeys('toggle')],
      [player.pauseTitle, playerShortcutKeys('toggle')],
      [player.previousTitle, playerShortcutKeys('previous')],
      [player.nextTitle, playerShortcutKeys('next')],
      [player.shuffleTitle, playerShortcutKeys('toggleShuffle')],
      [player.repeatTitle(''), playerShortcutKeys('toggleRepeat')],
      [player.muteTitle, playerShortcutKeys('toggleMute')],
      [player.unmuteTitle, playerShortcutKeys('toggleMute')],
      [player.volumeTitle, playerShortcutKeys('volumeUp')],
      [player.volumeTitle, playerShortcutKeys('volumeDown')],
      [player.revealCurrentTrack, playerShortcutKeys('revealCurrentTrack')],
      [miniPlayer.enterTitle, acceleratorKeys(MENU_SHORTCUTS.toggle_mini_player)],
      [miniPlayer.exitTitle, acceleratorKeys(MENU_SHORTCUTS.toggle_mini_player)],
      [sidebar.newPlaylistTitle, acceleratorKeys(MENU_SHORTCUTS.new_playlist)],
      [sidebar.newSmartPlaylistTitle, acceleratorKeys(MENU_SHORTCUTS.new_smart_playlist)]
    ];
    for (const [title, keys] of titles) expect(title).toContain(keys.join(''));
  });
});
