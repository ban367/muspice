/**
 * 一部（またはすべて）が失敗した処理の結果（`OperationFailuresDialog`）のうち、始めた画面が残らない
 * ものの状態
 *
 * 評価はメニュー・キーから付け（右クリックのメニューは、選ぶと閉じる）、「このアプリで開く」は
 * Finderから届くため、結果を出す画面を、呼び出した部品が持てない。`(app)/+layout.svelte`が
 * 1か所で表示する。
 */

/** 失敗のある処理の結果 */
export interface OperationFailures {
  /** ダイアログの見出し */
  title: string;
  /** 結果の要約（できた数と、できなかった数） */
  summary: string;
  /** 失敗した曲・ファイルと理由（`場所: 理由`の形） */
  errors: string[];
}

class OperationFailuresDialogState {
  #results = $state.raw<readonly OperationFailures[]>([]);

  /** 表示する結果（なければnull） */
  get current(): OperationFailures | null {
    return this.#results[0] ?? null;
  }

  /** 結果を出す（ほかの結果を出している間は、それを閉じた後に出す） */
  show(failures: OperationFailures): void {
    this.#results = [...this.#results, failures];
  }

  close(): void {
    this.#results = this.#results.slice(1);
  }
}

export const operationFailuresDialog = new OperationFailuresDialogState();
