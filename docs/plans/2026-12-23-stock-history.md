# Plan Packet: 全商品の在庫の動きを読む command `list_stock_history`

商品を先に決めなくても、全商品の在庫の動きを新しい順に読める command を足す。見る画面は、下絵を移植して作る PR で足す。はじめは画面もこの PR に入れていたが、owner が下絵の移植した画面を使うと決めたので外した（台帳 TD-1748）。

## Workflow State

- Risk: R3
- Plan Commit: 2ff72aef56ef28d4d2c83b6d54d698e13088ef2c
- Amendments: a683cc1163592fd88fce03afc212cacc8c32b397

## Risk

Risk: R3

Reason: Tauri の command を 1 つ足し、今ある `list_movements` が使う読取りと並べ替えを共有の関数に組み替える（[DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers の R3）。DB の表・列・index は変えず、記録を書く処理にも触れない。

## Goal

Goal Invariant:

### 最小完了条件

- `list_stock_history` が、全商品の変動と計数を新しい順に返す。商品・検索語・業務日・分類で絞れ、ページを分けても全部の行を読める。

### 失敗定義

- 取り消していない記録が、どの絞り込みでも出てこない。または、記録が変わっていないのに、続きを読むと行が抜けるか重なる。
- 1 つの商品に絞ったのに、別の商品の動きが混ざる。
- 取り消した記録の動きが出る。
- 起きていないことを起きたように返す。登録したときの数を「仕入れた」に入れる、レジの返品で増えた行を「売れた」に入れる、がこれに当たる。
- 今ある商品別の「在庫変動履歴」か、商品の検索の結果が変わる。

### 非目的

- 画面・route・メニュー・query の key と、それらの設計書。
- 履歴からの取り消し、CSV の出力、Square の会計の行。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

### 正本

- [44](../function-design/44-cmd-inventory.md) §23.3・§23.8・§23.9・§23.10・§23.13: `list_stock_history` の入力・出力・分類の表・検査と、2 つの読取りが受ける条件。
- [21](../function-design/21-io-inventory-repo.md) の `list_history_movements`・`list_history_counts`、[20](../function-design/20-io-product-repo.md) §2.3 の検索の条件の共有。
- `docs/architecture/cmd-task-specs.md` の CMD-06。
- `docs/spec/requirements.md` の REQ-303（全商品でも見られること）と、`docs/spec/requirements-coverage.md`（全商品は読取りまでなので `partial`）。
- `docs/function-design/90-traceability.md`（生成）。

### Rust

- `src-tauri/src/db/product_repo.rs`: `search_products` の中にある 5 列（商品名・商品コード・元JAN・店内コード・メーカー品番）の部分一致の条件を、1 つの関数に取り出す。商品の検索の結果は変えない。
- `src-tauri/src/db/inventory_repo.rs`: `list_history_movements` と `list_history_counts` の条件を、内部の型 `HistoryFilter`（商品コードと種別は任意、検索語の並び、日付の範囲）で受ける。行に商品コード・商品名・単位を足す。条件は付ける分だけ SQL に組む。
- `src-tauri/src/biz/inventory_service/list.rs`・`mod.rs`、`src-tauri/src/biz/mod.rs`: 並べて切る本体を 1 つの内部関数にし、`list_movements` と新しい `list_stock_history` が使う。
- `src-tauri/src/cmd/inventory_cmd.rs`、`src-tauri/src/lib.rs`（登録の 2 か所と command の一覧の comment）、`src-tauri/src/finite_enum_contract_tests.rs`、`src/lib/bindings.ts`（生成）。

### 触らない

- `src/` の `bindings.ts` のほか。`MovementQuery` と `StockHistoryItem` の形。

## Acceptance Criteria

- AC1 `list_stock_history` を期間の始まりだけで呼ぶと、全商品の変動と計数が ADR SPEC-STK-CNT-D1 の鍵の新しい順に出る。行には商品コード・商品名・単位が付き、`date_to` が無ければ先の日付の記録も出る（`test_list_stock_history_req303_orders_all_products_by_ledger_key`）。
- AC2 どの行も 8 つの分類のちょうど 1 つに入る。登録したときの数は `received` に出ず、棚卸しの明細を持つ計数は `adjusted` に出ない。レジの返品で在庫が増えた行は `sold` に出ない（`test_list_stock_history_req303_groups_partition_all_rows`）。
- AC3 検索語は空白（全角を含む）で分け、全部の語を含む商品だけが残る。商品を 1 つに絞ると商品コードの完全一致になり、商品名が一部重なる別の商品は 1 行も出ない（`test_list_stock_history_req303_keyword_requires_every_word`・`test_list_stock_history_req303_product_code_is_exact`）。
- AC4 全ページを足すと、行の抜けも重なりも無い。`total_count` は計数を含む総数で、範囲の外のページでは行が無くても総数を返す（`test_list_stock_history_req303_pages_cover_every_row_once`）。
- AC5 期間は始まりと終わりの日を含む（`test_list_stock_history_req303_date_range_includes_both_ends`）。
- AC6 取り消した記録の動きは出ない（`test_list_stock_history_req208_hides_voided_movements`）。
- AC7 不正な日付とページ、100 字（UTF-16 の数え方）を超える検索語、商品も検索語も期間の始まりも無い要求は `ValidationFailed` になる。知らない分類の名も受けない（`test_list_stock_history_req303_rejects_invalid_date_page_and_unbounded_query`・`test_list_stock_history_req303_keyword_length_limit`・`test_request_enum_invalid_literals_are_rejected_req202_req203_req204_req303_req401_req502`）。
- AC8 今ある画面は変わらない。`list_movements` と `search_products` の Rust の test は、1 行も直さずに通る。`src/` で main と違うのは `src/lib/bindings.ts` だけで、差分は追加だけになる。
- AC9 `cargo test`、`cargo clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`npm test`、`cargo run --bin generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh` が通る。

## Design Readiness

- 契約の本文は [44](../function-design/44-cmd-inventory.md) §23.8 の `list_stock_history` にある。分類の表、前の在庫を返さない理由、読む量の見込みもそこに置く。
- `MovementQuery` を広げずに、新しい command にする。商品コードが任意になると、旧い画面の渡し忘れが全商品の結果に化ける。並べて切る処理は 1 つだけなので、2 つの command の順は食い違わない。
- 分類は BIZ が決め、行に付けて返す。DB の値から画面が決めると、絞り込みと表示で規則が 2 つになる。
- 商品コードの条件を「無ければ全部」と 1 つの SQL に書くと、SQLite は index を使わず全部を読む（`EXPLAIN QUERY PLAN` が `SCAN m` を返す。条件を付ける分だけ組むと `SEARCH m USING INDEX`。Python の sqlite3 で同じ形の表に当てて確かめた）。だから、付ける分だけ組む。
- 日付だけの index は足さない。検索語だけで全期間を読むと全部の行を見る。店の PC での速さは未実測で、遅ければ index を別の PR で足す。
- 検索語の `%` と `_` は、商品の検索と同じ当たり方をする。余分な商品が出ることはあるが、合う商品は落ちない。
- 画面の PR までは、この command を呼ぶ所が無い。画面が要る形と合わなければ、その PR で command を直す。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-303・SPEC-UNIT-D11（単位の型） | 44 §23.3・§23.8〜§23.10、10 | `list.rs`、`inventory_cmd.rs`、`lib.rs`、`bindings.ts` | T1・T5・T7・T8・T10、`bindings.ts` の生成の差分の検査 | 画面は非対象 |
| 分類・D-061・D-064 | 44 §23.8 の表 | `list.rs`、`finite_enum_contract_tests.rs` | T2・T9 | — |
| ADR SPEC-STK-CNT-D1（並びの鍵） | 44 §23.8 | `list.rs`（規則は変えない） | T1、既存 `test_list_movements_req303_req205_orders_counts_and_movements_by_ledger_key` | — |
| INV-1（取込みの数の符号） | [tracking](../db-design/tracking-system-tables.md) の `sale_auto` | `list.rs` | T2 | — |
| ADR D9（登録したときの数の印） | 44 §23.8 | `INITIAL_STOCK_SQL`（変えない） | T2 | — |
| D-163・REQ-208（取り消した記録） | 65 §65.8.2、44 §23.8 | `inventory_repo.rs` | T6 | — |
| REQ-103（検索の 5 列） | 20 §2.3 | `product_repo.rs` | T3・T4、既存 `search_products` の test | — |
| REQ-207（元の記録） | 44 §23.10 | `resolve_movement_source`（変えない） | T1、既存 `test_resolve_movement_source_req207_known_references` | — |
| UI-06c・REQ-206（旧い 2 画面） | 66、65 §65.8.1 | 触らない | 既存の test を直さずに通す | 見た目は非対象 |

隣の契約で Scope の外と確かめたもの: `list_inventory_records`（記録ごとに代表の商品 1 つしか返さず、増減を持たないので使わない）、記録の取消の command、CSV の出力（TRACE-D8）、書いた後の読み直し（D-052。key は画面と一緒に足す）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 AC1 | 商品をまたぐと順が崩れる、行の商品名と単位が違う | Rust | `test_list_stock_history_req303_orders_all_products_by_ledger_key` | 商品ごとに並べてからつなぐ、期間の終わりを今日で切る |
| T2 AC2 | 分類の漏れと取り違え | Rust | `test_list_stock_history_req303_groups_partition_all_rows` | 登録したときの数を仕入れに入れる、在庫が増えた `sale_auto` を売れたに入れる、2 つの分類を入れ替える |
| T3 AC3 | 似た名前の商品が混ざる | Rust | `test_list_stock_history_req303_product_code_is_exact` | 商品コードを部分一致で当てる |
| T4 AC3 | 2 語で探せない、商品の検索と違う当たり方をする | Rust | `test_list_stock_history_req303_keyword_requires_every_word` | 語をまとめて 1 つの条件にする、全角の空白で分けない |
| T5 AC4 | ページの間で抜ける・重なる | Rust | `test_list_stock_history_req303_pages_cover_every_row_once` | 切る位置を 1 ずらす、件数に計数を入れない |
| T6 AC6 | 取り消した記録が出る | Rust | `test_list_stock_history_req208_hides_voided_movements` | `is_voided` の条件を外す |
| T7 AC7 | 不正な日付とページ、全商品・全期間を受ける | Rust | `test_list_stock_history_req303_rejects_invalid_date_page_and_unbounded_query` | 検査を `list_movements` の側にだけ残す、空白だけの検索語を語と数える |
| T8 AC5 | 期間の端の日が抜ける | Rust | `test_list_stock_history_req303_date_range_includes_both_ends` | 終わりの日の比べ方を `<` にする |
| T9 D-061・D-064 | wire の値がずれる、知らない分類の名を受ける | Rust | `test_request_response_enum_wire_roundtrip_req202_req203_req204_req401_req502` と `test_request_enum_invalid_literals_are_rejected_req202_req203_req204_req303_req401_req502` に `StockHistoryGroup` を足す | 値を 1 つ改名する、`Sold` に別名 `invalid` を付ける |
| T10 AC7 | 長い検索語を DB の障害として返す | Rust | `test_list_stock_history_req303_keyword_length_limit` | 長さの検査を外す、文字の数で数える、上限を 1 ずらす |

red を見る注入は T2・T3・T5・T6・T8・T9・T10 で行う。T2 には、変動の 7 つの種別、在庫が増えた `sale_auto`、登録したときの数、棚卸しの明細を持つ計数と持たない計数を 1 件ずつ入れる。種類と ID ごとに期待する分類を書き、全部を読んだ結果と、分類で絞った結果の両方を照らす。
