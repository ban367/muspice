// Tauri CLIを呼ぶ（`npm run tauri …`）。開発の起動（`tauri dev`）には、開発用の設定を足す（ADR-166）
//
// 開発のビルドは、普段使いのアプリとは別の`identifier`（`com.ban367.muspice.dev`）で起動する。
// アプリのデータ（DB・設定・バックアップ）とログの場所は`identifier`で決まるため、開発中のビルドが、
// 普段使いのライブラリを読み書きしない。既定の音楽フォルダも、別の名前（`Muspice Dev`）になる。
//
// 普段使いのデータで起動して確かめたい時は、`MUSPICE_REAL_DATA=1 npm run tauri dev`。
// `dev`以外（`build`・`info`など）と、`--config`を自分で指定した時は、何も足さない。
//
// 依存のパッケージは、Tauri CLIだけを使う。

import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

/** 開発の起動に足す設定（`tauri.conf.json`に重ねる） */
export const DEV_CONFIG = 'src-tauri/tauri.dev.conf.json';

/** 普段使いのデータで起動する時に立てる環境変数 */
export const REAL_DATA_ENV = 'MUSPICE_REAL_DATA';

/**
 * Tauri CLIへ渡す引数を決める
 * @param {string[]} args - `npm run tauri`の後ろの引数
 * @param {Record<string, string | undefined>} env - 環境変数
 * @returns {string[]} Tauri CLIへ渡す引数
 */
export function tauriArgs(args, env) {
  if (args[0] !== 'dev') return args;
  if (env[REAL_DATA_ENV] === '1') return args;
  // `--`より後ろは、cargoとアプリへ渡す引数（Tauri CLIの引数ではない）。設定は、その前に置く
  const separator = args.indexOf('--');
  const head = separator === -1 ? args : args.slice(0, separator);
  const tail = separator === -1 ? [] : args.slice(separator);
  // 自分で設定を指定した時は、その設定に任せる（Tauri CLIの引数だけを見る。cargoやアプリへ渡す
  // `--config`・`-c`を、設定の指定と取り違えない）
  if (head.some((arg) => arg === '--config' || arg === '-c' || arg.startsWith('--config='))) {
    return args;
  }
  return [...head, '--config', DEV_CONFIG, ...tail];
}

/* v8 ignore start -- コマンドとして実行した時だけ動く */
if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const cli = createRequire(import.meta.url).resolve('@tauri-apps/cli/tauri.js');
  const args = tauriArgs(process.argv.slice(2), process.env);
  const result = spawnSync(process.execPath, [cli, ...args], { stdio: 'inherit' });
  if (result.error) {
    console.error(`Failed to run the Tauri CLI: ${result.error.message}`);
    process.exit(1);
  }
  process.exit(result.status ?? 1);
}
/* v8 ignore stop */
