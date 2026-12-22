# UI技術スタック選定書

## 計数の置き場と在庫の求め直しの契約（D-118。b1 で実装済み、b2 の商品の画面の範囲の表示は proposed・未実装）

[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md) の UI の側。既存のスタックを変えず、[42 の生成 wire](function-design/42-cmd-sales-stocktake.md) と [73 の計数の状態](function-design/73-ui-stocktake.md) へ接続する。未保存の数量は feature-local state、保存済みの計数・写し・履歴は DB と Query を正とし、永続化した画面の draft から古い数量を復活させない。旧 ADR（時点証拠）の token・begin の focus 制御・準備照会の consumer は置き換えた。

写し（在庫・要再確認・範囲）を書く経路は、写しを読む consumer（在庫照会・商品一覧と詳細・棚卸しの明細の一覧・在庫変動）と要再確認の一覧（新しい key `queryKeys.stocktake.recheckList()`）を D-052 の SSOT（`src/lib/invalidation-contract.ts`）で再取得する。経路と entry: 計数の保存と「0 にする」（`stocktakeCountUpdate`。今の entry は明細の一覧だけなので写しの consumer を足す）、Z004 の取込みと取消（`csvImportCommit`・`csvImportRollback`）、入庫・返品交換（この保存で在庫を動かした明細がある記録）・手動販売・廃棄（`receiving`・`returnExchange(true)`・`manualSale`・`disposal`。同じ日付の movement で要再確認になる）、商品の修正と商品一括 import（`productUpdate`・`productImport`。在庫連動の切替で求め直す）、整合性の補正（`integrityFix`。写しの印と範囲を直す）。棚卸しの開始と完了（`stocktakeStart`・`stocktakeComplete`）は写しを変えないが、要再確認の一覧の回復先（進行中の棚卸しにその商品の明細があれば `active_count` と `stocktake_item_id`、無ければ `count_now`）が変わるので要再確認の一覧を足す（完了の今の entry の写しの consumer はそのまま）。商品の登録・返品交換（この保存で在庫を動かした明細が無い記録。`returnExchange(false)`）・日報の取込みほかの entry は要再確認の一覧に効かないので足さない。商品の群追加はC23で既存品のフォーム・一覧も再取得する。独立の test oracle（`src/test/invalidation-oracle.ts`）はこの段落から写す（b1 の Plan Review round 2 の是正）。数量の入力は IME 確定の Enter で送信せず、同じスキャンの Enter で二重に保存しない。保存中は商品の切替と離脱を抑止する。日本語の状態・非色表示・Windows の受入の条件は既存の design-system を保つ。

> **親文書**: [ARCHITECTURE.md](ARCHITECTURE.md)
> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、SCREEN_DESIGN.md（画面設計）、FUNCTION_DESIGN.md（関数設計）
> **位置付け**: 第7段階以降のUI実装で守るべき技術選定・デザイン哲学・運用原則を定める唯一の参照源

---

## 1. 決定サマリ

本書はUI層実装の**決定書**であり、根拠と不採用理由を含めて記録する。以下が一覧:

### 技術スタック

| 層 | 採用 | バージョン | 1行理由 | 参照章 |
|----|------|-----------|---------|-------|
| Framework | React | 19.1.0 | 既存scaffold維持、`useTransition`/`useDeferredValue`で在庫大量表示の体感確保 | §2.1 |
| 言語 | TypeScript | 5.8 | 型安全。CMD層（Rust）からの戻り値型を厳格に扱う | §2.1 |
| デスクトップ基盤 | Tauri | 2 | 既存。WebView2（Win）/WebKit（Mac/Linux）軽量ネイティブ | §2.1 |
| ビルド | Vite | 既存 | Tauri標準統合、HMR高速 | §2.1 |
| スタイリング | Tailwind CSS | 4 | 白と青みの灰のベース、CSS変数で shadcn/ui と整合 | §2.2, [00-foundations.md](design-system/00-foundations.md) |
| コンポーネント | shadcn/ui | latest | Radix UIベース、copy-paste方式、A11y堅牢 | §2.3 |
| アイコン | lucide-react | latest | shadcn/ui標準、MIT、軽量 | §2.3, [00-foundations.md](design-system/00-foundations.md) |
| データテーブル | TanStack Table | 8 | ヘッドレス、大量行に強い、shadcn/ui DataTable適合 | §2.4 |
| データフェッチ | TanStack Query | 5 | CMD層invoke結果のキャッシュ・invalidate制御 | §2.5 |
| 状態管理 | Zustand | 5 | 軽量、選択的レンダリング、業務アプリに十分 | §2.6 |
| フォーム | feature-local controlled state + Zod | 19 + 4 | 小さな業務フォームの状態を局所化し、必要な箇所だけschema検証 | §2.7 |
| テスト（単体） | Vitest | latest | Vite整合、高速 | §2.7補, §6 |
| テスト（A11y） | @axe-core/react | latest | WCAG 2.1 AA 監査 | §5 |
| 通知 | Sonner | latest | shadcn/ui公式トースト、A11y済み | §6 |
| 日付 | date-fns | latest | 軽量、関数型、i18n不要で十分 | §6 |

### デザインシステム

| 項目 | 決定 | 参照章 |
|------|------|-------|
| カラーパレット | 白と青みの灰のニュートラル + 色の役割 6 つ（操作 / 進行中 / 注意・確認 / 完了 / 危険・失敗 / ふつう・補足）と強調の段階 0〜4。token は役割ごとの家族（primary / ongoing / success / warning / destructive。decision-log D-094・D-198） | [00-foundations.md 色の役割](design-system/00-foundations.md#色の役割)・[カラーパレット](design-system/00-foundations.md#カラーパレット) |
| タイポ | 本文16px、ボタン・ラベル14px、見出しh1:24px/h2:20px/h3:18px | [00-foundations.md タイポグラフィ](design-system/00-foundations.md) |
| スペーシング | Tailwindスケール 4/8/12/16/24/32px 固定 | [00-foundations.md スペーシング](design-system/00-foundations.md) |
| アイコンサイズ | 12/16/20/24/32px の 5 段 | [00-foundations.md アイコンサイズ](design-system/00-foundations.md) |
| 4色エリアモデル | 初期のモックアップの記録に限定。実UIには持ち込まない | [00-foundations.md 4色エリアモデルの扱い](design-system/00-foundations.md) |
| 業務ステータス | 色は補助。日本語ラベル + 非色シグナル + 既存 Badge/Icon で意味を伝える | [00-foundations.md 業務ステータスの視認性](design-system/00-foundations.md) |
| ダークモード | 見送り（手芸店の日中業務想定） | §6.6 |
| 国際化 | なし（日本語UI固定） | §3.5 |

### 原則と根拠の出典

- **原則**: [design-system/04-backbone.md](design-system/04-backbone.md) の 11 の原則（2026-09-24 に旧 03 の哲学と 16 の原則を統合）
- **根拠の出典**: [design-system/03-philosophy.md](design-system/03-philosophy.md) の一覧（refactoring-ui / ux-principles / GOV.UK / IBM Carbon / Shopify Polaris / Atlassian / Microsoft Fluent 2 / Laws of UX / 原田秀司『UIデザインの教科書［新版］』/ NN/g / WCAG、観点借用の japanese-webdesign）
- **どこを読むか**: [design-system/README.md](design-system/README.md) の「読む順」と「迷ったらここ」。色と強調は [00-foundations.md の色の役割](design-system/00-foundations.md#色の役割) から引く

<!-- reviewed: 2026-04-16 -->

---

## 2. 採用スタック詳細（7パート）

### 2.1 Framework — React 19.1.0 + TypeScript 5.8 + Tauri 2

**選定理由**:
- 既存scaffoldの維持（create-tauri-app で `react-ts` テンプレート生成済み）
- React 19 の `useTransition` / `useDeferredValue` により、在庫一覧・売上テーブル等の大量行描画時に入力ブロックなしで段階的レンダリング可能
- TypeScript 5.8 の `satisfies` 演算子と const type parameters で、CMD層（Rust）からの戻り値を `CmdError` と業務型に厳格に分解

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| Vue 3 + Pinia | エコシステム（shadcn/ui・TanStack系）がReact前提で充実、導入コスト差で優位性なし |
| Svelte 5 | 依存を減らせるが shadcn/ui 相当のコンポーネント体系を自作する工数が増す |
| Solid | 性能は魅力だが TanStack Query/Table のSolid対応が成熟度で劣る |

**React Server Components の扱い**: 採用しない。Tauri はローカルバンドル、RSCサーバー不要。RSC機能の一部である Suspense と `use()` Hook のみ採用。

**trade-off**: React 19 は破壊的変更あり（`ReactDOM.render` 廃止等）。新規プロジェクトでは影響ゼロ。

**Render purity / ref contract（UI-REF-D1）**:

- `useRef(initialValue)` の初期化と、値が一度だけ決まる lazy initialization を除き、component / hook の render 中に `ref.current` を読み書きしない。render が再試行・破棄されても ref object の mutation は残り得るため、query key、表示 state、非同期結果の採否に使う値は state または effect / event 境界で同期する。
- `ref.current` の読書きは effect、event handler、非同期 callback、DOM focus callback 内で行う。表示計算に値が必要なら ref ではなく state を使う。
- 機械 guard は `eslint-plugin-react-hooks` の `react-hooks/refs` を error で有効化する。plugin 更新時も既存の `rules-of-hooks=error` / `exhaustive-deps=warn` と本 rule だけを明示し、`recommended` preset の拡大によって別の React Compiler rule 群を同時導入しない。追加 rule の採否は別 scope で評価する。

### 2.2 Styling — Tailwind CSS 4 + @tailwindcss/vite + 独自の色の token

**選定理由**:
- CSS変数ベースの新アーキテクチャが shadcn/ui のデザイントークン（`--background` / `--foreground` / `--primary`等）に直接マッピング
- `@tailwindcss/vite` プラグインで JIT コンパイルが Vite HMR と統合、開発体験◎
- 色は `:root` の CSS 変数に HEX で持ち、Tailwind の公式のパレットの class（`stone-*` を含む）は画面に直書きしない（[00-foundations.md](design-system/00-foundations.md) カラーパレット、D-198）

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| CSS Modules | コンポーネント単位の型安全はあるが、デザイントークンの一元管理が困難 |
| styled-components / Emotion | ランタイムCSS-in-JSの性能オーバーヘッド、RSC時代に逆行 |
| Panda CSS / Vanilla Extract | 型安全CSSは魅力だが、shadcn/ui エコシステムから外れる |
| Tailwind CSS 3 | 4 で解決された PostCSS 依存・config 肥大化が残る |

**trade-off**: Tailwind 4 は 2024 末リリースで、エコシステムプラグイン（typography / forms）の4対応が一部未成熟。本プロジェクトでは forms は未使用、typography は文書表示しないので影響なし。

### 2.3 Components — shadcn/ui（Radix UI ベース）+ lucide-react

**選定理由**:
- **Copy-paste方式**: `npx shadcn@latest add button` でソースを`components/ui/`に展開。依存グラフに入らない、バージョン固定リスクなし
- **Radix UI基盤**: ダイアログ・ドロップダウン・ポップオーバー等の A11y（フォーカストラップ・ARIA属性・キーボード操作）が Radix の堅牢実装
- **所有感**: コードが手元にあるためプロジェクト固有のカスタマイズが直接編集で可能

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| Material-UI (MUI) | Material Design の世界観が業務アプリに過剰、バンドルサイズ大 |
| Chakra UI | v3でスタイルシステム変更、エコシステム分断、Tailwind との相性悪い |
| Mantine | 充実だが Emotion ベース、Tailwind+shadcn/ui の純度を下げる |
| Headless UI (Tailwind Labs) | シンプルだが Radix に比べて部品が少ない、shadcn/ui が事実上の後継 |
| Radix UI 直接使用 | スタイル自作の工数が嵩む、shadcn/ui のレシピを自作することになる |

**主要な共通コンポーネント例**（実体正本 = `src/components/ui/`）:
`Button` `Input` `Label` `Dialog` `AlertDialog` `Select` `Checkbox` `Tabs` `Card` `Table`（TanStack Table ラップ）`Toast`（Sonner）`Badge` `Skeleton` `Separator` `ScrollArea`

**アイコン — lucide-react**:
- shadcn/ui 公式採用で整合
- MIT、1400+アイコン、tree-shakingで必要分のみバンドル
- 他候補（React Icons, Heroicons, Phosphor Icons）より shadcn/ui エコシステムとの統合度で優位

### 2.4 Data Tables — TanStack Table v8

**選定理由**:
- **ヘッドレス**: UI は shadcn/ui の `Table` プリミティブを使い、TanStack Table はロジック（ソート・フィルタ・ページング・選択・仮想化）のみ
- **大量行性能**: 在庫マスタ数千件、売上明細数万件の描画で React Table v7 から v8 で体感向上
- **shadcn/ui DataTable レシピ**: 公式ドキュメントに `DataTable` パターンがあり、導入コストが低い

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| AG Grid Community | 機能豊富だが UI が自前スタイリングで、shadcn/ui と分離される。Enterprise版は有料 |
| MUI DataGrid | MUI 前提、shadcn/ui と二重管理 |
| Material React Table | MUI 依存で同上 |
| 自作テーブル | 在庫一覧のソート・フィルタ・選択を自作する工数が大きい |

**trade-off**: ヘッドレスのため「TanStack Table + shadcn/ui の接続コード」がアプリ側に残る。プロジェクトで3〜4画面で使うため、1度 `DataTable.tsx` を書けばよい。

### 2.5 Data Fetching — TanStack Query v5 + @tauri-apps/api invoke ラッパ

D-194 でも D-052 に従う。定期取得、手動の再取得、訂正、接続の回復が書込みを終えたときは、変化した品・日・月・履歴・未解決一覧・棚卸しと確認中の評価を読み直す。再開時にも最新の保存結果を読む。遅い応答で新しい結果や編集中の値を上書きしない。端末の未送信は PC の取得成功と区別する。

**D-052 の適用先追加（D-191）**

再取得の集合は既存の invalidationContract を共用する。商品の表は C1 と C23、既存品のみの入庫は C4、新商品を含む入庫は C1・C23・C4 の和。これにより番号が付いた既存品、レジ未反映、在庫・履歴・棚卸しを再取得する。下書きの保存・削除・復帰・確定時は対象の下書きと一覧を更新する。下書きだけで在庫は無効化しない。確定成功後の再取得の失敗は表示の再試行に限る。


**選定理由**:
- **CMD層（Rust）との通信**: `invoke("get_products", { ... })` を `useQuery({ queryFn: () => invoke(...) })` でラップ
- **キャッシュ**: 同一クエリの重複リクエスト抑制、`staleTime` / `gcTime` で業務特性に応じた再取得制御
- **invalidate**: 商品更新後に `queryClient.invalidateQueries({ queryKey: ['products'] })` で一覧自動再取得
- **Optimistic Update**: 在庫変動記録のUIレスポンスを即時反映→失敗時ロールバック

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| Redux Toolkit Query | Redux 前提、状態管理を Zustand にした以上冗長 |
| SWR | 機能的に TanStack Query の下位集合、Query の方がエコシステム厚い |
| 自作 fetch + useEffect | キャッシュ・invalidate・再取得を自作する工数が本末転倒 |

**invoke ラッパ設計**（`src/lib/invoke.ts`、Phase 2 closeout 後の現行形）:
```ts
// commands.* は tauri-specta 生成の typedError Result を返す。
// unwrapResult で ok/data を取り出し、error は InvokeError(CmdError) として投げる。
const products = await unwrapResult(commands.searchProducts(args), {
  source: "commands",
  cmd: "search_products",
});
```

CMD層のエラー契約は FUNCTION_DESIGN.md 系の `CmdError` と対応（§6.4 エラー変換表 参照）。

#### invoke 型定義方式の選定（Plans.md 7-5a）

**比較表**（2026-04-20 追記、実機試行は別セッション）:

| 評価軸 | tauri-specta 自動生成 | 手動型定義 |
|--------|----------------------|-----------|
| CMD 追加時の保守 | 自動（`build.rs` で TS 型生成） | Rust / TS 両側に書く（2 重管理） |
| 型の真実性 | Rust 構造体から生成、乖離ゼロ | 人為的乖離リスクあり |
| ビルド時間 | `specta` proc-macro で微増 | 影響なし |
| エコシステム成熟度 | 活発、Tauri 2 対応 | 言うまでもなし |
| CMD 13 本規模での費用対効果 | 初期導入コスト回収可能 | 全 CMD に重複宣言、更新漏れリスク増大 |
| 本プロジェクト適合性 | ★★★（CMD 13 本 + 今後拡張） | ★ |

**判定プロセス（別セッションで実施）**:
1. `specta` / `tauri-specta` を `Cargo.toml` に追加
2. 1 コマンドだけ `#[tauri::command]` + `#[specta::specta]` で注釈 → `collect_commands!` で TS 生成
3. 生成された型が Rust 側と一致するか確認（2h タイムボックス）
4. 詰まったら手動方式にフォールバック、決定結果を本節に追記

**暫定傾斜**: CMD 13 本すでに実装済み + 今後 UI 層 invocation が全画面で増える見込みのため、自動生成が有利。ただし specta 3.x が Tauri 2 で安定か要検証。

**決定: tauri-specta v2.0.0-rc.24 + specta v2.0.0-rc.24 + specta-typescript v0.0.11 採用**（2026-04-20）

根拠（優先度順）:
1. Rust 中心の型設計との整合（単一ソース、SSOT 原則）
2. 45 commands 規模の 2 重管理リスク回避（spike で 7 types / 1 command の実装コスト実測、全展開で 2-4h と見積もり）
3. docstring 連携で業務仕様が UI 層のエディタ補完に到達
4. 生成された型の品質が実用レベル（serde(flatten) intersection / generic / enum / Option<T> / JSDoc すべて正確に変換）
5. 既存 556 tests への影響ゼロ

Phase 1 時点での specta 適用コマンド: `search_products`, `get_product`（2 本）。
残 43 commands は Phase 2 以降で段階的に展開。

詳細根拠・実測データ・バージョン互換性は [ADR-002](research/2026-04-20-invoke-type-adr.md) 参照。
spike branch: `spike/invoke-specta`。

#### TanStack Query キャッシュ戦略（Plans.md 7-5b）

**queryKey 命名規約**（2026-04-20 追記、実機運用で要検証）:

```ts
['entity', operation, ...params]

// 例:
['product', 'list', { page, keyword }]
['product', 'detail', productCode]
['sales', 'daily', saleDate]
['sales', 'monthly', yearMonth]
['inventory', 'low']
['inventory', 'movements', productCode]
['plu', 'dirty']
['stocktake', 'active']
['settings']
```

**画面別 staleTime / gcTime 初期案**（業務特性で調整、v0.7.0 完了後に実測）:

| 画面 / クエリ | staleTime | gcTime | 理由 |
|---------------|-----------|--------|------|
| 商品一覧 / 検索（UI-01a） | 30s | 5min | CRUD 頻度中、数秒のキャッシュで十分 |
| 商品詳細（UI-01b） | 0 | 5min | 編集画面から戻った時は即時再取得 |
| 在庫照会（UI-00 ホーム / UI-06a） | 10s | 5min | CSV 取込み直後に即時反映したい |
| 在庫少一覧（UI-06b） | 在庫照会（UI-06a）行と同一 | 同左 | 独立画面ではなく UI-06a `/stock` の `status=low_stock` フィルタへの deep-link（D-047）。`useStockInquiry` の同一クエリを使うため専用の staleTime/gcTime は持たない。D-138（商品と在庫の統合、proposed・未実装）の後は `/products` の一覧（UI-01a 行）と在庫少の集合（本行と在庫照会の行）を同じ画面で読む |
| 変動履歴（UI-06c） | 1min | 10min | 過去データ中心、鮮度低優先 |
| 日次売上（UI-09a） | 5min | 30min | 集計結果、頻繁には変わらない |
| 月次売上（UI-09b） | 5min | 30min | 同上 |
| PLU 未反映件数（UI-00 / UI-08） | 30s | 5min | `confirm_plu_export_saved` 後の反映重要。PLUファイル生成だけではdirty状態を変えない |
| 棚卸し進行中（UI-10） | 0 | 5min | カウント入力は常に最新を参照 |
| 設定（UI-11a） | Infinity | Infinity | 明示 `invalidate` 時のみ再取得 |

**invalidation contract（D-052）**:

- mutation 成功時の invalidation 集合は `src/lib/invalidation-contract.ts` を実装 SSOT とし、各 success handler はその適用 helper を経由する。page / hook への key 列挙の分散を禁止する。
- 集合は table.column 粒度で導出する。mutation が確定した列を query result が読む場合は invalidate し、除外は次表 E1〜E6 に明示したものだけとする。逆に、invalidate 対象の key / prefix 配下に書込み列を読む正当な consumer が一つもなければ過剰 invalidation として契約違反になる。正当な consumer を一つでも含む prefix invalidate は正当であり、同 prefix 配下の他 child query が巻き込まれる collateral は許容する。`staleTime` の値は除外根拠にしない。
- `src/lib/query-keys.ts` の root/prefix helper を使い、literal key を success handler に書かない。D-052-S1 の静的回帰テストは、SSOT helper 本体、backup/restore domain、棚卸し conflict/error 防御 helper 以外の直接 `invalidateQueries` を fail-closed で拒否する。
- D-052 は 27 mutation entry / 31 success handler 呼出し（2026-12-03 実測。entry は `src/lib/invalidation-contract.meta.test.ts` の件数、handler は `rg -c "invalidateByContract\(" src/features --glob '!**/*.test.*'` の合計）。C23 は商品の登録で同じ JAN の群に加える経路の成功（`productCreateSharedJan`。D-188、割当が変わった既存品も再取得）、C24 は振替〈D-143〉の保存、C25 は入出庫の記録の取消〈D-163、65 §65.5b〉。C26 は SD の一括取込みの成功で、C10 の 3 key（`dailyReportImportLists`・`dailySalesRoot`・`monthlySalesRoot`）と控えの prefix `ejRecords.root()` と、C8（Z004 の確定）の key のうち C10 と重ならないもの（`csvImportLists`・`inventoryRecords.root`・`lowStock(false)`・`stockInquiryRoot`・`productList.root`・`stockMovements.root`・`productForm.root`・`stocktake.itemsRoot`・`stocktake.recheckList`。一括が Z004 を確定するため。hook からは C26 の 1 回で無効にし、C8 を別に呼ばない）（`sdBulkImport`。55 UI-07-D17、Plan Packet `docs/plans/2026-11-26-z004-sd-bulk-b.md`）。C27 は手で選ぶ EJ の取込みの成功で、控えの prefix `ejRecords.root()` だけ（`ejImport`。45 §45.6c、日報・在庫・売上を変えない）。C10（日報の個別の取込みと取消）は `ej_records` を書かないので控えの prefix を足さない（足すと控えを読まない取込みで控えの画面まで取り直す。D-121、Plan Packet `docs/plans/2026-11-24-ej-receipts-a2.md`）。test oracle は D-052-C1〜C28（C19 は欠番）から test 側へ独立転記し、production SSOT を import しない。実呼出し集合とは順序非依存・重複検出付きで完全一致比較する。PLU slot summary は C2 商品 update/廃番 toggle、C14 confirm、C17 売上データ取込みの SD の読取りの成功、C18 prepare 成功で invalidation する。C17（`registerSdScan`）は `pluSlotSummary / pluDirty` を stale 化する（読取りの中の PLU の占有の照合で、最終照合日時と missing・conflict の商品の未反映が変わりうる。67 §67.10。Z004 を選ぶ snapshot の取込みの C17 を D-168 で置き換えた）。C19（PLU 対象一括更新）は D-168 で外し、番号は詰めない。C20 商品価格改定は `productList.root / productForm.product(productCode) / pluDirty / priceRevision.root` を stale 化する。C21 取引先改名と C22 取引先統合は同一の 8 key 集合を stale 化する。C28 は問屋の追加・変更（名前・年内の境）の成功で、問屋の一覧 `wholesalers()`（取引先の管理の問屋の節と入庫の画面の問屋の欄）・最近の入庫 `receivings.root()`（問屋名）・記録の詳細 `inventoryRecords.root()`（入庫の詳細の問屋名と、棚卸しの記録の詳細の参考の差〈今の境で求める〉）の 3 key（`wholesalerSave`。78 §78.7a、D-178）。入庫の保存（C4）は問屋の一覧を変えないので `wholesalers()` を足さない。 C26でも取込後の既存品を再取得する。

| 除外 | 契約 |
|---|---|
| E1 operation_logs 系 query | 全 mutation で invalidate しない。管理画面は遷移時取得で足り、integrity latest-check も同じ分類とする。 |
| E2 prefix collateral 全般 | 書込み列を読む正当な consumer を一つでも含む prefix invalidate は正当とし、同 prefix 配下の他 child query の collateral refetch を許容する。leaf 単位への厳密化は全 root の再設計を要するため本契約の対象外とする。`productForm.root()` が巻き込む supplier query は個別事例である。 |
| E3 商品 master 表示列の JOIN stale | name / 部門 / 単位 / 価格だけの stale は自然回復を許容する。数量列・状態列は除外しない。 |
| E4 閾値保存から backup 設定 query | 同じ `app_settings` table でも業務影響がないため除外する。 |
| E5 新規商品 create から売上 query | 新規商品には売上行が存在しないため除外する。 |
| E6 部門の旧発番欄 | 部門のDTOから外す（40 §5.4）。UIは採番位置を管理しない。 |

**staleTime / gcTime 表の判定**: 上表は初期案。v0.7.0 完了後の実運用で `refetchOnWindowFocus` / `refetchOnMount` 動作込みで再調整する。

**Phase 1 時点の staleTime / gcTime 確定値: 上表を採用 + 補強 6 項目**（2026-04-20）

補強事項:
1. queryKey 第 3 要素はオブジェクト形式（`['product', 'list', { page, keyword }]`）で統一、tauri-specta の `commands.searchProducts(query)` と同形状
2. TanStack Router `loader` との統合は `queryOptions` ヘルパーで key + fn を 1 箇所に集約
3. `typedError<T, E>` wrapper の `res.status === 'ok'` 分岐を mutation `onSuccess` で必須
4. グローバル `defaultOptions`: queries は `refetchOnWindowFocus: false`（デスクトップアプリ）, `retry: 1`（CmdError は業務ロジック由来）。queries と mutations は `networkMode: "always"`（query も mutation も local の DB を読み書きする command で、回線に頼る画面は無い。既定の `"online"` では、回線が切れた〈window の `offline` の event〉後に始めた読込み・保存・取込み・取消が、回線が戻るまで command を送らずに止まる。`"always"` では回線が戻ったとき〈`online` の event〉の再取得〈`refetchOnReconnect`〉も既定で無くなるので、`refetchOnReconnect` は書かない。§6.11 UI-USW-D5 の 8。owner の決定、repo 外の回答台帳 TD-705。既定は `src/lib/query-client.ts` の `createAppQueryClient()` が持ち、`src/main.tsx` はそれで `QueryClient` を作る）
5. invalidation は mutation の onSuccess から D-052 SSOT helper を適用し、UI コンポーネント側に key 列挙をばらまかない
6. 複数 entity の集合は `src/lib/invalidation-contract.ts` にだけ定義し、function-design 側は D-052-Cn を参照して重複列挙しない

再調整トリガー 6 項目と Phase 2 完了時の実測再評価ポリシーは [ADR-003](research/2026-04-20-query-cache-adr.md) 参照。

### 2.6 State — Zustand 5

**選定理由**:
- **軽量**: ライブラリ本体 ~3KB、学習コスト低
- **選択的レンダリング**: `useStore(s => s.field)` で購読フィールド単位の再レンダ
- **TypeScript 優秀**: `create<T>()(set => ...)` パターンで型推論強い
- **Middleware**: `persist`（LocalStorage）/`immer`/`devtools` がオプションで必要時のみ

**本プロジェクトでの使用範囲（最小限）**:
- アプリ設定キャッシュ（低在庫閾値、バックアップ設定）
- 全画面共通の UIステート（サイドバー開閉、通知バー表示状態）
- **業務データそのものは持たない** — TanStack Query のキャッシュが Source of Truth

**比較した他候補**:
| 候補 | 理由で見送り |
|------|------------|
| Redux Toolkit | ボイラープレート過多、業務アプリに必要な規模でない |
| Jotai | アトム設計の学習コスト、Zustand で十分 |
| Recoil | 開発停滞、採用非推奨 |
| React Context + useReducer | 大規模になると再レンダ最適化が困難 |
| XState | 状態マシンは魅力だが CSV取込み等のフロー以外で過剰 |

**trade-off**: CSV取込みの「Parse → Validate → Preview → Commit」フローは状態マシンに相当。Phase 2 着手時に「Zustand + switch-case」で足りるか XState 導入か再検討（§7 保留事項）。

### 2.7 Forms — feature-local controlled state + Zod 4

**UI-FORM-D1（現行採用境界）**:

- 業務フォームは各feature内の `useState` と field error record で状態・表示を局所管理する。
- 複数fieldの相関、数値範囲、設定値などschema検証が有効な箇所では Zod 4 を併用する。schemaは利用するfeature配下に置き、CMD DTOとの概念整合を保つ。
- React Hook Form と shadcn/ui `Form` wrapper は現行repoでは採用しない。DropdownMenu / RadioGroup wrapperもproduction consumerがないため標準部品として残さない。
- 複雑な動的反復fieldや再レンダ問題が実測された場合だけ、対象画面のDesign Phaseでフォームlibrary導入を再評価する。将来候補を先にdependency/wrapperとして常設しない。

**選定理由**:

- 現行画面は小規模な入力単位が中心で、feature-local stateにより保存・失敗・resetの責務を画面ごとに明示できる。
- Zod 4はTypeScript型推論とschema駆動検証を提供し、Rust側BIZ validationとの概念整合を取りやすい。
- 未使用wrapperと専用dependencyを標準部品に見せないことで、未検証パターンの誤採用と保守対象の増加を防ぐ。

**現行例**:

- UI-11a 閾値設定は `src/features/threshold-settings/` 内の controlled state + field error record + Zod schemaを使う（[69-ui-threshold-settings.md](function-design/69-ui-threshold-settings.md)）。

**UI-STATE-D2（有限 URL search 値の feature-local SSOT）**:

- URL search の有限集合は、対象 feature の `types.ts` / `search.ts` が readonly tuple と Zod schema を所有する。route はその schema を import し、search 型・normalizer・選択肢は同じ tuple / schema から導出する。
- route 内の `z.enum([...])`、feature の手書き union、normalizer の別配列へ同じ値集合を反復しない。route は URL 検証と page への接続だけを担当する。
- 不正値を `.catch(undefined)` で吸収して既定値へ戻す既存挙動、URL key、既定値、page reset、F5 復元は変更しない。目的は片側変更を typecheck / schema test で止めることであり、新しい filter や operator 向け警告の追加ではない。

### 2補. Testing — Vitest + React Testing Library + @axe-core/react

**Vitest（単体・統合）**:
- **対象**: カスタムHook、Zod スキーマ、フォームバリデーション、複雑な派生ステート
- **不対象**: 純表示コンポーネント（shadcn/ui のラップのみ）、Windows native L3 で視覚確認すれば十分（Storybook は D-068 で不採用）
- **Setup 実装済 (Phase 1 7-7a、PR #64 squash merge `2b30f43`、2026-05-17)**: vitest 4.1.5 + happy-dom + path alias + setupFiles 構成で TDD 基盤起動。option A 純関数 only 75 ケース (count-stock-status / extractFilename / formatErrorRow / reducer 6 state × 9 action transition + focused payload carry) で開始。Mini Shai-Hulud worm 警戒下の限定 install 適用 (memory [[feedback-npm-install-blocked-mini-shai-hulud-2026-05]] 限定例外条項)、setup pattern 集約は memory [[feedback-vitest-react19-setup-pattern]] 参照。後続 7-7b で `@axe-core/react` + hooks/components test 拡張予定

**React Testing Library + @testing-library/user-event**: ユーザー操作起点のテスト。`getByRole` / `getByLabelText` 優先で A11y も同時検証。**Setup 実装済**: @testing-library/react 16.3.2 + user-event 14.6.1 + jest-dom 6.9.1 を Phase 1 7-7a で導入、7-7b hooks/components test で本格利用。

**FE テスト ID 規約（2026-06-11 追加、WF-TRACE-04）**: 各 `*.test.{ts,tsx}` は describe/it 文字列に `REQ-NNN` または `UI-NN`（`UI-01a` 形式、設計決定 ID `UI-NNx-Dn` 含む）を最低 1 箇所含める。機械 gate（`cd src-tauri && cargo run --bin generate_traceability -- --check` の T4）は**ファイル内 presence 検査**にとどまり、describe/it への配置は規約側の要請という強度差がある（comment のみの参照でも T4 は通過する。既知例: `src/features/csv-import/reducer.test.ts` は comment のみの `UI-07` 参照で、describe/it への移動は backfill follow-up 対象）。既存の未参照 17 ファイルは baseline として固定済みで、増減どちらも CI / pre-push の ERROR になる（意図的に減らした場合は bin の `FE_UNREFERENCED_BASELINE` を更新して再生成）。backfill は per-feature の仕様読みを伴うため、1 ファイルずつ follow-up PR で baseline を下げる。

**`tauri-driver`（E2E）**: hosted の `windows-latest` の上で release の build を `tauri-driver` で起動し、ホームの見出しを確かめる smoke を D-164（L3 の自動化の E-1）で始めた（[ci.md](ci.md#l3-smoke)）。関門にはしない（D-015、E-3 まで）。画面の操作まで通す E-2 に進むかは owner が決める。

**@axe-core/react（A11y）**: 各画面のルート Component で自動監査。WCAG 2.1 AA 違反は ERROR、AAは WARN。CI で ERROR をブロック。**7-7b で導入予定** (Phase 1 7-7a では未統合)。

<!-- reviewed: 2026-05-17 (Phase 1 7-7a Vitest setup 実装済コメント追記、PR #64 squash merge `2b30f43`) -->

---

## 3. 不採用とその理由

trade-off の形で記録する。採用候補だが見送った理由を明文化することで、後続のメンバー（将来の自分含む）が再検討時に文脈を失わない。

### 3.1 状態管理系

| 候補 | 不採用理由 |
|------|----------|
| Redux Toolkit | Zustand で十分、ボイラープレート不要、業務アプリの状態規模に対して過剰設計 |
| Redux + Redux Toolkit Query | TanStack Query で同じ機能が得られ、Redux の学習曲線を回避 |
| Jotai | アトム指向の学習コストに見合うメリットがない規模感 |
| Recoil | 開発停滞、公式非推奨化の兆候 |
| XState | CSV取込みフローのみで使いたいが、1箇所のために入れるのは過剰。**必要性が明確になれば再検討** |

### 3.2 UIコンポーネント系

| 候補 | 不採用理由 |
|------|----------|
| Material-UI (MUI) | Material Design の世界観が業務アプリの落ち着きと合わない、バンドルサイズが大きい |
| Chakra UI v3 | スタイルシステム変更でエコシステム分断、Tailwind との相性 |
| Mantine | Emotion ベースで Tailwind の純度を下げる |
| Ant Design | 中華系エンタープライズの装飾が業務アプリの美学と不整合 |
| Headless UI | Radix に比べ部品不足、shadcn/ui が事実上の後継 |

### 3.3 テーブル系

| 候補 | 不採用理由 |
|------|----------|
| AG Grid Community | UI が shadcn/ui と分離、Enterprise機能が有料 |
| MUI DataGrid | MUI 前提、本プロジェクトで MUI 不採用 |
| Material React Table | 同上 |

### 3.4 Skill / デザインシステム

| 候補 | 不採用理由 |
|------|----------|
| theme-factory (anthropic/skills) | スライド・LPのテーマプリセット、業務アプリ向けでない |
| brand-guidelines (anthropic/skills) | Anthropic自社ブランド適用用、個人経営店アプリに Poppins/Lora を使う意味なし |
| ui-ux-pro-max (nextlevelbuilder) | SaaS LP生成寄りの自動化、業務アプリ内部UIと設計思想が逆 |
| frontend-design (anthropic/skills) | 「個性的なボールド美学」志向が業務アプリに過剰。**観点のみ参考**（汎用AI的な見た目を避ける意識） |
| macOS HIG / iPadOS HIG 系 Skill | AppKit/SwiftUI 前提で Tauri+WebView2 と技術不整合 |
| Microsoft Fluent UI React | Fluent 2 **哲学**は参照するが、コンポーネントライブラリは shadcn/ui と二重になるため不採用 |

### 3.5 国際化・Responsive

| 候補 | 不採用理由 |
|------|----------|
| react-i18next / Lingui / FormatJS | 日本語UI固定、国際化要件なし |
| Responsive breakpoints（`sm:` / `md:` / `lg:`） | デスクトップ固定、WebView2 の Windows 最小解像度 1024x768 以上を前提に固定レイアウト |

Tauri 初期ウィンドウは `src-tauri/tauri.conf.json` で 1280x800、最小 1024x680、中央表示にする。`preventOverflow` を `true` にし、画面に入らないときは作業領域に合わせて縮める（店の PC は 1366×768）。800x600 は在庫照会・売上表などの日常業務テーブルで横幅不足になりやすいため採用しない。

**将来の再検討トリガー**: 宅急便部門を含む店舗間展開、モバイル対応要望、海外展開。いずれも現時点では想定外。

<!-- reviewed: 2026-04-16 -->

---

## 4. デザインシステム

デザインシステムの正典は [`design-system/README.md`](design-system/README.md) を参照。本節は索引スタブ。

| サブ docs | 主な内容 |
|---------|--------|
| [design-system/README.md](design-system/README.md) | 読む順・迷ったらここ・移行中の読み方と作り方 |
| [design-system/00-foundations.md](design-system/00-foundations.md) | 色の役割・強調の段階・迷いやすい場面・ラベルと値・書体・カラーパレット・セマンティックトークン・タイポグラフィ・スペーシング・アイコンサイズ・業務ステータス視認性 |
| [design-system/01-decision-rules.md](design-system/01-decision-rules.md) | DSR-01〜24 実装判断ルール集（話題別の索引） |
| [design-system/02-component-catalog.md](design-system/02-component-catalog.md) | 16 パターンカタログ（現行実装の canonical。⑤SegmentedControl / ⑥空状態・ローディング / ⑦Toast / ⑧Dialog / ⑬ステータスバッジ 等） |
| [design-system/03-philosophy.md](design-system/03-philosophy.md) | 根拠の出典の一覧（何を取り、何を取らないか） |
| [design-system/04-backbone.md](design-system/04-backbone.md) | 11 の原則と旧番号の対応表 |

---

## 5. A11y + キーボード操作要件

### 5.1 基本方針

**WCAG 2.1 AA 準拠**を最低ラインとし、**キーボード操作のみで全業務を完結できる**ことを本プロジェクト固有の要件とする。

**根拠**:
- ux-principles（Nielsen ヒューリスティクス + WCAG）
- IBM Carbon: A11y は装飾でなくインフラ
- 本プロジェクト固有: バーコードスキャナが HID キーボードとして入力するため、**キーボードフォーカスが業務フローの中心**

### 5.2 キーボード操作仕様

#### 標準キーマッピング

| キー | 動作 |
|------|------|
| Tab / Shift+Tab | 次 / 前のフォーカス可能要素 |
| Enter | 確定 / 次のフィールドへ（フォーム連続入力）/ テーブル行選択 |
| Space | ボタン押下 / チェックボックス / ラジオ |
| Esc | ダイアログ閉じる / 検索クリア / キャンセル |
| Arrow Up/Down | リスト・メニュー・テーブル行の移動 |
| Arrow Left/Right | タブ切替、日付ナビ |
| Home / End | リスト先頭 / 末尾 |

#### グローバルショートカット

| キー | 動作 | 実装画面 |
|------|------|---------|
| Ctrl+/ | ショートカット一覧表示 | 全画面（実装: [function-design/54-ui-shortcuts.md](function-design/54-ui-shortcuts.md)） |
| Ctrl+K | コマンドパレット / 検索 | 全画面（Backlog 8-6b、Phase 3 UI-01a と同時、cmdk 採用判定） |
| Alt+←/→ | ブラウザ的戻る/進む | 全画面（Backlog 8-6c、`router.history.back/forward` 1 commit） |

本プロジェクトでは Ctrl+S の保存ショートカットは**採用しない**（業務記録の確定は明示ボタンで行い、下書きの保存と区別する）。

### 5.3 バーコードスキャナー連携

**前提**: 市販のバーコードスキャナは USB 接続時に HID キーボードとして認識され、バーコード文字列を高速タイプし最後に Enter（または Tab）を送信する。

**設計**:
- **入庫記録画面（UI-02）**: 商品追加欄で Enter を受け、追加後は同じ欄へ戻す。番号照合、選択、訂正、表からの復帰は [61](function-design/61-ui-receiving.md) §61.5。全画面のスキャン検知は行わない。
- **返品・交換画面（UI-03）**: UI-02 と同じく商品追加欄にフォーカスを当てる。Enter 確定で検索し、1件なら現在の種別 / 方向ルールに従って行追加、追加後は同じ入力欄へフォーカスを戻す。初回実装では global scan detection は置かない
- **在庫照会画面（UI-06a）**: 検索ボックスに常にフォーカス。Enter で検索実行 + 結果1件なら自動展開。D-138 の後は商品と在庫の画面（`/products`）で同じにする
- **商品登録画面（UI-01b）**: JAN欄にフォーカスを当て、スキャン後に「既存商品あり」ダイアログ自動表示

**実装要件**:
- スキャン中は他のキー入力（例: メニュー操作）を**中断しない**（フォーカス奪取しない）
- スキャン検知ロジックを導入する場合は、連続した文字入力の間隔が20ms未満 → バーコードと判定（一般的な閾値）を候補にする。ただし UI-02 初回実装では focused field + Enter で扱い、検知ロジックは実店舗確認後の follow-up とする
- 取引 4 画面 + 棚卸しの商品追加欄は、入力中の live 候補プレビュー（[design-system/02-component-catalog.md](design-system/02-component-catalog.md) ⑮）を併設できる。候補プレビューは commit 経路（focused field + Enter）に不干渉であり、supported sequence「バーコード文字列 + Enter」はプレビューの async 読込みと無関係に従来どおり動作する（SPEC-SUGGEST-D1/D2）

### 5.4 フォーカス管理

- **フォーカスリング明示**: 全フォーカス可能要素で可視の focus 表示を維持する（outcome 契約。ブラウザデフォルト outline を抑制する要素は代替の focus ring を必ず持つ）。実装パターンは 2 系統を正とする: ①現行 shadcn/ui primitive（button / input / checkbox 等）と SidebarLink は `focus-visible:border-ring focus-visible:ring-[3px]` 系（§52.1 参照）で、枠を持つ部品（input 等）は focus で 1px の不透明な枠 `border-ring` に透過の `focus-visible:ring-ring/50` を添える。枠の無い部品と、focus の前後で枠の色が変わらない部品（checked の checkbox・選んだ選択カード・押された toggle）と、黒の塗りの部品（SidebarLink の現在地と、segmented-control ほかの選んだ側。DSR-21）は透過させず不透明な `focus-visible:ring-ring` にする（DSR-22 の操作枠 3:1。透過の ring は合成後に対 background 2.23:1 で 3:1 に届かない。decision-log D-094）、②native date / month input・segmented-control 等は design-system/02-component-catalog.md の規定（`focus-visible:ring-2` 系）に従う。`<Link>` の class は merge されないので、ring の太さは共通の class、ring の色は選んだ側と選んでいない側に分けて置く。2 系統の統一は将来判断（旧記載 `ring-2 ring-ring ring-offset-2` の全要素一律規範は実装乖離のため 2026-08-03 に本 outcome 契約へ改訂。UI backlog batch A packet 起源）
- **フォーカストラップ**: Dialog / AlertDialog / Sheet 内では Tab でダイアログ外に出ない。Radix UI の仕様で標準装備
- **初期フォーカス**: 各画面の「一番使う要素」に自動フォーカス（検索画面なら検索ボックス、フォーム画面なら先頭入力）
- **候補プレビューの focus 非奪取**: 商品追加欄の live 候補プレビュー（catalog ⑮）は focus を input に保持したまま `aria-activedescendant` で選択状態を表現する（リストへ focus を移さない）。↓/↑・Esc・click・footer の挙動は catalog ⑮ D6 を正とする

### 5.5 コントラスト比

| 要素 | 最低比率 | 本プロジェクト目標 |
|------|---------|-----------------|
| 本文 | 4.5:1 (AA) | 7:1 (AAA) |
| 大きな文字（18pt 以上、または 14pt 以上の太字。CSS 換算で 24px 以上、または約 18.7px 以上の太字） | 3:1 (AA) | 4.5:1 (AA+) |
| UI コンポーネント境界 | 3:1 | 4.5:1 |
| フォーカスリング | 3:1 | 4.5:1 |

### 5.5.1 色だけに依存しない状態表示

→ 正典は [design-system/02-component-catalog.md](design-system/02-component-catalog.md) §⑥「色だけに依存しない状態表示」を参照。

### 5.6 タッチ領域

デスクトップアプリだが、日常的に押すボタンは **44×44 CSS px 以上を製品の目標**とする（WCAG 2.1 の 2.5.5 AAA と同じ値）。理由: 高齢店主・疲労時の誤タップ防止、将来のタブレット展開余地。

- **現状は未達**: 共通の `Button` の既定は 36px（`h-9`）、大きいサイズでも 40px（`lg`）。どのボタンをどこまで大きくするかは、デザイン一新の束で実機を見比べて決める（`docs/backlog.md`「ボタンの高さを目標の 44px へ近づけるかを実機で決める」）。
- **区分**: 44×44 は日常的に押すボタンの目標、40px は一覧の行高（[04-backbone.md](design-system/04-backbone.md) 原則 8）であってボタンの目標ではない、24×24 は WCAG 2.2 の最小基準（2.5.8 AA）で十分条件ではない。

### 5.7 日本語UI特有の配慮

- **文字長**: 日本語は英語の 1.5 倍程度の文字数になる場合あり（例: "Save" → "保存"=短縮 / "Cancel" → "キャンセル"=延長）。ボタン・ラベル・カラム見出しは**内容に応じた幅伸縮**または**2段組折り返し許可**
- **禁則処理**: 文末の句点（。）・括弧閉じがはみ出さないように `word-break: keep-all` と `overflow-wrap: break-word` を適切に使い分け
- **IME**: 日本語変換確定の Enter で誤送信しないよう、検索ボックス等では `onCompositionEnd` を考慮

<!-- reviewed: 2026-04-16 -->

---

## 6. 横断UI要素と Tauri 特有の決定

### 6.1 通知の使い分け（Toast / Dialog / Banner）

→ 正典は [design-system/02-component-catalog.md](design-system/02-component-catalog.md) §⑦「Toast」・§⑧「Dialog / 確認ダイアログ」を参照。

### 6.2 ローディング状態の標準UI

→ 正典は [design-system/02-component-catalog.md](design-system/02-component-catalog.md) §⑥「空状態・エラー・ローディング」を参照。

### 6.3 空状態（Empty State）の標準UI

→ 正典は [design-system/02-component-catalog.md](design-system/02-component-catalog.md) §⑥「空状態・エラー・ローディング」を参照。

### 6.4 CmdError → ユーザー向け日本語メッセージ変換表

CMD層の `CmdError` は `kind: string` / `message: string` / `field?` / `error_id?`（internal / restore_*系のみ。40-cmd-product.md 5.3 CMD-ERR-D1）を持つ。UI側の変換は共通ユーティリティ `describeError`（`src/lib/describe-error.ts`、UI-ERR-D1）に一元化し、画面ローカルに同名の変換関数を重複定義しない。UIでの表示変換:

| kind | UI表示戦略 | 例 |
|------|----------|---|
| `validation` | `message` をそのまま表示（BIZ/CMD層で日本語化済み） | "JANコードは13桁または8桁で入力してください"（この JAN 文言の実体 validation 正本 = [51-ui-product-form.md](function-design/51-ui-product-form.md) UI-01b-D17） |
| `duplicate` | `message` を表示。既存レコードへの導線は画面側で追加してよい | "商品コード HZ-0047 は既に登録されています。[既存商品を開く]" |
| `not_found` | `message` を表示。戻り先の提示は画面側で追加してよい | "指定された商品が見つかりません。[商品一覧に戻る]" |
| `internal` | `message`（操作文脈の定型文言。raw 技術詳細は CMD-ERR-D2 により含まれない）+ エラーID + 診断ログへの誘導 | "バックアップ一覧の取得でエラーが発生しました（エラーID: E-20260726-153021-a1b2）。詳細は診断ログに記録されています。" |
| `restore_*` 系 | 表示所有権は 68-ui-backup-restore §68.7（kind 別 recovery 文言 + state machine）。describeError は使わず、画面固有表示に `エラーID` のみ併記 | "アプリを閉じて、もう一度開いてください（エラーID: E-…）" |
| その他（`import_error` / `export_error` 等） | `message` をそのまま表示。画面固有の recovery 分岐（55-ui-csv-import §55.5 等）は各画面の設計に従う | — |

旧記載の「操作ログID（operation_logs）表示」は実装と乖離していたため廃止し、相関キーは `error_id` × 診断ログ（70-mnt-diagnostic-log.md）に確定した（D-053）。

`internal` の場合の原因詳細はファイルログ（MNT-04）に記録され、ユーザーは UI-11 の操作ログ画面 + ログファイルディレクトリから追跡可能。

**UI-ERR-D2（新設、2026-08-04）**: `useQuery` / `useMutation` の `error`（`InvokeError`）を利用者向けに表示する場合も `describeError` 経由 MUST。`InvokeError` の `.message` はデバッグ用フォーマット（`[source:cmd] kind: message`）であり利用者向け表示に使わない。

### 6.5 Tauri 特有の決定

#### 6.5.1 WebView2（Windows）と WebKit（macOS/Linux）の互換性

- **主ターゲット**: Windows 10 21H2+ / WebView2 Evergreen（自動更新）
- **副ターゲット**: 開発環境（macOS/Linux）の WebKit。CI でも同時ビルド
- **互換性チェック方針**: `Can I Use` で Baseline 対応を確認、Baseline 未対応機能は使わない。React 19 の新機能（`use()` Hook 等）は WebView2 119+ 対応済み
- **実機確認**: Phase 1 完了時と Phase 2 完了時に Windows 実機で全操作確認

#### 6.5.2 CSP (Content Security Policy)

[D-194](adr/2026-12-18-square-register.md) でも WebView から直接 Square を呼ばない。Rust が通信する。接続先を理由に画面の CSP を広げず、認証の戻り先は P5 と方式の決定を待つ。

- `tauri.conf.json` の `app.security.csp` に以下を設定予定:
  - `default-src 'self'`
  - `script-src 'self'`（`unsafe-inline` 禁止）
  - `style-src 'self' 'unsafe-inline'`（Tailwindで必要）
  - `img-src 'self' data: asset:`（レシート画像用）
  - `connect-src 'self' tauri:`
- 外部URLへの通信は **禁止**（ローカルアプリ完結）

#### 6.5.3 IPC 性能（invoke 呼出し）

- **原則**: 1 invoke = 1業務操作。チャンク化や頻繁な呼出しは避ける
- **大量データ**: CSV取込みは Rust側で完結しJSON返却は件数サマリのみ、Excel プレビュー等は先頭50行のみ
- **ストリーミング**: 現時点では不要。棚卸し等の長時間処理は `channel()` (@tauri-apps/api 2) で進捗通知予定（§7 保留）

#### 6.5.4 ネイティブダイアログ

- **ファイル選択・保存**: `@tauri-apps/plugin-dialog` のネイティブダイアログを使用（Web UIで完結させない）
- **理由**: OS標準の親しみやすさ、最近使用フォルダ記憶、ショートカット互換
- **適用場面**: CSV取込みファイル選択、CSV/TSV書出し先指定、バックアップ復元ファイル選択、レシート画像選択
- **導入状態**: `@tauri-apps/plugin-dialog` / `tauri-plugin-dialog` は UI-08 PLU 書出し前の foundation PR で導入済み（2026-06-26）。初回の operator-facing 利用は UI-08 とし、`prepare_plu_export` で生成したCV17 1.1.1向けタブ区切り `.txt` を native save dialog で保存してから、利用者が明示した場合だけ `confirm_plu_export_saved` でPLU未反映を外す。

**ファイル取込み画面における暫定例外と移行状況（完了、2026-08-03 round 2 是正）**: UI-07 のZ004商品別CSV取込み、UI-01c 商品一括インポート、UI-03 返品・交換のレシート画像で暫定例外としていた plain `<input type="file">` + drag&drop 方式は、**D-054（監査是正 順9、PR #26）で共通 FilePicker への移行が完了した**（UI-01c-D14 / UI-03-D20 が旧決定を supersede）。plain `<input type="file">` は src 内 0 件（`rg 'type="file"' src` で確認済み）。drag&drop は共通 FilePicker 内の任意経路として維持するため、`src-tauri/tauri.conf.json` の main window は `dragDropEnabled: false` のままにする。

**日報取込みは path-based input へ移行済み（移行第一号、2026-07-04 PR #125）**: REQ-401 日報取込み（Z001/Z002/Z005）は当初 HTML input の複数ファイル選択で実装したが、Windows native L3 で WebView2 が HTML file input のネイティブダイアログ起動後に DOM 変化まで画面を再描画しない白画面バグ（JS 例外なし・console 無出力、選択後の state 遷移で復帰）を踏んだため、`@tauri-apps/plugin-dialog.open()` + `@tauri-apps/plugin-fs.readFile()`（capability: `dialog:allow-open` + `fs:allow-read-file`）の path-based 方式へ切り替えた。open() のキャンセル（null）は state 据え置きで安全。残りの暫定例外画面の移行は D-054（監査是正 順9、PR #26）の共通 FilePicker 化で完了した。

**共通 FilePicker（D-054、監査是正 順9）**: ファイル選択は共通 `FilePicker` component（`src/components/FilePicker.tsx`）に一元化する。入口は native dialog ボタン（`plugin-dialog.open()` + `plugin-fs.readFile()` の path-based 方式）と任意の drag&drop 経路の 2 つ、出力は `{ bytes, filename, size }`（`PickedFile`）の単一契約。`open()` の cancel（`path === null`）は state 据え置き（`onSelect` / `onError` とも呼ばない）。画面ローカルの plain `<input type="file">` / 独自 dropzone の新設は禁止。

**Props / 既定値契約（round 2 P2-4 対応、`src/components/FilePicker.tsx` 実読で確認）**:

| prop | 型 | 既定値 | 契約 |
|---|---|---|---|
| `accept` | `string` | 必須 | dialog filter の拡張子リストへ変換（`.csv` 等のカンマ区切り、`image/*` は jpg/jpeg/png/gif/webp 展開）。`button` の `data-accept` にもそのまま反映 |
| `ariaLabel` | `string` | 必須 | 選択ボタンの `aria-label` |
| `buttonLabel` | `string` | 必須 | 選択ボタンの表示文言 |
| `onReadStart` | `() => void` | 省略可 | 商品CSVの選択と選び直しで使用。ボタンはダイアログを開く直前、ドロップはファイルがあるときの読取り直前に 1 回通知する。無効時は通知しない。キャンセル時も開始を通知する。 |
| `onReadEnd` | `() => void` | 省略可 | 開始した操作の終了時に同じ描画の関数を1回呼ぶ。選択の取消と失敗を含む。無効時・空のドロップでは呼ばない。 |
| `onSelect` | `(file: PickedFile) => void` | 必須 | native dialog 経路・drag&drop 経路とも成功時に同一契約 `{ bytes, filename, size }` で呼ばれる |
| `onError` | `(message: string) => void` | 省略可 | 読取り失敗時に呼ばれる。**未指定時は `toast.error("ファイルの選択または読み取りに失敗しました")` にフォールバック**（behavior 正典はこの表、visual 側は catalog ⑭） |
| `disabled` | `boolean` | `false` | ボタン・dropzone とも操作不能にする（`chooseFile` / `handleDrop` とも disabled 時は early return） |
| `dropEnabled` | `boolean` | `true` | `false` ならボタン単体のみ描画（dropzone 自体を出さない） |
| `dropLabel` | `string` | `"ファイルをドラッグ&ドロップ"` | dropzone 内の見出し文言 |
| `helperText` | `string` | 省略可（`undefined` なら非表示） | dropzone 内、`dropLabel` 下の補助文言 |
| `maxSizeLabel` | `string` | 省略可（`undefined` なら非表示） | dropzone 内、ボタン下の上限サイズ表示 |
| `dialogFilterName` | `string` | `"ファイル"` | native dialog の filter 名（`{ name, extensions }`） |
| `buttonIcon` | `ReactNode` | 省略可 | ボタン内、`buttonLabel` の前に描画するアイコン |
| `id` | `string` | 省略可 | 選択ボタンの DOM `id` |
| `className` | `string` | 省略可 | dropzone wrapper への追加 class（`dropEnabled=false` 時は無効） |

**責務分離（2026-08-03 batch B、round 2 P2-4 で精密化）**: 本節（§6.5.4）が FilePicker の behavior / API 契約（上記 props 表、入口 2 経路・出力契約・cancel 挙動、`onError` 未指定時のフォールバック文言、Do/Don't）の正典であり、実装規約（DOM 構造 / トークン / visual Do/Don't / a11y / 採用箇所）は [design-system/02-component-catalog.md ⑭](design-system/02-component-catalog.md) が持つ。visual Do/Don't は catalog ⑭、behavior / API / 禁止規定は本節 — 両節は二重記述しない。

**cross-language validation 定数（D-054）**: file サイズ上限等、frontend と backend が同値を要する validation 定数は `src-tauri/src/constants.rs` を SSOT とし、bindings 生成で `bindings.ts` に export された値を frontend が import する。frontend 側の local 複製は禁止（静的 sweep test で検出）。L1 の bindings clean diff 検査が cross-language 同期の機械検査を兼ねる。

#### 6.5.5 印刷（D-120）

- **手段**: WebView の印刷（`window.print()`）と CSS の `@page { size: A4 portrait; margin: 10mm }`・`@media print` で、紙に出す部分だけを印刷する（`src/styles/globals.css`。印刷のときは `#root` を隠し、画面用の `html`・`body` の高さの固定と `overflow: hidden` を外して 2 枚目以降を切らない）。印刷先・枚数・用紙は OS の印刷の dialog で選び、アプリにプリンタの設定の画面を作らない。最初の利用は日次売上の日報の紙（[56](function-design/56-ui-daily-sales.md) の UI-09a-D17・D18） 店内コードの表・タグは67から呼び、EAN-13のバーを依存追加なしで描画する。日報のA4指定はタグに適用しない。
- **未確認の前提**: Windows の WebView2（§6.5.1）で `window.print()` が OS の印刷の dialog を出し、`@page` の用紙の向きと余白の指定が効くこと。日報の紙の runtime の lane が、実装の後の L3（packet の Matrix の L3-1）で、開発の build を Windows で動かして確かめる（`window.print()` の道は code が小さく〈CSS と 1 つの呼出し〉、確かめるには Windows の build と owner の操作が要るので、L3 の 1 回にまとめる。2026-10-29、日報の紙の runtime の Plan Review round 1）
- **効かないときの代わり**: Rust 側の CMD が同じ紙の内容を 1 つの HTML の file にしてアプリの data の folder の固定の file（毎回上書き。どの印刷かは紙の中の印刷の時刻で見分ける）に書き、導入済みの `tauri-plugin-opener`（`Cargo.lock` で 2.5.3）の Rust の API `OpenerExt::opener().open_path`（`with` を渡さない）で、その PC で `.html` に関連付けられた既定のアプリで開き、そこで印刷する。`open_path` はブラウザを指定せず file の関連付けの先のアプリで開く（2.5.3 の source の doc: 「Open a path with a default or specific program」。関連付けがエディタなら HTML のソースが開く）ので、採る条件は店の PC の `.html` の関連付けが印刷できるブラウザであることを Contract Probe で確かめること。Rust の API は IPC の capability を通らないので、capability を足さない（frontend の `opener:default` は URL と file の場所の表示だけで、local の file を開く許可を持たない）。HTML に入れる値は全部 HTML escape する。採るときは command を 42 に足す Gated Amendment を出す（56 UI-09a-D18）。書込みか `open_path` が失敗したら CMD は error を返し、UI は成功と扱わない（`open_path` の成功は OS に開くよう渡せたことだけで、印刷できたかは確かめない）。新しい依存は足さない
- **採らない**: PDF を作る依存の追加、Excel の file の出力（店が開いて印刷する手順が残る）、OS の印刷の API を Rust から呼ぶこと（OS ごとの code が要る）
- **文字と色**: 紙の上の文字は 9 pt 以上、色は使わない（意味のある色が無い）。紙ごとの並びは各画面の設計書が持つ

### 6.6 ダークモード見送り

**決定**: Phase 1〜4 で**ダークモード対応はしない**。

**理由**:
- 手芸店の**日中業務**が前提（朝開店〜夕方閉店）
- 実装・検証コストが増す（カラートークン全て2セット）
- GOV.UK の Do less 原則

**再検討トリガー**:
- 利用者から明示要望
- 夜間業務が発生（年末商戦の深夜業務等）
- OS全体ダーク強制時の可読性問題が実機で発生

### 6.7 画像アップロードUI（レシート画像）

- **対象画面**: UI-03 返品・交換（REQ-202）
- **UI**: ドロップゾーン + ファイル選択ボタン + プレビューサムネイル
- **保存**: 初回 UI-03 実装は既存 `saveReceiptImage` command に base64 bytes + extension を渡し、IO-06 `image_manager` がアプリデータ配下へ保存した相対パスを `return_records.receipt_image_path` に格納する
- **リサイズ**: 初回 UI-03 実装では圧縮・リサイズを行わない。現行 IO-06 は画像保存と相対パス管理のみを持つため、長辺1200px以下への圧縮は画像処理 crate と品質設定を含む別 Design Phase で扱う
- **プレビュー**: 保存前は共通 FilePicker が返す `PickedFile.bytes` から `Blob` を生成し、`URL.createObjectURL(blob)` で選択中ファイルを表示する（`src/features/return-exchange/ReturnExchangePage.tsx` 参照）。保存済み画像の `asset://` 表示は、返品詳細表示 / 画像再表示を実装する時点で Tauri 許可設定と合わせて設計する
- **削除**: 明示的な「画像を削除」ボタン、確認ダイアログ不要（再度アップロード可能）

### 6.8 CSV / TSV ダウンロードUI

- **保存方式**: Tauri ネイティブの保存ダイアログ（§6.5.4）でファイル保存先を利用者選択
- **ブラウザDL方式は不採用**: Tauri アプリでは不自然、保存先指定が効かない
- **適用場面**: 日次・月次売上CSV（REQ-501/502）、PLUタブ区切りテキスト（REQ-402）、変動履歴CSV（REQ-303）
- **PLUファイルの状態更新**: UI-08ではファイル生成・保存と `plu_dirty` 更新を分ける。保存キャンセル、保存失敗、PCツール投入失敗前は未反映を残し、Diff再書出しを可能にする。保存後に利用者が「この書出しを未反映から外す」を押した時だけ、prepare結果の対象商品を app-side exported state に更新する（D-027）。
- **PLUファイル形式**: UI-08 はCV17 1.1.1 `スキャニングPLU(商品)` import dialog に合わせて `.txt` を既定保存拡張子にする。中身はCP932 / CRLF / tab-delimited であり、ブラウザ側で文字列再エンコードしない。
- **外部ツールをまたぐ未完了状態**: UI-08 のようにアプリ外のPCツール / SDカード / レジ操作を挟む場合、画面を開きっぱなしにする前提にしない。保存済みだが確認未完了の状態は、履歴DBではなく軽量な復帰用 `localStorage` に最小メタデータだけを保持し、次回表示時に上部 Alert から継続または破棄できるようにする。PLUファイル本文、JAN、商品名、価格などのファイル内容は browser storage に保存しない。

<!-- reviewed: 2026-04-16 -->

### 6.9 環境変数設計（.env / VITE_ prefix 公開性）

#### セキュリティ前提

- **Vite `VITE_` prefix 変数はクライアントサイド JS バンドルに平文で埋め込まれる**。bundled output を開けば誰でも読める = **公開情報扱い必須**
- **Tauri デスクトップ配布 binary は逆アセンブル可能**。frontend 側に真の秘密は原理的に置けない
- **秘密情報が必要になった場合**（将来のバックアップ暗号化鍵 / クラウド同期等）は Rust 側 OS keychain (keyring crate) 経由が原則。frontend env には絶対に置かない
- D-194 の認証情報は Rust から OS の資格情報保管機能を使う。設定・DB・控え・ログ・例外文に残さない。店舗が違うときは送受信を止める。認証が切れてもローカルの入庫・計数・照会を止めない。

#### ファイル構成

| ファイル | git 管理 | 用途 | 値の性質 |
|---------|---------|------|---------|
| `.env.example` | commit | 変数一覧テンプレート、ヘッダコメントに公開性原則明記 | 値なし |
| `.env.development` | commit | dev 時デフォルト（`VITE_DEBUG=true`） | 公開可能値のみ |
| `.env.test` | commit | テスト時デフォルト（両方 false） | 公開可能値のみ |
| `.env.production` | commit | 本番ビルド時デフォルト（両方 false 強制） | 公開可能値のみ |
| `.env` | **gitignore** | 個人機固有上書き | 何でも書ける |
| `.env.local` / `.env.*.local` | **gitignore** | 環境別個人機上書き | 同上 |

Vite の読み込み順序は `.env` → `.env.{mode}` → `.env.{mode}.local` → `.env.local`（後勝ち）。

#### 命名規約

- `VITE_DEBUG` と `VITE_MOCK_MODE` は本番で有効化を禁止する予約名。現在のアプリはどちらも読まない。TanStack Query と Router の開発ツールは `import.meta.env.DEV` のときだけ表示し、環境変数による IPC のモック切替は行わない。
- `VITE_APP_VERSION`: `package.json` の version を `vite.config.ts` の `define` で注入（env ファイルには書かない、ビルド時固定）

**禁止命名**:

- `VITE_*_SECRET` / `VITE_*_KEY` / `VITE_*_TOKEN` / `VITE_*_PASSWORD` — バンドル公開されるため原理的にアウト

#### 型定義と値の判定

- 型定義: `src/vite-env.d.ts` に `ImportMetaEnv` interface を拡張
- `VITE_*` の文字列を真偽値として使う場合は **厳格 equality**（`=== 'true'`）で評価し、`'1'` / `'yes'` / 空文字等での意図しない true 判定を防ぐ

#### CI 静的検査

`scripts/check-env-safety.sh` を CI frontend job + pre-push hook に統合:

1. `.env.production` に `VITE_DEBUG=true` / `VITE_MOCK_MODE=true` が無いか（quote / case / trailing comment の bypass 経路に対応。本番で devtools / mock が動く事故防止）
2. `.env.{development,test,production}` の `VITE_*` 変数名に `SECRET` / `TOKEN` / `KEY` / `PASSWORD` が word boundary（underscore 区切り）で含まれないか（誤って VITE_ prefix で秘密を置く事故防止）— `.env.example` はドキュメント目的で除外
3. `.gitignore` に `.env` / `.env.local` / `.env.*.local` が記載されているか
4. `git ls-files` で `.env` / `.env.local` / `.env.*.local` が tracked になっていないか（subfolder 配下 `src-tauri/.env` 等や大文字含む `.env.Development.local` も対象）

失敗時は事故前提で block（CI red、pre-push reject）。pre-push では `scripts/ci/classify-changes.sh` の `env=true` で実行する。

**この検査の限界**:

- typo / うっかり対策であり、変数名を偽装した意図的リーク（例: `VITE_FOO=secret_abc`）は検出できない
- 秘密語の検出範囲は `SECRET` / `TOKEN` / `KEY` / `PASSWORD` のみ。複数形 (`KEYS` / `TOKENS`) や `AUTH` / `CREDENTIAL` / `PRIVATE` / `HASH` 等は現在未対応（必要時に `scripts/check-env-safety.sh` の `CHECK2_PATTERN` に追加）
- 秘密の本格管理は Rust 側 OS keychain (`keyring` crate) 経由が原則

<!-- reviewed: 2026-04-21 -->

### 6.10 Error Boundary 戦略（render 例外の最終防衛層）

7-8a の消化。render 中の未捕捉例外で operator を白画面に遭遇させないための全画面共通戦略。

- **UI-EB-D1（2 層構成・layout 保持優先）**: TanStack Router の router 単位 `defaultErrorComponent` で route component の render 例外を捕捉し、RootLayout（サイドバー + `<main>` 枠）を保持したまま `<main>` 領域に fallback を表示する。root route（`__root.tsx`）には別途 `errorComponent` を設定し、RootLayout 自体の render 例外という稀ケースを全画面 fallback（404 `notFoundComponent` と同型の配置）で捕捉する。npm 依存は追加しない（`react-error-boundary` 不採用 — Router 標準機構で要件を満たせるため。npm 供給網防御ルールとも整合）。
- **UI-EB-D2（fallback 画面の構成）**: (1) 日本語見出し「画面の表示中に問題が発生しました」、(2) 保存済みデータは失われていない旨の短い説明、(3) 操作導線 = 「再試行」（error boundary reset）と「ホームへ戻る」、(4) 技術詳細（`Error` の message）は折りたたみ表示。icon + 文言併用で色だけに依存しない（§5.5.1）。
- **UI-EB-D3（既存エラー経路との責務境界）**: `describeError`（§6.4 UI-ERR-D1 / D-053）は `CmdError`（backend IPC error）の日本語化専用であり、render 例外は対象外 — fallback は describeError を経由しない。query の `isError` 経路（ページ側 Alert / EmptyState 差し替え、02 ⑥）も従来どおりで、Error Boundary はこれらを代替しない。純粋に「throw が component tree を突き抜けた」場合の最終防衛層である。

<!-- reviewed: 2026-08-03 -->

### 6.11 未保存編集の離脱ガード（useUnsavedChangesWarning）

**表と入庫の離脱（D-191。§6.11 の UI-USW-D1〜5 を適用）**

- 単独表は未保存の変更を保護する。入庫は手動保存（TD-1460）。未保存の変更があるときだけ、アプリ内の移動・入庫一覧に戻る操作で「保存して移動」「編集を続ける」「破棄して移動」を提示する。保存版は削除しない。空の伝票での上書きは提示しない。外側クリックと Esc は編集続行と同じ。移動時の保存では元の行先を保持し、成功後だけ一度進む。取消・失敗で移動を解消する。
- 下書き保存中と確定処理中は編集と新たな移動を止める。×・Alt+F4 は「待つ」が既定で「閉じる」も選べる（TD-1413、2026-12-14）。保存途中の変更が残らない可能性、確定中なら次の起動で続きを開き、確定待ちと入庫済みの結果を確認することを示す。未送信・失敗時の破棄は、初回なら入力全部、保存済みなら最後の保存後の変更だけが対象。結果不明は残る範囲を断定しない。下書き保存の成否が不明な間はアプリ内の移動確認で再確認を案内し、入力に戻す。版の競合時は [61 §61.3](function-design/61-ui-receiving.md) の確認で手元の入力を保護する。上書きは選べず、外側クリックや Esc は編集画面に戻す。編集の継続を既定とする。確定結果が不明なときは、復帰に必要な識別子が保存されたことを確かめ、次回も照合から始める。
- 入庫は UI-USW-D3 (a) の排他を保ち、共通の hook が進行中と未保存のどちらか一方を扱う。保存済みの有無で文を変えても、終了時は dirty と同じ優先順・Esc の抑止・自動バックアップの扱いを保つ。処理中に DB を待つコマンドは main thread の外で実行する。
- Windows 終了・強制終了を防げるとは限らない。未保存の変更は失われる。最後に DB に残った版だけを復帰対象にする。手動保存前後の離脱、保存失敗・再開、更新を挟む照合を検査する。


7-8c の消化。手入力した未保存の編集内容を、確認なしの画面遷移で失わせないための共通 hook 契約。

- **UI-USW-D1（hook API）**: [`useUnsavedChangesWarning`](../src/hooks/useUnsavedChangesWarning.ts) は変更の有無と保護の種類を受ける。種類を省くと通常の未保存として扱う。form library 非依存（§2.7 の feature-local controlled state + Zod 方針に従い、dirty 判定は各画面が明示計算して boolean を渡す）。内部は TanStack Router `useBlocker`（`shouldBlockFn` + `withResolver`）+ `enableBeforeUnload` 連動（§55.7 importing ガードと同基盤）。画面側での `useBlocker` 直接使用は禁止し、sweep test で機械強制する（例外は進行中の処理のガードの hook だけで、止める対象と期間は UI-USW-D5 の 1、どの hook かは [55](function-design/55-ui-csv-import.md) §55.7〈日報取込みと控えの画面が共有する手で選ぶ EJ の `useImportEjFiles` を含む〉と、入出庫の記録の取消の hook を持つ [65](function-design/65-inventory-record-traceability.md) §65.5b〈D-163〉が名指す）。**保存成功時の誤発火防止（MUST）**: 派生比較で isDirty を導出する画面は、保存成功 mutation の `onSuccess` 内で navigate / 遷移導線の提示より前に、比較 baseline を提出値へ同期更新して isDirty を false 化する（69 `ThresholdSettingsPage` の `setSavedValues(submittedValues)` が正例）。保存後に result panel へ移りフォームを lock する画面は `isDirty = (入力差分) && !isFormLocked` の形で lock 状態を明示的に含め、result panel 内の遷移導線を block しない。同じ hook は同じ `isDirty` で native の window の close の止め（UI-USW-D5 の `useWindowCloseGuard`）も持つ。
- **UI-USW-D2（破棄確認ダイアログ）**: 入庫の未保存分の移動確認は上記の専用 Dialog（DSR-20 の本則）。それ以外の block 時は共通 AlertDialog を表示する — 見出し「編集内容が保存されていません」、説明「このまま移動すると、入力した内容は破棄されます。」、操作 = 「編集を続ける」（既定 focus）/「破棄して移動」（destructive）。DSR-07（不可逆操作のみ確認）に適合 — 未保存内容の破棄は復元不能。判断を曖昧な dismiss で終わらせない意図的 friction として Esc / 外側クリックを無効にし、DSR-20 の硬化条件に適合させる。実装は `onEscapeKeyDown` / `onPointerDownOutside` の明示 prop で `preventDefault()` する方式へ統一し、`onOpenChange` の非配線による暗黙硬化は禁止する。beforeunload 側は platform 既定ダイアログのみ（カスタム文言不可）。runtime の方式統一は後続 R3 で行う。
- **UI-USW-D3（適用範囲の分類軸）**: 適用対象 = 「利用者の手入力で構築され、保存前に画面遷移で失われると再入力が必要な蓄積編集 state を持つ画面」。除外 = (a) 進行中処理ガード既設（§55.7 所有、相互排他で併用しない）、(b) file・DB 等からの再実行で再導出可能な導出 state — 値の記入を伴わない選択 state を含む（取込み preview 系、整合性チェックの結果と補正対象選択）、(c) 行単位の即時 DB 保存で蓄積未保存が生じない画面（棚卸し）、(d) 外部ツールまたぎの専用復帰設計が所有（§6.5 PLU 書出し）、(e) 編集 state を持たない画面。適用画面は各 function-design の該当節に明記する。
- **UI-USW-D4（native の close は webview の離脱の止めの外）**: `enableBeforeUnload` は webview の beforeunload に連動するが、Tauri の native の window の close（×・Alt+F4）は beforeunload を経ない。native の close は UI-USW-D5 が止める。
- **UI-USW-D5（native の window の close の止め）**（実装は PR #250。[Plan Packet](plans/2026-11-13-window-close-guard.md)、[decision-log](decision-log.md) D-153。文言と範囲は owner の決定、repo 外の回答台帳 TD-689）: 進行中の処理を待つ間（対象と期間は下の 1 と [65](function-design/65-inventory-record-traceability.md) §65.5b）と未保存の入力がある間の × と Alt+F4 を止めて確認の窓を出し、それ以外はすぐ閉じる。
  1. 止めの集合: `src/lib/window-close-guard.ts` の module の 1 つの store。止めの hook は `useWindowCloseGuard(kind, active)` で、`active` の間だけ hook の instance ごとの鍵で種類を入れ、effect の cleanup で外す（StrictMode の二重の effect でも出し入れが対になる）。対象は [WindowCloseGuardKind](../src/lib/window-close-guard.ts) で定める。進行中（`z004-import`・`z004-rollback`・`daily-report-import`・`daily-report-rollback`、55 UI-07-D17 の一括の応答を待つ間の `sd-bulk-import`、手で選ぶ EJ の読込みから応答までを待つ間の `ej-import`、入出庫の記録の取消の応答と「状態をもう一度確かめる」の読取りを待つ間の `inventory-record-cancel`〈65 §65.5b、D-163〉、入庫の下書き保存と確定）と、未保存（通常・最後に保存した後の変更・下書きの保存結果が不明な場合）を区別する。UI-USW-D1 の hook と進行中の処理のガードの hook（55 §55.7・65 §65.5b）は、`useBlocker` と同じ条件で close の止めも持ち、sweep test が `useBlocker(` を呼ぶ file は全部 `useWindowCloseGuard(` も呼ぶことを強制する。hook は `@tauri-apps/api` を import しない。
  2. listener: 窓に 1 つ。`src/main.tsx` が render の前に 1 回だけ `onCloseRequested` を登録する（2 回目の呼出しは無視する）。page を読み直すと新しい page が登録し直す。登録の本体は全体を try/catch で包み、登録の失敗（`getCurrentWindow()` の同期の例外と、登録の Promise の reject の 2 種類を同じに扱う）で app の起動を止めない。失敗の後は、前の page の listener が Rust に残りうるかで扱いを分ける（tauri は page の読み直しで JS の listener の表を消さないので、前の page の listener が残っていると Rust が close を止め続け、新しい page の handler も `destroy` も走らない）:
     - 印: 登録を試す前に、`sessionStorage` の印（この webview で登録を試み、失敗で終わっていない）を読んでから書く。印は読み直しでは残り、アプリを起動し直すと消える。
     - 前の印が無い（起動して最初の page。前の page の listener は無い）: `console.warn` を出して印を消す。Rust は close を止めないので、× はそのまま閉じる（止めは無い）。
     - 前の印が有る（読み直しの後。前の page の登録が成功したか、結果が出る前に読み直された）: `console.warn` を出し、`destroy()` で窓を閉じる（× を待たずにアプリが閉じる。起動し直すと最初の page に戻る）。`destroy()` も失敗したら `console.warn` だけで、閉じられない窓が残る（下の 5 の抜け道）。
     - `sessionStorage` を読めないときは、印が無いものとして扱う（最初の page の失敗でアプリが勝手に閉じないことを優先する）。書けない・消せないときは、その例外を無視して登録を続け、読めた値で上の 2 つを分ける。
  3. 判定（同期）: (1) 確認の窓の component が mount されていなければ止めない（root の error の fallback〈UI-EB-D1〉の間を含む） (2) 集合が空なら止めない (3) 確認の窓が既に開いていれば止めるだけで何も変えない（2 回目の ×） (4) 進行中が 1 つでもあれば進行中の窓、そうでなく未保存があれば未保存の窓を開いて止める (5) どこかで例外なら止めない。止めないときは `onCloseRequested` が `destroy` で閉じる。
  4. 確認の窓（RootLayout に mount する 1 つの AlertDialog。DSR-07・DSR-20）:
     - 未保存（入庫の説明文は D-191 で上記の保存状況別に変更）: 見出し「編集内容が保存されていません」、説明「このまま閉じると、入力した内容は破棄されます。」、操作「編集を続ける」（既定 focus）/「破棄して閉じる」（destructive）。UI-USW-D2 と同じ硬化（Esc と外側の click で閉じない。`onOpenChange` は「編集を続ける」と同じ処理へ配線し、Esc は `onEscapeKeyDown` の `preventDefault` で止める。DSR-20）。「編集を続ける」で入力は残る。route の移動の確認の窓（UI-USW-D2）が出ている間に × を押したときは、close の窓をその上に出す（判定の (3) は close の窓だけを見る）。「編集を続ける」は close の窓だけを閉じて route の窓を残し（route の blocker の状態は変えない）、「破棄して閉じる」は `destroy()` を呼ぶ。進行中の止めは route の窓を出さないので、2 つの窓が重なるのは未保存のときだけ。
     - 進行中: 操作「待つ」（既定 focus）/「閉じる」（destructive。取込み・取消を commit の前で打ち切りうる操作なので、DSR-20 の destructive Action として「待つ」と区別する）。Esc は「待つ」と同じ（`onOpenChange` 経由で確認の窓だけを閉じ、アプリの窓は閉じない）。外側の click では閉じない（ほかの AlertDialog と同じ。DSR-20 の「AlertDialog 系の制約」のとおり overlay の click は配線しない）。取込みと取消は単一の transaction なので、「閉じる」で閉じた時点が commit の前なら取込み（取消）は無かったことになり（取り込んだ記録に行が無い・取消済みにならない。起動し直してもう一度行う）、commit の後なら済んでいる（transaction の外で best-effort に書く操作ログだけは欠けることがある）。半端な状態は残らないが、どちらになったかは閉じた後の画面からは分からないので、説明が確かめる所と、commit の前に閉じていたとき（記録に無い・取消済みでない）にもう一度行うことを言う。文言は種類ごとに次のとおり:

       | 種類 | 見出し | 説明 |
       |---|---|---|
       | `z004-import` | 取込みの途中です | 取込みが終わるまでお待ちください。終わると閉じられます。いま閉じると、取り込めたかどうかをこの画面で確かめられなくなります。閉じたときは、次にアプリを開いてから「売上データ取込み」の「商品別CSV取込み（Z004）」タブの「取り込んだ記録を見る」で確かめてください。記録に無ければ、もう一度取り込んでください。 |
       | `z004-rollback` | 取消の途中です | 取消が終わるまでお待ちください。終わると閉じられます。いま閉じると、取り消せたかどうかをこの画面で確かめられなくなります。閉じたときは、次にアプリを開いてから「売上データ取込み」の「商品別CSV取込み（Z004）」タブの「取り込んだ記録を見る」で、取消済みかを確かめてください。取消済みでなければ、もう一度取り消してください。 |
       | `daily-report-import` | 取込みの途中です | 取込みが終わるまでお待ちください。終わると閉じられます。いま閉じると、取り込めたかどうかをこの画面で確かめられなくなります。閉じたときは、次にアプリを開いてから「売上データ取込み」の「日報取込み」タブの「取り込んだ日報の記録を見る」で確かめてください。記録に無ければ、もう一度取り込んでください。 |
       | `daily-report-rollback` | 取消の途中です | 取消が終わるまでお待ちください。終わると閉じられます。いま閉じると、取り消せたかどうかをこの画面で確かめられなくなります。閉じたときは、次にアプリを開いてから「売上データ取込み」の「日報取込み」タブの「取り込んだ日報の記録を見る」で、取消済みかを確かめてください。取消済みでなければ、もう一度取り消してください。 |
       | `sd-bulk-import` | 取込みの途中です | 取込みが終わるまでお待ちください。終わると閉じられます。いま閉じると、どこまで取り込めたかをこの画面で確かめられなくなります。日報と商品別の売上は 1 つずつ確定するので、一部だけが入っていることがあります。閉じたときは、次にアプリを開いてから「売上データ取込み」の「日報取込み」タブで同じ SD を読み直し、「まとめて取り込む」が押せればもう一度押してください。取り込み済みの日報・商品別の売上・控えは二重に入りません。 |
       | `ej-import` | 取込みの途中です | 取込みが終わるまでお待ちください。終わると閉じられます。いま閉じると、取り込めたかどうかをこの画面で確かめられなくなります。閉じたときは、次にアプリを開いてから「レシートの控え」の「EJ のファイルを選んで取り込む」で同じファイルをもう一度選んでください。取り込み済みの控えは二重に入りません。 |
       | `inventory-record-cancel` | この画面を閉じますか | 閉じた後は、次にアプリを開いてから「入出庫履歴」でこの記録を開き、取消済みかを確かめてください。取消済みでなければ、もう一度取り消してください。 |

       `sd-bulk-import` は日報・Z004 ごとの TX で確定する（37 §37.10 BIZ-08-D7）ので、上の「半端な状態は残らない」は当たらない（止まる前に確定した日報は残る）。閉じた後は読み直し、押せれば押し直す（確定済みの項目は飛ばされる）。押せないこと・結果の文が無いことから取込みの完了を言わない（owner の決定、repo 外の回答台帳 TD-839）。`ej-import` は 1 つの TX（37 §37.11 手順 4）だが、手で選んだ file は SD の読み直しでは読まれないので、同じ file を選び直す。`ej-import` は日報取込みタブ（55 UI-07-D17）と控えの画面（UI-09c-D5）の 2 つから出るので、戻り先はどちらから閉じても当たる控えの画面の「EJ のファイルを選んで取り込む」（控えの画面の下に常に置く）にし、Alert や結果の文の有無を条件にしない（最大の番号の後ろの控えが入っていないことは `list_ej_number_gaps` の欠けに出ない。取り込み済みなら二重に入らないので、選び直して害が無い）。`inventory-record-cancel` は取消の応答を待つ間にも、「状態をもう一度確かめる」の読取りを待つ間（取消済みと確かめた後のこともある。65 §65.5b）にも出るので、取消が途中とも終わったとも言わず、待つ文を置かない（TD-839）。

       「取り込んだ日報の記録を見る」は「日報取込み」タブの上の link（55 §55.12 UI-07-D19）。
     - 自動で閉じる: 開いている確認の窓の種類が集合から無くなったら、種類を問わず確認の窓を閉じる（同じ種類の止めが 2 つ以上あれば、全部外れたとき。閉じるのは確認の窓だけで、アプリの窓は閉じない。別の種類が外れても、開いている窓はそのまま）。進行中の窓はその処理が終わると閉じ、その後の × で閉じられる。未保存の窓も、`dirty` が集合から全部外れると（`isDirty` が false になった・止めの hook を持つ画面が unmount された）閉じる。止める理由の無くなった確認を残さない（残すと、未保存の入力が無いのに「破棄して閉じる」を問う窓が出たままになる）。
     - 「破棄して閉じる」「閉じる」は `getCurrentWindow().destroy()` を呼ぶ。拒まれたら確認の窓を閉じ、error の Toast で「閉じられませんでした。もう一度 × を押してください。」を出す。
  5. fail-open: 止めの仕組みが壊れたとき（登録の失敗・判定の例外・確認の窓の不在）は止めずに閉じる。閉じられない窓を作らないことを、止めることより優先する。閉じる側への倒れ方は 2 種類: × がそのまま閉じる（最初の page の登録の失敗・判定の例外・確認の窓の不在）と、アプリが自分で窓を閉じる（読み直しの後の登録の失敗。上の 2）。抜け道: (a) JS の thread が固まると handler が走らず閉じられない（タスクマネージャーが要る）。(b) 読み直しの後、新しい page が登録するまでの短い間の × は効かない。(c) 読み直しの後の登録の失敗で `destroy()` も失敗したとき、またはそのとき `sessionStorage` の印が無かったとき（読めなかった、前の page が書けなかった）は、閉じられない窓が残る。印は `sessionStorage` が page の読み直しでは残り、アプリを起動し直すと消えることに依る（起動し直しても残るなら、最初の page の登録の失敗でアプリが自分で閉じる）。この前提は Contract Probe（2026-11-15、owner の Windows の開発用の PC。PR #250 の issuecomment-6880088967、手順 1〜5 が全部 PASS）の手順 5 で成り立った: probe 用の build で、起動し直した直後は印が無く、F5 の後は有った。probe の build は probe 用の listener を置いた使い捨てで、実装の listener が読み直しの後に登録し直して × で閉じられること（Plan Packet の L3-6）を含め、実装を Windows の実機で見る L3-1〜L3-6 は未確認（外れたら設計へ戻す）。(d) main thread が塞がっている間の × は処理されない（下の 8）。約 5 秒を超えて塞がると、OS がプログラムを閉じるかを聞く窓を出しうる（そこで閉じても、データは 4 のとおり commit の前か後のどちらか）。(e) 取込み・取消の途中に page を読み直して離れると（リロード等の離脱の確認で離れる側を選ぶ）、止めの集合は新しい page で空に戻り、その後の × は確認なく閉じる（Rust の側に状態を持たないため。データは 4 のとおり commit の前か後のどちらかで、半端にならない）。
  6. 権限: `src-tauri/capabilities/default.json` に `core:window:allow-destroy` を持つ（listener を 1 つでも置くと Rust が close を止め、閉じるのは常に JS の `destroy` になるので、無いと全部の close が失敗する）。test が行を見張る。`allow-close` 等は足さない（`close()` は `CloseRequested` をもう一度出す）。
  7. 範囲: 取込み・取消・入庫の下書き保存と確定、未保存の入力を対象とする。ほかの進行中の処理（バックアップの作成・復元、PLU の書出し等）は、要ると分かった lane で `useWindowCloseGuard` の 1 行を足し、その処理の command を main thread の外に置く（下の 8）。Windows のサインアウト・シャットダウン・タスクマネージャーでの終了は対象外。route の移動と beforeunload の止め（UI-USW-D1・D2、55 §55.7）は変えない（close の止めは別の経路で、置き換えではない）。
  8. 実行の thread: [入庫の下書きと確定](function-design/44-cmd-inventory.md) と [商品の表](function-design/40-cmd-product.md) のコマンドは DB の応答待ちで閉じる操作を止めないよう非同期で実行する。進行中の止めがかかる command（`commit_csv_import`・`rollback_csv_import`・`commit_daily_report_import`・`rollback_daily_report_import`・`commit_register_sd_bulk_import`・`import_ej_files` と、入出庫の記録の取消の `cancel_inventory_record`〈[44](function-design/44-cmd-inventory.md) §23.7b、D-163〉）は `#[tauri::command(async)]` で定義する（[41](function-design/41-cmd-pos.md) §17.2、[45](function-design/45-cmd-daily-report-import.md) §45.4・§45.6c。[43](function-design/43-cmd-settings-log.md) §43.8.2 の「実行の thread」と同じ形）。控えの画面（UI-09c）の閲覧の 3 command（`list_ej_records`・`find_ej_records_by_no`・`get_ej_record`）も、読むだけだが同じ画面の `import_ej_files` が DB の Mutex を持つ間に main thread で Mutex を待つと × の確認の窓が止まるので `(async)` にする（45 §45.4）。async の無い command は main thread で動き、動いている間は window の event が処理されないので、× を押しても確認の窓を出せず、「閉じる」も効かない。これらの command が DB の Mutex を持つ間に、main thread で動く別の command が DB の Mutex を待っても同じく塞がる。そのため、進行中の止めが集合にある間は、(a) 共通レイアウトの自動バックアップの確認は command を呼ばず（[68](function-design/68-ui-backup-restore.md) UI-11b-D13）、(b) 売上データ取込みのタブを切り替えられない（[55](function-design/55-ui-csv-import.md) §55.7。flow が unmount されると止めが集合から外れ、command の途中の × が確認なく閉じる）。止めの有無に依らず、`QueryClient` の既定は queries と mutations の `networkMode: "always"` にする（§2 の TanStack Query の補強事項の 4。owner の決定、repo 外の回答台帳 TD-705）。既定の `"online"` のままだと 2 つ起きる。回線が切れた（window の `offline` の event）後に始めた取込み・取消は、回線が戻るまで command が送られないまま応答待ちになり、進行中の窓の「…が終わるまでお待ちください。終わると閉じられます。」が成り立たない（Z004 の取消は、確認の窓の読取りが止まって「取り消す」を押せない）。取消の途中に回線が戻る（`online` の event）と、同じ画面に mount されている stale な query（CSV取込みの詳細、日報の取込みの記録の一覧）が取り直され、その command が DB の Mutex を待って main thread を塞ぐ。`"always"` では query も mutation も回線の状態で止まらず、回線が戻ったときの再取得も既定で起きない。全画面の読込みと保存に及ぶ（回線が切れていても、切れていないときと同じに動く）。WebView2 が回線の断で `offline` の event を出すかは未確認（出さないなら、既定を変える前と後で振舞いは同じ）。それでも main thread が塞がったとき（進行中に入る直前に送られた command が後から届いた等）は、これらの command が終わるまで × が効かず、終わった後に処理される（取込み・取消は済んでいる。async にする前と同じ振舞い）。進行中の止めの間に周期や裏で DB の command を呼ぶものを足すときは、(a) と同じく止めの間は呼ばないか、その command を main thread の外に置く。「閉じる」が呼ぶ `destroy()` は tauri の async の command で、async runtime の worker が 1 つ空いている要がある（worker の数は PC の論理 core の数）。
  - 理由と棄てた案: 止めが active の間だけ listener を置く案は、読み直しの後に古い listener が Rust に残って新しい page が登録しないので閉じられない窓を作る。Rust の `on_window_event` で flag を見る案は command・DTO・bindings と未保存の変化のたびの IPC が要り、module の初期化で 1 つ置く形で読み直しも閉じられるので要らない。router の内部の `getBlockers` を読む案は公開の型に無く種類も分からない。画面ごとに listener を置く案は順序と解除が食い違い、2 回 `destroy`・2 枚の窓になる。読み直しの後に前の page の listener を `unlisten` する案は、listener の id を得るにも外すにも event plugin の内部の command を直接呼ぶ要がある（公開の `onCloseRequested` は id を返さない）。登録の失敗でいつも `destroy()` する案は、最初の page の失敗（× がそのまま効く）でアプリが起動のたびに閉じる。これらの command を sync のままにする案は、取込み・取消の途中の × に確認の窓を出せない。`check_auto_backup` を async にする案は、バックアップの実行の thread を変え、止めの無い × で自動バックアップが途中で切れる経路を作る（43 §43.8.2 が見直しを範囲の外に置いた契約）。`QueryClient` の既定に `refetchOnReconnect: false` だけを足す案は、回線が戻ったときの再取得は止まるが、回線が切れた後に始めた取込み・取消が送られないまま残る（`networkMode: "always"` なら両方が消え、`refetchOnReconnect` の明示も要らない）。

<!-- reviewed: 2026-11-14 -->

### 6.12 class の上書きの罠

共通部品の class を呼出し側で足すときに、typecheck・lint・test が全部 green のまま実 render でだけ崩れる 2 つの型。どちらも owner の Windows native L3 で見つかった。

1. **variant 付きの class は同じ variant で上書きする**: 共通 primitive が size・state の variant 付きの class を持つとき（例 `src/components/ui/alert-dialog.tsx` の `data-[size=default]:sm:max-w-lg`）、呼出し側の素の utility class（例 `sm:max-w-3xl`）は属性 selector の分だけ詳細度で負けて効かない。呼出し側も同じ variant 修飾子を付ける（例 `data-[size=default]:sm:max-w-3xl`。PR #15、2026-08-29、[packet](archive/plans/2026-08-29-ui-polish-batch.md) の owner L3-lite round 3 の是正）。一覧の選択行を `data-[state=selected]:` で固定する例は [catalog](design-system/02-component-catalog.md) の ⑫ 行インライン展開の使用トークンが持つ。
2. **TanStack Router の `Link` は class の衝突を解かない**: `Link` は base の `className` と `activeProps`（と `inactiveProps`）の `className` を空白でつなぐだけで、tailwind-merge を通さない（`@tanstack/react-router` の `dist/esm/link.js` の className の組み立て。1.168.23 での観測で、lockfile の版 1.170.5 の file は手元で確かめていない）。base と `activeProps` に同じ CSS property の class（例 base の `border-l-transparent` と active の `border-l-primary`）を置くと両方が DOM に残り、生成 CSS の出現順で負けた側が見えない。RTL の `toHaveClass` も、`cn()`（tailwind-merge）を通る別の経路の検査も素通りする（PR #28、2026-09-02、[packet](archive/plans/2026-09-02-ui-current-location-accent.md) の L3 FAIL）。衝突する property は片側だけに置き、「active のときに負け側の class が共存しない」負の assert を test に足す。

### 6.13 文字の欄の右クリックのメニュー

右クリックで WebView2 の元のメニューを、文字の欄の中では「切り取り」「コピー」「貼り付け」「すべて選択」の 4 項目に絞り、欄の外では出さない（owner の決定、repo 外の回答台帳 TD-905・TD-984・TD-1030・TD-1031・TD-1034〜TD-1039。[decision-log](decision-log.md) D-184、[Plan Packet](plans/2026-11-25-context-menu.md)）。根拠の原則は [03-philosophy](design-system/03-philosophy.md) の *Effortless*（コンテキストメニュー等の Windows 慣習を踏襲）。実装は `src-tauri/src/context_menu.rs` で、Windows だけ、`run()` の `.setup` が診断ログの初期化の後に `main` の webview の `ICoreWebView2_11` に `ContextMenuRequested` の handler を登録する。frontend は右クリックを止めない。Windows 以外（開発の Linux の WebKitGTK）は元のメニューのまま。

- **UI-CTX-D1（欄の中は元のメニューの 4 項目・欄の外は出さない）**: 文字の欄（D2）の中の右クリックでは、WebView2 の元のメニューから区切り線と、Name が `cut`・`copy`・`paste`・`selectAll` でない項目（`inspectElement`・`moreTools`・`print`・`pasteAndMatchStyle`・`redo`・`undo`・`emoji`・`other` ほか。綴りは PR #309 の試しの実機の実測）を消し、「切り取り」「コピー」「貼り付け」「すべて選択」の 4 つだけを区切り線なしで出す。欄の外（見出し・表・余白・ボタン・確認の窓の本文）では handler が Handled にして何も出さない。項目の表示名・並び・横のキーの案内は WebView2 の元のまま。欄の外の文字をメニューでコピーすることはしない（Ctrl+C は今のまま効く）。元に戻す・やり直しの項目は出さない（O3 = a）。登録に失敗したとき（WebView2 Runtime が `ICoreWebView2_11` の要る 1.0.1185.39 より古い、COM の呼出しの失敗）は診断ログに `warn` を残し、その起動の間は元のメニューが全部出る（D-184、TD-1037）。touch・pen の長押しは WebView2 に任せる（TD-1039）。
- **UI-CTX-D2（欄かどうかと押せる・押せないは WebView2 が決める）**: 文字の欄かどうかは WebView2 の `ContextMenuTarget().IsEditable()` で決め、自前の判定を書かない。日付・月・時刻の欄は WebView2 が書き込める欄と見てメニューが出ても受け、出なくても受ける（TD-1034。前の O2 = a〈何も出さない〉を置き換える）。読取り専用・`disabled`・空の欄で出る・出ない、項目が押せる・押せないと、何もコピーしていない・画像だけのときの「貼り付け」は WebView2 の元のメニューに任せ、toast は出さない（TD-1035・TD-1036）。
- **UI-CTX-D3（操作は WebView2 の元の命令・開き直し）**: 4 項目の操作は WebView2 の元の命令で、handler は項目を消すだけで残す 4 項目に触れない（切り取り・貼り付けは Ctrl+X・Ctrl+V と同じ元の命令で、欄の `input` event・`maxLength` に届く見込み。Windows の L3 で確かめる）。メニューを開いたまま同じ欄の別の位置か別の欄を右クリックすると、1 回でその位置にその欄のメニューが開き直り、そこで選んだ操作は最後に右クリックした欄だけに効く（TD-974・TD-977。WebView2 の元のメニューで合わなければ、操作と結果を owner に返して決める）。「貼り付け」で WebView2 の許可の窓（TD-952）は出ない見込み（元の命令は Web の clipboard の API の許可を通らない。Windows の L3 で確かめる）。
- **UI-CTX-D4（キーボード・選択の色）**: メニューキー・Shift+F10・矢印・Enter・Esc と、メニューが出ている間も欄の選択の色が残ることは WebView2 の元のメニューのまま（キーで開いたメニューも D1 の handler を通る）。ショートカット一覧（54）に Shift+F10 は足さない。

<!-- reviewed: 2026-12-03 -->

---

## 7. リスクと保留事項 / 更新履歴

### 7.1 Phase 1 着手時に決定する事項

#### ルーティング選定: TanStack Router vs React Router v7（Plans.md 7-4）

**比較表**（2026-04-20 追記、実機試行は別セッション）:

| 評価軸 | TanStack Router | React Router v7 |
|--------|-----------------|-----------------|
| 型安全性 | ネイティブ TypeScript、route param が型推論 | `type-safe-routes` 等の補助が別途必要 |
| TanStack Query 統合 | 同一作者、`loader` ↔ Query の親和性高 | 独立。ブリッジコードが必要 |
| 学習コスト | 新しめ、情報量は React Router より少 | 業界標準、情報量豊富 |
| バンドルサイズ | 大きめ | 小さめ |
| エコシステム成熟度 | 活発、devtools 充実 | 業界標準、長期安定 |
| 本プロジェクト適合性 | ★★★（Query と同期しやすい業務UI 向き） | ★★ |

**判定プロセス（別セッションで実施）**:
1. 別 branch に TanStack Router を install → UI-12 のサイドバー遷移を実装（2h）
2. 詰まったら React Router v7 で同じ範囲を実装して両方の感触を記録
3. 決定結果 + 根拠を本節に「決定: ○○ / 根拠: ○○」として追記

**暫定傾斜**: TanStack Query を採用済み（§2.5）のため、同一作者の TanStack Router と `loader` 経由で自然に統合できる利点が大きい。ただし Tauri + WebView2 でのバンドルサイズ影響を実機で確認してから最終判定。

**決定: TanStack Router v1.168.23 採用**（2026-04-20）

根拠（優先度順）:
1. 型安全な URL パラメータ（compile-time 検証）、19 画面規模でリファクタリング耐性優位
2. TanStack Query との同作者による自然な統合（`router context: { queryClient }` + `loader` 経由）
3. ファイルベース routing の DX（`src/routes/products.$productCode.tsx` → `/products/:productCode` 自動マップ）
4. バンドルサイズ差 0.6 kB gzip は Tauri 起動時間支配環境で無視可能（TanStack 114.78 / React Router 115.39 kB gzip）
5. 自動 code-splitting（route 単位で chunk 分離、Phase 4 の 19 画面実装で効果大）

詳細根拠・実測データ・Option B 棄却理由は [ADR-001](research/2026-04-20-router-adr.md) 参照。
両 spike branch は比較資産として remote 保持: `spike/router-tanstack` / `spike/router-react-router`。

#### Storybook 導入判断

- **採用する場合**: shadcn/ui コンポーネントのカタログ化 + デザインシステム視覚確認
- **見送る場合**: プロジェクトが1人運用で、コンポーネントの共有先がないため過剰になる可能性
- **判定タイミング**: Phase 1 の UI-12 共通レイアウト完成後。コンポーネント数が10個を超えたら採用

**決定（2026-08-12、D-068）**: **不採用**。形式基準（コンポーネント 10 超）は満たすが、1人運用 + agent 駆動開発でカタログの閲覧者が不在（見送り条件が現実化）、品質保証は RTL + mutation + Windows native L3 で成立済み、D-030 常設ガード下の大型 devDep 追加は便益に見合わない。詳細は decision-log D-068。

### 7.2 Phase 2 完了時判定 / 保留事項

#### E2E テスト範囲

- **選択肢A**: 毎日使う5画面のみ E2E で「CSV取込み→在庫確認→売上レポート」の1フロー
- **選択肢B**: 全画面 E2E（Phase 4 終了後）
- **選択肢C**: E2E 完全見送り、Vitest + 実機手動テストで代替

**決定（2026-06-07 / Phase 2 8-9）**: Phase 2 tag gate では **選択肢C** を採用する。日常利用 5 画面は code-complete / route active 済みで、各 PR の Vitest + React Testing Library による role / text / state / structure 検証と、H-6 Windows native 5 画面通し利用者確認で完了判断に必要な証跡を満たした。現時点で Playwright / Tauri E2E を追加すると、依存・環境・CI 運用のコストが Phase 2 completion gate としては過剰になる。

**評価タイミング**:
1. global text-size / display-scale option の実装プラン作成時: 全画面横断の表示崩れを検知する smoke E2E / screenshot diff の要否を確認する（2026-06-07 follow-up では targeted RTL + Windows native L3 を採用し、smoke E2E は D-164 で E-1 として始めた）
2. Phase 3 の最初の画面横断 workflow 実装プラン作成時: CSV 取込みから商品・在庫・売上へまたがる smoke E2E の要否を確認する
3. Phase 4 完了後、`v1.0.0` 候補を切る前: 全画面 E2E（選択肢B）まで広げる必要があるか再判断する

**臨時再検討トリガ**: 画面横断 regressions が複数 PR で続いた場合は、上記タイミングを待たずに選択肢A相当の smoke E2E を再評価する。

#### 視覚回帰テスト

- **Chromatic**: Storybook 採用時のみ検討、ただし月額コスト（Storybook は D-068 で不採用のため対象外）
- **Playwright スクショ**: E2E 採用時に追加コスト小で導入可
- **見送り**: Phase 2 デモで「見た目が毎回同じ」が重視されなければ不要

**決定（2026-06-07 / Phase 2 8-9）**: Phase 2 tag gate では見送り。H-6 Windows native 5 画面通し確認では商品コードが小さい点以外の視認性問題はなく、商品コード readability は global text-size / display-scale option と合わせて調整する follow-up として分離し、表示の大きさの option（`src/components/layout/useDisplayScale.ts`）で対応した（[DEV_SETUP_CHECKLIST](DEV_SETUP_CHECKLIST.md) の 8-0、PR #77）。Phase 2 completion gate では、設計書・テスト・実利用者確認で一貫性を担保する。

**評価タイミング**:
1. global text-size / display-scale option の実装プラン作成時: typography / density / status 表示の横断変更に対して lightweight screenshot diff が必要か確認する（2026-06-07 follow-up では新規 screenshot-diff gate は追加せず、targeted RTL + Windows native L3 で確認する）
2. ~~Storybook 採用判断時: Chromatic の費用対効果を確認する~~（Storybook 不採用確定 = D-068 により評価不要）
3. E-1（D-164）では screenshot を入れない。視覚回帰は下の臨時再検討トリガで再評価する

**臨時再検討トリガ**: 視認性・表示崩れ・状態色の regressions が複数 PR で続いた場合は、上記タイミングを待たずに visual regression を再評価する。

#### CSV取込みフローの状態管理

**採用済 (UI-07 PR #60 確定、2026-05-13)**: `useReducer + discriminated union + 画面ローカル hook (useCsvImportFlow)`。Zustand / XState のいずれも採用せず。

**採用根拠**:
- Zustand 未導入を `rg '"zustand"' package.json` = 0 件で実証（Phase 2 8-2 plan verify、本 PR で初導入回避）
- 状態数 6（idle / parsing / preview / importing / result / error）の直線フロー、並行 / cancel / resume なし → useReducer で十分
- discriminated union × reducer 純関数で TypeScript 型安全分岐 + Phase 1 7-7 Vitest 着手後に副作用ゼロで test 可能（54 組合せ）
- React 19 + TypeScript 標準パターンで追加依存ゼロ

**再検討トリガ**:
- 状態管理 Zustand 再検討: 画面横断で共有 UI state が発生（例: 取込み履歴一覧と取込み実行画面の同期）、cancel / retry / resume が複数画面で要求
- 状態管理 XState 再検討: 並行状態（例: parse と progress 通知の並走）が発生、状態図テスト資産化のニーズが顕在化

詳細根拠: [function-design/55-ui-csv-import.md §55.2 React State](function-design/55-ui-csv-import.md) / [docs/archive/plans/2026-05-13-phase-2-ui-07.md §2 確定 1](archive/plans/2026-05-13-phase-2-ui-07.md)。

#### IPC ストリーミング（Tauri channel）

**判定 (UI-07 PR #60 確定、2026-05-13)**: 不採用。`Loader2 + animate-spin` indeterminate spinner + 状態文言（"解析中…" / "取込み中…数百行で約 N 秒"）で代替。

**不採用根拠**:
- commit は単一 SQLite TX で 200ms / 500 行程度に収束（BIZ-03 設計）、partial progress 表示は rollback 時に誤認を招く
- parse-validate も 1-3 秒で完結する想定、channel + 進捗計算のオーバーヘッドが体感メリットを上回らない
- channel API 初導入は Rust 側 + frontend 側 + capabilities の 3 段拡張、UI-07 単独投入は scope 過剰

**再検討トリガ** (5 条件、いずれか該当で channel 採否を再評価):
- CSV 行数が**数万行規模**に伸びる業務変更（現状 1 日 ~500 行）
- parse-validate 実測が**平均 2 秒超**で利用者の体感に支障（Phase 2 完了時の利用者デモで実測判定）
- **cancel / pause / resume** 機能要求が顕在化（現状 commit 単一 TX のため abort 不可能）
- **画面外監視**ニーズ（例: バックグラウンド取込みの進捗通知）
- **UI-10 棚卸し**の長時間カウント処理で channel を採用する設計に決まった時、共通基盤として CSV 取込みにも展開

詳細根拠: [function-design/55-ui-csv-import.md §55.6 ローディング表示](function-design/55-ui-csv-import.md) / [docs/archive/plans/2026-05-13-phase-2-ui-07.md §2 確定 2](archive/plans/2026-05-13-phase-2-ui-07.md)。

### 7.3 japanese-webdesign Skill の正式採用検討

現在は観点借用のみ。正式採用（Skill インストール + プロジェクト設定）への移行条件:

| 条件 | 判定 |
|------|------|
| DL数 1000 超 | 現時点 111 |
| 第三者の技術記事による評価複数 | 現時点不明 |
| 本プロジェクトでの適用事例が章4.6.3 で5件以上蓄積 | Phase 2 完了時点で再計測 |

**再検討タイミング**: Phase 2 完了時点 + 各 Phase 末の STEP 5 再訪タイミング

### 7.4 更新履歴

| 日付 | 内容 | 担当 |
|------|------|------|
| 2026-12-23 | 色・書体・窓の大きさ・選んだ所を新しい UI の土台に合わせた（§1 の表、§2.2、§3.5 の窓の最小 1024×680 と `preventOverflow`、§5.4 の focus ring。D-198、[Plan Packet](plans/2026-12-23-ui-foundation-colors-menu.md)） | Claude（Opus 5.6） |
| 2026-12-03 | §6.13「文字の欄の右クリックのメニュー」（UI-CTX-D1〜D4）を新設した（WebView2 の元のメニューを `ContextMenuRequested` で文字の欄の 4 項目に絞り、欄の外では出さない。owner の決定 TD-905・TD-984・TD-1030・TD-1031・TD-1034〜TD-1039。context-menu の実装、PR #309。D-184） | Claude（Opus 5.5） |
| 2026-12-02 | §2.5 の D-052 に C28（`wholesalerSave`。問屋の追加・変更）を足した（翌年の仕入れ、PR #316、D-178。[Plan Packet](plans/2026-11-30-stocktake-next-year-purchases.md)） | Claude（Fable 5.2） |
| 2026-12-02 | §2.5 の D-052 の C26 に C8 の key のうち C10 と重ならないものを足し（entry と handler の数は変わらない）、UI-USW-D5 の 4 の `sd-bulk-import` の文と表の下の段落を、一括が日報と商品別の売上（Z004）を 1 つずつ確定する形に直した（z004-sd-bulk-b の実装、PR #310。[Plan Packet](plans/2026-11-26-z004-sd-bulk-b.md)） | Claude（Opus 5.5） |
| 2026-11-25 | §2.5 の D-052 に C26（`sdBulkImport`）・C27（`ejImport`）と C10 を変えない理由を足し、entry と handler の数を実測で直した。UI-USW-D1 の例外の名指しに手で選ぶ EJ の共有の hook を、UI-USW-D5 の 4 の `ej-import` の文と表の下の段落を 2 つの画面のどちらでも当たる形に、8 に控えの閲覧の 3 command を足した（ej-receipts-a2 の実装、PR #305。[Plan Packet](plans/2026-11-24-ej-receipts-a2.md)） | Claude（Opus 5.5） |
| 2026-11-20 | UI-USW-D5 の 1 の種類と 4 の表に `sd-bulk-import`・`ej-import`（55 UI-07-D17 の一括と手で選ぶ EJ の応答を待つ間。一括は日報ごとの TX なので閉じた後は読み直して押し直す。取込みの完了を言い切らない、TD-839）を、8 の command の一覧に `commit_register_sd_bulk_import`・`import_ej_files` を足した（sd-bulk-ej-runtime-a1 の実装、PR #294。packet の Design Readiness の (1)・(5)） | Claude（Opus 5.5） |
| 2026-11-15 | UI-USW-D5 の 4 に、進行中の窓の「閉じる」が destructive であることと、開いている確認の窓の種類が集合から無くなったら種類を問わず自動で閉じること（`dirty` を含む）を書いた（実装は変えていない）。5 の (c) の `sessionStorage` の前提の「実機では未確認」を、Contract Probe の結果（PR #250 の issuecomment-6880088967）への参照に置き換え、実装の L3-1〜L3-6 は未確認と分けた（window-close-guard の Final Review round 1 の裁定 2・3、PR #250 の issuecomment-6894747718。D-153） | Claude（Fable 5.2） |
| 2026-11-15 | UI-USW-D1・D4・D5 と §2 の TanStack Query の補強事項の 4 の「未実装」の注を外した（window-close-guard の実装、PR #250。止めの集合 `src/lib/window-close-guard.ts`、listener `src/lib/window-close-listener.ts`、確認の窓 `src/components/layout/WindowCloseDialog.tsx`、`QueryClient` の既定 `src/lib/query-client.ts`。D-153） | Claude（Fable 5.2） |
| 2026-11-14 | UI-USW-D5 の 8 と §2 の TanStack Query の補強事項の 4 の `QueryClient` の既定を、`refetchOnReconnect: false` から queries と mutations の `networkMode: "always"` に置き換えた（回線が切れた後に始めた取込み・取消・保存が止まらない。全画面に及ぶ。owner の決定 TD-705。window-close-guard の計画の review の closure round 3 の是正、PR #250。未実装の注は実装の PR で外す。D-153） | Claude（Fable 5.2） |
| 2026-11-14 | UI-USW-D5 の 2（登録の本体の try/catch と、読み直しの後の登録の失敗で `destroy()` する扱い）・4（route の窓との重なり、進行中の窓は外側の click で閉じないこと、「閉じる」の後の commit の前と後と、確かめ方の文の「もう一度」の言い足し）・5（閉じる側への倒れ方と抜け道）を書き直し、8（4 command の実行の thread と、進行中の止めの間に main thread を塞がない規則）を足した（window-close-guard の計画の review round 1 の是正、PR #250。未実装の注は実装の PR で外す。D-153） | Claude（Fable 5.2） |
| 2026-11-14 | UI-USW-D5 の 2（印を書けないときは読めた値で続ける）・5（(c) に `sessionStorage` が起動し直しで消える前提は未確認、(d) に OS の応答なしの窓）・8（`QueryClient` の既定の `refetchOnReconnect: false`）と、§2 の TanStack Query の補強事項の 4 を直した（window-close-guard の計画の review の closure round 2 の是正、PR #250。未実装の注は実装の PR で外す） | Claude（Fable 5.2） |
| 2026-11-14 | UI-USW-D4 を改め、UI-USW-D5（native の window の close の止め）を足し、UI-USW-D1 に close の止めを 1 文足した（window-close-guard の plan-first、PR #250。未実装の注は実装の PR で外す。D-153、owner の決定 TD-689） | Claude（Opus 5.5） |
| 2026-10-31 | §6.5.5 の proposed の注記を外し、印刷の CSS の置き場（`globals.css` の `@page` と `@media print`）を書いた（日報の紙の runtime の実装、D-120） | Claude（Opus 5.5） |
| 2026-10-29 | §6.5.5 の未確認の前提（WebView2 の印刷）を確かめる時を、日報の紙の runtime の lane の「実装の前」から「実装の後の L3（L3-1）」に直した（同 lane の Plan Review round 1） | Claude |
| 2026-10-27 | UI-USW-D1 の `useBlocker` の直接使用の例外を、hook の列挙から 55 §55.7 の進行中の処理のガードの hook という持ち主で決める言い方に置き換え（z004-rollback-entry、PR #197 の Gated Amendment 3。取消の応答を待つ間のガードの hook を足しても列挙を継ぎ足さない。D-127） | Claude |
| 2026-09-24 | デザインの決まりの組み直し（decision-log D-091）に合わせ、§1 デザインシステム表のカラーパレット行とアイコンサイズ行、哲学のスタック節（原則と根拠の出典へ改題）、§4 の索引表を design-system の README・00 の色の役割表・04 の原則・03 の出典へ向けた | Claude（Opus 5.5） |
| 2026-09-10 | ⑱ 取引先ピッカー統合 dialog design（PR #49）反映。DSR-01〜24 の範囲更新を記録 | Codex |
| 2026-08-03 | UI-EB-D1〜D3 / UI-USW-D1〜D4 の実装を反映。route error fallback 2 層、共通離脱警告 hook / AlertDialog、対象 6 画面配線と全 Page 分類 sweep を追加 | Codex |
| 2026-07-23 | UI-REF-D1 を追加。render-phase `ref.current` access を禁止し、state / effect / event 境界への同期と `react-hooks/refs` の限定導入方針を明記 | Codex |
| 2026-04-16 | 初版作成。v0.6.0 タグ後、UI層実装準備。技術スタック7パート確定、デザインシステム4本柱＋補助3原則＋観点借用1件を定義 | kosei-w90607 + Claude |

<!-- reviewed: 2026-04-16 -->
