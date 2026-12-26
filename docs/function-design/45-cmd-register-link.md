# レジとの接続（鍵・店舗・通信の部品）

> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **決めた理由**: [Square の ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D1・D10
> **状態**: 設計済み・未実装。SPEC-LINK-D1 の方式は owner の選択を待つ仮の案で、選択の後に ADR の D10 と一緒に決まる

## 45.1 持つもの

店の PC のアプリが、店の Square の 1 つの店舗につながり続けるための部品。商品を送る処理（L3）と会計を読む処理（L4b）は、この部品だけを通して Square と話す。

| 置き場（`src-tauri/src/` から） | 責任 |
|---|---|
| `io/secret_store.rs` | 鍵を Windows の資格情報に書く・読む。Square を知らない |
| `io/square_api.rs` | Square の宛先・版・認証の header・送り直し・失敗の分け方。DB を知らない |
| `biz/register_link.rs` | つないだ店舗の記録、鍵と店舗の確かめ、L3・L4b に渡す `Link` |
| `cmd/register_link_cmd.rs` | 画面の 3 つの command |

## 45.2 決まり

### SPEC-LINK-D1　店の自分のアプリの鍵を 1 回貼る（仮）

店の Square のアカウントで Developer Console に入り、店の名義のアプリを 1 つ作る。その本番の Access Token を、店の人が店の PC のアプリに 1 回貼る。開発者は鍵を受け取らない。

- **理由**: 公式の文書は、自分のアカウントだけを使う連携ならこの鍵を本番で使ってよいとし（[Access tokens](https://developer.squareup.com/docs/build-basics/access-tokens)）、期限が無い（[本番移行](https://developer.squareup.com/docs/oauth-api/movetoprod)）。期限も更新も無いので、店の人がふだんすることは無い。サーバーも要らない。
- **限界**: この鍵はアカウントの全部の操作ができ、権限を絞れない。アプリの側は SPEC-LINK-D5 の一覧にある操作しか送れない形にするが、鍵そのものが漏れたときの範囲は狭まらない。漏れたとき、PC を替えたとき、PC を捨てるときは、Developer Console の「Replace」で新しい鍵を作る。前の鍵はすぐ使えなくなる（[Square の担当者の回答 2026-11-13](https://developer.squareup.com/forums/t/app-integration-removal/28484)）。
- **退けた案**: PKCE は権限を絞れるが、本番で PC の中へ戻す URL が使えるかを公式の文書が決めておらず、更新の鍵が使い切りで 90 日で切れる。中継のサーバーは、店のために動かし続ける物が 1 つ増える。
- **見直す条件**: 2 つ目の店が使う。Square がこの鍵の使い方を断るか、期限を付ける。

### SPEC-LINK-D2　鍵は Windows の資格情報だけに置く

- 種類は `CRED_TYPE_GENERIC`、範囲は `CRED_PERSIST_LOCAL_MACHINE`（同じ PC の同じ Windows の利用者だけが読める）。名前は `InventorySystem/Square/production`。開発用の build は末尾を `sandbox` にする。
- DB・控え・設定・状態の file・診断ログ・操作ログ・画面に出る文のどれにも書かない。控えは DB の写しなので、鍵が DB に無ければ控えにも USB メモリにも入らない。
- 鍵は型 `Secret` で持つ。`Debug` は `***` を出し、`Display` と `Serialize` を持たない。認証の header には秘密の印（`set_sensitive`）を付ける。
- 画面から受け取るのは、貼ったときの 2 回（確かめる・つなぐ）だけで、画面へは返さない。
- Windows 以外の build は、memory の中だけに持つ。試験と開発のためで、店には配らない。

### SPEC-LINK-D3　つなぐ店舗は 1 つに決め、使うたびに確かめる

- つないだ店舗は `app_settings` の key `register_link` に `{"location_id","seller","shop"}` で持つ。鍵ではないので控えに入ってよい。別の PC に控えを戻すと、店舗の記録は在り、鍵が無い。だから貼り直しを求め、同じ店舗だけを受け付けられる。
- 記録が在るときは、その店舗が見える鍵だけを受け付ける。別の店舗へ替える道は作らない。1 つの DB は 1 つの店舗にだけつなぐ。
- L3・L4b は、ひとまとまりの仕事を始めるたびに `open` を呼ぶ。`open` は店舗の一覧を 1 回読み、記録の店舗が営業中で見えることを確かめてから `Link` を返す。前に確かめた結果を覚えておく仕組みは持たない。復元や貼り直しの後も、次の仕事が自分で確かめ直す。
- 設定の更新（38 §38.3）から `register_link` は書けない。

### SPEC-LINK-D4　本番と試験の宛先は build で決まる

release の build は `https://connect.squareup.com`、開発用の build は `https://connect.squareupsandbox.com` にだけつなぐ。設定・環境変数・画面から替えられない。店に配る MSI は試験の環境を知らないので、取り違えようがない。試験の鍵を店のアプリに貼ると、Square が 401 で断る。別の宛先へ移す応答（redirect）には従わない。

### SPEC-LINK-D5　送れる操作は一覧にあるものだけ

- 操作は enum `Op` の 1 つずつで、method・path・中身を `Op` が決める。呼ぶ側は path を渡せない。L1 が持つのは店舗の一覧（`GET /v2/locations`）だけ。L3 が商品の読取りと 1 点の更新、L4b が注文・支払い・返金の読取りを足す。支払いを作る、返金する、品を消す操作は入れない。
- `Op` に入れてよいのは、同じ中身をすぐ送り直しても結果が増えない操作だけ。読取りと、送信を識別するキー（idempotency key）を中身に持つ更新が当たる。
- 全部の要求に `Square-Version: 2026-12-16` を付ける。sandbox の試しに使った版で、定数 1 か所に置く。
- 店舗の一覧（鍵の確かめと `open`）は 1 回だけ送る。人が待っているか、次の回が自分で試し直すからだ。
- `Link::call` は、429、5xx、つながらない、応答が来ない、のときだけ送り直す。初めの 1 回と、1 秒・2 秒・4 秒（それぞれ 0〜1 秒のずれを足す）あけた 3 回で終える。つなぐのを 5 秒、1 回の全体を 30 秒で切る。

### SPEC-LINK-D6　失敗は 3 つに分ける

| `CallError` | いつ | 呼ぶ側がすること |
|---|---|---|
| `NeedsKey` | 401 | その回をやめる。画面は貼り直しを案内する |
| `Refused { status, errors }` | 401・429 を除く 4xx。`errors` は Square の `category`・`code`・`field` | 中身を直す、または読み直す（版の競合を含む） |
| `Unanswered` | 送り直しても 429・5xx・通信の失敗のまま、または成功の応答を読めない | 届いたかは分からないものとして扱う。更新なら、同じキー・同じ中身のまま後で確かめる |

429 を「届いていない」と分けない。先の回が届いた後の送り直しで 429 になることがあるからだ。

診断ログには、操作の名、HTTP の status、`code` だけを書く。応答の本文、`detail`、鍵は書かない。

## 45.3 関数

```text
// io/secret_store.rs
fn parse(text: &str) -> Option<Secret>          // 前後の空白を除き、空・1024 文字超・ASCII の見える字以外を断る
fn save(target: &str, secret: &Secret) -> std::io::Result<()>
fn load(target: &str) -> std::io::Result<Option<Secret>>   // 無いことは Ok(None)、読めないことは Err

// biz/register_link.rs
fn check_key(db: &Mutex<DbConnection>, key: &str) -> Result<KeyShops, LinkError>
fn connect(db: &Mutex<DbConnection>, health: &LinkHealth, key: &str, shop_id: &str) -> Result<(), LinkError>
fn current(db: &Mutex<DbConnection>, health: &LinkHealth) -> Result<Option<LinkView>, LinkError>
fn open(db: &Mutex<DbConnection>, health: &LinkHealth) -> Result<Link, LinkError>
```

DB の Mutex は、記録を読む間と書く間だけ取り、通信の間は放す。

**check_key**: 何も保存しない。鍵の形を見て、店舗の一覧を読む。記録が無ければ営業中の店舗を全部返す。記録が在ればその店舗だけを返し、一覧に無ければ「前とちがう店の鍵」として断る。

**connect**: `check_key` と同じことをもう一度行い、`shop_id` が返る店舗の中に在ることを確かめる。鍵を資格情報に書き、次に記録を書き、`LinkHealth` を空にする。鍵を書けなければ、記録を書かずに失敗を返す。記録を書けなければ、店舗の記録は前のまま残る。初めてなら「まだつないでいない」ままで、もう一度貼れば続けられる。

**current**: 通信しない。記録が無ければ `None`。鍵が無ければ `needs_key`、在れば `LinkHealth` の値を添えて返す。

**open**: 記録と鍵を読み、店舗の一覧を 1 回読む。結果を `LinkHealth` に書くのは `open` と `connect` だけ。

| 結果 | 返す値 | `LinkHealth` |
|---|---|---|
| 記録の店舗が営業中で見える | `Link` | 空 |
| 記録が無い | `NotConnected` | 変えない |
| 鍵が無い、401・403、記録の店舗が見えないか営業中でない | `NeedsKey` | `needs_key` |
| 通信の失敗、429、5xx、応答を読めない、鍵の置き場を読めない | `Unreachable` | `unreachable` |

`LinkHealth` は memory だけに置く（43 §43.7 の `AutoBackupHealth` と同じ）。起動の後の最初の `open` が入れ直す。

## 45.4 L3・L4b への渡し方

```text
fn Link::location_id(&self) -> &str
fn Link::call<T: DeserializeOwned>(&self, op: &Op) -> Result<T, CallError>
fn Link::is_current(&self, conn: &DbConnection) -> Result<bool, DbError>
```

1. 仕事のひとまとまりごとに `open` を呼び、終わったら `Link` を捨てる。
2. 要求に入れる店舗は `location_id()` だけを使う。応答の店舗が違えば保存しない。
3. 結果を保存する transaction の中で `is_current` を見る。偽なら何も書かずにその回をやめる。これが見るのは店舗だけだ。同じ店舗の古い控えに戻したことは分からないので、L4b は読み始めの印と今の印が同じことも同じ transaction で見る。
4. 自分の thread か `tauri::async_runtime::spawn_blocking` の中で呼ぶ。`#[tauri::command(async)]` を付けた同期の関数は async の runtime の上で走り、そこで待つ通信をすると `reqwest` が panic する。
5. ページ送り、商品の更新を 1 件ずつにすること、送信のキーの保存は、L3・L4b が持つ。

## 45.5 command

**処理ステップ**: 3 つとも `register_link_cmd.rs` に置く。`async fn` の中で `spawn_blocking` を使い、45.3 の同じ役の関数を 1 つ呼んで、結果を下の型と文に直す。

**シグネチャ**:

```text
async fn check_register_key(request: CheckRegisterKeyRequest) -> Result<RegisterKeyShops, CmdError>
async fn connect_register(request: ConnectRegisterRequest) -> Result<(), CmdError>
async fn get_register_link() -> Result<Option<RegisterLinkView>, CmdError>
```

- 受ける: `CheckRegisterKeyRequest { key }`、`ConnectRegisterRequest { key, shop_id }`。どちらも `Debug` で鍵を出さない。
- 返す: `RegisterKeyShops { connected_before, shops: [{ id, seller, name }] }`、`RegisterLinkView { seller, shop, problem }`。`problem` は `null`・`needs_key`・`unreachable`。

| 失敗 | `kind` | 文 |
|---|---|---|
| 鍵の形が違う | `validation` | 鍵を読み取れませんでした。Square の画面で、もう一度コピーして貼ってください |
| 401・403 | `validation` | この鍵ではつながりません。Square の画面で「Production」の鍵をコピーしてください |
| 記録と違う店 | `validation` | 前とちがう店の鍵です。前につないだ店の鍵を貼ってください |
| 通信の失敗、429、5xx、応答を読めない | `internal` | Square につながりません。インターネットを確かめて、もう一度押してください |
| 資格情報に書けない | `internal` | 鍵をこの PC に保存できませんでした |

## 45.6 やらないこと

- **接続をやめるボタン**。PC の中の鍵を消しても Square の側では生きている。止めるのは Developer Console の「Replace」で、前の PC の鍵も一緒に止まる。
- 別の店舗への切替え、2 つ以上の店舗、レジを選ぶ設定、レジ共通の trait。
- 混み具合を先に測って遅らせること。Square は上限の数を公表していないので、429 が来たら待つ。
