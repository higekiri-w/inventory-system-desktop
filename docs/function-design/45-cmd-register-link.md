# レジとの接続（鍵・店舗・通信の部品）

> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **決めた理由**: [Square の ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D1・D10、[D-216](../decision-log.md)
> **状態**: 実装済み。画面は [58](58-ui-register-link.md)
>
> 対応仕様: REQ-905

## 45.1 持つもの

店の PC のアプリが、店の Square の 1 つの店舗につながり続けるための部品。商品を送る処理（L3）と会計を読む処理（L4b）は、この部品だけを通して Square と話す。この文書の「鍵」は、Square の Access Token のことで、画面と手順書では「アクセストークン」と書く。

| 置き場（`src-tauri/src/` から） | 責任 |
|---|---|
| `io/secret_store.rs` | 鍵を Windows の資格情報に書く・読む。Square を知らない |
| `io/clipboard.rs` | コピーの中身が貼った鍵と同じなら空にする |
| `io/square_api.rs` | Square の宛先・版・認証の header・送れる操作・送り直し・失敗の分け方。DB を知らない |
| `biz/register_link.rs` | つないだ店舗の記録、鍵と店舗の確かめ、L3・L4b に渡す `Link` |
| `cmd/register_link_cmd.rs` | 画面の 4 つの command |

## 45.2 決まり

### SPEC-LINK-D1　店の自分のアプリの鍵を 1 回貼る

店の Square のアカウントで Developer Console に入り、店の名義のアプリを 1 つ作る。その本番の Access Token を、店の PC のアプリに 1 回貼る。開発者は鍵を受け取らない（owner の決定、repo 外の回答台帳 TD-1932）。

- **理由**: 公式の文書は、自分のアカウントだけを使う連携ならこの鍵を本番で使ってよいとし（[Access tokens](https://developer.squareup.com/docs/build-basics/access-tokens)）、期限は無いと書く（[本番移行](https://developer.squareup.com/docs/oauth-api/movetoprod)）。sandbox の鍵でも、状態の応答に期限の欄は無かった（2026-12-26）。だから、店の人がふだんすることは無く、期限の前の知らせも要らない。
- **限界**: この鍵は店の Square の全部の操作ができ、権限を絞れない。返金と客の情報も入る。アプリは SPEC-LINK-D5 の一覧に在る操作しか送らないが、鍵そのものが漏れたときの範囲は狭まらない。だから、つなぐたびに Developer Console の「Replace」で鍵を作り直す。前の鍵は、どの PC に残っていても、すぐ使えなくなる（[Square の担当者の回答 2026-11-13](https://developer.squareup.com/forums/t/app-integration-removal/28484)。試してはいない）。
- **読み方が残る所**: 同じ本番移行の頁は、「Partner developers」が、自分のアプリを使う店に鍵を求めることを禁じる。店が自分のアプリを作り、店の PC にだけ貼る形は当たらないと読んだ。Square に確かめた答えではない。

### SPEC-LINK-D2　鍵は Windows の資格情報だけに置く

- 種類は `CRED_TYPE_GENERIC`、範囲は `CRED_PERSIST_LOCAL_MACHINE`（同じ PC の同じ Windows の利用者だけが読め、再起動の後も残る）。名前は `InventorySystem/Square/production`。開発用の build は末尾を `sandbox` にする。
- DB・バックアップ・設定・状態の file・診断ログ・操作ログ・画面に出る文のどれにも書かない。バックアップは DB の写しなので、鍵が DB に無ければバックアップにも USB メモリにも入らない。
- 鍵は型 `Secret` で持つ。`Debug` は `***` を出し、`Display` と `Serialize` を持たない。認証の header には秘密の印（`set_sensitive`）を付ける。
- 画面から受け取るのは、貼ったときの 2 回（確かめる・つなぐ）だけで、画面へは返さない。
- Windows 以外の build は、鍵もコピーの中身も memory の中の代わりを使う。試験と開発のためで、店には配らない。

### SPEC-LINK-D3　つなぐ店舗は 1 つに決め、使うたびに確かめる

- つないだ店舗は `app_settings` の key `register_link` に持つ（形は [app_settings の節](../db-design/tracking-system-tables.md)）。鍵ではないのでバックアップに入ってよい。別の PC にバックアップを戻すと、店舗の記録は在り、鍵が無い。だから貼り直しを求め、同じ店舗だけを受け付けられる。
- 記録が在るときは、その店舗が見える鍵だけを受け付ける。別の店舗へ替える道は作らない。1 つの DB は 1 つの店舗にだけつなぐ。
- 記録が在るのに読めないときは、「まだつないでいない」とみなさず、DB の失敗としてつながない。鍵を貼り直しても直らない。
- L3・L4b は、ひとまとまりの仕事を始めるたびに `open` を呼ぶ。`open` は店舗の一覧を 1 回読み、記録の店舗が営業中で見えることを確かめてから `Link` を返す。前に確かめた結果を覚えておく仕組みは持たない。復元や貼り直しの後も、次の仕事が自分で確かめ直す。
- 設定の更新（38 §38.3）から `register_link` は書けない。

### SPEC-LINK-D4　本番と試験の宛先は build で決まる

`host(release: bool)` が、release の build には `https://connect.squareup.com`、開発用の build には `https://connect.squareupsandbox.com` を返す。設定・環境変数・画面から替えられない。`reqwest` は環境変数の proxy を読むので、`no_proxy()` で止める。店に配る MSI は試験の環境を知らないので、取り違えようがない。試験の鍵を店のアプリに貼ると、Square が 401 で断る。別の宛先へ移す応答（redirect）には従わない。

### SPEC-LINK-D5　送れるのは一覧にある操作だけ

- 要求の型は `Request { path, query, body }` の 1 つ。`body` があれば POST、無ければ GET で、ほかの method は作れない。
- 送れるのは、一覧 `ALLOWED` に `(GET か POST, path)` の組で在る操作だけ。組が無ければ書き間違いなので、送らずに panic する。path だけでは足りない。`/v2/payments` と `/v2/refunds` は、GET なら一覧を読み、POST なら支払いと返金を行うからだ。
- L1 の一覧は `(GET, /v2/locations)` だけで、L3 が商品の読取りと 1 点の更新、L4b が注文・支払い・返金の読取りを足す。支払いを作る、返金する、品を消す操作は入れない。
- 入れてよいのは、同じ中身をすぐ送り直しても結果が増えない操作だけ。読取りと、送信を識別するキー（idempotency key）を中身に持つ更新が当たる。送り直しでは、呼ぶ側が渡したキーと中身を変えない。
- 個人の鍵でしか使えない API（Webhook Subscriptions・Events）は入れない。45.7 の乗り換えができなくなる。
- 全部の要求に `Square-Version: 2026-12-16` を付ける。sandbox の試しに使った版で、定数 1 か所に置く。
- 店舗の一覧（鍵の確かめと `open`）は 1 回だけ送る。人が待っているか、次の回が自分で試し直すからだ。
- `Link::call` は、429、5xx、つながらない、応答が来ない、のときだけ送り直す。初めの 1 回と、1 秒・2 秒・4 秒（それぞれ 0〜1 秒のずれを足す）あけた 3 回で終える。つなぐのを 5 秒、応答の本文を読み終えるまでの 1 回の全体を 30 秒で切る。全体の期限は要求ごとに付ける。client に付けると、応答を待つ間と本文を読む間を別々に測る。会計の読取りも商品の送信も、同じ待ち方になる。
- `Link::call` は、呼ぶ側が出してよい時刻の範囲（`within`）を渡したら、初めの回も送り直しも、要求を組み立て終えて出す直前に、`now` の返す UTC の時刻がその中に在るかを見る。`now` は呼ぶ側が渡す。製品は `Utc::now`、試験は合成の時計。範囲は両端を含む。外なら出さず、そこまでの結果で終える。届いたかもしれない回が 1 回でもあれば `Unanswered`、無ければ `NotSent`。PC が眠っていた場合も、時計が戻った場合も、これで止まる。会計と、ほかの読取りは `None` を渡す。

### SPEC-LINK-D6　失敗は 4 つに分ける

| `CallError` | いつ | 呼ぶ側がすること |
|---|---|---|
| `NeedsReconnect` | 401 | その回をやめる。画面はつなぎ直しを案内する |
| `Refused { status, errors }` | 401・429 を除く 4xx。`errors` は Square の `category`・`code`・`field` | 中身を直す、または読み直す（版の競合を含む） |
| `NotSent` | 出した回の全部が、つなぐ前の失敗か 429 だった（`within` の外で、1 回も出さなかったときを含む） | この `call` では届いていない |
| `Unanswered` | 届いたかもしれない回があり、成功で終わらなかった | 届いたかは分からない。更新なら、同じキー・同じ中身のまま後で確かめる |

届いたかもしれない回とは、送った後の切断・時間切れ、5xx、別の宛先へ移す応答（3xx）、読めない成功の応答のことだ。1 回でもあれば、その後は成功のほかの全部を `Unanswered` にする。

`NotSent` が言うのは、その 1 回の `call` のことだけだ。前の `call` が届いたかは、送信の行を持つ呼ぶ側が見る（L3a の設計 37 の SPEC-RITEM-D5・D6）。どちらかを取り違えると、L3 が送信の行を消し、別のキーで品を 2 つ作りうる。

診断ログには、GET か POST か、path、HTTP の status、`code` だけを書く。query、応答の本文、`detail`、鍵は書かない。

### SPEC-LINK-D7　つながったら、コピーの中身を空にする

- 鍵はブラウザーからコピーして貼る。`connect` が成功した後、コピーの中身（クリップボード）の文字が貼った鍵と同じときだけ空にする。違う物が入っていれば触らない。比べるときは、前後の空白を除く。
- クリップボードを開いたまま、読む・比べる・空にするを続けて行う。その間はほかのアプリが中身を替えられないので、別の物を消すことは無い。画面の側の `navigator.clipboard` では、読むのと消すのが別々になる。
- ほかのアプリが開いていれば、50 ミリ秒ずつあけて 5 回まで試す。空にできなくても、つながったことは変えず、鍵が残ったかもしれないことを画面へ返す。そのときだけ、画面が別の文字をコピーするよう案内する。
- Windows のコピーの履歴（Win+V）と、ほかの PC との共有に入った分は消えない。[配布の手順書](../msi-distribution-runbook.md)の「Square に接続する」が、共有を先に切り、別の文字をコピーし、終わりに履歴を消す。

## 45.3 関数

```text
// io/secret_store.rs
fn parse(text: &str) -> Option<Secret>          // 前後の空白を除き、空・1024 文字超・ASCII の見える字以外を断る
fn save(target: &str, secret: &Secret) -> std::io::Result<()>
fn load(target: &str) -> std::io::Result<Option<Secret>>   // 無いことは Ok(None)、読めないことは Err

// io/clipboard.rs
fn clear_if_same(secret: &Secret) -> std::io::Result<()>   // Err なら、鍵が残ったかもしれない

// io/square_api.rs
fn host(release: bool) -> &'static str
fn Client::open_shops(&self) -> Result<Vec<Shop>, CallError>   // 営業中の店舗（`status` が `ACTIVE`）だけ。送り直さない

// biz/register_link.rs
fn LinkState::new(release: bool) -> LinkState   // default() は new(!cfg!(debug_assertions))
fn check_key(db: &Mutex<DbConnection>, state: &LinkState, key: &str) -> Result<KeyShops, LinkError>
fn connect(db: &Mutex<DbConnection>, state: &LinkState, key: &str, shop_id: &str) -> Result<bool, LinkError>  // コピーの中身に鍵が残ったかもしれなければ true
fn current(db: &Mutex<DbConnection>, state: &LinkState) -> Result<Option<LinkView>, LinkError>
fn recheck(db: &Mutex<DbConnection>, state: &LinkState) -> Result<Option<LinkView>, LinkError>
fn open(db: &Mutex<DbConnection>, state: &LinkState) -> Result<Link, LinkError>
```

`LinkState` は managed state に 1 つ置き、宛先、資格情報の名前、待ち時間（2 つの期限と、送り直しの間）、最後の問題 `problem` を持つ。`new` が、宛先と名前を引数から、待ち時間を定数から入れる。製品が置くのは `LinkState::default()` だけ。試験は、同じ 3 つに偽の Square の宛先・試験ごとの名前・短い時間を入れる。この 3 つを差し替える口は、ここだけにする。

DB の Mutex は、記録を読む間と書く間だけ取り、通信の間は放す。

**check_key**: 何も保存しない。鍵の形を見て、店舗の一覧を読み、営業中の店舗だけを選ぶ。記録が在ればその店舗だけを返し、選んだ中に無ければ「前につないだ店舗を確認できない」として断る。違う店の鍵のときも、その店舗が営業中でないときも、これに当たる。記録が無ければ、選んだ店舗から、事業者と店舗の名がどちらも空の物を除いて返し、1 つも無ければ断る。名が無いと、店の人が自分の店かを確かめられず、つなぐと後から替えられないためだ。

**connect**: `check_key` と同じことをもう一度行い、`shop_id` が返る店舗の中に在ることを確かめる。次に DB の lock を取り、その中で記録を読み直す。通信の前と後で店舗の記録が替わっていれば、鍵も記録も書かずに断る。見るのは記録だけで、同じなら、確かめた店舗をそのまま書いてよい。鍵を資格情報に、続けて記録を DB に書き、lock を放す。終わりに `problem` とコピーの中身を空にする（SPEC-LINK-D7）。鍵を書けなければ、記録を書かずに失敗を返す。記録を書けなければ、店舗の記録は前のまま残る。初めてなら「まだつないでいない」ままで、もう一度貼れば続けられる。復元の時に、つなぐ途中の要求そのものを止めるのは L8 が持つ。

**current**: 通信しない。記録が無ければ `None`。鍵が無ければ `needs_reconnect`、鍵の置き場を読めなければ `unreachable`、在れば `problem` の値を添えて返す。

**recheck**: 設定の画面が、開いた時の本当の状態を見せるために使う。`current` だけだと、起動の後に 1 度も確かめていない間も「問題なし」になる。記録を 1 回だけ読み、`open` と同じ確かめをして、その回の結果を返事の `problem` にする。`open` と `current` を続けて呼ぶ形にはしない。`open` が記録を読めずに終わり、`current` が読めると、確かめていないのに「問題なし」と返すためだ。記録が無ければ `None`、鍵が無ければ `needs_reconnect` で、どちらも通信しない。DB の失敗は、そのまま返す。

**open**: 記録と鍵を読み、店舗の一覧を 1 回読む。`problem` を書くのは、`open` と `recheck` が使う同じ確かめと、`connect` だけ。仕事の途中で鍵が使えなくなったときは、次の `open` で画面の状態が替わる。

| 結果 | 返す値 | `problem` |
|---|---|---|
| 記録の店舗が営業中で見える | `Link` | 空 |
| 記録が無い | `NotConnected` | 変えない |
| 鍵が無い、401（でたらめの鍵で確かめた。`UNAUTHORIZED`）か 403、記録の店舗が見えないか営業中でない | `NeedsReconnect` | `needs_reconnect` |
| DB の失敗、記録を読めない | DB の失敗 | 変えない |
| 鍵の置き場を読めない、ほかの失敗の全部 | `Unreachable` | `unreachable` |

`problem` は memory だけに置く（43 §43.7 の `AutoBackupHealth` と同じ）。起動の後の最初の `open` が入れ直す。

## 45.4 L3・L4b への渡し方

```text
fn Link::location_id(&self) -> &str
fn Link::call(&self, request: &Request, within: Option<RangeInclusive<DateTime<Utc>>>, now: &dyn Fn() -> DateTime<Utc>) -> Result<serde_json::Value, CallError>   // 2xx の本文
fn Link::is_current(&self, conn: &DbConnection) -> Result<bool, DbError>
fn with_db<T>(db: &Mutex<DbConnection>, link: &Link, work: impl FnOnce(&mut DbConnection) -> Result<T, BizError>) -> Result<Option<T>, LinkError>   // DB を持つ間だけの仕事
```

`with_db` は、下の 3 の決まりを 1 か所に持つ。DB を持って `is_current` を見て、偽なら何もせずに `None` を返す。仕事の中の panic は、DB を持ったまま受けて `Db` にする。外で受けると、DB を使う画面が全部止まる。L3b と L4b の両方が使う。

1. 仕事のひとまとまりごとに `open` を呼び、終わったら `Link` を捨てる。
2. 要求に入れる店舗は `location_id()` だけを使う。応答の店舗が違えば保存しない。
3. 送る物を DB から選ぶ時と、結果を保存する時に、同じ lock の中で、先に `is_current` を見る。偽なら、送らず、書かずに、その回をやめる。`is_current` が見るのは店舗だけだ。同じ店舗の古いバックアップに戻したことは分からないので、L4b は読み始めの印と今の印が同じことも、保存する lock の中で見る。
4. 自分の thread か `tauri::async_runtime::spawn_blocking` の中で呼ぶ。`#[tauri::command(async)]` を付けた同期の関数は async の runtime の上で走り、そこで待つ通信をすると `reqwest` が panic する。
5. ページ送り、商品の更新を 1 件ずつにすること、送信のキーの保存は、L3・L4b が持つ。

## 45.5 command

**処理ステップ**: 4 つとも `register_link_cmd.rs` に置く。45.3 の同じ役の関数を 1 つ呼び、結果を下の型と文に直すところまでを、同期の関数 1 つにする。`async fn` は、それを `spawn_blocking` に渡すだけにする。

**シグネチャ**:

```text
async fn check_register_key(request: CheckRegisterKeyRequest) -> Result<RegisterKeyShops, CmdError>
async fn connect_register(request: ConnectRegisterRequest) -> Result<ConnectRegisterResult, CmdError>
async fn get_register_link() -> Result<Option<RegisterLinkView>, CmdError>     // current。通信しない
async fn check_register_link() -> Result<Option<RegisterLinkView>, CmdError>   // recheck。Square に 1 回確かめる
```

- 受ける: `CheckRegisterKeyRequest { key }`、`ConnectRegisterRequest { key, shop_id }`。どちらも `Debug` で鍵を出さない。
- 返す: `RegisterKeyShops { connected_before, shops: [{ id, seller, name }] }`、`ConnectRegisterResult { key_left_in_clipboard }`、`RegisterLinkView { seller, shop, problem }`。`problem` は `null`・`needs_reconnect`・`unreachable`。

| 失敗 | `kind` | 文 |
|---|---|---|
| 鍵の形が違う | `validation` | アクセストークンを読み取れませんでした。Squareの画面で、もう一度コピーして貼り付けてください。 |
| 401・403 | `validation` | このアクセストークンでは接続できません。Squareの画面で「Production」のアクセストークンをコピーしてください。 |
| 記録の店舗が、営業中の店舗の中に無い（違う店の鍵を含む） | `validation` | 前回接続した店舗を確認できません。Squareで店舗と営業状態を確認してください。 |
| 記録が無く、名の在る営業中の店舗も無い、`shop_id` が一覧に無い、確かめた後に記録が変わった | `validation` | 接続できる店舗が見つかりません。もう一度「確認」を押してください。 |
| ほかの通信の失敗の全部 | `internal` | Squareに接続できません。インターネット接続を確認して、もう一度お試しください。 |
| 資格情報に書けない | `internal` | アクセストークンをこのパソコンに保存できませんでした。もう一度お試しください。 |
| DB の失敗、記録を読めない | `internal` | ほかの command の DB の失敗と同じ文 |
| 処理が途中で落ちた | `internal` | レジとの接続処理を完了できませんでした。もう一度お試しください。 |

## 45.6 やらないこと

- **接続をやめるボタン**。PC の中の鍵を消しても Square の側では生きている。止めるのは Developer Console の「Replace」で、前の PC の鍵も一緒に止まる。
- 別の店舗への切替え。初めてつなぐときに違う店舗を選んだら、送受信がもう始まっているので、戻さずにアプリを閉じて管理者へ渡す。
- 2 つ以上の店舗、レジを選ぶ設定、レジ共通の trait。
- 混み具合を先に測って遅らせること。Square は上限の数を公表していないので、429 が来たら待つ。

## 45.7 ログインの形（PKCE）へ乗り換えるとき

今は作らない。Square がこの鍵の使い方を断るか期限を付けたとき、2 つ目の店が使うとき、店が権限を絞りたいときに乗り換える（TD-1932）。鍵に触るのは 45.1 の部品だけで、L3・L4b は `open` から受け取った `Link` しか知らない。だから、変わる所は次の左の列に収まる。

| 変わる所 | 変わらない所 |
|---|---|
| 鍵を得る所: `check_register_key` と `connect_register` の受け取り方、設定の画面の貼る欄 | `get_register_link`、事業者と店舗を見せて確かめる画面 |
| 保管の中身: 鍵 1 つから、使う鍵・更新の鍵・期限の 1 組へ。置き場は同じ | DB の全部。`register_link` の記録に、方式も期限も入っていない |
| `open` の中: 期限が近ければ、先に更新して保存してから `Link` を返す。更新の鍵は使い切りなので、更新は一度に 1 つにする。保存に失敗したら `NeedsReconnect` にする | `Link`・`Request`・`CallError`・`LinkState`・`is_current` と、L3・L4b の code |

- 使う鍵の期限は 30 日で、`Link` を持つのは 1 回の仕事の間だけなので、仕事の途中で更新する道は要らない。
- 乗り換えた後は、Developer Console の「Replace」で前の鍵を止める。
- 先に確かめる物は ADR の P5（本番で PC の中へ戻れるか）と、使う鍵・更新の鍵の 1 組が資格情報の上限 2,560 byte に収まるか。
