/**
 * 曲の画面の絞り込みの状態（カラムブラウザの表示と選択・フィルタ）
 *
 * カラムブラウザを出すかどうかと、出す列は、localStorageに保存する。選択とフィルタは、アプリを開いている
 * 間だけ覚える（ほかの画面へ移って戻っても残る。起動し直すと、すべての曲から始まる）。
 */
import {
  BROWSER_COLUMNS,
  DEFAULT_BROWSER_COLUMNS,
  EMPTY_FILTERS,
  EMPTY_SELECTION,
  countActiveFilters,
  hasBrowserSelection,
  type BrowserColumn,
  type BrowserSelection,
  type TrackFilters
} from '#lib/utils/trackFilter.js';
import {
  STORAGE_KEYS,
  readStoredJson,
  readStoredText,
  writeStoredJson,
  writeStoredText
} from '#lib/utils/storage.js';

function loadVisible(): boolean {
  return readStoredText(STORAGE_KEYS.columnBrowserVisible) === 'true';
}

/** 覚えている列を読む（知らない列は除く。1つも残らなければ、既定の列） */
function loadColumns(): readonly BrowserColumn[] {
  const stored = readStoredJson(STORAGE_KEYS.columnBrowserColumns);
  if (!Array.isArray(stored)) return DEFAULT_BROWSER_COLUMNS;
  const columns = BROWSER_COLUMNS.filter((column) => stored.includes(column));
  return columns.length > 0 ? columns : DEFAULT_BROWSER_COLUMNS;
}

class LibraryBrowserState {
  #isVisible = $state(loadVisible());
  #columns = $state.raw<readonly BrowserColumn[]>(loadColumns());

  /** カラムブラウザで選んでいる項目（変更は、オブジェクトごと代入する） */
  selection = $state.raw<BrowserSelection>(EMPTY_SELECTION);

  /** フィルタ（評価・年・お気に入り。変更は、オブジェクトごと代入する） */
  filters = $state.raw<TrackFilters>(EMPTY_FILTERS);

  /** カラムブラウザを出すか（localStorageに保存） */
  get isVisible(): boolean {
    return this.#isVisible;
  }

  set isVisible(value: boolean) {
    this.#isVisible = value;
    // 隠している間の選択は見えないため、隠す時に解除する
    if (!value) this.selection = EMPTY_SELECTION;
    writeStoredText(STORAGE_KEYS.columnBrowserVisible, String(value));
  }

  /** カラムブラウザに出す列（localStorageに保存。変更は、配列ごと代入する） */
  get columns(): readonly BrowserColumn[] {
    return this.#columns;
  }

  set columns(value: readonly BrowserColumn[]) {
    this.#columns = value;
    // 隠した列の選択は見えないため、解除する（出している列の選択は残す）
    const next = { ...this.selection };
    for (const column of BROWSER_COLUMNS) {
      if (!value.includes(column)) next[column] = [];
    }
    this.selection = next;
    writeStoredJson(STORAGE_KEYS.columnBrowserColumns, value);
  }

  /** カラムブラウザの選択か、フィルタで絞り込んでいるか */
  get isActive(): boolean {
    return hasBrowserSelection(this.selection) || countActiveFilters(this.filters) > 0;
  }

  /** 選択とフィルタを、すべて解除する */
  clear(): void {
    this.selection = EMPTY_SELECTION;
    this.filters = EMPTY_FILTERS;
  }
}

export const libraryBrowser = new LibraryBrowserState();
