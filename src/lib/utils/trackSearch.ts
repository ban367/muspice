/**
 * 取得済みの曲の一覧の中の検索（ADR-187）
 *
 * ライブラリの全曲の検索（曲の画面）はRust側の全文検索で行い、プレイリスト・お気に入りなど、
 * 一部の曲だけを並べる一覧の中は、ここで絞り込む。対象の項目と規則は、Rust側と同じにする。
 */
import type { Track } from '#lib/types/models.js';
import { normalizeSearchText, searchTerms } from './searchText.js';

/** 検索の対象にする項目（Rust側の`db.rs`の`fts_text_expr`と同じ） */
export function trackSearchFields(track: Track): (string | null)[] {
  return [
    track.title,
    track.artist,
    track.album,
    track.genre,
    track.albumArtist,
    track.details.composer
  ];
}

/**
 * 曲ごとの、検索用に正規化した文字列
 *
 * 正規化は、一覧が長いと入力のたびに行うには重いため、覚えておく。曲の情報が変わると、曲の
 * オブジェクトごと作り直される（書き換えない）ため、古い文字列は残らない。
 */
const searchTexts = new WeakMap<Track, string>();

function searchTextOf(track: Track): string {
  let text = searchTexts.get(track);
  if (text === undefined) {
    // 項目の区切りには、検索語に入らない文字を使う（項目をまたいだ一致を起こさない）
    text = trackSearchFields(track)
      .filter((field) => field !== null)
      .map(normalizeSearchText)
      .join('\n');
    searchTexts.set(track, text);
  }
  return text;
}

/**
 * 検索語（空白で区切った語）をすべて含む曲だけにする（検索語がなければ、渡した配列をそのまま返す）
 */
export function filterTracksByQuery(tracks: Track[], query: string): Track[] {
  const terms = searchTerms(query);
  if (terms.length === 0) return tracks;
  return tracks.filter((track) => {
    const text = searchTextOf(track);
    return terms.every((term) => text.includes(term));
  });
}
