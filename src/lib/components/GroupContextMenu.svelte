<!--
  @component GroupContextMenu
  アルバム/アーティスト/ジャンル/作曲者グループ用コンテキストメニュー。
  再生キューへの追加（次のキューに追加して再生・次のキューに追加・キューの末尾に追加・キューを置き換えて
  再生）、プレイリスト追加、コピーのアクションを提供する
  （アルバムでは、アルバムの曲の情報の編集（別のウィンドウ。アルバムアートの変更もそこで行う）も）。
  一覧の項目は曲を持たないため、メニューを開いた時にそのグループの曲を取得する。
-->
<script lang="ts">
  import type { AlbumSummary, ArtistSummary, TagValueSummary } from '#lib/types/models.js';
  import {
    BaseContextMenu,
    MenuItem,
    MenuSeparator,
    PlaylistSubmenu,
    QueueMenuItems,
    Icon
  } from '#lib/components/ui/index.js';
  import { useGroupTracksQuery, type GroupType } from '#lib/queries/tracks.js';
  import { useOpenTrackEditorMutation } from '#lib/queries/trackEditor.js';
  import { notifyCueTracksSkipped, rewritableTracks } from '#lib/utils/cueTracks.js';
  import { copyTracks } from '#lib/utils/trackActions.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  type Group = AlbumSummary | ArtistSummary | TagValueSummary;

  // Props
  interface Props {
    x: number;
    y: number;
    group: Group;
    type: GroupType;
    onClose: () => void;
  }

  let { x, y, group, type, onClose }: Props = $props();

  // グループ内のすべてのトラック（取得するまでは空。その間、操作は選べない）
  const groupName = $derived(group.name);
  // アルバムは、名前とアルバムをまとめたアーティストで決まる
  const albumArtist = $derived('artist' in group ? group.artist : null);
  const tracksQuery = $derived(useGroupTracksQuery(type, groupName, albumArtist));
  const allTracks = $derived(tracksQuery.data ?? []);
  const isEmpty = $derived(allTracks.length === 0);
  // CUEシートの曲は、曲の情報を編集できない（ADR-123）。混ざったアルバムでは、CUEシートの曲を除いて
  // 編集する。すべてがCUEシートの曲の時だけ、項目を無効にして、理由を出す
  const editable = $derived(rewritableTracks(allTracks));
  const noEditable = $derived(!isEmpty && editable.length === 0);

  const openTrackEditorMutation = useOpenTrackEditorMutation();

  /**
   * アルバムの全曲を、曲の情報の編集画面でまとめて編集する（別のウィンドウ）
   */
  function handleEditTracks() {
    openTrackEditorMutation.mutate({ trackIds: editable.map((track) => track.id) });
    notifyCueTracksSkipped(allTracks.length, editable.length);
    onClose();
  }

  /** グループの全曲のファイルと曲名をコピーする（結果はトーストで知らせる） */
  function handleCopy() {
    void copyTracks(allTracks);
    onClose();
  }
</script>

<BaseContextMenu {x} {y} {onClose}>
  <div class="menu-title">{group.name}</div>
  <div class="menu-subtitle">{m.common.trackCount(group.trackCount)}</div>
  <MenuSeparator />

  <QueueMenuItems tracks={allTracks} disabled={isEmpty} {onClose} />

  <MenuSeparator />

  <PlaylistSubmenu tracks={allTracks} {onClose} />

  <MenuSeparator />

  {#if type === 'album'}
    {#if noEditable}
      <div class="menu-note">{m.contextMenu.cueTracksUnsupported}</div>
    {/if}
    <MenuItem onSelect={handleEditTracks} disabled={isEmpty || noEditable}>
      {#snippet icon()}
        <Icon name="edit" class="menu-icon" />
      {/snippet}
      {m.contextMenu.editMetadata}
    </MenuItem>
  {/if}

  <MenuItem onSelect={handleCopy} disabled={isEmpty}>
    {#snippet icon()}
      <Icon name="copy" class="menu-icon" />
    {/snippet}
    {m.contextMenu.copy}
  </MenuItem>
</BaseContextMenu>
