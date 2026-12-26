import { afterEach, describe, expect, it } from 'vitest';
import type { Metadata } from '#lib/types/models.js';
import { i18n } from '#lib/i18n/i18n.svelte.js';
import {
  emptyForm,
  formFromTags,
  metadataFromForm,
  parseDate,
  suggestionsFor,
  tabOfField,
  validateForm,
  type MetadataForm
} from './metadataForm.js';

const tags: Metadata = {
  title: 'タイトル',
  artist: 'アーティスト',
  album: 'アルバム',
  albumArtist: 'アルバムアーティスト',
  composer: '作曲者',
  genre: 'Jazz',
  grouping: 'グループ',
  comment: 'コメント',
  lyrics: '  字下げした1行目\n2行目\n',
  year: 2021,
  releaseDate: '2021-04-05',
  trackNumber: 3,
  trackTotal: 12,
  discNumber: 1,
  discTotal: 2,
  bpm: 128,
  compilation: true,
  titleSort: 'たいとる',
  artistSort: 'あーてぃすと',
  albumArtistSort: 'あるばむあーてぃすと',
  albumSort: 'あるばむ',
  lyricist: '作詞者A; 作詞者B',
  conductor: '指揮者',
  remixer: 'リミキサー',
  label: 'レーベル',
  originalDate: '1987',
  copyright: '℗ 2021 Label',
  work: '交響曲第9番',
  movement: '第4楽章'
};

describe('formFromTags', () => {
  it('タグの値を入力欄の値にし、タグにない項目は空にする', () => {
    const form = formFromTags({ title: '曲', trackNumber: 5 });

    expect(form.title).toBe('曲');
    expect(form.trackNumber).toBe('5');
    expect(form.artist).toBe('');
    expect(form.releaseDate).toBe('');
    expect(form.compilation).toBe('off');
    expect(formFromTags(tags).compilation).toBe('on');
  });
});

describe('metadataFromForm', () => {
  it('1曲の編集: 読んだタグをそのまま保存すると、同じ値になる', () => {
    expect(metadataFromForm(formFromTags(tags), 'single')).toEqual(tags);
  });

  it('1曲の編集: 空にした項目は値なしにする（タグから取り除かれる）', () => {
    const form: MetadataForm = {
      ...formFromTags(tags),
      artist: '  ',
      releaseDate: '',
      compilation: 'off'
    };

    const metadata = metadataFromForm(form, 'single');

    expect(metadata.artist).toBeUndefined();
    expect(metadata.year).toBeUndefined();
    expect(metadata.releaseDate).toBeUndefined();
    expect(metadata.compilation).toBeUndefined();
    expect(metadata.title).toBe('タイトル');
  });

  it('前後の空白を除く（歌詞・コメントは、そのまま残す）', () => {
    const form: MetadataForm = {
      ...emptyForm(),
      title: '  曲  ',
      lyrics: '  1行目\n',
      comment: ' メモ '
    };

    expect(metadataFromForm(form, 'single')).toEqual({
      title: '曲',
      lyrics: '  1行目\n',
      comment: ' メモ '
    });
  });

  it('一括編集: 入力した項目だけを入れ、1曲ごとの項目は入れない', () => {
    const form: MetadataForm = {
      ...emptyForm(),
      title: '同じタイトル',
      trackNumber: '1',
      lyrics: '歌詞',
      movement: '第1楽章',
      albumArtist: 'Various Artists',
      discNumber: '2',
      // 読みは、タイトルの読みだけが1曲ごとの項目
      titleSort: 'おなじたいとる',
      artistSort: ' しいなりんご '
    };

    expect(metadataFromForm(form, 'bulk')).toEqual({
      albumArtist: 'Various Artists',
      discNumber: 2,
      artistSort: 'しいなりんご'
    });
    expect(metadataFromForm(emptyForm(), 'bulk')).toEqual({});
  });

  it('年だけの発売日は、1曲の編集では発売日も入れ、一括編集では年だけを入れる（月日を残す）', () => {
    const year: MetadataForm = { ...emptyForm(), releaseDate: '1999' };
    expect(metadataFromForm(year, 'single')).toEqual({ year: 1999, releaseDate: '1999' });
    expect(metadataFromForm(year, 'bulk')).toEqual({ year: 1999 });

    const date: MetadataForm = { ...emptyForm(), releaseDate: '1999/5/3', originalDate: '1987.6' };
    const expected = { year: 1999, releaseDate: '1999-05-03', originalDate: '1987-06' };
    expect(metadataFromForm(date, 'single')).toEqual(expected);
    expect(metadataFromForm(date, 'bulk')).toEqual(expected);
  });

  it('一括編集: コンピレーションの印は、付ける・外す・変えないを選べる', () => {
    const form = emptyForm();

    expect(metadataFromForm(form, 'bulk').compilation).toBeUndefined();
    expect(metadataFromForm({ ...form, compilation: 'on' }, 'bulk').compilation).toBe(true);
    expect(metadataFromForm({ ...form, compilation: 'off' }, 'bulk').compilation).toBe(false);
  });
});

describe('validateForm', () => {
  afterEach(() => {
    i18n.language = 'ja';
  });

  it('範囲の中の入力は、誤りなし', () => {
    expect(validateForm(formFromTags(tags))).toEqual([]);
    expect(validateForm(emptyForm())).toEqual([]);
  });

  it('数値の範囲の外・整数でない入力は、誤りにする', () => {
    const form: MetadataForm = {
      ...emptyForm(),
      releaseDate: '999',
      trackNumber: '0',
      discTotal: '1000',
      bpm: '12.5',
      trackTotal: 'abc'
    };

    expect(validateForm(form)).toHaveLength(5);
  });

  it('長すぎる文字列は、誤りにする（文字数で数える）', () => {
    const form: MetadataForm = { ...emptyForm(), genre: 'あ'.repeat(100), title: '🎵'.repeat(255) };
    expect(validateForm(form)).toEqual([]);

    expect(validateForm({ ...form, genre: 'あ'.repeat(101) })).toHaveLength(1);
  });

  it('誤りの文言の項目名は、今の言語の項目名にする', () => {
    const form: MetadataForm = { ...emptyForm(), bpm: '1000' };
    expect(validateForm(form)).toEqual([
      { field: 'bpm', message: 'BPMは1から999の整数で指定してください' }
    ]);

    i18n.language = 'en';
    expect(validateForm(form)).toEqual([
      { field: 'bpm', message: 'BPM must be a whole number between 1 and 999' }
    ]);
  });

  it('正しくない日付は、誤りにする', () => {
    const form: MetadataForm = { ...emptyForm(), releaseDate: '1999-13', originalDate: '1999' };
    expect(validateForm(form)).toEqual([
      {
        field: 'releaseDate',
        message:
          '年・発売日は、1999・1999-05・1999-05-03のように、年・年月・年月日で指定してください'
      }
    ]);
  });
});

describe('parseDate', () => {
  it('年・年月・年月日を、タグに書く形にする', () => {
    expect(parseDate(' 1999 ')).toBe('1999');
    expect(parseDate('1999-5')).toBe('1999-05');
    expect(parseDate('1999/05/3')).toBe('1999-05-03');
    expect(parseDate('2024.2.29')).toBe('2024-02-29');
    expect(parseDate('  ')).toBeUndefined();
  });

  it('日付として正しくない入力は、nullにする', () => {
    for (const value of ['99', '0999', '1999-13', '1999-0', '2023-02-29', '1999-05/03', '春']) {
      expect(parseDate(value), value).toBeNull();
    }
  });
});

describe('tabOfField', () => {
  it('入力欄のあるタブを返す（一括編集の並び順は、タグのタブ）', () => {
    expect(tabOfField('releaseDate', 'single')).toBe('tags');
    expect(tabOfField('originalDate', 'bulk')).toBe('details');
    expect(tabOfField('lyrics', 'single')).toBe('lyrics');
    expect(tabOfField('artistSort', 'single')).toBe('sort');
    expect(tabOfField('artistSort', 'bulk')).toBe('tags');
  });
});

describe('suggestionsFor', () => {
  const values = ['Aoi Sora', 'The Voltage', 'ネオン通り', 'aoi', 'Blue Aoi'];

  it('入力を含む値を、大文字と小文字を区別せずに返す', () => {
    expect(suggestionsFor(values, 'AOI')).toEqual(['Aoi Sora', 'Blue Aoi']);
    expect(suggestionsFor(values, 'ネオン')).toEqual(['ネオン通り']);
  });

  it('入力が空・候補がない・一覧がない場合は、何も返さない', () => {
    expect(suggestionsFor(values, '  ')).toEqual([]);
    expect(suggestionsFor(values, 'zzz')).toEqual([]);
    expect(suggestionsFor(undefined, 'a')).toEqual([]);
  });

  it('候補の数を制限する', () => {
    const many = Array.from({ length: 100 }, (_, index) => `Artist ${index}`);
    expect(suggestionsFor(many, 'artist', 5)).toHaveLength(5);
  });
});
