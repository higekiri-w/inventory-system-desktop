# テーブル定義（在庫追跡・棚卸し・システム）

> [D-194](../adr/2026-12-18-square-register.md)。L5・L6 で、実測に含めた明細と訂正の根拠を足す。完了時の評価を後から書き換えない。

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1・D2・D3・D9）の保存の形。

### 並びの鍵と計数（SPEC-STK-CNT-D1・D3）

| 保存先 | 列 | 制約と意味 |
|---|---|---|
| inventory_movements | business_date TEXT | NOT NULL、YYYY-MM-DD（CHECK: 長さ 10 で `[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]` に合う。窓の判定は日付を文字列の大小で比べるので、`2026-4-7` のような形を DB に入れない。実在する日付かを含む形と暦の検査は、書く側の [31](../function-design/31-biz-inventory-service.md) の「業務日の形と暦の検査」の 1 か所）。入出庫は header の日付（`receiving_date`・`disposal_date`・`transfer_date`）、初期在庫（`reference_type` が NULL で `movement_type` が `receiving`。ADR D9）は登録日。業務記録の取消は movement を足さず、元の movement を `is_voided=1` にする（D-163、65 §65.6.2）ので、取消は日付を持つ行を作らない |
| stock_counts | id INTEGER PK AUTOINCREMENT、product_code TEXT FK、count_value INTEGER、count_kind TEXT、business_date TEXT、seen_movement_id INTEGER、stocktake_item_id INTEGER FK NULL、counted_at TEXT | append-only（UPDATE・DELETE しない）。count_value は 0 以上の整数（在庫の数量の単位。長さは cm）。count_kind は `default`（「数を保存」「0 にする」）/ `fresh`（「入れ直す」）の CHECK。`fresh` なら seen_movement_id（保存の時点の `MAX(inventory_movements.id)`、無ければ 0。id は 1 から始まる）が NOT NULL、`default` なら NULL（table の CHECK）。fresh の business_date は保存の日（今日）。stocktake_item_id は棚卸しの画面から保存した計数だけが持つ。counted_at は保存の時刻（表示用。窓の判定に使わない）。id は保存の順で、fresh な計数が先に保存された計数を置き換える判定と表示に使う。product_code・count_value・count_kind・business_date・counted_at は NOT NULL、business_date は inventory_movements.business_date と同じ形の CHECK |

- 記録が計数に入っているかは ADR D3 の窓の判定表で決める。履歴に並べる順（[44](../function-design/44-cmd-inventory.md) §23.8）は使わない。
- index: stock_counts の `(product_code, id)`（`idx_stock_counts_product_id`）、inventory_movements の `(product_code, business_date)`（`idx_inventory_movements_ledger`）。

### 求め直しと写し（SPEC-STK-CNT-D2・D3）

- 写しは [master](master-tables.md) の `products.stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`。BIZ の求め直しの関数だけが書く（[31](../function-design/31-biz-inventory-service.md) の同名の節）。
- 求め方: 効く計数（ADR D3 の「計数どうし」）の値 + ADR D3 の判定表でその計数に「入っていない」`is_voided=0` の movement の quantity の和。計数が無ければ全ての `is_voided=0` の movement の和。決まらない記録は写しの値では適用し、範囲は適用する・しないの最小と最大。計数の衝突は、計数値が最小のものを写しの土台にする。
- `stock_after` は、その movement を保存した TX で求め直した写しの値（後入力で前に記録が入っても書き換えない）。在庫推移を鍵の順で求め直して見せる要求は持たない（[65](../function-design/65-inventory-record-traceability.md)）。
- 計数は movement を作らない（棚卸しの補正の movement〈`movement_type='stocktake'`〉は作らない）。

### 棚卸し（SPEC-STK-CNT-D6）

- `stocktakes` と `stocktake_items` は対象の一覧と評価の保存に残す。`stocktake_items.actual_count`・`counted_at` は、その明細の効く計数を表示のために写す（計数の値の正本は stock_counts）。`system_stock` は明細を作った時点の帳簿で、差異の計算に使わない参考値（表示する差異は 35 の新契約）。
- 完了の TX で `valuation_cost_price_centi`（その時点の原価）と `total_cost` を固定する（評価数量は ADR SPEC-STK-CNT-D6 の「評価額」のとおり、基準日の時点の在庫から翌年の分を引いて 0 で止めた数）。固定する列: `stocktake_items.valuation_quantity INTEGER NULL`（完了の TX で評価数量を保存。完了の前は NULL）と、stocktakes の完了の時点のカーソル `cutoff_count_id`・`cutoff_movement_id`（INTEGER NULL。完了の時点の `stock_counts` の最大 id・`inventory_movements` の最大 id〈無ければ 0〉。完了の前は NULL）。完了の後の比較は、完了の時点にあった記録（カーソル以下）に、完了の後に入れた完了の前の入出庫・初期在庫の記録を足して求める（計数はカーソル以下だけ。ADR D6）。基準日（D-167）: `stocktakes.base_date TEXT NULL`（完了の TX で書く基準日 `YYYY-MM-DD`。D-167 の前の完了と進行中は NULL。NULL の完了済みの行の完了の後の比較は完了の時点の在庫のまま）と `stocktake_items.initial_stock_included INTEGER NULL`（`CHECK (initial_stock_included IN (0, 1))`。登録日が基準日より後の初期在庫の店の選択で、1 = 評価に入れる、0 = 外す、NULL = 当たらない明細と完了の前。完了の後の比較もこの選択を当てる。ADR D6 の条件 4、TD-934）。完了の後の比較で評価に入る記録は基準日の時点の在庫の定義で決める（ADR D6）。どれも完了の後に書き換えない。完了の後に入った記録による差は読取りで求め、保存しない（[35](../function-design/35-biz-stocktake-service.md) の新契約、owner の決定 TD-296）。
- 翌年の分（D-178）: `stocktake_items.next_year_quantity INTEGER NULL`（完了の TX で書く、選択の後の翌年の分 N(p)。0 で止める前の数で、候補の無い品は 0。NULL = 翌年の分を持つ版より前の完了と完了の前）と、店が確認の窓で「年内の仕入れ」と選んだ入庫の明細を棚卸しに結ぶ表 `stocktake_in_year_receivings`（完了の TX で書く。完了の後の比較は、この表の明細を翌年の候補から除く）。どちらも完了の後に書き換えない。
- 自動の 0 の入力（auto_filled・force_fill）を持たない。完了の時点で廃番かつ在庫 0 の商品の明細は、未計数でも完了を止めない（計数の記録を作らない）。

> **親文書**: [DB_DESIGN.md](../DB_DESIGN.md)

---

## 14. inventory_movements（在庫変動履歴）

### 役割
全ての在庫増減を時系列で記録する。在庫変動履歴画面（REQ-303）のデータソース。「在庫がおかしいとき、なぜそうなったかを追跡する」ためのテーブル。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 変動ID |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| movement_type | TEXT | NOT NULL, CHECK(movement_type IN ('receiving','disposal','stocktake','transfer')) | 変動種別 |
| quantity | INTEGER | NOT NULL | 変動数量。在庫視点で常にプラス=増加、マイナス=減少 |
| stock_after | INTEGER | NOT NULL | 変動後の在庫数 |
| reference_type | TEXT | NULLABLE, CHECK(reference_type IN ('receiving_record','disposal_record','stocktake','transfer_record') OR reference_type IS NULL) | 参照先の記録の種類 |
| reference_id | INTEGER | NULLABLE | 参照先レコードID |
| note | TEXT | NULLABLE | 備考 |
| is_voided | BOOLEAN | NOT NULL, DEFAULT 0 | 論理無効化フラグ。記録の取消で1 |
| created_at | TEXT | NOT NULL | 作成日時（YYYY-MM-DDTHH:MM:SS） |

### movement_typeの値

| 値 | 意味 | quantityの符号 | 発生元 |
|---|------|---------|--------|
| receiving | 仕入入庫 | プラス | REQ-201 |
| disposal | 廃棄・破損 | マイナス | REQ-204 |
| stocktake | 棚卸し補正 | プラス or マイナス | REQ-205 |
| transfer | 振替（詰め替え・切り分け）。減らす商品の行と増やす商品の行を 1 つの振替の記録から作る（D-143。[transaction](transaction-tables.md) の `transfer_records`） | 減らす商品はマイナス、増やす商品はプラス | UI-16（REQ-210） |

`stocktake` の行は作らない（上の「計数の置き場と在庫の求め直しの契約」）が、値は在庫変動の履歴の種別の絞り込みと計数の行の元記録の種類に使うので CHECK と enum に残す（D-061・D-064 の同じ値の集合、D-143）。

### 設計意図
- **全ての在庫変動を1テーブルに集約した理由**: 在庫変動履歴画面で「この商品に何が起きたか」を時系列で表示するため。入庫・廃棄・振替の全てがここに入る（計数は `stock_counts`）
- **reference_type + reference_idの理由（ポリモーフィック関連）**: 「この変動の元の操作」を追跡する。例えばreference_type="receiving_record", reference_id=42なら、入庫記録ID:42が原因。SQLiteでは外部キー制約で強制できないため、アプリケーション側で整合性を担保
- **reference_typeの許容値をCHECK制約で固定した理由（指摘#11対応）**: ポリモーフィック関連のリスク軽減。アプリが想定外の値を書き込むのを防ぐ
- **stock_afterの理由**: 変動後の在庫数を記録しておくと、在庫推移のグラフ表示が高速になる。毎回前のレコードからの累積計算が不要。その movement を保存した TX で求め直した写しの値で、後入力で前に記録が入っても書き換えない（上の「計数の置き場と在庫の求め直しの契約」）
- **is_voidedの理由（指摘#3対応）**: 入出庫の業務記録の取消（D-163、[65-inventory-record-traceability.md](../function-design/65-inventory-record-traceability.md) §65.6.2）で、物理削除ではなく論理無効化にする。無効にした movement は在庫の求め直しと在庫変動の履歴に出ない。操作ログとの整合性を保つ

---

## 15. price_history（価格変更履歴）

### 役割
商品の売価・原価の変更履歴。商品修正画面の「価格履歴」セクション（REQ-102）のデータソース。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 履歴ID |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| old_selling | INTEGER | NOT NULL | 変更前売価 |
| new_selling | INTEGER | NOT NULL | 変更後売価 |
| old_cost_centi | INTEGER | NOT NULL | 変更前原価（1/100 円） |
| new_cost_centi | INTEGER | NOT NULL | 変更後原価（1/100 円） |
| changed_at | TEXT | NOT NULL | 変更日時 |

### 設計意図
- **inventory_movementsとは別テーブルにした理由**: 価格変更は在庫の増減を伴わない。在庫変動履歴テーブルに混ぜると変動種別が増えて複雑になる
- **書込み契機（SPEC-PRV-D9）**: UI-01b の手動修正、UI-14 の一括改定、UI-02 の入庫原価差分承諾の 3 種で、売価または原価が変わったときに old/new 4 値を記録する
- **契機カラムは設けない**: 現 schema の履歴値と `changed_at` だけでは 3 契機を確実に導出できず、価格履歴閲覧にも契機表示を要求しないため schema 変更は行わない

---

## 16-17. stocktakes + stocktake_items（棚卸し）

### 役割
年末棚卸しの記録。一人で数千点の商品を回る作業（10 月からの準備と、大晦日に終える正式カウント）に対応する中断・再開機能付き。

### stocktakes カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 棚卸しID |
| started_at | TEXT | NOT NULL | 開始日時 |
| completed_at | TEXT | NULLABLE | 完了日時。NULLなら作業中 |
| status | TEXT | NOT NULL, DEFAULT 'in_progress' | 状態。'in_progress' / 'completed' |
| cutoff_count_id | INTEGER | NULLABLE | 完了の時点の `MAX(stock_counts.id)` |
| cutoff_movement_id | INTEGER | NULLABLE | 完了の時点の `MAX(inventory_movements.id)`（無ければ 0） |
| base_date | TEXT | NULLABLE | 基準日（`YYYY-MM-DD`。評価額をこの日の終わりの在庫で求める。完了の TX で書く。進行中は NULL） |
| total_cost | INTEGER | NULLABLE | 仕入原価総額（円、税理士報告用）。確定時に計算。商品別の金額を1/100円で求めて合計し、円未満を四捨五入する（[35 §20.5a](../function-design/35-biz-stocktake-service.md#205a-評価額の計算価格の基準数量と店の丸め) SPEC-STK-VAL-D3 / D4） |

### stocktake_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| stocktake_id | INTEGER | FK → stocktakes.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| system_stock | INTEGER | NOT NULL | 明細を作った時点の帳簿（参考値。下の設計意図の「system_stockの時点」） |
| actual_count | INTEGER | NULLABLE | 実カウント数。NULLなら未入力（その明細の効く計数〈`stock_counts`〉を表示のために写した値） |
| valuation_cost_price_centi | INTEGER | NULLABLE | 確定時の評価原価（1/100 円、価格の基準数量あたり。[master-tables](master-tables.md) products の価格の基準数量） |
| counted_at | TEXT | NULLABLE | カウント日時（YYYY-MM-DDTHH:MM:SS）。NULLなら未入力 |
| valuation_quantity | INTEGER | NULLABLE | 完了で固定した評価数量（式は ADR SPEC-STK-CNT-D6 の「評価額」。完了の前は NULL） |
| initial_stock_included | INTEGER | NULLABLE, CHECK IN (0, 1) | 登録日が基準日より後の初期在庫の選択（1 = 評価に入れる、0 = 外す、NULL = 当たらない明細と完了の前。D-167・TD-934） |
| next_year_quantity | INTEGER | NULLABLE | 完了で固定した翌年の分（評価数量から引いた、請求が翌年になる仕入れの数量。0 で止める前の数。候補の無い品は 0、NULL = 完了の前。D-178） |

### stocktake_in_year_receivings カラム定義（D-178）

店が完了の確認の窓で「年内の仕入れ（評価に入れる）」と選んだ入庫の明細。完了の TX で書き、後から変えない。

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| stocktake_id | INTEGER | FK → stocktakes.id, NOT NULL, PK の一部 | 棚卸し |
| receiving_item_id | INTEGER | FK → receiving_items.id, NOT NULL, PK の一部 | 年内の仕入れと選んだ入庫の明細 |

### 設計意図
- **system_stockを明細に持つ理由**: 棚卸し中も入出庫の記録で在庫が動く（SP-205-09）。
- **system_stockの時点**（D-118）: 明細を作った時点（棚卸しの開始時、または棚卸し中の商品登録時）の帳簿で、差異の計算に使わない参考値。計数の値の正本は `stock_counts`、差異の表示は [35](../function-design/35-biz-stocktake-service.md) の新契約（効く計数の値と、ADR D3 の判定表でその計数に入っている記録だけから求めた帳簿の差）。計数の保存（35 §20.4）でも更新しない。
- **actual_countがNULLABLE**: 4000商品中、まだカウントしていない商品はNULL。進捗バーの「未入力」は、その明細を参照する計数（`stock_counts.stocktake_item_id`）が無い明細の数（actual_count は表示用の写し）
- **valuation_cost_price_centiの理由（指摘#4対応）**: 棚卸し確定時の原価を固定保存。商品マスタの原価が後から変わってもtotal_costがブレない。棚卸し確定時にproducts.cost_price_centiの値をコピーしてくる
- **total_costの理由**: 棚卸し確定時に、全商品の商品別の金額（valuation_cost_price_centi・数量・価格の基準数量から1/100円で求める）を合計し、円未満を四捨五入した仕入原価総額を算出（SP-205-08、税理士報告用、店の端数の規則。35 §20.5a）。1/100円の商品別の金額は保存しない（報告するのは総額だけ）

### 困りそうなケースと対応方針（2026-03-28 確定）

**ケース1: 棚卸し中に商品が新規登録された**
- 問題: stocktake_itemsに対応する行がなく、棚卸し一覧に表示されない。total_cost（仕入原価総額）が過小になり税理士報告に影響
- 対応方針: **案A（商品登録時に自動追加）を採用**。商品新規登録（REQ-101）の処理で、status='in_progress'のstocktakesがあれば、stocktake_itemsに自動INSERT（actual_count=NULL, system_stock=登録時の在庫数）。棚卸し画面に「未入力」として自動的に現れる
- 不採用案: 案B（棚卸し画面を開いたときに差分チェック）は、画面を開かないまま確定するフローがあると漏れるリスクがあるため不採用

**ケース2: 年に2回棚卸しをしたい**
- 対応方針: status='in_progress'のstocktakesが1件でもあれば、新しい棚卸しの開始をブロック。「進行中の棚卸しを完了してから新しい棚卸しを始めてください」と案内。完了後は新規作成可能
- チェック箇所: 棚卸し画面の「新規棚卸し開始」ボタン押下時にアプリ側でチェック

**ケース3: 棚卸し中に商品が廃番になった**
- 問題: 既にstocktake_itemsに行があるが、商品が廃番になった。カウント対象にすべきか
- 対応方針: 在庫が0になっている廃番商品はカウント不要。在庫が残っている廃番商品はカウント対象（実際に棚に残っている可能性がある）。actual_count=0 の自動入力をせず、完了の時点で廃番かつ在庫 0 の商品の明細を未計数でも完了を止めない対象外として扱う（[35](../function-design/35-biz-stocktake-service.md) の新契約。計数の記録を作らない）

---

## 18. operation_logs（操作ログ）

### 役割
システムの主要操作を日時付きで記録。トラブル時の追跡用。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | ログID |
| operation_type | TEXT | NOT NULL | 操作種別（例: product_create, receiving_create, backup_create等） |
| summary | TEXT | NOT NULL | 概要（1行。操作ログ画面のテーブルに表示） |
| detail_json | TEXT | NULLABLE | 詳細情報（JSON文字列。例: 変更前後の値等） |
| created_at | TEXT | NOT NULL | 操作日時 |

### 設計意図
- **detail_jsonの理由**: 操作の種類によって保持したい情報が違う。入庫なら記録のIDと明細の数、商品修正なら変更前後のフィールド名・値。カラムをいちいち追加するよりJSON文字列で柔軟に格納する
- **業務記録との役割分担（2026-06-27 追加）**: operation_logs は監査・保守ログであり、入出庫の明細・金額・取消/訂正の正本ではない。入出庫の記録を作る・取り消す操作は、関連する record_type / record_id を detail_json に持つ（[43](../function-design/43-cmd-settings-log.md) §43.5.1）が、在庫変動の根拠表示は業務記録詳細と inventory_movements が担う。

---

## 19. app_settings（アプリ設定）

### 役割
システム全体の設定値をキー・バリューで格納。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| key | TEXT | PK | 設定キー |
| value | TEXT | NOT NULL | 設定値 |
| updated_at | TEXT | NOT NULL | 更新日時 |

### 初期データ例

| key | value | 説明 |
|-----|-------|------|
| stock_low_threshold | 3 | 在庫少の閾値（個） |
| stock_low_threshold_fabric | 500 | 在庫少の閾値（cm、生地用） |
| backup_enabled | 1 | 自動バックアップON/OFF |
| backup_time | 23:00 | バックアップ時刻 |
| backup_path | C:\在庫管理\backup\ | バックアップ保存先 |
| backup_retention_days | 3 | バックアップ保持日数 |
| tax_rate_standard | 10 | 標準税率 |
| tax_rate_reduced | 8 | 軽減税率 |
| log_retention_days | 3000 | 操作ログ保持日数（帳簿書類の 7 年に足りる長さ。[72](../function-design/72-mnt-log-manager.md) MNT-02-D1、D-136） |
| log_last_cleanup_date | 2026-03-29 | 最後にログ削除チェックした日付 |
