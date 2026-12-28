import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeTrack as track } from '#lib/testing/factories.js';
import type { Track } from '#lib/types/models.js';

vi.mock('#lib/utils/trackActions.js', () => ({ copyTracks: vi.fn(async () => {}) }));
vi.mock('./menuCommands.js', () => ({
  isMenuBlocked: vi.fn(() => false),
  isEditingField: vi.fn(() => false),
  selectedTracks: vi.fn((): readonly Track[] => [])
}));

import { copyTracks } from '#lib/utils/trackActions.js';
import { isEditingField, isMenuBlocked, selectedTracks } from './menuCommands.js';
import { copySource, watchTrackCopy } from './trackCopy.js';
import { ui } from './ui.svelte.js';

/** 選んでいる文字があるか */
let hasTextSelection: boolean;
/** フォーカスのある要素 */
let focused: { parentElement: object | null } | null;
let stop: () => void;

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  hasTextSelection = false;
  focused = null;
  const target = new EventTarget();
  vi.stubGlobal(
    'document',
    Object.assign(target, { getSelection: () => ({ isCollapsed: !hasTextSelection }) })
  );
  Object.defineProperty(target, 'activeElement', { get: () => focused });
  stop = watchTrackCopy();
});

afterEach(() => {
  stop();
  ui.isNowPlayingOpen = false;
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

/** ページへ`copy`を送る（戻り値は、曲のコピーとして受け取ったか） */
function sendCopy(): boolean {
  const event = new Event('copy', { cancelable: true });
  document.dispatchEvent(event);
  return event.defaultPrevented;
}

const tracks = [track('t1'), track('t2')];

describe('曲のコピー', () => {
  it('選んでいる曲を、イベントが終わってからコピーする', () => {
    vi.mocked(selectedTracks).mockReturnValue(tracks);
    expect(sendCopy()).toBe(true);
    // WebViewがペーストボードを空にした後に書くため、すぐには呼ばない
    expect(copyTracks).not.toHaveBeenCalled();
    vi.runAllTimers();
    expect(copyTracks).toHaveBeenCalledExactlyOnceWith(tracks);
  });

  it.each([
    ['曲を選んでいない', () => vi.mocked(selectedTracks).mockReturnValue([])],
    ['文字を選んでいる', () => (hasTextSelection = true)],
    ['入力欄にフォーカスがある', () => vi.mocked(isEditingField).mockReturnValueOnce(true)],
    ['ダイアログを開いている', () => vi.mocked(isMenuBlocked).mockReturnValueOnce(true)],
    ['Now Playingの画面を重ねている', () => (ui.isNowPlayingOpen = true)]
  ])('%s時は、WebViewのコピーに任せる', (_name, arrange) => {
    vi.mocked(selectedTracks).mockReturnValue(tracks);
    arrange();
    expect(sendCopy()).toBe(false);
    vi.runAllTimers();
    expect(copyTracks).not.toHaveBeenCalled();
  });

  it('自分の選択を持つ一覧にフォーカスがある時は、その一覧の曲をコピーする', () => {
    vi.mocked(selectedTracks).mockReturnValue(tracks);
    const list = { parentElement: null };
    let picked: Track[] = [track('q1')];
    const detach = copySource(() => picked)(list as unknown as HTMLElement);
    focused = { parentElement: list };
    // Now Playingの画面を重ねていても、パネルは見えている
    ui.isNowPlayingOpen = true;
    expect(sendCopy()).toBe(true);
    vi.runAllTimers();
    expect(copyTracks).toHaveBeenCalledExactlyOnceWith(picked);

    // その一覧で選んでいなければ、画面の一覧の曲はコピーしない
    picked = [];
    expect(sendCopy()).toBe(false);

    // 一覧を閉じた後は、画面の一覧の曲に戻る
    if (typeof detach === 'function') detach();
    ui.isNowPlayingOpen = false;
    expect(sendCopy()).toBe(true);
    vi.runAllTimers();
    expect(copyTracks).toHaveBeenLastCalledWith(tracks);
  });

  it('受け取りを終えた後は、何もしない', () => {
    vi.mocked(selectedTracks).mockReturnValue(tracks);
    stop();
    expect(sendCopy()).toBe(false);
  });
});
