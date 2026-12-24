/**
 * ブラウザモック用のバックエンド: 設定
 *
 * Rustの`commands/settings.rs`のコマンドと、その中で使う関数。
 */
import {
  LIBRARY_SCAN_INTERVALS,
  MAX_CROSSFADE_SECONDS,
  MAX_NORMALIZATION_PREAMP_DB,
  MIN_CROSSFADE_SECONDS
} from '#lib/bindings.js';
import type { GlobalShortcutAction, Settings } from '#lib/types/models.js';
import { shortcutKeyNames } from '#lib/utils/globalShortcut.js';
import { parseOrganizeTemplate } from '../fileOrganize';
import { fail } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** グローバルホットキーの操作（Rustの`GlobalShortcutAction::ALL`と同じ順） */
const GLOBAL_SHORTCUT_ACTIONS: GlobalShortcutAction[] = [
  'toggle',
  'next',
  'previous',
  'volumeUp',
  'volumeDown',
  'toggleMute'
];

/** `commands/settings.rs`のコマンド */
export function settingsHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'getSettings' | 'getGlobalShortcuts' | 'setMiniPlayer' | 'saveSettings'
> {
  return {
    getSettings: () => s.settings,
    // 実装と同じく、保存した設定がオンの間だけ登録されている。モックでは`control+alt+Period`
    // （既定の「次の曲」）だけ、ほかのアプリが使っていて登録できなかったことにする（設定画面の表示の確認用）
    getGlobalShortcuts: () =>
      GLOBAL_SHORTCUT_ACTIONS.map((action) => {
        const shortcut =
          s.settings.globalShortcutKeys.find((key) => key.action === action)?.shortcut ?? null;
        return {
          action,
          keys: shortcut === null ? [] : shortcutKeyNames(shortcut),
          shortcut,
          registered:
            s.settings.globalShortcuts && shortcut !== null && shortcut !== 'control+alt+Period'
        };
      }),
    // ウィンドウの大きさは変えられないため、切り替えたことだけを覚える
    setMiniPlayer: (enabled, alwaysOnTop) => {
      s.miniPlayerWindow = { enabled, alwaysOnTop: enabled && alwaysOnTop };
      return null;
    },
    saveSettings: (received) => {
      // 省かれた項目は、Rustと同じく、値なしにする
      const next: Settings = {
        ...received,
        outputDeviceId: received.outputDeviceId ?? null,
        autoDjPlaylistId: received.autoDjPlaylistId ?? null
      };
      // ホットキーの割り当て（Rustの`global_shortcuts::validate_keys`）
      const shortcuts = next.globalShortcutKeys.map((key) => key.shortcut);
      const actions = next.globalShortcutKeys.map((key) => key.action);
      if (
        next.globalShortcutKeys.some(
          (key) =>
            shortcutKeyNames(key.shortcut).length === 0 ||
            !/(control|alt|super)\+/.test(key.shortcut)
        ) ||
        new Set(shortcuts).size !== shortcuts.length ||
        new Set(actions).size !== actions.length
      ) {
        fail('VALIDATION', 'ホットキーの割り当てが正しくありません');
      }
      if (!/^#[0-9a-fA-F]{6}$/.test(next.accentColor)) {
        fail('VALIDATION', 'アクセントカラーは#rrggbb形式で指定してください');
      }
      if (
        !Number.isInteger(next.crossfadeSeconds) ||
        next.crossfadeSeconds < MIN_CROSSFADE_SECONDS ||
        next.crossfadeSeconds > MAX_CROSSFADE_SECONDS
      ) {
        fail(
          'VALIDATION',
          `クロスフェードは${MIN_CROSSFADE_SECONDS}〜${MAX_CROSSFADE_SECONDS}秒で指定してください`
        );
      }
      if (next.outputDeviceId !== null && next.outputDeviceId.length === 0) {
        fail('VALIDATION', '出力デバイスの指定が正しくありません');
      }
      if (
        [next.normalizationPreampDb, next.normalizationUntaggedPreampDb].some(
          (db) => !Number.isInteger(db) || Math.abs(db) > MAX_NORMALIZATION_PREAMP_DB
        )
      ) {
        fail(
          'VALIDATION',
          `プリアンプは-${MAX_NORMALIZATION_PREAMP_DB}〜${MAX_NORMALIZATION_PREAMP_DB} dBで指定してください`
        );
      }
      if (
        !(LIBRARY_SCAN_INTERVALS as readonly number[]).includes(next.libraryScanIntervalMinutes)
      ) {
        fail('VALIDATION', '再スキャンの間隔が選べる値ではありません');
      }
      parseOrganizeTemplate(next.musicFolderTemplate);
      s.settings = { ...next };
      s.options.emit('settingsChanged', s.settings);
      return null;
    }
  };
}
