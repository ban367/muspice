# 実装方針: 技術スタック・ディレクトリ・規約・テスト

## 技術スタック

| 層                     | 技術                                                                            | バージョン（2026-12-25時点。正は`package.json`・`Cargo.toml`） | 備考                                                                                                                                                                                                                                                             |
| ---------------------- | ------------------------------------------------------------------------------- | -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| フロントエンド         | SvelteKit + Svelte + TypeScript                                                 | `@sveltejs/kit` 3.5.x / `svelte` 5.61.x / TS 6.0.x             | SPA構成（adapter-static）。TS 7は、typescript-eslintが対応するまで見送る（peerが`typescript` 6.0まで。svelte-check・SvelteKitは対応済み）                                                                                                                        |
| ビルド                 | Vite                                                                            | 8.4.x                                                          | Tailwindは`@tailwindcss/vite`経由（PostCSS設定なし）                                                                                                                                                                                                             |
| テスト                 | Vitest                                                                          | 5.1.x                                                          | ストア・ユーティリティの単体テスト                                                                                                                                                                                                                               |
| 開発・ビルドの実行環境 | Node.js                                                                         | `.node-version`の版（26系のLTS）                               | ビルド・テスト・開発サーバーを動かす。版は`.node-version`で固定する（「ツールチェーンの版」）                                                                                                                                                                    |
| UIスタイル             | TailwindCSS                                                                     | 4.3.x                                                          | 部品のクラス集（DaisyUIなど）は使わない（ADR-055）。`@apply`運用に制限あり                                                                                                                                                                                       |
| UI部品（動作）         | Bits UI                                                                         | 2.24.x                                                         | ヘッドレス（スタイルなし）。メニュー・パネル・タブで使う（ADR-056）                                                                                                                                                                                              |
| データ取得             | TanStack Query（Svelte）                                                        | 6.4.x                                                          | Queryキャッシュ/再取得制御                                                                                                                                                                                                                                       |
| デスクトップ基盤       | Tauri + tauri-specta                                                            | 2.13.x / 2.0.0-rc.30                                           | 型付きコマンド呼び出しを自動生成                                                                                                                                                                                                                                 |
| バックエンド           | Rust                                                                            | `rust-toolchain.toml`の版（edition 2024）                      | コアロジック/DBアクセス。版は`rust-toolchain.toml`で固定する（「ツールチェーンの版」）                                                                                                                                                                           |
| DB                     | SQLite + FTS5                                                                   | rusqlite 0.44（bundled）                                       | 全文検索・ローカル保存                                                                                                                                                                                                                                           |
| メタデータ             | lofty                                                                           | 0.26                                                           | タグ読み書き/アルバムアート抽出                                                                                                                                                                                                                                  |
| フォルダの監視         | notify-debouncer-mini（notify）                                                 | 0.8（notify 9）                                                | ライブラリフォルダの変更の自動反映                                                                                                                                                                                                                               |
| ウィンドウの状態       | tauri-plugin-window-state                                                       | 2.5.x                                                          | メインウィンドウ・編集画面のサイズ・位置の記憶（Rust側のみ）                                                                                                                                                                                                     |
| 常駐・ホットキー・通知 | tauri（`tray-icon`） / tauri-plugin-global-shortcut / tauri-plugin-notification | 2 / 2.4.x / 2.8.x                                              | メニューバー（トレイ）のアイコン / グローバルホットキー / 曲が変わった時の通知（どれもRust側のみ。ADR-046）                                                                                                                                                      |
| デバイスへの転送       | fs4 / unicode-normalization / libc                                              | 1.1 / 0.1 / 0.2                                                | 転送先の空き容量の取得 / ファイル名のNFC正規化 / 管理ファイルをリンクをたどらず・待たずに開くフラグの値                                                                                                                                                          |
| M3Uの読み込み          | encoding_rs                                                                     | 0.8                                                            | UTF-8以外（Shift_JIS・UTF-16）で書かれたM3Uの文字コードの変換                                                                                                                                                                                                    |
| ライブラリのXML        | plist                                                                           | 1.10                                                           | iTunes形式のライブラリXML（プロパティリスト）の読み込み。Tauriが使っているものと同じ                                                                                                                                                                             |
| 再生エンジン           | symphonia / cpal / rubato / rtrb                                                | 0.6 / 0.18 / 5 / 0.4                                           | デコード / 出力 / サンプルレートの変換 / リングバッファ。Opusは`symphonia-adapter-libopus` 0.3（libopusを同梱。ビルドにCコンパイラとcmakeが要る）。WavPackは`wavicle` 0.2（デコーダーだけ。MPL-2.0。ADR-174）、APEは`ape-decoder` 0.3（どちらも純Rust。ADR-047） |
| メディアキー           | objc2-media-player（objc2）                                                     | 0.3（objc2 0.6）                                               | macOSのNow Playing・リモートコマンド（MediaPlayerフレームワーク）。macOSだけの依存で、Tauriが使っているobjc2系のクレートとそろえる                                                                                                                               |
| 曲の解析               | MusicUnderstanding（Swift。`swift/music_analysis.swift`）                       | macOS 27のSDK（Xcode 27）                                      | 曲のテンポ・キー・ペースの解析（AIシャッフルの「似た曲」。ADR-104）。`build.rs`が`swiftc`で静的ライブラリにビルドしてリンクする。SDKにない時は組み込まず、解析を使えないものとして動く                                                                           |

## ディレクトリ構成

```text
scripts/
├── tauri.mjs                 # Tauri CLIを呼ぶ（`npm run tauri`）。開発の起動（`dev`）には、開発用の設定を重ねる（ADR-166）
├── third-party-licenses.mjs  # 依存ライブラリのライセンスの一覧を作る（Rustは`cargo metadata`、npmはバンドルに入ったモジュールから。受け入れるライセンスの検査も行う。ADR-091）
├── spdx/                     # ライセンスの文が入っていない依存を補う、標準のライセンス文
├── npm-audit.mjs             # npmの依存の脆弱性の監査（`audit.yml`が実行する。受容済みのアドバイザリを除いて判定する）
├── report-audit-failure.mjs  # 定期の監査が失敗した時に、Issueで知らせる（`audit.yml`が実行する）
├── verify.mjs                # 変更の前後に流すチェックを、CIと同じ並びで流す（`npm run verify`。先に、`node_modules`が`package-lock.json`と合っているかを確かめる）
├── check-node-version.mjs    # `.node-version`が、同じメジャーの最新の版より遅れていないかを確かめ、Issueで知らせる（`node-version.yml`が実行する。ADR-124）
├── github-issues.mjs         # ワークフローがIssueを立てる時の共通の処理（`gh`の実行・ワークフローが立てたIssueかの判定）
└── cloud-setup.sh            # クラウドのセッション（Ubuntu）に、Node.js・Rust・システムのパッケージを入れる（ADR-175）
```

```text
src/
├── hooks.client.ts        # dev:mock時のみTauri IPCモックを初期化。受け止められなかったエラーをログファイルに残す（ADR-089）
├── routes/
│   ├── +layout.svelte     # すべてのウィンドウの土台（描画の例外を受け止めるエラー境界。ADR-089）
│   ├── +error.svelte      # 読み込み・移動の間のエラーと、存在しない画面の表示
│   ├── (app)/
│   │   ├── devices/       # 転送先デバイスのページ
│   │   ├── library/
│   │   ├── playlists/
│   │   └── smart-playlists/ # オートプレイリストの画面（ADR-127）
│   ├── settings/
│   └── track-editor/      # 曲の情報の編集画面（別のウィンドウ）
└── lib/
    ├── bindings.ts        # tauri-spectaによる生成物（編集禁止）
    ├── components/
    │   ├── ui/
    │   ├── library/
    │   └── rightSidebar/  # 右サイドバーのパネルと、パネルの共通の枠（SidePanel*。ADR-079）
    ├── i18n/              # 多言語化（i18n.svelte.ts と messages/ja.ts・en.ts）
    ├── mocks/             # ブラウザ確認用のTauri IPCモック（dev:mock専用）
    ├── queries/
    ├── stores/
    ├── testing/           # テスト用の共通の処理（曲のデータを作る`factories`・使っていないメッセージを探す`messageUsage`。アプリのコードからは使わない）
    ├── types/
    └── utils/

src-tauri/
├── Info.plist             # バンドルの`Info.plist`に足す項目（対応する言語の宣言（ADR-109）・AppleScriptを有効にする（ADR-186））
└── scripting/Muspice.sdef # AppleScriptの辞書（バンドルの`Resources`へ入れる）

src-tauri/swift/
└── music_analysis.swift   # 曲の解析（MusicUnderstanding）をC言語の関数として公開する（build.rsがビルドする。ADR-104）

src-tauri/src/
├── commands/
│   ├── mod.rs             # コマンドの公開（re-export）と、共通の処理（ダイアログ・`run_blocking`）
│   ├── ai.rs              # 曲の解析（開始・中止・状態・結果の削除）とAIシャッフルの選曲
│   ├── album_art.rs       # アルバムアートの埋め込み・取り除き・情報の取得（ADR-035）
│   ├── backup.rs          # ライブラリのデータのバックアップの保存・復元するファイルの確認と復元（ADR-073）、自動のバックアップの追加の保存先（ADR-180）
│   ├── convert.rs         # 形式の変換（計画の取得・書き出し・置き換え・実行の状態。ADR-054）
│   ├── device_tags.rs     # デバイス側で変えられたタグの確認と、ライブラリへの反映（ADR-195）
│   ├── devices.rs         # 転送先デバイスの登録・設定・同期
│   ├── import.rs
│   ├── library_export.rs  # ライブラリの一覧の書き出し（XML・CSV）
│   ├── library_folders.rs
│   ├── library_xml.rs     # iTunes形式のライブラリXMLの取り込み（ADR-033）
│   ├── loudness.rs        # 音量（ラウドネス）の解析の開始・中断・状態（ADR-053）
│   ├── m3u.rs             # プレイリストのM3Uの読み込み・書き出し（ADR-032）
│   ├── metadata_cmd.rs
│   ├── missing_tracks.rs  # 見つからない曲（ファイルの場所の指定・フォルダから探す・一覧からの削除。ADR-117）
│   ├── music_folder.rs    # 音楽フォルダ（新しい曲を置く宛先）の設定と、書式の例（ADR-068）
│   ├── organize.rs        # ファイルの整理（計画の取得・実行・中止。ADR-052・ADR-070）
│   ├── playback.rs        # 再生エンジンのコマンド
│   ├── removed_tracks.rs  # ライブラリから削除した曲の一覧と、ライブラリへ戻す操作（ADR-141）
│   ├── player.rs
│   ├── playlist_cmd.rs
│   ├── settings.rs
│   ├── smart_playlist_cmd.rs # オートプレイリストのコマンド（ADR-127）
│   ├── stats.rs
│   ├── system.rs
│   ├── track_editor.rs    # 曲の情報の編集画面（別のウィンドウ）を開く・前後の曲へ移る（ADR-094・ADR-119）
│   └── tracks.rs
├── main.rs
├── lib.rs
├── ai_shuffle.rs          # AIシャッフルの選曲（選び方・近さ・候補・乱数。ADR-104）
├── album_art.rs           # アルバムアートの配信（albumartプロトコル）・フォルダの画像の検索・キャッシュ
├── atomic_file.rs         # 一時ファイルに書いて、ディスクへ書き出してから置き換える（アプリのデータ: `replace_file`。利用者が選んだ場所への書き出し: `write_exported_file`）
├── app_delegate.rs        # アプリのデリゲート（taoのクラス）にメソッドを足す（Dockのメニューと、終了の前の確認で使う。macOSだけでコンパイルする。ADR-193）
├── ape_tag.rs             # APEv2タグ（WavPack・APE）の読み書き（BPM・評価・画像と、アプリが扱わない項目の保持。ADR-047）
├── backup.rs              # ライブラリのデータ（DB・設定）のバックアップの作成・確認、復元の用意と起動時の置き換え、自動のバックアップ（ADR-073）
├── backup_folder.rs       # 自動のバックアップの追加の保存先（選んだフォルダと記録・写す処理・世代の整理・作れていない時の通知。ADR-180）
├── cancel_scope.rs        # 実行中の処理の中止の印を、その処理を実行しているスレッドにだけ見せる仕組み（取り込み・再スキャンの中止。ADR-142）
├── copy_temp.rs           # コピーの途中のファイルの名前（`.<UUID>.copying.part`）と、残ったファイルの掃除（音楽フォルダ・デバイス）
├── datetime.rs            # 日時（jiff）。DBに書くRFC 3339の文字列の形と、DBの日時の読み方（ADR-131）
├── db.rs                  # DBを開く・表を作る（スキーマ）。SQLの層の書き込みをまとめる`atomically`（セーブポイント。ADR-159）
├── device.rs              # 転送先デバイスの記録（SQL）と同期の実行状態
├── device_manifest.rs     # デバイス側の管理ファイル（.muspice/manifest.json）
├── device_sync.rs         # デバイス上の配置と差分の計算（ファイルシステムに触れない）
├── device_tags.rs         # デバイス側でタグが変えられた曲を見つける処理（ADR-195）
├── device_transfer.rs     # 同期の実行（削除・リネーム・コピー・プレイリストの書き出し）
├── diagnostics.rs         # panicと、画面で起きたエラーを、ログファイルに残す（panicフック・量の制限。ADR-089）
├── dock_menu.rs           # Dockのアイコンのメニュー（再生中の曲と再生の操作。macOSだけでコンパイルする。ADR-182）
├── dropped_files.rs       # ウィンドウへドロップされたファイルのパスの受け取り（OSのドラッグ用のペーストボードから読む。macOS。ADR-050）
├── error.rs
├── events.rs
├── fd_limit.rs            # 開けるファイルの数の上限の引き上げ（フォルダの監視が、監視できる数を上限から決めるため。ADR-171）
├── file_organize.rs       # ファイルの整理（書式の解釈・計画・上書きしない移動とコピー・フォルダの片付け。ADR-052・音楽フォルダへ集める。ADR-070）
├── removed_tracks.rs      # ライブラリから削除した曲の記録（SQL。再スキャン・フォルダの取り込みで読み込み直さない。ADR-141）
├── repository.rs
├── resume_positions.rs    # 長い曲の、続きから再生する位置の保存（resume-positions.json。ADR-188）
├── scripting/             # AppleScriptからの操作（ADR-186）
│   ├── mod.rs             # 再生中の曲・音量の保持、準備ができる前の命令の預かり、プレイリストを名前で探す処理
│   ├── macos.rs           # OSとのやり取り（Cocoa Scripting。macOSだけでコンパイルする）
│   └── tests.rs
├── search_text.rs         # 検索用の文字列の正規化（全文検索の表のトリガーが使うSQLの関数）
├── library.rs
├── library_export.rs      # ライブラリの一覧の書き出し（XML・CSVの組み立て）
├── library_folder.rs
├── library_sync.rs        # ライブラリフォルダの変更の自動反映（起動時・定期・監視）
├── loudness.rs            # ラウドネスの測定（ITU-R BS.1770。K特性のフィルターとゲート）と、ReplayGainの値の計算（ADR-053）
├── loudness_scan.rs       # ラウドネスの解析の実行（対象のまとまり・並行しての解析・タグとDBへの書き込み・実行の状態）
├── lyrics.rs              # 表示する歌詞の読み込み（曲と同じ名前の.lrcファイルを優先し、なければ埋め込みの歌詞。ADR-045）
├── library_xml.rs         # iTunes形式のライブラリXMLの読み込み（ほかのプレーヤーの再生回数・追加日・プレイリスト。ADR-033）
├── m3u.rs                 # プレイリストのM3Uの読み込み（文字コードの判定・曲の対応付け）と書き出し（ADR-032）
├── cue.rs                 # CUEシートの読み込み・仮想のパス・走査での音声ファイルの置き換え・曲の内容の組み立て（ADR-123）
├── media_controls/        # OSのメディアキー・Now Playing（ADR-029）
│   ├── mod.rs             # OSへ渡す内容の組み立て（曲の情報・アルバムアート）
│   └── macos.rs           # macOSのMediaPlayerフレームワークの呼び出し（macOSだけでコンパイルする）
├── global_shortcuts.rs    # グローバルホットキーの登録と、押された時の操作の送信（ADR-046）
├── held.rs                # 画面で確かめる間にRust側が預かる値（`Held<T>`・`held_state!`。ADR-158）
├── job_state.rs           # バックグラウンドの処理の「実行中・中止」の状態（`JobState`。同時に実行できるのは1つ。ADR-158）
├── menu.rs                # メニューバー（「再生」・「曲」メニューを含む。ADR-109）と設定ウィンドウのタイトル（言語に合わせる）
├── playback/              # 再生エンジン（ADR-025・ADR-026）
│   ├── mod.rs             # エンジンの公開（コマンド・通知の型と、エンジンを動かすスレッド）
│   ├── engine.rs          # エンジン本体（コマンドの処理・曲の切り替え・再生位置の通知）
│   ├── decoder.rs         # ファイルのデコード（symphonia + libopus。WavPack・APEはblock_decoderへ振り分ける）
│   ├── block_decoder.rs   # ブロックごとにデコードする形式の共通の処理（位置・シーク・壊れたブロックの扱い。ADR-047）
│   ├── wavpack.rs         # WavPackのデコード（wavicle。ブロックをファイルから順に読む）
│   ├── ape.rs             # APE（Monkey's Audio）のデコード（ape-decoder）
│   ├── mp4_gapless.rs     # M4AのAACの、曲の頭と終わりの余分の読み取り
│   ├── convert.rs         # 出力の形式（ステレオ・出力のサンプルレート）への変換
│   ├── normalization.rs   # 音量の正規化（ReplayGain）の倍率の計算（プリアンプを含む）
│   ├── effects.rs         # 出力の直前にかける加工（イコライザ・クロスフィード・リミッター）
│   ├── stretch.rs         # 再生速度の変更（音程を保ったまま速さを変える時間伸縮。WSOLA。ADR-049）
│   ├── render.rs          # 出力のコールバックでの音声の取り出し（再生速度・イコライザ・クロスフィード・音量・一時停止・リミッター）
│   └── output.rs          # 出力デバイスの一覧と、出力のストリーム（cpal）
├── playback_state.rs      # 再生状態（音量・キュー・再生していた曲）の保存と復元（playback-state.json）
├── playlist.rs
├── playlist_export.rs     # 通常のプレイリストの、選んだフォルダへのM3U8の一括書き出し（フォルダの構成のまま。ADR-087）
├── quit_guard/            # アプリを終了する前・ウィンドウを閉じる前の確認（ADR-193）
│   ├── mod.rs             # 実行中の処理の印（`begin`）・保存していない変更のあるウィンドウの記録
│   ├── texts.rs           # 確認のダイアログの文言
│   └── macos.rs           # OSからの終了の問い合わせ（`applicationShouldTerminate:`）への答えと、確認のダイアログ
├── rating_tag.rs          # 評価（半分の星）のタグの読み書き（ID3v2の`POPM`・MP4の`rate`を、loftyが丸める前の値で読み書きする。ADR-082）
├── smart_playlist/        # オートプレイリスト（プレイリストとは別の枠組み。ADR-127）
│   ├── mod.rs             # 表（smart_playlists）の読み書き・曲の取得・通常のプレイリストとしての保存
│   └── rules.rs           # 条件（検証・条件からのSQLの組み立て・ランダムな並び。ADR-042）
├── metadata.rs
├── metadata/tag_compare.rs # 2つのファイルのタグを比べて、違う項目だけを写す処理（ADR-195）
├── metadata/tag_edit.rs   # タグの書き込みの前後の値（`TagEdit`）と、それを使って元に戻す処理（ADR-178）
├── mini_player.rs         # ミニプレーヤー（メインウィンドウの大きさの切り替えと、元の大きさの記録。ADR-046）
├── models.rs
├── multi_value.rs         # 複数の値を持つ項目（アーティスト・ジャンル・作曲者）を値に分ける・比べる（SQLの関数を含む。ADR-051）
├── music_analysis.rs      # 曲の解析（Swiftの呼び出し・`track_analysis`のSQL・バックグラウンドでの実行と再開。ADR-104）
├── music_folder_copy.rs   # 取り込む曲の、音楽フォルダへのコピー（コピー先の計画・上書きしないコピー・歌詞ファイルとフォルダの画像。ADR-069）
├── ogg_flac.rs            # Oggの中のFLACの読み書き（loftyが対応していない。ヘッダーのページの作り直し。ADR-058）
├── own_writes.rs          # アプリ自身が曲のファイルへ書いた変更の記録（ライブラリフォルダの監視が、その通知で再スキャンしない）
├── opened_files.rs        # 「このアプリで開く」・Dockのアイコンへのドロップで開かれたファイルの受け取り（インポートして、再生する曲として預かる。ADR-050）
├── settings.rs
├── sidecar.rs             # 曲のフォルダにあるアルバムアート・歌詞のファイルの印（オートプレイリストの条件に使う。ADR-192）
├── startup.rs             # 起動時のDBの開き方（壊れたDBを残して空で起動・起動を続けられない時の知らせ）と、起動時の知らせ（ADR-088）
├── tag_history.rs         # タグの書き込みの記録（直近の10回。アプリデータの`tag-history/`。ADR-178）
├── test_support.rs        # テストの共通の部品（`#[cfg(test)]`。既定値つきの曲・DBへの登録・一時フォルダ・確認用のファイルの場所。ADR-165）
├── track_copy.rs          # 選んだ曲のファイルと曲名の、OSのペーストボードへのコピー（macOS。ADR-190）
├── track_drag/            # 曲のファイルの、アプリの外へのドラッグ（macOS。WebViewのドラッグのメソッドを包む。ADR-191）
├── track_notification.rs  # 曲が変わった時の通知（ADR-046）
├── track_relink.rs        # 移動・改名されたファイルと、見つからない曲の対応付け（再スキャンと「フォルダから探す」で使う）
├── transcode.rs           # 形式の変換（デコードした音声の一時ファイル・afconvertでのエンコード・出力先の計画。ADR-054）
├── trash.rs               # ファイルをOSのゴミ箱へ移す（形式の変換の置き換えと、曲のファイルごとの削除で使う。macOS）
├── tray.rs                # メニューバー（トレイ）への常駐（アイコン・メニュー・再生中の曲の表示・お気に入り。ADR-046・ADR-182）
├── validation.rs
├── vorbis_tag.rs          # Vorbisコメント（FLAC・Ogg Vorbis・Opus・Ogg FLAC）の保存（アプリが扱わない項目の保持。ADR-048）
└── state.rs
```

## 実装規約

### 命名

- Svelteコンポーネント: PascalCase（例: `Player.svelte`）
- TypeScript関数/変数: camelCase
- Rust関数/変数: snake_case
- 型名: PascalCase
- 定数: UPPER_SNAKE_CASE

### Svelte 5

- Runes構文（`$props`, `$state`, `$derived`, `$effect`）を使用
  - クラスの出し分けは、`class`に配列・オブジェクトで書く（`class={['track-row', { selected: isSelected, 'drop-target': isTarget }]}`）。`class:selected={…}`は使わない（Svelte 5.63で非推奨。型チェックが警告で落ちる）
  - テンプレートの中で値に名前を付ける時は、宣言のタグと`$derived`で書く（`{const isPlaying = $derived(current.id === track.id)}`）。`{@const …}`は使わない（同じく非推奨）
- UIローカル状態は`stores`に集約し、データ取得状態はQueryに分離する
- 複数コンポーネントで使うSvelteアクション（`use:`）は`#lib/utils`に置く

### 共有する状態（Runesのモジュール）

- コンポーネントをまたいで共有する状態は`src/lib/stores/*.svelte.ts`に、`$state`のフィールドを持つクラスのインスタンスとして置く（例: `ui.svelte.ts`の`ui`、`error.svelte.ts`の`notifications`、`equalizer.svelte.ts`の`equalizer`、`player.svelte.ts`の`player`）。ユーティリティに付随する状態は、そのユーティリティの`*.svelte.ts`に置く（例: `#lib/utils/dialog.svelte.ts`のテキスト入力の要求`textPrompt`）。`svelte/store`（`writable`など）は使わない（ESLintの`no-restricted-imports`で禁止）
- 再生コントローラー（`playback.svelte.ts`）の補助で、状態を持たない関数のモジュール（`nowPlaying.ts`・`playTracker.ts`・`resumePositions.ts`・`openedFiles.ts`）と、メニューバーの操作を受け取る`menuCommands.ts`・⌘Cでの曲のコピーを受け取る`trackCopy.ts`・曲のドラッグにファイルを入れる`trackDragFiles.ts`・ライブラリの再読み込みの`libraryReload.ts`も`stores/`に置く（状態・コマンドと一緒に読むため）。拡張子は`.ts`（`$state`を使わない）
- コンポーネント（`.svelte`）の中では`Map`・`Set`を作らない（`$derived`の中で作り直す集まりは、`#lib/utils/collections`の`setOf`・`idSetOf`・`mapById`・`indexById`で作る。書き換える集まりは`svelte/reactivity`の`SvelteSet`・`SvelteMap`）
- イベントの購読（`events.xxx.listen()`・`onFocusChanged()`）は、`#lib/utils/listen`の`stopListening`で解除する（購読に失敗していた場合に、未処理の拒否にしない）
- 読み書きはプロパティを直接使う（例: `ui.isSidebarOpen = false`）。`$`接頭辞や`get()`は不要で、コンポーネント外の`.ts`からも同じように読める
- 配列・オブジェクトを丸ごと置き換える状態は`$state.raw`にし、中身を書き換えず代入で更新する（例: `notifications.items`、`ui.columnWidths`）
- localStorageに保存する状態は、privateな`$state`とgetter/setterで実装し、setterで保存する（例: `ui.isRightSidebarPinned`）。保存値はモジュールの読み込み時に読み、localStorageが使えない環境でも例外にしない
  - 読み書きは、`#lib/utils/storage`の関数で行う（`readStoredText`・`readStoredJson`・`writeStoredText`・`writeStoredJson`・`removeStored`。ADR-162）。`localStorage`を直に使わない（ESLintの`no-restricted-globals`で止める。テストと、ブラウザ確認用のモックは除く）。キーは、`STORAGE_KEYS`に足す（何を覚えているかが、1か所で分かる）。読んだ値の形は、使う側が確かめる（`readStoredJson`は`unknown`を返す）
- 値から計算できるものは`$derived`のフィールドにする（例: `player.progress`・`player.upcomingEntries`）
- 状態に付随する操作（追加・削除など）はクラスのメソッドか、モジュールの関数にする（例: `notifications.add()`、キュー操作の`playNow()`）。保存や外部への反映（例: イコライザのゲインを再生エンジンへ）が必要な状態は、getterだけを公開してメソッド経由で変更させる（例: `equalizer.setBandGain()`）
- 状態の変化を受け取る処理は`$effect`で書く。コンポーネントの外（例: 再生コントローラー）では`$effect.root`で作り、破棄時に止める。`$effect`は変更の直後ではなくマイクロタスクで実行されるため、同期的な反映を前提にしない（テストでは`flushSync()`で反映させる）

### SvelteKit 3

- 設定は`vite.config.js`の`sveltekit({...})`に渡す（`svelte.config.js`は使えない）。`tsconfig.json`は`svelte-kit sync`が生成する`$app/tsconfig`を継承する
- `src/lib`は`$lib`ではなく`#lib`（`package.json`の`imports`）で参照し、拡張子を付ける。`.ts`のモジュールは`.js`（例: `#lib/utils/format.js`、`.svelte.ts`は`#lib/stores/ui.svelte.js`）、`index.ts`は`/index.js`（例: `#lib/components/ui/index.js`）、`.svelte`はそのまま
- ページの状態は`$app/state`の`page`を使う（`$app/stores`は削除された）
- `resolve()`（`$app/paths`）に渡すパスは先頭に`/`を付けない（例: `resolve('library/songs')`）。先頭が`/`の文字列はルートIDとして扱われ、`(...)`を含むセグメントがルートグループとして消えるため、ジャンル名などを含むパスは必ずパスとして渡す
- `goto()`はアプリのルートに一致しないURLで拒否（reject）する。保存したパスなど、存在しない可能性がある遷移先は`catch`で代わりの画面へ移動する

### TanStack Query

- コンポーネント・ページは `commands` を直接呼ばず、`#lib/queries` のクエリ・ミューテーションを経由する（ESLintの`no-restricted-imports`で禁止）。キャッシュの無効化（`onSuccess`）とエラーのトースト通知（`withErrorToast`）をここに集約するため
  - キャッシュに影響しない操作（例: ファイルの場所を開く）も、失敗を通知するためミューテーションとして定義する
  - 画面内にエラーを表示する場合は`String(error)`ではなく`toErrorMessage(error)`を使う（`AppError`はオブジェクトのため"[object Object]"になる）
  - 再生制御（再生エンジンのコマンド・`setCurrentTrack`）はクエリではなく`#lib/stores/playback.svelte`の再生コントローラーが呼ぶ
  - `QueryClient`（メインウィンドウ・設定ウィンドウ・曲の情報の編集画面のウィンドウの3つ）は、クエリ・ミューテーションの既定値に`#lib/queries/shared`の`LOCAL_NETWORK_MODE`（`networkMode: 'always'`）を入れる。呼ぶのはローカルのコマンドだけのため、ネットワークの状態によらず実行する（既定の`online`では、Wi-Fiが切れた時に取得も保存も止まったままになる）
  - メインウィンドウの`QueryClient`は`#lib/queries/shared`の`createMainQueryClient`で作る。表示した時に取り直すのは、無効化されたクエリだけ（`refetchOnMount: refetchInvalidatedOnMount`）。`invalidateQueries`がすぐに取り直すのは表示しているクエリだけのため、表示していない画面の一覧は、次に開いた時に取り直す。無効化していないキャッシュは、`staleTime`を過ぎても取り直さない（ADR-092）。クエリごとに`refetchOnMount`を指定しない
  - 同じ出来事を、複数のミューテーション・モジュールが扱う時の無効化は、`#lib/queries/invalidation`に「何が変わったか」の関数として置く（ミューテーションごとにキーを手で並べると、食い違う）。今あるのは`invalidateDeviceSelections`（デバイスが同期する対象（プレイリスト・オートプレイリスト）を消した時。DBは外部キーでデバイスの選択からも外すため、デバイスの一覧と見通しを取り直す）。ライブラリが変わった時（`invalidateLibraryQueries`）は、デバイスの一覧と再生履歴も取り直す（ライブラリを置き換えるとプレイリストが消え、曲が消えると履歴の行も消える）
    - 2つ以上のキーを無効化するものは、ここに置く（`invalidateTrackListQueries`（曲の一覧・アルバム・アーティスト・ジャンル・作曲者）・`invalidateAllTrackQueries`（それとプレイリスト）・`invalidateLibraryQueries`（`LibraryChanged`）・`invalidateTagQueries`・`invalidatePlaylistQueries`・`invalidatePlaylistFolderQueries`・`invalidateDeviceSelections`）。1つのキーだけを、その一覧を変えたミューテーションが無効化するもの（ライブラリフォルダの一覧・デバイスの一覧など）は、その場に書いてよい
    - デバイスが同期する内容の見通し（`syncSelectionSummaries`）は、曲・プレイリスト・評価・お気に入り・オートプレイリストの条件のどれが変わっても変わる。無効化は`invalidateSyncSummaries`を呼び、キーを直に書かない（`invalidation.test.ts`が、`#lib/queries`・`#lib/stores`の中身を読んで確かめる）
  - 設定ウィンドウ・曲の情報の編集画面（どちらも別のWebViewで、自分の`QueryClient`を持つ）は、`createSubWindowQueryClient`で作る（失敗した時の繰り返しを、メインウィンドウと同じにする。指定しないと取得を3回繰り返し、失敗のトーストが試行ごとに出る。ADR-157）
  - 3つのウィンドウのレイアウトは、`QueryClientProvider`の中に`SettingsSync`を置く（保存済みの言語・テーマ・アクセントカラーを反映する。ウィンドウごとに書かない）。開いた後に、ほかのウィンドウで保存された設定も、`SettingsChanged`で反映する
  - 複数のクエリの状態（読み込み中・エラー）を合わせる時は、`#lib/queries/shared`の`combineQueryStates`を使う。TanStack Queryは、読んだことのあるプロパティが変わった時だけ通知するため、`a.isLoading || b.isLoading`のような短絡評価では、読まなかった側が先に終わった時の通知を取りこぼす（読み込み中の表示のまま止まる）
- アルバムアートは`#lib/utils/albumArt`の`albumArtUrl(trackId)`をそのまま`<img>`（`AlbumArt`コンポーネント）に渡す。画像データをフロントエンドで取得・保持しない。アートがない場合は読み込みエラーになり、`AlbumArt`がプレースホルダーを表示する
  - `albumArtUrl`は、アプリで画像を書き換えた曲の版（`#lib/stores/albumArt.svelte`）を読んでURLに付ける。版の変更に追随させるため、テンプレートか`$derived`の中で呼ぶ（値を変数に取っておくと、書き換えた後も古い画像のままになる）
- 曲の情報の編集画面（`MetadataEditor`。別のウィンドウ`/track-editor`の中身。ADR-094）は、`#lib/queries/trackEditor`の`useOpenTrackEditorMutation`で開く（曲のIDを渡す。開く側に画面を置かない）。編集画面のウィンドウは`useTrackEditorTracksQuery`で曲を受け取る。入力欄の値と`Metadata`の変換・検証は`#lib/utils/metadataForm`に分けている（1曲の編集はすべての項目を渡し、一括編集は入力した項目だけを渡す）。1曲の編集は、開いた時に`useTrackTagsQuery`でファイルのタグを読み、読めるまで・読めない場合は保存できない（ADR-034）
  - アルバムアートの変更は、編集画面の「アルバムアート」のタブ（`AlbumArtEditor`）で選び、「保存」でタグの後に書き込む。選んだ画像は`usePickAlbumArtMutation`でRust側に預け、保存で`useSetAlbumArtMutation`に印（`token`）を渡す
  - 保存した内容は、Rustが送る`TracksEdited`をメインウィンドウ（`(app)/+layout.svelte`）が受け取り、`applyTracksEdited`で一覧・タグ・アルバムアートに反映する。編集画面を開いている間は、`TrackEditorChanged`で`ui.isTrackEditorOpen`を立て、メインウィンドウに覆いを重ねる
  - モック（`dev:mock`）の`openTrackEditor`は、曲を`sessionStorage`に置き、別のウィンドウ（ブラウザのポップアップ）で`/track-editor`を開く。開いたページのモックは別のメモリのため、そこで保存した内容は元のページに届かない。閉じたことが分からないため、`trackEditorChanged`は送らない（覆いは`__MUSPICE_MOCK__.emit`で確かめる）
- 左サイドバー（`Sidebar`）は、上から「ブラウズ・ライブラリ・オートプレイリスト・プレイリスト・デバイス」の順に並べる。オートプレイリストの一覧は、項目が多い時はサイドバーの4割までにして、その中でスクロールする。プレイリストの一覧が残りの高さを使い、デバイスは一覧のスクロールの外に置いて、いつも下の端に出す。高さが足りない時は、プレイリストの一覧を最小の高さで止めて、デバイスより上の全体をスクロールする。項目の見た目は`app.css`の`nav-item-base`・`nav-icon`・`nav-section-header`・`nav-message`でそろえる（1行の高さは28px）
- サイドバーのプレイリストの一覧は`SidebarPlaylists`が表示する（ADR-043）。フォルダ分けと並び順は`#lib/utils/playlistTree`の純粋な関数（`buildPlaylistTree`・`sortPlaylistItems`・`placeRelative`）で求め、並び順（名前・作成日・手動）と閉じているフォルダは`#lib/stores/playlistSidebar.svelte`がlocalStorageに保存する。プレイリスト・フォルダのドラッグは、専用の種類のデータ（`application/x-muspice-playlist-id`など）で運び、曲のドラッグ（`#lib/utils/trackDrag`）と見分ける。プレイリストの名前と説明は`PlaylistInfoDialog`（`playlistInfoDialog.open(id)`。オートプレイリストは`openSmartPlaylist(id)`）で編集する
- プレイリスト・オートプレイリストの画面（`playlists/[id]`・`smart-playlists/[id]`）は、別の枠組み（ADR-127）のまま、枠と見出しを共有の部品にする（`PlaylistPageShell`: 読み込み中・見つからない時の表示と一覧の場所。`PlaylistPageHeader`: アイコン・名前・曲数と合計時間・説明・操作のボタンの見た目。ADR-155）。操作のボタンは、ページが`actions`に並べ、クラス（`btn-play-all`・`btn-action`・`btn-round`・`btn-delete`・`icon-action`）の見た目は見出しの部品が決める
- プレイリスト・オートプレイリストへの操作は、サイドバーのメニューとページで、同じものを呼ぶ: 削除は`#lib/utils/playlistActions`の`deletePlaylistWithConfirm`・`deleteSmartPlaylistWithConfirm`（確認の文は1つ。消したものの画面を開いていたら、プレイリストの一覧へ移る）、M3U8への書き出しは`playlistExportDialog.open(target)`（`#lib/stores/playlistSidebar.svelte`。`(app)/+layout.svelte`が1か所で表示する）、名前と説明の編集は`playlistInfoDialog`。曲の長さの合計は、`#lib/utils/trackTotals`の`trackTotals`を使う（自分で足さない）
- サイドバーのオートプレイリストの一覧は`SidebarSmartPlaylists`、右クリックのメニューは`SmartPlaylistContextMenu`が表示する（ADR-127）。フォルダはなく、並び順（`playlistSidebar.smartSort`）はプレイリストとは別に覚える。手動の間のドラッグは、専用の種類のデータ（`application/x-muspice-smart-playlist-id`）で運ぶ。クエリとミューテーションは`#lib/queries/smartPlaylists`（キーは`queryKeys.smartPlaylists`・`queryKeys.tracks.smartPlaylist(id)`）
- サイドバーの転送先デバイスの右クリックのメニュー（名前の変更・取り出し・登録の解除）は`DeviceContextMenu`が表示する。デバイスのページの見出しには同期のボタンだけを置き、転送先のフォルダは配置に置く（ADR-137）。設定の一部を変える時は、`deviceConfigOf`（`#lib/utils/devices`）で設定の全体を作って`update_sync_device`に渡す
- デバイスのページは、見出しと、「同期」（`DeviceSyncPanel`）・「設定」（`DeviceSettings`）の2つのタブに分ける（ADR-196）
  - 同期の前の確認・進捗・結果は、`#lib/stores/deviceSync.svelte`の`deviceSync`が持つ（同時に扱うデバイスは1台）。差分は、見出しの「同期」を押した時だけ調べる（タブやページを開いただけでは、デバイスを読まない）
  - 差分の後に、デバイス側で変えられたタグを調べ、違う曲を`DeviceTagDifferences`（チェックの付け外しと、選んだ曲の違う項目の表示）で出す。チェックした曲は、同期の前にライブラリへ反映し、済まなかった時は同期を始めない（ADR-195）
  - 調べた後に、同期する内容が変わったら（設定・ライブラリの変更、デバイスを外した時）、`deviceSync.markOutdated`で確認を古くし、調べ直すまで同期を始めさせない。ライブラリの変更は、`invalidateSyncSummaries`から自動で伝わる（`onSyncContentsChanged`）。デバイスの設定を変える操作を足す時は、`markOutdated`を呼ぶ
  - 同期している間は、そのデバイスの設定・名前の変更・取り出し・登録の解除を使えなくする（`deviceSync.isSyncingDevice`。Rust側も`BUSY`で断る）
- コードの名前は`smart`（`smart_playlist`・`SmartPlaylist`・`SmartRules`・`smartPlaylistDialog`など）、画面の呼び方は「オートプレイリスト」（英語はAuto Playlist）にする（ADR-127）
- オートプレイリスト（ADR-042）の編集画面（`SmartPlaylistDialog`。`smartPlaylistDialog.openNew()`・`openEdit(smartPlaylist)`で開く）は、入力（文字列のままの値。`RuleDraft`）と保存する条件（`SmartRules`）の変換・検証・説明文を`#lib/utils/smartPlaylist`の純粋な関数に分けている。条件に合う曲は、フロントエンドでは求めない（バックエンドの`get_smart_playlist_tracks`・`count_smart_playlist_tracks`を使う。`#lib/mocks/smartPlaylist`は、モックのバックエンドが同じ規則で求めるためのもの）。オートプレイリストの曲のクエリは、開くたびに取り直す（`useSmartPlaylistTracksQuery(id)`）
  - 条件には、1段だけのまとまり（`kind: 'group'`。ADR-181）がある。条件の種類を見て回る時は、`rules.rules`を直に見ず、まとまりの中も1つずつ取り出す関数（Rustの`flat_rules`、フロントの`flatRules`・`flatDrafts`）を使う（まとまりの中の条件が抜けないように）
- ライブラリのビュー（最近追加した曲・フォルダ別・年代別）の集計は、`#lib/utils/libraryViews`の純粋な関数で行う（ADR-041）。フォルダ別・年代別は、左に木の形の一覧（`TreeBrowser`）、右に曲の一覧を出す`TreeBrowsePage`を使う（木の項目は`TreeNode`。画面は、全曲の一覧から木と、選んだ項目の曲を計算して渡す）。サイドバーに項目を足す時は、Rustの`SidebarItem`・設定画面の`sidebarItems`・`m.sidebar`にも足す（設定で隠せるようにするため）
- 曲の画面の絞り込みは、`#lib/utils/trackFilter`の純粋な関数（`applyTrackFilters`・`browseTracks`）で行う（ADR-040）。順番は、検索 → フィルタ → カラムブラウザ（ジャンル → 作曲者 → アーティスト → アルバム）で、カラムブラウザの各列には、その列より前の絞り込みに合う曲の値だけを出す。状態（カラムブラウザを出すか・出す列・選択・フィルタ）は`#lib/stores/libraryBrowser.svelte`に持つ（出すかどうかと出す列だけをlocalStorageに保存する）
  - 列を足す時は、`BROWSER_COLUMNS`（絞り込む順）と`COLUMN_ENTRIES`（曲がどの項目に入るか）に足す。列の選択を変える時は`selectInColumn`（下の列の選択を解除する）、出す列を変える時は`toggleBrowserColumn`を使う（ADR-189）
- 曲の画面のほかの、曲の一覧を出す画面は、見出しに`TrackNarrowingControls`（フィルタのボタンと検索欄）を置き、一覧の中を絞り込めるようにする（ADR-187）
  - 状態は、画面が`useTrackNarrowing`（`#lib/queries/trackNarrowing.svelte`）で1つ作り、`narrowing.apply(tracks)`で絞り込んだ曲を一覧へ渡す。同じ画面のまま別の一覧へ移る画面（プレイリスト・ジャンルの中の曲）は、一覧を見分ける値を渡す（変わると解除する）
  - `TrackList`には、`narrowing`も渡す（絞り込んでいる間の並べ替えの禁止・合う曲がない時の文・再生中の曲への移動での解除を、一覧が行う）
  - 見出しの曲数・合計の時間と、一覧の全体に効く操作（「すべて再生」・「履歴をすべて削除...」・「ライブラリから外す...」など）は、絞り込みに関わらず全体を指す。見出しの操作を足す時も、絞り込んだ曲を渡さない
  - 検索の対象の項目は、`#lib/utils/trackSearch`の`trackSearchFields`（Rust側の`fts_text_expr`と同じ）。片方を変えたら、もう片方も変える
- 一覧の検索欄は、`SearchBox`（`data-library-search`の印が付く。⌘Fで移る先）を使い、1つの画面に1つだけ置く
- 画面の外側の決まった表示は、`#lib/components/ui`の部品を使い、画面ごとに書かない（ADR-157）
  - 取得の状態（読み込み中・失敗）は`QueryState`（`loading`と`error`を渡し、中身に、ある時・ない時の表示を書く）。取得に失敗した時に、ない時の文（「ありません」「見つかりません」）を出さない。数秒おきに取り直す画面・前のデータがある画面は、データがない時だけ`error`を渡す（取り直しの失敗で、表示を失敗に替えない）
  - 進み具合のバーは`ProgressBar`（`percent`と、読み上げ用の`label`。`size="large"`は、進み具合が主役の画面）。割合は`#lib/utils/progress`の`progressPercent(current, total)`で求める（全体が分からない間は0、100を超えない）
- 時間のかかる処理（進み具合を出す・中止できる）の状態は、画面を閉じても続くかで、持ち方を決める（ADR-161）
  - **閉じても続く処理は、ストアで持つ**（`stores/convert.svelte.ts`が手本。ほかに音量の解析・取り込み・曲の解析・デバイスへの同期）。`isRunning`・`isCancelling`・`progress`を持ち、進み具合の通知は、メインウィンドウを表示している間、ストアが購読する。結果は、トーストで知らせる
  - **閉じると待てなくなる処理は、部品の中で持つ**（ファイルの整理・音楽フォルダの変更）。進み具合の通知は、`#lib/utils/listen`の`listenWhile(events.xxx, 受け取る関数, 処理)`で、処理の間だけ受け取る（`listen()`と`finally`の解除を、部品ごとに書かない）
  - 中止は、中止中の印（`isCancelling`など）を立ててからコマンドを呼び、**失敗したら、印を戻して知らせる**（もう一度押せるようにする。ストアは`handleError`、ダイアログは画面の中かトースト）。成功した時は、印を戻さない（処理が終わった時に戻す）
  - ページの見出し（アイコン・画面の名前・説明・右側の操作）は`PageHeader`。ライブラリの画面は`screen="favorites"`のように画面のIDを渡し、ほかの画面は`title`と`icon`を渡す。説明は`description`のスニペット、名前の後ろに並べるもの（曲数・ボタン）は中身に書く。`.page-header`・`.page-title`を画面ごとに書かない
- ライブラリの画面（曲・アルバム・…・重複した曲・見つからない曲）の、パス・サイドバーの見出し・アイコン・名前は、`#lib/utils/libraryNav`の表に置く（ADR-160）。サイドバー（`Sidebar`）・ページの見出し（`PageHeader`）・設定の「サイドバーに表示する項目」は、この表から作る。アイコンは、形（`path`の`d`と`circle`）を表に置き、`Icon`が描く（ほかの所でも使う形は、`#lib/utils/icons`の表から使う）
  - **画面を足す時**: Rustの`SidebarItem`（`settings.rs`）に値を足して`bindings.ts`を作り直す → 表に1行足す（足さないと、型チェックが通らない。パスにルートがないと、`resolve`へ渡す所で型チェックが通らず、`libraryNav.test.ts`も落ちる） → ルート（`routes/(app)/library/…/+page.svelte`）を作り、見出しに`<PageHeader screen="…" />`を置く → `sidebar`の文言（日英）を足す
- 選んだ曲への操作（どの操作ができるかと、その実行）は、`#lib/utils/trackActions`に置く（ADR-154）。右クリックのメニュー（`ContextMenu`）・メニューバーの「曲」（`menuCommands`）・右サイドバーのパネルは、ここを呼び、判定を自分で書かない（入口によって、見つからない曲・CUEシートの曲の扱いが変わらないようにする）。ファイルの場所（`fileLocationAction`・`runFileLocationAction`: ある曲は開く・見つからない曲は場所を指定する・見つからないCUEシートの曲はできない理由を知らせる）、ファイルを書き換える操作の画面（`canRewrite`・`openRewriteDialog`）、曲の情報の編集（`editTracks`）、評価（`rateTracks`。CUEシートの曲にも付けられる。ADR-176）、再生回数のリセット（`resetTrackPlayCounts`。ADR-183）、コピー（`copyTracks`。ADR-190）。操作を足す時・入口を足す時は、ここに足して、`trackActions.test.ts`の曲の状態ごとの表に足す
- 選んだ曲への操作の画面（タグの一括ツール・ファイルの整理・形式の変換・音量の解析・曲の削除）は、どれも`xxxDialog.open(tracks)`で開き、`(app)/+layout.svelte`が1か所で表示する（開閉の状態は`#lib/stores/trackDialog.svelte`の`TrackDialogState`。一覧・メニューの側にダイアログを置かない。置くと、置いていない一覧のメニューに、その操作が出なくなる。ADR-153）。曲の削除（`deleteTrackDialog.open(tracks, onClose)`）は、閉じた時に呼ぶものを渡せる（一覧が、選択を解除するのに使う。`ContextMenu`の`onDeleteClose`）
- タグの一括ツール（`TagToolsDialog`。曲の右クリックのメニューから`tagToolsDialog.open(tracks)`で開く）は、変更の計算を`#lib/utils/tagTools`の純粋な関数（`guessFromFileName`・`renumberTracks`・`searchAndReplace`）に分けている。どれも曲ごとの変更（前 → 後）を返すだけで、画面はそれを一覧に出し、「適用」で`toMetadataChanges`の結果を`useApplyMetadataChangesMutation`へ渡す（ADR-037）
- タグの書き込みを元に戻す操作（ADR-178）は、`tagUndo`（`#lib/stores/tagUndo.svelte`）に集める。入口は2つ: 書き込んだ後の通知の「元に戻す」（`notifyWritten`。曲の情報の編集画面での書き込みは`TagsWritten`で届き、`notifyEdited`が、編集画面を閉じるまで待ってから出す）と、タグの一括ツールの「直近の書き込み」のタブ（`TagWriteHistory`）。戻せなかった曲・項目があれば`tagUndo.failures`に入れ、`(app)/+layout.svelte`が`OperationFailuresDialog`で出す
  - タグをファイルに書く処理を足す時は、`metadata::update_file_metadata`が返す`TagEdit`を`TagHistory`の`recorder`に渡す（渡さない書き込みは、元に戻せない）。編集できる項目を足す時は、`TagField`にも足す（`apply_metadata`が触るタグの項目を、すべて`keys()`に並べる）
- 形式の変換（`ConvertDialog`。曲の右クリックのメニューから`convertDialog.open(tracks)`で開く）は、変換先にできる形式（`useConvertFormatsQuery`）が空でない環境でだけ、メニューに項目を出す（`ConvertDialogHost`が、形式を取得してから画面を出す）。出力先を決めるのはRust側で、画面は`plan_conversion`の結果を`#lib/utils/convert`の`summarizeConvertPlan`で集計して出す（変換する曲・変換しない曲・音質が戻らない変換の数）。実行の状態は`conversion`（`#lib/stores/convert.svelte`）が持ち、画面を閉じても変換は続く。前回の指定は覚えるが、出力先はいつも「書き出す」から始める（置き換えは、毎回選ばせる）
- 音量の解析の画面の状態は、`loudnessScan`（`#lib/stores/loudnessScan.svelte`）が持つ。`watch()`で進捗・完了のイベントを受け取り（メインウィンドウは`(app)/+layout.svelte`、設定ウィンドウは`LoudnessScanSettings`が呼ぶ）、どちらのウィンドウで始めた解析でも進み具合を出す。結果の通知（トースト）は、`start()`を呼んだウィンドウだけが出す。選んだ曲の解析は、曲のメニューから`loudnessScanDialog.open(tracks)`で開く（`LoudnessScanDialog`。実行中に閉じても、解析は続く）
- ファイルの整理（`FileOrganizeDialog`。曲の右クリックのメニューから`fileOrganizeDialog.open(tracks)`で開く）は、整理後の場所をRust側（`file_organize.rs`）だけが決める。画面は、書式を変えるたびに`plan_file_organize`を呼び（入力が止まってから300ms。後から始めた取得の結果だけを使う）、返った計画を`#lib/utils/fileOrganize`の`summarizeOrganizePlan`で、動かす曲・動かさない曲・そのままの曲に分けて出す。書式の候補（`FILE_ORGANIZE_PRESETS`）と、前回の書式の記憶（localStorage）も同じモジュールにある。モックは、`src/lib/mocks/fileOrganize.ts`が同じ規則で場所を決める（書式を変えたら、両方を直す）
- 見つからない曲の画面（`/library/missing`）は、全曲の一覧から`isMissing`の曲を選んで`TrackList`に渡す（`viewId="missing"`。既定の列に場所（`filePath`）を出す）。サイドバーの項目は、`LibraryFolderList.missingTrackCount`が1以上の時（か、その画面を開いている時）だけ出し、設定の「サイドバーに表示する項目」には入れない（ADR-117）。曲の右クリックのメニューは、見つからない曲では「ファイルの場所を開く」の代わりに「ファイルの場所を指定...」を出す
- 重複した曲の画面（`/library/duplicates`）は、`#lib/utils/duplicates`の`findDuplicateGroups`で全曲の一覧からまとまりを作り、`TrackList`にまとまりの順で渡す（`defaultSort={null}`）。`TrackList`の`groupOf`に、曲からまとまりのキーを返す関数を渡すと、渡した順で並べている間、まとまりの間に線を引く。場所の列（`filePath`）は、どの一覧でも選べる
- アーティスト・ジャンル・作曲者を値ごとに扱う時（一覧の集計・絞り込み）は、`#lib/utils/multiValue`の`splitValues`・`hasValue`・`listedArtists`で値に分ける（`track.artist === ...`で比べない。`A; B`のように複数の値を持つ曲があるため。ADR-051）
- 曲が音楽フォルダの外にあるかは、`#lib/utils/musicFolder`の`isOutsideMusicFolder`で曲の場所から求める（DBに持たない。ADR-084）。印は`OutsideMusicFolderMark`（曲の一覧のタイトルの前・カードの画像の隅）
- 評価は、半分の星の単位（0〜10）の整数で持つ（ADR-082）。星の文字・選べる値・星の塗り方は`#lib/utils/rating`（`formatRatingStars`・`RATING_VALUES`・`starFill`）を使い、`'★'.repeat`などで各所に書かない。星を選ぶ部品は`RatingStars`（星の左半分で半分の星を選ぶ）
- 名前の順に並べる時は、`#lib/utils/nameSort`の`compareNames`・`sortByName`を使う（`localeCompare`・`toLowerCase`での比較を各所に書かない）。アルバム・アーティストなどは、並び順に使う値（`sortName`）があればその値で並べる。曲の一覧の並び替え（`trackSort`）も、タイトル・アーティスト・アルバムは`track.sortTags`の値を優先する
- アルバムを並べる時は、`#lib/utils/albumSort`の`sortAlbums`（`AlbumSummary`）・`sortAlbumGroups`（`AlbumGroup`）に、`#lib/stores/albumSort.svelte`の`albumSort.albums`（アルバムの画面）か`albumSort.artistAlbums`（アーティストの中のアルバム）を渡す（ADR-177）。クエリのキャッシュは名前の順のままにし、並び順で取り直さない。並び順を選ぶボタンは`AlbumSortMenu`。アルバムの年は、`#lib/utils/albumArtists`の`albumYear`で求める（最初の曲の年を使わない。並びと表示が食い違うため）。アルバムの曲をまとめて返す関数（`fetchGroupTracks`・`fetchAlbumArtistTracks`・`useGroupTracksQuery`）も、画面と同じ順に並べる
- お気に入りのハートは`FavoriteButton`（`#lib/components/library`）を使う。曲のIDと今の状態を渡すと、押した時に`useSetFavoriteMutation`で切り替え、キャッシュにあるその曲を書き換える（`patchTracksInCache`。複数の曲をまとめて書き換えられる）
  - 再生キューの曲（`player.currentTrack`）は、キューに入れた時点の内容のまま。プレーヤーのハートは、お気に入りの一覧（`useFavoriteTracksQuery`）から状態を調べる
- クエリキーは`src/lib/queries/keys.ts`の`queryKeys`に集約する。クエリ定義・無効化のどちらもここを参照し、`['tracks']`のようなマジック配列を直接書かない
- 無効化はプレフィックス一致で波及するため、キーの階層がそのまま無効化の粒度になる（例: `queryKeys.tracks.all`の無効化は検索・お気に入り・プレイリストの曲にも及ぶ）
  - プレイリストの操作は、一覧を無効化し、曲を変えた（追加・削除・並べ替え）プレイリストの曲だけを無効化する（`invalidatePlaylistQueries`。移動・削除・名前の変更では、曲を取り直さない）。オートプレイリストは、条件を変えたものの曲だけを取り直す（開いているオートプレイリストを、無関係な操作で取り直さないため。ADR-042）
  - ライブラリが変わった通知（`LibraryChanged`）では、曲・プレイリスト（とそのフォルダ）・ライブラリフォルダ・音楽フォルダ・デバイスの一覧・再生履歴を無効化する（`invalidateLibraryQueries`）

### 再生制御

- 再生エンジンの操作・キュー遷移・リピート・再生回数の記録・イコライザの設定の送信は`#lib/stores/playback.svelte`の`createPlaybackController(options)`が担う。`Player.svelte`は表示と操作の受付だけを行い、コントローラーのメソッドを呼ぶ
- 再生コントローラーは、`player.currentTrack`のIDが、エンジンに再生させた曲と同じ間は再生し直さない。ただし、一覧・キューから同じ曲を選んで再生した場合は、頭から再生する（再生中・一時停止中の曲はシークで頭へ戻し、再生を始めずに置いてある曲（起動して復元した曲・キューの最後まで再生した曲・「この曲が終わったら停止」で進めた曲・再生に失敗した曲）は再生し始める。ADR-080）。選んで再生したことは、`player.playRequestCount`（`playNow`・`replaceQueueAndPlay`・`playQueueIndex`が増やす）で見分ける（同じ曲では、IDもオブジェクトも変わらないことがあるため）。続きから再生する長い曲は、選び直しても頭へ戻さず、止まっていれば再開する（下の`resumePositions`）
- 次・前のトラックの決定は`#lib/stores/player.svelte`のキュー操作（`playNextTrack`・`playPreviousTrack`）が担う。キュー操作の結果が再生中と同じトラックだった場合（1曲リピート、3秒以上再生中の「前へ」、1曲だけのキューの全曲リピート）はトラックIDが変わらず再生が始まらないため、コントローラーが頭から再生し直す
- 再生状態の復元と保存は`#lib/stores/playbackState.svelte`が担い、再生コントローラーが作成時に呼ぶ（ADR-028）
  - 復元（`restorePlaybackState`）は、音量・シャッフル・リピートと、キュー・再生していた曲を`player`へ戻す。再生コントローラーは`player.currentTrack`の変化で再生を始めるため、戻す直前に「この曲は再生を始めない」と記録する（復元した曲は、再生ボタンで頭から再生する。長い曲は、覚えた位置から）。何も再生していなかった（キューへ入れただけの）キューも戻す（「次へ」で先頭から再生する）
  - 保存（`watchPlaybackState`）は、復元が済んでから始める（先に始めると、復元する前の空の状態で上書きする）。変更から0.3秒待ってまとめて送り、キューは、キューの配列が置き換わった時だけ送る
  - エンジンが曲を持っていない間（復元した直後・再生に失敗した後）は、シークしても位置を動かさない（再生ボタンで頭か、覚えた位置から再生するため）
- 長い曲の続きからの再生は`#lib/stores/resumePositions`が決める（ADR-188）。再生コントローラーが、曲の再生の始まり（`begin`）・再生位置の通知（`progress`）・曲の終わり（`finish`）・停止（`end`）などを伝え、`resumePoint(track)`の位置から再生する
  - 覚える曲は`remembersPosition`（20分以上か`.m4b`）、続ける範囲は`isResumable`（頭の近く・終わりの近くを除く）で決める。保存は、再生中は10秒ごと（通知の時に確かめる。タイマーは使わない）、一時停止中は、エンジンが止めた時・シークした時に送る位置の通知で行う
  - `begin`は、`playTracker`の`begin`より先に呼ぶ（前の曲の位置と一緒に、前の曲を聴いた時間を保存するため）
  - 続きから再生する曲は、`syncNext`でエンジンへ先に伝えない（`startsFromHead`）。再生中の曲と同じ曲（1曲リピート）は、頭から繰り返すため伝える
  - 再生を始めずに置いてある曲（起動して復元した曲など）には、`$effect`で覚えた位置を出しておく
- 再生回数・スキップ回数に数えるかどうかは`#lib/stores/playTracker`が決める（ADR-030）。再生コントローラーが、曲の再生の始まり（`begin`）・再生位置の通知（`progress`）・曲の終わり（`finish`）・停止や失敗（`reset`）を伝え、数える時に`#lib/queries/tracks`の`recordPlay`・`recordSkip`が呼ばれる
  - `recordPlay`は、キャッシュにあるその曲の再生回数を書き換え、再生履歴と「よく再生する曲」を取り直す（開いている画面に、そのまま反映される）
  - 再生回数のリセット（`resetPlayCounts`）と再生履歴の削除（`deletePlayHistory`）も`#lib/queries/tracks`に置く（ADR-183）。曲ごとに違う値になるため、`trackCache`の`patchEachTrackInCache`で書き換え、結果の通知に「元に戻す」を付ける
- OSのNow Playingへの通知は`#lib/stores/nowPlaying`が担い、再生コントローラーが`player`の状態を渡す（ADR-029）。再生位置は0.25秒ごとに変わるが、伝え直すのは、曲・再生中かどうかが変わったときと、位置がOSの計算と1秒以上ずれたときだけ
- メニューバーの「再生」メニューと、OSのメディアキーなどからの操作（`PlaybackControl`イベント）は、`#lib/stores/playbackControls`の`watchPlaybackControls`で受け取り、`Player.svelte`が、ウィンドウの中のキー操作と同じ処理を行う
- 再生キューの要素は、曲のIDではなくエントリID（`QueueEntry.entryId`）で見分ける（同じ曲が何度も入るため。ADR-059）。右サイドバーの曲のリストの`VirtualList`のキー、キューからの削除（`removeFromQueue(entryId)`）、並べ替えはエントリIDで指す
- 再生キュー（右サイドバー、`QueuePanel`）は、キューの全体（`player.playQueue`）を曲のリストとして再生する順に並べる（再生し終えた曲も残す。ADR-081）。再生中の曲の行は、番号の代わりに再生中の印を出して強調し、パネルを開いた時と再生中の曲が変わった時に、見える位置へ出す（並べ替え・削除で位置だけが変わった時はスクロールしない）。`player.upcomingEntries`（再生中の曲より後ろ）は、Now Playingの画面の「次に再生」に使う
- 曲のリストは、行のドラッグで並べ替えられる（`moveQueueEntry(entryId, targetEntryId)`。ドラッグを始めた時の要素のIDで指すため、ドラッグしている間に曲が進んでも、ドラッグした曲を動かす。再生中の曲・再生し終えた曲も動かせ、再生中の曲は変えずに、再生位置を動かした後の位置に合わせる。シャッフルする前の順は変えない）。キューの全体は、`create_playlist_with_tracks`でプレイリストとして保存できる（同じ曲は、最初の1回だけが入る）
- 再生キューへの入れ方は、`#lib/stores/player.svelte`の4つの操作で行う（ADR-080）。曲・アルバムなど・プレイリストの右クリックのメニューは、共通の項目（`#lib/components/ui`の`QueueMenuItems`）でこの4つを出す
  - `playNow(tracks)`（次のキューに追加して再生）: 再生中の曲の次に入れて、最初の曲を再生する（何も再生していなければキューの先頭）。一覧の曲・アルバム・アーティスト・ジャンルのダブルクリックとEnter、「再生」「すべて再生」のボタン、「このアプリで開く」で開いた曲は、これで再生する（一覧の曲は、その1曲だけを入れる）。シャッフル中は、最初の曲から再生し、残りをランダムな順に入れる
  - `addNextInQueue(tracks)`（次のキューに追加）・`addToQueue(tracks)`（キューの末尾に追加）: 再生は変えない
  - `replaceQueueAndPlay(tracks, index)`（キューを置き換えて再生）: それまでのキューを外す。メニューから選んだ時だけ使う
  - キューから曲が外れるのは、削除（`removeFromQueue`）・クリア（`clearQueue`）・置き換え（`replaceQueueAndPlay`）だけ。キューの最後の曲が終わった時（「この曲が終わったら停止」で止めた時も）は、再生を止め、キューと最後の曲を残す（再生ボタンで、その曲を頭から再生する。一覧から再生した曲は、その次に入る）
- 再生キューのクリア（`clearQueue`）は、再生中の曲も外す（`resetPlayer`と同じ。再生コントローラーが、再生する曲がなくなったのを見てエンジンを止める）。右サイドバーの再生キューのクリアのボタンは、確認のダイアログ（`confirmDestructive`に、ボタンの文言として「クリア」を渡す）を出してからクリアする（ADR-078）
- 再生キュー（右サイドバー）の曲をダブルクリックした時は、`playQueueIndex(index)`でキューの並びを変えずに再生位置だけを移す（再生し終えた曲を選べば、その曲からもう一度再生する。再生中の曲を選べば、頭から再生し直す）
- 再生中かどうか（`isPlaying`）は、エンジンのコマンドの結果（再生を始めた・一時停止した）と通知（失敗・出力デバイスが外れた）から更新する。再生位置（`currentTime`）は、エンジンの`position`の通知で更新する
- エンジンへ渡す番号（トークン）は、再生する曲・続けて再生する曲ごとに増やす。通知（`PlaybackEvent`）は番号で見分け、前の曲についての通知は捨てる
- ミニプレーヤー（ADR-046）は、別のウィンドウを作らず、メインウィンドウを小さくして`MiniPlayer`をウィンドウいっぱいに重ねる（`#lib/stores/miniPlayer.svelte`の`miniPlayer.toggle()`。`set_mini_player`でウィンドウを切り替えてから、表示を切り替える）。通常の画面と`Player`（再生コントローラーを持つ）は、下で動き続ける。プレーヤーの外から再生を操作する時は、`#lib/stores/playback.svelte`の`togglePlayback`・`skipToNextTrack`・`skipToPreviousTrack`・`seekPlayback`を使う
  - お気に入り・評価・シャッフル・リピート・音量は、ポインタを置いた時と、キーボードで中へ移った時に出す（ADR-182）。隠している間も`opacity`で消すだけにし、キーボードと読み上げでたどれるようにする。通常の画面は、ミニプレーヤーの間は`inert`にする
  - プレーヤーと同じ部品を使う: `ShuffleButton`・`RepeatButton`・`VolumeControl`（ボタンの見た目は`app.css`の`control-button`）、Now Playingの画面と共有する`CurrentTrackMarks`（再生中の曲のお気に入りと評価）。音量を変える処理は、`#lib/stores/player.svelte`の`changeVolume`・`toggleMute`に置く
- メニューバーへの常駐・グローバルホットキー・曲が変わった時の通知（ADR-046）は、Rust側だけで行う（プラグインのJS APIはcapabilityに追加しない）。再生の操作は、どれも`PlaybackControl`イベントでフロントエンドへ送る（メニューバーの「再生」メニューと同じ）。再生中の曲は、フロントエンドが`set_now_playing`で伝えた内容から知る。再生中の曲のお気に入りの状態は、曲を伝え直さなくても変わるため、DBのお気に入りを変えた処理が`tray::refresh_favorite`を呼ぶ
  - Dockのアイコンのメニュー（`dock_menu.rs`。ADR-182）は、OSが開くたびに作る（曲・言語が変わった時に、書き換えなくてよい）。アプリのデリゲートはtaoのもののまま、そのクラスに`applicationDockMenu:`を足す（足す処理は`app_delegate.rs`。終了の前の確認の`applicationShouldTerminate:`と共有する）
  - AppleScriptからの操作（`scripting/`。ADR-186）
    - 命令・項目を足す時は、辞書（`Muspice.sdef`）と`scripting/macos.rs`の両方に書く（コードと`cocoa`のキーが合っているかは、単体テストで確かめる）。辞書の形式は`xmllint --noout --dtdvalid /System/Library/DTDs/sdef.dtd src-tauri/scripting/Muspice.sdef`で確かめる
    - 命令は、メインスレッドで呼ばれる。DBを使うものは、`suspendExecution`で結果を待たせて、別のスレッドで行う
    - 辞書を読めるのは、バンドルしたアプリだけ（`npm run tauri dev`では、スクリプトから操作できない）。確かめる時は、識別子を変えたバンドルを作る
  - グローバルホットキーの割り当ては、Control・Option・Commandのうち1つだけを使う組み合わせでも断らず、設定の画面で知らせる（`#lib/utils/globalShortcut`の`isRiskyShortcut`。ほかのアプリの操作を奪うため。ADR-164）。起動時に登録できなかった操作は、メインウィンドウが警告のトーストで知らせる（`#lib/stores/startupNotices`の`warnUnregisteredGlobalShortcuts`）
- ボタンを無効にする時は、理由を画面に出す（ホバーの`title`だけにしない）。理由を書いた要素を、ボタンに`aria-describedby`で結び付ける（例: デバイスのページの「同期」。ADR-164）
  - メニューバーのアイコン（`NSStatusItem`）の作成・削除は、メインスレッドで行う（`tray::apply`が`run_on_main_thread`で渡す。コマンドのスレッドから直接行うと、macOSで異常終了する）
  - メニューの項目の書き換え（再生中の曲・再生 / 一時停止・お気に入り）も、メインスレッドで行う（`tray::set_now_playing`が`run_on_main_thread`で渡し、終わるのを待たない）。トレイの状態（`TrayState`）はメインスレッドでだけ触る。Tauriのメニューの操作は、ほかのスレッドから呼ぶとメインスレッドの処理を待つため、ほかのスレッドがトレイの状態のロックを持ったまま呼ぶと、同じロックを取るメインスレッドと互いに待って止まる
  - ウィンドウを隠している間もキューの処理（フロントエンド）が動くよう、`tauri.conf.json`でメインウィンドウの`backgroundThrottling`を無効にしている
- Now Playingの画面（`NowPlayingView`。ADR-045）は、`ui.isNowPlayingOpen`で開閉し、`(app)/+layout.svelte`がページの領域（`.main-area`）に重ねて表示する（ルートにはしない。開いていたページは、閉じると元の位置のまま戻る）。プレーヤーのアルバムアートで開閉し、Escキー・別の画面への移動・曲名のクリック（一覧で表示）で閉じる
  - 歌詞は`useTrackLyricsQuery(trackId)`で読み、`#lib/utils/lyrics`の`parseLyrics`で解釈する（時刻付きなら、行ごとの時刻。`findCurrentLine`で再生位置の行を求める）。タグを書き換えた時は、歌詞のキャッシュも無効にする（`invalidateTagQueries`）
  - 歌詞の行のクリックなど、プレーヤーの外からのシークは、`#lib/stores/playback.svelte`の`seekPlayback(time)`を使う（動いている再生コントローラーへ渡す）
  - 再生キューの曲は、キューに入れた時点の内容のため、評価は全曲の一覧（`useTracksQuery`）から、お気に入りはお気に入りの一覧から調べる
- 再生の補助（ADR-044）は、状態を`#lib/stores/playbackAids.svelte`（`stopAfterCurrent`・`sleepTimer`・`isFadingOut`。保存しない）に持ち、再生コントローラーが読んで再生を止める。画面は`PlaybackAidsMenu`（プレーヤーのボタンから開く）
  - 「この曲が終わったら停止」が有効な間は、`syncNext`が次の曲をエンジンへ伝えない（先読みを取り消す）。曲の終わり（`ended`）で、`engineTrackId`を次の曲にしてからキューを進め（再生は始まらない）、指示を解除する。次の曲がなければ、通常の終わり方と同じ
  - スリープタイマーは、時間が来たかを、1秒ごとのタイマーと再生位置の通知（`position`）の両方で確かめる（ウィンドウが隠れている間は、タイマーが間引かれるため）。時間が来たら、`playbackSetVolume`で音量を少しずつ下げ（`SLEEP_FADE_SECONDS`）、一時停止してから、エンジンの音量を設定の値（`player.volume`）に戻す。`player.volume`は変えない。「曲の終わりまで再生する」場合は、時間が来た時点で「この曲が終わったら停止」にする
  - AIシャッフルは`#lib/stores/aiShuffle.svelte`の`watchAiShuffle`が行う（`Player`が始める）。再生中の曲が変わるたびに、`pickAiShuffleTrack`で選んだ曲を`queueAiShuffleTrack`で再生中の曲の次に足す（足した要素は`autoAddedAfter`を持つ）。有効・無効とシャッフルとの関係は`setAiShuffleEnabled`（ADR-104）
  - Auto DJは`#lib/stores/autoDj.svelte`の`watchAutoDj`が行う（`Player`が、再生コントローラーと一緒に始める）。キューの最後の曲を再生している間に、`#lib/utils/autoDj`の`pickAutoDjTracks`で選んだ曲を`addToQueue`で足す（先読みの対象になる）。リピート中・「この曲が終わったら停止」の間は足さない。Auto DJの設定（`autoDj`・`autoDjPlaylistId`）は、プレーヤーのメニューから`useUpdateSettings`で保存する（設定ウィンドウは、開いている間に変えられた値を編集中の設定へ取り込む）
- ギャップレス再生・クロスフェードでは、キューの次の曲（`#lib/stores/player.svelte`の`peekNextTrack()`。`playNextTrack`の進む先を、状態を変えずに返す）を、先にエンジンへ伝える（`playbackSetNext`）。キュー・リピート・シャッフル・設定が変わると`$effect`で伝え直す
  - エンジンは、再生中の曲の終わりから切れ目なく（クロスフェードでは、終わりと重ねて）次の曲を続け、鳴っている曲が切り替わった時点で`advanced`を送る。コントローラーは、再生し直さずに`playNextTrack()`でキューを進める
  - 伝えてあった曲が、もうキューの次の曲でない場合（伝えた後でキューを変えた場合）は、キューの次の曲を再生し直す
  - 次の曲を伝えていない場合（ギャップレス再生もクロスフェードも無効）・次の曲の準備に失敗した場合は、曲の終わりの`ended`でキューを進め、次の曲を`playbackPlay`で再生する
  - 同じ曲を繰り返す切り替え（1曲リピート）では、再生中の曲の通知（`setCurrentTrack`）はしない（再生回数は、聴いた時間を数え直して、届けばもう1回数える）
  - 重ねる処理・重ねる長さ（設定の秒数を上限に、どちらの曲も長さの半分まで）・手動の操作や1曲リピートではクロスフェードしないことは、エンジンが決める（ADR-026）
- 音量の正規化とクロスフェードの設定は、`save_settings`がエンジンへ伝える（フロントからは送らない）。イコライザの設定（バンドのゲイン・プリアンプ）は`equalizer.svelte`から読み、起動時と変更のたびに`playbackSetEqualizer`で送る。シャッフルモードも、同じく`playbackSetShuffle`で送る（音量の正規化の自動で使う）。サウンドのパネルの「再生中の曲」の補正は、`#lib/utils/replayGain`がエンジン（`normalization.rs`）と同じ計算で求める（どちらかを変えたら、もう一方も合わせる）
- シークバーのドラッグ中は、シークを間隔（80ms）を空けて送る（そのたびにシークすると、音が細切れになる）
- コントローラーは設定を直接読まず、`options`の関数（`gapless`・`crossfadeSeconds`）で受け取る（テストで差し替えるため）
- ランダムな順での再生は、シャッフルモード（`toggleShuffle`）だけで扱う。アルバム・プレイリストなどを1回だけランダムな順で入れる「シャッフル再生」は持たない（ADR-098）。キューの並べ替えは`player.svelte.ts`の`shuffleArray`（Fisher-Yates）で行い、配列を`sort(() => Math.random() - 0.5)`などで独自に並べ替えない

### 多言語化（i18n）

- 画面に表示する文言は、コンポーネントに直接書かず`src/lib/i18n/messages/ja.ts`（正）と`en.ts`に定義し、`#lib/i18n/i18n.svelte`の`m`から読む（例: `m.common.cancel`、`m.common.trackCount(3)`）。英語は`Messages`型（`typeof ja`）にするため、キーの過不足は型チェックで分かる
  - 使わなくなった文言は、定義からも消す。ソースから使っていないキーがあると、テストが落ちる（`#lib/testing/messageUsage`。ソースを文字列として読み、`m.common.cancel`の形の参照を集める。ADR-167）。グループは、`const messages = m.libraryFolders;`か`$derived(m.devices.syncView)`の形で受けた時だけ、その先の参照を追える（それ以外の形で受けると、グループの下のキーをすべて使っているとみなす）
  - 引数のある文言は関数にし、語順や単数形・複数形は言語ごとの関数で決める（文字列をつなげて文を作らない）
  - コンソールのログ（`console.*`）・Rustのログは英語で書き、言語の設定では切り替えない（利用者に表示しない）
- `m`は読むたびに今の言語のメッセージを返す。テンプレート・`$derived`・イベント処理の中で読む。スクリプトの初期化時に文字列として取り出すと、言語を切り替えても変わらない（選択肢は値の配列にして、ラベルをテンプレートで`m`から読む。propsの既定値に文言を書かず、テンプレートで`??`で補う）
  - 項目の名前は、項目のIDから表示名への対応表をコンポーネントに作らず、`m.fields[id]`をテンプレートで読む（曲の一覧の列は`#lib/utils/trackColumns`の`trackColumnLabel`）。イコライザのビルトインのプリセットの名前も、表示の言語に合わせる（`m.equalizer.presets`）
- 日付・数値の書式は`i18n.locale`（例: `ja-JP`）を使う（`#lib/utils/format`）
- 言語は設定の`language`。どのウィンドウも、レイアウトの`SettingsSync`が`applyLanguage`で反映し、設定を読み込むまでの間は`restoreLanguage`で前回の言語を使う
- エラー: `toErrorMessage`はcodeごとの汎用メッセージ（`m.errors.byCode`）を使う。日本語では、`NOT_FOUND`・`VALIDATION`・`BUSY`・`UNAVAILABLE`はバックエンドの日本語のメッセージをそのまま表示し、英語では汎用メッセージにする（バックエンドのメッセージは日本語のため）。ただし、利用者が画面で直せる理由は、英語でも理由の文を出す（`m.errors.byReason`。Rustの`error::reason`に置いた文で、bindingsの`TRANSLATABLE_ERRORS`（キー → 日本語の文）から、メッセージの書き出しで見分ける。ADR-151）
- 言葉をそろえる（日本語）: 途中でやめる操作は「中止」（「中断」「止める」と書かない。取り込み・再スキャン・整理・同期・変換・音量の解析・曲の解析）。楽曲は「曲」（「トラック」は、タグの項目の「トラック番号」「トラックの総数」と、音量の正規化の方式の名前にだけ使う）。プレイリストに入れた・外した通知には、プレイリストの名前を入れる
- Rust側にも、画面に出る文言がある: メニューバー・設定ウィンドウのタイトル（`menu.rs`）、トレイのメニュー（`tray.rs`。Dockのメニューと共有する）、編集画面のタイトル（`track_editor.rs`）、ファイル・フォルダを選ぶダイアログ、起動できない時のダイアログ（`startup.rs`）、書き出すCSVの見出し（`library_export.rs`）など。どれも、使う所で`Language`から日本語・英語を選ぶ。言語を変えて保存すると、表示したままになるメニューバー・設定ウィンドウのタイトル・トレイのメニューを、`save_settings`が作り直す

### 一覧の選択とキーボード操作

- 一覧では、矢印キーを押しても一覧をスクロールさせず、選択している項目から隣の項目へ選択を移す（移動先が画面の外なら、見える位置までスクロールする）。移動先の計算は`#lib/utils/listNavigation`の`navigationTarget`（リストは↑↓、グリッドは上下左右、Home・End）で行う
- 曲の一覧（`TrackList`）のリスト表示の列は、`#lib/utils/trackColumns`の定義（`TRACK_COLUMN_IDS`・`TRACK_COLUMNS`）から描画する（ADR-038）
  - 一覧の下の合計（曲数・時間・サイズ。2曲以上を選んでいる時は、その合計も）は、`TrackList`が`#lib/utils/trackTotals`で求めて出す（`showSummary`で隠せる。ADR-114）。既定の列は、タイトル・アーティスト・アルバム・お気に入り・評価・時間（`DEFAULT_TRACK_COLUMNS`）で、既定のウィンドウ（1280×800）で横にはみ出さない幅にしてある
  - 作曲者・グループ・コメント・BPM・ビット深度・チャンネル数と、曲の解析のテンポ・キーは、`Track.details`（`TrackDetails`）にある（ADR-115）。キーの表記は`#lib/utils/musicKey`の`formatMusicKey`
  - 列を足す時は、`TRACK_COLUMN_IDS`・`TRACK_COLUMNS`（幅・そろえ方）・`trackCellText`（セルの文字列）・`trackSort`の`sortKey`（並べ替えの値）と、見出しの表示名（`m.fields`。列のIDと同じキーで、`trackColumnLabel`が読む）を足す。どの列も並べ替えられる
  - 表示する列・列の順番・並び順は、画面ごとに`#lib/stores/trackListView.svelte`の`trackListView(viewId, defaults)`が覚える（localStorageの`muspice:trackListView:<viewId>`）。一覧を置く画面は、`TrackList`に`viewId`と、その画面の既定（`defaultColumns`・`defaultSort`）を渡す。列の幅は、どの画面でも共通で`ui.columnWidths`に持つ
  - プレイリストの画面も`TrackList`で表示する（ADR-039）。`onReorder`を渡すと、渡した順のまま並べている間（並び順がnullの間）だけ、行のドラッグで並べ替えられる（並べ替えの計算は`#lib/utils/reorder`の`moveItems`）。`onRemove`を渡すと、右クリックのメニューとDeleteキーで、選択した曲を一覧から外せる。列はどのプレイリストでも共通（`viewId="playlist"`）、並び順はプレイリストごと（`sortViewId`に`playlistSortViewId(id)`）に覚える
  - 再生中の曲へのジャンプは、`ui.revealTrackId`に曲のIDを入れる。その曲を含む`TrackList`が、行までスクロールして選び、nullに戻す。開いている画面の一覧にない場合は、プレーヤーが全曲の一覧（`isRevealFallback`を付けた`TrackList`）へ移動する
  - 曲からアルバム・アーティストの画面への移動（ADR-110）は、`#lib/utils/libraryReveal`の`goToAlbum`・`goToArtist`で行う。検索を外し、Now Playingの画面を閉じ、`ui.revealGroup`に移る先（アルバムは名前とまとめたアーティスト、アーティストは名前）を置いてから、画面を開く（作曲者は、`goToComposer`でその作曲者の曲の画面を直接開く）。グリッド表示は`LibraryGrid`がカードを選んで（中身の領域を開いて）見える位置へ出し、リスト表示は`LibraryBrowsePage`が左の一覧の項目を選び（`revealKind`・`revealListKey`）、右のペインへ移る先を渡す（アルバムの画面では、`ArtistAlbumsView`がそのアルバムの見出しまでスクロールする）。受け取った方がnullに戻す
  - 移る先のアーティストは、アーティストの画面のまとめ方と同じ（`artistsOf`。アルバムアーティスト、なければコンピレーションは`Various Artists`、ほかは曲のアーティストのそれぞれの値）。右クリックのメニューでは、複数ある曲はサブメニューで選び、名前のクリック・「曲」メニューでは最初のアーティストへ移る
  - 名前を押して移るボタンは、`app.css`の`text-link`（文字のまま見せ、ポインタを置くと下線）で作る
- 曲の一覧（`TrackList`（プレイリストの画面を含む）、アーティスト・アルバムアーティストの詳細（`ArtistAlbumsView`）、再生履歴（`PlayHistoryList`）、右サイドバーのアルバム情報パネル）は、一覧ごとに`#lib/utils/trackSelection.svelte`の`TrackSelection`を作り、行のクリックを`click()`へ、一覧の`onkeydown`を`handleTrackListKeydown`へ渡す
  - 矢印キーで選択を移し、Shift+矢印で範囲選択、Cmd/Ctrl+Aですべて選択、Enterで再生する
  - Shift+クリックの範囲は、Shift+矢印と同じ起点（最後に修飾キーなし・Cmd/Ctrlでクリックした行、または矢印で移した行）から選ぶ（`computeClickSelection`に`TrackSelection`の起点を渡す）
  - 一覧の要素を`role="listbox"`・`tabindex="0"`にしてフォーカスを受け、行は`role="option"`・`data-track-id`を付けてフォーカスを受けない（行をクリックすると一覧の要素にフォーカスが移り、行が消えてもキー操作を続けられる）
  - 表示する一覧が別のものに変わった時（別のアルバムを選んだ等）は`reset()`で選択を消す
  - 仮想スクロールの一覧では、移動先の行の要素がないことがあるため、`handleTrackListKeydown`の`scrollTo`に`VirtualList`の`scrollToIndex`を渡す（渡さない場合は、`data-track-id`の付いた行の要素を探してスクロールする）
  - 見た目の並びが表示順と違う一覧（2列に分けた`ArtistAlbumsView`）は、`handleTrackListKeydown`の`sideTarget`で←→の移動先のトラックIDを返し、`TrackSelection.moveTo`で移す（移動先の位置は`#lib/utils/listNavigation`の`twoColumnSideTarget`。nullを返すと、←→は`columns`に従う）
- 1つだけ選択する一覧（2ペイン表示の左の`ArtistList`。アーティストとアルバムアーティスト）は、`listSelectionTarget`で移動先を求めて選択し、その項目へフォーカスも移す（Tabでは選択中の項目だけに止まる）
- グリッド表示とリスト表示の切り替え（曲・アルバム・アーティスト・ジャンル・作曲者の画面）は、画面ごとに`ui.displayModes`（localStorageの`muspice:displayModes`。画面は`DisplayModePage`）に覚え、最後に表示した方で開く。まだ切り替えていない画面は既定（ジャンルはグリッド表示、ほかはリスト表示）。`LibraryBrowsePage`には`displayModePage`で画面を渡す（ADR-133）
- グリッド表示（`LibraryGrid`: アルバム・アーティスト・ジャンル・作曲者）は、現在位置の項目を枠で示し、Enterで`onOpen`を行う（ジャンル・作曲者はクリックと同じく画面を開き、アルバム・アーティストはダブルクリックと同じく再生する。カードのクリックは選ぶだけ。ADR-078）
- `LibraryGrid`に`detail`（項目と、閉じる関数を受け取るSnippet）を渡すと、グリッド表示の現在位置の項目の中身を、グリッドの下に出す（`GridDetailSplit`。現在位置がない時は出さない。閉じると現在位置を外す。開いた時は、2フレーム待ってから、選んだ項目を`scrollToIndex`で見える位置へ出す）。項目は、検索で絞り込む前の一覧から引く。最近追加した曲の画面は、同じ部品をアルバムの項目だけに使う。領域の高さは`ui.gridDetailHeight`（localStorageの`muspice:gridDetailHeight`。最小`MIN_GRID_DETAIL_HEIGHT`）で、`GridDetailSplit`が、グリッドに120pxを残して収める（ADR-097）
  - 中身の`ArtistAlbumsView`（`compact`）は、領域（`artist-albums`のコンテナ）の幅が48rem以上の時、ディスクごとの入れ物（`.disc-tracks`）をCSS Gridにして、曲を2列に分ける（`grid-auto-flow: column`。段の数は`--track-rows`に曲数の半分の切り上げを渡す）。お気に入りと評価を、ポインタを置いた時だけ出すかは、行（`track-row`のコンテナ）の幅が38rem以下かで決める。2列の時は、←→で隣の列の同じ段の曲へ移る（`sideTarget`。2列かどうかは、現在位置の曲の`.disc-tracks`の`display`で見分ける。ADR-105）
  - `ArtistAlbumsView`の見出しの「その他」は、表示している曲すべて（`displayTracks`。すべて再生と同じ曲）のメニュー（キューへの追加・プレイリストへの追加）を開く。曲は取得済みのため、`GroupContextMenu`を使わず、`BaseContextMenu`に`QueueMenuItems`・`PlaylistSubmenu`を並べる（アーティスト・アルバムアーティストの詳細で同じ。ADR-136）
  - `AlbumDetail`は`ArtistAlbumsView`に`singleAlbum`を渡す。アルバムごとの見出し（`.album-header`）を出さず、一覧の見出しの名前の横に、アーティスト・ジャンルと年・曲数と時間（`.header-meta`。幅が足りない時は省略）を出し、見出しの「その他」と右クリックでアルバムのメニュー（`GroupContextMenu`の`album`）を開く（ADR-107）
  - `singleAlbum`の時は、曲の一覧（`.albums-container`。スクロールする）を入れ物（`.albums-body`。`isolation: isolate`・`container-type: size`）で包み、その中にジャケット画像（`.album-backdrop`。`z-index: -1`で一覧の中身の下に描く）を右下に置く。画像は領域に全体が入る正方形（幅と高さを`min(100cqw, 100cqh)`。入れ物のコンテナには名前を付けず、曲の2列の`@container artist-albums`に当たらないようにする）。右下を中心にした円の`mask-image`（25%から70%で透明へ）と不透明度0.36で薄める。読み込みに失敗した（アートがない）時は、画像の要素を消す（ADR-130）
  - キーの扱い（移動・Enter・修飾キーやカードの中のボタンでは何もしない）は`#lib/utils/listNavigation`の`openableListAction`にまとめる。`LibraryGrid`を使わないグリッド（最近追加した曲。アルバムと曲のカードが混ざり、メニューもカードの種類で変わる）も、これと同じ形（一覧を`role="listbox"`、カードを包む項目を`role="option"`の`grid-item`）にする。最近追加した曲のカードは、アルバムと曲（アルバムのない曲）のどちらも、Enterでダブルクリックと同じく再生する
- アルバム情報パネル（`AlbumInfoPanel`）は、再生中の曲のアルバムを、アルバム名とまとめるアーティスト（`#lib/utils/albumKey`の`groupArtist`）が変わった時だけ`useAlbumTracksQuery`で取得する（同じアルバムの次の曲へ進んでも取り直さない）。アルバムが替わった時は選択を消して先頭へ戻し、再生中の曲が変わった時は、曲を取得した後にその行を見える位置へ出す。上部の曲の情報（`SidePanelTrackDetails`）は、パネルの中で最後に選んだ曲（`TrackSelection.lastSelected`）、なければ再生中の曲（取得したアルバムの曲の内容）を出す（ADR-096）。上部の曲のカード（`SidePanelTrack`）は、曲の情報をキューの曲（キューに入れた時点の内容）から出し、評価とお気に入りは、Now Playingの画面と同じく全曲の一覧・お気に入りの一覧から調べる（再生キュー・曲情報パネルのカードも同じ。ADR-078・ADR-079）
- 選択中の曲のパネル（`TrackInfoPanel`）は、`ui.selectedTrack`（最後に選んだ曲と、選んでいる曲の数。選択を外した・一覧がなくなった後は数が0で、カードの見出しを「最後に選んだ曲」にする）を出す。曲の内容は`useTracksQuery`の全曲の一覧から最新のものを引き、見つからない曲（ライブラリから消えた）は出さない。見出しのスイッチ（`SidePanelSwitch`）は`ui.autoShowSelectedTrack`（localStorageの`muspice:autoShowSelectedTrack`。既定はオフ）を切り替え、オンの間は、`followSelectedTrack`が選択の変化を見た時に、右サイドバーを開いていればこのパネルに切り替える（閉じていれば開かない。ADR-078・ADR-096）。曲を選べる一覧（`TrackList`・`ArtistAlbumsView`・`PlayHistoryList`）は、初期化で`followSelectedTrack`に、`TrackSelection.lastSelected`の曲と選んでいる曲の数を返す関数を渡す（右サイドバーのアルバム情報パネルの一覧は渡さない。同じサイドバーで切り替えるため、曲情報パネルを開くとなくなる）
  - 最後に選択を変えた一覧が出す。その一覧の選択が空になった時と、一覧がなくなった時（画面を移った時）は空にする。出している一覧の曲を取り直した時は新しい内容に入れ替え、ほかの一覧は、曲を取り直しただけ（曲と数が同じ）では上書きしない
  - 曲を選べる一覧を足す時は、`followSelectedTrack`も呼ぶ
- 木の一覧（フォルダ別・年代別の画面の左の`TreeBrowser`）は、`role="tree"`の一覧で、Tabでは選んでいる項目（選んでいなければ先頭の項目）だけに止まる。↑↓・Home・Endで選ぶ項目を移し、→で開く（開いていれば最初の子へ）、←で閉じる（閉じていれば親へ）。キーの扱いは`#lib/utils/listNavigation`の`treeKeyAction`にまとめる。開閉の三角はポインタだけで押し、フォーカスを受けない
- 右サイドバーの再生キューの曲のリストは、一覧（`role="listbox"`）がフォーカスを受け、↑↓・Home・Endで現在位置を移し、Enterで再生し、Delete / Backspaceでキューから削除する（`openableListAction`）。行の中の削除のボタンは、ポインタを置いた行・現在位置の行・フォーカスした時に出す
- オン・オフを切り替えるボタン（シャッフル・お気に入りなど）は、名前を変えず`aria-pressed`で状態を伝える。3つ以上の状態を巡るボタン（リピートのオフ・全曲・1曲）は、`aria-pressed`を付けず、読み上げの名前に今の状態を入れる（「リピート: 全曲」。ADR-126）
- 操作の結果の通知（`Toast`）は、エラーを`role="alert"`、ほかを`role="status"`の領域に出す。スクリーンリーダーは、すでにある読み上げの領域に足した内容だけを読むため、領域は通知がない間も置いておく
- 修飾キーなしの矢印キーは一覧が使う。プレーヤーのショートカット（`Player.svelte`）はCmd/Ctrl+矢印（前へ・次へ・音量）・Cmd/Ctrl+L（再生中の曲を表示）と、Space（再生・一時停止）・S（シャッフル）・R（リピート）・M（ミュート）
  - ⌘N・⌘F・⌘Iなど、メニューの項目にしたキーは、メニューバー（`menu.rs`）が受け取る（ウィンドウの中では扱わない。ADR-109）。画面に出すキーの表記は、macOSの記号（⌘・⌥・⇧・⌃）で書く
  - キーを足す・変える時は、定義の1か所を直す。プレーヤーのキーは`#lib/utils/keyboardShortcuts`の`PLAYER_SHORTCUTS`、メニューの項目のキーは`menu.rs`の表（`MENU_COMMAND_ITEMS`・`KEYED_ITEMS`。`bindings.ts`の`MENU_SHORTCUTS`へ書き出す）。キーボードショートカットの一覧（`ShortcutsDialog`）は、`SHORTCUT_GROUPS`に項目を、`m.shortcuts.items`に文言を足す（載せ忘れ・ツールチップの表記の食い違いは、単体テストが見つける。ADR-184）。キーを画面に並べる時は、`#lib/components/ui`の`KeyCaps`を使う
  - プレーヤーはウィンドウでキーを受け取るため、フォーカスのある要素がキーを使う場合はショートカットを行わない。条件は`#lib/utils/globalShortcuts`の`isGlobalShortcutBlocked`にまとめる
  - ほかの処理が処理したキー（`defaultPrevented`）と、入力の部品（input・textarea・select）・編集できる要素の中、モーダル（`<dialog open>`）が開いている間は、どのショートカットも行わない（モーダルの間は背面の画面と同じく操作できなくする。Cmd/Ctrl+Lで背面の画面を移動しないように）
  - Cmd/Ctrlなしのキー（Space・S・R・M）は、ボタン（Spaceで押す）と、メニュー（`role="menu"`。頭文字で項目を選ぶ）・ボタンから開くパネル（`role="dialog"`）の中では行わない。一覧（`role="listbox"`の要素と、ボタンで作った`role="option"`の項目）では、Spaceで再生・一時停止する
  - キーを自分で扱う部品は、同じキーでショートカットも動かないように、扱ったキーで`preventDefault()`を呼ぶか、Cmd/Ctrl付きのキーを扱わない（プレーヤーのシーク・音量のスライダーは、修飾キーなしの矢印だけを扱う）

### ドラッグ&ドロップ

- 曲の一覧からサイドバーのプレイリストへの追加は、HTML5のドラッグ&ドロップで行う。`#lib/utils/trackDrag`の`startTrackDrag`（`dragstart`）でトラックIDを専用の種類（`TRACK_DRAG_TYPE`）のデータとして運び、`isTrackDrag`（`dragover`）・`readDraggedTracks`（`drop`）で受け取る
- 運ぶ曲は`TrackSelection.beginDrag(trackId)`で決める。選択中の曲の上で始めた場合は選択中の曲すべて（一覧の並び順）、そうでなければその曲だけ
- アルバム・アーティスト・ジャンル・作曲者のまとまりもドラッグできる（ADR-134）。曲を持たない一覧（`LibraryGrid`のカードと行・リスト表示の左の`ArtistList`・最近追加した曲のアルバムのカード）は、`startTrackGroupDrag`でまとまり（`TrackDragGroup`。種類と名前、アルバムはまとめたアーティストも）を別の種類（`TRACK_GROUP_DRAG_TYPE`）のデータとして運び、落とした時に`resolveDraggedTrackIds`が曲を表示順で取得する（`fetchGroupTracks`・`fetchAlbumArtistTracks`。キャッシュがあれば使う）。曲を取得済みのまとまり（`ArtistAlbumsView`のアルバムの見出しと一覧の見出しの名前・右サイドバーのアルバム情報パネルの見出し）は、その曲のIDを`startTrackDrag`で運ぶ
- ドラッグ中の画像は、曲数（曲）か、名前と曲数（まとまり）を出す。カード・行の中のアルバムアート（`AlbumArt`の`img`）は`draggable="false"`にし、画像そのもののドラッグにしない
- 曲・まとまりのドラッグは、ウィンドウの外へも落とせる（macOS。ADR-191）。一覧の側で行うことはない。`startTrackDrag`・`startTrackGroupDrag`で始めれば、レイアウトの`watchTrackDrag`が`dragstart`を受け取り、曲のファイルをOSのドラッグに入れる。画面に届く`dragover`・`drop`の内容（種類・データ）は変わらない
- Tauriのファイルドロップ（`tauri.conf.json`の`dragDropEnabled`）は無効にする。有効だとWebViewに`dragover`・`drop`が届かない（ADR-018）

### ダイアログ

- モーダルは`#lib/components/ui`の`Modal`（ネイティブの`<dialog>`を`showModal()`で表示）を使い、背景のdivや`svelte-ignore`で独自に実装しない。Escキー・背面の操作の無効化（フォーカスの閉じ込め）・閉じた後のフォーカスの復帰はブラウザに任せる
  - 表示状態は呼び出し側が持ち、閉じる操作で呼ばれる`onClose`で`open`をfalseにする。処理中は`dismissible={false}`で閉じさせない
  - 最大幅は`class`（例: `max-w-md`）で指定する。最初にフォーカスする要素には`data-autofocus`を付ける
- `window.confirm` / `window.prompt` / `window.alert`は使わない（ESLintで禁止）。確認は`#lib/utils/dialog`の`confirmDestructive`、テキスト入力は`promptText`を`await`する。操作の結果は、ほかの通知と同じくトースト（`#lib/stores/error.svelte`の`showSuccess`・失敗を含む時は`showWarning`）で出す
  - `confirmDestructive`の実行するボタンの文言（`okLabel`）は、必ず渡す（「削除」「解析する」など、操作の名前。省略できると、削除でない操作の確認に「削除」と出る。#538）
- 軽くて、すぐに戻せる操作（プレイリストから曲を外す）は、確かめずに行い、結果の通知に「元に戻す」を付ける（ADR-145）。`showSuccess`の2つ目の引数に、操作（`{ label, run }`）を渡す。操作の付いた通知は8秒で消える（付かない通知は5秒）。戻すのに必要な値（外す前の位置など）は、操作を行う前に控えて、`run`に持たせる
- 入力した内容を、確かめずに捨てない（ADR-144）
  - 入力の多いダイアログは、`Modal`に`guardInput`を付ける。中の入力欄を書き換えた後（`input`・`change`を受け取った後）は、Escキー・背景クリックで閉じる前に、破棄するかを確かめる（`DiscardConfirm`を重ねて出す）。×ボタンと「キャンセル」は、そのまま閉じる。オートプレイリストの条件・タグの一括ツール・ファイルの整理で使う
  - 別のウィンドウの画面（曲の情報の編集画面・設定）は、変えた内容がある時に、「キャンセル」・Escキー・ウィンドウの閉じるボタン・⌘Wで閉じる前に`DiscardConfirm`（`fullscreen`）で確かめる。OSの確認のダイアログは使わない（編集画面のウィンドウに、その権限を足さないため）。閉じるボタン・⌘Wは、`#lib/utils/windowClose`の`guardWindowClose`で受け取る（変えた内容があるかをRustへ知らせ、止めた時に`WindowCloseBlocked`を受ける。ADR-193）。画面から閉じる時は、同じファイルの`closeWindow`を使う（`getCurrentWebviewWindow().close()`を直に呼ぶと、自分で止めてしまう）
  - Escキーを自分で受け取る所は、日本語入力の変換中（`event.isComposing`。立たないWebViewのために`keyCode === 229`も見る）のキーを無視する（変換を取り消すEscで、画面を閉じない）
  - `confirm`はdialogプラグインにより非同期化されており、同期的に呼ぶと常にtrue扱いになる
  - `prompt`はmacOSのWebView（wry）が実装しておらず、常にnullを返す
- コンテキストメニューからダイアログを開く場合は、使う値を取り出してからメニューを閉じ、その後で`await`する（ダイアログの操作でメニューのコンポーネントが破棄され、`await`後にpropsを読むと失敗するため）

### メニュー・パネル・タブ

- 右クリックなどで開くメニューは、`#lib/components/ui`の`BaseContextMenu`（Bits UIのメニュー）と、その中に置く`MenuItem`・`MenuCheckboxItem`・`MenuRadioGroup` / `MenuRadioItem`・`MenuSub`・`MenuSeparator`・`MenuHeading`で作る。`role="menu"`・`role="menuitem"`を付けた要素を自分で並べない（矢印キーでの移動・先頭の文字での選択・フォーカスの移動と復帰・画面の端での位置の調整は、Bits UIが行う）
- 開く側は、開く位置（`x`・`y`）と対象を状態に持ち、`{#if}`でメニューのコンポーネントを描画する（`BaseContextMenu`に座標を渡す）。右クリックする範囲を`ContextMenu.Trigger`で包まない（仮想スクロールの行ごとに置かずに済み、開く側が選択の更新と対象の決定を行える）
- 項目の処理は`onSelect`に渡す。選ぶとメニューは閉じる（続けて操作する項目は`closeOnSelect={false}`）。アイコンは`icon`のスニペットで渡し、svgに`menu-icon`のクラスを付ける
- 見た目は`app.css`の「メニュー」のクラス（`menu-panel`・`menu-item`など）で決める。選んでいる項目・使えない項目は、Bits UIが付ける`data-highlighted`・`data-disabled`で表す（`:hover`・`:disabled`は使わない。キーボードで選んでいる項目にも同じ見た目を出すため）
- Bits UIの部品に見た目を付ける時は、`child`スニペットで自分の要素を描画し、受け取った`props`を広げる（Bits UIが描画する要素には、コンポーネントの`<style>`のクラスが当たらないため）
- ボタンから開く、入力の部品を置く小さなパネル（再生の補助・絞り込み）は、`#lib/components/ui`の`Popover`（Bits UIのPopover）で作る。ボタンは`trigger`のスニペットで描画し、受け取った属性を`<button>`に広げる。開閉・外側の操作とEscキーで閉じること・フォーカスの移動と復帰・位置の調整を、自分で書かない（`<svelte:window>`でクリックやキーを拾わない）
- タブは、`#lib/components/ui`の`Tabs`と`TabPanel`（Bits UIのTabs）で作る。`role="tablist"`・`role="tab"`を付けた要素を自分で並べない（左右の矢印キーでの移動・タブと内容の対応付けは、Bits UIが行う）。選ばれていない`TabPanel`は隠すだけで残るため、入力の途中の値は消えない
- スライダー（プレーヤーのシーク・音量）は、Bits UIにせず自作のままにしている（ADR-056）
- Bits UIの浮く部品（メニュー・サブメニュー・パネル）は、`Portal`で`<body>`へ描画する。`Modal`（`showModal()`で開く`<dialog>`）の中で使う場合は、`<body>`へ描画すると最前面の層の裏に隠れるため、`Portal`の`to`にダイアログの中の要素を渡す（今はその使い方をしている箇所はない）

### TailwindCSS

- カスタムクラスを`@apply`で適用しない
- コンポーネントの`<style>`先頭に、対象ファイルから`src/app.css`への相対パスで`@reference`を記述する
- 色は`app.css`の変数（`bg-base-*`・`text-text-*`・`bg-surface-*`・`border-border`など）を使い、テーマで変わるべき色に`white`・`black`・`rgba(255, 255, 255, …)`などを直接書かない（ライトテーマで読めなくなるため）。アクセントカラーを薄くする場合は`bg-primary/15`か`color-mix(in oklab, var(--color-primary) 15%, transparent)`。オーバーレイ（`bg-black/50`）・影・色付きの面の上の白い文字は、どちらのテーマでも同じでよい
- 配色はテーマ（`<html data-theme="dark|light">`）ごとに`app.css`で定義する。ダークの色は`@theme static`の値で、ライトの色は「配色（ダーク / ライト）」の`:root[data-theme='light']`で上書きする。`static`は、ユーティリティで使っていない変数も出力させるための指定（Tailwindは、使っていない変数を出力しない。コンポーネントの`<style>`やスクリプトから`var(--color-…)`で読めるようにする）。色の変数を追加したら、`@theme`とライトの配色の両方に書く
- 子のコンポーネントに渡したクラス（`MarqueeText`の`class="track-title"`など）へ`:global`で書く時は、`.queue-track :global(.track-title)`のように親の要素で限定する。`:global(.track-title)`だけにすると、同じ名前のクラスを使うほかのコンポーネントにも当たり、どちらが勝つかがCSSの読み込み順で変わる（常駐する右サイドバーのスタイルが、後から開いた画面のスタイルに上書きされる）
- 見た目は、Tailwindのユーティリティと`app.css`の独自クラス（`btn-primary`・`form-input`など）で作る。部品のクラス集（DaisyUIなど）は入れない（クラス名がコンポーネントの中のクラス名と重なり、意図しないスタイルが当たるため。ADR-055）
  - 補足の文は`hint`、設定の項目の名前と説明は`setting-label`・`setting-description`（`app.css`。文字の大きさと色を、コンポーネントごとに書かない）。この3つは`@layer components`に置いてあり、上下の余白を、置く側がユーティリティで足せる（`class="hint mt-2"`）
  - 余白のユーティリティを足す要素のクラスに、コンポーネントの`<style>`で余白（`m-0`など）を書かない。`<style>`の指定（レイヤーの外）は、ユーティリティ（レイヤーの中）より優先されるため、`mt-2`が効かなくなる
  - プレイリストのアイコンの下地は`playlist-tile`（オートプレイリストは、`smart`を足して色を変える）
- アイコンは、`#lib/components/ui`の`Icon`で描く（ADR-170）。2か所以上で使う形は、`#lib/utils/icons`の表（`ICONS`）に名前で置き、`<Icon name="play" class="w-4 h-4" />`のように使う（同じ形のSVGを、画面ごとに写さない。写すと、テストが落ちる）。1か所だけの形は、その場にSVGで書いてよい
  - 大きさは`class`（`w-4 h-4`など）か`size`（px）、線の太さは`strokeWidth`（既定は2）で決める。お気に入りのハートのように、オンの時に中を塗る形は`filled`
  - `Icon`のSVGは子の部品が描くため、コンポーネントの`<style>`の`.foo svg`は当たらない。大きさを親から決める時は、`.foo :global(svg)`と書く（クラスで決める時は、ユーティリティを`class`で渡す）
  - 飾りとして描く（`aria-hidden`）。意味は、置く側のボタンの`aria-label`・`title`で伝える
- 右サイドバーのパネルの幅は、`app.css`の`--spacing-side-panel`。パネルを切り替えても幅が変わらないよう、再生キュー・サウンド・アルバム情報・曲情報のパネルのどれも同じ幅にする（ADR-077）。パネルを本文の横に並べる間（`ui.isRightSidebarDocked`: 固定した時）は、レイアウトが本文をその幅だけ寄せる（`.main-container`の`margin-right`）。幅を変える時は変数だけを変える
- 右サイドバーのパネル（`src/lib/components/rightSidebar/`）は、`SidePanel`の枠に中身を渡して作る（見出しの文字・高さ（48px）・余白・スクロールを、パネルごとに書かない。ADR-079）
  - 見出しのボタンは`actions`のスニペットに`SidePanelButton`（アイコンのボタン。説明は、ツールチップと読み上げに使う）を並べる。常に見せる領域（曲のカード`SidePanelTrack`）は`top`のスニペット、残りは本文に置く
  - 本文は`SidePanelSection`（小さな見出しと、見出しの右端の操作。イコライザのオン・オフなど）で区切る。設定を並べるパネル（サウンド）は`variant="group"`にし、見出しを大きくして、まとまりの間に区切りの線を引く（ADR-108）。見出しの文字のクラスは、`app.css`の`section-title`（左のサイドバーの見出し）と名前を重ねない。中身がない時は`SidePanelMessage`を出す。仮想スクロールの一覧は、`SidePanel`の`scroll={false}`と`SidePanelSection`の`fill`で残りの高さに広げ、`flush`で左右の余白を行に任せる
  - 中身によって並びが動かないよう、見出し・曲のカード・まとまりの見出しは高さを固定し、文字は1行に収めて省略する（値のない行も高さを空ける）。ボタンは、使えない間も消さずに`disabled`にする
  - サウンドのパネル（`SoundPanel`）は、音の設定を、まとまりのコンポーネント（`ReplayGainSection`・`CrossfadeSection`・`EqualizerSection`・`CrossfeedSection`）で、音を処理する順に並べる。設定を足す時は、まとまりのコンポーネントを作って並べる。まとまりの中の操作は、見出しのオン・オフのスイッチ（`SidePanelToggle`）・選択肢のボタンの並び（`SidePanelOptions`）・名前と値の付いたスライダー（`SidePanelSlider`。離した時に`onchange`）を使う（ADR-099）。オン・オフはどのまとまりも見出しのスイッチで行い（ボタンの並びの「オフ」にしない）、説明の文は出さない（ADR-108）
  - 本文が狭くなるため、ライブラリの見出し（`LibraryHeader`）は、見出しの文字・ボタンの文字を折り返さず、検索欄を縮め、それでも入らなければ項目を次の行へ送る。ほかの画面の見出し（`PageHeader`・`PlaylistPageHeader`）も、入らない操作と検索欄を次の行へ送る
- 再生バー（`Player`）は、画面の下の端に幅いっぱいで重ね、高さを`--spacing-player-height`に固定する（曲がある時・ない時で変えない）。下の端まである部品（左右のサイドバー・ページの領域・Now Playingの画面・モーダル）は、この変数の分だけ下を空ける（`pb-player-height`または`padding-bottom: var(--spacing-player-height)`）。再生バーの中身の高さを変えたら、変数の値も合わせる

### VS Codeワークスペース運用

- `muspice.code-workspace` は `root` / `docs` / `tauri` の3ルート構成とする
- `.vscode/settings.json` の `files.exclude.docs = true` は appルート内での重複表示を避けるために維持し、編集は workspace の各ルートから行う

### エラーハンドリング

- Rustコマンドは `AppResult<T>`（`error.rs` の `AppError`）を返す。エラーは `{ code, message }` 形式でシリアライズされ、messageは日本語のユーザー向け文言とする（英語の表示ではcodeごとの汎用メッセージを使う。「多言語化」参照）
- エラーコード: `DATABASE` / `NOT_FOUND` / `VALIDATION` / `IO` / `METADATA` / `PLAYBACK` / `BUSY` / `UNAVAILABLE`
  - フロントエンドがmessageをそのまま出すのは、`NOT_FOUND`・`VALIDATION`・`BUSY`・`UNAVAILABLE`（利用者向けに書いた文だけを入れる。OS・SQLiteのエラーの文を入れない）。ほかのコードは、コードごとの汎用の文になる（messageはログに残る）
  - 英語の表示でも理由を出したい文（利用者が画面で直せる理由）は、文字列を直接書かず、`error.rs`の`translatable_reasons!`に足して、`error::reason::名前`を使う（`AppError::Validation(reason::TEMPLATE_EMPTY.to_string())`）。値を付ける時は、文の後ろに足す（`format!("{}（{}MBまで）", reason::IMAGE_TOO_LARGE, …)`。英語では値は出ない）。足したら、bindingsを作り直し、`en.ts`の`errors.byReason`に英語の文を足す（足りないと型チェックで失敗する）。ほかの文の書き出しになる文は置けない（Rustのテストが確かめる）
  - 利用者が読んで動ける理由は、`IO`などで返さない（汎用の文に置き換わって、理由が出ない）。アプリのほかの処理が実行中（「形式の変換を実行中です」）は`BUSY`、デバイス・ドライブが使えない状態（外れた・ほかのアプリが使っている）は`UNAVAILABLE`で返す（ADR-150）
- フロントエンドでは `handleError` を必ず経由し、codeでエラーを分類する（部分文字列マッチは行わない。例外は、英語の表示で理由を出す文の見分けだけで、Rustから生成した一覧`TRANSLATABLE_ERRORS`の文と、メッセージの書き出しを比べる。ADR-151）
  - `handleError`は、トーストで知らせ、元のエラーをログファイルに残す（`#lib/utils/errorLog`の`reportError`。ADR-089）。利用者には見せないが、後から調べたい失敗（裏で行う処理の失敗など）は、`console.error`だけにせず、`reportError(error, '英語の文脈')`を呼ぶ
  - 描画・`$effect`の中の例外は、エラー境界（`<svelte:boundary>`）が受け止める。ウィンドウ全体は`routes/+layout.svelte`、メインウィンドウのページの領域は`routes/(app)/+layout.svelte`（サイドバー・プレイヤーは動かし続け、別の画面へ移ると元に戻す）。代わりに出す画面は`ErrorScreen`
  - 複数の曲への処理で、一部だけが失敗した時は、通知でなく、結果のダイアログに残す（`OperationFailuresDialog`。できた数と、できなかった曲・理由の一覧を、閉じるまで出す。ファイルの整理・タグの一括ツール・タグを元に戻す操作・曲とファイルの削除・評価・「このアプリで開く」（1件だけなら通知）。ADR-143）。始めた画面が残らないもの（評価・「このアプリで開く」）の結果は、`stores/operationFailures.svelte.ts`に渡し、`(app)/+layout.svelte`が出す。通知は数秒で消えるため、どの曲が・なぜ失敗したかを読めない。取り込み・形式の変換・デバイスへの同期・音量の解析は、それぞれの画面が一覧を出す
  - 利用者の操作を待たずに繰り返す処理（AIシャッフル・Auto DJの選曲）の失敗は、続けて失敗している間、最初の1回だけ通知する（曲が変わるたびに同じ通知を出さない。成功したら、次の失敗をまた知らせる）
- 時間のかかる処理（同時に実行できるのは1つで、途中で中止できるもの）の「実行中・中止」の状態は、`job_state::JobState`を使う（`job_state!`で、処理ごとの状態の型を作る。ADR-158）。自分で`AtomicBool`を並べない
- 途中で終了すると残りが行われない処理（利用者が始めた、曲のファイルを書く処理）は、始める所で`let _work = quit_guard::begin(&app, Work::…);`を持つ。持っている間、アプリを終了する前に確かめる（ADR-193）。ファイルを選ぶダイアログの間は持たない（選び終えてから始める）。終了しても次に続きから行われる処理（再スキャン・曲の解析）には付けない
  - `begin()`が返すガードが、実行中の印を持つ（破棄すると外れる。失敗しても、パニックしても外れる）。実行中なら`None`が返るので、`BUSY`にする
  - 処理を別のスレッドで行う時は、始めた側が`hand_over()`でガードを手放し、スレッドの中で`take_over()`して、処理を`catch_unwind`で包む（`music_analysis::run_job`が手本）
  - 中止は、`request_cancel()`（実行中の時だけ、印を付ける）と、処理の区切りで確かめる`cancel_flag()`・`is_cancel_requested()`
- ファイルを書く時は、書きかけを残さない（`atomic_file`。ADR-158）。利用者が選んだ場所への書き出し（M3U・ライブラリのXMLとCSV）は`write_exported_file`（一時ファイルの名前にUUIDを入れ、利用者のファイルと重ならないようにする）、アプリのデータ（設定・再生状態・ミニプレーヤーの記録・デバイスの管理ファイル）は、決まった名前の一時ファイルで`replace_file`（異常終了で残っても、次の書き込みで消える）。`std::fs::write`で直に書かない（音楽ファイルへの書き込みは、`metadata::write_atomically`。ADR-074）
- ライブラリを変えた後の後始末は、決まった関数を呼ぶ（ADR-158）: ほかのウィンドウへの通知は`commands::notify_library_changed(app)`（`LibraryChanged`を直に送らない）、アルバムアートのキャッシュは`AppState::clear_album_art_cache()`（ファイル・フォルダの画像が変わりうる操作の後）か`invalidate_album_art(&ids)`（書き換えた曲だけが分かる時）。曲のIDが同じままファイルが変わる操作（結び付け直し・形式の変換の置き換え）でも、キャッシュを消す
- 状態を`Mutex`で持つ時は、壊れたロック（持ったままパニックしたスレッドがある）を回復して続ける（`.lock().unwrap_or_else(|poisoned| poisoned.into_inner())`。ADR-158）。エラーにしたり、黙って何もしなかったりしない（再起動するまで、その状態を使う操作がすべて失敗する・選んだものが消える）。`LOCK`のエラーコードは、ない
  - 画面で確かめる間にRust側が預かる値（選んだファイル・フォルダなど。多くても1つ）は、`Mutex<Option<T>>`を自作せず、`held::held_state!`で型を作る（`hold`・`hold_if_empty`・`take`・`get`・`clear`・`read`）
- DBアクセスはコマンド層で `AppState::with_db` を経由し、ロックの取得と、壊れたロックの回復を一元化する
  - 複数の書き込みを1つのトランザクションにまとめる時は、`AppState::with_transaction`を使う（クロージャが成功したらコミットし、失敗したら何も書き換えない。開始・コミットを自分で書かない）
  - SQLの層（`repository.rs`・`playlist.rs`など）の関数が、自分の書き込みをまとめる時は、`db::atomically(conn, db_error("操作の名前"), |conn| …)`を使う（セーブポイント。ADR-159）。`conn.transaction()`・`unchecked_transaction()`を直に書かない（トランザクションの中から呼ぶと失敗するため、`with_transaction`の中で使えず、同じ処理を「開く関数」と「開かない関数」に作り分けることになる）。`atomically`は、トランザクションの中からも呼べて、失敗した時に自分の分だけを取り消す。引数は`&Connection`で受ける（`&mut`にしない）
  - SQLの失敗は、`error::db_error("操作の名前")`で`DATABASE`のエラーにする（`.map_err(db_error("曲の取得"))`。メッセージは「{操作}に失敗しました: {SQLiteのエラー}」）。見つからない時を区別する問い合わせは、`optional()`で`Option`にしてから、`NOT_FOUND`にする
  - DBを使う処理がパニックした後も、`with_db`はロックを回復して続ける（回復しないと、再起動するまですべてのDBの操作が失敗する）。途中で止まった処理のトランザクションが残っていれば取り消し、ログに残す
- ファイルI/O・タグ解析・大量のDB書き込みなど重い同期処理は `commands::run_blocking` で実行する（asyncコマンド内で直接行うと非同期ランタイムのワーカーを占有する）。状態が必要な場合は `AppHandle` を受け取り、クロージャ内で `app.state::<AppState>()` から取得する
  - 軽いDB操作（1回の問い合わせで終わるもの。全曲の取得でも5万曲で約0.13秒）は、asyncの本体で`with_db`を呼んでよい（`run_blocking`へ移すスレッドの切り替えを省く）。DBのロックを長く持つ処理（バックアップの`VACUUM INTO`・インポートのまとめた書き込み）の間は、`with_db`を呼んだコマンドがロックを待ち、その間ワーカー（CPUのコア数）を1つ塞ぐ。待つ間に画面が取得を続けて呼ぶと、ほかのasyncのコマンドも遅れる。ロックを長く持つ処理を足す時は、画面がその間に取得を繰り返さないか（進捗のイベントのたびに取り直さないか）を確かめる
  - DBを使わない短い処理（`cancel_*`など、預かったものを手放すだけ）は、asyncにしない同期のコマンドにする（メインスレッドで動くため、ワーカーが塞がっていても待たない）。同期のコマンドも、ほかと同じく`AppResult<T>`を返す（バインディングの形をそろえる）
- トラック関連のSQLは `repository.rs`、プレイリスト関連のSQLは `playlist.rs`、オートプレイリストのSQLは `smart_playlist/`（表の読み書きは`mod.rs`、条件から作るSQLは`rules.rs`）、ライブラリフォルダの記録のSQLは `library_folder.rs`、ライブラリから削除した曲の記録のSQLは `removed_tracks.rs`、転送先デバイスの記録のSQLは `device.rs` に集約する（コマンド層に生SQLを書かない）
- オートプレイリストの条件からSQLを作る時は、項目・比べ方を列挙型から決まった式へ対応させ、値はすべてプレースホルダーで渡す（入力した文字列をSQLへ埋め込まない）。項目を足す時は、Rustの列挙型（`TextField`など）と、フロントの`#lib/utils/smartPlaylist`の`RULE_FIELDS`、モックの`#lib/mocks/smartPlaylist`に足す
- ログは `log` クレートのマクロ（`log::info!` / `log::warn!` / `log::error!`）で出力する。`lib.rs` の `log_plugin()` が `tauri-plugin-log` を `log` のロガーとして登録しており、Tauriや依存クレートのログも同じ出力先に記録される
  - 出すレベルは`Info`まで。このクレートのログだけ、デバッグビルド（`npm run tauri dev`）では`log::debug!`も出す（ADR-167）。握りつぶしてよい失敗の理由など、普段は要らないが開発中に追いたいものは、`log::debug!`にする。リリースビルドでは出ないため、利用者の問い合わせで要るものは`log::info!`以上にする
  - 標準出力・標準エラーへ直に書かない（`println!`・`eprintln!`・`dbg!`。ログファイルに残らない。clippyが知らせる）
  - プラグインのJS API（`log:default` 等）はcapabilityに追加しない。WebViewからログを書き込ませない（ADR-005）
  - ログの文言は英語で書く（フロントの`console.*`、panicのメッセージ（`expect`など）も同じ）。ログにだけ渡す引数（再スキャンの理由など）も英語にする。`AppError`のメッセージ（利用者に表示する）は日本語のため、ログに埋め込んだエラーの部分は日本語になる

### 型共有（tauri-specta）

- Rust⇔TypeScriptの型とコマンド呼び出しは tauri-specta が `src/lib/bindings.ts` に自動生成する（生成物のためlint/formatの対象外・手動編集禁止）
- 生成タイミング: デバッグビルド起動時（`npm run tauri dev`）、または `cargo test export_typescript_bindings`
- 新しいコマンドを追加する手順:
  1. コマンド関数に `#[tauri::command]` を付与する（`#[specta::specta]`は要らない。tauri-specta 2.0.0-rc.30から、Tauriが出すコマンドの情報で呼び出しを作る）
  2. 引数・戻り値の型に `specta::Type` を derive する
  3. `lib.rs` の `specta_builder()` 内 `collect_commands![]` に追加する（`invoke_handler`は自動で追随する）
- フロントエンドは `invoke()` を直接使わず `commands.xxx()` を使う（コマンド名・引数・戻り値が型チェックされる）
- バックエンド→フロントエンドのイベントを追加する手順:
  1. `events.rs` に `#[derive(Serialize, Type, Event)]` の型を定義する（イベント名は型名のケバブケース）
  2. `lib.rs` の `collect_events![]` に追加する（未登録のまま `emit` するとパニックする）
  3. Rust側は `イベント.emit(&app_handle)`、フロントは `events.xxx.listen()` を使う（`@tauri-apps/api/event` の `listen` を文字列で直接呼ばない）
- 型定義は `src/lib/types/models.ts` が `bindings.ts` の型をすべて再エクスポートする（`export type *`。Rust側で型を足しても、ここを直す必要はない）。TS側で手書きの重複定義を作らない
- フロントと共有する定数（設定の値の範囲など）は、`specta_builder()` の `.constant()` で `bindings.ts` にエクスポートし、TS側で同じ値を書かない（例: `MAX_CROSSFADE_SECONDS`・`LIBRARY_SCAN_INTERVALS`）
- `i64`/`usize` はTypeScriptへ直接エクスポートできない（精度損失防止）。件数は `u32`、`i64` は `#[specta(type = specta_typescript::Number)]` で明示する
- 省略可能な入力（`Option<T>`）は `#[specta(optional)]` を付け、TS側で `field?: T | null` として扱えるようにする
- `Option`の項目を持つ型などは、`bindings.ts`で、Rustが書き出す形（`Track_Serialize`。すべてのキーがある）と、Rustが読み込む形（`Track_Deserialize`。`Option`の項目は省ける）に分かれる。元の名前（`Track`）は、書き出す形（フロントエンドが受け取る形）にしてある（`lib.rs`の`received_shape_aliases`が、書き出しの後に直す。ADR-173）。画面のコードは、元の名前だけを使う。コマンドの引数は`…_Deserialize`の型で、受け取った値をそのまま渡せる
  - モックのバックエンド（`src/lib/mocks/backend/`）は、コマンドを受け取る側のため、引数が`…_Deserialize`の型で届く。省かれた項目は、Rustと同じく値なし（`?? null`）にしてから、状態に入れる

### 状態管理の使い分け

| 状態                                           | 管理方式               |
| ---------------------------------------------- | ---------------------- |
| UI表示状態・トースト通知・イコライザ・再生状態 | Runes（`*.svelte.ts`） |
| トラック/プレイリスト/検索結果                 | TanStack Query         |
| DB接続・アルバムアートのキャッシュ・処理の排他 | Tauri `AppState`       |

## 開発・品質コマンド

```bash
npm install
npm run tauri dev
npm run dev
npm run dev:mock
npm run check
npm run lint
npm run lint:md
npm test
npm run format
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

- `npm run tauri dev`は、開発用の設定（`src-tauri/tauri.dev.conf.json`）を重ねて起動する（`scripts/tauri.mjs`。ADR-166）。`identifier`が`com.ban367.muspice.dev`になり、アプリのデータ（DB・設定・バックアップ）とログが、普段使いのアプリと別の場所になる。既定の音楽フォルダも`Muspice Dev`になる。普段使いのデータで確かめたい時は、`MUSPICE_REAL_DATA=1 npm run tauri dev`
  - `tauri.dev.conf.json`に書くのは、`identifier`だけ（ほかの設定は、`tauri.conf.json`のものを使う）。`dev`以外（`build`など）と、`--config`を自分で指定した時は、何も重ねない（見るのは、Tauri CLIの引数だけ。`--`より後ろの、cargoやアプリへ渡す引数の`--config`は、指定とみなさない）
  - 表の定義の版を上げたブランチを起動しても、普段使いのDBは、退避も書き換えもされない（開発用のDBが退避される。ADR-129）
- `npm run lint:md`は、Markdownをmarkdownlint（markdownlint-cli。ADR-060）で確かめる。設定は`.markdownlint.jsonc`。対象はリポジトリのすべての`.md`（`.github`などドットで始まるフォルダを含む）で、`.gitignore`のものと`src-tauri/target`は除く
- `vite.config.js`・`eslint.config.js`も、Prettier・ESLintの対象にする（Node.jsで動くため、ESLintではNode.jsのグローバル変数を使える）

### ツールチェーンの版

- Node.js: `.node-version`（26.15.1。LTSの版）だけに書く。CIの`setup-node`は`node-version-file`で、miseは`mise.toml`の`idiomatic_version_file_enable_tools`で、このファイルを読む。Nodeの版は手で上げる（Dependabotは`.node-version`を上げない）。遅れは、`.github/workflows/node-version.yml`が毎週、同じメジャーの最新の版と比べて、Issueを立てて知らせる（ADR-124）
  - `package.json`の`engines`（Node.js 24.15以上・npm 11以上）を、`.npmrc`の`engine-strict=true`で守らせる。npm 10（Node.js 22）では、依存のpeerの食い違いでlockfileを入れられない。24.15は、依存（markdownlint-cliが使う`ini`）が求める最小の版
- Rust: `rust-toolchain.toml`だけに書く（ほかの所には版を書かない。Dependabotが上げるたびに食い違うため）。CIは`rustup toolchain install`でこの版とコンポーネントを入れ、miseも同じファイルを読む（miseは`RUSTUP_TOOLCHAIN`を設定するため、`mise.toml`や全体の設定の`rust = "stable"`が使われると、`rust-toolchain.toml`より優先される）
  - 新しい版は、Dependabot（`rust-toolchain`）が毎週PRで上げる。新しい版のclippyのlintで落ちたら、そのPRで直す（stableのままだと、コードを変えていないPRでもCIが急に落ちる。ADR-060）
  - `src-tauri/Cargo.toml`の`rust-version`は、`rust-toolchain.toml`の版以下にする（`rust-version`は、使う標準ライブラリのAPIに合わせて上げる。`rust-toolchain.toml`の版と同じとは限らない）。それより新しい標準ライブラリのAPIを使うと、clippy（`incompatible_msrv`）が知らせる

## テスト方針

- Rustユニットテストを `cargo test` で実行
  - テストは、対象のファイルの末尾の`mod tests`に書く。テストが1,000行を超えたら、`<モジュールの名前>/tests.rs`へ出し、元のファイルには`#[cfg(test)] mod tests;`だけを残す（ADR-168。`repository`・`playback/engine`・`metadata`・`device_sync`・`commands/import`・`library_folder`）。出しても、`use super::*;`でモジュールの非公開の関数を呼べる
  - 再生エンジン（`playback/`）は、音声デバイスのない環境でも動かせるよう、出力を`OutputBackend`で差し替えてテストする（エンジンをスレッドなしで動かし、出力のコールバックの代わりにテストから音声を取り出す）
  - 非可逆の形式（MP3・AAC・Opus・Vorbis）の、曲の頭・終わりの余分とシークの位置は、`src-tauri/tests/fixtures/playback/`の短いファイルで確かめる（作り直す手順は`decoder.rs`のテストのコメント）
  - 実際の出力デバイスでの再生は、手動のテストで確かめる（音量を0にするため音は出ない）: `PLAYBACK_TEST_FILES=a.flac:b.mp3 cargo test real_output -- --ignored --nocapture`。再生位置・曲の切り替わりの通知と、かかった時間（実時間で再生されたか）、音切れのログを表示する（`PLAYBACK_TEST_CROSSFADE=2`でクロスフェードの秒数、`PLAYBACK_TEST_PLAIN=1`で途中の操作なしを指定できる）
  - テストの曲のデータ・一時フォルダ・確認用のファイルの場所は、`test_support`（`#[cfg(test)]`）から作る（ADR-165）。`Track`の全項目を、テストごとに書かない: `Track { title: Some("曲".to_string()), ..test_support::track("t1", "/music/t1.mp3") }`のように、テストが確かめる値だけを書く。DBへの登録は`test_support::insert_track(conn, &track)`（アプリの登録の関数を通す。`INSERT INTO tracks`を直に書かない）。一時フォルダは`TempDir`、再生の確認用のファイルは`playback_fixture(name)`
- フロントエンドのロジック（ストア・ユーティリティ）は Vitest で単体テストする（`npm test`）
  - テストは対象と同じディレクトリに `*.test.ts` として置き、Node環境で実行する。テスト内で`$state`・`$effect`などのRunesを使う場合は `*.svelte.test.ts` にする
  - テストの環境には`localStorage`がない（Node.js 25以降のグローバルの`localStorage`は、`vite.config.js`の`test.execArgv`の`--no-experimental-webstorage`で無効にする。有効のままだと`undefined`を返して警告を出す）。保存を確かめるテストは、メモリ上の実装に差し替える
  - Svelteはアプリと同じクライアント向けにコンパイルする（`vitest.environment.ts`の環境と、Vitest実行時の`resolve.conditions: ['browser']`）。組み込みの`node`環境ではサーバー向けになり、`$effect`が実行されない
  - コンパイルした`.svelte`は、読み込まれた時にDOMの操作の準備をする（Svelte 5.60から。`svelte/internal/init-operations`が`window`・`document`を使う）。テストにはDOMがなく、コンポーネントを描画もしないため、Vitestの実行時だけ、Svelteがブラウザでない環境に使う「何もしない」モジュールに差し替える（`vite.config.js`の`resolve.alias`。`.svelte`を含む依存（`@tanstack/svelte-query`）を読み込むテストが、`window is not defined`で落ちるのを防ぐ）
  - コンポーネント内の判定ロジックはテストしやすいよう `#lib/utils` の純粋関数へ切り出す（例: `selection.ts`、`listNavigation.ts`）
  - テストの曲のデータは、`#lib/testing/factories`の`makeTrack(id, overrides)`から作る（ADR-165）。`Track`の全項目を、テストごとに書かない（項目を足した時に直すのは、`factories.ts`だけになる）。テストごとの既定値が要る時は、`makeTrack`を呼ぶ薄い関数にする（`const track = (id: string) => makeTrack(id, { duration: 180 })`）。`#lib/testing`は、アプリのコード（テストでないファイル）からimportしない
- 変更前後で最低限以下を確認する（`npm run verify`で、CIと同じ並びで、まとめて流せる。失敗した所で止まり、そのチェックの終了コードで終わる。`-- --frontend`・`-- --backend`で、片方だけを流す。先に、`node_modules`が`package-lock.json`と合っているかを確かめ、合っていなければ流さない（古い`node_modules`のままでも、チェックは通ってしまうため）。CIのコマンドを変えたら、`scripts/verify.mjs`も変える（食い違うと、`verify.test.mjs`が落ちる））
  - 型チェック（`npm run check`）: 警告も失敗扱い。Tailwindの`@apply`/`@reference`をCSS言語サービスが解釈できず誤警告になるため、CSS診断は対象外（`--diagnostic-sources js,svelte`）
  - Lint（`npm run lint`）: 警告も失敗扱い（`--max-warnings 0`）
    - アプリのコード（`src/`）には、型を使うルールもかける（`no-floating-promises`・`no-misused-promises`）。待たないPromiseは、失敗が黙って消える（未処理の拒否になる）ため、待つか、結果を使わないことを`void`で書く
    - `void`にしてよいのは、失敗を自分で扱う呼び出しだけ: 失敗をトーストにする関数・ミューテーション（`withErrorToast`を通すもの。`mutate()`）、キャッシュの無効化（`queryClient.invalidateQueries`）、画面の移動（`goto`）。結果を待って続きを行う時は、`await`して、`catch`の中に「トーストで知らせ済み」と書く（`console.error`だけにしない。後から調べたい失敗は`reportError`）
  - フロントエンドテスト（`npm test`）
  - Rust静的検査（`cargo clippy --all-targets ... -D warnings`。`--all-targets`で、テストのコードも見る。CIは、`--locked`も付ける（`Cargo.toml`だけを変えて`Cargo.lock`を上げ忘れた変更を、黙って解決せずに落とす））
    - 既定のlintに加えて、`src-tauri/Cargo.toml`の`[lints.clippy]`のlintも見る（ADR-167）: `unwrap`（`expect`に英語の理由を書くか、エラーとして返す）・`dbg!`・`todo!`・`unimplemented!`・`println!`・`eprintln!`・理由（`// SAFETY:`）のない`unsafe`のブロック。テストのコードでは、`unwrap`・`dbg!`・`println!`を使ってよい（`src-tauri/clippy.toml`）
  - Rustテスト（`cargo test`。CIは、`--locked`を付ける）

### 長い一覧の描画（仮想スクロール）

- 件数が多くなる一覧は、`#lib/components/ui`の`VirtualList`で描画する（曲の一覧`TrackList`（プレイリストの画面を含む）、再生キュー、`ArtistList`、`LibraryGrid`）。見えている行とその前後の少しの行だけを描画するため、数万件でもDOMの要素は数十個に収まる
- `VirtualList`がスクロールする領域になる（親で高さを決める）。列の見出しは`header`に渡すと上に固定される。`role`・`tabindex`・`onkeydown`などは、項目を並べる要素に渡される
  - 一覧のまわりの余白は、`scrollerClass`でスクロールする領域の中に付ける（外側に付けると、カードの影や選択の枠が端で切れる）。項目を並べる要素（フォーカスを受ける）は、見出しと上の余白の分だけ下から始まるため、`VirtualList`がその分の`scroll-margin`を付ける（付けないと、メニューを閉じた後などにフォーカスが戻った時、ブラウザーがその分だけスクロールする）
- 行の高さはすべて同じとして扱う。高さは決め打ちにせず、描画した行を実測する（`estimatedRowHeight`は最初の描画だけに使う）。`minColumnWidth`を渡すとグリッドになり、幅に入るだけ列を並べる
  - 高さがそろわない項目（名前の長さで高さが変わるジャンルのカード）は位置を正しく求められないため、すべて描画する（`LibraryGrid`の`virtualized={false}`）。数の多い作曲者のカードは、名前を2行までにして高さをそろえ、見えている分だけを描画する
- `row`は、項目ごとに要素を1つだけ描画する（描画した行の数を、要素の数から数えるため）
- ジャケット画像のカード（アルバム・アーティスト・最近追加した曲・曲のグリッド表示）は、幅を`ui.gridCardWidth`（スライダーの値`ui.gridCardSize`に、枠の内側の余白を足した幅）に決めて、列の中央に置く（`justify-items-center`。`LibraryGrid`では`centerCards`）。幅を決めないと、長い名前の幅までカードが広がり、隣の列に重なる。ジャケット画像はカードの幅いっぱいに出す。間隔は`GRID_CARD_GAP`、見た目は`app.css`の`grid-card`・`grid-card-art`・`grid-card-title`・`grid-card-subtitle`でそろえる。ポインタを置くと出る再生ボタン（`play-overlay`・`play-button-circle`）は、覆いをコンテナにして、画像の40%（20〜48px。`cqmin`）にする（ADR-097）
  - スライダーの値（ジャケット画像の1辺）は50〜150px、既定値は100px（`MIN_CARD_SIZE`・`MAX_CARD_SIZE`・`DEFAULT_CARD_SIZE`。保存しない）。既定のウィンドウ（幅1280px。左のサイドバーを開き、右のパネルを閉じた時）では、アルバムのグリッドが既定値で7列、最大で5列になる。最大を200pxにしていた時は、大きい方が使われず、既定値（120px）でも列が少なかったため、既定値と最大を下げた
- 表示範囲・列数・スクロール先の計算は`#lib/utils/virtualList`の純粋関数（`computeVirtualRange`など）で行う
- 描画されていない行があるため、行の要素を探す処理（`querySelector`・`scrollIntoView`）には頼らない。位置は一覧の中の順番（index）で扱い、スクロールは`scrollToIndex`、グリッドの列数は`getColumns`を使う。`scrollToIndex`は、表示した直後（見える高さ・行の高さを測る前）に呼ばれた場合、測った後でスクロールする（見積もりの高さでは、違う位置へ出すため）
- 一覧の全件を対象にする処理（並び替え・選択・行ごとの判定）は、数万件でも重くならないようにする
  - 並び替えは`#lib/utils/trackSort`の`createTrackSorter`を使う（評価の変更などで一覧が作り直されても、並び替えに使う値が同じなら比較をやり直さない）
  - 行の中で`indexOf`・`includes`のような全件の走査をしない（行の位置は`row`が受け取るindexを使う）
  - 再生キューへの追加は`player.svelte.ts`の`addToQueue`・`addNextInQueue`を使う（`splice(...tracks)`のような引数への展開は、件数が多いと失敗する）

## ブラウザでの動作確認（IPCモック）

Tauriのウィンドウ（macOSではWKWebView）はブラウザ自動化ツールから操作できないため、Claude Code等でのUI確認はTauri IPCをモックしたブラウザで行う（判断の経緯は`decisions.md`のADR-006）。

- 起動: `npm run dev:mock`（Viteの`mock`モード・ポート1430）。Claude Codeでは`.claude/launch.json`の`web-mock`でプレビューを起動する
- 仕組み: `src/hooks.client.ts`が`mock`モードのときだけ`#lib/mocks/tauri`を読み込み、`@tauri-apps/api/mocks`で`window.__TAURI_INTERNALS__`を差し替える。`tauri dev`・本番ビルドではバンドルに含まれない
- `src/lib/mocks/`の構成:
  - `backend.ts`: `commands`の全コマンドをメモリ上で再現するバックエンドの入口（状態を作り、領域ごとのコマンドを1つの表にまとめる。テストや開発者ツールから状態を切り替える関数も、ここに置く）。ハンドラ表の型を`bindings.ts`から導出しているため、Rust側でコマンドを追加・変更したら型エラーに従ってここも更新する。送るイベントも、名前（`events`のキー。`importProgress`など）と内容の型を`bindings.ts`の`events`から導出しているため、Rust側でイベントの名前・項目を変えると型エラーになる（IPCで送る名前は`MOCK_EVENT_NAMES`。`bindings.ts`と同じかはテストで確かめる）。進み具合のイベント（インポート・再スキャン・場所の付け替え・変換・音量の解析・ファイルの整理・デバイスの同期）は、待ち時間を挟んで送るため、進捗の表示を確かめられる
  - `backend/`: バックエンドの中身（ADR-169）
    - コマンドは、Rustの`commands/`のモジュールと同じ分け方で置く（`commands/tracks.rs`のコマンドは`backend/tracks.ts`の`tracksHandlers`。名前を言い換えているのは3つ: `metadata_cmd` → `metadata`・`playlist_cmd` → `playlists`・`smart_playlist_cmd` → `smartPlaylists`）。Rust側でコマンドを足したら、同じ名前のファイルに足す（置き場所が食い違うと、テストが落ちる）。モジュールを足したら、ファイルを足して、`backend.ts`の表に加える
    - 状態は、`state.ts`の`MockState`（1つのオブジェクト）に持つ。コマンドと、その中で使う関数は、最初の引数`s`で受け取る（モジュールの変数に状態を持たない。テストごとに`createMockBackend`で作り直すため）
    - 複数の領域で使う関数は、持ち主の領域のファイルから`export`する（曲を探す`findTrack`は`tracks.ts`、プレイリストの曲は`playlists.ts`）。状態に触れない共通の関数（エラー・IDの確認・並べ替え・パス）は`shared.ts`、コマンドの表・イベント・作る時の設定の型は`types.ts`
  - `fixtures.ts`: 初期データ。状態はメモリ上のみで、リロードすると初期状態に戻る
  - `media.ts`: アルバムアート（SVGのdata URL）の生成。`albumart`プロトコルの代わりに`convertFileSrc(id, 'albumart')`がdata URLを返す
  - `smartPlaylist.ts`: オートプレイリストの条件に合う曲を、Rust側と同じ規則で求める
  - `fileOrganize.ts`: ファイルの整理の書式の解釈と、整理後の場所の計画（Rust側の`file_organize.rs`と同じ規則）
  - `playbackEngine.ts`: 再生エンジンのコマンドと通知の再現。音は鳴らさず、時計に合わせて再生位置・曲の切り替わり（ギャップレス再生・クロスフェード）・曲の終わりを進める
  - `tauri.ts`: event・dialog（確認のダイアログ）・window・app（アプリの版。`tauri.conf.json`の`version`を返す）プラグインと`convertFileSrc`の差し替え
- ネイティブメニューのイベントや確認ダイアログの回答は、開発者ツールから`window.__MUSPICE_MOCK__`で操作する
  - `window.__MUSPICE_MOCK__.emit('open-import-dialog')`（`import-files-requested` / `toggle-sidebar` / `toggle-mini-player` / `show-about-dialog`も同様）
  - `window.__MUSPICE_MOCK__.emit('playback-control', { type: 'next' })`で、「再生」メニュー・OSのメディアキーの操作を再現する
  - `window.__MUSPICE_MOCK__.emit('menu-command', { type: 'setRating', rating: 8 })`で、「曲」メニューの操作を再現する（メニューのキーは、ブラウザでは使えない）
  - `window.__MUSPICE_MOCK__.nowPlaying()`で、OSのNow Playingへ伝えた内容を確認する（ブラウザにはOSの表示がないため）
  - `window.__MUSPICE_MOCK__.loseOutputDevice()`で、再生に使っていた出力デバイスが外れたことにする（再生中なら一時停止し、トーストが出る。ADR-179）
  - `window.__MUSPICE_MOCK__.setStartupNotices([{ kind: 'databaseQuarantined', quarantinedPath: '/data/muspice-unreadable-20261113-093000.db', hasBackups: true }])`で、起動時の知らせ（ADR-088）を用意する。画面は起動した時にだけ受け取るため、用意した後に`#lib/stores/startupNotices`の`showStartupNotices()`を呼んで確かめる
  - `window.__MUSPICE_MOCK__.setM3uImportMode('clean')`で、M3Uの読み込みで選んだことにするファイルを切り替える（`partial`: 対応が付かない行がある（既定）・`clean`: すべて対応が付く・`cancel`: 選ばなかった）。ファイルを選ぶダイアログはRust側が開くため、モックは決まった結果を返す
  - `window.__MUSPICE_MOCK__.setFileImportMode('cancel')`で、ファイルを選ぶインポートで選ばなかったことにする（`pick`: 2つの音楽ファイルを選んだ（既定））。`window.__MUSPICE_MOCK__.openFiles(['a.flac'])`で、Finderの「このアプリで開く」でファイルが開かれたことにする（インポートして再生される）。ウィンドウへのドロップは、`DataTransfer`に`File`を入れた`dragover`・`drop`を`window`へ送ると確かめられる（パスの読み取りは再現せず、名前のファイルがあることにする。拡張子のない名前は、6曲のあるフォルダとする）
  - 形式の変換は、どの環境でも変換できることにし、1曲を300msで変換したことにする（書き出しは場所を覚えるだけ、置き換えは曲の場所と形式を書き換える）。`window.__MUSPICE_MOCK__.setConvertExportFolder(null)`で、書き出すフォルダを選ばなかったことにする（既定は`/Users/mock/Export`）
  - 音量の解析は、1曲を250msで読んだことにして進捗を送り、ゲインは曲の長さから決まる値にする（同じ曲は、何度解析しても同じ値）。フィクスチャの曲の3分の1には、音量の情報がない
  - `window.__MUSPICE_MOCK__.addDuplicateTracks()`で、今ある曲と同じタイトル・アーティストの曲を、ライブラリフォルダの中の`Downloads`に足す（重複した曲の画面と、ファイルの整理の確認用。整理すると、移せる曲・移動先に同じ名前のファイルがある曲・同じ移動先になる曲が出る）。ファイルの整理は、実ファイルがないため、動かせる曲は常に移せたものとして、曲の場所だけを書き換える（歌詞ファイル・フォルダの画像・空のフォルダの扱いは再現しない。1曲を200msで移したことにして進み具合を送り、中止できる）。音楽フォルダへ集める時は、`/Volumes/名前`の下の曲を別のドライブの曲としてコピーの容量に数える（`setFolderResult('/Volumes/Backup/Album')`で取り込んだ曲など）
  - `window.__MUSPICE_MOCK__.setAlbumArtPickMode('cancel')`で、アルバムアートの埋め込みで選んだことにする画像を切り替える（`pick`: 埋め込める画像（既定。選ぶたびに違う色の画像になる）・`cancel`: 選ばなかった・`tooLarge`: 大きすぎる画像）。フィクスチャでは、「Midnight Circuit」がフォルダの画像（`cover.jpg`）、「Quiet Rooms」がアートなし、ほかは埋め込みの画像
  - `window.__MUSPICE_MOCK__.setExclusionFolder('/Users/demo/Music/Podcasts')`で、読み込まないフォルダの追加で選んだことにするフォルダを変える（`null`は、選ばなかった）。既定は、ライブラリフォルダの中で曲のある、まだ除外していない最初のフォルダ（中の曲を外すかの確認が出る）。`/Users/demo/Music`には、既知のアプリのフォルダ（`Music`・`MusicBee`）を除外として入れてある。除外を外した時の再スキャンは「変更なし」にする
  - 音楽フォルダは、はじめはOSの音楽フォルダ`/Users/demo/Music`（ライブラリフォルダとして登録してあり、既定のフォルダ`/Users/demo/Music/Muspice`を含むため、起動時にこのフォルダに印を付けた状態。ADR-139）。既定のフォルダには曲がないため、「既定のフォルダ（Muspice）を使う」はライブラリの置き換えの確認を出す（ADR-086）。ほかのフォルダは`setFolderResult`のフォルダを選んだことにする（`setFolderResult('/')`は、すべての曲を含むため、確かめずに音楽フォルダにする）。置き換えずに音楽フォルダの印だけを付け替えた状態（音楽フォルダの外にも曲があるライブラリ）は、`window.__MUSPICE_MOCK__.markMusicFolder(path)`で作る（整理・コピー・外の曲の印の確認用）。起動時に既定の音楽フォルダを用意できなかった状態（音楽フォルダがない）は、`window.__MUSPICE_MOCK__.clearMusicFolder()`で作る。新しく登録するフォルダで見つかったことにする曲の数は、`window.__MUSPICE_MOCK__.setMusicFolderFileCount(0)`で変える（0は空のフォルダ。既定はフォルダのインポートと同じ6曲）。取り込む曲は、設定（取り込む曲を音楽フォルダへコピーする。既定はオン）に従って、音楽フォルダへコピーしたことにする（曲の場所を、書式どおりの場所にする。ライブラリの外のフォルダ（`/Volumes/Backup/Album`など）を選ぶと、参照かコピーかを選ぶ画面が出る）。音楽フォルダのドライブの空き容量は`window.__MUSPICE_MOCK__.setMusicFolderFreeBytes(1024)`で変える（既定は200 GB）。見つからない音楽フォルダは、`markMusicFolder('/Volumes/External/Music')`（外れたドライブのライブラリフォルダ）で確かめられる。ライブラリが空の画面は、開発者ツールから`#lib/bindings`の`commands`で、すべての曲をライブラリから外して（`deleteTracksCommand`）から`library-changed`を送ると出る（音楽フォルダのライブラリフォルダは削除できない）
  - `window.__MUSPICE_MOCK__.setBackupFolder({ problem: 'notFound' })`で、自動のバックアップの追加の保存先に作れないことにする（`problem`は`BackupFolderProblem`の値。`null`で、作れるように戻す）。`path`で、選んだことにするフォルダを変える（`null`は、選ばなかった）
  - `window.__MUSPICE_MOCK__.setConfirmResult(false)`で、以降の確認ダイアログを「キャンセル」にする
  - `window.__MUSPICE_MOCK__.setFolderResult('/Volumes/NEW_SD')`で、以降のフォルダを選ぶダイアログ（Rust側が開く。フォルダのインポート・デバイスの登録・転送先の変更）で選んだことにするフォルダを変える。`null`にすると、選ばずに閉じたことにする。既定のパス（`/Users/demo/Music/Mock Import`）はライブラリフォルダの中のため、転送先デバイスの追加を確認するときはライブラリの外のパスにする
- 音は鳴らない（再生位置と曲の切り替わりだけが進む）。音の確認は、実アプリで行う
- 再生状態（音量・再生キューなど）は、起動時の復元を確認できるよう`sessionStorage`に保存する（再読み込みの後も残り、タブを閉じると消える。ほかの状態は、再読み込みで初期状態に戻る）
- 数万曲のライブラリでの動作は、URLに`?mockTracks=50000`を付けて開くと確認できる（例: `/library/songs?mockTracks=50000`。フィクスチャに加えて、指定した数のトラックを生成する。アプリ内の移動では状態が保たれ、再読み込みすると付けたURLで開き直すまで元の件数に戻る）
- デバイスへの転送は、デバイス上の曲を「コピー済みのトラックの集合」で再現する（配置の決定・リネーム・プレイリストのファイルは再現しない）
- 確認できないもの: Rust側の処理（SQLite・FTS5・ファイルI/O・タグ読み書き）、実ファイルの再生（再生エンジンのデコード・出力）、CSP・capabilityによる制約。これらは`cargo test`と`npm run tauri dev`で確認する

## クラウドのセッションでの開発

Claude Codeのクラウドセッション（Ubuntu 24.04・x86_64のVM）でも、フロントエンドと、Rustの大半を開発できる（ADR-175）。対応するOSはmacOSだけ（ADR-090）のため、実アプリでの確認は、手元のMacで行う。

準備（環境ごとに1回）:

- claude.ai/codeの環境の設定の「Setup script」に、`scripts/cloud-setup.sh`の中身を貼る。ネットワークは、既定（Limited。「Allow package managers」がオン）のままでよい
  - 入れるのは、システムのパッケージ（`ci.yml`と同じもの）、`.node-version`のNode.js、`rust-toolchain.toml`のRust。版はスクリプトに書かず、`main`のファイルを読む。`ci.yml`のパッケージを変えたら、このスクリプトも変える
  - 入れた結果は、環境のキャッシュに残る（約2日。終わるまでに5分ほどを超えると残らない）。スクリプトを変えたら、環境の設定にも貼り直す
- セッションの中では、`npm ci`を流してから始める。Node.js・Rustの版が違う時は、`bash scripts/cloud-setup.sh`を流し直す（リポジトリのファイルの版を入れる）
  - クラウドには、初めからNode.js 22（`/opt/node22/bin`）が入っていて、`PATH`で`/usr/local/bin`より先にある。スクリプトは、さらに先にある`/root/.local/bin`にリンクを置く。ログインシェル（`bash -l`）では、22が先に戻る

| 作業                                                      | クラウド         | 補足                                                                                            |
| --------------------------------------------------------- | ---------------- | ----------------------------------------------------------------------------------------------- |
| フロントエンドの実装・テスト                              | できる           | `npm run verify -- --frontend`                                                                  |
| Rustの実装・テスト                                        | できる           | macOSだけのテスト（形式の変換・ゴミ箱など）は走らない。最初のビルドは、セッションごとにやり直す |
| `bindings.ts`の再生成                                     | できる           | LinuxとmacOSで同じ内容になる（CIが両方で確かめる）                                              |
| `dev:mock`での画面の確認                                  | 一部             | VMのChrome（`/usr/bin/google-chrome`）をヘッドレスで使う。プレビューのペインはない              |
| macOSだけのコード（`cfg(target_os = "macos")`・`swift/`） | 書けるが試せない | コンパイルも含めて、CIのmacOSのジョブで確かめる                                                 |
| 実アプリの確認・`.app` / `.dmg`のビルド                   | できない         | 手元のMacで行う                                                                                 |

GitHubの操作:

- GraphQLを使えないため、`gh pr`・`gh issue`・`gh repo view`は403になる。`gh api repos/ban367/muspice/...`（REST）を使う
- GitHubのRESTにないものは、クラウドのセッションだけにある経路を使う（`gh api`で呼ぶ。GitHubそのものにはなく、手元では404になる。GraphQLの403のメッセージに、一覧が出る）。`repos/ban367/muspice/pulls/<番号>/ccr/`の下:
  - レビューのスレッドとresolveの状態: `GET review_threads`
  - スレッドのresolve・取り消し: `POST comments/<コメントのid>/resolve`・`.../unresolve`
  - 自動マージの設定・解除: `PUT auto_merge`・`DELETE auto_merge`
  - ドラフトとの切り替え: `POST ready_for_review`・`POST convert_to_draft`

`.claude/`の共有: リポジトリに入れるのは、`launch.json`と`skills/`だけ。`settings.json`・`settings.local.json`は、手元の許可の設定のため入れない（クラウドのセッションでは、リポジトリの`allow`のルールは使われない）。`fix-pull-request`のスキルは、GraphQLを使えない時、RESTのコメントからスレッドを組み立て、resolveの状態を上の経路から補う。

## CI方針

`.github/workflows/ci.yml` で以下を実行:

1. Frontend Check（type-check, lint, format:check, markdownlint, test）
2. Backend Check（ubuntu。fmt --check, clippy, test, `bindings.ts`が最新か）
3. Backend Check (macOS)（macOS。clippy, test, `bindings.ts`が最新か）: macOSだけのコード（`cfg(target_os = "macos")`。メディアキー・ゴミ箱・ドロップしたファイル・形式の変換・グローバルホットキーなど）とobjc2系の依存を確かめる。fmtはOSによらずすべてのファイルを見るため、Backend Checkだけで行う。バンドルは作らない。ランナーのXcode（26）にはMusicUnderstandingがないため、曲の解析のSwiftのコードは組み込まない（`music_understanding`の印のない側を確かめる。組み込まない側は、手元でも`MUSPICE_SKIP_MUSIC_ANALYSIS=1`を付けたclippy・testで確かめられる。ADR-104）
4. Backend Check (macOS, Xcode 27)（`xcode-27`のイメージ。macOS 27・Xcode 27のプレビュー。clippy, test, Swiftのコードが組み込まれたか, 曲の解析のテスト, `bindings.ts`が最新か）: 曲の解析のSwiftのコード（`swift/music_analysis.swift`）と、それを呼ぶRustのコード（`music_understanding`の印のある側）を確かめる。Xcodeは手元と同じ27.2を`DEVELOPER_DIR`で選ぶ（イメージの既定は27.1で、macOSのSDKは27.0）。build.rsは組み込めない時も警告だけを出してビルドを続けるため、テストの実行ファイルにSwiftの関数（`_muspice_music_analysis_analyze`など）があることを`nm`で確かめる（ないと失敗にする）。ランナーのmacOSは27のため、普段は動かさない実際の解析のテスト（`cargo test music_analysis -- --ignored`）も流す。イメージがプレビューのため、必須のチェックにはしない（ADR-106）。27.2がイメージから外れたら、`DEVELOPER_DIR`を直す
5. Build Test（PRとmainへのpush。ubuntuでTauri build）

ジョブ名（`name:`）は、mainのルールセット「Main Branch Protection」の必須チェックに登録する（`Frontend Check`・`Backend Check`・`Backend Check (macOS)`・`Build Test (ubuntu-latest)`。`Backend Check (macOS, Xcode 27)`は登録しない）。名前を変える時は、ルールセットも合わせて直す（直さないと、すべてのPRがマージできなくなる）。ルールセットの規則は、削除・force pushの禁止と必須チェックだけ（Copilot code reviewの規則は、2026-02-28を最後に動いていなかったため、2026-11-21に外した。Copilot向けの指示のファイル`.github/instructions/general.instructions.md`も、2026-12-24に消した。レビューはCodexが行い、規約は`AGENTS.md`に書く）。

走らせる時と、キャッシュ・時間の制限（ADR-125）:

- `ci.yml`は、PRとmainへのpushで走る。作業中のブランチへのpushでは走らない（PRを開くと、同じコミットに対してpushとPRの2回走っていたため）。PRを開く前のブランチ（ローカルで積んで、PRを後で作るものなど）は、`gh workflow run ci.yml --ref <ブランチ>`で手動で流せる（`workflow_dispatch`）
- 同じPRに新しいコミットを積むと、古い実行は取り消す（`concurrency`）。mainへのpushは、コミットごとに最後まで流す
- Rustのキャッシュ（`Swatinem/rust-cache`）は、mainでだけ保存する（`save-if`）。PRはmainのキャッシュを使い、保存しない。GitHub Actionsのキャッシュは、リポジトリ全体で10GBまでで、超えると古いものから消える。PRごとに保存していた時は、PR 1件で約4.5GB（Linuxのテスト用2.1GB・macOSが0.6GBずつ・ビルド用0.5GB）増え、mainのキャッシュが押し出されて、キャッシュなしのビルド（Backend Checkで10〜16分）が起きていた
- Build Testもmainへのpushで走らせ、ビルド用（releaseのプロファイル）のキャッシュをmainに作る（PRでしか走らせなかった時は、mainにキャッシュがなく、新しいPRでは毎回キャッシュなしでビルドしていた）
- どのジョブにも`timeout-minutes`を付ける（普段の数倍。Frontend Checkは15分、Rustのジョブは45分、Xcode 27のジョブは60分、`audit.yml`は15分、`node-version.yml`は10分）。付けないと、止まったジョブが既定の6時間まで走り続ける

対応するOSはmacOSだけ（ADR-090）で、配布の対象（`tauri.conf.json`の`bundle.targets`）は`app`・`dmg`、最小の版は13.3（`macOS.minimumSystemVersion`。画面のコードが前提にするSafari 16.4に合わせる。ViteやTailwind CSSの前提が変わったら、見直す）。CIのビルドテストはLinuxで行うため、`tauri.linux.conf.json`で、Linuxの配布物を`.deb`だけにしている（ビルドが通ることの確認。macOSの配布物のビルドは、リリース用のワークフロー（#303）で行う）。

Linuxでは、Tauriの依存に加えて、再生エンジンの出力（`cpal`のALSA）のために`libasound2-dev`を入れる（パッケージを変えたら、`scripts/cloud-setup.sh`も変える）。libopusのビルドにはcmakeが要る（GitHubのランナーには入っている。手元のmacOSでは`brew install cmake`）。

`.github/workflows/audit.yml` で依存関係の脆弱性を検査する（毎週・lockfile変更PR時。詳細は `non-functional.md`）。

`.github/workflows/node-version.yml` で、`.node-version`のNode.jsの版が、同じメジャーの最新の版より遅れていないかを毎週確かめ、遅れていればIssueを立てる（`scripts/check-node-version.mjs`。ADR-124）。

## 版とリリース

- アプリの名前は、`tauri.conf.json`の`productName`（`Muspice`）。macOSのアプリの名前（`Muspice.app`）・Dock・メニューバーの左端・通知の送り主に使われる。実行ファイルの名前はクレートの名前（`muspice`）のままで、アプリのデータ・ログの場所は`identifier`（`com.ban367.muspice`。開発の起動では`com.ban367.muspice.dev`。ADR-166）で決まるため、`productName`を変えても変わらない
- **アプリの版は`src-tauri/tauri.conf.json`の`version`だけに書く**（ADR-067）。Tauriはこの値を、バンドルの`Info.plist`（`CFBundleShortVersionString`・`CFBundleVersion`）、実行ファイルに埋め込む`Info.plist`、Windowsの実行ファイルの版の情報、`PackageInfo`（`app.package_info().version`）に使う。版を上げる時は、ここだけを書き換える
  - `src-tauri/Cargo.toml`と`package.json`には`version`を書かない。クレートの版は既定の0.0.0になる（`cargo`の表示も0.0.0）。`package.json`は`private`にして、npmへ公開できないようにしている
  - Rust側で版が要る時は、`env!("CARGO_PKG_VERSION")`（0.0.0）ではなく`app.package_info().version`を使う。フロントは`@tauri-apps/api/app`の`getVersion()`で読む（「Muspiceについて」のダイアログ。capabilityの`core:default`に含まれる`core:app:allow-version`で許可されている）。モックのブラウザでは、`tauri.ts`が`tauri.conf.json`の`version`を返す
- **当面はリリースしない**（2026-10-21の判断。デバッグを続けるため）。タグ・GitHubのリリース・リリース用のワークフローはなく、CIの`Build Test`はビルドできることを確かめるだけで、成果物を残さない
  - リリースの前に行う作業（リリース用のワークフロー・署名と公証・配布物の設定など）は、#303 にまとめてある
  - リリースするまで、`SECURITY.md`でサポートする版は最新の`main`だけ

## 実装時のドキュメント同期ルール

- データモデル・API仕様変更: `docs/design/detailed-design.md`
- 技術スタック・構成・規約変更: `docs/design/implementation.md`
- 全体構成・データフロー変更: `docs/design/architecture.md`
- 非機能要件（パフォーマンス・セキュリティ・可用性）に関わる変更: `docs/design/non-functional.md`
- 代替案・トレードオフ: `docs/design/decisions.md`
