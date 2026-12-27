/**
 * ライブラリの絞り込み（フィルタと、カラムブラウザ）
 *
 * 曲の一覧を、条件（評価・年・お気に入り）と、カラムブラウザの選択（ジャンル → 作曲者 →
 * アーティスト → アルバム）で絞り込む。取得済みの曲の一覧に対して計算する（ファイル・データベースは
 * 読まない）。
 *
 * 絞り込みの順は、条件 → カラムブラウザの列の順。カラムブラウザの各列には、その列より前の絞り込みに
 * 合う曲の値だけを出す。出す列は選べる（隠した列では、絞り込まない。ADR-189）。
 *
 * ジャンル・作曲者・アーティストが複数ある曲（`Rock; Pop`）は、それぞれの値の項目に入る（`multiValue`）。
 */
import type { Track } from '#lib/types/models.js';
import { albumKey, groupArtist } from './albumKey.js';
import { isOutsideMusicFolder } from './musicFolder.js';
import { listedArtists, splitValues } from './multiValue.js';
import { compareNames, groupArtistSortName } from './nameSort.js';

// ---------- フィルタ（評価・年・お気に入り・音楽フォルダの外） ----------

export interface TrackFilters {
  /** 評価の下限（半分の星の単位。7は星3.5。0は絞り込まない） */
  minRating: number;
  /** 年の範囲（どちらもその年を含む。nullは指定なし） */
  yearFrom: number | null;
  yearTo: number | null;
  /** お気に入りの曲だけにする */
  favoritesOnly: boolean;
  /** 音楽フォルダの外の曲だけにする（音楽フォルダが未設定なら、絞り込まない。ADR-084） */
  outsideMusicFolderOnly: boolean;
}

export const EMPTY_FILTERS: TrackFilters = {
  minRating: 0,
  yearFrom: null,
  yearTo: null,
  favoritesOnly: false,
  outsideMusicFolderOnly: false
};

/** 有効な条件の数（ボタンの印に出す。年の範囲は、片方だけでも1つと数える） */
export function countActiveFilters(filters: TrackFilters): number {
  return (
    (filters.minRating > 0 ? 1 : 0) +
    (filters.yearFrom !== null || filters.yearTo !== null ? 1 : 0) +
    (filters.favoritesOnly ? 1 : 0) +
    (filters.outsideMusicFolderOnly ? 1 : 0)
  );
}

/**
 * 条件に合う曲だけにする（条件がなければ、渡した配列をそのまま返す）
 *
 * 年の範囲を指定した場合、年のない曲は含めない。`musicFolderPath`は音楽フォルダ（未設定ならnull。
 * 「音楽フォルダの外の曲だけ」は、未設定なら絞り込まない）。
 */
export function applyTrackFilters(
  tracks: readonly Track[],
  filters: TrackFilters,
  musicFolderPath: string | null = null
): Track[] {
  if (countActiveFilters(filters) === 0) return tracks as Track[];
  const { minRating, yearFrom, yearTo, favoritesOnly } = filters;
  const hasYearRange = yearFrom !== null || yearTo !== null;
  const outsideOnly = filters.outsideMusicFolderOnly && musicFolderPath !== null;

  return tracks.filter((track) => {
    if (track.rating < minRating) return false;
    if (favoritesOnly && !track.isFavorite) return false;
    if (outsideOnly && !isOutsideMusicFolder(track.filePath, musicFolderPath)) return false;
    if (hasYearRange) {
      if (track.year === null) return false;
      if (yearFrom !== null && track.year < yearFrom) return false;
      if (yearTo !== null && track.year > yearTo) return false;
    }
    return true;
  });
}

// ---------- カラムブラウザ（ジャンル → 作曲者 → アーティスト → アルバム） ----------

/** カラムブラウザの列（並ぶ順。どの列を出しても、この順に絞り込む） */
export const BROWSER_COLUMNS = ['genres', 'composers', 'artists', 'albums'] as const;
export type BrowserColumn = (typeof BROWSER_COLUMNS)[number];

/** 既定で出す列（作曲者は、使う人が選んで出す） */
export const DEFAULT_BROWSER_COLUMNS: readonly BrowserColumn[] = ['genres', 'artists', 'albums'];

/** カラムブラウザで選んでいる項目（列ごとのキー。空は「すべて」） */
export type BrowserSelection = Record<BrowserColumn, string[]>;

export const EMPTY_SELECTION: BrowserSelection = {
  genres: [],
  composers: [],
  artists: [],
  albums: []
};

/** カラムブラウザの1項目 */
export interface BrowserItem {
  /** 選択に使うキー（値のない項目は、列ごとに決まった形になる） */
  key: string;
  /** 表示する名前（値のない項目はnull。「不明なジャンル」などは表示する側で出す） */
  name: string | null;
  /** アルバムの、まとめたアーティスト（同じ名前のアルバムを見分けるために出す） */
  artist?: string | null;
  /** 同じ名前の項目が、一覧にほかにもあるか（アルバムの列で、アーティストも出す目印） */
  hasSameName?: boolean;
  /** その項目の曲数 */
  count: number;
}

/** 各列の項目（出していない列は、空）と、選択で絞り込んだ曲 */
export interface BrowserResult extends Record<BrowserColumn, BrowserItem[]> {
  /** 今の一覧にある項目だけにした選択（上の列の絞り込みでなくなった項目は外す） */
  selection: BrowserSelection;
  /** 選択で絞り込んだ曲 */
  tracks: Track[];
}

/** 値のないジャンル・作曲者・アーティストのキー（空の文字列は、タグの値としては入らない） */
const UNKNOWN_KEY = '';

/** 集計の途中の項目（並び順に使う値は、最初に見つかったものを使う） */
interface Bucket extends BrowserItem {
  sortName: string | null;
}

/** 曲を、キーごとに数える（1曲が複数の項目に入ることがある） */
function collect(
  tracks: readonly Track[],
  describe: (track: Track) => Omit<Bucket, 'count'>[]
): BrowserItem[] {
  const buckets = new Map<string, Bucket>();
  for (const track of tracks) {
    for (const item of describe(track)) {
      const bucket = buckets.get(item.key);
      if (bucket) {
        bucket.count++;
        bucket.sortName ??= item.sortName;
      } else {
        buckets.set(item.key, { ...item, count: 1 });
      }
    }
  }

  return [...buckets.values()]
    .sort((a, b) => {
      // 値のない項目は、最後に並べる
      if ((a.name === null) !== (b.name === null)) return a.name === null ? 1 : -1;
      return (
        compareNames(a.sortName || a.name || '', b.sortName || b.name || '') ||
        compareNames(a.artist ?? '', b.artist ?? '')
      );
    })
    .map(({ sortName: _sortName, ...item }) => item);
}

/** 同じ名前の項目が複数ある場合に、目印を付ける（別のアーティストの、同じ名前のアルバム） */
function markSameNames(items: BrowserItem[]): BrowserItem[] {
  const counts = new Map<string | null, number>();
  for (const item of items) counts.set(item.name, (counts.get(item.name) ?? 0) + 1);
  return items.map((item) =>
    (counts.get(item.name) ?? 0) > 1 ? { ...item, hasSameName: true } : item
  );
}

/** 列の1項目の、曲から分かる中身（件数は、集計で数える） */
type Entry = Omit<Bucket, 'count'>;

/** 値ごとの項目（値がなければ、値のない項目の1つ） */
function valueEntries(values: string[], sortName: string | null = null): Entry[] {
  return values.length > 0
    ? values.map((value) => ({ key: value, name: value, sortName }))
    : [{ key: UNKNOWN_KEY, name: null, sortName: null }];
}

/** 列ごとの、曲が入る項目（値が複数ある曲は、それぞれの項目に入る） */
const COLUMN_ENTRIES: Record<BrowserColumn, (track: Track) => Entry[]> = {
  genres: (track) => valueEntries(splitValues(track.genre)),
  composers: (track) => valueEntries(splitValues(track.details.composer)),
  // まとめるアーティスト（アルバムアーティスト。なければ曲のアーティスト）。並び順に使う値は、アーティストが
  // 1つの曲のものだけを使う（複数ある曲の読みは、どのアーティストのものか分からないため）
  artists: (track) => {
    const artists = listedArtists(track);
    return valueEntries(artists, artists.length <= 1 ? groupArtistSortName(track) : null);
  },
  // 同じ名前のアルバムでも、まとめるアーティストが違えば別の項目
  albums: (track) => {
    const artist = groupArtist(track);
    return [
      {
        key: albumKey({ name: track.album ?? '', artist }),
        name: track.album,
        artist,
        sortName: track.sortTags.album
      }
    ];
  }
};

/** 選んだ項目に合う曲だけにする（何も選んでいなければ、すべて） */
function narrow(
  tracks: readonly Track[],
  selected: readonly string[],
  keysOf: (track: Track) => string[]
): readonly Track[] {
  if (selected.length === 0) return tracks;
  const keys = new Set(selected);
  return tracks.filter((track) => keysOf(track).some((key) => keys.has(key)));
}

/** 今の一覧にある項目だけを、選択に残す */
function keepExisting(selected: readonly string[], items: readonly BrowserItem[]): string[] {
  if (selected.length === 0) return [];
  const keys = new Set(items.map((item) => item.key));
  return selected.filter((key) => keys.has(key));
}

/**
 * カラムブラウザの各列の項目と、選択で絞り込んだ曲を求める
 *
 * 列には、それより前の列の選択に合う曲の項目だけを出す。出していない列は、項目を空にし、選択も外す
 * （見えない選択で、絞り込まない）。
 * @param columns - 出している列（順は問わない）
 */
export function browseTracks(
  tracks: readonly Track[],
  selection: BrowserSelection,
  columns: readonly BrowserColumn[] = DEFAULT_BROWSER_COLUMNS
): BrowserResult {
  const items: Record<BrowserColumn, BrowserItem[]> = {
    genres: [],
    composers: [],
    artists: [],
    albums: []
  };
  const kept = { ...EMPTY_SELECTION };
  let narrowed = tracks;

  for (const column of BROWSER_COLUMNS) {
    if (!columns.includes(column)) continue;
    const entriesOf = COLUMN_ENTRIES[column];
    const collected = collect(narrowed, entriesOf);
    items[column] = column === 'albums' ? markSameNames(collected) : collected;
    kept[column] = keepExisting(selection[column], items[column]);
    narrowed = narrow(narrowed, kept[column], (track) => entriesOf(track).map(({ key }) => key));
  }

  return { ...items, selection: kept, tracks: narrowed as Track[] };
}

/** 1つの列の選択を変える（上の列を変えたら、下の列の選択は解除する） */
export function selectInColumn(
  selection: BrowserSelection,
  column: BrowserColumn,
  keys: string[]
): BrowserSelection {
  const index = BROWSER_COLUMNS.indexOf(column);
  const next = { ...EMPTY_SELECTION };
  for (const upper of BROWSER_COLUMNS.slice(0, index)) next[upper] = selection[upper];
  next[column] = keys;
  return next;
}

/**
 * 列を出す・隠す（最後の1列は隠せない。並ぶ順は、いつも同じ）
 */
export function toggleBrowserColumn(
  columns: readonly BrowserColumn[],
  column: BrowserColumn
): BrowserColumn[] {
  const next = BROWSER_COLUMNS.filter((each) =>
    each === column ? !columns.includes(each) : columns.includes(each)
  );
  return next.length > 0 ? next : [...columns];
}

/** カラムブラウザで、何かを選んでいるか */
export function hasBrowserSelection(selection: BrowserSelection): boolean {
  return BROWSER_COLUMNS.some((column) => selection[column].length > 0);
}

/**
 * 項目のクリックによる選択（その列の、新しい選択を返す）
 *
 * - そのままクリック: その項目だけを選ぶ
 * - Cmd / Ctrl を押しながら: その項目の選択を切り替える（複数選べる）
 * - Shift を押しながら: 最後に選んだ項目から、その項目までを選ぶ
 * @param items - 列の項目（表示順）
 * @param selected - その列の今の選択（最後の要素が、最後に選んだ項目）
 */
export function clickBrowserItem(
  items: readonly BrowserItem[],
  selected: readonly string[],
  key: string,
  modifiers: { toggleKey: boolean; shiftKey: boolean }
): string[] {
  if (modifiers.shiftKey && selected.length > 0) {
    const keys = items.map((item) => item.key);
    const from = keys.indexOf(selected[selected.length - 1]);
    const to = keys.indexOf(key);
    if (from >= 0 && to >= 0) {
      const range = keys.slice(Math.min(from, to), Math.max(from, to) + 1);
      // 最後に選んだ項目（範囲の起点）を、最後の要素のままにする
      const anchor = keys[from];
      return [...range.filter((k) => k !== anchor), anchor];
    }
  }
  if (modifiers.toggleKey) {
    return selected.includes(key) ? selected.filter((k) => k !== key) : [...selected, key];
  }
  return [key];
}
