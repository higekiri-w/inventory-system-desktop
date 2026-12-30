## 10. IO-01 追加: 在庫変動リポジトリ（BIZ-02 用）

### 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1・D2・D9）の IO の側。保存の意味は [tracking](../db-design/tracking-system-tables.md) の同名の契約。

- `NewMovement` は業務日（`business_date: String`〈YYYY-MM-DD〉）と、もう数えてあるかの答え（`in_count_id: Option<i64>`。[31](31-biz-inventory-service.md) §12.3）を持ち、`insert_movement` が保存する。`MovementRecord` はどちらも持たない（業務記録の詳細の `movements` と同じ形のまま）。業務日は在庫変動の履歴の行が持つ（下の「在庫変動の履歴の読取り」）。
- `stock_after` の書込み: `update_movement_stock_after`（その TX で INSERT した movement の `stock_after` を、求め直しの後の写しの値に書く。[31](31-biz-inventory-service.md) の `apply_stock_change`。シグネチャは下の code block）。
- 求め直しの読取り（BIZ の `derive_stock`・`recompute_stock` が呼ぶ）: 商品の、取り消していないいちばん新しい計数（`find_latest_stock_count`）と、商品の `is_voided=0` の movement（`list_ledger_movements_for_product`。id の順）の 2 つ（シグネチャは下の code block。窓の判定は BIZ が ADR D3 の表で行う）。
- 写しの書込み: `update_stock_quantity` は数量と `stock_recheck`・`stock_range_low`・`stock_range_high` を書く。呼ぶのは `recompute_stock` だけ。
- 計数の保存: `insert_stock_count`（`stock_counts` へ 1 行 INSERT。保存の時刻 `counted_at` はここで書く）。
- 計数の取り消し: `mark_stock_count_canceled` が `canceled_at` を書く。取り消した日時のほかを書き換える関数と、消す関数は持たない。取り消した計数は、求め直しにも履歴にも入れない（[35](35-biz-stocktake-service.md) の「計数の取り消し」）。
- 在庫の動きの履歴の読取り: `list_history_movements` と `list_history_counts`。商品別の履歴と全商品の履歴が共有する。条件と返す列は、下の「在庫の動きの履歴の 2 つの読取り」。初期在庫の印の SQL の式は `inventory_repo` の 1 つの定数で、`list_ledger_movements_for_product` と共有する。
- 入出庫の一覧の棚卸し差異の集計は [65](65-inventory-record-traceability.md) の新契約（計数は movement を作らない）。

求め直しの関数のシグネチャ（BIZ からだけ呼ぶので `pub(crate)`。`src-tauri/tests/design_compliance_test.rs` の allowlist には足さない）:

```rust
// その TX で INSERT した movement 1 行の stock_after を書く。更新が 1 行でなければ DbError::QueryFailed
pub(crate) fn update_movement_stock_after(conn: &DbConnection, movement_id: i64, stock_after: i64) -> Result<(), DbError>
// 商品の、取り消していないいちばん新しい計数（id・count_value・business_date・seen_movement_id）。up_to があれば、その id まで。
// 棚卸しの差異が、棚卸しを始める前の計数を引くのに up_to を使う（35）
pub(crate) fn find_latest_stock_count(conn: &DbConnection, product_code: &str, up_to: Option<i64>) -> Result<Option<StockCountRow>, DbError>
// is_voided = 0 の movement（id・quantity・business_date・初期在庫の印・in_count_id）を id の順で。
// 初期在庫の印は reference_type IS NULL AND movement_type = 'receiving'（ADR D9）
pub(crate) fn list_ledger_movements_for_product(conn: &DbConnection, product_code: &str) -> Result<Vec<LedgerMovementRow>, DbError>
```

計数の保存のシグネチャ（`pub(crate)`。`seen_movement_id` は同じ TX で読む）:

```rust
pub(crate) struct NewStockCount {
    product_code: String, count_value: i64, business_date: String,
    seen_movement_id: i64, // MAX(inventory_movements.id)（無ければ 0）
    stock_change: Option<i64>, // この保存で在庫が動いた数。直前の在庫が範囲なら None（35 の「計数の保存」）
}
// stock_counts へ 1 行 INSERT し id を返す。呼ぶのは BIZ-06 の save_stock_count・zero_uncounted_items だけ
pub(crate) fn insert_stock_count(conn: &DbConnection, count: &NewStockCount) -> Result<i64, DbError>
// 計数を 1 行取り消し、その中身を返す。もう取り消してあれば None、無い番号は DbError::NotFound。呼ぶのは BIZ-06 の cancel_stock_count と、その先読み（preview_stock_count_cancel）だけ
pub(crate) fn mark_stock_count_canceled(conn: &DbConnection, id: i64) -> Result<Option<NewStockCount>, DbError>
// MAX(inventory_movements.id)（無ければ 0）。計数が見た記録の印
pub(crate) fn max_movement_id(conn: &DbConnection) -> Result<i64, DbError>
// MAX(stock_counts.id)（無ければ 0）。棚卸しを始めた時の印
pub(crate) fn max_stock_count_id(conn: &DbConnection) -> Result<i64, DbError>
```

在庫の動きの履歴の 2 つの読取り（`pub(crate)`。BIZ の `list_movements` と `list_stock_history` が共有する `read_history` だけが呼ぶ）。条件は `HistoryFilter`（商品のキーの並び・種別・業務日の範囲。どれも無くてよい）で受け、値がある分だけ SQL に組む（[44](44-cmd-inventory.md) §23.9）:

```rust
// movement の行（MovementRecord〈source は None〉・business_date・initial_stock・product_name・stock_unit）。並べない
pub(crate) fn list_history_movements(conn: &DbConnection, filter: &HistoryFilter) -> Result<Vec<HistoryMovementRow>, DbError>
// 取り消していない計数の行（id・count_value・business_date・counted_at・stock_unit・stocktake_id・product_code・product_name・stock_change）。並べない
pub(crate) fn list_history_counts(conn: &DbConnection, filter: &HistoryFilter) -> Result<Vec<HistoryCountRow>, DbError>
```

### 10.1 inventory_repo — 共通型

**ListQuery構造体**（入庫/廃棄の一覧取得で共通）:
- page: u32（1始まり）
- per_page: u32（デフォルト50、上限200。200超はBIZ層でバリデーションエラー）
- date_from: Option<String>（YYYY-MM-DD）
- date_to: Option<String>（YYYY-MM-DD）

### 10.2 inventory_repo — 入庫リポジトリ

#### insert_receiving_record

**関数要求**: receiving_records に1行INSERTし、挿入されたIDを返す

**シグネチャ**:
```
fn insert_receiving_record(conn: &DbConnection, record: &NewReceivingRecord) -> Result<i64, DbError>
```

**NewReceivingRecord構造体**:
- supplier_id: Option<i64>
- receiving_date: String（YYYY-MM-DD）
- wholesaler_id: Option<i64>（納品書の問屋。D-178）
- note: Option<String>
- idempotency_key: String
- request_fingerprint: String

**処理ステップ**:
1. INSERT INTO receiving_records (supplier_id, receiving_date, wholesaler_id, note, idempotency_key, request_fingerprint, created_at) VALUES (?, ?, ?, ?, ?, ?, 現在日時)
2. last_insert_rowid() を返す

**エラーハンドリング**:
- supplier_id・wholesaler_id 指定時のFK違反 → DbError::ForeignKeyViolation
- idempotency_key重複 → DbError::DuplicateKey（BIZ層でIdempotencyConflict判定に使用）
- その他SQL実行失敗 → DbError::QueryFailed

#### insert_receiving_item

**シグネチャ**:
```
fn insert_receiving_item(conn: &DbConnection, item: &NewReceivingItem) -> Result<(), DbError>
```

**NewReceivingItem構造体**:
- receiving_record_id: i64
- product_code: String
- quantity: i64
- cost_price_centi: i64
- next_year: Option<bool>、asked_cutoff: Option<String>（年内か翌年かの答えと、聞いた境。聞かなければ両方 None。D-204）

#### list_receiving_records

**関数要求**: 入庫記録一覧をページング取得。取引先名と問屋名をJOINで取得

**シグネチャ**:
```
fn list_receiving_records(conn: &DbConnection, query: &ListQuery) -> Result<PaginatedResult<ReceivingRecordWithSupplier>, DbError>
```

**ReceivingRecordWithSupplier構造体**:
- id: i64, supplier_id: Option<i64>, supplier_name: Option<String>, receiving_date: String, wholesaler_name: Option<String>（None = 問屋を選んでいない。D-178）, note: Option<String>, created_at: String, canceled_at: Option<String>（取消の日時。有効なら None。D-163）
- item_count: i64（明細の数）, piece_total: i64, length_total_cm: i64（数の和。長さの商品は cm で分ける。取り消した記録も、明細のまま数える）

**処理ステップ**:
1. WHERE句構築: date_from/date_to → receiving_date >= ? / receiving_date <= ?
2. COUNT(*) でtotal_count取得
3. ORDER BY receiving_date DESC, id DESC
4. LIMIT per_page OFFSET (page - 1) * per_page

#### get_receiving_record_detail

**関数要求**: 入庫記録詳細として、ヘッダ、明細、原価合計、関連 `inventory_movements` を取得する。

**シグネチャ**:
```
fn get_receiving_record_detail(conn: &DbConnection, record_id: i64) -> Result<ReceivingRecordDetail, DbError>
```

**ReceivingRecordDetail構造体**:
- id: i64, receiving_date: String, supplier_id: Option<i64>, supplier_name: Option<String>, wholesaler_name: Option<String>（D-178）, note: Option<String>, status: String（`canceled_at` の有無で `"active"`・`"canceled"`。§10.5b）, canceled_at: Option<String>, created_at: String
- total_cost: i64
- items: Vec<ReceivingRecordDetailItem>
- movements: Vec<MovementRecord>

**ReceivingRecordDetailItem構造体**:
- id: i64, product_code: String, product_name: String, department_name: String, stock_unit: ProductStockUnit
- quantity: i64, cost_price_centi: i64, line_cost_centi: String（IO は空の文字列で返し、BIZ が埋める）
- stock_before: Option<i64>, stock_after: Option<i64>（入れた時の在庫の前と後。同じ記録・同じ商品の `inventory_movements` の 1 つ目から取る。取り消した記録でも出す。後は `stock_after`。前は、もう数えた分〈`in_count_id` が 0 より大きい〉なら後と同じ、ほかは後から数を引いた値。動きが無ければ両方 None）

**処理ステップ**:
1. receiving_records のヘッダを record_id で取得する。存在しない場合は DbError::NotFound
2. receiving_items を products / departments と JOIN し、商品名・部門名・単位を付ける
3. IO は金額を計算しない。明細の数量・原価・単位だけを返し（`line_cost_centi` は空、`total_cost` は 0）、BIZ が [共通規則](10-common-rules.md) SPEC-UNIT-D6 で行の金額と合計を求めて埋める（[31](31-biz-inventory-service.md) の「単位と原価の精度の契約」。`quantity * cost_price_centi` は長さの商品で 100 倍になる）
4. inventory_movements から `reference_type='receiving_record'` かつ `reference_id=record_id` かつ `is_voided=0` の行を取得する
5. movements は BIZ 層で source link を補完するため、IO 層では `source=None` のまま返す

### 10.5 inventory_repo — 廃棄リポジトリ

#### insert_disposal_record

**シグネチャ**:
```
fn insert_disposal_record(conn: &DbConnection, record: &NewDisposalRecord) -> Result<i64, DbError>
```

**NewDisposalRecord構造体**:
- disposal_date: String
- idempotency_key: String
- request_fingerprint: String

#### insert_disposal_item

**シグネチャ**:
```
fn insert_disposal_item(conn: &DbConnection, item: &NewDisposalItem) -> Result<(), DbError>
```

**NewDisposalItem構造体**:
- disposal_record_id: i64
- product_code: String
- quantity: i64
- cost_price_centi: i64

#### list_disposal_records

**シグネチャ**:
```
fn list_disposal_records(conn: &DbConnection, query: &ListQuery) -> Result<PaginatedResult<DisposalRecordSummary>, DbError>
```

**DisposalRecordSummary構造体**:
- id: i64, disposal_date: String, created_at: String, canceled_at: Option<String>（取消の日時。有効なら None。D-163）

並びは `disposal_date DESC, id DESC`。

#### list_inventory_records

**関数要求**: `/inventory/records` 用に、入庫・廃棄/破損・振替・棚卸し記録を業務記録ヘッダ単位で検索・ページング取得する。明細 JOIN 条件に一致する場合でも返却行は各ヘッダ 1 件に集約する。

**シグネチャ**:
```
fn list_inventory_records(
    conn: &DbConnection,
    query: &InventoryRecordQuery,
) -> Result<PaginatedResult<InventoryRecordSummary>, DbError>
```

**InventoryRecordQuery構造体**:
- record_type: Option<String>（None / "all" / "receiving_record" / "disposal_record" / "transfer_record" / "stocktake"）
- date_from: Option<String>（YYYY-MM-DD）
- date_to: Option<String>（YYYY-MM-DD）
- record_id: Option<i64>
- product_keyword: Option<String>（元JAN / 店内コード / 商品名の部分一致）
- department_id: Option<i64>
- status: Option<String>（None は "all" 相当。正規化後の許容値は "all" / "active" / "canceled" / "in_progress" / "replaced"）
- page: u32
- per_page: u32

**InventoryRecordSummary構造体**:
- record_type: String
- record_id: i64
- business_date: String
- representative_item: String（明細が無ければ "明細なし"。進行中の棚卸しを含む）
- item_count: i64
- status: String
- created_at: String
- detail_route: String

**処理ステップ**:
1. record_type / status が IO 層で未対応の場合は空ページを返す（BIZ 層の validation が通常の入口）。status は None を `all` とみなし、`all` / `active` / `canceled` / `in_progress` / `replaced` の 5 値だけを許容する
2. 対象 record_type ごとに同じ列構造の SELECT を作る
   - 入庫: `receiving_records` + `receiving_items`
   - 廃棄・破損: `disposal_records` + `disposal_items`
   - 棚卸し: `stocktakes` + `stocktake_items`（終えるときに書くので、進行中の棚卸しは明細 0 件）
   - `status_expr`: 棚卸しは、完了でなければ `in_progress`、この棚卸しを `replaces_id` で指す完了した棚卸しがあれば `replaced`、ほかは `active`、入庫・廃棄・振替の 3 種は header の `canceled_at` から `CASE WHEN canceled_at IS NULL THEN 'active' ELSE 'canceled' END`（D-163。[65](65-inventory-record-traceability.md) §65.4.1）
   - `date_expr`: 棚卸しは `DATE(COALESCE(completed_at, started_at))`。棚卸しの `DATE()` ラップは SELECT と日付範囲 WHERE の 2 箇所へ同じ式で入れ、外側 ORDER BY は `business_date` alias を継承するため変更しない
   - `created_at_col`: 棚卸しは `started_at`（`stocktakes` に `created_at` 列は無い）
3. WHERE句構築: 業務日付、record_id、department_id、product_keyword を条件化する。日付条件は `date_expr` を式として直接 WHERE に使い、`header_alias.` を機械的に前置しない
4. 商品条件は各明細テーブルの `EXISTS` + products JOIN で判定し、ヘッダ重複を避ける。進行中の棚卸しは明細が無いので、product_keyword / department_id には当たらない
5. 4 種の `UNION ALL` を derived table で包み、status が `all` 以外のときは正規化済み `status` alias への WHERE を外側で 1 回だけ適用する。COUNT(*) と一覧 SELECT の双方が同じ外側 status 条件を使う
6. `UNION ALL` 後に COUNT(*) で total_count 取得
7. ORDER BY business_date DESC, record_id DESC, record_type ASC
8. LIMIT per_page OFFSET (page - 1) * per_page

#### get_disposal_record_detail

**関数要求**: 廃棄・破損記録詳細として、ヘッダ、明細、ロス原価、関連 `inventory_movements` を取得する。

**シグネチャ**:
```
fn get_disposal_record_detail(
    conn: &DbConnection,
    record_id: i64,
) -> Result<DisposalRecordDetail, DbError>
```

**DisposalRecordDetail構造体**:
- id: i64
- disposal_date: String
- status: String（`canceled_at` の有無で `"active"`・`"canceled"`。§10.5b）
- canceled_at: Option<String>
- created_at: String
- total_loss_cost: i64
- items: Vec<DisposalRecordDetailItem>
- movements: Vec<MovementRecord>

**DisposalRecordDetailItem構造体**:
- id: i64
- product_code: String
- product_name: String
- department_name: String
- stock_unit: ProductStockUnit
- quantity: i64
- cost_price_centi: i64
- line_loss_cost_centi: String（IO は空の文字列で返し、BIZ が埋める）

**処理ステップ**:
1. disposal_records のヘッダを record_id で取得する。存在しない場合は DbError::NotFound
2. disposal_items を products / departments と JOIN し、商品名・部門名・単位を付ける
3. IO は金額を計算しない（入庫の §10.2 と同じ）。`line_loss_cost_centi` は空、`total_loss_cost` は 0 で返し、BIZ が SPEC-UNIT-D6 で求めて埋める
4. inventory_movements から `reference_type='disposal_record'` かつ `reference_id=record_id` かつ `is_voided=0` の行を取得する
5. movements は BIZ 層で source link を補完するため、IO 層では `source=None` のまま返す

### 10.5a transfer_repo — 振替（詰め替え・切り分け）リポジトリ（D-143）

表は [transaction](../db-design/transaction-tables.md) の §11a-11b。新しい module `db::transfer_repo`（`src-tauri/src/db/transfer_repo.rs`）。在庫の変動は BIZ の `apply_stock_change` が `inventory_repo::insert_movement` で書き、この module は書かない。`inventory_repo` の `MovementType` に `Transfer`（`"transfer"`）、`ReferenceType` に `TransferRecord`（`"transfer_record"`）を足し、`parse_movement_type`・`parse_reference_type` に同じ値を足す（DB の CHECK と同じ値の集合。D-061・D-064）。入出庫履歴の一覧（下の `list_inventory_records`）は記録の種類の表に `transfer_record`（ヘッダ `transfer_records`・明細 `transfer_items`・日付 `transfer_date`・詳細の route `/inventory/transfer/records`）を 1 行足すだけで、件数は明細の数（入庫・廃棄と同じ）。一覧の振替専用の関数は作らない（作成の画面の「最近の振替」は `list_inventory_records` を種類で絞って読む。79）。

#### insert_transfer_record

**シグネチャ**:
```
fn insert_transfer_record(conn: &DbConnection, record: &NewTransferRecord) -> Result<i64, DbError>
```

**NewTransferRecord構造体**:
- transfer_date: String
- idempotency_key: String
- request_fingerprint: String

`idempotency_key` の UNIQUE に当たれば `DbError::DuplicateKey`（廃棄の `insert_disposal_record` と同じ。BIZ が再送の判定へ回す）。

#### insert_transfer_item

**シグネチャ**:
```
fn insert_transfer_item(conn: &DbConnection, item: &NewTransferItem) -> Result<(), DbError>
```

**NewTransferItem構造体**:
- transfer_record_id: i64
- product_code: String
- direction: TransferDirection（`"out"` / `"in"`。generated enum、D-061）
- quantity: i64（正の整数。向きは direction で持つ）

#### find_transfer_by_idempotency_key

**シグネチャ**:
```
fn find_transfer_by_idempotency_key(conn: &DbConnection, key: &str) -> Result<Option<(i64, String)>, DbError>
```

`(record_id, request_fingerprint)` を返す（§10.7 と同じ形）。

#### get_transfer_record_detail

**関数要求**: 振替の記録の詳細として、ヘッダ、明細、関連 `inventory_movements` を取得する。

**シグネチャ**:
```
fn get_transfer_record_detail(
    conn: &DbConnection,
    record_id: i64,
) -> Result<TransferRecordDetail, DbError>
```

**TransferRecordDetail構造体**:
- id: i64
- transfer_date: String
- status: String（`canceled_at` の有無で `"active"`・`"canceled"`。§10.5b、D-163）
- canceled_at: Option<String>
- created_at: String
- items: Vec<TransferRecordDetailItem>（減らす明細を先、同じ向きの中は明細の id の順）
- movements: Vec<MovementRecord>

**TransferRecordDetailItem構造体**:
- id: i64
- product_code: String
- product_name: String
- department_name: String
- stock_unit: ProductStockUnit
- direction: TransferDirection
- quantity: i64

**処理ステップ**:
1. transfer_records のヘッダを record_id で取得する。存在しない場合は DbError::NotFound
2. transfer_items を products / departments と JOIN し、商品名・部門名・単位を付ける（`parse_stock_unit`。一覧に無い値は読取りの error。SPEC-UNIT-D11）
3. inventory_movements から `reference_type='transfer_record'` かつ `reference_id=record_id` かつ `is_voided=0` の行を取得する
4. movements は BIZ 層で source link を補完するため、IO 層では `source=None` のまま返す

### 10.5b inventory_common — 記録の取消の列（D-163）

入庫・廃棄・振替の 3 つの header の取消の列（`canceled_at`。[transaction](../db-design/transaction-tables.md) §4-5 の「取消の列」）の読み書き。3 つの表で SQL が表の名前だけ違うので、表の名前を受ける関数を 1 つずつ持つ。`table` は呼ぶ側の literal（`receiving_records`・`disposal_records`・`transfer_records`）だけを渡し、入力から作らない。取り消せる種類と表の対応は BIZ の 1 か所の match が持つ（[31](31-biz-inventory-service.md) §12.6c）。

**シグネチャ**:
```
fn get_record_cancel(conn: &DbConnection, table: &'static str, record_id: i64) -> Result<Option<String>, DbError>
fn mark_record_canceled(conn: &DbConnection, table: &'static str, record_id: i64, canceled_at: &str) -> Result<usize, DbError>
fn record_status(canceled_at: Option<&str>) -> String
```

- `get_record_cancel`: その記録の `canceled_at`。記録が無ければ `DbError::NotFound`。3 つの詳細の読取り（§10.2〜§10.5a の `get_*_record_detail`）と BIZ の取消の手順 2 が使う。
- `mark_record_canceled`: `UPDATE {table} SET canceled_at = ? WHERE id = ? AND canceled_at IS NULL`。変えた行数（0 か 1）を返す（取消済みの行は変えない）。
- `record_status`: `canceled_at` が NULL なら `"active"`、値があれば `"canceled"`（[65](65-inventory-record-traceability.md) §65.4.1。詳細の `status` の唯一の置き場）。

#### void_movements_by_reference

**シグネチャ**:
```
fn void_movements_by_reference(conn: &DbConnection, reference_type: ReferenceType, reference_id: i64) -> Result<Vec<String>, DbError>
```

**処理**: 指定の記録の有効な movement を 1 文の UPDATE で `is_voided = 1` にし、触れた行の商品のキーを返す（重複は除かない）。movement の種類は条件に入れない。取消（[31](31-biz-inventory-service.md) §12.6c）が、返った商品を求め直す。

### 10.5c month_sheet_repo — 月の仕入れと廃棄（D-206）

**関数要求**: 月（`YYYY-MM`）に在庫に入れた入庫の明細と、捨てた廃棄の明細を返す。取り消した記録は除く。月の決まりは [31](31-biz-inventory-service.md) §12.6d。

**シグネチャ**:
```
fn list_month_receiving_lines(conn: &DbConnection, month: &str) -> Result<Vec<MonthStockLine>, DbError>
fn list_month_disposal_lines(conn: &DbConnection, month: &str) -> Result<Vec<MonthStockLine>, DbError>
```

**MonthStockLine構造体**:
- business_date: String（在庫に入れた日か、捨てた日）
- partner_name: Option<String>（問屋、無ければメーカー。廃棄はいつも None）
- product_name: String
- stock_unit: ProductStockUnit
- quantity: i64
- cost_price_centi: i64（記録した時の原価）
- line_cost_centi: String（IO は空の文字列で返し、BIZ が埋める）

- 入庫の日は、入庫記録と商品のキーで `inventory_movements` から 1 つ引く。同じ商品の明細が 2 つある記録には在庫の動きも 2 つあるので、直に結ぶと行が増える。
- 並びは、日付、明細の ID の順。

### 10.6a inventory_repo — 在庫数直接更新

#### update_stock_quantity

**関数要求**: products の写しの 4 項目（`stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`）を指定値で上書き更新する。呼ぶのは BIZ の `recompute_stock` だけ（上の「計数の置き場と在庫の求め直しの契約」）

**シグネチャ**:
```
fn update_stock_quantity(conn: &DbConnection, product_code: &str, stock: i64, range: Option<(i64, i64)>) -> Result<bool, DbError>
```

**設計判断**: product_repo::update_product(ProductUpdates { stock_quantity }) を使わず、inventory_repo に専用関数を配置する。理由:（1）stock_quantity更新は在庫変動ドメインの責務、（2）1カラムだけの更新にProductUpdates構造体を組み立てるのはオーバーヘッド

**処理ステップ**:
1. UPDATE products SET stock_quantity = ?1, stock_recheck = ?2（`range.is_some()`）, stock_range_low = ?3, stock_range_high = ?4（`range` の両端、`None` なら NULL）, updated_at = ?5 WHERE product_code = ?6
2. affected_rows == 1 → Ok(true)
3. affected_rows == 0 → Ok(false)

### 10.7 inventory_repo — 冪等性チェック

#### find_by_idempotency_key

**関数要求**: idempotency_key で各ヘッダテーブルを検索する。冪等性チェック用

**シグネチャ（表ごとに1関数）**:
```
fn find_receiving_by_idempotency_key(conn: &DbConnection, key: &str) -> Result<Option<(i64, String)>, DbError>
fn find_disposal_by_idempotency_key(conn: &DbConnection, key: &str) -> Result<Option<(i64, String)>, DbError>
```

**戻り値**: Some((record_id, request_fingerprint)) または None
