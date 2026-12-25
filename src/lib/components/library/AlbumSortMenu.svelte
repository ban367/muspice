<!--
  @component AlbumSortMenu
  アルバムの並び順を選ぶボタン（ADR-177）。今の並び順（項目と向き）をボタンに出し、押すと、項目
  （名前・アーティスト・年・追加日）と昇順 / 降順を選ぶメニューを開く。選べる項目は、置く画面が渡す。
-->
<script lang="ts">
  import {
    BaseContextMenu,
    Icon,
    MenuHeading,
    MenuRadioGroup,
    MenuRadioItem,
    MenuSeparator
  } from '#lib/components/ui/index.js';
  import {
    albumSortFieldLabel,
    initialAlbumSortDirection,
    type AlbumSort,
    type AlbumSortField
  } from '#lib/utils/albumSort.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 選べる項目（メニューに出す順） */
    fields: readonly AlbumSortField[];
    sort: AlbumSort;
    onChange: (sort: AlbumSort) => void;
    /** 高さの限られた見出しに出すか（ボタンを低くする） */
    compact?: boolean;
  }

  let { fields, sort, onChange, compact = false }: Props = $props();

  const label = $derived(
    m.library.albumSort.current(albumSortFieldLabel(sort.field), sort.direction === 'desc')
  );

  let menu = $state<{ x: number; y: number } | null>(null);

  function openMenu(event: MouseEvent) {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: rect.left, y: rect.bottom + 4 };
  }

  /** 項目を選ぶ（向きは、その項目の最初の向きにする。同じ項目を選び直した時は、向きを変えない） */
  function selectField(value: string) {
    const field = fields.find((candidate) => candidate === value);
    if (field === undefined || field === sort.field) return;
    onChange({ field, direction: initialAlbumSortDirection(field) });
  }

  function selectDirection(value: string) {
    if (value === 'asc' || value === 'desc') onChange({ ...sort, direction: value });
  }
</script>

<button
  type="button"
  class={['sort-button', { compact }]}
  title={label}
  aria-label={label}
  aria-haspopup="menu"
  onclick={openMenu}
>
  <Icon name="swap" class="w-4 h-4" />
  <span>{albumSortFieldLabel(sort.field)}</span>
  <span aria-hidden="true">{sort.direction === 'asc' ? '↑' : '↓'}</span>
</button>

{#if menu}
  <BaseContextMenu x={menu.x} y={menu.y} onClose={() => (menu = null)}>
    <MenuHeading>{m.library.albumSort.title}</MenuHeading>
    <MenuRadioGroup value={sort.field} onValueChange={selectField}>
      {#each fields as field (field)}
        <MenuRadioItem value={field}>{albumSortFieldLabel(field)}</MenuRadioItem>
      {/each}
    </MenuRadioGroup>
    <MenuSeparator />
    <MenuRadioGroup value={sort.direction} onValueChange={selectDirection}>
      <MenuRadioItem value="asc">{m.library.albumSort.ascending}</MenuRadioItem>
      <MenuRadioItem value="desc">{m.library.albumSort.descending}</MenuRadioItem>
    </MenuRadioGroup>
  </BaseContextMenu>
{/if}

<style>
  @reference "../../../app.css";

  /* 曲の画面のフィルタのボタン（`TrackFilterMenu`）と同じ見た目。幅が狭い時も、文字は折り返さない */
  .sort-button {
    @apply flex items-center gap-1.5 h-9 px-3 shrink-0 whitespace-nowrap bg-base-400 border border-border rounded-md text-sm text-text-muted cursor-pointer transition-colors;
  }

  .sort-button:hover {
    @apply text-text-primary;
  }

  .sort-button.compact {
    @apply h-8 px-2.5;
  }
</style>
