# Plan Packet: 全商品の在庫の動きを 1 つの一覧で見る「在庫の履歴」

店主が商品を先に決めなくても、在庫がいつ・なぜ・いくつ動いたかを新しい順に見られる画面を足す。新しい UI の 1 枚目なので、画面の枠 `WorkFrame` もこの PR で作る。

先に main に入っている前提の PR が 2 つある。どちらかが入っていなければ、実装を始めない。

- 色・書体・左のメニューの PR（branch `feat/ui-foundation-colors-menu`。以下「メニューの PR」）。この PR は色の値と書体を決めず、入っている token を使う。
- [PR #420](https://github.com/higekiri-w/inventory-system-desktop/pull/420)。画面の仕様を下絵の方向から起こす決定 D-196 を持つ。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: Tauri の command を 1 つ足し、route と search の状態を持つ operator の画面と左のメニューの行き先を変える（[DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers の R3）。DB の表・列・index は変えず、記録を書く処理にも触れない。

## Goal

Goal Invariant:

### 最小完了条件

- 店主が左のメニューの「在庫の履歴」を開くと、全商品の在庫の動きが新しい順に並ぶ。商品名・何があったか・期間で絞り、1 行を選んで元の記録まで行ける。戻ると、さっきの続きから見られる。

### 失敗定義

- 取り消していない記録が、どの絞り込みでも出てこない。または、続きを読むと行が抜けるか重なる。
- 1 つの商品に絞ったのに、別の商品の動きが混ざる。
- 起きていないことを起きたように見せる。登録したときの数を「仕入れた」と出す、確かでない今の在庫を 1 つの数で言い切る、読めなかったのに 0 件と出す、がこれに当たる。
- 取り消した記録、または今ある 2 つの履歴の画面に、メニューか画面から行けなくなる。

### 非目的

- 履歴からの取り消し、廃棄や数の直しの入力、月の紙、CSV の出力。
- Square の会計の行。会計の時刻も、まだ記録に無いので出さない。
- 今ある「入出庫履歴」と商品別の「在庫変動履歴」を外すこと、その見た目や動きを変えること。
- 商品の画面から履歴を開く入口と、履歴から商品の画面へ行く入口。商品の新しい画面の PR で両方を一緒に足す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

### 正本

- 新設 `81-ui-stock-history.md`（`docs/function-design/`。UI-06d）。下の「画面の仕様」と UI-06d-D1〜D9 をここへ移す。
- [44](../function-design/44-cmd-inventory.md) §23.8・§23.9・§23.10: `list_stock_history` を足し、2 つの読取りが受ける条件を書き直す。
- [65](../function-design/65-inventory-record-traceability.md) §65.3・§65.7.1・§65.8.2、[66](../function-design/66-ui-stock-movements.md) §66.1: 新しい画面との役割の分け方。
- [52](../function-design/52-ui-shared-layout.md) §52.1・§52.3・§52.4、[59](../function-design/59-ui-shared-patterns.md) §59.1: route、メニュー、`WorkFrame`。
- [10](../function-design/10-common-rules.md) SPEC-UNIT-D3 の「表示する所」の表に 1 行、[20](../function-design/20-io-product-repo.md) §2.3 に検索の条件を共有すること。
- 索引と要件: `docs/FUNCTION_DESIGN.md`、`docs/SCREEN_DESIGN.md`（§2 と「入出庫履歴・在庫変動追跡」）、`docs/ARCHITECTURE.md` の UI の表、`docs/architecture/ui-task-specs.md`、`docs/spec/requirements.md` の REQ-303（全商品でも見られること）と REQ-206・207 の UI の欄、`docs/spec/requirements-coverage.md`、`docs/function-design/90-traceability.md`（生成）。

### Rust

- `src-tauri/src/db/product_repo.rs`: `search_products` の中にある 5 列（商品名・商品コード・元JAN・店内コード・メーカー品番）の部分一致の条件を、1 つの関数に取り出す。商品の検索の結果は変えない。
- `src-tauri/src/db/inventory_repo.rs`: `list_history_movements` と `list_history_counts` の条件を、内部の型 `HistoryFilter`（商品コードと種別は任意、検索語の並び、日付の範囲）で受ける。行に商品コード・商品名・単位を足す。条件は付ける分だけ SQL に組む。
- `src-tauri/src/biz/inventory_service/list.rs`・`mod.rs`、`src-tauri/src/biz/mod.rs`: 並べて切る本体を 1 つの内部関数にし、`list_movements` と新しい `list_stock_history` が使う。
- `src-tauri/src/cmd/inventory_cmd.rs`、`src-tauri/src/lib.rs`（登録の 2 か所と command の一覧の comment）、`src-tauri/src/finite_enum_contract_tests.rs`、`src-tauri/tests/design_compliance_test.rs`（`SKIP_DOCS` に 81）、`src/lib/bindings.ts`（生成）。

### Frontend

- 新設 `src/components/patterns/WorkFrame.tsx` と test、`src/features/stock-history/`（`StockHistoryPage.tsx`・`types.ts`・hook・test）、`src/routes/inventory/history.tsx`。`src/routeTree.gen.ts` は生成。
- `src/lib/query-keys.ts`: `stockMovements.root()` の下に、全商品の履歴の key を足す。
- `src/config/navigation.ts` と test: 「在庫の履歴」を `/inventory/history` へ向けて足し、今の `/inventory/records` の項目（id `ui-02b-05b`）は名を「入出庫履歴」にして「ほかの作業」へ置く。見出しの名と項目の並びはメニューの PR が決めた形に合わせ、それを数えている Sidebar の test も直す。
- `src/hooks/unsaved-changes-guard-sweep.test.ts`: 入力を持たない画面の表に `StockHistoryPage` を足す。

### 触らない

- `src/features/stock-movements`・`src/features/inventory-records` と、その test。`MovementQuery` と `StockHistoryItem` の形。
- `src/lib/app-router.ts`、`src/components/patterns/ListShell.tsx`、`RootLayout.tsx`、`src/lib/invalidation-contract.ts`。
- `docs/design-system/`、`docs/quality/review-checklist.md`、UI スキル。決まりのほうは D-196 のとおり別の PR で改める。

## Acceptance Criteria

- AC1 `/inventory/history` を search なしで開くと、今日を含む 30 日分の全商品の変動と計数が、ADR SPEC-STK-CNT-D1 の鍵の新しい順に出る。期間の終わりは切らず、先の日付で入れた記録も見える。
- AC2 どの行も「何があったか」の 8 つの分類のちょうど 1 つに入る。登録したときの数は「仕入れた」に出ず、棚卸しの明細を持つ計数は「数を直した」に出ない（`test_list_stock_history_req303_groups_partition_all_rows`）。
- AC3 検索語は空白（全角を含む）で分け、全部の語を含む商品だけが残る。商品を 1 つに絞ると商品コードの完全一致になり、商品名が一部重なる別の商品は 1 行も出ない（`test_list_stock_history_req303_keyword_requires_every_word`・`test_list_stock_history_req303_product_code_is_exact`）。
- AC4 201 件以上あるとき、総数が見え、「次へ」で最後まで読める。全ページを足すと、行の抜けと重なりが無い。範囲の外のページでは空の一覧でなく「最初のページへ」を出す（`test_list_stock_history_req303_pages_cover_every_row_once`、画面は `StockHistoryPage.test.tsx`）。
- AC5 `StockHistoryPage.test.tsx` の実 router の test で確かめる。行を選んで右の「〇〇 を開く」で元の記録へ行き、「前の画面へ戻る」で戻ると、絞り込み・ページ・選んだ行が同じで、その行が一覧の見える所にある。左のメニューから入ると始めからになる。
- AC6 取り消した記録の動きは一覧に出ない（`test_list_stock_history_req208_hides_voided_movements`）。「取り消した記録を見る」を押すと、入出庫履歴が状態「取消済み」（`status=canceled`）で開く。履歴から開いた記録を取り消して戻ると、その行は消え、右には別の記録を黙って出さず、一覧に無いことを言う。
- AC7 右の「今の在庫」（`StockWithRecheck`）は、要再確認の商品なら範囲と「要再確認」と直し方の案内を出す。商品の情報だけが読めないときは、一覧と右のほかの欄はそのまま使える。
- AC8 数えた行（`kind` が `count`）は「数えた数」を出し、増減は「—」にする。長さの商品はどの数も m で出す。
- AC9 読み込み中・0 件・失敗を見分けられ、失敗には「もう一度読む」がある。件数と結果は `role="status"` で読まれる。
- AC10 旧い 2 つの画面は変わらない。`src/features/stock-movements` と `src/features/inventory-records` の test、`list_movements` の Rust の test は、1 行も直さずに通る。`src/lib/bindings.ts` の差分は追加だけになる。
- AC11 `cargo test`、`cargo clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`npm run lint`、`npm test`、`npm run build`、`cargo run --bin generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh` が通る。

## Design Readiness

### 1 本にまとめる理由

読取りだけを先の PR にする案（案 2）と比べ、読取り・枠・画面を 1 本にする（案 1）。読取りに足すのは、商品を決めない読み方、検索語、分類、行の商品名と単位の 4 つで、旧い商品別の画面だけで意味を持つものは残らない。単位だけは旧い画面でも使えそうに見えるが、商品の情報が読めないときに長さの行を整数で出すことは、10 の SPEC-UNIT-D3 と 66 の UI-06c-D5 が決めた動きで、直す対象ではない。先に出すと、使う画面の無い command と型が main に入る。

### 画面の仕様（81 に置く文）

在庫の履歴は、店の全商品について、在庫がいつ・なぜ・いくつ動いたかを新しい順に 1 行ずつ出す。上に画面の名、その下に絞り込み、左に一覧、右に選んだ 1 行、いちばん下に件数を置く。左と右は別々に動き、上と下の帯は動かない。

絞り込みは 3 つある。商品名か番号の検索欄、「何があったか」、期間（今日・7日・30日・月を選ぶ）で、開いたときは 30 日になる。その隣に「取り消した記録を見る」を置く。

1 行には、日、商品、何があったか、増減、記録したときの在庫を出す。同じ日が続くときは最初の行にだけ日を見せ、残りの行の日は読み上げにだけ渡す。今年でない日には年を付ける。

行を選ぶと、右に商品名と商品コード、日、何があったか、増減、記録したときの在庫、保存した日時を出す。その下に元の記録を開くボタン、今の在庫、「この商品だけを見る」を置く。元の記録が無い行には「元の記録はありません」と書く。まだ選んでいなければ、右は先頭の行になる。

「この商品だけを見る」を押すと、検索欄の代わりに「〇〇 だけを見ています」と「すべての商品に戻す」が出る。このときだけ、期間で「すべて」も選べる。たまにしか動かない商品は、30 日や 1 か月では何も出ないことがあるからだ。

| 分類（wire の値） | 画面の言葉 | 入る行 |
|---|---|---|
| `sold` | 売れた | `sale_auto`・`sale_manual` |
| `received` | 仕入れた | `receiving` のうち、登録したときの数でない行 |
| `returned` | 返品・交換 | `return` |
| `disposed` | 廃棄・破損 | `disposal` |
| `transferred` | 詰め替え・切り分け | `transfer` |
| `adjusted` | 数を直した | 棚卸しの明細を持たない計数 |
| `stocktaken` | 棚卸しで数えた | 棚卸しの明細を持つ計数と、`stocktake` の変動 |
| `registered` | 登録したときの数 | 元の記録が無い `receiving`（`INITIAL_STOCK_SQL`） |

### 決めたこと（81 の UI-06d-D1〜D9）

- **D1 新しい command にする。** `list_stock_history(query: StockHistoryQuery)` を足し、`list_movements` は引数も応答も変えない。`StockHistoryQuery` は `product_code`・`keyword`・`date_from`・`date_to`・`group`（どれも無くてよい）と `page`・`per_page`。応答の行 `StockHistoryRow` は `group`・`product_code`・`product_name`・`stock_unit` と、今の `StockHistoryItem` を持つ。`MovementQuery` を広げる案は採らない。商品コードが任意になると、旧い画面の渡し忘れが全商品の結果に化ける。種別と分類の 2 つの絞り込みが 1 つの型に並ぶ点も紛らわしい。並べて切る処理は 1 つだけなので、2 つの画面の順は食い違わない。
- **D2 分類は BIZ が決め、行に付けて返す。** 画面は言葉に直すだけにする。DB の値から画面が決めると、絞り込みと表示で規則が 2 つになる。言葉は下絵に寄せるが、「ばらした」だけは「詰め替え・切り分け」にする。いくつかの商品を 1 つに詰めた記録（台帳 TD-686）も入るうえ、記録する画面と詳細がこの言葉を使っているからだ。
- **D3 「前の在庫」は出さない。** 下絵は「前 → 後」を出すが、記録からは求められない。数えた日より前の日付で後から入れた仕入れは在庫に足されないので（[在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）、`stock_after − quantity` は実際に無かった数になる。たとえば 10 と数えた後に、前の日付で仕入れ 5 を入れても在庫は 10 のままで、引き算では「前」が 5 になる。
- **D4 確かでない在庫。** 行の数は保存した時点の写しなので、見出しを「記録したときの在庫」にする。今の在庫は右の欄に別に出し、`StockWithRecheck` と `StockRecheckNotice` を通す。片方だけだと、古い数を今の数と読み違える。
- **D5 取り消した記録。** 一覧には出さない（65 §65.8.2、台帳 TD-848）。見る道は、今ある入出庫履歴の状態「取消済み」をそのまま使い、画面にそこへの入口を置く。日時・理由・中身は記録の詳細が既に出すので、新しい一覧は作らない。
- **D6 続きの読み方。** 1 ページ 200 件（BIZ の上限）で、今ある `Pagination` を一覧の下に置く。「続きを見る」を押すたびに下へ足していく形は採らない。ページは URL に載るので戻ったときに同じ所が出るが、足した分は載らず、別々の時に読んだページのつなぎ目で行が抜けうる。
- **D7 行って戻る。** `q`・`kind`・`period`・`month`・`product`・`page`・`selected` を URL に置き、元の記録へは今の href を `returnTo` で渡す（DSR-18）。行を選ぶ操作は履歴を増やさず、一覧も動かさない。戻ったとき、一覧が先頭にあって選んだ行が見えなければ、その行を見える所へ動かす。URL が変わると router が覚えた位置は使えなくなるので、位置は選んだ行で戻す。
- **D8 選んだ行が一覧に無いとき。** 右に「選んでいた記録は、この一覧にありません。」と「取り消した記録を見る」を出す。先頭の行に黙って替えると、取り消した記録と取り違える。
- **D9 `WorkFrame`。** 受け取るのは、画面の名、絞り込み、左、右、下の文の 5 つ。左の箱には、商品一覧の箱と同じ 2 つの印（`data-list-scroll-container` と `data-scroll-restoration-id="products-list"`）を付ける。こうすると、先頭へ戻す処理と位置を覚える処理をそのまま使える。戻る道筋・下の主なボタン・右の無い形は、使う画面がまだ無いので作らない。

### 外す決まりと理由（D-196）

D-196 により、下絵の方向から起こす画面では、今ある画面に合わせる決まりを packet ごとに外せる。この画面で外すのは次の 5 つで、ほかはそのまま守る。

- [00](../design-system/00-foundations.md) の「既存画面の視覚言語を継承する」: 新しい枠の 1 枚目なので、合わせる相手がまだ無い。
- [04](../design-system/04-backbone.md) 原則 6 と [DSR-22](../design-system/01-decision-rules.md) の `PageShell`・`ListShell`: 縦に積む形では、一覧と選んだ 1 行を同時に見られない。
- 04 原則 5 の見出しの説明文: 画面の名と一覧の見出しで足りる。
- 04 原則 10 と DSR-22 の現在行の左の線と badge: 選んだ行は薄い地と太い商品名、`aria-current="true"` で示す。色だけに頼らない DSR-08 は守る。
- [DSR-17](../design-system/01-decision-rules.md) の、表の箱を scroll させるのは商品一覧だけという限定: 左の箱が 2 つ目になる。

### 前提と限り

- 読む行は、商品を決めないときは期間の分、決めたときはその商品の分になる。DB に日付だけの index は無い。月か 30 日に区切るので足さないが、店の PC での速さは未実測。遅ければ index を別の PR で足す。
- 商品コードの条件を「無ければ全部」と 1 つの SQL に書くと、SQLite は index を使わず全部を読む（`EXPLAIN QUERY PLAN` が `SCAN m` を返す。条件を付ける分だけ組むと `SEARCH m USING INDEX`。Python の sqlite3 で同じ形の表に当てて確かめた）。だから、付ける分だけ組む。
- `returnTo` は 500 字までで、日本語は 1 字が 9 字になる。検索語 40 字で 457 字、45 字で 502 字だった（`defaultStringifySearch` に月・ページ・選んだ行を足して測った）。超えたときは詳細の既定の戻り先（入出庫履歴）に着く。40 字を超えて商品を探す使い方は見込まない。
- 入出庫履歴には、来た画面へ戻る仕組みが無い。「取り消した記録を見る」からは、左のメニューで戻る。
- 店の答えで決める問いは残っていない。取り消した記録の見せ方は、D5 で今の決定と今の道を保った。

判定: 計画の review に出せる。実装は、冒頭の 2 つの PR が main に入ってから始める。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-303・UI-06d-D1 | 81、44 §23.8〜§23.10 | `list.rs`、`inventory_cmd.rs`、`lib.rs` | T1・T5・T11 | L3-1 |
| UI-06d-D2・D-061 | 81、44 §23.8 | `list.rs`、`finite_enum_contract_tests.rs` | T2・T17 | — |
| ADR SPEC-STK-CNT-D1（並びの鍵） | 44 §23.8 | `list.rs`（規則は変えない） | T1、既存 `test_list_movements_req303_req205_orders_counts_and_movements_by_ledger_key` | — |
| ADR D9（登録したときの数の印） | 44 §23.8 | `INITIAL_STOCK_SQL`（変えない） | T2 | — |
| UI-06d-D3・`stock_after` の意味 | 65 冒頭、81 | `StockHistoryPage.tsx` | T12 | L3-1 |
| UI-06d-D4・ADR SPEC-STK-CNT-D3 | 81、66 §66.5 | `StockHistoryPage.tsx`、`StockWithRecheck`（変えない） | T13 | — |
| UI-06d-D5・D-163・REQ-208 | 65 §65.4.1・§65.8.2 | `inventory_repo.rs`、`StockHistoryPage.tsx` | T6・T10 | L3-3 |
| UI-06d-D6 | 81、44 §23.8 | `list.rs`、`Pagination`（変えない） | T5・T14 | — |
| UI-06d-D7・REQ-207・TRACE-D2・TRACE-D11・DSR-15・DSR-18 | 65 §65.2、81 | `history.tsx`、`StockHistoryPage.tsx`、`resolve_movement_source`（変えない） | T8・T9、既存 `test_resolve_movement_source_req207_known_references` | L3-2 |
| UI-06d-D8 | 81 | `StockHistoryPage.tsx` | T10 | — |
| UI-06d-D9・DSR-17 | 59 §59.1、81 | `WorkFrame.tsx` | T9・T16 | L3-1 |
| TRACE-D12（検索欄）・REQ-103 | 65 §65.2、20 §2.3 | `SearchBar`（変えない）、`product_repo.rs` | T3・T4、既存 `search_products` の test | — |
| SPEC-UNIT-D3・D11 | 10 | `StockHistoryRow` の `stock_unit`、`StockHistoryPage.tsx` | T12 | — |
| D-052（書いた後の読み直し） | `invalidation-contract.ts`（変えない） | `query-keys.ts` | T10 | — |
| UI-12（メニュー） | 52 §52.3・§52.4 | `navigation.ts` | T15 | L3-1・L3-3 |
| UI-USW-D3（未保存の守りの一覧） | UI_TECH_STACK | `unsaved-changes-guard-sweep.test.ts` | 既存の同じ file の画面の表の照合 | 入力が無いので守りは付けない |
| UI-06c・REQ-206（旧い 2 画面） | 66、65 §65.8.1 | 触らない | 既存の test を直さずに通す | 見た目は非対象 |

隣の契約で Scope の外と確かめたもの: `list_inventory_records`（記録ごとに代表の商品 1 つしか返さず、増減を持たないので使わない）、記録の取消の command と窓、CSV の出力（TRACE-D8）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 REQ-303 | 商品をまたぐと順が崩れる | Rust | `test_list_stock_history_req303_orders_all_products_by_ledger_key` | 商品ごとに並べてからつなぐ |
| T2 UI-06d-D2 | 分類の漏れと取り違え | Rust | `test_list_stock_history_req303_groups_partition_all_rows` | 登録したときの数を仕入れに入れる、どの分類にも入らない行がある |
| T3 AC3 | 似た名前の商品が混ざる | Rust | `test_list_stock_history_req303_product_code_is_exact` | 商品コードを部分一致で当てる |
| T4 AC3 | 2 語で探せない、商品の検索が変わる | Rust | `test_list_stock_history_req303_keyword_requires_every_word` | 語をまとめて 1 つの条件にする、全角の空白で分けない |
| T5 UI-06d-D6 | ページの間で抜ける・重なる | Rust | `test_list_stock_history_req303_pages_cover_every_row_once` | 切る位置を 1 ずらす、件数に計数を入れない |
| T6 D-163 | 取り消した記録が出る | Rust | `test_list_stock_history_req208_hides_voided_movements` | `is_voided` の条件を外す |
| T7 入力の検査 | 不正な日付とページを受ける | Rust | `test_list_stock_history_req303_rejects_invalid_date_and_page` | 検査を `list_movements` の側にだけ残す |
| T8 DSR-15 | 壊れた URL で画面が落ちる | Vitest | `stock-history search: 不正な値は既定に戻り、数字だけの検索語と商品コードは文字のまま往復する` | schema の `catch` を外す |
| T9 UI-06d-D7 | 戻ると絞り込みか行を見失う | Vitest（実 router） | `StockHistoryPage: 元の記録から戻ると絞り込み・ページ・選んだ行が残り、行が見える所に出る` | `selected` を URL に載せない、見える所へ動かす処理を消す |
| T10 UI-06d-D5・D8・D-052 | 取り消した後に古い行や別の記録を見せる | Vitest（実 router） | `StockHistoryPage: 記録を取り消して戻ると読み直し、選んでいた記録が無いことを言う` | key を `stockMovements.root()` の外に置く、先頭の行に替える |
| T11 AC1 | 絞りを変えた後に前の応答が入る、先の日付が消える | Vitest | `StockHistoryPage: 期間と絞り込みを query に写し、変えると 1 ページ目から読む` | key から条件を落とす、期間の終わりを今日で切る |
| T12 AC8 | cm の数がそのまま出る、無い増減を出す | Vitest | `StockHistoryPage: 長さの商品は m、数えた行は数えた数と「—」で出す` | 単位を渡さない、計数の増減を計算する |
| T13 AC7 | 確かでない在庫を言い切る、商品の失敗で全部が消える | Vitest | `StockHistoryPage: 要再確認は範囲で出し、商品の情報が読めなくても一覧は残る` | `stock_quantity` をそのまま出す |
| T14 AC4・AC9 | 失敗を 0 件と見せる、範囲の外で行き止まり | Vitest | `StockHistoryPage: 読み込み中・0 件・失敗と読み直し・範囲の外のページを見分ける` | error を空の配列にする |
| T15 UI-12 | 旧い履歴の入口が消える | Vitest | `navigation keeps both 在庫の履歴 and 入出庫履歴` | `ui-02b-05b` を外すか行き先を替える |
| T16 UI-06d-D9 | 件数が読まれない、見出しが 2 つになる | Vitest | `WorkFrame: h1 は 1 つ、下の文は status、左の箱は scroll の印を持つ` | `role` か印を外す |
| T17 D-061 | wire の値がずれる | Rust | `finite_enum_contract_tests.rs` に `StockHistoryGroup` を足す | 値を 1 つ改名する |

red を見る注入は T2・T3・T5・T6（Rust）と T9・T10（画面）で行う。T2 は変動の 7 つの種別、登録したときの数、棚卸しの明細を持つ計数と持たない計数を 1 件ずつ入れ、分類ごとに読んだ行の和が全件と一致することを見る。

## L3

実機の画面の大きさは 1366×768・表示倍率 100%。使うのは合成のデータだけで、仕入れ・廃棄・詰め替え・棚卸し・取り消した記録と、一覧が 1 画面に収まらない数の行を入れておく。

- L3-1 左のメニューの「在庫の履歴」を押す。一覧と右の欄が同時に見え、横に動かさなくても「記録したときの在庫」まで読める。何があったかと、増えたか減ったかが、色を見なくても分かる。
- L3-2 「何があったか」で「仕入れた」を選び、一覧を下へ動かして 1 行を押す。右の「入庫記録 #… を開く」を押し、開いた画面で「前の画面へ戻る」を押す。「仕入れた」のまま、さっきの行が選ばれて見えている。
- L3-3 「取り消した記録を見る」を押す。「入出庫履歴」が開き、状態が「取消済み」で、取り消した記録が並ぶ。左のメニューの「ほかの作業」にも「入出庫履歴」がある。
