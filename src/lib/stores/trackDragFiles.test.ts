import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { QueryClient } from '@tanstack/svelte-query';

vi.mock('#lib/bindings.js', () => ({ commands: { attachFilesToDrag: vi.fn(async () => null) } }));
vi.mock('#lib/utils/trackDrag.js', () => ({
  readDraggedTracks: vi.fn((event: { dragged?: DraggedTracks }) => event.dragged ?? null),
  resolveDraggedTrackIds: vi.fn(async (_: QueryClient, dragged: DraggedTracks) =>
    dragged.kind === 'tracks' ? dragged.trackIds : []
  )
}));

import { commands } from '#lib/bindings.js';
import { resolveDraggedTrackIds, type DraggedTracks } from '#lib/utils/trackDrag.js';
import { watchTrackDrag } from './trackDragFiles.js';

const attach = vi.mocked(commands.attachFilesToDrag);
const tracks = (...trackIds: string[]): DraggedTracks => ({ kind: 'tracks', trackIds });
const album: DraggedTracks = {
  kind: 'group',
  group: { type: 'album', name: 'アルバム', albumArtist: null }
};
let stop: () => void;

/** ドラッグのイベントを送る（`dragged`は、運んでいる曲。曲のドラッグでなければ渡さない） */
function send(type: 'dragstart' | 'dragend', dragged?: DraggedTracks) {
  window.dispatchEvent(Object.assign(new Event(type), { dragged }));
}

/** まとまりの曲の取得を、呼び出し側が終わらせる形にする */
function holdResolving() {
  const { promise, resolve } = Promise.withResolvers<string[]>();
  vi.mocked(resolveDraggedTrackIds).mockReturnValueOnce(promise);
  return resolve;
}

/** 届いているコールバックを、すべて進める */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal('window', new EventTarget());
  stop = watchTrackDrag({} as QueryClient);
});

afterEach(() => {
  stop();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('曲のドラッグを始めると、その順番で曲をRust側へ伝える', async () => {
  send('dragstart', tracks('b', 'a'));
  await settle();
  expect(attach).toHaveBeenCalledExactlyOnceWith(['b', 'a']);
});

it('曲ではないドラッグ（プレイリスト・列など）では、何もしない', async () => {
  send('dragstart');
  await settle();
  expect(attach).not.toHaveBeenCalled();
});

it('まとまりのドラッグは、曲を取得してから伝える（曲がなければ伝えない）', async () => {
  const resolve = holdResolving();
  send('dragstart', album);
  await settle();
  expect(attach).not.toHaveBeenCalled();
  resolve(['a', 'b']);
  await settle();
  expect(attach).toHaveBeenCalledExactlyOnceWith(['a', 'b']);

  send('dragstart', album);
  await settle();
  expect(attach).toHaveBeenCalledOnce();
});

it('取得している間に終わったドラッグの曲は、次のドラッグに入れない', async () => {
  const finishFirst = holdResolving();
  send('dragstart', album);
  send('dragend');
  finishFirst(['old']);
  await settle();
  expect(attach).not.toHaveBeenCalled();

  // `dragend`が届かないまま（ドラッグしていた行が一覧から外れた時）、次のドラッグが始まる
  const finishSecond = holdResolving();
  send('dragstart', album);
  send('dragstart');
  finishSecond(['old']);
  await settle();
  expect(attach).not.toHaveBeenCalled();
});

it('ファイルを入れられなくても、ドラッグは続けられる', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  attach.mockRejectedValueOnce(new Error('failed'));
  send('dragstart', tracks('a'));
  await settle();
  expect(warn).toHaveBeenCalledOnce();
});

it('やめた後は、受け取らない', async () => {
  stop();
  send('dragstart', tracks('a'));
  await settle();
  expect(attach).not.toHaveBeenCalled();
});
