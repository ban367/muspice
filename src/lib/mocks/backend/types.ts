/**
 * ブラウザモック用のバックエンド: コマンドの表・イベント・作る時の設定の型
 */
import type { commands, events } from '#lib/bindings.js';

export type Commands = typeof commands;

export type CommandName = keyof Commands;

export type Events = typeof events;

/** バックエンドが送るイベント（`bindings.ts`の`events`のキー） */
export type MockEventName = keyof Events;

/** イベントの内容（`events.xxx.listen()`のコールバックが受け取る`payload`の型） */
export type MockEventPayload<K extends MockEventName> = Parameters<
  Parameters<Events[K]['listen']>[0]
>[0]['payload'];

export type CommandResult<K extends CommandName> = Awaited<ReturnType<Commands[K]>>;

/** `bindings.ts`の全コマンドを、同じ引数・戻り値で実装するハンドラ表 */
export type MockCommandHandlers = {
  [K in CommandName]: (
    ...args: Parameters<Commands[K]>
  ) => CommandResult<K> | Promise<CommandResult<K>>;
};

export interface MockBackendOptions {
  /**
   * バックエンドからのイベント送信（`importProgress`など。IPCで送る名前は`MOCK_EVENT_NAMES`）
   *
   * 名前と内容は`bindings.ts`の`events`の型で決まるため、Rust側でイベントの名前・項目を変えると、
   * ここが型エラーになる。
   */
  emit: <K extends MockEventName>(event: K, payload: MockEventPayload<K>) => void;
  /** インポート進捗を目視できるようにするための待機。テストでは即時解決に差し替える */
  sleep?: (ms: number) => Promise<void>;
  /** フィクスチャに加えて生成するトラックの数（数万曲のライブラリでの動作確認用） */
  extraTrackCount?: number;
  /**
   * 再生状態（音量・再生キューなど）の保存先。渡すと、再読み込みの後も復元できる
   * （ブラウザでは`sessionStorage`を渡す。省略時は、メモリ上にだけ持つ）
   */
  storage?: Pick<Storage, 'getItem' | 'setItem'>;
  /**
   * 曲の情報の編集画面のウィンドウを開く（`openTrackEditor`。ブラウザでは、別のウィンドウで
   * `/track-editor`を開く。編集する曲は`storage`で渡す）
   */
  openWindow?: (path: string) => void;
}

/** M3Uの読み込みで、選んだことにするファイル */
export type MockM3uImportMode = 'partial' | 'clean' | 'cancel';

/** アルバムアートの画像を選ぶ（`pickAlbumArt`）時に、選んだことにする画像 */
export type MockAlbumArtPickMode = 'pick' | 'cancel' | 'tooLarge';

/** ファイルを選ぶインポートで、選んだことにする内容 */
export type MockFileImportMode = 'pick' | 'cancel';
