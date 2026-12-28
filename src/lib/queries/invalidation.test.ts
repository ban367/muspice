import { QueryClient } from '@tanstack/svelte-query';
import { describe, expect, it } from 'vitest';
import {
  invalidateDeviceSelections,
  invalidateLibraryQueries,
  invalidatePlaylistFolderQueries,
  invalidatePlaylistQueries,
  invalidateSyncSummaries,
  invalidateTrackListQueries
} from './invalidation.js';
import { queryKeys } from './keys.js';
import playlistsSource from './playlists.ts?raw';
import smartPlaylistsSource from './smartPlaylists.ts?raw';
import { applyTracksEdited } from './trackEditor.js';
import { albumArtVersion } from '#lib/stores/albumArt.svelte.js';

/** キャッシュにデータを入れたクエリクライアント（取り直しは起きない。無効化の印だけを見る） */
function clientWith(keys: readonly (readonly unknown[])[]): QueryClient {
  const client = new QueryClient();
  for (const key of keys) client.setQueryData(key, []);
  return client;
}

function isInvalidated(client: QueryClient, key: readonly unknown[]): boolean | undefined {
  return client.getQueryState(key)?.isInvalidated;
}

describe('invalidatePlaylistQueries', () => {
  const keys = [
    queryKeys.playlists,
    queryKeys.tracks.playlist('a'),
    queryKeys.tracks.playlist('ab'),
    queryKeys.tracks.playlist('smart')
  ];

  it('曲を変えたプレイリストの曲だけを取り直す', () => {
    const client = clientWith(keys);

    invalidatePlaylistQueries(client, 'a');

    expect(isInvalidated(client, queryKeys.playlists)).toBe(true);
    expect(isInvalidated(client, queryKeys.tracks.playlist('a'))).toBe(true);
    // 前方一致にならない（IDの先頭が同じ別のプレイリスト）
    expect(isInvalidated(client, queryKeys.tracks.playlist('ab'))).toBe(false);
    expect(isInvalidated(client, queryKeys.tracks.playlist('smart'))).toBe(false);
  });

  it('デバイスの同期する内容の見通しを、全デバイスについて無効化する', () => {
    const client = clientWith([
      queryKeys.syncSelectionSummary('d1'),
      queryKeys.syncSelectionSummary('d2'),
      queryKeys.syncDevices
    ]);

    invalidatePlaylistQueries(client, null);

    expect(isInvalidated(client, queryKeys.syncSelectionSummary('d1'))).toBe(true);
    expect(isInvalidated(client, queryKeys.syncSelectionSummary('d2'))).toBe(true);
    expect(isInvalidated(client, queryKeys.syncDevices)).toBe(false);
  });

  it('一覧だけを変えた時（移動・削除・名前）は、プレイリストの曲を取り直さない', () => {
    const client = clientWith(keys);

    invalidatePlaylistQueries(client, null);

    expect(isInvalidated(client, queryKeys.playlists)).toBe(true);
    for (const id of ['a', 'ab', 'smart']) {
      expect(isInvalidated(client, queryKeys.tracks.playlist(id))).toBe(false);
    }
  });
});

describe('同期する対象を消した時', () => {
  it('デバイスの一覧と、全デバイスの見通しを取り直す', () => {
    const client = clientWith([
      queryKeys.syncDevices,
      queryKeys.syncSelectionSummary('d1'),
      queryKeys.syncSelectionSummary('d2'),
      queryKeys.playlists,
      queryKeys.settings
    ]);

    invalidateDeviceSelections(client);

    expect(isInvalidated(client, queryKeys.syncDevices)).toBe(true);
    expect(isInvalidated(client, queryKeys.syncSelectionSummary('d1'))).toBe(true);
    expect(isInvalidated(client, queryKeys.syncSelectionSummary('d2'))).toBe(true);
    // ほかは、呼ぶ側が無効化する
    expect(isInvalidated(client, queryKeys.playlists)).toBe(false);
    expect(isInvalidated(client, queryKeys.settings)).toBe(false);
  });

  // プレイリストとオートプレイリストで、消した後に取り直すものをそろえる（どちらも、デバイスの選択から外れる）
  it.each([
    ['useDeletePlaylistMutation', playlistsSource],
    ['useDeleteSmartPlaylistMutation', smartPlaylistsSource]
  ])('%s は、デバイスの選択も取り直す', (hook, source) => {
    const start = source.indexOf(`export function ${hook}(`);
    const end = source.indexOf('\nexport ', start + 1);
    expect(start).toBeGreaterThan(-1);
    expect(source.slice(start, end)).toContain('invalidateDeviceSelections(queryClient)');
  });
});

describe('invalidateLibraryQueries', () => {
  it('曲・プレイリストと、ライブラリフォルダ・音楽フォルダ・デバイスの見通しを無効化する', () => {
    const client = clientWith([
      queryKeys.tracks.list,
      queryKeys.tracks.playlist('a'),
      queryKeys.albums.list,
      queryKeys.playlists,
      queryKeys.libraryFolders,
      queryKeys.musicFolder,
      queryKeys.syncSelectionSummary('d1'),
      queryKeys.syncDevices,
      queryKeys.playHistory,
      queryKeys.smartPlaylists,
      queryKeys.settings
    ]);

    invalidateLibraryQueries(client);

    for (const key of [
      queryKeys.tracks.list,
      queryKeys.tracks.playlist('a'),
      queryKeys.albums.list,
      queryKeys.playlists,
      queryKeys.libraryFolders,
      queryKeys.musicFolder,
      queryKeys.syncSelectionSummary('d1'),
      // ライブラリを置き換えるとプレイリストが消え、デバイスの選択からも外れる。曲が消えると履歴も消える
      queryKeys.syncDevices,
      queryKeys.playHistory
    ]) {
      expect(isInvalidated(client, key), JSON.stringify(key)).toBe(true);
    }
    // ライブラリと関係のないクエリは、そのまま（オートプレイリストの一覧は、ライブラリが変わっても変わらない）
    expect(isInvalidated(client, queryKeys.settings)).toBe(false);
    expect(isInvalidated(client, queryKeys.smartPlaylists)).toBe(false);
  });
});

describe('applyTracksEdited', () => {
  it('曲の一覧とタグを取り直し、アルバムアートを書き換えた曲だけ画像を読み直させる', () => {
    const client = clientWith([
      queryKeys.tracks.list,
      queryKeys.albums.list,
      queryKeys.trackLyrics.track('a'),
      queryKeys.albumArtInfo.track('a'),
      queryKeys.playlists
    ]);
    client.setQueryData(queryKeys.trackTags.track('a'), {});

    applyTracksEdited(client, { trackIds: ['edited-tags'], albumArt: false });

    expect(isInvalidated(client, queryKeys.tracks.list)).toBe(true);
    expect(isInvalidated(client, queryKeys.albums.list)).toBe(true);
    expect(isInvalidated(client, queryKeys.trackLyrics.track('a'))).toBe(true);
    // ファイルから読んだタグは捨てる（次に開く時に読み直す）
    expect(client.getQueryState(queryKeys.trackTags.track('a'))).toBeUndefined();
    // プレイリスト（入っている曲）は変わらない
    expect(isInvalidated(client, queryKeys.playlists)).toBe(false);
    expect(isInvalidated(client, queryKeys.albumArtInfo.track('a'))).toBe(false);
    expect(albumArtVersion('edited-tags')).toBe(0);

    applyTracksEdited(client, { trackIds: ['edited-art'], albumArt: true });

    expect(isInvalidated(client, queryKeys.albumArtInfo.track('a'))).toBe(true);
    expect(albumArtVersion('edited-art')).toBe(1);
  });
});

describe('まとめた無効化の関数', () => {
  it('曲の一覧が変わった時は、プレイリストの一覧を取り直さない（入っている曲のIDは変わらない）', () => {
    const client = clientWith([
      queryKeys.tracks.list,
      queryKeys.tracks.favorites,
      queryKeys.albums.list,
      queryKeys.artists.list,
      queryKeys.genres.list,
      queryKeys.composers.list,
      queryKeys.syncSelectionSummary('d1'),
      queryKeys.playlists,
      queryKeys.playHistory
    ]);

    invalidateTrackListQueries(client);

    for (const key of [
      queryKeys.tracks.list,
      queryKeys.tracks.favorites,
      queryKeys.albums.list,
      queryKeys.artists.list,
      queryKeys.genres.list,
      queryKeys.composers.list,
      queryKeys.syncSelectionSummary('d1')
    ]) {
      expect(isInvalidated(client, key), JSON.stringify(key)).toBe(true);
    }
    expect(isInvalidated(client, queryKeys.playlists)).toBe(false);
    expect(isInvalidated(client, queryKeys.playHistory)).toBe(false);
  });

  it('デバイスの見通しだけを取り直す関数は、デバイスの一覧を取り直さない', () => {
    const client = clientWith([queryKeys.syncSelectionSummary('d1'), queryKeys.syncDevices]);

    invalidateSyncSummaries(client);

    expect(isInvalidated(client, queryKeys.syncSelectionSummary('d1'))).toBe(true);
    expect(isInvalidated(client, queryKeys.syncDevices)).toBe(false);
  });

  it('プレイリストのフォルダを変えた時は、フォルダとプレイリストの一覧を取り直す', () => {
    const client = clientWith([
      queryKeys.playlistFolders,
      queryKeys.playlists,
      queryKeys.tracks.playlist('a')
    ]);

    invalidatePlaylistFolderQueries(client);

    expect(isInvalidated(client, queryKeys.playlistFolders)).toBe(true);
    expect(isInvalidated(client, queryKeys.playlists)).toBe(true);
    expect(isInvalidated(client, queryKeys.tracks.playlist('a'))).toBe(false);
  });
});

describe('無効化の書き方の決まり', () => {
  /** `#lib/queries`と`#lib/stores`の、テストでないモジュールの中身 */
  const sources = import.meta.glob(['./*.ts', '../stores/*.ts', '!**/*.test.ts'], {
    query: '?raw',
    import: 'default',
    eager: true
  });

  it('デバイスの見通しのキーは、まとめた関数の中でだけ無効化する', () => {
    expect(Object.keys(sources).length).toBeGreaterThan(10);
    const offenders = Object.entries(sources)
      .filter(([path]) => !path.endsWith('/invalidation.ts'))
      .filter(([, source]) =>
        /invalidateQueries\(\{\s*queryKey: queryKeys\.syncSelectionSummaries\b/.test(source)
      )
      .map(([path]) => path);
    expect(offenders).toEqual([]);
  });
});
