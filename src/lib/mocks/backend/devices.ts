/**
 * ブラウザモック用のバックエンド: 転送先デバイス
 *
 * Rustの`commands/devices.rs`のコマンドと、その中で使う関数（`device.rs`にも対応する）。
 * 実ファイルは存在しないため、デバイス上の曲は「コピー済みのトラックIDの集合」で表す
 * （配置の決定・リネーム・プレイリストのファイルの書き出しは再現しない）。
 */
import {
  AAC_BITRATES_KBPS,
  DEFAULT_DEVICE_TEMPLATE,
  DEVICE_MUSIC_DIR,
  TRANSLATABLE_ERRORS
} from '#lib/bindings.js';
import type { DeviceSyncPlan, DeviceSyncResult, SyncDevice, Track } from '#lib/types/models.js';
import { organizedRelativePath, parseOrganizeTemplate } from '../fileOrganize';
import { playlistTracks, validatePlaylistId } from './playlists.js';
import { fail, isSameOrWithin, normalizeFolderPath, now, orderBy, UUID_PATTERN } from './shared.js';
import { smartPlaylistTracks } from './smartPlaylists.js';
import type { MockState, MockSyncDevice } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** デバイスへの同期の1曲あたりの処理時間（進捗表示の確認用） */
const SYNC_STEP_MS = 300;

/** 空き容量の判定で残しておく容量（Rustの`SPACE_MARGIN_BYTES`と同じ） */
const SYNC_SPACE_MARGIN_BYTES = 1024 * 1024;

export const GIB = 1024 ** 3;

/**
 * 曲のデバイス上の配置（Rustの`device_sync::track_relative_path`。必ず`Music`フォルダの中に置き、
 * その中を書式で決める。書式はファイルの整理と同じ書き方で、拡張子は小文字にする。ADR-135）
 */
export function devicePathOf(track: Track, template: string, transcode = false): string {
  const extension = transcode ? '.m4a' : /\.[A-Za-z0-9]+$/.exec(track.filePath)?.[0].toLowerCase();
  return `${DEVICE_MUSIC_DIR}/${organizedRelativePath(parseOrganizeTemplate(template), track, extension)}`;
}

/**
 * 転送先のフォルダから、デバイス名を決める（決められなければnull。Rustの`suggest_device_name`と同じ）
 *
 * 取り外せるドライブ（`/Volumes/名前`・`/media/ユーザー/名前`・`/run/media/ユーザー/名前`）の
 * 中ならドライブの名前、それ以外はフォルダの名前にする。
 */
function suggestDeviceName(folderPath: string): string | null {
  // Windowsのドライブ（`E:`）は、名前にしない
  const segments = folderPath.split(/[\\/]/).filter((s) => s && !/^[a-zA-Z]:$/.test(s));
  let name = segments.at(-1);
  if (segments[0] === 'Volumes' && segments.length >= 2) name = segments[1];
  else if (segments[0] === 'media' && segments.length >= 3) name = segments[2];
  else if (segments[0] === 'run' && segments[1] === 'media' && segments.length >= 4) {
    name = segments[3];
  }
  const cleaned = [...(name ?? '').replace(/\p{Cc}/gu, '')].slice(0, 100).join('').trim();
  return cleaned || null;
}

/** フォルダと重なる転送先デバイス（Rustの`find_overlapping_device`） */
export const overlappingDevice = (s: MockState, folder: string) =>
  s.syncDevices.find(
    (device) => isSameOrWithin(folder, device.path) || isSameOrWithin(device.path, folder)
  );

export function findSyncDevice(s: MockState, deviceId: string): MockSyncDevice {
  if (!UUID_PATTERN.test(deviceId)) fail('VALIDATION', '不正なデバイスID形式です');
  const device = s.syncDevices.find((d) => d.id === deviceId);
  if (!device) fail('NOT_FOUND', 'デバイスが見つかりません');
  return device;
}

/** デバイス名をバリデーションし、前後の空白を除いた名前を返す */
function validateDeviceName(name: string): string {
  const trimmed = name.trim();
  if (!trimmed) fail('VALIDATION', 'デバイス名を入力してください');
  if ([...trimmed].length > 100) fail('VALIDATION', 'デバイス名は100文字以内で入力してください');
  if (/\p{Cc}/u.test(trimmed)) fail('VALIDATION', 'デバイス名に使用できない文字が含まれています');
  return trimmed;
}

/** 転送先にするフォルダを検証する（ライブラリフォルダと重なるフォルダは使えない） */
function validateDeviceFolder(s: MockState, folderPath: string): string {
  const path = normalizeFolderPath(folderPath);
  const overlaps = s.libraryFolders.some(
    (folder) => isSameOrWithin(path, folder.path) || isSameOrWithin(folder.path, path)
  );
  if (overlaps) fail('VALIDATION', 'ライブラリフォルダと重なるフォルダは、転送先にできません');
  return path;
}

/** デバイスで選んだプレイリスト（削除済みのプレイリストは含めない） */
const selectedPlaylists = (s: MockState, device: MockSyncDevice) =>
  s.playlists.filter((playlist) => device.playlistIds.includes(playlist.id));

/** デバイスで選んだオートプレイリスト（削除済みのものは含めない） */
const selectedSmartPlaylists = (s: MockState, device: MockSyncDevice) =>
  s.smartPlaylists.filter((playlist) => device.smartPlaylistIds.includes(playlist.id));

/**
 * デバイスに同期するプレイリスト・オートプレイリスト（どちらも`.m3u8`を書き出す）。全曲を同期する
 * デバイスでは、選んだものによらず、すべて（Rustの`source_playlists`。ADR-135）
 */
const devicePlaylists = (s: MockState, device: MockSyncDevice) =>
  device.syncAll ? s.playlists : selectedPlaylists(s, device);

const deviceSmartPlaylists = (s: MockState, device: MockSyncDevice) =>
  device.syncAll ? s.smartPlaylists : selectedSmartPlaylists(s, device);

/** デバイスに同期するプレイリスト・オートプレイリストの数 */
const devicePlaylistCount = (s: MockState, device: MockSyncDevice) =>
  devicePlaylists(s, device).length + deviceSmartPlaylists(s, device).length;

const usedBytes = (device: MockSyncDevice) =>
  device.otherUsedBytes + [...device.copied.values()].reduce((sum, size) => sum + size, 0);

function toSyncDevice(s: MockState, device: MockSyncDevice): SyncDevice {
  return {
    id: device.id,
    name: device.name,
    path: device.path,
    syncAll: device.syncAll,
    playlistIds: selectedPlaylists(s, device).map((playlist) => playlist.id),
    smartPlaylistIds: selectedSmartPlaylists(s, device).map((playlist) => playlist.id),
    removeUnselected: device.removeUnselected,
    pathTemplate: device.pathTemplate,
    copyExtras: device.copyExtras,
    transcode: { ...device.transcode },
    playlistFormat: device.playlistFormat,
    // 取り出せるのは、`/Volumes`の下のドライブにあり、接続されているデバイス（Rustはさらに、macOSだけ）
    ejectable: device.connected && /^\/Volumes\/[^/]+/.test(device.path),
    connected: device.connected,
    freeBytes: device.connected ? device.totalBytes - usedBytes(device) : null,
    totalBytes: device.connected ? device.totalBytes : null,
    createdAt: device.createdAt,
    lastSyncedAt: device.lastSyncedAt
  };
}

/** デバイスに同期する曲（全曲か、選んだプレイリスト・オートプレイリストの曲） */
function tracksToSync(s: MockState, device: MockSyncDevice): Track[] {
  if (device.syncAll) return s.tracks;
  const ids = new Set(
    [
      ...devicePlaylists(s, device).flatMap((playlist) => playlistTracks(s, playlist)),
      ...deviceSmartPlaylists(s, device).flatMap((smartPlaylist) =>
        smartPlaylistTracks(s, smartPlaylist)
      )
    ].map((track) => track.id)
  );
  return s.tracks.filter((track) => ids.has(track.id));
}

/**
 * 転送する時にAACに変換する曲か（Rustの`transcode_for`。可逆の形式は、モックでは形式の名前で決める。ADR-118）
 */
function transcodes(device: MockSyncDevice, track: Track): boolean {
  const lossless = ['FLAC', 'WAV', 'AIFF', 'WV', 'WAVPACK', 'APE'].includes(
    track.format.toUpperCase()
  );
  switch (device.transcode.mode) {
    case 'off':
      return false;
    case 'lossless':
      return lossless;
    case 'aboveBitrate':
      return lossless || (track.bitrate ?? 0) > device.transcode.bitrateKbps;
  }
}

/** デバイス上のサイズ（変換する曲は、ビットレートと長さからの見積もり。Rustの`Transcode::estimated_size`） */
function deviceSizeOf(device: MockSyncDevice, track: Track): number {
  if (!transcodes(device, track) || !track.duration) return track.fileSize;
  return ((device.transcode.bitrateKbps * 1000) / 8) * track.duration + 256 * 1024;
}

/** 同期でコピー・削除する曲を決める */
export function planSync(s: MockState, device: MockSyncDevice) {
  if (!device.connected) {
    fail(
      'NOT_FOUND',
      `デバイスが接続されていません: ${device.path}（接続されているか確認してください）`
    );
  }
  const selected = tracksToSync(s, device);
  const selectedIds = new Set(selected.map((track) => track.id));
  const toCopy = selected.filter((track) => !device.copied.has(track.id));
  const stale = [...device.copied.keys()].filter((id) => !selectedIds.has(id));
  const toDelete = device.removeUnselected ? stale : [];

  const copyBytes = toCopy.reduce((sum, track) => sum + deviceSizeOf(device, track), 0);
  const deleteBytes = toDelete.reduce((sum, id) => sum + (device.copied.get(id) ?? 0), 0);
  const freeBytes = device.totalBytes - usedBytes(device);
  const requiredBytes = Math.max(copyBytes - deleteBytes, 0);
  // 残すコピー済みの曲のうち、書式から求めた場所が記録と違う曲は、名前を変える
  // （大文字と小文字だけの違いは同じとみなす。Rustの`is_same_or_numbered`）
  const keptIds = [...device.copied.keys()].filter((id) => !toDelete.includes(id));
  const toRename = keptIds.filter((id) => {
    const track = s.tracks.find((t) => t.id === id);
    const recorded = device.copiedPaths.get(id);
    return (
      track !== undefined &&
      recorded !== undefined &&
      devicePathOf(track, device.pathTemplate).toLowerCase() !== recorded.toLowerCase()
    );
  });
  const keptCount = keptIds.length;
  const renameCount = toRename.length;
  const summary: DeviceSyncPlan = {
    copyCount: toCopy.length,
    copyBytes,
    deleteCount: toDelete.length,
    deleteBytes,
    renameCount,
    unchangedCount: keptCount - renameCount,
    playlistCount: devicePlaylistCount(s, device),
    transcodeCount: toCopy.filter((track) => transcodes(device, track)).length,
    missingSourceCount: 0,
    // 歌詞ファイル・フォルダの画像はモックにないため、ない（ADR-112）
    extraCopyCount: 0,
    extraCopyBytes: 0,
    extraDeleteCount: 0,
    freeBytes,
    requiredBytes,
    hasEnoughSpace: requiredBytes === 0 || requiredBytes + SYNC_SPACE_MARGIN_BYTES <= freeBytes,
    // 確認の画面の一覧（デバイス上の場所。Rustは先頭の`PLAN_ITEMS_LIMIT`件まで）
    copyPaths: toCopy.map((track) =>
      devicePathOf(track, device.pathTemplate, transcodes(device, track))
    ),
    deletePaths: toDelete.map((id) => device.copiedPaths.get(id) ?? id),
    renames: toRename.map((id) => {
      const track = s.tracks.find((t) => t.id === id);
      return {
        from: device.copiedPaths.get(id) ?? id,
        to: track ? devicePathOf(track, device.pathTemplate) : id
      };
    })
  };
  return { toCopy, toDelete, toRename, summary };
}

/** 同期しているデバイスは、設定・転送先・登録を変えられない（Rustの`ensure_not_syncing`） */
function ensureNotSyncing(s: MockState, deviceId: string): void {
  if (s.syncingDeviceId === deviceId) fail('BUSY', TRANSLATABLE_ERRORS.deviceSyncing);
}

/** デバイスへ同期する（1曲ずつ進捗を送り、中止の要求があれば次の曲の前で止める） */
async function runDeviceSync(s: MockState, deviceId: string): Promise<DeviceSyncResult> {
  const device = findSyncDevice(s, deviceId);
  if (s.isSyncRunning) fail('BUSY', '他のデバイスへの同期が実行中です');
  const { toCopy, toDelete, toRename, summary } = planSync(s, device);
  if (!device.syncAll && devicePlaylistCount(s, device) === 0) {
    fail('VALIDATION', '同期する対象（全曲またはプレイリスト）を選択してください');
  }
  if (!summary.hasEnoughSpace) fail('VALIDATION', 'デバイスの空き容量が足りません');

  s.isSyncRunning = true;
  s.syncingDeviceId = deviceId;
  s.isSyncCancelled = false;
  try {
    for (const id of toDelete) {
      device.copied.delete(id);
      device.copiedPaths.delete(id);
      device.tagEdits.delete(id);
    }
    // 名前の変更（実装の順は、削除 → 名前の変更 → コピー）
    for (const id of toRename) {
      const track = s.tracks.find((t) => t.id === id);
      if (track) device.copiedPaths.set(id, devicePathOf(track, device.pathTemplate));
    }

    let copiedCount = 0;
    let bytesDone = 0;
    const progress = (current: number, currentFile: string, converting: boolean) =>
      s.options.emit('deviceSyncProgress', {
        deviceId,
        current,
        total: toCopy.length,
        bytesDone,
        bytesTotal: summary.copyBytes,
        currentFile,
        converting
      });
    for (const [index, track] of toCopy.entries()) {
      if (s.isSyncCancelled) break;
      const converting = transcodes(device, track);
      progress(index, track.fileName, converting);
      await s.sleep(SYNC_STEP_MS);
      const size = deviceSizeOf(device, track);
      device.copied.set(track.id, size);
      device.copiedPaths.set(track.id, devicePathOf(track, device.pathTemplate, converting));
      bytesDone += size;
      copiedCount++;
    }

    const cancelled = s.isSyncCancelled;
    if (!cancelled) {
      progress(toCopy.length, '', false);
      device.lastSyncedAt = now();
    }
    return {
      copiedCount,
      deletedCount: toDelete.length,
      renamedCount: summary.renameCount,
      extraCopiedCount: 0,
      extraDeletedCount: 0,
      playlistCount: cancelled ? 0 : summary.playlistCount,
      errorCount: 0,
      errors: [],
      cancelled
    };
  } finally {
    s.isSyncRunning = false;
    s.syncingDeviceId = null;
  }
}

/** `commands/devices.rs`のコマンド */
export function devicesHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getSyncDevices'
  | 'registerSyncDevice'
  | 'updateSyncDevice'
  | 'getSyncSelectionSummary'
  | 'ejectSyncDevice'
  | 'relinkSyncDevice'
  | 'removeSyncDevice'
  | 'planDeviceSync'
  | 'runDeviceSync'
  | 'cancelDeviceSync'
> {
  return {
    getSyncDevices: () =>
      [...s.syncDevices]
        .sort(
          orderBy(
            (d) => d.name,
            (d) => d.createdAt
          )
        )
        .map((device) => toSyncDevice(s, device)),
    // 管理ファイルは存在しないため、選んだフォルダは常に新しいデバイスとして登録する
    registerSyncDevice: () => {
      if (s.folderResult === null) return null;
      const path = validateDeviceFolder(s, s.folderResult);
      const device: MockSyncDevice = {
        id: crypto.randomUUID(),
        name: suggestDeviceName(path) ?? (s.settings.language === 'en' ? 'Device' : 'デバイス'),
        path,
        syncAll: false,
        playlistIds: [],
        smartPlaylistIds: [],
        removeUnselected: true,
        pathTemplate: DEFAULT_DEVICE_TEMPLATE,
        copyExtras: true,
        transcode: { mode: 'off', bitrateKbps: 256 },
        playlistFormat: 'm3u8',
        connected: true,
        createdAt: now(),
        lastSyncedAt: null,
        totalBytes: 64 * GIB,
        otherUsedBytes: 0,
        copied: new Map(),
        copiedPaths: new Map(),
        tagEdits: new Map()
      };
      s.syncDevices.push(device);
      return toSyncDevice(s, device);
    },
    updateSyncDevice: (deviceId, config) => {
      const device = findSyncDevice(s, deviceId);
      config.playlistIds.forEach(validatePlaylistId);
      config.smartPlaylistIds.forEach((id) => {
        if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なオートプレイリストID形式です');
      });
      // 配置の書式は、読めることを確かめてから保存する（実装と同じく、前後の空白は除く）
      const pathTemplate = config.pathTemplate.trim();
      parseOrganizeTemplate(pathTemplate);
      const name = validateDeviceName(config.name);
      ensureNotSyncing(s, deviceId);
      device.name = name;
      device.pathTemplate = pathTemplate;
      device.copyExtras = config.copyExtras;
      // 変換のビットレートは選べる値のどれか（Rustの`validate_transcode`）
      if (!AAC_BITRATES_KBPS.some((bitrate) => bitrate === config.transcode.bitrateKbps)) {
        fail('VALIDATION', '変換のビットレートは、128・192・256・320 kbpsのどれかにしてください');
      }
      device.transcode = { ...config.transcode };
      // 知らない形式は、既定の`.m3u8`として扱う（Rustの`PlaylistFormat::from_db`と同じ。型の外の値は送られない）
      device.playlistFormat = config.playlistFormat === 'm3u' ? 'm3u' : 'm3u8';
      device.syncAll = config.syncAll;
      // 実装と同じく、見つからないプレイリストは無視する
      device.playlistIds = config.playlistIds.filter((id) => s.playlists.some((p) => p.id === id));
      device.smartPlaylistIds = config.smartPlaylistIds.filter((id) =>
        s.smartPlaylists.some((p) => p.id === id)
      );
      device.removeUnselected = config.removeUnselected;
      return toSyncDevice(s, device);
    },
    // 同期する内容の曲数と、ライブラリでのサイズ（Rustと同じく、デバイスには触れない）
    getSyncSelectionSummary: (deviceId) => {
      const selected = tracksToSync(s, findSyncDevice(s, deviceId));
      return {
        trackCount: selected.length,
        totalBytes: selected.reduce((sum, track) => sum + track.fileSize, 0)
      };
    },
    // ドライブを取り出した（接続されていない状態にする）
    ejectSyncDevice: (deviceId) => {
      const device = findSyncDevice(s, deviceId);
      if (s.isSyncRunning) fail('BUSY', '同期の実行中は、デバイスを取り出せません');
      if (!/^\/Volumes\/[^/]+/.test(device.path)) {
        fail('VALIDATION', 'このデバイスは、取り出せる場所にありません');
      }
      if (!device.connected) {
        fail('NOT_FOUND', 'デバイスが見つかりません（すでに取り出されている可能性があります）');
      }
      device.connected = false;
      return null;
    },
    // 選んだフォルダにデバイスがあることにして、接続された状態にする
    relinkSyncDevice: (deviceId) => {
      const device = findSyncDevice(s, deviceId);
      ensureNotSyncing(s, deviceId);
      if (s.folderResult === null) return null;
      device.path = validateDeviceFolder(s, s.folderResult);
      device.connected = true;
      return toSyncDevice(s, device);
    },
    removeSyncDevice: (deviceId) => {
      const device = findSyncDevice(s, deviceId);
      ensureNotSyncing(s, deviceId);
      s.syncDevices = s.syncDevices.filter((d) => d !== device);
      return null;
    },
    planDeviceSync: (deviceId) => planSync(s, findSyncDevice(s, deviceId)).summary,
    runDeviceSync: (deviceId) => runDeviceSync(s, deviceId),
    cancelDeviceSync: () => {
      if (s.isSyncRunning) s.isSyncCancelled = true;
      return null;
    }
  };
}
