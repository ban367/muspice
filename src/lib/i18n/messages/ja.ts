/**
 * 日本語のメッセージ（メッセージの定義の正）
 *
 * 英語（`en.ts`）は同じ形（`Messages`型）にする。引数のある文言は関数にする。
 * 画面からは`#lib/i18n`の`m`を通して使う（例: `m.common.cancel`、`m.common.trackCount(3)`）。
 */
import type { TRANSLATABLE_ERRORS } from '#lib/bindings.js';
import type { AppError, BackupFolderProblem } from '#lib/types/models.js';

/** 英語の表示でも理由を出すエラーのキー（バックエンドの`error::reason`の文。ADR-151） */
export type ErrorReason = keyof typeof TRANSLATABLE_ERRORS;

export const ja = {
  common: {
    /** 範囲の区切り（「1990 〜 1999」） */
    rangeSeparator: '〜',
    /** CUEシートの曲の形式（形式の列・曲の情報。「FLAC（CUE）」） */
    cueFormat: (format: string) => `${format}（CUE）`,
    ok: 'OK',
    cancel: 'キャンセル',
    close: '閉じる',
    undo: '元に戻す',
    /** 入力した内容を破棄して閉じるかの確認（`DiscardConfirm`） */
    discardConfirm: '入力した内容を破棄して、閉じますか？',
    keepEditing: '編集に戻る',
    discardAndClose: '破棄して閉じる',
    delete: '削除',
    deleting: '削除中...',
    save: '保存',
    saving: '保存中...',
    apply: '適用',
    loading: '読み込み中...',
    /** 取得に失敗した時の見出し（下に、理由を出す） */
    loadFailed: '読み込めませんでした',
    errorOccurred: 'エラーが発生しました',
    unknownError: '不明なエラー',
    unknownArtist: '不明なアーティスト',
    unknownAlbum: '不明なアルバム',
    unknownGenre: 'ジャンル不明',
    unknownComposer: '作曲者不明',
    fileMissing: 'ファイルが見つかりません',
    more: 'その他',
    play: '再生',
    playAll: 'すべて再生',
    playNow: '次のキューに追加して再生',
    playNext: '次のキューに追加',
    addToQueue: 'キューの末尾に追加',
    replaceQueue: 'キューを置き換えて再生',
    albumArt: 'アルバムアート',
    trackCount: (count: number) => `${count}曲`,
    addToFavorites: 'お気に入りに追加',
    removeFromFavorites: 'お気に入りから外す',
    /** 曲数と合計時間（例: 12曲 · 45分） */
    trackCountAndDuration: (count: number, duration: string) => `${count}曲 · ${duration}`,
    /** 件数（インポート結果など） */
    itemCount: (count: number) => `${count}件`,
    /** ディスクの見出し（例: ディスク 1） */
    disc: (number: number) => `ディスク ${number}`
  },

  fields: {
    title: 'タイトル',
    artist: 'アーティスト',
    album: 'アルバム',
    genre: 'ジャンル',
    year: '年',
    duration: '時間',
    rating: '評価',
    playCount: '再生回数',
    albumArtist: 'アルバムアーティスト',
    composer: '作曲者',
    grouping: 'グループ',
    comment: 'コメント',
    lyrics: '歌詞',
    trackNumber: 'トラック番号',
    trackTotal: 'トラックの総数',
    discNumber: 'ディスク番号',
    discTotal: 'ディスクの総数',
    bpm: 'BPM',
    compilation: 'コンピレーション',
    favorite: 'お気に入り',
    skipCount: 'スキップ回数',
    lastPlayedAt: '最終再生日',
    createdAt: '追加日',
    format: '形式',
    bitrate: 'ビットレート',
    sampleRate: 'サンプルレート',
    fileSize: 'サイズ',
    filePath: '場所',
    bitDepth: 'ビット深度',
    channels: 'チャンネル',
    analyzedBpm: 'テンポ（解析）',
    analyzedKey: 'キー（解析）',
    titleSort: 'タイトルの読み',
    artistSort: 'アーティストの読み',
    albumArtistSort: 'アルバムアーティストの読み',
    albumSort: 'アルバムの読み',
    /** 編集画面の、年の入力欄（月日まで入れられる。ADR-185） */
    releaseDate: '年・発売日',
    originalDate: 'オリジナルの発売日',
    lyricist: '作詞者',
    conductor: '指揮者',
    remixer: 'リミキサー',
    label: 'レーベル',
    copyright: '著作権',
    work: '作品名',
    movement: '楽章名'
  },

  format: {
    /** 合計時間（例: 1時間5分、45分） */
    totalDuration: (hours: number, minutes: number) =>
      hours > 0 ? `${hours}時間${minutes}分` : `${minutes}分`
  },

  errors: {
    /**
     * エラーコードごとの汎用メッセージ
     *
     * NOT_FOUND / VALIDATION / BUSY / UNAVAILABLE はバックエンドのメッセージ（日本語）がユーザー向けの
     * 文言のため、日本語では含めずにそのまま表示する。
     */
    byCode: {
      DATABASE: 'データベースの操作中にエラーが発生しました。もう一度お試しください。',
      IO: 'ファイル操作中にエラーが発生しました。ファイルの状態を確認してください。',
      METADATA:
        'メタデータの処理中にエラーが発生しました。ファイルが破損している可能性があります。',
      PLAYBACK:
        'ファイルを再生できません。対応していない形式か、ファイルが破損している、または出力デバイスを使用できない可能性があります。'
    } as Partial<Record<AppError['code'], string>>,
    /**
     * 理由ごとのメッセージ（バックエンドの`TRANSLATABLE_ERRORS`のキー。ADR-151）
     *
     * 日本語では、バックエンドのメッセージをそのまま表示するため、含めない。英語では、利用者が
     * 画面で直せる理由のすべてに、英語の文を用意する（`toErrorMessage`が、コードごとの汎用メッセージより
     * 先に使う）。
     */
    byReason: {} as Partial<Record<ErrorReason, string>>,
    unknown: 'エラーが発生しました',
    /** エラーの通知（例: 曲の削除: ファイルが見つかりません） */
    withContext: (context: string, message: string) => `${context}: ${message}`,
    playbackFailed: '曲の再生に失敗しました',
    /** 画面を表示できなかった時の画面（ADR-089） */
    screen: {
      title: '画面を表示できませんでした',
      hint: 'もう一度試しても直らない場合は、アプリを起動し直してください。エラーの内容は、「ヘルプ」メニューの「ログのフォルダを開く」で開くログに残っています。',
      notFound: 'この画面は見つかりませんでした',
      retry: 'もう一度試す',
      reload: '読み込み直す',
      home: '曲の一覧へ戻る'
    }
  },

  /** 操作の名前（エラーの通知で「操作名: 理由」の形で使う） */
  operations: {
    fetchTracks: '曲の一覧の取得',
    searchTracks: '曲の検索',
    fetchFavorites: 'お気に入り一覧の取得',
    fetchMostPlayed: 'よく再生する曲の一覧の取得',
    fetchPlayHistory: '再生履歴の取得',
    fetchAlbums: 'アルバム一覧の取得',
    fetchArtists: 'アーティスト一覧の取得',
    fetchGenres: 'ジャンル一覧の取得',
    fetchComposers: '作曲者一覧の取得',
    setFavorite: 'お気に入りの変更',
    setRating: 'レーティングの設定',
    resetPlayCounts: '再生回数のリセット',
    deletePlayHistory: '再生履歴の削除',
    restorePlays: '再生の記録を戻す操作',
    deleteTracks: '曲の削除',
    deleteTracksAndFiles: '曲とファイルの削除',
    reloadLibrary: 'ライブラリの再読み込み',
    loudnessScan: '音量の解析',
    musicAnalysis: '曲の解析',
    convert: '形式の変換',
    showInFolder: 'ファイルの場所を開く',
    copyTracks: '曲のコピー',
    fetchPlaylists: 'プレイリスト一覧の取得',
    createPlaylist: 'プレイリストの作成',
    fetchSmartPlaylists: 'オートプレイリスト一覧の取得',
    createSmartPlaylist: 'オートプレイリストの作成',
    updateSmartPlaylist: 'オートプレイリストの変更',
    deleteSmartPlaylist: 'オートプレイリストの削除',
    saveSmartPlaylistAsPlaylist: 'プレイリストとしての保存',
    countSmartPlaylistTracks: '条件に合う曲数の取得',
    reshuffleSmartPlaylists: '曲の選び直し',
    addTrackToPlaylist: 'プレイリストへの曲の追加',
    removeTrackFromPlaylist: 'プレイリストからの曲の削除',
    restorePlaylistTracks: 'プレイリストへ曲を戻す操作',
    updatePlaylistInfo: 'プレイリストの情報の変更',
    movePlaylist: 'プレイリストの移動',
    fetchPlaylistFolders: 'フォルダの取得',
    createPlaylistFolder: 'フォルダの作成',
    renamePlaylistFolder: 'フォルダ名の変更',
    deletePlaylistFolder: 'フォルダの削除',
    reorderPlaylistTracks: '曲の並び替え',
    deletePlaylist: 'プレイリストの削除',
    importM3u: 'プレイリストの読み込み',
    importLibraryXml: 'ライブラリのXMLの取り込み',
    exportLibrary: 'ライブラリの書き出し',
    undoTagWrite: 'タグを元に戻す操作',
    exportM3u: 'プレイリストの書き出し',
    fetchAlbumArtInfo: 'アルバムアートの情報の取得',
    loadSettings: '設定の読み込み',
    loadOutputDevices: '出力デバイスの一覧の取得',
    loadGlobalShortcuts: 'グローバルホットキーの状態の取得',
    saveSettings: '設定の保存',
    openProjectPage: 'ページを開く',
    fetchLibraryFolders: 'ライブラリフォルダの取得',
    fetchRemovedTracks: '削除した曲の取得',
    pickAiShuffleTrack: 'AIシャッフルの選曲',
    fillAutoDj: 'Auto DJの選曲',
    restoreRemovedTracks: '削除した曲を戻す操作',
    rescanLibraryFolder: '再スキャン',
    rescanOutsideTracks: 'ライブラリフォルダの外の曲の確認',
    removeLibraryFolder: 'ライブラリフォルダの削除',
    planLibraryFolderRelocation: '新しい場所の確認',
    relocateLibraryFolder: 'ライブラリフォルダの場所の変更',
    exportLibraryBackup: 'バックアップの保存',
    planLibraryRestore: 'バックアップの確認',
    restoreLibraryBackup: 'バックアップからの復元',
    fetchBackupFolder: 'バックアップの追加の保存先の取得',
    chooseBackupFolder: 'バックアップの追加の保存先の選択',
    clearBackupFolder: 'バックアップの追加の保存先の解除',
    showBackupFolder: 'バックアップの追加の保存先の表示',
    removeMissingTracks: '見つからない曲の削除',
    locateTrackFile: 'ファイルの場所の指定',
    findMissingTracksInFolder: '見つからない曲の検索',
    addLibraryFolderExclusion: '読み込まないフォルダの追加',
    removeLibraryFolderExclusion: '読み込まないフォルダの削除',
    removeExcludedTracks: '読み込まないフォルダの曲の削除',
    fetchMusicFolder: '音楽フォルダの取得',
    setMusicFolder: '音楽フォルダの設定',
    pickMusicFolder: '音楽フォルダの選択',
    fetchDevices: 'デバイスの取得',
    registerDevice: 'デバイスの追加',
    updateDevice: 'デバイスの設定の変更',
    relinkDevice: '転送先の変更',
    removeDevice: 'デバイスの登録の解除',
    ejectDevice: 'デバイスの取り出し',
    cancelDeviceSync: '同期の中止'
  },

  /** 操作の結果の通知 */
  notices: {
    trackFileMissing: 'ファイルが見つからないため、再生できません',
    playlistCreated: 'プレイリストを作成しました',
    smartPlaylistCreated: 'オートプレイリストを作成しました',
    smartPlaylistUpdated: 'オートプレイリストを変更しました',
    smartPlaylistDeleted: 'オートプレイリストを削除しました',
    /** 追加先のプレイリストの名前を入れる（サイドバーへのドラッグで、隣のプレイリストに落とした時に気づける） */
    tracksAddedToPlaylist: (count: number, name: string) => `${count}曲を「${name}」に追加しました`,
    /** 選んだ曲から、ファイルを書き換える操作に対応していないCUEシートの曲を除いた */
    cueTracksSkipped: (count: number) =>
      `CUEシートの曲（${count}曲）は、対応していないため除きました`,
    tracksAlreadyInPlaylist: (name: string) => `すでに「${name}」に入っています`,
    playCountsReset: (count: number) => `${count}曲の再生回数をリセットしました`,
    playHistoryDeleted: (count: number) =>
      `再生履歴を${count}件削除し、その分の再生回数を減らしました`,
    playHistoryCleared: (count: number) => `再生履歴をすべて削除しました（${count}件）`,
    playsRestored: '再生の記録を元に戻しました',
    tracksRemovedFromPlaylist: (count: number) => `${count}曲をプレイリストから削除しました`,
    tracksRestoredToPlaylist: (count: number) => `${count}曲をプレイリストに戻しました`,
    playlistCreatedWithTracks: (name: string, count: number) =>
      `プレイリスト「${name}」を作成しました（${count}曲）`,
    playlistInfoUpdated: 'プレイリストの情報を変更しました',
    tracksReordered: '曲を並び替えました',
    playlistDeleted: 'プレイリストを削除しました',
    m3uImported: (name: string, count: number) =>
      `プレイリスト「${name}」を読み込みました（${count}曲）`,
    m3uImportedMany: (count: number) => `${count}件のプレイリストを読み込みました`,
    m3uExported: (fileName: string, count: number) =>
      `「${fileName}」に書き出しました（${count}曲）`,
    playlistsExported: (folder: string, count: number) =>
      `${count}件のプレイリストを「${folder}」に書き出しました`,
    noPlaylistsToExport: '書き出すプレイリストがありません（オートプレイリストは書き出しません）',
    tracksRemovedFromLibrary: (count: number) =>
      count === 1 ? '曲をライブラリから削除しました' : `${count}曲をライブラリから削除しました`,
    tracksAndFilesDeleted: (count: number) =>
      count === 1 ? '曲とファイルを削除しました' : `${count}曲とファイルを削除しました`,
    tracksDeletedAndFilesTrashed: (count: number) =>
      count === 1
        ? '曲を削除し、ファイルをゴミ箱へ移しました'
        : `${count}曲を削除し、ファイルをゴミ箱へ移しました`,
    tracksPartiallyDeleted: (deleted: number, failed: number) =>
      `${deleted}曲を削除しました（${failed}曲は削除に失敗）`,
    allTracksDeleteFailed: 'すべての曲の削除に失敗しました',
    /** 選んだ曲に、まとめて評価を付けた（評価を外した時も） */
    tracksRated: (count: number) => `${count}曲の評価を変更しました`,
    tracksPartiallyRated: (rated: number, failed: number) =>
      `${rated}曲の評価を変更しました（${failed}曲は変更に失敗）`,
    allTracksRatingFailed: '評価の変更に失敗しました',
    /** 選んだ曲のファイルと曲名をコピーした */
    tracksCopied: (count: number) => `${count}曲をコピーしました`,
    tracksPartiallyCopied: (copied: number, missing: number) =>
      `${copied}曲をコピーしました（見つからない${missing}曲は、曲名だけ）`,
    onlyTrackNamesCopied: 'ファイルが見つからないため、曲名だけをコピーしました'
  },

  validation: {
    tooLong: (field: string, maxLength: number, length: number) =>
      `${field}は${maxLength}文字以内で入力してください（現在: ${length}文字）`,
    numberOutOfRange: (field: string, min: number, max: number) =>
      `${field}は${min}から${max}の整数で指定してください`,
    dateInvalid: (field: string) =>
      `${field}は、1999・1999-05・1999-05-03のように、年・年月・年月日で指定してください`,
    playlistNameRequired: 'プレイリスト名を入力してください',
    playlistNameTooLong: 'プレイリスト名は100文字以内で入力してください',
    playlistNameInvalid: 'プレイリスト名に使用できない文字が含まれています',
    folderNameRequired: 'フォルダ名を入力してください',
    folderNameTooLong: 'フォルダ名は100文字以内で入力してください',
    descriptionTooLong: '説明は1000文字以内で入力してください',
    inputRequired: '入力してください'
  },

  dialog: {
    confirmTitle: '確認'
  },

  /** 曲の一覧（列を選ぶメニュー） */
  trackList: {
    /** 音楽フォルダの外にある曲の印（ADR-084） */
    outsideMusicFolder: '音楽フォルダの外にあります',
    columns: '表示する列',
    resetSort: '並び順を既定に戻す',
    resetColumns: '列と並び順を既定に戻す',
    /** 一覧の下の合計（ADR-114） */
    summary: (count: number, duration: string, size: string) =>
      `${count}曲 · ${duration} · ${size}`,
    selectionSummary: (count: number, duration: string, size: string) =>
      `${count}曲を選択中（${duration} · ${size}）`,
    /** 並べ替えている列の見出しの名前（スクリーンリーダー向け） */
    sortedColumn: (column: string, descending: boolean) =>
      `${column}（${descending ? '降順' : '昇順'}で並べ替え中）`
  },

  player: {
    noTrack: '曲を選択して再生',
    revealCurrentTrack: '再生中の曲を一覧で表示 (⌘L)',
    shuffleTitle: 'シャッフル (S)',
    shuffle: 'シャッフル',
    aiShuffleTitle: 'AIシャッフル（曲が始まるたびに、今の曲に合う曲を選んで次に足します）',
    aiShuffle: 'AIシャッフル',
    previousTitle: '前へ (⌘←)',
    previous: '前の曲',
    playTitle: '再生 (Space)',
    pauseTitle: '一時停止 (Space)',
    play: '再生',
    pause: '一時停止',
    nextTitle: '次へ (⌘→)',
    next: '次の曲',
    repeatTitle: (mode: string) => `リピート (R): ${mode}`,
    /** 読み上げの名前（3つのモードを巡るため、押下状態でなく名前でモードを伝える。ADR-126） */
    repeat: (mode: string) => `リピート: ${mode}`,
    repeatModes: { off: 'オフ', all: '全曲', one: '1曲' },
    seek: '再生位置',
    muteTitle: 'ミュート (M)',
    mute: 'ミュート',
    unmuteTitle: 'ミュートを解除 (M)',
    unmute: 'ミュートを解除',
    volume: '音量',
    volumeTitle: '音量 (⌘↑ / ⌘↓)',
    /** イヤホンなどが外れて、再生を一時停止した（ADR-179） */
    outputDeviceLost: '出力デバイスが外れたため、一時停止しました'
  },

  sidebar: {
    importFolder: '音楽をインポート',
    browse: 'ブラウズ',
    songs: '曲',
    albums: 'アルバム',
    artists: 'アーティスト',
    genres: 'ジャンル',
    expandGenres: 'ジャンルを展開',
    composers: '作曲者',
    library: 'ライブラリ',
    favorites: 'お気に入り',
    playHistory: '再生履歴',
    mostPlayed: 'よく再生する曲',
    duplicates: '重複した曲',
    missing: '見つからない曲',
    recentlyAdded: '最近追加した曲',
    folders: 'フォルダ',
    years: '年代',
    playlists: 'プレイリスト',
    newPlaylistTitle: '新規プレイリスト (⌘N)',
    smartPlaylists: 'オートプレイリスト',
    newSmartPlaylistTitle: '新規オートプレイリスト (⌥⌘N)',
    smartPlaylistMenu: '並び順',
    noSmartPlaylists: 'オートプレイリストがありません',
    playlistMenu: 'フォルダと並び順',
    newFolder: '新規フォルダ',
    folderName: 'フォルダ名',
    sortBy: '並び順',
    sortOptions: {
      name: '名前',
      createdAt: '作成日（新しい順）',
      manual: '手動（ドラッグで並べ替え）'
    },
    renameFolderTitle: 'フォルダ名を変更',
    newFolderName: '新しいフォルダ名',
    deleteFolder: 'フォルダを削除',
    confirmDeleteFolder: (name: string) =>
      `フォルダ「${name}」を削除しますか？\n中のプレイリストは削除されず、フォルダの外に出ます。`,
    emptyFolder: 'プレイリストなし',
    playlistCountInFolder: (count: number) => `${count}個のプレイリスト`,
    expandFolder: 'フォルダを開く',
    collapseFolder: 'フォルダを閉じる',
    noPlaylists: 'プレイリストがありません',
    newPlaylist: '新規プレイリスト',
    playlistName: 'プレイリスト名',
    create: '作成',
    openMenu: 'メニューを開く',
    devices: 'デバイス',
    addDevice: 'デバイスを追加',
    noDevices: 'デバイスがありません'
  },

  /** 右サイドバー（パネルの名前は、右端のアイコンのツールチップとパネルの見出しの両方に使う） */
  rightSidebar: {
    queueTitle: '再生キュー',
    openQueue: '再生キューを開く',
    /** リプレイゲイン・クロスフェード・イコライザ・クロスフィードなど、音の設定のパネル */
    soundTitle: 'サウンド',
    openSound: 'サウンドの設定を開く',
    albumInfoTitle: 'アルバム情報',
    openAlbumInfo: 'アルバム情報を開く',
    /** 一覧で選んだ曲のパネル */
    trackInfoTitle: '選択中の曲',
    openTrackInfo: '選択中の曲を開く',
    pin: 'サイドバーを固定',
    unpin: '固定解除',
    clear: 'クリア',
    clearQueue: '再生キューをクリア',
    clearConfirm: '再生キューをクリアしますか？再生中の曲も停止します。',
    /** 曲のカードの見出し */
    nowPlaying: '再生中',
    selectedTrack: '選択中の曲',
    /** 選択を外した後も残している曲 */
    lastSelectedTrack: '最後に選んだ曲',
    /** 曲のカードに出す曲がない時 */
    nothingPlaying: '再生していません',
    nothingSelected: '曲を選んでいません',
    queueTracks: (count: number) => `曲リスト (${count}曲)`,
    removeFromQueue: 'キューから削除',
    /** キューの行の、AIシャッフルが足した曲の印 */
    addedByAiShuffle: 'AIシャッフルで足した曲',
    /** キューの行の左端の目印（ドラッグで並べ替えられることを示す）のツールチップ */
    dragToReorder: 'ドラッグで並べ替え',
    saveAsPlaylist: 'プレイリストとして保存',
    saveAsPlaylistTitle: '再生キューをプレイリストとして保存',
    saveAsPlaylistDefaultName: (date: string) => `再生キュー ${date}`,
    save: '保存'
  },

  /** 右サイドバーのアルバム情報パネル（再生中の曲と、その曲のアルバム） */
  albumInfo: {
    album: 'アルバム',
    empty: '曲を再生すると、ここに曲のアルバムを表示します',
    noAlbum: 'この曲にはアルバムの情報がありません',
    notFound: '曲が見つかりません。ライブラリから削除されたか、タグが変わった可能性があります',
    /** ジャケット画像のカードと、アルバムの曲の間に出す、曲の情報 */
    trackDetails: '曲の情報',
    /** 曲の情報に出している曲（再生中の曲か、パネルの中で選んだ曲か） */
    playing: '再生中',
    selected: '選択中',
    trackNumber: (number: number) => `トラック ${number}`,
    playCount: (count: number) => `再生 ${count}回`,
    lastPlayed: (date: string) => `最終再生 ${date}`
  },

  /** 右サイドバーの選択中の曲のパネル（一覧で選んだ曲） */
  trackInfo: {
    empty: '曲を選ぶと、ここに曲の情報を表示します',
    /** メインビューで曲を選んだら、このパネルに切り替えるかのトグル */
    autoShow: '選択で切り替え',
    autoShowHint:
      'メインビューで曲を選んだら、このパネルに切り替えます（右サイドバーを開いている時）',
    /** 複数の曲を選んでいる時（最後に選んだ曲のほかに選んでいる曲の数。曲のカードの「選択中の曲」に添える） */
    othersSelected: (count: number) => `ほか${count}曲`,
    tags: 'タグ',
    file: 'ファイル',
    history: '再生の記録',
    /** 曲の情報の編集画面を開くボタン */
    edit: '曲の情報を編集',
    /** 編集のボタンが無効な理由（ツールチップ） */
    editUnavailableForCue: 'CUEシートの曲は、曲の情報を編集できません'
  },

  /** ミニプレーヤー（メインウィンドウの小さな表示） */
  miniPlayer: {
    title: 'ミニプレーヤー',
    enter: 'ミニプレーヤーに切り替える',
    enterTitle: 'ミニプレーヤーに切り替える (⇧⌘M)',
    exit: '通常の表示に戻す',
    exitTitle: '通常の表示に戻す (⇧⌘M)',
    alwaysOnTop: '常に手前に表示',
    switchFailed: 'ミニプレーヤーの切り替え'
  },

  /** Now Playingの画面（再生中の曲と歌詞） */
  nowPlaying: {
    title: 'Now Playing',
    open: 'Now Playingを開く（アルバムアートと歌詞）',
    close: 'Now Playingを閉じる (Esc)',
    upNext: '次に再生',
    lyrics: '歌詞',
    noLyrics: '歌詞がありません',
    noLyricsHint:
      '曲の編集画面で歌詞を入れるか、曲と同じ名前の .lrc ファイルを同じフォルダに置くと表示されます。',
    lyricsFailed: (message: string) => `歌詞を読み込めませんでした: ${message}`
  },

  /** 再生の補助（プレーヤーのメニュー） */
  playbackAids: {
    title: '再生速度・停止のタイミング・スリープタイマー・Auto DJ',
    speed: '再生速度',
    speedValue: (speed: number) => `${speed}倍`,
    speedSlider: '再生速度を細かく変える',
    speedReset: '1倍に戻す',
    speedHint: '音程は変わりません。アプリを起動し直すと、1倍に戻ります。',
    stopAfterCurrent: 'この曲が終わったら停止',
    sleepTimer: 'スリープタイマー',
    minutes: (minutes: number) => `${minutes}分`,
    remaining: (time: string) => `残り ${time}`,
    fadingOut: '音量を下げています...',
    waitForTrackEnd: '時間が来たら、曲の終わりまで再生する',
    cancelSleepTimer: 'タイマーを解除',
    autoDj: 'Auto DJ',
    autoDjHint: '再生キューの最後の曲になったら、曲を足して再生を続けます。',
    autoDjSource: '曲を選ぶ元',
    autoDjLibrary: 'ライブラリ全体',
    /** Auto DJの、曲を選ぶ元に曲がない */
    autoDjNoTracks: 'Auto DJ: 曲を選ぶ元に曲がないため、曲を足せません'
  },

  equalizer: {
    title: 'イコライザ',
    turnOff: 'イコライザをオフ',
    turnOn: 'イコライザをオン',
    custom: 'カスタム',
    preset: 'プリセット',
    builtIn: 'ビルトイン',
    /** ビルトインのプリセットの名前 */
    presets: {
      flat: 'フラット',
      bass_boost: 'ベースブースト',
      treble_boost: 'トレブルブースト',
      vocal: 'ボーカル',
      rock: 'ロック',
      pop: 'ポップ',
      jazz: 'ジャズ',
      classical: 'クラシック'
    },
    saved: '保存済み',
    savePreset: 'プリセットを保存',
    savePresetHint: 'プリセットを変更すると保存可能',
    reset: 'リセット',
    resetLabel: 'イコライザをリセット',
    presetName: 'プリセット名',
    deletePreset: 'プリセットを削除',
    confirmDeletePreset: (name: string) => `"${name}" を削除しますか？`,
    /** 全体の音量 */
    preamp: 'プリアンプ'
  },

  /** 右サイドバーのサウンドのパネル（イコライザは`equalizer`） */
  soundPanel: {
    replayGain: 'リプレイゲイン',
    turnOnReplayGain: 'リプレイゲインをオン',
    turnOffReplayGain: 'リプレイゲインをオフ',
    /** 補正に使うゲインの単位 */
    replayGainMode: 'モード',
    replayGainModes: { track: 'トラック', album: 'アルバム', auto: '自動' },
    preamp: 'プリアンプ',
    preampValue: (db: number) => `${db > 0 ? '+' : ''}${db} dB`,
    untaggedPreamp: 'タグのない曲',
    preventClipping: 'クリップ防止',
    /** 再生中の曲にかけている補正 */
    currentGain: '再生中の曲',
    gainValue: (db: number) => `${db > 0 ? '+' : ''}${db.toFixed(1)} dB`,
    /** 補正の量と、使ったゲイン */
    gainDetail: (value: string, source: string) => `${value}（${source}）`,
    gainSources: { track: 'トラック', album: 'アルバム', untagged: 'タグなし' },
    gainLimited: 'クリップ防止で抑えています',
    gapless: 'ギャップレス再生',
    turnOnGapless: 'ギャップレス再生をオン',
    turnOffGapless: 'ギャップレス再生をオフ',
    crossfade: 'クロスフェード',
    turnOnCrossfade: 'クロスフェードをオン',
    turnOffCrossfade: 'クロスフェードをオフ',
    crossfadeDuration: '時間',
    crossfadeSeconds: (seconds: number) => `${seconds}秒`,
    crossfadeSkipAlbumTracks: '同じアルバムの続きの曲では重ねない',
    crossfeed: 'クロスフィード',
    turnOnCrossfeed: 'クロスフィードをオン',
    turnOffCrossfeed: 'クロスフィードをオフ',
    crossfeedLevel: '強さ',
    crossfeedLevels: { weak: '弱', medium: '中', strong: '強' }
  },

  metadataEditor: {
    bulkEditTitle: (count: number) => `${count}曲をまとめて編集`,
    /** 保存した後に、知らせることがある時（画面を閉じずに出す） */
    savedWithWarnings: '保存しました。次のことを確かめてください',
    tagsSavedArtFailed: (reason: string) =>
      `タグは保存しましたが、アルバムアートを書き込めませんでした: ${reason}`,
    openFailed: '編集画面を開く',
    /** 開いた一覧の前後の曲へ移る（ADR-119） */
    previousTrack: '前の曲（⌘[）',
    nextTrack: '次の曲（⌘]）',
    position: (current: number, count: number) => `${current} / ${count}`,
    moveFailed: '前後の曲への移動',
    /** 「<」「>」を押したが、その先に編集できる曲がなかった */
    cannotMove: 'その先には、移れる曲がありません（残りは、編集できない曲です）',
    loadingTracks: '曲を読み込み中...',
    noTracks: '編集する曲が見つかりません。ライブラリから外された可能性があります',
    bulkHint:
      '空欄のフィールドは変更されません。変更したいフィールドのみ入力してください。タイトル（とその読み）・トラック番号・歌詞・楽章名は、1曲ずつ編集します。',
    bulkPartiallyFailed: (updated: number, failed: number) =>
      `${updated}曲を更新しました（${failed}曲はファイルに書き込めませんでした）`,
    bulkAllFailed: (reason: string) => `ファイルに書き込めませんでした: ${reason}`,
    unchanged: '変更しない',
    titlePlaceholder: 'タイトルを入力',
    artistPlaceholder: 'アーティストを入力',
    albumPlaceholder: 'アルバムを入力',
    genrePlaceholder: 'ジャンルを入力',
    multiValueHint:
      'アーティスト・ジャンル・作曲者は、「;」で区切ると複数の値になります（例: Rock; Pop）。',
    /** 「詳細」のタブの、複数の値の説明 */
    detailsMultiValueHint:
      '作詞者・指揮者・リミキサー・レーベルは、「;」で区切ると複数の値になります。',
    releaseDatePlaceholder: '例: 2023-04-05',
    originalDatePlaceholder: '例: 1987、1987-06-05',
    /** 「詳細」のタブの、作品名・楽章名の見出し */
    workHeading: '作品（クラシックなど）',
    writesToFile: '変更は音楽ファイルのタグに書き込まれます',
    /** タブ */
    tabs: {
      tags: 'タグ',
      details: '詳細',
      sort: '並び順',
      lyrics: '歌詞',
      albumArt: 'アルバムアート',
      file: 'ファイル情報'
    },
    /** 並び順に使う値（読み）の説明 */
    sortHint:
      '並び順に使う読み（ひらがな・カタカナなど）を入力します。空の項目は、表示用の名前で並べます。',
    /** 一括編集での、並び順の項目の見出し */
    sortHeading: '並び順（読み）',
    track: 'トラック',
    disc: 'ディスク',
    /** トラック番号・ディスク番号の、番号と総数の間の文字（例: 3 / 12） */
    of: '/',
    compilationHint: '（複数のアーティストの曲を集めたアルバム）',
    compilationOn: '印を付ける',
    compilationOff: '印を外す',
    lyricsPlaceholder: '歌詞を入力（ファイルに埋め込まれます）',
    loadingTags: 'ファイルのタグを読み込み中...',
    tagsUnavailable: (reason: string) => `ファイルのタグを読めないため、編集できません: ${reason}`,
    /** ファイル情報 */
    file: {
      fileName: 'ファイル名',
      location: '場所',
      format: '形式',
      bitrate: 'ビットレート',
      sampleRate: 'サンプルレート',
      bitDepth: 'ビット深度',
      channels: 'チャンネル数',
      duration: '長さ',
      size: 'サイズ',
      addedAt: '追加した日時',
      lastPlayedAt: '最後に再生した日時',
      playCount: '再生回数',
      skipCount: 'スキップ回数',
      never: '未再生',
      kbps: (value: number) => `${value} kbps`,
      hz: (value: number) => `${value.toLocaleString('ja-JP')} Hz`,
      bits: (value: number) => `${value} bit`,
      times: (count: number) => `${count}回`,
      missing: 'ファイルが見つかりません'
    }
  },

  convert: {
    title: (count: number) => `形式を変換（${count}曲）`,
    format: '変換先の形式',
    formats: {
      aac: 'AAC（.m4a）',
      alac: 'Apple Lossless（.m4a）',
      flac: 'FLAC',
      wav: 'WAV',
      aiff: 'AIFF'
    },
    bitrate: 'ビットレート',
    bitrateValue: (kbps: number) => `${kbps} kbps`,
    destination: '出力先',
    modes: { export: '別のフォルダへ書き出す', replace: '元のファイルを置き換える' },
    template: '書き出す場所の書式',
    addToLibrary: '書き出した曲を、ライブラリに加える',
    exportHint:
      '「変換する」を押すと、書き出すフォルダを選びます。ライブラリの曲と元のファイルは、変わりません。書式は、ファイルの整理と同じ書き方です。',
    replaceHint:
      '元のファイルと同じ場所に、変換したファイルを作って入れ替えます。曲はそのまま残り、お気に入り・再生回数・プレイリストは変わりません。元のファイルは、ゴミ箱へ移します。',
    warnings: {
      lossyToLossless: (count: number) =>
        `非可逆の形式の曲が${count}曲あります。可逆の形式に変換しても、音質は戻りません（ファイルが大きくなるだけです）`,
      lossyToLossy: (count: number) =>
        `非可逆の形式の曲が${count}曲あります。もう一度非可逆の形式にすると、音質が下がります`,
      losslessReplaced: (count: number) =>
        `可逆の形式の${count}曲を、非可逆の形式に置き換えます。元の音質には戻せません（元のファイルは、ゴミ箱に残ります）`
    },
    /** 計画の一覧 */
    conversions: '変換する曲',
    conversionCount: (count: number) => `${count}曲を変換します`,
    noConversions: '変換する曲はありません',
    blocked: '変換しない曲',
    columnSource: '元のファイル',
    columnOutput: '出力先',
    reasons: {
      missing: 'ファイルが見つかりません',
      targetExists: '出力先に、同じ名前のファイルがあります',
      sameTarget: '選んだ曲の中に、同じ出力先になる曲があります'
    },
    startExport: 'フォルダを選んで変換',
    startReplace: '変換して置き換える',
    converting: '変換しています...',
    progress: (current: number, total: number) => `${current} / ${total}曲`,
    cancel: '中止',
    cancelling: '中止しています...',
    continueInBackground: '閉じる（変換は続けます）',
    result: (converted: number, skipped: number, failed: number) =>
      `形式の変換が終わりました（変換: ${converted}曲、変換しない: ${skipped}曲、失敗: ${failed}曲）`,
    cancelledResult: (converted: number, skipped: number, failed: number) =>
      `形式の変換を中止しました（変換: ${converted}曲、変換しない: ${skipped}曲、失敗: ${failed}曲）`
  },

  /** 曲の解析（テンポ・キー。設定の「AI機能」） */
  musicAnalysis: {
    title: '曲の解析（テンポ・キー）',
    description:
      'このMacの中で曲のテンポ（BPM）とキーを解析し、AIシャッフルの「似た曲」に使います（ファイルは書き換えず、外部にも送りません）。解析はバックグラウンドで1曲ずつ進み、止めるまでに終わらなければ、次の起動で続きから再開します',
    unavailable:
      'このMacでは使えません（macOS 27以降が必要です）。AIシャッフルは、タグと再生回数で曲を選びます',
    analyzedCount: (analyzed: number, total: number) => `${analyzed} / ${total}曲を解析済み`,
    failedCount: (count: number) => `解析できなかった曲: ${count}曲`,
    running: '解析しています。アプリを使いながら待てます',
    stopping: '解析中の曲が終わったら中止します...',
    start: '解析を始める',
    stop: '解析を中止',
    delete: '解析データを削除',
    deleteConfirm:
      '曲の解析のデータを削除しますか？AIシャッフルの「似た曲」は、タグだけで選ぶようになります。'
  },

  loudnessScan: {
    title: '音量の解析',
    description:
      '音量の情報（ReplayGainのタグ）がない曲の音量を解析して、ファイルのタグへ書き込みます。右サイドバーのサウンドの「リプレイゲイン」で使われます。アルバムの音量は、ライブラリにあるそのアルバムの全曲から求めます。解析はバックグラウンドで進み、中断しても、次は残りの曲から続けられます',
    pending: (count: number) => `音量の情報がない曲: ${count}曲`,
    noPending: 'すべての曲に、音量の情報があります',
    startMissing: 'タグのない曲を解析',
    confirmMissing: (count: number) =>
      `${count}曲の音量を解析して、音楽ファイルのタグへ書き込みます。ファイルが書き換わります。続けますか？`,
    /** 上の確認の、実行するボタン */
    confirmMissingOk: '解析する',
    /** 選んだ曲の解析の画面 */
    dialogTitle: (count: number) => `音量を解析（${count}曲）`,
    dialogDescription:
      '選んだ曲の音量を解析し直して、ファイルのタグ（ReplayGain）へ書き込みます。アルバムの音量は、ライブラリにあるそのアルバムの全曲から求めて、全曲に書き込みます（アルバムのほかの曲も読みます）。',
    start: '解析する',
    alreadyRunning: 'ほかの解析を実行中です。終わってから、もう一度お試しください',
    continueInBackground: '閉じる（解析は続けます）',
    /** 進み具合 */
    preparing: '解析を始めています...',
    progress: (current: number, total: number) => `${current} / ${total}曲`,
    cancel: '中止',
    cancelling: '中止しています...',
    result: (written: number, unchanged: number, errors: number) =>
      `音量の解析が終わりました（書き込み: ${written}曲、変更なし: ${unchanged}曲、エラー: ${errors}曲）`,
    cancelledResult: (written: number, unchanged: number, errors: number) =>
      `音量の解析を中止しました（書き込み: ${written}曲、変更なし: ${unchanged}曲、エラー: ${errors}曲）`
  },

  fileOrganize: {
    title: (count: number) => `ファイルを整理（${count}曲）`,
    template: '書式',
    preset: '書式の例',
    templateHint:
      '使える項目: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc% %filename%。「/」で区切るとフォルダになり、「/」がなければ、今のフォルダのままファイル名だけを変えます。[ ] で囲んだ部分は、中の項目に値がない曲では省きます。',
    scopeHint:
      '曲のあるライブラリフォルダの中で移します。同じ名前の歌詞ファイル（.lrc）と、フォルダごと移る場合のフォルダの画像も一緒に移し、空になったフォルダは消します。',
    /** 移動先 */
    destination: '移動先',
    destinationLibrary: '曲のあるライブラリフォルダの中で整理する',
    destinationMusicFolder: '音楽フォルダへ集める',
    musicFolderMissing: (path: string) =>
      `音楽フォルダ（${path}）が見つかりません。外付けドライブが外れていないかを確かめてください`,
    musicFolderTemplate: '書式（音楽フォルダの書式）',
    musicFolderTemplateHint: '音楽フォルダの書式は、設定の「ライブラリ」で変えられます。',
    collectHint: (path: string) =>
      `どこにある曲も、音楽フォルダ（${path}）の書式どおりの場所へ移します。歌詞ファイル・フォルダの画像も一緒に移し、ライブラリフォルダの中の空になったフォルダは消します（ライブラリフォルダの登録は残ります）。`,
    copyAcrossDrives: (count: number, size: string, trash: boolean) =>
      `${count}曲（${size}）は別のドライブにあるため、コピーして確かめてから、元のファイルを${trash ? 'ゴミ箱へ移します' : '削除します'}。`,
    freeSpace: (size: string) => `空き容量: ${size}`,
    notEnoughSpace: (required: string, free: string) =>
      `音楽フォルダのドライブの空き容量が足りません（必要: ${required}、空き: ${free}）`,
    /** 計画の一覧 */
    moves: '移す曲',
    moveCount: (count: number) => `${count}曲を移します`,
    noMoves: '移す曲はありません',
    unchanged: (count: number) => `${count}曲は、すでに書式どおりの場所にあります`,
    blocked: '動かさない曲',
    blockedCount: (count: number) => `${count}曲`,
    more: (count: number) => `ほか${count}曲`,
    columnCurrent: '今の場所',
    columnNew: '整理後の場所',
    columnReason: '理由',
    reasons: {
      outsideLibrary: 'ライブラリフォルダの外にあります',
      missing: 'ファイルが見つかりません',
      targetExists: '移動先に、同じ名前のファイルがあります',
      targetRegistered:
        '移動先の場所を、ライブラリの見つからない曲が使っています（その曲を外すか、見つけてください）',
      sameTarget: '選んだ曲の中に、同じ移動先になる曲があります'
    },
    apply: '整理する',
    applyCollect: '音楽フォルダへ集める',
    applying: '整理しています...',
    progress: (current: number, total: number) => `整理しています... (${current}/${total})`,
    cancel: '中止',
    cancelling: '中止しています...',
    cancelled: (moved: number) => `整理を中止しました（${moved}曲は移しました）`,
    moved: (count: number) => `${count}曲のファイルを整理しました`,
    partiallyFailed: (moved: number, failed: number) =>
      `${moved}曲を整理しました（${failed}曲は移せませんでした）`,
    allFailed: (reason: string) => `ファイルを移せませんでした: ${reason}`,
    /** 一部を移せなかった・注意のある結果の画面 */
    resultTitle: 'ファイルの整理の結果'
  },
  tagTools: {
    title: (count: number) => `タグの一括ツール（${count}曲）`,
    tabs: {
      fileName: 'ファイル名から',
      renumber: '連番',
      replace: '検索と置換',
      history: '直近の書き込み'
    },
    /** ファイル名から */
    pattern: '書式',
    patternPreset: '書式の例',
    patternHint:
      '使える項目: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc%（読み飛ばす部分は %dummy%）。「/」で区切ると、上のフォルダの名前も使えます。',
    /** 連番 */
    renumberHint: '一覧の順に、トラック番号を振り直します。',
    startNumber: '最初の番号',
    setTotal: 'トラックの総数も書き込む',
    /** 検索と置換 */
    targetFields: '対象の項目',
    search: '検索する文字列',
    replaceWith: '置き換える文字列',
    matchCase: '大文字と小文字を区別する',
    useRegex: '正規表現',
    caseConversion: '大文字・小文字',
    caseOptions: {
      none: '変えない',
      upper: 'すべて大文字',
      lower: 'すべて小文字',
      title: '単語の先頭を大文字'
    },
    trim: '前後の空白を除く',
    /** 変更の一覧 */
    preview: '変更の一覧',
    summary: (tracks: number, fields: number) => `${tracks}曲・${fields}件の変更`,
    noChanges: '変更はありません',
    unmatched: (count: number) => `書式に合わない${count}曲は、変更しません`,
    moreChanges: (count: number) => `ほか${count}曲`,
    columnTrack: '曲',
    columnField: '項目',
    columnBefore: '前',
    columnAfter: '後',
    /** 値がない・取り除くことを表す */
    empty: '（なし）',
    unknown: '—',
    apply: '適用',
    applying: '書き込み中...',
    applied: (count: number) => `${count}曲のタグを書き換えました`,
    partiallyFailed: (updated: number, failed: number) =>
      `${updated}曲を書き換えました（${failed}曲はファイルに書き込めませんでした）`,
    allFailed: (reason: string) => `ファイルに書き込めませんでした: ${reason}`,
    /** 一部の曲に書き込めなかった結果の画面 */
    resultTitle: 'タグの書き込みの結果',
    errors: {
      emptyPattern: '書式を入力してください',
      noPlaceholder: '書式に、項目（%title% など）を入れてください',
      unknownPlaceholder: (name: string) => `使えない項目です: ${name}`,
      duplicatePlaceholder: (name: string) => `同じ項目は1回だけ使えます: ${name}`,
      adjacentPlaceholders: (name: string) =>
        `項目の間に、区切りの文字を入れてください: ${name} の前`,
      invalidRegex: '正規表現が正しくありません',
      numberOutOfRange: 'トラック番号は1から999の範囲にしてください',
      noFields: '対象の項目を選んでください',
      tooLong: '変更の後の値が長すぎます'
    }
  },

  /** タグの書き込みを、元に戻す（タグの一括ツールの「直近の書き込み」と、書き込んだ後の通知。ADR-178） */
  tagUndo: {
    hint: '直近の10回の、タグの書き込みを元に戻せます（1曲の編集・複数の曲の編集・一括ツール・デバイスのタグの反映）。書き込んだ後に値が変わった項目は、そのままにします。評価とアルバムアートの変更は、元に戻せません。',
    empty: 'タグの書き込みは、まだありません',
    kinds: {
      single: '1曲の編集',
      bulk: '複数の曲の編集',
      tools: 'タグの一括ツール',
      undo: '元に戻した操作',
      device: 'デバイスのタグの反映'
    },
    /** 書き込んだ曲（最初の曲のファイル名と、曲数） */
    tracks: (firstFileName: string, count: number) =>
      count > 1 ? `${firstFileName} ほか${count - 1}曲` : firstFileName,
    fields: (names: string[]) => names.join('、'),
    /** 「元に戻す」のボタンの、読み上げの名前 */
    undoWrite: (date: string) => `${date}の書き込みを元に戻す`,
    running: 'タグを元に戻しています...',
    restored: (count: number) => `${count}曲のタグを元に戻しました`,
    /** 戻せなかった曲・項目があった結果の画面 */
    resultTitle: 'タグを元に戻した結果',
    partiallyRestored: (count: number) =>
      `${count}曲のタグを元に戻しました。次の曲・項目は戻せませんでした（「直近の書き込み」に残るため、後からもう一度戻せます）。`,
    noneRestored:
      'タグを元に戻せませんでした（「直近の書き込み」に残るため、後からもう一度戻せます）。',
    reasons: {
      changed: (fields: string[]) =>
        `書き込んだ後に値が変わっているため、戻していません（${fields.join('、')}）`,
      notInLibrary: '曲がライブラリにありません',
      fileMissing: 'ファイルが見つかりません',
      writeFailed: (reason: string) => `ファイルを書き換えられませんでした: ${reason}`
    }
  },

  /** 編集画面の「アルバムアート」のタブ（画像は、保存した時にファイルへ書き込む。ADR-094） */
  albumArtEditor: {
    target: (count: number) => `${count}曲が対象`,
    /** 複数の曲を選んだ時の、表示している画像の説明 */
    previewOf: (title: string) => `表示しているのは「${title}」の画像です`,
    embedded: 'ファイルに埋め込まれた画像',
    folder: (fileName: string) => `フォルダの画像（${fileName}）`,
    none: '画像はありません',
    dimensions: (width: number, height: number) => `${width} × ${height}`,
    folderHint:
      'フォルダの画像は、埋め込みの画像がない曲に表示されます。画像を埋め込むと、そちらが優先されます。',
    choose: '画像を選ぶ...',
    remove: '埋め込みの画像を取り除く',
    undo: '変更を取り消す',
    /** 選んだ画像（まだ書き込んでいない） */
    picked: '新しい画像',
    willEmbed: (count: number) =>
      `保存すると、この画像を${count}曲のファイルへ埋め込みます（表示している画像を置き換えます）。`,
    willRemove: (count: number) =>
      `保存すると、${count}曲のファイルから埋め込みの画像をすべて取り除きます。元に戻せません。`,
    writesToFile: '画像（JPEG・PNG、10MBまで）は、縮小せずにそのまま音楽ファイルへ埋め込まれます。',
    missingExcluded: (count: number) => `ファイルが見つからない${count}曲は、対象になりません`,
    allMissing: 'ファイルが見つからないため、変更できません',
    partiallyFailed: (failed: number) =>
      `アルバムアートは、${failed}曲のファイルに書き込めませんでした`,
    allFailed: (reason: string) => `アルバムアートを書き込めませんでした: ${reason}`
  },

  /** ライブラリの再読み込み（メニューバーの「ライブラリの再読み込み...」。ADR-128） */
  libraryReload: {
    confirm: 'ライブラリを再読み込みしますか？\nすべての曲の情報を、ファイルから読み込み直します。',
    run: '再読み込み',
    running: 'ライブラリを再読み込みしています...',
    /** 終わった時の通知（見つからない曲・読み込めなかった曲がある時だけ、その数を添える） */
    done: (missing: number, failed: number) => {
      const details = [
        missing > 0 ? `見つからない曲: ${missing}曲` : null,
        failed > 0 ? `読み込めなかった曲: ${failed}曲` : null
      ].filter((detail) => detail !== null);
      return details.length === 0
        ? 'ライブラリを再読み込みしました'
        : `ライブラリを再読み込みしました（${details.join('、')}）`;
    }
  },

  /** ライブラリの書き出し（iTunes形式のXML・CSV。ADR-121） */
  libraryExport: {
    title: 'ライブラリの書き出し',
    description:
      'iTunes形式のライブラリのXMLは、曲・評価・再生回数・プレイリスト（オートプレイリストは、今の条件に合う曲）を、DJソフト（rekordbox・Serato・Traktorなど）やほかの管理ソフトで読める形で書き出します。CSVは、曲の一覧を表計算ソフトで開ける形で書き出します',
    xml: 'XMLで書き出す...',
    csv: 'CSVで書き出す...',
    exporting: '書き出し中...',
    exported: (path: string) => `書き出しました: ${path}`
  },

  libraryXmlImport: {
    title: 'ほかのプレーヤーからの取り込み',
    description:
      'MusicBee・iTunes / ミュージックが書き出すライブラリのXML（iTunes形式）から、ファイルのタグには入っていない再生回数・最後に再生した日時・追加した日時・お気に入りを取り込みます。曲は、ファイル名とその上のフォルダの名前で対応を付けるため、先に曲をライブラリへ取り込んでおいてください',
    rules:
      '再生回数・スキップ回数は多い方、最後に再生した日時は新しい方、追加した日時は古い方にします（何度取り込んでも、増え続けません。リセットした再生回数は、XMLの回数に戻ります）',
    musicBeeHint:
      'MusicBeeでは、設定の「ライブラリ」にある、ライブラリをiTunes形式のXMLで書き出す項目を有効にすると、ライブラリのファイルと同じフォルダにXMLが作られます',
    includePlaylists: 'プレイリストも取り込む（同じ名前があれば、番号を付けた名前で作ります）',
    choose: 'XMLを選んで取り込む...',
    importing: '取り込み中...',
    result: (updated: number, matched: number, total: number) =>
      `取り込み完了: ${total}曲のうち${matched}曲がライブラリの曲と対応し、${updated}曲の値を更新しました`,
    playlists: (created: number, skipped: number) =>
      skipped > 0
        ? `プレイリスト: ${created}件を作成（曲が入らない${skipped}件は作成していません）`
        : `プレイリスト: ${created}件を作成`,
    unmatched: (count: number) => `ライブラリの曲と対応が付かなかった曲: ${count}曲`,
    unmatchedMore: (count: number) => `ほか${count}曲`
  },

  contextMenu: {
    selectedCount: (count: number) => `${count}曲を選択中`,
    /** 無効にした項目（編集・整理・変換・音量の解析）の理由（選んだ曲が、すべてCUEシートの曲） */
    cueTracksUnsupported: 'CUEシートの曲では使えません',
    editMetadata: '曲の情報を編集...',
    tagTools: 'タグの一括ツール...',
    fileOrganize: 'ファイルを整理...',
    loudnessScan: '音量を解析...',
    convert: '形式を変換...',
    /** 曲のファイルと曲名を、ペーストボードへコピーする */
    copy: 'コピー',
    showInFolder: 'ファイルの場所を開く',
    locateFile: 'ファイルの場所を指定...',
    /** 見つからないCUEシートの曲は、1つのファイルに結び付けられない */
    locateUnavailableForCue:
      'CUEシートの曲は、ファイルの場所を指定できません。「見つからない曲」の「フォルダから探す...」で結び付け直してください',
    goToAlbum: 'アルバムへ移動',
    goToArtist: 'アーティストへ移動',
    goToComposer: '作曲者へ移動',
    /** 「評価」のサブメニューの、評価を外す項目 */
    noRating: 'なし',
    /** 再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す */
    resetPlayCounts: '再生回数をリセット',
    /** 評価を付けられなかった曲がある結果の画面 */
    ratingResultTitle: '評価の結果',
    deleteEllipsis: '削除...',
    addToPlaylist: 'プレイリストに追加',
    noPlaylists: 'プレイリストがありません',
    rename: '名前を変更',
    renameConfirm: '変更',
    moveToFolder: 'フォルダへ移動',
    noFolder: 'フォルダの外'
  },

  /** ライブラリから削除した曲（設定の「ライブラリ」） */
  removedTracks: {
    title: 'ライブラリから削除した曲',
    summary: (count: number) =>
      `ライブラリから削除した曲が${count}曲あります（ファイルは残っています）。再スキャン・フォルダのインポートでは、読み込み直しません。`,
    show: '一覧...',
    hint: 'ファイルを残して、ライブラリから削除した曲です。再スキャン・フォルダのインポートでは、読み込み直しません。',
    restoreHint:
      '「戻す」を押すと、新しい曲としてライブラリへ登録します（再生回数・お気に入り・プレイリストへの登録は戻りません）。ファイルを選んでインポートしても戻せます。',
    empty: 'ライブラリから削除した曲はありません',
    restore: '戻す',
    restoreAll: 'すべて戻す',
    restored: (count: number) => `${count}曲をライブラリへ戻しました。`,
    restoreMissing: (count: number) =>
      `${count}曲はファイルが見つからなかったため、一覧から外しました。`,
    restoreErrors: (count: number) => `${count}曲はファイルを読み込めませんでした。`
  },

  /** 一部が失敗した処理の結果（整理・タグの一括ツール・曲とファイルの削除・評価・「このアプリで開く」） */
  operationFailures: {
    listLabel: (count: number) => `できなかった曲と理由（${count}件）`
  },

  deleteDialog: {
    title: '曲の削除',
    /** ファイルを消せなかった曲がある結果の画面 */
    resultTitle: '削除の結果',
    /** 確認文（太字にする曲名・曲数の前後） */
    confirm: { before: '「', after: '」を削除しますか？' },
    confirmMany: { before: '', after: 'を削除しますか？' },
    fromLibrary: 'ライブラリから削除',
    fromLibraryHint:
      'ファイルはそのまま残ります。再スキャンしても読み込み直しません（設定の「ライブラリ」から戻せます）',
    /** CUEシートの曲だけを選んだ時（ファイルも消す方法は出さない） */
    cueOnly:
      'CUEシートの曲は、ファイル（CUEシートと音声ファイル）を消さずに、ライブラリから削除します。',
    /** CUEシートの曲が混ざっている時 */
    cueMixed: (count: number) =>
      `CUEシートの曲（${count}曲）は、ファイルも消す方法を選んでも、ファイル（CUEシートと音声ファイル）を消さずに、ライブラリから削除します。`,
    withFiles: 'ファイルも完全に削除',
    withFilesHint: 'この操作は取り消せません',
    /** ファイルをゴミ箱へ移せる環境（macOS）での、ファイルも削除する方法 */
    moveFilesToTrash: 'ファイルもゴミ箱へ移す',
    moveFilesToTrashHint: 'ゴミ箱から戻せます（再生回数・プレイリストは戻りません）'
  },

  importDialog: {
    title: '音楽をインポート',
    importFailed: (message: string) => `インポートに失敗しました: ${message}`,
    duplicates: '重複ファイルの処理',
    skip: 'スキップ（既存ファイルを保持）',
    replace: '置き換え（新しいファイルで上書き）',
    importing: (current: number, total: number) => `インポート中... (${current}/${total})`,
    copying: (current: number, total: number) => `音楽フォルダへコピー中... (${current}/${total})`,
    scanning: 'スキャン中...',
    completed: 'インポート完了',
    /** インポートの中止（次の曲の前で止める） */
    cancel: '中止',
    cancelling: '中止しています...',
    continueInBackground: 'バックグラウンドで続ける',
    cancelledTitle: 'インポートを中止しました',
    cancelledHint:
      'ここまでに取り込んだ曲は、ライブラリに残ります。もう一度インポートすると、続きから取り込みます。',
    /** ダイアログを閉じている間に終わった時の通知 */
    backgroundDone: (count: number) => `インポートが終わりました（${count}曲を取り込みました）`,
    backgroundCancelled: (count: number) =>
      `インポートを中止しました（${count}曲は取り込みました）`,
    alreadyImporting:
      'インポートの実行中です。終わってから（または中止してから）、もう一度インポートしてください',
    imported: 'インポート成功:',
    skipped: 'スキップ:',
    relinked: '移動したファイルの引き継ぎ:',
    /** フォルダの中にあったが、ライブラリから削除した曲のため、取り込まなかった数 */
    removedSkipped: 'ライブラリから削除した曲（取り込まない）:',
    copied: '音楽フォルダへのコピー:',
    errors: 'エラー:',
    errorDetails: 'エラー詳細:',
    notCopied: (count: number) => `コピーしなかった曲（${count}曲。取り込んでいません）:`,
    notCopiedReasons: {
      targetExists: 'コピー先に同じ名前のファイルがあります',
      targetRegistered:
        'コピー先の場所を、ライブラリの見つからない曲が使っています（その曲を外すか、見つけてください）',
      sameTarget: '同じコピー先になる曲がほかにあります'
    },
    selectFolder: 'フォルダを選んでインポート...',
    selectFiles: 'ファイルを選んでインポート...',
    sourceHint:
      'フォルダを選んだ場合は、中の曲をすべて登録し、フォルダをライブラリフォルダとして記録します。ファイルを選んだ場合は、その曲だけを登録します（ファイルのあるフォルダは、自動の再スキャンの対象になりません）。',
    copyHint: (path: string) =>
      `取り込む曲は、音楽フォルダ（${path}）へ書式どおりにコピーしてから登録します（元のファイルは残します）。フォルダを選んだ場合は、コピーするか、今の場所のまま参照するかを選べます。`,
    /** フォルダの取り込み方を選ぶ */
    chooseMode: 'フォルダの取り込み方を選んでください',
    pendingSummary: (count: number, size: string) => `${count}曲（${size}）`,
    reference: '今の場所のまま参照する',
    referenceHint:
      'フォルダをライブラリフォルダとして登録し、曲は今の場所から読みます。ファイルはコピーしません。',
    /** 転送先デバイスのフォルダと重なるため、参照では取り込めない */
    referenceBlocked: (device: string) =>
      `転送先デバイス「${device}」のフォルダと重なるため、今の場所のままでは取り込めません（同期が、曲のファイルを消したり動かしたりするため）。音楽フォルダへコピーして取り込んでください。`,
    copy: '音楽フォルダへコピーする',
    copyModeHint: (path: string, count: number, size: string) =>
      `${count}曲（${size}）を音楽フォルダ（${path}）へ書式どおりにコピーします。元のファイルは残します。`,
    alreadyInLibrary: (count: number) =>
      `${count}曲はすでにライブラリにあるため、コピーせずにそのまま使います。`,
    freeSpace: (size: string) => `空き容量: ${size}`,
    musicFolderMissing: (path: string) =>
      `音楽フォルダ（${path}）が見つかりません。外付けドライブが外れていないかを確かめてください`,
    notEnoughSpace: (required: string, free: string) =>
      `音楽フォルダのドライブの空き容量が足りません（必要: ${required}、空き: ${free}）`,
    dropHere: 'ここにドロップしてインポート'
  },

  openedFiles: {
    context: '開いたファイルの再生',
    failed: (error: string) => `ファイルを開けませんでした: ${error}`,
    /** 開けないファイルが2件以上あった結果の画面 */
    resultTitle: '開いたファイルの結果',
    allFailed: '開いたファイルを、どれも再生できませんでした',
    partiallyOpened: (opened: number, failed: number) =>
      `${opened}曲を開きました（${failed}件は開けませんでした）`
  },

  /** 起動の途中で起きた問題の知らせ（ADR-088） */
  startup: {
    context: '起動時の知らせ',
    title: 'ライブラリのデータ',
    databaseQuarantined: (path: string, hasBackups: boolean) =>
      `ライブラリのデータを開けなかったため、空のライブラリで起動しました。\n\n開けなかったデータは、次の場所に残してあります。\n${path}\n\n${
        hasBackups
          ? '設定の「バックアップ」の「バックアップから復元...」で、自動のバックアップを選ぶと、以前のライブラリに戻せます。'
          : '復元できるバックアップは見つかりませんでした。音楽フォルダを設定し直すと、曲を読み込み直せます（再生回数・プレイリストなど、このアプリにだけあった情報は戻りません）。'
      }`,
    restoreFailed: (detail: string) =>
      `バックアップからの復元に失敗しました。ライブラリは、復元する前のままです。\n次の起動で、もう一度復元を試します。\n\n詳細: ${detail}`,
    /** 起動時に、グローバルホットキーを登録できなかった時の知らせ（操作の名前を「・」でつなぐ） */
    globalShortcutsUnavailable: (actions: string) =>
      `グローバルホットキーを登録できませんでした（${actions}）。ほかのアプリが使っています。設定の「一般」で、別のキーに変えられます`
  },

  /** キーボードショートカットの一覧（「ヘルプ」メニューから開く。ADR-184） */
  shortcuts: {
    title: 'キーボードショートカット',
    note: '再生のキーは、文字の入力中は使えません',
    groups: {
      playback: '再生',
      navigation: '移動と検索',
      list: '曲の一覧',
      editing: 'プレイリストと編集',
      window: 'ウィンドウ'
    },
    items: {
      toggle: '再生 / 一時停止',
      previous: '前の曲',
      next: '次の曲',
      volumeUp: '音量を上げる',
      volumeDown: '音量を下げる',
      toggleMute: 'ミュートの切り替え',
      toggleShuffle: 'シャッフルの切り替え',
      toggleRepeat: 'リピートの切り替え',
      find: '検索欄へ移る',
      revealCurrentTrack: '再生中の曲を一覧で表示',
      closeNowPlaying: 'Now Playingを閉じる',
      expandTree: 'フォルダ・年代の一覧の項目を開く / 閉じる',
      moveSelection: '選ぶ曲を移す（←→はグリッド表示など）',
      moveToEnds: '最初 / 最後の曲へ移る',
      extendSelection: '選ぶ範囲を広げる',
      selectAll: 'すべて選ぶ',
      copyTracks: '選んだ曲をコピーする（ファイルと曲名）',
      activate: '選んだ曲を再生する / 項目を開く',
      removeFromList: 'プレイリスト・再生キュー・再生履歴から外す',
      showInFinder: 'ファイルの場所を開く',
      rate: '評価を付ける（0は評価なし、1〜5は星の数）',
      newPlaylist: '新規プレイリスト',
      newSmartPlaylist: '新規オートプレイリスト',
      importFolder: 'フォルダをインポート',
      importFiles: 'ファイルをインポート',
      editTrackInfo: '曲の情報を編集',
      editAdjacentTrack: '編集画面で、前 / 次の曲へ移る',
      toggleSidebar: 'サイドバーを表示 / 隠す',
      toggleMiniPlayer: 'ミニプレーヤーの切り替え',
      toggleFullscreen: 'フルスクリーンの切り替え',
      settings: '設定を開く',
      showShortcuts: 'キーボードショートカットの一覧'
    },
    /** 「または」の意味で、組み合わせの間に置く */
    or: '/',
    /** 続きのキー（⌥⌘0〜⌥⌘5）の間に置く */
    rangeTo: '〜',
    globalGroup: 'ほかのアプリを使っている間（グローバルホットキー）',
    globalDisabled: '使っていません。設定の「一般」でオンにできます',
    globalNone: 'キーを割り当てていません。設定の「一般」で割り当てられます'
  },

  about: {
    title: 'Muspice について',
    version: (version: string) => `バージョン ${version}`,
    tagline: 'モダンな音楽プレイヤー',
    builtWith: 'Tauri + Svelte で作っています'
  },

  /** 依存ライブラリのライセンスの一覧（ADR-091） */
  licenses: {
    open: 'オープンソースのライセンス',
    title: 'オープンソースのライセンス',
    intro:
      'Muspice（MITライセンス）は、次のオープンソースのソフトウェアを組み込んでいます。名前を押すと、ライセンスの文を表示します。',
    count: (count: number) => `${count}件`,
    unavailable:
      'ライセンスの一覧は、ビルドしたアプリに入ります（開発中の画面には、一覧がありません）。',
    rustMissing: 'この一覧には、Rustのライブラリが入っていません（フロントエンドだけのビルド）。'
  },

  library: {
    /** グリッドの下に出す、選んだ項目の中身の領域（境目の名前と、閉じるボタン） */
    detailResize: '中身の領域の高さ',
    closeDetail: '中身の領域を閉じる',
    songs: '曲',
    albums: 'アルバム',
    artists: 'アーティスト',
    genres: 'ジャンル',
    composers: '作曲者',
    songCount: (count: number) => `${count}曲`,
    albumCount: (count: number) => `${count}枚`,
    artistCount: (count: number) => `${count}人`,
    genreCount: (count: number) => `${count}種類`,
    composerCount: (count: number) => `${count}人`,
    albumSummary: (count: number) => `${count}枚のアルバム`,
    artistSummary: (count: number) => `${count}人のアーティスト`,
    genreSummary: (count: number) => `${count}種類のジャンル`,
    composerSummary: (count: number) => `${count}人の作曲者`,
    searchSongs: '曲を検索...',
    /** プレイリスト・お気に入りなど、一覧の中だけを探す検索欄 */
    searchInList: '一覧の中を検索...',
    /** ビュー（最近追加した曲・フォルダ別・年代別） */
    recentlyAdded: '最近追加した曲',
    selectFolder: 'フォルダを選んでください',
    selectYear: '年代か年を選んでください',
    decade: (decade: number) => `${decade}年代`,
    unknownYear: '年不明',
    /** カラムブラウザ（ジャンル / 作曲者 / アーティスト / アルバムでの絞り込み） */
    columnBrowser: 'カラムブラウザ',
    /** カラムブラウザの列の見出しの説明（右クリックで、列を選ぶメニューを開く） */
    browserColumnsHint: '右クリックで、表示する列を選べます',
    browserAll: (count: number) => `すべて（${count}）`,
    filters: {
      button: 'フィルタ',
      anyRating: 'すべて',
      /** `stars`は、星の文字（`★★★½`） */
      ratingAtLeast: (stars: string) => `${stars} 以上`,
      yearFrom: '開始',
      yearTo: '終了',
      favoritesOnly: 'お気に入りのみ',
      outsideMusicFolderOnly: '音楽フォルダの外の曲のみ',
      clear: 'クリア'
    },
    /** 絞り込み（検索・フィルタ・カラムブラウザ）に合う曲がない時 */
    noMatches: '条件に合う曲がありません',
    noMatchesHint: '検索・フィルタ・カラムブラウザの条件を変えてください',
    /** カラムブラウザのない画面（プレイリスト・お気に入りなど） */
    noMatchesInListHint: '検索かフィルタの条件を変えてください',
    clearFilters: '絞り込みを解除',
    filteredCount: (count: number, total: number) => `${count} / ${total}曲`,
    /** アルバムの並び順のボタンとメニュー（アルバムの画面・アーティストの詳細） */
    albumSort: {
      title: 'アルバムの並び順',
      name: '名前',
      ascending: '昇順',
      descending: '降順',
      /** ボタンの名前（今の並び順） */
      current: (field: string, descending: boolean) =>
        `アルバムの並び順: ${field}（${descending ? '降順' : '昇順'}）`
    },
    searchAlbums: 'アルバムを検索...',
    searchArtists: 'アーティストを検索...',
    searchGenres: 'ジャンルを検索...',
    searchComposers: '作曲者を検索...',
    search: '検索...',
    clearSearch: '検索をクリア',
    selectAlbumArtist: 'アルバムアーティストを選択してください',
    selectArtist: 'アーティストを選択してください',
    listView: 'リスト表示',
    gridView: 'グリッド表示',
    loadingItems: (item: string) => `${item}を読み込み中...`,
    loadItemsFailed: (item: string) => `${item}の読み込みに失敗しました`,
    noMatch: (query: string, item: string) => `「${query}」に一致する${item}が見つかりません`,
    emptyLibrary: '音楽ライブラリが空です',
    emptyLibraryHint: 'フォルダをインポートして音楽を追加してください',
    noAlbums: 'アルバムがありません',
    noAlbumsHint: '音楽をインポートしてアルバムを追加してください',
    noArtists: 'アーティストがいません',
    noArtistsHint: '音楽をインポートしてアーティストを追加してください',
    noGenres: 'ジャンルがありません',
    noGenresHint: '音楽をインポートしてジャンルを追加してください',
    noComposers: '作曲者の入った曲がありません',
    noComposersHint: '曲の情報の編集で、作曲者を入れられます',
    playAlbum: 'アルバムを再生',
    playArtist: 'アーティストを再生',
    playGenre: 'ジャンルを再生',
    playComposer: '作曲者の曲を再生',
    albumsAndTracks: (albums: number, tracks: number) => `${albums}アルバム · ${tracks}曲`,
    stars: (count: number) => `${count}つ星`,
    genreList: 'ジャンル一覧',
    noTracksInGenre: 'このジャンルに曲がありません',
    noTracksInGenreHint: '他のジャンルを選択してください',
    composerList: '作曲者一覧',
    noTracksByComposer: 'この作曲者の曲がありません',
    noTracksByComposerHint: '他の作曲者を選択してください',
    noMostPlayed: 'よく再生する曲がありません',
    noMostPlayedHint: '曲の半分か4分を聴くと、1回と数えます',
    duplicates: '重複した曲',
    duplicatesDescription: 'タイトルとアーティストが同じで、長さがほぼ同じ曲です',
    duplicatesSummary: (groups: number, tracks: number) => `${groups}組・${tracks}曲`,
    noDuplicates: '重複した曲はありません',
    noDuplicatesHint:
      'タイトルとアーティストが同じで、長さがほぼ同じ曲があると、ここに表示されます',
    /** 見つからない曲の画面（ADR-117） */
    missing: '見つからない曲',
    missingDescription:
      'ファイルが見つからない曲です。右クリックの「ファイルの場所を指定...」か「フォルダから探す...」で、結び付け直せます（お気に入り・再生回数・プレイリストを保ちます）',
    missingCount: (count: number) => `${count}曲`,
    noMissing: '見つからない曲はありません',
    noMissingHint: '再スキャンでファイルが見つからなくなった曲が、ここに表示されます',
    findInFolder: 'フォルダから探す...',
    findingInFolder: '探しています...',
    removeMissing: 'ライブラリから外す...',
    removeMissingConfirm: (count: number) =>
      `ファイルが見つからない${count}曲を、ライブラリから外しますか？プレイリストからも消え、お気に入り・再生回数も失われます。`,
    removeMissingOk: '外す',
    foundInFolder: (relinked: number, remaining: number) =>
      remaining > 0
        ? `${relinked}曲を結び付けました（見つからない曲は、あと${remaining}曲です）`
        : `${relinked}曲を結び付けました`,
    notFoundInFolder: 'このフォルダには、見つからない曲のファイルがありませんでした',
    locatedFile: 'ファイルの場所を変えました',
    noFavorites: 'お気に入りの曲がありません',
    noFavoritesHint: '曲のハートを押すと、ここに表示されます',
    playHistory: '再生履歴',
    noPlayHistory: '再生履歴がありません',
    noPlayHistoryHint: '曲の半分か4分を聴くと、ここに記録されます',
    /** 再生履歴の日付の見出し */
    today: '今日',
    yesterday: '昨日',
    /** 再生履歴の、再生した時刻の列 */
    playedAt: '時刻',
    /** 選んだ再生履歴を消す（右クリックのメニュー） */
    deleteFromPlayHistory: '再生履歴から削除',
    clearPlayHistory: '履歴をすべて削除...',
    clearPlayHistoryConfirm: (count: number) =>
      `再生履歴を${count}件すべて削除しますか？ 元に戻せません。再生回数と、最後に再生した日時は変わりません。`
  },

  playlists: {
    title: 'プレイリスト',
    empty: 'プレイリストがありません',
    emptyHint: 'サイドバーの「+」ボタンから新しいプレイリストを作成できます',
    confirmDelete: (name: string) =>
      `プレイリスト「${name}」を削除しますか？\nこの操作は取り消せません。`,
    notFound: 'プレイリストが見つかりません',
    notFoundHint: '選択されたプレイリストは存在しないか、削除された可能性があります',
    backToList: 'プレイリスト一覧に戻る',
    deletePlaylist: 'プレイリストを削除',
    noTracks: 'このプレイリストにはまだ曲がありません',
    noTracksHint: 'ライブラリから曲をドラッグ&ドロップして追加できます',
    removeFromPlaylist: 'プレイリストから削除',
    editInfo: '名前と説明を編集',
    editInfoEllipsis: '名前と説明を編集...',
    infoTitle: 'プレイリストの情報',
    name: '名前',
    description: '説明',
    descriptionCount: (length: number, max: number) => `${length} / ${max}文字`,
    outsideFolders: 'フォルダの外',
    importM3u: 'M3Uを読み込む',
    exportM3u: 'M3U8で書き出す...',
    importResultTitle: 'プレイリストの読み込み結果',
    /** 読み込んだファイルごとの結果 */
    importCreated: (name: string, count: number) => `プレイリスト「${name}」を作成（${count}曲）`,
    importNotCreated: 'ライブラリの曲と対応する行がなかったため、プレイリストを作りませんでした',
    importFailed: (message: string) => `読み込めませんでした: ${message}`,
    importDuplicates: (count: number) =>
      `同じ曲が${count}回重ねて書かれていたため、1回だけ入れました`,
    importUnmatched: (count: number) => `ライブラリの曲と対応が付かなかった行: ${count}件`,
    importUnmatchedMore: (count: number) => `ほか${count}件`,
    importUnmatchedHint:
      '曲のファイル名と、その上のフォルダの名前で対応を付けます。曲をライブラリに取り込んでから、もう一度読み込んでください。',
    exportTitle: 'プレイリストを書き出す',
    exportDescription: (name: string) => `「${name}」を、M3U8（UTF-8）のファイルへ書き出します。`,
    exportPathStyle: '曲の場所の書き方',
    exportAbsolute: '絶対パス',
    exportAbsoluteHint:
      'このMacの中での場所をそのまま書きます。このMacのほかのアプリで開く場合に向いています。',
    exportRelative: '書き出し先からの相対パス',
    exportRelativeHint:
      'プレイリストのファイルから見た場所で書きます。曲と一緒に別の場所・機器へ移す場合に向いています。',
    exportConfirm: '保存先を選ぶ...',
    /** 通常のプレイリストの一括書き出し（ADR-087） */
    exportAll: 'すべてのプレイリストを書き出す...',
    exportAllTitle: 'すべてのプレイリストを書き出す',
    exportAllDescription:
      '通常のプレイリストを、選んだフォルダへM3U8（UTF-8）でまとめて書き出します。プレイリストのフォルダは、中のフォルダになります。同じ名前のファイルは置き換えます（オートプレイリストは書き出しません）。書き出したファイルは、「M3Uを読み込む」で取り込めます。',
    exportAllConfirm: '書き出すフォルダを選ぶ...'
  },

  /** オートプレイリスト（条件で曲を集めるプレイリスト。プレイリストとは別の枠組み。ADR-127） */
  smartPlaylist: {
    title: 'オートプレイリスト',
    newTitle: '新規オートプレイリスト',
    editTitle: 'オートプレイリストを編集',
    name: '名前',
    badge: 'オート',
    match: '集める曲',
    matchModes: {
      all: 'すべての条件に合う曲',
      any: 'いずれかの条件に合う曲'
    },
    rules: '条件',
    ruleField: '項目',
    ruleOp: '比べ方',
    ruleValue: '値',
    ruleValueTo: '範囲の上の値',
    /** 期間の条件の日付（ADR-181） */
    ruleDateFrom: '期間の最初の日',
    ruleDateTo: '期間の最後の日',
    addRule: '条件を追加',
    removeRule: '条件を削除',
    /** 条件のまとまり（「Aかつ（BまたはC）」のように、中の条件の組み合わせ方を別に選ぶ。ADR-181） */
    addGroup: 'まとまりを追加',
    addGroupTitle: '条件のまとまりを追加（まとまりごとに、「すべて」か「いずれか」を選べます）',
    removeGroup: 'まとまりを削除',
    group: '条件のまとまり',
    groupMatchModes: {
      all: '次のすべての条件に合う',
      any: '次のいずれかの条件に合う'
    },
    dateRangeHint: '期間は、片方の日付だけでも指定できます（その日以降・その日以前）。',
    noRules: '条件がない場合は、ライブラリのすべての曲が対象になります。',
    textHint: '大文字と小文字・全角と半角・ひらがなとカタカナは区別しません。',
    limit: '曲数を制限する',
    limitUnit: '曲まで',
    order: '並び順',
    orderHint: '曲数を制限する場合は、この並びの先頭から選びます。',
    ascending: '昇順',
    descending: '降順',
    random: 'ランダム',
    pathField: 'ファイルの場所',
    /** 音楽フォルダの中にあるかの条件（ADR-084） */
    inMusicFolderField: '音楽フォルダ',
    /** 通常のプレイリストに入っているかの条件（ADR-116） */
    playlistField: 'プレイリスト',
    choosePlaylist: 'プレイリストを選ぶ',
    deletedPlaylist: '（削除したプレイリスト）',
    /** ほかのオートプレイリストの曲かの条件（ADR-116・ADR-127） */
    smartPlaylistField: 'オートプレイリスト',
    chooseSmartPlaylist: 'オートプレイリストを選ぶ',
    deletedSmartPlaylist: '（削除したオートプレイリスト）',
    /** ファイルが見つからない曲かの条件（ADR-023） */
    missingField: 'ファイル',
    noRating: '評価なし',
    days: '日',
    minutesUnit: '分',
    minutes: (value: string) => `${value}分`,
    ops: {
      text: {
        contains: 'を含む',
        notContains: 'を含まない',
        is: 'と一致する',
        isNot: 'と一致しない',
        startsWith: 'で始まる',
        endsWith: 'で終わる',
        isEmpty: 'が空',
        isNotEmpty: 'が空でない'
      },
      number: {
        is: 'と等しい',
        isNot: 'と等しくない',
        atLeast: '以上',
        atMost: '以下',
        between: 'の範囲',
        isEmpty: 'がない',
        isNotEmpty: 'がある'
      },
      date: {
        inLast: 'が過去N日以内',
        notInLast: 'が過去N日より前',
        between: 'が次の期間',
        isEmpty: 'がない（未再生）',
        isNotEmpty: 'がある'
      },
      favorite: {
        is: 'である',
        isNot: 'でない'
      },
      compilation: {
        is: 'である',
        isNot: 'でない'
      },
      albumArt: {
        is: 'がある',
        isNot: 'がない'
      },
      lyrics: {
        is: 'がある',
        isNot: 'がない'
      },
      inMusicFolder: {
        is: 'の中にある',
        isNot: 'の外にある'
      },
      key: {
        is: 'である',
        isNot: 'でない',
        isEmpty: 'がない（未解析）',
        isNotEmpty: 'がある'
      },
      playlist: {
        is: 'に入っている',
        isNot: 'に入っていない'
      },
      smartPlaylist: {
        is: 'の曲である',
        isNot: 'の曲でない'
      },
      missing: {
        is: 'が見つからない',
        isNot: 'がある'
      }
    },
    /** 条件の説明（プレイリストの画面に出す） */
    describe: {
      rule: (field: string, text: string) => `${field}: ${text}`,
      text: {
        contains: (value: string) => `「${value}」を含む`,
        notContains: (value: string) => `「${value}」を含まない`,
        is: (value: string) => `「${value}」`,
        isNot: (value: string) => `「${value}」以外`,
        startsWith: (value: string) => `「${value}」で始まる`,
        endsWith: (value: string) => `「${value}」で終わる`,
        isEmpty: () => '空',
        isNotEmpty: () => '空でない'
      },
      number: {
        is: (value: string) => value,
        isNot: (value: string) => `${value}以外`,
        atLeast: (value: string) => `${value}以上`,
        atMost: (value: string) => `${value}以下`,
        between: (value: string, valueTo: string) => `${value}〜${valueTo}`,
        isEmpty: () => 'なし',
        isNotEmpty: () => 'あり'
      },
      date: {
        inLast: (days: number) => `過去${days}日以内`,
        notInLast: (days: number) => `過去${days}日より前`,
        isEmpty: () => 'なし',
        isNotEmpty: () => 'あり'
      },
      /** 期間（片方の日付がなければnull） */
      dateRange: (from: string | null, to: string | null): string =>
        to === null ? `${from}以降` : from === null ? `${to}以前` : `${from}〜${to}`,
      favorite: (value: boolean): string => (value ? 'お気に入り' : 'お気に入りではない'),
      compilation: (value: boolean): string =>
        value ? 'コンピレーション' : 'コンピレーションではない',
      albumArt: (value: boolean): string => `アルバムアートが${value ? 'ある' : 'ない'}`,
      lyrics: (value: boolean): string => `歌詞が${value ? 'ある' : 'ない'}`,
      /** 条件のまとまり（1つの条件として出すため、つなぐ言葉で組み合わせ方を示す） */
      group: (rules: string[], matchMode: 'all' | 'any') =>
        rules.join(matchMode === 'all' ? ' かつ ' : ' または '),
      inMusicFolder: (value: boolean): string =>
        value ? '音楽フォルダの中にある' : '音楽フォルダの外にある',
      key: {
        is: (key: string) => key,
        isNot: (key: string) => `${key}以外`,
        isEmpty: () => 'なし（未解析）',
        isNotEmpty: () => 'あり'
      },
      playlist: (name: string, value: boolean): string =>
        `「${name}」に${value ? '入っている' : '入っていない'}`,
      smartPlaylist: (name: string, value: boolean): string =>
        `オートプレイリスト「${name}」の曲${value ? 'である' : 'でない'}`,
      missing: (value: boolean): string => (value ? 'ファイルが見つからない' : 'ファイルがある'),
      order: (field: string, descending: boolean) => `${field}の${descending ? '降順' : '昇順'}`,
      limited: (order: string, limit: number) => `${order}で${limit}曲まで`
    },
    matchCount: (count: number) => `条件に合う曲: ${count}曲`,
    counting: '条件に合う曲を数えています...',
    create: '作成',
    errors: {
      valueRequired: '条件の値を入力してください',
      valueTooLong: '条件の値が長すぎます（255文字まで）',
      numberInvalid: '条件の数値は、0以上の数で入力してください',
      ratingInvalid: '評価は、星0から5で指定してください',
      rangeInvalid: '範囲の条件は、小さい値と大きい値の順に入力してください',
      daysInvalid: '日数は、1から36500で入力してください',
      dateRequired: '期間の最初の日か、最後の日を入力してください',
      dateInvalid: '期間の日付を正しく入力してください（1900年から2999年まで）',
      dateRangeInvalid: '期間は、最初の日が最後の日より後にならないように入力してください',
      limitInvalid: '曲数の上限は、1から100000で入力してください',
      tooManyRules: '条件が多すぎます（50個まで）',
      playlistRequired: '条件のプレイリストを選んでください',
      smartPlaylistRequired: '条件のオートプレイリストを選んでください'
    },
    editRules: '条件を編集',
    editRulesEllipsis: '条件を編集...',
    reshuffle: '選び直す',
    reshuffleTitle: 'ランダムな並びを選び直す（ほかのオートプレイリストも選び直します）',
    noMatches: '条件に合う曲がありません',
    noMatchesHint: '「条件を編集」から、条件を変えられます',
    unreadable: '条件を読めませんでした。「条件を編集」から、設定し直してください。',
    /** 今の曲で、通常のプレイリストを作る（ADR-127） */
    saveAsPlaylist: 'プレイリストとして保存...',
    saveAsPlaylistTitle: 'プレイリストとして保存',
    saveAsPlaylistLabel: '新しいプレイリストの名前',
    saveAsPlaylistHint:
      '今の条件に合う曲を、今の並び順で入れたプレイリストを作ります。作ったプレイリストは、条件の変更に追随しません。',
    saveAsPlaylistConfirm: '保存',
    notFound: 'オートプレイリストが見つかりません',
    notFoundHint: '削除されたか、存在しないオートプレイリストです',
    confirmDelete: (name: string) => `オートプレイリスト「${name}」を削除しますか？`,
    deleteTitle: 'オートプレイリストを削除'
  },

  settings: {
    title: '設定',
    sections: {
      general: '一般',
      playback: '再生',
      library: 'ライブラリ',
      ai: 'AI機能',
      appearance: '外観'
    },
    /** 設定の「AI機能」 */
    aiNote: '曲の解析とAIシャッフルは、このMacの中だけで行います',
    aiShuffleMode: 'AIシャッフルの選び方',
    aiShuffleModes: {
      similar: '似た曲',
      frequentlyPlayed: 'よく再生する曲',
      rarelyPlayed: 'あまり再生していない曲'
    },
    aiShuffleModeHint:
      'プレーヤーのAIシャッフルのボタンを押すと、曲が始まるたびに、この選び方に合う曲を選んで次に足します。「似た曲」は、テンポ・キー（曲の解析）とジャンル・アーティスト・年が近い曲を選びます',
    loadFailed: '設定を読み込めませんでした',
    language: '言語',
    startupPage: '起動時に開く画面',
    startupPages: { lastOpened: '前回開いていた画面', songs: '曲一覧' },
    sidebarItems: 'サイドバーに表示する項目',
    sidebarItemsHint: '印を外した項目は、サイドバーに出しません',
    stayInMenuBar: 'メニューバーに常駐する',
    stayInMenuBarHint:
      'メニューバー（トレイ）にアイコンを表示し、ウィンドウを閉じても再生を続けます。アイコンのメニューから、再生の操作・ウィンドウの表示・終了ができます',
    notifyTrackChange: '曲が変わった時に通知する',
    notifyTrackChangeHint:
      'ウィンドウが前面にない時に、曲名とアーティストをOSの通知で知らせます（OSの設定で、Muspiceの通知を許可する必要があります）',
    globalShortcuts: 'グローバルホットキーを使う',
    globalShortcutsHint:
      'ほかのアプリを使っている間も、次のキーで再生を操作できます（キーボードのメディアキーは、この設定に関わらず使えます）',
    globalShortcutActions: {
      toggle: '再生 / 一時停止',
      next: '次の曲',
      previous: '前の曲',
      volumeUp: '音量を上げる',
      volumeDown: '音量を下げる',
      toggleMute: 'ミュート'
    },
    globalShortcutUnavailable: 'ほかのアプリが使っているため、登録できませんでした',
    /** ホットキーの割り当ての変更（ADR-122） */
    globalShortcutChange: '変更',
    globalShortcutClear: '解除',
    globalShortcutUnassigned: '割り当てなし',
    globalShortcutRecording: '割り当てるキーを押してください（Escで取り消し）',
    globalShortcutNeedsModifier: 'Control・Option・Commandのどれかと一緒に押してください',
    globalShortcutUnsupported: 'このキーは割り当てられません',
    globalShortcutInUse: (action: string) => `「${action}」に割り当てています`,
    /** 修飾キーが1つだけの割り当ての行に出す */
    globalShortcutRisky: 'ほかのアプリの操作と重なりやすい組み合わせです',
    globalShortcutRiskyHint:
      'Control・Option・Commandのうち1つだけとの組み合わせは、ほかのアプリのショートカット（⌘C・⌘Wなど）や文字の入力と重なります。割り当てると、ほかのアプリでその操作ができなくなります。2つ以上との組み合わせ（⌃⌥Pなど）をおすすめします',
    /** 「適用」で設定を保存した時の知らせ */
    applied: '設定を適用しました',
    /** 再生の設定の見出しの下（音の設定は、右サイドバーのパネルにある） */
    soundPanelNote:
      'リプレイゲイン・ギャップレス再生・クロスフェード・イコライザ・クロスフィードは、右サイドバーの「サウンド」で変えます',
    outputDevice: '出力デバイス',
    outputDeviceDefault: 'システムの既定',
    /** 選んであるデバイスが一覧にない（接続されていない）場合の表示 */
    outputDeviceDisconnected: '接続されていないデバイス',
    outputDeviceHint:
      '音を出すデバイスです。選んだデバイスが接続されていない間は、システムの既定のデバイスで再生します。再生中に変えると、同じ位置から続けて再生します',
    resumeLongTracks: '長い曲を続きから再生する',
    resumeLongTracksHint:
      '20分以上の曲とオーディオブック（.m4b）を、前に止めた位置から再生します。最後まで聴いた曲は、次は頭から再生します。途中で頭に戻すには、「前の曲」を押します',
    autoSync: '変更の自動反映',
    watchFolders: 'フォルダの変更を監視する',
    watchFoldersHint:
      'ライブラリフォルダでファイルが追加・削除・変更されたら、数秒後にライブラリへ反映します。外付けドライブやネットワーク上のフォルダでは、変更が通知されない場合があります',
    scanInterval: '定期的な再スキャン',
    /** ネットワーク上のライブラリフォルダがあり、定期的な再スキャンをしない時の勧め（ADR-120） */
    networkFolderHint:
      'ネットワーク上のライブラリフォルダ（NASなど）があります。ほかの機器からの変更はフォルダの監視に通知されないため、定期的な再スキャンを設定してください',
    scanIntervals: {
      0: 'しない',
      15: '15分ごと',
      30: '30分ごと',
      60: '1時間ごと',
      360: '6時間ごと'
    } as Record<number, string>,
    scanIntervalHint:
      'どちらかを有効にすると、アプリの起動時にも再スキャンします。フォルダが見つからない場合（外付けドライブが外れているなど）は、曲をライブラリから外さずに飛ばします',
    theme: 'テーマ',
    themes: { dark: 'ダーク', light: 'ライト', system: 'OSの設定に従う' },
    themeHint: '「OSの設定に従う」では、OSのダークモードの切り替えに合わせて変わります',
    accentColor: 'アクセントカラー',
    accentColorHint: 'ボタンや選択中の項目などの色に使われます',
    resetToDefault: '既定に戻す'
  },

  libraryFolders: {
    title: 'ライブラリ',
    folders: 'ライブラリフォルダ',
    foldersHint:
      'インポートしたフォルダです。再スキャンすると、フォルダ内で追加・削除・変更されたファイルをライブラリに反映します。',
    rescanAll: 'すべて再スキャン',
    progress: (current: number, total: number, file: string) =>
      `読み込み中 ${current} / ${total}: ${file}`,
    checking: 'フォルダを確認しています...',
    loadFailed: 'ライブラリフォルダを読み込めませんでした',
    empty:
      'ライブラリフォルダはまだありません。メニューの「フォルダをインポート...」でフォルダを取り込むと、ここに追加されます。',
    folderMeta: (count: number, scannedAt: string) => `${count}曲・最終スキャン: ${scannedAt}`,
    missing: 'フォルダが見つかりません',
    missingHint: (count: number) =>
      `（${count}曲。外付けドライブなどが接続されているか確認してください。フォルダを移した場合は「場所を変更...」で新しい場所を選んでください）`,
    rescan: '再スキャン',
    rescanning: '再スキャン中...',
    relocate: '場所を変更...',
    relocateTitle: 'ライブラリフォルダの場所の変更',
    relocateFrom: '今の場所',
    relocateTo: '新しい場所',
    relocateFound: (found: number, total: number) =>
      `${total}曲のうち${found}曲のファイルが、新しい場所で見つかりました。`,
    relocateNotFound: (count: number) =>
      `見つからない${count}曲は、付け替えた後の再スキャンで、移動・改名したファイルと同じ曲かを確かめます。同じ曲と分からなかった曲は、見つからない曲になります。`,
    relocateNoneFound:
      '新しい場所に、この曲のファイルが1曲も見つかりません。フォルダを間違えていないか確認してください。',
    relocateHint:
      '曲のお気に入り・再生回数・プレイリストと、読み込まないフォルダ・音楽フォルダの設定は、そのまま引き継ぎます。ファイルは動かしません。',
    relocateConfirm: '付け替える',
    relocating: '付け替えています...',
    relocated: (path: string, count: number) =>
      `ライブラリフォルダを「${path}」に付け替えました（${count}曲）`,
    relocatedNotScanned: '新しい場所が見つからないため、再スキャンはしていません',
    relocateOverlapsCurrent: (path: string) =>
      `「${path}」は今の場所と重なる（同じフォルダか、中か外側のフォルダ）ため、付け替えられません。フォルダの中でファイルを移した場合は、再スキャンすると同じ曲として引き継がれます`,
    relocateOverlapsLibraryFolder: (path: string, libraryFolderPath: string) =>
      `「${path}」はライブラリフォルダ「${libraryFolderPath}」と重なるため、付け替えられません`,
    relocateOverlapsDevice: (path: string, deviceName: string) =>
      `「${path}」は転送先デバイス「${deviceName}」のフォルダと重なるため、付け替えられません`,
    relocateConflicts: (path: string, count: number) =>
      `「${path}」では、ライブラリにあるほかの曲と同じ場所になる曲が${count}曲あるため、付け替えられません（フォルダの外から取り込んだ曲など）。それらの曲をライブラリから外してから、もう一度選んでください`,
    unregistered: (count: number) =>
      `どのライブラリフォルダにも含まれない曲が${count}曲あります（ファイルを選んで取り込んだ曲など）。これらの曲のファイルの変化も、自動の反映と「確かめる」で反映します（そのフォルダの新しいファイルは取り込みません）。同じフォルダをもう一度インポートすると、ライブラリフォルダとして登録されます。`,
    checkOutside: '確かめる',
    /** 音楽フォルダの外にある曲（ADR-084） */
    outsideMusicFolder: (count: number) =>
      `音楽フォルダの外にある曲が${count}曲あります。曲の一覧の印と、フィルタの「音楽フォルダの外の曲のみ」で確かめられます。「ファイルの整理」の「音楽フォルダへ集める」で、音楽フォルダへ移せます。`,
    removeTitle: 'ライブラリフォルダの削除',
    removeConfirm: (path: string) => `「${path}」をライブラリフォルダから外しますか？`,
    removeTracks: (count: number) => `フォルダ内の${count}曲もライブラリから外す`,
    removeTracksHint: 'ファイルは削除しません。外した曲はプレイリストからも消えます',
    removed: 'ライブラリフォルダを削除しました',
    removedWithTracks: (count: number) =>
      `ライブラリフォルダを削除し、${count}曲をライブラリから外しました`,
    readErrors: (count: number) => `${count}件のファイルを読み込めませんでした`,
    missingSkipped: (path: string) =>
      `音楽ファイルが1件も見つからないため、曲の状態は変えませんでした: ${path}`,
    missingTracks: (count: number) =>
      `ファイルが見つからない曲が${count}曲あります。移動・改名したファイルは、再スキャン（または移動先のフォルダのインポート）で見つかると、同じ曲として引き継がれます（お気に入り・再生回数・プレイリストを保ちます）。`,
    removeMissing: '見つからない曲を外す',
    removeMissingTitle: '見つからない曲の削除',
    removeMissingConfirm: (count: number) =>
      `ファイルが見つからない${count}曲を、ライブラリから外しますか？`,
    removeMissingHint:
      '外した曲はプレイリストからも消え、お気に入り・再生回数も失われます。ファイルを移動・改名しただけの場合は、外さずに再スキャンしてください',
    missingRemoved: (count: number) => `見つからない曲を${count}曲、ライブラリから外しました`,
    rescanned: (changes: string[]) =>
      changes.length > 0
        ? `再スキャンしました（${changes.join('・')}）`
        : '再スキャンしました（変更はありませんでした）',
    /** 再スキャンの中止（次のファイルの前で止める。残りは、次の再スキャンで読み込む） */
    cancelRescan: '中止',
    cancellingRescan: '中止しています...',
    rescanCancelled: (changes: string[]) =>
      changes.length > 0
        ? `再スキャンを中止しました（${changes.join('・')}）。残りは、次の再スキャンで読み込みます`
        : '再スキャンを中止しました。残りは、次の再スキャンで読み込みます',
    added: (count: number) => `追加 ${count}曲`,
    updated: (count: number) => `更新 ${count}曲`,
    relinked: (count: number) => `移動 ${count}曲`,
    markedMissing: (count: number) => `見つからない ${count}曲`,
    restored: (count: number) => `見つかった ${count}曲`,
    exclusionsSummary: (paths: string[]) =>
      paths.length > 0 ? `読み込まないフォルダ: ${paths.join('、')}` : '読み込まないフォルダ: なし',
    editExclusions: '変更...',
    exclusionsTitle: '読み込まないフォルダ',
    exclusionsHint: (path: string) =>
      `「${path}」の中で、インポート・再スキャン・フォルダの監視のときに読まないフォルダです。ほかのアプリが管理するフォルダ（ミュージック・MusicBeeなど）は、フォルダを登録したときに入れてあります。`,
    alwaysSkippedHint:
      '隠しフォルダ・ゴミ箱・パッケージ（GarageBandやLogicのプロジェクトなど）は、ここに入れなくても読みません。',
    noExclusions: '読み込まないフォルダはありません',
    exclusionTracks: (count: number) => `ライブラリに${count}曲`,
    addExclusion: 'フォルダを追加...',
    removeExclusion: '一覧から外す',
    exclusionAdded: (path: string) => `「${path}」を読み込まないフォルダにしました`,
    exclusionRemoved: (path: string) =>
      `「${path}」を一覧から外しました。フォルダが見つからないため、再スキャンはしていません`,
    excludedTracksTitle: '読み込まないフォルダの曲',
    excludedTracksConfirm: (path: string, count: number) =>
      `「${path}」の中の${count}曲が、ライブラリにあります。ライブラリから外しますか？`,
    excludedTracksHint:
      'ファイルは削除しません。外した曲はプレイリストからも消えます。残した曲はそのまま残り、再スキャンでは更新しません',
    keepExcludedTracks: 'ライブラリに残す',
    removeExcludedTracks: 'ライブラリから外す',
    excludedTracksRemoved: (path: string, count: number) =>
      `「${path}」を読み込まないフォルダにし、${count}曲をライブラリから外しました`
  },

  /** ライブラリのデータ（DB・設定）のバックアップと復元 */
  backup: {
    title: 'ライブラリのデータのバックアップ',
    description:
      'お気に入り・再生回数・再生履歴・プレイリスト・追加日など、このアプリにだけある情報と設定を、1つのファイルに保存します（曲のファイルは含みません）。別のMacへ移る時は、バックアップを復元してから、ライブラリフォルダの「場所を変更...」で新しい場所を選んでください。',
    save: 'バックアップを保存...',
    saving: '保存しています...',
    saved: (path: string, trackCount: number, playlistCount: number) =>
      `バックアップを保存しました（${trackCount}曲・プレイリスト${playlistCount}件）: ${path}`,
    restore: 'バックアップから復元...',
    autoBackup: '自動でバックアップする',
    autoBackupHint: (keep: number) =>
      `1日に1回、アプリのデータのフォルダへバックアップを作り、新しい${keep}世代を残します。「バックアップから復元...」は、このフォルダを開きます。`,
    /** 自動のバックアップの、追加の保存先（ADR-180） */
    folderTitle: '自動のバックアップの追加の保存先',
    folderHint: (keep: number) =>
      `選んだフォルダにも、自動のバックアップを作ります。外付けドライブやNASを選ぶと、このMacのディスクが壊れても、ライブラリのデータを失わずに済みます。このMacで作った新しい${keep}世代を残し、ほかのファイルは消しません。`,
    folderNotSet: '選んでいません',
    folderPick: 'フォルダを選ぶ...',
    folderChange: 'フォルダを変更...',
    folderShow: 'Finderに表示',
    folderClear: '解除',
    folderCleared: '追加の保存先を解除しました（作ったバックアップは、フォルダに残っています）',
    folderRunning: 'バックアップを作っています...',
    folderLastBackup: (at: string) => `最後に作った日時: ${at}`,
    folderNoBackup: 'このフォルダには、まだ作っていません',
    folderDisabled: '「自動でバックアップする」がオフの間は作りません',
    folderFailure: (reason: string, since: string) =>
      `${reason}（${since}から作れていません。1時間ごとにやり直します）`,
    folderProblems: {
      notFound: 'フォルダが見つかりません。ドライブやネットワークの接続を確かめてください',
      notWritable: 'フォルダに書き込めません。アクセス権を確かめてください',
      noSpace: '空き容量が足りません',
      notResponding: 'フォルダが応答しません。ドライブやネットワークの接続を確かめてください',
      other: 'バックアップを作れませんでした。内容はログに残っています'
    } satisfies Record<BackupFolderProblem, string>,
    restoreTitle: 'バックアップから復元',
    restoreFile: 'ファイル',
    restoreCreatedAt: '作成日時',
    restoreUnknownDate: '不明（データベースのファイル）',
    restoreContents: '内容',
    restoreContentsValue: (trackCount: number, playlistCount: number, folderCount: number) =>
      `${trackCount}曲・プレイリスト${playlistCount}件・ライブラリフォルダ${folderCount}件`,
    restoreConfirm:
      '今のライブラリのデータを、このバックアップの内容に置き換えます。今のデータと設定は、復元する前にアプリのデータのフォルダへ退避します。復元すると、アプリを再起動します。',
    restoreSettings: '設定も、バックアップを作った時の内容に戻します。',
    restoreNoSettings: 'このファイルには設定が含まれていないため、設定は今のままです。',
    restoreFoldersHint:
      'ライブラリフォルダが見つからない場合（別のMacで復元した場合など）は、再起動の後に、ライブラリフォルダの「場所を変更...」で新しい場所を選んでください。',
    restoreButton: '復元して再起動',
    restarting: '復元の用意ができました。再起動しています...',
    notBackup: (fileName: string) =>
      `「${fileName}」はMuspiceのバックアップではないため、復元できません`,
    damaged: (fileName: string) => `「${fileName}」は壊れているため、復元できません`,
    newerFormat: (fileName: string) =>
      `「${fileName}」は新しい版のMuspiceで作られたため、この版では復元できません。Muspiceを更新してから復元してください`
  },

  /** 音楽フォルダ（新しい曲を置く宛先。ライブラリフォルダの1つ） */
  musicFolder: {
    title: '音楽フォルダ',
    hint: '新しい曲を置くフォルダです（ライブラリフォルダの1つ）。変えると、ライブラリをそのフォルダの中身に置き換えます（ファイルは動かしません）。',
    /** 起動時に、既定の音楽フォルダを用意できなかった（OSの音楽フォルダが見つからない・作れない。ADR-139） */
    notReady: '既定の音楽フォルダを用意できませんでした。フォルダを選んでください',
    missing: 'フォルダが見つかりません',
    /** 既定の音楽フォルダ（OSの音楽フォルダの中の`Muspice`。なければ作る） */
    useDefault: '既定のフォルダ（Muspice）を使う',
    pick: 'フォルダを選ぶ...',
    /** 設定の「ライブラリ」で、音楽フォルダを選び直す（「適用」で変える） */
    change: 'フォルダを変更...',
    /** 選んで、「適用」を待っている音楽フォルダ */
    pendingLabel: '適用すると、このフォルダに変えます',
    pendingHint:
      '「適用」を押すと、音楽フォルダを変え、ライブラリをこのフォルダの中身に置き換えます（外す曲がある時は、置き換える前に確かめます）。',
    badge: '音楽フォルダ',
    set: (path: string) => `音楽フォルダを「${path}」にしました`,
    setWithTracks: (path: string, count: number) =>
      `音楽フォルダを「${path}」にし、${count}曲を読み込みました`,
    /** 音楽フォルダを変えて、ライブラリを置き換える（ADR-086） */
    replaceTitle: 'ライブラリの置き換え',
    replaceIntro: (path: string) =>
      `音楽フォルダを「${path}」に変えると、ライブラリをこのフォルダの中身に置き換えます。`,
    replaceRemovedTracks: (count: number) =>
      `このフォルダの外にある${count}曲を、ライブラリから外します（ファイルは消しません）`,
    replaceKeptTracks: (count: number) =>
      `このフォルダの中にある${count}曲は、再生回数などの記録を残します`,
    replacePlaylists: (count: number) =>
      `プレイリスト${count}件と、プレイリストのフォルダを消します（オートプレイリストは残します）`,
    replaceLostInfo:
      '外した曲の再生回数・再生履歴・お気に入りなどは消えます（評価は、タグに書いてあれば読み直します）。残したいプレイリストは、先に書き出しておくと、置き換えた後に「M3Uの読み込み」で取り込めます。',
    replaceBackup: '置き換える前にバックアップする',
    replaceBackupHint:
      'ライブラリのデータを、アプリのデータのフォルダの「backups」に書き出します。設定の「バックアップ」の復元で戻せます。',
    replaceConfirm: '置き換える',
    replacing: 'ライブラリを置き換えています...',
    replaced: (path: string, removedCount: number, playlistCount: number) =>
      `音楽フォルダを「${path}」にし、ライブラリを置き換えました（${removedCount}曲を外し、プレイリスト${playlistCount}件を消しました）`,
    replacedBackup: (path: string) => `置き換える前のライブラリを「${path}」にバックアップしました`,
    replaceFromSettings:
      'ライブラリに曲があるため、音楽フォルダは設定の「ライブラリ」で変えてください（ライブラリの置き換えを確かめます）',
    /** ライブラリが空の画面 */
    emptyFolder: (path: string) => `音楽フォルダ（${path}）に曲がありません`,
    emptyFolderHint:
      '曲をフォルダに入れてから、設定の「ライブラリ」で再スキャンしてください。音楽を置いているフォルダがあれば、「フォルダを変更...」で音楽フォルダにできます（フォルダの中の曲を読み込みます）。メニューの「フォルダをインポート...」で、ほかのフォルダの曲も取り込めます',
    /** 書式 */
    template: '音楽フォルダの書式',
    templateHint: '音楽フォルダに曲を置く時の、フォルダとファイルの名前の付け方です。',
    templateSyntax:
      '使える項目: %title% %artist% %album% %albumartist% %genre% %year% %track% %disc% %filename%。「/」で区切るとフォルダになります。[ ] で囲んだ部分は、中の項目に値がない曲では省きます。',
    preset: '書式の例',
    examples: '例（最近追加したアルバムの曲）',
    noExamples: 'ライブラリに曲がないため、例を表示できません',
    /** 取り込む曲のコピー */
    keepOrganized: '音楽フォルダを整理された状態に保つ',
    keepOrganizedHint:
      'このアプリでタグを保存した時に、音楽フォルダの中の曲を、書式どおりの場所へ移し直します（名前が衝突する曲は動かしません）。ほかのアプリ（MusicBee・Plex・プレイリストのファイルなど）が同じフォルダをパスで参照していると、名前が変わった曲が見つからなくなることがあります。',
    keepOrganizedNotMoved: (count: number) =>
      `${count}曲は、音楽フォルダの書式どおりの場所へ移せませんでした（移動先に同じ名前のファイルがあるなど）。ファイルの整理で確かめられます`,
    copyOnImport: '取り込む曲を音楽フォルダへコピーする',
    copyOnImportHint:
      'ファイルを選んだ・ドロップした・このアプリで開いた曲を、音楽フォルダへ書式どおりにコピーしてから登録します（元のファイルは残し、同じ名前のファイルは上書きしません）。フォルダを取り込む時は、コピーするか、今の場所のまま参照するかを毎回選びます。'
  },

  devices: {
    nameLabel: 'デバイス名',
    nameTooLong: 'デバイス名が長すぎます',
    added: (name: string) => `デバイス「${name}」を追加しました`,
    notFound: 'デバイスが見つかりません',
    notFoundHint: '選択されたデバイスは存在しないか、登録を解除された可能性があります',
    connected: '接続中',
    disconnected: '未接続',
    disconnectedHint:
      '転送先のフォルダが見つかりません。デバイスを接続してください。フォルダの場所が変わった場合は、「設定」の「転送先のフォルダ」で選び直せます',
    freeSpace: (free: string, total: string) => `空き ${free} / ${total}`,
    lastSynced: (at: string) => `最終同期: ${at}`,
    neverSynced: 'まだ同期していません',
    sync: '同期',
    /** ページのタブ（ADR-196） */
    tabs: { sync: '同期', settings: '設定' },
    syncing: '同期中',
    /** サイドバーの、同期しているデバイスの進み具合（読み上げの名前） */
    syncingPercent: (percent: number) => `同期中 ${percent}%`,
    settingsLocked: '同期中は、設定を変えられません',
    /** サイドバーの右クリックのメニュー（ADR-137） */
    renameEllipsis: '名前を変更...',
    renameTitle: 'デバイス名を変更',
    renameConfirm: '変更',
    removeEllipsis: '登録を解除...',
    removeConfirm: '登録を解除',
    /** 配置の「転送先のフォルダ」（ADR-137） */
    destination: '転送先のフォルダ',
    destinationHint:
      '曲はこのフォルダの中の「Music」フォルダへ、プレイリストは「Playlists」フォルダへ入れます',
    relink: '変更',
    relinked: '転送先を変更しました',
    /** ドライブの取り出し（macOS。ADR-113） */
    eject: '取り出す',
    ejected: (name: string) => `「${name}」を取り出しました`,
    /** 登録済みのデバイスがつながった時の知らせ */
    connectedNotice: (name: string) =>
      `「${name}」が接続されました。デバイスのページから同期できます`,
    /** 同期する内容の見通し（曲数とサイズ。デバイスの容量より大きい時の注意） */
    selectionSummary: (count: number, size: string) => `選んだ内容: ${count}曲（${size}）`,
    selectionTooLarge: (total: string) =>
      `デバイスの容量（${total}）より大きいため、すべての曲は入りません`,
    confirmRemove: (name: string) =>
      `デバイス「${name}」の登録を解除しますか？\nデバイス上の曲は削除されません。`,
    removed: 'デバイスの登録を解除しました',
    sourceTitle: '同期する内容',
    /** デバイス上の配置の書式（ADR-111） */
    layoutTitle: '配置',
    layoutTemplate: 'デバイス上の配置の書式',
    layoutTemplateHint:
      '書式を変えると、次の同期で、コピー済みの曲の名前を変えます（コピーし直しはしません）',
    applyLayout: '書式を適用',
    layoutApplied: '配置の書式を変えました。次の同期で、デバイス上の曲の名前を変えます',
    /** 書式を書き換えたまま、「書式を適用」を押さずに同期しようとした */
    layoutNotApplied:
      '入力した書式は、まだ適用されていません。「書式を適用」を押すか、元の書式に戻してから、同期してください',
    /** 同期する内容の選択肢（どちらか一方。ADR-135） */
    syncAll: 'ライブラリの全曲',
    syncAllHint: 'すべてのプレイリスト・オートプレイリストも書き出します',
    syncPlaylists: '選んだプレイリスト',
    noPlaylists: 'プレイリストがありません',
    removeUnselected: '同期する内容から外れた曲を、デバイスから削除する',
    removeUnselectedHint: 'Muspiceがコピーした曲だけを削除します',
    copyExtras: '歌詞ファイル（.lrc）とフォルダの画像もコピーする',
    /** 書き出すプレイリストの形式（中身は同じで、拡張子だけが違う。ADR-138） */
    playlistFormat: 'プレイリストの形式',
    playlistFormats: {
      m3u8: 'M3U8',
      m3u: 'M3U'
    },
    noSource: '同期する内容を選択してください',
    /** 転送する時の変換（ADR-118） */
    transcode: '転送する時の変換',
    transcodeModes: {
      off: '変換しない',
      lossless: '可逆の形式（FLAC・ALAC・WAVなど）の曲をAACにする',
      aboveBitrate: 'ビットレートが高い曲をAACにする'
    },
    transcodeBitrate: 'AACのビットレート',

    syncView: {
      title: (name: string) => `「${name}」へ同期`,
      /** 差分を調べる前（同期のボタンを押すまで、デバイスを読まない） */
      idle: '「同期」を押すと、デバイスとの差分を調べます。内容を確かめてから、同期を始められます',
      noSource: '「設定」で、同期する内容を選択してください',
      otherDevice: 'ほかのデバイスを同期しています。終わってから、もう一度お試しください',
      planning: '差分を確認しています...',
      planFailed: (message: string) => `差分を確認できませんでした: ${message}`,
      /** 調べた後に、ライブラリ・設定などが変わった（調べ直すまで、同期を始めない） */
      outdated: '確認した後に、ライブラリかデバイスの内容が変わりました',
      checkAgain: 'もう一度確認',
      copy: 'コピー',
      delete: '削除',
      rename: '名前の変更',
      /** 曲に添える歌詞ファイル・フォルダの画像（ADR-112） */
      extras: '歌詞・フォルダの画像',
      /** 確認の画面の、曲の一覧（開くと出す。多い時は先頭だけ） */
      moreItems: (count: number) => `ほか${count}曲`,
      showDetails: '曲の一覧を見る',
      extraCounts: (copied: number, deleted: number) =>
        [copied > 0 && `コピー ${copied}件`, deleted > 0 && `削除 ${deleted}件`]
          .filter(Boolean)
          .join('・'),
      unchanged: '変更なし',
      playlists: 'プレイリスト',
      /** 曲数とサイズ（例: 12曲（345.6 MB）） */
      countAndSize: (count: number, size: string) => `${count}曲（${size}）`,
      /** 変換してコピーする曲（ADR-118） */
      transcodeCount: (count: number) =>
        `コピーする曲のうち${count}曲をAACに変換します（変換する曲のサイズは見積もりです）`,
      freeSpace: '空き容量',
      upToDate: 'デバイスの曲は最新です',
      missingSources: (count: number) =>
        `元のファイルが見つからない曲が${count}曲あります（コピーできません。コピー済みの曲はデバイスに残します）`,
      notEnoughSpace: (size: string) => `デバイスの空き容量が足りません（あと${size}必要です）`,
      start: '同期を開始',
      preparing: '準備しています...',
      copying: (current: number, total: number) => `コピー中... (${current}/${total})`,
      converting: (current: number, total: number) => `変換してコピー中... (${current}/${total})`,
      finishing: '仕上げています...',
      stop: '中止',
      stopping: '中止しています...',
      failed: (message: string) => `同期に失敗しました: ${message}`,
      completed: '同期が完了しました',
      cancelled: '同期を中止しました',
      cancelledHint: 'コピー済みの曲はデバイスに残ります。もう一度同期すると、続きからコピーします',
      copied: 'コピー',
      deleted: '削除',
      renamed: '名前の変更',
      playlistsWritten: 'プレイリスト',
      errors: 'エラー',
      errorDetails: 'エラー詳細:',
      /** 終わった時の通知（ほかの画面を見ていることがあるため、デバイスの名前を付ける） */
      completedNotice: (name: string) => `「${name}」への同期が完了しました`,
      cancelledNotice: (name: string) => `「${name}」への同期を中止しました`,
      errorsNotice: (name: string, count: number) =>
        `「${name}」への同期が終わりました（エラー${count}件。デバイスのページで確認できます）`,
      failedNotice: (name: string, reason: string) => `「${name}」: ${reason}`
    },

    /** デバイスのページの「同期」タブの、デバイス側で変えられたタグ（ADR-195） */
    tagDifferences: {
      title: 'デバイス側で変更されたタグ',
      hint: 'チェックした曲のタグを、同期の前にMacの曲へ反映します（音声とアルバムアートは変えません）。曲を選ぶと、違う内容を確認できます。',
      scanning: 'デバイス側のタグを確認しています...',
      scanningCount: (current: number, total: number) =>
        `デバイス側のタグを確認しています... (${current}/${total})`,
      stopScan: '確認をやめる',
      scanStopped: '確認を途中でやめたため、デバイス側で変更された曲が、ほかにもあるかもしれません',
      scanFailed: (message: string) => `デバイス側のタグを確認できませんでした: ${message}`,
      scanAgain: 'もう一度確認',
      unreadable: (count: number) => `${count}曲は、タグを読めないため、比べられませんでした`,
      selectAll: 'すべて選択',
      selectedCount: (selected: number, total: number) => `${selected} / ${total}曲を選択中`,
      /** 行のチェックボックスの、読み上げの名前 */
      selectTrack: (title: string) => `「${title}」のタグをMacへ反映`,
      libraryChanged: 'Mac側も変更あり',
      libraryChangedHint:
        '前回の同期の後に、Mac側の曲も変更されています。反映すると、次の項目はデバイス側の値になります。',
      /** 反映しないと、デバイス側の変更がなくなる曲（開始のボタンの横と、曲の内容） */
      lostCount: (count: number) =>
        `チェックしていない${count}曲は、この同期でデバイス側の変更がなくなります（Macの曲で上書きするか、デバイスから削除するため）`,
      lostHint: '反映しないと、この同期でデバイス側の変更がなくなります。',
      field: '項目',
      library: 'Mac',
      device: 'デバイス',
      noValue: '（なし）',
      on: 'オン',
      start: '反映して同期を開始',
      importing: 'デバイス側のタグをMacへ反映しています...',
      importingCount: (current: number, total: number) =>
        `デバイス側のタグをMacへ反映しています... (${current}/${total})`,
      imported: 'Macへ反映したタグ',
      ratingNotUndoable: '反映した評価は、「元に戻す」の対象になりません（ほかのタグは戻せます）',
      /** 反映が済まなかった時は、同期を始めない（デバイス側の変更を上書きしないため） */
      importFailed: (message: string) =>
        `タグを反映できませんでした: ${message}（同期は、まだ始めていません）`,
      partiallyImported: (imported: number, failed: number) =>
        `${failed}曲のタグを反映できませんでした（反映できた曲: ${imported}曲）。同期は、まだ始めていません。反映しない曲は、チェックを外してから同期してください。`,
      importStopped: (imported: number) =>
        `タグの反映を中止しました（反映した曲: ${imported}曲）。同期は、まだ始めていません。`
    }
  }
};

/** メッセージの形（各言語のメッセージはこの型にする） */
export type Messages = typeof ja;
