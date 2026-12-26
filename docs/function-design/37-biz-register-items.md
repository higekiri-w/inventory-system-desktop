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
    pub values: Option<ItemValues>,    // None = レジで消えた
}
pub struct ItemValues {
    pub name: String,
    pub price_yen: Option<i64>,        // None = 会計のときに決める。店舗ごとの売価があれば、その額
    pub tax_rate: Option<String>,      // "10"・"8"・"0"。None = どれでもない
    pub jan: Option<String>,
    pub sku: Option<String>,
    pub meter: bool,                   // m で売る
}
pub(crate) struct Sending { pub send_key: String, pub product_code: String, pub step: Step }
pub(crate) enum Step {
    Create(ItemValues),                // 新しく作る。印は product_code
    Update { external_id: String, seen: ItemValues, body: ItemValues }, // seen = 直す前に見ていた値
    Look { external_id: String },      // 書かずに、番号で 1 件読む
}
pub(crate) enum Answer {
    Accepted(RegisterItem),            // レジが受け、入った値を返した
    NotWritten(RegisterItem),          // 書かずに、番号で読んだ物を返した
    Refused(Refusal),                  // 断られ、書かれていないのが確か（Tax | Other）
    NotSent,                           // つながらない・期限切れ・混み合いで、この 1 回が受け付けられていないのが確か
    Unknown,                           // 返事が無い
}
pub(crate) struct Sides {              // 店に見せる両側。choose へそのまま返す
    pub app: ItemValues, pub selling_price: i64, pub register: ItemValues,
}
```

店の商品の側の値は、商品から作る。`price_yen` は、貼ってある値札の額（`old_tag_price`、無ければ売価）。`sku` は店内コード、無ければ JAN。`meter` は単位が `m` のときだけ true。

### 決まり

**SPEC-RITEM-D1　送る物の一覧を持たない。** 送る物は、商品の今の値と `register_items` の値の違いから、毎回求める。商品の登録・まとめて登録・仕入れの確定・売価の変更は、レジのために何も書かない。アプリを閉じても、PC が落ちても、ネットが切れても、違いが残っていれば次に送る。

**SPEC-RITEM-D2　違いの判断**は、項目ごとに次の順で決める。A は店の商品、S は `seen`、B は `base`。

| 順 | 条件 | 結果 |
|---|---|---|
| 1 | A = S | 送らない。B をこの値にする |
| 2 | 項目が `sku` | 送る。アプリの番号から決まるので、選ばせない。JAN を店が選ぶ間は待つ |
| 3 | B が無い、または S ≠ B | 店が選ぶ |
| 4 | 項目が売価で、A が 0 円 | 送らない。`differences` に出す |
| 5 | ほか | 送る |

- `shared` の品では、`name` と `tax_rate` を比べず、送りもしない。直すときはレジで直す（TD-1927）。
- `meter` は比べない。結ぶときに違えば断り、その後はどちらの側でも変わらない。
- 値が空であることと、B が無いことは別に扱う。空は 1 つの値だ。
- 送る値は、S の全部のうち、送ると決まった項目だけを A に替えた物。店が選ぶ前の売価があっても、改名は送れる。
- B は項目ごとに進める。送った項目と、A = S の項目だけだ。まとめて進めると、店が選ぶ前の違いが消えて、次の送信がレジの値を上書きする。

**SPEC-RITEM-D3　レジの売価は、いつも貼ってある額にする（TD-1590・1930）。** `products.old_tag_price` に、まだ貼ってある前の額を持つ。売価を書く所は `product_service` の `update_product` と `revise_price_in` の 2 つだけで、どちらも同じ関数で次を決める。

| 直した後の売価 | `old_tag_price` |
|---|---|
| 貼ってある額（`old_tag_price`、無ければ直す前の売価）と同じ | NULL |
| 替える値札が無い。在庫が 0 以下か、貼ってある額が 0 円 | NULL |
| ほか | 貼ってある額 |

- 在庫は、多いほうで見る。要再確認なら `stock_range_high`、ほかは `stock_quantity`。写しが 0 でも、棚に残っていることがある。
- 売り切れたら、値札も無くなる（TD-1936）。在庫を書くただ 1 つの関数 `stock_ledger::recompute_stock` が、在庫が 0 以下になった商品の `old_tag_price` を NULL にする。
- 新しい商品は、登録した売価を貼ってある額とみなす。古い札が残る品は、その額で登録してから売価を直す。

`tag_replaced` は、画面に出ていた売価が今の売価と同じときだけ NULL にする。違えば「売価が変わりました。もう一度確かめてください」と断る。値札を印刷しただけでは変えない。消した額は結果に返す。`undo_tag_replaced` は、その額を `old_tag_price` に戻す。売価が消したときから変わっているか、`old_tag_price` がもう在るか、在庫が 0 以下なら断る。

「替えた」を取り消すと、D2 のとおりに前の額がもう一度送られる（TD-1927）。取り消しのための記録は要らない。

**SPEC-RITEM-D4　レジの品との結び方。** `read` の終わりに、まだ結んでいない品（`register_only` と `gone` を除く）の全部を、次の順で見る。

1. 印の在る品は、印の商品に今の品が無く、同じ印のまだ結んでいない品がほかに無ければ、結ぶ。
2. 印の無い品は、次の全部を満たす商品と結ぶ。
   - 番号が同じ。商品の店内コードか JAN が、レジの JAN か SKU のどちらかと同じ。
   - 名前と `meter` が同じ。両方に JAN が在れば、JAN も同じ。
   - 双方向に 1 つだけ。
   - その商品に、今の品も、消えた品も、`register_sends` の行も無い。
3. ほかは結ばず、番号か印が同じ商品を候補として出す。

候補になっている商品は、店が答えるまで新しく作らない。先に作ると、レジに 2 つ並ぶ。復元で消えた商品を同じキーで入れ直したときも、同じ印の品が在れば候補なので、次に読んで結ぶまで作らない。

結んだときは、同じ transaction で [34](34-biz-sales-service.md) の `settle_open` を呼ぶ。B は空から始めるので、値が違えば店が選ぶ。ただし 1 で、その商品の新しく作る送信が返事を待っていれば、送った値を B にする。結べば、`register_sends` の行を消す。

レジの番号は、別の商品に付け替えない。だから 34 の `ItemLinks` の型は変えない。`unlink` は、その番号を持つ会計がまだ無く、返事を待つ行も無いときだけ通す。外した品は `register_only` にするので、次に読んでも結び直さない。会計がある品の付け替えは L5 が作る。

前の JAN は別名として残さない。前のバーコードが付いた現物は、レジの画面で商品を選んで売る（TD-1927）。

**SPEC-RITEM-D5　次に送る 1 つ。** 一度も最後まで読んでいなければ、何も送らない。レジに在る品をもう 1 つ作らないためだ。

1. 返事を待つ行のうち、`tried_at` から 1 分たった物。古い順。`tried_at` を今にして返す。1 分たつまでは後回しにし、その間にほかの商品を送る。
   - 新しく作る送信は、`sent_at` から `RESEND_WINDOW`（10 分）の中だけ、同じキー・同じ中身で返す。過ぎていれば `unknown` で止める。待つ間に商品を直していれば、届いた後に、違いとして送る。
   - 直す送信は、中身を送り直さない。待つ間に、値札の取り消しなどで、送る値が変わっているかもしれないからだ。`Look` を返し、読んだ後に求め直す。
2. レジに在る商品の直し。
3. まだ無い商品を、登録の新しい順。廃番、売価が 0 円、D4 の候補になっている商品、消えた品が在って「もう一度送る」の答えが無い物は作らない。

初めに約 3,000 商品を送っている間も、今日直した売価と、今日登録した商品が先に届く。選んだら、送る前に `register_sends` に 1 行を保存して commit する。通信の間は DB を持たない。

**SPEC-RITEM-D6　結果の受け方**

| 結果 | すること |
|---|---|
| `Accepted` | 返った値を S に、送った項目の送った値を B にし、行を消す。違う値が入っていれば、D2 で店が選ぶ。SKU は選べないので、SKU が違えば `refused` で止める。止めないと、同じ品を送り続ける |
| `NotWritten` | 読んだ値を S にし、行を消す。送った項目のうち、読んだ値が送った値と同じ物は、前の送信が届いていたので、B を進める |
| `Refused` | `refused` か `tax` で止める。ほかの商品は続ける |
| `NotSent` | 1 回しか試していなければ（`tried_at` = `sent_at`）行を消す。違いが残っているので、次に送る。2 回目から後は、前の回が届いたかもしれないので、行を残す |
| `Unknown` | 行を残す |

- もう無い `send_key` への結果は捨てる。通信の間に、控えを戻したときに来る。
- `refused` と `tax` は、送る値が前と変われば、止めるのをやめて新しいキーで送る。
- レジで消えた品は、行の `gone` を 1 にし、その品を直す `register_sends` の行を消す。その商品は、廃番から戻したときも、黙って作り直さない。画面は「レジに無い」と「もう一度送る」を出す（TD-1927）。
- `unknown` で止めた商品に、画面は「レジに在るか分からない」と「もう一度送る」を出す（TD-1927）。
- `retry` は、止めた行を消し、消えた品の行の `remake` を 1 にする。`unknown` で本当は届いていた品が後から読めたときは、印で結び、止めた行も消える。
- 受け入れる穴: 直しの返事を失い、アプリが読み直す前に、店がレジで元の値へ戻すと、もう一度送る。2 つが続いたときだけ起きる。レジの版で見分けると、画像など、関係の無い変更でも店に聞くことになる。

**SPEC-RITEM-D7　店の選び方。** `choose` は 1 商品の、店が選ぶ項目の全部に、1 つの答えを当てる（TD-1927）。画面が見せた `Sides` のどこかが今と違えば断る。

- アプリに合わせる: 店が選ぶ項目の B を S にする。違いが「アプリだけの変更」になり、D2 のとおりに送られる。レジの売価は、貼ってある額になる。
- レジに合わせる: `product_service` の商品の変更と同じ検査と記録を通して、商品をレジの値に直し、同じ transaction で B を S にする。貼ってある額がレジの売価と違えば、レジは貼ってある額に戻り、値札を替えたときに、選んだ売価が届く。検査で断られたら、何も変えない。次の 2 つも断り、理由を返す。
  - 店が選ぶ項目の、レジの売価か税が空。商品の変更では、空は「変えない」になり、アプリの値を書き戻してしまう。
  - JAN が別の商品と同じで、別の商品だと確かめる必要がある。理由に「商品の画面で JAN を直してください」と書く。

**SPEC-RITEM-D8　控えを戻した後。** `forget_base` は、全部の行の B と「もう一度送る」の答え（`remake`）を空にし、`register_items_read` を消す。答えを残すと、その後で作り直して店がまた消した品を、もう 1 度作る。次に全部を読み終えるまで送らず、読んだ後は、違う項目の全部を店が選ぶ。控えの後に登録した対応は、印で戻る。返事を待っていた直しの行は消す。残すと、控えの古い送信を「前に一致した値」と取り違える。新しく作る送信は `unknown` で止める。届いていれば印で結ばれて消え、届いていなければ「もう一度送る」が出る。呼ぶのは L8 で、ここでは関数と試験だけを作る。

受け入れる穴: 商品を登録してから送るまでの間に取った控えへ戻すと、その後で送って店がレジで消した品は、作り直される。消えた品には印も番号の欄も付いて来ないので、控えに対応が無ければ、どの商品だったか分からない。対応は送ってすぐ残るので、この短い間に取った控えのときだけ起きる。名前では結ばない。

### 関数

```rust
pub(crate) fn read(conn: &mut DbConnection, items: Vec<RegisterItem>, read_to: &str) -> Result<(), BizError>;
pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<String>, BizError>; // None なら全部を読む
pub(crate) fn next(conn: &mut DbConnection, now: DateTime<Utc>) -> Result<Option<Sending>, BizError>;
pub(crate) fn done(conn: &mut DbConnection, send_key: &str, answer: Answer) -> Result<(), BizError>;
pub(crate) fn links(conn: &DbConnection) -> Result<ItemLinks, BizError>;        // gone の行も入れる
pub(crate) fn differences(conn: &DbConnection) -> Result<Differences, BizError>; // 画面に出す物
pub(crate) fn link(conn: &mut DbConnection, external_id: &str, product_code: &str) -> Result<(), BizError>;
pub(crate) fn unlink(conn: &mut DbConnection, external_id: &str) -> Result<(), BizError>;
pub(crate) fn set_register_only(conn: &mut DbConnection, external_id: &str, on: bool) -> Result<(), BizError>;
pub(crate) fn choose(conn: &mut DbConnection, product_code: &str, side: Side, shown: &Sides) -> Result<(), BizError>;
pub(crate) fn retry(conn: &mut DbConnection, product_code: &str) -> Result<(), BizError>;
pub(crate) fn forget_base(tx: &Transaction<'_>) -> Result<(), BizError>;
pub(crate) fn tag_replaced(conn: &mut DbConnection, product_code: &str, shown_price: i64) -> Result<Option<i64>, BizError>; // 消した額
pub(crate) fn undo_tag_replaced(conn: &mut DbConnection, product_code: &str, old_tag_price: i64, selling_price: i64) -> Result<(), BizError>;
```

- `read` は、最後まで読み終えた 1 回分を、全部か無しで保存し、どこまで読んだかを同じ transaction で進める。渡す側は、全部を読む回も、消えた品を含める。含めないと、控えを戻した後に、消えた品を「送れている」とみなす。消えた品に付いてくるのは番号と名前だけなので（TD-1937）、`register_items` に行の在る品だけに当てる。
- `link` は、レジの品と商品のどちらかがもう結ばれている、`meter` が違う、返事を待つ行が在る、のどれかなら断る。止まった行は、`link` でも `unlink` でも消す。
- `differences` は、まだ結んでいない品と候補、店が選ぶ商品と `Sides`、止まった商品と理由、レジに無い商品、売価が 0 円なので送っていない商品、これから送る商品の数、値札を待つ商品の数を返す。どれも無ければ空で、画面は何も出さない。
- 商品が約 4,000 件なので、`next` と `differences` は毎回全部を比べる。

### L3b に渡すこと

- `Update` は、送る直前に番号で 1 件読み、`seen` と違えば `NotWritten` を返して書かない。同じなら、読んだ物の決まった項目だけを替え、読んだ版を付けて全体を送る。版の競合で断られたら、読み直して `NotWritten` にする。`Look` は読むだけで、`NotWritten` を返す。
- 番号での読取りの 404 は「消えた」と読み、値の無い `RegisterItem` を `NotWritten` で返す（TD-1937）。
- 返事が無かった後は、続けて送るのを止め、次の 1 分ごとの読取りが通ってから続ける。止めないと、Square の全体が止まっている間に、待つ行が商品の数だけ増え、10 分後にどれも「レジに在るか分からない」になる。
- 税の番号は、続けて送り始めるときに 1 回読む。断られたときは、税の番号がまだ使えるかを読み直して、`Tax` か `Other` かを決める。
- レジにつなぐのは、初期投入の照合が全部合った後（[初期投入の手順書](../initial-load-runbook.md)の流れ 3）。つなぐ前は、時計を動かさない。つなぐと、取り込みを取り消せなくなる（[32](../db-design/register-tables.md)）。
- 時計は、自動の控えの thread（[71](71-mnt-backup.md) の MNT-01-D16）と同じ形で 1 本だけ動かす。違いが在るかは 5 秒ごとに DB だけを見る。送る物が在る間は続けて 1 点ずつ送る。レジの側の変更は、開いたとき、続けて送り始めるとき、「レジの商品と合わせる」を開いたとき、開いている間は 1 分ごとに、変わった分だけを読む。前に読んだ所より少し前から重ねる。前の応答の `latest_time` から続けて読んで抜けは無かったが（TD-1937）、読んでいる最中の書込みは試していないからだ。同じ品を何度読んでも結果は同じなので、害は無い。間隔と重ねる幅は L3b の計画で決める。

### L3c に渡すこと

- 値札がまだの商品では、レジの売価が、札を替えるまで貼ってある額のままだと分かるように見せる（TD-1930）。「レジに合わせる」を押した直後に、レジが貼ってある額へ戻る理由が、同じ画面の「値札を○円に替える」から分かることを、L3c の合格の条件に入れる。
- 「レジに無い」・「レジに在るか分からない」・売価が 0 円で送っていない商品を、同じ所に理由と一緒に出す。
- 下絵 45 の窓「レジの売価を、アプリに合わせますか」の「新しいレジ」の列は、値札がまだの商品で「レジは変わらない」と見ている。貼ってある額に直し、`src/ui/check/confirm.mjs` の期待も一緒に直す。
