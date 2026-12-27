<script lang="ts">
  import { page } from '$app/state';
  import TagValueTracksPage from '#lib/components/library/TagValueTracksPage.svelte';
</script>

<!--
  SvelteKitがルートパラメータをデコード済みのため、再デコードしない
  （再デコードすると「100% Rock」のような'%'を含むジャンル名でURIErrorになる）
-->
<TagValueTracksPage type="genre" name={page.params.genre ?? ''} />
