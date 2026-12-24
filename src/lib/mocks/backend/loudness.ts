/**
 * ブラウザモック用のバックエンド: 音量の解析
 *
 * Rustの`commands/loudness.rs`のコマンドと、その中で使う関数。
 */
import type { LoudnessScanResult, Track } from '#lib/types/models.js';
import { groupArtist } from '#lib/utils/albumKey.js';
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 音量の解析で、1曲を読むのにかかることにする時間（進捗と中断を目視できるようにする） */
const LOUDNESS_SCAN_STEP_MS = 250;

/** 音量の解析で、曲をまとめるアルバムのキー（Rustの`loudness_scan::album_key`。アルバムのない曲はnull） */
const loudnessAlbumKey = (track: Track) =>
  track.album ? `${track.album}\n${groupArtist(track) ?? ''}` : null;

/**
 * 音量を解析して、ゲインとピークを曲に記録する（Rustの`loudness_scan`の、まとまりごとの解析）
 *
 * 実ファイルはないため、ゲインは曲の長さから決まる値にする（同じ曲は、何度解析しても同じ値）。
 * アルバムのゲインは、アルバムの曲のゲインの平均にする。
 */
async function startLoudnessScan(
  s: MockState,
  trackIds: string[] | null
): Promise<LoudnessScanResult> {
  if (trackIds !== null) {
    if (trackIds.length === 0) fail('VALIDATION', '解析する曲が指定されていません');
    trackIds.forEach(validateTrackId);
  }
  if (s.loudnessScan.running) fail('BUSY', '音量の解析を実行中です');

  const selected = trackIds === null ? null : new Set(trackIds);
  const isTarget = (track: Track) =>
    selected === null ? track.replayGain.trackGain === null : selected.has(track.id);
  // まとまり（アルバムか、アルバムのない1曲）に分け、解析の要るまとまりだけを残す
  const groups: Record<string, Track[]> = Object.create(null);
  for (const track of s.tracks.filter((t) => !t.isMissing)) {
    (groups[loudnessAlbumKey(track) ?? `\n${track.id}`] ??= []).push(track);
  }
  const units = Object.values(groups).filter(
    (unit) =>
      unit.some(isTarget) ||
      (selected === null &&
        loudnessAlbumKey(unit[0]) !== null &&
        unit.some((track) => track.replayGain.albumGain === null))
  );

  const result: LoudnessScanResult = {
    writtenCount: 0,
    unchangedCount: 0,
    errorCount: 0,
    errors: [],
    cancelled: false
  };
  Object.assign(s.loudnessScan, {
    running: true,
    cancelled: false,
    current: 0,
    total: units.reduce((sum, unit) => sum + unit.length, 0)
  });
  const gainOf = (track: Track) => -(((track.duration ?? 0) % 90) / 10) - 3;
  try {
    for (const unit of units) {
      // 1. まとまりの全曲を読む（中断したら、このまとまりには何も書かない）
      for (const track of unit) {
        if (s.loudnessScan.cancelled) break;
        await s.sleep(LOUDNESS_SCAN_STEP_MS);
        s.loudnessScan.current++;
        s.options.emit('loudnessScanProgress', {
          current: s.loudnessScan.current,
          total: s.loudnessScan.total,
          currentFile: track.fileName
        });
      }
      if (s.loudnessScan.cancelled) break;

      // 2. 値を決めて書く
      const isAlbum = loudnessAlbumKey(unit[0]) !== null;
      const albumGain =
        Math.round((unit.reduce((sum, track) => sum + gainOf(track), 0) / unit.length) * 100) / 100;
      for (const track of unit) {
        const next = { ...track.replayGain };
        if (isTarget(track)) Object.assign(next, { trackGain: gainOf(track), trackPeak: 0.95 });
        if (isAlbum) Object.assign(next, { albumGain, albumPeak: 0.95 });
        if (JSON.stringify(next) === JSON.stringify(track.replayGain)) {
          result.unchangedCount++;
        } else {
          track.replayGain = next;
          result.writtenCount++;
        }
      }
    }
    result.cancelled = s.loudnessScan.cancelled;
  } finally {
    s.loudnessScan.running = false;
  }
  if (result.writtenCount > 0) s.options.emit('libraryChanged', null);
  s.options.emit('loudnessScanFinished', result);
  return result;
}

/** `commands/loudness.rs`のコマンド */
export function loudnessHandlers(
  s: MockState
): Pick<MockCommandHandlers, 'getLoudnessScanStatus' | 'startLoudnessScan' | 'cancelLoudnessScan'> {
  return {
    getLoudnessScanStatus: () => ({
      running: s.loudnessScan.running,
      current: s.loudnessScan.running ? s.loudnessScan.current : 0,
      total: s.loudnessScan.running ? s.loudnessScan.total : 0,
      pendingCount: s.tracks.filter(
        (track) =>
          !track.isMissing &&
          (track.replayGain.trackGain === null ||
            (loudnessAlbumKey(track) !== null && track.replayGain.albumGain === null))
      ).length
    }),
    startLoudnessScan: (trackIds) => startLoudnessScan(s, trackIds),
    cancelLoudnessScan: () => {
      if (s.loudnessScan.running) s.loudnessScan.cancelled = true;
      return null;
    }
  };
}
