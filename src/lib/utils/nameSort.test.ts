import { describe, expect, it } from 'vitest';
import { NO_SORT_TAGS, makeTrack as track } from '#lib/testing/factories.js';
import type { Track } from '#lib/types/models.js';
import { compareNames, sortByName, sortTracksByArtistAndAlbum } from './nameSort.js';

const names = (items: { name: string }[]) => items.map((item) => item.name);
const ids = (tracks: Track[]) => tracks.map((t) => t.id);

describe('compareNames', () => {
  it('ひらがなとカタカナ・大文字と小文字を区別せず、五十音順に比べる', () => {
    expect(compareNames('あいこ', 'アムロ')).toBeLessThan(0);
    expect(compareNames('アムロ', 'あゆ')).toBeLessThan(0);
    expect(compareNames('がくと', 'かとう')).toBeLessThan(0);
    expect(compareNames('aiko', 'ZARD')).toBeLessThan(0);
    expect(compareNames('zard', 'Aiko')).toBeGreaterThan(0);
  });
});

describe('sortByName', () => {
  it('並び順に使う値があればその値で、なければ名前で並べる', () => {
    const artists = [
      { name: '中島みゆき', sortName: 'なかじまみゆき' },
      { name: 'ZARD', sortName: null },
      { name: '椎名林檎', sortName: 'シイナリンゴ' },
      { name: 'aiko' },
      { name: '安室奈美恵', sortName: 'あむろなみえ' }
    ];

    expect(names(sortByName(artists))).toEqual([
      'aiko',
      'ZARD',
      '安室奈美恵',
      '椎名林檎',
      '中島みゆき'
    ]);
    // 元の配列は変えない
    expect(artists[0].name).toBe('中島みゆき');
  });

  it('同じ並びのものは、元の順を保つ', () => {
    const albums = [
      { name: 'Greatest Hits', artist: 'B' },
      { name: 'Greatest Hits', artist: 'A' },
      { name: 'Alpha', artist: 'C' }
    ];

    expect(sortByName(albums).map((album) => album.artist)).toEqual(['C', 'B', 'A']);
    // 降順でも、同じ並びのものは元の順のまま
    expect(sortByName(albums, 'desc').map((album) => album.artist)).toEqual(['B', 'A', 'C']);
  });

  it('空の並び順の値は、ないものとして扱う', () => {
    const items = [
      { name: 'b', sortName: '' },
      { name: 'a', sortName: null }
    ];

    expect(names(sortByName(items))).toEqual(['a', 'b']);
  });
});

describe('sortTracksByArtistAndAlbum', () => {
  it('アーティスト → アルバムの読みの順に並べ、アルバムの中の順は保つ', () => {
    const tracks = [
      // 元の並び（名前の文字コード順）: 中島みゆき → 椎名林檎
      track('n1', { artist: '中島みゆき', album: '歌集' }),
      track('n2', { artist: '中島みゆき', album: '歌集' }),
      track('s1', {
        artist: '椎名林檎',
        album: '勝訴ストリップ',
        sortTags: { ...NO_SORT_TAGS, artist: 'しいなりんご', album: 'しょうそすとりっぷ' }
      }),
      track('s2', {
        artist: '椎名林檎',
        album: '加爾基 精液 栗ノ花',
        sortTags: { ...NO_SORT_TAGS, artist: 'しいなりんご', album: 'かるき' }
      }),
      track('s3', {
        artist: '椎名林檎',
        album: '加爾基 精液 栗ノ花',
        sortTags: { ...NO_SORT_TAGS, artist: 'しいなりんご', album: 'かるき' }
      })
    ];
    tracks[0].sortTags = { ...NO_SORT_TAGS, artist: 'なかじまみゆき' };
    tracks[1].sortTags = { ...NO_SORT_TAGS, artist: 'なかじまみゆき' };

    expect(ids(sortTracksByArtistAndAlbum(tracks))).toEqual(['s2', 's3', 's1', 'n1', 'n2']);
    // 元の配列は変えない
    expect(ids(tracks)).toEqual(['n1', 'n2', 's1', 's2', 's3']);
  });

  it('一部の曲にだけ読みがあっても、アーティスト・アルバムの曲は分かれない', () => {
    const tracks = [
      track('a1', { artist: 'あ', album: 'アルバムA' }),
      // 読みのない曲と、読みのある曲が混ざったアーティスト
      track('k1', { artist: '椎名林檎', album: '無罪モラトリアム', trackNumber: 1 }),
      track('k2', {
        artist: '椎名林檎',
        album: '無罪モラトリアム',
        trackNumber: 2,
        sortTags: { ...NO_SORT_TAGS, artist: 'しいなりんご', album: 'むざいもらとりあむ' }
      }),
      track('z1', { artist: 'ん', album: 'アルバムZ' })
    ];

    expect(ids(sortTracksByArtistAndAlbum(tracks))).toEqual(['a1', 'k1', 'k2', 'z1']);
  });

  it('アルバムアーティストのないコンピレーションは、曲のアーティストの読みを使わない', () => {
    const tracks = [
      track('c1', {
        artist: 'わ',
        album: 'Compilation',
        compilation: true,
        sortTags: { ...NO_SORT_TAGS, artist: 'あ' }
      }),
      track('k1', { artist: 'Kenji', album: 'Solo' })
    ];

    // 「Various Artists」の名前で並べる（読みの「あ」を使うと先頭に来る）
    expect(ids(sortTracksByArtistAndAlbum(tracks))).toEqual(['k1', 'c1']);
  });

  it('アルバムアーティストでまとめる曲は、アルバムアーティストの読みで並べる', () => {
    const tracks = [
      // 曲のアーティストの読みは、まとめるアーティスト（Various Artists）の並びに使わない
      track('v1', {
        artist: '椎名林檎',
        albumArtist: 'Various Artists',
        album: 'Compilation',
        sortTags: { ...NO_SORT_TAGS, artist: 'しいなりんご' }
      }),
      track('t1', {
        artist: '東京事変',
        albumArtist: '東京事変',
        album: '教育',
        sortTags: { ...NO_SORT_TAGS, albumArtist: 'とうきょうじへん' }
      }),
      // アルバムアーティストの読みがなければ、同じ名前の曲のアーティストの読みを使う
      track('u1', {
        artist: '宇多田ヒカル',
        albumArtist: '宇多田ヒカル',
        album: 'First Love',
        sortTags: { ...NO_SORT_TAGS, artist: 'うただひかる' }
      })
    ];

    expect(ids(sortTracksByArtistAndAlbum(tracks))).toEqual(['v1', 'u1', 't1']);
  });
});
