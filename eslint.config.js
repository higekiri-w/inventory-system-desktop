// @ts-check
import js from "@eslint/js";
import tseslint from "typescript-eslint";
import react from "eslint-plugin-react";
import reactHooks from "eslint-plugin-react-hooks";
import jsxA11y from "eslint-plugin-jsx-a11y";
import prettier from "eslint-config-prettier";
import globals from "globals";

/** AST の形を断る、小さい規則を作る */
const ban = (message, selectors) => ({
  create: (context) =>
    Object.fromEntries(
      selectors.map((selector) => [
        selector,
        (node) => {
          context.report({ node, message });
        },
      ]),
    ),
});
/** 画面に出る字のどこかに pattern が在る所 */
const text = (pattern) => [
  `Literal[value=${pattern}]`,
  `TemplateElement[value.cooked=${pattern}]`,
  `JSXText[value=${pattern}]`,
];
const debt = {
  rules: {
    words: ban("画面に出す文は src/ui/words.ts に置き、名で呼ぶ（D-253）", text("/。/")),
    terms: ban(
      "画面では使わない言葉。定番の言い方に替える（例: 確認してください・再接続・取り込めません・応答がありません。D-253）",
      text("/確かめ(て|る|ら)|つなが(ら|り|っ)|つなぎ直|読めません|返事がありません/"),
    ),
  },
};

export default tseslint.config(
  {
    ignores: [
      "dist/**",
      "node_modules/**",
      "src-tauri/**",
      "src/lib/bindings.ts",
      // 下絵・検査の写し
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
  // 画面の code の決まり（D-253・D-254）。前から在る超過は eslint-suppressions.json が file ごとに数を持ち、増やせない
  {
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/ui/check/**"],
    linterOptions: { noInlineConfig: true },
    plugins: { debt },
    rules: {
      "debt/words": "error",
      "debt/terms": "error",
      "react/forbid-elements": [
        "error",
        { forbid: [{ element: "button", message: "src/ui/parts.tsx の部品を使う（D-253）" }] },
      ],
      complexity: ["error", 15],
      "max-lines-per-function": ["error", { max: 50, IIFEs: true }],
      "max-lines": ["error", 800],
      "max-depth": ["error", 3],
      "max-params": ["error", 4],
    },
  },
  { files: ["src/ui/words.ts"], rules: { "debt/words": "off", "max-lines": "off" } },
  { files: ["src/ui/parts.tsx"], rules: { "react/forbid-elements": "off" } },
  prettier,
);
