// ワークフローがIssueを立てる時の共通の処理（`check-node-version.mjs`・`report-audit-failure.mjs`）
//
// 依存のパッケージを使わない（`npm ci`をせずに動かす）。

import { spawnSync } from 'node:child_process';

/**
 * ghコマンドを実行して、標準出力を返す
 * @param {string[]} args
 */
export function gh(args) {
  const result = spawnSync('gh', args, { encoding: 'utf8' });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`gh ${args.slice(0, 2).join(' ')} failed: ${result.stderr}`);
  }
  return result.stdout;
}

/**
 * GitHub Actions（`GITHUB_TOKEN`）が立てたIssueか
 *
 * `gh issue list --json author`は、Actionsのボットを`{ login: 'app/github-actions', is_bot: true }`と
 * 返す。公開のリポジトリでは誰でもIssueを立てられるため、ワークフローが自分で書き換える・追跡済みと
 * みなすIssueは、作者で絞る（題名だけで選ぶと、他人のIssueを書き換える）。
 * @param {{ author?: { login?: string, is_bot?: boolean } }} issue
 */
export function isWorkflowIssue(issue) {
  return issue.author?.is_bot === true && issue.author.login === 'app/github-actions';
}
