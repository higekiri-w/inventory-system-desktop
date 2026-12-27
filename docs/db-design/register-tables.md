# テーブル定義（レジの会計と商品）

> [D-194](../adr/2026-12-18-square-register.md) の L4a（会計の芯。26〜31）と L3a（商品を送る芯。32・33）。[起点の SQL](../function-design/22-mnt-migration.md) が空の表を作る。会計の表は L10 まで空のままで、商品の表に書く関数もまだどこからも呼ばない。どちらも `inventory_movements` に触れない。
> **親文書**: [DB_DESIGN.md](../DB_DESIGN.md)
> **処理**: [34](../function-design/34-biz-sales-service.md)

---

## 6 つの表に分ける理由

会計には、出どころの違う 3 つのものがある。レジが言ったこと、店が言ったこと、そこから求めたことだ。混ぜると、読み直しが店の訂正を消したり、求めた結果を元の値と取り違えたりする。だから表を分ける。

| まとまり | 表 | 書き換え方 |
|---|---|---|
| レジが言ったこと | `register_documents` | 会計・支払い・返金は番号ごとに 1 行で、新しい内容に置き換える |
| 店が言ったこと | `store_answers` | 足すだけ。取り消しても行は残す |
| 求めた結果の写し | `sales`・`sale_lines`・`sale_moves`・`sale_payments` | 上の 2 つから、会計ごとに作り直す |

- 日計・月計・部門別・支払別の表は置かない。読むたびに求める（SPEC-SQ-D4）。行ごとの「もう入れた額」も持たない。
- 読み終えた印、読めなかった期間、最後に成功した読取りを始めた時の PC の時刻（`read_at`）は、[app_settings](tracking-system-tables.md) の 1 つの key `register_last_read` に置く。中身は `[印, [[始まり, 終わり], …], read_at]` の JSON で、始まりが分からなければ null。時刻は日本時間（[28](../function-design/28-io-square-sales.md) の SPEC-SQR-D6）。読んだ記録と同じ transaction で書くので、印だけが進むことは無い。設定の更新からは書けない（[38 §38.3](../function-design/38-biz-system-service.md)）。
- 表・列・値の名前に、特定のレジの語を使わない（SPEC-SQ-D1）。状態は、レジの言葉をアプリの言葉に直して本文に持つ。
- レジや接続先を見分ける列は置かない。1 つの DB は 1 つの店舗にだけつなぐ（SPEC-SQ-D10）ので、いつも同じ値になるからだ。つないだ店舗は app_settings の `register_link` に 1 つだけ持つ（[45](../function-design/45-cmd-register-link.md) の SPEC-LINK-D3）。
- 6 つの表はどれも `STRICT` で作る。ふつうの表では、主キーの列に NULL が入り、整数の列に 0.5 が入るからだ。NULL を含みうる列を比べる CHECK は、`=` でなく `IS` で書く。`=` だと、NULL との比較が NULL になって通ってしまう。
- 日時の列のうち、レジから受けた値は UTC で、`2026-12-23T03:04:05.678000000Z` の形（小数 9 桁）にそろえる。日の列は日本の日付、アプリが付ける `created_at`・`canceled_at` は [日時書式規約](../DB_DESIGN.md#日時書式規約指摘18対応) に従う。

### 原記録から作り直せない値

| 値 | 作り直すと何が変わるか | 保ち方 |
|---|---|---|
| `sale_lines.department_id` | 商品を別の部門へ移した後に会計を読み直すと、過去の日の部門別が変わる | 行の番号と品が同じ間は持ち越す |
| `sales.no` | 数える前に読めていた売上が、数えた後に読んだことになり、もう一度数え直しになる | `sales` の行を消さずに書き直す |

---

## 26. register_documents（レジから読んだ記録）

### 役割
会計・支払い・返金の 1 件ずつを、アプリの型に直した形で 7 年残す（SPEC-SQ-D12）。

### register_documents カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| kind | TEXT | PK の 1 つ目, CHECK(kind IN ('sale','payment','refund')) | 会計・支払い・返金 |
| external_id | TEXT | PK の 2 つ目 | レジの番号。読み直しても変わらない |
| sale_id | TEXT | NULLABLE, INDEX | 支払い・返金が指す会計の番号。会計の行では NULL（CHECK）。相手がまだ届いていないことがあるので、外部キーは付けない |
| version | INTEGER | NULLABLE | レジ側の版。無いことがある |
| updated_at | TEXT | NOT NULL | レジ側の更新日時 |
| body | TEXT | NOT NULL | 内容（JSON）。形は [34](../function-design/34-biz-sales-service.md) の `DocumentBody` |

### 設計意図
- **応答をそのまま残さない理由**: レジを替えて接続部を外した日に読めなくなる。客の情報も一緒に残りうる。
- **本文に後から足す項目**: 税、商品の版、レシートの番号、返金が付いた元の支払いの番号は、使う画面が決まる L7 で足す。欄を足して読み終えた印を消せば、読み直しで前の会計にも入る。項目は足すだけにし、名前を変えるときは移し替えの処理を書く。

---

## 27. sales（完了した会計）

### 役割
完了した会計 1 件を 1 行で持つ。未完了と取消の会計は行を作らない。返品や交換の会計も、それぞれ別の 1 行になる。完了は未完了に戻らない（SPEC-REG-D1）ので、一度できた行は消えない。

### sales カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| no | INTEGER | PK AUTOINCREMENT | 初めて完了で保存した順の番号。増える一方で使い回さず、読み直しでは変えない。会計が「数える前に読めていたか」を、時計を使わずに見分けるために使う |
| sale_id | TEXT | NOT NULL, UNIQUE | 会計の番号 |
| completed_on | TEXT | NOT NULL, INDEX | 記録した日。完了の日時を日本の日付にしたもの |
| day_tentative | INTEGER | NOT NULL, CHECK(0 か 1) | SPEC-REG-D5 の「日が仮」なら 1 |
| device_on | TEXT | NULLABLE | オフラインの支払いに付いた端末の日。2 つ以上あれば一番早い日。無ければ NULL。`day_tentative` が 0 なら NULL（CHECK） |
| late_entry | INTEGER | NOT NULL, CHECK(0 か 1) | 紙から後で打った印があれば 1 |

- 索引: `device_on`（NULL でない行だけ）。端末の日が、記録した日より前の月に入る会計を拾う。

---

## 28. sale_lines（会計の行）

### 役割
渡した行と戻った行を 1 行ずつ持つ。品が分からない行も、額と一緒に入る。

### sale_lines カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| sale_id | TEXT | PK の 1 つ目, FK → sales.sale_id | 会計 |
| line_id | TEXT | PK の 2 つ目 | 会計の中で一意な、行の番号 |
| direction | TEXT | NOT NULL, CHECK(direction IN ('handed_over','returned')) | 渡した行・戻った行 |
| original_sale_id | TEXT | NULLABLE, 渡した行では NULL（CHECK） | 戻った行の、元の会計。まだ届いていないことがあるので、外部キーは付けない |
| original_line_id | TEXT | NULLABLE, 渡した行では NULL（CHECK） | 戻った行の、元の行。金額だけの返金では NULL |
| amount_yen | INTEGER | NOT NULL, CHECK(amount_yen >= 0) | 割引の後、税込の額。向きは `direction` が持つ |
| discount_yen | INTEGER | NOT NULL, CHECK(discount_yen >= 0) | 割引の額 |
| product_code | TEXT | FK → products.product_code, NULLABLE | 額と数量を集計する品。決まらなければ NULL |
| department_id | INTEGER | FK → departments.id, NULLABLE | `product_code` に決まったときの部門。品と一緒に NULL になる（CHECK） |
| stock_quantity | INTEGER | NULLABLE, CHECK(stock_quantity > 0) | 個か cm に直した数量。店の答えがあれば、その数の絶対値。品が 1 つに決まらないか、直せなければ NULL |
| outcome | TEXT | NOT NULL, CHECK(outcome IN ('moves','no_stock','ask')) | 行の結論。在庫が動く・動かない・まだ決まらない |
| ask_reason | TEXT | NULLABLE, CHECK（下の 4 つ） | 決まらない理由。`outcome` が `ask` のときだけ持つ（CHECK） |

- 索引: `(original_sale_id, original_line_id)`、`outcome`（`ask` の行だけ）。
- `ask_reason` は `unknown_item`（商品が分からない）・`quantity_mismatch`（数量か単位が合わない）・`quantity_too_large`（1 行の上限を超える）・`original_undecided`（元の行がまだ無いか、品が決まっていない）。

### 設計意図
- **当時の商品名・JAN・元の数量の文字を持たない理由**: `register_documents.body` にある。集計と在庫には使わないので、写しを増やさない。
- **`outcome` を保存する理由**: 未決の一覧と棚卸しが毎回引く。求め直せば同じ値になる。

---

## 29. sale_moves（行が動かした品と数）

### 役割
1 つの行が動かした品と数。ふつうは 1 件で、在庫が動かない行と未決の行は 0 件、差額だけを打って品を入れ替えた行は 2 件になる。

### sale_moves カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| sale_id | TEXT | PK の 1 つ目 | 会計。`line_id` と組で FK → sale_lines |
| line_id | TEXT | PK の 2 つ目 | 行 |
| position | INTEGER | PK の 3 つ目, CHECK(position IN (0,1)) | 何件目か |
| product_code | TEXT | FK → products.product_code, NOT NULL, INDEX | 動いた品 |
| delta | INTEGER | NOT NULL, CHECK(delta <> 0) | 増減。渡したら負、戻ったら正（INV-1 の在庫の見方）。個か cm |

L4a では在庫の計算がこの表を読まない。`inventory_movements` に寄せるか、並べて読むかは L6 で決める。

---

## 30. sale_payments（お金の受け払い）

### 役割
成立した受取と返金を 1 件ずつ持つ。日計と支払別は、この表の和になる。

### sale_payments カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| kind | TEXT | PK の 1 つ目, CHECK(kind IN ('payment','refund','unlisted')) | 受取・返金・まだ支払いの記録が届いていない受取 |
| external_id | TEXT | PK の 2 つ目 | 支払いか返金の番号。`unlisted` では会計の番号 |
| sale_id | TEXT | NULLABLE, INDEX | 会計の番号。返金は会計より先に届くので、外部キーは付けない |
| paid_on | TEXT | NOT NULL, INDEX | 受け払いの日（日本の日付）。決め方は SPEC-REG-D6 の 2 で、会計の日と一緒に動かす前の日 |
| method | TEXT | NULLABLE, CHECK(method IN ('cash','card','voucher','other')) | 支払方法。NULL は不明 |
| method_name | TEXT | NULLABLE | `other` のときだけ、レジの言う名前（CHECK） |
| amount_yen | INTEGER | NOT NULL, CHECK(amount_yen <> 0) | 額。受取は正、返金は負（CHECK） |

- 0 円の支払いの行は作らない。支払いの行が無い同額の交換と、同じ結果になる。

---

## 31. store_answers（店の答え）

### 役割
店が会計の行や売れた日を直した記録。行への答えと、会計への日の答えを同じ表に持つ。

### store_answers カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 答えた順 |
| sale_id | TEXT | NOT NULL | 会計の番号 |
| line_id | TEXT | NULLABLE | 行の番号。NULL なら会計への日の答え |
| moves | TEXT | NULLABLE | 行への答え。動いた品と数の一覧（JSON、0〜2 件）。0 件は「在庫は動かない」 |
| moved_on | TEXT | NULLABLE | 日の答え。実際に売れた日 |
| created_at | TEXT | NOT NULL | 答えた日時 |
| canceled_at | TEXT | NULLABLE | 取り消した日時。NULL なら効いている |

- CHECK: 行への答えは `moves` だけ、日の答えは `moved_on` だけを持つ。
- 索引: `(sale_id, line_id, id)`、`moved_on`（NULL でない行だけ）。
- 会計や行への外部キーは付けない。写しを作り直す間も、答えを残すため。

### 設計意図
- **上書きしない理由**: 青への付替えだけを取り消したら、その前の答えに戻る（X40）。同じ相手に効いている答えが 2 つ以上あれば、`id` が一番大きいものを使う。
- **足していない列**: 根拠の種類（控え・記憶など）は、店に選んでもらう言葉が決まる L5 で足す。

---

## 32. register_items（レジの商品と、店の商品の対応）

> [D-194](../adr/2026-12-18-square-register.md) の L3a。処理は [37](../function-design/37-biz-register-items.md) にある。

### 役割
レジで売る 1 つの品（色ごとの販売単位）を 1 行で持つ。店の商品との対応、レジで最後に見た値、前に一致した値、店が答えるまでの候補を残す。

### register_items カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| external_id | TEXT | PK | レジの、色ごとの番号。会計の行が指す番号と同じ |
| product_code | TEXT | NULLABLE, FK → products.product_code | 結んだ店の商品。NULL なら、まだ結んでいない |
| mark | TEXT | NULLABLE | アプリが新しく作ったときに付けた印（`product_code`） |
| seen | TEXT | NOT NULL | レジで最後に見た値（JSON、37 の `ItemValues`）。中の `sku` と `jan` は、店内コードを付けるときにも読む（[30](../function-design/30-biz-product-service.md) §4.3） |
| base | TEXT | NOT NULL, DEFAULT '{}' | 前に両方が同じだった値。項目ごとの JSON で、無い項目は、一致した値が無い。`null` は「空で一致した」なので、無いことと分けて読む |
| candidates | TEXT | NOT NULL, DEFAULT '[]' | 同じ物かもしれない店の商品（JSON、`product_code` の一覧）。足すだけで、値を直しても消さない。使うのは、`product_code` が NULL で、`register_only` と `gone` が 0 の間だけ（37 の SPEC-RITEM-D4） |
| register_only | INTEGER | NOT NULL, DEFAULT 0, CHECK(0 か 1) | 店が「レジだけに置く」と決めるか、商品から外せば 1。商品に結ぶと 0 に戻る。`product_code` があれば 0（CHECK） |
| gone | INTEGER | NOT NULL, DEFAULT 0, CHECK(0 か 1) | レジで消えたことを読めれば 1。検索に出ないだけでは 1 にしない |
| remake | INTEGER | NOT NULL, DEFAULT 0, CHECK(0 か 1) | 消えた品に、店が「もう一度送る」と答えれば 1。`gone` が 0 なら 0（CHECK）。0 の間は、その商品を作り直さない |

- 一意の索引: `product_code`（NULL でなく、`gone` が 0 の行だけ）。1 つの商品を、レジの今の 2 つの品に結ばない。
- `product_code` は、一度会計で使った番号では変えない。消えた品の行も残す。過去の会計が、売ったときの商品にたどれるようにするためだ。
- 32 と 33 が商品を指すので、レジと結んだ商品と、送った商品は消せない。初期投入で入れた商品をまとめて消す取り消しができるのは、レジにつなぐ前だけだ（[手順書](../initial-load-runbook.md)）。

---

## 33. register_sends（返事を待つ送信と、止まった送信）

### 役割
商品 1 つにつき、送っている途中か、人が見るまで止めてある送信を 1 行だけ持つ。これから送る物は、ここに書かない。商品の値と `register_items` の違いから、いつでも求められるからだ。レジで消えた品のことは、32 が持つ。

### register_sends カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| product_code | TEXT | PK, FK → products.product_code | 商品 |
| send_key | TEXT | NOT NULL, UNIQUE | その送信を識別するキー（UUID）。送り直しでも変えない |
| external_id | TEXT | NULLABLE | 直す相手の番号。新しく作るなら NULL |
| expected | TEXT | NULLABLE | 直す前に見ていた値（JSON）。新しく作るなら NULL（CHECK） |
| body | TEXT | NOT NULL | 送る値の全部（JSON）。新しく作る送信は、この中身で送り直す。`refused` で止まった送信は、今送る値と比べて、まだ止めておくかを決める |
| sent_at | TEXT | NOT NULL | 初めて試した日時（UTC） |
| tries | INTEGER | NOT NULL, DEFAULT 1, CHECK(1 以上) | 送り始めた回数。新しく作る送信の 2 回目からを見分けるために使う |
| tried_order | INTEGER | NOT NULL, UNIQUE | 最後に試した順。送る物を選ぶたびに、この表で一番大きい数より 1 大きくする（空の表なら 1）。返事を待つ行は、小さいほうから試す。時刻でなく数で持つので、PC の時計が戻っても順が狂わない |
| stopped | TEXT | NULLABLE, CHECK(stopped IN ('refused','unknown')) | 止めた理由。NULL なら返事を待っている |

- 2 つの表も `STRICT` で作る。
- **どこまで読んだか**は、[app_settings](tracking-system-tables.md) の key `register_items_read` に置く。商品と会計では読み方も進み方も違うので、`register_last_read` とは分ける。設定の更新からは書けない。
