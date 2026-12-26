## 24. BIZ-10: レジの商品との照合（D-194 の L3a）

> 設計済み・未実装。表は [レジの商品](../db-design/register-tables.md) の 32・33、外の決まりは [SPEC-SQ-D2・D3](../adr/2026-12-18-square-register.md) にある。通信と、レジの言葉からの訳は L3b、画面は L3c が持つ。

店の商品とレジの商品を結び、違いを求め、次に送る 1 つを選び、送った結果を受ける。

### 置き場所

```
src-tauri/src/
  io/register_item.rs          -- adapter が渡す型だけ
  db/register_items_repo.rs    -- 2 つの表の読み書き。違いの判断をしない
  biz/register_items/
    mod.rs      -- 下の関数
    judge.rs    -- 1 商品の違いの判断（DB を読まない）
```

### 型

```rust
pub struct RegisterItem {              // レジの、売る単位 1 つ
    pub external_id: String,
    pub mark: Option<String>,          // アプリが作ったときの印
    pub shared: bool,                  // ほかの色と 1 つの商品にまとまっている
    pub gone: bool,                    // レジで消えた
    pub values: ItemValues,
}
pub struct ItemValues {
    pub name: String,
    pub price_yen: Option<i64>,        // None = 会計のときに決める。店舗ごとの売価があれば、その額
    pub tax_rate: Option<String>,      // "10"・"8"・"0"。None = どれでもない
    pub jan: Option<String>,
    pub sku: Option<String>,
    pub meter: bool,                   // m で売る
}
pub(crate) struct Sending {
    pub send_key: String, pub product_code: String,
    pub target: Option<(String, ItemValues)>, // 直す相手の番号と、直す前に見ていた値。None = 新しく作る
    pub body: ItemValues,
}
pub(crate) enum Answer {
    Accepted(RegisterItem),            // レジが受け、入った値を返した
    Changed(RegisterItem),             // 直す前に、レジの側が変わっていた。書いていない
    Refused(Refusal),                  // 断られ、書かれていないのが確か（Tax | Other）
    NotSent,                           // つながらない・期限切れ・混み合いで、受け付けられていないのが確か
    Unknown,                           // 返事が無い
}
```

店の商品の側の値は、商品から作る。`price_yen` は、貼ってある値札の額（`old_tag_price`、無ければ売価）。`sku` は店内コード、無ければ JAN。`meter` は単位が `m` のときだけ true。

### 決まり

**SPEC-RITEM-D1　送る物の一覧を持たない。** 送る物は、商品の今の値と `register_items` の値の違いから、毎回求める。商品の登録・まとめて登録・仕入れの確定・売価の変更は、レジのために何も書かない。アプリを閉じても、PC が落ちても、ネットが切れても、違いが残っていれば次に送る。

**SPEC-RITEM-D2　違いの判断**は、項目ごとに次の順で決める。A は店の商品、S は `seen`、B は `base`。

| 順 | 条件 | 結果 |
|---|---|---|
| 1 | A = S | 送らない。B をこの値にする |
| 2 | 項目が `sku` | 送る。アプリの番号から決まるので、選ばせない |
| 3 | B が無い、または S ≠ B | 店が選ぶ |
| 4 | ほか | 送る |

- `shared` の品では、`name` と `tax_rate` を比べず、送りもしない。直すときはレジで直す（TD-1927）。
- `meter` は比べない。結ぶときに違えば断り、その後はどちらの側でも変わらない。
- 送る値は、S の全部のうち、送ると決まった項目だけを A に替えた物。店が選ぶ前の売価があっても、改名は送れる。
- B は項目ごとに進める。送った項目と、A = S の項目だけだ。まとめて進めると、店が選ぶ前の違いが消えて、次の送信がレジの値を上書きする。

**SPEC-RITEM-D3　値札を替えるまで、直した売価を送らない（TD-1590）。** `products.old_tag_price` に、まだ貼ってある前の額を持つ。売価を書く所は `product_service` の `update_product` と `revise_price_in` の 2 つだけで、どちらも同じ関数で次を決める。

| 直した後の売価 | `old_tag_price` |
|---|---|
| 貼ってある額（`old_tag_price`、無ければ直す前の売価）と同じ | NULL |
| 在庫が 0 以下 | NULL（替える値札が無い） |
| ほか | 貼ってある額 |

`tag_replaced` は、画面に出ていた売価が今の売価と同じときだけ NULL にする。違えば「売価が変わりました。もう一度確かめてください」と断る。値札を印刷しただけでは変えない。消した額は結果に返す。`undo_tag_replaced` は、その額を `old_tag_price` に戻す。売価が、消したときから変わっていれば断る。

レジの売価は、いつも貼ってある額に合わせる（TD-1930）。だから「替えた」を取り消すと、D2 のとおりに前の額がもう一度送られる（TD-1927）。取り消しのための記録は要らない。

**SPEC-RITEM-D4　レジの品との結び方。** `read` の終わりに、まだ結んでいない品（`register_only`・`gone` を除く）の全部を、次の順で見る。

1. 印の商品が在り、その商品に今の品が無ければ、結ぶ。
2. 名前が同じで、店内コードか JAN が、レジの JAN か SKU のどちらかと同じ商品が 1 つだけ在り、逆から見てもその品だけで、`meter` も同じなら、結ぶ。
3. ほかは結ばず、番号が同じ商品を候補として出す。候補になっている商品は、店が答えるまで新しく作らない。先に作ると、レジに 2 つ並ぶ。

結んだときは、同じ transaction で [34](34-biz-sales-service.md) の `settle_open` を呼ぶ。B は空から始めるので、値が違えば店が選ぶ。ただし 1 で、その商品の新しく作る送信が返事を待っていれば、送った値を B にする。1 で結べば、待っている行も止まった行も消す。

レジの番号は、別の商品に付け替えない。だから 34 の `ItemLinks` の型は変えない。`unlink` は、その番号を持つ会計がまだ無いときだけ通す。会計がある品の付け替えは L5 が作る。

前の JAN は別名として残さない。前のバーコードが付いた現物は、レジの画面で商品を選んで売る（TD-1927）。

**SPEC-RITEM-D5　次に送る 1 つ。** 一度も最後まで読んでいなければ、何も送らない。レジに在る品をもう 1 つ作らないためだ。

- レジに在る商品の直しを先に、次に、まだ無い商品を登録の新しい順に送る。初めに約 3,000 商品を送っている間も、今日直した売価と、今日登録した商品が先に届く。
- まだ無い商品で、廃番か、売価が 0 円の物は作らない。
- 選んだら、送る前に `register_sends` に 1 行を保存して commit する。通信の間は DB を持たない。
- 返事を待つ行が在れば、先にそれを返す。新しく作る送信は、`sent_at` から `RESEND_WINDOW` の中だけ、同じキー・同じ中身で返す。過ぎていれば `unknown` で止める。直す送信は、読み直してから比べるので、いつ返してもよい。

**SPEC-RITEM-D6　結果の受け方**

| 結果 | すること |
|---|---|
| `Accepted` | 番号と値を保存し、送った項目の B を進め、行を消す。入った値が送った値と違えば `refused` で止める。止めないと、同じ品を送り続ける |
| `Changed` | 読んだ値を S にし、行を消す。その値が送った中身と同じなら、前の送信が届いていたので、送った項目の B を進める |
| `Refused` | `refused` か `tax` で止める。ほかの商品は続ける |
| `NotSent` | 行を消す。違いが残っているので、次に送る |
| `Unknown` | 行を残す |

- `refused` と `tax` は、送る値が前と変われば、止めるのをやめて新しいキーで送る。
- レジで消えた品は、行の `gone` を 1 にし、廃番でなければ `register_sends` に `gone` で止めた行を作る。店が消した物を、黙って作り直さないためだ。画面は「レジに無い」と「もう一度送る」を出す（TD-1927）。
- `unknown` で止めた商品に、画面は「レジに在るか分からない」と「もう一度送る」を出す（TD-1927）。
- `retry` は止めた行を消す。`unknown` で本当は届いていた品が後から読めたときは、印で結び、止めた行も消える。

**SPEC-RITEM-D7　店の選び方。** `choose` は 1 商品の、店が選ぶ項目の全部に、1 つの答えを当てる（TD-1927）。画面が見せた S と今の S が違えば断る。

- アプリに合わせる: 店が選ぶ項目の B を S にする。違いが「アプリだけの変更」になり、D2 のとおりに送られる。レジの売価は、貼ってある額になる。
- レジに合わせる: `product_service` の商品の変更と同じ検査と記録を通して、商品をレジの値に直し、同じ transaction で B を S にする。貼ってある額がレジの売価と違えば、レジは貼ってある額に戻り、値札を替えたときに、選んだ売価が届く。検査で断られたら、何も変えない。

**SPEC-RITEM-D8　控えを戻した後。** `forget_base` は、全部の行の B を空にし、`register_items_read` を消す。次に全部を読み終えるまで送らず、読んだ後は、違う項目の全部を店が選ぶ。控えの後に登録した対応は、印で戻る。返事を待っていた直しの送信は消す。残すと、控えの古い売価をレジへ送りうる。新しく作る送信は `unknown` で止める。届いていれば印で結ばれて消え、届いていなければ「もう一度送る」が出る。呼ぶのは L8 で、ここでは関数と試験だけを作る。

### 関数

```rust
pub(crate) fn read(conn: &mut DbConnection, items: Vec<RegisterItem>, mark: &str) -> Result<(), BizError>;
pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<String>, BizError>; // None なら全部を読む
pub(crate) fn next(conn: &mut DbConnection, now: DateTime<Utc>) -> Result<Option<Sending>, BizError>;
pub(crate) fn done(conn: &mut DbConnection, send_key: &str, answer: Answer) -> Result<(), BizError>;
pub(crate) fn links(conn: &DbConnection) -> Result<ItemLinks, BizError>;        // gone の行も入れる
pub(crate) fn differences(conn: &DbConnection) -> Result<Differences, BizError>; // 画面に出す物
pub(crate) fn link(conn: &mut DbConnection, external_id: &str, product_code: &str) -> Result<(), BizError>;
pub(crate) fn unlink(conn: &mut DbConnection, external_id: &str) -> Result<(), BizError>;
pub(crate) fn set_register_only(conn: &mut DbConnection, external_id: &str, on: bool) -> Result<(), BizError>;
pub(crate) fn choose(conn: &mut DbConnection, product_code: &str, side: Side, shown: &ItemValues) -> Result<(), BizError>;
pub(crate) fn retry(conn: &mut DbConnection, product_code: &str) -> Result<(), BizError>;
pub(crate) fn forget_base(tx: &Transaction<'_>) -> Result<(), BizError>;
```

- `read` は、最後まで読み終えた 1 回分を、全部か無しで保存し、印を同じ transaction で進める。
- `link` は、レジの品と商品のどちらかがもう結ばれている、`meter` が違う、その商品の新しく作る送信が返事を待っている、のどれかなら断る。止まった行が在れば消す。
- `differences` は、まだ結んでいない品と候補、店が選ぶ商品と両方の値、止まった商品と理由、これから送る商品の数、値札を待つ商品の数を返す。どれも無ければ空で、画面は何も出さない。
- 商品が約 4,000 件なので、`next` と `differences` は毎回全部を比べる。

### L3b に渡すこと

- 直す送信は、送る直前に番号で 1 件読み、`target` の値と違えば `Changed` を返して書かない。同じなら、読んだ物の決まった項目だけを替え、読んだ版を付けて全体を送る。版の競合で断られたら、読み直して `Changed` にする。
- 税の番号は、続けて送り始めるときに 1 回読む。断られたときは、税の番号がまだ使えるかを読み直して、`Tax` か `Other` かを決める。
- 時計は、自動の控えの thread（[71](71-mnt-backup.md) の MNT-01-D16）と同じ形で 1 本だけ動かす。違いが在るかは 5 秒ごとに DB だけを見る。送る物が在る間は続けて 1 点ずつ送る。レジの側の変更は、開いたとき、続けて送り始めるとき、「レジの商品と合わせる」を開いたとき、開いている間は 1 分ごとに、前の印の後だけを読む。秒数は未実測で、L3b の計画で測って決める。

### L3c に渡すこと

- 値札がまだの商品では、レジの売価が、札を替えるまで貼ってある額のままだと分かるように見せる（TD-1930）。「レジに合わせる」を押した直後に、レジが貼ってある額へ戻る理由が、同じ画面の「値札を○円に替える」から分かることを、L3c の合格の条件に入れる。
- 下絵 45 の窓「レジの売価を、アプリに合わせますか」の「新しいレジ」の列は、値札がまだの商品で「レジは変わらない」と見ている。貼ってある額に直し、`src/ui/check/confirm.mjs` の期待も一緒に直す。
