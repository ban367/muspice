/**
 * 選んだ曲への操作の画面（ダイアログ）の、開閉の状態
 *
 * 曲のメニューなどが`open(tracks)`で開き、`(app)/+layout.svelte`が1か所で表示する（一覧ごとに
 * ダイアログを置かない。どの一覧のメニューからも、同じ画面が開く）。
 */
import type { Track } from '#lib/types/models.js';

export class TrackDialogState {
  /** 操作する曲（一覧の順。閉じている間はnull） */
  tracks = $state.raw<Track[] | null>(null);

  /** 画面を開く（曲がなければ開かない） */
  open(tracks: Track[]): void {
    if (tracks.length > 0) this.tracks = tracks;
  }

  close(): void {
    this.tracks = null;
  }
}
