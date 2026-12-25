<!--
  @component CurrentTrackMarks
  再生中の曲の、お気に入り（ハート）と評価（星）。Now Playingの画面とミニプレーヤーで使う。

  再生キューの曲は、キューに入れた時点の内容のため、評価は全曲の一覧（変更のたびに書き換わる）から、
  お気に入りはお気に入りの一覧から調べる。
-->
<script lang="ts">
  import {
    useFavoriteTracksQuery,
    useSetRatingMutation,
    useTracksQuery
  } from '#lib/queries/tracks.js';
  import type { Track } from '#lib/types/models.js';
  import FavoriteButton from './library/FavoriteButton.svelte';
  import RatingStars from './library/RatingStars.svelte';

  interface Props {
    /** 再生中の曲 */
    track: Track;
    /** ハートの大きさ */
    size?: 'small' | 'medium';
  }

  let { track, size = 'medium' }: Props = $props();

  const tracksQuery = useTracksQuery();
  const favoritesQuery = useFavoriteTracksQuery();
  const setRatingMutation = useSetRatingMutation();

  const rating = $derived(
    tracksQuery.data?.find((candidate) => candidate.id === track.id)?.rating ?? track.rating ?? 0
  );
  const isFavorite = $derived(
    (favoritesQuery.data ?? []).some((candidate) => candidate.id === track.id)
  );
</script>

<div class="flex items-center gap-3">
  <FavoriteButton trackId={track.id} {isFavorite} {size} />
  <RatingStars
    {rating}
    onChange={(value) => setRatingMutation.mutateAsync({ trackId: track.id, rating: value })}
  />
</div>
