/**
 * デバイス側で変えられたタグの一覧（デバイスのページの「同期」タブ。ADR-195）の表示用のユーティリティ
 */
import type { DeviceTagDifference, TagField } from '#lib/types/models.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { formatRatingStars } from './rating.js';

/** 違う項目の1行（値がなければnull） */
export interface TagDifferenceRow {
  field: TagField | 'rating';
  library: string | null;
  device: string | null;
}

/** 曲の違う項目を、表示する値にして並べる（評価は最後に、星の文字で出す） */
export function tagDifferenceRows(
  difference: Pick<DeviceTagDifference, 'fields' | 'rating'>
): TagDifferenceRow[] {
  const { fields, rating } = difference;
  const rows: TagDifferenceRow[] = fields.map(({ field, library, device }) => {
    // コンピレーションの印は、値（`1`）のままでは意味が伝わらない
    const display = (value: string | null) =>
      field === 'compilation' && value !== null ? m.devices.tagDifferences.on : value;
    return { field, library: display(library), device: display(device) };
  });
  if (rating) {
    rows.push({
      field: 'rating',
      library: formatRatingStars(rating.library) || null,
      device: formatRatingStars(rating.device) || null
    });
  }
  return rows;
}

/** 一覧に出す曲名（タイトルのない曲は、デバイス上のファイル名） */
export function tagDifferenceTitle(
  difference: Pick<DeviceTagDifference, 'title' | 'devicePath'>
): string {
  return (
    difference.title || difference.devicePath.slice(difference.devicePath.lastIndexOf('/') + 1)
  );
}

/**
 * 2つの曲の間の曲（両端も含む）のID。Shift+クリックで、チェックをまとめて付け外しする範囲
 *
 * 起点がない・一覧にない時は、クリックした曲だけにする。
 */
export function trackIdsBetween(
  differences: readonly { trackId: string }[],
  anchorId: string | null,
  trackId: string
): string[] {
  const target = differences.findIndex((difference) => difference.trackId === trackId);
  const anchor = differences.findIndex((difference) => difference.trackId === anchorId);
  if (target === -1 || anchor === -1) return [trackId];
  return differences
    .slice(Math.min(anchor, target), Math.max(anchor, target) + 1)
    .map((difference) => difference.trackId);
}
