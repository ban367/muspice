/**
 * ブラウザモック用のバックエンド: ライブラリのデータのバックアップ
 *
 * Rustの`commands/backup.rs`のコマンドと、その中で使う関数。
 */
import { fail } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/backup.rs`のコマンド */
export function backupHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'exportLibraryBackup' | 'planLibraryRestore' | 'restoreLibraryBackup' | 'cancelLibraryRestore'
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
    }
  };
}
