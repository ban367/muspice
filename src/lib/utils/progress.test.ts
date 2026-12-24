import { describe, expect, it } from 'vitest';
import { progressPercent } from './progress.js';

describe('progressPercent', () => {
  it.each([
    [0, 10, 0],
    [1, 3, 33],
    [2, 3, 67],
    [10, 10, 100],
    // 全体の数が分からない間は0
    [5, 0, 0],
    [0, 0, 0],
    // 全体を超えても100、負の数は0
    [12, 10, 100],
    [-1, 10, 0]
  ])('%i / %i → %i%%', (current, total, expected) => {
    expect(progressPercent(current, total)).toBe(expected);
  });
});
