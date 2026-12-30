## 23. CMD-02〜05: 入出庫コマンド群 / CMD-06: 在庫照会コマンド群

### 23.1 モジュール構成

```
src-tauri/src/
  cmd/
    mod.rs               -- pub mod receiving_cmd 等を追加
    receiving_cmd.rs     -- 入庫コマンド（CMD-02）
    disposal_cmd.rs      -- 廃棄・破損コマンド（CMD-05）
    transfer_cmd.rs      -- 振替（詰め替え・切り分け）コマンド（CMD-13、§23.7a。D-143）
    inventory_cmd.rs     -- 在庫照会コマンド（CMD-06）
  biz/
    inventory_service/
      mod.rs             -- list系ラッパー3関数を追加
  db/
    product_repo.rs      -- get_stock_detail, list_low_stock_products を追加
    inventory_repo.rs    -- 在庫変動の履歴の 2 つの読取り（list_history_movements・list_history_counts）
```

---

### 23.2 CMD層の原則

[42](42-cmd-sales-stocktake.md) §22.2 による。

**商品のキー**: 応答の `product_code` は、画面が次の要求で送り返すためだけに持ち、描かない。番号は `jan_code` と `instore_code` を出す（[40](40-cmd-product.md)、D-214）。画面をつなぐ PR が、描いていないことを確かめる。

**list操作のレイヤー呼び出し**: list操作もCMD→BIZ→IOの順で呼び出す。BIZ層にはページパラメータのバリデーション + repo直呼び防止ラッパーを置く。

---

### 23.3 BizError → CmdError 変換

新規BizError variantの追加は不要。既存の変換ルール（40-cmd-product.md §5.3 + 42-cmd-sales-stocktake.md §22.3）で全コマンドのエラーをカバーできる。

CMD-02〜05で発生しうるBizError:

| BizError | CmdError.kind | 発生場面 |
|----------|--------------|---------|
| ValidationFailed(msg) | "validation" | 入力バリデーション（空items、不正日付等） |
| NotFound(msg) | "not_found" | 無い商品 |
| IdempotencyConflict(msg) | "idempotency_conflict" | 同一冪等キーで異なるリクエスト |
| DatabaseError(_) | "internal" | IO層エラー |

CMD-13（振替、§23.7a）も同じ 4 つ（D-143）。

CMD-06で発生しうるBizError:

| BizError | CmdError.kind | 発生場面 |
|----------|--------------|---------|
| NotFound(msg) | "not_found" | get_stock_detail: 無い商品 |
| ValidationFailed(msg) | "validation" | 一覧取得の不正なパラメータ |
| DatabaseError(_) | "internal" | IO層エラー |

---

### 23.4 CMD-02: 入庫コマンド群

#### 下書きと確定（CMD-02、D-191）

```rust
fn list_receiving_drafts(state: State<AppState>, view: String, page: u32) -> Result<Vec<DraftSummary>, CmdError>
fn get_receiving_draft(state: State<AppState>, id: String) -> Result<ReceivingDraft, CmdError>
fn save_receiving_draft(state: State<AppState>, req: DraftSave) -> Result<i64, CmdError>
fn set_receiving_draft_deleted(state: State<AppState>, id: String, revision: i64, deleted: bool) -> Result<i64, CmdError>
fn commit_receiving_draft(state: State<AppState>, req: DraftCommit) -> Result<CommittedReceipt, CmdError>
```

- `list_receiving_drafts`（view は active〈入力中〉・deleted・committed。最終更新の新しい順、同時刻はID順。ページは1から、1ページは既存の PAGINATION_MAX_PER_PAGE 件）と `get_receiving_draft`（ID）は [保存状態](../db-design/transaction-tables.md) と版を返す。確定済みでは、確定の応答と下書きの `record_id` の一致を確かめる。読込み不能を0件にしない。一覧では、中身か形式の版を読めない 1 件も、ID・版・状態を返し、届いた日と品名は空、行数は 0 にする。1 件のために一覧の全部を失わないためで、誤りは `get_receiving_draft` が返し、上書きは今までどおり断る。既存行の `auto_numbers` は自動選択した番号の集合。入力中の詳細の `review_row_ids` は、再確認する行の ID を返す。照合成功で変更がなければ空配列、候補の照合失敗は null とし、入力の表示を保ち確定を止めて再試行を案内する。
- `save_receiving_draft` はID・期待する版・入力を受けて保存後の版を返す。入力は、届いた日（既定は今日）・問屋・取引先・備考（3 つとも任意）、行ID、商品名、既存の商品キー・表示単位・自動追加の根拠（[31 §12.3](31-biz-inventory-service.md)）または新規商品欄・JAN確認状態、数量・実原価の文字列、通常原価を手で指定した印、編集中の追加行。操作の見た目や検索結果、再送用の確定番号は保存しない。削除・復帰は `set_receiving_draft_deleted` でID・期待する版・削除先か復帰先かを明示する。
- `commit_receiving_draft` はID・保存した版・確定のキー・別品の確認集合・2 つの答え（`year_answer`・`count_answers`。31 §12.3）を受ける。未完成の入力や別の版の確定を拒否する。商品の登録は [40](40-cmd-product.md)、入庫結果は §23.4 と同じ。既存の `ReceivingItemInput.product_code` は必須のまま。誤りは対象行・欄・原因、競合は再読込み、再送の見分け方は [31](31-biz-inventory-service.md) に従う。
- 一覧の要約は ID・版・状態・更新日時・届いた日・問屋ID（任意）・主な品名・行数。取得は入力と状態に加え、確定済みなら `CommittedReceipt`（入庫結果・登録した商品）を返す。保存と削除・復帰は更新後の版を返す。読取り、版の照合と遷移は BIZ-02 が担当し、IO が一覧・詳細の取得と条件付きの書込みを行う。
- [40](40-cmd-product.md) と共通で不正入力は validation、異なる版や再送の不一致は idempotency_conflict、DB 障害は internal に変換する。既存の業務エラーの区別を保つ。読取不能や想定外の応答を確定失敗と断定しない。
- §23.13 の両登録と bindings の再生成を行う。UI の文字列を途中で浮動小数に変えず、確定時に個数・cm、売価は円・原価は1/100円の整数へ変換する。型・範囲・往復は Rust と生成型の両側で検査する。

#### read_receiving_questions

**関数要求**: 仕入れを在庫に入れる前に聞くことを読む（D-204。読取りだけ）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
fn read_receiving_questions(
    state: State<AppState>,
    wholesaler_id: Option<i64>,
    receiving_date: String,
    product_codes: Vec<String>,
) -> Result<ReceivingQuestions, CmdError>
```

**処理ステップ**: state.db.lock() で接続を取り、`biz::inventory_service::receiving_questions`（[31](31-biz-inventory-service.md) §12.3。出力の型も同じ所）の結果をそのまま返す。`create_receiving` か `commit_receiving_draft` が field `receiving_questions` の `validation` で断ったら、画面は読み直して聞く。

#### create_receiving

**関数要求**: 入庫記録を作成し、在庫を更新する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn create_receiving(
    state: State<AppState>,
    req: ReceivingCreateRequest,
) -> Result<ReceivingCreateResult, CmdError>
```

**入力型**: BIZ層の `ReceivingCreateRequest` をそのまま使用
```
struct ReceivingCreateRequest {
    idempotency_key: String,
    supplier_id: Option<i64>,
    receiving_date: String,       // YYYY-MM-DD
    wholesaler_id: Option<i64>,   // 納品書の問屋（D-178）
    note: Option<String>,
    items: Vec<ReceivingItemInput>,
    year_answer: Option<YearAnswer>,  // 聞かれたときだけ（D-204）
    count_answers: Vec<CountAnswer>,  // 聞かれた計数ごとに 1 つ（D-204）
}
struct YearAnswer { cutoff: String, next_year: bool }
struct CountAnswer { count_id: i64, included: bool }
struct ReceivingItemInput {
    product_code: String,
    quantity: i64,
    cost_price_centi: i64,
}
```

**出力型**: BIZ層の `ReceivingCreateResult` をそのまま使用
```
struct ReceivingCreateResult {
    record_id: i64,
    created: bool,
    idempotent_replay: bool,
    stock_warnings: Vec<String>,
    cost_diffs: Vec<CostDiff>,
}
struct CostDiff {
    product_code: String,
    product_name: String,
    master_cost_price_centi: i64,
    received_cost_price_centi: i64,
}
```

`cost_diffs` は SPEC-PRV-D8 / REQ-209 の field 追加だけであり、既存 field の意味・名称は変えない。既存 consumer は `cost_diffs` を無視できる。新 consumer の UI-02 は保存成功時だけ読み、idempotent replay の空配列ではダイアログを出さない。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&mut conn`）
2. biz::inventory_service::create_receiving(&mut conn, req) を呼ぶ
3. Ok → ReceivingCreateResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**入力例**:
```json
{
  "req": {
    "idempotency_key": "recv-20260321-001",
    "supplier_id": 1,
    "receiving_date": "2026-03-21",
    "note": "定期入荷",
    "items": [
      { "product_code": "4976383262108", "quantity": 12, "cost_price_centi": 11100 },
      { "product_code": "4976383262207", "quantity": 8, "cost_price_centi": 11100 }
    ],
    "year_answer": null,
    "count_answers": []
  }
}
```

**出力例**:
```json
{
  "record_id": 5,
  "created": true,
  "idempotent_replay": false,
  "stock_warnings": []
}
```

---

#### list_receivings

**関数要求**: 入庫記録の一覧をページング取得する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
fn list_receivings(
    state: State<AppState>,
    page: u32,
    per_page: u32,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<PaginatedResult<ReceivingRecordWithSupplier>, CmdError>
```

**入力パラメータ**（個別引数方式。CMD層で `ListQuery` を組み立ててBIZ層に渡す）:
- `page: u32` — 1始まり
- `per_page: u32` — 上限200（BIZ層でバリデーション）
- `date_from: Option<String>` — YYYY-MM-DD
- `date_to: Option<String>` — YYYY-MM-DD

**出力型**: `PaginatedResult<ReceivingRecordWithSupplier>`
```
struct ReceivingRecordWithSupplier {
    id: i64,
    supplier_id: Option<i64>,
    supplier_name: Option<String>,
    receiving_date: String,
    note: Option<String>,
    created_at: String,
    canceled_at: Option<String>,   // 取消の日時。有効なら None（§23.7b、D-163）
    item_count: i64,               // 明細の数
    piece_total: i64,              // 個数の商品の、数の和
    length_total_cm: i64,          // m の商品の、長さの和（cm）
}
```

**実行の thread**: `list_receivings`・`get_receiving_record`・`read_receiving_questions` は `#[tauri::command(async)]`（[52](52-ui-write.md) の UI-WRITE-D5）。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. 個別パラメータから `ListQuery { page, per_page, date_from, date_to }` を組み立てる
3. biz::inventory_service::list_receivings(&conn, &query) を呼ぶ
4. Ok → PaginatedResult をそのまま返す
5. Err(BizError) → CmdError に変換して返す

**入力例**:
```json
{
  "page": 1,
  "per_page": 20,
  "date_from": "2026-03-01",
  "date_to": null
}
```

**出力例**:
```json
{
  "items": [
    {
      "id": 5,
      "supplier_id": 1,
      "supplier_name": "ハマナカ",
      "receiving_date": "2026-03-21",
      "note": "定期入荷",
      "created_at": "2026-03-21T10:30:00"
    }
  ],
  "total_count": 12,
  "page": 1,
  "per_page": 20
}
```

---

### 23.7 CMD-05: 廃棄・破損コマンド群

#### create_disposal

**関数要求**: 廃棄・破損記録を作成し、在庫を減少させる

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // 画面が待つ間に窓を止めない（52 の UI-WRITE-D5）
fn create_disposal(
    state: State<AppState>,
    req: DisposalCreateRequest,
) -> Result<DisposalCreateResult, CmdError>
```

**入力型**: BIZ層の `DisposalCreateRequest` をそのまま使用
```
struct DisposalCreateRequest {
    idempotency_key: String,
    disposal_date: String,        // YYYY-MM-DD
    items: Vec<DisposalItemInput>,
}
struct DisposalItemInput {
    product_code: String,
    quantity: i64,
    cost_price_centi: i64,
}
```

**出力型**: BIZ層の `DisposalCreateResult` をそのまま使用
```
struct DisposalCreateResult {
    record_id: i64,
    created: bool,
    idempotent_replay: bool,
    stock_warnings: Vec<String>,
}
```

**処理ステップ**: create_receiving と同パターン

---

#### list_disposals

**関数要求**: 廃棄記録の一覧をページング取得する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_disposals(
    state: State<AppState>,
    page: u32,
    per_page: u32,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<PaginatedResult<DisposalRecordSummary>, CmdError>
```

**出力型**: `PaginatedResult<DisposalRecordSummary>`
```
struct DisposalRecordSummary {
    id: i64,
    disposal_date: String,
    created_at: String,
    canceled_at: Option<String>,   // 取消の日時。有効なら None（§23.7b、D-163）
}
```

**処理ステップ**: list_receivings と同パターン（BIZ経由）

---

#### list_inventory_records

**関数要求**: 入出庫履歴ハブ `/inventory/records` 用に、業務記録をヘッダ単位でページング取得する。入庫・廃棄/破損・振替・棚卸しの 4 種を実データとして返す。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_inventory_records(
    state: State<AppState>,
    query: InventoryRecordQuery,
) -> Result<PaginatedResult<InventoryRecordSummary>, CmdError>
```

**入力型**: BIZ層の `InventoryRecordQuery` をそのまま使用
```
struct InventoryRecordQuery {
    record_type: Option<String>,      // None | "all" | "receiving_record" | "disposal_record" | "transfer_record" | "stocktake"（"transfer_record" は振替。§23.7a、D-143）
    date_from: Option<String>,        // YYYY-MM-DD
    date_to: Option<String>,          // YYYY-MM-DD
    record_id: Option<i64>,
    product_keyword: Option<String>,  // 元JAN / 店内コード / 商品名
    department_id: Option<i64>,
    status: Option<String>,           // None は "all" 相当 | "all" | "active" | "canceled" | "in_progress" | "replaced"
    page: u32,
    per_page: u32,
}
```

**出力型**:
```
struct InventoryRecordSummary {
    record_type: String,
    record_id: i64,
    business_date: String,
    representative_item: String,       // 明細が無ければ "明細なし"（進行中の棚卸しを含む）
    item_count: i64,
    status: String,
    created_at: String,
    detail_route: String,
}
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::inventory_service::list_inventory_records(&conn, &query) を呼ぶ
3. Ok → PaginatedResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**制約**: `record_type` が未指定または `all` の場合は 4 種を返す。status は None を `all` とみなし、`all` / `active` / `canceled` / `in_progress` / `replaced` の 5 値を許容する。未対応の record_type / status は BIZ 層で validation error にする。

---

#### get_receiving_record

**関数要求**: 入庫記録詳細を取得し、明細、原価合計、関連在庫変動を表示できる形で返す。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
fn get_receiving_record(
    state: State<AppState>,
    record_id: i64,
) -> Result<ReceivingRecordDetail, CmdError>
```

**出力型**:
```
struct ReceivingRecordDetail {
    id: i64,
    receiving_date: String,
    supplier_id: Option<i64>,
    supplier_name: Option<String>,
    note: Option<String>,
    status: String,                // "active" | "canceled"（canceled_at の有無。§23.7b）
    canceled_at: Option<String>,
    created_at: String,
    items: Vec<ReceivingRecordDetailItem>,
    total_cost: i64,
    movements: Vec<MovementRecord>,
}
```

明細の `stock_before`・`stock_after` は、入れた時の在庫の前と後（[21](21-io-inventory-repo.md) §10.2）。明細の `stock_unit` は `ProductStockUnit`、行の金額は 1/100 円の十進の文字列 `line_cost_centi`、合計の `total_cost` は円の整数（D-113）。明細の原価は `cost_price_centi`（1/100 円。原価の lane、D-128）。[31](31-biz-inventory-service.md) の「単位と原価の精度の契約」と [共通規則](10-common-rules.md) SPEC-UNIT-D5・D6・D11。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::inventory_service::get_receiving_record(&conn, record_id) を呼ぶ
3. Ok → ReceivingRecordDetail をそのまま返す
4. Err(BizError::NotFound) → CmdError.kind="not_found" に変換して返す
5. Err(other) → CmdError に変換して返す

---

#### get_disposal_record

**関数要求**: 廃棄・破損記録詳細を取得し、明細、ロス原価合計、関連在庫変動を表示できる形で返す。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // 画面が待つ間に窓を止めない（52 の UI-WRITE-D5）
fn get_disposal_record(
    state: State<AppState>,
    record_id: i64,
) -> Result<DisposalRecordDetail, CmdError>
```

**出力型**:
```
struct DisposalRecordDetail {
    id: i64,
    disposal_date: String,
    status: String,                // "active" | "canceled"（canceled_at の有無。§23.7b）
    canceled_at: Option<String>,
    created_at: String,
    total_loss_cost: i64,
    items: Vec<DisposalRecordDetailItem>,
    movements: Vec<MovementRecord>,
}

struct DisposalRecordDetailItem {
    id: i64,
    product_code: String,
    product_name: String,
    department_name: String,
    stock_unit: ProductStockUnit,
    quantity: i64,
    cost_price_centi: i64,
    line_loss_cost_centi: String, // 1/100 円の整数の十進の文字列
}
```

`line_loss_cost_centi` は BIZ が求め、`total_loss_cost` は円の整数（D-113）。明細の原価は `cost_price_centi`（1/100 円。原価の lane、D-128）。[31](31-biz-inventory-service.md) の「単位と原価の精度の契約」と [共通規則](10-common-rules.md) SPEC-UNIT-D5・D6・D11。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::inventory_service::get_disposal_record(&conn, record_id) を呼ぶ
3. Ok → DisposalRecordDetail をそのまま返す
4. Err(BizError::NotFound) → CmdError.kind="not_found" に変換して返す
5. Err(other) → CmdError に変換して返す

---

#### get_month_stock_sheet

**関数要求**: 月の仕入れと廃棄の紙に要る行と合計を返す（[31](31-biz-inventory-service.md) §12.6d、D-206）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_month_stock_sheet(
    state: State<AppState>,
    month: String,                 // YYYY-MM
) -> Result<MonthStockSheet, CmdError>
```

**出力型**: BIZ層の `MonthStockSheet`。行は IO層の `MonthStockLine`（[21](21-io-inventory-repo.md) §10.5c）
```
struct MonthStockSheet {
    receivings: Vec<MonthStockLine>,
    receiving_total: i64,          // 円、税抜
    disposals: Vec<MonthStockLine>,
    disposal_total: i64,           // 円、税抜
}
```

**処理ステップ**: get_disposal_record と同パターン。月の形の誤りは `validation`

---

### 23.7a CMD-13: 振替（詰め替え・切り分け）コマンド群（D-143）

BIZ は [31](31-biz-inventory-service.md) §12.6b、IO は [21](21-io-inventory-repo.md) §10.5a、画面は 79。一覧の command は作らない: 作成の画面の「最近の振替」と入出庫履歴は `list_inventory_records`（§23.7）に `record_type: "transfer_record"` を渡して読む（§23.7 の `list_inventory_records` の受ける種別に `transfer_record` がある）。

#### create_transfer

**関数要求**: 振替の記録を作成し、減らす商品の在庫を減らし、増やす商品の在庫を増やす

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn create_transfer(
    state: State<AppState>,
    req: TransferCreateRequest,
) -> Result<TransferCreateResult, CmdError>
```

**入力型**: BIZ層の `TransferCreateRequest` をそのまま使用
```
struct TransferCreateRequest {
    idempotency_key: String,
    transfer_date: String,          // YYYY-MM-DD
    items: Vec<TransferItemInput>,
}
struct TransferItemInput {
    product_code: String,
    direction: TransferDirection,   // "out" | "in"
    quantity: i64,                  // 正の整数。在庫の数量の単位（長さは cm）
}
```

**出力型**: BIZ層の `TransferCreateResult` をそのまま使用（`DisposalCreateResult` と同じ 4 field）

**処理ステップ**: create_disposal と同パターン（`state.db.lock()` → `biz::inventory_service::create_transfer(&mut conn, req)`。`ValidationFailed` → `validation`、`NotFound` → `not_found`、`IdempotencyConflict` → `idempotency_conflict`。§23.3）

#### get_transfer_record

**関数要求**: 振替の記録の詳細を取得し、明細（向きと単位つき）と関連在庫変動を表示できる形で返す。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn get_transfer_record(
    state: State<AppState>,
    record_id: i64,
) -> Result<TransferRecordDetail, CmdError>
```

**出力型**: IO の `TransferRecordDetail`（[21](21-io-inventory-repo.md) §10.5a。`stock_unit` は `ProductStockUnit`、`direction` は `TransferDirection`。SPEC-UNIT-D11）

**処理ステップ**: get_disposal_record と同パターン（NotFound → `not_found`）

**登録（§23.13）**: 2 つの command を `lib.rs` の `collect_commands!` と `generate_handler!` に足し、`cargo run --bin generate_bindings` で `src/lib/bindings.ts` を作り直す（`TransferCreateRequest`・`TransferItemInput`・`TransferCreateResult`・`TransferRecordDetail`・`TransferRecordDetailItem`・`TransferDirection` が出て、`MovementType` と `ReferenceType` の union に `"transfer"`・`"transfer_record"` が入る）。

---

### 23.7b 入出庫の記録の取消コマンド（D-163）

BIZ は [31](31-biz-inventory-service.md) §12.6c、画面は [65](65-inventory-record-traceability.md) §65.5b。

#### cancel_inventory_record

**関数要求**: 入庫・廃棄・振替の記録を取り消す

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // 下の「実行の thread」
#[specta::specta]
fn cancel_inventory_record(
    state: State<AppState>,
    record_type: ReferenceType,     // "receiving_record" | "disposal_record" | "transfer_record"（"stocktake" は validation。下の「受け方」）
    record_id: i64,
) -> Result<RecordCancelResult, CmdError>
```

**出力型**: BIZ層の `RecordCancelResult { stock_warnings, stocks }`（31 §12.6c）

**実行の thread**: `#[tauri::command(async)]` で定義し、取消の transaction（DB の Mutex の待ちと、複数の商品の求め直し）を main thread で動かさない。画面は応答を待つ間 `inventory-record-cancel` の close の止めを持ち、main thread で動く間は native の window の close に確認の窓を出せないため（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5 の 8）。形は [43](43-cmd-settings-log.md) §43.8.2 の「実行の thread」と同じで、関数は sync のまま `(async)` を付ける。test は `crate::cmd::assert_commands_run_off_main_thread` で固定する。

**処理ステップ**: create_disposal と同パターン（`state.db.lock()` → `biz::inventory_service::cancel_inventory_record(&mut conn, record_type, record_id)`。`ValidationFailed` → `validation`、`NotFound` → `not_found`。§23.3）

**`record_type` の受け方**: `ReferenceType`（`src-tauri/src/db/inventory_repo.rs`）は command の入力にするので `serde::Deserialize`（`rename_all = "snake_case"`）も持つ。error の境: 定義のある 4 つの値のうち取り消せない `stocktake` は BIZ に届いて `validation`（31 §12.6c の手順 1）。定義に無い文字列は Tauri の引数の変換で拒まれて BIZ に届かず、`CmdError` の kind を持たない invoke の error になる（生成した TS の型は 4 つの値の union なので、画面からは送らない）。

**詳細の DTO**: `get_receiving_record`・`get_disposal_record`・`get_transfer_record` の結果は `canceled_at: Option<String>` を持ち、`status` は `canceled_at` の有無で `"active"`・`"canceled"`。`list_receivings`・`list_disposals` の行も `canceled_at: Option<String>` を持つ。`list_inventory_records` の 3 つの種類の `status` は `canceled_at` から決める（65 §65.4.1）。

**登録（§23.13）**: `lib.rs` の `collect_commands!` と `generate_handler!` に足し、`cargo run --bin generate_bindings` で `src/lib/bindings.ts` を作り直す（`cancelInventoryRecord`・`RecordCancelResult` と上の DTO の field が出る）。

#### preview_record_cancel

**関数要求**: 記録を取り消したら在庫がいくつになるかを、書かずに返す（取り消す前のダイアログが使う。[52](52-ui-write.md) の UI-WRITE-D12）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
#[specta::specta]
fn preview_record_cancel(
    state: State<AppState>,
    record_type: ReferenceType,
    record_id: i64,
) -> Result<RecordCancelResult, CmdError>
```

**処理ステップ・error・実行の thread・登録**: `cancel_inventory_record` と同じ。呼ぶのは `biz::inventory_service::preview_record_cancel`。

---

### 23.8 CMD-06: 在庫照会コマンド群

#### get_stock_detail

> 対応仕様: REQ-301

**関数要求**: 商品の在庫詳細情報を取得する（最終入庫日を含む）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_stock_detail(
    state: State<AppState>,
    product_code: String,
) -> Result<StockDetail, CmdError>
```

**出力型（新規）**:
```
struct StockDetail {
    product: ProductWithRelations,
    last_receiving_date: Option<String>,  // 最終入庫日（YYYY-MM-DD）
}
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::product_service::get_stock_detail(&conn, &product_code) を呼ぶ
3. Ok → StockDetail をそのまま返す
4. Err(BizError::NotFound) → CmdError { kind: "not_found" }
5. Err(other) → CmdError に変換

**入力例**:
```json
{
  "product_code": "4976383262108"
}
```

**出力例**:
```json
{
  "product": {
    "product_code": "4976383262108",
    "jan_code": "4976383262108",
    "name": "ハマナカ アミアミ極太 col.42",
    "department_id": 3,
    "selling_price": 648,
    "cost_price_centi": 11100,
    "stock_quantity": 14,
    "stock_unit": "pcs",
    "is_discontinued": false,
    "department_name": "毛糸",
    "supplier_name": "ハマナカ"
  },
  "last_receiving_date": "2026-03-21"
}
```

---

#### list_low_stock

> 対応仕様: REQ-302

**関数要求**: 在庫が閾値以下の商品を一覧取得する。数量の種類（個数・長さ）ごとに異なる閾値を適用する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_low_stock(
    state: State<AppState>,
    include_discontinued: bool,
) -> Result<Vec<ProductWithRelations>, CmdError>
```

**入力型**:
```
include_discontinued: bool   // true=廃番含む、false=廃番除外
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::product_service::list_low_stock(&conn, include_discontinued) を呼ぶ
   - BIZ層内部で system_repo::get_setting で `stock_low_threshold`（個数の単位用）と `stock_low_threshold_fabric`（長さの単位用）を取得
   - product_repo::list_low_stock_products に、単位の 2 つの並びと閾値を渡す
3. Ok → Vec<ProductWithRelations> をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**設計判断 — 閾値をCMD層に渡さない理由**: 閾値はapp_settings（DB）に格納されている。CMD層が閾値を取得してIO層に渡す構造だとCMD層がDBに2回アクセスすることになる。BIZ層で閾値取得とクエリを一括で行う方がシンプル。

**入力例**:
```json
{
  "include_discontinued": false
}
```

**出力例**:
```json
[
  {
    "product_code": "4976383262108",
    "name": "ハマナカ アミアミ極太 col.42",
    "stock_quantity": 2,
    "stock_unit": "pcs",
    "department_name": "毛糸"
  },
  {
    "product_code": "NU-0015",
    "name": "リバティ柄 タナローン",
    "stock_quantity": 300,
    "stock_unit": "m",
    "department_name": "布"
  }
]
```
※ 上記例ではpcs閾値=3, cm閾値=500の場合。stock_quantity=2 <= 3、stock_quantity=300 <= 500 でヒット

---

#### list_movements

**関数要求**: 商品別の在庫変動の履歴（movement と計数）をフィルタ付きでページング取得する。計数（`stock_counts`）は movement を作らないので、商品の movement と計数を 1 つの履歴に混ぜ、並びの鍵の順で返す（D-118。[ADR](../adr/2026-10-16-stocktake-count-placement.md) SPEC-STK-CNT-D1・D12 と [65](65-inventory-record-traceability.md) の D-118 の節の 1 つ目の項の CMD-06 の側）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_movements(
    state: State<AppState>,
    query: MovementQuery,
) -> Result<PaginatedResult<StockHistoryItem>, CmdError>
```

**入力型**:
```
struct MovementQuery {
    product_code: String,
    date_from: Option<String>,        // YYYY-MM-DD（業務日）
    date_to: Option<String>,          // YYYY-MM-DD（業務日）
    movement_type: Option<MovementType>, // "receiving" | "disposal" | "transfer" | "stocktake"
    page: u32,
    per_page: u32,
}
```

**出力型**:
```
struct StockHistoryItem {
    kind: StockHistoryKind,           // "movement" | "count"
    business_date: String,            // movement の業務日か計数の日付
    saved_at: String,                 // movement の created_at か計数の counted_at
    movement: Option<MovementRecord>, // kind が movement のときだけ Some
    count: Option<StockCountHistory>, // kind が count のときだけ Some
}
struct StockCountHistory {
    id: i64,
    count_value: i64,
    stock_unit: ProductStockUnit,     // 計数の商品の今の products.stock_unit
    stocktake_id: Option<i64>,        // この計数で評価した棚卸しのうち、いちばん新しいもの
    change: Option<i64>,              // 数えた数 − 数える直前の帳簿の在庫（35 の count_change）。直前の在庫が範囲なら None
    source: Option<MovementSourceLink>, // stocktake_id があるときだけ Some
}
struct MovementRecord {               // 形は変えない（業務記録の詳細の movements と同じ型）
    id: i64,
    product_code: String,
    movement_type: MovementType,
    quantity: i64,
    stock_after: i64,
    reference_type: Option<ReferenceType>,
    reference_id: Option<i64>,
    source: Option<MovementSourceLink>,
    note: Option<String>,
    created_at: String,
}
struct MovementSourceLink {
    label: String,
    route: String,
}
```

- 出力: `kind` は generated literal union（D-061）。`saved_at` は movement の `created_at` か計数の `counted_at`（どちらも PC の時刻の `%Y-%m-%dT%H:%M:%S`）。`stock_unit` は計数の商品の今の単位で、画面は計数の値をこの単位で描く（商品情報の取得〈`get_stock_detail`〉だけが失敗しても、長さの商品の計数 450 を「4.5 m」と出せる）。計数の `source` は label「棚卸し #{id}」、route `/stocktake/records/{id}`（§23.10 の source の解決の棚卸しの行と同じ）。`MovementRecord` の形は変えない（業務日は履歴の行が持つ）。`total_count` は絞り込みの後の movement と計数の合計。
- 並び: 新しい順。鍵は業務日で、同じ日の中は、初期在庫（`reference_type` が NULL で `movement_type` が `receiving`。ADR D9）がいちばん古く、その後は `saved_at` の順。同じなら movement を計数より前、id の順を足して全順序にする。順は表示のためだけに使い、計数に入っているかを示さない（ADR D1）。`stock_after` は保存した時点の写しのまま並べ直さない（65）。
- 絞り込み: `date_from`・`date_to` は `business_date` の両端を含む範囲で、movement と計数の両方に当てる（並びと同じ軸。保存の時刻では絞らない）。BIZ が値を [31](31-biz-inventory-service.md) の `validate_business_date` で確かめ、外れたら `ValidationFailed`（何も読まない）。`movement_type` が None なら movement と計数の全部、`stocktake` なら `movement_type = 'stocktake'` の movement と計数（計数は棚卸しの数の記録）、ほかの値ならその種類の movement だけ（計数を含めない）。`is_voided = 1` の movement は出さない。取り消した計数も出さない。ページの検査（page ≥ 1、1 ≤ per_page ≤ 200）は BIZ。
- 合成の置き場: BIZ（§23.10 の `read_history`）。IO は §23.9 の 2 つの読取り（どちらも `pub(crate)` で、並べない）を持つ。BIZ が鍵で並べ、件数を数え、ページを切り、`source` を補う。初期在庫の印の SQL の式は `inventory_repo` の 1 つの定数にし、求め直しの読取り（[21](21-io-inventory-repo.md) の `list_ledger_movements_for_product`）と共有する。理由: 鍵を SQL の `ORDER BY` に写すと、同じ規則を Rust と SQL の 2 か所に持つ。1 商品の履歴を全部読んでから並べるので、読む量は 1 商品の行の数に比例する（単店舗の 1 商品で数千行までを見込む。越えて遅くなれば、鍵を列にした SQL の並べ替えへ移す）。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::inventory_service::list_movements(&conn, &query) を呼ぶ
3. Ok → PaginatedResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**設計判断 — is_voided=0 の暗黙フィルタ**: IO層の movement の読取りで `WHERE is_voided = 0` を常に付与する。取り消した記録の変動は返さない。

**全商品の履歴との共有**: 並べて切る処理は `list_stock_history`（次の項）と 1 つの関数を使う。この command の引数と応答は変えない。`MovementQuery` の商品のキーを任意にすると、渡し忘れが全商品の結果に化けるからだ。

**設計判断 — source link の責務**: IO層は movement の `reference_type/reference_id` と計数の `stocktake_id` を取得し、BIZ層が `source` を解決する。既知の `reference_type` は `label` と `route` を返す。`reference_type` または `reference_id` が NULL、または未知の値の場合は movement 行を残したまま `source=None` にする。棚卸しの評価に使っていない計数（進行中の棚卸しで打った数を含む）は `source=None`。

今の code（`resolve_movement_source`）が返す値は次の 4 種。`label` は「{名} #{ID}」、`route` は「{前半}/{ID}」。

| reference_type | label の名 | route の前半 |
|---|---|---|
| `receiving_record` | 入庫記録 | `/inventory/receiving/records` |
| `disposal_record` | 廃棄・破損 | `/inventory/disposal/records` |
| `transfer_record` | 詰め替え・切り分け | `/inventory/transfer/records` |
| `stocktake` | 棚卸し | `/stocktake/records` |

**enum 契約化（D-061 / D-064）**: `movement_type` / `reference_type` は DB 層 enum（MovementType/ReferenceType）を generated enum として wire 露出する（reference_type は Option）。値・wire 表現・分岐意味論は不変で、不明な reference_type のみ REQ-303 に従って None へ fallback する。`StockHistoryKind` も generated enum（`"movement" | "count"`）。

**入力例**:
```json
{
  "query": {
    "product_code": "4976383262108",
    "date_from": "2026-03-01",
    "date_to": "2026-03-31",
    "movement_type": null,
    "page": 1,
    "per_page": 50
  }
}
```

**出力例**:
```json
{
  "items": [
    {
      "kind": "movement",
      "business_date": "2026-03-23",
      "saved_at": "2026-03-23T19:45:00",
      "movement": {
        "id": 42,
        "product_code": "4976383262108",
        "movement_type": "disposal",
        "quantity": -3,
        "stock_after": 14,
        "reference_type": "disposal_record",
        "reference_id": 3,
        "source": {
          "label": "廃棄・破損 #3",
          "route": "/inventory/disposal/records/3"
        },
        "note": null,
        "created_at": "2026-03-23T19:45:00"
      },
      "count": null
    },
    {
      "kind": "count",
      "business_date": "2026-03-23",
      "saved_at": "2026-03-23T20:10:00",
      "movement": null,
      "count": {
        "id": 4,
        "count_value": 14,
        "stock_unit": "pcs",
        "stocktake_id": 2,
        "change": 0,
        "source": {
          "label": "棚卸し #2",
          "route": "/stocktake/records/2"
        }
      }
    }
  ],
  "total_count": 8,
  "page": 1,
  "per_page": 50
}
```

---

#### list_stock_history

**関数要求**: 全商品の在庫の動き（movement と計数）を、商品・業務日・分類で絞り、新しい順にページング取得する。見る画面は [56](56-ui-history.md)

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // 画面が待つ間に窓を止めない（52 の UI-WRITE-D5）
fn list_stock_history(
    state: State<AppState>,
    query: StockHistoryQuery,
) -> Result<PaginatedResult<StockHistoryRow>, CmdError>
```

**入力型**:
```
struct StockHistoryQuery {
    product_codes: Option<Vec<String>>, // どれかに完全一致。None は全部の商品、空の並びは 0 件
    date_from: Option<String>,        // YYYY-MM-DD（業務日）
    date_to: Option<String>,          // YYYY-MM-DD（業務日）
    group: Option<StockHistoryGroup>,
    page: u32,
    per_page: u32,
}
```

**出力型**:
```
struct StockHistoryRow {
    group: StockHistoryGroup,         // "received" | "disposed" | "transferred" | "adjusted" | "stocktaken" | "registered"
    product_code: String,
    product_name: String,
    stock_unit: ProductStockUnit,     // 商品の今の単位
    item: StockHistoryItem,           // list_movements の行と同じ
}
```

- 分類: `group` は BIZ が下の表で行ごとに 1 つ決め、絞り込みも同じ値で行う。DB の値から画面が決めると、絞り込みと表示で規則が 2 つになるからだ。売れた・返品の分類は、会計の明細から在庫を求める L6 で足す。

| `group` | 何があったか | 入る行 |
|---|---|---|
| `received` | 仕入れた | `receiving` のうち、登録したときの数でない行 |
| `disposed` | 廃棄・破損 | `disposal` |
| `transferred` | 詰め替え・切り分け | `transfer`（いくつかの商品を 1 つに詰めた記録も入る。台帳 TD-686） |
| `adjusted` | 数を直した | 棚卸しの評価に使っていない計数。進行中の棚卸しで打った数も、終えるまではここに入る |
| `stocktaken` | 棚卸し | 終えた棚卸しの評価に使った計数と、`stocktake` の変動（数えていない商品をまとめて 0 にした記録も入る） |
| `registered` | 登録したときの数 | 元の記録が無い `receiving`（`INITIAL_STOCK_SQL`） |

- 商品: 打った字に合う商品は、画面が読んである全部の商品から選び、キーの並びで渡す（56 の UI-HIST-D2、D-226）。裏側は検索語を受けない。
- 検査: ページと日付は `list_movements` と同じ。`product_codes` も `date_from` も無い要求は `ValidationFailed` にし、全商品・全期間を黙って読まない。
- 並び・`is_voided = 1` と取り消した計数を出さないこと・`source`・`total_count` は `list_movements` と同じ。
- 前の在庫は返さない。数えた後に入れても、もう数えてあると答えた仕入れと、数えた日より前の日付の廃棄・振替は、在庫を動かさないので（[在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md) の D3、D-204）、`stock_after − quantity` は実際に無かった数になることがある。
- 読む量: 商品を決めれば、その商品の分だけを読む。決めなければ期間の分を読む。条件に合う行は全部メモリに載せ、並べてからページを切る。店の PC での速さは未実測。遅ければ、`list_movements` と同じく、鍵を列にした SQL の並べ替えへ移す。

**処理ステップ**:
1. state.db.lock() でDB接続を取得（`&conn`）
2. biz::inventory_service::list_stock_history(&conn, &query) を呼ぶ
3. Ok → PaginatedResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

---

### 23.9 CMD-06用 IO層新規関数

CMD-06の照会のコマンドが呼び出すIO層関数。既存のリポジトリファイルに追加する。

#### product_repo::get_stock_detail

**関数要求**: 商品の在庫詳細を、最終入庫日付きで取得する

**シグネチャ**:
```
fn get_stock_detail(
    conn: &DbConnection,
    product_code: &str,
) -> Result<StockDetail, DbError>
```

**SQL概要**:
```sql
SELECT p.*, d.name AS dept_name, s.name AS supplier_name,
       (SELECT MAX(rr.receiving_date)
        FROM receiving_items ri
        JOIN receiving_records rr ON ri.receiving_record_id = rr.id
        WHERE ri.product_code = p.product_code) AS last_receiving_date
FROM products p
LEFT JOIN departments d ON p.department_id = d.id
LEFT JOIN suppliers s ON p.supplier_id = s.id
WHERE p.product_code = ?1
```

**エラー**: 商品が見つからない場合は `DbError::NotFound` を返す。

---

#### product_repo::list_low_stock_products

**関数要求**: 在庫が閾値以下の商品を一覧取得する

**シグネチャ**:
```
fn list_low_stock_products(
    conn: &DbConnection,
    count_units: &[ProductStockUnit],
    threshold_count: i64,
    length_units: &[ProductStockUnit],
    threshold_length: i64,
    include_discontinued: bool,
) -> Result<Vec<ProductWithRelations>, DbError>
```

**SQL概要**:
```sql
SELECT p.*, d.name AS dept_name, s.name AS supplier_name
FROM products p
LEFT JOIN departments d ON p.department_id = d.id
LEFT JOIN suppliers s ON p.supplier_id = s.id
WHERE ((p.stock_unit IN (…count_units) AND p.stock_quantity <= ?)   -- 個数の単位、threshold_count
    OR (p.stock_unit IN (…length_units) AND p.stock_quantity <= ?))  -- 長さの単位、threshold_length
  [AND p.is_discontinued = 0]  -- include_discontinued=false の場合
ORDER BY p.stock_quantity ASC, p.name ASC
```

2 つの `IN (…)` の code は bind で渡す。並びは BIZ が `ProductStockUnit::ALL` を数量の種類で分けて作って渡し（個数の 9 個の code と、`m`）、repo は受けた並びで SQL を組むだけ（db の層は数量の種類を知らない）。どちらにも入らない単位が在庫少から漏れないことを test で止める（D-113、[共通規則](10-common-rules.md) SPEC-UNIT-D10）。

**ページング不要の理由**: 閾値以下の商品は通常少数（数十件程度）。4000商品中、在庫少は一覧で全件表示する。

---

#### inventory_repo::list_history_movements / list_history_counts

**関数要求**: 在庫の動きの履歴の入力（movement と計数）を絞り込みの後で読む。並べない（並び・件数・ページは §23.10 の BIZ）

**シグネチャ**（どちらも `pub(crate)`。BIZ の `read_history` だけが呼ぶ）:
```
struct HistoryFilter<'a> {
    product_codes: Option<&'a [String]>,    // どれかに完全一致。list_movements は 1 つだけを渡す
    movement_type: Option<MovementType>,    // movement にだけ当てる
    date_from: Option<&'a str>,
    date_to: Option<&'a str>,
}

fn list_history_movements(
    conn: &DbConnection,
    filter: &HistoryFilter,
) -> Result<Vec<HistoryMovementRow>, DbError>   // MovementRecord（source は None）・business_date・initial_stock・product_name・stock_unit

fn list_history_counts(
    conn: &DbConnection,
    filter: &HistoryFilter,
) -> Result<Vec<HistoryCountRow>, DbError>      // id・count_value・business_date・counted_at・stock_unit・stocktake_id・product_code・product_name
```

**SQL概要**:
```sql
-- 角括弧の条件は、HistoryFilter に値がある分だけ組む
SELECT m.id, m.product_code, m.movement_type, m.quantity, m.stock_after, m.reference_type,
       m.reference_id, m.note, m.created_at, m.business_date,
       reference_type IS NULL AND movement_type = 'receiving',   -- 初期在庫の印（inventory_repo の 1 つの定数）
       p.name, p.stock_unit
FROM inventory_movements m
JOIN products p ON p.product_code = m.product_code
WHERE m.is_voided = 0
  [AND m.product_code IN (?, …)] [AND m.business_date >= ?] [AND m.business_date <= ?]
  [AND m.movement_type = ?]

SELECT sc.id, sc.count_value, sc.business_date, sc.counted_at, p.stock_unit,
       (SELECT MAX(si.stocktake_id) FROM stocktake_items si WHERE si.count_id = sc.id),
       sc.product_code, p.name
FROM stock_counts sc
JOIN products p ON p.product_code = sc.product_code
WHERE sc.canceled_at IS NULL
  [AND 上と同じ商品・業務日の条件]
```

条件を「値が無ければ全部」と 1 つの SQL に書くと、商品を 1 つに決めたときも index を使わず全部の行を読む。だから、値がある分だけ組む。

計数を含めるか（`movement_type` が None か `stocktake` のときだけ）は BIZ が決め、含めないときは `list_history_counts` を呼ばない。

**MovementQuery / MovementRecord / MovementSourceLink 型定義**: inventory_repo に配置。CMD層は biz/mod.rs 経由で re-export されたものを使用する。`MovementRecord.source` は BIZ層で付与するため、IO層のSQL select対象には含めない。`StockHistoryItem`・`StockHistoryKind`・`StockCountHistory` は BIZ（`inventory_service`）に置く。`StockHistoryQuery`・`StockHistoryRow`・`StockHistoryGroup` も BIZ に置く（分類を BIZ が決めるため）。

---

### 23.10 BIZ層 listラッパー

CMD-02〜06のlist操作で使用するBIZ層ラッパー。

#### inventory_service に追加する関数

```
// 入庫一覧
fn list_receivings(
    conn: &DbConnection,
    query: &ListQuery,
) -> Result<PaginatedResult<ReceivingRecordWithSupplier>, BizError>

// 廃棄一覧
fn list_disposals(
    conn: &DbConnection,
    query: &ListQuery,
) -> Result<PaginatedResult<DisposalRecordSummary>, BizError>

// 入出庫履歴ハブ
fn list_inventory_records(
    conn: &DbConnection,
    query: &InventoryRecordQuery,
) -> Result<PaginatedResult<InventoryRecordSummary>, BizError>

// 公開シグネチャは不変。内部の record_type / status allowlist だけを 6 種・4 値へ拡張する

// 業務記録詳細
fn get_receiving_record(
    conn: &DbConnection,
    record_id: i64,
) -> Result<ReceivingRecordDetail, BizError>

fn get_disposal_record(
    conn: &DbConnection,
    record_id: i64,
) -> Result<DisposalRecordDetail, BizError>

// 在庫変動の履歴（movement と計数）
fn list_movements(
    conn: &DbConnection,
    query: &MovementQuery,
) -> Result<PaginatedResult<StockHistoryItem>, BizError>

// 全商品の在庫の履歴
fn list_stock_history(
    conn: &DbConnection,
    query: &StockHistoryQuery,
) -> Result<PaginatedResult<StockHistoryRow>, BizError>
```

各関数の処理:
1. ページパラメータのバリデーション（page >= 1, 1 <= per_page <= 200）
2. 対応するrepo関数を呼び出し
3. `DbError` → `BizError::DatabaseError` に変換して返す

`list_movements` と `list_stock_history` は、条件を `HistoryFilter` に直して同じ内部関数 `read_history` を呼ぶ。`list_stock_history` は、その前に、`product_codes` も `date_from` も無い要求を断る。`read_history` は、ページの検査 → 日付の検査（`validate_business_date`）→ §23.9 の 2 つの読取り（計数は種別が None か `stocktake` のときだけ）→ 分類で絞る → 鍵で並べる（§23.8）→ 件数 → ページを切る → 出す計数の行にだけ `change` を求め（[35](35-biz-stocktake-service.md)）、`source` を補う（movement は `reference_type/reference_id` から、計数は `stocktake_id` から棚卸しの行で）の順に処理する。source を解決できない行も一覧に残し（`source=None`）、一覧取得全体をエラーにはしない。

#### product_service に追加する関数

```
// 在庫詳細
fn get_stock_detail(
    conn: &DbConnection,
    product_code: &str,
) -> Result<StockDetail, BizError>

// 在庫少一覧
fn list_low_stock(
    conn: &DbConnection,
    include_discontinued: bool,
) -> Result<Vec<ProductWithRelations>, BizError>
```

list_low_stock の処理:
1. system_repo::get_setting(conn, "stock_low_threshold") で個数の単位の閾値を取得（デフォルト3）
2. system_repo::get_setting(conn, "stock_low_threshold_fabric") で長さの単位の閾値（cm）を取得（デフォルト500）
3. `ProductStockUnit::ALL` を数量の種類で個数と長さの 2 つの並びに分ける
4. product_repo::list_low_stock_products(conn, count_units, threshold_count, length_units, threshold_length, include_discontinued) を呼び出し

---

### 23.11 非目的

| やらないこと | 理由 | 責務を持つモジュール |
|------------|------|-----------------|
| 入力バリデーション（空items、不正日付等） | BIZ層の責務 | BIZ-02 inventory_service |
| 在庫変動処理（movements記録と、記録からの写しの求め直し） | BIZ層の責務 | BIZ-02 inventory_service |
| 冪等性チェック（同一キーの重複リクエスト検知） | BIZ層の責務 | BIZ-02 inventory_service |
| 閾値の取得と適用 | BIZ層の責務 | BIZ-01 product_service |
| ページパラメータ上限チェック | BIZ層の責務 | 各BIZ listラッパー |

---

### 23.12 対応不変条件

| 不変条件 | 本モジュールでの対応 |
|---------|-----------------|
| INV-1: quantity符号変換 | BIZ層に委譲。CMD層は符号変換に関与しない |
| INV-2: movements記録と写しの求め直しの同時性 | BIZ層のトランザクション内で保証 |
| INV-3: 冪等性（idempotency_key） | BIZ層に委譲。CMD層はキーをそのまま中継 |
| INV-5: 在庫マイナス警告（エラーではなく警告） | BIZ層が stock_warnings に含めて返す |
| INV-8: products物理DELETE禁止 | CMD層はproductsのDELETE操作を持たない |

---

### 23.13 lib.rs へのコマンド登録

D-191 では §23.4 と [40](40-cmd-product.md) の追加分を collect_commands! と generate_handler! の両方に登録し、bindings と 90-traceability を再生成・検査する。

```
// lib.rs の invoke_handler に追加
.invoke_handler(tauri::generate_handler![
    // CMD-01（既存）
    ...
    // CMD-02: 入庫
    cmd::receiving_cmd::read_receiving_questions,
    cmd::receiving_cmd::create_receiving,
    cmd::receiving_cmd::list_receivings,
    // CMD-05: 廃棄・破損
    cmd::disposal_cmd::create_disposal,
    cmd::disposal_cmd::list_disposals,
    cmd::disposal_cmd::list_inventory_records,
    cmd::receiving_cmd::get_receiving_record,
    cmd::disposal_cmd::get_disposal_record,
    cmd::disposal_cmd::get_month_stock_sheet,
    // CMD-06: 在庫照会
    cmd::inventory_cmd::get_stock_detail,
    cmd::inventory_cmd::list_low_stock,
    cmd::inventory_cmd::list_movements,
    cmd::inventory_cmd::list_stock_history,
    // CMD-07〜11（既存）
    ...
])
```
