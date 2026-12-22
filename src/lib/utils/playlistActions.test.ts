import { beforeEach, describe, expect, it, vi } from 'vitest';

const { pageState, confirmDestructive } = vi.hoisted(() => ({
  pageState: { url: new URL('http://localhost/library/songs') },
  confirmDestructive: vi.fn(async () => true)
}));

vi.mock('$app/navigation', () => ({ goto: vi.fn(async () => {}) }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));
vi.mock('$app/state', () => ({ page: pageState }));
vi.mock('#lib/utils/dialog.svelte.js', () => ({ confirmDestructive }));

import { goto } from '$app/navigation';
import { deletePlaylistWithConfirm, deleteSmartPlaylistWithConfirm } from './playlistActions.js';

const target = { id: 'p1', name: 'ドライブ用' };

/** 開いているページを変える */
function view(path: string) {
  pageState.url = new URL(`http://localhost${path}`);
}

beforeEach(() => {
  vi.clearAllMocks();
  confirmDestructive.mockResolvedValue(true);
  view('/library/songs');
});

describe('deletePlaylistWithConfirm', () => {
  it('確かめてから消す（確認の文は、どの入口でも同じ）', async () => {
    const remove = vi.fn(async () => {});
    expect(await deletePlaylistWithConfirm(target, remove)).toBe(true);
    expect(confirmDestructive).toHaveBeenCalledWith(
      expect.stringContaining('ドライブ用'),
      expect.any(String)
    );
    expect(remove).toHaveBeenCalledWith('p1');
    // ほかのページを開いている時は、移らない
    expect(goto).not.toHaveBeenCalled();
  });

  it('やめた時は、消さない', async () => {
    confirmDestructive.mockResolvedValue(false);
    const remove = vi.fn(async () => {});
    expect(await deletePlaylistWithConfirm(target, remove)).toBe(false);
    expect(remove).not.toHaveBeenCalled();
  });

  it('消したプレイリストを開いていたら、一覧へ移る（サイドバーのメニューから消した時も）', async () => {
    view('/playlists/p1');
    await deletePlaylistWithConfirm(target, async () => {});
    expect(goto).toHaveBeenCalledWith('/playlists');
  });

  it('別のプレイリスト・同じIDのオートプレイリストを開いている時は、移らない', async () => {
    view('/playlists/p2');
    await deletePlaylistWithConfirm(target, async () => {});
    view('/smart-playlists/p1');
    await deletePlaylistWithConfirm(target, async () => {});
    expect(goto).not.toHaveBeenCalled();
  });

  it('消せなかった時は、移らない（失敗は、消す側がトーストで知らせる）', async () => {
    view('/playlists/p1');
    const remove = vi.fn(async () => {
      throw new Error('x');
    });
    expect(await deletePlaylistWithConfirm(target, remove)).toBe(false);
    expect(goto).not.toHaveBeenCalled();
  });
});

describe('deleteSmartPlaylistWithConfirm', () => {
  it('消したオートプレイリストを開いていたら、一覧へ移る', async () => {
    view('/smart-playlists/p1');
    const remove = vi.fn(async () => {});
    expect(await deleteSmartPlaylistWithConfirm(target, remove)).toBe(true);
    expect(remove).toHaveBeenCalledWith('p1');
    expect(goto).toHaveBeenCalledWith('/playlists');
  });

  it('同じIDのプレイリストのページでは、移らない', async () => {
    view('/playlists/p1');
    await deleteSmartPlaylistWithConfirm(target, async () => {});
    expect(goto).not.toHaveBeenCalled();
  });
});
