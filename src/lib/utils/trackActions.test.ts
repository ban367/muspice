import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Track } from '#lib/types/models.js';

vi.mock('#lib/bindings.js', () => ({
  // エラーの文の変換（`toErrorMessage`）が読む、英語でも理由を出す文の一覧
  TRANSLATABLE_ERRORS: {},
  commands: {
    showInFolder: vi.fn(async () => null),
    locateTrackFile: vi.fn(async () => null),
    setRating: vi.fn(async (trackIds: string[]) => ({
      updatedTrackIds: trackIds,
      failedTracks: []
    })),
    logFrontendMessage: vi.fn(async () => {})
  },
  events: {}
}));

vi.mock('#lib/queries/trackEditor.js', () => ({
  openTrackEditor: vi.fn(async () => {})
}));

import { QueryClient } from '@tanstack/svelte-query';
import { commands } from '#lib/bindings.js';
import { queryKeys } from '#lib/queries/keys.js';
import { openTrackEditor } from '#lib/queries/trackEditor.js';
import { convertDialog } from '#lib/stores/convert.svelte.js';
import { notifications } from '#lib/stores/error.svelte.js';
import { fileOrganizeDialog } from '#lib/stores/fileOrganize.svelte.js';
import { loudnessScanDialog } from '#lib/stores/loudnessScan.svelte.js';
import { ratingFailuresDialog } from '#lib/stores/ratingFailures.svelte.js';
import { tagToolsDialog } from '#lib/stores/tagTools.svelte.js';
import {
  canRewrite,
  editTracks,
  fileLocationAction,
  fileLocationLabel,
  openRewriteDialog,
  rateTracks,
  runFileLocationAction
} from './trackActions.js';

/** 曲の状態（ふつうの曲・見つからない曲・CUEシートの曲・見つからないCUEシートの曲） */
const plain = (id = 'p') => ({ id, isMissing: false, cue: null }) as Track;
const missing = (id = 'm') => ({ id, isMissing: true, cue: null }) as Track;
const cue = (id = 'c') => ({ id, isMissing: false, cue: { source: '/music/a.flac' } }) as Track;
const missingCue = (id = 'x') =>
  ({ id, isMissing: true, cue: { source: '/music/a.flac' } }) as Track;

const messages = () => notifications.items.map((item) => item.message);

beforeEach(() => {
  vi.clearAllMocks();
  notifications.clear();
  for (const dialog of [tagToolsDialog, fileOrganizeDialog, convertDialog, loudnessScanDialog]) {
    dialog.close();
  }
  while (ratingFailuresDialog.current) ratingFailuresDialog.close();
});

describe('ファイルの場所への操作', () => {
  it.each([
    ['ふつうの曲', plain(), 'show', 'ファイルの場所を開く'],
    ['CUEシートの曲', cue(), 'show', 'ファイルの場所を開く'],
    ['見つからない曲', missing(), 'locate', 'ファイルの場所を指定...'],
    ['見つからないCUEシートの曲', missingCue(), 'unavailable', 'ファイルの場所を指定...']
  ] as const)('%s', (_name, track, action, label) => {
    expect(fileLocationAction(track)).toBe(action);
    expect(fileLocationLabel(track)).toBe(label);
  });

  it('ある曲は、ファイルの場所を開く', async () => {
    await runFileLocationAction(plain('p1'));
    expect(commands.showInFolder).toHaveBeenCalledWith('p1');
    expect(commands.locateTrackFile).not.toHaveBeenCalled();
  });

  it('見つからない曲は、場所を指定する（開こうとしてエラーにしない）', async () => {
    vi.mocked(commands.locateTrackFile).mockResolvedValueOnce(plain('m1'));
    await runFileLocationAction(missing('m1'));
    expect(commands.locateTrackFile).toHaveBeenCalledWith('m1');
    expect(commands.showInFolder).not.toHaveBeenCalled();
    expect(messages()).toEqual(['ファイルの場所を変えました']);

    // ファイルを選ばずに閉じた時は、何も知らせない
    notifications.clear();
    await runFileLocationAction(missing('m1'));
    expect(messages()).toEqual([]);
  });

  it('見つからないCUEシートの曲は、コマンドを呼ばずに理由を知らせる', async () => {
    await runFileLocationAction(missingCue());
    expect(commands.showInFolder).not.toHaveBeenCalled();
    expect(commands.locateTrackFile).not.toHaveBeenCalled();
    expect(notifications.items.map((item) => item.type)).toEqual(['warning']);
  });

  it('失敗は、トーストで知らせて、投げない', async () => {
    vi.mocked(commands.showInFolder).mockRejectedValueOnce({ code: 'IO', message: 'x' });
    await expect(runFileLocationAction(plain())).resolves.toBeUndefined();
    expect(notifications.items.map((item) => item.type)).toEqual(['error']);
  });
});

describe('ファイルを書き換える操作', () => {
  it.each([
    ['ふつうの曲だけ', [plain('a'), plain('b')], true],
    ['CUEシートの曲が混ざる', [plain('a'), cue('c')], true],
    ['CUEシートの曲だけ', [cue('c'), cue('d')], false],
    ['選んでいない', [], false]
  ] as const)('%s', (_name, selected, expected) => {
    expect(canRewrite(selected)).toBe(expected);
  });

  it.each([
    ['tagTools', tagToolsDialog],
    ['fileOrganize', fileOrganizeDialog],
    ['convert', convertDialog],
    ['loudnessScan', loudnessScanDialog]
  ] as const)('%s は、CUEシートの曲を除いて開き、除いた数を知らせる', (name, dialog) => {
    openRewriteDialog(name, [plain('a'), cue('c'), plain('b')]);
    expect(dialog.tracks?.map((track) => track.id)).toEqual(['a', 'b']);
    expect(messages()).toEqual(['CUEシートの曲（1曲）は、対応していないため除きました']);
  });

  it('混ざっていなければ、何も知らせない', () => {
    openRewriteDialog('tagTools', [plain('a')]);
    expect(tagToolsDialog.tracks).toHaveLength(1);
    expect(messages()).toEqual([]);
  });

  it('CUEシートの曲だけなら、開かずに理由を知らせる', () => {
    openRewriteDialog('convert', [cue('c')]);
    expect(convertDialog.tracks).toBeNull();
    expect(messages()).toEqual(['CUEシートの曲では使えません']);
  });
});

describe('曲の情報の編集', () => {
  it('CUEシートの曲を除いて開き、前後の曲へ移る並びからも除く', async () => {
    const list = [plain('a'), cue('c'), plain('b')];
    await editTracks([plain('a'), cue('c')], list);
    expect(openTrackEditor).toHaveBeenCalledWith(['a'], ['a', 'b']);
    expect(messages()).toEqual(['CUEシートの曲（1曲）は、対応していないため除きました']);
  });

  it('CUEシートの曲だけなら、開かずに理由を知らせる', async () => {
    await editTracks([cue('c')]);
    expect(openTrackEditor).not.toHaveBeenCalled();
    expect(messages()).toEqual(['CUEシートの曲は、曲の情報を編集できません']);
  });

  it('選んでいなければ、何もしない', async () => {
    await editTracks([]);
    expect(openTrackEditor).not.toHaveBeenCalled();
    expect(messages()).toEqual([]);
  });

  it('開けなかった時は、除いた数を知らせない（失敗は、開く側がトーストで知らせる）', async () => {
    vi.mocked(openTrackEditor).mockRejectedValueOnce(new Error('x'));
    await editTracks([plain('a'), cue('c')]);
    expect(messages()).toEqual([]);
  });
});

describe('評価', () => {
  const rated = (id: string, rating = 0) =>
    ({ id, rating, filePath: `/music/${id}.flac`, cue: null }) as Track;

  /** 全曲の一覧を持つキャッシュと、その評価（取り直しは、呼び出しの数で確かめる） */
  function setup(tracks: Track[]) {
    const queryClient = new QueryClient();
    queryClient.setQueryData(queryKeys.tracks.list, tracks);
    const invalidate = vi.spyOn(queryClient, 'invalidateQueries');
    const ratings = () =>
      queryClient.getQueryData<Track[]>(queryKeys.tracks.list)?.map((track) => track.rating);
    return { queryClient, invalidate, ratings };
  }

  it('選んだ曲すべてに1回のコマンドで付け、キャッシュを書き換えて、曲数を知らせる', async () => {
    const tracks = [rated('a'), rated('b', 2), rated('c')];
    const { queryClient, invalidate, ratings } = setup(tracks);

    await rateTracks(queryClient, [tracks[0], tracks[1]], 8);

    expect(commands.setRating).toHaveBeenCalledExactlyOnceWith(['a', 'b'], 8);
    expect(ratings()).toEqual([8, 8, 0]);
    // 曲の一覧は取り直さない（デバイスの同期の見通しだけを取り直す）
    expect(invalidate.mock.calls.map(([filter]) => filter?.queryKey)).toEqual([
      queryKeys.syncSelectionSummaries
    ]);
    expect(messages()).toEqual(['2曲の評価を変更しました']);
    expect(ratingFailuresDialog.current).toBeNull();
  });

  it('1曲の時は、星を押した時と同じく、知らせない', async () => {
    const { queryClient, ratings } = setup([rated('a', 6)]);
    await rateTracks(queryClient, [rated('a', 6)], 0);
    expect(ratings()).toEqual([0]);
    expect(messages()).toEqual([]);
  });

  it('付けられなかった曲は、評価を変えずに、曲と理由の一覧を出す', async () => {
    vi.mocked(commands.setRating).mockResolvedValueOnce({
      updatedTrackIds: ['a'],
      failedTracks: [
        {
          trackId: 'b',
          error: { code: 'NOT_FOUND', message: 'ファイルが見つかりません' },
          currentRating: null
        }
      ]
    });
    const tracks = [rated('a'), rated('b', 2)];
    const { queryClient, ratings } = setup(tracks);

    await rateTracks(queryClient, tracks, 10);

    expect(ratings()).toEqual([10, 2]);
    expect(ratingFailuresDialog.current).toEqual({
      summary: '1曲の評価を変更しました（1曲は変更に失敗）',
      errors: ['/music/b.flac: ファイルが見つかりません']
    });
    expect(messages()).toEqual([]);
  });

  it('付け直しに失敗した曲は、先に付けていた処理が書いた評価へ書き換える', async () => {
    const error = { code: 'NOT_FOUND', message: 'x' } as const;
    vi.mocked(commands.setRating).mockResolvedValueOnce({
      updatedTrackIds: ['a'],
      failedTracks: [
        { trackId: 'b', error, currentRating: 6 },
        { trackId: 'c', error, currentRating: 10 },
        { trackId: 'd', error, currentRating: null }
      ]
    });
    const tracks = [rated('a'), rated('b', 2), rated('c', 2), rated('d', 2)];
    const { queryClient, ratings } = setup(tracks);

    await rateTracks(queryClient, tracks, 10);

    expect(ratings()).toEqual([10, 6, 10, 2]);
  });

  it('ほかの結果を出している間に失敗した分は、閉じた後に出す', async () => {
    const error = { code: 'NOT_FOUND', message: 'x' } as const;
    vi.mocked(commands.setRating)
      .mockResolvedValueOnce({
        updatedTrackIds: [],
        failedTracks: [{ trackId: 'a', error, currentRating: null }]
      })
      .mockResolvedValueOnce({
        updatedTrackIds: [],
        failedTracks: [{ trackId: 'b', error, currentRating: null }]
      });
    const { queryClient, invalidate } = setup([]);

    await rateTracks(queryClient, [rated('a')], 2);
    await rateTracks(queryClient, [rated('b')], 2);

    expect(ratingFailuresDialog.current).toEqual({
      summary: '評価の変更に失敗しました',
      errors: ['/music/a.flac: x']
    });
    ratingFailuresDialog.close();
    expect(ratingFailuresDialog.current?.errors).toEqual(['/music/b.flac: x']);
    ratingFailuresDialog.close();
    expect(ratingFailuresDialog.current).toBeNull();
    // 1曲も変わらなければ、何も取り直さない
    expect(invalidate).not.toHaveBeenCalled();
  });

  it('コマンドそのものの失敗は、トーストで知らせて、投げない', async () => {
    vi.mocked(commands.setRating).mockRejectedValueOnce({ code: 'DATABASE', message: 'x' });
    const { queryClient, ratings } = setup([rated('a', 4)]);
    await expect(rateTracks(queryClient, [rated('a', 4)], 2)).resolves.toBeUndefined();
    expect(ratings()).toEqual([4]);
    expect(notifications.items.map((item) => item.type)).toEqual(['error']);
  });

  it('選んでいなければ、何もしない', async () => {
    await rateTracks(new QueryClient(), [], 2);
    expect(commands.setRating).not.toHaveBeenCalled();
  });
});
