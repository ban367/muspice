<!--
  @component PlaylistSubmenu
  プレイリストに追加するためのサブメニューコンポーネント。
  ContextMenuとGroupContextMenuで共通のプレイリスト追加サブメニューを独立化。
-->
<script lang="ts">
  import type { Track, Playlist } from '#lib/types/models.js';
  import { usePlaylistsQuery, useAddTracksToPlaylistMutation } from '#lib/queries/playlists.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import MenuItem from './MenuItem.svelte';
  import MenuSub from './MenuSub.svelte';
  import Icon from './Icon.svelte';

  // Props
  interface Props {
    tracks: Track[];
    onClose: () => void;
  }

  let { tracks, onClose }: Props = $props();

  // クエリとミューテーション
  const playlistsQuery = usePlaylistsQuery();
  const addTracksMutation = useAddTracksToPlaylistMutation();

  // 曲を追加できるプレイリスト（オートプレイリストは別の枠組みのため、ここには出ない）
  const playlists = $derived(playlistsQuery.data ?? []);

  /**
   * プレイリストに追加
   */
  function handleAddToPlaylist(playlist: Playlist) {
    // メニューを閉じるとこのコンポーネントが破棄されるため、結果は待たない（失敗はトーストで通知される）
    addTracksMutation.mutate({
      playlistId: playlist.id,
      trackIds: tracks.map((track) => track.id)
    });
    onClose();
  }
</script>

<MenuSub label={m.contextMenu.addToPlaylist}>
  {#snippet icon()}
    <Icon name="plus" class="menu-icon" />
  {/snippet}
  {#if playlistsQuery.isLoading}
    <div class="menu-message">{m.common.loading}</div>
  {:else if playlists.length > 0}
    {#each playlists as playlist (playlist.id)}
      <MenuItem onSelect={() => handleAddToPlaylist(playlist)}>
        {#snippet icon()}
          <Icon name="list" class="menu-icon" />
        {/snippet}
        {playlist.name}
      </MenuItem>
    {/each}
  {:else}
    <div class="menu-message">{m.contextMenu.noPlaylists}</div>
  {/if}
</MenuSub>
