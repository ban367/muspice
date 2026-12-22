import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { STEPS, nodeVersionNotice, selectSteps, staleInstalledPackages } from './verify.mjs';

describe('selectSteps', () => {
  it('引数がなければ、すべてのチェックを流す', () => {
    expect(selectSteps([])).toEqual(STEPS);
  });

  it('フロントエンドだけ・Rustだけを選べる', () => {
    expect(selectSteps(['--frontend']).every((step) => step.group === 'frontend')).toBe(true);
    expect(selectSteps(['--backend']).every((step) => step.group === 'backend')).toBe(true);
    expect(selectSteps(['--frontend', '--backend'])).toEqual(STEPS);
  });
});

describe('STEPS', () => {
  it('CIのコマンドと同じものを流す（CIを変えたら、ここも変える）', () => {
    const ci = readFileSync('.github/workflows/ci.yml', 'utf8');
    for (const step of STEPS) {
      // bindingsの差分は、CIではシェルの中で確かめている
      if (step.command === 'git') continue;
      expect(ci, step.name).toContain(`run: ${step.command} ${step.args.join(' ')}\n`);
    }
  });
});

describe('staleInstalledPackages', () => {
  const lock = {
    packages: {
      'node_modules/vitest': { version: '5.1.1' },
      'node_modules/a/node_modules/b': { version: '2.0.0' },
      'node_modules/@rollup/rollup-linux-x64-gnu': { version: '4.0.0' }
    }
  };

  it('入っている依存が、lockfileと同じなら空', () => {
    const installed = {
      packages: {
        'node_modules/vitest': { version: '5.1.1' },
        'node_modules/a/node_modules/b': { version: '2.0.0' }
      }
    };
    // ほかのOS向けの依存は、入っていなくてよい
    expect(staleInstalledPackages(lock, installed)).toEqual([]);
  });

  it('版が違うもの・lockfileにないものを挙げる', () => {
    const installed = {
      packages: {
        'node_modules/vitest': { version: '5.0.5' },
        'node_modules/gone': { version: '1.0.0' }
      }
    };
    expect(staleInstalledPackages(lock, installed)).toEqual([
      'vitest: installed 5.0.5, package-lock.json has 5.1.1',
      'gone: installed 1.0.0, not in package-lock.json'
    ]);
  });
});

describe('nodeVersionNotice', () => {
  it('同じ版なら、何も知らせない', () => {
    expect(nodeVersionNotice('26.13.1', '26.13.1\n')).toBeNull();
    expect(nodeVersionNotice('26.13.1', 'v26.13.1')).toBeNull();
  });

  it('違う版なら、両方の版を知らせる', () => {
    expect(nodeVersionNotice('22.16.0', '26.13.1\n')).toContain('22.16.0');
    expect(nodeVersionNotice('22.16.0', '26.13.1\n')).toContain('26.13.1');
  });
});
