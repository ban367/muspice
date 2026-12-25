import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/** Node環境にはlocalStorageがないため、メモリ上の実装に差し替える */
function createMemoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    removeItem: (key: string) => void items.delete(key)
  };
}

/** 保存した値の読み込みを確かめるため、モジュールを読み込み直す */
async function importFresh() {
  vi.resetModules();
  return (await import('./albumSort.svelte.js')).albumSort;
}

beforeEach(() => {
  vi.stubGlobal('localStorage', createMemoryStorage());
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('albumSort', () => {
  it('最初は、アルバムの画面は名前の順、アーティストの中のアルバムは年の古い順', async () => {
    const albumSort = await importFresh();

    expect(albumSort.albums).toEqual({ field: 'name', direction: 'asc' });
    expect(albumSort.artistAlbums).toEqual({ field: 'year', direction: 'asc' });
  });

  it('画面ごとに別々に保存し、次に読み込んだ時に戻す', async () => {
    const first = await importFresh();
    first.albums = { field: 'addedAt', direction: 'desc' };
    expect(first.artistAlbums).toEqual({ field: 'year', direction: 'asc' });
    first.artistAlbums = { field: 'name', direction: 'desc' };

    const second = await importFresh();
    expect(second.albums).toEqual({ field: 'addedAt', direction: 'desc' });
    expect(second.artistAlbums).toEqual({ field: 'name', direction: 'desc' });
  });

  it('壊れた値・その画面で選べない項目は、既定に戻す', async () => {
    localStorage.setItem('muspice:albumSort', '{壊れている');
    localStorage.setItem(
      'muspice:artistAlbumSort',
      JSON.stringify({ field: 'addedAt', direction: 'desc' })
    );
    const albumSort = await importFresh();

    expect(albumSort.albums).toEqual({ field: 'name', direction: 'asc' });
    expect(albumSort.artistAlbums).toEqual({ field: 'year', direction: 'asc' });
  });
});
