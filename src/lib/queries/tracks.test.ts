import { QueryClient } from '@tanstack/svelte-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import type { AlbumGroup } from '#lib/types/models.js';

vi.mock('#lib/bindings.js', () => ({
  commands: { getArtistAlbums: vi.fn(), getAlbumArtistAlbums: vi.fn() }
}));

import { commands } from '#lib/bindings.js';
import { albumSort } from '#lib/stores/albumSort.svelte.js';
import { DEFAULT_ALBUM_SORT, DEFAULT_ARTIST_ALBUM_SORT } from '#lib/utils/albumSort.js';
import { fetchAlbumArtistTracks, fetchGroupTracks } from './tracks.js';

function album(name: string, year: number): AlbumGroup {
  return {
    name,
    sortName: null,
    artist: 'A',
    trackCount: 1,
    totalDuration: 0,
    representativeTrackId: name,
    tracks: [makeTrack(name, { artist: 'A', album: name, year })]
  };
}

const ids = (tracks: { id: string }[]) => tracks.map((track) => track.id);

const albums = [album('Alpha', 2020), album('Beta', 1999), album('Gamma', 2010)];

beforeEach(() => {
  vi.mocked(commands.getArtistAlbums).mockResolvedValue(albums);
  vi.mocked(commands.getAlbumArtistAlbums).mockResolvedValue(albums);
});

afterEach(() => {
  vi.clearAllMocks();
  albumSort.albums = DEFAULT_ALBUM_SORT;
  albumSort.artistAlbums = DEFAULT_ARTIST_ALBUM_SORT;
});

describe('アルバムの並び順と、まとまりの曲', () => {
  it('アーティストの曲は、画面と同じアルバムの順で返し、並び順を変えても取り直さない', async () => {
    const queryClient = new QueryClient();

    expect(ids(await fetchGroupTracks(queryClient, 'artist', 'A'))).toEqual([
      'Beta',
      'Gamma',
      'Alpha'
    ]);
    albumSort.artistAlbums = { field: 'name', direction: 'desc' };
    expect(ids(await fetchGroupTracks(queryClient, 'artist', 'A'))).toEqual([
      'Gamma',
      'Beta',
      'Alpha'
    ]);
    expect(commands.getArtistAlbums).toHaveBeenCalledTimes(1);
  });

  it('アルバムアーティストの曲は、アルバムの画面の並び順で返す', async () => {
    const queryClient = new QueryClient();

    expect(ids(await fetchAlbumArtistTracks(queryClient, 'A'))).toEqual(['Alpha', 'Beta', 'Gamma']);
    albumSort.albums = { field: 'year', direction: 'desc' };
    expect(ids(await fetchAlbumArtistTracks(queryClient, 'A'))).toEqual(['Alpha', 'Gamma', 'Beta']);
    expect(commands.getAlbumArtistAlbums).toHaveBeenCalledTimes(1);
  });
});
