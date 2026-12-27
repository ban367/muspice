/**
 * WebViewのlocalStorageに覚えるもの（ADR-162）
 *
 * 画面の見た目の好み（列・並び順・開閉など）を、ウィンドウごとの設定として覚える。アプリの設定
 * （`Settings`）と違い、Rust側には保存せず、バックアップにも入らない。
 *
 * 読み書きは、このモジュールの関数で行う（`localStorage`を直に使わない）。localStorageが使えない・
 * 容量が足りない時も、例外を外へ出さない（覚えられないだけで、動作には影響しない）。
 * キーは、すべて`STORAGE_KEYS`に置く。
 */

/** localStorageのキー（値の形は、使う側のモジュールが確かめる） */
export const STORAGE_KEYS = {
  /** 前回反映したテーマ（起動直後、設定を読み込むまでの間に使う） */
  theme: 'muspice:theme',
  /** 前回反映した言語（同上） */
  language: 'muspice:language',
  /** 前回開いていた画面のパス */
  lastPage: 'muspice:lastPage',
  rightSidebarPinned: 'muspice:rightSidebarPinned',
  autoShowSelectedTrack: 'muspice:autoShowSelectedTrack',
  gridDetailHeight: 'muspice:gridDetailHeight',
  columnWidths: 'muspice:columnWidths',
  playlistExportRelative: 'muspice:playlistExportRelative',
  displayModes: 'muspice:displayModes',
  playlistSort: 'muspice:playlistSort',
  smartPlaylistSort: 'muspice:smartPlaylistSort',
  collapsedPlaylistFolders: 'muspice:collapsedPlaylistFolders',
  /** アルバムの画面の、アルバムの並び順 */
  albumSort: 'muspice:albumSort',
  /** アーティストの画面の、アーティストの中のアルバムの並び順 */
  artistAlbumSort: 'muspice:artistAlbumSort',
  miniPlayerAlwaysOnTop: 'muspice:miniPlayerAlwaysOnTop',
  columnBrowserVisible: 'muspice:columnBrowserVisible',
  /** カラムブラウザに出す列 */
  columnBrowserColumns: 'muspice:columnBrowserColumns',
  equalizer: 'muspice:equalizer',
  convertOptions: 'muspice:convertOptions',
  fileOrganizeTemplate: 'muspice:fileOrganizeTemplate'
} as const;

/** 曲の一覧の、画面ごとの列と並び順のキーの頭（後ろに、画面のIDを付ける） */
const TRACK_LIST_VIEW_PREFIX = 'muspice:trackListView:';

/** 曲の一覧の、画面ごとの列と並び順のキー */
export function trackListViewKey(viewId: string): StorageKey {
  return `${TRACK_LIST_VIEW_PREFIX}${viewId}`;
}

export type StorageKey =
  (typeof STORAGE_KEYS)[keyof typeof STORAGE_KEYS] | `${typeof TRACK_LIST_VIEW_PREFIX}${string}`;

/** 覚えている文字列を読む（ない・読めない時はnull） */
export function readStoredText(key: StorageKey): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/**
 * 文字列を覚える
 * @returns 覚えられたか（覚えられなくても、動作には影響しない）
 */
export function writeStoredText(key: StorageKey, value: string): boolean {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

/** 覚えているJSONを読む（ない・読めない・壊れている時はnull。形は、呼び出し側が確かめる） */
export function readStoredJson(key: StorageKey): unknown {
  try {
    const stored = localStorage.getItem(key);
    return stored === null ? null : JSON.parse(stored);
  } catch {
    return null;
  }
}

/**
 * JSONにして覚える
 * @returns 覚えられたか（覚えられなくても、動作には影響しない）
 */
export function writeStoredJson(key: StorageKey, value: unknown): boolean {
  try {
    localStorage.setItem(key, JSON.stringify(value));
    return true;
  } catch {
    return false;
  }
}

/** 覚えているものを消す（消せなくても、動作には影響しない） */
export function removeStored(key: StorageKey): void {
  try {
    localStorage.removeItem(key);
  } catch {
    // 消せなくても動作には影響しない
  }
}
