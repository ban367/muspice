import { describe, expect, it } from 'vitest';
import {
  ISSUE_TITLE,
  failedJobs,
  failureSummary,
  findOpenIssue,
  issueBody,
  parseResults
} from './report-audit-failure.mjs';

const bot = { login: 'app/github-actions', is_bot: true };

describe('parseResults / failedJobs', () => {
  it('needsのJSONから、失敗したジョブ（中止を含む）を取り出す', () => {
    const results = parseResults(
      JSON.stringify({
        npm: { result: 'failure' },
        cargo: { result: 'success' },
        other: { result: 'cancelled' },
        skipped: { result: 'skipped' }
      })
    );
    expect(results).toEqual({
      npm: 'failure',
      cargo: 'success',
      other: 'cancelled',
      skipped: 'skipped'
    });
    expect(failedJobs(results)).toEqual(['npm', 'other']);
  });

  it('どれも成功なら空（環境変数がなくても落ちない）', () => {
    expect(failedJobs(parseResults(JSON.stringify({ npm: { result: 'success' } })))).toEqual([]);
    expect(failedJobs(parseResults(undefined))).toEqual([]);
  });
});

describe('findOpenIssue', () => {
  it('ワークフローが立てた、同じ題名のIssueを返す', () => {
    const issues = [
      { number: 1, title: 'ほかのIssue', author: bot },
      { number: 2, title: ISSUE_TITLE, author: bot }
    ];
    expect(findOpenIssue(issues)?.number).toBe(2);
  });

  it('ほかの人が立てた同じ題名のIssueは、対象にしない', () => {
    const issues = [
      { number: 1, title: ISSUE_TITLE, author: { login: 'someone', is_bot: false } },
      { number: 2, title: ISSUE_TITLE }
    ];
    expect(findOpenIssue(issues)).toBeNull();
  });
});

describe('issueBody / failureSummary', () => {
  it('失敗したジョブと、実行のログの場所を書く', () => {
    const url = 'https://github.com/o/r/actions/runs/1';
    expect(failureSummary(['npm', 'cargo'], url)).toBe(
      `失敗したジョブ: \`npm\`、\`cargo\`（[実行のログ](${url})）`
    );
    const body = issueBody(['npm'], url);
    expect(body).toContain('失敗したジョブ: `npm`');
    expect(body).toContain(url);
    expect(body).toContain('- [ ] 監査が通ったら、このIssueを閉じる');
  });
});
