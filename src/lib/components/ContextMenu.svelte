<!--
  @component ContextMenu
  トラック用コンテキストメニュー。
  再生キューへの追加（次のキューに追加して再生・次のキューに追加・キューの末尾に追加・キューを置き換えて
  再生）、プレイリスト追加、お気に入りの切り替え、評価、再生回数のリセット、曲の情報の編集（別のウィンドウ。
  アルバムアートの変更もそこで行う）、タグの一括ツール、ファイルの整理、形式の変換、音量の解析、コピー、削除などの
  アクションを提供する。
-->
<script lang="ts">
  import { useQueryClient } from '@tanstack/svelte-query';
  import { EMPTY_ID_SET } from '#lib/utils/collections.js';
  import type { Track } from '#lib/types/models.js';
  import {
    BaseContextMenu,
    MenuHeading,
    MenuItem,
    MenuRadioGroup,
    MenuRadioItem,
    MenuSeparator,
    MenuSub,
    PlaylistSubmenu,
    QueueMenuItems,
    Icon
  } from '#lib/components/ui/index.js';
  import {
    albumOf,
    artistsOf,
    composersOf,
    goToAlbum,
    goToArtist,
    goToComposer
  } from '#lib/utils/libraryReveal.js';
  import { useSetFavoriteMutation } from '#lib/queries/tracks.js';
  import { deleteTrackDialog } from '#lib/stores/deleteTracks.svelte.js';
  import { useConvertFormatsQuery } from '#lib/queries/convert.js';
  import {
    canResetPlayCounts,
    canRewrite,
    copyTracks,
    editTracks,
    fileLocationAction,
    fileLocationLabel,
    openRewriteDialog,
    rateTracks,
    resetTrackPlayCounts,
    runFileLocationAction
  } from '#lib/utils/trackActions.js';
  import { formatRatingStars } from '#lib/utils/rating.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // Props
  interface Props {
    x: number;
    y: number;
    track: Track;
    tracks?: Track[];
    selectedTrackIds?: ReadonlySet<string>;
    onClose: () => void;
    /** 削除の画面を閉じた時（削除した時も、やめた時も）に呼ぶ（一覧が、選択を解除するのに使う） */
    onDeleteClose?: () => void;
    /** 選択した曲を、この一覧（プレイリスト）から外す操作（指定した一覧だけに項目を出す） */
    onRemoveFromList?: () => void;
    /** 一覧から外す項目の表示名（再生履歴では、履歴を消す項目） */
    removeFromListLabel?: string;
  }

  let {
    x,
    y,
    track,
    tracks = [],
    selectedTrackIds = EMPTY_ID_SET,
    onClose,
    onDeleteClose,
    onRemoveFromList,
    removeFromListLabel
  }: Props = $props();

  // 形式の変換は、変換できる環境（macOS）でだけ項目を出す
  const convertFormatsQuery = useConvertFormatsQuery();
  const canConvert = $derived((convertFormatsQuery.data?.length ?? 0) > 0);
  const setFavoriteMutation = useSetFavoriteMutation();
  const queryClient = useQueryClient();

  /** 「評価」で選べる評価（整数の星だけ。半分の星は、一覧の星を押して付ける。ADR-176） */
  const RATING_CHOICES = [2, 4, 6, 8, 10] as const;

  // 選択されたトラックの数
  const selectedCount = $derived(selectedTrackIds.size > 0 ? selectedTrackIds.size : 1);

  // 選択されたトラックのリスト
  const selectedTracks = $derived.by(() => {
    if (selectedTrackIds.size > 0 && tracks.length > 0) {
      return tracks.filter((t) => selectedTrackIds.has(t.id));
    }
    return [track];
  });

  // CUEシートの曲（アルバム1ファイルの中の曲）は、ファイルを書き換える操作に対応していない（ADR-123）。
  // 混ざった選択では、CUEシートの曲を除いて実行し、除いた数を知らせる。すべてがCUEシートの曲の時だけ、
  // 項目を無効にして、理由を出す
  // （操作の中身は、メニューバー・パネルと同じ`#lib/utils/trackActions`）
  const noRewritable = $derived(!canRewrite(selectedTracks));

  // 選択した曲がすべてお気に入りなら「外す」、そうでなければ「追加」（まだの曲をまとめて追加する）
  const allFavorite = $derived(selectedTracks.every((selected) => selected.isFavorite));

  /**
   * 選択した曲をまとめてお気に入りにする・お気に入りから外す（失敗はミューテーション内でトースト通知する）
   */
  function handleToggleFavorite() {
    setFavoriteMutation.mutate({
      trackIds: selectedTracks.map((selected) => selected.id),
      favorite: !allFavorite
    });
    onClose();
  }

  // 選択した曲がすべて同じ評価なら、その項目に印を付ける（違う評価が混ざる・半分の星なら、どれにも付けない）
  const commonRating = $derived(
    selectedTracks.every((selected) => selected.rating === selectedTracks[0].rating)
      ? selectedTracks[0]?.rating
      : undefined
  );

  /** 選択した曲すべてに、評価を付ける（失敗は、結果のダイアログかトーストで知らせる） */
  function handleRate(rating: number) {
    void rateTracks(queryClient, selectedTracks, rating);
    onClose();
  }

  /** 選択した曲すべての再生回数をリセットする（通知の「元に戻す」で戻せる。失敗はトースト通知する） */
  function handleResetPlayCounts() {
    void resetTrackPlayCounts(queryClient, selectedTracks);
    onClose();
  }

  /**
   * 選択した曲（一覧の順）の、曲の情報の編集画面を開く（別のウィンドウ。失敗はトースト通知する）
   */
  function handleEditMetadata() {
    // 1曲の編集では、一覧の並びも渡す（編集画面から前後の曲へ移れる。ADR-119）
    void editTracks(selectedTracks, tracks);
    onClose();
  }

  /**
   * 選択した曲（一覧の順）の、タグの一括ツールを開く
   */
  function handleTagTools() {
    openRewriteDialog('tagTools', selectedTracks);
    onClose();
  }

  /**
   * 選択した曲（一覧の順）の、ファイルの整理の画面を開く
   */
  function handleFileOrganize() {
    openRewriteDialog('fileOrganize', selectedTracks);
    onClose();
  }

  /**
   * 選択した曲（一覧の順）の、形式の変換の画面を開く
   */
  function handleConvert() {
    openRewriteDialog('convert', selectedTracks);
    onClose();
  }

  /**
   * 選択した曲の、音量の解析の画面を開く
   */
  function handleLoudnessScan() {
    openRewriteDialog('loudnessScan', selectedTracks);
    onClose();
  }

  // 右クリックした曲のアルバム・作曲者と、アーティストの画面でまとめるアーティスト（ADR-110・ADR-189）
  const hasAlbum = $derived(albumOf(track) !== null);
  const artists = $derived(artistsOf(track));
  const composers = $derived(composersOf(track));

  /** 右クリックした曲の、アルバムの画面を開く */
  function handleGoToAlbum() {
    void goToAlbum(track);
    onClose();
  }

  /** そのアーティストの、アーティストの画面を開く */
  function handleGoToArtist(artist: string) {
    void goToArtist(artist);
    onClose();
  }

  /** その作曲者の曲の画面を開く */
  function handleGoToComposer(composer: string) {
    void goToComposer(composer);
    onClose();
  }

  /** 選択した曲（一覧の順）のファイルと曲名をコピーする（結果はトーストで知らせる） */
  function handleCopy() {
    void copyTracks(selectedTracks);
    onClose();
  }

  /**
   * ファイルの場所を開く。見つからない曲は、ファイルを選ぶダイアログで場所を指定する（ADR-117。
   * 失敗はトースト通知する）
   */
  function handleFileLocation() {
    void runFileLocationAction(track);
    onClose();
  }

  /**
   * 選択した曲の、削除の画面を開く（`(app)/+layout.svelte`が表示する。どの一覧のメニューからも開ける）
   */
  function handleDelete() {
    deleteTrackDialog.open(selectedTracks, onDeleteClose);
    onClose();
  }
</script>

<!-- 「アーティストへ移動」のアイコン（項目とサブメニューで使う） -->
{#snippet artistIcon()}
  <svg
    xmlns="http://www.w3.org/2000/svg"
    class="menu-icon"
    fill="none"
    viewBox="0 0 24 24"
    stroke="currentColor"
    stroke-width="2"
  >
    <path stroke-linecap="round" stroke-linejoin="round" d="M20 21a8 8 0 0 0-16 0" />
    <circle cx="12" cy="8" r="4" />
  </svg>
{/snippet}

<!-- 「作曲者へ移動」のアイコン（同上） -->
{#snippet composerIcon()}
  <Icon name="feather" class="menu-icon" />
{/snippet}

<BaseContextMenu {x} {y} {onClose}>
  {#if selectedCount > 1}
    <MenuHeading>{m.contextMenu.selectedCount(selectedCount)}</MenuHeading>
    <MenuSeparator />
  {/if}

  <QueueMenuItems tracks={selectedTracks} {onClose} />

  <MenuSeparator />

  <PlaylistSubmenu tracks={selectedTracks} {onClose} />

  <MenuItem onSelect={handleToggleFavorite}>
    {#snippet icon()}
      <Icon name="heart" class="menu-icon" filled={allFavorite} />
    {/snippet}
    {allFavorite ? m.common.removeFromFavorites : m.common.addToFavorites}
  </MenuItem>

  <MenuSub label={m.fields.rating}>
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
          d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z"
        />
      </svg>
    {/snippet}
    <MenuRadioGroup
      value={String(commonRating ?? '')}
      onValueChange={(value) => handleRate(Number(value))}
    >
      <MenuRadioItem value="0">{m.contextMenu.noRating}</MenuRadioItem>
      {#each RATING_CHOICES as rating (rating)}
        <MenuRadioItem value={String(rating)}>
          <span aria-hidden="true">{formatRatingStars(rating)}</span>
          <span class="sr-only">{m.library.stars(rating / 2)}</span>
        </MenuRadioItem>
      {/each}
    </MenuRadioGroup>
  </MenuSub>

  <MenuItem onSelect={handleResetPlayCounts} disabled={!canResetPlayCounts(selectedTracks)}>
    {#snippet icon()}
      <Icon name="reset" class="menu-icon" />
    {/snippet}
    {m.contextMenu.resetPlayCounts}
  </MenuItem>

  {#if hasAlbum || artists.length > 0 || composers.length > 0}
    <MenuSeparator />
  {/if}

  {#if hasAlbum}
    <MenuItem onSelect={handleGoToAlbum}>
      {#snippet icon()}
        <Icon name="album" class="menu-icon" />
      {/snippet}
      {m.contextMenu.goToAlbum}
    </MenuItem>
  {/if}

  <!-- アーティストが複数ある曲（「A; B」）は、サブメニューで選ぶ -->
  {#if artists.length === 1}
    <MenuItem onSelect={() => handleGoToArtist(artists[0])} icon={artistIcon}>
      {m.contextMenu.goToArtist}
    </MenuItem>
  {:else if artists.length > 1}
    <MenuSub label={m.contextMenu.goToArtist} icon={artistIcon}>
      {#each artists as artist (artist)}
        <MenuItem onSelect={() => handleGoToArtist(artist)}>{artist}</MenuItem>
      {/each}
    </MenuSub>
  {/if}

  <!-- 作曲者のない曲では、項目を出さない（入っていない曲が多いため） -->
  {#if composers.length === 1}
    <MenuItem onSelect={() => handleGoToComposer(composers[0])} icon={composerIcon}>
      {m.contextMenu.goToComposer}
    </MenuItem>
  {:else if composers.length > 1}
    <MenuSub label={m.contextMenu.goToComposer} icon={composerIcon}>
      {#each composers as composer (composer)}
        <MenuItem onSelect={() => handleGoToComposer(composer)}>{composer}</MenuItem>
      {/each}
    </MenuSub>
  {/if}

  <MenuSeparator />

  {#if noRewritable}
    <div class="menu-note">{m.contextMenu.cueTracksUnsupported}</div>
  {/if}
  <MenuItem onSelect={handleEditMetadata} disabled={noRewritable}>
    {#snippet icon()}
      <Icon name="edit" class="menu-icon" />
    {/snippet}
    {m.contextMenu.editMetadata}
  </MenuItem>

  <MenuItem onSelect={handleTagTools} disabled={noRewritable}>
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
          d="M7 7h.01M7 3h5c.512 0 1.024.195 1.414.586l7 7a2 2 0 010 2.828l-7 7a2 2 0 01-2.828 0l-7-7A1.994 1.994 0 013 12V7a4 4 0 014-4z"
        />
      </svg>
    {/snippet}
    {m.contextMenu.tagTools}
  </MenuItem>

  <MenuItem onSelect={handleFileOrganize} disabled={noRewritable}>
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
          d="M9 13h6m-3-3l3 3-3 3M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z"
        />
      </svg>
    {/snippet}
    {m.contextMenu.fileOrganize}
  </MenuItem>

  {#if canConvert}
    <MenuItem onSelect={handleConvert} disabled={noRewritable}>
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
            d="M8 7h12m0 0l-4-4m4 4l-4 4m0 6H4m0 0l4 4m-4-4l4-4"
          />
        </svg>
      {/snippet}
      {m.contextMenu.convert}
    </MenuItem>
  {/if}

  <MenuItem onSelect={handleLoudnessScan} disabled={noRewritable}>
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
          d="M9 19V6m6 13V10M3 19v-4m18 4v-7M6 19v-9m12 9V4"
        />
      </svg>
    {/snippet}
    {m.contextMenu.loudnessScan}
  </MenuItem>

  <MenuItem onSelect={handleCopy}>
    {#snippet icon()}
      <Icon name="copy" class="menu-icon" />
    {/snippet}
    {m.contextMenu.copy}
  </MenuItem>

  <!-- 見つからない曲は、ファイルの場所を開く代わりに、場所を指定する（ADR-117） -->
  <!-- 見つからないCUEシートの曲は、1つのファイルに結び付けられない（フォルダから探す。ADR-123） -->
  <MenuItem onSelect={handleFileLocation} disabled={fileLocationAction(track) === 'unavailable'}>
    {#snippet icon()}
      <Icon name="folder" class="menu-icon" />
    {/snippet}
    {fileLocationLabel(track)}
  </MenuItem>

  <MenuSeparator />

  {#if onRemoveFromList}
    <MenuItem
      onSelect={() => {
        onRemoveFromList();
        onClose();
      }}
    >
      {#snippet icon()}
        <Icon name="close" class="menu-icon" />
      {/snippet}
      {removeFromListLabel}
    </MenuItem>
  {/if}

  <MenuItem onSelect={handleDelete} danger>
    {#snippet icon()}
      <Icon name="trash" class="menu-icon" />
    {/snippet}
    {m.contextMenu.deleteEllipsis}
  </MenuItem>
</BaseContextMenu>
