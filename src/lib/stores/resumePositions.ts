/**
 * 長い曲の、続きから再生する位置（ADR-188）
 *
 * 再生コントローラー（`./playback.svelte.ts`）が、曲の再生の始まり・再生位置の通知・一時停止・曲の
 * 終わりを、ここへ伝える。ここでは、どの曲の位置を覚えるか・いつ保存するか・いつ消すかを決める。
 * 位置は、Rust側のファイル（アプリデータの`resume-positions.json`）に保存する。
 *
 * - 覚えるのは、20分以上の曲と、オーディオブック（`.m4b`）
 * - 再生中は10秒ごと、ほかに一時停止・別の曲への切り替え・停止の時に保存する
 * - 頭から10秒までと、終わりの近く（残り30秒。短い曲では長さの1割）は覚えず、次は頭から再生する
 */
import type { ResumePosition, Track } from '#lib/types/models.js';

/** 位置を覚える曲の長さ（秒） */
const MIN_TRACK_SECONDS = 20 * 60;
/** この位置までは、頭から再生し直す（秒） */
const HEAD_SECONDS = 10;
/** 残りがこれより短ければ、最後まで聴いたとみなす（秒） */
const TAIL_SECONDS = 30;
/** 短い曲（`.m4b`）で、最後まで聴いたとみなす残りの割合 */
const TAIL_RATIO = 0.1;
/** 再生中に、位置を保存する間隔（ms） */
const SAVE_INTERVAL_MS = 10_000;

/** 再生位置を覚える曲か（20分以上の曲と、オーディオブックの`.m4b`） */
export function remembersPosition(track: Track): boolean {
  return (track.duration ?? 0) >= MIN_TRACK_SECONDS || track.format.toUpperCase() === 'M4B';
}

/** 次に、この位置から続けるか（頭の近く・終わりの近くでは、続けずに頭から再生する） */
export function isResumable(position: number, duration: number): boolean {
  if (position < HEAD_SECONDS) return false;
  return duration <= 0 || duration - position > Math.min(TAIL_SECONDS, duration * TAIL_RATIO);
}

/** 続きから再生する位置と、そこまでに聴いた時間（秒） */
export interface ResumePoint {
  position: number;
  listened: number;
}

const FROM_START: ResumePoint = { position: 0, listened: 0 };

export interface ResumeKeeperOptions {
  /** 続きから再生するか（設定） */
  isEnabled: () => boolean;
  /** 再生中の曲を聴いた時間の合計（秒。`./playTracker.ts`が数える） */
  listened: () => number;
  load: () => Promise<ResumePosition[]>;
  save: (position: ResumePosition) => Promise<unknown>;
  clear: (trackId: string) => Promise<unknown>;
}

export interface ResumeKeeper {
  /** 覚えている位置を読み終えると解決する（失敗しても解決する。その場合は、何も覚えていない扱い） */
  readonly loaded: Promise<void>;
  /** 覚えている位置を読み終えたか */
  readonly isLoaded: boolean;
  /** 曲を次に再生する時に、続きから始める位置（覚えていない・設定がオフなら、頭） */
  resumePoint(track: Track): ResumePoint;
  /**
   * 曲を`position`（秒）から再生し始めた
   *
   * 前の曲の位置を保存する。頭から再生し始めた曲は、覚えていた位置を消す。
   */
  begin(track: Track, position: number, duration: number): void;
  /** 再生中の曲の長さ（秒）が分かった（再生エンジンがファイルから読んだ値） */
  setDuration(duration: number): void;
  /** 再生位置（秒）が届いた（前に保存してから間隔が空いていれば、保存する） */
  progress(position: number): void;
  /** 今の位置を保存する（一時停止・再生の失敗の時） */
  flush(): void;
  /** 再生中の曲が、最後まで再生された（覚えていた位置を消す） */
  finish(): void;
  /** 再生をやめた（位置を保存して、再生中の曲を手放す） */
  end(): void;
}

interface Session {
  track: Track;
  duration: number;
  position: number;
  /** 最後に保存した（または、再生を始めた）時刻 */
  savedAt: number;
}

export function createResumeKeeper(options: ResumeKeeperOptions): ResumeKeeper {
  /** 覚えている位置（曲のID → 位置）。Rust側に保存してあるものと同じ */
  let points: Record<string, ResumePoint | undefined> = {};
  let isLoaded = false;
  /** 再生中の曲（位置を覚える曲だけ） */
  let session: Session | null = null;

  const loaded = options
    .load()
    .then((positions) => {
      const saved = positions.map(({ trackId, position, listened }) => [
        trackId,
        { position: position ?? 0, listened: listened ?? 0 }
      ]);
      // 読み終える前に保存した分があれば、そちらが新しい
      points = { ...Object.fromEntries(saved), ...points };
    })
    .catch((error) => console.error('Failed to load resume positions:', error))
    .finally(() => {
      isLoaded = true;
    });

  function forget(trackId: string): void {
    if (!points[trackId]) return;
    points[trackId] = undefined;
    options
      .clear(trackId)
      .catch((error) => console.error('Failed to clear a resume position:', error));
  }

  function store(current: Session): void {
    current.savedAt = Date.now();
    if (!options.isEnabled()) return;
    const trackId = current.track.id;
    if (!isResumable(current.position, current.duration)) {
      forget(trackId);
      return;
    }
    if (points[trackId]?.position === current.position) return;
    const point = { position: current.position, listened: options.listened() };
    points[trackId] = point;
    options
      .save({ trackId, ...point })
      .catch((error) => console.error('Failed to save a resume position:', error));
  }

  return {
    loaded,
    get isLoaded() {
      return isLoaded;
    },
    resumePoint(track) {
      if (!options.isEnabled() || !remembersPosition(track)) return FROM_START;
      const point = points[track.id];
      return point && isResumable(point.position, track.duration ?? 0) ? point : FROM_START;
    },
    begin(track, position, duration) {
      if (session && session.track.id !== track.id) store(session);
      session = null;
      if (!remembersPosition(track)) return;
      session = { track, duration, position, savedAt: Date.now() };
      if (position <= 0 && options.isEnabled()) forget(track.id);
    },
    setDuration(duration) {
      if (session) session.duration = duration;
    },
    progress(position) {
      if (!session) return;
      session.position = position;
      if (Date.now() - session.savedAt >= SAVE_INTERVAL_MS) store(session);
    },
    flush() {
      if (session) store(session);
    },
    finish() {
      const current = session;
      session = null;
      if (current && options.isEnabled()) forget(current.track.id);
    },
    end() {
      if (session) store(session);
      session = null;
    }
  };
}
