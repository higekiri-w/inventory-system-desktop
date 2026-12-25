# テーブル定義（マスタ）

> [D-194](../adr/2026-12-18-square-register.md)。商品キー、番号の予約と重複防止を残す。販売単位との対応と比較済みの値を項目ごとに保存する。

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D4・D8・D9）の商品の側。

- products の写しの列: `stock_recheck INTEGER NOT NULL DEFAULT 0`（0/1 の CHECK。要再確認なら 1）、`stock_range_low INTEGER NULL`・`stock_range_high INTEGER NULL`（`stock_recheck=1` なら両方 NOT NULL で low ≤ high、0 なら両方 NULL。table の CHECK）。`stock_quantity` と合わせて、BIZ の求め直しの関数だけが書く（[tracking](tracking-system-tables.md) の同名の契約）。
- `stock_quantity` は記録から求め直した写しで、既存の行の更新は求め直しの関数だけを通す（`update_stock_quantity` の呼出し元はこの関数 1 つ）。新しい商品の INSERT の初期数量は、同じ TX で作る初期在庫の movement から求め直した値と等しい。

## 単位と原価の精度の契約

[共通規則](../function-design/10-common-rules.md) SPEC-UNIT-D1・D5 の DB の側。単位と原価の列は起点のスキーマ（[22](../function-design/22-mnt-migration.md) §3.3）にある。

- `products.stock_unit` の CHECK は 10 個の code（`pcs` `sheet` `hon` `bag` `box` `kumi` `set` `ball` `cho` `m`）。既定値は `pcs`。`ball` を含める（`決定（owner、D-113 J1）`、2026-10-08、TD-195）。
- 原価の列は 1/100 円の整数（D-113。`決定（owner、D-113 J2）`、2026-10-08、TD-195）。対象は次の 6 列で全部:

| 表 | 列 | 意味 |
|---|---|---|
| products | cost_price_centi | 原価（1/100 円、価格の基準数量あたり） |
| receiving_items | cost_price_centi | 入庫時点の原価（同） |
| disposal_items | cost_price_centi | 廃棄時点の原価（同） |
| stocktake_items | valuation_cost_price_centi | 確定時の評価原価（同） |
| price_history | old_cost_centi | 変更前の原価（同） |
| price_history | new_cost_centi | 変更後の原価（同） |

- 売価（`selling_price`・`price_history.old_selling` / `new_selling`）・`stocktakes.total_cost`（円）は円の整数のまま。
- 数量の列（`stock_quantity`・明細の `quantity`・`inventory_movements.quantity` 等）は整数のまま（SPEC-UNIT-D2。長さは 1 cm）。

---

> **親文書**: [DB_DESIGN.md](../DB_DESIGN.md)

---

### 商品の表の再送（D-191）

単独表は既存の `product_create_requests` に表全体で1件。売価と原価の直しだけの要求も1件。単品と異なる版識別子を付けた fingerprint（`batch-v1:` と SHA-256 の十六進表現）で結果形式を区別する。行順・行ID・全商品項目・初期在庫・確認集合・売価と原価の直しを固定順の構造化データで照合し、集合だけを整列する。同じキーで別の種別や違う内容なら、結果の復号前に拒否する。結果は登録時の品名・全行の最終割当・既存品の変更・警告・売価と原価の直しの前と後の値。単独表の確定と同時に未確認の印を付ける（TD-1453）。追加列 `batch_unconfirmed` は未確認だけ整数1、それ以外は NULL。1を一意にする部分索引で未確認を最大1件にする。確認してもキー・照合値・結果は消さない。入庫経由は [入庫の確定結果](transaction-tables.md) が照合先で、単品や表単独の再送記録は作らない。

## 1. products（商品マスタ）

### 役割
システムの中心テーブル。全ての操作（入庫、廃棄、振替、棚卸し）がこのテーブルの商品を参照する。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| product_code | TEXT | PK | 保存後は不変。新規の通常品は元JAN、共有群の新規行とJAN無し品は店内コード。 |
| jan_code | TEXT | NULLABLE, INDEX | 任意・非一意の元JAN。現在の候補をまとめる。 |
| instore_code | TEXT | NULLABLE, UNIQUE（非NULL行） | DB CHECKは先頭`24`、長さ13、ASCII数字のみ。検査数字はBIZが検証する。 |
| name | TEXT | NOT NULL | 商品名（例: ハマナカ アミアミ極太 col.42） |
| department_id | INTEGER | FK → departments.id, NOT NULL | 所属部門 |
| supplier_id | INTEGER | FK → suppliers.id, NULLABLE | 主な取引先（任意） |
| selling_price | INTEGER | NOT NULL | 売価（税込、円）。価格の基準数量あたり（下記の設計意図） |
| cost_price_centi | INTEGER | NOT NULL | 原価（1/100 円、税抜。売価は税込）。価格の基準数量あたり（下記の設計意図）。精度と税の区分は共通規則 SPEC-UNIT-D5（D-128） |
| tax_rate | TEXT | NOT NULL, DEFAULT '10' | 消費税率。'10' / '8' / '0'（非課税） |
| maker_code | TEXT | NULLABLE | メーカー品番（例: H180-005-42）。JAN無しでもメーカー品番だけある場合あり |
| stock_quantity | INTEGER | NOT NULL, DEFAULT 0 | 在庫数（個 or 枚 or cm。長さの商品〈`m`〉は cm の整数） |
| stock_unit | TEXT | NOT NULL, DEFAULT 'pcs' | 数量単位。10 個の code（CHECK。上の「単位と原価の精度の契約」） |
| is_discontinued | BOOLEAN | NOT NULL, DEFAULT 0 | 廃番フラグ。1=廃番 |
| created_at | TEXT | NOT NULL | 作成日時（ISO 8601） |
| updated_at | TEXT | NOT NULL | 更新日時（ISO 8601） |

### 設計意図
- 不変キーを全履歴のFKに使い、販売番号は店内コード、なければ元JAN（30 §4.3）。
- **jan_codeにINDEXを張る理由**: バーコードの番号でproductsを検索する。INDEXがないと4000件のフルスキャンになる
- **jan_codeがNULLABLEな理由**: ボタンのように品番もJANもない商品がある
- **JANの無い商品の規模（店主回答、2026-03）**: 主に生地とヘア雑貨で、全体の約2割
- **jan_codeのUNIQUE制約をつけない理由**: 同じJANを複数商品が共有するケースがある（グループコード）。UNIQUE制約をつけると登録できなくなる
- **jan_code の形式 validation を DB に置かない理由（2026-08-11、JAN 専用欄正規化 change）**: JAN-8/13 + チェックディジット検証は手入力 create 経路の BIZ 保存時（BIZ-01-D1）と、商品 CSV の取込みの preview と commit（BIZ-01-D10、2026-10-27、D-140）が所有し、DB CHECK は追加しない。経路ごとに直し方の文が違い、画面が出せるのは BIZ の error だけだからだ。UNIQUE を付けない既存判断も不変。
- **selling_price / cost_price_centi をINTEGERにした理由**: 浮動小数点の丸め誤差を避ける。売価は円の整数、原価はばらした商品の 1 個の原価を小数第 2 位まで持つので 1/100 円の整数（共通規則 SPEC-UNIT-D5）
- **価格の基準数量（2026-09-25、[35 §20.5a](../function-design/35-biz-stocktake-service.md#205a-評価額の計算価格の基準数量と店の丸め) SPEC-STK-VAL-D1）**: selling_price / cost_price_centi は、在庫数量で「価格の基準数量」ぶんに対する価格である。基準数量は stock_unit で決まり、個数の 9 単位 = 1（1 個あたり）、`m` = 100（1 m あたり。[共通規則](../function-design/10-common-rules.md) SPEC-UNIT-D4）。反物などの長さ商品は在庫を cm で持ち、価格は値札・仕入れ伝票と同じ 1 m あたりで登録する（店は残り・仕入れ・値札をすべて m で扱う。レジでも数量 1 = 1 m で打てる、未運用）。基準数量の列は持たない（理由・不採用案・見直す条件は 35 §20.5a）。棚卸しの評価額、入庫の原価小計、廃棄のロス原価はこの基準数量で割る（共通規則 SPEC-UNIT-D6）。棚卸し記録詳細のロス原価も BIZ が同じ基準数量で割る（[35](../function-design/35-biz-stocktake-service.md) §20.5a）
- **stock_quantityを商品テーブルに持つ理由**: 毎回inventory_movementsを集計するより、現在の在庫数をここにキャッシュしておく方が画面表示が速い。写しの 4 項目（`stock_quantity`・要再確認の印・範囲）が記録から求め直した値と合っているかは整合性チェックで突合する（D-118）

### 他の案と不採用理由
- **INTEGER連番IDをPKにする案**: リレーションのJOINは速くなるが、多くの表が参照するため毎回ID↔コード変換が必要。4000商品規模ではTEXT PKでも問題ないため不採用
- **在庫数をinventory_movementsからの集計のみで管理する案**: 正確だが、商品一覧画面で4000件の在庫数を表示するたびに全変動履歴をSUMするのはパフォーマンスが不安。キャッシュ＋定期的な整合性チェックの方が現実的
- **jan_codeをPKにする案（初期設計）**: グループコード商品の存在が判明したため不採用。同じJANで複数商品を管理できない

### 困りそうなケース
- 元JANの訂正は30 §4.3の元JAN訂正（Coordinator案）を参照。
- **布の管理パターンが複数ある**: 反物（m管理。在庫は cm の整数）、カット生地（枚管理）、パッチワーク（枚管理）、セール品（不定期）。stock_unitの'pcs'が「個」にも「枚」にも使える設計。反物はstock_unit='m'

### 布の管理5パターンとDB上の扱い

| パターン | JAN | メーカー品番 | product_code | stock_unit | 在庫の意味 |
|---------|-----|-----------|-------------|-----------|----------|
| 反物 | 無し | あり/なし | 店内コード | m | 残り何 m（在庫は cm の整数） |
| 2mカット生地 | 無し | 無し | 店内コード | pcs | 何枚 |
| パッチワーク（セット仕入れ） | あり（使ってない） | あり/なし | 単独は元JAN、共有は店内コード | pcs | 何枚 |
| 定番ファスナー（オーダーサイズ） | グループコード | あり | 店内コード | pcs | 何本 |
| セール品 | あり/なし | あり/なし | 元JANまたは店内コード | pcs | 何個 |

### 業務シナリオ例
```
入庫: ハマナカ アミアミ極太 col.42を12個入庫
→ products.stock_quantity: 5 → 17（+12）
→ products.updated_at: 更新

売価変更: 594円 → 648円
→ products.selling_price: 648
→ price_historyに変更前後を記録

廃番特価: 商品Xを正規売価594円→特価300円に値下げ
→ products.selling_price: 300
→ price_historyに594→300を記録
→ 全部売れたらis_discontinued=1
```

### 廃番特価の対応方針（2026-03-29 利用者ヒアリングで確定）

**背景**: 廃番特価品は約150品。全色値下げが大半、指定色値下げは少数。

**方針**: 新しい仕組みは不要。products.selling_price を特価に変える。元の正規売価は price_history に残る。指定の色だけを値下げするときは、色ごとの品（店内コード）の売価を変える。

---

### 店内コードの予約（D-188）

在庫DBの採番表には店全体の次の仲間番号、仲間ごとの次の枝番、予約した（仲間番号、枝番）と発行先の不変キー・発行済み13桁を持つ。組と13桁はそれぞれ一意。廃番・事前予約を含めて残す。登録の再送表は idempotency_key を主キーに要求の fingerprint と確定結果を保持する。書込みと衝突検査は30 §4.2–3、受入は§4.9。控えにはこれらの表も入る。復元後に使える割当は71 §71.7で照合する。表の名前は、店全体の次の仲間番号が `instore_code_sequence`（1 行）、仲間ごとの次の枝番が `instore_code_groups`、予約が `instore_code_reservations`、登録の再送表が `product_create_requests`。

番号入りCSV の準備の対応は、`instore_code_csv_lines` に持つ。CSV の内容と元行から、その行の準備が使った予約への結び付きで、列は次の 3 つだ。

| 列 | 型 | 制約 | 意味 |
|---|---|---|---|
| `csv_content_hash` | TEXT | NOT NULL、主キーの 1 つ目 | 元の CSV の内容hash（SHA-256）の全桁 |
| `csv_line_no` | INTEGER | NOT NULL、主キーの 2 つ目 | 元の CSV の行番号（元行） |
| `instore_code` | TEXT | NOT NULL、`instore_code_reservations(instore_code)` を外部キーで指す | その行の準備が使った予約の店内コード |

1 つの予約には、対応が何行も付く。内容の違う CSV（訂正版）や別の元行が、同じ予約を使い直すからだ。同じ内容の同じ元行には 1 行だけで、対応が指している予約は消せない。読み書きは 30 §4.8 の BIZ-01-D13、復元が引き継ぐ対応は 71 §71.7 手順 6a の 5。

## 1a. product_jan_aliases（前の JAN の別名、proposed・未実装、D-122）

### 役割

商品の JAN を直したときに、前の JAN のバーコードが付いた現物が店にあると答えた商品について、前の JAN をその商品の別名として持つ（owner の決定、repo 外の回答台帳 TD-284・TD-286。D-122）。売上は販売単位の ID で追い、別名からは引かない。別名を残すかは、ほかの用途と合わせて L3 で決める（[Square の ADR](../adr/2026-12-18-square-register.md) の D2）。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---|---|---|---|
| old_jan | TEXT | PRIMARY KEY, CHECK(old_jan <> '') | 前の JAN。直す前の `products.jan_code` の文字列をそのまま持つ（数に変えない。照合は `products.jan_code` と同じ文字列の一致） |
| product_code | TEXT | NOT NULL, REFERENCES products(product_code) | 別名でたどる先の商品 |
| created_at | TEXT | NOT NULL | 別名を書いた日時（日時書式規約） |

1 つの前の JAN は 1 つの商品だけを指す（PRIMARY KEY）。1 つの商品は複数の別名を持てる（JAN を 2 回直したとき）。

### 不変条件と trigger

**どの商品も持たない JAN だけが別名になれる**（D-122 (3)）。DB の trigger で両方向を縛る（経路ごとの消去を書かない）:

| trigger | 契機 | 処理 |
|---|---|---|
| `product_jan_aliases_yield_on_insert` | `AFTER INSERT ON products`（`NEW.jan_code IS NOT NULL`） | `DELETE FROM product_jan_aliases WHERE old_jan = NEW.jan_code` |
| `product_jan_aliases_yield_on_update` | `AFTER UPDATE OF jan_code ON products`（`NEW.jan_code IS NOT NULL`） | 同じ |
| `product_jan_aliases_reject_held` | `BEFORE INSERT ON product_jan_aliases`（`products` にその JAN を持つ行がある） | `RAISE(ABORT, 'jan_alias_held_by_product')` |

- 商品がその JAN を持った時点で別名は消える（商品フォームの新規、商品 CSV の新規・上書き、将来の経路、test の fixture のどれでも）。消えた別名は戻らない（その後にその商品が JAN を手放しても、前の別名は生き返らない）。
- 別名の行は書き換えない（repo に更新の関数を置かない。消すのは上の trigger だけ）。別名の UPDATE は DB では拒まない（trigger は INSERT だけを縛る）。別名を更新する経路を足すときは、同じ不変条件の `BEFORE UPDATE` の拒否の trigger を同じ形で足す。商品は物理削除しない（INV-8）ので、`product_code` の参照は切れない。
- 書く経路は BIZ-01 の商品 CSV の上書き（[30](../function-design/30-biz-product-service.md) BIZ-01-D9）だけ。読む経路は BIZ-01 の preview の warning（30 BIZ-01-D9 の「preview の warning」）と commit の判定表の J5（30 §4.9.2）だけ（問いの判定は `products.jan_code` だけを読み、別名を読まない）。

### migration（D-122、runtime の lane）

表と 3 つの trigger を作る migration を 1 本足す（番号はその lane が決める。店に配る版を決める前なら起点に足す。[22 §3.3](../function-design/22-mnt-migration.md)）。`products` を作り直す migration は、作り直しの前に `product_jan_aliases_reject_held` を消し、作り直しの後に 3 つの trigger を作り直す（`DROP TABLE products` は `products` の 2 つの trigger を消し、残った別名の表の側の trigger が `products` を参照するため `ALTER TABLE products_new RENAME TO products` が失敗する）。

### 設計意図

- **商品の側に別の表を置く理由**: 別名は前の JAN から商品へたどる規則で、商品の今の値とは別に持つ。
- **trigger で消す理由**: 消す処理を JAN を書く経路ごとに書く形は、経路の挙げ漏れで古い別名が生き返る（同じ round 2 の指摘）。商品の JAN の書込みは全て `products` の INSERT / UPDATE を通るので、表の trigger 1 か所で全ての経路を覆う。

---

## 2. departments（部門マスタ）

### 役割
商品の現在の所属を管理する。発番時は departments.id を2桁で表示する（1〜20はレジの部門キー、21はノンリンク）。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 部門ID |
| name | TEXT | NOT NULL, UNIQUE | 部門名（例: 毛糸、ヘア雑貨） |
| created_at | TEXT | NOT NULL | 作成日時 |

### 初期データ（全21部門、C-1/C-3 2026-03-29 確定）

部門の数や割当を今後変える可能性を owner は否定していない（owner回答2026-09-19）。

| id | name | JAN無し商品 | 備考 |
|----|------|-----------|------|
| 1 | その他小物 | あり | |
| 2 | ヘア雑貨 | あり | |
| 3 | 毛糸 | 基本JAN有り | 特売品は廃番特価フローで対応 |
| 4 | 手芸等材料 | あり | |
| 5 | 他化粧品 | JAN有り | |
| 6 | バッグ | あり | |
| 7 | エプロン | あり | |
| 8 | 布 | あり | 反物(m)/カット生地(枚)/パッチワーク(枚) |
| 9 | 糸 | なし | |
| 10 | ゴム | あり | |
| 11 | 食品 | 扱いなし | 在庫管理対象外 |
| 12 | 宅急便 | - | 在庫管理対象外。サービス取次（ヤマト/佐川）。システムでは追跡しない |
| 13 | トワニー | JAN有り | |
| 14 | 雑貨 | あり | |
| 15 | 帽子 | なし | |
| 16 | ビューティ関連 | なし | |
| 17 | 本 | 13 桁 JAN（EAN-13/ISBN-13）有り | ISBN-10 非対応（owner 裁定 2026-08-11。元JANの無い本には店内コード） |
| 18 | ボタン | あり | 中分類でレジ打ち |
| 19 | ファスナー | あり | グループコード商品含む |
| 20 | 針 | ほぼJAN有り | 単品JAN発行可能 |
| 21 | ノンリンク | 使ってない | |

---

## 3. suppliers（取引先マスタ）

### 役割
メーカー/ブランド（値上げ連絡の主体）の名前をマスタ管理する（SPEC-PRV-D1）。owner 語彙ではこれを「取引先」と呼ぶ。入力揺れ防止のためにテーブル化し、商品登録・入庫記録・一括価格改定で候補となる。問屋は別の表 `wholesalers`（§3a）に持つ（[D-178](../decision-log.md)）。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 取引先ID |
| name | TEXT | NOT NULL, UNIQUE | 取引先名（例: ハマナカ、取引先B） |
| created_at | TEXT | NOT NULL | 作成日時 |
| updated_at | TEXT | NULLABLE | 最終改名日時 |
| default_wholesaler_id | INTEGER | FK → wholesalers.id, NULLABLE | いつもの問屋（NULL = 直接。D-209） |

### 設計意図
- **持つのは名前といつもの問屋だけ**: 住所・電話番号等は発注システムの領域（スコープ外）。在庫管理システムでは値上げ連絡の主体となるメーカー/ブランドの識別だけが必要
- **漸進補完（SPEC-PRV-D1 / SPEC-PRV-D6）**: 約 80 社を事前一括投入せず、UI-01b / UI-14 から必要なメーカー/ブランドを追加する。`products.supplier_id` は NULL 可のまま、UI-14 で取引先を指定して行確定したときに未設定の商品だけへ漸進的に設定し、既存値は上書きしない
- **問屋は `suppliers` に入れない**: 値上げ連絡の絞り込み主体はメーカー/ブランドで、問屋は入庫の 1 回ごとに決まる（1 つのメーカーの品を別の問屋から仕入れることがある）。`suppliers` に種別カラムを足さず、問屋は `wholesalers`（§3a）と `receiving_records.wholesaler_id` で持つ（D-178。D-075 (6) を改めた）。`default_wholesaler_id` は、ふだんの問屋を 1 つ覚えておくだけで、入庫の問屋は入庫ごとに決まる。本システムは発注を扱わない
- **名称変更（SPEC-SUP-D3 / D5）**: UI-15 の改名は `name` を更新し、実際に名称が変わったときだけ `updated_at` を現在日時へ更新する。同値 no-op では更新しない。新規作成時は NULL を許容し、改名前の値として扱う
- **重複のまとめ（SPEC-SUP-D4・D-209）**: メーカーも問屋も、下の「指す所の一覧」を 1 つのトランザクションで残す側へ付け替えてから、消す側の行を DELETE する。相手だけの削除は設けない

  | 指す所 | メーカー（suppliers） | 問屋（wholesalers） |
  |---|---|---|
  | 商品 | `products.supplier_id` | — |
  | 入庫（取り消した入庫を含む） | `receiving_records.supplier_id` | `receiving_records.wholesaler_id` |
  | メーカーのいつもの問屋 | — | `suppliers.default_wholesaler_id` |
  | 下書きの JSON（`receiving_drafts.payload`。外部キーは無い） | 伝票と、新しい商品の行の `supplier_id` | 伝票の `wholesaler_id` |

  相手を指す列か JSON の項目を足すときは、この一覧と `product_repo` の一覧にも足す。列を忘れると、まとめが外部キーのエラーで止まり、何も変わらない

### 困りそうなケース
- **一回きりの仕入れ先**: 「その他」レコードを1件入れておき、入庫記録の備考に詳細を書く
- **別の相手を誤ってまとめた場合**: いちばん新しいまとめだけは取り消せる。戻るのは、消えた行と、まとめが動かした所のうち、その後で触っていないものだけ（[30](../function-design/30-biz-product-service.md) §4.7.5）

---

## 3a. wholesalers（問屋マスタ、D-178）

### 役割
納品書を出す仕入先（問屋）の名前と、年末の評価で使う「年内の境」を持つ。入庫の 1 回ごとに問屋を選び（`receiving_records.wholesaler_id`、[transaction](transaction-tables.md) §4-5）、境より後に届いた入庫では年内に払うか翌年に払うかを聞き（D-204）、棚卸しの完了が「翌年」の分を評価額から外す（[ADR SPEC-STK-CNT-D6](../adr/2026-10-16-stocktake-count-placement.md) の「翌年の分」）。登録・修正は [30](../function-design/30-biz-product-service.md) §4.7.7（REQ-108）。

### カラム定義

| カラム名 | 型 | 制約 | 説明 |
|---------|---|----|------|
| id | INTEGER | PK AUTOINCREMENT | 問屋ID |
| name | TEXT | NOT NULL, UNIQUE | 問屋名 |
| year_end_cutoff | TEXT | NULLABLE, CHECK（NULL か `MM-DD` の形） | 年内の境（届いた日の月日がこの日までなら年内。後なら年内か翌年かを聞く〈D-204〉。NULL = 境なし） |
| created_at | TEXT | NOT NULL | 作成日時 |
| updated_at | TEXT | NULLABLE | 名前か締め日を直に変えた日時。まとめと取り消しでは変えない |

### 設計意図
- **境は月日 1 つ**: 画面の 4 つの選び方を、この 1 列で持つ。「20日」は `12-20`、「月末」は `12-31`、「12月分は翌年」（発注の月の分を翌月に請求する問屋）は `11-30`、「締め日なし」（現金・前払い）は NULL。`12-31` と NULL で翌年の分は変わらないが、読み直したときに見分けられ、まとめたときに月末締めの問屋が別の境を引き継がない（D-209）。締めの種類の型は持たない。境は基準日の年の月日として読む（ADR D6）
- **形と暦の検査**: DB の CHECK は形（長さ 5、`[0-1][0-9]-[0-3][0-9]`）だけを見る。暦の日（01-01〜12-31。`02-29` は年で有無が変わるので拒む）は BIZ-01 が検査する（[30](../function-design/30-biz-product-service.md) §4.7.7）
- **名前**: trim・空の拒否・重複の拒否は `suppliers` の改名（SPEC-SUP-D3）と同じ検査。削除は持たない（数が少ない。誤って作った問屋は入庫で選ばなければ評価に効かない）
- **まとめたときの境（D-209、owner の決定 TD-1774）**: 残した側の境が NULL なら、消えた側の境を引き継ぐ。NULL でなければ、残した側のまま
- **境の変更・まとめと完了済みの棚卸し**: 完了済みの評価額と明細の `next_year_quantity` は変わらない。記録の詳細の参考の差は今の境で求め直す（[65](../function-design/65-inventory-record-traceability.md)）
