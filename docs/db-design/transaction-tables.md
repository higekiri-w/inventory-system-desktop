# テーブル定義（トランザクション）

> [D-194](../adr/2026-12-18-square-register.md)。旧レジの処理有無を問う列を返品の根拠にしない。入庫下書きの本文と照合値に旧設定が残る場合を L3・L12 で点検する。入庫確定と商品送信の再試行を分ける。

## 計数の置き場と在庫の求め直しの契約（D-118。(a) と b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1・D2）との接続。以下の入庫・返品交換・手動販売・廃棄の header / item の列と符号規約は変えない。(a)（ADR SPEC-STK-CNT-D12）で入ったのは全部の項目（2 つ目の窓の判定は求め直しの側にあり、計数を保存する経路は b1 で入った）。

- 在庫を動かす TX は、header / item・inventory_movements（並びの鍵 `business_date` = header の日付〈`receiving_date`・`return_date`・`sale_date`・`disposal_date`〉、`phase` = 0）を書き、同じ TX で触れた商品を求め直して写し（`products.stock_quantity` ほか）を書く。どれかの失敗で TX 全体を戻す。
- header の日付は業務の日付 D で、計数に入っているかは ADR D3 の窓の判定表で決まる（既定の計数と同じ日付なら決まらない、fresh な計数より先に保存したものは入っている、など）。日付を計数の日付より前にした入力は、計数のある商品の在庫に足されない（数えた数に入っているとみなす。ADR の Consequences）。
- 在庫を動かさない明細（返品・交換のうち、レジでバーコードを読んで戻し Z004 の取込みが在庫を動かす商品の明細。D-148）は movement を作らない。冪等な要求の再送は新しい movement を作らない（今のまま）。

## 金額の丸めと、原価の 1/100 円

入庫の原価小計・合計と廃棄のロス原価は、明細の `quantity` と原価と商品の単位の価格の基準数量から BIZ が求める（[共通規則](../function-design/10-common-rules.md) SPEC-UNIT-D6）。列は足さず、行の金額を保存しない。`receiving_items` と `disposal_items` の原価は `cost_price_centi`（1/100 円。vB が改名した。既存の値は変換せず、行の無い DB にだけ当たる〈22 §16、D-119〉。[master-tables](master-tables.md) の「単位と原価の精度の契約」、`決定（owner、D-113 J2）`）。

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

D-191 の追加移行の制約。DDL は実装時の schema_v22.rs を参照する。ID は空でない文字列主キー、上限128バイト。版は1以上の安全な整数。状態は editing・deleted・pending・committed に限る。状態・更新日時の降順・IDの昇順で探せる索引を持つ。キーと要求は pending と committed のときだけ、入庫IDと結果は committed のときだけ非 NULL とし、DB の CHECK でも組を検査する。形式の版は整数、入力（4 MiB以内）・要求・結果は JSON 文字列。入庫記録は同じキーと `draft-v1:` に続く照合値を既存の再送列に保存し、旧方式と区別する。操作ログは既存の operation_logs に削除・復帰をそれぞれ receiving_draft_delete・receiving_draft_restore として記録する。

- 新規は期待版0の挿入だけ。更新はID・期待版・遷移元の状態を同時に照合する。更新件数0なら再読込み。保存応答を失った場合も同じIDを照合し、内容が違うときは未保存の入力を残して競合を示す。古い応答で新しい文字を戻さない。読めない版を空で上書きしない。
- 削除と復帰は入力中と削除済みの間だけ。日時・対象ID・操作を同じトランザクションでログに記録し、明細本文をログに写さない。物理削除・期限削除をしない。別の下書き、確定した記録、未完了の仕入れには作用しない。
- 確定はまず保存済みの対象版を照合し、送信の識別と内容を確定待ちとして永続化する。次の書込みで [31](../function-design/31-biz-inventory-service.md) の業務記録と確定済みへの変更を一緒に行う。失敗が明らかなときだけ、同じ待ち状態を条件付きで入力中に戻す。先の要求を再実行できないよう版を進める。結果不明なら同じIDで状態を読み、待ちなら同じ要求で再開、確定済みなら元の結果を返す。再起動直後も待ちを一覧から隠さない。再送で伝票や商品を作り直さない。
- 確定待ちと確定済みは、保存した形式の版で照合する。旧要求を新しい規則で再構築しない。待ちからの復帰、二重確定、異なる要求や削除との競合を合成データで検査する。

## 4-5. receiving_records + receiving_items（入庫記録）

### 役割
商品が届いたとき（仕入入庫）の記録。ヘッダに日付・取引先、明細に商品ごとの数量・原価。

### receiving_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 入庫記録ID |
| supplier_id | INTEGER | FK → suppliers.id, NULLABLE | 取引先 |
| receiving_date | TEXT | NOT NULL | 入庫日（品が店に届いた日。D-170） |
| slip_date | TEXT | NULLABLE | 伝票の日付（`YYYY-MM-DD`。届いた日以前。NULL = 届いた日と同じ。migration v19、D-178） |
| wholesaler_id | INTEGER | FK → wholesalers.id, NULLABLE | 納品書の問屋（NULL = 決まらない。migration v19、D-178） |
| note | TEXT | NULLABLE | 備考 |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー（migration v2） |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーで異なる内容が送られた場合の検出用（migration v2） |
| created_at | TEXT | NOT NULL | 作成日時 |

### receiving_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| receiving_record_id | INTEGER | FK → receiving_records.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| quantity | INTEGER | NOT NULL | 入庫数量（個 or cm） |
| cost_price_centi | INTEGER | NOT NULL | 入庫時点の原価（1/100 円。単価変動に対応） |

### 設計意図
- **ヘッダ＋明細に分けた理由**: 1回の入庫で複数商品を記録する（伝票1枚=ヘッダ1件、商品行=明細N件）。画面ラフの入庫リストがこの構造
- **cost_price_centiを明細に持つ理由**: 入庫時点の原価を記録。商品マスタの原価は後から変わる可能性があるが、入庫時にいくらで仕入れたかは変わらない事実
- `receiving_records.supplier_id` は取引先統合（SPEC-SUP-D4）で残す側の取引先へ付け替わり得る。統合は同一実体の重複解消であり、入庫日・明細・原価の事実は変更しない
- **伝票の日付と問屋（D-178）**: 年末の評価で、請求が翌年になる仕入れを外すために持つ（[ADR SPEC-STK-CNT-D6](../adr/2026-10-16-stocktake-count-placement.md) の「翌年の分」）。1 枚の納品書は 1 つの問屋から来るので header に持つ（`suppliers` は商品のメーカー/ブランドで、問屋とは別。[master-tables](master-tables.md) §3a）。どちらも任意で、`slip_date` は BIZ が形と暦と「届いた日より後でないこと」を検査する（[31](../function-design/31-biz-inventory-service.md)）。在庫の並びの鍵は届いた日のままで、`slip_date` は在庫を動かさない。保存の後に直す経路は持たない（直しは取消と入れ直し。D-163）

### 入出庫記録追跡と取消の列（2026-06-27 追加、2026-11-20 に D-163 で取消の形を置き換えた）

現行の冪等性列は入庫・返品交換・手動販売・廃棄破損の各ヘッダに実装済み。追加DDL・既存行のbackfillは [migration v2](../function-design/22-mnt-migration.md#9-mnt-03-追加-migration-v2冪等性カラム)、同一キーの再送と内容不一致の判定は [入出庫BIZ](../function-design/31-biz-inventory-service.md) を参照する。入庫、返品・交換、手動販売、廃棄・破損の各ヘッダは、後から一覧・詳細で追える業務記録として扱う（[65-inventory-record-traceability.md](../function-design/65-inventory-record-traceability.md) §65.6）。

**取消の列**（migration v15〈[22](../function-design/22-mnt-migration.md) §23〉が足した。D-163）: `receiving_records`・`return_records`・`manual_sales`・`disposal_records`・`transfer_records`（振替、§11a-11b）の 5 つのヘッダに次の 2 列を足す。既存の行は両方 NULL（有効）。

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| canceled_at | TEXT | NULLABLE | 取消の日時（`YYYY-MM-DDTHH:MM:SS`、ローカル時刻。`created_at` と同じ形）。NULL なら有効 |
| cancel_reason | TEXT | NULLABLE、CHECK: `(canceled_at IS NULL) = (cancel_reason IS NULL)` かつ `cancel_reason IS NULL OR length(trim(cancel_reason)) > 0` | 取消の理由（必須。BIZ が前後の空白を除いて書く。CHECK の `trim` は半角空白だけを除き、全角空白・tab だけの理由は BIZ が拒む〈31 §12.6c〉） |

- 取消は物理削除しない。ヘッダに 2 列を書き、その記録の `inventory_movements` を `is_voided=1` にして、その商品を同じ TX で求め直す（逆向きの movement は作らない）。手動販売は加えて `sale_records.manual_sale_id` で結んだ売上の行を `is_voided=1` にする（[POS](pos-tables.md) §13）。明細の行は変えない。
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

## 6-7. return_records + return_items（返品・交換記録）

### 役割
返品・交換の帳面記録。レシート画像の添付先。明細ごとの「レジでその品のバーコードを読んだか」の答えと商品の設定から、明細ごとに在庫処理を分岐（D-148、D-182）。

### return_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 返品記録ID |
| return_type | TEXT | NOT NULL | 種別。'return'（返品）/ 'exchange'（交換） |
| return_date | TEXT | NOT NULL | 返品日 |
| receipt_image_path | TEXT | NULLABLE | レシート画像のファイルパス |
| note | TEXT | NULLABLE | 備考 |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー（migration v2） |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーでの内容不一致を検出（migration v2） |
| created_at | TEXT | NOT NULL | 作成日時 |

### return_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| return_record_id | INTEGER | FK → return_records.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| direction | TEXT | NOT NULL | 'in'（戻り=在庫増）/ 'out'（渡し=在庫減） |
| quantity | INTEGER | NOT NULL | 数量 |
| register_processed | INTEGER | NOT NULL, DEFAULT 0, CHECK (0, 1) | レジでその品のバーコードを読んだか（Z004 に載る。行ごとの答え。D-182、migration v18）。1=読んだ（Z004 の取込みが在庫を動かす商品の明細は在庫を動かさず、それ以外の商品の明細はこの保存で在庫増減）、0=読んでいない（この保存で在庫増減）。画面は既定を置かずに行ごとに問い、BIZ が常に値を書くので DEFAULT 0 は使われない（列を足すのに要るだけ。[22 §27](../function-design/22-mnt-migration.md)） |

### 設計意図
- 明細ごとの読取回答と品の連動で反映元を決める（31 §12.4）。箱か紙かをboolから推定しない。
- **directionの理由**: 交換は「戻り商品（in）」と「渡し商品（out）」の2種類がある。返品はinのみ。1つのreturn_recordに対してin/outの明細が混在する

### 業務シナリオ例
```
ケース1: 通常の交換（どちらの品もレジでバーコードを読んだ。どちらも 13 桁の JAN が 1 商品だけに当たる在庫連動の商品）
  return_records: id=1, return_type="exchange"
  return_items:
    id=1, return_record_id=1, product_code="4976383262108", direction="in", quantity=1, register_processed=1  （戻り）
    id=2, return_record_id=1, product_code="4976383262207", direction="out", quantity=1, register_processed=1 （渡し）
  → どちらの明細も Z004 の取込みが在庫を動かす商品なので在庫は動かさない。帳面記録のみ
  → CSV取込み時にZ004のマイナス値で在庫が自動反映される
  → 読んだ連動品は当日の締め、非連動の明細はこの保存で動かす。

ケース2: 色交換（どちらの品もレジでバーコードを読んでいない）
  return_records: id=2, return_type="exchange"
  return_items:
    id=3, return_record_id=2, product_code="HZ-0012", direction="in", quantity=1, register_processed=0  （戻り）
    id=4, return_record_id=2, product_code="HZ-0013", direction="out", quantity=1, register_processed=0 （渡し）
  → どちらの明細も register_processed=0 なのでシステムで在庫増減
  → products.stock_quantity: HZ-0012は+1、HZ-0013は-1
  → inventory_movementsに2行挿入

ケース3: 片方だけをレジで読んだ交換（戻る品はバーコードを読み、渡す品は部門キーで打った。D-182）
  return_records: id=3, return_type="exchange"
  return_items:
    id=5, return_record_id=3, product_code="4976383262108", direction="in", quantity=1, register_processed=1  （戻り）
    id=6, return_record_id=3, product_code="HZ-0013", direction="out", quantity=1, register_processed=0 （渡し）
  → 戻りの明細は Z004 の取込みが在庫を動かす商品なので、この保存では動かさない（CSV取込みで反映）
  → 渡しの明細は register_processed=0 なのでこの保存で在庫-1。inventory_movementsに1行挿入
```

---

## 8-9. manual_sales + manual_sale_items（手動販売出庫）

### 役割
CSV取込みで拾えない販売を補完記録する。使い道は PLU 未登録の新商品の販売と、[10](../function-design/10-common-rules.md) SPEC-UNIT-D4 の店に聞いてから決める項の既定 (a) の間の長さの商品の売った分の記録。

### 【重要】利用者ヒアリング結果（2026-03-28）
利用者に「レジを打たずにお金だけもらって商品を渡すことはあるか」を確認した結果：
- 家の商品は必ずレジを打つ → レジ外販売は無い
- 2階の預かり品はレジ打たないが月末に2階に売上を渡す別会計 → システム対象外
- レジ故障時も直ったらレジ打ちする → 最終的にZ004に載る

**結論: PLU全商品登録後、レジを通さない販売は実質ゼロ。手動販売出庫を使うのは「PLU登録が間に合わなかった新商品が売れた場合」のみ。**

今は [10](../function-design/10-common-rules.md) SPEC-UNIT-D4 の店に聞いてから決める項の既定 (a)（D-119 の U5 = c）で、長さの商品の売った分も手動販売で記録する。

### manual_sales カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 手動販売ID |
| sale_date | TEXT | NOT NULL | 販売日 |
| reason | TEXT | NOT NULL | 理由。'plu_unregistered'（PLU未登録の新商品）/ 'other'（その他） |
| note | TEXT | NULLABLE | 備考（自由記述） |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー（migration v2） |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーでの内容不一致を検出（migration v2） |
| created_at | TEXT | NOT NULL | 作成日時 |

### manual_sale_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 明細ID |
| manual_sale_id | INTEGER | FK → manual_sales.id, NOT NULL | 親ヘッダ |
| product_code | TEXT | FK → products.product_code, NOT NULL | 商品コード |
| quantity | INTEGER | NOT NULL | 数量（個 or cm） |
| amount | INTEGER | NOT NULL | 金額（円） |

### 設計意図
- **sale_recordsとは別テーブルにした理由**: sale_recordsはCSV取込み経由の自動売上が大量に入る。手動販売は数が少なく、理由（reason）や備考が必要。テーブルを分けた方が各テーブルの責務が明確
- **amountを明細に持つ理由**: 手動販売時は商品マスタの売価と違う金額で売ることがある（値引き等）。実際の販売金額を記録する
- **reasonを簡素化した理由**: 利用者ヒアリング（2026-03-28）の結果、レジ外販売は実質ゼロで、当時の使うケースは「PLU未登録新商品」だった。'off_register'や'fabric_cut'は実態に合わないため削除。今の手動販売の使い道は、PLU 未登録の新商品と、[10](../function-design/10-common-rules.md) SPEC-UNIT-D4 の店に聞いてから決める項の既定 (a)（長さの商品は在庫連動の自動提案が `false` で、売った分を手動販売で記録する。店主の答えが無い間の形、D-119 の U5 = c）。reason の値（`plu_unregistered`・`other`）と既定（[62](../function-design/62-ui-manual-sale.md) UI-04-D3）はこのまま

### 二重減算問題と対策（2026-03-28 分析・確定）
**問題**: PLU登録済み商品を手動販売出庫で記録すると、CSV取込みでも在庫が減り、手動でも減る＝二重減算
**発生条件**: PLU登録済み商品を手動販売出庫の対象にした場合のみ
**対策（案1＋案3の組み合わせ）**:
- **画面の用途限定**: 説明バー「PLU登録が間に合わなかった新商品のみ。レジで打てる商品はCSV取込みで自動記録されます」
- **PLU登録済み商品の警告**: 手動販売出庫で商品を選んだとき、その商品がPLU登録済み（plu_dirty=0）なら「この商品はレジで打てます。手動販売出庫すると在庫が二重に減る可能性があります」と警告表示
- **警告は無視可能**: 利用者が「わかった上で入力したい」場合（例: 何らかの特殊事情）は警告を閉じて続行できる

---

## 10-11. disposal_records + disposal_items（廃棄・破損記録）

### 役割
販売できなくなった商品の記録。在庫から差し引き、ロス実績として記録する。

### disposal_records カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 廃棄記録ID |
| disposal_date | TEXT | NOT NULL | 廃棄日 |
| idempotency_key | TEXT | NOT NULL, 非空CHECK, UNIQUE INDEX | 再送を識別するキー（migration v2） |
| request_fingerprint | TEXT | NOT NULL, 非空CHECK | 同じキーでの内容不一致を検出（migration v2） |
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

D-143（migration v13、[22 §21](../function-design/22-mnt-migration.md)）。画面は [79](../function-design/79-ui-stock-transfer.md)、BIZ は [31](../function-design/31-biz-inventory-service.md) の `create_transfer`。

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
- **取消**: ほかの入出庫の記録と同じ取消の列（§4-5、D-163）で取り消す。取消はその記録の全部の明細の movement（減らす商品と増やす商品の両方）を無効にし、その全部の商品を求め直す。誤った振替を向きを入れ替えた振替で戻す案内（D-143 (5)）は取消に置き換えた（[79](../function-design/79-ui-stock-transfer.md) §79.6）。

### 業務シナリオ例

（説明用の合成の値）反物 A（m）から 3 m を切って、端切れ B（個）を 6 個作った。

- transfer_records: transfer_date=今日
- transfer_items: (A, out, 300)、(B, in, 6)
- inventory_movements: (A, transfer, -300, reference_type=transfer_record)、(B, transfer, +6, reference_type=transfer_record)。どちらも業務日は transfer_date、phase 0
