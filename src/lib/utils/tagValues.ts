/**
 * 値ごとに曲をまとめる画面（ジャンル・作曲者）の、種類ごとの違い（ADR-189）
 *
 * 2つの画面は、一覧（値と曲数）と、値の曲の一覧という同じ形をしている。部品（`TagValueBrowsePage`・
 * `TagValueGrid`・`TagValueTracksPage`）を共通にし、違う所（パス・アイコン・文）だけを、ここに置く。
 */
import { m } from '#lib/i18n/i18n.svelte.js';
import type { IconName } from './icons.js';

/** 値ごとに曲をまとめる項目 */
export type TagValueType = 'genre' | 'composer';

interface TagValueScreen {
  /** 一覧の画面のパス（先頭の`/`なし。`resolve`へ渡す） */
  route: 'library/genres' | 'library/composers';
  icon: IconName;
  /** 表示モードを覚える画面（`ui.displayModes`） */
  displayModePage: 'genres' | 'composers';
  /** 画面の文（言語を切り替えると変わるため、使う時に読む） */
  text: () => {
    title: string;
    formatCount: (count: number) => string;
    formatCountSummary: (count: number) => string;
    search: string;
    empty: string;
    emptyHint: string;
    play: string;
    /** 値の曲の画面の、一覧へ戻るリンク */
    backToList: string;
    noTracks: string;
    noTracksHint: string;
  };
}

export const TAG_VALUE_SCREENS: Record<TagValueType, TagValueScreen> = {
  genre: {
    route: 'library/genres',
    icon: 'book',
    displayModePage: 'genres',
    text: () => ({
      title: m.library.genres,
      formatCount: m.library.genreCount,
      formatCountSummary: m.library.genreSummary,
      search: m.library.searchGenres,
      empty: m.library.noGenres,
      emptyHint: m.library.noGenresHint,
      play: m.library.playGenre,
      backToList: m.library.genreList,
      noTracks: m.library.noTracksInGenre,
      noTracksHint: m.library.noTracksInGenreHint
    })
  },
  composer: {
    route: 'library/composers',
    icon: 'feather',
    displayModePage: 'composers',
    text: () => ({
      title: m.library.composers,
      formatCount: m.library.composerCount,
      formatCountSummary: m.library.composerSummary,
      search: m.library.searchComposers,
      empty: m.library.noComposers,
      emptyHint: m.library.noComposersHint,
      play: m.library.playComposer,
      backToList: m.library.composerList,
      noTracks: m.library.noTracksByComposer,
      noTracksHint: m.library.noTracksByComposerHint
    })
  }
};

/** 値の曲の画面のパス（先頭の`/`なし。`resolve`へ渡す） */
export function tagValuePath(
  type: TagValueType,
  name: string
): `${TagValueScreen['route']}/${string}` {
  return `${TAG_VALUE_SCREENS[type].route}/${encodeURIComponent(name)}`;
}
