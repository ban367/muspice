<script lang="ts">
  import { page } from '$app/state';
  import TagValueTracksPage from '#lib/components/library/TagValueTracksPage.svelte';
</script>

<!-- SvelteKitがルートパラメータをデコード済みのため、再デコードしない（ジャンルの画面と同じ） -->
<TagValueTracksPage type="composer" name={page.params.composer ?? ''} />
