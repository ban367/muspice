// 定期の脆弱性の監査（`.github/workflows/audit.yml`）が失敗した時に、Issueで知らせる
//
// 定期の実行の失敗は、Actionsの一覧を見ないと気づけない（PRの失敗は、PRのチェックで分かる）。失敗が
// 続くと、新しく公開されたアドバイザリが埋もれるため、Issueを立てる（Node.jsの版の確認と同じ形）。
// 知らせるIssueが開いていれば、新しく立てずにコメントを足す。直ったら、人が閉じる。
//
// 依存のパッケージを使わない（`npm ci`をせずに動かす）。

import { pathToFileURL } from 'node:url';
import { gh, isWorkflowIssue } from './github-issues.mjs';

/** Issueの題名 */
export const ISSUE_TITLE = '依存の脆弱性の監査（Security Audit）が失敗しています';

/** ジョブの結果（`needs.<job>.result`）を、失敗として知らせるか */
const isFailure = (result) => result !== 'success' && result !== 'skipped';

/**
 * 失敗したジョブの名前
 * @param {Record<string, string>} results - ジョブの名前 → 結果（`success`・`failure`・`cancelled`・`skipped`）
 */
export function failedJobs(results) {
  return Object.entries(results)
    .filter(([, result]) => isFailure(result))
    .map(([name]) => name);
}

/**
 * 開いているIssueから、このスクリプトが立てたIssueを探す（ワークフローが立てたものだけ）
 * @param {{ number: number, title: string, author?: { login?: string, is_bot?: boolean } }[]} issues
 */
export function findOpenIssue(issues) {
  return issues.find((issue) => isWorkflowIssue(issue) && issue.title === ISSUE_TITLE) ?? null;
}

/**
 * 失敗した実行の説明（Issueの本文と、続けて失敗した時のコメントの先頭）
 * @param {string[]} failed - 失敗したジョブの名前
 * @param {string} runUrl - 実行のページ
 */
export function failureSummary(failed, runUrl) {
  return `失敗したジョブ: ${failed.map((name) => `\`${name}\``).join('、')}（[実行のログ](${runUrl})）`;
}

/**
 * Issueの本文
 * @param {string[]} failed
 * @param {string} runUrl
 */
export function issueBody(failed, runUrl) {
  return [
    '## 概要',
    '',
    '定期の脆弱性の監査（`.github/workflows/audit.yml`）が失敗しました。',
    '',
    failureSummary(failed, runUrl),
    '',
    'このIssueは、`scripts/report-audit-failure.mjs` が立てたものです。失敗が続く間は、実行ごとにコメントを足します。',
    '',
    '## 作業内容',
    '',
    '- [ ] ログで、該当するアドバイザリ・yankedの版を確かめる',
    '- [ ] 直した版へ上げる（Dependabotの PR を通す。間接の依存は、lockfileを上げるか `package.json` の `overrides` を使う）',
    '- [ ] 上げられないものは、理由と解消条件を添えて受容する（`docs/design/non-functional.md` の表・`audit.yml` の `--ignore`・`scripts/npm-audit.mjs` の `ACCEPTED_ADVISORIES`）',
    '- [ ] 監査が通ったら、このIssueを閉じる'
  ].join('\n');
}

/**
 * 環境変数から、ジョブの結果を読む（`AUDIT_RESULTS`は`needs`のJSON: `{ "npm": { "result": "failure" }, … }`）
 * @param {string | undefined} json
 * @returns {Record<string, string>}
 */
export function parseResults(json) {
  const needs = JSON.parse(json ?? '{}');
  return Object.fromEntries(
    Object.entries(needs).map(([name, job]) => [name, String(job?.result ?? 'unknown')])
  );
}

function main() {
  const failed = failedJobs(parseResults(process.env.AUDIT_RESULTS));
  if (failed.length === 0) {
    console.log('No failed audit job');
    return;
  }
  const runUrl = process.env.RUN_URL ?? '';
  const issues = JSON.parse(
    gh(['issue', 'list', '--state', 'open', '--limit', '200', '--json', 'number,title,author'])
  );
  const existing = findOpenIssue(issues);
  if (existing) {
    gh([
      'issue',
      'comment',
      String(existing.number),
      '--body',
      `まだ失敗しています。${failureSummary(failed, runUrl)}`
    ]);
    console.log(`Commented on issue #${existing.number}`);
    return;
  }
  const args = [
    'issue',
    'create',
    '--title',
    ISSUE_TITLE,
    '--body',
    issueBody(failed, runUrl),
    '--label',
    'dependencies'
  ];
  if (process.env.ISSUE_ASSIGNEE) args.push('--assignee', process.env.ISSUE_ASSIGNEE);
  console.log(`Created issue: ${gh(args).trim()}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  main();
}
