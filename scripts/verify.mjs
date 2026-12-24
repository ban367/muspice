// 変更の前後に流すチェックを、CIと同じ並びで、1つのコマンドで流す（`npm run verify`）
//
// - 失敗した所で止め、そのチェックの終了コードで終わる（成否は、終了コードで見る）
// - 先に、入っている依存（`node_modules`）が`package-lock.json`と合っているかを確かめる。古い
//   `node_modules`のままでも、チェックは通ってしまう（手元の「通った」が、CIと同じ版での結果に
//   ならない）。合っていなければ、チェックを流さずに終わる（`npm ci`で入れ直す）
// - Node.jsが`.node-version`の版と違う時は、知らせて続ける（CIは`.node-version`の版で動く）
//
// 使い方:
//   npm run verify                 すべて
//   npm run verify -- --frontend   フロントエンドだけ
//   npm run verify -- --backend    Rustだけ
//
// 依存のパッケージを使わない。

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const MANIFEST = ['--manifest-path', 'src-tauri/Cargo.toml'];

/**
 * チェック（CIのジョブと同じコマンド。`.github/workflows/ci.yml`を変えたら、ここも変える）
 * @typedef {{ name: string, group: 'frontend' | 'backend', command: string, args: string[] }} Step
 * @type {Step[]}
 */
export const STEPS = [
  { name: 'Type check', group: 'frontend', command: 'npm', args: ['run', 'check'] },
  { name: 'Lint', group: 'frontend', command: 'npm', args: ['run', 'lint'] },
  { name: 'Format check', group: 'frontend', command: 'npm', args: ['run', 'format:check'] },
  { name: 'Markdown lint', group: 'frontend', command: 'npm', args: ['run', 'lint:md'] },
  { name: 'Unit tests', group: 'frontend', command: 'npm', args: ['test'] },
  {
    name: 'Rust format check',
    group: 'backend',
    command: 'cargo',
    args: ['fmt', ...MANIFEST, '--', '--check']
  },
  {
    name: 'Clippy',
    group: 'backend',
    command: 'cargo',
    args: ['clippy', ...MANIFEST, '--all-targets', '--locked', '--', '-D', 'warnings']
  },
  {
    name: 'Rust tests',
    group: 'backend',
    command: 'cargo',
    args: ['test', ...MANIFEST, '--locked']
  },
  // Rustのテストが`bindings.ts`を作り直す。差分が出たら、コミットし忘れ
  {
    name: 'Bindings are up to date',
    group: 'backend',
    command: 'git',
    args: ['diff', '--exit-code', '--', 'src/lib/bindings.ts']
  }
];

/**
 * 流すチェックを選ぶ
 * @param {string[]} flags コマンドの引数
 * @returns {Step[]}
 */
export function selectSteps(flags) {
  const groups = ['frontend', 'backend'].filter((group) => flags.includes(`--${group}`));
  return groups.length === 0 ? STEPS : STEPS.filter((step) => groups.includes(step.group));
}

/**
 * `package-lock.json`と、入っている依存（`node_modules/.package-lock.json`）の食い違い
 *
 * 入っているパッケージだけを比べる（ほかのOS向けの任意の依存は、入っていなくてよい）。
 * @param {{ packages?: Record<string, { version?: string }> }} lock
 * @param {{ packages?: Record<string, { version?: string }> }} installed
 * @returns {string[]} 食い違っているパッケージの説明（合っていれば空）
 */
export function staleInstalledPackages(lock, installed) {
  const locked = lock.packages ?? {};
  const problems = [];
  for (const [path, entry] of Object.entries(installed.packages ?? {})) {
    const expected = locked[path];
    const name = path.replace(/^.*node_modules\//, '');
    if (expected === undefined) {
      problems.push(`${name}: installed ${entry.version}, not in package-lock.json`);
    } else if (expected.version !== entry.version) {
      problems.push(
        `${name}: installed ${entry.version}, package-lock.json has ${expected.version}`
      );
    }
  }
  return problems;
}

/**
 * Node.jsの版が、`.node-version`と違う時の知らせ（同じならnull）
 * @param {string} running 動いている版（`process.versions.node`）
 * @param {string} wanted `.node-version`の中身
 * @returns {string | null}
 */
export function nodeVersionNotice(running, wanted) {
  const expected = wanted.trim().replace(/^v/, '');
  return running === expected
    ? null
    : `Node.js ${running} is running, but .node-version says ${expected} (CI uses ${expected})`;
}

/** JSONのファイルを読む（なければnull） */
function readJson(path) {
  return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')) : null;
}

function main() {
  const steps = selectSteps(process.argv.slice(2));

  if (existsSync('.node-version')) {
    const notice = nodeVersionNotice(process.versions.node, readFileSync('.node-version', 'utf8'));
    if (notice) console.warn(`warning: ${notice}`);
  }

  if (steps.some((step) => step.group === 'frontend')) {
    const installed = readJson('node_modules/.package-lock.json');
    if (installed === null) {
      console.error('error: node_modules is missing. Run `npm ci` first.');
      process.exit(1);
    }
    const problems = staleInstalledPackages(readJson('package-lock.json') ?? {}, installed);
    if (problems.length > 0) {
      console.error('error: node_modules does not match package-lock.json. Run `npm ci` first.');
      for (const problem of problems.slice(0, 10)) console.error(`  ${problem}`);
      if (problems.length > 10) console.error(`  ...and ${problems.length - 10} more`);
      process.exit(1);
    }
  }

  const durations = [];
  for (const step of steps) {
    console.log(`\n==> ${step.name}: ${step.command} ${step.args.join(' ')}`);
    const started = Date.now();
    const result = spawnSync(step.command, step.args, { stdio: 'inherit' });
    durations.push(`${step.name} (${((Date.now() - started) / 1000).toFixed(1)}s)`);
    if (result.error) {
      console.error(`error: could not run ${step.command}: ${result.error.message}`);
      process.exit(1);
    }
    if (result.status !== 0) {
      console.error(`\nFAILED: ${step.name} (exit code ${result.status ?? 1})`);
      process.exit(result.status ?? 1);
    }
  }
  console.log(`\nAll ${steps.length} checks passed: ${durations.join(', ')}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  main();
}
