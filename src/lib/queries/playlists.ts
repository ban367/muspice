import {
  createMutation,
  createQuery,
  useQueryClient,
  type QueryClient
} from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type { Playlist, PlaylistFolder, PlaylistTrack } from '#lib/types/models.js';
import { showSuccess, showWarning } from '#lib/stores/error.svelte.js';
import { invalidateDeviceSelections } from './invalidation.js';
import { queryKeys } from './keys.js';
import { CACHE_POLICY, withErrorToast } from './shared.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { forgetTrackListView, playlistSortViewId } from '#lib/stores/trackListView.svelte.js';

/**
 * プレイリストの一覧を無効化し、曲を変えたプレイリストがあれば、その曲も無効化する
 *
 * 曲を取り直すのは、曲を変えた（追加・削除・並べ替え）プレイリストだけ。ほかのプレイリストは取り直さない。
 * オートプレイリストの曲も取り直さない（開くたびに取り直す。評価を下げた曲が、無関係な操作でその場から
 * 消えない。ADR-042）。
 * @param changedPlaylistId 曲を変えたプレイリスト（一覧だけを変えた場合はnull）
 *
 * @internal テストのためにexportしている（アプリでは、このモジュールの中だけで使う）
 */
export function invalidatePlaylistQueries(
  queryClient: QueryClient,
  changedPlaylistId: string | null
) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
  // デバイスが同期するプレイリスト（曲・削除）が変わると、見通しも変わる
  void queryClient.invalidateQueries({ queryKey: queryKeys.syncSelectionSummaries });
  if (changedPlaylistId !== null) {
    void queryClient.invalidateQueries({ queryKey: queryKeys.tracks.playlist(changedPlaylistId) });
  }
}

/** ロールバック用に直前のプレイリスト一覧を保持するコンテキスト */
interface PlaylistSnapshot {
  previousPlaylists: Playlist[] | undefined;
}

/**
 * プレイリスト一覧を楽観的に更新するミューテーションオプションを生成する
 *
 * 「進行中クエリのキャンセル → スナップショット退避 → 楽観的更新」と、
 * 失敗時のロールバック、完了後のサーバー同期をまとめて提供する。
 *
 * @param updater 現在の一覧と変数から、更新後の一覧を返す関数
 * @param changedPlaylistOf 変数から、曲を変えたプレイリストを返す関数（一覧だけを変える場合は省く）
 */
function optimisticPlaylistUpdate<TVariables>(
  queryClient: QueryClient,
  updater: (playlists: Playlist[], variables: TVariables) => Playlist[],
  changedPlaylistOf: (variables: TVariables) => string | null = () => null
) {
  return {
    onMutate: async (variables: TVariables): Promise<PlaylistSnapshot> => {
      // 進行中のクエリをキャンセル（後から古い結果で上書きされるのを防ぐ）
      await queryClient.cancelQueries({ queryKey: queryKeys.playlists });

      // 前回のデータを保存（ロールバック用）
      const previousPlaylists = queryClient.getQueryData<Playlist[]>(queryKeys.playlists);

      // キャッシュを楽観的に更新
      if (previousPlaylists) {
        queryClient.setQueryData<Playlist[]>(
          queryKeys.playlists,
          updater(previousPlaylists, variables)
        );
      }

      return { previousPlaylists };
    },
    // エラー時にロールバック
    onError: (_error: unknown, _variables: TVariables, context: PlaylistSnapshot | undefined) => {
      if (context?.previousPlaylists) {
        queryClient.setQueryData(queryKeys.playlists, context.previousPlaylists);
      }
    },
    // 成功・エラーに関わらず最終的にサーバーデータで同期
    onSettled: (_data: unknown, _error: unknown, variables: TVariables) => {
      invalidatePlaylistQueries(queryClient, changedPlaylistOf(variables));
    }
  };
}

/**
 * プレイリスト一覧を取得するクエリ
 */
export function usePlaylistsQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.playlists,
    queryFn: () => withErrorToast(m.operations.fetchPlaylists, () => commands.getPlaylists())
  }));
}

/**
 * プレイリストの曲を取得するクエリ（プレイリストの中の並び順）
 *
 * 曲の情報は全曲の一覧からではなく、プレイリストごとにバックエンドから取得する。
 */
export function usePlaylistTracksQuery(playlistId: string) {
  return createQuery(() => ({
    queryKey: queryKeys.tracks.playlist(playlistId),
    queryFn: () =>
      withErrorToast(m.operations.fetchTracks, () => commands.getPlaylistTracks(playlistId)),
    ...CACHE_POLICY.detail
  }));
}

/**
 * プレイリストを作成するミューテーション
 */
export function useCreatePlaylistMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (name: string) =>
      withErrorToast(m.operations.createPlaylist, () => commands.createPlaylist(name)),
    onSuccess: () => {
      // プレイリスト一覧を再取得
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
      showSuccess(m.notices.playlistCreated);
    }
  }));
}

/**
 * プレイリストにトラックを追加するミューテーション（Optimistic Update付き）
 *
 * 複数のトラックを、渡した順に1回で追加する。すでに入っているトラックは追加されない。
 * 通知は追加した曲数で1回だけ出す。
 */
export function useAddTracksToPlaylistMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ playlistId, trackIds }: { playlistId: string; trackIds: string[] }) =>
      withErrorToast(m.operations.addTrackToPlaylist, () =>
        commands.addTracksToPlaylist(playlistId, trackIds)
      ),
    ...optimisticPlaylistUpdate<{ playlistId: string; trackIds: string[] }>(
      queryClient,
      (playlists, { playlistId, trackIds }) =>
        playlists.map((pl) => {
          if (pl.id !== playlistId) return pl;

          const existing = new Set(pl.tracks.map((entry) => entry.trackId));
          const addedAt = new Date().toISOString();
          const added = [...new Set(trackIds)]
            .filter((trackId) => !existing.has(trackId))
            .map((trackId, index) => ({ trackId, position: pl.tracks.length + index, addedAt }));
          return { ...pl, tracks: [...pl.tracks, ...added] };
        }),
      ({ playlistId }) => playlistId
    ),
    onSuccess: (addedCount, { playlistId }) => {
      // どのプレイリストに入れたかを出す（サイドバーへのドラッグで、隣のプレイリストに落とした時に気づける）
      const name =
        queryClient
          .getQueryData<Playlist[]>(queryKeys.playlists)
          ?.find((playlist) => playlist.id === playlistId)?.name ?? '';
      showSuccess(
        addedCount > 0
          ? m.notices.tracksAddedToPlaylist(addedCount, name)
          : m.notices.tracksAlreadyInPlaylist(name)
      );
    }
  }));
}

/**
 * プレイリストからトラックを外すミューテーション（Optimistic Update付き）
 *
 * 複数のトラックを1回で外す。通知は、外した曲数で1回だけ出し、「元に戻す」を付ける
 * （外す前の確認はしない。ADR-145）。
 *
 * @param entries - 外す曲の、プレイリストでの位置と追加日時（元に戻す時に使う）
 */
export function useRemoveTracksFromPlaylistMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ playlistId, entries }: { playlistId: string; entries: PlaylistTrack[] }) =>
      withErrorToast(m.operations.removeTrackFromPlaylist, () =>
        commands.removeTracksFromPlaylist(
          playlistId,
          entries.map((entry) => entry.trackId)
        )
      ),
    ...optimisticPlaylistUpdate<{ playlistId: string; entries: PlaylistTrack[] }>(
      queryClient,
      (playlists, { playlistId, entries }) => {
        const removedIds = new Set(entries.map((entry) => entry.trackId));
        return playlists.map((pl) =>
          pl.id === playlistId
            ? { ...pl, tracks: pl.tracks.filter((t) => !removedIds.has(t.trackId)) }
            : pl
        );
      },
      ({ playlistId }) => playlistId
    ),
    onSuccess: (removedCount, { playlistId, entries }) => {
      if (removedCount === 0) return;
      showSuccess(m.notices.tracksRemovedFromPlaylist(removedCount), {
        label: m.common.undo,
        run: () => void restorePlaylistTracks(queryClient, playlistId, entries)
      });
    }
  }));
}

/**
 * 外した曲を、プレイリストの元の位置へ戻す（通知の「元に戻す」）
 *
 * 通知から呼ぶため、ミューテーションではなく関数にしている（プレイリストの画面を離れた後でも
 * 押せる）。失敗は、トーストで知らせる。
 */
export async function restorePlaylistTracks(
  queryClient: QueryClient,
  playlistId: string,
  entries: PlaylistTrack[]
): Promise<void> {
  try {
    const restoredCount = await withErrorToast(m.operations.restorePlaylistTracks, () =>
      commands.restorePlaylistTracks(playlistId, entries)
    );
    if (restoredCount > 0) showSuccess(m.notices.tracksRestoredToPlaylist(restoredCount));
  } catch (error) {
    console.error('Failed to restore playlist tracks:', error);
  } finally {
    invalidatePlaylistQueries(queryClient, playlistId);
  }
}

/**
 * 渡した曲を入れたプレイリストを作成するミューテーション（再生キューの保存）
 *
 * 同じ曲は、最初の1回だけが入る。
 */
export function useCreatePlaylistWithTracksMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ name, trackIds }: { name: string; trackIds: string[] }) =>
      withErrorToast(m.operations.createPlaylist, () =>
        commands.createPlaylistWithTracks(name, trackIds)
      ),
    onSuccess: (playlist) => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
      showSuccess(m.notices.playlistCreatedWithTracks(playlist.name, playlist.tracks.length));
    }
  }));
}

/**
 * プレイリストの名前と説明を変更するミューテーション（変わっている項目だけを変更する）
 */
export function useUpdatePlaylistInfoMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({
      playlist,
      name,
      description
    }: {
      playlist: Playlist;
      name: string;
      /** 説明（空の文字列は、説明なし） */
      description: string;
    }) =>
      withErrorToast(m.operations.updatePlaylistInfo, async () => {
        if (name !== playlist.name) await commands.renamePlaylist(playlist.id, name);
        if (description !== (playlist.description ?? '')) {
          await commands.setPlaylistDescription(playlist.id, description || null);
        }
      }),
    onSuccess: () => {
      showSuccess(m.notices.playlistInfoUpdated);
    },
    // 名前だけ変わって説明の変更に失敗した場合も、一覧を取り直す
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
    }
  }));
}

/**
 * プレイリストのフォルダの一覧を取得するクエリ
 */
export function usePlaylistFoldersQuery() {
  return createQuery(() => ({
    queryKey: queryKeys.playlistFolders,
    queryFn: () =>
      withErrorToast(m.operations.fetchPlaylistFolders, () => commands.getPlaylistFolders())
  }));
}

/** フォルダの変更の後に、フォルダとプレイリストの一覧を取り直す */
function invalidatePlaylistFolderQueries(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
  void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
}

/**
 * プレイリストのフォルダを作成するミューテーション
 */
export function useCreatePlaylistFolderMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (name: string) =>
      withErrorToast(m.operations.createPlaylistFolder, () => commands.createPlaylistFolder(name)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
    }
  }));
}

/**
 * プレイリストのフォルダの名前を変更するミューテーション
 */
export function useRenamePlaylistFolderMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ folderId, name }: { folderId: string; name: string }) =>
      withErrorToast(m.operations.renamePlaylistFolder, () =>
        commands.renamePlaylistFolder(folderId, name)
      ),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
    }
  }));
}

/**
 * プレイリストのフォルダを削除するミューテーション（中のプレイリストは、フォルダの外へ出る）
 */
export function useDeletePlaylistFolderMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (folderId: string) =>
      withErrorToast(m.operations.deletePlaylistFolder, () =>
        commands.deletePlaylistFolder(folderId)
      ),
    onSettled: () => {
      invalidatePlaylistFolderQueries(queryClient);
    }
  }));
}

/** プレイリストを置く場所 */
export interface PlaylistPlacement {
  playlistId: string;
  /** 移す先のフォルダ（nullはフォルダの外。今と同じなら、移さない） */
  folderId: string | null;
  /**
   * 移した先の、手動の並び順（移すプレイリストを含む。省略すると、並び順は変えない。
   * フォルダを移した場合は、いちばん後ろになる）
   */
  orderedIds?: string[];
}

/**
 * プレイリストを、フォルダへ移す・手動で並べ替えるミューテーション（Optimistic Update付き）
 */
export function usePlacePlaylistMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ playlistId, folderId, orderedIds }: PlaylistPlacement) =>
      withErrorToast(m.operations.movePlaylist, async () => {
        // 同じフォルダの中での並べ替えでも、先にフォルダを設定する（いちばん後ろになるが、
        // 続けて並び順を振り直すため、結果は変わらない）
        await commands.movePlaylist(playlistId, folderId);
        if (orderedIds) await commands.reorderPlaylists(orderedIds);
      }),
    ...optimisticPlaylistUpdate<PlaylistPlacement>(
      queryClient,
      (playlists, { playlistId, folderId, orderedIds }) => {
        const lastPosition = Math.max(-1, ...playlists.map((playlist) => playlist.position));
        return playlists.map((playlist) => {
          const index = orderedIds?.indexOf(playlist.id) ?? -1;
          if (playlist.id === playlistId) {
            return { ...playlist, folderId, position: index >= 0 ? index : lastPosition + 1 };
          }
          return index >= 0 ? { ...playlist, position: index } : playlist;
        });
      }
    )
  }));
}

/**
 * プレイリストのフォルダを、手動で並べ替えるミューテーション
 */
export function useReorderPlaylistFoldersMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (folderIds: string[]) =>
      withErrorToast(m.operations.movePlaylist, () => commands.reorderPlaylistFolders(folderIds)),
    onMutate: async (folderIds: string[]) => {
      await queryClient.cancelQueries({ queryKey: queryKeys.playlistFolders });
      const previous = queryClient.getQueryData<PlaylistFolder[]>(queryKeys.playlistFolders);
      if (previous) {
        queryClient.setQueryData<PlaylistFolder[]>(
          queryKeys.playlistFolders,
          previous.map((folder) => {
            const index = folderIds.indexOf(folder.id);
            return index >= 0 ? { ...folder, position: index } : folder;
          })
        );
      }
      return { previous };
    },
    onError: (_error, _folderIds, context) => {
      if (context?.previous) {
        queryClient.setQueryData(queryKeys.playlistFolders, context.previous);
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.playlistFolders });
    }
  }));
}

/**
 * プレイリスト内のトラックを並び替えるミューテーション
 */
export function useReorderPlaylistTracksMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: ({ playlistId, trackIds }: { playlistId: string; trackIds: string[] }) =>
      withErrorToast(m.operations.reorderPlaylistTracks, () =>
        commands.reorderPlaylistTracks(playlistId, trackIds)
      ),
    onSuccess: (_result, { playlistId }) => {
      // プレイリスト一覧と、並べ替えたプレイリストの曲を再取得
      invalidatePlaylistQueries(queryClient, playlistId);
      showSuccess(m.notices.tracksReordered);
    }
  }));
}

/**
 * プレイリストを削除するミューテーション（Optimistic Update付き）
 */
export function useDeletePlaylistMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: (playlistId: string) =>
      withErrorToast(m.operations.deletePlaylist, () => commands.deletePlaylist(playlistId)),
    ...optimisticPlaylistUpdate<string>(queryClient, (playlists, playlistId) =>
      playlists.filter((pl) => pl.id !== playlistId)
    ),
    onSuccess: (_result, playlistId) => {
      // このプレイリストの並び順の設定と曲のキャッシュは、もう使わない
      forgetTrackListView(playlistSortViewId(playlistId));
      queryClient.removeQueries({ queryKey: queryKeys.tracks.playlist(playlistId) });
      showSuccess(m.notices.playlistDeleted);
    },
    onSettled: () => {
      invalidatePlaylistQueries(queryClient, null);
      // デバイスが同期するプレイリストから外れる（オートプレイリストの削除と同じ）
      invalidateDeviceSelections(queryClient);
    }
  }));
}

/** M3U8へ1つずつ書き出すもの（プレイリスト・オートプレイリスト） */
export interface PlaylistExportTarget {
  kind: 'playlist' | 'smartPlaylist';
  id: string;
  name: string;
}

/**
 * M3U（M3U8）のファイルを選んで読み込み、プレイリストを作るミューテーション
 *
 * ファイルはRust側のダイアログで選ぶ。選ばなかった場合は、空の一覧が返る。
 * 結果（作ったプレイリスト・対応が付かなかった行）の表示は、呼び出し側が行う。
 */
export function useImportM3uMutation() {
  const queryClient = useQueryClient();

  return createMutation(() => ({
    mutationFn: () => withErrorToast(m.operations.importM3u, () => commands.importM3uPlaylists()),
    onSuccess: (results) => {
      if (results.some((result) => result.playlistId !== null)) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.playlists });
      }
    }
  }));
}

/**
 * プレイリスト・オートプレイリストを、保存先を選んでM3U8へ書き出すミューテーション
 *
 * 保存先はRust側のダイアログで選ぶ。選ばなかった場合は、何も通知しない。オートプレイリストは、
 * 今の条件に合う曲を書き出す。
 */
export function useExportPlaylistM3uMutation() {
  return createMutation(() => ({
    mutationFn: ({
      target,
      relativePaths
    }: {
      target: PlaylistExportTarget;
      relativePaths: boolean;
    }) =>
      withErrorToast(m.operations.exportM3u, () =>
        target.kind === 'playlist'
          ? commands.exportPlaylistM3u(target.id, relativePaths)
          : commands.exportSmartPlaylistM3u(target.id, relativePaths)
      ),
    onSuccess: (result) => {
      if (result) showSuccess(m.notices.m3uExported(result.fileName, result.trackCount));
    }
  }));
}

/**
 * 通常のプレイリストを、まとめてM3U8へ書き出すミューテーション（ADR-087）
 *
 * 書き出すフォルダは、Rust側が開くダイアログで選ぶ（選ばなかった場合は何も知らせない）。
 */
export function useExportAllPlaylistsMutation() {
  return createMutation(() => ({
    mutationFn: (relativePaths: boolean) =>
      withErrorToast(m.operations.exportM3u, () => commands.exportAllPlaylistsM3u(relativePaths)),
    onSuccess: (result) => {
      if (!result) return;
      if (result.playlistCount === 0) showWarning(m.notices.noPlaylistsToExport);
      else showSuccess(m.notices.playlistsExported(result.folder, result.playlistCount));
    }
  }));
}
