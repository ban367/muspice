import { describe, expect, it } from 'vitest';
import { LIBRARY_SCREENS, LIBRARY_SECTIONS, SIDEBAR_ITEMS, libraryScreen } from './libraryNav.js';

/**
 * ライブラリの画面のルート（`routes/(app)/library/…/+page.svelte`）のパス
 *
 * グロブでは`(app)`の括弧が特別な意味を持つため、`**`で受ける。
 */
const routeFiles = Object.keys(import.meta.glob('/src/routes/**/library/*/+page.svelte'));

describe('libraryNav', () => {
  it('設定で選べる項目は、サイドバーに並ぶ順で、見つからない曲の画面を含まない', () => {
    expect(SIDEBAR_ITEMS).toEqual([
      'songs',
      'albums',
      'artists',
      'genres',
      'composers',
      'folders',
      'years',
      'favorites',
      'recentlyAdded',
      'playHistory',
      'mostPlayed',
      'duplicates'
    ]);
  });

  it('サイドバーの見出しの下に、すべての画面が1回ずつ並ぶ', () => {
    const listed = LIBRARY_SECTIONS.flatMap((section) =>
      section.screens.map((screen) => screen.id)
    );
    expect(listed).toEqual(LIBRARY_SCREENS.map((screen) => screen.id));
    expect(LIBRARY_SECTIONS.map((section) => section.id)).toEqual(['browse', 'library']);
    expect(LIBRARY_SECTIONS[0].screens.map((screen) => screen.id)).toEqual([
      'songs',
      'albums',
      'artists',
      'genres',
      'composers',
      'folders',
      'years'
    ]);
    // 見つからない曲の画面は、ライブラリの見出しの最後
    expect(LIBRARY_SECTIONS[1].screens.at(-1)?.id).toBe('missing');
  });

  it('どの画面にも、ルートのファイルと、アイコンの形と、名前がある', () => {
    expect(routeFiles.length).toBeGreaterThan(0);
    for (const screen of LIBRARY_SCREENS) {
      expect(routeFiles, screen.id).toContain(`/src/routes/(app)/${screen.route}/+page.svelte`);
      expect(
        (screen.icon.paths ?? []).length + (screen.icon.circles?.length ?? 0),
        screen.id
      ).toBeGreaterThan(0);
      expect(screen.label(), screen.id).not.toBe('');
    }
    // パスは重ならない
    const routes = LIBRARY_SCREENS.map((screen) => screen.route);
    expect(new Set(routes).size).toBe(routes.length);
  });

  it('IDから画面を引ける', () => {
    expect(libraryScreen('recentlyAdded')).toMatchObject({
      id: 'recentlyAdded',
      route: 'library/recent',
      section: 'library'
    });
  });
});
