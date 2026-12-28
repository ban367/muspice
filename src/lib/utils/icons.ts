/**
 * アイコンの形（`#lib/components/ui`の`Icon`が描く。ADR-170）
 *
 * 2か所以上で使う形を、ここに名前で置く（同じ形を、画面ごとに写さない）。1か所だけの形は、
 * その場にSVGで書いてよい。画面ごとのアイコン（サイドバー・ページの見出し）は、
 * `#lib/utils/libraryNav`の表に形を置く。
 */

/** アイコンの形（24×24の枠。色は、文字の色。線の太さは、`Icon`の`strokeWidth`で決める） */
export interface IconShape {
  /** `<path>`の`d` */
  paths?: readonly string[];
  /** `<circle>`の、中心のx・中心のy・半径 */
  circles?: readonly (readonly [number, number, number])[];
  /** `<rect>`の、x・y・幅・高さ・角の丸み */
  rects?: readonly (readonly [number, number, number, number, number])[];
  /** 塗りつぶして描くか（省略時は、線で描く） */
  solid?: boolean;
  /** 線の端と角を丸くするか（線で描く形） */
  rounded?: boolean;
}

export const ICONS = {
  /** 再生（三角） */
  play: { paths: ['M8 5v14l11-7z'], solid: true },
  /** 編集（鉛筆） */
  edit: {
    paths: [
      'M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z'
    ],
    rounded: true
  },
  /** 書き出し（上向きの矢印） */
  export: {
    paths: ['M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-8l-4-4m0 0L8 8m4-4v12'],
    rounded: true
  },
  /** 削除（ごみ箱） */
  trash: {
    paths: [
      'M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16'
    ],
    rounded: true
  },
  /** 追加（＋） */
  plus: { paths: ['M12 4v16m8-8H4'], rounded: true },
  /** 閉じる（×） */
  close: { paths: ['M6 18L18 6M6 6l12 12'], rounded: true },
  /** ディスク（アルバムアートがない時の代わり） */
  disc: {
    circles: [
      [12, 12, 10],
      [12, 12, 3]
    ]
  },
  /** 一覧（横線4本） */
  list: { paths: ['M4 6h16M4 10h16M4 14h16M4 18h16'], rounded: true },
  /** その他の操作（縦の3点） */
  moreVertical: {
    circles: [
      [12, 5, 2],
      [12, 12, 2],
      [12, 19, 2]
    ],
    solid: true
  },
  /** 元の状態に戻す（左回りの矢印） */
  reset: { paths: ['M3 12a9 9 0 109-9 9.75 9.75 0 00-6.74 2.74L3 8', 'M3 3v5h5'], rounded: true },
  /** 時計 */
  clock: { paths: ['M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z'], rounded: true },
  /** 前の曲 */
  previous: { paths: ['M6 6h2v12H6zm3.5 6l8.5 6V6z'], solid: true },
  /** 次の曲 */
  next: { paths: ['M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z'], solid: true },
  /** アルバムの情報（円盤） */
  album: {
    circles: [
      [12, 12, 9],
      [12, 12, 2.5]
    ]
  },
  /** 音符（曲） */
  music: {
    paths: ['M9 18V5l12-2v13'],
    circles: [
      [6, 18, 3],
      [18, 16, 3]
    ]
  },
  /** コピー（重ねた紙） */
  copy: {
    paths: [
      'M8 16H6a2 2 0 01-2-2V6a2 2 0 012-2h8a2 2 0 012 2v2m-6 12h8a2 2 0 002-2v-8a2 2 0 00-2-2h-8a2 2 0 00-2 2v8a2 2 0 002 2z'
    ],
    rounded: true
  },
  /** フォルダ */
  folder: {
    paths: ['M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z'],
    rounded: true
  },
  /** 左向きの山形（戻る・前へ） */
  chevronLeft: { paths: ['M15 19l-7-7 7-7'], rounded: true },
  /** 右向きの山形（開閉・サブメニュー） */
  chevronRight: { paths: ['M9 5l7 7-7 7'], rounded: true },
  /** 転送先デバイス（SDカード） */
  device: {
    paths: [
      'M7 3h7l4 4v13a1 1 0 01-1 1H7a1 1 0 01-1-1V4a1 1 0 011-1z',
      'M9.5 6.5v3M12 6.5v3M14.5 8.5v1'
    ],
    rounded: true
  },
  /** プレイリストへ追加（一覧と＋） */
  playlistAdd: { paths: ['M4 6h16M4 10h16M4 14h10m4 0v6m-3-3h6'], rounded: true },
  /** AI（きらめき） */
  sparkles: {
    paths: [
      'M10 3l1.9 5.1L17 10l-5.1 1.9L10 17l-1.9-5.1L3 10l5.1-1.9L10 3zm8 10l.95 2.05L21 16l-2.05.95L18 19l-.95-2.05L15 16l2.05-.95L18 13zM18 2l.7 1.3L20 4l-1.3.7L18 6l-.7-1.3L16 4l1.3-.7L18 2z'
    ],
    solid: true
  },
  /** その他の操作（横の3点） */
  moreHorizontal: {
    paths: [
      'M5 12h.01M12 12h.01M19 12h.01M6 12a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0zm7 0a1 1 0 11-2 0 1 1 0 012 0z'
    ],
    rounded: true
  },
  /** 人（アーティスト） */
  person: {
    paths: ['M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2'],
    circles: [[12, 7, 4]]
  },
  /** 消去（ごみ箱。線だけの形） */
  clear: { paths: ['M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6M10 11v6M14 11v6'], rounded: true },
  /** ハート（お気に入り。`Icon`の`filled`で、中を塗る） */
  heart: {
    paths: [
      'M4.318 6.318a4.5 4.5 0 000 6.364L12 20.364l7.682-7.682a4.5 4.5 0 00-6.364-6.364L12 7.636l-1.318-1.318a4.5 4.5 0 00-6.364 0z'
    ],
    rounded: true
  },
  /** 本（ジャンル） */
  book: {
    paths: [
      'M4 19.5A2.5 2.5 0 0 1 6.5 17H20',
      'M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z'
    ]
  },
  /** 羽根ペン（作曲者） */
  feather: {
    paths: ['M20.24 12.24a6 6 0 0 0-8.49-8.49L5 10.5V19h8.5z', 'M16 8L2 22', 'M17.5 15H9'],
    rounded: true
  },
  /** 検索（虫めがね） */
  search: { paths: ['M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z'], rounded: true },
  /** 音符2つ（曲がない時の表示） */
  musicNotes: {
    paths: [
      'M9 19V6l12-3v13M9 19c0 1.105-1.343 2-3 2s-3-.895-3-2 1.343-2 3-2 3 .895 3 2zm12-3c0 1.105-1.343 2-3 2s-3-.895-3-2 1.343-2 3-2 3 .895 3 2zM9 10l12-3'
    ],
    rounded: true
  },
  /** 入れ替え（上下の矢印。並び順・キューの置き換え） */
  swap: { paths: ['M7 16V4m0 0L3 8m4-4l4 4m6 0v12m0 0l4-4m-4 4l-4-4'], rounded: true },
  /** グリッド（四角4つ） */
  grid: {
    rects: [
      [3, 3, 7, 7, 1],
      [14, 3, 7, 7, 1],
      [3, 14, 7, 7, 1],
      [14, 14, 7, 7, 1]
    ]
  }
} as const satisfies Record<string, IconShape>;

/** 名前で使えるアイコン */
export type IconName = keyof typeof ICONS;
