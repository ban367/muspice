/**
 * ブラウザモック用のバックエンド: OSとの連携・起動時の知らせ・ログ
 *
 * Rustの`commands/system.rs`のコマンドと、その中で使う関数。
 */
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/system.rs`のコマンド */
export function systemHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'logFrontendMessage' | 'takeStartupNotices' | 'showInFolder' | 'copyTracks' | 'openProjectPage'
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
    showInFolder: (trackId) => {
      validateTrackId(trackId);
      console.info(`[mock] Reveal in file manager: ${findTrack(s, trackId).filePath}`);
      return null;
    },
    // 実装は、OSのペーストボードへ書く（CUEシートの曲の扱いは省く）。モックは、入れる内容をコンソールに出す
    copyTracks: (trackIds) => {
      trackIds.forEach(validateTrackId);
      const tracks = trackIds.flatMap((id) => s.tracks.find((track) => track.id === id) ?? []);
      if (tracks.length === 0) fail('NOT_FOUND', 'コピーする曲が見つかりません');
      const found = tracks.filter((track) => !track.isMissing);
      const names = tracks.map(({ artist, title, fileName }) =>
        artist ? `${artist} - ${title || fileName}` : title || fileName
      );
      console.info(
        `[mock] Copy ${found.length} files:\n${found.map((track) => track.filePath).join('\n')}\n${names.join('\n')}`
      );
      return { copiedCount: found.length, missingCount: tracks.length - found.length };
    },
    openProjectPage: () => {
      console.info('[mock] Ignored opening the project page');
      return null;
    }
  };
}
