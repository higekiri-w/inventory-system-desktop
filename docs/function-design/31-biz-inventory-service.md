## 12. BIZ-02: 在庫変動ロジック

### 計数の置き場と在庫の求め直しの契約（D-118。(a) と b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1〜D3）の BIZ の中心。旧 ADR（時点証拠）の版（`stock_revision`）の契約は置き換えた。(a)（ADR SPEC-STK-CNT-D12）で入ったのは、`biz::stock_ledger`（`derive_stock`・`recompute_stock`。要再確認の理由は `same_date_movement`・`conflicting_counts` の 2 つ）、`apply_stock_change` の並びの鍵と `stock_after` の書き方、入出庫 4 業務の `stock_after`、業務日の形と暦の検査（`biz::inventory_service::common::validate_business_date`）、(a) の求め直しの範囲（下の該当の項目）。精算の窓（「精算 k」の行・理由 1〈`undetermined_settlement`〉・取り込み済みの精算の一覧の読取り）、求め直す商品の横断の表の Z004 の行、Z004 の新しい確定と取消は b1 で入った（Z004 の movement は `phase = 1`、業務日 = 精算日）。

- 求め直しの関数（新しい module `biz::stock_ledger`。シグネチャは下の「求め直しの関数のシグネチャ」）: `derive_stock`（読取りだけ。整合性の検査〈[36](36-biz-integrity-check.md)〉と完了の後の差〈[35](35-biz-stocktake-service.md)〉が使う）と、`recompute_stock`（`derive_stock` と同じ規則で求め、写し〈`stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`〉を同じ TX で書く）。`DerivedStock` は `stock`（写しの値）、`range: Option<(i64, i64)>`（要再確認のときの最小と最大）、`recheck_reasons: Vec<RecheckReason>`（`undetermined_settlement` / `same_date_movement` / `conflicting_counts`。ADR D3 の理由 1〜3。(a) の enum は理由 2・3 の 2 つで、b1 が `undetermined_settlement` を足した）。中で、その商品の計数（`stock_counts`）と `is_voided=0` の movement と取り込み済みの精算の一覧（`csv_imports` の active の取込みID・`settlement_date`・`settlement_no`。取込みID は fresh な計数の判定の n を取込みのカーソルと比べて求めるのに使う。ADR D3）を読み、ADR D3 の窓の判定表で、効く計数・それに入っていない記録の和・決まらない記録・範囲を求める。写しを書くのは `recompute_stock` だけ（[21](21-io-inventory-repo.md) の `update_stock_quantity` を呼ぶのはこの関数 1 つ）。`phase=1` の movement（Z004）は、その `settlement_no` の精算として ADR D3 の判定表の「精算 k」の行で判定する（入出庫の行で判定しない）。
- 求め直す商品は ADR の横断の表の「求め直す商品」の列（D2 の原理: 求め直しの入力が変わる TX は、その入力に依る全ての商品を求め直す）。Z004 の確定・取消は、計数を持つ全ての商品と、その取込みの売上か movement を持つ全ての商品を同じ TX で求め直す（[32](32-biz-csv-import-service.md)）。
- 決まらない精算の行の判定（ADR D3 の理由 1）は、その精算の取込みに、その商品の有効な Z004 の movement があるか、`sale_records`（`csv_import_id` 付き、`is_voided=0`、`stock_linked=1`）にその商品の行が個数 ≠ 0 または金額 ≠ 0 であること。今の `pos_stock_sync` を見ない（連動を切っても、連動中に作った movement と行で理由と範囲が残る。ADR D8）。
- `apply_stock_change` は「保存した数 + 差分」をやめ、movement を並びの鍵付きで INSERT してから、その商品を `recompute_stock` で求め直す。署名に並びの鍵（`business_date` と、Z004 のときだけ `settlement_no: Option<i64>`）を足す（(a)。b1 で Z004 の確定が `apply_stock_change` を使わなくなったので、`settlement_no` の引数は b1 で外し、呼ぶのは入出庫の 5 業務〈振替を含む〉だけ）。入庫・返品交換（この保存で在庫を動かす明細。D-148）・手動販売・廃棄・振替の 5 つの `create_*` は header の日付と `None` を渡し（`phase=0`。header の日付の意味は品が動いた日〈入庫は品が届いた日で、納品書の日付ではない〉で、ADR D3 の入出庫の窓はこの日付に依る）、Z004 の確定は `apply_stock_change` を行ごとに呼ばず（b1 で `src-tauri/src/biz/csv_import_service/commit.rs` の `execute_commit` の `apply_stock_change` の呼出しを置き換えた）、在庫連動の行の movement を全部、仮の `stock_after` で `insert_movement`（[21](21-io-inventory-repo.md)）に精算日と精算回数を渡して書き（`phase=1`、`reference_type='csv_import'`。tracking の CHECK で揃う）、全ての行を書いた後に、横断の表の商品をまとめて `recompute_stock` で求め直し、商品ごとにその TX で書いた movement の `stock_after` を `update_movement_stock_after` で写しの値にする（32）。`stock_after` は、同じ TX で求め直した写しの値を、その TX で書いた新しい movement に書く。順は、movement を仮の `stock_after`（NOT NULL のため）で INSERT し、`recompute_stock` の後に同じ TX でその TX の新しい movement の `stock_after` だけを UPDATE する（Z004 の同じ商品の複数の行も同じ値。後入力で前に入った記録があっても既存の movement は書き換えない）。在庫の上限の検査（`999999999`）は `recompute_stock` が写しを書く直前の 1 か所に置く（求めた値と範囲の両端に当てる）。
- 振替（下の §12.6b の `create_transfer`、D-143）は入出庫の 5 つ目の業務で、上と同じ形で `apply_stock_change` を呼ぶ（header の日付 `transfer_date` と `None`、`phase=0`。日付の意味は品を詰め替え・切り分けた日）。
- 入出庫の 5 業務の `stock_after`: `apply_stock_change` は呼出しごとに、その呼出しが INSERT した movement（id で指す）の `stock_after` だけを、その直後の `recompute_stock` の写しの値で書く。同じ要求に同じ商品の明細が複数あれば、今と同じく明細の順の途中の値になる（計数が無い間は値が今と同じ。ADR SPEC-STK-CNT-D12 の (a)）。
- 業務日の形と暦の検査（D-118 の runtime の (a) で足した `validate_business_date`。業務日を書く側の検査の唯一の置き場。移行が既存の記録の日付に当てる検査は [22 §19](22-mnt-migration.md) の手順 2）: `biz` の共有の関数 1 つで、(1) 形: 長さ 10 バイトの ASCII で、5・8 文字目が `-`、ほかの 8 文字が数字（`[0-9]{4}-[0-9]{2}-[0-9]{2}`）。合わなければ「日付の形式が不正です（YYYY-MM-DD）」。(2) 暦: 形の合う文字列を `chrono::NaiveDate::parse_from_str(_, "%Y-%m-%d")` で読み、読めなければ「存在しない日付です」。どちらも `ValidationFailed`（文は今の `sales_service.rs` の `validate_date` と同じ）。形を先に見るのは、chrono の `%Y-%m-%d` が `2026-4-7`・` 2026-04-07`・`+2026-04-07` を読み、`-0001-04-07`・`+10000-04-07` は読んで同じ文字列に書き戻すので、読めることも書き戻しの一致も 10 文字の形を保証しないため（形の合う文字列では、読めることと SQLite の `date(d) IS d` が一致し、読んだ日付の書き戻しは入力と同じ。packet の Contract Probe P6・P7）。入庫・返品交換・手動販売・廃棄・振替の 5 つの `create_*` と `sales_service` の日付の検査がこの関数を使う。5 つの `create_*` は header の日付（`receiving_date`・`return_date`・`sale_date`・`disposal_date`・`transfer_date`）を、DB を見ない検証の段（冪等の再送の判定と TX より前。返品交換の今の `validate_return_request_shape` と同じ段）で確かめ、外れたら何も書かない。返品交換は明細ごとに在庫を動かすかが分かれる（D-148）前に確かめるので、movement を作らない明細（レジでバーコードを読んで戻した在庫連動の商品）だけの保存も同じ検査を通る。窓の判定（ADR D3）は日付を文字列の大小で比べるので、形の違う日付を黙って通さない（DB の CHECK は形だけを見る。[tracking](../db-design/tracking-system-tables.md)）。初期在庫の movement の業務日は、商品を登録した TX の PC の今日（`chrono::Local` を `%Y-%m-%d` で書く）。
- 求め直しは、計数・入出庫・初期在庫の窓（ADR D3 の判定表の「入出庫の movement」「初期在庫の movement」の行と「計数どうし」、要再確認の理由 2・3）と、b1 で足した精算の窓（「精算 k」の行・理由 1・取り込み済みの精算の一覧の読取り）を持つ。精算で前後を決める判定は `src-tauri/src/biz/stock_ledger/settlement.rs` だけに置く。計数どうしの前後が循環して効く計数が決まらないときは、和へ倒さずに既存の `BizError::DatabaseError`（`DbError::QueryFailed` に「計数の前後を決められません」の文）で止まり、写しを書かない。循環しないことは既定の計数の日付が保存の日以前であることが前提で、その前提は計数の保存の検査（[35](35-biz-stocktake-service.md)）が守る。
- 冪等な要求の再送は新しい movement を作らない（今のまま）。返品・交換の明細のうち、レジでバーコードを読んで戻し Z004 の取込みが在庫を動かす商品の明細は movement を作らない（D-148。§12.4）。
- list_inventory_records の棚卸し差異の集計は [65](65-inventory-record-traceability.md) の新契約に従う（計数は movement を作らない）。

求め直しの関数のシグネチャ（D-118 の runtime の (a)。crate の外から呼ばないので `pub(crate)`。`recompute_stock` は `apply_stock_change` と同じく第 1 引数を借りた transaction にし、TX の内側に限ることを型で強制する。`src-tauri/tests/design_compliance_test.rs` の allowlist には足さない）:

```rust
pub(crate) fn derive_stock(conn: &DbConnection, product_code: &str) -> Result<DerivedStock, BizError>
pub(crate) fn recompute_stock(tx: &rusqlite::Transaction<'_>, product_code: &str) -> Result<DerivedStock, BizError>
```

### 単位と原価の精度の契約（D-113）

[共通規則](10-common-rules.md) SPEC-UNIT-D2・D5・D6・D11 の BIZ-02 の側。単位・上限・行の金額・原価の 1/100 円は現行の契約。

- 入庫・返品・手動販売・廃棄の Request の `quantity` は今どおり在庫の数量の正の整数（長さの商品は cm）。m の入力は UI が cm に直して送る（SPEC-UNIT-D3）。BIZ の検証（INV-1a）は上限を持つ（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」）: 1 明細の数量は 1 以上 `9999999`。`quantity <= 0` の検証の隣（`src-tauri/src/biz/inventory_service/receiving.rs` の `create_receiving`・`src-tauri/src/biz/inventory_service/manual_sale.rs` の `create_manual_sale`・`src-tauri/src/biz/inventory_service/disposal.rs` の `create_disposal`、返品は `src-tauri/src/biz/inventory_service/returns.rs` の `validate_return_request_shape`）で、在庫を動かすかどうかの分岐より前に全明細を検査する（返品・交換の明細のうち、レジでバーコードを読んで戻し Z004 の取込みが在庫を動かす商品の明細は `apply_stock_change` を通らずに `return_items` へ保存される: `src-tauri/src/biz/inventory_service/returns.rs` の `create_return` の `applies_stock_on_save` の分岐。D-148）。越えれば `ValidationFailed`（`明細{n}: 数量が大きすぎます`）で何も書かない。`apply_stock_change` は、計算の後の `stock_after` の絶対値が在庫の上限 `999999999` を越えれば、書く前に `ValidationFailed`（`在庫数が大きすぎます`）で TX 全体を戻す（`recompute_stock` が写しを書く直前の検査。上の D-118 の節）。`create_receiving`・`create_disposal` は、保存の前に明細から行の金額（`cost_line_centi`）と合計（`cost_total_yen`）を求めて `check_safe_integer`（`±9007199254740991`）に通し、範囲外は `ValidationFailed`（`合計金額が大きすぎます`）で TX 全体を戻す（在庫・記録・明細・変動・操作ログを書かない。`src-tauri/src/biz/inventory_service/receiving.rs`・`src-tauri/src/biz/inventory_service/disposal.rs` の `check_safe_integer` の呼出し）。保存した明細は書き換えないので、記録詳細（§12.6a）が同じ明細から求める合計は検査した値と同じになり、記録詳細の読取りに範囲の検査を置かない。
- 入庫・廃棄の明細の原価は `cost_price_centi`（1/100 円、`決定（owner、D-113 J2）`。原価の lane、D-128）。BIZ は明細の原価も 0 以上・`99999999`（`999999.99` 円。`MAX_COST_PRICE_CENTI`）以下を負の検査の隣（`src-tauri/src/biz/inventory_service/receiving.rs` の `create_receiving`・`src-tauri/src/biz/inventory_service/disposal.rs` の `create_disposal` の `MAX_COST_PRICE_CENTI` の検査）で検査し、超えれば `ValidationFailed("原価が大きすぎます")`（SPEC-UNIT-D5。UI を通らない IPC でも上限を超える値を保存しない）。§12.3 の原価の差分（CostDiff）は 1/100 円の値で完全一致を比べる。§12.8 の fingerprint の item 行の原価は 1/100 円の 10 進文字列にする。原価の 1/100 円は開発・試験 DB を作り直した起点で入れる（D-119、[22](22-mnt-migration.md) §16 の vB）ので、円の原価で作った fingerprint の記録はその DB に無い。
- §12.6a の入庫・廃棄の記録詳細は、明細の数量・原価・商品の単位から行の金額と合計を BIZ が求める（SPEC-UNIT-D6。`biz::unit_amount`）。IO は金額を計算しない（[21](21-io-inventory-repo.md) §10.2・§10.5 の手順 3）。wire は行の金額を 1/100 円の整数の十進の文字列（`line_cost_centi`・`line_loss_cost_centi`。i128 の値を損失なく運ぶ。SPEC-UNIT-D6）、合計を円の整数（`total_cost`・`total_loss_cost`、今の型のまま）で返す。入庫の丸めは TD-023 と同じ（`決定（owner、D-113 J3）`）、廃棄も TD-023 に合わせる。
- 記録詳細と入出庫の行の `stock_unit` は `ProductStockUnit`（SPEC-UNIT-D11）。
- 入庫・返品・手動販売・廃棄の保存の結果の在庫警告 `stock_warnings`（`{商品コード}: 在庫がマイナスになりました（{stock_after}）`。`src-tauri/src/biz/inventory_service/` の `receiving.rs`・`returns.rs`・`manual_sale.rs`・`disposal.rs` の `create_*` の 4 か所が同じ関数〈`negative_stock_warning_message`〉で書く）は、長さの商品（`m`）の `stock_after` を SPEC-UNIT-D3 の m の形に整形して入れる（-30 → `（-0.3 m）`）。個数の商品の文は `（-2）`。整形は TS の formatter と同じ規則の Rust の関数 1 つ（`format_length_m`）で行い、golden の表を共有する（SPEC-UNIT-D9）。owner の決定 TD-203（SPEC-UNIT-D3 の表示する所の表の 10）。

### 12.1 モジュール構成

```
src-tauri/src/
  biz/
    mod.rs                -- pub mod inventory_service を追加
    product_service.rs    -- 既存（BIZ-01）
    inventory_service.rs  -- 在庫変動の業務ロジック（本セクション。振替は inventory_service/transfer.rs、§12.6b、D-143）
    stock_ledger.rs       -- 在庫の求め直し（計数どうし・入出庫の判定、範囲の計算、写しの書込み）
    stock_ledger/settlement.rs -- 旧レジの精算（Z004）で前後を決める判定と、精算の一覧が変わったときの求め直し
```

### 12.2 apply_stock_change（共通在庫変動 — 内部関数）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧レジの処理有無と精算順を、会計ごとの出入りと実測の証拠に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: 商品の在庫数を変動させ、inventory_movements に履歴を記録する。全ての入出庫処理から呼ばれる共通内部関数

**シグネチャ**:
```
fn apply_stock_change(      // pub(crate)
    conn: &Transaction<'_>, // 借りた transaction（rusqlite::Transaction）。通常の接続は渡せない
    product_code: &str,
    business_date: &str,    // 並びの鍵の業務日（YYYY-MM-DD。形と暦は呼出し元が validate_business_date で検査済み）
    quantity: i64,          // 在庫視点: +増加 / -減少（BIZ層が符号変換済み）
    movement_type: MovementType,
    reference_type: ReferenceType,
    reference_id: i64,
    note: Option<&str>,
) -> Result<StockChangeOutcome, BizError>
```

**StockChangeOutcome構造体**:
- stock_after: i64（求め直した写しの値）
- negative_stock_warning: bool（stock_after < 0 なら true）
- stock_unit: ProductStockUnit（商品の単位。在庫警告の文の整形に使う）

**前提条件**: この関数は呼び出し元のトランザクション内で実行される。第 1 引数を借りた transaction（`&rusqlite::Transaction<'_>`）にし、TX の内側に限ることを型で強制する（通常の接続を渡すコードはコンパイルできない。repo 関数へは `Deref` で `&DbConnection` として渡る）。自身ではトランザクションを開始しない。inventory_movements の INSERT・写しの求め直し（`recompute_stock`）・その movement の `stock_after` の UPDATE は同一TX内で常にセットで実行される。いずれかが失敗した場合、呼び出し元のTX全体がROLLBACKされる（rusqlite::Transaction RAII による自動ROLLBACK）

**処理ステップ**:
1. product_repo::find_by_product_code(conn, product_code) → product
   - None → BizError::NotFound("商品が見つかりません: {product_code}")
2. inventory_repo::insert_movement(conn, &NewMovement { product_code, movement_type, quantity, stock_after: 今の写しの stock_quantity（仮の値。NOT NULL のため）, reference_type: Some(reference_type), reference_id: Some(reference_id), note, business_date, settlement_no }) → movement_id
3. biz::stock_ledger::recompute_stock(conn, product_code) → stock_after = 求め直した写しの値（写しを書く。在庫の上限の外は書く前に `ValidationFailed("在庫数が大きすぎます")` で TX 全体を戻す）
4. [21](21-io-inventory-repo.md) の `update_movement_stock_after(conn, movement_id, stock_after)`（この呼出しが INSERT した movement だけ）
5. StockChangeOutcome { stock_after, negative_stock_warning: stock_after < 0, stock_unit: product.stock_unit } を返す

---

### 12.3 create_receiving（入庫記録）

**関数要求**: 入庫記録ヘッダと明細を登録し、各明細について在庫を増加させる

**シグネチャ**:
```
fn create_receiving(conn: &mut DbConnection, req: ReceivingCreateRequest) -> Result<ReceivingCreateResult, BizError>
```

**ReceivingCreateRequest構造体**:
- idempotency_key: String（UI/caller が1保存試行単位の安定キーとして生成し、CMD層は中継する。BIZ層は空文字・長さ制限・重複時 fingerprint 一致を検証する）
- supplier_id: Option<i64>
- receiving_date: String（YYYY-MM-DD）
- slip_date: Option<String>（伝票の日付。YYYY-MM-DD。None = 届いた日と同じ。D-178）
- wholesaler_id: Option<i64>（納品書の問屋。D-178）
- note: Option<String>
- items: Vec<ReceivingItemInput>

**ReceivingItemInput構造体**:
- product_code: String
- quantity: i64（正の整数のみ）
- cost_price_centi: i64

**ReceivingCreateResult構造体**:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>
- cost_diffs: Vec<CostDiff>（SPEC-PRV-D8 / REQ-209）

**CostDiff構造体**:
- product_code: String
- product_name: String
- master_cost_price_centi: i64
- received_cost_price_centi: i64

**不変条件**: created=true ↔ idempotent_replay=false、created=false ↔ idempotent_replay=true。この2組み合わせ以外は生成しない

**処理ステップ**:
0. **業務日の検査（DB を見ない検証の段。冪等性チェックと TX より前）**: `validate_business_date(&req.receiving_date)`。外れたら `ValidationFailed` で何も書かない（上の「業務日の形と暦の検査」）。`slip_date` があれば同じ関数で形と暦を検査し、届いた日より後なら `ValidationFailed`（「伝票の日付は届いた日より後にできません」。問屋の有無・締めの有無に依らない。D-178）
1. **冪等性チェック**
   - inventory_repo::find_receiving_by_idempotency_key(conn, &req.idempotency_key)
   - Some((existing_id, existing_fp)) の場合:
     - request_fingerprint を計算し、existing_fp と比較
     - 一致 → ReceivingCreateResult { record_id: existing_id, created: false, idempotent_replay: true, stock_warnings: [], cost_diffs: [] } を返す
     - 不一致 → BizError::IdempotencyConflict("同じ冪等キーで異なる内容のリクエストです")
2. **バリデーション（TX外）**
   a. items が空 → BizError::ValidationFailed("明細が1件以上必要です")
   b. 各item: quantity <= 0 → ValidationFailed、cost_price_centi < 0 → ValidationFailed、product_codeの存在チェック
   c. supplier_idがSome → 存在チェック
   d. wholesaler_idがSome → 存在チェック。無ければ NotFound（「問屋が見つかりません: {id}」。c の取引先と同じ扱い。D-178）
3. **request_fingerprint を計算**
4. **トランザクション開始**（conn.transaction()）
5. inventory_repo::insert_receiving_record(&tx, record) → record_id
6. 各item: insert_receiving_item + apply_stock_change(receiving_date, None, +quantity, Receiving, ReceivingRecord, record_id)
7. system_repo::insert_operation_log(operation_type="receiving_create")（`detail_json` は `record_type: "receiving_record"`・`record_id`・`item_count`・`warning_count`・`idempotency_key`）
8. **COMMIT**
9. ReceivingCreateResult の既存 field（record_id / created=true / idempotent_replay=false / stock_warnings）を構成する
10. **COMMIT 後の原価差分検出（SPEC-PRV-D8）**
   - 保存 transaction とは別の読取りで、各明細の `cost_price_centi` と現在の `products.cost_price_centi` を完全一致比較する
   - 不一致を `CostDiff { product_code, product_name, master_cost_price_centi, received_cost_price_centi }` として `cost_diffs` に積み、ReceivingCreateResult として返す
   - 差分検出は **保存 transaction の成否に影響しない**。検出失敗を理由に保存済み入庫を rollback しない
   - idempotent replay 時は step 1 で `cost_diffs: []` を返し、再提示しない

**request_fingerprint 正規化**:
- ヘッダ行: "{supplier_id}|{receiving_date}|{slip_date}|{wholesaler_id}"（D-178。伝票の日付か問屋の違う再送を同じ key で受けない）
- item行: "{product_code}|{quantity}|{cost_price_centi}"
- item行を行文字列全体の辞書順ASCでソート
- ヘッダ行 + item行を "\n" で結合 → SHA-256 hex digest（小文字64文字）
- 型の正規化: 整数→10進文字列（先頭ゼロなし）、Option None→"null"、日付→YYYY-MM-DD（10文字固定）

---

#### 下書きからの確定（BIZ-02、REQ-201・209、D-191）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧設定の扱いを決め、下書きと確定の再送を商品の送信から分ける。 この節の旧機種用の条件を新しい作業の根拠にしない。

1. [下書き](../db-design/transaction-tables.md) の保存と確定を分離する。手動保存と確定直前の下書き保存では業務記録・番号・在庫を作らない。確定は書込みロック下で版・状態・要求を照合して開始する。§12.8 の旧要求はそのまま。新しい確定は送信時の版と識別子、正規化した全行・順序・備考を含むヘッダ・確認集合で照合する。再送なら採番前に元の結果へ戻る。別内容の同じキーは拒否する。
2. 保存した版を使って検証。原価・数量の途中の入力はこの時点で [共通規則](10-common-rules.md) に従って検査し、欠落を0で補わない。伝票日、問屋、取引先、既存商品、原価・数量・合計金額は §12.3 と同じ。既存品は再読込みし、廃番・欠落・単位変更・商品名の変更は行を示して確認に戻す。番号から自動で追加・加算した行は、先頭ゼロを保った照合番号ごとに当時の唯一の有効な商品キーを保持する。繰り返し読んだ同じ根拠はまとめる。直前の加算を戻すと根拠も直前に戻る。[20](20-io-product-repo.md) の完全一致で再開時と確定の書込みロック下（今回の新商品登録前）に再照合し、同じ1件でなくなった行だけを確認に戻す。番号に対し手で選び直したらその自動選択の根拠を外して保存し直す。既存のキー・単位・廃番検査と新規行の別品確認は省かない。新規行に初期在庫を指定できない。実原価は入庫明細に、通常原価は商品に記録する。
3. [30 §4.2](30-biz-product-service.md) の一括登録を同じトランザクション内で実行し、行IDを確定商品キーへ解決する。既存行を含め、1商品1明細を検査する。新しい番号が必要なときだけ発番待ち・枯渇で伝票全体を止め、予約も残さず入力へ戻す。既存品だけの別伝票まで止めない。
4. §12.3 の伝票・明細・在庫変動・ログを書き、確定結果と下書きの確定済みへの変更も同時に確定する。新しい確定のキーと旧方式の入庫キーの衝突を成功と取り違えない。途中で失敗すれば商品と番号を含め全体を戻す。計数などのない赤2玉と赤・青・緑各3玉なら、入庫3明細・計9玉、実原価が各300円なら税抜2,700円、現在庫は順に5・3・3。12日着の赤3玉を13日に5玉と数えた後で入力すれば、履歴は+3、現在庫は5。同日の既定計数で前後不明なら要再確認（D-118）。
5. 成功後だけ原価差を調べ、再送では再提示しない。取消は [65](65-inventory-record-traceability.md) の D-163。入庫の移動を無効にして在庫を求め直し、商品・割当・履歴・元の確定結果を残す。古い確定を再送しても入庫は復活しない。正しい訂正は別の入庫で行う。

### 12.4 create_return（返品・交換記録）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧レジの処理有無と精算順を、会計ごとの出入りと実測の証拠に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: 返品・交換記録を登録する。明細ごとに、その行の `register_processed`（レジでその品のバーコードを読んだか）と商品の設定から、この保存で在庫を動かすかを決める（D-148、D-182）

**シグネチャ**:
```
fn create_return(conn: &mut DbConnection, req: ReturnCreateRequest) -> Result<ReturnCreateResult, BizError>
```

**ReturnCreateRequest構造体**:
- idempotency_key: String
- return_type: ReturnExchangeType（"return" / "exchange"）
- return_date: String（YYYY-MM-DD）
- receipt_image_path: Option<String>
- note: Option<String>
- items: Vec<ReturnItemInput>

**ReturnItemInput構造体**:
- product_code: String
- direction: ReturnDirection（"in" / "out"）
- quantity: i64（正の整数のみ）
- register_processed: bool（レジでその品のバーコードを読んだ〈Z004 に載る〉か。行ごとの答え。D-182。画面は既定を置かずに行ごとに問う〈63 UI-03-D25〉）

**ReturnCreateResult構造体**:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>
- stock_applied_lines: Vec<ReturnLineKey>（この保存で在庫を動かした明細の鍵。`product_code`・`direction` の昇順、重複なし。D-182 (4)）

**ReturnLineKey構造体**（明細の鍵。手順 0 の検査で要求の中で一意）:
- product_code: String
- direction: ReturnDirection

**処理ステップ**:
0. **形の検証**（`validate_return_request_shape`。DB を見ない。過去の不正な記録の再送も通さないよう、冪等性チェックと TX より前に行う）: items空チェック、return_type と direction の組み合わせ検証、各item の quantity検証（値域は enum 型で検査済み）、業務日の検査（`validate_business_date(&req.return_date)`。明細ごとの在庫の判定より前なので、movement を作らない明細だけの記録も同じ検査を通る）
   - return_type == "return": direction は全itemで "in" のみ許可する。1件以上の "in" item が必要
   - return_type == "exchange": "in" item と "out" item を少なくとも1件ずつ要求する
   - 同じ product_code + direction の item が 2 つ以上あれば拒む（63 UI-03-D11 の不変条件の最終防御。D-182 (3)。message は「明細{n}: 同じ商品・同じ方向の明細が既にあります」で、n は後から現れた item の番号。行の答えが同じでも違っても拒み、同じ商品の "in" と "out" は受ける）
   - 上記に違反した場合は BizError::ValidationFailed を返し、insert_return_record / insert_return_item / stock change は実行しない
1. **request_fingerprint計算**
   - ヘッダ行: "{return_type}|{return_date}"
   - item行: "{product_code}|{quantity}|{direction}|{register_processed}"（行の答え。D-182 (5)）
2. **冪等性チェック**（create_receivingと同パターン）。冪等の再送（`idempotent_replay`。TX の前の一致と、`DuplicateKey` の後の一致の 2 か所）は、既存の記録の movement（`reference_type = return_record`、`reference_id = record_id`。`return_repo::get_return_record_detail` の movement の読取りと同じ）の商品コードと数量の符号（正 = "in"、負 = "out"）から `stock_applied_lines` を作る（答えは読まない）
3. **商品の存在の検証**（DB を見る。無ければ BizError::NotFound）
4. **TX開始**
5. insert_return_record → record_id
6. 各item:
   - insert_return_item（行の `register_processed` を書く）
   - 棚卸し等と同様に選択済みの不変キーを使う。未読行または非連動品の明細だけ、この保存で在庫を動かす:
     - direction == "in" → apply_stock_change(return_date, None, +quantity, Return, ReturnRecord, record_id)
     - direction == "out" → apply_stock_change(return_date, None, -quantity, Return, ReturnRecord, record_id)
     - 動かした明細の鍵（product_code と direction）を `stock_applied_lines` に入れる
   - それ以外（レジでバーコードを読んで戻し、Z004 の取込みの確定がその商品の在庫を動かす明細）は在庫を動かさない（Z004 と二重に戻さない）
7. **操作ログ**（`detail_json` は `record_type: "return_record"`・record_id・item_count・return_type・idempotency_key。行の答えは `return_items` が持つので入れない。D-182）
8. **COMMIT**

**明細ごとの反映元（D-182・D-188）**: 紙・ラベルか箱のバーコードをレジで読んだ連動品は、この保存でmovementを作らず、当日の締めで帰属できた負の行だけ在庫を戻す。交換の片側だけ読んだ場合も行別。boolから番号を推定しない。共有元JANの0/0・混在は32 §15.3–4。保存後にJAN・連動を変更した場合の保証外はD-148。履歴検索の販売番号は65 §65.4。
- 行の鍵と一意性（D-182 (3)・(4)）: 結果を商品コードだけで返すと、同じ商品を戻りと渡しの両方に持つ交換で 2 行を見分けられないので、`product_code + direction` の鍵で返す。鍵が要求の中で一意であることは手順 0 の検査で保つ。冪等の再送は記録の movement の符号から同じ列を作るので、新規と再送の 2 経路で内容が同じになる。
- 理由・棄却案・受け入れた穴は D-148 と D-182。保存と Z004 の確定の間に `pos_stock_sync`・JAN を変えたときの食い違いは受け入れた穴（次の計数で直る）。

**設計判断 — return_type と direction の業務不変条件**:
- 返品（return）は商品が戻る記録なので、明細 direction は "in" のみ許可する。"out" を含む返品は帳面上の意味が崩れるため BIZ-02 で拒否する
- 交換（exchange）は「戻った商品」と「渡した商品」の対を記録するため、"in" と "out" の両方を少なくとも1件ずつ要求する。片側だけなら返品または別の出庫種別として扱う
- UI-03 は保存前に日本語エラーを出すが、generated command はUI以外からも呼べるため、最終防御は BIZ-02 が持つ

**enum 契約化（D-061 / D-064）**: `return_type` / `direction` は generated enum 型で検査し、文字列比較 validation は退役した。正常値と DB CHECK 防御は不変。

---

### 12.5 create_manual_sale（手動販売出庫）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧レジの処理有無と精算順を、会計ごとの出入りと実測の証拠に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: レジを通さない販売を手動記録する。PLU登録済み商品への警告チェック（token方式）を含む

**シグネチャ**:
```
fn create_manual_sale(conn: &mut DbConnection, req: ManualSaleCreateRequest) -> Result<ManualSaleCreateResult, BizError>
```

**ManualSaleCreateRequest構造体**:
- idempotency_key: String
- sale_date: String（YYYY-MM-DD）
- reason: ManualSaleReason（"plu_unregistered" / "other"）
- note: Option<String>
- items: Vec<ManualSaleItemInput>
- confirmation_token: Option<String>（初回はNone、警告確認後に再呼出時はSome）

**ManualSaleItemInput構造体**:
- product_code: String
- quantity: i64（正の整数のみ）
- amount: i64

**ManualSaleCreateResult構造体**:
- sale_id: Option<i64>（needs_confirmation=true の場合は None）
- created: bool
- idempotent_replay: bool
- plu_warnings: Vec<String>
- stock_warnings: Vec<String>
- needs_confirmation: bool
- confirmation_token: Option<String>（警告時にtoken生成して返却）

**処理ステップ**:
0. **業務日の検査（DB を見ない検証の段。冪等性チェックと TX より前）**: `validate_business_date(&req.sale_date)`
1. **冪等性チェック**（同パターン）
2. **バリデーション**: items空チェック、reason検証、各item の quantity/amount/product_code検証
3. **PLU登録済みチェック**:
   - 各item の product: plu_dirty == false かつ plu_exported_at IS NOT NULL → plu_warnings に追加
   - plu_warnings が非空:
     - confirmation_token == None → token生成して即リターン（needs_confirmation=true）
     - confirmation_token == Some(token) → ハッシュ再計算して一致確認。不一致→ValidationFailed
4. **request_fingerprint計算**
   - ヘッダ行: "{sale_date}|{reason}"
   - item行: "{product_code}|{quantity}|{amount}"
5. **TX開始**
6. insert_manual_sale → sale_id
7. 各item:
   - insert_manual_sale_item
   - sales_repo::insert_sale_record(source="manual", quantity=+item.quantity[売上帳票視点], manual_sale_id=sale_id〈D-163。取消で売上の行を無効にするため〉)
   - apply_stock_change(sale_date, None, -quantity[在庫視点], SaleManual, ManualSale, sale_id)
8. **操作ログ**(operation_type="manual_sale_create")（`detail_json` は `record_type: "manual_sale"`・`record_id`（sale_id）・`item_count`・`warning_count`・`idempotency_key`）
9. **COMMIT**
10. ManualSaleCreateResult { sale_id, created: true, idempotent_replay: false, ... needs_confirmation: false }

**PLU warning_token 方式**:
- ハッシュ対象: product_code + plu_dirty + plu_exported_at + quantity + amount を正規化ソート → SHA-256
- plu_exported_at を含める（安全優先。PLU書出しと手動販売の同時進行はほぼないためUXコスト極小）

**設計判断 — sale_records.quantity の符号**:
INV-1に従い、sale_records.quantity は売上帳票視点で正の値。inventory_movements.quantity は在庫視点で負の値。符号変換は create_manual_sale 内で行う

---

### 12.6 create_disposal（廃棄・破損記録）

**関数要求**: 廃棄・破損記録を登録し、在庫を減少させる

**シグネチャ**:
```
fn create_disposal(conn: &mut DbConnection, req: DisposalCreateRequest) -> Result<DisposalCreateResult, BizError>
```

**DisposalCreateRequest構造体**:
- idempotency_key: String
- disposal_date: String（YYYY-MM-DD）
- items: Vec<DisposalItemInput>

**DisposalItemInput構造体**:
- product_code: String
- disposal_type: DisposalType（"disposal" / "damage" / "other"）
- quantity: i64（正の整数のみ）
- cost_price_centi: i64
- reason: String

**DisposalCreateResult構造体**:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>

**処理ステップ**:
0. **業務日の検査（DB を見ない検証の段。冪等性チェックと TX より前）**: `validate_business_date(&req.disposal_date)`
1. **冪等性チェック**（同パターン）
2. **バリデーション**: items空、各item の quantity/cost_price_centi/reason/product_code検証（disposal_type 値域は enum 型で検査済み）
3. **request_fingerprint計算**
   - ヘッダ行: "{disposal_date}"
   - item行: "{product_code}|{quantity}|{cost_price_centi}|{disposal_type}|{reason}"
4. **TX開始**
5. insert_disposal_record → record_id
6. 各item: insert_disposal_item + apply_stock_change(disposal_date, None, -quantity, Disposal, DisposalRecord, record_id)
7. **操作ログ**(operation_type="disposal_create")（`detail_json` は `record_type: "disposal_record"`・`record_id`・`item_count`・`warning_count`・`idempotency_key`）
8. **COMMIT**

**enum 契約化（D-061 / D-064）**: `disposal_type` は generated enum 型で検査し、文字列比較 validation は退役した。正常値と DB CHECK 防御は不変。

---

### 12.6b create_transfer（振替〈詰め替え・切り分け〉の記録。D-143）

**関数要求**: 1 つの振替の記録を登録し、減らす商品（元）の在庫を減らし、増やす商品（先）の在庫を増やす。両方を 1 つの TX で動かし、片方だけが動いた状態を残さない。原価は動かさない（D-143 (4)）。module は `biz::inventory_service::transfer`（`src-tauri/src/biz/inventory_service/transfer.rs`）。

**シグネチャ**:
```
fn create_transfer(conn: &mut DbConnection, req: TransferCreateRequest) -> Result<TransferCreateResult, BizError>
```

**TransferCreateRequest構造体**:
- idempotency_key: String
- transfer_date: String（YYYY-MM-DD。詰め替え・切り分けた日）
- items: Vec<TransferItemInput>

**TransferItemInput構造体**:
- product_code: String
- direction: TransferDirection（`"out"` = 減らす / `"in"` = 増やす。generated enum、D-061）
- quantity: i64（正の整数。その商品の在庫の数量の単位〈個数は 1 単位、長さは cm〉。SPEC-UNIT-D2）

**TransferCreateResult構造体**（廃棄の `DisposalCreateResult` と同じ形）:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>

**処理ステップ**（検証は全て書く前。順は廃棄の §12.6 と同じで、振替だけの検査は手順 1 と 5 の 2 つ）:
0. **冪等キーの検査**: trim して空なら `ValidationFailed("冪等性キーは必須です")`、255 文字を越えれば `ValidationFailed("冪等性キーは255文字以内です")`
1. **明細の形の検査（DB を見ない）**: items が空なら `ValidationFailed("明細が1件以上必要です")`。減らす明細と増やす明細のどちらかが無ければ `ValidationFailed("減らす商品と増やす商品を1つ以上ずつ入れてください")`
2. **業務日の検査**: `validate_business_date(&req.transfer_date)`（「業務日の形と暦の検査」）
3. **request_fingerprint 計算**: ヘッダ行 `"{transfer_date}"`、item 行 `"{direction}|{product_code}|{quantity}"`（§12.8 の正規化。行は辞書順に並べる）
4. **冪等性チェック**（同パターン。同じ key と同じ fingerprint は `idempotent_replay`、違えば `IdempotencyConflict`）
5. **明細の検証（DB 参照あり。明細の番号は items の順の 1 から）**: quantity が 0 以下なら `明細{n}: 数量は1以上必要です`、`MAX_LINE_QUANTITY` を越えれば `明細{n}: 数量が大きすぎます`（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」(a)）。同じ product_code が items に 2 回目に現れたら `明細{n}: 同じ商品が2回入っています（{product_code}）`（向きを問わない。減らす商品を同じ記録で増やすことはできない）。商品が無ければ `BizError::NotFound("商品が見つかりません: {product_code}")`
6. **TX開始**
7. insert_transfer_record → record_id（IO が冪等キーの重複を返したら、廃棄の §12.6 と同じく再送の判定へ回す）
8. 各 item を items の順に: insert_transfer_item + apply_stock_change(transfer_date, 減らす明細は -quantity・増やす明細は +quantity, Transfer, TransferRecord, record_id, None)。在庫が負になった商品は `negative_stock_warning_message` を `stock_warnings` に足す（商品コードの昇順・重複なし。廃棄と同じ）
9. **操作ログ**（operation_type=`"transfer_create"`、summary `詰め替え・切り分け記録作成（{明細の数}明細）`、detail_json は `record_type: "transfer_record"`・`record_id`・`out_count`・`in_count`・`warning_count`・`idempotency_key`）
10. **COMMIT**

**在庫の求め直しとの関係（D-118）**: 各明細の movement は `apply_stock_change` が業務日 `transfer_date`・phase 0 で書き、その商品を求め直す（上の「計数の置き場と在庫の求め直しの契約」の入出庫と同じ。ADR SPEC-STK-CNT-D3 の判定表の「入出庫の movement」の行）。求め直しは movement の種類で分けないので `biz::stock_ledger` は変えない。初期在庫の印（`reference_type IS NULL AND movement_type = 'receiving'`）に振替の movement は当たらない（`reference_type` が `transfer_record`）。

**原価・金額**: 明細に原価を持たず、金額を求めない（円の合計の検査〈共通規則 (c)〉は当たらない）。商品の原価（`products.cost_price_centi`）を読まず書かない。

**read**: `get_transfer_record(conn, record_id)` は §12.6a のとおり、IO の `get_transfer_record_detail`（[21](21-io-inventory-repo.md) §10.5a）の NotFound を `BizError::NotFound("詰め替え・切り分けの記録が見つかりません: {record_id}")` に変え、movements の `source` を補う（`resolve_movement_source` の `TransferRecord` は label `詰め替え・切り分け #{id}`・route `/inventory/transfer/records/{id}`）。

**enum 契約化（D-061 / D-064）**: `direction` は generated enum `TransferDirection` で検査し、DB の CHECK（`transfer_items.direction`）と同じ値の集合を持つ。

---

### 12.6a 業務記録詳細 read 関数

**関数要求**: 入出庫履歴・在庫変動追跡の詳細画面用に、業務記録ヘッダ、明細、関連 `inventory_movements` を読み取り専用で返す。BIZ 層は IO 層の detail に対して `MovementRecord.source` を補完し、存在しない記録は `BizError::NotFound` に変換する。

**シグネチャ**:
```
fn get_receiving_record(conn: &DbConnection, record_id: i64) -> Result<ReceivingRecordDetail, BizError>
fn get_return_record(conn: &DbConnection, record_id: i64) -> Result<ReturnRecordDetail, BizError>
fn get_manual_sale_record(conn: &DbConnection, record_id: i64) -> Result<ManualSaleRecordDetail, BizError>
fn get_disposal_record(conn: &DbConnection, record_id: i64) -> Result<DisposalRecordDetail, BizError>
fn get_transfer_record(conn: &DbConnection, record_id: i64) -> Result<TransferRecordDetail, BizError>  // §12.6b、D-143
```

**処理ステップ**:
1. 対応する IO detail 関数を呼ぶ
2. IO 層の NotFound は記録種別名を含む `BizError::NotFound` に変換する
3. その他の IO エラーは `BizError::DatabaseError` に変換する
4. detail.movements の各行に対して `reference_type/reference_id` から `MovementSourceLink` を補完する

**設計判断 — read-only の責務分離**:
詳細取得は過去記録の確認用途であり、取消/訂正、CSV出力、印刷、画像 asset 表示は別 slice に分ける。CMD 層は read command を thin wrapper とし、表示用集計（原価合計、販売金額合計）は IO/BIZ の DTO に入れて UI で再計算しない。取消（§12.6c）の後の詳細は、`status` を `canceled_at` の有無で `active`・`canceled` にし、取消の日時と理由（`canceled_at`・`cancel_reason`）を返す（入庫・返品交換・手動販売・廃棄・振替の 5 つ。D-163）。

---

### 12.6c cancel_inventory_record（入出庫の記録の取消。D-163）

**関数要求**: 打ち間違えて保存した入庫・返品交換・手動販売・廃棄・振替の記録を取り消す。記録を消さず、header に取消の日時と理由を書き、その記録の movement（と手動販売の売上の行）を無効にし、触れた商品を求め直す（ADR SPEC-STK-CNT-D7 の Z004 の取消と同じ形。逆向きの movement は作らない。[65](65-inventory-record-traceability.md) §65.7.2・TRACE-D4・D6）。

**シグネチャ**:
```
fn cancel_inventory_record(conn: &mut DbConnection, record_type: ReferenceType, record_id: i64, reason: &str) -> Result<RecordCancelResult, BizError>
// RecordCancelResult { stock_warnings: Vec<String> }（create と同じ負の在庫の文。商品コードの順・重複なし）
```

**処理ステップ**（全て 1 つの TX）:
1. `record_type` が `ReceivingRecord`・`ReturnRecord`・`ManualSale`・`DisposalRecord`・`TransferRecord` 以外なら `ValidationFailed`（「この種類の記録は取り消せません」。CSV取込みの取消は BIZ-03 の `rollback_csv_import`）。`reason` の前後の空白（Rust の `str::trim`。全角空白・tab を含む）を除いて空なら `ValidationFailed`（「取り消す理由を入れてください」）。TX を開く前に検査する（DB の CHECK の `trim` は半角空白だけを除くので、全角空白・tab だけの理由はここで止める）
2. TX 開始。header を読み、無ければ `NotFound`。`canceled_at` があれば `ValidationFailed`（「この記録は {canceled_at} に取り消し済みです」）
3. 手動販売だけ: `manual_sale_id` で結んだ `is_voided=0` の売上の行を `is_voided=1` にし（`sales_repo::void_sale_records_by_manual_sale`）、無効にした行の数が明細の数（`manual_sale_repo::count_manual_sale_items`）と違えば `ValidationFailed`（「この手動販売は売上の記録と結ばれていないため取り消せません（アプリの更新の前に保存した記録です）」。vC〈[22](22-mnt-migration.md) §23〉の前の記録。本番の DB は無い）で TX ごと戻す（無効にした行は残らない）
4. header に `canceled_at`（今の日時、`created_at` と同じ形）と `cancel_reason`（前後の空白を除いた値）を `UPDATE … WHERE id = ? AND canceled_at IS NULL` で書き（`inventory_common::mark_record_canceled`。[21](21-io-inventory-repo.md) §10.5b）、変わった行が 1 でなければ `ValidationFailed`（手順 2 と同じ文。同じ TX の中なので通常は届かない）
5. `sales_repo::void_movements_by_reference(tx, record_type, record_id)`（Z004 の取消と同じ関数）で無効にし、返った商品コードを重複なく商品コードの順に `recompute_stock` で求め直す。求め直した在庫か範囲の端が上限を外れれば（`check_stock_range`）その error を返して TX 全体を戻す（header・売上の行・movement・商品の写し・操作ログは取消の前のまま。例: 上限の在庫から手動販売で 1 売り、別の入庫で上限に戻した後に、その販売を取り消す）（精算の一覧は変わらないので、計数を持つ他の商品は求め直さない。ADR の横断の表）。返品・交換で movement の無い記録（D-148）は求め直しが 0 件。振替は明細ごとの movement（§12.6b の手順 8。減らす商品と増やす商品の全部）が返り、その全部の商品を求め直す
6. 求め直した在庫が負の商品を `negative_stock_warning_message` で `stock_warnings` に入れる
7. 操作ログ `inventory_record_cancel`（detail: `record_type`・`record_id`・無効にした movement の数 `voided_movement_count`・無効にした売上の行の数 `voided_sale_count`。理由は header が持つので写さない）を同じ TX で書く（74 の関連記録の link は `record_type`・`record_id` で当たる）
8. COMMIT

**設計判断**:
- 取消は要再確認の理由を新しく作らない: 無効にした movement は求め直しの和と D3 の判定に入らず、効く計数と精算は変わらない（決まらない movement が減るだけ）。取消の後の在庫・範囲・理由は、同じ計数・精算から対象の記録の movement だけを除いて求め直した値（「その記録が無かった」値）と同じ。範囲は狭くなるとは限らない（計数の衝突の範囲は、除いた movement の分だけ広がることがある。packet の T4）。完了した棚卸しの評価の列（評価数量・評価原価・総額）は変えない。記録の詳細の差異・ロス原価・参考の差は、求め直した在庫から ADR SPEC-STK-CNT-D6 の判定のまま出る（取消のための判定は持たない）。
- 冪等キーを持たない: 取消済みの再取消は手順 2 で拒み、DB を変えない。画面は失敗・結果不明のたびに詳細を取り直し、取消済みなら成功と同じ再取得と今の在庫の知らせを出す（65 §65.5b の「失敗・結果不明」）。
- 取消の取消・明細ごとの取消・訂正は持たない（TRACE-D5。取り消してから入れ直す）。

**enum 契約化（D-061 / D-064）**: `record_type` は既存の generated enum `ReferenceType` を使い、取り消せる 5 つの値の集合は BIZ の 1 か所の match に置く（`ReferenceType` の残りの `csv_import`・`stocktake` は手順 1 で拒む）。command の入力にするので `ReferenceType` に `Deserialize` を足す（44 §23.7b）。

---

### 12.7 エラーハンドリング（BizError 追加）

```
enum BizError {
    ValidationFailed(String),
    NotFound(String),
    DuplicateProductCode(String),
    DatabaseError(DbError),
    ImportError(String),
    IdempotencyConflict(String),  // ← 新規追加
}
```

**IdempotencyConflict**: 同じ冪等キーで異なる内容のリクエスト。CMD層では CmdError { kind: "idempotency_conflict" } に変換

---

### 12.8 request_fingerprint 正規化仕様

> [D-194](../adr/2026-12-18-square-register.md) で替わる。旧レジの処理有無と精算順を、会計ごとの出入りと実測の証拠に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

D-191 の下書きからの確定では §12.3 の新しい要求と版を先に照合する。以下の既存 create_receiving の備考の除外を新要求に流用しない。

**原則**: 業務結果に影響するフィールドのみ含める。備考・画像パス等の補足情報は除外

**関数別フィールド一覧**:

| 関数 | ヘッダ（含める） | ヘッダ（除外） | item（含める） | item（除外） |
|------|----------------|---------------|---------------|-------------|
| create_receiving | supplier_id, receiving_date, slip_date, wholesaler_id | note | product_code, quantity, cost_price_centi | — |
| create_return | return_type, return_date | receipt_image_path, note | product_code, direction, quantity, register_processed（行の答え。D-182） | — |
| create_manual_sale | sale_date, reason | note | product_code, quantity, amount | — |
| create_disposal | disposal_date | — | product_code, disposal_type, quantity, cost_price_centi, reason | — |

**正規化手順**:
1. ヘッダ固有値を先頭行に生成
2. 各itemの行文字列を生成
3. item行を行文字列全体の辞書順ASCでソート（同一product_codeでも安定）
4. ヘッダ行 + ソート済みitem行を "\n" で結合
5. SHA-256 hex digest（小文字64文字）

**型の正規化ルール**:
- 整数: 10進文字列、符号付き、先頭ゼロなし（"500", "-3"）
- Option<T>: None → "null", Some(v) → vの文字列表現
- bool: "true" / "false"
- 日付: YYYY-MM-DD（10文字固定）。時刻部分があれば切り捨て
- 文字列: UTF-8そのまま

---

### 12.9 領収書画像保存の validation 所有（D-060 (c)、順12）

領収書画像の拡張子 validation は BIZ 層（inventory_service）が所有する（D-060）。`receipt_image_path` は返品記録（§12.4）の要素であり、画像保存は returns domain に属する。

- 責務分担: CMD（`save_receipt_image`、function-design 43 §43.10）は Base64 decode の wire 型変換のみを行い、decode 済みバイト列と拡張子を BIZ へ渡す。BIZ が拡張子（`jpg|jpeg|png|gif|webp`）を検証して `BizError::ValidationFailedAt` を返し、通過後に `io::image_manager`（IO-06）を呼ぶ
- IO 層（28-io-image-manager.md）の拡張子 check は防御として現状維持する（DB CHECK 制約と同型。正常系で到達しない。ARCH-VAL-D1 は CMD/BIZ 間の二重判定禁止であり、IO 防御は対象外）
- wire 契約（kind / message / field）は移行前と不変

**シグネチャ**:
```rust
pub fn save_receipt_image(
    app_data_dir: &Path,
    image_bytes: &[u8],
    extension: &str,
) -> Result<String, BizError>
```

**処理ステップ**:
1. `extension` を小文字化し、`jpg|jpeg|png|gif|webp` のいずれかであることを検証する。
2. 検証通過後、元の `extension` と decode 済み `image_bytes` を `io::image_manager::save_receipt_image` へ渡す。
3. IO 層が返したアプリデータディレクトリからの相対パスをそのまま返す。

**エラーハンドリング**:
- 拡張子不正は `BizError::ValidationFailedAt { message: "不正な画像拡張子: {extension}（許可: jpg, jpeg, png, gif, webp）", field: "extension" }`。
- IO 層の失敗は `BizError::DatabaseError` へ変換する。CMD wire 上の internal message は移行前と不変。
