## 39. BIZ-12・IO-14: 商品をレジへ送り、レジの商品を読む（D-194 の L3b）

> 対応仕様: REQ-402
> 1 本目（SPEC-RSYNC-D1〜D4）は実装済みで、まだどこからも呼ばない。2 本目（D5・D6）は未実装。何を送るかと、結果の受け方は [37](37-biz-register-items.md)、鍵・店舗・送り直しは [45](45-cmd-register-link.md) が決める。ここは、その 2 つと Square の間をつなぐ。外の決まりは [Square の ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D2・D3 にある。

2 本の PR に分ける。1 本目は「1 回分」（SPEC-RSYNC-D1〜D4）で、製品のどこからも呼ばない。2 本目が時計と command（SPEC-RSYNC-D5・D6）を足し、本物のレジに書けるようになる。

### 置き場所

```
src-tauri/src/
  io/square_items/
    mod.rs        -- 読む・作る・直す・番号で読む
    translate.rs  -- Square の商品・税・単位と、37 の型の間の訳
  biz/register_sync.rs       -- 1 回分。DB と通信の順だけを決める
  cmd/register_items_cmd.rs  -- 時計と、画面が呼ぶ command（2 本目）
```

### 関数

```rust
// io/square_items。Request と CallError は io/square_api（45）の物。call は 45 の Link::call を包む
pub(crate) struct Kinds { .. }        // 在る税と単位の全部の番号と、その意味
pub(crate) struct Reading { pub items: Vec<RegisterItem>, pub kinds: Kinds, pub mark: String }
pub(crate) type Within = Option<RangeInclusive<DateTime<Utc>>>;            // 37 の Sending から、そのまま渡す
pub(crate) type Call<'a> = &'a mut dyn FnMut(&Request, Within) -> Result<Value, CallError>;

pub(crate) fn read(call: Call, location: &str, mark: Option<&str>) -> Option<Reading>; // 失敗したら None。何も渡さない
pub(crate) fn send(call: Call, location: &str, kinds: &mut Kinds, sending: &Sending) -> Answer;

// biz/register_sync
pub(crate) fn run_once(db: &Mutex<DbConnection>, state: &LinkState, opened: &mut bool, now: &dyn Fn() -> DateTime<Utc>) -> Result<bool, LinkError>; // 続けてよいか
```

受け渡す型は 37 の `io/register_item.rs`。`run_once` は、37 の失敗（`BizError`）を `LinkError::Db` にして返す。`DatabaseError` は中の `DbError` を、ほか（結んだ後の会計の求め直しが、額の大きすぎで断るとき）は文を `DbError::QueryFailed` に入れて渡す。`now` は、`next` と 45 の `Link::call` の両方に渡す。別々の時計だと、時刻の範囲を片方だけで外れる。45 の `ALLOWED` に、次の 3 つを `POST` で足す。`/v2/catalog/search`、`/v2/catalog/batch-retrieve`、`/v2/catalog/object`。番号を path に入れる操作は使わない。品を消す操作も入れない。`/v2/catalog/object` は、1 本目では `#[cfg(test)]` の中にだけ置く。製品の build は、呼ばれても書けない（45 の D5）。

### SPEC-RSYNC-D1　1 回分の順

1. `register_link::open(db, state)` で、店舗を確かめ、`Link` を受ける。通らなければ終わる。
2. DB を持って `is_current` と `last_read` を見て、放す。
3. `read` で読む。失敗したら、何も保存せずに終わる。
4. もう一度 DB を持ち、`is_current` を見て、37 の `read` に、読んだ物と、2 の `last_read` を渡す。読む間にバックアップを戻していれば、37 が何も保存しない。
5. 37 の `next` → `send` → 37 の `done` を 1 点ずつ繰り返す。`next` には、4 で保存した印を渡す。送る物が無くなるか、`done` が続けてよいと返さないか、4 が済んでから 60 秒たてば終わる。

- **読取りは、同時に 1 本だけ**（37 の「L3b に渡すこと」）。`run_once` を呼ぶのは時計の thread 1 本で、`opened` もその thread だけが持つ。「もう一度送る」の前に印で探す読取り（D5）も、この thread が行う。
- DB を持つのは、2・4 と、`next`・`done` の間だけ。どれも、先に `is_current` を見て、違えば書かずに終わる。通信の間は放す。DB を持つ間の panic は、その中で受ける（[71](71-mnt-backup.md) の MNT-01-D16 と同じ）。
- 60 秒で区切るのは、初めの 3,000 商品を送っている間も、レジの側の直しを 1 分ごとに読むためだ。読取りの時間を入れると、回線が遅い日に 1 つも送れない。
- どこで止まっても、送る前の行が DB に残る。アプリを閉じるとき、PC が眠るときの後始末は要らない。次の回が、37 の D5 のとおりに続ける。

### SPEC-RSYNC-D2　読む

1. 税と単位の全部を読む（`object_types` は `TAX`・`MEASUREMENT_UNIT`）。
2. 商品を読む（`object_types` は `ITEM`・`ITEM_VARIATION`、`include_deleted_objects` は true、1 ページ 1,000 件）。続きが無くなるまでたどる。5,037 点の全部で 11 ページ、6 秒だった（sandbox、2026-12-26）。

- **印**は `{"at", "kinds"}` の JSON で、この module だけが中身を読む。`at` は、初めのページの `latest_time`。PC の時計は使わない。次の始まりは `at` の 60 秒前にする。
- 全部を読むのは、アプリを開いて最初の 1 回（`opened` が偽の間）、印が無いか読めないとき、前に在った税か単位の意味が変わったとき。最初の 1 回は、60 秒より遅れて検索に出た直しや削除も、読み違えた税も拾う。意味で見るのは、店が税の率を直しても、商品の更新時刻は動かず、変わった分に出ないからだ。税か単位を消したときは、商品から番号が外れ、変わった分に出る（どちらも sandbox、2026-12-26。m の単位では試していない）。
- **消えた商品**は、`is_deleted` の `ITEM_VARIATION` の番号から、値の無い `RegisterItem` にする。消えたと言うのは `is_deleted` の物だけで、番号で読むときも同じ。`is_deleted` の `ITEM` は飛ばす。37 が持つのは、色ごとの番号だからだ。
- 消えていない `ITEM_VARIATION` は飛ばす。値は、親の `ITEM` から読む。
- 一覧の欄が無い応答は 0 件と読む。どのページでも `latest_time` か、商品・色の番号が無ければ、その回は失敗にする。続きのページの崩れた応答を 0 件と読むと、残りの商品に気づかず、もう 1 つ作るからだ。

### SPEC-RSYNC-D3　訳

**番号が在る商品は、必ず訳せる。** 知らない形の欄は、その欄だけを「無い」にする。1 つの商品のために全部の読取りを止めると、どの商品も送れなくなる。飛ばすと、同じ番号の商品を知らずにもう 1 つ作る。どちらも避けられ、店は、その商品の違いとして画面で見られる。

| 37 の欄 | Square の欄 | 作るとき・直すとき |
|---|---|---|
| `external_id` | 色（`ITEM_VARIATION`）の `id` | — |
| `mark` | 色の `user_data` | 作るときだけ `product_code` を入れる |
| `name` | 商品の `name` をそのまま（前後の空白は、Square が取る。37 の型）。`shared` なら、色の名前を空白でつなぐ | 商品の `name`。色の名前は、作るときだけ「定価」にする |
| `price_yen` | 店舗ごとの決め方か額が在ればそれ、無ければ色の物。円でない、額が無い、会計で決める形（`VARIABLE_PRICING`）なら `None` | 読んだ所と同じ所に入れる。`FIXED_PRICING`・`JPY` |
| `tax_rate` | 商品の `is_taxable` が false なら `"0"`。`tax_ids` が 1 つで、その意味が 10% か 8% なら、その率。ほかは `None` | `"0"` は `is_taxable` を false、`tax_ids` を空。ほかは true と、その番号 1 つ |
| `jan`・`sku` | 色の `upc`・`sku` | 空なら欄ごと外す |
| `meter` | 色の単位が `METRIC_METER` なら true | 作るときだけ入れる |
| `shared` | 商品の中の色が 2 つ以上 | — |

- 税の意味は、有効（`enabled`）で、内税（`INCLUSIVE`）の 10% か 8% だけに付ける。率は `10.0` の形で返るので、数として比べる。作るときに使う m は、小数 2 桁以上の物だけ。
- 直すときは、読んだ商品の全体から、`seen` と `body` が違う欄だけを替えて返す。色を省くと、その色が消える。

### SPEC-RSYNC-D4　送る

| `Step` | すること |
|---|---|
| `Create` | 商品 1 つと色 1 つを、`send_key` で作る |
| `Update` | 番号で読む → `seen` と違えば書かずに `NotWritten` → 同じなら、読んだ版を付けて全体を送る |
| `Look` | 番号で読み、`NotWritten` を返す |

「番号で読む」は `batch-retrieve` の 2 回で、色を読んでから、その親の商品を読む。消えた物も含めて頼む。頼んだ番号が応答に無いか、親の中に色が無ければ（店がほかの商品へ移した）、下の表の「ほか」になり、次に色から読み直す。

**税と単位**は、店に作らせない。要る物が無ければ、その商品を送る前に 1 つ作る。先に全部は作らない。使わない 8% の税が、店の Square に並ぶからだ。

- アプリが作る税は「消費税10%」「消費税8%」、内税。その 10% だけを、金額だけ打った会計にも付ける（owner の決定、TD-1970）。付けないと、レシートの消費税に、その分が入らない。8% には「付けない」と書いて送る。書かないと「付ける」になるからだ。単位は m で、小数 2 桁（1 cm）。同じ意味の物が 2 つ在れば、番号の小さいほうを使う。
- 店が先に作った物が在れば、それを使う。Square は m の単位を 2 つ作らせないので、桁の足りない m が在れば、作るのを断られて、その商品が `refused` で出る。
- 作れたら `Kinds` に足して続ける。失敗なら、下の表で、その商品の答えにする。

**`Answer` の決め方**。番号で読む要求、商品を書く要求、税と単位を作る要求の失敗の、どれにも同じ表を当てる。

| 45 の結果 | `Answer` | 取り違えると |
|---|---|---|
| 2xx で、頼んだ番号・版・値がそろっている | 書けば `Accepted`、読めば `NotWritten` | 番号を見ないと、ほかの色の値を、届いた値とみなす |
| `Refused` の `status` が 400（`errors` の `code` に `VERSION_MISMATCH` が在る版の競合を除く） | `Refused`。ただし、税の一覧を読み直し、送った税の番号が無ければ `NotSent`、読み直せなければ `Unknown` | 消えた税を `Refused` にすると、次の回で直る物に「もう一度送る」が要る |
| `NeedsReconnect`・`NotSent` | `NotSent` | `Refused` にすると、鍵を貼り直した後も、商品ごとに「もう一度送る」が要る |
| ほかの全部（`Unanswered`、版の競合、400 のほかの 4xx、番号か版の無い 2xx） | `Unknown` | **書く要求で `Refused` か `NotSent` にすると、2 つできる。** 読む要求で `NotSent` にすると、同じ商品が毎回先頭に戻り、ほかの商品が届かない。版の競合をその場で読み直しても、競合が続けば同じ |

店の全体の 403 は、次の回の `open` が止める（45 §45.3）。税が一覧に在るかだけを見るのは、外税などの使わない税が付いた商品の拒否まで `NotSent` にすると、毎回そこで終わるからだ。

### SPEC-RSYNC-D5　時計（2 本目）

時計は、商品だけの thread を 1 本足す。バックアップの時計と、会計を読む時計（[28](28-io-square-sales.md) の SPEC-SQR-D6）とは分ける。

- 分けても取り合わない。DB の lock は、通信の間は放す。バックアップが PC の中の控えをとる間は、この時計も画面と同じように待つ。Square が 1 つずつしか受けないのは商品の更新で、書くのはこの thread だけだ。
- 1 本にまとめると、USB メモリの写しや、返事の無い送信（長くて 2 分あまり）が、ほかの仕事を待たせる。どちらを先にするかの決まりも要る。
- 5 秒ごとに起きる。前の回の終わりから 60 秒たったか、これから送る商品が在れば（37 の `differences`。通信はせず、新しい候補が在るときだけ DB に書く。返事を待つ商品は数えない）、1 回分を動かす。前の回が続けてよいと返さなかったとき、一度も読み終えていない間、D6 の「送り始める」を押す前は、60 秒ごとだけにする。
- 画面からの「今読む」は、同じ thread を起こすだけにする。command の側では読まない（D1）。
- 「もう一度送る」の command は、37 の `retry` を呼ぶ。一度も読み終えていなければ、読み終わるまで待つよう返す。「レジに在るか分からない」の商品だけは、先に色を印（`user_data`）で探す。検索に遅れて出る品を、2 つ作らないためだ。探すのは時計の thread で、1 回分の切れ目に行い、command は答えを待つ。続けて送っている間は、ふつう長くて 1 分ほど待つ。
  - 探し方は D2 の 2 と同じで、続きが無くなるまで読む。初めのページだけを見ると、もう結んだ品しか無いときに、次のページに在る品をもう 1 つ作る。
  - 読み終えた物から、もう結んだ品と「レジだけに置く」の品を除く。0 件のときだけ `retry` を呼ぶ。残れば、番号で読んで 37 の `read` に渡す。`read_to` と `started` は、どちらも探す前に見た `last_read` にする。
  - `retry` か `read` を呼ぶ前に、同じ lock の中で、店舗（`is_current`）、`last_read`、その商品の送信の行が、探す前と同じことを見る。違えば何も書かず、もう一度確かめるよう返す。探す間にバックアップを戻すと、戻す前に押した答えで、もう 1 つ作るからだ。
  - 検索か読取りが失敗したら、行を残し、つながらないと返す。
- 時刻の予約はしない。PC が起きれば、次の 5 秒で動く。つながらない日は、60 秒ごとに店舗の確かめで終わり、送る物は違いとして残る。
- `NotConnected` なら、通信もしない。

### SPEC-RSYNC-D6　本物のレジに書き始める前の守り（2 本目）

書き始めるまでに、次の 4 つが順に止める。

| 守り | 何を止めるか | 持つ所 |
|---|---|---|
| 宛先は build で決まる | 開発用の版が本番に書く | 45 の D4 |
| つないだ記録が無ければ、`open` が `NotConnected` を返す | 初期投入の照合が終わる前に送る。[手順書](../initial-load-runbook.md)の流れ 3 の手順 10 まで、鍵を貼らない | 45 の D3 |
| 一度も最後まで読んでいなければ、`next` が何も返さない | 在る品をもう 1 つ作る | 37 の D5 |
| **初めの 1 回だけ、数を見せて人が押す**（owner の決定、TD-1972） | 違う店、試しの DB、古いバックアップのまま、大量に作る | ここ |

最後の守りは、つないで全部を読んだ後に、「新しく作る商品 3,012、レジに在って結べた商品 0、確かめる商品 5」のように数を出し、「レジへ送り始める」を押すまで `next` を呼ばない。押したことは `app_settings` の key `register_items_started` に置き、設定の更新からは書けない。バックアップに入るので、押す前のバックアップを戻したときだけ、もう一度聞く。アプリには品を消す操作が無く、間違えて作った品は、Square の画面で 1 つずつ消すことになるからだ。

### 初めの大量の送信

3,000 商品で約 23 分の見込み。1 点の登録 0.46 秒（商品が 5,000 点在る sandbox、2026-12-26）から計算した。間の読取りは 1 分に 1 秒ほどになる。

- 途中で直した売価と、登録した商品は、いま送っている 1 点の次に届く（37 の D5）。返事を失った物は、ほかの全部の後になる。
- 会計は止まらない。Square が 1 つずつに限るのは商品の更新で、注文と支払いは別だ。
- Square は、上限の回数を公表していない。429 は 45 が待つ。
- 送っている間に Square の画面で商品を直すと、混み合いで断られうる。手順書に、終わるまで Square の画面で商品を直さないと書く（2 本目）。

### 受け入れる穴

- どの商品にも共通の理由で 400 が続くと、商品が 1 つずつ止まる。誤った値は書かれない。L3c に、止まった商品をまとめて「もう一度送る」を渡す。
- 「レジに在るか分からない」の商品が、届いているのに印でもまだ見つからない間に「もう一度送る」を押すと、2 つできる。作った直後の商品は、印の検索にも変わった分にも、0.3〜0.8 秒で出た（sandbox、3 回。TD-1953）。
- 60 秒より遅れて検索に出た直しと削除は、ほかの商品も変わっていると、次にアプリを開くまで分からない。
- 作る送信の返事を失ってから 7 分の間に、店が税を作り直すと、同じキーで中身が変わる。Square は 400（`IDEMPOTENCY_KEY_REUSED`）で断り、商品は 1 つで、初めの値のまま（sandbox で、作った直後に送り直した。TD-1953）。届いていれば、次の読取りで結ばれる。
- 同じ 1 分の中で、アプリと Square の画面の両方から同じ商品を直し、店の側が税を替えるか、別の色を足すと、店の側の直しに気づかずに書くことがある。
- 店が 1 つの前提で、商品がどの店舗で使えるかは見ない。店舗が 2 つになったら、設計から見直す。
- 読取りは通るのに、書く要求だけが長く断られると、1 分に 1 商品ほどずつ「レジに在るか分からない」が増える（前の模型の参考値で、30 分に 25 商品。今の決まりでは未実測）。Square の全体が止まったときは 1 商品で済む。
- m でも個数でもない単位の商品と、店が m の単位を消した商品は、`meter` が false になる。名前と JAN が同じなら、個数の商品と結ばれうる。会計の側は、単位の違いを店に聞く（28 の D5）。
- アーカイブした商品は、在る商品として扱う。売価を送っても、アーカイブのまま（sandbox で、API で付けた物。画面で付けた物は試していない。TD-1953）。
- 在庫の追跡がオンの商品を、オフに直さない。アプリが作る商品はオフになる。店が先に作った商品は、P14 の端末の答えで決める。

### やらないこと

| やらないこと | 担当 |
|---|---|
| 画面、違いの選び方の見せ方 | L3c |
| 復元のときに `forget_base` を呼ぶこと。時計の回と、印で探す読取りが終わるのを待ってから DB を替えること（送っている最中の 1 件が、戻した後に届くため） | L8 |
| 画像・分類・在庫の数を送ること。まとめて送る API | 作らない |
| 会計を読む時計 | L4b の 2 本目 |

### 出所

公式の文書（2026-12-26 に読んだ）: [商品の検索](https://developer.squareup.com/reference/square/catalog-api/search-catalog-objects)・[番号でのまとめ読み](https://developer.squareup.com/reference/square/catalog-api/batch-retrieve-catalog-objects)・[1 点の更新](https://developer.squareup.com/reference/square/catalog-api/upsert-catalog-object)・[更新の決まり](https://developer.squareup.com/docs/catalog-api/update-catalog-objects)・[変わった分の読取り](https://developer.squareup.com/docs/catalog-api/webhooks)・[削除](https://developer.squareup.com/reference/square/catalog-api/delete-catalog-object)・[エラー](https://developer.squareup.com/docs/build-basics/general-considerations/handling-errors)。試しは ADR の「Square の挙動」。
