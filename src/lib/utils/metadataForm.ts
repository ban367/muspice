/**
 * メタデータの編集画面のフォーム
 *
 * 入力欄の値（文字列）と、コマンドへ渡す`Metadata`の間の変換と、入力の検証を行う。
 * バックエンドも同じ検証（数値の範囲・文字数）を行うため、ここでは保存の前に分かる誤りを
 * 入力中に示す目的で検証する。
 *
 * - 1曲の編集: すべての項目の値を渡す。空にした項目は、ファイルのタグから取り除かれる
 * - 一括編集: 入力した項目だけを渡す（空の項目は変えない）。タイトル（とその読み）・トラック番号・
 *   歌詞・楽章名は扱わない
 *
 * 年と発売日は、タグの同じ項目のため、1つの入力欄（`releaseDate`）で扱う（ADR-185）。
 */
import type { Metadata } from '#lib/types/models.js';
import { m } from '#lib/i18n/i18n.svelte.js';

/** 文字列の項目 */
const TEXT_FIELDS = [
  'title',
  'artist',
  'album',
  'albumArtist',
  'composer',
  'genre',
  'grouping',
  'comment',
  'lyrics',
  // 並び順に使う値（読み仮名など。ソート用のタグ）
  'titleSort',
  'artistSort',
  'albumArtistSort',
  'albumSort',
  // 「詳細」のタブの項目
  'lyricist',
  'conductor',
  'remixer',
  'label',
  'copyright',
  'work',
  'movement'
] as const;
export type TextField = (typeof TEXT_FIELDS)[number];

/** 日付の項目（年・年月・年月日。`releaseDate`は、年の入力欄を兼ねる） */
const DATE_FIELDS = ['releaseDate', 'originalDate'] as const;
export type DateField = (typeof DATE_FIELDS)[number];

/** 数値の項目（入力欄の値は文字列で持つ。空は値なし） */
const NUMBER_FIELDS = ['trackNumber', 'trackTotal', 'discNumber', 'discTotal', 'bpm'] as const;
export type NumberField = (typeof NUMBER_FIELDS)[number];

/** 入力欄のある項目（コンピレーションの印は除く） */
export type FormField = TextField | DateField | NumberField;

/** コンピレーションの印（一括編集では、変えない・付ける・外すを選ぶ） */
export type CompilationChoice = 'unchanged' | 'on' | 'off';

export type MetadataForm = Record<FormField, string> & {
  compilation: CompilationChoice;
};

/** 文字列の項目の長さの上限（文字数。Rustの`validate_metadata_input`と同じ） */
export const TEXT_LIMITS: Record<TextField, number> = {
  title: 255,
  artist: 255,
  album: 255,
  albumArtist: 255,
  composer: 255,
  genre: 100,
  grouping: 255,
  comment: 2000,
  lyrics: 50000,
  titleSort: 255,
  artistSort: 255,
  albumArtistSort: 255,
  albumSort: 255,
  lyricist: 255,
  conductor: 255,
  remixer: 255,
  label: 255,
  copyright: 255,
  work: 255,
  movement: 255
};

/** 年の範囲（Rustの`YEAR_RANGE`と同じ） */
const YEAR_RANGE = [1000, 9999] as const;

/** 数値の項目の範囲（Rustの`validate_metadata`と同じ） */
export const NUMBER_RANGES: Record<NumberField, readonly [number, number]> = {
  trackNumber: [1, 999],
  trackTotal: [1, 999],
  discNumber: [1, 999],
  discTotal: [1, 999],
  bpm: [1, 999]
};

/** 一括編集で扱わない項目（曲ごとに違う値になる項目） */
const SINGLE_ONLY_FIELDS: ReadonlySet<FormField> = new Set([
  'title',
  'titleSort',
  'trackNumber',
  'lyrics',
  'movement'
]);

/** 入力欄のあるタブ（一括編集では、並び順は「タグ」のタブにある） */
export type FormTab = 'tags' | 'details' | 'sort' | 'lyrics';

/** 「タグ」以外のタブにある項目 */
const FIELD_TABS: Partial<Record<FormField, FormTab>> = {
  lyricist: 'details',
  conductor: 'details',
  remixer: 'details',
  label: 'details',
  originalDate: 'details',
  copyright: 'details',
  work: 'details',
  movement: 'details',
  titleSort: 'sort',
  artistSort: 'sort',
  albumArtistSort: 'sort',
  albumSort: 'sort',
  lyrics: 'lyrics'
};

/** 項目の入力欄があるタブを返す（入力の誤りを直せるように、そのタブを開くため） */
export function tabOfField(field: FormField, mode: 'single' | 'bulk'): FormTab {
  const tab = FIELD_TABS[field] ?? 'tags';
  return mode === 'bulk' && tab === 'sort' ? 'tags' : tab;
}

/** 何も入力していないフォーム（一括編集の初期値） */
export function emptyForm(): MetadataForm {
  const form = { compilation: 'unchanged' } as MetadataForm;
  for (const field of [...TEXT_FIELDS, ...DATE_FIELDS, ...NUMBER_FIELDS]) form[field] = '';
  return form;
}

/** ファイルから読んだタグを、フォームの値にする（1曲の編集の初期値） */
export function formFromTags(tags: Metadata): MetadataForm {
  const form = emptyForm();
  for (const field of TEXT_FIELDS) form[field] = tags[field] ?? '';
  for (const field of DATE_FIELDS) form[field] = tags[field] ?? '';
  for (const field of NUMBER_FIELDS) form[field] = tags[field]?.toString() ?? '';
  form.compilation = tags.compilation ? 'on' : 'off';
  return form;
}

/** 数値の入力欄の値を読む（空は値なし。整数でなければNaN） */
function parseNumber(value: string): number | undefined {
  const trimmed = value.trim();
  if (trimmed === '') return undefined;
  return /^\d+$/.test(trimmed) ? Number(trimmed) : NaN;
}

/**
 * 日付の入力欄の値を、タグに書く形（`1999`・`1999-05`・`1999-05-03`）にする
 *
 * 区切りは`/`・`.`でもよく、月日は1桁でもよい（`1999/5/3`）。空は値なし、日付として正しくなければnull。
 */
export function parseDate(value: string): string | undefined | null {
  const trimmed = value.trim();
  if (trimmed === '') return undefined;
  const match = /^(\d{4})(?:([-/.])(\d{1,2})(?:\2(\d{1,2}))?)?$/.exec(trimmed);
  if (!match) return null;
  const [, year, , month, day] = match as (string | undefined)[];
  if (Number(year) < YEAR_RANGE[0]) return null;
  if (month === undefined) return `${year}`;
  if (Number(month) < 1 || Number(month) > 12) return null;
  const yearMonth = `${year}-${month.padStart(2, '0')}`;
  if (day === undefined) return yearMonth;
  // 次の月の0日 = その月の最後の日
  const lastDay = new Date(Date.UTC(Number(year), Number(month), 0)).getUTCDate();
  if (Number(day) < 1 || Number(day) > lastDay) return null;
  return `${yearMonth}-${day.padStart(2, '0')}`;
}

/** 入力の誤り */
export interface FormError {
  field: FormField;
  message: string;
}

/**
 * フォームの入力を検証し、誤りを返す（誤りがなければ空）
 *
 * 誤りの文言の項目名は、今の言語の項目名（`m.fields`）にする。
 */
export function validateForm(form: MetadataForm): FormError[] {
  const errors: FormError[] = [];
  for (const field of TEXT_FIELDS) {
    // 文字数は、Rust側と同じくコードポイントで数える（絵文字などを2文字と数えない）
    const length = [...form[field].trim()].length;
    if (length > TEXT_LIMITS[field]) {
      const message = m.validation.tooLong(m.fields[field], TEXT_LIMITS[field], length);
      errors.push({ field, message });
    }
  }
  for (const field of DATE_FIELDS) {
    if (parseDate(form[field]) === null) {
      errors.push({ field, message: m.validation.dateInvalid(m.fields[field]) });
    }
  }
  for (const field of NUMBER_FIELDS) {
    const value = parseNumber(form[field]);
    const [min, max] = NUMBER_RANGES[field];
    if (value !== undefined && !(value >= min && value <= max)) {
      errors.push({ field, message: m.validation.numberOutOfRange(m.fields[field], min, max) });
    }
  }
  return errors;
}

/**
 * フォームの値を、コマンドへ渡す`Metadata`にする（検証を通った入力を渡す）
 *
 * - `single`: すべての項目を入れる。空の項目は値なし（タグから取り除かれる）
 * - `bulk`: 入力した項目だけを入れる（空の項目は変えない）。1曲ごとの項目は入れない
 */
export function metadataFromForm(form: MetadataForm, mode: 'single' | 'bulk'): Metadata {
  const metadata: Metadata = {};
  const included = (field: FormField) => mode === 'single' || !SINGLE_ONLY_FIELDS.has(field);

  for (const field of TEXT_FIELDS) {
    // 歌詞・コメントは、行頭の字下げなどを残すため、前後の空白を除かない
    const value = field === 'lyrics' || field === 'comment' ? form[field] : form[field].trim();
    if (included(field) && value.trim() !== '') metadata[field] = value;
  }
  for (const field of NUMBER_FIELDS) {
    const value = parseNumber(form[field]);
    if (included(field) && value !== undefined) metadata[field] = value;
  }
  const releaseDate = parseDate(form.releaseDate);
  if (releaseDate) {
    metadata.year = Number(releaseDate.slice(0, 4));
    // 一括編集で年だけを入れた時は、曲ごとの月日を残す（年だけを渡す）
    if (mode === 'single' || releaseDate.length > 4) metadata.releaseDate = releaseDate;
  }
  const originalDate = parseDate(form.originalDate);
  if (originalDate) metadata.originalDate = originalDate;
  if (mode === 'single') {
    // 印がなければ値なしにして、タグから取り除く
    if (form.compilation === 'on') metadata.compilation = true;
  } else if (form.compilation !== 'unchanged') {
    metadata.compilation = form.compilation === 'on';
  }
  return metadata;
}

/**
 * 入力中の値に対する候補を返す（ライブラリにある値のうち、入力を含むもの）
 *
 * 候補が多いと一覧の描画が重くなるため、先頭の一部だけを返す。入力が空・入力と同じ値だけの
 * 場合は、候補を出さない。
 */
export function suggestionsFor(
  values: readonly string[] | undefined,
  input: string,
  limit = 30
): string[] {
  const needle = input.trim().toLowerCase();
  if (!values || needle === '') return [];

  const matches: string[] = [];
  for (const value of values) {
    const lower = value.toLowerCase();
    if (lower !== needle && lower.includes(needle)) {
      matches.push(value);
      if (matches.length >= limit) break;
    }
  }
  return matches;
}
