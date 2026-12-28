/**
 * 選んだ曲への操作（どの操作ができるかと、その実行）
 *
 * 右クリックのメニュー（`ContextMenu`）・メニューバーの「曲」（`menuCommands`）・右サイドバーのパネルが、
 * ここを呼ぶ。入口ごとに判定を書くと、見つからない曲・CUEシートの曲の扱いが入口によって変わる
 * （メニューでは「ファイルの場所を指定...」に切り替わるのに、メニューバーではエラーになる、など）。
 */
import type { QueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import type { Track } from '#lib/types/models.js';
import { withErrorToast } from '#lib/queries/shared.js';
import { openTrackEditor } from '#lib/queries/trackEditor.js';
import { resetPlayCounts, setTracksRating } from '#lib/queries/tracks.js';
import { convertDialog } from '#lib/stores/convert.svelte.js';
import { showSuccess, showWarning } from '#lib/stores/error.svelte.js';
import { fileOrganizeDialog } from '#lib/stores/fileOrganize.svelte.js';
import { loudnessScanDialog } from '#lib/stores/loudnessScan.svelte.js';
import { operationFailuresDialog } from '#lib/stores/operationFailures.svelte.js';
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

/**
 * 選んだ曲（一覧の順）のファイルと曲名を、OSのペーストボードへコピーする（失敗を投げない。ADR-190）
 *
 * Finderに貼るとファイルがコピーされ、文字の欄に貼ると曲名の一覧が入る。見た目では分からない操作の
 * ため、終わったことをトーストで知らせる。見つからない曲は、曲名だけをコピーする。
 */
export async function copyTracks(selected: readonly Pick<Track, 'id'>[]): Promise<void> {
  if (selected.length === 0) return;
  const result = await withErrorToast(m.operations.copyTracks, () =>
    commands.copyTracks(selected.map((track) => track.id))
  ).catch(() => null);
  // トーストで知らせ済み
  if (result === null) return;

  const { copiedCount, missingCount } = result;
  if (missingCount === 0) {
    showSuccess(m.notices.tracksCopied(copiedCount));
  } else if (copiedCount === 0) {
    showWarning(m.notices.onlyTrackNamesCopied);
  } else {
    showWarning(m.notices.tracksPartiallyCopied(copiedCount, missingCount));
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

/**
 * 選んだ曲すべてに、評価を付ける（失敗を投げない。ADR-176）
 *
 * 付けられなかった曲があれば、曲と理由の一覧をダイアログに出す（ADR-143）。2曲以上に付けた時は、
 * 終わったことをトーストで知らせる（評価の列を隠していても分かるように。1曲の時は、星を押した時と
 * 同じく知らせない）。CUEシートの曲にも付けられる（データベースだけに記録する。ADR-123）。
 * @param rating - 評価（半分の星の単位。0は評価を外す）
 */
export async function rateTracks(
  queryClient: QueryClient,
  selected: readonly Pick<Track, 'id' | 'filePath'>[],
  rating: number
): Promise<void> {
  if (selected.length === 0) return;
  const result = await withErrorToast(m.operations.setRating, () =>
    setTracksRating(
      queryClient,
      selected.map((track) => track.id),
      rating
    )
  ).catch(() => null);
  // トーストで知らせ済み
  if (result === null) return;

  const updatedCount = result.updatedTrackIds.length;
  if (result.failedTracks.length > 0) {
    const paths = new Map(selected.map((track) => [track.id, track.filePath]));
    operationFailuresDialog.show({
      title: m.contextMenu.ratingResultTitle,
      summary:
        updatedCount === 0
          ? m.notices.allTracksRatingFailed
          : m.notices.tracksPartiallyRated(updatedCount, result.failedTracks.length),
      errors: result.failedTracks.map(
        ({ trackId, error }) => `${paths.get(trackId) ?? trackId}: ${error.message}`
      )
    });
  } else if (updatedCount > 1) {
    showSuccess(m.notices.tracksRated(updatedCount));
  }
}

/** 選んだ曲に、リセットできる再生の記録（再生回数・スキップ回数・最後に再生した日時）があるか */
export function canResetPlayCounts(
  selected: readonly Pick<Track, 'playCount' | 'skipCount' | 'lastPlayedAt'>[]
): boolean {
  return selected.some(
    (track) => track.playCount > 0 || track.skipCount > 0 || track.lastPlayedAt !== null
  );
}

/**
 * 選んだ曲の再生回数・スキップ回数・最後に再生した日時を、一度も再生していない状態に戻す
 *
 * 確認は出さず、通知の「元に戻す」で戻せるようにする（ADR-183）。失敗は、トーストで知らせる。
 */
export async function resetTrackPlayCounts(
  queryClient: QueryClient,
  selected: readonly Pick<Track, 'id'>[]
): Promise<void> {
  if (selected.length === 0) return;
  await resetPlayCounts(
    queryClient,
    selected.map((track) => track.id)
  );
}
