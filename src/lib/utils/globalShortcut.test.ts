import { describe, expect, it } from 'vitest';
import {
  isRiskyShortcut,
  recordShortcut,
  shortcutKeyNames,
  shortcutKeySymbols,
  type KeyboardEventLike
} from './globalShortcut.js';

function key(code: string, modifiers: Partial<KeyboardEventLike> = {}): KeyboardEventLike {
  return { code, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...modifiers };
}

describe('recordShortcut', () => {
  it('押したキーを、Rust側と同じ形（shift・control・alt・superの順）の文字列にする', () => {
    expect(recordShortcut(key('KeyP', { ctrlKey: true, altKey: true }))).toEqual({
      kind: 'shortcut',
      shortcut: 'control+alt+KeyP'
    });
    expect(recordShortcut(key('ArrowUp', { metaKey: true, shiftKey: true }))).toEqual({
      kind: 'shortcut',
      shortcut: 'shift+super+ArrowUp'
    });
  });

  it('修飾キーだけ・修飾キーのないキー・使えないキーは、割り当てにしない', () => {
    expect(recordShortcut(key('ControlLeft', { ctrlKey: true }))).toEqual({
      kind: 'modifierOnly'
    });
    expect(recordShortcut(key('KeyP'))).toEqual({ kind: 'needsModifier' });
    expect(recordShortcut(key('KeyP', { shiftKey: true }))).toEqual({ kind: 'needsModifier' });
    expect(recordShortcut(key('IntlYen', { ctrlKey: true }))).toEqual({ kind: 'unsupported' });
  });
});

describe('shortcutKeyNames', () => {
  it('表示するキーの名前を、⌃⌥⇧⌘の順にする', () => {
    expect(shortcutKeyNames('control+alt+KeyP')).toEqual(['Control', 'Option', 'P']);
    expect(shortcutKeyNames('shift+super+ArrowUp')).toEqual(['Shift', 'Command', '↑']);
    expect(shortcutKeyNames('control+alt+Period')).toEqual(['Control', 'Option', '.']);
    expect(shortcutKeyNames('control+F5')).toEqual(['Control', 'F5']);
    expect(shortcutKeyNames('control+Nope')).toEqual([]);
  });
});

describe('shortcutKeySymbols', () => {
  it('修飾キーを、macOSの記号の順（⌃⌥⇧⌘）に並べる', () => {
    expect(shortcutKeySymbols('control+alt+KeyP')).toEqual(['⌃', '⌥', 'P']);
    expect(shortcutKeySymbols('shift+control+alt+super+ArrowUp')).toEqual([
      '⌃',
      '⌥',
      '⇧',
      '⌘',
      '↑'
    ]);
    expect(shortcutKeySymbols('control+Nope')).toEqual([]);
  });
});

describe('isRiskyShortcut', () => {
  it('Control・Option・Commandのうち、1つだけを使う割り当ては、重なりやすい', () => {
    // ほとんどのアプリのショートカット・入力欄のカーソル移動・記号の入力
    expect(isRiskyShortcut('super+KeyC')).toBe(true);
    expect(isRiskyShortcut('super+KeyW')).toBe(true);
    expect(isRiskyShortcut('control+KeyA')).toBe(true);
    expect(isRiskyShortcut('alt+KeyP')).toBe(true);
    // Shiftは数えない（⇧⌘Zなど）
    expect(isRiskyShortcut('shift+super+KeyZ')).toBe(true);
  });

  it('2つ以上を使う割り当て（既定の割り当てを含む）は、重なりにくい', () => {
    expect(isRiskyShortcut('control+alt+KeyP')).toBe(false);
    expect(isRiskyShortcut('control+alt+Period')).toBe(false);
    expect(isRiskyShortcut('alt+super+ArrowUp')).toBe(false);
    expect(isRiskyShortcut('shift+control+alt+super+KeyM')).toBe(false);
  });
});
