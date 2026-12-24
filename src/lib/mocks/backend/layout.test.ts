import { describe, expect, it } from 'vitest';
import { createMockState } from './state.js';

/** Rustのコマンドのモジュール（`src-tauri/src/commands/*.rs`）の中身 */
const rustSources = import.meta.glob('/src-tauri/src/commands/*.rs', {
  query: '?raw',
  import: 'default',
  eager: true
});
/** 領域ごとのファイル（`xxxHandlers`を持つもの） */
const modules = import.meta.glob(['./*.ts', '!./*.test.ts'], { eager: true });

/** Rustのモジュールの名前のうち、ファイルの名前を言い換えているもの */
const RENAMED: Record<string, string> = {
  metadata_cmd: 'metadata',
  playlist_cmd: 'playlists',
  smart_playlist_cmd: 'smartPlaylists'
};

const toCamelCase = (name: string) =>
  name.replace(/_([a-z0-9])/g, (_, char: string) => char.toUpperCase());

/** Rustのモジュールごとの、コマンドの名前（`bindings.ts`の`commands`のキーと同じ形） */
function rustCommands(): Map<string, string[]> {
  const commandPattern =
    /#\[tauri::command[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*pub(?:\([a-z]+\))?\s+(?:async\s+)?fn\s+([a-z_0-9]+)/g;
  const byModule = new Map<string, string[]>();
  for (const [path, source] of Object.entries(rustSources)) {
    const rustName = /([a-z_0-9]+)\.rs$/.exec(path)?.[1] ?? '';
    const names = [...(source as string).matchAll(commandPattern)].map(([, name]) =>
      toCamelCase(name)
    );
    if (names.length > 0) byModule.set(RENAMED[rustName] ?? toCamelCase(rustName), names.sort());
  }
  return byModule;
}

/** モックの領域ごとの、コマンドの名前 */
function mockCommands(): Map<string, string[]> {
  const state = createMockState({ emit: () => {} });
  const byModule = new Map<string, string[]>();
  for (const [path, module] of Object.entries(modules)) {
    const name = /([A-Za-z0-9]+)\.ts$/.exec(path)?.[1] ?? '';
    const create = (module as Record<string, unknown>)[`${name}Handlers`];
    if (typeof create !== 'function') continue;
    byModule.set(name, Object.keys(create(state) as object).sort());
  }
  return byModule;
}

describe('モックのバックエンドのファイルの分け方', () => {
  it('コマンドは、Rustの`commands/`のモジュールと同じ名前のファイルに置く', () => {
    const rust = rustCommands();

    // 読めていないと、空どうしの比較で通ってしまう
    expect(rust.size).toBeGreaterThan(20);
    expect(Object.fromEntries(mockCommands())).toEqual(Object.fromEntries(rust));
  });
});
