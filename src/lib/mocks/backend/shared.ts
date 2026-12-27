/**
 * ブラウザモック用のバックエンド: 複数の領域で使う、状態に触れない関数（エラー・IDの確認・並べ替え・パス）
 */
import type { AppError } from '#lib/types/models.js';

/** Rust側の`AppError`と同じ`{ code, message }`形式でrejectする */
export function fail(code: AppError['code'], message: string): never {
  const error: AppError = { code, message };
  throw error;
}

export const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export function validateTrackId(id: string): void {
  if (!id) fail('VALIDATION', 'トラックIDが空です');
  if (!UUID_PATTERN.test(id)) fail('VALIDATION', '不正なトラックID形式です');
}

/** 0以上の秒数か確かめて返す（Rustの`commands/playback.rs`の`validate_position`と同じ） */
export function validateSeconds(seconds: number | null): number {
  if (seconds === null || !Number.isFinite(seconds) || seconds < 0) {
    fail('VALIDATION', '再生位置が正しくありません');
  }
  return seconds;
}

export type SortKey = string | number | null;

/** SQLiteの`ORDER BY ... ASC`と同様に、NULLを先頭にして昇順比較する */
export function compareAsc(a: SortKey, b: SortKey): number {
  if (a === b) return 0;
  if (a === null) return -1;
  if (b === null) return 1;
  return a < b ? -1 : 1;
}

export function orderBy<T>(...keys: ((item: T) => SortKey)[]): (a: T, b: T) => number {
  return (a, b) => {
    for (const key of keys) {
      const result = compareAsc(key(a), key(b));
      if (result !== 0) return result;
    }
    return 0;
  };
}

export const now = () => new Date().toISOString();

/** フォルダのパスの末尾の区切り文字を除く（ルートは残す。Rustの`normalize_folder_path`と同じ） */
export function normalizeFolderPath(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, '');
  return trimmed === '' || trimmed.endsWith(':') ? path : trimmed;
}

/** フォルダ内のファイルのパスの接頭辞（Rustの`track_path_prefix`と同じ） */
export const folderPrefix = (folder: string) => (/[\\/]$/.test(folder) ? folder : `${folder}/`);

export const isSameOrWithin = (path: string, folder: string) =>
  path === folder || path.startsWith(folderPrefix(folder));
