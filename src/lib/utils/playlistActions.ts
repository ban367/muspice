/**
 * プレイリスト・オートプレイリストへの操作（サイドバーのメニューと、それぞれのページが呼ぶ）
 *
 * 入口ごとに書くと、確認の文や、消した後の動きが入口によって変わる（ページから消すと一覧へ移るのに、
 * 開いているプレイリストをサイドバーのメニューから消すと、「見つかりません」の画面が残る、など）。
 */
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { confirmDestructive } from '#lib/utils/dialog.svelte.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** 消す対象（名前は、確認の文に出す） */
interface DeleteTarget {
  id: string;
  name: string;
}

/** 今、そのプレイリスト（`playlists/<id>`・`smart-playlists/<id>`）のページを開いているか */
function isViewing(route: 'playlists' | 'smart-playlists', id: string): boolean {
  return page.url.pathname === resolve(`${route}/${id}`);
}

/**
 * 確かめてから消し、消したもののページを開いていたら、プレイリストの一覧へ移る
 *
 * @param remove - 消す処理（ミューテーション。失敗は、そちらがトーストで知らせる）
 * @returns 消したか（やめた・失敗した時はfalse）
 */
async function confirmAndDelete(
  route: 'playlists' | 'smart-playlists',
  target: DeleteTarget,
  message: string,
  remove: (id: string) => Promise<unknown>
): Promise<boolean> {
  if (!(await confirmDestructive(message, m.common.delete))) return false;
  try {
    await remove(target.id);
  } catch {
    // トーストで知らせ済み
    return false;
  }
  if (isViewing(route, target.id)) await goto(resolve('playlists'));
  return true;
}

/** プレイリストを、確かめてから消す（開いているプレイリストなら、一覧へ移る） */
export function deletePlaylistWithConfirm(
  playlist: DeleteTarget,
  remove: (id: string) => Promise<unknown>
): Promise<boolean> {
  return confirmAndDelete('playlists', playlist, m.playlists.confirmDelete(playlist.name), remove);
}

/** オートプレイリストを、確かめてから消す（開いているオートプレイリストなら、一覧へ移る） */
export function deleteSmartPlaylistWithConfirm(
  smartPlaylist: DeleteTarget,
  remove: (id: string) => Promise<unknown>
): Promise<boolean> {
  return confirmAndDelete(
    'smart-playlists',
    smartPlaylist,
    m.smartPlaylist.confirmDelete(smartPlaylist.name),
    remove
  );
}
