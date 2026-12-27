/**
 * 曲のドラッグに、曲のファイルを入れる（ウィンドウの外へ落とせるようにする。macOS。ADR-191）
 *
 * ドラッグは画面（`trackDrag.ts`）が始め、アプリの中では、これまでどおり曲のID・まとまりを運ぶ。
 * ファイルは画面からは渡せないため、曲のIDをRust側へ伝え、Rust側がOSのドラッグに入れる。
 */

import type { QueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import {
  readDraggedTracks,
  resolveDraggedTrackIds,
  type DraggedTracks
} from '#lib/utils/trackDrag.js';

/** 曲のドラッグを見張り始める（メインウィンドウのレイアウトで1回呼ぶ。戻り値で終える） */
export function watchTrackDrag(queryClient: QueryClient): () => void {
  /** 今のドラッグの番号（始まりと終わりに進める） */
  let current = 0;

  async function attachFiles(dragged: DraggedTracks) {
    const drag = current;
    try {
      const trackIds = await resolveDraggedTrackIds(queryClient, dragged);
      // まとまりの曲を取得している間に終わったドラッグの曲を、次のドラッグに入れない
      if (drag !== current || trackIds.length === 0) return;
      await commands.attachFilesToDrag(trackIds);
    } catch (error) {
      // アプリの中へのドラッグは、ファイルがなくても続けられるため、知らせない
      console.warn('Failed to attach files to the drag:', error);
    }
  }

  const handleDragStart = (event: DragEvent) => {
    current += 1;
    const dragged = readDraggedTracks(event);
    if (dragged) void attachFiles(dragged);
  };
  const handleDragEnd = () => {
    current += 1;
  };

  // 一覧の項目が`dragstart`でデータを入れた後に、ここへ届く
  window.addEventListener('dragstart', handleDragStart);
  window.addEventListener('dragend', handleDragEnd);
  return () => {
    window.removeEventListener('dragstart', handleDragStart);
    window.removeEventListener('dragend', handleDragEnd);
  };
}
