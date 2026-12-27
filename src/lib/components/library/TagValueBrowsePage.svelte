<!--
  @component TagValueBrowsePage
  値ごとに曲をまとめる一覧の画面（ジャンル・作曲者の画面で共通。違いは`#lib/utils/tagValues`）。
-->
<script lang="ts">
  import { useTagValuesQuery } from '#lib/queries/tracks.js';
  import { TAG_VALUE_SCREENS, type TagValueType } from '#lib/utils/tagValues.js';
  import LibraryBrowsePage from './LibraryBrowsePage.svelte';
  import TagValueGrid from './TagValueGrid.svelte';

  interface Props {
    type: TagValueType;
  }

  let { type }: Props = $props();

  const screen = $derived(TAG_VALUE_SCREENS[type]);
  const text = $derived(screen.text());

  // 件数（一覧そのものは、`TagValueGrid`が同じキャッシュから読む）
  const query = $derived(useTagValuesQuery(type));
  const count = $derived(query.data?.length ?? 0);
</script>

<LibraryBrowsePage
  title={text.title}
  formatCount={text.formatCount}
  formatCountSummary={text.formatCountSummary}
  searchPlaceholder={text.search}
  displayModePage={screen.displayModePage}
  {count}
  enableCardSizeSlider={false}
>
  {#snippet gridView(displayMode)}
    <TagValueGrid {type} {displayMode} />
  {/snippet}
</LibraryBrowsePage>
