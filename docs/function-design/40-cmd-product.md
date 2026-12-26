## 5. CMD-01: 商品コマンド群

### 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md) の拒否と回復先を、message の解析なしで伝える。

- CmdErrorKind へ `stocktake_guard` を加え、CmdError へ `stocktake_recovery: Option<StocktakeRecovery>` を加える。既存の kind では None、`stocktake_guard` では Some を必須とする。既存の field / error_id・internal の sanitize・restore の分類は変えない。`BizError::StocktakeGuard { message, recovery }` を CMD が変換するだけで、対象の選別や回復の可否を CMD で判定しない。
- StocktakeRecovery は `code` と `targets` を持つ。code は generated enum: `completion_blocked`（棚卸しの完了の拒否。[35](35-biz-stocktake-service.md)）/ `confirmation_changed`（終える前に見せた一覧が、完了の TX で求め直したものと違う。`targets` は空。画面は一覧を読み直す。35 の「完了」）。
- targets の要素 CountRecoveryTarget は `product_code` / `product_name` / `stock_unit`（ProductStockUnit）/ `stock`（写しの在庫。i64。target を作った TX の求め直しの後の値）/ `stock_range_low`・`stock_range_high`（写しが要再確認のときの範囲の両端。Option、両方 Some か両方 None）/ `block_reason`（Option）を持つ。直し方はどれも棚を見て数を打つことなので、操作の種類や理由の一覧は持たない。`block_reason` は `completion_blocked` のときだけ Some で、`recheck`（要再確認）/ `uncounted`（未計数）/ `initial_stock_after_base_date`（登録日が基準日より後の初期在庫に店の選択が無い。UI は品ごとに「基準日にもう店にあった」「基準日の後に届いた」を問う。D-167・TD-934）の generated enum。
- 負数・非整数・範囲外は既存の validation を使う。UI は kind / code / block_reason を生成型で網羅し、未知の code を「そのまま続行」にしない。

商品の get / search の結果（`ProductWithRelations`。`get_product`・`search_products` の要素・`list_low_stock` の要素・`get_stock_detail` の `product`）は、写しの `stock_recheck: bool`・`stock_range_low: Option<i64>`・`stock_range_high: Option<i64>` を flatten した商品の field と同じ階層に持つ（在庫数の欄の範囲の表示に使う）。範囲は要再確認のときだけ両端が値（DB の CHECK）。`Product`（JAN の照合が読む行の写像）には足さない（wire に出ないため）。

追加 payload に raw SQL・診断ログ・file 本体を載せない。

### 5.1 モジュール構成

```
src-tauri/src/
  cmd/
    mod.rs
    product_cmd.rs  -- 商品関連のTauriコマンド
```

### 5.2 CMD層のDB接続取得方針

BIZ層の関数が `&mut DbConnection` を要求するため、CMD層では `Mutex<Connection>` を AppState に保持し、
`.lock()` で可変借用を取得する。poison 時は `CmdError { kind: CmdErrorKind::Internal }` に変換する（unwrap() は使わない）。

```
// AppState 内
db: Mutex<Connection>

// CMD 関数内
let mut conn = state.db.lock().map_err(|_| CmdError { kind: CmdErrorKind::Internal, message: "DB接続エラー", field: None })?;
biz::product_service::create_product(&mut conn, req)?;
```

### 5.3 CMD層のエラー返却方針

TauriコマンドはUI向けのエラー種別に正規化して返す。String一本ではなく構造化されたエラー型を使い、UI側でエラー種別に応じた分岐（バリデーションエラーならフィールドハイライト、重複エラーなら特定メッセージ等）を可能にする。

```
struct CmdError {
    kind: CmdErrorKind,  // generated enum（D-061。下記の値一覧）
    message: String,  // 利用者向け日本語メッセージ（rawな技術詳細を含めない。CMD-ERR-D2）
    field: Option<String>,  // バリデーションエラー時のフィールド名
    error_id: Option<String>,  // 診断ログ相関ID（CMD-ERR-D1）。internal / restore_*系でのみSome
    stocktake_recovery: Option<StocktakeRecovery>,  // 棚卸しの守りの拒否の回復先（`stocktake_guard` だけ Some。冒頭の D-118 の節）
    jan_candidates: Option<Box<[JanCandidate]>>,  // 同じ元JANの候補を確認する場合だけ値を持つ
}
```

**kind の enum 契約（D-061）**: `CmdErrorKind` は response 専用のため `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]` + `#[serde(rename_all = "snake_case")]` の generated enum とし、`Deserialize` は付与しない。wire 表現は従来の snake_case 文字列と 1:1 完全一致（値・分岐・error_id 相関は不変）。値は 12 個: `validation` / `duplicate` / `not_found` / `internal` / `import_error` / `idempotency_conflict` / `stocktake_in_progress` / `stocktake_not_in_progress` / `stocktake_guard` / `restore_failed_recovered` / `restore_failed_unrecoverable` / `restore_durability_unknown`。frontend は bindings 由来の literal union で分岐し、`CMD_ERROR_KIND` は生成 union に対する exhaustive 検査付きの定数 map とする。独自の手動 union は持たない。

同一JAN候補の確認は `duplicate` で`field=jan_code` と候補の `{product_code, name}` の配列を渡す。利用者が見た候補のキー集合を登録要求に載せる（30 §4.2）。

**エラーID契約（CMD-ERR-D1）**: raw な失敗詳細を wire に載せず診断ログ側にのみ記録する kind（`internal` と `restore_failed_recovered` / `restore_failed_unrecoverable` / `restore_durability_unknown`）は、生成時に `error_id`（形式 `E-<YYYYMMDD-HHMMSS>-<4hex>`。chrono ローカル時刻 + uuid v4 短縮、新規依存なし）を発行し、response と `tracing::error!` の両方に同一値を載せる。利用者は画面に表示された error_id と診断ログ（[70-mnt-diagnostic-log.md](70-mnt-diagnostic-log.md)）の同一 error_id で事象を突合できる。日次ローテーションのログファイル特定を助けるため時刻併記形式とする。他の kind は None。

**internal の sanitize 契約（CMD-ERR-D2）**: `CmdError::internal(user_message, detail)` は
- `message` には操作文脈の日本語定型文言のみを載せる。raw な error Display（SQLite メッセージ、OS error、ファイルパス等）を `message` に混ぜてはならない（`format!("...: {}", e)` パターンの禁止）
- `detail`（raw な失敗詳細）は error_id とともに `tracing::error!` で診断ログへ記録する。商品登録の表と入庫の下書き（D-191）では入力を含み得るため、業務エラーの本文や DB の詳細に代えてエラーの種類を記録する。内部エラーの error_id は残す。
- 旧記載の「操作ログID（operation_logs）」による相関は実装と乖離していたため、相関キーは error_id × 診断ログに確定した（D-053）

BizError → CmdError の変換ルール:
- BizError::ValidationFailed(msg) → CmdError { kind: CmdErrorKind::Validation, message: msg, field: None }
- BizError::ValidationFailedAt { message, field } → CmdError { kind: CmdErrorKind::Validation, message, field: Some(field) }
- BizError::JanCandidates { message, candidates } → CmdError { kind: CmdErrorKind::Duplicate, message, field: Some("jan_code"), jan_candidates: Some(candidates) }（同じ元JAN の商品。§5.3）
- BizError::NotFound(msg) → CmdError { kind: CmdErrorKind::NotFound, message: msg }
- BizError::DatabaseError(_) → CmdError { kind: CmdErrorKind::Internal, message: "データベースエラーが発生しました。もう一度お試しください", error_id: Some(発行) }
- BizError::StocktakeGuard { message, recovery } → CmdError { kind: CmdErrorKind::StocktakeGuard, message, stocktake_recovery: Some(recovery) }（冒頭の D-118 の節）
- BizError::ImportError(msg) → CmdError { kind: CmdErrorKind::ImportError, message: msg }（商品 CSV の読取りの失敗。画面が「ファイルを選び直す」を案内するために validation と分ける）
- BizError::IdempotencyConflict(msg) → CmdError { kind: CmdErrorKind::IdempotencyConflict, message: msg }

#### 商品の表（CMD-01、REQ-101・103、D-191）

```rust
fn lookup_product_number(state: State<AppState>, number: String) -> Result<Vec<ProductWithRelations>, CmdError>
fn create_product_batch(state: State<AppState>, req: ProductBatchRequest) -> Result<ProductBatchResult, CmdError>
fn get_unconfirmed_product_batch(state: State<AppState>) -> Result<Option<batch::UnconfirmedProductBatch>, CmdError>
fn acknowledge_product_batch(state: State<AppState>, idempotency_key: String) -> Result<(), CmdError>
```

- 番号は元JAN（`jan_code`）と店内コード（`instore_code`）を画面に出す。商品のキー（`product_code`）は、画面が次の要求で送り返すためだけに持ち、描かない（D-214）。画面をつなぐ PR が、描いていないことを確かめる。
- `lookup_product_number(number)` は文字列を受け、元JAN か店内コードが完全一致する商品を全部、商品名の順で返す（[20](20-io-product-repo.md)）。廃番を示す。UI は入庫候補と登録確認を分ける。検索失敗は空配列に置き換えない。
- `create_product_batch(req)` は `ProductBatchRequest` として `idempotency_key` と順序付き `rows`、別品と確認した群 `confirmations` を受ける。行は `row_id`（表内で一意の文字列）、単品の新規商品項目、任意の `initial_stock`。`price_changes` は店の商品の売価・原価の直しで、1 件は `product_code` と `selling_price`・`cost_price_centi`（null の項目には触れない。[30](30-biz-product-service.md) §4.8.1）。`rows` と `price_changes` は片方が空でもよく、両方が空なら断る。単品の再送キー・入れ直しの指定・候補キーは行に持たない。確認は元JANごとの既存商品のキーと今回の行IDの集合。未確認のJANを番号なしの null に置き換えない。番号は文字列、数量・価格は単品と同じ整数。検証は BIZ に委ねる。
- `get_unconfirmed_product_batch` は未確認の単独表だけをキー・登録時刻・保存した結果とともに返す。正常に読み終えて該当なしの場合だけ空とする。`acknowledge_product_batch` は表示したキーが一致する単独表だけを確認済みにする。同じ確認の再送は安全に受け、古いキーで次の結果を消さない。どちらも登録や番号付けを行わない。JAN なしでの確定直後に終了し、次回の表で同じ番号に辿れること、再送・古い確認・連打・読取り失敗・単品との混同を検査する。
- `ProductBatchResult` は入力順の `row_id`・`product_code`・`instore_code`（付かなければ null）、確定時の販売番号 `sales_number`、値の変わった直し `price_changes`（キー・商品名・売価と原価の前と後）。直しの error の欄の名は `<キー>.price` とし、文にキーを出さない。エラーでは行ID・欄・理由、候補差戻しでは現在の候補を識別できるようにする。コマンドは [44 §23.13](44-cmd-inventory.md) と同じ両登録と bindings の生成を行う。

### 5.4 各コマンドの関数仕様

CMD層は薄いラッパー。型変換→BIZ呼び出し→エラー正規化のみ。

#### create_product コマンド

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn create_product(state: State<AppState>, req: ProductCreateRequest) -> Result<ProductCreateResult, CmdError>
```

30 §4.2の登録要求（復元後の再登録を含む）を渡し、既存品を含む結果を返す。

**処理ステップ**:
1. state.db.lock() で接続を取得
2. biz::product_service::create_product(conn, req) を呼ぶ
3. Ok → ProductCreateResultをそのまま返す
4. Err(BizError) → CmdErrorに変換して返す

#### update_product コマンド

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
#[specta::specta]
fn update_product(state: State<AppState>, product_code: String, req: ProductUpdateRequest) -> Result<ProductUpdateResult, CmdError>
```

**部分更新wire契約（PRODUCT-PATCH-D1 / REQ-102）**:

- 項目ごとの省略・null・値の意味は [30](30-biz-product-service.md) §4.4 の PRODUCT-PATCH-D1 の表が持つ。
- generated commandの入力型は `ProductUpdateRequest_Deserialize` とし、全propertyをoptionalにする。frontend側の `Partial` aliasや型assertionでgenerated契約を迂回しない。
- command名、引数名、response、`CmdError`、BIZ呼出し順は変更しない。

**処理ステップ**: create_productと同パターン。biz::product_service::update_product()を呼ぶ

#### set_discontinued コマンド

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)]
#[specta::specta]
fn set_discontinued(state: State<AppState>, product_code: String, discontinued: bool) -> Result<(), CmdError>
```

**処理ステップ**: biz::product_service::set_discontinued()を呼ぶ

#### search_products コマンド

**処理ステップ**: biz::product_service::search_products()を呼ぶ。`supplier_id` / `include_unassigned` は取引先の絞り込みとしてそのまま BIZ-01 wrapper を通し、抽出判断は IO-01 が所有する（SPEC-PRVB-D1）。

#### list_departments コマンド

**関数要求**: 部門の一覧を返す。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn list_departments(state: State<AppState>) -> Result<Vec<Department>, CmdError>
```

**処理ステップ**:
1. state.db.lock() で接続を取得
2. biz::product_service::list_departments(&conn) を呼ぶ
3. 部門選択用の項目を返す。
4. Err(BizError) → CmdErrorに変換して返す

**設計判断**: 部門の候補は、検索結果の 1 ページから作らない。departments 初期データ 21 件を正とし、`product_repo::list_departments` を BIZ 経由で公開する。

#### list_suppliers コマンド

**関数要求**: 取引先マスタ全件を取得する。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn list_suppliers(state: State<AppState>) -> Result<Vec<Supplier>, CmdError>
```

**処理ステップ**:
1. state.db.lock() で接続を取得
2. biz::product_service::list_suppliers(&conn) を呼ぶ
3. Ok → `Vec<Supplier>` をそのまま返す
4. Err(BizError) → CmdErrorに変換して返す

**設計判断（SPEC-PRV-D6）**: 候補の一覧は、取引先マスタの全件を正とする。新しい取引先は `create_supplier` が作る。

#### revise_product_price コマンド（SPEC-PRV-D5 / REQ-105）

```rust
#[tauri::command]
#[specta::specta]
fn revise_product_price(
    state: State<AppState>,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, CmdError>
```

```rust
struct PriceRevisionInput {
    product_code: String,
    new_selling_price: i64,
    new_cost_price_centi: i64,
    assign_supplier_id: Option<i64>,
}

struct PriceRevisionResult {
    product_code: String,
    changed: bool,
    supplier_assigned: bool,
}
```

上限（D-113・D-128）: `new_selling_price` は 0 以上 `999999`、`new_cost_price_centi` は 1/100 円で 0 以上 `99999999`（`999999.99` 円）（越えれば BIZ が `売価が大きすぎます`・`原価が大きすぎます`）。下の `PriceHistoryEntry` の原価も 1/100 円の `old_cost_price_centi`・`new_cost_price_centi`。[共通規則](10-common-rules.md) SPEC-UNIT-D5、[30](30-biz-product-service.md) BIZ-01-D8。

CMD は DB 接続を取得し、BIZ-01 `revise_product_price` を呼んで結果をそのまま返す。負値は validation、不存在 `product_code` / `assign_supplier_id` は not-found の既存 `CmdErrorKind` へ正規化し、価格更新・履歴・操作ログ・supplier 紐付けの判断を CMD に持たない。

#### create_supplier コマンド（SPEC-PRV-D6 / REQ-106）

wire contract: `create_supplier(name: String, default_wholesaler_id: Option<i64>) -> Result<Supplier, CmdError>`。

```rust
#[tauri::command(async)]
#[specta::specta]
fn create_supplier(
    state: State<AppState>,
    name: String,
    default_wholesaler_id: Option<i64>, // いつもの問屋。null は直接
) -> Result<Supplier, CmdError>
```

BIZ-01 が name を trim し、空文字を validation error とする。同名が既にあれば、いつもの問屋も変えずに既存の `Supplier` を返す。無い問屋は `not_found`。

#### rename_supplier コマンド（SPEC-SUP-D3 / REQ-107）

wire contract: `rename_supplier(supplier_id: i64, name: String) -> Result<Supplier, CmdError>`。

```rust
#[tauri::command(async)]
#[specta::specta]
fn rename_supplier(
    state: State<AppState>,
    supplier_id: i64,
    name: String,
) -> Result<Supplier, CmdError>
```

CMD は DB 接続を取得して `biz::product_service::rename_supplier` を呼び、結果をそのまま返す。空文字・同名衝突は `validation`、不存在 ID は `not_found` の既存 `CmdErrorKind` へ正規化する。trim、同値 no-op、`updated_at`、transaction、operation_log の判断を CMD に持たない。

#### merge_partners・undo_partner_merge コマンド（SPEC-SUP-D4 / D-209 / REQ-107・108）

```rust
#[tauri::command(async)]
#[specta::specta]
fn merge_partners(
    state: State<AppState>,
    kind: PartnerKind, // "supplier"（メーカー）か "wholesaler"（問屋）
    source_id: i64,    // 消す側
    target_id: i64,    // 残す側
) -> Result<(), CmdError>
#[tauri::command(async)]
#[specta::specta]
fn undo_partner_merge(state: State<AppState>) -> Result<(), CmdError>
```

`PartnerKind` は IO の enum を `biz::product_service` の re-export で受ける（D-083 の allow list に足した）。まとめは、同じ相手どうしなら `validation`、どちらかが無ければ `not_found`。取り消しは、直前のまとめだけを戻す。もう取り消した、まとめが無い、消した名前がもう使われている、のどれかなら `validation`。付け替え、トランザクション、操作ログの判断を CMD に持たない（[30](30-biz-product-service.md) §4.7.5）。

まとめと取り消しの後に、画面が持つ値をどう直すかは [52](52-ui-write.md) の UI-WRITE-D2・D4 が決める。

取引先を書く 7 つの command と、読む `list_suppliers_with_usage`・`list_wholesalers` は、main thread で動かさない（同じ UI-WRITE-D5）。

#### list_suppliers_with_usage コマンド（SPEC-SUP-D8 / REQ-107）

wire contract: `list_suppliers_with_usage() -> Result<Vec<SupplierWithUsage>, CmdError>`。

```rust
#[tauri::command(async)]
#[specta::specta]
fn list_suppliers_with_usage(
    state: State<AppState>,
) -> Result<Vec<biz::product_service::SupplierWithUsage>, CmdError>
```

`SupplierWithUsage { id: i64, name: String, product_count: i64, receiving_record_count: i64, default_wholesaler_id: Option<i64> }`（いつもの問屋。null は直接）は BIZ-01 が所有し、CMD は qualified path で参照する。CMD は DB 接続を取得して同名の BIZ wrapper を呼び、name 昇順の結果をそのまま返す。

#### set_supplier_default_wholesaler コマンド（D-209 / REQ-107）

```rust
#[tauri::command(async)]
#[specta::specta]
fn set_supplier_default_wholesaler(
    state: State<AppState>,
    supplier_id: i64,
    wholesaler_id: Option<i64>, // null は直接
) -> Result<(), CmdError>
```

無い問屋と無いメーカーは `not_found`。商品と過去の入庫は変えない。

#### list_wholesalers・create_wholesaler・update_wholesaler コマンド（D-178 / REQ-108）

```rust
#[tauri::command(async)]
#[specta::specta]
fn list_wholesalers(state: State<AppState>) -> Result<Vec<Wholesaler>, CmdError>
#[tauri::command(async)]
#[specta::specta]
fn create_wholesaler(state: State<AppState>, name: String, year_end_cutoff: Option<String>) -> Result<Wholesaler, CmdError>
#[tauri::command(async)]
#[specta::specta]
fn update_wholesaler(state: State<AppState>, wholesaler_id: i64, name: String, year_end_cutoff: Option<String>) -> Result<Wholesaler, CmdError>
```

`Wholesaler { id: i64, name: String, year_end_cutoff: Option<String> }`（`MM-DD`。null = 境なし）は IO の型をそのまま返す（`Supplier` と同じく `biz` の re-export を通す。D-083 の allow list に足した）。CMD は DB 接続を取得して同名の BIZ-01 の関数（[30](30-biz-product-service.md) §4.7.7）を呼ぶだけで、名前と境の検査を持たない（空・重複・境の誤りは `validation`、不存在 ID は `not_found`）。`update_wholesaler` は改名と境の変更の両方を受ける（変えない側は今の値を送る）。3 command とも `collect_commands!` / `generate_handler!` に登録する。

#### list_price_history コマンド（SPEC-PRV-D9 / REQ-102）

```rust
#[tauri::command]
#[specta::specta]
fn list_price_history(
    state: State<AppState>,
    product_code: String,
    limit: u32,
) -> Result<Vec<PriceHistoryEntry>, CmdError>
```

```rust
struct PriceHistoryEntry {
    id: i64,
    old_selling_price: i64,
    new_selling_price: i64,
    old_cost_price_centi: i64,
    new_cost_price_centi: i64,
    changed_at: String,
}
```

`changed_at DESC, id DESC` で返す。limit は既定 10・上限 100（超過は 100 に丸める）。`product_code` 不存在時は not-found error ではなく空配列を返す。

#### get_product コマンド

get_product はキーの完全一致、search_products は20 §2.3を使い、元JANと店内コード（無ければ null）を含める。

**処理ステップ**: product_repo::find_by_product_code()を呼ぶ。None → CmdError { kind: CmdErrorKind::NotFound }。応答型 `ProductWithRelations`（[20-io](20-io-product-repo.md) の JOIN 結果）。商品を直した直後にも呼ぶので、`#[tauri::command(async)]` で定義する（[52](52-ui-write.md) の UI-WRITE-D5・D7）。

#### preview_product_csv

```rust
fn preview_product_csv(state: State<AppState>, file_bytes: Vec<u8>) -> Result<ProductCsvPreview, CmdError>
```

商品 CSV の各行を店の商品と並べて `ProductCsvPreview { rows, shop, error_rows }` を返す（[30](30-biz-product-service.md) §4.8・§4.8.1）。DB は変えない。確定は `create_product_batch` が受ける。

- `file_bytes` が `constants::CSV_IMPORT_FILE_SIZE_LIMIT` を超えたら、DB の lock と BIZ の前に `validation` で断る。BIZ も同じ上限で断る（D-054）。画面だけで断ると、command を直に呼んだときに抜ける。
- 全商品を読むので、main thread で動かさない（`#[tauri::command(async)]`）。
