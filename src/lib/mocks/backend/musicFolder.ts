/**
 * ブラウザモック用のバックエンド: 音楽フォルダ
 *
 * Rustの`commands/music_folder.rs`のコマンドと、その中で使う関数。
 */
import type { MusicFolderChange, MusicFolderSource, Track } from '#lib/types/models.js';
import { groupArtist } from '#lib/utils/albumKey.js';
import { organizedRelativePath, parseOrganizeTemplate } from '../fileOrganize';
import { overlappingDevice } from './devices.js';
import { importAudioFiles, mockFileNames } from './import.js';
import { registerLibraryFolder, tracksUnder } from './libraryFolders.js';
import { clearSavedQueue } from './player.js';
import { compareAsc, fail, normalizeFolderPath, now } from './shared.js';
import type { MockLibraryFolder, MockState } from './state.js';
import { removeTracks } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

/** OSの音楽フォルダ（Rustの`audio_dir`の代わり。ライブラリフォルダとして登録してある。既定の音楽
 * フォルダは、この中に作る） */
export const SYSTEM_MUSIC_FOLDER = '/Users/demo/Music';

/** 既定の音楽フォルダ（OSの音楽フォルダの中の`Muspice`。ADR-083） */
const DEFAULT_MUSIC_FOLDER = `${SYSTEM_MUSIC_FOLDER}/Muspice`;

/** 音楽フォルダの書式の例に出す曲の数（Rustの`TEMPLATE_EXAMPLE_COUNT`と同じ） */
const TEMPLATE_EXAMPLE_COUNT = 5;

/**
 * 音楽フォルダを選ぶ（Rustの`commands/music_folder.rs`の`set_music_folder`。ADR-086）
 *
 * 既定のフォルダは`DEFAULT_MUSIC_FOLDER`、ほかのフォルダは`setFolderResult`で選んだことにしたもの
 * （nullなら、選ばずに閉じた）。新しいフォルダの外に曲があれば、置き換えずに確認を求める（フォルダを
 * 預かる）。なければ、そのまま音楽フォルダにする（`changeMusicFolder`）。
 */
async function setMusicFolder(
  s: MockState,
  source: MusicFolderSource
): Promise<MusicFolderChange | null> {
  s.pendingMusicFolder = null;
  let selected: string | null;
  switch (source) {
    case 'default':
      selected = DEFAULT_MUSIC_FOLDER;
      break;
    case 'pick':
      selected = s.folderResult;
      break;
    case 'picked':
      if (s.pickedMusicFolder === null) {
        fail('VALIDATION', '音楽フォルダにするフォルダが選ばれていません');
      }
      selected = s.pickedMusicFolder;
      break;
  }
  if (selected === null) return null;
  const path = normalizeFolderPath(selected);
  if (s.libraryFolders.some((folder) => folder.isMusicFolder && folder.path === path)) {
    return { kind: 'set', path, imported: null, replaced: null };
  }
  rejectDeviceOverlap(s, path);
  const kept = tracksUnder(s, path).length;
  const removed = s.tracks.length - kept;
  if (removed > 0) {
    s.pendingMusicFolder = path;
    return {
      kind: 'confirmReplace',
      path,
      removedTrackCount: removed,
      keptTrackCount: kept,
      playlistCount: s.playlists.length
    };
  }
  return changeMusicFolder(s, path, false);
}

/** 転送先デバイスのフォルダと重なるフォルダは、音楽フォルダにできない（Rustの`reject_device_overlap`） */
function rejectDeviceOverlap(s: MockState, path: string): void {
  const device = overlappingDevice(s, path);
  if (device) {
    fail(
      'VALIDATION',
      `転送先デバイス「${device.name}」のフォルダと重なるフォルダは、音楽フォルダにできません`
    );
  }
}

/**
 * 預かっている音楽フォルダで、ライブラリを置き換える（Rustの`confirm_music_folder_change`）
 *
 * バックアップは、書き出したことにして、`backups/`の中の場所を返す。
 */
async function confirmMusicFolderChange(s: MockState, backup: boolean): Promise<MusicFolderChange> {
  const path = s.pendingMusicFolder;
  s.pendingMusicFolder = null;
  if (path === null) fail('NOT_FOUND', '置き換える音楽フォルダが選ばれていません');
  const change = await changeMusicFolder(s, path, true);
  if (change.kind === 'set' && change.replaced && backup) {
    change.replaced.backupPath = `/Users/demo/Library/Application Support/com.ban367.muspice/backups/before-music-folder-${now().slice(0, 19).replace(/[-:]/g, '').replace('T', '-')}.muspicebackup`;
  }
  // 前のライブラリの曲をキューに残さない（保存してあるキューを空にし、メインウィンドウにクリアさせる）
  if (change.kind === 'set' && change.replaced) {
    clearSavedQueue(s);
    s.options.emit('clearPlayQueue', null);
  }
  return change;
}

/**
 * ライブラリを`path`の中身にする（Rustの`change_music_folder`の後半）
 *
 * 新しいフォルダの外の曲と、ほかのライブラリフォルダを外し、`replace`ならプレイリストとプレイリストの
 * フォルダも消す（オートプレイリストは残す）。登録済みのライブラリフォルダなら印を付けるだけ、
 * 新しいフォルダは`setMusicFolderFileCount`の数の曲を読み込んで登録する（0なら空のフォルダ）。
 */
async function changeMusicFolder(
  s: MockState,
  path: string,
  replace: boolean
): Promise<MusicFolderChange> {
  const inside = new Set(tracksUnder(s, path).map((track) => track.id));
  const removedTrackCount = removeTracks(
    s,
    s.tracks.filter((track) => !inside.has(track.id)).map((track) => track.id)
  );
  let removedPlaylistCount = 0;
  if (replace) {
    removedPlaylistCount = s.playlists.length;
    s.playlists = [];
    s.playlistFolders = [];
  }
  s.libraryFolders = s.libraryFolders.filter((folder) => folder.path === path);
  const replaced = replace ? { removedTrackCount, removedPlaylistCount, backupPath: null } : null;
  const registered = s.libraryFolders[0];
  let change: MusicFolderChange;
  if (registered) {
    markMusicFolder(s, registered);
    change = { kind: 'set', path, imported: null, replaced };
  } else {
    const imported = await importAudioFiles(
      s,
      path,
      mockFileNames(s.musicFolderFileCount),
      'Skip',
      true
    );
    markMusicFolder(s, registerLibraryFolder(s, path)!);
    change = { kind: 'set', path, imported, replaced };
  }
  s.options.emit('libraryChanged', null);
  return change;
}

/** ライブラリフォルダを音楽フォルダにする（ほかのフォルダの印は外す） */
export function markMusicFolder(s: MockState, target: MockLibraryFolder): void {
  for (const folder of s.libraryFolders) folder.isMusicFolder = folder === target;
}

/**
 * 音楽フォルダの書式の例（Rustの`preview_music_folder_template`）
 *
 * 最近追加したアルバム（アルバムアーティスト・アルバムごと）の最初の曲を、書式に当てはめる。
 */
function previewMusicFolderTemplate(s: MockState, templateText: string): string[] {
  const template = parseOrganizeTemplate(templateText);
  const albums = new Map<string, { first: Track; addedAt: string }>();
  const order = (track: Track) =>
    [track.discNumber ?? -1, track.trackNumber ?? -1, track.filePath] as const;
  for (const track of s.tracks.filter((track) => !track.isMissing)) {
    const key = JSON.stringify([track.album, groupArtist(track)]);
    const album = albums.get(key);
    if (!album) {
      albums.set(key, { first: track, addedAt: track.createdAt });
      continue;
    }
    if (track.createdAt > album.addedAt) album.addedAt = track.createdAt;
    const [disc, number, path] = order(track);
    const [firstDisc, firstNumber, firstPath] = order(album.first);
    if (
      disc < firstDisc ||
      (disc === firstDisc && (number < firstNumber || (number === firstNumber && path < firstPath)))
    ) {
      album.first = track;
    }
  }
  return [...albums.values()]
    .sort(
      (a, b) => compareAsc(b.addedAt, a.addedAt) || compareAsc(a.first.filePath, b.first.filePath)
    )
    .slice(0, TEMPLATE_EXAMPLE_COUNT)
    .map((album) => organizedRelativePath(template, album.first));
}

/** `commands/music_folder.rs`のコマンド */
export function musicFolderHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getMusicFolder'
  | 'pickMusicFolder'
  | 'setMusicFolder'
  | 'confirmMusicFolderChange'
  | 'cancelMusicFolderChange'
  | 'previewMusicFolderTemplate'
> {
  return {
    getMusicFolder: () => {
      const folder = s.libraryFolders.find((candidate) => candidate.isMusicFolder);
      return {
        folder: folder ? { id: folder.id, path: folder.path, exists: folder.exists } : null,
        defaultFolder: DEFAULT_MUSIC_FOLDER
      };
    },
    // 実装はRust側のダイアログで選ぶ。モックは`setFolderResult`のフォルダを選んだことにする
    pickMusicFolder: () => {
      if (s.folderResult === null) return null;
      const path = normalizeFolderPath(s.folderResult);
      rejectDeviceOverlap(s, path);
      s.pickedMusicFolder = path;
      return s.pickedMusicFolder;
    },
    setMusicFolder: async (source) => {
      const change = await setMusicFolder(s, source);
      // 音楽フォルダにしたら、選んだフォルダを手放す（置き換えの確認では、もう一度「適用」できるよう残す）
      if (change?.kind === 'set') s.pickedMusicFolder = null;
      return change;
    },
    confirmMusicFolderChange: (backup) => confirmMusicFolderChange(s, backup),
    cancelMusicFolderChange: () => {
      s.pendingMusicFolder = null;
      return null;
    },
    previewMusicFolderTemplate: (template) => previewMusicFolderTemplate(s, template)
  };
}
