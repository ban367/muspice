/**
 * 保存していない変更がある間、ウィンドウを閉じる前・アプリを終了する前に確かめる（ADR-193）
 *
 * 別のウィンドウの画面（曲の情報の編集画面・設定）が使う。変更があるかをRustへ知らせておくと、閉じる
 * ボタン・⌘Wで閉じずに、Rustが`WindowCloseBlocked`を送る。画面は、それを受けて、破棄するかを確かめる。
 * 変更がない間は、画面を通さずに閉じる（画面が動かなくなっても、閉じられる）。
 */

import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { commands, events } from '#lib/bindings.js';
import { stopListening } from './listen.js';

/** このウィンドウに、保存していない変更があるかを知らせる（失敗しても、画面の操作は続ける） */
async function setUnsaved(unsaved: boolean): Promise<void> {
  try {
    await commands.setWindowCloseGuard(unsaved);
  } catch (error) {
    console.error('Failed to update the window close guard:', error);
  }
}

/**
 * 保存していない変更がある間、ウィンドウを閉じる操作を受け取る（コンポーネントの初期化の中で呼ぶ）
 *
 * @param hasUnsaved - 保存していない変更があるか（保存の途中を含む）
 * @param onBlocked - 閉じる操作を止めた時の処理（破棄するかを確かめて、`closeWindow`で閉じる）
 */
export function guardWindowClose(hasUnsaved: () => boolean, onBlocked: () => void): void {
  // 購読できるまでは、止めない（止めたことを受け取れないと、閉じられなくなる）
  let isListening = $state(false);
  const isGuarded = $derived(isListening && hasUnsaved());

  $effect(() => {
    const label = getCurrentWebviewWindow().label;
    const listening = events.windowCloseBlocked.listen(({ payload }) => {
      if (payload.window === label) onBlocked();
    });
    listening.then(
      () => (isListening = true),
      (error) => console.error('Failed to listen for blocked window closes:', error)
    );
    return () => {
      stopListening(listening);
      void setUnsaved(false);
    };
  });

  $effect(() => {
    void setUnsaved(isGuarded);
  });
}

/** このウィンドウを閉じる（保存していない変更があっても、確かめずに閉じる） */
export async function closeWindow(): Promise<void> {
  await setUnsaved(false);
  await getCurrentWebviewWindow().close();
}
