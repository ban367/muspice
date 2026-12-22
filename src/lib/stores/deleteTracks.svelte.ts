/**
 * 曲の削除の画面の状態
 */
import type { Track } from '#lib/types/models.js';
import { TrackDialogState } from './trackDialog.svelte.js';

class DeleteTrackDialogState extends TrackDialogState {
  /** 画面を閉じた時に呼ぶもの（開いた一覧が、選択を解除するのに使う） */
  #onClose: (() => void) | undefined;

  /**
   * 曲の削除の画面を開く（曲がなければ開かない）
   *
   * @param onClose - 画面を閉じた時（削除した時も、やめた時も）に呼ぶ
   */
  override open(tracks: Track[], onClose?: () => void): void {
    if (tracks.length === 0) return;
    this.#onClose = onClose;
    super.open(tracks);
  }

  override close(): void {
    const onClose = this.#onClose;
    this.#onClose = undefined;
    super.close();
    onClose?.();
  }
}

/** 曲の削除の画面（曲のメニュー・Deleteキーから開き、`(app)/+layout.svelte`が表示する） */
export const deleteTrackDialog = new DeleteTrackDialogState();
