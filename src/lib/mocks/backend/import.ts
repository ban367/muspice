/**
 * ブラウザモック用のバックエンド: 曲の取り込み
 *
 * Rustの`commands/import.rs`のコマンドと、その中で使う関数。
 */
import type {
  DuplicateAction,
  FolderImportMode,
  ImportOutcome,
  ImportResult,
  NotCopied,
  PendingFolderImport,
  Track
} from '#lib/types/models.js';
import { organizedRelativePath, parseOrganizeTemplate } from '../fileOrganize';
import { fileFormatName } from '../fixtures';
import { overlappingDevice } from './devices.js';
import { registerLibraryFolder } from './libraryFolders.js';
import { forgetRemovedPath, isRemovedPath } from './removedTracks.js';
import { fail, folderPrefix, isSameOrWithin, normalizeFolderPath, now } from './shared.js';
import type { MockImportTargets, MockLibraryFolder, MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** インポートできる音楽ファイルの拡張子（Rustの`SUPPORTED_EXTENSIONS`と同じ） */
const AUDIO_EXTENSIONS = [
  'mp3',
  'flac',
  'wav',
  'm4a',
  'm4b',
  'aac',
  'mp2',
  'aiff',
  'aif',
  'ogg',
  'opus',
  'wv',
  'ape'
];

/** ファイルを選ぶインポートで、選んだことにするファイル（フォルダと名前） */
const PICKED_FILES_FOLDER = '/Users/mock/Downloads';

const PICKED_FILE_NAMES = ['Picked Song A.flac', 'Picked Song B.mp3'];

/** ウィンドウへのドロップ・「このアプリで開く」で渡されたファイルが、あることにするフォルダ */
export const DROPPED_FILES_FOLDER = '/Users/mock/Desktop';

/** インポート時に「見つかった」ことにするファイル数 */
export const IMPORT_FILE_COUNT = 6;

/** コピーの後に残す、音楽フォルダのドライブの空き容量（Rustの`SPACE_MARGIN_BYTES`と同じ） */
export const COPY_SPACE_MARGIN_BYTES = 64 * 1024 ** 2;

/** インポートの1ファイルあたりの処理時間（進捗表示の確認用） */
export const IMPORT_STEP_MS = 150;

const isImportCancelled = (s: MockState) => s.importCancel.active && s.importCancel.requested;

/** 中止できる取り込みとして実行する（Rustの`ImportCancel::begin`） */
async function cancellableImport<T>(s: MockState, run: () => Promise<T>): Promise<T> {
  s.importCancel = { active: true, requested: false };
  try {
    return await run();
  } finally {
    s.importCancel.active = false;
  }
}

/**
 * フォルダのインポート（フォルダは`setFolderResult`で選んだことにしたもの。nullなら選ばずに閉じた）
 *
 * 実際のスキャンの代わりに、フォルダパスから決定的なファイル一覧を生成する。
 * 同じフォルダを再度インポートすると、2回目は重複として扱われる。
 */
async function importFolder(
  s: MockState,
  duplicateAction: DuplicateAction
): Promise<ImportOutcome | null> {
  if (s.folderResult === null) return null;
  return startImport(
    s,
    { files: [], folders: [normalizeFolderPath(s.folderResult)] },
    duplicateAction
  );
}

/** フォルダのインポートで「見つかった」ことにするファイルの名前 */
export const mockFileNames = (count: number) =>
  Array.from(
    { length: count },
    (_, index) => `Mock Track ${String(index + 1).padStart(2, '0')}.mp3`
  );

/** 音楽ファイルか（拡張子で決める。大文字と小文字は区別しない） */
export function isAudioFileName(fileName: string): boolean {
  const extension = fileName.includes('.') ? fileName.split('.').pop()!.toLowerCase() : '';
  return AUDIO_EXTENSIONS.includes(extension);
}

/**
 * フォルダにあることにした音楽ファイルを、ライブラリへ登録する（フォルダ・ファイルのインポートで共通）
 *
 * 実ファイルは存在しないため、曲の内容はファイル名から決める。移動・改名されたファイルの
 * 対応付けは再現しない。
 */
export async function importAudioFiles(
  s: MockState,
  folder: string,
  fileNames: string[],
  duplicateAction: DuplicateAction,
  // フォルダの取り込みか（ライブラリから削除した曲を読み込み直さない。ファイルを選んだ時は取り込む）
  skipRemoved = false
): Promise<ImportResult> {
  const result = emptyImportResult();

  for (const [index, fileName] of fileNames.entries()) {
    // 中止を頼まれたら、次のファイルは読まない
    if (isImportCancelled(s)) {
      result.cancelled = true;
      break;
    }
    const filePath = `${folderPrefix(folder)}${fileName}`;
    if (skipRemoved && isRemovedPath(s, filePath)) {
      result.removedSkippedCount++;
      continue;
    }
    s.options.emit('importProgress', {
      phase: 'reading',
      current: index + 1,
      total: fileNames.length,
      currentFile: fileName
    });
    await s.sleep(IMPORT_STEP_MS);

    const existing = s.tracks.find((track) => track.filePath === filePath);
    if (existing && duplicateAction === 'Skip') {
      result.skippedCount++;
      continue;
    }

    if (existing) {
      existing.updatedAt = now();
    } else {
      s.tracks.push(mockTrack(folder, fileName, index));
      // 登録した場所は、削除した曲の記録から外す
      forgetRemovedPath(s, filePath);
    }
    result.importedCount++;
  }

  return result;
}

const emptyImportResult = (): ImportResult => ({
  importedCount: 0,
  skippedCount: 0,
  relinkedCount: 0,
  errorCount: 0,
  errors: [],
  copiedCount: 0,
  notCopied: [],
  removedSkippedCount: 0,
  cancelled: false
});

/**
 * フォルダにあることにした音楽ファイルの、曲の内容（実ファイルはないため、ファイル名から決める）
 * @param index - フォルダの中での順番（トラック番号・長さに使う）
 */
export function mockTrack(folder: string, fileName: string, index: number): Track {
  const album = folder.split(/[\\/]/).filter(Boolean).pop() || 'Imported';
  const duration = 150 + index * 17;
  const timestamp = now();
  return {
    id: crypto.randomUUID(),
    filePath: `${folderPrefix(folder)}${fileName}`,
    fileName,
    title: fileName.replace(/\.[^.]+$/, ''),
    artist: 'Mock Importer',
    album,
    albumArtist: null,
    genre: 'Demo',
    year: 2026,
    trackNumber: index + 1,
    discNumber: 1,
    duration,
    fileSize: duration * 40_000,
    format: fileFormatName(fileName.split('.').pop()!),
    bitrate: 320,
    sampleRate: 44100,
    isFavorite: false,
    rating: 0,
    playCount: 0,
    skipCount: 0,
    lastPlayedAt: null,
    createdAt: timestamp,
    updatedAt: timestamp,
    replayGain: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null },
    sortTags: { title: null, artist: null, album: null, albumArtist: null },
    details: {
      composer: null,
      grouping: null,
      comment: null,
      bpm: null,
      bitDepth: null,
      channels: null,
      analyzedBpm: null,
      analyzedKey: null
    },
    isMissing: false,
    cue: null,
    compilation: false
  };
}

/**
 * 取り込む対象を、ファイルとフォルダに分ける（ドロップ・ファイルを選ぶインポート）
 *
 * 実装は、パスがフォルダかを調べる。モックは、拡張子のない名前をフォルダとする。音楽ファイルでも
 * フォルダでもないものは読み飛ばす。
 */
export function importTargetsIn(folder: string, names: string[]): MockImportTargets {
  return {
    files: names.filter(isAudioFileName).map((fileName) => ({ folder, fileName })),
    folders: names
      .filter((name) => !name.includes('.'))
      .map((name) => `${folderPrefix(folder)}${name}`)
  };
}

/** 取り込む曲をコピーする音楽フォルダ（設定がオフか、音楽フォルダが未設定ならnull） */
export const copyDestination = (s: MockState) =>
  s.settings.copyToMusicFolder
    ? (s.libraryFolders.find((folder) => folder.isMusicFolder) ?? null)
    : null;

/** 曲が、すでにライブラリにあるか（登録済みか、ライブラリフォルダの中のファイル） */
const isInLibrary = (s: MockState, filePath: string) =>
  s.tracks.some((track) => track.filePath === filePath) ||
  s.libraryFolders.some((folder) => isSameOrWithin(filePath, folder.path));

/** フォルダの中の曲（`IMPORT_FILE_COUNT`曲あることにする） */
const folderSources = (targets: MockImportTargets) =>
  targets.folders.flatMap((folder) =>
    mockFileNames(IMPORT_FILE_COUNT).map((fileName) => ({ folder, fileName }))
  );

const isRemovedSource = (s: MockState, source: { folder: string; fileName: string }) =>
  isRemovedPath(s, `${folderPrefix(source.folder)}${source.fileName}`);

/**
 * 取り込む曲（ファイルと、フォルダの中の曲）。フォルダの中の、ライブラリから削除した曲は除く
 * （Rustの`ScannedImportFolder`と同じ）
 */
const importSources = (s: MockState, targets: MockImportTargets) => [
  ...targets.files,
  ...folderSources(targets).filter((source) => !isRemovedSource(s, source))
];

/**
 * 取り込みを始める（Rustの`start_import`）
 *
 * 取り込む曲を音楽フォルダへコピーする設定で、ライブラリフォルダの外のフォルダがあれば、取り込まずに
 * 預かる（コピーする曲がなければ、選ばせずに参照する）。
 */
function startImport(
  s: MockState,
  targets: MockImportTargets,
  duplicateAction: DuplicateAction
): Promise<ImportOutcome> {
  return cancellableImport(s, () => startCancellableImport(s, targets, duplicateAction));
}

async function startCancellableImport(
  s: MockState,
  targets: MockImportTargets,
  duplicateAction: DuplicateAction
): Promise<ImportOutcome> {
  if (targets.files.length === 0 && targets.folders.length === 0) {
    fail('VALIDATION', 'インポートできる音楽ファイルがありません');
  }
  const musicFolder = copyDestination(s);
  if (
    musicFolder &&
    targets.folders.some(
      (folder) => !s.libraryFolders.some((library) => isSameOrWithin(folder, library.path))
    )
  ) {
    const pending = pendingSummary(s, targets, musicFolder);
    if (pending.copyCount === 0)
      return (await runImport(s, targets, duplicateAction, null)).outcome;
    // 実装と同じく、預かっている取り込みがあれば置き換えない
    if (s.pendingImport) {
      fail(
        'VALIDATION',
        '取り込み方（参照かコピーか）を選んでいるフォルダがあります。先に選ぶか、やめてから取り込んでください'
      );
    }
    s.pendingImport = targets;
    return { kind: 'chooseFolderMode', pending };
  }
  return (await runImport(s, targets, duplicateAction, musicFolder)).outcome;
}

/** 預かるフォルダの、画面に出す内容（Rustの`summarize_pending`） */
function pendingSummary(
  s: MockState,
  targets: MockImportTargets,
  musicFolder: MockLibraryFolder
): PendingFolderImport {
  const sources = importSources(s, targets).map(({ folder, fileName }, index) =>
    mockTrack(folder, fileName, index)
  );
  const copied = sources.filter((track) => !isInLibrary(s, track.filePath));
  const bytes = (list: Track[]) => list.reduce((sum, track) => sum + track.fileSize, 0);
  return {
    folders: targets.folders,
    trackCount: sources.length,
    totalBytes: bytes(sources),
    copyCount: copied.length,
    copyBytes: bytes(copied),
    musicFolder: musicFolder.path,
    musicFolderExists: musicFolder.exists,
    freeBytes: musicFolder.exists ? s.musicFolderFreeBytes : null,
    referenceBlockedBy: referenceBlocker(s, targets)
  };
}

/**
 * 取り込む対象を、その場から読む形（参照）では取り込めない場合の、重なる転送先デバイスの名前
 * （Rustの`reference_blocker`。デバイスのフォルダと重なるフォルダと、デバイスのフォルダの中のファイル）
 */
function referenceBlocker(s: MockState, targets: MockImportTargets): string | null {
  const device =
    targets.folders
      .map((folder) => overlappingDevice(s, folder))
      .find((found) => found !== undefined) ??
    targets.files
      .map((file) => s.syncDevices.find((d) => isSameOrWithin(file.folder, d.path)))
      .find((found) => found !== undefined);
  return device?.name ?? null;
}

/**
 * 取り込み、ライブラリの変更を知らせる（Rustの`import_and_notify`）
 * @param musicFolder - コピーする音楽フォルダ（nullなら、参照して取り込み、フォルダを記録する）
 * @returns 結果と、音楽フォルダへコピーした曲（とコピー済みだった曲）の、元のパス → 登録したパス
 */
export async function runImport(
  s: MockState,
  targets: MockImportTargets,
  duplicateAction: DuplicateAction,
  musicFolder: MockLibraryFolder | null
): Promise<{ outcome: ImportOutcome; placed: Map<string, string> }> {
  const placed = new Map<string, string>();
  let result = emptyImportResult();
  if (musicFolder === null) {
    // 実装と同じく、転送先デバイスと重なる場所は、参照では取り込まない
    const blocker = referenceBlocker(s, targets);
    if (blocker !== null) {
      fail(
        'VALIDATION',
        `転送先デバイス「${blocker}」のフォルダと重なる場所の曲は、その場から読む形では取り込めません（同期が、曲のファイルを消したり動かしたりするため）。音楽フォルダへコピーして取り込んでください`
      );
    }
    for (const folder of new Set(targets.files.map((file) => file.folder))) {
      const fileNames = targets.files
        .filter((file) => file.folder === folder)
        .map((file) => file.fileName);
      mergeImportResult(result, await importAudioFiles(s, folder, fileNames, duplicateAction));
    }
    for (const folder of targets.folders) {
      // 中止した後のフォルダは、取り込まない
      if (result.cancelled) break;
      const imported = await importAudioFiles(
        s,
        folder,
        mockFileNames(IMPORT_FILE_COUNT),
        duplicateAction,
        true
      );
      mergeImportResult(result, imported);
      // Rustと同じく、フォルダをライブラリフォルダとして記録する（中止したフォルダは、記録しない）
      if (!imported.cancelled) registerLibraryFolder(s, folder);
    }
  } else {
    if (!musicFolder.exists) {
      return { outcome: { kind: 'musicFolderMissing', path: musicFolder.path }, placed };
    }
    const copied = await copyIntoMusicFolder(
      s,
      importSources(s, targets),
      duplicateAction,
      musicFolder,
      placed
    );
    if (copied.kind !== 'imported') return { outcome: copied, placed };
    result = copied.result;
    result.removedSkippedCount = folderSources(targets).filter((source) =>
      isRemovedSource(s, source)
    ).length;
  }
  s.options.emit('libraryChanged', null);
  return { outcome: { kind: 'imported', result }, placed };
}

function mergeImportResult(result: ImportResult, other: ImportResult): void {
  result.importedCount += other.importedCount;
  result.skippedCount += other.skippedCount;
  result.relinkedCount += other.relinkedCount;
  result.errorCount += other.errorCount;
  result.errors.push(...other.errors);
  result.copiedCount += other.copiedCount;
  result.notCopied.push(...other.notCopied);
  result.removedSkippedCount += other.removedSkippedCount;
  result.cancelled ||= other.cancelled;
}

/**
 * 取り込む曲を、音楽フォルダへコピーしてから登録する（Rustの`import_with_copy`）
 *
 * ライブラリにある曲は参照し、コピー先に同じ名前の曲（ファイル）がある曲・同じコピー先になる曲は、
 * 取り込まずに知らせる。同じファイルを前にコピーしていれば、コピー済みの曲として扱う。空き容量が
 * 足りなければ、何も取り込まない。
 */
async function copyIntoMusicFolder(
  s: MockState,
  sources: { folder: string; fileName: string }[],
  duplicateAction: DuplicateAction,
  musicFolder: MockLibraryFolder,
  placed: Map<string, string>
): Promise<ImportOutcome> {
  const result = emptyImportResult();
  const template = parseOrganizeTemplate(s.settings.musicFolderTemplate);
  const key = (path: string) => path.normalize('NFC').toLowerCase();
  const referenced: { folder: string; fileName: string }[] = [];
  const candidates: { track: Track; target: string }[] = [];
  const toCopy = sources.filter(({ folder, fileName }) => {
    if (!isInLibrary(s, `${folderPrefix(folder)}${fileName}`)) return true;
    referenced.push({ folder, fileName });
    return false;
  });
  for (const [index, { folder, fileName }] of toCopy.entries()) {
    // コピーの前に中止した場合は、何もコピーしない
    if (isImportCancelled(s)) {
      result.cancelled = true;
      return { kind: 'imported', result };
    }
    s.options.emit('importProgress', {
      phase: 'reading',
      current: index + 1,
      total: toCopy.length,
      currentFile: fileName
    });
    await s.sleep(IMPORT_STEP_MS / 3);
    const track = mockTrack(folder, fileName, index);
    candidates.push({
      track,
      target: `${folderPrefix(musicFolder.path)}${organizedRelativePath(template, track)}`
    });
  }

  const users = new Map<string, number>();
  for (const { target } of candidates) users.set(key(target), (users.get(key(target)) ?? 0) + 1);
  const copies: typeof candidates = [];
  for (const candidate of candidates) {
    const notCopied = (reason: NotCopied['reason']): NotCopied => ({
      source: candidate.track.filePath,
      target: candidate.target.slice(folderPrefix(musicFolder.path).length),
      reason
    });
    if ((users.get(key(candidate.target)) ?? 0) > 1) {
      result.notCopied.push(notCopied('sameTarget'));
    } else if (
      s.tracks.some((track) => track.isMissing && key(track.filePath) === key(candidate.target))
    ) {
      // ファイルはないが、ライブラリの見つからない曲の場所（実装と同じく、コピー先にしない）
      result.notCopied.push(notCopied('targetRegistered'));
    } else if (s.tracks.some((track) => key(track.filePath) === key(candidate.target))) {
      if (s.copiedFrom.get(candidate.target) === candidate.track.filePath) {
        // 同じファイルを前にコピーした: コピー先の曲を参照する
        const slash = candidate.target.lastIndexOf('/');
        referenced.push({
          folder: candidate.target.slice(0, slash),
          fileName: candidate.target.slice(slash + 1)
        });
        placed.set(candidate.track.filePath, candidate.target);
      } else {
        result.notCopied.push(notCopied('targetExists'));
      }
    } else {
      copies.push(candidate);
    }
  }

  const requiredBytes = copies.reduce((sum, { track }) => sum + track.fileSize, 0);
  if (requiredBytes > 0 && requiredBytes + COPY_SPACE_MARGIN_BYTES > s.musicFolderFreeBytes) {
    return { kind: 'notEnoughSpace', requiredBytes, freeBytes: s.musicFolderFreeBytes };
  }

  for (const folder of new Set(referenced.map((source) => source.folder))) {
    const fileNames = referenced
      .filter((source) => source.folder === folder)
      .map((source) => source.fileName);
    mergeImportResult(result, await importAudioFiles(s, folder, fileNames, duplicateAction));
  }
  for (const [index, { track, target }] of copies.entries()) {
    // 中止を頼まれたら、次の曲はコピーしない（コピーした曲は残る）
    if (isImportCancelled(s)) {
      result.cancelled = true;
      break;
    }
    s.options.emit('importProgress', {
      phase: 'copying',
      current: index + 1,
      total: copies.length,
      currentFile: track.fileName
    });
    await s.sleep(IMPORT_STEP_MS);
    s.tracks.push({
      ...track,
      filePath: target,
      fileName: target.slice(target.lastIndexOf('/') + 1)
    });
    s.copiedFrom.set(target, track.filePath);
    placed.set(track.filePath, target);
    s.musicFolderFreeBytes -= track.fileSize;
    result.importedCount++;
    result.copiedCount++;
  }
  return { kind: 'imported', result };
}

/**
 * 預かっているフォルダを、選んだ方法で取り込む（Rustの`import_pending_folders`）
 *
 * 音楽フォルダへコピーできなかった場合は、預かったままにする。
 */
async function importPendingFolders(
  s: MockState,
  mode: FolderImportMode,
  duplicateAction: DuplicateAction
): Promise<ImportOutcome> {
  const targets = s.pendingImport;
  if (!targets) fail('NOT_FOUND', '取り込むフォルダがありません');
  s.pendingImport = null;
  let musicFolder: MockLibraryFolder | null = null;
  if (mode === 'copy') {
    musicFolder = s.libraryFolders.find((folder) => folder.isMusicFolder) ?? null;
    if (!musicFolder) fail('NOT_FOUND', '音楽フォルダが設定されていません');
  }
  const { outcome } = await cancellableImport(s, () =>
    runImport(s, targets, duplicateAction, musicFolder)
  );
  // 預かり直す（その間に新しく預かったものは置き換えない）
  if (outcome.kind !== 'imported') s.pendingImport ??= targets;
  return outcome;
}

/** `commands/import.rs`のコマンド */
export function importHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'importFolder'
  | 'importFiles'
  | 'importDroppedFiles'
  | 'importPendingFolders'
  | 'cancelPendingImport'
  | 'cancelImport'
  | 'takeOpenedFiles'
> {
  return {
    importFolder: (duplicateAction) => importFolder(s, duplicateAction),
    importFiles: (duplicateAction) =>
      s.fileImportMode === 'cancel'
        ? null
        : startImport(s, importTargetsIn(PICKED_FILES_FOLDER, PICKED_FILE_NAMES), duplicateAction),
    // 実装は、OSのドラッグ用のペーストボードからパスを読む。モックは、名前のファイル（拡張子のない
    // 名前はフォルダ）があることにする
    importDroppedFiles: (names) =>
      startImport(s, importTargetsIn(DROPPED_FILES_FOLDER, names), 'Skip'),
    importPendingFolders: (mode, duplicateAction) => importPendingFolders(s, mode, duplicateAction),
    cancelPendingImport: () => {
      s.pendingImport = null;
      return null;
    },
    // 実行中の取り込みを、次の曲の前で止めさせる（実行中でなければ、何も起きない）
    cancelImport: () => {
      s.importCancel.requested = true;
      return null;
    },
    takeOpenedFiles: () => {
      const taken = s.openedFiles;
      s.openedFiles = { tracks: [], errors: [] };
      return taken;
    }
  };
}
