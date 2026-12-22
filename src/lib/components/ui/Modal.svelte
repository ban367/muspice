<!--
  @component Modal
  ネイティブの<dialog>（showModal）で表示する共通モーダル。
  Escキーで閉じる操作・背面の操作の無効化（フォーカスもモーダル内に閉じ込める）・
  最前面への表示・閉じた後のフォーカスの復帰はブラウザが担う。背景のクリックでも閉じる。

  表示状態は呼び出し側が持つ。閉じる操作（Escキー・背景クリック・×ボタン）があると
  `onClose`が呼ばれるので、呼び出し側で`open`をfalseにする。

  開いたときは`data-autofocus`を付けた要素にフォーカスする（ない場合はブラウザの既定どおり
  最初のフォーカス可能な要素。ヘッダーがあれば×ボタン）。

  `guardInput`を付けると、中の入力欄を書き換えた後は、Escキー・背景クリックで閉じる前に、破棄するかを
  確かめる（入力の多いダイアログで、弾みで閉じて入力を失わないように。×ボタンと、呼び出し側の
  「キャンセル」は、そのまま閉じる）。
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import { m } from '#lib/i18n/i18n.svelte.js';
  import DiscardConfirm from './DiscardConfirm.svelte';

  interface Props {
    /** 表示するか */
    open: boolean;
    /** 閉じる操作があったときに呼ばれる */
    onClose: () => void;
    /** ヘッダーに表示するタイトル（省略時はヘッダーを表示しない） */
    title?: string;
    /** タイトルの前に表示するアイコン */
    titleIcon?: Snippet;
    /** タイトルがない場合のダイアログの名前（スクリーンリーダー向け） */
    label?: string;
    /** falseのとき閉じる操作を受け付けない（処理中など） */
    dismissible?: boolean;
    /** 中の入力欄を書き換えた後は、Escキー・背景クリックで閉じる前に確かめるか */
    guardInput?: boolean;
    /** パネルに追加するクラス（幅の指定など） */
    class?: string;
    /** 本文を包む要素のクラス（独自のレイアウトにする場合に差し替える） */
    bodyClass?: string;
    /** 本文 */
    children: Snippet;
    /** フッター（ボタン類） */
    footer?: Snippet;
  }

  let {
    open,
    onClose,
    title,
    titleIcon,
    label,
    dismissible = true,
    guardInput = false,
    class: className = 'max-w-xl',
    bodyClass = 'p-6 overflow-y-auto flex-1',
    children,
    footer
  }: Props = $props();

  const titleId = $props.id();

  let dialog = $state<HTMLDialogElement>();

  /** 開いてから、中の入力欄が書き換えられたか（`guardInput`の時に、閉じる前に確かめるかを決める） */
  let hasInput = $state(false);
  /** 破棄するかを確かめているか */
  let isConfirmingDiscard = $state(false);

  // 閉じたら、次に開く時のために戻す
  $effect(() => {
    if (!open) {
      hasInput = false;
      isConfirmingDiscard = false;
    }
  });

  // 表示状態をdialog要素に反映する
  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      dialog.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });

  /**
   * 閉じる操作を受け付ける
   * @param isExplicit - 閉じると分かって押した操作か（×ボタン）。Escキー・背景クリックは、入力を
   *   書き換えた後なら、破棄するかを確かめる（`guardInput`）
   */
  function requestClose(isExplicit = false) {
    if (!dismissible) return;
    if (guardInput && hasInput && !isExplicit) {
      isConfirmingDiscard = true;
      return;
    }
    onClose();
  }

  // Escキー: 閉じるかどうかは呼び出し側の状態で決めるため、ブラウザによる自動クローズは止める
  function handleCancel(event: Event) {
    event.preventDefault();
    // 破棄するかを確かめている間のEscキーは、編集に戻る
    if (isConfirmingDiscard) {
      isConfirmingDiscard = false;
      return;
    }
    requestClose();
  }

  // ブラウザがcancelを止めずに閉じた場合（連続したEscキーなど）も表示状態と食い違わないようにする
  function handleClose() {
    if (!open) return;
    if (dismissible && !(guardInput && hasInput)) {
      onClose();
    } else {
      // 閉じられない間・入力を書き換えた後は、開き直す（確かめずに、入力を失わない）
      dialog?.showModal();
    }
  }

  /**
   * 背景（::backdrop）のクリックで閉じる（キーボードではEscキーが同じ役割を持つ）
   *
   * 背景のクリックはdialog要素自身へのクリックとして届く。パネル内で押して背景で離した
   * 場合（文字選択のドラッグなど）に閉じないよう、押した位置も背景だったときに限る。
   */
  function closeOnBackdropClick(node: HTMLDialogElement) {
    let pressedOnBackdrop = false;
    const handlePointerDown = (event: PointerEvent) => {
      pressedOnBackdrop = event.target === node;
    };
    const handleClick = (event: MouseEvent) => {
      if (pressedOnBackdrop && event.target === node) requestClose();
      pressedOnBackdrop = false;
    };
    node.addEventListener('pointerdown', handlePointerDown);
    node.addEventListener('click', handleClick);
    return () => {
      node.removeEventListener('pointerdown', handlePointerDown);
      node.removeEventListener('click', handleClick);
    };
  }
</script>

<dialog
  bind:this={dialog}
  class="modal-dialog"
  aria-labelledby={title ? titleId : undefined}
  aria-label={title ? undefined : label}
  oncancel={handleCancel}
  onclose={handleClose}
  {@attach closeOnBackdropClick}
>
  {#if open}
    <!-- 入力欄の書き換え（中の`input`・`change`）を受け取り、閉じる前に確かめるかを決める -->
    <div
      class="modal-content relative {className}"
      oninput={() => (hasInput = true)}
      onchange={() => (hasInput = true)}
    >
      {#if title}
        <div class="flex justify-between items-center p-6 border-b border-border">
          <h3
            id={titleId}
            class="m-0 text-xl font-semibold text-text-primary flex items-center gap-2"
          >
            {@render titleIcon?.()}
            {title}
          </h3>
          <button
            class="btn-icon w-8 h-8"
            onclick={() => requestClose(true)}
            disabled={!dismissible}
            aria-label={m.common.close}
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              class="w-5 h-5"
              fill="none"
              viewBox="0 0 24 24"
              stroke="currentColor"
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M6 18L18 6M6 6l12 12"
              />
            </svg>
          </button>
        </div>
      {/if}

      <div class={bodyClass}>
        {@render children()}
      </div>

      {#if footer}
        <div class="flex justify-end gap-3 p-6 border-t border-border">
          {@render footer()}
        </div>
      {/if}

      {#if isConfirmingDiscard}
        <DiscardConfirm onDiscard={onClose} onKeep={() => (isConfirmingDiscard = false)} />
      {/if}
    </div>
  {/if}
</dialog>

<style>
  @reference "../../../app.css";

  /* dialog要素を画面全体に広げ、その中央上寄りにパネルを置く（余白部分のクリックが背景のクリックになる） */
  .modal-dialog {
    @apply fixed inset-0 m-0 h-full w-full max-h-none max-w-none border-0 bg-transparent;
    padding: 4rem 2rem calc(4rem + var(--spacing-player-height)) 2rem;
  }

  .modal-dialog[open] {
    @apply flex items-start justify-center;
  }

  .modal-dialog::backdrop {
    @apply bg-black/80;
  }
</style>
