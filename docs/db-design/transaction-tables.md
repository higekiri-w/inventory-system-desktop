# テーブル定義（トランザクション）

> [D-194](../adr/2026-12-18-square-register.md)。会計・支払い・返金の表は L4 で足す。入庫確定と商品送信の再試行を分ける。

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1・D2）との接続。

- 在庫を動かす TX は、header / item・inventory_movements（`business_date` = header の日付〈`receiving_date`・`disposal_date`・`transfer_date`〉）を書き、同じ TX で触れた商品を求め直して写し（`products.stock_quantity` ほか）を書く。どれかの失敗で TX 全体を戻す。
- header の日付は業務の日付 D で、計数に入っているかは ADR D3 の判定表で決まる。数える前に保存したものは入っている。数えた後に保存したものは、仕入れなら、もう数えてあるかの答えで決まる（D-204）。廃棄・振替なら日付で決まり、数えた日より前なら入っているとみなして在庫を動かさず、同じ日なら決まらない（ADR の Consequences）。
- 冪等な要求の再送は新しい movement を作らない。

## 金額の丸めと、原価の 1/100 円

入庫の原価小計・合計と廃棄のロス原価は、明細の `quantity` と原価と商品の単位の価格の基準数量から BIZ が求める（[共通規則](../function-design/10-common-rules.md) SPEC-UNIT-D6）。列は足さず、行の金額を保存しない。`receiving_items` と `disposal_items` の原価は `cost_price_centi`（1/100 円。[master-tables](master-tables.md) の「単位と原価の精度の契約」、`決定（owner、D-113 J2）`）。

---

> **親文書**: [DB_DESIGN.md](../DB_DESIGN.md)

---

### receiving_drafts（入庫1件の下書き、D-191）

同じ SQLite に追加。確定済みの伝票と明細の必須列・外部キーは変えない。伝票や仮の商品を作って入力を保存する方式では、未入庫の行が在庫や履歴に紛れる。

| 項目 | 契約 |
|---|---|
| draft_id、revision、updated_at | 最初の保存に使う一意な文字列（IDは128バイト以内、入力JSONは4 MiB以内）、正の整数の版、最終保存日時。版は操作成功ごとに進める。 |
| state、format_version、payload | 入力中・削除済み・確定待ち・確定済み。入力形式の版と [44](../function-design/44-cmd-inventory.md) の入力。参照先は確定時に再検査する。 |
| request_key、request_json、record_id、result_json | 確定待ちからは送信キー（一意）、対象版、確認集合、照合形式の版と全入力の fingerprint。確定済みは入庫記録のID（一意・外部キー）と行別の確定結果を持つ。 |

ID は空でない文字列主キー、上限128バイト。版は1以上の安全な整数。状態は editing・deleted・pending・committed に限る。状態・更新日時の降順・IDの昇順で探せる索引を持つ。キーと要求は pending と committed のときだけ、入庫IDと結果は committed のときだけ非 NULL とし、DB の CHECK でも組を検査する。形式の版は整数、入力（4 MiB以内）・要求・結果は JSON 文字列。入庫記録は同じキーと `draft-v1:` に続く照合値を既存の再送列に保存し、旧方式と区別する。操作ログは既存の operation_logs に削除・復帰をそれぞれ receiving_draft_delete・receiving_draft_restore として記録する。

- 新規は期待版0の挿入だけ。更新はID・期待版・遷移元の状態を同時に照合する。更新件数0なら再読込み。保存応答を失った場合も同じIDを照合し、内容が違うときは未保存の入力を残して競合を示す。古い応答で新しい文字を戻さない。読めない版を空で上書きしない。
- 削除と復帰は入力中と削除済みの間だけ。日時・対象ID・操作を同じトランザクションでログに記録し、明細本文をログに写さない。物理削除・期限削除をしない。別の下書き、確定した記録、未完了の仕入れには作用しない。
- 確定はまず保存済みの対象版を照合し、送信の識別と内容を確定待ちとして永続化する。次の書込みで [31](../function-design/31-biz-inventory-service.md) の業務記録と確定済みへの変更を一緒に行う。失敗が明らかなときだけ、同じ待ち状態を条件付きで入力中に戻す。先の要求を再実行できないよう版を進める。結果不明なら同じIDで状態を読み、待ちなら同じ要求で再開、確定済みなら元の結果を返す。再起動直後も待ちを一覧から隠さない。再送で伝票や商品を作り直さない。
- 確定待ちと確定済みは、保存した形式の版で照合する。前の形式の要求を新しい規則で再構築しない。待ちからの復帰、二重確定、異なる要求や削除との競合を合成データで検査する。

## 4-5. receiving_records + receiving_items（入庫記録）

### 役割
商品が届いたとき（仕入入庫）の記録。ヘッダに日付・取引先、明細に商品ごとの数量・原価。

### receiving_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 入庫記録ID |
| supplier_id | INTEGER | FK → suppliers.id, NULLABLE | 取引先 |
| receiving_date | TEXT | NOT NULL | 入庫日（品が店に届いた日。D-170） |
| wholesaler_id | INTEGER | FK → wholesalers.id, NULLABLE | 納品書の問屋（NULL = 決まらない。D-178） |
| note | TEXT | NULLABLE | 備考 |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーで異なる内容が送られた場合の検出用 |
| created_at | TEXT | NOT NULL | 作成日時 |

### receiving_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| receiving_record_id | INTEGER | FK → receiving_records.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| quantity | INTEGER | NOT NULL | 入庫数量（個 or cm） |
| cost_price_centi | INTEGER | NOT NULL | 入庫時点の原価（1/100 円。単価変動に対応） |
| next_year | INTEGER | NULLABLE, CHECK IN (0, 1) | 年内に払うか翌年に払うかの答え（1 = 翌年、0 = 年内、NULL = 聞いていない。D-204） |
| asked_cutoff | TEXT | NULLABLE, CHECK（`next_year` と同時に NULL） | 答えを聞いた時の問屋の年内の境（`MM-DD`）。今の境と違えば、答えは使わない（D-204） |

### 設計意図
- **ヘッダ＋明細に分けた理由**: 1回の入庫で複数商品を記録する（伝票1枚=ヘッダ1件、商品行=明細N件）。画面ラフの入庫リストがこの構造
- **cost_price_centiを明細に持つ理由**: 入庫時点の原価を記録。商品マスタの原価は後から変わる可能性があるが、入庫時にいくらで仕入れたかは変わらない事実
- `receiving_records.supplier_id` は取引先統合（SPEC-SUP-D4）で残す側の取引先へ付け替わり得る。統合は同一実体の重複解消であり、入庫日・明細・原価の事実は変更しない
- **問屋と、年内か翌年かの答え（D-178・D-204）**: 年末の評価で、請求が翌年になる仕入れを外すために持つ（[ADR SPEC-STK-CNT-D6](../adr/2026-10-16-stocktake-count-placement.md) の「翌年の分」）。1 枚の納品書は 1 つの問屋から来るので、問屋は header に持つ（`suppliers` は商品のメーカー/ブランドで、問屋とは別。[master-tables](master-tables.md) §3a）。問屋を保存の後に直す経路は持たない（直しは取消と入れ直し。D-163）。答えは、終える前の一覧で明細ごとに替えられるので、明細に持つ（[35](../function-design/35-biz-stocktake-service.md) §20.4a）

### 入出庫記録追跡と取消の列（D-163）

入庫、廃棄・破損、振替の各ヘッダは、後から一覧・詳細で追える業務記録として扱う（[65-inventory-record-traceability.md](../function-design/65-inventory-record-traceability.md) §65.6）。同一キーの再送と内容不一致の判定は [入出庫BIZ](../function-design/31-biz-inventory-service.md) を参照する。

**取消の列**: `receiving_records`・`disposal_records`・`transfer_records`（振替、§11a-11b）の 3 つのヘッダが次の 2 列を持つ。

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| canceled_at | TEXT | NULLABLE | 取消の日時（`YYYY-MM-DDTHH:MM:SS`、ローカル時刻。`created_at` と同じ形）。NULL なら有効 |
| cancel_reason | TEXT | NULLABLE、CHECK: `(canceled_at IS NULL) = (cancel_reason IS NULL)` かつ `cancel_reason IS NULL OR length(trim(cancel_reason)) > 0` | 取消の理由（必須。BIZ が前後の空白を除いて書く。CHECK の `trim` は半角空白だけを除き、全角空白・tab だけの理由は BIZ が拒む〈31 §12.6c〉） |

- 取消は物理削除しない。ヘッダに 2 列を書き、その記録の `inventory_movements` を `is_voided=1` にして、その商品を同じ TX で求め直す（逆向きの movement は作らない）。明細の行は変えない。
- 状態の列・訂正の列は持たない（状態は `canceled_at` の有無。訂正は取り消してから入れ直す。65 TRACE-D5）。
- 各業務記録詳細は関連 `inventory_movements`（無効にしたものを除く）を表示し、商品別在庫変動履歴からも元記録へ戻れるようにする。

### 業務シナリオ例
```
取引先Aから毛糸3種類が届いた:
  receiving_records: id=1, supplier_id=1, receiving_date="2026-03-21"
  receiving_items: 
    id=1, receiving_record_id=1, product_code="4976383262108", quantity=12, cost_price_centi=11100
    id=2, receiving_record_id=1, product_code="4976383262207", quantity=8, cost_price_centi=11100
    id=3, receiving_record_id=1, product_code="4979738052116", quantity=10, cost_price_centi=22200

→ 同時に products.stock_quantity をそれぞれ +12, +8, +10
→ 同時に inventory_movements に3行挿入（movement_type="receiving"）
```

---

## 10-11. disposal_records + disposal_items（廃棄・破損記録）

### 役割
販売できなくなった商品の記録。在庫から差し引き、ロス実績として記録する。

### disposal_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 廃棄記録ID |
| disposal_date | TEXT | NOT NULL | 廃棄日 |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーでの内容不一致を検出 |
| created_at | TEXT | NOT NULL | 作成日時 |

### disposal_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| disposal_record_id | INTEGER | FK → disposal_records.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| disposal_type | TEXT | NOT NULL | 種別。'disposal'（廃棄）/ 'damage'（破損）/ 'other' |
| quantity | INTEGER | NOT NULL | 数量 |
| cost_price_centi | INTEGER | NOT NULL | 原価（1/100 円。ロス金額の計算用） |
| reason | TEXT | NOT NULL | 理由（例: 袋破れ、色焼け） |

### 設計意図
- **cost_price_centiを明細に持つ理由**: ロス原価の合計を画面で表示するため（棚卸し時のロス把握）。商品マスタの原価は変わる可能性があるが、廃棄時点の原価を記録しておく
- **disposal_typeを明細に持つ理由**: 1回の記録で「破損1件＋廃棄2件」のように種別が混在できる

## 11a-11b. transfer_records + transfer_items（振替〈詰め替え・切り分け〉の記録）

D-143。BIZ は [31](../function-design/31-biz-inventory-service.md) の `create_transfer`。

### 役割
仕入れた品を別の商品に詰め替え・切り分けた記録（反物 → 端切れ、大袋 → 小袋）。1 つの記録で、減らす商品（元）の在庫を減らし、増やす商品（先）の在庫を増やす。ロス（廃棄）でも仕入れ（入庫）でもない動きを、それらと分けて残す。

### transfer_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 振替の記録ID |
| transfer_date | TEXT | NOT NULL、CHECK: 長さ 10 で `[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]` に合う（`inventory_movements.business_date` と同じ形） | 詰め替え・切り分けた日（業務日。movement の `business_date` になる） |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーでの内容不一致を検出 |
| created_at | TEXT | NOT NULL | 作成日時（YYYY-MM-DDTHH:MM:SS） |
| canceled_at | TEXT | NULLABLE | 取消の日時（§4-5 の「取消の列」と同じ列と CHECK。D-163） |
| cancel_reason | TEXT | NULLABLE、CHECK は §4-5 の「取消の列」と同じ | 取消の理由（D-163） |

### transfer_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| transfer_record_id | INTEGER | FK → transfer_records.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| direction | TEXT | NOT NULL, CHECK(direction IN ('out','in')) | `out` = 減らす商品（元）、`in` = 増やす商品（先） |
| quantity | INTEGER | NOT NULL, CHECK(quantity > 0) | 数量（その商品の在庫の数量の単位。個数は 1 単位、長さは cm。符号は持たず、向きは direction） |

- UNIQUE(transfer_record_id, product_code): 同じ商品を 1 つの記録に 2 回入れない（BIZ の検証の後ろの防御）。

### 設計意図
- **ヘッダと明細に分けた理由**: 1 本の反物を 2 種の端切れに分ける・複数の商品を 1 つにまとめる記録を 1 回の操作で残す。入出庫履歴の一覧（[65](../function-design/65-inventory-record-traceability.md) の `list_inventory_records`）がヘッダと明細の表の組で記録を数え・探すので、ほかの業務記録と同じ形に揃える。
- **換算の比・原価を持たない理由**: 元と先の数の対応は回ごとに違いうるので、両方を利用者が入れた値のまま持つ。振替は商品の原価を変えず、ロス原価や仕入れの金額を求めないので、明細に原価を持たない（D-143 (3)(4)）。
- **取消**: ほかの入出庫の記録と同じ取消の列（§4-5、D-163）で取り消す。取消はその記録の全部の明細の movement（減らす商品と増やす商品の両方）を無効にし、その全部の商品を求め直す。誤った振替を向きを入れ替えた振替で戻す案内（D-143 (5)）は取消に置き換えた。

### 業務シナリオ例

（説明用の合成の値）反物 A（m）から 3 m を切って、端切れ B（個）を 6 個作った。

- transfer_records: transfer_date=今日
- transfer_items: (A, out, 300)、(B, in, 6)
- inventory_movements: (A, transfer, -300, reference_type=transfer_record)、(B, transfer, +6, reference_type=transfer_record)。どちらも業務日は transfer_date
