## 28. IO: Square の会計を読む（D-194 の L4b）

Square の注文・支払い・返金を読み、[会計の芯](34-biz-sales-service.md)が受ける型に直す。入口を切り替える L10 まで、時計も画面も動かさない（SPEC-SQ-D14）。外の決まりは [Square の ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D4・D5・D8・D9 にある。

### 置き場所

```
src-tauri/src/io/square_sales/
  mod.rs        -- 読む範囲、ページ送り、指す先の注文、読み終えた印
  translate.rs  -- 1 件ずつの訳と、端末でしか確かめられない決めごと（SPEC-SQR-D5）
src-tauri/src/biz/register_sales_sync.rs   -- 1 回分を読んで保存する（SPEC-SQR-D6）
src-tauri/src/cmd/register_sales_cmd.rs    -- 時計と、その場で読む command（SPEC-SQR-D7）
```

`io/square_sales` は通信をしない。鍵・版の header・再試行・店舗の確かめは [45](45-cmd-register-link.md) が持ち、呼ぶ側が関数として渡す。だから、試験では合成の Square を渡せる。要求の型は 45 の `square_api::Request` を使い、自分では持たない。

### 型と関数

```rust
pub(crate) struct Shop<'a> {
    pub location: &'a str,
    pub start: DateTime<Utc>, // これより前の会計は無いとみなす時刻（SPEC-SQR-D1）
    pub today: NaiveDate,     // この回の読み始めの日。読めない日の幅（SPEC-SQR-D4）だけに使う
}
pub(crate) struct Reading {
    pub docs: Vec<RegisterDocument>,
    pub mark: String,                                       // 読み終えた印。中身はこの module だけが読む
    pub unreadable: Vec<(Option<NaiveDate>, NaiveDate)>,    // 読めない記録がある日。芯の DaySpan には、呼ぶ側が直す
}
pub(crate) struct BadReply; // 応答が、知っている形でない。中身を持たない

pub(crate) fn read_new<E: From<BadReply>>(call: &mut dyn FnMut(&Request) -> Result<Value, E>, shop: &Shop, mark: Option<&str>) -> Result<Reading, E>;
pub(crate) fn read_older<E: From<BadReply>>(call: &mut dyn FnMut(&Request) -> Result<Value, E>, shop: &Shop, mark: &str) -> Result<Option<Reading>, E>; // 古い範囲が無ければ None
```

`call` が 1 度でも失敗すれば、その回は何も返さない。通信の失敗と店の案内は、呼ぶ側が L1 の error で決める。

### SPEC-SQR-D1 読む範囲と、読み終えた印

どの記録も「更新時刻が、ある時刻から先のもの」を読む。この 1 つの読み方で、次の 4 つを一緒に受ける。

| 起きること | 受けられる理由 |
|---|---|
| 更新時刻が同じ行がある | 境の時刻を含めて読み、続きが無くなるまで全ページをたどる。同じ記録を 2 度読んでも、芯が番号で置き換える |
| 返品の注文が、遅れて検索に出る（1 時間後の例がある） | 毎回、前に読み終えた所の 7 日前から読み直す。それより遅れたものは `read_older` が拾う |
| 現金の返金で、元の支払いの更新時刻が動かない | 返金の一覧を、支払いとは別に読む |
| オフラインの会計が、後から届く | 注文も支払いも、つないだ後の時刻で作られる。端末の時刻では絞らない（値の無い支払いが外れるため） |

**`read_new`**: 注文、支払い、返金の順に読む。先に注文を読むので、読んでいる間に済んだ会計は「支払いは在るが、完了した注文が無い」形になり、SPEC-SQR-D2 で注文を足せる。

| 種類 | 読み方 | 1 ページ |
|---|---|---|
| 注文 | `POST /v2/orders/search`。`location_ids` は 1 つ、`date_time_filter.updated_at.start_at`、並びは `UPDATED_AT` の `ASC` | 500 |
| 支払い | `GET /v2/payments`。`location_id`、`begin_time` は `start`、`updated_at_begin_time`、`sort_field=UPDATED_AT`、`sort_order=ASC` | 100 |
| 返金 | `GET /v2/refunds`。支払いと同じ | 100 |

- `location_id` と `begin_time` は必ず付ける。店舗を省くと、支払いは主な店舗だけ、返金は全部の店舗になる。`begin_time` を省くと、作ってから 1 年以内のものだけになる。
- `start` は、呼ぶ側の code に置く定数で、2026-12-01 の日本時間 0 時。店が Square に替えると決めた月の初めで（TD-1560）、店の会計は全部これより後になる。店に聞かず、設定も持たない。PC の今日や、つないだ日から始めると、つなぐ前に Square で受けた会計が抜ける。
- 応答の行に店舗の番号が在って、頼んだ店舗と違えば、応答を開く所（`opened`）の 1 か所で、印を進める前に除く。3 種類の一覧にも、番号でのまとめ読み（SPEC-SQR-D2）にも効く。残すと、よその店の額が自店の日計に入り、印もよその店の時刻で進む（45 §45.4 の 2）。番号の欄が無いか空の行は除かない。注文は読めない記録にし（SPEC-SQR-D4）、支払いと返金はそのまま渡す。番号が文字でなければ、自店の行か分からないので、応答の全体を `BadReply` にする。
- `start` より前に閉じた注文（`closed_at` で見る）は渡さない。境は、注文を作った日でなく、売り上げが成立した日に置く。始める前の保留を後から会計した分も、商品と在庫に入る。
- 応答は、読めたと言える形だけを通す。欄は「無い」か「決まった形」のどちらかで、`null` を「無い」と読まない。行の中の欄も同じに読む（SPEC-SQR-D3）。
  - 一覧の欄が無くても 0 件と読むのは、中身が何も無い応答（`{}`）だけ。ほかの欄だけが在るか、`errors` が在れば、`BadReply` にする。0 件と読むと、返金の抜けた額が、読めた数字として出る。
  - 続きの印（`cursor`）は、欄が無いか空の文字なら最後のページ、空でない文字なら続きが在る。`null` と、文字でない物は `BadReply` にする。これも最後のページと読むと、次のページの返金が抜ける。空の文字は、公式の文書が、支払いと返金の一覧で「空なら最後」と書く形。失敗にすると、その形で終わる間、会計が 1 件も入らない。途中のページで空の文字が返れば残りが抜けるが、公式の説明に反し、起きた記録も無い。
  - sandbox では、注文・支払い・返金のどれも、0 件のとき `{}` だけが返った（2026-12-26）。注文の検索の最後のページには、`cursor` の欄が無かった（2026-10-07・12-18）。支払いと返金の最後のページにも、`cursor` の欄が無かった（2026-12-28）。商品の検索（`/v2/catalog/search-catalog-items`）の最後のページでは、空の文字だった（2026-10-07）。
- 始まりは、種類ごとに、前に読んだ一番新しい更新時刻の 7 日前。前が無ければ `start`。PC の時計は使わない。
- 印に入れる更新時刻は、一覧で受け取った値だけを使う。前より新しいときだけ進める。

**`read_older`**: 同じ読み方で、7 日分の古い範囲を 1 つ読む。始めは、3 つの印のうち一番新しいものの 7 日前から、さらに 7 日さかのぼる。次は、前に調べた範囲の先頭からさかのぼり、`start` に着けば初めに戻る。種類ごとの印は動かさない。一番古い印から始めると、更新の少ない種類の間に、どちらの関数も読まない範囲ができる（合成の試しで見つけた）。

**印**は、次の 5 つを持つ JSON の文字。芯が、記録と同じ transaction で保存する。読めない印は、無いものとして `start` から読み直す。二重にはならないので、店に聞かない。

`orders`・`payments`・`refunds`（一番新しい更新時刻）、`older`（調べた古い範囲の先頭。無ければ null）、`skipped`（SPEC-SQR-D4）

期間を区切って保存することはしない。PC を長く閉じていても、読むのは普段と同じ 1 回になる。途中で止まれば同じ所から読み直す。

### SPEC-SQR-D2 指す先の注文

支払いと返金が指す注文と、戻りの行が指す元の注文のうち、この回に完了した内容で受け取っていないものを、`POST /v2/orders/batch-retrieve`（1 回に 100 件まで）で読む。`location_id` を付ける。支払いと返金の分を先に読み、増えた注文も含めて、元の注文を 1 度だけ足す。それ以上はたどらない。

返金の直後は、返品の注文がまだ検索に出ないことがある。会計の直後は、検索に未完了の注文だけが出ていることがある。どちらも番号で読めばその場で入る見込みで、そうなれば、閉店の前の返品と会計も、その日の商品別に出る。ただし、検索に出る前に番号でまとめて読めるかは、確かめ切れていない。2026-12-26 の試しでは、返金を送ってから約 2 秒で番号で読めたが、直後の検索にも出ていた。番号で読んでも無い注文は、無いまま渡す。公式の文書では、無い番号は応答から省かれるだけで、`errors` は付かない。だから、この応答も D1 と同じ決まりで開く。芯は、返金の額だけを先に引き、注文が届いた回に商品を結ぶ。

ほかの記録は番号で読み直さない。支払いの付いていない未完了の注文と、処理中の返金は、変われば更新時刻が動くので、次の `read_new` に入る。

### SPEC-SQR-D3 訳

下の表に無い欄は読まない。客の番号・名・連絡先の欄は、型に持たせない。商品を選ばない販売の行（商品の番号が無い行）だけは、レジで打ったメモを名として 7 年残す。ほかの行の `note` は読まない。メモが無いと、後で見ても額しか分からないからだ。メモに客の名が書いてあれば、それも残る（owner の決定、TD-1927）。

表の「無いとき」は、応答に欄ごと無いことを指す。一覧を開いた後（SPEC-SQR-D1）、訳に使う欄が在って、`null` か、決まった形でなければ、その 1 件を読めない記録にする（SPEC-SQR-D4）。返品の一覧の `null` を空と読むと、200 円を受け取った交換が、500 円の売上になる。sandbox の応答で見た欄は、無いときはどれも欄ごと無く、null は 1 つも無かった（2026-12-26）。

**注文 → 会計（`SaleBody`）**

| 芯の欄 | Square の欄 | 無いとき |
|---|---|---|
| `external_id` | `id` | 応答の全体を `BadReply` にする |
| `version` | `version` | `None`。版のある内容より古いとみなす決まりは芯にある |
| `updated_at` | `updated_at` | 読めない記録（SPEC-SQR-D4） |
| `state` | `COMPLETED` → `Completed`、`CANCELED` → `Canceled`、`OPEN`・`DRAFT` → `Open` | 読めない記録。知らない言葉も同じ |
| `completed_at` | `closed_at`（`Completed` のときだけ） | 完了なのに無ければ、読めない記録 |
| `late_entry` | 紙から打った印（SPEC-SQR-D5） | 印の付け方が決まるまで、いつも `false` |
| `lines` | `line_items` と `returns[].return_line_items` | 空 |

**行（`LineBody`）**

| 芯の欄 | 渡した行（`line_items`） | 戻った行（`returns[].return_line_items`） | 無いとき |
|---|---|---|---|
| `line_id` | `uid` | `[returns[].uid, 行の uid]` の JSON の文字。どの返品のどの行かに戻せる | 読めない記録。同じ会計で重なったときも同じ |
| `direction` | `HandedOver` | `Returned` | — |
| `original` | `None` | 会計は `returns[].source_order_id`、行は `source_line_item_uid` | どちらも無ければ `None`。会計だけで渡すのは `CUSTOM_AMOUNT` の行だけ。ほかの片方だけの参照は、読めない記録 |
| `item_id` | `catalog_object_id` | 同じ | `None`（金額だけ） |
| `name` | 商品の番号が在れば、`name` と `variation_name` を空白でつなぐ。無ければ `note`、それも無ければ `name` | `name` と `variation_name` を空白でつなぐ | 空の文字 |
| `jan` | 注文の行に JAN の欄は無いので、いつも `None` | 同じ | — |
| `quantity` | `quantity` の文字のまま | 同じ | 読めない記録 |
| `unit` | `quantity_unit.measurement_unit`（SPEC-SQR-D5） | 同じ | `Count` |
| `amount_yen` | `total_money`（割引の後の税込） | 同じ | 読めない記録 |
| `discount_yen` | `total_discount_money` | 同じ | 0 |

**支払い（`PaymentBody`）と返金（`RefundBody`）**

| 芯の欄 | 支払い | 返金 | 無いとき |
|---|---|---|---|
| `external_id`・`updated_at` | `id`・`updated_at` | 同じ | 注文と同じ |
| `version` | いつも `None`（番号の順に並ぶ版が無い） | 同じ | — |
| `state` | `COMPLETED` → `Settled`、`APPROVED`・`PENDING` → `Pending`、`CANCELED`・`FAILED` → `Failed` | `COMPLETED` → `Settled`、`PENDING` → `Pending`、`REJECTED`・`FAILED` → `Failed` | 読めない記録 |
| `created_at` | `created_at` | 同じ | 読めない記録 |
| `sale_id` | `order_id` | `order_id`（返品の注文を指す） | 支払いは読めない記録、返金は `None` |
| `amount_yen` | `total_money`（レジで受け取った総額。`amount_money` はチップを含まない） | `amount_money` | 読めない記録 |
| `method` | `source_type` と、`external_details.type` か `wallet_details.brand`（SPEC-SQR-D5） | `destination_type` と `destination_details.external_details.type`。支払いと同じ関数 | `None`（不明） |
| `offline`・`device_at` | `is_offline_payment`・`offline_payment_details.client_created_at`（SPEC-SQR-D5） | — | `false`・`None` |

円でない額、負の額、読めない日時、店舗の番号が無いか空の注文も、読めない記録にする。芯は形の壊れた記録が 1 件でもあれば全部を断るので、芯が断る形を、ここで 1 件ずつ外しておく。

注文の番号が無い支払いをそのまま渡すと、支払いの額と、注文の「まだ届いていない受取」とで二重に入る。だから読めない記録にする。前に番号があった支払いなら、前の内容が残る。

戻った行のうち、金額だけの返金とみなすのは、`item_type` が `CUSTOM_AMOUNT` の行だけにする。品の返品で、元の会計と元の行の番号が片方だけなら、その注文を読めない記録にする。そのまま渡すと、店が訂正した後の品でなく、レジで打った品が戻る。どちらも無く、商品の番号も無い品の返品も、読めない記録にする。そのまま渡すと、芯は金額だけの返金と同じに扱い、品が戻らないことに誰も気づけない。

支払いの総額が行の和より多ければ、差は日計に入り、芯の `gap_yen`（日計と商品別の差）に出る。少なければ `unlisted` に出る。

**場合ごとの結果**

| 場合 | 渡すもの | 芯の結果 |
|---|---|---|
| 交換 | 1 つの会計に、渡した行と戻った行 | 差額だけを受け取り、2 つの品が動く |
| 0 円の交換 | 同じ。0 円の支払いが付いても付かなくてもよい | 額は 0 円、品は動く |
| 金額だけの返金 | `CUSTOM_AMOUNT` の戻った行に、元の会計だけがある。商品の番号は無い | 返金の額だけを引き、品は動かない |
| 値下げ | 「価格の調整」は直した後の額、割引 0 円。登録した割引は行に配られた額 | 額は受け取ったとおり。品は 1 個ずつ減る |
| 単位の無い小数の数量 | `Count` と、`1.5` などの文字 | 額は入り、数量は店に聞く。長さとは決めない |
| 店に無い品 | 商品の番号と名前 | 額は入り、品は店に聞く |

### SPEC-SQR-D4 読めない記録

読めない記録は、その 1 件だけを外して、残りを渡す。外した記録の種類・番号・日の幅と、外した内容の新旧を印の `skipped` に残し、日の幅だけを `unreadable` として毎回渡す。後で、外したどの内容よりも古くない内容が読めれば、`skipped` から消す。`start` より前に閉じた注文が届いたときも同じに決める。

新旧は、芯が保存するときと同じ物（SPEC-REG-D1 の `Age`）で、完了・成立した内容か、版、更新時刻の順に比べる。別に決めると、芯が断る古い内容で日が消えるか、芯が使う内容を読み続けても日が残る。外した内容で読めなかった欄は、飛ばして次の欄で比べる。

日の幅は日本の日付で、始まりは、`created_at` の日の 3 日前と、読めた端末の日の、早いほう。終わりは、`updated_at` の日（読めなければ、この回の読み始めの日）と `created_at` の日の、遅いほう。オフラインの会計は、つないだ後の時刻で作られるので、芯が売れた日の幅を広げる式（SPEC-REG-D5）にそろえる。端末の日は、注文でも支払いでも、同じ会計を指すオフラインの支払いから読めた、一番早い日にする。`created_at` が読めなければ、始まりは不明。前の回にも外していた記録なら、前の幅と合わせて広いほうを残す。同じ会計の支払いが、この回の範囲に入らないことがあるからだ。

| 外した記録 | その日の売上 |
|---|---|
| 注文 | 額は支払いと返金から入る。商品別と在庫に出ない。返品の注文で、返金が別の日なら、返金の日が `unreadable` に入らず、商品別との差だけが `gap_yen` に出ることがある |
| 支払い | 額は注文の行から入る。支払方法が分からない |
| 返金 | 引かれず、多く出る |

外した記録の日は `unreadable` なので、画面と棚卸しは「この日はまだ全部を読めていない」と扱える。1 件のために、ほかの会計まで止めない。診断ログには、初めて外した回に、種類と、足りない欄の名だけを書く。番号・額・応答は書かない。

### SPEC-SQR-D5 端末でしか確かめられない決めごと

次の 5 つは `translate.rs` の先頭に、1 つずつ関数で置く。端末の答えが違えば、その関数と試験の期待だけを直す。集計する日の決まりは、芯の `book` だけが持つ。

| 決めごと | 今の決め方 | 根拠と、残る確かめ |
|---|---|---|
| 紙から打った印 | 見分けない | 印の付け方を店主に聞く（L5） |
| オフラインの印と端末の時刻 | `is_offline_payment` と `client_created_at` | スマホの 2 件で付いた。据え置きの端末は P2 |
| 数量の単位 | 無ければ `Count`、`length_unit` が `METRIC_METER` なら `Meter`、ほかは `Other` | スマホの布の会計では m が付いた。公式の文書には、小数でも単位が付かないことがあると書かれている。据え置きの端末は P4 |
| 支払方法（支払いと返金で同じ） | `CASH` → 現金、`CARD` → カード。`EXTERNAL` は種類で決め、`OTHER_GIFT_CARD` → 商品券、ほかの種類はその言葉の `Other`、種類が無ければ不明。`WALLET` は `brand` の言葉（PayPay は `PAYPAY`）の `Other`、`brand` が無ければ `WALLET` の `Other`。残りは Square の言葉のまま `Other` | 現金と、商品券の支払いはスマホで確かめた。電子マネーと、商品券の返金に種類が残るかは P4。PayPay の言葉は公式の文書で決め、端末ではまだ見ていない。公式の文書では、返金の行き先の詳細は、API で行き先を指定した返金にだけ入る。sandbox のカードの返金 27 件には、どれにも無かった。その詳細に財布の名の欄は無いので、PayPay の返金は `WALLET` のままになり、支払別では `PAYPAY` の受取と別の行に出る |
| 返金と返品のつなぎ | 返金の `order_id` | 試し用アカウントの 4 件で合った。据え置きの端末は P4 |

### SPEC-SQR-D6 1 回分を読んで保存する

`biz/register_sales_sync.rs` の `read_once` が、DB と通信の順だけを決める。呼ぶのは、D7 の時計と command の 2 つ。

```rust
pub(crate) enum Part { New, Older } // read_new か read_older
pub(crate) fn read_once(db: &Mutex<DbConnection>, state: &LinkState, part: Part, now: &dyn Fn() -> DateTime<Utc>) -> Result<(), LinkError>;
```

1. 順番の lock（この file の `static` の Mutex 1 つ）を取り、終わるまで持つ。取込みは 1 つずつになり、重なった要求は、前の回が終わってから自分で読む。前の回の結果で済ませると、読み始めた後に済んだ会計が、押した人の画面に出ない。
2. `register_link::open` で店舗を確かめ、`Link` を受ける。
3. ここで `now()` を 1 回だけ見て、日本時間にする。保存する `read_at` はこの時刻、`Shop` の `today` はその日。読み終えた後の時刻は使わない。
4. DB を持ち、芯の `last_read` を読んで、放す。
5. `read_new` か `read_older` を呼ぶ。通信の間、DB は持たない。`Older` で、まだ一度も読んでいないか、古い範囲が無ければ、ここで終わる。
6. もう一度 DB を持ち、その lock の中で、次の順に行う。`last_read` が 4 と違えば、何も書かずに終わる。37 の `links` で品の対応を読む。芯の `receive` を呼ぶ。

- 6 で `last_read` を比べるのは、読む間にバックアップを戻すと、戻した DB に新しい印だけが入り、間の会計が抜けるからだ。対応を 6 で読むのは、読む間に店が商品を結ぶと、その会計だけが古い対応で未決のまま残るからだ。
- DB を持つ所は、どれも 45 §45.4 の `with_db` を通す。店舗が替わっていれば書かず、panic はその中で受ける。
- **会計と印のほかに、次の 2 つを残す。** どちらも、会計と同じ transaction で `register_last_read` に入る。
  - `read_at`（34 の `ReadEnd`）。最後に成功した読取りを始めた時の、PC の時刻。示せるのは、最後に読めた時刻まで。どの会計まで確かめたかの終わりでも、0 円の日の証しでも、棚卸しの前後の証しでもない。`New` が保存した時だけ替え、`Older` は前の値のまま渡す。
  - 読めない記録がある日（SPEC-SQR-D4 の `unreadable`）。
- 失敗は `LinkError` にして返す。`CallError` は 45 の直し方、`BadReply` は `Unreachable`、芯の失敗は 39 と同じ `Db`。`BadReply` のときは、応答の形が違ったことだけを診断ログに 1 行書き、中身は書かない。どこで失敗しても止まっても、DB は前の回のままで、次の回が同じ所から読む。

### SPEC-SQR-D7 時計と、その場で読む command

どちらも `cmd/register_sales_cmd.rs` に置く。

| いつ（owner の決定、TD-1927） | 何をするか | 待つ人 |
|---|---|---|
| アプリを開いたとき | 時計の 1 回目。画面は前に読んだ数字で開く | いない |
| 開いている間 | 時計が 10 分ごとに読む。失敗しても次の回が同じ所から読む | いない |
| 売上の画面を開いたとき（閉店を含む） | 画面が command を呼ぶ。前の数字を出したまま、終われば替える | 1 日 50 会計なら 3〜4 秒の見込み |

```rust
pub(crate) fn start_register_sales_timer<R: tauri::Runtime>(app: tauri::AppHandle<R>, interval: Duration) -> std::io::Result<()>;
async fn read_register_sales(app: AppHandle) -> Result<RegisterSalesRead, CmdError>;

pub struct RegisterSalesRead {
    pub read_at: Option<String>,             // 最後に成功した読取りを始めた時の、PC の時刻（日本時間）。一度も無ければ null
    pub unreadable: Vec<UnreadableDays>,     // { from, to }。from が null なら始まりは分からない
    pub problem: Option<LinkProblem>,        // この回が済まなかった訳
}
```

- **時計**は、39 の D5 と同じく、自分だけの thread を 1 本持つ。1 回分は `Part::New` で、済めば続けて `Part::Older`。その後 `interval`（製品では 10 分）眠る。まだつないでいなければ、通信もしない。どこで panic しても次の回が動く。
- 39 と違う所は 2 つ。5 秒ごとに起きる仕組みは持たない。急いで送る物が無く、急ぐ人は command で読むからだ。command は時計の thread に頼まず、自分で `read_once` を呼ぶ。39 の `opened` のように、thread だけが持つ物が無く、順番は D6 の 1 が守るからだ。
- **command** は `Part::New` だけを読み、済んだ後の `last_read` を返す。つながらないことは失敗にせず、`problem` で返す。前の数字と `read_at` は、そのまま使えるからだ。`Err` は DB の失敗だけ。まだつないでいなければ、`problem` も `read_at` も null。45 §45.5 と同じ `off_runtime` を通す。
- 画面からは、読む道（[50](50-ui-read.md)）で呼ぶ。店の人が書いた物は無いので、書く物を送る列（[52](52-ui-write.md)）には積まない。途中でアプリを閉じても、D6 のとおり何も壊れない。
- **L10 まで、時計を始めず、画面からも呼ばない**（SPEC-SQ-D14）。L10 が、`lib.rs` で時計を始める 1 行を足す。

3〜4 秒は、7 日分の計 7 回を足した約 3.3 秒から置いた。内訳は、注文 1 回 0.72 秒、支払い 4 回で 1.60 秒（1 回 0.40 秒）、返金 1 回 0.29 秒、指す先 1 回 0.72 秒。店舗の確かめ 1 回は入れていない。50 会計は仮の数。秒数は sandbox で測った（2026-12-26）。ただし、指す先の 1 回だけは測っておらず、注文の一覧と同じと置いた。測ったページは注文 50 件、支払いと返金が 24 件ずつで、注文 500 件・支払い 100 件の満ちたページは測れていない。満ちたページが遅ければ、待つ時間は延びる。時計の回と重なれば、その残りも待つ。

### 受け入れる穴

- 店の Square のアカウントで練習の会計を打つと、その日の売上に入る。Square の側にも本物の会計として残るので、アプリだけで除くと、2 つの額が合わなくなる。その日のうちにレジで返金すれば、日計は 0 円に戻る。
- 端末がまだ送っていない会計は、`read_at` が新しくても入っていない。PC からは分からない（ADR の D7・D9）。
- 誤って先の日付の更新時刻が 1 度でも届くと、次からの `read_new` はその 7 日前から始まる。間の記録は、古い範囲が 1 周するまで直らない。それが読めない記録なら、D4 で古くないと言える内容が届くまで、読めない日も残る。上限を決めるには PC の時計が要り、D1 で使わないと決めているので、塞がない。
- PC の時計が進んだまま読み、その次の読取りが失敗すると、まだ読んでいない会計の時刻より、`read_at` のほうが後になる。会計は、次に読めた回で正しい日に入る。

### やらないこと

| やらないこと | 担当 |
|---|---|
| 鍵、版の header、429 の再試行、店舗の確かめ | L1 |
| 商品の番号と品の対応の表 | L3 |
| 時計を始めること、画面から command を呼ぶこと | L10 |
| `read_at` と読めない日を画面と紙に出すこと、読んだ後に画面の数字を替えること | L7 |
| 在庫を動かすこと | L6 |
| 税・レシートの番号・元の支払いの番号を残すこと。使う画面が決まったら欄を足し、印を消して読み直せば入る | L7 |
| Webhook と Events API。前者は受けるサーバーが要り、後者は 28 日までしか読めない | 作らない |

### 出所

- 公式の文書（2026-12-26 に読んだ）: [SearchOrders](https://developer.squareup.com/reference/square_2024-01-18/orders-api/search-orders)・[BatchRetrieveOrders](https://developer.squareup.com/reference/square/orders-api/batch-retrieve-orders)・[ListPayments](https://developer.squareup.com/reference/square/payments-api/list-payments)・[ListPaymentRefunds](https://developer.squareup.com/reference/square/refunds-api/list-payment-refunds)・[Payment](https://developer.squareup.com/reference/square/objects/Payment)・[PaymentRefund](https://developer.squareup.com/reference/square/objects/PaymentRefund)・[OrderReturn](https://developer.squareup.com/reference/square/objects/OrderReturn)・[OrderReturnLineItem](https://developer.squareup.com/reference/square/objects/OrderReturnLineItem)・[OrderLineItemItemType](https://developer.squareup.com/reference/square/enums/OrderLineItemItemType)・[ExternalPaymentDetails](https://developer.squareup.com/reference/square_2024-01-18/objects/ExternalPaymentDetails)・[DestinationDetailsExternalRefundDetails](https://developer.squareup.com/reference/square/objects/DestinationDetailsExternalRefundDetails)・[Create Orders](https://developer.squareup.com/docs/orders-api/create-orders)。`cursor`・`errors`・無い番号の扱いは、上の 4 つの操作のページと [Pagination](https://developer.squareup.com/docs/build-basics/common-api-patterns/pagination) を 2026-12-27 に読んだ。
- 試し: ADR の「Square の挙動」。試し用アカウントの注文 17 件では、行の和の正の部分と成立した支払いの和、行の和の負の部分と返金の額が、全部合った（2026-12-23 の結果を 2026-12-26 に計算し直した）。無い欄の形、1 ページの秒数、返金の直後の読取り、0 件の応答、返金の行き先の詳細は、2026-12-26 の sandbox の試し（TD-1933・TD-1937）。
