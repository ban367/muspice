/**
 * ブラウザモック用のバックエンド: プレイリストとフォルダ
 *
 * Rustの`commands/playlist_cmd.rs`のコマンドと、その中で使う関数。
 */
import type { Playlist, PlaylistFolder, Track } from '#lib/types/models.js';
import { compareAsc, fail, now, UUID_PATTERN, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

export function validatePlaylistId(id: string): void {
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なプレイリストID形式です');
}

export function validatePlaylistName(name: string): void {
  if (!name.trim()) fail('VALIDATION', 'プレイリスト名を入力してください');
  if ([...name].length > 100) fail('VALIDATION', 'プレイリスト名は100文字以内で入力してください');
  if (/[<>:"/\\|?*]/.test(name)) {
    fail('VALIDATION', 'プレイリスト名に使用できない文字が含まれています');
  }
  if (name.includes('\0')) fail('VALIDATION', '不正なプレイリスト名: Null文字が含まれています');
}

export function findPlaylist(s: MockState, id: string): Playlist {
  const playlist = s.playlists.find((p) => p.id === id);
  if (!playlist) fail('NOT_FOUND', 'プレイリストが見つかりません');
  return playlist;
}

function findPlaylistFolder(s: MockState, id: string): PlaylistFolder {
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なフォルダID形式です');
  const folder = s.playlistFolders.find((f) => f.id === id);
  if (!folder) fail('NOT_FOUND', 'フォルダが見つかりません');
  return folder;
}

function validatePlaylistFolderName(name: string): void {
  if (!name.trim()) fail('VALIDATION', 'フォルダ名を入力してください');
  if ([...name].length > 100) fail('VALIDATION', 'フォルダ名は100文字以内で入力してください');
}

/** 手動の並び順で、いちばん後ろになる位置 */
export const nextPosition = (items: readonly { position: number }[]) =>
  Math.max(-1, ...items.map((item) => item.position)) + 1;

/** 新しいプレイリスト（フォルダの外。手動の並び順では、いちばん後ろ） */
export function newPlaylist(s: MockState, name: string, trackIds: string[] = []): Playlist {
  const timestamp = now();
  const playlist: Playlist = {
    id: crypto.randomUUID(),
    name,
    description: null,
    tracks: trackIds.map((trackId, position) => ({ trackId, position, addedAt: timestamp })),
    folderId: null,
    position: nextPosition(s.playlists),
    createdAt: timestamp,
    updatedAt: timestamp
  };
  s.playlists.push(playlist);
  return playlist;
}

/** プレイリストの曲（プレイリストの中の並び順） */
export function playlistTracks(s: MockState, playlist: Playlist): Track[] {
  const byId = new Map(s.tracks.map((track) => [track.id, track]));
  return [...playlist.tracks]
    .sort((a, b) => a.position - b.position)
    .map((entry) => byId.get(entry.trackId))
    .filter((track): track is Track => track !== undefined);
}

/** `commands/playlist_cmd.rs`のコマンド */
export function playlistsHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'createPlaylist'
  | 'createPlaylistWithTracks'
  | 'setPlaylistDescription'
  | 'getPlaylistFolders'
  | 'createPlaylistFolder'
  | 'renamePlaylistFolder'
  | 'deletePlaylistFolder'
  | 'movePlaylist'
  | 'reorderPlaylists'
  | 'reorderPlaylistFolders'
  | 'getPlaylists'
  | 'getPlaylistTracks'
  | 'deletePlaylist'
  | 'renamePlaylist'
  | 'addTracksToPlaylist'
  | 'removeTracksFromPlaylist'
  | 'restorePlaylistTracks'
  | 'reorderPlaylistTracks'
> {
  return {
    // 実装と同じく、前後の空白を除いた名前で作る
    createPlaylist: (name) => {
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      return newPlaylist(s, trimmed);
    },
    // 実装と同じく、同じ曲は最初の1回だけを入れ、見つからない曲があれば作らない
    createPlaylistWithTracks: (name, trackIds) => {
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      trackIds.forEach(validateTrackId);
      const unique = [...new Set(trackIds)];
      if (!unique.every((id) => s.tracks.some((track) => track.id === id))) {
        fail('NOT_FOUND', 'トラックが見つかりません');
      }
      return newPlaylist(s, trimmed, unique);
    },
    setPlaylistDescription: (playlistId, description) => {
      validatePlaylistId(playlistId);
      if (description !== null && [...description].length > 1000) {
        fail('VALIDATION', '説明は1000文字以内で入力してください');
      }
      const playlist = findPlaylist(s, playlistId);
      playlist.description = description?.trim() || null;
      playlist.updatedAt = now();
      return null;
    },
    getPlaylistFolders: () =>
      [...s.playlistFolders].sort(
        (a, b) => a.position - b.position || compareAsc(a.createdAt, b.createdAt)
      ),
    createPlaylistFolder: (name) => {
      const trimmed = name.trim();
      validatePlaylistFolderName(trimmed);
      const folder: PlaylistFolder = {
        id: crypto.randomUUID(),
        name: trimmed,
        position: nextPosition(s.playlistFolders),
        createdAt: now()
      };
      s.playlistFolders.push(folder);
      return folder;
    },
    renamePlaylistFolder: (folderId, name) => {
      const folder = findPlaylistFolder(s, folderId);
      const trimmed = name.trim();
      validatePlaylistFolderName(trimmed);
      folder.name = trimmed;
      return null;
    },
    // 実装と同じく、中のプレイリストは消さず、フォルダの外へ出す
    deletePlaylistFolder: (folderId) => {
      findPlaylistFolder(s, folderId);
      for (const playlist of s.playlists) {
        if (playlist.folderId === folderId) playlist.folderId = null;
      }
      s.playlistFolders = s.playlistFolders.filter((folder) => folder.id !== folderId);
      return null;
    },
    movePlaylist: (playlistId, folderId) => {
      validatePlaylistId(playlistId);
      if (folderId !== null && !UUID_PATTERN.test(folderId)) {
        fail('VALIDATION', '不正なフォルダID形式です');
      }
      const playlist = s.playlists.find((p) => p.id === playlistId);
      if (!playlist || (folderId !== null && !s.playlistFolders.some((f) => f.id === folderId))) {
        fail('NOT_FOUND', 'プレイリストまたはフォルダが見つかりません');
      }
      playlist.position = nextPosition(s.playlists);
      playlist.folderId = folderId;
      return null;
    },
    reorderPlaylists: (playlistIds) => {
      playlistIds.forEach(validatePlaylistId);
      playlistIds.forEach((id, position) => {
        const playlist = s.playlists.find((p) => p.id === id);
        if (playlist) playlist.position = position;
      });
      return null;
    },
    reorderPlaylistFolders: (folderIds) => {
      folderIds.forEach((id, position) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なフォルダID形式です');
        const folder = s.playlistFolders.find((f) => f.id === id);
        if (folder) folder.position = position;
      });
      return null;
    },
    getPlaylists: () =>
      [...s.playlists]
        .sort((a, b) => compareAsc(b.createdAt, a.createdAt))
        .map((playlist) => ({
          ...playlist,
          tracks: [...playlist.tracks].sort((a, b) => a.position - b.position)
        })),
    // 実装と同じく、見つからないプレイリストは空の一覧を返す
    getPlaylistTracks: (playlistId) => {
      validatePlaylistId(playlistId);
      const playlist = s.playlists.find((p) => p.id === playlistId);
      return playlist ? playlistTracks(s, playlist) : [];
    },
    deletePlaylist: (playlistId) => {
      validatePlaylistId(playlistId);
      findPlaylist(s, playlistId);
      s.playlists = s.playlists.filter((playlist) => playlist.id !== playlistId);
      return null;
    },
    renamePlaylist: (playlistId, name) => {
      validatePlaylistId(playlistId);
      const trimmed = name.trim();
      validatePlaylistName(trimmed);
      const playlist = findPlaylist(s, playlistId);
      playlist.name = trimmed;
      playlist.updatedAt = now();
      return null;
    },
    addTracksToPlaylist: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      if (trackIds.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      trackIds.forEach(validateTrackId);
      const playlist = s.playlists.find((p) => p.id === playlistId);
      // 実装と同じく、見つからないトラックがあれば1曲も追加しない
      if (!playlist || !trackIds.every((id) => s.tracks.some((track) => track.id === id))) {
        fail('NOT_FOUND', 'プレイリストまたはトラックが見つかりません');
      }
      const timestamp = now();
      let added = 0;
      for (const trackId of trackIds) {
        // 追加済みの場合は飛ばす
        if (playlist.tracks.some((entry) => entry.trackId === trackId)) continue;
        const lastPosition = Math.max(-1, ...playlist.tracks.map((entry) => entry.position));
        playlist.tracks.push({ trackId, position: lastPosition + 1, addedAt: timestamp });
        added++;
      }
      if (added > 0) playlist.updatedAt = timestamp;
      return added;
    },
    // 実装と同じく、入っていないトラックは飛ばし、外したトラック数を返す
    removeTracksFromPlaylist: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      if (trackIds.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      trackIds.forEach(validateTrackId);
      const playlist = findPlaylist(s, playlistId);
      const before = playlist.tracks.length;
      // 削除後はpositionを連番に振り直す
      playlist.tracks = playlist.tracks
        .filter((entry) => !trackIds.includes(entry.trackId))
        .sort((a, b) => a.position - b.position)
        .map((entry, position) => ({ ...entry, position }));
      const removed = before - playlist.tracks.length;
      if (removed > 0) playlist.updatedAt = now();
      return removed;
    },
    restorePlaylistTracks: (playlistId, entries) => {
      validatePlaylistId(playlistId);
      if (entries.length === 0) {
        fail('VALIDATION', 'トラックIDが指定されていません');
      }
      for (const entry of entries) {
        validateTrackId(entry.trackId);
        if (!Number.isInteger(entry.position) || entry.position < 0) {
          fail('VALIDATION', '不正な位置です');
        }
        if (Number.isNaN(Date.parse(entry.addedAt))) {
          fail('VALIDATION', '不正な追加日時です');
        }
      }
      const playlist = findPlaylist(s, playlistId);
      // 位置の小さい順に、元の位置へ入れる（すでに入っている曲・ライブラリにない曲は飛ばす）
      const order = [...playlist.tracks].sort((a, b) => a.position - b.position);
      let restored = 0;
      for (const entry of [...entries].sort((a, b) => a.position - b.position)) {
        if (order.some((current) => current.trackId === entry.trackId)) continue;
        if (!s.tracks.some((track) => track.id === entry.trackId)) continue;
        order.splice(Math.min(entry.position, order.length), 0, { ...entry });
        restored++;
      }
      if (restored > 0) {
        playlist.tracks = order.map((entry, position) => ({ ...entry, position }));
        playlist.updatedAt = now();
      }
      return restored;
    },
    reorderPlaylistTracks: (playlistId, trackIds) => {
      validatePlaylistId(playlistId);
      trackIds.forEach(validateTrackId);
      const playlist = findPlaylist(s, playlistId);
      trackIds.forEach((trackId, position) => {
        const entry = playlist.tracks.find((e) => e.trackId === trackId);
        if (entry) entry.position = position;
      });
      playlist.updatedAt = now();
      return null;
    }
  };
}
