import { describe, expect, it } from 'vitest';
import { ICONS, type IconShape } from './icons.js';
import { LIBRARY_SCREENS, PLAYLISTS_ICON } from './libraryNav.js';

/** 形を、比べられる文字列にする（パスの`d`・円・四角を、書いた順に並べる） */
function shapeKey(shape: IconShape): string {
  return [
    ...(shape.paths ?? []),
    ...(shape.circles ?? []).map(([cx, cy, r]) => `C${cx},${cy},${r}`),
    ...(shape.rects ?? []).map(([x, y, width, height, rx]) => `R${x},${y},${width},${height},${rx}`)
  ].join(' ');
}

const ATTRIBUTE = /([a-zA-Z:-]+)="([^"]*)"/g;

/** インラインのSVGの中身を、`shapeKey`と同じ形の文字列にする（式で書いた形・ほかの要素があればnull） */
function inlineShapeKey(body: string): string | null {
  const keys: string[] = [];
  const rest = body.replace(/<(path|circle|rect)\b([^>]*?)\/>/g, (_, tag: string, raw: string) => {
    const attrs = Object.fromEntries(
      [...raw.matchAll(ATTRIBUTE)].map(([, key, value]) => [key, value])
    );
    if (tag === 'path') keys.push(attrs.d ?? '?');
    else if (tag === 'circle')
      keys.push(`C${attrs.cx ?? '?'},${attrs.cy ?? '?'},${attrs.r ?? '?'}`);
    else
      keys.push(
        `R${attrs.x ?? '?'},${attrs.y ?? '?'},${attrs.width ?? '?'},${attrs.height ?? '?'},${attrs.rx ?? 0}`
      );
    return '';
  });
  if (rest.trim() !== '' || keys.some((key) => key.includes('?'))) return null;
  return keys.join(' ');
}

/** `.svelte`のファイルにある、インラインのSVG（ファイルと、形の文字列） */
function inlineSvgs(): { file: string; key: string }[] {
  const sources = import.meta.glob(['/src/**/*.svelte', '!/src/lib/components/ui/Icon.svelte'], {
    query: '?raw',
    import: 'default',
    eager: true
  });
  return Object.entries(sources).flatMap(([file, source]) =>
    [...(source as string).matchAll(/<svg[^>]*>([\s\S]*?)<\/svg>/g)].flatMap(([, body]) => {
      const key = inlineShapeKey(body.replace(/\s+/g, ' '));
      return key === null ? [] : [{ file, key }];
    })
  );
}

describe('ICONS', () => {
  it('どの名前にも形があり、同じ形を2つの名前で持たない', () => {
    const keys = Object.values(ICONS).map(shapeKey);

    expect(keys.every((key) => key !== '')).toBe(true);
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe('アイコンの書き方の決まり', () => {
  const inline = inlineSvgs();

  it('表にある形を、インラインのSVGで書かない（`Icon`を使う）', () => {
    const known = new Set([
      ...Object.values(ICONS).map(shapeKey),
      ...LIBRARY_SCREENS.map((screen) => shapeKey(screen.icon)),
      shapeKey(PLAYLISTS_ICON)
    ]);

    // 読めていないと、空の一覧で通ってしまう
    expect(inline.length).toBeGreaterThan(20);
    expect(inline.filter(({ key }) => known.has(key)).map(({ file }) => file)).toEqual([]);
  });

  it('同じ形を、2か所以上にインラインのSVGで書かない（表に名前を足す）', () => {
    const files = new Map<string, string[]>();
    for (const { file, key } of inline) files.set(key, [...(files.get(key) ?? []), file]);

    expect([...files.values()].filter((used) => used.length > 1)).toEqual([]);
  });
});
