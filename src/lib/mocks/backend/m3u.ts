/**
 * ブラウザモック用のバックエンド: M3Uプレイリストの読み込み・書き出し
 *
 * Rustの`commands/m3u.rs`のコマンドと、その中で使う関数。
 */
import { findPlaylist, newPlaylist, playlistTracks, validatePlaylistId } from './playlists.js';
import { normalizeFolderPath } from './shared.js';
import { findSmartPlaylist, smartPlaylistTracks } from './smartPlaylists.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** `commands/m3u.rs`のコマンド */
export function m3uHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'importM3uPlaylists' | 'exportPlaylistM3u' | 'exportSmartPlaylistM3u' | 'exportAllPlaylistsM3u'
> {
  return {
    importM3uPlaylists: () => {
      // ファイルを選ぶダイアログ（Rust側が開く）の代わりに、選んだことにするファイルの結果を返す
      if (s.m3uImportMode === 'cancel') return [];
      const clean = s.m3uImportMode === 'clean';
      const baseName = clean ? 'ドライブ（MusicBee）' : '通勤（MusicBee）';
      let name = baseName;
      for (let number = 2; s.playlists.some((playlist) => playlist.name === name); number++) {
        name = `${baseName} (${number})`;
      }
      const trackIds = s.tracks
        .filter((track) => !track.isMissing)
        .slice(0, clean ? 4 : 6)
        .map((track) => track.id);
      const playlist = newPlaylist(s, name, trackIds);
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
      const playlist = findPlaylist(s, playlistId);
      // 保存先を選ぶダイアログ（Rust側が開く）の代わりに、プレイリスト名のファイルへ書いたことにする
      // CUEシートの曲は書かない（ほかのアプリが読めるファイルがない。ADR-123）
      return {
        fileName: `${playlist.name}.m3u8`,
        trackCount: playlistTracks(s, playlist).filter((track) => track.cue === null).length
      };
    },
    // オートプレイリストは、今の条件に合う曲を書いたことにする
    exportSmartPlaylistM3u: (smartPlaylistId) => {
      const smartPlaylist = findSmartPlaylist(s, smartPlaylistId);
      return {
        fileName: `${smartPlaylist.name}.m3u8`,
        trackCount: smartPlaylistTracks(s, smartPlaylist).filter((track) => track.cue === null)
          .length
      };
    },
    // フォルダを選ぶダイアログ（Rust側が開く）の代わりに、`setFolderResult`のフォルダへ、
    // プレイリストを書いたことにする（nullなら、選ばずに閉じた。オートプレイリストは書かない）
    exportAllPlaylistsM3u: () => {
      if (s.folderResult === null) return null;
      return {
        folder: normalizeFolderPath(s.folderResult),
        playlistCount: s.playlists.length
      };
    }
  };
}
