# Plan Packet: 全商品の在庫の動きを 1 つの一覧で見る「在庫の履歴」

店主が商品を先に決めなくても、在庫がいつ・なぜ・いくつ動いたかを新しい順に見られる画面を足す。新しい UI の 1 枚目なので、画面の枠 `WorkFrame` もこの PR で作る。

色・書体・左のメニューの [PR #422](https://github.com/higekiri-w/inventory-system-desktop/pull/422)（以下「メニューの PR」）が main に入ってから、実装を始める。この PR は色の値と書体を決めず、入っている token を使う。画面の仕様は、[D-196](../decision-log.md) のとおり下絵の方向から起こす。

## Workflow State

- Risk: R3
- Plan Commit: 2ff72aef56ef28d4d2c83b6d54d698e13088ef2c
- Amendments: none

## Risk

Risk: R3

Reason: Tauri の command を 1 つ足し、route と search の状態を持つ operator の画面と左のメニューの行き先を変える（[DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers の R3）。DB の表・列・index は変えず、記録を書く処理にも触れない。

## Goal

Goal Invariant:

### 最小完了条件

- 店主が左のメニューの「在庫の履歴」を開くと、全商品の在庫の動きが新しい順に並ぶ。商品名・何があったか・期間で絞り、1 行を選んで元の記録まで行ける。戻ると、さっきの続きから見られる。

### 失敗定義

- 取り消していない記録が、どの絞り込みでも出てこない。または、記録が変わっていないのに、続きを読むと行が抜けるか重なる。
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

- 新設 `81-ui-stock-history.md`（`docs/function-design/`。UI-06d）。下の「画面の仕様」と UI-06d-D1〜D10 をここへ移す。
- [44](../function-design/44-cmd-inventory.md) §23.8・§23.9・§23.10・§23.13 と [21](../function-design/21-io-inventory-repo.md) の `list_history_movements`・`list_history_counts`: `list_stock_history` を足し、2 つの読取りが受ける条件と呼び出し元を書き直す。
- [65](../function-design/65-inventory-record-traceability.md) §65.3・§65.7.1・§65.8.2、[66](../function-design/66-ui-stock-movements.md) §66.1: 新しい画面との役割の分け方。
- [52](../function-design/52-ui-shared-layout.md) §52.1・§52.3・§52.4、[59](../function-design/59-ui-shared-patterns.md) §59.1: route、メニュー、`WorkFrame`。
- [10](../function-design/10-common-rules.md) SPEC-UNIT-D3 の「表示する所」の表に 1 行、[20](../function-design/20-io-product-repo.md) §2.3 に検索の条件を共有すること。
- 索引と要件: `docs/FUNCTION_DESIGN.md`、`docs/SCREEN_DESIGN.md`（§2 と「入出庫履歴・在庫変動追跡」）、`docs/ARCHITECTURE.md` の UI の表と CMD-06 の呼び出し先、`docs/architecture/ui-task-specs.md`・`cmd-task-specs.md`（CMD-06）、`docs/diagrams/current-system.md` のメニューと戻り先、`docs/spec/requirements.md` の REQ-303（全商品でも見られること）と REQ-206・207 の UI の欄、`docs/spec/requirements-coverage.md`、`docs/function-design/90-traceability.md`（生成）。

### Rust

- `src-tauri/src/db/product_repo.rs`: `search_products` の中にある 5 列（商品名・商品コード・元JAN・店内コード・メーカー品番）の部分一致の条件を、1 つの関数に取り出す。商品の検索の結果は変えない。
- `src-tauri/src/db/inventory_repo.rs`: `list_history_movements` と `list_history_counts` の条件を、内部の型 `HistoryFilter`（商品コードと種別は任意、検索語の並び、日付の範囲）で受ける。行に商品コード・商品名・単位を足す。条件は付ける分だけ SQL に組む。
- `src-tauri/src/biz/inventory_service/list.rs`・`mod.rs`、`src-tauri/src/biz/mod.rs`: 並べて切る本体を 1 つの内部関数にし、`list_movements` と新しい `list_stock_history` が使う。
- `src-tauri/src/cmd/inventory_cmd.rs`、`src-tauri/src/lib.rs`（登録の 2 か所と command の一覧の comment）、`src-tauri/src/finite_enum_contract_tests.rs`、`src-tauri/tests/design_compliance_test.rs`（`SKIP_DOCS` に 81）、`src/lib/bindings.ts`（生成）。

### Frontend

- 新設 `src/components/patterns/WorkFrame.tsx` と test、`src/features/stock-history/`（`StockHistoryPage.tsx`・`types.ts`・hook・test）、`src/routes/inventory/history.tsx`。`src/routeTree.gen.ts` は生成。
- `src/lib/query-keys.ts` と test: `stockMovements.root()` の下に、全商品の履歴の key を足す。`selected` は key に入れない。
- `src/config/navigation.ts` と test: 「在庫の履歴」を `/inventory/history` へ向けて足し、「入出庫履歴」（id `ui-02b-05b`）は「ほかの作業」へ移す。項目の数と並びを見ている Sidebar の test も直す。
- `src/hooks/unsaved-changes-guard-sweep.test.ts`: 入力を持たない画面の表に `StockHistoryPage` を足す。

### 触らない

- `src/features/stock-movements`・`src/features/inventory-records` と、その test。`MovementQuery` と `StockHistoryItem` の形。
- `src/lib/app-router.ts`、`src/components/patterns/ListShell.tsx`、`RootLayout.tsx`、`src/lib/invalidation-contract.ts`。
- `docs/design-system/`、`docs/quality/review-checklist.md`、UI スキル。決まりのほうは D-196 のとおり別の PR で改める。

## Acceptance Criteria

- AC1 `/inventory/history` を search なしで開くと、今日を含む 30 日分の全商品の変動と計数が、ADR SPEC-STK-CNT-D1 の鍵の新しい順に出る。期間の終わりは切らず、先の日付で入れた記録も見える。
- AC2 どの行も「何があったか」の 8 つの分類のちょうど 1 つに入る。登録したときの数は「仕入れた」に出ず、棚卸しの明細を持つ計数は「数を直した」に出ない。レジの返品で在庫が増えた行は「売れた」に出ない（`test_list_stock_history_req303_groups_partition_all_rows`）。
- AC3 検索語は空白（全角を含む）で分け、全部の語を含む商品だけが残る。商品を 1 つに絞ると商品コードの完全一致になり、商品名が一部重なる別の商品は 1 行も出ない（`test_list_stock_history_req303_keyword_requires_every_word`・`test_list_stock_history_req303_product_code_is_exact`）。
- AC4 201 件以上あるとき、総数が見え、「次へ」で最後まで読める。記録が変わらなければ、全ページを足して行の抜けと重なりが無い。範囲の外のページでは空の一覧でなく「最初のページへ」を出す（`test_list_stock_history_req303_pages_cover_every_row_once`、画面は `StockHistoryPage.test.tsx`）。
- AC5 `StockHistoryPage.test.tsx` の実 router の test で確かめる。右の「〇〇 を開く」で元の記録へ行き、「前の画面へ戻る」で戻ると、絞り込み・ページ・右に出ていた行が同じで、その行が一覧の見える所にある。行を押さずに先頭の行から開いたときも同じになる。行を選んでも一覧は動かない。左のメニューから入ると始めからになる。
- AC6 取り消した記録の動きは一覧に出ない（`test_list_stock_history_req208_hides_voided_movements`）。「取り消した記録を見る」を押すと、入出庫履歴が状態「取消済み」（`status=canceled`）で開く。履歴から開いた記録を取り消して戻ると、その行は消え、右には別の記録を黙って出さず、一覧に無いことを言う。取り消しの結果を確かめられないまま戻ったときも、読み直した結果を出す。
- AC7 右の「今の在庫」（`StockWithRecheck`）は、要再確認の商品なら範囲と「要再確認」と直し方の案内を出す。商品の情報だけが読めないときは、前に読んだ在庫の数を出さず、一覧と右のほかの欄はそのまま使える。
- AC8 数えた行（`kind` が `count`）は「記録した数」を出し、増減は「—」にする。長さの商品はどの数も m で出す。
- AC9 読み込み中・0 件・失敗を見分けられる。失敗には「もう一度読む」があり、読み直しに失敗したときも、前に読んだ行を残さず失敗を出す。絞り込みで 0 件なら「絞り込みを解除」がある。件数と結果は `role="status"` で読まれる。
- AC10 旧い 2 つの画面は変わらない。`src/features/stock-movements` と `src/features/inventory-records` の test、`list_movements` の Rust の test は、1 行も直さずに通る。`src/lib/bindings.ts` の差分は追加だけになる。
- AC11 `cargo test`、`cargo clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`npm run lint`、`npm test`、`npm run build`、`cargo run --bin generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh` が通る。

## Design Readiness

### 1 本にまとめる理由

読取りだけを先の PR にはしない。読取りに足すのは、商品を決めない読み方、検索語、分類、行の商品名と単位の 4 つで、旧い商品別の画面だけで意味を持つものは残らない。単位だけは旧い画面でも使えそうに見えるが、商品の情報が読めないときに長さの行を整数で出すことは、10 の SPEC-UNIT-D3 と 66 の UI-06c-D5 が決めた動きで、直す対象ではない。先に出すと、使う画面の無い command と型が main に入る。

### 画面の仕様（81 に置く文）

在庫の履歴は、店の全商品について、在庫がいつ・なぜ・いくつ動いたかを新しい順に 1 行ずつ出す。上に画面の名、その下に絞り込み、左に一覧、右に選んだ 1 行、いちばん下に件数を置く。左と右は別々に動き、どちらを動かしても上と下の帯は動かない。窓の高さが足りないときだけ、帯も含めて画面全体が動く。

絞り込みは 3 つある。商品名か番号の検索欄、「何があったか」、期間（今日・7日・30日・月を選ぶ）で、開いたときは 30 日になる。その隣に「取り消した記録を見る」を置く。

1 行には、日、商品、何があったか、増減、記録したときの在庫を出す。同じ日が続くときは最初の行にだけ日を見せ、残りの行の日は読み上げにだけ渡す。今年でない日には年を付ける。

行を選ぶと、右に商品名と商品コード、日、何があったか、増減、記録したときの在庫、保存した日時を出す。その下に元の記録を開くボタン、今の在庫、「この商品だけを見る」を置く。元の記録が無い行には「元の記録はありません」と書く。まだ選んでいなければ、右は先頭の行になる。

「この商品だけを見る」を押すと、検索欄の代わりに「〇〇 だけを見ています」と「すべての商品に戻す」が出る。

商品を 1 つに絞ったときと、検索語があるときは、期間で「すべて」も選べる。たまにしか動かない商品は、30 日や 1 か月では何も出ないことがあるからだ。検索語も商品も無いのに URL が `period=all` のときは、30 日として読む。

条件は URL に置き、操作ごとに次のように変える。

| 操作 | 変えるもの | 外すもの | 一覧の位置 |
|---|---|---|---|
| 検索語・何があったか・期間を変える | その条件 | `page`・`selected` | 先頭 |
| ページを変える | `page` | `selected` | 先頭 |
| 行を選ぶ | `selected` | なし | 動かさない |
| この商品だけを見る | `product`、`selected`（右に出ている行） | `q`・`kind`・`page` | 選んだ行が見える所 |
| すべての商品に戻す | なし | `product`・`page`・`selected`。`period=all` ならそれも | 先頭 |
| 絞り込みを解除 | なし | 全部 | 先頭 |

| 分類（wire の値） | 画面の言葉 | 入る行 |
|---|---|---|
| `sold` | 売れた | `sale_auto` のうち在庫が増えていない行と、`sale_manual` |
| `received` | 仕入れた | `receiving` のうち、登録したときの数でない行 |
| `returned` | 返品・交換 | `return` と、`sale_auto` のうち在庫が増えた行 |
| `disposed` | 廃棄・破損 | `disposal` |
| `transferred` | 詰め替え・切り分け | `transfer` |
| `adjusted` | 数を直した | 棚卸しの明細を持たない計数 |
| `stocktaken` | 棚卸し | 棚卸しの明細を持つ計数と、`stocktake` の変動 |
| `registered` | 登録したときの数 | 元の記録が無い `receiving`（`INITIAL_STOCK_SQL`） |

### 決めたこと（81 の UI-06d-D1〜D10）

- **D1 新しい command にする。** `list_stock_history(query: StockHistoryQuery)` を足し、`list_movements` は引数も応答も変えない。`StockHistoryQuery` は `product_code`・`keyword`・`date_from`・`date_to`・`group`（どれも無くてよい）と `page`・`per_page`。商品コードも検索語も無く、`date_from` も無い要求は `ValidationFailed` にし、全商品・全期間を黙って読まない。応答の行 `StockHistoryRow` は `group`・`product_code`・`product_name`・`stock_unit` と、今の `StockHistoryItem` を持つ。`MovementQuery` を広げる案は採らない。商品コードが任意になると、旧い画面の渡し忘れが全商品の結果に化ける。種別と分類の 2 つの絞り込みが 1 つの型に並ぶ点も紛らわしい。並べて切る処理は 1 つだけなので、2 つの画面の順は食い違わない。
- **D2 分類は BIZ が決め、行に付けて返す。** 画面は言葉に直すだけにする。DB の値から画面が決めると、絞り込みと表示で規則が 2 つになる。取込みの変動は売上から返品を引いた数なので、返品のほうが多いと在庫が増える。これを「売れた」に入れると、売れたのに増えたように見えるため、「返品・交換」に入れる。手動販売は数量 1 以上だけを受けるので、増える行は無い。「棚卸し」は、数えていない商品をまとめて 0 にした記録も入るので、「数えた」とは言わない。言葉は下絵に寄せるが、「ばらした」だけは「詰め替え・切り分け」にする。いくつかの商品を 1 つに詰めた記録（台帳 TD-686）も入るうえ、記録する画面と詳細がこの言葉を使っているからだ。
- **D3 「前の在庫」は出さない。** 下絵は「前 → 後」を出すが、記録からいつも求められるわけではない。数えた日より前の日付で後から入れた仕入れは在庫に足されないので（[在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）、`stock_after − quantity` は実際に無かった数になる。たとえば 10 と数えた後に、前の日付で仕入れ 5 を入れても在庫は 10 のままで、引き算では「前」が 5 になる。
- **D4 確かでない在庫。** 行の数は保存した時点の写しなので、見出しを「記録したときの在庫」にする。今の在庫は右の欄に別に出し、`StockWithRecheck` と `StockRecheckNotice` を通す。片方だけだと、古い数を今の数と読み違える。
- **D5 取り消した記録。** 一覧には出さない（65 §65.8.2、台帳 TD-848）。見る道は、今ある入出庫履歴の状態「取消済み」をそのまま使い、画面にそこへの入口を置く。日時・理由・中身は記録の詳細が既に出すので、新しい一覧は作らない。
- **D6 続きの読み方。** 1 ページ 200 件（BIZ の上限）で、今ある `Pagination` を一覧の下に置く。「続きを見る」を押すたびに下へ足していく形は採らない。ページは URL に載るので戻ったときに同じ所が出るが、足した分は載らない。
- **D7 行って戻る。** `selected` は `movement-42`・`count-7` のように、種類と ID の組にする。変動と計数は別々に番号を振るので、ID だけでは重なる。元の記録へは、今の条件に右に出ている行の `selected` を足した URL を `returnTo` で渡す（DSR-18）。行を押していなくても足す。位置は router に覚えさせず、選んだ行で戻す。`selected` を持って画面に入ったときと「この商品だけを見る」を押したときに 1 回だけ、その行が見えていなければ見える所へ動かす。行を選ぶ操作は `replace` と `resetScroll: false` で行い、履歴を増やさない。
- **D8 選んだ行が、読み終えた一覧に無いとき。** `selected` を持って画面に入ったときか、読み直しで行が消えたときに起きる。「この商品だけを見る」で、その行が 2 ページ目以降に入ったときも同じ扱いにする。右に「選んでいた記録は、この一覧にありません。」と「取り消した記録を見る」を出す。先頭の行に黙って替えると、取り消した記録と取り違える。
- **D9 `WorkFrame`。** 受け取るのは、画面の名、絞り込み、左、右、右の箱の読み上げの名、下の文の 6 つ。狭い窓や大きい表示では、右の幅を保ち、左の箱の中だけを横に動かす。左の箱に付ける印は `data-list-scroll-container` だけにする。`scrollPageToTop()` と、メニューから入り直したときの処理は、この印で箱を見つけて先頭へ戻す。この箱の位置は `app-router.ts` が復元の対象から外すため、選んだ行で戻す（D7）。上の表で「先頭」とした操作では `scrollPageToTop()` を呼ぶ。戻る道筋・下の主なボタン・右の無い形は、使う画面がまだ無いので作らない。
- **D10 いつも読み直す。** 履歴は画面に入るたびと条件を変えるたびに、右の今の在庫は画面に入るたびと右の商品が変わるたびに読み直す。アプリの既定は 60 秒のあいだ前の結果を使うので、この 2 つの読取りだけ `staleTime: 0` にする。取り消しの応答を失うと、読み直しの合図（D-052）が出ないまま戻ることがある。`refetchOnMount: "always"` は画面に入ったときにしか効かず、前に読んだ条件へ替えると古い行が出るので使わない（TanStack Query 5.99.2 で確かめた）。読み直している間、左の一覧は前の行を残し、下の帯の文を「読み直しています…」にする。右の今の在庫は、読み直しが済むまで前の数を出さない。取り消す前の数を、今の数と読み違えるからだ。画面を離れたら、読みかけの結果は捨てる。DB を読み終えた後に応答だけが遅れると、取り消した後に古い一覧と在庫が届くからだ。この 2 つの読取りの関数が `signal` を受け取ると、TanStack Query が離れたときに取りやめ、戻ったときに読み直す。履歴の読取りに失敗したら、左の行も右の中身も出さず、失敗と「もう一度読む」を出す。

### 外す決まりと理由（D-196）

D-196 により、下絵の方向から起こす画面では、今ある画面に合わせる決まりを packet ごとに外せる。この画面で外すのは次の 6 つで、ほかはそのまま守る。

- [00](../design-system/00-foundations.md) の「既存画面の視覚言語を継承する」: 新しい枠の 1 枚目なので、合わせる相手がまだ無い。
- [04](../design-system/04-backbone.md) 原則 6 と [DSR-22](../design-system/01-decision-rules.md) の `PageShell`・`ListShell`: 縦に積む形では、一覧と選んだ 1 行を同時に見られない。
- 04 原則 5 の見出しの説明文: 画面の名と一覧の見出しで足りる。
- 04 原則 10 と DSR-22 の現在行の左の線と badge: 選んだ行は薄い地と太い商品名、`aria-current="true"` で示す。色だけに頼らない DSR-08 は守る。
- [DSR-17](../design-system/01-decision-rules.md) の、表の箱を scroll させるのは商品一覧だけという限定: 左の箱が 2 つ目になる。
- DSR-22 の「低視力 L3」と 04 原則 11 のうち、Windows の表示倍率 125%・150% と、実際の使い手での確認: 画面の形が出そろう関門 20 でまとめて行う。

### 前提と限り

- 読む行は、商品を決めないときは期間の分、決めたときはその商品の分になる。DB に日付だけの index は無い。月か 30 日に区切るので足さないが、検索語で期間を「すべて」にすると、全部の行を見る。店の PC での速さは未実測。遅ければ index を別の PR で足す。
- 商品コードの条件を「無ければ全部」と 1 つの SQL に書くと、SQLite は index を使わず全部を読む（`EXPLAIN QUERY PLAN` が `SCAN m` を返す。条件を付ける分だけ組むと `SEARCH m USING INDEX`。Python の sqlite3 で同じ形の表に当てて確かめた）。だから、付ける分だけ組む。
- `returnTo` は 500 字までで、日本語は 1 字が 9 字になる。検索語 40 字で 457 字、45 字で 502 字だった（`kind=stocktaken`・`period=month`・`month=2026-12`・`page=12`・`selected=movement-123456` を付けて `defaultStringifySearch` で測った）。超えたときは詳細の既定の戻り先（入出庫履歴）に着く。40 字を超えて商品を探す使い方は見込まない。
- 2 ページ目以降から、前のページにも行を持つ記録を取り消して戻ると、その分だけ行が前のページへ寄る。「前へ」で読める。
- 検索語の `%` と `_` は、商品の検索と同じ当たり方をする。余分な商品が出ることはあるが、合う商品は落ちない。
- 入出庫履歴には、来た画面へ戻る仕組みが無い。「取り消した記録を見る」からは、左のメニューで戻る。
- 店の答えで決める問いは残っていない。取り消した記録の見せ方は、D5 で今の決定と今の道を保った。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-303・UI-06d-D1 | 81、44 §23.8〜§23.10 | `list.rs`、`inventory_cmd.rs`、`lib.rs` | T1・T5・T7・T11 | L3-1 |
| UI-06d-D2・D-061 | 81、44 §23.8 | `list.rs`、`finite_enum_contract_tests.rs` | T2・T17 | — |
| ADR SPEC-STK-CNT-D1（並びの鍵） | 44 §23.8 | `list.rs`（規則は変えない） | T1、既存 `test_list_movements_req303_req205_orders_counts_and_movements_by_ledger_key` | — |
| INV-1（取込みの数の符号） | [tracking](../db-design/tracking-system-tables.md) の `sale_auto` | `list.rs` | T2 | — |
| ADR D9（登録したときの数の印） | 44 §23.8 | `INITIAL_STOCK_SQL`（変えない） | T2 | — |
| UI-06d-D3・`stock_after` の意味 | 65 冒頭、81 | `StockHistoryPage.tsx` | T12 | L3-1 |
| UI-06d-D4・ADR SPEC-STK-CNT-D3 | 81、66 §66.5 | `StockHistoryPage.tsx`、`StockWithRecheck`（変えない） | T13 | — |
| UI-06d-D5・D-163・REQ-208 | 65 §65.4.1・§65.8.2 | `inventory_repo.rs`、`StockHistoryPage.tsx` | T6・T10 | L3-3 |
| UI-06d-D6 | 81、44 §23.8 | `list.rs`、`Pagination`（変えない） | T5・T14 | — |
| UI-06d-D7・REQ-207・TRACE-D2・TRACE-D11・DSR-15・DSR-18 | 65 §65.2、81 | `history.tsx`、`StockHistoryPage.tsx`、`resolve_movement_source`（変えない） | T8・T9、既存 `test_resolve_movement_source_req207_known_references` | L3-2 |
| UI-06d-D8 | 81 | `StockHistoryPage.tsx` | T10 | — |
| UI-06d-D10 | 81 | `StockHistoryPage.tsx`、hook | T10・T14 | — |
| UI-06d-D9・DSR-17・DSR-22 の低視力 | 59 §59.1、81 | `WorkFrame.tsx` | T9・T11・T16 | L3-1・L3-4。125%・150% と使い手の確認は関門 20 |
| TRACE-D12（検索欄）・REQ-103 | 65 §65.2、20 §2.3 | `SearchBar`（変えない）、`product_repo.rs` | T3・T4、既存 `search_products` の test | — |
| SPEC-UNIT-D3・D11 | 10 | `StockHistoryRow` の `stock_unit`、`StockHistoryPage.tsx` | T12 | — |
| D-052（書いた後の読み直し） | `invalidation-contract.ts`（変えない） | `query-keys.ts` | 既存 `keeps stockMovements product/list keys under root` に新しい key を足す | — |
| UI-12（メニュー） | 52 §52.3・§52.4 | `navigation.ts` | T15 | L3-1・L3-3 |
| UI-USW-D3（未保存の守りの一覧） | UI_TECH_STACK | `unsaved-changes-guard-sweep.test.ts` | 既存の同じ file の画面の表の照合 | 入力が無いので守りは付けない |
| UI-06c・REQ-206（旧い 2 画面） | 66、65 §65.8.1 | 触らない | 既存の test を直さずに通す | 見た目は非対象 |

隣の契約で Scope の外と確かめたもの: `list_inventory_records`（記録ごとに代表の商品 1 つしか返さず、増減を持たないので使わない）、記録の取消の command と窓、CSV の出力（TRACE-D8）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 REQ-303 | 商品をまたぐと順が崩れる | Rust | `test_list_stock_history_req303_orders_all_products_by_ledger_key` | 商品ごとに並べてからつなぐ |
| T2 UI-06d-D2 | 分類の漏れと取り違え | Rust | `test_list_stock_history_req303_groups_partition_all_rows` | 登録したときの数を仕入れに入れる、在庫が増えた `sale_auto` を売れたに入れる、2 つの分類を入れ替える |
| T3 AC3 | 似た名前の商品が混ざる | Rust | `test_list_stock_history_req303_product_code_is_exact` | 商品コードを部分一致で当てる |
| T4 AC3 | 2 語で探せない、商品の検索が変わる | Rust | `test_list_stock_history_req303_keyword_requires_every_word` | 語をまとめて 1 つの条件にする、全角の空白で分けない |
| T5 UI-06d-D6 | ページの間で抜ける・重なる | Rust | `test_list_stock_history_req303_pages_cover_every_row_once` | 切る位置を 1 ずらす、件数に計数を入れない |
| T6 D-163 | 取り消した記録が出る | Rust | `test_list_stock_history_req208_hides_voided_movements` | `is_voided` の条件を外す |
| T7 入力の検査 | 不正な日付とページ、全商品・全期間を受ける | Rust | `test_list_stock_history_req303_rejects_invalid_date_page_and_unbounded_query` | 検査を `list_movements` の側にだけ残す、空白だけの検索語を語と数える |
| T8 DSR-15 | 壊れた URL で画面が落ちる | Vitest | `stock-history search: 不正な値は既定に戻り、数字だけの検索語と商品コードは文字のまま往復する` | schema の `catch` を外す、検索語も商品も無い `period=all` をそのまま通す |
| T9 UI-06d-D7 | 戻ると行を見失う、選ぶと一覧が飛ぶ | Vitest（実 router） | `StockHistoryPage: 元の記録から戻ると絞り込み・ページ・選んだ行が残り、行が見える所に出る` | 左の箱に `data-scroll-restoration-id="products-list"` を付ける、見える所へ動かす処理を消す |
| T10 UI-06d-D5・D8・D10 | 取り消した後に古い行や別の記録を見せる | Vitest（実 router） | `StockHistoryPage: 記録を取り消して戻ると読み直し、選んでいた記録が無いことを言う` | 履歴と今の在庫のどちらか片方だけ、`staleTime: 0` を外すか `refetchOnMount: "always"` に替える、どちらか片方だけ `signal` を受け取らない、`returnTo` に右の行を入れない、`selected` を ID だけにする、先頭の行に替える |
| T11 AC1 | 前の応答が入る、先の日付が消える、外すはずの条件が残る | Vitest | `StockHistoryPage: 条件を query に写し、操作ごとに URL の表のとおり変える` | key から条件を落とす、期間の終わりを今日で切る、絞りを変えても `selected` を残す、`selected` を履歴の key に入れる |
| T12 AC8・UI-06d-D4 | cm の数がそのまま出る、無い増減を出す、今の在庫を記録したときの在庫に見せる | Vitest | `StockHistoryPage: 記録したときの在庫と今の在庫を分け、長さは m、数えた行は記録した数と「—」で出す` | 単位を渡さない、計数の増減を計算する、`stock_after` の代わりに今の在庫を出す |
| T13 AC7 | 確かでない在庫を言い切る、商品の失敗で全部が消える | Vitest | `StockHistoryPage: 要再確認は範囲で出し、商品の情報が読めなくても一覧は残る` | `stock_quantity` をそのまま出す、商品の読み直しに失敗しても前の在庫を出す |
| T14 AC4・AC9 | 失敗を 0 件と見せる、範囲の外で行き止まり | Vitest | `StockHistoryPage: 読み込み中・0 件と解除・失敗と読み直し・範囲の外のページを見分ける` | error を空の配列にする、前に読んだ行があるとき失敗を隠す |
| T15 UI-12 | 旧い履歴の入口が消える | Vitest | `navigation keeps both 在庫の履歴 and 入出庫履歴` | `ui-02b-05b` を外すか行き先を替える |
| T16 UI-06d-D9 | 件数が読まれない、見出しが 2 つになる | Vitest | `WorkFrame: h1 は 1 つ、下の文は status、左の箱は先頭へ戻す印だけを持つ` | `role` か印を外す |
| T17 D-061 | wire の値がずれる | Rust | `finite_enum_contract_tests.rs` に `StockHistoryGroup` を足す | 値を 1 つ改名する |

red を見る注入は T2・T3・T5・T6（Rust）と T9・T10・T14（画面）で行う。筋書きと材料は次のとおり。

- T2: 変動の 7 つの種別、在庫が増えた `sale_auto`、登録したときの数、棚卸しの明細を持つ計数と持たない計数を 1 件ずつ入れる。種類と ID ごとに期待する分類を書き、全部を読んだ結果と、分類で絞った結果の両方を照らす。
- T9: A は、一覧の先頭からは見えない行にする。「A を選ぶ → 下げて B を選ぶ → 上げて A を選び直す」で一覧が動かないこと。「A を選ぶ → 選び直さずに A が見えなくなるまで下げる → 元の記録 → 戻る」で A が見えること。
- T10: 同じ番号の変動と計数を、同じ商品に入れる。`useRecordCancel` は実物を使う。筋書きは 3 つで、どれも読み直しが済んだ後を見る。
  - 行を押さずに先頭の変動から元の記録を開いて取り消し、戻る。
  - 取り消す入庫に商品 A と商品 B を入れる。A も B も、入庫より前の日付で数えてあり、取り消すと両方の今の在庫が変わる。別の絞り込みで一度読んでから、絞り込みを戻す。B の行を選んで今の在庫を読み、それから A の変動の行を選んで元の記録を開く。取り消しは済んだが、応答と詳細の読み直しの両方を失う。窓を閉じて戻ると、A と B の変動の行が消えている。A の計数、B の計数の順に選ぶと、どちらも取り消した後の在庫が出る。別の絞り込みへ替えても、消えた行は出ない。
  - 履歴と今の在庫を読み直し、応答だけを止めたまま元の記録を開いて取り消し、戻ってから止めた応答を届ける。消えた行も、取り消す前の在庫も出ない。履歴だけを止めた場合と、今の在庫だけを止めて A の計数を選んでから届けた場合も見る。
- T10・T14: アプリと同じ `createAppQueryClient()` を使う。素の `QueryClient` は既定で毎回読み直すので、`staleTime: 0` を外しても通ってしまう。T14 は、一度読めた後の読み直しの失敗も入れる。
- T11: 操作の表の各行で、URL と一覧の位置を確かめる。「行を選ぶ」では、履歴の command を呼ぶ回数が増えないことも見る。
- T12: 業務日と保存した順が逆で、行の `stock_after` と今の在庫が違う商品を入れる。

## L3

実機の画面の大きさは 1366×768・表示倍率 100%。使うのは合成のデータだけで、仕入れ・廃棄・詰め替え・棚卸し・取り消した記録と、一覧が 1 画面に収まらない数の行を入れておく。

- L3-1 左のメニューの「在庫の履歴」を押す。一覧と右の欄が同時に見え、横に動かさなくても「記録したときの在庫」まで読める。何があったかと、増えたか減ったかが、色を見なくても分かる。次に、窓の端をつかんでいちばん小さくし、左のメニューの表示サイズを「特大」にする。それでも、右の「〇〇 を開く」まで動かして押せる。終わったら、窓と表示サイズを元に戻す。
- L3-2 「何があったか」で「仕入れた」を選び、一覧を下へ動かして 1 行を押す。右の「入庫記録 #… を開く」を押し、開いた画面で「前の画面へ戻る」を押す。「仕入れた」のまま、さっきの行が選ばれて見えている。
- L3-3 「取り消した記録を見る」を押す。「入出庫履歴」が開き、状態が「取消済み」で、取り消した記録が並ぶ。左のメニューの「ほかの作業」にも「入出庫履歴」がある。
- L3-4 Windows の「設定 → アクセシビリティ → コントラスト テーマ」でテーマを 1 つ選ぶ。在庫の履歴で選んだ行がほかの行と見分けられ、Tab キーで動かすと、いまいる所に枠が出る。見終わったらテーマを「なし」に戻す。
