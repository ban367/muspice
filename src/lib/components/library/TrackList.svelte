<!--
  @component TrackList
  曲の一覧（リスト表示・グリッド表示）。

  - リスト表示の列は、見出しの右クリックで選び、見出しのドラッグで並べ替え、境目のドラッグで幅を変える
  - 見出しのクリックで、その列で並べ替える（どの列でも並べ替えられる）
  - 列と並び順は、`viewId`ごとに覚える（`#lib/stores/trackListView.svelte`）。幅は、どの画面でも共通
  - `onReorder`を渡した一覧（プレイリスト）は、渡した順のまま並べている間、行のドラッグで並べ替えられる
  - 再生中の曲へのジャンプ（`ui.revealTrackId`）を受けて、その曲の行までスクロールして選ぶ
  - 最後に選んだ曲を、右サイドバーの曲情報パネルに出す
  - 画面の検索とフィルタ（`narrowing`）を渡した一覧は、絞り込んでいる間、行のドラッグで並べ替えられない
-->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import { useSetRatingMutation } from '#lib/queries/tracks.js';
  import { useMusicFolderQuery } from '#lib/queries/musicFolder.js';
  import { isOutsideMusicFolder } from '#lib/utils/musicFolder.js';
  import OutsideMusicFolderMark from './OutsideMusicFolderMark.svelte';
  import { player, playNow } from '#lib/stores/player.svelte.js';
  import { GRID_CARD_GAP, followSelectedTrack, ui } from '#lib/stores/ui.svelte.js';
  import { albumArtUrl } from '#lib/utils/albumArt.js';
  import type { Track } from '#lib/types/models.js';
  import PlayingIndicator from './PlayingIndicator.svelte';
  import RatingStars from './RatingStars.svelte';
  import FavoriteButton from './FavoriteButton.svelte';
  import ContextMenu from '../ContextMenu.svelte';
  import MarqueeText from '../MarqueeText.svelte';
  import AlbumArt from '../AlbumArt.svelte';
  import TrackColumnMenu from './TrackColumnMenu.svelte';
  import { TrackListView, trackListView } from '#lib/stores/trackListView.svelte.js';
  import {
    TRACK_COLUMNS,
    moveColumn,
    trackCellText,
    trackColumnLabel,
    type TrackColumnId
  } from '#lib/utils/trackColumns.js';
  import { VirtualList, Icon } from '#lib/components/ui/index.js';
  import { TrackSelection, handleTrackListKeydown } from '#lib/utils/trackSelection.svelte.js';
  import { startTrackDrag } from '#lib/utils/trackDrag.js';
  import { moveItems } from '#lib/utils/reorder.js';
  import { trackTotals } from '#lib/utils/trackTotals.js';
  import type { TrackNarrowing } from '#lib/utils/trackNarrowing.svelte.js';
  import { formatFileSize, formatTotalDuration } from '#lib/utils/format.js';
  import {
    createTrackSorter,
    initialSortDirection,
    type TrackSort,
    type TrackSortField
  } from '#lib/utils/trackSort.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // Props
  interface Props {
    tracks: Track[] | null;
    isLoading?: boolean;
    isError?: boolean;
    error?: Error | null;
    emptyMessage?: string;
    emptyHint?: string;
    /** 曲がない時に、文の下に出す操作（ライブラリが空の画面の、音楽フォルダの選択など） */
    emptyActions?: Snippet;
    displayMode?: 'grid' | 'list';
    /**
     * 列と並び順を覚える単位（画面の名前。同じ名前の一覧は、同じ設定を使う）
     *
     * 省略時は、覚えない（開くたびに既定の列・並び順になる）。
     */
    viewId?: string;
    /** 最初に表示する列（省略時は、タイトル・アーティスト・お気に入り・評価・時間） */
    defaultColumns?: readonly TrackColumnId[];
    /**
     * 最初の並び順（省略時は、追加した日時の新しい順）
     *
     * nullなら、渡した順のまま並べる（見出しをクリックすると、その項目で並べ替える）。
     */
    defaultSort?: TrackSort | null;
    /**
     * 並び順だけを覚える単位（省略時は`viewId`と同じ）
     *
     * 列はどのプレイリストでも共通にし、並び順だけをプレイリストごとに覚える、という場合に使う。
     */
    sortViewId?: string;
    /** 一覧の名前（スクリーンリーダー向け。省略時は「曲」） */
    label?: string;
    /**
     * 渡した順のまま並べている間に、行のドラッグで並べ替えた時に呼ばれる（新しい並びの全トラックID）
     *
     * 指定した一覧（プレイリスト）だけ、行のドラッグで並べ替えられる。
     */
    onReorder?: (trackIds: string[]) => void;
    /** 選択した曲を、この一覧（プレイリスト）から外す操作（右クリックのメニュー・Deleteキー） */
    onRemove?: (tracks: Track[]) => void;
    /** 一覧から外す操作の表示名 */
    removeLabel?: string;
    /**
     * 再生中の曲へのジャンプで、この一覧にその曲がない場合に、ジャンプを取り消すか
     * （ライブラリの全曲を、絞り込まずに出している一覧に指定する。ほかの一覧は、全曲の一覧へ
     * 移動するため・絞り込みを解除してから探すために残す）
     */
    isRevealFallback?: boolean;
    /**
     * 行のまとまり（続いた行のうち、同じ値を返す行が1つのまとまり）
     *
     * 渡した順のまま並べている間、まとまりの最初の行の上に、区切りの線を引く（重複した曲の一覧で使う）。
     */
    groupOf?: (track: Track) => string;
    /** 一覧の下に、曲数・時間・サイズの合計（と選んでいる曲の合計）を出すか（ADR-114） */
    showSummary?: boolean;
    /**
     * 画面の検索とフィルタ（ADR-187）
     *
     * `tracks`には、絞り込んだ後の曲を渡す。ここでは、絞り込んでいる間の並べ替えの禁止・合う曲がない時の
     * 文・再生中の曲へのジャンプでの解除に使う。
     */
    narrowing?: TrackNarrowing;
  }

  let {
    tracks,
    isLoading = false,
    isError = false,
    error = null,
    emptyMessage,
    emptyHint,
    emptyActions,
    displayMode = 'list',
    viewId,
    sortViewId,
    label,
    defaultColumns,
    defaultSort,
    onReorder,
    onRemove,
    removeLabel,
    isRevealFallback = false,
    groupOf,
    showSummary = true,
    narrowing
  }: Props = $props();

  // 行の高さの見積もり（描画した後は、VirtualListが実測した高さを使う）
  const ESTIMATED_LIST_ROW_HEIGHT = 36;
  // グリッド表示のカードの、アルバムアートを除いた高さの見積もり
  const ESTIMATED_CARD_EXTRA_HEIGHT = 52;
  // グリッド表示で、見えている範囲の前後に余分に描画する行の数（1行に何枚も並ぶため、少なくする）
  const GRID_OVERSCAN_ROWS = 2;

  // 列と並び順（画面ごとに覚える。既定の値は、最初に受け取ったものを使う）
  // svelte-ignore state_referenced_locally
  const viewDefaults = { columns: defaultColumns, sort: defaultSort };
  // svelte-ignore state_referenced_locally
  const view = viewId ? trackListView(viewId, viewDefaults) : new TrackListView(null, viewDefaults);
  // 並び順を別の単位で覚える場合は、その設定の並び順だけを使う
  // svelte-ignore state_referenced_locally
  const sortView = sortViewId ? trackListView(sortViewId, viewDefaults) : view;
  const columns = $derived(view.columns);
  const sort = $derived(sortView.sort);

  /** 検索かフィルタで、一部の曲だけを出しているか */
  const isNarrowed = $derived(narrowing?.isActive ?? false);

  // 行のドラッグで並べ替えられるか（渡した順のまま、すべての曲を並べている間だけ。絞り込んでいる間は、
  // 出ていない曲との前後が決まらない）
  const canReorder = $derived(onReorder !== undefined && sort === null && !isNarrowed);
  // 並べ替えで運んでいる曲と、落とす先の行
  let reorderIds = $state<string[] | null>(null);
  let dropTargetId = $state<string | null>(null);
  // 下へ動かしているか（落とした行の後ろに入るため、線を行の下に出す）
  let dropAfter = $state(false);
  // 運んでいる曲のうち、一覧でいちばん上の曲の位置（ドラッグを始めた時に求める）
  let firstMovedIndex = -1;

  // 見えている行だけを描画する一覧（リスト表示・グリッド表示のどちらか）
  let virtualList = $state<VirtualList<Track>>();

  // トラックの選択（クリック・キーボード）
  const selection = new TrackSelection(() => sortedTracks ?? []);

  // コンテキストメニュー状態
  let contextMenu = $state<{ x: number; y: number; track: Track } | null>(null);

  // ドラッグ状態（運んでいるのは選択中の曲）
  let isDragging = $state(false);

  // 列リサイズ状態
  let isResizing = $state(false);
  let resizingColumn = $state<TrackColumnId | null>(null);
  let resizeStartX = $state(0);
  let resizeStartWidth = $state(0);

  // 列を選ぶメニュー（見出しの右クリック）
  let columnMenu = $state<{ x: number; y: number } | null>(null);

  // 見出しのドラッグでの、列の入れ替え
  let draggingColumn = $state<TrackColumnId | null>(null);
  let dropTargetColumn = $state<TrackColumnId | null>(null);

  // グリッドテンプレート列を計算（番号の列の後に、選んだ列を並べる）
  const gridTemplateColumns = $derived(
    [ui.columnWidths.number, ...columns.map((column) => ui.columnWidths[column])]
      .map((width) => `${width}px`)
      .join(' ')
  );

  // レーティングミューテーション
  const setRatingMutation = useSetRatingMutation();
  const musicFolderQuery = useMusicFolderQuery();
  /** 音楽フォルダ（外の曲に印を付ける。未設定なら印を付けない。ADR-084） */
  const musicFolderPath = $derived(musicFolderQuery.data?.folder?.path ?? null);

  // ソートされたトラック
  const sortTracks = createTrackSorter();
  const sortedTracks = $derived(
    tracks && sort ? sortTracks(tracks, sort.field, sort.direction) : tracks
  );

  /** 行が、まとまりの最初の行か（一覧の先頭の行と、並べ替えている間は、区切らない） */
  function isGroupStart(track: Track, index: number): boolean {
    if (!groupOf || sort !== null || index === 0 || !sortedTracks) return false;
    return groupOf(sortedTracks[index - 1]) !== groupOf(track);
  }

  /** 見出しのクリック: その列で並べ替える（同じ列なら、向きを逆にする） */
  function toggleSort(field: TrackSortField) {
    sortView.sort =
      sort?.field === field
        ? { field, direction: sort.direction === 'asc' ? 'desc' : 'asc' }
        : { field, direction: initialSortDirection(field) };
  }

  function getSortIcon(field: TrackSortField): string {
    if (sort?.field !== field) return '';
    return sort.direction === 'asc' ? '↑' : '↓';
  }

  // 再生中の曲へのジャンプ: この一覧にその曲があれば、その行までスクロールして選ぶ
  $effect(() => {
    const trackId = ui.revealTrackId;
    if (trackId === null || !sortedTracks) return;
    const index = sortedTracks.findIndex((track) => track.id === trackId);
    if (index < 0 && isNarrowed) {
      // 絞り込みで出ていないことがあるため、解除して探し直す
      untrack(() => narrowing?.clear());
      return;
    }
    if (!virtualList) return;
    untrack(() => {
      if (index >= 0) {
        selection.click(trackId, { shiftKey: false, toggleKey: false });
        virtualList?.scrollToIndex(index);
        ui.revealTrackId = null;
      } else if (isRevealFallback) {
        // 全曲の一覧にもない曲（ライブラリから外した曲）は、移動できない
        ui.revealTrackId = null;
      }
    });
  });

  const selectedTracks = $derived.by(() => {
    if (!sortedTracks) return [];
    return sortedTracks.filter((track) => selection.has(track.id));
  });

  // 一覧の下の合計（表示している曲と、2曲以上を選んでいる時は選んでいる曲。ADR-114）
  const totals = $derived(trackTotals(sortedTracks ?? []));
  const selectionTotals = $derived(selectedTracks.length >= 2 ? trackTotals(selectedTracks) : null);

  // 選んでいる曲を、曲情報パネルに出す
  followSelectedTrack(() => {
    const track = selection.lastSelected;
    return track === null
      ? null
      : {
          track,
          count: selectedTracks.length,
          tracks: selectedTracks,
          listTracks: sortedTracks ?? undefined
        };
  });

  function handleTrackClick(trackId: string, event: MouseEvent) {
    selection.click(trackId, {
      shiftKey: event.shiftKey,
      toggleKey: event.ctrlKey || event.metaKey
    });
  }

  /**
   * 一覧のキーボード操作（矢印キーで選択を移す・Enterで再生する）
   */
  function handleListKeydown(event: KeyboardEvent) {
    // Delete / Backspace: 選択した曲を、この一覧（プレイリスト）から外す
    if (
      onRemove &&
      (event.key === 'Delete' || event.key === 'Backspace') &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      selectedTracks.length > 0
    ) {
      event.preventDefault();
      handleRemove();
      return;
    }

    const indexOf = (trackId: string) => sortedTracks?.findIndex((t) => t.id === trackId) ?? -1;
    handleTrackListKeydown(event, selection, {
      columns: () => (displayMode === 'grid' ? (virtualList?.getColumns() ?? null) : null),
      onActivate: (trackId) => playAt(indexOf(trackId)),
      // 移動先の行は描画されていないことがあるため、一覧の中の位置でスクロールする
      scrollTo: (trackId) => virtualList?.scrollToIndex(indexOf(trackId))
    });
  }

  function clearSelection() {
    selection.clear();
  }

  /** 一覧の中の位置を指定して、その曲を再生中の曲の次に入れて再生する（ダブルクリック・Enter） */
  function playAt(index: number) {
    if (!sortedTracks || index < 0 || index >= sortedTracks.length) return;
    playNow([sortedTracks[index]]);
  }

  function handleContextMenu(event: MouseEvent, track: Track) {
    event.preventDefault();

    selection.ensureSelected(track.id);

    contextMenu = {
      x: event.clientX,
      y: event.clientY,
      track
    };
  }

  function closeContextMenu() {
    contextMenu = null;
  }

  /** 選択した曲を、この一覧（プレイリスト）から外す */
  function handleRemove() {
    if (!onRemove || selectedTracks.length === 0) return;
    onRemove(selectedTracks);
    clearSelection();
  }

  function handleDragStart(event: DragEvent, track: Track) {
    // 選択中の曲の上で始めた場合は選択中の曲すべて、そうでなければその曲だけを運ぶ
    const trackIds = selection.beginDrag(track.id);
    // 並べ替えられる一覧では、この一覧の中への移動（並べ替え）も、ほかのプレイリストへの追加もできる
    startTrackDrag(
      event,
      trackIds,
      m.common.trackCount(trackIds.length),
      canReorder ? 'copyMove' : 'copy'
    );

    isDragging = true;
    reorderIds = canReorder ? trackIds : null;
    // 運ぶ曲の位置は、始めた時に求めておく（行の上を通るたびに、一覧を探さない）
    firstMovedIndex =
      canReorder && sortedTracks ? sortedTracks.findIndex((t) => trackIds.includes(t.id)) : -1;
  }

  function handleDragEnd() {
    isDragging = false;
    reorderIds = null;
    dropTargetId = null;
  }

  /** 並べ替え: この一覧から運んでいる曲を、行の上へ持ってきた */
  function handleRowDragOver(event: DragEvent, track: Track, index: number) {
    if (reorderIds === null) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    dropTargetId = reorderIds.includes(track.id) ? null : track.id;
    dropAfter = firstMovedIndex < index;
  }

  /** 並べ替え: 運んでいる曲を、落とした行の位置へ動かす */
  function handleRowDrop(event: DragEvent, track: Track) {
    if (reorderIds === null || !sortedTracks) return;
    event.preventDefault();
    const order = sortedTracks.map((t) => t.id);
    const next = moveItems(order, reorderIds, track.id);
    handleDragEnd();
    if (next.some((id, index) => id !== order[index])) onReorder?.(next);
  }

  function openColumnMenu(event: MouseEvent) {
    event.preventDefault();
    columnMenu = { x: event.clientX, y: event.clientY };
  }

  /** 列の入れ替えで運ぶデータの種類（曲のドラッグと区別する） */
  const COLUMN_DRAG_TYPE = 'application/x-muspice-column';

  function handleColumnDragStart(event: DragEvent, column: TrackColumnId) {
    // 幅を変えている間は、列を運ばない
    if (isResizing || !event.dataTransfer) {
      event.preventDefault();
      return;
    }
    event.dataTransfer.setData(COLUMN_DRAG_TYPE, column);
    event.dataTransfer.effectAllowed = 'move';
    draggingColumn = column;
  }

  function handleColumnDragOver(event: DragEvent, column: TrackColumnId) {
    if (draggingColumn === null) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
    dropTargetColumn = column;
  }

  function handleColumnDrop(event: DragEvent, column: TrackColumnId) {
    if (draggingColumn === null) return;
    event.preventDefault();
    view.columns = moveColumn(columns, draggingColumn, column);
    handleColumnDragEnd();
  }

  function handleColumnDragEnd() {
    draggingColumn = null;
    dropTargetColumn = null;
  }

  // 列リサイズ開始
  function handleResizeStart(event: MouseEvent, column: TrackColumnId) {
    event.preventDefault();
    event.stopPropagation();
    isResizing = true;
    resizingColumn = column;
    resizeStartX = event.clientX;
    resizeStartWidth = ui.columnWidths[column];

    document.addEventListener('mousemove', handleResizeMove);
    document.addEventListener('mouseup', handleResizeEnd);
  }

  // 列リサイズ中
  function handleResizeMove(event: MouseEvent) {
    if (!isResizing || !resizingColumn) return;

    const delta = event.clientX - resizeStartX;
    const newWidth = Math.max(TRACK_COLUMNS[resizingColumn].minWidth, resizeStartWidth + delta);

    ui.columnWidths = {
      ...ui.columnWidths,
      [resizingColumn]: newWidth
    };
  }

  // 列リサイズ終了
  function handleResizeEnd() {
    isResizing = false;
    resizingColumn = null;
    document.removeEventListener('mousemove', handleResizeMove);
    document.removeEventListener('mouseup', handleResizeEnd);
  }
</script>

<div class="flex flex-col h-full">
  <!-- コンテンツ -->
  <div class="flex-1 min-h-0">
    {#if isLoading}
      <div class="empty-state">
        <div class="spinner"></div>
        <p>{m.common.loading}</p>
      </div>
    {:else if isError}
      <div class="empty-state text-error">
        <p>{m.common.errorOccurred}</p>
        <p class="text-sm text-text-muted">{error?.message || m.common.unknownError}</p>
      </div>
    {:else if sortedTracks && sortedTracks.length > 0}
      {#if displayMode === 'list'}
        <!-- リスト表示（一覧がフォーカスを受けてキー操作を扱う。枠は出さず、選択中の行の色で示す） -->
        <VirtualList
          bind:this={virtualList}
          items={sortedTracks}
          getKey={(track) => track.id}
          estimatedRowHeight={ESTIMATED_LIST_ROW_HEIGHT}
          class="outline-none"
          role="listbox"
          aria-multiselectable="true"
          aria-label={label ?? m.library.songs}
          tabindex={0}
          onkeydown={handleListKeydown}
        >
          {#snippet header()}
            <!-- 見出しの右クリックで、列を選ぶメニューを開く -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="table-header"
              style="grid-template-columns: {gridTemplateColumns};"
              oncontextmenu={openColumnMenu}
            >
              <div class="col-number">#</div>
              {#each columns as column (column)}
                <!-- 見出しは、ドラッグで列を入れ替えられる -->
                <div
                  class={[
                    `header-cell align-${TRACK_COLUMNS[column].align}`,
                    {
                      dragging: draggingColumn === column,
                      'drop-target': dropTargetColumn === column && draggingColumn !== column
                    }
                  ]}
                  draggable="true"
                  ondragstart={(e) => handleColumnDragStart(e, column)}
                  ondragover={(e) => handleColumnDragOver(e, column)}
                  ondrop={(e) => handleColumnDrop(e, column)}
                  ondragend={handleColumnDragEnd}
                  data-column={column}
                >
                  <!-- 見出しは一覧（listbox）の中にあり、表の見出しの`aria-sort`を使えないため、
                       並べ替えている向きは名前に含める -->
                  <button
                    class="sortable"
                    onclick={() => toggleSort(column)}
                    title={trackColumnLabel(column)}
                    aria-label={sort?.field === column
                      ? m.trackList.sortedColumn(
                          trackColumnLabel(column),
                          sort.direction === 'desc'
                        )
                      : trackColumnLabel(column)}
                  >
                    <span class="truncate">
                      {column === 'favorite' ? '♥' : trackColumnLabel(column)}
                    </span>
                    {getSortIcon(column)}
                  </button>
                  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                  <div
                    class="resize-handle"
                    onmousedown={(e) => handleResizeStart(e, column)}
                    role="separator"
                    aria-orientation="vertical"
                  ></div>
                </div>
              {/each}
            </div>
          {/snippet}

          {#snippet row(track, index)}
            <!-- キー操作は一覧（listbox）で受けるため、行はフォーカスを受けない -->
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
            <div
              class={[
                'track-row',
                {
                  selected: selection.has(track.id),
                  missing: track.isMissing,
                  'group-start': isGroupStart(track, index),
                  playing: player.currentTrack?.id === track.id,
                  dragging: isDragging && selection.has(track.id),
                  'drop-target': dropTargetId === track.id,
                  'drop-after': dropTargetId === track.id && dropAfter
                }
              ]}
              title={track.isMissing ? m.common.fileMissing : undefined}
              style="grid-template-columns: {gridTemplateColumns};"
              draggable="true"
              ondragstart={(e) => handleDragStart(e, track)}
              ondragend={handleDragEnd}
              ondragover={(e) => handleRowDragOver(e, track, index)}
              ondrop={(e) => handleRowDrop(e, track)}
              onclick={(e) => handleTrackClick(track.id, e)}
              ondblclick={() => playAt(index)}
              oncontextmenu={(e) => handleContextMenu(e, track)}
              role="option"
              aria-selected={selection.has(track.id)}
              data-track-id={track.id}
            >
              <div class="col-number flex items-center justify-center">
                {#if player.currentTrack?.id === track.id}
                  <PlayingIndicator size="small" />
                {:else}
                  <span class="track-index">
                    {index + 1}
                  </span>
                {/if}
              </div>
              {#each columns as column (column)}
                {#if column === 'title'}
                  <div class="title-cell">
                    {#if isOutsideMusicFolder(track.filePath, musicFolderPath)}
                      <OutsideMusicFolderMark />
                    {/if}
                    <MarqueeText text={track.title || track.fileName} class="text-text-primary" />
                  </div>
                {:else if column === 'artist'}
                  <MarqueeText
                    text={track.artist || m.common.unknownArtist}
                    class="cell-artist text-text-secondary text-sm"
                  />
                {:else if column === 'album' || column === 'albumArtist' || column === 'genre'}
                  <MarqueeText
                    text={trackCellText(track, column)}
                    class="text-text-secondary text-sm"
                  />
                {:else if column === 'favorite'}
                  <div class="flex items-center justify-center">
                    <FavoriteButton trackId={track.id} isFavorite={track.isFavorite} />
                  </div>
                {:else if column === 'rating'}
                  <div class="col-rating flex items-center justify-center">
                    <RatingStars
                      rating={track.rating}
                      onChange={(rating) =>
                        setRatingMutation.mutateAsync({ trackId: track.id, rating })}
                    />
                  </div>
                {:else}
                  <div class="cell align-{TRACK_COLUMNS[column].align}">
                    {trackCellText(track, column)}
                  </div>
                {/if}
              {/each}
            </div>
          {/snippet}
        </VirtualList>
      {:else}
        <!-- グリッド表示 -->
        <VirtualList
          bind:this={virtualList}
          items={sortedTracks}
          getKey={(track) => track.id}
          estimatedRowHeight={ui.gridCardSize + ESTIMATED_CARD_EXTRA_HEIGHT}
          minColumnWidth={ui.gridCardWidth}
          gap={GRID_CARD_GAP}
          overscan={GRID_OVERSCAN_ROWS}
          scrollerClass="py-3"
          class="outline-none justify-items-center"
          role="listbox"
          aria-multiselectable="true"
          aria-label={label ?? m.library.songs}
          tabindex={0}
          onkeydown={handleListKeydown}
        >
          {#snippet row(track, index)}
            <!-- キー操作は一覧（listbox）で受けるため、カードはフォーカスを受けない -->
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
            <div
              class={[
                'track-card',
                {
                  selected: selection.has(track.id),
                  missing: track.isMissing,
                  playing: player.currentTrack?.id === track.id
                }
              ]}
              title={track.isMissing ? m.common.fileMissing : undefined}
              style="width: {ui.gridCardWidth}px;"
              draggable="true"
              ondragstart={(e) => handleDragStart(e, track)}
              ondragend={handleDragEnd}
              onclick={(e) => handleTrackClick(track.id, e)}
              ondblclick={() => playAt(index)}
              oncontextmenu={(e) => handleContextMenu(e, track)}
              role="option"
              aria-selected={selection.has(track.id)}
              data-track-id={track.id}
            >
              <div class="track-card-art">
                <AlbumArt
                  src={albumArtUrl(track.id)}
                  alt={m.common.albumArt}
                  placeholderType="music"
                />
                {#if player.currentTrack?.id === track.id}
                  <div class="absolute inset-0 bg-black/50 flex items-center justify-center">
                    <PlayingIndicator size="large" />
                  </div>
                {/if}
                {#if isOutsideMusicFolder(track.filePath, musicFolderPath)}
                  <span class="card-outside-mark"><OutsideMusicFolderMark /></span>
                {/if}
              </div>
              <div class="text-center">
                <MarqueeText text={track.title || track.fileName} class="grid-card-title" />
                <MarqueeText
                  text={track.artist || m.common.unknownArtist}
                  class="grid-card-subtitle"
                />
              </div>
            </div>
          {/snippet}
        </VirtualList>
      {/if}
    {:else}
      <div class="empty-state">
        <Icon name="musicNotes" class="w-16 h-16 text-text-dimmed/50 mb-4" />
        {#if isNarrowed}
          <p>{m.library.noMatches}</p>
          <p class="text-sm text-text-dimmed">{m.library.noMatchesInListHint}</p>
        {:else}
          <p>{emptyMessage ?? m.library.emptyLibrary}</p>
          <p class="text-sm text-text-dimmed">{emptyHint ?? m.library.emptyLibraryHint}</p>
          {@render emptyActions?.()}
        {/if}
      </div>
    {/if}
  </div>

  <!-- 曲数・時間・サイズの合計（ミュージックの画面の下の表示にあたる） -->
  {#if showSummary && sortedTracks && sortedTracks.length > 0}
    <p class="list-summary" aria-live="polite">
      {m.trackList.summary(
        totals.count,
        formatTotalDuration(totals.duration),
        formatFileSize(totals.size)
      )}
      {#if selectionTotals}
        <span class="selection-summary">
          {m.trackList.selectionSummary(
            selectionTotals.count,
            formatTotalDuration(selectionTotals.duration),
            formatFileSize(selectionTotals.size)
          )}
        </span>
      {/if}
    </p>
  {/if}
</div>

<!-- コンテキストメニュー -->
{#if contextMenu}
  <ContextMenu
    x={contextMenu.x}
    y={contextMenu.y}
    track={contextMenu.track}
    tracks={sortedTracks || []}
    selectedTrackIds={selection.ids}
    onClose={closeContextMenu}
    onDeleteClose={clearSelection}
    onRemoveFromList={onRemove ? handleRemove : undefined}
    removeFromListLabel={removeLabel}
  />
{/if}

<!-- 列を選ぶメニュー -->
{#if columnMenu}
  <TrackColumnMenu
    x={columnMenu.x}
    y={columnMenu.y}
    {view}
    {sortView}
    onClose={() => (columnMenu = null)}
  />
{/if}

<style>
  @reference "../../../app.css";

  /* 一覧の下の合計（1行。長い時は省く） */
  .list-summary {
    @apply shrink-0 m-0 px-3 pt-1.5 text-xs text-text-muted text-center truncate;
  }

  .selection-summary {
    @apply ml-3 text-text-secondary;
  }
  /* 列の見出し（VirtualListが一覧の上に固定して表示する） */
  /* 列が多くて幅に収まらない場合は、見出しと行を列の幅の合計まで広げ、横にスクロールする */
  .table-header {
    @apply grid gap-3 px-4 py-1.5 text-xs font-semibold uppercase text-text-muted border-b border-border bg-base-100;
    min-width: max-content;
  }

  .header-cell {
    @apply relative flex items-center min-w-0;
  }

  .header-cell.align-right {
    @apply justify-end;
  }

  .header-cell.align-center {
    @apply justify-center;
  }

  /* 入れ替えで運んでいる列と、落とす先の列 */
  .header-cell.dragging {
    @apply opacity-50;
  }

  .header-cell.drop-target {
    box-shadow: inset 2px 0 0 var(--color-primary);
  }

  .resize-handle {
    @apply absolute right-0 top-0 bottom-0 w-1 cursor-col-resize bg-transparent transition-colors;
    transform: translateX(50%);
  }

  .resize-handle:hover {
    @apply bg-primary;
  }

  .sortable {
    @apply flex items-center gap-1 min-w-0 bg-transparent border-none text-text-muted cursor-pointer text-left text-xs font-semibold uppercase p-0 transition-colors hover:text-text-primary;
  }

  .track-row {
    @apply grid gap-3 px-4 py-1.5 items-center cursor-pointer rounded transition-colors select-none;
    min-width: max-content;
  }

  /* 文字で出す列のセル */
  .cell {
    @apply min-w-0 truncate text-text-muted text-sm tabular-nums;
  }

  .cell.align-right {
    @apply text-right;
  }

  .cell.align-center {
    @apply text-center;
  }

  .track-row:hover {
    @apply bg-surface;
  }

  /* タイトルの前に、音楽フォルダの外の曲の印を出す */
  .title-cell {
    @apply flex items-center gap-1 min-w-0 text-text-muted;
  }

  /* カードの画像の右上に、音楽フォルダの外の曲の印を出す */
  .card-outside-mark {
    @apply absolute top-1 right-1 p-0.5 rounded bg-black/60 text-white;
  }

  /* ファイルが見つからない曲（再生できない）は薄く表示する */
  .track-row.missing {
    @apply opacity-50;
  }

  .track-row.selected {
    @apply bg-primary/20;
  }

  .track-row.playing {
    @apply bg-secondary/15;
  }

  .track-row.playing :global(.cell-artist) {
    @apply text-secondary;
  }

  .track-row.dragging {
    @apply opacity-50 bg-primary/30;
  }

  /* まとまりの最初の行（重複した曲の一覧）: 前のまとまりとの間に、線を引く */
  .track-row.group-start {
    @apply rounded-t-none;
    box-shadow: inset 0 1px 0 var(--color-border);
  }

  /* 並べ替えで、運んでいる曲を落とす先の行 */
  .track-row.drop-target {
    box-shadow: inset 0 2px 0 var(--color-primary);
  }

  .track-row.drop-target.drop-after {
    box-shadow: inset 0 -2px 0 var(--color-primary);
  }

  /* 番号列 */
  .col-number {
    @apply text-xs;
  }

  .track-index {
    @apply text-sm text-text-muted min-w-5 text-center;
  }

  /* レーティング */
  .col-rating {
    @apply text-xs text-text-muted;
  }

  /* トラックカード */
  /* 枠の内側は、選択・再生中を示す線（2px）と余白を合わせて、ほかのカード（.grid-card）と同じ6pxにする */
  /* トランジションに幅は含めない（カードの大きさのスライダーに、遅れずに追随させる） */
  .track-card {
    @apply p-1 bg-base-300 rounded-lg cursor-pointer border-2 border-transparent
           transition-[background-color,border-color,box-shadow,translate];
  }

  .track-card-art {
    @apply relative w-full aspect-square rounded-md overflow-hidden bg-base-400 mb-1.5;
  }

  .track-card:hover {
    @apply -translate-y-0.5 shadow-lg bg-surface-hover;
  }

  /* ファイルが見つからない曲（再生できない）は薄く表示する */
  .track-card.missing {
    @apply opacity-50;
  }

  .track-card.selected {
    @apply bg-primary/20 border-primary;
  }

  .track-card.playing {
    @apply border-secondary;
  }
</style>
