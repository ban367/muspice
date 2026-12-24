<!--
  重複した曲の画面。タイトルとアーティストが同じで、長さがほぼ同じ曲を、まとまりごとに並べる。
  まとまりは、取得済みの全曲の一覧から計算する（`#lib/utils/duplicates`）。どの曲を残すかは
  利用者が決め、曲のメニュー・Deleteキーから、ライブラリから外す・ファイルを削除する。
-->
<script lang="ts">
  import { PageHeader } from '#lib/components/ui/index.js';
  import { useTracksQuery } from '#lib/queries/tracks.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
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
  </PageHeader>

  <!-- トラックリスト（まとまりの順のまま並べ、まとまりの間に線を引く） -->
  <div class="track-list-container">
    <TrackList
      {tracks}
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
