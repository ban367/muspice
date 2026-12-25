/**
 * アルバムの並び順（ADR-177）
 *
 * アルバムの画面と、アーティストの中のアルバムの並び順。取得したアルバムを、フロントエンドで
 * 並べ替える（選び直しても、コマンドを呼ばない）。
 *
 * - 同じ値のアルバム（同じ年など）は、向きにかかわらず、名前の順に並べる
 * - 年のないアルバムは、向きにかかわらず、最後に置く
 */
import type { AlbumGroup, AlbumSummary } from '#lib/types/models.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { albumGroupSummary, groupAlbumsByArtist } from './albumArtists.js';
import { sortByName } from './nameSort.js';
import type { SortDirection } from './trackSort.js';

/** アルバムを並べる項目（アルバムの画面で選べるもの。メニューに出す順） */
export const ALBUM_SORT_FIELDS = ['name', 'artist', 'year', 'addedAt'] as const;
export type AlbumSortField = (typeof ALBUM_SORT_FIELDS)[number];

/** アーティストの中のアルバムを並べる項目（アーティストの画面で選べるもの。メニューに出す順） */
export const ARTIST_ALBUM_SORT_FIELDS = [
  'year',
  'name'
] as const satisfies readonly AlbumSortField[];

/** アルバムの並び順（項目と向き） */
export interface AlbumSort {
  field: AlbumSortField;
  direction: SortDirection;
}

/** アルバムの画面の、既定の並び順（名前の順） */
export const DEFAULT_ALBUM_SORT: AlbumSort = { field: 'name', direction: 'asc' };

/** アーティストの中のアルバムの、既定の並び順（年の古い順） */
export const DEFAULT_ARTIST_ALBUM_SORT: AlbumSort = { field: 'year', direction: 'asc' };

/** その項目で並べ始める時の向き（追加日は新しい順、ほかは昇順。曲の一覧の列と同じ） */
export function initialAlbumSortDirection(field: AlbumSortField): SortDirection {
  return field === 'addedAt' ? 'desc' : 'asc';
}

/** 項目の表示名 */
export function albumSortFieldLabel(field: AlbumSortField): string {
  switch (field) {
    case 'name':
      return m.library.albumSort.name;
    case 'artist':
      return m.fields.artist;
    case 'year':
      return m.fields.year;
    case 'addedAt':
      return m.fields.createdAt;
  }
}

/**
 * 覚えている並び順を読む（読めない値・選べない項目はnull）
 * @param fields - その画面で選べる項目
 */
export function parseAlbumSort(
  value: unknown,
  fields: readonly AlbumSortField[]
): AlbumSort | null {
  if (typeof value !== 'object' || value === null) return null;
  const { field, direction } = value as Record<string, unknown>;
  const known = fields.find((candidate) => candidate === field);
  if (known === undefined || (direction !== 'asc' && direction !== 'desc')) return null;
  return { field: known, direction };
}

/**
 * アルバムの画面のリスト表示の左の一覧（アルバムアーティスト）の向き
 *
 * アーティストで並べている時は、グリッド表示と同じ向き。ほかの項目は、アーティストの中のアルバムを
 * 並べるもので、左の一覧は名前の昇順のまま。
 */
export function albumArtistDirection(sort: AlbumSort): SortDirection {
  return sort.field === 'artist' ? sort.direction : 'asc';
}

/** 値の順に並べる（値のないものは、向きにかかわらず最後。同じ値のものは、元の順を保つ） */
function sortByValue<T>(
  items: readonly T[],
  valueOf: (item: T) => number | string | null,
  direction: SortDirection
): T[] {
  const sign = direction === 'asc' ? 1 : -1;
  return [...items].sort((a, b) => {
    const valueA = valueOf(a);
    const valueB = valueOf(b);
    if (valueA === null || valueB === null) {
      return Number(valueA === null) - Number(valueB === null);
    }
    return valueA < valueB ? -sign : valueA > valueB ? sign : 0;
  });
}

/**
 * アルバムを、選んだ並び順に並べる（元の配列は変えない）
 *
 * アーティストの順は、リスト表示の左の一覧（`groupAlbumsByArtist`）と同じ並びで、アーティストの中は
 * 年の古い順。
 */
export function sortAlbums<T extends AlbumSummary>(albums: readonly T[], sort: AlbumSort): T[] {
  const { field, direction } = sort;
  if (field === 'name') return sortByName(albums, direction);

  // 同じ値のアルバムを名前の順にするため、先に名前の順に並べておく（取得した時に並べてあるため、速い）
  const byName = sortByName(albums);
  switch (field) {
    case 'artist':
      return groupAlbumsByArtist(byName, direction).flatMap((entry) =>
        sortByValue(entry.albums, (album) => album.year, 'asc')
      );
    case 'year':
      return sortByValue(byName, (album) => album.year, direction);
    case 'addedAt':
      // 日時は書式のそろった文字列のため、そのまま比べられる
      return sortByValue(byName, (album) => album.addedAt, direction);
  }
}

/** アルバムとその曲を、選んだ並び順に並べる（`sortAlbums`と同じ順。元の配列は変えない） */
export function sortAlbumGroups(groups: readonly AlbumGroup[], sort: AlbumSort): AlbumGroup[] {
  const albums = groups.map((group) => ({ ...albumGroupSummary(group), group }));
  return sortAlbums(albums, sort).map(({ group }) => group);
}
