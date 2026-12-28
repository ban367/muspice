/**
 * TanStack Queryのクエリキー定義
 *
 * キーの文字列をここに集約し、クエリ側と無効化側で同じ定義を参照する。
 * 無効化はプレフィックス一致で動作するため、階層構造がそのまま
 * 「どこまでまとめて無効化されるか」を表す。
 *
 * 例: `queryKeys.tracks.all`（`['tracks']`）の無効化は、全曲の一覧・検索・
 * アルバムやプレイリストの曲など`['tracks', ...]`で始まる全クエリに波及する。
 */

import type { SmartRules } from '#lib/types/models.js';

export const queryKeys = {
  /**
   * 曲を返すクエリ（全曲の一覧・検索・再生統計・アルバムなどの曲）
   *
   * 曲そのものを返すクエリはすべてここに置く（評価などの変更を、`['tracks']`以下の
   * キャッシュの書き換えでまとめて反映するため。`./trackCache.ts`）。
   */
  tracks: {
    all: ['tracks'] as const,
    list: ['tracks', 'list'] as const,
    search: (term: string) => ['tracks', 'search', term] as const,
    favorites: ['tracks', 'favorites'] as const,
    mostPlayedAll: ['tracks', 'mostPlayed'] as const,
    mostPlayed: (limit: number) => ['tracks', 'mostPlayed', limit] as const,
    album: (album: string, artist: string | null) => ['tracks', 'album', album, artist] as const,
    artistAlbums: (artist: string) => ['tracks', 'artistAlbums', artist] as const,
    albumArtistAlbums: (artist: string | null) => ['tracks', 'albumArtistAlbums', artist] as const,
    genre: (genre: string) => ['tracks', 'genre', genre] as const,
    composer: (composer: string) => ['tracks', 'composer', composer] as const,
    playlists: ['tracks', 'playlist'] as const,
    playlist: (playlistId: string) => ['tracks', 'playlist', playlistId] as const,
    /** オートプレイリストの曲（条件に合う曲。ADR-127） */
    smartPlaylists: ['tracks', 'smartPlaylist'] as const,
    smartPlaylist: (smartPlaylistId: string) =>
      ['tracks', 'smartPlaylist', smartPlaylistId] as const
  },

  /** アルバム・アーティスト・ジャンル・作曲者の一覧（名前・曲数・代表の曲。曲は含まない） */
  albums: {
    list: ['albums', 'list'] as const
  },
  artists: {
    list: ['artists', 'list'] as const
  },
  genres: {
    list: ['genres', 'list'] as const
  },
  composers: {
    list: ['composers', 'list'] as const
  },

  /** ユニーク値一覧（フィルタの選択肢） */
  unique: {
    all: ['unique'] as const,
    artists: ['unique', 'artists'] as const,
    albums: ['unique', 'albums'] as const,
    genres: ['unique', 'genres'] as const
  },

  /**
   * 再生履歴（再生した日時とトラックIDの一覧。曲そのものは含まず、全曲の一覧から引く）
   */
  playHistory: ['playHistory'] as const,

  /** 曲のタグ（編集画面で扱うすべての項目。ファイルから読む） */
  trackTags: {
    all: ['trackTags'] as const,
    track: (trackId: string) => ['trackTags', trackId] as const
  },

  /** 直近のタグの書き込みの一覧（元に戻すため。ADR-178） */
  tagWriteHistory: ['tagWriteHistory'] as const,

  /** 曲の歌詞（同じ名前の`.lrc`ファイルか、埋め込みの歌詞。ファイルから読む） */
  trackLyrics: {
    all: ['trackLyrics'] as const,
    track: (trackId: string) => ['trackLyrics', trackId] as const
  },

  /** 曲の情報の編集画面で扱う曲（編集画面のウィンドウで、開いた時に受け取る） */
  trackEditorTracks: ['trackEditorTracks'] as const,
  /** 編集している曲の、開いた一覧の並びでの位置（前後の曲へ移るボタン。ADR-119） */
  trackEditorPosition: ['trackEditorPosition'] as const,

  /** 曲のアルバムアートの情報（どこの画像か・種類・大きさ。ファイルから読む） */
  albumArtInfo: {
    all: ['albumArtInfo'] as const,
    track: (trackId: string) => ['albumArtInfo', trackId] as const
  },

  /** 変換先にできる形式（この環境で変換できなければ、空） */
  convertFormats: ['convertFormats'] as const,

  /** 曲と一緒に削除するファイルを、ゴミ箱へ移すか（macOSだけ。ほかのOSでは完全に削除する） */
  canMoveToTrash: ['canMoveToTrash'] as const,

  /** プレイリスト一覧 */
  playlists: ['playlists'] as const,

  /** プレイリストのフォルダ */
  playlistFolders: ['playlistFolders'] as const,

  /** オートプレイリスト一覧（プレイリストとは別の枠組み。ADR-127） */
  smartPlaylists: ['smartPlaylists'] as const,

  /** オートプレイリストの条件に合う曲数（条件の編集画面に出す） */
  smartPlaylistCount: (rules: SmartRules) => ['smartPlaylistCount', rules] as const,

  /** アプリケーション設定 */
  settings: ['settings'] as const,
  outputDevices: ['outputDevices'] as const,
  /** グローバルホットキーの割り当てと、登録の状態 */
  globalShortcuts: ['globalShortcuts'] as const,

  /** ライブラリフォルダ（インポートしたフォルダ） */
  libraryFolders: ['libraryFolders'] as const,
  /** 音楽フォルダ（新しい曲を置く宛先）と、OSの音楽フォルダ */
  musicFolder: ['musicFolder'] as const,
  /** ライブラリから削除した曲（ファイルは残して、ライブラリからだけ外した曲） */
  removedTracks: ['removedTracks'] as const,

  /** 自動のバックアップの、追加の保存先の状態 */
  backupFolder: ['backupFolder'] as const,

  /** 転送先デバイス（SDカードなどのフォルダ） */
  syncDevices: ['syncDevices'] as const,
  /** 全デバイスの同期する内容の見通し（ライブラリ・プレイリストが変わったら、まとめて無効化する） */
  syncSelectionSummaries: ['syncSelectionSummary'] as const,
  /** 同期する内容の見通し（デバイスごと。設定を変えたら取り直す） */
  syncSelectionSummary: (deviceId: string) => ['syncSelectionSummary', deviceId] as const
} as const;
