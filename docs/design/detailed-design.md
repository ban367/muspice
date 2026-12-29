# 詳細設計: データモデル・API仕様・エラーハンドリング

## データモデル

### 主要型（TypeScript / Rust対応）

```typescript
export interface Track {
  id: string;
  filePath: string;
  fileName: string;
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null; // タグにない曲はnull（一覧では、ない場合にartistでまとめる）
  genre: string | null;
  year: number | null;
  trackNumber: number | null;
  discNumber: number | null;
  duration: number | null;
  fileSize: number;
  format: string;
  bitrate: number | null;
  sampleRate: number | null;
  isFavorite: boolean;
  rating: number; // 評価（半分の星の単位。0は評価なし、7は星3.5、10は星5つ。ADR-082）
  playCount: number; // 曲の半分か4分を聴いた回数
  skipCount: number; // 再生回数に数える前に、別の曲へ移った回数
  lastPlayedAt: string | null; // 最後に再生回数に数えた日時
  createdAt: string;
  updatedAt: string;
  replayGain: ReplayGain;
  sortTags: SortTags;
  isMissing: boolean; // ファイルが見つからない曲（再スキャンで見つからなくなり、利用者が外すまで残す）
  details: TrackDetails; // 一覧の列・検索に使う、後から持つようにした項目（ADR-115）
  cue: TrackCue | null; // CUEシートの曲の、音声ファイルと区切り（ほかの曲はnull。ADR-123）
}

// CUEシートの曲（`filePath`は`{CUEシートのパス}#{2桁の曲番号}`の仮想のパス。ADR-123）
export interface TrackCue {
  source: string; // 音声ファイルのパス（アルバム全体の1つのファイル）
  start: number; // 曲の始め（1/75秒の単位。CUEシートの`INDEX 01`）
  end: number | null; // 曲の終わり（次の曲の始め。最後の曲はnullでファイルの終わりまで）
}

// 作曲者・BPM・ビット深度など（ADR-115）。タグ・ファイルの項目は取り込み・再スキャン・編集の保存で記録し、
// 解析の項目は曲の解析（`track_analysis`。ADR-104）から読む（解析の後に長さが変わった曲は、なし）
export interface TrackDetails {
  composer: string | null;
  grouping: string | null;
  comment: string | null;
  bpm: number | null; // タグのBPM（整数）
  bitDepth: number | null; // ビット深度（ファイルが持つ場合だけ）
  channels: number | null;
  analyzedBpm: number | null; // 解析のテンポ
  analyzedKey: number | null; // 解析のキー（主音の0〜11。短調は12を足す）
}

// 並び順に使う値（ソート用のタグ。読み仮名など）。値のない項目はnullで、表示用の値で並べる
export interface SortTags {
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
}

// 音量の正規化に使うゲイン（タグにない項目はnull）
export interface ReplayGain {
  trackGain: number | null; // dB
  trackPeak: number | null; // 1.0 = フルスケール
  albumGain: number | null;
  albumPeak: number | null;
}

// 曲のタグ（編集画面で扱う項目）。トラック・ディスクの総数（trackTotal・discTotal）・歌詞（lyrics）と、
// 発売日（releaseDate）・「詳細」の項目（lyricist以下。ADR-185）は、ファイルのタグだけにあり、そのほかは
// DBの`tracks`にも保存する（ADR-115）。
// タグにない項目は、Rustからはnull（`None`）で届く。Rustへ送る時は、省いてもnullでもよい（`bindings.ts`の`T?: … | null`）
export interface Metadata {
  title?: string | null;
  artist?: string | null;
  album?: string | null;
  genre?: string | null;
  year?: number | null;
  releaseDate?: string | null; // 発売日（1999・1999-05・1999-05-03。yearと同じタグの項目。ADR-185）
  trackNumber?: number | null;
  discNumber?: number | null;
  albumArtist?: string | null;
  composer?: string | null;
  trackTotal?: number | null; // アルバムのトラックの総数
  discTotal?: number | null; // アルバムのディスクの総数
  grouping?: string | null;
  bpm?: number | null;
  compilation?: boolean | null;
  comment?: string | null;
  lyrics?: string | null; // 時刻のないテキスト
  titleSort?: string | null; // 並び順に使う値（読み仮名など）
  artistSort?: string | null;
  albumSort?: string | null;
  albumArtistSort?: string | null;
  lyricist?: string | null; // 作詞者（指揮者・リミキサー・レーベルも、`;`で区切ると複数の値）
  conductor?: string | null; // 指揮者
  remixer?: string | null; // リミキサー
  label?: string | null; // レーベル
  originalDate?: string | null; // オリジナルの発売日（形はreleaseDateと同じ）
  copyright?: string | null; // 著作権
  work?: string | null; // 作品名
  movement?: string | null; // 楽章名
}

export interface Playlist {
  id: string;
  name: string;
  description: string | null;
  tracks: PlaylistTrack[]; // 入っている曲（プレイリストの中の並び順）
  folderId: string | null; // 入っているフォルダ（nullは、フォルダの外）
  position: number; // 手動の並び順での位置（同じフォルダの中で、小さい方が先）
  createdAt: string;
  updatedAt: string;
}

// オートプレイリスト（条件で曲を集めるプレイリスト。プレイリストとは別の枠組み。ADR-127）
export interface SmartPlaylist {
  id: string;
  name: string;
  description: string | null;
  rules: SmartRules; // 条件（読めない条件は、どの曲にも合わない条件）
  position: number; // 手動の並び順での位置（小さい方が先。フォルダはない）
  createdAt: string;
  updatedAt: string;
}
```

### インポート/削除結果型

- `ImportResult`: `importedCount`, `skippedCount`, `relinkedCount`（見つからない曲を、移動・改名された先のファイルに結び付けた数）, `errorCount`, `errors[]`, `copiedCount`（音楽フォルダへコピーして取り込んだ数。`importedCount`・`relinkedCount`の内数）, `notCopied[]`（音楽フォルダへコピーしなかった曲。取り込んでいない）, `removedSkippedCount`（フォルダの中にあったが、ライブラリから削除した曲のため、取り込まなかった数。ADR-141）, `cancelled`（利用者が途中で中止したか。それまでに取り込んだ曲は残る。ADR-142）
- `RemovedTrack`: `id`（記録のID）, `filePath`, `title`・`artist`・`album`（削除した時の値の写し。一覧に出す）, `removedAt`
- `RestoreRemovedResult`: `restoredCount`（ライブラリへ戻した数）, `missingCount`（ファイルが見つからなかった数。記録は外す）, `errorCount`, `errors[]`
- `NotCopied`: `source`（元のファイルのパス）, `target`（コピー先。音楽フォルダからの場所）, `reason`（`targetExists`: コピー先に同じ名前のファイルがある | `targetRegistered`: コピー先の場所を、ライブラリの見つからない曲が使っている（ファイルはない。その曲が見つかった時に重なるため、コピー先にしない） | `sameTarget`: 取り込む曲の中に同じコピー先になる曲がある）
- `ImportOutcome`: `{ kind: 'imported', result: ImportResult }` | `{ kind: 'chooseFolderMode', pending: PendingFolderImport }`（フォルダを参照するかコピーするかを選ぶ。選ぶまで取り込まない） | `{ kind: 'musicFolderMissing', path }`（音楽フォルダが見つからないため、取り込まなかった） | `{ kind: 'notEnoughSpace', requiredBytes, freeBytes }`（音楽フォルダのドライブの空き容量が足りないため、取り込まなかった）
- `PendingFolderImport`: `folders[]`（取り込むフォルダ）, `trackCount`・`totalBytes`（取り込む曲の数と大きさ。一緒にドロップしたファイルを含む）, `copyCount`・`copyBytes`（そのうちコピーする曲。ライブラリにある曲はコピーしない）, `musicFolder`, `musicFolderExists`, `freeBytes`（音楽フォルダのドライブの空き容量。取得できなければ`null`）, `referenceBlockedBy`（参照では取り込めない場合の、重なる転送先デバイスの名前。取り込めるなら`null`。コピーはできる。ADR-140）
- `FolderImportMode`: `reference`（今の場所のまま参照する。フォルダをライブラリフォルダとして記録する） | `copy`（音楽フォルダへコピーする。フォルダは記録しない）
- `DeleteResult`: `successCount`, `failedCount`, `failedTracks[]`
- `DuplicateAction`: `Skip | Replace`

### ライブラリフォルダ型

- `LibraryFolder`: `id`, `path`, `trackCount`, `exists`（フォルダが今も見つかるか）, `addedAt`, `lastScannedAt`, `exclusions[]`（読み込まないフォルダ。パス順）, `isMusicFolder`（音楽フォルダか）, `isNetwork`（ネットワーク上のボリューム（SMB・AFP・NFS・WebDAVなど）にあるか。macOSで`/sbin/mount`の出力から調べる。ほかのOSでは`false`。ADR-120）
- `FolderExclusion`: `id`, `path`（ライブラリフォルダからの相対パス）, `trackCount`（中にあるライブラリの曲の数。除外する前に登録した曲）
- `LibraryFolderList`: `folders[]`, `unregisteredTrackCount`（どのフォルダにも属さない曲数）, `missingTrackCount`（見つからない曲の数）, `outsideMusicFolderTrackCount`（音楽フォルダの外にある曲の数。音楽フォルダが未設定なら`null`。ADR-084）
- `MusicFolderInfo`: `folder`（音楽フォルダ。`{ id, path, exists }`。起動時に用意するため、いつもある。既定の音楽フォルダを用意できなかった場合だけ`null`。ADR-139）, `defaultFolder`（既定の音楽フォルダ。OSの音楽フォルダの中の`Muspice`で、まだないこともある。OSの音楽フォルダが見つからなければ`null`。ADR-083）
- `MusicFolderSource`: `default`（既定の音楽フォルダ。なければ作る。設定の「ライブラリ」） | `pick`（ダイアログで選ぶ。ライブラリが空の画面の「フォルダを変更...」） | `picked`（`pick_music_folder`で選んで預けたフォルダ。設定の「適用」）
- `MusicFolderChange`: `{ kind: 'set', path, imported: ImportResult | null, replaced: LibraryReplaced | null }`（音楽フォルダにした。`imported`は中の曲を読み込んだ結果で、登録済みのライブラリフォルダに印を付けただけなら`null`。`replaced`は確かめた置き換えの結果で、確かめずに音楽フォルダにした場合は`null`） | `{ kind: 'confirmReplace', path, removedTrackCount, keptTrackCount, playlistCount }`（外す曲があるため、置き換える前に確かめる。フォルダはRust側が預かる。ADR-086）
- `LibraryReplaced`: `removedTrackCount`（ライブラリから外した曲の数）, `removedPlaylistCount`（消した通常のプレイリストの数）, `backupPath`（置き換える前に書き出したバックアップ。書き出さなければ`null`）
- `FolderRelocation`: `{ kind: 'ready', path, trackCount, foundCount }`（付け替えられる。`foundCount`は、新しい場所でファイルが見つかった曲の数） | `{ kind: 'overlapsCurrent', path }`（今の場所と重なる） | `{ kind: 'overlapsLibraryFolder', path, libraryFolderPath }`（ほかのライブラリフォルダと重なる） | `{ kind: 'overlapsDevice', path, deviceName }`（転送先デバイスのフォルダと重なる） | `{ kind: 'conflicts', path, conflictCount }`（付け替えると、ほかの曲と同じパスになる曲がある）
- `RelocationResult`: `path`（新しい場所）, `relocatedCount`（パスを付け替えた曲数）, `rescan`（付け替えた後の再スキャンの結果。新しい場所が見つからず、再スキャンしなかった場合は`null`）
- `RescanResult`: `addedCount`, `updatedCount`, `relinkedCount`（移動・改名されたファイルに結び付けた曲数）, `missingCount`（見つからない曲にした曲数）, `restoredCount`（ファイルが同じ場所に戻り、見つかる曲に戻した曲数）, `errorCount`, `errors[]`, `missingSkipped`（音楽ファイルが1件も見つからず、見つからない曲にしなかった）, `cancelled`（利用者が途中で中止したか。ADR-142）

### 転送先デバイス型

- `SyncDevice`: `id`, `name`, `path`（転送先のフォルダ）, `syncAll`（全曲を同期するか。全曲か、選んだプレイリストかのどちらか一方。ADR-135）, `playlistIds`（同期するプレイリスト。`syncAll`の間は使わないが、選んだプレイリストで同期する設定に戻した時のために残す）, `smartPlaylistIds`（同期するオートプレイリスト。ADR-127）, `removeUnselected`（対象から外れた曲をデバイスから削除するか）, `pathTemplate`（デバイス上の配置の書式。下の「デバイス上の配置」）, `copyExtras`（歌詞ファイル・フォルダの画像もコピーするか。下の「曲に添えるファイル」）, `transcode`（転送する時の変換。`{ mode: 'off' | 'lossless' | 'aboveBitrate', bitrateKbps }`。下の「転送する時の変換」）, `playlistFormat`（書き出すプレイリストの形式。`'m3u8' | 'm3u'`。ADR-138）, `ejectable`（取り出せるか。macOSで、転送先のフォルダが`/Volumes`の下のドライブにあり、接続されている）, `connected`（転送先のフォルダに、このデバイスの管理ファイルがあるか）, `freeBytes` / `totalBytes`（接続されていなければnull）, `createdAt`, `lastSyncedAt`
- `SyncDeviceConfig`: `name`, `syncAll`, `playlistIds`, `smartPlaylistIds`, `removeUnselected`, `pathTemplate`, `copyExtras`, `transcode`, `playlistFormat`
- `DeviceSyncPlan`: `copyCount` / `copyBytes`, `deleteCount` / `deleteBytes`, `renameCount`, `unchangedCount`, `playlistCount`, `transcodeCount`（コピーする曲のうち、AACに変換する曲数。変換する曲の`copyBytes`は見積もり）, `missingSourceCount`（元のファイルが見つからない曲数）, `extraCopyCount` / `extraCopyBytes` / `extraDeleteCount`（曲に添えるファイルのコピー・削除）, `freeBytes`, `requiredBytes`（要る空き容量。同期の途中でいちばん多く使う時の、今より増える分。曲に添えるファイルを含む）, `hasEnoughSpace`, `copyPaths` / `deletePaths` / `renames`（`{ from, to }`）（コピー・削除・名前を変える曲のデバイス上の場所。確認の画面の「曲の一覧を見る」で出す。それぞれ先頭の1000件（`PLAN_ITEMS_LIMIT`）まで）
- `DeviceSyncResult`: `copiedCount`, `deletedCount`, `renamedCount`, `extraCopiedCount` / `extraDeletedCount`（曲に添えるファイル）, `playlistCount`, `errorCount`, `errors[]`, `cancelled`
- `DeviceTagScan`: `differences[]`（`DeviceTagDifference`。ライブラリのアルバムの曲順）, `unreadableCount`（タグを読めず、比べられなかった曲数）, `cancelled`（途中で中止された。`differences`は、それまでに見つけた分）
- `DeviceTagDifference`: `trackId`, `title` / `artist` / `album`（ライブラリの値）, `devicePath`（デバイス上の場所）, `fields[]`（値の違う項目。`{ field, library, device }`。値がなければnull）, `rating`（評価の違い。`{ library, device }`。同じならnull）, `libraryChanged`（ライブラリの側のファイルも、コピーした後に変わっているか）, `lostBySync`（反映しない時、この同期で、デバイス側の変更がなくなるか）
- `DeviceTagImportResult`: `importedCount`, `ratingCount`（そのうち、評価を反映した曲数）, `failedCount`, `errors[]`, `undoId`（ADR-178）, `organized`（ADR-071）, `cancelled`

## データベース仕様（SQLite）

### テーブル

| テーブル                      | 用途                                 | 主なカラム                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ----------------------------- | ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `tracks`                      | トラック本体                         | `id`, `file_path`, `file_name`, `title`, `artist`, `album`, `album_artist`, `title_sort`, `artist_sort`, `album_sort`, `album_artist_sort`, `compilation`, `genre`, `composer`, `grouping`, `comment`, `bpm`, `bit_depth`, `channels`, `year`, `track_number`, `disc_number`, `duration`, `file_size`, `format`, `bitrate`, `sample_rate`, `file_modified_at`, `missing_since`, `is_favorite`, `favorited_at`, `rating`, `play_count`, `skip_count`, `last_played_at`, `replay_gain_*`, `cue_source`, `cue_start`, `cue_end`, `embedded_art`, `embedded_lyrics`, `folder_art`, `lyrics_file`, `created_at`, `updated_at` |
| `library_folders`             | ライブラリフォルダ                   | `id`, `path`（UNIQUE）, `added_at`, `last_scanned_at`, `is_music_folder`（音楽フォルダの印。1のフォルダは多くても1つ）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `library_folder_exclusions`   | 読み込まないフォルダ                 | `id`, `folder_id`（`library_folders`の`id`）, `path`（ライブラリフォルダからの相対パス。`(folder_id, path)`はUNIQUE）, `added_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `removed_tracks`              | ライブラリから削除した曲             | `id`, `file_path`（UNIQUE。CUEシートの曲は仮のパス）, `title`・`artist`・`album`（一覧に出すための写し）, `removed_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `playlists`                   | プレイリスト本体                     | `id`, `name`, `description`, `folder_id`（入っているフォルダ。フォルダの外はNULL）, `position`（手動の並び順での位置）, `created_at`, `updated_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `playlist_folders`            | プレイリストのフォルダ（1階層）      | `id`, `name`, `position`（手動の並び順での位置）, `created_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `playlist_tracks`             | プレイリスト内順序                   | `playlist_id`, `track_id`, `position`, `added_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `play_history`                | 再生履歴                             | `id`, `track_id`, `played_at`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `tracks_fts`                  | 全文検索（FTS5・trigram）            | `text`（タイトル・アーティスト・アルバム・ジャンル・アルバムアーティスト・作曲者を、検索用に正規化してつないだ文字列）。`rowid`は`tracks`と同じ                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `sync_devices`                | 転送先デバイス                       | `id`, `name`, `path`, `sync_all`, `remove_unselected`, `path_template`（デバイス上の配置の書式。ADR-111）, `copy_extras`（歌詞ファイル・フォルダの画像もコピーするか。既定は1。ADR-112）, `transcode_mode`（`off`・`lossless`・`aboveBitrate`。既定は`off`。ADR-118）, `transcode_bitrate`（AACのkbps。既定は256）, `playlist_format`（`m3u8`・`m3u`。既定は`m3u8`。ADR-138）, `created_at`, `last_synced_at`                                                                                                                                                                                                            |
| `sync_device_playlists`       | デバイスに同期するプレイリスト       | `device_id`, `playlist_id`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `smart_playlists`             | オートプレイリスト（ADR-127）        | `id`, `name`, `description`, `rules`（条件のJSON。NOT NULL）, `position`（手動の並び順での位置）, `created_at`, `updated_at`。曲の一覧は持たない                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `sync_device_smart_playlists` | デバイスに同期するオートプレイリスト | `device_id`, `smart_playlist_id`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `app_meta`                    | DBの情報（キーと値）                 | `key`（PRIMARY KEY）, `value`。`schema_version`に、表の作りの版（`db::DB_SCHEMA_VERSION`）を記録する。曲の解析が途中の間は`music_analysis_requested`を`1`にする（次の起動で再開する）                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `track_analysis`              | 曲の解析（テンポ・キー）の結果       | `track_id`（PRIMARY KEY。`tracks`の削除で消える）, `duration`（解析した時の曲の長さ。今の長さと違えば、解析していないものとして扱う）, `bpm`, `key_pitch_class`（主音の0〜11）, `key_mode`（長調0・短調1）, `pace`, `failed`（解析できなかった曲は1で、値はNULL）, `analyzed_at`。ADR-104                                                                                                                                                                                                                                                                                                                                |

### インデックス/制約

- `tracks(artist|album|genre|title)` にインデックス
- `playlist_tracks(playlist_id)`・`playlist_tracks(track_id)` にインデックス（`track_id`は、曲を削除する時に外部キーがその曲の行を探すため。主キーの`(playlist_id, track_id)`は使えない）
- `play_history(track_id)`・`play_history(played_at)` にインデックス
- `playlist_tracks`, `play_history` は `tracks` / `playlists` への外部キー（`ON DELETE CASCADE`）
- `tracks.format`は、拡張子の大文字（`MP3`・`FLAC`・`M4A`など）。同じ形式の別の拡張子と略称は、一般的なプレーヤーの表記にそろえる（`.aif`・`.aiff`は`AIFF`、`.wv`は`WavPack`。`library::FORMAT_RENAMES`）。オーディオブックの`.m4b`は、`.m4a`と分けて`M4B`にする（続きから再生する曲を見分けるため。ADR-188）
- アプリが必ず値を入れる列（`tracks`の`file_size`・`format`・`is_favorite`・`rating`・`play_count`・`skip_count`・`compilation`・`created_at`・`updated_at`、主キーの列など）は`NOT NULL`にする。読む側（`repository::TRACK_COLUMNS`など）で`COALESCE`を使ってNULLを補わない
- 外部キーは、DBを開く時（`db::setup_connection`）に`PRAGMA foreign_keys = ON`で有効にする。SQLiteの既定は無効で、接続ごとの設定のため、同梱のSQLiteのビルドの既定値に頼らない。テストの接続も同じ関数を通す（`db::open_in_memory`）
- `playlists.folder_id` は `playlist_folders` を指すが、外部キーにはしない。フォルダを削除する時に、中のプレイリストの `folder_id` をNULLにする（プレイリストは消さない）
- `tracks.file_modified_at` はファイルの更新日時（UNIX時間の秒）。再スキャンで、サイズとあわせて変更の検出に使う。記録できなかったトラック（NULL）は、再スキャンで（ファイルを読み直さずに）記録する。サイズが同じで更新日時がちょうど1時間（±2秒）ずれた場合は、夏時間の切り替えによるずれ（更新日時をローカル時刻で記録するFAT32など）とみなし、読み直さずに日時だけ記録する
- `tracks.replay_gain_track_gain` / `replay_gain_track_peak` / `replay_gain_album_gain` / `replay_gain_album_peak`（REAL）はファイルのタグから読んだReplayGain。`REPLAYGAIN_*`を優先し、ゲインがない場合はOpusの`R128_*_GAIN`（Q7.8形式、基準が-23 LUFSのため+5 dBしてReplayGainの基準にそろえる）を使う。範囲外（ゲインは±60 dB、ピークは負の値）は読まない（無音の曲のピークは0）。タイトル・アルバムなどの文字列の項目は、空白だけの値をタグがないものとして読む（タイトルがない曲は、取り込みでファイル名をタイトルにする）。タグのない曲は、音量の解析（`start_loudness_scan`）で、タグへ書き込んでから記録する（ADR-053）
- `library_folders` とトラックの対応は `tracks.file_path` の前方一致（フォルダのパス＋区切り文字）で判定する。`file_path >= 接頭辞 AND file_path < 上限`（接頭辞の最後の文字を次の文字にしたもの）の範囲で比較する（二分比較のため大文字・小文字を区別し、`file_path`のUNIQUEのインデックスを使える。`LIKE`はASCIIの大文字・小文字を区別しない）。フォルダ同士は入れ子にしない（中のフォルダはインポートしても登録せず、外のフォルダをインポートすると中のフォルダの記録をまとめる）
- `library_folder_exclusions` は `library_folders` への外部キー（`ON DELETE CASCADE`。ライブラリフォルダの記録を消すと、読み込まないフォルダの記録も消える）。`path`はライブラリフォルダからの相対パスで持つ（ADR-062）
- `library_folders.is_music_folder` は、音楽フォルダ（新しい曲を置く宛先）の印。部分一意インデックス（`WHERE is_music_folder = 1`）で、多くても1つにする。記録を消すと印も消える。音楽フォルダのライブラリフォルダは削除できず（変える時は、新しいフォルダに印を付けるのと同じトランザクションで消す。ADR-086）、起動時に音楽フォルダがなければ、既定の音楽フォルダに印を付ける（ADR-139）。外のフォルダを登録して中のフォルダの記録をまとめる時、中に音楽フォルダがあれば、外のフォルダに印を移す（音楽フォルダは、いつもライブラリフォルダの一番上。ADR-068）
- `sync_device_playlists` は `sync_devices` / `playlists` への外部キー（`ON DELETE CASCADE`）。取得するときも `playlists` と結合し、削除済みのプレイリストを含めない
- `sync_devices.id` はデバイス側の管理ファイル（後述）の `deviceId` と同じ値。デバイスにコピーしたファイルの一覧はDBに持たず、管理ファイルに記録する
- `tracks.missing_since` は、再スキャンでファイルが見つからなくなった日時（見つかる間はNULL）。見つからない曲はライブラリから外さず、`Track.isMissing`で区別する（ADR-023）。対応付けの候補として取得するため、NULLでない行だけのインデックス（`idx_tracks_missing`）を持つ
- `tracks.album_artist` はファイルのタグから読んだアルバムアーティスト（空の値はNULL）。アルバム・アーティストの一覧は`COALESCE(album_artist, CASE WHEN compilation = 1 THEN 'Various Artists' END, artist)`（アルバムアーティスト。なければ、コンピレーションの曲は「Various Artists」、ほかの曲は曲のアーティスト。`repository::ALBUM_ARTIST`）でまとめる（ADR-022・ADR-093）。アルバムの曲・アーティストの詳細の絞り込み用に、同じ式のインデックス（`idx_tracks_group_artist`）を持つ（式が違うと使われないため、`repository::ALBUM_ARTIST`から作る）
- `tracks.compilation` は、ファイルのタグから読んだコンピレーションの印（0/1。ID3v2の`TCMP`・MP4の`cpil`・Vorbisコメント・APEv2タグの`COMPILATION`が`1`か`true`なら1）。アルバムアーティストのない曲だけ、まとめ方に使う（ADR-093）。インポート・再スキャン・`refresh_library_metadata`・編集画面の保存（1曲の編集は画面の値、一括編集は付ける・外すを選んだ時だけ）で記録する
- `tracks.embedded_art` / `embedded_lyrics`（0/1）と`tracks.folder_art` / `lyrics_file`（0/1/NULL）は、アルバムアート・歌詞があるかの印（オートプレイリストの条件に使う。ADR-192）。「ある」の決まりは、表示（`album_art.rs`・`lyrics.rs`）と同じにする。画像・歌詞そのものは、DBに持たない
  - `embedded_*`は、ファイルに埋め込まれたもの。インポート・再スキャン・`refresh_library_metadata`でファイルを読む時と、アプリがタグ（歌詞）・アルバムアートを書いた時に記録する。CUEシートの曲は、アートは音声ファイルのもの、歌詞はなし
  - `folder_art`（フォルダの画像）・`lyrics_file`（同じ名前の`.lrc`）は、曲のフォルダにあるもの（`sidecar.rs`）。曲を登録した・別の場所へ移した時はNULL（まだ確かめていない）にし、その処理の最後に、曲のフォルダを読んで記録する。再スキャンは、そのフォルダの曲をすべて確かめ直す（フォルダごとに1回だけ中身を読む）。読めないフォルダの曲と見つからない曲の印は、変えない
  - 印の書き換えでは、`updated_at`を変えない。フロントエンドへも渡さない（`Track`に含めない）
- `tracks.title_sort` / `artist_sort` / `album_sort` / `album_artist_sort` は、ファイルのタグから読んだ、並び順に使う値（ソート用のタグ。読み仮名など。前後の空白を除き、空の値はNULL）。ID3v2は`TSOT`・`TSOP`・`TSOA`・`TSO2`、Vorbisコメントは`TITLESORT`・`ARTISTSORT`・`ALBUMSORT`・`ALBUMARTISTSORT`、MP4は`sonm`・`soar`・`soal`・`soaa`（ADR-036）
- `tracks.artist` / `genre` は、複数の値を持てる（ADR-051）。タグに同じ項目が複数ある曲と、1つの値に`;`で区切って書かれている曲は、値を`; `でつないだ文字列で持つ（`Rock; Pop`）。一覧の集計・絞り込みの時に、`;`で値に分ける（前後の空白を除く。空の値・同じ値の2つ目以降は除く）。`/`・`,`・`&`では分けない
- `tracks.rating` は、評価（半分の星の単位。0〜10。ADR-082）
- `tracks_fts` は `tracks` とINSERT/UPDATE/DELETEトリガーで同期する。UPDATEは、検索の対象の列（`title`・`artist`・`album`・`genre`・`album_artist`・`composer`）を変えた時だけ同期する（再生回数・評価などの更新では索引を更新しない）
  - トークナイザーはtrigram（3文字の並びを索引にする）。語の途中の一致（区切りのない日本語を含む）を探せる
  - 入れる文字列は、SQLの関数`search_text(...)`で作る（`search_text.rs`が接続に登録する。NFKC → 小文字 → カタカナをひらがなに、の順で正規化し、項目を改行でつなぐ）。トリガーがこの関数を使うため、アプリの外（`sqlite3`コマンドなど）から`tracks`の対象の列を書き換えると、関数がないエラーになる
  - 表の定義の版を`PRAGMA user_version`に記録する（`db.rs`の`FTS_SCHEMA_VERSION`。現在は1）。表の列・トークナイザーを変えた時は版を上げ、古い版の表は、起動時に削除して`tracks`から作り直す（表の中身は`tracks`から作れるため、表の作りの版（`DB_SCHEMA_VERSION`）とは別に持つ）

### 一覧の取得

- 一覧・検索・フィルタ・お気に入りに件数の上限はない。全曲の一覧（`get_all_tracks`）はライブラリの全曲を1回で返し、フロントは見えている行だけを描画する（ADR-021）
- アルバム・アーティスト・ジャンル・作曲者は、一覧（名前・曲数・合計の長さ・代表の曲）と曲を分けて返す。一覧は曲を含まず、曲はそのアルバムなどの分だけを取得する
- アルバムは「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる。同じ名前でもアーティストが違うアルバムは別のアルバムになり、アルバムアーティストが同じ曲は、曲ごとのアーティストが違っても1つのアルバムになる（コンピレーション・フィーチャリング）。アーティストの一覧も、アルバムアーティスト（なければ曲のアーティスト）でまとめる（ADR-022）
  - コンピレーションの印があり、アルバムアーティストのない曲は、アルバムアーティストを「Various Artists」（表示の言語によらず固定。`models::VARIOUS_ARTISTS`）としてまとめる（ADR-093）。アーティストの一覧・詳細でも「Various Artists」に入り、曲のアーティストには入らない。並び順に使う値は、曲のアーティストの読みを使わない（名前で並べる）。印があっても、アルバムアーティストのある曲はアルバムアーティストでまとめる
- アルバムの中の曲の並びは、ディスク番号（ない場合は1） → トラック番号 → タイトルの順（`ALBUM_TRACK_ORDER`）
- 名前の順の並び（アルバム・アーティスト・ジャンル・作曲者の一覧、アーティストのアルバム、ジャンル・作曲者の曲、曲の一覧のタイトル・アーティスト・アルバムでの並び替え）は、並び順に使う値（ソート用のタグ）があればその値で、なければ表示用の名前で並べる（ADR-036。ジャンル・作曲者は読みを持たないため、名前で並べる）
  - 比較は、フロントエンドが言語に合わせて行う（`#lib/utils/nameSort`の`Intl.Collator('ja')`。五十音順。ひらがなとカタカナ・大文字と小文字・全角と半角の違いは、ほかが同じ時の順にだけ使う）。先頭の冠詞（The など）は無視しない
  - 一覧（`AlbumSummary`・`ArtistSummary`・`AlbumGroup`）は、並び順に使う値を`sortName`で返す。アルバムは、アルバムの曲の`album_sort`のうち最初に見つかったもの。アーティストは、まとめたアーティストの読み（アルバムアーティストでまとめた曲は`album_artist_sort`、なければ曲のアーティストが同じ名前の時の`artist_sort`。曲のアーティストでまとめた曲は`artist_sort`）のうち最初に見つかったもの。アルバムの一覧は、まとめたアーティストの読みも同じ規則で`artistSortName`に返す（アルバムの画面のリスト表示で、アルバムアーティストを並べる。ADR-076）
  - アルバムの一覧は、並べ替えに使う年（`year`）と追加した日時（`addedAt`）も返す（ADR-177）。年は、アルバムの曲の年のうち最も多いもの（同じ数なら古い方。年のある曲がなければnull）。追加した日時は、アルバムの曲の`created_at`のうち最も新しいもの（「最近追加した曲」と同じ）。`AlbumGroup`には含めず、フロントエンドが曲から同じ規則で求める（`#lib/utils/albumArtists`の`albumYear`・`albumAddedAt`。アルバムのない曲のまとまりは、年がないものとして扱う）
  - コマンドが返す一覧の順は、Rust側で正規化（NFKC → 小文字 → カタカナをひらがなに）した値の文字コード順（代表の曲を選ぶ時の順でもある）。画面に出す順は、フロントエンドが上の比較で並べ直したもの

### 検索

- 検索語を空白（全角を含む）で区切り、すべての語を、タイトル・アーティスト・アルバム・ジャンル・アルバムアーティスト・作曲者のどこかに含む曲を返す（語の途中の一致を含む。1つの語が項目をまたぐ一致は含めない）
- 大文字と小文字・全角と半角・ひらがなとカタカナの違いは同じとみなす（索引に入れる文字列と検索語を、同じ規則で正規化する。表示するタグの内容は変えない）
- すべての語が3文字以上なら、全文検索の索引（`tracks_fts MATCH`。語ごとのフレーズをANDでつなぐ）で探す。3文字未満の語がある場合は、trigramの索引では探せないため、`tracks_fts`の文字列を`LIKE`で走査する（ADR-003）
- 検索語の記号（`%`・`_`・二重引用符・`AND`などの演算子）は、文字として探す
- フロントの一覧の絞り込み（アルバム・アーティスト・ジャンルと、プレイリストなどの曲の一覧の中。ADR-187）とモックの検索は、`#lib/utils/searchText`で同じ規則にする

## Tauriコマンド仕様

フロントエンドからは `invoke()` で呼び出す。引数キーはcamelCase（例: `trackId`）で渡す。

### ライブラリ取得・検索

| コマンド                           | 引数                                      | 戻り値              | 備考                                                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------------------- | ----------------------------------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `get_all_tracks`                   | なし                                      | `Track[]`           | 全曲。作成日時降順                                                                                                                                                                                                                                                                                                                                                                   |
| `search_tracks`                    | `query: string`                           | `Track[]`           | 部分一致の検索（「検索」を参照）。作成日時降順                                                                                                                                                                                                                                                                                                                                       |
| `get_unique_artists/albums/genres` | なし                                      | `string[]`          | フィルタ候補用（アーティスト・ジャンルは、複数ある曲のそれぞれの値）                                                                                                                                                                                                                                                                                                                 |
| `get_albums`                       | なし                                      | `AlbumSummary[]`    | アルバムの一覧（名前の順。「一覧の取得」を参照）。`artist`は、アルバムをまとめたアーティスト（アルバムアーティスト。なければ曲のアーティスト）。代表の曲は、アルバムの最初の曲                                                                                                                                                                                                       |
| `get_album_tracks`                 | `album: string`, `artist: string \| null` | `Track[]`           | アルバムの曲（ディスク番号 → トラック番号 → タイトル）。`artist`には`AlbumSummary`の`artist`を渡す                                                                                                                                                                                                                                                                                   |
| `get_artists`                      | なし                                      | `ArtistSummary[]`   | アーティストの一覧（アルバムアーティストでまとめる。アルバムアーティストがなく、曲のアーティストが複数ある曲は、それぞれのアーティストに入る。名前の順）。代表の曲は、名前の順で最初のアルバムの最初の曲                                                                                                                                                                             |
| `get_artist_albums`                | `artist: string`                          | `AlbumGroup[]`      | アルバムアーティスト（なければ、曲のアーティストのどれか）が一致する曲を、アルバムごとに返す（アルバム名順。曲ごとのアーティストが違う曲も含む）。アルバムは「アルバム名＋まとめるアーティスト」で分け、`artist`は、そのアルバムをまとめるアーティスト（複数のアーティストの曲のアルバムでは`A; B`の形。`get_album_tracks`に渡す値）。アルバムのない曲は「不明なアルバム」にまとめる |
| `get_album_artist_albums`          | `artist: string \| null`                  | `AlbumGroup[]`      | アルバムをまとめたアーティスト（`AlbumSummary`の`artist`）が一致するアルバムと曲（アルバム名順。アルバムの画面のリスト表示）。`get_artist_albums`と違い、複数のアーティストの曲を分けず、アルバムのない曲は含めない（どのアルバムも、`get_albums`の1件と同じまとまりで1回だけ入る）。`null`は、アルバムアーティストも曲のアーティストもないアルバム                                  |
| `get_genres`                       | なし                                      | `TagValueSummary[]` | ジャンルの一覧（名前順。ジャンルが複数ある曲は、それぞれのジャンルに入る）。代表の曲は、ジャンルの最初の曲                                                                                                                                                                                                                                                                           |
| `get_genre_tracks`                 | `genre: string`                           | `Track[]`           | ジャンルの曲（ジャンルが複数ある曲は、そのどれかが一致する曲。アルバムをまとめるアーティスト → アルバム → アルバムの中の並び）                                                                                                                                                                                                                                                       |
| `get_composers`                    | なし                                      | `TagValueSummary[]` | 作曲者の一覧（名前順。作曲者が複数ある曲は、それぞれの作曲者に入る。作曲者のない曲は入らない）。代表の曲は、作曲者の最初の曲（ADR-189）                                                                                                                                                                                                                                              |
| `get_composer_tracks`              | `composer: string`                        | `Track[]`           | 作曲者の曲（作曲者が複数ある曲は、そのどれかが一致する曲。並びは`get_genre_tracks`と同じ）                                                                                                                                                                                                                                                                                           |

一覧（`AlbumSummary`・`ArtistSummary`・`TagValueSummary`（ジャンル・作曲者））は`name`・`trackCount`・`totalDuration`・`representativeTrackId`（アルバムアートの取得に使う）を持ち、曲は含まない（アルバムは`artist`・`sortName`・`artistSortName`・`year`・`addedAt`、アーティストは`albumCount`と`sortName`も持つ）。見つからないアルバムなどの曲は、空の一覧を返す。

アルバムは名前だけでは決まらないため、フロントは`name`と`artist`の組（`#lib/utils/albumKey`の`albumKey`）で識別する。

### インポート・削除

| コマンド                           | 引数                                        | 戻り値                  | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ---------------------------------- | ------------------------------------------- | ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `import_folder`                    | `duplicateAction`                           | `ImportOutcome \| null` | Rust側でフォルダを選ぶダイアログを開き、選んだフォルダの音楽ファイルを登録する（選ばなかった場合は`null`）。下の「音楽フォルダへのコピー」の場合は、取り込まずに`chooseFolderMode`を返す。50件/トランザクション、`ImportProgress`イベント送信。音楽ファイルが見つかったフォルダをライブラリフォルダとして記録し、`LibraryChanged`を送る。新しいファイルが見つからない曲の移動・改名の先と判定できた場合は、新しい曲として登録せず、その曲に結び付ける（`relinkedCount`）。登録済みのファイルが見つかった場合は、見つからない曲にしていても見つかる曲に戻す |
| `import_files`                     | `duplicateAction`                           | `ImportOutcome \| null` | Rust側でファイルを選ぶダイアログ（複数選択。対応する拡張子で絞り込む）を開き、選んだ音楽ファイルを登録する（設定に従って、音楽フォルダへコピーしてから登録する）。フォルダは、ライブラリフォルダとして記録しない。選ばなかった場合は`null`                                                                                                                                                                                                                                                                                                                 |
| `import_dropped_files`             | `names: string[]`                           | `ImportOutcome`         | ウィンドウへドロップされたファイル・フォルダを登録する（macOS）。`names`は、ドロップされたものの名前（パスは含めない）。登録済みのファイルはスキップする。下の「ウィンドウへのドロップ」を参照                                                                                                                                                                                                                                                                                                                                                             |
| `import_pending_folders`           | `mode: FolderImportMode`, `duplicateAction` | `ImportOutcome`         | 預かっているフォルダ（`chooseFolderMode`）を、選んだ方法で取り込む。`copy`は、設定がオフでも音楽フォルダがあればコピーする（音楽フォルダが未設定なら`NOT_FOUND`）。`musicFolderMissing`・`notEnoughSpace`の場合は預かったままにする（参照して取り込める）。転送先デバイスのフォルダと重なる対象は、`reference`では`VALIDATION`（ADR-140）。預かっているものがなければ`NOT_FOUND`                                                                                                                                                                           |
| `cancel_pending_import`            | なし                                        | `void`                  | 預かっているフォルダの取り込みをやめる（預かっていなければ、何もしない）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `cancel_import`                    | なし                                        | `void`                  | 実行中の取り込み（`import_folder`・`import_files`・`import_dropped_files`・`import_pending_folders`）を中止する。次の曲の前で止まり、結果の`cancelled`がtrueになる（下の「取り込みの中止」。ADR-142）。実行中でなければ、何もしない                                                                                                                                                                                                                                                                                                                        |
| `take_opened_files`                | なし                                        | `OpenedFiles`           | 「このアプリで開く」などで開かれ、インポートが済んだ曲を受け取る（受け取った分は、手放す）。下の「開かれたファイル」を参照                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `delete_tracks_command`            | `trackIds: string[]`                        | `number`                | DBからのみ削除（ファイルは残す）。削除した曲の場所を`removed_tracks`に記録し、再スキャン・フォルダの監視・フォルダの取り込みで読み込み直さない（下の「ライブラリから削除した曲」。ADR-141）                                                                                                                                                                                                                                                                                                                                                                |
| `delete_tracks_with_files_command` | `trackIds: string[]`                        | `DeleteResult`          | DB+ファイル削除。ファイルは、macOSではゴミ箱へ移し、ほかのOSでは完全に削除する（下の「曲とファイルの削除」）                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `can_move_to_trash`                | なし                                        | `boolean`               | 曲と一緒に削除するファイルを、ゴミ箱へ移すか（macOSだけtrue）。画面は、削除の確認の文言（「ゴミ箱へ移す」か「完全に削除」か）と完了の通知を合わせる                                                                                                                                                                                                                                                                                                                                                                                                        |
| `refresh_library_metadata`         | なし                                        | `RefreshMetadataResult` | 全トラックのファイルを読み直し、タグの内容（タイトルなど・評価・track/disc番号・ReplayGain）を反映する。お気に入り・再生回数は変えない。再スキャン・インポートの間は、終わるまで待ってから始める（`library_scan_lock`）。更新した曲があれば、アルバムアートのキャッシュを消す                                                                                                                                                                                                                                                                              |

- インポートの対象は、フォルダ（`import_folder`）なら中の音楽ファイルすべてで、フォルダをライブラリフォルダとして記録する。ファイル（`import_files`・ドロップ・開かれたファイル）は、その曲だけを登録し、ファイルのあるフォルダは記録しない（「どのライブラリフォルダにも属さない曲」になり、自動の再スキャンの対象にならない。ライブラリフォルダの中のファイルは、今までどおり、そのフォルダの曲として扱われる）。音楽ファイルでもフォルダでもないものは読み飛ばし、取り込めるものが1つもなければ`VALIDATION`（ADR-050）
- 転送先デバイスとの重なり（ADR-140）: 参照して取り込む時（コピーしない取り込み。`import_scanned`）に、転送先デバイスのフォルダと重なるフォルダ（同じ・中・外側）か、デバイスのフォルダの中のファイルがあれば、何も取り込まずに`VALIDATION`（`commands/import.rs`の`reference_blocker`。リンクを解決したパスでも比べる）。ライブラリの曲がデバイスのフォルダの中にあると、同期がその曲のファイルを消したり動かしたりし、デバイスを含むフォルダをライブラリフォルダにすると、再スキャンがデバイス上のコピーを別の曲として取り込むため。音楽フォルダへコピーする取り込みはできる（デバイスの曲を取り込む時。フォルダは記録しない）。取り込み方を選ぶ画面には、参照できない理由（`referenceBlockedBy`）を渡し、「今の場所のまま参照する」を無効にする
- 取り込みの中止（`cancel_import`。ADR-142）
  - 中止できるのは、インポートダイアログから始めた取り込み（フォルダを選ぶ・ファイルを選ぶ・ドロップ・預かったフォルダ）。中止の印（`ImportCancel`）は、その取り込みを実行しているスレッドにだけ見せる（`ImportCancel::begin`）。同じ処理を使うほかの操作（形式の変換の後の登録・削除した曲を戻す・「このアプリで開く」・音楽フォルダの変更での読み込み）は、止めない
  - 次の曲の前で止まる（読んでいる・コピーしている途中の曲は終わらせ、そこまでの曲は登録する）。音楽フォルダへコピーする取り込みで、曲を読んでいる間（コピーの前）に中止した場合は、何もコピーしない。フォルダの走査（取り込む曲を数える段階）は、止められない
  - 参照して取り込んでいたフォルダは、ライブラリフォルダとして記録しない（記録すると、次の再スキャンが残りを取り込み、中止にならない）。取り込んだ曲は、ライブラリフォルダの外の曲として残り、もう一度取り込めば、続きから取り込む（登録済みの曲は読み飛ばす）
  - 中止の印を、実行しているスレッドにだけ見せる仕組みは、`cancel_scope.rs`にある（`CancelFlag::begin`・`is_cancelled`）。設定の画面から始めた再スキャン（`RescanCancel`・`cancel_library_rescan`）も、同じ仕組みで中止できる。設定の「ライブラリ」は、再スキャンの進み具合の横に「中止」を出し、中止した後のフォルダは再スキャンしない（「すべて再スキャン」）
  - 画面（`importer`・`ImportDialog`）: 取り込み中は、ダイアログに「中止」と「バックグラウンドで続ける」を出す。ダイアログは取り込み中も閉じられ（背景のクリック・Escも同じ）、閉じている間は進み具合が届いても開かない。終わった時に閉じていれば通知で知らせ、読めなかったファイル・コピーしなかった曲がある時と、失敗した時は、ダイアログを開いて出す。取り込み中に次の取り込み（ドロップ・メニュー）を始めようとした時は、実行中であることを知らせて、ダイアログを出す
- フォルダの走査（`library::scan_directory`。インポートと再スキャンで共通）: 中のフォルダを読めなくても（権限がないなど）、ほかのフォルダの走査は続ける。読めなかったフォルダは結果の`errors`に入れる。指定したフォルダそのものを読めない場合はエラーにする。シンボリックリンクはたどる（リンクで置いたフォルダ・ファイルも取り込む）が、たどっている途中のフォルダへ戻るリンク（親フォルダを指すリンクなど）は、終わらなくなるためたどらない（ADR-057）
- 取り込み（`import_audio_files`）は、名前をUTF-8として扱えないファイル（SMB・NFSなどで起きうる）を、そのファイルだけ取り込めなかったものとして`errors`に入れ、残りを続ける（再スキャンも、同じファイルを飛ばす）。タグから読む番号・合計・長さ・ビットレート・サンプルレートは、`i32`に収まらない値を使わない（長さは上限にする。負の値をDBに入れない）
- 走査で読み飛ばす場所（`library::ScanExclusions`。ADR-062）: 指定したフォルダより下の、次のものは中をたどらない（指定したフォルダそのものは、名前によらず読む）
  - どのライブラリフォルダでも（`library::is_always_skipped`）: 名前が`.`で始まるフォルダとファイル（`.Trashes`・`.Spotlight-V100`・外付けドライブの`._曲名.mp3`など）、ゴミ箱とOS・NASが管理するフォルダ（`$RECYCLE.BIN`・`RECYCLER`・`System Volume Information`・`Network Trash Folder`・`#recycle`・`#snapshot`・`@Recycle`・`@eaDir`。大文字と小文字は区別しない）、macOSのパッケージ（拡張子で判定する。`.app`・`.bundle`・`.framework`・`.plugin`・`.component`・`.vst`・`.vst3`・`.band`・`.logicx`・`.logic`・`.musiclibrary`・`.tvlibrary`・`.photoslibrary`・`.photolibrary`・`.fcpbundle`・`.imovielibrary`・`.theater`）
  - ライブラリフォルダごとの読み込まないフォルダ（`library_folder_exclusions`）。フォルダのインポートでは、選んだフォルダが登録済みのフォルダ（かその中）ならそのフォルダの除外を、新しく登録するフォルダなら、直下にある既知のアプリのフォルダ（`Music`・`iTunes`・`MusicBee`・`GarageBand`・`Logic`・`Audio Music Apps`。`Music`は、中に`*.musiclibrary`か`Media.localized`がある時だけ）と、まとめる中のフォルダの除外（外のフォルダからの相対パスに直す）を効かせ、登録する時に記録する。登録済みのフォルダを含む既定の除外は入れない。除外したフォルダの中を選んでインポートした場合は、選んだものとして読む
  - ファイルを選ぶインポート（`import_files`・ドロップ・開かれたファイル）は、選んだ曲を登録する（読み飛ばす場所の中の曲でも）
- ウィンドウへのドロップ（`import_dropped_files`。macOS）: WebViewのドロップでは、ファイルのパスが得られない（名前と中身だけ）。フロント（`FileDropZone`）は、ドロップされたものの名前だけを渡し、Rust側が、OSのドラッグ用のペーストボードからパスを読む（`dropped_files.rs`）。WebViewへパスを渡さず、WebViewからパスを受け取らない
  - ペーストボードのパスのうち、渡された名前のものだけを使う。渡された名前が1つでもペーストボードになければ、別のドラッグの内容とみなして`VALIDATION`（名前は、Unicodeの正規化の違いを無視して比べる）
  - 同じドラッグの内容は、1回だけ使う（ペーストボードの版で見分ける。2回目は`VALIDATION`）
  - フォルダは`import_folder`と同じく、ライブラリフォルダとして記録する
  - macOS以外では`VALIDATION`（ファイルを選ぶインポートを使う）
- 開かれたファイル（`opened_files.rs`）: Finderの「このアプリで開く」・Dockのアイコンへのドロップ（macOS。`RunEvent::Opened`）と、起動時の引数（Windows・Linux）で渡された音楽ファイルを、Rust側がインポートし（登録済みはスキップ。設定に従って音楽フォルダへコピーし、コピー先の曲を再生する。フォルダは、取り込み方を選ぶ画面を出せないため参照する）、その曲を預かって`TracksOpened`を送る。フロント（`openedFiles.ts`）は、起動した時と`TracksOpened`が届いた時に`take_opened_files`を呼び、受け取った曲を再生中の曲の次に入れて再生する（`playNow`。キューのほかの曲は残す）
  - `OpenedFiles`: `{ tracks: Track[], errors: string[] }`（`tracks`は開かれた順。`errors`は、開けなかったファイルの内容で、フロントが通知する）
  - アプリが起動していない状態で開かれたファイルは、起動の準備が済む前にOSから届くため、取っておいて、準備が済んでから開く
  - ファイルの関連付けは`tauri.conf.json`の`bundle.fileAssociations`に書く（対応する拡張子。役割は`Viewer`、順位は`Alternate`で、既定のアプリにはならない）。macOSでは、システムが種類（UTI）を宣言している形式は種類で、そうでない形式（Ogg・Opus・WavPack・APE）は拡張子で宣言する。Linuxのmimeの種類は`tauri.linux.conf.json`に書く（共通の設定に`mimeType`を書くと、Tauriが、macOSで「すべての音声」として宣言してしまうため）
- 音楽フォルダへのコピー（`music_folder_copy.rs`・`commands/import.rs`の`import_with_copy`。ADR-069）: 音楽フォルダを設定し、設定`copyToMusicFolder`（既定はオン）がオンの時は、取り込む曲を音楽フォルダへ書式（`musicFolderTemplate`）どおりにコピーしてから、コピー先の曲を登録する
  - ファイル（`import_files`・ドロップ・開かれたファイル）は、設定に従う。ライブラリフォルダの外のフォルダ（`import_folder`・ドロップ）は、走査して預かり（Tauriの管理状態`PendingImport`。多くても1つ。預かっている間に、新しく預けようとした場合は、先に預かったものを置き換えずに`VALIDATION`）、`chooseFolderMode`を返す（外付けドライブの大きなフォルダを、誤ってコピーしないため）。ドロップは、選んだ方法で一緒にドロップしたファイルも取り込む。コピーする曲がない（空のフォルダ・ライブラリにある曲だけ）場合と、ライブラリフォルダの中のフォルダは、選ばせずに参照する。設定がオフなら、どれも参照する
  - コピーした時は、元のフォルダをライブラリフォルダとして記録しない。元のファイルは残す（移動はしない）
  - ライブラリにある曲（登録済みの曲・ライブラリフォルダの中の曲）は、コピーせずに参照する（登録済みの曲は`duplicateAction`に従う）
  - コピー先は、音楽フォルダからの書式どおりの場所（書式に`/`がなくても、音楽フォルダの直下）。置き方の決まり（値のない項目・ファイル名に使えない文字）は、ファイルの整理と同じ（`file_organize::Template`）
  - 上書きしない: コピー先に同じ名前のファイルがある曲（見つからない曲として登録されている場所を含む）・取り込む曲の中で同じコピー先になる曲（大文字と小文字・文字の形だけが違う場所を含む）は、取り込まずに`notCopied`で知らせる。「置き換え」でも、ファイルは置き換えない。コピー先のファイルが元と同じ内容なら、コピー済みとしてコピー先を参照する（同じファイルを2回取り込んだ場合。登録済みならスキップ）
  - 曲と同じ名前の歌詞ファイル（`.lrc`）は一緒にコピーする（歌詞ファイルのコピー先にファイルがあれば、曲もコピーしない）。フォルダの画像（`cover.jpg`など）は、元のフォルダの曲がすべてコピーされ、コピー先が1つのフォルダで、そのフォルダへコピーされた曲がすべて同じフォルダから来た場合に、一緒にコピーする（同じ名前の画像があればコピーしない）。登録が途中のバッチで失敗した場合も、それまでに登録した曲のフォルダの画像はコピーしてから、エラーを返す。コピーできなかった曲のために作ったフォルダは、空なら片付ける
  - コピーは別名（`.<UUID>.copying.part`。`copy_temp`）に書いてから、上書きしない移動（ハードリンク。作れないファイルシステムでは、ないことを確かめてから名前を変える）で置く。異常終了で残った別名のファイル（最後に書かれてから1時間より古いもの）は、次に同じフォルダへコピーする時に消す。`std::fs::copy`は使わない（macOSの拡張属性をコピーしないため）。更新日時は元に合わせる。ドライブをまたいでもよい
  - 順序: `lock_library_scan`の中で、音楽フォルダがあるかを確かめ（なければ`musicFolderMissing`）、コピーする曲を読んでコピー先を決め、要る容量（曲と歌詞ファイル。64 MiBの余裕を足す）と空き容量を比べ（足りなければ`notEnoughSpace`）、どちらの場合も何も取り込まない。その後、ライブラリにある曲を参照して登録し、コピーしてから50件ずつ登録する（コピーはDBロックの外）。登録できなかった曲のコピーは消す。コピー先の曲が見つからない曲と同じ曲なら、その曲に結び付ける（`relinkedCount`）
  - `ImportProgress`の`phase`は、ファイルを読む間は`reading`、コピーする間は`copying`（段階ごとに数え直す）
- ライブラリから削除した曲（`removed_tracks.rs`・`commands/removed_tracks.rs`。ADR-141）
  - 「ライブラリから削除」（`delete_tracks_command`。`library::remove_tracks`）は、曲の行を消すのと同じトランザクションで、曲の場所を`removed_tracks`に記録する。記録がないと、ライブラリフォルダの中の曲は、次の起動・再スキャンで新しい曲として戻る（再生回数・お気に入り・プレイリストへの登録は失ったまま）
  - 読み込み直さない所: 再スキャン・フォルダの監視（追加するファイルから除く。`library_folder::skip_removed`）と、フォルダの取り込み（走査した結果から除く。`ScannedImportFolder`。音楽フォルダへコピーする取り込み・音楽フォルダの変更での読み込みも同じ）。フォルダの取り込みは、除いた数を`ImportResult.removedSkippedCount`で返し、結果の画面に出す
  - 利用者が選んだファイルは、取り込む: ファイルを選ぶ・ドロップ・「このアプリで開く」で渡したファイルは、削除した曲でも登録する。曲を登録した場所は、記録から外す（`repository::insert_track`・`relink_track`・`relink_track_to_file`が`removed_tracks::forget_path`を呼ぶ。登録済みの曲の場所は、記録に残さない）
  - 戻す: 設定の「ライブラリ」に、削除した曲の数と一覧（`RemovedTracksDialog`）を出す。「戻す」「すべて戻す」は、記録のIDで`restore_removed_tracks`を呼ぶ（WebViewからパスを受け取らない）
  - 記録しない削除: ファイルも消す削除（ファイルが残るCUEシートの曲だけは記録する）、見つからない曲を外す、ライブラリフォルダの削除で曲も外す、音楽フォルダの変更での置き換え
  - この表を足した時は、DBの表の作りの版（`DB_SCHEMA_VERSION`）を上げなかった。今は、表を足すだけでも上げる（下の「表の作りの版」。ADR-129）
- 曲とファイルの削除（`delete_tracks_with_files_command`。`library::delete_tracks_with_files`。ADR-061）
  - 全体を、スキャンのロック（`lock_library_scan`）の中で行う（パスを求めてから消すまでの間に、ファイルの整理が同じ曲を移すと、移した先のファイルがライブラリの外に残るため）
  - DBのロックの中でファイルのパスを求め（見つからないトラックは飛ばす）、ロックの外でファイルを消し、ファイルを消せた曲の行を1つの短いトランザクションで削除する。遅いドライブでも、ファイルを消している間、ほかのコマンドとアルバムアートの表示（`albumart://`）を止めない
  - ファイルは、macOSではゴミ箱へ移し（`trash.rs`）、ほかのOSでは完全に削除する（`library::discard_track_file`）。すでにファイルがない曲は、消せたものとして扱う（リンクはたどらずに確かめる）
  - ファイルを消せなかった曲（ゴミ箱のないボリューム・権限がないなど）は、ライブラリに残し、`failedTracks`に理由を入れる（ほかの曲は続ける）
  - 行を削除できなかった場合と、途中の曲のパスをDBから求められなかった場合は、ゴミ箱へ移したファイルを元の場所へ戻し（上書きはしない。戻せなかったファイルはログに残す）、エラーを返す

### ライブラリフォルダ

| コマンド                           | 引数                        | 戻り値                             | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------------------- | --------------------------- | ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `get_library_folders`              | なし                        | `LibraryFolderList`                | パス順                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `rescan_library_folder`            | `folderId`                  | `RescanResult`                     | 追加・変更（サイズか更新日時が違う）のファイルを読み込み、ファイルが見つからない曲を「見つからない曲」にする（外さない）。新しいファイルが見つからない曲の移動・改名の先と判定できた場合は、その曲に結び付ける。フォルダが見つからない場合は`NOT_FOUND`。`LibraryScanProgress`を送る。途中で失敗した場合も、それまでに書き込んだ分は`LibraryChanged`で通知する                                                                                                                                                                                                                                                                                                                                                                                   |
| `rescan_outside_tracks`            | なし                        | `RescanResult`                     | どのライブラリフォルダにも属さない曲のファイルを確かめる（ADR-084）。登録済みの曲だけが対象で、そのフォルダの新しいファイルは追加しない。サイズか更新日時が変わったファイルは読み直し、ファイルがなければ見つからない曲にし、同じ場所に戻ったファイルは元に戻す。曲のフォルダが見つからない曲（外れたドライブなど）は、そのまま。ほかのインポート・再スキャンが終わるまで待つ。変わった曲があれば`LibraryChanged`を送る                                                                                                                                                                                                                                                                                                                          |
| `cancel_library_rescan`            | なし                        | `void`                             | 実行中の再スキャン（`rescan_library_folder`・`rescan_outside_tracks`）を中止する。次のファイルの前で止まり、結果の`cancelled`がtrueになる（それまでに読み込んだ曲は残り、スキャンの日時は記録しない。残りは次の再スキャンで読み込む）。自動の再スキャンと、場所の付け替え・読み込まないフォルダを外した後の再スキャンは止めない。実行中でなければ、何もしない（ADR-142）                                                                                                                                                                                                                                                                                                                                                                         |
| `remove_library_folder`            | `folderId`, `removeTracks`  | `number`                           | 記録を削除する。`removeTracks`ならフォルダ内の曲もライブラリから外す（ファイルは消さない）。外した曲数を返す。音楽フォルダのライブラリフォルダは削除できない（`VALIDATION`。ADR-139）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `plan_library_folder_relocation`   | `folderId`                  | `FolderRelocation \| null`         | Rust側で付け替え先を選ぶダイアログ（呼び出したウィンドウの上に、今の場所の外側を開いた状態）を開き、付け替えられるかと、新しい場所でファイルが見つかる曲の数を返す。付け替えられる場所（`ready`）は、Rust側が預かる。選ばなかった場合は`null`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `relocate_library_folder`          | `folderId`                  | `RelocationResult`                 | 預かっている付け替え先へ付け替え、新しい場所を再スキャンする（`LibraryScanProgress`を送る）。預かっていない（別のフォルダの場所を含む）場合は`NOT_FOUND`、選んだ後に付け替えられなくなった場合は`VALIDATION`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `cancel_library_folder_relocation` | なし                        | `void`                             | 預かっている付け替え先を手放す                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `remove_missing_tracks`            | なし                        | `number`                           | 見つからない曲を、すべてライブラリから外す（ファイルには触れない）。外した曲数を返す                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `get_removed_tracks`               | なし                        | `RemovedTrack[]`                   | ライブラリから削除した曲の一覧（新しく削除した順。ADR-141）                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `restore_removed_tracks`           | `ids: string[]`（記録のID） | `RestoreRemovedResult`             | ライブラリから削除した曲を、ライブラリへ戻す。記録を外し、ファイルを読んで、新しい曲として登録する（再生回数・お気に入り・プレイリストへの登録は戻らない）。ファイルが見つからない曲は、記録だけを外す。IDが空・形式が違えば`VALIDATION`。戻した曲があれば`LibraryChanged`を送る                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `locate_track_file`                | `trackId`                   | `Track \| null`                    | 見つからない曲のファイルの場所を、Rust側のファイルを選ぶダイアログ（曲の元の場所に近い、今あるフォルダから開く）で指定し、その曲に結び付ける（ADR-117）。トラックのID・タグの内容・評価・お気に入り・再生回数・プレイリストは変えず、大きさ・形式・長さ・ビットレート・サンプルレート・ビット深度・チャンネル数は選んだファイルから読む。見つかっている曲（ファイルを選んでいる間に、取り込みなどで見つかる曲に戻った曲を含む）・対応していないファイル・ほかの曲として登録済みのファイル・転送先デバイスのフォルダの中のファイル（ADR-140）は`VALIDATION`。選ばなかった場合は`null`。`LibraryChanged`を送る                                                                                                                                     |
| `find_missing_tracks_in_folder`    | なし                        | `MissingTrackSearchResult \| null` | Rust側のダイアログで選んだフォルダの中（中のフォルダも）から、見つからない曲と同じ曲のファイルを探して結び付ける（ADR-117）。同じ曲かは、再スキャンの移動・改名の判定と同じ（大きさが同じで、更新日時か、タグと長さが同じ。候補が1つに決まる場合だけ。`track_relink`）。大きさが同じ見つからない曲がない・登録済みのファイルは、タグを読まない。転送先デバイスのフォルダの中のフォルダは`VALIDATION`で、デバイスを含むフォルダでは、デバイスの中のファイルを候補にしない（ADR-140）。結び付ける直前に、まだ見つからない曲か・ファイルがほかの曲として登録されていないかを確かめ直す（読んでいる間の取り込みと重ならないように）。結果は`{ relinkedCount, remainingCount }`。選ばなかった場合は`null`。結び付けた曲があれば`LibraryChanged`を送る |
| `add_library_folder_exclusion`     | `folderId`                  | `FolderExclusion \| null`          | Rust側でフォルダを選ぶダイアログ（ライブラリフォルダを開いた状態）を開き、選んだフォルダを読み込まないフォルダに足す。ライブラリフォルダそのもの・外のフォルダ・すでに除外しているフォルダ（かその中）は`VALIDATION`、フォルダが見つからない場合は`NOT_FOUND`。除外しているフォルダを含むフォルダは、中の除外をまとめる。中の曲には触れない（`trackCount`で数を返す）。選ばなかった場合は`null`                                                                                                                                                                                                                                                                                                                                                  |
| `remove_excluded_tracks`           | `exclusionId`               | `number`                           | 読み込まないフォルダの中にある曲を、ライブラリから外す（ファイルには触れない）。外した曲数を返す                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `remove_library_folder_exclusion`  | `exclusionId`               | `RescanResult \| null`             | 読み込まないフォルダを一覧から外し、ライブラリフォルダを再スキャンする（`rescan_library_folder`と同じ。`LibraryScanProgress`を送る）。フォルダが見つからない場合は、再スキャンせずに`null`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |

再スキャン・削除でライブラリの曲が変わると`LibraryChanged`イベントを送る（曲が変わらなければ送らない）。音楽フォルダのライブラリフォルダは削除できない（`VALIDATION`。ADR-139）。

読み込まないフォルダのパスは、WebViewから受け取らない（足す時はRust側のダイアログで選び、外す時はIDで指定する）。設定の「ライブラリ」は、フォルダごとに読み込まないフォルダを一覧にし、足したフォルダの中にライブラリの曲があれば、ライブラリから外すか残すかを確かめる（ライブラリフォルダの削除と同じく、ファイルは消さない）。

#### ライブラリフォルダの場所の付け替え（`commands/library_folders.rs`）

外付けドライブの名前が変わった・フォルダを別のドライブや別のMacへ移した場合に、ライブラリフォルダの記録を新しい場所へ付け替える（ADR-072）。設定の「ライブラリ」の「場所を変更...」から行う（見つからないフォルダには、案内を出す）。

- 新しい場所は`plan_library_folder_relocation`でRust側のダイアログから選び、付け替えられる場所ならRust側が預かる（`PendingRelocation`。多くても1つ。WebViewからパスを受け取らない）。画面は、見つかった曲の数を見せて確かめてから`relocate_library_folder`を呼ぶ（やめたら`cancel_library_folder_relocation`）
- 付け替えない場所: 今の場所と重なる（同じフォルダ・中のフォルダ・外側のフォルダ）、ほかのライブラリフォルダと重なる、転送先デバイスのフォルダと重なる（どれもリンクを解決したパスでも比べる）、付け替えるとライブラリにあるほかの曲（フォルダの外から取り込んだ曲など）と同じパスになる曲がある。理由は結果の`kind`で返し、画面が文にする
- 付け替えは`lock_library_scan`の中で、場所を確かめ直してから、記録のパスと、中の曲のパスの先頭（`tracks.file_path`）を1つのトランザクションで書き換える（`library_folder::relocate_folder`）。曲のID・お気に入り・再生回数・再生履歴・プレイリストへの登録は変わらない。読み込まないフォルダは相対パスのため、音楽フォルダの印は同じ記録の列のため、そのまま残る。ファイル名・ファイルの更新日時は変えない
- 付け替えた後に、監視するフォルダを更新して`LibraryChanged`を送り、新しい場所を再スキャンする（`rescan_library_folder`と同じ。新しい場所で見つからなかった曲は見つからない曲になり、ライブラリにないファイルが移動・改名の先と判定できればその曲に結び付く。ADR-023）。新しい場所が見つからなくなっていれば、再スキャンしない
- 付け替える前のフォルダが今も見つかるかは問わない（同じ曲を別のドライブへ写した場合も付け替えられる）。前の場所のファイルには触れない

#### 音楽フォルダ（`commands/music_folder.rs`）

ライブラリフォルダの1つに「音楽フォルダ」（新しい曲を置く宛先）の印を付ける（ADR-068）。音楽フォルダがなければ、起動時に既定の音楽フォルダを用意する（ADR-139。用意できなかった場合だけ、音楽フォルダのない状態になる）。ほかのライブラリフォルダの曲は、その場で参照する。音楽フォルダの書式は設定（`musicFolderTemplate`）に持つ。取り込む曲は、設定に従って音楽フォルダへコピーする（上の「音楽フォルダへのコピー」。ADR-069）。すでにある曲は、ファイルの整理で音楽フォルダへ集められる（下の「ファイルの整理」。ADR-070）。設定`keepMusicFolderOrganized`がオンなら、タグを保存した音楽フォルダの曲を、書式どおりの場所へ移し直す（下の「メタデータ編集」。ADR-071）。

| コマンド                        | 引数                        | 戻り値                      | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ------------------------------- | --------------------------- | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `get_music_folder`              | なし                        | `MusicFolderInfo`           | 音楽フォルダ（起動時に用意する。ADR-139）と、既定の音楽フォルダ（OSの音楽フォルダ（Tauriの`audio_dir`。macOSは`~/Music`）の中の`Muspice`。OSの音楽フォルダがなければ`null`）                                                                                                                                                                                                                                                                                                                           |
| `pick_music_folder`             | なし                        | `string \| null`            | Rust側のダイアログ（呼び出したウィンドウの上に、今の音楽フォルダ（なければOSの音楽フォルダ）を開いた状態で出す）でフォルダを選んで預かり、場所を返す。音楽フォルダにはしない（設定の「適用」で`set_music_folder('picked')`を呼ぶ。#408）。選び直すと置き換え、音楽フォルダにするまで持つ。転送先デバイスのフォルダと重なるフォルダは`VALIDATION`（預からない。ADR-140）。選ばなかった場合は`null`                                                                                                      |
| `set_music_folder`              | `source: MusicFolderSource` | `MusicFolderChange \| null` | 既定の音楽フォルダ・Rust側のダイアログ（`pick_music_folder`と同じ）で選んだフォルダ・預けたフォルダ（`picked`）を、音楽フォルダにし、ライブラリをその中身に置き換える（ADR-086）。外す曲があれば、フォルダを預かって`confirmReplace`を返す。選ばなかった場合は`null`。OSの音楽フォルダがなければ`NOT_FOUND`、`picked`で預けたフォルダがない・転送先デバイスのフォルダと重なるフォルダ（同じ・中・外側。ADR-140）は`VALIDATION`。音楽フォルダにした場合は`LibraryChanged`を送り、預けたフォルダを手放す |
| `confirm_music_folder_change`   | `backup: boolean`           | `MusicFolderChange`         | 預かっている音楽フォルダで、ライブラリを置き換える（既定のフォルダは、なければ作る）。`backup`なら、先に`backups/`へ書き出す（`before-music-folder-<日時>.muspicebackup`。3世代）。預かっていなければ`NOT_FOUND`。`LibraryChanged`を送る。置き換えた時は、保存してある再生キューを空にし、`ClearPlayQueue`を送る（#412）                                                                                                                                                                               |
| `cancel_music_folder_change`    | なし                        | `void`                      | 預かっている音楽フォルダを手放す                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `preview_music_folder_template` | `template`                  | `string[]`                  | 書式の例。最近追加したアルバム（アルバムアーティスト・アルバムごと）の最初の曲を、5曲まで書式に当てはめた、音楽フォルダからの場所（`/`区切り）。ライブラリが空なら`[]`。書式が読めない場合は`VALIDATION`                                                                                                                                                                                                                                                                                               |

選んだフォルダの扱い（`set_music_folder`・`confirm_music_folder_change`。`AppState::lock_library_scan`の中で行う。ADR-086）:

- 今の音楽フォルダ: 何もしない
- 新しいフォルダの外に曲がある: `set_music_folder`は何も変えずに`confirmReplace`を返す。`confirm_music_folder_change`は、（選ばれれば）バックアップを書き出してから、外の曲・ほかのライブラリフォルダの記録・通常のプレイリスト（と空になったプレイリストのフォルダ）を外して、新しいフォルダを音楽フォルダにする
- 外に曲がない: 確かめずに、ほかのライブラリフォルダの記録を外して、新しいフォルダを音楽フォルダにする（プレイリストは消さない）
- 音楽フォルダにする時、登録済みのライブラリフォルダなら印を付けるだけ（読み込み直さない）。それ以外は、空でもライブラリフォルダとして登録し、中の曲を`import_folder`と同じく読み込む（`ImportProgress`を送る。登録済みのファイルはスキップし、記録を残す）。直下の既知のアプリのフォルダは読み込まないフォルダに入れる
- 何かを消す前に、新しいフォルダを読めることを確かめる。選んだ後・確認を求めた後に見つからなくなったフォルダ（外れたドライブ・動かしたフォルダなど）は`NOT_FOUND`（既定のフォルダも、確認を求めた時にあったものは作り直さない。作るのは、確認を求めた時になかった場合だけ）、未登録のフォルダを走査できなければ`IO`で、どちらもライブラリを変えない（バックアップも書かない）。曲・プレイリスト・ほかのライブラリフォルダの削除と、新しいフォルダの登録・印は、1つのトランザクションで行い、曲の読み込みはその後に行う（読み込みが途中で失敗しても、新しいフォルダは音楽フォルダとして残り、再スキャンで続きを読み込める）
- ファイルは動かさない・消さない

#### 見つからない曲と、移動・改名されたファイルの対応付け（`track_relink.rs`）

再スキャンでファイルが見つからなくなった曲は、ライブラリから外さず「見つからない曲」（`missing_since`）として残す。お気に入り・再生回数・再生履歴・プレイリストへの登録は、そのまま残る（ADR-023）。

- 再スキャンの順序: （1）見つからなくなった曲を見つからない曲にし、ファイルが同じ場所に戻った曲を見つかる曲に戻す → （2）ライブラリにないファイルを読み込み、見つからない曲（ほかのライブラリフォルダの分・以前の再スキャンの分を含む）のどれかと同じ曲なら、新しい曲として登録せず、その曲のパスを付け替える（IDは変えない） → （3）スキャン日時を記録する
- 同じ曲とみなす条件: ファイルサイズが同じで、さらに「更新日時が同じ」か「タグの内容（タイトル・アーティスト・アルバム・トラック番号・ディスク番号）と長さが同じ」。候補が複数ある場合はファイル名が同じものに絞り、それでも1つに決まらなければ対応付けない（新しい曲として登録し、見つからない曲は残す）
- 結び付けた曲は、パス・ファイル名・ファイルの更新日時だけを変える（同じファイルのため、タグの内容は読み直さない）
- フォルダ自体が見つからない場合（`NOT_FOUND`）と、音楽ファイルが1件も見つからない場合（`missingSkipped`）は、見つからない曲にもしない（外付けドライブが外れている場合などに、全曲を見つからない曲にしないため）。読めなかったフォルダの中の曲も、ファイルがあるかを確かめられないため、見つからない曲にしない
- 読み飛ばす場所（隠しフォルダ・ゴミ箱・パッケージ・読み込まないフォルダ）の中にある、すでに登録されている曲は、比べる対象から外し、そのまま残す（見つからない曲にも、ライブラリから外しもしない。ファイルが変わっても読み直さない）。外すのは利用者の操作にする（読み込まないフォルダを足した時の確認か、曲ごとの「ライブラリから削除」）。読み込まないフォルダを一覧から外すと、再スキャンで再び比べる（ADR-062）
- 見つからない曲は一覧に残り（薄く表示する）、アルバム・アーティスト・ジャンルの曲数にも含める。再生キューには入れない（選んで再生しようとした場合は通知する）
- 見つからない曲を外すのは利用者の操作にする: 曲ごとの「ライブラリから削除」か、設定の「ライブラリ」の「見つからない曲を外す」・見つからない曲の画面の「ライブラリから外す...」（`remove_missing_tracks`）
- 見つからない曲は、見つからない曲の画面（`/library/missing`。サイドバーの「ライブラリ」に、見つからない曲がある時だけ出す）でまとめて見られ、曲の右クリックの「ファイルの場所を指定...」（`locate_track_file`）か、画面の「フォルダから探す...」（`find_missing_tracks_in_folder`）で結び付け直せる（ADR-117）

#### 変更の自動反映（`library_sync.rs`）

設定（`watchLibraryFolders`・`libraryScanIntervalMinutes`）に応じて、`rescan_library_folder`と同じ処理でライブラリフォルダを自動で再スキャンする（`LibraryScanProgress`は送らない）。

- 起動時: どちらかが有効なら、起動の5秒後に全フォルダを再スキャンする
- 定期: 設定した間隔ごとに全フォルダを再スキャンする（あわせて監視するフォルダを更新する）
- 監視: ファイルの変更の通知を3秒まとめ、変更のあったパスを含むフォルダだけを再スキャンする。OSが変更を取りこぼしたかもしれない時（`DebouncedEventBatch::Rescan`）は、どのパスが変わったか分からないため、すべてのライブラリフォルダと、ライブラリフォルダの外の曲を再スキャンする（ADR-171）。対象は音楽ファイル・フォルダの画像（`cover.jpg`など）と歌詞ファイル（`.lrc`）（ADR-192）・今あるフォルダ・なくなったパスのうちライブラリの曲を含むもの（なくなった一時ファイル・ほかの画像などでは再スキャンしない）。アプリのデータ（DB・ログなど）のフォルダの中の変更と、読み飛ばす場所（隠しフォルダ・ゴミ箱・パッケージ・そのフォルダの読み込まないフォルダ）の中の変更は無視する（ミュージックなど、ほかのアプリが書き込み続けるフォルダで、再スキャンを繰り返さないため）
- アプリ自身が書いた変更（タグ・評価・アルバムアート・音量の解析の書き込み、ファイルの整理の移動、音楽フォルダへのコピー、形式の変換の置き換え、ファイルごとの削除。整理・コピーで一緒に移す歌詞ファイルとフォルダの画像も）の通知も無視する（`own_writes.rs`）。書いた所（DBへの記録まで済ませる所）で、ファイルと書いた直後の大きさ・更新日時（消したファイルは、ないこと）を記録し、通知が届いた時に、ファイルが記録のままなら無視する。記録の後にほかのアプリが書き換えた場合は、無視しない。記録は60秒で消す。書き出すだけで登録しないファイル（形式の変換の書き出し）は記録しない（監視の再スキャンで取り込まれる）
  - 今あるフォルダの通知は、その下（中のフォルダを含む）の曲のファイル（音楽ファイル・CUEシート）がすべて記録のままなら無視する（ファイルの整理・音楽フォルダへのコピーが作ったフォルダ。ADR-132）。曲ではないファイル（画像・歌詞）は見ない。記録のない曲・読めない所・シンボリックリンクが1つでもあれば、再スキャンする
  - 再スキャンは、変更のあったパスの下だけでなく、フォルダ全体を対象にする（移動・改名されたファイルを、見つからない曲と対応付けるため。移動元と移動先の通知が、別々にまとまることがある）
- どのライブラリフォルダにも属さない曲も、起動時・定期の再スキャンで、`rescan_outside_tracks`と同じ処理で確かめる。監視では、それらの曲のフォルダを、中のフォルダを含めずに監視し、ライブラリフォルダの外の音楽ファイルの変更の通知で確かめる（ADR-084）
- 見つからないフォルダ（外付けドライブが外れているなど）は飛ばす。監視は、監視を始めた時点で見つかるフォルダだけが対象（フォルダの追加・削除・定期の再スキャンのときに更新する。監視を作れなかった場合も、そのときに作り直す）
- `save_settings`は、自動反映への反映（監視の開始）を待たずに返る。反映は、その時点で保存済みの設定を読む
- インポート・再スキャン・ライブラリフォルダの削除と場所の付け替え・読み込まないフォルダの追加とその中の曲の削除・音楽フォルダの設定は`AppState::lock_library_scan`で1つずつ行う（手動と自動が同じファイルを同時に登録しない。削除したフォルダ・除外したフォルダの曲を再スキャンが書き戻さない。フォルダを選ぶダイアログを開いている間は待たない）

#### CUEシート（`cue.rs`。ADR-123）

1つの音声ファイルとCUEシート（`.cue`）で持つアルバムを、曲ごとに登録する。対応するのは一覧と再生だけで、ファイルを書き換える操作には対応しない。

- フォルダの走査（インポート・再スキャン）で、`.cue`を集め、CUEシートが指す音声ファイルを、その曲の仮想のパス`{CUEシートのパス}#{2桁の曲番号}`（`/Music/Album/Album.cue#03`）に置き換える（`cue::expand`）。音声ファイルそのものは登録しない
  - 置き換えるのは、`FILE`の曲が2曲以上で、すべての曲に`INDEX 01`がある場合だけ。音声ファイルは、`FILE`の名前で探し、なければ同じフォルダの同じ名前（拡張子だけ違う。大文字と小文字は区別しない）のファイルが1つだけの時に使う。1つの音声ファイルを指すCUEシートが複数ある時は、名前の順で最初のもの
  - CUEシートは1MBまで。UTF-8でなければShift_JISとして読む（`m3u::decode`）。読めない行は飛ばす（曲番号の読めない`TRACK`の中の行も飛ばす）
  - 曲に分けるのは、曲の番号がどれも1〜99で、重なっていないCUEシートだけ（`CueSheet::is_expandable`。ADR-147）。番号を読めない`TRACK`（数ではない・大きすぎる）があるCUEシートも、曲に分けない。それ以外のCUEシートの音声ファイルは、ふつうのファイルのまま。位置（`mm:ss:ff`）は、あふれる値を読めない行として扱う。`REM DATE`の年は、1000〜9999だけを使う（タグの年と同じ）
- 曲の内容（`cue::build_track`）: タイトル・アーティスト・作曲者はCUEシートの曲の`TITLE`・`PERFORMER`・`SONGWRITER`（アーティストがなければシートの`PERFORMER`）。アルバム・アルバムアーティスト・ジャンル・年・ディスク番号は、シートの`TITLE`・`PERFORMER`・`REM GENRE`・`REM DATE`・`REM DISCNUMBER`で、ないものは音声ファイルのタグから補う。トラック番号はCUEシートの番号、長さは区切りから求める（最後の曲は、ファイルの長さまで）。大きさは音声ファイル全体の大きさ、形式・ビットレートなどは音声ファイルのもの
- 変更の判定（再スキャン・どのライブラリフォルダにも属さない曲の確認）: 大きさは音声ファイルの大きさ、更新日時は、CUEシートと音声ファイルの新しい方（`cue::file_state`）。どちらかがなければ、見つからない曲にする（取り込み・再スキャンで記録する更新日時も同じ。`library::get_file_modified_at`）。フォルダの監視は、`.cue`の変更でも再スキャンする
- 移動・改名の対応付け（再スキャン・取り込み・「フォルダから探す」。`track_relink`）: 同じCUEシートの曲は、どれも大きさと更新日時が同じため、更新日時で比べる時は、ファイル名（`Album.cue#03`。曲番号を含む）も同じものに限る（タグと長さが同じなら、ファイル名によらず対応付ける）。対応付けた時は、新しい音声ファイルと区切り（`cue_source`・`cue_start`・`cue_end`）も記録する（`repository::relink_track`）。ライブラリフォルダの場所の付け替えでは、`cue_source`も同じ接頭辞で付け替える。「ファイルの場所を指定」（`locate_track_file`）は、1つのファイルに結び付けられないため`VALIDATION`（右クリックの項目も無効）
- ファイルのコピー（音楽フォルダへのコピー）はしない（ライブラリフォルダの中の曲と同じく参照する）
- 再生: `playback_play`・`playback_set_next`は、`cue.source`を開いて`cue.start`〜`cue.end`だけを再生する（`TrackRegion`。下の「再生エンジン」）。Now Playingのアートワークも音声ファイルから読む
- ファイルを書き換える操作は、CUEシートの曲を含むと`VALIDATION`（`commands::reject_cue_tracks`・`repository::ensure_no_cue_tracks`）: `update_track_metadata`・`update_multiple_tracks_metadata`・`apply_metadata_changes`・`open_track_editor`・`set_album_art`・`remove_album_art`・`plan_conversion`・`convert_tracks`・`start_loudness_scan`・`plan_file_organize`・`organize_files`。フロントの右クリックのメニュー（曲の情報の編集・タグの一括ツール・ファイルの整理・形式の変換・音量の解析。アルバムのメニューの曲の情報の編集も）と、メニューバーの「曲の情報を編集」は、選んだ曲からCUEシートの曲を除いて実行し、除いた曲数を通知する（`#lib/utils/cueTracks`の`rewritableTracks`・`notifyCueTracksSkipped`。1曲混ざっただけで、選択の全部に使えなくしない。ADR-152）。選んだ曲がすべてCUEシートの曲の時は、項目を無効にして、メニューに理由（「CUEシートの曲では使えません」）を出す。右サイドバーの編集のボタンは無効にし、ツールチップに理由を出す。見つからない曲の「ファイルの場所」は、どの入口（右クリックのメニュー・メニューバーの「ファイルの場所を開く」・右サイドバーのパスの横のボタン）でも、場所を指定するダイアログになる（見つからないCUEシートの曲は、項目・ボタンは無効、メニューバーからは理由を通知する。`#lib/utils/trackActions`。ADR-154）。一覧の形式の列・曲の情報のパネルは、CUEシートの曲の形式に印を付ける（「FLAC（CUE）」。`trackCellText`）。曲の情報の編集画面で前後の曲へ移る時（`move_track_editor`）は、CUEシートの曲を飛ばす
- 評価（`set_rating`）は、DBだけに記録する（タグには書かない。再スキャンで読み直しても変えない）
- 対象から外すもの: デバイスへの転送・曲の解析（テンポ・キー）・音量の解析のまだの曲の数・歌詞（`get_track_lyrics`は`null`）・ライブラリのXMLとプレイリストのM3Uの書き出し（ほかのアプリが読めるファイルがない。CSVには、ライブラリの一覧として仮想のパスのまま書く）
- アルバムアート（`get_album_art`）は、音声ファイルから読む。「Finderで表示」（`show_in_folder`）は、CUEシートを選ぶ
- 「ファイルも削除」（`delete_tracks_with_files_command`）は、仮想のパスにファイルがないため、ライブラリから外すだけ（CUEシートと音声ファイルは残る）。ファイルが残るため、削除した曲として記録する（再スキャンで戻らない。ADR-141）。削除の画面は、CUEシートの曲だけを選んだ時は「ライブラリから削除」だけを出し、混ざっている時は、CUEシートの曲のファイルは消さないことを書く
- 一覧の合計の大きさ（`trackTotals`）は、同じ音声ファイルを1回だけ数える

### 転送先デバイス

| コマンド                     | 引数                   | 戻り値                  | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------------- | ---------------------- | ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_sync_devices`           | なし                   | `SyncDevice[]`          | 名前順。接続の確認と容量の取得のため、ファイルシステムにアクセスする                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `register_sync_device`       | なし                   | `SyncDevice \| null`    | Rust側でフォルダを選ぶダイアログを開き、選んだフォルダを登録する（選ばなかった場合は`null`）。名前はドライブの名前（`/Volumes/<名前>`・`/media/<ユーザー>/<名前>`・`/run/media/<ユーザー>/<名前>`の中の場合）かフォルダの名前で、決められなければ「デバイス」（英語の表示では「Device」）。フォルダに管理ファイルがなければ新しく作る。あれば、そのデバイスとして扱う（登録済みなら転送先を更新（そのデバイスの同期の実行中は`BUSY`）、未登録なら管理ファイルを引き継いで登録）。ライブラリフォルダと重なるフォルダは`VALIDATION`、フォルダがなければ`NOT_FOUND` |
| `update_sync_device`         | `deviceId`, `config`   | `SyncDevice`            | 名前と同期する対象と、配置の書式を更新する。見つからないプレイリスト・オートプレイリストは無視する。書式は前後の空白を除いて保存し、解釈できない書式は`VALIDATION`（何も変えない）。そのデバイスの同期の実行中は`BUSY`                                                                                                                                                                                                                                                                                                                                           |
| `relink_sync_device`         | `deviceId`             | `SyncDevice \| null`    | Rust側でフォルダを選ぶダイアログを開き、転送先をそのフォルダに変える（選ばなかった場合は`null`。デバイスが見つからなければ、ダイアログを開かずに`NOT_FOUND`）。別のデバイスの管理ファイルがあるフォルダは`VALIDATION`。管理ファイルがなければ、このデバイスの管理ファイルを作る。そのデバイスの同期の実行中は`BUSY`                                                                                                                                                                                                                                              |
| `remove_sync_device`         | `deviceId`             | `void`                  | 登録を解除する。デバイス上の曲と管理ファイルは消さない。そのデバイスの同期の実行中は`BUSY`                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `plan_device_sync`           | `deviceId`             | `DeviceSyncPlan`        | 差分を調べる（デバイスには書き込まない）。接続されていなければ`NOT_FOUND`、ライブラリの曲がデバイスのフォルダの中にあれば`VALIDATION`（ADR-140）                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `run_device_sync`            | `deviceId`             | `DeviceSyncResult`      | 同期する。`DeviceSyncProgress`を送る。他の同期が実行中なら`BUSY`、対象を選んでいない・空き容量が足りない・ライブラリの曲がデバイスのフォルダの中にある（ADR-140）場合は`VALIDATION`。ファイル単位の失敗は`errors`に入れて続け、デバイスが外れた場合は`UNAVAILABLE`で中止する                                                                                                                                                                                                                                                                                     |
| `cancel_device_sync`         | なし                   | `void`                  | 実行中の同期と、デバイス側のタグの確認・反映を中止する（コピー中のファイルの途中でも止める）                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `scan_device_tags`           | `deviceId`             | `DeviceTagScan`         | デバイス側で変えられて、ライブラリと違うタグを持つ曲を調べる（下の「デバイス側で変えられたタグ」。ADR-195）。`DeviceTagProgress`を送る。接続されていなければ`NOT_FOUND`、同期などの実行中は`BUSY`                                                                                                                                                                                                                                                                                                                                                                |
| `import_device_tags`         | `deviceId`, `trackIds` | `DeviceTagImportResult` | 選んだ曲のデバイス側のタグを、ライブラリのファイルへ反映する。曲ごとの失敗は`errors`に入れて続ける。`DeviceTagProgress`を送る。接続されていなければ`NOT_FOUND`、同期などの実行中は`BUSY`                                                                                                                                                                                                                                                                                                                                                                         |
| `get_sync_selection_summary` | `deviceId`             | `SyncSelectionSummary`  | 同期する内容の曲数と、ライブラリでのサイズの合計（`{ trackCount, totalBytes }`）。デバイスには触れず、ライブラリの記録から求める（接続されていなくても求められる。コピー済みかどうか・曲に添えるファイルは含めない。ADR-113）                                                                                                                                                                                                                                                                                                                                    |
| `eject_sync_device`          | `deviceId`             | `void`                  | デバイスのドライブを取り出す（macOS。`/usr/sbin/diskutil eject`）。転送先のフォルダが`/Volumes/<名前>`の下にない場合は`VALIDATION`、同期の実行中は`BUSY`、ドライブが見つからない場合と、転送先のフォルダの管理ファイルがこのデバイスのものでない場合（同じ名前の別のドライブが付いている。取り出す直前に確かめる。ADR-149）は`NOT_FOUND`、ほかのアプリがファイルを開いているなどで取り出せない場合は`UNAVAILABLE`（ADR-113）                                                                                                                                     |

転送先のフォルダは`register_sync_device`と`relink_sync_device`でRust側のダイアログから選び（WebViewからパスを受け取らない。ADR-065）、それ以外はデバイスのIDからDBで解決する。ライブラリフォルダとの重なりは、シンボリックリンクを解決したパスと、解決する前のパスの両方で比べる（どちらかで重なれば`VALIDATION`）。逆向き（デバイスのフォルダと重なる場所を、参照して取り込む・音楽フォルダにする・見つからない曲に結び付ける）も断る。前から重なっているライブラリのために、同期の前にも確かめ、ファイルがデバイスのフォルダの中にあるライブラリの曲が1つでもあれば、差分を調べずに`VALIDATION`にする（その曲のファイルを、古いコピーとして消したり、配置に合わせて動かしたりしないように。`commands/devices.rs`の`prepare_sync`。ADR-140）。

#### 同期する曲とプレイリスト

同期する内容は、「ライブラリの全曲」（`syncAll`）か「選んだプレイリスト」のどちらか一方（デバイスのページのラジオボタン。ADR-135）。

- 曲: `syncAll`ならライブラリの全曲（件数の上限なし。`repository::find_transfer_tracks`）、そうでなければ選んだプレイリスト・オートプレイリストの曲（複数のプレイリストにある曲は1回だけコピーする）。オートプレイリストは、同期する時に条件に合う曲（ADR-042）。CUEシートの曲は転送しない（曲の範囲を切り出す仕組みがない。ADR-123）
- プレイリスト: `syncAll`ならすべてのプレイリスト・オートプレイリスト、そうでなければ選んだプレイリスト・オートプレイリストを、デバイスのフォルダの直下の`Playlists`フォルダに`プレイリスト名.m3u8`（拡張M3U・UTF-8・改行はCRLF）で書き出す（`device_sync::PLAYLISTS_DIR`。ADR-135）。デバイスの`playlistFormat`が`m3u`なら、中身は同じまま拡張子を`.m3u`にする（`.m3u`だけを読む機器のため。形式を変えると、次の同期で古いファイルを消して書き直す。ADR-138）。曲のパスはプレイリストのファイルからの相対パス（区切りは`/`。`../Music/アーティスト/...`）で、デバイスにある曲だけを曲順どおりに書く

#### デバイス上の配置（`device_sync.rs`）

- 曲は必ず、デバイスのフォルダの直下の`Music`フォルダの中に置く（`device_sync::MUSIC_DIR`。ADR-135）。`Music`フォルダの中の配置は、デバイスごとの配置の書式（`pathTemplate`）で、タグから決める（ADR-111）。書き方・値のない項目（`Unknown Artist` / `Unknown Album`など、表示の言語によらず固定。タイトルは元のファイル名）は、ファイルの整理と同じ（`file_organize::Template`）。書式の基準は`Music`フォルダで、`/`のない書式は`Music`フォルダの直下に置く。拡張子は、元のファイルの拡張子を小文字にしたもの
  - `Music`フォルダを使う前の版でデバイスのフォルダの直下にコピーした曲は、次の同期で`Music`フォルダの中へ名前を変えて移す（下の「配置が変わった」に当たる。コピーし直さない）。直下に書き出したプレイリストは削除し、`Playlists`フォルダに書き直す
  - 新しく登録するデバイスの既定は`%albumartist%/%album%/[%disc%-]%track% %title%`（`device::DEFAULT_DEVICE_TEMPLATE`。音楽フォルダの既定の書式と同じ。アルバムアーティストで分け、アルバムアーティストのないコンピレーションは`Various Artists`）
  - デバイスのページで書式を変えて「書式を適用」で保存すると、次の同期で、コピー済みの曲の名前を変える（元のファイルは変わらないため、下の「配置が変わった」に当たる。コピーし直さない）
  - 曲は、アルバムをまとめたアーティスト（`repository::ALBUM_ARTIST`）→ アルバム → アルバムの中の順にコピーする（コンピレーションの曲も、アルバムの曲順に続けて書き込む）
- フォルダ名・ファイル名は、NFCにそろえる、FAT32・exFAT・Windowsで使えない文字（`<>:"/\|?*`と制御文字）を`_`にする、先頭のドットと前後の空白・末尾のドットを除く、80文字かつ200バイトで切り詰める、Windowsで使えない名前（`CON`など）には`_`を付ける
- パスは大文字・小文字を区別せずに比べる。同じパスになる曲には連番（` (2)`）を付ける
- 一度決めたパスは管理ファイルに記録し、タグ・書式が変わらない限り変えない（連番の付いたパスも、そのまま使い続ける）

#### 差分の計算（`device_sync::plan_sync`）

| 状態                                                           | 処理                                                               |
| -------------------------------------------------------------- | ------------------------------------------------------------------ |
| 記録がない曲                                                   | コピー                                                             |
| 記録がなく、同じ場所に同じサイズのファイルがある               | コピー済みとして記録する（対象から外れた曲の記録なら、付け替える） |
| 記録があり、元のファイルが変わった（サイズか更新日時）         | 同じ場所にコピーし直す                                             |
| 記録があり、デバイス上のファイルがない・サイズが違う           | 同じ場所にコピーし直す                                             |
| 記録があり、タグが変わって配置が変わった（元のファイルは同じ） | デバイス上で名前を変える                                           |
| 記録があり、配置も元のファイルも変わった                       | 古いファイルを削除し、新しい場所にコピー                           |
| 記録があり、元のファイルが見つからない                         | そのまま残す（`missingSourceCount`に数える）                       |
| 記録があるが、対象から外れた（トラックが削除された場合を含む） | `removeUnselected`なら削除、そうでなければ残す                     |

- 元のファイルが変わったかは、コピーを始める前に読んだサイズ・更新日時（管理ファイルの記録）と、今のファイルを比べて判定する。デバイス側の更新日時は見ない（デバイス側で変えられたタグを探す時だけに使う。ADR-195）。サイズが同じで更新日時がちょうど1時間（±2秒）ずれた場合は、夏時間の切り替えによるずれとみなす
- コピー・変換の途中で元のファイルが書き換えられた曲は、次の同期でコピーし直す（コピーの後の状態を記録すると、前の内容のまま「コピー済み」になる）
- 同期とタグの反映（`import_device_tags`）の間は、そのデバイスの設定の変更・転送先の変更・登録の解除を`BUSY`で断る（`DeviceSyncState::ensure_not_syncing`。DBのロックの中で確かめる）。タグの確認（`scan_device_tags`）の間は断らない
- タグ・評価の編集はファイルへ書き込まれるため（ADR-019）、編集した曲は「元のファイルが変わった」としてコピーし直す。デバイス上で名前を変えるのは、元のファイルが変わらずに配置だけが変わった場合に限られる
- 削除・上書きするのは、管理ファイルに記録のあるファイルだけ。記録のないファイルがある場所は避ける（連番を付ける）
- プレイリストのファイルは毎回書き直す。名前を変えたプレイリストは古いファイルを消す。対象から外れたプレイリストのファイルは、`removeUnselected`なら削除する

#### デバイス側で変えられたタグ（`device_tags.rs`・`commands/device_tags.rs`。ADR-195）

同期の確認の画面（`DeviceSyncDialog`）が、差分の計算の後に`scan_device_tags`で調べて一覧に出し、チェックした曲だけを、`run_device_sync`の前に`import_device_tags`でライブラリへ反映する。音声とアルバムアートは変えない。

タグを読んで比べるのは、管理ファイルに記録のある曲（同期する内容から外れた曲を含む）のうち、次の曲だけ。

| デバイス上のファイル（記録との比較） | ライブラリのファイル（記録との比較） | 扱い                                                                         |
| ------------------------------------ | ------------------------------------ | ---------------------------------------------------------------------------- |
| サイズか更新日時が違う               | どちらでも                           | 読んで比べる（ライブラリの側も変わっていれば、`libraryChanged`の印を付ける） |
| サイズも更新日時も同じ               | どちらでも                           | 読まない                                                                     |
| サイズが同じで、更新日時の記録がない | 変わっていない                       | 読んで比べる                                                                 |
| サイズが同じで、更新日時の記録がない | 変わった                             | 読まない（ライブラリの側の変更として、同期で送る）                           |

- 更新日時は、2秒以内の違いと、ちょうど1時間（±2秒）のずれを、同じとみなす（`library_folder::is_same_modified_at`）
- 読んで同じだった曲は、デバイス上の更新日時を管理ファイルに記録して、次からは読まない
- 比べるのは、編集画面で扱うタグ（`TagField`）と評価。前後の空白だけの違いと、空の値・番号の`0`（総数だけを持つ曲で読める）の違いは、違いとしない。どちらかのファイルの形式のタグに書けない項目は、比べない（AACに変換してコピーした曲で、変換先に書けなかった項目を「デバイス側で消された」としない）
- 反映では、違う項目だけをデバイスの値にする。デバイスに値のない項目は、取り除く。編集画面で保存できない値（長すぎるなど）の曲は、何も書かずに失敗にする。書いたファイルを読み直して、DBに記録する
- 反映した曲は、タグが同じになったため、音声をコピーし直さない（管理ファイルの記録を、反映した後のライブラリのファイルと、今のデバイス上のファイルに合わせる）。ライブラリの側も変わっていた曲は、タグ以外（画像など）も違うかもしれないため、記録を変えずに、同期でコピーし直す
- 反映できなかった曲がある・中止した時は、画面は同期へ進まない（同期が、デバイス側の変更を上書きしうるため）。差分と残りの違いを調べ直して、理由を出す

#### 曲に添えるファイル（`device_sync::plan_extras`。ADR-112）

デバイスの設定`copyExtras`（既定はオン）がオンの時は、同期する曲に添えて、歌詞ファイルとフォルダの画像もコピーする。

- 対象: 曲と同じフォルダにある、同じ名前の歌詞ファイル（`.lrc`。拡張子の大文字と小文字は区別しない。`get_track_lyrics`が読むもの）と、フォルダの画像（アルバムアートの表示と同じものを選ぶ。名前の優先順に試し、10MB以下で中身がJPEGかPNGのもののうち最初の1つ）。元のファイルが見つからない曲には添えない。歌詞ファイルは1MBまで（歌詞として読む大きさ）。シンボリックリンクの歌詞ファイル・画像は添えない（リンク先の中身を、デバイスへ書き出さない。ADR-149）
- 置く場所: 歌詞ファイルは、デバイス上の曲と同じ名前（拡張子は`.lrc`。連番の付いた曲は連番も同じ）。フォルダの画像は、デバイス上の曲のフォルダに、元と同じ名前で置く（`Music`フォルダ・デバイスのフォルダの直下の曲には置かない）。同じ場所になる画像（同じフォルダの曲）は、曲順で最初の曲のものを使う
- 記録があり、元のファイルが同じで変わっておらず（サイズ・更新日時。曲と同じく夏時間のずれを許す）、デバイス上にもある: そのまま残す。変わった・ない: 同じ場所にコピーし直す
- 記録がない: デバイス上になければコピーする。同じサイズのファイルがあれば、コピー済みとして記録する。違うファイルがあれば、置かない（上書きしない。連番も付けない）
- 記録があるが、置く場所でなくなった（曲の場所が変わった・元のファイルがなくなった・オフにした）: 削除する。ただし、元のファイルが見つからない曲・対象から外れて残す曲の、歌詞ファイル（名前が同じ）と画像（同じフォルダ）は残す
- 曲の名前を変える時（配置の変更）は、添えたファイルの名前は変えず、古い場所のものを削除して、新しい場所へコピーする

#### 転送する時の変換（ADR-118）

デバイスの設定`transcode`で、曲をAACに変換してからコピーできる（macOSだけ。形式の変換と同じく、再生エンジンでデコードして`afconvert`でエンコードする。ADR-054）。

- 条件: `lossless`は可逆の形式の曲（拡張子で決める。`.m4a`・`.ogg`は中のコーデックを読む。`transcode::is_lossless_source`）、`aboveBitrate`は可逆の形式の曲と、ライブラリに記録したビットレートが`bitrateKbps`より高い曲。`bitrateKbps`は128・192・256・320（`AAC_BITRATES_KBPS`。ほかは`VALIDATION`）。変換できない環境では、`off`以外は`VALIDATION`で、保存してある設定があっても変換しない
- 配置: 拡張子を`.m4a`にする（書式は同じ）
- 差分: 管理ファイルに、変換の設定（`transcode`。`aac-256`など）とデバイス上のサイズ（`deviceSize`）を記録し、元のファイルのサイズ・更新日時に加えて、変換の設定も同じ時だけそのまま残す。設定を変えた曲はコピーし直す（拡張子が変わる場合は、新しい場所にコピー（変換）できてから古いファイルを削除する（`CopyOp::replaces`）。変換に失敗した・中止した時に、デバイスに曲がなくならないようにするため。名前の変更にはしない）。記録のない同じ名前のファイルは、変換した曲か分からないため、コピー済みとして扱わない
- 容量: 変換する曲のデバイス上のサイズは、ビットレート×長さに256KiB（タグ・アルバムアートの分）を足した見積もり（長さが分からない曲は元のサイズ）。埋め込みの画像が大きい曲などで見積もりより大きくなり、変換の途中でデバイスの空き容量がなくなった（16MiB未満）場合は、普通のコピーと同じく、コピーを打ち切る
- 実行: デバイスの同じフォルダの一時的な名前（`.<UUID>.converting.m4a`）に変換し、タグ・評価・ゲイン・アルバムアートを写してから置き換える（`transcode::convert_file`）。デコードした音声の一時ファイルは、Macの一時フォルダ（`muspice-device-sync`）に置く。異常終了で残った一時的なファイルは、変換のある同期の始めに消す（デバイスは、変換した曲を置くフォルダの`.<UUID>.converting.m4a`。Macは、最後に書かれてから1時間より古い`<UUID>.caf`）。変換した曲はキャッシュしない（管理ファイルの記録で、変わっていない曲は変換し直さない）。進捗（`DeviceSyncProgress.converting`）で、変換している曲を知らせる
- 同期する内容の見通し（`get_sync_selection_summary`）は、変換を考えず、ライブラリでのサイズの合計のまま

#### 同期の実行（`device_transfer::execute_plan`）

- 順序は「削除（曲・曲に添えるファイル） → リネーム → コピー（曲 → 曲に添えるファイル） → プレイリスト」。空になったフォルダ（`Music`・`Playlists`フォルダを含む）は削除する（`.DS_Store`・`Thumbs.db`・`desktop.ini`だけが残るフォルダも、空とみなす。ファイルの整理と同じ`file_organize::remove_empty_folders`）。`Playlists`フォルダは、書き出す時になければ作る。中止された場合と、デバイスの容量が足りなくなった場合は、曲に添えるファイルをコピーしない
- コピーは別名（`.<UUID>.copying.part`。`copy_temp`）に書き、ディスクへ書き出してから（`sync_all`）置き換える（変換した曲も同じ。取り出さずに外した時に、記録はあるのに中身の欠けた曲を残さない。ADR-149）。前の同期が異常終了して残った別名のファイルは、同期の始めに、書き込むフォルダから消す。アルバムの曲順にコピーする
- 管理ファイルは、削除・リネームの後、50曲コピーするごと、変換した曲は1曲ごと、最後に保存する（別名で書いてから置き換える）。変換した曲は、記録がないと次の同期で引き継げず（変換後のサイズが分からない）、別の名前でもう一度変換するため
- 中止された場合と、デバイスの容量が足りなくなった場合は、プレイリストを書き出さずに終わる（コピー済みの曲は記録する）。最終同期の日時は、中止されなかった場合だけ記録する
- 空き容量は、同期の途中でいちばん多く使う時の、今より増える分（`SyncPlan::required_bytes`）に1MiBを足して判定する。削除で空く分は始めに、上書き・置き換えで空く分は、その曲のコピーが済んだ後に引く（ADR-149）

#### デバイス側の管理ファイル（`device_manifest.rs`）

転送先のフォルダの`.muspice/manifest.json`。

```json
{
  "version": 1,
  "deviceId": "（UUID）",
  "files": [
    {
      "path": "Music/Artist/Album/01 Title.flac",
      "trackId": "（UUID）",
      "size": 12345678,
      "modifiedAt": 1700000000,
      "deviceModifiedAt": 1700000100
    }
  ],
  "playlists": [{ "path": "Playlists/通勤.m3u8", "playlistId": "（UUID）" }],
  "extras": [
    {
      "path": "Music/Artist/Album/01 Title.lrc",
      "source": "/Users/me/Music/Album/01 Title.lrc",
      "size": 1234,
      "modifiedAt": 1700000000
    }
  ]
}
```

- `extras`は、曲に添えてコピーしたファイル（ADR-112）。`source`はコピー元のファイルのパス。項目を足す前の版は、この項目を読まずに管理ファイルを書き直すため、その版で同期すると記録がなくなる（添えたファイルは記録のないファイルとして残り、次の同期で同じサイズならコピー済みとして記録し直す）

- `path`はデバイスのフォルダからの相対パス（区切りは`/`）。`size` / `modifiedAt`はコピーした時点の元のファイルのもの
- 変換してコピーした曲（ADR-118）は、`deviceSize`（デバイス上のサイズ）と`transcode`（変換の設定。`aac-256`など）も持つ。変換していない曲は、`transcode`を持たない（`deviceSize`は、デバイス側のタグを反映して、元のファイルとサイズが違うままにした曲も持つ。ADR-195）。項目を足す前の版は、この項目を読まずに書き直すため、その版で同期すると、変換した曲はサイズが合わず、元のファイルでコピーし直される
- `deviceModifiedAt`は、デバイス上のファイルの、コピーした直後（または、タグがライブラリと同じことを確かめた時）の更新日時。デバイス側でタグが変えられたかを、ファイルを読まずに見分けるために使う（ADR-195）。記録のないファイルを引き継いだ場合などは持たない
- 読むときに、フォルダの外を指すパス（空の要素・`.`・`..`・絶対パス・`\`や`:`を含むもの・`.muspice`の中）の記録は無視する。壊れている場合は`IO`、`version`が新しい場合は`VALIDATION`でエラーにする（空として扱わない）
- 読むのは、通常のファイルで、64MBまでのものだけ。リンクをたどらず、待たずに開き（`O_NOFOLLOW`・`O_NONBLOCK`）、開いたファイルそのものの種類と大きさを確かめる（確かめてから開くまでの間に、差し替えられたものを読まない）（シンボリックリンク・フォルダ・名前付きパイプなどと、大きすぎるファイルは、同期では`IO`、接続の判定（`read_device_id`）では「接続していない」になる。接続の判定は、登録したデバイスのフォルダを数秒おきに読むため。ADR-149）

### 設定

| コマンド               | 引数                     | 戻り値                 | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ---------------------- | ------------------------ | ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_settings`         | なし                     | `Settings`             | `settings.json`がない・壊れている場合は既定値                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `save_settings`        | `settings: Settings`     | `void`                 | アクセントカラーは`#rrggbb`、クロスフェードは0〜12秒、プリアンプは-12〜12 dB、再スキャンの間隔は選択肢の値、音楽フォルダの書式は解釈できる書式。保存後に`SettingsChanged`イベントを送り、ライブラリフォルダの自動反映と、再生エンジン（出力デバイス・音量の正規化・クロスフェード）に設定を反映する                                                                                                                                                                              |
| `get_global_shortcuts` | なし                     | `GlobalShortcutInfo[]` | すべての操作の、グローバルホットキーの割り当てと、OSに登録できているか（`{ action, keys: string[], shortcut: string \| null, registered: boolean }`。`keys`は表示用の名前（`Control`・`Option`・`P`など。割り当てがなければ空）、`shortcut`は割り当ての文字列）。保存した設定`globalShortcuts`がオフの間・割り当てのない操作は`registered: false`。オンでも、ほかのアプリが使っている組み合わせは登録できないことがある。設定を保存して割り当てが変わると、登録し直す（ADR-122） |
| `set_mini_player`      | `enabled`, `alwaysOnTop` | `void`                 | メインウィンドウを、ミニプレーヤーの大きさ（420×150）と通常の大きさで切り替える（画面の切り替えはフロントエンドが行う）。ミニプレーヤーの間は、大きさを変えられず、`alwaysOnTop`なら常に手前に表示する。ミニプレーヤーの間に`enabled: true`で呼ぶと、`alwaysOnTop`だけを変える。小さくする前の大きさ・位置は`mini-player.json`にも記録し、ミニプレーヤーのまま終了した場合は、次の起動時に元へ戻す                                                                               |

`Settings`: `{ language: 'ja' \| 'en', startupPage: 'lastOpened' \| 'songs', theme: 'dark' \| 'light' \| 'system', accentColor: string, volumeNormalizationEnabled: boolean, volumeNormalization: 'track' \| 'album' \| 'auto', normalizationPreampDb: number, normalizationUntaggedPreampDb: number, normalizationPreventClipping: boolean, gaplessPlayback: boolean, resumeLongTracks: boolean, crossfadeEnabled: boolean, crossfadeSeconds: number, crossfadeSkipAlbumTracks: boolean, crossfeedEnabled: boolean, crossfeedLevel: 'weak' \| 'medium' \| 'strong', outputDeviceId: string \| null, watchLibraryFolders: boolean, libraryScanIntervalMinutes: number, hiddenSidebarItems: SidebarItem[], autoDj: boolean, autoDjPlaylistId: string \| null, aiShuffleMode: 'similar' \| 'frequentlyPlayed' \| 'rarelyPlayed', stayInMenuBar: boolean, globalShortcuts: boolean, globalShortcutKeys: { action, shortcut }[], notifyTrackChange: boolean, musicFolderTemplate: string, copyToMusicFolder: boolean, keepMusicFolderOrganized: boolean, autoBackup: boolean }`（`SidebarItem`は`'songs' \| 'albums' \| 'artists' \| 'genres' \| 'composers' \| 'folders' \| 'years' \| 'favorites' \| 'recentlyAdded' \| 'playHistory' \| 'mostPlayed' \| 'duplicates'`。`hiddenSidebarItems`は、サイドバーに出さない項目。ファイルを読む時は、知らない項目と重複を除く）。`autoDj`はAuto DJ（再生キューの最後の曲になったら、曲を足して再生を続ける）、`autoDjPlaylistId`は曲を選ぶプレイリスト（`null`はライブラリ全体。UUIDの形だけを確かめ、プレイリストがあるかどうかは確かめない）。`aiShuffleMode`はAIシャッフルの選び方（既定は`similar`。設定画面の「AI機能」。ADR-104）。`stayInMenuBar`はメニューバー（トレイ）への常駐（アイコンを出し、ウィンドウを閉じても再生を続ける）、`globalShortcuts`はグローバルホットキー、`globalShortcutKeys`はその割り当て（操作（`toggle`・`next`・`previous`・`volumeUp`・`volumeDown`・`toggleMute`）ごとに1つまで。`shortcut`は`control+alt+KeyP`の形（修飾キーは`shift`・`control`・`alt`・`super`、キーは`KeyboardEvent.code`の名前）。Control・Alt・Superのどれかを含まない組み合わせ・同じ操作・同じ組み合わせの重なりは`VALIDATION`。既定は再生 / 一時停止・次の曲・前の曲の3つ。ADR-122）、`notifyTrackChange`は曲が変わった時のOSの通知（ADR-046）。`resumeLongTracks`は、長い曲（20分以上の曲と`.m4b`）を前に止めた位置から再生するか（既定はオン。設定画面の「再生」。ADR-188）。`volumeNormalizationEnabled`は音量の正規化（リプレイゲイン）のオン・オフ、`volumeNormalization`は補正に使うゲインの単位（オフの間も覚える。ADR-108）。`normalizationPreampDb`は、音量の正規化のプリアンプ（dB。ゲインのある曲の音量を、まとめて上げ下げする。-12〜12の整数。ADR-053）。`volumeNormalization`の`auto`は、シャッフルモードの間はトラック単位、それ以外はアルバム単位。`normalizationUntaggedPreampDb`は、ゲインのタグがない曲にかける音量の変化（dB。-12〜12の整数）、`normalizationPreventClipping`は、ピークがフルスケールを超えない倍率に抑えるか（ADR-100）。`musicFolderTemplate`は音楽フォルダの書式（音楽フォルダへ曲を置く時の、フォルダとファイルの名前の付け方。ファイルの整理と同じ書き方。保存する時に解釈できなければ`VALIDATION`。ファイルを読む時に解釈できなければ、この項目だけ既定に戻す。ADR-068）。`copyToMusicFolder`は、取り込む曲を音楽フォルダへコピーするか（音楽フォルダが未設定の時は効かない。フォルダの取り込みは、参照かコピーかを毎回選ぶ。ADR-069）。`keepMusicFolderOrganized`は、このアプリでタグを保存した音楽フォルダの曲を、書式どおりの場所へ移し直すか（ADR-071。ほかのアプリがパスで参照していると見つからなくなるため、既定はオフ）。`autoBackup`は、ライブラリのデータを1日に1回、アプリのデータのフォルダへ自動でバックアップするか（下の「バックアップと復元」。ADR-073）。既定値は`ja`・`lastOpened`・`dark`・`#3b82f6`・`false`・`auto`・`0`・`0`・`true`・`true`・`false`・`5`・`true`・`false`・`medium`・`null`・`true`・`0`・`[]`・`false`・`null`・`similar`・`false`・`false`・既定の3つの割り当て・`false`・`%albumartist%/%album%/[%disc%-]%track% %title%`（ディスク番号がないと、2枚組の同じ番号の曲が衝突するため。1枚もののアルバムでも、ディスク番号のタグがあれば`1-01`になる）・`true`・`false`・`true`。`crossfadeSeconds`は1〜12（整数。オフは`crossfadeEnabled`で表し、オフの間も秒数を覚える。ADR-099）、`crossfadeSkipAlbumTracks`は、同じアルバムの続きの曲ではクロスフェードせずに切れ目なく続けるか（ADR-101）、`crossfeedEnabled`・`crossfeedLevel`は、クロスフィードのオン・オフと強さ（オフの間も強さを覚える。ADR-102）、`libraryScanIntervalMinutes`は0（しない）・15・30・60・360のいずれか、`outputDeviceId`は`get_output_devices`が返すID（`null`はOSの既定のデバイス。空文字・512バイトを超える値は不可）で、それ以外は`VALIDATION`。`outputDeviceId`のデバイスが接続されていない間は、既定のデバイスで再生する（設定は変えない）。知らない項目（今はない項目・新しい版が足した項目）は無視する。リプレイゲイン（`volumeNormalizationEnabled`・`volumeNormalization`・`normalizationPreampDb`・`normalizationUntaggedPreampDb`・`normalizationPreventClipping`）・`gaplessPlayback`・クロスフェード・クロスフィードは、右サイドバーのサウンドのパネルで変え、変えた時点で保存する（設定ウィンドウには項目がない。ADR-099）。ファイルにない項目は既定値で補う（項目を追加しても古いファイルを読める）。読めない値（新しい版が保存した選択肢（`"theme": "oled"`など）・範囲の外の値）は、その項目だけを既定値に戻す（設定の全体を既定値に戻さない）。`settings.json`は、一時ファイルに書いてディスクへ書き出してから置き換える（停電・強制終了の直後に空のファイルが残らない。`atomic_file::replace_file`。再生状態の`playback-state.json`・デバイスの管理ファイルも同じ）。

### 起動時のDBの開き方と知らせ（`startup.rs`）

起動時（`lib.rs`の`setup`）に、アプリのデータのフォルダの`muspice.db`を開く。開けない時も、アプリを落とさない（ADR-088）。

| コマンド                 | 引数      | 戻り値            | 備考                                                                                                                                                                                                                      |
| ------------------------ | --------- | ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `take_startup_notices`   | なし      | `StartupNotice[]` | 起動の途中で起きた、画面で知らせる問題を受け取る（受け取った分は、手放す）。メインウィンドウが、起動した時に1回呼ぶ                                                                                                       |
| `set_window_close_guard` | `unsaved` | `void`            | 呼んだウィンドウ（編集画面・設定）に、保存していない変更があるかを知らせる。ある間は、閉じるボタン・⌘Wで閉じずに`WindowCloseBlocked`を送り、アプリを終了する前にも確かめる（ADR-193）。ほかのウィンドウからは`VALIDATION` |

`StartupNotice`: `{ kind: 'databaseQuarantined', quarantinedPath, hasBackups }`（DBを開けなかったため、別の名前で残して、空のライブラリで起動した。`hasBackups`は、アプリの`backups/`にバックアップがあるか） | `{ kind: 'restoreFailed', detail }`（用意してあった復元を当てられなかった。ライブラリは復元の前のまま）。

- **表の作りの版**: 表を作った後に、`app_meta`の`schema_version`へ`db::DB_SCHEMA_VERSION`（現在は4）を記録する。前の版のアプリが、そのDBを正しく扱えなくなる変更をした時に上げる。リリースの前は移行を持たないため、列・表を足す時も、表を最終の形で書き直して上げる（ADR-129。4は、転送先デバイスのプレイリストの形式を足した時。ADR-138）。記録が今の版より新しいDBは、表を作る前に断る（`DbOpenError::NewerSchema`。何も書き換えない）。全文検索の表の版（`PRAGMA user_version`）とは別に持つ
- **リリースの前の版のDB**: リリースの前は移行を持たない（表の作りを変えたら、`db::schema_sql`を最終の形のまま書き直して版を上げる。ADR-129）。`tracks`の表があり、版の記録が今の版と違う（古い・記録がない）DBは、表を作る前に断り（`DbOpenError::OlderSchema`）、壊れているDBと同じく別の名前で残す
- **壊れている・リリースの前の版のDB**: 同じフォルダの`muspice-unreadable-<日時>.db`に名前を変えて残し（SQLiteの一時ファイル`-journal`・`-wal`・`-shm`も一緒に動かす。動かせなければ消す）、新しいDBを作って起動する。`StartupNotice`の`databaseQuarantined`を預かり、フロント（`startupNotices.ts`）が、起動した時にOSのダイアログで知らせる（残した場所と、設定の「バックアップ」からの復元の案内。黙って復元はしない）。空のライブラリは、自動のバックアップを作らない（古い世代を押し出さない）
- **起動を続けられない場合**: 新しい版のアプリが作ったDBと、環境の問題（SQLiteの`BUSY`・`LOCKED`・`CANTOPEN`・`PERM`・`READONLY`・`FULL`・`IOERR`・`NOMEM`など。DBを残しても直らない）で開けないDB、アプリのデータのフォルダを用意できない場合は、DBに触らない。`setup`を途中でやめ（この後の管理状態を置かないため、画面のコマンドは動かない）、メインウィンドウには何も読み込ませずに（`about:blank`）、理由とデータ・ログの場所を書いたダイアログ（Rust側。メインウィンドウに付くシート。言語は`settings.json`から読む）を出し、閉じたら終了する（終了コード1）
- **用意してあった復元の失敗**: `backup::apply_staged_restore`が失敗したら、`restoreFailed`を預かって、起動を続ける（ライブラリは復元の前のまま。用意は残り、次の起動でもう一度試す）。用意のフォルダを消せなかっただけの場合は、復元できているため、失敗にしない

### バックアップと復元（`backup.rs`・`commands/backup.rs`）

ライブラリのデータ（DB）と設定を1つのファイルに保存し、そこから復元する（ADR-073）。お気に入り・再生回数・再生履歴・プレイリスト・追加日など、DBにだけある情報を守り、別のMacへ移すために使う（曲のファイルは含まない）。設定の「ライブラリ」に置く。

| コマンド                 | 引数 | 戻り値                | 備考                                                                                                                                                                                                                                                                                                             |
| ------------------------ | ---- | --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `export_library_backup`  | なし | `BackupSaved \| null` | Rust側の保存のダイアログ（呼び出したウィンドウの上）で選んだファイルへ保存する（拡張子がなければ`.muspicebackup`を付ける。付けた名前のファイルがあれば、ダイアログで上書きを確かめていないため`VALIDATION`）。選ばなかった場合は`null`                                                                           |
| `plan_library_restore`   | なし | `RestorePlan \| null` | Rust側のダイアログ（アプリのバックアップのフォルダを開いた状態）で選んだファイルを調べ、復元できるか（`ready`。作った日時・曲・プレイリスト・ライブラリフォルダの数・設定を含むか）か、できない理由（`notBackup`・`damaged`・`newerFormat`）を返す。復元できるファイルはRust側が預かる。選ばなかった場合は`null` |
| `restore_library_backup` | なし | `void`                | 預かっているファイルから復元し、アプリを再起動する（下を参照）。預かっていなければ`NOT_FOUND`                                                                                                                                                                                                                    |
| `cancel_library_restore` | なし | `void`                | 預かっている復元するファイルを手放す                                                                                                                                                                                                                                                                             |

`BackupSaved`: `{ path, trackCount, playlistCount }`。`RestorePlan`: `{ kind: 'ready', fileName, createdAt: string | null, trackCount, playlistCount, libraryFolderCount, includesSettings }` | `{ kind: 'notBackup' | 'damaged' | 'newerFormat', fileName }`。

- バックアップのファイルは、DBを`VACUUM INTO`で写したSQLiteのファイルに、`backup_meta`の表（`key`・`value`。`format_version`・`created_at`・`app_version`・`settings`（`settings.json`と同じJSON））を足したもの。写す間はDBのロックを持つ（書き込みと重ならない）。書き終えるまでは別の名前で書き、置き換える
- 新しい版のアプリのDB（`app_meta`の`schema_version`が、今の版より新しい）は、バックアップの形式の版が新しいものと同じく、`newerFormat`にして復元しない（復元しても、起動時に開けない。ADR-088）。リリースの前の版のDB（版の記録が古い・ない）は、移行しないため`notBackup`にする（ADR-129）
- 復元できるファイル: Muspiceのバックアップと、DBのファイルそのもの（Time Machineから取り出した`muspice.db`など。`tracks`・`playlists`・`library_folders`の表があるもの。設定は含まない）。ビューのあるファイル（アプリはビューを作らない）は`notBackup`（ADR-194）、`PRAGMA quick_check`が通らないファイルは`damaged`、形式の版がこのアプリより新しいものは`newerFormat`
- 復元: `lock_library_scan`の中で、復元するDB（`VACUUM INTO`で写し、`backup_meta`とトリガーを除く。アプリのトリガーは、DBを開いた時に作り直す。ADR-194）と設定を`restore/`へ用意し、今のDBと設定をアプリのデータの`backups/`へ退避してから（`before-restore-日時.muspicebackup`。新しい3件を残す）、再起動を求める（`AppHandle::request_restart`）。用意を先に行うのは、退避の後の世代の整理が、復元の元に選んだ、いちばん古い「復元前の退避」を消すため（先に退避すると、元のファイルがなくなって復元できない）。退避できなかった場合は、用意した復元を捨てる（今のデータを残さずに置き換えない。`commands/backup.rs`の`stage_restore_keeping_current`）。次の起動で、DBと設定を開く前に置き換える（設定を先に、DBを最後に置き換える。用意したDBがあることを当てる印にしているため、設定を置き換えた後に落ちても、次の起動でDBを置き換える。前のDBのジャーナルは消す。用意が途中で終わっていれば当てない）。DBの表の作りは、今の版と同じ版のものだけを受け付ける（上の確認）。再生状態（`playback-state.json`）・ウィンドウの状態は含めない。復元を当てた起動では、保存してある再生キューを空にする（前のライブラリの曲を残さない。音量・シャッフル・リピートは残す。#412）
- 別のMacで復元した場合などで、ライブラリフォルダが見つからない時は、設定の「ライブラリ」の「場所を変更...」で付け替える（上の「ライブラリフォルダの場所の付け替え」）
- 自動のバックアップ（設定`autoBackup`。既定はオン）: 起動の1分後と、その後1時間ごとに確かめ、その日（ローカル時刻）の自動のバックアップがなければ、`backups/auto-日時.muspicebackup`を作り、新しい7件（`AUTO_BACKUP_KEEP`）を残す。曲もプレイリストもないライブラリでは作らない

#### 自動のバックアップの追加の保存先（`backup_folder.rs`・`commands/backup.rs`）

利用者が選んだフォルダ（外付けドライブ・NASなど）にも、自動のバックアップを作る（ADR-180）。既定は、選んでいない（`backups/`だけに作る）。

| コマンド               | 引数 | 戻り値                       | 備考                                                                                                                                                                                               |
| ---------------------- | ---- | ---------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_backup_folder`    | なし | `BackupFolderStatus`         | 今の状態。フォルダには触れず、記録から返す                                                                                                                                                         |
| `choose_backup_folder` | なし | `BackupFolderStatus \| null` | Rust側のダイアログ（呼び出したウィンドウの上）で選び、すぐに作り始める（終わるのは待たない。`autoBackup`がオフなら作らない）。アプリのデータのフォルダの中は`VALIDATION`。選ばなかった場合は`null` |
| `clear_backup_folder`  | なし | `BackupFolderStatus`         | 解除する。フォルダにあるバックアップは消さない                                                                                                                                                     |
| `show_backup_folder`   | なし | `void`                       | Finderで開く。選んでいない・フォルダが見つからない場合は`NOT_FOUND`                                                                                                                                |

`BackupFolderStatus`: `{ folder: string | null, lastBackupAt: string | null, isRunning, failure: { problem, since } | null }`。`problem`は`notFound`（フォルダが見つからない）・`notWritable`（書き込めない）・`noSpace`（空き容量が足りない）・`notResponding`（応答しない）・`other`。`since`は、続けて失敗した最初の日時。

- 記録は、アプリデータの`backup-folder.json`に持つ（フォルダ・Macを見分ける値・最後に作れた日時・最後に写した手元のバックアップ・失敗）。`settings.json`とバックアップには含めない。読めない値の項目は、ないものとして扱う
- 自動のバックアップの確認（1時間ごとと、フォルダを選んだ時）の最後に、`backups/`のいちばん新しい自動のバックアップを写す。DBには触れない。写し終えたものは記録し、次のバックアップができるまで、フォルダに触れない
- 写すのは、専用のスレッド（`backup-folder`）で行い、終わるのを待たない。30分（`UNRESPONSIVE_AFTER`）たっても終わらなければ、`notResponding`として記録し、重ねて始めない。フォルダを変えた・解除した時は、写している途中のものをやめる
- ファイル名は`Muspice-auto-<Macを見分ける値>-<日時>.muspicebackup`。Macを見分ける値は、ランダムな12桁の16進数（`backup-folder.json`に持つ。OSが返すMacの値が記録と違えば、作り直す）
- 写す前に、`backups/`の一時ファイル（`.folder-copy-*.partial`）で`PRAGMA quick_check`を通し、`backup_meta`に`kind`（`auto`）と`machine_id`を足す。形式の版は変えない。追加の保存先では`.<ファイル名>.<ID>.partial`に書き、ディスクへ書き出してから名前を変える。途中で終わったものは、次に写す時に消す（このMacの名前のものだけ）
- 写した後、新しい7件を残して古いものを消す。数えて消すのは、名前と、中の`kind`・`machine_id`の両方が、このMacのものと確かめられたファイルだけ。手動のバックアップ・別のMacの分・読めないファイルは残す
- フォルダがなければ、作らずに`notFound`にする（外れたドライブの場所に、フォルダを作らない）。失敗したら、次の確認の時（1時間後）にやり直す。続けて7日（`OVERDUE_AFTER`）作れていなければ、OSの通知で1回だけ知らせる
- 復元は、「バックアップから復元...」で、追加の保存先のファイルを選ぶ

### カスタムプロトコル

| URL                              | 応答                                                                                                                                                                                                                                                                                                                                                                                                                                            | 備考                                                                                                                                                                                                                        |
| -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `albumart://localhost/<trackId>` | 画像（埋め込みの画像。なければ同じフォルダの画像。`Content-Type`は画像のMIMEタイプ。埋め込みの画像は中身で判定し、JPEG・PNGでない画像だけ、タグに書かれた種類を使う。使うのは`image/gif`・`image/bmp`・`image/tiff`・`image/webp`（と`image/jpeg`・`image/png`）だけで、ほかの種類・書かれていない場合は`application/octet-stream`にする。32MBを超える埋め込みの画像は、ないものとして扱う。ADR-148） / アートなし・未登録は404 / 不正なIDは400 | `<img>`から読み込む。フロントは`albumArtUrl(trackId)`でURLを作る（アプリで画像を書き換えた曲は、読み直させるために`?v=<版>`を付ける。Rust側はパスだけを見る）。`Cache-Control: no-store`・`X-Content-Type-Options: nosniff` |

### イベント（バックエンド→フロントエンド）

`src-tauri/src/events.rs` で定義し、`bindings.ts` の `events` から型付きで購読する。イベント名は型名のケバブケース。

| イベント                | ペイロード                                                                     | 送信元                                                                                                                                                                                                                                        |
| ----------------------- | ------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ImportProgress`        | `{ phase, current, total, currentFile }`                                       | インポート（`import_folder`・`import_files`・`import_dropped_files`・`import_pending_folders`・開かれたファイル・`set_music_folder`。1ファイルごと。`phase`は`reading`（読む）か`copying`（音楽フォルダへコピーする）で、段階ごとに数え直す） |
| `LibraryScanProgress`   | `{ current, total, currentFile }`                                              | `rescan_library_folder`・`relocate_library_folder`（読み込むファイルごと）                                                                                                                                                                    |
| `LibraryChanged`        | なし                                                                           | インポートの後、再スキャン（自動を含む）・ライブラリフォルダの削除で曲が変わった時、ライブラリフォルダの場所を付け替えた時、音楽フォルダが変わった時                                                                                          |
| `OrganizeProgress`      | `{ current, total, currentFile }`                                              | `organize_files`（曲を移し始めるたび）                                                                                                                                                                                                        |
| `ConvertProgress`       | `{ current, total, currentFile }`                                              | `convert_tracks`（曲の変換が済むたび。失敗した曲を含む）                                                                                                                                                                                      |
| `LoudnessScanProgress`  | `{ current, total, currentFile }`                                              | `start_loudness_scan`（曲を読み終わるたび）                                                                                                                                                                                                   |
| `LoudnessScanFinished`  | `LoudnessScanResult`                                                           | `start_loudness_scan`が終わった時（中止した場合を含む）                                                                                                                                                                                       |
| `MusicAnalysisProgress` | `MusicAnalysisStatus`                                                          | 曲の解析を始めた時・1曲を解析するたび・終わった（止めた）時                                                                                                                                                                                   |
| `DeviceSyncProgress`    | `{ deviceId, current, total, bytesDone, bytesTotal, currentFile, converting }` | `run_device_sync`（コピーするファイルごと。大きなファイルでは途中でも送る）                                                                                                                                                                   |
| `DeviceTagProgress`     | `{ deviceId, current, total }`                                                 | `scan_device_tags`（読む曲）・`import_device_tags`（反映する曲）。間隔を空けて送る                                                                                                                                                            |
| `ShowAboutDialog`       | なし                                                                           | メニュー「Muspice について」                                                                                                                                                                                                                  |
| `OpenImportDialog`      | なし                                                                           | メニュー「フォルダをインポート...」（⌘O）                                                                                                                                                                                                     |
| `ImportFilesRequested`  | なし                                                                           | メニュー「ファイルをインポート...」（⇧⌘O）                                                                                                                                                                                                    |
| `TracksEdited`          | `{ trackIds, albumArt }`                                                       | `update_track_metadata`・`update_multiple_tracks_metadata`（書き込めた曲）・`set_album_art`・`remove_album_art`（書き換えた曲。`albumArt: true`）。メインウィンドウが曲の一覧・タグを取り直し、アルバムアートなら表示中の画像を読み直す       |
| `TagsWritten`           | `{ undoId, trackCount }`                                                       | `update_track_metadata`・`update_multiple_tracks_metadata`（書き込みを記録できた時）。メインウィンドウが、「元に戻す」の付いた通知を出す（編集画面を開いている間は、閉じてから。ADR-178）                                                     |
| `TrackEditorChanged`    | `{ open }`                                                                     | `open_track_editor`（開いた時）と、編集画面のウィンドウを閉じた時                                                                                                                                                                             |
| `ClearPlayQueue`        | なし                                                                           | `confirm_music_folder_change`でライブラリを置き換えた時。メインウィンドウが再生キューをクリアする（再生中の曲も止める。キューの「クリア」と同じ）                                                                                             |
| `TracksOpened`          | なし                                                                           | 「このアプリで開く」などで開かれたファイルのインポートが済んだ時（曲は`take_opened_files`で受け取る）                                                                                                                                         |
| `WindowCloseBlocked`    | `{ window }`                                                                   | 編集画面・設定のウィンドウを閉じる操作（閉じるボタン・⌘W）を、保存していない変更があるために止めた時（`window`はウィンドウのラベル。その画面が、破棄するかを確かめる。ADR-193）                                                               |
| `ToggleSidebar`         | なし                                                                           | メニュー「サイドバーを表示/隠す」                                                                                                                                                                                                             |
| `ToggleMiniPlayer`      | なし                                                                           | メニュー「ミニプレーヤー」（⇧⌘M）                                                                                                                                                                                                             |
| `MenuCommand`           | `{ type }`                                                                     | メニューの、メインウィンドウで行う操作（下の「メニューバー」を参照）                                                                                                                                                                          |
| `SettingsChanged`       | `Settings`                                                                     | `save_settings`                                                                                                                                                                                                                               |
| `PlaybackEvent`         | 下の「再生エンジン」を参照                                                     | 再生エンジン（再生位置・曲の切り替わり・終了・失敗）                                                                                                                                                                                          |
| `PlaybackControl`       | 下の「メディアキー・Now Playingと、再生メニュー」を参照                        | メニューバーの「再生」メニュー、OSのメディアキー・コントロールセンターなど、メニューバーのアイコンのメニュー、Dockのアイコンのメニュー、グローバルホットキー、AppleScript                                                                     |

#### メニューバー（`menu.rs`。ADR-109）

項目とキーは、macOSのアプリの慣習（ミュージックなど）にそろえる。文言は設定の言語に合わせ、OSが用意する項目（コピー・隠す・しまうなど）にも、アプリの文言を付ける。

| メニュー   | 項目（キー）                                                                                                                                                                               |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Muspice    | Muspice について・設定...（⌘,）・サービス・Muspice を隠す（⌘H）・ほかを隠す（⌥⌘H）・すべてを表示・Muspice を終了（⌘Q）                                                                     |
| ファイル   | 新規プレイリスト...（⌘N）・新規オートプレイリスト...（⌥⌘N）・フォルダをインポート...（⌘O）・ファイルをインポート...（⇧⌘O）・ライブラリの再読み込み...（ADR-128）・ウインドウを閉じる（⌘W） |
| 編集       | 取り消す・やり直す・カット・コピー・ペースト・すべてを選択・検索（⌘F）                                                                                                                     |
| 曲         | 曲の情報を編集...（⌘I）・ファイルの場所を開く（⇧⌘R）・評価（なし（⌥⌘0）・星1〜5（⌥⌘1〜5）。ADR-176）・アルバムへ移動・アーティストへ移動（ADR-110）                                        |
| 表示       | フルスクリーン切替（⌃⌘F）・サイドバーを表示/隠す（⌘\）・ミニプレーヤー（⇧⌘M）                                                                                                              |
| 再生       | 再生 / 一時停止・次の曲・前の曲・音量・ミュート・シャッフル・リピート（キーなし。`PlaybackControl`）                                                                                       |
| ウインドウ | しまう（⌘M）・拡大/縮小・すべてを手前に移動（OSがウインドウの一覧を足す。`WINDOW_SUBMENU_ID`）                                                                                             |
| ヘルプ     | Muspice について・キーボードショートカット（⌘/。ADR-184）・GitHub を開く・ログのフォルダを開く（OSが項目の検索の欄を足す。`HELP_SUBMENU_ID`）                                              |

- `MenuCommand`（`{ type: 'newPlaylist' | 'newSmartPlaylist' | 'find' | 'editTrackInfo' | 'showInFinder' | 'goToAlbum' | 'goToArtist' | 'reloadLibrary' | 'showShortcuts' }`と、`{ type: 'setRating', rating }`）は、メインウィンドウで行う操作。Rust側は、曲の情報の編集画面を開いている間は送らずに編集画面を前面に出し（ADR-094）、ほかの時はメインウィンドウを前面に出してから送る（隠している・最小化している・設定のウィンドウが前面にある時も）。評価（`setRating`）だけは、メインウィンドウを前面にしていない時は送らない（ADR-176）
- メインウィンドウでダイアログを開く・表示を切り替える項目（「フォルダをインポート...」「ファイルをインポート...」「Muspice について」「ミニプレーヤー」。イベントは`OpenImportDialog`・`ImportFilesRequested`・`ShowAboutDialog`・`ToggleMiniPlayer`）も、`MenuCommand`と同じ決まりで送る（`menu::send_to_main_window`: 曲の情報の編集画面を開いている間は送らずに編集画面を前面に出し、メインウィンドウにOSのダイアログ（ファイルを選ぶ・削除の確認）を出している間は送らず、ほかの時はメインウィンドウを前面に出してから送る。メニューバーに常駐して隠している間に選んでも、見えない所でダイアログを開かない）。フロントエンドは、ダイアログを開いている間は受け付けない（`menuCommands`の`isMenuBlocked`。開いているダイアログの上に、別のダイアログを重ねない。ADR-156）
- フロントエンド（`stores/menuCommands.ts`）は、ダイアログ（`<dialog open>`）を開いている間は何もしない（メニューのキーは、入力欄にフォーカスがあってもメニューが受け取るため）。新規プレイリスト・新規オートプレイリスト・検索・キーボードショートカットは、ミニプレーヤーの間は通常の表示に戻してから行う
  - 新規プレイリスト: サイドバーの「+」と同じく、名前の入力を開く（サイドバーのプレイリストの一覧が受け持つ）
  - 検索: 表示中の画面の一覧の検索欄（`SearchBox`）へ移り、文字を選ぶ。検索欄のない画面（プレイリストの一覧・デバイス、フォルダ・年を選ぶ前のフォルダ別・年代別）では、曲の画面を開いてから移る。Now Playingの画面は閉じる
  - ライブラリの再読み込み: 確かめてから、すべての曲の情報をファイルから読み込み直す（`refresh_library_metadata`。メインウィンドウのレイアウトが受け持ち、`stores/libraryReload.ts`が行う）。始めた時と終わった時にトーストで知らせ、終わったら曲の一覧のキャッシュを取り直させる。確かめている間・読み込んでいる間に選んでも、始め直さない（読み込んでいる間は、読み込み中であることを知らせる。ADR-128）
  - キーボードショートカット: 使えるキーの一覧のダイアログを開く（`ShortcutsDialog`）。メニューの項目のキーは、`menu.rs`の表を書き出した定数`MENU_SHORTCUTS`（項目のIDとキーの対応）から出す（ADR-184）
  - 曲の情報を編集・ファイルの場所を開く・アルバムへ移動・アーティストへ移動: 一覧で選んでいる曲（`followSelectedTrack`で一覧が出している曲。`ui.selectedTrack`の`tracks`）が対象で、右クリックのメニューと同じ動き（編集画面は選んでいる曲を一覧の順で、ほかは最後に選んだ曲。複数のアーティストの曲は、最初のアーティストへ移る）。選んでいない・ミニプレーヤーの間は何もしない
  - 評価: 一覧で選んでいる曲すべてに付ける（右クリックのメニューの「評価」と同じ。`#lib/utils/trackActions`の`rateTracks`）。確かめる画面を挟まずにファイルへ書くため、ほかの項目の決まりに加えて、入力欄にフォーカスがある時と、Now Playingの画面を一覧に重ねている間も何もしない（ADR-176）
- 「編集」の「コピー」（⌘C）は、OSが用意する項目のまま使う。文字を選んでいる時・入力欄にフォーカスがある時・ダイアログを開いている間は文字のコピーで、ほかの時は、選んでいる曲のファイルと曲名をコピーする（`stores/trackCopy.ts`が、ページの`copy`のイベントで受け取る。ADR-190）。右サイドバーの再生キュー・アルバム情報の一覧にフォーカスがある時は、その一覧で選んでいる曲が対象（`copySource`）。Now Playingの画面を重ねている間と、ミニプレーヤーの間は、画面の一覧の曲はコピーしない。右クリックのメニュー（曲と、アルバム・アーティスト・ジャンル・作曲者）の「コピー」も同じ動き
- 「再生」メニューにキーを割り当てないのは、ウィンドウの中のキー操作（Space・Sなど）と同じキーをメニューに割り当てると、入力欄への入力中にもメニューが受け取るため。メインウィンドウで行う操作のキーは、どれも⌘付きで、入力欄で使うキーと重ならない

### メタデータ編集

メタデータ（タイトル・アーティスト・アルバムなど、編集画面の項目）と評価は、音楽ファイルのタグを正とする（ADR-019）。編集は常にファイルへ書き込み、DBには同じ値を記録する（一覧・検索のため）。ファイルへ書き込めない場合はエラーにし、DBも変えない。書き込み後のファイルのサイズ・更新日時も記録し、再スキャンで自分の書き込みを変更とみなさない。

- ファイルへの書き込み（タグ・評価・アルバムアート・ラウドネス）は、元のファイルを同じフォルダの一時ファイル（`.muspice-<ID>.<拡張子>`。元の名前は含めない（名前の長さの上限に近い曲でも作れるように）。ライブラリの走査とフォルダの監視は、`.`で始まる名前を読み飛ばす）へ写し、写しに書いてディスクへ書き出してから、`rename`で置き換える（`metadata::write_atomically`。ADR-074）。書いている途中でアプリが落ちる・ディスクが一杯になっても、元のファイルは壊れない。途中で失敗した場合は一時ファイルを消す。シンボリックリンクの曲は、リンクの先のファイルを置き換える
- タグは、形式の既定のタグ（MP3・WAV・AIFF・AACはID3v2、FLAC・OggはVorbisコメント、WavPack・APEはAPEv2、M4AはMP4）に書き、ファイルにあるほかの書き込めるタグ（MP3のID3v1・APEv2、WAVのRIFF INFO、AIFFのテキストチャンク、WavPack・APEのID3v1）へも同じ内容を写す（`metadata::mirror_primary_tag`。ADR-075）。ほかのタグは、そのタグに書ける項目だけで作り直し、ファイルになかった種類のタグは作らない。複数の値を書く決まりがないタグ（ID3v2.3・ID3v1・RIFF INFO・AIFFのテキストチャンク）には、アーティスト・ジャンルを`; `でつないだ1つの値で書く
- ID3v2は、ファイルにあったタグの版で書く（v2.3・v2.2はv2.3、なかった場合はv2.4）。v2.3にないフレーム（並び順の`TSOT`・`TSOP`・`TSOA`など）があるタグと、v2.3で書けない日付（月のあるオリジナルの発売日・日のない年月の発売日）があるタグは、v2.3で書くと消えるため、v2.4で書く（ADR-075・ADR-185）
- 同じ曲のファイルへ書く処理（編集・評価・アルバムアート・ラウドネスの解析・ファイルへのタグの書き出し・ファイルの整理・ファイルごとの削除・形式の変換の置き換え）は、曲ごとの印（`AppState::lock_track_file`）で1つずつ行う。あとから始めた処理は、前の処理が終わるのを待ってから、ファイルを読み直して書く（両方の変更が残る）。場所は、待った後にDBから読む

| コマンド                          | 引数                             | 戻り値                        | 備考                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------------- | -------------------------------- | ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_track_tags`                  | `trackId`                        | `Metadata`                    | 編集画面で扱うすべての項目を、ファイルのタグから読む（タグにない項目は含めない）。ファイルが見つからない・読めない場合はエラー                                                                                                                                                                                                                                         |
| `get_track_lyrics`                | `trackId`                        | `TrackLyrics \| null`         | 表示する歌詞を、ファイルから読む。曲と同じフォルダにある同じ名前の`.lrc`ファイル（拡張子は大文字と小文字を区別しない。1MiBまで。文字コードは自動で判定する）を優先し、なければ埋め込みの歌詞（タグ）。どちらもなければ`null`。`TrackLyrics`は`{ text, source: 'lrcFile' \| 'embedded' }`で、時刻付きの歌詞はLRC形式の文字列のまま返す（解釈はフロントエンド。ADR-045） |
| `update_track_metadata`           | `trackId`, `metadata`            | `KeepOrganizedResult \| null` | ファイルのタグとDBを更新する。編集画面のすべての項目を反映し、値のない項目はタグからも取り除く。下の「音楽フォルダを整理された状態に保つ」の結果を返す（移し直さない場合は`null`）                                                                                                                                                                                     |
| `update_multiple_tracks_metadata` | `trackIds`, `metadata`           | `BulkUpdateResult`            | 値がある項目だけを、各トラックのファイルのタグとDBに反映する。書き込めなかったトラックはDBも変えず、理由を結果に入れて残りを続ける                                                                                                                                                                                                                                     |
| `apply_metadata_changes`          | `changes: TrackMetadataChange[]` | `BulkUpdateResult`            | 曲ごとに違う値を、各トラックのファイルのタグとDBに反映する（タグの一括ツール）。扱いは`update_multiple_tracks_metadata`と同じ。1件でも不正な入力があれば、何も書き込まない                                                                                                                                                                                             |
| `get_tag_write_history`           | なし                             | `TagWriteSummary[]`           | タグの書き込みの記録（新しい順。直近の10回。ADR-178）                                                                                                                                                                                                                                                                                                                  |
| `undo_tag_write`                  | `id`                             | `TagUndoResult`               | 記録したタグの書き込みを、元に戻す（下の「タグの書き込みを元に戻す」）。記録がない・読めない時は`NOT_FOUND`                                                                                                                                                                                                                                                            |

- 編集画面の項目のうち、DBに保存するのは一覧・検索・並び替え・まとめ方に使う項目（タイトル・アーティスト・アルバム・アルバムアーティスト・ジャンル・年・トラック番号・ディスク番号と、それぞれの読み（並び順に使う値）、コンピレーションの印（ADR-093）、作曲者・グループ・コメント・BPM（ADR-115））だけ。トラック / ディスクの総数・歌詞・発売日の月日・「詳細」の項目（作詞者・指揮者・リミキサー・レーベル・オリジナルの発売日・著作権・作品名・楽章名。ADR-185）は、ファイルのタグだけにあり、編集画面を開く時に`get_track_tags`で読む（ADR-034）。コメントは、空白だけの値をないものとして記録する
- `update_track_metadata`（1曲の編集）は、渡した`Metadata`でタグの項目をすべて置き換える。`update_multiple_tracks_metadata`（一括編集）は、値のある項目だけを変える（`compilation: false`は、印を取り除く）
- 年（`year`）と発売日（`releaseDate`）は、タグの同じ項目（ID3v2の`TDRC`・MP4の`©day`・Vorbisコメントの`DATE`・APEv2タグの`Year`）で、発売日は月日まで含む値（ADR-185）。発売日があれば、年よりも優先し、DBの年もその年にする。年だけを渡すと、タグの月日を残して年だけを変える（一括編集で年だけを入れた時）。発売日・オリジナルの発売日が、今の値と同じ日付なら、タグを変えない（時刻を残す）

- `update_track_metadata`・`update_multiple_tracks_metadata`は、書き込めた曲を`TracksEdited`で知らせる（編集画面は別のウィンドウのため、メインウィンドウの一覧へ反映する）

#### 曲の情報の編集画面（別のウィンドウ。ADR-094）

| コマンド                    | 引数                   | 戻り値                     | 備考                                                                                                                                                                                                                                                                                                                               |
| --------------------------- | ---------------------- | -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `open_track_editor`         | `trackIds`, `sequence` | `void`                     | 編集画面のウィンドウ（`track-editor`）を開き、曲のIDを預かる。`sequence`は開いた一覧の曲の並び（1曲の編集で、その曲を含む時だけ預かる。前後の曲へ移るのに使う。ADR-119）。すでに開いていれば、曲を入れ替えずに前面へ出す。曲がない・10万曲を超える・IDの形が違うと`VALIDATION`（`sequence`は件数の上限なし。IDの形だけを確かめる） |
| `get_track_editor_tracks`   | なし                   | `Track[]`                  | 預かった曲を、開いた時の順に返す（ライブラリから外された曲は除く。編集画面のウィンドウが開いた時に呼ぶ）                                                                                                                                                                                                                           |
| `get_track_editor_position` | なし                   | `{ index, count } \| null` | 編集している曲の、預かった並びでの位置（0から数える）。並びを預かっていなければ`null`（ADR-119）                                                                                                                                                                                                                                   |
| `move_track_editor`         | `offset`               | `boolean`                  | 編集する曲を、預かった並びの前（負）・後ろの曲にする（ライブラリから外された曲は飛ばす）。移ったら`true`（編集画面は曲を取り直す）、並びの端では`false`。前の曲で選んで使わなかった画像は捨てる（ADR-119）                                                                                                                         |

- 編集画面は、メインウィンドウを親にした別のウィンドウ（初めは720×680で、変えた大きさ・位置を覚える。最小560×480。最小化・最大化なし）。タイトルは曲数に合わせる（「曲の情報」・「3曲の情報」）。メインウィンドウと一緒に動き、メインウィンドウより手前に出る
- 開いている間は、メインウィンドウを操作させない: 開いた時と閉じた時に`TrackEditorChanged`を送り、メインウィンドウは画面に覆いを重ね（`inert`）、メインウィンドウが前面に来た時（押した・アプリを前面に出した）は、Rust側が編集画面へフォーカスを戻す（`WindowEvent::Focused`）。メニューバーの操作・メディアキーは、そのまま使える
- 変えた内容がある間・保存の途中は、キャンセル・Esc・ウィンドウの閉じるボタン・⌘Wのどれでも、そのままは閉じない（変えた内容があれば、破棄するかを確かめる。保存の途中は、終わるまで閉じない。ADR-144・ADR-193）
- 閉じる（キャンセル・保存の後・ウィンドウの閉じるボタン・Esc）と、Rust側が預かった曲と画像を捨て、`TrackEditorChanged`（`open: false`）を送り、メインウィンドウを前面に出す
- 編集画面のタブ: 1曲は「タグ」「詳細」「並び順」「歌詞」「アルバムアート」「ファイル情報」、一括編集は「タグ」「詳細」「アルバムアート」。入力に誤りがあれば、その項目のタブを開いて知らせる。「保存」は、タグ（1曲は変えた時だけ、一括編集は入力した項目がある時だけ）→ アルバムアートの順に書き込む。タグを1曲も書き込めなかった時は、アルバムアートも書き込まない。一部の曲に書き込めなかった・音楽フォルダの書式どおりの場所へ移せなかった時は、閉じずに知らせる
- 開く場所: 曲の右クリックのメニュー「曲の情報を編集...」（選んでいる曲。同じ曲は1回にまとめる）、アルバムの右クリックのメニュー（アルバムの全曲）、右サイドバーの曲情報の「曲の情報を編集」（出している曲）
- 前後の曲への移動（ADR-119）: 曲の一覧（`TrackList`）の右クリックのメニューと、メニューバーの「曲の情報を編集...」（⌘I）で1曲を開いた時は、一覧の表示の順の並びも渡す。編集画面の見出しに、位置（「3 / 12」）と「<」「>」のボタンを出し、⌘[・⌘]でも移る。変えた内容（タグ・アルバムアート）があれば、保存してから移る（保存で知らせることがあれば、移らずに出す）。移ると、編集画面をその曲のタグから作り直す。メインウィンドウの一覧の選択は変えない
- `apply_metadata_changes`（タグの一括ツール。ADR-037）は、`{ trackId, metadata }`の一覧を受け取り、曲ごとに値のある項目だけを変える。文字列の項目（コメント・歌詞を除く）に空の値を渡すと、その項目をタグから取り除き、DBではNULLにする（置換の結果が空になった場合。`update_multiple_tracks_metadata`も同じ扱い）
  - 変更の内容（ファイル名からの推定・連番の振り直し・検索と置換）は、フロントエンドの`#lib/utils/tagTools`が曲の一覧から計算し、変更の一覧（前 → 後）を確認した後にこのコマンドへ渡す
  - ファイル名の書式: `%title%`・`%artist%`・`%album%`・`%albumartist%`・`%genre%`・`%year%`・`%track%`・`%disc%`と、読み飛ばす`%dummy%`。ほかの文字はそのまま一致させ、`/`で区切ると上のフォルダの名前も使える。番号・年は数字だけに一致し、範囲の外の値・書式に合わないファイル名の曲は変えない
  - 検索と置換: 対象はタイトル・アーティスト・アルバム・アルバムアーティスト・ジャンル。置換（そのままの文字列か、JavaScriptの正規表現）→ 大文字・小文字の変換 → 前後の空白の削除の順に行う
- タグの書き方: BPMは、ID3v2の`TBPM`・MP4の`tmpo`・Vorbisコメントの`BPM`・APEv2タグの`BPM`。歌詞は、ID3v2の`USLT`・Vorbisコメントの`LYRICS`・MP4の`©lyr`・APEv2タグの`Lyrics`（読む時は、Vorbisコメントの`UNSYNCEDLYRICS`も読む）。グループは、ID3v2の`TIT1`・MP4の`©grp`・Vorbisコメントの`GROUPING`・APEv2タグの`Grouping`
- 「詳細」の項目の書き方（ADR-185。Picardと同じ項目を使う。MP4の`CONDUCTOR`などは、`----:com.apple.iTunes:`の項目）:

  | 項目               | ID3v2                                   | MP4            | Vorbisコメント                                                       | APEv2タグ                          |
  | ------------------ | --------------------------------------- | -------------- | -------------------------------------------------------------------- | ---------------------------------- |
  | 作詞者             | `TEXT`                                  | `LYRICIST`     | `LYRICIST`                                                           | `Lyricist`                         |
  | 指揮者             | `TPE3`                                  | `CONDUCTOR`    | `CONDUCTOR`                                                          | `Conductor`                        |
  | リミキサー         | `TPE4`                                  | `REMIXER`      | `REMIXER`（`MIXARTIST`も読む）                                       | `MixArtist`                        |
  | レーベル           | `TPUB`                                  | `LABEL`        | `LABEL`（`ORGANIZATION`・`PUBLISHER`も読む）                         | `Label`                            |
  | オリジナルの発売日 | `TDOR`（v2.3は`TORY`で、年だけ）        | `ORIGINALDATE` | `ORIGINALDATE`（`ORIGINALYEAR`も読む。両方あれば、月日まで分かる方） | `ORIGINALYEAR`（月日もここに書く） |
  | 著作権             | `TCOP`                                  | `cprt`         | `COPYRIGHT`                                                          | `Copyright`                        |
  | 作品名             | `TXXX:WORK`（`TIT1`は、グループに使う） | `©wrk`         | `WORK`                                                               | `Work`（`WORKTITLE`も読む）        |
  | 楽章名             | `MVNM`                                  | `©mvn`         | `MOVEMENTNAME`                                                       | `MOVEMENTNAME`                     |

- 編集画面で、画面に出している値と同じ項目は、タグを変えない。同じ項目が複数あるタグ（作曲者・作品名など）で、画面に出していない2つ目以降の値を消さないため
- 日付として読めないオリジナルの発売日（`Spring 1999`など）は、画面に出さず、空のまま保存しても取り除かない

- アーティスト・ジャンル・作曲者（ADR-189）と、作詞者・指揮者・リミキサー・レーベルは、`;`で区切ると複数の値になる（ADR-051）。入力は、複数の値の形にそろえて記録する（`A ;B` → `A; B`）。ファイルへは、タグに書かれていた形を保って書く: タグの今の値と同じなら、タグを変えない。違う場合、1つの値に`;`で区切って書かれていたタグはその形（`; `でつないだ1つの値）で、そうでなければ値ごとの項目として書く（Vorbisコメントは同じ項目を複数、ID3v2.4・APEv2は区切り付きの値、MP4は複数の値）
- APEv2タグ（WavPack・APE）は、アプリが扱わない項目（ほかのアプリが書いた独自の項目・読めない種類の画像）を残して書き込む。loftyの汎用タグは、対応する項目がないもの（BPM・評価・画像を含む）を読まず、保存するとタグ全体を置き換えるため、`ape_tag.rs`が形式ごとのタグを直接読み書きする（ADR-047）
- Vorbisコメント（FLAC・Ogg Vorbis・Opus・Ogg FLAC）も、アプリが扱わない項目（ほかのアプリが書いた独自の項目）とベンダーの文字列を残して書き込む（`vorbis_tag.rs`。ADR-048）。書き手の付いた評価（`RATING:書き手`）は、評価を変えない限り、その形のまま残す。エンコーダーの項目（`ENCODER`）は、ファイルにあった場合だけ書く。ID3v2・MP4は、loftyが対応のない項目を残すため、汎用タグのまま保存する
- Oggの中のFLAC（Ogg FLAC。拡張子は`.ogg`）は、loftyが対応していないため、`ogg_flac.rs`が読み書きする（ADR-058）。ヘッダーのページのメタデータのブロックを、FLACとしてloftyで読み、長さは最後のページの位置（サンプル数）から求める（ffmpegはSTREAMINFOにサンプル数を書かない）。書き込みは、コメントのブロックを差し替えてヘッダーのページを作り直し、音声のページは番号だけを付け直す。画像はコメントの`METADATA_BLOCK_PICTURE`に書き、画像のブロック（PICTURE。読む時は読む）と詰め物のブロックは取り除く。ヘッダーにほかのストリームのページが混ざるファイルは書き換えない（エラー）
- `BulkUpdateResult`: `updatedCount`, `failedCount`, `errors[]`, `organized`（下の「音楽フォルダを整理された状態に保つ」の結果。移し直さない場合と、アルバムアートの編集は`null`）, `undoId`（この書き込みを元に戻すためのID。値の変わった曲がない・記録できなかった・アルバムアートの編集では`null`）
- `KeepOrganizedResult`: `movedCount`（書式どおりの場所へ移した曲の数）, `notMovedCount`（移さなかった曲の数。移動先に同じ名前のファイルがある・選んだ曲の中で同じ移動先になる・移せなかった）, `errors[]`（移せなかった理由）
- タグの書き込みを元に戻す（ADR-178）
  - 記録するのは、`update_track_metadata`・`update_multiple_tracks_metadata`・`apply_metadata_changes`・`import_device_tags`と、`undo_tag_write`自身の書き込み。評価（`set_rating`）・アルバムアート・ラウドネスの書き込みは記録しない
  - 記録の場所は、アプリデータの`tag-history/<日時（ミリ秒）>-<ランダムな値>.json`（1回の書き込みに1つ。名前の順が、書き込みの順になる。同じミリ秒に続けて書いた時は、日時を1つ進める）。書き込みに成功した曲ごとに、トラックのID・場所・変わった項目の前後の値を持つ。値は、画面に出す形でなく、タグに書かれていた項目のまま（日付の月日・2つ目以降のコメント・`01`などを落とさない）。後の値は、書き込んだファイルを読み直して取る。新しい10回分だけを残し、読めないファイルは、ないものとして扱う。曲数の多い書き込みは、5秒ごとに途中までを保存する
  - 記録に失敗しても、タグの書き込みは失敗にしない（`undoId`が`null`になり、画面は「元に戻す」を出さない）
  - 戻す時は、曲をIDで探し（ファイルが移っていてもよい）、今の値が、書き込んだ値と同じ項目だけを、書き込む前の値にする。値がなかった項目は、タグから取り除く。書き込んだ後に変わった項目は、そのままにする。書き込みは、編集と同じ仕組み（写しに書いて置き換え・曲ごとの印・音楽フォルダの移し直し）で行い、DBには、ファイルを読み直して反映する
  - ほかの種類のタグ（ID3v1・RIFF INFOなど）は、すべての項目を戻せて、そのタグも書き込んだ後に変わっていない時だけ、元の内容に戻す。そうでなければ、いつもの編集と同じく、既定のタグから作り直す。書き込みでID3v2.3からv2.4に変わったタグは、既定のタグが書き込んだ時のままなら、v2.3に戻す
  - `TagWriteSummary`: `id`, `createdAt`, `kind`（`single`・`bulk`・`tools`・`undo`・`device`）, `trackCount`, `fields[]`（値の変わった項目）, `firstFileName`
  - `TagUndoResult`: `restoredCount`（1つ以上の項目を戻せた曲の数）, `failures[]`（`{ filePath, reason, fields, detail }`。`reason`は`changed`（後から変わった項目がある。`fields`に項目）・`notInLibrary`・`fileMissing`・`writeFailed`（`detail`に理由））, `organized`。戻せなかった曲・項目は記録に残り、後からもう一度戻せる。すべて戻した記録は消える
- 音楽フォルダを整理された状態に保つ（設定`keepMusicFolderOrganized`。ADR-071）: オンの時は、`update_track_metadata`・`update_multiple_tracks_metadata`・`apply_metadata_changes`・`import_device_tags`・`undo_tag_write`でタグを保存できた曲のうち、音楽フォルダの中の曲を、音楽フォルダの書式どおりの場所へ移し直す
  - 処理はファイルの整理の「音楽フォルダへ集める」と同じ（`library_scan_lock`の中で、計画を立てて、名前が衝突する曲は動かさない。歌詞ファイル・フォルダの画像・空のフォルダの扱いも同じ）。音楽フォルダの外の曲は動かさない
  - 評価（`set_rating`）・アルバムアート・ラウドネスの書き込み・ファイルへのタグの書き出し・ほかのアプリでの変更・再スキャンで見つけた変更では、動かさない
  - 音楽フォルダが未設定・見つからない場合は、何もしない。タグの保存は済んでいるため、移せなかった場合もエラーにせず`notMovedCount`・`errors`で返し、画面がトーストで知らせる
  - 1曲でも移すと、アルバムアートのキャッシュを捨て、`LibraryChanged`を送る
  - 再生中の曲を移しても、再生は続く（エンジンは、再生を始めた時・続けて再生する曲を用意した時にファイルを開いているため）。次に再生する時は、DBの新しい場所から開く。デバイスへの転送は、曲をトラックIDで記録しているため、影響しない

### 形式の変換

選んだ曲を、別の形式（AAC・ALAC・FLAC・WAV・AIFF）に変換する（`transcode.rs`・`commands/convert.rs`。ADR-054）。macOSだけで使える。

| コマンド              | 引数                  | 戻り値                  | 内容                                                                                                                                          |
| --------------------- | --------------------- | ----------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_convert_formats` | なし                  | `ConvertFormat[]`       | 変換先にできる形式を返す。この環境で変換できなければ（macOSでない・`afconvert`がない）空で、画面は変換の項目を出さない                        |
| `plan_conversion`     | `trackIds`, `options` | `ConvertPlan`           | 変換の計画（曲ごとの出力先と、変換するかどうか）を返す。ファイルは作らない                                                                    |
| `convert_tracks`      | `trackIds`, `options` | `ConvertResult \| null` | 変換する。書き出しでは、書き出すフォルダを選ぶダイアログを開く（選ばなければ`null`）。終わるまで返らない（進捗は`ConvertProgress`で知らせる） |
| `cancel_conversion`   | なし                  | `void`                  | 実行中の変換を中止する（実行中でなければ何もしない）                                                                                          |

- `ConvertOptions`: `{ format: 'aac' | 'alac' | 'flac' | 'wav' | 'aiff', aacBitrateKbps: number, mode: 'export' | 'replace', template: string, addToLibrary: boolean }`。`aacBitrateKbps`は128・192・256・320のどれか（AACの時だけ確かめる。モノラルは半分にし、その音声で使えない値（`afconvert`が使えない設定のエラーを出した場合）だけ、エンコーダーの既定の値でやり直してログに残す。ほかの理由の失敗はやり直さない）。`template`は、書き出す場所の書式（ファイルの整理と同じ書き方。書き出しだけで使う）
- `ConvertPlan`: `entries: ConvertEntry[]`（選んだ順）。`ConvertEntry`: `{ trackId, sourceName, outputPath: string | null, status, sourceLossless: boolean | null }`。`outputPath`は、書き出しでは書き出すフォルダからの場所、置き換えではファイルの名前。`sourceLossless`は、元の曲が可逆の形式か（拡張子から決め、`.m4a`・`.ogg`は中のコーデックを読む）
- `status`（`ConvertStatus`）: `convert`（変換する）・`missing`（ファイルが見つからない）・`targetExists`（出力先に同じ名前のファイルがある）・`sameTarget`（選んだ曲の中に、同じ出力先になる曲がある）。変換するのは`convert`だけ（上書きしない・連番も付けない。ファイルの整理と同じ）
- `ConvertResult`: `{ convertedCount, skippedCount, failedCount, errors[], cancelled }`
- 同時に実行できる変換は1つ（実行中は`BUSY`。フォルダを選んでいる間を含む）。入力の誤り（曲の指定がない・IDの形が違う・選べないビットレート・書式の誤り）は`VALIDATION`
- 変換（`transcode::convert_file`）
  - デコードは、再生エンジンのデコーダー（`TrackDecoder`）で行う。取り込める形式のすべてを変換元にでき、再生で聴く音（曲の頭・終わりの余分を除いたもの）が変換される
  - デコードした音声を、アプリのキャッシュのフォルダの一時ファイル（CAF。大きさを後から書き直さなくてよい）に書き、macOSの`/usr/bin/afconvert`で変換先の形式にする。可逆の形式の曲は、元と同じビット数（16か24。32ビットは24にする）で、非可逆の形式の曲は16ビットで渡す。モノラルはモノラルのまま、3チャンネル以上は、再生と同じまとめ方でステレオにする。サンプルレートは変えない（AACは、48kHzを超える曲を48kHzにする。アプリが変えるのではなく、`afconvert`のAACのエンコーダーの既定の動き。96kHzのWAVで確かめた）
  - 変換後のファイルを開いて、長さが元と合っているか（0.05秒以内）を確かめる。合わなければ失敗として扱う（macOSのFLACのエンコーダーは、4608フレーム（44.1kHzで約0.1秒）より短い音声から、音声のないファイルを作る）
  - タグは、変換した後に写す（`metadata::copy_file_tags`）: 編集画面の項目・評価・ゲインとピーク・表示するアルバムアートを、変換先の形式のタグの書き方で書く（アプリが扱わない項目と、表示する画像のほかの画像は写さない）
  - 出力先と同じフォルダの一時的な名前（`.<UUID>.converting.<拡張子>`）に書いてから、出力先の名前にする（上書きしない移動。途中まで書いたファイルを、出力先の名前で見せない）
  - いくつか（コアの数の半分。4つまで）を並行して変換する。中止すると、変換の途中の曲は出力を残さない
- 書き出し（`export`）
  - 出力先は、選んだフォルダの中の、書式に従った場所（拡張子は、変換先の形式）。ライブラリの曲と元のファイルは変えない
  - `addToLibrary`がtrueなら、できたファイルを、曲だけライブラリに登録する（フォルダは、ライブラリフォルダにしない。開かれたファイルの取り込みと同じ）
- 置き換え（`replace`）
  - 出力先は、元のファイルと同じ場所・同じ名前（拡張子は、変換先の形式）。拡張子が同じ場合（FLAC → FLAC、AAC → ALACなど）は、出力先が元のファイル自身になる
  - 変換したファイルを出力先に置き、元のファイルをOSのゴミ箱へ移し（`trash.rs`。`NSFileManager`の`trashItemAtURL`）、DBの場所・ファイル名・形式・ビットレート・サンプルレート・長さ・大きさ・更新日時・ゲインとピークを書き換える（`repository::replace_track_file`）。トラックのID・お気に入り・再生回数・プレイリストへの登録・タイトルなどは変えない
  - ゴミ箱へ移せない（ゴミ箱のないボリュームなど）・DBを書き換えられない場合は、元の状態に戻す（変換したファイルを消し、元のファイルを元の場所へ戻す）
  - 1曲でも置き換えると、終わった時に`LibraryChanged`を送る

### 音量（ラウドネス）の解析

ReplayGainのタグがない曲のラウドネスを解析して、ゲインとピークをファイルのタグへ書き込み、DBに記録する（`loudness.rs`・`loudness_scan.rs`。ADR-053）。

| コマンド                   | 引数                         | 戻り値               | 内容                                                                                                                                         |
| -------------------------- | ---------------------------- | -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_loudness_scan_status` | なし                         | `LoudnessScanStatus` | 解析を実行中か・進み具合・音量の情報が欠けている曲の数を返す                                                                                 |
| `start_loudness_scan`      | `trackIds: string[] \| null` | `LoudnessScanResult` | 解析して書き込む。`null`は、音量の情報が欠けている曲。指定すると、その曲を解析し直す。終わるまで返らない（進捗と完了は、イベントで知らせる） |
| `cancel_loudness_scan`     | なし                         | `void`               | 実行中の解析を中止する（実行中でなければ何もしない）                                                                                         |

- `LoudnessScanStatus`: `{ running, current, total, pendingCount }`。`pendingCount`は、曲のゲインがない曲と、アルバムのタグがあるのにアルバムのゲインがない曲の数（見つからない曲を除く）
- `LoudnessScanResult`: `{ writtenCount, unchangedCount, errorCount, errors[], cancelled }`。`unchangedCount`は、解析した値がファイルのタグと同じで、書き込まなかった曲の数
- 同時に実行できる解析は1つ（実行中は`BUSY`）。`trackIds`が空・IDの形が違う場合は`VALIDATION`。解析できなかった・書き込めなかった曲は、理由を`errors`に入れて残りを続ける
- 測り方（`loudness.rs`）
  - ITU-R BS.1770の「番組のラウドネス」: K特性のフィルター（48kHz以外は、同じ特性になる係数を求める）をかけ、400msのブロック（100msずつずらす）ごとの大きさを、絶対ゲート（-70 LUFS）と相対ゲート（絶対ゲートを通ったブロックの平均の-10 LU）を通ったブロックで平均する
  - 測るのは、再生エンジンが出す音。再生と同じデコーダー（`TrackDecoder`。取り込める形式のすべて）で読み、再生と同じまとめ方でステレオにしてから測る（モノラルは、左右に同じ音を出すため、2チャンネル分として数える。1チャンネルとして測る道具より、ラウドネスが3 LU高くなる）
  - ゲインは、ReplayGain 2.0の基準（-18 LUFS）との差。ピークは、サンプルの最大の振幅（サンプルの間の山（トゥルーピーク）は求めない）。短すぎる（400ms未満）・無音の曲は、ゲインを0 dBにする
- まとまり（`loudness_scan.rs`）
  - 解析は、アルバムか、アルバムのない1曲ごとに行う。アルバムは、アルバムの一覧と同じく、アルバム名とアルバムアーティスト（なければ曲のアーティスト）が同じ曲。見つからない曲は、対象にしない
  - アルバムのラウドネスは、アルバムの全曲のブロックをまとめて、同じ方法で平均する（曲ごとの値の平均ではない）。アルバムのピークは、全曲のピークの最大。アルバムの1曲でも解析が要る場合は、ライブラリにあるそのアルバムの全曲を読み、アルバムのゲインとピークを全曲に書く
  - `trackIds`が`null`: 曲のゲインがない曲のあるまとまりと、アルバムのゲインが欠けている曲のあるアルバムを解析する。すでにある曲のゲインは変えない
  - `trackIds`を指定: その曲を含むまとまりを解析する。指定した曲は、曲のゲインも書き直す
  - まとまりは、いくつか（コアの数の半分。4つまで）を並行して解析する。中止すると、解析の途中のまとまりには何も書かない（アルバムの一部の曲にだけ書かれた状態を作らない）。次に解析すると、残りの曲から続く
- 書き込み
  - `REPLAYGAIN_TRACK_GAIN`・`REPLAYGAIN_ALBUM_GAIN`（`+6.23 dB`の形。小数2桁）と、`REPLAYGAIN_TRACK_PEAK`・`REPLAYGAIN_ALBUM_PEAK`（小数6桁）を書く（ID3v2は`TXXX`、MP4は`----:com.apple.iTunes:`の項目、Vorbisコメント・APEv2はその名前の項目。WAV・AIFFは、ID3v2のタグ）
  - Opusは、Opusの決まり（RFC 7845）に合わせて、`R128_TRACK_GAIN`・`R128_ALBUM_GAIN`（-23 LUFSが基準のQ7.8の整数）で書き、書いた項目に対応する`REPLAYGAIN_*`は取り除く（ピークは書けない）
  - ほかのタグ・評価・画像は変えない。すでに同じ値が書かれているファイルは、書き換えない
  - DBには、書き込んだ後にファイルのタグから読める値（タグに書く桁に丸めた値）を記録し、ファイルのサイズ・更新日時も記録し直す（再スキャンで読み直さない）。1曲でも書き込むと、終わった時に`LibraryChanged`を送る

### 曲の解析（テンポ・キー）とAIシャッフル

macOS 27のMusicUnderstandingで曲のテンポ・キー・ペースを求め、`track_analysis`に保存する（`music_analysis.rs`・`swift/music_analysis.swift`）。AIシャッフルは、曲が始まるたびに、設定の選び方に合う曲を1曲選び、再生中の曲の次に足す（選曲は`ai_shuffle.rs`、キューへの追加はフロントエンドの`aiShuffle.svelte.ts`）。ADR-104。

| コマンド                    | 引数                                                   | 戻り値                | 説明                                                                                                                                                                                            |
| --------------------------- | ------------------------------------------------------ | --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_music_analysis_status` | なし                                                   | `MusicAnalysisStatus` | 解析を使えるか・実行中か・曲の数を返す                                                                                                                                                          |
| `start_music_analysis`      | なし                                                   | `void`                | 解析をバックグラウンドで始め、すぐに返る（実行中なら何もしない）。進み具合は`MusicAnalysisProgress`で知らせる。使えない時（macOS 27より古い・組み込んでいない）は`VALIDATION`                   |
| `stop_music_analysis`       | なし                                                   | `void`                | 実行中の解析を止める（解析中の曲が終わるか、待つ時間を過ぎてから止まる）。次の起動でも再開しない                                                                                                |
| `delete_music_analysis`     | なし                                                   | `MusicAnalysisStatus` | 解析の結果をすべて消す。実行中は`BUSY`                                                                                                                                                          |
| `pick_ai_shuffle_track`     | `currentTrackId: string`, `excludedTrackIds: string[]` | `Track \| null`       | 今の曲の次に足す曲を、設定の`aiShuffleMode`で選ぶ。`excludedTrackIds`（キューの今の位置の前後`AI_SHUFFLE_EXCLUSION_WINDOW`件の曲。201件まで）は選ばない。ほかに選べなければ、今の曲だけを避ける |

- `MusicAnalysisStatus`: `{ available, running, total, analyzed, failed }`。`total`は見つからない曲を除く曲の数、`analyzed`は解析した曲、`failed`は解析できなかった曲（AVFoundationが読めない形式など）の数
- 解析（`music_analysis::run`）: 解析していない曲（見つからない曲を除く）を、再生回数の多い順に1曲ずつ解析する。見つからない・読めないファイルは記録せずに飛ばす（次の解析で読み直す）。1曲ごとに`MusicAnalysisProgress`を送る。止めるまでに終わらなければ（アプリの終了で途切れた）、次の起動で再開する
  - 1曲の解析を待つのは、曲の長さに5分を足した時間まで（長さの分からない曲は1時間5分。普通は数秒で終わる）。過ぎたら、その曲を解析できない曲として記録して、解析をやめる。次の起動で、次の曲から再開する（ADR-194）
  - 解析の途中でライブラリが変わる（音楽フォルダの変更でライブラリを置き換える・インポート・曲を外す・場所を付け替えるなど）ため、1曲ごとに、解析する前に、まだ解析していない曲のまま（ライブラリにあり、パス・長さが一覧を読んだ時と同じ）かを確かめ、変わった曲は飛ばす。保存する前にも確かめ、解析している間に変わった曲（場所を付け替えたなど）の結果は捨てる。一覧を終えたら、解析していない曲を読み直して続ける（解析の途中に読み込んだ曲も解析する）。読めなかったファイルは、同じ実行の中では繰り返さない（`music_analysis::analyze_pending`）
  - 設定画面の数は、`MusicAnalysisProgress`のほか、`LibraryChanged`でも取り直す（解析していない間に、ライブラリを置き換えた時など）
- 選曲（`ai_shuffle::pick`）: 見つからない曲・今の曲・避ける曲を除き、選び方に合う上位20曲からランダムに選ぶ（同点の並びはランダム）。選び方に合う曲がなければ、残りの曲からランダムに選ぶ
  - `similar`: テンポ（倍・半分も同じとみなし、10%以上違うと0）×2・キー（Camelotで同じ番号が1、隣が0.7、2つ隣が0.3）×1.5・ジャンル1.5・アーティスト1・年（5年以内）0.5の合計が0より大きい曲を、合計の大きい順に。値のない項目は数えない。アーティスト・ジャンルは、複数の値のどれかが同じなら同じ
  - `frequentlyPlayed`: 再生回数が1以上の曲を、多い順に
  - `rarelyPlayed`: 再生回数の少ない順。同じなら、最後に再生したのが古い順（一度も再生していない曲が先）

### ファイルの整理（タグに基づくリネーム・移動）

選んだ曲のファイルを、書式に従って、その曲のあるライブラリフォルダの中でリネーム・移動する（`file_organize.rs`。ADR-052）か、音楽フォルダへ集める（ADR-070）。

| コマンド               | 引数                                  | 戻り値           | 内容                                                                                                                                                                                        |
| ---------------------- | ------------------------------------- | ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `plan_file_organize`   | `trackIds`, `template`, `destination` | `OrganizePlan`   | 整理の計画（曲ごとの、今の場所 → 整理後の場所と、動かすかどうか）を返す。ファイルは動かさない                                                                                               |
| `organize_files`       | `trackIds`, `template`, `destination` | `OrganizeResult` | 計画を立て直し、動かせる曲だけを移す。移せなかった曲は理由を結果に入れて、残りを続ける。曲ごとに`OrganizeProgress`を送る。1曲でも移すと`LibraryChanged`を送る。ほかの整理が実行中なら`BUSY` |
| `cancel_file_organize` | なし                                  | `void`           | 実行中の整理を、次の曲の前で中止する（移している曲は移し終える。中止するまでに移した曲は、移したまま）。実行中でなければ何もしない                                                          |

- `destination`（`OrganizeDestination`）: `libraryFolder`（曲のあるライブラリフォルダの中。書式は`template`） | `musicFolder`（音楽フォルダへ集める。`template`は使わず、設定の音楽フォルダの書式`musicFolderTemplate`を使う。音楽フォルダが未設定・見つからない場合は`NOT_FOUND`）
- `OrganizePlan`: `entries: OrganizeEntry[]`（選んだ順）, `copyCount`・`copyBytes`（ボリュームをまたぐため、コピーしてから元を消す曲の数と、要る容量。歌詞ファイルを含む。音楽フォルダへ集める時だけ）, `freeBytes`（音楽フォルダのドライブの空き容量。音楽フォルダへ集める時だけ。取得できなければ`null`）。`OrganizeEntry`: `{ trackId, currentPath, newPath: string | null, status }`。`currentPath`は曲のあるライブラリフォルダからの場所（表示用。フォルダの外の曲は、ファイルのパス）、`newPath`は移す先の基準のフォルダ（ライブラリフォルダか音楽フォルダ）からの場所
- `status`（`OrganizeStatus`）: `move`（動かす）・`unchanged`（すでに書式どおりの場所にある）・`outsideLibrary`（ライブラリフォルダの外にある）・`missing`（ファイルが見つからない）・`targetExists`（移動先に同じ名前のファイルがある）・`targetRegistered`（移動先の場所を、ライブラリの見つからない曲が使っている。ファイルはない）・`sameTarget`（選んだ曲の中に、同じ移動先になる曲がある）。動かすのは`move`だけ。移せなかった曲のために作ったフォルダは、空なら片付ける
- `OrganizeResult`: `movedCount`, `skippedCount`（`move`・`unchanged`以外の数）, `failedCount`, `errors[]`（`場所: 理由`。歌詞ファイルだけを移せなかった場合と、元のファイルを消せなかった場合も入る）, `cancelled`（途中で中止したか）
- 入力の誤り（曲の指定がない・IDの形が違う・書式の誤り）は`VALIDATION`。書式の誤りは、理由をメッセージで返す（画面は、そのまま表示する）
- 書式（`Template`。255文字まで）
  - `%名前%`が項目: `title`・`artist`・`album`・`albumartist`・`genre`・`year`・`track`・`disc`・`filename`（今のファイル名。拡張子を除く）。名前の大文字と小文字は区別しない。`%%`は`%`。ほかの文字は、そのまま書く
  - `/`（`\`も同じ）で区切ると、フォルダの階層になる。最後の区切りより後ろがファイル名で、項目を1つ以上入れる（ないと、どの曲も同じ名前になる）。拡張子は、元のファイルのまま
  - `/`を含む書式は、ライブラリフォルダからの場所（先頭に`/`だけを付けると、ライブラリフォルダの直下）。`/`を含まない書式は、今のフォルダのまま、ファイル名だけを変える
  - `[ ]`で囲んだ部分は、中の項目のどれにも値がない曲では省く（`[%disc%-]%track% %title%`。入れ子にはできない）。値がなくて空になった階層は省き、ファイル名が空になる曲は、今のファイル名のままにする
  - 値のない項目: タイトルは今のファイル名、アルバムアーティストは、コンピレーションの曲は`Various Artists`（一覧のまとめ方と同じ。ADR-093）、ほかの曲はアーティスト。それもなければ`Unknown Title`・`Unknown Artist`・`Unknown Album`・`Unknown Genre`（デバイスへの転送と同じ、言語によらない名前）。年・トラック番号・ディスク番号は、何も書かない。トラック番号は2桁にそろえる（`01`）。複数の値を持つアーティスト・ジャンルは、つないだ文字列（`A; B`）のまま使う
  - フォルダ名・ファイル名は、デバイスへの転送と同じ規則で、ファイル名に使える形にする（`device_sync::sanitize_component`。NFCにそろえ、使えない文字を`_`にし、前後のドット・空白を除き、80文字で切る）。値の中の`/`は、階層にしない
- 移動先の判定
  - 曲のあるライブラリフォルダは、曲のパスがフォルダのパスで始まるかで決める（パスの要素の単位）。どのフォルダにも属さない曲は、動かさない（音楽フォルダへ集める時は、動かす）
  - 音楽フォルダへ集める時は、どの曲も音楽フォルダからの書式どおりの場所へ移す（書式に`/`がなくても、音楽フォルダの直下。音楽フォルダの中の曲も、書式どおりに並べ直す）。曲のファイルと音楽フォルダが別のボリューム（`dev`が違う）なら、コピーで移す（Unix以外は、いつもコピー）
  - 整理後の場所が今の場所と同じ（文字の形（NFC・NFD）だけが違う場合を含む）なら、`unchanged`
  - 選んだ曲の中で移動先が重なる曲は、どれも動かさない（大文字と小文字・文字の形の違いは、同じ場所とみなす）
  - 移動先に何かある曲と、移動先がライブラリのほかの曲（見つからない曲を含む）の場所として登録されている曲は、動かさない。名前の大文字と小文字だけを変える場合（移動先が、動かすファイル自身）は、動かせる
- 一緒に動かすもの
  - 曲と同じフォルダにある、同じ名前の歌詞ファイル（`.lrc`。`get_track_lyrics`が読むもの）は、曲と同じ名前で移す。移動先がふさがっている場合は、曲も動かさない（`targetExists`）
  - フォルダの画像（`cover.jpg`など。`album_art.rs`が使う名前）は、元のフォルダに音楽ファイルが残らず、移した曲の移動先が1つのフォルダで、そのフォルダへ移ってきた曲がすべて同じフォルダから来た場合に移す。移動先に同じ名前のファイルがあれば、移さない。ライブラリフォルダの外から集めた曲のフォルダの画像は、コピーするだけで、元を残す（アプリの領域ではないフォルダから、曲のほかのファイルを動かさない。ADR-070）
  - 曲がなくなって空になったフォルダは、上へさかのぼって消す（`.DS_Store`・`Thumbs.db`・`desktop.ini`だけが残るフォルダも、空とみなす。ライブラリフォルダ自体は消さない。ライブラリフォルダの外の曲の元のフォルダは消さない）。集め終わって空になったライブラリフォルダは、登録したまま残す
- 実行（`organize_files`）
  - 再スキャン（自動のものを含む）と同時に動かないよう、`library_scan_lock`を取ってから計画を立て直す
  - ファイルは、上書きしない方法で移す: ハードリンクを作ってから元を消す（リンクは、移動先があると失敗する）。ハードリンクを作れないファイルシステム（FAT32・exFATなど）では、移動先がないことを確かめてから`rename`する。移せるのは、同じボリュームの中だけ
  - 50曲ごとに、ファイルを移してから、DBの場所（`file_path`・`file_name`・`file_modified_at`）をトランザクションで書き換える（`repository::relink_track`。トラックのID・お気に入り・再生回数・プレイリストへの登録は変えない）。書き換えられなかった曲は、ファイルを元の場所へ戻す
  - ボリュームをまたぐ曲（音楽フォルダへ集める時）: 始める前に、要る容量（64 MiBの余裕を足す）と音楽フォルダのドライブの空き容量を比べ、足りなければ何も移さずに`VALIDATION`。曲（と歌詞ファイル）を別名（`.<UUID>.copying.part`）に書いてから上書きしない方法で置き（`file_organize::copy_no_replace`。取り込みのコピーと同じ）、大きさが元と同じかを確かめて、ディスクへ書き出す（`sync_all`。書き出す前に電源が落ちる・ドライブが外れると、コピーが欠けたまま元だけがなくなるため） → DBの場所を書き換える → 元の曲（とコピーした歌詞ファイルの元）を消す（`library::discard_track_file`。macOSではゴミ箱へ移し、ほかのOSでは削除する）。DBを書き換えられなかった曲は、コピーを消す（元は残る）。元を消せなかった曲は、コピー先へ移した曲として扱い、理由を`errors`に入れる。フォルダの画像は、コピーしてディスクへ書き出してから元を消す（ライブラリフォルダの外から集めた曲の画像は、元を残す）
  - 曲ごとに`OrganizeProgress`（`{ current, total, currentFile }`）を送る。`cancel_file_organize`で、次の曲の前で止まる（`cancelled`）
  - 終わったら、アルバムアートのキャッシュを捨てる（フォルダの画像を使う曲は、フォルダが変わると画像も変わるため）

### プレイリスト

| コマンド                      | 引数                                        | 戻り値                          |
| ----------------------------- | ------------------------------------------- | ------------------------------- |
| `create_playlist`             | `name`                                      | `Playlist`                      |
| `create_playlist_with_tracks` | `name`, `trackIds`                          | `Playlist`                      |
| `get_playlists`               | なし                                        | `Playlist[]`                    |
| `get_playlist_tracks`         | `playlistId`                                | `Track[]`                       |
| `rename_playlist`             | `playlistId`, `name`                        | `void`                          |
| `set_playlist_description`    | `playlistId`, `description`                 | `void`                          |
| `delete_playlist`             | `playlistId`                                | `void`                          |
| `add_tracks_to_playlist`      | `playlistId`, `trackIds`                    | `number`                        |
| `remove_tracks_from_playlist` | `playlistId`, `trackIds`                    | `number`                        |
| `restore_playlist_tracks`     | `playlistId`, `tracks`（`PlaylistTrack[]`） | `number`                        |
| `reorder_playlist_tracks`     | `playlistId`, `trackIds`                    | `void`                          |
| `get_playlist_folders`        | なし                                        | `PlaylistFolder[]`              |
| `create_playlist_folder`      | `name`                                      | `PlaylistFolder`                |
| `rename_playlist_folder`      | `folderId`, `name`                          | `void`                          |
| `delete_playlist_folder`      | `folderId`                                  | `void`                          |
| `move_playlist`               | `playlistId`, `folderId`                    | `void`                          |
| `reorder_playlists`           | `playlistIds`                               | `void`                          |
| `reorder_playlist_folders`    | `folderIds`                                 | `void`                          |
| `import_m3u_playlists`        | なし                                        | `M3uImportResult[]`             |
| `export_playlist_m3u`         | `playlistId`, `relativePaths`               | `M3uExportResult \| null`       |
| `export_all_playlists_m3u`    | `relativePaths`                             | `PlaylistsExportResult \| null` |

`add_tracks_to_playlist`は、複数のトラックを渡した順に1つのトランザクションで追加する。すでに入っているトラックは飛ばし、追加したトラック数を返す。見つからないトラックがある場合は`NOT_FOUND`で、1曲も追加しない。

- 1つのプレイリストに、同じ曲は1回だけ入る（`playlist_tracks`の主キーは`(playlist_id, track_id)`。ADR-043）
- `remove_tracks_from_playlist`は、複数のトラックを1つのトランザクションで外し、残った曲の位置を詰める。入っていないトラックは飛ばし、外したトラック数を返す
- `restore_playlist_tracks`は、外した曲を元の位置へ戻す（通知の「元に戻す」。ADR-145）。`tracks`は、外す前の位置と追加日時（フロントが、外す前のプレイリストから控える）。位置の小さい順に、その位置へ入れ（プレイリストの長さより後ろの位置は末尾）、全体の位置を連番に振り直す。追加日時は、そのまま保存する（日時として読めない値と、負の位置は`Validation`）。すでに入っている曲と、ライブラリにもうない曲は飛ばし、戻したトラック数を返す
- `create_playlist_with_tracks`は、渡した曲を渡した順に入れたプレイリストを作る（再生キューの保存に使う）。同じ曲は最初の1回だけを入れる。見つからない曲がある場合は`NOT_FOUND`で、プレイリストを作らない
- `set_playlist_description`は、説明を変える（前後の空白を除く。空・`null`は説明なし。1000文字まで）

プレイリストのフォルダと並び順（ADR-043）:

- `PlaylistFolder`: `{ id, name, position, createdAt }`。フォルダは1階層（フォルダの中にフォルダは作らない）。名前は必須・100文字まで（同じ名前のフォルダを作れる）
- `move_playlist`は、プレイリストをフォルダへ移す（`folderId`が`null`なら、フォルダの外へ出す）。手動の並び順では、移した先のいちばん後ろに置く。プレイリスト・フォルダが見つからなければ`NOT_FOUND`
- `delete_playlist_folder`は、フォルダだけを消す。中のプレイリストは、フォルダの外へ出る
- `reorder_playlists`・`reorder_playlist_folders`は、渡した順に`position`を0から振り直す（手動の並び順）。プレイリストの`position`は同じフォルダの中で比べるため、1つのフォルダ（またはフォルダの外）のプレイリストを渡す。見つからないIDは無視する
- 新しいプレイリスト・フォルダの`position`は、いちばん後ろ（今の最大値の次）にする
- 並び順（名前・作成日の新しい順・手動）の選択と、閉じているフォルダは、フロントエンドがlocalStorageに保存する（`get_playlists`・`get_playlist_folders`は、並び順に関わらず同じ内容を返す）

M3Uの読み込み・書き出し（ADR-032）:

- `import_m3u_playlists`は、Rust側でファイルを選ぶダイアログ（`.m3u`・`.m3u8`。複数選べる）を開き、選んだファイルごとにプレイリストを作る。選ばなかった場合は空の配列を返す
  - `M3uImportResult`: `{ fileName, playlistId: string \| null, playlistName: string \| null, addedCount, duplicateCount, unmatchedCount, unmatched: string[], error: string \| null }`
  - 文字コードは自動で判定する（BOM → UTF-8 → Shift_JIS）。`#`で始まる行と空行は読み飛ばす
  - 曲の場所は、ライブラリの曲のパスと突き合わせる。そのまま一致する曲がなければ、ファイル名が同じ曲のうち、上のフォルダの名前がいちばん長く一致する曲（同じ長さで複数あれば、対応を付けない）
  - プレイリストの名前は、ファイル名（拡張子を除く。使えない文字は`_`）。同じ名前があれば`名前 (2)`のように番号を付ける。名前は、番号を付けた後も100文字（`playlist_name`の上限。バイト数ではなく文字数）に収まるよう、長い名前の後ろを切る
  - 対応する曲が1つもない場合・ファイルを読めない場合（`error`）は、プレイリストを作らない（`playlistId`は`null`）。同じ曲の2回目以降は入れず、`duplicateCount`に数える。`unmatched`は、対応が付かなかった行の先頭200件
- `export_playlist_m3u`は、Rust側で保存先を選ぶダイアログを開き、プレイリストをUTF-8の拡張M3U（`#EXTINF`付き・改行はCRLF）で書き出す。`relativePaths`が`true`なら、曲の場所を書き出し先のフォルダからの相対パスで書く（共通するフォルダがない曲は絶対パス）。拡張子がM3Uでなければ`.m3u8`を付ける（付けた名前のファイルがあれば、ダイアログで上書きを確かめていないため`VALIDATION`）。保存先を選ばなかった場合は`null`を返す。CUEシートの曲は書かない（ほかのアプリが読めるファイルがない。`trackCount`にも数えない。ADR-123）
- `export_all_playlists_m3u`は、Rust側で書き出すフォルダを選ぶダイアログを開き、通常のプレイリストをまとめて、`export_playlist_m3u`と同じ形のM3U8で書き出す（`playlist_export.rs`。ADR-087。オートプレイリストは書き出さない）。プレイリストのフォルダは、選んだフォルダの中のフォルダにし、名前はファイル名に使える形にする（デバイスへの転送と同じ`sanitize_component`）。同じ場所になるプレイリストは、番号を付けた名前にする（大文字と小文字は区別しない）。同じ名前のファイルは置き換え（一時ファイルに書いてから置き換える）、ほかのファイルは消さない。`relativePaths`が`true`なら、曲の場所を書き出したファイルのフォルダからの相対パスで書く。結果は`{ folder, playlistCount }`（`playlistCount`が0なら、何も書いていない）。フォルダを選ばなかった場合は`null`
  - `M3uExportResult`: `{ fileName, trackCount }`

### オートプレイリスト

条件で曲を集めるプレイリスト（ADR-042）。通常のプレイリストとは別の表（`smart_playlists`）・別のコマンドで扱う（ADR-127）。曲の一覧は持たず、曲の追加・削除・並べ替え・フォルダはない。

| コマンド                          | 引数                                     | 戻り値                    |
| --------------------------------- | ---------------------------------------- | ------------------------- |
| `get_smart_playlists`             | なし                                     | `SmartPlaylist[]`         |
| `create_smart_playlist`           | `name`, `rules`                          | `SmartPlaylist`           |
| `update_smart_playlist`           | `smartPlaylistId`, `name`, `rules`       | `void`                    |
| `update_smart_playlist_info`      | `smartPlaylistId`, `name`, `description` | `void`                    |
| `reorder_smart_playlists`         | `smartPlaylistIds`                       | `void`                    |
| `delete_smart_playlist`           | `smartPlaylistId`                        | `void`                    |
| `get_smart_playlist_tracks`       | `smartPlaylistId`                        | `Track[]`                 |
| `count_smart_playlist_tracks`     | `rules`                                  | `number`                  |
| `reshuffle_smart_playlists`       | なし                                     | `void`                    |
| `save_smart_playlist_as_playlist` | `smartPlaylistId`, `name`                | `Playlist`                |
| `export_smart_playlist_m3u`       | `smartPlaylistId`, `relativePaths`       | `M3uExportResult \| null` |

- `get_smart_playlists`は、手動の並び順（`position`）で返す。表示の並び順（名前・作成日・手動）は、フロントエンドが選び、localStorageに保存する（プレイリストとは別。`playlistSidebar.smartSort`）
- `create_smart_playlist`は、手動の並び順のいちばん後ろに置く。`update_smart_playlist`は名前と条件、`update_smart_playlist_info`は名前と説明を変える（説明は前後の空白を除き、空・`null`は説明なし。1000文字まで）。見つからなければ`NOT_FOUND`（通常のプレイリストのIDも`NOT_FOUND`）
- `reorder_smart_playlists`は、渡した順に`position`を0から振り直す。見つからないIDは無視する
- `delete_smart_playlist`は、デバイスの選択も消す（外部キーのCASCADE）。ほかのオートプレイリストの条件にしていても、条件は残す（曲のないオートプレイリストとして扱う）
- `get_smart_playlist_tracks`は、呼ぶたびに条件から求める（評価・再生回数・タグの変更に追随する）。見つからなければ空の配列
- `save_smart_playlist_as_playlist`は、今の条件に合う曲を、今の並び順のまま入れた通常のプレイリストを作る（名前は前後の空白を除き、そのまま使う）。作ったプレイリストは、その後の変更に追随しない
- `export_smart_playlist_m3u`は、`export_playlist_m3u`と同じ形で、今の条件に合う曲を書き出す

条件（ADR-042）:

- 条件は`SmartRules`: `{ matchMode: 'all' | 'any', rules: SmartRule[], order: { field, descending }, limit: number | null }`。`smart_playlists.rules`にJSONで保存する
  - `SmartRule`は、`kind`で種類を分ける
    - `{ kind: 'text', field, op, value }`: `field`は`title`・`artist`・`albumArtist`・`album`・`genre`・`composer`・`grouping`・`comment`・`format`・`path`（ファイルの場所）。`op`は`contains`・`notContains`・`is`・`isNot`・`startsWith`・`endsWith`・`isEmpty`・`isNotEmpty`。検索と同じ正規化（大文字と小文字・全角と半角・ひらがなとカタカナをそろえる）をして比べる。値のない項目は、空の文字列として比べる（「〜ではない」「〜を含まない」に合う）
    - `artist`・`genre`・`composer`は複数の値を持てるため、値のどれかが条件に合うかで比べる（「ジャンルがRock」は、`Rock; Pop`の曲にも合う。分ける前の文字列そのものが合う場合も、合うとみなす。`notContains`・`isNot`は、どの値も合わない曲）
    - `{ kind: 'number', field, op, value, valueTo }`: `field`は`rating`・`year`・`playCount`・`skipCount`・`duration`（秒）・`trackNumber`・`discNumber`・`bitrate`（kbps）・`bpm`（タグのBPM）・`analyzedBpm`（曲の解析のテンポ。四捨五入した整数で比べる）・`sampleRate`（Hz。画面はkHzで入力する）・`bitDepth`・`channels`。`op`は`is`・`isNot`・`atLeast`・`atMost`・`between`（`value`以上・`valueTo`以下）・`isEmpty`・`isNotEmpty`（値がないか。`value`は使わない。ADR-181）。評価・再生回数・スキップ回数は、値がなければ0として比べる。ほかの項目の値のない曲は、`isNot`・`isEmpty`にだけ合う。`isEmpty`は、0も値がないものとして扱う（タグに0と書かれたトラック番号など）。必ず値を持つ項目（評価・再生回数・スキップ回数）には、画面で`isEmpty`・`isNotEmpty`を出さない
    - `{ kind: 'date', field, op, days, from, to }`: `field`は`createdAt`（追加日）・`lastPlayedAt`（最終再生日）。`op`は`inLast`（過去`days`日以内）・`notInLast`（過去`days`日より前。日付のない曲＝未再生の曲を含む）・`between`（`from`の日から`to`の日まで。ADR-181）・`isEmpty`・`isNotEmpty`。`from`・`to`は`YYYY-MM-DD`か`null`（`null`の側は限らない。`between`のほかでは使わない）。両端の日を含み、日の境目は手元の時間帯で決める。日付のない曲は、どの期間にも入らない
    - `{ kind: 'favorite', value }`: お気に入りかどうか
    - `{ kind: 'compilation', value }`: コンピレーションの印があるか（ADR-093・ADR-181）
    - `{ kind: 'albumArt', value }`・`{ kind: 'lyrics', value }`: アルバムアート・歌詞があるか（ADR-192）。埋め込みでも、フォルダのファイル（`cover.jpg`など・同じ名前の`.lrc`）でも「ある」とする。フォルダをまだ確かめていない、埋め込みのない曲は、「ある」「ない」のどちらにも入らない
    - `{ kind: 'inMusicFolder', value }`: 音楽フォルダの中にあるか（曲の場所が、音楽フォルダのパス＋区切り文字で始まるか。音楽フォルダが未設定なら、どの曲も中にない。ADR-084）
    - `{ kind: 'key', op, value }`: 曲の解析のキー（`value`は、主音の0〜11。短調は12を足す。ADR-115）。`op`は`is`・`isNot`（解析していない曲を含む）・`isEmpty`（解析していない・キーを決められなかった曲）・`isNotEmpty`
    - `{ kind: 'missing', value }`: ファイルが見つからない曲か（`tracks.missing_since`。ADR-023）
    - `{ kind: 'playlist', op, playlistId }`: 通常のプレイリストに入っているか（`op`は`is`・`isNot`。ADR-116）。入れてある曲で比べる。消したプレイリストは、曲のないプレイリストとして扱う（`is`は曲なし、`isNot`はすべての曲）
    - `{ kind: 'smartPlaylist', op, playlistId }`: ほかのオートプレイリストの曲か（ADR-127）。その条件に合う曲（上限・並び順を含めて求めた曲）で比べる。消したオートプレイリストは、曲のないものとして扱う。`playlistId`に、種類の違うもの（`playlist`にオートプレイリスト、`smartPlaylist`に通常のプレイリスト）のIDを入れた条件は、曲なしとして扱う
    - `{ kind: 'group', matchMode, rules }`: 条件のまとまり（ADR-181）。中の条件（`rules`）を、まとまりの`matchMode`で組み合わせる（「Aかつ（BまたはC）」）。1段だけで、まとまりの中にまとまりは入れられない
  - `matchMode`が`all`ならすべての条件に合う曲（条件がなければ、すべての曲）、`any`ならいずれかの条件に合う曲（条件がなければ、曲なし）
  - `order.field`は`random`・`title`・`artist`・`album`・`createdAt`・`lastPlayedAt`・`playCount`・`rating`・`year`・`duration`。同じ値の曲は、アーティスト → アルバム → アルバムの中の順に並べる。`limit`があれば、この並びの先頭からその曲数までにする
  - 検証: 条件は50個まで（まとまりの中も合わせて数える）、文字列は255文字まで、数値は0〜1000000（評価は半分の星の単位で0〜10）、日数は1〜36500、期間の日付は1900〜2999年の実在する日付で、`from`・`to`のどちらかが要り、`from`は`to`以前、キーは0〜23、まとまりには条件が1つ以上、プレイリスト・オートプレイリストのIDはUUID、`limit`は1〜100000。違反は`VALIDATION`
  - `create_smart_playlist`・`update_smart_playlist`は、条件にしたプレイリスト・オートプレイリストがない場合・そのオートプレイリスト自身を条件にする場合・条件にしたオートプレイリストが（ほかのオートプレイリストを通してでも）このオートプレイリストを条件にしている場合も`VALIDATION`（`smart_playlist::validate_playlist_references`）。保存してある条件が循環していても（ほかの版で保存したなど）、曲を求めるのは止まる（循環した所は、曲のないオートプレイリストとして扱う）
- ランダムな並び（`order.field`が`random`）は、種と曲のIDから決める。種は起動のたびに変わり、`reshuffle_smart_playlists`でも変わる（すべてのオートプレイリストの並びが変わる）。種が同じ間は、何度取得しても同じ並びになる
- `count_smart_playlist_tracks`は、保存する前の条件に合う曲数を返す（`limit`があれば、それを超えない）
- 保存してある条件を読めない場合（新しいバージョンで足した項目を含む条件を、前のバージョンで開いた場合など）は、`matchMode: 'any'`で条件のないオートプレイリスト（曲なし）として返す（条件を編集し直せる）
- デバイスへの転送・M3U8の書き出し・ライブラリのXMLの書き出しでは、その時点で条件に合う曲を、条件の並び順で使う（M3U8の一括書き出しには含めない）

### アルバムアート

表示する画像は、ファイルに埋め込まれた画像を優先し、なければ同じフォルダの画像を使う（ADR-035）。

| コマンド             | 引数                | 戻り値                   | 備考                                                                                                                                                                             |
| -------------------- | ------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_album_art_info` | `trackId`           | `AlbumArtInfo \| null`   | 表示している画像が、どこの画像か・種類・大きさを、ファイルから読む。アートがなければ`null`                                                                                       |
| `pick_album_art`     | なし                | `PickedAlbumArt \| null` | Rust側で画像を選ぶダイアログを、呼んだウィンドウ（編集画面）の上に開き、画像を確かめて預かる（ファイルへは書き込まない）。選び直すと、前の画像は捨てる。選ばなかった場合は`null` |
| `set_album_art`      | `trackIds`, `token` | `BulkUpdateResult`       | 預かった画像（`pick_album_art`の`token`）を、各トラックのファイルに埋め込む。預かっていない`token`（選び直した・編集画面を閉じた）は`VALIDATION`                                 |
| `remove_album_art`   | `trackIds`          | `BulkUpdateResult`       | 各トラックのファイルから、埋め込みの画像をすべて取り除く。埋め込みの画像がないトラックは書き換えず、件数に数えない                                                               |

- 画像の変更は、曲の情報の編集画面の「アルバムアート」のタブで行い、「保存」で書き込む（下の「曲の情報の編集画面」。ADR-094）。選んだ画像はRust側が1つだけ預かり（`PendingAlbumArt`）、編集画面を閉じると捨てる
- `PickedAlbumArt`: `{ token, dataUrl, mimeType, size, width: number \| null, height: number \| null }`（`dataUrl`は見本に出す`data:`のURL。画像のデータを、WebViewからRust側へ渡すことはない）
- `set_album_art`・`remove_album_art`は、書き換えた曲があれば`TracksEdited`（`albumArt: true`）を送る（メインウィンドウが、表示中の画像を読み直す）
- `AlbumArtInfo`: `{ source: 'embedded' \| 'folder', fileName: string \| null, mimeType, size, width: number \| null, height: number \| null }`（`fileName`は、フォルダの画像のファイル名。`size`はバイト。幅・高さは、JPEG・PNGのヘッダーから読む）
- 埋め込みの画像: タグの画像のうち、フロントカバー（なければ最初の画像）を表示する。`set_album_art`は、その画像を置き換える（なければ、フロントカバーとして追加する）。裏ジャケットなどのほかの画像は残す。APEv2タグ（WavPack・APE）では、`Cover Art (Front)`の項目（値は「ファイル名・区切りの0・画像データ」）に書き、ファイル名は`Cover Art (Front).jpg`のように付ける（ファイル名の拡張子から画像の種類を決めるアプリがあるため）
- 埋め込める画像は、JPEG・PNG（拡張子ではなく、中身で判定する）で、10MBまで。縮小・再圧縮はせず、そのまま埋め込む。それ以外は`VALIDATION`で、ファイルは書き換えない
- フォルダの画像: 音楽ファイルと同じフォルダにある、`cover`・`folder`・`front`・`album`・`albumart`（この順に優先）という名前の`.jpg`・`.jpeg`・`.png`（この順に優先）。大文字と小文字は区別しない。10MBを超えるファイル・JPEGでもPNGでもないファイルは使わず、次の候補を使う
- 書き込めなかったトラック（ファイルが見つからないなど）は、理由を結果の`errors`に入れて残りを続ける。書き込んだトラックは、ファイルのサイズ・更新日時を記録し（再スキャンで変更とみなさない）、アルバムアートのキャッシュから捨てる。タグのほかの項目・`updated_at`は変えない

### ほかのプレーヤーからの取り込み

| コマンド             | 引数               | 戻り値                           |
| -------------------- | ------------------ | -------------------------------- |
| `import_library_xml` | `includePlaylists` | `LibraryXmlImportResult \| null` |

iTunes形式のライブラリXML（MusicBee・iTunes / ミュージックが書き出す）から、ファイルのタグに入っていない値を取り込む（ADR-033）。

- Rust側でファイルを選ぶダイアログ（`.xml`）を開く。選ばなかった場合は`null`を返す。取り込んだ後、`LibraryChanged`を送る
- `LibraryXmlImportResult`: `{ fileName, trackCount, matchedCount, updatedCount, unmatchedCount, unmatched: string[], playlistCount, skippedPlaylistCount }`（`trackCount`は、XMLの中の、ファイルの場所がある曲数。`unmatched`は、対応が付かなかった曲の場所の先頭200件）
- 曲は、XMLの`Location`とライブラリの曲のパスを、M3Uの読み込みと同じ方法で突き合わせる
- 対応が付いた曲は、再生回数（`Play Count`）・スキップ回数（`Skip Count`）を多い方、最後に再生した日時（`Play Date UTC`）を新しい方、追加した日時（`Date Added` → `created_at`）を古い方にする。`Loved`・`Favorited`が真の曲は、お気に入りにする。更新日時（`updated_at`）・再生履歴は変えない
  - 多い方にするため、再生回数をリセットした曲（ADR-183）は、XMLの回数に戻る
  - XMLの再生回数・スキップ回数は、負の値を0、2147483647（`playCount`・`skipCount`の上限。下の「再生回数・スキップ回数・再生履歴」）を超える値を2147483647にして取り込む
- `includePlaylists`が`true`なら、XMLのプレイリストごとにプレイリストを作る（対応が付いた曲だけを、XMLの順で。同じ名前があれば、M3Uの読み込みと同じく番号を付け、100文字に収める）。対応する曲が1つもないプレイリストは作らず、`skippedPlaylistCount`に数える。ライブラリ全体（`Master`）・決まったプレイリスト（`Distinguished Kind`）・フォルダ（`Folder`）は対象にしない
- プロパティリストとして読めないファイル・曲が1つもないファイルは`VALIDATION`
- 曲の値とプレイリストは、1つのトランザクションで書く。途中で失敗した場合は何も変えない（取り込み直しても、途中まで作ったプレイリストの複製ができない）。突き合わせた後にライブラリから外された曲は、値もプレイリストも飛ばす

### ライブラリの書き出し（ADR-121）

| コマンド         | 引数                     | 戻り値                        |
| ---------------- | ------------------------ | ----------------------------- |
| `export_library` | `format: 'xml' \| 'csv'` | `LibraryExportResult \| null` |

ライブラリ（DBの記録。ファイルのタグは読まない）を、Rust側の保存のダイアログで選んだファイルへ書き出す（`library_export.rs`）。設定の「ライブラリ」から使う。

- 保存先を選ばなかった場合は`null`。拡張子のない名前は、拡張子を足す（足した名前のファイルがある場合は`VALIDATION`）。同じフォルダの一時ファイル（`.muspice-export-<UUID>.tmp`。利用者のファイルと重ならない名前）に書いてから置き換える
- `LibraryExportResult`: `{ path, trackCount, playlistCount }`（CSVの`playlistCount`は0）
- XML: iTunes形式のプロパティリスト。`Tracks`（キーは曲の番号）の値は`Track ID`・`Persistent ID`（曲のIDの先頭16桁の16進数）・`Name`・`Artist`・`Album Artist`・`Composer`・`Album`・`Grouping`・`Genre`・`Kind`・`Size`・`Total Time`（ミリ秒）・`Disc Number`・`Track Number`・`Year`・`BPM`・`Date Modified`・`Date Added`・`Bit Rate`・`Sample Rate`・`Comments`・`Play Count`・`Play Date UTC`・`Skip Count`・`Rating`（0〜100。半分の星の単位を10倍）・`Loved`・`Compilation`・`Sort Name`などの読み・`Location`（`file://localhost`で始め、英数字と`-._~/`のほかは`%XX`にしたURL）。値のない項目は書かない。`Playlists`は、ライブラリ全体（`Master`）・プレイリストのフォルダ（`Folder`）・プレイリスト（サイドバーの手動の並び順。フォルダの中のものは`Parent Persistent ID`）・オートプレイリスト（手動の並び順）の順。オートプレイリストは、書き出す時点で条件に合う曲の、通常のプレイリストとして書く（ADR-127）。音楽フォルダを設定していれば`Music Folder`も書く。日時（`<date>`）は秒まで（`2026-01-02T03:04:05Z`。秒の小数を書くと、Appleの`plutil`・Pythonの`plistlib`などが読めない）。CUEシートの曲は書かない（`Location`に書けるファイルがない。プレイリストからも除き、`trackCount`にも数えない。ADR-123）。このアプリの取り込み（`import_library_xml`）で読み戻せる
- CSV: 曲の一覧（UTF-8のBOM付き・CRLF）。列は、タイトル・アーティスト・アルバムアーティスト・アルバム・作曲者・グループ・ジャンル・年・トラック番号・ディスク番号・時間（`m:ss`）・評価（星の数。半分の星は`.5`）・お気に入り（`1`）・再生回数・スキップ回数・最終再生日・追加日（DBの値）・形式・ビットレート・サンプルレート・サイズ・場所。見出しはアプリの言語。`,`・`"`・改行を含む値は`"`で囲む。`=`・`+`・`-`・`@`・タブ・CRで始まる値は、表計算ソフトが式として実行しないよう、頭に`'`を付ける

### 再生・統計・システム

| コマンド                 | 引数                                                     | 戻り値                  |
| ------------------------ | -------------------------------------------------------- | ----------------------- |
| `save_playback_state`    | `cursor: PlaybackCursor`, `queue: PlaybackQueue \| null` | `void`                  |
| `get_playback_state`     | なし                                                     | `RestoredPlaybackState` |
| `get_resume_positions`   | なし                                                     | `ResumePosition[]`      |
| `save_resume_position`   | `position: ResumePosition`                               | `void`                  |
| `clear_resume_position`  | `trackId`                                                | `void`                  |
| `set_favorite`           | `trackIds: string[]`, `favorite: boolean`                | `void`                  |
| `set_rating`             | `trackIds: string[]`, `rating`                           | `SetRatingResult`       |
| `increment_play_count`   | `trackId`                                                | `PlayCountUpdate`       |
| `increment_skip_count`   | `trackId`                                                | `number`                |
| `get_favorite_tracks`    | なし                                                     | `Track[]`               |
| `get_most_played_tracks` | `limit?`                                                 | `Track[]`               |
| `get_play_history`       | なし                                                     | `PlayHistoryEntry[]`    |
| `reset_play_counts`      | `trackIds: string[]`                                     | `RemovedPlays`          |
| `delete_play_history`    | `entryIds: number[]`                                     | `RemovedPlays`          |
| `restore_plays`          | `removed: RemovedPlays`                                  | `PlayStatsChange[]`     |
| `clear_play_history`     | なし                                                     | `number`                |
| `show_in_folder`         | `trackId`                                                | `void`                  |
| `copy_tracks`            | `trackIds: string[]`                                     | `CopiedTracks`          |
| `attach_files_to_drag`   | `trackIds: string[]`                                     | `void`                  |
| `open_project_page`      | なし                                                     | `void`                  |
| `log_frontend_message`   | `level: 'error' \| 'warn'`, `message`                    | `void`                  |

`copy_tracks`は、曲のファイルと曲名の一覧（1行に1曲。`アーティスト - 曲名`）を、渡した順でOSのペーストボードへ入れる（macOS。ADR-190）。`CopiedTracks`は`copiedCount`（ファイルと曲名を入れた曲）・`missingCount`（見つからず、曲名だけを入れた曲）。CUEシートの曲は、音声ファイルとCUEシートを入れる（同じファイルは1回だけ）。ライブラリにない曲は飛ばし、1曲もなければ、ペーストボードを変えずに`NOT_FOUND`。

`attach_files_to_drag`は、始めたばかりの曲のドラッグに、`copy_tracks`と同じ内容（ファイルと曲名）を入れる（macOS。ADR-191）。ほかのアプリへ落とした時に使われる。ドラッグがもう終わっている時・見つからない曲だけの時は、何もしない（`copy_tracks`と違い、曲名だけは入れない）。macOS以外でも、何もしない。

`log_frontend_message`は、画面（WebView）で起きたエラー・警告を、アプリのログファイルに残す（ADR-089）。文は1行にして（改行は`|`に、ほかの制御文字は空白にする）4000文字で切り、1分に30件を超えた分は書かない。書き込む先はアプリのログだけで、WebViewから場所は選べない。メニューの「ヘルプ」→「ログのフォルダを開く」（`open_log_folder`）は、Rust側でログのフォルダを開く（コマンドではない）。

`set_rating`は、評価をファイルのタグへ書き込み、同じ値をDBに記録する（0は評価のタグを取り除く）。評価は半分の星の単位（0〜10。7は星3.5）で持つ（ADR-082）。評価は`ItemKey::Popularimeter`（ID3v2 `POPM` / Vorbis `RATING` / MP4 `rate` / RIFF `IRTD`）で読み書きし、インポート・再スキャン・`refresh_library_metadata`でタグから読み込む（読み書きは`rating_tag.rs`）。

- 複数の曲をまとめて指定できる（ADR-176）。1曲ずつ、曲のファイルのロック（`lock_track_file`）を取って、ファイルとDBに書く。付けられなかった曲は、DBも変えずに結果へ入れ、残りを続ける。曲が空・IDや評価の値が不正な時は、1曲も変えずに`VALIDATION`。同じIDは1曲として扱う
- `SetRatingResult`: `updatedTrackIds[]`, `failedTracks[]`（`{ trackId, error: AppError, currentRating: number | null }`。ファイルが見つからない曲・ライブラリにない曲は`NOT_FOUND`）。画面は、`updatedTrackIds`の曲と、`currentRating`のある曲だけ、キャッシュの評価を書き換える
- まとめて付けている間に、その中の曲へ別の評価を付け直した時は、後から付けた評価を残す（曲ごとに、最後に受け付けた`set_rating`の番号を持つ。先に受け付けた方は、その曲を飛ばし、`updatedTrackIds`にも入れない）。付け直した方が失敗した時は、先に受け付けた方が書いた評価が残っていることがあるため、DBの今の評価を`currentRating`で返す
- CUEシートの曲は、DBだけに記録する（ADR-123）
- 書く値は、MusicBee・MediaMonkeyと同じにする。ID3v2の`POPM`は、星0.5〜5を13・1・54・64・118・128・186・196・242・255で書く（整数の星は、Windows Media Playerと同じ1・64・128・196・255）。MP4の`rate`とVorbisコメント・APEv2タグの`RATING`は、0〜100の10刻み（星3.5は70）
- 読む時は、`POPM`をKodiと同じしきい値で半分の星にする（Picardの書き手`users@musicbrainz.org`は、星1つを51とする付け方で読み書きする）。0〜100の値は、近い方の半分の星にする
- 評価の数値の付け方は書き込んだアプリごとに違うため、すでに評価があるファイルではその書き手（`POPM`のemail）と再生回数のまま星の数だけを変え、ない場合はMusicBeeの書き手で書く
- Vorbisコメント（FLAC）とAPEv2タグ（WavPack・APE）は、書き手を付けない`RATING`に数値だけを書く（`RATING=70`）。すでに星の数の1〜5で書かれていれば、整数の星はその付け方を保ち、半分の星は0〜100で書く
- loftyは評価を整数の星にしてから扱うため、ID3v2の`POPM`とMP4の`rate`は、形式ごとのタグから元の値で読み、半分の星がある時は形式ごとのタグ（`Id3v2Tag`・`Ilst`）を組み立てて書く。評価以外の項目だけを保存しても、半分の星は変わらない。RIFF INFOの`IRTD`（WAVのID3v2に写すタグ）は、半分の星を切り上げた整数の星で書く
- loftyの汎用タグは、Vorbisコメントの数値だけの`RATING`を評価として読まず、書き出す時も変換しないため、`rating_tag.rs`で読み書きする（APEv2タグの`RATING`は、loftyに対応する項目がないため、`ape_tag.rs`が読み書きする）

`set_favorite`・`increment_play_count`（お気に入り・再生回数・再生履歴）とプレイリストは、タグでは持てないためDBだけに保存する。

お気に入り（ADR-031）:

- `set_favorite`は、渡したトラックをまとめてお気に入りにする（`favorite: true`）・お気に入りから外す（`false`）。お気に入りにした日時（`favorited_at`）も記録し、すでにお気に入りの曲は元の日時のままにする。更新日時（`updated_at`）は変えない。見つからないトラックがある場合は`NOT_FOUND`で、1曲も変えない
- `get_favorite_tracks`は、お気に入りの曲を、最近お気に入りにした順に返す（件数の上限はない。まとめてお気に入りにした曲は、アルバム・ディスク番号・トラック番号の順）

再生回数・スキップ回数・再生履歴（ADR-030）:

- `increment_play_count`は、再生回数を1増やし、最後に再生した日時を更新して、再生履歴（`play_history`）に1件加える（新しい再生回数と、記録した最後に再生した日時（`{ playCount, lastPlayedAt }`）を返す。フロントは、キャッシュにあるその曲をこの値で書き換える。2つの書き込みは1つのトランザクションで行い、片方だけを記録しない）。`increment_skip_count`は、スキップ回数を1増やす（新しいスキップ回数を返す。更新日時・再生履歴は変えない）
- 再生回数・スキップ回数の上限は2147483647（`Track`の`play_count`・`skip_count`はi32。`models::MAX_PLAY_COUNT`）。DBに上限を超える値が1曲でもあると、その曲を含む一覧を読めなくなるため、書く値は上限に収める（加算は上限で止め、再生履歴には加える。ライブラリのXMLの取り込みは上限に収める）。読む時には収めない
- どちらも、いつ呼ぶかはフロントの再生コントローラーが決める（`playTracker.ts`）
  - 再生回数: 実際に鳴らした時間の合計が、曲の長さの半分か4分（短いほう）に届いた時。シークで飛ばした分は含めない。曲の長さが分からなければ、4分か曲の終わり。同じ曲を頭から再生し直した場合（1曲リピートの繰り返し・「前へ」での頭出し）は、聴いた時間を数え直す
  - スキップ回数: 再生回数に数える前に、別の曲を再生し始めた時。鳴らした時間が2秒に満たない曲・最後まで再生された曲・停止・再生の失敗では数えない
- `get_play_history`は、再生履歴を新しい順に返す（件数の上限はない。同じ曲が何度も出る）。`PlayHistoryEntry`: `{ id: number, trackId: string, playedAt: string }`（`playedAt`はRFC 3339のUTC）。曲の情報は含めず、フロントが全曲の一覧（`get_all_tracks`のキャッシュ）からトラックIDで引く。ライブラリから外した曲の履歴は、外部キーで消える
- `get_most_played_tracks`は、再生回数の多い順（同じ回数なら、最近再生した曲が先）に返す（`limit`の既定は50）
- 取り消し（ADR-183）: 更新日時（`updated_at`）は、どれも変えない
  - `reset_play_counts`は、渡した曲の再生回数・スキップ回数を0、最後に再生した日時を値なしにする。再生履歴は消さない。見つからない曲がある場合は`NOT_FOUND`で、1曲も変えない。曲の右クリックのメニューの「再生回数をリセット」が呼ぶ
  - `delete_play_history`は、渡した履歴を消し、その分の再生回数を減らす。数えている履歴（曲の履歴の新しい方から、再生回数の数だけ）のうち、消した件数だけ減らす（リセットの前の履歴を消しても減らない）。最後に再生した日時は、その再生を消した時だけ、残る履歴の新しい日時にする（残る履歴がない・再生回数が0になった時は値なし）。スキップ回数は変えない。すでにない履歴は飛ばす。再生履歴の画面で選んだ行の、右クリックのメニューの「再生履歴から削除」とDelete・Backspaceキーが呼ぶ
  - `RemovedPlays`: `{ entries: PlayHistoryEntry[], changes: PlayStatsChange[] }`（消した履歴と、値が変わった曲。`reset_play_counts`の`entries`は空）。`PlayStatsChange`: `{ trackId, before: PlayStats, after: PlayStats }`、`PlayStats`: `{ playCount, skipCount, lastPlayedAt }`。フロントは、キャッシュの曲を`after`で書き換え、`changes`か`entries`があれば「元に戻す」の付いた通知を出す
  - `restore_plays`は、`RemovedPlays`を受け取って元に戻す（通知の「元に戻す」）。履歴は元のIDで戻す。回数は、減らした数（`before - after`）を今の回数に足し、最後に再生した日時は新しい方にする（取り消した後に再生・スキップした分は残る）。ライブラリにもうない曲は飛ばす。日時として読めない値・負の回数は`VALIDATION`
  - `clear_play_history`は、再生履歴をすべて消し、消した件数を返す。再生回数・最後に再生した日時は変えない。元に戻せないため、再生履歴の画面の「履歴をすべて削除...」が、先に確かめてから呼ぶ

再生状態の保存と復元（ADR-028）:

- `save_playback_state`は、再生状態をアプリデータ配下の`playback-state.json`に保存する。`PlaybackCursor`: `{ volume: number, shuffle: boolean, aiShuffle: boolean, repeat: 'off' \| 'all' \| 'one', currentIndex: number \| null }`（音量は0〜1に収める。`currentIndex`は、キューの中の再生していた曲の位置。キューの範囲を外れていれば`null`として保存する）。`PlaybackQueue`: `{ trackIds: string[], originalTrackIds: string[] \| null }`（再生する順と、シャッフル中だけ、シャッフルする前の順）。`queue`が`null`なら、保存してあるキューを変えない。トラックIDの形式でない値・50万曲を超えるキューは`VALIDATION`
- `get_playback_state`は、保存してある再生状態を今のライブラリに合わせて返す。`RestoredPlaybackState`: `{ volume, shuffle, aiShuffle, repeat, queue: Track[], originalTrackIds: string[] \| null, currentIndex: number \| null }`。ライブラリからなくなった曲・ファイルが見つからない曲は`queue`・`originalTrackIds`から除き、`currentIndex`は除いた後の位置にする（再生していた曲がなくなっていれば、その次に残っている曲。後ろの曲もなくなっていれば、前に残っている最後の曲。何も再生していなかった・キューが空なら`null`）。ファイルがない・壊れている場合は、何も再生していない状態（音量1・キューは空）を返す
- 再生状態に、再生位置は含めない。フロントは、起動時に復元して（再生は始めない）、再生ボタンで復元した曲を頭から（長い曲は、下の位置から）再生する
- 長い曲（20分以上の曲と`.m4b`）の、続きから再生する位置は、アプリデータ配下の`resume-positions.json`に保存する（ADR-188）。`ResumePosition`: `{ trackId: string, position: number, listened: number }`（位置と、そこまでに聴いた時間。どちらも秒）
  - `save_resume_position`は、その曲の前の位置を置き換える（新しいほうから1000曲分を残す）。`clear_resume_position`は、覚えていない曲でもエラーにしない。トラックIDの形式でない値・有限でない値・負の値は`VALIDATION`
  - ファイルがない・壊れている場合は、何も覚えていない状態にする。正しくない値の曲は、その曲だけを除く

### 再生エンジン

フロントの再生コントローラー（`playback.svelte.ts`）が使う（ADR-025）。再生キューはフロントが持ち、エンジンへは「再生する曲」と「続けて再生する曲」だけを伝える。

| コマンド                 | 引数                                   | 戻り値              | 備考                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| ------------------------ | -------------------------------------- | ------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `playback_play`          | `trackId`, `token`, `position`         | `PlaybackTrackInfo` | トラックを`position`（秒）から再生する（0なら頭から。再生中の曲は止める）。`position`が曲の長さを超える・そこへ移動できない場合は、頭から再生する。ファイルを開けない・デコードできない・出力を開けない場合はエラー（再生は止まる。エラーはコマンドの結果だけで返し、`failed`は送らない）。`{ duration: number \| null, position: number }`（`position`は、実際に始めた位置）を返す                                                                               |
| `playback_set_next`      | `trackId: string \| null`, `token`     | `void`              | 再生中の曲に続けて再生するトラックを用意する（`null`で取り消す）。ファイルは別のスレッドで開き、開き終えてから結果を返す（開く間も再生は途切れない。ADR-064）。用意（開く）のに失敗した場合はエラーを返すだけで、再生は続く。開き終える前に別のトラックを伝えた・再生を止めた場合は、成功を返す。用意した曲が、鳴り始める前にデコードの途中で失敗した場合も、再生中の曲は最後まで鳴り、失敗した曲は読めた所までで終わる（その曲の`failed`は、鳴り終えた時に届く） |
| `playback_pause`         | なし                                   | `void`              | 一時停止（少し後に出力を止める）                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `playback_resume`        | なし                                   | `void`              | 再開                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `playback_seek`          | `position`（秒）                       | `void`              | 鳴っている曲の中で移動する。曲の長さを超える位置は曲の終わりになる。負の値・数値でない値は`VALIDATION`                                                                                                                                                                                                                                                                                                                                                            |
| `playback_set_volume`    | `volume`（0.0〜1.0）                   | `void`              | 範囲外の値は丸める                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `playback_set_speed`     | `speed`（0.5〜2.0）                    | `void`              | 再生速度（倍）を変える。音程は変えない。再生中の音にすぐに効く。範囲の外の値・数値でない値は`VALIDATION`。保存しない（起動時は1倍）                                                                                                                                                                                                                                                                                                                               |
| `playback_stop`          | なし                                   | `void`              | 再生を止め、再生中の曲・続けて再生する曲を手放す                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `playback_set_shuffle`   | `shuffle: boolean`                     | `void`              | シャッフルモードかを伝える（音量の正規化の`auto`で、トラック単位とアルバム単位を選ぶ。再生中の曲にも、すぐに効く）。再生コントローラーが、起動時と切り替えのたびに送る                                                                                                                                                                                                                                                                                            |
| `playback_set_equalizer` | `enabled`, `gains: number[]`, `preamp` | `void`              | イコライザの設定を変える（すぐに効く）。`preamp`は全体の音量（dB。-12〜12に収める。バンドより前にかける。ADR-103）。`gains`はバンドごとのゲイン（dB。31Hz〜16kHzの10個。-12〜12に収める）。10個でなければ`VALIDATION`                                                                                                                                                                                                                                             |
| `get_output_devices`     | なし                                   | `OutputDevice[]`    | `{ id, name, isDefault }`。`id`は接続し直しても変わらない                                                                                                                                                                                                                                                                                                                                                                                                         |

- `token`は、フロントが再生する曲ごとに振る、増えていく番号。エンジンは、その曲についての通知に同じ番号を付ける。より大きい番号の`playback_play`を受け取った後に届いた、小さい番号の`playback_play`はエラーにし（コマンドは別々のスレッドから届くため、続けて出した要求が逆の順で届くことがある）、`playback_set_next`は無視する
- `PlaybackEvent`（`type`で見分ける）
  - `{ type: 'position', token, position }`: 再生位置（秒）。再生中は0.25秒ごと、シークの直後・一時停止した時にも届く
  - `{ type: 'advanced', token, duration }`: 続けて再生する曲へ、切れ目なく切り替わった（`token`は`playback_set_next`で渡した番号）
  - `{ type: 'ended', token }`: 曲が最後まで鳴り終わり、続けて再生する曲がなかった
  - `{ type: 'deviceLost', token }`: 使っていた出力デバイスが外れたため、エンジンが一時停止した（ADR-179）。止まった位置は、直前の`position`で届く。再生中に外れた時に、1回だけ届く
  - `{ type: 'failed', token, error }`: 再生を続けられなくなった（ファイルを読めない・出力デバイスを使えない）。再生は止まっている。`token`は、鳴っている曲の番号（続けて再生する曲が、鳴り始める前にデコードの途中で失敗した場合は、`advanced`でその曲に切り替わり、読めた所まで鳴り終えた時にその曲の番号で届く）。クロスフェードの重なりが鳴っている間に前の曲が失敗した場合は、前の曲はそこで終わったものとして、次の曲を続ける（`failed`は送らない）
- CUEシートの曲（ADR-123）は、音声ファイルを開いて、曲の範囲（`TrackRegion`。1/75秒の単位）だけを再生する。開く時に範囲の始めへシークし、範囲の終わりで曲の終わりとする。長さ・再生位置・シーク・残りの時間（クロスフェード・続けて再生する曲の用意）は、範囲の始めからの時間で数える。続けて再生する曲が同じ音声ファイルの別の範囲でも、別の曲として扱う
- 再生位置は、出力のコールバックが取り出したフレーム数から求める（鳴っている位置。リングバッファにたまっている約0.5秒分だけ、デコードしている位置より手前になる）
- 出力デバイスが外れた時・変わった時（ADR-179）: 出力を開いた時のデバイスのIDを覚えておき、変わった通知が届いたら、そのデバイスがまだつながっているかを一覧で確かめる
  - 外れていたら（イヤホンを抜いた・Bluetoothの接続が切れたなど）、ほかのデバイスで続けずに一時停止し、`deviceLost`を送る。フロントは、再生中の表示（OSのNow Playing・メニューバーを含む）を一時停止にし、トーストで知らせる。スリープタイマーで音量を下げている途中なら、音量を戻してタイマーを終える。出力は閉じておき、`playback_resume`で、その時に使えるデバイス（設定で選んだデバイスがつながっていればそれ、なければOSの既定のデバイス）を開いて、止まった位置から続ける。止まっている間のシーク・続けて再生する曲の用意・デバイスの設定の変更も、再開した時に効く。デバイスが戻っても、自動では再開しない
  - 外れていなければ（利用者がOSの設定で出力先を切り替えた・デバイスのサンプルレートが変わった）、出力を開き直して、同じ位置から続ける。通知は、一覧から外れるより先に届くことがあるため、0.3秒の間は音を出さずに確かめてから開く
  - 一時停止中に外れた時は、出力を閉じるだけで知らせない（再開は上と同じ）。何も再生していない時は、次の再生で開く
- 曲の頭と終わりの余分（エンコーダーの遅延・パディング）は取り除く。MP3（LAMEのタグ）・Ogg Vorbis・Opus・M4AのAAC（`iTunSMPB`か編集リストがある場合）が対象で、ADTSのAAC・MP2はファイルに情報がないため取り除けない
- 再生速度（`playback_set_speed`。ADR-049）: 出力のコールバックが、リングバッファから取り出した音声の長さを、音程を保ったまま変える（時間伸縮。`playback/stretch.rs`）。エンジンが扱う位置（`position`・`advanced`・`ended`・シーク・クロスフェードの長さ）は、どれも元の曲の時間のままで、速度を変えると、その進み方だけが変わる（2倍なら、`position`は0.25秒ごとに0.5秒ずつ進み、6秒のクロスフェードは3秒で終わる）。1倍の間は時間伸縮を通さず、音声を変えない。速度は、エンジンが動いている間だけ保つ（保存しない。フロントが、起動時と変更のたびに送る）
- WavPack（`.wv`）とAPE（`.ape`）は、`symphonia`ではなく専用のデコーダーで読む（拡張子で振り分ける。ADR-047）。どちらも可逆で、元の音源と同じサンプルを返す（余分はもともとない）。WavPackは、ブロックをファイルから順に読む（開く時に読むのは最初のブロックまで。曲の長さは、最初のブロックに書かれた値。ADR-064）。再生できないファイル（ハイブリッド（非可逆）・DSD・3チャンネル以上のWavPack、Monkey's Audio 3.95より前のAPE、中身が違うファイル）は、`playback_play`がその種類を伝えるエラーを返す。デコードの途中で壊れたブロックは無音にして続け（ログに残す）、続けて4つ壊れていたら`failed`にする
- 中身が異常な値を持つファイル（壊れたファイル・細工されたファイル）で、再生エンジンを止めない（ADR-146）。ファイルを読む操作（開く・デコード・シーク）の中のパニックは、`TrackDecoder`が受け止めて、エラーとして返す（再生は`playback_play`のエラーか`failed`、音量の解析・形式の変換は、その曲の失敗になる）。それ以外の場所でエンジンのスレッドがパニックした時は、再生を止めて`failed`を送り、次のコマンドを待つ（続けて4回パニックしたら、スレッドを終える）。ファイルに書かれた値は、上限で確かめる: M4Aの曲の長さ（`iTunSMPB`・編集リスト）は、音声のトラックの長さ（`mdhd`）の2倍と1秒を超えたら使わない（余分を取り除かずに再生する）。WavPack・APEのブロックは、サンプル数（フレーム数×チャンネル数）が約3,355万を超えたら、デコードせずに`failed`にする
- 再生回数・スキップ回数の記録（`increment_play_count`・`increment_skip_count`）は、フロントが行う（数える条件は、上の「再生回数・スキップ回数・再生履歴」）
- 音量の正規化: `playback_play` / `playback_set_next`の時に、Rust側がトラックのReplayGain（DB）と設定の`volumeNormalizationEnabled`・`volumeNormalization`から倍率を決める（計算は`playback/normalization.rs`。ADR-012）。`auto`は、`playback_set_shuffle`で伝えたシャッフルモードの間はトラック単位、それ以外はアルバム単位。ゲインのある曲には、設定の`normalizationPreampDb`（プリアンプ）を足してから、`normalizationPreventClipping`がオンなら、ピークがフルスケールを超えない倍率に抑える。ゲインのない曲には`normalizationUntaggedPreampDb`だけをかける（`normalizationPreventClipping`がオンでピークがあれば、持ち上げた分だけを、ピークがフルスケールを超えない倍率に抑える。下げはしない。正規化がオフの時は、どれもかけない）。設定・シャッフルモードを変えると、再生中の曲・続けて再生する曲の倍率も決め直す。サウンドのパネルは、再生中の曲の補正を、同じ計算（`#lib/utils/replayGain`の`appliedReplayGain`）で出す（ADR-100）
- クロスフェード: 設定の`crossfadeEnabled`がオンで、続けて再生する曲（`playback_set_next`）があれば、エンジンが前の曲の終わりと重ねる。重ねる長さは、設定の秒数を上限に、どちらの曲も長さの半分まで、かつ前の曲の残りまで。同じ曲の繰り返し（同じファイル）と、長さの分からない曲からは、重ねずに切れ目なく続ける。設定の`crossfadeSkipAlbumTracks`がオンなら、同じアルバムの続きの曲（同じアルバム名・アルバムをまとめるアーティストで、同じディスクの次の曲番号か、次のディスクの1曲目。番号のない曲は続きとしない）にも、重ねずに切れ目なく続ける（ADR-101）。前の曲がファイルの長さの情報より早く終わっても、次の曲のフェードインは重なりの終わりまで続ける。`advanced`は、重なりが鳴り始めた時点で届く
- イコライザ・クロスフィード・リミッターは、出力の直前にかける（ADR-026）。イコライザの設定は、エンジンを使う再生コントローラーが、起動時と変更のたびに`playback_set_equalizer`で送る。クロスフィードは、設定の`crossfeedEnabled`・`crossfeedLevel`を、起動時と`save_settings`の時にRust側がエンジンへ伝える（イコライザの後・音量の前にかける。bs2bの方式。ADR-102）。リミッターは常に有効で、設定はない

### メディアキー・Now Playingと、再生メニュー

OSのメディアキー・コントロールセンター・イヤホンのボタンと、メニューバーの「再生」メニューからの操作（ADR-029）。OSとの連携は、macOSだけに対応する。

| コマンド                         | 引数                               | 戻り値              | 備考                                                                                                                                                                                                             |
| -------------------------------- | ---------------------------------- | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `set_now_playing`                | `update: NowPlayingUpdate \| null` | `void`              | プレーヤーバーの状態をOSへ伝える（`null`は、再生している曲がない）。対応していないOSでは、検証だけして何もしない                                                                                                 |
| `take_pending_playback_controls` | なし                               | `PlaybackControl[]` | フロントが操作を受け取れるようになったことを伝え、それまでにスクリプトから届いて預かっている操作を、届いた順に受け取る（受け取った分は手放す。ADR-186）。通知を聞き始めて、前回の再生状態を復元した後に、1回呼ぶ |

- `NowPlayingUpdate`: `{ trackId: string, playing: boolean, position: number, duration: number \| null, speed?: number }`（`position`・`duration`は秒。`speed`は再生速度（倍）で、省略すると1倍。OSは、伝えた位置からこの速さで進むものとして、今の位置を計算する）
  - 曲の情報（タイトル・アーティスト・アルバム）とアルバムアートは、Rust側が`trackId`からライブラリで読む。タイトルがなければファイル名を出す。アルバムアートは、曲が変わったときだけ読む
  - `duration`は、再生エンジンがファイルから読んだ値。`null`・0以下ならライブラリの値を使う。`position`は0〜曲の長さに収める
  - ライブラリにない曲は`NOT_FOUND`（OSの表示は消す）。トラックIDの形式でなければ`VALIDATION`
- フロントは、曲・再生中かどうか・曲の長さ（秒未満の違いを除く）・再生速度が変わったときと、再生位置が「前に伝えた位置 + 経過時間 × 再生速度」と1秒以上ずれたときに呼ぶ。呼び出しは1つずつ行い、待っている間の変更は最後の状態だけを伝える（`nowPlaying.ts`）
- OSへは、再生中かどうか（`playbackState`）・再生位置・再生の速さ（再生中は1、一時停止中は0）も渡す。OSは、渡した時点からの経過で今の位置を計算して表示する
- `PlaybackControl`（`type`で見分ける。フロントの`Player.svelte`が、ウィンドウの中のキー操作と同じ処理を行う）

| `type`              | 内容                                                                                                           | 送信元                                 |
| ------------------- | -------------------------------------------------------------------------------------------------------------- | -------------------------------------- |
| `toggle`            | 再生と一時停止を切り替える                                                                                     | メニュー・OS                           |
| `play`              | 再生する（再生中なら何もしない）                                                                               | OS                                     |
| `pause`             | 一時停止する（一時停止中なら何もしない）                                                                       | OS                                     |
| `next`              | 次の曲へ進む                                                                                                   | メニュー・OS                           |
| `previous`          | 前の曲へ戻る（3秒以上再生していれば、曲の頭へ）                                                                | メニュー・OS                           |
| `seek`              | `position`（秒）へ移動する                                                                                     | OS（コントロールセンターのシークバー） |
| `volumeUp`          | 音量を0.1上げる                                                                                                | メニュー                               |
| `volumeDown`        | 音量を0.1下げる                                                                                                | メニュー                               |
| `toggleMute`        | ミュートを切り替える                                                                                           | メニュー                               |
| `toggleShuffle`     | シャッフルを切り替える                                                                                         | メニュー                               |
| `toggleRepeat`      | リピートを切り替える（オフ → 全曲 → 1曲）                                                                      | メニュー                               |
| `setFavorite`       | `trackId`（操作した時に再生中だった曲）を、お気に入りにする（`favorite: true`）・お気に入りから外す（`false`） | メニューバーのアイコン                 |
| `setVolume`         | 音量を`percent`（0〜100）にする                                                                                | AppleScript                            |
| `playPlaylist`      | `playlistId`のプレイリストを、画面の「すべて再生」と同じように再生する                                         | AppleScript                            |
| `playSmartPlaylist` | `smartPlaylistId`のオートプレイリストを、同じように再生する                                                    | AppleScript                            |

- 「再生」メニューの項目のID（`playback_toggle`など）と操作の対応は、`menu.rs`の`PLAYBACK_ITEMS`に持つ。項目にキーは割り当てない
- メニューバーのアイコンのメニュー（`tray.rs`。常駐の設定がオンの間）: 再生中の曲（表示だけ）・再生 / 一時停止・次の曲・前の曲・お気に入り・ウィンドウを表示・終了。お気に入りは、再生中の曲がある時だけ選べ、お気に入りの曲ではチェックを付ける。チェックは、`set_favorite`とライブラリのXMLの取り込みの後に、DBから読み直して合わせる（`tray::refresh_favorite`）
- Dockのアイコンのメニュー（`dock_menu.rs`。macOSだけ。設定によらず出す。ADR-182）: 再生中の曲（表示だけ）・再生 / 一時停止・次の曲・前の曲。文言は、メニューバーのアイコンのメニューと同じ

### 終了する前の確認（`quit_guard/`。ADR-193）

次のどちらかの時は、アプリを終了する前に、OSのダイアログで確かめる（何もなければ、確かめずに終了する）。

- 途中で終了すると残りが行われない処理の間: 曲の取り込み・音楽フォルダの変更・ファイルの整理・形式の変換・デバイスへの同期・タグの書き込み（アルバムアートを含む。1曲の編集は、編集画面の側で「保存の途中」として扱う）・音量の解析
- 曲の情報の編集画面・設定に、保存していない変更がある間（保存の途中を含む）

確かめる経路は、⌘Q・メニュー・Dockの「終了」・ログアウトや再起動・AppleScriptの`quit`（OSが`applicationShouldTerminate:`で尋ねる）と、メインウィンドウを閉じて終わる時・メニューバーのアイコンの「終了」。ダイアログには、途中の処理と、変更のあるウィンドウを並べる。Escは「キャンセル」で、「終了」にはキーを割り当てない。確かめている間も、処理は続く。

再スキャン・曲の解析・タグの読み直しは、終了しても次の起動や次の実行で続きから行われるため、確かめない。

### AppleScriptからの操作

macOSの、バンドルしたアプリだけ（辞書は`src-tauri/scripting/Muspice.sdef`。ADR-186）。スクリプトエディタの「用語説明を開く」で、辞書を見られる。

| 命令                     | 内容                                                                                                                        |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------- |
| `play` / `pause`         | 再生する・一時停止する（すでにその状態なら、何もしない）                                                                    |
| `playpause`              | 再生と一時停止を切り替える                                                                                                  |
| `next track`             | 次の曲へ進む                                                                                                                |
| `previous track`         | 前の曲へ戻る（3秒以上再生していれば、曲の頭へ）                                                                             |
| `play playlist "<名前>"` | プレイリスト・オートプレイリストを、画面の「すべて再生」と同じように再生する。名前の合うものがなければエラー（-1728）を返す |

| 項目              | 読み書き | 内容                                                                                                                           |
| ----------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `player state`    | 読む     | `stopped`（再生する曲がない）・`playing`・`paused`                                                                             |
| `player position` | 読む     | 再生位置（秒。曲がなければ`missing value`）                                                                                    |
| `sound volume`    | 両方     | 音量（0〜100の整数。範囲の外の値は、0か100にする）                                                                             |
| `current track`   | 読む     | 再生中（一時停止中）の曲。`id`・`name`・`artist`・`album artist`・`album`・`duration`（秒）を持つ。曲がなければ`missing value` |

```applescript
tell application "Muspice"
  if player state is playing then
    get (name of current track) & " — " & (artist of current track)
  else
    set sound volume to 30
    play playlist "朝"
  end if
end tell
```

- 名前は、同じものを先に探し、なければ大文字・小文字と文字の合成（NFC・NFD）の違いを無視して探す。どちらでも、プレイリストをオートプレイリストより先にし、同じ名前が複数あれば手動の並び順で前のものを選ぶ
- ない値は、文字列の項目では空の文字列、`duration`では`missing value`
- 命令は、フロントエンドが操作を終えるのを待たずに終わる（直後に読んだ`player state`は、変わる前のことがある）。`sound volume`だけは、変えた値をすぐに返す
- アプリが起動していなければ、OSが起動してから命令を渡す。フロントエンドの準備ができるまでの操作は、100件まで預かる
- エラーの文は、アプリの言語に合わせる

## バリデーション仕様

| 対象                                            | ルール                                                                                                                                                                                                  |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `track_id` / `playlist_id`                      | UUID形式（36文字、ハイフン区切り、16進数）                                                                                                                                                              |
| `device_id`                                     | UUID形式（同上）                                                                                                                                                                                        |
| デバイス名                                      | 必須（前後の空白を除く）、100文字以内、制御文字禁止                                                                                                                                                     |
| `playlist_name`                                 | 必須、100文字以内、危険文字禁止（`<>:"/\\\|?*`）                                                                                                                                                        |
| `Metadata.year`                                 | 1000〜9999                                                                                                                                                                                              |
| `Metadata.releaseDate`・`Metadata.originalDate` | `YYYY`・`YYYY-MM`・`YYYY-MM-DD`のどれかで、ある日付（年は1000〜9999）                                                                                                                                   |
| トラック / ディスクの番号と総数・BPM            | 1〜999                                                                                                                                                                                                  |
| 文字列長（文字数）                              | title/artist/album/albumArtist/composer/grouping/titleSort/artistSort/albumSort/albumArtistSort/lyricist/conductor/remixer/label/copyright/work/movement: 255、genre: 100、comment: 2000、lyrics: 50000 |
| `rating`                                        | 0〜10（半分の星の単位）                                                                                                                                                                                 |

## エラーハンドリング

- Rustコマンドは `AppResult<T>` を返し、エラーは `{ code, message }`（messageはユーザー向けの日本語）
- DBのクエリのエラーは文脈付きメッセージに変換（ロックを取れない、というエラーはない。`Mutex`を持ったままパニックした処理があっても、回復して続ける。ADR-158）
- フロントエンドは `handleError` を通して統一表示する。表示の文言はcodeごとの汎用メッセージ（`DATABASE`・`IO`・`METADATA`・`PLAYBACK`）か、日本語の`NOT_FOUND`・`VALIDATION`・`BUSY`・`UNAVAILABLE`ではバックエンドのメッセージ（利用者向けに書いた理由。ADR-150）。英語では、利用者が画面で直せる理由（`error::reason`の文。ADR-151）は理由ごとの文、ほかはcodeごとの汎用メッセージにする
- ミューテーション成功時はTanStack Queryのinvalidateで整合性を回復する。評価・お気に入りのように1曲の一部だけが変わる操作は、全曲の一覧を取り直さず、キャッシュの該当曲を書き換える（`queries/trackCache.ts`）

## 実装上の注意

- メタデータの編集・評価の変更では、DBはコマンドが書き込んだ項目だけを更新する（ファイル全体を読み直さない）。ファイルの内容をDBにそのまま反映するのは、インポート・再スキャン（変更のあったファイル）・`refresh_library_metadata`
- 検索語は記号を取り除かず、値はプレースホルダーで渡す（全文検索の語は二重引用符で囲み、中の二重引用符を重ねる。`LIKE`は`ESCAPE`で`%`・`_`を文字として扱う）。`'`・`"`を含む曲名（`Don't`など）もそのまま探せる
- 大量更新系（インポート・一括編集）はトランザクションを使って部分失敗の影響を抑える
- `tracks.updated_at`は、曲の情報（編集画面の項目・評価）か、曲のファイル（場所・形式など。読み直し・変換の置き換えを含む）を変えた時だけ変える。再生統計（再生回数・スキップ回数・最後に再生した日時）・お気に入り・ゲインとピーク・ライブラリのXMLから取り込んだ値では変えない
- トラックの一覧の列（`repository::TRACK_COLUMNS`）のうち、`Track`で値なしにできない項目（大きさ・形式・日時・お気に入り・評価・再生回数など）は、表で`NOT NULL`にしてある（上の「インデックス/制約」）。読む側では、`COALESCE`でNULLを補わない
- プレイリストの読み書き（`playlist.rs`）は、ほかのデータ層と同じく`AppResult`を返す（見つからないプレイリスト・曲・フォルダは`NOT_FOUND`）。曲を追加する時は、プレイリストの確認と最後の位置の取得を1回だけ行い、曲ごとの文は使い回す
