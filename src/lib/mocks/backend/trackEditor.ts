/**
 * ブラウザモック用のバックエンド: 曲の情報の編集画面
 *
 * Rustの`commands/track_editor.rs`のコマンドと、その中で使う関数。
 */
import { fail, validateTrackId } from './shared.js';
import type { MockState } from './state.js';
import type { MockCommandHandlers } from './types.js';

/** 編集画面で扱う曲（`openTrackEditor`で預け、`getTrackEditorTracks`で受け取る）の保存先のキー */
const TRACK_EDITOR_KEY = 'muspice-mock:track-editor';

/** 編集画面で扱う曲と並び（別のウィンドウ（ブラウザでは別のページ）では、保存先から受け取る） */
function loadEditorTracks(s: MockState): { trackIds: string[]; sequence: string[] } {
  if (s.editorTrackIds.length > 0)
    return { trackIds: s.editorTrackIds, sequence: s.editorSequence };
  try {
    const stored = s.options.storage?.getItem(TRACK_EDITOR_KEY);
    if (stored) {
      const parsed = JSON.parse(stored) as { trackIds: string[]; sequence: string[] };
      return { trackIds: parsed.trackIds, sequence: parsed.sequence ?? [] };
    }
  } catch {
    // 読めなければ、預かっていないものとする
  }
  return { trackIds: [], sequence: [] };
}

function saveEditorTracks(s: MockState, trackIds: string[], sequence: string[]): void {
  s.editorTrackIds = trackIds;
  s.editorSequence = sequence;
  s.options.storage?.setItem(TRACK_EDITOR_KEY, JSON.stringify({ trackIds, sequence }));
}

/** `commands/track_editor.rs`のコマンド */
export function trackEditorHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  'openTrackEditor' | 'getTrackEditorTracks' | 'getTrackEditorPosition' | 'moveTrackEditor'
> {
  return {
    openTrackEditor: (trackIds, sequence) => {
      if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
      trackIds.forEach(validateTrackId);
      sequence.forEach(validateTrackId);
      // CUEシートの曲は、編集できない（Rustの`ensure_no_cue_tracks`。ADR-123）
      if (s.tracks.some((track) => trackIds.includes(track.id) && track.cue !== null)) {
        fail(
          'VALIDATION',
          'CUEシートの曲は、ファイルを書き換える操作（タグ・アルバムアートの編集、ファイルの整理、形式の変換、音量の解析）に対応していません'
        );
      }
      // 並びは、1曲の編集で、その曲を含む時だけ預かる（Rustの`TrackEditorState::set`）
      const kept = trackIds.length === 1 && sequence.includes(trackIds[0]) ? sequence : [];
      saveEditorTracks(s, trackIds, kept);
      s.pendingArt = null;
      // ブラウザでは、開いたページを閉じたことが分からないため、開いた知らせ（`trackEditorChanged`。
      // メインウィンドウの覆い）は送らない（覆いは`__MUSPICE_MOCK__.emit`で確かめる）
      s.options.openWindow?.('/track-editor');
      return null;
    },
    getTrackEditorTracks: () =>
      loadEditorTracks(s).trackIds.flatMap((id) => s.tracks.filter((track) => track.id === id)),
    getTrackEditorPosition: () => {
      const { trackIds, sequence } = loadEditorTracks(s);
      const index = trackIds.length === 1 ? sequence.indexOf(trackIds[0]) : -1;
      return index < 0 ? null : { index, count: sequence.length };
    },
    // 並びの前後の曲へ移る（ライブラリから外された曲は飛ばす。Rustの`TrackEditorState::step`）
    moveTrackEditor: (offset) => {
      const { trackIds, sequence } = loadEditorTracks(s);
      let index = trackIds.length === 1 ? sequence.indexOf(trackIds[0]) : -1;
      if (index < 0 || offset === 0) return false;
      const step = offset > 0 ? 1 : -1;
      let remaining = Math.abs(offset);
      while (remaining > 0) {
        index += step;
        if (index < 0 || index >= sequence.length) return false;
        // ライブラリから外された曲と、CUEシートの曲（編集できない）は飛ばす
        if (s.tracks.some((track) => track.id === sequence[index] && track.cue === null)) {
          remaining--;
        }
      }
      saveEditorTracks(s, [sequence[index]], sequence);
      s.pendingArt = null;
      return true;
    }
  };
}
