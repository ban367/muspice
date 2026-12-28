import { describe, expect, it } from 'vitest';
import { tagDifferenceRows, tagDifferenceTitle, trackIdsBetween } from './deviceTags';

describe('tagDifferenceRows', () => {
  it('違う項目を並べ、評価は星の文字で最後に出す', () => {
    expect(
      tagDifferenceRows({
        fields: [
          { field: 'title', library: 'One', device: 'Uno' },
          { field: 'comment', library: 'note', device: null }
        ],
        rating: { library: 0, device: 7 }
      })
    ).toEqual([
      { field: 'title', library: 'One', device: 'Uno' },
      { field: 'comment', library: 'note', device: null },
      { field: 'rating', library: null, device: '★★★½' }
    ]);
  });

  it('コンピレーションの印は、値のままでなく「オン」にする', () => {
    expect(
      tagDifferenceRows({
        fields: [{ field: 'compilation', library: null, device: '1' }],
        rating: null
      })
    ).toEqual([{ field: 'compilation', library: null, device: 'オン' }]);
  });
});

describe('tagDifferenceTitle', () => {
  it('タイトルのない曲は、ファイル名にする', () => {
    const devicePath = 'Music/Artist/01 One.mp3';
    expect(tagDifferenceTitle({ title: 'One', devicePath })).toBe('One');
    expect(tagDifferenceTitle({ title: null, devicePath })).toBe('01 One.mp3');
  });
});

describe('trackIdsBetween', () => {
  const differences = ['a', 'b', 'c', 'd'].map((trackId) => ({ trackId }));

  it('起点からの範囲を、向きによらず返す', () => {
    expect(trackIdsBetween(differences, 'b', 'd')).toEqual(['b', 'c', 'd']);
    expect(trackIdsBetween(differences, 'c', 'a')).toEqual(['a', 'b', 'c']);
  });

  it('起点がない・一覧にない時は、その曲だけにする', () => {
    expect(trackIdsBetween(differences, null, 'c')).toEqual(['c']);
    expect(trackIdsBetween(differences, 'x', 'c')).toEqual(['c']);
  });
});
