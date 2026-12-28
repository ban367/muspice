import { describe, expect, it } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import type { AlbumSummary, Track } from '#lib/types/models.js';
import {
  albumArtistKey,
  albumGroupSummary,
  albumYear,
  groupAlbumsByArtist
} from './albumArtists.js';

function album(
  name: string,
  artist: string | null,
  overrides: Partial<AlbumSummary> = {}
): AlbumSummary {
  return {
    name,
    sortName: null,
    artist,
    artistSortName: null,
    year: null,
    addedAt: '2026-01-01T00:00:00.000Z',
    trackCount: 1,
    totalDuration: 100,
    representativeTrackId: `${artist}:${name}`,
    ...overrides
  };
}

function track(id: string, overrides: Partial<Track> = {}): Track {
  return makeTrack(id, { artist: 'Artist', album: 'Album', duration: 100, ...overrides });
}

describe('groupAlbumsByArtist', () => {
  it('アルバムを、まとめたアーティストごとに分ける（アルバムは渡した順のまま）', () => {
    const entries = groupAlbumsByArtist([
      album('Alpha', 'B'),
      album('Beta', 'A'),
      album('Gamma', 'B'),
      // 複数のアーティストの曲のアルバムは、分けずに1件にする
      album('Duets', 'A; B')
    ]);

    expect(entries.map((entry) => [entry.name, entry.albums.map((a) => a.name)])).toEqual([
      ['A', ['Beta']],
      ['A; B', ['Duets']],
      ['B', ['Alpha', 'Gamma']]
    ]);
    // アルバムアートは、最初のアルバムの代表の曲
    expect(entries[2].representativeTrackId).toBe('B:Alpha');
    expect(entries[2].key).toBe(albumArtistKey('B'));
  });

  it('読みの順に並べ、アーティストのないアルバムは最後に置く', () => {
    const entries = groupAlbumsByArtist([
      album('X', null),
      album('Y', '中島みゆき', { artistSortName: 'なかじまみゆき' }),
      // 読みは、アルバムのうち最初に見つかったものを使う
      album('Z1', '椎名林檎'),
      album('Z2', '椎名林檎', { artistSortName: 'しいなりんご' }),
      album('W', 'aiko')
    ]);

    expect(entries.map((entry) => [entry.name, entry.sortName])).toEqual([
      ['aiko', null],
      ['椎名林檎', 'しいなりんご'],
      ['中島みゆき', 'なかじまみゆき'],
      [null, null]
    ]);
    // 降順でも、アーティストのないアルバムは最後に置く
    expect(
      groupAlbumsByArtist([album('X', null), album('Y', 'A'), album('Z', 'B')], 'desc').map(
        (entry) => entry.name
      )
    ).toEqual(['B', 'A', null]);
    // アーティストのないアルバムと、空の名前を区別する
    expect(albumArtistKey(null)).not.toBe(albumArtistKey(''));
  });
});

describe('albumYear', () => {
  const years = (...values: (number | null)[]) =>
    albumYear(values.map((year) => ({ album: 'Album', year })));

  it('最も多い年を返す（同じ数なら古い方。年のない曲は数えない）', () => {
    expect(years(2001, 1999, 2001)).toBe(2001);
    expect(years(2005, 1998, 1998, 2005)).toBe(1998);
    expect(years(null, null, 2010)).toBe(2010);
    expect(years(null, null)).toBeNull();
    expect(years()).toBeNull();
  });

  it('アルバムのない曲のまとまりには、年がない', () => {
    expect(albumYear([{ album: null, year: 2001 }])).toBeNull();
  });
});

describe('albumGroupSummary', () => {
  it('曲を除いた形にし、まとめたアーティストの読み・年・追加した日時を曲から求める', () => {
    const tracks = [
      track('t1', {
        albumArtist: 'Various Artists',
        year: 1998,
        createdAt: '2026-03-01T00:00:00.000Z'
      }),
      track('t2', {
        albumArtist: 'Various Artists',
        sortTags: { title: null, artist: 'あーてぃすと', album: null, albumArtist: 'ゔぁりあす' }
      })
    ];

    expect(
      albumGroupSummary({
        name: 'Album',
        sortName: null,
        artist: 'Various Artists',
        trackCount: 2,
        totalDuration: 200,
        representativeTrackId: 't1',
        tracks
      })
    ).toEqual({
      name: 'Album',
      sortName: null,
      artist: 'Various Artists',
      artistSortName: 'ゔぁりあす',
      year: 1998,
      addedAt: '2026-03-01T00:00:00.000Z',
      trackCount: 2,
      totalDuration: 200,
      representativeTrackId: 't1'
    });
  });
});
