import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';

const mocks = vi.hoisted(() => ({
  setWindowCloseGuard: vi.fn(),
  listen: vi.fn(),
  close: vi.fn()
}));

vi.mock('#lib/bindings.js', () => ({
  commands: { setWindowCloseGuard: mocks.setWindowCloseGuard },
  events: { windowCloseBlocked: { listen: mocks.listen } }
}));
vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({ label: 'settings', close: mocks.close })
}));

import { closeWindow, guardWindowClose } from './windowClose.svelte.js';

/** 止めた知らせを、届いたことにする */
let emitBlocked: (window: string) => void;
const unlisten = vi.fn();
let dispose: (() => void) | null = null;

/** コンポーネントの中で使った時と同じように動かす */
function mount(hasUnsaved: () => boolean, onBlocked: () => void) {
  dispose = $effect.root(() => guardWindowClose(hasUnsaved, onBlocked));
  flushSync();
}

const sent = () => mocks.setWindowCloseGuard.mock.calls.map(([unsaved]) => unsaved);

beforeEach(() => {
  vi.clearAllMocks();
  mocks.setWindowCloseGuard.mockResolvedValue(null);
  mocks.close.mockResolvedValue(undefined);
  mocks.listen.mockImplementation(async (handler) => {
    emitBlocked = (window) => handler({ payload: { window } });
    return unlisten;
  });
});

afterEach(() => {
  dispose?.();
  dispose = null;
});

describe('guardWindowClose', () => {
  it('変更がある間だけ、閉じる操作を止めるようにRustへ知らせる', async () => {
    let hasUnsaved = $state(false);
    mount(() => hasUnsaved, vi.fn());
    await vi.waitFor(() => expect(mocks.listen).toHaveBeenCalled());
    expect(sent()).not.toContain(true);

    hasUnsaved = true;
    await vi.waitFor(() => expect(sent().at(-1)).toBe(true));

    hasUnsaved = false;
    flushSync();
    expect(sent().at(-1)).toBe(false);
  });

  it('止めた知らせを受け取れるまでは、止めない', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.listen.mockRejectedValue(new Error('not allowed'));
    mount(() => true, vi.fn());
    await vi.waitFor(() => expect(error).toHaveBeenCalled());
    flushSync();

    expect(sent()).not.toContain(true);
    error.mockRestore();
  });

  it('このウィンドウを止めた時だけ、確かめる処理を呼ぶ', () => {
    const onBlocked = vi.fn();
    mount(() => true, onBlocked);

    emitBlocked('track-editor');
    expect(onBlocked).not.toHaveBeenCalled();
    emitBlocked('settings');
    expect(onBlocked).toHaveBeenCalledOnce();
  });

  it('画面を外したら、購読をやめて、止めないように戻す', async () => {
    mount(() => true, vi.fn());
    await vi.waitFor(() => expect(sent().at(-1)).toBe(true));

    dispose?.();
    dispose = null;
    expect(sent().at(-1)).toBe(false);
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledOnce());
  });
});

describe('closeWindow', () => {
  it('止めないように知らせてから、閉じる', async () => {
    await closeWindow();
    expect(sent()).toEqual([false]);
    expect(mocks.setWindowCloseGuard.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.close.mock.invocationCallOrder[0]
    );
  });

  it('知らせられなくても、閉じる', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    mocks.setWindowCloseGuard.mockRejectedValue(new Error('failed'));
    await closeWindow();
    expect(mocks.close).toHaveBeenCalledOnce();
    error.mockRestore();
  });
});
