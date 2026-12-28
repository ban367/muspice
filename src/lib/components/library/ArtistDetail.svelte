<!--
  @component ArtistDetail
  アーティストの画面のリスト表示の右のペインと、グリッド表示の下の中身の領域（`onClose`を渡す。ADR-097）。
  アーティストのアルバムごとの曲を表示する（`ArtistAlbumsView`）。アルバムの並び順（年・名前）は、見出しの
  ボタンで選ぶ（どのアーティストでも共通。ADR-177）。
-->
<script lang="ts">
  import type { ArtistSummary } from '#lib/types/models.js';
  import { useArtistAlbumsQuery } from '#lib/queries/tracks.js';
  import { albumSort } from '#lib/stores/albumSort.svelte.js';
  import { ARTIST_ALBUM_SORT_FIELDS, sortAlbumGroups } from '#lib/utils/albumSort.js';
  import AlbumSortMenu from './AlbumSortMenu.svelte';
  import ArtistAlbumsView from './ArtistAlbumsView.svelte';

  // Props
  interface Props {
    artist: ArtistSummary;
    /** グリッドの下の領域で出す時の、閉じるボタンの操作（渡すと、見出しを低くして閉じるボタンを出す） */
    onClose?: () => void;
  }

  let { artist, onClose }: Props = $props();

  // アーティストのアルバムと曲
  const artistName = $derived(artist.name);
  const albumsQuery = $derived(useArtistAlbumsQuery(artistName));
  const albums = $derived(sortAlbumGroups(albumsQuery.data ?? [], albumSort.artistAlbums));
</script>

<!-- 別のアーティストに切り替わったら、選択とスクロールを最初に戻す（データを取り直しただけでは戻さない） -->
{#key artistName}
  <ArtistAlbumsView
    title={artist.name}
    {albums}
    artist={artist.name}
    compact={onClose !== undefined}
    {onClose}
  >
    {#snippet headerActions()}
      <AlbumSortMenu
        fields={ARTIST_ALBUM_SORT_FIELDS}
        sort={albumSort.artistAlbums}
        onChange={(sort) => (albumSort.artistAlbums = sort)}
        compact={onClose !== undefined}
      />
    {/snippet}
  </ArtistAlbumsView>
{/key}
