# REQ トレーサビリティマトリクス

> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **AUTO-GENERATED**: `generate_traceability` bin による自動生成ファイル。手動編集しない
> 再生成: `cd src-tauri && cargo run --bin generate_traceability`
> 検証: `cd src-tauri && cargo run --bin generate_traceability -- --check`（T1 drift / T2 phantom REQ / T3 required no-test / T4 FE baseline）
> Non-scope (v1): SP-NNN / QR-NN / UI 設計決定 ID（UI-NNx-Dn）の matrix 化、xlsx 自動抽出

## 1. サマリ

| 区分 | 件数 |
|---|---|
| REQ 総数 | 33 |
| covered（Rust / FE 両方にテストあり） | 6 |
| rust-only（Rust テストのみ） | 25 |
| fe-only（FE テストのみ） | 0 |
| no-test（テスト 0 本） | 0 |
| deferred（未実装のため no-test WARN 対象外） | 2 |

## 2. REQ 別マトリクス

| REQ | 名称 | 対応タスク | coverage | 設計書 | Rust テスト | FE テスト参照 | 状態 |
|---|---|---|---|---|---|---|---|
| REQ-101 | 商品を新規登録できること | UI-01b, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/instore_code/tests.rs` 4件<br>`src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/product_service/batch.rs` 8件<br>`src-tauri/src/biz/product_service/tests.rs` 29件<br>`src-tauri/src/cmd/mod.rs` 1件<br>`src-tauri/src/cmd/product_cmd.rs` 1件<br>`src-tauri/src/db/migration.rs` 1件<br>`src-tauri/src/db/product_repo.rs` 13件<br>`src-tauri/src/finite_enum_contract_tests.rs` 1件 | `src/ui/check/product-patch.test.ts` 1箇所 | covered |
| REQ-102 | 商品情報を修正できること | UI-01b（価格履歴セクション）, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/product_service/tests.rs` 25件<br>`src-tauri/src/db/product_repo.rs` 12件 | `src/ui/check/product-patch.test.ts` 4箇所 | covered |
| REQ-103 | 商品を検索・一覧表示できること | UI-01a, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/product_service/batch.rs` 1件<br>`src-tauri/src/biz/product_service/tests.rs` 5件<br>`src-tauri/src/db/product_repo.rs` 22件 | `src/ui/check/load.test.ts` 19箇所 | covered |
| REQ-104 | 商品マスタをCSVから一括インポートできること | UI-01c, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/product_service/batch.rs` 3件<br>`src-tauri/src/biz/product_service/csv_rows.rs` 12件<br>`src-tauri/src/cmd/product_cmd.rs` 2件<br>`src-tauri/src/io/product_csv_importer.rs` 13件<br>`src-tauri/src/lib.rs` 1件 | — | rust-only |
| REQ-105 | 取引先（メーカー）・部門で商品を絞り込み、売価・原価を一括で改定できること | UI-14, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/product_service/tests.rs` 10件<br>`src-tauri/src/db/product_repo.rs` 5件 | — | rust-only |
| REQ-106 | 取引先（メーカー/ブランド）を、いつもの問屋と一緒に、商品登録・価格改定・取引先管理画面から追加登録できること | UI-01b, UI-14, UI-15, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/product_service/tests.rs` 7件 | `src/ui/check/load.test.ts` 2箇所<br>`src/ui/check/partner.test.ts` 1箇所 | covered |
| REQ-107 | 取引先（メーカー/ブランド）の名称といつもの問屋を変更し、重複をまとめ、直前のまとめを取り消せること | UI-15, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 7件<br>`src-tauri/src/biz/product_service/tests.rs` 9件<br>`src-tauri/src/db/product_repo.rs` 1件 | `src/ui/check/partner.test.ts` 1箇所 | covered |
| REQ-108 | 問屋（納品書を出す仕入先）と年内の境を取引先の管理で登録・修正し、重複をまとめ、直前のまとめを取り消せること | UI-15, BIZ-01 | required | [30-biz-product-service.md](30-biz-product-service.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 2件<br>`src-tauri/src/biz/product_service/tests.rs` 1件<br>`src-tauri/src/biz/stocktake_service.rs` 1件<br>`src-tauri/src/db/migration.rs` 1件<br>`src-tauri/src/db/product_repo.rs` 1件 | `src/ui/check/load.test.ts` 2箇所<br>`src/ui/check/partner.test.ts` 1箇所 | covered |
| REQ-201 | 仕入れによる入庫を記録できること | UI-02, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/common.rs` 12件<br>`src-tauri/src/biz/inventory_service/cross_feature_tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/drafts/tests.rs` 25件<br>`src-tauri/src/biz/inventory_service/invariants.rs` 2件<br>`src-tauri/src/biz/inventory_service/list.rs` 5件<br>`src-tauri/src/biz/inventory_service/month_sheet.rs` 2件<br>`src-tauri/src/biz/inventory_service/receiving.rs` 27件<br>`src-tauri/src/biz/stock_ledger.rs` 2件<br>`src-tauri/src/biz/unit_amount.rs` 2件<br>`src-tauri/src/cmd/mod.rs` 1件<br>`src-tauri/src/cmd/product_cmd.rs` 1件<br>`src-tauri/src/cmd/receiving_cmd.rs` 3件<br>`src-tauri/src/db/inventory_repo.rs` 16件<br>`src-tauri/src/db/receiving_repo.rs` 11件 | — | rust-only |
| REQ-202 | 顧客返品・交換による入庫を記録できること | UI-03（Square の ADR の L5） | deferred | — | `src-tauri/src/biz/register_sales/tests/examples.rs` 5件<br>`src-tauri/src/biz/register_sales/tests/rules.rs` 2件 | — | rust-only |
| REQ-203 | 自動で品を特定できない販売出庫を補って記録できること | UI-04（Square の ADR の L5） | deferred | — | `src-tauri/src/biz/register_sales/tests/examples.rs` 5件<br>`src-tauri/src/biz/register_sales/tests/rules.rs` 2件 | — | rust-only |
| REQ-204 | 廃棄・破損による出庫を記録できること | UI-05, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/common.rs` 1件<br>`src-tauri/src/biz/inventory_service/cross_feature_tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/disposal.rs` 15件<br>`src-tauri/src/biz/inventory_service/invariants.rs` 1件<br>`src-tauri/src/biz/inventory_service/list.rs` 5件<br>`src-tauri/src/biz/inventory_service/month_sheet.rs` 2件<br>`src-tauri/src/cmd/disposal_cmd.rs` 2件<br>`src-tauri/src/db/disposal_repo.rs` 8件<br>`src-tauri/src/finite_enum_contract_tests.rs` 3件 | — | rust-only |
| REQ-205 | 棚卸しによる在庫数の補正ができること | UI-10, BIZ-06 | required | [35-biz-stocktake-service.md](35-biz-stocktake-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/cross_feature_tests.rs` 2件<br>`src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/list.rs` 1件<br>`src-tauri/src/biz/inventory_service/receiving.rs` 1件<br>`src-tauri/src/biz/register_sales/tests/rules.rs` 1件<br>`src-tauri/src/biz/stock_ledger.rs` 11件<br>`src-tauri/src/biz/stocktake_service.rs` 60件<br>`src-tauri/src/biz/unit_amount.rs` 7件<br>`src-tauri/src/cmd/mod.rs` 2件<br>`src-tauri/src/cmd/stocktake_cmd.rs` 7件<br>`src-tauri/src/db/inventory_repo.rs` 1件<br>`src-tauri/src/db/migration.rs` 2件<br>`src-tauri/src/db/stocktake_repo.rs` 20件 | — | rust-only |
| REQ-206 | 入出庫系の業務記録を後から一覧・詳細で追跡できること | UI-02b, UI-05b, UI-10b, UI-16b | required | [65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/list.rs` 5件<br>`src-tauri/src/biz/stocktake_service.rs` 12件<br>`src-tauri/src/cmd/stocktake_cmd.rs` 1件<br>`src-tauri/src/db/disposal_repo.rs` 16件<br>`src-tauri/src/db/receiving_repo.rs` 1件 | — | rust-only |
| REQ-207 | 在庫変動履歴から元業務記録へ相互参照できること | UI-06c, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/list.rs` 2件<br>`src-tauri/src/cmd/inventory_cmd.rs` 1件 | — | rust-only |
| REQ-208 | 入出庫系の業務記録を物理削除せず取消・訂正できること | UI-02b, UI-05b, UI-16b, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/cancel.rs` 5件<br>`src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/list.rs` 1件<br>`src-tauri/src/db/inventory_repo.rs` 1件<br>`src-tauri/src/db/migration.rs` 1件 | — | rust-only |
| REQ-209 | 仕入入庫の明細原価が商品マスタの原価と異なる場合に検知し、マスタ原価の更新を提案できること | UI-02, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/receiving.rs` 6件 | — | rust-only |
| REQ-210 | 仕入れた品を別の商品に詰め替え・切り分けた在庫の動きを記録できること | UI-16, UI-16b, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md) | `src-tauri/src/biz/inventory_service/transfer.rs` 2件 | — | rust-only |
| REQ-301 | 商品別の在庫数を照会できること | UI-00, UI-06a | required | [44-cmd-inventory.md](44-cmd-inventory.md) | `src-tauri/src/biz/inventory_service/common.rs` 1件<br>`src-tauri/src/biz/unit_amount.rs` 1件<br>`src-tauri/src/cmd/inventory_cmd.rs` 2件<br>`src-tauri/src/db/product_repo.rs` 2件 | — | rust-only |
| REQ-302 | 在庫切れ・在庫少の商品を一覧表示できること | UI-00, UI-06b | required | [44-cmd-inventory.md](44-cmd-inventory.md) | `src-tauri/src/biz/product_service/tests.rs` 1件<br>`src-tauri/src/cmd/inventory_cmd.rs` 5件 | — | rust-only |
| REQ-303 | 在庫変動履歴を、商品ごとにも全商品でも時系列で参照できること | UI-06c, BIZ-02 | required | [31-biz-inventory-service.md](31-biz-inventory-service.md)<br>[65-inventory-record-traceability.md](65-inventory-record-traceability.md) | `src-tauri/src/biz/inventory_service/list.rs` 18件<br>`src-tauri/src/cmd/inventory_cmd.rs` 5件<br>`src-tauri/src/db/inventory_repo.rs` 2件<br>`src-tauri/src/db/product_repo.rs` 2件<br>`src-tauri/src/finite_enum_contract_tests.rs` 4件 | — | rust-only |
| REQ-401 | レジの売上データを取り込めること | UI-07（Square の ADR の L4） | deferred | — | `src-tauri/src/biz/register_sales/tests/examples.rs` 13件<br>`src-tauri/src/biz/register_sales/tests/order.rs` 1件<br>`src-tauri/src/biz/register_sales/tests/reading.rs` 6件<br>`src-tauri/src/biz/register_sales/tests/rules.rs` 8件<br>`src-tauri/src/db/migration.rs` 1件<br>`src-tauri/src/io/square_sales/tests.rs` 5件 | — | rust-only |
| REQ-402 | 商品マスタの商品をレジに登録・更新できること | UI-08（Square の ADR の L3） | deferred | — | `src-tauri/src/biz/register_items/tests.rs` 17件<br>`src-tauri/src/db/migration.rs` 1件 | — | rust-only |
| REQ-403 | superseded（D-201） | — | deferred | — | — | — | deferred |
| REQ-501 | 日次の売上一覧に商品コード・商品名・数量・金額を表示する（JAN とは異なる場合がある） | UI-09a（Square の ADR の L7） | deferred | — | `src-tauri/src/biz/register_sales/tests/rules.rs` 4件 | — | rust-only |
| REQ-502 | 月次の売上集計・傾向を表示できること | UI-09b（Square の ADR の L7） | deferred | — | `src-tauri/src/biz/register_sales/tests/rules.rs` 1件 | — | rust-only |
| REQ-700 | 診断ログ | MNT-04 | required | [70-mnt-diagnostic-log.md](70-mnt-diagnostic-log.md) | `src-tauri/src/biz/inventory_service/receiving.rs` 1件<br>`src-tauri/src/cmd/mod.rs` 6件<br>`src-tauri/src/mnt/diagnostic_log.rs` 14件<br>`src-tauri/tests/error_boundary_static_test.rs` 1件 | — | rust-only |
| REQ-901 | バックアップ | MNT-01, UI-11b | required | [71-mnt-backup.md](71-mnt-backup.md) | `src-tauri/src/biz/system_service.rs` 3件<br>`src-tauri/src/cmd/settings_cmd.rs` 19件<br>`src-tauri/src/io/mod.rs` 1件<br>`src-tauri/src/io/removable_drive.rs` 1件<br>`src-tauri/src/lib.rs` 5件<br>`src-tauri/src/mnt/backup.rs` 53件<br>`src-tauri/src/mnt/offsite.rs` 56件<br>`src-tauri/src/mnt/restore.rs` 28件<br>`src-tauri/src/mnt/restore_product_tests.rs` 17件 | — | rust-only |
| REQ-902 | ログ管理（操作ログ記録/一覧/自動削除） | MNT-02 | required | [65-inventory-record-traceability.md](65-inventory-record-traceability.md)<br>[72-mnt-log-manager.md](72-mnt-log-manager.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 2件<br>`src-tauri/src/biz/system_service.rs` 3件<br>`src-tauri/src/cmd/settings_cmd.rs` 4件<br>`src-tauri/src/db/system_repo.rs` 15件<br>`src-tauri/src/mnt/log_manager.rs` 10件 | — | rust-only |
| REQ-903 | マイグレーション/DB基盤（初期化/スキーマ更新） | MNT-03, IO-01 | required | [20-io-product-repo.md](20-io-product-repo.md)<br>[21-io-inventory-repo.md](21-io-inventory-repo.md)<br>[22-mnt-migration.md](22-mnt-migration.md) | `src-tauri/src/biz/inventory_service/drafts/tests.rs` 1件<br>`src-tauri/src/biz/inventory_service/list.rs` 1件<br>`src-tauri/src/biz/stock_ledger.rs` 1件<br>`src-tauri/src/db/migration.rs` 28件<br>`src-tauri/src/db/mod.rs` 4件<br>`src-tauri/src/lib.rs` 12件<br>`src-tauri/src/mnt/backup.rs` 1件<br>`src-tauri/src/mnt/restore.rs` 1件<br>`src-tauri/src/mnt/restore_product_tests.rs` 1件 | — | rust-only |
| REQ-904 | 整合性チェック（在庫数突合/修復） | BIZ-07, UI-13 | required | [36-biz-integrity-check.md](36-biz-integrity-check.md) | `src-tauri/src/biz/integrity_service.rs` 28件<br>`src-tauri/src/biz/inventory_service/cross_feature_tests.rs` 1件<br>`src-tauri/src/cmd/integrity_cmd.rs` 1件 | — | rust-only |
| REQ-905 | 設定管理（設定CRUD/エラー変換） | CMD-11, UI-11a | required | [42-cmd-sales-stocktake.md](42-cmd-sales-stocktake.md)<br>[43-cmd-settings-log.md](43-cmd-settings-log.md) | `src-tauri/src/biz/system_service.rs` 4件<br>`src-tauri/src/cmd/mod.rs` 7件<br>`src-tauri/src/cmd/settings_cmd.rs` 9件<br>`src-tauri/src/db/system_repo.rs` 5件 | — | rust-only |
| REQ-908 | 日付と番号で過去の会計を特定し、記録どおりに見られること | UI-09c（Square の ADR の L7） | deferred | — | — | — | deferred |

## 3. FE テスト ID 参照状況（T4 baseline）

- REQ/UI ID 未参照の FE テストファイル数 baseline: 1（増減どちらも `--check` ERROR）
- baseline を意図的に下げた場合は bin 内 `FE_UNREFERENCED_BASELINE` を更新して再生成する

## 4. 付録: REQ/UI ID 未参照の FE テストファイル

- `src/ui/check/port.test.ts`
