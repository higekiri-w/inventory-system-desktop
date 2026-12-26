## 24. BIZ-10: レジの商品との照合（D-194 の L3a）

> 設計済み・未実装。表は [レジの商品](../db-design/register-tables.md) の 32・33、外の決まりは [SPEC-SQ-D2・D3](../adr/2026-12-18-square-register.md) にある。通信と、レジの言葉からの訳は L3b、画面は L3c が持つ。

店の商品とレジの商品を結び、違いを求め、次に送る 1 つを選び、送った結果を受ける。

### 置き場所

```
src-tauri/src/
  io/register_item.rs          -- adapter と受け渡す型だけ（下の「型」のうち Sides のほか）
  db/register_items_repo.rs    -- 2 つの表の読み書き。違いの判断をしない
  biz/register_items/
    mod.rs      -- 下の関数
    judge.rs    -- 1 商品の違いの判断（DB を読まない）
```

### 型

```rust
pub struct RegisterItem {              // レジの、売る単位 1 つ
    pub external_id: String,           // 商品でなく、色ごとの番号
    pub mark: Option<String>,          // アプリが作ったときの印
    pub values: Option<ItemValues>,    // None = レジで消えた
}
pub struct ItemValues {
    pub name: String,
    pub price_yen: Option<i64>,        // None = 会計のときに決める。店舗ごとの売価があれば、その額
    pub tax_rate: Option<String>,      // "10"・"8"・"0"。None = どれでもない
    pub jan: Option<String>,
    pub sku: Option<String>,
    pub meter: bool,                   // m で売る
    pub shared: bool,                  // レジで、ほかの色と 1 つの商品にまとまっている
}
pub(crate) struct Sending {
    pub send_key: String, pub product_code: String, pub step: Step,
    pub within: Option<RangeInclusive<DateTime<Utc>>>, // この間だけ出してよい（D5）。None = いつでも
}
pub(crate) enum Step {
    Create(ItemValues),                // 新しく作る。印は product_code
    Update { external_id: String, seen: ItemValues, body: ItemValues }, // seen = 直す前に見ていた値
    Look { external_id: String },      // 書かずに、番号で 1 件読む
}
pub(crate) enum Answer {
    Accepted(RegisterItem),            // レジが受け、入った値を返した
    NotWritten(RegisterItem),          // 書かずに、番号で読んだ物を返した
    Refused,                           // その商品が断られ、書かれていないのが確か
    NotSent,                           // 店の全体の都合で、この 1 回が受け付けられていないのが確か
    Unknown,                           // ほかの全部。届いたかも、直るかも分からない
}
pub(crate) struct Sides {              // 店に見せる両側。choose へそのまま返す
    pub app: ItemValues, pub selling_price: i64, pub register: ItemValues,
}
```

店の商品の側の値は、商品から作る。`name` は、商品名の前後の空白（全角も）を取った物。レジが取って返すので、残すと、いつまでも違いになる（2026-12-26 の sandbox）。`price_yen` は、貼ってある値札の額（D3）。`sku` は店内コード、無ければ JAN。`meter` は単位が `m` のときだけ true。`shared` はいつも false。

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

- S が `shared` なら、`name` と `tax_rate` を比べず、送りもしない。直すときはレジで直す（TD-1927）。
- `shared` と `meter` は、違いとして比べない。`meter` は、結ぶときに違えば断り、その後はどちらの側でも変わらない。
- 値が空であることと、B が無いことは別に扱う。空は 1 つの値だ。
- 送る値は、S の全部のうち、送ると決まった項目だけを A に替えた物。店が選ぶ前の売価があっても、改名は送れる。
- B は項目ごとに進める。送った項目と、A = S の項目だけだ。まとめて進めると、店が選ぶ前の違いが消えて、次の送信がレジの値を上書きする。

**SPEC-RITEM-D3　レジの売価は、いつも貼ってある額にする（TD-1590・1930）。** `products.old_tag_price` に、まだ貼ってある前の額を持つ。送る売価は、在庫が在って `old_tag_price` が在ればその額、ほかは今の売価。在庫は多いほうで見る。要再確認なら `stock_range_high`、ほかは `stock_quantity`。

売価を書く所は `product_service` の `update_product` と `revise_price_in` の 2 つだけで、売価が変わったときだけ、どちらも同じ関数で次を決める。

| 直した後の売価 | `old_tag_price` |
|---|---|
| 貼ってある額（`old_tag_price`、無ければ直す前の売価）と同じ | NULL |
| 替える値札が無い。在庫が 0 以下か、貼ってある額が 0 円 | NULL |
| ほか | 貼ってある額 |

- 売り切れた時点で「値札がまだ」は消え、レジは今の売価になる（TD-1936）。0 と打ち間違えた数を直すか、間違えた廃棄を取り消せば、在庫と一緒に前の額も戻る。
- 売り切れの後に品が入れば、今の売価の札が付いているので、`old_tag_price` を NULL にする。所は `inventory_service::common::apply_stock_change` の 1 か所で、在庫が 0 以下の商品の数を増やすとき（仕入れと、詰め替え・切り分けで増えた分）。
- 新しい商品は、登録した売価を貼ってある額とみなす。古い札が残る品は、その額で登録してから売価を直す。

`tag_replaced` は、画面に出ていた売価が今の売価と同じときだけ NULL にする。違えば「売価が変わりました。もう一度確かめてください」と断る。値札を印刷しただけでは変えない。消した額は結果に返す。`undo_tag_replaced` は、その額を `old_tag_price` に戻す。売価が消したときから変わっているか、`old_tag_price` がもう在れば断る。

「替えた」を取り消すと、D2 のとおりに前の額がもう一度送られる（TD-1927）。取り消しのための記録は要らない。

**SPEC-RITEM-D4　レジの品との結び方。** `read` の終わりに、まだ結んでいない品（`register_only` と `gone` を除く）の全部を、次の順で見る。

1. 印の在る品は、印の商品に今の品が無く、同じ印のまだ結んでいない品がほかに無ければ、結ぶ。
2. 印の無い品は、次の全部を満たす商品と結ぶ。
   - 名前・JAN・`meter` が同じ。JAN は、空も 1 つの値として比べる。両方とも空なら、SKU が店内コードと同じ。
   - 双方向に 1 つだけ。
   - その商品に、今の品も、消えた品も、`register_sends` の行も無い。
3. ほかは結ばず、名前、番号（商品の店内コードか JAN が、レジの JAN か SKU と同じ）、印のどれかが同じ商品を、候補として出す。

候補になっている商品は、返事を待つ行も含めて、店が答えるまで新しく作らない。先に作ると、レジに 2 つ並ぶ。復元で消えた商品を同じキーで入れ直したときも、同じ印の品が在れば候補なので、次に読んで結ぶまで作らない。

結んだときは、同じ transaction で [34](34-biz-sales-service.md) の `settle_open` を呼ぶ。B は空から始めるので、値が違えば店が選ぶ。結べば、`register_sends` の行を消す。

レジの番号は、別の商品に付け替えない。だから 34 の `ItemLinks` の型は変えない。`unlink` は、その番号を持つ会計がまだ無く、返事を待つ行も無いときだけ通す。外した品は `register_only` にし、`link` するまで結び直さない。会計がある品の付け替えは L5 が作る。

前の JAN は別名として残さない。前のバーコードが付いた現物は、レジの画面で商品を選んで売る（TD-1927）。

**SPEC-RITEM-D5　次に送る 1 つ。** `last_read` が、この回の読取りで保存した印と違えば、何も返さない。一度も最後まで読んでいないか、控えを戻した後で、送ると、レジに在る品をもう 1 つ作るからだ。次の順で選ぶ。

1. レジに在る商品の直し。
2. まだ無い商品を、登録の新しい順。廃番、送る売価が 0 円、消えた品が在って「もう一度送る」の答えが無い物は作らない。
3. 返事を待つ行を、試した回数の少ない順、同じなら古い順。新しく作る送信は、同じキー・同じ中身で返す。直す送信は `Look` を返し、読んだ後に求め直す。待つ間に、値札の取り消しなどで、送る値が変わっているかもしれないからだ。

新しく作る送信を出してよいのは、`sent_at` から `RESEND_WINDOW`（7 分）の間だけ。`within` に入れて渡し、出す側が、初めの回も送り直しも、出す直前に見る（45）。選んでから出すまでに PC が眠っても、同じ所で止まる。`next` は、過ぎたか、時計が戻って経過が負の行を、`unknown` で止める。同じキーで品が増えないと確かめたのは 10 分で（TD-1933）、残りの 3 分は、時計の小さなずれと、届くまでの時間のために空けてある。

初めに約 3,000 商品を送っている間も、今日直した売価と、今日登録した商品が先に届く。返事を失った物だけは、ほかの全部の後になる。先に置くと、失敗し続ける商品が、ほかの商品を止めるからだ。選んだら、送る前に `register_sends` に 1 行を保存（返事を待つ行なら `tries` を 1 増やす）して commit する。通信の間は DB を持たない。

**SPEC-RITEM-D6　結果の受け方**

| 結果 | すること |
|---|---|
| `Accepted` | 返った値を S にし、行を消す。送った項目の B は、返った値が送った値と同じならその値、違えば無しにする。無しなら、D2 で店が選ぶ。SKU は選べないので、SKU が違えば `refused` で止める。止めないと、同じ品を送り続ける |
| `NotWritten` | 読んだ値を S にし、行を消す |
| `Refused` | `refused` で止める |
| `NotSent` | 行を消す。違いが残っているので、次に送る |
| `Unknown` | 行を残す |

- `done` は、この回を続けてよいかを返す。続けないのは、行が返事を待つまま残るか、`NotSent` か、受ける行が無いときだ。続けると、Square が止まっている間に待つ行が商品の数だけ増え、断られ続ける作成を何度も出す。
- 新しく作る送信の 2 回目から後（`tries` が 2 以上）は、前の回が届いたかもしれない。`Accepted` のほかは、全部 `Unknown` と同じに扱う。
- 受けるのは、返事を待つ行への結果だけ。止まった行と、もう無い `send_key` への結果は捨てる。通信の間に、控えを戻したときに来る。
- `refused` が効くのは、送る値がその行の `body` と同じ間だけ。変わるか、送る物が無くなれば、行を消す。
- レジで消えた品は、行の `gone` を 1 にし、その品を直す `register_sends` の行を消す。その商品は、廃番から戻したときも、黙って作り直さない。画面は「レジに無い」と「もう一度送る」を出す（TD-1927）。
- `unknown` で止めた商品に、画面は「レジに在るか分からない」と「もう一度送る」を出す（TD-1927）。
- `retry` は、止めた行を消し、消えた品の行の `remake` を 1 にする。`unknown` で本当は届いていた品が後から読めたときは、印で結び、止めた行も消える。

**SPEC-RITEM-D7　店の選び方。** `choose` は 1 商品の、店が選ぶ項目の全部に、1 つの答えを当てる（TD-1927）。画面が見せた `Sides` のどこかが今と違えば断る。

- アプリに合わせる: 店が選ぶ項目の B を S にする。違いが「アプリだけの変更」になり、D2 のとおりに送られる。レジの売価は、貼ってある額になる。
- レジに合わせる: `product_service` の商品の変更と同じ検査と記録を通して、商品をレジの値に直し、同じ transaction で B を S にする。貼ってある額がレジの売価と違えば、レジは貼ってある額に戻り、値札を替えたときに、選んだ売価が届く。検査で断られたら、何も変えない。次の 2 つも断り、理由を返す。
  - 店が選ぶ項目の、レジの売価か税が空。商品の変更では、空は「変えない」になり、アプリの値を書き戻してしまう。
  - JAN が別の商品と同じで、別の商品だと確かめる必要がある。理由に「商品の画面で JAN を直してください」と書く。

**SPEC-RITEM-D8　控えを戻した後。** `forget_base` は、全部の行の B と「もう一度送る」の答え（`remake`）を空にし、`register_items_read` を消す。答えを残すと、その後で作り直して店がまた消した品を、もう 1 度作る。次に全部を読み終えるまで送らず、読んだ後は、違う項目の全部を店が選ぶ。控えの後に登録した対応は、印で戻る。返事を待っていた直しの行は消す。残すと、戻す前に送った直しの答えを受けて、戻した値を、店に聞かずに送る。新しく作る送信は `unknown` で止める。届いていれば印で結ばれて消え、届いていなければ「もう一度送る」が出る。呼ぶのは L8 で、ここでは関数と試験だけを作る。

### 受け入れる穴

どれも、まれな操作が 2 つ以上重なったときだけ起きる。塞ぐと、ふだんの操作で店に聞くことが増える。

- 直しの返事を失い、アプリが読み直す前に、店がレジで元の値へ戻すと、もう一度送る。レジの版で見分けると、画像など、関係の無い変更でも聞くことになる。
- 送る物を選んでから届くまでの間に値札の「替えた」を取り消すと、一度は新しい額で届き、すぐ次の送信で前の額に直る。まだレジに無い商品は同じ中身を送り直すので、返事を待つ間（長くて 7 分）の取り消しも同じ。
- 登録してから送るまでの間に取った控えへ戻すと、その後で送って店がレジで消した品は、作り直される。消えた品には番号と名前しか付いて来ないので（TD-1937）、控えに対応が無ければ、どの商品か分からない。
- 新しい商品が 900 点ほど並ぶ間に、作る送信が届かず、返事も無ければ、7 分を過ぎて「レジに在るか分からない」になる。「もう一度送る」を 1 回押せば届く。
- 新しい商品の返事を失い、送り直すまでに店がその品を消し、すぐ後にレジのほかの品も変わると、「レジに無い」が出るのは、次にアプリを開いたときになる。
- 返事を失った後にアプリでも直した商品は、前の送信が届いていれば、店が 1 回選ぶ。書いたと確かめられない値を「前に一致した値」とみなすと、店がレジで直した値を、聞かずに上書きするからだ。
- 時計が 3 分より多く戻り、届いていた品がまだ読取りに出ていないと、確かめた 10 分を越えて出し、2 つできることがある。
- 控えを戻すと、値札の記録も控えの時に戻る。もう替えた札なら、「替えた」をもう一度押すまで、レジは前の額になる。
- 売り切れていないのに在庫が 0 になっている間に、売価を直すか、仕入れを入れると、前の札の額が消え、レジは札より先に新しい額になる。仕入れの記録を取り消して入れ直す間に 0 になったときも同じ。
- 売り切れの前に「値札がまだ」だった商品に、入れ忘れた仕入れの品を棚卸しで見つけて数えると、レジは前の額に戻る。入荷の後に、売り切れる前の「替えた」を取り消したときも同じ。「値札がまだ」が出るので、「替えた」を押せば直る。

### 関数

```rust
pub(crate) fn read(conn: &mut DbConnection, items: Vec<RegisterItem>, read_to: &str, started: Option<&str>) -> Result<(), BizError>;
pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<String>, BizError>; // None なら全部を読む
pub(crate) fn next(conn: &mut DbConnection, read_to: &str, now: DateTime<Utc>) -> Result<Option<Sending>, BizError>;
pub(crate) fn done(conn: &mut DbConnection, send_key: &str, answer: Answer) -> Result<bool, BizError>; // 続けてよいか
pub(crate) fn links(conn: &DbConnection) -> Result<ItemLinks, BizError>;        // gone の行も入れる
pub(crate) fn differences(conn: &DbConnection) -> Result<Differences, BizError>; // 画面に出す物
pub(crate) fn link(conn: &mut DbConnection, external_id: &str, product_code: &str) -> Result<(), BizError>;
pub(crate) fn unlink(conn: &mut DbConnection, external_id: &str) -> Result<(), BizError>;
pub(crate) fn set_register_only(conn: &mut DbConnection, external_id: &str) -> Result<(), BizError>;
pub(crate) fn choose(conn: &mut DbConnection, product_code: &str, side: Side, shown: &Sides) -> Result<(), BizError>;
pub(crate) fn retry(conn: &mut DbConnection, product_code: &str) -> Result<(), BizError>;
pub(crate) fn forget_base(tx: &Transaction<'_>) -> Result<(), BizError>;
pub(crate) fn tag_replaced(conn: &mut DbConnection, product_code: &str, shown_price: i64) -> Result<Option<i64>, BizError>; // 消した額
pub(crate) fn undo_tag_replaced(conn: &mut DbConnection, product_code: &str, old_tag_price: i64, selling_price: i64) -> Result<(), BizError>;
```

- `read` は、最後まで読み終えた 1 回分を、全部か無しで保存し、どこまで読んだかを同じ transaction で進める。`started` は、読み始める前の `last_read`。その transaction の中で今の値と違えば、何も保存しない。読む間に控えを戻すか、別の読取りが済むと、戻した DB に新しい印だけが入って、送った商品をもう一度作るからだ。渡す側は、全部を読む回も、消えた品を含める。含めないと、控えを戻した後に、消えた品を「送れている」とみなす。消えた品は、`register_items` に行の在る物だけに当てる。
- `link` は、レジの品と商品のどちらかがもう結ばれている、`meter` が違う、返事を待つ行が在る、のどれかなら断る。止まった行は、`link` でも `unlink` でも消す。
- `differences` は、まだ結んでいない品と候補、店が選ぶ商品と `Sides`、止まった商品と理由、レジに無い商品、送る売価が 0 円なので送っていない商品、これから送る商品の数、返事を待つ商品の数、値札を待つ商品の数を返す。返事を待つ商品は、これから送る数に入れない。どれも無ければ空で、画面は何も出さない。
- 商品が約 4,000 件なので、`next` と `differences` は毎回全部を比べる。

### L3b に渡すこと

読む間隔と範囲、訳、税と単位、`Answer` の決め方、時計、「もう一度送る」の前に印で探すことは、L3b の設計書 39 が決める。ここが 39 に求めるのは、次の 3 つだけだ。

- `Update` は、番号で読んだ値が `seen` と違えば、書かずに `NotWritten` を返す。
- `done` が続けてよいと返さなければ、次の読取りまで `next` を呼ばない。
- レジにつなぐのは、[初期投入の手順書](../initial-load-runbook.md)の流れ 3 の手順 9 の後。つなぐと、取り込みを取り消せなくなる（[32](../db-design/register-tables.md)）。

### L3c に渡すこと

- 値札がまだの商品では、レジの売価が、札を替えるまで貼ってある額のままだと分かるように見せる（TD-1930）。「レジに合わせる」を押した直後に、レジが貼ってある額へ戻る理由が、同じ画面の「値札を○円に替える」から分かることを、L3c の合格の条件に入れる。
- 「レジに無い」・「レジに在るか分からない」・断られた商品・送る売価が 0 円で送っていない商品を、同じ所に理由と一緒に出す。返事を待つ商品は、数だけを出す。
- 名前だけが同じ品も候補に出る。同じ物なら結び、別の物なら「レジだけに置く」を押す。押すまで、その商品はレジに作られない。「レジだけに置く」をやめるときは、商品に結ぶ。
- 下絵 45 の窓「レジの売価を、アプリに合わせますか」の「新しいレジ」の列は、値札がまだの商品で「レジは変わらない」と見ている。貼ってある額に直し、`src/ui/check/confirm.mjs` の期待も一緒に直す。
