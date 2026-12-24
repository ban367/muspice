/**
 * ブラウザモック用のバックエンド: OSとの連携・起動時の知らせ・ログ
 *
 * Rustの`commands/system.rs`のコマンドと、その中で使う関数。
 */
import { validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/system.rs`のコマンド */
export function systemHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'logFrontendMessage' | 'takeStartupNotices' | 'showInFolder' | 'openProjectPage'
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
    openProjectPage: () => {
      console.info('[mock] Ignored opening the project page');
      return null;
    }
  };
}
