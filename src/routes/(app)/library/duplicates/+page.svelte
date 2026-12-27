<!--
  重複した曲の画面。タイトルとアーティストが同じで、長さがほぼ同じ曲を、まとまりごとに並べる。
  まとまりは、取得済みの全曲の一覧から計算する（`#lib/utils/duplicates`）。どの曲を残すかは
  利用者が決め、曲のメニュー・Deleteキーから、ライブラリから外す・ファイルを削除する。
-->
<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import {
    duplicateGroupLookup,
    findDuplicateGroups,
    flattenDuplicateGroups
  } from '#lib/utils/duplicates.js';
  import { m } from '#lib/i18n/i18n.svelte.js';

  const tracksQuery = useTracksQuery();
  const groups = $derived(tracksQuery.data ? findDuplicateGroups(tracksQuery.data) : null);
  const tracks = $derived(groups ? flattenDuplicateGroups(groups) : null);
  const groupOf = $derived(duplicateGroupLookup(groups ?? []));

  // 一覧の中の検索とフィルタ。どの曲を残すかを比べる画面のため、1曲でも合えば、まとまりごと出す
  const narrowing = useTrackNarrowing();
  const shownTracks = $derived(
    groups && narrowing.isActive
      ? flattenDuplicateGroups(groups.filter((group) => narrowing.apply(group.tracks).length > 0))
      : tracks
  );
</script>

<div class="duplicates-page">
  <!-- ヘッダー -->
  <PageHeader screen="duplicates">
    {#snippet description()}
      {#if groups && tracks && groups.length > 0}
        {m.library.duplicatesSummary(groups.length, tracks.length)} ·
      {/if}
      {m.library.duplicatesDescription}
    {/snippet}
    <TrackNarrowingControls {narrowing} />
  </PageHeader>

  <!-- トラックリスト（まとまりの順のまま並べ、まとまりの間に線を引く） -->
  <div class="track-list-container">
    <TrackList
      tracks={shownTracks}
      isLoading={tracksQuery.isLoading}
      isError={tracksQuery.isError}
      error={tracksQuery.error}
      emptyMessage={m.library.noDuplicates}
      emptyHint={m.library.noDuplicatesHint}
      viewId="duplicates"
      defaultColumns={[
        'title',
        'artist',
        'album',
        'duration',
        'format',
        'bitrate',
        'fileSize',
        'filePath'
      ]}
      defaultSort={null}
      label={m.library.duplicates}
      {groupOf}
      {narrowing}
    />
  </div>
</div>

<style>
  @reference "../../../../app.css";
  .duplicates-page {
    @apply flex flex-col h-full;
  }

  .track-list-container {
    @apply flex-1 overflow-hidden px-4;
  }
</style>
