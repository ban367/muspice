/**
 * ブラウザモック用のバックエンド: 見つからない曲の対応付け
 *
 * Rustの`commands/missing_tracks.rs`のコマンドと、その中で使う関数。
 */
import { fail, normalizeFolderPath, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/missing_tracks.rs`のコマンド */
export function missingTracksHandlers(
  s: MockState
): Pick<MockCommandHandlers, 'locateTrackFile' | 'findMissingTracksInFolder'> {
  return {
    // 実装はRust側のダイアログでファイルを選ぶ。モックは`setFolderResult`のフォルダにある、同じ名前の
    // ファイルを選んだことにする（nullなら選ばずに閉じた）
    locateTrackFile: (trackId) => {
      validateTrackId(trackId);
      const track = s.tracks.find((t) => t.id === trackId);
      if (!track) fail('NOT_FOUND', '指定されたトラックが見つかりません');
      if (!track.isMissing) fail('VALIDATION', 'この曲のファイルは見つかっています');
      if (track.cue !== null) {
        fail(
          'VALIDATION',
          'CUEシートの曲は、ファイルの場所を指定できません。「フォルダから探す」か、CUEシートのあるフォルダの再スキャンで結び付け直してください'
        );
      }
      if (s.folderResult === null) return null;
      const filePath = `${normalizeFolderPath(s.folderResult)}/${track.fileName}`;
      if (s.tracks.some((t) => t.id !== trackId && t.filePath === filePath)) {
        fail('VALIDATION', '選んだファイルは、ほかの曲としてライブラリにあります');
      }
      track.filePath = filePath;
      track.isMissing = false;
      s.options.emit('libraryChanged', null);
      return track;
    },
    // 実装は、選んだフォルダの中から同じ曲のファイルを探す。モックは`setFolderResult`のフォルダに、
    // 見つからない曲がすべて（同じ名前で）あることにする
    findMissingTracksInFolder: () => {
      if (s.folderResult === null) return null;
      const folder = normalizeFolderPath(s.folderResult);
      const missing = s.tracks.filter((track) => track.isMissing);
      for (const track of missing) {
        track.filePath = `${folder}/${track.fileName}`;
        track.isMissing = false;
      }
      if (missing.length > 0) s.options.emit('libraryChanged', null);
      return { relinkedCount: missing.length, remainingCount: 0 };
    }
  };
}
