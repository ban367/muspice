import {
  createMutation,
  createQuery,
  useQueryClient,
  type QueryClient
} from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type {
  AlbumGroup,
  Track,
  Metadata,
  DeleteResult,
  KeepOrganizedResult,
  OrganizeDestination,
  OrganizePlan,
  PlayStatsChange,
  RemovedPlays,
  SetRatingResult,
  TrackMetadataChange,
  LibraryExportFormat
} from '#lib/types/models.js';
import { showSuccess, showWarning } from '#lib/stores/error.svelte.js';
import { queryKeys } from './keys.js';
import { CACHE_POLICY, withErrorToast } from './shared.js';
import { patchEachTrackInCache, patchTrackInCache, patchTracksInCache } from './trackCache.js';
import { albumSort } from '#lib/stores/albumSort.svelte.js';
import { sortAlbumGroups } from '#lib/utils/albumSort.js';
import { sortByName, sortTracksByArtistAndAlbum } from '#lib/utils/nameSort.js';
import type { TagValueType } from '#lib/utils/tagValues.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import {
  invalidateAllTrackQueries,
  invalidateSyncSummaries,
  invalidateTagQueries,
  invalidateTrackListQueries
} from './invalidation.js';

// 呼び出し側の利便性のため、このモジュールからも型を再エクスポートする
export type { DeleteResult };

// ========== 読み取りクエリ ==========

/**
 * 全曲の一覧を取得するクエリ
 *
 * 件数の上限はなく、ライブラリの全曲を1回で取得する（一覧は見えている行だけを描画する）。
 * 評価・お気に入りの変更では取り直さず、キャッシュの該当曲を書き換える（`./trackCache.ts`）。
 * 表示した時に取り直すのは、無効化された時だけ（メインウィンドウの既定。`createMainQueryClient`）。
 */
export function useTracksQuery() {
  return createQuery(() => tracksQueryOptions());
}

/**
 * 全曲の一覧のクエリの定義（`useTracksQuery`と、コンポーネントの外で取得する所（Auto DJの
 * `fetchQuery`）で、同じキャッシュを使う）
 */
export function tracksQueryOptions() {
  return {
    queryKey: queryKeys.tracks.list,
    queryFn: () => withErrorToast(m.operations.fetchTracks, () => commands.getAllTracks()),
    ...CACHE_POLICY.library
  };
}

/**
 * 検索クエリ（パフォーマンス最適化版）
 */
export function useSearchQuery(searchTerm: string) {
  return createQuery(() => ({
    queryKey: queryKeys.tracks.search(searchTerm),
    queryFn: () =>
      withErrorToast(m.operations.searchTracks, () => commands.searchTracks(searchTerm)),
    enabled: searchTerm.length > 0,
    ...CACHE_POLICY.search,
    refetchOnWindowFocus: false,
    // 検索中に前回結果を表示し続ける（ちらつき防止）
    placeholderData: (previousData: Track[] | undefined) => previousData
  }));
}

/**
 * ユニークなアーティスト一覧を取得
 */
export function useUniqueArtistsQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.unique.artists,
    queryFn: async () => {
      return await commands.getUniqueArtists();
    },
    ...CACHE_POLICY.library
  }));
}

/**
 * ユニークなアルバム一覧を取得
 */
export function useUniqueAlbumsQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.unique.albums,
    queryFn: async () => {
      return await commands.getUniqueAlbums();
    },
    ...CACHE_POLICY.library
  }));
}

/**
 * ユニークなジャンル一覧を取得
 */
export function useUniqueGenresQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.unique.genres,
    queryFn: async () => {
      return await commands.getUniqueGenres();
    },
    ...CACHE_POLICY.library
  }));
}

/**
 * お気に入りトラック一覧を取得するクエリ（最近お気に入りにした順）
 */
export function useFavoriteTracksQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.tracks.favorites,
    queryFn: () => withErrorToast(m.operations.fetchFavorites, () => commands.getFavoriteTracks()),
    ...CACHE_POLICY.playStats
  }));
}

/**
 * よく再生するトラック一覧を取得するクエリ
 */
export function useMostPlayedTracksQuery(limit: number = 50) {
  return createQuery(() => ({
    queryKey: queryKeys.tracks.mostPlayed(limit),
    queryFn: () =>
      withErrorToast(m.operations.fetchMostPlayed, () => commands.getMostPlayedTracks(limit)),
    ...CACHE_POLICY.playStats
  }));
}

/**
 * 再生履歴を取得するクエリ（新しい順。同じ曲が何度も出る）
 *
 * 再生した日時とトラックIDだけを返す。曲そのものは、全曲の一覧（`useTracksQuery`）から引く。
 */
export function usePlayHistoryQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.playHistory,
    queryFn: () => withErrorToast(m.operations.fetchPlayHistory, () => commands.getPlayHistory()),
    ...CACHE_POLICY.volatile
  }));
}

// ========== アルバム・アーティスト・ジャンル・作曲者の一覧と、その曲 ==========
//
// 一覧（名前・曲数・代表の曲）と曲を分けて取得する。曲は、詳細を開いた時・再生する時に
// そのアルバムなどの分だけを取得する。
//
// 名前の順の並びは、取得した後にここで並べ直す（`#lib/utils/nameSort`。並び順に使う値
// （読み仮名など）があればその値で、言語に合わせた比較で並べる。ADR-036）。
//
// アルバムの並び順の選択（`#lib/stores/albumSort.svelte`）は、キャッシュには反映しない（キャッシュは名前の順の
// まま。選び直しても取り直さない）。表示する所と、下の曲を1つの一覧にする所で並べ替える（ADR-177）。

/** アルバム・アーティスト・ジャンル・作曲者のどれかを指す種類 */
export type GroupType = 'album' | 'artist' | TagValueType;

function albumTracksOptions(album: string, artist: string | null) {
  return {
    queryKey: queryKeys.tracks.album(album, artist),
    queryFn: () =>
      withErrorToast(m.operations.fetchTracks, () => commands.getAlbumTracks(album, artist)),
    ...CACHE_POLICY.detail
  };
}

function artistAlbumsOptions(artist: string) {
  return {
    queryKey: queryKeys.tracks.artistAlbums(artist),
    queryFn: () =>
      withErrorToast(m.operations.fetchAlbums, async () =>
        sortByName(await commands.getArtistAlbums(artist))
      ),
    ...CACHE_POLICY.detail
  };
}

function albumArtistAlbumsOptions(artist: string | null) {
  return {
    queryKey: queryKeys.tracks.albumArtistAlbums(artist),
    queryFn: () =>
      withErrorToast(m.operations.fetchAlbums, async () =>
        sortByName(await commands.getAlbumArtistAlbums(artist))
      ),
    ...CACHE_POLICY.detail
  };
}

function genreTracksOptions(genre: string) {
  return {
    queryKey: queryKeys.tracks.genre(genre),
    queryFn: () =>
      withErrorToast(m.operations.fetchTracks, async () =>
        sortTracksByArtistAndAlbum(await commands.getGenreTracks(genre))
      ),
    ...CACHE_POLICY.detail
  };
}

function composerTracksOptions(composer: string) {
  return {
    queryKey: queryKeys.tracks.composer(composer),
    queryFn: () =>
      withErrorToast(m.operations.fetchTracks, async () =>
        sortTracksByArtistAndAlbum(await commands.getComposerTracks(composer))
      ),
    ...CACHE_POLICY.detail
  };
}

/** アルバムごとの曲を、表示順の1つの一覧にする */
export function flattenAlbumTracks(albums: AlbumGroup[]): Track[] {
  return albums.flatMap((album) => album.tracks);
}

/**
 * アルバムの一覧を取得（曲は含まない。名前の順。選んだ並び順には、表示する側で並べ替える）
 */
export function useAlbumsQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.albums.list,
    queryFn: () =>
      withErrorToast(m.operations.fetchAlbums, async () => sortByName(await commands.getAlbums())),
    ...CACHE_POLICY.library
  }));
}

/**
 * アルバムの曲を取得（ディスク番号・トラック番号の順）
 * @param album - アルバム名
 * @param artist - アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）
 */
export function useAlbumTracksQuery(album: string, artist: string | null) {
  return createQuery(() => albumTracksOptions(album, artist));
}

/**
 * アーティストの一覧を取得（アルバムと曲は含まない）
 */
export function useArtistsQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.artists.list,
    queryFn: () =>
      withErrorToast(m.operations.fetchArtists, async () =>
        sortByName(await commands.getArtists())
      ),
    ...CACHE_POLICY.library
  }));
}

/**
 * アーティストのアルバムと曲を取得（アルバムは名前の順。選んだ並び順には、表示する側で並べ替える）
 */
export function useArtistAlbumsQuery(artist: string) {
  return createQuery(() => artistAlbumsOptions(artist));
}

/**
 * アルバムアーティストのアルバムと曲を取得（アルバムの画面のリスト表示。アルバムは名前の順。
 * 選んだ並び順には、表示する側で並べ替える）
 * @param artist - アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）
 */
export function useAlbumArtistAlbumsQuery(artist: string | null) {
  return createQuery(() => albumArtistAlbumsOptions(artist));
}

/**
 * ジャンルの一覧を取得（曲は含まない）
 */
export function useGenresQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.genres.list,
    queryFn: () =>
      withErrorToast(m.operations.fetchGenres, async () => sortByName(await commands.getGenres())),
    ...CACHE_POLICY.library
  }));
}

/**
 * 作曲者の一覧を取得（曲は含まない）
 */
function useComposersQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.composers.list,
    queryFn: () =>
      withErrorToast(m.operations.fetchComposers, async () =>
        sortByName(await commands.getComposers())
      ),
    ...CACHE_POLICY.library
  }));
}

/**
 * 値ごとに曲をまとめた一覧（ジャンル・作曲者）を取得（曲は含まない）
 */
export function useTagValuesQuery(type: TagValueType) {
  return type === 'genre' ? useGenresQuery() : useComposersQuery();
}

/**
 * アルバム・アーティスト・ジャンル・作曲者の曲を、表示順の1つの一覧で取得するクエリ
 *
 * アーティストは、アルバムごとの曲（`useArtistAlbumsQuery`と同じキャッシュ）を、選んだアルバムの並び順で
 * 1つの一覧にする。
 * @param type - 種類
 * @param name - アルバム・アーティスト・ジャンル・作曲者の名前
 * @param albumArtist - アルバムの場合の、アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）
 */
export function useGroupTracksQuery(
  type: GroupType,
  name: string,
  albumArtist: string | null = null
) {
  switch (type) {
    case 'album':
      return createQuery(() => albumTracksOptions(name, albumArtist));
    case 'artist':
      return createQuery(() => {
        const sort = albumSort.artistAlbums;
        return {
          ...artistAlbumsOptions(name),
          select: (albums: AlbumGroup[]) => flattenAlbumTracks(sortAlbumGroups(albums, sort))
        };
      });
    case 'genre':
      return createQuery(() => genreTracksOptions(name));
    case 'composer':
      return createQuery(() => composerTracksOptions(name));
  }
}

/**
 * アルバム・アーティスト・ジャンル・作曲者の曲を取得する（再生などの操作で使う。キャッシュがあれば使う）
 */
export async function fetchGroupTracks(
  queryClient: QueryClient,
  type: GroupType,
  name: string,
  albumArtist: string | null = null
): Promise<Track[]> {
  switch (type) {
    case 'album':
      return queryClient.fetchQuery(albumTracksOptions(name, albumArtist));
    case 'artist':
      return flattenAlbumTracks(
        sortAlbumGroups(
          await queryClient.fetchQuery(artistAlbumsOptions(name)),
          albumSort.artistAlbums
        )
      );
    case 'genre':
      return queryClient.fetchQuery(genreTracksOptions(name));
    case 'composer':
      return queryClient.fetchQuery(composerTracksOptions(name));
  }
}

/**
 * アルバムアーティストのすべてのアルバムの曲を、表示順の1つの一覧で取得する
 * （`useAlbumArtistAlbumsQuery`と同じキャッシュ。あれば使う）
 * @param artist - アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）
 */
export async function fetchAlbumArtistTracks(
  queryClient: QueryClient,
  artist: string | null
): Promise<Track[]> {
  return flattenAlbumTracks(
    sortAlbumGroups(
      await queryClient.fetchQuery(albumArtistAlbumsOptions(artist)),
      albumSort.albums
    )
  );
}

// ========== 再生統計ミューテーション ==========

/**
 * 曲をお気に入りにする・お気に入りから外すミューテーション（複数の曲をまとめて指定できる）
 *
 * 成功したら、キャッシュにあるその曲のお気に入りの状態を書き換える（曲の一覧は取り直さない）。
 */
export function useSetFavoriteMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: async ({ trackIds, favorite }: { trackIds: string[]; favorite: boolean }) => {
      await withErrorToast(m.operations.setFavorite, () =>
        commands.setFavorite(trackIds, favorite)
      );
    },
    onSuccess: (_result, { trackIds, favorite }) => {
      patchTracksInCache(queryClient, trackIds, { isFavorite: favorite });
      // お気に入りの一覧は、入っている曲と並びが変わるため取り直す
      void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.favorites });
      // お気に入りを条件にしたオートプレイリストを同期するデバイスの見通しも変わる
      invalidateSyncSummaries(queryClient);
    }
  }));
}

/**
 * 評価を設定し、キャッシュにあるその曲の評価を書き換える（複数の曲をまとめて指定できる。
 * 曲の一覧は取り直さない）
 *
 * 書き換えるのは、評価を付けられた曲だけ。付けられなかった曲は、結果の`failedTracks`に理由が入る
 * （残りの曲には付く。ADR-176）。ただし、先に付けていた処理が書いた評価が残っている曲
 * （`currentRating`がある曲）は、先の処理の結果に入らないため、その評価へ書き換える。
 */
export async function setTracksRating(
  queryClient: QueryClient,
  trackIds: string[],
  rating: number
): Promise<SetRatingResult> {
  const result = await commands.setRating(trackIds, rating);
  // 書き換える評価ごとに、曲をまとめる（キャッシュの書き換えは、1回ごとに一覧をすべて見る）
  const idsByRating = new Map<number, string[]>();
  if (result.updatedTrackIds.length > 0) idsByRating.set(rating, [...result.updatedTrackIds]);
  for (const { trackId, currentRating } of result.failedTracks) {
    if (currentRating === null) continue;
    const ids = idsByRating.get(currentRating);
    if (ids) ids.push(trackId);
    else idsByRating.set(currentRating, [trackId]);
  }
  for (const [recorded, ids] of idsByRating) {
    patchTracksInCache(queryClient, ids, { rating: recorded });
  }
  if (idsByRating.size > 0) {
    // 評価を条件にしたオートプレイリストを同期するデバイスの見通しも変わる
    invalidateSyncSummaries(queryClient);
  }
  return result;
}

/**
 * 1曲の評価を設定するミューテーション（星を押した時）
 *
 * 付けられなかった時は、トーストで知らせて失敗にする（星が、元の評価の表示へ戻る）。選んだ曲へ
 * まとめて付けるのは、`#lib/utils/trackActions`の`rateTracks`。
 */
export function useSetRatingMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ trackId, rating }: { trackId: string; rating: number }) =>
      withErrorToast(m.operations.setRating, async () => {
        const { failedTracks } = await setTracksRating(queryClient, [trackId], rating);
        if (failedTracks.length > 0) throw failedTracks[0].error;
      })
  }));
}

/**
 * 再生回数に数える（再生コントローラーが、曲の半分か4分を聴いた時に呼ぶ）
 *
 * 再生を止めないよう、失敗は通知しない。`queryClient`を渡すと、キャッシュにあるその曲の
 * 再生回数を書き換え、再生履歴と「よく再生する曲」を取り直す。
 */
export async function recordPlay(trackId: string, queryClient?: QueryClient): Promise<void> {
  try {
    // 最後に再生した日時は、DBに記録した値（同じ書式）で書き換える
    const { playCount, lastPlayedAt } = await commands.incrementPlayCount(trackId);
    if (!queryClient) return;
    patchTrackInCache(queryClient, trackId, { playCount, lastPlayedAt });
    void queryClient.invalidateQueries({ queryKey: queryKeys.playHistory });
    void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.mostPlayedAll });
  } catch (error) {
    console.debug('Failed to record play count:', error);
  }
}

/**
 * スキップ回数に数える（再生コントローラーが、再生回数に数える前に別の曲へ移った時に呼ぶ）
 *
 * 再生を止めないよう、失敗は通知しない。`queryClient`を渡すと、キャッシュにあるその曲の
 * スキップ回数を書き換える。
 */
export async function recordSkip(trackId: string, queryClient?: QueryClient): Promise<void> {
  try {
    const skipCount = await commands.incrementSkipCount(trackId);
    if (queryClient) patchTrackInCache(queryClient, trackId, { skipCount });
  } catch (error) {
    console.debug('Failed to record skip count:', error);
  }
}

// ========== 再生の取り消し（再生回数のリセット・再生履歴の削除。ADR-183） ==========

/** 再生回数・スキップ回数・最後に再生した日時が変わった曲を、キャッシュへ反映する */
function applyPlayStats(queryClient: QueryClient, changes: readonly PlayStatsChange[]): void {
  if (changes.length === 0) return;
  patchEachTrackInCache(
    queryClient,
    new Map(changes.map(({ trackId, after }) => [trackId, after]))
  );
  void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.mostPlayedAll });
  // 再生回数を条件にしたオートプレイリストを同期するデバイスの見通しも変わる
  invalidateSyncSummaries(queryClient);
}

/**
 * 選んだ曲の再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す
 *
 * 再生履歴は消さない。変わった曲があれば、「元に戻す」の付いた通知を出す。失敗は、トーストで知らせる。
 */
export async function resetPlayCounts(queryClient: QueryClient, trackIds: string[]): Promise<void> {
  const removed = await withErrorToast(m.operations.resetPlayCounts, () =>
    commands.resetPlayCounts(trackIds)
  ).catch(() => null);
  // トーストで知らせ済み
  if (removed === null || removed.changes.length === 0) return;

  applyPlayStats(queryClient, removed.changes);
  showSuccess(m.notices.playCountsReset(removed.changes.length), {
    label: m.common.undo,
    run: () => void restorePlays(queryClient, removed)
  });
}

/**
 * 選んだ再生履歴を消し、その分の再生回数を減らす
 *
 * 消した履歴があれば、「元に戻す」の付いた通知を出す。失敗は、トーストで知らせる。
 */
export async function deletePlayHistory(
  queryClient: QueryClient,
  entryIds: number[]
): Promise<void> {
  const removed = await withErrorToast(m.operations.deletePlayHistory, () =>
    commands.deletePlayHistory(entryIds)
  ).catch(() => null);
  // 失敗した時（トーストで知らせ済み）も、すでに消えていた時も、今の履歴を表示する
  void queryClient.invalidateQueries({ queryKey: queryKeys.playHistory });
  if (removed === null || removed.entries.length === 0) return;

  applyPlayStats(queryClient, removed.changes);
  showSuccess(m.notices.playHistoryDeleted(removed.entries.length), {
    label: m.common.undo,
    run: () => void restorePlays(queryClient, removed)
  });
}

/** 取り消した再生を、元に戻す（通知の「元に戻す」。取り消した後の再生は残る） */
async function restorePlays(queryClient: QueryClient, removed: RemovedPlays): Promise<void> {
  const changes = await withErrorToast(m.operations.restorePlays, () =>
    commands.restorePlays(removed)
  ).catch(() => null);
  // トーストで知らせ済み
  if (changes === null) return;

  applyPlayStats(queryClient, changes);
  if (removed.entries.length > 0) {
    void queryClient.invalidateQueries({ queryKey: queryKeys.playHistory });
  }
  showSuccess(m.notices.playsRestored);
}

/** 再生履歴をすべて消すミューテーション（再生回数は変えない。元に戻せないため、呼ぶ側が先に確かめる） */
export function useClearPlayHistoryMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: () =>
      withErrorToast(m.operations.deletePlayHistory, () => commands.clearPlayHistory()),
    onSuccess: (count) => {
      showSuccess(m.notices.playHistoryCleared(count));
      void queryClient.invalidateQueries({ queryKey: queryKeys.playHistory });
    }
  }));
}

// ========== メタデータ更新ミューテーション ==========

/**
 * 単一トラックのメタデータを更新するミューテーション（曲の情報の編集画面）
 *
 * 常にファイルのタグへ書き込み、同じ内容をDBに記録する。
 * 失敗と、音楽フォルダの書式どおりの場所へ移せなかったこと（結果）は、編集画面の中に表示するため、
 * トースト通知はしない。メインウィンドウの一覧は、Rustが送る`TracksEdited`で更新する。
 */
export function useUpdateTrackMetadataMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ trackId, metadata }: { trackId: string; metadata: Metadata }) =>
      commands.updateTrackMetadata(trackId, metadata),
    onSuccess: () => {
      invalidateTrackListQueries(queryClient);
      invalidateTagQueries(queryClient);
    }
  }));
}

/**
 * タグを保存した後に、音楽フォルダの書式どおりの場所へ移せなかった曲があれば知らせる
 * （設定「音楽フォルダを整理された状態に保つ」。移した曲の一覧の更新は、`LibraryChanged`で行う）
 */
export function notifyNotOrganized(organized: KeepOrganizedResult | null) {
  if (organized && organized.notMovedCount > 0) {
    showWarning(m.musicFolder.keepOrganizedNotMoved(organized.notMovedCount));
  }
}

/**
 * 曲の歌詞を、ファイルから読むクエリ（Now Playingの画面に表示する）
 *
 * 曲と同じ名前の`.lrc`ファイルを優先し、なければ埋め込みの歌詞。どちらもなければnull。
 * 一覧の取得には含めず、表示する時に読む。失敗は、画面の中に表示する。
 */
export function useTrackLyricsQuery(trackId: string) {
  return createQuery(() => ({
    queryKey: queryKeys.trackLyrics.track(trackId),
    queryFn: () => commands.getTrackLyrics(trackId),
    ...CACHE_POLICY.detail,
    retry: false
  }));
}

/**
 * 曲のタグ（編集画面で扱うすべての項目）を、ファイルから読むクエリ
 *
 * 作曲者・コメント・歌詞などはデータベースに保存していないため、編集画面を開く時に読む。
 * 開くたびにファイルの今の内容を読む（キャッシュを使い回さない）。失敗は、編集画面の中に表示する。
 */
export function useTrackTagsQuery(trackId: string) {
  return createQuery(() => ({
    queryKey: queryKeys.trackTags.track(trackId),
    queryFn: () => commands.getTrackTags(trackId),
    staleTime: 0,
    gcTime: 0,
    retry: false,
    refetchOnWindowFocus: false
  }));
}

/**
 * 複数トラックのメタデータを一括更新するミューテーション（曲の情報の編集画面）
 *
 * 値がある項目だけを、各トラックのファイルのタグへ書き込む。書き込めなかったトラックは
 * 結果の`failedCount`・`errors`で返る（残りのトラックは更新される）。結果は、編集画面の中に表示する。
 */
export function useUpdateMultipleTracksMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ trackIds, metadata }: { trackIds: string[]; metadata: Metadata }) =>
      commands.updateMultipleTracksMetadata(trackIds, metadata),
    onSuccess: () => {
      invalidateTrackListQueries(queryClient);
      invalidateTagQueries(queryClient);
    }
  }));
}

/**
 * 曲ごとに違う値で、メタデータをまとめて更新するミューテーション（タグの一括ツール）
 *
 * 確認した変更（`#lib/utils/tagTools`の`toMetadataChanges`）を、各トラックのファイルのタグへ
 * 書き込む。書き込めなかったトラックは結果の`failedCount`・`errors`で返る（残りは更新される）。
 */
export function useApplyMetadataChangesMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (changes: TrackMetadataChange[]) => commands.applyMetadataChanges(changes),
    onSuccess: (result) => {
      if (result.updatedCount === 0) return;
      invalidateTrackListQueries(queryClient);
      invalidateTagQueries(queryClient);
      notifyNotOrganized(result.organized);
    }
  }));
}

/**
 * 選んだ曲のファイルの、整理の計画（今の場所 → 整理後の場所）を取得する
 *
 * 書式を変えるたびに取り直すため、キャッシュしない。書式の誤りは`VALIDATION`のエラーで返り、
 * 画面がその場に表示する（トーストは出さない）。音楽フォルダへ集める時は、`template`を使わず、
 * 設定の音楽フォルダの書式を使う。
 */
export function fetchFileOrganizePlan(
  trackIds: string[],
  template: string,
  destination: OrganizeDestination
): Promise<OrganizePlan> {
  return commands.planFileOrganize(trackIds, template, destination);
}

/** 実行中のファイルの整理を中止する（移している曲を移し終えてから止まる） */
export function cancelFileOrganize(): Promise<null> {
  return commands.cancelFileOrganize();
}

/**
 * 選んだ曲のファイルを、書式に従って整理する（リネーム・移動する）ミューテーション
 *
 * 動かせる曲だけを移す。移せなかった曲は結果の`failedCount`・`errors`で返る（残りは移される）。
 * 曲の場所が変わるため、曲の一覧とプレイリストを取り直す（トラックのIDは変わらない）。
 */
export function useOrganizeFilesMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({
      trackIds,
      template,
      destination
    }: {
      trackIds: string[];
      template: string;
      destination: OrganizeDestination;
    }) => commands.organizeFiles(trackIds, template, destination),
    onSuccess: (result) => {
      if (result.movedCount === 0) return;
      invalidateAllTrackQueries(queryClient);
    }
  }));
}

/**
 * ライブラリのXML（iTunes形式）を選んで取り込むミューテーション
 *
 * ほかのプレーヤーの再生回数・最終再生日・追加日・お気に入りと、プレイリストを取り込む。
 * ファイルはRust側のダイアログで選ぶ。選ばなかった場合はnullが返る。
 * 結果の表示は、呼び出し側が行う。
 */
export function useImportLibraryXmlMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (includePlaylists: boolean) =>
      withErrorToast(m.operations.importLibraryXml, () =>
        commands.importLibraryXml(includePlaylists)
      ),
    onSuccess: (result) => {
      if (result) invalidateAllTrackQueries(queryClient);
    }
  }));
}

/**
 * ライブラリを、iTunes形式のXMLかCSVで書き出すミューテーション（保存のダイアログはRust側が開く。ADR-121）
 *
 * 書き出した結果を返す（保存先を選ばなかった場合はnull）。
 */
export function useExportLibraryMutation() {
  return createMutation(() => ({
    mutationFn: (format: LibraryExportFormat) =>
      withErrorToast(m.operations.exportLibrary, () => commands.exportLibrary(format))
  }));
}

// ========== トラック削除ミューテーション ==========

/**
 * トラックをライブラリから削除するミューテーション（データベースのみ）
 * ファイルは削除せず、データベースからのみ削除
 */
export function useDeleteTracksMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: async (trackIds: string[]) => {
      return withErrorToast(m.operations.deleteTracks, () =>
        commands.deleteTracksCommand(trackIds)
      );
    },
    onSuccess: (deletedCount) => {
      invalidateAllTrackQueries(queryClient);
      showSuccess(m.notices.tracksRemovedFromLibrary(deletedCount));
    }
  }));
}

/**
 * 曲と一緒に削除するファイルを、ゴミ箱へ移すかを取得するクエリ
 *
 * macOSではゴミ箱へ移し、ほかのOSでは完全に削除する。削除の確認の文言を合わせる。起動中は変わらない。
 */
export function useCanMoveToTrashQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.canMoveToTrash,
    queryFn: () => commands.canMoveToTrash(),
    staleTime: Infinity
  }));
}

/**
 * トラックをライブラリとファイルシステムから削除するミューテーション
 * データベースとファイル両方を削除（ファイルは、ゴミ箱へ移せる環境ではゴミ箱へ移す）
 *
 * すべて消せた時だけ、通知を出す。消せなかった曲がある時は、呼び出し側（`DeleteTrackDialog`）が、
 * 結果の`failedTracks`から、曲と理由の一覧を出す（通知は数秒で消え、理由を読めないため）。
 */
export function useDeleteTracksWithFilesMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: async (trackIds: string[]) => {
      return withErrorToast(m.operations.deleteTracksAndFiles, () =>
        commands.deleteTracksWithFilesCommand(trackIds)
      );
    },
    onSuccess: (result) => {
      invalidateAllTrackQueries(queryClient);

      if (result.failedCount === 0) {
        const movedToTrash = queryClient.getQueryData<boolean>(queryKeys.canMoveToTrash) === true;
        showSuccess(
          movedToTrash
            ? m.notices.tracksDeletedAndFilesTrashed(result.successCount)
            : m.notices.tracksAndFilesDeleted(result.successCount)
        );
      }
    }
  }));
}

// ========== ライブラリ管理ミューテーション ==========

/**
 * トラックのファイルをファイルマネージャーで表示するミューテーション
 *
 * キャッシュには影響しないが、失敗をトーストで通知するためミューテーションとして扱う。
 */
export function useShowInFolderMutation() {
  return createMutation(() => ({
    mutationFn: (trackId: string) =>
      withErrorToast(m.operations.showInFolder, () => commands.showInFolder(trackId))
  }));
}
