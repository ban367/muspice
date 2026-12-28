<script lang="ts">
  import { stopListening } from '#lib/utils/listen.js';
  import { QueryClientProvider } from '@tanstack/svelte-query';
  import { events } from '#lib/bindings.js';
  import { onMount } from 'svelte';
  import { afterNavigate } from '$app/navigation';
  import { page } from '$app/state';
  import ErrorScreen from '#lib/components/ErrorScreen.svelte';
  import { reportError } from '#lib/utils/errorLog.js';
  import { TextPromptDialog, Toast } from '#lib/components/ui/index.js';
  import Player from '#lib/components/Player.svelte';
  import Sidebar from '#lib/components/Sidebar.svelte';
  import RightSidebar from '#lib/components/RightSidebar.svelte';
  import ImportDialog from '#lib/components/ImportDialog.svelte';
  import FileDropZone from '#lib/components/FileDropZone.svelte';
  import AboutDialog from '#lib/components/AboutDialog.svelte';
  import ShortcutsDialog from '#lib/components/ShortcutsDialog.svelte';
  import TagToolsDialog from '#lib/components/TagToolsDialog.svelte';
  import OperationFailuresDialog from '#lib/components/OperationFailuresDialog.svelte';
  import FileOrganizeDialog from '#lib/components/FileOrganizeDialog.svelte';
  import LoudnessScanDialog from '#lib/components/LoudnessScanDialog.svelte';
  import ConvertDialogHost from '#lib/components/ConvertDialogHost.svelte';
  import DeleteTrackDialog from '#lib/components/DeleteTrackDialog.svelte';
  import SmartPlaylistDialog from '#lib/components/SmartPlaylistDialog.svelte';
  import NowPlayingView from '#lib/components/NowPlayingView.svelte';
  import MiniPlayer from '#lib/components/MiniPlayer.svelte';
  import { miniPlayer } from '#lib/stores/miniPlayer.svelte.js';
  import PlaylistInfoDialogHost from '#lib/components/PlaylistInfoDialogHost.svelte';
  import PlaylistExportDialog from '#lib/components/PlaylistExportDialog.svelte';
  import { playlistExportDialog } from '#lib/stores/playlistSidebar.svelte.js';
  import SettingsSync from '#lib/components/SettingsSync.svelte';
  import { ui, saveLastPage } from '#lib/stores/ui.svelte.js';
  import { importer } from '#lib/stores/importer.svelte.js';
  import { clearQueue } from '#lib/stores/player.svelte.js';
  import { watchOpenedFiles } from '#lib/stores/openedFiles.js';
  import {
    isMenuBlocked,
    provideMenuCommand,
    watchMenuCommands
  } from '#lib/stores/menuCommands.js';
  import { watchTrackCopy } from '#lib/stores/trackCopy.js';
  import { watchTrackDrag } from '#lib/stores/trackDragFiles.js';
  import { reloadLibrary } from '#lib/stores/libraryReload.js';
  import {
    showStartupNotices,
    warnUnregisteredGlobalShortcuts
  } from '#lib/stores/startupNotices.js';
  import { handleError } from '#lib/stores/error.svelte.js';
  import { tagToolsDialog } from '#lib/stores/tagTools.svelte.js';
  import { tagUndo } from '#lib/stores/tagUndo.svelte.js';
  import { deleteTrackDialog } from '#lib/stores/deleteTracks.svelte.js';
  import { fileOrganizeDialog } from '#lib/stores/fileOrganize.svelte.js';
  import { loudnessScan, loudnessScanDialog } from '#lib/stores/loudnessScan.svelte.js';
  import { operationFailuresDialog } from '#lib/stores/operationFailures.svelte.js';
  import { conversion } from '#lib/stores/convert.svelte.js';
  import { deviceSync } from '#lib/stores/deviceSync.svelte.js';
  import { smartPlaylistDialog } from '#lib/stores/smartPlaylist.svelte.js';
  import { invalidateLibraryQueries } from '#lib/queries/invalidation.js';
  import { applyTracksEdited } from '#lib/queries/trackEditor.js';
  import { createMainQueryClient } from '#lib/queries/shared.js';
  import { restoreTheme } from '#lib/utils/theme.js';
  import { rateTracks } from '#lib/utils/trackActions.js';
  import { restoreLanguage } from '#lib/i18n/i18n.svelte.js';
  import '../../app.css';
  import { m } from '#lib/i18n/i18n.svelte.js';

  // 設定を読み込むまでの間も、前回の言語・テーマで表示する（読み込んだ後は`SettingsSync`が反映する）
  restoreLanguage();
  restoreTheme();

  // 起動時に「前回開いていた画面」を開けるよう、開いた画面を記録する
  afterNavigate(({ to }) => {
    if (to) saveLastPage(to.url.pathname);
    // 別の画面へ移ったら、Now Playingの画面を閉じる（移った先の画面が見えるように）
    ui.isNowPlayingOpen = false;
  });

  // サイドバーの開閉を切り替え
  function toggleSidebar() {
    ui.isSidebarOpen = !ui.isSidebarOpen;
  }

  // サイドバーを閉じる（オーバーレイクリック時）
  function closeSidebar() {
    ui.isSidebarOpen = false;
  }

  // メニューバーからのイベントをリッスン
  onMount(() => {
    // 起動の途中で起きた問題（DBを開けずに空のライブラリで起動した、など）を知らせる
    showStartupNotices().catch((error) => handleError(error, m.startup.context));
    // グローバルホットキーを登録できなかった時（ほかのアプリが使っている）も知らせる
    void warnUnregisteredGlobalShortcuts();

    // メニューバーの、ダイアログを開く・表示を切り替える項目は、ダイアログ・曲の情報の編集画面を
    // 開いている間は受け付けない（メインウィンドウで行う操作（`watchMenuCommands`）と同じ決まり）

    // インポートダイアログを開くイベント
    const unlistenImport = events.openImportDialog.listen(() => {
      if (isMenuBlocked()) return;
      ui.isImportDialogOpen = true;
    });

    // メニュー「ファイルをインポート...」: ファイルを選ぶダイアログを開いて、インポートする
    const unlistenImportFiles = events.importFilesRequested.listen(() => {
      if (isMenuBlocked()) return;
      void importer.importFiles();
    });

    // 「このアプリで開く」・Dockのアイコンへのドロップで開かれた曲を、再生する
    const stopWatchingOpenedFiles = watchOpenedFiles();

    // メニューバーの、メインウィンドウで行う操作（新規プレイリスト・検索・「曲」メニュー。ADR-109）
    const stopWatchingMenuCommands = watchMenuCommands();
    // ⌘C・メニューバーの「コピー」（文字を選んでいなければ、選んでいる曲をコピーする。ADR-190）
    const stopWatchingTrackCopy = watchTrackCopy();
    // 曲のドラッグ（ウィンドウの外へ落とした時に、曲のファイルを渡す。ADR-191）
    const stopWatchingTrackDrag = watchTrackDrag(queryClient);
    // メニュー「ライブラリの再読み込み...」（読み込んだら、曲のキャッシュを取り直させる。ADR-128）
    const stopProvidingReload = provideMenuCommand('reloadLibrary', () =>
      reloadLibrary(queryClient)
    );
    // メニュー「評価」（付けたら、曲のキャッシュの評価を書き換える。ADR-176）
    const stopProvidingRating = provideMenuCommand('setRating', (tracks, rating) =>
      rateTracks(queryClient, tracks, rating)
    );

    // サイドバー切替イベント
    const unlistenSidebar = events.toggleSidebar.listen(() => {
      ui.isSidebarOpen = !ui.isSidebarOpen;
    });

    // Aboutダイアログイベント
    const unlistenAbout = events.showAboutDialog.listen(() => {
      if (isMenuBlocked()) return;
      ui.isAboutDialogOpen = true;
    });

    // メニュー「ミニプレーヤー」: 小さな表示と通常の表示を切り替える
    const unlistenMiniPlayer = events.toggleMiniPlayer.listen(() => {
      if (isMenuBlocked()) return;
      void miniPlayer.toggle();
    });

    // 音量の解析の進捗（設定ウィンドウで始めた解析も、曲のメニューの画面に出す）
    const stopWatchingLoudnessScan = loudnessScan.watch();
    // 形式の変換の進捗
    const stopWatchingConversion = conversion.watch();
    // デバイスへの同期の進捗（デバイスのページを離れても続く。ADR-196）
    const stopWatchingDeviceSync = deviceSync.watch();

    // インポート・再スキャン・ファイルの整理・設定ウィンドウでのライブラリフォルダの変更などで、
    // ライブラリが変わった
    const unlistenLibrary = events.libraryChanged.listen(() =>
      invalidateLibraryQueries(queryClient)
    );
    // 曲の情報の編集画面（別のウィンドウ）で、タグ・アルバムアートを保存した
    const unlistenEdited = events.tracksEdited.listen(({ payload }) =>
      applyTracksEdited(queryClient, payload)
    );
    // 曲の情報の編集画面で、タグを書き込んだ（「元に戻す」を付けて知らせる。ADR-178）
    const unlistenWritten = events.tagsWritten.listen(({ payload }) =>
      tagUndo.notifyEdited(queryClient, payload)
    );
    // 曲の情報の編集画面を開いた・閉じた（開いている間は、覆いを重ねて操作させない）
    const unlistenEditor = events.trackEditorChanged.listen(({ payload }) => {
      ui.isTrackEditorOpen = payload.open;
      if (!payload.open) tagUndo.showPending(queryClient);
    });
    // 設定ウィンドウで音楽フォルダを変え、ライブラリを置き換えた（前のライブラリの曲をキューに残さない。
    // 再生中の曲も止める）
    const unlistenClearQueue = events.clearPlayQueue.listen(() => clearQueue());

    return () => {
      stopListening(
        unlistenImport,
        unlistenImportFiles,
        unlistenSidebar,
        unlistenAbout,
        unlistenMiniPlayer,
        unlistenLibrary,
        unlistenEdited,
        unlistenWritten,
        unlistenEditor,
        unlistenClearQueue
      );
      stopWatchingOpenedFiles();
      stopWatchingMenuCommands();
      stopWatchingTrackCopy();
      stopWatchingTrackDrag();
      stopProvidingReload();
      stopProvidingRating();
      stopWatchingLoudnessScan();
      stopWatchingConversion();
      stopWatchingDeviceSync();
    };
  });

  // 表示した時は、無効化されたキャッシュだけを取り直す（`createMainQueryClient`）
  const queryClient = createMainQueryClient();

  let { children } = $props();

  /** 表示できなかったページを、作り直す関数（ページの描画で例外が起きている間だけ持つ） */
  let resetFailedPage: (() => void) | null = null;

  function onPageError(error: unknown, reset: () => void) {
    resetFailedPage = reset;
    reportError(error, `Rendering error (${page.url.pathname})`);
  }

  // 別の画面へ移ったら、表示できなかったページの表示をやめて、移った先を描く
  afterNavigate(() => {
    resetFailedPage?.();
    resetFailedPage = null;
  });
</script>

<QueryClientProvider client={queryClient}>
  <Toast />
  <SettingsSync />
  <!-- ミニプレーヤーの間は、下に隠れる通常の画面を、キーボードと読み上げでたどらせない（ADR-182） -->
  <div class="app-container" inert={ui.isTrackEditorOpen || miniPlayer.isActive}>
    <!-- モバイル用オーバーレイ -->
    {#if ui.isSidebarOpen}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="sidebar-overlay" onclick={closeSidebar}></div>
    {/if}

    <!-- サイドバー -->
    <div class={['sidebar-container', { open: ui.isSidebarOpen }]}>
      <Sidebar />
    </div>

    <!-- メインコンテンツ（右サイドバーのパネルを横に並べる間は、パネルの幅だけ寄せる） -->
    <div class={['main-container', { 'sidebar-docked': ui.isRightSidebarDocked }]}>
      <!-- モバイル用ヘッダー -->
      <header class="mobile-header">
        <button class="menu-button" aria-label={m.sidebar.openMenu} onclick={toggleSidebar}>
          <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" class="icon">
            <path
              stroke-linecap="round"
              stroke-linejoin="round"
              stroke-width="2"
              d="M4 6h16M4 12h16M4 18h16"
              stroke="currentColor"
            ></path>
          </svg>
        </button>
        <span class="mobile-title">Muspice</span>
      </header>

      <div class="main-area">
        <!-- ページコンテンツ -->
        <main class="main-content">
          <!-- ページの描画で例外が起きても、サイドバー・プレイヤーは動かし続ける（ADR-089） -->
          <svelte:boundary onerror={onPageError}>
            {@render children()}

            {#snippet failed(error, reset)}
              <ErrorScreen {error} onRetry={reset} />
            {/snippet}
          </svelte:boundary>
        </main>

        <!-- Now Playingの画面（ページの領域に重ねる。プレーヤーのアルバムアートから開く） -->
        {#if ui.isNowPlayingOpen}
          <NowPlayingView />
        {/if}
      </div>

      <!-- プレイヤー -->
      <Player />
    </div>

    <!-- 右サイドバー（固定時は埋め込み表示） -->
    <RightSidebar />
  </div>

  <!-- ミニプレーヤー（ウィンドウを小さくしている間、通常の画面の上に重ねる） -->
  {#if miniPlayer.isActive}
    <MiniPlayer />
  {/if}

  <!-- インポートダイアログ -->
  <ImportDialog />
  <FileDropZone />

  <!-- Aboutダイアログ -->
  <AboutDialog />

  <!-- キーボードショートカットの一覧（メニューバーの「ヘルプ」から開く。ADR-184） -->
  <ShortcutsDialog />

  <!-- タグの一括ツール（曲のメニューから開く。開くたびに作り直す） -->
  {#if tagToolsDialog.tracks}
    {#key tagToolsDialog.tracks}
      <TagToolsDialog tracks={tagToolsDialog.tracks} onClose={() => tagToolsDialog.close()} />
    {/key}
  {/if}

  <!-- タグの書き込みを、元に戻せなかった曲・項目（通知と、タグの一括ツールの「元に戻す」。ADR-178） -->
  {#if tagUndo.failures}
    <OperationFailuresDialog
      title={m.tagUndo.resultTitle}
      summary={tagUndo.failures.summary}
      errors={tagUndo.failures.errors}
      onClose={() => (tagUndo.failures = null)}
    />
  {/if}

  <!-- ファイルの整理（曲のメニューから開く。開くたびに作り直す） -->
  {#if fileOrganizeDialog.tracks}
    {#key fileOrganizeDialog.tracks}
      <FileOrganizeDialog
        tracks={fileOrganizeDialog.tracks}
        onClose={() => fileOrganizeDialog.close()}
      />
    {/key}
  {/if}

  <!-- 選んだ曲の音量の解析（曲のメニューから開く。開くたびに作り直す） -->
  {#if loudnessScanDialog.tracks}
    {#key loudnessScanDialog.tracks}
      <LoudnessScanDialog
        tracks={loudnessScanDialog.tracks}
        onClose={() => loudnessScanDialog.close()}
      />
    {/key}
  {/if}

  <!-- 形式の変換（曲のメニューから開く） -->
  <ConvertDialogHost />

  <!-- 曲の削除（曲のメニュー・Deleteキーから開く。開くたびに作り直す） -->
  {#if deleteTrackDialog.tracks}
    {#key deleteTrackDialog.tracks}
      <DeleteTrackDialog
        open
        tracks={deleteTrackDialog.tracks}
        onClose={() => deleteTrackDialog.close()}
      />
    {/key}
  {/if}

  <!-- 評価を付けられなかった曲（ADR-176）と、「このアプリで開く」で開けなかったファイル（ADR-143） -->
  {#if operationFailuresDialog.current}
    {#key operationFailuresDialog.current}
      <OperationFailuresDialog
        title={operationFailuresDialog.current.title}
        summary={operationFailuresDialog.current.summary}
        errors={operationFailuresDialog.current.errors}
        onClose={() => operationFailuresDialog.close()}
      />
    {/key}
  {/if}

  <!-- オートプレイリストの編集画面（サイドバー・オートプレイリストの画面から開く。開くたびに作り直す） -->
  {#if smartPlaylistDialog.target}
    {#key smartPlaylistDialog.target}
      <SmartPlaylistDialog
        smartPlaylist={smartPlaylistDialog.target.smartPlaylist}
        onClose={() => smartPlaylistDialog.close()}
      />
    {/key}
  {/if}

  <!-- プレイリストの情報（名前と説明）の編集画面 -->
  <PlaylistInfoDialogHost />

  <!-- M3U8への書き出し（サイドバーのメニュー・プレイリストの画面から開く） -->
  <PlaylistExportDialog
    playlist={playlistExportDialog.target}
    onClose={() => playlistExportDialog.close()}
  />

  <!-- テキスト入力ダイアログ（promptText()で表示） -->
  <TextPromptDialog />

  <!-- 曲の情報の編集画面（別のウィンドウ）を開いている間は、覆いを重ねて操作させない（ADR-094） -->
  {#if ui.isTrackEditorOpen}
    <div class="editor-open-overlay" aria-hidden="true"></div>
  {/if}
</QueryClientProvider>

<style>
  @reference "../../app.css";

  .app-container {
    @apply flex h-screen overflow-hidden relative;
  }

  /* ダイアログ・メニューより手前に重ね、押しても何も起きないようにする */
  .editor-open-overlay {
    @apply fixed inset-0 bg-black/40;
    z-index: 10000;
  }

  .sidebar-overlay {
    @apply hidden;
  }

  .sidebar-container {
    @apply w-64 shrink-0 h-full overflow-hidden;
  }

  .main-container {
    @apply flex-1 flex flex-col min-w-0 h-full overflow-hidden;
    transition: margin-right 0.2s ease;
  }

  /* パネルの幅のみ（アイコンバーは常に表示し、本文の右の余白で避ける） */
  .main-container.sidebar-docked {
    margin-right: var(--spacing-side-panel);
  }

  .mobile-header {
    @apply hidden items-center gap-3 py-3 px-4 bg-base-300 border-b border-border;
  }

  .menu-button {
    @apply flex items-center justify-center w-10 h-10 p-0 border-none bg-transparent text-text-primary cursor-pointer rounded-md;
  }

  .menu-button:hover {
    @apply bg-surface-active;
  }

  .menu-button .icon {
    @apply w-6 h-6;
  }

  .mobile-title {
    @apply text-xl font-bold text-text-primary;
  }

  /* ページの領域（Now Playingの画面を、この領域いっぱいに重ねる） */
  .main-area {
    @apply relative flex-1 min-h-0 flex flex-col;
  }

  .main-content {
    @apply flex-1 overflow-auto p-4 pb-player-height bg-base-100;
    padding-right: calc(1rem + 3rem); /* 右サイドバー分のスペース */
  }

  /* レスポンシブ対応 */
  @media (max-width: 1024px) {
    .sidebar-overlay {
      @apply block fixed inset-0 bg-black/50 z-40;
    }

    .sidebar-container {
      @apply fixed left-0 top-0 bottom-0 z-50 -translate-x-full transition-transform duration-300;
    }

    .sidebar-container.open {
      @apply translate-x-0;
    }

    .mobile-header {
      @apply flex;
    }
  }
</style>
