<!--
  @component TrackNarrowingControls
  曲の一覧の中を絞り込む入力（フィルタのボタンと検索欄）。曲の画面のほかの、曲の一覧を出す画面の
  見出しに置く（ADR-187）。状態は、画面が`useTrackNarrowing`で作って渡す。
-->
<script lang="ts">
  import type { TrackNarrowing } from '#lib/utils/trackNarrowing.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import SearchBox from './SearchBox.svelte';
  import TrackFilterMenu from './TrackFilterMenu.svelte';

  interface Props {
    narrowing: TrackNarrowing;
    /** フィルタに「お気に入りのみ」を出すか（お気に入りの画面では、意味がないため出さない） */
    showFavoritesOnly?: boolean;
  }

  let { narrowing, showFavoritesOnly = true }: Props = $props();
</script>

<div class="narrowing-controls">
  <TrackFilterMenu
    filters={narrowing.filters}
    onChange={(filters) => (narrowing.filters = filters)}
    hasMusicFolder={narrowing.musicFolderPath !== null}
    {showFavoritesOnly}
  />
  <SearchBox
    value={narrowing.searchTerm}
    onInput={(value) => (narrowing.searchTerm = value)}
    onClear={() => narrowing.clearSearch()}
    placeholder={m.library.searchInList}
  />
</div>

<style>
  @reference "../../../app.css";

  /* 見出しの右側に寄せる。幅が狭い時は検索欄を縮め、それでも入らなければ次の行へ送る
     （`LibraryHeader`と同じ。送るかは、縮めた幅の16remで決まる） */
  .narrowing-controls {
    @apply flex flex-[1_1_16rem] items-center justify-end gap-3 min-w-0;
  }
</style>
