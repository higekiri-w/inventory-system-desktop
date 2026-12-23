# 65. 入出庫記録・在庫変動追跡 完成形

## 計数の置き場と在庫の求め直しの契約（D-118。b1・b2 は実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D6）の追跡の側。旧 ADR（時点証拠）の補正区分（completion / rollback_compensation / recount）・独立再実測の記録・移行の版の表示は持たない（置き換えた）。入出庫の業務記録の取消（slice 5）は、記録の movement を無効にして求め直す形（[D-163](../decision-log.md)、§65.7.2）で、逆向きの movement を作らない。b1 で入ったのは下の 2〜4 つ目の項（棚卸しの記録の詳細と入出庫の記録の一覧の棚卸しの件数）。1 つ目の項の在庫変動の履歴の計数の行は b2（[Plan Packet](../plans/2026-10-23-stocktake-count-runtime-b2.md)）で入った。

- 計数は movement を作らない（D-118 の runtime から、棚卸しの確定の補正の movement〈`movement_type='stocktake'`〉は新しく作らない）。商品別の在庫変動の履歴には、計数を「数を確認（{数}、{日付}）」・「数を入れ直し（{数}、{日付}）」の行として movement と並びの鍵の順（新しい順）に混ぜて出す（読取りの合成。計数は `stock_counts` から読む。結果の型・並び・絞り込みは [44](44-cmd-inventory.md) の `list_movements`）。
- `stock_after` は記録を保存した時点の写しの値で、後入力で前に記録が入っても書き換えない（[tracking](../db-design/tracking-system-tables.md) の同名の契約）。鍵の順に並べ直した推移を求めて見せる機能は持たない（計数の行は `stock_after` を持たない）。
- 棚卸しの記録の詳細は、商品ごとに、効く計数の値と日付・差（[35](35-biz-stocktake-service.md) の新契約の「読取り」）、基準日（`base_date`）、初期在庫の選択（`initial_stock_included`）、完了の後に入った記録による差を返す。完了した評価額は変わらない（非遡及）ので、差は参考として分け、決まらない記録による差は要再確認の印と範囲で分ける（35 の新契約の「完了」、owner の決定 TD-296、[D-167](../decision-log.md)）。過去の数を直に書き換える経路は持たない。
- 翌年の分（[D-178](../decision-log.md)）: 明細の `next_year_quantity` は、評価数量から外した数。NULL でない完了では、参考の差の相手は、今の記録と今の境から求め直した翌年の分を BIZ が引いて 0 で止めた後の数（35「完了」）で、画面では引かない。問屋の年内の境を後から変えると、差は今の境で求め直され、評価額は変わらない。
- 入庫の詳細（§65.5）は、問屋（選んでいなければ `—`）と伝票の日付（NULL は `届いた日と同じ`）を出す（D-178）。
- 入出庫の記録の一覧（`list_inventory_records`）の棚卸しの件数は、その棚卸しの明細の数（入庫・廃棄の記録の件数と同じく明細の数。movement からは数えない）。差のある明細は記録の詳細で示す（2026-10-22、b1 の起票で「完了の時点で計数のある明細のうち差が 0 でないものの数」を置き換えた。理由: 差は今の記録から求め直す値で、一覧の SQL では求めず、完了の時点の差を保存する列も持たない）。棚卸しの記録の詳細は補正の movement の一覧を持たない（計数は movement を作らない。今の詳細の「在庫変動」の節は外す）。

> 対応仕様: REQ-201 / REQ-202 / REQ-203 / REQ-204 / REQ-205 / REQ-303 / REQ-902 / REQ-206 / REQ-207 / REQ-208
>
> 入力ドキュメント: `docs/spec/requirements.md`、`docs/spec/requirements-coverage.md`、`docs/db-design/transaction-tables.md`、`docs/db-design/tracking-system-tables.md`、`docs/function-design/21-io-inventory-repo.md`、`docs/function-design/31-biz-inventory-service.md`、`docs/function-design/44-cmd-inventory.md`、`docs/function-design/72-mnt-log-manager.md`

本書は、入庫、返品・交換、手動販売出庫、廃棄・破損、CSV取込み、棚卸し補正を「あとから追跡できる」商業用在庫管理の完成形を定義する。振替（詰め替え・切り分け）の記録も同じ形で追う（TRACE-D14、D-143）。画面は、組をつなぐ PR の設計書が決める（[D-200](../decision-log.md)）。

整合性補正（BIZ-07 fix_integrity）は movement を作らないため在庫変動履歴には現れない。補正の追跡は operation_logs（operation_type='integrity_fix'、old/new 付き、UI-11c 操作ログ画面）で行う（[D-051](../decision-log.md)、36-biz-integrity-check.md §21.4）。

## 65.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: 本書は単一関数ではなく、入出庫系の業務記録一覧・詳細、在庫変動履歴、操作ログ連携、取消/訂正をまたぐ完成形 contract を定義する。本書の query、status、movement reference、cancel/correct の方針を、個別の command / BIZ / IO へ分ける。

**シグネチャ**: 完成形の境界は `listInventoryRecords(query)`、`get*Record(id)`、`getCsvImportRecord(id)`、`getStocktakeRecord(id)`、`listMovements(query)`、`resolveMovementReference(referenceType, referenceId)`、`cancelInventoryRecord(recordType, recordId, reason)`（§65.7.2、D-163。訂正の command は持たない）を基準にする。実装 PR では既存 command 名との互換と生成 binding の具体型を確定する。

**処理ステップ**: §65.1 で役割を分け、§65.2 で設計判断を固定し、§65.4〜§65.5b で一覧・詳細・取消を、§65.6〜§65.7 で DB / CMD / BIZ の契約を、§65.9 で出力を定義する。

## 65.1 役割分担

| 層 / 記録 | 役割 | 正本か | 主な利用場面 |
|---|---|---:|---|
| 業務記録 | `receiving_records`、`return_records`、`manual_sales`、`disposal_records`、`csv_imports`、`stocktakes` と各明細（振替の `transfer_records` と明細は D-143。TRACE-D14） | はい | 記録IDごとの詳細確認、取消/訂正、CSV出力、印刷、月末確認 |
| 在庫変動履歴 | `inventory_movements` | 在庫推移の台帳 | 商品別に「いつ、何で、何個増減したか」を追う。各行から元業務記録へ戻る |
| 操作ログ | `operation_logs` | 監査・保守ログ | 誰がどの操作をしたか、エラー、バックアップ、ログ削除などを確認する。業務記録の代替にしない |

操作ログは必要だが、在庫がなぜ変わったかを説明する主画面ではない。在庫変動の説明は `inventory_movements` と各業務記録詳細が担う。操作ログは業務記録IDを参照してよいが、在庫の正本にはしない。

## 65.2 設計判断

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-206 / all | TRACE-D1 | 入出庫系の全記録は、保存の直後だけでなく、一覧と詳細で後から参照できるようにする。 | 商業用在庫管理では月末確認、棚卸し、原因調査、入力ミス確認が必要。保存の直後の表示だけでは過去の記録を追えない。 |
| REQ-207 / movement | TRACE-D2 | 在庫変動履歴の各行は `reference_type + reference_id` から元業務記録の詳細へ遷移できる。元業務記録詳細からも関連 `inventory_movements` を表示する。 | 片方向リンクだけでは「この在庫変動の根拠」と「この記録が動かした在庫」の相互確認ができない。 |
| REQ-902 / logs | TRACE-D3 | 操作ログは監査・保守ログとして残し、業務記録・在庫変動履歴とは役割を分ける。 | operation_logs は柔軟な JSON ログであり、明細・金額・取消/訂正の正本にすると業務仕様が曖昧になる。 |
| REQ-208 / cancel | TRACE-D4 | 業務記録の取消は物理削除しない。ヘッダに取消の日時と理由（必須）を書き、記録の movement を無効にして求め直す（TRACE-D6）。明細・無効にした movement・売上の行は残す。 | 在庫数だけ戻して元記録を消すと、なぜ在庫が戻ったか追えない。記録の詳細・入出庫履歴の「取消済み」と操作ログで、いつ・なぜ取り消したかを追う。2026-11-20、D-163 で「逆方向の在庫変動を追加する」を置き換えた。 |
| REQ-208 / correction | TRACE-D5 | 訂正は「元記録を取り消してから、正しい記録を入れ直す」2 つの操作にする。訂正の command・訂正の列は持たない。 | 既存明細を上書き更新すると、元の入力内容・在庫変動・帳面の根拠が失われる。取消と入れ直しを 1 つの TX にする案（2026-11-20 まで）は、1 台の PC で間に別の書込みが入っても在庫は求め直しで正しく、得るものが少ない（D-163）。 |
| REQ-303 / ledger | TRACE-D6 | 業務記録の取消は、Z004 の取消（ADR SPEC-STK-CNT-D7）と同じく、その記録の movement を `is_voided=1` にし、その商品を同じ TX で求め直す。逆向きの movement は作らない。 | D-118 の後は在庫を記録から求め直すので、逆向きの movement は元の日付で同じ日の計数を要再確認にする（ADR の旧 H5）。無効にする形は要再確認を新しく作らず、Z004 の取消と規則が 1 つになる（D-163。2026-11-20 に「追加行として残す」を置き換えた）。 |
| REQ-206 / export | TRACE-D8 | 業務記録一覧と詳細は、月末確認・会計・棚卸し確認用に CSV 出力と印刷/控えを持つ。 | 廃棄・破損のロス原価、入庫実績、手動販売、返品交換は店外説明や紙確認が必要になる。 |
| REQ-206 / image | TRACE-D9 | 画像添付は返品・交換のレシート画像に限らず、廃棄・破損の破損品写真・廃棄根拠写真にも拡張できる設計にする。 | 画像は業務記録の補助証跡。操作ログや在庫変動履歴に直接持たせない。 |
| REQ-206 / duplicate | TRACE-D10 | 同日・同商品・同数量・同理由/同金額に近い記録がある場合、保存前に注意表示する。ブロックではなく確認制にする。 | 二重登録は防ぎたいが、同じ商品が同日に複数回入庫・廃棄されることはあり得る。 |
| REQ-206 / REQ-210 / transfer | TRACE-D14 | 振替（詰め替え・切り分け。D-143）の記録は入出庫の業務記録の 1 種（record_type `transfer_record`、ヘッダ `transfer_records`・明細 `transfer_items`、業務日付は `transfer_date`）として、ほかの記録と同じ経路で追う: 一覧（件数は明細の数、商品・部門の絞り込みは減らす明細と増やす明細の両方）、詳細（減らした商品と増やした商品を分ける。関連 inventory_movements を持ち、原価・金額・種別・理由は持たない）、在庫変動の履歴の元記録（「詰め替え・切り分け #{id}」。画面の語は全て「詰め替え・切り分け」で、「振替」は設計の中の名前）、操作ログの関連記録（`transfer_create`）。取消はほかの入出庫の記録と同じ（§65.5b・§65.7.2、D-163。記録の全部の明細の movement を無効にし、減らす商品と増やす商品の全部を求め直す。訂正は取り消してから入れ直す、TRACE-D5。2026-11-20 に「向きを入れ替えた振替で戻す」〈D-143 (5)〉を置き換えた。owner の決定 TD-848）。 | 1 つの振替は 2 つ以上の商品の在庫を動かすので、どの商品からどの商品へ移ったかを後から追えないと、端切れや小袋の在庫の出所が分からない。ほかの記録と同じ一覧・詳細・相互リンクに載せ、振替だけの一覧画面を作らない（ヘッダと明細の組で 1 行を足すだけで入出庫履歴に載る。[21](21-io-inventory-repo.md) §10.5a）。 |

## 65.4 一覧検索

### 65.4.1 共通フィルタ

| フィルタ | 対象 | 備考 |
|---|---|---|
| 日付範囲 | 全業務記録 | 業務日付で検索。created_at ではない |
| 記録ID | 全業務記録 | ID exact match |
| 商品コード / 元JAN / 店内コード / 商品名 | 全業務記録 | 明細 JOIN。商品名は部分一致。CSV取込みは `sale_records`（rollback 後の `is_voided=1` 行も履歴保持のため対象）、棚卸しは明細（`stocktake_items`）を検索母集団とする（D-118 の b1。進行中の棚卸しも明細で hit する） | 売上・計数の明細は当時の不変キーで結ぶ。
| 部門 | 全業務記録 | 商品 master JOIN。CSV取込みは `sale_records`、棚卸しは明細（`stocktake_items`）から商品 master へ JOIN する（D-118 の b1） |
| 状態 | 全業務記録 | 正規化した値は `active` / `canceled` / `in_progress`、filter は `all` / `active` / `canceled` / `in_progress`。条件は各 SELECT へ重複実装せず、`UNION ALL` 後の外側 derived table へ 1 回適用して WHERE に実反映する。入庫・返品交換・手動販売・廃棄・振替は header の `canceled_at` が NULL なら `active`、値があれば `canceled`（slice 5、D-163。`corrected` は持たない）。`in_progress` は CSV取込み / 棚卸しの正規化契約にのみ属する現行実装値（現行写像で実際に返すのは棚卸しのみ）として区別する |
| 種別 | return / disposal / movement | return/exchange、disposal/damage/other、movement_type |
| 理由キーワード | manual_sale / disposal / cancel | reason / note / cancel_reason |

### 65.4.2 並び替え / ページング

- 一覧は `page` 1 始まり、`per_page` 上限 200。
- 既定 sort は業務日付 DESC、記録ID DESC。
- sort は `business_date`、`record_id`、`created_at`、`product_name`、`department_name`、`loss_cost_total` の範囲に限定する。対象外の種類では sort key として受け付けない。
- 検索対象が明細 JOIN を含む場合でも、返却単位は業務記録ヘッダ単位にする。明細単位 CSV は export command に分ける。
- 6 種（入庫 / 返品・交換 / 手動販売 / 廃棄・破損 / CSV取込み / 棚卸し）と振替を横断する。業務日付は、CSV取込みが `settlement_date`、棚卸しが `DATE(COALESCE(completed_at, started_at))`。記録日時は、CSV取込みが `imported_at`、棚卸しが `started_at`。
- `item_count` は明細の数。CSV取込みは `sale_records` の行の数で、取り消した後の `is_voided=1` の行も含む（TRACE-D6）。

## 65.5 詳細表示

詳細は読取りを主とする。取り消せるのは有効な記録（`status === "active"`）だけ（§65.5a・§65.5b。取消を持たない種類がある）。入れ直しは TRACE-D5。

| 詳細項目 | 入庫 | 返品・交換 | 手動販売 | 廃棄・破損 | CSV取込み | 棚卸し |
|---|---:|---:|---:|---:|---:|---:|
| 記録ID / 業務日付 / 作成日時 / 状態 | yes | yes | yes | yes | 日時は下記の二欄 | yes |
| 明細数 | yes | yes | yes | yes | yes | yes |
| 商品コード / 商品名 / 部門 | yes | yes | yes | yes | yes | yes |
| JAN | no | no | no | no | no | no |
| 数量 / 単位 | yes | yes | yes | yes | yes | yes |
| 原価 / ロス原価 | yes | no | no | yes | no | yes |
| 金額 | no | no | yes | no | yes | no |
| 種別 / 方向 / 理由 | no | yes | yes | yes | no | no |
| レジで読んだか / 在庫の反映（行ごと。D-182） | no | yes | no | no | no | no |
| 備考 | optional | yes | optional | optional | optional | optional |
| 画像 | optional | receipt | no | optional | no | no |
| 関連 inventory_movements | yes | この保存で在庫を動かした明細のみ（D-148） | yes | yes | yes | yes |
| 取消/訂正情報 | yes | yes | yes | yes | rollback | yes |

CSV取込みの詳細は、レジの精算日時（[23 §13.3](23-io-z004-parser.md) の Z004 の値。時刻の記録が無ければ対象 ID の精算日だけ）と、アプリの取込み日時（`imported_at`、秒まで）を分けて返す。精算票との照合は [project-memory](../project-memory.md) の D-183 を参照する。

入庫の詳細は、入庫日（品が届いた日）・伝票の日付（NULL は `届いた日と同じ`）・問屋（NULL は `—`）・取引先を出す（[D-178](../decision-log.md)。問屋と伝票の日付を保存の後に直す経路は無く、直しは取消と入れ直し。TRACE-D5）。

## 65.5a CSV取込み詳細からの取消（TRACE-D13）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

取消の command は `rollback_csv_import`（[32](32-biz-csv-import-service.md) の取消、ADR SPEC-STK-CNT-D7）で、新しい取消の種類は作らない。

- 対象: 状態が成功・部分成功（`completed`・`completed_partial`。§65.4.1 の正規化で「有効」）の取込み。取消済み（`rolled_back`）は対象にしない。
- 置き場: 一覧の行でなく、詳細で中身を確かめてから行う。取り込んだ後に離れてから誤った版に気づいても、アプリの中で取り消して正しい版を取り込み直せるようにする（owner の決定、repo 外の回答台帳 TD-380）。
- 取消の前に見せるもの: 取り消した後に要再確認になる商品、取り込み直す精算、記録の詳細の差異・ロス原価・参考の差が変わることがある完了した棚卸し。

D-191 の確定前は記録一覧・詳細・取消の対象外。確定後は既存の入庫記録IDで追跡する。取消は下書きの復帰でも商品登録の取消でもない。

## 65.5b 入出庫の記録の詳細からの取消（slice 5、D-163）

対象は、入庫・返品交換・手動販売・廃棄・振替の有効な記録。command は `cancelInventoryRecord`（§65.7.2）。CSV取込み（§65.5a）と同じく、詳細で中身を確かめてから行う。打ち間違いをアプリの中で直せるようにするためのもの（導入の前の関門 18、owner の決定 TD-833）。

- 取消の理由は必須（前後の空白を除いて空なら拒む）。明細・原価・金額・備考は取消の前のまま残り、関連する在庫変動は空になる（無効にした movement は返さない）。取消を元に戻す操作は無い。
- 手動販売の取消は、日次と月次の売上からも外す。完了した棚卸しの評価額は変わらず、記録の詳細の差異・ロス原価・参考の差は変わることがある。
- 入れ直すときは、元の業務日付を使う。今日の日付で入れ直すと、元の日と今日の間に計数のある商品は在庫が入れ直した数だけずれ、手動販売は売上の日・月がずれる。
- 応答を失ったときは、同じ記録を読み直して、取消が済んだかを見分ける。取消済みの記録への 2 回目の取消は拒む（§65.7.2）。

## 65.6 DB 完成形

### 65.6.1 業務記録ヘッダ共通フィールド

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

`receiving_records`、`return_records`、`manual_sales`、`disposal_records`、`transfer_records` は次の共通フィールドを持つ完成形にする。`csv_imports.status` と `stocktakes.status` は既存 status を尊重し、同じ意味へ正規化して UI 表示する。

slice 4d の現行実装では、追加 2 種の status を次のように正規化する。

| 種別 | 元 status | 正規化 status |
|---|---|---|
| CSV取込み | `completed` | `active` |
| CSV取込み | `completed_partial` | `active` |
| CSV取込み | `rolled_back` | `canceled` |
| 棚卸し | `completed` | `active` |
| 棚卸し | `in_progress` | `in_progress` |

`completed_partial` は一覧では「有効」に含め、`skipped_count` を含む部分取込みの詳細は詳細画面が担う。

| フィールド | 型 | 意味 |
|---|---|---|
| canceled_at | TEXT NULL | 取消の日時（`YYYY-MM-DDTHH:MM:SS`）。NULL なら有効 |
| cancel_reason | TEXT NULL | 取消の理由。`canceled_at` と両方 NULL か両方あり（CHECK）、ありなら前後の空白を除いて空でない |

状態は `canceled_at` の有無で決まり（NULL = `active`、あり = `canceled`。§65.4.1）、状態の列・訂正の列（2026-11-20 までの `status`・`correction_of_record_id`・`corrected_by_record_id`）は持たない（D-163。訂正は取り消してから入れ直す、TRACE-D5）。列と migration の正本は [transaction](../db-design/transaction-tables.md) の「取消の列」。手動販売の売上の行は `sale_records.manual_sale_id` で元の手動販売を指す（[POS](../db-design/pos-tables.md) §13）。

### 65.6.2 inventory_movements 拡張

`inventory_movements` に列を足さない（D-163。2026-11-20 までの `movement_kind`・`reversal_of_movement_id` は持たない）。業務記録の取消は、CSV取込みの取消と同じく、その記録の movement を消さずに `is_voided=1` にする（TRACE-D6）。無効にした movement は在庫の求め直し・商品別の在庫変動の履歴・記録の詳細の関連 movement に出ない。

### 65.6.3 画像添付

画像添付を返品・交換だけに閉じないため、完成形では共通 `record_attachments` を検討する。

| フィールド | 型 | 意味 |
|---|---|---|
| id | INTEGER | 添付ID |
| record_type | TEXT | `return_record` / `disposal_record` など |
| record_id | INTEGER | 業務記録ID |
| attachment_type | TEXT | `receipt` / `damage_photo` / `disposal_evidence` |
| relative_path | TEXT | アプリデータ配下の相対パス |
| created_at | TEXT | 作成日時 |

UI-03 の既存 `return_records.receipt_image_path` は互換維持し、共通添付へ移す場合は migration と表示互換を設計する。

## 65.7 CMD / BIZ 完成形

### 65.7.1 一覧・詳細

既存 `listReceivings` / `listReturns` / `listDisposals` は recent list も兼ねる簡易一覧である。完成形では検索条件を構造化した query DTO を持つ。

| Command | 目的 |
|---|---|
| `listInventoryRecords(query)` | 横断一覧。record_type、日付範囲、商品、部門、状態で検索 |
| `listReceivingRecords(query)` / `getReceivingRecord(id)` | 入庫一覧・詳細 |
| `listReturnRecords(query)` / `getReturnRecord(id)` | 返品・交換一覧・詳細 |
| `listManualSaleRecords(query)` / `getManualSaleRecord(id)` | 手動販売一覧・詳細 |
| `listDisposalRecords(query)` / `getDisposalRecord(id)` | 廃棄・破損一覧・詳細 |
| `listCsvImportRecords(query)` / `getCsvImportRecord(id)` | CSV取込み一覧・詳細。既存 `list_csv_imports` は recent/latest 用の互換 command として残せる |
| `listStocktakeRecords(query)` / `getStocktakeRecord(id)` | 棚卸し一覧・詳細。既存 stocktake command は進行中棚卸し操作用として残す |
| `listMovements(query)` | 商品別の在庫変動の履歴（movement と計数の行、`PaginatedResult<StockHistoryItem>`。[44](44-cmd-inventory.md) の `list_movements`）。movement の行は元記録を引く `source: { label, route }`、計数の行は棚卸しの記録への `count.source` を返す |
| `resolveMovementReference(referenceType, referenceId)` | movement の参照先の記録と、その label を返す |

### 65.7.2 取消 / 訂正

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

取消の command は 1 つ（`cancelInventoryRecord(recordType, recordId, reason)`、[44](44-cmd-inventory.md) §23.7b、BIZ は [31](31-biz-inventory-service.md) §12.6c）。`recordType` は `receiving_record`・`return_record`・`manual_sale`・`disposal_record`・`transfer_record` のどれか。BIZ 層が 1 つの TX で、header の取消の列、記録の movement の無効化と求め直し、操作ログ `inventory_record_cancel` を書く（D-163）。

| 記録 | 無効にするもの |
|---|---|
| 入庫・廃棄 | その記録の movement |
| 返品・交換 | その保存で作った movement（この保存で在庫を動かした明細。D-148）。movement の無い記録は header の取消だけ |
| 手動販売 | その記録の movement と、`manual_sale_id` で結んだ売上の行（`sale_records.is_voided=1`。日次・月次の売上から外れる） |
| 振替 | その記録の明細ごとの movement の全部（減らす商品と増やす商品の両方。D-143 (2)）。全部の商品を求め直す |

取消済みの記録の再取消・無い記録・空の理由・対象の外の種類（CSV取込み〈§65.5a〉・棚卸し）は拒む（validation error・not found）。取消の取消・明細ごとの取消・訂正の command は持たない（TRACE-D5）。

## 65.9 出力

| 出力 | 対象 | 用途 |
|---|---|---|
| 一覧CSV | 入出庫履歴、種別別履歴 | 月末確認、会計、棚卸し準備 |
| 明細CSV | 廃棄・破損、入庫、手動販売、返品・交換 | ロス原因、仕入実績、手動販売補完の説明 |
| 詳細印刷 | 各記録詳細 | 店舗控え、税理士・棚卸し確認 |

CSV は UTF-8 BOM 付きとし、既存 report export 方針に合わせる。出力は検索条件を反映する。

## 65.12 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-12-23 | 画面の入れ替え（D-200） | 画面の節（§65.3・§65.8・§65.10・§65.11）と、画面の部品・操作の段落を消した。一覧の値の決まりは §65.4.2 へ移した。 |
| 2026-12-02 | 翌年の仕入れ（PR #316、D-178） | 冒頭の節に棚卸し詳細の翌年の分・参考の差の見出しと説明の切り替え・入庫の詳細の問屋と伝票の日付を足し、§65.3 の棚卸し詳細の行と §65.5 を合わせた（[Plan Packet](../plans/2026-11-30-stocktake-next-year-purchases.md)）。 |
| 2026-09-15 | 表示小修正 batch 2 | L8-4（owner 決定2026-09-15）により一覧の明細数列を撤去。DTO 算出仕様、代表商品分岐、詳細表示の明細数を維持。 |
| 2026-09-09 | PR #46 | ⑮ S5 備考「—」への同期。 |
| 2026-08-30 | PR #20 / DSR-18 | TRACE-D11 を一覧限定から、一覧 / recent list / 保存結果 / 操作ログの遷移元横断契約へ改訂。決定表、詳細表示、UI 実装方針、Test Focus を同期。 |
| 2026-06-27 | Design Phase | 入出庫記録・在庫変動追跡の完成形、操作ログとの役割分担、取消/訂正、出力、実装スライスを定義。 |
| 2026-06-27 | PR #114 L3 feedback | 旧 TRACE-D11 として検索条件付き戻り導線と、不正な `returnTo` のフォールバック方針を追加。 |
| 2026-06-27 | Detail expansion Design Phase | §65.10 slice 4 として入庫 / 返品・交換 / 手動販売 detail、`listInventoryRecords` 4種横断、UI-02/03 recent detail 導線、UI-04 保存結果 detail 導線、返品画像 asset 表示の非 scope を明記。 |
| 2026-06-28 | Manual sale recent follow-up | UI-04 手動販売出庫にも保存直後確認用の recent list と `すべての履歴を見る` / detail 導線を置く方針へ更新。 |
| 2026-06-30 | UI-03 note visibility follow-up | 返品・交換詳細の備考を独立表示し、入力なしの場合も `備考なし` として確認できる方針を追加。 |
| 2026-07-11 | UI-11c Design Phase | §65.8.3 に 74-ui-operation-logs.md への正典リンクと、関連記録リンクの明示 contract（許可リスト・record_type未対応。record_idはreceiving/disposal/returnsの3 producerが書き込み済み）を追記。 |
| 2026-08-03 | CSV取込み詳細 Design Phase | §65.10 に slice 4b（CSV取込み詳細 route + `getCsvImportRecord(id)`。PR #57 owner L3 の 404 backlog 起源）を追記。詳細表示項目・route・command 契約は既存 §65.3 / §65.5 / §65.7.1 を変更せず正とする。 |
| 2026-08-03 | ui-polish-batch-b（本 PR） | §65.8.1 に入出庫履歴ハブの filter-empty reset action（catalog ⑥、絞り込み非既定 + 0 件時の「絞り込みを解除」）を追記。 |
| 2026-08-04 | ui-consistency-batch | TRACE-D12 として商品検索欄を共有 `SearchBar` live 型へ統一。§65.5 は owner 裁定の選択肢 A（実態同期）に従い、「商品コード / 商品名 / 部門」を全列 yes のまま維持し、JAN を全列 no の独立行へ分割した。5 詳細画面への JAN 列追加（選択肢 B）は業務上の必要性が生じた場合に再検討する。 |
| 2026-08-27 | 棚卸し詳細 Design Phase | §65.10 に slice 4c（棚卸し詳細 route + `getStocktakeRecord(id)`。2026-08-26 遷移契約 sweep の 404 起票起源、owner 裁定 = 詳細先行実装）を追記し、§65.8.3 の `stocktake` 除外理由を「route 未実装」から「`record_type` producer 0 件」（csv_import と同型）へ差し替え。差異は補正 movement を正とする定義を明記。詳細表示項目・route・command 契約は既存 §65.3 / §65.5 / §65.7.1 を変更せず正とする。 |
| 2026-08-28 | 6 種対称化 Design Phase | owner 裁定 2026-08-27/28 に基づき、§65.10 slice 4d として `/inventory/records` の CSV取込み / 棚卸し横断合流、status 4 値 filter、検索母集団差の operator 注記、棚卸し差異件数表示を確定。 |
| 2026-10-23 | stocktake-count-runtime-b1（D-118 の b1） | 冒頭の D-118 の節の b1 の分を現行に。入出庫の記録の一覧の棚卸しの件数と商品・部門の filter を明細へ、棚卸し詳細の表示を効く計数と完了の後の差に直した |
| 2026-10-25 | z004-rollback-entry（PR #197） | §65.5a（TRACE-D13）を現行に。§65.10 の 4b の取消の CTA の文を、そのスライスでは置かなかった記録に直した（[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-27 | z004-rollback-entry（PR #197、Gated Amendment 2） | §65.5a の「成功」に取消の結果は表示している取込みのものだけであること、「失敗」に取消の応答を待つ間の止め（55 §55.7・§55.11）を足した（Final Review の差し戻し。[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-27 | stock-transfer の起票（D-143） | TRACE-D14（振替の記録の一覧・詳細・相互リンク）と、§65.1・§65.3 の振替の行を、runtime の前の設計として足した（[Plan Packet](../plans/2026-10-29-stock-transfer.md)） |
| 2026-11-14 | window-close-guard（plan-first、PR #250） | §65.5a の「失敗」の止めに native の window の close（55 §55.7、UI_TECH_STACK UI-USW-D5）を足した。未実装の注は実装の PR で外す（D-153。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-15 | window-close-guard（実装、PR #250） | §65.5a の「失敗」の close の止めの「未実装」の注を外した（詳細の取消は共有の hook `useRollbackCsvImport` が `z004-rollback` を close の止めに入れる。55 §55.7、UI_TECH_STACK UI-USW-D5。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-20 | record-cancel の起票（D-163、導入の前の関門 18） | 取消を記録の movement の無効化と求め直しにした: TRACE-D4・D5・D6、§65.0 のシグネチャ、§65.4.1 の状態、§65.5b（新設）、§65.6.1・§65.6.2・§65.7.2、§65.8.2、§65.10 の slice 1（`movement_kind` を外した）・slice 5、§65.11。逆向きの movement・状態の列・訂正の列と command を外した。振替も同じ取消に入れ、TRACE-D14 を直した（owner の決定 TD-848。[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297） | §65.5b の「失敗・結果不明」の `canceled` に、在庫の読取りが商品ごとに失敗したときの表示とその商品だけの読み直しを足した（owner の決定 TD-855。[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正） | §65.5b: 確かめた取消の結果を詳細の読取りと別に持つ（成功の Toast で待ちの止めを解く、詳細の再取得だけの失敗でも取消済みと負の在庫の知らせを残して「詳細を読み直す」を出す）、確かめられていない状態を記録の種類と ID ごとに持って開き直しても残す、`canceled` を確かめた時点で在庫を読み始める、読めなかった商品に cache の前の数を出さない、を足した。§65.6 の冒頭の「追加設計が必要」の前置きを消し、§65.8.3 の関連記録リンクの種類の列挙を 74 UI-11c-D7 への参照に置き換えた（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正 2） | §65.5b: 成功の応答で詳細の cache の状態と関連 movement を書き換える（再取得を待つ間と、その間の開き直しで「有効」と取消の前の movement を出さない）、確かめられていない状態を詳細の画面にも出す（「取消の結果未確認」の知らせと badge の「結果未確認」）、開き直した詳細の読取りが `canceled`・`active`・失敗のときの扱い、未確認の状態の項目を未確認の間だけ持つ、を足した（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正 3） | §65.5b: 「状態をもう一度確かめる」の読取りの間も送信中と同じ止めを入れる、成功の後の再取得の途中で開き直した詳細の再取得の失敗でも取消済みの知らせと「詳細を読み直す」を残す、未確認の記録の詳細の読取りの失敗で履歴から開き直させない、開き直しの読取りと「状態をもう一度確かめる」が両方 `canceled` でも C25 は 1 回、を足した（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-24 | record-cancel（実装、PR #297、Final Review の是正 4） | §65.5b: 成功の項の、詳細の再取得の失敗でも取消済みの知らせと「詳細を読み直す」を残す条件を「詳細の cache が `canceled` の記録」に置き換えた（取消をしていない画面で開いた取消済みの記録を含む。実装は変えていない）。開き直しの読取りが `canceled` を読んだ後は、「状態をもう一度確かめる」の読取りが失敗しても未確認に戻さず、C25 は 1 回。close の確認の窓の文（UI_TECH_STACK UI-USW-D5 の表）を、取消が途中とも終わったとも言わない文にした（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
