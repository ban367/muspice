import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('#lib/bindings.js', () => ({
  commands: {
    takeStartupNotices: vi.fn(),
    getSettings: vi.fn(),
    getGlobalShortcuts: vi.fn()
  },
  TRANSLATABLE_ERRORS: {}
}));
vi.mock('#lib/utils/dialog.svelte.js', () => ({
  showNotice: vi.fn(async () => {})
}));

import { commands } from '#lib/bindings.js';
import { showNotice } from '#lib/utils/dialog.svelte.js';
import type { GlobalShortcutInfo, Settings } from '#lib/types/models.js';
import { notifications } from './error.svelte.js';
import {
  showStartupNotices,
  startupNoticeMessage,
  warnUnregisteredGlobalShortcuts
} from './startupNotices.js';

beforeEach(() => {
  vi.clearAllMocks();
});

describe('startupNoticeMessage', () => {
  it('開けなかったDBの場所と、バックアップからの復元の案内を入れる', () => {
    const message = startupNoticeMessage({
      kind: 'databaseQuarantined',
      quarantinedPath: '/data/muspice-unreadable-20261113-093000.db',
      hasBackups: true
    });

    expect(message).toContain('空のライブラリで起動しました');
    expect(message).toContain('/data/muspice-unreadable-20261113-093000.db');
    expect(message).toContain('バックアップから復元...');
  });

  it('バックアップがなければ、復元ではなく読み込み直しを案内する', () => {
    const message = startupNoticeMessage({
      kind: 'databaseQuarantined',
      quarantinedPath: '/data/old.db',
      hasBackups: false
    });

    expect(message).toContain('バックアップは見つかりませんでした');
    expect(message).not.toContain('バックアップから復元...');
  });

  it('復元の失敗は、理由と、次の起動でもう一度試すことを知らせる', () => {
    const message = startupNoticeMessage({
      kind: 'restoreFailed',
      detail: 'DBを置き換えられません'
    });

    expect(message).toContain('復元する前のまま');
    expect(message).toContain('詳細: DBを置き換えられません');
  });
});

describe('showStartupNotices', () => {
  it('預かってある知らせを、順にダイアログで知らせる', async () => {
    vi.mocked(commands.takeStartupNotices).mockResolvedValue([
      { kind: 'restoreFailed', detail: 'x' },
      { kind: 'databaseQuarantined', quarantinedPath: '/data/old.db', hasBackups: true }
    ]);

    await showStartupNotices();

    expect(showNotice).toHaveBeenCalledTimes(2);
    expect(vi.mocked(showNotice).mock.calls[0][0]).toContain('復元に失敗しました');
    expect(vi.mocked(showNotice).mock.calls[1][0]).toContain('/data/old.db');
  });

  it('知らせがなければ、ダイアログを出さない', async () => {
    vi.mocked(commands.takeStartupNotices).mockResolvedValue([]);

    await showStartupNotices();

    expect(showNotice).not.toHaveBeenCalled();
  });
});

describe('warnUnregisteredGlobalShortcuts', () => {
  const shortcut = (
    action: GlobalShortcutInfo['action'],
    registered: boolean,
    assigned = true
  ): GlobalShortcutInfo => ({
    action,
    keys: assigned ? ['Control', 'Option', 'P'] : [],
    shortcut: assigned ? 'control+alt+KeyP' : null,
    registered
  });

  function setup(enabled: boolean, shortcuts: GlobalShortcutInfo[]) {
    notifications.items = [];
    vi.mocked(commands.getSettings).mockResolvedValue({ globalShortcuts: enabled } as Settings);
    vi.mocked(commands.getGlobalShortcuts).mockResolvedValue(shortcuts);
  }

  it('登録できなかった操作の名前を、警告で知らせる', async () => {
    setup(true, [
      shortcut('toggle', false),
      shortcut('next', true),
      shortcut('previous', false),
      // 割り当てのない操作は、登録できなかったものに数えない
      shortcut('volumeUp', false, false)
    ]);

    await warnUnregisteredGlobalShortcuts();

    expect(notifications.items).toHaveLength(1);
    expect(notifications.items[0].type).toBe('warning');
    expect(notifications.items[0].message).toContain('再生 / 一時停止・前の曲');
    expect(notifications.items[0].message).not.toContain('次の曲');
    expect(notifications.items[0].message).not.toContain('音量');
  });

  it('すべて登録できている時・設定がオフの時は、知らせない', async () => {
    setup(true, [shortcut('toggle', true), shortcut('volumeUp', false, false)]);
    await warnUnregisteredGlobalShortcuts();
    expect(notifications.items).toHaveLength(0);

    // オフの間は、どの操作も登録されていない（登録の状態を読みにも行かない）
    vi.mocked(commands.getGlobalShortcuts).mockClear();
    setup(false, [shortcut('toggle', false)]);
    await warnUnregisteredGlobalShortcuts();
    expect(notifications.items).toHaveLength(0);
    expect(commands.getGlobalShortcuts).not.toHaveBeenCalled();
  });

  it('確かめるのに失敗しても、例外を外へ出さない', async () => {
    setup(true, []);
    vi.mocked(commands.getGlobalShortcuts).mockRejectedValue(new Error('失敗'));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    await expect(warnUnregisteredGlobalShortcuts()).resolves.toBeUndefined();

    expect(notifications.items).toHaveLength(0);
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });
});
