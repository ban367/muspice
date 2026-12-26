import { describe, expect, it } from 'vitest';
import { NO_SORT_TAGS, makeTrack } from '#lib/testing/factories.js';
import type { AlbumGroup, AlbumSummary, Track } from '#lib/types/models.js';
import { groupAlbumsByArtist } from './albumArtists.js';
import {
  ALBUM_SORT_FIELDS,
  ARTIST_ALBUM_SORT_FIELDS,
  DEFAULT_ALBUM_SORT,
  DEFAULT_ARTIST_ALBUM_SORT,
  albumArtistDirection,
  initialAlbumSortDirection,
  parseAlbumSort,
  sortAlbumGroups,
  sortAlbums,
  type AlbumSort
} from './albumSort.js';

function album(name: string, overrides: Partial<AlbumSummary> = {}): AlbumSummary {
  return {
    name,
    sortName: null,
    artist: 'A',
    artistSortName: null,
    year: null,
    addedAt: '2026-01-01T00:00:00.000Z',
    trackCount: 1,
    totalDuration: 100,
    representativeTrackId: name,
    ...overrides
  };
}

const names = (albums: { name: string }[]) => albums.map((item) => item.name);

function group(name: string, tracks: Partial<Track>[], sortName: string | null = null): AlbumGroup {
  return {
    name,
    sortName,
    artist: 'A',
    trackCount: tracks.length,
    totalDuration: 0,
    representativeTrackId: `${name}-0`,
    tracks: tracks.map((overrides, index) =>
      makeTrack(`${name}-${index}`, { artist: 'A', album: name, ...overrides })
    )
  };
}

describe('sortAlbums', () => {
  it('名前の順は、読みがあれば読みで並べる（降順は逆）', () => {
    const albums = [
      album('夜明け', { sortName: 'よあけ' }),
      album('Zebra'),
      album('青空', { sortName: 'あおぞら' })
    ];

    expect(names(sortAlbums(albums, { field: 'name', direction: 'asc' }))).toEqual([
      'Zebra',
      '青空',
      '夜明け'
    ]);
    expect(names(sortAlbums(albums, { field: 'name', direction: 'desc' }))).toEqual([
      '夜明け',
      '青空',
      'Zebra'
    ]);
    // 元の配列は変えない
    expect(albums[0].name).toBe('夜明け');
  });

  it('年の順は、同じ年の中を名前の順にし、年のないアルバムを向きにかかわらず最後に置く', () => {
    const albums = [
      album('年なしB'),
      album('Beta', { year: 2001 }),
      album('New', { year: 2020 }),
      album('年なしA'),
      album('漢字', { year: 2001, sortName: 'Alpha' }),
      album('Old', { year: 1985 })
    ];

    expect(names(sortAlbums(albums, { field: 'year', direction: 'asc' }))).toEqual([
      'Old',
      '漢字',
      'Beta',
      'New',
      '年なしA',
      '年なしB'
    ]);
    expect(names(sortAlbums(albums, { field: 'year', direction: 'desc' }))).toEqual([
      'New',
      '漢字',
      'Beta',
      'Old',
      '年なしA',
      '年なしB'
    ]);
  });

  it('追加日の順は、同じ日時のアルバムを名前の順にする', () => {
    const albums = [
      album('B', { addedAt: '2026-02-01T00:00:00.000Z' }),
      album('A', { addedAt: '2026-02-01T00:00:00.000Z' }),
      album('C', { addedAt: '2026-03-01T00:00:00.000Z' }),
      album('D', { addedAt: '2026-01-01T00:00:00.000Z' })
    ];

    expect(names(sortAlbums(albums, { field: 'addedAt', direction: 'desc' }))).toEqual([
      'C',
      'A',
      'B',
      'D'
    ]);
    expect(names(sortAlbums(albums, { field: 'addedAt', direction: 'asc' }))).toEqual([
      'D',
      'A',
      'B',
      'C'
    ]);
  });

  it('アーティストの順は、リスト表示の左の一覧と同じ並びで、アーティストの中は年の古い順', () => {
    const albums = [
      album('不明', { artist: null }),
      album('B-2020', { artist: 'B', year: 2020 }),
      album('B-年なし', { artist: 'B' }),
      album('B-1999', { artist: 'B', year: 1999 }),
      album('椎名1', { artist: '椎名林檎', artistSortName: 'しいなりんご', year: 2000 }),
      album('A-2010', { artist: 'A', year: 2010 })
    ];
    const sorted = (direction: AlbumSort['direction']) =>
      sortAlbums(albums, { field: 'artist', direction });

    expect(names(sorted('asc'))).toEqual([
      'A-2010',
      'B-1999',
      'B-2020',
      'B-年なし',
      '椎名1',
      '不明'
    ]);
    // 降順は、アーティストだけを逆にする（アーティストのないアルバムは最後のまま）
    expect(names(sorted('desc'))).toEqual([
      '椎名1',
      'B-1999',
      'B-2020',
      'B-年なし',
      'A-2010',
      '不明'
    ]);

    for (const direction of ['asc', 'desc'] as const) {
      const artists = [...new Set(sorted(direction).map((item) => item.artist))];
      const list = groupAlbumsByArtist(
        albums,
        albumArtistDirection({ field: 'artist', direction })
      );
      expect(list.map((entry) => entry.name)).toEqual(artists);
    }
  });
});

describe('sortAlbumGroups', () => {
  it('曲から求めた年・追加した日時・読みで、アルバムの一覧と同じ順に並べる', () => {
    const groups = [
      group('Second', [{ year: 2005 }, { year: 2005 }, { year: 1990 }]),
      group('First', [{ year: 2001, createdAt: '2026-05-01T00:00:00.000Z' }]),
      group('Undated', [{}])
    ];

    expect(names(sortAlbumGroups(groups, DEFAULT_ARTIST_ALBUM_SORT))).toEqual([
      'First',
      'Second',
      'Undated'
    ]);
    expect(names(sortAlbumGroups(groups, { field: 'name', direction: 'desc' }))).toEqual([
      'Undated',
      'Second',
      'First'
    ]);
    expect(names(sortAlbumGroups(groups, { field: 'addedAt', direction: 'desc' }))[0]).toBe(
      'First'
    );
    // 1人のアーティストのアルバムを、アーティストの順に並べた時は、年の古い順
    expect(names(sortAlbumGroups(groups, { field: 'artist', direction: 'desc' }))).toEqual([
      'First',
      'Second',
      'Undated'
    ]);
    // 曲を持ったまま、元の値を返す
    expect(sortAlbumGroups(groups, DEFAULT_ALBUM_SORT)[0]).toBe(groups[1]);
  });

  it('アルバムのない曲のまとまりは、曲に年があっても、年の順の最後に置く', () => {
    const groups = [
      group('不明なアルバム', [{ album: null, year: 1980, sortTags: NO_SORT_TAGS }]),
      group('Real', [{ year: 2010 }])
    ];

    expect(names(sortAlbumGroups(groups, DEFAULT_ARTIST_ALBUM_SORT))).toEqual([
      'Real',
      '不明なアルバム'
    ]);
  });
});

describe('並び順の選択', () => {
  it('追加日は新しい順、ほかは昇順から始める', () => {
    expect(
      Object.fromEntries(
        ALBUM_SORT_FIELDS.map((field) => [field, initialAlbumSortDirection(field)])
      )
    ).toEqual({ name: 'asc', artist: 'asc', year: 'asc', addedAt: 'desc' });
  });

  it('リスト表示の左の一覧は、アーティストで並べている時だけ向きを合わせる', () => {
    expect(albumArtistDirection({ field: 'artist', direction: 'desc' })).toBe('desc');
    expect(albumArtistDirection({ field: 'artist', direction: 'asc' })).toBe('asc');
    expect(albumArtistDirection({ field: 'year', direction: 'desc' })).toBe('asc');
    expect(albumArtistDirection({ field: 'name', direction: 'desc' })).toBe('asc');
  });

  it('覚えている値は、その画面で選べる項目と正しい向きだけを読む', () => {
    const stored = { field: 'addedAt', direction: 'desc' };
    expect(parseAlbumSort(stored, ALBUM_SORT_FIELDS)).toEqual(stored);
    expect(parseAlbumSort(stored, ARTIST_ALBUM_SORT_FIELDS)).toBeNull();
    expect(parseAlbumSort({ field: 'year', direction: 'up' }, ALBUM_SORT_FIELDS)).toBeNull();
    expect(parseAlbumSort('year', ALBUM_SORT_FIELDS)).toBeNull();
    expect(parseAlbumSort(null, ALBUM_SORT_FIELDS)).toBeNull();
  });
});
