/**
 * 「何が変わったか」ごとの、キャッシュの無効化
 *
 * 無効化するキーを、ミューテーションごとに手で並べると、同じ出来事（プレイリストを消した・
 * オートプレイリストを消した）で、並べるキーが食い違う。2つ以上のキーを無効化するもの・複数の
 * ミューテーションやモジュールが同じ出来事を扱うものは、ここに置いて、呼ぶ側はそれを呼ぶ
 * （1つのキーだけを、その一覧を変えたミューテーションが無効化するものは、その場に書いてよい）。
 */
import type { QueryClient } from '@tanstack/svelte-query';
import { queryKeys } from './keys.js';

/**
 * デバイスが同期する対象（プレイリスト・オートプレイリスト）が消えた時
 *
 * DBは、外部キーで、デバイスの選択（`sync_device_playlists`・`sync_device_smart_playlists`）からも
 * 外す。キャッシュのデバイスの一覧に、消したIDが残っていると、デバイスの画面で別の項目を切り替えた時に、
 * 消したIDごと保存しようとして失敗する。デバイスの一覧と、同期する内容の見通しを取り直す。
 */
export function invalidateDeviceSelections(queryClient: QueryClient): void {
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
  invalidateSyncSummaries(queryClient);
}

/**
 * デバイスが同期する内容の見通し（曲数・サイズ）が変わった時
 *
 * 同期する対象は、プレイリスト・オートプレイリスト・ライブラリ全体から選ぶ。曲が増減した・
 * ファイルのサイズが変わった時のほか、プレイリストの曲を変えた時、オートプレイリストの条件に使う値
 * （評価・お気に入り）や条件そのものを変えた時にも変わる。
 */
export function invalidateSyncSummaries(queryClient: QueryClient): void {
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncSelectionSummaries });
  for (const listener of syncContentListeners) listener();
}

const syncContentListeners = new Set<() => void>();

/**
 * デバイスが同期する内容が変わった（`invalidateSyncSummaries`）ことを受け取る
 *
 * 同期の前の確認（`#lib/stores/deviceSync.svelte`）が、調べた後の変更に気づくために使う
 * （結果をキャッシュに持たないため、無効化では分からない）。
 * @returns 受け取るのをやめる関数
 */
export function onSyncContentsChanged(listener: () => void): () => void {
  syncContentListeners.add(listener);
  return () => {
    syncContentListeners.delete(listener);
  };
}

/**
 * 曲の一覧と、アルバム・アーティスト・ジャンル・作曲者の一覧を無効化（インポート・メタデータ編集時）
 *
 * `queryKeys.tracks.all`をプレフィックスに持つ全クエリ（全曲の一覧・検索・フィルタ・
 * アルバムやプレイリストの曲など）を無効化する。
 */
export function invalidateTrackListQueries(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.all });
  void queryClient.invalidateQueries({ queryKey: queryKeys.albums.list });
  void queryClient.invalidateQueries({ queryKey: queryKeys.artists.list });
  void queryClient.invalidateQueries({ queryKey: queryKeys.genres.list });
  void queryClient.invalidateQueries({ queryKey: queryKeys.composers.list });
  void queryClient.invalidateQueries({ queryKey: queryKeys.unique.all });
  // デバイスの同期する内容の見通し（曲数・サイズ）も変わる（オートプレイリストの曲・ファイルのサイズ）
  invalidateSyncSummaries(queryClient);
  // プレイリストは除外（プレイリストに入っている曲のIDは変わらない）
}

/**
 * 全トラック関連クエリとプレイリストを無効化（トラックの削除時、他のウィンドウでライブラリが変わった時）
 *
 * トラックを削除するとプレイリストの中からも消えるため、プレイリストも無効化する。
 */
export function invalidateAllTrackQueries(queryClient: QueryClient) {
  invalidateTrackListQueries(queryClient);
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
}

/**
 * ライブラリが変わった時（`LibraryChanged`。インポート・再スキャン・ファイルの整理・ライブラリフォルダの
 * 削除と付け替え・音楽フォルダの設定・ほかのウィンドウでの変更）に、曲・プレイリストと、ライブラリフォルダ・
 * 音楽フォルダを無効化する
 *
 * ライブラリフォルダの一覧は、フォルダ別の画面が木の根に使う（古いままだと、新しいフォルダの曲が
 * 曲ごとの根に分かれて出る）。
 */
export function invalidateLibraryQueries(queryClient: QueryClient) {
  invalidateAllTrackQueries(queryClient);
  // 音楽フォルダを変えてライブラリを置き換えると、プレイリストのフォルダも消える（ADR-086）
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
  void queryClient.invalidateQueries({ queryKey: queryKeys.libraryFolders });
  void queryClient.invalidateQueries({ queryKey: queryKeys.musicFolder });
  // ライブラリを置き換えると、プレイリストがすべて消え、デバイスが同期する対象からも外れる（ADR-086）。
  // 曲が消えると、再生履歴の行も消える（オートプレイリストの一覧は、ライブラリが変わっても変わらない。
  // その曲は、上の`tracks.all`で取り直す）
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncDevices });
  void queryClient.invalidateQueries({ queryKey: queryKeys.playHistory });
}

/**
 * タグを書き換えた後に、ファイルから読んだタグのキャッシュを捨て、歌詞を読み直す
 */
export function invalidateTagQueries(queryClient: QueryClient) {
  queryClient.removeQueries({ queryKey: queryKeys.trackTags.all });
  void queryClient.invalidateQueries({ queryKey: queryKeys.trackLyrics.all });
}

/**
 * プレイリストの一覧を無効化し、曲を変えたプレイリストがあれば、その曲も無効化する
 *
 * 曲を取り直すのは、曲を変えた（追加・削除・並べ替え）プレイリストだけ。ほかのプレイリストは取り直さない。
 * オートプレイリストの曲も取り直さない（開くたびに取り直す。評価を下げた曲が、無関係な操作でその場から
 * 消えない。ADR-042）。
 * @param changedPlaylistId 曲を変えたプレイリスト（一覧だけを変えた場合はnull）
 */
export function invalidatePlaylistQueries(
  queryClient: QueryClient,
  changedPlaylistId: string | null
) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
  // デバイスが同期するプレイリスト（曲・削除）が変わると、見通しも変わる
  invalidateSyncSummaries(queryClient);
  if (changedPlaylistId !== null) {
    void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.playlist(changedPlaylistId) });
  }
}

/** フォルダの変更の後に、フォルダとプレイリストの一覧を取り直す */
export function invalidatePlaylistFolderQueries(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
}
