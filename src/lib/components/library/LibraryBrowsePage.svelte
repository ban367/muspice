<!--
  @component LibraryBrowsePage
  ライブラリブラウズページ（アルバム/アーティスト/ジャンル/作曲者）の共通レイアウト。
  検索デバウンス・表示モード切替・2ペインレイアウト・選択管理を一元化し、
  各ページ固有の表示はSnippetで注入する。

  - listView / detailView を渡すと、リストモードで2ペインレイアウトになる
  - 渡さない場合は常に gridView が表示モードに応じて描画される（ジャンル・作曲者のページ）
-->
<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import { onDestroy, untrack } from 'svelte';
  import type { RevealGroup } from '#lib/utils/libraryReveal.js';
  import LibraryHeader from './LibraryHeader.svelte';
  import { ui, type DisplayMode, type DisplayModePage } from '#lib/stores/ui.svelte.js';
  import { createSearchDebounce } from '#lib/utils/debounce.js';
  import { resolveSelectedItem } from '#lib/utils/selection.js';
  import { matchesSearchTerms, searchTerms } from '#lib/utils/searchText.js';

  // Props
  interface Props {
    /** ページタイトル（例: アルバム） */
    title: string;
    /** ヘッダーの件数の表示（例: 12枚） */
    formatCount: (count: number) => string;
    /** 詳細未選択時の件数の表示（例: 12枚のアルバム） */
    formatCountSummary: (count: number) => string;
    /** 検索ボックスのプレースホルダー */
    searchPlaceholder: string;
    /** 表示モードを覚える画面（最後に表示したモードで開く。`ui.displayModes`） */
    displayModePage: DisplayModePage;
    /** ブラウズ対象のアイテム一覧（2ペイン表示に使用） */
    items?: T[];
    /** 絞り込みの対象にする項目（検索語を、このどれかに含むアイテムだけを表示する） */
    searchFields?: (item: T) => (string | null)[];
    /**
     * 2ペイン表示で選択中のアイテムを識別するキー
     *
     * データの再取得でアイテムが作り直されても選択を保つために使う。
     * 省略時はオブジェクトの参照で比較するため、再取得のたびに先頭へ戻る。
     */
    getItemKey?: (item: T) => unknown;
    /** ヘッダーに表示する件数（省略時はitemsの件数） */
    count?: number;
    /** 詳細未選択時のプロンプト文言（例: アルバムを選択してください） */
    emptyPrompt?: string;
    /** グリッドモードでカードサイズスライダーを表示するか */
    enableCardSizeSlider?: boolean;
    /** リストペインの幅 */
    listPaneWidth?: string;
    /** ヘッダーの検索欄の左に出す、画面ごとのボタン（並び順など） */
    actions?: Snippet;
    /** 詳細未選択時に表示するアイコン */
    emptyIcon?: Snippet;
    /** グリッド表示（現在の表示モードを受け取る） */
    gridView: Snippet<[DisplayMode]>;
    /** リストモードの左ペイン（フィルタ済みアイテム・選択中・選択ハンドラを受け取る） */
    listView?: Snippet<[T[], T | null, (item: T) => void]>;
    /**
     * リストモードの右ペイン（選択中アイテムと、曲から移ってきた時の移る先の項目を受け取る）
     *
     * 移る先の項目は、リスト表示で`ui.revealGroup`を受け取った時のもの（受け取るまではnull）。
     */
    detailView?: Snippet<[T, RevealGroup | null]>;
    /** 曲から移ってくる項目の種類（「アルバムへ移動」などで、この画面を開く時。ADR-110） */
    revealKind?: RevealGroup['kind'];
    /** 曲から移ってきた時に、リスト表示の左の一覧で選ぶ項目のキー */
    revealListKey?: (request: RevealGroup) => unknown;
  }

  let {
    title,
    formatCount,
    formatCountSummary,
    searchPlaceholder,
    displayModePage,
    items = [],
    searchFields,
    getItemKey,
    count,
    emptyPrompt = '',
    enableCardSizeSlider = true,
    listPaneWidth = '18rem',
    actions,
    emptyIcon,
    gridView,
    listView,
    detailView,
    revealKind,
    revealListKey
  }: Props = $props();

  // 表示モード（画面ごとに、最後に表示したモードを覚える）
  const displayMode = $derived(ui.displayModes[displayModePage]);

  // 2ペイン表示を持つページかどうか
  const hasTwoPaneList = $derived(listView != null && detailView != null);

  // 件数（明示指定がなければitemsから算出）
  const itemCount = $derived(count ?? items.length);

  // 検索でフィルタリングされたアイテム
  const filteredItems = $derived.by(() => {
    const terms = searchTerms(ui.browseSearchQuery);
    if (terms.length === 0 || !searchFields) return items;
    return items.filter((item) => matchesSearchTerms(searchFields(item), terms));
  });

  // 選択中アイテムのキー（リストモード用）
  // getItemKey省略時はアイテム自体をキーにするため、$stateのProxyで包まないようrawで保持する
  // （Proxyで包むと元のアイテムと参照が一致せず、選択を判定できない）
  let selectedKey = $state.raw<unknown>(null);

  const keyOf = (item: T): unknown => (getItemKey ? getItemKey(item) : item);

  // 詳細に表示するアイテム（リストモード用）
  // 未選択・選択中のアイテムがフィルタ結果にない場合は先頭、結果が空ならnull
  const selectedItem = $derived(resolveSelectedItem(filteredItems, selectedKey, keyOf));

  // 検索状態（ページ間で状態が共有されるため、現在値で初期化して表示と一致させる）
  let searchTerm = $state(ui.browseSearchQuery);

  const { handleInput: debouncedSearch, cancel: cancelSearchDebounce } = createSearchDebounce(
    (query) => {
      ui.browseSearchQuery = query;
    }
  );

  onDestroy(cancelSearchDebounce);

  function handleSearchInput(value: string) {
    searchTerm = value;
    debouncedSearch(value);
  }

  function clearSearch() {
    searchTerm = '';
    cancelSearchDebounce();
    ui.browseSearchQuery = '';
  }

  /**
   * リスト表示で受け取った、曲から移ってきた時の移る先の項目（右のペインへ渡す）
   *
   * 利用者が左の一覧で選び直した・表示を切り替えた時は外す（選んだ項目の中に、同じ名前のアルバムが
   * あっても、そこへスクロールしない）。
   */
  let revealed = $state.raw<RevealGroup | null>(null);

  function handleDisplayModeChange(mode: DisplayMode) {
    ui.displayModes = { ...ui.displayModes, [displayModePage]: mode };
    // モード切り替え時に選択をリセット
    selectedKey = null;
    revealed = null;
  }

  function handleItemSelect(item: T) {
    selectedKey = keyOf(item);
    revealed = null;
  }

  // 曲から移ってきた時（`ui.revealGroup`）は、検索を外し、リスト表示では左の一覧の項目を選ぶ
  // （グリッド表示では、グリッド（`LibraryGrid`）がカードを選ぶ。ADR-110）
  $effect(() => {
    const request = ui.revealGroup;
    if (request === null || request.kind !== revealKind) return;
    untrack(() => {
      if (searchTerm !== '' || ui.browseSearchQuery !== '') clearSearch();
      if (displayMode !== 'list' || !hasTwoPaneList || !revealListKey) return;
      selectedKey = revealListKey(request);
      revealed = request;
      ui.revealGroup = null;
    });
  });
</script>

<div class="browse-page">
  <LibraryHeader
    {title}
    count={itemCount}
    {formatCount}
    {searchPlaceholder}
    {searchTerm}
    onSearchInput={handleSearchInput}
    onSearchClear={clearSearch}
    {displayMode}
    onDisplayModeChange={handleDisplayModeChange}
    showGridMode={true}
    showListMode={true}
    showCardSizeSlider={enableCardSizeSlider && displayMode === 'grid'}
    {actions}
  />

  {#if !hasTwoPaneList || displayMode === 'grid'}
    <!-- グリッド表示 -->
    <div class="grid-container">
      {@render gridView(displayMode)}
    </div>
  {:else}
    <!-- リスト表示（2ペインレイアウト） -->
    <div class="list-layout">
      <!-- 左ペイン: アイテムリスト -->
      <div class="list-pane" style="width: {listPaneWidth}">
        {@render listView?.(filteredItems, selectedItem, handleItemSelect)}
      </div>

      <!-- 右ペイン: 詳細表示 -->
      <div class="detail-pane">
        {#if selectedItem}
          {@render detailView?.(selectedItem, revealed)}
        {:else}
          <div class="empty-detail-view">
            <div class="empty-detail">
              {@render emptyIcon?.()}
              <p>{emptyPrompt}</p>
              <span>{formatCountSummary(itemCount)}</span>
            </div>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  @reference "../../../app.css";

  .browse-page {
    @apply flex flex-col h-full;
  }

  /* スクロールは中の一覧（VirtualList）が行う */
  .grid-container {
    @apply flex-1 min-h-0 overflow-hidden;
  }

  .list-layout {
    @apply flex-1 flex overflow-hidden;
  }

  .list-pane {
    @apply shrink-0 border-r border-border overflow-hidden;
  }

  .detail-pane {
    @apply flex-1 overflow-hidden;
  }

  .empty-detail-view {
    @apply h-full flex items-center justify-center;
  }

  .empty-detail {
    @apply flex flex-col items-center text-center text-text-dimmed;
  }

  .empty-detail :global(svg) {
    @apply w-16 h-16 text-text-dimmed/50 mb-4;
  }

  .empty-detail p {
    @apply text-base text-text-muted m-0;
  }

  .empty-detail span {
    @apply text-sm mt-2;
  }
</style>
