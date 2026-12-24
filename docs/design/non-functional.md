# 非機能要件: パフォーマンス・セキュリティ・可用性

## パフォーマンス

| 項目             | 方針 / 目標                             | 実装上の根拠                                                                                                                                   |
| ---------------- | --------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| インポート処理   | 大量ファイル時もメモリ/失敗影響を抑える | 50件単位トランザクションコミット                                                                                                               |
| 検索応答性       | 入力体験の遅延を抑える                  | フロント300msデバウンス + FTS5（trigram）の索引での部分一致。3文字未満の語は走査する（ADR-003）                                                |
| 一覧取得         | 曲数にかかわらず全曲を扱う              | 件数の上限なし。全曲の一覧は1回で取得してキャッシュし、アルバム・アーティスト・ジャンルは一覧（曲数・代表の曲）と曲を分けて取得する（ADR-021） |
| 描画性能         | 長いリストでもUIを維持                  | 仮想スクロール（`VirtualList`）。曲・アルバム・アーティストの一覧、プレイリスト、再生キューは見えている行だけを描画する                        |
| 再取得頻度       | 無駄な通信/処理を削減                   | TanStack QueryでstaleTime/gcTimeを設定。評価・お気に入りの変更は全曲を取り直さず、キャッシュの該当曲を書き換える                               |
| デバイスへの転送 | 変わった曲だけをコピーする              | 管理ファイルの記録と比べて差分を計算。コピー中はDBロックを持たない                                                                             |

### 数万曲のライブラリでの実測（参考値）

5万曲（1アルバム12曲・約4,000アルバム）で確認した値。全曲の取得はRust側（releaseビルド・インメモリDB）、それ以外はIPCをモックしたブラウザ（Chromium。`?mockTracks=50000`）での値で、実アプリ（WKWebView）では未計測。

| 項目                                   | 値                                            |
| -------------------------------------- | --------------------------------------------- |
| 全曲の取得（SQL＋JSONへの変換）        | 約0.13秒・約36MB（10万曲では約0.3秒・約72MB） |
| 曲一覧のDOMの行数                      | 23行（表示範囲と前後の余分な行だけ）          |
| 並び替え（タイトル・アーティストなど） | 30〜45ms                                      |
| 評価の変更が一覧に反映されるまで       | 約20ms（コマンドは`set_rating`だけ）          |
| すべて選択 / Shift+Endでの範囲選択     | 約90ms / 約120〜160ms                         |
| 一覧の曲をすべてキューに入れて再生     | 約60ms                                        |
| アルバムの画面（約4,000枚）の表示      | 約0.17秒（全件を描画していた時は約2.8秒）     |

## セキュリティ

- データはローカル保存のみ（外部サーバー送信なし）
- ID・入力値はコマンド入口でバリデーション（`validation.rs`）
- WebViewの権限は最小限（ADR-005）
  - ファイルの読み書き・削除・フォルダ表示はすべてRust側のコマンドで行い、WebViewからは任意のパスを扱えない（パスはトラックIDからDBで解決する）
  - WebViewからファイル・フォルダのパスを受け取るコマンドはない。ファイル・フォルダを選ぶダイアログは、Rust側のコマンドが開き、選んだ後の処理まで行う（フォルダのインポート・ライブラリフォルダの読み込まないフォルダ・音楽フォルダ・デバイスの登録と転送先の変更・ファイルのインポート・M3U・XML・アルバムアートの画像・形式の変換の書き出し先。ADR-065）。WebViewへ渡すのは結果だけで、選ばずに閉じた場合は`null`
  - capability（`src-tauri/capabilities/default.json`）は、フロントエンドが使う機能だけを許可する。`core:default`は使わない（メニューの作成・アプリのメニューの差し替え（`core:menu`）、トレイのアイコンの作成（`core:tray`）、ウィンドウの操作などを含むため。XSSが起きた場合に、偽のメニュー・トレイアイコンを作れてしまう）
    - `core:app:allow-version`: Aboutダイアログの版（`getVersion`）
    - `core:event:allow-listen`・`core:event:allow-unlisten`: Rust側からのイベント（`events.xxx.listen()`）と、ウィンドウのフォーカス（`onFocusChanged`）を受け取る
    - `dialog:allow-message`: 確認のダイアログ（`confirmDestructive`）。dialogプラグインの `open` / `save` はWebViewに許可せず、ESLint（`no-restricted-imports`）でも使えないようにしている
    - アプリのコマンド（`commands.xxx()`）は、capabilityなしで呼べる。メニュー・トレイ・ウィンドウはRust側だけで作る。fs / opener / window-state / global-shortcut / notification プラグインはWebViewに公開しない（Rust側だけで使う）
  - 設定ウィンドウ（`settings`）は別のcapability（`settings.json`）で、`core:event:allow-listen`・`core:event:allow-unlisten`（設定の変更・フォーカス）、`core:window:allow-close`（キャンセルボタンでウィンドウを閉じる）、`dialog:allow-message`（音量の解析・タグの書き出しの確認）のみ
  - 曲の情報の編集画面（`track-editor`）は別のcapability（`track-editor.json`）で、`core:window:allow-close`（キャンセル・保存の後にウィンドウを閉じる）のみ。編集する曲はRust側が預かり、画像はRust側のダイアログで選ぶ（WebViewからパス・画像データを受け取らない）
  - 権限を変えた時は、実アプリ（デバッグビルド。capabilityは開発サーバーから読む画面にも効く）で、使う機能が許可され、外した機能が`not allowed`になることを確かめる（引数を渡さずに呼ぶと、許可されていれば引数のエラー、されていなければ`not allowed`が返り、ダイアログなどを開かずに見分けられる）
  - assetプロトコルは無効にしている。WebViewは音声ファイルを読まず、再生はRust側の再生エンジンが行う（ADR-027）。CSPでも、音声・動画の読み込み先を許可していない（`media-src 'none'`）
- デバイスへの転送（ADR-020）
  - 転送先のフォルダは、登録と転送先の変更でRust側のダイアログから選ぶ（ADR-065）。同期などの操作はデバイスのIDで行う
  - デバイス上で削除・上書きするのは、管理ファイルに記録のあるファイルだけ。例外は、曲を消して空になったフォルダに残る、OSの表示用のファイル（`.DS_Store`・`Thumbs.db`・`desktop.ini`。フォルダと一緒に消す）と、異常終了で残った変換の途中のファイル（`.<UUID>.converting.m4a`。ADR-149）。管理ファイルは外部メディア上にあり書き換えられている可能性があるため、記録されたパスがデバイスのフォルダの外を指さないことを、読み込み時（`..`・絶対パスなどの拒否）と実行時（親フォルダのシンボリックリンクを解決して確認）に検証する
  - デバイス上のシンボリックリンクも書き換えられている可能性があるため、書き込みでリンクをたどってフォルダの外を書き換えない
    - フォルダを作る前に、すでにある所までのリンクを解決してフォルダの中かを確かめる（途中のリンクの先にフォルダを作らない）
    - 一時ファイル（曲・プレイリストの`<転送先>.part`と、管理ファイルの`.muspice/manifest.json.tmp`）は、同じ名前のものを消してから`create_new`で作る（`File::create`はリンクをたどってリンク先を書き換えるため使わない）。消せないもの（フォルダなど）がある場合は、その書き込みを失敗にする
    - 置き換え（`rename`）と削除（`remove_file`）は、対象がリンクならリンク自体を置き換える・消す
    - 管理ファイルのフォルダ（`.muspice`）を解決した先がデバイスのフォルダの外なら、管理ファイルを書かずにエラーにする（登録・同期は失敗する）
    - 確かめてから書き込むまでの間に、別のプログラムがデバイス上のフォルダをリンクに差し替える場合（同期の最中の書き換え）は防がない
  - 読み込みでも、リンクの先・大きなファイルを読まない（ADR-149）
    - 管理ファイルは、通常のファイルで64MBまでのものだけを読む（接続の判定は、登録したデバイスのフォルダを、操作なしで数秒おきに読む）。リンクをたどらず、待たずに開いてから（`O_NOFOLLOW`・`O_NONBLOCK`）、開いたファイルそのものの種類を確かめる（名前付きパイプを開いて、一覧の取得を止めない）
    - 曲に添える歌詞ファイル・フォルダの画像は、シンボリックリンクなら添えない（ライブラリのフォルダに置かれたリンクの先の中身を、外部メディアへ書き出さない）。歌詞ファイルは1MBまで、画像は10MBまで
  - 取り出し（`eject_sync_device`）は、取り出す直前に、転送先のフォルダの管理ファイルがそのデバイスのものかを確かめる（同じ名前の別のドライブを取り出さない）
  - ライブラリフォルダと重なるフォルダは転送先にできない。重なりは、シンボリックリンクを解決したパスと、解決する前のパスの両方で比べる（再スキャンはリンクをたどるため）。見つからないライブラリフォルダは、解決する前のパスで比べる
  - 逆向きも断る: 転送先デバイスのフォルダと重なる場所は、参照して取り込めず（音楽フォルダへコピーする取り込みはできる）、音楽フォルダにも、見つからない曲の結び付け先にもできない。前から重なっているライブラリでは、ファイルがデバイスのフォルダの中にあるライブラリの曲がある間、そのデバイスへ同期しない（同期が、ライブラリの曲のファイルを消したり動かしたりしないように。ADR-140）
- CSPを明示（`tauri.conf.json`）
  - 使わないものは `'none'` にする（ADR-065）
    - 音声・動画（`media-src`）・プラグイン（`object-src`）: 書かないと `default-src 'self'` を引き継ぐ
    - `<base>`（`base-uri`）・フォームの送信先（`form-action`）: `default-src` を引き継がず、書かないとどこでも許す。アプリのフォームは、送信を `preventDefault` で止めてコマンドを呼ぶ（送信先へ移動しない）
  - 画像は`img-src`で`data:`と`albumart`プロトコルのみ許可する。`albumart`はDBに登録済みのトラックのアート（埋め込みの画像と、同じフォルダの決まった名前の画像）だけを配信し、任意のファイルは読めない
  - 本番は `script-src 'self'`（SvelteKitの起動用インラインscriptはTauriがビルド時にハッシュを付与）
  - `style-src`は`'unsafe-inline'`を許す。Bits UIの浮く部品（メニュー・パネル）は、表示する位置を`style`の属性で渡し、Svelteはそれを`setAttribute('style', …)`で設定するため（`'unsafe-inline'`がないと、位置が付かずに出る）。値は表示するたびに変わるため、`'unsafe-hashes'`では許可できない。アプリの`.svelte`には静的な`style="…"`はなく、動的な`style="width: {…}%"`はSvelteが`style.cssText`で設定するため、CSPに掛からない
  - Vite開発サーバー（HMR）向けの許可は `devCsp` に分離
  - デバッグビルドが開発サーバー（`devUrl`）から画面を読む時は、CSPが付かない（TauriはCSPを、自分が配信するHTMLにだけ付ける）。CSPの確認は、フロントを埋め込んだビルド（`npx tauri build --debug --bundles app`など）で行う
- `freezePrototype` を有効化
- `window.confirm` / `window.prompt` は使わず、`#lib/utils/dialog` の `confirmDestructive` / `promptText` を `await` する（ESLintで禁止。前者はdialogプラグインにより非同期化され、後者はmacOSのWebViewで動作しない）
- 外部リンクはWebViewから開けないため、プロジェクトのページは固定URLを開く `open_project_page` コマンドで開く（任意のURLを開くコマンドは公開しない）

### 依存関係の脆弱性監視

- `.github/workflows/audit.yml` が毎週と、lockfile・`audit.yml` を変更するPRで `npm audit`（moderate以上で失敗）と `cargo-audit`（脆弱性と、unmaintained・unsound・yankedの警告で失敗。`--deny warnings`。ADR-124）を実行する。下の表の受容済みのアドバイザリは、Rustは`audit.yml` の `--ignore`、npmは`scripts/npm-audit.mjs`の`ACCEPTED_ADVISORIES`に書いて除く（`npm audit`には指定して除く仕組みがないため、`npm audit --json`の結果をスクリプトで判定する。表を変えたら、どちらも合わせる。受容済みでもう出ていないものは、スクリプトが知らせる）。スクリプトは、結果が`npm audit`の報告の形（`auditReportVersion`が2で、`vulnerabilities`がある）でなければ失敗にする（形の違う出力を、脆弱性なしとして通さない）
- 定期実行・手動の実行で監査が失敗したら、`scripts/report-audit-failure.mjs`がIssueを立てる（ban367をアサインし、`dependencies`のラベルを付ける。開いているIssueがあれば、実行ごとにコメントを足す。直ったら人が閉じる）。失敗が続くと、新しく公開されたアドバイザリが埋もれるため（2026-12-07から、気づかれないまま失敗していた。#535）。PRでの失敗は、PRのチェックで分かるため、Issueにしない
- Dependabotはminor/patchをエコシステムごとに1つのPRへまとめる（メジャー更新は個別PR）。GitHub Actionsだけは、メジャー更新も含めてすべてを1つのPRへまとめる（`dependabot.yml`の`github-actions`のグループに`update-types`を書かない。Actionsのメジャー更新は、使い方が変わらないことが多いため）。毎週月曜 09:00（Asia/Tokyo）に実行し、PRにはban367をアサインして `dependencies` とエコシステムのラベル（`npm`・`rust`・`ci`）を付ける。Rustのツールチェーン（`rust-toolchain.toml`）も、同じ曜日・時刻に上げる（ラベルは `rust`。ADR-060）
- cargoのminor/patchのうち、Tauriとその土台（`tauri`・`tauri-*`・`wry`・`tao`・`muda`・`tray-icon`）は、別のグループ（別のPR）にする。Tauriの更新で非推奨になったAPIがclippyで落ちると、同じPRのほかの更新（yankedの版の解消を含む）も止まるため（#535）
- Dependabotは、公開から7日たった版だけを上げる（`dependabot.yml`の`cooldown`。公開の直後に乗っ取りが見つかる版を取り込まない。セキュリティの更新には掛からない）。コミットとPRの題名は、規約の形（`build(deps): …`）にする（`commit-message`）
  - 手で上げる時も、同じ待ち時間を守る。npmは`npm update --save --package-lock-only --before=<7日前の日付>`（間接の依存にも掛かる）。cargoは日付で絞れないため、上げる版と、新しく入る間接のクレートの公開日を確かめる（範囲の中の更新は、Dependabotに任せる）
- ワークフローが立てるIssue（Node.jsの版・監査の失敗）は、開いているIssueを題名で探す時に、作者がGitHub Actionsのものだけを対象にする（`scripts/github-issues.mjs`の`isWorkflowIssue`。公開のリポジトリでは誰でも同じ題名のIssueを立てられるため、他人のIssueを書き換えたり、追跡済みとみなしたりしない）
- ワークフローの`actions/checkout`は、`persist-credentials: false`にする（チェックアウトの後にgitで通信しないため、トークンを残さない）
- cargoは、間接の依存（`Cargo.lock`にだけあるクレート）も上げる（`dependabot.yml`の`allow`に`dependency-type: all`。既定は`Cargo.toml`に書いた直接の依存だけで、yankedの版や古い版が`Cargo.lock`に残り続けた。ADR-124）。yankedの版はアドバイザリのIDがなく`--ignore`で除けないため、`cargo-audit`で落ちたら`Cargo.lock`を上げて直す。npmは、Dependabotが間接の依存に対応していないため、直接の依存だけを上げる（間接の依存の脆弱性は、`npm audit`と`overrides`で扱う）
- Node.jsの版（`.node-version`）はDependabotの対象外のため、`.github/workflows/node-version.yml`が毎週、同じメジャーの最新の版と比べ、遅れていればIssueを立てる（ban367をアサインし、`dependencies`のラベルを付ける。同じメジャーのIssueが開いていれば、題名と本文を新しい版に書き換える。新しいメジャーのLTSは知らせるだけ。ADR-124）
- 不具合のある版は、`.github/dependabot.yml` の `ignore` でその版だけを飛ばす（理由と、外す条件を添えて書く。今は、飛ばしている版はない。lofty 0.25.5 は、MP4のタグがちょうど8バイト縮むと書き込みでpanicするため飛ばしていたが、修正の入った 0.26 に上げて外した。[lofty-rs#758](https://github.com/Serial-ATA/lofty-rs/issues/758)）
- 周辺のツールが対応するまで見送るメジャー更新は、`.github/dependabot.yml` の `ignore` に理由と外す条件を添えて書く（現在は TypeScript 7。svelte-check・typescript-eslint・@sveltejs/kit が対応したら外す）
- 依存の依存の脆弱性で、直した版があるのに上流が上げていないものは、`package.json` の `overrides` で直した版にする（現在は markdownlint-cli の `katex`・`re2js` と、eslint・typescript-eslint・markdownlint-cli が使う `minimatch`。上流が直した版を使うようになったら外す。ADR-060）。`minimatch` は直した版が11系だけのためメジャーが上がるが、どの利用側も `new Minimatch(...).match()` と `minimatch()` だけを使い、11系で消えたAPIには触れない（eslint・markdownlintの対象ファイルと結果が変わらないことを確かめた）
- 上流の対応待ちで受容しているアドバイザリ（解消条件を満たしたら再確認する。追跡は #113）

| 対象                    | アドバイザリ                      | 経路                                                                         | 受容理由・解消条件                                                                                                                                                                                                                                           |
| ----------------------- | --------------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Rust `glib 0.18`        | RUSTSEC-2024-0429（unsound）      | Tauri → muda → gtk（Linux）                                                  | TauriのGTK4移行待ち                                                                                                                                                                                                                                          |
| Rust `proc-macro-error` | RUSTSEC-2024-0370（unmaintained） | glib-macros（同上）                                                          | 同上                                                                                                                                                                                                                                                         |
| Rust `paste`            | RUSTSEC-2024-0436（unmaintained） | lofty / specta のproc-macro                                                  | 上流の置き換え待ち                                                                                                                                                                                                                                           |
| Rust `zvariant`         | RUSTSEC-2026-0370（unmaintained） | Tauriのnotification・openerプラグイン → zbus 5（Linux）                      | プラグインのzbus 6移行待ち                                                                                                                                                                                                                                   |
| Rust `zbus_names`       | RUSTSEC-2026-0371（unmaintained） | 同上                                                                         | 同上                                                                                                                                                                                                                                                         |
| Rust `zvariant_derive`  | RUSTSEC-2026-0372（unmaintained） | 同上                                                                         | 同上                                                                                                                                                                                                                                                         |
| Rust `chrono`           | RUSTSEC-2026-0543（unmaintained） | tauri-utils → serde_withの任意の依存（有効にしておらず、コンパイルされない） | 使っていない（jiffへ置き換えた。ADR-131）。serde_withの`chrono_0_4?/alloc`（weak dependency feature）のため`Cargo.lock`にだけ載る（[rust-lang/cargo#10801](https://github.com/rust-lang/cargo/issues/10801)）。cargoが直すか、serde_withが依存を外したら外す |
| npm `deepmerge`         | GHSA-gcqx-w48m-w2h4（low）        | @sveltejs/vite-plugin-svelte（開発時だけで、アプリには入らない）             | 直した版がない。lowのため`npm audit`は失敗せず、`--ignore`の対象でもない                                                                                                                                                                                     |

### 依存ライブラリのライセンス

- アプリ（MIT）に組み込む依存ライブラリの著作権表示とライセンスの文を、アプリに入れて配る（ADR-091）。一覧は、フロントのビルド（`npm run build`）の時に作って、成果物の`third-party-licenses.json`に置き、「Muspice について」の「オープンソースのライセンス」で表示する
  - Rust: `cargo metadata`で、配布するOS・CPU向けに解決した依存クレート（ビルド用の依存・手続きマクロを含む）
  - npm: クライアントのバンドルに入ったモジュールのパッケージと、CSSに入る`tailwindcss`
  - パッケージに入っているライセンスの文（`LICENSE*`・`COPYING*`・`NOTICE*`・`ATTRIBUTION*`など）を載せる。`ATTRIBUTION`は、元になった実装の著作権表示（wavicleは、WavPackの参照実装のBSD-3-Clauseの表示を置いている。ADR-174）。入っていないパッケージは、表記から選んだライセンスの標準の文（`scripts/spdx/`）に、作者の名前を入れて補う。入手先（リポジトリ）も載せる（MPL-2.0のソースの入手先を兼ねる）
- **受け入れるライセンスは、`scripts/third-party-licenses.mjs`の`ACCEPTED_LICENSES`に並べる**（MIT・Apache-2.0・BSD・ISC・Zlib・Unicode・MPL-2.0・CC0-1.0など）。「A OR B」は、受け入れるものを1つ選べればよい。一覧にないライセンス（GPLなど）の依存、ライセンスを宣言していない依存が入ると、ビルドが失敗する（新しい依存を足す時・Dependabotの更新で気付く）。宣言がなく、ライセンスの文で確かめたものは、`UNDECLARED_LICENSES`に書く
- Tauriのビルド（`TAURI_ENV_PLATFORM`がある）とCI（`CI`がある）では、`cargo`を呼べないとビルドを失敗にする。手元でフロントだけをビルドした時は、警告して、Rustの分がない一覧にする（画面に、その旨が出る）
- 開発サーバー（`npm run dev`・`dev:mock`・`tauri dev`）には一覧がなく、画面は「ビルドしたアプリに入ります」と出す

## 可用性・運用

- 対応するOSはmacOSだけ（ADR-090）。Linuxは、CIでチェックと配布物（`.deb`）のビルドを通すが、動作は保証しない。Windowsには対応しない
- 多重起動は、OSに任せる。macOSは、アプリを1つしか起動せず、「このアプリで開く」で開かれたファイルは、動いているアプリへ届く（`RunEvent::Opened`）。同じアプリを意図して2つ起動した場合（`open -n`など）は、同じDB・設定を2つのプロセスが開くため、対応しない（Linuxでは、ファイルの関連付けから開くたびに新しいプロセスが起動する。対応の対象外。ADR-090）
- ローカルアプリ前提のため、外部サービス障害の影響を受けない
- DBの初期化の時に、表・索引を最終の形で作る（すでにあれば何もしない）。リリースの前は、移行を持たない（表の作りの版が違うDBは開かない。ADR-129）
- 主要更新処理はトランザクション化し、不整合を抑制
- ログは `tauri-plugin-log` が標準出力とOS標準のログフォルダに出力する（ファイル名は `muspice.log`、レベルはInfo以上、時刻はローカル時刻）
  - macOS: `~/Library/Logs/com.ban367.muspice`、Windows: `%LOCALAPPDATA%\com.ban367.muspice\logs`、Linux: `~/.local/share/com.ban367.muspice/logs`
  - 5MiBを超えたら日時付きの名前に変えて新しいファイルに切り替え、古いファイルは4つまで残す（最大で約25MiB）
  - Rustのpanicは、panicフック（`diagnostics::install_panic_hook`）がログにも書く（スレッドの名前・場所・メッセージ。標準エラーへの出力は、そのまま）。裏のスレッドのpanicは、そのスレッドが止まるだけでアプリは動き続けるため、ログがないと気付けない（ADR-089）
  - 画面（WebView）で起きたエラーも、ログに残す（出どころは`frontend`）。`handleError`に渡ったエラー・受け止められなかったエラー（`error`・`unhandledrejection`）・描画の例外を、コマンド`log_frontend_message`で受け取る。文は1行にして4000文字で切り、1分に30件を超えた分は書かない（書かなかった数を、次の1分の最初に1行で残す）。ログのプラグインのJSのAPIは、WebViewに公開しない（ADR-005）
  - 利用者は、「ヘルプ」メニューの「ログのフォルダを開く」で、ログのフォルダを開ける（不具合の報告に添える）
  - 再生エンジンのデコーダー（symphonia）のログは、エラーだけを残す（曲を開くたびに形式の情報などを出すため）。出力が開き直された・デコードが間に合わず音が途切れたことは、再生エンジンがログに残す
  - アプリデータ配下（以前の出力先）ではなくOS標準の場所にしているのは、macOSのコンソールアプリで参照でき、WindowsではRoamingプロファイルに含まれないため

## 品質維持の運用

- PR前に `npm run check`, `npm run lint`, `cargo clippy`, `cargo test` を通す
- CI失敗時は再現条件と環境依存差（特にLinux依存パッケージ）を確認する
- 実装と設計に乖離が見つかった場合はドキュメントを即時更新する
