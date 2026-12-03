# Plan Packet: 返品・交換の「レジで読んで戻したか」を明細ごとに問う（関門 14 の残り）

起票: 2026-12-02（起点 `1167f1d2`）。出所は D-148 の Guarantee range と Revisit（「交換で片方だけをレジで読んだ組は記録ごとの 1 問では表せない」、TD-575 の Q4・TD-779 の 7 の続き）、店の答え（repo 外の回答台帳 TD-1013〈Q-115〉: 交換で片方だけをレジで読む打ち方は「ある」。レジに立つ人によって打ち方が違う）、owner の決定（TD-1016、2026-12-02: 明細ごとに問う lane を PLU を書く前に足す。関門 14 の前提。TD-772）と、問いの形の owner の決定（TD-1020: 明細の各行に「読んだ／読んでいない」、既定なし、答えていない行があれば保存できない。TD-1021: 答えは 2 つのまま、問いの近くに確かめ方の案内を文で置く。どちらも 2026-12-02）。前の lane は PR #227（packet `docs/plans/2026-11-02-return-register-processed.md`、D-148）。設計正本の修正（S1）と実装は計画の固定の後。新しい決定の番号は D-182 を予約する（main の最大は D-179。並走の #316 が D-178、#322 が D-180、#323 が D-181 を予約）。Plans の関門 14 の行は #323 が直すので、この lane は触らない。関門 14 の残り（明細ごとの問い）はこの lane の merge で外す（#323 の merge の後に、この lane の同期で合わせる）。

## Workflow State

- Risk: R3
- Plan Commit: 2f39a7c053bfe3f57e9166ab2644317d020c35e9
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「DB・Tauri command の DTO・状態を持つ画面・operator の業務の流れ、migration」に当たる: `return_items` に列を足し `return_records` の列を除く migration、command `create_return` の入力（`ReturnItemInput`）と出力（`ReturnCreateResult`）・`list_returns`・`get_return_record` の出力の形、返品・交換の画面の form の状態（明細ごとの既定の無い必須の選択）と保存の流れを変える。R4 にしない理由は 2 つ: 除く列の値は保存の後の在庫の判定に効かない履歴だけ（在庫の判定は保存の時に済み、取消〈D-163〉も読まない。値は同じ TX で明細へ写す）。表を作り直さず（SQLite の `DROP COLUMN`、S2）、movement・在庫の行を書き換えず、FK の親の行の id と値を変えない。

## Goal

Goal Invariant:

### 最小完了条件

- 返品・交換の画面で、明細の行ごとに「レジでバーコードを読んだか」を選ぶ。どの行にも既定の選択は無く、選んでいない行が 1 つでもあれば保存できず、その行の近くに知らせが出る（TD-1020）。
- 交換で戻る品と渡す品の片方だけをレジで読んだとき、読んだ行の在庫連動の商品は Z004 の取込みに任せ（この保存で動かさない）、読んでいない行はこの保存で動かす。
- 「読んだ」を選んだ行でも、Z004 の取込みが在庫を動かさない商品の行はこの保存で動かす（D-148 の (2) のまま。判定は Z004 の確定と同じ 1 つの関数 `z004_moves_stock`）。
- 保存結果・記録の詳細で、明細の行ごとに選んだ答えと「この保存で反映」「取込みで反映」が文言で読める（冪等の再送も同じ。詳細は有効な記録だけで、取消済みの記録は既存の取消の表示）。同じ商品を戻りと渡しの両方に持つ交換でも、行ごとに正しく読める。
- 入れる人がレジで打った人と違い、どの品を読んだか分からないとき、問いの近くの案内で確かめ方（レジを打った人に聞く、その日の締めの後にレシートの控えの画面で、その取引の行が商品名か部門名かを見る）と、選び違えたときの直し方（記録の取消と入れ直し、D-163）が読める。案内は文だけで、画面を離れる link は置かない（TD-1021）。

### 失敗定義

- 答えていない行があるのに保存でき、どちらかの意味で記録される。
- 記録ごとの 1 問が残り、交換の片方だけを読んだ組が表せない（行の答えと別に記録の答えがあり、両方が在庫の判定に効く）。
- 行の答えと在庫の判定が別々の式になり、Z004 の確定（`recheck_matches`）と返品・交換の判定が食い違いうる。
- 同じ商品の戻り（読んだ）と渡し（読んでいない）を持つ交換で、保存結果・詳細の行の文言が実際の在庫の動きと食い違う（今の `stock_applied_product_codes` は商品コードだけで、2 行を見分けない）。
- 方向を変えた行（合算した行を含む）が、前の方向の答えのまま保存される。
- migration で既存の記録の答えが失われる、明細へ写した値が元の記録の値（旧版の `bool` の規則で 0・1 に直した値）と違う、または 0・1 の外の旧い整数で migration が止まる。
- 在庫が動いたのに在庫系の画面の cache が古いまま残る（D-052 C5）。

### 非目的

- EJ（レシートの控え）から答えの既定を作る・答えを自動で確かめる（Design Readiness の「EJ で明細ごとに分かるか」の調べで、今の EJ の形では作れないと分かった）。
- 記録の編集・明細ごとの取消（D-163 (4) のまま。取消は記録の全体だけで、movement を無効にする形は変えない）。
- 「分からない」の 3 つ目の答えと、答えを後で埋める下書きの保存（owner が選ばなかった。TD-1021）。
- Z004 の取込みの在庫連動の条件そのもの（`z004_moves_stock` の中身、D-166 の JAN-8）を変える。
- `normalize_jan` の全桁ゼロの検査の順（backlog の残りの項目。この lane の外）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

形（D-148 の記録ごとの 1 問を、行ごとの 1 問で置き換える。条件を継ぎ足して両方を残さない）:

- 答えの置き場は明細の 1 か所（`return_items.register_processed`、wire は `ReturnItemInput.register_processed`）。記録（header）の `register_processed` は DB・wire・画面から除く。BIZ の行の判定は今の `applies_stock_on_save(conn, register_processed, product_code)` の引数を行の値に替えるだけで、`z004_moves_stock` を通る 1 か所のまま（D-147 の 4）。
- 明細の一意性（UI-03-D11 の `product_code + direction`）を BIZ でも検査する（generated command は画面の外からも呼べる。D6・D12 と同じ扱い）。結果の行の鍵がこの組で一意になる。
- 結果の「この保存で反映」の列を、商品コードの列から行の鍵（`product_code` と `direction`）の列に替える。冪等の再送は今のとおり記録の movement から作り、`direction` は movement の数量の符号（正 = `in`、負 = `out`）から決める。
- 取消（D-163）は記録の movement を無効にするだけで答えを読まないので変えない。

S1 設計正本（計画の固定の後、実装より前の commit）:

- `docs/decision-log.md`: D-182（末尾。上の形と owner の決定〈TD-1020・TD-1021〉、Alternatives、Guarantee range、Compatibility）。Compatibility に「明細を持たない旧い記録の `register_processed` は写す先が無く、migration で消える（在庫の判定に効かない履歴で、導入の前）」の 1 文。D-148 に `- Superseded in part by: D-182（(1) の記録ごとの問い・(3) の結果の列の形）` の行を足す（本文は書き換えない）。
- `docs/function-design/63-ui-return-exchange.md`: UI-03-D25（行ごとの問い・既定なし・行の近くの知らせ・結果と一覧と詳細の表示・確かめ方の案内）を足し、D23 の行に置き換えの注記。§63.3（form state: `registerProcessed` を行へ）・§63.4（payload）・§63.5・§63.6・§63.9・§63.10。
- `docs/function-design/31-biz-inventory-service.md` §12.4: 構造体（`ReturnItemInput.register_processed`、`ReturnCreateResult.stock_applied_lines`）、手順 1・2（一意性の検査）・3（fingerprint）・6（行の値で判定）、設計判断の段。
- `docs/function-design/22-mnt-migration.md`: 次の節（今の main では §27・MNT-03-D28。版の番号と節は §21 の規則で、#316 と先に merge する側が小さい番号を取る）。§3.1 のモジュール構成に新しい版の行（main で欠けている v16〈§24〉の行も同じ所で足す）。回復の段（backlog の「v8 より後の migration を足す lane の義務」）。
- `docs/db-design/transaction-tables.md` の `return_records`・`return_items`、`docs/function-design/21-io-inventory-repo.md` §10.3、`docs/function-design/44-cmd-inventory.md` の create_return・list_returns・get_return_record。
- D-148 の Compatibility が列挙した文書のうち、記録ごとの答え（「記録の値」「レジでの戻し方」の列）を書く所: 実装の PR で `rg -n 'register_processed|レジでの戻し方|バーコードで戻した|バーコードなし|stock_applied_product_codes' docs src src-tauri/src` を引き、当たった所を全部 D-182 に合わせる（archive・research・merge 済みの packet と、時点を宣言した図〈`docs/inventory_system_erd.html`、schema v12 の時点〉は時点の記録で直さない）。

S2 migration（`src-tauri/src/db/schema_v<N>.rs` を足し、`db/mod.rs`・`migration.rs` の `use` と `migrations()` に登録。`MigrationKind::Sql`、1 つの TX）:

1. `ALTER TABLE return_items ADD COLUMN register_processed INTEGER NOT NULL DEFAULT 0 CHECK (register_processed IN (0, 1))`（既定は SQLite が NOT NULL の列を足すのに要るだけで、BIZ は常に値を書く。BIZ が書き忘れたときに在庫を動かす向き〈画面で「この保存で反映」と名指される〉に倒すため 0）。
2. `UPDATE return_items SET register_processed = (SELECT CASE WHEN r.register_processed != 0 THEN 1 ELSE 0 END FROM return_records r WHERE r.id = return_items.return_record_id)`（旧列は `BOOLEAN NOT NULL` で 0・1 の外の整数も入りうる。旧版が rusqlite の `bool` で読む規則〈0 は偽、0 でない整数は負の値も真〉と同じに 0・1 へ直し、新しい CHECK で migration が止まって起動が止まる道を塞ぐ。今の画面から 0・1 の外の値が入る経路は無い）。
3. `ALTER TABLE return_records DROP COLUMN register_processed`（列は index・制約・view・trigger に使われていない。bundled の SQLite〈`libsqlite3-sys 0.28.0`、`src-tauri/Cargo.lock`〉は 3.45.0 で、`DROP COLUMN` が v17 相当の表で通ることは計画の review round 1 の 2 本の reviewer が、`CASE` を含むこの 3 文が旧い値 `2`・`-1` を 1 に直して通ることは closure round 2 の reviewer が（`2` は 2 本とも、`-1` は Codex）、隔離した crate で実測した。表は作り直さない）。

S3 IO（`src-tauri/src/db/return_repo.rs`）: `NewReturnRecord` から `register_processed` を除き、`NewReturnItem` に足す。`ReturnRecordSummary`・`ReturnRecordDetail` から除き、`ReturnRecordDetailItem` に `register_processed: bool` を足す。`disposal_repo.rs` の test の `INSERT INTO return_records (... register_processed ...)`（832・1205 行）を新しい形に直す。

S4 BIZ（`src-tauri/src/biz/inventory_service/returns.rs`）:

- `ReturnCreateRequest` から `register_processed` を除き、`ReturnItemInput` に `register_processed: bool` を足す。
- `validate_return_request_shape` に、同じ `product_code + direction` の明細が 2 つ以上あれば `ValidationFailed`（UI-03-D11 の不変条件の最終防御）。
- `compute_return_fingerprint`: header は `"{return_type}|{return_date}"`、明細は `"{product_code}|{quantity}|{direction}|{register_processed}"`。
- 明細の loop は `applies_stock_on_save(&tx, item.register_processed, &item.product_code)`。`insert_return_item` に行の値を渡す。
- `ReturnCreateResult.stock_applied_product_codes` を `stock_applied_lines: Vec<ReturnLineKey>`（`ReturnLineKey { product_code: String, direction: ReturnDirection }`、`product_code`・`direction` の昇順、重複なし）に替える。`replay_result` は movement の `quantity` の符号から `direction` を決める。
- 操作ログの `detail_json` の `register_processed` の key を除く（答えは `return_items` が持つ）。
- 呼出し側の test の request の形（`common.rs` 466 行付近、`invariants.rs` 38 行、`cancel.rs` 264 行付近、`csv_import_service/tests/cross_feature_tests.rs` 158〜170 行）を行の値に直す。`cross_feature_tests.rs` の model の「在庫を動かさない」は行の値と `z004_moves_stock` に従わせる。

S5 CMD と生成物: `src-tauri/src/cmd/return_cmd.rs` は素通しのまま（変えない）。`src/lib/bindings.ts`（`cargo run --bin generate_bindings`）、`docs/function-design/90-traceability.md`（`cargo run --bin generate_traceability`。手で直さない）。

S6 UI（`src/features/return-exchange/`）:

- `types.ts`: `ReturnExchangeFormValues.registerProcessed` を除き、`ReturnExchangeRow.registerProcessed: boolean | null`（`null` = 未選択）。form の error に行ごとの答えの error（数量の error と別の map）。
- `lib/return-exchange-row-utils.ts`: 新しい行は `registerProcessed: null`。同じ `product_code + direction` の再追加（数量 +1）は行の答えを保つ。方向を変えた行は、移るだけでも、移った先の行と数量を合算しても、`changeReturnRowDirection` の中で `registerProcessed: null` に戻す（答えは方向ごとの問いで、黙って片方の答えを引き継がない。D-127）。行の方向の選択と、種別の「交換 → 返品」（渡しの行を全部戻りへ移す）の 2 つの入口はどちらもこの helper を通るので、直すのはこの 1 か所。戻した行は答えるまで保存で止まる（下の request の検査）。
- `lib/return-exchange-request.ts`: 行の値が `null` の行ごとに `レジで読んだかを選んでください` を出して request を作らない。signature と payload の明細に `register_processed`。
- `ReturnExchangePage.tsx`: header の「レジでの戻し方」の欄を除き、明細表に列「レジで読んだか」（行ごとに「読んだ」「読んでいない」の 2 つの選択肢、既定なし。TD-1020。文言は S1 の UI-03-D25 で書く）を足す。選択肢の group の accessible name に商品名を入れる。表の上に 2 つの答えの説明（D23 の説明文を行の答えの言い方に直したもの）と、分からないときの確かめ方の案内（TD-1021: レジを打った人に聞く・締めの後にレシートの控えの画面で行が商品名か部門名かを見る・選び違えたら記録を取り消して入れ直す。文だけで link は置かない）。保存結果の行の文言は `stock_applied_lines` に行の鍵（`productCode` と `direction`）が入るかで決め、行ごとの答えも出す。dirty の判定に行の答えを含める（行が在れば既に dirty）。最近の一覧の「レジでの戻し方」の列を除く（記録に 1 つの値が無くなる。行の答えは詳細で読む）。invalidation は `invalidationContract.returnExchange(result.stock_applied_lines.length > 0)`（`invalidation-contract.ts` と oracle は変えない）。
- `src/features/inventory-records/ReturnRecordDetailPage.tsx`: header の「レジでの戻し方」を除き、明細表に行の答えの列と反映の列を足す（今の「関連する在庫変動」の表〈`MovementTable`〉は商品名も商品コードも出さないので、行ごとの反映はそこでは読めない）。反映の列は取得済みの `detail.movements`（`is_voided = 0` だけ）から決め、DB の列・商品の設定の再判定は足さない。有効な記録では、行と `product_code` が同じで数量の符号が方向に合う（戻りは正、渡しは負）movement があれば「この保存で反映」、無ければ答えが「読んだ」の行は「取込みで反映」。答えが「読んでいない」の行に対応が付かない（movement が無い、または符号が合わない）のは保存の契約では起きない食い違いなので、「取込みで反映」と言わず「この記録の在庫変動が見つかりません（商品別の在庫変動履歴で確かめてください）」と出す。数量の値・単位は比べず符号だけを見る（0 は要求の検査で拒むので movement に無く、来ても対応なし）。取消済みの記録は movement が全部無効で空になるので反映の列は「—」とし、既存の取消の表示（状態の badge・取消の知らせ・`CANCELED_MOVEMENTS_EMPTY_DESCRIPTION`）に任せる。有効な記録で movement が 0 件のときの説明文は答えに依らない言い方に（例「この記録の保存で動いた在庫はありません。明細ごとの反映は明細の表で読めます」。「戻ります」と言わない）。対応は画面の中の純粋な計算で、追加の読取りは無く、詳細の読取りの失敗は今の `RecordDetailError` のまま。文言は S1 の UI-03-D25。

直す既存 test（理由: 契約が D-182 で変わった所だけ。弱めない）: `returns.rs` の `register_processed` を使う test 全部（request の形を行へ。在庫量・件数・拒否の期待は維持し、旧い結果の列〈商品コードの `Vec<String>`〉を比べる期待値は商品コードと方向の組〈`ReturnLineKey`〉に移す）。ほかに assert を変える 3 本: `test_return_fingerprint_fixed_value_req202`（fingerprint の形が D-182 (5) で変わるので、固定値を新しい形の値に替える）、`test_create_return_req202_rejects_invalid_replay_before_idempotency_return`（test の中で fingerprint の header と明細の文字列を組み立て、`NewReturnRecord` に記録の値を渡すので、新しい形〈header から答えを除き、明細に行の答え〉に替える。拒む期待は変えない）、`test_create_return_req202_operation_log_record_contract`（`detail_json` の `register_processed` を `false` と比べる assert を、key が無いことの assert に替える。S4 で key を除く）。ほかに直す test: `return_repo.rs` の test（380〜580 行の `register_processed`）、`ReturnExchangePage.test.tsx`（header の radio の test を行の選択に、`stock_applied_product_codes` の resolve 値を `stock_applied_lines` に。保存する test は全部、行の答えを選ぶ操作を足す。どの test が当たるかは実装の時に `createReturn` の呼出しを見る test を全部見て決め、PR に数を書く）、`ReturnExchangePage.stale-search.test.tsx`・`.suggest.test.tsx`・`.unsaved-guard.test.tsx`（resolve 値の形と、保存の前の選択）、`return-exchange-request.test.ts`、`return-exchange-row-utils.test.ts`、`src/lib/request-helpers.test.ts`、`src/features/inventory-records/OtherRecordDetailPages.test.tsx`・`RecordCancel.test.tsx`（詳細の fixture の形と文言）。新しい文言と既存の matcher の衝突は実装の時に `rg -F` で確かめ、PR に書く。

型・JSON・関数の形を変える所:

| 対象 | 作る所 | 読む所 | test の fixture / 呼び方 |
|---|---|---|---|
| `ReturnItemInput.register_processed`（`ReturnCreateRequest` から移す） | `return-exchange-request.ts` | `returns.rs` の `create_return` | `returns.rs` の test、`cross_feature_tests.rs`、`common.rs`・`invariants.rs`・`cancel.rs` の test、`return-exchange-request.test.ts`、`request-helpers.test.ts` |
| `ReturnCreateResult.stock_applied_lines`（`stock_applied_product_codes` を替える） | `returns.rs`（新規・再送 2 か所） | `ReturnExchangePage.tsx`（結果の行・invalidation） | `returns.rs` の test、`ReturnExchangePage*.test.tsx` の resolve 値 |
| `return_items.register_processed`（`return_records` から移す） | migration・`insert_return_item` | `get_return_record_detail` | migration の test、`return_repo.rs`・`disposal_repo.rs` の test |
| `ReturnRecordDetailItem.register_processed`、`ReturnRecordSummary`・`ReturnRecordDetail` から除く | `return_repo.rs` | `ReturnRecordDetailPage.tsx`、`ReturnExchangePage.tsx`（一覧） | `OtherRecordDetailPages.test.tsx`、`RecordCancel.test.tsx`、`ReturnExchangePage.test.tsx` |
| `ReturnExchangeRow.registerProcessed` | `return-exchange-row-utils.ts`・`ReturnExchangePage.tsx` | `return-exchange-request.ts`、dirty の判定 | `return-exchange-row-utils.test.ts`、`return-exchange-request.test.ts`、`ReturnExchangePage.test.tsx` |

他の lane との重なり（2026-12-02、`gh pr list` と発注書の表）: #316 は migration を足す（版の番号は先に merge する側が小さい番号を取り、後の側が file 名・登録・22 の節と ID を取り直す。22 §21）。#316・#323 は decision-log に追記する（末尾の追記の衝突だけ）。#323 は Plans の関門 14 の行を直す（この lane は Plans を触らない）。#326 は重ならない。版の番号を取り合うので、L3 の DB は 22 §21 の「版の番号の取り直しと開発・試験 DB」に従う（L3 の前提）。

## Acceptance Criteria

- AC1（BIZ の行の判定）: 行の `register_processed=false` の明細は全部 movement を作る。`true` の明細は、`z004_moves_stock` が true の商品では movement を作らず、それ以外の商品では作る。同じ記録の中で行ごとに分かれる（B1〜B4 が PASS）。
- AC2（1 か所の判定）: `rg -n "z004_moves_stock" src-tauri/src` で定義 1 と呼出し 2（`commit.rs`・`returns.rs`）が今のまま。`returns.rs` に記録の `register_processed` を読む所が無い（`rg -n "req\.register_processed" src-tauri/src` が 0 件）。既存の Z004 の commit の test（`src-tauri/src/biz/csv_import_service/tests/`）が全部 PASS。
- AC3（一意性と結果の行の鍵）: 同じ `product_code + direction` の明細が 2 つの要求を `ValidationFailed` で拒む（B5）。`stock_applied_lines` が新規と冪等の再送の 2 経路で同じ内容（B6）。
- AC4（migration）: 空の DB と、記録の値が 0・1・0 と 1 の外の整数（`2`・`-1`）の記録（明細つき）を持つ直前の版の DB の両方で migration が成功し、明細の `register_processed` が元の記録の値を旧版の `bool` の規則で直した値（0 は 0、それ以外は 1）で、記録・明細・movement の行数と他の列の値が変わらず、`return_records` に `register_processed` の列が無い（M1）。
- AC5（画面）: 新しい行は「読んだ」「読んでいない」のどちらも選ばれていない（TD-1020）。選んでいない行があると保存で `createReturn` を呼ばず、その行の近くに `レジで読んだかを選んでください` が出る（ページ先頭へスクロールしない）。選んだ値が request の行の `register_processed` になる。同じ商品の再追加で答えが保たれる（U1〜U4）。行の方向の選択と種別の「交換 → 返品」で方向が変わった行は、合算の有無によらず未選択に戻り、答えるまで保存で止まる（U2・U9）。問いの近くに確かめ方の案内が文であり、画面を離れる link が無い（U8、TD-1021）。
- AC6（結果・一覧・詳細）: 保存結果の行の文言が `stock_applied_lines` の行の鍵に従い、同じ商品の戻りと渡しで別々に読める（U5）。最近の一覧に記録ごとの答えの列が無く、詳細の明細に行の答えと、有効な記録では movement の商品コードと符号から決めた反映の文言が出る（対応が付かない行と取消済みの記録を含む。U6）。invalidation が `stock_applied_lines` の空・非空に従って `d052InvalidationOracle.returnExchange` と一致する（U7）。
- AC7: `bash scripts/doc-consistency-check.sh` と `--target plan docs/plans/2026-12-02-return-exchange-per-line.md` が ERROR なし、`bash scripts/check-workflow-git.sh` が通る。Rust・frontend・bindings・traceability の gate は `docs/DEV_WORKFLOW.md` Verification Gates のとおり。

## Design Readiness

- 引用する設計正本（節まで）: D-148（Decision (1)〜(4)・Guarantee range・Revisit）、63 UI-03-D11・D12・D13・D15・D17・D23・D24 と §63.3〜§63.6・§63.9、31 §12.4、32 の冒頭（確定の TX の取り直しと共有 JAN）、D-163（(1)・(4)）と 31 §12.6c、22 §21・§25・§26、`docs/db-design/transaction-tables.md` の `return_records`・`return_items`、21 §10.3、44 の create_return・get_return_record、D-052 C5、29-io-ej-parser.md IO-08.6・IO-08.9、80 §80.0・§80.4・§80.8、37 §37.11、25 §12.4（PLU の名称）。
- 必要な設計成果物: S1 の正本を updated in this PR（計画の固定の後、実装より前の commit）。新しい決定は D-182（予約）。
- plan にしかない durable な判断の昇格先: 答えの置き場・一意性の検査・結果の行の鍵・migration の写しと列の除去・fingerprint の形は D-182 と 31 §12.4・22、画面の形と文言・確かめ方の案内は 63 UI-03-D25、EJ の調べの結論と owner が選ばなかった形（記録の問いを 3 択にして「品ごと」のときだけ行に問う、交換を戻り・渡しの側ごとの 2 問にする、「分からない」の答えで後から埋める、分からない行を「読んでいない」に寄せる。TD-1020・TD-1021）は D-182 の Alternatives。
- EJ で明細ごとに「読んだか」が分かるかの調べ（未調べの点。owner に「その lane の計画で確かめる」と伝えた点）:
  - 結論: 今の EJ からは、答えの既定も自動の確かめも作れない。人が目で見て確かめる手がかりには使える（TD-1021 の案内）。
  - 理由 1（行に商品の印が無い）: EJ の明細の復元は印字名称・数量・単価・金額だけを持ち（29-io-ej-parser.md の型定義の `EjItem`、IO-08.6）、商品コード・JAN・PLU の番号を持たない（project-memory の `.000` の行「EJ の区間の行に商品コードは無い」）。バーコードで読んだ行は PLU の名称（アプリが書き出す商品名の加工の値、16 バイトで切る。25 §12.4）、部門キーの行は部門名が印字される見込みで、人なら見分けられることが多いが、印字名称から商品への同定と部門名との衝突はどの層も持たない（IO-08.9 の表、37 §37.11 は明細を商品へ同定しない）。切り詰めた名称・部門名と同じ名称の商品では機械で見分けられない。PLU を書いた後の実物の EJ で、読んだ行と部門キーの行の印字の違いは未観測（合成の fixture は実物の形の写しなので、未観測の差を確かめる材料にならない。今の店は全部の商品を部門キーで売る〈PLU-24〉）。
  - 理由 2（記録と結べない）: 返品・交換の記録は EJ の記録の番号を持たず、どのレシートの取引かを結ぶ欄が無い。結ぶ欄を足しても、入れる人がその番号を探して打つ手間が増える（「使い手に押しつけない」に反する）。
  - 理由 3（時点）: 該当の控えが取り込まれるまでは参照できない（取込みは締めの一括と手選択の経路がある。37 §37.11、55 UI-07-D17）。
  - 理由 4（差額・欠けた行）: 差額の印字や商品行の欠落だけでは、対象商品も読取りの有無も特定できない（差額だけの交換、TD-225。IO-08.6）。
  - 使える条件: (i) 人が目で見る手がかりとしてなら今でも使える: レシートの控えの画面（UI-09c）でその日の控えを開くと、種類の label「返品」（返品モード）か、取引の中の `戻` の印の行と、その行の印字名称（商品名か部門名か）が読める（80 §80.4、IO-08.6 の戻の明細）。(ii) 自動の既定・確かめに使うには、EJ の明細の行に PLU の番号か JAN が出る（レジの設定で印字できるかは未確認、店・機器の事実）か、PLU の名称が商品ごとに一意で部門名と衝突しないことを書出しの時に保証し、かつ記録と EJ の取引を結ぶ手段が要る。どれも今の正本に無く、この lane の非目的。
- 前提・制約と延期した design gap: 行ごとの答えの文言と表の列の置き方の最終形は S1（UI-03-D25）。fingerprint の形を変えるので、版を上げる前に保存した記録と同じ冪等キーで版の後に再送すると、再送ではなく `IdempotencyConflict` になる（キーは保存の試行ごとに作り、導入の前なので受け入れる。D-182 の Guarantee range に書く）。
- 絶対保証（cannot happen / always happens）の例外と抜け道: 「読んだ行の在庫連動の商品は Z004 で必ず戻る」とは言わない（D-148 の Guarantee range のまま: 保存と確定の間の設定の変更、取込み忘れ、選び違え）。「1 つの行の答えは 1 つの値だけ」は DB の NOT NULL・CHECK と BIZ の一意性の検査で保つ。migration の「写した値 = 元の記録の値を旧版の `bool` の規則で 0・1 に直した値」は同じ TX の UPDATE で保ち、M1 で確かめる。
- 判定: ready（owner の決定は済み〈TD-1020・TD-1021〉。計画の review に出せる。設計正本は計画の固定の後の S1 で書く）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-182 (1)・UI-03-D25（行ごとの問いと既定なし、TD-1020。D-148 (1)・UI-03-D23 の問いを置き換える） | 63 UI-03-D25（S1）、D-182 | S6 types.ts・row-utils・request・ReturnExchangePage.tsx | U1〜U4・U9 | L3-1・L3-2 |
| D-182 (2)（行の値で判定し、`z004_moves_stock` の 1 か所を通す。D-148 (2) を引き継ぐ） | 31 §12.4、32 の冒頭 | S4 returns.rs | B1〜B4、既存の Z004 commit の test | L3-3 |
| D-182 (3)（明細の一意性の BIZ の検査。UI-03-D11 の最終防御） | 31 §12.4 手順 2、63 UI-03-D11 | S4 returns.rs | B5、既存の row-utils の test | 非対象（画面は既に行をまとめる） |
| D-182 (4)（結果の行の鍵と再送。D-148 (3) の列の形を置き換える） | 31 §12.4、63 UI-03-D15・D25 | S4 returns.rs・S5 bindings・S6 ReturnExchangePage.tsx | B6・U5 | L3-3 |
| D-182 (5)（fingerprint の形） | 31 §12.4 手順 3、63 UI-03-D13 | S4 returns.rs | B7 | 非対象 |
| MNT-03-D28（仮の ID。答えの写しと列の除去の migration） | 22 の次の節（S1）、transaction-tables | S2 の migration の file（版の番号は 22 §21 の規則）・migration.rs | M1、§21 の連番の test | 非対象（画面に出ない） |
| 21 §10.3（返品の明細の読み書き） | 21 §10.3、44 | S3 return_repo.rs | `return_repo.rs` の既存の test（形を直す）、U6 | L3-4 |
| D-052 C5・UI-03-D17（invalidation の条件） | 63 UI-03-D17、D-052 C5 | S6 ReturnExchangePage.tsx（引数の出どころだけ） | U7、`invalidation-contract.meta.test.ts` | 非対象 |
| UI-03-D25（確かめ方の案内。TD-1021） | 63 UI-03-D25（S1） | S6 ReturnExchangePage.tsx | U8 | L3-1 |
| D-163（取消は記録の movement を無効にする） | 31 §12.6c | 変えない（答えを読まない） | `cancel.rs` の既存の test（request の形だけ直す） | L3-4 |
| UI-03-D24（form lock と検索の世代） | 63 UI-03-D24 | 変えない | `ReturnExchangePage.stale-search.test.tsx`（resolve 値の形と保存の前の選択だけ直す） | 非対象 |

隣の契約の sweep（除外の理由）: UI-03-D5（画像の retry）・D14（保存中の disabled。行の選択も form の入力として同じく disabled になる）・D22（returnTo）は振舞いを変えない（既存の test が PASS すること）。D-118 の在庫の窓（業務日）は `apply_stock_change` の呼び方を変えないので触らない。手動販売・入庫・廃棄・振替の経路は触らない。EJ の取込みと控えの画面（UI-09c）は読むだけで変えない。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-182 (2) | 交換で戻りを読み・渡しを読まない組で、行ごとに分かれない | unit（Rust） | B1 `test_create_return_req202_exchange_per_line_register_processed`（在庫連動・13 桁の JAN の商品 A を戻り〈読んだ〉、在庫連動の商品 B を渡し〈読んでいない〉→ A は movement なし、B は -1、`stock_applied_lines` は B の out だけ） | 記録の 1 つの値で判定する、行の値を取り違える |
| D-182 (2) | 読んだ行で Z004 が戻さない商品が動かない | unit | B2 `test_create_return_req202_per_line_read_non_z004_moves_stock`（JAN 無し・`pos_stock_sync=false`・共有 JAN・JAN-8 でない形の商品を読んだ行で → 全部動く） | 行の値だけで判定し `z004_moves_stock` を通さない |
| D-182 (2) | 読んでいない行で Z004 が動かす商品が動かない | unit | B3 `test_create_return_req202_per_line_not_read_moves_every_line` | false の行でも `z004_moves_stock` を見る |
| D-182 (2) | 同じ商品の戻り（読んだ）と渡し（読んでいない） | unit | B4 `test_create_return_req202_same_product_in_read_out_not_read`（→ out の movement だけ、`stock_applied_lines` に `(code, out)` だけ） | 結果を商品コードで作る、符号を落とす |
| D-182 (3) | 同じ `product_code + direction` の 2 行を受けて結果の鍵が曖昧になる | unit | B5 `test_create_return_req202_rejects_duplicate_product_direction`（答えが同じ 2 行・違う 2 行の両方で `ValidationFailed`、record も movement も作らない。戻りと渡しの同じ商品は受ける） | 一意性の検査を外す、`direction` を鍵に入れない |
| D-182 (4) | 再送で行の鍵が空・違う | unit | B6 `test_create_return_req202_replay_returns_stock_applied_lines`（TX の前の一致）・`test_create_return_req202_duplicate_key_replay_returns_stock_applied_lines`（`DuplicateKey` の後。PR #227 の B6 と同じ作り） | 再送の経路で列を作らない、符号から `direction` を決めない |
| D-182 (5) | 行の答えだけを変えた再送を同じ要求として受ける | unit | B7 `test_create_return_req202_fingerprint_includes_line_register_processed`（同じ key で 1 行の答えだけを変える → `IdempotencyConflict`） | fingerprint の明細に答えを入れない |
| MNT-03-D28 | 写しの欠け・値の違い・列が残る・0 と 1 の外の旧い整数で止まる | unit（migration） | M1 `migration_v<N>_moves_register_processed_to_items`（空の DB と、記録の値 0・1・2・-1 の記録と明細を持つ直前の版の DB。明細の値は 0 → 0、1・2・-1 → 1、他の列と行数は不変、`return_records` に列が無い、明細の列は 0・1 を受け 2・NULL を拒む） | UPDATE を外す、値を直さずに写す、列を除かない、CHECK を外す |
| D-182 (2)（1 か所） | Z004 の確定の判定が変わる | unit | 既存の `test_z004_moves_stock_req401_*` と commit の test | `z004_moves_stock` の中身を変える |
| UI-03-D25 | 既定が残る、選ばずに保存できる | unit（TS） | U1 `return-exchange-request.test.ts`: `null` の行ごとに行の error・request なし | `null` を true/false に寄せる |
| UI-03-D25 | 新しい行に既定が入る、再追加で答えが消える、方向を変えた行に前の答えが残る | unit（TS） | U2 `return-exchange-row-utils.test.ts`: 新しい行は `null`、同じ商品 + 方向の再追加で数量 +1 と答えの保持。`changeReturnRowDirection` で移るだけの行と、移った先と合算した行（先の答えが「読んだ」、元が「読んでいない」の組と逆の組）の答えが `null`、合算の数量は今のまま、他の行の答えは変わらない | 方向の変更・合算で元か先の答えを引き継ぐ |
| UI-03-D25 | 方向の変更の後に前の答えのまま保存される | component | U9 `ReturnExchangePage.test.tsx`: (a) 交換で A の戻り〈読んだ〉・A の渡し〈読んでいない〉・B の渡し〈読んだ〉から、A の渡しの行の方向を戻りへ変える → 合算の行が未選択、B の答えは残る、保存で `createReturn` 未呼出し・合算の行の近くに文言。A を答え直すと保存でき、request の行の `register_processed` が A は答え直した値、B は元の値。(b) 交換で A の渡しと B の渡しを答えてから種別を返品へ変える → 全部の行が未選択、保存で止まる。答えると保存できる | 入口の片方だけを直す、画面の側で答えを引き継ぐ |
| UI-03-D25 | 選ばずに保存で command が呼ばれる、error が行の近くに出ない | component | U3 `ReturnExchangePage.test.tsx`: 2 行のうち 1 行だけ選んで保存 → `createReturn` 未呼出し、未選択の行の近くに文言、スクロールしない。選ぶと消える | 初期値を入れる、validation を外す |
| UI-03-D25 | 選んだ値と request が食い違う | component | U4: 交換の 2 行で別々に選ぶ → request の行の `register_processed` が行ごとに一致。選択の group の accessible name に商品名 | 行の取り違え |
| UI-03-D25・D15 | 結果の行の文言が実際の動きと食い違う | component | U5: 同じ商品の戻りと渡しの 2 行で、`stock_applied_lines` に out だけ → 渡しの行が `この保存で反映`、戻りの行が `取込みで反映`。`idempotent_replay` でも同じ | 商品コードだけで文言を作る |
| 21 §10.3・UI-03-D25 | 一覧と詳細に記録ごとの答えが残る、行の答えが出ない | component | U6: 最近の一覧に「レジでの戻し方」の列が無い。`OtherRecordDetailPages.test.tsx` の返品の詳細で、有効な交換の記録（A の戻り〈読んだ〉に movement なし、A の渡し〈読んでいない〉に負の movement、C の戻り〈読んだ〉に正の movement）→ 行ごとに答えと「取込みで反映」「この保存で反映」「この保存で反映」。対応が付かない case 1 つ（B の渡し〈読んでいない〉に、B の正の movement だけがある〈符号が合わない〉）→ B の行が「この記録の在庫変動が見つかりません…」で「取込みで反映」と出ない。取消済みの記録 → 反映の列が「—」と既存の取消の表示。有効で movement 0 件の説明文 | 表示を直し忘れる、商品コードだけで対応させ符号を見ない、取消済みを「取込みで反映」と読む |
| D-052 C5 | 在庫が動いたのに invalidate しない | component | U7: `stock_applied_lines` の非空 → `d052InvalidationOracle.returnExchange(true)`、空 → `(false)` と完全一致（mutation の注入: 引数を行の答えの有無に替えると red） | 条件を行の答えから作る |
| UI-03-D25（TD-1021） | 分からないときの確かめ方が画面に無い、案内から画面を離れる | component | U8: 問いの近くに案内の文（レジを打った人に聞く・レシートの控えの画面で見る・取り消して入れ直す。文言は S1）があり、案内の中に link・画面を移るボタンが無い | 案内を外す、控えの画面への link を置く |

状態の遷移: initial（行なし）→ 行の追加（未選択）→ 行ごとの選択 → submit（未選択の行で止まる）→ submitting → success（結果の行・invalidate）／failure（行の答えを保持し、同内容の retry で同じ key。既存の UI-03-D13 の test が PASS）→ 続けて返品・交換で行が空に戻る（U3 の延長で 1 assert）。

## L3

前提: 開発用の DB に、(i) 13 桁の数字の JAN（合成の値、チェックディジットが合うもの）を持ち、その JAN の商品が 1 つだけの在庫連動の商品 A、(ii) 同じ形の商品 B、(iii) JAN の無い商品 C（どれも商品フォームで作れる。fixture の file は要らない）。DB は 22 §21 の「版の番号の取り直しと開発・試験 DB」に従い、L3 の build の起点（`origin/main`）の版で作った合成の DB か、この lane の migration の前の控えから始める。別の branch（並走の #316 ほか）の migration を記録した DB は使わない（版の番号が重なると、この lane の migration が記録済みとして当たらず、明細の列が無いまま開く）。migration の値の写しは M1 で確かめ、L3 では見ない。

- L3-1 / 返品・交換の画面（入出庫 → 返品・交換） / 種別「交換」で A を戻り、B を渡しで足すと、どちらの行も「レジで読んだか」が選ばれていない。片方だけ選んで「返品・交換を保存」を押すと、選んでいない行の近くに「レジで読んだかを選んでください」が出て保存されない。問いの近くに、分からないときの確かめ方（レジを打った人に聞く・締めの後にレシートの控えの画面で行が商品名か部門名かを見る・選び違えたら記録を取り消して入れ直す）の案内が文で読め、画面を離れる link が無い。選択肢は色だけで区別していない。
- L3-2 / 同じ画面 / A を戻り、A を渡しでもう 1 行足し（同じ商品の 2 行）、戻りの行を「読んだ」、渡しの行を「読んでいない」にして保存 → 保存結果で戻りの行が「取込みで反映」、渡しの行が「この保存で反映」。
- L3-3 / 同じ画面 / 返品で A（読んだ）・C（読んだ）を戻りで保存 → 保存結果で A が「取込みで反映」、C が「この保存で反映」。商品と在庫の画面で A は変わらず、C は増えている。
- L3-4 / 保存結果の「詳細を見る」と最近の一覧 / 一覧に記録ごとの答えの列が無い。L3-3 の記録の詳細の明細で、A の行が「読んだ」「取込みで反映」、C の行が「読んだ」「この保存で反映」と読める。L3-2 の記録の詳細でも、同じ商品の戻りが「取込みで反映」、渡しが「この保存で反映」。L3-3 の記録を取り消すと C の在庫が元に戻り、詳細の反映の列が「—」で取消の表示が出る。
