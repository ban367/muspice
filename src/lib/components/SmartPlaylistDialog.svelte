<!--
  @component SmartPlaylistDialog
  オートプレイリスト（条件で曲を集めるプレイリスト）の編集画面。新しく作る時と、条件を変える時に使う。

  - 条件は、項目・比べ方・値の組の一覧。「すべての条件に合う曲」か「いずれかの条件に合う曲」を選ぶ
  - 条件のまとまり（1段だけ）を足せる。まとまりごとに、中の条件の「すべて」か「いずれか」を選ぶ
    （「Aかつ（BまたはC）」。ADR-181）
  - 曲数の上限と並び順を付けられる（上限は、並び順の先頭から選ぶ）
  - 入力を変えるたびに、条件に合う曲数を出す（数えるのはバックエンド）
  - 通常のプレイリスト・ほかのオートプレイリストを条件にできる（このオートプレイリスト自身は選べない。
    互いを条件にする条件は、保存する時にバックエンドが断る。ADR-116・ADR-127）

  入力と条件（`SmartRules`）の変換・検証は`#lib/utils/smartPlaylist`が行う。
-->
<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import type { MatchMode, NumberField, SmartPlaylist, SmartRules } from '#lib/types/models.js';
  import { usePlaylistsQuery } from '#lib/queries/playlists.js';
  import {
    useCreateSmartPlaylistMutation,
    useSmartPlaylistCountQuery,
    useSmartPlaylistsQuery,
    useUpdateSmartPlaylistMutation
  } from '#lib/queries/smartPlaylists.js';
  import {
    KEY_VALUES,
    MAX_RULES,
    MAX_RULE_DATE,
    MIN_RULE_DATE,
    ORDER_FIELDS,
    RULE_FIELDS,
    RULE_FIELD_IDS,
    changeRuleField,
    changeRuleOp,
    flatDrafts,
    initialOrder,
    isDirected,
    isRuleGroup,
    needsValue,
    newRuleDraft,
    newRuleGroup,
    newSmartRulesForm,
    nextDraftKey,
    numberUnit,
    opsFor,
    orderFieldLabel,
    removeEntry,
    ruleFieldLabel,
    ruleOpLabel,
    toSmartRules,
    toSmartRulesForm,
    type RuleDraft,
    type RuleEntryDraft,
    type RuleField,
    type RuleOp
  } from '#lib/utils/smartPlaylist.js';
  import { validatePlaylistName, toSafeString } from '#lib/utils/validation.js';
  import { Modal, Icon } from '#lib/components/ui/index.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { RATING_VALUES, formatRatingStars } from '#lib/utils/rating.js';
  import { formatMusicKey } from '#lib/utils/musicKey.js';
  import { sortByName } from '#lib/utils/nameSort.js';

  interface Props {
    /** 条件を変えるオートプレイリスト（nullなら、新しく作る） */
    smartPlaylist: SmartPlaylist | null;
    onClose: () => void;
  }

  let { smartPlaylist, onClose }: Props = $props();

  /** 条件に合う曲数を数え直すまでの、入力の待ち時間（ミリ秒） */
  const COUNT_DEBOUNCE_MS = 300;
  const matchModes: MatchMode[] = ['all', 'any'];
  /** 評価の条件で選べる値（評価なしと、星0.5から星5まで） */
  const ratings = [0, ...RATING_VALUES];

  // 入力は、開いた時点の内容から始める（開いている間に一覧が更新されても変えない）
  // svelte-ignore state_referenced_locally
  const target = smartPlaylist;
  const initial = target ? toSmartRulesForm(target.rules) : newSmartRulesForm();

  let name = $state(target?.name ?? '');
  let matchMode = $state(initial.matchMode);
  let entries = $state<RuleEntryDraft[]>([...initial.drafts]);
  /** まとまりの中のものも含めた、すべての条件 */
  const drafts = $derived(flatDrafts(entries));
  let isLimited = $state(initial.isLimited);
  let limit = $state(initial.limit);
  let order = $state(initial.order);

  /** 保存しようとしたか（値を入れていない条件の指摘は、保存しようとしてから出す） */
  let hasTriedSaving = $state(false);

  // 条件にできるプレイリストと、ほかのオートプレイリスト（このオートプレイリスト自身は除く）。名前の順
  const playlistsQuery = usePlaylistsQuery();
  const smartPlaylistsQuery = useSmartPlaylistsQuery();
  const choicesByKind = $derived({
    playlist: sortByName(playlistsQuery.data ?? []),
    smartPlaylist: sortByName((smartPlaylistsQuery.data ?? []).filter((p) => p.id !== target?.id))
  });
  /** 選べるものにない（消した）プレイリスト・オートプレイリストか */
  const isUnknownChoice = (kind: 'playlist' | 'smartPlaylist', id: string) =>
    id !== '' && !choicesByKind[kind].some((choice) => choice.id === id);

  const result = $derived(toSmartRules({ matchMode, drafts: entries, isLimited, limit, order }));
  const nameError = $derived(validatePlaylistName(name.trim()).error ?? null);
  const inputError = $derived.by(() => {
    if (result.error === null) return null;
    const isMissingValue =
      result.error === 'valueRequired' ||
      result.error === 'dateRequired' ||
      // 日付は、年を打っている途中でも値になる（`0002-01-01`など）
      result.error === 'dateInvalid' ||
      result.error === 'playlistRequired' ||
      result.error === 'smartPlaylistRequired';
    if (isMissingValue && !hasTriedSaving) return null;
    return m.smartPlaylist.errors[result.error];
  });
  const invalidRuleKey = $derived(
    inputError !== null && result.rules === null ? result.ruleKey : null
  );

  // 条件に合う曲数（入力が落ち着いてから数える）
  let countedRules = $state.raw<SmartRules | null>(null);
  $effect(() => {
    const rules = result.rules;
    if (rules === null) {
      countedRules = null;
      return;
    }
    const timer = setTimeout(() => (countedRules = rules), COUNT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });
  const countQuery = $derived(countedRules ? useSmartPlaylistCountQuery(countedRules) : null);
  const matchCount = $derived(countQuery?.data ?? null);

  const createMutation = useCreateSmartPlaylistMutation();
  const updateMutation = useUpdateSmartPlaylistMutation();
  const isSaving = $derived(createMutation.isPending || updateMutation.isPending);

  /** 条件を足す（`list`は、条件の一覧か、まとまりの中の一覧） */
  function addRule(list: RuleEntryDraft[] | RuleDraft[]) {
    list.push(newRuleDraft(nextDraftKey(entries)));
  }

  function addGroup() {
    entries.push(newRuleGroup(nextDraftKey(entries), matchMode));
  }

  function remove(key: number) {
    entries = removeEntry(entries, key);
  }

  function setField(draft: RuleDraft, field: RuleField) {
    Object.assign(draft, changeRuleField(draft, field));
  }

  function setOp(draft: RuleDraft, op: RuleOp) {
    Object.assign(draft, changeRuleOp(draft, op));
  }

  async function handleSave() {
    hasTriedSaving = true;
    if (nameError !== null || result.rules === null) return;
    const newName = toSafeString(name.trim(), 100);

    try {
      if (target) {
        await updateMutation.mutateAsync({
          smartPlaylist: target,
          name: newName,
          rules: result.rules
        });
      } else {
        const created = await createMutation.mutateAsync({ name: newName, rules: result.rules });
        void goto(resolve(`smart-playlists/${created.id}`));
      }
      onClose();
    } catch (error) {
      // 失敗はトーストで通知される。画面は閉じずに、入力を残す
      console.error('Failed to save smart playlist:', error);
    }
  }
</script>

<!-- 1つの条件の行（まとまりの外と中で、同じものを使う） -->
{#snippet ruleRow(draft: RuleDraft)}
  {const definition = $derived(RULE_FIELDS[draft.field])}
  <li class={['rule', { invalid: invalidRuleKey === draft.key }]}>
    <select
      class="form-input rule-field"
      value={draft.field}
      onchange={(e) => setField(draft, e.currentTarget.value as RuleField)}
      aria-label={m.smartPlaylist.ruleField}
      disabled={isSaving}
    >
      {#each RULE_FIELD_IDS as field (field)}
        <option value={field}>{ruleFieldLabel(field)}</option>
      {/each}
    </select>
    <select
      class="form-input rule-op"
      value={draft.op}
      onchange={(e) => setOp(draft, e.currentTarget.value as RuleOp)}
      aria-label={m.smartPlaylist.ruleOp}
      disabled={isSaving}
    >
      {#each opsFor(draft.field) as op (op)}
        <option value={op}>{ruleOpLabel(draft.field, op)}</option>
      {/each}
    </select>

    <div class="rule-value">
      {#if !needsValue(draft)}
        <!-- 値のいらない比べ方（空かどうか・お気に入りかどうか） -->
      {:else if definition.kind === 'playlist' || definition.kind === 'smartPlaylist'}
        {const isPlaylist = $derived(definition.kind === 'playlist')}
        <select
          class="form-input"
          bind:value={draft.value}
          aria-label={m.smartPlaylist.ruleValue}
          disabled={isSaving}
        >
          <option value="" disabled>
            {isPlaylist ? m.smartPlaylist.choosePlaylist : m.smartPlaylist.chooseSmartPlaylist}
          </option>
          {#if isUnknownChoice(definition.kind, draft.value)}
            <option value={draft.value}>
              {isPlaylist ? m.smartPlaylist.deletedPlaylist : m.smartPlaylist.deletedSmartPlaylist}
            </option>
          {/if}
          {#each choicesByKind[definition.kind] as choice (choice.id)}
            <option value={choice.id}>{choice.name}</option>
          {/each}
        </select>
      {:else if definition.kind === 'key'}
        <select
          class="form-input compact"
          bind:value={draft.value}
          aria-label={m.smartPlaylist.ruleValue}
          disabled={isSaving}
        >
          {#each KEY_VALUES as key (key)}
            <option value={String(key)}>{formatMusicKey(key)}</option>
          {/each}
        </select>
      {:else if definition.kind === 'text'}
        <input
          type="text"
          class="form-input"
          bind:value={draft.value}
          aria-label={m.smartPlaylist.ruleValue}
          autocomplete="off"
          spellcheck="false"
          disabled={isSaving}
        />
      {:else if draft.op === 'between' && definition.kind === 'date'}
        <input
          type="date"
          class="form-input date"
          bind:value={draft.value}
          min={MIN_RULE_DATE}
          max={MAX_RULE_DATE}
          aria-label={m.smartPlaylist.ruleDateFrom}
          disabled={isSaving}
        />
        <span class="unit">{m.common.rangeSeparator}</span>
        <input
          type="date"
          class="form-input date"
          bind:value={draft.valueTo}
          min={MIN_RULE_DATE}
          max={MAX_RULE_DATE}
          aria-label={m.smartPlaylist.ruleDateTo}
          disabled={isSaving}
        />
      {:else if definition.input === 'rating'}
        <select
          class="form-input compact"
          bind:value={draft.value}
          aria-label={m.smartPlaylist.ruleValue}
          disabled={isSaving}
        >
          {#each ratings as rating (rating)}
            <option value={String(rating)}>
              {rating === 0 ? m.smartPlaylist.noRating : formatRatingStars(rating)}
            </option>
          {/each}
        </select>
        {#if draft.op === 'between'}
          <span class="unit">{m.common.rangeSeparator}</span>
          <select
            class="form-input compact"
            bind:value={draft.valueTo}
            aria-label={m.smartPlaylist.ruleValueTo}
            disabled={isSaving}
          >
            {#each ratings as rating (rating)}
              <option value={String(rating)}>
                {rating === 0 ? m.smartPlaylist.noRating : formatRatingStars(rating)}
              </option>
            {/each}
          </select>
        {/if}
      {:else}
        <input
          type="text"
          inputmode={definition.input === 'minutes' || definition.input === 'kilohertz'
            ? 'decimal'
            : 'numeric'}
          class="form-input number"
          bind:value={draft.value}
          aria-label={m.smartPlaylist.ruleValue}
          autocomplete="off"
          disabled={isSaving}
        />
        {#if draft.op === 'between'}
          <span class="unit">{m.common.rangeSeparator}</span>
          <input
            type="text"
            inputmode={definition.input === 'minutes' || definition.input === 'kilohertz'
              ? 'decimal'
              : 'numeric'}
            class="form-input number"
            bind:value={draft.valueTo}
            aria-label={m.smartPlaylist.ruleValueTo}
            autocomplete="off"
            disabled={isSaving}
          />
        {/if}
        {#if definition.kind === 'date'}
          <span class="unit">{m.smartPlaylist.days}</span>
        {:else if definition.input === 'minutes'}
          <span class="unit">{m.smartPlaylist.minutesUnit}</span>
        {:else if numberUnit(draft.field as NumberField)}
          <span class="unit">{numberUnit(draft.field as NumberField)}</span>
        {/if}
      {/if}
    </div>

    <button
      type="button"
      class="btn-icon remove"
      onclick={() => remove(draft.key)}
      title={m.smartPlaylist.removeRule}
      aria-label={m.smartPlaylist.removeRule}
      disabled={isSaving}
    >
      <Icon name="close" class="w-4 h-4" />
    </button>
  </li>
{/snippet}

<Modal
  open
  {onClose}
  title={target ? m.smartPlaylist.editTitle : m.smartPlaylist.newTitle}
  dismissible={!isSaving}
  guardInput
  class="max-w-3xl"
>
  <form
    id="smart-playlist-form"
    onsubmit={(e) => {
      e.preventDefault();
      void handleSave();
    }}
  >
    <div class="form-group">
      <label for="smart-playlist-name" class="form-label">{m.smartPlaylist.name}</label>
      <input
        id="smart-playlist-name"
        type="text"
        class="form-input"
        bind:value={name}
        maxlength="100"
        autocomplete="off"
        disabled={isSaving}
        data-autofocus
      />
    </div>

    <div class="section-header">
      <h3 class="section-title">{m.smartPlaylist.rules}</h3>
      {#if entries.length > 1}
        <label class="inline">
          <span class="sr-only">{m.smartPlaylist.match}</span>
          <select class="form-input compact" bind:value={matchMode} disabled={isSaving}>
            {#each matchModes as mode (mode)}
              <option value={mode}>{m.smartPlaylist.matchModes[mode]}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>

    <ul class="rules">
      {#each entries as entry (entry.key)}
        {#if isRuleGroup(entry)}
          <li class="group">
            <div class="group-header">
              <select
                class="form-input compact"
                bind:value={entry.matchMode}
                aria-label={m.smartPlaylist.group}
                disabled={isSaving}
              >
                {#each matchModes as mode (mode)}
                  <option value={mode}>{m.smartPlaylist.groupMatchModes[mode]}</option>
                {/each}
              </select>
              <button
                type="button"
                class="btn-icon remove"
                onclick={() => remove(entry.key)}
                title={m.smartPlaylist.removeGroup}
                aria-label={m.smartPlaylist.removeGroup}
                disabled={isSaving}
              >
                <Icon name="close" class="w-4 h-4" />
              </button>
            </div>
            <ul class="rules">
              {#each entry.drafts as draft (draft.key)}
                {@render ruleRow(draft)}
              {/each}
            </ul>
            <button
              type="button"
              class="btn-secondary add"
              onclick={() => addRule(entry.drafts)}
              disabled={isSaving || drafts.length >= MAX_RULES}
            >
              {m.smartPlaylist.addRule}
            </button>
          </li>
        {:else}
          {@render ruleRow(entry)}
        {/if}
      {/each}
    </ul>

    {#if drafts.length === 0}
      <p class="hint">{m.smartPlaylist.noRules}</p>
    {/if}

    <div class="add-buttons">
      <button
        type="button"
        class="btn-secondary add"
        onclick={() => addRule(entries)}
        disabled={isSaving || drafts.length >= MAX_RULES}
      >
        {m.smartPlaylist.addRule}
      </button>
      <button
        type="button"
        class="btn-secondary add"
        onclick={addGroup}
        title={m.smartPlaylist.addGroupTitle}
        disabled={isSaving || drafts.length >= MAX_RULES}
      >
        {m.smartPlaylist.addGroup}
      </button>
    </div>
    {#if drafts.some((draft) => RULE_FIELDS[draft.field].kind === 'text' && needsValue(draft))}
      <p class="hint">{m.smartPlaylist.textHint}</p>
    {/if}
    {#if drafts.some((draft) => RULE_FIELDS[draft.field].kind === 'date' && draft.op === 'between')}
      <p class="hint">{m.smartPlaylist.dateRangeHint}</p>
    {/if}

    <div class="section-header">
      <h3 class="section-title">{m.smartPlaylist.order}</h3>
    </div>
    <div class="options">
      <select
        class="form-input compact"
        value={order.field}
        onchange={(e) =>
          (order = initialOrder(e.currentTarget.value as (typeof ORDER_FIELDS)[number]))}
        aria-label={m.smartPlaylist.order}
        disabled={isSaving}
      >
        {#each ORDER_FIELDS as field (field)}
          <option value={field}>{orderFieldLabel(field)}</option>
        {/each}
      </select>
      {#if isDirected(order.field)}
        <select
          class="form-input compact"
          value={order.descending ? 'descending' : 'ascending'}
          onchange={(e) =>
            (order = { ...order, descending: e.currentTarget.value === 'descending' })}
          aria-label={m.smartPlaylist.order}
          disabled={isSaving}
        >
          <option value="ascending">{m.smartPlaylist.ascending}</option>
          <option value="descending">{m.smartPlaylist.descending}</option>
        </select>
      {/if}
      <label class="check">
        <input type="checkbox" class="w-4 h-4" bind:checked={isLimited} disabled={isSaving} />
        {m.smartPlaylist.limit}
      </label>
      {#if isLimited}
        <input
          type="text"
          inputmode="numeric"
          class="form-input number"
          bind:value={limit}
          aria-label={m.smartPlaylist.limit}
          autocomplete="off"
          disabled={isSaving}
        />
        <span class="unit">{m.smartPlaylist.limitUnit}</span>
      {/if}
    </div>
    {#if isLimited}
      <p class="hint">{m.smartPlaylist.orderHint}</p>
    {/if}
  </form>

  {#if hasTriedSaving && nameError}
    <div class="message-error mt-3" role="alert">{nameError}</div>
  {:else if inputError}
    <div class="message-error mt-3" role="alert">{inputError}</div>
  {/if}

  <p class="count" aria-live="polite">
    {#if result.rules === null}
      &nbsp;
    {:else if matchCount === null}
      {m.smartPlaylist.counting}
    {:else}
      {m.smartPlaylist.matchCount(matchCount)}
    {/if}
  </p>

  {#snippet footer()}
    <button type="button" class="btn-secondary" onclick={onClose} disabled={isSaving}>
      {m.common.cancel}
    </button>
    <button type="submit" form="smart-playlist-form" class="btn-primary" disabled={isSaving}>
      {#if isSaving}
        {m.common.saving}
      {:else}
        {target ? m.common.save : m.smartPlaylist.create}
      {/if}
    </button>
  {/snippet}
</Modal>

<style>
  @reference "../../app.css";

  .section-header {
    @apply flex items-center justify-between gap-3 mt-2 mb-2;
    min-height: 2.25rem;
  }

  .section-title {
    @apply m-0 text-sm font-semibold text-text-secondary;
  }

  .inline {
    @apply flex items-center gap-2;
  }

  .rules {
    @apply list-none m-0 p-0 flex flex-col gap-2;
  }

  /* 1つの条件（項目・比べ方・値・削除） */
  .rule {
    @apply grid items-center gap-2 p-2 rounded border border-border bg-base-300;
    grid-template-columns: minmax(8rem, 11rem) minmax(8rem, 11rem) minmax(0, 1fr) auto;
  }

  .rule.invalid {
    @apply border-error;
  }

  .rule-value {
    @apply flex items-center gap-2 min-w-0;
  }

  /* 条件のまとまり（中の条件の組み合わせ方・条件の一覧・条件を足すボタン） */
  .group {
    @apply p-2 rounded border border-border;
  }

  .group-header {
    @apply flex items-center justify-between gap-2 mb-2;
  }

  /* 選ぶ内容に合わせた幅にする（`.form-input`は、既定で幅いっぱいになる） */
  .compact {
    @apply w-auto;
  }

  .number {
    @apply w-24 text-right;
  }

  .date {
    @apply flex-1 min-w-0 px-2;
  }

  .unit {
    @apply text-sm text-text-muted whitespace-nowrap;
  }

  .remove {
    @apply w-8 h-8 p-0;
  }

  .add {
    @apply mt-2;
  }

  .add-buttons {
    @apply flex flex-wrap gap-2;
  }

  .options {
    @apply flex flex-wrap items-center gap-x-3 gap-y-2;
  }

  .check {
    @apply flex items-center gap-2 ml-3 text-sm text-text-secondary cursor-pointer whitespace-nowrap;
  }

  .hint {
    @apply mt-2;
  }

  .count {
    @apply mt-4 mb-0 text-sm text-text-secondary;
  }
</style>
