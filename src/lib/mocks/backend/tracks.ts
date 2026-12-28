/**
 * ブラウザモック用のバックエンド: 曲の一覧・検索・削除
 *
 * Rustの`commands/tracks.rs`のコマンドと、その中で使う関数。
 */
import type {
  AlbumGroup,
  AlbumSummary,
  ArtistSummary,
  TagValueSummary,
  Track
} from '#lib/types/models.js';
import { albumAddedAt, albumYear } from '#lib/utils/albumArtists.js';
import { groupArtist, VARIOUS_ARTISTS } from '#lib/utils/albumKey.js';
import { hasValue, listedArtists, splitValues } from '#lib/utils/multiValue.js';
import { groupArtistSortName } from '#lib/utils/nameSort.js';
import { matchesSearchTerms, normalizeSearchText, searchTerms } from '#lib/utils/searchText.js';
import { trackSearchFields } from '#lib/utils/trackSearch.js';
import { forgetRemovedPath } from './removedTracks.js';
import { compareAsc, fail, now, orderBy, type SortKey, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 一覧を並べる時に比べる文字列（並び順に使う値。なければ名前。Rustの`sort_key`と同じ） */
const sortKeyOf = (item: { name: string; sortName?: string | null }) =>
  normalizeSearchText(item.sortName ?? item.name);

const bySortName = (
  a: { name: string; sortName?: string | null },
  b: { name: string; sortName?: string | null }
) => compareAsc(sortKeyOf(a), sortKeyOf(b));

/** 出現順を保ったままグループ化する */
function groupBy<T>(items: T[], key: (item: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const name = key(item);
    const group = groups.get(name);
    if (group) {
      group.push(item);
    } else {
      groups.set(name, [item]);
    }
  }
  return groups;
}

/** アーティストの詳細で、アルバムのない曲をまとめるアルバムの名前（Rustの`UNKNOWN_ALBUM`と同じ） */
const UNKNOWN_ALBUM = '不明なアルバム';

/** まとめたアーティストの、並び順に使う値（Rustの`ALBUM_ARTIST_SORT`と同じ） */
const groupArtistSort = (track: Track) => groupArtistSortName(track);

/** 曲のアーティストより先に使う、まとめるアルバムアーティスト（Rustの`GROUP_ALBUM_ARTIST`と同じ） */
const groupAlbumArtist = (track: Track) =>
  track.albumArtist ?? (track.compilation ? VARIOUS_ARTISTS : null);

/**
 * 一覧でまとめるアーティスト（`name`）の、並び順に使う値
 *
 * 曲のアーティストが複数ある曲は、読みも同じ数だけ区切って書かれている場合に、順に対応させる
 * （Rustの`find_artist_summaries`と同じ）。
 */
function listedArtistSort(track: Track, name: string): string | null {
  if (groupAlbumArtist(track) !== null) return groupArtistSort(track);
  const names = splitValues(track.artist);
  const sortNames = splitValues(track.sortTags.artist);
  return sortNames.length === names.length ? (sortNames[names.indexOf(name)] ?? null) : null;
}

/** 並び順に使う値のうち、最初に見つかったもの（なければnull） */
const firstSortName = (tracks: Track[], pick: (track: Track) => string | null) =>
  tracks.map(pick).find((value) => value !== null) ?? null;

/** アルバムの中の曲の並び（ディスク番号 → トラック番号 → タイトル。Rustの`ALBUM_TRACK_ORDER`と同じ） */
const albumTrackOrder: ((track: Track) => SortKey)[] = [
  (t) => t.discNumber ?? 1,
  (t) => t.trackNumber,
  (t) => t.title
];

function sumDuration(tracks: Track[]): number {
  return tracks.reduce((total, track) => total + (track.duration ?? 0), 0);
}

function toAlbumSummary(name: string, artist: string | null, tracks: Track[]): AlbumSummary {
  return {
    name,
    sortName: firstSortName(tracks, (track) => track.sortTags.album),
    artist,
    artistSortName: firstSortName(tracks, groupArtistSort),
    year: albumYear(tracks),
    addedAt: albumAddedAt(tracks),
    trackCount: tracks.length,
    totalDuration: sumDuration(tracks),
    representativeTrackId: tracks[0]?.id ?? ''
  };
}

/**
 * 曲を、アルバムごとにまとめる（アルバム名の順。Rustの`group_album_tracks`と同じ）
 *
 * アルバムのない曲は、`UNKNOWN_ALBUM`という名前のアルバムにまとめる。
 */
function toAlbumGroups(items: Track[]): AlbumGroup[] {
  const sorted = [...items].sort(
    orderBy((t) => t.album ?? UNKNOWN_ALBUM, groupArtist, ...albumTrackOrder)
  );
  const keyOf = (track: Track) =>
    JSON.stringify([track.album ?? UNKNOWN_ALBUM, groupArtist(track)]);
  return [...groupBy(sorted, keyOf)]
    .map(([, albumTracks]): AlbumGroup => {
      // アルバムの曲の一覧（`AlbumGroup`）には、まとめたアーティストの読み・年・追加した日時を含めない
      const {
        artistSortName: _artistSortName,
        year: _year,
        addedAt: _addedAt,
        ...summary
      } = toAlbumSummary(
        albumTracks[0].album ?? UNKNOWN_ALBUM,
        groupArtist(albumTracks[0]),
        albumTracks
      );
      return { ...summary, tracks: albumTracks };
    })
    .sort(bySortName);
}

const newestFirst = (a: Track, b: Track) => compareAsc(b.createdAt, a.createdAt);

const tracksWhere = (s: MockState, predicate: (track: Track) => boolean) =>
  s.tracks.filter(predicate).sort(newestFirst);

export function findTrack(s: MockState, id: string): Track {
  const track = s.tracks.find((t) => t.id === id);
  if (!track) fail('NOT_FOUND', 'トラックが見つかりません');
  return track;
}

/** トラックを、値ごとにまとめる（1曲が複数の値を持つ場合は、それぞれに入る。値のないトラックは含めない） */
function tracksByValues(s: MockState, values: (track: Track) => string[]): Map<string, Track[]> {
  const groups = new Map<string, Track[]>();
  for (const track of s.tracks) {
    for (const value of values(track)) {
      const group = groups.get(value);
      if (group) {
        group.push(track);
      } else {
        groups.set(value, [track]);
      }
    }
  }
  return groups;
}

/**
 * アーティストの曲を、アルバムごとにまとめる（アルバム名の順。アルバムのない曲は`UNKNOWN_ALBUM`にまとめる）
 *
 * アルバムは「アルバム名＋まとめるアーティスト」で分ける。アルバムの`artist`は、そのアルバムを
 * まとめるアーティスト（複数のアーティストの曲のアルバムでは、`A; B`の形）。
 */

/** ジャンル・作曲者の曲を並べる（アルバムをまとめるアーティスト → アルバム → アルバムの中の並び） */
const sortTagValueTracks = (items: Track[]) =>
  [...items].sort(orderBy(groupArtist, (t) => t.album, ...albumTrackOrder));

/** 値ごとに曲をまとめた一覧（ジャンル・作曲者。値が複数ある曲は、それぞれの値に入る） */
function tagValueSummaries(
  s: MockState,
  valueOf: (track: Track) => string | null
): TagValueSummary[] {
  return [...tracksByValues(s, (track) => splitValues(valueOf(track)))]
    .map(([name, items]) => ({
      name,
      trackCount: items.length,
      totalDuration: sumDuration(items),
      representativeTrackId: sortTagValueTracks(items)[0]?.id ?? ''
    }))
    .sort(bySortName);
}

/** 項目の値の一覧（アーティスト・ジャンルは、複数ある曲のそれぞれの値） */
function uniqueValues(s: MockState, key: 'artist' | 'album' | 'genre'): string[] {
  const values = new Set<string>();
  for (const track of s.tracks) {
    const value = track[key];
    if (value === null) continue;
    for (const each of key === 'album' ? [value] : splitValues(value)) values.add(each);
  }
  return [...values].sort(compareAsc);
}

function validateTrackIdsForDeletion(trackIds: string[]): void {
  if (trackIds.length === 0) fail('VALIDATION', '削除するトラックが指定されていません');
  trackIds.forEach(validateTrackId);
}

/**
 * 曲をライブラリから外し、削除した曲として記録する（Rustの`library::remove_tracks`）
 * @param shouldRecord - 記録する曲か（ファイルも消す削除では、ファイルが残るCUEシートの曲だけ）
 */
function removeAndRecordTracks(
  s: MockState,
  trackIds: string[],
  shouldRecord: (track: Track) => boolean
) {
  const targets = new Set(trackIds);
  const removedAt = now();
  for (const track of s.tracks.filter((t) => targets.has(t.id) && shouldRecord(t))) {
    forgetRemovedPath(s, track.filePath);
    s.removedTracks.push({
      id: crypto.randomUUID(),
      filePath: track.filePath,
      title: track.title,
      artist: track.artist,
      album: track.album,
      removedAt
    });
  }
  return removeTracks(s, trackIds);
}

export function removeTracks(s: MockState, trackIds: string[]): number {
  const targets = new Set(trackIds);
  const before = s.tracks.length;
  s.tracks = s.tracks.filter((track) => !targets.has(track.id));
  // ライブラリから外した曲の再生履歴は消える（DBの外部キーと同じ）
  s.playHistory = s.playHistory.filter((entry) => !targets.has(entry.trackId));
  // playlist_tracksのON DELETE CASCADEに相当（実装と同じくpositionは詰めない）
  for (const playlist of s.playlists) {
    playlist.tracks = playlist.tracks.filter((entry) => !targets.has(entry.trackId));
  }
  return before - s.tracks.length;
}

/** `commands/tracks.rs`のコマンド */
export function tracksHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getAllTracks'
  | 'searchTracks'
  | 'getUniqueArtists'
  | 'getUniqueAlbums'
  | 'getUniqueGenres'
  | 'getAlbums'
  | 'getAlbumTracks'
  | 'getArtists'
  | 'getArtistAlbums'
  | 'getAlbumArtistAlbums'
  | 'getGenres'
  | 'getGenreTracks'
  | 'getComposers'
  | 'getComposerTracks'
  | 'deleteTracksCommand'
  | 'deleteTracksWithFilesCommand'
  | 'canMoveToTrash'
> {
  return {
    getAllTracks: () => tracksWhere(s, () => true),
    // 実装と同じく、空白で区切った語をすべて含む曲を返す（途中の一致。大文字と小文字・
    // 全角と半角・ひらがなとカタカナを同じとみなす）
    searchTracks: (query) => {
      const terms = searchTerms(query);
      if (terms.length === 0) return [];
      return tracksWhere(s, (track) => matchesSearchTerms(trackSearchFields(track), terms));
    },
    getUniqueArtists: () => uniqueValues(s, 'artist'),
    getUniqueAlbums: () => uniqueValues(s, 'album'),
    getUniqueGenres: () => uniqueValues(s, 'genre'),
    // 「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる
    getAlbums: () => {
      const sorted = s.tracks
        .filter((track) => track.album !== null)
        .sort(orderBy((t) => t.album, groupArtist, ...albumTrackOrder));
      return [...groupBy(sorted, (track) => JSON.stringify([track.album, groupArtist(track)]))]
        .map(([, items]) => toAlbumSummary(items[0].album ?? '', groupArtist(items[0]), items))
        .sort(bySortName);
    },
    getAlbumTracks: (album, artist) =>
      s.tracks
        .filter((track) => track.album === album && groupArtist(track) === artist)
        .sort(orderBy(...albumTrackOrder)),
    // アルバムアーティスト（なければ曲のアーティスト。複数ある曲は、それぞれ）でまとめる
    getArtists: () =>
      [...tracksByValues(s, listedArtists)]
        .map(([name, items]): ArtistSummary => {
          const albums = toAlbumGroups(items);
          return {
            name,
            // 読みは、アーティストが1つの曲のものを使う（複数ある曲の読みは、順に対応させる）
            sortName: firstSortName(items, (track) => listedArtistSort(track, name)),
            albumCount: albums.length,
            trackCount: items.length,
            totalDuration: sumDuration(items),
            // 名前の順で最初のアルバムの最初の曲
            representativeTrackId: albums[0]?.representativeTrackId ?? ''
          };
        })
        .sort(bySortName),
    getArtistAlbums: (artist) =>
      toAlbumGroups(s.tracks.filter((track) => listedArtists(track).includes(artist))),
    // アルバムをまとめたアーティストで取得する（複数のアーティストの曲を分けない。アルバムのない曲は含めない）
    getAlbumArtistAlbums: (artist) =>
      toAlbumGroups(
        s.tracks.filter((track) => track.album !== null && groupArtist(track) === artist)
      ),
    // ジャンル・作曲者が複数ある曲は、それぞれの値に入る
    getGenres: () => tagValueSummaries(s, (track) => track.genre),
    getGenreTracks: (genre) =>
      sortTagValueTracks(s.tracks.filter((track) => hasValue(track.genre, genre))),
    getComposers: () => tagValueSummaries(s, (track) => track.details.composer),
    getComposerTracks: (composer) =>
      sortTagValueTracks(s.tracks.filter((track) => hasValue(track.details.composer, composer))),
    // ファイルは残すため、削除した曲として記録する（フォルダの取り込みで、読み込み直さない）
    deleteTracksCommand: (trackIds) => {
      validateTrackIdsForDeletion(trackIds);
      return removeAndRecordTracks(s, trackIds, () => true);
    },
    // 実ファイルは存在しないため、削除は常に成功したものとして扱う。CUEシートの曲は、ファイルが残るため、
    // 削除した曲として記録する
    deleteTracksWithFilesCommand: (trackIds) => {
      validateTrackIdsForDeletion(trackIds);
      return {
        successCount: removeAndRecordTracks(s, trackIds, (track) => track.cue !== null),
        failedCount: 0,
        failedTracks: []
      };
    },
    // macOSと同じく、ファイルはゴミ箱へ移すものとして扱う
    canMoveToTrash: () => true
  };
}
