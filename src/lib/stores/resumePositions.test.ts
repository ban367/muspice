import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import type { ResumePosition } from '#lib/types/models.js';
import {
  createResumeKeeper,
  isResumable,
  remembersPosition,
  type ResumeKeeper
} from './resumePositions.js';

const mix = makeTrack('mix', { duration: 3600 });
const book = makeTrack('book', { duration: 600, format: 'M4B' });
const song = makeTrack('song', { duration: 200 });

const save = vi.fn(async (_position: ResumePosition) => null);
const clear = vi.fn(async (_trackId: string) => null);
let saved: ResumePosition[];
let enabled: boolean;
let listened: number;

async function createKeeper(): Promise<ResumeKeeper> {
  const keeper = createResumeKeeper({
    isEnabled: () => enabled,
    listened: () => listened,
    load: async () => saved,
    save,
    clear
  });
  await keeper.loaded;
  return keeper;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  saved = [];
  enabled = true;
  listened = 0;
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('位置を覚える曲', () => {
  it('20分以上の曲と、オーディオブック（.m4b）だけを覚える', () => {
    expect(remembersPosition(makeTrack('a', { duration: 1199 }))).toBe(false);
    expect(remembersPosition(makeTrack('b', { duration: 1200 }))).toBe(true);
    expect(remembersPosition(makeTrack('c', { duration: null }))).toBe(false);
    expect(remembersPosition(book)).toBe(true);
  });

  it('頭の近くと終わりの近くからは続けない', () => {
    expect(isResumable(9.9, 3600)).toBe(false);
    expect(isResumable(10, 3600)).toBe(true);
    // 長い曲は残り30秒、短い曲は長さの1割
    expect(isResumable(3569, 3600)).toBe(true);
    expect(isResumable(3570, 3600)).toBe(false);
    expect(isResumable(89, 100)).toBe(true);
    expect(isResumable(90, 100)).toBe(false);
    // 長さが分からない曲
    expect(isResumable(500, 0)).toBe(true);
  });
});

describe('覚えた位置から続ける', () => {
  it('保存してある位置と聴いた時間を返す（覚えていない曲・対象でない曲は頭）', async () => {
    saved = [
      { trackId: 'mix', position: 1000, listened: 900 },
      { trackId: 'song', position: 100, listened: 100 }
    ];
    const keeper = await createKeeper();

    expect(keeper.resumePoint(mix)).toEqual({ position: 1000, listened: 900 });
    expect(keeper.resumePoint(book).position).toBe(0);
    expect(keeper.resumePoint(song).position).toBe(0);
  });

  it('設定がオフの間は頭から再生し、覚えた位置も書き換えない', async () => {
    saved = [{ trackId: 'mix', position: 1000, listened: 900 }];
    enabled = false;
    const keeper = await createKeeper();
    expect(keeper.resumePoint(mix).position).toBe(0);

    keeper.begin(mix, 0, 3600);
    keeper.progress(500);
    keeper.flush();
    keeper.finish();
    expect(save).not.toHaveBeenCalled();
    expect(clear).not.toHaveBeenCalled();

    // オンに戻せば、前に覚えた位置から
    enabled = true;
    expect(keeper.resumePoint(mix).position).toBe(1000);
  });

  it('読み込みに失敗しても、頭から再生でき、その後の位置は覚える', async () => {
    const keeper = createResumeKeeper({
      isEnabled: () => true,
      listened: () => 0,
      load: async () => {
        throw new Error('broken');
      },
      save,
      clear
    });
    expect(keeper.isLoaded).toBe(false);
    await keeper.loaded;
    expect(keeper.isLoaded).toBe(true);
    expect(keeper.resumePoint(mix).position).toBe(0);

    keeper.begin(mix, 0, 3600);
    keeper.progress(60);
    keeper.flush();
    expect(keeper.resumePoint(mix).position).toBe(60);
  });
});

describe('位置の保存', () => {
  it('再生中は10秒ごとに保存する', async () => {
    const keeper = await createKeeper();
    keeper.begin(mix, 0, 3600);
    // 0.25秒ごとの通知を、30秒分
    for (let position = 0.25; position <= 30; position += 0.25) {
      vi.advanceTimersByTime(250);
      listened = position;
      keeper.progress(position);
    }

    expect(save.mock.calls.map(([point]) => point)).toEqual([
      { trackId: 'mix', position: 10, listened: 10 },
      { trackId: 'mix', position: 20, listened: 20 },
      { trackId: 'mix', position: 30, listened: 30 }
    ]);
  });

  it('止めた時・別の曲へ移った時・再生をやめた時にも保存する（同じ位置は1回だけ）', async () => {
    const keeper = await createKeeper();
    keeper.begin(mix, 0, 3600);
    keeper.progress(100);
    keeper.flush();
    keeper.flush();
    expect(save).toHaveBeenCalledTimes(1);

    keeper.progress(105);
    keeper.begin(book, 0, 600);
    expect(save).toHaveBeenLastCalledWith({ trackId: 'mix', position: 105, listened: 0 });

    keeper.progress(50);
    keeper.end();
    expect(save).toHaveBeenLastCalledWith({ trackId: 'book', position: 50, listened: 0 });
    // 手放した後の通知では、何も保存しない
    keeper.progress(80);
    keeper.flush();
    expect(save).toHaveBeenCalledTimes(3);
  });

  it('対象でない曲の位置は保存しない', async () => {
    const keeper = await createKeeper();
    keeper.begin(song, 0, 200);
    keeper.progress(100);
    keeper.flush();
    keeper.end();
    expect(save).not.toHaveBeenCalled();
  });

  it('最後まで聴いた曲・頭へ戻した曲・終わりの近くで止めた曲は、位置を消す', async () => {
    saved = ['mix', 'book'].map((trackId) => ({ trackId, position: 300, listened: 300 }));
    const keeper = await createKeeper();

    keeper.begin(mix, 300, 3600);
    expect(clear).not.toHaveBeenCalled();
    keeper.finish();
    expect(clear).toHaveBeenLastCalledWith('mix');

    keeper.begin(book, 300, 600);
    keeper.progress(580);
    keeper.flush();
    expect(clear).toHaveBeenLastCalledWith('book');
    expect(keeper.resumePoint(book).position).toBe(0);

    keeper.progress(400);
    keeper.flush();
    expect(keeper.resumePoint(book).position).toBe(400);
    keeper.begin(book, 0, 600);
    expect(clear).toHaveBeenCalledTimes(3);
    expect(keeper.resumePoint(book).position).toBe(0);
  });

  it('保存に失敗しても、起動している間は覚えておく', async () => {
    const keeper = await createKeeper();
    save.mockRejectedValueOnce(new Error('disk full'));
    keeper.begin(mix, 0, 3600);
    keeper.progress(100);
    keeper.flush();
    await vi.advanceTimersByTimeAsync(0);

    expect(console.error).toHaveBeenCalled();
    expect(keeper.resumePoint(mix).position).toBe(100);
  });
});
