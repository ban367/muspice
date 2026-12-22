<!--
  @component ProgressBar
  進み具合のバー（割合の分かる処理）。読み上げの属性（`role="progressbar"`と今の値）を、いつも付ける。

  - `size="small"`（既定）: 細いバー（ダイアログの下・設定の項目の中）
  - `size="large"`: 太いバー（進み具合だけを出す画面の主役。取り込み・デバイスの同期）
  割合は`#lib/utils/progress`の`progressPercent`で求める（0〜100の整数）。
-->
<script lang="ts">
  interface Props {
    /** 進んだ割合（0〜100） */
    percent: number;
    /** 何の進み具合か（読み上げに使う） */
    label: string;
    size?: 'small' | 'large';
    /** 外側の余白など（Tailwindのクラス） */
    class?: string;
  }

  let { percent, label, size = 'small', class: className = '' }: Props = $props();
</script>

<div
  class={['progress-bar', size, className]}
  role="progressbar"
  aria-label={label}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={percent}
>
  <div class="progress-fill" style="width: {percent}%"></div>
</div>

<style>
  @reference "../../../app.css";

  .progress-bar {
    @apply w-full rounded-full overflow-hidden;
  }

  .progress-bar.small {
    @apply h-1.5 bg-surface-active;
  }

  .progress-bar.large {
    @apply h-6 bg-base-400;
  }

  .progress-fill {
    @apply h-full bg-primary transition-[width] duration-300;
  }
</style>
