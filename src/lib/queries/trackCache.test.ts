import { QueryClient } from '@tanstack/svelte-query';
import { describe, expect, it } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import type { AlbumGroup, Track } from '#lib/types/models.js';
import { queryKeys } from './keys.js';
import {
  patchEachTrackInCache,
  patchTrackInCache,
  patchTracksData,
  patchTracksInCache
} from './trackCache.js';

function track(id: string, rating = 0): Track {
  return makeTrack(id, { rating });
}

function album(name: string, tracks: Track[]): AlbumGroup {
  return {
    name,
    sortName: null,
    artist: null,
    trackCount: tracks.length,
    totalDuration: 0,
    representativeTrackId: tracks[0]?.id ?? '',
    tracks
  };
}

/** どの曲も同じ値で書き換える時の、曲ごとの項目 */
function patchesFor(trackIds: string[], patch: Partial<Track>) {
  return new Map(trackIds.map((id) => [id, patch]));
}

describe('patchTracksData（1曲）', () => {
  it('曲の一覧の中の1曲を書き換える（元のデータは変えない）', () => {
    const tracks = [track('a'), track('b')];

    const patched = patchTracksData(tracks, patchesFor(['b'], { rating: 5 }));

    expect(patched.map((t) => t.rating)).toEqual([0, 5]);
    expect(tracks[1].rating).toBe(0);
    // 書き換えていない曲は同じ参照のまま
    expect(patched[0]).toBe(tracks[0]);
  });

  it('アルバムごとの曲の中の1曲を書き換える', () => {
    const albums = [album('X', [track('a')]), album('Y', [track('b'), track('c')])];

    const patched = patchTracksData(albums, patchesFor(['c'], { isFavorite: true }));

    expect(patched[1].tracks.map((t) => t.isFavorite)).toEqual([false, true]);
    expect(patched[1].name).toBe('Y');
    // 書き換えていないアルバムは同じ参照のまま
    expect(patched[0]).toBe(albums[0]);
  });

  it('その曲を含まないデータは、同じ参照のまま返す', () => {
    const tracks = [track('a')];
    const albums = [album('X', [track('a')])];
    const empty: Track[] = [];

    expect(patchTracksData(tracks, patchesFor(['z'], { rating: 5 }))).toBe(tracks);
    expect(patchTracksData(albums, patchesFor(['z'], { rating: 5 }))).toBe(albums);
    expect(patchTracksData(empty, patchesFor(['z'], { rating: 5 }))).toBe(empty);
    expect(patchTracksData(undefined, patchesFor(['z'], { rating: 5 }))).toBeUndefined();
  });
});

describe('patchTracksData', () => {
  it('複数の曲をまとめて書き換える（ほかの曲は同じ参照のまま）', () => {
    const tracks = [track('a'), track('b'), track('c')];

    const patched = patchTracksData(tracks, patchesFor(['a', 'c', 'z'], { isFavorite: true }));

    expect(patched.map((t) => t.isFavorite)).toEqual([true, false, true]);
    expect(patched[1]).toBe(tracks[1]);
    expect(tracks[0].isFavorite).toBe(false);
  });

  it('アルバムごとの曲も、まとめて書き換える', () => {
    const albums = [album('X', [track('a')]), album('Y', [track('b'), track('c')])];

    const patched = patchTracksData(albums, patchesFor(['a', 'c'], { isFavorite: true }));

    expect(patched[0].tracks[0].isFavorite).toBe(true);
    expect(patched[1].tracks.map((t) => t.isFavorite)).toEqual([false, true]);
  });

  it('対象の曲を含まない・対象がない場合は、同じ参照のまま返す', () => {
    const tracks = [track('a')];

    expect(patchTracksData(tracks, patchesFor(['z'], { isFavorite: true }))).toBe(tracks);
    expect(patchTracksData(tracks, new Map())).toBe(tracks);
  });
});

describe('patchTracksInCache', () => {
  it('曲を返すすべてのクエリのキャッシュの、複数の曲を書き換える', () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(queryKeys.tracks.list, [track('a'), track('b'), track('c')]);
    queryClient.setQueryData(queryKeys.tracks.album('X', 'A'), [track('c')]);

    patchTracksInCache(queryClient, ['a', 'c'], { isFavorite: true });

    expect(
      queryClient.getQueryData<Track[]>(queryKeys.tracks.list)?.map((t) => t.isFavorite)
    ).toEqual([true, false, true]);
    expect(
      queryClient.getQueryData<Track[]>(queryKeys.tracks.album('X', 'A'))?.[0].isFavorite
    ).toBe(true);
  });
});

describe('patchTrackInCache', () => {
  it('曲を返すすべてのクエリのキャッシュを書き換え、ほかのクエリは変えない', () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(queryKeys.tracks.list, [track('a'), track('b')]);
    queryClient.setQueryData(queryKeys.tracks.album('X', 'A'), [track('b')]);
    queryClient.setQueryData(queryKeys.tracks.artistAlbums('Z'), [album('X', [track('b')])]);
    queryClient.setQueryData(queryKeys.tracks.playlist('p1'), [track('a')]);
    const albumList = [{ name: 'X', trackCount: 1 }];
    queryClient.setQueryData(queryKeys.albums.list, albumList);

    patchTrackInCache(queryClient, 'b', { rating: 4 });

    expect(queryClient.getQueryData<Track[]>(queryKeys.tracks.list)?.[1].rating).toBe(4);
    expect(queryClient.getQueryData<Track[]>(queryKeys.tracks.album('X', 'A'))?.[0].rating).toBe(4);
    expect(
      queryClient.getQueryData<AlbumGroup[]>(queryKeys.tracks.artistAlbums('Z'))?.[0].tracks[0]
        .rating
    ).toBe(4);
    expect(queryClient.getQueryData<Track[]>(queryKeys.tracks.playlist('p1'))?.[0].rating).toBe(0);
    expect(queryClient.getQueryData(queryKeys.albums.list)).toBe(albumList);
  });
});

describe('patchEachTrackInCache', () => {
  it('曲ごとに違う値で書き換える', () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(queryKeys.tracks.list, [track('a'), track('b'), track('c')]);

    patchEachTrackInCache(
      queryClient,
      new Map([
        ['a', { playCount: 3 }],
        ['c', { playCount: 1, skipCount: 2 }]
      ])
    );

    const tracks = queryClient.getQueryData<Track[]>(queryKeys.tracks.list)!;
    expect(tracks.map((t) => [t.playCount, t.skipCount])).toEqual([
      [3, 0],
      [0, 0],
      [1, 2]
    ]);
  });
});
