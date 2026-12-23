import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TRANSLATABLE_ERRORS } from '#lib/bindings.js';
import { i18n } from '#lib/i18n/i18n.svelte.js';
import { en } from '#lib/i18n/messages/en.js';
import { ja } from '#lib/i18n/messages/ja.js';
import { handleError, notifications, showSuccess, toErrorMessage } from './error.svelte.js';

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(console, 'error').mockImplementation(() => {});
  notifications.clear();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** 直近の通知 */
function lastNotification() {
  return notifications.items[notifications.items.length - 1];
}

describe('handleError', () => {
  it('技術的なエラーコードは汎用メッセージに置き換える', () => {
    handleError({ code: 'DATABASE', message: 'SQLITE_BUSY: database is locked' });

    expect(lastNotification().message).toBe(
      'データベースの操作中にエラーが発生しました。もう一度お試しください。'
    );
    expect(lastNotification().type).toBe('error');
  });

  it('NOT_FOUND・VALIDATIONはバックエンドのメッセージをそのまま表示する', () => {
    handleError({ code: 'VALIDATION', message: 'プレイリスト名を入力してください' });
    expect(lastNotification().message).toBe('プレイリスト名を入力してください');

    handleError({ code: 'NOT_FOUND', message: '指定されたトラックが見つかりません' });
    expect(lastNotification().message).toBe('指定されたトラックが見つかりません');
  });

  it('文字列・Errorはメッセージを使い、コンテキストを前に付ける', () => {
    handleError('通信に失敗しました', 'トラック一覧の取得');
    expect(lastNotification().message).toBe('トラック一覧の取得: 通信に失敗しました');

    handleError(new Error('boom'));
    expect(lastNotification().message).toBe('boom');
  });

  it('不明な値は既定のメッセージにする', () => {
    handleError(42);
    expect(lastNotification().message).toBe('エラーが発生しました');
  });
});

describe('notifications', () => {
  it('通知は5秒後に自動で消える', () => {
    showSuccess('保存しました');
    expect(notifications.items).toHaveLength(1);
    expect(lastNotification().type).toBe('info');

    vi.advanceTimersByTime(4999);
    expect(notifications.items).toHaveLength(1);

    vi.advanceTimersByTime(1);
    expect(notifications.items).toHaveLength(0);
  });
});

describe('操作の付いた通知', () => {
  it('操作を実行すると、通知を消してから1回だけ呼ぶ', () => {
    const run = vi.fn();
    showSuccess('1曲をプレイリストから削除しました', { label: '元に戻す', run });
    const { id } = lastNotification();

    notifications.runAction(id);
    expect(run).toHaveBeenCalledTimes(1);
    expect(notifications.items).toEqual([]);

    // 消えた通知の操作は、もう呼ばない
    notifications.runAction(id);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('操作の付いた通知は、8秒で消える（押すまでの時間を取る）', () => {
    showSuccess('1曲をプレイリストから削除しました', { label: '元に戻す', run: vi.fn() });

    vi.advanceTimersByTime(5000);
    expect(notifications.items).toHaveLength(1);
    vi.advanceTimersByTime(3000);
    expect(notifications.items).toEqual([]);
  });
});

describe('toErrorMessage', () => {
  it('構造化エラーはオブジェクトのまま文字列化せずメッセージを取り出す', () => {
    const error = { code: 'IO', message: 'Permission denied (os error 13)' };
    expect(String(error)).toBe('[object Object]');
    expect(toErrorMessage(error)).toBe(
      'ファイル操作中にエラーが発生しました。ファイルの状態を確認してください。'
    );
    expect(
      toErrorMessage({ code: 'VALIDATION', message: '年は1000から9999の範囲で指定してください' })
    ).toBe('年は1000から9999の範囲で指定してください');
    // 何が実行中か・デバイスがどうなったかは、Rustが書いた理由をそのまま出す
    expect(toErrorMessage({ code: 'BUSY', message: '形式の変換を実行中です' })).toBe(
      '形式の変換を実行中です'
    );
    expect(
      toErrorMessage({
        code: 'UNAVAILABLE',
        message: 'デバイスが見つからなくなったため、同期を中止しました'
      })
    ).toBe('デバイスが見つからなくなったため、同期を中止しました');
    // OS・SQLiteのエラーを含みうる技術的な失敗は、汎用の文のまま
    expect(toErrorMessage({ code: 'DATABASE', message: '曲の取得に失敗しました: disk I/O' })).toBe(
      'データベースの操作中にエラーが発生しました。もう一度お試しください。'
    );
  });

  it('英語では、画面で直せる理由は理由の文にし、ほかはコードごとの汎用の文にする', () => {
    i18n.language = 'en';
    try {
      expect(
        toErrorMessage({
          code: 'VALIDATION',
          message: '同期する対象（全曲またはプレイリスト）を選択してください'
        })
      ).toBe('Choose what to sync: all tracks or playlists.');
      // 文の後ろに値が付いていても、理由で見分ける
      expect(
        toErrorMessage({ code: 'VALIDATION', message: '画像が大きすぎます（10MBまで）' })
      ).toBe('The image is too large.');
      expect(toErrorMessage({ code: 'BUSY', message: '形式の変換を実行中です' })).toBe(
        'A format conversion is running.'
      );
      // 一覧にない文は、コードごとの汎用の文
      expect(toErrorMessage({ code: 'VALIDATION', message: '不正な位置です' })).toBe(
        'The input is invalid. Please check the values and try again.'
      );
      // 技術的な失敗は、今までどおり汎用の文
      expect(toErrorMessage({ code: 'IO', message: 'Permission denied (os error 13)' })).toBe(
        'A file error occurred. Please check the file.'
      );
    } finally {
      i18n.language = 'ja';
    }
  });

  it('英語の理由の文は、バックエンドの一覧のすべてにある', () => {
    expect(Object.keys(en.errors.byReason).sort()).toEqual(Object.keys(TRANSLATABLE_ERRORS).sort());
    // 日本語は、バックエンドのメッセージをそのまま出す
    expect(ja.errors.byReason).toEqual({});
  });

  it('文字列・Error・不明な値も変換する', () => {
    expect(toErrorMessage('失敗')).toBe('失敗');
    expect(toErrorMessage(new Error('boom'))).toBe('boom');
    expect(toErrorMessage(undefined)).toBe('エラーが発生しました');
  });
});
