import { beforeEach, describe, expect, it } from 'vitest';
import type { Track } from '#lib/types/models.js';
import { notifications } from '#lib/stores/error.svelte.js';
import { notifyCueTracksSkipped, rewritableTracks } from './cueTracks.js';

const plain = (id: string) => ({ id, cue: null }) as Track;
const cue = (id: string) => ({ id, cue: { source: '/music/album.flac' } }) as Track;

beforeEach(() => notifications.clear());

describe('rewritableTracks', () => {
  it('CUEシートの曲を除き、順は変えない', () => {
    const tracks = [plain('a'), cue('b'), plain('c'), cue('d')];
    expect(rewritableTracks(tracks).map((track) => track.id)).toEqual(['a', 'c']);
    expect(rewritableTracks([cue('b')])).toEqual([]);
    expect(rewritableTracks([])).toEqual([]);
  });
});

describe('notifyCueTracksSkipped', () => {
  it('除いた曲がある時だけ、数を知らせる', () => {
    notifyCueTracksSkipped(3, 3);
    expect(notifications.items).toEqual([]);

    notifyCueTracksSkipped(5, 3);
    expect(notifications.items.map((item) => item.message)).toEqual([
      'CUEシートの曲（2曲）は、対応していないため除きました'
    ]);
  });
});
