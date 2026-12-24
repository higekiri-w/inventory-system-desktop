# 在庫管理システム テーブル定義書

> [D-194](adr/2026-12-18-square-register.md)。会計・支払い・返金と店の訂正の表は L4a（[レジの会計](db-design/register-tables.md)、設計済み・未実装）、実測に含む明細の表は L6 で足す。

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1・D2・D9）の保存の契約。列と制約の正本は下の各 db-design の同名の節。

- 写しの列（`stock_recheck`・範囲）: [master](db-design/master-tables.md)。入出庫の TX との接続: [transaction](db-design/transaction-tables.md)。
- 業務日（`business_date`）・計数の表（`stock_counts`）・求め直し・棚卸し: [tracking](db-design/tracking-system-tables.md)。

`products.stock_quantity` は記録から求め直した写しで、書くのは BIZ の求め直しの関数だけ（D-051 の原則、D-118）。

> **現行スキーマの入口**: 今の表・列は下の「テーブル定義（詳細）」から `db-design/` の各文書、流れは [業務データフロー](diagrams/current-system.md)。起点の SQL は `src-tauri/src/db/schema_v_base.rs`、適用順序は `src-tauri/src/db/migration.rs`。
> **図と本文の位置付け**: 現行構造と完成形の将来設計を区別する。

---

## テーブル一覧

| # | テーブル名 | 種別 | 対応REQ | 役割 |
|---|-----------|------|---------|------|
| 1 | products | マスタ | REQ-101〜104 | 不変キー、元JAN、店内コード。予約・再送表は [master §1](db-design/master-tables.md)、復元後の照合は71 §71.7。番号入りCSV の準備の対応は `instore_code_csv_lines`（列は内容hash の全桁 `csv_content_hash`・元行 `csv_line_no`・使った予約の店内コード `instore_code`。主キーは内容hash と元行、店内コードは `instore_code_reservations(instore_code)` を外部キーで指す。1 つの予約に対応が何行も付く。master §1）。 |
| 1a | product_jan_aliases | マスタ | REQ-104 | 前の JAN の別名（JAN を直した商品の前の JAN を同じ商品へたどる。proposed・未実装、D-122） |
| 2 | departments | マスタ | REQ-103 | 商品の現在の所属。 |
| 3 | suppliers | マスタ | REQ-201 | 取引先マスタ。サジェスト入力の元データ |
| 3a | wholesalers | マスタ | REQ-108, 201, 205 | 問屋マスタ（名前と年内の境。D-178） |
| 4 | receiving_records | トランザクション | REQ-201 | 入庫記録ヘッダ |
| 5 | receiving_items | トランザクション | REQ-201 | 入庫記録明細（商品ごと） |
| 5a | receiving_drafts | トランザクション | REQ-201 | 入庫下書き・確定待ち・再送結果 |
| 10 | disposal_records | トランザクション | REQ-204 | 廃棄・破損記録ヘッダ |
| 11 | disposal_items | トランザクション | REQ-204 | 廃棄・破損記録明細（商品ごと） |
| 11a | transfer_records | トランザクション | REQ-210 | 振替（詰め替え・切り分け）の記録ヘッダ（D-143） |
| 11b | transfer_items | トランザクション | REQ-210 | 振替の記録明細（商品ごと。減らす / 増やす の向き） |
| 14 | inventory_movements | 在庫追跡 | REQ-303 | 在庫変動履歴（全ての在庫増減の記録） |
| 15 | price_history | 在庫追跡 | REQ-102 | 価格変更履歴 |
| 16 | stocktakes | 棚卸し | REQ-205 | 棚卸しヘッダ（始めた時の印と、差し替える棚卸し） |
| 17 | stocktake_items | 棚卸し | REQ-205 | 終えた棚卸しの明細（商品ごとの評価。終えるときに書く） |
| 17a | stock_counts | 棚卸し | REQ-205 | 計数の置き場（数えた日を持つ append-only の計数。D-118・D-203） |
| 18 | operation_logs | システム | QR-06 | 操作ログ |
| 19 | app_settings | システム | QR系 | アプリ設定（キー・バリューストア） |
| 26 | register_documents | レジの会計 | REQ-401 | レジから読んだ会計・支払い・返金の記録（26〜31 は設計済み・未実装。D-194 の L4a） |
| 27 | sales | レジの会計 | REQ-401, 501, 502 | 完了した会計 |
| 28 | sale_lines | レジの会計 | REQ-202, 401, 501, 502 | 会計の行。渡した行と戻った行、行の結論 |
| 29 | sale_moves | レジの会計 | REQ-202, 401 | 行が動かした品と数 |
| 30 | sale_payments | レジの会計 | REQ-401, 501, 502 | 成立した受取と返金 |
| 31 | store_answers | レジの会計 | REQ-203, 401 | 店が直した品・数・売れた日 |

---

D-191（REQ-201）。[下書きと確定結果](db-design/transaction-tables.md) は入庫記録から独立して保存する。[商品登録の表](db-design/master-tables.md) は単独の確定に既存の再送表を用い、未確認の結果を印で識別する。

## テーブル定義（詳細）

各テーブルのカラム定義・設計意図・業務シナリオは以下のサブドキュメントに記述:

| グループ | ファイル | テーブル |
|---------|---------|---------|
| マスタ | [db-design/master-tables.md](db-design/master-tables.md) | products, product_jan_aliases（proposed、D-122）, departments, suppliers, wholesalers |
| トランザクション | [db-design/transaction-tables.md](db-design/transaction-tables.md) | receiving_records/items, receiving_drafts, disposal_records/items, transfer_records/items |
| レジの会計（設計済み・未実装） | [db-design/register-tables.md](db-design/register-tables.md) | register_documents, sales, sale_lines, sale_moves, sale_payments, store_answers |
| 在庫追跡・棚卸し・システム | [db-design/tracking-system-tables.md](db-design/tracking-system-tables.md) | inventory_movements, price_history, stocktakes/items, stock_counts, operation_logs, app_settings |

---

## 設計方針メモ

### SQLite固有の考慮事項
- **外部キー制約**: SQLiteはデフォルトで外部キーが無効。`PRAGMA foreign_keys = ON;` を接続時に必ず実行する
- **日時の格納**: TEXT型でISO 8601形式（例: 2026-03-21T19:45:00）。SQLiteにはDATETIME型がないが、TEXT型でISO 8601ならソート・比較が正しく動く
- **BOOLEAN型**: SQLiteにはBOOLEAN型がないため、INTEGER型で0/1を使用
- **トランザクション**: 入庫・廃棄等の「ヘッダ＋明細＋在庫更新＋変動履歴」はBEGIN〜COMMITで一括コミット。途中で失敗したらROLLBACK
- **マイグレーション**: バージョン管理テーブル（schema_versions）で適用履歴を保持し、アプリ起動時に未適用migrationを順に実行する。業務テーブル一覧とは別の管理表

### ポリモーフィック関連の整合性
- inventory_movementsのreference_type + reference_idはアプリケーション側で整合性を担保
- reference_typeの許容値はCHECK制約で固定（指摘#11対応）
- 参照先のテーブルとIDが正しいかはビジネスロジック層でチェック
- 不整合が起きた場合は操作ログに記録して警告

### 日時書式規約（指摘#18対応）
- `*_date` カラム: YYYY-MM-DD（日付のみ。例: receiving_date, disposal_date, transfer_date）
- アプリが記録する日時: YYYY-MM-DDTHH:MM:SS（日時。例: created_at, updated_at, canceled_at）
- レジの会計から受けた日時（設計済み・未実装）は UTC で持ち、日の列だけを日本の日付にする。書式は [レジの会計](db-design/register-tables.md) に従う。
- タイムゾーン: 上のレジの会計の日時を除き、ローカル（JST）で統一。UTCにしない（1店舗のローカルアプリのため）

### D-6: 入出庫記録・在庫変動追跡の完成形（2026-06-27 追加）

商業用の在庫管理として、入庫・廃棄破損・振替・棚卸しは、作成後に一覧・詳細・在庫変動履歴から追跡できる必要がある。完成形の DB 方針は [function-design/65-inventory-record-traceability.md](function-design/65-inventory-record-traceability.md) §65.6 を正とする。

- 取消は物理削除せず、ヘッダに取消の日時と理由を書き、その記録の movement を `is_voided=1` にして求め直す（逆向きの movement・状態の列・訂正の列は持たない。訂正は取り消してから入れ直す。[D-163](decision-log.md)、65 §65.6）。
- `operation_logs` は監査・保守ログであり、業務記録や在庫変動履歴の正本にはしない。

### CHECK制約方針（指摘#17対応）
以下の列挙値カラムにCHECK制約を設定する。有限集合の IPC 露出値は D-061 / D-064 により Rust の generated enum を SSOT とする literal union 契約であり、本 CHECK 制約は**同一の値集合を防御として二重化したまま維持する**（DB 層は TEXT のまま schema 不変。DB CHECK と wire enum の対応関係の正本は decision-log D-061 / D-064）:
- products.tax_rate: CHECK(tax_rate IN ('10','8','0'))
- products.stock_unit: CHECK(stock_unit IN ('pcs','sheet','hon','bag','box','kumi','set','ball','cho','m'))（D-113・D-128。[master-tables](db-design/master-tables.md) の「単位と原価の精度の契約」）
- inventory_movements.movement_type: CHECK(movement_type IN ('receiving','disposal','stocktake','transfer'))
- inventory_movements.reference_type: CHECK(reference_type IN ('receiving_record','disposal_record','stocktake','transfer_record') OR reference_type IS NULL)
- transfer_items.direction: CHECK(direction IN ('out','in'))（D-143）
- disposal_items.disposal_type: CHECK(disposal_type IN ('disposal','damage','other'))
- stocktakes.status: CHECK(status IN ('in_progress','completed'))

### インデックス方針（指摘#16対応）
jan_code以外に、以下のインデックスを初期設定する:
- inventory_movements(product_code, created_at) — 在庫変動履歴の商品別時系列表示用
- inventory_movements(reference_type, reference_id) — 元操作からの逆引き用
- inventory_movements(product_code, business_date) — `idx_inventory_movements_ledger`。記録から写しを求め直す読取り（D-118）
- stock_counts(product_code, id) — `idx_stock_counts_product_id`。商品ごとのいちばん新しい計数を選ぶ（D-118）
- transfer_records(idempotency_key) — UNIQUE。振替の再送の識別（D-143）
- transfer_items(transfer_record_id, product_code) — UNIQUE。記録ごとの明細と、同じ商品を 1 つの記録に 2 回入れない防御（D-143）
- stocktake_items(count_id) — `idx_stocktake_items_count`。計数から、それで評価した棚卸しを引く（D-203）
- products(department_id) — 部門別商品一覧用
- products(is_discontinued) — 廃番フィルタリング用

### stock_quantity整合性チェック（指摘#12対応）
- **前提**: 全商品の在庫はシステム導入時の初期投入（REQ-104一括インポートまたはREQ-101個別登録）から履歴が始まる。初期投入時にinventory_movementsにmovement_type='receiving'で初期在庫レコードを作成し、全商品の履歴起点を保証する
- **チェックタイミング**: 棚卸し確定時、設定画面からの手動実行
- **チェック方法**: 各商品について、記録（inventory_movements と stock_counts）から求め直した値と、products の写しの 4 項目（`stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`）を突合する（[36](function-design/36-biz-integrity-check.md)。計数の無い商品では求め直しの値は `is_voided=0` の movement の和と同じ）
- **差異発見時**: operation_logsに記録。画面に「在庫数に不整合があります」と警告表示。差異のある商品一覧を表示
- **復旧方針**: 整合性の画面からの補正は、利用者に差異を提示し、保存している値を記録から求め直した値に合わせて補正する旨を確認する。確定した場合のみ、写しを求め直しの結果（`recompute_stock`）へ直接更新する。inventory_movements への行追加はしない（挿入すると記録自体が変わり再チェックが収束しないため）。補正は同一TX内の integrity_fix 操作ログへ before/after 付きで必須記録する（BIZ-07-D2/D3、D-051、D-118）。

### ファイルパス保存方針（指摘#19対応）
- バックアップパス（app_settings.backup_path）: 利用者が指定する絶対パス。未設定ならアプリのデータフォルダの `backups`（71 §71.9 `resolve_backup_dir`）

### operation_type命名規約（指摘#14対応）
操作種別は `エンティティ_動詞` の形式で統一する:
- product_create, product_update, product_discontinue
- receiving_create
- disposal_create
- transfer_create（D-143）
- stocktake_start, stocktake_complete, stocktake_reopen, stocktake_cancel
- backup_create, backup_restore
- setting_update
- log_cleanup

### D-1: 一括インポートのエンコーディング対応（2026-03-29 確定）
- **文字コード判定**: BOM（0xEF 0xBB 0xBF）があればUTF-8、なければCP932としてデコード
- **BOMなしUTF-8は非対応**: 日本語Excelから「CSV（コンマ区切り）」で保存するとCP932、「CSV UTF-8」で保存するとBOM付きUTF-8になるため、BOMなしUTF-8が出るケースはない。仕様として非対応を明記
- **フォーマット検証**: デコード後に必須ヘッダ列の検証（列名・列数の一致チェック）と区切り文字の確認をセットで行う
- **プレビュー必須**: 取込み前に先頭数行を必ずプレビュー画面で表示。CP932デコードが成功しても文字化けしている場合は利用者が目視で気づける
- **デコード失敗時**: 「ファイルの文字コードが判別できません。Excelで保存し直してください」とエラー表示

### D-4: 在庫少閾値の初期値（2026-03-29 確定）
- **初期値**: stock_low_threshold=3（一般商品: 3個以下）、stock_low_threshold_fabric=500（生地: 500cm=5m以下）
- **適用ルール**: 長さの単位（`m`）の商品には stock_low_threshold_fabric、個数の単位（ほかの 9 種）の商品には stock_low_threshold を適用する（D-113、[共通規則](function-design/10-common-rules.md) SPEC-UNIT-D10）
- **設定画面**: 利用者が変更可能。入力バリデーションで0以下の値は拒否（最小値=1）
- **商品個別閾値**: 初期バージョンでは全商品一律。将来拡張でproductsにcustom_low_thresholdカラムを追加する余地を残す

### D-5: 操作ログ保持期間（2026-03-29 確定、2026-10-23 に decision-log D-136 で改定）
- **保持期間**: 3000 日（帳簿書類の 7 年〈申告の期限の翌日から〉に足りる長さ。app_settings の log_retention_days。2026-03-29 の確定は 365 日）。保持日数を確定できないとき（数でない・0）は消さない（[72](function-design/72-mnt-log-manager.md) MNT-02-D1）
- **自動削除タイミング**: アプリ起動時に1日1回だけ実行。前回チェック日をapp_settings（log_last_cleanup_date）に記録し、同日中は再実行しない
- **削除の記録**: 削除件数をoperation_logs（operation_type='log_cleanup'）に1件記録。例: 「42件の操作ログを削除しました（2025-03-29以前）」
- **アーカイブ**: 不要。保持日数を過ぎたログは DB から消える。保持期間を過ぎた後の復元は保証しない（残る backup〈保持は別の設定、既定 3 日〉に残るかは、その backup の作成の時点による）

### 技術的認知負荷の軽減方針
- 俺（Claude）は設計判断の根拠と困りそうなケースを毎回セットで出す
- マスターは業務シナリオでぶつけて「実態と合ってるか」を判断する
- 技術的妥当性の検証責任は俺が持つ
- 実装フェーズではテストコードが機械的に検証する
