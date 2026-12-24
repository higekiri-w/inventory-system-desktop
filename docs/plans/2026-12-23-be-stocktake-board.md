# Plan Packet: 進行中の棚卸しの一覧を返し、保存した数を取り消せるようにする

下絵の棚卸しは、全部の商品を 1 つの一覧に出して数える。また、在庫数を直した直後の「今の変更を取り消す」と、在庫の履歴の「この記録を取り消す」を持つ（[D-196](../decision-log.md)、repo 外の回答台帳 TD-1747・1751）。この PR は、その 2 つの裏側だけを作る。

## Workflow State

- Risk: R3
- Plan Commit: f25dd82f4c4bf8ebabb0cde9ae5a168ac5289303
- Amendments: none

## Risk

Risk: R3

Reason: `stock_counts` に列を 1 つ、Tauri の command を 2 つ、応答の型を 1 つ足す（`docs/DEV_WORKFLOW.md` の Risk Tiers）。一覧の「まだ」の印を誤ると、数え残しに気づけない。取り消しは在庫数を変える。列は DB の起点に直に書くので、記録を移す移行は無く、計数の行も消さない。だから R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 進行中の棚卸しで、どの商品を数え、数がいくつで、アプリの数といくつ違い、前回がいくつだったかが、1 回の読取りでそろう。
- 「まだ」と「数え直す」の印が付く商品が、選びを変えずに終えるとき、未計数か数え直しで止められる商品と同じになる。
- 保存した数を 1 件取り消すと、在庫が「その数を入れなかった」値になる。間に入った仕入れや廃棄は残る。
- 進行中の棚卸しで数えた分を取り消すと、その商品は「まだ」に戻る。
- 終えた棚卸しの数と金額は変わらない。

### 失敗定義

- 印の無い商品が、未計数か数え直しで止まる。または、その逆になる。
- 打ち直した数の差を、この棚卸しで前に打った数と比べてしまう。
- 棚卸しを始める前に直した数を、「数えた」と出す。
- 取り消した数が、在庫・数え直しの印・棚卸しの進み・履歴の数の行のどれかに残る。
- 終えた棚卸しの記録が、取り消しで変わる。
- 断ったか失敗したのに、計数か在庫が変わる。
- 計数の行が、取り消しで消える。

### 非目的

- 画面。下絵を移植した画面が、後でつなぐ。
- 商品の名前・在庫・売価・原価・番号。画面は、商品の一覧の計画（branch `docs/be-product-list`）の `list_products` から出す。
- 番号から商品を引くこと。`lookup_product_number` が、同じ番号の商品を全部返す。商品コードと店内コードの扱いは、商品のキーの計画（branch `docs/product-key-plan`）が決める。
- 終えたときの額、戻した棚卸しで変わった商品の選び、年明けに登録した商品の初期在庫の選択（`preview_completion`）。
- 取り消しの理由と、取り消したことを戻す操作。戻したいときは、数を打ち直す。
- 廃棄とばらしの取り消し（今ある `cancel_inventory_record`）。

## Scope

#435（旧レジを消す）、#438（棚卸し）、#439（仕入れの答え）の順の上に積み、その後に merge する（[Stacked train](../DEV_WORKFLOW.md#stacked-train)）。下の file・関数・節・試験の名は `63304624` のもの。`list_products` は待たない。画面をつなぐときに両方がそろっていればよい。

### 表

起点の版の SQL（`src-tauri/src/db/schema_v_base.rs`）の `stock_counts` に、取り消した日時の `canceled_at` を足す。取り消していなければ NULL。起点の版の番号は 29 にし、`src-tauri/src/db/migration.rs` の起点の試験（断る版の一覧、番号の比べ、SQL の hash、列の一覧）も替える。28 は、同じ #439 の上に積む、仕入れの確定の計画（branch `feat/draft-no-pending`）が使う。どちらが先に入っても、27 と 28 の DB を断る。積む先か main の最大の版がもう 29 以上なら、それより 1 大きくする。

### 一覧の読取り

`read_stocktake_board(stocktake_id) -> Vec<StocktakeBoardItem>`。全部の商品を返す。並べ替えと絞り込みは画面がする。進行中の棚卸しでなければ、今ある確かめ（`in_progress_stocktake`）が断る。

| 項目 | 中身 |
|---|---|
| `product_code` | 商品 |
| `previous_quantity` | 前回の評価の数。前回は `get_last_completed_stocktake` と同じ決め方。無ければ null |
| `count_value`・`count_date` | この棚卸しで数えた数と、数えた日。まだなら null |
| `difference` | 数えた数から、数えた時のアプリの数を引いたもの。終えるときに書く `difference` と同じ |
| `uncounted` | まだ数えていないので、終えられない |
| `recheck` | 数えた日の出し入れが後から入ったので、数え直すまで終えられない |

戻した棚卸しでは、戻した後に数えた商品は今の数、ほかの商品は前に終えたときの数を返す。`preview_completion` の初めの選びと同じ。終えた後に登録した商品は、数えるまで、数も印も無い行になる。

画面は、保存か取り消しの後に、一覧を読み直す。

### 数の取り消し

`cancel_stock_count(count_id)`。1 つの取引で、終えた棚卸しが使った数なら断る → `canceled_at` を書く → `recompute_stock` → 操作ログ `stock_count_cancel` に、番号・商品・数・日付を残す。もう取り消した数なら、何もせずに成功する。無い番号は `NotFound` で断る。

断る文は「終えた棚卸しの数なので、取り消せません。今の数を打ってください」。在庫の履歴の行には、その数で評価した棚卸しへの link が付く（[44](../function-design/44-cmd-inventory.md) の `source`）。画面がその行にボタンを出さなければ、この文はふだん出ない。

### 直す file

Rust は `src-tauri/src/` からの path。

- `biz/stocktake_service.rs`: 上の型と 2 つの関数。一覧の商品は `list_targets`、前回の数は `list_stocktake_items` で読み、SQL は足さない。`evaluate` の中にある次の 2 つを関数に取り出し、一覧と両方で使う。取り出しは先に別の commit にし、動きを変えない。
  - 棚卸しを始める前の数と比べた差
  - 廃番で在庫 0 の商品は、数えなくても終えられるという決まり
- `db/inventory_repo.rs`: `canceled_at` を書き、その行の中身を返す `mark_stock_count_canceled`。書く行が無ければ、番号の行が在るかを見て、取り消し済みか、無い番号かを分ける。
- 取り消した計数を除くのは、次の 3 つの読取り。ほかに計数を読む所は、番号の大小を比べるか、終えた棚卸しの明細から引くだけなので、変えない。
  - `db/inventory_repo.rs` の `find_latest_stock_count`。在庫の求め直し、差、仕入れの問いが使う。
  - `db/stocktake_repo.rs` の `list_targets`。一覧と、終えるときの評価が使う。
  - `db/inventory_repo.rs` の `list_history_counts`。1 商品と全商品の履歴が使う。
- `db/stocktake_repo.rs`: 終えた棚卸しの明細の `count_id` が、その数を指しているかを見る `is_count_valued`。
- `biz/inventory_service/receiving.rs` の試験 `test_receiving_req205_answer_belongs_to_its_count`: 計数の行を直に消している所を、`cancel_stock_count` に替える。期待値は変えない。
- `cmd/stocktake_cmd.rs` に薄い 2 つ、`lib.rs` の登録、`src/lib/bindings.ts`（生成）。

### 設計正本

- [35](../function-design/35-biz-stocktake-service.md) の「計数の保存」「開始・やめる・戻す」「読取り」（関数のシグネチャも）「操作ログ」、[42](../function-design/42-cmd-sales-stocktake.md) の冒頭の表とシグネチャ・§22.5、[cmd-task-specs](../architecture/cmd-task-specs.md) の CMD-10 の表、[ARCHITECTURE](../ARCHITECTURE.md) の BIZ-06 の行、[20](../function-design/20-io-product-repo.md) §2.11、[22](../function-design/22-mnt-migration.md) §3.1 の起点の番号、`docs/function-design/90-traceability.md`（生成）。
- 「取り消した計数は、求め直しにも履歴にも入れない」を足す: [棚卸しの ADR](../adr/2026-10-16-stocktake-count-placement.md) の横断の表の「計数の保存」の行（日付と TD-1747 を添える）と D7、[21](../function-design/21-io-inventory-repo.md)、[tracking](../db-design/tracking-system-tables.md) の `stock_counts`、[44](../function-design/44-cmd-inventory.md) の履歴の計数（§23.8 の「計数は消さない記録なので全部出す」と §23.9 の SQL）。
- 「取り消した日時のほかは書き換えない」に替える: 21・tracking・35・[biz-task-specs](../architecture/biz-task-specs.md)・[今の構成の図](../diagrams/current-system.md) の「UPDATE しない」「書き換えない」と、ADR の D9・[DB_DESIGN](../DB_DESIGN.md) の `stock_counts` の「append-only」。
- [操作の横断の図](../diagrams/cross-feature-verification.md) の棚卸しの状態に、数を取り消して「まだ」に戻る線を足す。

仕入れを分けて入れる計画（`docs/be-receiving-followup`）も `stocktake_service.rs` と `stocktake_repo.rs` を直すが、別の関数なので、どちらが先でもよい。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: `cargo slot test --lib read_stocktake_board` で T1〜T4、`cargo slot test --lib cancel_stock_count` で T5〜T8 が PASS する。Test Plan の右端の誤りを 1 つずつ入れると、その行の試験が FAIL になる。
- AC2: 今ある `test_complete_stocktake_req205_*` と `test_reopen_stocktake_req205_*` が、期待を変えずに PASS する。
- AC3: `git diff --stat 63304624 -- src`（積む先が進んだら、その head と比べる）が `src/lib/bindings.ts` だけを出し、差分は command 2 つと型 1 つの追加だけ。
- AC4: `cargo slot test`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`npm test`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。
- AC5: 積む先の最大の版の DB を開くと断られ、表・行・版・操作ログが変わらない。起点の番号はその版より大きい（`cargo slot test --lib base_version` が `ok`）。試験には、断る版と比べる版を数で書く（27 と 28 を断り、28 より大きい）。起点の番号から計算すると、番号の上げ忘れに気づけない。

## Design Readiness

判定: ready。引用する正本は Scope の「設計正本」で、どれもこの PR で直す。

**試し**。`63304624` の隔離した copy で、一覧と取り消しの両方を実装した。

- T1〜T8（`cargo slot test --lib`）は、下の期待値のとおり PASS した。
- Test Plan の右端の誤りを 1 つずつ入れると、どれも同じ行の試験が落ちた。起点の番号を 27 か 28 にすると、AC5 の試験が落ちた。
- 今ある試験で直したのは、起点の試験、command の一覧の試験、仕入れの答えの試験の 3 か所だけ。`cargo slot test`・clippy・`generate_traceability -- --check` は exit 0（35・42 に関数のシグネチャを足した後）。`src/lib/bindings.ts` の差分は、command 2 つと型 1 つの追加だけ。
- 4,001 商品、入出庫が 1 商品 20 行で、一覧の読取りは 174〜182 ms、応答の JSON は 567,025 byte（最適化していない build の 3 回）。商品ごとに 2 回読む形のままにし、`ponytail:` で上限を書く。
- 試していないこと: `npm run typecheck` と `npm test`、シグネチャのほかの設計書の直し、仕入れの確定の計画・仕入れを分けて入れる計画・商品のキーの計画が入った後の形。

**一覧で決めたこと**

- **「まだ」と「数え直す」は、終えるときと同じ材料から出す。** 選び直した後に終えられるかは、`preview_completion` が答える。画面で決め直すと、廃番で在庫 0 の商品や、戻した棚卸しで食い違う。
- **数え直す理由は返さない。** 理由は、数えた日の出し入れが後から入ったことの 1 つしかない。画面の文は「数えた日に、出し入れの記録があります。」の 1 行で足りる。
- **商品の値は返さない。** 画面は `list_products` を持っているので、商品コードで結ぶ。同じ値を 2 つの読取りが返すと、片方だけ読み直したときに食い違う。

**取り消しで決めたこと**

- **打ち直しで済ませず、取り消しを作る。** 棚卸しの途中で別の商品に数を打ってしまうと、打ち直しても「数えた」のままで、数え忘れに気づけない。取り消せば「まだ」に戻る。
- **行を消さず、取り消した日時を書く。** 計数と、記録との先後の証拠を残す決まり（[SPEC-SQ-D6](../adr/2026-12-18-square-register.md)、[D-118](../decision-log.md)）を守る。除く読取りは 3 つで、どれか 1 つを忘れると、T5 か T7 が落ちる。
- **断るのは、終えた棚卸しの明細が指す数だけ。** 差し替えられた前の棚卸しが指す数も断る。同じ棚卸しで打ち直す前の数や、終えた後に入れた数は取り消せて、終えた記録は変わらない。

**残る限界**

- 仕入れを入れるときに、取り消した数について「もう数えた」と答えてあると、その分は日付で決まる。中身と直し方は[仕入れの答えの計画](2026-12-23-receiving-answers.md)の「残る限界」にある。数え直せば直る。
- 数を直した後にもう一度数えてあれば、前の数を取り消しても在庫は変わらない。下絵は、直したときの増減を今の在庫から引く。画面をつなぐ PR で、裏側の値に替える。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 の未計数と数え直し、REQ-205 | 35「完了」 | `uncounted`・`recheck` | T2・T3 | 完了の条件は変えない |
| REQ-205 / 「数えた」と差 | 35「開始・やめる・戻す」「読取り」 | `count_value`・`difference`。`list_targets` は取り消した数を除く | T1・T3・T7 | 差の式は変えない |
| 前回の棚卸し（UI-10-D5） | 35・42 の `get_last_completed_stocktake` | `previous_quantity` | T4 | 評価の式は変えない |
| SPEC-STK-CNT-D2・D7、SPEC-SQ-D6、REQ-205・303 | ADR、21、35「計数の保存」「操作ログ」、44、tracking | `cancel_stock_count`・`mark_stock_count_canceled`・取り消した数を除く 3 つの読取り | T5〜T7 | 理由と、元に戻す操作は無い |
| SPEC-STK-CNT-D6（終えた値を変えない）、L-102 | ADR、35「完了」 | `is_count_valued` | T8 | 評価の式は変えない |
| CMD-10 の wire | 42 §22.5 | `stocktake_cmd.rs` | `test_stocktake_cmd_req205_new_commands_registered` に 2 つ足す | 画面は後 |
| MNT-03・REQ-903 / 起点の版 | 22 | 起点の SQL と番号 | AC5 | 断る仕組みは変えない |

## Test Plan

合成した SQLite だけを使う。右端の誤りを 1 つずつ入れて赤を確かめ、元に戻す。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 差と「数えた」 | 差を、前に打った数と比べる。始める前の数を「数えた」と出す | BIZ・状態の遷移 | `test_read_stocktake_board_req205_difference_and_uncounted` | この棚卸しで前に打った数と比べる。始める前の数を見落とす。始める前の数も返す |
| T2 完了との一致 | 印の付く商品と、完了が止める商品が違う | BIZ | `test_read_stocktake_board_req205_marks_match_completion` | 廃番で在庫 0 の例外を落とす。数え直しを見ない |
| T3 戻した棚卸し | 年明けに数えた数や、後から登録した商品の印を出す | BIZ・状態の遷移 | `test_read_stocktake_board_req205_reopened_uses_previous_counts` | いつも今の数を使う。前に終えた数だけを使う |
| T4 前回 | 差し替えられた棚卸しか、戻す前の棚卸しを前回にする。終えた棚卸しを読める | BIZ・negative | `test_read_stocktake_board_req205_previous_quantity` | 戻している間も、いちばん新しく終えたものを読む。進行中の確かめを外す |
| T5 取り消しと在庫・履歴・操作ログ（D7） | 取り消した数が、在庫か履歴に残る。計数の行が消える。間の入出庫まで消える。操作ログに失敗したのに、数が消える。送り直しで失敗する | BIZ・状態の遷移と再送 | `test_cancel_stock_count_req205_returns_to_remaining_records` | 求め直しを呼ばない。求め直しか履歴の読取りで、取り消した数を除き忘れる。行を消す。その商品の計数を全部取り消す。操作ログを取引の外で書くか、中身を落とす。2 度目を断る。無い番号を成功にする |
| T6 取り消しと数え直し（D2） | 戻った数の、数え直しの印を見落とす | BIZ | `test_cancel_stock_count_req205_can_need_recount` | 在庫だけを書き、範囲を書かない |
| T7 取り消しと「数えた」 | 数えていないのに、終えられる | BIZ・状態の遷移 | `test_cancel_stock_count_req205_returns_item_to_uncounted` | その商品の計数を全部取り消す。`list_targets` で、取り消した数を除き忘れる |
| T8 取り消しと終えた記録（D6） | 終えた記録が変わる。関係の無い数まで断る | BIZ・negative | `test_cancel_stock_count_req205_refuses_only_valued_counts` | 断りを外す。差し替えられた明細を調べない。終えた棚卸しに入っている商品の数を、全部断る |

手で書く期待値（T1〜T4 の日付は D = 2026-12-24、基準日 = 2026-12-31）:

- T1: 在庫 5 の商品に、同じ日に 44、4 と打つ。数は 4、差は −1。始める前に 6 と数えてあった在庫 9 の商品なら、同じ打ち方で差は −2。始める前に 7 と数えただけの商品は、数も差も null で「まだ」。
- T2: 9 商品。数えた在庫 5 と、数えていない廃番の在庫 0 は、印なし。数えていない在庫 5・在庫 0、始める前に数えただけの商品、廃番の在庫 1 は「まだ」。10 と数えた日に廃棄 2 を後から入れた商品は「数え直す」。始める前に同じことをした商品は両方。それが廃番で在庫 0 なら「数え直す」だけ。この 8 つの印が、`complete_stocktake` の断りの商品と理由に一致する。
- T3: 10・100・5 と数えて終える。年明けに、10 の商品を 4 と数え、5 の商品に数えた日の廃棄 1 を入れ、新しい商品を登録して数え、その日に 1 つ捨ててから戻す。順に、数 10 で印なし、数 100 で印なし、数 5 で「数え直す」、新しい商品は数も印も無し。戻した後に 100 の商品を 10、9 と打つと、数 9、差 −91。
- T4: T3 の棚卸しを戻している間は、前回は null。終え直して次を始めると、前回は 9。終えた棚卸しの ID では断る。
- T5: 初期在庫 10。12/20 に 8 と数え、12/21 に 5 仕入れ、12/22 に 20 と数え、12/23 に 1 つ捨てて 19。効いていない 8 を取り消しても 19。20 も取り消すと 10 + 5 − 1 = 14。別の商品の 6 は変わらない。履歴の数の行は、20・8、20、無し、と減る。計数の表には、2 行とも値を変えずに残る。操作ログは 2 行で、後の行の中身は、20 の番号・商品・数・12/22。同じ番号をもう一度送っても、在庫も計数も操作ログも変わらない。まだ無い番号は `NotFound` で断り、これも何も変えない。初めに、操作ログの書込みを失敗させて 20 を取り消すと、断られ、在庫は 19、履歴は 20・8 のまま。
- T6: 8 と数えた日に 1 つ捨てた記録を後から入れ、次の日に 11 と数える。11 を取り消すと 7 で、7〜8 の数え直しになる。
- T7: 始める前に 5 と数え、始めた後に 7、6 と打つ。6 を取り消すと、7 で「数えた」のまま。7 も取り消すと在庫は 5 で「まだ」になり、完了はその商品だけを挙げて断る。「0 にする」もまた使える。
- T8: 7、6 と打って 600 円で終える。6 は断り、在庫も操作ログも変わらない。打ち直す前の 7 と、年明けに入れた 9 は取り消せて、記録の詳細は前と同じ。戻してから数えた 9 を取り消すと、前のままの 6 に戻り、終え直しても 600 円。もう一度戻し、9 と数えて 900 円で終えると、前の 6 も新しい 9 も断る。
