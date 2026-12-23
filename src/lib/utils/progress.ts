/**
 * 進み具合の割合（0〜100の整数）
 *
 * 全体の数が分からない間（0以下）は0。数え方のずれで全体を超えても、100を超えない。
 */
export function progressPercent(current: number, total: number): number {
  if (!(total > 0)) return 0;
  return Math.round(Math.min(Math.max(current / total, 0), 1) * 100);
}
