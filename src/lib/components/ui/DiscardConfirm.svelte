<!--
  @component DiscardConfirm
  入力した内容を破棄して閉じるかを確かめる、重ねて出す確認（#538）。
  親の要素（`relative`か、ウィンドウ全体）を覆い、「編集に戻る」と「破棄して閉じる」を出す。
  開いた時は「編集に戻る」にフォーカスする（Enter・Escで、破棄しない側になる）。
  OSの確認のダイアログ（dialogプラグイン）を使わないのは、編集画面のウィンドウに、その権限を足さないため。
-->
<script lang="ts">
  import { m } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** 破棄して閉じる */
    onDiscard: () => void;
    /** 編集に戻る */
    onKeep: () => void;
    /** ウィンドウ全体を覆うか（falseなら、親の要素を覆う） */
    fullscreen?: boolean;
  }

  let { onDiscard, onKeep, fullscreen = false }: Props = $props();

  const messageId = $props.id();

  /** 開いた時に、「編集に戻る」にフォーカスする */
  function focusOnMount(node: HTMLElement) {
    node.focus();
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    onKeep();
  }
</script>

<div
  class={['discard-overlay', fullscreen ? 'fixed' : 'absolute']}
  role="alertdialog"
  aria-modal="true"
  aria-describedby={messageId}
  tabindex="-1"
  onkeydown={handleKeydown}
>
  <div class="discard-box">
    <p id={messageId} class="m-0 text-sm text-text-primary">{m.common.discardConfirm}</p>
    <div class="flex justify-end gap-3 mt-4">
      <button type="button" class="btn-secondary" onclick={onKeep} {@attach focusOnMount}>
        {m.common.keepEditing}
      </button>
      <button type="button" class="btn-danger" onclick={onDiscard}>
        {m.common.discardAndClose}
      </button>
    </div>
  </div>
</div>

<style>
  @reference "../../../app.css";

  .discard-overlay {
    @apply inset-0 z-50 flex items-center justify-center p-6 bg-black/60;
  }

  .discard-box {
    @apply w-full max-w-sm p-5 bg-base-300 border border-border rounded-lg shadow-xl;
  }
</style>
