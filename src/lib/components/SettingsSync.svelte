<!--
  @component SettingsSync
  保存済みの設定（言語・テーマ・アクセントカラー）を、このウィンドウに反映する。表示は持たない。
  3つのウィンドウ（メイン・設定・曲の情報の編集画面）のレイアウトが、`QueryClientProvider`の中に置く
  （ウィンドウごとに書くと、反映する項目が食い違う）。

  `live`（既定はtrue）の間は、ほかのウィンドウで保存されると、Rustが送る`SettingsChanged`イベントで
  キャッシュを更新する。イベントを受け取る権限のないウィンドウ（曲の情報の編集画面）は、falseにして、
  開いた時の設定だけを反映する。
-->
<script lang="ts">
  import { stopListening } from '#lib/utils/listen.js';
  import { useQueryClient } from '@tanstack/svelte-query';
  import { events } from '#lib/bindings.js';
  import { receiveSavedSettings, useSettingsQuery } from '#lib/queries/settings.js';
  import { applyAccentColor, applyTheme } from '#lib/utils/theme.js';
  import { applyLanguage } from '#lib/i18n/i18n.svelte.js';

  interface Props {
    /** ほかのウィンドウで保存された設定を、イベントで受け取るか */
    live?: boolean;
  }

  let { live = true }: Props = $props();

  const queryClient = useQueryClient();
  const settingsQuery = useSettingsQuery();

  $effect(() => {
    if (settingsQuery.data) {
      applyAccentColor(settingsQuery.data.accentColor);
    }
  });

  // 言語（変わると、画面の文言が作り直さずに切り替わる）
  $effect(() => {
    const language = settingsQuery.data?.language;
    if (language) applyLanguage(language);
  });

  // テーマ（「OSの設定に従う」の間はOSの配色の変化に追従し、テーマが変わったら追従をやめる）
  $effect(() => {
    const theme = settingsQuery.data?.theme;
    if (theme) return applyTheme(theme);
  });

  $effect(() => {
    if (!live) return;
    const unlisten = events.settingsChanged.listen((event) => {
      void receiveSavedSettings(queryClient, event.payload);
    });
    return () => {
      stopListening(unlisten);
    };
  });
</script>
