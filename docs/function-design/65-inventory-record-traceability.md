# 65. 入出庫記録・在庫変動追跡 完成形

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D6）の追跡の側。入出庫の業務記録の取消（slice 5）は、記録の movement を無効にして求め直す形（[D-163](../decision-log.md)、§65.7.2）で、逆向きの movement を作らない。会計の売上と返品を追う形は、[D-194](../adr/2026-12-18-square-register.md) の L5・L6 で足す。

- 計数は movement を作らない（棚卸しの確定は補正の movement を作らない）。商品別の在庫変動の履歴には、計数を「数を確認（{数}、{日付}）」の行として movement と並びの鍵の順（新しい順）に混ぜて出す（読取りの合成。計数は `stock_counts` から読む。結果の型・並び・絞り込みは [44](44-cmd-inventory.md) の `list_movements`）。
- `stock_after` は記録を保存した時点の写しの値で、後入力で前に記録が入っても書き換えない（[tracking](../db-design/tracking-system-tables.md) の同名の契約）。鍵の順に並べ直した推移を求めて見せる機能は持たない（計数の行は `stock_after` を持たない）。
- 棚卸しの記録の詳細は、差し替えの前後（戻して終え直した棚卸し）と、商品ごとに、評価に使った計数の値と日付・差（[35](35-biz-stocktake-service.md) の新契約の「読取り」）、基準日（`base_date`）、初期在庫の選択（`initial_stock_included`）、完了の後に入った記録による差を返す。明細の差と評価額は、終えたときに書いた値で変わらない（非遡及）。完了の後の差は参考として分け、決まらない記録による差は要再確認の印と範囲で分ける（35 の新契約の「完了」、owner の決定 TD-296、[D-167](../decision-log.md)）。過去の数を直に書き換える経路は持たない。
- 翌年の分（[D-178](../decision-log.md)）: 明細の `next_year_quantity` は、評価数量から外した数。参考の差の相手は、今の記録と今の境から求め直した翌年の分を BIZ が引いて 0 で止めた後の数（35「完了」）で、画面では引かない。問屋の年内の境を後から変えると、差は今の境で求め直され、評価額は変わらない。
- 入庫の詳細（§65.5）は、問屋（選んでいなければ `—`）と伝票の日付（NULL は `届いた日と同じ`）を出す（D-178）。
- 入出庫の記録の一覧（`list_inventory_records`）の棚卸しの件数は、その棚卸しの明細の数（入庫・廃棄の記録の件数と同じく明細の数。movement からは数えない）。明細は終えるときに書くので、進行中は 0。差のある明細は記録の詳細で示す。棚卸しの記録の詳細は補正の movement の一覧を持たない（計数は movement を作らない）。

> 対応仕様: REQ-201 / REQ-204 / REQ-205 / REQ-303 / REQ-902 / REQ-206 / REQ-207 / REQ-208
>
> 入力ドキュメント: `docs/spec/requirements.md`、`docs/spec/requirements-coverage.md`、`docs/db-design/transaction-tables.md`、`docs/db-design/tracking-system-tables.md`、`docs/function-design/21-io-inventory-repo.md`、`docs/function-design/31-biz-inventory-service.md`、`docs/function-design/44-cmd-inventory.md`、`docs/function-design/72-mnt-log-manager.md`

本書は、入庫、廃棄・破損、棚卸しを「あとから追跡できる」商業用在庫管理の完成形を定義する。振替（詰め替え・切り分け）の記録も同じ形で追う（TRACE-D14、D-143）。画面は、組をつなぐ PR の設計書が決める（[D-200](../decision-log.md)）。

整合性補正（BIZ-07 fix_integrity）は movement を作らないため在庫変動履歴には現れない。補正の追跡は operation_logs（operation_type='integrity_fix'、old/new 付き、UI-11c 操作ログ画面）で行う（[D-051](../decision-log.md)、36-biz-integrity-check.md §21.4）。

## 65.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: 本書は単一関数ではなく、入出庫系の業務記録一覧・詳細、在庫変動履歴、操作ログ連携、取消/訂正をまたぐ完成形 contract を定義する。本書の query、status、movement reference、cancel/correct の方針を、個別の command / BIZ / IO へ分ける。

**シグネチャ**: 完成形の境界は `listInventoryRecords(query)`、`get*Record(id)`、`getStocktakeRecord(id)`、`listMovements(query)`、`resolveMovementReference(referenceType, referenceId)`、`cancelInventoryRecord(recordType, recordId, reason)`（§65.7.2、D-163。訂正の command は持たない）を基準にする。実装 PR では既存 command 名との互換と生成 binding の具体型を確定する。

**処理ステップ**: §65.1 で役割を分け、§65.2 で設計判断を固定し、§65.4〜§65.5b で一覧・詳細・取消を、§65.6〜§65.7 で DB / CMD / BIZ の契約を、§65.9 で出力を定義する。

## 65.1 役割分担

| 層 / 記録 | 役割 | 正本か | 主な利用場面 |
|---|---|---:|---|
| 業務記録 | `receiving_records`、`disposal_records`、`stocktakes` と各明細（振替の `transfer_records` と明細は D-143。TRACE-D14） | はい | 記録IDごとの詳細確認、取消/訂正、CSV出力、印刷、月末確認 |
| 在庫変動履歴 | `inventory_movements` | 在庫推移の台帳 | 商品別に「いつ、何で、何個増減したか」を追う。各行から元業務記録へ戻る |
| 操作ログ | `operation_logs` | 監査・保守ログ | 誰がどの操作をしたか、エラー、バックアップ、ログ削除などを確認する。業務記録の代替にしない |

操作ログは必要だが、在庫がなぜ変わったかを説明する主画面ではない。在庫変動の説明は `inventory_movements` と各業務記録詳細が担う。操作ログは業務記録IDを参照してよいが、在庫の正本にはしない。

## 65.2 設計判断

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-206 / all | TRACE-D1 | 入出庫系の全記録は、保存の直後だけでなく、一覧と詳細で後から参照できるようにする。 | 商業用在庫管理では月末確認、棚卸し、原因調査、入力ミス確認が必要。保存の直後の表示だけでは過去の記録を追えない。 |
| REQ-207 / movement | TRACE-D2 | 在庫変動履歴の各行は `reference_type + reference_id` から元業務記録の詳細へ遷移できる。元業務記録詳細からも関連 `inventory_movements` を表示する。 | 片方向リンクだけでは「この在庫変動の根拠」と「この記録が動かした在庫」の相互確認ができない。 |
| REQ-902 / logs | TRACE-D3 | 操作ログは監査・保守ログとして残し、業務記録・在庫変動履歴とは役割を分ける。 | operation_logs は柔軟な JSON ログであり、明細・金額・取消/訂正の正本にすると業務仕様が曖昧になる。 |
| REQ-208 / cancel | TRACE-D4 | 業務記録の取消は物理削除しない。ヘッダに取消の日時と理由（必須）を書き、記録の movement を無効にして求め直す（TRACE-D6）。明細・無効にした movement は残す。 | 在庫数だけ戻して元記録を消すと、なぜ在庫が戻ったか追えない。記録の詳細・入出庫履歴の「取消済み」と操作ログで、いつ・なぜ取り消したかを追う。2026-11-20、D-163 で「逆方向の在庫変動を追加する」を置き換えた。 |
| REQ-208 / correction | TRACE-D5 | 訂正は「元記録を取り消してから、正しい記録を入れ直す」2 つの操作にする。訂正の command・訂正の列は持たない。 | 既存明細を上書き更新すると、元の入力内容・在庫変動・帳面の根拠が失われる。取消と入れ直しを 1 つの TX にする案（2026-11-20 まで）は、1 台の PC で間に別の書込みが入っても在庫は求め直しで正しく、得るものが少ない（D-163）。 |
| REQ-303 / ledger | TRACE-D6 | 業務記録の取消は、その記録の movement を `is_voided=1` にし、その商品を同じ TX で求め直す。逆向きの movement は作らない。 | D-118 の後は在庫を記録から求め直すので、逆向きの movement は元の日付で同じ日の計数を要再確認にする（ADR の旧 H5）。無効にする形は要再確認を新しく作らない（D-163。2026-11-20 に「追加行として残す」を置き換えた）。 |
| REQ-206 / export | TRACE-D8 | 業務記録一覧と詳細は、月末確認・会計・棚卸し確認用に CSV 出力と印刷/控えを持つ。 | 廃棄・破損のロス原価、入庫実績は店外説明や紙確認が必要になる。 |
| REQ-206 / duplicate | TRACE-D10 | 同日・同商品・同数量・同理由/同金額に近い記録がある場合、保存前に注意表示する。ブロックではなく確認制にする。 | 二重登録は防ぎたいが、同じ商品が同日に複数回入庫・廃棄されることはあり得る。 |
| REQ-206 / REQ-210 / transfer | TRACE-D14 | 振替（詰め替え・切り分け。D-143）の記録は入出庫の業務記録の 1 種（record_type `transfer_record`、ヘッダ `transfer_records`・明細 `transfer_items`、業務日付は `transfer_date`）として、ほかの記録と同じ経路で追う: 一覧（件数は明細の数、商品・部門の絞り込みは減らす明細と増やす明細の両方）、詳細（減らした商品と増やした商品を分ける。関連 inventory_movements を持ち、原価・金額・種別・理由は持たない）、在庫変動の履歴の元記録（「詰め替え・切り分け #{id}」。画面の語は全て「詰め替え・切り分け」で、「振替」は設計の中の名前）、操作ログの関連記録（`transfer_create`）。取消はほかの入出庫の記録と同じ（§65.5b・§65.7.2、D-163。記録の全部の明細の movement を無効にし、減らす商品と増やす商品の全部を求め直す。訂正は取り消してから入れ直す、TRACE-D5。2026-11-20 に「向きを入れ替えた振替で戻す」〈D-143 (5)〉を置き換えた。owner の決定 TD-848）。 | 1 つの振替は 2 つ以上の商品の在庫を動かすので、どの商品からどの商品へ移ったかを後から追えないと、端切れや小袋の在庫の出所が分からない。ほかの記録と同じ一覧・詳細・相互リンクに載せ、振替だけの一覧画面を作らない（ヘッダと明細の組で 1 行を足すだけで入出庫履歴に載る。[21](21-io-inventory-repo.md) §10.5a）。 |

## 65.4 一覧検索

### 65.4.1 共通フィルタ

| フィルタ | 対象 | 備考 |
|---|---|---|
| 日付範囲 | 全業務記録 | 業務日付で検索。created_at ではない |
| 記録ID | 全業務記録 | ID exact match |
| 商品コード / 元JAN / 店内コード / 商品名 | 全業務記録 | 明細 JOIN。商品名は部分一致。棚卸しは明細（`stocktake_items`）を検索母集団とする（進行中の棚卸しは明細が無いので当たらない） | 計数の明細は当時の不変キーで結ぶ。
| 部門 | 全業務記録 | 商品 master JOIN。棚卸しは明細（`stocktake_items`）から商品 master へ JOIN する |
| 状態 | 全業務記録 | 正規化した値は `active` / `canceled` / `in_progress` / `replaced`、filter はそれに `all` を足したもの。条件は各 SELECT へ重複実装せず、`UNION ALL` 後の外側 derived table へ 1 回適用して WHERE に実反映する。入庫・廃棄・振替は header の `canceled_at` が NULL なら `active`、値があれば `canceled`（slice 5、D-163。`corrected` は持たない）。`in_progress` と `replaced`（戻して終え直し、差し替えられた）は棚卸しだけが返す |
| 種別 | disposal / movement | disposal/damage/other、movement_type |
| 理由キーワード | disposal / cancel | reason / note / cancel_reason |

### 65.4.2 並び替え / ページング

- 一覧は `page` 1 始まり、`per_page` 上限 200。
- 既定 sort は業務日付 DESC、記録ID DESC。
- sort は `business_date`、`record_id`、`created_at`、`product_name`、`department_name`、`loss_cost_total` の範囲に限定する。対象外の種類では sort key として受け付けない。
- 検索対象が明細 JOIN を含む場合でも、返却単位は業務記録ヘッダ単位にする。明細単位 CSV は export command に分ける。
- 4 種（入庫 / 廃棄・破損 / 振替 / 棚卸し）を横断する。棚卸しの業務日付は `DATE(COALESCE(completed_at, started_at))`。記録日時は `started_at`。
- `item_count` は明細の数。

## 65.5 詳細表示

詳細は読取りを主とする。取り消せるのは有効な記録（`status === "active"`）だけ（§65.5b。棚卸しは取消を持たず、いちばん新しく終えた 1 件を戻して終え直せる。35）。入れ直しは TRACE-D5。

| 詳細項目 | 入庫 | 廃棄・破損 | 棚卸し |
|---|---:|---:|---:|
| 記録ID / 業務日付 / 作成日時 / 状態 | yes | yes | yes |
| 明細数 | yes | yes | yes |
| 商品コード / 商品名 / 部門 | yes | yes | yes |
| JAN | no | no | no |
| 数量 / 単位 | yes | yes | yes |
| 原価 / ロス原価 | yes | yes | yes |
| 種別 / 理由 | no | yes | no |
| 備考 | optional | optional | optional |
| 関連 inventory_movements | yes | yes | yes |
| 取消/訂正情報 | yes | yes | yes |

入庫の詳細は、入庫日（品が届いた日）・伝票の日付（NULL は `届いた日と同じ`）・問屋（NULL は `—`）・取引先を出す（[D-178](../decision-log.md)。問屋と伝票の日付を保存の後に直す経路は無く、直しは取消と入れ直し。TRACE-D5）。

## 65.5b 入出庫の記録の詳細からの取消（slice 5、D-163）

対象は、入庫・廃棄・振替の有効な記録。command は `cancelInventoryRecord`（§65.7.2）。詳細で中身を確かめてから行う。打ち間違いをアプリの中で直せるようにするためのもの（導入の前の関門 18、owner の決定 TD-833）。

- 取消の理由は必須（前後の空白を除いて空なら拒む）。明細・原価・金額・備考は取消の前のまま残り、関連する在庫変動は空になる（無効にした movement は返さない）。取消を元に戻す操作は無い。
- 完了した棚卸しの明細（差異・ロス原価を含む）と評価額は変わらず、記録の詳細の参考の差だけが変わることがある。
- 入れ直すときは、元の業務日付を使う。今日の日付で入れ直すと、元の日と今日の間に計数のある商品は在庫が入れ直した数だけずれる。
- 入庫の下書きは、確定するまで記録の一覧・詳細・取消の対象外。取消は、下書きの復帰でも商品登録の取消でもない（D-191）。
- 応答を失ったときは、同じ記録を読み直して、取消が済んだかを見分ける。取消済みの記録への 2 回目の取消は拒む（§65.7.2）。

## 65.6 DB 完成形

### 65.6.1 業務記録ヘッダ共通フィールド

`receiving_records`、`disposal_records`、`transfer_records` は次の共通フィールドを持つ。`stocktakes.status` は同じ意味へ正規化して返す。

| 種別 | 元 status | 正規化 status |
|---|---|---|
| 棚卸し | `completed` | `active`（差し替えて終えた棚卸しがあれば `replaced`） |
| 棚卸し | `in_progress` | `in_progress` |

| フィールド | 型 | 意味 |
|---|---|---|
| canceled_at | TEXT NULL | 取消の日時（`YYYY-MM-DDTHH:MM:SS`）。NULL なら有効 |
| cancel_reason | TEXT NULL | 取消の理由。`canceled_at` と両方 NULL か両方あり（CHECK）、ありなら前後の空白を除いて空でない |

状態は `canceled_at` の有無で決まり（NULL = `active`、あり = `canceled`。§65.4.1）、状態の列・訂正の列（2026-11-20 までの `status`・`correction_of_record_id`・`corrected_by_record_id`）は持たない（D-163。訂正は取り消してから入れ直す、TRACE-D5）。列と migration の正本は [transaction](../db-design/transaction-tables.md) の「取消の列」。

### 65.6.2 inventory_movements 拡張

`inventory_movements` に列を足さない（D-163。2026-11-20 までの `movement_kind`・`reversal_of_movement_id` は持たない）。業務記録の取消は、その記録の movement を消さずに `is_voided=1` にする（TRACE-D6）。無効にした movement は在庫の求め直し・商品別の在庫変動の履歴・記録の詳細の関連 movement に出ない。

## 65.7 CMD / BIZ 完成形

### 65.7.1 一覧・詳細

既存 `listReceivings` / `listDisposals` は recent list も兼ねる簡易一覧である。完成形では検索条件を構造化した query DTO を持つ。

| Command | 目的 |
|---|---|
| `listInventoryRecords(query)` | 横断一覧。record_type、日付範囲、商品、部門、状態で検索 |
| `listReceivingRecords(query)` / `getReceivingRecord(id)` | 入庫一覧・詳細 |
| `listDisposalRecords(query)` / `getDisposalRecord(id)` | 廃棄・破損一覧・詳細 |
| `listStocktakeRecords(query)` / `getStocktakeRecord(id)` | 棚卸し一覧・詳細。既存 stocktake command は進行中棚卸し操作用として残す |
| `listMovements(query)` | 商品別の在庫変動の履歴（movement と計数の行、`PaginatedResult<StockHistoryItem>`。[44](44-cmd-inventory.md) の `list_movements`）。movement の行は元記録を引く `source: { label, route }`、計数の行は棚卸しの記録への `count.source` を返す |
| `resolveMovementReference(referenceType, referenceId)` | movement の参照先の記録と、その label を返す |

### 65.7.2 取消 / 訂正

取消の command は 1 つ（`cancelInventoryRecord(recordType, recordId, reason)`、[44](44-cmd-inventory.md) §23.7b、BIZ は [31](31-biz-inventory-service.md) §12.6c）。`recordType` は `receiving_record`・`disposal_record`・`transfer_record` のどれか。BIZ 層が 1 つの TX で、header の取消の列、記録の movement の無効化と求め直し、操作ログ `inventory_record_cancel` を書く（D-163）。

| 記録 | 無効にするもの |
|---|---|
| 入庫・廃棄 | その記録の movement |
| 振替 | その記録の明細ごとの movement の全部（減らす商品と増やす商品の両方。D-143 (2)）。全部の商品を求め直す |

取消済みの記録の再取消・無い記録・空の理由・対象の外の種類（棚卸し）は拒む（validation error・not found）。取消の取消・明細ごとの取消・訂正の command は持たない（TRACE-D5）。

## 65.9 出力

| 出力 | 対象 | 用途 |
|---|---|---|
| 一覧CSV | 入出庫履歴、種別別履歴 | 月末確認、会計、棚卸し準備 |
| 明細CSV | 廃棄・破損、入庫 | ロス原因、仕入実績の説明 |
| 詳細印刷 | 各記録詳細 | 店舗控え、税理士・棚卸し確認 |

CSV は UTF-8 BOM 付きとし、既存 report export 方針に合わせる。出力は検索条件を反映する。
