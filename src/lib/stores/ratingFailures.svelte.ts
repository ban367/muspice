/**
 * 評価を付けられなかった曲の一覧（結果のダイアログ）の状態
 *
 * 評価は、メニュー・キーから画面を開かずに付けるため、結果を出す画面を、呼び出した部品が持てない
 * （右クリックのメニューは、選ぶと閉じる）。`(app)/+layout.svelte`が1か所で表示する。
 */

/** 一部（またはすべて）の曲に、評価を付けられなかった結果 */
export interface RatingFailures {
  /** 結果の要約（付けられた数と、付けられなかった数） */
  summary: string;
  /** 付けられなかった曲と理由（`場所: 理由`の形） */
  errors: string[];
}

class RatingFailuresDialogState {
  #results = $state.raw<readonly RatingFailures[]>([]);

  /** 表示する結果（なければnull） */
  get current(): RatingFailures | null {
    return this.#results[0] ?? null;
  }

  /** 結果を出す（ほかの結果を出している間は、それを閉じた後に出す） */
  show(failures: RatingFailures): void {
    this.#results = [...this.#results, failures];
  }

  close(): void {
    this.#results = this.#results.slice(1);
  }
}

export const ratingFailuresDialog = new RatingFailuresDialogState();
