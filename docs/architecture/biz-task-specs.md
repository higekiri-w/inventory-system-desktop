# タスク仕様（BIZ層）

> [D-194](../adr/2026-12-18-square-register.md)。会計の識別、金額と実物の別判定、実測と販売の先後を BIZ で決める。商品・部門・支払別の集計は、会計明細から求め、未分類も含める（L7）。

## 計数の置き場と在庫の求め直しの契約（D-118）

SPEC-STK-CNT-D1〜D9（[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）。詳細な契約は下記の source の同名の節を正とする。

- BIZ-01: [30](../function-design/30-biz-product-service.md)。商品のキーと番号、初期在庫の movement と求め直し。
- BIZ-02 / BIZ-07: [31](../function-design/31-biz-inventory-service.md) / [36](../function-design/36-biz-integrity-check.md)。業務日付きの movement、求め直しの関数（写しを書く唯一の経路）、要再確認の判定。整合性は写しと求め直しの比較で、補正は求め直しを写しへ書く（操作ログの必須は変えない）。
- BIZ-06: [35](../function-design/35-biz-stocktake-service.md)。計数の即保存（今の数だけ）、要再確認の一覧、始める・やめる・戻す、完了の条件（要再確認 0・未計数の片付け・基準日より後の初期在庫の選択・見せた一覧との一致）と評価額の非遡及。

> **親文書**: [ARCHITECTURE.md](../ARCHITECTURE.md)
> **入力ドキュメント**: `docs/spec/requirements.md`、`docs/spec/requirements-coverage.md`、DB_DESIGN.md（テーブル定義書）

---

### BIZ-01: 商品管理ロジック

**タスク要求**: 商品マスタの登録・修正・廃番管理・店内コード・売価変更履歴記録・一括価格改定・取引先追加・価格履歴参照・商品 CSV の読取りの業務ロジックを提供する

**理由**: 商品マスタはシステムの中心であり、入出庫・棚卸しの全てがproductsテーブルを参照する。商品データの整合性を保つルールをBIZ層に集約することで、CMD層やUI層から直接DB操作する事故を防ぐ

**【データ構造】**

入力データ:
- 商品登録: name, department_id, selling_price, cost_price_centi, tax_rate, stock_unit, 初期在庫数, jan_code（任意）, maker_code（任意）, supplier_id（任意）
- 商品修正: product_code（変更不可）, 変更対象フィールド群（jan_code を含む）
- 廃番切替: product_code, is_discontinued
- 商品 CSV の読取り: CSVファイルバイト列
- 価格改定: product_code, new_selling_price, new_cost_price_centi, assign_supplier_id（任意）
- 取引先追加: name, default_wholesaler_id（いつもの問屋。任意）
- 価格履歴参照: product_code, limit

出力データ:
- 登録結果・同じ要求の再送は30 §4.2。
- 検索結果: 商品一覧（ページング対応）、在庫数・売価・原価含む
- 商品 CSV の読取り結果: 店の商品と並べた行と、読めない行
- 価格改定結果: product_code, changed, supplier_assigned
- 価格履歴: old/new の売価・原価と changed_at（新しい順）

内部で扱うテーブル: products, departments, suppliers, price_history, inventory_movements, 店内コードの次の番号, 登録の再送表, operation_logs

**【処理構造】**

**商品新規登録:**
1. キーと番号の決定（30 §4.2 手順 3・§4.3）
   - キーは中の ID を新しく作る
   - JAN があれば、店内コードと重ならないことと、同じ JAN の商品を見せて確かめたことを見る。無ければ店内コードを 1 つ付ける
2. 入力バリデーション
   - name: 必須、空文字不可
   - department_id: departmentsに存在すること
   - selling_price（円）, cost_price_centi（1/100 円）: 0以上の整数
   - tax_rate: '10', '8', '0'のいずれか
   - stock_unit: 10 個の code のいずれか（共通規則 SPEC-UNIT-D1）
3. トランザクション内で実行
   - productsにINSERT
   - 初期在庫 > 0 の場合 → inventory_movementsにINSERT（movement_type='receiving', quantity=初期在庫, stock_after=初期在庫）
   - operation_logsに記録（operation_type='product_create'）

**商品修正:**
1. product_codeで既存商品を取得（存在しなければエラー）
2. 入力バリデーション（登録時と同じルール）
2a. JAN を直すときは、登録と同じ決まりで番号を確かめる（30 §4.3）。外した商品に店内コードが無ければ付ける
3. 売価または原価が変わる場合 → price_historyにINSERT（old/new両方記録）
5. productsをUPDATE（updated_at更新）
6. operation_logsに記録（operation_type='product_update', detail_jsonに変更前後）

**一括価格改定の行単位確定（SPEC-PRV-D5 / D6）:**
1. 売価・原価がともに同じ場合は価格履歴・操作ログを書かない
2. 変更時は 1 transaction で価格の部分更新、price_history old/new 4 値、`product_price_revise` 操作ログを記録する
4. assign_supplier_id は商品が NULL のときだけ設定し、既存値を上書きしない
5. create_supplier は trim・空文字拒否・同名既存行返却、list_price_history は DESC・既定 10・上限 100 とする

**廃番切替:**
1. product_codeで既存商品を取得
2. 渡された値が今と同じなら、何も書かずに終える。違えば is_discontinued に書く
4. operation_logsに記録（operation_type='product_discontinue'）

**商品 CSV で足す（30 §4.8・§4.8.1）:**
1. IO-03を呼んでファイル読込み＋エンコーディング判定＋パース
2. 見出しと各行を検査し、店の商品と並べて返す（保存しない）
3. 利用者が選んだ新しい商品と売価・原価の直しを、表の登録（30 §4.2 の BIZ-01-D12）で一度に書く

**前の JAN の別名（D-122、proposed・未実装）:** JAN を直すときに、前の番号のバーコードが付いた現物が店にあるかを聞き、あると答えた商品だけ前の JAN を残す（30 §4.9）。

**【制御構造】**
- 次の番号・再送結果と商品・初期在庫を同じ書込みTXで確定する。
- 商品 CSV は、読取りと登録が別の要求。読んだ結果は画面が持ち、選んだものだけを登録の要求で送る
- 商品修正中に他の操作が同じ商品を触るケース → 1人運用なので楽観ロック不要。将来拡張でupdated_at一致チェックを追加可能

---

### BIZ-02: 在庫変動ロジック

**タスク要求**: 入庫・廃棄・振替による在庫変動を統一的に処理する。inventory_movementsの記録と、その商品の写し（products.stock_quantity ほか）の記録からの求め直し（`recompute_stock`）を常に同じ TX で実行し、入庫保存後は原価差分を保存 transaction と独立に返す（REQ-209 / SPEC-PRV-D8）

**理由**: 在庫変動は入庫・廃棄・振替から発生するが、「在庫を増減してその履歴を記録する」という共通処理がある。これをBIZ-02に集約することで、在庫整合性のルールが1箇所にまとまる

**【データ構造】**

入力データ（共通）:
- product_code, quantity（プラス=増加/マイナス=減少）, movement_type, reference_type, reference_id

入庫固有の入力:
- receiving_record: supplier_id, receiving_date, wholesaler_id, note
- receiving_items[]: product_code, quantity, cost_price_centi
- 2 つの答え（D-204）: year_answer（年内に払うか翌年に払うか）, count_answers[]（もう数えてあるか。商品ごと）

廃棄固有の入力:
- disposal_record: disposal_date
- disposal_items[]: product_code, quantity, cost_price_centi

出力データ:
- 処理結果: 成功/失敗、変動後の在庫数、在庫マイナス警告の有無

内部で扱うテーブル: products, inventory_movements, receiving_records/items, disposal_records/items, transfer_records/items, operation_logs, stock_counts・wholesalers（読取り）

**【処理構造】**

**共通在庫変動処理（全ての入出庫から呼ばれる内部関数）:**
1. product_codeでproductsを取得（無ければ NotFound）
2. inventory_movementsに業務日付きでINSERT（movement_type, quantity, reference_type, reference_id, business_date、仕入れは in_count_id も。stock_after は仮に今の写しの値）
3. その商品の写しを記録から求め直して書く（BIZ-02 の recompute_stock。在庫の上限の外は書く前に TX 全体を戻す）
4. 2 の movement の stock_after を、求め直した写しの値に更新する
5. stock_after < 0 の場合 → 在庫マイナス警告フラグをセット（処理は止めない）

**入庫記録の処理手順:**

正本は [31 §12.3](../function-design/31-biz-inventory-service.md)。要点:

- 在庫に入れる前に、年内に払うか翌年に払うか（仕入れに 1 回）と、もう数えてあるか（商品ごと）を聞く。聞く条件は `receiving_questions` が決める
- 書くトランザクションの中で聞くことを求め直し、答えと過不足なく一致しなければ、何も書かずに断る
- ヘッダ・明細（年内か翌年かの答えつき）・共通在庫変動処理（もう数えてあるかの答えを `in_count_id` に渡す）・操作ログを一緒に確定する

**廃棄・破損記録の処理手順:**
1. 入力バリデーション（quantity > 0, cost_price_centi >= 0）
2. トランザクション内で実行
   - disposal_recordsにINSERT → record_idを取得
   - 各disposal_itemについて:
     - disposal_itemsにINSERT
     - 共通在庫変動処理（quantity=-数量, movement_type='disposal', reference_type='disposal_record', reference_id=record_id）
   - operation_logsに記録（operation_type='disposal_create'）

**【制御構造】**
- 全てのヘッダ+明細+在庫更新+変動履歴はBEGIN〜COMMITで一括。途中で失敗したらROLLBACK
- 在庫マイナス警告はエラーではなく警告。処理は続行する（利用者が後で確認）

---

D-191。[表だけの確定](../function-design/30-biz-product-service.md) は BIZ-01、[下書き・入庫全体の確定](../function-design/31-biz-inventory-service.md) は BIZ-02 が担当する。新規行があれば BIZ-01 に同じトランザクションを渡す。

### BIZ-06: 棚卸しロジック

**タスク要求**: 棚卸しの開始・やめる・戻す・カウント入力・確定を管理し、仕入原価総額を算出する

**理由**: 年末棚卸し（10 月からの準備と、大晦日に終える正式カウントに分かれる）で、全商品の実在庫をカウントしてシステム在庫との差異を補正する。税理士報告用の仕入原価総額の算出も行う

**【データ構造】**

入力データ:
- 棚卸し開始: なし。やめる・戻す: stocktake_id
- 計数の保存: product_code, count_value, business_date（今日だけ）
- 終える前の一覧と完了: stocktake_id, base_date, 初期在庫と変わった商品の選び。完了は、見せた一覧も運ぶ
- 年内か翌年かの答えを替える: receiving_item_id, 答え（D-204）

出力データ:
- 終える前の一覧: 終えたときの合計、翌年の仕入れの候補と今の答え、戻した棚卸しで変わった商品
- 完了: total_cost（仕入原価総額）、total_items、integrity_result。検査に当たれば明細ごとの拒否の理由（`recheck`・`uncounted`・`initial_stock_after_base_date`）

内部で扱うテーブル: stocktakes, stocktake_items, stock_counts, products, inventory_movements（読取り）, receiving_records（読取り）, receiving_items（年内か翌年かの答えだけを書く）, wholesalers（読取り）, operation_logs

**【処理構造】**

手順の正本は [35](../function-design/35-biz-stocktake-service.md) の冒頭の D-118・D-203 の節と §20.3〜§20.5。要点:

- 開始は header だけを作る（進行中は1件まで）。始めた後の計数がある商品が「数えた」。やめても数は残る
- 戻すと、終えた棚卸しを差し替える新しい棚卸しが始まる。前の額と明細は変わらない
- 計数は `stock_counts` に足し（消さず、取り消した日時のほかは書き換えない）、在庫の写しを記録から求め直す（`recompute_stock`）
- 完了は未計数・要再確認・基準日より後の初期在庫の選択漏れを検査し、通れば商品ごとの明細（使った計数・差異・評価の原価と数量）を書いて total_cost を求める（[35 §20.5a](../function-design/35-biz-stocktake-service.md#205a-評価額の計算価格の基準数量と店の丸め)）。在庫を動かす movement は作らない
- 年内か翌年かの答えは仕入れの明細が持ち、終える前の一覧で明細ごとに替える。答えの無い候補があれば合計を出さず、終えられない（[35 §20.4a](../function-design/35-biz-stocktake-service.md)）
- 棚卸し中も入出庫は止めない（計数に入るかは、保存の順と、廃棄・振替は日付、仕入れはもう数えてあるかの答えで決まる。ADR SPEC-STK-CNT-D3）

---

### BIZ-07: 整合性チェックロジック

**タスク要求**: products の写しの 4 項目と、記録から求め直した値（BIZ-02 の derive_stock）を突合し、不整合を検出する

**理由**: 写しは記録から求め直した派生値であり、バグや DB の外からの編集で記録とずれる可能性がある。定期的なチェックで不整合を早期発見する

**【前提条件】**
- inventory_movementsは全商品の完全な在庫変動履歴を持つ。初期在庫投入もmovement_type='receiving'としてinventory_movementsに記録される（DB_DESIGN.md「stock_quantity整合性チェック」の前提条件に明記済み）
- この前提が成立するため、記録から求め直した値（計数の無い商品では SUM(inventory_movements.quantity WHERE is_voided=0) と同じ）が理論上の正しい在庫数となる
- 初期投入漏れの商品でも、inventory_movementsに記録がある限りチェックは有効

**【データ構造】**

入力データ: なし（全商品を対象）

出力データ:
- チェック結果: [{product_code, name, stock_unit, copy（写しの 4 項目）, derived（求め直した 4 項目）, differing_fields}], 不整合件数

内部で扱うテーブル: products, inventory_movements, stock_counts, operation_logs

**【処理構造】**

1. 全商品について、写しの 4 項目と derive_stock の値を比べ、違う項目（数・要再確認・範囲）を求める
2. 違う項目のある商品を不整合リストに追加（数が同じで印・範囲だけが違う商品も含む）
3. 不整合が0件 → 「問題ありません」で完了
4. 不整合がある場合 → 不整合リストを利用者に表示
5. 利用者が「補正する」を選択した場合:
   - 各不整合商品について写しを求め直しの結果（recompute_stock）へ直接更新する（inventory_movements に行は追加しない — BIZ-07-D2 / D-051、詳細は function-design/36-biz-integrity-check.md §21.4）
   - 補正内容は同一TX内の operation_logs（operation_type='integrity_fix'、before/after 付き）へ必須記録し、記録失敗時は補正ごとロールバックする（BIZ-07-D3、D-6の明示例外）
6. チェック実行の operation_logs 記録（operation_type='integrity_check', detail_jsonに不整合件数）はTX外 best-effort のまま（D-6準拠）。補正の記録はステップ5のTX内 'integrity_fix' ログが担う（2ログ分離）

**【制御構造】**
- チェックタイミング: 棚卸し確定時（自動）、設定画面から手動実行
- 画面からの補正は必ず利用者確認を挟む
- チェック中の他の操作は制限しない（読み取り専用クエリのため）

### BIZ-09: システム設定・操作ログロジック

**タスク要求**: 設定 CRUD と操作ログ検索の BIZ 境界を提供する（順12 = D-060。関数契約の正本は 38-biz-system-service.md）

**理由**: 旧 CMD-11 は `settings_cmd` から `system_repo`（IO-01）を直接呼び、操作ログの日付 validation まで CMD が所有していた（監査 P2-1）。層境界の標準経路（CMD → BIZ → IO）へ復帰し、業務 validation の単一所有層（ARCH-VAL-D1）を回復する

**【前提条件】**
- 対応 command は get_settings / update_setting / list_logs / list_log_operation_types の 4 系（CMD-11）
- wire 契約（kind / message / field、レスポンス型）は移行前と不変。CMD は `From<BizError>` の一元変換に復帰する

**【データ構造】**

入力データ: 設定 key/value、LogQuery（page, per_page, operation_type?, start_date?, end_date?）

出力データ: AppSetting 一覧、PaginatedResult<OperationLog>、operation_type distinct 一覧

内部で扱うテーブル: settings, operation_logs（いずれも system_repo = IO-01 経由）

**【処理構造】**
1. 設定一覧取得・設定 upsert・操作ログ検索・operation_type 一覧を system_repo 経由で提供する
2. 操作ログ検索の日付 validation（strict YYYY-MM-DD 形式・実在暦日・start>end 早期拒否。function-design 43 §43.5 の条件・文言・field を維持）を本タスクが所有し、`BizError::ValidationFailed`（field 付き）で返す
3. per_page の上限クランプ（200）は従来どおり IO 層（D-031 共有定数）が実行する

**【制御構造】**
- トランザクション制御は不要（単発の read / upsert のみ）
- backup/restore は本タスクの対象外（CMD → MNT-01 正規経路 — D-060）
