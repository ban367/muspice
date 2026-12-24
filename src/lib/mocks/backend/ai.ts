/**
 * ブラウザモック用のバックエンド: 曲の解析とAIシャッフル
 *
 * Rustの`commands/ai.rs`のコマンドと、その中で使う関数。
 */
import type { MusicAnalysisStatus, Track } from '#lib/types/models.js';
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 曲の解析（テンポ・キー）で、1曲の解析にかける時間（ms） */
const MUSIC_ANALYSIS_STEP_MS = 400;

/** 曲の解析で、AVFoundationが読めない（解析できない）ことにする形式（Rustでは、開けずに記録する） */
const MUSIC_ANALYSIS_UNSUPPORTED_FORMATS = ['ogg', 'opus', 'wv', 'ape'];

/** AIシャッフルの候補にする、選び方に合う上位の曲の数（Rustの`ai_shuffle::CANDIDATE_LIMIT`） */
const AI_SHUFFLE_CANDIDATE_LIMIT = 20;

/** 曲の解析の状態（Rustの`music_analysis::status`） */
function musicAnalysisStatus(s: MockState): MusicAnalysisStatus {
  const present = s.tracks.filter((track) => !track.isMissing);
  const results = present.map((track) => s.musicFeatures.get(track.id));
  return {
    available: true,
    running: s.musicAnalysis.running,
    total: present.length,
    analyzed: results.filter((result) => result).length,
    failed: results.filter((result) => result === null).length
  };
}

/**
 * 曲の解析を、バックグラウンドで進める（Rustの`music_analysis::analyze_pending`。実ファイルはないため、
 * テンポとキーは曲の長さから決まる値にする）
 *
 * 解析の途中に外した曲は飛ばし、一覧を終えたら、解析の途中に読み込んだ曲を拾い直して続ける。
 */
async function runMusicAnalysis(s: MockState): Promise<void> {
  const pendingTracks = () =>
    s.tracks
      .filter((track) => !track.isMissing && !s.musicFeatures.has(track.id))
      .sort((a, b) => b.playCount - a.playCount);
  try {
    for (let pending = pendingTracks(); pending.length > 0; pending = pendingTracks()) {
      for (const track of pending) {
        if (s.musicAnalysis.cancelled) return;
        await s.sleep(MUSIC_ANALYSIS_STEP_MS);
        if (!s.tracks.includes(track) || track.isMissing) continue;
        const duration = track.duration ?? 0;
        s.musicFeatures.set(
          track.id,
          MUSIC_ANALYSIS_UNSUPPORTED_FORMATS.includes(track.format.toLowerCase())
            ? null
            : { bpm: 80 + (duration % 80), key: duration % 24 }
        );
        s.options.emit('musicAnalysisProgress', musicAnalysisStatus(s));
      }
    }
  } finally {
    s.musicAnalysis.running = false;
    s.options.emit('musicAnalysisProgress', musicAnalysisStatus(s));
  }
}

/**
 * AIシャッフルで、今の曲の次に足す曲を選ぶ（Rustの`ai_shuffle::pick`を簡単にしたもの。選び方は
 * 設定の`aiShuffleMode`。テンポとキーは、曲の解析の結果があれば使う）
 */
function pickAiShuffleTrack(
  s: MockState,
  currentTrackId: string,
  excludedTrackIds: string[]
): Track | null {
  validateTrackId(currentTrackId);
  excludedTrackIds.forEach(validateTrackId);
  const current = s.tracks.find((track) => track.id === currentTrackId);
  const choose = (excluded: Set<string>): Track | null => {
    const pool = s.tracks
      .filter((track) => !track.isMissing && track.id !== currentTrackId && !excluded.has(track.id))
      .sort(() => Math.random() - 0.5);
    if (pool.length === 0) return null;
    const scoreOf = (track: Track): number => {
      switch (s.settings.aiShuffleMode) {
        case 'frequentlyPlayed':
          return track.playCount;
        case 'rarelyPlayed':
          return -track.playCount;
        case 'similar': {
          if (!current) return 0;
          const a = s.musicFeatures.get(current.id);
          const b = s.musicFeatures.get(track.id);
          let score = 0;
          if (a && b && Math.abs(a.bpm - b.bpm) / a.bpm < 0.1) score += 2;
          if (a && b && a.key === b.key) score += 1.5;
          if (current.genre && current.genre === track.genre) score += 1.5;
          if (current.artist && current.artist === track.artist) score += 1;
          if (current.year && track.year && Math.abs(current.year - track.year) <= 5) score += 0.5;
          return score;
        }
      }
    };
    const ranked = pool
      .map((track) => ({ track, score: scoreOf(track) }))
      .filter(({ score }) => s.settings.aiShuffleMode === 'rarelyPlayed' || score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, AI_SHUFFLE_CANDIDATE_LIMIT)
      .map(({ track }) => track);
    const choices = ranked.length > 0 ? ranked : pool;
    return choices[Math.floor(Math.random() * choices.length)];
  };
  return choose(new Set(excludedTrackIds)) ?? choose(new Set());
}

/** `commands/ai.rs`のコマンド */
export function aiHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getMusicAnalysisStatus'
  | 'startMusicAnalysis'
  | 'stopMusicAnalysis'
  | 'deleteMusicAnalysis'
  | 'pickAiShuffleTrack'
> {
  return {
    getMusicAnalysisStatus: () => musicAnalysisStatus(s),
    startMusicAnalysis: () => {
      if (s.musicAnalysis.running) return null;
      Object.assign(s.musicAnalysis, { running: true, cancelled: false });
      s.options.emit('musicAnalysisProgress', musicAnalysisStatus(s));
      void runMusicAnalysis(s);
      return null;
    },
    stopMusicAnalysis: () => {
      if (s.musicAnalysis.running) s.musicAnalysis.cancelled = true;
      return null;
    },
    deleteMusicAnalysis: () => {
      if (s.musicAnalysis.running) {
        fail('BUSY', '曲の解析を実行中です。中止してから削除してください');
      }
      s.musicFeatures.clear();
      return musicAnalysisStatus(s);
    },
    pickAiShuffleTrack: (currentTrackId, excludedTrackIds) =>
      pickAiShuffleTrack(s, currentTrackId, excludedTrackIds)
  };
}
