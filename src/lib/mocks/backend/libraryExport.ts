/**
 * ブラウザモック用のバックエンド: ライブラリの書き出し
 *
 * Rustの`commands/library_export.rs`のコマンドと、その中で使う関数。
 */
import { normalizeFolderPath } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/library_export.rs`のコマンド */
export function libraryExportHandlers(s: MockState): Pick<MockCommandHandlers, 'exportLibrary'> {
  return {
    // モックの値はすべて「ファイルと同じ」として扱う（書き込みは行わない）
    // 実装はRust側の保存のダイアログで場所を選ぶ。モックは`setFolderResult`のフォルダに書いたことにする
    // （nullなら選ばずに閉じた）
    exportLibrary: (format) => {
      if (s.folderResult === null) return null;
      return {
        path: `${normalizeFolderPath(s.folderResult)}/Muspice Library.${format}`,
        // XMLには、CUEシートの曲を書かない（ADR-123。CSVはすべて書く）
        trackCount:
          format === 'xml'
            ? s.tracks.filter((track) => track.cue === null).length
            : s.tracks.length,
        // オートプレイリストも、今の条件に合う曲の一覧として書く（ADR-127）
        playlistCount: format === 'xml' ? s.playlists.length + s.smartPlaylists.length : 0
      };
    }
  };
}
