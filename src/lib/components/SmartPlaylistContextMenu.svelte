<!--
  @component SmartPlaylistContextMenu
  オートプレイリスト用のコンテキストメニュー（ADR-127）。
  再生キューへの追加、条件の編集、名前と説明の編集、プレイリストとして保存（今の曲で、通常の
  プレイリストを作る）、M3U8への書き出し、削除のアクションを提供する。
-->
<script lang="ts">
  import type { SmartPlaylist } from '#lib/types/models.js';
  import {
    BaseContextMenu,
    MenuItem,
    MenuSeparator,
    QueueMenuItems,
    Icon
  } from '#lib/components/ui/index.js';
  import {
    useDeleteSmartPlaylistMutation,
    useSmartPlaylistTracksQuery
  } from '#lib/queries/smartPlaylists.js';
  import { deleteSmartPlaylistWithConfirm } from '#lib/utils/playlistActions.js';
  import {
    promptSaveAsPlaylistName,
    smartPlaylistDialog
  } from '#lib/stores/smartPlaylist.svelte.js';
  import { playlistExportDialog, playlistInfoDialog } from '#lib/stores/playlistSidebar.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    x: number;
    y: number;
    smartPlaylist: SmartPlaylist;
    onClose: () => void;
    /** 「プレイリストとして保存...」で、名前を決めた時に呼ぶ */
    onSaveAsPlaylist: (smartPlaylistId: string, name: string) => void;
  }

  let { x, y, smartPlaylist, onClose, onSaveAsPlaylist }: Props = $props();

  const deleteMutation = useDeleteSmartPlaylistMutation();

  // 条件に合う曲（メニューを開いた時に求める。求めるまでは空で、その間、再生・キューの操作は選べない）
  const smartPlaylistId = $derived(smartPlaylist.id);
  const tracksQuery = $derived(useSmartPlaylistTracksQuery(smartPlaylistId));
  const tracks = $derived(tracksQuery.data ?? []);

  function handleEditRules() {
    smartPlaylistDialog.openEdit(smartPlaylist);
    onClose();
  }

  function handleEditInfo() {
    playlistInfoDialog.openSmartPlaylist(smartPlaylist.id);
    onClose();
  }

  async function handleSaveAsPlaylist() {
    // メニューを閉じるとこのコンポーネントは破棄されるため、使う値は先に取り出しておく
    const { id, name } = smartPlaylist;
    onClose();
    const newName = await promptSaveAsPlaylistName(name);
    if (newName !== null) onSaveAsPlaylist(id, newName);
  }

  function handleExport() {
    // 書き方を選ぶダイアログは、`(app)/+layout.svelte`が表示する
    playlistExportDialog.open({
      kind: 'smartPlaylist',
      id: smartPlaylist.id,
      name: smartPlaylist.name
    });
    onClose();
  }

  async function handleDelete() {
    const { id, name } = smartPlaylist;
    onClose();

    // オートプレイリストの画面の削除と同じ操作（開いていたら、一覧へ移る）
    await deleteSmartPlaylistWithConfirm({ id, name }, (smartPlaylistId) =>
      deleteMutation.mutateAsync(smartPlaylistId)
    );
  }
</script>

<BaseContextMenu {x} {y} {onClose}>
  <div class="menu-title">{smartPlaylist.name}</div>
  <div class="menu-subtitle">{m.smartPlaylist.title}</div>
  <MenuSeparator />

  <QueueMenuItems {tracks} disabled={tracks.length === 0} {onClose} />

  <MenuSeparator />

  <MenuItem onSelect={handleEditRules}>
    {#snippet icon()}
      <svg
        xmlns="http://www.w3.org/2000/svg"
        class="menu-icon"
        fill="none"
        viewBox="0 0 24 24"
        stroke="currentColor"
      >
        <path
          stroke-linecap="round"
          stroke-linejoin="round"
          stroke-width="2"
          d="M12 6V4m0 2a2 2 0 100 4m0-4a2 2 0 110 4m-6 8a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4m6 6v10m6-2a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4"
        />
      </svg>
    {/snippet}
    {m.smartPlaylist.editRulesEllipsis}
  </MenuItem>

  <MenuItem onSelect={handleEditInfo}>
    {#snippet icon()}
      <Icon name="edit" class="menu-icon" />
    {/snippet}
    {m.playlists.editInfoEllipsis}
  </MenuItem>

  <MenuItem onSelect={handleSaveAsPlaylist}>
    {#snippet icon()}
      <Icon name="playlistAdd" class="menu-icon" />
    {/snippet}
    {m.smartPlaylist.saveAsPlaylist}
  </MenuItem>

  <MenuItem onSelect={handleExport}>
    {#snippet icon()}
      <Icon name="export" class="menu-icon" />
    {/snippet}
    {m.playlists.exportM3u}
  </MenuItem>

  <MenuSeparator />

  <MenuItem onSelect={handleDelete} danger>
    {#snippet icon()}
      <Icon name="trash" class="menu-icon" />
    {/snippet}
    {m.common.delete}
  </MenuItem>
</BaseContextMenu>
