> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、[ui-task-specs.md §UI-shortcuts](../architecture/ui-task-specs.md)（タスク要求）、[UI_TECH_STACK.md §5.2](../UI_TECH_STACK.md)（ショートカット仕様 SSOT）、[2026-05-12-phase-2-ui-shortcuts.md](../archive/plans/2026-05-12-phase-2-ui-shortcuts.md)（実装プラン、本書の判断根拠）

## 54. UI-shortcuts: ショートカット一覧ダイアログ

### 本書のテンプレ判定（業務ロジックあり版、共通 6 項目）

UI 層の関数設計書には、業務ロジックの有無で使い分ける 2 段階のテンプレがある（`memory/frontend-function-design-granularity.md`）。これに従い、UI-shortcuts は**業務ロジックあり版**と判定する。

**判定根拠**:

- CMD 呼び出し: 0 件。純フロントエンドで、IO / CMD / BIZ 層に触らず、Tauri ネイティブ API も使わない。
- 入力バリデーション: なし。キー入力を検知するだけで、フォームが無い。
- 画面内部 state 駆動のフロー分岐: あり。open state のトグル、Ctrl+/ の keydown の判定、input/textarea/contenteditable に focus があるときの除外、IME composition 中の除外、Esc で閉じる動作の Radix への委譲がある。

以上から、**業務ロジックあり版**とする。判定の決め手は、state 駆動の分岐だ。章の構成は、共通 6 項目（コンポーネント構成 / React State / 外部依存 / 利用者操作フロー / エラー表示 / ローディング表示）に、キーボード処理仕様・備考・非目的と、更新履歴を足した 10 章だ。

| 種別 | 該当 UI |
|---|---|
| 業務ロジックあり版 | UI-00 / UI-shortcuts（本書）/ UI-01a/b/c / UI-02〜10 / UI-13 |
| 業務ロジックなし版 | UI-12（[52-ui-shared-layout.md](52-ui-shared-layout.md)） |

UI-00 ([53-ui-home.md](53-ui-home.md)) は、「業務ロジックあり版 + CMD 呼び出しあり (4 useQuery)」を初めて適用した例だった。これに対し、本書は「業務ロジックあり版 + CMD 呼び出し 0 件 (state 駆動分岐のみ)」のパターンを初めて適用した例だ。本書では §54.3 を 1 行で済ませ、その代わりに §54.7 のキーボード処理仕様で、純フロントエンドの細部を詰める。

---

### 54.1 コンポーネント構成

| ファイル | 責務 |
|---|---|
| `src/features/shortcuts/types.ts` | `Shortcut` / `ShortcutCategory` 型定義 |
| `src/features/shortcuts/data.ts` | `SHORTCUTS` 定数（1 件、`as const`）。SSOT。各画面 PR でこの配列に追記して拡張 |
| `src/features/shortcuts/hooks/useShortcutsDialog.ts` | `useState<boolean>` + `useEffect` で global keydown listen + IME 除外 + input 除外 + `preventDefault` + cleanup |
| `src/features/shortcuts/components/ShortcutKeys.tsx` | `keys: readonly string[]` → `<kbd>Ctrl</kbd>+<kbd>/</kbd>` 描画。`+` は `aria-hidden` |
| `src/features/shortcuts/components/ShortcutsTable.tsx` | 1 section 分の `<table>`（shadcn `<Table>` 流用）。tr × N、td (kbd) + td (description)。空配列時は `<p>` で「現在のページに固有のショートカットはありません」表示 |
| `src/features/shortcuts/ShortcutsDialog.tsx` | Dialog + DialogContent + DialogHeader (Title + Description) + ScrollArea + 「グローバル」/「このページ」2 section + Footer。`useShortcutsDialog` を直接呼ばず、props で `open` / `onOpenChange` を受け取る純表示コンポーネント |
| `src/features/shortcuts/index.ts` | barrel export (`ShortcutsDialog`, `useShortcutsDialog`) |

**接続点**:

- `src/components/layout/RootLayout.tsx` の中で `useShortcutsDialog()` を呼び、戻り値の `open` / `setOpen` を `<ShortcutsDialog open={open} onOpenChange={setOpen} />` に渡す。
- マウントする位置は `<TooltipProvider>` の直下で、`<Toaster />` と並べる（どちらも Provider 層に置く）。
- Provider 層に置く理由は 2 つある。1 つは、React.StrictMode の double mount でも、global keydown listener の cleanup が 1 度だけ動くことを確認できることだ。もう 1 つは、Radix Dialog は Portal で DOM の末尾に注入されるので、Sidebar / Main の grid layout に影響しないことだ。
- hook と Dialog コンポーネントは、分けて呼び分ける。hook は state と listener を受け持ち、Dialog は表示だけを受け持つ。分けるのは、テストしやすくするためだ (Phase 1 の 7-7 で Vitest に着手した後は、Dialog だけの rendering test と、hook だけの state transition test を分けて書ける)。

---

### 54.2 React State

UI-shortcuts が持つ state は、`useShortcutsDialog` の内部の `useState<boolean>(false)` だけだ。Zustand 等のグローバル state は使わない（UI_TECH_STACK §2.6 を維持する）。

#### `useShortcutsDialog` の戻り値

```ts
function useShortcutsDialog(): { open: boolean; setOpen: (v: boolean) => void }
```

| キー | 型 | 用途 |
|---|---|---|
| `open` | `boolean` | Dialog の表示状態 |
| `setOpen` | `(v: boolean) => void` | Dialog 外部からの開閉制御。Radix Dialog の `onOpenChange` 引数として渡し、Esc / オーバーレイクリック / × ボタンからの閉じる動作を吸収する |

#### 派生値（`ShortcutsDialog` 内で計算）

| 派生値 | 計算 | 計算箇所 |
|---|---|---|
| `globalShortcuts` | `SHORTCUTS.filter(s => s.category === "global")` | `ShortcutsDialog.tsx` 内、render 時に直接計算（純配列フィルタ、`useMemo` 不要） |
| `screenShortcuts` | `SHORTCUTS.filter(s => s.category === "screen")` | 同上 |

`SHORTCUTS` は、本 PR では 1 件だけだ。各画面 PR で追記しても、20-30 件の規模に収まる想定だ。`useMemo` のオーバーヘッドが派生の計算のコストを上回るので、`filter` を直に書けば足りる。

#### state を `useShortcutsDialog` 内に閉じ込める根拠

global keydown listener と open state を、同じ hook の中で管理する。こうすると、RootLayout 側の責務を「Provider mount + hook 呼び出し + Dialog mount」の 3 行に留められる。Dialog の `open` / `onOpenChange` の props の経路は、Radix の標準パターンを踏襲する。

---

### 54.3 外部依存（CMD / Tauri API）

該当なし。本機能は純フロントエンドで、IO / CMD / BIZ 層に触らない。Tauri ネイティブ API も使わない（`getCurrentWindow().setTitle()` 等を併用する必要は無く、Dialog の DOM 操作だけで完結する）。

本書の §54.5 / §54.6 が「該当なし」で済む根拠も、ここにある。CMD 呼び出しが無いので、CMD エラーの経路は存在しない。また、非同期のロードが無いので、Skeleton も要らない。

---

### 54.4 利用者操作フロー

[ui-task-specs.md §UI-shortcuts](../architecture/ui-task-specs.md) にある業務的な概要は、本書では重複させない。本書は、実装の詳細に寄せた内容に限る（`memory/frontend-function-design-granularity.md` の規定）。

**起動 / ホーム復帰時**:

1. `<RootLayout />` が mount されると、`useShortcutsDialog()` が `open=false` の初期 state を作り、global keydown listener を登録する。
2. Dialog は `open=false` なので、DOM 上では Portal の中に挿入されていない。

**Ctrl+/ 押下（Dialog 閉時）**:

3. listener が keydown を受け取り、IME の除外、input の除外、Modifier の判定（`ctrlKey && key === "/"`）の順に進む。Modifier の判定が true なら、`event.preventDefault()` を呼び、`setOpen(true)` にする。
4. Radix Dialog が、Portal に DialogOverlay と DialogContent をマウントし、最初の focusable 要素に focus を移す。最初の focusable 要素は、× ボタンか DialogTitle 自身のどちらかで、Radix が自動で判定する。
5. `<DialogTitle>` の "ショートカット一覧" と、`<DialogDescription>` の "押せるキー組合せの一覧" を表示する。
6. 「グローバル」section に Ctrl+/ の行を 1 件表示し、「このページ」section に「現在のページに固有のショートカットはありません」のメッセージを表示する。

**Dialog 開時の追加操作**:

7. **Ctrl+/ 再押下** → listener が同じ判定の経路を通って `setOpen(false)` にし、Radix Dialog が Portal から unmount する（トグル動作）。
8. **Esc 押下** → Radix Dialog の標準の動作で `onOpenChange(false)` が呼ばれ、`setOpen(false)` になって閉じる。
9. **オーバーレイクリック** → Esc と同じ経路で閉じる。
10. **右上 × ボタンクリック** → `<DialogContent showCloseButton={true}>` の既定で挿入される閉じるボタン（`src/components/ui/dialog.tsx` の `DialogContent` の `showCloseButton` の `DialogPrimitive.Close`）で閉じる。
11. **Tab / Shift+Tab** → Radix の focus trap により、Dialog の中を順に / 逆順に移動する。Dialog の外には出ない。

**除外パターン（§54.7 詳細）**:

12. input / textarea / contenteditable に focus がある間の Ctrl+/ → handler の中で `event.target` を判定して無視する（フォームへの入力中の誤発火を防ぎ、Phase 3 の検索画面で被弾するのを予防する）。
13. IME composition 中の Ctrl+/ → `event.isComposing === true || event.keyCode === 229` で除外する（日本語の入力中の誤発火を防ぐ）。

---

### 54.5 エラー表示

該当なし。本機能はネットワーク / DB アクセスを行わないので、CMD エラーを経由するエラー表示は発生しない。Sonner Toast を発火させる経路も無い。

`SHORTCUTS.length === 0` のエッジケースは、本 PR では発生しない（global.show-shortcuts の 1 件が常に存在する）。それでも、`ShortcutsTable` には、空配列のときに「現在のページに固有のショートカットはありません」を返す分岐を設計として入れ、将来の各画面の追加に備える（§54.1 / §54.4 ステップ 6）。

---

### 54.6 ローディング表示

該当なし。`SHORTCUTS` は静的な const 配列で、非同期のロードを伴わない。shadcn の `<Skeleton>` も `<Spinner>` も使わない。

---

### 54.7 キーボード処理仕様

`useShortcutsDialog` の `useEffect` の中で `window.addEventListener("keydown", handler)` を登録し、cleanup で `removeEventListener` する。これは、React.StrictMode の double mount でも cleanup が機能する標準パターンだ（`src/features/home/hooks/useYesterdayDate.ts` の Visibility listener の規範に沿う）。

```ts
useEffect(() => {
  const handler = (event: KeyboardEvent) => {
    // §54.7 除外条件（優先順位）に従う
    // 1. IME composition 中 → 除外
    if (event.isComposing || event.keyCode === 229) return;
    // 2. input / textarea / contenteditable focus 中 → 除外
    if (isEditableTarget(event.target)) return;
    // 3. Ctrl+/ 以外 → スキップ
    if (!event.ctrlKey || event.key !== "/") return;

    event.preventDefault();
    // 4. 長押し連続発火 → preventDefault は毎回呼ぶが toggle は 1 keypress 1 回に限定
    if (event.repeat) return;
    setOpen((prev) => !prev);
  };
  window.addEventListener("keydown", handler);
  return () => window.removeEventListener("keydown", handler);
}, []);
```

#### Modifier キー検出

- `event.ctrlKey === true && event.key === "/"` で Ctrl+/ を検知する。
- Mac の Cmd+/（`event.metaKey`）には、本 PR では対応しない（Windows 専用で配布する方針。CLAUDE.md / [DEV_SETUP_CHECKLIST §1.4](../DEV_SETUP_CHECKLIST.md)）。将来、Mac 配布の要件が確定したときは、次の 2 箇所を広げれば導入できる。`data.ts` に `macKeys?: readonly string[]` を足すことと、`ShortcutKeys` の描画の分岐を広げることだ。

#### 除外条件（優先順位）

handler の中で次を順に評価し、どれかが true なら、何もせずに return する。

1. **IME composition 中** — `event.isComposing === true || event.keyCode === 229`。日本語の入力中（商品名 / 取引先名 / 検索ボックス等）に、Ctrl+/ で誤って発火するのを防ぐ。`memory/feedback-ime-composition-keydown-exclusion.md` は、「日本語業務アプリの global keydown は本条件を最優先除外」と規定している。Phase 3 の検索画面（UI-01a / UI-06a）以降では確実に被弾するので、本 PR で先回りして対応する。`memory/tauri2-linux-ime-limitation.md` の IME の制約の教訓とも整合する。
2. **input / textarea / contenteditable focus 中** — `event.target instanceof HTMLInputElement` / `HTMLTextAreaElement` / `[contenteditable="true"]` のどれかなら除外する。Phase 3 以降の検索フォーム / 数量入力フォームで問題になる想定なので、本 PR で先回りする。判定は、純関数 `isEditableTarget(target: EventTarget | null): boolean` に切り出せる（Phase 1 の 7-7 で Vitest に着手した後に、unit test を追加できる）。
3. **Ctrl+/ 以外** — `event.ctrlKey !== true || event.key !== "/"` ならスキップする。

#### preventDefault / stopPropagation の方針

- `event.preventDefault()` を呼ぶ — ブラウザの既定のキーバインド（Firefox の Quick Find 等）との衝突を抑えるためだ。
- `event.stopPropagation()` は呼ばない — Phase 3 では、UI-02 入庫記録画面のバーコードスキャナが keypress を listen する予定だ。そこで、他の listener との衝突を起こさない方針をとる。バーコードは数字と Enter の入力なので、Ctrl+/ とは衝突せず、実害は無い。それでも、念のため propagation は止めない。

#### 長押し連続発火の抑止（`event.repeat`）

- `event.preventDefault()` を呼んだ**後**に、`event.repeat === true` なら早期に return する。順序は `preventDefault()` → `if (event.repeat) return;` → `setOpen(...)` で固定する。
- 根拠: `Ctrl+/` を長押しすると、OS の key repeat により、listener が秒間数十回発火する。すると `setOpen((prev) => !prev)` が続けて呼ばれ、ダイアログの開閉が暴れて、最終状態が不定になる。そこで、`preventDefault()` は毎回呼び、長押しの間も既定のキーバインドを抑え続ける。そのうえで、toggle 自体は 1 keypress につき 1 回に限る。
- 除外条件 3 (Ctrl+/ 以外) の判定を通り抜けた後に置く理由: Ctrl+/ 以外のキーの repeat には、preventDefault を効かせたくない。そのため、Ctrl+/ と判定した後の preventDefault と組み合わせる。

#### Listener の登録階層

- `window` レベルで listen する（document でも capture phase でもない）。bubble phase の default behavior で十分だ。capture phase を使うと、Radix 内部の Dialog 自身の focus trap や Esc handler との順序の関係が複雑になるので、避ける。

---

### 54.8 備考

- **拡張点**: 各画面 PR で `data.ts` の `SHORTCUTS` 配列に追記するだけで、一覧に出る。`Shortcut` 型は、本 PR では `category: "global" | "screen"` だけを持つ。画面固有の shortcut の絞り込みが必要になった時点で、`screenScope?: readonly string[]` の追加（routes のパスの一致で出し分ける）により、1 行で拡張できる。
- **Ctrl+K / Alt+←/→ は本 PR スコープ外** — `data.ts` には追加しない。Backlog として、`8-6b`（Ctrl+K コマンドパレット、Phase 3 UI-01a と同時、cmdk 採用判定）と `8-6c`（Alt+←/→ ブラウザ的戻る / 進む、`router.history.back/forward` 1 commit）に切り出した。
- **a11y は Radix 標準で大半カバー** — Radix の標準で、Focus trap / Esc 閉じる / `aria-modal` / 最初の focusable へ focus / オーバーレイクリック閉じる、がそろう。追加で実装するのは、`<DialogTitle>` の必須の描画、`<DialogDescription>` の必須の描画（どちらも aria-labelledby / aria-describedby 用。未設定だと console warning が出る）、`<kbd>` のスタイル、IME の除外、input の除外、`preventDefault` の 6 点だ（プラン §設計判断 E）。
- **`<kbd>` 要素の a11y** — スクリーンリーダは、キー組合せそのものを読み上げないことが多い。そこで、行全体の description のテキスト（例: "ショートカット一覧を表示 / 閉じる"）で意味が伝わる構造にし、kbd 要素は visual hint と割り切る。
- **UI_TECH_STACK §5.2 との整合性** — ショートカット仕様の SSOT は UI_TECH_STACK §5.2 で、本書はその実装側の SSOT だ。仕様を変えるとき（新しいグローバルキーの追加等）は、§5.2 を先に更新し、本書と `data.ts` で実装に落とす。
- **デスクトップ前提** — `memory/desktop-app-ui-constraints.md` に準拠する（レスポンシブ非対象、hover 許容、URL 内部識別子）。

---

### 54.9 非目的

| やらないこと | 理由 | 責務を持つモジュール |
|---|---|---|
| Ctrl+K コマンドパレット | 検索遷移先未整備 + cmdk 採用判定待ち | Backlog 8-6b（Phase 3 UI-01a 商品検索と同時） |
| Alt+←/→ ブラウザ的戻る / 進む | スコープ分離 | Backlog 8-6c（`router.history.back/forward` 1 commit） |
| 画面固有 shortcut の中身 | 現状 UI-00 で確定済みの画面固有キーなし、Tab / Enter / Esc は Radix 標準 | 各画面 PR（UI-07 / UI-01a / UI-02 等）で `SHORTCUTS` に追記 |
| Mac Cmd+/ 描画分岐 | Windows 専用配布方針（CLAUDE.md / [DEV_SETUP_CHECKLIST §1.4](../DEV_SETUP_CHECKLIST.md)）で死にコードになる | Backlog 8-6d（Mac 配布要件確定後 Phase 5+） |
| `useIsMac` hook | 同上、現状用途なし | 同上 |
| `Shortcut.screenScope` 型追加 | 最初の画面固有 shortcut 追加時に 1 行拡張で済む、本 PR では category 軸のみで足りる | 各画面 PR で必要になった時点で追加 |
| Vitest unit test（`useShortcutsDialog`、同じ file の非公開の関数 `isEditableTarget`） | 本 PR の時点では Vitest が入っていなかった。Vitest は後に入ったが、この hook の unit test はまだ無い（`src/features/shortcuts/` に test の file が無い） | backlog の shortcuts の retroactive unit test の項目 |
| Ctrl+S 保存ショートカット | UI_TECH_STACK §5.2 で「明示ボタンのため誤爆リスク大」と確定（採用しない） | プロジェクトスコープ外 |

---

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-05-12 | 8-6 UI-shortcuts（本 PR commit 1） | 新規作成。実装プラン [2026-05-12-phase-2-ui-shortcuts.md](../archive/plans/2026-05-12-phase-2-ui-shortcuts.md) §設計判断 A-G + §関数設計書の章立て案 を関数設計書形式（業務ロジックあり版テンプレ、CMD 呼び出し 0 件 + state 駆動分岐パターンの初適用）で転記 |
