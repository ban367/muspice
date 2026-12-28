/**
 * アルバムの並び順の選択（ADR-177）
 *
 * アルバムの画面と、アーティストの画面（アーティストの中のアルバム）で、別々に覚える。
 * localStorageに保存する（画面の表示の好みのため、Rust側の設定には入れない）。
 */
import {
  ALBUM_SORT_FIELDS,
  ARTIST_ALBUM_SORT_FIELDS,
  DEFAULT_ALBUM_SORT,
  DEFAULT_ARTIST_ALBUM_SORT,
  parseAlbumSort,
  type AlbumSort
} from '#lib/utils/albumSort.js';
import { STORAGE_KEYS, readStoredJson, writeStoredJson } from '#lib/utils/storage.js';

class AlbumSortState {
  #albums = $state.raw<AlbumSort>(
    parseAlbumSort(readStoredJson(STORAGE_KEYS.albumSort), ALBUM_SORT_FIELDS) ?? DEFAULT_ALBUM_SORT
  );
  #artistAlbums = $state.raw<AlbumSort>(
    parseAlbumSort(readStoredJson(STORAGE_KEYS.artistAlbumSort), ARTIST_ALBUM_SORT_FIELDS) ??
      DEFAULT_ARTIST_ALBUM_SORT
  );

  /** アルバムの画面の並び順（グリッド表示と、リスト表示の右のペイン） */
  get albums(): AlbumSort {
    return this.#albums;
  }

  set albums(value: AlbumSort) {
    this.#albums = value;
    writeStoredJson(STORAGE_KEYS.albumSort, value);
  }

  /** アーティストの中のアルバムの並び順（アーティストの詳細と、アーティストの曲の再生・追加） */
  get artistAlbums(): AlbumSort {
    return this.#artistAlbums;
  }

  set artistAlbums(value: AlbumSort) {
    this.#artistAlbums = value;
    writeStoredJson(STORAGE_KEYS.artistAlbumSort, value);
  }
}

/** アルバムの並び順の選択 */
export const albumSort = new AlbumSortState();
