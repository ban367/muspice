/**
 * 曲の一覧の中の、検索とフィルタの状態（ADR-187）
 *
 * プレイリスト・お気に入りなど、曲の画面のほかの一覧が、画面ごとに1つ持つ（`useTrackNarrowing`で作る）。
 * 入力欄は`TrackNarrowingControls`が出し、画面は`apply`で絞り込んだ曲を一覧へ渡す。
 */
import type { Track } from '#lib/types/models.js';
import { createSearchDebounce } from './debounce.js';
import { EMPTY_FILTERS, applyTrackFilters, countActiveFilters } from './trackFilter.js';
import type { TrackFilters } from './trackFilter.js';
import { filterTracksByQuery } from './trackSearch.js';

export class TrackNarrowing {
  /** 入力欄の文字 */
  #searchTerm = $state('');
  /** 絞り込みに使う検索語（入力が止まってから、`#searchTerm`に追い付く） */
  #query = $state('');
  readonly #debounce = createSearchDebounce((value) => {
    this.#query = value.trim();
  });
  readonly #musicFolderPath: () => string | null;

  /** フィルタ（評価・年・お気に入りなど。変更は、オブジェクトごと代入する） */
  filters = $state.raw<TrackFilters>(EMPTY_FILTERS);

  /**
   * @param musicFolderPath - 音楽フォルダを返す関数（「音楽フォルダの外の曲のみ」に使う。未設定ならnull）
   */
  constructor(musicFolderPath: () => string | null) {
    this.#musicFolderPath = musicFolderPath;
  }

  /** 音楽フォルダ（未設定ならnull） */
  get musicFolderPath(): string | null {
    return this.#musicFolderPath();
  }

  /** 検索欄の文字（代入すると、入力が止まった後に絞り込む） */
  get searchTerm(): string {
    return this.#searchTerm;
  }

  set searchTerm(value: string) {
    this.#searchTerm = value;
    this.#debounce.handleInput(value);
  }

  /** 検索かフィルタで、絞り込んでいるか */
  get isActive(): boolean {
    return this.#query !== '' || countActiveFilters(this.filters) > 0;
  }

  /** 検索とフィルタの両方に合う曲だけにする（絞り込んでいなければ、渡した配列をそのまま返す） */
  apply(tracks: Track[]): Track[];
  apply(tracks: Track[] | null): Track[] | null;
  apply(tracks: Track[] | null): Track[] | null {
    if (tracks === null) return null;
    return applyTrackFilters(
      filterTracksByQuery(tracks, this.#query),
      this.filters,
      this.musicFolderPath
    );
  }

  /** 検索だけを解除する */
  clearSearch(): void {
    this.cancelPendingSearch();
    this.#searchTerm = '';
    this.#query = '';
  }

  /** 検索とフィルタを、すべて解除する */
  clear(): void {
    this.clearSearch();
    this.filters = EMPTY_FILTERS;
  }

  /** 入力が止まるのを待っている検索を取り消す（画面を閉じる時に呼ぶ） */
  cancelPendingSearch(): void {
    this.#debounce.cancel();
  }
}
