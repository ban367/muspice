import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { getLastPage, saveLastPage } from './ui.svelte.js';

/** Node環境にはlocalStorageがないため、メモリ上の実装に差し替える */
function createMemoryStorage(): Storage {
  const items = new Map<string, string>();
  return {
    get length() {
      return items.size;
    },
    clear: () => items.clear(),
    getItem: (key) => items.get(key) ?? null,
    key: (index) => [...items.keys()][index] ?? null,
    removeItem: (key) => {
      items.delete(key);
    },
    setItem: (key, value) => {
      items.set(key, String(value));
    }
  };
}

beforeEach(() => {
  vi.stubGlobal('localStorage', createMemoryStorage());
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('前回開いていた画面', () => {
  it('記録がなければnullを返す', () => {
    expect(getLastPage()).toBeNull();
  });

  it('ライブラリ・プレイリストの画面を記録して返す', () => {
    saveLastPage('/library/albums');
    expect(getLastPage()).toBe('/library/albums');

    saveLastPage('/playlists/abc');
    expect(getLastPage()).toBe('/playlists/abc');

    saveLastPage('/smart-playlists/def');
    expect(getLastPage()).toBe('/smart-playlists/def');
  });

  it('復元できない画面（ルート・設定画面）は記録しない', () => {
    saveLastPage('/library/songs');
    saveLastPage('/');
    saveLastPage('/settings');
    expect(getLastPage()).toBe('/library/songs');
  });

  it('不正な値が保存されていてもnullを返す', () => {
    localStorage.setItem('muspice:lastPage', 'https://example.com');
    expect(getLastPage()).toBeNull();
  });

  it('localStorageが使えない環境でも例外にしない', () => {
    vi.stubGlobal('localStorage', undefined);
    expect(() => saveLastPage('/library/songs')).not.toThrow();
    expect(getLastPage()).toBeNull();
  });
});

/** localStorageを差し替えた後で読み込み直す（保存値からの初期化はモジュールの読み込み時に行うため） */
async function importFreshUi() {
  vi.resetModules();
  return (await import('./ui.svelte.js')).ui;
}

describe('選択中の曲のパネルへの切り替えの設定', () => {
  it('保存がなければオフで、変えると保存する', async () => {
    let ui = await importFreshUi();
    expect(ui.autoShowSelectedTrack).toBe(false);

    ui.autoShowSelectedTrack = true;
    expect(localStorage.getItem('muspice:autoShowSelectedTrack')).toBe('true');
    ui = await importFreshUi();
    expect(ui.autoShowSelectedTrack).toBe(true);

    // 壊れた値は、保存がない時と同じ
    localStorage.setItem('muspice:autoShowSelectedTrack', '{');
    expect((await importFreshUi()).autoShowSelectedTrack).toBe(false);
  });
});

describe('グリッドの下の中身の領域の高さ', () => {
  it('保存がない・不正な値なら既定値で、変えると最小値より小さくせずに保存する', async () => {
    let ui = await importFreshUi();
    expect(ui.gridDetailHeight).toBe(320);

    ui.gridDetailHeight = 250.4;
    expect(ui.gridDetailHeight).toBe(250);
    expect(localStorage.getItem('muspice:gridDetailHeight')).toBe('250');
    ui = await importFreshUi();
    expect(ui.gridDetailHeight).toBe(250);

    ui.gridDetailHeight = 10;
    expect(ui.gridDetailHeight).toBe(120);

    localStorage.setItem('muspice:gridDetailHeight', '"tall"');
    expect((await importFreshUi()).gridDetailHeight).toBe(320);
    localStorage.setItem('muspice:gridDetailHeight', '50');
    expect((await importFreshUi()).gridDetailHeight).toBe(320);
  });
});

describe('画面ごとの表示モード', () => {
  const DEFAULT_MODES = {
    songs: 'list',
    albums: 'list',
    artists: 'list',
    genres: 'grid',
    composers: 'list'
  };

  it('保存がなければ画面ごとの既定値で、変えると保存して次の起動でも使う', async () => {
    let ui = await importFreshUi();
    expect(ui.displayModes).toEqual(DEFAULT_MODES);
    expect(localStorage.getItem('muspice:displayModes')).toBeNull();

    ui.displayModes = { ...ui.displayModes, albums: 'grid', genres: 'list' };
    ui = await importFreshUi();
    expect(ui.displayModes).toEqual({ ...DEFAULT_MODES, albums: 'grid', genres: 'list' });
  });

  it('ない画面・不正な値は既定値で補い、壊れた値は保存がない時と同じ', async () => {
    localStorage.setItem('muspice:displayModes', JSON.stringify({ songs: 'grid', artists: 1 }));
    expect((await importFreshUi()).displayModes).toEqual({ ...DEFAULT_MODES, songs: 'grid' });

    localStorage.setItem('muspice:displayModes', '{');
    expect((await importFreshUi()).displayModes).toEqual(DEFAULT_MODES);
  });
});

describe('右サイドバーの固定', () => {
  it('保存がなければ固定し、解除を保存した時だけ固定しない', async () => {
    expect((await importFreshUi()).isRightSidebarPinned).toBe(true);

    localStorage.setItem('muspice:rightSidebarPinned', 'false');
    expect((await importFreshUi()).isRightSidebarPinned).toBe(false);

    localStorage.setItem('muspice:rightSidebarPinned', 'true');
    expect((await importFreshUi()).isRightSidebarPinned).toBe(true);

    // 壊れた値は、保存がない時と同じ
    localStorage.setItem('muspice:rightSidebarPinned', '{');
    expect((await importFreshUi()).isRightSidebarPinned).toBe(true);
  });

  it('固定すると保存し、サイドバーを展開する', async () => {
    localStorage.setItem('muspice:rightSidebarPinned', 'false');
    const ui = await importFreshUi();

    ui.isRightSidebarPinned = true;
    expect(ui.isRightSidebarExpanded).toBe(true);
    expect(localStorage.getItem('muspice:rightSidebarPinned')).toBe('true');

    // 解除しても展開状態は変えない
    ui.isRightSidebarPinned = false;
    expect(ui.isRightSidebarExpanded).toBe(true);
    expect(localStorage.getItem('muspice:rightSidebarPinned')).toBe('false');
  });

  it('固定している間だけ、どのパネルも本文の横に並べる（アルバム情報・曲情報パネルも、固定していなければ重ねる）', async () => {
    localStorage.setItem('muspice:rightSidebarPinned', 'false');
    const ui = await importFreshUi();
    expect(ui.isRightSidebarDocked).toBe(false);

    for (const panel of ['queue', 'sound', 'album', 'track'] as const) {
      ui.activeRightSidebarPanel = panel;
      ui.isRightSidebarPinned = false;
      ui.isRightSidebarExpanded = true;
      expect(ui.isRightSidebarDocked).toBe(false);

      ui.isRightSidebarPinned = true;
      expect(ui.isRightSidebarDocked).toBe(true);
    }

    // 閉じている間は並べない
    ui.isRightSidebarExpanded = false;
    expect(ui.isRightSidebarDocked).toBe(false);
  });
});

describe('列幅', () => {
  // 番号の列と、曲の一覧に出せるすべての列の幅を持つ
  const DEFAULT_WIDTHS = {
    number: 48,
    title: 250,
    artist: 165,
    album: 165,
    albumArtist: 180,
    genre: 110,
    year: 56,
    trackNumber: 64,
    discNumber: 64,
    favorite: 28,
    rating: 80,
    playCount: 72,
    skipCount: 72,
    lastPlayedAt: 110,
    createdAt: 110,
    duration: 64,
    format: 84,
    bitrate: 88,
    sampleRate: 88,
    fileSize: 80,
    filePath: 360,
    composer: 160,
    grouping: 120,
    bpm: 56,
    analyzedBpm: 72,
    analyzedKey: 56,
    bitDepth: 64,
    channels: 64,
    comment: 200
  };

  it('保存がなければ既定値を使う（保存はしない）', async () => {
    expect((await importFreshUi()).columnWidths).toEqual(DEFAULT_WIDTHS);
    expect(localStorage.getItem('muspice:columnWidths')).toBeNull();
  });

  it('列を足す前に保存した幅（一部の列だけ）は、残りを既定値で補う', async () => {
    localStorage.setItem(
      'muspice:columnWidths',
      JSON.stringify({ number: 48, title: 360, artist: 150, rating: 80, duration: 64 })
    );

    expect((await importFreshUi()).columnWidths).toEqual({
      ...DEFAULT_WIDTHS,
      title: 360,
      artist: 150
    });
  });

  it('0以下・数値でない幅は、既定値にする', async () => {
    localStorage.setItem(
      'muspice:columnWidths',
      JSON.stringify({ title: 0, artist: -5, album: null, genre: 'wide' })
    );

    expect((await importFreshUi()).columnWidths).toEqual(DEFAULT_WIDTHS);
  });

  it('古いキーを除き、ない列・不正な値は既定値で補って保存し直す', async () => {
    localStorage.setItem(
      'muspice:columnWidths',
      JSON.stringify({ checkbox: 32, status: 24, title: 420, artist: 'wide' })
    );

    const ui = await importFreshUi();
    const expected = { ...DEFAULT_WIDTHS, title: 420 };
    expect(ui.columnWidths).toEqual(expected);
    expect(JSON.parse(localStorage.getItem('muspice:columnWidths') ?? 'null')).toEqual(expected);
  });

  it('壊れた値が保存されていても既定値を使う', async () => {
    localStorage.setItem('muspice:columnWidths', '{');
    expect((await importFreshUi()).columnWidths).toEqual(DEFAULT_WIDTHS);
  });

  it('代入すると保存する', async () => {
    const ui = await importFreshUi();

    ui.columnWidths = { ...ui.columnWidths, artist: 260 };
    expect(ui.columnWidths.artist).toBe(260);
    expect(JSON.parse(localStorage.getItem('muspice:columnWidths') ?? 'null')).toEqual({
      ...DEFAULT_WIDTHS,
      artist: 260
    });
  });
});
