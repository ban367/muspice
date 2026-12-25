/**
 * バー（再生位置・音量）の上のポインタの位置を、0〜1の割合に変換する
 * @param bar - バーの要素
 * @param clientX - ポインタの位置（ウィンドウの左端から）
 * @returns 左端を0、右端を1とする割合（バーの外は、近い方の端）
 */
export function ratioAt(bar: Pick<HTMLElement, 'getBoundingClientRect'>, clientX: number): number {
  const { left, width } = bar.getBoundingClientRect();
  if (width <= 0) return 0;
  return Math.max(0, Math.min((clientX - left) / width, 1));
}
