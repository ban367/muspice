/**
 * ライブラリの画面の表（ADR-160）
 *
 * サイドバーの項目・ページの見出し・設定の「サイドバーに表示する項目」は、この表から作る。
 * 画面を足す時は、Rustの`SidebarItem`に値を足し、この表に1行足して、ルート（`routes/(app)/library/…`）を作る
 * （表に行がないと、型チェックが通らない）。
 */

import { m } from '#lib/i18n/i18n.svelte.js';
import type { SidebarItem } from '#lib/types/models.js';

/** アイコンの形（24×24の枠に、線で描く。`#lib/components/ui`の`NavIcon`が描く） */
export interface NavIconShape {
  /** `<path>`の`d` */
  paths: readonly string[];
  /** `<circle>`の、中心のx・中心のy・半径 */
  circles?: readonly (readonly [number, number, number])[];
  /** 線の端と角を丸くするか */
  rounded?: boolean;
}

/** ライブラリの画面（サイドバーで隠せる項目と、見つからない曲の画面） */
export type LibraryScreenId = SidebarItem | 'missing';

/** サイドバーの見出し */
export type LibrarySectionId = 'browse' | 'library';

/** 表の1行 */
interface ScreenDefinition {
  /** 画面のパス（先頭の`/`なし。`resolve`へ渡す） */
  route: string;
  section: LibrarySectionId;
  icon: NavIconShape;
  /** 画面の名前（サイドバー・ページの見出し・設定で同じ文を使う） */
  label: () => string;
}

const rounded = (...paths: string[]): NavIconShape => ({ paths, rounded: true });

/** 画面ごとの定義（並びは、サイドバーに出す順） */
const SCREENS = {
  songs: {
    route: 'library/songs',
    section: 'browse',
    icon: {
      paths: ['M9 18V5l12-2v13'],
      circles: [
        [6, 18, 3],
        [18, 16, 3]
      ]
    },
    label: () => m.sidebar.songs
  },
  albums: {
    route: 'library/albums',
    section: 'browse',
    icon: {
      paths: [],
      circles: [
        [12, 12, 10],
        [12, 12, 3]
      ]
    },
    label: () => m.sidebar.albums
  },
  artists: {
    route: 'library/artists',
    section: 'browse',
    icon: { paths: ['M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2'], circles: [[12, 7, 4]] },
    label: () => m.sidebar.artists
  },
  genres: {
    route: 'library/genres',
    section: 'browse',
    icon: {
      paths: [
        'M4 19.5A2.5 2.5 0 0 1 6.5 17H20',
        'M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z'
      ]
    },
    label: () => m.sidebar.genres
  },
  folders: {
    route: 'library/folders',
    section: 'browse',
    icon: rounded('M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z'),
    label: () => m.sidebar.folders
  },
  years: {
    route: 'library/years',
    section: 'browse',
    icon: rounded(
      'M8 7V3m8 4V3m-9 8h10M5 21h14a2 2 0 002-2V7a2 2 0 00-2-2H5a2 2 0 00-2 2v12a2 2 0 002 2z'
    ),
    label: () => m.sidebar.years
  },
  favorites: {
    route: 'library/favorites',
    section: 'library',
    icon: rounded(
      'M4.318 6.318a4.5 4.5 0 000 6.364L12 20.364l7.682-7.682a4.5 4.5 0 00-6.364-6.364L12 7.636l-1.318-1.318a4.5 4.5 0 00-6.364 0z'
    ),
    label: () => m.sidebar.favorites
  },
  recentlyAdded: {
    route: 'library/recent',
    section: 'library',
    icon: rounded('M12 9v3m0 0v3m0-3h3m-3 0H9m12 0a9 9 0 11-18 0 9 9 0 0118 0z'),
    label: () => m.sidebar.recentlyAdded
  },
  playHistory: {
    route: 'library/history',
    section: 'library',
    icon: rounded('M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z'),
    label: () => m.sidebar.playHistory
  },
  mostPlayed: {
    route: 'library/mostplayed',
    section: 'library',
    icon: rounded('M13 7h8m0 0v8m0-8l-8 8-4-4-6 6'),
    label: () => m.sidebar.mostPlayed
  },
  duplicates: {
    route: 'library/duplicates',
    section: 'library',
    icon: rounded(
      'M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z'
    ),
    label: () => m.sidebar.duplicates
  },
  // 設定では隠せない。見つからない曲がある時だけ、サイドバーに出す（ADR-117）
  missing: {
    route: 'library/missing',
    section: 'library',
    icon: rounded(
      'M12 9v4m0 4h.01M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z'
    ),
    label: () => m.sidebar.missing
  }
} as const satisfies Record<LibraryScreenId, ScreenDefinition>;

/** ライブラリの画面のパス（ルートがないパスを書くと、`resolve`へ渡す所で型チェックが通らない） */
export type LibraryRoute = (typeof SCREENS)[LibraryScreenId]['route'];

export interface LibraryScreen extends Omit<ScreenDefinition, 'route'> {
  id: LibraryScreenId;
  route: LibraryRoute;
}

/** ライブラリの画面（サイドバーに出す順） */
export const LIBRARY_SCREENS: readonly LibraryScreen[] = (
  Object.keys(SCREENS) as LibraryScreenId[]
).map((id) => ({ id, ...SCREENS[id] }));

/** ライブラリの画面を返す */
export function libraryScreen(id: LibraryScreenId): LibraryScreen {
  return { id, ...SCREENS[id] };
}

/** サイドバーの見出しと、その下に並べる画面（出す順） */
export const LIBRARY_SECTIONS: readonly {
  id: LibrarySectionId;
  title: () => string;
  screens: readonly LibraryScreen[];
}[] = [
  { id: 'browse' as const, title: () => m.sidebar.browse },
  { id: 'library' as const, title: () => m.sidebar.library }
].map((section) => ({
  ...section,
  screens: LIBRARY_SCREENS.filter((screen) => screen.section === section.id)
}));

/** 設定で、サイドバーに出すかを選べる項目（サイドバーに並ぶ順） */
export const SIDEBAR_ITEMS: readonly SidebarItem[] = LIBRARY_SCREENS.map(
  (screen) => screen.id
).filter((id): id is SidebarItem => id !== 'missing');

/** プレイリストの一覧のアイコン */
export const PLAYLISTS_ICON: NavIconShape = rounded('M4 6h16M4 10h16M4 14h16M4 18h16');
