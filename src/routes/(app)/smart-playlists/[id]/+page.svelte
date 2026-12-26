<!--
  オートプレイリスト（条件で曲を集めるプレイリスト）の画面（ADR-042・ADR-127）。曲の一覧は、ほかの
  曲の一覧と同じ部品（`TrackList`）で表示する。

  - 条件に合う曲を、条件の並び順で出す。曲の並べ替え・削除はできず、条件を編集する
  - 列を押した並べ替えは、表示だけのもの（並び順はオートプレイリストごとに覚える。ADR-039）
  - 開いている間は、曲を取り直さない（評価を下げた曲が、その場で消えない）。条件を変えた時・
    「選び直す」を押した時は、すぐに取り直す
  - 「プレイリストとして保存」で、今の曲を入れた通常のプレイリストを作れる
  - 検索とフィルタで、一覧の中を絞り込める（ADR-187）。見出しの曲数・時間と操作は、絞り込みに関わらず、
    条件に合う曲の全体を指す
-->
<script lang="ts">
  import { mapById } from '#lib/utils/collections.js';
  import { page } from '$app/state';
  import { usePlaylistsQuery } from '#lib/queries/playlists.js';
  import {
    useDeleteSmartPlaylistMutation,
    useReshuffleSmartPlaylistsMutation,
    useSaveSmartPlaylistAsPlaylistMutation,
    useSmartPlaylistTracksQuery,
    useSmartPlaylistsQuery
  } from '#lib/queries/smartPlaylists.js';
  import { useTrackNarrowing } from '#lib/queries/trackNarrowing.svelte.js';
  import TrackList from '#lib/components/library/TrackList.svelte';
  import TrackNarrowingControls from '#lib/components/library/TrackNarrowingControls.svelte';
  import PlaylistIcon from '#lib/components/PlaylistIcon.svelte';
  import PlaylistPageHeader from '#lib/components/PlaylistPageHeader.svelte';
  import PlaylistPageShell from '#lib/components/PlaylistPageShell.svelte';
  import {
    promptSaveAsPlaylistName,
    smartPlaylistDialog
  } from '#lib/stores/smartPlaylist.svelte.js';
  import { playlistExportDialog, playlistInfoDialog } from '#lib/stores/playlistSidebar.svelte.js';
  import { describeOrder, describeRule, type RulePlaylistNames } from '#lib/utils/smartPlaylist.js';
  import type { Playlist, SmartPlaylist } from '#lib/types/models.js';
  import { playNow } from '#lib/stores/player.svelte.js';
  import { deleteSmartPlaylistWithConfirm } from '#lib/utils/playlistActions.js';
  import { trackTotals } from '#lib/utils/trackTotals.js';
  import { smartPlaylistSortViewId } from '#lib/stores/trackListView.svelte.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  // URLからオートプレイリストのIDを取得
  const smartPlaylistId = $derived(page.params.id);

  const smartPlaylistsQuery = useSmartPlaylistsQuery();
  const playlistsQuery = usePlaylistsQuery();
  const deleteMutation = useDeleteSmartPlaylistMutation();
  const reshuffleMutation = useReshuffleSmartPlaylistsMutation();
  const saveAsPlaylistMutation = useSaveSmartPlaylistAsPlaylistMutation();

  const smartPlaylist = $derived(
    smartPlaylistsQuery.data?.find((item) => item.id === smartPlaylistId) ?? null
  );
  const rules = $derived(smartPlaylist?.rules ?? null);
  // 条件を読めなかった場合、バックエンドは「いずれかの条件に合う曲」で条件のないものを返す
  const isUnreadable = $derived(
    rules !== null && rules.matchMode === 'any' && rules.rules.length === 0
  );

  /** 条件にしたプレイリスト・オートプレイリストの名前（条件の説明に出す。消したものはnull） */
  const playlistById = $derived(mapById<Playlist>(playlistsQuery.data ?? []));
  const smartPlaylistById = $derived(mapById<SmartPlaylist>(smartPlaylistsQuery.data ?? []));
  const names: RulePlaylistNames = {
    playlist: (id) => playlistById.get(id)?.name ?? null,
    smartPlaylist: (id) => smartPlaylistById.get(id)?.name ?? null
  };

  // 条件に合う曲（見つかったオートプレイリストの分だけを求める）
  const foundId = $derived(smartPlaylist?.id ?? null);
  const tracksQuery = $derived(foundId === null ? null : useSmartPlaylistTracksQuery(foundId));
  const tracks = $derived(tracksQuery?.data ?? []);
  // 条件に合う曲がない（取得が済んでいる場合だけ）
  const hasNoMatches = $derived(tracksQuery?.data?.length === 0);
  const totalDuration = $derived(trackTotals(tracks).duration);

  // 一覧の中の検索とフィルタ（別のオートプレイリストへ移ったら、解除する）
  const narrowing = useTrackNarrowing(() => smartPlaylistId);

  async function handleDelete() {
    if (!smartPlaylist) return;
    // サイドバーのメニューの削除と同じ操作（確かめてから消し、この画面を開いていたら一覧へ移る）
    await deleteSmartPlaylistWithConfirm(smartPlaylist, (id) => deleteMutation.mutateAsync(id));
  }

  async function handleSaveAsPlaylist() {
    if (!smartPlaylist) return;
    const id = smartPlaylist.id;
    const name = await promptSaveAsPlaylistName(smartPlaylist.name);
    if (name !== null) saveAsPlaylistMutation.mutate({ smartPlaylistId: id, name });
  }
</script>

<PlaylistPageShell
  loading={smartPlaylistsQuery.isLoading}
  error={smartPlaylist ? null : smartPlaylistsQuery.error}
  notFound={smartPlaylist && rules
    ? null
    : { title: m.smartPlaylist.notFound, hint: m.smartPlaylist.notFoundHint }}
>
  {#snippet header()}
    {#if smartPlaylist && rules}
      <PlaylistPageHeader
        name={smartPlaylist.name}
        description={smartPlaylist.description}
        trackCount={tracks.length}
        duration={totalDuration}
        smart
      >
        {#snippet details()}
          <!-- 条件の説明 -->
          <ul class="rule-summary" aria-label={m.smartPlaylist.rules}>
            {#if isUnreadable}
              <li class="rule-chip warning">{m.smartPlaylist.unreadable}</li>
            {:else}
              {#if rules.rules.length > 1}
                <li class="rule-chip mode">{m.smartPlaylist.matchModes[rules.matchMode]}</li>
              {/if}
              {#each rules.rules as rule, index (index)}
                <li class="rule-chip">{describeRule(rule, names)}</li>
              {/each}
              <li class="rule-chip order">{describeOrder(rules)}</li>
            {/if}
          </ul>
        {/snippet}
        {#snippet actions()}
          <button
            class="btn-play-all"
            onclick={() => playNow(tracks)}
            disabled={tracks.length === 0}
          >
            <Icon name="play" class="icon-play" />
            {m.common.playAll}
          </button>
          {#if rules.order.field === 'random' && !isUnreadable}
            <button
              class="btn-action"
              onclick={() => reshuffleMutation.mutate()}
              disabled={reshuffleMutation.isPending}
              title={m.smartPlaylist.reshuffleTitle}
            >
              {m.smartPlaylist.reshuffle}
            </button>
          {/if}
          <button class="btn-action" onclick={() => smartPlaylistDialog.openEdit(smartPlaylist)}>
            {m.smartPlaylist.editRules}
          </button>
          <button
            class="btn-round"
            onclick={handleSaveAsPlaylist}
            disabled={saveAsPlaylistMutation.isPending}
            title={m.smartPlaylist.saveAsPlaylistTitle}
            aria-label={m.smartPlaylist.saveAsPlaylistTitle}
          >
            <Icon name="playlistAdd" class="icon-action" />
          </button>
          <button
            class="btn-round"
            onclick={() => playlistInfoDialog.openSmartPlaylist(smartPlaylist.id)}
            title={m.playlists.editInfo}
            aria-label={m.playlists.editInfo}
          >
            <Icon name="edit" class="icon-action" />
          </button>
          <button
            class="btn-round"
            onclick={() =>
              playlistExportDialog.open({
                kind: 'smartPlaylist',
                id: smartPlaylist.id,
                name: smartPlaylist.name
              })}
            title={m.playlists.exportM3u}
            aria-label={m.playlists.exportM3u}
          >
            <Icon name="export" class="icon-action" />
          </button>
          <button
            class="btn-round btn-delete"
            onclick={handleDelete}
            title={m.smartPlaylist.deleteTitle}
            aria-label={m.smartPlaylist.deleteTitle}
          >
            <Icon name="trash" class="icon-action" />
          </button>
        {/snippet}
        {#snippet search()}
          <TrackNarrowingControls {narrowing} />
        {/snippet}
      </PlaylistPageHeader>
    {/if}
  {/snippet}

  {#if smartPlaylist}
    {#if hasNoMatches}
      <div class="empty-playlist">
        <PlaylistIcon smart class="w-16 h-16 mb-4 opacity-50" />
        <p>{m.smartPlaylist.noMatches}</p>
        <p class="hint">{m.smartPlaylist.noMatchesHint}</p>
      </div>
    {:else}
      <!-- トラック一覧（オートプレイリストを切り替えたら、選択・並び順の設定ごと作り直す） -->
      {#key smartPlaylist.id}
        <TrackList
          tracks={narrowing.apply(tracksQuery?.data ?? null)}
          isLoading={tracksQuery?.isLoading ?? false}
          isError={tracksQuery?.isError ?? false}
          error={tracksQuery?.error ?? null}
          label={smartPlaylist.name}
          viewId="playlist"
          sortViewId={smartPlaylistSortViewId(smartPlaylist.id)}
          defaultColumns={['title', 'artist', 'album', 'duration']}
          defaultSort={null}
          {narrowing}
        />
      {/key}
    {/if}
  {/if}
</PlaylistPageShell>

<style>
  @reference "../../../../app.css";

  /* 条件の説明 */
  .rule-summary {
    @apply flex flex-wrap gap-1.5 list-none m-0 mt-1 p-0;
  }

  .rule-chip {
    @apply px-2 py-0.5 rounded-full border border-border bg-base-400 text-xs text-text-secondary;
  }

  .rule-chip.mode,
  .rule-chip.order {
    @apply border-transparent bg-transparent text-text-muted px-0;
  }

  .rule-chip.warning {
    @apply border-warning text-warning;
  }
</style>
