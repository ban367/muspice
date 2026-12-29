/**
 * ブラウザモック用のバックエンド: 状態
 *
 * コマンドが読み書きする値を、1つのオブジェクト（`MockState`）に持つ。領域ごとのファイル
 * （`tracks.ts`など）の関数は、これを最初の引数`s`で受け取る。
 */
import {
  DEFAULT_ACCENT_COLOR,
  DEFAULT_CROSSFADE_SECONDS,
  DEFAULT_DEVICE_TEMPLATE,
  DEFAULT_MUSIC_FOLDER_TEMPLATE
} from '#lib/bindings.js';
import type {
  BackupFolderProblem,
  BackupFolderStatus,
  LibraryFolder,
  Metadata,
  NowPlayingUpdate,
  PlayHistoryEntry,
  Playlist,
  PlaylistFolder,
  RemovedTrack,
  ResumePosition,
  Settings,
  SmartPlaylist,
  StartupNotice,
  SyncDevice,
  TagWriteKind,
  Track
} from '#lib/types/models.js';
import {
  createBulkTracks,
  createFixturePlayHistory,
  createFixturePlaylistFolders,
  createFixturePlaylists,
  createFixtureSmartPlaylists,
  createFixtureTracks,
  mockPlaylistId,
  mockTrackId
} from '../fixtures';
import { createMockPlaybackEngine, type MockPlaybackEngine } from '../playbackEngine';
import { devicePathOf, GIB } from './devices.js';
import { IMPORT_FILE_COUNT } from './import.js';
import { SYSTEM_MUSIC_FOLDER } from './musicFolder.js';
import { PLAYBACK_STATE_KEY, RESUME_POSITIONS_KEY } from './player.js';
import { fail, validateTrackId } from './shared.js';
import { findTrack } from './tracks.js';
import type {
  MockAlbumArtPickMode,
  MockBackendOptions,
  MockFileImportMode,
  MockM3uImportMode
} from './types.js';

/** 取り込む対象（音楽ファイルは、あることにするフォルダと名前。フォルダはパス） */
export interface MockImportTargets {
  files: { folder: string; fileName: string }[];
  folders: string[];
}

/** モックのライブラリフォルダ（曲数は、曲の一覧から数える。読み込まないフォルダは相対パス） */
export type MockLibraryFolder = Omit<LibraryFolder, 'trackCount' | 'exclusions'> & {
  exclusions: { id: string; path: string }[];
};

/** フォルダを選ぶダイアログで、既定で選んだことにするフォルダ（`setFolderResult`で切り替える） */
const DEFAULT_FOLDER_RESULT = '/Users/demo/Music/Mock Import';

/** ライブラリフォルダの場所の変更で、既定で選んだことにするフォルダ（`setRelocationFolder`で切り替える） */
const DEFAULT_RELOCATION_FOLDER = '/Volumes/Backup/Music';

/** バックアップの保存・復元で、既定で選んだことにするファイル（`setBackupFile`で切り替える） */
const DEFAULT_BACKUP_FILE = '/Users/demo/Documents/Muspice Backup.muspicebackup';

/** 自動のバックアップの追加の保存先で、既定で選んだことにするフォルダ（`setBackupFolder`で切り替える） */
const DEFAULT_BACKUP_FOLDER = '/Volumes/Backup/Muspice';

/** 音楽フォルダのドライブの、既定の空き容量（バイト） */
const MUSIC_FOLDER_FREE_BYTES = 200 * 1024 ** 3;

/** 転送先デバイス（一覧表示用の値のうち、容量は状態から計算する） */
export interface MockSyncDevice extends Omit<SyncDevice, 'freeBytes' | 'totalBytes' | 'ejectable'> {
  /** デバイスの全体の容量と、Muspiceがコピーした曲以外が使っている容量 */
  totalBytes: number;
  otherUsedBytes: number;
  /** デバイスにコピー済みの曲（トラックID → サイズ） */
  copied: Map<string, number>;
  /**
   * コピー済みの曲のデバイス上の場所（トラックID → 場所。実装の管理ファイルの記録）
   *
   * 書式から求めた今の場所と違う曲は、次の同期で名前を変える（Rustの`device_sync::plan_sync`）。
   */
  copiedPaths: Map<string, string>;
  /** デバイス側で変えられたタグ（トラックID → 変えられた値。ADR-195） */
  tagEdits: Map<string, MockDeviceTagEdit>;
}

/** デバイス側で変えられたタグ（値がnullの項目は、デバイス側で消された） */
export interface MockDeviceTagEdit {
  tags: Metadata;
  rating?: number;
  /** ライブラリの側のファイルも、コピーした後に変わっているか */
  libraryChanged?: boolean;
}

/** タグの書き込みの記録（Rustの`tag_history.rs`の`TagWriteEntry`。値は、編集画面に出す形で持つ） */
export interface MockTagWrite {
  id: string;
  createdAt: string;
  kind: TagWriteKind;
  tracks: { trackId: string; filePath: string; before: Metadata; after: Metadata }[];
}

/** 保存する再生状態（Rustの`playback_state.rs`の`StoredState`と同じ内容） */
interface StoredPlaybackState {
  volume: number;
  shuffle: boolean;
  aiShuffle: boolean;
  repeat: 'off' | 'all' | 'one';
  currentIndex: number | null;
  trackIds: string[];
  originalTrackIds: string[] | null;
}

const EMPTY_PLAYBACK_STATE: StoredPlaybackState = {
  volume: 1,
  shuffle: false,
  aiShuffle: false,
  repeat: 'off',
  currentIndex: null,
  trackIds: [],
  originalTrackIds: null
};

/** バックエンドの状態（コマンドは、この1つを読み書きする） */
export interface MockState {
  /** 作る時に渡された設定（イベントの送信・保存先など） */
  options: MockBackendOptions;
  sleep: (ms: number) => Promise<void>;
  tracks: Track[];
  playlists: Playlist[];
  /** オートプレイリスト（プレイリストとは別の枠組み。ADR-127） */
  smartPlaylists: SmartPlaylist[];
  playlistFolders: PlaylistFolder[];
  /** ミニプレーヤー（メインウィンドウの小さな表示）にしているか・常に手前に表示しているか */
  miniPlayerWindow: { enabled: boolean; alwaysOnTop: boolean };
  /** お気に入りにした日時（フィクスチャのお気に入りは、曲を追加した日時にする） */
  favoritedAt: Map<string, string>;
  /** 再生履歴（新しい順） */
  playHistory: PlayHistoryEntry[];
  /** ライブラリから削除した曲（フォルダの取り込みで、読み込み直さない。Rustの`removed_tracks`） */
  removedTracks: RemovedTrack[];
  nowPlaying: NowPlayingUpdate | null;
  /** ファイルのタグだけにある項目（作曲者・コメント・歌詞など。トラックID → 値） */
  fileOnlyTags: Map<string, Metadata>;
  /** タグの書き込みの記録（新しい順。直近の10回分。ADR-178） */
  tagWrites: MockTagWrite[];
  m3uImportMode: MockM3uImportMode;
  fileImportMode: MockFileImportMode;
  /** 「このアプリで開く」で開かれ、フロントエンドがまだ受け取っていないもの */
  openedFiles: { tracks: Track[]; errors: string[] };
  /** 起動時の知らせ（`setStartupNotices`で入れたものを、次の`takeStartupNotices`で渡す） */
  startupNotices: StartupNotice[];
  /** アプリで書き換えたアルバムアート（トラックID → 埋め込んだ画像の番号。nullは取り除いた） */
  embeddedArt: Map<string, number | null>;
  albumArtPickMode: MockAlbumArtPickMode;
  pickedArtCount: number;
  /** 選んで、まだ書き込んでいない画像（Rustの`PendingAlbumArt`。印と画像の番号） */
  pendingArt: { token: string; picture: number } | null;
  /** 編集画面で扱う曲（ブラウザでは`storage`にも置き、別のウィンドウで受け取る） */
  editorTrackIds: string[];
  /** 編集画面の、開いた一覧の曲の並び（1曲の編集で、その曲を含む時だけ。ADR-119） */
  editorSequence: string[];
  /** 前回の再生状態（保存先に壊れた内容があれば使わない） */
  playbackState: StoredPlaybackState;
  /** 長い曲の、続きから再生する位置（保存した順。保存先に壊れた内容があれば使わない） */
  resumePositions: ResumePosition[];
  settings: Settings;
  /**
   * ライブラリフォルダ（existsは「フォルダが見つかるか」。外付けドライブが外れた状態を再現する）
   * 読み込まないフォルダ（exclusions）は、相対パスで持つ。OSの音楽フォルダには、登録した時に
   * 入る既知のアプリのフォルダを入れておく。音楽フォルダ（isMusicFolder）は、OSの音楽フォルダ（起動時に
   * 音楽フォルダがなければ、既定のフォルダを含む登録済みのフォルダを音楽フォルダにする。ADR-139）
   */
  libraryFolders: MockLibraryFolder[];
  /** 読み込まないフォルダの追加で、選んだことにするフォルダ（undefinedは、曲のある最初のフォルダ） */
  exclusionFolder: string | null | undefined;
  /** ライブラリフォルダの場所の変更で、選んだことにするフォルダと、預かっている付け替え先 */
  relocationFolder: string | null;
  pendingRelocation: { folderId: string; path: string } | null;
  /** ライブラリの置き換えを確かめる間、預かっている音楽フォルダ（ADR-086） */
  pendingMusicFolder: string | null;
  /** 設定の「フォルダを変更...」で選んで、「適用」を待っているフォルダ（Rustの`PickedMusicFolder`） */
  pickedMusicFolder: string | null;
  /** バックアップの保存・復元で選んだことにするファイルと、預かっている復元するファイル */
  backupFile: string | null;
  pendingRestore: string | null;
  /** 自動のバックアップの、追加の保存先の状態と、選んだことにするフォルダ・作れない理由 */
  backupFolder: BackupFolderStatus;
  pickedBackupFolder: string | null;
  backupFolderProblem: BackupFolderProblem | null;
  /** 転送先デバイス（connectedは「接続されているか」。外れた状態も再現する） */
  syncDevices: MockSyncDevice[];
  isSyncRunning: boolean;
  /** 同期・タグの反映を実行中のデバイス（Rustの`DeviceSyncState`。タグの確認だけの間はnull） */
  syncingDeviceId: string | null;
  isSyncCancelled: boolean;
  /** 形式の変換の実行の状態（同時に実行できる変換は1つ）と、書き出すフォルダを選ぶダイアログの結果 */
  conversionJob: { running: boolean; cancelled: boolean };
  convertExportFolder: string | null;
  /** フォルダを選ぶダイアログ（フォルダのインポート・デバイスの登録・転送先の変更・音楽フォルダ）の結果 */
  folderResult: string | null;
  /** 音楽フォルダに新しく登録するフォルダで、見つかったことにする曲の数 */
  musicFolderFileCount: number;
  musicFolderFreeBytes: number;
  /** 実行中のファイルの整理と、その中止 */
  isOrganizing: boolean;
  organizeCancelled: boolean;
  /** 参照するかコピーするかを選ぶまで預かっている取り込み（Rustの`PendingImport`） */
  pendingImport: MockImportTargets | null;
  /**
   * 中止できる取り込み（インポートダイアログから始めたもの）を実行中か、中止を頼まれたか
   * （Rustの`ImportCancel`。音楽フォルダの変更など、ほかの取り込みは、中止の印を見ない）
   */
  importCancel: { active: boolean; requested: boolean };
  /** 音楽フォルダへコピーした曲（コピー先 → 元のファイル。同じファイルをもう一度取り込んだかの判定に使う） */
  copiedFrom: Map<string, string>;
  /** 書き出したファイルの場所（もう一度同じ場所へ書き出すと、同じ名前のファイルがあることになる） */
  exportedPaths: Set<string>;
  /** 音量の解析の実行の状態（同時に実行できる解析は1つ） */
  loudnessScan: { running: boolean; cancelled: boolean; current: number; total: number };
  /**
   * 曲の解析（テンポ・キー）の実行の状態と結果（Rustの`music_analysis`。曲のID → 結果。
   * nullは解析できなかった曲）
   */
  musicAnalysis: { running: boolean; cancelled: boolean };
  musicFeatures: Map<string, { bpm: number; key: number } | null>;
  /** 再生エンジン（音は鳴らさず、再生位置と曲の切り替わりを時計に合わせて進める） */
  playbackEngine: MockPlaybackEngine;
  /** オートプレイリストの、ランダムな並びの種（「選び直す」で変える） */
  shuffleSeed: number;
  /**
   * 再スキャンの進み具合を送る（実装は、追加・変更のあったファイルを読むたびに送る。モックは、
   * フォルダの最初の数曲を読んだことにして、進捗の表示を確かめられるようにする）
   * 中止できる再スキャン（設定の画面から始めたもの）を実行中か、中止を頼まれたか
   * （Rustの`RescanCancel`。場所の付け替えなど、ほかの再スキャンは、中止の印を見ない）
   */
  rescanCancel: { active: boolean; requested: boolean };
}

/** コピー済みの曲（トラックID → サイズ。最初の転送先デバイスに入れておくもの） */
const copiedTracks = (s: MockState, indexes: number[]) =>
  new Map(
    indexes.map((index) => {
      const track = s.tracks.find((t) => t.id === mockTrackId(index));
      return [mockTrackId(index), track?.fileSize ?? 0] as const;
    })
  );

/** コピー済みの曲の、その書式でのデバイス上の場所 */
const copiedPathsOf = (s: MockState, indexes: number[], template: string) =>
  new Map(
    indexes.flatMap((index) => {
      const track = s.tracks.find((t) => t.id === mockTrackId(index));
      return track ? [[track.id, devicePathOf(track, template)] as const] : [];
    })
  );

/** 最初の状態を作る（フィクスチャの曲・プレイリストなど） */
export function createMockState(options: MockBackendOptions): MockState {
  // 下で、宣言の順にすべての項目を入れる
  const s = { options } as MockState;
  s.sleep =
    options.sleep ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));
  s.tracks = [...createFixtureTracks(), ...createBulkTracks(options.extraTrackCount ?? 0)];
  s.playlists = createFixturePlaylists();
  s.smartPlaylists = createFixtureSmartPlaylists();
  s.playlistFolders = createFixturePlaylistFolders();
  s.miniPlayerWindow = { enabled: false, alwaysOnTop: false };
  s.favoritedAt = new Map(
    s.tracks.filter((track) => track.isFavorite).map((track) => [track.id, track.createdAt])
  );
  s.playHistory = createFixturePlayHistory(s.tracks, Date.now());
  s.removedTracks = [];
  s.nowPlaying = null;
  s.fileOnlyTags = new Map<string, Metadata>();
  s.tagWrites = [];
  s.m3uImportMode = 'partial';
  s.fileImportMode = 'pick';
  s.openedFiles = { tracks: [], errors: [] };
  s.startupNotices = [];
  s.embeddedArt = new Map<string, number | null>();
  s.albumArtPickMode = 'pick';
  s.pickedArtCount = 0;
  s.pendingArt = null;
  s.editorTrackIds = [];
  s.editorSequence = [];
  s.playbackState = EMPTY_PLAYBACK_STATE;
  try {
    const stored = options.storage?.getItem(PLAYBACK_STATE_KEY);
    if (stored) s.playbackState = { ...EMPTY_PLAYBACK_STATE, ...JSON.parse(stored) };
  } catch {
    s.playbackState = EMPTY_PLAYBACK_STATE;
  }
  try {
    s.resumePositions = JSON.parse(options.storage?.getItem(RESUME_POSITIONS_KEY) ?? '[]');
  } catch {
    s.resumePositions = [];
  }
  s.settings = {
    language: 'ja',
    startupPage: 'lastOpened',
    theme: 'dark',
    accentColor: DEFAULT_ACCENT_COLOR,
    volumeNormalizationEnabled: false,
    volumeNormalization: 'auto',
    normalizationPreampDb: 0,
    normalizationUntaggedPreampDb: 0,
    normalizationPreventClipping: true,
    gaplessPlayback: true,
    resumeLongTracks: true,
    crossfadeEnabled: false,
    crossfadeSeconds: DEFAULT_CROSSFADE_SECONDS,
    crossfadeSkipAlbumTracks: true,
    crossfeedEnabled: false,
    crossfeedLevel: 'medium',
    outputDeviceId: null,
    watchLibraryFolders: true,
    libraryScanIntervalMinutes: 0,
    hiddenSidebarItems: [],
    autoDj: false,
    autoDjPlaylistId: null,
    aiShuffleMode: 'similar',
    stayInMenuBar: false,
    globalShortcuts: false,
    globalShortcutKeys: [
      { action: 'toggle', shortcut: 'control+alt+KeyP' },
      { action: 'next', shortcut: 'control+alt+Period' },
      { action: 'previous', shortcut: 'control+alt+Comma' }
    ],
    notifyTrackChange: false,
    musicFolderTemplate: DEFAULT_MUSIC_FOLDER_TEMPLATE,
    copyToMusicFolder: true,
    keepMusicFolderOrganized: false,
    autoBackup: true
  };
  s.libraryFolders = [
    {
      id: crypto.randomUUID(),
      path: SYSTEM_MUSIC_FOLDER,
      exists: true,
      addedAt: '2026-01-01T00:00:00.000Z',
      lastScannedAt: '2026-01-01T00:00:00.000Z',
      exclusions: [
        { id: crypto.randomUUID(), path: 'Music' },
        { id: crypto.randomUUID(), path: 'MusicBee' }
      ],
      isMusicFolder: true,
      isNetwork: false
    },
    {
      id: crypto.randomUUID(),
      path: '/Volumes/External/Music',
      exists: false,
      addedAt: '2026-01-02T00:00:00.000Z',
      lastScannedAt: null,
      exclusions: [],
      isMusicFolder: false,
      isNetwork: false
    }
  ];
  s.exclusionFolder = undefined;
  s.relocationFolder = DEFAULT_RELOCATION_FOLDER;
  s.pendingRelocation = null;
  s.pendingMusicFolder = null;
  s.pickedMusicFolder = null;
  s.backupFile = DEFAULT_BACKUP_FILE;
  s.pendingRestore = null;
  s.backupFolder = { folder: null, lastBackupAt: null, isRunning: false, failure: null };
  s.pickedBackupFolder = DEFAULT_BACKUP_FOLDER;
  s.backupFolderProblem = null;
  s.syncDevices = [
    {
      id: crypto.randomUUID(),
      name: 'SDカード',
      path: '/Volumes/SDCARD',
      syncAll: false,
      playlistIds: [mockPlaylistId(1)],
      smartPlaylistIds: [],
      removeUnselected: true,
      // 配置の書式を、曲のアーティストで分ける書式に変えたデバイス
      pathTemplate: '%artist%/%album%/[%disc%-]%track% %title%',
      copyExtras: true,
      transcode: { mode: 'off', bitrateKbps: 256 },
      playlistFormat: 'm3u8',
      connected: true,
      createdAt: '2026-01-03T00:00:00.000Z',
      lastSyncedAt: '2026-01-04T00:00:00.000Z',
      totalBytes: 32 * GIB,
      otherUsedBytes: 20 * GIB,
      // プレイリストの5曲のうち2曲と、プレイリストから外した1曲がコピー済み
      copied: copiedTracks(s, [7, 8, 2]),
      copiedPaths: copiedPathsOf(s, [7, 8, 2], '%artist%/%album%/[%disc%-]%track% %title%'),
      // コピー済みの曲のタグが、デバイス側で変えられている（2は、この同期で削除される曲）
      tagEdits: new Map([
        [mockTrackId(7), { tags: { genre: 'Night Drive', comment: '車で聴く' }, rating: 9 }],
        [mockTrackId(8), { tags: { title: 'Renamed on the Device' }, libraryChanged: true }],
        [mockTrackId(2), { tags: { year: 2001, releaseDate: '2001-07-20', trackNumber: null } }]
      ])
    },
    {
      id: crypto.randomUUID(),
      name: 'Walkman',
      path: '/Volumes/WALKMAN',
      syncAll: true,
      playlistIds: [],
      smartPlaylistIds: [],
      removeUnselected: true,
      pathTemplate: DEFAULT_DEVICE_TEMPLATE,
      copyExtras: true,
      transcode: { mode: 'off', bitrateKbps: 256 },
      playlistFormat: 'm3u8',
      connected: false,
      createdAt: '2026-01-02T00:00:00.000Z',
      lastSyncedAt: null,
      totalBytes: 16 * GIB,
      otherUsedBytes: 0,
      copied: new Map(),
      copiedPaths: new Map(),
      tagEdits: new Map()
    }
  ];
  s.isSyncRunning = false;
  s.syncingDeviceId = null;
  s.isSyncCancelled = false;
  s.conversionJob = { running: false, cancelled: false };
  s.convertExportFolder = '/Users/mock/Export';
  s.folderResult = DEFAULT_FOLDER_RESULT;
  s.musicFolderFileCount = IMPORT_FILE_COUNT;
  s.musicFolderFreeBytes = MUSIC_FOLDER_FREE_BYTES;
  s.isOrganizing = false;
  s.organizeCancelled = false;
  s.pendingImport = null;
  s.importCancel = { active: false, requested: false };
  s.copiedFrom = new Map<string, string>();
  s.exportedPaths = new Set<string>();
  s.loudnessScan = { running: false, cancelled: false, current: 0, total: 0 };
  s.musicAnalysis = { running: false, cancelled: false };
  s.musicFeatures = new Map<string, { bpm: number; key: number } | null>();
  s.playbackEngine = createMockPlaybackEngine({
    emit: (event) => options.emit('playbackEvent', event),
    crossfadeSeconds: () => (s.settings.crossfadeEnabled ? s.settings.crossfadeSeconds : 0),
    durationOf: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(s, trackId);
      if (track.isMissing) fail('NOT_FOUND', `ファイルが見つかりません: ${track.filePath}`);
      return track.duration;
    }
  });
  s.shuffleSeed = 1;
  s.rescanCancel = { active: false, requested: false };
  return s;
}
