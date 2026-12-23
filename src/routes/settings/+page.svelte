<script lang="ts">
  import { untrack } from 'svelte';
  import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
  import {
    useGlobalShortcutsQuery,
    SETTINGS_EDITED_IN_MAIN_WINDOW,
    useOutputDevicesQuery,
    useSaveSettingsMutation,
    useSettingsQuery
  } from '#lib/queries/settings.js';
  import { useLibraryFoldersQuery } from '#lib/queries/libraryFolders.js';
  import type {
    AiShuffleMode,
    Language,
    Settings,
    SidebarItem,
    StartupPage,
    Theme,
    GlobalShortcutAction
  } from '#lib/types/models.js';
  import { isRiskyShortcut, recordShortcut, shortcutKeyNames } from '#lib/utils/globalShortcut.js';
  import { SIDEBAR_ITEMS, libraryScreen } from '#lib/utils/libraryNav.js';
  import { showSuccess } from '#lib/stores/error.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  // 設定の値の範囲はRust側（settings.rs）の定数をtauri-spectaで共有する
  import { AUTO_BACKUP_KEEP, DEFAULT_ACCENT_COLOR, LIBRARY_SCAN_INTERVALS } from '#lib/bindings.js';
  import LibraryFolderSettings from '#lib/components/LibraryFolderSettings.svelte';
  import MusicFolderTemplateSetting from '#lib/components/MusicFolderTemplateSetting.svelte';
  import LibraryXmlImportSettings from '#lib/components/LibraryXmlImportSettings.svelte';
  import LibraryExportSettings from '#lib/components/LibraryExportSettings.svelte';
  import LoudnessScanSettings from '#lib/components/LoudnessScanSettings.svelte';
  import LibraryBackupSettings from '#lib/components/LibraryBackupSettings.svelte';
  import MusicAnalysisSettings from '#lib/components/MusicAnalysisSettings.svelte';
  import { MusicFolderDraft } from '#lib/stores/musicFolderDraft.svelte.js';
  import { DiscardConfirm } from '#lib/components/ui/index.js';

  type SettingsSection = 'general' | 'playback' | 'library' | 'ai' | 'appearance';

  // 選択肢の値（ラベルは表示の言語に合わせてテンプレートで`m`から読む）
  const sections: SettingsSection[] = ['general', 'playback', 'library', 'ai', 'appearance'];
  // AIシャッフルの選び方
  const aiShuffleModes: AiShuffleMode[] = ['similar', 'frequentlyPlayed', 'rarelyPlayed'];
  const startupPages: StartupPage[] = ['lastOpened', 'songs'];
  // サイドバーの項目（サイドバーに並ぶ順。ライブラリの画面の表から作る）
  const sidebarItems = SIDEBAR_ITEMS;
  const themes: Theme[] = ['dark', 'light', 'system'];

  // 言語の名前は、その言語で表示する（どの言語を表示中でも選べるように）
  const languages: { value: Language; label: string }[] = [
    { value: 'ja', label: '日本語' },
    { value: 'en', label: 'English' }
  ];

  let activeSection: SettingsSection = $state('general');

  const settingsQuery = useSettingsQuery();
  // ネットワーク上のライブラリフォルダ（NASなど）がある時は、定期的な再スキャンを勧める（ADR-120）
  const libraryFoldersQuery = useLibraryFoldersQuery();
  const hasNetworkFolder = $derived(
    libraryFoldersQuery.data?.folders.some((folder) => folder.isNetwork) ?? false
  );
  const saveMutation = useSaveSettingsMutation();

  // 編集中の設定（適用前）。保存済みの設定を読み込んだら初期値にする
  let pending = $state<Settings | null>(null);
  $effect.pre(() => {
    if (settingsQuery.data && pending === null) {
      pending = { ...settingsQuery.data };
    }
  });

  // メインウィンドウで変える設定（この画面には項目がない）は、この画面を開いている間に変えられた値を、
  // 編集中の設定へ取り込む（適用で元に戻さないため）
  $effect(() => {
    const saved = settingsQuery.data;
    if (!saved) return;
    untrack(() => {
      if (pending === null) return;
      for (const key of SETTINGS_EDITED_IN_MAIN_WINDOW) {
        copySetting(pending, saved, key);
      }
    });
  });

  /** 設定の1項目を写す */
  function copySetting<K extends keyof Settings>(to: Settings, from: Settings, key: K) {
    to[key] = from[key];
  }

  // グローバルホットキーの割り当てと、登録できているか（保存した設定がオンの間だけ、登録されている）
  const globalShortcutsQuery = useGlobalShortcutsQuery(() => activeSection === 'general');
  const globalShortcuts = $derived(globalShortcutsQuery.data ?? []);
  const isGlobalShortcutsSaved = $derived(settingsQuery.data?.globalShortcuts ?? false);

  // ホットキーの割り当ての記録（「変更」を押してから、次に押した組み合わせを割り当てる。ADR-122）
  let recordingAction = $state<GlobalShortcutAction | null>(null);
  let shortcutError = $state<string | null>(null);

  // 一般のセクションを離れたら、記録をやめる（見えない行の割り当てを、押したキーで変えない）
  $effect(() => {
    if (activeSection !== 'general') {
      recordingAction = null;
      shortcutError = null;
    }
  });

  /** 入力中の割り当て（割り当てのない操作はnull） */
  function pendingShortcut(action: GlobalShortcutAction): string | null {
    return pending?.globalShortcutKeys.find((key) => key.action === action)?.shortcut ?? null;
  }

  /** 保存した割り当て（登録できなかった知らせを、保存した割り当てにだけ出す） */
  function savedShortcut(action: GlobalShortcutAction): string | null {
    return (
      settingsQuery.data?.globalShortcutKeys.find((key) => key.action === action)?.shortcut ?? null
    );
  }

  function setShortcut(action: GlobalShortcutAction, shortcut: string | null) {
    if (!pending) return;
    const others = pending.globalShortcutKeys.filter((key) => key.action !== action);
    pending.globalShortcutKeys = shortcut === null ? others : [...others, { action, shortcut }];
  }

  /** 修飾キーが1つだけの割り当てがあるか（理由の説明を、一覧の下に出す） */
  const hasRiskyShortcut = $derived(
    pending?.globalShortcutKeys.some((key) => isRiskyShortcut(key.shortcut)) ?? false
  );

  function startRecording(action: GlobalShortcutAction) {
    recordingAction = action;
    shortcutError = null;
  }

  /** 割り当てを記録している間は、押したキーを割り当てにする（Escで取り消す） */
  function handleShortcutKeydown(event: KeyboardEvent) {
    const action = recordingAction;
    if (action === null || activeSection !== 'general') return;
    event.preventDefault();
    event.stopPropagation();
    if (event.code === 'Escape' && !event.ctrlKey && !event.altKey && !event.metaKey) {
      recordingAction = null;
      shortcutError = null;
      return;
    }
    const recorded = recordShortcut(event);
    switch (recorded.kind) {
      case 'modifierOnly':
        return;
      case 'needsModifier':
        shortcutError = m.settings.globalShortcutNeedsModifier;
        return;
      case 'unsupported':
        shortcutError = m.settings.globalShortcutUnsupported;
        return;
    }
    const other = pending?.globalShortcutKeys.find(
      (key) => key.action !== action && key.shortcut === recorded.shortcut
    );
    if (other) {
      shortcutError = m.settings.globalShortcutInUse(
        m.settings.globalShortcutActions[other.action]
      );
      return;
    }
    setShortcut(action, recorded.shortcut);
    recordingAction = null;
    shortcutError = null;
  }

  // 出力デバイスの一覧（再生の設定を開いている間だけ取得する）
  const outputDevicesQuery = useOutputDevicesQuery(() => activeSection === 'playback');
  // 選んであるデバイスが一覧にない（接続されていない）場合も、選択肢として残す
  const isSelectedDeviceMissing = $derived(
    pending !== null &&
      pending.outputDeviceId !== null &&
      outputDevicesQuery.data !== undefined &&
      !outputDevicesQuery.data.some((device) => device.id === pending?.outputDeviceId)
  );

  // 選んで、「適用」を待っている音楽フォルダ（音楽フォルダは`settings.json`ではなく、ライブラリに持つ。#408）
  const musicFolderDraft = new MusicFolderDraft();

  const hasSettingsChanges = $derived.by(() => {
    const saved = settingsQuery.data;
    if (pending === null || saved === undefined) return false;
    const current = pending;
    // 項目は値（文字列・数値・真偽値）か、その配列のため、1つずつ文字列にして比べる
    return (Object.keys(saved) as (keyof Settings)[]).some(
      (key) => JSON.stringify(current[key]) !== JSON.stringify(saved[key])
    );
  });
  const hasChanges = $derived(hasSettingsChanges || musicFolderDraft.choice !== null);
  // 音楽フォルダを変えている間（置き換えの確認・曲の読み込みを含む）
  let isApplyingMusicFolder = $state(false);
  /** 設定の保存・音楽フォルダの置き換えを実行中か（その間は、ウィンドウを閉じさせない） */
  const isApplying = $derived(saveMutation.isPending || isApplyingMusicFolder);

  /** サイドバーの項目の、表示・非表示を切り替える（隠す項目の一覧を、作り直して入れる） */
  function setSidebarItemShown(item: SidebarItem, shown: boolean) {
    if (pending === null) return;
    const hidden = pending.hiddenSidebarItems.filter((candidate) => candidate !== item);
    if (!shown) hidden.push(item);
    // サイドバーに並ぶ順にそろえる（切り替えた順によらず、同じ内容なら同じ値にする）
    pending.hiddenSidebarItems = sidebarItems.filter((candidate) => hidden.includes(candidate));
  }

  // 保存済みの言語・テーマ・アクセントカラーは、レイアウトの`SettingsSync`が反映する

  /**
   * 変えた設定を保存し、選んだ音楽フォルダに変える
   *
   * 設定の保存に失敗した時は、音楽フォルダも変えない。音楽フォルダの置き換えの確認でやめた時は、
   * 選んだフォルダのまま残る（保存した設定は、そのまま）。
   */
  async function applySettings() {
    if (!pending) return;
    if (hasSettingsChanges) {
      try {
        await saveMutation.mutateAsync({ ...pending });
        // 「適用」のボタンが押せなくなるだけでは、保存できたかが分かりにくいため、知らせる
        showSuccess(m.settings.applied);
        // 保存でグローバルホットキーを登録し直すため、登録できたかを読み直す
        void globalShortcutsQuery.refetch();
      } catch {
        // 失敗はミューテーション内でトースト通知済み
        return;
      }
    }
    if (musicFolderDraft.choice === null) return;
    isApplyingMusicFolder = true;
    try {
      await musicFolderDraft.apply();
    } finally {
      isApplyingMusicFolder = false;
    }
  }

  /** 未適用の変更を破棄して閉じるかを、確かめているか */
  let isConfirmingDiscard = $state(false);

  async function closeWindow() {
    await getCurrentWebviewWindow().close();
  }

  /**
   * 設定ウィンドウを閉じる（「キャンセル」「閉じる」）
   *
   * 音楽フォルダの置き換え・保存の間は閉じない（閉じると、結果の知らせを出すウィンドウがなくなる）。
   * 未適用の変更がある時は、破棄するかを確かめてから閉じる。
   */
  function cancel() {
    if (isApplying) return;
    if (hasChanges) {
      isConfirmingDiscard = true;
      return;
    }
    void closeWindow();
  }
</script>

<!-- ホットキーの割り当てを記録している間だけ、押したキーを受け取る -->
<svelte:window onkeydowncapture={handleShortcutKeydown} />

<div class="settings-container">
  <!-- サイドバー -->
  <nav class="settings-sidebar">
    <h2 class="settings-header">{m.settings.title}</h2>
    <!-- 幅・項目の大きさ・文字の大きさは、メインウィンドウの左サイドバーとそろえる（#432） -->
    <ul class="settings-nav">
      {#each sections as section (section)}
        <li>
          <button
            class="nav-item-base settings-nav-item"
            class:active={activeSection === section}
            onclick={() => (activeSection = section)}
          >
            {#if section === 'general'}
              <svg
                xmlns="http://www.w3.org/2000/svg"
                class="nav-icon"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                stroke-width="2"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z"
                />
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"
                />
              </svg>
            {:else if section === 'playback'}
              <svg
                xmlns="http://www.w3.org/2000/svg"
                class="nav-icon"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                stroke-width="2"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  d="M11 5L6 9H2v6h4l5 4V5zM15.54 8.46a5 5 0 010 7.07M19.07 4.93a10 10 0 010 14.14"
                />
              </svg>
            {:else if section === 'library'}
              <svg
                xmlns="http://www.w3.org/2000/svg"
                class="nav-icon"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                stroke-width="2"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2V7z"
                />
              </svg>
            {:else if section === 'ai'}
              <!-- AIシャッフルのボタンと同じ、きらめきの形 -->
              <svg
                xmlns="http://www.w3.org/2000/svg"
                class="nav-icon"
                viewBox="0 0 24 24"
                fill="currentColor"
              >
                <path
                  d="M10 3l1.9 5.1L17 10l-5.1 1.9L10 17l-1.9-5.1L3 10l5.1-1.9L10 3zm8 10l.95 2.05L21 16l-2.05.95L18 19l-.95-2.05L15 16l2.05-.95L18 13zM18 2l.7 1.3L20 4l-1.3.7L18 6l-.7-1.3L16 4l1.3-.7L18 2z"
                />
              </svg>
            {:else}
              <svg
                xmlns="http://www.w3.org/2000/svg"
                class="nav-icon"
                fill="none"
                viewBox="0 0 24 24"
                stroke="currentColor"
                stroke-width="2"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  d="M7 21a4 4 0 01-4-4V5a2 2 0 012-2h4a2 2 0 012 2v12a4 4 0 01-4 4zm0 0h12a2 2 0 002-2v-4a2 2 0 00-2-2h-2.343M11 7.343l1.657-1.657a2 2 0 012.828 0l2.829 2.829a2 2 0 010 2.828l-8.486 8.485M7 17h.01"
                />
              </svg>
            {/if}
            {m.settings.sections[section]}
          </button>
        </li>
      {/each}
    </ul>
  </nav>

  <!-- メインコンテンツ -->
  <div class="settings-main">
    <div class="settings-content">
      <!-- ライブラリフォルダの操作（再スキャン・削除など）はすぐに反映する（下の「適用」の対象外）。
           音楽フォルダの変更は、選ぶだけで、下の「適用」で反映する（#408）。
           再スキャンの途中で別のセクションへ移っても進捗を保つよう、常に置いて表示だけを切り替える -->
      <div hidden={activeSection !== 'library'}>
        <LibraryFolderSettings musicFolder={musicFolderDraft}>
          <!-- 音楽フォルダの書式・取り込む曲のコピー・整理された状態に保つは、ほかの設定と同じく
               「適用」で保存する -->
          {#if pending}
            <MusicFolderTemplateSetting bind:template={pending.musicFolderTemplate} />
            <div class="setting-item">
              <label class="setting-checkbox-label">
                <input
                  type="checkbox"
                  class="setting-checkbox"
                  bind:checked={pending.copyToMusicFolder}
                />
                {m.musicFolder.copyOnImport}
              </label>
              <p class="setting-description">{m.musicFolder.copyOnImportHint}</p>
            </div>
            <div class="setting-item">
              <label class="setting-checkbox-label">
                <input
                  type="checkbox"
                  class="setting-checkbox"
                  bind:checked={pending.keepMusicFolderOrganized}
                />
                {m.musicFolder.keepOrganized}
              </label>
              <p class="setting-description">{m.musicFolder.keepOrganizedHint}</p>
            </div>
          {/if}
        </LibraryFolderSettings>
        <LibraryXmlImportSettings />
        <LibraryExportSettings />
        <LoudnessScanSettings />
        <LibraryBackupSettings>
          <!-- 自動のバックアップは、ほかの設定と同じく「適用」で保存する -->
          {#if pending}
            <div class="setting-item">
              <label class="setting-checkbox-label">
                <input type="checkbox" class="setting-checkbox" bind:checked={pending.autoBackup} />
                {m.backup.autoBackup}
              </label>
              <p class="setting-description">{m.backup.autoBackupHint(AUTO_BACKUP_KEEP)}</p>
            </div>
          {/if}
        </LibraryBackupSettings>
      </div>

      {#if activeSection === 'library'}
        {#if pending}
          <section class="settings-section">
            <h4 class="subsection-title">{m.settings.autoSync}</h4>

            <div class="setting-item">
              <label class="setting-checkbox-label">
                <input
                  type="checkbox"
                  class="setting-checkbox"
                  bind:checked={pending.watchLibraryFolders}
                />
                {m.settings.watchFolders}
              </label>
              <p class="setting-description">
                {m.settings.watchFoldersHint}
              </p>
            </div>

            <div class="setting-item">
              <label class="setting-label" for="scan-interval">{m.settings.scanInterval}</label>
              <select
                id="scan-interval"
                class="setting-select"
                bind:value={pending.libraryScanIntervalMinutes}
              >
                {#each LIBRARY_SCAN_INTERVALS as minutes (minutes)}
                  <option value={minutes}>{m.settings.scanIntervals[minutes]}</option>
                {/each}
              </select>
              <p class="setting-description">
                {m.settings.scanIntervalHint}
              </p>
              {#if hasNetworkFolder && pending.libraryScanIntervalMinutes === 0}
                <p class="setting-description network-hint" role="note">
                  {m.settings.networkFolderHint}
                </p>
              {/if}
            </div>
          </section>
        {/if}
      {:else if !pending}
        <p class="setting-description">
          {settingsQuery.isError ? m.settings.loadFailed : m.common.loading}
        </p>
      {:else if activeSection === 'general'}
        <section class="settings-section">
          <h3 class="settings-title">{m.settings.sections.general}</h3>

          <div class="setting-item">
            <label class="setting-label" for="language">{m.settings.language}</label>
            <select id="language" class="setting-select" bind:value={pending.language}>
              {#each languages as option (option.value)}
                <option value={option.value}>{option.label}</option>
              {/each}
            </select>
          </div>

          <div class="setting-item">
            <label class="setting-label" for="startup">{m.settings.startupPage}</label>
            <select id="startup" class="setting-select" bind:value={pending.startupPage}>
              {#each startupPages as page (page)}
                <option value={page}>{m.settings.startupPages[page]}</option>
              {/each}
            </select>
          </div>

          <fieldset class="setting-item sidebar-items">
            <legend class="setting-label">{m.settings.sidebarItems}</legend>
            <div class="sidebar-item-grid">
              {#each sidebarItems as item (item)}
                <label class="setting-checkbox-label">
                  <input
                    type="checkbox"
                    class="setting-checkbox"
                    checked={!pending.hiddenSidebarItems.includes(item)}
                    onchange={(e) => setSidebarItemShown(item, e.currentTarget.checked)}
                  />
                  {libraryScreen(item).label()}
                </label>
              {/each}
            </div>
            <p class="setting-description">{m.settings.sidebarItemsHint}</p>
          </fieldset>

          <div class="setting-item">
            <label class="setting-checkbox-label">
              <input
                type="checkbox"
                class="setting-checkbox"
                bind:checked={pending.stayInMenuBar}
              />
              {m.settings.stayInMenuBar}
            </label>
            <p class="setting-description">{m.settings.stayInMenuBarHint}</p>
          </div>

          <div class="setting-item">
            <label class="setting-checkbox-label">
              <input
                type="checkbox"
                class="setting-checkbox"
                bind:checked={pending.notifyTrackChange}
              />
              {m.settings.notifyTrackChange}
            </label>
            <p class="setting-description">{m.settings.notifyTrackChangeHint}</p>
          </div>

          <div class="setting-item">
            <label class="setting-checkbox-label">
              <input
                type="checkbox"
                class="setting-checkbox"
                bind:checked={pending.globalShortcuts}
              />
              {m.settings.globalShortcuts}
            </label>
            <p class="setting-description">{m.settings.globalShortcutsHint}</p>
            <ul class="shortcut-list">
              {#each globalShortcuts as info (info.action)}
                {@const shortcut = pendingShortcut(info.action)}
                <li class="shortcut-item">
                  <span class="shortcut-action">
                    {m.settings.globalShortcutActions[info.action]}
                  </span>
                  <span class="shortcut-keys">
                    {#if recordingAction === info.action}
                      <span class="shortcut-recording" role="status">
                        {m.settings.globalShortcutRecording}
                      </span>
                    {:else if shortcut === null}
                      <span class="shortcut-none">{m.settings.globalShortcutUnassigned}</span>
                    {:else}
                      {#each shortcutKeyNames(shortcut) as key, index (index)}
                        {#if index > 0}<span class="shortcut-plus">+</span>{/if}<kbd>{key}</kbd>
                      {/each}
                    {/if}
                  </span>
                  <button
                    type="button"
                    class="btn-secondary shortcut-button"
                    onclick={() => startRecording(info.action)}
                    disabled={recordingAction !== null}
                  >
                    {m.settings.globalShortcutChange}
                  </button>
                  {#if shortcut !== null}
                    <button
                      type="button"
                      class="btn-secondary shortcut-button"
                      onclick={() => setShortcut(info.action, null)}
                      disabled={recordingAction !== null}
                    >
                      {m.settings.globalShortcutClear}
                    </button>
                  {/if}
                  <!-- 修飾キーが1つだけの組み合わせ（ほかのアプリの操作を奪う。断らずに、知らせる） -->
                  {#if shortcut !== null && isRiskyShortcut(shortcut) && recordingAction !== info.action}
                    <span class="shortcut-warning" role="status">
                      {m.settings.globalShortcutRisky}
                    </span>
                  {/if}
                  <!-- 保存した設定がオンなのに登録されていない組み合わせ（ほかのアプリが使っている） -->
                  {#if isGlobalShortcutsSaved && pending.globalShortcuts && shortcut !== null && shortcut === savedShortcut(info.action) && !info.registered}
                    <span class="shortcut-warning" role="status">
                      {m.settings.globalShortcutUnavailable}
                    </span>
                  {/if}
                </li>
              {/each}
            </ul>
            {#if shortcutError}
              <p class="shortcut-warning mt-2" role="alert">{shortcutError}</p>
            {/if}
            {#if hasRiskyShortcut}
              <p class="setting-description">{m.settings.globalShortcutRiskyHint}</p>
            {/if}
          </div>
        </section>
      {:else if activeSection === 'playback'}
        <section class="settings-section">
          <h3 class="settings-title">{m.settings.sections.playback}</h3>
          <p class="setting-description section-note">{m.settings.soundPanelNote}</p>
          <div class="setting-item">
            <label class="setting-label" for="output-device">{m.settings.outputDevice}</label>
            <select id="output-device" class="setting-select" bind:value={pending.outputDeviceId}>
              <option value={null}>{m.settings.outputDeviceDefault}</option>
              {#if isSelectedDeviceMissing}
                <option value={pending.outputDeviceId}>
                  {m.settings.outputDeviceDisconnected}
                </option>
              {/if}
              {#each outputDevicesQuery.data ?? [] as device (device.id)}
                <option value={device.id}>{device.name}</option>
              {/each}
            </select>
            <p class="setting-description">
              {m.settings.outputDeviceHint}
            </p>
          </div>
        </section>
      {:else if activeSection === 'ai'}
        <section class="settings-section">
          <h3 class="settings-title">{m.settings.sections.ai}</h3>
          <p class="setting-description section-note">{m.settings.aiNote}</p>
          <!-- AIシャッフルの選び方は、ほかの設定と同じく「適用」で保存する -->
          <div class="setting-item">
            <label class="setting-label" for="ai-shuffle-mode">{m.settings.aiShuffleMode}</label>
            <select id="ai-shuffle-mode" class="setting-select" bind:value={pending.aiShuffleMode}>
              {#each aiShuffleModes as mode (mode)}
                <option value={mode}>{m.settings.aiShuffleModes[mode]}</option>
              {/each}
            </select>
            <p class="setting-description">{m.settings.aiShuffleModeHint}</p>
          </div>
        </section>
        <!-- 曲の解析の操作は、すぐに反映する（「適用」の対象外） -->
        <MusicAnalysisSettings />
      {:else}
        <section class="settings-section">
          <h3 class="settings-title">{m.settings.sections.appearance}</h3>

          <div class="setting-item">
            <label class="setting-label" for="theme">{m.settings.theme}</label>
            <select id="theme" class="setting-select" bind:value={pending.theme}>
              {#each themes as theme (theme)}
                <option value={theme}>{m.settings.themes[theme]}</option>
              {/each}
            </select>
            <p class="setting-description">
              {m.settings.themeHint}
            </p>
          </div>

          <div class="setting-item">
            <label class="setting-label" for="accent">{m.settings.accentColor}</label>
            <div class="setting-color-row">
              <input
                type="color"
                id="accent"
                class="setting-color"
                bind:value={pending.accentColor}
              />
              <button
                type="button"
                class="setting-reset"
                onclick={() => pending && (pending.accentColor = DEFAULT_ACCENT_COLOR)}
                disabled={pending.accentColor === DEFAULT_ACCENT_COLOR}
              >
                {m.settings.resetToDefault}
              </button>
            </div>
            <p class="setting-description">{m.settings.accentColorHint}</p>
          </div>
        </section>
      {/if}
    </div>

    <!-- フッター -->
    <footer class="settings-footer">
      <button class="btn-secondary" onclick={cancel} disabled={isApplying}>
        {hasChanges ? m.common.cancel : m.common.close}
      </button>
      <button
        class="btn-primary"
        onclick={applySettings}
        disabled={!hasChanges || saveMutation.isPending || isApplyingMusicFolder}
      >
        {saveMutation.isPending || isApplyingMusicFolder ? m.common.saving : m.common.apply}
      </button>
    </footer>
  </div>
</div>

{#if isConfirmingDiscard}
  <DiscardConfirm fullscreen onDiscard={closeWindow} onKeep={() => (isConfirmingDiscard = false)} />
{/if}

<style>
  @reference "../../app.css";

  /* ネットワーク上のライブラリフォルダがある時の、定期的な再スキャンの勧め */
  .setting-description.network-hint {
    @apply text-warning;
  }

  .settings-container {
    @apply flex h-full;
  }

  /* 幅・見出し・項目は、メインウィンドウの左サイドバー（`Sidebar`）と同じ値にする */
  .settings-sidebar {
    @apply w-64 shrink-0 bg-base-200 border-r border-border flex flex-col text-text-secondary;
  }

  .settings-header {
    @apply text-xl font-bold text-text-primary m-0 px-4 pt-3 pb-2;
  }

  .settings-nav {
    @apply list-none m-0 px-3 py-0 flex-1;
  }

  /* 見た目は共通の`nav-item-base`。ボタンのため、幅いっぱいにして左にそろえる */
  .settings-nav-item {
    @apply w-full text-left cursor-pointer;
  }

  /* グローバルホットキーの割り当ての一覧 */
  .shortcut-list {
    @apply list-none m-0 mt-2 p-0 flex flex-col gap-1.5;
  }

  .shortcut-item {
    @apply flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-text-secondary;
  }

  .shortcut-action {
    @apply w-32 shrink-0;
  }

  .shortcut-keys {
    @apply flex items-center gap-1;
  }

  .shortcut-keys kbd {
    @apply px-1.5 py-0.5 bg-base-400 border border-border rounded text-xs text-text-primary;
    font-family: inherit;
  }

  .shortcut-plus {
    @apply text-text-dimmed;
  }

  .shortcut-warning {
    @apply text-xs text-warning;
  }

  .shortcut-button {
    @apply px-2 py-0.5 text-xs;
  }

  .shortcut-none,
  .shortcut-recording {
    @apply text-xs text-text-muted;
  }

  .shortcut-recording {
    @apply text-primary;
  }

  .settings-main {
    @apply flex-1 flex flex-col overflow-hidden;
  }

  .settings-content {
    @apply flex-1 overflow-y-auto p-6;
  }

  .settings-section {
    @apply max-w-xl;
  }

  /* 区分の見出し（「一般」など）。メインウィンドウのサイドバーの見出しの共通クラス（`section-title`）とは別の名前にする */
  .settings-title {
    @apply text-xl font-semibold mb-6 m-0;
  }

  .subsection-title {
    @apply text-base font-semibold mt-8 mb-4;
  }

  .setting-item {
    @apply mb-6;
  }

  .setting-label {
    @apply block text-sm font-medium text-text-primary mb-2;
  }

  .setting-description {
    @apply text-xs text-text-muted mt-1 m-0;
  }

  /* 見出しの下の、まとまり全体についての説明 */
  .section-note {
    @apply -mt-4 mb-6;
  }

  .setting-select {
    @apply w-full max-w-xs py-2 px-3 bg-base-400 border border-border rounded-md
           text-sm text-text-primary cursor-pointer;
  }

  .setting-select:focus {
    @apply outline-none border-primary;
  }

  .setting-checkbox-label {
    @apply flex items-center text-sm font-medium text-text-primary cursor-pointer;
  }

  .setting-checkbox {
    @apply w-4 h-4 mr-2 accent-primary cursor-pointer;
  }

  .setting-color-row {
    @apply flex items-center gap-3;
  }

  .setting-color {
    @apply w-12 h-8 p-0 border border-border rounded cursor-pointer;
  }

  .setting-reset {
    @apply text-xs text-text-secondary bg-transparent border-none cursor-pointer underline p-0;
  }

  .setting-reset:disabled {
    @apply opacity-50 cursor-default no-underline;
  }

  .settings-footer {
    @apply flex justify-end gap-3 p-4 border-t border-border bg-base-200;
  }

  /* サイドバーに表示する項目（2列に並べる） */
  .sidebar-items {
    @apply border-none p-0 mx-0;
  }

  .sidebar-item-grid {
    @apply grid gap-x-6 gap-y-2 mt-2;
    grid-template-columns: repeat(2, minmax(0, max-content));
  }
</style>
