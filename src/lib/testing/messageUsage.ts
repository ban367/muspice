/**
 * メッセージ（`#lib/i18n`の`m`）のうち、ソースから使っていないキーを探す（テスト用。ADR-167）
 *
 * ソースを文字列として読み、`m.common.cancel`の形の参照を集める（型は見ない）。
 *
 * - グループを別名で受けた所（`const messages = m.libraryFolders;`・`$derived(m.devices.syncDialog)`）は、
 *   その別名からの参照（`messages.added`）を追う。別名からキーを式で選ぶ所（`messages[key]`）は、
 *   下と同じく、グループの下のキーをすべて使っているとみなす
 * - グループをそのまま使った所（`m.fields[field]`のように、キーを式で選ぶ所）は、どのキーを
 *   使うかが文字列からは分からないため、グループの下のキーをすべて使っているとみなす
 *   （こういうグループのキーは、型が`Record<…>`で決まり、型チェックで過不足が分かる）
 */

/** メンバーの並び（`.common.cancel`） */
const MEMBERS = String.raw`((?:\.[A-Za-z_$][\w$]*)+)`;
/** `m.common.cancel`の形の参照（`form.common`のように、別の名前の終わりの`m`は除く） */
const MESSAGE_REFERENCE = new RegExp(String.raw`(?<![\w$.])m${MEMBERS}`, 'g');
/** グループを別名で受ける宣言（`const messages = m.libraryFolders;`・`$derived(…)`） */
const ALIAS_DECLARATION = new RegExp(
  String.raw`\b(?:const|let)\s+([A-Za-z_$][\w$]*)\s*=\s*(?:\$derived\()?m${MEMBERS}\)?;`,
  'g'
);

/** コメントを除き、行をまたぐメンバーの並び（`m.common\n  .cancel`）をつなぐ */
function normalize(source: string): string {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/(^|\s)\/\/.*$/gm, '$1')
    .replace(/\s+\./g, '.');
}

/**
 * ソースにある、メッセージへの参照のパス（`common.cancel`）
 *
 * @param groups グループのパス（別名で受けた宣言のうち、グループを受けたものだけ、別名を追う）
 */
function referencedPaths(source: string, groups: ReadonlySet<string>): string[] {
  const text = normalize(source);
  const paths: string[] = [];
  const aliases = [...text.matchAll(ALIAS_DECLARATION)]
    .map(([declaration, name, members]) => ({ declaration, name, group: members.slice(1) }))
    .filter(({ group }) => groups.has(group));
  // 別名の宣言そのものは、参照に数えない（数えると、グループをそのまま使ったことになる）
  const rest = aliases.reduce((result, { declaration }) => result.replace(declaration, ''), text);
  for (const { name, group } of aliases) {
    const aliasReference = new RegExp(
      String.raw`(?<![\w$.])${name.replace(/\$/g, String.raw`\$`)}(?![\w$])${MEMBERS}?`,
      'g'
    );
    // メンバーのない参照（`messages[key]`・関数へ渡す）は、グループをそのまま使った所
    for (const [, members = ''] of rest.matchAll(aliasReference)) {
      paths.push(`${group}${members}`);
    }
  }
  for (const [, members] of rest.matchAll(MESSAGE_REFERENCE)) {
    paths.push(members.slice(1));
  }
  return paths;
}

/** メッセージのキーの一覧（入れ子は`.`でつなぐ） */
export function messageKeys(messages: object, prefix = ''): string[] {
  return Object.entries(messages).flatMap(([key, child]) =>
    typeof child === 'object' && child !== null
      ? messageKeys(child, `${prefix}${key}.`)
      : [`${prefix}${key}`]
  );
}

/** キーの親のグループ（`a.b.c`なら`a`・`a.b`） */
function groupsOf(key: string): string[] {
  const parts = key.split('.');
  return parts.slice(1).map((_, index) => parts.slice(0, index + 1).join('.'));
}

/**
 * ソースから使っていないキー
 *
 * @param keys メッセージのキー（`messageKeys`）
 * @param sources ソースの中身（`.svelte`・`.ts`）
 */
export function findUnusedMessageKeys(
  keys: readonly string[],
  sources: readonly string[]
): string[] {
  const groups = new Set(keys.flatMap(groupsOf));
  const referenced = new Set(sources.flatMap((source) => referencedPaths(source, groups)));
  const isUsed = (key: string) =>
    referenced.has(key) ||
    // 値のメンバーを読む所（`m.common.cancel.length`）
    [...referenced].some((path) => path.startsWith(`${key}.`)) ||
    // グループをそのまま使った所（キーを式で選ぶ）
    groupsOf(key).some((group) => referenced.has(group));
  return keys.filter((key) => !isUsed(key));
}
