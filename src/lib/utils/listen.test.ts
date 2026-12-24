import { describe, expect, it, vi } from 'vitest';
import { listenWhile, stopListening } from './listen.js';

describe('stopListening', () => {
  it('購読を解除する', async () => {
    const stop = vi.fn();
    stopListening(Promise.resolve(stop), Promise.resolve(stop));
    await Promise.resolve();
    expect(stop).toHaveBeenCalledTimes(2);
  });

  it('購読に失敗した場合のために、拒否の処理も付ける（未処理の拒否にしない）', async () => {
    const listening = { then: vi.fn() } as unknown as Promise<() => void>;
    stopListening(listening);
    expect(listening.then).toHaveBeenCalledWith(expect.any(Function), expect.any(Function));

    // 実際に拒否されたPromiseでも、例外は外へ出ない
    await expect(
      (async () => stopListening(Promise.reject(new Error('購読できない'))))()
    ).resolves.toBeUndefined();
  });
});

describe('listenWhile', () => {
  /** テスト用のイベント（`emit`で通知を届ける） */
  function fakeEvent() {
    let handler: ((event: { payload: number }) => void) | null = null;
    const unlisten = vi.fn(() => {
      handler = null;
    });
    return {
      listen: vi.fn((next: (event: { payload: number }) => void) => {
        handler = next;
        return Promise.resolve(unlisten);
      }),
      emit: (payload: number) => handler?.({ payload }),
      unlisten
    };
  }

  it('処理の間だけ通知を受け取り、終わったら購読を解除する', async () => {
    const event = fakeEvent();
    const received: number[] = [];
    const result = await listenWhile(
      event,
      (payload) => received.push(payload),
      () => {
        event.emit(1);
        event.emit(2);
        return Promise.resolve('done');
      }
    );
    event.emit(3);

    expect(result).toBe('done');
    expect(received).toEqual([1, 2]);
    expect(event.unlisten).toHaveBeenCalledTimes(1);
  });

  it('処理が失敗しても、購読を解除して、失敗をそのまま投げる', async () => {
    const event = fakeEvent();
    await expect(
      listenWhile(
        event,
        () => {},
        () => Promise.reject(new Error('失敗'))
      )
    ).rejects.toThrow('失敗');
    expect(event.unlisten).toHaveBeenCalledTimes(1);
  });

  it('購読に失敗した時は、処理を始めない', async () => {
    const run = vi.fn(() => Promise.resolve());
    const event = { listen: () => Promise.reject(new Error('購読できない')) };
    await expect(listenWhile(event, () => {}, run)).rejects.toThrow('購読できない');
    expect(run).not.toHaveBeenCalled();
  });
});
