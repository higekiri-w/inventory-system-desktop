> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、[ui-12-design-agreement.md](../archive/plans/2026-04-21-ui-12-design-agreement.md)（設計合意書、本書の判断根拠）

## 52. UI-12: 共通レイアウト

### 本書のテンプレ判定（UI 層関数設計書の 2 段階）

UI 層の関数設計書は、業務ロジックがあるかどうかで、次の 2 段階のテンプレを使い分ける。

| 種別 | 判定基準 | 該当 UI | テンプレ |
|---|---|---|---|
| 業務ロジックあり | CMD 呼び出し / 入力バリデーション / 画面内部 state 駆動のフロー分岐 のいずれかを持つ | UI-00, UI-01a/b/c, UI-02〜10, UI-13 | 共通 6 項目（コンポーネント構成 / React State / CMD 呼び出し / 利用者操作フロー / エラー表示 / ローディング表示）+ 必要時バリデーション・処理ステップ |
| 業務ロジックなし（純構造） | 上記いずれも持たない（**ルーター主導の副作用は除外**） | UI-12 共通レイアウト | 主要 3 項目（コンポーネント構成 / React State / 備考）+ 特殊振る舞いだけ業務ロジックあり形式で独立節を切る |

**UI-12 の判定根拠**:

- CMD 呼び出し: なし
- 入力バリデーション: なし（入力を受け付けない）
- 画面内部 state 駆動のフロー分岐: なし（例外: 2026-06-07 の follow-up で追加した表示サイズの state は、UI の表示設定であり、業務データや CMD 呼び出しとは結合しない）
- ウィンドウタイトルの動的更新機構（§52.5）は、ルーター主導の副作用なので、業務ロジックの判定の外に置く。表示サイズ機構は、WebView の表示設定の副作用として、§52.6 の備考に記録する。

以上から、**業務ロジックなし** と判定する。そのため、主要 3 項目で記述し、ウィンドウタイトル機構だけを、§52.5 で業務ロジックあり形式の独立節として詳しく書く。

---

### 52.1 コンポーネント構成

| ファイル | 責務 |
|---|---|
| `src/config/navigation.ts` | NavStatus / NavItem / NavArea 型定義 + navigation 定数（3 つの組 × 25 項目）。アイコンは lucide-react を import |
| `src/components/layout/RootLayout.tsx` | 2 カラム grid + Outlet + Toaster + Devtools + ウィンドウタイトル更新 useEffect（§52.5）+ 自動バックアップ確認 hook の呼出し（UI-11b-D13。hook 本体と state は backup-restore feature が持つ）+ 印刷の案内の 1 行（[56](56-ui-daily-sales.md) UI-09a-D18。component は daily-sales feature が持つ）+ native の window の close の確認の窓 `WindowCloseDialog` の mount（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5。止めの集合は `src/lib/window-close-guard.ts` が持つ） |
| `src/components/layout/Sidebar.tsx` | aside + SidebarHeader + min-h-0 ScrollArea + 3 つの組の map（SidebarArea を呼ぶ） + DisplayScaleControl |
| `src/components/layout/SidebarArea.tsx` | 1 つの組の描画。h2（`label` を持つ組だけ。絵は付けない）+ SidebarLink × N + Separator |
| `src/components/layout/SidebarLink.tsx` | active/pending status 分岐。`activeMatch` を持たない項目は `<Link>` + `activeOptions={{ exact: true, includeSearch: false }}`（search params 付き URL でも path 一致のみで active 判定、TanStack デフォルト `includeSearch:true` は search 完全一致を要求し active が外れる）+ 共有の `SELECTION_TONE_ACTIVE`（黒の地に白い太字、DSR-21）。`activeMatch` を持つ項目（在庫照会・在庫少一覧、同じ `to="/stock"` を共有）は `includeSearch` 意味論に依存せず、router の現在 pathname + search state を明示比較して排他的に active 判定する（UI-12-D1、§52.6。route 文字列のコンポーネント内ハードコード禁止）。pending=`<span role="link" aria-disabled="true" tabIndex={-1}>` + sr-only "（未実装）"、cursor-not-allowed + opacity-60。focusable な link（active / inactive）には UI_TECH_STACK §5.4 系統①の focus ring を付与する（太さ `focus-visible:ring-[3px]` は共通、色は inactive が `focus-visible:border-ring focus-visible:ring-ring/50`、active が不透明な `focus-visible:border-ring focus-visible:ring-ring`。pending は `tabIndex={-1}` で focus 対象外。2026-08-03、batch A packet 起源） |
| `src/components/layout/SidebarHeader.tsx` | 店名ロゴ + `<Link to="/">` + 末尾 Separator |
| `src/components/layout/DisplayScaleControl.tsx` | Sidebar footer の表示サイズ Select（標準 / 大きめ / 特大） |
| `src/components/layout/useDisplayScale.ts` | `localStorage` token 読み書き + Tauri WebView zoom 適用 |
| `src/lib/display-scale.ts` | `DisplayScaleValue` / storage key / zoom factor の SSOT |

**接続点**:

- `src/routes/__root.tsx` で `<RootLayout>` を mount する。これで、既存の暫定レイアウトを差し替えた。
- `src/main.tsx` が render の前に native の window の close の listener を 1 回だけ登録する（`installWindowCloseGuard()`、`src/lib/window-close-listener.ts`。UI-USW-D5）
- `notFoundComponent` から `min-h-screen` を削除した。404 は RootLayout の `h-screen` の枠の中で描画し、サイドバーから戻れる 404 にする（Nielsen #3 に整合）。

---

### 52.2 React State

UI-12 は純構造のコンポーネントで、業務データの内部 state を持たない。

唯一の例外として、ウィンドウタイトル機構（§52.5）は、`useRouterState({ select: (s) => s.location.pathname })` で取得する pathname を派生値として読む。この pathname は TanStack Router 由来の参照値で、UI-12 の内部 state ではない。Phase 2 で route の `head()` 機能を導入するときは、`useMatches()` 経由で最深の `match.head?.title` を参照する形に切り替える（詳細は §52.5）。

SidebarLink の active 判定も、TanStack Router の `<Link activeProps>` で表現する。router の内部 state を読むだけで、UI-12 では state を管理しない。

同じく例外として、RootLayout は自動バックアップの確認 hook `useAutoBackupCheck`（UI-11b-D13）を 1 回呼ぶ。interval・実行中の guard・連続失敗・復元の間の停止の state は hook と backup-restore feature が持ち、UI-12 は呼出しの置き場所だけを提供する。

2026-06-07 の follow-up で追加した表示サイズ機構だけは、UI の表示設定として、`DisplayScaleValue = "standard" | "large" | "extra_large"` を React state で保持する。初期値は `localStorage["inventory.displayScale.v1"]` から読み、知らない値なら `"standard"` に fallback する。state が変わったときは同じ key へ保存し、`getCurrentWebview().setZoom(1 | 1.15 | 1.3)` で WebView の zoom に反映する。Tauri の呼び出しが失敗したときは、`console.warn` だけで握り、画面の描画は続ける。

---

### 52.3 ルーティング定義

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧取込みへの経路を切り替え、古い URL から二度書き込ませない。 この節の旧機種用の条件を新しい作業の根拠にしない。

次の表は、全画面の対応表だ（25 ナビ表示 + 2 ナビ非表示。UI-06b は UI-06a と `/stock` を共用するため route は 26。2026-12-23 に `rg -c 'id: "ui-' src/config/navigation.ts` で 25）。この数と共用の関係は、今の build の値だ。D-138 の後（proposed・未実装）は、商品検索・一覧と在庫照会のナビ表示が 1 つになって 24 になり、UI-01a・UI-06a・UI-06b が `/products` を共用し、`/stock` の index は `/products` への寄せになる（UI-12-D1、[50](50-ui-product-list.md) UI-01a-D14・D19）。

表は設計合意書 §2.1 を転記したもので、D-047 を反映済みだ。各記録種別の記録詳細 route（`/inventory/receiving/records/$recordId` 等、入出庫履歴 6 種、いずれもナビ非表示）は、この表の集計の対象外とし、[65-inventory-record-traceability.md](65-inventory-record-traceability.md) §65.3 を正本とする。

| UI-ID | 画面名 | URL パス | route ファイル | メニューの組 | ナビ表示 | 備考 |
|---|---|---|---|---|---|---|
| UI-00 | ホーム | `/` | `src/routes/index.tsx` | （見出しなし） | ○ | 現 demo (search_products)、Phase 2 (8-1) で置換 |
| UI-07 | 売上データ取込み | `/csv-import` | `src/routes/csv-import.tsx`（layout）+ `src/routes/csv-import/index.tsx`（index） | 今のレジの作業 | ○ | 旧いレジの作業なので「今のレジの作業」に置く（D-198）。nav 表示名は D-025 で「売上データ取込み」に変更 |
| UI-09a | 日次売上 | `/reports/daily` | `src/routes/reports/daily.tsx` | （見出しなし） | ○ | 日次/月次は別 route（合意書 §7.3） |
| UI-06a | 在庫照会 | `/stock` | `src/routes/stock/index.tsx` | ほかの作業 | ○ | REQ-301/302/303 統合画面。D-138 で UI-01a と 1 つの画面「商品と在庫」（`/products`）にし、`/stock` は `/products` へ寄せる（[50](50-ui-product-list.md) UI-01a-D14・D19、proposed・未実装）。在庫少一覧より前に置く（§52.4） |
| UI-09b | 月次売上 | `/reports/monthly` | `src/routes/reports/monthly.tsx` | ほかの作業 | ○ | |
| UI-09c | レシートの控え | `/reports/receipts` | `src/routes/reports/receipts.tsx` | 今のレジの作業 | ○ | PLU書出しの次（SCREEN_DESIGN UI-09c-D1、[80](80-ui-ej-receipts.md)） |
| UI-01a | 商品検索・一覧 | `/products` | `src/routes/products/index.tsx` | （見出しなし） | ○ | D-138 で UI-06a と統合した「商品と在庫」の route になり、サイドバーの 2 つの項目が 1 つになる（置き場と名はその画面の計画で決める、D-198。proposed・未実装） |
| UI-01b (新規) | 商品登録 | `/products/new` | `src/routes/products/new.tsx` | （見出しなし） | ○ | |
| UI-01b (編集) | 商品修正 | `/products/$code/edit` | `src/routes/products/$code.edit.tsx` | （ナビ非表示） | — | D-138 の後は商品と在庫の行の詳細の「商品修正」から遷移（今の build は一覧の「修正」or 在庫照会詳細から） |
| UI-01c | 一括インポート | `/products/import` | `src/routes/products/import.tsx` | ほかの作業 | ○ | |
| UI-08 | PLU書出し | `/products/plu-export` | `src/routes/products/plu-export.tsx` | 今のレジの作業 | ○ | |
| UI-14 | 一括価格改定 | `/products/price-revision` | `src/routes/products/price-revision.tsx` | （見出しなし） | ○ | REQ-105/106。値上げリストを行単位で商品マスタへ反映 |
| UI-02 | 入庫記録 | `/inventory/receiving` | `src/routes/inventory/receiving.tsx` | （見出しなし） | ○ | |
| UI-03 | 返品・交換 | `/inventory/return` | `src/routes/inventory/return.tsx` | 今のレジの作業 | ○ | |
| UI-04 | 手動販売出庫 | `/inventory/manual-sale` | `src/routes/inventory/manual-sale.tsx` | 今のレジの作業 | ○ | |
| UI-05 | 廃棄・破損 | `/inventory/disposal` | `src/routes/inventory/disposal.tsx` | ほかの作業 | ○ | |
| UI-16 | 詰め替え・切り分け | `/inventory/transfer` | `src/routes/inventory/transfer.tsx`（詳細: `/inventory/transfer/records/$recordId`、UI-16b） | ほかの作業 | ○ | 廃棄・破損の次。D-143（[79](79-ui-stock-transfer.md)） |
| UI-06d | 在庫の履歴 | `/inventory/history` | `src/routes/inventory/history.tsx` | （見出しなし） | ○ | 全商品の在庫の動き（[81](81-ui-stock-history.md)） |
| UI-02b〜05b | 入出庫履歴 | `/inventory/records` | `src/routes/inventory/records.tsx` | ほかの作業 | ○ | 入庫/返品・交換/手動販売/廃棄・破損/CSV取込み/棚卸しの追跡入口。記録詳細 route は[65-inventory-record-traceability.md](65-inventory-record-traceability.md)を正本とする |
| UI-06b | 在庫少一覧 | `/stock`（deep-link、専用 route なし） | `src/routes/stock/index.tsx`（UI-06a と共用） | ほかの作業 | ○ | 独立画面は廃止し、UI-06a `status=low_stock` フィルタへの deep-link に統合（D-047、UI-12-D1）。D-138 で先を `/products?status=low_stock` にする（項目の名はその画面の計画で決める、D-198。proposed・未実装） |
| UI-10 | 棚卸し | `/stocktake` | `src/routes/stocktake/index.tsx`（layout: `src/routes/stocktake.tsx`、詳細: `src/routes/stocktake.records.$stocktakeId.tsx`） | （見出しなし） | ○ | `/stocktake/records/$stocktakeId` はナビ非表示の記録詳細 |
| UI-06c | 在庫変動履歴 | `/stock/$code/movements` | `src/routes/stock/$code.movements.tsx` | （ナビ非表示） | — | $code 必須、商品と在庫の行の詳細と記録の詳細から遷移（D-138。今の build は在庫照会の詳細） |
| UI-11b | バックアップ・復元 | `/settings/backup` | `src/routes/settings/backup.tsx` | （見出しなし） | ○ | |
| UI-11c | 操作ログ | `/settings/logs` | `src/routes/settings/logs.tsx` | ほかの作業 | ○ | |
| UI-11a | 在庫少の基準 | `/settings/thresholds` | `src/routes/settings/thresholds.tsx` | （見出しなし） | ○ | nav 表示名は[69-ui-threshold-settings.md](69-ui-threshold-settings.md) UI-11a-D6（2026-07-06）で「在庫少の基準」に変更、「閾値」は画面に出さない |
| UI-13 | 整合性検証 | `/settings/integrity` | `src/routes/settings/integrity.tsx` | ほかの作業 | ○ | BIZ-07 連携 |
| UI-15 | 取引先管理 | `/settings/suppliers` | `src/routes/settings/suppliers.tsx` | （見出しなし） | ○ | REQ-106/107。追加・改名・重複統合を扱う |

**ナビに出さない route（動線は親画面から）**:

- `/products/$code/edit` ← `/products`（D-138 の後は行の詳細の「商品修正」。今の build は一覧の「修正」or `/stock` の詳細カード）から
- `/stock/$code/movements` ← `/products`（D-138 の後）の行の詳細。今の build は `/stock` 詳細カードから

**URL 設計の根拠**: URL は、機能ドメインをもとにした階層にしている（`/products/*`、`/inventory/*`、`/reports/*`、`/stock/*`、`/csv-import/*`、`/settings/*`）。サイドバーの 3 つの組（よく使う作業 / ほかの作業 / 今のレジの作業）と機能ドメインは、1:1 にならない。そこで、**URL = 機能ドメイン** + **サイドバー = 3 つの組** で分離している。詳細は設計合意書 §2.3 にある。

**Phase 1 (UI-12) で作るのは `__root.tsx` の差し替えのみ**。上記 route ファイルはすべて Phase 2 以降で各画面着手時に追加する。

---

### 52.4 navigation 定数と型定義

#### 型定義

```ts
import type { LucideIcon } from "lucide-react";

export type NavStatus = "active" | "pending";

export type NavItem = {
  id: string;            // "ui-01a" 等
  label: string;         // サイドバー表示用
  title: string;         // ウィンドウタイトル用（§52.5）。通常 label と同一、将来分離可
  to: string | null;     // Phase 1 は `/` のみ実 path、他 18 項目は null
  search?: Record<string, string>; // 同一 to を複数 nav 項目が共有する場合の deep-link search params（UI-12-D1、2026-07-16 追加。例: 在庫少一覧の { status: "low_stock" }）
  activeMatch?: { searchKey: string; is?: string; isNot?: string }; // 排他 active 判定用 predicate（UI-12-D1、2026-07-16 追加）。is=現在値との等値、isNot=非等値（現在値 undefined も isNot 成立）。持たない項目は既存 <Link activeOptions> 経路を無変更維持
  description?: string; // ホーム入口 card の 1 行説明（UI-00、2026-09-16 追加）。sidebar は読まない
  icon: LucideIcon;
  status: NavStatus;
};

export type NavArea = {
  id: "main" | "other" | "current-register";
  label?: string;        // 見出し。main は持たない
  items: readonly NavItem[];
};

export const navigation: readonly NavArea[] = [...] as const;
```

#### 3 つの組 × 25 項目

| 組（`id`） | 見出し | 項目数 | 項目（順序固定） |
|---|---|---|---|
| `main` | なし | 11 | ホーム / 入庫記録 / 商品検索・一覧 / 商品登録 / 一括価格改定 / 日次売上 / 棚卸し / 在庫の履歴 / 取引先管理 / バックアップ・復元 / 在庫少の基準 |
| `other` | ほかの作業 | 9 | 在庫照会 / 在庫少一覧 / 月次売上 / 一括インポート / 廃棄・破損 / 詰め替え・切り分け / 入出庫履歴 / 操作ログ / 整合性検証 |
| `current-register` | 今のレジの作業 | 5 | 売上データ取込み / PLU書出し / レシートの控え / 返品・交換 / 手動販売出庫 |

- 分け方（D-198）: 新しい UI に残る作業のうち、メニューを動かさずに見えてほしい 11 項目を見出しなしで上に置く。旧いレジが要る作業は、レジの切替の後にまとめて消せるよう、最後の組に集める。どの作業も、切替の前は今までどおり使える。見出しは機種の名を含めない。
- 項目の名: 画面の名と一緒に替える。その画面を新しくする PR で、見出し・窓の題・手順書の語とそろえる。メニューだけ先に替えると、押した名と開いた画面の名が食い違う。
- 在庫の履歴と入出庫履歴: 全商品の動きをまとめて見る「在庫の履歴」を見出しの無い組に置き、記録ごとに探す「入出庫履歴」は「ほかの作業」に置く。取り消した記録は入出庫履歴でしか見られないので、入口を消さない（[81](81-ui-stock-history.md) UI-06d-D5）。
- 在庫照会を在庫少一覧より前に置く: 窓の題（§52.5 の `deriveTitle`）は、同じ `to` を持つ項目のうち先頭の題を使う。逆にすると、在庫照会を開いても窓の題が「在庫少一覧」になる。
- D-138 の「商品と在庫」の統合（proposed・未実装）が入ると、商品検索・一覧と在庫照会の 2 つの項目が 1 つになり、計 24 項目になる。置き場と名は、その画面の計画で決める（[50](50-ui-product-list.md) UI-01a-D14）。

#### 各項目アイコン（lucide-react ^1.8.0）

項目名は、今の build の名だ。

| 項目 | アイコン | 項目 | アイコン |
|---|---|---|---|
| ホーム | `Home` | 入庫記録 | `PackagePlus` |
| 売上データ取込み | `FileUp` | 返品・交換 | `RotateCcw` |
| 日次売上 | `BarChart3` | 手動販売出庫 | `Hand` |
| 在庫照会 | `Search` | 廃棄・破損 | `Trash2` |
| 月次売上 | `BarChartBig` | 入出庫履歴 | `ScrollText` |
| 商品検索・一覧 | `PackageSearch` | 在庫少一覧 | `AlertTriangle` |
| 商品登録 | `PackagePlus` | 棚卸し | `ClipboardList` |
| 一括インポート | `FileSpreadsheet` | バックアップ・復元 | `DatabaseBackup` |
| PLU書出し | `FileDown` | 操作ログ | `ScrollText` |
| 一括価格改定 | `CircleDollarSign` | 在庫少の基準 | `SlidersHorizontal` |
| 取引先管理 | `Building2` | 整合性検証 | `ShieldCheck` |
| レシートの控え | `Receipt` | 詰め替え・切り分け | `Scissors` |
| 在庫の履歴 | `History` | | |

**アイコンスタイル**: `className="size-4 stroke-[1.5]"`（16px、線は細め）を使う。色は、active のときは文字と同じ白、inactive のときは `text-muted-foreground` にする。項目の字は 16px（`text-base`、04 原則 1）、組の見出しは 14px。

**Phase 1 の status 配分**（2026-04-21 時点の初期状態、以降のフェーズで順次 active 化）:

- `to: "/"` + `status: "active"` = ホームのみ 1 項目
- `to: null` + `status: "pending"` = 残り 18 項目（route 未実装、Phase 2 以降で順次 active 化）

**2026-08-25 時点**: 現行実装のサイドバーは 22 項目で、pending は 0 件。UI-15 は active な entry として登録済み。UI-06b は独立画面ではなく、UI-06a への deep-link だ（D-047、詳細は §52.6）。

---

### 52.5 ウィンドウタイトル動的更新機構（特殊振る舞い、業務ロジックあり形式の独立節）

この機構は、UI-12 の中で唯一「処理 + エラーハンドリング + 書式規約」を持つ。そのため、業務ロジックあり形式で詳しく書く。

**関数要求**: ルートの遷移に合わせて、`document.title` を `在庫管理システム - <画面名>` の形式で更新する。これで、OS のタスクバーや Alt+Tab で、今どの画面かを把握しやすくする。

**React State**:

- `useRouterState({ select: (s) => s.location.pathname })` の戻り値（TanStack Router が提供する、現在の pathname の文字列）
- 派生値: navigation 配列から `to === pathname` の項目を引いた `title`。該当する項目が無いときと、ホーム (`/`) のときは空文字。

**処理ステップ**:

1. RootLayout の中で、`const pathname = useRouterState({ select: (s) => s.location.pathname })` で現在の pathname を取得する。`useMatches()` を直接使うと、TanStack Router の generic 推論が壊れて型が unsafe になる。そのため、`select` プロジェクションで pathname だけを取り出す。
2. `deriveTitle(pathname)` で、navigation 配列から title を取り出す。この関数は純関数にし、別に export して unit test できるようにする。
3. `useEffect(() => { document.title = formatted }, [formatted])` で、副作用として反映する。
4. ホーム (`pathname === "/"`) は "在庫管理システム" だけを表記する。それ以外は "在庫管理システム - <title>" にする。
5. 動的 title（`$code` 等）は、Phase 2 以降に、各 route の `head()` で loader data 由来として実装する。その段階で、`useRouterState` から、`useMatches()` + 最深の `match.head?.title` の参照に切り替える。

**エラーハンドリング**:

- `useRouterState({ select })` が初期 mount の前に呼ばれるケース: TanStack Router 側が初期 location として `/` を返すので、null safety は要らない。
- Tauri のネイティブ API を併用する (2026-04-21 の実機確認で確定):
  - **WSL2 (Ubuntu) WebKitGTK では `document.title` が OS ウィンドウタイトルに rebind されない**ことを、実機で確認した (Phase 1 の GUI 疎通のとき、タスクバーに `inventory-system-tauri-scaffold` の Tauri 既定タイトルが残っていた)。
  - 対応: `@tauri-apps/api/window` の `getCurrentWindow().setTitle(formatted)` を、useEffect の中で `document.title` の更新と併用する。
  - **Tauri 2 capability 必須**: `src-tauri/capabilities/default.json` の `permissions` に、`core:window:allow-set-title` を明示して追加する。この permission は `core:default` には含まれないので、追加していないと、`setTitle()` の呼び出しが permission denied で失敗する。
  - Tauri API の呼び出しに失敗したとき: `.catch((e: unknown) => console.warn(...))` で握り、`document.title` の更新だけは保証する (ブラウザの tab の表示には影響しない)。
  - Phase 2 で Windows native に移った後: Windows では、`document.title` が OS のウィンドウタイトルに確実に反映される。それでも、Tauri の `setTitle()` の併用は害がないので、維持する。

**バリデーション**:

- title の文字列は、trim した後の長さを確かめる。空文字なら "在庫管理システム" にフォールバックする。
- 区切り文字は、半角ハイフンとその前後の半角スペースで統一する。

**書式規約**:

- ホーム: `在庫管理システム`
- 通常画面: `在庫管理システム - <画面名>`
- 動的 title: `在庫管理システム - <画面名>: <パラメータ>`（例: `在庫管理システム - 商品修正: HZ-0047`）

**Phase 1 (UI-12) と Phase 2 の責務分担**:

- UI-12: タイトル反映機構の配線、`NavItem.title` フィールド追加、ホーム route フォールバック
- Phase 2 以降: 各 route の `head()` 宣言、loader data を使う動的 title 実装

---

### 52.6 備考

- **notFoundComponent の min-h-screen 削除**: `__root.tsx` の現行の `min-h-screen` を削除し、RootLayout の `h-screen` の枠の中で 404 を描画する。これで、サイドバーから戻れる 404 になる（Nielsen ヒューリスティック #3）。
- **SidebarLink の a11y**: pending のリンクは、`<span role="link" aria-disabled="true" tabIndex={-1}>` + `<span className="sr-only">（未実装）</span>` にし、スクリーンリーダと Tab の巡回から除外する。Phase 1 では、これをコードで実装する。できれば、NVDA / VoiceOver でも目で確かめる。
- **SidebarLink の active と hover**: active は共有の `SELECTION_TONE_ACTIVE`（`src/components/ui/selection-tone.ts`、DSR-21）で、黒の地に白い太字にする。左端の線は付けない。触れたときも、コントラスト テーマでも、同じ見え方を保つ色をこの定数が持つ。inactive は触れたときに下線を出す。メニューの面（`bg-muted`）が触れたときの地の色（`--accent`）と同じで、地の色では分からないからだ。
- **SidebarLink の class の置き場**: TanStack の `<Link>` は、base の `className` と `activeProps.className` / `inactiveProps.className` を**つなぐだけ**で、merge しない。同じ CSS property の class が両方にあると、CSS で後に出た方が勝つ。だから、base（`baseClass`・`focusRingClass`）には寸法と、枠・ring の太さだけを置き、枠の色・ring の色・字の太さ・地の色・触れたときの色は、active と inactive に分けて置く（2026-04-21 と 2026-09-02 の実機で、base に色の class が残って active の見た目が崩れた）。`activeMatch` を持つ項目（単一の `cn()`）と持たない項目（`<Link>`）で、現在地の class の集合の全部が同じことを test が見る。
- **デスクトップ前提**: サイドバーは固定幅 240px にする（レスポンシブは対象外）。hover の状態を主要な導線に使ってよい（タッチには対応しない）。URL は内部の識別子として扱う（ブックマークは想定しない）。詳細は `memory/desktop-app-ui-constraints.md` を参照。
- **invoke 境界**: Phase 2 の closeout で、`invoke-fallback.ts` は撤去済み。`components/layout/**` と `config/**` は引き続き invoke 層に触らず、画面側は `commands.*` + `unwrapResult` を使う。
- **Sonner Toaster の theme**: `next-themes` の Provider をマウントしていなくても、default の `"system"` で動作する。`theme` prop を渡さない運用を維持する（`src/components/ui/sonner.tsx` の既存の定義）。
- **デザイン哲学**: 単色の青みの灰の面 + 見出し + 区切り線で、組を表現する（色分けは廃止）。出典は [../design-system/00-foundations.md](../design-system/00-foundations.md)「4色エリアモデルの扱い」（ドクトリン文書）だ。
- **表示サイズ option**: H-6 の商品コードの readability の follow-up として、Sidebar footer に `表示サイズ` Select を追加する。選択肢は `標準` / `大きめ` / `特大` だ。保存は frontend-only の `localStorage` で、WebView への反映は `@tauri-apps/api/webview` の `setZoom` で行う。Tauri capability は `core:webview:allow-set-webview-zoom` だ。本 PR では、UI-11a/b/c の設定画面や `app_settings` には接続しない。
- **表示サイズ control の到達性**: WebView を zoom すると、Sidebar 全体が実質大きくなる。そのため、`Sidebar` の root と navigation の `ScrollArea` は `min-h-0` を持ち、navigation 側を縮小・スクロールできるようにする。`DisplayScaleControl` は `shrink-0` として Sidebar footer に残す。そして、`大きめ` / `特大` にした後でも表示サイズを戻せることを、L3 で確認する。
- **UI-12-D1（2026-07-16、同じ route を指す 2 項目の排他 active 判定の機構規定）**: `/stock` を指す nav 項目が「在庫照会」（ui-06a）と「在庫少一覧」（ui-06b、D-047 で `/stock` への deep-link に統合）の 2 つになったため、active 表示は排他にする。D-138 の後は 2 つの項目の先が `/products`（ui-06a）と `/products` + `search: { status: "low_stock" }`（ui-06b）になり、下の機構をそのまま使う（`item.to` が `/products` に変わるだけ。proposed・未実装）。下の bullet の項目名（在庫照会・在庫少一覧）と `/stock` の例は、今の build の値だ。
  - **型**: `NavItem` に optional `activeMatch?: { searchKey: string; is?: string; isNot?: string }` を追加する。
  - **宣言**（`navigation.ts` 側）: ui-06b（在庫少一覧）は `activeMatch: { searchKey: "status", is: "low_stock" }`、ui-06a（在庫照会）は `activeMatch: { searchKey: "status", isNot: "low_stock" }` を宣言する。
  - **判定**（`SidebarLink.tsx` 側）: `activeMatch` を持つ項目のみ、`useRouterState` selector（§52.5 ウィンドウタイトル機構の pathname 取得と同じ selector パターン）で現在の pathname + search を読み、「`pathname === item.to` かつ predicate 成立」で active と判定する。predicate は、`is` を指定したときは `currentSearch[searchKey] === is`（等値）、`isNot` を指定したときは `currentSearch[searchKey] !== isNot`（非等値）だ。`currentSearch[searchKey]` が `undefined`（= URL に該当 key がない）の場合も、`isNot` は成立として扱う。`undefined !== "low_stock"` は真なので、「在庫照会」は `status` を指定していないときも active になる。`activeMatch` を持たない残りの項目は、既存の `<Link activeOptions={{ exact: true, includeSearch: false }}>` の経路を無変更で維持する。
  - **contract**: `SidebarLink` コンポーネントの中に、特定の route 文字列（`"/stock"` 等）をハードコードしない。比較対象の pathname は、常に `item.to` から取得する。これにより、同じ種類の nav のペア（同一 `to` を search で書き分ける組）が将来増えても、component 側の変更は要らない。
  - **有限値の所有**: `status=low_stock` は在庫照会 feature の URL search contract であり、`src/features/stock-inquiry/types.ts` の `LOW_STOCK_FILTER` を `navigation.ts` の `search.status` と `activeMatch.is/isNot` が共有する。layout 側に同じ literal の第2正本を置かない。
  - TanStack `<Link>` の `activeOptions.includeSearch` には依存しない。その意味論は search の完全一致の要求（exact）で、`/stock?status=low_stock&q=foo` のように追加の search key が付いた場合の挙動が、バージョンに依存していて曖昧だからだ。
  - 理由と棄却した代替案は、decision-log の D-047 を参照。

---

### 52.7 非目的

| やらないこと | 理由 | 責務を持つモジュール |
|---|---|---|
| 各画面コンポーネントの実装 | UI-12 は枠のみ提供 | UI-00〜13 各タスク |
| ダークモード切替 UI | 現状判断で見送り | 将来判断 |
| 表示サイズの DB 永続化 / 設定画面統合 | UI-11a/b/c の既存契約外。本 PR は frontend-only の表示設定に留める | Phase 4 UI-11 系で再判断 |
| Storybook 配線 | 不採用で確定（D-068、2026-08-12） | 導入せずクローズ。判断記録は UI_TECH_STACK §7.1 / decision-log D-068 |
| Error Boundary 戦略 | UI_TECH_STACK §6.10 で規約化済み（2026-08-03、7-8a 消化） | §6.10 が正本。実装は route 基盤（`main.tsx` defaultErrorComponent + `__root.tsx` errorComponent） |
| エラー表示 / ローディング表示の規約化 | UI_TECH_STACK.md で別途規約化 | 7-8b 横断UI標準化 |
| screen_mockups.html の色分け箇所修正 | モックアップアーカイブ扱い | 触らない |

---

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-12-23 | 新しい UI の土台（PR #422、D-198） | §52.1・§52.3・§52.4・§52.6 のメニューを、4 エリアから 3 つの組（見出しなし 11 / ほかの作業 8 / 今のレジの作業 5）へ組み直した。現在地を共有の黒の塗りにし、左端の線と見出しの絵を外し、項目の字を 16px にした（[Plan Packet](../plans/2026-12-23-ui-foundation-colors-menu.md)） |
| 2026-09-02 | wave 8 lane 1 是正 | base class の `border-l-transparent` が `activeProps.className` の `border-l-primary` と連結時に共存し Windows で Primary バーが不可視化する不具合を是正。base は `border-transparent`（左辺含む透明）+ `border-l-[3px]`（幅のみ）に留める契約へ更新 |
| 2026-09-02 | wave 8 lane 1 | SidebarLink の shared stone selection tone に DSR-21 の Primary 左端バーを重ね、base 側の同幅 transparent 左 border で active 切替時の layout shift を防ぐ契約を追加 |
| 2026-04-21 | 7-3 UI-12（本 PR） | 新規作成。設計合意書 [ui-12-design-agreement.md](../archive/plans/2026-04-21-ui-12-design-agreement.md) §2-§5 を関数設計書形式（業務ロジックなし版、主要 3 項目 + ウィンドウタイトル機構の独立節）で転記 + 実装と同 PR で統合 |
| 2026-06-07 | display-scale follow-up | Sidebar footer に表示サイズ Select を追加。`localStorage` token + Tauri WebView zoom (`core:webview:allow-set-webview-zoom`) で全画面表示を 3 段階にする。拡大後も control に戻れるよう Sidebar navigation を `min-h-0` ScrollArea 化。DB/settings 画面統合は Phase 4 UI-11 系へ defer |
| 2026-06-08 | selection-tone follow-up | SidebarLink active tone を amber 系から shared stone selection tone へ統一。amber は在庫少などの業務セマンティック色に残し、navigation selection とは分離 |
| 2026-07-16 | sidebar pending links follow-up | サイドバー最後の pending 2 項目を解消。「商品登録」（UI-01b）を既存 `/products/new` route へ active化。「在庫少一覧」（UI-06b）の独立画面 `/stock/low` 予約を廃止し、UI-06a `/stock` の `status=low_stock` フィルタへの deep-link に統合（D-047）。`NavItem` に optional `search` field を追加し、`/stock` を指す 2 nav 項目の排他 active 判定を新設（UI-12-D1） |
| 2026-09-16 | ㉔ mockup-c 採用 | `NavItem.description` をホーム入口 card の 1 行説明として追加。sidebar は参照せず、既存の navigation 契約を維持 |
| 2026-11-14 | window-close-guard（plan-first、PR #250） | §52.1 の RootLayout の行に native の window の close の確認の窓の mount、接続点に `main.tsx` の listener の登録を足した（UI_TECH_STACK UI-USW-D5、D-153）。未実装の注は実装の PR で外す |
| 2026-11-15 | window-close-guard（実装、PR #250） | §52.1 の RootLayout の行と接続点の「未実装」の注を外した（`WindowCloseDialog` の mount、`main.tsx` の `installWindowCloseGuard()`。UI_TECH_STACK UI-USW-D5、D-153。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-25 | ej-receipts-a2（実装、PR #305） | §52.3 に UI-09c レシートの控え（`/reports/receipts`、毎日の業務の末尾）を足し、§52.2・§52.3・§52.4 の項目の数を実測（`rg -c 'id: "ui-' src/config/navigation.ts` で 24）で直した。§52.4 の入出庫の項目に、表から漏れていた詰め替え・切り分け（UI-16、D-143）を足した。 |
