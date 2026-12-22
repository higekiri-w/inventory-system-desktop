# 在庫管理システム 関数設計書

> [D-194](adr/2026-12-18-square-register.md)。新しい商品送信、会計の取得、返品、計数との前後は連携処理の設計を参照する。以下の旧機種用の契約は入口の切替まで使う。

## 計数の置き場と在庫の求め直しの契約（D-118。(a)・b1・b2 は実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1〜D12）の詳細を、各文書の同名の節へ展開した。(a) で入ったのは、写しを記録から求め直す関数と並びの鍵付きの movement（21・31〈`biz/stock_ledger.rs`〉）、整合性の突合と補正（36・75）、計数の表と写しの列の migration v9（22 §19、`db/schema_v9.rs`）。b1（[Plan Packet](archive/plans/2026-10-22-stocktake-count-runtime-b1.md)）で、計数の保存と完了（35・42・73）、Z004 の識別・確定・取消（24・32・41・55）、共有 JAN と在庫連動を始める検査（30・51・60）、整合性の共有 JAN の一覧（36・75）、migration v11（22 §20）が入った。b2（[Plan Packet](plans/2026-10-23-stocktake-count-runtime-b2.md)）で、商品の結果の写しの 3 列（20・40）、商品の画面の範囲の表示と要再確認の案内（50・51・58・66）、在庫変動の履歴の計数の行（44・65・66）が入った。旧 ADR（時点証拠、superseded）の節は置き換えた。

D-188（商品登録・CSV・復元は実装済み。PLU・紙と売上・返品・棚卸しは runtime待ち）では群の連動を商品別とし、共有元JANは売上32・棚卸し73で品を選ぶ。商品登録30、PLU・全枠照合33、表とラベル67、復元71を参照。

| 境界 | 詳細の source |
|---|---|
| 保存・写し・parser | [20](function-design/20-io-product-repo.md)、[21](function-design/21-io-inventory-repo.md)、[23](function-design/23-io-z004-parser.md)、[24](function-design/24-io-csv-import-repo.md) |
| 商品の設定・入出庫・求め直し・取込み・計数と完了・整合性 | [30](function-design/30-biz-product-service.md)、[31](function-design/31-biz-inventory-service.md)、[32](function-design/32-biz-csv-import-service.md)、[35](function-design/35-biz-stocktake-service.md)、[36](function-design/36-biz-integrity-check.md) |
| 回復型・POS・計数の wire・DB の交換 | [40](function-design/40-cmd-product.md)、[41](function-design/41-cmd-pos.md)、[42](function-design/42-cmd-sales-stocktake.md)、[43](function-design/43-cmd-settings-log.md) |
| 画面 | [51](function-design/51-ui-product-form.md)、[55](function-design/55-ui-csv-import.md)、[58](function-design/58-ui-stock-inquiry.md)、[60](function-design/60-ui-product-import.md)、[65](function-design/65-inventory-record-traceability.md)、[66](function-design/66-ui-stock-movements.md)、[73](function-design/73-ui-stocktake.md) |

永続化は [DB 設計](DB_DESIGN.md) へ集約する。

> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、DB_DESIGN.md（テーブル定義書）

### 現時点の対象モジュール

[層別の目次](#目次) からタスク ID で探す。要件から試験を探す場合は [対応表](#トレーサビリティ) を使う。各文書には未実装の設計もあるため、実装済みの範囲は対象の版で確認する。

UI-06b は独立画面ではなく UI-06a への deep-link のため、専用の関数設計書は作らない（D-047、詳細は [function-design/58-ui-stock-inquiry.md](function-design/58-ui-stock-inquiry.md) と [function-design/52-ui-shared-layout.md](function-design/52-ui-shared-layout.md) UI-12-D1）。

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

[商品登録](function-design/51-ui-product-form.md)・[入庫](function-design/61-ui-receiving.md) → [商品のコマンド](function-design/40-cmd-product.md)・[入庫のコマンド](function-design/44-cmd-inventory.md) → [採番・登録](function-design/30-biz-product-service.md)・[入庫確定](function-design/31-biz-inventory-service.md) → [下書き](db-design/transaction-tables.md)。

## 目次

### 共通ルール
- [不変条件・共通型定義](function-design/10-common-rules.md) — INV-1〜8、DbError、PaginatedResult、TX方針

### IO層（データアクセス・ファイルI/O）
- [IO-01: 商品・部門・取引先リポジトリ](function-design/20-io-product-repo.md) — product_repo, system_repo, stocktake_repo + 売上集計クエリ(BIZ-05用) + 棚卸しリポジトリ拡張(BIZ-06用)
- [IO-01 追加: 在庫変動リポジトリ](function-design/21-io-inventory-repo.md) — 入庫/返品/手動販売/廃棄repos, sales_repo + movements集計(BIZ-07用)
- [IO-01 追加: POS取込みリポジトリ](function-design/24-io-csv-import-repo.md) — csv_imports, csv_import_errors, daily_report_imports, daily_report_*_lines（BIZ-03/BIZ-08 用）
- [IO-02: Z004パーサー](function-design/23-io-z004-parser.md) — parse_z004, normalize_jan（純関数、DB非依存）
- [IO-03: 商品マスタCSVインポーター](function-design/26-io-product-csv-importer.md) — parse_product_csv（純関数、DB非依存）
- [IO-04: PLUフォーマッター](function-design/25-io-plu-formatter.md) — generate_plu_tsv（純関数、DB非依存。E-4確定仕様）
- [IO-05: レポートCSVエクスポーター](function-design/27-io-report-csv-exporter.md) — export_csv（UTF-8 BOM付き、純関数）
- [IO-06: 画像ファイル管理](function-design/28-io-image-manager.md) — save_receipt_image（レシート画像保存、相対パス管理）
- [IO-07: POS日報bundleパーサー](function-design/29-io-daily-report-parser.md) — parse_daily_report_bundle（Z001/Z002/Z005、CP932/NEL、純関数）。同じ文書の §29.7 に IO-09: レジの SD の列挙と読取り（find_register_sd_roots / resolve_register_sd_root / list_register_sd_entries / read_register_sd_file、D-111）、§29.8 に IO-10: SD から読んだ原本の写しの保存（save_pos_source_copy）、§29.9 に IO-11: レジの SD の `XZ` の Z を `XZ_BKUP` へ移す（move_register_sd_group_to_backup、D-149）
- [IO-08: EJパーサー](function-design/29-io-ej-parser.md) — parse_ej（EJ 1 file を取引単位の記録へ構造復元、24バイト固定幅・CP932・CRLF、純関数）

### MNT層（保守）
- [MNT-01: バックアップ・リストア](function-design/71-mnt-backup.md) — create_backup（VACUUM INTO）, restore_backup, check_auto_backup, list_backups, inspect_backup（D-114、実装済み）, PC の外の控え（prepare_offsite_medium / check_offsite_backup / offsite_status / reset_offsite_state / stop_offsite_backup / check_backup_dir_choice。D-114・D-130、実装済み）
- [MNT-02: 操作ログ管理](function-design/72-mnt-log-manager.md) — cleanup_old_logs（起動時自動削除）
- [MNT-03: スキーママイグレーション](function-design/22-mnt-migration.md) — 適用順と対応上限は `src-tauri/src/db/migration.rs` の `migrations()` と `app_max_version()`、各版の変更理由と回復手順はリンク先を参照。
- [MNT-04: アプリケーション診断ログ](function-design/70-mnt-diagnostic-log.md) — init_diagnostics, cleanup_old_log_files, 既存コードへのtracing埋め込み方針

### BIZ層（ビジネスロジック）
- [BIZ-01: 商品管理ロジック](function-design/30-biz-product-service.md) — create/update/toggle/search/generate_code + preview_import/commit_import
- [BIZ-02: 在庫変動ロジック](function-design/31-biz-inventory-service.md) — apply_stock_change, create_receiving/return/manual_sale/disposal/transfer
- [BIZ-03: Z004商品別CSV取込みパイプライン](function-design/32-biz-csv-import-service.md) — parse_and_validate, commit_csv_import, rollback_csv_import, preview_rollback_csv_import
- [BIZ-04: PLU書出しロジック](function-design/33-biz-plu-export-service.md) — prepare_plu_export, confirm_plu_export_saved, list_plu_dirty
- [BIZ-05: 売上集計ロジック](function-design/34-biz-sales-service.md) — get_daily_sales, get_monthly_sales
- [BIZ-06: 棚卸しロジック](function-design/35-biz-stocktake-service.md) — start_stocktake, save_stock_count, zero_uncounted_items, complete_stocktake
- [BIZ-07: 整合性チェックロジック](function-design/36-biz-integrity-check.md) — run_integrity_check, fix_integrity
- [BIZ-08: 日報取込みロジック](function-design/37-biz-daily-report-import-service.md) — scan_register_sd_daily_reports, parse_and_validate_daily_report, commit_daily_report_import, rollback_daily_report_import
- [BIZ-09: システム設定・操作ログ](function-design/38-biz-system-service.md) — 設定の取得と更新、操作ログの日付検証と検索（D-060）。

### CMD層（Tauriコマンド）
- [CMD-01: 商品コマンド群](function-design/40-cmd-product.md) + 一括インポート
- [CMD-07/08: POS連携コマンド群](function-design/41-cmd-pos.md) — CMD-07 は Z004 の取込みと取消、CMD-08 は PLU の準備・保存確認と未反映一覧。販売番号別の出力・群別の確定と紙のための読取りは関門21②の設計（D-188）。
- [CMD-09/10/11部分: 売上集計・棚卸し・整合性コマンド群](function-design/42-cmd-sales-stocktake.md) — CMD-09 は日次・月次売上、CMD-10 は棚卸し、CMD-11 は整合性の検査と修正。
- [CMD-02〜05: 入出庫コマンド群 / CMD-06: 在庫照会コマンド群](function-design/44-cmd-inventory.md) — 入庫/返品/手動販売/廃棄(create/list), 在庫照会(detail/low_stock/movements)
- [CMD-11残り: 設定・ログ・バックアップ・画像コマンド群](function-design/43-cmd-settings-log.md) — settings CRUD, list_logs（UI-11c-D2/D3 期間拡張）, list_log_operation_types（新規、UI-11c-D4）, backup/restore, save_receipt_image
- [CMD-12: 日報取込みコマンド群](function-design/45-cmd-daily-report-import.md) — Z001/Z002/Z005 daily report bundle SD scan/parse/commit/rollback/list

### UI層（React）
- [UI-12: 共通レイアウト](function-design/52-ui-shared-layout.md) — RootLayout, Sidebar, navigation 定数, ウィンドウタイトル動的更新機構（業務ロジックなし版テンプレ初導入）
- [UI-patterns: 共通 UI パターン部品](function-design/59-ui-shared-patterns.md) — PageHeader, SummaryCard, FormSection, EmptyState, SearchBar, DepartmentFilter（業務ロジックなし版テンプレ、`src/components/patterns/` の props 契約 + 採用箇所対応表。DOM 規約の正典は design-system/02-component-catalog.md）
- [UI request primitives: request builder共通基盤](function-design/76-ui-request-primitives.md) — prefixed idempotency key、local calendar date、strict safe integer parserのsingle ownerと4 feature wrapper互換
- [UI-00: ホーム画面](function-design/53-ui-home.md) — 在庫状況の集計と部分的な読取り失敗時の表示。
- [UI-shortcuts: ショートカット一覧ダイアログ](function-design/54-ui-shortcuts.md) — キーボード操作と IME・文字入力中の除外。
- [UI-07: 売上データ取込み画面](function-design/55-ui-csv-import.md) — CsvImportPage, DailyReportImportPage, CsvImportFlowPanel（業務ロジックあり版テンプレ、日報の主動線 + Z004 の商品別のタブ）
- [UI-09a: 日次売上レポート画面](function-design/56-ui-daily-sales.md) — 単価と部門小計、表示順、日付移動、部分的な読取り失敗、CSV 出力。
- [UI-09b: 月次売上レポート画面](function-design/57-ui-monthly-sales.md) — 前月比較（Q-5）・構成比・ランキング、月の移動、CSV 出力。日次との共通処理は `src/lib/hooks/useExportFile.ts`。
- [UI-09c: レシートの控え](function-design/80-ui-ej-receipts.md) — EjReceiptsPage, EjDateNavigator, useEjRecordDay / useEjRecordsByNo / useEjRecordDetail, receipt-format（D-121、REQ-908。日付と番号で探す、控えの文を記録のまま等幅で、欠けの Alert と共有の `useImportEjFiles`、D-052-C26・C27、Windows native L3）
- [UI-06a: 在庫照会画面](function-design/58-ui-stock-inquiry.md) — 検索、在庫少の絞り込み、色分け、選択行の詳細と部分的な読取り失敗。UI-01a との統合は D-138 で決定（未実装）。
- [UI-06c: 商品別在庫変動履歴](function-design/66-ui-stock-movements.md) — 業務日と種類の絞り込み、計数と変動の並び・要再確認の範囲（D-118）、元記録へのリンクと部分的な読取り失敗。
- [UI-06d: 在庫の履歴](function-design/81-ui-stock-history.md) — 全商品の在庫の動きの一覧と選んだ 1 行、行って戻る URL の条件、読み直しと取り消した記録の扱い。
- [UI-01a: 商品検索・一覧](function-design/50-ui-product-list.md) — ProductListPage, patterns/SearchBar（旧 ProductSearchBar、PR-B で統合）, ProductTable, patterns/Pagination（REQ-103、URL state、既存 `commands.searchProducts` 契約、`list_departments` CMD 設計、pagination、廃番表示、HID scanner 前提）
- [UI-01b: 商品登録・編集](function-design/51-ui-product-form.md) — ProductFormPage / ProductForm / StockUnitField / DiscontinueConfirmDialog（routes/ 系に更新済み、generated command、supplier 候補、廃番確認、保存 toast）
- [UI-01c: 商品一括インポート](function-design/60-ui-product-import.md) — ProductImportPage, product-import reducer, preview / duplicate / commit flow（REQ-104、generated `previewImport` / `commitImport` 契約、共通 FilePicker（D-054、§6.5.4）、上書き確認、Windows native L3）
- [UI-14: 一括価格改定](function-design/77-ui-bulk-price-revision.md) — PriceRevisionPage, PriceRevisionFilters, PriceRevisionTable（REQ-105/106、行単位確定、取引先の漸進補完、price_history 導出の「最近改定」）
- [UI-15: 取引先管理](function-design/78-ui-supplier-management.md) — 取引先の追加・改名・統合、問屋と年内の境の設定（REQ-106〜108）。
- [UI-02: 入庫記録](function-design/61-ui-receiving.md) — ReceivingPage, header/item form, product search add, recent receiving list（REQ-201、generated `createReceiving` / `listReceivings` 契約、HID scanner 前提の Enter 追加、冪等キー、query invalidation、Windows native L3）
- [UI-03: 返品・交換](function-design/63-ui-return-exchange.md) — ReturnExchangePage, header/item/image form, product search add, recent return list（REQ-202、generated `createReturn` / `listReturns` / `saveReceiptImage` 契約、明細ごとの「レジで読んだか」の問いと在庫の反映（D-148、D-182）、HID scanner 前提の Enter 追加、画像添付、冪等キー、query invalidation、Windows native L3）
- [UI-04: 手動販売出庫](function-design/62-ui-manual-sale.md) — ManualSalePage, header/item form, product search add, PLU確認, result links（REQ-203、generated `createManualSale` 契約、HID scanner 前提の Enter 追加、PLU登録済み確認、冪等キー、query invalidation、日次売上「手動」Badge L3）
- [UI-05: 廃棄・破損](function-design/64-ui-disposal.md) — DisposalPage, header/item form, product search add, recent disposal list（REQ-204、generated `createDisposal` / `listDisposals` 契約、明細単位の種別/理由、HID scanner 前提の Enter 追加、冪等キー、query invalidation、Windows native L3）
- [UI-16: 詰め替え・切り分け（振替）](function-design/79-ui-stock-transfer.md) — StockTransferPage, 減らす商品・増やす商品の 2 つの表, product search add, recent transfer list, TransferRecordDetailPage（D-143、REQ-210。generated `createTransfer` / `getTransferRecord` 契約、原価を持たない、冪等キー、D-052-C24、Windows native L3）
- [UI-08: PLU書出し](function-design/67-ui-plu-export.md) — SD 読取りでの占有照合、枠の予約、差分・全件出力と保存確認。CV17 への取込みは利用者が行う（REQ-402・REQ-907、D-072・D-117）。
- [UI-11b: バックアップ・復元](function-design/68-ui-backup-restore.md) — BackupRestorePage, backup settings, manual backup, backup list, restore safety flow（QR-05 / REQ-901、復元前強制バックアップ + break-glass 例外 + cache clear + Windows native L3）
- [UI-11a: 閾値設定（在庫少の基準）](function-design/69-ui-threshold-settings.md) — ThresholdSettingsPage, useThresholdSettings, useSaveThresholds, extract-thresholds（QR系 / D-4、既存 getSettings / updateSetting 契約、所有 2 key 限定、整数 1〜99999 検証、dirty key のみ順次保存 + 部分失敗表示、Windows native L3）
- [UI-10: 棚卸し](function-design/73-ui-stocktake.md) — StocktakePage, useStocktakeStatus, useStocktakeItems, useSaveStockCount, useCompleteStocktake, useFindStocktakeItem, useLastCompletedStocktake（REQ-205、検索/スキャン主動線、数の保存と「入れ直す」・要再確認の一覧・完了の拒否の一覧〈D-118 の b1〉、常時確認確定、前回 total_cost 比較、10-4a channel 不採用確定、Windows native L3）
- [UI-11c: 操作ログ画面](function-design/74-ui-operation-logs.md) — OperationLogsPage, useOperationLogs（REQ-902 / TRACE-D3、`/settings/logs` route、`listLogs` 期間拡張 + 新規 `list_log_operation_types`、canonical operation_type registry、detail_json 既知field要約+安全上限、関連記録リンク明示 contract、範囲外page回復、empty 2系統、retry、REQ-902/905 traceability 是正、Windows native L3）
- [UI-13: 在庫整合性検証画面](function-design/75-ui-integrity-check.md) — IntegrityCheckPage（REQ-904、`/settings/integrity` route、idle/running/completed、generated integrity commands、直近確認日時、個別選択 + 確認dialog、100件paging、fix summary・skipped警告・retry選択保持、非色状態表示、Windows native L3）
- [入出庫記録・在庫変動追跡 完成形](function-design/65-inventory-record-traceability.md) — REQ-206/207/208、入庫/返品・交換/手動販売/廃棄・破損/CSV取込み/棚卸しの一覧・詳細、在庫変動履歴との相互リンク、取消/訂正、操作ログとの役割分担

### トレーサビリティ
- [REQ トレーサビリティマトリクス](function-design/90-traceability.md) — AUTO-GENERATED（`cd src-tauri && cargo run --bin generate_traceability` で再生成。REQ ↔ 設計書 ↔ テスト対応表、`-- --check` が CI / pre-push の drift gate）
