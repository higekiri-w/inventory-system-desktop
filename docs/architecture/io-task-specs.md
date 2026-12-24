# タスク仕様（IO層）

> [D-194](../adr/2026-12-18-square-register.md)。店舗を確認した商品の送受信と、会計・支払い・返金別の再取得を足す。数量と単位、時刻の由来、版の欠落を区別して BIZ に渡す。

## 計数の置き場と在庫の求め直しの契約（D-118）

D-188のIO-01はキー検索と番号の候補検索を分ける（20 §2.3・2.11）。IO-03は元JAN・任意の店内コード列を文字列で往復する（26 §18）。

SPEC-STK-CNT-D1・D2・D9（[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）。IO-01 は [20](../function-design/20-io-product-repo.md) / [21](../function-design/21-io-inventory-repo.md) の契約で、業務日付きの movement と計数（`stock_counts`）を保存し、写しの列を書く（呼ぶのは BIZ の求め直しの関数だけ）。TX の開始と確定と業務の判断は BIZ が所有する。

> **親文書**: [ARCHITECTURE.md](../ARCHITECTURE.md)
> **入力ドキュメント**: `docs/spec/requirements.md`、`docs/spec/requirements-coverage.md`、DB_DESIGN.md（テーブル定義書）

---

### IO-01: SQLiteデータアクセス層

**タスク要求**: 全テーブルへのCRUD操作、DB接続管理、初期設定を提供する

**理由**: DB操作をIO層に集約することで、BIZ層がSQLを直接書かなくて済む。DB固有の設定（PRAGMA、WALモード等）もここで一元管理

**【データ構造】**

- 各テーブルに対応するRust構造体（Product, Department, Supplier, ReceivingRecord, ...）
- クエリ結果をRust構造体にマッピング

**【処理構造】**

**DB接続初期化:**
1. SQLiteファイルを開く（なければ作成）
2. PRAGMA foreign_keys = ON
3. PRAGMA journal_mode = WAL
4. PRAGMA busy_timeout = 5000
5. MNT-03（マイグレーション）を呼び出してスキーマを最新化

**リポジトリパターン（実装時の分割単位）:**
- product_repository: products, departments, suppliers, price_history のCRUD
- inventory_repository: inventory_movements, receiving_records/items, disposal_records/items, transfer_records/items のCRUD
- stocktake_repository: stocktakes, stocktake_items, stocktake_in_year_receivings の読み書き。計数（stock_counts）は inventory_repository
- system_repository: operation_logs, app_settings のCRUD

**【制御構造】**
- コネクションプールは不要（1人運用デスクトップアプリ、単一接続で十分）
- トランザクション管理はBIZ層が開始/コミット/ロールバックを指示し、IO層が実行
- 検索一覧と filter 全件処理は [20 §2.3 `search_products`](../function-design/20-io-product-repo.md#search_products) の keyword 条件を共有する（SPEC-PRV-D2）
- 価格改定は products の価格・NULL supplier_id だけを部分更新し、price_history の old/new 4 値を同じ BIZ transaction で書ける repository 関数を提供する（SPEC-PRV-D5 / D6）
- `find_or_create_supplier` は trim 後の name を使い、空文字を拒否する。`list_price_history` は `changed_at DESC, id DESC`、既定 10・上限 100、不存在 product_code は空配列とする（SPEC-PRV-D6 / D9）

---

### IO-03: 商品マスタCSVインポーター

**タスク要求**: 利用者が作成したCSVファイルを読み込み、構造化データに変換する

**理由**: 初期データ投入（4000商品）やマスタ更新で、Excelで作ったCSVを取り込む。エンコーディングの違いを吸収する

**【データ構造】**

入力: 生バイト列

出力: ImportParseResult
- headers: Vec<String>
- rows: Vec<HashMap<String, String>>（ヘッダ名→値のマップ）
- parse_errors: Vec<ParseError>

**【処理構造】**

1. エンコーディング判定
   - 先頭3バイトがBOM（0xEF 0xBB 0xBF）→ UTF-8としてデコード（BOMは除去）
   - それ以外 → CP932としてstrictデコード
   - デコード失敗 → エラー
2. 改行で分割（\r\n / \n / \r）
3. 1行目をヘッダとしてパース（カンマ区切り）
4. 2行目以降をデータ行としてパース
   - フィールド数がヘッダと一致しない → parse_errorsに追加
5. ImportParseResultを返す

**【制御構造】**
- ステートレス
- ヘッダ検証（必須列の確認）はBIZ-01側の責務

---

### IO-05: レポートCSVエクスポーター

**タスク要求**: 行列データをCSVファイルに変換する

**理由**: 番号入りCSV（BIZ-01）と、後で作る売上・入出庫の出力が、同じ形（UTF-8 BOM・囲み）の CSV を書くため

**【データ構造】**

入力: Vec<Vec<String>>（行列データ）+ Vec<String>（ヘッダ）

出力: CSVファイルバイト列（UTF-8 BOM付き）

**【処理構造】**

1. ヘッダ行を書き込み
2. データ行を書き込み（カンマ区切り、ダブルクォート囲み）
3. UTF-8 BOM（0xEF 0xBB 0xBF）を先頭に付与
4. バイト列を返す

**【制御構造】**
- ステートレス
