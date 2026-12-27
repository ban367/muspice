<!--
  プレイリストの画面。曲の一覧は、ほかの曲の一覧と同じ部品（`TrackList`）で表示する。

  - 並び順の既定は、プレイリストの順（手動の並び）。その間だけ、行のドラッグで並べ替えられる
  - 表示する列は、どのプレイリストでも共通。並び順は、プレイリストごとに覚える（ADR-039）
  - 選択した曲は、右クリックのメニュー・Deleteキーでプレイリストから外せる
  - 検索とフィルタで、一覧の中を絞り込める（ADR-187）。見出しの曲数・時間と「すべて再生」は、絞り込みに
    関わらず、プレイリストの全体を指す。絞り込んでいる間は、行のドラッグで並べ替えられない
  - オートプレイリスト（条件で曲を集めるプレイリスト）は、別の画面（`smart-playlists/[id]`。ADR-127）
-->
<script lang="ts">
  import { mapById, setOf } from '#lib/utils/collections.js';
  import { page } from '$app/state';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import {
    usePlaylistsQuery,
    usePlaylistTracksQuery,
    useDeletePlaylistMutation,
    useRemoveTracksFromPlaylistMutation,
    useReorderPlaylistTracksMutation
  } from '#lib/queries/playlists.js';
  import { useSmartPlaylistsQuery } from '#lib/queries/smartPlaylists.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import PlaylistPageHeader from '#lib/components/PlaylistPageHeader.svelte';
  import PlaylistPageShell from '#lib/components/PlaylistPageShell.svelte';
  import { playlistExportDialog, playlistInfoDialog } from '#lib/stores/playlistSidebar.svelte.js';
  import type { Playlist, Track } from '#lib/types/models.js';
  import { playNow } from '#lib/stores/player.svelte.js';
  import { deletePlaylistWithConfirm } from '#lib/utils/playlistActions.js';
  import { trackTotals } from '#lib/utils/trackTotals.js';
  import { playlistSortViewId } from '#lib/stores/trackListView.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  // URLからプレイリストIDを取得
  const playlistId = $derived(page.params.id);

  // クエリとミューテーション
  const playlistsQuery = usePlaylistsQuery();
  const deletePlaylistMutation = useDeletePlaylistMutation();
  const removeTracksMutation = useRemoveTracksFromPlaylistMutation();
  const reorderTracksMutation = useReorderPlaylistTracksMutation();

  // 選択されたプレイリスト
  const selectedPlaylist = $derived.by(() => {
    if (!playlistId || !playlistsQuery.data) return null;
    return playlistsQuery.data.find((p: Playlist) => p.id === playlistId) || null;
  });

  // プレイリストから分ける前のオートプレイリストを指す場所（前回開いていた画面の復元など）は、
  // オートプレイリストの画面へ移す（IDは同じ。ADR-127）
  const smartPlaylistsQuery = useSmartPlaylistsQuery();
  $effect(() => {
    if (!playlistId || !playlistsQuery.data || selectedPlaylist) return;
    if (smartPlaylistsQuery.data?.some((smart) => smart.id === playlistId)) {
      void goto(resolve(`smart-playlists/${playlistId}`), { replaceState: true });
    }
  });

  // プレイリストの曲の情報（見つかったプレイリストの分だけを取得する）
  const selectedPlaylistId = $derived(selectedPlaylist?.id ?? null);
  const tracksQuery = $derived(
    selectedPlaylistId === null ? null : usePlaylistTracksQuery(selectedPlaylistId)
  );
  const trackById = $derived(mapById<Track>(tracksQuery?.data ?? []));

  // プレイリストのトラック（プレイリストの順）
  // 並びはプレイリストの一覧から取る（曲の削除を、曲の情報の取り直しを待たずに反映する）。
  // 情報をまだ取得していないトラック・ライブラリにないトラックは除く。
  const playlistTracks = $derived.by(() => {
    if (!selectedPlaylist) return [];
    return selectedPlaylist.tracks
      .map((pt) => trackById.get(pt.trackId))
      .filter((t): t is Track => t !== undefined);
  });
  const trackCount = $derived(selectedPlaylist?.tracks.length ?? 0);

  // 一覧の中の検索とフィルタ（別のプレイリストへ移ったら、解除する）
  const narrowing = useTrackNarrowing(() => playlistId);

  /**
   * プレイリストを削除
   */
  async function handleDeletePlaylist() {
    if (!selectedPlaylist) return;

    // サイドバーのメニューの削除と同じ操作（確かめてから消し、この画面を開いていたら一覧へ移る）
    await deletePlaylistWithConfirm(selectedPlaylist, (id) =>
      deletePlaylistMutation.mutateAsync(id)
    );
  }

  /**
   * 選択した曲を、プレイリストからまとめて外す
   */
  function handleRemoveTracks(tracks: Track[]) {
    if (!selectedPlaylist || tracks.length === 0) return;
    // 外す前の位置と追加日時を渡す（通知の「元に戻す」で、元の位置へ戻すため）
    const removedIds = setOf(tracks.map((track) => track.id));
    const entries = selectedPlaylist.tracks.filter((entry) => removedIds.has(entry.trackId));
    if (entries.length === 0) return;
    // 失敗はミューテーション内でトースト通知される
    removeTracksMutation.mutate({ playlistId: selectedPlaylist.id, entries });
  }

  /**
   * 行のドラッグでの並べ替え
   * @param trackIds - 一覧に出ている曲の、新しい並び
   */
  async function handleReorder(trackIds: string[]) {
    if (!selectedPlaylist) return;

    // 一覧に出ていない曲（情報をまだ取得していない曲）の位置は変えず、出ている曲だけを入れ替える
    const visible = setOf(trackIds);
    const reordered = trackIds[Symbol.iterator]();
    const newOrder = selectedPlaylist.tracks.map((pt) =>
      visible.has(pt.trackId) ? (reordered.next().value as string) : pt.trackId
    );

    try {
      await reorderTracksMutation.mutateAsync({
        playlistId: selectedPlaylist.id,
        trackIds: newOrder
      });
    } catch (error) {
      console.error('Failed to reorder tracks:', error);
    }
  }

  /**
   * プレイリストの合計時間を計算
   */
  const totalDuration = $derived(trackTotals(playlistTracks).duration);
</script>

<PlaylistPageShell
  loading={playlistsQuery.isLoading}
  error={selectedPlaylist ? null : playlistsQuery.error}
  notFound={selectedPlaylist
    ? null
    : { title: m.playlists.notFound, hint: m.playlists.notFoundHint }}
>
  {#snippet header()}
    {#if selectedPlaylist}
      <PlaylistPageHeader
        name={selectedPlaylist.name}
        description={selectedPlaylist.description}
        {trackCount}
        duration={totalDuration}
      >
        {#snippet actions()}
          <button
            class="btn-play-all"
            onclick={() => playNow(playlistTracks)}
            disabled={playlistTracks.length === 0}
          >
            <Icon name="play" class="icon-play" />
            {m.common.playAll}
          </button>
          <button
            class="btn-round"
            onclick={() => playlistInfoDialog.open(selectedPlaylist.id)}
            title={m.playlists.editInfo}
            aria-label={m.playlists.editInfo}
          >
            <Icon name="edit" class="icon-action" />
          </button>
          <button
            class="btn-round"
            onclick={() =>
              playlistExportDialog.open({
                kind: 'playlist',
                id: selectedPlaylist.id,
                name: selectedPlaylist.name
              })}
            title={m.playlists.exportM3u}
            aria-label={m.playlists.exportM3u}
          >
            <Icon name="export" class="icon-action" />
          </button>
          <button
            class="btn-round btn-delete"
            onclick={handleDeletePlaylist}
            title={m.playlists.deletePlaylist}
            aria-label={m.playlists.deletePlaylist}
          >
            <Icon name="trash" class="icon-action" />
          </button>
        {/snippet}
        {#snippet search()}
          <TrackNarrowingControls {narrowing} />
        {/snippet}
      </PlaylistPageHeader>
    {/if}
  {/snippet}

  {#if selectedPlaylist}
    {#if selectedPlaylist.tracks.length === 0}
      <div class="empty-playlist">
        <Icon name="musicNotes" class="w-16 h-16 mb-4 opacity-50" />
        <p>{m.playlists.noTracks}</p>
        <p class="hint">{m.playlists.noTracksHint}</p>
      </div>
    {:else}
      <!-- トラック一覧（プレイリストを切り替えたら、選択・並び順の設定ごと作り直す） -->
      {#key selectedPlaylist.id}
        <TrackList
          tracks={tracksQuery?.data ? narrowing.apply(playlistTracks) : null}
          isLoading={tracksQuery?.isLoading ?? false}
          isError={tracksQuery?.isError ?? false}
          error={tracksQuery?.error ?? null}
          label={selectedPlaylist.name}
          viewId="playlist"
          sortViewId={playlistSortViewId(selectedPlaylist.id)}
          defaultColumns={['title', 'artist', 'album', 'duration']}
          defaultSort={null}
          onReorder={handleReorder}
          onRemove={handleRemoveTracks}
          removeLabel={m.playlists.removeFromPlaylist}
          {narrowing}
        />
      {/key}
    {/if}
  {/if}
</PlaylistPageShell>
