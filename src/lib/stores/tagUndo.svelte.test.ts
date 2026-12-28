import { QueryClient } from '@tanstack/svelte-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { TagUndoFailure, TagUndoResult } from '#lib/bindings.js';

vi.mock('#lib/bindings.js', () => ({
  commands: {
    undoTagWrite: vi.fn()
  }
}));
vi.mock('#lib/stores/error.svelte.js', () => ({
  handleError: vi.fn(),
  showSuccess: vi.fn(),
  showWarning: vi.fn()
}));
vi.mock('#lib/stores/ui.svelte.js', () => ({ ui: { isTrackEditorOpen: false } }));

import { commands } from '#lib/bindings.js';
import { handleError, showSuccess, showWarning } from '#lib/stores/error.svelte.js';
import { ui } from '#lib/stores/ui.svelte.js';
import { queryKeys } from '#lib/queries/keys.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { tagUndo } from './tagUndo.svelte.js';

function result(overrides: Partial<TagUndoResult> = {}): TagUndoResult {
  return { restoredCount: 3, failures: [], organized: null, ...overrides };
}

function failure(overrides: Partial<TagUndoFailure> = {}): TagUndoFailure {
  return { filePath: '/m/a.mp3', reason: 'fileMissing', fields: [], detail: null, ...overrides };
}

let queryClient: QueryClient;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  vi.mocked(commands.undoTagWrite).mockResolvedValue(result());
  queryClient = new QueryClient();
  tagUndo.failures = null;
  ui.isTrackEditorOpen = false;
});

afterEach(() => {
  vi.useRealTimers();
});

describe('元に戻す', () => {
  it('すべて戻せたら通知で知らせ、曲の一覧と書き込みの一覧を取り直す', async () => {
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');

    const undoing = tagUndo.undo(queryClient, 'w1');
    expect(tagUndo.isRunning).toBe(true);
    await undoing;

    expect(commands.undoTagWrite).toHaveBeenCalledWith('w1');
    expect(tagUndo.isRunning).toBe(false);
    expect(tagUndo.failures).toBeNull();
    expect(showSuccess).toHaveBeenCalledTimes(1);
    expect(showSuccess).toHaveBeenCalledWith('3曲のタグを元に戻しました');
    expect(invalidate).toHaveBeenCalledWith({ queryKey: queryKeys.tracks.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: queryKeys.tagWriteHistory });
  });

  it('戻せなかった曲・項目があれば、理由の一覧を出す（通知は出さない）', async () => {
    vi.mocked(commands.undoTagWrite).mockResolvedValue(
      result({
        restoredCount: 1,
        failures: [
          failure({ reason: 'changed', fields: ['title', 'trackTotal'] }),
          failure({ filePath: '/m/b.mp3', reason: 'notInLibrary' }),
          failure({ filePath: '/m/c.mp3' }),
          failure({ filePath: '/m/d.mp3', reason: 'writeFailed', detail: '読み取り専用' })
        ]
      })
    );

    await tagUndo.undo(queryClient, 'w1');

    expect(showSuccess).not.toHaveBeenCalled();
    expect(tagUndo.failures?.summary).toBe(m.tagUndo.partiallyRestored(1));
    expect(tagUndo.failures?.errors).toEqual([
      '/m/a.mp3: 書き込んだ後に値が変わっているため、戻していません（タイトル、トラックの総数）',
      '/m/b.mp3: 曲がライブラリにありません',
      '/m/c.mp3: ファイルが見つかりません',
      '/m/d.mp3: ファイルを書き換えられませんでした: 読み取り専用'
    ]);

    // 1曲も戻せなかった時は、そのことを書く
    vi.mocked(commands.undoTagWrite).mockResolvedValue(
      result({ restoredCount: 0, failures: [failure()] })
    );
    await tagUndo.undo(queryClient, 'w1');
    expect(tagUndo.failures?.summary).toBe(m.tagUndo.noneRestored);
  });

  it('失敗したらトーストで知らせ、それでも曲の一覧を取り直す', async () => {
    const error = { code: 'NOT_FOUND', message: '記録が見つかりません' };
    vi.mocked(commands.undoTagWrite).mockRejectedValue(error);
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');

    await tagUndo.undo(queryClient, 'w1');

    expect(handleError).toHaveBeenCalledWith(error, m.operations.undoTagWrite);
    expect(tagUndo.isRunning).toBe(false);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: queryKeys.tracks.all });
  });

  it('時間がかかる時だけ、途中であることを知らせる', async () => {
    let finish = (_result: TagUndoResult) => {};
    vi.mocked(commands.undoTagWrite).mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );

    const undoing = tagUndo.undo(queryClient, 'w1');
    vi.advanceTimersByTime(999);
    expect(showSuccess).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(showSuccess).toHaveBeenCalledWith(m.tagUndo.running);
    finish(result());
    await undoing;
    expect(showSuccess).toHaveBeenLastCalledWith(m.tagUndo.restored(3));
  });

  it('書式どおりの場所へ移せなかった曲があれば、警告も出す', async () => {
    vi.mocked(commands.undoTagWrite).mockResolvedValue(
      result({ organized: { movedCount: 1, notMovedCount: 2, errors: [] } })
    );
    await tagUndo.undo(queryClient, 'w1');
    expect(showWarning).toHaveBeenCalledWith(m.musicFolder.keepOrganizedNotMoved(2));
  });
});

describe('書き込んだ知らせ', () => {
  /** 最後に出した通知の「元に戻す」 */
  const lastAction = () => vi.mocked(showSuccess).mock.lastCall?.[1];

  it('「元に戻す」を付け、押すと元に戻す。記録できなかった時は付けない', () => {
    tagUndo.notifyWritten(queryClient, 2, 'w1');
    expect(vi.mocked(showSuccess).mock.lastCall?.[0]).toBe(m.tagTools.applied(2));
    expect(lastAction()?.label).toBe(m.common.undo);
    lastAction()?.run();
    expect(commands.undoTagWrite).toHaveBeenCalledWith('w1');

    tagUndo.notifyWritten(queryClient, 2, null);
    expect(lastAction()).toBeUndefined();
  });

  it('編集画面を開いている間の書き込みは、閉じてから、最後の1つだけを知らせる', () => {
    ui.isTrackEditorOpen = true;
    tagUndo.notifyEdited(queryClient, { undoId: 'w1', trackCount: 1 });
    tagUndo.notifyEdited(queryClient, { undoId: 'w2', trackCount: 1 });
    expect(showSuccess).not.toHaveBeenCalled();

    ui.isTrackEditorOpen = false;
    tagUndo.showPending(queryClient);
    expect(showSuccess).toHaveBeenCalledTimes(1);
    lastAction()?.run();
    expect(commands.undoTagWrite).toHaveBeenCalledWith('w2');

    // 知らせた後は、もう出さない
    tagUndo.showPending(queryClient);
    expect(showSuccess).toHaveBeenCalledTimes(1);
  });

  it('編集画面が閉じた後に届いた書き込みは、すぐに知らせる', () => {
    tagUndo.notifyEdited(queryClient, { undoId: 'w1', trackCount: 5 });
    expect(vi.mocked(showSuccess).mock.lastCall?.[0]).toBe(m.tagTools.applied(5));
  });
});
