/**
 * ブラウザモック用のバックエンド: OSとの連携・起動時の知らせ・ログ
 *
 * Rustの`commands/system.rs`のコマンドと、その中で使う関数。
 */
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

/** コピー・ドラッグする曲（ライブラリにない曲は飛ばす） */
function findTracks(s: MockState, trackIds: readonly string[]) {
  trackIds.forEach(validateTrackId);
  const tracks = trackIds.flatMap((id) => s.tracks.find((track) => track.id === id) ?? []);
  if (tracks.length === 0) fail('NOT_FOUND', '曲が見つかりません');
  return tracks;
}

/** `commands/system.rs`のコマンド */
export function systemHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'logFrontendMessage'
  | 'takeStartupNotices'
  | 'setWindowCloseGuard'
  | 'showInFolder'
  | 'copyTracks'
  | 'attachFilesToDrag'
  | 'openProjectPage'
> {
  return {
    // 実装は、アプリのログファイルに書く。モックは、コンソールに出す
    logFrontendMessage: (level, message) => {
      console.info(`[mock] Frontend log (${level}): ${message}`);
      return null;
    },
    takeStartupNotices: () => {
      const taken = s.startupNotices;
      s.startupNotices = [];
      return taken;
    },
    // 実装は、変更がある間、ウィンドウを閉じるのを止める。ブラウザでは止められないため、覚えずに受け取る
    // （止めた知らせは、`__MUSPICE_MOCK__.emit('windowCloseBlocked', …)`で確かめる）
    setWindowCloseGuard: () => null,
    showInFolder: (trackId) => {
      validateTrackId(trackId);
      console.info(`[mock] Reveal in file manager: ${findTrack(s, trackId).filePath}`);
      return null;
    },
    // 実装は、OSのペーストボードへ書く（CUEシートの曲の扱いは省く）。モックは、入れる内容をコンソールに出す
    copyTracks: (trackIds) => {
      const tracks = findTracks(s, trackIds);
      const found = tracks.filter((track) => !track.isMissing);
      const names = tracks.map(({ artist, title, fileName }) =>
        artist ? `${artist} - ${title || fileName}` : title || fileName
      );
      console.info(
        `[mock] Copy ${found.length} files:\n${found.map((track) => track.filePath).join('\n')}\n${names.join('\n')}`
      );
      return { copiedCount: found.length, missingCount: tracks.length - found.length };
    },
    // 実装は、OSのドラッグに曲のファイルを入れる。モックは、入れるファイルをコンソールに出す
    attachFilesToDrag: (trackIds) => {
      const found = findTracks(s, trackIds).filter((track) => !track.isMissing);
      console.info(
        `[mock] Attach ${found.length} files to the drag:\n${found.map((track) => track.filePath).join('\n')}`
      );
      return null;
    },
    openProjectPage: () => {
      console.info('[mock] Ignored opening the project page');
      return null;
    }
  };
}
