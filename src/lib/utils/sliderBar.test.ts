import { describe, expect, it } from 'vitest';
import { ratioAt } from './sliderBar.js';

/** 左端が100、幅が`width`のバー */
const bar = (width: number) => ({
  getBoundingClientRect: () => ({ left: 100, width }) as DOMRect
});

describe('ratioAt', () => {
  it('左端を0、右端を1とする割合を返す', () => {
    expect(ratioAt(bar(200), 100)).toBe(0);
    expect(ratioAt(bar(200), 150)).toBe(0.25);
    expect(ratioAt(bar(200), 300)).toBe(1);
  });

  it('バーの外では、近い方の端になる', () => {
    expect(ratioAt(bar(200), 20)).toBe(0);
    expect(ratioAt(bar(200), 999)).toBe(1);
  });

  it('幅がないバーでは0を返す（割り算の結果を使わない）', () => {
    expect(ratioAt(bar(0), 100)).toBe(0);
  });
});
