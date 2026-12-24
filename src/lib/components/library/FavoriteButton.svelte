<!--
  @component FavoriteButton
  お気に入りのハート。押すと、その曲をお気に入りにする・お気に入りから外す。
  お気に入りの曲は塗ったハート、そうでない曲は薄い枠のハートで示す。
-->
<script lang="ts">
  import { useSetFavoriteMutation } from '#lib/queries/tracks.js';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import { Icon } from '#lib/components/ui/index.js';

  interface Props {
    trackId: string;
    isFavorite: boolean;
    /** 大きさ（一覧の行は`small`、プレーヤーは`medium`） */
    size?: 'small' | 'medium';
  }

  let { trackId, isFavorite, size = 'small' }: Props = $props();

  const setFavoriteMutation = useSetFavoriteMutation();
  const label = $derived(isFavorite ? m.common.removeFromFavorites : m.common.addToFavorites);

  function toggle(event: MouseEvent) {
    // 行のクリック（選択）として扱わせない
    event.stopPropagation();
    setFavoriteMutation.mutate({ trackIds: [trackId], favorite: !isFavorite });
  }
</script>

<!-- 続けて押しても、行のダブルクリック（再生）として扱わせない -->
<button
  type="button"
  class={[`favorite-button ${size}`, { active: isFavorite }]}
  onclick={toggle}
  ondblclick={(event) => event.stopPropagation()}
  title={label}
  aria-label={label}
  aria-pressed={isFavorite}
>
  <Icon name="heart" filled={isFavorite} />
</button>

<style>
  @reference "../../../app.css";

  .favorite-button {
    @apply inline-flex items-center justify-center shrink-0 bg-transparent border-none p-0 text-base-400 cursor-pointer transition-all;
  }

  .favorite-button:hover {
    @apply scale-125 text-text-secondary;
  }

  .favorite-button.active,
  .favorite-button.active:hover {
    @apply text-error;
  }

  .favorite-button.small :global(svg) {
    @apply w-4 h-4;
  }

  .favorite-button.medium :global(svg) {
    @apply w-5 h-5;
  }
</style>
