// @ts-check
import js from "@eslint/js";
import tseslint from "typescript-eslint";
import react from "eslint-plugin-react";
import reactHooks from "eslint-plugin-react-hooks";
import jsxA11y from "eslint-plugin-jsx-a11y";
import prettier from "eslint-config-prettier";
import globals from "globals";

export default tseslint.config(
  {
    ignores: [
      "dist/**",
      "node_modules/**",
      "src-tauri/**",
      "src/lib/bindings.ts",
      // 下絵を機械で分けたままの所と、下絵・検査の写し
      "src/ui/legacy/**",
      "src/ui/check/mock/**",
      // .agents/ と .claude/ はハーネス内部運用（.prettierignore と揃える）
      ".agents/**",
      ".claude/**",
      // .local/ は owner の手元だけの file（.gitignore 済み）。flat config は .gitignore を読まないので明記する（prettier は .gitignore を読む）
      ".local/**",
    ],
  },
  // Type-aware linting は TS ファイル限定（JS には適用しない）
  {
    files: ["**/*.{ts,tsx}"],
    extends: [
      js.configs.recommended,
      ...tseslint.configs.strictTypeChecked,
      ...tseslint.configs.stylisticTypeChecked,
    ],
    languageOptions: {
      parserOptions: {
        project: ["./tsconfig.json", "./tsconfig.node.json"],
        tsconfigRootDir: import.meta.dirname,
      },
      globals: { ...globals.browser },
    },
    plugins: { react, "react-hooks": reactHooks, "jsx-a11y": jsxA11y },
    settings: { react: { version: "detect" } },
    rules: {
      ...react.configs.flat.recommended.rules,
      ...react.configs.flat["jsx-runtime"].rules,
      "react-hooks/rules-of-hooks": "error",
      "react-hooks/exhaustive-deps": "warn",
      "react-hooks/refs": "error",
      ...jsxA11y.flatConfigs.recommended.rules,
    },
  },
  // JS ファイル（eslint.config.js など）は type-aware ルール無効
  {
    files: ["**/*.{js,mjs,cjs}"],
    extends: [js.configs.recommended, tseslint.configs.disableTypeChecked],
    languageOptions: { globals: { ...globals.node } },
  },
  // vite.config.ts は Node globals も必要
  {
    files: ["vite.config.ts"],
    languageOptions: { globals: { ...globals.node } },
  },
  // 下絵の文は、数をそのまま文に入れ、全角の空白で区切る
  {
    files: ["src/ui/**/*.{ts,tsx}"],
    rules: {
      "no-irregular-whitespace": ["error", { skipTemplates: true, skipJSXText: true }],
      "@typescript-eslint/restrict-template-expressions": ["error", { allowNumber: true }],
    },
  },
  prettier,
);
