# タスク仕様（CMD層）

> [D-194](../adr/2026-12-18-square-register.md)。画面には操作結果とやり直す対象を返す。認証情報と外部の応答をそのまま返さない。

## 計数の置き場と在庫の求め直しの契約（D-118）

SPEC-STK-CNT-D5・D6（[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）。CMD-10 は [42](../function-design/42-cmd-sales-stocktake.md) の command を持つ（下の表）。CMD は PC の今日を BIZ へ渡し、業務条件を置かない。共通の回復 payload は [40](../function-design/40-cmd-product.md)。

> **親文書**: [ARCHITECTURE.md](../ARCHITECTURE.md)

CMD層は薄いラッパーのため、各コマンドの仕様は「どのBIZ関数を呼ぶか」と「入出力の型」に限定する。

---

### CMD-01: 商品コマンド群

`create_product`・`search_products`・`get_product` と商品 CSV の `preview_product_csv` は [40 §5.4](../function-design/40-cmd-product.md#54-各コマンドの関数仕様)。

| コマンド名 | 入力 | 呼び出すBIZ | 出力 |
|-----------|------|-----------|------|
| update_product | ProductUpdateRequest（product_code, 変更フィールド群） | BIZ-01 商品修正 | Result（success, warnings[]） |
| set_discontinued | product_code, discontinued | BIZ-01 廃番にするか、やめる | なし |
| revise_product_price | PriceRevisionInput（product_code, new_selling_price, new_cost_price_centi, assign_supplier_id?） | BIZ-01 行単位価格改定 | PriceRevisionResult（product_code, changed, supplier_assigned） |
| create_supplier | name, default_wholesaler_id? | BIZ-01 取引先（メーカー/ブランド）追加 | Supplier（同名は既存行を変えずに返す） |
| merge_partners | kind（supplier・wholesaler）, source_id, target_id | BIZ-01 メーカーか問屋の重複を統合する（D-209） | なし |
| undo_partner_merge | なし | BIZ-01 直前の統合を取り消す（D-209） | なし |
| set_supplier_default_wholesaler | supplier_id, wholesaler_id? | BIZ-01 メーカーのいつもの問屋を決める（D-209） | なし |
| list_wholesalers | なし | BIZ-01 問屋の一覧（D-178、REQ-108） | Wholesaler[]（id, name, year_end_cutoff?） |
| create_wholesaler | name, year_end_cutoff? | BIZ-01 問屋の作成 | Wholesaler（同名は validation） |
| update_wholesaler | wholesaler_id, name, year_end_cutoff? | BIZ-01 問屋の改名・年内の境の変更 | Wholesaler |
| list_price_history | product_code, limit | BIZ-01 価格履歴参照 | PriceHistoryEntry[]（DESC、既定10・上限100） |

D-191。[CMD-01](../function-design/40-cmd-product.md) は番号照合・表の登録・未確認結果の読取りと確認を BIZ-01 へ、[CMD-02](../function-design/44-cmd-inventory.md) は下書きの一覧・取得・保存・削除状態変更・確定を BIZ-02 へ渡す。

### CMD-02: 入庫コマンド群

| コマンド名 | 入力 | 呼び出すBIZ | 出力 |
|-----------|------|-----------|------|
| read_receiving_questions | wholesaler_id?, receiving_date, product_codes[] | BIZ-02 在庫に入れる前に聞くこと（D-204） | ReceivingQuestions（year_end_cutoff?, counted[]） |
| create_receiving | ReceivingCreateRequest（supplier_id?, receiving_date, wholesaler_id?, note?, items[], year_answer?, count_answers[]。D-178・D-204） | BIZ-02 入庫記録 | ReceivingCreateResult（record_id, created, idempotent_replay, stock_warnings[], cost_diffs[]） |
| list_receivings | ListQuery（page, per_page, date_from?, date_to?） | BIZ-02 入庫一覧 | ReceivingList（items[], total_count） |

### CMD-05: 廃棄・破損コマンド群

| コマンド名 | 入力 | 呼び出すBIZ | 出力 |
|-----------|------|-----------|------|
| create_disposal | DisposalCreateRequest（disposal_date, items[]） | BIZ-02 廃棄記録 | Result（record_id） |
| list_disposals | ListQuery | BIZ-02 廃棄・破損一覧 | DisposalList |
| get_month_stock_sheet | month（YYYY-MM） | BIZ-02 月の仕入れと廃棄の紙（[31](../function-design/31-biz-inventory-service.md) §12.6d、D-206） | MonthStockSheet（receivings[], receiving_total, disposals[], disposal_total） |

### CMD-06: 在庫照会コマンド群

| コマンド名 | 入力 | 呼び出すBIZ | 出力 |
|-----------|------|-----------|------|
| get_stock_detail | product_code | BIZ-01 在庫詳細 | StockDetail（stock_quantity, selling_price, cost_price_centi, last_receiving_date） |
| list_low_stock | LowStockQuery（include_discontinued?） | BIZ-01 在庫少一覧 | LowStockList（items[]） |
| list_movements | MovementQuery（product_code, date_from?, date_to?〈業務日〉, movement_type?, page, per_page） | BIZ-02 在庫変動履歴（movement と計数の合成） | PaginatedResult<StockHistoryItem>（items[]〈movement か計数の行〉, total_count, page, per_page。[44](../function-design/44-cmd-inventory.md)） |
| list_stock_history | StockHistoryQuery（product_codes?, date_from?, date_to?〈業務日〉, group?, page, per_page） | BIZ-02 全商品の在庫の履歴（list_movements と同じ合成） | PaginatedResult<StockHistoryRow>（items[]〈分類・商品名・単位と、movement か計数の行〉, total_count, page, per_page。[44](../function-design/44-cmd-inventory.md)） |
| cancel_inventory_record | record_type（`ReferenceType`。入庫・廃棄・振替の 3 つ）, record_id | BIZ-02 入出庫の記録の取消（[31](../function-design/31-biz-inventory-service.md) §12.6c） | RecordCancelResult（stock_warnings[], stocks[]。[44](../function-design/44-cmd-inventory.md) §23.7b、D-163） |
| preview_record_cancel | record_type, record_id | BIZ-02 取り消した後の在庫を、書かずに求める（31 §12.6c） | RecordCancelResult（44 §23.7b） |

### CMD-10: 棚卸しコマンド群

番号から商品を引く道は、棚卸しでなく商品の読取りに置く（D-203・D-214）。

| コマンド名 | 入力 | 呼び出すBIZ | 出力 |
|-----------|------|-----------|------|
| get_active_stocktake | なし | BIZ-06 進行中の棚卸し | Stocktake? |
| start_stocktake | なし | BIZ-06 開始 | Stocktake |
| reopen_stocktake | stocktake_id | BIZ-06 いちばん新しく終えた棚卸しを戻す（D-203） | Stocktake |
| cancel_stocktake | stocktake_id | BIZ-06 やめる（D-203） | なし |
| read_stocktake_board | stocktake_id | BIZ-06 進行中の一覧（全商品の数・差・前回・印） | StocktakeBoardItem[]（42） |
| save_stock_count | SaveStockCountRequest（product_code, count_value, business_date） | BIZ-06 計数の保存（今日の数だけ） | StockCountSaveResult（42） |
| cancel_stock_count | count_id | BIZ-06 保存した数の取り消し | なし |
| preview_stock_count_cancel | count_id | BIZ-06 取り消した後の在庫を、書かずに求める | CancelStock（31 §12.6c） |
| zero_uncounted_items | stocktake_id, product_codes | BIZ-06 0 にする | StockCountSaveResult[] |
| list_recheck_products | なし | BIZ-06 要再確認の一覧 | CountRecoveryTarget[] |
| set_receiving_item_year | receiving_item_id, answer | BIZ-06 仕入れの明細の年内か翌年かの答えを替える（D-204） | なし |
| preview_completion | stocktake_id, base_date, initial_stock_choices, choices | BIZ-06 終える前の一覧（D-178・D-203） | CompletionPreview（42） |
| complete_stocktake | stocktake_id, base_date, initial_stock_choices, shown | BIZ-06 確定（基準日の時点の在庫から翌年の分を引いて評価。D-167・D-178） | StocktakeResult（total_cost, total_items, integrity_result）。拒否は `stocktake_guard`（completion_blocked・confirmation_changed） |
| get_last_completed_stocktake | なし | BIZ-06 前回の棚卸し | 42 |
| get_stocktake_record | stocktake_id | BIZ-06 終えた棚卸しの記録 | StocktakeRecordDetail（42） |

### CMD-11: 設定・ログコマンド群

`restore_backup` は [43 §43.9](../function-design/43-cmd-settings-log.md#439-restore_backup)、`run_integrity_check` は [42 §22.7](../function-design/42-cmd-sales-stocktake.md#run_integrity_check)。

| コマンド名 | 入力 | 呼び出すBIZ/MNT/IO | 出力 |
|-----------|------|-----------|------|
| get_settings | なし | BIZ-09 | AppSettings（全設定値） |
| update_setting | key, value | BIZ-09 | Result（success） |
| list_logs | LogQuery（page, per_page, operation_type?, start_date?, end_date?） | BIZ-09（日付validation所有） | LogList（items[], total_count） |
| list_log_operation_types | なし | BIZ-09 | operation_type一覧（distinct） |
| create_backup | なし | MNT-01 | BackupResult（43 §43.6） |
| list_backups | なし | MNT-01 | BackupInfo[]（43 §43.8） |
| list_medium_backups | なし | MNT-01（offsite::list_medium_backups） | 差してある USB メモリの BackupInfo[]（43 §43.8） |
| get_backup_screen_state | なし | MNT-01（backup::last_operation_at・backup::restored_backup・backup::auto_backup_enabled・backup::auto_backup_time） | BackupScreenState（last_operation_at, restored_backup, auto_backup, backup_time） |
| get_effective_backup_dir | なし | MNT-01（backup::resolve_backup_dir） | 実効バックアップ保存先（文字列） |
| fix_integrity | product_codes[] | BIZ-07 補正 | Result（fixed_count） |
| get_auto_backup_failure | なし | なし（裏側の時計が memory に置いた値。[43 §43.7](../function-design/43-cmd-settings-log.md)） | AutoBackupFailure（since, message）か null |
| prepare_offsite_medium | selected_path | MNT-01（offsite::prepare_offsite_medium、D-114） | OffsiteMediumView |
| get_offsite_backup_status | なし | MNT-01（offsite::offsite_status、D-114） | OffsiteBackupStatus |
| inspect_backup | backup_path | MNT-01（backup::inspect_backup、D-114） | BackupInspection |
| reset_offsite_state | なし | MNT-01（backup::create_backup の後に offsite::reset_offsite_state、D-114） | OffsiteCheckResult |
| stop_offsite_backup | なし | MNT-01（offsite::stop_offsite_backup、D-114） | null |

CMD-11 の層経路は D-060 で正本化した（`ARCHITECTURE.md`「レイヤー間の呼び出し原則」参照）: 設定・操作ログ系は BIZ-09（`biz::system_service`）経由の標準経路、backup/restore 系は DB 接続所有権の交換を要する保守 orchestration として CMD → MNT-01 の正規経路（復旧規則の正本は function-design 71 §71.7）。CMD から IO 層への直接呼び出しは禁止で、`src-tauri/tests/architecture_test.rs` の layer 依存 test が機械検査する。検査対象は `use crate::db` / `use crate::io` の直接 import 行であり、re-export 経由の間接依存は対象外（検出強化は backlog）。
biz/mnt からの直接 `pub use` / `pub(crate) use crate::db::*` / `crate::io::*` 再公開は D-083 の allow list（`src-tauri/tests/architecture_test.rs`）で無審査の新規追加を禁止する。alias / type alias を介した再公開は対象外のまま（検出強化は backlog）。
