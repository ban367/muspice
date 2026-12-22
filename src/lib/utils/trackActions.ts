/**
 * 選んだ曲への操作（どの操作ができるかと、その実行）
 *
 * 右クリックのメニュー（`ContextMenu`）・メニューバーの「曲」（`menuCommands`）・右サイドバーのパネルが、
 * ここを呼ぶ。入口ごとに判定を書くと、見つからない曲・CUEシートの曲の扱いが入口によって変わる
 * （メニューでは「ファイルの場所を指定...」に切り替わるのに、メニューバーではエラーになる、など）。
 */
import { commands } from '#lib/bindings.js';
import type { Track } from '#lib/types/models.js';
import { withErrorToast } from '#lib/queries/shared.js';
import { openTrackEditor } from '#lib/queries/trackEditor.js';
import { convertDialog } from '#lib/stores/convert.svelte.js';
import { showSuccess, showWarning } from '#lib/stores/error.svelte.js';
import { fileOrganizeDialog } from '#lib/stores/fileOrganize.svelte.js';
import { loudnessScanDialog } from '#lib/stores/loudnessScan.svelte.js';
import { tagToolsDialog } from '#lib/stores/tagTools.svelte.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { notifyCueTracksSkipped, rewritableTracks } from './cueTracks.js';

/**
 * 曲のファイルの場所への操作
 *
 * - `show`: ファイルの場所を開く（Finder）
 * - `locate`: 見つからない曲の、ファイルの場所を指定する（ADR-117）
 * - `unavailable`: 見つからないCUEシートの曲（1つのファイルに結び付けられない。「フォルダから探す」で
 *   結び付け直す。ADR-123）
 */
export type FileLocationAction = 'show' | 'locate' | 'unavailable';

/** 曲の状態から、ファイルの場所への操作を決める */
export function fileLocationAction(track: Pick<Track, 'isMissing' | 'cue'>): FileLocationAction {
  if (!track.isMissing) return 'show';
  return track.cue ? 'unavailable' : 'locate';
}

/** ファイルの場所への操作の、項目・ボタンの名前 */
export function fileLocationLabel(track: Pick<Track, 'isMissing' | 'cue'>): string {
  return fileLocationAction(track) === 'show'
    ? m.contextMenu.showInFolder
    : m.contextMenu.locateFile;
}

/**
 * 曲のファイルの場所への操作を実行する（失敗は、トーストで知らせる）
 *
 * 見つからない曲は、ファイルを選ぶダイアログで場所を指定する。見つからないCUEシートの曲は、
 * できない理由を知らせる。
 */
export async function runFileLocationAction(track: Pick<Track, 'id' | 'isMissing' | 'cue'>) {
  switch (fileLocationAction(track)) {
    case 'show':
      await withErrorToast(m.operations.showInFolder, () => commands.showInFolder(track.id)).catch(
        () => {
          // トーストで知らせ済み
        }
      );
      break;
    case 'locate': {
      const located = await withErrorToast(m.operations.locateTrackFile, () =>
        commands.locateTrackFile(track.id)
      ).catch(() => null);
      // ファイルを選ばずに閉じた時はnull
      if (located) showSuccess(m.library.locatedFile);
      break;
    }
    case 'unavailable':
      showWarning(m.contextMenu.locateUnavailableForCue);
      break;
  }
}

/** ファイルを書き換える操作の画面（CUEシートの曲は対応していない。ADR-123） */
const REWRITE_DIALOGS = {
  tagTools: tagToolsDialog,
  fileOrganize: fileOrganizeDialog,
  convert: convertDialog,
  loudnessScan: loudnessScanDialog
};

export type RewriteDialog = keyof typeof REWRITE_DIALOGS;

/** 選んだ曲に、ファイルを書き換える操作（編集・タグの一括ツール・整理・変換・音量の解析）ができるか */
export function canRewrite(selected: readonly Pick<Track, 'cue'>[]): boolean {
  return rewritableTracks(selected).length > 0;
}

/**
 * ファイルを書き換える操作の画面を開く（CUEシートの曲を除き、除いた数を知らせる。ADR-152）
 *
 * 選んだ曲がすべてCUEシートの曲の時は、開かずに、理由を知らせる。
 */
export function openRewriteDialog(dialog: RewriteDialog, selected: readonly Track[]): void {
  const tracks = rewritableTracks(selected);
  if (tracks.length === 0) {
    if (selected.length > 0) showWarning(m.contextMenu.cueTracksUnsupported);
    return;
  }
  REWRITE_DIALOGS[dialog].open(tracks);
  notifyCueTracksSkipped(selected.length, tracks.length);
}

/**
 * 選んだ曲（一覧の順）の、曲の情報の編集画面を開く（別のウィンドウ。失敗は、トーストで知らせる）
 *
 * CUEシートの曲は除き、除いた数を知らせる。選んだ曲がすべてCUEシートの曲の時は、開かずに、理由を知らせる。
 * @param listTracks - 開いた一覧の曲の並び（1曲の編集で、編集画面から前後の曲へ移るのに使う。ADR-119）
 */
export async function editTracks(
  selected: readonly Track[],
  listTracks: readonly Track[] = []
): Promise<void> {
  if (selected.length === 0) return;
  const tracks = rewritableTracks(selected);
  if (tracks.length === 0) {
    showWarning(m.trackInfo.editUnavailableForCue);
    return;
  }
  await openTrackEditor(
    tracks.map((track) => track.id),
    // 前後の曲へ移る時も、編集できないCUEシートの曲は飛ばす
    rewritableTracks(listTracks).map((track) => track.id)
  )
    .then(() => notifyCueTracksSkipped(selected.length, tracks.length))
    .catch(() => {
      // トーストで知らせ済み
    });
}
