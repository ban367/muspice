/**
 * バックエンド（Rust）と共有するデータモデル
 *
 * 型定義はtauri-spectaが`src/lib/bindings.ts`へ自動生成したものを、すべて再エクスポートする
 * （型だけ。`commands`・`events`・定数は、`#lib/bindings`から読む）。Rust側で型を足した時に、
 * ここを直す必要はない。手動での型定義は追加せず、Rust側の型を変更して再生成すること。
 * 生成は`npm run tauri dev`（デバッグビルド起動時）または
 * `cargo test export_typescript_bindings`で実行される。
 */
export type * from '#lib/bindings.js';
