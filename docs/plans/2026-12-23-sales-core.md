# 会計の芯: レジの会計を保存し、日と月の額を読むたびに求める

## Workflow State

- Risk: R3
- Plan Commit: 6c3804edc11a3db10c3766ba28879d01672d9a57
- Amendments: b1fddb6b567cd79391c54bc19932c7910a864bac

## Risk

Risk: R3

DB の起点に表を足し、後の段が全部頼る保存・計算の決まりを入れる。画面・command・通信は無く、前からある表・在庫・画面は変えない。足すのは空の表だけで、記録を移す移行も、行を書き換える処理も無いので、R4 には当たらない。

## Goal

会計の取込みは、[Square の ADR](../adr/2026-12-18-square-register.md) の L4a から始める（owner の決定、TD-1733、2026-12-23）。この PR が入れるのは、その先頭の 1 本だ。まだどこからも呼ばない。

Goal Invariant:

### 最小完了条件

合成の会計を渡すと、受け取った額・返した額・商品別と部門別の内訳・動いた品と数・まだ決まらない行が、ADR の例のとおりに出る。同じ会計を何度読み直しても、どの順で届いても、34 の「受け入れる穴」を除いて、結果は変わらない。版も更新日時も同じで中身が違う 2 つは、後から読んだほうになる。

### 失敗定義

- 読み直し、届く順、読取りの途中の失敗のどれかで、額か品の数が二重になる、または欠ける。
- 品が決まらない会計を、黙ってどれかに決める、または額ごと落とす。
- 売れた日が仮の会計（SPEC-REG-D6 の 5）が、そうと分からないまま日計と在庫の側へ入る。
- 店が直した内容や、売れたときの部門が、読み直しで消える。
- 今の在庫・棚卸し・画面の結果が変わる。

### 非目的

- Square との通信と、応答を訳すこと（L4b）。店が答える画面と command（L5）。在庫と棚卸しへつなぐこと（L6）。日次・月次の画面と日報の紙（L7）。復元での引継ぎ（L8）。
- 返品と返金の日が違うときの出し方（SPEC-SQ-D4・D9、X16・X54）と、後から届いた会計を実際の日と記録した日のどちらに入れるか、日をまたいだ会計のお金を受け取った日に入れてよいかを決めること。どれも店主に確かめる項目として [ADR の「店で答えが変わること」](../adr/2026-12-18-square-register.md#店で答えが変わること)に残す。
- レジを選ぶ設定、レジ共通の trait、レジや接続先を見分ける欄。

## Scope

設計の正本は、この packet と同じ commit で入れた。[Design Phase Rules](../DEV_WORKFLOW.md#design-phase-rules) が、表と業務の決まりの設計を計画の前に求めるからだ。

| 正本 | 決めていること |
|---|---|
| [レジの会計の表](../db-design/register-tables.md) | 6 つの表の列・制約・索引、設定に置くもの、作り直せない値 |
| [34](../function-design/34-biz-sales-service.md) | 型、SPEC-REG-D1〜D7、関数と処理の順、やらないこと |
| [DB_DESIGN](../DB_DESIGN.md) | 表の一覧、レジから受けた日時を UTC で持つこと |

実装で触る file（`src-tauri/src/` からの path）。試しの code は branch `keep/sales-core-slim-code` の `b866dfec` にある:

| file | 変更 | 試しの code |
|---|---|---|
| `io/register_document.rs`（新規）、`io/mod.rs` | adapter が渡す型。`pub mod` で登録する | そのまま。登録の行だけ今の `mod.rs` に足す |
| `db/register_sales_repo.rs`（新規）、`db/mod.rs` | 6 つの表の読み書き。`pub(crate) mod` で登録する | そのまま。登録の行だけ足す |
| `db/schema_v_base.rs` | 起点の SQL に、6 つの空の表と索引を足し、起点の番号を上げる | `db/schema_v25.rs` の SQL の中身だけを移す。file と、直前の版からの移行の試験は使わない |
| `db/migration.rs` | 起点の hash・表の一覧・索引の一覧・商品を指す表の一覧と、断る版の試験。6 つの表の制約の試験を足す | 制約の試験の値の一覧だけを移す |
| `db/test_support.rs` | `seed_every_table` に 6 つの表の合成の行を足す。全部の表に行があることを確かめる関数なので、足さないと落ちる。足すと、移行と復元の試験が 6 つの表も比べる | 無い |
| `lib.rs`・`mnt/restore.rs` の試験 | 断る版に、実装の直前の main の版を足す | 無い |
| `biz/register_sales/`（新規。`mod.rs`・`outcome.rs`・`book.rs`・`stock.rs` と試験）、`biz/mod.rs` | 34 の関数 | そのまま。節の番号を引く comment と、日が仮になる理由の古い説明 2 つ（`book.rs` の `is_tentative`、`tests/rules.rs` の「支払いが届けば決まる」）を直す |
| `biz/system_service.rs` | 設定の更新から `register_last_read` を断る | 旧レジの key との配列をやめ、1 つの比較にする。商品のキーの計画が先なら、その key と並べる |
| `src-tauri/tests/design_compliance_test.rs` | 設計書と code の対応の一覧に、34 を登録する 1 行。登録の無い設計書があると、この試験が落ちる | 無い |
| `docs/function-design/22-mnt-migration.md`、`docs/decision-log.md` の D-201 | 起点の番号（22 は §3.1）と、D-201 の開けない版の範囲 | 無い |
| 上の正本、`docs/FUNCTION_DESIGN.md`、`docs/function-design/38-biz-system-service.md`、`docs/function-design/90-traceability.md` | 「設計済み・未実装」を外す、対応表の再生成 | 無い |

- **起点の番号**: 店に配る版を決めるまでは、移行を足さずに起点を直す（[22 §3.3](../function-design/22-mnt-migration.md) の MNT-03-D21、D-201）。番号は、実装の直前の main の最大の版より大きく、一度でも使った番号とも重ねない。使った番号は 31 まで（今の main、`e5bbd723`）なので、32 以上になる。前の番号で作った DB と控えは、今ある仕組みが断る。
- **使われない code**: 製品のどこからも呼ばないので、そのままでは `dead_code` の警告が `-D warnings` で止まる。`biz/mod.rs` の `register_sales` の行にだけ `#[cfg_attr(not(test), expect(dead_code))]` を付ける。`allow` にしないのは、L4b・L5・L6 で全部が使われた時に、消し忘れを compile が知らせるからだ。`db` と `io` の側には付けない（`register_sales` から使われるので警告が出ない）。試験だけが使う関数を製品の code に置かない。
- **使い回すもの**: 数量の変換は `biz::product_service::parse_hundredths`、単位の種類は `biz::unit_amount::stock_unit_kind`、上限は `constants::MAX_LINE_QUANTITY`、商品は `db::product_repo::find_by_product_code`、設定は `db::system_repo` の `get_setting`・`upsert_setting`。依存は足さない。
- 上の表の file のほかは触らない。ADR が L4a・5 の担当とする `10-common-rules.md` の不変条件は、L5 で足す。前からある表の定義、`inventory_movements`、`products` の値、`stock_ledger.rs`、`lib.rs` の command の登録、`src/` も変えない。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。期待は実装の後のものだ。

- AC1　`cargo slot test --lib register_sales` で、Test Plan の試験が全部 `ok`。合成の会計 13 件は、額・商品別・支払別・割引・動いた品と数・決まらない行・売れた日の幅が、手で計算した期待と一致する。オフラインの 4 件は、幅がどれも記録した日の 3 日前からで、額は 3 件が端末の日、時計が進んでいた 1 件が記録した日に入り、4 件とも日が仮の会計に数えられる。
- AC2　`cargo slot test --lib register_sales` の中で、X10・X14・X15・X16・X17・X19〜X22・X31・X40・X42〜X45・X49〜X55・X58 を、それぞれ名前に番号を持つ試験で通す。結果は ADR の「決まりから出る結果」と一致する。先払いと在庫外を見分ける所は L5 が作るので、X44・X45 は、店が「在庫は動かない」と答えた後の結果で比べる。X31 は、幅が 12/29〜1/1 になり、日の答えでその日だけになるところまで見る。
- AC3　`cargo slot test --lib register_sales` の中で、13 件と AC2 の会計の記録を、決まった種の乱数で並べ替えた 20 通りの順で、1 回の読取りに 1 件ずつ届け、同じものを 2 回届けても、額・在庫・決まらない行の 3 つの結果が同じ。検索に遅れて出る記録があるので、回をまたぐ順はこのとおり変わりうる。外すのは、版も更新日時も同じで中身が違う X19 だけだ。店の答えは、その行が届いた後のいろいろな所で当てる。1 件届くか答えるたびに、4 つの写しが、全部を求め直した結果と同じ。支払いと返金の行は、求め直しが触らないので、原記録から別に作って比べる。`no` は、着く順の比べからだけ外す。
- AC4　`cargo slot test --lib migration`・`cargo slot test --lib base_version` が `ok`。新しい DB に 6 つの表と索引が空でできる。前からある表・列・索引・初期データの期待値は変わらない（表と索引の一覧が、足した分だけ増える）。実装の直前の main の最大の版の DB と控えは、起動でも復元でも断られ、表・行・版・操作ログが変わらない。試験には、その版を数で書く。起点の番号から計算すると、番号の上げ忘れに気づけないからだ。表の制約が、自動採番でない主キーの NULL、整数でない額・数量・増減、支払方法が NULL で名前だけある行、日が仮でない会計の端末の日、正本に無い値を断る。
- AC5　前からの動きが変わらない。`cargo slot test` が全部 `ok`。既存の試験の差分は、`db/migration.rs`・`db/test_support.rs`・`lib.rs`・`mnt/restore.rs`・`src-tauri/tests/design_compliance_test.rs` の、Scope に書いた所と、`biz/system_service.rs` に足す試験だけ（`git diff --stat origin/main -- src-tauri` と、その file の差分で確かめる）。控えを戻した後も、6 つの表の行が控えと同じ（`cargo slot test --lib restore`）。`rg -n "register_sales::|register_sales_repo::" src-tauri/src --glob '!**/biz/register_sales/**'` の当たりが、`biz/system_service.rs` の key の 1 行だけ。
- AC6　`cargo slot fmt --check` と `cargo slot clippy --all-targets --all-features -- -D warnings` が exit 0。`src/lib/bindings.ts` に差分が無い。
- AC7　`rg -in "square|smaregi" src-tauri/src/biz/register_sales src-tauri/src/db/register_sales_repo.rs src-tauri/src/io/register_document.rs` の当たりが 0。
- AC8　`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan` が ERROR 0。`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

- **足りるか**: 表・型・決まり・関数は、上の 3 つの正本にある。実装する人が選ぶのは、SQL の書き方と file の中の分け方だけだ。
- **根拠**: この正本のとおりの Rust の実装と Test Plan の試験は、今の main（`e5bbd723`）を取り込んだ手元の copy で通った（2026-12-25、`cargo slot test --offline` で 1,122 本が `ok`、落ちたのは 0）。使う関数と型（`parse_hundredths`・`stock_unit_kind`・`MAX_LINE_QUANTITY`・`find_by_product_code`・`get_setting`・`upsert_setting`、試験の `new_product`・`dump`）は、同じ名と引数のまま使える。6 つの表の制約は、断るはずの 55 行を全部断った（同じ流しの `test_check_constraints_req401_register_sales`）。
- **仮の決まり**: 集計する日（SPEC-REG-D6）は、店主の答えの前に作る。求めた日を保存しないので、答えが違っても `book` とその試験だけを直せば済む。まだ誰も呼ばないので、店の数字には出ない。
- **前提が崩れるとき**: 返金と支払いを作った日時が後から動かないことは、据え置きの端末の試し（P4）で確かめる。端末がオフラインで返品か交換を受け、支払いの行が付かないと分かれば（P2）、会計の本文にオフラインの印を足す。完了した会計の行の和の正の部分（負なら 0 円）と、成立した支払いの和が合わない例が見つかれば（P4）、34 の SPEC-REG-D4 の「受け入れる穴」を見直す。同じ試し（P2・P4）で、品や元の行を見分けられないと分かれば、ADR の見直しになり、この芯の一部も作り直しになる。先に始める費用として受ける（TD-1733）。
- **並行する変更**: 起点を直すほかの計画とは、起点の番号・hash・表と索引の一覧・`seed_every_table` が重なる。後から入る側が main を取り込み、番号を取り直して hash を替える。
- **商品のキーの計画との順**（`docs/plans/2026-12-23-product-key.md`、branch `docs/product-key-plan`）: どちらが先でも成り立つ。会計の芯はキーを文字列として持ち、番号としては読まない。error の文にもキーを出さない。向こうは `products` の列を変えず、`find_by_product_code` を消す物に挙げていない。重なるのは、上の起点の所と、`upsert_setting` が断る key、ADR の D2・L8 の文だ。先に要る条件は無いので、先に用意が整ったほうを入れる。両方そろえば商品のキーを先にする。向こうは変える所が広い R4 で、会計の芯のほうが、main を取り込み直す手間が小さいからだ。

### 後の段との繋ぎ目

L4a では、どれも変えない。L6 が使う所を、今の main（`e5bbd723`）で確かめた。

| 所 | 今の形 | 会計の芯が渡す物 |
|---|---|---|
| `stock_ledger` の `judge` | 計数より前か後かを、記録の ID（`seen_movement_id`）、仕入れの答え（`in_count_id`）、日付の順に決める。決まらなければ、在庫を幅で持つ | `SaleEffect` の `no` と、日の幅 `DaySpan`。記録の ID とは別の番号で、日も 1 つに決まらないことがあるので、そのまま `LedgerMovementRow` にはできない |
| `stocktake_service` の `insert_count`（D-203） | 数を保存する transaction の中で、記録の ID の最大を境として残す。保存した数は後から取り消せ、取り消すと、残った中で一番新しい計数に戻る | `no` の境は、数え始める前に取り、計数ごとに残す。戻った計数とは、その計数の境で比べる。入口は 2 つあり、今の `SaveStockCountRequest` にも、「0 にする」の `zero_uncounted_items` の引数にも、それを運ぶ欄は無い |
| `stocktake_service` の `evaluate`（D-203） | 終えられない理由を商品ごとに集め、終える前の一覧と完了の両方に使う。進行中の一覧（`read_stocktake_board`）は `evaluate` を通らず、要再確認を自分で求める | `open_lines` のまだ決まらない行と、日が仮の会計。`evaluate` に足しただけでは、進行中の一覧に出ない。品が分からない行は、商品ごとの理由には入らない |
| 仕入れの答え（D-204） | `in_count_id` は仕入れだけが持つ。ほかの記録は日付で決める | 使わない。会計は「もう数えてあるか」を聞かない |
| `inventory_movements` | `movement_type` と `reference_type` の CHECK に、売上は無い | 寄せるか、`sale_moves` を並べて読むかは L6 が決める |

### Square の公式の文書で確かめたこと

2026-12-25 に読み直した。会計の芯の決まりが頼る所だけを挙げる。

| 頼る所 | 文書に在ること |
|---|---|
| SPEC-REG-D5 の 3 日 | POS のオフラインの注文は、最長 72 時間送られないことがある。`created_at` は、端末で作った時でなく、送られた時になる（[Search Orders](https://developer.squareup.com/reference/square/orders-api/search-orders)） |
| SPEC-REG-D1 の「完了は戻らない」 | `COMPLETED` と `CANCELED` の注文は更新できない（[Update Order](https://developer.squareup.com/reference/square/orders-api/update-order)） |
| SPEC-REG-D1 の新旧 | 注文の版は、更新のたびに増える。API で作っていない注文には、版が付かない（[Order](https://developer.squareup.com/reference/square_2024-01-18/objects/Order)）。日時は RFC 3339 で、小数の桁数は書かれていない（[Working with Dates](https://developer.squareup.com/docs/build-basics/common-data-types/working-with-dates)） |
| SPEC-REG-D4 の成立・処理中・失敗 | 支払いの状態は `APPROVED`・`PENDING`・`COMPLETED`・`CANCELED`・`FAILED`（[Payment](https://developer.squareup.com/reference/square_2024-01-18/objects/Payment)）。返金の状態は `PENDING`・`COMPLETED`・`REJECTED`・`FAILED`（[PaymentRefund](https://developer.squareup.com/reference/square/objects/PaymentRefund)） |
| SPEC-REG-D6 の返金の日 | 返金の日時の欄は `created_at` と `updated_at` だけで、成立した日時の欄は無い（同じ PaymentRefund） |
| オフラインの印と端末の時刻 | `is_offline_payment` と `client_created_at` が在る（[Take Payments](https://developer.squareup.com/docs/payments-api/take-payments)）。後者を持つ型には、非推奨の印が付いている（[OfflinePaymentDetails](https://developer.squareup.com/reference/square/objects/OfflinePaymentDetails)） |
| SPEC-REG-D2 の戻った行 | 戻りの行は、元の注文と、元の行の `uid` を持つ。元の会計につながらない返品では、元の注文が空になる（[OrderReturn](https://developer.squareup.com/reference/square/objects/OrderReturn)・[OrderReturnLineItem](https://developer.squareup.com/reference/square/objects/OrderReturnLineItem)） |
| SPEC-REG-D2 の数量と単位 | 行の `uid` は、その注文の中でだけ一意（[OrderLineItem](https://developer.squareup.com/reference/square_2024-01-18/objects/OrderLineItem)）。2024-09-18 以後に POS で作った注文では、数量が小数でも単位が付かないことがある（[Create Orders](https://developer.squareup.com/docs/orders-api/create-orders)）。L4b が単位の無い数量を個数として渡せば、小数は `quantity_mismatch` として店に聞く。長さとは決めない |

`Order`・`Payment`・`OrderLineItem` の今の版のページは中身を読めなかったので、2024-01-18 の版のページで読んだ。返金と支払いを作った日時が後から動かないことは、どの文書にも書かれていない。P4 で確かめる。

## Contract Ledger

| 契約 | 正本 | 実装 | 確かめ方 |
|---|---|---|---|
| SPEC-SQ-D1・REQ-401 | ADR D1、register-tables | `io/register_document.rs`。共通の名前に特定のレジの語を使わない | AC7 |
| SPEC-SQ-D4・SPEC-REG-D1・REQ-401 | 34、register-tables 26 | `receive`・`last_read`。1 回の読取りごとに全部か無し、新旧、印と読めなかった期間。設定の更新から印を書けない | AC1〜AC3 |
| SPEC-SQ-D5・D8・SPEC-REG-D2・D3・REQ-202 | 34、register-tables 28・29 | `outcome.rs`・`settle`・`settle_open`。行の結論、返品のたどり方、部門の持ち越し、対応を足した後の求め直し | AC1〜AC3 |
| SPEC-SQ-D4・D9・SPEC-REG-D4〜D6・REQ-501・502 | 34、register-tables 27・30 | `book.rs`。受取の額、日の幅、集計する日、期間の和、日が仮の会計の件数。支払いと返金は `receive` が自分の番号で直に更新する | AC1〜AC3 |
| SPEC-SQ-D5・SPEC-REG-D7・REQ-203 | 34、register-tables 31 | `answer_line`・`answer_day`・`withdraw_answer`。元の行の数より多い戻りを断る。日の答えは写しを触らない | AC2・AC3 |
| 在庫の側へ渡す形（SPEC-SQ-D6・D7 の入力） | 34 の型、register-tables 27 | `stock.rs`。`sale_effects`・`open_lines`、会計の番号 `no` | AC1・AC2 |
| INV-1・INV-1a、SPEC-UNIT-D2〜D4・D11 | 10 | レジの行の符号は `outcome.rs` だけが決め、店の答えの符号は `answer_line` が確かめる。端数を丸めない、個数と長さを足さない、上限とあふれ | AC1・AC2 |
| MNT-03・REQ-903 | 22 §3.2・§3.3 | 起点の SQL と番号。断る仕組みは変えない | AC4 |
| D-052、D-061・D-064 | UI_TECH_STACK、DB_DESIGN | 対象外。command も画面も無く、wire に出る値が無い。L5 で決める | AC6 |

## Test Plan

試験のデータは、アプリの型で手で組む。合成の会計も Rust の中に書き、repo の外の file を読まない。先に失敗する試験を書く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-REG-D1〜D6 | 会計の種類の取り違え | 結合（DB） | `test_register_sales_req401_synthetic_cases` | 13 件のどれかで、額・内訳・動いた数・決まらない行・日の幅・日が仮の件数が違う |
| SPEC-SQ-D4・D5・D8 | ADR の例と違う | 結合（DB） | `test_register_sales_req401_x10` ほか、例ごとに 1 つ | AC2 の例のどれかの結果が違う。X53 は、支払いの行が無い場合と 0 円の行がある場合の両方を見る |
| SPEC-REG-D1 | 届く順と読み直しで変わる | 性質 | `test_register_sales_req401_order_and_reread` | 元の会計が後から届くか直ったときに、返品が古いまま残る。答えた後に届いた返品や支払いで答えが消える。支払いか返金の写しを作らない |
| SPEC-REG-D1 | 読取りが半分だけ残る、印だけが進む | 失敗の注入 | `test_register_sales_req401_read_is_all_or_nothing` | 12/31 にオフラインで売り、1/1 に届いた 500 円の会計・返金・支払いのうち、支払いの書込みを試験用の trigger で失敗させる。会計か返金が残って 1 月に額が出る、前の回が消える、読み終えた印か読めなかった期間が変わる。やり直しても 12/31 に入らない。設定の更新から印を書き換えられる |
| SPEC-SQ-D2・D5 | 対応を決めた順で在庫が変わる | 結合（DB） | `test_register_sales_req401_links_after_reading` | 会計だけ読む → 結ぶ → 支払いも読む、会計と支払いを読む → 結ぶ → 同じものを読む、の 2 つの順のどちらかで、赤が 1 個減らない |
| SPEC-REG-D1 | 新旧の取り違え | 結合（DB） | `test_register_sales_req401_x17` | 全部の順で、古い内容で戻す、完了を未完了か取消で置き換える、未完了より古い完了を落とす、版より更新日時を先に比べる、版の無い内容を新しいとする、同じミリ秒の中の更新日時の違いを捨てる。同じ新旧で、後から読んだほうにならない |
| SPEC-REG-D6 | 返金の日がずれる | 結合（DB） | `test_register_sales_req401_refund_day_is_created` | 成立した日か読み直した日に、返金か受取が動く。成立の前に引く |
| 在庫の側へ渡す形 | 数える前に読めた売上を取り違える | 結合（DB） | `test_register_sales_req205_sale_no` | 読み直し・訂正・答え・取消で番号が変わる。後から完了した会計の番号が、前の会計より小さい |
| SPEC-REG-D3 | 過去の部門別が変わる | 結合（DB） | `test_register_sales_req501_department_is_kept` | 商品を別の部門へ移した後の読み直しか、数だけの直しで部門が変わる、品を替えたのに前の部門が残る、返品が今の部門から引かれる |
| SPEC-REG-D5〜D7 | 日の答えが片方だけに効く | 結合（DB） | `test_register_sales_req203_moved_day` | 日の答えをお金か行の片方にしか当てない、後日の返金まで動かす、記録した日より後の日を受ける、4 つの写しのどれかが変わる |
| SPEC-REG-D5・D6 | 日が仮の会計を取り違える | 結合（DB） | `test_register_sales_req501_tentative_sales` | 端末の日があるのに記録した日に入れる、記録した日より後の端末の日に入れる、端末の時刻が無い会計を落とす、0 円の交換か答える前の会計を件数に出さない。在庫の側へ渡す幅が 1 日になる。失敗・処理中のオフラインの支払いしか届いていない会計が、つながったままの会計と同じになる。180 円の会計に、支払いが 1 件も無い、80 円だけ、失敗した 180 円だけのどれかのとき、確かな日で渡すか、180 円より少なく数える。残りがオフラインで届いても、端末の日へ移らない。同額の交換・安い品への交換・返品まで仮にする |
| SPEC-REG-D6 | 月と日の和が合わない | 性質 | `test_register_sales_req502_days_add_up` | 1 か月の結果が、その月の各日の和と違う。月の後に記録されたオフラインの会計、会計が届いていない返金を落とす。12/31 と 1/1 に分けた返金が、期間の中の分だけで割り当てられる |
| SPEC-REG-D2・SPEC-UNIT-D2〜D4 | 端数と単位 | 単体 | `test_register_sales_req401_whole_quantity` | `1.0` と `1` が違う、`0.29` m が 28 cm になる、1.555 m や 1.5 個を丸める、個数の 1 を 1 m と読む |
| SPEC-UNIT-D3 | 個数と長さを足す | 結合（DB） | `test_register_sales_req501_count_and_length` | 3 個と 1.5 m の部門が 153 になる、数量の分からない行を 0 か 1 個にする、店が直した数を使わない、直せない行が分けた返金の 2 日とも数えられる。元の会計が未着の返品で、品か数量が消える |
| SPEC-UNIT-D11 | 上限とあふれ | 境界 | `test_register_sales_req401_limits` | 9,999,999 を断る、10,000,000 を通す、決まらない行にした 10,000,000 個を個数の集計から落とす、在庫の和の大きさで決まらない行を選ぶ、`i64` を超える和を黙って返すか panic になる |
| SPEC-REG-D2・D7 | 返品の数と元の行 | 結合（DB） | `test_register_sales_req202_returns` | 売った数を超える答えを受ける、売った数を直した後も断る、違う品の戻りを断る。戻った行・自分・無い行・取消の会計・品が決まらない行を元の行にする |
| 在庫の側へ渡す形 | 戻りと渡しを別々に渡す | 結合（DB） | `test_register_sales_req202_effects_are_netted` | 1.5 m 戻して 1 m 売り直した会計が、＋50 cm の 1 つにならない。差額だけを打った交換（TD-225）で、赤 ＋1 と青 −1 の片方しか渡らない、読み直しで消える、取り消しても残る |
| SPEC-REG-D1・D7 | 壊れた入力 | negative | `test_register_sales_req401_rejects_bad_input` | 番号が空、日時が読めない、負の額、重なる行の番号、登録の無い品への答えを通す。error の文に番号や品名が出る |
| SPEC-REG-D4 | 動いていないお金が入る、動いたお金が欠ける | 結合（DB） | `test_register_sales_req401_money_that_moved` | 失敗・処理中の支払いを、成立した支払いとして数える。支払いと完了が年をまたぐ 500 円の販売と差額 200 円の交換で、お金が受け取った日に、品が完了した日に入らない。会計が未完了・取消・未着のときに、返金だけを引いて受取を落とすか、完了した後で 2 回入れる。会計を指さない返金が、ほかの会計がある DB で欠ける。支払いが指す会計が A から B へ、B から A へ替わると、前の会計が古いまま残る |
| SPEC-REG-D6 | 戻り行の数量と割引 | 単体 | `test_register_sales_req501_returned_lines` | 0 円の戻り行の数量と割引が残る。2 日に分けた返金で、数量か割引を 2 回引く |
| SPEC-REG-D7 | 答えと在庫が食い違う | 失敗の注入 | `test_register_sales_req203_answer_is_all_or_nothing` | 行の答えと、その取消のそれぞれで、写しの書込みを trigger で失敗させる。答えだけが残る、取消だけが効く |
| MNT-03 | 起点の形と番号 | DB の起点 | `test_migration_req903_creates_all_tables`・`test_indexes_req903_exist`・`test_migration_req903_base_version_is_above_every_used_version`・`test_migration_req903_db_before_base_version_is_refused_without_writes`・`test_restore_req903_backup_before_base_version_is_refused`（今ある試験に足す） | 6 つの表か索引が欠ける、番号を上げ忘れて直前の main の版の DB か控えを開く、断るときに中を変える |
| register-tables | 正本に無い値が入る | DB の起点 | `test_check_constraints_req401_register_sales` | 断るはずの値のどれかを通す。通るはずの行を断る |
| REQ-901 | 控えを戻すと会計が欠ける | 結合（DB） | `test_restore_route_req901_req903_migration_failure_recovers_and_success_keeps_every_row`（今ある試験。`seed_every_table` の行が増える） | 控えの 6 つの表のどれかの行が、戻した後に無いか、変わる |

会計を指さない返金の試験には、`sales` に行がある DB を使う。空の DB だと、`sale_id NOT IN (…)` と書いて NULL を落とす誤りが見えない。

**わざと壊して確かめる**。実装の後、次を 1 つずつ製品の code に入れ、上の試験が落ちることを見てから戻す。結果は PR に書く。

- 保存と新旧: 読取りを半分残す。記録より先に印を確定する。設定の更新から印を書く。更新日時を 3 桁で切る。対応を足しても求め直さない。古い内容で戻す。完了を未完了で置き換える。版より更新日時を先に比べる。版の無い内容を一番新しいとする。同じ新旧なら前のほうを保つ。支払いの前の会計を求め直さない。返品を求め直さない。返品を元の行より先に決める。番号を付け直す。
- 行と部門: 部門を持ち越さない。品が替わっても前の部門を持ち越す。部門を元の行から引かない。品が違っても元の行の部門を使う。戻った行を元の行に使う。元が未着の返品の、品か数量を消す。上限ちょうどを断る。上限を超えた行の数量を消す。渡す前に差し引かない。2 件の答えの 1 件だけを渡す。
- お金: 失敗した支払いを、まだ届いていない受取から引く。完了していない会計の受取を落とす。会計を指さない返金を落とす。返金の写しを作らない。成立の前の返金を引く。返金を成立の日に入れる。支払いを会計の記録した日に入れる。期間の中の返金だけを割り当てる。0 円の戻り行を落とす。直せない行を返金の日ごとに数える。個数と長さを足す。あふれを検査しない足し算にする。
- 起点: 番号を上げない。6 つの表の CHECK を 1 つずつ外す。
- 日と答え: 日の答えをお金か行の片方に当てない。後日の返金まで動かす。紙かオフラインの幅を 1 日にする。記録した日より後の端末の日を使う。端末の日を使わない。失敗・処理中のオフラインの支払いを見ない。月の後に記録されたオフラインの会計を引かない。日が仮の会計を数えない。`unlisted` がある会計を確かな日とする。支払いが 1 件でも届けば確かな日とする。支払いの無い返品と安い品への交換まで仮にする。記録より後の日を受ける。売った数を超える答えを受ける。違う品の戻りまで断る。答えか取消だけを先に確定する。
