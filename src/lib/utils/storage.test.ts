import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  STORAGE_KEYS,
  readStoredJson,
  readStoredText,
  removeStored,
  trackListViewKey,
  writeStoredJson,
  writeStoredText
} from './storage.js';

/** Node環境にはlocalStorageがないため、メモリ上の実装に差し替える */
function createMemoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    removeItem: (key: string) => void items.delete(key)
  };
}

describe('storage', () => {
  beforeEach(() => {
    vi.stubGlobal('localStorage', createMemoryStorage());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('文字列を覚えて、読める（ない時はnull）', () => {
    expect(readStoredText(STORAGE_KEYS.theme)).toBeNull();
    expect(writeStoredText(STORAGE_KEYS.theme, 'light')).toBe(true);
    expect(readStoredText(STORAGE_KEYS.theme)).toBe('light');
    expect(localStorage.getItem('muspice:theme')).toBe('light');
  });

  it('JSONにして覚えて、読める（ない・壊れている時はnull）', () => {
    expect(readStoredJson(STORAGE_KEYS.columnWidths)).toBeNull();
    expect(writeStoredJson(STORAGE_KEYS.columnWidths, { title: 240 })).toBe(true);
    expect(readStoredJson(STORAGE_KEYS.columnWidths)).toEqual({ title: 240 });

    localStorage.setItem(STORAGE_KEYS.columnWidths, '{壊れている');
    expect(readStoredJson(STORAGE_KEYS.columnWidths)).toBeNull();
  });

  it('覚えているものを消せる', () => {
    const key = trackListViewKey('playlist:1');
    expect(key).toBe('muspice:trackListView:playlist:1');
    writeStoredJson(key, { columns: ['title'] });
    removeStored(key);
    expect(readStoredJson(key)).toBeNull();
  });

  it('localStorageが使えない時も、例外を外へ出さない', () => {
    // localStorageそのものがない環境（参照するだけで例外になる）
    vi.stubGlobal('localStorage', undefined);
    expect(readStoredText(STORAGE_KEYS.language)).toBeNull();
    expect(writeStoredText(STORAGE_KEYS.language, 'en')).toBe(false);

    // 読み書きが拒否される環境（容量の制限など）
    const unavailable = () => {
      throw new Error('unavailable');
    };
    vi.stubGlobal('localStorage', {
      getItem: unavailable,
      setItem: unavailable,
      removeItem: unavailable
    });
    expect(readStoredText(STORAGE_KEYS.language)).toBeNull();
    expect(readStoredJson(STORAGE_KEYS.equalizer)).toBeNull();
    expect(writeStoredText(STORAGE_KEYS.language, 'en')).toBe(false);
    expect(writeStoredJson(STORAGE_KEYS.equalizer, {})).toBe(false);
    expect(() => removeStored(STORAGE_KEYS.equalizer)).not.toThrow();
  });

  it('キーは重ならず、どれも「muspice:」で始まる', () => {
    const keys = Object.values(STORAGE_KEYS);
    expect(new Set(keys).size).toBe(keys.length);
    for (const key of keys) {
      expect(key.startsWith('muspice:'), key).toBe(true);
    }
  });
});
