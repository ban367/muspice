/**
 * テスト用のデータを作る関数（ADR-165）
 *
 * テストは、曲のデータをここから作る（`Track`の全項目を、テストごとに書かない）。項目を足した時に
 * 直すのは、このファイルだけになる。テストが確かめる値だけを、`overrides`で渡す。
 *
 * アプリのコード（テストでないファイル）からは、importしない。
 */
import type { SortTags, Track } from '#lib/types/models.js';

/** 並び替え用のタグが1つもない状態 */
export const NO_SORT_TAGS: SortTags = { title: null, artist: null, album: null, albumArtist: null };

/**
 * テスト用の曲を作る
 *
 * 既定は、タグのほとんどない曲（タイトルはID、場所は`/music/{id}.mp3`、アーティスト・アルバムなどは
 * 値なし、評価・再生回数は0）。入れ子の項目（`replayGain`・`sortTags`・`details`）を変える時は、
 * その項目を丸ごと渡す（`details: { ...makeTrack('a').details, bpm: 120 }`）。
 *
 * @param id - 曲のID
 * @param overrides - 既定と変える項目
 */
export function makeTrack(id: string, overrides: Partial<Track> = {}): Track {
  return {
    id,
    filePath: `/music/${id}.mp3`,
    fileName: `${id}.mp3`,
    title: id,
    artist: null,
    album: null,
    albumArtist: null,
    genre: null,
    year: null,
    trackNumber: null,
    discNumber: null,
    duration: null,
    fileSize: 1,
    format: 'mp3',
    bitrate: null,
    sampleRate: null,
    isFavorite: false,
    rating: 0,
    playCount: 0,
    skipCount: 0,
    lastPlayedAt: null,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
    replayGain: { trackGain: null, trackPeak: null, albumGain: null, albumPeak: null },
    sortTags: NO_SORT_TAGS,
    isMissing: false,
    cue: null,
    compilation: false,
    details: {
      composer: null,
      grouping: null,
      comment: null,
      bpm: null,
      bitDepth: null,
      channels: null,
      analyzedBpm: null,
      analyzedKey: null
    },
    ...overrides
  };
}
