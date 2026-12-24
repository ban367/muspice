import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { QueryClient } from '@tanstack/svelte-query';
import { makeTrack as makeSharedTrack } from '#lib/testing/factories.js';
import type { Track } from '#lib/types/models.js';
import { commands } from '#lib/bindings.js';
import { AUTO_DJ_BATCH_SIZE } from '#lib/utils/autoDj.js';
import type { QueueEntry } from '#lib/utils/playQueue.js';
import { resolveAutoDjSource, watchAutoDj, type AutoDjSource } from './autoDj.svelte.js';
import { notifications } from './error.svelte.js';
import { playbackAids } from './playbackAids.svelte.js';
import {
  player,
  playNextTrack,
  replaceQueueAndPlay,
  resetPlayer,
  toggleRepeat
} from './player.svelte.js';

vi.mock('#lib/bindings.js', () => ({
  commands: {
    getAllTracks: vi.fn(),
    getPlaylistTracks: vi.fn(),
    getSmartPlaylistTracks: vi.fn()
  }
}));

function makeTrack(id: string): Track {
  return makeSharedTrack(id);
}

const library = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'].map(makeTrack);
const playlist = ['p1', 'p2'].map(makeTrack);
const ids = (queue: readonly QueueEntry[]) => queue.map((entry) => entry.track.id);

/** 非同期の処理（曲の取得）が終わるのを待つ */
const flush = async () => {
  flushSync();
  await new Promise((resolve) => setTimeout(resolve, 0));
  flushSync();
};

/** キャッシュを持たず、毎回取得するクエリクライアント */
const queryClient = {
  fetchQuery: vi.fn(({ queryFn }: { queryFn: () => Promise<Track[]> }) => queryFn())
} as unknown as QueryClient;

let enabled = $state(true);
let source = $state<AutoDjSource | null | undefined>(null);
let stop: () => void;

beforeEach(() => {
  resetPlayer();
  playbackAids.reset();
  player.repeatMode = 'off';
  player.isShuffleEnabled = false;
  enabled = true;
  source = null;
  vi.clearAllMocks();
  notifications.clear();
  vi.mocked(commands.getAllTracks).mockResolvedValue(library);
  vi.mocked(commands.getPlaylistTracks).mockResolvedValue(playlist);
  vi.mocked(commands.getSmartPlaylistTracks).mockResolvedValue(['s1', 's2'].map(makeTrack));
  vi.spyOn(console, 'error').mockImplementation(() => {});
  stop = watchAutoDj({ enabled: () => enabled, source: () => source, queryClient });
});

afterEach(() => {
  stop();
  vi.restoreAllMocks();
});

describe('watchAutoDj', () => {
  it('キューの最後の曲になったら、キューにない曲をライブラリから足す', async () => {
    replaceQueueAndPlay([makeTrack('a'), makeTrack('b')], 0);
    await flush();
    // まだ次の曲がある
    expect(player.playQueue).toHaveLength(2);
    expect(commands.getAllTracks).not.toHaveBeenCalled();

    playNextTrack();
    await flush();

    expect(player.playQueue).toHaveLength(2 + AUTO_DJ_BATCH_SIZE);
    const added = ids(player.playQueue).slice(2);
    expect(new Set(added).size).toBe(AUTO_DJ_BATCH_SIZE);
    expect(added).not.toContain('a');
    expect(added).not.toContain('b');
    // 再生中の曲は変えない
    expect(player.currentTrack?.id).toBe('b');
    expect(player.currentTrackIndex).toBe(1);
  });

  it('1曲だけを再生した場合も、すぐに足す', async () => {
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    expect(player.playQueue).toHaveLength(1 + AUTO_DJ_BATCH_SIZE);
    expect(player.upcomingEntries).toHaveLength(AUTO_DJ_BATCH_SIZE);
  });

  it('足した曲の最後まで進んだら、また足す', async () => {
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();
    for (let index = 0; index < AUTO_DJ_BATCH_SIZE; index++) playNextTrack();
    await flush();

    expect(player.playQueue).toHaveLength(1 + AUTO_DJ_BATCH_SIZE * 2);
    expect(new Set(ids(player.playQueue)).size).toBe(player.playQueue.length);
  });

  it('プレイリストを元にした場合は、プレイリストの曲から足す', async () => {
    source = { kind: 'playlist', id: 'playlist-1' };
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    expect(commands.getPlaylistTracks).toHaveBeenCalledWith('playlist-1');
    expect(commands.getAllTracks).not.toHaveBeenCalled();
    expect(ids(player.playQueue).slice(1).sort()).toEqual(['p1', 'p2']);
  });

  it('曲の元が決まるまで（オートプレイリストの一覧を読み込むまで）は、足さない', async () => {
    source = undefined;
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    expect(player.playQueue).toHaveLength(1);
    expect(commands.getPlaylistTracks).not.toHaveBeenCalled();
    expect(commands.getAllTracks).not.toHaveBeenCalled();

    // 決まったら、その元から足す
    source = { kind: 'smartPlaylist', id: 'smart-1' };
    await flush();
    expect(commands.getSmartPlaylistTracks).toHaveBeenCalledWith('smart-1');
    expect(ids(player.playQueue).slice(1).sort()).toEqual(['s1', 's2']);
  });

  it('取得の途中で曲の元が変わったら、終わった後に新しい元から足し直す', async () => {
    let finishPlaylist: (tracks: Track[]) => void = () => {};
    vi.mocked(commands.getPlaylistTracks).mockReturnValue(
      new Promise((resolve) => (finishPlaylist = resolve))
    );
    source = { kind: 'playlist', id: 'playlist-1' };
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();
    expect(commands.getPlaylistTracks).toHaveBeenCalledWith('playlist-1');

    source = { kind: 'smartPlaylist', id: 'smart-1' };
    await flush();
    // 取得の途中は、新しい元を取得しない
    expect(commands.getSmartPlaylistTracks).not.toHaveBeenCalled();

    finishPlaylist(playlist);
    await flush();
    await flush();
    expect(commands.getSmartPlaylistTracks).toHaveBeenCalledWith('smart-1');
    // 古い元の曲は足さない
    expect(ids(player.playQueue).slice(1).sort()).toEqual(['s1', 's2']);
  });

  it('オートプレイリストを元にした場合は、足す時点で条件に合う曲から足す', async () => {
    source = { kind: 'smartPlaylist', id: 'smart-1' };
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    expect(commands.getSmartPlaylistTracks).toHaveBeenCalledWith('smart-1');
    expect(commands.getPlaylistTracks).not.toHaveBeenCalled();
    expect(ids(player.playQueue).slice(1).sort()).toEqual(['s1', 's2']);
  });

  it('無効・リピート中・「この曲が終わったら停止」の間・再生する曲がない間は、足さない', async () => {
    enabled = false;
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();
    expect(player.playQueue).toHaveLength(1);

    enabled = true;
    toggleRepeat();
    playbackAids.stopAfterCurrent = true;
    await flush();
    expect(player.playQueue).toHaveLength(1);

    // リピートを解除しても、「この曲が終わったら停止」の間は足さない
    player.repeatMode = 'off';
    await flush();
    expect(player.playQueue).toHaveLength(1);

    playbackAids.stopAfterCurrent = false;
    await flush();
    expect(player.playQueue).toHaveLength(1 + AUTO_DJ_BATCH_SIZE);

    resetPlayer();
    await flush();
    expect(player.playQueue).toEqual([]);
  });

  it('有効にした時に最後の曲を再生していたら、その場で足す', async () => {
    enabled = false;
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    enabled = true;
    await flush();

    expect(player.playQueue).toHaveLength(1 + AUTO_DJ_BATCH_SIZE);
  });

  it('取得を待つ間にキューが変わっていたら、足さない', async () => {
    let resolveTracks: (tracks: Track[]) => void = () => {};
    vi.mocked(commands.getAllTracks).mockReturnValue(
      new Promise((resolve) => (resolveTracks = resolve))
    );
    replaceQueueAndPlay([makeTrack('a')], 0);
    flushSync();

    // 取得を待つ間に、別の曲を再生し始めた（最後の曲ではなくなった）
    replaceQueueAndPlay([makeTrack('x'), makeTrack('y')], 0);
    resolveTracks(library);
    await flush();

    expect(ids(player.playQueue)).toEqual(['x', 'y']);
  });

  it('選べる曲がない・取得に失敗した場合は、何も足さない', async () => {
    vi.mocked(commands.getAllTracks).mockResolvedValue([]);
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();
    expect(player.playQueue).toHaveLength(1);

    vi.mocked(commands.getAllTracks).mockRejectedValue(new Error('failed'));
    replaceQueueAndPlay([makeTrack('b')], 0);
    await flush();
    expect(ids(player.playQueue)).toEqual(['b']);
    expect(console.error).toHaveBeenCalled();
  });

  it('曲の元が空・取得に失敗した時は、同じ元では1回だけ知らせ、足せた後はまた知らせる', async () => {
    const types = () => notifications.items.map((n) => n.type);
    // 曲のないプレイリスト
    vi.mocked(commands.getPlaylistTracks).mockResolvedValue([]);
    source = { kind: 'playlist', id: 'p1' };
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();
    expect(types()).toEqual(['warning']);
    expect(notifications.items[0].message).toContain('曲を選ぶ元に曲がない');

    // 同じ元で、もう一度足そうとしても、繰り返さない
    replaceQueueAndPlay([makeTrack('b')], 0);
    await flush();
    expect(types()).toEqual(['warning']);

    // 別の元（別のプレイリスト）の取得の失敗は、知らせる
    vi.mocked(commands.getPlaylistTracks).mockRejectedValue(new Error('failed'));
    source = { kind: 'playlist', id: 'p2' };
    await flush();
    expect(types()).toEqual(['warning', 'error']);
    expect(notifications.items[1].message).toContain('Auto DJの選曲');

    // 足せた後は、また知らせる
    vi.mocked(commands.getPlaylistTracks).mockResolvedValue(playlist);
    replaceQueueAndPlay([makeTrack('c')], 0);
    await flush();
    vi.mocked(commands.getPlaylistTracks).mockRejectedValue(new Error('failed'));
    replaceQueueAndPlay([makeTrack('d')], 0);
    await flush();
    expect(types()).toEqual(['warning', 'error', 'error']);
  });

  it('止めた後は、足さない', async () => {
    stop();
    replaceQueueAndPlay([makeTrack('a')], 0);
    await flush();

    expect(player.playQueue).toHaveLength(1);
  });
});

describe('resolveAutoDjSource', () => {
  it('保存してあるIDを、オートプレイリストの一覧にあるかで見分ける', () => {
    expect(resolveAutoDjSource(null, ['s1'])).toBeNull();
    expect(resolveAutoDjSource('s1', ['s1'])).toEqual({ kind: 'smartPlaylist', id: 's1' });
    expect(resolveAutoDjSource('p1', ['s1'])).toEqual({ kind: 'playlist', id: 'p1' });
    // オートプレイリストの一覧を読み込む前は、決められない（ライブラリ全体は、一覧を待たない）
    expect(resolveAutoDjSource('p1', undefined)).toBeUndefined();
    expect(resolveAutoDjSource(null, undefined)).toBeNull();
  });
});
