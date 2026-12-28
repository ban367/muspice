/**
 * ブラウザモック用のインメモリバックエンド
 *
 * Rust側のコマンド（`src-tauri/src/commands/`）の振る舞いを、フィクスチャを使って
 * メモリ上で再現する。並び順・バリデーション・エラーコード・検索の一致の仕方は実装に
 * 合わせているが、ファイルI/O（タグ書き込み・ファイル削除）は簡略化・省略している。
 *
 * ここは入口で、状態を作り、領域ごとのコマンドを1つの表にまとめる。コマンドの中身は、
 * Rustの`commands/`のモジュールと同じ分け方で、`backend/`のファイルに置く（例:
 * `commands/playlist_cmd.rs`のコマンドは`backend/playlists.ts`）。状態は`backend/state.ts`の
 * `MockState`に持ち、コマンドとその中で使う関数は、最初の引数`s`で受け取る（ADR-169）。
 *
 * ハンドラ表の型は`bindings.ts`の`commands`から導出しているため、Rust側でコマンドが
 * 追加・変更されてバインディングが再生成されると、ここが型エラーになり追随が必要になる。
 * 送るイベントも、名前（`events`のキー）と内容の型を`bindings.ts`の`events`から導出している。
 */
import type {
  BackupFolderProblem,
  NowPlayingUpdate,
  StartupNotice,
  Track
} from '#lib/types/models.js';
import { aiHandlers } from './backend/ai.js';
import { albumArtHandlers, albumArtOf } from './backend/albumArt.js';
import { backupHandlers } from './backend/backup.js';
import { convertHandlers } from './backend/convert.js';
import { devicesHandlers } from './backend/devices.js';
import { deviceTagsHandlers } from './backend/deviceTags.js';
import {
  copyDestination,
  DROPPED_FILES_FOLDER,
  importHandlers,
  importTargetsIn,
  isAudioFileName,
  runImport
} from './backend/import.js';
import { libraryExportHandlers } from './backend/libraryExport.js';
import { libraryFoldersHandlers } from './backend/libraryFolders.js';
import { libraryXmlHandlers } from './backend/libraryXml.js';
import { loudnessHandlers } from './backend/loudness.js';
import { m3uHandlers } from './backend/m3u.js';
import { metadataHandlers } from './backend/metadata.js';
import { missingTracksHandlers } from './backend/missingTracks.js';
import {
  markMusicFolder,
  musicFolderHandlers,
  SYSTEM_MUSIC_FOLDER
} from './backend/musicFolder.js';
import { organizeHandlers } from './backend/organize.js';
import { playbackHandlers } from './backend/playback.js';
import { playerHandlers } from './backend/player.js';
import { playlistsHandlers } from './backend/playlists.js';
import { removedTracksHandlers } from './backend/removedTracks.js';
import { settingsHandlers } from './backend/settings.js';
import { folderPrefix, normalizeFolderPath, now } from './backend/shared.js';
import { smartPlaylistsHandlers } from './backend/smartPlaylists.js';
import { createMockState } from './backend/state.js';
import { statsHandlers } from './backend/stats.js';
import { systemHandlers } from './backend/system.js';
import { trackEditorHandlers } from './backend/trackEditor.js';
import { tracksHandlers } from './backend/tracks.js';
import type {
  CommandName,
  MockAlbumArtPickMode,
  MockBackendOptions,
  MockCommandHandlers,
  MockEventName,
  MockFileImportMode,
  MockM3uImportMode
} from './backend/types.js';

export type {
  MockAlbumArtPickMode,
  MockBackendOptions,
  MockEventName,
  MockEventPayload,
  MockFileImportMode,
  MockM3uImportMode
} from './backend/types.js';

/**
 * イベントの、IPCで送る名前（`bindings.ts`の`makeEvent`に渡している名前と同じ）
 *
 * `satisfies`で、`events`のすべてのキーがあることを確かめる（名前が合っているかは、テストで確かめる）。
 */
export const MOCK_EVENT_NAMES = {
  clearPlayQueue: 'clear-play-queue',
  convertProgress: 'convert-progress',
  deviceSyncProgress: 'device-sync-progress',
  deviceTagProgress: 'device-tag-progress',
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
  tagsWritten: 'tags-written',
  toggleMiniPlayer: 'toggle-mini-player',
  toggleSidebar: 'toggle-sidebar',
  trackEditorChanged: 'track-editor-changed',
  tracksEdited: 'tracks-edited',
  tracksOpened: 'tracks-opened',
  windowCloseBlocked: 'window-close-blocked'
} as const satisfies Record<MockEventName, string>;

export interface MockBackend {
  /** IPCのコマンド名（snake_case）と引数オブジェクトでコマンドを実行する */
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
  /**
   * OSのNow Playingへ伝えたことになっている内容（`setNowPlaying`で最後に受け取ったもの）
   *
   * ブラウザにはOSの表示がないため、フロントエンドが伝えた内容をここで確認する。
   */
  nowPlaying(): NowPlayingUpdate | null;
  /** 再生に使っていた出力デバイスが外れたことにする（ADR-179） */
  loseOutputDevice(): void;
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
   * 自動のバックアップの追加の保存先（`chooseBackupFolder`）で、選んだことにするフォルダ（nullは、選ばずに
   * 閉じた）と、作れないことにする理由を切り替える
   *
   * 既定は`/Volumes/Backup/Muspice`で、作れる。理由は、次に作る時（フォルダを選んだ時）から効く。
   */
  setBackupFolder(options: { path?: string | null; problem?: BackupFolderProblem | null }): void;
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

/** IPCのコマンド名（`get_all_tracks`）を`commands`のキー（`getAllTracks`）へ変換する */
export function toCommandName(cmd: string): string {
  return cmd.replace(/_([a-z])/g, (_, char: string) => char.toUpperCase());
}

export function createMockBackend(options: MockBackendOptions): MockBackend {
  const s = createMockState(options);

  // コマンドは、Rustの`commands/`のモジュールと同じ分け方で、`backend/`のファイルに置く
  const handlers: MockCommandHandlers = {
    ...aiHandlers(s),
    ...albumArtHandlers(s),
    ...backupHandlers(s),
    ...convertHandlers(s),
    ...devicesHandlers(s),
    ...deviceTagsHandlers(s),
    ...importHandlers(s),
    ...libraryExportHandlers(s),
    ...libraryFoldersHandlers(s),
    ...libraryXmlHandlers(s),
    ...loudnessHandlers(s),
    ...m3uHandlers(s),
    ...metadataHandlers(s),
    ...missingTracksHandlers(s),
    ...musicFolderHandlers(s),
    ...organizeHandlers(s),
    ...playbackHandlers(s),
    ...playerHandlers(s),
    ...playlistsHandlers(s),
    ...removedTracksHandlers(s),
    ...settingsHandlers(s),
    ...smartPlaylistsHandlers(s),
    ...statsHandlers(s),
    ...systemHandlers(s),
    ...trackEditorHandlers(s),
    ...tracksHandlers(s)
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
      const track = s.tracks.find((t) => t.id === trackId);
      return track ? albumArtOf(s, track).url : null;
    },
    nowPlaying: () => structuredClone(s.nowPlaying),
    loseOutputDevice: () => s.playbackEngine.loseOutputDevice(),
    setFileImportMode: (mode) => {
      s.fileImportMode = mode;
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
            s,
            importTargetsIn(DROPPED_FILES_FOLDER, audioFiles),
            'Skip',
            copyDestination(s)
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
          .map((filePath) => s.tracks.find((track) => track.filePath === filePath))
          .filter((track) => track !== undefined);
        s.openedFiles = {
          tracks: [...s.openedFiles.tracks, ...opened],
          errors: [...s.openedFiles.errors, ...errors]
        };
        s.options.emit('tracksOpened', null);
      })();
    },
    addCueAlbum: () => {
      const folder = `${SYSTEM_MUSIC_FOLDER}/Live Archive`;
      const source = `${folder}/Live at the Hall.flac`;
      const titles = ['Opening', 'Second Set', 'Encore'];
      const starts = [0, 75 * 420, 75 * 900];
      titles.forEach((title, index) => {
        s.tracks.push({
          ...structuredClone(s.tracks[0]),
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
      s.options.emit('libraryChanged', null);
    },
    addDuplicateTracks: () => {
      const find = (title: string) => s.tracks.find((track) => track.title === title);
      const copy = (source: Track | undefined, filePath: string, overrides: Partial<Track>) => {
        if (!source) return;
        s.tracks.push({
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
      s.options.emit('libraryChanged', null);
    },
    setExclusionFolder: (path) => {
      s.exclusionFolder = path;
    },
    setRelocationFolder: (path) => {
      s.relocationFolder = path;
    },
    setBackupFile: (path) => {
      s.backupFile = path;
    },
    setBackupFolder: ({ path, problem }) => {
      if (path !== undefined) s.pickedBackupFolder = path;
      if (problem !== undefined) s.backupFolderProblem = problem;
    },
    setConvertExportFolder: (path) => {
      s.convertExportFolder = path;
    },
    setFolderResult: (path) => {
      s.folderResult = path;
    },
    setMusicFolderFileCount: (count) => {
      s.musicFolderFileCount = count;
    },
    markMusicFolder: (path) => {
      const folder = s.libraryFolders.find(
        (candidate) => candidate.path === normalizeFolderPath(path)
      );
      if (!folder) throw new Error(`Not a library folder: ${path}`);
      markMusicFolder(s, folder);
      s.options.emit('libraryChanged', null);
    },
    clearMusicFolder: () => {
      for (const folder of s.libraryFolders) folder.isMusicFolder = false;
      s.options.emit('libraryChanged', null);
    },
    setMusicFolderFreeBytes: (bytes) => {
      s.musicFolderFreeBytes = bytes;
    },
    setM3uImportMode: (mode) => {
      s.m3uImportMode = mode;
    },
    setStartupNotices: (notices) => {
      s.startupNotices = notices;
    },
    miniPlayer: () => s.miniPlayerWindow,
    setAlbumArtPickMode: (mode) => {
      s.albumArtPickMode = mode;
    }
  };
}
