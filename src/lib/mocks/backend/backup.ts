/**
 * ブラウザモック用のバックエンド: ライブラリのデータのバックアップ
 *
 * Rustの`commands/backup.rs`のコマンドと、その中で使う関数。
 */
import { fail, now } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 追加の保存先へ作るのにかかる時間（ミリ秒） */
const BACKUP_FOLDER_COPY_MS = 1500;

/**
 * 追加の保存先に、いちばん新しい自動のバックアップを作る（Rustの`backup_folder::check`）
 *
 * 設定がオフなら作らない。`setBackupFolder`で作れない理由を決めてあれば、失敗したことにする。
 */
async function copyToBackupFolder(s: MockState): Promise<void> {
  const target = s.backupFolder;
  if (!s.settings.autoBackup || target.folder === null || target.isRunning) return;
  target.isRunning = true;
  await s.sleep(BACKUP_FOLDER_COPY_MS);
  target.isRunning = false;
  if (s.backupFolderProblem === null) {
    target.lastBackupAt = now();
    target.failure = null;
  } else {
    target.failure = {
      problem: s.backupFolderProblem,
      since: target.failure?.since ?? now()
    };
  }
}

/** `commands/backup.rs`のコマンド */
export function backupHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'exportLibraryBackup'
  | 'planLibraryRestore'
  | 'restoreLibraryBackup'
  | 'cancelLibraryRestore'
  | 'getBackupFolder'
  | 'chooseBackupFolder'
  | 'clearBackupFolder'
  | 'showBackupFolder'
> {
  return {
    // 実装はRust側のダイアログで選び、DBを写す。モックは`setBackupFile`のファイルへ保存したことにする
    exportLibraryBackup: () => {
      if (s.backupFile === null) return null;
      // 拡張子がなければ付ける（Rustの`with_backup_extension`）
      const path = /\.[^/.]+$/.test(s.backupFile) ? s.backupFile : `${s.backupFile}.muspicebackup`;
      return {
        path,
        trackCount: s.tracks.length,
        playlistCount: s.playlists.length + s.smartPlaylists.length
      };
    },
    planLibraryRestore: () => {
      s.pendingRestore = null;
      if (s.backupFile === null) return null;
      const fileName = s.backupFile.slice(s.backupFile.lastIndexOf('/') + 1);
      if (!/\.(muspicebackup|db)$/i.test(fileName)) return { kind: 'notBackup', fileName };
      if (fileName.includes('damaged')) return { kind: 'damaged', fileName };
      if (fileName.includes('newer')) return { kind: 'newerFormat', fileName };
      s.pendingRestore = s.backupFile;
      return {
        kind: 'ready',
        fileName,
        createdAt: '2026-10-20T09:00:00.000Z',
        trackCount: s.tracks.length,
        playlistCount: s.playlists.length + s.smartPlaylists.length,
        libraryFolderCount: s.libraryFolders.length,
        // DBのファイルそのものは、設定を含まない
        includesSettings: fileName.endsWith('.muspicebackup')
      };
    },
    // 実装はアプリを再起動する。モックは、預かったファイルを手放すだけ（ライブラリは変えない）
    restoreLibraryBackup: () => {
      if (s.pendingRestore === null) fail('NOT_FOUND', '復元するファイルが選ばれていません');
      s.pendingRestore = null;
      return null;
    },
    cancelLibraryRestore: () => {
      s.pendingRestore = null;
      return null;
    },
    getBackupFolder: () => ({ ...s.backupFolder }),
    // 実装はRust側のダイアログで選び、別のスレッドで作る。モックは`setBackupFolder`のフォルダを選んだことにする
    chooseBackupFolder: () => {
      const folder = s.pickedBackupFolder;
      if (folder === null) return null;
      if (folder !== s.backupFolder.folder) {
        s.backupFolder = { folder, lastBackupAt: null, isRunning: false, failure: null };
      }
      void copyToBackupFolder(s);
      return { ...s.backupFolder };
    },
    clearBackupFolder: () => {
      s.backupFolder = { folder: null, lastBackupAt: null, isRunning: false, failure: null };
      return { ...s.backupFolder };
    },
    // 実装はFinderで開く。モックは、見つからない時に失敗するだけ
    showBackupFolder: () => {
      if (s.backupFolder.folder === null || s.backupFolderProblem === 'notFound') {
        fail(
          'NOT_FOUND',
          '追加の保存先のフォルダが見つかりません（ドライブの接続を確かめてください）'
        );
      }
      return null;
    }
  };
}
