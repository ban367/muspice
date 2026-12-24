import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import { defineConfig } from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';

// 共有する状態はRunes（*.svelte.tsの$state）で書く。svelte/storeは使わない
// （規約はdocs/design/implementation.mdの「共有する状態」）
const NO_SVELTE_STORE = {
  name: 'svelte/store',
  message: '共有する状態は *.svelte.ts の $state で実装してください（svelte/store は使わない）。'
};

// ファイル・フォルダを選ぶダイアログはRust側のコマンドが開き、WebViewはパスを受け取らない
// （ADR-065）。capabilityでもdialogプラグインのopen・saveを許可していない
const NO_FILE_DIALOG = {
  name: '@tauri-apps/plugin-dialog',
  importNames: ['open', 'save'],
  message:
    'ファイル・フォルダを選ぶダイアログは、Rust側のコマンドで開いてください（WebViewからパスを渡さない）。'
};

// window.confirmはdialogプラグインにより非同期関数へ置き換えられており、
// 同期的に呼ぶと戻り値のPromiseが常にtrue扱いになる
const NO_BLOCKING_DIALOGS = [
  {
    name: 'confirm',
    message: '#lib/utils/dialog.svelte.js の confirmDestructive を await して使用してください。'
  },
  {
    // macOSのWebView（wry）はwindow.promptを実装しておらず、常にnullを返す
    name: 'prompt',
    message: '#lib/utils/dialog.svelte.js の promptText を await して使用してください。'
  },
  {
    // 結果の通知は、ほかの操作と同じくトーストで出す（alertは操作を止めるダイアログになる）
    name: 'alert',
    message:
      '#lib/stores/error.svelte.js の showSuccess / showWarning（トースト）を使用してください。'
  }
];

// localStorageは、#lib/utils/storage の関数で読み書きする（キーを1か所に置き、使えない時の
// 例外を外へ出さない。ADR-162）
const NO_DIRECT_LOCAL_STORAGE = {
  name: 'localStorage',
  message:
    '#lib/utils/storage.js の readStoredText / readStoredJson / writeStoredText / writeStoredJson を使用してください（キーは STORAGE_KEYS に足す）。'
};

export default defineConfig(
  {
    ignores: [
      'build/**',
      '.svelte-kit/**',
      'node_modules/**',
      'src-tauri/target/**',
      // tauri-spectaによる生成物
      'src/lib/bindings.ts'
    ]
  },
  js.configs.recommended,
  ts.configs.recommended,
  svelte.configs.recommended,
  prettier,
  svelte.configs.prettier,
  {
    languageOptions: {
      globals: {
        ...globals.browser
      }
    },
    rules: {
      '@typescript-eslint/no-unused-vars': [
        'warn',
        {
          argsIgnorePattern: '^_',
          varsIgnorePattern: '^_'
        }
      ],
      '@typescript-eslint/no-explicit-any': 'warn',
      // window.confirmはdialogプラグインにより非同期関数へ置き換えられており、
      // 同期的に呼ぶと戻り値のPromiseが常にtrue扱いになる
      'no-restricted-globals': ['error', ...NO_BLOCKING_DIALOGS],
      'no-restricted-imports': ['error', { paths: [NO_SVELTE_STORE, NO_FILE_DIALOG] }]
    }
  },
  {
    // アプリのコードは、localStorageを直に使わない（読み書きの関数・テスト・ブラウザ確認用のモックは除く）
    files: ['src/**/*.ts', 'src/**/*.svelte'],
    ignores: ['src/lib/utils/storage.ts', 'src/**/*.test.ts', 'src/lib/mocks/**'],
    rules: {
      // ルールの設定は上書きされるため、全体の制限もここに含める
      'no-restricted-globals': ['error', ...NO_BLOCKING_DIALOGS, NO_DIRECT_LOCAL_STORAGE]
    }
  },
  {
    // 設定ファイル（vite.config.js・eslint.config.js）と、ビルドで使うスクリプトはNode.jsで動く
    files: ['*.config.js', 'scripts/**/*.mjs'],
    languageOptions: {
      globals: {
        ...globals.node
      }
    }
  },
  {
    // コンポーネント・ページからコマンドを直接呼ばない。キャッシュの無効化とエラー通知を
    // #lib/queries に集約するため（型・eventsのimportは許可する）
    files: ['src/lib/components/**/*.svelte', 'src/routes/**/*.svelte', 'src/routes/**/*.ts'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [
            // ルールの設定は上書きされるため、全体の制限もここに含める
            NO_SVELTE_STORE,
            NO_FILE_DIALOG,
            {
              name: '#lib/bindings.js',
              importNames: ['commands'],
              message: '#lib/queries のクエリ・ミューテーションを経由して呼び出してください。'
            }
          ]
        }
      ]
    }
  },
  {
    // 型を使うルール（アプリのコードだけ。型の情報を読むため、lintが少し遅くなる）
    files: ['src/**/*.ts', 'src/**/*.svelte'],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname
      }
    },
    rules: {
      // 待たないPromiseは、失敗が黙って消える（未処理の拒否になる）。待つか、結果を使わないことを
      // `void`で書く（失敗を自分でトーストにする関数・ミューテーションに限る）
      '@typescript-eslint/no-floating-promises': 'error',
      // Promiseを返す関数を、戻り値を見ない所（イベントの属性など）に、そのまま渡さない
      '@typescript-eslint/no-misused-promises': 'error'
    }
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
    languageOptions: {
      parserOptions: {
        parser: ts.parser,
        extraFileExtensions: ['.svelte']
      }
    },
    rules: {
      // TypeScriptの型検査と重複するコアルールを無効化する（typescript-eslint推奨）
      // no-undefは型名を、no-unused-varsはコールバック型の引数名を誤検出する
      'no-undef': 'off',
      'no-unused-vars': 'off',
      'svelte/no-unused-svelte-ignore': 'warn'
    }
  }
);
