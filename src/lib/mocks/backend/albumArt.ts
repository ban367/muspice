/**
 * ブラウザモック用のバックエンド: アルバムアート
 *
 * Rustの`commands/album_art.rs`のコマンドと、その中で使う関数。
 */
import type { AlbumArtInfo, BulkUpdateResult, Track } from '#lib/types/models.js';
import { ALBUMS_WITH_FOLDER_ART, ALBUMS_WITHOUT_ART } from '../fixtures';
import { createAlbumArt } from '../media';
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 曲のタグ（編集画面で扱うすべての項目）。モックでは、曲の情報と、編集で入れた値から作る */
/**
 * トラックのアルバムアート（画像のdata URLと、その情報。アートがなければ両方null）
 *
 * 埋め込みの画像を優先し、なければフォルダの画像を使う。
 */
export function albumArtOf(
  s: MockState,
  track: Track
): { url: string | null; info: AlbumArtInfo | null } {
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

  const picked = s.embeddedArt.get(track.id);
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
function embeddedArtSize(s: MockState, track: Track): number {
  const info = albumArtOf(s, track).info;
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
function writeAlbumArt(
  s: MockState,
  trackIds: string[],
  write: (track: Track) => boolean
): BulkUpdateResult {
  // アルバムアートは置き場所に関わらないため、音楽フォルダの曲を移し直さない
  const result: BulkUpdateResult = {
    updatedCount: 0,
    failedCount: 0,
    errors: [],
    organized: null,
    // アルバムアートの変更は、元に戻す記録を残さない（ADR-178）
    undoId: null
  };
  const updatedIds: string[] = [];
  for (const trackId of trackIds) {
    const track = s.tracks.find((t) => t.id === trackId);
    if (!track || track.isMissing) {
      result.failedCount++;
      result.errors.push(
        track
          ? `${track.filePath}: ファイルのオープンに失敗しました: No such file`
          : `トラックが見つかりません: ${trackId}`
      );
      continue;
    }
    const sizeBefore = embeddedArtSize(s, track);
    if (!write(track)) continue;
    // 画像の分だけ、ファイルのサイズが変わる
    track.fileSize += embeddedArtSize(s, track) - sizeBefore;
    result.updatedCount++;
    updatedIds.push(track.id);
  }
  // ほかのウィンドウ（メインウィンドウ）に、書き換えた曲の画像を読み直させる
  if (updatedIds.length > 0) {
    s.options.emit('tracksEdited', { trackIds: updatedIds, albumArt: true });
  }
  return result;
}

/** `commands/album_art.rs`のコマンド */
export function albumArtHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'getAlbumArtInfo' | 'pickAlbumArt' | 'setAlbumArt' | 'removeAlbumArt'
> {
  return {
    getAlbumArtInfo: (trackId) => {
      validateTrackId(trackId);
      const track = s.tracks.find((t) => t.id === trackId);
      if (!track) fail('NOT_FOUND', `トラックが見つかりません: ${trackId}`);
      return albumArtOf(s, track).info;
    },
    pickAlbumArt: () => {
      // 画像を選ぶダイアログ（Rust側が開く）の代わりに、決まった画像を選んだことにする（書き込まずに預かる）
      if (s.albumArtPickMode === 'cancel') return null;
      if (s.albumArtPickMode === 'tooLarge') fail('VALIDATION', '画像が大きすぎます（10MBまで）');
      const picture = ++s.pickedArtCount;
      s.pendingArt = { token: `mock-album-art-${picture}`, picture };
      return {
        token: s.pendingArt.token,
        dataUrl: createAlbumArt(`picked-${picture}`),
        mimeType: 'image/png',
        size: 512_000 + picture * 1_000,
        width: 1200,
        height: 1200
      };
    },
    setAlbumArt: (trackIds, token) => {
      validateAlbumArtTargets(trackIds);
      const held = s.pendingArt;
      if (!held || held.token !== token) {
        fail('VALIDATION', '画像が見つかりません。もう一度選んでください');
      }
      return writeAlbumArt(s, trackIds, (track) => {
        s.embeddedArt.set(track.id, held.picture);
        return true;
      });
    },
    removeAlbumArt: (trackIds) => {
      validateAlbumArtTargets(trackIds);
      return writeAlbumArt(s, trackIds, (track) => {
        // 埋め込みの画像がない曲は、書き換えない
        if (albumArtOf(s, track).info?.source !== 'embedded') return false;
        s.embeddedArt.set(track.id, null);
        return true;
      });
    }
  };
}
