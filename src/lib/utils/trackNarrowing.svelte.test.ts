import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import { EMPTY_FILTERS } from './trackFilter.js';
import { TrackNarrowing } from './trackNarrowing.svelte.js';

const ids = (tracks: { id: string }[]) => tracks.map((track) => track.id);

const tracks = [
  makeTrack('love', { rating: 8, isFavorite: true }),
  makeTrack('lovely', { rating: 2 }),
  makeTrack('hate', { rating: 10, filePath: '/elsewhere/hate.mp3' })
];

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('TrackNarrowing', () => {
  it('何も指定していなければ、渡した一覧をそのまま返す', () => {
    const narrowing = new TrackNarrowing(() => null);
    expect(narrowing.isActive).toBe(false);
    expect(narrowing.apply(tracks)).toBe(tracks);
    // まだ取得していない一覧（null）は、nullのまま
    expect(narrowing.apply(null)).toBeNull();
  });

  it('検索は、入力が止まってから絞り込む', () => {
    const narrowing = new TrackNarrowing(() => null);
    narrowing.searchTerm = 'lov';
    narrowing.searchTerm = 'love';
    expect(narrowing.searchTerm).toBe('love');
    expect(narrowing.isActive).toBe(false);
    expect(narrowing.apply(tracks)).toBe(tracks);

    vi.advanceTimersByTime(300);
    expect(narrowing.isActive).toBe(true);
    expect(ids(narrowing.apply(tracks))).toEqual(['love', 'lovely']);
  });

  it('空白だけの検索は、絞り込みにしない', () => {
    const narrowing = new TrackNarrowing(() => null);
    narrowing.searchTerm = '  ';
    vi.advanceTimersByTime(300);
    expect(narrowing.isActive).toBe(false);
  });

  it('検索とフィルタの、両方に合う曲だけにする', () => {
    const narrowing = new TrackNarrowing(() => null);
    narrowing.filters = { ...EMPTY_FILTERS, minRating: 6 };
    expect(narrowing.isActive).toBe(true);
    expect(ids(narrowing.apply(tracks))).toEqual(['love', 'hate']);

    narrowing.searchTerm = 'love';
    vi.advanceTimersByTime(300);
    expect(ids(narrowing.apply(tracks))).toEqual(['love']);
  });

  it('「音楽フォルダの外の曲のみ」は、今の音楽フォルダで見分ける', () => {
    let folder: string | null = null;
    const narrowing = new TrackNarrowing(() => folder);
    narrowing.filters = { ...EMPTY_FILTERS, outsideMusicFolderOnly: true };
    expect(ids(narrowing.apply(tracks))).toEqual(['love', 'lovely', 'hate']);
    folder = '/music';
    expect(ids(narrowing.apply(tracks))).toEqual(['hate']);
  });

  it('検索だけを解除すると、フィルタは残る', () => {
    const narrowing = new TrackNarrowing(() => null);
    narrowing.filters = { ...EMPTY_FILTERS, favoritesOnly: true };
    narrowing.searchTerm = 'hate';
    vi.advanceTimersByTime(300);
    expect(narrowing.apply(tracks)).toEqual([]);

    narrowing.clearSearch();
    expect(narrowing.searchTerm).toBe('');
    expect(ids(narrowing.apply(tracks))).toEqual(['love']);
  });

  it('解除すると、入力が止まるのを待っていた検索も行わない', () => {
    const narrowing = new TrackNarrowing(() => null);
    narrowing.filters = { ...EMPTY_FILTERS, favoritesOnly: true };
    narrowing.searchTerm = 'love';
    narrowing.clear();
    vi.advanceTimersByTime(300);
    expect(narrowing.searchTerm).toBe('');
    expect(narrowing.isActive).toBe(false);
    expect(narrowing.apply(tracks)).toBe(tracks);
  });
});
