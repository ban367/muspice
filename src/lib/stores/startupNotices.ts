/**
 * 起動の途中で起きた問題の知らせ（ADR-088）
 *
 * ライブラリのDBを開けずに空のライブラリで起動した・用意してあった復元を当てられなかった、などは、
 * Rust側が預かっている（`src-tauri/src/startup.rs`）。メインウィンドウが起動した時に受け取り、
 * ダイアログで知らせる（トーストは数秒で消えるため使わない）。
 *
 * グローバルホットキーを登録できなかったこと（ほかのアプリが使っている）は、トーストで知らせる
 * （設定の画面の「一般」にも、登録できなかった組み合わせが出る）。
 */
import { commands } from '#lib/bindings.js';
import type { StartupNotice } from '#lib/types/models.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { showNotice } from '#lib/utils/dialog.svelte.js';
import { showWarning } from './error.svelte.js';

/** 知らせの文 */
export function startupNoticeMessage(notice: StartupNotice): string {
  switch (notice.kind) {
    case 'databaseQuarantined':
      return m.startup.databaseQuarantined(notice.quarantinedPath, notice.hasBackups);
    case 'restoreFailed':
      return m.startup.restoreFailed(notice.detail);
  }
}

/** 預かってある起動時の知らせを受け取り、1つずつダイアログで知らせる（なければ何もしない） */
export async function showStartupNotices(): Promise<void> {
  const notices = await commands.takeStartupNotices();
  for (const notice of notices) {
    await showNotice(startupNoticeMessage(notice), m.startup.title);
  }
}

/**
 * 起動時に登録できなかったグローバルホットキーを、知らせる
 *
 * 設定「グローバルホットキーを使う」がオンで、割り当てがあるのに、OSに登録できなかった操作がある時だけ
 * 知らせる（設定を開くまで、押しても動かない理由が分からないため）。確かめるのに失敗しても、起動は
 * 続ける（ログにだけ残す）。
 */
export async function warnUnregisteredGlobalShortcuts(): Promise<void> {
  try {
    const settings = await commands.getSettings();
    if (!settings.globalShortcuts) return;
    const failed = (await commands.getGlobalShortcuts()).filter(
      (info) => info.shortcut !== null && !info.registered
    );
    if (failed.length === 0) return;
    const actions = failed.map((info) => m.settings.globalShortcutActions[info.action]).join('・');
    showWarning(m.startup.globalShortcutsUnavailable(actions));
  } catch (error) {
    console.warn('Failed to check the global shortcuts at startup:', error);
  }
}
