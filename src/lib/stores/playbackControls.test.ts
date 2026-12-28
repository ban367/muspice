import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlaybackControl } from '#lib/bindings.js';

/** 操作の知らせを聞いている関数 */
const listeners = new Set<(event: { payload: PlaybackControl }) => void>();

vi.mock('#lib/bindings.js', () => ({
  // エラーの文の変換（`toErrorMessage`）が読む、英語でも理由を出す文の一覧
  TRANSLATABLE_ERRORS: {},
  commands: {
    takePendingPlaybackControls: vi.fn(),
    getPlaylistTracks: vi.fn(),
    getSmartPlaylistTracks: vi.fn()
  },
  events: {
    playbackControl: {
      listen: vi.fn(async (listener: (event: { payload: PlaybackControl }) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      })
    }
  }
}));

import { commands } from '#lib/bindings.js';
import { makeTrack } from '#lib/testing/factories.js';
import { notifications } from './error.svelte.js';
import { playPlaylist, playSmartPlaylist, watchPlaybackControls } from './playbackControls.js';
import { player, resetPlayer } from './player.svelte.js';

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function send(control: PlaybackControl): void {
  listeners.forEach((listener) => listener({ payload: control }));
}

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  resetPlayer();
  notifications.clear();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  vi.mocked(commands.takePendingPlaybackControls).mockResolvedValue([]);
});

describe('watchPlaybackControls', () => {
  it('届いた操作を、すぐに行う', async () => {
    const run = vi.fn();
    watchPlaybackControls(run, Promise.resolve());
    await flush();

    send({ type: 'toggle' });
    expect(run).toHaveBeenCalledExactlyOnceWith({ type: 'toggle' });
  });

  it('起動の途中に預かっていた操作は、再生状態の復元が済んでから、届いた順に行う', async () => {
    vi.mocked(commands.takePendingPlaybackControls).mockResolvedValue([
      { type: 'setVolume', percent: 30 },
      { type: 'play' }
    ]);
    const run = vi.fn();
    const restored = Promise.withResolvers<void>();
    watchPlaybackControls(run, restored.promise);
    await flush();
    expect(commands.takePendingPlaybackControls).not.toHaveBeenCalled();

    restored.resolve();
    await flush();
    expect(run.mock.calls).toEqual([[{ type: 'setVolume', percent: 30 }], [{ type: 'play' }]]);
  });

  it('結果を待つ操作の間に届いた操作は、済んでから届いた順に行う', async () => {
    const loading = Promise.withResolvers<void>();
    const run = vi.fn((control: PlaybackControl) =>
      control.type === 'playPlaylist' ? loading.promise : undefined
    );
    watchPlaybackControls(run, Promise.resolve());
    await flush();

    send({ type: 'playPlaylist', playlistId: 'p1' });
    send({ type: 'next' });
    send({ type: 'pause' });
    await flush();
    expect(run).toHaveBeenCalledTimes(1);

    loading.resolve();
    await flush();
    expect(run.mock.calls.map(([control]) => control.type)).toEqual([
      'playPlaylist',
      'next',
      'pause'
    ]);

    // 待つものがなくなったら、すぐに行う
    send({ type: 'toggle' });
    expect(run).toHaveBeenCalledTimes(4);
  });

  it('操作に失敗しても、続く操作を行う', async () => {
    const run = vi.fn((control: PlaybackControl) =>
      control.type === 'playPlaylist' ? Promise.reject(new Error('failed')) : undefined
    );
    watchPlaybackControls(run, Promise.resolve());
    await flush();

    send({ type: 'playPlaylist', playlistId: 'p1' });
    send({ type: 'next' });
    await flush();
    expect(run).toHaveBeenLastCalledWith({ type: 'next' });
  });

  it('やめた後は、預かっている操作も受け取らない', async () => {
    const run = vi.fn();
    const restored = Promise.withResolvers<void>();
    const stop = watchPlaybackControls(run, restored.promise);
    await flush();
    stop();
    await flush();
    restored.resolve();
    await flush();

    expect(commands.takePendingPlaybackControls).not.toHaveBeenCalled();
    expect(listeners.size).toBe(0);
  });
});

describe('playPlaylist / playSmartPlaylist', () => {
  it('曲を、再生中の曲の次に入れて再生する（キューのほかの曲は残す）', async () => {
    vi.mocked(commands.getPlaylistTracks).mockResolvedValue([makeTrack('a'), makeTrack('b')]);
    vi.mocked(commands.getSmartPlaylistTracks).mockResolvedValue([makeTrack('c')]);

    await playPlaylist('p1');
    expect(commands.getPlaylistTracks).toHaveBeenCalledWith('p1');
    expect(player.currentTrack?.id).toBe('a');

    await playSmartPlaylist('s1');
    expect(commands.getSmartPlaylistTracks).toHaveBeenCalledWith('s1');
    expect(player.currentTrack?.id).toBe('c');
    expect(player.playQueue.map((entry) => entry.track.id)).toEqual(['a', 'c', 'b']);
  });

  it('曲を取得できなければ、知らせる', async () => {
    vi.mocked(commands.getPlaylistTracks).mockRejectedValue({ code: 'DATABASE', message: '失敗' });

    await playPlaylist('p1');
    expect(player.currentTrack).toBeNull();
    expect(notifications.items).toHaveLength(1);
  });
});
