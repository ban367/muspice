import { describe, expect, it } from 'vitest';
import { findUnusedMessageKeys, messageKeys } from './messageUsage.js';
import { en } from '#lib/i18n/messages/en.js';
import { ja } from '#lib/i18n/messages/ja.js';

const KEYS = ['common.cancel', 'common.save', 'devices.syncDialog.title', 'fields.title'];

describe('findUnusedMessageKeys', () => {
  it('`m.`から読んでいるキーは、使っている', () => {
    const unused = findUnusedMessageKeys(KEYS, ['<button>{m.common.cancel}</button>']);

    expect(unused).toEqual(['common.save', 'devices.syncDialog.title', 'fields.title']);
  });

  it('別の名前の終わりの`m`・コメントの中の参照は、数えない', () => {
    const unused = findUnusedMessageKeys(
      ['common.cancel', 'common.save'],
      ['form.common.cancel; // m.common.save\n/* m.common.cancel */ <!-- m.common.save -->']
    );

    expect(unused).toEqual(['common.cancel', 'common.save']);
  });

  it('行をまたぐ参照・値のメンバーを読む参照も、使っている', () => {
    const unused = findUnusedMessageKeys(
      ['common.cancel', 'common.save'],
      ['const a = m.common\n    .cancel;', 'm.common.save.length']
    );

    expect(unused).toEqual([]);
  });

  it('グループを別名で受けた所は、別名からの参照を追う', () => {
    const keys = ['devices.syncDialog.title', 'devices.syncDialog.done'];

    expect(
      findUnusedMessageKeys(keys, [
        'const messages = $derived(m.devices.syncDialog);\nmessages.title'
      ])
    ).toEqual(['devices.syncDialog.done']);
    expect(
      findUnusedMessageKeys(keys, ['const messages = m.devices.syncDialog;\nmessages.done(1)'])
    ).toEqual(['devices.syncDialog.title']);
  });

  it('別名からキーを式で選ぶ所・別名を関数へ渡す所は、グループの下のキーをすべて使っているとみなす', () => {
    const keys = ['fields.title', 'fields.artist', 'common.cancel'];

    expect(
      findUnusedMessageKeys(keys, ['const fields = m.fields;\nreturn fields[field];'])
    ).toEqual(['common.cancel']);
    expect(
      findUnusedMessageKeys(keys, ['const fields = $derived(m.fields);\nlabelOf(fields, id)'])
    ).toEqual(['common.cancel']);
  });

  it('キーそのものを変数で受けた所は、使っている', () => {
    const unused = findUnusedMessageKeys(KEYS, ['const label = m.common.cancel;']);

    expect(unused).not.toContain('common.cancel');
  });

  it('キーを式で選ぶグループは、下のキーをすべて使っているとみなす', () => {
    const unused = findUnusedMessageKeys(KEYS, ['return m.fields[field];']);

    expect(unused).not.toContain('fields.title');
    expect(unused).toContain('common.cancel');
  });
});

describe('メッセージ', () => {
  it('ソースから使っていないキーがない', () => {
    const sources = import.meta.glob(
      ['/src/**/*.svelte', '/src/**/*.ts', '!/src/lib/i18n/messages/**', '!/src/**/*.test.ts'],
      { query: '?raw', import: 'default', eager: true }
    );
    const keys = [...new Set([...messageKeys(ja), ...messageKeys(en)])];

    // 読めていないと、すべてのキーが「使っている」にならず落ちるが、念のため確かめる
    expect(Object.keys(sources).length).toBeGreaterThan(100);
    expect(findUnusedMessageKeys(keys, Object.values(sources) as string[])).toEqual([]);
  });
});
