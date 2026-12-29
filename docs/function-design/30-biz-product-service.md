## 4. BIZ-01: 商品管理ロジック

### 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D4）の BIZ-01 の側。

- 汎用 `ProductUpdates` は `stock_quantity` を持たない（[20](20-io-product-repo.md)）。create（表の登録と商品 CSV の行を含む）は、初期数量を初期在庫の movement（`business_date` = 登録日）として同じ TX で INSERT し、[31](31-biz-inventory-service.md) の `recompute_stock` で写しを書く。

拒否理由と回復先は[共通 error の新契約](40-cmd-product.md)で型付きに渡し、DB / 数量範囲外は従来の失敗経路で TX 全体を戻す。

### 単位と原価の精度の契約（D-113、BIZ-01-D8）

[共通規則](10-common-rules.md) SPEC-UNIT-D1・D5・D10・D11 の BIZ-01 の側。単位・原価の 1/100 円・上限・商品 CSV の単位と初期在庫と原価は現行の契約。

- `stock_unit` は 10 個の code の `ProductStockUnit`（`ball` を含む。`決定（owner、D-113 J1）`）。create の検証は wire の enum のまま。update は個数の単位どうしの変更だけを許す（下の段）。`roll`・`cm` は一覧に無い（D-119・D-128。共通規則 SPEC-UNIT-D1）。
- （D-119。owner の決定 U2 = b）update で、個数の種類の単位どうしの変更だけを許す（共通規則 SPEC-UNIT-D2）。`ProductUpdateRequest` に通常 field の `stock_unit: Option<ProductStockUnit>`（omitted / null は更新しない）を足し、`ProductUpdates.stock_unit` で UPDATE する。検査は §4.4 の手順 2 で（手順 2 の今の検査〈商品名・売価・原価・部門・取引先〉の後）、値を持ち今の単位と違うとき、今の単位と新しい単位がどちらも `stock_unit_kind` = `Count` でなければ `ValidationFailed("在庫単位は個数の単位どうしでだけ変えられます")`。値が今の単位と同じなら、省くのは `stock_unit` の SET と detail_json の key `stock_unit` だけ（通常の UPDATE とログ行は §4.4 の手順 5・6 の今の契約のまま。BIZ-01-D7 の「変更した」の規則）。在庫・明細・価格は変えない（個数の単位の価格の基準数量はどれも 1）。操作ログは BIZ-01-D7 の規則で key `stock_unit` に `{"old": code, "new": code}` を書く。
- 原価は `cost_price_centi`（1/100 円、`決定（owner、D-113 J2）`。原価の lane、D-128）。create・update・revise_product_price・商品 CSV の読取りの検証は「0 以上、`99999999`（`999999.99` 円）以下」（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」）。上限を超えたら `ValidationFailed("原価が大きすぎます")`（CSV は行の error）。price_history の原価も 1/100 円。原価を書く操作ログは 2 つで全部: BIZ-01-D7 の商品修正のログと、`revise_product_price` の `product_price_revise` のログ（一括の価格改定、入庫の原価差分のダイアログ〈UI-02-D15〉、商品 CSV の直し〈§4.8.1〉から書く）。どちらも detail_json の原価の key は `cost_price_centi`、値は 1/100 円の整数（同じ key に円と 1/100 円が混ざると、後から区別できない。ログは書き換えない契約）。原価の 1/100 円は起点の列で持つ（D-119）ので、key `cost_price`（円）の記録はその DB に無く、読む側（74 §74.8）は `cost_price_centi` だけを知ればよい。
- 売価・原価・初期在庫の上限（共通規則の同じ節）: create・update・revise_product_price・商品 CSV の売価は 0 以上 `999999`（越えれば `売価が大きすぎます`）、原価は 1/100 円で 0 以上 `99999999`（`MAX_COST_PRICE_CENTI`。越えれば `原価が大きすぎます`）、create と商品 CSV の初期在庫は 0 以上 `999999999`（越えれば `在庫数が大きすぎます`。`m` の行は cm にした後の値で比べる）。CSV は読取りの行の error にする。登録は、CSV から来た行も画面から来た行と同じ検査で確かめ、越えれば `ValidationFailed` で全体を戻す。初期在庫の負は、create が `初期在庫は0以上で入力してください`、商品 CSV の行の error が `初期在庫の値が不正です: '{値}'`。
- 商品 CSV（§4.8）の任意列 `在庫単位` は、前後の空白を除いた値が 10 個の code か表示の語（`個` `枚` `本` `袋` `箱` `組` `セット` `玉` `丁` `m`）なら code に直す。空は `pcs` にする。それ以外は行の error `在庫単位が正しくありません: {値}`。一覧に無い `cm`・`巻`・`roll` の行の error には、`retired_stock_unit_hint` の直し方を添える（共通規則 SPEC-UNIT-D10）。
- `初期在庫` は、同じ行の正規化した `在庫単位` が `m` なら m の数として SPEC-UNIT-D3 の入力の規則で cm にする（`25` → 2500、`26.15` → 2615、`25.155` は行の error `初期在庫の値が不正です: '25.155'`）。それ以外の単位と空は今の整数の parse のまま。`在庫単位` が行の error の行は `初期在庫` を読まない（単位が決まらない）。Coordinator が店の事実（台帳 L-214）から決めた（2026-10-08）。`原価` の列は小数 2 桁までの円を `parse_hundredths`（`初期在庫` の m と同じ関数）で 1/100 円にする（SPEC-UNIT-D5・D10。行の error の分け方は D10）。`売価` は整数のまま。
- 在庫計数 Excel の売価・原価は税抜で、アプリの売価は税込（台帳 TD-166）。Excel から作る CSV の換算は初期投入の作業の範囲で、本契約は CSV の値をそのまま読む。

### 4.1 モジュール構成

```
src-tauri/src/
  biz/
    mod.rs
    product_service.rs  -- 商品管理の業務ロジック
```

### 4.2 create_product

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。

**関数要求**: 商品・必要な店内コード・初期在庫を同時に登録する。

**シグネチャ**:
```
fn create_product(conn: &mut DbConnection, req: ProductCreateRequest) -> Result<ProductCreateResult, BizError>
```

**ProductCreateRequest構造体**:
- jan_code: Option<String>（元JAN）
- name: String
- department_id: i64
- selling_price: i64
- cost_price_centi: i64
- tax_rate: ProductTaxRate（"10" / "8" / "0"）
- stock_unit: ProductStockUnit（10 個の code。共通規則 SPEC-UNIT-D1）
- initial_stock: i64（0なら在庫なし）
- maker_code: Option<String>
- supplier_id: Option<i64>
- idempotency_key: String（初回の送信の前に画面が用意した再送の鍵）
- confirmed_candidate_keys: Option<Vec<String>>（同じ元JAN の商品を足すとき、確かめの画面が見せた商品のキー）
- reregister: Option<String>（復元で消えた商品を入れ直すとき、その商品のキー。前の店内コードは要求に入れない。TD-1229）

**ProductCreateResult構造体**:
- product_code: String（商品のキー。画面は次の要求で送り返すだけで、描かない）
- instore_code: Option<String>（付かなければ null）

**処理ステップ**:
1. **バリデーション**
   a. name が空文字 → BizError::ValidationFailed("商品名は必須です")
   b. selling_price < 0 → BizError::ValidationFailed("売価は0以上で入力してください")
   c. cost_price_centi < 0 → BizError::ValidationFailed("原価は0以上で入力してください")
   d. tax_rate / stock_unit は wire 境界で `ProductTaxRate` / `ProductStockUnit` として型検査済み
   e. department_idの存在チェック → product_repo::find_department_by_id()。None → BizError::ValidationFailed("指定された部門が存在しません")
   f. supplier_idがSomeの場合 → 存在チェック。None → BizError::ValidationFailed("指定された取引先が存在しません")
   g. jan_codeがSomeの場合 → BIZ-01-D1 の JAN 形式検証（ASCII 数字 8/13 桁 + チェックディジット。違反は ValidationFailed）

**enum 契約化（D-061 / D-064）**: wire（CMD 境界の request/response）は tax_rate/stock_unit を generated enum で型検査する。商品 CSV の税率と単位は、BIZ が読むときに同じ enum にし、読めない値は行の error にする（§4.8、BIZ-01-D8）。

**設計判断（BIZ-01-D1、JAN 形式 validation、2026-08-11。適用の経路は D-214 で改めた）**: step 1g として jan_code が Some の場合の形式検証を追加する。適用は、登録・まとめて登録・入庫の新しい商品・商品の変更で直す JAN（§4.4）と、商品 CSV の読取り（§4.8.1）。判定は下の core validator を共有し、CSV の文だけは行の error として別に持つ。既存 DB 行は対象外。手入力の値は、trim と全角→半角の正規化を画面が済ませて送り、BIZ は再正規化しない。検証内容 = ASCII 数字 8 桁または 13 桁、かつモジュラス 10 チェックディジット整合。違反は `ValidationFailed` で、文は次の 2 つ。桁数か文字が違えば「JANコードは13桁または8桁で入力してください」、チェックディジットが違えば「JANコードのチェックディジットが一致しません。入力値を確認してください」。チェックディジット判定は BIZ の core validator（`biz::jan_code`）が行う。EAN-8 は 7 桁データ部の先頭桁（idx 0）に重み 3 を割り当てる交互配分（idx 偶数 = 3 / 奇数 = 1）で、EAN-13（idx 偶数 = 1 / 奇数 = 3）とは重み配分の偶奇が逆である。core validator（BIZ）と画面の validator（画面をつなぐ PR で書く）は同一 GS1 標準の意図的独立実装とし、両方を同じ値の test で照合する: EAN-13（valid `4901234567887` / invalid `4901234567890`、偶奇反転 mutation の kill case = `4901234567887`）、EAN-8（GS1 公表例 `96385074` / synthetic `49123456`、kill case = `49123456`）。ISBN-10 は許容しない（本は 13 桁 JAN で登録 = owner 裁定 2026-08-11）。

2. 書込みロックの下で、再送の鍵と、要求の fingerprint（入れ直しのキーも含む）を照合する。同じ要求なら保存した結果を返し、同じ鍵で別の内容なら断る。
3. **商品のキーと番号を決める。**
   - 新しい商品のキーは `uuid::Uuid::new_v4()` で作る。番号からは作らない（D-214）。
   - 復元で消えた商品の入れ直し（`reregister`）では、渡されたキーをそのまま使う。前の店内コードは、復元が保存した一覧（[71](71-mnt-backup.md) §71.7 の `restore_missing_products`）からキーで引く。そのキーの商品がもうあれば「この商品は既に登録されています。一覧を開き直してください」、一覧に無ければ「この商品は、入れ直す商品の一覧にありません。一覧を開き直してください」と断る。
   - 番号は §4.3 の `settle_number` で決める。入れ直しで JAN が無く、前の店内コードを今どの商品も使っていなければ、その番号を付け、次の番号は進めない。JAN で入れ直すときも、前の店内コードは残す（貼ってあるラベルがそのまま読める）。前の番号を別の商品が使っていれば、その番号は渡さない。JAN が無ければ新しい番号を付け、JAN があれば店内コードは空にする。

4. **productsにINSERT**
   - NewProduct構造体を構築してproduct_repo::insert_product()を呼ぶ

5. **初期在庫の記録**（initial_stock > 0 の場合のみ）
   - inventory_repo::insert_movement() を呼ぶ
   - movement_type = "receiving", quantity = initial_stock, stock_after = initial_stock
   - reference_type = None, reference_id = None（初期投入は特定の入庫記録に紐付かない）
   - note = "初期在庫投入"

6. **操作ログ記録**
   - system_repo::insert_operation_log() を呼ぶ
   - operation_type = "product_create"
   - summary = "商品を登録しました: {name}"
   - detail_json = `{"product_code": キー}`

7. 再送の鍵・fingerprint・結果を再送表に保存してCOMMIT。

8. **結果返却**
   - 再送表に同じTXで保存した商品キー・番号を返す。

**エラーハンドリング**:
- バリデーション失敗 → BizError::ValidationFailed(message)。トランザクション開始前なのでROLLBACK不要
- 商品・初期在庫・次の番号・再送結果のどれかの書込みが失敗すれば全体を戻す。確定前は印刷不可。
- DB操作失敗（INSERT等）→ RAII自動ROLLBACK → BizError::DatabaseError(DbError)

**BIZ-01-D11**: 同じ品の二重登録を避ける確認では、既存品を選んで戻れる。別の商品だと確かめたときの追加は、手順 3 で行う。

#### 表の新規登録（BIZ-01-D12、REQ-101、D-191）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。

番号の照合は [40](40-cmd-product.md) から BIZ-01 が受け、[20](20-io-product-repo.md) の完全一致で候補を返す。表の再送・未確認の照会と確認も BIZ-01 が担当し、IO で商品と再送表を読み書きする。

- [40](40-cmd-product.md) の表全体が一つの要求。新しい商品の行と、売価・原価の直しの両方が空なら断る。空または重複した行識別子を拒否。入力検査、JANの正規化後の検査、番号なし、単位、上限は単品と同じ。復元で消えた商品の入れ直しは受けない。既存品には、売価と原価の直しだけを受ける（BIZ-01-D14、§4.8.1）。
- 書込みロックを取る。再送は [再送表](../db-design/master-tables.md) で照合し、同じ内容なら商品が変わっていても元の結果を返す。次に全行を検査。元JAN別に既存の商品のキー（廃番込み）と表の行識別子をまとめ、確かめた集合と、並びによらず照合する（見せる順は商品名、キーの順とは違う）。既存があるか新規が複数なら別品の確認が必要。商品 CSV の新しい行どうしが同じ JAN のときは、画面で「取り込む」を押したことを、別の商品だという確かめにする。確認後に変わったら新候補を示して全体を戻す。
- 新規行の順で §4.2 手順3〜6を同じトランザクション内で共用する。先に同じ表で作った行だけを、照合済みの商品に加える。単品の公開関数をループしない。初期在庫は単独表の指定行だけ、入庫経由は初期在庫を指定せず、初期在庫の記録も作らない。基準日後の初期在庫の選択は D-167 (5) のまま。
- 登録表と [入庫確定](31-biz-inventory-service.md) の新しい商品も、§4.3 の `settle_number` を通る。先の行に付けた店内コードと同じ番号の JAN が後の行にあれば、その行を名指して全体を戻す。
- 結果は、行ごとの商品のキー・商品名・店内コード・販売番号（店内コード、無ければ JAN。全桁 0 と検査数字の合わない番号は null）を返す。単独表は同じ要求の再送を先に照合する。別の未確認結果があれば新規登録を止める。登録時の品名を含む結果と未確認の印を業務記録と同じトランザクションで保存し確定する。確定前に落ちれば全部が戻り、確定後に応答を失えば再起動後も結果を確認できる。表示だけで印を外さない。入庫では呼出し元が入庫・ログ・結果を一緒に確定する。途中の失敗は次の番号とログも戻す。

### 4.3 商品の番号（BIZ-01-D6、D-214）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。

商品のキー（`product_code`）は中の ID で、店の人が見る所に出さない。店の人が読む番号は、元JAN と店内コードの 2 つだけである。

**店内コードを持つのは、JAN の無い商品だけにする**（TD-1757）。同じ JAN の色違いには付けない。JAN の無い商品には、登録と同時に 1 つ付く。後から JAN を入れても、付いた店内コードは残す。

形は `24`＋付けたときの部門 2 桁＋通し番号 8 桁＋EAN-13 の検査数字。部門の桁は見た目だけで、読み返さない（TD-1163）。部門を変えても、番号は替えない。通し番号は店全体で 1 本で、次の番号を `instore_code_sequence`（[master §1](../db-design/master-tables.md)）に持つ。

番号の決まりは次の 4 か所が持ち、入口ごとの検査は書かない。

| 関数 | すること |
|---|---|
| `product_service::settle_number` | 登録・まとめて登録・入庫の新しい商品・JAN の訂正が、どれもここを通る。JAN があれば、`check_jan_is_free` を通し、同じ JAN のほかの商品（廃番も含む）が、画面の見せた商品と同じ集合のときだけ進む。違えば、今の商品を候補として返して断る（`JanCandidates`）。店内コードは付けない。JAN が無ければ、`issue` で 1 つ付ける |
| `instore_code::issue` | 通し番号を 1 つ取って進める。その番号を JAN か店内コードに持つ商品があれば、次を取る。前に読んだレジの商品が SKU か JAN に持っていても、次を取る。部門は 1〜99 で、外なら「この部門には店内コードを付けられません」。上限（99,999,999）まで使い切ったら「店内コードの番号を使い切りました。開発の担当へ連絡してください」 |
| `instore_code::check_jan_is_free` | JAN として入れる番号が、どれかの商品の店内コードなら、その商品の名前を出して断る。頭 24 で、通し番号の所が次の番号より前なら、持つ商品が無くても断り、番号なしの登録と、復元で消えた商品の一覧を案内する |
| `instore_code::is_valid_sales_number` | 読取りに使える番号か（全桁 0 を除く ASCII 数字 8 桁か 13 桁で、検査数字が合う） |

番号から商品を引くのは `lookup_product_number`（[20](20-io-product-repo.md) §2.3）の 1 つにする。JAN でも店内コードでも、その番号の商品を全部返す。

- **一度出した番号は、使い直さない**（TD-108）。次の番号は戻さず、出した番号の一覧は持たない。復元の後は、読めた番号より先へ進める（[71](71-mnt-backup.md) §71.7）。それでも重なりうる場合は、[ADR の「復元の後の番号に残る限界」](../adr/2026-12-18-square-register.md#復元の後の番号に残る限界)と、そこから指す DB の傷みの限界（71 の MNT-01-D14）にある。
- **レジに先に在る番号は、付けるときに飛ばす**。見るのは、[レジの商品の表](../db-design/register-tables.md)（32）の `seen` の SKU と JAN で、13 桁が同じ物だけ。頭が 24 というだけでは飛ばさない。結んでいない品、「レジだけに置く」の品、レジで消えた品も見る。
  - レジの状態のせいで、登録を止めない。レジにつないでいない間、まだ読み終えていない間、ネットが切れている間は、前に読めた分だけを見て付ける。付けるときに Square へ読みに行かない。例外は復元の後だけで、[ADR の SPEC-SQ-D11](../adr/2026-12-18-square-register.md) のとおり、L10 からは照合が済むまで待つ（L8 が作る）。
  - まだ読んでいない番号とは、重なりうる。どんなときかは、[37](37-biz-register-items.md) の「受け入れる穴」に在る。
  - 復元で消えた商品に、前の店内コードをそのまま戻せるかの判定（§4.2 手順 3）には、レジの番号を使わない。レジに在るのはその商品自身なので、見ると、貼ってあるラベルの番号を捨てて新しい番号を付けてしまう。だから、レジを見るのは `issue` だけにし、`product_repo::is_number_used` には足さない。
- **頭 24 の外の番号は、通し番号の所が小さいと JAN に入れられない。** 出てきたら、番号なしで登録してラベルを貼る。
- **登録の再送表と次の番号の書込み**は、`instore_code_repo::write_one_row` を通り、書けた行が 1 行でなければ失敗にする。trigger などで error なしに 0 行で終わっても書けたことにせず、呼出し側の TX 全体を戻す。
- **JAN の誤登録**は、商品の変更（§4.4）で直す（TD-1356）。赤に青の JAN を付けて登録しても、赤を直せば、青を本来の JAN で新しく登録できる。それぞれの在庫の記録は、元の商品に付いたまま動かない。

**あとで色違いにも付けるとき**: `settle_number` の「JAN があれば店内コードは付けない」を、「同じ JAN の商品がほかにあれば、新しい商品と、まだ番号の無い相手に `issue` で付ける」に替える。表・番号の形・復元・検索は変えない。`products` に「JAN があるなら店内コードは空」の CHECK を置かないのは、このためである。

### 4.4 update_product

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。

**関数要求**: 商品情報を更新する。売価/原価が変わった場合はprice_historyに記録する

**シグネチャ**:
```
fn update_product(conn: &mut DbConnection, product_code: &str, req: &ProductUpdateRequest) -> Result<ProductUpdateResult, BizError>
```

**ProductUpdateRequest構造体**: 全フィールドがOption型
- name, department_id, selling_price, cost_price_centi, tax_rate, maker_code, supplier_id
- jan_code（null は「JAN がない」）と、同じ JAN のほかの商品を見せて確かめたときの confirmed_candidate_keys（create と同じ意味）
- stock_unit（通常 field。BIZ-01-D8 の個数の単位どうしの検査）

**部分更新wire契約（PRODUCT-PATCH-D1 / REQ-102）**:

| field群 | JSON omitted | JSON null | JSON value |
|---|---|---|---|
| 通常field: `name`, `department_id`, `selling_price`, `cost_price_centi`, `tax_rate`, `stock_unit`、`confirmed_candidate_keys`（照合だけに使い、保存しない） | 更新しない | 更新しない | 値を設定する |
| clear可能field: `supplier_id`, `maker_code`, `jan_code` | 更新しない | 値をclearする | 値を設定する |

Rustでは通常fieldを `Option<T>`、clear可能fieldを `Option<Option<T>>` とし、後者はmissingとnullを区別するcustom deserializerを維持する。`ProductUpdateRequest` 全体にserde defaultを明示して、tauri-spectaがcommand入力用のgenerated `ProductUpdateRequest_Deserialize`を全property optionalとして生成できるようにする。`ProductUpdateRequest_Serialize` はcommand入力契約ではなく、frontendは `_Deserialize` を直接使う。

**処理ステップ**:
1. **トランザクション開始（BEGIN）**の後、product_repo::find_by_product_code(product_code) → existing
   - None → BizError::NotFound("商品が見つかりません")
2. バリデーション（Someのフィールドのみ。create_productと同じルール）
   - stock_unit は上の検査の後に、今の単位との個数の単位どうしの変更だけを許す（BIZ-01-D8）
   - jan_code は BIZ-01-D1 の形を確かめる
3. **番号**
   - jan_code が値を持ち、今と違えば、§4.3 の `settle_number` を通す。JAN を外した商品に店内コードがもうあれば、新しい番号は付けない
4. **価格変更チェック**
   - selling_priceまたはcost_price_centiがSomeで、既存値と異なる場合:
     - product_repo::insert_price_history() を呼ぶ
     - old_selling = existing.selling_price, new_selling = req.selling_price.unwrap_or(existing.selling_price)
     - old_cost_centi, new_cost_centiも同様
5. **productsをUPDATE**
   - ProductUpdatesを構築してproduct_repo::update_product()を呼ぶ
   - 売価が変わるときは、まだ貼ってある値札の額（`old_tag_price`）も決める。決め方は [37](37-biz-register-items.md) の SPEC-RITEM-D3 で、§4.4.1 と同じ関数を通る
6. **操作ログ記録**
   - operation_type = "product_update"
   - summary = "商品を更新しました: {変更前の商品名}"
   - detail_json = 商品のキーと、変更した field ごとの変更前後（BIZ-01-D7）
7. **COMMIT**

transaction の開始と確定のほかは `update_product_in` が行う。レジの値に合わせる処理（[37](37-biz-register-items.md) の SPEC-RITEM-D7）も、自分で開いた transaction の中でこれを呼ぶ。

**エラーハンドリング**:
- 商品が見つからない → BizError::NotFound
- バリデーション失敗 → BizError::ValidationFailed
- DB操作失敗 → ROLLBACK → BizError::DatabaseError

**設計判断（BIZ-01-D7、商品修正の操作ログの detail_json、2026-10-06）**: detail_json は JSON object で、商品のキーを `product_code` に持ち、ほかに、変更した field ごとに key を 1 つ持つ。その値は `{"old": 変更前, "new": 変更後}` とする。key は ProductUpdateRequest の field 名（`name` / `department_id` / `supplier_id` / `selling_price` / `cost_price_centi` / `tax_rate` / `maker_code` / `stock_unit` / `jan_code`）と、JAN を外して店内コードが付いたときの `instore_code`。「変更した」は、request の field が値を持ち（clear 可能 field の JSON null を含む。PRODUCT-PATCH-D1）、更新前の商品の値と違うこと。値を持っても更新前と同じ field は書かない。値の型: `name` は文字列、`maker_code`・`jan_code` は文字列か null（clear）、`instore_code` は文字列（変更前は null）、`department_id`・`selling_price`・`cost_price_centi` は整数、`supplier_id` は整数か null（clear）、`tax_rate` は DB と同じ文字列（`"10"` / `"8"` / `"0"`）、`stock_unit` は code の文字列（`"pcs"` 等）。部門・取引先は products 表が持つ ID のまま書き、名前を引かない。JSON は serde_json で組み立て、文字列を手で連結しない（商品名の `"` や `\` で壊れた JSON を作らない）。key の順序は契約にしない。画面は、この JSON をそのまま出さず、`product_code` を描かない（[40](40-cmd-product.md)）。この形より前に書かれた記録（売価・原価の片方だけが変わっても両方を持つ）は書き換えない。
- 却下 (a) 売価・原価のどちらかが変わったら両方を書く今の形を残し、他の field だけを足す: field ごとに規則が違い、読む側が key の有無で「変えた field」を判断できない。
- 却下 (b) request が値を持つ field を、変更の有無に関わらず全部書く: 変えていない値が並び、何を変えたかが読み取りにくい（owner の L3 所感 2026-09-10「更新したのに詳細情報なし」の起点は、何を変えたかが残らないこと）。
- 却下 (c) 変更後の値だけを書く: step 6 の「変更前後」と `db-design/tracking-system-tables.md` §18 の「商品修正なら変更前後のフィールド名・値」に反する。
- Revisit: ProductUpdateRequest に field を足すとき（同じ規則で detail に足す）。操作ログ画面に商品修正専用の表示（名前の解決や「旧 → 新」の整形）を作るとき。

---

### 4.4.1 revise_product_price（SPEC-PRV-D5 / REQ-105）

**関数要求**: UI-14 の行単位確定と UI-02 の入庫原価差分承諾から、売価・原価だけを安全に改定する

```rust
fn revise_product_price(
    conn: &mut DbConnection,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, BizError>
```

- `PriceRevisionInput { product_code, new_selling_price: i64, new_cost_price_centi: i64, assign_supplier_id: Option<i64> }`
- `PriceRevisionResult { product_code, changed: bool, supplier_assigned: bool }`

**処理ステップ**:

1. 商品を取得し、不存在は `BizError::NotFound` とする。`new_selling_price`（円）/ `new_cost_price_centi`（1/100 円）は 0 以上の整数だけを受け付ける
2. 売価・原価とも現値と同じなら価格改定は no-op（`changed=false`）。price_history と `product_price_revise` operation log は書かない
3. 変更がある場合は 1 transaction で、価格改定用の部分更新、price_history の old/new 4 値（`old_selling` / `new_selling` / `old_cost_centi` / `new_cost_centi`）、`system_repo::insert_operation_log(operation_type = "product_price_revise")` を書く。売価が変わるときは、`old_tag_price` も同じ部分更新で書く（[37](37-biz-register-items.md) の SPEC-RITEM-D3）
4. `assign_supplier_id` が Some の場合も、**supplier_id が NULL のときだけ**設定する。既存の非 NULL 値は上書きしない（SPEC-PRV-D6）。結果の `supplier_assigned` はこの成否を表す
5. 途中失敗は products / price_history / operation_logs の変更をまとめて rollback する

手順 1〜4 は `revise_price_in` が、呼出元の開いた transaction の中で行う。`revise_product_price` は transaction を開き、これを呼んで確定する。ほかの登録と一緒に確定する処理（§4.8.1 の売価・原価の直し）も、同じ `revise_price_in` を呼ぶ。

既存 `update_product` の全項目 request を UI-14 から流用せず、この関数が意図した価格 field と漸進的な supplier 紐付けだけを所有する。

---

### 4.5 set_discontinued

**関数要求**: 商品を廃番にするか、廃番をやめる（REQ-102）

**シグネチャ**:
```
fn set_discontinued(conn: &mut DbConnection, product_code: &str, discontinued: bool) -> Result<(), BizError>
```

**処理ステップ**:
1. product_repo::find_by_product_code(product_code) → existing
   - None → BizError::NotFound
2. 今の値と同じなら、何も書かずに成功する（操作ログも書かない）
3. **トランザクション開始**
4. product_repo::update_product() で `is_discontinued` を書く
5. system_repo::insert_operation_log(operation_type="product_discontinue")
6. **COMMIT**

反転にしない。画面が見ていた値と DB の値が違うか、同じ要求が 2 度届くと、押したのと逆になるためだ（[52](52-ui-write.md) の UI-WRITE-D7）。

---

### 4.6 search_products（BIZ層のラッパー）

**関数要求**: 検索条件をIO層に渡して商品一覧を取得する。BIZ層では追加の業務ロジックなし

**シグネチャ**:
```
fn search_products(conn: &DbConnection, query: ProductSearchQuery) -> Result<PaginatedResult<ProductWithRelations>, BizError>
```

**処理ステップ**:
1. product_repo::search_products(conn, &query) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

---

### 4.7 list_departments（BIZ層のラッパー）

**関数要求**: UI の部門選択候補として、departments 初期データを全件取得する。商品検索結果から候補を派生しない。

**シグネチャ**:
```
fn list_departments(conn: &DbConnection) -> Result<Vec<Department>, BizError>
```

**処理ステップ**:
1. product_repo::list_departments(conn) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

**設計判断**: 部門は全 21 件を返す。`search_products` の 1 ページの `items` から候補を作ると、検索条件・ページング・廃番状態で候補が欠けるため採用しない。

---

### 4.7.1 list_suppliers（BIZ層のラッパー）

**関数要求**: 取引先マスタ全件を取得する。検索結果の 1 ページや、開いている商品からは作らない。

**シグネチャ**:
```
fn list_suppliers(conn: &DbConnection) -> Result<Vec<product_repo::Supplier>, BizError>
```

**処理ステップ**:
1. product_repo::list_suppliers(conn) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

**設計判断（SPEC-PRV-D6）**: 候補の一覧は、取引先マスタの全件を正とする。新しい取引先は `create_supplier` が作る。

### 4.7.2 create_supplier（SPEC-PRV-D6 / REQ-106）

```rust
fn create_supplier(
    conn: &DbConnection,
    name: String,
    default_wholesaler_id: Option<i64>, // いつもの問屋。None は直接
) -> Result<product_repo::Supplier, BizError>
```

1. `name` を trim し、空文字は `BizError::ValidationFailed` とする
2. 渡された問屋が無ければ `BizError::NotFound` とする
3. 同じ名前があれば、いつもの問屋も含めて何も変えずに、その行を返す
4. 無ければ `product_repo::find_or_create_supplier` で、いつもの問屋と一緒に作り、操作ログ `supplier_create` を書く（§4.7.8）

### 4.7.3 list_price_history（SPEC-PRV-D9 / REQ-102）

```rust
fn list_price_history(
    conn: &DbConnection,
    product_code: String,
    limit: u32,
) -> Result<Vec<product_repo::PriceHistoryEntry>, BizError>
```

- `changed_at DESC, id DESC` で返す
- limit は既定 10・上限 100 とし、超過は 100 に丸める
- `product_code` 不存在時は読取り専用契約として空配列を返す

### 4.7.4 rename_supplier（SPEC-SUP-D3 / REQ-107）

```rust
fn rename_supplier(
    conn: &mut DbConnection,
    supplier_id: i64,
    name: String,
) -> Result<product_repo::Supplier, BizError>
```

1. `supplier_id` の取引先を取得し、不存在は `BizError::NotFound` とする
2. `name` を trim し、空文字は `BizError::ValidationFailed` とする
3. trim 後の name が現在名と同じなら既存 `Supplier` を返し、DB 更新と操作ログ記録は行わない
4. 他の取引先が同じ name を使っている場合は `BizError::ValidationFailed` とし、UI が「統合」を案内できる validation message を返す
5. 1 transaction を開始し、`product_repo::rename_supplier` で name と `updated_at` を現在日時へ更新する
6. 同じ transaction 内で `insert_operation_log(operation_type = "supplier_rename")` を呼び、取引先 ID と変更前後の名称を記録する
7. 全処理成功で commit し、更新後の `Supplier` を返す。途中失敗は rollback する

### 4.7.5 merge_partners・undo_partner_merge（SPEC-SUP-D4 / D-209 / REQ-107・108）

```rust
enum PartnerKind { Supplier, Wholesaler } // product_repo の型。wire は supplier・wholesaler

fn merge_partners(
    conn: &mut DbConnection,
    kind: PartnerKind,
    source_id: i64, // 消す側
    target_id: i64, // 残す側
) -> Result<(), BizError>

fn undo_partner_merge(conn: &mut DbConnection) -> Result<(), BizError>
```

**統合**（メーカーも問屋も同じ手順）:

1. 同じ相手どうしは `BizError::ValidationFailed` とする
2. 1 つのトランザクションの中で `product_repo::merge_partner` を呼ぶ。消す側を指す所（[master-tables](../db-design/master-tables.md) §3 の「指す所の一覧」）を全部、残す側へ付け替えてから、消す側の行を消す。どちらかの行が無ければ `BizError::NotFound`
3. 問屋で、残した側の年内の境が空なら、消す側の境を引き継ぐ。空でなければ変えない（TD-1774）
4. 同じトランザクションの中で操作ログ `partner_merge` を書く。`detail_json` には、取り消しに要るものを全部残す。消した行の値、動かした行のキー、下書きごとの付け替えた場所と統合し終わった時の版、引き継いだ境
5. 途中で失敗したら、全部を戻す

下書きは、入力中・削除済み・確定済みのどれも付け替え、付け替えた数だけ版を進める。版が進むので、開いたままの古い内容で保存して、消えた相手を書き戻すことは無い。最終保存日時は変えない。確定の再送は送信のキーで見分けるので、版が進んでも前の結果を返す（[31](31-biz-inventory-service.md) の「下書きからの確定」1）。JSON として読めない下書きは変えずに飛ばす。開くことも在庫に入れることもできないので、統合を止める理由にならない。

**取り消し**:

1. `system_repo::latest_partner_log` で、統合と取り消しを合わせていちばん新しい操作ログを 1 件読む。それが統合でなければ `BizError::ValidationFailed`。だから、2 度押しても、もっと前の統合は動かない。ほかの種類の操作ログは見ない。統合の後にメーカーや問屋を足しても替えても、取り消すのは同じ統合だ
2. 1 つのトランザクションの中で `product_repo::unmerge_partner` を呼ぶ。消えた行を、元の ID と全部の列で書き戻す。その名前がもう使われていれば `BizError::ValidationFailed` で、先に名前を直すよう促す
3. 操作ログに残した一覧のうち、次に当たるものだけを戻す
   - 商品・入庫・いつもの問屋: 今も残した側を指しているもの
   - 残した側の年内の境: 引き継いだ値のままなら、空に戻す。店が違う値に打ち直していれば残す
   - 下書き: 版が、統合し終わった時のままのもの。保存・確定・削除は必ず版を進めるので、統合した後に触った下書きは動かない
4. 同じトランザクションの中で操作ログ `partner_merge_undo` を書く。途中で失敗したら、全部を戻す

成功した統合をもう一度送ると、消す側が無いので `NotFound` になる。

### 4.7.6 list_suppliers_with_usage・set_supplier_default_wholesaler（SPEC-SUP-D8 / D-209 / REQ-107）

```rust
struct SupplierWithUsage {
    id: i64,
    name: String,
    product_count: i64,
    receiving_record_count: i64,
    default_wholesaler_id: Option<i64>, // いつもの問屋。None は直接
}

fn list_suppliers_with_usage(
    conn: &DbConnection,
) -> Result<Vec<SupplierWithUsage>, BizError>

fn set_supplier_default_wholesaler(
    conn: &DbConnection,
    supplier_id: i64,
    wholesaler_id: Option<i64>,
) -> Result<(), BizError>
```

1. `product_repo::list_suppliers_with_usage` を呼ぶ
2. IO 内部行を BIZ 所有の `SupplierWithUsage` に変換する
3. name 昇順と 0 件取引先の包含を維持して返す

問屋ごとのメーカーの数は、画面がこの一覧から数える。

`set_supplier_default_wholesaler` は、メーカーのいつもの問屋を 1 つか、直接（None）に決める。無い問屋と無いメーカーは `NotFound`。商品と、過去の入庫の問屋は変えない。今と同じ問屋なら、何も書かずに成功する。替わるときは、操作ログ `supplier_wholesaler_update` も書く（§4.7.8）。

### 4.7.7 問屋の一覧・作成・変更（D-178 / REQ-108）

```rust
fn list_wholesalers(conn: &DbConnection) -> Result<Vec<product_repo::Wholesaler>, BizError>
fn create_wholesaler(conn: &DbConnection, name: &str, year_end_cutoff: Option<&str>) -> Result<product_repo::Wholesaler, BizError>
fn update_wholesaler(conn: &DbConnection, wholesaler_id: i64, name: &str, year_end_cutoff: Option<&str>) -> Result<product_repo::Wholesaler, BizError>
```

1. 名前は trim し、空は `ValidationFailed`（「問屋名を入力してください」）。同じ名前の別の行があれば `ValidationFailed`（「同じ名前の問屋が既にあります」。SPEC-SUP-D3 と同じ検査。作成でも既存の行を返さない: 境の違う行を黙って返さないため）
2. 年内の境は trim し、空と None は境なし（NULL）。値があれば `MM-DD` の形（2 桁の数字・`-`・2 桁の数字）と、閏年でない年の暦の日（01-01〜12-31）であることを検査する。`02-29` は年で有無が変わるので拒む。外れれば `ValidationFailed`（「年内の境は 12-20 のように月と日を 2 桁ずつで入力してください（2 月 29 日は使えません）」）
3. `update_wholesaler` は不存在の ID を `NotFound`、名前も境も同じなら書かずに今の行を返す（同値 no-op）。変わるときは `product_repo::update_wholesaler` で `updated_at` と一緒に書く
4. 作ったときは操作ログ `wholesaler_create`、変わったときは `wholesaler_update` を書く（§4.7.8）。境の変更が完了済みの評価額を変えないことは [35](35-biz-stocktake-service.md) の「完了」

問屋の削除は持たない。重複は統合する（§4.7.5。[master-tables](../db-design/master-tables.md) §3a）。

### 4.7.8 足す・替えるときの操作ログ（SPEC-SUP-D9 / REQ-106・107・108）

バックアップを戻す前の確かめは、「最後の記録」の時刻を、今と戻した後で並べる（[51](51-ui-restore.md) の UI-RST-D2）。その時刻は操作ログから読む（[71](71-mnt-backup.md) §71.12）。だから、取引先を足すか替えたときも操作ログを書く。書かないと、時刻が同じに見えるのに、その変更が消える。

| `operation_type` | 書くとき | `summary` | `detail_json` の key |
|---|---|---|---|
| `supplier_create` | メーカーを新しく作った（§4.7.2） | 取引先を追加しました: 〈名〉 | `supplier_id` |
| `supplier_wholesaler_update` | いつもの問屋が替わった（§4.7.6） | 取引先の問屋を変更しました: 〈メーカーの名〉 | `supplier_id`・`old_wholesaler_id`・`new_wholesaler_id`（直接は null） |
| `wholesaler_create` | 問屋を作った（§4.7.7） | 問屋を追加しました: 〈名〉 | `wholesaler_id` |
| `wholesaler_update` | 名前か年内の境が変わった（§4.7.7） | 問屋を変更しました: 〈新しい名〉 | `wholesaler_id`・`old_name`・`new_name`・`old_year_end_cutoff`・`new_year_end_cutoff`（境なしは null） |

- 1 回の書込みに 1 行。書込みと操作ログは同じトランザクションに入れ、どちらかに失敗したら両方を戻す。改名と統合（§4.7.4・§4.7.5）と同じ形だ
- 値が変わらないときと、断ったときは書かない。もう在る名前でメーカーを足したとき、同じ問屋をもう一度選んだとき、同じ名前と境で保存したときがこれに当たる。書くと、消える変更が無いのに「最後の記録」が進む
- `wholesaler_update` は、名前だけを直したときも、境の前と後を両方残す。2 つは 1 回の保存で一緒に書くためだ
- 種類の名に `partner_merge`・`partner_merge_undo` は使わない。取り消しが、いちばん新しい統合を探すときに見る名だからだ（§4.7.5）
- 4 つの関数は `&DbConnection` を受けたまま、`unchecked_transaction` で始める。呼ぶのは DB を占有した CMD だけで、トランザクションの中からは呼ばない。中から書こうとするとエラーになり、何も書かれない

---

### 4.8 商品 CSV の読み方

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。

商品 CSV を読む `preview_product_csv`（§4.8.1）が使う、file と欄の読み方である。商品のキーと店内コードを CSV で持ち込む道は無い。CSV で足す商品にも、画面の登録と同じ決まり（§4.3）で番号が付く。

1. **file の検査**（`parse_import_file`）
   - 大きさの上限（D-054）: `file_bytes` が `constants::CSV_IMPORT_FILE_SIZE_LIMIT` を超えたら、CMD（[40](40-cmd-product.md) §5.4）で断っていても、BIZ がもう一度断る。どちらか一方に寄せない。
   - 空なら `ValidationFailed("ファイルが空です")`。この条件は BIZ-01 だけが持つ（**BIZ-01-VAL-D1**）。
2. **IO-03 の呼出し**: `io::product_csv_importer::parse_product_csv` が、文字の形と列に分ける（[26](26-io-product-csv-importer.md)）。失敗は `ImportError`。
3. **見出しの検査**
   - 必須の列は「商品名」「部門ID」「売価」「原価」「税率」。足りなければ `ImportError("必須列が不足しています: {不足列名}")`。
   - 同じ名の列があれば、列の名と両方の位置を示し、元の CSV の列を直すよう伝えて止める。名前の空の列が複数ある場合は、フィールド数が見出しと一致する行でそのどれかに値があるときだけ、各列の位置を示して止める。
4. **行の欄の読み方**（`read_main_cells`・`read_supplier_cell`）。読めない欄は、欄の順に全部の理由を行の error に入れる。
   - 商品名: 空でないこと。部門ID: 整数で、departments に在ること。
   - 売価: 0 以上の整数。空欄は null で返し、error にしない（§4.8.1）。原価: 小数 2 桁までの円（SPEC-UNIT-D10 の `原価` の行の error の分け方）。
   - 税率: `10`・`8`・`0` のいずれか。
   - 在庫単位と初期在庫: 上の「単位と原価の精度の契約」（BIZ-01-D8）。
   - 取引先ID: 空欄は無し。数でないか、店に無ければ error。
   - 任意の列（在庫単位・初期在庫・JANコード・店内コード・メーカー品番・取引先ID）が無ければ、空欄と同じに読む。

---

### 4.8.1 商品 CSV で商品を足し、選んだ商品の売価と原価だけを直す（REQ-104）

商品 CSV の各行を店の商品と並べて読み、店の人が選んだことだけを、表の登録（§4.2 の BIZ-01-D12）と同じ transaction で書く。読取りは `csv_rows::preview_product_csv`、確定は `batch::create_product_batch` が行う。この読取りを呼ぶ画面は、まだ無い。

**店の商品と並べる読取り（BIZ-01-D15）**

file と欄の読み方は §4.8 のとおり。ほかに、次の 3 つを決める。

- 売価の空欄は、0 にも error にもせず null で返す。値段は店の人が画面で決める。
- `商品コード` の列があっても、値は使わない。
- JAN は、8 桁か 13 桁の数字で、検査数字が合うものだけを受ける。店内コードは、店の商品にあるものだけを受ける。JAN の error の文は「JANコードが8桁か13桁の数字ではありません: {値}」か「JANコードの最後の桁が合いません: {値}」。外れた行は、理由と一緒に `error_rows` に入れる。

error の無い行ごとに、廃番も含む店の全商品から候補を集める。

| 行の番号の欄 | 候補 |
|---|---|
| 店内コードがある | その店内コードの商品 |
| 店内コードが無く、JAN がある | その番号を JAN か店内コードに持つ商品 |
| どちらも無い | 品名が同じか、片方の品名がもう片方の先頭にある商品 |

候補のうち、品名も同じか、店内コードが当たった商品が 1 つだけなら、その行と同じ商品として `same` に入れる。ほかは、候補の全部を `near` に入れて、同じ商品かを店の人に聞く。どちらも無い行は、新しい商品である。品名は、空白を除き、全角の英数と記号（`￥` を含む）を半角にし、英字を小文字にして比べる。

- **番号が同じでも、品名が違えば聞く**（TD-1779）。同じ JAN の色違いがあるからだ。たとえば、店に赤だけがあるときに、同じ JAN の青を書いた CSV を読むと、聞かなければ青が足されず、赤の売価が変わりうる。店内コードは 1 商品に 1 つなので、品名が違っても聞かない。
- **半角カナと濁点の合成はそろえない。** 候補が漏れても「新しい商品」と出るだけなので、店の CSV で漏れたら足す。
- **店の商品の中身は、行ではなく `shop` に 1 商品 1 回だけ入れる。** `same` と `near` は商品のキーだけを持つ。似た商品の多い CSV で行ごとに中身を入れると、応答が大きくなりすぎるためである。

**選んだ項目だけの直し（BIZ-01-D14）**

`price_changes` の 1 件は、商品のキーと、替える値の売価・原価を持つ。null の項目には触れない。直しは §4.4.1 の `revise_price_in` で書くので、価格の履歴と操作ログは、1 商品の改定と同じ形で残る。今と同じ値の直しは、何も書かず、応答にも入れない。応答の 1 件は、キー・商品名・売価と原価の前と後の値を持つ。

- **直せるのは売価と原価だけにする。** 品名・部門・在庫などの違いは、書く道を作らないので変わらない。
- **範囲の外の値、同じ商品の 2 件目、店に無い商品は断る。** 欄の名 `<キー>.price` と文を返し、新しい商品・番号・先に書いた売価も全部戻す。新しい商品の行が断られたときも、直しを戻す。文にはキーを出さず、品名で言う。同じ商品の行が CSV に 2 つあるだけでは止めない。両方で値段を変えようとしたときだけ断るので、片方を「変えない」にすれば済む。
- **見せた値と今の値は比べない。** 店の人は替えた後の値を選ぶので、読んだ後に値段が変わっていても、選んだ値になれば思ったとおりになる。選んでいない項目は送らないので、古い値で上書きしない。
- **再送と未確認の結果は、表の登録と同じ仕組みを使う**（§4.2）。直しの内容も照合値に入れ、結果に前と後の値を残す。

---

### 4.10 BizError列挙型（Phase 5 拡張）

```
enum BizError {
    ValidationFailed(String),
    ValidationFailedAt { message: String, field: String },
    NotFound(String),
    DatabaseError(DbError),
    ImportError(String),
    IdempotencyConflict(String),
    StocktakeInProgress(String),      // Phase 5 追加: BIZ-06（進行中の棚卸しが存在）
    StocktakeNotInProgress(String),   // Phase 5 追加: BIZ-06（棚卸しが完了済み）
}
```

`ValidationFailedAt` は、業務 validation をBIZ層に一本化したまま
`CmdError.field` を保持する必要がある場合に使う。CMD変換後は
`CmdError { kind: "validation", message, field: Some(field) }` となる。
field を持たない既存 validation は `ValidationFailed(String)` を維持する。

**設計判断 — UncountedItemsExist を設けない理由**: BIZ-06 の complete_stocktake は、まだ数えていない商品があると `StocktakeGuard` の `completion_blocked` を返し、商品ごとの理由 `uncounted` を持つ（[40](40-cmd-product.md)）。専用のバリアントは要らない。
