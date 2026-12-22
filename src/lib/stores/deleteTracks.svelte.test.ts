import { describe, expect, it, vi } from 'vitest';
import type { Track } from '#lib/types/models.js';
import { deleteTrackDialog } from './deleteTracks.svelte.js';
import { TrackDialogState } from './trackDialog.svelte.js';

const track = (id: string) => ({ id }) as Track;

describe('TrackDialogState', () => {
  it('曲がある時だけ開き、閉じると曲を持たない', () => {
    const dialog = new TrackDialogState();
    dialog.open([]);
    expect(dialog.tracks).toBeNull();

    dialog.open([track('a'), track('b')]);
    expect(dialog.tracks?.map((item) => item.id)).toEqual(['a', 'b']);
    dialog.close();
    expect(dialog.tracks).toBeNull();
  });
});

describe('deleteTrackDialog', () => {
  it('閉じた時に、開いた一覧の後始末を1回だけ呼ぶ', () => {
    const onClose = vi.fn();
    deleteTrackDialog.open([track('a')], onClose);
    expect(deleteTrackDialog.tracks).toHaveLength(1);
    expect(onClose).not.toHaveBeenCalled();

    deleteTrackDialog.close();
    expect(deleteTrackDialog.tracks).toBeNull();
    expect(onClose).toHaveBeenCalledTimes(1);

    // 閉じている時に閉じても、前の後始末を呼ばない
    deleteTrackDialog.close();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('曲がなければ開かず、後始末も持たない', () => {
    const onClose = vi.fn();
    deleteTrackDialog.open([], onClose);
    expect(deleteTrackDialog.tracks).toBeNull();
    deleteTrackDialog.close();
    expect(onClose).not.toHaveBeenCalled();
  });

  it('後始末を渡さなくても開ける（選択を持たない所のメニュー）', () => {
    deleteTrackDialog.open([track('a')]);
    expect(deleteTrackDialog.tracks).toHaveLength(1);
    deleteTrackDialog.close();
    expect(deleteTrackDialog.tracks).toBeNull();
  });
});
