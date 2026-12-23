# テーブル定義（レジの会計）

> **設計済み・未実装**。[D-194](../adr/2026-12-18-square-register.md) の L4a（会計の芯）で空の表を足す。旧い表（`csv_imports`・`sale_records` ほか）と `inventory_movements` は変えない。
> **親文書**: [DB_DESIGN.md](../DB_DESIGN.md)
> **処理**: [34 §19.8](../function-design/34-biz-sales-service.md)

---

## 7 つの表に分ける理由

会計には、出どころの違う 3 つのものがある。レジが言ったこと、店が言ったこと、そこから求めたことだ。混ぜると、読み直しが店の訂正を消したり、求めた結果を元の値と取り違えたりする。だから表を分ける。

| まとまり | 表 | 書き換え方 |
|---|---|---|
| レジが言ったこと | `register_reads`・`register_documents` | 読んだページごとに足す。会計・支払い・返金は番号ごとに 1 行で、新しい内容に置き換える |
| 店が言ったこと | `store_answers` | 足すだけ。取り消しても行は残す |
| 求めた結果の写し | `sales`・`sale_lines`・`sale_moves`・`sale_payments` | 上の 2 つから、会計ごとに作り直す |

- 日計・月計・部門別・支払別の表は置かない。読むたびに求める（SPEC-SQ-D4）。行ごとの「もう入れた額」も持たない。
- 表・列・値の名前に、特定のレジの語を使わない（SPEC-SQ-D1）。状態は、レジの言葉をアプリの言葉に直して本文に持つ。
- レジや接続先を見分ける列は置かない。1 つの DB は 1 つの店舗にだけつなぐ（SPEC-SQ-D10）ので、いつも同じ値になるからだ。L1 が接続先の表を作るときに、番号の組へ加えるかを決め直す。まだ会計が入っていない間なら、表を作り直しても移すデータは無い。
- 7 つの表はどれも `STRICT` で作る。ふつうの表では、主キーの列に NULL が入り、整数の列に 0.5 が入るからだ。NULL を含みうる列を比べる CHECK は、`=` でなく `IS` で書く。`=` だと、NULL との比較が NULL になって通ってしまう。
- 日時の列のうち、レジから受けた値は UTC で、`2026-12-23T03:04:05.678Z` の形にそろえる。日の列は日本の日付、アプリが付ける `created_at`・`canceled_at` は [日時書式規約](../DB_DESIGN.md#日時書式規約指摘18対応) に従う。

### 原記録から作り直せない値

写しのうち次の 2 つは、作り直すと値が変わる。だから会計や行の番号が同じ間は持ち越す。限りとして、読み直しで行が消え、後で同じ番号の行が戻ると、部門は戻ったときのものになる。

| 値 | 作り直すと何が変わるか |
|---|---|
| `sale_lines.departments` | 商品を別の部門へ移した後に会計を読み直すと、過去の日の部門別が変わる |
| `sales.first_read_no` | 数える前に読めていた売上が、数えた後に読んだことになり、もう一度数え直しになる |

`register_documents` の `settled_at` と `rival_body` も、レジからもう一度読んで得られるとは限らない。復元のときにどう引き継ぐかは SPEC-SQ-D11 と L8 が決める。

---

## 26. register_reads（読取りの記録）

### 役割
レジを読んだことを、始まり・ページの保存・読み終わりの順に、1 本の番号で残す。番号は増える一方で、使い回さない。会計が「数える前に読めていたか」を、時計を使わずに見分けるために使う。

### register_reads カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| no | INTEGER | PK AUTOINCREMENT | 読取りの番号 |
| step | TEXT | NOT NULL, CHECK(step IN ('start','page','end')) | 始まり・ページの保存・読み終わり |
| run_no | INTEGER | FK → register_reads.no, NULLABLE | どの読取りか。始まりの行の番号。始まりの行だけ NULL（CHECK）。始まりの行を指すことは、書く側が同じ transaction で確かめる |
| after_check | INTEGER | NULLABLE | 始めたときの、最後の「未送信の確かめ」の番号。確かめの表は棚卸しの側が L6 で作るので、外部キーは付けない |
| mark | TEXT | NULLABLE | どこまで読めたかの印。読み終わりの行だけが持つ（CHECK）。中身は adapter だけが読む |
| unreadable | TEXT | NULLABLE | その読取りで読めないと分かった期間の一覧（JSON）。読み終わりの行だけが持つ（CHECK）。無ければ空の一覧 |
| created_at | TEXT | NOT NULL | 書いた日時 |

- 索引: `run_no` は、読み終わりの行だけで一意（部分一意索引）。1 回の読取りを二度終わらせない。

### 設計意図
- **番号をページごとに進める理由**: 1 回の読取りに 1 つの番号だと、数え始めた後に届いた次のページの会計まで「数える前に読めていた」ことになる。
- **印を別の設定に置かない理由**: 読み終わりの行と同じ行に置けば、印だけが進むことが無い。最後に読み終えた行の `mark` が、次に読み始める所になる。

---

## 27. register_documents（レジから読んだ記録）

### 役割
会計・支払い・返金の 1 件ずつを、アプリの型に直した形で 7 年残す（SPEC-SQ-D12）。

### register_documents カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| kind | TEXT | PK の 1 つ目, CHECK(kind IN ('sale','payment','refund')) | 会計・支払い・返金 |
| external_id | TEXT | PK の 2 つ目 | レジの番号。読み直しても変わらない |
| sale_id | TEXT | NULLABLE, INDEX | 支払い・返金が指す会計の番号。会計の行では NULL。相手がまだ届いていないことがあるので、外部キーは付けない |
| version | INTEGER | NULLABLE | レジ側の版。無いことがある |
| updated_at | TEXT | NOT NULL | レジ側の更新日時 |
| body | TEXT | NOT NULL | 反映している内容（JSON）。形は [34 §19.8](../function-design/34-biz-sales-service.md) の `DocumentBody` |
| rival_body | TEXT | NULLABLE | 新旧が決まらない、もう片方の内容。決まれば NULL に戻す |
| rival_version | INTEGER | NULLABLE | `rival_body` の版。`rival_body` が NULL なら NULL（CHECK） |
| rival_updated_at | TEXT | NULLABLE | `rival_body` の更新日時。`rival_body` と一緒に NULL になる（CHECK） |
| settled_at | TEXT | NULLABLE | 支払いと返金だけ（CHECK）。成立と読んだうちで一番早い更新日時 |

- 索引: `(kind, external_id)`（`rival_body` が NULL でない行だけ）。期間の集計と日の幅のたびに、決まらない記録を拾う。

### 設計意図
- **応答をそのまま残さない理由**: レジを替えて接続部を外した日に読めなくなる。客の情報も一緒に残りうる。
- **`settled_at` を持つ理由**: レジに、成立した日時の欄があるとは限らない。更新日時は後からも動くので、読み直すたびに、返金や取消の会計の受取の日がずれてしまう。
- **もう片方の版と更新日時を持つ理由**: もっと新しい成立した内容が届いたときに、もう片方を消してよいかを比べるため。
- **本文に後から足す項目**: 税、商品の版、レシートの番号は、値の付き方が分かる L4b で足す。項目は足すだけにし、名前を変えるときは移し替えの処理を書く。

---

## 28. sales（完了した会計）

### 役割
完了した会計 1 件を 1 行で持つ。未完了と取消の会計は行を作らない。返品や交換の会計も、それぞれ別の 1 行になる。

### sales カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| sale_id | TEXT | PK | 会計の番号 |
| completed_at | TEXT | NOT NULL | 完了の日時 |
| completed_on | TEXT | NOT NULL, INDEX | 記録した日。完了の日時を日本の日付にしたもの |
| device_first_on | TEXT | NULLABLE | オフラインの支払いに付いた端末の日のうち、一番早い日。反映した内容（`body`）から取る。無ければ NULL |
| device_last_on | TEXT | NULLABLE | 同じく一番遅い日。`device_first_on` と一緒に NULL になる（CHECK） |
| device_unknown | INTEGER | NOT NULL, CHECK(0 か 1) | 端末の時刻が無いオフラインの支払いがあれば 1 |
| late_entry | INTEGER | NOT NULL, CHECK(0 か 1) | 紙から後で打った印があれば 1 |
| first_read_no | INTEGER | NOT NULL, FK → register_reads.no | 完了した会計として初めて保存したページの番号 |

- 索引: `device_first_on`（NULL でない行だけ）。端末の日が、記録した日より前の月に入る会計を拾う。

---

## 29. sale_lines（会計の行）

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
| departments | TEXT | NOT NULL | 品ごとの、その品に初めて決まったときの部門（JSON。`{"品のコード": 部門の id}`）。足すだけで、書き換えない。集計にどの行の部門を使うかは SPEC-REG-D3 が決める |
| stock_quantity | INTEGER | NULLABLE, CHECK(stock_quantity > 0) | 個か cm に直した数量。店の答えがあれば、その数の絶対値。品が 1 つに決まらないか、直せなければ NULL |
| outcome | TEXT | NOT NULL, CHECK(outcome IN ('moves','no_stock','ask')) | 行の結論。在庫が動く・動かない・まだ決まらない |
| ask_reason | TEXT | NULLABLE, CHECK（下の 5 つ） | 決まらない理由。`outcome` が `ask` のときだけ持つ（CHECK） |

- 索引: `(original_sale_id, original_line_id)`、`outcome`（`ask` の行だけ）。
- `ask_reason` は `unknown_item`（商品が分からない）・`quantity_mismatch`（数量か単位が合わない）・`quantity_too_large`（1 行の上限を超える）・`original_undecided`（元の行がまだ無いか、品が決まっていない）・`over_returned`（売った数を超える返品）。

### 設計意図
- **当時の商品名・JAN・元の数量の文字を持たない理由**: `register_documents.body` にある。集計と在庫には使わないので、写しを増やさない。
- **`outcome` を保存する理由**: 未決の一覧と棚卸しが毎回引く。求め直せば同じ値になる。

---

## 30. sale_moves（行が動かした品と数）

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

## 31. sale_payments（お金の受け払い）

### 役割
成立した受取と返金を 1 件ずつ持つ。日計と支払別は、この表の和になる。

### sale_payments カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| kind | TEXT | PK の 1 つ目, CHECK(kind IN ('payment','refund','unlisted')) | 受取・返金・まだ支払いの記録が届いていない受取 |
| external_id | TEXT | PK の 2 つ目 | 支払いか返金の番号。`unlisted` では会計の番号 |
| sale_id | TEXT | NULLABLE, INDEX | 会計の番号。返金は会計より先に届くので、外部キーは付けない |
| settled_on | TEXT | NOT NULL, INDEX | 入れる日（日本の日付）。完了した会計の受取は記録した日。取消の会計の受取と返金は `register_documents.settled_at` の日 |
| method | TEXT | NULLABLE, CHECK(method IN ('cash','card','voucher','other')) | 支払方法。NULL は不明 |
| method_name | TEXT | NULLABLE | `other` のときだけ、レジの言う名前（CHECK） |
| amount_yen | INTEGER | NOT NULL, CHECK(amount_yen <> 0) | 額。受取は正、返金は負（CHECK） |

- 0 円の支払いの行は作らない。支払いの行が無い同額の交換と、同じ結果になる。

---

## 32. store_answers（店の答え）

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
- 会計や行への外部キーは付けない。写しを作り直す間も、元の行が届く前も、答えを残すため。

### 設計意図
- **上書きしない理由**: 青への付替えだけを取り消したら、その前の答えに戻る（X40）。同じ相手に効いている答えが 2 つ以上あれば、`id` が一番大きいものを使う。
- **足していない列**: 根拠の種類（控え・記憶など）は、店に選んでもらう言葉が決まる L5 で足す。
