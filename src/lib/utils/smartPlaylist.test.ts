import { describe, expect, it } from 'vitest';
import type { SmartRule, SmartRules } from '#lib/types/models.js';
import {
  KEY_VALUES,
  changeRuleField,
  changeRuleOp,
  describeOrder,
  describeRule,
  flatDrafts,
  flatRules,
  initialOrder,
  needsValue,
  newRuleDraft,
  newRuleGroup,
  newSmartRulesForm,
  nextDraftKey,
  opsFor,
  parseRuleDate,
  removeEntry,
  toRuleDrafts,
  toSmartRules,
  toSmartRulesForm,
  type RuleDraft,
  type RuleEntryDraft,
  type SmartRulesForm
} from './smartPlaylist.js';

function draft(overrides: Partial<RuleDraft>): RuleDraft {
  return { key: 0, field: 'artist', op: 'contains', value: '', valueTo: '', ...overrides };
}

function form(overrides: Partial<SmartRulesForm> = {}): SmartRulesForm {
  return {
    matchMode: 'all',
    drafts: [],
    isLimited: false,
    limit: '25',
    order: { field: 'artist', descending: false },
    ...overrides
  };
}

describe('opsFor', () => {
  it('項目の種類に合う比べ方を返す', () => {
    expect(opsFor('artist')).toContain('contains');
    expect(opsFor('year')).toEqual([
      'is',
      'isNot',
      'atLeast',
      'atMost',
      'between',
      'isEmpty',
      'isNotEmpty'
    ]);
    expect(opsFor('favorite')).toEqual(['is', 'isNot']);
    expect(opsFor('compilation')).toEqual(['is', 'isNot']);
    expect(opsFor('albumArt')).toEqual(['is', 'isNot']);
    expect(opsFor('lyrics')).toEqual(['is', 'isNot']);
    expect(opsFor('inMusicFolder')).toEqual(['is', 'isNot']);
    expect(opsFor('lastPlayedAt')).toEqual([
      'inLast',
      'notInLast',
      'between',
      'isEmpty',
      'isNotEmpty'
    ]);
  });

  it('必ず値を持つ項目（評価・再生回数・追加日など）には「ない・ある」を出さない', () => {
    expect(opsFor('createdAt')).toEqual(['inLast', 'notInLast', 'between']);
    for (const field of ['rating', 'playCount', 'skipCount'] as const) {
      expect(opsFor(field)).toEqual(['is', 'isNot', 'atLeast', 'atMost', 'between']);
    }
    for (const field of ['trackNumber', 'discNumber', 'bpm', 'analyzedBpm', 'bitrate'] as const) {
      expect(opsFor(field)).toContain('isEmpty');
    }
  });
});

describe('newRuleDraft・changeRuleField', () => {
  it('数値は「以上」、評価は星4から始める', () => {
    expect(newRuleDraft(3, 'rating')).toEqual({
      key: 3,
      field: 'rating',
      op: 'atLeast',
      // 評価は半分の星の単位（星4は8）
      value: '8',
      valueTo: ''
    });
    expect(newRuleDraft(0, 'lastPlayedAt').op).toBe('inLast');
    expect(newRuleDraft(0).op).toBe('contains');
  });

  it('同じ種類の項目へ変える場合は、比べ方と値を残す', () => {
    const before = draft({ key: 2, field: 'artist', op: 'startsWith', value: 'The' });
    expect(changeRuleField(before, 'album')).toEqual({ ...before, field: 'album' });
  });

  it('種類が違う項目へ変える場合は、比べ方と値を作り直す', () => {
    const before = draft({ key: 2, field: 'artist', op: 'startsWith', value: 'The' });
    expect(changeRuleField(before, 'year')).toEqual(newRuleDraft(2, 'year'));
  });

  it('入力の形が違う数値の項目へ変える場合は、値を作り直す', () => {
    const before = draft({ field: 'year', op: 'between', value: '1990', valueTo: '1999' });
    expect(changeRuleField(before, 'rating')).toMatchObject({ op: 'between', value: '8' });
  });

  it('選べない比べ方は、最初の比べ方にする', () => {
    const before = draft({ field: 'lastPlayedAt', op: 'isEmpty' });
    expect(changeRuleField(before, 'createdAt').op).toBe('inLast');
    const year = draft({ field: 'year', op: 'isEmpty' });
    expect(changeRuleField(year, 'playCount').op).toBe('is');
  });
});

describe('changeRuleOp', () => {
  it('値を残して、比べ方だけを変える', () => {
    const before = draft({ key: 2, field: 'year', op: 'is', value: '1999' });
    expect(changeRuleOp(before, 'isEmpty')).toEqual({ ...before, op: 'isEmpty' });
    expect(changeRuleOp(before, 'atLeast')).toEqual({ ...before, op: 'atLeast' });
  });

  it('日数と期間の日付は形が違うため、合わない値を空にする', () => {
    const days = draft({ field: 'createdAt', op: 'inLast', value: '30' });
    expect(changeRuleOp(days, 'notInLast').value).toBe('30');
    expect(changeRuleOp(days, 'between')).toMatchObject({ value: '', valueTo: '' });

    const range = draft({
      field: 'lastPlayedAt',
      op: 'between',
      value: '2026-01-01',
      valueTo: '2026-12-31'
    });
    // 値のいらない比べ方では残し、戻した時に使う
    const empty = changeRuleOp(range, 'isEmpty');
    expect(changeRuleOp(empty, 'between')).toEqual(range);
    expect(changeRuleOp(empty, 'inLast')).toMatchObject({ value: '', valueTo: '' });
    // 項目を変えて、比べ方が変わった時も同じ
    expect(changeRuleField(range, 'createdAt')).toEqual({ ...range, field: 'createdAt' });
    expect(changeRuleField(empty, 'createdAt')).toMatchObject({ op: 'inLast', value: '' });
  });
});

describe('parseRuleDate', () => {
  it('日付を、手元の時間帯のその日の始まりにする', () => {
    expect(parseRuleDate('2026-10-01')).toEqual(new Date(2026, 9, 1));
    expect(parseRuleDate('2028-02-29')).toEqual(new Date(2028, 1, 29));
  });

  it.each([
    '',
    '30',
    '2026-1-1',
    '2026-02-29',
    '2026-13-01',
    '0002-01-01',
    '3000-01-01',
    '2026/01/01'
  ])('「%s」は読まない', (text) => {
    expect(parseRuleDate(text)).toBeNull();
  });
});

describe('needsValue', () => {
  it('空かどうか・お気に入りかどうかは、値がいらない', () => {
    expect(needsValue({ field: 'genre', op: 'isEmpty' })).toBe(false);
    expect(needsValue({ field: 'lastPlayedAt', op: 'isNotEmpty' })).toBe(false);
    expect(needsValue({ field: 'favorite', op: 'is' })).toBe(false);
    expect(needsValue({ field: 'inMusicFolder', op: 'isNot' })).toBe(false);
    expect(needsValue({ field: 'compilation', op: 'is' })).toBe(false);
    expect(needsValue({ field: 'albumArt', op: 'isNot' })).toBe(false);
    expect(needsValue({ field: 'lyrics', op: 'is' })).toBe(false);
    expect(needsValue({ field: 'year', op: 'isEmpty' })).toBe(false);
    expect(needsValue({ field: 'createdAt', op: 'between' })).toBe(true);
    expect(needsValue({ field: 'genre', op: 'is' })).toBe(true);
  });
});

describe('toSmartRules', () => {
  it('入力を、保存する条件にする', () => {
    const result = toSmartRules(
      form({
        matchMode: 'any',
        drafts: [
          draft({ key: 0, field: 'genre', op: 'is', value: '  Jazz ' }),
          draft({ key: 1, field: 'year', op: 'between', value: '1990', valueTo: '1999' }),
          draft({ key: 2, field: 'duration', op: 'atLeast', value: '7.5' }),
          draft({ key: 3, field: 'lastPlayedAt', op: 'notInLast', value: '90' }),
          draft({ key: 4, field: 'lastPlayedAt', op: 'isEmpty', value: '90' }),
          draft({ key: 5, field: 'favorite', op: 'isNot' }),
          draft({ key: 6, field: 'genre', op: 'isEmpty', value: '残っていた値' }),
          draft({ key: 7, field: 'year', op: 'isEmpty', value: '残っていた値' }),
          draft({
            key: 8,
            field: 'createdAt',
            op: 'between',
            value: '2026-01-01',
            valueTo: '2026-12-31'
          }),
          draft({ key: 9, field: 'lastPlayedAt', op: 'between', valueTo: '2026-12-31' }),
          draft({ key: 10, field: 'compilation', op: 'is' }),
          draft({ key: 11, field: 'albumArt', op: 'isNot' }),
          draft({ key: 12, field: 'lyrics', op: 'is' })
        ],
        isLimited: true,
        limit: '50',
        order: { field: 'playCount', descending: true }
      })
    );

    expect(result).toEqual({
      error: null,
      rules: {
        matchMode: 'any',
        rules: [
          { kind: 'text', field: 'genre', op: 'is', value: 'Jazz' },
          { kind: 'number', field: 'year', op: 'between', value: 1990, valueTo: 1999 },
          // 長さは分で入力し、秒で保存する
          { kind: 'number', field: 'duration', op: 'atLeast', value: 450, valueTo: null },
          { kind: 'date', field: 'lastPlayedAt', op: 'notInLast', days: 90, from: null, to: null },
          { kind: 'date', field: 'lastPlayedAt', op: 'isEmpty', days: 0, from: null, to: null },
          { kind: 'favorite', value: false },
          // 値のいらない比べ方では、残っていた値を保存しない
          { kind: 'text', field: 'genre', op: 'isEmpty', value: '' },
          { kind: 'number', field: 'year', op: 'isEmpty', value: 0, valueTo: null },
          {
            kind: 'date',
            field: 'createdAt',
            op: 'between',
            days: 0,
            from: '2026-01-01',
            to: '2026-12-31'
          },
          // 期間は、片方の日付だけでもよい
          {
            kind: 'date',
            field: 'lastPlayedAt',
            op: 'between',
            days: 0,
            from: null,
            to: '2026-12-31'
          },
          { kind: 'compilation', value: true },
          { kind: 'albumArt', value: false },
          { kind: 'lyrics', value: true }
        ],
        order: { field: 'playCount', descending: true },
        limit: 50
      }
    } satisfies { error: null; rules: SmartRules });
  });

  it('条件がない場合は、すべての曲を対象にする', () => {
    const result = toSmartRules(form({ matchMode: 'any' }));
    expect(result.rules).toMatchObject({ matchMode: 'all', rules: [], limit: null });
  });

  it('ランダムな並びには、向きを付けない', () => {
    const result = toSmartRules(form({ order: { field: 'random', descending: true } }));
    expect(result.rules?.order).toEqual({ field: 'random', descending: false });
  });

  it.each<[string, Partial<RuleDraft>, string]>([
    ['値のない文字列', { field: 'artist', op: 'contains', value: '  ' }, 'valueRequired'],
    ['長すぎる文字列', { field: 'artist', op: 'is', value: 'あ'.repeat(256) }, 'valueTooLong'],
    ['値のない数値', { field: 'year', op: 'is', value: '' }, 'valueRequired'],
    ['数でない値', { field: 'year', op: 'is', value: '20x0' }, 'numberInvalid'],
    ['負の数', { field: 'playCount', op: 'atLeast', value: '-1' }, 'numberInvalid'],
    ['小数の回数', { field: 'playCount', op: 'atLeast', value: '1.5' }, 'numberInvalid'],
    ['大きすぎる数', { field: 'year', op: 'is', value: '1000001' }, 'numberInvalid'],
    ['範囲の外の評価', { field: 'rating', op: 'atLeast', value: '11' }, 'ratingInvalid'],
    ['上の値のない範囲', { field: 'year', op: 'between', value: '1990' }, 'valueRequired'],
    ['逆の範囲', { field: 'year', op: 'between', value: '1999', valueTo: '1990' }, 'rangeInvalid'],
    ['0日', { field: 'createdAt', op: 'inLast', value: '0' }, 'daysInvalid'],
    ['日数のない条件', { field: 'createdAt', op: 'inLast', value: '' }, 'valueRequired'],
    ['日付のない期間', { field: 'createdAt', op: 'between' }, 'dateRequired'],
    ['読めない日付', { field: 'createdAt', op: 'between', value: '0002-01-01' }, 'dateInvalid'],
    [
      '逆の期間',
      { field: 'createdAt', op: 'between', value: '2026-12-31', valueTo: '2026-01-01' },
      'dateRangeInvalid'
    ]
  ])('%sは、誤りとして条件の番号を返す', (_name, overrides, error) => {
    const result = toSmartRules(
      form({ drafts: [draft({ key: 0, value: 'ok' }), draft({ key: 7, ...overrides })] })
    );
    expect(result).toEqual({ rules: null, error, ruleKey: 7 });
  });

  it.each(['', '0', '100001', '2.5', 'abc'])('曲数の上限「%s」は、誤りにする', (limit) => {
    expect(toSmartRules(form({ isLimited: true, limit }))).toEqual({
      rules: null,
      error: 'limitInvalid',
      ruleKey: null
    });
  });

  it('制限しない場合は、上限の入力を見ない', () => {
    expect(toSmartRules(form({ isLimited: false, limit: 'abc' })).rules?.limit).toBeNull();
  });

  it('条件が多すぎる場合は、誤りにする', () => {
    const drafts = Array.from({ length: 51 }, (_, key) =>
      draft({ key, field: 'favorite', op: 'is' })
    );
    expect(toSmartRules(form({ drafts })).error).toBe('tooManyRules');
  });
});

describe('条件のまとまり', () => {
  const favorite = (key: number) => draft({ key, field: 'favorite', op: 'is' });
  const grouped: RuleEntryDraft[] = [
    favorite(0),
    {
      key: 1,
      matchMode: 'any',
      drafts: [
        draft({ key: 2, field: 'genre', op: 'is', value: 'Jazz' }),
        draft({ key: 3, field: 'genre', op: 'is', value: 'Rock' })
      ]
    }
  ];
  const rules: SmartRule[] = [
    { kind: 'favorite', value: true },
    {
      kind: 'group',
      matchMode: 'any',
      rules: [
        { kind: 'text', field: 'genre', op: 'is', value: 'Jazz' },
        { kind: 'text', field: 'genre', op: 'is', value: 'Rock' }
      ]
    }
  ];

  it('入力を保存する条件にし、同じ入力に戻せる', () => {
    expect(toSmartRules(form({ drafts: grouped })).rules?.rules).toEqual(rules);
    expect(toRuleDrafts(rules)).toEqual(grouped);
  });

  it('まとまりの中のものも含めて、条件を1つずつ取り出す', () => {
    expect(flatDrafts(grouped).map((d) => d.key)).toEqual([0, 2, 3]);
    expect(flatRules(rules).map((rule) => rule.kind)).toEqual(['favorite', 'text', 'text']);
  });

  it('新しいまとまりは、外側と違う組み合わせ方で、空の条件を1つ持つ', () => {
    const key = nextDraftKey(grouped);
    expect(key).toBe(4);
    expect(newRuleGroup(key, 'all')).toEqual({
      key: 4,
      matchMode: 'any',
      drafts: [newRuleDraft(5)]
    });
    expect(newRuleGroup(key, 'any').matchMode).toBe('all');
    expect(nextDraftKey([...grouped, newRuleGroup(key, 'all')])).toBe(6);
    expect(nextDraftKey([])).toBe(0);
  });

  it('条件・まとまりを取り除く（最後の条件を取り除いたまとまりは、まとまりごと取り除く）', () => {
    expect(removeEntry(grouped, 0)).toEqual([grouped[1]]);
    expect(removeEntry(grouped, 1)).toEqual([grouped[0]]);
    const one = removeEntry(grouped, 2);
    expect(flatDrafts(one).map((d) => d.key)).toEqual([0, 3]);
    expect(removeEntry(one, 3)).toEqual([grouped[0]]);
  });

  it('まとまりの中の誤りは、その条件の番号を返す', () => {
    const wrong: RuleEntryDraft[] = [
      favorite(0),
      { key: 1, matchMode: 'any', drafts: [favorite(2), draft({ key: 3, value: '' })] }
    ];
    expect(toSmartRules(form({ drafts: wrong }))).toEqual({
      rules: null,
      error: 'valueRequired',
      ruleKey: 3
    });
  });

  it('条件の数の上限は、まとまりの中も合わせて数える', () => {
    const drafts = (count: number, first: number) =>
      Array.from({ length: count }, (_, index) => favorite(first + index));
    const group = (count: number): RuleEntryDraft => ({
      key: 0,
      matchMode: 'any',
      drafts: drafts(count, 1)
    });
    expect(toSmartRules(form({ drafts: [group(25), ...drafts(25, 100)] })).error).toBeNull();
    expect(toSmartRules(form({ drafts: [group(25), ...drafts(26, 100)] })).error).toBe(
      'tooManyRules'
    );
  });

  it('1つの文で説明する', () => {
    expect(describeRule(rules[1])).toBe('ジャンル: 「Jazz」 または ジャンル: 「Rock」');
    const names = { playlist: () => '車では聴かない', smartPlaylist: () => null };
    expect(
      describeRule(
        {
          kind: 'group',
          matchMode: 'all',
          rules: [
            { kind: 'favorite', value: true },
            { kind: 'playlist', op: 'isNot', playlistId: 'p1' }
          ]
        },
        names
      )
    ).toBe('お気に入り かつ 「車では聴かない」に入っていない');
  });
});

describe('新しい項目（キー・プレイリスト・見つからない曲・サンプルレート）', () => {
  it('比べ方と、最初の値', () => {
    expect(opsFor('analyzedKey')).toEqual(['is', 'isNot', 'isEmpty', 'isNotEmpty']);
    expect(opsFor('playlist')).toEqual(['is', 'isNot']);
    expect(opsFor('smartPlaylist')).toEqual(['is', 'isNot']);
    expect(opsFor('missing')).toEqual(['is', 'isNot']);
    expect(newRuleDraft(0, 'analyzedKey')).toMatchObject({ op: 'is', value: '0' });
    expect(newRuleDraft(0, 'playlist')).toMatchObject({ op: 'is', value: '' });
    expect(needsValue(draft({ field: 'missing', op: 'is' }))).toBe(false);
    expect(needsValue(draft({ field: 'playlist', op: 'isNot' }))).toBe(true);
    expect(needsValue(draft({ field: 'analyzedKey', op: 'isEmpty' }))).toBe(false);
  });

  it('キーの選択肢は、24の調を長調・短調の順に並べる', () => {
    expect(KEY_VALUES).toHaveLength(24);
    expect(new Set(KEY_VALUES).size).toBe(24);
    expect(KEY_VALUES.slice(0, 4)).toEqual([0, 12, 1, 13]);
  });

  it('入力を、保存する条件にする', () => {
    const result = toSmartRules(
      form({
        drafts: [
          draft({ key: 0, field: 'analyzedKey', op: 'is', value: '21' }),
          draft({ key: 1, field: 'analyzedKey', op: 'isEmpty', value: '21' }),
          draft({ key: 2, field: 'playlist', op: 'isNot', value: 'p1' }),
          draft({ key: 3, field: 'missing', op: 'is' }),
          draft({ key: 4, field: 'sampleRate', op: 'atLeast', value: '44.1' }),
          draft({ key: 5, field: 'smartPlaylist', op: 'is', value: 's1' })
        ]
      })
    );
    expect(result.rules?.rules).toEqual([
      { kind: 'key', op: 'is', value: 21 },
      { kind: 'key', op: 'isEmpty', value: 0 },
      { kind: 'playlist', op: 'isNot', playlistId: 'p1' },
      { kind: 'missing', value: true },
      { kind: 'number', field: 'sampleRate', op: 'atLeast', value: 44_100, valueTo: null },
      { kind: 'smartPlaylist', op: 'is', playlistId: 's1' }
    ]);
  });

  it('プレイリストを選んでいない条件は、誤りにする', () => {
    const result = toSmartRules(
      form({ drafts: [draft({ key: 7, field: 'playlist', op: 'is', value: '' })] })
    );
    expect(result).toMatchObject({ error: 'playlistRequired', ruleKey: 7 });
    expect(
      toSmartRules(
        form({ drafts: [draft({ key: 8, field: 'smartPlaylist', op: 'isNot', value: '' })] })
      )
    ).toMatchObject({ error: 'smartPlaylistRequired', ruleKey: 8 });
  });

  it('保存してある条件を入力にし、同じ条件に戻せる', () => {
    const rules: SmartRule[] = [
      { kind: 'key', op: 'isNot', value: 9 },
      { kind: 'key', op: 'isNotEmpty', value: 0 },
      { kind: 'playlist', op: 'is', playlistId: 'p2' },
      { kind: 'smartPlaylist', op: 'isNot', playlistId: 's2' },
      { kind: 'missing', value: false },
      { kind: 'number', field: 'sampleRate', op: 'between', value: 44_100, valueTo: 48_000 },
      { kind: 'number', field: 'analyzedBpm', op: 'atLeast', value: 120, valueTo: null },
      { kind: 'text', field: 'grouping', op: 'contains', value: 'Live' },
      { kind: 'number', field: 'trackNumber', op: 'isEmpty', value: 0, valueTo: null },
      { kind: 'compilation', value: false },
      {
        kind: 'date',
        field: 'createdAt',
        op: 'between',
        days: 0,
        from: '2026-01-01',
        to: null
      }
    ];
    const drafts = toRuleDrafts(rules);
    expect(drafts[5]).toMatchObject({ value: '44.1', valueTo: '48' });
    // 値のいらない比べ方では、値の入力を空にしておく
    expect(drafts[8]).toMatchObject({ op: 'isEmpty', value: '' });
    expect(toSmartRules(form({ drafts })).rules?.rules).toEqual(rules);
  });
});

describe('toSmartRulesForm・toRuleDrafts', () => {
  const rules: SmartRules = {
    matchMode: 'any',
    rules: [
      { kind: 'text', field: 'path', op: 'contains', value: '/Live/' },
      { kind: 'number', field: 'duration', op: 'between', value: 90, valueTo: 600 },
      { kind: 'number', field: 'rating', op: 'atLeast', value: 4, valueTo: null },
      { kind: 'date', field: 'createdAt', op: 'inLast', days: 30, from: null, to: null },
      { kind: 'date', field: 'lastPlayedAt', op: 'isEmpty', days: 0, from: null, to: null },
      { kind: 'favorite', value: true }
    ],
    order: { field: 'random', descending: false },
    limit: 25
  };

  it('保存してある条件を入力にし、入力から同じ条件に戻せる', () => {
    const restored = toSmartRulesForm(rules);

    expect(flatDrafts(restored.drafts).map(({ value, valueTo }) => [value, valueTo])).toEqual([
      ['/Live/', ''],
      // 秒で保存した長さは、分で出す
      ['1.5', '10'],
      ['4', ''],
      ['30', ''],
      ['', ''],
      ['', '']
    ]);
    expect(restored.drafts.map((d) => d.key)).toEqual([0, 1, 2, 3, 4, 5]);
    expect(restored).toMatchObject({ matchMode: 'any', isLimited: true, limit: '25' });
    expect(toSmartRules(restored).rules).toEqual(rules);
  });

  it('上限のない条件は、制限しない入力にする', () => {
    const restored = toSmartRulesForm({ ...rules, limit: null });
    expect(restored).toMatchObject({ isLimited: false, limit: '25' });
    expect(toRuleDrafts([])).toEqual([]);
  });

  it('新しい入力は、値のない条件を1つ持つ', () => {
    const fresh = newSmartRulesForm();
    expect(fresh.drafts).toHaveLength(1);
    expect(toSmartRules(fresh).error).toBe('valueRequired');
  });
});

describe('initialOrder', () => {
  it('名前は昇順、数値・日付は降順から始める', () => {
    expect(initialOrder('title')).toEqual({ field: 'title', descending: false });
    expect(initialOrder('playCount')).toEqual({ field: 'playCount', descending: true });
    expect(initialOrder('createdAt')).toEqual({ field: 'createdAt', descending: true });
    expect(initialOrder('random')).toEqual({ field: 'random', descending: false });
  });
});

describe('describeRule・describeOrder', () => {
  it.each<[SmartRule, string]>([
    [{ kind: 'text', field: 'genre', op: 'contains', value: 'Jazz' }, 'ジャンル: 「Jazz」を含む'],
    [{ kind: 'text', field: 'path', op: 'isEmpty', value: '' }, 'ファイルの場所: 空'],
    [{ kind: 'number', field: 'rating', op: 'atLeast', value: 8, valueTo: null }, '評価: ★★★★以上'],
    [{ kind: 'number', field: 'rating', op: 'atLeast', value: 7, valueTo: null }, '評価: ★★★½以上'],
    [{ kind: 'number', field: 'rating', op: 'is', value: 0, valueTo: null }, '評価: 評価なし'],
    [
      { kind: 'number', field: 'year', op: 'between', value: 1990, valueTo: 1999 },
      '年: 1990〜1999'
    ],
    [
      { kind: 'number', field: 'duration', op: 'atMost', value: 90, valueTo: null },
      '時間: 1.5分以下'
    ],
    [
      { kind: 'number', field: 'bitrate', op: 'atLeast', value: 320, valueTo: null },
      'ビットレート: 320 kbps以上'
    ],
    [
      { kind: 'date', field: 'lastPlayedAt', op: 'notInLast', days: 90, from: null, to: null },
      '最終再生日: 過去90日より前'
    ],
    [
      { kind: 'date', field: 'lastPlayedAt', op: 'isEmpty', days: 0, from: null, to: null },
      '最終再生日: なし'
    ],
    [
      { kind: 'date', field: 'createdAt', op: 'between', days: 0, from: '2026-01-01', to: null },
      '追加日: 2026年1月1日以降'
    ],
    [
      { kind: 'date', field: 'createdAt', op: 'between', days: 0, from: null, to: '2026-12-31' },
      '追加日: 2026年12月31日以前'
    ],
    [
      {
        kind: 'date',
        field: 'lastPlayedAt',
        op: 'between',
        days: 0,
        from: '2026-01-01',
        to: '2026-12-31'
      },
      '最終再生日: 2026年1月1日〜2026年12月31日'
    ],
    [{ kind: 'number', field: 'year', op: 'isEmpty', value: 0, valueTo: null }, '年: なし'],
    [{ kind: 'number', field: 'bpm', op: 'isNotEmpty', value: 0, valueTo: null }, 'BPM: あり'],
    [{ kind: 'compilation', value: true }, 'コンピレーション'],
    [{ kind: 'compilation', value: false }, 'コンピレーションではない'],
    [{ kind: 'albumArt', value: true }, 'アルバムアートがある'],
    [{ kind: 'albumArt', value: false }, 'アルバムアートがない'],
    [{ kind: 'lyrics', value: true }, '歌詞がある'],
    [{ kind: 'lyrics', value: false }, '歌詞がない'],
    [{ kind: 'favorite', value: true }, 'お気に入り'],
    [{ kind: 'favorite', value: false }, 'お気に入りではない'],
    [{ kind: 'inMusicFolder', value: true }, '音楽フォルダの中にある'],
    [{ kind: 'inMusicFolder', value: false }, '音楽フォルダの外にある'],
    [
      { kind: 'number', field: 'sampleRate', op: 'atLeast', value: 96_000, valueTo: null },
      'サンプルレート: 96 kHz以上'
    ],
    [
      { kind: 'number', field: 'bitDepth', op: 'is', value: 24, valueTo: null },
      'ビット深度: 24 bit'
    ],
    [{ kind: 'text', field: 'composer', op: 'is', value: 'Bach' }, '作曲者: 「Bach」'],
    [{ kind: 'key', op: 'is', value: 21 }, 'キー（解析）: Am'],
    [{ kind: 'key', op: 'isNot', value: 0 }, 'キー（解析）: C以外'],
    [{ kind: 'key', op: 'isEmpty', value: 0 }, 'キー（解析）: なし（未解析）'],
    [{ kind: 'missing', value: true }, 'ファイルが見つからない'],
    [{ kind: 'missing', value: false }, 'ファイルがある']
  ])('条件を説明する', (rule, expected) => {
    expect(describeRule(rule)).toBe(expected);
  });

  it('プレイリストの条件は、プレイリストの名前で説明する（消したプレイリストは、その旨）', () => {
    const names = {
      playlist: (id: string) => (id === 'p1' ? '車では聴かない' : null),
      smartPlaylist: (id: string) => (id === 's1' ? 'J-Pop' : null)
    };
    expect(describeRule({ kind: 'playlist', op: 'isNot', playlistId: 'p1' }, names)).toBe(
      '「車では聴かない」に入っていない'
    );
    expect(describeRule({ kind: 'playlist', op: 'is', playlistId: 'gone' }, names)).toBe(
      '「（削除したプレイリスト）」に入っている'
    );
    // オートプレイリストは、オートプレイリストの名前で引く（同じIDのプレイリストとは別）
    expect(describeRule({ kind: 'smartPlaylist', op: 'is', playlistId: 's1' }, names)).toBe(
      'オートプレイリスト「J-Pop」の曲である'
    );
    expect(describeRule({ kind: 'smartPlaylist', op: 'isNot', playlistId: 'p1' }, names)).toBe(
      'オートプレイリスト「（削除したオートプレイリスト）」の曲でない'
    );
  });

  it('並び順と上限を説明する', () => {
    expect(describeOrder({ order: { field: 'playCount', descending: true }, limit: null })).toBe(
      '再生回数の降順'
    );
    expect(describeOrder({ order: { field: 'title', descending: false }, limit: 25 })).toBe(
      'タイトルの昇順で25曲まで'
    );
    expect(describeOrder({ order: { field: 'random', descending: false }, limit: 10 })).toBe(
      'ランダムで10曲まで'
    );
  });
});
