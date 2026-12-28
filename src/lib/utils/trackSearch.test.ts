import { describe, expect, it } from 'vitest';
import { makeTrack } from '#lib/testing/factories.js';
import { filterTracksByQuery } from './trackSearch.js';

const ids = (tracks: { id: string }[]) => tracks.map((track) => track.id);

describe('filterTracksByQuery', () => {
  const details = makeTrack('x').details;
  const tracks = [
    makeTrack('a', { title: 'First Love', artist: '宇多田ヒカル', album: 'First Love' }),
    makeTrack('b', { title: 'Automatic', artist: '宇多田ヒカル', genre: 'R&B' }),
    makeTrack('c', {
      title: 'Bohemian',
      albumArtist: 'Queen',
      details: { ...details, composer: 'Mercury' }
    })
  ];

  it('検索語がなければ、渡した配列をそのまま返す', () => {
    expect(filterTracksByQuery(tracks, '')).toBe(tracks);
    expect(filterTracksByQuery(tracks, ' 　')).toBe(tracks);
  });

  it('全文検索と同じ項目（タイトル・アーティスト・アルバム・ジャンル・アルバムアーティスト・作曲者）を探す', () => {
    expect(ids(filterTracksByQuery(tracks, 'automatic'))).toEqual(['b']);
    expect(ids(filterTracksByQuery(tracks, 'ひかる'))).toEqual(['a', 'b']);
    expect(ids(filterTracksByQuery(tracks, 'r&b'))).toEqual(['b']);
    expect(ids(filterTracksByQuery(tracks, 'queen'))).toEqual(['c']);
    expect(ids(filterTracksByQuery(tracks, 'mercury'))).toEqual(['c']);
    // ファイル名は対象にしない
    expect(filterTracksByQuery(tracks, 'mp3')).toEqual([]);
  });

  it('空白で区切った語を、すべて含む曲だけにする（語が項目をまたぐ一致は含めない）', () => {
    expect(ids(filterTracksByQuery(tracks, 'ヒカル　love'))).toEqual(['a']);
    expect(filterTracksByQuery(tracks, 'love宇多田')).toEqual([]);
  });

  it('曲の情報が変わったら（オブジェクトが作り直されたら）、新しい情報で探す', () => {
    expect(ids(filterTracksByQuery(tracks, 'automatic'))).toEqual(['b']);
    const renamed = tracks.map((track) =>
      track.id === 'b' ? { ...track, title: 'Traveling' } : track
    );
    expect(filterTracksByQuery(renamed, 'automatic')).toEqual([]);
    expect(ids(filterTracksByQuery(renamed, 'traveling'))).toEqual(['b']);
  });
});
