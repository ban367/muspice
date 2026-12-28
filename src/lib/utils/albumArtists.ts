/**
 * アルバムアーティスト（アルバムの画面のリスト表示の左の一覧）
 *
 * アルバムを、まとめたアーティスト（`AlbumSummary`の`artist`。アルバムアーティスト、なければ曲の
 * アーティスト）ごとに分ける。アーティストの画面と違い、複数のアーティストの曲のアルバム（`A; B`）を
 * 分けないため、どのアルバムも1つのアルバムアーティストの下に1回だけ入る（Rustの`find_album_artist_albums`と同じ）。
 */
import type { AlbumGroup, AlbumSummary, Track } from '#lib/types/models.js';
import { compareNames, groupArtistSortName } from './nameSort.js';
import type { SortDirection } from './trackSort.js';

/** アルバムアーティストの一覧の1件 */
export interface AlbumArtistEntry<T extends AlbumSummary = AlbumSummary> {
  /** 一覧の中で見分けるキー（アーティストのないアルバムもあるため、名前ではなくこれで見分ける） */
  key: string;
  /** アルバムをまとめたアーティスト（アルバムアーティストも曲のアーティストもないアルバムはnull） */
  name: string | null;
  /** 並び順に使う値（アルバムのうち最初に見つかったもの。なければnullで、`name`で並べる） */
  sortName: string | null;
  /** アルバム（渡したアルバムの一覧の順） */
  albums: T[];
  /** アルバムアートに使う曲（最初のアルバムの代表の曲） */
  representativeTrackId: string;
}

/** アルバムの画面の絞り込みの対象（アルバム名・アーティスト。グリッドとリスト表示で同じ） */
export function albumSearchFields(album: Pick<AlbumSummary, 'name' | 'artist'>): (string | null)[] {
  return [album.name, album.artist];
}

/** アルバムアーティストを見分けるキー（アーティストのないアルバムと、空の名前を区別する） */
export function albumArtistKey(artist: string | null): string {
  return JSON.stringify(artist);
}

/**
 * アルバムを、アルバムアーティストごとに分ける（名前の順。アーティストのないアルバムは、向きにかかわらず最後）
 * @param direction - アルバムアーティストの名前の向き
 */
export function groupAlbumsByArtist<T extends AlbumSummary>(
  albums: readonly T[],
  direction: SortDirection = 'asc'
): AlbumArtistEntry<T>[] {
  const entries = new Map<string, AlbumArtistEntry<T>>();
  for (const album of albums) {
    const key = albumArtistKey(album.artist);
    const entry = entries.get(key);
    if (entry) {
      entry.albums.push(album);
      entry.sortName ??= album.artistSortName;
    } else {
      entries.set(key, {
        key,
        name: album.artist,
        sortName: album.artistSortName,
        albums: [album],
        representativeTrackId: album.representativeTrackId
      });
    }
  }
  const sign = direction === 'asc' ? 1 : -1;
  return [...entries.values()].sort((a, b) => {
    if (a.name === null || b.name === null)
      return Number(a.name === null) - Number(b.name === null);
    // 読みが同じ別のアーティストは、名前で並べる
    return (
      sign *
      (compareNames(a.sortName || a.name, b.sortName || b.name) || compareNames(a.name, b.name))
    );
  });
}

/**
 * アルバムの年（曲の年のうち、最も多いもの。同じ数なら古い方。Rustの`most_common_year`と同じ。ADR-177）
 *
 * 年のある曲がなければnull。アルバムのない曲のまとまり（アーティストの詳細の「不明なアルバム」）は、
 * 発売した年がないため、曲に年があってもnull。
 */
export function albumYear(tracks: readonly Pick<Track, 'album' | 'year'>[]): number | null {
  const counts = new Map<number, number>();
  for (const { album, year } of tracks) {
    if (album !== null && year !== null) counts.set(year, (counts.get(year) ?? 0) + 1);
  }
  const [mostCommon] = [...counts].sort(
    ([yearA, countA], [yearB, countB]) => countB - countA || yearA - yearB
  );
  return mostCommon?.[0] ?? null;
}

/** アルバムを追加した日時（アルバムの曲のうち、最も新しいもの。Rustの`AlbumSummary::added_at`と同じ） */
export function albumAddedAt(tracks: readonly Pick<Track, 'createdAt'>[]): string {
  // 日時は書式のそろった文字列のため、そのまま比べられる
  return tracks.reduce((latest, { createdAt }) => (createdAt > latest ? createdAt : latest), '');
}

/**
 * アルバムとその曲を、アルバムの一覧の1件の形にする（情報パネル・メニューに渡す・並べ替えに使う）
 *
 * まとめたアーティストの読みは、アルバムの一覧と同じく、アルバムの曲のうち最初に見つかったもの。
 */
export function albumGroupSummary(album: AlbumGroup): AlbumSummary {
  const { tracks, ...summary } = album;
  return {
    ...summary,
    artistSortName: tracks.map(groupArtistSortName).find((value) => value !== null) ?? null,
    year: albumYear(tracks),
    addedAt: albumAddedAt(tracks)
  };
}
