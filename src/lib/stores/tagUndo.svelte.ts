/**
 * タグの書き込みを元に戻す操作の状態（ADR-178）
 *
 * 「元に戻す」は、書き込んだ後の通知と、タグの一括ツールの「直近の書き込み」から押せる。どちらから
 * 押しても、結果は、すべて戻せたら通知で、戻せなかった曲・項目があれば一覧の画面
 * （`(app)/+layout.svelte`が表示する）で知らせる。
 */
import type { QueryClient } from '@tanstack/svelte-query';
import type { TagsWritten, TagUndoFailure, TagUndoResult } from '#lib/types/models.js';
import { undoTagWrite } from '#lib/queries/tagHistory.js';
import { handleError, showSuccess } from '#lib/stores/error.svelte.js';
import { ui } from '#lib/stores/ui.svelte.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** 元に戻すのに時間がかかっている時に、途中であることを知らせるまでの時間（ms） */
const RUNNING_NOTICE_DELAY_MS = 1000;

/** 戻せなかった曲・項目があった結果（`OperationFailuresDialog`に出す） */
export interface TagUndoFailures {
  summary: string;
  errors: string[];
}

/** 戻せなかった曲（または、その一部の項目）の理由を、文にする（`場所: 理由`の形） */
function failureText({ filePath, reason, fields, detail }: TagUndoFailure): string {
  const { reasons } = m.tagUndo;
  const names = fields.map((field) => m.fields[field]);
  const text = {
    changed: () => reasons.changed(names),
    notInLibrary: () => reasons.notInLibrary,
    fileMissing: () => reasons.fileMissing,
    writeFailed: () => reasons.writeFailed(detail ?? '')
  }[reason]();
  return `${filePath}: ${text}`;
}

class TagUndoState {
  /** 実行中の「元に戻す」の数 */
  #runningCount = $state(0);
  /** 戻せなかった曲・項目があった、直前の結果（閉じるまで出す） */
  failures = $state.raw<TagUndoFailures | null>(null);
  /** 曲の情報の編集画面を閉じてから知らせる、最後の書き込み */
  #pending: TagsWritten | null = null;

  /** 元に戻しているか */
  get isRunning(): boolean {
    return this.#runningCount > 0;
  }

  /** タグの書き込みを元に戻し、結果を知らせる */
  async undo(queryClient: QueryClient, id: string): Promise<void> {
    this.#runningCount++;
    const runningNotice = setTimeout(() => showSuccess(m.tagUndo.running), RUNNING_NOTICE_DELAY_MS);
    try {
      this.#report(await undoTagWrite(queryClient, id));
    } catch (error) {
      handleError(error, m.operations.undoTagWrite);
    } finally {
      clearTimeout(runningNotice);
      this.#runningCount--;
    }
  }

  /** タグを書き込んだことを、「元に戻す」を付けて知らせる（記録できなかった時は、付けない） */
  notifyWritten(queryClient: QueryClient, trackCount: number, undoId: string | null): void {
    showSuccess(
      m.tagTools.applied(trackCount),
      undoId === null
        ? undefined
        : { label: m.common.undo, run: () => void this.undo(queryClient, undoId) }
    );
  }

  /**
   * 曲の情報の編集画面（別のウィンドウ）で、タグを書き込んだことを知らせる
   *
   * 編集画面を開いている間は、メインウィンドウに覆いが重なっていて押せないため、閉じるまで待つ
   * （前後の曲へ移りながら何度も保存した時は、最後の書き込みだけを知らせる）。
   */
  notifyEdited(queryClient: QueryClient, written: TagsWritten): void {
    this.#pending = written;
    if (!ui.isTrackEditorOpen) this.showPending(queryClient);
  }

  /** 待たせていた知らせを出す（曲の情報の編集画面を閉じた時に呼ぶ） */
  showPending(queryClient: QueryClient): void {
    const written = this.#pending;
    if (!written) return;
    this.#pending = null;
    this.notifyWritten(queryClient, written.trackCount, written.undoId);
  }

  #report({ restoredCount, failures }: TagUndoResult): void {
    if (failures.length === 0) {
      showSuccess(m.tagUndo.restored(restoredCount));
      return;
    }
    this.failures = {
      summary:
        restoredCount > 0 ? m.tagUndo.partiallyRestored(restoredCount) : m.tagUndo.noneRestored,
      errors: failures.map(failureText)
    };
  }
}

/** タグの書き込みを元に戻す操作（メインウィンドウで使う） */
export const tagUndo = new TagUndoState();
