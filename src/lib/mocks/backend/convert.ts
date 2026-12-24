/**
 * ブラウザモック用のバックエンド: 形式の変換
 *
 * Rustの`commands/convert.rs`のコマンドと、その中で使う関数。
 */
import { AAC_BITRATES_KBPS } from '#lib/bindings.js';
import type {
  ConvertEntry,
  ConvertFormat,
  ConvertOptions,
  ConvertResult,
  Track
} from '#lib/types/models.js';
import { organizedRelativePath, parseOrganizeTemplate } from '../fileOrganize';
import { fileFormatName } from '../fixtures';
import { fail, now, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 形式の変換で、1曲にかかることにする時間（進捗と中断を目視できるようにする） */
const CONVERT_STEP_MS = 300;

/** 変換後のファイルの拡張子と、ビットレート（kbps。AACは、指定した値） */
const CONVERT_OUTPUTS: Record<ConvertFormat, { extension: string; bitrate: number | null }> = {
  aac: { extension: 'm4a', bitrate: null },
  alac: { extension: 'm4a', bitrate: 900 },
  flac: { extension: 'flac', bitrate: 900 },
  wav: { extension: 'wav', bitrate: 1411 },
  aiff: { extension: 'aiff', bitrate: 1411 }
};

/** 可逆の形式の拡張子（`m4a`は、ビットレートから決める） */
const LOSSLESS_EXTENSIONS = ['flac', 'wav', 'aiff', 'aif', 'wv', 'ape'];

/**
 * 選んだ曲（選んだ順）の、変換の計画（Rustの`transcode::plan`）
 * @param exportFolder - 書き出すフォルダ（選ぶ前はnull。その間は、同じ名前のファイルを調べない）
 */
function conversionPlan(
  s: MockState,
  trackIds: string[],
  convertOptions: ConvertOptions,
  exportFolder: string | null
) {
  if (trackIds.length === 0) fail('VALIDATION', '変換する曲が指定されていません');
  trackIds.forEach(validateTrackId);
  const { format, mode } = convertOptions;
  if (
    format === 'aac' &&
    !(AAC_BITRATES_KBPS as readonly number[]).includes(convertOptions.aacBitrateKbps)
  ) {
    fail('VALIDATION', 'AACのビットレートが選べる値ではありません');
  }
  const template = parseOrganizeTemplate(convertOptions.template);
  const extension = `.${CONVERT_OUTPUTS[format].extension}`;
  const key = (path: string) => path.normalize('NFC').toLowerCase();
  // 実装と同じく、可逆かどうかは拡張子で決める（形式の名前ではなく）
  const isLossless = (track: Track) => {
    const sourceExtension = track.fileName.split('.').pop()!.toLowerCase();
    if (LOSSLESS_EXTENSIONS.includes(sourceExtension)) return true;
    return sourceExtension === 'm4a' ? (track.bitrate ?? 0) > 500 : false;
  };

  const entries: ConvertEntry[] = [];
  const candidates: { index: number; track: Track; output: string }[] = [];
  const selected = [...new Set(trackIds)]
    .map((id) => s.tracks.find((track) => track.id === id))
    .filter((track) => track !== undefined);
  for (const track of selected) {
    const entry: ConvertEntry = {
      trackId: track.id,
      sourceName: track.fileName,
      outputPath: null,
      status: 'convert',
      sourceLossless: isLossless(track)
    };
    if (track.isMissing) {
      entry.status = 'missing';
    } else if (mode === 'export') {
      const relative = organizedRelativePath(template, track, extension);
      entry.outputPath = relative;
      candidates.push({
        index: entries.length,
        track,
        output: exportFolder === null ? relative : `${exportFolder}/${relative}`
      });
    } else {
      const output = track.filePath.replace(/\.[^./]+$/, '') + extension;
      entry.outputPath = output.slice(output.lastIndexOf('/') + 1);
      candidates.push({ index: entries.length, track, output });
    }
    entries.push(entry);
  }

  const users: Record<string, number> = Object.create(null);
  for (const { output } of candidates) users[key(output)] = (users[key(output)] ?? 0) + 1;
  const conversions: { track: Track; output: string }[] = [];
  for (const { index, track, output } of candidates) {
    const occupied =
      mode === 'replace'
        ? key(output) !== key(track.filePath) &&
          s.tracks.some((other) => key(other.filePath) === key(output))
        : exportFolder !== null && s.exportedPaths.has(key(output));
    if (users[key(output)] > 1) {
      entries[index].status = 'sameTarget';
    } else if (occupied) {
      entries[index].status = 'targetExists';
    } else {
      conversions.push({ track, output });
    }
  }
  return { entries, conversions };
}

/**
 * 選んだ曲を変換する（Rustの`commands/convert.rs`）
 *
 * 実ファイルはないため、書き出しは場所を覚えるだけにし、置き換えは曲の場所と形式を書き換える。
 */
async function convertTracks(
  s: MockState,
  trackIds: string[],
  convertOptions: ConvertOptions
): Promise<ConvertResult | null> {
  // 入力の誤りは、実行中かどうかを調べる前に知らせる
  conversionPlan(s, trackIds, convertOptions, null);
  if (s.conversionJob.running) fail('BUSY', '形式の変換を実行中です');
  const { format, mode } = convertOptions;
  const exportFolder = mode === 'export' ? s.convertExportFolder : null;
  // 書き出すフォルダを選ぶダイアログで、選ばなかった
  if (mode === 'export' && exportFolder === null) return null;

  const { entries, conversions } = conversionPlan(s, trackIds, convertOptions, exportFolder);
  const result: ConvertResult = {
    convertedCount: 0,
    skippedCount: entries.filter((entry) => entry.status !== 'convert').length,
    failedCount: 0,
    errors: [],
    cancelled: false
  };
  const output = CONVERT_OUTPUTS[format];
  const bitrate = output.bitrate ?? convertOptions.aacBitrateKbps;
  Object.assign(s.conversionJob, { running: true, cancelled: false });
  let libraryChanged = false;
  try {
    for (const conversion of conversions) {
      if (s.conversionJob.cancelled) break;
      await s.sleep(CONVERT_STEP_MS);
      if (s.conversionJob.cancelled) break;
      const { track } = conversion;
      const sourceName = track.fileName;
      const converted = {
        filePath: conversion.output,
        fileName: conversion.output.slice(conversion.output.lastIndexOf('/') + 1),
        format: fileFormatName(output.extension),
        bitrate
      };
      if (mode === 'replace') {
        Object.assign(track, converted, { updatedAt: now() });
        libraryChanged = true;
      } else {
        s.exportedPaths.add(conversion.output.normalize('NFC').toLowerCase());
        if (convertOptions.addToLibrary) {
          s.tracks.push({
            ...structuredClone(track),
            ...converted,
            id: crypto.randomUUID(),
            isFavorite: false,
            playCount: 0,
            skipCount: 0,
            lastPlayedAt: null,
            createdAt: now(),
            updatedAt: now()
          });
          libraryChanged = true;
        }
      }
      result.convertedCount++;
      s.options.emit('convertProgress', {
        current: result.convertedCount,
        total: conversions.length,
        currentFile: sourceName
      });
    }
    result.cancelled = s.conversionJob.cancelled;
  } finally {
    s.conversionJob.running = false;
  }
  if (libraryChanged) s.options.emit('libraryChanged', null);
  return result;
}

/** `commands/convert.rs`のコマンド */
export function convertHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'getConvertFormats' | 'planConversion' | 'convertTracks' | 'cancelConversion'
> {
  return {
    // モックでは、どの環境でも変換できることにする（実際は、macOSだけ）
    getConvertFormats: () => ['aac', 'alac', 'flac', 'wav', 'aiff'],
    planConversion: (trackIds, convertOptions) => ({
      entries: conversionPlan(s, trackIds, convertOptions, null).entries
    }),
    convertTracks: (trackIds, convertOptions) => convertTracks(s, trackIds, convertOptions),
    cancelConversion: () => {
      if (s.conversionJob.running) s.conversionJob.cancelled = true;
      return null;
    }
  };
}
