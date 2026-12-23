import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { DEV_CONFIG, REAL_DATA_ENV, tauriArgs } from './tauri.mjs';

describe('tauriArgs', () => {
  it('開発の起動には、開発用の設定を足す', () => {
    expect(tauriArgs(['dev'], {})).toEqual(['dev', '--config', DEV_CONFIG]);
    expect(tauriArgs(['dev', '--release'], {})).toEqual([
      'dev',
      '--release',
      '--config',
      DEV_CONFIG
    ]);
  });

  it('アプリへ渡す引数（`--`より後ろ）の前に置く', () => {
    expect(tauriArgs(['dev', '--', '--some-flag'], {})).toEqual([
      'dev',
      '--config',
      DEV_CONFIG,
      '--',
      '--some-flag'
    ]);
  });

  it('cargoやアプリへ渡す引数の`--config`・`-c`は、設定の指定と取り違えない', () => {
    expect(tauriArgs(['dev', '--', '--config', 'net.offline=true'], {})).toEqual([
      'dev',
      '--config',
      DEV_CONFIG,
      '--',
      '--config',
      'net.offline=true'
    ]);
    expect(tauriArgs(['dev', '--', '--', '-c', 'app.toml'], {})).toEqual([
      'dev',
      '--config',
      DEV_CONFIG,
      '--',
      '--',
      '-c',
      'app.toml'
    ]);
    // Tauri CLIへの指定（`--`より前）は、今までどおり、その設定に任せる
    expect(tauriArgs(['dev', '--config', 'other.json', '--', '--config', 'x'], {})).toEqual([
      'dev',
      '--config',
      'other.json',
      '--',
      '--config',
      'x'
    ]);
  });

  it('`dev`以外には、何も足さない', () => {
    expect(tauriArgs(['build'], {})).toEqual(['build']);
    expect(tauriArgs(['info'], {})).toEqual(['info']);
    expect(tauriArgs([], {})).toEqual([]);
  });

  it('普段使いのデータで起動する指定と、自分で設定を指定した時は、足さない', () => {
    expect(tauriArgs(['dev'], { [REAL_DATA_ENV]: '1' })).toEqual(['dev']);
    // 「1」以外は、指定していないものとして扱う
    expect(tauriArgs(['dev'], { [REAL_DATA_ENV]: '0' })).toEqual(['dev', '--config', DEV_CONFIG]);
    expect(tauriArgs(['dev', '--config', 'other.json'], {})).toEqual([
      'dev',
      '--config',
      'other.json'
    ]);
    expect(tauriArgs(['dev', '-c', 'other.json'], {})).toEqual(['dev', '-c', 'other.json']);
    expect(tauriArgs(['dev', '--config=other.json'], {})).toEqual(['dev', '--config=other.json']);
  });
});

describe('開発用の設定', () => {
  const read = (path) => JSON.parse(readFileSync(path, 'utf8'));

  it('普段使いとは別の`identifier`だけを重ねる', () => {
    expect(existsSync(DEV_CONFIG)).toBe(true);
    const base = read('src-tauri/tauri.conf.json');
    const dev = read(DEV_CONFIG);
    expect(Object.keys(dev)).toEqual(['identifier']);
    expect(dev.identifier).toBe(`${base.identifier}.dev`);
  });

  it('`npm run tauri`は、このスクリプトを通る', () => {
    expect(read('package.json').scripts.tauri).toBe('node scripts/tauri.mjs');
  });
});
