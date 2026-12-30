## 20. BIZ-06: 棚卸しロジック

### 計数の置き場と在庫の求め直しの契約（D-118・D-203）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D3・D5・D6）の BIZ-06 の側。以下の §20.2〜§20.10 も同じ契約による。

#### 計数の保存（SPEC-STK-CNT-D5）

`save_stock_count(conn, SaveStockCountRequest, today) -> Result<StockCountSaveResult, BizError>`。

- 入力: `product_code`、`count_value`（0 以上の整数。長さの商品は cm。上限は [共通規則](10-common-rules.md) の在庫の上限 `999999999`）、`business_date`（画面が数を受けた日。YYYY-MM-DD）、`today`（CMD が渡す PC の今日。BIZ は時計を読まない）。
- 計数はいつも「今、棚にある数」。`business_date` が `today` と違えば、何も書かずに `ValidationFailed`（「日付が変わりました。棚を見て、もう一度数を打ってください」）。前の日の数を入れる道は無い（TD-1765）。
- 1 商品 1 TX で `stock_counts` へ INSERT し（`seen_movement_id` = 同じ TX で読んだ `MAX(inventory_movements.id)`、無ければ 0）、[31](31-biz-inventory-service.md) の `recompute_stock` で写しを書く。棚卸しが進行中でなくても保存できる。
- 結果: 保存した計数の id と、求め直しの後の在庫。これより後の記録はまだ無いので、範囲は出ない。
- 計数は消さず、取り消した日時のほかは書き換えない。誤った数は、打ち直せば後の数だけが効く。打つ商品を間違えた数は取り消す（下の「計数の取り消し」）。再送の照会・冪等の key は持たない（同じ数がもう 1 行入っても、すぐの送り直しなら在庫は変わらない）。

#### 計数の取り消し（SPEC-STK-CNT-D7）

`cancel_stock_count(conn, count_id) -> Result<(), BizError>`。保存した数を 1 件取り消し、在庫を「その数を入れなかった」値にする。1 つの TX で次をする。

1. 終えた棚卸しの明細がその計数で評価していれば（`is_count_valued`。差し替えられた棚卸しの明細も含む）、`ValidationFailed`（「終えた棚卸しの数なので、取り消せません。今の数を打ってください」）。同じ棚卸しで打ち直す前の数と、終えた後に入れた数は取り消せる。
2. `mark_stock_count_canceled` で `canceled_at` を書く。もう取り消してあれば、何も変えずに成功する（送り直し）。無い番号は `NotFound`。
3. `recompute_stock` で写しを求め直す。残った計数のうちいちばん新しいものが土台になり、間の入出庫は残る。戻った数が決まらなければ、数え直しの範囲も書く。
4. 操作ログを書いて COMMIT。

取り消した計数は、求め直しにも、棚卸しの「数えた」にも、履歴にも入れない（[21](21-io-inventory-repo.md)）。この棚卸しで数えた数を全部取り消した商品は「まだ」に戻る。取り消しの理由と、取り消したことを戻す操作は持たない。戻すときは、数を打ち直す。

`preview_stock_count_cancel(conn, count_id) -> Result<CancelStock, BizError>` は、取り消す前のダイアログ（[52](52-ui-write.md) の UI-WRITE-D12）に出す、その商品の今と後の在庫を返す（型は [31](31-biz-inventory-service.md) §12.6c）。上の手順 1〜4 を同じ関数で流し、COMMIT せずに TX を戻すので、何も書かれない。違うのは 1 つで、もう取り消してある数は `ValidationFailed`（「この記録は取り消し済みです」）。商品が決まらず、見せる物が無いためだ。

#### 開始・やめる・戻す

- `start_stocktake` は、始めた時の印（その時点の `stock_counts` の最大 id `start_count_id`。無ければ 0）だけを持つ header を作る。商品ごとの行は作らないので、棚卸し中に登録した商品も、そのまま対象に入る。
- **「数えた」**は、その商品の、取り消していないいちばん新しい計数の id が `start_count_id` より大きいこと。時計で比べないので、PC の時計を直しても変わらない。それ以外の商品が「まだ」。戻した棚卸しでは、前に評価した商品は全部「数えた」とみなす。
- `cancel_stocktake` は、進行中の header だけを消す。計数と在庫は残る。次に始めると、全部の商品が「まだ」から始まる。
- `reopen_stocktake` は、いちばん新しく終えた棚卸しを戻す（TD-1758）。終えた行は変えず、`replaces_id` でそれを指す新しい header を始める。前の額と明細は残り、やめれば前の記録がそのまま有効に戻る。前のものは、差し替えた棚卸しを終えたときに、記録の一覧で `replaced` になる。
- どれも進行中は 1 つだけの決まりに従う（進行中があれば `StocktakeInProgress`）。商品が 1 つも無ければ `ValidationFailed`。

#### 完了（SPEC-STK-CNT-D6）

> 会計の売上を足した後の計数との前後と、読んでいない会計がある間の完了の条件は、[D-194](../adr/2026-12-18-square-register.md) の D6・D7（L6）で足す。評価式と確定後の金額は変えない。

終える前に見せる一覧（`preview_completion`）と、終えるときの評価（`complete_stocktake`）は、同じ関数 `evaluate` で求める。

`complete_stocktake(conn, CompleteStocktakeRequest { stocktake_id, today, base_date, initial_stock_choices, shown })` は、TX の中で基準日を検査し（形と暦〈`validate_business_date`〉、`today` より後、棚卸しの開始日の前年の 12/31 より前は `ValidationFailed`。開始日から求めるので年 2 回目の棚卸しも通る。D-167・owner TD-935。戻した棚卸しは、前と同じ日でなければ `ValidationFailed`）、次を検査し、1 つでも当たれば何も書かずに `StocktakeGuard`（[40](40-cmd-product.md) の code `completion_blocked`、商品ごとの target と `block_reason`）を返す。

| block_reason | 条件 |
|---|---|
| `recheck` | 評価に使う数で求めた基準日の時点の在庫に、範囲がある（決まらない記録がある）。商品の今の印では決めない |
| `uncounted` | 「まだ」の商品。戻した棚卸しでは、後から登録した商品を、計数が無いまま入れようとしたとき。どちらも、その時点で廃番かつ在庫（写し）が 0 の商品は対象外 |
| `initial_stock_after_base_date` | 評価する商品が、登録日（その初期在庫の movement の業務日）が基準日より後の初期在庫を持ち（計数の有無に依らない）、`initial_stock_choices` にその商品の選択が無い（D-167・owner TD-934）。戻した棚卸しでは、選び直さなければ前の答えを使う。当たらない商品の選択は使わず書かない |

- message: 「棚卸しを完了できません。数え直し・未計数のある商品があります」。UI は `block_reason` ごとに一覧を出す。
- 「まだ」の商品を片付ける操作: 「数を入れる」は通常の計数の保存。「0 にする」は `zero_uncounted_items(conn, stocktake_id, product_codes, today)` で、選んだ商品のうち「まだ」のものだけに、値 0 の計数を 1 TX で保存する。頭で進行中の棚卸しかを見る（無い ID は `NotFound`、終えた棚卸しは `StocktakeNotInProgress`。商品の一覧が空でも同じ）。数えた商品が混ざっていても断らず、その商品の計数と在庫は変えない。同じ商品が 2 回あっても、足す計数は 1 つ。戻り値は今回 0 にした商品の結果だけなので、応答を失って同じ要求を送り直しても、数えた数は消えない。戻した棚卸しには「まだ」の商品が無いので、何も変えない。無い商品は `NotFound`。帳簿の数とみなす操作（force_fill）は持たない。
- 基準日の時点の在庫（D-167。定義の正本は ADR SPEC-STK-CNT-D6）: 評価に使う計数 C（値 V、日付 T）について、V に「C に入っていない記録のうち日付が基準日以前のもの」を足し、「C に入っている記録のうち日付が基準日より後で T 以前のもの」を引く（入っている・入っていないは ADR D3 の判定〈`stock_ledger::judge`〉。日付は入出庫の業務日）。初期在庫は足しも引きもしないが、「基準日の後に届いた」（`initial_stock_choices` の false）を選んだ登録日が基準日より後の初期在庫は基準日より後の記録として扱う（計数のある品は V から引き、計数の無い品は足さない）。計数の無い商品は初期在庫と日付が基準日以前の記録の和。取消済みの記録は入力に無い。届く前に入れた入庫（C に入っていて日付が T より後）は動かさない。決まらない記録は、入っている・入っていないとして当てた最小と最大を範囲にする（値は入っていないとした値。`derive_stock` の写しと同じ扱い）。今の在庫と同じ関数 `stock_ledger::derive_ledger` に基準日を渡して求め、完了と完了の後の差の両方が呼ぶ。
- 翌年の分（D-178。定義の正本は ADR SPEC-STK-CNT-D6 の「翌年の分」）: `next_year_breakdown(conn, base_date)` の 1 つの関数が、翌年の候補（取り消していない入庫の明細のうち、届いた日が入庫の問屋の年内の境〈`year_end_cutoff` を基準日の年の月日として読んだ日〉より後で、基準日以前）の全部、商品ごとの N(p)（候補のうち答えが「翌年」の数量の和。checked）、問屋の決まらない入庫（取り消していない `wholesaler_id` NULL の入庫で、届いた日が「基準日より前の境」のいちばん早い日の翌日から基準日まで。基準日より前の境が無ければ空）、境のある問屋の有無を求める。答えは、明細の `asked_cutoff` が問屋の今の境と同じときだけ使い、違えば「答えの無いもの」（`next_year` が None）にする。候補に出るかどうかは、答えでは変わらない（D-204）。日付は `YYYY-MM-DD` の文字列の比べ。`evaluate` と完了の後の差が呼び、同じ規則をほかに書かない。評価数量は `max(基準日の時点の在庫 − N(p), 0)`（差は checked）。答えの無い候補が 1 つでもあれば `evaluate` は合計を None にし、完了は下の `confirmation_changed` で断る。
- 完了の確認との一致: 上の表の拒否が無いとき、同じ TX の `evaluate` の結果を、要求が運ぶ見せた一覧（`shown`。`preview_completion` の応答そのもの）と比べる。棚卸しの ID・基準日・合計・翌年の候補・0 で止まる品・問屋の決まらない入庫・境のある問屋の有無・変わった商品の一覧のどれか 1 つでも違えば、何も書かずに `StocktakeGuard`（[40](40-cmd-product.md) の code `confirmation_changed`、`targets` は空。message「確かめた内容が変わりました。一覧を読み直してから終えてください」）。候補は答えも運ぶので、見せた後に答えか境が替わっても同じ。見せた一覧の合計が None のときも終えない（D-204）。だから、見せた後に廃棄や原価を直して額が変われば、一覧に出ない商品の直しでも、古い確認では終えられない。円に丸めた合計が変わらない直しは、終える額が見せた額と同じなので断らない。0 で止める品・問屋の決まらない入庫・境のある問屋が無いことは完了を止めない。
- 通れば、評価する商品ごとに `stocktake_items` を 1 行書く: 評価に使った計数（`count_id`。棚卸しを始める前の計数のこともある。評価に使う計数が無い商品だけ NULL）、差異（下の「読取り」）、評価数量（ADR SPEC-STK-CNT-D6 の「評価額」）、原価、N(p)（0 で止める前の数。候補の無い品は 0）、初期在庫の選択（当たらない商品は NULL）。[§20.5a](#205a-評価額の計算価格の基準数量と店の丸め) の関数（SPEC-STK-VAL-D1〜D6）で `total_cost` を求め、header に `base_date` と合計を書いて completed にする（全部 1 つの TX）。書いた明細は後で書き換えない。完了は在庫を動かさず、movement を作らない。数量と積和は checked 演算。

**戻した棚卸しの評価（TD-1758・1766・1768）。** 土台は前の明細で、違う商品だけを選ぶ。

| | 始めた棚卸し | 戻した棚卸し |
|---|---|---|
| 評価する商品 | 全部の商品 | 前に評価した商品と、「入れる」を選んだ、後から登録した商品 |
| 数と原価 | いちばん新しい計数と、商品の今の原価 | 前の明細の計数と原価。「今の値」を選んだものだけ、今の計数か原価 |
| 基準日 | 選ぶ | 前と同じ日だけ |

`evaluate` は、前の明細と今の値を比べ、違う商品だけを `changes` に入れる。数と原価は別々に選べる。

| 出る商品 | 初めの選び | 選べるもの |
|---|---|---|
| 今の計数で求めると、基準日の時点の在庫が変わる（範囲が出る・消えるものを含む） | 前のまま。戻した後に数えた商品だけ、今の数 | 前の数か、今の数 |
| 商品の原価が、前の明細と違う | 前のまま | 前の原価か、今の原価 |
| 前の明細に無い（終えた後に登録した） | 入れない。戻した後に数えた商品だけ、入れる | 入れるか、入れないか。入れれば今の原価 |

- どちらの計数でも基準日の時点の在庫が同じ商品は、数え直していても、数の違いとしては出さない。戻した後に数え直していれば、明細の計数と差異は、数え直したものにする（評価数量と原価は変わらない）。
- 行は、前と今の計数・評価する数・原価・評価額と、今の選びでの評価額を持つ。範囲がある側は、額の代わりに範囲を持つ。
- 価格の履歴から拾わず、値を比べる。どの道で原価が変わっても出て、変えて元に戻した商品は出ない。
- 選びは要求の `shown.changes` が運ぶ。`preview_completion` では引数 `choices` で受け、載っていない商品は初めの選びになる。

**完了の後の差。** 完了した評価額と明細は、後から入った記録で変えない（非遡及）。差は示す（ADR SPEC-STK-CNT-D6、owner の決定 TD-296）。`get_stocktake_record` が、明細ごとに、評価に使った計数（`count_id`）を土台にして、今の入出庫から基準日の時点の在庫を求め直す（初期在庫は明細の選択を当てる）。完了の後に保存した計数は使わない（次の観測で、基準日の時点の数を置き換えない）。求めた数と範囲の両端のそれぞれから、`next_year_breakdown` で求め直した N(p) を引いて 0 で止め、`valuation_quantity` と比べる。答えの無い候補がある明細は、範囲の下の端からその数量も引き、「範囲がある明細」として扱う（D-204）。円の差は、2 つの数を明細の原価でそれぞれ §20.5a の関数で評価し、丸めた後の総額を引いた値。範囲がある明細は、確定の差と分けて「要再確認」とし、範囲の両端の差を示し、確定の差の合計に入れない。返す `stock_at_base_date`・`_low`・`_high` は、翌年の分を引いて 0 で止めた後の数。完了の後に答えか問屋の境を替えると、今の答えと境で差が出る（[65](65-inventory-record-traceability.md)）。読取りで求め、保存しない。

#### 読取り

- 差異（`difference`）は、数えた数 −（初めに棚卸しを始める前の計数に、数えた時までに入っている入出庫を足した帳簿）。この棚卸しで打ち直す前の数とは比べない。戻した棚卸しでは、差し替えをたどった初めの棚卸しを始める前の計数と比べる。この棚卸しで数えていない商品は NULL。`stock_ledger::difference` で求め、完了のときに明細へ書く。表示用で、在庫を動かさない。
- 在庫の履歴の「数を直した　5個（＋4個）」の差は、`stock_ledger::count_change(conn, product_code, count_id) -> Result<Option<i64>, BizError>`。上の差異と同じ帳簿の式だが、比べるのは、取り消していない、1 つ前の計数。棚卸しで 2 度数えた商品では、上の差異と違う数になる。この数に入っているか決まらない記録（数えた後に打った、同じ日の記録）が在るか、直前の帳簿が範囲なら、`None`。前者は `difference` が黙って外すので、この関数が見る。`difference` の意味は替えない。
- 進行中の一覧 `read_stocktake_board(conn, stocktake_id) -> Vec<StocktakeBoardItem>`: 全部の商品を、商品名の順で返す（並べ替えと絞り込みは画面。商品の名前・在庫・価格は商品の一覧が持つので返さない）。無い棚卸しは `NotFound`、終えた棚卸しは `StocktakeNotInProgress`。画面は、数を保存するか取り消した後に読み直す。
  - 数は、選びを変えずに終えるときに評価に使う計数。始めた棚卸しでは、いちばん新しい計数。戻した棚卸しでは、戻した後に数えた商品だけがいちばん新しい計数で、ほかは前の明細の計数。差も上の式で同じ計数から求める。初めの棚卸しを始める前の計数なら「まだ数えていない」ので、数・日・差を返さない。
  - `uncounted`・`recheck` は、「完了」の表の同じ名の条件。範囲の有無は基準日で変わらないので、基準日を受けない。選び直した後に終えられるかは `preview_completion` が答える。
  - 前回の数は、前回の棚卸し（§20.6b）の評価数量。前回の明細に無い商品は None。
  - 戻した棚卸しで、終えた後に登録した商品は、数えるまで数も印も無い行になる（数えなければ、この棚卸しに入らない）。
- 要再確認の一覧 `list_recheck_products(conn) -> Vec<CountRecoveryTarget>`（`stock_recheck=1` の商品）。棚卸しが無いときも読める。解き方は、棚を見て数を打ち直すだけ。

関数のシグネチャ（`pub`。CMD-10 が呼び、`today` は CMD が渡す PC の今日。[42](42-cmd-sales-stocktake.md)）:

```rust
pub fn save_stock_count(conn: &mut DbConnection, req: &SaveStockCountRequest, today: &str) -> Result<StockCountSaveResult, BizError>
pub fn zero_uncounted_items(conn: &mut DbConnection, stocktake_id: i64, product_codes: &[String], today: &str) -> Result<Vec<StockCountSaveResult>, BizError>
pub fn list_recheck_products(conn: &DbConnection) -> Result<Vec<CountRecoveryTarget>, BizError>
pub fn cancel_stock_count(conn: &mut DbConnection, count_id: i64) -> Result<(), BizError>
pub fn preview_stock_count_cancel(conn: &mut DbConnection, count_id: i64) -> Result<CancelStock, BizError>
pub fn read_stocktake_board(conn: &DbConnection, stocktake_id: i64) -> Result<Vec<StocktakeBoardItem>, BizError>
```

#### 操作ログ

開始・戻す・やめる・完了は、COMMIT の後（TX の外）に 1 行ずつ書き、書けなければ警告だけにする。計数の取り消しは、取り消しと同じ TX で書き、書けなければ取り消しも戻す。計数の保存と「0 にする」は操作ログを書かない（今の数の入力と同じ。計数は `stock_counts` に残る）。仕入れの明細の答えの付け替え（§20.4a の `set_receiving_item_year`）も書かない。

| operation_type | summary | detail_json の key |
|---|---|---|
| `stocktake_start` | 「棚卸しを開始しました」 | `stocktake_id` |
| `stocktake_reopen` | 「終えた棚卸しを戻しました」 | `stocktake_id`・`replaces_id` |
| `stocktake_cancel` | 「棚卸しをやめました」 | `stocktake_id`・`replaces_id`（戻した棚卸しでなければ null） |
| `stocktake_complete` | 「棚卸しを確定しました（差異: {difference_count}件、仕入原価総額: ¥{total_cost}）」 | `stocktake_id`・`total_cost`・`total_items`・`difference_count` |
| `stock_count_cancel` | 「数を取り消しました」 | `count_id`・`product_code`・`count_value`・`business_date` |

- `total_items` は書いた明細の数、`difference_count` はそのうち差異が null でなく 0 でない数。

### 20.1 モジュール構成

```
src-tauri/src/
  biz/
    mod.rs                   -- pub mod stocktake_service を追加
    product_service.rs       -- 既存（BIZ-01）
    inventory_service/       -- 既存（BIZ-02、ディレクトリモジュール）
    stocktake_service.rs     -- 棚卸しの業務ロジック（本セクション）
    stock_ledger.rs          -- 記録からの求め直し（BIZ-02、31。計数の保存・0 にする・読取りが呼ぶ）
```

単一ファイル。分けるときは `design_compliance_test.rs` の 35 の行に module を足す。

---

### 20.2 型定義

wire に出る型の field は [42](42-cmd-sales-stocktake.md) の D-118 の節が正。ここでは BIZ の型の役割だけを書く。

- `SaveStockCountRequest`・`StockCountSaveResult`: 計数の保存（本書冒頭の「計数の保存」）
- `CompleteStocktakeRequest`: stocktake_id、today（CMD が渡す PC の今日）、base_date（基準日。D-167）、initial_stock_choices: HashMap\<String, bool\>（商品のキー → true = 評価に入れる、false = 外す。TD-934）、shown: CompletionPreview（見せた一覧そのもの）
- `CompletionPreview`・`StocktakeChange`・`StocktakeBasis`・`StocktakeChangeChoice`・`NextYearCandidate`・`NextYearClampedItem`・`NextYearUnassignedReceiving`・`NextYearUnassignedItem`: §20.4a
- `StocktakeBoardItem`: 進行中の一覧の 1 行（本書冒頭の「読取り」）
- `StocktakeResult`: total_cost: i64（§20.5a）、total_items: usize（明細の数）、integrity_result: Option\<IntegrityResult\>（D-2: 完了後の整合性チェック結果。失敗時は None）。在庫を動かさないので補正の一覧は持たない
- `StocktakeRecordDetail`・`StocktakeRecordDetailItem`・`AfterCompletionDiff`・`AfterCompletionDiffItem`: §20.6a

---

### 20.3 start_stocktake・reopen_stocktake・cancel_stocktake

**関数要求**: 棚卸しを始める・いちばん新しく終えた棚卸しを戻す・進行中の棚卸しをやめる。意味は本書冒頭の「開始・やめる・戻す」

**シグネチャ**:
```
fn start_stocktake(conn: &mut DbConnection) -> Result<Stocktake, BizError>
fn reopen_stocktake(conn: &mut DbConnection, stocktake_id: i64) -> Result<Stocktake, BizError>
fn cancel_stocktake(conn: &mut DbConnection, stocktake_id: i64) -> Result<(), BizError>
```

**処理ステップ**（始める・戻す。1 TX）:

1. `find_active_stocktake` が Some → `StocktakeInProgress`（「進行中の棚卸しがあります（{開始日} に開始）。終えるか、やめてから操作してください」）
2. 商品が 1 つも無い → `ValidationFailed`（「棚卸し対象の商品がありません」）
3. 戻すとき、要求の棚卸しが、いちばん新しく終えたものでない → `ValidationFailed`（「戻せるのは、いちばん新しく終えた棚卸しだけです」）
4. `max_stock_count_id` を読み、`insert_stocktake(now, start_count_id, replaces_id)` で header を書いて COMMIT
5. TX の外で操作ログを書き、始めた header を返す

`cancel_stocktake` は、進行中かを確かめ（無い → `NotFound`、終えた → `StocktakeNotInProgress`）、`delete_active_stocktake` で header を消し、操作ログを書く。評価の明細はまだ無いので、ほかに消すものは無い。

**設計判断 — 棚卸しカウント対象の母集団（issue #91 owner 回答 2026-08-22）**:
- 棚卸しの対象は商品マスタに登録済みの全商品である（`is_discontinued` を問わない）。実店舗の除外基準は年数ではなく原価根拠の有無で、伝票保管義務範囲外で廃棄済み・取引先データなし・バーコードなし・販売に適さない見た目という原価根拠を欠く現物は、単品コードを付与しない = 商品マスタへ登録しないことで自然に母集団から外れる。規模は例年 1〜2 点、多い年で 4〜5 点。
- システム側で除外品を表現する専用フラグや状態は追加しない（owner 方針）。現物が再流通する場合は新規商品として改めて登録する。

**設計判断 — 始めた時に商品の行を作らない（D-203）**: 商品ごとの行を先に作ると、棚卸し中の商品の登録が行を足し、計数の保存がどの行の数かを確かめ、行の写しを合わせることになる。始めた時の計数の id が 1 つあれば、「数えた」も「まだ」も計数から求まる。

---

### 20.4 save_stock_count・cancel_stock_count・zero_uncounted_items・list_recheck_products・read_stocktake_board

契約は本書冒頭の「計数の保存」「計数の取り消し」「完了」（「まだ」の商品を片付ける操作）「読取り」、シグネチャは同じ節の code block。棚卸しは商品のキーだけを受ける。番号から商品を引くのは商品の読取り（[30](30-biz-product-service.md) §4.3）。

**処理ステップ**（`save_stock_count`）:

1. `business_date` が今日か → 値の範囲（0 以上 `999999999`）。外れれば `ValidationFailed`（何も書かない）
2. TX 開始。商品が無ければ `NotFound`。カーソル（`max_movement_id`）を読み、`insert_stock_count` → `recompute_stock`（[31](31-biz-inventory-service.md)）
3. COMMIT。操作ログは書かない（頻度が高い）

---

### 20.4a preview_completion・set_receiving_item_year（終える前の一覧）

**関数要求**: 終える前に見せる一覧を返す: 今の選びで終えたときの合計、翌年の候補と答え・0 で止まる品・問屋の決まらない入庫・境のある問屋の有無（D-178）、戻した棚卸しで変わった商品。読取りだけで何も書かない。完了を止める理由（本書冒頭の「完了」の表）か、答えの無い候補があっても返す（そのとき合計は None）。候補の答えは `set_receiving_item_year` で替える

**シグネチャ**:
```
fn preview_completion(
    conn: &DbConnection,
    stocktake_id: i64,
    base_date: &str,
    initial_stock_choices: &HashMap<String, bool>,
    choices: &[StocktakeChangeChoice],
    today: &str,
) -> Result<CompletionPreview, BizError>
fn set_receiving_item_year(
    conn: &DbConnection,
    receiving_item_id: i64,
    answer: &YearAnswer, // 31 §12.3。cutoff は一覧の year_end_cutoff
) -> Result<(), BizError>
```

**型**（wire に出る。BIZ-06 所有）:
- `CompletionPreview`: stocktake_id、base_date、total_cost: Option\<i64\>、candidates: Vec\<NextYearCandidate\>（答えに依らず候補の全部。届いた日・明細 id の順）、clamped: Vec\<NextYearClampedItem\>（0 で止まる品。商品名の順）、unassigned: Vec\<NextYearUnassignedReceiving\>（届いた日・入庫 id の順）、cutoff_exists: bool、changes: Vec\<StocktakeChange\>（商品名の順。始めた棚卸しでは空）
- `StocktakeChange`: product_code、product_name、stock_unit、previous: Option\<StocktakeBasis\>（None = 終えた後に登録した）、current: StocktakeBasis、use_current_count（後から登録した商品では「入れる」）、use_current_cost、yen: Option\<i64\>（今の選びでの評価額。入れないか範囲があれば None）
- `StocktakeBasis`: count_id・count_value・count_business_date（計数が無ければ None）、quantity（翌年の分を引いた評価する数）、quantity_low・quantity_high（範囲が無ければ None）、cost_price_centi、yen（範囲があれば None）
- `StocktakeChangeChoice`（要求）: product_code、use_current_count、use_current_cost
- `NextYearCandidate`: receiving_item_id、receiving_record_id、wholesaler_name、year_end_cutoff（問屋の今の境。`MM-DD`）、next_year: Option\<bool\>（今の境への答え。無ければ None）、receiving_date、product_code、product_name、quantity（保存値。個・cm）、stock_unit
- `NextYearClampedItem`: product_code、product_name、stock_unit、stock_at_base_date（その `initial_stock_choices` での基準日の時点の在庫）、next_year_quantity（N(p)）
- `NextYearUnassignedReceiving`: receiving_record_id、receiving_date、items: Vec\<NextYearUnassignedItem\>（明細ごとの product_code・product_name・quantity〈保存値〉・stock_unit。1 枚に個数の品と長さの品が混ざっても明細ごとに単位を持つ）

**処理ステップ**:

1. 棚卸しの存在と状態（None → `NotFound`、完了済み → `StocktakeNotInProgress`）。`base_date` を完了と同じ `validate_base_date` で検査する（外れれば `ValidationFailed`）
2. `evaluate` を呼び、一覧だけを返す

`set_receiving_item_year` は、明細の `next_year` と `asked_cutoff` を 1 つの UPDATE で書く。明細が無い・仕入れが取り消してある・`cutoff` が問屋の今の境と違うときは、何も書かずに `ValidationFailed`「仕入れが取り消されたか、問屋の締めの日が変わりました。一覧を開き直してください」。棚卸しが進行中かどうかは見ない（終えた後に替えると、記録の詳細に差が出る）。

選びや答えを変えると合計・0 で止まる品・変わった商品の額が変わるので、UI は窓を開くたびと、選びか答えを変えるたびに呼び直し、同じ計算を持たない（73 UI-10-D4）。

---

### 20.5 complete_stocktake

**関数要求**: 棚卸しを完了する。基準日を検査し、完了を拒む理由（本書冒頭の「完了」の表）を全部調べてから拒み、通れば、見せた一覧が今と同じかを確かめてから（違えば `confirmation_changed` で拒む）、明細・総額・基準日を固定する。在庫を動かさず、movement を作らない

**シグネチャ**:
```
fn complete_stocktake(
    conn: &mut DbConnection,
    req: &CompleteStocktakeRequest,
) -> Result<StocktakeResult, BizError>
```

**処理ステップ**:

1. TX 開始。棚卸しの存在確認と状態チェック（None → `NotFound`、完了済み → `StocktakeNotInProgress`）。基準日の検査（本書冒頭の「完了」。外れれば `ValidationFailed`）
2. `evaluate` で、評価する商品ごとの明細・拒む理由・見せる一覧を求める。拒む理由が 1 つでもあれば何も書かずに `BizError::StocktakeGuard`（code `completion_blocked`、target ごとの `block_reason`）
3. 一覧を `shown` と比べる。違うか、答えの無い候補があって合計が出なければ、何も書かずに `BizError::StocktakeGuard`（code `confirmation_changed`）
4. `insert_stocktake_item` で明細を書く
5. `stocktake_repo::complete_stocktake` で header に合計・基準日・完了の時刻を書いて COMMIT
6. TX 外で操作ログ（本書冒頭の「操作ログ」）と整合性チェック（D-2 統合。失敗しても完了を戻さず integrity_result = None）
7. StocktakeResult { total_cost, total_items, integrity_result } を返す

合計は `evaluate` の中で、§20.5a の関数の後に `check_safe_integer` を通す（外れれば `ValidationFailed`「合計金額が大きすぎます」）。

**設計判断 — operation_log TX外**: 第4段階の先決事項 D-6 のとおり、操作ログは業務の COMMIT の後に書き、書けなくても業務を戻さない。

**設計判断 — valuation_cost_price_centi のタイミング**: 始めた棚卸しは、完了の時点の products.cost_price_centi を使う（棚卸しは数か月に及び、その間に原価が変わる。税理士報告の仕入原価総額は完了の時点の原価）。戻した棚卸しは、選ばなければ前の明細の原価を使う（本書冒頭の「完了」）。

**設計判断 — total_cost のオーバーフロー対策**: 中間（原価〈1/100 円〉 × 数量）と 1/100 円の合計は i128 で checked に計算し、最後の円額だけを i64 へ検査付きで変換し、wire の number で正確に運べるよう安全な整数の範囲を検査する（§20.5a SPEC-STK-VAL-D2、共通規則「入力の上限と安全な整数の範囲」の (c)）。

---

### 20.5a 評価額の計算（価格の基準数量と店の丸め）

契約 ID: SPEC-STK-VAL-D1〜D6（2026-09-25。Backlog「棚卸しの評価額が価格の基準数量を持たない」「評価額の丸めを店の規則に合わせる」起源）。終える前の一覧（§20.4a）・完了（§20.5）と、記録の詳細の行のロス原価・完了の後の差（§20.6a）は、同じ関数で評価額を求める。関数は `stocktake_service` の非公開関数とする。

**シグネチャ**:
```
fn price_basis_quantity(unit: ProductStockUnit) -> i64
fn valuation_line_centi(cost_price_centi: i64, quantity: i64, basis: i64, product_code: &str) -> Result<i128, BizError>
fn valuation_total_yen(lines: &[i128]) -> Result<i64, BizError>
```

**処理ステップ**:

1. 各明細で、確定時評価原価（valuation_cost_price_centi）・評価数量・商品の在庫単位の基準数量から、商品別の金額（1/100 円、i128）を `valuation_line_centi` で求める
2. `valuation_total_yen` が商品別の金額を i128 の checked_add で合計する
3. 同じ関数が合計を円未満で四捨五入し、円額を i64 へ検査付きで変換して total_cost（円）とする

- **SPEC-STK-VAL-D1 価格の基準数量**: 商品の selling_price（円）/ cost_price_centi（1/100 円）は、在庫数量で「価格の基準数量」ぶんに対する価格である。基準数量は在庫単位で決まる: 個数の単位 = 1（1 個あたり）、`m` = 100（1 m あたり。在庫は cm の整数）。商品ごとの列は持たない。`price_basis_quantity` は `ProductStockUnit` の全 variant を網羅する match とし、wildcard arm を置かない（単位を足すと compile error になり、基準数量を決めずに単位を足せない）。
  - 理由: 店は長さ商品の残り・仕入れ伝票・値札をすべて m で扱い、値札は 1 m あたりである。レジでも数量 1 = 1 m で打てる（未運用）。出典は [project-memory](../project-memory.md) の Store Premises Facts（2026-09-14 / 2026-09-15）。在庫は cm の整数で持つ（[31](31-biz-inventory-service.md) の整数契約）。基準数量が単位で決まるため、利用者が商品ごとに基準数量を入力して誤る入口を作らない。
  - 不採用: 商品ごとの基準数量の列（migration・DTO・商品フォーム・商品 CSV の追加が要り、長さ商品ごとに 100 を入れる操作を利用者に任せる。今ある単位では単位と基準数量が一対一）。原価を 1 cm あたりの小数で持つ（伝票・値札の m 単価と食い違い、原価の列に小数の型が要る）。
  - 見直す条件: 単位の拡張で、単位だけでは基準数量が決まらない商品（箱で仕入れて 1 個ずつ売る商品の原価を箱あたりで記録する等）が店の回答で確かめられたとき。
- **SPEC-STK-VAL-D2 金額の表現**: 中間（原価〈1/100 円〉 × 数量、商、余り）・商品別の金額（1/100 円）・その合計は i128 で計算し、最後の円額だけを i64 へ検査付きで変換する。積と合計の加算は checked とする。原価が円の整数だった間（原価の lane の前）は円の原価を × 100 してから掛けた。`biz::unit_amount` の test の helper はこの形で 35 の円の golden を確かめる（共通規則 SPEC-UNIT-D6）。浮動小数（f32 / f64）を使わない。理由: 2 進の浮動小数は 0.005 の境界を正確に表せず、四捨五入を誤る（例: 1.005 は 1.00499… として保持され、小数第 2 位への四捨五入が 1.00 になる）。10 進小数の crate は追加しない（整数の分子と分母で正確に計算できる）。
- **SPEC-STK-VAL-D3 商品別の金額**: `valuation_line_centi`（実装は `biz::unit_amount::cost_line_centi`）は `cost_price_centi × quantity ÷ basis`（原価は 1/100 円）を 1/100 円未満で四捨五入した値を返す。四捨五入は割り算の正確な値に対して行う（商 q・余り r で `2r >= basis` なら q + 1）。これは店の「商品別の金額を小数第 3 位で四捨五入して小数第 2 位まで持つ」と同じ値になる。quantity は評価数量（`valuation_quantity`。式は ADR SPEC-STK-CNT-D6 の「評価額」）。原価が 1/100 円なので、長さの商品（基準数量 100）では割り切れないことがあり、この四捨五入（SPEC-UNIT-D6 の行の金額の規則と同じ）が実際に効く（例: `8333 × 130 ÷ 100 = 10832.9` → `10833`）。個数の商品（基準数量 1）は割り切れる。
- **SPEC-STK-VAL-D4 総額**: `valuation_total_yen` は商品別の金額の合計（1/100 円）を円未満で四捨五入した円の整数を返す。`stocktakes.total_cost`（INTEGER、円）・StocktakeResult.total_cost（i64）・操作ログの「仕入原価総額: ¥{total_cost}」の型と表示は変えない。
- **SPEC-STK-VAL-D5 入力の検査**: cost_price_centi か quantity が負なら、`valuation_line_centi` が評価額を求めず `BizError::ValidationFailed("評価額を計算できません。原価か数量が負の値です（{商品名}）")` を返す（検査と文言は関数の中の 1 か所。呼出し側は商品名を渡すだけ）。中間の積か合計の加算が i128 を越える場合、または四捨五入した円額が i64 を越える場合は、既存の `BizError::ValidationFailed("仕入原価総額の計算でオーバーフローが発生しました")` を返す（i64 への変換の失敗もこの文言に固定する。既存の overflow test〈原価 `i64::MAX / 2 + 1`〈1/100 円として読む〉・数量 200〉は変換で初めて error になる）。どちらも確定の TX を ROLLBACK し、header・明細・在庫を変えない。呼出し元は `price_basis_quantity` の値（1 以上）を basis に渡す。
- **SPEC-STK-VAL-D6 非遡及**: 確定済みの total_cost と valuation_cost_price_centi は再計算しない（[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md) SPEC-STK-CNT-D6 と同じ）。

**行のロス原価**: 棚卸し記録詳細の行のロス原価は BIZ が `valuation_line_centi` と同じ関数（|差異| × 評価原価 ÷ 基準数量、1/100 円未満を四捨五入）で求めた 1/100 円の十進の文字列で返し、画面は掛けずに `formatCentiYen` で出す（[65](65-inventory-record-traceability.md)、SPEC-UNIT-D6）。入庫の原価小計・原価合計、廃棄のロス原価は [共通規則](10-common-rules.md) SPEC-UNIT-D6・D7 が基準数量で割る。確定後に商品の在庫単位を変えると、記録詳細の数量表示とロス原価は現在の単位で計算される。

**単位の拡張（D-113）**: 単位は 10 個で、基準数量は単位から決まる（個数の 9 種 = 1、`m` = 100。[共通規則](10-common-rules.md) SPEC-UNIT-D1・D4）。本節の `price_basis_quantity`・`valuation_line_centi`・`valuation_total_yen` の計算は、`biz::unit_amount` の `price_basis_quantity`・`cost_line_centi`・`cost_total_yen` が同じ値で持つ（SPEC-UNIT-D6。原価の引数は 1/100 円で、呼ぶ側は確定時評価原価 `valuation_cost_price_centi` を `i128::from` でそのまま渡す。原価の lane、D-128。`決定（owner、D-113 J2）`）。商品別の金額は `原価(1/100 円) × 数量 ÷ 基準数量` を 1/100 円未満で四捨五入する。棚卸し記録詳細のロス原価は同じ関数を BIZ が使う（§20.6a）。棚卸しの実数の入力は、m の商品では m で受けて cm に直す（SPEC-UNIT-D3。73）。完了は `biz::unit_amount` の関数と商品の `stock_unit` で評価額を求める（D-118 の b1。補正の movement と note は作らない）。

---

### 20.6a get_stocktake_record

**関数要求**: 棚卸し記録詳細を wire DTO として返す。読取りだけで何も書かない（[65](65-inventory-record-traceability.md) slice 4c の棚卸し詳細画面）

**シグネチャ**:
```
fn get_stocktake_record(
    conn: &DbConnection,
    stocktake_id: i64,
) -> Result<StocktakeRecordDetail, BizError>
```

**StocktakeStatus enum**（新設、BIZ-06 所有。D-061 有限 IPC 値の generated union）:
- InProgress（`in_progress`）/ Completed（`completed`）の 2 値。DB CHECK（[tracking-system-tables.md](../db-design/tracking-system-tables.md) 16-17）により 2 値保証

**StocktakeRecordDetail構造体**（wire DTO。BIZ-06 が所有する）:
- id: i64, started_at: String, completed_at: Option\<String\>, status: StocktakeStatus, total_cost: Option\<i64\>（棚卸し時原価総額。in_progress は None）, base_date: Option\<String\>（基準日。in_progress は None）
- replaces: Option\<LastStocktakeSummary\>（差し替える前の棚卸しの ID・終えた日時・額）, replaced_by: Option\<i64\>（差し替えて終えた棚卸し）
- item_count: i64（明細の数。進行中は 0）
- items: Vec\<StocktakeRecordDetailItem\>（完了のときに書いた値をそのまま返す: 評価に使った計数の値・日付、差異、評価数量、評価原価、初期在庫の選択〈当たらない明細は None〉、翌年の分。行のロス原価は、差異が負のときの 1/100 円の十進の文字列で、§20.5a の関数で求める。進行中は空）
- after_completion: Option\<AfterCompletionDiff\>（完了していなければ None。本書冒頭の「完了の後の差」: 確定の差と要再確認の差を分け、確定の差の合計を円の十進の文字列で）

**処理ステップ**:
1. `find_stocktake_by_id` で header を読む。無ければ「棚卸し記録が見つかりません」を含む `NotFound`
2. header.status の raw TEXT を StocktakeStatus へ変換する（DB CHECK により 2 値保証のため、想定外値は BizError::DatabaseError で fail-fast）
3. `list_stocktake_items` の明細と、差し替えの前後（`replaces_id` の棚卸しと `find_completed_replacement`）を読む
4. 完了した棚卸しは、完了の後の差を求め、確定の差と要再確認の差に分けて返す

**エラーハンドリング**:
- 棚卸し不存在 → BizError::NotFound（「棚卸し記録が見つかりません」）
- DB 読み取り失敗 / 想定外 status 値 → BizError::DatabaseError

---

### 20.6b get_active_stocktake・get_last_completed_stocktake

**関数要求**: 進行中の棚卸しと、前回の棚卸し（UI-10-D5）を返す。読取りだけ

**シグネチャ**:
```
fn get_active_stocktake(conn: &DbConnection) -> Result<Option<stocktake_repo::Stocktake>, BizError>
fn get_last_completed_stocktake(conn: &DbConnection) -> Result<Option<stocktake_repo::LastStocktakeSummary>, BizError>
```

前回の棚卸しは、進行中ならその棚卸しより前に終えたもの。戻した棚卸しなら、差し替えをたどった初めの棚卸しより前に終えたもの（`first_of_chain`）。

---

### 20.7 非目的

このモジュールが**やらないこと**を明示する。責務境界の誤解を防ぐため。

| やらないこと | 理由 | 責務を持つモジュール |
|------------|------|-----------------|
| 整合性チェック（写しと記録の突合） | 完了の TX の後に BIZ-07 の `run_integrity_check` を呼ぶだけ（§20.5） | BIZ-07 |
| 棚卸し画面の表示・フィルタ・ページング | UI層の責務 | UI-10 |
| 終えた棚卸しの物理DELETE | completedのまま保持する。直すときは戻して差し替える | — |
| 操作ログのカウント入力ごとの記録 | 頻度が高すぎて有用なログが埋もれる | — |

---

### 20.8 対応不変条件

| 不変条件 | 本モジュールでの対応 |
|---------|-----------------|
| INV-2: stock_after算出責任 | 本モジュールは movement を作らない（計数は `stock_counts`、完了は在庫を動かさない）。写しは `recompute_stock` だけが書く（31） |
| INV-3: 負在庫ポリシー | 計数の値は 0 以上（Z1）。写しは記録から求め直し、負の在庫を受ける。評価数量は 0 で止める（式は ADR SPEC-STK-CNT-D6 の「評価額」。D-167・D-178） |
| INV-8: products物理DELETE禁止 | 本モジュールは products を書かない（写しは BIZ-02 の求め直し）。DELETE 操作なし |
| INV-1a: 入力値は常に正数 | 計数の値は 0 以上を `save_stock_count`・`zero_uncounted_items` の書く前に検査する（0 は有効） |

---

### 20.9 stocktake_repo への依存

使う IO 関数のシグネチャと型は [20](20-io-product-repo.md) §2.9・§2.11（stocktake_repo）、[21](21-io-inventory-repo.md)（計数の保存と読取り）が正。本書に写さない。

---

### 20.10 BizError 追加バリアント

BIZ-06 で新たに使用する BizError バリアント:

```
enum BizError {
    ValidationFailed(String),     // 既存
    NotFound(String),             // 既存 — 棚卸し/商品の不存在
    DuplicateProductCode(String), // 既存（本モジュールでは不使用）
    DatabaseError(DbError),       // 既存
    ImportError(String),          // 既存（本モジュールでは不使用）
    IdempotencyConflict(String),  // 既存（本モジュールでは不使用）
    StocktakeInProgress(String),  // ← 新規追加: 進行中の棚卸しが既に存在
    StocktakeNotInProgress(String), // ← 新規追加: 棚卸しが既に完了済み
    StocktakeGuard { message: String, recovery: StocktakeRecovery }, // 完了の拒否（completion_blocked・confirmation_changed）
}
```

**StocktakeInProgress**: start_stocktake・reopen_stocktake で進行中チェック失敗時。CMD層では CmdError { kind: "stocktake_in_progress" } に変換

**StocktakeNotInProgress**: preview_completion・complete_stocktake・zero_uncounted_items・cancel_stocktake で完了済み棚卸しへの操作時。CMD層では CmdError { kind: "stocktake_not_in_progress" } に変換

**StocktakeGuard**: complete_stocktake の完了の拒否。CMD層では CmdError { kind: "stocktake_guard", stocktake_recovery: Some(...) } に変換（[40](40-cmd-product.md)）
