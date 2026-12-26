# BIZ-09 システム設定・操作ログサービス

## 38.1 概要

`biz::system_service` は、システム設定と操作ログに関する CMD 層からの要求を受け、`db::system_repo` を呼び出す BIZ 境界である。D-060 に従い、操作ログの日付 validation は本サービスが所有する。

## 38.2 get_all_settings

**関数要求**: 保存済みのシステム設定を一覧で返す。`register_last_read`（会計を読み終えた印）だけは返さない。読めなかった記録の番号が入り、画面に使い道が無いからだ（[28](28-io-square-sales.md)）。

**シグネチャ**:
```rust
pub fn get_all_settings(conn: &DbConnection) -> Result<Vec<AppSetting>, BizError>
```

**処理ステップ**:
1. `system_repo::get_all_settings(conn)` を呼び出す。
2. `register_last_read` を除き、ほかの設定を順序を変えずに返す。

**エラーハンドリング**: `DbError` は `BizError::DatabaseError` へ変換する。

## 38.3 upsert_setting

**関数要求**: 指定キーの設定値を追加または更新する。`backup_retention_days`（バックアップの保存日数）だけは値を検査し、1 以上の整数でなければ保存しない（店の決定 TD-841。掃除 [71](71-mnt-backup.md) MNT-01-D3 は `0` で今日より前の控えを全部消し、数字でない値で黙って止まるため）。`register_last_read`（会計を読み終えた印）は保存しない: 会計の保存だけが進める（[34](34-biz-sales-service.md)。先へ進むと、その間の会計を読まない）。`register_items_read`（レジの商品を読み終えた印）も保存しない: 商品の読取りの保存だけが進める（[37](37-biz-register-items.md)）。`restore_missing_products`（復元で消えた商品の一覧）も保存しない: 復元だけが書く（[71](71-mnt-backup.md) §71.7。書き換えると、入れ直しに別の商品の番号を渡せる）。`restored_backup`（戻した後のバックアップの印）も保存しない: 復元と時計だけが書く（71 の MNT-01-D17。書き換えると、戻した後の 1 本をとらない）。`register_link`（つないだ店舗）も保存しない: 店舗を確かめた接続だけが書く（[45](45-cmd-register-link.md) の SPEC-LINK-D3）。ほかの key は検査しない。

**シグネチャ**:
```rust
pub fn upsert_setting(
    conn: &DbConnection,
    key: &str,
    value: &str,
) -> Result<(), BizError>
```

**処理ステップ**:
1. `key` が `backup_retention_days` のとき、`value` が ASCII の数字だけ（空・前後の空白・`+`・`-`・小数・指数・全角を含まない）で、`i32` として読めて 1 以上であることを確かめる。外れたら保存せず `BizError::ValidationFailed("保存日数は 1 以上の整数で入れてください")` を返す。
1a. `key` が `register_last_read`・`register_items_read`・`restore_missing_products`・`restored_backup`・`register_link` のどれかなら保存せず `BizError::ValidationFailed("この設定は、設定の更新からは変えられません")` を返す（画面はこの key を書かない。wire からの書込みだけに当たる）。
2. `key` と `value` を `system_repo::upsert_setting` へ渡す。
3. repository の成功結果を返す。

**エラーハンドリング**: `DbError` は `BizError::DatabaseError` へ変換する。検査の拒否は CMD で `validation` になり、画面は今の error の表示の経路でその文を出す。

## 38.4 list_operation_logs

**関数要求**: pagination、operation type、JST 暦日範囲の条件で操作ログを検索する。

**シグネチャ**:
```rust
pub fn list_operation_logs(
    conn: &DbConnection,
    page: u32,
    per_page: u32,
    operation_type: Option<&str>,
    start_date: Option<&str>,
    end_date: Option<&str>,
) -> Result<PaginatedResult<OperationLog>, BizError>
```

**処理ステップ**:
1. `start_date` と `end_date` が、ASCII 数字とハイフンによる 10 文字固定の `YYYY-MM-DD` であり、実在する暦日であることを検証する。
2. 両日が指定された場合は `start_date <= end_date` を検証する。同日は許可する。
3. 検証通過後、全検索条件を `system_repo::list_operation_logs` へ渡す。
4. repository が返す `PaginatedResult<OperationLog>` をそのまま返す。

`per_page` の上限は D-031 の共通定数に従い repository 層が 200 にクランプする。本サービスでは別の上限判定を重複させない。

**エラーハンドリング**:
- 日付形式または実在暦日の不正は `BizError::ValidationFailed("開始日・終了日はYYYY-MM-DD形式で入力してください")`。
- `start_date > end_date` は `BizError::ValidationFailed("開始日は終了日と同じ日か、それより前の日付にしてください")`。
- `DbError` は `BizError::DatabaseError` へ変換する。

## 38.5 list_distinct_operation_types

**関数要求**: 保存済み操作ログに存在する operation type の重複なし一覧を返す。

**シグネチャ**:
```rust
pub fn list_distinct_operation_types(
    conn: &DbConnection,
) -> Result<Vec<String>, BizError>
```

**処理ステップ**:
1. `system_repo::find_distinct_operation_types(conn)` を呼び出す。
2. repository が返す一覧を順序を変えずに返す。

**エラーハンドリング**: `DbError` は `BizError::DatabaseError` へ変換する。

## 38.6 テスト

- REQ-905: 初期設定一覧取得と設定 upsert の永続化を BIZ public 関数経由で検証する。
- REQ-901 / MNT-01-D3: `backup_retention_days` は `0`・`-1`・空・`abc`・`1.5`・前後の空白・`+3`・指数・全角・`i32` の上限の外を拒否して保存せず、`1`・`3`・`30`・`i32` の上限を保存することを検証する。ほかの key は検査しないことを検証する。
- REQ-902: strict ASCII `YYYY-MM-DD`、実在暦日、同日許可、範囲逆転の validation 契約を検証する。
- REQ-902: repository error が `BizError::DatabaseError` へ変換されることを検証する。
- REQ-902: operation type 一覧の repository 委譲を検証する。
