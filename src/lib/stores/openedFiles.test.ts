import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { OpenedFiles } from '#lib/bindings.js';
import { makeTrack as makeSharedTrack } from '#lib/testing/factories.js';
import type { Track } from '#lib/types/models.js';

/** 「開かれた」の知らせを聞いている関数 */
const listeners = new Set<() => void>();

vi.mock('#lib/bindings.js', () => ({
  // エラーの文の変換（`toErrorMessage`）が読む、英語でも理由を出す文の一覧
  TRANSLATABLE_ERRORS: {},
  commands: {
    takeOpenedFiles: vi.fn()
  },
  events: {
    tracksOpened: {
      listen: vi.fn(async (listener: () => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      })
    }
  }
}));

import { commands, events } from '#lib/bindings.js';
import { notifications } from './error.svelte.js';
import { watchOpenedFiles } from './openedFiles.js';
import { operationFailuresDialog } from './operationFailures.svelte.js';
import { player, resetPlayer } from './player.svelte.js';

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function makeTrack(id: string): Track {
  return makeSharedTrack(id, { duration: 180 });
}

function opened(overrides: Partial<OpenedFiles> = {}): OpenedFiles {
  return { tracks: [], errors: [], ...overrides };
}

beforeEach(() => {
  vi.clearAllMocks();
  listeners.clear();
  resetPlayer();
  notifications.clear();
  while (operationFailuresDialog.current) operationFailuresDialog.close();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  // 受け取った分は残らない（指定した1回の後は、空を返す）
  vi.mocked(commands.takeOpenedFiles).mockResolvedValue(opened());
});

describe('watchOpenedFiles', () => {
  it('起動の途中に開かれていた曲を、始めた時に受け取って再生する', async () => {
    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(
      opened({ tracks: [makeTrack('a'), makeTrack('b')] })
    );

    const stop = watchOpenedFiles();
    await flush();

    expect(player.currentTrack?.id).toBe('a');
    expect(player.playQueue.map((entry) => entry.track.id)).toEqual(['a', 'b']);
    stop();
  });

  it('聞き始める手続きの間に開かれた曲も、聞き始めた後の1回で受け取る（起動時に2回取りにいかない）', async () => {
    let finishListening!: () => void;
    vi.mocked(events.tracksOpened.listen).mockImplementationOnce(
      (listener) =>
        new Promise((resolve) => {
          finishListening = () => {
            listeners.add(listener as () => void);
            resolve(() => listeners.delete(listener as () => void));
          };
        })
    );
    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(
      opened({ tracks: [makeTrack('late')] })
    );

    const stop = watchOpenedFiles();
    await flush();
    // 聞き始める手続きが済むまでは、取りにいかない
    expect(commands.takeOpenedFiles).not.toHaveBeenCalled();

    finishListening();
    await flush();
    expect(commands.takeOpenedFiles).toHaveBeenCalledTimes(1);
    expect(player.currentTrack?.id).toBe('late');
    stop();
  });

  it('開かれたと知らされたら、曲を受け取って再生キューを置き換える', async () => {
    const stop = watchOpenedFiles();
    await flush();
    expect(player.currentTrack).toBeNull();

    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(opened({ tracks: [makeTrack('c')] }));
    for (const listener of listeners) listener();
    await flush();
    expect(player.playQueue.map((entry) => entry.track.id)).toEqual(['c']);

    // やめた後は、聞かない
    stop();
    await flush();
    expect(listeners.size).toBe(0);
  });

  it('開けなかったファイルが1件なら、通知で知らせる（開けた曲は再生する）', async () => {
    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(
      opened({ tracks: [makeTrack('a')], errors: ['x.flac: 読めません'] })
    );

    const stop = watchOpenedFiles();
    await flush();

    expect(player.currentTrack?.id).toBe('a');
    expect(notifications.items).toHaveLength(1);
    expect(notifications.items[0].message).toContain('x.flac: 読めません');
    expect(operationFailuresDialog.current).toBeNull();
    stop();
  });

  it('開けなかったファイルが2件以上なら、一覧を結果のダイアログに出す（開けた曲は再生する）', async () => {
    const errors = ['x.flac: 読めません', 'y.flac: 読めません'];
    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(
      opened({ tracks: [makeTrack('a')], errors })
    );

    const stop = watchOpenedFiles();
    await flush();

    expect(player.currentTrack?.id).toBe('a');
    expect(operationFailuresDialog.current).toEqual({
      title: '開いたファイルの結果',
      summary: '1曲を開きました（2件は開けませんでした）',
      errors
    });
    expect(notifications.items).toHaveLength(0);
    stop();
  });

  it('1曲も開けなかった時は、その要約を出す', async () => {
    vi.mocked(commands.takeOpenedFiles).mockResolvedValueOnce(
      opened({ errors: ['x.flac: 読めません', 'y.flac: 読めません'] })
    );

    const stop = watchOpenedFiles();
    await flush();

    expect(player.currentTrack).toBeNull();
    expect(operationFailuresDialog.current?.summary).toBe(
      '開いたファイルを、どれも再生できませんでした'
    );
    stop();
  });

  it('受け取りに失敗したら、エラーとして知らせる', async () => {
    vi.mocked(commands.takeOpenedFiles).mockRejectedValueOnce({ code: 'IO', message: '失敗' });

    const stop = watchOpenedFiles();
    await flush();

    expect(player.currentTrack).toBeNull();
    expect(notifications.items).toHaveLength(1);
    stop();
  });
});
