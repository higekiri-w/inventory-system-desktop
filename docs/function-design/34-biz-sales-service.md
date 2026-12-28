## 19. BIZ-05: レジの会計（D-194 の L4a）

レジで完了した会計を保存し、行ごとの結論と、日と月の和を求める。通信・画面・command は持たない。表は [レジの会計](../db-design/register-tables.md)、外の決まりは [SPEC-SQ-D4・D5・D8・D9](../adr/2026-12-18-square-register.md) にある。

### 置き場所

```
src-tauri/src/
  io/register_document.rs      -- adapter が渡す型と新旧の比較。io は biz を呼べないので、ここに置く
  db/register_sales_repo.rs    -- 6 つの表の読み書き。符号・日・品の判断をしない
  biz/register_sales/
    mod.rs      -- 読取りと店の答えの入口、settle
    outcome.rs  -- 行の結論（DB を読まない）
    book.rs     -- 集計する日の決まりと、期間の和
    stock.rs    -- 在庫の側へ渡す読取り
```

レジを差し替える trait、レジを選ぶ設定、レジの種類の欄は作らない。

### adapter が渡す型

```rust
pub struct RegisterDocument {
    pub external_id: String, pub version: Option<i64>, pub updated_at: String, pub body: DocumentBody,
}
pub enum DocumentBody { Sale(SaleBody), Payment(PaymentBody), Refund(RefundBody) }

pub struct SaleBody {
    pub state: SaleState,             // Open | Completed | Canceled
    pub completed_at: Option<String>, // Completed なら必ずある
    pub late_entry: bool,             // 紙から後で打った印
    pub lines: Vec<LineBody>,
}
pub struct LineBody {
    pub line_id: String,              // 会計の中で一意
    pub direction: Direction,         // HandedOver | Returned
    pub original: Option<OriginalLine>, // Returned だけ。会計の番号と、分かれば行の番号
    pub item_id: Option<String>,      // レジ側の商品の番号。金額だけなら None
    pub name: String, pub jan: Option<String>,
    pub quantity: String, pub unit: RegisterUnit, // レジの書いた文字のまま。Count | Meter | Other(名前)
    pub amount_yen: i64, pub discount_yen: i64,   // 割引の後の税込額と、割引額。どちらも 0 以上
}
pub struct PaymentBody {
    pub state: MoneyState,            // Pending | Settled | Failed
    pub created_at: String,           // レジが記録を作った日時。後から動かない
    pub sale_id: Option<String>, pub amount_yen: i64, pub method: Option<PaymentMethod>, // None = 不明
    pub offline: bool, pub device_at: Option<String>, // オフラインの印と端末の時刻
}
pub struct RefundBody {               // amount_yen は 0 以上。負にするのは sale_payments に書くとき
    pub state: MoneyState, pub created_at: String,
    pub sale_id: Option<String>, pub amount_yen: i64, pub method: Option<PaymentMethod>,
}
pub enum PaymentMethod { Cash, Card, Voucher, Other(String) }
```

日時は RFC 3339 の文字で受ける。今の `chrono` は serde の機能を入れていないので、依存を変えずに JSON へ書くためだ。レジの状態の名前、版の付き方、行の番号を一意にすること、紙の印の見分け方は、adapter が片付けてから渡す。完了の後に会計を取り消せるレジなら、adapter がその取消を、戻りの会計と返金に直して渡す。

### 在庫の側へ渡す型

```rust
pub struct LineKey { pub sale: String, pub line: String }
pub struct DaySpan { pub from: Option<NaiveDate>, pub to: NaiveDate } // None = 始まりが分からない
pub struct SaleEffect {              // 会計と品ごとに 1 つ
    pub sale: String, pub lines: Vec<LineKey>, pub no: i64, // no は sales.no
    pub product: String, pub delta: i64, pub day: DaySpan,
}
pub struct OpenLine { pub line: LineKey, pub no: i64, pub day: DaySpan, pub reason: AskReason } // まだ決まらない行
```

`AskReason` は、`sale_lines.ask_reason` の 4 つ。

### 決まり

**SPEC-REG-D1 保存と、新旧の決め方。** adapter は、会計・支払い・返金を全部読み終えてから渡す。芯はその 1 回分を 1 つの transaction で保存し、同じ transaction で読み終えた印を進める。どれか 1 件でも失敗したら、その回の記録も印も残らず、次に同じ範囲を読み直す。1 日に数十件なので、これで足りる。

同じ番号の記録は、前より古い内容を断り、ほかは置き換える。新旧は、完了・成立した内容か、版、更新日時の順に比べる。版の無い内容は、版のある内容より古い。更新日時は小数 9 桁まで比べる。比べるのは `io/register_document.rs` の `Age` 1 つで、読めなかった記録の日を消すとき（[28](28-io-square-sales.md) の SPEC-SQR-D4）も同じ物を使う。

- 完了・成立した内容は、会計なら Completed、支払いと返金なら Settled だ。これを一番先に比べるので、完了は未完了や取消に戻らない。
- 新旧が同じなら、後から読んだほうで置き換える。この場合を除けば、届く順で結果は変わらない。

**SPEC-REG-D2 行の結論。** 符号を決めるのはここだけだ（INV-1a）。店の答えがあれば、その品と、符号の付いた数にする（符号は SPEC-REG-D7 で確かめる）。無ければ次の順で決める。

| 行 | 結論 |
|---|---|
| 渡した行で、商品の番号が無いか、品との対応が無い | 未決（`unknown_item`） |
| 戻った行で、元の行の番号がある | 元の行の品を使う。元の行が動かない行なら動かない。元の行にできるのは、完了した会計の渡した行だけだ。それが無い、未決、品が 1 つに決まらないときは未決（`original_undecided`） |
| 戻った行で、元の行の番号が無く、商品の番号がある | その番号の品。対応が無ければ未決（`unknown_item`） |
| 戻った行で、どちらも無い（金額だけの返金） | 動かない |
| 品は決まったが、個か cm の整数に直せない、0、単位の種類が違う | 未決（`quantity_mismatch`） |
| 直した数量が `MAX_LINE_QUANTITY` を超える | 未決（`quantity_too_large`） |
| ほか | 渡した行は負、戻った行は正で動く |

- 数量は、小数の末尾の 0 を落としてから、今ある `parse_hundredths` で 100 倍の整数にする。長さはそのまま cm、個数は 100 で割り切れる値だけを受ける。丸めない（SPEC-UNIT-D2〜D4）。
- 上限は 1 行の数量だけで見る。在庫の和が大きすぎても、どの行のせいかは選ばない。
- 同じ元の行を指す返品どうしは照らさない。レジが受けた返品は、そのまま戻す。
- 未決でも額は入る。

**SPEC-REG-D3 集計する品・部門・数量。** 品は、上から先に当たるもので決める。未決の行でも同じだ。

1. 店の答えがあれば、答えの品。答えが 0 件か 2 件なら、品を決めない。
2. 戻った行で元の行が分かれば、元の行の品。
3. 商品の番号から分かる品。

部門は、行の品が決まったときの部門を 1 つ残し、品が同じ間は書き換えない。だから、商品を別の部門へ移しても、数だけを直しても、過去の部門別は動かない。品が替われば、その時の新しい品の部門になる。戻った行の品が元の行と同じ間だけは、集計のたびに、元の行に残した部門を見て使う。

受け入れる穴: 答えで品を替えている間に、前の品の部門を移し、それから前の品に戻すと、その行の額は移した先の部門に出る。めったに重ならない操作で、額と在庫は誤らない。元の販売の品がまだ分からない間（届いていないか、店がまだ答えていない）に商品の部門を移すと、返品の額の部門が後で変わる。これも額と在庫は誤らない。

数量は、品が 1 つに決まり、個か cm に直せたときの数。店の答えがあれば、答えの数の絶対値を使う。金額だけの返金、在庫が動かない行、2 品の答えは、数量を 0 とする。

**SPEC-REG-D4 受け払いの額。** 受け払いは、番号ごとに 1 回だけ数える。どの日に入れるかは SPEC-REG-D6 が決める。

| 受け払い | 額 |
|---|---|
| 成立した支払いと返金 | その額。会計が未完了・取消・未着でも、会計を指していなくても数える |
| 完了した会計の、まだ届いていない受取（`unlisted`） | 会計の行の和（戻りは負）から、成立した支払いの額を引き、残りが正なら、支払方法の分からない受取とする |

支払いの和が行の和より多ければ、支払いの額をそのまま使い、差は行の側に作らない。

受け入れる穴: 完了した会計の成立した支払いが、行の和より少ないまま増えないと、足りない額が `unlisted` に残る。失敗・処理中の支払いは引かないので、500 円の会計に失敗した 500 円しか無くても、500 円が残る。店が日を答えると、日が仮の会計の件数からは消えるが、この額は消えない。Square で起きる例は見つかっていない。会計の行の和の正の部分（負なら 0 円）と、成立した支払いの和が合うかを、P4 で確かめる。

**SPEC-REG-D5 売れた日の幅。** 在庫と棚卸しの側へ渡す。上から先に当たるものを使う。

| 会計 | 幅 |
|---|---|
| 店の日の答えがある | その日だけ |
| 紙から後で打った | 始まりは不明、終わりは記録した日 |
| 日が仮（オフラインの支払いがある、または `unlisted` がある） | 記録した日の 3 日前（端末の日がそれより早ければその日）〜記録した日 |
| ほか | 記録した日だけ |

端末の時計は、幅を広げるときにだけ使う。12/31 の 23 時 55 分の売上を、端末が 1/1 の 0 時 5 分と記すことがあるからだ（X31）。オフラインかどうかと端末の日は、支払いの状態を問わずに取る。

`unlisted` がある間は、残りの支払いがオフラインだったかが分からない。だから、日を仮のまま渡す。受け取るお金が無い会計（同額の交換、安い品への交換、返品）には `unlisted` が出ないので、支払いの行が無くても仮にしない。

3 日は、オフラインの注文が最長 72 時間送られないことがあるという[公式の文書](https://developer.squareup.com/reference/square/orders-api/search-orders)による。現金にも当たるか、据え置きの端末でも記録した日がつないだ後の日になるかは P2 で確かめ、違えばここを直す。

**SPEC-REG-D6 集計する日（店主の答えを待つ仮の決まり）。** `book` という 1 つの関数だけが決める。入れるお金は、必ずどれか 1 日に入る。

1. 会計の日は、店の日の答え、端末の日、記録した日の順に、あるものを使う。記録した日より後の端末の日は、時計の狂いなので使わない。
2. 支払いと返金は、レジが記録を作った日に入れる。作った日は後から動かないが、更新日時は成立の後も動くからだ。`unlisted` は会計の記録した日に入れる。このうち、会計の記録した日と同じ日のお金は、会計の日と一緒に動く。支払いと完了が日をまたげば、お金と品は別の日に出る。
3. 渡した行がある会計は、全部の行を会計の日に入れる。
4. 戻った行だけの会計は、成立した返金の額だけを、返金の日に商品と部門から引く。返金を日と番号の順に並べ、行の番号の順に、行の額まで割り当てる。数量と割引は、その行の額を初めて引いた日に 1 回だけ引く。0 円の戻り行は、返金を待たずに会計の日に引く。
5. 売れた日が仮の会計（紙から打った会計と、SPEC-REG-D5 で日が仮の会計）で、店がまだ日を答えていないものは、入れた日の `tentative_sales` に 1 件ずつ数える。額で見えない 0 円の交換も数える。

2 のとおりなので、年内に作った返金が年明けに成立すると、年内の日計がその額だけ減る。紙から年明けに打ち直した返品は、店が年内の日を答えれば、同じ日に作った返金も年内へ動く。

受け入れる穴: 端末の時計が過去へ大きくずれると、会計はその過去の日に入り、今日と今月には出ない。3 日などの幅で切ると、長く閉めた後に届いた会計まで動くので、切らない。日計が変わった日を示す L7 の画面で気づける。

4 で返金の額だけを引くのは、カードの返金が失敗して店がもう一度返したとき、商品別と部門別から 2 回引かないためだ。

店主の答え（記録した日と実際の日のどちらに入れるかと、1・2 の日でよいか。[ADR](../adr/2026-12-18-square-register.md) の「店で答えが変わること」）が違えば、`book` とその試験だけを直す。求めた日は保存しないので、移すデータは無い。

**SPEC-REG-D7 店の答え。** 行への答えは、動いた品と数の 0〜2 件。1 件なら渡した行は負、戻った行は正。2 件なら違う品で、片方が負、片方が正。品は登録済みで、数の絶対値は 1 以上 `MAX_LINE_QUANTITY` 以下。戻った行では、元の行と同じ品の戻りが、元の行の数より多ければ断る。元の行の数が分からない間と、品が違うときは比べない。日の答えは、記録した日より後を断る。

受け入れる穴: 元の販売の品か数がまだ分からない間に、店が返品の数を多く答えると、その答えは、元の販売の数が分かった後も残る。店が答えを直せば直る。

### 関数要求とシグネチャ

```rust
pub(crate) type ItemLinks = HashMap<String, String>; // レジ側の商品の番号 → product_code
/// 読取りを最後まで終えたこと
pub(crate) struct ReadEnd { pub mark: String, pub unreadable: Vec<DaySpan>, pub read_at: String } // 読み終えた印（中身は adapter だけが読む）、読めなかった期間、最後に成功した読取りを始めた時の PC の時刻（28 の SPEC-SQR-D6。芯は比べず、そのまま持つ）

pub(crate) fn receive(conn: &mut DbConnection, docs: Vec<RegisterDocument>, end: &ReadEnd, links: &ItemLinks) -> Result<(), BizError>;
pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<ReadEnd>, BizError>;

pub(crate) fn answer_line(conn: &mut DbConnection, line: &LineKey, moves: &[(String, i64)], links: &ItemLinks) -> Result<i64, BizError>;
pub(crate) fn answer_day(conn: &mut DbConnection, sale: &str, day: NaiveDate) -> Result<i64, BizError>;
pub(crate) fn withdraw_answer(conn: &mut DbConnection, answer: i64, links: &ItemLinks) -> Result<(), BizError>;

pub(crate) fn settle_open(tx: &Transaction, links: &ItemLinks) -> Result<(), BizError>; // 対応を足した側が呼ぶ
fn settle(tx: &Transaction, sales: &BTreeSet<String>, links: &ItemLinks) -> Result<(), BizError>;
fn book(sale: &BookedSale) -> Vec<Entry>;            // DB を読まない

pub(crate) fn sales_between(conn: &DbConnection, from: NaiveDate, to: NaiveDate) -> Result<SalesTotals, BizError>;
pub(crate) fn sale_effects(conn: &DbConnection, product: Option<&str>) -> Result<Vec<SaleEffect>, BizError>;
pub(crate) fn open_lines(conn: &DbConnection) -> Result<Vec<OpenLine>, BizError>;
```

### 処理ステップとエラー

**receive**: (1) 渡された記録を全部検査する。番号が空、日時が読めない、額が負、完了なのに完了の日時が無い、行の番号が会計の中で重なる、渡した行に元の行がある、のどれかなら `ValidationFailed`。(2) transaction を始め、1 件ずつ SPEC-REG-D1 で保存し、内容が変わった会計を集める。支払いは、前に指していた会計と、今指す会計の両方を集める。返金は行の結論に効かないので会計を集めない。支払いと返金は、会計の状態に依らず、`sale_payments` の自分の番号の 1 行を置き換える。(3) `settle` を呼ぶ。(4) `ReadEnd` の 3 つを `app_settings` に書く。(5) 確定する。error の文に、応答の中身や番号を入れない。

**answer_line・answer_day・withdraw_answer**: 答えの検査と、保存か取消を、1 つの transaction で行う。行の答えでは `settle` も同じ transaction に入れ、途中で失敗したら、答えも写しも元のまま残す。日の答えは写しに入らず、使うときに読むので、`settle` を呼ばない。

**settle**: 渡された会計に、その行を指す返品を持つ会計を加えて求め直す。元の行は渡した行だけなので、返品の先に返品は続かない。渡した行を先に書き、戻った行はその後に書く。完了した会計は `sale_lines`・`sale_moves` を作り直し、SPEC-REG-D3 の部門を、行の番号と品が同じ間は持ち越す。`sales` は消さずに書き直すので、番号 `no` は変わらない。完了していない会計には、この 3 つを作らない。`sale_payments` は `unlisted` の行だけを作り直す。

**settle_open**: まだ決まらない行がある会計を全部求め直す。レジの商品と品の対応を足した側（L3）が、対応の保存と同じ transaction で呼ぶ。`receive` は前と同じ内容の会計を飛ばすので、これを呼ばないと、先に読んでいた会計だけ在庫が動かない。

**sales_between**: 日計は同じ日を 2 つ、月計は初日と末日を渡す。日計・月計・日報の紙は、この 1 つの関数の結果を使う。

記録した日、端末の日、効いている日の答え、受け払いの日のどれかが期間に入る会計を、重複なく集める。会計ごとに、期間の外の返金も含めて `book` で割り当て、その後で期間を切る。`sales` に行が無い受け払いは、会計の番号が無い返金も含めて、受け払いの日に直に足す。

```rust
pub(crate) struct SalesTotals {
    pub total_yen: i64,                    // 受取 − 成立した返金
    pub methods: Vec<MethodTotal>,         // 支払方法（None = 不明）ごとの received_yen と refunded_yen
    pub products: Vec<GroupTotal<String>>, // 品（None = 決まらない）ごと
    pub departments: Vec<GroupTotal<i64>>, // 部門（None = 決まらない）ごと
    pub discount_yen: i64,                 // 行の割引の和。戻った行は引く
    pub gap_yen: i64,                      // total_yen − 商品別の和。返金待ちなどの差
    pub tentative_sales: i64,              // 売れた日が仮の会計の件数（SPEC-REG-D6 の 5）
}
pub(crate) struct GroupTotal<K> {
    pub key: Option<K>, pub amount_yen: i64,
    pub count_points: i64, pub length_cm: i64, // 個数と長さを足さない（SPEC-UNIT-D3）
    pub unmeasured_lines: i64,                 // 未決のまま、数量を個か cm に直せない行の数。行の額を初めて入れた日に 1 回だけ
}
```

足し算はすべて桁あふれを検査し、あふれたら `ValidationFailed` にする。途中までの和は返さない。

**sale_effects**: `sale_moves` を会計と品ごとに足し、0 になった組は出さない。

### やらないこと

| やらないこと | 担当 |
|---|---|
| レジの商品と品の対応の表。対応を足したら `settle_open` を呼ぶ。過去の会計の品と部門を動かさないように、過去の会計と今の会計で対応を渡し分ける。今の `ItemLinks` は番号ごとに品が 1 つなので、番号の転用を許すなら型から替える | L3 |
| レジとの通信の順、読む範囲、訳、形の壊れた 1 件、会計の番号が無い支払いの扱い。[28](28-io-square-sales.md) が決める | L4b |
| 据え置きの端末が、支払いの行の無い返品か交換をオフラインで受けると分かれば（P2）、会計の本文にその印を足すこと | L4b の後（P2 の答え） |
| 答える画面、答えの再送の見分け（INV-5）、根拠の種類。店が元の行の数を直すときは、その行を指す返品の数を並べて見せる（`sale_lines` を元の会計と行の番号で引けば出る） | L5 |
| 取り寄せの先払いと在庫外の商品を見分けること。それまでは、売るたびに `unknown_item` になり、店が「在庫は動かない」と答える | L5 |
| 数えた前か後かの判定、今の在庫、`inventory_movements` への反映。未送信の確かめより後に始めた読取りが、最後まで済んだかの記録（`ReadEnd` の `read_at` は PC の時刻なので、証しに使わない）。会計の番号 `no` と比べる境は、数えた値を保存する時でなく、数え始める前に取る | L6 |
| 商品名を添えた一覧、日報の紙、刷った版の記録。同じ日の短い切断も `tentative_sales` に入るので、年末の 1 件が埋もれない見せ方 | L7 |
| 復元したときの引継ぎ、消えた訂正の保存と、店が選ぶまでの候補。復元した先では `no` が別の会計に付くので、計数に残した境の番号も持ち越さない | L8 |
