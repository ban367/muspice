<!--
  アルバムの画面。グリッド表示はアルバムのカード、リスト表示はアルバムアーティストごとのアルバムと曲
  （左にアルバムアーティスト、右にそのアルバムアーティストのアルバムと曲。アーティストの画面と同じ形）。
  どのアルバムも、まとめたアーティスト（アルバムアーティスト。なければ曲のアーティスト）の下に1回だけ出る。
  並び順（名前・アーティスト・年・追加日）は、見出しのボタンで選ぶ。リスト表示では、右のアルバムを並べ、左の一覧は
  名前の順のまま（アーティストで並べている時だけ、その向きに合わせる。ADR-177）。
  左の一覧の行は、サイドバーのプレイリストへドラッグすると、そのアルバムアーティストのアルバムの曲すべてを追加する。
-->
<script lang="ts">
  import AlbumGrid from '#lib/components/library/AlbumGrid.svelte';
  import AlbumSortMenu from '#lib/components/library/AlbumSortMenu.svelte';
  import ArtistList from '#lib/components/library/ArtistList.svelte';
  import AlbumArtistDetail from '#lib/components/library/AlbumArtistDetail.svelte';
  import LibraryBrowsePage from '#lib/components/library/LibraryBrowsePage.svelte';
  import { useAlbumsQuery } from '#lib/queries/tracks.js';
  import { albumSort } from '#lib/stores/albumSort.svelte.js';
  import { ui } from '#lib/stores/ui.svelte.js';
  import {
    albumSearchFields,
    groupAlbumsByArtist,
    type AlbumArtistEntry
  } from '#lib/utils/albumArtists.js';
  import { ALBUM_SORT_FIELDS, albumArtistDirection } from '#lib/utils/albumSort.js';
  import { matchesSearchTerms, searchTerms } from '#lib/utils/searchText.js';
  import { revealAlbumArtistKey } from '#lib/utils/libraryReveal.js';
  import { startTrackGroupDrag } from '#lib/utils/trackDrag.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  // クエリ
  const albumsQuery = useAlbumsQuery();
  const allAlbums = $derived(albumsQuery.data ?? []);

  // リスト表示の左の一覧（検索語に合うアルバムのある、アルバムアーティスト）
  // アルバム名でも探せるよう、アルバムを絞り込んでから分ける（右のペインも、合うアルバムだけを出す）
  const albumArtists = $derived.by(() => {
    const terms = searchTerms(ui.browseSearchQuery);
    const albums =
      terms.length === 0
        ? allAlbums
        : allAlbums.filter((album) => matchesSearchTerms(albumSearchFields(album), terms));
    return groupAlbumsByArtist(albums, albumArtistDirection(albumSort.albums));
  });

  // 左の一覧の行のドラッグ（検索で絞り込んでいても、アルバムアーティストのアルバムすべてを運ぶ）
  function handleAlbumArtistDragStart(event: DragEvent, albumArtist: AlbumArtistEntry) {
    const trackCount = allAlbums
      .filter((album) => album.artist === albumArtist.name)
      .reduce((sum, album) => sum + album.trackCount, 0);
    startTrackGroupDrag(
      event,
      { type: 'albumArtist', name: albumArtist.name },
      {
        label: albumArtist.name ?? m.common.unknownArtist,
        detail: m.common.trackCount(trackCount)
      }
    );
  }
</script>

<LibraryBrowsePage
  title={m.library.albums}
  displayModePage="albums"
  formatCount={m.library.albumCount}
  formatCountSummary={m.library.albumSummary}
  searchPlaceholder={m.library.searchAlbums}
  emptyPrompt={m.library.selectAlbumArtist}
  items={albumArtists}
  count={allAlbums.length}
  getItemKey={(albumArtist) => albumArtist.key}
  listPaneWidth="16rem"
  revealKind="album"
  revealListKey={(request) => (request.kind === 'album' ? revealAlbumArtistKey(request) : null)}
>
  {#snippet actions()}
    <AlbumSortMenu
      fields={ALBUM_SORT_FIELDS}
      sort={albumSort.albums}
      onChange={(sort) => (albumSort.albums = sort)}
    />
  {/snippet}

  {#snippet emptyIcon()}
    <Icon name="disc" strokeWidth={1.5} />
  {/snippet}

  {#snippet gridView(displayMode)}
    <AlbumGrid {displayMode} />
  {/snippet}

  {#snippet listView(albumArtists, selectedAlbumArtist, onSelect)}
    <ArtistList
      artists={albumArtists}
      selectedArtist={selectedAlbumArtist}
      {onSelect}
      getKey={(albumArtist) => albumArtist.key}
      label={m.fields.albumArtist}
      onDragStart={handleAlbumArtistDragStart}
    />
  {/snippet}

  {#snippet detailView(albumArtist, revealed)}
    <AlbumArtistDetail {albumArtist} reveal={revealed?.kind === 'album' ? revealed : null} />
  {/snippet}
</LibraryBrowsePage>
