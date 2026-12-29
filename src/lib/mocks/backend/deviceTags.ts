/**
 * ブラウザモック用のバックエンド: デバイス側で変えられたタグの確認と、ライブラリへの反映
 *
 * Rustの`commands/device_tags.rs`のコマンド（ADR-195）。デバイス上の実ファイルは存在しないため、
 * デバイス側で変えられた値を、デバイスの`tagEdits`に持っておく。
 */
import type {
  DeviceTagDifference,
  DeviceTagImportResult,
  DeviceTagScan,
  Metadata,
  Track
} from '#lib/types/models.js';
import { findSyncDevice, planSync } from './devices.js';
import {
  keepMusicFolderOrganized,
  recordTagWrite,
  replaceMetadata,
  TAG_FIELDS,
  tagsOf,
  validateMetadataInput,
  valueOf
} from './metadata.js';
import { fail, validateTrackId } from './shared.js';
import type { MockState, MockSyncDevice } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** タグを読む・反映する、1曲あたりの処理時間（進捗表示の確認用） */
const TAG_STEP_MS = 150;

/** 項目の値を、画面に出す文字列にする（Rustの`ComparableTags::text`） */
function textOf(tags: Metadata, field: (typeof TAG_FIELDS)[number]): string | null {
  const value = valueOf(tags, field);
  if (value === null || value === false || value === '') return null;
  return value === true ? '1' : String(value);
}

/** デバイス側の、今のタグ（ライブラリの値に、デバイス側で変えられた値を重ねる） */
function deviceTagsOf(s: MockState, device: MockSyncDevice, track: Track): Metadata {
  return { ...tagsOf(s, track), ...device.tagEdits.get(track.id)?.tags };
}

function differenceOf(
  s: MockState,
  device: MockSyncDevice,
  track: Track
): Pick<DeviceTagDifference, 'fields' | 'rating'> {
  const library = tagsOf(s, track);
  const onDevice = deviceTagsOf(s, device, track);
  const rating = device.tagEdits.get(track.id)?.rating ?? track.rating;
  return {
    fields: TAG_FIELDS.map((field) => ({
      field,
      library: textOf(library, field),
      device: textOf(onDevice, field)
    })).filter((difference) => difference.library !== difference.device),
    rating: rating === track.rating ? null : { library: track.rating, device: rating }
  };
}

/**
 * 1曲ずつ進捗を送りながら処理する（中止の要求があれば、次の曲の前で止める）
 *
 * `isImporting`なら、終わるまで、そのデバイスの設定・登録を変えられなくする
 */
async function forEachTrack<T>(
  s: MockState,
  deviceId: string,
  items: readonly T[],
  isImporting: boolean,
  process: (item: T) => void
): Promise<{ cancelled: boolean }> {
  if (s.isSyncRunning) fail('BUSY', '他のデバイスへの同期が実行中です');
  s.isSyncRunning = true;
  s.syncingDeviceId = isImporting ? deviceId : null;
  s.isSyncCancelled = false;
  const progress = (current: number) =>
    s.options.emit('deviceTagProgress', { deviceId, current, total: items.length });
  try {
    for (const [index, item] of items.entries()) {
      progress(index);
      await s.sleep(TAG_STEP_MS);
      if (s.isSyncCancelled) return { cancelled: true };
      process(item);
    }
    progress(items.length);
    return { cancelled: false };
  } finally {
    s.isSyncRunning = false;
    s.syncingDeviceId = null;
  }
}

async function scanDeviceTags(s: MockState, deviceId: string): Promise<DeviceTagScan> {
  const device = findSyncDevice(s, deviceId);
  const { toCopy, toDelete } = planSync(s, device);
  const lostIds = new Set([...toCopy.map((track) => track.id), ...toDelete]);
  const candidates = s.tracks.filter(
    (track) => device.copied.has(track.id) && device.tagEdits.has(track.id) && !track.isMissing
  );
  const differences: DeviceTagDifference[] = [];
  const { cancelled } = await forEachTrack(s, deviceId, candidates, false, (track) => {
    const { fields, rating } = differenceOf(s, device, track);
    if (fields.length === 0 && rating === null) return;
    differences.push({
      trackId: track.id,
      title: track.title,
      artist: track.artist,
      album: track.album,
      devicePath: device.copiedPaths.get(track.id) ?? track.fileName,
      fields,
      rating,
      libraryChanged: device.tagEdits.get(track.id)?.libraryChanged === true,
      lostBySync: lostIds.has(track.id)
    });
  });
  return { differences, unreadableCount: 0, cancelled };
}

async function importDeviceTags(
  s: MockState,
  deviceId: string,
  trackIds: string[]
): Promise<DeviceTagImportResult> {
  if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
  trackIds.forEach(validateTrackId);
  const device = findSyncDevice(s, deviceId);
  planSync(s, device);

  const result: DeviceTagImportResult = {
    importedCount: 0,
    ratingCount: 0,
    failedCount: 0,
    errors: [],
    undoId: null,
    organized: null,
    cancelled: false
  };
  const imported: { track: Track; metadata: Metadata }[] = [];
  const { cancelled } = await forEachTrack(s, deviceId, [...new Set(trackIds)], true, (trackId) => {
    const track = s.tracks.find((t) => t.id === trackId);
    try {
      if (!track || !device.copied.has(trackId)) {
        fail('NOT_FOUND', 'デバイスに、この曲がありません');
      }
      const { fields, rating } = differenceOf(s, device, track);
      if (fields.length === 0 && rating === null) return;
      const metadata = deviceTagsOf(s, device, track);
      // 違う項目だけを確かめる（Rustの`copy_tag_differences`）
      validateMetadataInput(
        Object.fromEntries(fields.map(({ field }) => [field, metadata[field] ?? null]))
      );
      imported.push({ track, metadata });
      if (rating) {
        track.rating = rating.device;
        result.ratingCount++;
      }
      device.tagEdits.delete(trackId);
      result.importedCount++;
    } catch (error) {
      const { message } = error as { message: string };
      result.failedCount++;
      result.errors.push(track ? `${track.filePath}: ${message}` : message);
    }
  });
  const tracks = imported.map(({ track }) => track);
  result.undoId = recordTagWrite(s, 'device', tracks, () => {
    for (const { track, metadata } of imported) replaceMetadata(s, track, metadata);
  });
  result.organized = keepMusicFolderOrganized(
    s,
    tracks.map((track) => track.id)
  );
  return { ...result, cancelled };
}

/** `commands/device_tags.rs`のコマンド */
export function deviceTagsHandlers(
  s: MockState
): Pick<MockCommandHandlers, 'scanDeviceTags' | 'importDeviceTags'> {
  return {
    scanDeviceTags: (deviceId) => scanDeviceTags(s, deviceId),
    importDeviceTags: (deviceId, trackIds) => importDeviceTags(s, deviceId, trackIds)
  };
}
