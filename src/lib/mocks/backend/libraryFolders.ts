/**
 * ブラウザモック用のバックエンド: ライブラリフォルダ
 *
 * Rustの`commands/library_folders.rs`のコマンドと、その中で使う関数。
 */
import type { FolderRelocation, RescanResult, Track } from '#lib/types/models.js';
import { IMPORT_STEP_MS } from './import.js';
import {
  compareAsc,
  fail,
  folderPrefix,
  isSameOrWithin,
  normalizeFolderPath,
  now,
  UUID_PATTERN
} from './shared.js';
import type { MockLibraryFolder, MockState } from './state.js';
import { removeTracks } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

/** 再スキャン・場所の付け替えで、読み込んだことにするファイルの数（進捗表示の確認用） */
const RESCAN_PROGRESS_STEPS = 5;

export const tracksUnder = (s: MockState, folder: string) =>
  s.tracks.filter((track) => track.filePath.startsWith(folderPrefix(folder)));

/**
 * 再スキャンの進み具合を送る
 * @returns 中止を頼まれて、途中でやめたか（中止できる再スキャンの時だけ）
 */
async function sendRescanProgress(s: MockState, folder: string): Promise<boolean> {
  const files = tracksUnder(s, folder).slice(0, RESCAN_PROGRESS_STEPS);
  for (const [index, track] of files.entries()) {
    if (s.rescanCancel.active && s.rescanCancel.requested) return true;
    s.options.emit('libraryScanProgress', {
      current: index + 1,
      total: files.length,
      currentFile: track.fileName
    });
    await s.sleep(IMPORT_STEP_MS);
  }
  return false;
}

/**
 * インポートしたフォルダを記録する（フォルダ同士は入れ子にしない）
 *
 * 新しく登録するフォルダは、まとめる中のフォルダの読み込まないフォルダを引き継ぐ（Rustの
 * `import_exclusions`。モックはファイルシステムを読まないため、既知のアプリのフォルダは入れない）。
 * まとめる中のフォルダが音楽フォルダなら、新しく登録するフォルダを音楽フォルダにする。
 *
 * @returns 記録したフォルダ（同じフォルダを含む。登録済みのフォルダの中ならnull）
 */
export function registerLibraryFolder(s: MockState, path: string): MockLibraryFolder | null {
  const same = s.libraryFolders.find((folder) => folder.path === path);
  if (same) {
    same.lastScannedAt = now();
    return same;
  }
  if (s.libraryFolders.some((folder) => isSameOrWithin(path, folder.path))) return null;
  const nested = s.libraryFolders.filter((folder) => isSameOrWithin(folder.path, path));
  s.libraryFolders = s.libraryFolders.filter((folder) => !nested.includes(folder));
  const registered: MockLibraryFolder = {
    id: crypto.randomUUID(),
    path,
    exists: true,
    addedAt: now(),
    lastScannedAt: now(),
    exclusions: nested.flatMap((folder) =>
      folder.exclusions.map((exclusion) => ({
        id: crypto.randomUUID(),
        path: `${folder.path}/${exclusion.path}`.slice(folderPrefix(path).length)
      }))
    ),
    isMusicFolder: nested.some((folder) => folder.isMusicFolder),
    // モックでは、`/Volumes/NAS`の下をネットワーク上のボリュームとする（Rustは`mount`の出力で調べる）
    isNetwork: isSameOrWithin(path, '/Volumes/NAS')
  };
  s.libraryFolders.push(registered);
  return registered;
}

/** 変更のなかった再スキャンの結果 */
const unchangedRescanResult = (): RescanResult => ({
  addedCount: 0,
  updatedCount: 0,
  relinkedCount: 0,
  missingCount: 0,
  restoredCount: 0,
  errorCount: 0,
  errors: [],
  missingSkipped: false,
  cancelled: false
});

function findLibraryFolder(s: MockState, folderId: string) {
  if (!UUID_PATTERN.test(folderId)) fail('VALIDATION', '不正なライブラリフォルダID形式です');
  const folder = s.libraryFolders.find((f) => f.id === folderId);
  if (!folder) fail('NOT_FOUND', 'ライブラリフォルダが見つかりません');
  return folder;
}

/** 読み込まないフォルダと、それを持つライブラリフォルダ */
function findExclusion(s: MockState, exclusionId: string) {
  if (!UUID_PATTERN.test(exclusionId)) {
    fail('VALIDATION', '不正な読み込まないフォルダのID形式です');
  }
  for (const folder of s.libraryFolders) {
    const exclusion = folder.exclusions.find((e) => e.id === exclusionId);
    if (exclusion) return { folder, exclusion };
  }
  fail('NOT_FOUND', '読み込まないフォルダが見つかりません');
}

/** 読み込まないフォルダの中にある曲 */
const tracksInExclusion = (s: MockState, folder: MockLibraryFolder, relative: string) =>
  tracksUnder(s, `${folder.path}/${relative}`);

/** 読み込まないフォルダの追加で、選んだことにするフォルダ（Rust側のダイアログの代わり） */
function pickExclusionFolder(s: MockState, folder: MockLibraryFolder): string | null {
  if (s.exclusionFolder !== undefined) return s.exclusionFolder;
  // 曲のある、まだ読み込まないフォルダにしていない最初のフォルダ（アーティストのフォルダ）
  const firstSegments = tracksUnder(s, folder.path)
    .map((track) => track.filePath.slice(folderPrefix(folder.path).length).split('/')[0])
    .filter((segment) => !folder.exclusions.some((e) => isSameOrWithin(segment, e.path)))
    .sort(compareAsc);
  return firstSegments.length > 0 ? `${folder.path}/${firstSegments[0]}` : null;
}

/** 選んだフォルダを、ライブラリフォルダからの相対パスにする（Rustの`relative_to_folder`） */
function relativeToFolder(folder: MockLibraryFolder, selected: string): string {
  const path = normalizeFolderPath(selected);
  if (path === folder.path) {
    fail('VALIDATION', 'ライブラリフォルダそのものは、読み込まないフォルダにできません');
  }
  if (!isSameOrWithin(path, folder.path)) {
    fail('VALIDATION', 'ライブラリフォルダの中のフォルダを選んでください');
  }
  return path.slice(folderPrefix(folder.path).length);
}

/** 付け替えると、パスの先頭を付け替えた曲の新しいパス（Rustの`replace_track_path_prefix`） */
const relocatedPath = (track: Track, from: string, to: string) =>
  `${folderPrefix(to)}${track.filePath.slice(folderPrefix(from).length)}`;

/**
 * 付け替えられない場所なら、その理由（Rustの`relocation_blocker`。付け替えられる場所ならnull）
 *
 * 今の場所・ほかのライブラリフォルダ・転送先デバイスのフォルダと重なる場所と、付け替えるとほかの曲と
 * 同じパスになる曲がある場所には付け替えない。
 */
function relocationBlocker(
  s: MockState,
  folder: MockLibraryFolder,
  path: string
): Exclude<FolderRelocation, { kind: 'ready' }> | null {
  const overlaps = (a: string, b: string) => isSameOrWithin(a, b) || isSameOrWithin(b, a);
  if (overlaps(path, folder.path)) return { kind: 'overlapsCurrent', path };
  const other = s.libraryFolders.find((f) => f !== folder && overlaps(path, f.path));
  if (other) return { kind: 'overlapsLibraryFolder', path, libraryFolderPath: other.path };
  const device = s.syncDevices.find((d) => overlaps(path, d.path));
  if (device) return { kind: 'overlapsDevice', path, deviceName: device.name };
  const moved = tracksUnder(s, folder.path);
  const otherPaths = new Set(
    s.tracks.filter((track) => !moved.includes(track)).map((track) => track.filePath)
  );
  const conflictCount = moved.filter((track) =>
    otherPaths.has(relocatedPath(track, folder.path, path))
  ).length;
  if (conflictCount > 0) return { kind: 'conflicts', path, conflictCount };
  return null;
}

/** `commands/library_folders.rs`のコマンド */
export function libraryFoldersHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getLibraryFolders'
  | 'removeMissingTracks'
  | 'removeLibraryFolder'
  | 'planLibraryFolderRelocation'
  | 'relocateLibraryFolder'
  | 'cancelLibraryFolderRelocation'
  | 'addLibraryFolderExclusion'
  | 'removeExcludedTracks'
  | 'removeLibraryFolderExclusion'
  | 'rescanOutsideTracks'
  | 'rescanLibraryFolder'
  | 'cancelLibraryRescan'
> {
  return {
    getLibraryFolders: () => {
      const folders = [...s.libraryFolders]
        .sort((a, b) => compareAsc(a.path, b.path))
        .map((folder) => ({
          ...folder,
          trackCount: tracksUnder(s, folder.path).length,
          exclusions: [...folder.exclusions]
            .sort((a, b) => compareAsc(a.path, b.path))
            .map((exclusion) => ({
              ...exclusion,
              trackCount: tracksInExclusion(s, folder, exclusion.path).length
            }))
        }));
      const registered = folders.reduce((sum, folder) => sum + folder.trackCount, 0);
      const musicFolder = folders.find((folder) => folder.isMusicFolder);
      return {
        folders,
        unregisteredTrackCount: s.tracks.length - registered,
        missingTrackCount: s.tracks.filter((track) => track.isMissing).length,
        outsideMusicFolderTrackCount: musicFolder ? s.tracks.length - musicFolder.trackCount : null
      };
    },
    // 見つからない曲を、すべてライブラリから外す
    removeMissingTracks: () => {
      const removed = removeTracks(
        s,
        s.tracks.filter((track) => track.isMissing).map((track) => track.id)
      );
      if (removed > 0) s.options.emit('libraryChanged', null);
      return removed;
    },
    // 音楽フォルダのライブラリフォルダは削除できない（ADR-139）
    removeLibraryFolder: (folderId, removeTracksToo) => {
      const folder = findLibraryFolder(s, folderId);
      if (folder.isMusicFolder) {
        fail(
          'VALIDATION',
          '音楽フォルダは削除できません。ほかのフォルダにするには、音楽フォルダを変更してください'
        );
      }
      const removed = removeTracksToo
        ? removeTracks(
            s,
            tracksUnder(s, folder.path).map((track) => track.id)
          )
        : 0;
      s.libraryFolders = s.libraryFolders.filter((f) => f.id !== folderId);
      if (removed > 0) s.options.emit('libraryChanged', null);
      return removed;
    },
    // 実装はRust側のダイアログで選ぶ。モックは`setRelocationFolder`のフォルダを選んだことにする
    planLibraryFolderRelocation: (folderId) => {
      const folder = findLibraryFolder(s, folderId);
      s.pendingRelocation = null;
      if (s.relocationFolder === null) return null;
      const path = normalizeFolderPath(s.relocationFolder);
      const blocked = relocationBlocker(s, folder, path);
      if (blocked) return blocked;
      s.pendingRelocation = { folderId: folder.id, path };
      const moved = tracksUnder(s, folder.path);
      // 実ファイルは存在しないため、見つからない曲のほかは、新しい場所で見つかったことにする
      return {
        kind: 'ready',
        path,
        trackCount: moved.length,
        foundCount: moved.filter((track) => !track.isMissing).length
      };
    },
    // 実ファイルは存在しないため、付け替えた後の再スキャンは「変更なし」として扱う
    relocateLibraryFolder: async (folderId) => {
      const folder = findLibraryFolder(s, folderId);
      const held = s.pendingRelocation;
      s.pendingRelocation = null;
      if (!held || held.folderId !== folder.id) {
        fail('NOT_FOUND', '付け替える場所が選ばれていません');
      }
      if (relocationBlocker(s, folder, held.path)) {
        fail('VALIDATION', '選んだ場所には付け替えられなくなりました。もう一度選んでください');
      }
      const moved = tracksUnder(s, folder.path);
      for (const track of moved) track.filePath = relocatedPath(track, folder.path, held.path);
      folder.path = held.path;
      folder.exists = true;
      // 実装と同じく、付け替えた後に新しい場所を再スキャンする
      await sendRescanProgress(s, folder.path);
      folder.lastScannedAt = now();
      s.options.emit('libraryChanged', null);
      return { path: held.path, relocatedCount: moved.length, rescan: unchangedRescanResult() };
    },
    cancelLibraryFolderRelocation: () => {
      s.pendingRelocation = null;
      return null;
    },
    // 実装はRust側のダイアログで選ぶ。モックは`setExclusionFolder`のフォルダを選んだことにする
    addLibraryFolderExclusion: (folderId) => {
      const folder = findLibraryFolder(s, folderId);
      if (!folder.exists) {
        fail(
          'NOT_FOUND',
          `フォルダが見つかりません: ${folder.path}（外付けドライブなどが接続されているか確認してください）`
        );
      }
      const selected = pickExclusionFolder(s, folder);
      if (selected === null) return null;
      const relative = relativeToFolder(folder, selected);
      if (folder.exclusions.some((e) => isSameOrWithin(relative, e.path))) {
        fail('VALIDATION', 'すでに読み込まないフォルダです（または、その中のフォルダです）');
      }
      // 除外しているフォルダを含むフォルダは、中の除外をまとめる（Rustの`add_exclusion`）
      folder.exclusions = folder.exclusions.filter((e) => !isSameOrWithin(e.path, relative));
      const exclusion = { id: crypto.randomUUID(), path: relative };
      folder.exclusions.push(exclusion);
      return { ...exclusion, trackCount: tracksInExclusion(s, folder, relative).length };
    },
    removeExcludedTracks: (exclusionId) => {
      const { folder, exclusion } = findExclusion(s, exclusionId);
      const removed = removeTracks(
        s,
        tracksInExclusion(s, folder, exclusion.path).map((track) => track.id)
      );
      if (removed > 0) s.options.emit('libraryChanged', null);
      return removed;
    },
    // 実ファイルは存在しないため、再スキャンは「変更なし」として扱う
    removeLibraryFolderExclusion: (exclusionId) => {
      const { folder, exclusion } = findExclusion(s, exclusionId);
      folder.exclusions = folder.exclusions.filter((e) => e !== exclusion);
      if (!folder.exists) return null;
      folder.lastScannedAt = now();
      return unchangedRescanResult();
    },
    // 実ファイルは存在しないため、見つかるフォルダは「変更なし」として扱う
    // ライブラリフォルダの外の曲を確かめる（モックのファイルは変わらないため、変更なし）
    rescanOutsideTracks: () => unchangedRescanResult(),
    rescanLibraryFolder: async (folderId) => {
      const folder = findLibraryFolder(s, folderId);
      if (!folder.exists) {
        fail(
          'NOT_FOUND',
          `フォルダが見つかりません: ${folder.path}（外付けドライブなどが接続されているか確認してください）`
        );
      }
      // 設定の画面から始めた再スキャンは、中止できる（中止した時は、スキャンの日時を記録しない）
      s.rescanCancel = { active: true, requested: false };
      try {
        if (await sendRescanProgress(s, folder.path)) {
          return { ...unchangedRescanResult(), cancelled: true };
        }
      } finally {
        s.rescanCancel.active = false;
      }
      folder.lastScannedAt = now();
      return unchangedRescanResult();
    },
    // 実行中の再スキャンを、次のファイルの前で止めさせる（実行中でなければ、何も起きない）
    cancelLibraryRescan: () => {
      s.rescanCancel.requested = true;
      return null;
    }
  };
}
