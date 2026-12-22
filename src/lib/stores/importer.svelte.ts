/**
 * インポートの実行と、その状態（インポートダイアログが表示する）
 *
 * インポートの始め方は3つある。どれも同じダイアログに、進み具合と結果を表示する。
 *
 * - フォルダを選ぶ（`importFolder`。フォルダを選ぶダイアログは、Rust側が開く）
 * - ファイルを選ぶ（`importFiles`。ファイルを選ぶダイアログは、Rust側が開く）
 * - ウィンドウへドロップする（`importDropped`。パスはRust側が読む。ADR-050）
 *
 * 取り込む曲を音楽フォルダへコピーする設定で、ライブラリフォルダの外のフォルダを取り込む時は、
 * Rust側が取り込まずに預かる（`chooseFolderMode`）。ダイアログが、参照するかコピーするかを選ばせ、
 * 選んだら`importPending`、やめたら`reset`で預かったものを手放す（ADR-069）。
 *
 * ライブラリが空の画面で音楽フォルダを選んだ時（`setMusicFolder`）も、中の曲の読み込みを、
 * 同じダイアログに表示する。
 *
 * 曲の一覧の更新は、Rust側の通知（`LibraryChanged`）で行う（レイアウトが受け取る）。
 *
 * インポートは、ダイアログを閉じても続く（`continueInBackground`。閉じている間は、進み具合が届いても
 * ダイアログを開かない）。終わった時にダイアログが閉じていれば、結果を通知で知らせる（読めなかった
 * ファイル・コピーしなかった曲がある時は、一覧を読めるよう、ダイアログを開いて結果を出す）。フォルダ・
 * ファイルを選ぶ・ドロップで始めたインポートは、途中で中止できる（`cancel`。それまでに取り込んだ曲は残る）。
 */
import { commands, events } from '#lib/bindings.js';
import type {
  DuplicateAction,
  FolderImportMode,
  ImportOutcome,
  ImportPhase,
  ImportResult,
  MusicFolderSource,
  PendingFolderImport
} from '#lib/types/models.js';
import { formatFileSize } from '#lib/utils/format.js';
import { cancelMusicFolderChange } from '#lib/queries/musicFolder.js';
import { musicFolderMessage } from '#lib/utils/musicFolder.js';
import { showSuccess, showWarning, toErrorMessage } from './error.svelte.js';
import { ui } from './ui.svelte.js';
import { m } from '#lib/i18n/i18n.svelte.js';
import { progressPercent } from '#lib/utils/progress.js';

class Importer {
  /** 登録済みのファイルの扱い（フォルダ・ファイルを選ぶインポートで使う） */
  duplicateAction = $state<DuplicateAction>('Skip');
  isImporting = $state(false);
  /** 進み具合の段階（読む・音楽フォルダへコピーする） */
  phase = $state<ImportPhase>('reading');
  /** 進み具合（0〜100。段階ごとに、0から数え直す） */
  progress = $state(0);
  /** 読んでいるファイルの名前 */
  currentFile = $state('');
  totalFiles = $state(0);
  processedFiles = $state(0);
  /** 終わったインポートの結果（まだ・失敗した場合はnull） */
  result = $state.raw<ImportResult | null>(null);
  /** 参照するかコピーするかを選ぶ、取り込むフォルダ（Rust側が預かっている。なければnull） */
  pending = $state.raw<PendingFolderImport | null>(null);
  errorMessage = $state('');
  /** 実行中のインポートを、中止できるか（音楽フォルダを選んだ時の読み込みは、中止できない） */
  canCancel = $state(false);
  /** 中止を頼んでから、止まるまでの間 */
  isCancelling = $state(false);
  /** インポート中に、利用者がダイアログを閉じたか（進み具合が届いても、ダイアログを開かない） */
  inBackground = $state(false);

  /**
   * フォルダを選ぶダイアログを開き、選んだフォルダをインポートする（選ばずに閉じたら、何もしない）
   *
   * インポートダイアログから始める（ダイアログは開いたまま、進み具合と結果を表示する）。
   */
  importFolder(): Promise<void> {
    return this.run(async () => this.toResult(await commands.importFolder(this.duplicateAction)), {
      cancellable: true
    });
  }

  /**
   * ファイルを選ぶダイアログを開き、選んだファイルをインポートする（選ばずに閉じたら、何もしない）
   *
   * インポートダイアログは、ファイルを選んでインポートが始まってから開く（メニューから始めて、
   * 選ばずに閉じた場合に、ダイアログだけが残らないようにする）。
   */
  importFiles(): Promise<void> {
    return this.run(async () => this.toResult(await commands.importFiles(this.duplicateAction)), {
      showDialogWhenStarted: true,
      cancellable: true
    });
  }

  /**
   * ウィンドウへドロップされたファイル・フォルダをインポートする
   * @param names - ドロップされたものの名前（パスは、Rust側がOSから読む）
   */
  importDropped(names: string[]): Promise<void> {
    return this.run(async () => this.toResult(await commands.importDroppedFiles(names)), {
      cancellable: true
    });
  }

  /**
   * 預かっているフォルダ（`pending`）を、選んだ方法で取り込む
   *
   * 音楽フォルダへコピーできなかった場合（音楽フォルダが見つからない・空き容量が足りない）は、
   * Rust側が預かったままにするため、`pending`も残す（参照して取り込むこともできる）。
   */
  importPending(mode: FolderImportMode): Promise<void> {
    if (!this.pending) return Promise.resolve();
    return this.run(
      async () => {
        let outcome: ImportOutcome;
        try {
          outcome = await commands.importPendingFolders(mode, this.duplicateAction);
        } catch (error) {
          // 預かっているものがなくなった（取り込めない）
          this.pending = null;
          throw error;
        }
        return this.toResult(outcome);
      },
      { cancellable: true }
    );
  }

  /**
   * 実行中のインポートを中止する（次の曲の前で止まる。それまでに取り込んだ曲は残る）
   *
   * 止まると、インポートの結果（`cancelled`がtrue）が届く。
   */
  async cancel(): Promise<void> {
    if (!this.isImporting || !this.canCancel || this.isCancelling) return;
    this.isCancelling = true;
    try {
      await commands.cancelImport();
    } catch (error) {
      console.error('Failed to cancel the import:', error);
      this.isCancelling = false;
    }
  }

  /** インポートを続けたまま、ダイアログを閉じる（終わったら、結果を通知で知らせる） */
  continueInBackground(): void {
    if (!this.isImporting) return;
    this.inBackground = true;
    ui.isImportDialogOpen = false;
  }

  /**
   * 音楽フォルダを選び、中の曲を読み込む（ライブラリが空の画面から始める）
   *
   * フォルダは、既定のフォルダか、Rust側が開くダイアログで選ぶ。曲があれば、インポート
   * ダイアログに進み具合と結果を表示する。どの場合も、音楽フォルダにしたことをトーストで知らせる
   * （空のフォルダでは、ダイアログを開かない）。ライブラリの置き換えの確認（ADR-086）は、設定の
   * 「ライブラリ」でだけ行う。この画面はライブラリが空の時に出るため、外す曲は普通はないが、
   * 確認を求められた場合は、預けたフォルダを手放して、設定で変えるよう知らせる。
   */
  setMusicFolder(source: MusicFolderSource): Promise<void> {
    return this.run(
      async () => {
        const change = await commands.setMusicFolder(source);
        if (!change) return null;
        if (change.kind === 'confirmReplace') {
          cancelMusicFolderChange();
          showWarning(m.musicFolder.replaceFromSettings);
          return null;
        }
        showSuccess(musicFolderMessage(change));
        // 曲を読み込んだ（読めなかったファイルがあった）場合だけ、結果をダイアログに出す
        const imported = change.imported;
        return imported && imported.importedCount + imported.relinkedCount + imported.errorCount > 0
          ? imported
          : null;
      },
      { showDialogWhenStarted: true }
    );
  }

  /**
   * 表示を、インポートを始める前の状態に戻す（インポート中は何もしない）
   *
   * 預かっているフォルダがあれば、取り込みをやめる（Rust側も手放す）。
   */
  reset(): void {
    if (this.isImporting) return;
    if (this.pending) {
      this.pending = null;
      commands.cancelPendingImport().catch((error: unknown) => {
        console.error('Failed to cancel the pending folder import:', error);
      });
    }
    this.duplicateAction = 'Skip';
    this.phase = 'reading';
    this.progress = 0;
    this.currentFile = '';
    this.totalFiles = 0;
    this.processedFiles = 0;
    this.result = null;
    this.errorMessage = '';
  }

  /**
   * 取り込みを始めた結果を、ダイアログに出すものにする
   *
   * - 取り込んだ: 結果を返す（預かっていたフォルダは、なくなる）
   * - フォルダの取り込み方を選ぶ: 預かったフォルダを`pending`に持ち、nullを返す
   * - 音楽フォルダへコピーできない: 理由を投げる（エラーとして出す）
   * @param outcome - 結果（選ばずに閉じた場合はnull）
   */
  private toResult(outcome: ImportOutcome | null): ImportResult | null {
    if (!outcome) return null;
    switch (outcome.kind) {
      case 'imported':
        this.pending = null;
        return outcome.result;
      case 'chooseFolderMode':
        this.pending = outcome.pending;
        ui.isImportDialogOpen = true;
        return null;
      case 'musicFolderMissing':
        throw new Error(m.importDialog.musicFolderMissing(outcome.path));
      case 'notEnoughSpace':
        throw new Error(
          m.importDialog.notEnoughSpace(
            formatFileSize(outcome.requiredBytes),
            formatFileSize(outcome.freeBytes)
          )
        );
    }
  }

  /**
   * インポートを実行し、進み具合と結果をダイアログに表示する
   * @param start - インポートを始める関数（nullを返したら、取り消されたものとして扱う）
   * @param options.showDialogWhenStarted - ダイアログを、最初の進み具合か結果が届いてから開くか
   *   （しない場合は、すぐに開く）
   * @param options.cancellable - 途中で中止できるか（Rust側が`cancel_import`で止められる取り込み）
   */
  private async run(
    start: () => Promise<ImportResult | null>,
    options: { showDialogWhenStarted?: boolean; cancellable?: boolean } = {}
  ): Promise<void> {
    // インポートは、同時に1つだけ。実行中に次を始めようとした時は、黙って捨てずに知らせ、
    // 実行中のインポートのダイアログを出す
    if (this.isImporting) {
      this.inBackground = false;
      ui.isImportDialogOpen = true;
      showWarning(m.importDialog.alreadyImporting);
      return;
    }
    // 利用者がダイアログを閉じている間（`inBackground`）は、進み具合が届いても開かない
    const showDialog = () => {
      if (!this.inBackground) ui.isImportDialogOpen = true;
    };
    this.inBackground = false;
    this.isCancelling = false;
    this.canCancel = options.cancellable ?? false;
    if (!options.showDialogWhenStarted) showDialog();
    this.isImporting = true;
    this.phase = 'reading';
    this.progress = 0;
    this.currentFile = '';
    this.totalFiles = 0;
    this.processedFiles = 0;
    this.errorMessage = '';
    this.result = null;

    let unlisten: (() => void) | null = null;
    try {
      unlisten = await events.importProgress.listen((event) => {
        const { phase, current, total, currentFile } = event.payload;
        this.phase = phase;
        this.processedFiles = current;
        this.totalFiles = total;
        this.currentFile = currentFile;
        this.progress = progressPercent(current, total);
        showDialog();
      });

      const result = await start();
      if (result) {
        this.progress = 100;
        this.finish(result);
      } else {
        this.progress = 0;
      }
    } catch (error) {
      console.error('Import failed:', error);
      this.errorMessage = m.importDialog.importFailed(toErrorMessage(error));
      this.progress = 0;
      // 失敗は、ダイアログを閉じていても、開いて知らせる
      this.inBackground = false;
      showDialog();
    } finally {
      this.isImporting = false;
      this.isCancelling = false;
      this.canCancel = false;
      unlisten?.();
    }
  }

  /**
   * 終わったインポートの結果を出す
   *
   * ダイアログが開いていれば、ダイアログに出す。閉じていれば（バックグラウンドで続けた）、通知で知らせて、
   * 表示を始める前の状態に戻す。読めなかったファイル・コピーしなかった曲がある時は、一覧を読めるよう、
   * ダイアログを開いて出す。
   */
  private finish(result: ImportResult): void {
    const needsDialog = result.errorCount > 0 || result.notCopied.length > 0;
    if (!this.inBackground || ui.isImportDialogOpen || needsDialog) {
      this.inBackground = false;
      this.result = result;
      ui.isImportDialogOpen = true;
      return;
    }
    const count = result.importedCount + result.relinkedCount;
    if (result.cancelled) showWarning(m.importDialog.backgroundCancelled(count));
    else showSuccess(m.importDialog.backgroundDone(count));
    this.inBackground = false;
  }
}

export const importer = new Importer();
