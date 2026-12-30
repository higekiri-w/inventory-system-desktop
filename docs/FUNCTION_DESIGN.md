# 在庫管理システム 関数設計書

> [D-194](adr/2026-12-18-square-register.md)。新しい商品送信、会計の取得、返品、計数との前後は連携処理の設計を参照する。

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1〜D9）の詳細を、各文書の同名の節へ展開した。

商品のキーと店内コード（D-214）は、商品登録・商品の変更・CSV が 30、復元が 71 にある。会計の行の品の照合と、店内コードの紙は [Square の ADR](adr/2026-12-18-square-register.md) を参照。

| 境界 | 詳細の source |
|---|---|
| 保存・写し | [20](function-design/20-io-product-repo.md)、[21](function-design/21-io-inventory-repo.md) |
| 商品・入出庫・求め直し・計数と完了・整合性 | [30](function-design/30-biz-product-service.md)、[31](function-design/31-biz-inventory-service.md)、[35](function-design/35-biz-stocktake-service.md)、[36](function-design/36-biz-integrity-check.md) |
| 回復型・計数の wire・DB の交換 | [40](function-design/40-cmd-product.md)、[42](function-design/42-cmd-sales-stocktake.md)、[43](function-design/43-cmd-settings-log.md) |
| 記録と取消 | [65](function-design/65-inventory-record-traceability.md) |

永続化は [DB 設計](DB_DESIGN.md) へ集約する。

> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、DB_DESIGN.md（テーブル定義書）

### 現時点の対象モジュール

[層別の目次](#目次) からタスク ID で探す。要件から試験を探す場合は [対応表](#トレーサビリティ) を使う。各文書には未実装の設計もあるため、実装済みの範囲は対象の版で確認する。

---

## 1. 本書の位置付け

```
要求仕様（USDM）
  ↓
タスク設計（ARCHITECTURE.md）
  ↓
★ 関数設計（本書）← FUNCTION_DESIGN.md
  ↓
実装（コード）
```

タスク仕様は処理の流れとデータの受け渡しを、関数設計は各処理で守る条件と結果を定める。

### 記述方針

[設計に残す情報](DOC_STYLE_GUIDE.md#設計に残す情報) と同ガイド §2 のテンプレートに従う。サブ文書には後続段階の設計も含む。実装済みの範囲は対象版の宣言・呼出し元と照合する。

---

### 商品の表入力と入庫の下書き（D-191）

商品登録・入庫 → [商品のコマンド](function-design/40-cmd-product.md)・[入庫のコマンド](function-design/44-cmd-inventory.md) → [番号・登録](function-design/30-biz-product-service.md)・[入庫確定](function-design/31-biz-inventory-service.md) → [下書き](db-design/transaction-tables.md)。

## 目次

### 共通ルール
- [不変条件・共通型定義](function-design/10-common-rules.md) — INV-1〜8、DbError、PaginatedResult、TX方針

### IO層（データアクセス・ファイルI/O）
- [IO-01: 商品・部門・取引先リポジトリ](function-design/20-io-product-repo.md) — product_repo, system_repo, stocktake_repo + 棚卸しリポジトリ拡張(BIZ-06用)
- [IO-01 追加: 在庫変動リポジトリ](function-design/21-io-inventory-repo.md) — 入庫/廃棄/振替repos、計数、在庫の動きの履歴
- [IO-03: 商品マスタCSVインポーター](function-design/26-io-product-csv-importer.md) — parse_product_csv（純関数、DB非依存）
- [IO・BIZ-13・CMD-15: Square の会計を読む](function-design/28-io-square-sales.md) — read_new, read_older と会計の芯への訳、1 回分の読取りと保存、時計と command（D-194 の L4b。時計と画面は L10 まで動かさない）

### MNT層（保守）
- [MNT-01: バックアップ・リストア](function-design/71-mnt-backup.md) — create_backup（VACUUM INTO）, restore_backup, check_auto_backup, list_backups, inspect_backup（D-114、実装済み）, PC の外の控え（prepare_offsite_medium / check_offsite_backup / offsite_status / reset_offsite_state / stop_offsite_backup / list_medium_backups。D-114・D-130、実装済み）
- [MNT-02: 操作ログ管理](function-design/72-mnt-log-manager.md) — cleanup_old_logs（起動時自動削除）
- [MNT-03: スキーママイグレーション](function-design/22-mnt-migration.md) — 適用順と対応上限は `src-tauri/src/db/migration.rs` の `migrations()` と `app_max_version()`、各版の変更理由と回復手順はリンク先を参照。
- [MNT-04: アプリケーション診断ログ](function-design/70-mnt-diagnostic-log.md) — init_diagnostics, cleanup_old_log_files, 既存コードへのtracing埋め込み方針

### BIZ層（ビジネスロジック）
- [BIZ-01: 商品管理ロジック](function-design/30-biz-product-service.md) — create/update/toggle/search、店内コード、表の登録、商品 CSV の読取り
- [BIZ-02: 在庫変動ロジック](function-design/31-biz-inventory-service.md) — apply_stock_change, create_receiving/disposal/transfer
- [BIZ-05: レジの会計](function-design/34-biz-sales-service.md) — receive, answer_line / answer_day / withdraw_answer, sales_between, sale_effects, open_lines（D-194 の L4a）
- [BIZ-06: 棚卸しロジック](function-design/35-biz-stocktake-service.md) — start / cancel / reopen_stocktake, save_stock_count, cancel_stock_count, preview_stock_count_cancel, zero_uncounted_items, read_stocktake_board, preview_completion, complete_stocktake
- [BIZ-10: レジの商品との照合](function-design/37-biz-register-items.md) — read, next, done, link, choose, retry, differences（D-194 の L3a。製品の動きからは、まだ呼ばない）
- [BIZ-12・IO-14: 商品をレジへ送り、レジの商品を読む](function-design/39-biz-register-sync.md) — read, send, run_once（D-194 の L3b の 1 本目。まだどこからも呼ばない）、時計と command（2 本目、未実装）
- [BIZ-07: 整合性チェックロジック](function-design/36-biz-integrity-check.md) — run_integrity_check, fix_integrity
- [BIZ-09: システム設定・操作ログ](function-design/38-biz-system-service.md) — 設定の取得と更新、操作ログの日付検証と検索（D-060）。

### CMD層（Tauriコマンド）
- [CMD-01: 商品コマンド群](function-design/40-cmd-product.md) + 商品 CSV の読取り
- [CMD-10/11部分: 棚卸し・整合性コマンド群](function-design/42-cmd-sales-stocktake.md) — CMD-10 は棚卸し、CMD-11 は整合性の検査と修正。
- [CMD-02〜05: 入出庫コマンド群 / CMD-06: 在庫照会コマンド群](function-design/44-cmd-inventory.md) — 入庫/廃棄/振替(create/list), 在庫照会(detail/low_stock/movements)
- [CMD-11残り: 設定・ログ・バックアップコマンド群](function-design/43-cmd-settings-log.md) — settings CRUD, list_logs（UI-11c-D2/D3 期間拡張）, list_log_operation_types（新規、UI-11c-D4）, backup/restore
- [CMD-14・BIZ-11・IO-12・IO-13: レジとの接続（鍵・店舗・通信の部品）](function-design/45-cmd-register-link.md) — D-194 の L1。画面は 2 本目でつなぐ

### 記録と取消

- [入出庫記録・在庫変動追跡 完成形](function-design/65-inventory-record-traceability.md) — REQ-206/207/208、入庫/廃棄・破損/振替/棚卸しの一覧・詳細、在庫変動履歴との相互リンク、取消/訂正、操作ログとの役割分担

### UI層

- [画面: 商品と取引先を読む](function-design/50-ui-read.md) — 開くときの読み方、値の形、まだ使えない所、行の数、選ぶ商品（UI-READ-D1〜D7）
- [画面: バックアップから戻す](function-design/51-ui-restore.md) — 一覧、確かめ、失敗の 3 つの見せ方、戻した後の窓の読み直し、とる時刻（UI-RST-D1〜D4・D6）
- [画面: 店のデータへ書く](function-design/52-ui-write.md) — 送って返事を受ける形、失敗と断り、もう一度保存、取引先の統合と取り消し、確認の窓、書く物の列と窓の ×（UI-WRITE-D1〜D11）
- [画面: 仕入れを、店のデータに入れる](function-design/53-ui-receiving.md) — 途中の自動の保存、番号で足す商品、在庫に入れる、消す・取り消す（UI-RCV-D1〜D6）
- [画面: 在庫の履歴](function-design/56-ui-history.md) — 読む件数と期間、探す商品、遅れて来た返事、取り消せる記録、最近の動きと「在庫数を直す」（UI-HIST-D1〜D7）

ほかの画面の設計書は、その画面をつなぐ PR が組ごとに書く（[D-200](decision-log.md)）。それまでの正本は、`src/ui/check/` の下絵と検査。

### トレーサビリティ
- [REQ トレーサビリティマトリクス](function-design/90-traceability.md) — AUTO-GENERATED（`cd src-tauri && cargo run --bin generate_traceability` で再生成。REQ ↔ 設計書 ↔ テスト対応表、`-- --check` が CI / pre-push の drift gate）
