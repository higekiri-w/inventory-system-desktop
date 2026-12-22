> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、[ui-task-specs.md §UI-00](../architecture/ui-task-specs.md)（タスク要求）、[SCREEN_DESIGN.md §ホーム画面](../SCREEN_DESIGN.md)（レイアウト判断）、[2026-05-09-phase-2-ui-00.md](../archive/plans/2026-05-09-phase-2-ui-00.md)（実装プラン、本書の判断根拠）

## 53. UI-00: ホーム画面

### 本書のテンプレ判定（業務ロジックあり版、共通 6 項目）

UI 層の関数設計書には、業務ロジックの有無で使い分ける 2 段階のテンプレがある（`memory/frontend-function-design-granularity.md`）。これに従い、UI-00 は**業務ロジックあり版**と判定する。

**判定根拠**:

- CMD 呼び出し: `commands.getDailySales` / `commands.listLowStock` / `commands.listPluDirty` / `commands.listCsvImports` の 4 件。4 つの useQuery を並列に呼ぶ。
- 入力バリデーション: なし。表示だけの画面で、入力フォームが無い。
- 画面内部 state 駆動のフロー分岐: PLU 通知バーの条件つきの表示、前日未取込みの警告、部分障害を許すときのカード単位の fallback がある。

以上から、**業務ロジックあり版**とする。業務ロジックあり版は、共通 6 項目（コンポーネント構成 / React State / CMD 呼び出し / 利用者操作フロー / エラー表示 / ローディング表示）に、ショートカット・備考・非目的と、更新履歴を足した 10 章の構成だ。

| 種別 | 該当 UI |
|---|---|
| 業務ロジックあり版 | UI-00（本書）/ UI-01a/b/c / UI-02〜10 / UI-13 |
| 業務ロジックなし版 | UI-12（[52-ui-shared-layout.md](52-ui-shared-layout.md)） |

---

### 53.1 コンポーネント構成

| ファイル | 責務 |
|---|---|
| `src/routes/index.tsx` | 既存 search_products demo を撤去、`<HomePage />` mount のみに痩せる |
| `src/features/home/HomePage.tsx` | 最上位レイアウト。ヘッダ（タイトル + 今日の日付）+ PLU 通知バー + サマリ + 大ボタン群 |
| `src/features/home/components/PluNotificationBar.tsx` | 黄色バー。`pluDirtyCount >= 1` で表示、UI-08 へ遷移ボタン（pending: aria-disabled + cursor-not-allowed + onClick preventDefault、D-2） |
| `src/features/home/components/SummaryCards.tsx` | 3 カード束ね（昨日売上 / 在庫切れ / 在庫少）。在庫切れ・在庫少の件数は 1 件以上で状態色（`text-destructive` / `text-warning-emphasis`）、0 件は無色（D-H7、SCREEN_DESIGN §ホーム画面） |
| `src/components/patterns/SummaryCard.tsx` | 単一カード。loading / error / data 3 状態（PR-B で `features/home/components/` から patterns/ へ移動、[59-ui-shared-patterns.md](59-ui-shared-patterns.md)） |
| `src/features/home/components/QuickActionGrid.tsx` | 「毎日の作業」2×2: CSV取込み / 売上レポート（日次）/ 在庫照会 / 商品管理（Q-1 採用、モックアップ準拠）。D-138 で 3・4 枚目を「商品と在庫」（`/products`）と「在庫切れ・在庫少」（`/products?status=low_stock`）にする（UI-00-D13、proposed・未実装） |
| `src/features/home/components/InventoryActionGrid.tsx` | 「入庫・出庫」2×2: 入庫記録 / 返品・交換 / 手動販売出庫 / 廃棄・破損 |
| `src/features/home/components/MiscActionRow.tsx` | 「その他」3 card（2 列折返し）: 棚卸し / バックアップ / 設定 |
| `src/features/home/components/ActionButton.tsx` | 引数: `navItemId: NavItem["id"]` と `variant?: "default" \| "primary"`。内部で `navigation.ts` を参照して `status / to / label / icon / description` を取得し、icon + 題名 + 1 行説明の card を描画。pending 時 Tooltip + `aria-disabled` + `onClick preventDefault` + `cursor-not-allowed`（D-2 採用、HTML disabled は pointer-events ブロックで Tooltip hover が起動しないため不採用、prop drilling 回避で navigation が SSOT） |
| `src/features/home/components/OffsiteBackupWarning.tsx`（D-114、runtime (b) で実装） | PC の外の控えが古いときの warning Alert（UI-00-D12）。`useHomeSummary` の 4 query とは別の独立 query（`getOffsiteBackupStatus`、UI-11b と同じ query key） |
| `src/features/home/hooks/useHomeSummary.ts` | 4 useQuery 束ね、`{ sales, lowStock, pluDirty, csvImports }` を返す（D-3） |
| `src/features/home/hooks/useYesterdayDate.ts` | JST 昨日の `YYYY-MM-DD` + Visibility API listener（24:00 またぎで再計算 → setState → queryKey 変化で再 fetch、D-9 / P2-A 反映） |
| `src/features/home/lib/count-stock-status.ts` | `ProductWithRelations[]` → `{ outOfStock, lowStock }` 純関数（D-1） |
| `src/features/home/types.ts` | `HomeSummaryState` 等の画面ローカル型 |
| `src/lib/query-keys.ts` | queryKeys helper（D-4、本 PR commit 3 で新設） |

**接続点**:

- `src/routes/index.tsx` にあった search_products demo は、本 PR の commit 5 で `<HomePage />` の mount に差し替えた。
- TanStack Query は、既に `<App />` の直下で QueryClientProvider に接続済みだ（PR #48 の commit `c5f3786`）。そのため、プロバイダは新しく足さない。

---

### 53.2 React State

UI-00 は、4 つの useQuery と、そこから計算する派生値で構成する（D-3 の「独立 useQuery × 4」を採用）。`useState` ベースの内部 state は持たない。

#### 4 useQuery のデータ

| キー | 型 | 取得元 |
|---|---|---|
| `sales` | `DailySalesReport` | `commands.getDailySales(yesterday)` |
| `lowStock` | `ProductWithRelations[]` | `commands.listLowStock(false)` |
| `pluDirty` | `ProductResponse[]` | `commands.listPluDirty()`（D-028: `plu_target=1`・`plu_dirty=1`・未廃番のみ。明示的な PLU 対象外商品は通知件数に入らない） |
| `csvImports` | `PaginatedResult<CsvImport>` | `commands.listCsvImports(1, 1)` |

#### 派生値（`useHomeSummary` 内で計算）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。締めの案内を最終取得と未確認の表示に替える。照会は回線がなくても使える。 この節の旧機種用の条件を新しい作業の根拠にしない。

| 派生値 | 計算 | 計算箇所 |
|---|---|---|
| `outOfStockCount` | `countStockStatus(lowStock).outOfStock` | `lib/count-stock-status.ts` 純関数を `useHomeSummary` から呼び出し（D-1）|
| `lowStockCount` | `countStockStatus(lowStock).lowStock` | 同上 |
| `pluDirtyCount` | `pluDirty.length` | `useHomeSummary` 内で直接計算 |
| `lastImportSettlementDate` | `csvImports.items[0]?.settlement_date ?? null` | `useHomeSummary` 内で直接計算 |
| `needsImportWarning` | `lastImportSettlementDate !== null && lastImportSettlementDate < yesterday`（D-8）| `useHomeSummary` 内で直接計算 |
| `yesterdayLabel` | `useYesterdayDate()` で生成、`YYYY-MM-DD` | hook 直接 |

#### `count-stock-status.ts` 純関数

```ts
export type StockStatusCounts = { outOfStock: number; lowStock: number };

export function countStockStatus(items: ProductWithRelations[]): StockStatusCounts {
  return {
    outOfStock: items.filter(p => p.stock_quantity <= 0).length,
    lowStock: items.filter(p => p.stock_quantity > 0).length,
  };
}
```

純関数にした根拠は 2 つある。1 つは、テストしやすくなることだ（Phase 1 の 7-7 で Vitest に着手した後に、unit test を追加できる）。もう 1 つは、`useHomeSummary` の業務ロジックの濃さを下げられることだ（P2-B の反映。レビュー指摘 11 件のうちの、責務の整理）。

#### bindings.ts の field 命名と直接アクセス方針

`src/lib/bindings.ts` は specta が自動で生成する。このとき、**struct field は snake_case のまま** で出力される（commit 1 `2c1ac37` で確認済み。tauri-specta は serde rename を見て決める仕様だ）。そこで、`commands.*` 経由で取得した値から hook 内で派生値を計算するときは、`product.stock_quantity` / `report.department_subtotals` / `csvImport.settlement_date` のような **snake_case 直接アクセスを採用**する。間に変換層は噛まさない。こうすると、オーバーヘッドがゼロになり、bindings.ts と TypeScript の型が完全に一致し、命名も 1 箇所で済む。

camelCase への変換が適用されるのは、**command 引数のみ** だ（D-7。たとえば `commands.listLowStock(false)` は、`includeDiscontinued: boolean` 引数として展開される。tauri-specta の自動 rename による）。

---

### 53.3 CMD 呼び出しパターン

D-4 を採用し、`src/lib/query-keys.ts` に queryKeys helper を新設する。命名は、第 3 要素をオブジェクトにする形式とする（[UI_TECH_STACK.md §2.5](../UI_TECH_STACK.md) の補強 1 に準拠）。直書きは禁止する。タイポで cache miss が起きるからだ。

#### 4 useQuery の queryKey / queryFn / staleTime / enabled

| useQuery | queryKey | queryFn | staleTime | gcTime | enabled |
|---|---|---|---|---|---|
| sales | `["daily-sales", "detail", { date: yesterday }]` | `() => unwrapResult(commands.getDailySales(yesterday))` | `5 * 60_000`（D-5: 昨日のデータは当日中不変）| `10 * 60_000` | `true` |
| lowStock | `["products", "low-stock", { includeDiscontinued: false }]` | `() => unwrapResult(commands.listLowStock(false))` | `60_000`（default）| `10 * 60_000` | `true` |
| pluDirty | `["plu-dirty"]` | `() => unwrapResult(commands.listPluDirty())` | `30_000`（D-5: PLU は商品編集直後の反映を早める）| `5 * 60_000` | `true` |
| csvImports | `["csv-imports", "list", { page: 1, perPage: 1 }]` | `() => unwrapResult(commands.listCsvImports(1, 1))` | `60_000`（default）| `10 * 60_000` | `true` |

**`per_page` 上限の責務分離**: `listCsvImports` の `per_page` の上限は、IO/CMD 層で保証される。既定の上限は 100 で、超えたときは `BizError::ValidationFailed` になり、`CmdError { kind: "validation" }` に変換される。本画面は固定値 `1` だけを使うので、frontend で上限をチェックする必要は無い。他の useQuery（`listLowStock` / `getDailySales` / `listPluDirty`）はページングの対象でないので、上限の議論は無い。

**enabled 一律 true の根拠**（P2-C 反映）: `useYesterdayDate` は常に `string` を返す純関数だ。そのため、enabled で条件を分けることは、実装の意図の上で不要だ。それでも、誤解を防ぐために `enabled: true` を明示する。将来、null の経路が必要になる拡張（手動で日付を指定する機能等）をするときは、enabled の条件を再導入する。

`unwrapResult` は、PR #48 の `src/lib/invoke.ts` で導入済みの helper だ。Result 型 `{ status: "ok"; data } | { status: "error"; error }` を解いて、エラーなら `InvokeError` を throw し、成功なら data を返す。そのため、エラーは TanStack Query の通常の error handling に乗る。

#### 日付タイムゾーン subsection（D-9 frontend 責務）

`get_daily_sales` の「昨日」の計算は、**frontend 責務** だ。`useYesterdayDate` hook で JST のローカル日付を `YYYY-MM-DD` の形で生成し、`commands.getDailySales(date)` の引数として渡す。

**根拠**:

- `src-tauri/src/biz/sales_service.rs::get_daily_sales(conn, date: &str)` は、日付文字列を受け取って集計するだけで、タイムゾーンの変換はしない（commit 1 で確認済み）。
- frontend で JST のローカル日付を生成すると、Tauri のローカル環境のタイムゾーンに依存することになる。それでも、手芸店は単一店舗で、JST に固定して運用する前提なので、これで十分だ。
- 24:00 をまたいでからホーム画面に再びフォーカスした場合は、次のように動く設計だ。`useYesterdayDate` の Visibility API listener が `visible` を検知すると、`computeYesterday` を再評価して setState する。すると queryKey が変わり、TanStack Query が自動で再 fetch する。

**24:00 またぎの再 fetch メカニズム**（P2-A 反映）:

`useYesterdayDate` を再評価するトリガーには、Visibility API listener を採用する。

```ts
function useYesterdayDate(): string {
  const [date, setDate] = useState<string>(() => computeYesterday());

  useEffect(() => {
    const handleVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        setDate(computeYesterday());
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => document.removeEventListener("visibilitychange", handleVisibilityChange);
  }, []);

  return date;
}

function computeYesterday(): string {
  const d = new Date();
  d.setDate(d.getDate() - 1);
  return d.toLocaleDateString("sv-SE"); // "YYYY-MM-DD" (Swedish ISO)
}
```

**設計判断の根拠**:

- `useMemo` は、依存配列が変わらない限り再計算しない。そのため、24:00 をまたいだことを検知できない。
- レンダーのたびに単純に再評価する方法（`function useYesterdayDate(): string { return computeYesterday(); }`）は、React のレンダリングの不安定さ（StrictMode の double render 等）のために、意図しない fetch が多発する可能性がある。
- Visibility API は最も軽量だ。ユーザーがアプリにフォーカスを戻したタイミングで再計算し、queryKey が変わったら fetch する。
- `Intl.DateTimeFormat("ja-JP")` ではなく `toLocaleDateString("sv-SE")` を使う理由: Swedish locale は、ISO 8601 互換の `YYYY-MM-DD` を返すからだ。`ja-JP` は `2026/3/21` の形式になり、`padStart` が必要になる。

#### 引数 camelCase 変換（D-7 確認済み）

`commands.listLowStock(false)` などの引数は、specta が自動で camelCase にする（`include_discontinued` → `includeDiscontinued`、`per_page` → `perPage`）。bindings.ts の wrapper は引数を positional で受け、関数名も `list_low_stock` → `listLowStock` のように自動で変換される（どちらも commit 1 の git diff で確認済み）。

---

### 53.4 利用者操作フロー

> [D-194](../adr/2026-12-18-square-register.md) で替わる。締めの案内を最終取得と未確認の表示に替える。照会は回線がなくても使える。 この節の旧機種用の条件を新しい作業の根拠にしない。

ui-task-specs.md §UI-00 にある業務的な概要は、ここに **重複させない**（`memory/frontend-function-design-granularity.md` の規定）。本書は、実装の詳細寄りの内容に限定する。

**起動 / ホーム復帰時**:

1. `<HomePage />` が mount されると、`useHomeSummary()` で 4 つの useQuery を同時に発火する。
2. 4 つの useQuery は **独立** している（D-3）。そのため、1 件が失敗しても、他の 3 件は fetch を続ける。
3. 各カードは、`isLoading` の間は Skeleton を出す。成功したら data を表示し、失敗したら「取得失敗」と再試行ボタンを出す。

**PLU 通知バー条件**:

- `pluDirty.isLoading` の間は、バーを表示しない（誤判定を防ぐため）。
- `pluDirty.isSuccess && pluDirtyCount >= 1` のとき、バーを表示する。
- `pluDirty.isError` のときは、バーを表示せず、トーストで失敗を通知する（§53.5）。

**前日未取込み警告**（D-8 / SCREEN_DESIGN.md §ホーム画面の情報量バランス）:

- `csvImports.isSuccess && needsImportWarning === true` のとき、「前日分が未取込みです」の警告 UI を表示する。
- 判定式は `lastImportSettlementDate < yesterday` だ。ここで重要なのは、`imported_at`（取込みを実行した時刻）ではなく、`settlement_date`（精算日）で判定することだ。

**大ボタンクリック**:

- active route ボタン: 本 PR のスコープ内では該当なし。本 PR の時点の navigation.ts（SSOT）では、active なのは UI-00 ホームだけで、大ボタン群（CSV取込み / 日次売上 / 在庫照会 / 月次売上 / 商品管理 / 入出庫 4 / 棚卸し / バックアップ / 閾値設定）は全部 pending だ。これらは Phase 2 の後続 PR で、順次 active にする予定。
- pending route ボタン: 大ボタンの全部が当たる。Tooltip + `aria-disabled` + `onClick preventDefault` + `cursor-not-allowed` の組み合わせにする（D-2。HTML disabled は不採用）。Tooltip の文言は generic な「後続フェーズで着手予定」にする。各画面を Phase 2/3/4 のどれで始めても使える、汎用の表現だ。

**2026-08-26 時点**: 大ボタン群の route は全部 active 化済みになり、pending に該当するものは無くなった。ただし、pending route ボタンの表示の挙動（Tooltip + `aria-disabled`）は、将来 route を追加するときの予備の機構として維持する。

---

### 53.5 エラー表示

#### 部分障害許容パターン subsection

これは、D-3 の「独立 useQuery × 4」の直接の含意だ。1 つのクエリが失敗しても、その失敗が他の 3 クエリの表示・再 fetch に**伝搬しない**設計にする。

| 障害位置 | 表示 |
|---|---|
| sales クエリ失敗 | 「昨日売上カード: 取得失敗 / 再試行」のみ。他 3 カード + 大ボタン群 + PLU バーは正常 |
| lowStock クエリ失敗 | 在庫切れカード + 在庫少カード両方が「取得失敗」（同一 query 由来）。他は正常 |
| pluDirty クエリ失敗 | PLU バー非表示（誤検知より沈黙を選ぶ）+ Sonner トースト「PLU 通知の取得に失敗しました」（既存） |
| csvImports クエリ失敗 | 前日未取込み警告 UI 非表示（誤検知より沈黙を選ぶ）+ Sonner トースト「取込み履歴の取得に失敗しました」 |
| PC の外の控えの status クエリ失敗（UI-00-D12） | 知らせの Alert 非表示 + Sonner トースト「PC の外の控えの状態を取得できませんでした」。他の表示は正常 |

#### PC の外の控えの知らせ（UI-00-D12、D-114）

- 決定: ホームは `getOffsiteBackupStatus`（71 §71.11.5）を独立の query で読み、`stale = true` のときだけ、前日未取込み警告と同じ段に warning の Alert を出す。Alert の中には、`/settings/backup` への link「バックアップ画面へ」を置く。`stale = false` のときと、用意の前（`prepared = false`。用意していない店・「PC の外の控えをやめる」の後を含む。USB の控えは任意、owner 決定 2026-10-22、repo 外の回答台帳 TD-381）は、何も出さない。古さの判定（3 日）は MNT-01 が持ち、ホームは計算しない。Alert の文は原因で選ぶ。順と文は 68 UI-11b-D14 と同じにし、button の名前の前に「バックアップ画面の」を付ける（N = `days_since_last_success`）。どちらの画面も、USB を差し直しても直らない原因（記録・PC の中の backup・媒体の空き・読み戻しの不一致・保存先の folder）には、USB メモリが差してあるか確かめる文を出さない（D-127）。原因ごとの文は次のとおり。
  - (1) 記録の file が読めない（`last_failure_kind = state_unreadable`、71 §71.11.5）→「PC の外の控えの記録を読めません。USB メモリを差してバックアップ画面の「記録を作り直す」を押すか、使わないならバックアップ画面の「PC の外の控えをやめる」を押してください。」
  - (2) PC の中の backup が古い（`local_backup_old`、71 §71.11.5）→「PC の外の控えが {N} 日前のままです。PC の中の新しいバックアップが作られていません。バックアップ画面の「今すぐバックアップを作成」を押すか、自動バックアップと保存先の設定を確かめてください。」（一度も写せていなければ前半が「PC の外の控えがまだ写せていません。PC の中に新しいバックアップがありません。」）
  - (3) 写す元を確かめられない（`last_failure_kind = source_unverified`）→「PC の中の最新のバックアップを確かめられないため、PC の外へ写していません。バックアップ画面の「今すぐバックアップを作成」を押してください。」
  - (4) 媒体の空き・読み戻しの不一致・PC の中の保存先が媒体の InventoryBackup と同じ folder（`last_failure_kind` が `storage_full` / `verify_mismatch` / `backup_dir_is_medium_folder`）→「PC の外の控えが {N} 日写せていません。」（一度も写せていなければ「PC の外の控えがまだ写せていません。」）に、その種類の 43 の固定の文（43 §43.8.2〜§43.8.7 の表。例「USB メモリの空きが足りません」）を続ける。`backup_dir_is_medium_folder` では、button の名前の前に「バックアップ画面の」を付けて「PC の中の保存先が、USB メモリの InventoryBackup フォルダと同じです。バックアップ画面の「保存先を選ぶ」で PC の中の別のフォルダを選び直してください」とする（71 MNT-01-D11、2026-10-23）。
  - (5) それ以外（`io` を含む）→ 用意済みの媒体が見えているかどうかで、文を 2 つに分ける（68 UI-11b-D14 の (5) と同じ分け方、2026-10-23）。
    - 見えていない（`attached` が空）→「PC の外の控えが {N} 日写せていません。USB メモリが差してあるか確かめてください。」（一度も写せていなければ「PC の外の控えがまだ写せていません。USB メモリが差してあるか確かめてください。」）
    - 見えている（`attached` が空でない）→「PC の外の控えが {N} 日写せていません。USB メモリは差してありますが、写せません。いったん抜いて差し直し、直らなければ別の USB メモリをバックアップ画面の「この USB メモリを控えの保存先にする」で用意してください。」（一度も写せていなければ前半が「PC の外の控えがまだ写せていません。」）
- Why: owner 決定（2026-10-07、repo 外の回答台帳 TD-190 の Q4）「確かめて画面に出す」。店主はバックアップ画面を普段開かないので、写せない日が続いたことは、毎日開くホームで知らせる。toast では見落とす（UI-11b-D11 の L3 所感）。用意の前に出さないのは、用意が導入時の owner の作業で、店主に向けた知らせにならないためだ。
- Rejected alternatives: 共通レイアウトの全画面に帯を出す（営業中の入力の画面にも出続ける）／ toast で毎日知らせる（見落とす・営業中に出る）／ ホームで日数を計算する（業務の規則を UI に置く）
- 見直し契機: 「3 日」を owner が変えるとき（MNT-01-D8 の `OFFSITE_STALE_DAYS`）。ホームのデザインを刷新するとき

**retry 戦略**:

- TanStack Query の default の retry 3 回を、`retry: 1` に下げる（PR #48 の commit `c5f3786` の Provider 設定）。
- カード内の「再試行」ボタンは、`useQuery({ refetch })` を呼ぶ。
- pending route ボタンの誤認を防ぐため、Tooltip の文言「後続フェーズで着手予定」と `aria-disabled` で、スクリーンリーダーに伝える（各画面を Phase 2/3/4 のどれで始めても使える、汎用の表現。Codex PR #56 P2-1 の反映）。

**Exit 条件**（本パターン再検討トリガー）: ホームを 1 回ロードするときの fetch 件数が >500 件に膨れたら（例: lowStock の件数が増大したとき）、`get_low_stock_count` という専用の集約 CMD の新設を検討する。判定は、Phase 2 完了時の利用者デモ（Plans.md §第8段階 8-0 ゲート）でフィードバックを取って行う。

#### shadcn/ui コンポーネント採用

- カード内のエラー: shadcn の `<Alert variant="destructive">` で、アイコンとテキストと「再試行」ボタンを出す。
- トースト（pluDirty / csvImports の失敗時）: Sonner を使う（PR #50 で `<Toaster />` を mount 済み）。

横断 UI 規約の正典は、[../design-system/02-component-catalog.md](../design-system/02-component-catalog.md) の ⑥〜⑧ だ（旧 UI_TECH_STACK §6.1〜6.3 から移設）。共通 component のテンプレートを実装するのはタスク 7-8b（Phase 1 の残り）なので、本書は component 化までの暫定として、上記の shadcn を採用する。

---

### 53.6 ローディング表示

#### Skeleton 戦略（カード単位）

各 useQuery が `isLoading === true` の間は、対応する UI 要素を shadcn の `<Skeleton>` で置き換える。

| UI 要素 | Skeleton |
|---|---|
| 昨日売上カード | `<Skeleton className="h-8 w-32" />`（金額）+ `<Skeleton className="h-4 w-16" />`（点数。`count_points`・`length_cm` の 2 本〈`5 点・1.8 m`〉。[共通規則](10-common-rules.md) SPEC-UNIT-D3 の「表示する所」の表の 3 行目） |
| 在庫切れカード | `<Skeleton className="h-8 w-12" />` |
| 在庫少カード | `<Skeleton className="h-8 w-12" />` |
| PLU 通知バー | **非表示**（`isLoading` 中はバー判定不可） |
| 前日未取込み警告 | **非表示**（`isLoading` 中は判定不可） |

**根拠**:

- カード単位の Skeleton で、「何が読み込まれるか」を視覚的に予告する。
- バー系は、条件分岐を判定できない間は、表示しないほうが安全だ。バーが出てから消えると、ちらつきが酷いからだ。
- `pluDirty` / `csvImports` の最初の loading は、数百 ms 程度だ（`limit=1` + 件数集計）。ちらつきが問題になるかは、実機で判定する。

#### Tooltip ライブラリ

shadcn の `Tooltip` は、本 PR の commit 0 で導入済みだ（`src/components/ui/tooltip.tsx`、commit `c619c06`）。pending route の大ボタンには、`<TooltipTrigger asChild>` + `<TooltipContent>` で「後続フェーズで着手予定」を出す（Codex PR #56 P2-1 の反映。各画面に着手する phase に依存しない汎用の文言）。

#### 初回起動時の判定タイミング

`useHomeSummary` は 4 つの useQuery を並列に発火するが、それぞれの `isLoading` は個別に変わる。そのため、最初に成功したクエリから順に、Skeleton から data の表示へ移る。「全部揃ってから一気に出す」方法は採らない。全部を同時に待つと、UX が悪化するからだ。

---

### 53.7 ショートカット

**UI-00 自身は画面固有ショートカットを持たない**（UI-00 は表示専用ダッシュボードで、入力フォームがないため）。

グローバルの Ctrl+/ のショートカット一覧ダイアログは、Phase 2 の 8-6 として別 PR で実装され、`<RootLayout />` (UI-12) の層にマウントされる。詳細は [54-ui-shortcuts.md](54-ui-shortcuts.md)。UI-00 のページ内で Ctrl+/ を押すと、ダイアログの「このページ」セクションには「現在のページに固有のショートカットはありません」と表示される（[54-ui-shortcuts.md §54.1 / §54.4](54-ui-shortcuts.md)）。

各画面の PR で固有のキーの組合せが必要になった場合は、`src/features/shortcuts/data.ts` の `SHORTCUTS` 配列に `category: "screen"` の行を追記すれば、一覧に出る。この拡張点は確立済みだ。

---

### 53.8 備考

- **大ボタンの 3・4 つ目**: D-138 の後は、「商品と在庫」と「在庫切れ・在庫少」になる（下の UI-00-D13）。今の build では、3 つ目が在庫照会、4 つ目が商品管理だ（Q-1 採用、モックアップ準拠）。月次売上へは、サイドバーの「ほかの作業」を経由して遷移する（[ui-task-specs.md §UI-12](../architecture/ui-task-specs.md) のサイドバー定義で既済）。
- **UI-00-D13（D-138、2026-10-24、proposed・未実装）**: 在庫照会と商品検索・一覧が 1 つの画面「商品と在庫」になる（[50](50-ui-product-list.md) UI-01a-D14）ので、「毎日の作業」の 3 枚目を「商品と在庫」（`/products`）、4 枚目を「在庫切れ・在庫少」（`/products?status=low_stock`、サイドバーの在庫切れ・在庫少の入口と同じ先）にする。Why: 2 つの入口が同じ画面を指すと選ぶ手間だけが残る（Hick の法則）。空いた枠に発注の準備の一覧を置くと、ホームの在庫切れ・在庫少の件数のすぐ近くから 1 回でその一覧を開ける（今は在庫照会を開いてチップを押す 2 回）。件数の card は今のまま導線にしない（D-089）。Rejected: 月次売上を置く（日次売上の画面のタブから 1 回で開ける）、3 枚にする（2×2 の格子が欠ける）。見え方は runtime の Windows native L3 で owner が確かめる。
- **pending route UX**: Tooltip + `aria-disabled` + cursor-not-allowed の 3 層で、誤クリックを防止する（D-2）。サイドバーの pending と一貫させる。
- **specta 化済み 4 コマンド**: `get_daily_sales` / `list_low_stock` / `list_plu_dirty` / `list_csv_imports`（commit 1 `2c1ac37` で完了）。本書の §53.3 は、これらが specta 化されている前提で記述している。
- **struct field snake_case**: bindings.ts は、struct field を snake_case のまま出力する（specta の default、commit 1 で確認済み）。本書の §53.2 に、snake_case 直接アクセスを採用すると明記した。
- **デザイン哲学**: 白と青みの灰のパレット + アイコン + 区切り線（D-198）。出典 [../design-system/00-foundations.md](../design-system/00-foundations.md)「4色エリアモデルの扱い」
- **デスクトップ前提**: `memory/desktop-app-ui-constraints.md` 準拠（レスポンシブ非対象、hover 許容、URL 内部識別子、ウィンドウタイトル動的更新）

---

### 53.9 非目的

| やらないこと | 理由 | 責務を持つモジュール |
|---|---|---|
| 8-6 Ctrl+/ ショートカット一覧ダイアログ | UI-00 マージ後の別 PR で実装（Q-3） | [UI-shortcuts](54-ui-shortcuts.md) |
| pending route の新設実装 | 大ボタンは aria-disabled + Tooltip のみ (D-2、HTML disabled 不採用) | UI-01a (Phase 3) / UI-02〜10 (Phase 3-4) |
| ダッシュボードの詳細化（チャート / トレンド表示） | サマリは「朝一の状況把握」に限定 | 月次売上 (UI-09b) / 日次売上 (UI-09a) |
| `DailySaleItem.source` 等の enum 化 | D-061 (e) により generated enum 化済み | 56-ui-daily-sales.md §56.2 |
| UI-08 PLU 書出し本体 | 通知バーから遷移ボタンのみ、本体は Phase 4 | UI-08 (Phase 4 10-3) |
| ユーザー認証 / ログイン | 単一店舗 1 利用者前提、認証層なし | プロジェクトスコープ外（CLAUDE.md） |

---

### 53.10 orchestration test contract（UI-00-D11）

UI-00 の回帰 test は、表示 component 用の手組み `UseQueryResult` fixture だけで完了扱いにしない。production `useHomeSummary` と QueryClient を通し、mock boundary を generated `commands.*` に置く。

| Test owner | 守る接続点 |
|---|---|
| `hooks/useHomeSummary.test.tsx` | 4 query の exact command 引数 / distinct literal key、派生値、strict未取込み境界、1 query error時の他query継続 |
| `hooks/useYesterdayDate.test.tsx` | fake local Dateによる初期値、hidden中不変、翌日visible復帰時の再計算、listener cleanup |
| `HomePage.test.tsx` | 実hookから前日未取込み警告、PLU / 取込み履歴error toast、部分障害時の他表示継続までのmain wiring |

各 test file は、`UI-00` の token で WF-TRACE-04 へ接続する。新規の REQ coverage や、`90-traceability.md` の生成差分は作らない。`SummaryCards.test.tsx` の手組みの fixture は、DOM characterization として維持する。ただし、本 contract の代替にはしない。

---

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-05-09 | 8-1 UI-00（本 PR commit 2） | 新規作成。実装プラン [2026-05-09-phase-2-ui-00.md](../archive/plans/2026-05-09-phase-2-ui-00.md) §関数設計書の章立て / §事前確定事項 D-1〜D-10 / Q-1〜Q-3 を関数設計書形式（業務ロジックあり版テンプレ初適用）で転記。commit 1 `2c1ac37` の specta 化を前提に §53.2 / §53.3 を記述 |
| 2026-05-09 | 8-1 UI-00（commit 4-5 plan レビュー反映） | レビュー指摘 11 件反映: §53.2 派生値表に「計算箇所」列追加 + `count-stock-status.ts` 純関数仕様明記（P2-B）/ §53.3 sales クエリ `enabled` を `yesterday !== null` から `true` に変更 + 根拠注釈追記（P2-C）/ §53.3 `useYesterdayDate` 再評価メカニズムを Visibility API listener 版に明確化（P2-A）/ §53.9 非目的に Vitest unit test 行追加（P3-F）|
| 2026-05-09 | 8-1 UI-00（commit 4-5 実装完了） | `41929f5` features/home 11 ファイル新規 (types / lib/count-stock-status / hooks 2 / components 7) + commit 5 (本 commit) HomePage + `src/routes/index.tsx` 差替 (search_products demo 93 行 → `<HomePage />` mount 5 行)。LSP/Skills Policy hook 全 13 ファイル URI diagnostics 空 + npm run typecheck / lint (初回 6 errors → 修正後 0) / format (prettier --write 統一) 全 pass。詳細は Plans.md L23 trace |
| 2026-07-29 | 監査是正 順10 / P8b-2 | §53.10 `UI-00-D11` を追加し、実hook / QueryClientを通る4 query・派生値・部分障害、visibility日付またぎ、HomePage warning / toastのtest ownerとmock境界を確定。Vitest未着手の旧非目的を削除 |
| 2026-09-16 | ㉔ mockup-c 採用 | 入口 card を icon + 題名 + 1 行説明（`NavItem.description`）にし、売上データ取込みを primary 強調。summary に PLU 未反映 card を追加（4 枚）。補助文言は状態の説明（D-089） |
| 2026-09-16 | ㉔ GA4 | owner L3 round 1: PLU 未反映 card を撤去し summary 3 枚へ、入口 card の icon / 題名の揃えと上下余白、在庫切れ・在庫少の件数に状態色 |
| 2026-10-07 | D-114（backup の PC の外の控え、design lane） | §53.1 に `OffsiteBackupWarning`、§53.5 に PC の外の控えの知らせ（UI-00-D12）と query 失敗の行を追加（runtime は後続の lane） |
| 2026-10-23 | D-114（PC の外の控えの runtime (b) の起票、plan-first） | UI-00-D12 の (5) を、用意済みの媒体が見えているか（`attached`）で 2 つの文に分けた（design lane の closeout の申し送り (a)） |
| 2026-10-23 | D-130（PC の外の控えの runtime (b) の J1 の owner の決定、plan-first） | UI-00-D12 の (4) に `backup_dir_is_medium_folder`（PC の中の保存先が媒体の InventoryBackup と同じ folder）とその文を足した（71 MNT-01-D11） |
| 2026-11-02 | D-114・D-130（PC の外の控えの runtime (b) の実装） | §53.1 の `OffsiteBackupWarning` を実装済みにした |
