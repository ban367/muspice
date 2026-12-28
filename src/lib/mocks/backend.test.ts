import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  commands,
  DEFAULT_DEVICE_TEMPLATE,
  events as bindingEvents,
  TRANSLATABLE_ERRORS
} from '#lib/bindings.js';
import type { ConvertOptions, SmartRules } from '#lib/types/models.js';
import {
  createMockBackend,
  MOCK_EVENT_NAMES,
  toCommandName,
  type MockBackend,
  type MockBackendOptions,
  type MockEventName
} from './backend';
import { mockPlaylistId, mockSmartPlaylistId, mockTrackId } from './fixtures';

/** バックエンドから送信されたイベント */
let events: { event: string; payload: unknown }[];
let backend: MockBackend;

beforeEach(() => {
  // Node環境には`window`がないため、`__TAURI_INTERNALS__`の置き場所として空オブジェクトを用意する
  vi.stubGlobal('window', {});
  events = [];
  backend = createMockBackend({
    emit: (event, payload) => events.push({ event: MOCK_EVENT_NAMES[event], payload }),
    sleep: async () => {}
  });
  mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** フォルダを選ぶダイアログ（Rust側が開く）でフォルダを選んだことにして、インポートする */
function importFolder(path: string) {
  backend.setFolderResult(path);
  return commands.importFolder('Skip');
}

/**
 * 登録済みの転送先デバイスを外す（ルートのフォルダなど、デバイスのフォルダを含むフォルダを、
 * ライブラリフォルダ・音楽フォルダにするテストで使う。デバイスと重なるフォルダは、断られるため）
 */
async function removeSyncDevices(): Promise<void> {
  for (const device of await commands.getSyncDevices()) {
    await commands.removeSyncDevice(device.id);
  }
}

/**
 * 取り込む曲を、音楽フォルダへコピーせずに今の場所のまま参照する（設定をオフにする）
 *
 * 音楽フォルダはいつもある（ADR-139）ため、既定の設定では、ファイルは音楽フォルダへコピーし、
 * ライブラリの外のフォルダは方法を選ばせる。参照の取り込み・フォルダの登録を確かめるテストで使う。
 */
async function referenceImports() {
  const settings = await commands.getSettings();
  await commands.saveSettings({ ...settings, copyToMusicFolder: false });
  // 設定の変更の通知は、テストで確かめるイベントに含めない
  events = [];
}

describe('形式の変換', () => {
  const options = (overrides: Partial<ConvertOptions> = {}): ConvertOptions => ({
    format: 'flac',
    aacBitrateKbps: 256,
    mode: 'export',
    template: '%albumartist%/%album%/%track% %title%',
    addToLibrary: false,
    ...overrides
  });
  const byTitle = async (title: string) =>
    (await commands.getAllTracks()).find((track) => track.title === title)!;

  it('変換先にできる形式を返す', async () => {
    expect(await commands.getConvertFormats()).toEqual(['aac', 'alac', 'flac', 'wav', 'aiff']);
  });

  it('書き出しの計画は、書式に従った場所と、元の曲が可逆かどうかを返す', async () => {
    const lossy = await byTitle('Paper Planes');
    const lossless = await byTitle('Morning Walk');
    const missing = await byTitle('Lost Tape');

    const plan = await commands.planConversion([lossy.id, lossless.id, missing.id], options());

    expect(plan.entries).toEqual([
      {
        trackId: lossy.id,
        sourceName: '02 Paper Planes.mp3',
        outputPath: 'Aoi Sora/Blue Horizon/02 Paper Planes.flac',
        status: 'convert',
        sourceLossless: false
      },
      {
        trackId: lossless.id,
        sourceName: '01 Morning Walk.flac',
        outputPath: 'Aoi Sora/Field Notes/01 Morning Walk.flac',
        status: 'convert',
        sourceLossless: true
      },
      {
        trackId: missing.id,
        sourceName: missing.fileName,
        outputPath: null,
        status: 'missing',
        sourceLossless: false
      }
    ]);
  });

  it('書き出しは、ライブラリを変えない（加える指定の時だけ、曲を足す）', async () => {
    const track = await byTitle('Paper Planes');
    const count = (await commands.getAllTracks()).length;

    const result = await commands.convertTracks([track.id], options());

    expect(result).toEqual({
      convertedCount: 1,
      skippedCount: 0,
      failedCount: 0,
      errors: [],
      cancelled: false
    });
    expect(await commands.getAllTracks()).toHaveLength(count);
    expect(events.filter((e) => e.event === 'convert-progress')).toEqual([
      {
        event: 'convert-progress',
        payload: { current: 1, total: 1, currentFile: '02 Paper Planes.mp3' }
      }
    ]);
    expect(events.map((e) => e.event)).not.toContain('library-changed');

    // 同じ場所へもう一度書き出すと、同じ名前のファイルがあるため、変換しない
    expect(await commands.convertTracks([track.id], options())).toMatchObject({
      convertedCount: 0,
      skippedCount: 1
    });

    // ライブラリに加える（別の形式なら、同じ名前にならない）
    const added = await commands.convertTracks(
      [track.id],
      options({ format: 'aac', aacBitrateKbps: 192, addToLibrary: true })
    );
    expect(added?.convertedCount).toBe(1);
    const tracks = await commands.getAllTracks();
    expect(tracks).toHaveLength(count + 1);
    expect(tracks.find((t) => t.filePath.startsWith('/Users/mock/Export/'))).toMatchObject({
      filePath: '/Users/mock/Export/Aoi Sora/Blue Horizon/02 Paper Planes.m4a',
      format: 'M4A',
      bitrate: 192,
      title: 'Paper Planes'
    });
    expect(events.map((e) => e.event)).toContain('library-changed');
  });

  it('書き出すフォルダを選ばなかった場合は、nullを返す', async () => {
    const track = await byTitle('Paper Planes');
    backend.setConvertExportFolder(null);

    expect(await commands.convertTracks([track.id], options())).toBeNull();
    expect(events).toEqual([]);
  });

  it('置き換えは、曲のIDを保ったまま、場所と形式を変える', async () => {
    const track = await byTitle('Paper Planes');
    await commands.setFavorite([track.id], true);
    events = [];

    const plan = await commands.planConversion([track.id], options({ mode: 'replace' }));
    expect(plan.entries[0]).toMatchObject({
      outputPath: '02 Paper Planes.flac',
      status: 'convert'
    });

    const result = await commands.convertTracks([track.id], options({ mode: 'replace' }));

    expect(result?.convertedCount).toBe(1);
    const replaced = (await commands.getAllTracks()).find((t) => t.id === track.id)!;
    expect(replaced).toMatchObject({
      filePath: track.filePath.replace(/\.mp3$/, '.flac'),
      fileName: '02 Paper Planes.flac',
      format: 'FLAC',
      title: 'Paper Planes',
      isFavorite: true
    });
    expect(events.map((e) => e.event)).toContain('library-changed');

    // 同じ形式への置き換えは、出力先が元のファイル自身（変換できる）
    const again = await commands.planConversion([track.id], options({ mode: 'replace' }));
    expect(again.entries[0].status).toBe('convert');
  });

  it('中断すると、残りの曲を変換しない', async () => {
    const tracks = (await commands.getAllTracks()).filter((t) => !t.isMissing).slice(0, 3);
    backend = createMockBackend({
      emit: (event, payload) => {
        events.push({ event: MOCK_EVENT_NAMES[event], payload });
        if (event === 'convertProgress') void commands.cancelConversion();
      },
      sleep: async () => {}
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));

    const result = await commands.convertTracks(
      tracks.map((t) => t.id),
      options({ mode: 'replace' })
    );

    expect(result).toMatchObject({ convertedCount: 1, cancelled: true });
  });

  it('入力の誤りは、VALIDATIONのエラーにする', async () => {
    const track = await byTitle('Paper Planes');
    const invalid = { code: 'VALIDATION' };
    await expect(commands.planConversion([], options())).rejects.toMatchObject(invalid);
    await expect(commands.planConversion(['x'], options())).rejects.toMatchObject(invalid);
    await expect(
      commands.planConversion([track.id], options({ template: '%nope%' }))
    ).rejects.toMatchObject(invalid);
    await expect(
      commands.convertTracks([track.id], options({ format: 'aac', aacBitrateKbps: 100 }))
    ).rejects.toMatchObject(invalid);
    // AACのほかでは、ビットレートを確かめない
    await expect(
      commands.planConversion([track.id], options({ aacBitrateKbps: 0 }))
    ).resolves.toBeDefined();
  });
});

describe('音量の解析', () => {
  const pendingCount = async () => (await commands.getLoudnessScanStatus()).pendingCount;
  const progressEvents = () => events.filter((e) => e.event === 'loudness-scan-progress');

  it('音量の情報が欠けている曲を解析し、アルバムの全曲にアルバムのゲインを書く', async () => {
    const before = await commands.getAllTracks();
    const pending = before.filter((t) => !t.isMissing && t.replayGain.trackGain === null);
    expect(pending.length).toBeGreaterThan(0);
    expect(await pendingCount()).toBeGreaterThanOrEqual(pending.length);

    const result = await commands.startLoudnessScan(null);

    expect(result).toMatchObject({ errorCount: 0, errors: [], cancelled: false });
    expect(result.writtenCount).toBeGreaterThanOrEqual(pending.length);
    expect(await pendingCount()).toBe(0);
    const after = await commands.getAllTracks();
    for (const track of after.filter((t) => !t.isMissing)) {
      expect(track.replayGain.trackGain, track.fileName).not.toBeNull();
    }
    // アルバムのゲインは、アルバムのある曲にだけ書く
    for (const { id } of pending) {
      const track = after.find((t) => t.id === id)!;
      expect(track.replayGain.albumGain === null, track.fileName).toBe(track.album === null);
    }
    // すでにあった曲のゲインは、変えない
    for (const track of before.filter((t) => t.replayGain.trackGain !== null)) {
      expect(after.find((t) => t.id === track.id)?.replayGain.trackGain).toBe(
        track.replayGain.trackGain
      );
    }
    // 進捗と完了を知らせ、曲の一覧を取り直させる
    const total = progressEvents().length;
    expect(total).toBeGreaterThanOrEqual(pending.length);
    expect(progressEvents().at(-1)?.payload).toMatchObject({ current: total, total });
    expect(events.map((e) => e.event)).toContain('library-changed');
    expect(events.at(-1)).toEqual({ event: 'loudness-scan-finished', payload: result });

    // もう一度解析しても、対象はない
    events = [];
    expect(await commands.startLoudnessScan(null)).toMatchObject({
      writtenCount: 0,
      unchangedCount: 0
    });
    expect(progressEvents()).toEqual([]);
  });

  it('選んだ曲は、ゲインがあっても解析し直す（同じ値なら書き込まない）', async () => {
    await commands.startLoudnessScan(null);
    const tracks = await commands.getAllTracks();
    // フィクスチャで、はじめからゲインのあった曲
    const target = tracks.find((t) => t.album === 'Blue Horizon')!;
    const album = tracks.filter((t) => t.album === 'Blue Horizon' && !t.isMissing);
    events = [];

    // 選んだ曲のゲインを解析した値に書き換え、アルバムのほかの曲は読むだけ
    const result = await commands.startLoudnessScan([target.id]);
    expect(progressEvents()).toHaveLength(album.length);
    expect(result).toMatchObject({ writtenCount: 1, unchangedCount: album.length - 1 });
    const rescanned = (await commands.getAllTracks()).find((t) => t.id === target.id)!;
    expect(rescanned.replayGain.trackGain).not.toBe(target.replayGain.trackGain);
    expect(rescanned.replayGain.albumGain).toBe(target.replayGain.albumGain);

    // もう一度解析すると、同じ値のため書き込まない
    events = [];
    expect(await commands.startLoudnessScan([target.id])).toMatchObject({
      writtenCount: 0,
      unchangedCount: album.length
    });
    expect(events.map((e) => e.event)).not.toContain('library-changed');
  });

  it('中断すると、解析の途中のアルバムには何も書かない', async () => {
    const before = await pendingCount();
    // 1曲目を読み終わった時点で中断する
    backend = createMockBackend({
      emit: (event, payload) => {
        events.push({ event: MOCK_EVENT_NAMES[event], payload });
        if (event === 'loudnessScanProgress') void commands.cancelLoudnessScan();
      },
      sleep: async () => {}
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));

    const result = await commands.startLoudnessScan(null);

    expect(result).toMatchObject({ writtenCount: 0, cancelled: true });
    expect(await pendingCount()).toBe(before);
    expect((await commands.getLoudnessScanStatus()).running).toBe(false);
  });

  it('同時に実行できる解析は1つで、入力の誤りはVALIDATIONのエラーにする', async () => {
    let release!: () => void;
    backend = createMockBackend({
      emit: () => {},
      sleep: () => new Promise((resolve) => (release = () => resolve()))
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));

    const running = commands.startLoudnessScan(null);
    await Promise.resolve();
    expect(await commands.getLoudnessScanStatus()).toMatchObject({ running: true, current: 0 });
    await expect(commands.startLoudnessScan(null)).rejects.toMatchObject({ code: 'BUSY' });
    await commands.cancelLoudnessScan();
    release();
    expect((await running).cancelled).toBe(true);

    await expect(commands.startLoudnessScan([])).rejects.toMatchObject({ code: 'VALIDATION' });
    await expect(commands.startLoudnessScan(['x'])).rejects.toMatchObject({ code: 'VALIDATION' });
  });
});

describe('曲の解析とAIシャッフル', () => {
  /** 解析が終わるのを待つ（バックグラウンドで進むため） */
  async function waitForAnalysis() {
    for (let i = 0; i < 100; i++) {
      if (!(await commands.getMusicAnalysisStatus()).running) return;
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    throw new Error('the analysis did not finish');
  }

  it('解析していない曲を解析し、読めない形式の曲は解析できなかった曲にする', async () => {
    const tracks = await commands.getAllTracks();
    const present = tracks.filter((track) => !track.isMissing);
    const unsupported = present.filter((track) =>
      ['ogg', 'opus', 'wv', 'ape'].includes(track.format.toLowerCase())
    );
    expect(await commands.getMusicAnalysisStatus()).toEqual({
      available: true,
      running: false,
      total: present.length,
      analyzed: 0,
      failed: 0
    });

    await commands.startMusicAnalysis();
    await waitForAnalysis();

    expect(await commands.getMusicAnalysisStatus()).toMatchObject({
      running: false,
      analyzed: present.length - unsupported.length,
      failed: unsupported.length
    });
    expect(events.filter((e) => e.event === 'music-analysis-progress').length).toBeGreaterThan(0);

    // 削除すると、解析していない状態に戻る
    expect(await commands.deleteMusicAnalysis()).toMatchObject({ analyzed: 0, failed: 0 });
  });

  it('実行中は削除できず、止めると途中で終わる', async () => {
    let release!: () => void;
    backend = createMockBackend({
      emit: () => {},
      sleep: () => new Promise((resolve) => (release = () => resolve()))
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));

    await commands.startMusicAnalysis();
    expect((await commands.getMusicAnalysisStatus()).running).toBe(true);
    await expect(commands.deleteMusicAnalysis()).rejects.toMatchObject({ code: 'BUSY' });

    await commands.stopMusicAnalysis();
    release();
    await waitForAnalysis();
    const status = await commands.getMusicAnalysisStatus();
    expect(status.analyzed + status.failed).toBeLessThanOrEqual(1);
  });

  it('解析の途中に外した曲は飛ばし、読み込んだ曲も続けて解析する', async () => {
    // 待っている処理（解析とインポートの1歩ずつ）を、テストから進める
    const waiting: (() => void)[] = [];
    const releaseAll = () => waiting.splice(0).forEach((resolve) => resolve());
    backend = createMockBackend({
      emit: () => {},
      sleep: () => new Promise((resolve) => waiting.push(resolve))
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));
    const [removed] = (await commands.getAllTracks()).filter((track) => !track.isMissing);

    await commands.startMusicAnalysis();
    await commands.deleteTracksCommand([removed.id]);
    let runningWhenImported: boolean | null = null;
    const importing = commands.importFiles('Skip').then(async () => {
      runningWhenImported = (await commands.getMusicAnalysisStatus()).running;
    });
    for (
      let i = 0;
      i < 1000 &&
      (runningWhenImported === null || (await commands.getMusicAnalysisStatus()).running);
      i++
    ) {
      releaseAll();
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    await importing;

    // 読み込んだのは、解析の途中
    expect(runningWhenImported).toBe(true);
    const status = await commands.getMusicAnalysisStatus();
    expect(status.running).toBe(false);
    expect(status.analyzed + status.failed).toBe(status.total);
    expect(status.total).toBe(
      (await commands.getAllTracks()).filter((track) => !track.isMissing).length
    );
  });

  it('AIシャッフルは、今の曲・避ける曲・見つからない曲を選ばない', async () => {
    const tracks = await commands.getAllTracks();
    const present = tracks.filter((track) => !track.isMissing);
    const [current, ...others] = present;
    const allowed = others[0];
    const excluded = others.slice(1).map((track) => track.id);

    for (let i = 0; i < 10; i++) {
      const picked = await commands.pickAiShuffleTrack(current.id, excluded);
      expect(picked?.id).toBe(allowed.id);
    }
    // すべて避けると、今の曲だけを避けて選ぶ
    const fallback = await commands.pickAiShuffleTrack(
      current.id,
      others.map((track) => track.id)
    );
    expect(fallback).not.toBeNull();
    expect(fallback?.id).not.toBe(current.id);
    expect(fallback?.isMissing).toBe(false);

    await expect(commands.pickAiShuffleTrack('x', [])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });
});

describe('ファイルの整理', () => {
  const DEFAULT = '%albumartist%/%album%/%track% %title%';

  it('計画を立てるだけでは、曲の場所を変えない', async () => {
    const tracks = await commands.getAllTracks();
    const compilation = tracks.find((track) => track.title === 'Harbor Lights')!;

    const plan = await commands.planFileOrganize([compilation.id], DEFAULT, 'libraryFolder');

    // コンピレーションの曲は、アルバムアーティストのフォルダへ移す
    expect(plan.entries).toEqual([
      {
        trackId: compilation.id,
        currentPath: 'ネオン通り/City Nights Collection/01 Harbor Lights.mp3',
        newPath: 'Various Artists/City Nights Collection/01 Harbor Lights.mp3',
        status: 'move'
      }
    ]);
    const after = await commands.getAllTracks();
    expect(after.find((track) => track.id === compilation.id)?.filePath).toBe(compilation.filePath);
  });

  it('動かせる曲だけを移し、トラックのIDとお気に入りは変えない', async () => {
    backend.addDuplicateTracks();
    const tracks = await commands.getAllTracks();
    const downloads = tracks.filter((track) => track.filePath.includes('/Downloads/'));
    expect(downloads).toHaveLength(4);
    const favorite = downloads.find((track) => track.fileName === 'overclock.flac')!;
    await commands.setFavorite([favorite.id], true);
    events = [];

    const ids = downloads.map((track) => track.id);
    const plan = await commands.planFileOrganize(ids, DEFAULT, 'libraryFolder');
    expect(plan.entries.map((entry) => entry.status).sort()).toEqual([
      'move',
      'sameTarget',
      'sameTarget',
      'targetExists'
    ]);

    const result = await commands.organizeFiles(ids, DEFAULT, 'libraryFolder');

    expect(result).toEqual({
      movedCount: 1,
      skippedCount: 3,
      failedCount: 0,
      errors: [],
      cancelled: false
    });
    expect(events).toContainEqual({
      event: 'organize-progress',
      payload: { current: 1, total: 1, currentFile: 'overclock.flac' }
    });
    const moved = (await commands.getAllTracks()).find((track) => track.id === favorite.id)!;
    expect(moved.filePath).toBe(
      '/Users/demo/Music/The Voltage/Midnight Circuit/01 ｏｖｅｒｃｌｏｃｋ.flac'
    );
    expect(moved.fileName).toBe('01 ｏｖｅｒｃｌｏｃｋ.flac');
    expect(moved.isFavorite).toBe(true);
    expect(events.map((e) => e.event)).toContain('library-changed');
  });

  it('入力の誤りは、VALIDATIONのエラーにする', async () => {
    const [track] = await commands.getAllTracks();
    await expect(commands.planFileOrganize([], DEFAULT, 'libraryFolder')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.planFileOrganize(['x'], DEFAULT, 'libraryFolder')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(
      commands.organizeFiles([track.id], '%unknown%', 'libraryFolder')
    ).rejects.toMatchObject({
      code: 'VALIDATION',
      message: '使えない項目です: %unknown%'
    });
  });
});

describe('音楽フォルダへ集める', () => {
  /** 別のドライブ（`/Volumes/Backup`）から、参照して取り込んだ曲（ファイル名の順） */
  async function importFromBackup() {
    await referenceImports();
    backend.setFolderResult('/Volumes/Backup/Album');
    await commands.importFolder('Skip');
    return (await commands.getAllTracks())
      .filter((track) => track.filePath.startsWith('/Volumes/Backup/Album/'))
      .sort((a, b) => a.fileName.localeCompare(b.fileName));
  }

  it('音楽フォルダがなければ（既定の音楽フォルダを用意できなかった）、NOT_FOUNDにする', async () => {
    backend.clearMusicFolder();
    const [track] = await commands.getAllTracks();
    await expect(
      commands.planFileOrganize([track.id], '%title%', 'musicFolder')
    ).rejects.toMatchObject({ code: 'NOT_FOUND' });
  });

  it('音楽フォルダの書式で、別のドライブの曲はコピーとして計画する', async () => {
    const backup = await importFromBackup();
    backend.markMusicFolder('/Users/demo/Music');

    // 画面の書式は使わない
    const plan = await commands.planFileOrganize(
      backup.map((track) => track.id),
      '%title%',
      'musicFolder'
    );

    expect(plan.entries[0]).toMatchObject({
      currentPath: 'Mock Track 01.mp3',
      newPath: 'Mock Importer/Album/1-01 Mock Track 01.mp3',
      status: 'move'
    });
    expect(plan.copyCount).toBe(6);
    expect(plan.copyBytes).toBe(backup.reduce((sum, track) => sum + track.fileSize, 0));
    expect(plan.freeBytes).toBeGreaterThan(plan.copyBytes);
  });

  it('集めた曲は音楽フォルダへ移り、IDは変えない', async () => {
    const backup = await importFromBackup();
    backend.markMusicFolder('/Users/demo/Music');
    const ids = backup.map((track) => track.id);

    const result = await commands.organizeFiles(ids, '', 'musicFolder');

    expect(result).toMatchObject({ movedCount: 6, cancelled: false });
    const moved = (await commands.getAllTracks()).find((track) => track.id === ids[0])!;
    expect(moved.filePath).toBe('/Users/demo/Music/Mock Importer/Album/1-01 Mock Track 01.mp3');
  });

  it('空き容量が足りなければ、何も移さない', async () => {
    const backup = await importFromBackup();
    backend.markMusicFolder('/Users/demo/Music');
    backend.setMusicFolderFreeBytes(1024);

    await expect(
      commands.organizeFiles(
        backup.map((track) => track.id),
        '',
        'musicFolder'
      )
    ).rejects.toMatchObject({ code: 'VALIDATION' });
    expect(await commands.getAllTracks()).toEqual(expect.arrayContaining(backup));
  });

  it('中止すると、次の曲の前で止まる', async () => {
    // 1曲目を移している間（整理の待ち時間）に止めて、中止を送る
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    backend = createMockBackend({
      emit: (event, payload) => events.push({ event: MOCK_EVENT_NAMES[event], payload }),
      sleep: (ms) => (ms === 200 ? gate : Promise.resolve())
    });
    const backup = await importFromBackup();
    backend.markMusicFolder('/Users/demo/Music');
    events = [];

    const running = commands.organizeFiles(
      backup.map((track) => track.id),
      '',
      'musicFolder'
    );
    await vi.waitFor(() => expect(events.map((e) => e.event)).toContain('organize-progress'));
    // 実行中は、ほかの整理を始めない
    await expect(commands.organizeFiles([backup[0].id], '', 'musicFolder')).rejects.toMatchObject({
      code: 'BUSY'
    });
    await commands.cancelFileOrganize();
    release();
    const result = await running;

    expect(result).toMatchObject({ cancelled: true, movedCount: 1 });
  });
});

describe('音楽フォルダを整理された状態に保つ', () => {
  /** 音楽フォルダ（OSの音楽フォルダ）の中の曲 */
  const inMusicFolder = async () =>
    (await commands.getAllTracks()).find(
      (track) => track.title === 'Harbor Lights' && !track.isMissing
    )!;

  it('設定がオフなら、タグを保存しても移さない', async () => {
    backend.markMusicFolder('/Users/demo/Music');
    const track = await inMusicFolder();

    const organized = await commands.updateTrackMetadata(track.id, {
      title: 'Harbor Lights',
      artist: track.artist,
      album: 'Renamed Album',
      albumArtist: track.albumArtist,
      trackNumber: track.trackNumber
    });

    expect(organized).toBeNull();
    expect((await inMusicFolder()).filePath).toBe(track.filePath);
  });

  it('オンなら、音楽フォルダの曲を書式どおりの場所へ移し直す', async () => {
    backend.markMusicFolder('/Users/demo/Music');
    const settings = await commands.getSettings();
    await commands.saveSettings({ ...settings, keepMusicFolderOrganized: true });
    const track = await inMusicFolder();
    events = [];

    const result = await commands.updateMultipleTracksMetadata([track.id], {
      album: 'Renamed Album'
    });

    expect(result.organized).toEqual({ movedCount: 1, notMovedCount: 0, errors: [] });
    expect((await inMusicFolder()).filePath).toBe(
      '/Users/demo/Music/Various Artists/Renamed Album/1-01 Harbor Lights.mp3'
    );
    expect(events.map((e) => e.event)).toContain('library-changed');
  });

  it('音楽フォルダがなければ（既定の音楽フォルダを用意できなかった）、移さない', async () => {
    backend.clearMusicFolder();
    const settings = await commands.getSettings();
    await commands.saveSettings({ ...settings, keepMusicFolderOrganized: true });
    const track = await inMusicFolder();

    const result = await commands.applyMetadataChanges([
      { trackId: track.id, metadata: { album: 'Renamed Album' } }
    ]);

    expect(result.organized).toBeNull();
    expect((await inMusicFolder()).filePath).toBe(track.filePath);
  });
});

describe('コマンドの対応付け', () => {
  it('bindings.tsの全コマンドのIPC名がハンドラ名に変換できる', async () => {
    const invoked: string[] = [];
    mockIPC((cmd) => {
      invoked.push(cmd);
      return null;
    });

    // 引数は検証しないため、すべて省略して呼び出す
    const allCommands: ((...args: never[]) => Promise<unknown>)[] = Object.values(commands);
    for (const command of allCommands) {
      await command();
    }

    expect(invoked.map(toCommandName)).toEqual(Object.keys(commands));
  });

  it('複数の引数を宣言順のとおり位置引数として受け取る', async () => {
    const trackId = mockTrackId(2);
    await commands.setRating([trackId], 3);

    const tracks = await commands.getAllTracks();
    expect(tracks.find((track) => track.id === trackId)?.rating).toBe(3);
  });

  it('評価は、付けられない曲の理由を返して、残りの曲に付ける', async () => {
    const missing = (await commands.getAllTracks()).find((track) => track.isMissing)!;
    const result = await commands.setRating(
      [mockTrackId(1), missing.id, mockTrackId(999), mockTrackId(2), mockTrackId(1)],
      8
    );

    // 同じ曲を2回渡しても、1曲として数える
    expect(result.updatedTrackIds).toEqual([mockTrackId(1), mockTrackId(2)]);
    expect(result.failedTracks.map(({ trackId, error }) => [trackId, error.code])).toEqual([
      [missing.id, 'NOT_FOUND'],
      [mockTrackId(999), 'NOT_FOUND']
    ]);
    const ratings = new Map((await commands.getAllTracks()).map((t) => [t.id, t.rating]));
    expect(ratings.get(mockTrackId(1))).toBe(8);
    expect(ratings.get(mockTrackId(2))).toBe(8);
    expect(ratings.get(missing.id)).toBe(missing.rating);

    await expect(commands.setRating([], 8)).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('戻り値は複製され、書き換えてもバックエンドの状態に影響しない', async () => {
    const [first] = await commands.getAllTracks();
    first.title = '書き換え';

    const [again] = await commands.getAllTracks();
    expect(again.title).not.toBe('書き換え');
  });
});

describe('大量のトラック', () => {
  it('extraTrackCountで指定した数のトラックを、フィクスチャに加えて上限なく返す', async () => {
    const fixtureCount = (await commands.getAllTracks()).length;
    const backend = createMockBackend({ emit: () => {}, extraTrackCount: 2500 });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));

    const tracks = await commands.getAllTracks();
    expect(tracks).toHaveLength(fixtureCount + 2500);
    expect(new Set(tracks.map((track) => track.id)).size).toBe(tracks.length);
    // 一覧の先頭には、フィクスチャが並ぶ
    expect(tracks.slice(0, fixtureCount).some((track) => track.title?.startsWith('Bulk'))).toBe(
      false
    );
    expect(tracks[fixtureCount].title).toBe('Bulk Track 000001');

    const albums = await commands.getAlbums();
    expect(albums.reduce((total, album) => total + album.trackCount, 0)).toBe(
      tracks.filter((track) => track.album !== null).length
    );
  });
});

describe('エラー', () => {
  it('Rust側と同じ{ code, message }形式でrejectする', async () => {
    await expect(commands.setRating([mockTrackId(1)], 11)).rejects.toEqual({
      code: 'VALIDATION',
      message: '評価は、星0から5までを0.5刻みで指定してください'
    });
    await expect(commands.setFavorite(['invalid'], true)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.setFavorite([mockTrackId(999)], true)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });
});

describe('曲のコピー', () => {
  it('見つからない曲を数え、ライブラリにない曲は飛ばす', async () => {
    const tracks = await commands.getAllTracks();
    const missing = tracks.find((track) => track.isMissing)!;
    const found = tracks.filter((track) => !track.isMissing).slice(0, 2);
    const ids = [...found, missing].map((track) => track.id);
    await expect(commands.copyTracks([...ids, mockTrackId(999)])).resolves.toEqual({
      copiedCount: 2,
      missingCount: 1
    });
    await expect(commands.copyTracks([mockTrackId(999)])).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });

    // 外へのドラッグ（コピーと同じ曲。入れるファイルはコンソールに出す）
    await expect(commands.attachFilesToDrag(ids)).resolves.toBeNull();
    await expect(commands.attachFilesToDrag([mockTrackId(999)])).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });
});

describe('トラック', () => {
  it('一覧は追加日時の新しい順に返す', async () => {
    const tracks = await commands.getAllTracks();
    const createdAts = tracks.map((track) => track.createdAt);

    expect(createdAts).toEqual([...createdAts].sort().reverse());
  });

  it('検索は大文字小文字を区別せず部分一致し、空のクエリは空配列を返す', async () => {
    const tracks = await commands.searchTracks('voltage');

    expect(tracks.length).toBeGreaterThan(0);
    expect(tracks.every((track) => track.artist === 'The Voltage')).toBe(true);
    expect(await commands.searchTracks('   ')).toEqual([]);
  });

  it('検索は記号を取り除かず、文字として探す', async () => {
    // 記号を取り除くと「voltage」になり、The Voltageの曲に一致してしまう
    expect(await commands.searchTracks("voltage'")).toEqual([]);
    expect(await commands.searchTracks('"voltage"')).toEqual([]);
    expect((await commands.searchTracks('voltage')).length).toBeGreaterThan(0);
  });

  it('検索は語の途中に一致し、全角と半角・ひらがなとカタカナを同じとみなす', async () => {
    const titles = async (query: string) =>
      (await commands.searchTracks(query)).map((track) => track.title).sort();

    // 区切りのない日本語の途中・1文字
    expect(await titles('ドライブ')).toEqual(['ミッドナイト・ドライブ']);
    expect(await titles('港')).toEqual(['港の灯り']);
    // ひらがなで入力してカタカナの曲、全角の英字で入力して半角の曲
    expect(await titles('どらいぶ')).toEqual(['ミッドナイト・ドライブ']);
    expect(await titles('ＯＶＥＲ')).toEqual(['Overclock']);
    // 空白で区切った語を、すべて含む曲（項目が違ってもよい）
    expect(await titles('voltage rain')).toEqual(['Neon Rain']);
    expect(await titles('voltage どらいぶ')).toEqual([]);
  });

  it('アルバムの一覧は曲を持たず、曲数・長さ・代表の曲がアルバムの曲と一致する', async () => {
    const albums = await commands.getAlbums();
    const names = albums.map((album) => album.name);

    expect(names).toEqual([...names].sort((a, b) => (a.toLowerCase() < b.toLowerCase() ? -1 : 1)));
    for (const album of albums) {
      const tracks = await commands.getAlbumTracks(album.name, album.artist);
      expect(album.trackCount).toBe(tracks.length);
      expect(album.totalDuration).toBe(tracks.reduce((sum, t) => sum + (t.duration ?? 0), 0));
      expect(album.representativeTrackId).toBe(tracks[0].id);
      // アルバムのアーティストは、アルバムアーティスト（なければ曲のアーティスト）
      expect(tracks.every((t) => (t.albumArtist ?? t.artist) === album.artist)).toBe(true);
      expect('tracks' in album).toBe(false);
    }
    // すべてのアルバムの曲を合わせると、アルバムのある曲の数になる
    const albumTrackCount = (await commands.getAllTracks()).filter((t) => t.album !== null).length;
    expect(albums.reduce((total, album) => total + album.trackCount, 0)).toBe(albumTrackCount);
  });

  it('アルバムの曲はトラック番号の順に返し、見つからないアルバムは空配列を返す', async () => {
    const numbers = (await commands.getAlbumTracks('Blue Horizon', 'Aoi Sora')).map(
      (t) => t.trackNumber
    );

    expect(numbers).toEqual([1, 2, 3, 4]);
    expect(await commands.getAlbumTracks('ないアルバム', 'Aoi Sora')).toEqual([]);
    expect(await commands.getAlbumTracks('Blue Horizon', '別のアーティスト')).toEqual([]);
  });

  it('アルバムは「アルバムアーティスト（なければ曲のアーティスト）＋アルバム名」でまとめる', async () => {
    const albums = await commands.getAlbums();
    const find = (name: string) => albums.filter((album) => album.name === name);

    // コンピレーションは、曲ごとのアーティストが違っても1つのアルバム
    expect(find('City Nights Collection')).toMatchObject([
      { artist: 'Various Artists', trackCount: 3 }
    ]);
    // フィーチャリングの曲は、アルバムアーティストのアルバムに入る
    expect(find('Field Notes')).toMatchObject([{ artist: 'Aoi Sora', trackCount: 3 }]);
    // 別のアーティストの同じ名前のアルバムは、別のアルバム
    expect(find('Sketches').map((album) => album.artist)).toEqual(['Kenji Mori', 'The Voltage']);

    const compilation = await commands.getAlbumTracks('City Nights Collection', 'Various Artists');
    expect(compilation.map((t) => t.artist)).toEqual(['ネオン通り', 'Aoi Sora', 'Mika Hayashi']);
  });

  it('アーティストはアルバムアーティストでまとめ、コンピレーションの参加アーティストごとに分けない', async () => {
    const artists = await commands.getArtists();
    const names = artists.map((artist) => artist.name);

    expect(names).toContain('Various Artists');
    expect(names).not.toContain('Aoi Sora feat. Mika Hayashi');

    // 曲ごとのアーティストが違う曲も、アルバムアーティストのアルバムに入る
    const aoi = await commands.getArtistAlbums('Aoi Sora');
    const fieldNotes = aoi.find((album) => album.name === 'Field Notes');
    expect(fieldNotes?.tracks.map((t) => t.artist)).toEqual([
      'Aoi Sora',
      'Aoi Sora',
      'Aoi Sora feat. Mika Hayashi'
    ]);
    // コンピレーションの曲は、参加アーティストのアルバムには入らない
    expect(aoi.map((album) => album.name)).not.toContain('City Nights Collection');
    expect(await commands.searchTracks('various artists')).toHaveLength(3);
  });

  it('アルバムアーティストのアルバムは、アルバムの一覧の1件と同じまとまりで、まとめたアーティストの下に入る', async () => {
    const albums = await commands.getAlbums();
    // どのアルバムも、まとめたアーティストのアルバムに1回だけ入る（アルバムのない曲は含めない）
    const artists = [...new Set(albums.map((album) => album.artist))];
    const groups = (
      await Promise.all(artists.map((artist) => commands.getAlbumArtistAlbums(artist)))
    ).flat();
    expect(groups.map((group) => [group.name, group.artist]).sort()).toEqual(
      albums.map((album) => [album.name, album.artist]).sort()
    );
    expect(groups.map((group) => group.name)).not.toContain('不明なアルバム');

    // コンピレーションは、アルバムアーティストの下だけに入る（参加アーティストの下には入らない）
    const various = await commands.getAlbumArtistAlbums('Various Artists');
    expect(various.map((album) => album.name)).toEqual(['City Nights Collection']);
    expect(various[0].tracks.map((t) => t.artist)).toEqual([
      'ネオン通り',
      'Aoi Sora',
      'Mika Hayashi'
    ]);
    expect(
      (await commands.getAlbumArtistAlbums('Aoi Sora')).map((album) => album.name)
    ).not.toContain('City Nights Collection');
    // アルバムの曲の一覧には、まとめたアーティストの読みを含めない（Rustの`AlbumGroup`と同じ）
    expect(various[0]).not.toHaveProperty('artistSortName');
    expect(various[0]).not.toHaveProperty('year');
    expect(various[0]).not.toHaveProperty('addedAt');
  });

  it('アルバムの一覧は、最も多い年と、最も新しい曲の追加した日時を持つ', async () => {
    const tracks = (await commands.getAllTracks()).filter((t) => t.album === 'Blue Horizon');
    const album = (await commands.getAlbums()).find((a) => a.name === 'Blue Horizon');

    expect(album?.year).toBe(2021);
    expect(album?.addedAt).toBe(
      tracks
        .map((t) => t.createdAt)
        .sort()
        .at(-1)
    );
  });

  it('アーティストのアルバムでは、アルバム未設定のトラックを「不明なアルバム」にまとめる', async () => {
    const artist = (await commands.getArtists()).find((a) => a.name === 'The Voltage');
    const albums = await commands.getArtistAlbums('The Voltage');

    expect(albums.map((album) => album.name)).toContain('不明なアルバム');
    expect(artist?.albumCount).toBe(albums.length);
    expect(artist?.trackCount).toBe(albums.reduce((total, album) => total + album.trackCount, 0));
    expect(artist?.representativeTrackId).toBe(albums[0].representativeTrackId);
  });

  it('アーティスト・ジャンルが複数ある曲は、それぞれの値の一覧・絞り込みに出る', async () => {
    const track = (await commands.getAllTracks()).find(
      (t) => !t.isMissing && t.albumArtist === null && t.album !== null
    )!;
    const tags = await commands.getTrackTags(track.id);
    await commands.updateTrackMetadata(track.id, {
      ...tags,
      artist: 'Duo One; Duo Two',
      genre: 'Bossa Nova; Chanson',
      artistSort: 'でゅお わん; でゅお つー'
    });

    // アーティストの一覧: それぞれのアーティストに入る（つないだ文字列の項目はない）
    const artists = await commands.getArtists();
    const names = artists.map((artist) => artist.name);
    expect(names).toEqual(expect.arrayContaining(['Duo One', 'Duo Two']));
    expect(names).not.toContain('Duo One; Duo Two');
    const duoTwo = artists.find((artist) => artist.name === 'Duo Two')!;
    expect(duoTwo).toMatchObject({ trackCount: 1, albumCount: 1, sortName: 'でゅお つー' });
    expect(duoTwo.representativeTrackId).toBe(track.id);

    // アーティストの詳細: アルバムの`artist`は、アルバムをまとめるアーティスト（つないだ文字列）
    const albums = await commands.getArtistAlbums('Duo Two');
    expect(albums).toHaveLength(1);
    expect(albums[0]).toMatchObject({ name: track.album, artist: 'Duo One; Duo Two' });
    expect(albums[0].tracks.map((t) => t.id)).toEqual([track.id]);
    expect(
      (await commands.getAlbumTracks(track.album!, 'Duo One; Duo Two')).map((t) => t.id)
    ).toEqual([track.id]);
    expect(await commands.getArtistAlbums('Duo One; Duo Two')).toEqual([]);
    // アルバムアーティストのアルバムは、つないだ文字列で取得する（それぞれのアーティストでは取得しない）
    const duo = await commands.getAlbumArtistAlbums('Duo One; Duo Two');
    expect(duo.map((album) => album.tracks.map((t) => t.id))).toEqual([[track.id]]);
    expect(await commands.getAlbumArtistAlbums('Duo Two')).toEqual([]);
    // アルバムの一覧には、まとめたアーティストの読みを入れる
    const duoAlbum = (await commands.getAlbums()).find(
      (album) => album.artist === 'Duo One; Duo Two'
    );
    expect(duoAlbum?.artistSortName).toBe('でゅお わん; でゅお つー');

    // ジャンル
    const genres = (await commands.getGenres()).map((genre) => genre.name);
    expect(genres).toEqual(expect.arrayContaining(['Bossa Nova', 'Chanson']));
    expect(genres).not.toContain('Bossa Nova; Chanson');
    expect((await commands.getGenreTracks('Chanson')).map((t) => t.id)).toEqual([track.id]);

    // 値の一覧
    expect(await commands.getUniqueArtists()).toEqual(
      expect.arrayContaining(['Duo One', 'Duo Two'])
    );
    expect(await commands.getUniqueGenres()).toEqual(
      expect.arrayContaining(['Bossa Nova', 'Chanson'])
    );
  });

  it('ジャンルの一覧は、曲数と代表の曲がジャンルの曲と一致する', async () => {
    const genres = await commands.getGenres();

    expect(genres.length).toBeGreaterThan(0);
    for (const genre of genres) {
      const tracks = await commands.getGenreTracks(genre.name);
      expect(genre.trackCount).toBe(tracks.length);
      expect(genre.representativeTrackId).toBe(tracks[0].id);
      expect(tracks.every((track) => track.genre === genre.name)).toBe(true);
    }
  });

  it('作曲者の一覧と曲（複数の作曲者は、それぞれに入る。作曲者のない曲は、入らない）', async () => {
    const [first, second] = [mockTrackId(1), mockTrackId(2)];
    await commands.updateMultipleTracksMetadata([first], { composer: 'Lennon;McCartney' });
    await commands.updateMultipleTracksMetadata([second], { composer: 'McCartney' });

    const track = (await commands.getAllTracks()).find((t) => t.id === first)!;
    expect(track.details.composer).toBe('Lennon; McCartney');
    const composers = await commands.getComposers();
    expect(composers.find((composer) => composer.name === 'Lennon')?.trackCount).toBe(1);
    expect(composers.find((composer) => composer.name === 'McCartney')?.trackCount).toBe(2);
    expect(composers.map((composer) => composer.name)).not.toContain('Lennon; McCartney');
    for (const composer of composers) {
      const tracks = await commands.getComposerTracks(composer.name);
      expect(composer.trackCount).toBe(tracks.length);
      expect(composer.representativeTrackId).toBe(tracks[0].id);
    }
  });

  it('一括編集は指定したフィールドだけを更新する', async () => {
    const ids = [mockTrackId(1), mockTrackId(2)];
    await commands.updateMultipleTracksMetadata(ids, { genre: 'Rock' });

    const tracks = (await commands.getAllTracks()).filter((track) => ids.includes(track.id));
    expect(tracks.map((track) => track.genre)).toEqual(['Rock', 'Rock']);
    expect(tracks.every((track) => track.artist === 'Aoi Sora')).toBe(true);
  });
});

describe('お気に入り', () => {
  const isFavorite = async (trackId: string) =>
    (await commands.getAllTracks()).find((track) => track.id === trackId)!.isFavorite;

  it('複数の曲をまとめてお気に入りにし、最近お気に入りにした曲を先に返す', async () => {
    const before = await commands.getFavoriteTracks();
    const targets = (await commands.getAllTracks())
      .filter((track) => !track.isFavorite)
      .slice(0, 2)
      .map((track) => track.id);

    await commands.setFavorite(targets, true);

    const favorites = await commands.getFavoriteTracks();
    expect(favorites).toHaveLength(before.length + 2);
    expect(
      favorites
        .slice(0, 2)
        .map((track) => track.id)
        .sort()
    ).toEqual([...targets].sort());
    expect(favorites.every((track) => track.isFavorite)).toBe(true);
  });

  it('お気に入りから外す', async () => {
    const [first, second] = await commands.getFavoriteTracks();

    await commands.setFavorite([first.id], false);

    expect(await isFavorite(first.id)).toBe(false);
    expect(await isFavorite(second.id)).toBe(true);
    expect((await commands.getFavoriteTracks()).some((track) => track.id === first.id)).toBe(false);
  });

  it('見つからない曲があれば、1曲も変えない', async () => {
    const target = (await commands.getAllTracks()).find((track) => !track.isFavorite)!.id;

    await expect(commands.setFavorite([target, mockTrackId(999)], true)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
    expect(await isFavorite(target)).toBe(false);
  });
});

describe('再生統計', () => {
  it('再生回数に数えると、再生履歴の先頭に加わる', async () => {
    const trackId = mockTrackId(20);
    const before = await commands.getPlayHistory();
    const track = (await commands.getAllTracks()).find((t) => t.id === trackId)!;

    const update = await commands.incrementPlayCount(trackId);
    expect(update.playCount).toBe(track.playCount + 1);
    expect((await commands.getAllTracks()).find((t) => t.id === trackId)?.lastPlayedAt).toBe(
      update.lastPlayedAt
    );

    const history = await commands.getPlayHistory();
    expect(history).toHaveLength(before.length + 1);
    expect(history[0].trackId).toBe(trackId);
    // 行を見分けるIDは、すべて違う
    expect(new Set(history.map((entry) => entry.id)).size).toBe(history.length);
  });

  it('再生履歴は新しい順で、同じ曲が何度も出る', async () => {
    const history = await commands.getPlayHistory();

    expect(history.length).toBeGreaterThan(10);
    const times = history.map((entry) => Date.parse(entry.playedAt));
    expect(times).toEqual([...times].sort((a, b) => b - a));
    expect(new Set(history.map((entry) => entry.trackId)).size).toBeLessThan(history.length);
  });

  it('再生回数をリセットし、元に戻せる（その間の再生は残る）', async () => {
    const statsOf = async (id: string) => {
      const track = (await commands.getAllTracks()).find((t) => t.id === id)!;
      return [track.playCount, track.skipCount, track.lastPlayedAt];
    };
    const history = await commands.getPlayHistory();
    const { trackId } = history[0];
    const [playCount, skipCount] = await statsOf(trackId);

    const removed = await commands.resetPlayCounts([trackId, trackId]);
    expect(removed.changes).toHaveLength(1);
    expect(await statsOf(trackId)).toEqual([0, 0, null]);
    // 再生履歴は残る
    expect(await commands.getPlayHistory()).toEqual(history);
    // もう一度リセットしても、変わる曲はない
    expect((await commands.resetPlayCounts([trackId])).changes).toEqual([]);

    const { lastPlayedAt } = await commands.incrementPlayCount(trackId);
    await commands.restorePlays(removed);
    expect(await statsOf(trackId)).toEqual([Number(playCount) + 1, skipCount, lastPlayedAt]);
  });

  it('再生履歴を消すと、その分の再生回数が減り、元に戻せる', async () => {
    const history = await commands.getPlayHistory();
    const { trackId } = history[0];
    const plays = history.filter((entry) => entry.trackId === trackId);
    const before = (await commands.getAllTracks()).find((t) => t.id === trackId)!;

    const removed = await commands.deletePlayHistory([plays[0].id]);
    expect(removed.entries).toEqual([plays[0]]);
    const after = (await commands.getAllTracks()).find((t) => t.id === trackId)!;
    expect(after.playCount).toBe(before.playCount - 1);
    expect(await commands.getPlayHistory()).toHaveLength(history.length - 1);

    await commands.restorePlays(removed);
    expect(await commands.getPlayHistory()).toEqual(history);
    expect((await commands.getAllTracks()).find((t) => t.id === trackId)).toEqual(before);
  });

  it('再生履歴をすべて消しても、再生回数は変わらない', async () => {
    const tracks = await commands.getAllTracks();
    const count = (await commands.getPlayHistory()).length;

    expect(await commands.clearPlayHistory()).toBe(count);
    expect(await commands.getPlayHistory()).toEqual([]);
    expect(await commands.getAllTracks()).toEqual(tracks);
  });

  it('スキップ回数を数える（再生回数・再生履歴は変えない）', async () => {
    const trackId = mockTrackId(2);
    const before = (await commands.getAllTracks()).find((t) => t.id === trackId)!;
    const historyLength = (await commands.getPlayHistory()).length;

    expect(await commands.incrementSkipCount(trackId)).toBe(before.skipCount + 1);

    const after = (await commands.getAllTracks()).find((t) => t.id === trackId)!;
    expect(after.skipCount).toBe(before.skipCount + 1);
    expect(after.playCount).toBe(before.playCount);
    expect(await commands.getPlayHistory()).toHaveLength(historyLength);
  });

  it('よく再生する曲は、再生回数の多い順に返す', async () => {
    const tracks = await commands.getMostPlayedTracks(5);

    expect(tracks).toHaveLength(5);
    const counts = tracks.map((track) => track.playCount);
    expect(counts).toEqual([...counts].sort((a, b) => b - a));
  });

  it('ライブラリから外した曲は、再生履歴からも消える', async () => {
    const [latest] = await commands.getPlayHistory();

    await commands.deleteTracksCommand([latest.trackId]);

    const history = await commands.getPlayHistory();
    expect(history.some((entry) => entry.trackId === latest.trackId)).toBe(false);
  });
});

describe('曲のタグ（編集画面）', () => {
  const trackId = mockTrackId(1);

  it('1曲の編集は、すべての項目を置き換える（データベースにない項目も読み直せる）', async () => {
    const before = await commands.getTrackTags(trackId);
    expect(before.title).toBeTruthy();
    expect(before.composer).toBeUndefined();

    await commands.updateTrackMetadata(trackId, {
      title: '新しいタイトル',
      albumArtist: 'Various Artists',
      trackNumber: 7,
      discNumber: 2,
      composer: '作曲者',
      bpm: 128,
      compilation: true,
      lyrics: '歌詞'
    });

    expect(await commands.getTrackTags(trackId)).toEqual({
      title: '新しいタイトル',
      albumArtist: 'Various Artists',
      trackNumber: 7,
      discNumber: 2,
      composer: '作曲者',
      bpm: 128,
      compilation: true,
      lyrics: '歌詞'
    });
    const track = (await commands.getAllTracks()).find((t) => t.id === trackId)!;
    expect(track).toMatchObject({
      title: '新しいタイトル',
      artist: null,
      albumArtist: 'Various Artists',
      trackNumber: 7,
      discNumber: 2
    });
  });

  it('一括編集は、値のある項目だけを変える', async () => {
    const ids = [mockTrackId(1), mockTrackId(2)];
    const titles = (await commands.getAllTracks())
      .filter((track) => ids.includes(track.id))
      .map((track) => track.title);
    await commands.updateTrackMetadata(ids[0], { title: titles[0] ?? 'x', composer: '元の作曲者' });

    await commands.updateMultipleTracksMetadata(ids, { grouping: 'グループ', discNumber: 3 });

    const first = await commands.getTrackTags(ids[0]);
    expect(first).toMatchObject({ composer: '元の作曲者', grouping: 'グループ', discNumber: 3 });
    expect((await commands.getTrackTags(ids[1])).grouping).toBe('グループ');

    // コンピレーションの印は、付けて外せる
    await commands.updateMultipleTracksMetadata(ids, { compilation: true });
    expect((await commands.getTrackTags(ids[1])).compilation).toBe(true);
    await commands.updateMultipleTracksMetadata(ids, { compilation: false });
    expect((await commands.getTrackTags(ids[1])).compilation).toBeUndefined();
  });

  it('発売日と年は、同じ項目として扱う（年だけを変えた時は、月日を残す。元に戻せる）', async () => {
    await commands.updateTrackMetadata(trackId, {
      title: '曲',
      year: 2020,
      releaseDate: '1999-05-03',
      lyricist: '作詞者'
    });
    const listed = async () => (await commands.getAllTracks()).find((t) => t.id === trackId)!;
    expect((await listed()).year).toBe(1999);

    await commands.updateMultipleTracksMetadata([trackId], { year: 2001 });
    expect(await commands.getTrackTags(trackId)).toMatchObject({
      year: 2001,
      releaseDate: '2001-05-03',
      lyricist: '作詞者'
    });
    const [latest] = await commands.getTagWriteHistory();
    expect(latest.fields).toEqual(['year']);
    await commands.undoTagWrite(latest.id);
    expect(await commands.getTrackTags(trackId)).toMatchObject({
      year: 1999,
      releaseDate: '1999-05-03'
    });

    await expect(
      commands.updateTrackMetadata(trackId, { title: '曲', originalDate: '1999-13' })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('アルバムアーティストのないコンピレーションは「Various Artists」のアルバムにまとめる', async () => {
    const tracks = await commands.getAllTracks();
    // 曲のアーティストが違う2曲を、同じアルバムのコンピレーションにする
    const picked = [
      tracks.find((t) => t.artist === 'Aoi Sora' && t.albumArtist === null)!,
      tracks.find((t) => t.artist === 'Kenji Mori' && t.albumArtist === null)!
    ];
    const ids = picked.map((t) => t.id);
    await commands.updateMultipleTracksMetadata(ids, { album: 'Mixed Tape', compilation: true });

    const albums = await commands.getAlbums();
    const mixed = albums.filter((album) => album.name === 'Mixed Tape');
    expect(mixed).toMatchObject([{ artist: 'Various Artists', trackCount: 2 }]);
    expect(
      (await commands.getAlbumTracks('Mixed Tape', 'Various Artists')).map((t) => t.id)
    ).toEqual(expect.arrayContaining(ids));
    expect((await commands.getAllTracks()).find((t) => t.id === ids[0])?.compilation).toBe(true);
    // 印を外すと、曲のアーティストごとのアルバムに戻る
    await commands.updateMultipleTracksMetadata(ids, { compilation: false });
    const split = (await commands.getAlbums()).filter((album) => album.name === 'Mixed Tape');
    expect(split.map((album) => album.artist).sort()).toEqual(['Aoi Sora', 'Kenji Mori']);
  });

  it('範囲の外の値・長すぎる値はエラーにする（文字数で数える）', async () => {
    await expect(commands.updateTrackMetadata(trackId, { bpm: 1000 })).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.updateTrackMetadata(trackId, { discTotal: 0 })).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(
      commands.updateTrackMetadata(trackId, { title: 'あ'.repeat(255) })
    ).resolves.toBeNull();
    await expect(
      commands.updateTrackMetadata(trackId, { title: 'あ'.repeat(256) })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('ファイルが見つからない曲は、タグを読めない', async () => {
    const missing = (await commands.getAllTracks()).find((track) => track.isMissing)!;

    await expect(commands.getTrackTags(missing.id)).rejects.toMatchObject({ code: 'METADATA' });
  });
});

describe('プレイリスト', () => {
  it('追加・並び替え・削除でpositionを連番に保つ', async () => {
    const playlist = await commands.createPlaylist('テスト');
    const added = await commands.addTracksToPlaylist(playlist.id, [
      mockTrackId(1),
      mockTrackId(2),
      mockTrackId(3)
    ]);
    expect(added).toBe(3);
    // すでに入っている曲は飛ばし、追加した数だけを返す
    expect(await commands.addTracksToPlaylist(playlist.id, [mockTrackId(2), mockTrackId(3)])).toBe(
      0
    );
    await commands.reorderPlaylistTracks(playlist.id, [
      mockTrackId(3),
      mockTrackId(1),
      mockTrackId(2)
    ]);
    expect(await commands.removeTracksFromPlaylist(playlist.id, [mockTrackId(1)])).toBe(1);

    const saved = (await commands.getPlaylists()).find((p) => p.id === playlist.id);
    expect(saved?.tracks.map(({ trackId, position }) => [trackId, position])).toEqual([
      [mockTrackId(3), 0],
      [mockTrackId(2), 1]
    ]);
  });

  it('プレイリストの曲を、プレイリストの中の並び順で返す', async () => {
    const tracks = await commands.getPlaylistTracks(mockPlaylistId(1));
    expect(tracks.map((track) => track.id)).toEqual([7, 8, 1, 10, 12].map(mockTrackId));
    expect(tracks[0].title).toBe('夜明けのシグナル');

    await commands.reorderPlaylistTracks(mockPlaylistId(1), [12, 7, 8, 1, 10].map(mockTrackId));
    const reordered = await commands.getPlaylistTracks(mockPlaylistId(1));
    expect(reordered.map((track) => track.id)).toEqual([12, 7, 8, 1, 10].map(mockTrackId));

    // 見つからないプレイリストは空配列（不正なIDはVALIDATION）
    expect(await commands.getPlaylistTracks(mockPlaylistId(999))).toEqual([]);
    await expect(commands.getPlaylistTracks('invalid')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('トラックを削除するとプレイリストからも取り除かれる', async () => {
    await commands.deleteTracksCommand([mockTrackId(7)]);

    const drive = (await commands.getPlaylists()).find((p) => p.id === mockPlaylistId(1));
    expect(drive?.tracks.some((entry) => entry.trackId === mockTrackId(7))).toBe(false);
  });

  it('使用できない文字を含む名前はVALIDATIONエラーになる', async () => {
    await expect(commands.createPlaylist('a/b')).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('プレイリストの名前は、前後の空白を除いて作る（改名と同じ）', async () => {
    const created = await commands.createPlaylist('  通勤 ');
    expect(created.name).toBe('通勤');
  });

  it('オートプレイリストは、プレイリストとは別の一覧で、条件に合う曲を返す', async () => {
    const smart = (await commands.getSmartPlaylists()).find(
      (p) => p.id === mockSmartPlaylistId(1)
    )!;
    expect(smart.rules.rules).toHaveLength(1);
    // プレイリストの一覧には出ない（別の枠組み。ADR-127）
    expect((await commands.getPlaylists()).some((p) => p.id === smart.id)).toBe(false);

    const tracks = await commands.getSmartPlaylistTracks(smart.id);
    expect(tracks.length).toBeGreaterThan(0);
    expect(tracks.every((track) => track.rating >= 8)).toBe(true);
    // 評価の高い順
    expect(tracks.map((track) => track.rating)).toEqual(
      tracks.map((track) => track.rating).sort((a, b) => b - a)
    );

    // 評価を変えると、次に開いた時の曲が変わる
    await commands.setRating([tracks[0].id], 1);
    const after = await commands.getSmartPlaylistTracks(smart.id);
    expect(after.map((track) => track.id)).not.toContain(tracks[0].id);

    // プレイリストの曲を変えるコマンドには、オートプレイリストを渡せない（見つからない）
    await expect(commands.addTracksToPlaylist(smart.id, [mockTrackId(4)])).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('オートプレイリストを作り、名前と条件・説明・並び順を変え、削除できる', async () => {
    const rules: SmartRules = {
      matchMode: 'all',
      rules: [{ kind: 'text', field: 'genre', op: 'is', value: 'jazz' }],
      order: { field: 'title', descending: false },
      limit: null
    };
    expect(await commands.countSmartPlaylistTracks(rules)).toBe(3);

    const created = await commands.createSmartPlaylist(' ジャズ ', rules);
    expect(created).toMatchObject({ name: 'ジャズ', rules, description: null });
    const jazz = await commands.getSmartPlaylistTracks(created.id);
    expect(jazz.map((track) => track.genre)).toEqual(['Jazz', 'Jazz', 'Jazz']);

    await commands.updateSmartPlaylist(created.id, ' ジャズ2曲 ', { ...rules, limit: 2 });
    expect(await commands.getSmartPlaylistTracks(created.id)).toHaveLength(2);
    expect(await commands.countSmartPlaylistTracks({ ...rules, limit: 2 })).toBe(2);
    await commands.updateSmartPlaylistInfo(created.id, 'ジャズ（2曲）', ' メモ ');
    expect((await commands.getSmartPlaylists()).find((p) => p.id === created.id)).toMatchObject({
      name: 'ジャズ（2曲）',
      description: 'メモ',
      rules: { ...rules, limit: 2 }
    });

    // 手動の並び順（作ったものは、いちばん後ろ）
    const ids = (await commands.getSmartPlaylists()).map((p) => p.id);
    expect(ids.at(-1)).toBe(created.id);
    await commands.reorderSmartPlaylists([...ids].reverse());
    expect((await commands.getSmartPlaylists()).map((p) => p.id)).toEqual([...ids].reverse());

    // 誤りのある条件・通常のプレイリスト・ないものには設定できない
    await expect(
      commands.createSmartPlaylist('誤り', { ...rules, limit: 0 })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
    for (const id of [mockPlaylistId(1), mockSmartPlaylistId(99)]) {
      await expect(commands.updateSmartPlaylist(id, 'x', rules)).rejects.toMatchObject({
        code: 'NOT_FOUND'
      });
    }

    await commands.deleteSmartPlaylist(created.id);
    expect((await commands.getSmartPlaylists()).some((p) => p.id === created.id)).toBe(false);
    await expect(commands.deleteSmartPlaylist(created.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('オートプレイリストの今の曲で、通常のプレイリストを作る（その後の変更には追随しない）', async () => {
    const smartId = mockSmartPlaylistId(1);
    const tracks = await commands.getSmartPlaylistTracks(smartId);

    const saved = await commands.saveSmartPlaylistAsPlaylist(smartId, ' 高評価（保存） ');
    expect(saved.name).toBe('高評価（保存）');
    expect(saved.tracks.map((entry) => entry.trackId)).toEqual(tracks.map((track) => track.id));

    await commands.setRating([tracks[0].id], 1);
    const stored = (await commands.getPlaylists()).find((p) => p.id === saved.id)!;
    expect(stored.tracks.map((entry) => entry.trackId)).toContain(tracks[0].id);

    // M3U8へは、今の条件に合う曲を書き出す（CUEシートの曲は書かない）
    const now = await commands.getSmartPlaylistTracks(smartId);
    expect(await commands.exportSmartPlaylistM3u(smartId, false)).toEqual({
      fileName: '高評価の曲.m3u8',
      trackCount: now.filter((track) => track.cue === null).length
    });
  });

  it('プレイリスト・ほかのオートプレイリストを条件にでき、自分自身・互いを条件にする条件は断る', async () => {
    const all = (rules: SmartRules['rules']): SmartRules => ({
      matchMode: 'all',
      rules,
      order: { field: 'title', descending: false },
      limit: null
    });
    const manual = await commands.createPlaylistWithTracks('車では聴かない', [
      mockTrackId(1),
      mockTrackId(2)
    ]);
    const library = await commands.getAllTracks();
    const excluded = await commands.createSmartPlaylist(
      '車用',
      all([{ kind: 'playlist', op: 'isNot', playlistId: manual.id }])
    );
    const tracks = await commands.getSmartPlaylistTracks(excluded.id);
    expect(tracks).toHaveLength(library.length - 2);
    expect(tracks.map((track) => track.id)).not.toContain(mockTrackId(1));

    // オートプレイリストを条件にしたオートプレイリスト
    const nested = await commands.createSmartPlaylist(
      '車用の中',
      all([{ kind: 'smartPlaylist', op: 'is', playlistId: excluded.id }])
    );
    expect(await commands.getSmartPlaylistTracks(nested.id)).toHaveLength(library.length - 2);

    const rejected = { code: 'VALIDATION' };
    for (const rules of [
      // 自分自身・互い
      all([{ kind: 'smartPlaylist', op: 'is', playlistId: excluded.id }]),
      all([{ kind: 'smartPlaylist', op: 'is', playlistId: nested.id }]),
      // 種類を取り違えたID
      all([{ kind: 'playlist', op: 'is', playlistId: nested.id }]),
      all([{ kind: 'smartPlaylist', op: 'is', playlistId: manual.id }])
    ]) {
      await expect(commands.updateSmartPlaylist(excluded.id, '車用', rules)).rejects.toMatchObject(
        rejected
      );
    }
    // まとまりの中の条件でも、同じように断る（ADR-181）
    const group = (...rules: SmartRules['rules']): SmartRules =>
      all([
        { kind: 'favorite', value: true },
        { kind: 'group', matchMode: 'any', rules }
      ]);
    for (const rules of [
      group({ kind: 'smartPlaylist', op: 'is', playlistId: excluded.id }),
      group({ kind: 'smartPlaylist', op: 'is', playlistId: nested.id }),
      group({ kind: 'playlist', op: 'is', playlistId: mockPlaylistId(99) })
    ]) {
      await expect(commands.updateSmartPlaylist(excluded.id, '車用', rules)).rejects.toMatchObject(
        rejected
      );
    }
    // 条件にした先の、まとまりの中の条件も辿る
    const grouped = await commands.createSmartPlaylist(
      'まとまり',
      group({ kind: 'smartPlaylist', op: 'is', playlistId: excluded.id })
    );
    await expect(
      commands.updateSmartPlaylist(
        excluded.id,
        '車用',
        all([{ kind: 'smartPlaylist', op: 'is', playlistId: grouped.id }])
      )
    ).rejects.toMatchObject(rejected);
    await expect(
      commands.createSmartPlaylist(
        '消したもの',
        all([{ kind: 'playlist', op: 'is', playlistId: mockPlaylistId(99) }])
      )
    ).rejects.toMatchObject(rejected);
  });

  it('引数は複製して受け取る（呼び出し側のオブジェクトを持ち続けない）', async () => {
    // 複製できないオブジェクト（画面の状態のプロキシなど）を渡されても、後で結果として返せる
    const hidden = new Proxy(['years'], {});
    const settings = { ...(await commands.getSettings()), hiddenSidebarItems: hidden };

    await backend.invoke('save_settings', { settings });
    hidden.push('folders');

    expect((await commands.getSettings()).hiddenSidebarItems).toEqual(['years']);
  });

  it('グローバルホットキーは、保存した設定がオンの間だけ登録されている', async () => {
    const off = await commands.getGlobalShortcuts();
    expect(off.map((shortcut) => shortcut.action)).toEqual([
      'toggle',
      'next',
      'previous',
      'volumeUp',
      'volumeDown',
      'toggleMute'
    ]);
    expect(off.every((shortcut) => !shortcut.registered)).toBe(true);
    expect(off[0].keys.at(-1)).toBe('P');
    // 音量とミュートは、既定では割り当てない
    expect(off[3]).toMatchObject({ keys: [], shortcut: null });

    await commands.saveSettings({ ...(await commands.getSettings()), globalShortcuts: true });
    const on = await commands.getGlobalShortcuts();
    // 「次の曲」は、ほかのアプリが使っていて登録できなかったことにしている
    expect(on.map((shortcut) => shortcut.registered)).toEqual([
      true,
      false,
      true,
      false,
      false,
      false
    ]);
  });

  it('グローバルホットキーの割り当てを変えられ、重なる割り当ては断る', async () => {
    const settings = await commands.getSettings();
    await commands.saveSettings({
      ...settings,
      globalShortcutKeys: [
        ...settings.globalShortcutKeys,
        { action: 'volumeUp', shortcut: 'shift+super+ArrowUp' }
      ]
    });
    const list = await commands.getGlobalShortcuts();
    expect(list[3]).toMatchObject({
      keys: ['Shift', 'Command', '↑'],
      shortcut: 'shift+super+ArrowUp'
    });

    const rejected = { code: 'VALIDATION' };
    await expect(
      commands.saveSettings({
        ...settings,
        globalShortcutKeys: [
          { action: 'toggle', shortcut: 'control+alt+KeyP' },
          { action: 'next', shortcut: 'control+alt+KeyP' }
        ]
      })
    ).rejects.toMatchObject(rejected);
    await expect(
      commands.saveSettings({
        ...settings,
        globalShortcutKeys: [{ action: 'toggle', shortcut: 'KeyP' }]
      })
    ).rejects.toMatchObject(rejected);
  });

  it('ミニプレーヤーへの切り替えを受け取る', async () => {
    expect(backend.miniPlayer()).toEqual({ enabled: false, alwaysOnTop: false });

    await commands.setMiniPlayer(true, true);
    expect(backend.miniPlayer()).toEqual({ enabled: true, alwaysOnTop: true });
    await commands.setMiniPlayer(true, false);
    expect(backend.miniPlayer()).toEqual({ enabled: true, alwaysOnTop: false });
    await commands.setMiniPlayer(false, true);
    expect(backend.miniPlayer()).toEqual({ enabled: false, alwaysOnTop: false });
  });

  it('歌詞は、.lrcファイルを優先し、なければ埋め込みの歌詞を返す', async () => {
    const synced = await commands.getTrackLyrics(mockTrackId(1));
    expect(synced?.source).toBe('lrcFile');
    expect(synced?.text).toContain('[00:05.00]');

    const plain = await commands.getTrackLyrics(mockTrackId(2));
    expect(plain?.source).toBe('embedded');
    expect(plain?.text).toContain('紙ひこうき');

    expect(await commands.getTrackLyrics(mockTrackId(3))).toBeNull();

    // 編集画面で入れた歌詞は、埋め込みの歌詞として返る（.lrcファイルのある曲は、ファイルが優先）
    await commands.updateTrackMetadata(mockTrackId(3), {
      title: '雨上がりのメロディ',
      lyrics: '新しい歌詞'
    });
    expect(await commands.getTrackLyrics(mockTrackId(3))).toEqual({
      text: '新しい歌詞',
      source: 'embedded'
    });
    await expect(commands.getTrackLyrics('invalid')).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('複数の曲を、プレイリストからまとめて外す', async () => {
    const id = mockPlaylistId(1);
    // 入っていない曲は飛ばす
    const removed = await commands.removeTracksFromPlaylist(id, [7, 1, 2].map(mockTrackId));
    expect(removed).toBe(2);

    const saved = (await commands.getPlaylists()).find((p) => p.id === id)!;
    expect(saved.tracks.map((entry) => [entry.trackId, entry.position])).toEqual([
      [mockTrackId(8), 0],
      [mockTrackId(10), 1],
      [mockTrackId(12), 2]
    ]);

    await expect(commands.removeTracksFromPlaylist(id, [])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(
      commands.removeTracksFromPlaylist(mockPlaylistId(99), [mockTrackId(1)])
    ).rejects.toMatchObject({ code: 'NOT_FOUND' });
  });

  it('外した曲を、プレイリストの元の位置へ戻す', async () => {
    const id = mockPlaylistId(1);
    const before = (await commands.getPlaylists()).find((p) => p.id === id)!.tracks;
    const removedIds = [12, 7, 1].map(mockTrackId);
    const entries = before.filter((entry) => removedIds.includes(entry.trackId));
    await commands.removeTracksFromPlaylist(id, removedIds);

    expect(await commands.restorePlaylistTracks(id, [...entries].reverse())).toBe(3);
    const after = (await commands.getPlaylists()).find((p) => p.id === id)!.tracks;
    expect(after).toEqual(before);

    // すでに入っている曲は飛ばす
    expect(await commands.restorePlaylistTracks(id, entries)).toBe(0);

    await expect(commands.restorePlaylistTracks(id, [])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(
      commands.restorePlaylistTracks(id, [{ ...entries[0], addedAt: 'yesterday' }])
    ).rejects.toMatchObject({ code: 'VALIDATION' });
    await expect(commands.restorePlaylistTracks(mockPlaylistId(99), entries)).rejects.toMatchObject(
      { code: 'NOT_FOUND' }
    );
  });

  it('渡した曲でプレイリストを作る（同じ曲は最初の1回だけ）', async () => {
    const ids = [3, 1, 3, 2].map(mockTrackId);
    const created = await commands.createPlaylistWithTracks(' キュー ', ids);

    expect(created.name).toBe('キュー');
    expect(created.tracks.map((entry) => entry.trackId)).toEqual([3, 1, 2].map(mockTrackId));
    expect((await commands.getPlaylistTracks(created.id)).map((track) => track.id)).toEqual(
      [3, 1, 2].map(mockTrackId)
    );

    const before = (await commands.getPlaylists()).length;
    await expect(
      commands.createPlaylistWithTracks('だめ', [mockTrackId(1), mockTrackId(999)])
    ).rejects.toMatchObject({ code: 'NOT_FOUND' });
    expect(await commands.getPlaylists()).toHaveLength(before);
  });

  it('プレイリストの説明を変えられる', async () => {
    const id = mockPlaylistId(1);
    const description = async () =>
      (await commands.getPlaylists()).find((p) => p.id === id)!.description;

    await commands.setPlaylistDescription(id, '  休日のドライブ用  ');
    expect(await description()).toBe('休日のドライブ用');
    await commands.setPlaylistDescription(id, '   ');
    expect(await description()).toBeNull();
    await commands.setPlaylistDescription(id, '説明');
    await commands.setPlaylistDescription(id, null);
    expect(await description()).toBeNull();

    await expect(commands.setPlaylistDescription(id, 'あ'.repeat(1001))).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('フォルダを作り、プレイリストを出し入れできる。フォルダを消しても、プレイリストは残る', async () => {
    const folder = await commands.createPlaylistFolder(' 外出 ');
    expect(folder.name).toBe('外出');
    const folderOf = async (id: string) =>
      (await commands.getPlaylists()).find((p) => p.id === id)!.folderId;

    await commands.movePlaylist(mockPlaylistId(1), folder.id);
    await commands.movePlaylist(mockPlaylistId(2), folder.id);
    expect(await folderOf(mockPlaylistId(1))).toBe(folder.id);

    await commands.renamePlaylistFolder(folder.id, 'おでかけ');
    await commands.movePlaylist(mockPlaylistId(2), null);
    expect(await folderOf(mockPlaylistId(2))).toBeNull();
    expect((await commands.getPlaylistFolders()).map((f) => f.name)).toContain('おでかけ');

    await expect(commands.movePlaylist(mockPlaylistId(99), folder.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
    await expect(commands.createPlaylistFolder('  ')).rejects.toMatchObject({
      code: 'VALIDATION'
    });

    const playlistCount = (await commands.getPlaylists()).length;
    await commands.deletePlaylistFolder(folder.id);
    expect((await commands.getPlaylistFolders()).map((f) => f.id)).not.toContain(folder.id);
    expect(await commands.getPlaylists()).toHaveLength(playlistCount);
    expect(await folderOf(mockPlaylistId(1))).toBeNull();
    await expect(commands.deletePlaylistFolder(folder.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('プレイリストとフォルダを、手動で並べ替えられる', async () => {
    const byPosition = async () =>
      (await commands.getPlaylists()).sort((a, b) => a.position - b.position).map((p) => p.id);
    expect(await byPosition()).toEqual([1, 2, 3].map(mockPlaylistId));

    await commands.reorderPlaylists([3, 1, 2].map(mockPlaylistId));
    expect(await byPosition()).toEqual([3, 1, 2].map(mockPlaylistId));

    // 新しいプレイリストと、フォルダへ移したプレイリストは、いちばん後ろになる
    const created = await commands.createPlaylist('新しい');
    const [existing] = await commands.getPlaylistFolders();
    await commands.movePlaylist(mockPlaylistId(3), existing.id);
    expect((await byPosition()).slice(-2)).toEqual([created.id, mockPlaylistId(3)]);

    const second = await commands.createPlaylistFolder('あとから');
    await commands.reorderPlaylistFolders([second.id, existing.id]);
    expect((await commands.getPlaylistFolders()).map((f) => f.id)).toEqual([
      second.id,
      existing.id
    ]);
  });

  it('ランダムな並びのオートプレイリストは、選び直すまで同じ並びになる', async () => {
    const created = await commands.createSmartPlaylist('ランダム', {
      matchMode: 'all',
      rules: [],
      order: { field: 'random', descending: false },
      limit: null
    });
    const order = async () => (await commands.getSmartPlaylistTracks(created.id)).map((t) => t.id);

    const first = await order();
    expect(await order()).toEqual(first);
    await commands.reshuffleSmartPlaylists();
    const reshuffled = await order();
    expect(reshuffled).not.toEqual(first);
    expect([...reshuffled].sort()).toEqual([...first].sort());
  });
});

describe('並び順に使う値（ソート用のタグ）', () => {
  it('曲・アルバム・アーティストが、読みを持つ', async () => {
    const tracks = await commands.getAllTracks();
    const track = tracks.find((t) => t.title === '港の灯り')!;
    expect(track.sortTags).toEqual({
      title: 'みなとのあかり',
      artist: 'ねおんどおり',
      album: 'よあけのしぐなる',
      albumArtist: null
    });

    const albums = await commands.getAlbums();
    expect(albums.find((album) => album.name === '夜明けのシグナル')?.sortName).toBe(
      'よあけのしぐなる'
    );
    expect(albums.find((album) => album.name === 'Blue Horizon')?.sortName).toBeNull();
    const artists = await commands.getArtists();
    expect(artists.find((artist) => artist.name === 'ネオン通り')?.sortName).toBe('ねおんどおり');
    const [group] = await commands.getArtistAlbums('ネオン通り');
    expect(group.sortName).toBe('よあけのしぐなる');
  });

  it('1曲の編集で読みを置き換え、ファイルのタグとして読める', async () => {
    const track = (await commands.getAllTracks()).find((t) => t.title === '港の灯り')!;
    const tags = await commands.getTrackTags(track.id);
    expect(tags).toMatchObject({ titleSort: 'みなとのあかり', artistSort: 'ねおんどおり' });
    expect(tags.albumArtistSort).toBeUndefined();

    await commands.updateTrackMetadata(track.id, {
      ...tags,
      artistSort: 'ネオンドオリ',
      albumSort: null,
      albumArtistSort: 'ねおん'
    });

    const updated = (await commands.getAllTracks()).find((t) => t.id === track.id)!;
    expect(updated.sortTags).toEqual({
      title: 'みなとのあかり',
      artist: 'ネオンドオリ',
      album: null,
      albumArtist: 'ねおん'
    });
    expect(await commands.getTrackTags(track.id)).toMatchObject({
      artistSort: 'ネオンドオリ',
      albumArtistSort: 'ねおん'
    });
  });

  it('一括編集は、入力した読みだけを変える', async () => {
    const tracks = (await commands.getAllTracks()).filter((t) => t.artist === 'ネオン通り');
    const ids = tracks.map((t) => t.id);

    await commands.updateMultipleTracksMetadata(ids, { artistSort: 'ネオンどおり' });

    const updated = (await commands.getAllTracks()).filter((t) => ids.includes(t.id));
    expect(updated.every((t) => t.sortTags.artist === 'ネオンどおり')).toBe(true);
    // ほかの読みは変えない
    expect(updated.find((t) => t.title === '港の灯り')?.sortTags.title).toBe('みなとのあかり');
    await expect(
      commands.updateMultipleTracksMetadata(ids, { artistSort: 'あ'.repeat(256) })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });
});

describe('曲ごとのメタデータの変更（タグの一括ツール）', () => {
  it('曲ごとに違う値を書き込み、値のある項目だけを変える', async () => {
    const tracks = (await commands.getAllTracks()).filter((t) => t.album === 'Blue Horizon');
    const [first, second] = tracks;

    const result = await commands.applyMetadataChanges([
      { trackId: first.id, metadata: { title: '新しいタイトル', trackNumber: 11, trackTotal: 12 } },
      { trackId: second.id, metadata: { artist: 'AOI SORA' } }
    ]);

    expect(result).toEqual({
      updatedCount: 2,
      failedCount: 0,
      errors: [],
      organized: null,
      undoId: expect.any(String)
    });
    const updated = await commands.getAllTracks();
    const updatedFirst = updated.find((t) => t.id === first.id)!;
    expect(updatedFirst).toMatchObject({
      title: '新しいタイトル',
      trackNumber: 11,
      artist: first.artist,
      album: first.album
    });
    expect(updatedFirst.updatedAt).not.toBe(first.updatedAt);
    expect(updated.find((t) => t.id === second.id)).toMatchObject({
      title: second.title,
      artist: 'AOI SORA'
    });
    // ライブラリに持たない項目（総数）は、ファイルのタグとして読める
    expect((await commands.getTrackTags(first.id)).trackTotal).toBe(12);
  });

  it('文字列の項目に空の値を渡すと、その項目を空にする', async () => {
    const track = (await commands.getAllTracks()).find((t) => t.genre === 'Jazz')!;

    await commands.applyMetadataChanges([{ trackId: track.id, metadata: { genre: '' } }]);

    const updated = (await commands.getAllTracks()).find((t) => t.id === track.id)!;
    expect(updated.genre).toBeNull();
    expect(updated.title).toBe(track.title);
    expect((await commands.getTrackTags(track.id)).genre).toBeUndefined();
  });

  it('ファイルが見つからない曲は、書き込めなかった曲として返し、残りを続ける', async () => {
    const tracks = await commands.getAllTracks();
    const missing = tracks.find((t) => t.isMissing)!;
    const present = tracks.find((t) => !t.isMissing)!;

    const result = await commands.applyMetadataChanges([
      { trackId: missing.id, metadata: { title: 'x' } },
      { trackId: mockTrackId(9999), metadata: { title: 'y' } },
      { trackId: present.id, metadata: { title: 'z' } }
    ]);

    expect(result).toMatchObject({ updatedCount: 1, failedCount: 2 });
    expect(result.errors[0]).toContain(missing.filePath);
    const after = await commands.getAllTracks();
    expect(after.find((t) => t.id === missing.id)?.title).toBe(missing.title);
    expect(after.find((t) => t.id === present.id)?.title).toBe('z');
  });

  it('不正な入力が1件でもあれば、何も書き込まない', async () => {
    const [track] = await commands.getAllTracks();

    await expect(commands.applyMetadataChanges([])).rejects.toMatchObject({ code: 'VALIDATION' });
    await expect(
      commands.applyMetadataChanges([
        { trackId: track.id, metadata: { title: '書き込まれない' } },
        { trackId: track.id, metadata: { trackNumber: 1000 } }
      ])
    ).rejects.toMatchObject({ code: 'VALIDATION' });

    expect((await commands.getAllTracks())[0].title).toBe(track.title);
  });
});

describe('タグの書き込みの記録と、元に戻す操作（ADR-178）', () => {
  const trackById = async (id: string) =>
    (await commands.getAllTracks()).find((track) => track.id === id)!;
  const presentTracks = async () =>
    (await commands.getAllTracks()).filter((track) => !track.isMissing && track.cue === null);

  it('書き込みを新しい順に返し、元に戻すと前の値になる（値のなかった項目は、空に戻る）', async () => {
    const [first, second] = await presentTracks();
    const tagsBefore = await commands.getTrackTags(first.id);
    expect(await commands.getTagWriteHistory()).toEqual([]);

    await commands.updateTrackMetadata(first.id, { ...tagsBefore, title: '1回目' });
    const { undoId } = await commands.applyMetadataChanges([
      { trackId: first.id, metadata: { title: '2回目', trackTotal: 30 } },
      { trackId: second.id, metadata: { title: '2回目' } }
    ]);

    const history = await commands.getTagWriteHistory();
    expect(history.map(({ kind, trackCount, fields }) => ({ kind, trackCount, fields }))).toEqual([
      { kind: 'tools', trackCount: 2, fields: ['title', 'trackTotal'] },
      { kind: 'single', trackCount: 1, fields: ['title'] }
    ]);
    expect(history[0]).toMatchObject({ id: undoId, firstFileName: first.fileName });

    expect(await commands.undoTagWrite(undoId!)).toEqual({
      restoredCount: 2,
      failures: [],
      organized: null
    });
    expect((await trackById(first.id)).title).toBe('1回目');
    expect((await trackById(second.id)).title).toBe(second.title);
    expect((await commands.getTrackTags(first.id)).trackTotal).toBe(tagsBefore.trackTotal);

    // 戻した記録は消え、戻した操作の記録が残る（それを戻すと、やり直しになる）
    await expect(commands.undoTagWrite(undoId!)).rejects.toMatchObject({ code: 'NOT_FOUND' });
    const [undone, single] = await commands.getTagWriteHistory();
    expect(undone.kind).toBe('undo');
    await commands.undoTagWrite(undone.id);
    expect((await trackById(second.id)).title).toBe('2回目');
    expect(single.kind).toBe('single');
  });

  it('後から変わった項目と、見つからない曲は戻さず、記録に残す', async () => {
    const [changed, removed] = await presentTracks();
    const { undoId } = await commands.updateMultipleTracksMetadata([changed.id, removed.id], {
      album: '新しいアルバム',
      genre: '新しいジャンル'
    });
    await commands.applyMetadataChanges([{ trackId: changed.id, metadata: { genre: '後から' } }]);
    await commands.deleteTracksCommand([removed.id]);

    const result = await commands.undoTagWrite(undoId!);

    expect(result.restoredCount).toBe(1);
    expect(result.failures).toEqual([
      { filePath: changed.filePath, reason: 'changed', fields: ['genre'], detail: null },
      { filePath: removed.filePath, reason: 'notInLibrary', fields: [], detail: null }
    ]);
    expect(await trackById(changed.id)).toMatchObject({ album: changed.album, genre: '後から' });
    const remaining = (await commands.getTagWriteHistory()).find((write) => write.id === undoId)!;
    expect(remaining).toMatchObject({ kind: 'bulk', trackCount: 2 });
  });

  it('直近の10回分だけを残し、値が変わらない書き込みは記録しない', async () => {
    const [track] = await presentTracks();
    for (let i = 0; i < 12; i++) {
      await commands.applyMetadataChanges([{ trackId: track.id, metadata: { title: `T${i}` } }]);
    }
    expect(await commands.getTagWriteHistory()).toHaveLength(10);

    const same = await commands.applyMetadataChanges([
      { trackId: track.id, metadata: { title: 'T11' } }
    ]);
    expect(same).toMatchObject({ updatedCount: 1, undoId: null });
    expect((await commands.getTagWriteHistory())[0].id).not.toBeNull();
  });

  it('編集画面での書き込みは、メインウィンドウへ知らせる（一括ツールでは知らせない）', async () => {
    const [first, second] = await presentTracks();
    const written = () => events.filter((e) => e.event === 'tags-written').map((e) => e.payload);

    await commands.applyMetadataChanges([{ trackId: first.id, metadata: { title: 'A' } }]);
    expect(written()).toEqual([]);

    const { undoId } = await commands.updateMultipleTracksMetadata([first.id, second.id], {
      album: 'B'
    });
    await commands.updateTrackMetadata(first.id, { title: 'C' });
    const [single] = await commands.getTagWriteHistory();
    expect(written()).toEqual([
      { undoId, trackCount: 2 },
      { undoId: single.id, trackCount: 1 }
    ]);
  });
});

describe('アルバムアート', () => {
  /** アルバムの曲（ファイルが見つからない曲を除く） */
  async function albumTracks(album: string) {
    const tracks = await commands.getAllTracks();
    return tracks.filter((track) => track.album === album && !track.isMissing);
  }

  it('埋め込みの画像・フォルダの画像・アートなしを、情報とURLで返す', async () => {
    const [embedded] = await albumTracks('Blue Horizon');
    const [folder] = await albumTracks('Midnight Circuit');
    const [none] = await albumTracks('Quiet Rooms');

    expect(await commands.getAlbumArtInfo(embedded.id)).toMatchObject({
      source: 'embedded',
      fileName: null,
      mimeType: 'image/jpeg'
    });
    expect(await commands.getAlbumArtInfo(folder.id)).toMatchObject({
      source: 'folder',
      fileName: 'cover.jpg'
    });
    expect(await commands.getAlbumArtInfo(none.id)).toBeNull();
    expect(backend.albumArtUrl(embedded.id)).toMatch(/^data:image/);
    expect(backend.albumArtUrl(folder.id)).toMatch(/^data:image/);
    expect(backend.albumArtUrl(none.id)).toBeNull();
    await expect(commands.getAlbumArtInfo(mockTrackId(9999))).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  /** 画像を選んで（預けて）、印を返す */
  async function pickArt(): Promise<string> {
    const picked = await commands.pickAlbumArt();
    return picked!.token;
  }

  it('画像を選んだだけでは書き込まず、保存（印を渡す）で埋め込む', async () => {
    const [track] = await albumTracks('Midnight Circuit');
    const urlBefore = backend.albumArtUrl(track.id);

    const picked = await commands.pickAlbumArt();

    expect(picked).toMatchObject({ mimeType: 'image/png', width: 1200, height: 1200 });
    expect(picked!.dataUrl).toMatch(/^data:image/);
    expect(backend.albumArtUrl(track.id)).toBe(urlBefore);
    // 違う印は、書き込まない
    await expect(commands.setAlbumArt([track.id], 'other-token')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    // 選び直すと、前の印は使えない
    const second = await pickArt();
    await expect(commands.setAlbumArt([track.id], picked!.token)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await commands.setAlbumArt([track.id], second);
    expect(backend.albumArtUrl(track.id)).not.toBe(urlBefore);
  });

  it('画像を埋め込むと、埋め込みの画像が優先され、ファイルのサイズが増える', async () => {
    const tracks = await albumTracks('Midnight Circuit');
    const ids = tracks.map((track) => track.id);
    const urlBefore = backend.albumArtUrl(ids[0]);

    const result = await commands.setAlbumArt(ids, await pickArt());

    expect(result).toEqual({
      updatedCount: ids.length,
      failedCount: 0,
      errors: [],
      organized: null,
      undoId: null
    });
    const info = await commands.getAlbumArtInfo(ids[0]);
    expect(info).toMatchObject({ source: 'embedded', fileName: null, mimeType: 'image/png' });
    expect(backend.albumArtUrl(ids[0])).not.toBe(urlBefore);
    // 同じ画像を選んだ曲は、同じ画像になる
    expect(backend.albumArtUrl(ids[1])).toBe(backend.albumArtUrl(ids[0]));
    const after = await albumTracks('Midnight Circuit');
    expect(after[0].fileSize).toBe(tracks[0].fileSize + info!.size);

    // 選び直すと、別の画像に置き換わる
    const urlFirst = backend.albumArtUrl(ids[0]);
    await commands.setAlbumArt([ids[0]], await pickArt());
    expect(backend.albumArtUrl(ids[0])).not.toBe(urlFirst);
    expect(backend.albumArtUrl(ids[1])).toBe(urlFirst);
  });

  it('埋め込みの画像を取り除くと、フォルダの画像に戻る（なければアートなし）', async () => {
    const [folder] = await albumTracks('Midnight Circuit');
    const [embedded] = await albumTracks('Blue Horizon');
    const folderUrl = backend.albumArtUrl(folder.id);
    await commands.setAlbumArt([folder.id], await pickArt());

    const result = await commands.removeAlbumArt([folder.id, embedded.id]);

    expect(result).toEqual({
      updatedCount: 2,
      failedCount: 0,
      errors: [],
      organized: null,
      undoId: null
    });
    expect(backend.albumArtUrl(folder.id)).toBe(folderUrl);
    expect(await commands.getAlbumArtInfo(embedded.id)).toBeNull();
    expect(backend.albumArtUrl(embedded.id)).toBeNull();
    const [after] = await albumTracks('Midnight Circuit');
    expect(after.fileSize).toBe(folder.fileSize);

    // 埋め込みの画像がない曲は書き換えず、件数にも数えない
    expect(await commands.removeAlbumArt([folder.id, embedded.id])).toEqual({
      updatedCount: 0,
      failedCount: 0,
      errors: [],
      organized: null,
      undoId: null
    });
  });

  it('ファイルが見つからない曲は、書き込めなかった曲として返す', async () => {
    const tracks = await commands.getAllTracks();
    const missing = tracks.find((track) => track.isMissing)!;
    const [present] = await albumTracks('Blue Horizon');

    const result = await commands.setAlbumArt([missing.id, present.id], await pickArt());

    expect(result).toMatchObject({ updatedCount: 1, failedCount: 1 });
    expect(result.errors[0]).toContain(missing.filePath);
  });

  it('選んだことにする画像を切り替えられる', async () => {
    const [track] = await albumTracks('Blue Horizon');
    const url = backend.albumArtUrl(track.id);

    backend.setAlbumArtPickMode('cancel');
    expect(await commands.pickAlbumArt()).toBeNull();
    backend.setAlbumArtPickMode('tooLarge');
    await expect(commands.pickAlbumArt()).rejects.toMatchObject({ code: 'VALIDATION' });

    expect(backend.albumArtUrl(track.id)).toBe(url);
    backend.setAlbumArtPickMode('pick');
    await expect(commands.setAlbumArt([], await pickArt())).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.removeAlbumArt([])).rejects.toMatchObject({ code: 'VALIDATION' });
  });
});

describe('曲の情報の編集画面', () => {
  it('開いた曲を、編集画面のウィンドウが開いた順に受け取る', async () => {
    const tracks = await commands.getAllTracks();
    const ids = [tracks[2].id, tracks[0].id];

    await commands.openTrackEditor(ids, []);

    expect((await commands.getTrackEditorTracks()).map((track) => track.id)).toEqual(ids);
    // 一括編集では、前後の曲へ移らない
    expect(await commands.getTrackEditorPosition()).toBeNull();
    expect(await commands.moveTrackEditor(1)).toBe(false);
    await expect(commands.openTrackEditor([], [])).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('1曲の編集では、開いた一覧の並びの前後の曲へ移れる', async () => {
    const tracks = await commands.getAllTracks();
    const sequence = tracks.slice(0, 3).map((track) => track.id);

    await commands.openTrackEditor([sequence[1]], sequence);
    expect(await commands.getTrackEditorPosition()).toEqual({ index: 1, count: 3 });

    expect(await commands.moveTrackEditor(1)).toBe(true);
    expect((await commands.getTrackEditorTracks()).map((track) => track.id)).toEqual([sequence[2]]);
    // 並びの端では移らない
    expect(await commands.moveTrackEditor(1)).toBe(false);
    expect(await commands.moveTrackEditor(-2)).toBe(true);
    expect(await commands.getTrackEditorPosition()).toEqual({ index: 0, count: 3 });
  });

  it('タグ・アルバムアートを書き換えると、ほかのウィンドウへ知らせる', async () => {
    const [first, second] = (await commands.getAllTracks()).filter((track) => !track.isMissing);
    events.length = 0;

    await commands.updateTrackMetadata(first.id, { title: first.title ?? 'x' });
    await commands.updateMultipleTracksMetadata([first.id, second.id], { genre: 'Jazz' });
    const picked = await commands.pickAlbumArt();
    await commands.setAlbumArt([second.id], picked!.token);

    expect(events.filter((e) => e.event === 'tracks-edited').map((e) => e.payload)).toEqual([
      { trackIds: [first.id], albumArt: false },
      { trackIds: [first.id, second.id], albumArt: false },
      { trackIds: [second.id], albumArt: true }
    ]);
  });
});

describe('M3Uの読み込み・書き出し', () => {
  it('読み込むとプレイリストを作り、対応が付かなかった行を返す', async () => {
    const before = await commands.getPlaylists();

    const [result] = await commands.importM3uPlaylists();

    const playlists = await commands.getPlaylists();
    expect(playlists).toHaveLength(before.length + 1);
    const created = playlists.find((playlist) => playlist.id === result.playlistId)!;
    expect(created.name).toBe(result.playlistName);
    expect(created.tracks).toHaveLength(result.addedCount);
    expect(result.unmatchedCount).toBe(result.unmatched.length);
    expect(result.unmatchedCount).toBeGreaterThan(0);
    expect(result.error).toBeNull();
  });

  it('同じ名前のプレイリストがあれば、番号を付けた名前で作る', async () => {
    const [first] = await commands.importM3uPlaylists();
    const [second] = await commands.importM3uPlaylists();

    expect(second.playlistName).toBe(`${first.playlistName} (2)`);
    expect(second.playlistId).not.toBe(first.playlistId);
  });

  it('選んだことにするファイルを切り替えられる', async () => {
    backend.setM3uImportMode('clean');
    const [clean] = await commands.importM3uPlaylists();
    expect(clean).toMatchObject({ unmatchedCount: 0, duplicateCount: 0, unmatched: [] });

    backend.setM3uImportMode('cancel');
    expect(await commands.importM3uPlaylists()).toEqual([]);
  });

  it('書き出すと、プレイリスト名のファイル名と曲数を返す', async () => {
    const result = await commands.exportPlaylistM3u(mockPlaylistId(1), true);

    expect(result).toEqual({ fileName: 'ドライブ用.m3u8', trackCount: 5 });
    await expect(commands.exportPlaylistM3u(mockPlaylistId(99), false)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('まとめて書き出すと、選んだフォルダとプレイリストの数を返す（オートプレイリストは書かない）', async () => {
    const regular = await commands.getPlaylists();
    backend.setFolderResult('/Users/demo/Playlists/');

    expect(await commands.exportAllPlaylistsM3u(true)).toEqual({
      folder: '/Users/demo/Playlists',
      playlistCount: regular.length
    });

    backend.setFolderResult(null);
    expect(await commands.exportAllPlaylistsM3u(false)).toBeNull();
  });
});

describe('ライブラリのXMLの取り込み', () => {
  it('再生回数を多い方にし、プレイリストを作って、ライブラリの変更を通知する', async () => {
    const before = await commands.getAllTracks();
    const playlistsBefore = await commands.getPlaylists();

    const result = (await commands.importLibraryXml(true))!;

    expect(result.matchedCount).toBeGreaterThan(0);
    expect(result.updatedCount).toBeGreaterThan(0);
    expect(result.unmatchedCount).toBe(result.unmatched.length);
    expect(result.playlistCount).toBe(1);
    const after = await commands.getAllTracks();
    for (const track of after) {
      const previous = before.find((candidate) => candidate.id === track.id)!;
      expect(track.playCount).toBeGreaterThanOrEqual(previous.playCount);
      expect(track.createdAt <= previous.createdAt).toBe(true);
    }
    expect(await commands.getPlaylists()).toHaveLength(playlistsBefore.length + 1);
    expect(events.some((event) => event.event === 'library-changed')).toBe(true);
  });

  it('もう一度取り込んでも値は変わらず、プレイリストを取り込まない指定もできる', async () => {
    await commands.importLibraryXml(false);
    const playlists = await commands.getPlaylists();
    const tracks = await commands.getAllTracks();

    const again = (await commands.importLibraryXml(false))!;

    expect(again.updatedCount).toBe(0);
    expect(again.playlistCount).toBe(0);
    expect(await commands.getAllTracks()).toEqual(tracks);
    expect(await commands.getPlaylists()).toEqual(playlists);
  });
});

describe('インポート', () => {
  beforeEach(referenceImports);

  it('進捗イベントを送信し、同じフォルダの再インポートは重複としてスキップする', async () => {
    const first = await importFolder('/Users/demo/Music/New');
    const second = await importFolder('/Users/demo/Music/New');

    expect(first).toMatchObject({
      kind: 'imported',
      result: { importedCount: 6, skippedCount: 0 }
    });
    expect(second).toMatchObject({
      kind: 'imported',
      result: { importedCount: 0, skippedCount: 6 }
    });
    expect(events[0]).toEqual({
      event: 'import-progress',
      payload: { phase: 'reading', current: 1, total: 6, currentFile: 'Mock Track 01.mp3' }
    });
  });

  it('フォルダを選ばずに閉じたら、nullを返して何もしない', async () => {
    const tracks = await commands.getAllTracks();
    const folders = await commands.getLibraryFolders();
    backend.setFolderResult(null);

    expect(await commands.importFolder('Skip')).toBeNull();
    expect(await commands.getAllTracks()).toEqual(tracks);
    expect(await commands.getLibraryFolders()).toEqual(folders);
    expect(events).toEqual([]);
  });

  it('ファイルを選ぶインポートは、曲だけを登録する（フォルダは記録しない）', async () => {
    const folders = (await commands.getLibraryFolders()).folders.length;

    // 音楽フォルダを設定していなければ、今の場所のまま登録する
    const result = await commands.importFiles('Skip');
    expect(result).toMatchObject({
      kind: 'imported',
      result: { importedCount: 2, skippedCount: 0 }
    });
    const picked = (await commands.getAllTracks()).filter((track) =>
      track.filePath.startsWith('/Users/mock/Downloads/')
    );
    expect(picked.map((track) => track.fileName).sort()).toEqual([
      'Picked Song A.flac',
      'Picked Song B.mp3'
    ]);
    expect(picked.map((track) => track.format).sort()).toEqual(['FLAC', 'MP3']);
    expect((await commands.getLibraryFolders()).folders).toHaveLength(folders);
    expect(events.map((e) => e.event)).toContain('library-changed');

    // 同じファイルは、重複としてスキップする
    expect(await commands.importFiles('Skip')).toMatchObject({
      result: { importedCount: 0, skippedCount: 2 }
    });
    // 選ばずに閉じた場合は、何もしない
    backend.setFileImportMode('cancel');
    expect(await commands.importFiles('Skip')).toBeNull();
  });

  it('ドロップされたものは、音楽ファイルだけをインポートする', async () => {
    const result = await commands.importDroppedFiles(['Dropped.FLAC', 'cover.jpg', 'notes.txt']);
    expect(result).toMatchObject({
      kind: 'imported',
      result: { importedCount: 1, skippedCount: 0 }
    });
    const tracks = await commands.getAllTracks();
    expect(tracks.some((track) => track.filePath === '/Users/mock/Desktop/Dropped.FLAC')).toBe(
      true
    );

    // 音楽ファイルが1つもなければエラー
    await expect(commands.importDroppedFiles(['cover.jpg'])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.importDroppedFiles([])).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('開かれたファイルは、インポートしてから知らせ、1回だけ渡す', async () => {
    expect(await commands.takeOpenedFiles()).toEqual({ tracks: [], errors: [] });

    backend.openFiles(['Opened B.mp3', 'readme.txt', 'Opened A.flac']);
    await vi.waitFor(() => expect(events.map((e) => e.event)).toContain('tracks-opened'));

    const opened = await commands.takeOpenedFiles();
    // 開かれた順
    expect(opened.tracks.map((track) => track.fileName)).toEqual(['Opened B.mp3', 'Opened A.flac']);
    expect(opened.errors).toHaveLength(1);
    expect(opened.errors[0]).toContain('readme.txt');
    // ライブラリに入っている
    const ids = (await commands.getAllTracks()).map((track) => track.id);
    expect(ids).toEqual(expect.arrayContaining(opened.tracks.map((track) => track.id)));
    // 受け取った分は、残らない
    expect(await commands.takeOpenedFiles()).toEqual({ tracks: [], errors: [] });
  });
});

describe('音楽フォルダへのコピー', () => {
  /** 取り込んだ結果（取り込んでいなければ、テストを失敗させる） */
  function imported(outcome: Awaited<ReturnType<typeof commands.importDroppedFiles>> | null) {
    if (outcome?.kind !== 'imported') throw new Error(`取り込んでいない: ${outcome?.kind}`);
    return outcome.result;
  }
  const trackPaths = async (prefix: string) =>
    (await commands.getAllTracks())
      .map((track) => track.filePath)
      .filter((path) => path.startsWith(prefix))
      .sort();

  beforeEach(async () => {
    backend.markMusicFolder('/Users/demo/Music');
  });

  it('ファイルは、音楽フォルダへ書式どおりにコピーし、同じファイルをもう一度取り込むとスキップする', async () => {
    const result = imported(await commands.importFiles('Skip'));

    expect(result).toMatchObject({ importedCount: 2, copiedCount: 2, notCopied: [] });
    expect(await trackPaths('/Users/demo/Music/Mock Importer/')).toEqual([
      '/Users/demo/Music/Mock Importer/Downloads/1-01 Picked Song A.flac',
      '/Users/demo/Music/Mock Importer/Downloads/1-02 Picked Song B.mp3'
    ]);
    // 元の場所では登録しない
    expect(await trackPaths('/Users/mock/Downloads/')).toEqual([]);
    expect(events.map((e) => e.payload)).toContainEqual(
      expect.objectContaining({ phase: 'copying', current: 2, total: 2 })
    );

    const again = imported(await commands.importFiles('Skip'));
    expect(again).toMatchObject({ importedCount: 0, skippedCount: 2, copiedCount: 0 });
  });

  it('設定がオフなら、今の場所のまま登録する', async () => {
    const settings = await commands.getSettings();
    await commands.saveSettings({ ...settings, copyToMusicFolder: false });

    const result = imported(await commands.importDroppedFiles(['Dropped.flac']));

    expect(result.copiedCount).toBe(0);
    expect(await trackPaths('/Users/mock/Desktop/')).toEqual(['/Users/mock/Desktop/Dropped.flac']);
  });

  it('コピー先に別の曲があれば、上書きせず、取り込まずに知らせる', async () => {
    const settings = await commands.getSettings();
    await commands.saveSettings({ ...settings, musicFolderTemplate: '%title%' });
    await commands.importFiles('Skip');

    // 別の場所の、同じ名前の曲
    const result = imported(await commands.importDroppedFiles(['Picked Song A.flac']));

    expect(result.importedCount).toBe(0);
    expect(result.notCopied).toEqual([
      {
        source: '/Users/mock/Desktop/Picked Song A.flac',
        target: 'Picked Song A.flac',
        reason: 'targetExists'
      }
    ]);
    expect(await trackPaths('/Users/mock/Desktop/')).toEqual([]);
  });

  it('ライブラリフォルダの外のフォルダは、取り込み方を選ぶまで預かる', async () => {
    const outcome = await importFolder('/Volumes/Backup/Album');
    expect(outcome).toEqual({
      kind: 'chooseFolderMode',
      pending: {
        folders: ['/Volumes/Backup/Album'],
        trackCount: 6,
        totalBytes: expect.any(Number),
        copyCount: 6,
        copyBytes: expect.any(Number),
        musicFolder: '/Users/demo/Music',
        musicFolderExists: true,
        freeBytes: expect.any(Number),
        referenceBlockedBy: null
      }
    });
    // まだ取り込んでいない
    expect(await trackPaths('/Users/demo/Music/Mock Importer/Album/')).toEqual([]);

    const result = imported(await commands.importPendingFolders('copy', 'Skip'));
    expect(result.copiedCount).toBe(6);
    expect(await trackPaths('/Users/demo/Music/Mock Importer/Album/')).toHaveLength(6);
    // コピーした時は、元のフォルダをライブラリフォルダとして記録しない
    const folders = (await commands.getLibraryFolders()).folders.map((folder) => folder.path);
    expect(folders).not.toContain('/Volumes/Backup/Album');
    // 預かったものは、なくなる
    await expect(commands.importPendingFolders('copy', 'Skip')).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('転送先デバイスのフォルダは、参照では取り込めず、コピーなら取り込める', async () => {
    // モックのデバイス「SDカード」のフォルダの中
    const outcome = await importFolder('/Volumes/SDCARD/Music');
    expect(outcome).toMatchObject({
      kind: 'chooseFolderMode',
      pending: { referenceBlockedBy: 'SDカード' }
    });

    await expect(commands.importPendingFolders('reference', 'Skip')).rejects.toMatchObject({
      code: 'VALIDATION',
      message: expect.stringContaining('SDカード')
    });
    expect(await trackPaths('/Volumes/SDCARD/')).toEqual([]);

    await importFolder('/Volumes/SDCARD/Music');
    const result = imported(await commands.importPendingFolders('copy', 'Skip'));
    expect(result.copiedCount).toBe(6);
    // デバイスの上の曲は、ライブラリの曲にならず、フォルダも記録しない
    expect(await trackPaths('/Volumes/SDCARD/')).toEqual([]);
    const folders = (await commands.getLibraryFolders()).folders.map((folder) => folder.path);
    expect(folders).not.toContain('/Volumes/SDCARD/Music');
  });

  it('コピーしない設定では、転送先デバイスと重なるフォルダを取り込まない', async () => {
    const settings = await commands.getSettings();
    await commands.saveSettings({ ...settings, copyToMusicFolder: false });

    // デバイスのフォルダの中と、デバイスを含むフォルダ
    for (const folder of ['/Volumes/SDCARD/Music', '/Volumes']) {
      await expect(importFolder(folder)).rejects.toMatchObject({ code: 'VALIDATION' });
    }
    expect(await trackPaths('/Volumes/SDCARD/')).toEqual([]);
    const folders = (await commands.getLibraryFolders()).folders.map((folder) => folder.path);
    expect(folders).not.toContain('/Volumes/SDCARD/Music');
  });

  it('ドロップしたフォルダも預かり、やめたら手放す', async () => {
    expect(await commands.importDroppedFiles(['Album', 'Single.mp3'])).toMatchObject({
      kind: 'chooseFolderMode',
      pending: { folders: ['/Users/mock/Desktop/Album'], trackCount: 7 }
    });

    await commands.cancelPendingImport();

    await expect(commands.importPendingFolders('reference', 'Skip')).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('空き容量が足りなければ何も取り込まず、預かったフォルダは参照して取り込める', async () => {
    backend.setMusicFolderFreeBytes(1024);
    await importFolder('/Volumes/Backup/Album');

    const outcome = await commands.importPendingFolders('copy', 'Skip');

    expect(outcome).toMatchObject({ kind: 'notEnoughSpace', freeBytes: 1024 });
    expect(await trackPaths('/Volumes/Backup/Album/')).toEqual([]);
    const result = imported(await commands.importPendingFolders('reference', 'Skip'));
    expect(result.importedCount).toBe(6);
    expect(await trackPaths('/Volumes/Backup/Album/')).toHaveLength(6);
  });

  it('音楽フォルダが見つからなければ、何も取り込まない', async () => {
    // 外れたドライブのライブラリフォルダ（モックの`/Volumes/External/Music`）を音楽フォルダにした状態
    backend.markMusicFolder('/Volumes/External/Music');

    expect(await commands.importFiles('Skip')).toEqual({
      kind: 'musicFolderMissing',
      path: '/Volumes/External/Music'
    });
    expect(await trackPaths('/Users/mock/Downloads/')).toEqual([]);
  });

  it('開かれたファイルは、コピー先の曲を渡す', async () => {
    backend.openFiles(['Opened.mp3']);
    await vi.waitFor(() => expect(events.map((e) => e.event)).toContain('tracks-opened'));

    const opened = await commands.takeOpenedFiles();
    expect(opened.tracks.map((track) => track.filePath)).toEqual([
      '/Users/demo/Music/Mock Importer/Desktop/1-01 Opened.mp3'
    ]);
  });
});

describe('見つからない曲', () => {
  it('ライブラリに残し、一覧・アルバムの曲数にも含める', async () => {
    const tracks = await commands.getAllTracks();
    const missing = tracks.filter((track) => track.isMissing);

    expect(missing.map((track) => track.title)).toEqual(['Lost Tape']);
    expect((await commands.getLibraryFolders()).missingTrackCount).toBe(1);
    const sketches = (await commands.getAlbums()).find(
      (album) => album.name === 'Sketches' && album.artist === 'Kenji Mori'
    );
    expect(sketches?.trackCount).toBe(3);
  });

  it('まとめて外すと、外した数を返してライブラリの変更を通知する', async () => {
    const before = (await commands.getAllTracks()).length;

    expect(await commands.removeMissingTracks()).toBe(1);

    const tracks = await commands.getAllTracks();
    expect(tracks).toHaveLength(before - 1);
    expect(tracks.some((track) => track.isMissing)).toBe(false);
    expect((await commands.getLibraryFolders()).missingTrackCount).toBe(0);
    expect(events).toContainEqual({ event: 'library-changed', payload: null });
    // 外す曲がなければ、何もしない
    events.length = 0;
    expect(await commands.removeMissingTracks()).toBe(0);
    expect(events).toEqual([]);
  });

  it('ファイルの場所を指定して、同じ曲のまま結び付け直す', async () => {
    const [missing] = (await commands.getAllTracks()).filter((track) => track.isMissing);
    backend.setFolderResult(null);
    expect(await commands.locateTrackFile(missing.id)).toBeNull();

    backend.setFolderResult('/Volumes/NAS/Music/');
    const relinked = await commands.locateTrackFile(missing.id);
    expect(relinked).toMatchObject({
      id: missing.id,
      filePath: `/Volumes/NAS/Music/${missing.fileName}`,
      isMissing: false
    });
    expect(events).toContainEqual({ event: 'library-changed', payload: null });
    // 見つかっている曲には指定できない
    await expect(commands.locateTrackFile(missing.id)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('フォルダから探して、見つからない曲をまとめて結び付け直す', async () => {
    backend.setFolderResult('/Volumes/NAS/Music');
    expect(await commands.findMissingTracksInFolder()).toEqual({
      relinkedCount: 1,
      remainingCount: 0
    });
    expect((await commands.getLibraryFolders()).missingTrackCount).toBe(0);
    expect(await commands.findMissingTracksInFolder()).toEqual({
      relinkedCount: 0,
      remainingCount: 0
    });
  });
});

describe('インポートの中止', () => {
  /** 取り込みの`steps`回目の待ちで、中止を頼むバックエンドに差し替える */
  function cancelAfter(steps: number) {
    let count = 0;
    backend = createMockBackend({
      emit: (event, payload) => events.push({ event: MOCK_EVENT_NAMES[event], payload }),
      sleep: async () => {
        count += 1;
        if (count === steps) await commands.cancelImport();
      }
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));
  }

  const tracksIn = async (prefix: string) =>
    (await commands.getAllTracks()).filter((track) => track.filePath.startsWith(prefix));

  it('参照の取り込みを中止すると、読んだ曲だけを残し、フォルダを記録しない', async () => {
    cancelAfter(2);
    await referenceImports();

    const outcome = await importFolder('/Volumes/Backup/Album');

    expect(outcome).toMatchObject({
      kind: 'imported',
      result: { importedCount: 2, cancelled: true }
    });
    expect(await tracksIn('/Volumes/Backup/Album/')).toHaveLength(2);
    const folders = (await commands.getLibraryFolders()).folders.map((folder) => folder.path);
    expect(folders).not.toContain('/Volumes/Backup/Album');

    // 中止の後の取り込みは、止まらずに、続きから取り込む
    const again = await importFolder('/Volumes/Backup/Album');
    expect(again).toMatchObject({
      kind: 'imported',
      result: { importedCount: 4, skippedCount: 2, cancelled: false }
    });
  });

  it('コピーの取り込みを中止すると、コピーした曲だけを残す', async () => {
    // ファイルを選ぶ取り込み（2曲）: 読む待ち2回の後の、コピーの1曲目の待ちで中止する
    cancelAfter(3);
    backend.markMusicFolder('/Users/demo/Music');

    const outcome = await commands.importFiles('Skip');

    expect(outcome).toMatchObject({
      kind: 'imported',
      result: { importedCount: 1, copiedCount: 1, cancelled: true }
    });
    expect(await tracksIn('/Users/demo/Music/Mock Importer/')).toHaveLength(1);
  });

  it('実行中でなければ、中止を頼んでも何も起きず、次の取り込みも止めない', async () => {
    await referenceImports();
    await commands.cancelImport();

    const outcome = await importFolder('/Volumes/Backup/Album');

    expect(outcome).toMatchObject({
      kind: 'imported',
      result: { importedCount: 6, cancelled: false }
    });
  });
});

describe('再スキャンの中止', () => {
  it('中止すると、結果に出し、スキャンの日時を記録しない。次の再スキャンは止めない', async () => {
    let count = 0;
    backend = createMockBackend({
      emit: (event, payload) => events.push({ event: MOCK_EVENT_NAMES[event], payload }),
      sleep: async () => {
        count += 1;
        if (count === 1) await commands.cancelLibraryRescan();
      }
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));
    const folder = (await commands.getLibraryFolders()).folders.find(
      (f) => f.path === '/Users/demo/Music'
    );
    if (!folder) throw new Error('fixture folder not found');

    const stopped = await commands.rescanLibraryFolder(folder.id);

    expect(stopped.cancelled).toBe(true);
    const after = (await commands.getLibraryFolders()).folders.find((f) => f.id === folder.id);
    expect(after?.lastScannedAt).toBe(folder.lastScannedAt);

    const again = await commands.rescanLibraryFolder(folder.id);
    expect(again.cancelled).toBe(false);
  });

  it('実行中でなければ、中止を頼んでも、次の再スキャンを止めない', async () => {
    await commands.cancelLibraryRescan();
    const folder = (await commands.getLibraryFolders()).folders.find(
      (f) => f.path === '/Users/demo/Music'
    );
    if (!folder) throw new Error('fixture folder not found');

    expect((await commands.rescanLibraryFolder(folder.id)).cancelled).toBe(false);
  });
});

describe('ライブラリから削除した曲', () => {
  beforeEach(referenceImports);

  /** フォルダを取り込み、中の曲（その場所の曲）を返す */
  async function importAlbum() {
    await importFolder('/Volumes/Backup/Album');
    const tracks = (await commands.getAllTracks()).filter((track) =>
      track.filePath.startsWith('/Volumes/Backup/Album/')
    );
    expect(tracks).toHaveLength(6);
    return tracks;
  }

  it('「ライブラリから削除」した曲を記録し、フォルダの取り込みでは読み込み直さない', async () => {
    const [first, second] = await importAlbum();
    await commands.deleteTracksCommand([first.id, second.id]);

    const removed = await commands.getRemovedTracks();
    expect(removed.map((track) => track.filePath).sort()).toEqual(
      [first.filePath, second.filePath].sort()
    );
    expect(removed[0]).toMatchObject({ title: expect.any(String), removedAt: expect.any(String) });

    const outcome = await importFolder('/Volumes/Backup/Album');
    expect(outcome).toMatchObject({
      kind: 'imported',
      result: { importedCount: 0, skippedCount: 4, removedSkippedCount: 2 }
    });
    const left = (await commands.getAllTracks()).filter((track) =>
      track.filePath.startsWith('/Volumes/Backup/Album/')
    );
    expect(left).toHaveLength(4);
  });

  it('「戻す」と、新しい曲として登録し、記録を外して、ライブラリの変更を通知する', async () => {
    const [first] = await importAlbum();
    await commands.deleteTracksCommand([first.id]);
    const [removed] = await commands.getRemovedTracks();
    events = [];

    const result = await commands.restoreRemovedTracks([removed.id]);

    expect(result).toEqual({ restoredCount: 1, missingCount: 0, errorCount: 0, errors: [] });
    expect(await commands.getRemovedTracks()).toEqual([]);
    const restored = (await commands.getAllTracks()).find(
      (track) => track.filePath === first.filePath
    );
    expect(restored).toMatchObject({ title: first.title, playCount: 0 });
    expect(restored?.id).not.toBe(first.id);
    expect(events.map((e) => e.event)).toContain('library-changed');
    // 記録のないIDは、何もしない
    expect((await commands.restoreRemovedTracks([removed.id])).restoredCount).toBe(0);
    await expect(commands.restoreRemovedTracks([])).rejects.toMatchObject({ code: 'VALIDATION' });
    await expect(commands.restoreRemovedTracks(['x'])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('ファイルを選んで取り込んだ曲は、削除した曲でも取り込み、記録を外す', async () => {
    expect(await commands.importFiles('Skip')).toMatchObject({
      kind: 'imported',
      result: { importedCount: 2 }
    });
    const tracks = (await commands.getAllTracks()).filter((track) =>
      track.filePath.startsWith('/Users/mock/Downloads/')
    );
    await commands.deleteTracksCommand(tracks.map((track) => track.id));
    expect(await commands.getRemovedTracks()).toHaveLength(2);

    const again = await commands.importFiles('Skip');

    expect(again).toMatchObject({
      kind: 'imported',
      result: { importedCount: 2, removedSkippedCount: 0 }
    });
    expect(await commands.getRemovedTracks()).toEqual([]);
  });

  it('ファイルも消す削除は、ファイルが残るCUEシートの曲だけを記録する', async () => {
    backend.addCueAlbum();
    const tracks = await commands.getAllTracks();
    const cueTrack = tracks.find((track) => track.cue !== null);
    const fileTrack = tracks.find((track) => track.cue === null && !track.isMissing);
    if (!cueTrack || !fileTrack) throw new Error('fixture tracks not found');

    await commands.deleteTracksWithFilesCommand([cueTrack.id, fileTrack.id]);

    expect((await commands.getRemovedTracks()).map((track) => track.filePath)).toEqual([
      cueTrack.filePath
    ]);
  });
});

describe('ライブラリの書き出し', () => {
  it('選んだ場所へ書き出し、曲数とプレイリスト数を返す（選ばなければnull）', async () => {
    backend.setFolderResult(null);
    expect(await commands.exportLibrary('xml')).toBeNull();

    backend.setFolderResult('/Users/demo/Desktop');
    const tracks = await commands.getAllTracks();
    const xml = await commands.exportLibrary('xml');
    expect(xml).toMatchObject({
      path: '/Users/demo/Desktop/Muspice Library.xml',
      trackCount: tracks.length
    });
    expect(xml?.playlistCount).toBeGreaterThan(0);
    expect(await commands.exportLibrary('csv')).toMatchObject({
      path: '/Users/demo/Desktop/Muspice Library.csv',
      playlistCount: 0
    });

    // CUEシートの曲は、XMLには書かず、CSVには書く
    backend.addCueAlbum();
    expect((await commands.exportLibrary('xml'))?.trackCount).toBe(tracks.length);
    expect((await commands.exportLibrary('csv'))?.trackCount).toBe(tracks.length + 3);
  });
});

describe('ライブラリフォルダ', () => {
  beforeEach(referenceImports);

  it('ネットワーク上のボリュームのフォルダには印を付ける', async () => {
    const before = await commands.getLibraryFolders();
    expect(before.folders.every((folder) => !folder.isNetwork)).toBe(true);

    await importFolder('/Volumes/NAS/Music');
    const nas = (await commands.getLibraryFolders()).folders.find(
      (folder) => folder.path === '/Volumes/NAS/Music'
    );
    expect(nas?.isNetwork).toBe(true);
  });

  it('インポートしたフォルダを登録し、入れ子のフォルダはまとめる', async () => {
    await importFolder('/Users/demo/Imports/A');
    await importFolder('/Users/demo/Imports/A/Live');
    let paths = (await commands.getLibraryFolders()).folders.map((f) => f.path);
    expect(paths).toContain('/Users/demo/Imports/A');
    expect(paths).not.toContain('/Users/demo/Imports/A/Live');

    await importFolder('/Users/demo/Imports');
    paths = (await commands.getLibraryFolders()).folders.map((f) => f.path);
    expect(paths).toContain('/Users/demo/Imports');
    expect(paths).not.toContain('/Users/demo/Imports/A');
  });

  it('末尾の区切り文字を除いて登録し、ルートのフォルダもRustと同じ接頭辞で数える', async () => {
    await importFolder('/Users/demo/Imports/B/');
    let folders = (await commands.getLibraryFolders()).folders;
    const imported = folders.find((f) => f.path === '/Users/demo/Imports/B');
    expect(imported?.trackCount).toBeGreaterThan(0);
    // インポートしたら、設定ウィンドウの一覧も読み直せるよう変更を通知する
    expect(events.map((e) => e.event)).toContain('library-changed');

    await removeSyncDevices();
    await importFolder('/');
    folders = (await commands.getLibraryFolders()).folders;
    // ルートは区切り文字を残し、すべての曲を含む
    expect(folders.map((f) => f.path)).toEqual(['/']);
    expect(folders[0].trackCount).toBe((await commands.getAllTracks()).length);
  });

  it('トラック数を数え、どのフォルダにも属さない曲を区別する', async () => {
    // 音楽フォルダは削除できないため、外れたドライブのフォルダを音楽フォルダにしておく
    backend.markMusicFolder('/Volumes/External/Music');
    const before = await commands.getLibraryFolders();
    const music = before.folders.find((f) => f.path === '/Users/demo/Music');
    expect(music?.trackCount).toBeGreaterThan(0);
    expect(before.unregisteredTrackCount).toBe(0);

    await commands.removeLibraryFolder(music!.id, false);
    const after = await commands.getLibraryFolders();
    expect(after.unregisteredTrackCount).toBe(music!.trackCount);
  });

  it('フォルダ内の曲もライブラリから外すと、変更を通知する', async () => {
    backend.markMusicFolder('/Volumes/External/Music');
    const { folders } = await commands.getLibraryFolders();
    const music = folders.find((f) => f.path === '/Users/demo/Music')!;

    await expect(commands.removeLibraryFolder(music.id, true)).resolves.toBe(music.trackCount);
    expect(await commands.getAllTracks()).toHaveLength(0);
    expect(events.map((e) => e.event)).toContain('library-changed');
  });

  it('見つからないフォルダの再スキャンはNOT_FOUNDエラーになる', async () => {
    const { folders } = await commands.getLibraryFolders();
    const missing = folders.find((f) => !f.exists)!;

    await expect(commands.rescanLibraryFolder(missing.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });
});

describe('読み込まないフォルダ', () => {
  const musicFolder = async () =>
    (await commands.getLibraryFolders()).folders.find((f) => f.path === '/Users/demo/Music')!;

  it('ライブラリフォルダごとに、相対パスと中の曲数を返す', async () => {
    const music = await musicFolder();
    expect(music.exclusions.map((e) => [e.path, e.trackCount])).toEqual([
      ['Music', 0],
      ['MusicBee', 0]
    ]);
  });

  it('足したフォルダの曲はライブラリに残し、外す操作で外す', async () => {
    const before = await musicFolder();
    const added = await commands.addLibraryFolderExclusion(before.id);
    expect(added?.trackCount).toBeGreaterThan(0);
    const total = (await commands.getAllTracks()).length;

    let music = await musicFolder();
    expect(music.exclusions.map((e) => e.path)).toContain(added!.path);
    expect(music.trackCount).toBe(before.trackCount);

    await expect(commands.removeExcludedTracks(added!.id)).resolves.toBe(added!.trackCount);
    expect(await commands.getAllTracks()).toHaveLength(total - added!.trackCount);
    expect(events.map((e) => e.event)).toContain('library-changed');
    music = await musicFolder();
    expect(music.exclusions.find((e) => e.id === added!.id)?.trackCount).toBe(0);
  });

  it('選ばなかった場合はnull。中・外・同じフォルダは拒否し、含むフォルダはまとめる', async () => {
    const music = await musicFolder();
    backend.setExclusionFolder(null);
    await expect(commands.addLibraryFolderExclusion(music.id)).resolves.toBeNull();

    for (const path of [
      '/Users/demo/Music',
      '/Users/demo/Other',
      '/Users/demo/Music/Music/Media'
    ]) {
      backend.setExclusionFolder(path);
      await expect(commands.addLibraryFolderExclusion(music.id)).rejects.toMatchObject({
        code: 'VALIDATION'
      });
    }

    backend.setExclusionFolder('/Users/demo/Music/Apps/MusicBee/Podcasts');
    await commands.addLibraryFolderExclusion(music.id);
    backend.setExclusionFolder('/Users/demo/Music/Apps');
    await commands.addLibraryFolderExclusion(music.id);
    expect((await musicFolder()).exclusions.map((e) => e.path)).toEqual([
      'Apps',
      'Music',
      'MusicBee'
    ]);
  });

  it('一覧から外すと再スキャンし、見つからないフォルダでは再スキャンしない', async () => {
    const music = await musicFolder();
    const result = await commands.removeLibraryFolderExclusion(music.exclusions[0].id);
    expect(result).toMatchObject({ addedCount: 0, missingSkipped: false });
    expect((await musicFolder()).exclusions.map((e) => e.path)).toEqual(['MusicBee']);

    const external = (await commands.getLibraryFolders()).folders.find((f) => !f.exists)!;
    await expect(commands.addLibraryFolderExclusion(external.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
    await expect(commands.removeLibraryFolderExclusion(crypto.randomUUID())).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('中のフォルダをまとめて登録すると、読み込まないフォルダを引き継ぐ', async () => {
    await referenceImports();
    // 音楽フォルダは削除できないため、外れたドライブのフォルダを音楽フォルダにしておく
    backend.markMusicFolder('/Volumes/External/Music');
    const music = await musicFolder();
    await commands.removeLibraryFolder(music.id, false);
    await importFolder('/Users/demo/Music');
    const reimported = await musicFolder();
    backend.setExclusionFolder('/Users/demo/Music/Podcasts');
    await commands.addLibraryFolderExclusion(reimported.id);

    await importFolder('/Users/demo');
    const demo = (await commands.getLibraryFolders()).folders.find(
      (f) => f.path === '/Users/demo'
    )!;
    expect(demo.exclusions.map((e) => e.path)).toEqual(['Music/Podcasts']);
  });
});

describe('ライブラリのデータのバックアップ', () => {
  it('保存先を選ぶと、今のライブラリの件数を返す（拡張子がなければ付ける）', async () => {
    const tracks = await commands.getAllTracks();
    await expect(commands.exportLibraryBackup()).resolves.toMatchObject({
      path: '/Users/demo/Documents/Muspice Backup.muspicebackup',
      trackCount: tracks.length
    });
    backend.setBackupFile('/Users/demo/Backup');
    await expect(commands.exportLibraryBackup()).resolves.toMatchObject({
      path: '/Users/demo/Backup.muspicebackup'
    });
    backend.setBackupFile(null);
    await expect(commands.exportLibraryBackup()).resolves.toBeNull();
  });

  it('復元できるファイルを預かり、復元するかやめると手放す', async () => {
    await expect(commands.planLibraryRestore()).resolves.toMatchObject({
      kind: 'ready',
      fileName: 'Muspice Backup.muspicebackup',
      includesSettings: true
    });
    await expect(commands.restoreLibraryBackup()).resolves.toBeNull();
    await expect(commands.restoreLibraryBackup()).rejects.toMatchObject({ code: 'NOT_FOUND' });

    backend.setBackupFile('/Users/demo/muspice.db');
    await expect(commands.planLibraryRestore()).resolves.toMatchObject({
      kind: 'ready',
      includesSettings: false
    });
    await commands.cancelLibraryRestore();
    await expect(commands.restoreLibraryBackup()).rejects.toMatchObject({ code: 'NOT_FOUND' });
  });

  it('復元できないファイルは、理由を返して預からない', async () => {
    for (const [path, kind] of [
      ['/Users/demo/notes.txt', 'notBackup'],
      ['/Users/demo/damaged.muspicebackup', 'damaged'],
      ['/Users/demo/newer.muspicebackup', 'newerFormat']
    ]) {
      backend.setBackupFile(path);
      await expect(commands.planLibraryRestore()).resolves.toMatchObject({ kind });
      await expect(commands.restoreLibraryBackup()).rejects.toMatchObject({ code: 'NOT_FOUND' });
    }
  });
});

describe('自動のバックアップの追加の保存先', () => {
  const none = { folder: null, lastBackupAt: null, isRunning: false, failure: null };

  it('選ぶとすぐに作り始め、作れた日時を返す。解除すると、選んでいない状態に戻る', async () => {
    await expect(commands.getBackupFolder()).resolves.toEqual(none);
    await expect(commands.showBackupFolder()).rejects.toMatchObject({ code: 'NOT_FOUND' });

    await expect(commands.chooseBackupFolder()).resolves.toMatchObject({
      folder: '/Volumes/Backup/Muspice',
      isRunning: true
    });
    const status = await commands.getBackupFolder();
    expect(status).toMatchObject({ isRunning: false, failure: null });
    expect(status.lastBackupAt).not.toBeNull();
    await expect(commands.showBackupFolder()).resolves.toBeNull();

    // 選ばずに閉じたら、変えない
    backend.setBackupFolder({ path: null });
    await expect(commands.chooseBackupFolder()).resolves.toBeNull();
    await expect(commands.getBackupFolder()).resolves.toEqual(status);

    await expect(commands.clearBackupFolder()).resolves.toEqual(none);
  });

  it('作れない間は理由を返し、作れたら消える', async () => {
    backend.setBackupFolder({ problem: 'notFound' });
    await commands.chooseBackupFolder();
    await expect(commands.getBackupFolder()).resolves.toMatchObject({
      lastBackupAt: null,
      failure: { problem: 'notFound' }
    });

    backend.setBackupFolder({ problem: null });
    await commands.chooseBackupFolder();
    await expect(commands.getBackupFolder()).resolves.toMatchObject({ failure: null });
  });

  it('自動のバックアップがオフなら、選んでも作らない', async () => {
    await commands.saveSettings({ ...(await commands.getSettings()), autoBackup: false });
    await expect(commands.chooseBackupFolder()).resolves.toMatchObject({
      folder: '/Volumes/Backup/Muspice',
      isRunning: false,
      lastBackupAt: null
    });
  });
});

describe('ライブラリフォルダの場所の変更', () => {
  const folderAt = async (path: string) =>
    (await commands.getLibraryFolders()).folders.find((f) => f.path === path);

  it('選んだ場所を預かり、付け替えると曲のパスだけを変える（ID・読み込まないフォルダは保つ）', async () => {
    const music = (await folderAt('/Users/demo/Music'))!;
    const before = await commands.getAllTracks();
    const missingCount = before.filter((track) => track.isMissing).length;

    const relocation = await commands.planLibraryFolderRelocation(music.id);
    expect(relocation).toEqual({
      kind: 'ready',
      path: '/Volumes/Backup/Music',
      trackCount: music.trackCount,
      foundCount: music.trackCount - missingCount
    });

    events.length = 0;
    const result = await commands.relocateLibraryFolder(music.id);
    expect(result).toMatchObject({
      path: '/Volumes/Backup/Music',
      relocatedCount: music.trackCount,
      rescan: { addedCount: 0, missingCount: 0 }
    });
    expect(events.map((e) => e.event)).toContain('library-changed');

    const after = await commands.getAllTracks();
    expect(after.map((track) => track.id)).toEqual(before.map((track) => track.id));
    expect(after.map((track) => track.filePath)).toEqual(
      before.map((track) => track.filePath.replace('/Users/demo/Music/', '/Volumes/Backup/Music/'))
    );
    const relocated = (await folderAt('/Volumes/Backup/Music'))!;
    expect(relocated).toMatchObject({ id: music.id, exists: true, trackCount: music.trackCount });
    expect(relocated.exclusions.map((e) => e.path)).toEqual(['Music', 'MusicBee']);
  });

  it('選ばなかった場合はnull。やめると手放し、付け替えられない', async () => {
    const external = (await commands.getLibraryFolders()).folders.find((f) => !f.exists)!;
    backend.setRelocationFolder(null);
    await expect(commands.planLibraryFolderRelocation(external.id)).resolves.toBeNull();

    backend.setRelocationFolder('/Volumes/External 2/Music/');
    await expect(commands.planLibraryFolderRelocation(external.id)).resolves.toMatchObject({
      kind: 'ready',
      path: '/Volumes/External 2/Music'
    });
    await commands.cancelLibraryFolderRelocation();
    await expect(commands.relocateLibraryFolder(external.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('今の場所・ほかのライブラリフォルダ・転送先デバイスと重なる場所には付け替えない', async () => {
    const music = (await folderAt('/Users/demo/Music'))!;
    const external = (await folderAt('/Volumes/External/Music'))!;
    const cases = [
      { folder: music, path: '/Users/demo/Music/Sub', kind: 'overlapsCurrent' },
      { folder: music, path: '/Users/demo', kind: 'overlapsCurrent' },
      {
        folder: external,
        path: '/Users/demo/Music/Moved',
        kind: 'overlapsLibraryFolder',
        libraryFolderPath: '/Users/demo/Music'
      },
      {
        folder: external,
        path: '/Volumes/SDCARD',
        kind: 'overlapsDevice',
        deviceName: 'SDカード'
      }
    ];
    for (const { folder, path, ...expected } of cases) {
      backend.setRelocationFolder(path);
      await expect(commands.planLibraryFolderRelocation(folder.id)).resolves.toEqual({
        path,
        ...expected
      });
      // 付け替えられない場所は預からない
      await expect(commands.relocateLibraryFolder(folder.id)).rejects.toMatchObject({
        code: 'NOT_FOUND'
      });
    }
  });

  it('選んだ後に付け替えられなくなった場所には、付け替えない', async () => {
    await referenceImports();
    const external = (await folderAt('/Volumes/External/Music'))!;
    await commands.planLibraryFolderRelocation(external.id);
    await importFolder('/Volumes/Backup');

    await expect(commands.relocateLibraryFolder(external.id)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    expect((await folderAt('/Volumes/External/Music'))?.id).toBe(external.id);
  });
});

describe('音楽フォルダ', () => {
  const musicFolderPath = async () => (await commands.getMusicFolder()).folder?.path ?? null;
  const markedPaths = async () =>
    (await commands.getLibraryFolders()).folders.filter((f) => f.isMusicFolder).map((f) => f.path);

  const trackCount = async () => (await commands.getAllTracks()).length;
  const regularPlaylistNames = async () =>
    (await commands.getPlaylists()).map((playlist) => playlist.name);

  it('はじめから音楽フォルダがあり（既定のフォルダを含む登録済みのフォルダ）、既定のフォルダも返す', async () => {
    expect(await commands.getMusicFolder()).toEqual({
      folder: { id: expect.any(String), path: '/Users/demo/Music', exists: true },
      defaultFolder: '/Users/demo/Music/Muspice'
    });
  });

  it('外す曲がある時は、置き換えずに確認を求め、やめると何も変えない', async () => {
    const total = await trackCount();
    const playlists = (await regularPlaylistNames()).length;

    const change = await commands.setMusicFolder('default');

    expect(change).toEqual({
      kind: 'confirmReplace',
      path: '/Users/demo/Music/Muspice',
      removedTrackCount: total,
      keptTrackCount: 0,
      playlistCount: playlists
    });
    await commands.cancelMusicFolderChange();
    expect(await musicFolderPath()).toBe('/Users/demo/Music');
    expect(await trackCount()).toBe(total);
    await expect(commands.confirmMusicFolderChange(true)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('置き換えると、外の曲・ほかのライブラリフォルダ・プレイリストを外し、新しいフォルダを読み込む', async () => {
    const smart = await commands.getSmartPlaylists();
    backend.setMusicFolderFileCount(3);
    await commands.setMusicFolder('default');
    events = [];

    const change = await commands.confirmMusicFolderChange(true);

    expect(change).toMatchObject({
      kind: 'set',
      path: '/Users/demo/Music/Muspice',
      imported: { importedCount: 3 },
      replaced: { removedPlaylistCount: expect.any(Number) }
    });
    expect(change.kind === 'set' && change.replaced?.backupPath).toMatch(
      /backups\/before-music-folder-\d{8}-\d{6}\.muspicebackup$/
    );
    expect(await trackCount()).toBe(3);
    expect((await commands.getLibraryFolders()).folders.map((f) => f.path)).toEqual([
      '/Users/demo/Music/Muspice'
    ]);
    expect(await markedPaths()).toEqual(['/Users/demo/Music/Muspice']);
    expect(await regularPlaylistNames()).toEqual([]);
    // プレイリストのフォルダも消え、オートプレイリストは残す
    expect(await commands.getPlaylistFolders()).toEqual([]);
    expect(await commands.getSmartPlaylists()).toHaveLength(smart.length);
    expect(events.map((e) => e.event)).toContain('library-changed');
  });

  it('置き換えると、保存してある再生キューを空にし、メインウィンドウにクリアさせる', async () => {
    const [first, second] = await commands.getAllTracks();
    await commands.savePlaybackState(
      { volume: 0.5, shuffle: true, aiShuffle: false, repeat: 'all', currentIndex: 1 },
      { trackIds: [first.id, second.id], originalTrackIds: [second.id, first.id] }
    );
    backend.setMusicFolderFileCount(3);
    await commands.setMusicFolder('default');
    events = [];

    await commands.confirmMusicFolderChange(false);

    expect(events.map((e) => e.event)).toContain('clear-play-queue');
    const state = await commands.getPlaybackState();
    expect(state).toMatchObject({ queue: [], currentIndex: null, volume: 0.5, shuffle: true });
  });

  it('外す曲がない時は、確かめずに音楽フォルダにし、プレイリストを残す', async () => {
    const playlists = await regularPlaylistNames();
    // すべての曲を含むフォルダ（モックの曲は、どれもルートの下にある）
    await removeSyncDevices();
    backend.setMusicFolderFileCount(0);
    backend.setFolderResult('/');
    events = [];

    await expect(commands.setMusicFolder('pick')).resolves.toMatchObject({
      kind: 'set',
      path: '/',
      replaced: null
    });
    expect(await markedPaths()).toEqual(['/']);
    expect(await regularPlaylistNames()).toEqual(playlists);
    // ライブラリの中身は変わらないため、再生キューは残す
    expect(events.map((e) => e.event)).not.toContain('clear-play-queue');
  });

  it('転送先デバイスのフォルダと重なるフォルダは、音楽フォルダにできない', async () => {
    // モックのデバイス「SDカード」のフォルダそのもの・中・外側
    for (const folder of ['/Volumes/SDCARD', '/Volumes/SDCARD/Music', '/Volumes']) {
      backend.setFolderResult(folder);
      await expect(commands.pickMusicFolder()).rejects.toMatchObject({ code: 'VALIDATION' });
      await expect(commands.setMusicFolder('pick')).rejects.toMatchObject({
        code: 'VALIDATION',
        message: expect.stringContaining('SDカード')
      });
    }
    expect(await markedPaths()).not.toContain('/Volumes/SDCARD');
  });

  it('今の音楽フォルダを選んだ場合は、何もしない', async () => {
    backend.markMusicFolder('/Users/demo/Music');
    backend.setFolderResult('/Users/demo/Music');
    const total = await trackCount();

    await expect(commands.setMusicFolder('pick')).resolves.toEqual({
      kind: 'set',
      path: '/Users/demo/Music',
      imported: null,
      replaced: null
    });
    expect(await trackCount()).toBe(total);

    backend.setFolderResult(null);
    await expect(commands.setMusicFolder('pick')).resolves.toBeNull();
  });

  it('外側のフォルダをインポートすると、印は外側のフォルダへ移る', async () => {
    backend.markMusicFolder('/Users/demo/Music');
    // 取り込む曲をコピーする設定（既定）では、参照するかコピーするかを選ぶ
    expect(await importFolder('/Users/demo')).toMatchObject({ kind: 'chooseFolderMode' });
    await commands.importPendingFolders('reference', 'Skip');
    expect(await markedPaths()).toEqual(['/Users/demo']);
  });

  it('設定の「フォルダを変更...」は選んで預かるだけで、「適用」（picked）で変える', async () => {
    backend.markMusicFolder('/Users/demo/Music');
    backend.setFolderResult('/Users/demo/Music/');

    expect(await commands.pickMusicFolder()).toBe('/Users/demo/Music');
    expect(await musicFolderPath()).toBe('/Users/demo/Music');
    // ダイアログを閉じた時は、null（前に選んだフォルダのまま）
    backend.setFolderResult(null);
    expect(await commands.pickMusicFolder()).toBeNull();

    const outer = '/Users/demo';
    backend.setFolderResult(outer);
    await commands.pickMusicFolder();
    expect(await musicFolderPath()).toBe('/Users/demo/Music');
    expect(await commands.setMusicFolder('picked')).toMatchObject({ kind: 'set', path: outer });
    expect(await musicFolderPath()).toBe(outer);
    // 音楽フォルダにしたら、選んだフォルダは手放す
    await expect(commands.setMusicFolder('picked')).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('音楽フォルダのライブラリフォルダは削除できない', async () => {
    const music = (await commands.getMusicFolder()).folder!;
    const total = await trackCount();
    events = [];
    await expect(commands.removeLibraryFolder(music.id, true)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    expect(await musicFolderPath()).toBe('/Users/demo/Music');
    expect(await trackCount()).toBe(total);
    expect(events).toEqual([]);
  });

  it('書式の例は、最近追加したアルバムの最初の曲を書式に当てはめる', async () => {
    const examples = await commands.previewMusicFolderTemplate('%albumartist%/%album%/%title%');
    expect(examples.length).toBeGreaterThan(0);
    expect(examples.length).toBeLessThanOrEqual(5);
    for (const example of examples) expect(example.split('/')).toHaveLength(3);

    // 新しく取り込んだアルバムが、先頭に来る
    await referenceImports();
    await importFolder('/Users/demo/Imports/Fresh');
    const [first] = await commands.previewMusicFolderTemplate(
      '%albumartist%/%album%/[%disc%-]%track% %title%'
    );
    expect(first).toBe('Mock Importer/Fresh/1-01 Mock Track 01.mp3');

    await expect(commands.previewMusicFolderTemplate('%unknown%')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('読めない書式は、設定に保存しない', async () => {
    const settings = await commands.getSettings();
    expect(settings.musicFolderTemplate).toBe('%albumartist%/%album%/[%disc%-]%track% %title%');
    await expect(
      commands.saveSettings({ ...settings, musicFolderTemplate: '%artist%/' })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
    await commands.saveSettings({ ...settings, musicFolderTemplate: '%artist%/%title%' });
    expect((await commands.getSettings()).musicFolderTemplate).toBe('%artist%/%title%');
  });
});

describe('転送先デバイス', () => {
  /** 接続されているデバイス（プレイリスト「ドライブ用」を同期する） */
  async function connectedDevice() {
    return (await commands.getSyncDevices()).find((d) => d.connected)!;
  }

  it('名前順に返し、接続されていないデバイスは容量を返さない', async () => {
    const devices = await commands.getSyncDevices();
    expect(devices.map((d) => d.name)).toEqual(['SDカード', 'Walkman']);

    const [connected, disconnected] = devices;
    expect(connected.freeBytes).toBeGreaterThan(0);
    expect(connected.totalBytes).toBeGreaterThan(connected.freeBytes!);
    expect(disconnected).toMatchObject({ connected: false, freeBytes: null, totalBytes: null });
  });

  /** フォルダを選ぶダイアログでフォルダを選び（nullは選ばずに閉じた）、デバイスとして登録する */
  const registerDevice = (path: string | null) => {
    backend.setFolderResult(path);
    return commands.registerSyncDevice();
  };

  it('選んだフォルダを、ドライブ・フォルダの名前で登録し、ライブラリフォルダと重なるフォルダは拒否する', async () => {
    const device = (await registerDevice('/Volumes/NEW_SD/'))!;
    expect(device).toMatchObject({
      name: 'NEW_SD',
      path: '/Volumes/NEW_SD',
      connected: true,
      syncAll: false,
      playlistIds: [],
      removeUnselected: true
    });
    expect((await commands.getSyncDevices()).map((d) => d.id)).toContain(device.id);
    expect((await registerDevice('/Users/demo/Backup/Music'))?.name).toBe('Music');

    await expect(registerDevice('/Users/demo/Music/Sub')).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(registerDevice('/Users')).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('フォルダを選ばずに閉じたら、nullを返して登録しない', async () => {
    const devices = await commands.getSyncDevices();

    expect(await registerDevice(null)).toBeNull();
    expect(await commands.getSyncDevices()).toEqual(devices);
  });

  it('設定を更新し、見つからないプレイリストは無視する', async () => {
    const device = await connectedDevice();
    const updated = await commands.updateSyncDevice(device.id, {
      name: '車',
      syncAll: true,
      playlistIds: [mockPlaylistId(2), mockPlaylistId(99)],
      smartPlaylistIds: [mockSmartPlaylistId(1), mockSmartPlaylistId(99)],
      removeUnselected: false,
      pathTemplate: ' %artist%/%title% ',
      copyExtras: false,
      transcode: { mode: 'lossless', bitrateKbps: 192 },
      playlistFormat: 'm3u'
    });

    expect(updated).toMatchObject({
      name: '車',
      syncAll: true,
      playlistIds: [mockPlaylistId(2)],
      smartPlaylistIds: [mockSmartPlaylistId(1)],
      removeUnselected: false,
      pathTemplate: '%artist%/%title%',
      copyExtras: false,
      transcode: { mode: 'lossless', bitrateKbps: 192 },
      playlistFormat: 'm3u'
    });
    // 変換のビットレートは、選べる値だけ
    await expect(
      commands.updateSyncDevice(device.id, {
        ...updated,
        transcode: { mode: 'lossless', bitrateKbps: 100 }
      })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });

  it('プレイリストの形式を保存する（既定は.m3u8）', async () => {
    const device = await connectedDevice();
    expect(device.playlistFormat).toBe('m3u8');

    const updated = await commands.updateSyncDevice(device.id, {
      ...device,
      playlistFormat: 'm3u'
    });
    expect(updated.playlistFormat).toBe('m3u');
    expect((await connectedDevice()).playlistFormat).toBe('m3u');
  });

  it('変換する設定では、変換する曲を数え、拡張子を.m4aにする', async () => {
    const device = await connectedDevice();
    const updated = await commands.updateSyncDevice(device.id, {
      ...device,
      syncAll: true,
      transcode: { mode: 'aboveBitrate', bitrateKbps: 128 }
    });
    expect(updated.transcode).toEqual({ mode: 'aboveBitrate', bitrateKbps: 128 });

    const plan = await commands.planDeviceSync(device.id);
    expect(plan.transcodeCount).toBeGreaterThan(0);
    expect(plan.copyPaths.filter((path) => path.endsWith('.m4a')).length).toBeGreaterThanOrEqual(
      plan.transcodeCount
    );
  });

  it('同期する内容の見通しと、確認の画面の一覧を返し、取り出すと接続されていない状態になる', async () => {
    const device = await connectedDevice();
    const summary = await commands.getSyncSelectionSummary(device.id);
    expect(summary.trackCount).toBe(5);
    expect(summary.totalBytes).toBeGreaterThan(0);

    const plan = await commands.planDeviceSync(device.id);
    expect(plan.copyPaths).toHaveLength(plan.copyCount);
    expect(plan.deletePaths).toHaveLength(plan.deleteCount);
    expect(device.ejectable).toBe(true);

    await commands.ejectSyncDevice(device.id);
    const [ejected] = (await commands.getSyncDevices()).filter((d) => d.id === device.id);
    expect(ejected).toMatchObject({ connected: false, ejectable: false });
    await expect(commands.ejectSyncDevice(device.id)).rejects.toMatchObject({ code: 'NOT_FOUND' });
  });

  it('読めない配置の書式は保存せず、ほかの設定も変えない', async () => {
    const device = await connectedDevice();
    await expect(
      commands.updateSyncDevice(device.id, { ...device, name: '車', pathTemplate: '%unknown%' })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
    const [stored] = (await commands.getSyncDevices()).filter((d) => d.id === device.id);
    expect(stored).toMatchObject({ name: device.name, pathTemplate: device.pathTemplate });
  });

  it('配置の書式を変えると、次の同期で、場所が変わるコピー済みの曲の名前を変える', async () => {
    const device = await connectedDevice();
    // アルバムアーティストのない曲は、既定の書式でも曲のアーティストのフォルダのため、名前は変わらない
    await commands.updateSyncDevice(device.id, {
      ...device,
      pathTemplate: DEFAULT_DEVICE_TEMPLATE
    });
    expect(await commands.planDeviceSync(device.id)).toMatchObject({
      renameCount: 0,
      unchangedCount: 2
    });

    await commands.updateSyncDevice(device.id, { ...device, pathTemplate: '%album%/%title%' });
    expect(await commands.planDeviceSync(device.id)).toMatchObject({
      renameCount: 2,
      unchangedCount: 0
    });
    expect(await commands.runDeviceSync(device.id)).toMatchObject({ renamedCount: 2 });
    expect(await commands.planDeviceSync(device.id)).toMatchObject({ renameCount: 0 });
  });

  it('差分を調べる（コピー済みの曲はコピーせず、対象から外れた曲は削除する）', async () => {
    const device = await connectedDevice();
    const plan = await commands.planDeviceSync(device.id);

    // プレイリストの5曲のうち2曲がコピー済みで、対象から外れた1曲がデバイスにある
    expect(plan).toMatchObject({
      copyCount: 3,
      deleteCount: 1,
      unchangedCount: 2,
      playlistCount: 1,
      hasEnoughSpace: true
    });
    expect(plan.requiredBytes).toBe(plan.copyBytes - plan.deleteBytes);

    // 削除しない設定では、対象から外れた曲を残す
    await commands.updateSyncDevice(device.id, { ...device, removeUnselected: false });
    expect(await commands.planDeviceSync(device.id)).toMatchObject({
      deleteCount: 0,
      unchangedCount: 3
    });
  });

  it('同期すると進捗を送り、次の差分はなくなる', async () => {
    const device = await connectedDevice();
    const result = await commands.runDeviceSync(device.id);

    expect(result).toMatchObject({
      copiedCount: 3,
      deletedCount: 1,
      playlistCount: 1,
      errorCount: 0,
      cancelled: false
    });
    const progress = events.filter((e) => e.event === 'device-sync-progress');
    expect(progress.map((e) => (e.payload as { current: number }).current)).toEqual([0, 1, 2, 3]);
    expect(progress[0].payload).toMatchObject({ deviceId: device.id, total: 3, bytesDone: 0 });

    expect(await commands.planDeviceSync(device.id)).toMatchObject({
      copyCount: 0,
      deleteCount: 0,
      unchangedCount: 5
    });
    const synced = await connectedDevice();
    expect(synced.lastSyncedAt).not.toBe(device.lastSyncedAt);
    expect(synced.freeBytes).toBeLessThan(device.freeBytes!);
  });

  it('全曲を同期する（すべてのプレイリスト・オートプレイリストを書き出し、曲はMusicフォルダに置く）', async () => {
    const device = await connectedDevice();
    const updated = await commands.updateSyncDevice(device.id, { ...device, syncAll: true });
    // 選んだプレイリストの記録は、選んだプレイリストで同期する設定に戻した時のために残す
    expect(updated.playlistIds).toEqual(device.playlistIds);

    const total = (await commands.getAllTracks()).length;
    const playlistCount =
      (await commands.getPlaylists()).length + (await commands.getSmartPlaylists()).length;
    // コピー済みの3曲はすべて対象に含まれる
    const plan = await commands.planDeviceSync(device.id);
    expect(plan).toMatchObject({ copyCount: total - 3, deleteCount: 0, playlistCount });
    expect(playlistCount).toBeGreaterThan(1);
    expect(plan.copyPaths.every((path) => path.startsWith('Music/'))).toBe(true);
  });

  it('同期を中止すると、次の曲の前で止まる', async () => {
    // 1曲目のコピー中に中止を要求する
    const backend: MockBackend = createMockBackend({
      emit: () => {},
      sleep: async () => {
        await backend.invoke('cancel_device_sync');
      }
    });
    mockIPC((cmd, payload) => backend.invoke(cmd, payload as Record<string, unknown>));
    const device = await connectedDevice();

    const result = await commands.runDeviceSync(device.id);

    expect(result).toMatchObject({ copiedCount: 1, cancelled: true, playlistCount: 0 });
    expect((await connectedDevice()).lastSyncedAt).toBe(device.lastSyncedAt);
    // 続きから同期できる
    expect(await commands.planDeviceSync(device.id)).toMatchObject({ copyCount: 2 });
  });

  it('同期しているデバイスは、設定・転送先・登録を変えられない', async () => {
    // 1曲目のコピーで止めておく
    const copying = Promise.withResolvers<void>();
    backend = createMockBackend({ emit: () => {}, sleep: () => copying.promise });
    const device = await connectedDevice();
    const busy = { code: 'BUSY', message: TRANSLATABLE_ERRORS.deviceSyncing };

    const syncing = commands.runDeviceSync(device.id);
    await expect(commands.updateSyncDevice(device.id, device)).rejects.toMatchObject(busy);
    await expect(commands.relinkSyncDevice(device.id)).rejects.toMatchObject(busy);
    await expect(commands.removeSyncDevice(device.id)).rejects.toMatchObject(busy);

    copying.resolve();
    await syncing;
    expect(await commands.updateSyncDevice(device.id, device)).toMatchObject({ id: device.id });
  });

  it('デバイス側で変えられたタグを調べ、選んだ曲だけをライブラリへ反映する', async () => {
    const device = await connectedDevice();
    const { differences, cancelled } = await commands.scanDeviceTags(device.id);

    expect(cancelled).toBe(false);
    expect(differences.map((d) => d.trackId).sort()).toEqual(
      [mockTrackId(2), mockTrackId(7), mockTrackId(8)].sort()
    );
    const byId = (index: number) => differences.find((d) => d.trackId === mockTrackId(index))!;
    // 消された項目は、デバイスの値がない
    expect(byId(2).fields).toEqual([
      { field: 'year', library: expect.any(String), device: '2001-07-20' },
      { field: 'trackNumber', library: expect.any(String), device: null }
    ]);
    // 2は同期する内容から外れていて、この同期でデバイスから削除される
    expect(differences.filter((d) => d.lostBySync)).toEqual([byId(2)]);
    expect(differences.filter((d) => d.libraryChanged)).toEqual([byId(8)]);
    const progress = events.filter((e) => e.event === 'device-tag-progress');
    expect(progress.map((e) => (e.payload as { current: number }).current)).toEqual([0, 1, 2, 3]);

    const result = await commands.importDeviceTags(device.id, [mockTrackId(7)]);
    expect(result).toMatchObject({ importedCount: 1, ratingCount: 1, failedCount: 0 });
    const track = (await commands.getAllTracks()).find((t) => t.id === mockTrackId(7))!;
    expect(track).toMatchObject({ genre: 'Night Drive', rating: 9 });

    // 反映した曲は、もう一覧に出ない。タグの書き込みは、元に戻せる
    const rest = await commands.scanDeviceTags(device.id);
    expect(rest.differences.map((d) => d.trackId)).not.toContain(mockTrackId(7));
    const [write] = await commands.getTagWriteHistory();
    expect(write).toMatchObject({ id: result.undoId, kind: 'device', trackCount: 1 });
    expect(await commands.undoTagWrite(result.undoId!)).toMatchObject({ restoredCount: 1 });
  });

  it('デバイスにない曲のタグは反映できず、理由を返す', async () => {
    const device = await connectedDevice();
    const result = await commands.importDeviceTags(device.id, [mockTrackId(1), mockTrackId(8)]);

    expect(result).toMatchObject({ importedCount: 1, failedCount: 1, cancelled: false });
    expect(result.errors[0]).toContain('デバイスに、この曲がありません');
    await expect(commands.importDeviceTags(device.id, [])).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('同期する対象がない・接続されていないデバイスは同期できない', async () => {
    const device = await connectedDevice();
    await commands.updateSyncDevice(device.id, { ...device, playlistIds: [] });
    await expect(commands.runDeviceSync(device.id)).rejects.toMatchObject({ code: 'VALIDATION' });

    const disconnected = (await commands.getSyncDevices()).find((d) => !d.connected)!;
    await expect(commands.planDeviceSync(disconnected.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
    await expect(commands.runDeviceSync(disconnected.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });

  it('転送先を変えると接続され、登録を解除すると一覧から消える', async () => {
    const disconnected = (await commands.getSyncDevices()).find((d) => !d.connected)!;

    // 選ばずに閉じたら、何も変えない
    backend.setFolderResult(null);
    expect(await commands.relinkSyncDevice(disconnected.id)).toBeNull();
    expect((await commands.getSyncDevices()).find((d) => d.id === disconnected.id)).toEqual(
      disconnected
    );

    backend.setFolderResult('/Volumes/WALKMAN 1/MUSIC');
    const relinked = await commands.relinkSyncDevice(disconnected.id);
    expect(relinked).toMatchObject({ connected: true, path: '/Volumes/WALKMAN 1/MUSIC' });

    await commands.removeSyncDevice(disconnected.id);
    expect((await commands.getSyncDevices()).map((d) => d.id)).not.toContain(disconnected.id);
    await expect(commands.planDeviceSync(disconnected.id)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
  });
});

describe('再生エンジン', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('再生すると曲の長さを返し、再生位置と曲の終わりを通知する', async () => {
    vi.useFakeTimers();
    const track = (await commands.getAllTracks()).find((t) => !t.isMissing && t.duration)!;

    await expect(commands.playbackPlay(track.id, 1, 0)).resolves.toEqual({
      duration: track.duration,
      position: 0
    });
    await commands.playbackSeek(track.duration! - 1);
    vi.advanceTimersByTime(1500);

    const payloads = events.filter((e) => e.event === 'playback-event').map((e) => e.payload);
    expect(payloads[0]).toEqual({ type: 'position', token: 1, position: track.duration! - 1 });
    expect(payloads.at(-1)).toEqual({ type: 'ended', token: 1 });
  });

  it('指定した位置から再生する（曲の長さを超える位置では、頭から）', async () => {
    const track = (await commands.getAllTracks()).find((t) => t.format === 'M4B')!;
    await expect(commands.playbackPlay(track.id, 1, 600)).resolves.toMatchObject({ position: 600 });
    await commands.playbackPause();
    const last = events.filter((e) => e.event === 'playback-event').at(-1)!.payload;
    expect(last).toMatchObject({ type: 'position', token: 1 });
    expect((last as { position: number }).position).toBeGreaterThanOrEqual(600);

    await expect(commands.playbackPlay(track.id, 2, track.duration!)).resolves.toMatchObject({
      position: 0
    });
    await expect(commands.playbackPlay(track.id, 3, -1)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });

  it('見つからない曲・不正な値はエラーになる', async () => {
    const missing = (await commands.getAllTracks()).find((t) => t.isMissing)!;

    await expect(commands.playbackPlay(missing.id, 1, 0)).rejects.toMatchObject({
      code: 'NOT_FOUND'
    });
    await expect(commands.playbackPlay('not-a-uuid', 2, 0)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(commands.playbackSeek(-1)).rejects.toMatchObject({ code: 'VALIDATION' });
    await expect(commands.playbackSetVolume(Number.NaN)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    // 再生速度は、0.5〜2倍
    for (const speed of [0.4, 2.1, Number.NaN]) {
      await expect(commands.playbackSetSpeed(speed)).rejects.toMatchObject({ code: 'VALIDATION' });
    }
    await expect(commands.playbackSetSpeed(1.5)).resolves.toBeNull();
    await expect(commands.playbackSetSpeed(1)).resolves.toBeNull();
    // イコライザのゲインは、バンドの数（10個）で渡す
    await expect(commands.playbackSetEqualizer(true, [0, 0, 0], 0)).rejects.toMatchObject({
      code: 'VALIDATION'
    });
    await expect(
      commands.playbackSetEqualizer(true, [0, 0, 0, 0, 0, 6, 0, 0, 0, 0], -3)
    ).resolves.toBeNull();
  });

  it('出力デバイスの一覧を返し、既定のデバイスは1つだけ', async () => {
    const devices = await commands.getOutputDevices();

    expect(devices.length).toBeGreaterThan(1);
    expect(devices.filter((device) => device.isDefault)).toHaveLength(1);
  });

  it('出力デバイスの設定を保存する', async () => {
    const settings = await commands.getSettings();
    expect(settings.outputDeviceId).toBeNull();

    const [, device] = await commands.getOutputDevices();
    await commands.saveSettings({ ...settings, outputDeviceId: device.id });
    expect((await commands.getSettings()).outputDeviceId).toBe(device.id);

    await expect(commands.saveSettings({ ...settings, outputDeviceId: '' })).rejects.toMatchObject({
      code: 'VALIDATION'
    });
  });
});

describe('OSのNow Playing', () => {
  it('伝えた内容を保持し、nullで消す', async () => {
    const update = {
      trackId: mockTrackId(1),
      playing: true,
      position: 12,
      duration: 200,
      speed: 1
    };
    await commands.setNowPlaying(update);
    expect(backend.nowPlaying()).toEqual(update);

    await commands.setNowPlaying(null);
    expect(backend.nowPlaying()).toBeNull();
  });

  it('ライブラリにない曲はエラーにし、前の曲の情報を残さない', async () => {
    await commands.setNowPlaying({
      trackId: mockTrackId(1),
      playing: true,
      position: 0,
      duration: null,
      speed: 1
    });

    await expect(
      commands.setNowPlaying({
        trackId: '00000000-0000-4000-8000-00000000ffff',
        playing: true,
        position: 0,
        duration: null,
        speed: 1
      })
    ).rejects.toMatchObject({ code: 'NOT_FOUND' });
    expect(backend.nowPlaying()).toBeNull();

    await expect(
      commands.setNowPlaying({ trackId: 'x', playing: true, position: 0, duration: null, speed: 1 })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });
});

describe('再生状態の保存と復元', () => {
  const cursor = {
    volume: 0.4,
    shuffle: false,
    aiShuffle: false,
    repeat: 'all' as const,
    currentIndex: 1
  };

  it('保存していなければ、何も再生していない状態を返す', async () => {
    expect(await commands.getPlaybackState()).toEqual({
      volume: 1,
      shuffle: false,
      aiShuffle: false,
      repeat: 'off',
      queue: [],
      originalTrackIds: null,
      currentIndex: null
    });
  });

  it('保存したキューを曲の情報にして返し、キューを渡さない保存ではキューを保つ', async () => {
    const trackIds = [mockTrackId(3), mockTrackId(1), mockTrackId(2)];
    await commands.savePlaybackState(cursor, { trackIds, originalTrackIds: null });
    await commands.savePlaybackState({ ...cursor, currentIndex: 2, volume: 7 }, null);

    const state = await commands.getPlaybackState();

    expect(state.queue.map((track) => track.id)).toEqual(trackIds);
    expect(state.currentIndex).toBe(2);
    // 範囲外の音量は丸める
    expect(state.volume).toBe(1);
    expect(state.repeat).toBe('all');
  });

  it('ライブラリからなくなった曲・見つからない曲を除き、再生していた曲の位置を合わせる', async () => {
    const missing = (await commands.getAllTracks()).find((t) => t.isMissing)!;
    const trackIds = [mockTrackId(1), missing.id, mockTrackId(2), mockTrackId(3)];
    await commands.savePlaybackState(
      { ...cursor, shuffle: true, currentIndex: 2 },
      { trackIds, originalTrackIds: [...trackIds].reverse() }
    );
    await commands.deleteTracksCommand([mockTrackId(1)]);

    const state = await commands.getPlaybackState();

    expect(state.queue.map((track) => track.id)).toEqual([mockTrackId(2), mockTrackId(3)]);
    expect(state.originalTrackIds).toEqual([mockTrackId(3), mockTrackId(2)]);
    expect(state.currentIndex).toBe(0);
  });

  it('再生していた曲と後ろの曲がなくなっていたら、前に残っている最後の曲を指す', async () => {
    const trackIds = [mockTrackId(1), mockTrackId(2), mockTrackId(3)];
    await commands.savePlaybackState(
      { ...cursor, currentIndex: 1 },
      { trackIds, originalTrackIds: null }
    );
    await commands.deleteTracksCommand([mockTrackId(2), mockTrackId(3)]);

    const state = await commands.getPlaybackState();

    expect(state.queue.map((track) => track.id)).toEqual([mockTrackId(1)]);
    expect(state.currentIndex).toBe(0);
  });

  it('何も再生していなかったキューは、再生していた曲の位置をnullで返す', async () => {
    const trackIds = [mockTrackId(1), mockTrackId(2)];
    await commands.savePlaybackState(
      { ...cursor, currentIndex: null },
      { trackIds, originalTrackIds: null }
    );

    const state = await commands.getPlaybackState();

    expect(state.queue.map((track) => track.id)).toEqual(trackIds);
    expect(state.currentIndex).toBeNull();
  });

  it('保存先を渡すと、作り直した後も復元できる', async () => {
    const items = new Map<string, string>();
    const storage = {
      getItem: (key: string) => items.get(key) ?? null,
      setItem: (key: string, value: string) => void items.set(key, value)
    };
    const first = createMockBackend({ emit: () => {}, storage });
    await first.invoke('save_playback_state', {
      cursor,
      queue: { trackIds: [mockTrackId(1), mockTrackId(2)], originalTrackIds: null }
    });

    const second = createMockBackend({ emit: () => {}, storage });
    const state = (await second.invoke('get_playback_state')) as Awaited<
      ReturnType<typeof commands.getPlaybackState>
    >;

    expect(state.queue.map((track) => track.id)).toEqual([mockTrackId(1), mockTrackId(2)]);
    expect(state.currentIndex).toBe(1);
    expect(state.volume).toBe(0.4);
  });

  it('トラックIDの形式でない値は保存しない', async () => {
    await expect(
      commands.savePlaybackState(cursor, { trackIds: ['x'], originalTrackIds: null })
    ).rejects.toMatchObject({ code: 'VALIDATION' });
  });
});

describe('続きから再生する位置', () => {
  it('曲ごとに保存・消去でき、保存先を渡すと作り直した後も残る', async () => {
    const items = new Map<string, string>();
    const storage = {
      getItem: (key: string) => items.get(key) ?? null,
      setItem: (key: string, value: string) => void items.set(key, value)
    };
    const at = (n: number, position: number) => ({
      trackId: mockTrackId(n),
      position,
      listened: position
    });
    const first = createMockBackend({ emit: () => {}, storage });
    for (const position of [at(1, 100), at(2, 200), at(3, 300), at(1, 150)]) {
      await first.invoke('save_resume_position', { position });
    }
    await first.invoke('clear_resume_position', { trackId: mockTrackId(2) });

    const second = createMockBackend({ emit: () => {}, storage });
    await expect(second.invoke('get_resume_positions')).resolves.toEqual([at(3, 300), at(1, 150)]);
  });

  it('正しくない値は保存しない', async () => {
    const position = { trackId: mockTrackId(1), position: 10, listened: 10 };
    for (const invalid of [
      { ...position, trackId: 'x' },
      { ...position, position: -1 },
      { ...position, listened: Number.NaN }
    ]) {
      await expect(commands.saveResumePosition(invalid)).rejects.toMatchObject({
        code: 'VALIDATION'
      });
    }
    await expect(commands.getResumePositions()).resolves.toEqual([]);
  });
});

describe('イベント', () => {
  it('名前と内容は、bindings.tsのeventsの型で拘束する', () => {
    const emit: MockBackendOptions['emit'] = () => {};
    // @ts-expect-error bindings.tsにないイベント
    emit('unknownEvent', null);
    // @ts-expect-error 内容の項目が足りない
    emit('importProgress', { phase: 'reading' });
    // @ts-expect-error 内容のないイベントに、内容を渡す
    emit('libraryChanged', { changed: true });
    emit('libraryChanged', null);
    emit('libraryScanProgress', { current: 1, total: 2, currentFile: 'a.mp3' });
  });

  it('IPCで送る名前は、bindings.tsのeventsが購読する名前と同じ', async () => {
    // 購読のコールバックのIDを作るため、`crypto`も置く
    vi.stubGlobal('window', { crypto: globalThis.crypto });
    const listened: string[] = [];
    mockIPC((cmd, payload) => {
      if (cmd === 'plugin:event|listen') listened.push((payload as { event: string }).event);
      return 1;
    });
    const names = Object.keys(MOCK_EVENT_NAMES) as MockEventName[];
    expect(names.sort()).toEqual(Object.keys(bindingEvents).sort());
    for (const name of names) await bindingEvents[name].listen(() => {});

    expect(listened).toEqual(names.map((name) => MOCK_EVENT_NAMES[name]));
  });

  it('再スキャン・場所の付け替えは、読み込みの進み具合を送る', async () => {
    const { folders } = await commands.getLibraryFolders();
    const folder = folders.find((candidate) => candidate.exists && candidate.trackCount > 0)!;
    const progress = () =>
      events.filter((e) => e.event === 'library-scan-progress').map((e) => e.payload);

    await commands.rescanLibraryFolder(folder.id);

    const sent = progress() as { current: number; total: number; currentFile: string }[];
    expect(sent.length).toBeGreaterThan(0);
    expect(sent.map((p) => p.current)).toEqual(sent.map((_, index) => index + 1));
    expect(sent.every((p) => p.total === sent.length && p.currentFile !== '')).toBe(true);
  });
});
