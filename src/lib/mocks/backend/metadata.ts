/**
 * ブラウザモック用のバックエンド: タグの読み書き
 *
 * Rustの`commands/metadata_cmd.rs`のコマンドと、その中で使う関数。
 */
import type {
  BulkUpdateResult,
  KeepOrganizedResult,
  Metadata,
  TagField,
  TagUndoFailure,
  TagUndoResult,
  TagWriteKind,
  TagWriteSummary,
  Track,
  TrackLyrics
} from '#lib/types/models.js';
import { parseDate } from '#lib/utils/metadataForm.js';
import { splitValues, VALUE_SEPARATOR } from '#lib/utils/multiValue.js';
import { parseOrganizeTemplate, planOrganize } from '../fileOrganize';
import { FIXTURE_EMBEDDED_LYRICS, FIXTURE_LRC_FILES } from '../fixtures';
import { fail, now, validateTrackId } from './shared.js';
import type { MockState, MockTagWrite } from './state.js';
import { findTrack } from './tracks.js';
import type { MockCommandHandlers } from './types.js';

function validateMetadata(metadata: Metadata): void {
  const { year } = metadata;
  if (year != null && (year < 1000 || year > 9999)) {
    fail('VALIDATION', '年は1000から9999の範囲で指定してください');
  }
  for (const date of [metadata.releaseDate, metadata.originalDate]) {
    if (date != null && parseDate(date) !== date) {
      fail(
        'VALIDATION',
        '日付は、1999・1999-05・1999-05-03のように、年・年月・年月日で指定してください'
      );
    }
  }
  const numbers: [number | null | undefined, string][] = [
    [metadata.trackNumber, 'トラック番号'],
    [metadata.trackTotal, 'トラックの総数'],
    [metadata.discNumber, 'ディスク番号'],
    [metadata.discTotal, 'ディスクの総数'],
    [metadata.bpm, 'BPM']
  ];
  for (const [value, name] of numbers) {
    if (value != null && (value < 1 || value > 999)) {
      fail('VALIDATION', `${name}は1から999の範囲で指定してください`);
    }
  }
}

/** 文字列の項目の長さの上限（文字数。Rustの`validate_metadata_input`と同じ） */
const METADATA_TEXT_LIMITS: [keyof Metadata, string, number][] = [
  ['title', 'タイトル', 255],
  ['artist', 'アーティスト', 255],
  ['album', 'アルバム', 255],
  ['genre', 'ジャンル', 100],
  ['albumArtist', 'アルバムアーティスト', 255],
  ['composer', '作曲者', 255],
  ['grouping', 'グループ', 255],
  ['comment', 'コメント', 2000],
  ['lyrics', '歌詞', 50000],
  ['titleSort', 'タイトルの読み', 255],
  ['artistSort', 'アーティストの読み', 255],
  ['albumSort', 'アルバムの読み', 255],
  ['albumArtistSort', 'アルバムアーティストの読み', 255],
  ['lyricist', '作詞者', 255],
  ['conductor', '指揮者', 255],
  ['remixer', 'リミキサー', 255],
  ['label', 'レーベル', 255],
  ['copyright', '著作権', 255],
  ['work', '作品名', 255],
  ['movement', '楽章名', 255]
];

export function validateMetadataInput(metadata: Metadata): void {
  validateMetadata(metadata);
  for (const [field, name, limit] of METADATA_TEXT_LIMITS) {
    const value = metadata[field];
    const length = typeof value === 'string' ? [...value].length : 0;
    if (length > limit) {
      fail('VALIDATION', `${name}は${limit}文字以内で入力してください（現在: ${length}文字）`);
    }
  }
}

/**
 * アーティスト・ジャンル・作曲者などの入力を、複数の値の形にそろえる（`A ;B` → `A; B`。Rustの
 * `normalize_multi_values`と同じ）。複数の値でない入力は、そのまま
 */
function normalizeMultiValue<T extends string | null | undefined>(value: T): T | string {
  return typeof value === 'string' && value.includes(VALUE_SEPARATOR)
    ? splitValues(value).join(`${VALUE_SEPARATOR} `)
    : value;
}

/**
 * update_track_metadataと同様、title/artist/album/genre/yearを丸ごと置き換える
 * （実装はファイルのタグへ書き込むが、モックはライブラリの値だけを変える）
 */
function updateTrackMetadata(
  s: MockState,
  trackId: string,
  metadata: Metadata
): KeepOrganizedResult | null {
  validateTrackId(trackId);
  validateMetadataInput(metadata);
  const track = s.tracks.find((t) => t.id === trackId);
  if (!track) fail('NOT_FOUND', '指定されたトラックが見つかりません');
  const undoId = recordTagWrite(s, 'single', [track], () => replaceMetadata(s, track, metadata));
  s.options.emit('tracksEdited', { trackIds: [trackId], albumArt: false });
  const organized = keepMusicFolderOrganized(s, [trackId]);
  if (undoId !== null) s.options.emit('tagsWritten', { undoId, trackCount: 1 });
  return organized;
}

/** 書き込む年（発売日があれば、その年） */
const yearOf = ({ releaseDate, year }: Metadata) =>
  releaseDate ? Number(releaseDate.slice(0, 4)) : year;

/** すべての項目を置き換える（値のない項目は空にする） */
export function replaceMetadata(s: MockState, track: Track, metadata: Metadata): void {
  track.title = metadata.title ?? null;
  track.artist = normalizeMultiValue(metadata.artist) || null;
  track.album = metadata.album ?? null;
  track.genre = normalizeMultiValue(metadata.genre) || null;
  // 年は、発売日（同じタグの項目）の年にする（Rustの`normalize_metadata`。ADR-185）
  track.year = yearOf(metadata) ?? null;
  track.albumArtist = metadata.albumArtist ?? null;
  track.trackNumber = metadata.trackNumber ?? null;
  track.discNumber = metadata.discNumber ?? null;
  track.compilation = metadata.compilation === true;
  track.sortTags = {
    title: metadata.titleSort ?? null,
    artist: metadata.artistSort ?? null,
    album: metadata.albumSort ?? null,
    albumArtist: metadata.albumArtistSort ?? null
  };
  track.updatedAt = now();
  // データベースに保存しない項目（歌詞・総数など）は、ファイルのタグの代わりに持っておく
  s.fileOnlyTags.set(track.id, pickFileOnlyTags(metadata));
  // 作曲者・グループ・コメント・BPMは、一覧の列にも出す（Rustの`update_track_metadata`。ADR-115）
  track.details = {
    ...track.details,
    composer: normalizeMultiValue(metadata.composer) || null,
    grouping: metadata.grouping || null,
    comment: metadata.comment?.trim() ? metadata.comment : null,
    bpm: metadata.bpm ?? null
  };
}

/** タグの項目（画面に出す順。Rustの`TagField::ALL`と同じ） */
export const TAG_FIELDS: TagField[] = [
  'title',
  'artist',
  'album',
  'albumArtist',
  'genre',
  'year',
  'trackNumber',
  'trackTotal',
  'discNumber',
  'discTotal',
  'composer',
  'grouping',
  'bpm',
  'compilation',
  'comment',
  'lyrics',
  'titleSort',
  'artistSort',
  'albumSort',
  'albumArtistSort',
  'lyricist',
  'conductor',
  'remixer',
  'label',
  'originalDate',
  'copyright',
  'work',
  'movement'
];

/** 残す記録の数（Rustの`tag_history.rs`の`MAX_ENTRIES`と同じ） */
const MAX_TAG_WRITES = 10;

/** 項目の値（年は、同じタグの項目の月日まで含めて比べる） */
export const valueOf = (tags: Metadata, field: TagField) =>
  (field === 'year' ? (tags.releaseDate ?? tags.year) : tags[field]) ?? null;

const changedFields = (before: Metadata, after: Metadata): TagField[] =>
  TAG_FIELDS.filter((field) => valueOf(before, field) !== valueOf(after, field));

/**
 * タグを書き換え、書き込みの前後の値を記録する（Rustの`tag_history.rs`。値の変わった曲だけ）
 *
 * @returns 元に戻すためのID（値の変わった曲がなければnull）
 */
export function recordTagWrite(
  s: MockState,
  kind: TagWriteKind,
  tracks: Track[],
  write: () => void
): string | null {
  const before = tracks.map((track) => ({
    trackId: track.id,
    filePath: track.filePath,
    before: tagsOf(s, track)
  }));
  write();
  const written = before
    .map((entry, i) => ({ ...entry, after: tagsOf(s, tracks[i]) }))
    .filter((entry) => changedFields(entry.before, entry.after).length > 0);
  if (written.length === 0) return null;
  const id = crypto.randomUUID();
  s.tagWrites = [{ id, createdAt: now(), kind, tracks: written }, ...s.tagWrites];
  s.tagWrites.splice(MAX_TAG_WRITES);
  return id;
}

function tagWriteSummary({ id, createdAt, kind, tracks }: MockTagWrite): TagWriteSummary {
  const changed = new Set(tracks.flatMap((entry) => changedFields(entry.before, entry.after)));
  return {
    id,
    createdAt,
    kind,
    trackCount: tracks.length,
    fields: TAG_FIELDS.filter((field) => changed.has(field)),
    firstFileName: tracks[0].filePath.slice(tracks[0].filePath.lastIndexOf('/') + 1)
  };
}

/**
 * 記録したタグの書き込みを、元に戻す（Rustの`undo_tag_write`と同じ決まり）
 *
 * 今の値が、書き込んだ値と同じ項目だけを戻す。戻せなかった曲・項目は、記録に残す。
 */
function undoTagWrite(s: MockState, id: string): TagUndoResult {
  const entry = s.tagWrites.find((write) => write.id === id);
  if (!entry) {
    fail('NOT_FOUND', '元に戻す記録が見つかりません（すでに元に戻したか、古くなって消えています）');
  }
  const failures: TagUndoFailure[] = [];
  const remaining: MockTagWrite['tracks'] = [];
  const restored: { track: Track; metadata: Metadata }[] = [];
  for (const written of entry.tracks) {
    const track = s.tracks.find((t) => t.id === written.trackId);
    if (!track || track.isMissing) {
      failures.push({
        filePath: track?.filePath ?? written.filePath,
        reason: track ? 'fileMissing' : 'notInLibrary',
        fields: [],
        detail: null
      });
      remaining.push(written);
      continue;
    }
    const current = tagsOf(s, track);
    const fields = changedFields(written.before, written.after);
    const later = fields.filter(
      (field) =>
        valueOf(current, field) !== valueOf(written.after, field) &&
        valueOf(current, field) !== valueOf(written.before, field)
    );
    const pick = (from: Metadata, picked: TagField[]): Metadata =>
      Object.fromEntries(
        picked
          .flatMap((field) => (field === 'year' ? (['year', 'releaseDate'] as const) : [field]))
          .map((field) => [field, from[field] ?? null])
      );
    if (later.length > 0) {
      failures.push({ filePath: track.filePath, reason: 'changed', fields: later, detail: null });
      remaining.push({
        ...written,
        before: pick(written.before, later),
        after: pick(written.after, later)
      });
    }
    if (later.length < fields.length) {
      const back = fields.filter((field) => !later.includes(field));
      restored.push({ track, metadata: { ...current, ...pick(written.before, back) } });
    }
  }
  recordTagWrite(
    s,
    'undo',
    restored.map(({ track }) => track),
    () => restored.forEach(({ track, metadata }) => replaceMetadata(s, track, metadata))
  );
  s.tagWrites = s.tagWrites.flatMap((write) => {
    if (write.id !== id) return [write];
    return remaining.length > 0 ? [{ ...write, tracks: remaining }] : [];
  });
  return {
    restoredCount: restored.length,
    failures,
    organized: keepMusicFolderOrganized(
      s,
      restored.map(({ track }) => track.id)
    )
  };
}

/**
 * タグを保存した曲のうち、音楽フォルダの中の曲を、書式どおりの場所へ移し直す（Rustの
 * `keep_music_folder_organized`。設定がオフ・音楽フォルダの中の曲がなければnull）
 */
export function keepMusicFolderOrganized(
  s: MockState,
  trackIds: string[]
): KeepOrganizedResult | null {
  if (!s.settings.keepMusicFolderOrganized) return null;
  const musicFolder = s.libraryFolders.find((folder) => folder.isMusicFolder);
  if (!musicFolder || !musicFolder.exists) return null;
  const inside = s.tracks.filter(
    (track) => trackIds.includes(track.id) && track.filePath.startsWith(`${musicFolder.path}/`)
  );
  if (inside.length === 0) return null;
  const { entries, moves } = planOrganize(
    inside,
    s.libraryFolders.map((folder) => folder.path),
    parseOrganizeTemplate(s.settings.musicFolderTemplate),
    s.tracks,
    musicFolder.path
  );
  for (const move of moves) {
    const track = s.tracks.find((t) => t.id === move.trackId);
    if (!track) continue;
    track.filePath = move.to;
    track.fileName = move.to.slice(move.to.lastIndexOf('/') + 1);
  }
  if (moves.length > 0) s.options.emit('libraryChanged', null);
  return {
    movedCount: moves.length,
    notMovedCount: entries.filter(
      (entry) => entry.status !== 'move' && entry.status !== 'unchanged'
    ).length,
    errors: []
  };
}

/**
 * 値のある項目だけを、トラックに反映する（一括編集・タグの一括ツール）
 *
 * 文字列の項目は、空の値で項目を空にする（Rustの`update_track_metadata_partial`と同じ）。
 */
function applyPartialMetadata(
  s: MockState,
  track: Track,
  metadata: Metadata,
  timestamp: string
): void {
  const text = (value: string | null | undefined, current: string | null) =>
    value == null ? current : value === '' ? null : value;
  const { trackNumber, discNumber } = metadata;
  const year = yearOf(metadata);
  const before = JSON.stringify(track);

  track.title = text(metadata.title, track.title);
  track.artist = text(normalizeMultiValue(metadata.artist), track.artist);
  track.album = text(metadata.album, track.album);
  track.genre = text(normalizeMultiValue(metadata.genre), track.genre);
  track.albumArtist = text(metadata.albumArtist, track.albumArtist);
  if (year != null) track.year = year;
  if (trackNumber != null) track.trackNumber = trackNumber;
  if (discNumber != null) track.discNumber = discNumber;
  if (metadata.compilation != null) track.compilation = metadata.compilation;
  track.sortTags = {
    title: text(metadata.titleSort, track.sortTags.title),
    artist: text(metadata.artistSort, track.sortTags.artist),
    album: text(metadata.albumSort, track.sortTags.album),
    albumArtist: text(metadata.albumArtistSort, track.sortTags.albumArtist)
  };
  // 作曲者・グループ・コメント・BPMは、値のある項目だけを変える（空の値は、項目を空にする。ADR-115）
  track.details = {
    ...track.details,
    composer: text(normalizeMultiValue(metadata.composer), track.details.composer),
    grouping: text(metadata.grouping, track.details.grouping),
    comment:
      metadata.comment == null
        ? track.details.comment
        : metadata.comment.trim()
          ? metadata.comment
          : null,
    bpm: metadata.bpm ?? track.details.bpm
  };
  if (JSON.stringify(track) !== before) track.updatedAt = timestamp;

  // データベースに保存しない項目は、値のある項目だけを変える
  const fileOnly = Object.fromEntries(
    Object.entries(pickFileOnlyTags(metadata)).filter(([, value]) => value != null)
  );
  s.fileOnlyTags.set(track.id, { ...s.fileOnlyTags.get(track.id), ...fileOnly });
}

/** ファイルのタグだけにある項目（データベースに保存しない項目）を取り出す */
function pickFileOnlyTags(metadata: Metadata): Metadata {
  const { composer, trackTotal, discTotal, grouping, bpm, comment, lyrics } = metadata;
  const { releaseDate, originalDate, lyricist, conductor, remixer, label } = metadata;
  const { copyright, work, movement } = metadata;
  return {
    composer: normalizeMultiValue(composer),
    trackTotal,
    discTotal,
    grouping,
    bpm,
    comment,
    lyrics,
    releaseDate,
    originalDate,
    lyricist: normalizeMultiValue(lyricist),
    conductor: normalizeMultiValue(conductor),
    remixer: normalizeMultiValue(remixer),
    label: normalizeMultiValue(label),
    copyright,
    work,
    movement
  };
}

function getTrackTags(s: MockState, trackId: string): Metadata {
  validateTrackId(trackId);
  const track = findTrack(s, trackId);
  if (track.isMissing) fail('METADATA', 'ファイルのオープンに失敗しました: No such file');
  return tagsOf(s, track);
}

/** 曲のファイルのタグに書かれていることにする値（値のない項目は、キーごとない） */
export function tagsOf(s: MockState, track: Track): Metadata {
  const tags: Metadata = { ...s.fileOnlyTags.get(track.id) };
  if (track.title !== null) tags.title = track.title;
  if (track.artist !== null) tags.artist = track.artist;
  if (track.album !== null) tags.album = track.album;
  if (track.albumArtist !== null) tags.albumArtist = track.albumArtist;
  if (track.genre !== null) tags.genre = track.genre;
  // 発売日は、一覧の年に、ファイルだけにある月日を付けたもの（年だけを変えた時は、月日を残す）
  tags.releaseDate =
    track.year === null ? null : `${track.year}${tags.releaseDate?.slice(4) ?? ''}`;
  if (track.year !== null) tags.year = track.year;
  if (track.trackNumber !== null) tags.trackNumber = track.trackNumber;
  if (track.discNumber !== null) tags.discNumber = track.discNumber;
  if (track.compilation) tags.compilation = true;
  // 作曲者・グループ・コメント・BPMは、一覧の値と同じ（ADR-115）
  tags.composer = track.details.composer;
  tags.grouping = track.details.grouping;
  tags.comment = track.details.comment;
  tags.bpm = track.details.bpm;
  tags.titleSort = track.sortTags.title;
  tags.artistSort = track.sortTags.artist;
  tags.albumSort = track.sortTags.album;
  tags.albumArtistSort = track.sortTags.albumArtist;
  // 値のない項目は、キーごと除く（Rust側は、タグにない項目を返さない）
  return Object.fromEntries(
    Object.entries(tags).filter(([, value]) => value !== undefined && value !== null)
  );
}

/**
 * 曲の歌詞（なければnull）
 *
 * 実装と同じく、曲と同じ名前の.lrcファイルを優先し、なければ埋め込みの歌詞（タグ）を返す。
 */
export function trackLyrics(s: MockState, trackId: string): TrackLyrics | null {
  const lrc = FIXTURE_LRC_FILES.get(trackId);
  if (lrc !== undefined) return { text: lrc, source: 'lrcFile' };
  // 編集画面で入れた歌詞（空にした場合は、歌詞なし）を、最初からある歌詞より優先する
  const tags = s.fileOnlyTags.get(trackId);
  const embedded = tags && 'lyrics' in tags ? tags.lyrics : FIXTURE_EMBEDDED_LYRICS.get(trackId);
  return embedded ? { text: embedded, source: 'embedded' } : null;
}

/** `commands/metadata_cmd.rs`のコマンド */
export function metadataHandlers(
  s: MockState
): Pick<
  MockCommandHandlers,
  | 'getTrackTags'
  | 'getTrackLyrics'
  | 'updateTrackMetadata'
  | 'updateMultipleTracksMetadata'
  | 'applyMetadataChanges'
  | 'getTagWriteHistory'
  | 'undoTagWrite'
  | 'refreshLibraryMetadata'
> {
  return {
    getTrackTags: (trackId) => getTrackTags(s, trackId),
    getTrackLyrics: (trackId) => {
      validateTrackId(trackId);
      findTrack(s, trackId);
      return trackLyrics(s, trackId);
    },
    updateTrackMetadata: (trackId, metadata) => updateTrackMetadata(s, trackId, metadata),
    updateMultipleTracksMetadata: (trackIds, metadata) => {
      if (trackIds.length === 0) fail('VALIDATION', 'トラックIDが指定されていません');
      trackIds.forEach(validateTrackId);
      validateMetadataInput(metadata);
      // トランザクション相当: 全件の存在を確認してから更新する
      const targets = trackIds.map((id) => {
        const track = s.tracks.find((t) => t.id === id);
        if (!track) fail('NOT_FOUND', `トラックが見つかりません: ${id}`);
        return track;
      });
      const timestamp = now();
      const undoId = recordTagWrite(s, 'bulk', targets, () => {
        for (const track of targets) applyPartialMetadata(s, track, metadata, timestamp);
      });
      s.options.emit('tracksEdited', { trackIds, albumArt: false });
      const organized = keepMusicFolderOrganized(s, trackIds);
      if (undoId !== null) s.options.emit('tagsWritten', { undoId, trackCount: targets.length });
      // モックではファイルへの書き込みに失敗しない
      return { updatedCount: targets.length, failedCount: 0, errors: [], organized, undoId };
    },
    applyMetadataChanges: (changes) => {
      if (changes.length === 0) fail('VALIDATION', '変更が指定されていません');
      // 1件でも不正な入力があれば、何も書き込まない
      for (const change of changes) {
        validateTrackId(change.trackId);
        validateMetadataInput(change.metadata);
      }
      const result: BulkUpdateResult = {
        updatedCount: 0,
        failedCount: 0,
        errors: [],
        organized: null,
        undoId: null
      };
      const updated: { track: Track; metadata: Metadata }[] = [];
      for (const { trackId, metadata } of changes) {
        const track = s.tracks.find((t) => t.id === trackId);
        // ファイルが見つからない・ライブラリにないトラックは、書き込めなかった曲として数える
        if (!track || track.isMissing) {
          result.failedCount++;
          result.errors.push(
            track
              ? `${track.filePath}: ファイルのオープンに失敗しました: No such file`
              : `トラックが見つかりません: ${trackId}`
          );
          continue;
        }
        result.updatedCount++;
        updated.push({ track, metadata });
      }
      const tracks = updated.map(({ track }) => track);
      const timestamp = now();
      result.undoId = recordTagWrite(s, 'tools', tracks, () => {
        for (const { track, metadata } of updated) {
          applyPartialMetadata(s, track, metadata, timestamp);
        }
      });
      result.organized = keepMusicFolderOrganized(
        s,
        tracks.map((track) => track.id)
      );
      return result;
    },
    getTagWriteHistory: () => s.tagWrites.map(tagWriteSummary),
    undoTagWrite: (id) => undoTagWrite(s, id),
    // 実ファイルを読み直す代わりに、全トラックを更新済みとして扱う
    refreshLibraryMetadata: () => ({
      updatedCount: s.tracks.length,
      skippedCount: 0,
      errorCount: 0,
      errors: []
    })
  };
}
