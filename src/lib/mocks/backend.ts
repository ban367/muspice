/**
 * ブラウザモック用のインメモリバックエンド
 *
 * Rust側のコマンド（`src-tauri/src/commands/`）の振る舞いを、フィクスチャを使って
 * メモリ上で再現する。並び順・バリデーション・エラーコード・検索の一致の仕方は実装に
 * 合わせているが、ファイルI/O（タグ書き込み・ファイル削除）は簡略化・省略している。
 *
 * ハンドラ表の型は`bindings.ts`の`commands`から導出しているため、Rust側でコマンドが
 * 追加・変更されてバインディングが再生成されると、ここが型エラーになり追随が必要になる。
 * 送るイベントも、名前（`events`のキー）と内容の型を`bindings.ts`の`events`から導出している。
 */
import {
  DEFAULT_ACCENT_COLOR,
  DEFAULT_DEVICE_TEMPLATE,
  DEVICE_MUSIC_DIR,
  DEFAULT_MUSIC_FOLDER_TEMPLATE,
  AAC_BITRATES_KBPS,
  LIBRARY_SCAN_INTERVALS,
  MAX_CROSSFADE_SECONDS,
  MIN_CROSSFADE_SECONDS,
  DEFAULT_CROSSFADE_SECONDS,
  MAX_NORMALIZATION_PREAMP_DB,
  type commands,
  type events
} from '#lib/bindings.js';
import type {
  AlbumArtInfo,
  AlbumGroup,
  AlbumSummary,
  AppError,
  ArtistSummary,
  BulkUpdateResult,
  ConvertEntry,
  ConvertFormat,
  ConvertOptions,
  ConvertResult,
  DeviceSyncPlan,
  DeviceSyncResult,
  DuplicateAction,
  FolderImportMode,
  FolderRelocation,
  GenreSummary,
  ImportOutcome,
  KeepOrganizedResult,
  ImportResult,
  LibraryFolder,
  LoudnessScanResult,
  MusicAnalysisStatus,
  Metadata,
  MusicFolderChange,
  MusicFolderSource,
  NotCopied,
  NowPlayingUpdate,
  OrganizeDestination,
  PendingFolderImport,
  PlayHistoryEntry,
  Playlist,
  PlaylistFolder,
  RemovedTrack,
  RescanResult,
  Settings,
  SmartPlaylist,
  SmartRules,
  StartupNotice,
  SyncDevice,
  Track
} from '#lib/types/models.js';
import {
  ALBUMS_WITHOUT_ART,
  ALBUMS_WITH_FOLDER_ART,
  createBulkTracks,
  createFixturePlayHistory,
  FIXTURE_EMBEDDED_LYRICS,
  FIXTURE_LRC_FILES,
  createFixturePlaylistFolders,
  createFixturePlaylists,
  createFixtureSmartPlaylists,
  createFixtureTracks,
  fileFormatName,
  mockPlaylistId,
  mockTrackId
} from './fixtures';
import { matchesSearchTerms, normalizeSearchText, searchTerms } from '#lib/utils/searchText.js';
import { groupArtist, VARIOUS_ARTISTS } from '#lib/utils/albumKey.js';
import { groupArtistSortName } from '#lib/utils/nameSort.js';
import {
  countSmartPlaylistTracks,
  findSmartPlaylistTracks,
  smartRulesError,
  type SmartPlaylistContext
} from './smartPlaylist.js';
import { shortcutKeyNames } from '#lib/utils/globalShortcut.js';
import type { GlobalShortcutAction } from '#lib/types/models.js';
import { createAlbumArt } from './media';
import { organizedRelativePath, parseOrganizeTemplate, planOrganize } from './fileOrganize';
import { createMockPlaybackEngine, MOCK_OUTPUT_DEVICES } from './playbackEngine';
import { MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED } from '#lib/stores/playbackAids.svelte.js';
import { hasValue, listedArtists, splitValues, VALUE_SEPARATOR } from '#lib/utils/multiValue.js';

type Commands = typeof commands;
type CommandName = keyof Commands;

type Events = typeof events;
/** バックエンドが送るイベント（`bindings.ts`の`events`のキー） */
export type MockEventName = keyof Events;
/** イベントの内容（`events.xxx.listen()`のコールバックが受け取る`payload`の型） */
export type MockEventPayload<K extends MockEventName> = Parameters<
  Parameters<Events[K]['listen']>[0]
>[0]['payload'];

/**
 * イベントの、IPCで送る名前（`bindings.ts`の`makeEvent`に渡している名前と同じ）
 *
 * `satisfies`で、`events`のすべてのキーがあることを確かめる（名前が合っているかは、テストで確かめる）。
 */
export const MOCK_EVENT_NAMES = {
  clearPlayQueue: 'clear-play-queue',
  convertProgress: 'convert-progress',
  deviceSyncProgress: 'device-sync-progress',
  importFilesRequested: 'import-files-requested',
  importProgress: 'import-progress',
  libraryChanged: 'library-changed',
  libraryScanProgress: 'library-scan-progress',
  loudnessScanFinished: 'loudness-scan-finished',
  loudnessScanProgress: 'loudness-scan-progress',
  menuCommand: 'menu-command',
  musicAnalysisProgress: 'music-analysis-progress',
  openImportDialog: 'open-import-dialog',
  organizeProgress: 'organize-progress',
  playbackControl: 'playback-control',
  playbackEvent: 'playback-event',
  settingsChanged: 'settings-changed',
  showAboutDialog: 'show-about-dialog',
  toggleMiniPlayer: 'toggle-mini-player',
  toggleSidebar: 'toggle-sidebar',
  trackEditorChanged: 'track-editor-changed',
  tracksEdited: 'tracks-edited',
  tracksOpened: 'tracks-opened'
} as const satisfies Record<MockEventName, string>;
type CommandResult<K extends CommandName> = Awaited<ReturnType<Commands[K]>>;

/** `bindings.ts`の全コマンドを、同じ引数・戻り値で実装するハンドラ表 */
type MockCommandHandlers = {
  [K in CommandName]: (
    ...args: Parameters<Commands[K]>
  ) => CommandResult<K> | Promise<CommandResult<K>>;
};

export interface MockBackendOptions {
  /**
   * バックエンドからのイベント送信（`importProgress`など。IPCで送る名前は`MOCK_EVENT_NAMES`）
   *
   * 名前と内容は`bindings.ts`の`events`の型で決まるため、Rust側でイベントの名前・項目を変えると、
   * ここが型エラーになる。
   */
  emit: <K extends MockEventName>(event: K, payload: MockEventPayload<K>) => void;
  /** インポート進捗を目視できるようにするための待機。テストでは即時解決に差し替える */
  sleep?: (ms: number) => Promise<void>;
  /** フィクスチャに加えて生成するトラックの数（数万曲のライブラリでの動作確認用） */
  extraTrackCount?: number;
  /**
   * 再生状態（音量・再生キューなど）の保存先。渡すと、再読み込みの後も復元できる
   * （ブラウザでは`sessionStorage`を渡す。省略時は、メモリ上にだけ持つ）
   */
  storage?: Pick<Storage, 'getItem' | 'setItem'>;
  /**
   * 曲の情報の編集画面のウィンドウを開く（`openTrackEditor`。ブラウザでは、別のウィンドウで
   * `/track-editor`を開く。編集する曲は`storage`で渡す）
   */
  openWindow?: (path: string) => void;
}

/** M3Uの読み込みで、選んだことにするファイル */
export type MockM3uImportMode = 'partial' | 'clean' | 'cancel';

/** アルバムアートの画像を選ぶ（`pickAlbumArt`）時に、選んだことにする画像 */
export type MockAlbumArtPickMode = 'pick' | 'cancel' | 'tooLarge';

export interface MockBackend {
  /** IPCのコマンド名（snake_case）と引数オブジェクトでコマンドを実行する */
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
  /**
   * OSのNow Playingへ伝えたことになっている内容（`setNowPlaying`で最後に受け取ったもの）
   *
   * ブラウザにはOSの表示がないため、フロントエンドが伝えた内容をここで確認する。
   */
  nowPlaying(): NowPlayingUpdate | null;
  /**
   * M3Uの読み込み（`importM3uPlaylists`）で、選んだことにするファイルを切り替える
   *
   * - `partial`（既定）: 対応が付かない行・重複のある1つのファイル
   * - `clean`: すべての行に対応する曲がある1つのファイル
   * - `cancel`: ファイルを選ばなかった
   */
  setM3uImportMode(mode: MockM3uImportMode): void;
  /**
   * アルバムアートの画像を選ぶ（`pickAlbumArt`）時に、選んだことにする画像を切り替える
   *
   * - `pick`（既定）: 埋め込める画像（選ぶたびに、違う色の画像になる）
   * - `cancel`: 画像を選ばなかった
   * - `tooLarge`: 大きすぎる画像
   */
  setAlbumArtPickMode(mode: MockAlbumArtPickMode): void;
  /**
   * ミニプレーヤー（メインウィンドウの小さな表示）にしていることになっているか
   *
   * ブラウザではウィンドウの大きさを変えられないため、`setMiniPlayer`で受け取った内容をここで確認する。
   */
  miniPlayer(): { enabled: boolean; alwaysOnTop: boolean };
  /**
   * ファイルを選ぶインポート（`importFiles`）で、ファイルを選んだことにするかを切り替える
   *
   * - `pick`（既定）: 2つの音楽ファイルを選んだ
   * - `cancel`: 選ばずに閉じた
   */
  setFileImportMode(mode: MockFileImportMode): void;
  /**
   * Finderの「このアプリで開く」で、音楽ファイルが開かれたことにする
   *
   * 実装と同じく、ライブラリへインポートしてから`tracks-opened`を送る（曲は`takeOpenedFiles`で渡す）。
   * @param fileNames - 開かれたファイルの名前（音楽ファイルでないものは、エラーとして渡す）
   */
  openFiles(fileNames: string[]): void;
  /**
   * 重複した曲を、ライブラリに足す（重複した曲の画面と、ファイルの整理の確認用）
   *
   * ライブラリフォルダの中の`Downloads`に、今ある曲と同じタイトル・アーティストの曲を足す
   * （整理すると、移動先に同じ名前のファイルがある曲・同じ移動先になる曲が出る）。
   */
  addDuplicateTracks(): void;
  /**
   * CUEシートの曲（アルバム1ファイルの中の3曲）を、ライブラリに足す（ADR-123。一覧と、ファイルを
   * 書き換える操作を断ることの確認用）
   */
  addCueAlbum(): void;
  /**
   * 形式の変換で、書き出すフォルダを選ぶダイアログの結果を切り替える（nullは、選ばなかった）
   *
   * 既定は`/Users/mock/Export`。
   */
  setConvertExportFolder(path: string | null): void;
  /**
   * 読み込まないフォルダの追加（`addLibraryFolderExclusion`）で、ダイアログで選んだことにするフォルダを
   * 切り替える（絶対パス。nullは、選ばなかった）
   *
   * 切り替えるまでは、ライブラリフォルダの中で曲のある、まだ読み込まないフォルダにしていない
   * 最初のフォルダ（アーティストのフォルダ）を選んだことにする（中の曲を外すかの確認が出る）。
   */
  setExclusionFolder(path: string | null): void;
  /**
   * ライブラリフォルダの場所の変更（`planLibraryFolderRelocation`）で、ダイアログで選んだことにする
   * フォルダを切り替える（絶対パス。nullは、選ばなかった）
   *
   * 既定は`/Volumes/Backup/Music`（どのライブラリフォルダとも重ならない）。実ファイルは存在しないため、
   * 見つからない曲のほかは、新しい場所でファイルが見つかったことにする。
   */
  setRelocationFolder(path: string | null): void;
  /**
   * バックアップの保存（`exportLibraryBackup`）の保存先と、復元（`planLibraryRestore`）で選ぶファイルを
   * 切り替える（絶対パス。nullは、選ばなかった）
   *
   * 既定は`/Users/demo/Documents/Muspice Backup.muspicebackup`。実ファイルは存在しないため、復元では、
   * 今のライブラリと同じ内容のバックアップを選んだことにする（拡張子が`.muspicebackup`・`.db`でなければ
   * Muspiceのバックアップではない、名前に`damaged`・`newer`を含めば壊れている・新しい版のもの）。
   */
  setBackupFile(path: string | null): void;
  /**
   * フォルダのインポート・転送先デバイスの登録・転送先の変更で、フォルダを選ぶダイアログ
   * （Rust側が開く）で選んだことにするフォルダを切り替える（nullは、選ばずに閉じた）
   *
   * 既定は`/Users/demo/Music/Mock Import`（ライブラリフォルダの中のため、転送先デバイスの
   * 追加を確かめる時は、ライブラリの外のフォルダ（例: `/Volumes/NEW_SD`）にする）。
   */
  setFolderResult(path: string | null): void;
  /**
   * 音楽フォルダに、新しく登録するフォルダを選んだ時（`setMusicFolder`）に、見つかったことにする
   * 曲の数を切り替える（0は、空のフォルダ）
   *
   * 既定はフォルダのインポートと同じ数。
   */
  setMusicFolderFileCount(count: number): void;
  /**
   * 登録済みのライブラリフォルダに、音楽フォルダの印だけを付ける（ライブラリを置き換えない）
   *
   * 音楽フォルダを設定した後に、ほかのフォルダを参照で取り込んだ状態（音楽フォルダの外にも曲がある
   * ライブラリ）を作る。音楽フォルダを選ぶ操作（`setMusicFolder`）は、外に曲があると置き換えの確認に
   * なるため、整理・コピー・外の曲の印の確認はこれで用意する。
   */
  markMusicFolder(path: string): void;
  /**
   * 音楽フォルダの印を外す（起動時に、既定の音楽フォルダを用意できなかった状態。ADR-139）
   *
   * アプリは音楽フォルダがない状態を起こさないが、用意できなかった時の画面と処理の確認に使う。
   */
  clearMusicFolder(): void;
  /**
   * 音楽フォルダのドライブの空き容量（バイト）を切り替える（取り込む曲のコピーで、空き容量が足りない
   * 場合の確認用）
   *
   * 既定は`MUSIC_FOLDER_FREE_BYTES`。
   */
  setMusicFolderFreeBytes(bytes: number): void;
  /**
   * 起動の途中で起きた問題の知らせ（ADR-088）を用意する（次に読み込んだ時の`takeStartupNotices`で渡す）
   *
   * 画面は起動した時にだけ受け取るため、用意した後に`showStartupNotices`（`#lib/stores/startupNotices`）を
   * 呼んで確かめる。既定は、知らせなし。
   */
  setStartupNotices(notices: StartupNotice[]): void;
  /** `albumart`プロトコルの代わりに、トラックのアルバムアートをdata URLで返す（アートがなければnull） */
  albumArtUrl(trackId: string): string | null;
}

/** ファイルを選ぶインポートで、選んだことにする内容 */
export type MockFileImportMode = 'pick' | 'cancel';

/** 取り込む対象（音楽ファイルは、あることにするフォルダと名前。フォルダはパス） */
interface MockImportTargets {
  files: { folder: string; fileName: string }[];
  folders: string[];
}

/** モックのライブラリフォルダ（曲数は、曲の一覧から数える。読み込まないフォルダは相対パス） */
type MockLibraryFolder = Omit<LibraryFolder, 'trackCount' | 'exclusions'> & {
  exclusions: { id: string; path: string }[];
};

/** インポートできる音楽ファイルの拡張子（Rustの`SUPPORTED_EXTENSIONS`と同じ） */
const AUDIO_EXTENSIONS = [
  'mp3',
  'flac',
  'wav',
  'm4a',
  'aac',
  'mp2',
  'aiff',
  'aif',
  'ogg',
  'opus',
  'wv',
  'ape'
];
/** フォルダを選ぶダイアログで、既定で選んだことにするフォルダ（`setFolderResult`で切り替える） */
const DEFAULT_FOLDER_RESULT = '/Users/demo/Music/Mock Import';
/** ライブラリフォルダの場所の変更で、既定で選んだことにするフォルダ（`setRelocationFolder`で切り替える） */
const DEFAULT_RELOCATION_FOLDER = '/Volumes/Backup/Music';
/** バックアップの保存・復元で、既定で選んだことにするファイル（`setBackupFile`で切り替える） */
const DEFAULT_BACKUP_FILE = '/Users/demo/Documents/Muspice Backup.muspicebackup';
/** ファイルを選ぶインポートで、選んだことにするファイル（フォルダと名前） */
const PICKED_FILES_FOLDER = '/Users/mock/Downloads';
const PICKED_FILE_NAMES = ['Picked Song A.flac', 'Picked Song B.mp3'];
/** ウィンドウへのドロップ・「このアプリで開く」で渡されたファイルが、あることにするフォルダ */
const DROPPED_FILES_FOLDER = '/Users/mock/Desktop';

/** インポート時に「見つかった」ことにするファイル数 */
const IMPORT_FILE_COUNT = 6;
/** 音楽フォルダのドライブの、既定の空き容量（バイト） */
const MUSIC_FOLDER_FREE_BYTES = 200 * 1024 ** 3;
/** コピーの後に残す、音楽フォルダのドライブの空き容量（Rustの`SPACE_MARGIN_BYTES`と同じ） */
const COPY_SPACE_MARGIN_BYTES = 64 * 1024 ** 2;
/** OSの音楽フォルダ（Rustの`audio_dir`の代わり。ライブラリフォルダとして登録してある。既定の音楽
 * フォルダは、この中に作る） */
const SYSTEM_MUSIC_FOLDER = '/Users/demo/Music';
/** 既定の音楽フォルダ（OSの音楽フォルダの中の`Muspice`。ADR-083） */
const DEFAULT_MUSIC_FOLDER = `${SYSTEM_MUSIC_FOLDER}/Muspice`;
/** 音楽フォルダの書式の例に出す曲の数（Rustの`TEMPLATE_EXAMPLE_COUNT`と同じ） */
const TEMPLATE_EXAMPLE_COUNT = 5;
/** インポートの1ファイルあたりの処理時間（進捗表示の確認用） */
const IMPORT_STEP_MS = 150;
/** 再スキャン・場所の付け替えで、読み込んだことにするファイルの数（進捗表示の確認用） */
const RESCAN_PROGRESS_STEPS = 5;
/** ファイルの整理の1曲あたりの処理時間（進捗表示・中止の確認用） */
const ORGANIZE_STEP_MS = 200;
const DEFAULT_STATS_LIMIT = 50;
/** イコライザのバンドの数（Rustの`EQ_BANDS`と同じ） */
const EQ_BAND_COUNT = 10;
/** デバイスへの同期の1曲あたりの処理時間（進捗表示の確認用） */
const SYNC_STEP_MS = 300;

/** 形式の変換で、1曲にかかることにする時間（進捗と中断を目視できるようにする） */
const CONVERT_STEP_MS = 300;

/** 変換後のファイルの拡張子と、ビットレート（kbps。AACは、指定した値） */
const CONVERT_OUTPUTS: Record<ConvertFormat, { extension: string; bitrate: number | null }> = {
  aac: { extension: 'm4a', bitrate: null },
  alac: { extension: 'm4a', bitrate: 900 },
  flac: { extension: 'flac', bitrate: 900 },
  wav: { extension: 'wav', bitrate: 1411 },
  aiff: { extension: 'aiff', bitrate: 1411 }
};

/** 可逆の形式の拡張子（`m4a`は、ビットレートから決める） */
const LOSSLESS_EXTENSIONS = ['flac', 'wav', 'aiff', 'aif', 'wv', 'ape'];

/** 音量の解析で、1曲を読むのにかかることにする時間（進捗と中断を目視できるようにする） */
const LOUDNESS_SCAN_STEP_MS = 250;
/** 曲の解析（テンポ・キー）で、1曲の解析にかける時間（ms） */
const MUSIC_ANALYSIS_STEP_MS = 400;
/** 曲の解析で、AVFoundationが読めない（解析できない）ことにする形式（Rustでは、開けずに記録する） */
const MUSIC_ANALYSIS_UNSUPPORTED_FORMATS = ['ogg', 'opus', 'wv', 'ape'];
/** AIシャッフルの候補にする、選び方に合う上位の曲の数（Rustの`ai_shuffle::CANDIDATE_LIMIT`） */
const AI_SHUFFLE_CANDIDATE_LIMIT = 20;
/** 空き容量の判定で残しておく容量（Rustの`SPACE_MARGIN_BYTES`と同じ） */
const SYNC_SPACE_MARGIN_BYTES = 1024 * 1024;
const GIB = 1024 ** 3;

/** 転送先デバイス（一覧表示用の値のうち、容量は状態から計算する） */
interface MockSyncDevice extends Omit<SyncDevice, 'freeBytes' | 'totalBytes' | 'ejectable'> {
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
}

/**
 * 曲のデバイス上の配置（Rustの`device_sync::track_relative_path`。必ず`Music`フォルダの中に置き、
 * その中を書式で決める。書式はファイルの整理と同じ書き方で、拡張子は小文字にする。ADR-135）
 */
function devicePathOf(track: Track, template: string, transcode = false): string {
  const extension = transcode ? '.m4a' : /\.[A-Za-z0-9]+$/.exec(track.filePath)?.[0].toLowerCase();
  return `${DEVICE_MUSIC_DIR}/${organizedRelativePath(parseOrganizeTemplate(template), track, extension)}`;
}

/** グローバルホットキーの操作（Rustの`GlobalShortcutAction::ALL`と同じ順） */
const GLOBAL_SHORTCUT_ACTIONS: GlobalShortcutAction[] = [
  'toggle',
  'next',
  'previous',
  'volumeUp',
  'volumeDown',
  'toggleMute'
];

/** 再生状態を保存するキー（`storage`を渡した場合） */
const PLAYBACK_STATE_KEY = 'muspice-mock:playback-state';
/** 編集画面で扱う曲（`openTrackEditor`で預け、`getTrackEditorTracks`で受け取る）の保存先のキー */
const TRACK_EDITOR_KEY = 'muspice-mock:track-editor';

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

/** IPCのコマンド名（`get_all_tracks`）を`commands`のキー（`getAllTracks`）へ変換する */
export function toCommandName(cmd: string): string {
  return cmd.replace(/_([a-z])/g, (_, char: string) => char.toUpperCase());
}

/** Rust側の`AppError`と同じ`{ code, message }`形式でrejectする */
function fail(code: AppError['code'], message: string): never {
  const error: AppError = { code, message };
  throw error;
}

// ---- バリデーション（src-tauri/src/validation.rs・metadata.rsに対応） ----

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function validateTrackId(id: string): void {
  if (!id) fail('VALIDATION', 'トラックIDが空です');
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なトラックID形式です');
}

function validatePlaylistId(id: string): void {
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なプレイリストID形式です');
}

/**
 * 転送先のフォルダから、デバイス名を決める（決められなければnull。Rustの`suggest_device_name`と同じ）
 *
 * 取り外せるドライブ（`/Volumes/名前`・`/media/ユーザー/名前`・`/run/media/ユーザー/名前`）の
 * 中ならドライブの名前、それ以外はフォルダの名前にする。
 */
function suggestDeviceName(folderPath: string): string | null {
  // Windowsのドライブ（`E:`）は、名前にしない
  const segments = folderPath.split(/[\\/]/).filter((s) => s && !/^[a-zA-Z]:$/.test(s));
  let name = segments.at(-1);
  if (segments[0] === 'Volumes' && segments.length >= 2) name = segments[1];
  else if (segments[0] === 'media' && segments.length >= 3) name = segments[2];
  else if (segments[0] === 'run' && segments[1] === 'media' && segments.length >= 4) {
    name = segments[3];
  }
  const cleaned = [...(name ?? '').replace(/\p{Cc}/gu, '')].slice(0, 100).join('').trim();
  return cleaned || null;
}

function validatePlaylistName(name: string): void {
  if (!name.trim()) fail('VALIDATION', 'プレイリスト名を入力してください');
  if ([...name].length > 100) fail('VALIDATION', 'プレイリスト名は100文字以内で入力してください');
  if (/[<>:"/\\|?*]/.test(name)) {
    fail('VALIDATION', 'プレイリスト名に使用できない文字が含まれています');
  }
  if (name.includes('\0')) fail('VALIDATION', '不正なプレイリスト名: Null文字が含まれています');
}

function validateMetadata(metadata: Metadata): void {
  const { year } = metadata;
  if (year != null && (year < 1000 || year > 9999)) {
    fail('VALIDATION', '年は1000から9999の範囲で指定してください');
  }
  const numbers: [number | null | undefined, string][] = [
    [metadata.trackNumber, 'トラック番号'],
    [metadata.trackTotal, 'トラックの総数'],
    [metadata.discNumber, 'ディスク番号'],
    [metadata.discTotal, 'ディスクの総数'],
    [metadata.bpm, 'BPM']
  ];
  for (const [value, name] of numbers) {
    if (value != null && (value < 1 || value > 999)) {
      fail('VALIDATION', `${name}は1から999の範囲で指定してください`);
    }
  }
}

/** 文字列の項目の長さの上限（文字数。Rustの`validate_metadata_input`と同じ） */
const METADATA_TEXT_LIMITS: [keyof Metadata, string, number][] = [
  ['title', 'タイトル', 255],
  ['artist', 'アーティスト', 255],
  ['album', 'アルバム', 255],
  ['genre', 'ジャンル', 100],
  ['albumArtist', 'アルバムアーティスト', 255],
  ['composer', '作曲者', 255],
  ['grouping', 'グループ', 255],
  ['comment', 'コメント', 2000],
  ['lyrics', '歌詞', 50000],
  ['titleSort', 'タイトルの読み', 255],
  ['artistSort', 'アーティストの読み', 255],
  ['albumSort', 'アルバムの読み', 255],
  ['albumArtistSort', 'アルバムアーティストの読み', 255]
];

function validateMetadataInput(metadata: Metadata): void {
  validateMetadata(metadata);
  for (const [field, name, limit] of METADATA_TEXT_LIMITS) {
    const value = metadata[field];
    const length = typeof value === 'string' ? [...value].length : 0;
    if (length > limit) {
      fail('VALIDATION', `${name}は${limit}文字以内で入力してください（現在: ${length}文字）`);
    }
  }
}

// ---- 並び替え・グループ化（src-tauri/src/repository.rsに対応） ----

type SortKey = string | number | null;

/** SQLiteの`ORDER BY ... ASC`と同様に、NULLを先頭にして昇順比較する */
function compareAsc(a: SortKey, b: SortKey): number {
  if (a === b) return 0;
  if (a === null) return -1;
  if (b === null) return 1;
  return a < b ? -1 : 1;
}

function orderBy<T>(...keys: ((item: T) => SortKey)[]): (a: T, b: T) => number {
  return (a, b) => {
    for (const key of keys) {
      const result = compareAsc(key(a), key(b));
      if (result !== 0) return result;
    }
    return 0;
  };
}

/** 一覧を並べる時に比べる文字列（並び順に使う値。なければ名前。Rustの`sort_key`と同じ） */
const sortKeyOf = (item: { name: string; sortName?: string | null }) =>
  normalizeSearchText(item.sortName ?? item.name);

const bySortName = (
  a: { name: string; sortName?: string | null },
  b: { name: string; sortName?: string | null }
) => compareAsc(sortKeyOf(a), sortKeyOf(b));

/** 出現順を保ったままグループ化する */
function groupBy<T>(items: T[], key: (item: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const name = key(item);
    const group = groups.get(name);
    if (group) {
      group.push(item);
    } else {
      groups.set(name, [item]);
    }
  }
  return groups;
}

/** アーティストの詳細で、アルバムのない曲をまとめるアルバムの名前（Rustの`UNKNOWN_ALBUM`と同じ） */
const UNKNOWN_ALBUM = '不明なアルバム';

/** まとめたアーティストの、並び順に使う値（Rustの`ALBUM_ARTIST_SORT`と同じ） */
const groupArtistSort = (track: Track) => groupArtistSortName(track);

/** 曲のアーティストより先に使う、まとめるアルバムアーティスト（Rustの`GROUP_ALBUM_ARTIST`と同じ） */
const groupAlbumArtist = (track: Track) =>
  track.albumArtist ?? (track.compilation ? VARIOUS_ARTISTS : null);

/**
 * 一覧でまとめるアーティスト（`name`）の、並び順に使う値
 *
 * 曲のアーティストが複数ある曲は、読みも同じ数だけ区切って書かれている場合に、順に対応させる
 * （Rustの`find_artist_summaries`と同じ）。
 */
function listedArtistSort(track: Track, name: string): string | null {
  if (groupAlbumArtist(track) !== null) return groupArtistSort(track);
  const names = splitValues(track.artist);
  const sortNames = splitValues(track.sortTags.artist);
  return sortNames.length === names.length ? (sortNames[names.indexOf(name)] ?? null) : null;
}

/** 並び順に使う値のうち、最初に見つかったもの（なければnull） */
const firstSortName = (tracks: Track[], pick: (track: Track) => string | null) =>
  tracks.map(pick).find((value) => value !== null) ?? null;

/** アルバムの中の曲の並び（ディスク番号 → トラック番号 → タイトル。Rustの`ALBUM_TRACK_ORDER`と同じ） */
const albumTrackOrder: ((track: Track) => SortKey)[] = [
  (t) => t.discNumber ?? 1,
  (t) => t.trackNumber,
  (t) => t.title
];

function sumDuration(tracks: Track[]): number {
  return tracks.reduce((total, track) => total + (track.duration ?? 0), 0);
}

function toAlbumSummary(name: string, artist: string | null, tracks: Track[]): AlbumSummary {
  return {
    name,
    sortName: firstSortName(tracks, (track) => track.sortTags.album),
    artist,
    artistSortName: firstSortName(tracks, groupArtistSort),
    trackCount: tracks.length,
    totalDuration: sumDuration(tracks),
    representativeTrackId: tracks[0]?.id ?? ''
  };
}

/**
 * 曲を、アルバムごとにまとめる（アルバム名の順。Rustの`group_album_tracks`と同じ）
 *
 * アルバムのない曲は、`UNKNOWN_ALBUM`という名前のアルバムにまとめる。
 */
function toAlbumGroups(items: Track[]): AlbumGroup[] {
  const sorted = [...items].sort(
    orderBy((t) => t.album ?? UNKNOWN_ALBUM, groupArtist, ...albumTrackOrder)
  );
  const keyOf = (track: Track) =>
    JSON.stringify([track.album ?? UNKNOWN_ALBUM, groupArtist(track)]);
  return [...groupBy(sorted, keyOf)]
    .map(([, albumTracks]): AlbumGroup => {
      // アルバムの曲の一覧（`AlbumGroup`）には、まとめたアーティストの読みを含めない
      const { artistSortName: _, ...summary } = toAlbumSummary(
        albumTracks[0].album ?? UNKNOWN_ALBUM,
        groupArtist(albumTracks[0]),
        albumTracks
      );
      return { ...summary, tracks: albumTracks };
    })
    .sort(bySortName);
}

export function createMockBackend(options: MockBackendOptions): MockBackend {
  const sleep =
    options.sleep ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));

  let tracks: Track[] = [
    ...createFixtureTracks(),
    ...createBulkTracks(options.extraTrackCount ?? 0)
  ];
  let playlists: Playlist[] = createFixturePlaylists();
  // オートプレイリスト（プレイリストとは別の枠組み。ADR-127）
  let smartPlaylists: SmartPlaylist[] = createFixtureSmartPlaylists();
  let playlistFolders: PlaylistFolder[] = createFixturePlaylistFolders();
  // ミニプレーヤー（メインウィンドウの小さな表示）にしているか・常に手前に表示しているか
  let miniPlayerWindow = { enabled: false, alwaysOnTop: false };
  // お気に入りにした日時（フィクスチャのお気に入りは、曲を追加した日時にする）
  const favoritedAt = new Map(
    tracks.filter((track) => track.isFavorite).map((track) => [track.id, track.createdAt])
  );
  // 再生履歴（新しい順）
  let playHistory: PlayHistoryEntry[] = createFixturePlayHistory(tracks, Date.now());
  /** ライブラリから削除した曲（フォルダの取り込みで、読み込み直さない。Rustの`removed_tracks`） */
  let removedTracks: RemovedTrack[] = [];
  let nowPlaying: NowPlayingUpdate | null = null;
  // ファイルのタグだけにある項目（作曲者・コメント・歌詞など。トラックID → 値）
  const fileOnlyTags = new Map<string, Metadata>();
  let m3uImportMode: MockM3uImportMode = 'partial';
  let fileImportMode: MockFileImportMode = 'pick';
  /** 「このアプリで開く」で開かれ、フロントエンドがまだ受け取っていないもの */
  let openedFiles: { tracks: Track[]; errors: string[] } = { tracks: [], errors: [] };
  /** 起動時の知らせ（`setStartupNotices`で入れたものを、次の`takeStartupNotices`で渡す） */
  let startupNotices: StartupNotice[] = [];
  // アプリで書き換えたアルバムアート（トラックID → 埋め込んだ画像の番号。nullは取り除いた）
  const embeddedArt = new Map<string, number | null>();
  let albumArtPickMode: MockAlbumArtPickMode = 'pick';
  let pickedArtCount = 0;
  /** 選んで、まだ書き込んでいない画像（Rustの`PendingAlbumArt`。印と画像の番号） */
  let pendingArt: { token: string; picture: number } | null = null;
  /** 編集画面で扱う曲（ブラウザでは`storage`にも置き、別のウィンドウで受け取る） */
  let editorTrackIds: string[] = [];
  /** 編集画面の、開いた一覧の曲の並び（1曲の編集で、その曲を含む時だけ。ADR-119） */
  let editorSequence: string[] = [];

  /** 編集画面で扱う曲と並び（別のウィンドウ（ブラウザでは別のページ）では、保存先から受け取る） */
  function loadEditorTracks(): { trackIds: string[]; sequence: string[] } {
    if (editorTrackIds.length > 0) return { trackIds: editorTrackIds, sequence: editorSequence };
    try {
      const stored = options.storage?.getItem(TRACK_EDITOR_KEY);
      if (stored) {
        const parsed = JSON.parse(stored) as { trackIds: string[]; sequence: string[] };
        return { trackIds: parsed.trackIds, sequence: parsed.sequence ?? [] };
      }
    } catch {
      // 読めなければ、預かっていないものとする
    }
    return { trackIds: [], sequence: [] };
  }

  function saveEditorTracks(trackIds: string[], sequence: string[]): void {
    editorTrackIds = trackIds;
    editorSequence = sequence;
    options.storage?.setItem(TRACK_EDITOR_KEY, JSON.stringify({ trackIds, sequence }));
  }
  // 前回の再生状態（保存先に壊れた内容があれば使わない）
  let playbackState: StoredPlaybackState = EMPTY_PLAYBACK_STATE;
  try {
    const stored = options.storage?.getItem(PLAYBACK_STATE_KEY);
    if (stored) playbackState = { ...EMPTY_PLAYBACK_STATE, ...JSON.parse(stored) };
  } catch {
    playbackState = EMPTY_PLAYBACK_STATE;
  }

  /** 保存してある再生キューを空にする（Rustの`PlaybackStateStore::clear_queue`。音量などは残す） */
  function clearSavedQueue(): void {
    playbackState = { ...playbackState, currentIndex: null, trackIds: [], originalTrackIds: null };
    options.storage?.setItem(PLAYBACK_STATE_KEY, JSON.stringify(playbackState));
  }
  let settings: Settings = {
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
  // ライブラリフォルダ（existsは「フォルダが見つかるか」。外付けドライブが外れた状態を再現する）
  // 読み込まないフォルダ（exclusions）は、相対パスで持つ。OSの音楽フォルダには、登録した時に
  // 入る既知のアプリのフォルダを入れておく。音楽フォルダ（isMusicFolder）は、OSの音楽フォルダ（起動時に
  // 音楽フォルダがなければ、既定のフォルダを含む登録済みのフォルダを音楽フォルダにする。ADR-139）
  let libraryFolders: MockLibraryFolder[] = [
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
  // 読み込まないフォルダの追加で、選んだことにするフォルダ（undefinedは、曲のある最初のフォルダ）
  let exclusionFolder: string | null | undefined = undefined;
  // ライブラリフォルダの場所の変更で、選んだことにするフォルダと、預かっている付け替え先
  let relocationFolder: string | null = DEFAULT_RELOCATION_FOLDER;
  let pendingRelocation: { folderId: string; path: string } | null = null;
  // ライブラリの置き換えを確かめる間、預かっている音楽フォルダ（ADR-086）
  let pendingMusicFolder: string | null = null;
  /** 設定の「フォルダを変更...」で選んで、「適用」を待っているフォルダ（Rustの`PickedMusicFolder`） */
  let pickedMusicFolder: string | null = null;
  // バックアップの保存・復元で選んだことにするファイルと、預かっている復元するファイル
  let backupFile: string | null = DEFAULT_BACKUP_FILE;
  let pendingRestore: string | null = null;

  // 転送先デバイス（connectedは「接続されているか」。外れた状態も再現する）
  const copiedTracks = (indexes: number[]) =>
    new Map(
      indexes.map((index) => {
        const track = tracks.find((t) => t.id === mockTrackId(index));
        return [mockTrackId(index), track?.fileSize ?? 0] as const;
      })
    );
  /** コピー済みの曲の、その書式でのデバイス上の場所 */
  const copiedPathsOf = (indexes: number[], template: string) =>
    new Map(
      indexes.flatMap((index) => {
        const track = tracks.find((t) => t.id === mockTrackId(index));
        return track ? [[track.id, devicePathOf(track, template)] as const] : [];
      })
    );
  let syncDevices: MockSyncDevice[] = [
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
      copied: copiedTracks([7, 8, 2]),
      copiedPaths: copiedPathsOf([7, 8, 2], '%artist%/%album%/[%disc%-]%track% %title%')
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
      copiedPaths: new Map()
    }
  ];
  let isSyncRunning = false;
  let isSyncCancelled = false;
  // 形式の変換の実行の状態（同時に実行できる変換は1つ）と、書き出すフォルダを選ぶダイアログの結果
  const conversionJob = { running: false, cancelled: false };
  let convertExportFolder: string | null = '/Users/mock/Export';
  // フォルダを選ぶダイアログ（フォルダのインポート・デバイスの登録・転送先の変更・音楽フォルダ）の結果
  let folderResult: string | null = DEFAULT_FOLDER_RESULT;
  // 音楽フォルダに新しく登録するフォルダで、見つかったことにする曲の数
  let musicFolderFileCount = IMPORT_FILE_COUNT;
  let musicFolderFreeBytes = MUSIC_FOLDER_FREE_BYTES;
  // 実行中のファイルの整理と、その中止
  let isOrganizing = false;
  let organizeCancelled = false;
  /** 参照するかコピーするかを選ぶまで預かっている取り込み（Rustの`PendingImport`） */
  let pendingImport: MockImportTargets | null = null;
  /**
   * 中止できる取り込み（インポートダイアログから始めたもの）を実行中か、中止を頼まれたか
   * （Rustの`ImportCancel`。音楽フォルダの変更など、ほかの取り込みは、中止の印を見ない）
   */
  let importCancel = { active: false, requested: false };
  const isImportCancelled = () => importCancel.active && importCancel.requested;
  /** 中止できる取り込みとして実行する（Rustの`ImportCancel::begin`） */
  async function cancellableImport<T>(run: () => Promise<T>): Promise<T> {
    importCancel = { active: true, requested: false };
    try {
      return await run();
    } finally {
      importCancel.active = false;
    }
  }
  /** 音楽フォルダへコピーした曲（コピー先 → 元のファイル。同じファイルをもう一度取り込んだかの判定に使う） */
  const copiedFrom = new Map<string, string>();
  // 書き出したファイルの場所（もう一度同じ場所へ書き出すと、同じ名前のファイルがあることになる）
  const exportedPaths = new Set<string>();
  // 音量の解析の実行の状態（同時に実行できる解析は1つ）
  const loudnessScan = { running: false, cancelled: false, current: 0, total: 0 };
  /**
   * 曲の解析（テンポ・キー）の実行の状態と結果（Rustの`music_analysis`。曲のID → 結果。
   * nullは解析できなかった曲）
   */
  const musicAnalysis = { running: false, cancelled: false };
  const musicFeatures = new Map<string, { bpm: number; key: number } | null>();

  const now = () => new Date().toISOString();
  const newestFirst = (a: Track, b: Track) => compareAsc(b.createdAt, a.createdAt);
  const tracksWhere = (predicate: (track: Track) => boolean) =>
    tracks.filter(predicate).sort(newestFirst);

  function findTrack(id: string): Track {
    const track = tracks.find((t) => t.id === id);
    if (!track) fail('NOT_FOUND', 'トラックが見つかりません');
    return track;
  }

  // 再生エンジン（音は鳴らさず、再生位置と曲の切り替わりを時計に合わせて進める）
  const playbackEngine = createMockPlaybackEngine({
    emit: (event) => options.emit('playbackEvent', event),
    crossfadeSeconds: () => (settings.crossfadeEnabled ? settings.crossfadeSeconds : 0),
    durationOf: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(trackId);
      if (track.isMissing) fail('NOT_FOUND', `ファイルが見つかりません: ${track.filePath}`);
      return track.duration;
    }
  });

  /** トラックを、値ごとにまとめる（1曲が複数の値を持つ場合は、それぞれに入る。値のないトラックは含めない） */
  function tracksByValues(values: (track: Track) => string[]): Map<string, Track[]> {
    const groups = new Map<string, Track[]>();
    for (const track of tracks) {
      for (const value of values(track)) {
        const group = groups.get(value);
        if (group) {
          group.push(track);
        } else {
          groups.set(value, [track]);
        }
      }
    }
    return groups;
  }

  /**
   * アーティストの曲を、アルバムごとにまとめる（アルバム名の順。アルバムのない曲は`UNKNOWN_ALBUM`にまとめる）
   *
   * アルバムは「アルバム名＋まとめるアーティスト」で分ける。アルバムの`artist`は、そのアルバムを
   * まとめるアーティスト（複数のアーティストの曲のアルバムでは、`A; B`の形）。
   */

  /** ジャンルの曲を並べる（アルバムをまとめるアーティスト → アルバム → アルバムの中の並び） */
  const sortGenreTracks = (items: Track[]) =>
    [...items].sort(orderBy(groupArtist, (t) => t.album, ...albumTrackOrder));

  function findPlaylist(id: string): Playlist {
    const playlist = playlists.find((p) => p.id === id);
    if (!playlist) fail('NOT_FOUND', 'プレイリストが見つかりません');
    return playlist;
  }

  function findPlaylistFolder(id: string): PlaylistFolder {
    if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なフォルダID形式です');
    const folder = playlistFolders.find((f) => f.id === id);
    if (!folder) fail('NOT_FOUND', 'フォルダが見つかりません');
    return folder;
  }

  function validatePlaylistFolderName(name: string): void {
    if (!name.trim()) fail('VALIDATION', 'フォルダ名を入力してください');
    if ([...name].length > 100) fail('VALIDATION', 'フォルダ名は100文字以内で入力してください');
  }

  /** 手動の並び順で、いちばん後ろになる位置 */
  const nextPosition = (items: readonly { position: number }[]) =>
    Math.max(-1, ...items.map((item) => item.position)) + 1;

  /** 新しいプレイリスト（フォルダの外。手動の並び順では、いちばん後ろ） */
  function newPlaylist(name: string, trackIds: string[] = []): Playlist {
    const timestamp = now();
    const playlist: Playlist = {
      id: crypto.randomUUID(),
      name,
      description: null,
      tracks: trackIds.map((trackId, position) => ({ trackId, position, addedAt: timestamp })),
      folderId: null,
      position: nextPosition(playlists),
      createdAt: timestamp,
      updatedAt: timestamp
    };
    playlists.push(playlist);
    return playlist;
  }

  function findSmartPlaylist(id: string): SmartPlaylist {
    if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
    const smartPlaylist = smartPlaylists.find((p) => p.id === id);
    if (!smartPlaylist) fail('NOT_FOUND', 'オートプレイリストが見つかりません');
    return smartPlaylist;
  }

  // オートプレイリストの、ランダムな並びの種（「選び直す」で変える）
  let shuffleSeed = 1;
  /** 音楽フォルダのパス（未設定ならnull。オートプレイリストの「音楽フォルダの中にある」に使う） */
  const musicFolderPath = (): string | null =>
    libraryFolders.find((folder) => folder.isMusicFolder)?.path ?? null;
  const smartContext = (visiting: ReadonlySet<string> = new Set()): SmartPlaylistContext => ({
    now: Date.now(),
    shuffleSeed,
    musicFolderPath: musicFolderPath(),
    // 通常のプレイリストは入れてある曲（消したプレイリストは空）
    playlistMembers: (playlistId) =>
      new Set(
        playlists.find((p) => p.id === playlistId)?.tracks.map((entry) => entry.trackId) ?? []
      ),
    smartPlaylistMembers: smartPlaylistMembers(visiting)
  });

  /**
   * オートプレイリストの曲のID（実装と同じく、条件に合う曲。消したものは空。`visiting`は求めている
   * 途中のオートプレイリストで、循環していれば空で止める）
   */
  function smartPlaylistMembers(visiting: ReadonlySet<string>) {
    return (smartPlaylistId: string): ReadonlySet<string> => {
      const smartPlaylist = smartPlaylists.find((p) => p.id === smartPlaylistId);
      if (!smartPlaylist || visiting.has(smartPlaylistId)) return new Set();
      const context = smartContext(new Set([...visiting, smartPlaylistId]));
      return new Set(
        findSmartPlaylistTracks(tracks, smartPlaylist.rules, context).map((t) => t.id)
      );
    };
  }

  function validateSmartRules(rules: SmartRules): void {
    const error = smartRulesError(rules);
    if (error !== null) fail('VALIDATION', error);
  }

  /** 条件にしたプレイリスト・オートプレイリストを検証する（Rustの`validate_playlist_references`に対応） */
  function validatePlaylistReferences(smartPlaylistId: string | null, rules: SmartRules): void {
    for (const rule of rules.rules) {
      if (rule.kind === 'playlist' && !playlists.some((p) => p.id === rule.playlistId)) {
        fail('VALIDATION', '条件にしたプレイリストが見つかりません');
      }
    }
    const referenced = (rules: SmartRules) =>
      rules.rules.flatMap((rule) => (rule.kind === 'smartPlaylist' ? [rule.playlistId] : []));
    const refersTo = (rules: SmartRules, target: string, visited: Set<string>): boolean =>
      referenced(rules).some((id) => {
        if (id === target) return true;
        if (visited.has(id)) return false;
        visited.add(id);
        const next = smartPlaylists.find((p) => p.id === id)?.rules;
        return next !== undefined && refersTo(next, target, visited);
      });

    for (const id of referenced(rules)) {
      if (id === smartPlaylistId) {
        fail('VALIDATION', 'オートプレイリストの条件に、そのオートプレイリスト自身は使えません');
      }
      const target = smartPlaylists.find((p) => p.id === id);
      if (!target) fail('VALIDATION', '条件にしたオートプレイリストが見つかりません');
      if (smartPlaylistId !== null && refersTo(target.rules, smartPlaylistId, new Set())) {
        fail(
          'VALIDATION',
          '条件にしたオートプレイリストが、このオートプレイリストを条件にしています（互いを条件にはできません）'
        );
      }
    }
  }

  /** プレイリストの曲（プレイリストの中の並び順） */
  function playlistTracks(playlist: Playlist): Track[] {
    const byId = new Map(tracks.map((track) => [track.id, track]));
    return [...playlist.tracks]
      .sort((a, b) => a.position - b.position)
      .map((entry) => byId.get(entry.trackId))
      .filter((track): track is Track => track !== undefined);
  }

  /** オートプレイリストの曲（条件に合う曲を、条件の並び順で） */
  const smartPlaylistTracks = (smartPlaylist: SmartPlaylist): Track[] =>
    findSmartPlaylistTracks(tracks, smartPlaylist.rules, smartContext());

  /** 項目の値の一覧（アーティスト・ジャンルは、複数ある曲のそれぞれの値） */
  function uniqueValues(key: 'artist' | 'album' | 'genre'): string[] {
    const values = new Set<string>();
    for (const track of tracks) {
      const value = track[key];
      if (value === null) continue;
      for (const each of key === 'album' ? [value] : splitValues(value)) values.add(each);
    }
    return [...values].sort(compareAsc);
  }

  function validateTrackIdsForDeletion(trackIds: string[]): void {
    if (trackIds.length === 0) fail('VALIDATION', '削除するトラックが指定されていません');
    trackIds.forEach(validateTrackId);
  }

  /** 削除した曲として記録されている場所か */
  const isRemovedPath = (filePath: string) =>
    removedTracks.some((removed) => removed.filePath === filePath);

  /** 曲を登録した場所を、削除した曲の記録から外す（Rustの`removed_tracks::forget_path`） */
  function forgetRemovedPath(filePath: string): void {
    removedTracks = removedTracks.filter((removed) => removed.filePath !== filePath);
  }

  /**
   * 曲をライブラリから外し、削除した曲として記録する（Rustの`library::remove_tracks`）
   * @param shouldRecord - 記録する曲か（ファイルも消す削除では、ファイルが残るCUEシートの曲だけ）
   */
  function removeAndRecordTracks(trackIds: string[], shouldRecord: (track: Track) => boolean) {
    const targets = new Set(trackIds);
    const removedAt = now();
    for (const track of tracks.filter((t) => targets.has(t.id) && shouldRecord(t))) {
      forgetRemovedPath(track.filePath);
      removedTracks.push({
        id: crypto.randomUUID(),
        filePath: track.filePath,
        title: track.title,
        artist: track.artist,
        album: track.album,
        removedAt
      });
    }
    return removeTracks(trackIds);
  }

  function removeTracks(trackIds: string[]): number {
    const targets = new Set(trackIds);
    const before = tracks.length;
    tracks = tracks.filter((track) => !targets.has(track.id));
    // ライブラリから外した曲の再生履歴は消える（DBの外部キーと同じ）
    playHistory = playHistory.filter((entry) => !targets.has(entry.trackId));
    // playlist_tracksのON DELETE CASCADEに相当（実装と同じくpositionは詰めない）
    for (const playlist of playlists) {
      playlist.tracks = playlist.tracks.filter((entry) => !targets.has(entry.trackId));
    }
    return before - tracks.length;
  }

  /**
   * アーティスト・ジャンルの入力を、複数の値の形にそろえる（`A ;B` → `A; B`。Rustの
   * `normalize_multi_values`と同じ）。複数の値でない入力は、そのまま
   */
  function normalizeMultiValue<T extends string | null | undefined>(value: T): T | string {
    return typeof value === 'string' && value.includes(VALUE_SEPARATOR)
      ? splitValues(value).join(`${VALUE_SEPARATOR} `)
      : value;
  }

  /**
   * update_track_metadataと同様、title/artist/album/genre/yearを丸ごと置き換える
   * （実装はファイルのタグへ書き込むが、モックはライブラリの値だけを変える）
   */
  function updateTrackMetadata(trackId: string, metadata: Metadata): KeepOrganizedResult | null {
    validateTrackId(trackId);
    validateMetadataInput(metadata);
    const track = tracks.find((t) => t.id === trackId);
    if (!track) fail('NOT_FOUND', '指定されたトラックが見つかりません');
    // 1曲の編集は、すべての項目を置き換える（値のない項目は空にする）
    track.title = metadata.title ?? null;
    track.artist = normalizeMultiValue(metadata.artist) || null;
    track.album = metadata.album ?? null;
    track.genre = normalizeMultiValue(metadata.genre) || null;
    track.year = metadata.year ?? null;
    track.albumArtist = metadata.albumArtist ?? null;
    track.trackNumber = metadata.trackNumber ?? null;
    track.discNumber = metadata.discNumber ?? null;
    track.compilation = metadata.compilation === true;
    track.sortTags = {
      title: metadata.titleSort ?? null,
      artist: metadata.artistSort ?? null,
      album: metadata.albumSort ?? null,
      albumArtist: metadata.albumArtistSort ?? null
    };
    track.updatedAt = now();
    // データベースに保存しない項目（歌詞・総数など）は、ファイルのタグの代わりに持っておく
    fileOnlyTags.set(trackId, pickFileOnlyTags(metadata));
    // 作曲者・グループ・コメント・BPMは、一覧の列にも出す（Rustの`update_track_metadata`。ADR-115）
    track.details = {
      ...track.details,
      composer: metadata.composer || null,
      grouping: metadata.grouping || null,
      comment: metadata.comment?.trim() ? metadata.comment : null,
      bpm: metadata.bpm ?? null
    };
    options.emit('tracksEdited', { trackIds: [trackId], albumArt: false });
    return keepMusicFolderOrganized([trackId]);
  }

  /**
   * タグを保存した曲のうち、音楽フォルダの中の曲を、書式どおりの場所へ移し直す（Rustの
   * `keep_music_folder_organized`。設定がオフ・音楽フォルダの中の曲がなければnull）
   */
  function keepMusicFolderOrganized(trackIds: string[]): KeepOrganizedResult | null {
    if (!settings.keepMusicFolderOrganized) return null;
    const musicFolder = libraryFolders.find((folder) => folder.isMusicFolder);
    if (!musicFolder || !musicFolder.exists) return null;
    const inside = tracks.filter(
      (track) => trackIds.includes(track.id) && track.filePath.startsWith(`${musicFolder.path}/`)
    );
    if (inside.length === 0) return null;
    const { entries, moves } = planOrganize(
      inside,
      libraryFolders.map((folder) => folder.path),
      parseOrganizeTemplate(settings.musicFolderTemplate),
      tracks,
      musicFolder.path
    );
    for (const move of moves) {
      const track = tracks.find((t) => t.id === move.trackId);
      if (!track) continue;
      track.filePath = move.to;
      track.fileName = move.to.slice(move.to.lastIndexOf('/') + 1);
    }
    if (moves.length > 0) options.emit('libraryChanged', null);
    return {
      movedCount: moves.length,
      notMovedCount: entries.filter(
        (entry) => entry.status !== 'move' && entry.status !== 'unchanged'
      ).length,
      errors: []
    };
  }

  /**
   * 値のある項目だけを、トラックに反映する（一括編集・タグの一括ツール）
   *
   * 文字列の項目は、空の値で項目を空にする（Rustの`update_track_metadata_partial`と同じ）。
   */
  function applyPartialMetadata(track: Track, metadata: Metadata, timestamp: string): void {
    const text = (value: string | null | undefined, current: string | null) =>
      value == null ? current : value === '' ? null : value;
    const { year, trackNumber, discNumber } = metadata;
    const before = JSON.stringify(track);

    track.title = text(metadata.title, track.title);
    track.artist = text(normalizeMultiValue(metadata.artist), track.artist);
    track.album = text(metadata.album, track.album);
    track.genre = text(normalizeMultiValue(metadata.genre), track.genre);
    track.albumArtist = text(metadata.albumArtist, track.albumArtist);
    if (year != null) track.year = year;
    if (trackNumber != null) track.trackNumber = trackNumber;
    if (discNumber != null) track.discNumber = discNumber;
    if (metadata.compilation != null) track.compilation = metadata.compilation;
    track.sortTags = {
      title: text(metadata.titleSort, track.sortTags.title),
      artist: text(metadata.artistSort, track.sortTags.artist),
      album: text(metadata.albumSort, track.sortTags.album),
      albumArtist: text(metadata.albumArtistSort, track.sortTags.albumArtist)
    };
    // 作曲者・グループ・コメント・BPMは、値のある項目だけを変える（空の値は、項目を空にする。ADR-115）
    track.details = {
      ...track.details,
      composer: text(metadata.composer, track.details.composer),
      grouping: text(metadata.grouping, track.details.grouping),
      comment:
        metadata.comment == null
          ? track.details.comment
          : metadata.comment.trim()
            ? metadata.comment
            : null,
      bpm: metadata.bpm ?? track.details.bpm
    };
    if (JSON.stringify(track) !== before) track.updatedAt = timestamp;

    // データベースに保存しない項目は、値のある項目だけを変える
    const fileOnly = Object.fromEntries(
      Object.entries(pickFileOnlyTags(metadata)).filter(([, value]) => value != null)
    );
    fileOnlyTags.set(track.id, { ...fileOnlyTags.get(track.id), ...fileOnly });
  }

  /** ファイルのタグだけにある項目（データベースに保存しない項目）を取り出す */
  function pickFileOnlyTags(metadata: Metadata): Metadata {
    const { composer, trackTotal, discTotal, grouping, bpm, comment, lyrics } = metadata;
    return { composer, trackTotal, discTotal, grouping, bpm, comment, lyrics };
  }

  /** 曲のタグ（編集画面で扱うすべての項目）。モックでは、曲の情報と、編集で入れた値から作る */
  /**
   * トラックのアルバムアート（画像のdata URLと、その情報。アートがなければ両方null）
   *
   * 埋め込みの画像を優先し、なければフォルダの画像を使う。
   */
  function albumArtOf(track: Track): { url: string | null; info: AlbumArtInfo | null } {
    const none = { url: null, info: null };
    const embedded = (seed: string, mimeType: string, size: number, side: number) => ({
      url: createAlbumArt(seed),
      info: {
        source: 'embedded' as const,
        fileName: null,
        mimeType,
        size,
        width: side,
        height: side
      }
    });

    const picked = embeddedArt.get(track.id);
    if (typeof picked === 'number') {
      return embedded(`picked-${picked}`, 'image/png', 512_000 + picked * 1_000, 1200);
    }
    const album = track.album;
    if (album !== null && ALBUMS_WITH_FOLDER_ART.has(album)) {
      return {
        url: createAlbumArt(`folder-${album}`),
        info: {
          source: 'folder',
          fileName: 'cover.jpg',
          mimeType: 'image/jpeg',
          size: 214_530,
          width: 1000,
          height: 1000
        }
      };
    }
    // 取り除いた曲・アルバムのない曲・アートのないアルバムの曲
    if (picked === null || album === null || ALBUMS_WITHOUT_ART.has(album)) return none;
    return embedded(album, 'image/jpeg', 84_213, 600);
  }

  /** 埋め込みの画像のサイズ（埋め込みの画像がなければ0） */
  function embeddedArtSize(track: Track): number {
    const info = albumArtOf(track).info;
    return info?.source === 'embedded' ? info.size : 0;
  }

  function validateAlbumArtTargets(trackIds: string[]): void {
    if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
    trackIds.forEach(validateTrackId);
  }

  /**
   * 各トラックのアルバムアートを書き換える（`write`は、書き換えたかを返す）
   *
   * ファイルが見つからない・ライブラリにないトラックは、書き込めなかった曲として数える。
   */
  function writeAlbumArt(trackIds: string[], write: (track: Track) => boolean): BulkUpdateResult {
    // アルバムアートは置き場所に関わらないため、音楽フォルダの曲を移し直さない
    const result: BulkUpdateResult = {
      updatedCount: 0,
      failedCount: 0,
      errors: [],
      organized: null
    };
    const updatedIds: string[] = [];
    for (const trackId of trackIds) {
      const track = tracks.find((t) => t.id === trackId);
      if (!track || track.isMissing) {
        result.failedCount++;
        result.errors.push(
          track
            ? `${track.filePath}: ファイルのオープンに失敗しました: No such file`
            : `トラックが見つかりません: ${trackId}`
        );
        continue;
      }
      const sizeBefore = embeddedArtSize(track);
      if (!write(track)) continue;
      // 画像の分だけ、ファイルのサイズが変わる
      track.fileSize += embeddedArtSize(track) - sizeBefore;
      result.updatedCount++;
      updatedIds.push(track.id);
    }
    // ほかのウィンドウ（メインウィンドウ）に、書き換えた曲の画像を読み直させる
    if (updatedIds.length > 0) {
      options.emit('tracksEdited', { trackIds: updatedIds, albumArt: true });
    }
    return result;
  }

  function getTrackTags(trackId: string): Metadata {
    validateTrackId(trackId);
    const track = findTrack(trackId);
    if (track.isMissing) fail('METADATA', 'ファイルのオープンに失敗しました: No such file');
    const tags: Metadata = { ...fileOnlyTags.get(trackId) };
    if (track.title !== null) tags.title = track.title;
    if (track.artist !== null) tags.artist = track.artist;
    if (track.album !== null) tags.album = track.album;
    if (track.albumArtist !== null) tags.albumArtist = track.albumArtist;
    if (track.genre !== null) tags.genre = track.genre;
    if (track.year !== null) tags.year = track.year;
    if (track.trackNumber !== null) tags.trackNumber = track.trackNumber;
    if (track.discNumber !== null) tags.discNumber = track.discNumber;
    if (track.compilation) tags.compilation = true;
    // 作曲者・グループ・コメント・BPMは、一覧の値と同じ（ADR-115）
    tags.composer = track.details.composer;
    tags.grouping = track.details.grouping;
    tags.comment = track.details.comment;
    tags.bpm = track.details.bpm;
    tags.titleSort = track.sortTags.title;
    tags.artistSort = track.sortTags.artist;
    tags.albumSort = track.sortTags.album;
    tags.albumArtistSort = track.sortTags.albumArtist;
    // 値のない項目は、キーごと除く（Rust側は、タグにない項目を返さない）
    return Object.fromEntries(
      Object.entries(tags).filter(([, value]) => value !== undefined && value !== null)
    );
  }

  /**
   * フォルダのインポート（フォルダは`setFolderResult`で選んだことにしたもの。nullなら選ばずに閉じた）
   *
   * 実際のスキャンの代わりに、フォルダパスから決定的なファイル一覧を生成する。
   * 同じフォルダを再度インポートすると、2回目は重複として扱われる。
   */
  async function importFolder(duplicateAction: DuplicateAction): Promise<ImportOutcome | null> {
    if (folderResult === null) return null;
    return startImport(
      { files: [], folders: [normalizeFolderPath(folderResult)] },
      duplicateAction
    );
  }

  /** フォルダのインポートで「見つかった」ことにするファイルの名前 */
  const mockFileNames = (count: number) =>
    Array.from(
      { length: count },
      (_, index) => `Mock Track ${String(index + 1).padStart(2, '0')}.mp3`
    );

  /**
   * 音楽フォルダを選ぶ（Rustの`commands/music_folder.rs`の`set_music_folder`。ADR-086）
   *
   * 既定のフォルダは`DEFAULT_MUSIC_FOLDER`、ほかのフォルダは`setFolderResult`で選んだことにしたもの
   * （nullなら、選ばずに閉じた）。新しいフォルダの外に曲があれば、置き換えずに確認を求める（フォルダを
   * 預かる）。なければ、そのまま音楽フォルダにする（`changeMusicFolder`）。
   */
  async function setMusicFolder(source: MusicFolderSource): Promise<MusicFolderChange | null> {
    pendingMusicFolder = null;
    let selected: string | null;
    switch (source) {
      case 'default':
        selected = DEFAULT_MUSIC_FOLDER;
        break;
      case 'pick':
        selected = folderResult;
        break;
      case 'picked':
        if (pickedMusicFolder === null) {
          fail('VALIDATION', '音楽フォルダにするフォルダが選ばれていません');
        }
        selected = pickedMusicFolder;
        break;
    }
    if (selected === null) return null;
    const path = normalizeFolderPath(selected);
    if (libraryFolders.some((folder) => folder.isMusicFolder && folder.path === path)) {
      return { kind: 'set', path, imported: null, replaced: null };
    }
    rejectDeviceOverlap(path);
    const kept = tracksUnder(path).length;
    const removed = tracks.length - kept;
    if (removed > 0) {
      pendingMusicFolder = path;
      return {
        kind: 'confirmReplace',
        path,
        removedTrackCount: removed,
        keptTrackCount: kept,
        playlistCount: playlists.length
      };
    }
    return changeMusicFolder(path, false);
  }

  /** 転送先デバイスのフォルダと重なるフォルダは、音楽フォルダにできない（Rustの`reject_device_overlap`） */
  function rejectDeviceOverlap(path: string): void {
    const device = overlappingDevice(path);
    if (device) {
      fail(
        'VALIDATION',
        `転送先デバイス「${device.name}」のフォルダと重なるフォルダは、音楽フォルダにできません`
      );
    }
  }

  /**
   * 預かっている音楽フォルダで、ライブラリを置き換える（Rustの`confirm_music_folder_change`）
   *
   * バックアップは、書き出したことにして、`backups/`の中の場所を返す。
   */
  async function confirmMusicFolderChange(backup: boolean): Promise<MusicFolderChange> {
    const path = pendingMusicFolder;
    pendingMusicFolder = null;
    if (path === null) fail('NOT_FOUND', '置き換える音楽フォルダが選ばれていません');
    const change = await changeMusicFolder(path, true);
    if (change.kind === 'set' && change.replaced && backup) {
      change.replaced.backupPath = `/Users/demo/Library/Application Support/com.ban367.muspice/backups/before-music-folder-${now().slice(0, 19).replace(/[-:]/g, '').replace('T', '-')}.muspicebackup`;
    }
    // 前のライブラリの曲をキューに残さない（保存してあるキューを空にし、メインウィンドウにクリアさせる）
    if (change.kind === 'set' && change.replaced) {
      clearSavedQueue();
      options.emit('clearPlayQueue', null);
    }
    return change;
  }

  /**
   * ライブラリを`path`の中身にする（Rustの`change_music_folder`の後半）
   *
   * 新しいフォルダの外の曲と、ほかのライブラリフォルダを外し、`replace`ならプレイリストとプレイリストの
   * フォルダも消す（オートプレイリストは残す）。登録済みのライブラリフォルダなら印を付けるだけ、
   * 新しいフォルダは`setMusicFolderFileCount`の数の曲を読み込んで登録する（0なら空のフォルダ）。
   */
  async function changeMusicFolder(path: string, replace: boolean): Promise<MusicFolderChange> {
    const inside = new Set(tracksUnder(path).map((track) => track.id));
    const removedTrackCount = removeTracks(
      tracks.filter((track) => !inside.has(track.id)).map((track) => track.id)
    );
    let removedPlaylistCount = 0;
    if (replace) {
      removedPlaylistCount = playlists.length;
      playlists = [];
      playlistFolders = [];
    }
    libraryFolders = libraryFolders.filter((folder) => folder.path === path);
    const replaced = replace ? { removedTrackCount, removedPlaylistCount, backupPath: null } : null;
    const registered = libraryFolders[0];
    let change: MusicFolderChange;
    if (registered) {
      markMusicFolder(registered);
      change = { kind: 'set', path, imported: null, replaced };
    } else {
      const imported = await importAudioFiles(
        path,
        mockFileNames(musicFolderFileCount),
        'Skip',
        true
      );
      markMusicFolder(registerLibraryFolder(path)!);
      change = { kind: 'set', path, imported, replaced };
    }
    options.emit('libraryChanged', null);
    return change;
  }

  /** ライブラリフォルダを音楽フォルダにする（ほかのフォルダの印は外す） */
  function markMusicFolder(target: MockLibraryFolder): void {
    for (const folder of libraryFolders) folder.isMusicFolder = folder === target;
  }

  /**
   * 音楽フォルダの書式の例（Rustの`preview_music_folder_template`）
   *
   * 最近追加したアルバム（アルバムアーティスト・アルバムごと）の最初の曲を、書式に当てはめる。
   */
  function previewMusicFolderTemplate(templateText: string): string[] {
    const template = parseOrganizeTemplate(templateText);
    const albums = new Map<string, { first: Track; addedAt: string }>();
    const order = (track: Track) =>
      [track.discNumber ?? -1, track.trackNumber ?? -1, track.filePath] as const;
    for (const track of tracks.filter((track) => !track.isMissing)) {
      const key = JSON.stringify([track.album, groupArtist(track)]);
      const album = albums.get(key);
      if (!album) {
        albums.set(key, { first: track, addedAt: track.createdAt });
        continue;
      }
      if (track.createdAt > album.addedAt) album.addedAt = track.createdAt;
      const [disc, number, path] = order(track);
      const [firstDisc, firstNumber, firstPath] = order(album.first);
      if (
        disc < firstDisc ||
        (disc === firstDisc &&
          (number < firstNumber || (number === firstNumber && path < firstPath)))
      ) {
        album.first = track;
      }
    }
    return [...albums.values()]
      .sort(
        (a, b) => compareAsc(b.addedAt, a.addedAt) || compareAsc(a.first.filePath, b.first.filePath)
      )
      .slice(0, TEMPLATE_EXAMPLE_COUNT)
      .map((album) => organizedRelativePath(template, album.first));
  }

  /** 音楽ファイルか（拡張子で決める。大文字と小文字は区別しない） */
  function isAudioFileName(fileName: string): boolean {
    const extension = fileName.includes('.') ? fileName.split('.').pop()!.toLowerCase() : '';
    return AUDIO_EXTENSIONS.includes(extension);
  }

  /**
   * フォルダにあることにした音楽ファイルを、ライブラリへ登録する（フォルダ・ファイルのインポートで共通）
   *
   * 実ファイルは存在しないため、曲の内容はファイル名から決める。移動・改名されたファイルの
   * 対応付けは再現しない。
   */
  async function importAudioFiles(
    folder: string,
    fileNames: string[],
    duplicateAction: DuplicateAction,
    // フォルダの取り込みか（ライブラリから削除した曲を読み込み直さない。ファイルを選んだ時は取り込む）
    skipRemoved = false
  ): Promise<ImportResult> {
    const result = emptyImportResult();

    for (const [index, fileName] of fileNames.entries()) {
      // 中止を頼まれたら、次のファイルは読まない
      if (isImportCancelled()) {
        result.cancelled = true;
        break;
      }
      const filePath = `${folderPrefix(folder)}${fileName}`;
      if (skipRemoved && isRemovedPath(filePath)) {
        result.removedSkippedCount++;
        continue;
      }
      options.emit('importProgress', {
        phase: 'reading',
        current: index + 1,
        total: fileNames.length,
        currentFile: fileName
      });
      await sleep(IMPORT_STEP_MS);

      const existing = tracks.find((track) => track.filePath === filePath);
      if (existing && duplicateAction === 'Skip') {
        result.skippedCount++;
        continue;
      }

      if (existing) {
        existing.updatedAt = now();
      } else {
        tracks.push(mockTrack(folder, fileName, index));
        // 登録した場所は、削除した曲の記録から外す
        forgetRemovedPath(filePath);
      }
      result.importedCount++;
    }

    return result;
  }

  const emptyImportResult = (): ImportResult => ({
    importedCount: 0,
    skippedCount: 0,
    relinkedCount: 0,
    errorCount: 0,
    errors: [],
    copiedCount: 0,
    notCopied: [],
    removedSkippedCount: 0,
    cancelled: false
  });

  /**
   * フォルダにあることにした音楽ファイルの、曲の内容（実ファイルはないため、ファイル名から決める）
   * @param index - フォルダの中での順番（トラック番号・長さに使う）
   */
  function mockTrack(folder: string, fileName: string, index: number): Track {
    const album = folder.split(/[\\/]/).filter(Boolean).pop() || 'Imported';
    const duration = 150 + index * 17;
    const timestamp = now();
    return {
      id: crypto.randomUUID(),
      filePath: `${folderPrefix(folder)}${fileName}`,
      fileName,
      title: fileName.replace(/\.[^.]+$/, ''),
      artist: 'Mock Importer',
      album,
      albumArtist: null,
      genre: 'Demo',
      year: 2026,
      trackNumber: index + 1,
      discNumber: 1,
      duration,
      fileSize: duration * 40_000,
      format: fileFormatName(fileName.split('.').pop()!),
      bitrate: 320,
      sampleRate: 44100,
      isFavorite: false,
      rating: 0,
      playCount: 0,
      skipCount: 0,
      lastPlayedAt: null,
      createdAt: timestamp,
      updatedAt: timestamp,
      replayGain: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null },
      sortTags: { title: null, artist: null, album: null, albumArtist: null },
      details: {
        composer: null,
        grouping: null,
        comment: null,
        bpm: null,
        bitDepth: null,
        channels: null,
        analyzedBpm: null,
        analyzedKey: null
      },
      isMissing: false,
      cue: null,
      compilation: false
    };
  }

  /**
   * 取り込む対象を、ファイルとフォルダに分ける（ドロップ・ファイルを選ぶインポート）
   *
   * 実装は、パスがフォルダかを調べる。モックは、拡張子のない名前をフォルダとする。音楽ファイルでも
   * フォルダでもないものは読み飛ばす。
   */
  function importTargetsIn(folder: string, names: string[]): MockImportTargets {
    return {
      files: names.filter(isAudioFileName).map((fileName) => ({ folder, fileName })),
      folders: names
        .filter((name) => !name.includes('.'))
        .map((name) => `${folderPrefix(folder)}${name}`)
    };
  }

  /** 取り込む曲をコピーする音楽フォルダ（設定がオフか、音楽フォルダが未設定ならnull） */
  const copyDestination = () =>
    settings.copyToMusicFolder
      ? (libraryFolders.find((folder) => folder.isMusicFolder) ?? null)
      : null;

  /** 曲が、すでにライブラリにあるか（登録済みか、ライブラリフォルダの中のファイル） */
  const isInLibrary = (filePath: string) =>
    tracks.some((track) => track.filePath === filePath) ||
    libraryFolders.some((folder) => isSameOrWithin(filePath, folder.path));

  /** フォルダの中の曲（`IMPORT_FILE_COUNT`曲あることにする） */
  const folderSources = (targets: MockImportTargets) =>
    targets.folders.flatMap((folder) =>
      mockFileNames(IMPORT_FILE_COUNT).map((fileName) => ({ folder, fileName }))
    );
  const isRemovedSource = (source: { folder: string; fileName: string }) =>
    isRemovedPath(`${folderPrefix(source.folder)}${source.fileName}`);

  /**
   * 取り込む曲（ファイルと、フォルダの中の曲）。フォルダの中の、ライブラリから削除した曲は除く
   * （Rustの`ScannedImportFolder`と同じ）
   */
  const importSources = (targets: MockImportTargets) => [
    ...targets.files,
    ...folderSources(targets).filter((source) => !isRemovedSource(source))
  ];

  /**
   * 取り込みを始める（Rustの`start_import`）
   *
   * 取り込む曲を音楽フォルダへコピーする設定で、ライブラリフォルダの外のフォルダがあれば、取り込まずに
   * 預かる（コピーする曲がなければ、選ばせずに参照する）。
   */
  function startImport(
    targets: MockImportTargets,
    duplicateAction: DuplicateAction
  ): Promise<ImportOutcome> {
    return cancellableImport(() => startCancellableImport(targets, duplicateAction));
  }

  async function startCancellableImport(
    targets: MockImportTargets,
    duplicateAction: DuplicateAction
  ): Promise<ImportOutcome> {
    if (targets.files.length === 0 && targets.folders.length === 0) {
      fail('VALIDATION', 'インポートできる音楽ファイルがありません');
    }
    const musicFolder = copyDestination();
    if (
      musicFolder &&
      targets.folders.some(
        (folder) => !libraryFolders.some((library) => isSameOrWithin(folder, library.path))
      )
    ) {
      const pending = pendingSummary(targets, musicFolder);
      if (pending.copyCount === 0) return (await runImport(targets, duplicateAction, null)).outcome;
      // 実装と同じく、預かっている取り込みがあれば置き換えない
      if (pendingImport) {
        fail(
          'VALIDATION',
          '取り込み方（参照かコピーか）を選んでいるフォルダがあります。先に選ぶか、やめてから取り込んでください'
        );
      }
      pendingImport = targets;
      return { kind: 'chooseFolderMode', pending };
    }
    return (await runImport(targets, duplicateAction, musicFolder)).outcome;
  }

  /** 預かるフォルダの、画面に出す内容（Rustの`summarize_pending`） */
  function pendingSummary(
    targets: MockImportTargets,
    musicFolder: MockLibraryFolder
  ): PendingFolderImport {
    const sources = importSources(targets).map(({ folder, fileName }, index) =>
      mockTrack(folder, fileName, index)
    );
    const copied = sources.filter((track) => !isInLibrary(track.filePath));
    const bytes = (list: Track[]) => list.reduce((sum, track) => sum + track.fileSize, 0);
    return {
      folders: targets.folders,
      trackCount: sources.length,
      totalBytes: bytes(sources),
      copyCount: copied.length,
      copyBytes: bytes(copied),
      musicFolder: musicFolder.path,
      musicFolderExists: musicFolder.exists,
      freeBytes: musicFolder.exists ? musicFolderFreeBytes : null,
      referenceBlockedBy: referenceBlocker(targets)
    };
  }

  /** フォルダと重なる転送先デバイス（Rustの`find_overlapping_device`） */
  const overlappingDevice = (folder: string) =>
    syncDevices.find(
      (device) => isSameOrWithin(folder, device.path) || isSameOrWithin(device.path, folder)
    );

  /**
   * 取り込む対象を、その場から読む形（参照）では取り込めない場合の、重なる転送先デバイスの名前
   * （Rustの`reference_blocker`。デバイスのフォルダと重なるフォルダと、デバイスのフォルダの中のファイル）
   */
  function referenceBlocker(targets: MockImportTargets): string | null {
    const device =
      targets.folders.map(overlappingDevice).find((found) => found !== undefined) ??
      targets.files
        .map((file) => syncDevices.find((d) => isSameOrWithin(file.folder, d.path)))
        .find((found) => found !== undefined);
    return device?.name ?? null;
  }

  /**
   * 取り込み、ライブラリの変更を知らせる（Rustの`import_and_notify`）
   * @param musicFolder - コピーする音楽フォルダ（nullなら、参照して取り込み、フォルダを記録する）
   * @returns 結果と、音楽フォルダへコピーした曲（とコピー済みだった曲）の、元のパス → 登録したパス
   */
  async function runImport(
    targets: MockImportTargets,
    duplicateAction: DuplicateAction,
    musicFolder: MockLibraryFolder | null
  ): Promise<{ outcome: ImportOutcome; placed: Map<string, string> }> {
    const placed = new Map<string, string>();
    let result = emptyImportResult();
    if (musicFolder === null) {
      // 実装と同じく、転送先デバイスと重なる場所は、参照では取り込まない
      const blocker = referenceBlocker(targets);
      if (blocker !== null) {
        fail(
          'VALIDATION',
          `転送先デバイス「${blocker}」のフォルダと重なる場所の曲は、その場から読む形では取り込めません（同期が、曲のファイルを消したり動かしたりするため）。音楽フォルダへコピーして取り込んでください`
        );
      }
      for (const folder of new Set(targets.files.map((file) => file.folder))) {
        const fileNames = targets.files
          .filter((file) => file.folder === folder)
          .map((file) => file.fileName);
        mergeImportResult(result, await importAudioFiles(folder, fileNames, duplicateAction));
      }
      for (const folder of targets.folders) {
        // 中止した後のフォルダは、取り込まない
        if (result.cancelled) break;
        const imported = await importAudioFiles(
          folder,
          mockFileNames(IMPORT_FILE_COUNT),
          duplicateAction,
          true
        );
        mergeImportResult(result, imported);
        // Rustと同じく、フォルダをライブラリフォルダとして記録する（中止したフォルダは、記録しない）
        if (!imported.cancelled) registerLibraryFolder(folder);
      }
    } else {
      if (!musicFolder.exists) {
        return { outcome: { kind: 'musicFolderMissing', path: musicFolder.path }, placed };
      }
      const copied = await copyIntoMusicFolder(
        importSources(targets),
        duplicateAction,
        musicFolder,
        placed
      );
      if (copied.kind !== 'imported') return { outcome: copied, placed };
      result = copied.result;
      result.removedSkippedCount = folderSources(targets).filter(isRemovedSource).length;
    }
    options.emit('libraryChanged', null);
    return { outcome: { kind: 'imported', result }, placed };
  }

  function mergeImportResult(result: ImportResult, other: ImportResult): void {
    result.importedCount += other.importedCount;
    result.skippedCount += other.skippedCount;
    result.relinkedCount += other.relinkedCount;
    result.errorCount += other.errorCount;
    result.errors.push(...other.errors);
    result.copiedCount += other.copiedCount;
    result.notCopied.push(...other.notCopied);
    result.removedSkippedCount += other.removedSkippedCount;
    result.cancelled ||= other.cancelled;
  }

  /**
   * 取り込む曲を、音楽フォルダへコピーしてから登録する（Rustの`import_with_copy`）
   *
   * ライブラリにある曲は参照し、コピー先に同じ名前の曲（ファイル）がある曲・同じコピー先になる曲は、
   * 取り込まずに知らせる。同じファイルを前にコピーしていれば、コピー済みの曲として扱う。空き容量が
   * 足りなければ、何も取り込まない。
   */
  async function copyIntoMusicFolder(
    sources: { folder: string; fileName: string }[],
    duplicateAction: DuplicateAction,
    musicFolder: MockLibraryFolder,
    placed: Map<string, string>
  ): Promise<ImportOutcome> {
    const result = emptyImportResult();
    const template = parseOrganizeTemplate(settings.musicFolderTemplate);
    const key = (path: string) => path.normalize('NFC').toLowerCase();
    const referenced: { folder: string; fileName: string }[] = [];
    const candidates: { track: Track; target: string }[] = [];
    const toCopy = sources.filter(({ folder, fileName }) => {
      if (!isInLibrary(`${folderPrefix(folder)}${fileName}`)) return true;
      referenced.push({ folder, fileName });
      return false;
    });
    for (const [index, { folder, fileName }] of toCopy.entries()) {
      // コピーの前に中止した場合は、何もコピーしない
      if (isImportCancelled()) {
        result.cancelled = true;
        return { kind: 'imported', result };
      }
      options.emit('importProgress', {
        phase: 'reading',
        current: index + 1,
        total: toCopy.length,
        currentFile: fileName
      });
      await sleep(IMPORT_STEP_MS / 3);
      const track = mockTrack(folder, fileName, index);
      candidates.push({
        track,
        target: `${folderPrefix(musicFolder.path)}${organizedRelativePath(template, track)}`
      });
    }

    const users = new Map<string, number>();
    for (const { target } of candidates) users.set(key(target), (users.get(key(target)) ?? 0) + 1);
    const copies: typeof candidates = [];
    for (const candidate of candidates) {
      const notCopied = (reason: NotCopied['reason']): NotCopied => ({
        source: candidate.track.filePath,
        target: candidate.target.slice(folderPrefix(musicFolder.path).length),
        reason
      });
      if ((users.get(key(candidate.target)) ?? 0) > 1) {
        result.notCopied.push(notCopied('sameTarget'));
      } else if (
        tracks.some((track) => track.isMissing && key(track.filePath) === key(candidate.target))
      ) {
        // ファイルはないが、ライブラリの見つからない曲の場所（実装と同じく、コピー先にしない）
        result.notCopied.push(notCopied('targetRegistered'));
      } else if (tracks.some((track) => key(track.filePath) === key(candidate.target))) {
        if (copiedFrom.get(candidate.target) === candidate.track.filePath) {
          // 同じファイルを前にコピーした: コピー先の曲を参照する
          const slash = candidate.target.lastIndexOf('/');
          referenced.push({
            folder: candidate.target.slice(0, slash),
            fileName: candidate.target.slice(slash + 1)
          });
          placed.set(candidate.track.filePath, candidate.target);
        } else {
          result.notCopied.push(notCopied('targetExists'));
        }
      } else {
        copies.push(candidate);
      }
    }

    const requiredBytes = copies.reduce((sum, { track }) => sum + track.fileSize, 0);
    if (requiredBytes > 0 && requiredBytes + COPY_SPACE_MARGIN_BYTES > musicFolderFreeBytes) {
      return { kind: 'notEnoughSpace', requiredBytes, freeBytes: musicFolderFreeBytes };
    }

    for (const folder of new Set(referenced.map((source) => source.folder))) {
      const fileNames = referenced
        .filter((source) => source.folder === folder)
        .map((source) => source.fileName);
      mergeImportResult(result, await importAudioFiles(folder, fileNames, duplicateAction));
    }
    for (const [index, { track, target }] of copies.entries()) {
      // 中止を頼まれたら、次の曲はコピーしない（コピーした曲は残る）
      if (isImportCancelled()) {
        result.cancelled = true;
        break;
      }
      options.emit('importProgress', {
        phase: 'copying',
        current: index + 1,
        total: copies.length,
        currentFile: track.fileName
      });
      await sleep(IMPORT_STEP_MS);
      tracks.push({
        ...track,
        filePath: target,
        fileName: target.slice(target.lastIndexOf('/') + 1)
      });
      copiedFrom.set(target, track.filePath);
      placed.set(track.filePath, target);
      musicFolderFreeBytes -= track.fileSize;
      result.importedCount++;
      result.copiedCount++;
    }
    return { kind: 'imported', result };
  }

  /**
   * 預かっているフォルダを、選んだ方法で取り込む（Rustの`import_pending_folders`）
   *
   * 音楽フォルダへコピーできなかった場合は、預かったままにする。
   */
  async function importPendingFolders(
    mode: FolderImportMode,
    duplicateAction: DuplicateAction
  ): Promise<ImportOutcome> {
    const targets = pendingImport;
    if (!targets) fail('NOT_FOUND', '取り込むフォルダがありません');
    pendingImport = null;
    let musicFolder: MockLibraryFolder | null = null;
    if (mode === 'copy') {
      musicFolder = libraryFolders.find((folder) => folder.isMusicFolder) ?? null;
      if (!musicFolder) fail('NOT_FOUND', '音楽フォルダが設定されていません');
    }
    const { outcome } = await cancellableImport(() =>
      runImport(targets, duplicateAction, musicFolder)
    );
    // 預かり直す（その間に新しく預かったものは置き換えない）
    if (outcome.kind !== 'imported') pendingImport ??= targets;
    return outcome;
  }

  // ---- ライブラリフォルダ（src-tauri/src/library_folder.rsに対応） ----

  /** フォルダのパスの末尾の区切り文字を除く（ルートは残す。Rustの`normalize_folder_path`と同じ） */
  function normalizeFolderPath(path: string): string {
    const trimmed = path.replace(/[\\/]+$/, '');
    return trimmed === '' || trimmed.endsWith(':') ? path : trimmed;
  }
  /** フォルダ内のファイルのパスの接頭辞（Rustの`track_path_prefix`と同じ） */
  const folderPrefix = (folder: string) => (/[\\/]$/.test(folder) ? folder : `${folder}/`);
  const isSameOrWithin = (path: string, folder: string) =>
    path === folder || path.startsWith(folderPrefix(folder));
  const tracksUnder = (folder: string) =>
    tracks.filter((track) => track.filePath.startsWith(folderPrefix(folder)));

  /**
   * 再スキャンの進み具合を送る（実装は、追加・変更のあったファイルを読むたびに送る。モックは、
   * フォルダの最初の数曲を読んだことにして、進捗の表示を確かめられるようにする）
   */
  /**
   * 中止できる再スキャン（設定の画面から始めたもの）を実行中か、中止を頼まれたか
   * （Rustの`RescanCancel`。場所の付け替えなど、ほかの再スキャンは、中止の印を見ない）
   */
  let rescanCancel = { active: false, requested: false };

  /**
   * 再スキャンの進み具合を送る
   * @returns 中止を頼まれて、途中でやめたか（中止できる再スキャンの時だけ）
   */
  async function sendRescanProgress(folder: string): Promise<boolean> {
    const files = tracksUnder(folder).slice(0, RESCAN_PROGRESS_STEPS);
    for (const [index, track] of files.entries()) {
      if (rescanCancel.active && rescanCancel.requested) return true;
      options.emit('libraryScanProgress', {
        current: index + 1,
        total: files.length,
        currentFile: track.fileName
      });
      await sleep(IMPORT_STEP_MS);
    }
    return false;
  }

  /**
   * 選んだ曲（選んだ順）の、変換の計画（Rustの`transcode::plan`）
   * @param exportFolder - 書き出すフォルダ（選ぶ前はnull。その間は、同じ名前のファイルを調べない）
   */
  function conversionPlan(
    trackIds: string[],
    convertOptions: ConvertOptions,
    exportFolder: string | null
  ) {
    if (trackIds.length === 0) fail('VALIDATION', '変換する曲が指定されていません');
    trackIds.forEach(validateTrackId);
    const { format, mode } = convertOptions;
    if (
      format === 'aac' &&
      !(AAC_BITRATES_KBPS as readonly number[]).includes(convertOptions.aacBitrateKbps)
    ) {
      fail('VALIDATION', 'AACのビットレートが選べる値ではありません');
    }
    const template = parseOrganizeTemplate(convertOptions.template);
    const extension = `.${CONVERT_OUTPUTS[format].extension}`;
    const key = (path: string) => path.normalize('NFC').toLowerCase();
    // 実装と同じく、可逆かどうかは拡張子で決める（形式の名前ではなく）
    const isLossless = (track: Track) => {
      const sourceExtension = track.fileName.split('.').pop()!.toLowerCase();
      if (LOSSLESS_EXTENSIONS.includes(sourceExtension)) return true;
      return sourceExtension === 'm4a' ? (track.bitrate ?? 0) > 500 : false;
    };

    const entries: ConvertEntry[] = [];
    const candidates: { index: number; track: Track; output: string }[] = [];
    const selected = [...new Set(trackIds)]
      .map((id) => tracks.find((track) => track.id === id))
      .filter((track) => track !== undefined);
    for (const track of selected) {
      const entry: ConvertEntry = {
        trackId: track.id,
        sourceName: track.fileName,
        outputPath: null,
        status: 'convert',
        sourceLossless: isLossless(track)
      };
      if (track.isMissing) {
        entry.status = 'missing';
      } else if (mode === 'export') {
        const relative = organizedRelativePath(template, track, extension);
        entry.outputPath = relative;
        candidates.push({
          index: entries.length,
          track,
          output: exportFolder === null ? relative : `${exportFolder}/${relative}`
        });
      } else {
        const output = track.filePath.replace(/\.[^./]+$/, '') + extension;
        entry.outputPath = output.slice(output.lastIndexOf('/') + 1);
        candidates.push({ index: entries.length, track, output });
      }
      entries.push(entry);
    }

    const users: Record<string, number> = Object.create(null);
    for (const { output } of candidates) users[key(output)] = (users[key(output)] ?? 0) + 1;
    const conversions: { track: Track; output: string }[] = [];
    for (const { index, track, output } of candidates) {
      const occupied =
        mode === 'replace'
          ? key(output) !== key(track.filePath) &&
            tracks.some((other) => key(other.filePath) === key(output))
          : exportFolder !== null && exportedPaths.has(key(output));
      if (users[key(output)] > 1) {
        entries[index].status = 'sameTarget';
      } else if (occupied) {
        entries[index].status = 'targetExists';
      } else {
        conversions.push({ track, output });
      }
    }
    return { entries, conversions };
  }

  /**
   * 選んだ曲を変換する（Rustの`commands/convert.rs`）
   *
   * 実ファイルはないため、書き出しは場所を覚えるだけにし、置き換えは曲の場所と形式を書き換える。
   */
  async function convertTracks(
    trackIds: string[],
    convertOptions: ConvertOptions
  ): Promise<ConvertResult | null> {
    // 入力の誤りは、実行中かどうかを調べる前に知らせる
    conversionPlan(trackIds, convertOptions, null);
    if (conversionJob.running) fail('BUSY', '形式の変換を実行中です');
    const { format, mode } = convertOptions;
    const exportFolder = mode === 'export' ? convertExportFolder : null;
    // 書き出すフォルダを選ぶダイアログで、選ばなかった
    if (mode === 'export' && exportFolder === null) return null;

    const { entries, conversions } = conversionPlan(trackIds, convertOptions, exportFolder);
    const result: ConvertResult = {
      convertedCount: 0,
      skippedCount: entries.filter((entry) => entry.status !== 'convert').length,
      failedCount: 0,
      errors: [],
      cancelled: false
    };
    const output = CONVERT_OUTPUTS[format];
    const bitrate = output.bitrate ?? convertOptions.aacBitrateKbps;
    Object.assign(conversionJob, { running: true, cancelled: false });
    let libraryChanged = false;
    try {
      for (const conversion of conversions) {
        if (conversionJob.cancelled) break;
        await sleep(CONVERT_STEP_MS);
        if (conversionJob.cancelled) break;
        const { track } = conversion;
        const sourceName = track.fileName;
        const converted = {
          filePath: conversion.output,
          fileName: conversion.output.slice(conversion.output.lastIndexOf('/') + 1),
          format: fileFormatName(output.extension),
          bitrate
        };
        if (mode === 'replace') {
          Object.assign(track, converted, { updatedAt: now() });
          libraryChanged = true;
        } else {
          exportedPaths.add(conversion.output.normalize('NFC').toLowerCase());
          if (convertOptions.addToLibrary) {
            tracks.push({
              ...structuredClone(track),
              ...converted,
              id: crypto.randomUUID(),
              isFavorite: false,
              playCount: 0,
              skipCount: 0,
              lastPlayedAt: null,
              createdAt: now(),
              updatedAt: now()
            });
            libraryChanged = true;
          }
        }
        result.convertedCount++;
        options.emit('convertProgress', {
          current: result.convertedCount,
          total: conversions.length,
          currentFile: sourceName
        });
      }
      result.cancelled = conversionJob.cancelled;
    } finally {
      conversionJob.running = false;
    }
    if (libraryChanged) options.emit('libraryChanged', null);
    return result;
  }

  /** 音量の解析で、曲をまとめるアルバムのキー（Rustの`loudness_scan::album_key`。アルバムのない曲はnull） */
  const loudnessAlbumKey = (track: Track) =>
    track.album ? `${track.album}\n${groupArtist(track) ?? ''}` : null;

  /**
   * 音量を解析して、ゲインとピークを曲に記録する（Rustの`loudness_scan`の、まとまりごとの解析）
   *
   * 実ファイルはないため、ゲインは曲の長さから決まる値にする（同じ曲は、何度解析しても同じ値）。
   * アルバムのゲインは、アルバムの曲のゲインの平均にする。
   */
  async function startLoudnessScan(trackIds: string[] | null): Promise<LoudnessScanResult> {
    if (trackIds !== null) {
      if (trackIds.length === 0) fail('VALIDATION', '解析する曲が指定されていません');
      trackIds.forEach(validateTrackId);
    }
    if (loudnessScan.running) fail('BUSY', '音量の解析を実行中です');

    const selected = trackIds === null ? null : new Set(trackIds);
    const isTarget = (track: Track) =>
      selected === null ? track.replayGain.trackGain === null : selected.has(track.id);
    // まとまり（アルバムか、アルバムのない1曲）に分け、解析の要るまとまりだけを残す
    const groups: Record<string, Track[]> = Object.create(null);
    for (const track of tracks.filter((t) => !t.isMissing)) {
      (groups[loudnessAlbumKey(track) ?? `\n${track.id}`] ??= []).push(track);
    }
    const units = Object.values(groups).filter(
      (unit) =>
        unit.some(isTarget) ||
        (selected === null &&
          loudnessAlbumKey(unit[0]) !== null &&
          unit.some((track) => track.replayGain.albumGain === null))
    );

    const result: LoudnessScanResult = {
      writtenCount: 0,
      unchangedCount: 0,
      errorCount: 0,
      errors: [],
      cancelled: false
    };
    Object.assign(loudnessScan, {
      running: true,
      cancelled: false,
      current: 0,
      total: units.reduce((sum, unit) => sum + unit.length, 0)
    });
    const gainOf = (track: Track) => -(((track.duration ?? 0) % 90) / 10) - 3;
    try {
      for (const unit of units) {
        // 1. まとまりの全曲を読む（中断したら、このまとまりには何も書かない）
        for (const track of unit) {
          if (loudnessScan.cancelled) break;
          await sleep(LOUDNESS_SCAN_STEP_MS);
          loudnessScan.current++;
          options.emit('loudnessScanProgress', {
            current: loudnessScan.current,
            total: loudnessScan.total,
            currentFile: track.fileName
          });
        }
        if (loudnessScan.cancelled) break;

        // 2. 値を決めて書く
        const isAlbum = loudnessAlbumKey(unit[0]) !== null;
        const albumGain =
          Math.round((unit.reduce((sum, track) => sum + gainOf(track), 0) / unit.length) * 100) /
          100;
        for (const track of unit) {
          const next = { ...track.replayGain };
          if (isTarget(track)) Object.assign(next, { trackGain: gainOf(track), trackPeak: 0.95 });
          if (isAlbum) Object.assign(next, { albumGain, albumPeak: 0.95 });
          if (JSON.stringify(next) === JSON.stringify(track.replayGain)) {
            result.unchangedCount++;
          } else {
            track.replayGain = next;
            result.writtenCount++;
          }
        }
      }
      result.cancelled = loudnessScan.cancelled;
    } finally {
      loudnessScan.running = false;
    }
    if (result.writtenCount > 0) options.emit('libraryChanged', null);
    options.emit('loudnessScanFinished', result);
    return result;
  }

  /** 曲の解析の状態（Rustの`music_analysis::status`） */
  function musicAnalysisStatus(): MusicAnalysisStatus {
    const present = tracks.filter((track) => !track.isMissing);
    const results = present.map((track) => musicFeatures.get(track.id));
    return {
      available: true,
      running: musicAnalysis.running,
      total: present.length,
      analyzed: results.filter((result) => result).length,
      failed: results.filter((result) => result === null).length
    };
  }

  /**
   * 曲の解析を、バックグラウンドで進める（Rustの`music_analysis::analyze_pending`。実ファイルはないため、
   * テンポとキーは曲の長さから決まる値にする）
   *
   * 解析の途中に外した曲は飛ばし、一覧を終えたら、解析の途中に読み込んだ曲を拾い直して続ける。
   */
  async function runMusicAnalysis(): Promise<void> {
    const pendingTracks = () =>
      tracks
        .filter((track) => !track.isMissing && !musicFeatures.has(track.id))
        .sort((a, b) => b.playCount - a.playCount);
    try {
      for (let pending = pendingTracks(); pending.length > 0; pending = pendingTracks()) {
        for (const track of pending) {
          if (musicAnalysis.cancelled) return;
          await sleep(MUSIC_ANALYSIS_STEP_MS);
          if (!tracks.includes(track) || track.isMissing) continue;
          const duration = track.duration ?? 0;
          musicFeatures.set(
            track.id,
            MUSIC_ANALYSIS_UNSUPPORTED_FORMATS.includes(track.format.toLowerCase())
              ? null
              : { bpm: 80 + (duration % 80), key: duration % 24 }
          );
          options.emit('musicAnalysisProgress', musicAnalysisStatus());
        }
      }
    } finally {
      musicAnalysis.running = false;
      options.emit('musicAnalysisProgress', musicAnalysisStatus());
    }
  }

  /**
   * AIシャッフルで、今の曲の次に足す曲を選ぶ（Rustの`ai_shuffle::pick`を簡単にしたもの。選び方は
   * 設定の`aiShuffleMode`。テンポとキーは、曲の解析の結果があれば使う）
   */
  function pickAiShuffleTrack(currentTrackId: string, excludedTrackIds: string[]): Track | null {
    validateTrackId(currentTrackId);
    excludedTrackIds.forEach(validateTrackId);
    const current = tracks.find((track) => track.id === currentTrackId);
    const choose = (excluded: Set<string>): Track | null => {
      const pool = tracks
        .filter(
          (track) => !track.isMissing && track.id !== currentTrackId && !excluded.has(track.id)
        )
        .sort(() => Math.random() - 0.5);
      if (pool.length === 0) return null;
      const scoreOf = (track: Track): number => {
        switch (settings.aiShuffleMode) {
          case 'frequentlyPlayed':
            return track.playCount;
          case 'rarelyPlayed':
            return -track.playCount;
          case 'similar': {
            if (!current) return 0;
            const a = musicFeatures.get(current.id);
            const b = musicFeatures.get(track.id);
            let score = 0;
            if (a && b && Math.abs(a.bpm - b.bpm) / a.bpm < 0.1) score += 2;
            if (a && b && a.key === b.key) score += 1.5;
            if (current.genre && current.genre === track.genre) score += 1.5;
            if (current.artist && current.artist === track.artist) score += 1;
            if (current.year && track.year && Math.abs(current.year - track.year) <= 5)
              score += 0.5;
            return score;
          }
        }
      };
      const ranked = pool
        .map((track) => ({ track, score: scoreOf(track) }))
        .filter(({ score }) => settings.aiShuffleMode === 'rarelyPlayed' || score > 0)
        .sort((a, b) => b.score - a.score)
        .slice(0, AI_SHUFFLE_CANDIDATE_LIMIT)
        .map(({ track }) => track);
      const choices = ranked.length > 0 ? ranked : pool;
      return choices[Math.floor(Math.random() * choices.length)];
    };
    return choose(new Set(excludedTrackIds)) ?? choose(new Set());
  }

  /**
   * 選んだ曲（選んだ順）の、ファイルの整理の計画（Rustの`commands/organize.rs`の`build_plan`）
   *
   * 音楽フォルダへ集める時は、設定の音楽フォルダの書式を使う（`templateText`は使わない）。
   */
  function organizePlan(
    trackIds: string[],
    templateText: string,
    organizeDestination: OrganizeDestination
  ) {
    if (trackIds.length === 0) fail('VALIDATION', '整理する曲が指定されていません');
    trackIds.forEach(validateTrackId);
    let musicFolder: MockLibraryFolder | null = null;
    if (organizeDestination === 'musicFolder') {
      musicFolder = libraryFolders.find((folder) => folder.isMusicFolder) ?? null;
      if (!musicFolder) fail('NOT_FOUND', '音楽フォルダが設定されていません');
      if (!musicFolder.exists) {
        fail('NOT_FOUND', `音楽フォルダが見つかりません: ${musicFolder.path}`);
      }
    }
    const template = parseOrganizeTemplate(
      musicFolder ? settings.musicFolderTemplate : templateText
    );
    const selected = [...new Set(trackIds)]
      .map((id) => tracks.find((track) => track.id === id))
      .filter((track) => track !== undefined);
    const plan = planOrganize(
      selected,
      libraryFolders.map((folder) => folder.path),
      template,
      tracks,
      musicFolder?.path ?? null
    );
    const copies = plan.moves.filter((move) => move.copy);
    const copyBytes = copies.reduce(
      (sum, move) => sum + (tracks.find((track) => track.id === move.trackId)?.fileSize ?? 0),
      0
    );
    return { ...plan, copyCount: copies.length, copyBytes, musicFolder };
  }

  /**
   * インポートしたフォルダを記録する（フォルダ同士は入れ子にしない）
   *
   * 新しく登録するフォルダは、まとめる中のフォルダの読み込まないフォルダを引き継ぐ（Rustの
   * `import_exclusions`。モックはファイルシステムを読まないため、既知のアプリのフォルダは入れない）。
   * まとめる中のフォルダが音楽フォルダなら、新しく登録するフォルダを音楽フォルダにする。
   *
   * @returns 記録したフォルダ（同じフォルダを含む。登録済みのフォルダの中ならnull）
   */
  function registerLibraryFolder(path: string): MockLibraryFolder | null {
    const same = libraryFolders.find((folder) => folder.path === path);
    if (same) {
      same.lastScannedAt = now();
      return same;
    }
    if (libraryFolders.some((folder) => isSameOrWithin(path, folder.path))) return null;
    const nested = libraryFolders.filter((folder) => isSameOrWithin(folder.path, path));
    libraryFolders = libraryFolders.filter((folder) => !nested.includes(folder));
    const registered: MockLibraryFolder = {
      id: crypto.randomUUID(),
      path,
      exists: true,
      addedAt: now(),
      lastScannedAt: now(),
      exclusions: nested.flatMap((folder) =>
        folder.exclusions.map((exclusion) => ({
          id: crypto.randomUUID(),
          path: `${folder.path}/${exclusion.path}`.slice(folderPrefix(path).length)
        }))
      ),
      isMusicFolder: nested.some((folder) => folder.isMusicFolder),
      // モックでは、`/Volumes/NAS`の下をネットワーク上のボリュームとする（Rustは`mount`の出力で調べる）
      isNetwork: isSameOrWithin(path, '/Volumes/NAS')
    };
    libraryFolders.push(registered);
    return registered;
  }

  /** 変更のなかった再スキャンの結果 */
  const unchangedRescanResult = (): RescanResult => ({
    addedCount: 0,
    updatedCount: 0,
    relinkedCount: 0,
    missingCount: 0,
    restoredCount: 0,
    errorCount: 0,
    errors: [],
    missingSkipped: false,
    cancelled: false
  });

  function findLibraryFolder(folderId: string) {
    if (!UUID_PATTERN.test(folderId)) fail('VALIDATION', '不正なライブラリフォルダID形式です');
    const folder = libraryFolders.find((f) => f.id === folderId);
    if (!folder) fail('NOT_FOUND', 'ライブラリフォルダが見つかりません');
    return folder;
  }

  /** 読み込まないフォルダと、それを持つライブラリフォルダ */
  function findExclusion(exclusionId: string) {
    if (!UUID_PATTERN.test(exclusionId)) {
      fail('VALIDATION', '不正な読み込まないフォルダのID形式です');
    }
    for (const folder of libraryFolders) {
      const exclusion = folder.exclusions.find((e) => e.id === exclusionId);
      if (exclusion) return { folder, exclusion };
    }
    fail('NOT_FOUND', '読み込まないフォルダが見つかりません');
  }

  /** 読み込まないフォルダの中にある曲 */
  const tracksInExclusion = (folder: MockLibraryFolder, relative: string) =>
    tracksUnder(`${folder.path}/${relative}`);

  /** 読み込まないフォルダの追加で、選んだことにするフォルダ（Rust側のダイアログの代わり） */
  function pickExclusionFolder(folder: MockLibraryFolder): string | null {
    if (exclusionFolder !== undefined) return exclusionFolder;
    // 曲のある、まだ読み込まないフォルダにしていない最初のフォルダ（アーティストのフォルダ）
    const firstSegments = tracksUnder(folder.path)
      .map((track) => track.filePath.slice(folderPrefix(folder.path).length).split('/')[0])
      .filter((segment) => !folder.exclusions.some((e) => isSameOrWithin(segment, e.path)))
      .sort(compareAsc);
    return firstSegments.length > 0 ? `${folder.path}/${firstSegments[0]}` : null;
  }

  /** 選んだフォルダを、ライブラリフォルダからの相対パスにする（Rustの`relative_to_folder`） */
  function relativeToFolder(folder: MockLibraryFolder, selected: string): string {
    const path = normalizeFolderPath(selected);
    if (path === folder.path) {
      fail('VALIDATION', 'ライブラリフォルダそのものは、読み込まないフォルダにできません');
    }
    if (!isSameOrWithin(path, folder.path)) {
      fail('VALIDATION', 'ライブラリフォルダの中のフォルダを選んでください');
    }
    return path.slice(folderPrefix(folder.path).length);
  }

  /** 付け替えると、パスの先頭を付け替えた曲の新しいパス（Rustの`replace_track_path_prefix`） */
  const relocatedPath = (track: Track, from: string, to: string) =>
    `${folderPrefix(to)}${track.filePath.slice(folderPrefix(from).length)}`;

  /**
   * 付け替えられない場所なら、その理由（Rustの`relocation_blocker`。付け替えられる場所ならnull）
   *
   * 今の場所・ほかのライブラリフォルダ・転送先デバイスのフォルダと重なる場所と、付け替えるとほかの曲と
   * 同じパスになる曲がある場所には付け替えない。
   */
  function relocationBlocker(
    folder: MockLibraryFolder,
    path: string
  ): Exclude<FolderRelocation, { kind: 'ready' }> | null {
    const overlaps = (a: string, b: string) => isSameOrWithin(a, b) || isSameOrWithin(b, a);
    if (overlaps(path, folder.path)) return { kind: 'overlapsCurrent', path };
    const other = libraryFolders.find((f) => f !== folder && overlaps(path, f.path));
    if (other) return { kind: 'overlapsLibraryFolder', path, libraryFolderPath: other.path };
    const device = syncDevices.find((d) => overlaps(path, d.path));
    if (device) return { kind: 'overlapsDevice', path, deviceName: device.name };
    const moved = tracksUnder(folder.path);
    const otherPaths = new Set(
      tracks.filter((track) => !moved.includes(track)).map((track) => track.filePath)
    );
    const conflictCount = moved.filter((track) =>
      otherPaths.has(relocatedPath(track, folder.path, path))
    ).length;
    if (conflictCount > 0) return { kind: 'conflicts', path, conflictCount };
    return null;
  }

  // ---- 転送先デバイス（src-tauri/src/device.rs・commands/devices.rsに対応） ----
  //
  // 実ファイルは存在しないため、デバイス上の曲は「コピー済みのトラックIDの集合」で表す
  // （配置の決定・リネーム・プレイリストのファイルの書き出しは再現しない）。

  function findSyncDevice(deviceId: string): MockSyncDevice {
    if (!UUID_PATTERN.test(deviceId)) fail('VALIDATION', '不正なデバイスID形式です');
    const device = syncDevices.find((d) => d.id === deviceId);
    if (!device) fail('NOT_FOUND', 'デバイスが見つかりません');
    return device;
  }

  /** デバイス名をバリデーションし、前後の空白を除いた名前を返す */
  function validateDeviceName(name: string): string {
    const trimmed = name.trim();
    if (!trimmed) fail('VALIDATION', 'デバイス名を入力してください');
    if ([...trimmed].length > 100) fail('VALIDATION', 'デバイス名は100文字以内で入力してください');
    if (/\p{Cc}/u.test(trimmed)) fail('VALIDATION', 'デバイス名に使用できない文字が含まれています');
    return trimmed;
  }

  /** 転送先にするフォルダを検証する（ライブラリフォルダと重なるフォルダは使えない） */
  function validateDeviceFolder(folderPath: string): string {
    const path = normalizeFolderPath(folderPath);
    const overlaps = libraryFolders.some(
      (folder) => isSameOrWithin(path, folder.path) || isSameOrWithin(folder.path, path)
    );
    if (overlaps) fail('VALIDATION', 'ライブラリフォルダと重なるフォルダは、転送先にできません');
    return path;
  }

  /** デバイスで選んだプレイリスト（削除済みのプレイリストは含めない） */
  const selectedPlaylists = (device: MockSyncDevice) =>
    playlists.filter((playlist) => device.playlistIds.includes(playlist.id));
  /** デバイスで選んだオートプレイリスト（削除済みのものは含めない） */
  const selectedSmartPlaylists = (device: MockSyncDevice) =>
    smartPlaylists.filter((playlist) => device.smartPlaylistIds.includes(playlist.id));
  /**
   * デバイスに同期するプレイリスト・オートプレイリスト（どちらも`.m3u8`を書き出す）。全曲を同期する
   * デバイスでは、選んだものによらず、すべて（Rustの`source_playlists`。ADR-135）
   */
  const devicePlaylists = (device: MockSyncDevice) =>
    device.syncAll ? playlists : selectedPlaylists(device);
  const deviceSmartPlaylists = (device: MockSyncDevice) =>
    device.syncAll ? smartPlaylists : selectedSmartPlaylists(device);
  /** デバイスに同期するプレイリスト・オートプレイリストの数 */
  const devicePlaylistCount = (device: MockSyncDevice) =>
    devicePlaylists(device).length + deviceSmartPlaylists(device).length;

  const usedBytes = (device: MockSyncDevice) =>
    device.otherUsedBytes + [...device.copied.values()].reduce((sum, size) => sum + size, 0);

  function toSyncDevice(device: MockSyncDevice): SyncDevice {
    return {
      id: device.id,
      name: device.name,
      path: device.path,
      syncAll: device.syncAll,
      playlistIds: selectedPlaylists(device).map((playlist) => playlist.id),
      smartPlaylistIds: selectedSmartPlaylists(device).map((playlist) => playlist.id),
      removeUnselected: device.removeUnselected,
      pathTemplate: device.pathTemplate,
      copyExtras: device.copyExtras,
      transcode: { ...device.transcode },
      playlistFormat: device.playlistFormat,
      // 取り出せるのは、`/Volumes`の下のドライブにあり、接続されているデバイス（Rustはさらに、macOSだけ）
      ejectable: device.connected && /^\/Volumes\/[^/]+/.test(device.path),
      connected: device.connected,
      freeBytes: device.connected ? device.totalBytes - usedBytes(device) : null,
      totalBytes: device.connected ? device.totalBytes : null,
      createdAt: device.createdAt,
      lastSyncedAt: device.lastSyncedAt
    };
  }

  /** デバイスに同期する曲（全曲か、選んだプレイリスト・オートプレイリストの曲） */
  function tracksToSync(device: MockSyncDevice): Track[] {
    if (device.syncAll) return tracks;
    const ids = new Set(
      [
        ...devicePlaylists(device).flatMap(playlistTracks),
        ...deviceSmartPlaylists(device).flatMap(smartPlaylistTracks)
      ].map((track) => track.id)
    );
    return tracks.filter((track) => ids.has(track.id));
  }

  /**
   * 転送する時にAACに変換する曲か（Rustの`transcode_for`。可逆の形式は、モックでは形式の名前で決める。ADR-118）
   */
  function transcodes(device: MockSyncDevice, track: Track): boolean {
    const lossless = ['FLAC', 'WAV', 'AIFF', 'WV', 'WAVPACK', 'APE'].includes(
      track.format.toUpperCase()
    );
    switch (device.transcode.mode) {
      case 'off':
        return false;
      case 'lossless':
        return lossless;
      case 'aboveBitrate':
        return lossless || (track.bitrate ?? 0) > device.transcode.bitrateKbps;
    }
  }

  /** デバイス上のサイズ（変換する曲は、ビットレートと長さからの見積もり。Rustの`Transcode::estimated_size`） */
  function deviceSizeOf(device: MockSyncDevice, track: Track): number {
    if (!transcodes(device, track) || !track.duration) return track.fileSize;
    return ((device.transcode.bitrateKbps * 1000) / 8) * track.duration + 256 * 1024;
  }

  /** 同期でコピー・削除する曲を決める */
  function planSync(device: MockSyncDevice) {
    if (!device.connected) {
      fail(
        'NOT_FOUND',
        `デバイスが接続されていません: ${device.path}（接続されているか確認してください）`
      );
    }
    const selected = tracksToSync(device);
    const selectedIds = new Set(selected.map((track) => track.id));
    const toCopy = selected.filter((track) => !device.copied.has(track.id));
    const stale = [...device.copied.keys()].filter((id) => !selectedIds.has(id));
    const toDelete = device.removeUnselected ? stale : [];

    const copyBytes = toCopy.reduce((sum, track) => sum + deviceSizeOf(device, track), 0);
    const deleteBytes = toDelete.reduce((sum, id) => sum + (device.copied.get(id) ?? 0), 0);
    const freeBytes = device.totalBytes - usedBytes(device);
    const requiredBytes = Math.max(copyBytes - deleteBytes, 0);
    // 残すコピー済みの曲のうち、書式から求めた場所が記録と違う曲は、名前を変える
    // （大文字と小文字だけの違いは同じとみなす。Rustの`is_same_or_numbered`）
    const keptIds = [...device.copied.keys()].filter((id) => !toDelete.includes(id));
    const toRename = keptIds.filter((id) => {
      const track = tracks.find((t) => t.id === id);
      const recorded = device.copiedPaths.get(id);
      return (
        track !== undefined &&
        recorded !== undefined &&
        devicePathOf(track, device.pathTemplate).toLowerCase() !== recorded.toLowerCase()
      );
    });
    const keptCount = keptIds.length;
    const renameCount = toRename.length;
    const summary: DeviceSyncPlan = {
      copyCount: toCopy.length,
      copyBytes,
      deleteCount: toDelete.length,
      deleteBytes,
      renameCount,
      unchangedCount: keptCount - renameCount,
      playlistCount: devicePlaylistCount(device),
      transcodeCount: toCopy.filter((track) => transcodes(device, track)).length,
      missingSourceCount: 0,
      // 歌詞ファイル・フォルダの画像はモックにないため、ない（ADR-112）
      extraCopyCount: 0,
      extraCopyBytes: 0,
      extraDeleteCount: 0,
      freeBytes,
      requiredBytes,
      hasEnoughSpace: requiredBytes === 0 || requiredBytes + SYNC_SPACE_MARGIN_BYTES <= freeBytes,
      // 確認の画面の一覧（デバイス上の場所。Rustは先頭の`PLAN_ITEMS_LIMIT`件まで）
      copyPaths: toCopy.map((track) =>
        devicePathOf(track, device.pathTemplate, transcodes(device, track))
      ),
      deletePaths: toDelete.map((id) => device.copiedPaths.get(id) ?? id),
      renames: toRename.map((id) => {
        const track = tracks.find((t) => t.id === id);
        return {
          from: device.copiedPaths.get(id) ?? id,
          to: track ? devicePathOf(track, device.pathTemplate) : id
        };
      })
    };
    return { toCopy, toDelete, toRename, summary };
  }

  /** デバイスへ同期する（1曲ずつ進捗を送り、中止の要求があれば次の曲の前で止める） */
  async function runDeviceSync(deviceId: string): Promise<DeviceSyncResult> {
    const device = findSyncDevice(deviceId);
    if (isSyncRunning) fail('BUSY', '他のデバイスへの同期が実行中です');
    const { toCopy, toDelete, toRename, summary } = planSync(device);
    if (!device.syncAll && devicePlaylistCount(device) === 0) {
      fail('VALIDATION', '同期する対象（全曲またはプレイリスト）を選択してください');
    }
    if (!summary.hasEnoughSpace) fail('VALIDATION', 'デバイスの空き容量が足りません');

    isSyncRunning = true;
    isSyncCancelled = false;
    try {
      for (const id of toDelete) {
        device.copied.delete(id);
        device.copiedPaths.delete(id);
      }
      // 名前の変更（実装の順は、削除 → 名前の変更 → コピー）
      for (const id of toRename) {
        const track = tracks.find((t) => t.id === id);
        if (track) device.copiedPaths.set(id, devicePathOf(track, device.pathTemplate));
      }

      let copiedCount = 0;
      let bytesDone = 0;
      const progress = (current: number, currentFile: string, converting: boolean) =>
        options.emit('deviceSyncProgress', {
          deviceId,
          current,
          total: toCopy.length,
          bytesDone,
          bytesTotal: summary.copyBytes,
          currentFile,
          converting
        });
      for (const [index, track] of toCopy.entries()) {
        if (isSyncCancelled) break;
        const converting = transcodes(device, track);
        progress(index, track.fileName, converting);
        await sleep(SYNC_STEP_MS);
        const size = deviceSizeOf(device, track);
        device.copied.set(track.id, size);
        device.copiedPaths.set(track.id, devicePathOf(track, device.pathTemplate, converting));
        bytesDone += size;
        copiedCount++;
      }

      const cancelled = isSyncCancelled;
      if (!cancelled) {
        progress(toCopy.length, '', false);
        device.lastSyncedAt = now();
      }
      return {
        copiedCount,
        deletedCount: toDelete.length,
        renamedCount: summary.renameCount,
        extraCopiedCount: 0,
        extraDeletedCount: 0,
        playlistCount: cancelled ? 0 : summary.playlistCount,
        errorCount: 0,
        errors: [],
        cancelled
      };
    } finally {
      isSyncRunning = false;
    }
  }

  const handlers: MockCommandHandlers = {
    importFolder,
    importFiles: (duplicateAction) =>
      fileImportMode === 'cancel'
        ? null
        : startImport(importTargetsIn(PICKED_FILES_FOLDER, PICKED_FILE_NAMES), duplicateAction),
    // 実装は、OSのドラッグ用のペーストボードからパスを読む。モックは、名前のファイル（拡張子のない
    // 名前はフォルダ）があることにする
    importDroppedFiles: (names) =>
      startImport(importTargetsIn(DROPPED_FILES_FOLDER, names), 'Skip'),
    importPendingFolders,
    cancelPendingImport: () => {
      pendingImport = null;
      return null;
    },
    // 実行中の取り込みを、次の曲の前で止めさせる（実行中でなければ、何も起きない）
    cancelImport: () => {
      importCancel.requested = true;
      return null;
    },
    takeOpenedFiles: () => {
      const taken = openedFiles;
      openedFiles = { tracks: [], errors: [] };
      return taken;
    },
    // 実装は、アプリのログファイルに書く。モックは、コンソールに出す
    logFrontendMessage: (level, message) => {
      console.info(`[mock] Frontend log (${level}): ${message}`);
      return null;
    },
    takeStartupNotices: () => {
      const taken = startupNotices;
      startupNotices = [];
      return taken;
    },
    getAllTracks: () => tracksWhere(() => true),
    // 実装と同じく、空白で区切った語をすべて含む曲を返す（途中の一致。大文字と小文字・
    // 全角と半角・ひらがなとカタカナを同じとみなす）
    searchTracks: (query) => {
      const terms = searchTerms(query);
      if (terms.length === 0) return [];
      return tracksWhere((track) =>
        matchesSearchTerms(
          [
            track.title,
            track.artist,
            track.album,
            track.genre,
            track.albumArtist,
            track.details.composer
          ],
          terms
        )
      );
    },
    getUniqueArtists: () => uniqueValues('artist'),
    getUniqueAlbums: () => uniqueValues('album'),
    getUniqueGenres: () => uniqueValues('genre'),
    // 「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる
    getAlbums: () => {
      const sorted = tracks
        .filter((track) => track.album !== null)
        .sort(orderBy((t) => t.album, groupArtist, ...albumTrackOrder));
      return [...groupBy(sorted, (track) => JSON.stringify([track.album, groupArtist(track)]))]
        .map(([, items]) => toAlbumSummary(items[0].album ?? '', groupArtist(items[0]), items))
        .sort(bySortName);
    },
    getAlbumTracks: (album, artist) =>
      tracks
        .filter((track) => track.album === album && groupArtist(track) === artist)
        .sort(orderBy(...albumTrackOrder)),
    // アルバムアーティスト（なければ曲のアーティスト。複数ある曲は、それぞれ）でまとめる
    getArtists: () =>
      [...tracksByValues(listedArtists)]
        .map(([name, items]): ArtistSummary => {
          const albums = toAlbumGroups(items);
          return {
            name,
            // 読みは、アーティストが1つの曲のものを使う（複数ある曲の読みは、順に対応させる）
            sortName: firstSortName(items, (track) => listedArtistSort(track, name)),
            albumCount: albums.length,
            trackCount: items.length,
            totalDuration: sumDuration(items),
            // 詳細で最初に表示するアルバムの最初の曲
            representativeTrackId: albums[0]?.representativeTrackId ?? ''
          };
        })
        .sort(bySortName),
    getArtistAlbums: (artist) =>
      toAlbumGroups(tracks.filter((track) => listedArtists(track).includes(artist))),
    // アルバムをまとめたアーティストで取得する（複数のアーティストの曲を分けない。アルバムのない曲は含めない）
    getAlbumArtistAlbums: (artist) =>
      toAlbumGroups(
        tracks.filter((track) => track.album !== null && groupArtist(track) === artist)
      ),
    // ジャンルが複数ある曲は、それぞれのジャンルに入る
    getGenres: () =>
      [...tracksByValues((track) => splitValues(track.genre))]
        .map(([name, items]): GenreSummary => ({
          name,
          trackCount: items.length,
          totalDuration: sumDuration(items),
          representativeTrackId: sortGenreTracks(items)[0]?.id ?? ''
        }))
        .sort(bySortName),
    getGenreTracks: (genre) =>
      sortGenreTracks(tracks.filter((track) => hasValue(track.genre, genre))),
    getTrackTags,
    // 実装と同じく、曲と同じ名前の.lrcファイルを優先し、なければ埋め込みの歌詞（タグ）を返す
    getTrackLyrics: (trackId) => {
      validateTrackId(trackId);
      findTrack(trackId);
      const lrc = FIXTURE_LRC_FILES.get(trackId);
      if (lrc !== undefined) return { text: lrc, source: 'lrcFile' };
      // 編集画面で入れた歌詞（空にした場合は、歌詞なし）を、最初からある歌詞より優先する
      const tags = fileOnlyTags.get(trackId);
      const embedded =
        tags && 'lyrics' in tags ? tags.lyrics : FIXTURE_EMBEDDED_LYRICS.get(trackId);
      return embedded ? { text: embedded, source: 'embedded' } : null;
    },
    updateTrackMetadata,
    updateMultipleTracksMetadata: (trackIds, metadata) => {
      if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
      trackIds.forEach(validateTrackId);
      validateMetadataInput(metadata);
      // トランザクション相当: 全件の存在を確認してから更新する
      const targets = trackIds.map((id) => {
        const track = tracks.find((t) => t.id === id);
        if (!track) fail('NOT_FOUND', `トラックが見つかりません: ${id}`);
        return track;
      });
      const timestamp = now();
      for (const track of targets) applyPartialMetadata(track, metadata, timestamp);
      options.emit('tracksEdited', { trackIds, albumArt: false });
      // モックではファイルへの書き込みに失敗しない
      return {
        updatedCount: targets.length,
        failedCount: 0,
        errors: [],
        organized: keepMusicFolderOrganized(trackIds)
      };
    },
    applyMetadataChanges: (changes) => {
      if (changes.length === 0) fail('VALIDATION', '変更が指定されていません');
      // 1件でも不正な入力があれば、何も書き込まない
      for (const change of changes) {
        validateTrackId(change.trackId);
        validateMetadataInput(change.metadata);
      }
      const result: BulkUpdateResult = {
        updatedCount: 0,
        failedCount: 0,
        errors: [],
        organized: null
      };
      const updated: string[] = [];
      const timestamp = now();
      for (const { trackId, metadata } of changes) {
        const track = tracks.find((t) => t.id === trackId);
        // ファイルが見つからない・ライブラリにないトラックは、書き込めなかった曲として数える
        if (!track || track.isMissing) {
          result.failedCount++;
          result.errors.push(
            track
              ? `${track.filePath}: ファイルのオープンに失敗しました: No such file`
              : `トラックが見つかりません: ${trackId}`
          );
          continue;
        }
        applyPartialMetadata(track, metadata, timestamp);
        result.updatedCount++;
        updated.push(trackId);
      }
      result.organized = keepMusicFolderOrganized(updated);
      return result;
    },
    // モックでは、どの環境でも変換できることにする（実際は、macOSだけ）
    getConvertFormats: () => ['aac', 'alac', 'flac', 'wav', 'aiff'],
    planConversion: (trackIds, convertOptions) => ({
      entries: conversionPlan(trackIds, convertOptions, null).entries
    }),
    convertTracks,
    cancelConversion: () => {
      if (conversionJob.running) conversionJob.cancelled = true;
      return null;
    },
    getLoudnessScanStatus: () => ({
      running: loudnessScan.running,
      current: loudnessScan.running ? loudnessScan.current : 0,
      total: loudnessScan.running ? loudnessScan.total : 0,
      pendingCount: tracks.filter(
        (track) =>
          !track.isMissing &&
          (track.replayGain.trackGain === null ||
            (loudnessAlbumKey(track) !== null && track.replayGain.albumGain === null))
      ).length
    }),
    startLoudnessScan,
    cancelLoudnessScan: () => {
      if (loudnessScan.running) loudnessScan.cancelled = true;
      return null;
    },
    getMusicAnalysisStatus: () => musicAnalysisStatus(),
    startMusicAnalysis: () => {
      if (musicAnalysis.running) return null;
      Object.assign(musicAnalysis, { running: true, cancelled: false });
      options.emit('musicAnalysisProgress', musicAnalysisStatus());
      void runMusicAnalysis();
      return null;
    },
    stopMusicAnalysis: () => {
      if (musicAnalysis.running) musicAnalysis.cancelled = true;
      return null;
    },
    deleteMusicAnalysis: () => {
      if (musicAnalysis.running) {
        fail('BUSY', '曲の解析を実行中です。中止してから削除してください');
      }
      musicFeatures.clear();
      return musicAnalysisStatus();
    },
    pickAiShuffleTrack,
    planFileOrganize: (trackIds, template, organizeDestination) => {
      const plan = organizePlan(trackIds, template, organizeDestination);
      return {
        entries: plan.entries,
        copyCount: plan.copyCount,
        copyBytes: plan.copyBytes,
        freeBytes: plan.musicFolder ? musicFolderFreeBytes : null
      };
    },
    // 実ファイルは存在しないため、動かせる曲は常に移せたものとして扱う（1曲ごとに進み具合を送り、
    // 中止されたら次の曲の前で止まる）
    organizeFiles: async (trackIds, template, organizeDestination) => {
      if (isOrganizing) fail('BUSY', 'ファイルの整理を実行中です');
      const { entries, moves, copyBytes, musicFolder } = organizePlan(
        trackIds,
        template,
        organizeDestination
      );
      if (
        musicFolder &&
        copyBytes > 0 &&
        copyBytes + COPY_SPACE_MARGIN_BYTES > musicFolderFreeBytes
      ) {
        fail(
          'VALIDATION',
          `音楽フォルダのドライブの空き容量が足りません（必要: ${copyBytes}バイト、空き: ${musicFolderFreeBytes}バイト）`
        );
      }
      isOrganizing = true;
      organizeCancelled = false;
      let movedCount = 0;
      try {
        for (const [index, move] of moves.entries()) {
          if (organizeCancelled) break;
          const track = tracks.find((t) => t.id === move.trackId);
          if (!track) continue;
          options.emit('organizeProgress', {
            current: index + 1,
            total: moves.length,
            currentFile: track.fileName
          });
          await sleep(ORGANIZE_STEP_MS);
          if (move.copy) musicFolderFreeBytes -= track.fileSize;
          track.filePath = move.to;
          track.fileName = move.to.slice(move.to.lastIndexOf('/') + 1);
          movedCount++;
        }
      } finally {
        isOrganizing = false;
      }
      if (movedCount > 0) options.emit('libraryChanged', null);
      return {
        movedCount,
        skippedCount: entries.filter(
          (entry) => entry.status !== 'move' && entry.status !== 'unchanged'
        ).length,
        failedCount: 0,
        errors: [],
        cancelled: organizeCancelled
      };
    },
    cancelFileOrganize: () => {
      if (isOrganizing) organizeCancelled = true;
      return null;
    },
    getAlbumArtInfo: (trackId) => {
      validateTrackId(trackId);
      const track = tracks.find((t) => t.id === trackId);
      if (!track) fail('NOT_FOUND', `トラックが見つかりません: ${trackId}`);
      return albumArtOf(track).info;
    },
    pickAlbumArt: () => {
      // 画像を選ぶダイアログ（Rust側が開く）の代わりに、決まった画像を選んだことにする（書き込まずに預かる）
      if (albumArtPickMode === 'cancel') return null;
      if (albumArtPickMode === 'tooLarge') fail('VALIDATION', '画像が大きすぎます（10MBまで）');
      const picture = ++pickedArtCount;
      pendingArt = { token: `mock-album-art-${picture}`, picture };
      return {
        token: pendingArt.token,
        dataUrl: createAlbumArt(`picked-${picture}`),
        mimeType: 'image/png',
        size: 512_000 + picture * 1_000,
        width: 1200,
        height: 1200
      };
    },
    setAlbumArt: (trackIds, token) => {
      validateAlbumArtTargets(trackIds);
      const held = pendingArt;
      if (!held || held.token !== token) {
        fail('VALIDATION', '画像が見つかりません。もう一度選んでください');
      }
      return writeAlbumArt(trackIds, (track) => {
        embeddedArt.set(track.id, held.picture);
        return true;
      });
    },
    openTrackEditor: (trackIds, sequence) => {
      if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
      trackIds.forEach(validateTrackId);
      sequence.forEach(validateTrackId);
      // CUEシートの曲は、編集できない（Rustの`ensure_no_cue_tracks`。ADR-123）
      if (tracks.some((track) => trackIds.includes(track.id) && track.cue !== null)) {
        fail(
          'VALIDATION',
          'CUEシートの曲は、ファイルを書き換える操作（タグ・アルバムアートの編集、ファイルの整理、形式の変換、音量の解析）に対応していません'
        );
      }
      // 並びは、1曲の編集で、その曲を含む時だけ預かる（Rustの`TrackEditorState::set`）
      const kept = trackIds.length === 1 && sequence.includes(trackIds[0]) ? sequence : [];
      saveEditorTracks(trackIds, kept);
      pendingArt = null;
      // ブラウザでは、開いたページを閉じたことが分からないため、開いた知らせ（`trackEditorChanged`。
      // メインウィンドウの覆い）は送らない（覆いは`__MUSPICE_MOCK__.emit`で確かめる）
      options.openWindow?.('/track-editor');
      return null;
    },
    getTrackEditorTracks: () =>
      loadEditorTracks().trackIds.flatMap((id) => tracks.filter((track) => track.id === id)),
    getTrackEditorPosition: () => {
      const { trackIds, sequence } = loadEditorTracks();
      const index = trackIds.length === 1 ? sequence.indexOf(trackIds[0]) : -1;
      return index < 0 ? null : { index, count: sequence.length };
    },
    // 並びの前後の曲へ移る（ライブラリから外された曲は飛ばす。Rustの`TrackEditorState::step`）
    moveTrackEditor: (offset) => {
      const { trackIds, sequence } = loadEditorTracks();
      let index = trackIds.length === 1 ? sequence.indexOf(trackIds[0]) : -1;
      if (index < 0 || offset === 0) return false;
      const step = offset > 0 ? 1 : -1;
      let remaining = Math.abs(offset);
      while (remaining > 0) {
        index += step;
        if (index < 0 || index >= sequence.length) return false;
        // ライブラリから外された曲と、CUEシートの曲（編集できない）は飛ばす
        if (tracks.some((track) => track.id === sequence[index] && track.cue === null)) {
          remaining--;
        }
      }
      saveEditorTracks([sequence[index]], sequence);
      pendingArt = null;
      return true;
    },
    removeAlbumArt: (trackIds) => {
      validateAlbumArtTargets(trackIds);
      return writeAlbumArt(trackIds, (track) => {
        // 埋め込みの画像がない曲は、書き換えない
        if (albumArtOf(track).info?.source !== 'embedded') return false;
        embeddedArt.set(track.id, null);
        return true;
      });
    },
    // 実装と同じく、前後の空白を除いた名前で作る
    createPlaylist: (name) => {
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      return newPlaylist(trimmed);
    },
    // ---- オートプレイリスト（ADR-127） ----
    getSmartPlaylists: () =>
      [...smartPlaylists]
        .sort((a, b) => a.position - b.position || a.createdAt.localeCompare(b.createdAt))
        .map((smartPlaylist) => ({ ...smartPlaylist })),
    createSmartPlaylist: (name, rules) => {
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      validateSmartRules(rules);
      validatePlaylistReferences(null, rules);
      const timestamp = now();
      const smartPlaylist: SmartPlaylist = {
        id: crypto.randomUUID(),
        name: trimmed,
        description: null,
        rules,
        position: nextPosition(smartPlaylists),
        createdAt: timestamp,
        updatedAt: timestamp
      };
      smartPlaylists.push(smartPlaylist);
      return { ...smartPlaylist };
    },
    updateSmartPlaylist: (smartPlaylistId, name, rules) => {
      const smartPlaylist = findSmartPlaylist(smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      validateSmartRules(rules);
      validatePlaylistReferences(smartPlaylistId, rules);
      smartPlaylist.name = trimmed;
      smartPlaylist.rules = rules;
      smartPlaylist.updatedAt = now();
      return null;
    },
    updateSmartPlaylistInfo: (smartPlaylistId, name, description) => {
      const smartPlaylist = findSmartPlaylist(smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      if (description !== null && [...description].length > 1000) {
        fail('VALIDATION', '説明は1000文字以内で入力してください');
      }
      smartPlaylist.name = trimmed;
      smartPlaylist.description = description?.trim() || null;
      smartPlaylist.updatedAt = now();
      return null;
    },
    reorderSmartPlaylists: (smartPlaylistIds) => {
      smartPlaylistIds.forEach((id, position) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
        const smartPlaylist = smartPlaylists.find((p) => p.id === id);
        if (smartPlaylist) smartPlaylist.position = position;
      });
      return null;
    },
    deleteSmartPlaylist: (smartPlaylistId) => {
      findSmartPlaylist(smartPlaylistId);
      smartPlaylists = smartPlaylists.filter((p) => p.id !== smartPlaylistId);
      return null;
    },
    getSmartPlaylistTracks: (smartPlaylistId) => {
      if (!UUID_PATTERN.test(smartPlaylistId)) {
        fail('VALIDATION', '不正なオートプレイリストID形式です');
      }
      const smartPlaylist = smartPlaylists.find((p) => p.id === smartPlaylistId);
      return smartPlaylist ? smartPlaylistTracks(smartPlaylist) : [];
    },
    saveSmartPlaylistAsPlaylist: (smartPlaylistId, name) => {
      const smartPlaylist = findSmartPlaylist(smartPlaylistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      return newPlaylist(
        trimmed,
        smartPlaylistTracks(smartPlaylist).map((track) => track.id)
      );
    },
    // 実装と同じく、同じ曲は最初の1回だけを入れ、見つからない曲があれば作らない
    createPlaylistWithTracks: (name, trackIds) => {
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      trackIds.forEach(validateTrackId);
      const unique = [...new Set(trackIds)];
      if (!unique.every((id) => tracks.some((track) => track.id === id))) {
        fail('NOT_FOUND', 'トラックが見つかりません');
      }
      return newPlaylist(trimmed, unique);
    },
    setPlaylistDescription: (playlistId, description) => {
      validatePlaylistId(playlistId);
      if (description !== null && [...description].length > 1000) {
        fail('VALIDATION', '説明は1000文字以内で入力してください');
      }
      const playlist = findPlaylist(playlistId);
      playlist.description = description?.trim() || null;
      playlist.updatedAt = now();
      return null;
    },
    getPlaylistFolders: () =>
      [...playlistFolders].sort(
        (a, b) => a.position - b.position || compareAsc(a.createdAt, b.createdAt)
      ),
    createPlaylistFolder: (name) => {
      const trimmed = name.trim();
      validatePlaylistFolderName(trimmed);
      const folder: PlaylistFolder = {
        id: crypto.randomUUID(),
        name: trimmed,
        position: nextPosition(playlistFolders),
        createdAt: now()
      };
      playlistFolders.push(folder);
      return folder;
    },
    renamePlaylistFolder: (folderId, name) => {
      const folder = findPlaylistFolder(folderId);
      const trimmed = name.trim();
      validatePlaylistFolderName(trimmed);
      folder.name = trimmed;
      return null;
    },
    // 実装と同じく、中のプレイリストは消さず、フォルダの外へ出す
    deletePlaylistFolder: (folderId) => {
      findPlaylistFolder(folderId);
      for (const playlist of playlists) {
        if (playlist.folderId === folderId) playlist.folderId = null;
      }
      playlistFolders = playlistFolders.filter((folder) => folder.id !== folderId);
      return null;
    },
    movePlaylist: (playlistId, folderId) => {
      validatePlaylistId(playlistId);
      if (folderId !== null && !UUID_PATTERN.test(folderId)) {
        fail('VALIDATION', '不正なフォルダID形式です');
      }
      const playlist = playlists.find((p) => p.id === playlistId);
      if (!playlist || (folderId !== null && !playlistFolders.some((f) => f.id === folderId))) {
        fail('NOT_FOUND', 'プレイリストまたはフォルダが見つかりません');
      }
      playlist.position = nextPosition(playlists);
      playlist.folderId = folderId;
      return null;
    },
    reorderPlaylists: (playlistIds) => {
      playlistIds.forEach(validatePlaylistId);
      playlistIds.forEach((id, position) => {
        const playlist = playlists.find((p) => p.id === id);
        if (playlist) playlist.position = position;
      });
      return null;
    },
    reorderPlaylistFolders: (folderIds) => {
      folderIds.forEach((id, position) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なフォルダID形式です');
        const folder = playlistFolders.find((f) => f.id === id);
        if (folder) folder.position = position;
      });
      return null;
    },
    countSmartPlaylistTracks: (rules) => {
      validateSmartRules(rules);
      return countSmartPlaylistTracks(tracks, rules, smartContext());
    },
    reshuffleSmartPlaylists: () => {
      shuffleSeed++;
      return null;
    },
    getPlaylists: () =>
      [...playlists]
        .sort((a, b) => compareAsc(b.createdAt, a.createdAt))
        .map((playlist) => ({
          ...playlist,
          tracks: [...playlist.tracks].sort((a, b) => a.position - b.position)
        })),
    // 実装と同じく、見つからないプレイリストは空の一覧を返す
    getPlaylistTracks: (playlistId) => {
      validatePlaylistId(playlistId);
      const playlist = playlists.find((p) => p.id === playlistId);
      return playlist ? playlistTracks(playlist) : [];
    },
    deletePlaylist: (playlistId) => {
      validatePlaylistId(playlistId);
      findPlaylist(playlistId);
      playlists = playlists.filter((playlist) => playlist.id !== playlistId);
      return null;
    },
    renamePlaylist: (playlistId, name) => {
      validatePlaylistId(playlistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      const playlist = findPlaylist(playlistId);
      playlist.name = trimmed;
      playlist.updatedAt = now();
      return null;
    },
    addTracksToPlaylist: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      if (trackIds.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      trackIds.forEach(validateTrackId);
      const playlist = playlists.find((p) => p.id === playlistId);
      // 実装と同じく、見つからないトラックがあれば1曲も追加しない
      if (!playlist || !trackIds.every((id) => tracks.some((track) => track.id === id))) {
        fail('NOT_FOUND', 'プレイリストまたはトラックが見つかりません');
      }
      const timestamp = now();
      let added = 0;
      for (const trackId of trackIds) {
        // 追加済みの場合は飛ばす
        if (playlist.tracks.some((entry) => entry.trackId === trackId)) continue;
        const lastPosition = Math.max(-1, ...playlist.tracks.map((entry) => entry.position));
        playlist.tracks.push({ trackId, position: lastPosition + 1, addedAt: timestamp });
        added++;
      }
      if (added > 0) playlist.updatedAt = timestamp;
      return added;
    },
    // 実装と同じく、入っていないトラックは飛ばし、外したトラック数を返す
    removeTracksFromPlaylist: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      if (trackIds.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      trackIds.forEach(validateTrackId);
      const playlist = findPlaylist(playlistId);
      const before = playlist.tracks.length;
      // 削除後はpositionを連番に振り直す
      playlist.tracks = playlist.tracks
        .filter((entry) => !trackIds.includes(entry.trackId))
        .sort((a, b) => a.position - b.position)
        .map((entry, position) => ({ ...entry, position }));
      const removed = before - playlist.tracks.length;
      if (removed > 0) playlist.updatedAt = now();
      return removed;
    },
    restorePlaylistTracks: (playlistId, entries) => {
      validatePlaylistId(playlistId);
      if (entries.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      for (const entry of entries) {
        validateTrackId(entry.trackId);
        if (!Number.isInteger(entry.position) || entry.position < 0) {
          fail('VALIDATION', '不正な位置です');
        }
        if (Number.isNaN(Date.parse(entry.addedAt))) {
          fail('VALIDATION', '不正な追加日時です');
        }
      }
      const playlist = findPlaylist(playlistId);
      // 位置の小さい順に、元の位置へ入れる（すでに入っている曲・ライブラリにない曲は飛ばす）
      const order = [...playlist.tracks].sort((a, b) => a.position - b.position);
      let restored = 0;
      for (const entry of [...entries].sort((a, b) => a.position - b.position)) {
        if (order.some((current) => current.trackId === entry.trackId)) continue;
        if (!tracks.some((track) => track.id === entry.trackId)) continue;
        order.splice(Math.min(entry.position, order.length), 0, { ...entry });
        restored++;
      }
      if (restored > 0) {
        playlist.tracks = order.map((entry, position) => ({ ...entry, position }));
        playlist.updatedAt = now();
      }
      return restored;
    },
    reorderPlaylistTracks: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      trackIds.forEach(validateTrackId);
      const playlist = findPlaylist(playlistId);
      trackIds.forEach((trackId, position) => {
        const entry = playlist.tracks.find((e) => e.trackId === trackId);
        if (entry) entry.position = position;
      });
      playlist.updatedAt = now();
      return null;
    },
    importM3uPlaylists: () => {
      // ファイルを選ぶダイアログ（Rust側が開く）の代わりに、選んだことにするファイルの結果を返す
      if (m3uImportMode === 'cancel') return [];
      const clean = m3uImportMode === 'clean';
      const baseName = clean ? 'ドライブ（MusicBee）' : '通勤（MusicBee）';
      let name = baseName;
      for (let number = 2; playlists.some((playlist) => playlist.name === name); number++) {
        name = `${baseName} (${number})`;
      }
      const trackIds = tracks
        .filter((track) => !track.isMissing)
        .slice(0, clean ? 4 : 6)
        .map((track) => track.id);
      const playlist = newPlaylist(name, trackIds);
      return [
        {
          fileName: `${baseName}.${clean ? 'm3u8' : 'm3u'}`,
          playlistId: playlist.id,
          playlistName: name,
          addedCount: trackIds.length,
          duplicateCount: clean ? 0 : 1,
          unmatchedCount: clean ? 0 : 2,
          unmatched: clean
            ? []
            : ['C:\\Music\\Unknown Artist\\99 Missing.mp3', 'http://example.com/radio.m3u'],
          error: null
        }
      ];
    },
    exportPlaylistM3u: (playlistId) => {
      validatePlaylistId(playlistId);
      const playlist = findPlaylist(playlistId);
      // 保存先を選ぶダイアログ（Rust側が開く）の代わりに、プレイリスト名のファイルへ書いたことにする
      // CUEシートの曲は書かない（ほかのアプリが読めるファイルがない。ADR-123）
      return {
        fileName: `${playlist.name}.m3u8`,
        trackCount: playlistTracks(playlist).filter((track) => track.cue === null).length
      };
    },
    // オートプレイリストは、今の条件に合う曲を書いたことにする
    exportSmartPlaylistM3u: (smartPlaylistId) => {
      const smartPlaylist = findSmartPlaylist(smartPlaylistId);
      return {
        fileName: `${smartPlaylist.name}.m3u8`,
        trackCount: smartPlaylistTracks(smartPlaylist).filter((track) => track.cue === null).length
      };
    },
    // フォルダを選ぶダイアログ（Rust側が開く）の代わりに、`setFolderResult`のフォルダへ、
    // プレイリストを書いたことにする（nullなら、選ばずに閉じた。オートプレイリストは書かない）
    exportAllPlaylistsM3u: () => {
      if (folderResult === null) return null;
      return {
        folder: normalizeFolderPath(folderResult),
        playlistCount: playlists.length
      };
    },
    savePlaybackState: (cursor, queue) => {
      if (queue) {
        [...queue.trackIds, ...(queue.originalTrackIds ?? [])].forEach(validateTrackId);
      }
      const trackIds = queue?.trackIds ?? playbackState.trackIds;
      const volume = cursor.volume;
      playbackState = {
        volume: volume !== null && Number.isFinite(volume) ? Math.max(0, Math.min(volume, 1)) : 1,
        shuffle: cursor.shuffle,
        aiShuffle: cursor.aiShuffle,
        repeat: cursor.repeat,
        // キューの外を指す位置は「何も再生していない」にする
        currentIndex:
          cursor.currentIndex !== null && cursor.currentIndex < trackIds.length
            ? cursor.currentIndex
            : null,
        trackIds,
        originalTrackIds: queue ? queue.originalTrackIds : playbackState.originalTrackIds
      };
      options.storage?.setItem(PLAYBACK_STATE_KEY, JSON.stringify(playbackState));
      return null;
    },
    getPlaybackState: () => {
      // 再生できる曲（ライブラリにあり、ファイルが見つかる曲）だけを残す
      const playable = new Map(
        tracks.filter((track) => !track.isMissing).map((track) => [track.id, track])
      );
      const queue: Track[] = [];
      let currentIndex: number | null = null;
      playbackState.trackIds.forEach((id, index) => {
        const track = playable.get(id);
        if (!track) return;
        // 再生していた曲（なくなっていれば、その次に残っている曲）の、除いた後の位置
        if (
          currentIndex === null &&
          playbackState.currentIndex !== null &&
          index >= playbackState.currentIndex
        ) {
          currentIndex = queue.length;
        }
        queue.push(track);
      });
      // 再生していた曲と、その後ろの曲がすべてなくなっていた: 前に残っている最後の曲を指す
      if (currentIndex === null && playbackState.currentIndex !== null && queue.length > 0) {
        currentIndex = queue.length - 1;
      }
      return {
        volume: playbackState.volume,
        shuffle: playbackState.shuffle,
        aiShuffle: playbackState.aiShuffle ?? false,
        repeat: playbackState.repeat,
        queue,
        originalTrackIds: playbackState.originalTrackIds?.filter((id) => playable.has(id)) ?? null,
        currentIndex
      };
    },
    playbackPlay: (trackId, token) => playbackEngine.play(trackId, token),
    playbackSetNext: (trackId, token) => {
      playbackEngine.setNext(trackId, token);
      return null;
    },
    playbackPause: () => {
      playbackEngine.pause();
      return null;
    },
    playbackResume: () => {
      playbackEngine.resume();
      return null;
    },
    playbackSeek: (position) => {
      if (position === null || !Number.isFinite(position) || position < 0) {
        fail('VALIDATION', '再生位置が正しくありません');
      }
      playbackEngine.seek(position);
      return null;
    },
    playbackSetVolume: (volume) => {
      if (volume === null || !Number.isFinite(volume)) {
        fail('VALIDATION', '音量が正しくありません');
      }
      return null;
    },
    playbackSetSpeed: (speed) => {
      if (
        speed === null ||
        !Number.isFinite(speed) ||
        speed < MIN_PLAYBACK_SPEED ||
        speed > MAX_PLAYBACK_SPEED
      ) {
        fail(
          'VALIDATION',
          `再生速度は${MIN_PLAYBACK_SPEED}倍から${MAX_PLAYBACK_SPEED}倍の範囲で指定してください`
        );
      }
      playbackEngine.setSpeed(speed);
      return null;
    },
    // 音量の正規化は鳴らさないため、何もしない
    playbackSetShuffle: () => null,
    // ゲインとプリアンプは、範囲の外の値も受け取る（Rust側が範囲に収める）
    playbackSetEqualizer: (_enabled, gains) => {
      if (gains.length !== EQ_BAND_COUNT) {
        fail('VALIDATION', `イコライザのゲインは${EQ_BAND_COUNT}個で指定してください`);
      }
      return null;
    },
    playbackStop: () => {
      playbackEngine.stop();
      return null;
    },
    getOutputDevices: () => MOCK_OUTPUT_DEVICES,
    setNowPlaying: (update) => {
      if (update) {
        validateTrackId(update.trackId);
        // ライブラリにない曲は、前の曲の情報を残さない
        if (!tracks.some((track) => track.id === update.trackId)) {
          nowPlaying = null;
          fail('NOT_FOUND', '指定されたトラックが見つかりません');
        }
      }
      nowPlaying = update;
      return null;
    },
    showInFolder: (trackId) => {
      validateTrackId(trackId);
      console.info(`[mock] Reveal in file manager: ${findTrack(trackId).filePath}`);
      return null;
    },
    getSettings: () => settings,
    // 実装と同じく、保存した設定がオンの間だけ登録されている。モックでは`control+alt+Period`
    // （既定の「次の曲」）だけ、ほかのアプリが使っていて登録できなかったことにする（設定画面の表示の確認用）
    getGlobalShortcuts: () =>
      GLOBAL_SHORTCUT_ACTIONS.map((action) => {
        const shortcut =
          settings.globalShortcutKeys.find((key) => key.action === action)?.shortcut ?? null;
        return {
          action,
          keys: shortcut === null ? [] : shortcutKeyNames(shortcut),
          shortcut,
          registered:
            settings.globalShortcuts && shortcut !== null && shortcut !== 'control+alt+Period'
        };
      }),
    // ウィンドウの大きさは変えられないため、切り替えたことだけを覚える
    setMiniPlayer: (enabled, alwaysOnTop) => {
      miniPlayerWindow = { enabled, alwaysOnTop: enabled && alwaysOnTop };
      return null;
    },
    saveSettings: (next) => {
      // ホットキーの割り当て（Rustの`global_shortcuts::validate_keys`）
      const shortcuts = next.globalShortcutKeys.map((key) => key.shortcut);
      const actions = next.globalShortcutKeys.map((key) => key.action);
      if (
        next.globalShortcutKeys.some(
          (key) =>
            shortcutKeyNames(key.shortcut).length === 0 ||
            !/(control|alt|super)\+/.test(key.shortcut)
        ) ||
        new Set(shortcuts).size !== shortcuts.length ||
        new Set(actions).size !== actions.length
      ) {
        fail('VALIDATION', 'ホットキーの割り当てが正しくありません');
      }
      if (!/^#[0-9a-fA-F]{6}$/.test(next.accentColor)) {
        fail('VALIDATION', 'アクセントカラーは#rrggbb形式で指定してください');
      }
      if (
        !Number.isInteger(next.crossfadeSeconds) ||
        next.crossfadeSeconds < MIN_CROSSFADE_SECONDS ||
        next.crossfadeSeconds > MAX_CROSSFADE_SECONDS
      ) {
        fail(
          'VALIDATION',
          `クロスフェードは${MIN_CROSSFADE_SECONDS}〜${MAX_CROSSFADE_SECONDS}秒で指定してください`
        );
      }
      if (next.outputDeviceId !== null && next.outputDeviceId.length === 0) {
        fail('VALIDATION', '出力デバイスの指定が正しくありません');
      }
      if (
        [next.normalizationPreampDb, next.normalizationUntaggedPreampDb].some(
          (db) => !Number.isInteger(db) || Math.abs(db) > MAX_NORMALIZATION_PREAMP_DB
        )
      ) {
        fail(
          'VALIDATION',
          `プリアンプは-${MAX_NORMALIZATION_PREAMP_DB}〜${MAX_NORMALIZATION_PREAMP_DB} dBで指定してください`
        );
      }
      if (
        !(LIBRARY_SCAN_INTERVALS as readonly number[]).includes(next.libraryScanIntervalMinutes)
      ) {
        fail('VALIDATION', '再スキャンの間隔が選べる値ではありません');
      }
      parseOrganizeTemplate(next.musicFolderTemplate);
      settings = { ...next };
      options.emit('settingsChanged', settings);
      return null;
    },
    openProjectPage: () => {
      console.info('[mock] Ignored opening the project page');
      return null;
    },
    setFavorite: (trackIds, favorite) => {
      trackIds.forEach(validateTrackId);
      // 見つからないトラックがあれば、1曲も変えない
      const targets = [...new Set(trackIds)].map(findTrack);
      const timestamp = now();
      for (const track of targets) {
        if (favorite) {
          // すでにお気に入りの曲は、お気に入りにした日時を変えない
          if (!track.isFavorite || !favoritedAt.has(track.id)) favoritedAt.set(track.id, timestamp);
        } else {
          favoritedAt.delete(track.id);
        }
        track.isFavorite = favorite;
      }
      return null;
    },
    setRating: (trackId, rating) => {
      validateTrackId(trackId);
      // 評価は半分の星の単位（0〜10。ADR-082）
      if (!Number.isInteger(rating) || rating < 0 || rating > 10) {
        fail('VALIDATION', '評価は、星0から5までを0.5刻みで指定してください');
      }
      // 実装と同じく、存在しないトラックはエラーにせず無視する
      const track = tracks.find((t) => t.id === trackId);
      if (track) {
        track.rating = rating;
        track.updatedAt = now();
      }
      return null;
    },
    incrementPlayCount: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(trackId);
      const timestamp = now();
      track.playCount += 1;
      track.lastPlayedAt = timestamp;
      track.updatedAt = timestamp;
      const lastId = playHistory.reduce((max, entry) => Math.max(max, entry.id), 0);
      playHistory = [{ id: lastId + 1, trackId, playedAt: timestamp }, ...playHistory];
      return { playCount: track.playCount, lastPlayedAt: timestamp };
    },
    incrementSkipCount: (trackId) => {
      validateTrackId(trackId);
      const track = findTrack(trackId);
      track.skipCount += 1;
      return track.skipCount;
    },
    getFavoriteTracks: () =>
      tracks
        .filter((track) => track.isFavorite)
        // 最近お気に入りにした順（まとめてお気に入りにした曲は、アルバムの中の順）
        .sort(
          (a, b) =>
            compareAsc(favoritedAt.get(b.id) ?? null, favoritedAt.get(a.id) ?? null) ||
            compareAsc(a.album, b.album) ||
            (a.trackNumber ?? 0) - (b.trackNumber ?? 0)
        ),
    getMostPlayedTracks: (limit) =>
      tracks
        .filter((track) => track.playCount > 0)
        // 同じ回数なら、最近再生した曲を先にする
        .sort((a, b) => b.playCount - a.playCount || compareAsc(b.lastPlayedAt, a.lastPlayedAt))
        .slice(0, limit ?? DEFAULT_STATS_LIMIT),
    getPlayHistory: () => playHistory,
    // ファイルは残すため、削除した曲として記録する（フォルダの取り込みで、読み込み直さない）
    deleteTracksCommand: (trackIds) => {
      validateTrackIdsForDeletion(trackIds);
      return removeAndRecordTracks(trackIds, () => true);
    },
    // 実ファイルは存在しないため、削除は常に成功したものとして扱う。CUEシートの曲は、ファイルが残るため、
    // 削除した曲として記録する
    deleteTracksWithFilesCommand: (trackIds) => {
      validateTrackIdsForDeletion(trackIds);
      return {
        successCount: removeAndRecordTracks(trackIds, (track) => track.cue !== null),
        failedCount: 0,
        failedTracks: []
      };
    },
    // 新しく削除した順（同じ日時なら、場所の順）
    getRemovedTracks: () =>
      [...removedTracks].sort(
        (a, b) => compareAsc(b.removedAt, a.removedAt) || compareAsc(a.filePath, b.filePath)
      ),
    // 実ファイルは存在しないため、どの曲もファイルがあるものとして、新しい曲として登録する
    restoreRemovedTracks: (ids) => {
      if (ids.length === 0) fail('VALIDATION', '戻す曲が指定されていません');
      for (const id of ids) {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正な記録ID形式です');
      }
      const targets = removedTracks.filter((removed) => ids.includes(removed.id));
      removedTracks = removedTracks.filter((removed) => !ids.includes(removed.id));
      let restoredCount = 0;
      for (const [index, removed] of targets.entries()) {
        const separator = removed.filePath.lastIndexOf('/');
        const folder = removed.filePath.slice(0, separator);
        const fileName = removed.filePath.slice(separator + 1);
        if (!tracks.some((track) => track.filePath === removed.filePath)) {
          tracks.push({
            ...mockTrack(folder, fileName, index),
            title: removed.title,
            artist: removed.artist,
            album: removed.album
          });
        }
        restoredCount++;
      }
      if (restoredCount > 0) options.emit('libraryChanged', null);
      return { restoredCount, missingCount: 0, errorCount: 0, errors: [] };
    },
    // macOSと同じく、ファイルはゴミ箱へ移すものとして扱う
    canMoveToTrash: () => true,
    getLibraryFolders: () => {
      const folders = [...libraryFolders]
        .sort((a, b) => compareAsc(a.path, b.path))
        .map((folder) => ({
          ...folder,
          trackCount: tracksUnder(folder.path).length,
          exclusions: [...folder.exclusions]
            .sort((a, b) => compareAsc(a.path, b.path))
            .map((exclusion) => ({
              ...exclusion,
              trackCount: tracksInExclusion(folder, exclusion.path).length
            }))
        }));
      const registered = folders.reduce((sum, folder) => sum + folder.trackCount, 0);
      const musicFolder = folders.find((folder) => folder.isMusicFolder);
      return {
        folders,
        unregisteredTrackCount: tracks.length - registered,
        missingTrackCount: tracks.filter((track) => track.isMissing).length,
        outsideMusicFolderTrackCount: musicFolder ? tracks.length - musicFolder.trackCount : null
      };
    },
    // 見つからない曲を、すべてライブラリから外す
    removeMissingTracks: () => {
      const removed = removeTracks(
        tracks.filter((track) => track.isMissing).map((track) => track.id)
      );
      if (removed > 0) options.emit('libraryChanged', null);
      return removed;
    },
    // 実装はRust側のダイアログでファイルを選ぶ。モックは`setFolderResult`のフォルダにある、同じ名前の
    // ファイルを選んだことにする（nullなら選ばずに閉じた）
    locateTrackFile: (trackId) => {
      validateTrackId(trackId);
      const track = tracks.find((t) => t.id === trackId);
      if (!track) fail('NOT_FOUND', '指定されたトラックが見つかりません');
      if (!track.isMissing) fail('VALIDATION', 'この曲のファイルは見つかっています');
      if (track.cue !== null) {
        fail(
          'VALIDATION',
          'CUEシートの曲は、ファイルの場所を指定できません。「フォルダから探す」か、CUEシートのあるフォルダの再スキャンで結び付け直してください'
        );
      }
      if (folderResult === null) return null;
      const filePath = `${normalizeFolderPath(folderResult)}/${track.fileName}`;
      if (tracks.some((t) => t.id !== trackId && t.filePath === filePath)) {
        fail('VALIDATION', '選んだファイルは、ほかの曲としてライブラリにあります');
      }
      track.filePath = filePath;
      track.isMissing = false;
      options.emit('libraryChanged', null);
      return track;
    },
    // 実装は、選んだフォルダの中から同じ曲のファイルを探す。モックは`setFolderResult`のフォルダに、
    // 見つからない曲がすべて（同じ名前で）あることにする
    findMissingTracksInFolder: () => {
      if (folderResult === null) return null;
      const folder = normalizeFolderPath(folderResult);
      const missing = tracks.filter((track) => track.isMissing);
      for (const track of missing) {
        track.filePath = `${folder}/${track.fileName}`;
        track.isMissing = false;
      }
      if (missing.length > 0) options.emit('libraryChanged', null);
      return { relinkedCount: missing.length, remainingCount: 0 };
    },
    // 音楽フォルダのライブラリフォルダは削除できない（ADR-139）
    removeLibraryFolder: (folderId, removeTracksToo) => {
      const folder = findLibraryFolder(folderId);
      if (folder.isMusicFolder) {
        fail(
          'VALIDATION',
          '音楽フォルダは削除できません。ほかのフォルダにするには、音楽フォルダを変更してください'
        );
      }
      const removed = removeTracksToo
        ? removeTracks(tracksUnder(folder.path).map((track) => track.id))
        : 0;
      libraryFolders = libraryFolders.filter((f) => f.id !== folderId);
      if (removed > 0) options.emit('libraryChanged', null);
      return removed;
    },
    // 実装はRust側のダイアログで選ぶ。モックは`setRelocationFolder`のフォルダを選んだことにする
    planLibraryFolderRelocation: (folderId) => {
      const folder = findLibraryFolder(folderId);
      pendingRelocation = null;
      if (relocationFolder === null) return null;
      const path = normalizeFolderPath(relocationFolder);
      const blocked = relocationBlocker(folder, path);
      if (blocked) return blocked;
      pendingRelocation = { folderId: folder.id, path };
      const moved = tracksUnder(folder.path);
      // 実ファイルは存在しないため、見つからない曲のほかは、新しい場所で見つかったことにする
      return {
        kind: 'ready',
        path,
        trackCount: moved.length,
        foundCount: moved.filter((track) => !track.isMissing).length
      };
    },
    // 実ファイルは存在しないため、付け替えた後の再スキャンは「変更なし」として扱う
    relocateLibraryFolder: async (folderId) => {
      const folder = findLibraryFolder(folderId);
      const held = pendingRelocation;
      pendingRelocation = null;
      if (!held || held.folderId !== folder.id) {
        fail('NOT_FOUND', '付け替える場所が選ばれていません');
      }
      if (relocationBlocker(folder, held.path)) {
        fail('VALIDATION', '選んだ場所には付け替えられなくなりました。もう一度選んでください');
      }
      const moved = tracksUnder(folder.path);
      for (const track of moved) track.filePath = relocatedPath(track, folder.path, held.path);
      folder.path = held.path;
      folder.exists = true;
      // 実装と同じく、付け替えた後に新しい場所を再スキャンする
      await sendRescanProgress(folder.path);
      folder.lastScannedAt = now();
      options.emit('libraryChanged', null);
      return { path: held.path, relocatedCount: moved.length, rescan: unchangedRescanResult() };
    },
    cancelLibraryFolderRelocation: () => {
      pendingRelocation = null;
      return null;
    },
    // 実装はRust側のダイアログで選び、DBを写す。モックは`setBackupFile`のファイルへ保存したことにする
    exportLibraryBackup: () => {
      if (backupFile === null) return null;
      // 拡張子がなければ付ける（Rustの`with_backup_extension`）
      const path = /\.[^/.]+$/.test(backupFile) ? backupFile : `${backupFile}.muspicebackup`;
      return {
        path,
        trackCount: tracks.length,
        playlistCount: playlists.length + smartPlaylists.length
      };
    },
    planLibraryRestore: () => {
      pendingRestore = null;
      if (backupFile === null) return null;
      const fileName = backupFile.slice(backupFile.lastIndexOf('/') + 1);
      if (!/\.(muspicebackup|db)$/i.test(fileName)) return { kind: 'notBackup', fileName };
      if (fileName.includes('damaged')) return { kind: 'damaged', fileName };
      if (fileName.includes('newer')) return { kind: 'newerFormat', fileName };
      pendingRestore = backupFile;
      return {
        kind: 'ready',
        fileName,
        createdAt: '2026-10-20T09:00:00.000Z',
        trackCount: tracks.length,
        playlistCount: playlists.length + smartPlaylists.length,
        libraryFolderCount: libraryFolders.length,
        // DBのファイルそのものは、設定を含まない
        includesSettings: fileName.endsWith('.muspicebackup')
      };
    },
    // 実装はアプリを再起動する。モックは、預かったファイルを手放すだけ（ライブラリは変えない）
    restoreLibraryBackup: () => {
      if (pendingRestore === null) fail('NOT_FOUND', '復元するファイルが選ばれていません');
      pendingRestore = null;
      return null;
    },
    cancelLibraryRestore: () => {
      pendingRestore = null;
      return null;
    },
    getMusicFolder: () => {
      const folder = libraryFolders.find((candidate) => candidate.isMusicFolder);
      return {
        folder: folder ? { id: folder.id, path: folder.path, exists: folder.exists } : null,
        defaultFolder: DEFAULT_MUSIC_FOLDER
      };
    },
    // 実装はRust側のダイアログで選ぶ。モックは`setFolderResult`のフォルダを選んだことにする
    pickMusicFolder: () => {
      if (folderResult === null) return null;
      const path = normalizeFolderPath(folderResult);
      rejectDeviceOverlap(path);
      pickedMusicFolder = path;
      return pickedMusicFolder;
    },
    setMusicFolder: async (source) => {
      const change = await setMusicFolder(source);
      // 音楽フォルダにしたら、選んだフォルダを手放す（置き換えの確認では、もう一度「適用」できるよう残す）
      if (change?.kind === 'set') pickedMusicFolder = null;
      return change;
    },
    confirmMusicFolderChange: (backup) => confirmMusicFolderChange(backup),
    cancelMusicFolderChange: () => {
      pendingMusicFolder = null;
      return null;
    },
    previewMusicFolderTemplate: (template) => previewMusicFolderTemplate(template),
    // 実装はRust側のダイアログで選ぶ。モックは`setExclusionFolder`のフォルダを選んだことにする
    addLibraryFolderExclusion: (folderId) => {
      const folder = findLibraryFolder(folderId);
      if (!folder.exists) {
        fail(
          'NOT_FOUND',
          `フォルダが見つかりません: ${folder.path}（外付けドライブなどが接続されているか確認してください）`
        );
      }
      const selected = pickExclusionFolder(folder);
      if (selected === null) return null;
      const relative = relativeToFolder(folder, selected);
      if (folder.exclusions.some((e) => isSameOrWithin(relative, e.path))) {
        fail('VALIDATION', 'すでに読み込まないフォルダです（または、その中のフォルダです）');
      }
      // 除外しているフォルダを含むフォルダは、中の除外をまとめる（Rustの`add_exclusion`）
      folder.exclusions = folder.exclusions.filter((e) => !isSameOrWithin(e.path, relative));
      const exclusion = { id: crypto.randomUUID(), path: relative };
      folder.exclusions.push(exclusion);
      return { ...exclusion, trackCount: tracksInExclusion(folder, relative).length };
    },
    removeExcludedTracks: (exclusionId) => {
      const { folder, exclusion } = findExclusion(exclusionId);
      const removed = removeTracks(
        tracksInExclusion(folder, exclusion.path).map((track) => track.id)
      );
      if (removed > 0) options.emit('libraryChanged', null);
      return removed;
    },
    // 実ファイルは存在しないため、再スキャンは「変更なし」として扱う
    removeLibraryFolderExclusion: (exclusionId) => {
      const { folder, exclusion } = findExclusion(exclusionId);
      folder.exclusions = folder.exclusions.filter((e) => e !== exclusion);
      if (!folder.exists) return null;
      folder.lastScannedAt = now();
      return unchangedRescanResult();
    },
    // 実ファイルは存在しないため、見つかるフォルダは「変更なし」として扱う
    // ライブラリフォルダの外の曲を確かめる（モックのファイルは変わらないため、変更なし）
    rescanOutsideTracks: () => unchangedRescanResult(),
    rescanLibraryFolder: async (folderId) => {
      const folder = findLibraryFolder(folderId);
      if (!folder.exists) {
        fail(
          'NOT_FOUND',
          `フォルダが見つかりません: ${folder.path}（外付けドライブなどが接続されているか確認してください）`
        );
      }
      // 設定の画面から始めた再スキャンは、中止できる（中止した時は、スキャンの日時を記録しない）
      rescanCancel = { active: true, requested: false };
      try {
        if (await sendRescanProgress(folder.path)) {
          return { ...unchangedRescanResult(), cancelled: true };
        }
      } finally {
        rescanCancel.active = false;
      }
      folder.lastScannedAt = now();
      return unchangedRescanResult();
    },
    // 実行中の再スキャンを、次のファイルの前で止めさせる（実行中でなければ、何も起きない）
    cancelLibraryRescan: () => {
      rescanCancel.requested = true;
      return null;
    },
    // 実ファイルを読み直す代わりに、全トラックを更新済みとして扱う
    refreshLibraryMetadata: () => ({
      updatedCount: tracks.length,
      skippedCount: 0,
      errorCount: 0,
      errors: []
    }),
    // モックの値はすべて「ファイルと同じ」として扱う（書き込みは行わない）
    // 実装はRust側の保存のダイアログで場所を選ぶ。モックは`setFolderResult`のフォルダに書いたことにする
    // （nullなら選ばずに閉じた）
    exportLibrary: (format) => {
      if (folderResult === null) return null;
      return {
        path: `${normalizeFolderPath(folderResult)}/Muspice Library.${format}`,
        // XMLには、CUEシートの曲を書かない（ADR-123。CSVはすべて書く）
        trackCount:
          format === 'xml' ? tracks.filter((track) => track.cue === null).length : tracks.length,
        // オートプレイリストも、今の条件に合う曲の一覧として書く（ADR-127）
        playlistCount: format === 'xml' ? playlists.length + smartPlaylists.length : 0
      };
    },
    importLibraryXml: (includePlaylists) => {
      // ファイルを選ぶダイアログ（Rust側が開く）の代わりに、決まった内容のXMLを選んだことにする:
      // 先頭の8曲に、今より多い再生回数・古い追加日が書かれている（2回目からは変わらない）
      const targets = tracks.filter((track) => !track.isMissing).slice(0, 8);
      let updatedCount = 0;
      targets.forEach((track, index) => {
        const playCount = 20 + index * 3;
        const createdAt = `2019-0${(index % 9) + 1}-10T12:00:00.000Z`;
        if (track.playCount < playCount || track.createdAt > createdAt) updatedCount++;
        track.playCount = Math.max(track.playCount, playCount);
        if (track.createdAt > createdAt) track.createdAt = createdAt;
        track.lastPlayedAt ??= '2024-09-25T18:31:11.000Z';
      });
      let playlistCount = 0;
      if (includePlaylists) {
        const baseName = 'お気に入り（MusicBee）';
        let name = baseName;
        for (let number = 2; playlists.some((playlist) => playlist.name === name); number++) {
          name = `${baseName} (${number})`;
        }
        newPlaylist(
          name,
          targets.slice(0, 5).map((track) => track.id)
        );
        playlistCount = 1;
      }
      options.emit('libraryChanged', null);
      return {
        fileName: 'iTunes Music Library.xml',
        trackCount: targets.length + 2,
        matchedCount: targets.length,
        updatedCount,
        unmatchedCount: 2,
        unmatched: ['D:/Music/Unknown Artist/99 Missing.mp3', 'D:/Music/Old/Deleted Song.flac'],
        playlistCount,
        skippedPlaylistCount: includePlaylists ? 1 : 0
      };
    },
    getSyncDevices: () =>
      [...syncDevices]
        .sort(
          orderBy(
            (d) => d.name,
            (d) => d.createdAt
          )
        )
        .map(toSyncDevice),
    // 管理ファイルは存在しないため、選んだフォルダは常に新しいデバイスとして登録する
    registerSyncDevice: () => {
      if (folderResult === null) return null;
      const path = validateDeviceFolder(folderResult);
      const device: MockSyncDevice = {
        id: crypto.randomUUID(),
        name: suggestDeviceName(path) ?? (settings.language === 'en' ? 'Device' : 'デバイス'),
        path,
        syncAll: false,
        playlistIds: [],
        smartPlaylistIds: [],
        removeUnselected: true,
        pathTemplate: DEFAULT_DEVICE_TEMPLATE,
        copyExtras: true,
        transcode: { mode: 'off', bitrateKbps: 256 },
        playlistFormat: 'm3u8',
        connected: true,
        createdAt: now(),
        lastSyncedAt: null,
        totalBytes: 64 * GIB,
        otherUsedBytes: 0,
        copied: new Map(),
        copiedPaths: new Map()
      };
      syncDevices.push(device);
      return toSyncDevice(device);
    },
    updateSyncDevice: (deviceId, config) => {
      const device = findSyncDevice(deviceId);
      config.playlistIds.forEach(validatePlaylistId);
      config.smartPlaylistIds.forEach((id) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
      });
      // 配置の書式は、読めることを確かめてから保存する（実装と同じく、前後の空白は除く）
      const pathTemplate = config.pathTemplate.trim();
      parseOrganizeTemplate(pathTemplate);
      const name = validateDeviceName(config.name);
      device.name = name;
      device.pathTemplate = pathTemplate;
      device.copyExtras = config.copyExtras;
      // 変換のビットレートは選べる値のどれか（Rustの`validate_transcode`）
      if (!AAC_BITRATES_KBPS.some((bitrate) => bitrate === config.transcode.bitrateKbps)) {
        fail('VALIDATION', '変換のビットレートは、128・192・256・320 kbpsのどれかにしてください');
      }
      device.transcode = { ...config.transcode };
      // 知らない形式は、既定の`.m3u8`として扱う（Rustの`PlaylistFormat::from_db`と同じ。型の外の値は送られない）
      device.playlistFormat = config.playlistFormat === 'm3u' ? 'm3u' : 'm3u8';
      device.syncAll = config.syncAll;
      // 実装と同じく、見つからないプレイリストは無視する
      device.playlistIds = config.playlistIds.filter((id) => playlists.some((p) => p.id === id));
      device.smartPlaylistIds = config.smartPlaylistIds.filter((id) =>
        smartPlaylists.some((p) => p.id === id)
      );
      device.removeUnselected = config.removeUnselected;
      return toSyncDevice(device);
    },
    // 同期する内容の曲数と、ライブラリでのサイズ（Rustと同じく、デバイスには触れない）
    getSyncSelectionSummary: (deviceId) => {
      const selected = tracksToSync(findSyncDevice(deviceId));
      return {
        trackCount: selected.length,
        totalBytes: selected.reduce((sum, track) => sum + track.fileSize, 0)
      };
    },
    // ドライブを取り出した（接続されていない状態にする）
    ejectSyncDevice: (deviceId) => {
      const device = findSyncDevice(deviceId);
      if (isSyncRunning) fail('BUSY', '同期の実行中は、デバイスを取り出せません');
      if (!/^\/Volumes\/[^/]+/.test(device.path)) {
        fail('VALIDATION', 'このデバイスは、取り出せる場所にありません');
      }
      if (!device.connected) {
        fail('NOT_FOUND', 'デバイスが見つかりません（すでに取り出されている可能性があります）');
      }
      device.connected = false;
      return null;
    },
    // 選んだフォルダにデバイスがあることにして、接続された状態にする
    relinkSyncDevice: (deviceId) => {
      const device = findSyncDevice(deviceId);
      if (folderResult === null) return null;
      device.path = validateDeviceFolder(folderResult);
      device.connected = true;
      return toSyncDevice(device);
    },
    removeSyncDevice: (deviceId) => {
      const device = findSyncDevice(deviceId);
      syncDevices = syncDevices.filter((d) => d !== device);
      return null;
    },
    planDeviceSync: (deviceId) => planSync(findSyncDevice(deviceId)).summary,
    runDeviceSync,
    cancelDeviceSync: () => {
      if (isSyncRunning) isSyncCancelled = true;
      return null;
    }
  };

  return {
    async invoke(cmd, args = {}) {
      const name = toCommandName(cmd);
      if (!Object.hasOwn(handlers, name)) {
        throw new Error(`[mock] 未実装のコマンドです: ${cmd}`);
      }
      const handler = handlers[name as CommandName] as (...params: unknown[]) => unknown;
      // bindings.tsは引数を宣言順のオブジェクト（`{ trackId, metadata }`）で渡すため、
      // 値の並びがそのまま`commands.xxx()`の位置引数に対応する。
      // IPCと同じくJSONを通して複製する（画面の状態（Svelteのプロキシ）を、そのまま持ち続けない。
      // 持ったままだと、後で結果として返す時に複製できない）
      const params = JSON.parse(JSON.stringify(Object.values(args))) as unknown[];
      const result = await handler(...params);
      // IPCのシリアライズと同様に複製を返し、呼び出し側から状態を書き換えられないようにする
      return structuredClone(result ?? null);
    },
    albumArtUrl(trackId) {
      const track = tracks.find((t) => t.id === trackId);
      return track ? albumArtOf(track).url : null;
    },
    nowPlaying: () => structuredClone(nowPlaying),
    setFileImportMode: (mode) => {
      fileImportMode = mode;
    },
    openFiles: (fileNames) => {
      const audioFiles = fileNames.filter(isAudioFileName);
      const errors = fileNames
        .filter((fileName) => !isAudioFileName(fileName))
        .map((fileName) => `${fileName}: 対応していない形式です`);
      void (async () => {
        // 実装と同じく、取り込む曲を音楽フォルダへコピーする設定なら、コピーしてから登録する
        let placed = new Map<string, string>();
        if (audioFiles.length > 0) {
          const imported = await runImport(
            importTargetsIn(DROPPED_FILES_FOLDER, audioFiles),
            'Skip',
            copyDestination()
          );
          placed = imported.placed;
          if (imported.outcome.kind === 'imported') {
            errors.push(
              ...imported.outcome.result.notCopied.map(
                (entry) => `${entry.source}: コピー先に同じ名前のファイルがあります`
              )
            );
          } else {
            errors.push('音楽フォルダへコピーできませんでした');
          }
        }
        const opened = audioFiles
          .map((fileName) => `${folderPrefix(DROPPED_FILES_FOLDER)}${fileName}`)
          .map((filePath) => placed.get(filePath) ?? filePath)
          .map((filePath) => tracks.find((track) => track.filePath === filePath))
          .filter((track) => track !== undefined);
        openedFiles = {
          tracks: [...openedFiles.tracks, ...opened],
          errors: [...openedFiles.errors, ...errors]
        };
        options.emit('tracksOpened', null);
      })();
    },
    addCueAlbum: () => {
      const folder = `${SYSTEM_MUSIC_FOLDER}/Live Archive`;
      const source = `${folder}/Live at the Hall.flac`;
      const titles = ['Opening', 'Second Set', 'Encore'];
      const starts = [0, 75 * 420, 75 * 900];
      titles.forEach((title, index) => {
        tracks.push({
          ...structuredClone(tracks[0]),
          id: crypto.randomUUID(),
          filePath: `${folder}/Live at the Hall.cue#${String(index + 1).padStart(2, '0')}`,
          fileName: `Live at the Hall.cue#${String(index + 1).padStart(2, '0')}`,
          title,
          artist: 'The Hall Band',
          album: 'Live at the Hall',
          albumArtist: 'The Hall Band',
          trackNumber: index + 1,
          discNumber: 1,
          duration: index < 2 ? (starts[index + 1] - starts[index]) / 75 : 300,
          fileSize: 180_000_000,
          format: 'FLAC',
          isFavorite: false,
          rating: 0,
          playCount: 0,
          skipCount: 0,
          lastPlayedAt: null,
          createdAt: now(),
          updatedAt: now(),
          isMissing: false,
          cue: { source, start: starts[index], end: starts[index + 1] ?? null }
        });
      });
      options.emit('libraryChanged', null);
    },
    addDuplicateTracks: () => {
      const find = (title: string) => tracks.find((track) => track.title === title);
      const copy = (source: Track | undefined, filePath: string, overrides: Partial<Track>) => {
        if (!source) return;
        tracks.push({
          ...structuredClone(source),
          id: crypto.randomUUID(),
          filePath,
          fileName: filePath.slice(filePath.lastIndexOf('/') + 1),
          isFavorite: false,
          rating: 0,
          playCount: 0,
          skipCount: 0,
          lastPlayedAt: null,
          createdAt: now(),
          updatedAt: now(),
          ...overrides
        });
      };
      const downloads = '/Users/demo/Music/Downloads';
      const paperPlanes = find('Paper Planes');
      const overclock = find('Overclock');
      const neonRain = find('Neon Rain');
      // 同じ形式の写し（整理すると、移動先に同じ名前のファイルがある）
      copy(paperPlanes, `${downloads}/paper planes (1).mp3`, {
        duration: (paperPlanes?.duration ?? 0) + 1
      });
      // 全角・小文字のタイトルで、形式の違う写し（整理すると、移せる）
      copy(overclock, `${downloads}/overclock.flac`, {
        title: 'ｏｖｅｒｃｌｏｃｋ',
        format: 'FLAC',
        bitrate: 1411,
        duration: (overclock?.duration ?? 0) + 2
      });
      // 同じ曲の写しが2つ（整理すると、同じ移動先になる）
      copy(neonRain, `${downloads}/a/neon.mp3`, { format: 'MP3', bitrate: 320 });
      copy(neonRain, `${downloads}/b/neon.mp3`, { format: 'MP3', bitrate: 128 });
      options.emit('libraryChanged', null);
    },
    setExclusionFolder: (path) => {
      exclusionFolder = path;
    },
    setRelocationFolder: (path) => {
      relocationFolder = path;
    },
    setBackupFile: (path) => {
      backupFile = path;
    },
    setConvertExportFolder: (path) => {
      convertExportFolder = path;
    },
    setFolderResult: (path) => {
      folderResult = path;
    },
    setMusicFolderFileCount: (count) => {
      musicFolderFileCount = count;
    },
    markMusicFolder: (path) => {
      const folder = libraryFolders.find(
        (candidate) => candidate.path === normalizeFolderPath(path)
      );
      if (!folder) throw new Error(`Not a library folder: ${path}`);
      markMusicFolder(folder);
      options.emit('libraryChanged', null);
    },
    clearMusicFolder: () => {
      for (const folder of libraryFolders) folder.isMusicFolder = false;
      options.emit('libraryChanged', null);
    },
    setMusicFolderFreeBytes: (bytes) => {
      musicFolderFreeBytes = bytes;
    },
    setM3uImportMode: (mode) => {
      m3uImportMode = mode;
    },
    setStartupNotices: (notices) => {
      startupNotices = notices;
    },
    miniPlayer: () => miniPlayerWindow,
    setAlbumArtPickMode: (mode) => {
      albumArtPickMode = mode;
    }
  };
}
