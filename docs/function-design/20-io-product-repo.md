## 2. IO-01: SQLiteデータアクセス層

### 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D9）の IO-01 の側。保存の列・CHECK・FK は [tracking](../db-design/tracking-system-tables.md)・[master](../db-design/master-tables.md) の同名の契約を正とする。

| repo 操作 | 処理・返却の契約 |
|---|---|
| product_repo の更新型 | `ProductUpdates` は `stock_quantity` を持たない（数量の更新は [21](21-io-inventory-repo.md) の `update_stock_quantity` だけ）。商品の読取りの 4 つ（`find_by_product_code`・`search_products`・`get_stock_detail`・`list_low_stock_products`。`ProductWithRelations` を返す関数）は `stock_recheck`・`stock_range_low`・`stock_range_high` を返す（SELECT の取引先名の後の 3 列で、`get_stock_detail` の最終入庫日はその後ろ）。`Product` を返す読取り（JAN の照合）は写しの 3 列を返さない |
| 計数の読取り・保存 | [21](21-io-inventory-repo.md) の `insert_stock_count` と `find_latest_stock_count`。棚卸しの表は §2.9・§2.11 |

SQL の失敗・整数の範囲外・FK 違反は DbError として返し、IO で前後や回復の可否を決めない。

---

### 2.1 モジュール構成

```
src-tauri/src/
  db/
    mod.rs          -- DB接続管理、初期化
    product_repo.rs -- products, product_jan_aliases（proposed、D-122）, departments, suppliers, price_history
    inventory_repo.rs -- inventory_movements, receiving_*
    disposal_repo.rs -- disposal_*, 入出庫の一覧
    transfer_repo.rs -- transfer_*
    stocktake_repo.rs -- stocktakes, stocktake_items
    system_repo.rs  -- operation_logs, app_settings
```

### 2.2 db::init — DB接続初期化

**関数要求**: SQLiteファイルを開き、必要なPRAGMAを設定し、マイグレーションを実行して、使用可能な接続を返す

**シグネチャ**:
```
fn init_database(db_path: &str) -> Result<DbConnection, DbError>
```

**処理ステップ**:
1. db_pathのファイルを開く。存在しなければ新規作成
2. PRAGMA foreign_keys = ON を実行
3. PRAGMA journal_mode = WAL を実行
4. PRAGMA busy_timeout = 5000 を実行
5. MNT-03の migrate() を呼び出し
6. マイグレーション成功 → DbConnectionを返す
7. マイグレーション失敗 → DbError::MigrationFailed(詳細)を返す

**エラーハンドリング**:
- ファイルオープン失敗（パス不正、権限不足）→ DbError::ConnectionFailed(詳細)
- PRAGMA実行失敗 → DbError::PragmaFailed(詳細)
- マイグレーション失敗 → DbError::MigrationFailed(詳細)
- DB の版がアプリの扱える最大より新しい → DbError::SchemaNewerThanApp { db_version, app_max }（migrate が論理的な書込みの前に拒否。22 MNT-03-D11）

---

### 2.3 product_repo — 商品リポジトリ

#### find_by_product_code

**関数要求**: product_codeで商品を1件取得する。部門名・取引先名もJOINで取得する

**シグネチャ**:
```
fn find_by_product_code(conn: &DbConnection, product_code: &str) -> Result<Option<ProductWithRelations>, DbError>
```

**処理ステップ**:
1. SQL実行: SELECT p.*, d.name as dept_name, s.name as supplier_name FROM products p LEFT JOIN departments d ON p.department_id = d.id LEFT JOIN suppliers s ON p.supplier_id = s.id WHERE p.product_code = ?
2. 結果が0行 → Ok(None)を返す
3. 結果が1行 → ProductWithRelations構造体にマッピングしてOk(Some(...))を返す

**エラーハンドリング**:
- SQL実行失敗 → DbError::QueryFailed(詳細)

#### 番号の完全一致（D-191）

`lookup_product_number` は、元JAN か店内コードが完全一致する商品を、商品名の順（同じ名はキーの順）で全件返す。両方が一致しても1件。商品のキーは見ない（D-214）。登録時の元JAN照合は廃番を含む `find_by_jan_code` を維持。名前などの部分一致は従来の検索を使う。

#### search_products

**関数要求**: 検索条件に基づいて商品一覧をページング取得する

**シグネチャ**:
```
fn search_products(conn: &DbConnection, query: &ProductSearchQuery) -> Result<PaginatedResult<ProductWithRelations>, DbError>
```

**ProductSearchQuery構造体**:
- keyword: Option<String>（下記の keyword 条件の 4 列に部分一致。SPEC-PRV-D2）
- department_id: Option<i64>
- supplier_id: Option<i64>（`None` なら取引先条件なし）
- include_unassigned: bool（`supplier_id` 指定時だけ有効。true なら未設定商品も含める）
- is_discontinued: Option<bool>（Noneなら全件、Some(false)なら現行品のみ）
- sort_key: SortKey（Name / StockQuantity / SellingPrice）
- sort_order: SortOrder（Asc / Desc）
- page: u32（1始まり）
- per_page: u32（1以上を要求し、D-031 の `PAGINATION_MAX_PER_PAGE = 200` で200上限クランプ）

**処理ステップ**:
1. page / per_page の入力ガードを行う（page >= 1、per_page >= 1）。per_page は D-031 の `PAGINATION_MAX_PER_PAGE = 200` でクランプする。(page - 1) * clamped_per_page の overflow は offset 計算時に DbError::QueryFailed。
2. WHERE句の構築:
   - keywordは商品名・元JAN・店内コード・メーカー品番を同じWHEREで検索し、COUNTとページに共用する。商品のキーは中の ID なので見ない（`49` のような数字が ID の中の字に当たる）。この条件は `push_keyword_condition`（`pub(crate)`）に置き、在庫の履歴の読取り（[21](21-io-inventory-repo.md) の `HistoryFilter`）も語ごとに使う。
   - department_idがSome → `p.department_id = ?`
   - supplier_idがSome → include_unassigned が true なら `(p.supplier_id = ? OR p.supplier_id IS NULL)`、false なら `p.supplier_id = ?`。supplier_id が None なら flag を無視して条件を加えない（SPEC-PRVB-D1）
   - is_discontinuedがSome → `p.is_discontinued = ?`
2. COUNT(*) でtotal_countを取得
3. `search_products` は絞り込み後の各商品を `sort_key` と `sort_order` で並べる。同値なら商品名の昇順、同じ名なら `product_code` の昇順で順を確定し、ページを切る前に全件に適用する。元JANの一致は順序に使わない（REQ-103、TD-1380）。
4. LIMIT clamped_per_page OFFSET (page - 1) * clamped_per_page で取得
5. PaginatedResult { items, total_count, page, per_page: clamped_per_page } を返す

#### list_with_relations

**関数要求**: 廃番を含む全商品を、部門名・取引先名を付けて 1 回で読む。商品 CSV の読取りが店の商品と並べるために使う（[30](30-biz-product-service.md) §4.8.1）。読めない行が 1 つでもあれば、全体を error にする

**シグネチャ**:
```
fn list_with_relations(conn: &DbConnection) -> Result<Vec<ProductWithRelations>, DbError>
```

品名の昇順で返し、同じ品名は `product_code` の昇順にする。列と対応付けは `find_by_product_code` と同じ。

#### salvage_products

**関数要求**: 復元の前の DB は傷んでいることがあるので、読めた分だけを返す。使うのは復元だけ（[71](71-mnt-backup.md) §71.7 手順 2a）

**シグネチャ**:
```
fn salvage_products(conn: &DbConnection) -> (Vec<SalvagedProduct>, Option<DbError>)
```

キー・店内コード・商品のほかの欄は、商品の表の 1 回の走査で、同じ行から採る。2 度読んで突き合わせると、索引や行番号が傷んだときに、別の商品の値が付くため。部門と取引先は、走査を終えてから、名前の列だけを引く。その表が壊れていても、番号を失わないため。走査の途中で引くと、引けなかったときに SQLite が走査の位置を行番号で探し直し、傷んだ行番号では、行が抜けるか、走査が終わらない。商品の欄か名前を読めなければ、商品の全体を `None` にする。読取りが途中で止まれば、そこまでの行と error を返す。SQL では並べず、読んだ後に、品名、キーの順に並べる。SQL で並べると、途中で止まったときに 1 行も返らない。

在るかだけを見る `product_exists` は、行の中身を読まない。戻した DB の行が傷んでいても、復元を止めないため。

#### insert_product

**関数要求**: 商品を1件INSERTする。product_codeの重複チェックは呼び出し元（BIZ-01）の責務

**シグネチャ**:
```
fn insert_product(conn: &DbConnection, product: &NewProduct) -> Result<(), DbError>
```

**NewProduct構造体**:
- product_code, jan_code, instore_code（付いていなければ None）, name, department_id, supplier_id, selling_price, cost_price_centi, tax_rate, maker_code, stock_quantity, stock_unit, is_discontinued

**処理ステップ**:
1. INSERT INTO products (...) VALUES (...)を実行
2. created_at, updated_atは現在日時を自動セット

**エラーハンドリング**:
- PRIMARY KEY重複（product_code既存）→ DbError::DuplicateKey(product_code)
- 外部キー制約違反（department_id不正）→ DbError::ForeignKeyViolation(詳細)
- その他SQL実行失敗 → DbError::QueryFailed(詳細)

#### update_product

**関数要求**: 商品の指定フィールドを更新する

**シグネチャ**:
```
fn update_product(conn: &DbConnection, product_code: &str, updates: &ProductUpdates) -> Result<bool, DbError>
```

**ProductUpdates構造体**: 全フィールドがOption型。Someのフィールドだけ更新する。NULLableカラム（supplier_id, maker_code, jan_code）は Option\<Option\<T\>\>（None=更新しない、Some(None)=NULLにする、Some(Some(v))=値を更新）
- jan_code: Option\<Option\<String\>\>
- instore_code: Option\<String\>（店内コードの無い商品に付ける番号。None は今の番号を保つ）
- name: Option\<String\>
- department_id: Option\<i64\>
- supplier_id: Option\<Option\<i64\>\>
- selling_price: Option\<i64\>
- cost_price_centi: Option\<i64\>
- tax_rate: Option\<String\>
- maker_code: Option\<Option\<String\>\>
- stock_unit: Option\<ProductStockUnit\>（D-119。値の検査〈個数の単位どうし〉は BIZ-01-D8、repo は code の文字列で SET するだけ）
- is_discontinued: Option\<bool\>

**処理ステップ**:
1. Someのフィールドだけ SET句に含めるUPDATEを構築
2. updated_at = 現在日時を常に含める
3. WHERE product_code = ? で実行
4. affected_rows == 1 → Ok(true)
5. affected_rows == 0 → Ok(false)（該当商品なし）

`revise_product_price` はこの部分更新契約を使い、`ProductUpdates` には `selling_price` / `cost_price_centi` / 商品の `supplier_id` が NULL の場合だけの `supplier_id` だけを設定する（SPEC-PRV-D5 / SPEC-PRV-D6）。BIZ-01 が旧値との比較と transaction を所有し、IO は全項目更新や業務判断を行わない。

**エラーハンドリング**:
- SQL実行失敗 → DbError::QueryFailed(詳細)

#### find_by_jan_code

**関数要求**: 同じ元JAN の商品を、廃番も含めて全部返す。店内コードの商品は `find_by_instore_code`（一意）、番号が使われているかだけは `is_number_used`（元JAN か店内コード）で引く。

**シグネチャ**:
```
fn find_by_jan_code(conn: &DbConnection, jan_code: &str) -> Result<Vec<Product>, DbError>
```

**処理ステップ**:
1. SELECT * FROM products WHERE jan_code = ? ORDER BY name ASC, product_code ASC
2. 結果をVecで返す（0件ならVec空）

**エラーハンドリング**:
- SQL実行失敗 → DbError::QueryFailed(詳細)

#### 前の JAN の別名（IO-01-D5、proposed・未実装、D-122）

`product_jan_aliases`（[master-tables](../db-design/master-tables.md) §1a）の読取りと追加。transaction は呼出側（BIZ-01 の `update_product`）が所有する。

```rust
fn find_jan_alias(conn: &DbConnection, jan_code: &str) -> Result<Option<String>, DbError>
fn insert_jan_alias(conn: &DbConnection, old_jan: &str, product_code: &str) -> Result<(), DbError>
```

- `find_jan_alias`: `SELECT product_code FROM product_jan_aliases WHERE old_jan = ?1`。比べ方は `find_by_jan_code` と同じ文字列の一致（JAN を数に変えない）。無ければ `None`。
- `insert_jan_alias`: `created_at` に現在日時を入れて 1 行 INSERT する。更新・削除の関数は置かない（消すのは `products` の trigger だけ）。
- `insert_product`・`update_product` は別名を扱わない。`products.jan_code` を書くと、DB の trigger が同じ JAN の別名を同じ transaction の中で消す（master-tables §1a。IO の関数は何もしない）。

**エラーハンドリング**:
既存の `From<rusqlite::Error>`（`src-tauri/src/db/mod.rs` の DbError の変換）のまま、新しい変換を足さない:
- 別名の表の trigger の拒否（`RAISE(ABORT)`、その JAN を持つ商品がある）・SQL 実行失敗 → DbError::QueryFailed(詳細)（BIZ-01 が先に条件を確かめるので、trigger の拒否は通常は起きない）
- 外部キー違反（787、商品が無い）→ DbError::ForeignKeyViolation(SQLite の message)
- PRIMARY KEY 重複（1555）→ DbError::DuplicateKey(SQLite の message)（不変条件により、その JAN を持つ商品が直前まであった別名は無いので、通常は起きない）

### 2.4 product_repo — 部門リポジトリ（同ファイル内）

#### find_department_by_id

**シグネチャ**:
```
fn find_department_by_id(conn: &DbConnection, id: i64) -> Result<Option<Department>, DbError>
```

#### list_departments

**シグネチャ**:
```
fn list_departments(conn: &DbConnection) -> Result<Vec<Department>, DbError>
```

店内コードの次の番号と登録の再送表は `instore_code_repo` が持ち、呼出元の TX で書く（[master §1](../db-design/master-tables.md)）。

### 2.5 product_repo — 取引先リポジトリ（同ファイル内）

#### list_suppliers

**シグネチャ**:
```
fn list_suppliers(conn: &DbConnection) -> Result<Vec<Supplier>, DbError>
```

#### find_or_create_supplier

**関数要求**: 名前で取引先を検索し、なければ作成して返す。サジェスト入力で新規追加する場合に使用（SPEC-PRV-D6）

**シグネチャ**:
```
fn find_or_create_supplier(conn: &DbConnection, name: &str, default_wholesaler_id: Option<i64>) -> Result<Supplier, DbError>
```

**処理ステップ**:
1. `name.trim()` で前後空白を除去し、空文字なら SQL を実行せず入力エラーとして返す
2. SELECT * FROM suppliers WHERE name = ?（trim 後の値）
3. ヒット → 何も変えずに、そのSupplierを返す
4. ヒットなし → INSERT INTO suppliers (name, created_at, default_wholesaler_id) VALUES (?, ?, ?) → 作成したSupplierを返す

#### rename_supplier（SPEC-SUP-D3）

**関数要求**: BIZ-01 で検証済みの取引先名へ更新し、更新後の取引先を返す。業務 validation と transaction は BIZ が所有し、IO は SQL 実行だけを担う。

**シグネチャ**:
```rust
fn rename_supplier(
    conn: &DbConnection,
    supplier_id: i64,
    name: &str,
    updated_at: &str,
) -> Result<Supplier, DbError>
```

**処理ステップ**:
1. `UPDATE suppliers SET name = ?, updated_at = ? WHERE id = ?` を実行する
2. 更新件数が 0 件なら not-found 相当として BIZ が判定できる結果を返す
3. 更新後の `Supplier` を返す

#### merge_partner・unmerge_partner（SPEC-SUP-D4 / D-209）

**関数要求**: メーカーか問屋の重複を残す側へまとめ、直前のまとめを戻す。BIZ-01 が開始した 1 つのトランザクションの中で呼び、IO 自身は commit しない。

**シグネチャ**:
```rust
fn merge_partner(
    conn: &DbConnection,
    kind: PartnerKind,
    source_id: i64,
    target_id: i64,
) -> Result<Option<Merged>, DbError> // どちらかの行が無ければ None

fn unmerge_partner(conn: &DbConnection, merged: &Merged) -> Result<(), DbError>
```

- 相手の種類ごとに、表の名、列、指す所の一覧、下書きの JSON の項目名を 1 か所（`PartnerKind::partner`）に持ち、まとめと取り消しの両方が使う。外部キーの一覧が DB の実際と違えば試験が落ちる。
- 下書きは、`json_tree` で「`supplier_id`（問屋なら `wholesaler_id`）という項目で、値が消す側の ID の所」を探し、`json_set` でそこだけを替える。`json_valid` でない下書きは飛ばす。
- `Merged` は、まとめが消した行と動かした所の一覧で、BIZ が操作ログの `detail_json` に残す。取り消しは、その一覧にある所だけを戻す。戻す条件は [30](30-biz-product-service.md) §4.7.5。
- 消えた行を書き戻すとき、同じ名前があれば `DbError::DuplicateKey`。

#### set_supplier_default_wholesaler（D-209）

```rust
fn set_supplier_default_wholesaler(
    conn: &DbConnection,
    supplier_id: i64,
    wholesaler_id: Option<i64>,
) -> Result<bool, DbError> // メーカーが無ければ false
```

#### list_suppliers_with_usage（SPEC-SUP-D8）

**関数要求**: UI-15 の一覧用に、取引先全件と関連商品数・入庫記録数を name 昇順で返す。0 件の取引先も一覧から落とさない。

**シグネチャ**:
```rust
fn list_suppliers_with_usage(
    conn: &DbConnection,
) -> Result<Vec<SupplierUsageRow>, DbError>
```

**SupplierUsageRow（IO 内部型）**:
- supplier: Supplier
- product_count: i64
- receiving_record_count: i64
- default_wholesaler_id: Option<i64>

**処理ステップ**:
1. suppliers を基点に、products と receiving_records をそれぞれ supplier_id で COUNT する
2. 2 つの参照表を同時 JOIN して件数を水増ししないよう、独立した集約結果または相関 subquery で数える
3. `ORDER BY suppliers.name ASC` で全件を返す

IO / BIZ / CMD の公開関数名は `list_suppliers_with_usage` に統一し、用途別の別名は作らない。wire DTO `SupplierWithUsage` への変換は BIZ-01 が所有する。

#### 問屋（wholesalers。D-178 / REQ-108）

```rust
struct Wholesaler { id: i64, name: String, year_end_cutoff: Option<String> }

fn list_wholesalers(conn: &DbConnection) -> Result<Vec<Wholesaler>, DbError> // name 昇順の全件
fn find_wholesaler_by_id(conn: &DbConnection, id: i64) -> Result<Option<Wholesaler>, DbError>
fn find_wholesaler_by_name(conn: &DbConnection, name: &str) -> Result<Option<Wholesaler>, DbError> // 重複の検査（完全一致）
fn insert_wholesaler(conn: &DbConnection, name: &str, year_end_cutoff: Option<&str>) -> Result<Wholesaler, DbError> // created_at は現在日時
fn update_wholesaler(conn: &DbConnection, id: i64, name: &str, year_end_cutoff: Option<&str>) -> Result<(), DbError> // name・year_end_cutoff・updated_at を 1 つの UPDATE で
```

`Wholesaler` はそのまま wire に出る（`Supplier` と同じ）。名前と境の検査は BIZ-01（[30](30-biz-product-service.md) §4.7.7）。まとめは上の `merge_partner`。

---

### 2.6 product_repo — 価格履歴リポジトリ（同ファイル内）

#### insert_price_history

**シグネチャ**:
```
fn insert_price_history(conn: &DbConnection, history: &NewPriceHistory) -> Result<(), DbError>
```

**NewPriceHistory構造体**:
- product_code, old_selling, new_selling, old_cost_centi, new_cost_centi

**処理ステップ**:
1. INSERT INTO price_history (..., changed_at) VALUES (..., 現在日時)

#### list_price_history（SPEC-PRV-D9）

**関数要求**: 商品のキーに紐付く価格履歴を新しい順で取得する

**シグネチャ**:
```rust
fn list_price_history(
    conn: &DbConnection,
    product_code: &str,
    limit: u32,
) -> Result<Vec<PriceHistoryEntry>, DbError>
```

**PriceHistoryEntry構造体**:
- id, old_selling_price, new_selling_price, old_cost_price_centi, new_cost_price_centi, changed_at

**処理ステップ**:
1. `limit` は呼出し既定 10、上限 100 とし、100 超は 100 に丸める
2. `WHERE product_code = ? ORDER BY changed_at DESC, id DESC LIMIT ?` で取得する
3. `product_code` が存在しない場合もエラーにせず空配列を返す

---

### 2.7 inventory_repo — 在庫変動リポジトリ（第2段階で必要な関数のみ）

#### insert_movement

**関数要求**: inventory_movementsに1行INSERTする。全ての在庫変動記録の共通入口

**シグネチャ**:
```
fn insert_movement(conn: &DbConnection, movement: &NewMovement) -> Result<i64, DbError>
```

**NewMovement構造体**:
- product_code, movement_type, quantity, stock_after, reference_type, reference_id, note

**実装時の差分**: movement_type と reference_type は DB_DESIGN.md の CHECK 制約値が固定のため、
実装では String ではなく MovementType / ReferenceType enum を使用。as_str() で同じ文字列に変換
されるため振る舞いは同一。typo によるランタイムエラーをコンパイル時に検出する目的。

**処理ステップ**:
1. INSERT INTO inventory_movements (..., is_voided, created_at) VALUES (..., 0, 現在日時)
2. 挿入されたIDを返す

---

### 2.8 system_repo — 操作ログ・アプリ設定リポジトリ

#### insert_operation_log

**シグネチャ**:
```
fn insert_operation_log(conn: &DbConnection, log: &NewOperationLog) -> Result<(), DbError>
```

**NewOperationLog構造体**:
- operation_type: String, summary: String, detail_json: Option<String>

**処理ステップ**:
1. INSERT INTO operation_logs (..., created_at) VALUES (..., 現在日時)

#### latest_partner_log（D-209）

```rust
fn latest_partner_log(conn: &DbConnection) -> Result<Option<(String, Option<String>)>, DbError>
```

`partner_merge` と `partner_merge_undo` を合わせて、ID がいちばん大きい操作ログの種類と `detail_json` を返す。どちらも無ければ None。

#### get_setting（第6段階追加）

**関数要求**: app_settingsからキーに対応する値を取得する

**シグネチャ**:
```
fn get_setting(conn: &DbConnection, key: &str) -> Result<Option<String>, DbError>
```

**処理ステップ**:
1. `SELECT value FROM app_settings WHERE key = ?1`
2. 行あり → `Some(value)` を返す
3. 行なし → `None` を返す

#### get_all_settings（第6段階追加）

**関数要求**: app_settingsの全キー・値ペアを取得する

**シグネチャ**:
```
fn get_all_settings(conn: &DbConnection) -> Result<Vec<AppSetting>, DbError>
```

**AppSetting構造体**:
```
#[derive(Debug, serde::Serialize)]
struct AppSetting {
    key: String,
    value: String,
    updated_at: String,
}
```

**処理ステップ**:
1. `SELECT key, value, updated_at FROM app_settings ORDER BY key`
2. 各行を `AppSetting` に変換して `Vec` に格納

#### upsert_setting（第6段階追加）

**関数要求**: app_settingsにキー・値を挿入または更新する

**シグネチャ**:
```
fn upsert_setting(conn: &DbConnection, key: &str, value: &str) -> Result<(), DbError>
```

**処理ステップ**:
1. `INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET value = ?2, updated_at = ?3`
2. updated_atは現在日時（ISO 8601）

#### list_operation_logs（第6段階追加、UI-11c-D2/D3 で期間 predicate 拡張）

**関数要求**: 操作ログをページング付きで取得する。オプションでoperation_typeフィルタ、オプションで期間（JST暦日）フィルタ

**シグネチャ**:
```
fn list_operation_logs(
    conn: &DbConnection,
    page: u32,
    per_page: u32,
    operation_type: Option<&str>,
    start_date: Option<&str>,  // UI-11c-D2。YYYY-MM-DD。呼び出し元（CMD層）が形式検証済み
    end_date: Option<&str>,    // UI-11c-D2。YYYY-MM-DD。呼び出し元（CMD層）が形式検証済み・start<=endを保証済み
) -> Result<PaginatedResult<OperationLog>, DbError>
```

**OperationLog構造体**:
```
#[derive(Debug, serde::Serialize)]
struct OperationLog {
    id: i64,
    operation_type: String,
    summary: String,
    detail_json: Option<String>,
    created_at: String,
}
```

**処理ステップ**:
1. page/per_page のバリデーション（page >= 1、per_page >= 1）を行い、per_page は D-031 の `PAGINATION_MAX_PER_PAGE = 200` でクランプする。
2. `page` / clamp後の`per_page`を`i64`へ変換してから、`offset = (page_i64 - 1) * per_page_i64`を計算する。`u32`上で乗算しないため、`u32::MAX`のpositive pageでもpanic/wrapせずSQLiteへ範囲外offsetとして渡り、空の`items`を返す。
3. WHERE句の構築（すべて `AND` で連結、該当条件がなければ句を追加しない）:
   - `operation_type` が `Some` → `operation_type = ?`
   - `start_date` が `Some` → `created_at >= '{start_date}T00:00:00'`
   - `end_date` が `Some` → `created_at < '{end_date + 1日}T00:00:00'`（`end_date` をパースし1日加算した日付文字列を使う。JST暦日の end-next-day exclusive predicate、UI-11c-D2）
4. `SELECT id, operation_type, summary, detail_json, created_at FROM operation_logs [WHERE ...] ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?`
5. `SELECT COUNT(*) FROM operation_logs [WHERE ...]` で、**手順3と全く同じ WHERE句・同じパラメータ**を使って総件数取得する（row query と count query の predicate 同一性、UI-11c-D3。片方だけ期間条件を落とすと pagination の total_count と実際の表示件数が矛盾する）。
6. `start_date` / `end_date` が両方 `None` の場合は既存動作（フィルタなし）を完全維持する。既存呼び出し元・既存テストへの影響はない。
7. `PaginatedResult<OperationLog>` を返す

**設計判断（UI-11c-D2）**: 本関数は JST暦日の inclusive/exclusive 境界（end は翌日00:00:00未満）を採用する。操作ログは監査用途のため保存の時刻の境界の厳密さを優先する（`docs/decision-log.md` D-037）。在庫変動の履歴は D-118 の b2 で保存の時刻でなく業務日（`YYYY-MM-DD`）の両端を含む比べに変わった（[44](44-cmd-inventory.md) の `list_movements`）。

#### find_distinct_operation_types（新規、UI-11c-D4）

**関数要求**: 保持中の operation_logs 全体から distinct な operation_type を返す。現在ページや現在の filter 済み結果からの生成を避け、フィルタ選択肢の完全なソースにする（[43](43-cmd-settings-log.md) §43.5.1）。

**シグネチャ**:
```
fn find_distinct_operation_types(conn: &DbConnection) -> Result<Vec<String>, DbError>
```

**処理ステップ**:
1. SQL実行: `SELECT DISTINCT operation_type FROM operation_logs ORDER BY operation_type ASC`
2. 結果を `Vec<String>` にマッピング
3. 0件でも `Ok(空Vec)` を返す（エラーではない）

**入力例**: なし（引数なし）
**出力例**: `["backup_create", "product_create", "receiving_create"]`

**エラーハンドリング**:
- SQL実行失敗 → DbError::QueryFailed(詳細)

#### delete_old_logs（第6段階追加）

**関数要求**: 指定日数を超えた古い操作ログを削除する

**シグネチャ**:
```
fn delete_old_logs(conn: &DbConnection, retention_days: u32) -> Result<usize, DbError>
```

戻り値: 削除した行数

**処理ステップ**:
1. カットオフ日を計算: `chrono::Local::now().date_naive().checked_sub_days(chrono::Days::new(u64::from(retention_days)))`
   - `None`（日付の範囲の外。それより前の記録は無い）→ 何も消さず `Ok(0)` を返す（panic しない。[72](72-mnt-log-manager.md) §72.4 の手順 4、MNT-02-D1）
2. カットオフ日をISO 8601の日付開始時刻に変換: `{YYYY-MM-DD}T00:00:00`
3. `DELETE FROM operation_logs WHERE created_at < ?1`
4. `conn.changes()` で削除行数を取得して返す

---

### 2.9 stocktake_repo — 棚卸しリポジトリ

#### find_active_stocktake

**関数要求**: status='in_progress'の棚卸しを取得する

**シグネチャ**:
```
fn find_active_stocktake(conn: &DbConnection) -> Result<Option<Stocktake>, DbError>
```

**処理ステップ**:
1. SELECT * FROM stocktakes WHERE status = 'in_progress' ORDER BY started_at DESC, id DESC LIMIT 1
   （複数 in_progress が存在する不整合時にも返却を決定的にするため ORDER BY を明示）

---

### 2.11 stocktake_repo — 棚卸しリポジトリ拡張（BIZ-06 用）

#### 始める・やめる・差し替えの読取り（`pub(crate)`）

```
pub(crate) fn insert_stocktake(conn: &DbConnection, started_at: &str, start_count_id: i64, replaces_id: Option<i64>) -> Result<i64, DbError>
pub(crate) fn delete_active_stocktake(conn: &DbConnection, id: i64) -> Result<(), DbError>
pub(crate) fn any_product(conn: &DbConnection) -> Result<bool, DbError>
pub(crate) fn first_of_chain(conn: &DbConnection, id: i64) -> Result<(i64, i64), DbError>
pub(crate) fn find_completed_replacement(conn: &DbConnection, id: i64) -> Result<Option<i64>, DbError>
```

- `insert_stocktake`: 始めた時の計数の印と、差し替える棚卸し（無ければ NULL）を持つ進行中の header を書き、id を返す
- `delete_active_stocktake`: `status = 'in_progress'` の header だけを消す（終えた棚卸しは消えない）
- `first_of_chain`: `replaces_id` をたどった初めの棚卸しの id と `start_count_id`（差し替えでなければ自分の値）
- `find_completed_replacement`: その棚卸しを差し替えて終えた棚卸しの id

#### find_stocktake_by_id

**シグネチャ**:
```
fn find_stocktake_by_id(conn: &DbConnection, id: i64) -> Result<Option<Stocktake>, DbError>
```

#### complete_stocktake

**関数要求**: 棚卸しを完了状態に更新する

**シグネチャ**:
```
fn complete_stocktake(conn: &DbConnection, id: i64, total_cost: i64, completed_at: &str, base_date: &str) -> Result<(), DbError>
```

**処理ステップ**:
1. UPDATE stocktakes SET status = 'completed', total_cost = ?, completed_at = ?, base_date = ? WHERE id = ? AND status = 'in_progress'（基準日。D-167）
2. affected_rows == 0 → DbError::NotFound（該当棚卸しが存在しないか完了済み）

#### 評価の明細（`pub(crate)`）

```
pub(crate) fn is_count_valued(conn: &DbConnection, count_id: i64) -> Result<bool, DbError>
pub(crate) fn list_targets(conn: &DbConnection, stocktake: &Stocktake) -> Result<Vec<StocktakeTarget>, DbError>
pub(crate) fn insert_stocktake_item(conn: &DbConnection, stocktake_id: i64, item: &NewStocktakeItem) -> Result<(), DbError>
pub(crate) fn list_stocktake_items(conn: &DbConnection, stocktake_id: i64) -> Result<Vec<StocktakeRecordItemRow>, DbError>
```

- `is_count_valued`: 終えた棚卸しの明細（差し替えられた棚卸しのものも含む）が、その計数で評価しているか
- `list_targets`: 全部の商品を、商品名の順（同じ名はキーの順）で返す。商品ごとに、取り消していないいちばん新しい計数、それが始めた後のものか（`counted_after_start`）、今の原価と写しの在庫、差し替える棚卸しの明細（計数・原価・初期在庫の選択。無ければ None）を持つ。その計数は商品ごとの `MAX(id)` をまとめて 1 回で求め、商品ごとに読み直さない
- `insert_stocktake_item`: 終えるときに評価の 1 行を書く。書き換える関数は持たない
- `list_stocktake_items`: 終えた棚卸しの明細を、評価に使った計数・商品名・部門名・単位と一緒に、商品名の順で返す（進行中なら空。[35](35-biz-stocktake-service.md) §20.6a の記録の詳細と、進行中の一覧の前回の数が使う）

#### find_last_completed_stocktake

**関数要求**: 前回の棚卸し（最後に完了した 1 件）の id・完了の日時・評価額を取得する（UI-10-D5）

**シグネチャ**:
```
fn find_last_completed_stocktake(conn: &DbConnection, before: Option<i64>) -> Result<Option<LastStocktakeSummary>, DbError>
```

**処理ステップ**:
1. `status = 'completed'` で、`before` があれば id がそれより小さいもののうち、id のいちばん大きい 1 件。進行中は 1 つだけなので、始めた順が終えた順で、差し替えた方が差し替えられた方より後になる
2. 結果なし → Ok(None)。完了の処理が completed_at と total_cost を同じ UPDATE で書くので、完了した行の 2 つの列は空にならない

#### 翌年の分の読み書き（D-178・D-204、`pub(crate)`）

```
pub(crate) fn list_next_year_candidate_rows(conn: &DbConnection) -> Result<Vec<NextYearCandidateRow>, DbError>
pub(crate) fn list_wholesaler_cutoffs(conn: &DbConnection) -> Result<Vec<String>, DbError>
pub(crate) fn list_unassigned_receiving_items(conn: &DbConnection, after: &str, base_date: &str) -> Result<Vec<UnassignedReceivingItemRow>, DbError>
pub(crate) fn update_receiving_item_year(conn: &DbConnection, receiving_item_id: i64, cutoff: &str, next_year: bool) -> Result<bool, DbError>
```

- `list_next_year_candidate_rows`: 取り消していない入庫（`canceled_at IS NULL`）の明細を、入庫の問屋（`wholesaler_id`）のうち境のあるもの（`year_end_cutoff IS NOT NULL`）と products に JOIN し、明細 id・入庫 id・問屋名・境・`asked_cutoff`・`next_year`・`receiving_date`・商品のキー・商品名・数量・単位を、届いた日・明細 id の順で返す。日付の比べ（境 < 届いた日 ≤ 基準日）と、今の境への答えかどうかは SQL に置かず BIZ-06 の `next_year_breakdown` が持つ（[35](35-biz-stocktake-service.md) の「完了」。規則を 2 か所に書かない）
- `list_wholesaler_cutoffs`: 境のある問屋の `year_end_cutoff`（境のある問屋の有無と、問屋の決まらない入庫の範囲の始まりを BIZ が求める）
- `list_unassigned_receiving_items`: 取り消していない `wholesaler_id IS NULL` の入庫のうち `after < receiving_date <= base_date` のものの明細（入庫 id・届いた日・商品のキー・商品名・数量・単位。届いた日・入庫 id・明細 id の順）
- `update_receiving_item_year`: 明細の `next_year` と `asked_cutoff` を書く。明細が無い・入庫が取り消してある・`cutoff` が問屋の今の境でないときは、書かずに false

#### 要再確認の一覧の読取り（`pub(crate)`）

```
pub(crate) fn find_stock_copy(conn: &DbConnection, product_code: &str) -> Result<Option<StockCopyRow>, DbError> // 商品の写し（名前・単位・在庫・要再確認の印と範囲）
pub(crate) fn list_recheck_product_codes(conn: &DbConnection) -> Result<Vec<String>, DbError> // 写しが要再確認の商品のキー（商品名の順。35「読取り」）
```

#### find_all_stock_quantities

**関数要求**: 全商品の写しの 4 項目（`stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`）と product_code, name, stock_unit を取得する（BIZ-07 整合性チェック用。[36](36-biz-integrity-check.md)）

**シグネチャ**:
```
fn find_all_stock_quantities(conn: &DbConnection) -> Result<Vec<StockCopyRow>, DbError>
```

**StockCopyRow構造体**:
- product_code: String, name: String, stock_unit: ProductStockUnit, stock_quantity: i64, stock_recheck: bool, stock_range_low: Option\<i64\>, stock_range_high: Option\<i64\>

**処理ステップ**:
1. SELECT product_code, name, stock_unit, stock_quantity, stock_recheck, stock_range_low, stock_range_high FROM products ORDER BY product_code ASC
