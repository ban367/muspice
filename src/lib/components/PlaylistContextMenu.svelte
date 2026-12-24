<!--
  @component PlaylistContextMenu
  プレイリスト用コンテキストメニュー。
  再生キューへの追加（次のキューに追加して再生・次のキューに追加・キューの末尾に追加・キューを置き換えて
  再生）、名前と説明の編集、フォルダへの移動、M3U8への書き出し、
  削除のアクションを提供する（オートプレイリストのメニューは`SmartPlaylistContextMenu`）。
-->
<script lang="ts">
  import type { Playlist, PlaylistFolder } from '#lib/types/models.js';
  import {
    BaseContextMenu,
    MenuHeading,
    MenuItem,
    MenuRadioGroup,
    MenuRadioItem,
    MenuSeparator,
    QueueMenuItems,
    Icon
  } from '#lib/components/ui/index.js';
  import {
    useDeletePlaylistMutation,
    usePlacePlaylistMutation,
    usePlaylistTracksQuery
  } from '#lib/queries/playlists.js';
  import { deletePlaylistWithConfirm } from '#lib/utils/playlistActions.js';
  import { playlistExportDialog, playlistInfoDialog } from '#lib/stores/playlistSidebar.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // Props
  interface Props {
    x: number;
    y: number;
    playlist: Playlist;
    /** 移す先に出すフォルダ（1つもなければ、「フォルダへ移動」を出さない） */
    folders?: readonly PlaylistFolder[];
    onClose: () => void;
  }

  let { x, y, playlist, folders = [], onClose }: Props = $props();

  // ミューテーション
  const deletePlaylistMutation = useDeletePlaylistMutation();
  const placePlaylistMutation = usePlacePlaylistMutation();

  // プレイリスト内のトラック（プレイリストの中の並び順。メニューを開いた時に取得する。
  // 取得するまでは空で、その間、再生・キューの操作は選べない）
  const playlistId = $derived(playlist.id);
  const tracksQuery = $derived(usePlaylistTracksQuery(playlistId));
  const playlistTracks = $derived(tracksQuery.data ?? []);

  /**
   * プレイリストの名前と説明を編集する
   */
  function handleEditInfo() {
    playlistInfoDialog.open(playlist.id);
    onClose();
  }

  /**
   * プレイリストを、フォルダへ移す（nullは、フォルダの外へ出す）
   */
  // 移動先の「フォルダなし」を表す値（フォルダのIDと重ならない）
  const NO_FOLDER = '';

  function handleMove(folderId: string | null) {
    // メニューを閉じるとこのコンポーネントが破棄されるため、結果は待たない（失敗はトーストで通知される）
    if (folderId !== playlist.folderId) {
      placePlaylistMutation.mutate({ playlistId: playlist.id, folderId });
    }
    onClose();
  }

  /**
   * プレイリストをM3U8へ書き出す（書き方を選ぶダイアログは、`(app)/+layout.svelte`が表示する）
   */
  function handleExport() {
    playlistExportDialog.open({ kind: 'playlist', id: playlist.id, name: playlist.name });
    onClose();
  }

  /**
   * プレイリストを削除
   */
  async function handleDelete() {
    // メニューを閉じるとこのコンポーネントは破棄されるため、使う値は先に取り出しておく
    const { id, name } = playlist;
    onClose();
    // プレイリストの画面の削除と同じ操作（確認の文も、開いていたら一覧へ移るのも同じ）
    await deletePlaylistWithConfirm({ id, name }, (playlistId) =>
      deletePlaylistMutation.mutateAsync(playlistId)
    );
  }
</script>

<BaseContextMenu {x} {y} {onClose}>
  <div class="menu-title">{playlist.name}</div>
  <div class="menu-subtitle">
    {m.common.trackCount(playlist.tracks.length)}
  </div>
  <MenuSeparator />

  <QueueMenuItems tracks={playlistTracks} disabled={playlistTracks.length === 0} {onClose} />

  <MenuSeparator />

  <MenuItem onSelect={handleEditInfo}>
    {#snippet icon()}
      <Icon name="edit" class="menu-icon" />
    {/snippet}
    {m.playlists.editInfoEllipsis}
  </MenuItem>

  <MenuItem onSelect={handleExport}>
    {#snippet icon()}
      <Icon name="export" class="menu-icon" />
    {/snippet}
    {m.playlists.exportM3u}
  </MenuItem>

  {#if folders.length > 0}
    <MenuSeparator />
    <MenuHeading>{m.contextMenu.moveToFolder}</MenuHeading>
    <!-- フォルダが多い場合は、この中でスクロールする -->
    <MenuRadioGroup
      value={playlist.folderId ?? NO_FOLDER}
      onValueChange={(value) => handleMove(value === NO_FOLDER ? null : value)}
      class="max-h-48 overflow-y-auto"
    >
      <MenuRadioItem value={NO_FOLDER}>{m.contextMenu.noFolder}</MenuRadioItem>
      {#each folders as folder (folder.id)}
        <MenuRadioItem value={folder.id}>{folder.name}</MenuRadioItem>
      {/each}
    </MenuRadioGroup>
    <MenuSeparator />
  {/if}

  <MenuItem onSelect={handleDelete} danger>
    {#snippet icon()}
      <Icon name="trash" class="menu-icon" />
    {/snippet}
    {m.common.delete}
  </MenuItem>
</BaseContextMenu>
