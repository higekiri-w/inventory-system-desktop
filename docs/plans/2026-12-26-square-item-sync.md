# 商品をレジへ送り、レジの商品を読む 1 回分を作る（L3b の 1 本目）

## Workflow State

- Risk: R3
- Plan Commit: 2c5bea213b91e7f2cabc403f621920692edb2cbe
- Amendments: none

## Risk

Risk: R3

Reason: レジとの送受信で、商品を作る・直す要求を初めて組み立てる。送る物を選ぶ芯（37）も、4 か所直す。誤ると、レジに同じ商品が 2 つできるか、店の直しを上書きする。ただし、この PR は製品のどこからも呼ばず、表も変えず、鍵にも触れない。だから R4 には当たらない。本物のレジに書けるようになるのは 2 本目で、そこは下の「分け方」のとおり R4 と同じ承認を受ける。

## Goal

Goal Invariant:

### 最小完了条件

[37](../function-design/37-biz-register-items.md) が選んだ 1 点を Square へ送り、結果を 37 の言葉で返す。Square の商品を読んで、37 の型で渡す。偽の Square を相手に、返事を失う、途中で止まる、店が先に直す、店が消す、税が消える、鍵が断られる、のどれが起きても、商品が 1 つずつ届くか、店が見る違いとして出る。

### 失敗定義

- 店が何もしていないのに、同じ商品がレジに 2 つできる（37 と [39](../function-design/39-biz-register-sync.md) の「受け入れる穴」を除く）。
- 店がレジで直した値を、見せずに上書きする。同じ商品のほかの色、画像、分類を変えるか消す（「受け入れる穴」を除く）。
- 1 つの商品の形が変わっているか、1 つの商品の要求が失敗し続けるだけで、ほかの商品が届かない。
- 鍵・税・店の全体の問題を、商品 1 つずつの問題として止め、店に「もう一度送る」を商品の数だけ押させる（「受け入れる穴」を除く）。
- 製品のどこかから呼ばれ、店のレジに書く。

### 非目的

- 動かす時計、command、初めの 1 回の確かめ（2 本目）。画面（L3c）。復元の後の照合（L8）。
- 何を送るかの決まり（37）を、下の「先に直す芯」のほかで変えること。鍵・店舗・送り直し（[45](../function-design/45-cmd-register-link.md)）。会計（L4b）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

設計の正本は 39（SPEC-RSYNC-D1〜D6）。この PR は D1〜D4 を作り、D5・D6 と、製品の build で書けるようにすることは 2 本目が作る。起点は、L3a（37、#459）・L1 の裏側（45、#462）・会計の読取り（28、#461）が入った main `f437c362`。DB の起点の版は 34 のまま変えない。

### 分け方

| 順 | 中身 | 始める条件 | Risk の見込み |
|---|---|---|---|
| **この packet** | 芯の直し、読む、訳す、1 点を送る、1 回分の順 | そろっている | R3 |
| 2 本目 | 時計、画面が呼ぶ command、初めの 1 回の確かめ、手順書、開発用の `--reset` が `register_items_started` も消すこと。試験は、下の「2 本目に渡す試験」 | この PR。ほかの条件（P7・P14 の残りを待つか）は、2 本目の計画で決める | 本物のレジに書き始めるので、Human Gate に `r4` を足す |

1 本目を先に分けるのは、難しい所（失敗の受け方と訳）が、時計が無くても全部試せるからだ。

### 先に直す芯（初めの commit）

#459 の確かめで見つかり、ここで直すと決めた物。芯の関数は、この PR の `run_once` が初めて呼ぶ。設計は 37 に入れてある。Final Review の発注で、次の 6 つが直ったかを、1 つずつ名指しで確かめる。

| 番号 | 直す所 | 直さないと起きること |
|---|---|---|
| C1 | `differences` が、新しく見つけた候補も保存する（37 の D4） | 画面に出た候補が、次の読取りの前に名前か番号を直すと消え、レジに同じ品が 2 つできる |
| C2 | `link` が、レジで消えた品を断る（37 の「関数」） | 古い画面から違う商品に結ぶと、外せず、後で届いた会計が違う商品に付く |
| C3 | 候補を残す関数が、`refused` で止まった作る送信の行も消す（37 の D4・D6） | 「レジだけに置く」と答えた後に、もう一度送るかが、`next` を先に呼んだかで変わる |
| C4 | 乱数の試験の見張り `look_over` が、0 円を見逃す。許すのは、`zero` が出ているか、売価そのものを店が選ぶときだけにする | 別の項目の問いが在ると、0 円の表示漏れが通る |
| C5 | `done` が `NotWritten` を受ける同じ transaction で、その商品の一致した項目の基準を進める（37 の D6） | 次の `next` の前に、60 秒の区切りかアプリの終了が入ると一致を忘れ、店がレジで戻した売価を、聞かずに上書きする |
| C6 | 37 の文 2 つ（D2 の、色を分けた後。「L3c に渡すこと」の、直した後の候補）と、狭めた「受け入れる穴」 | 文と動きが食い違う。この branch で直した。実装の後にもう一度読み合わせる |

開発用の `--reset`（`seed_demo.rs` の `delete_all`）は、`register_sends`・`register_items` を `products` より前に消し、`app_settings` の `register_items_read` も消す。どちらの表も商品を指すので、行が在ると商品を消せない。アプリを開いたまま印だけが残ると、次の回は変わった分しか読まず、レジに在る品をもう 1 つ作る。

### 触る file

`src-tauri/src/` からの path。

| file | 変更 |
|---|---|
| `io/square_items/mod.rs`・`translate.rs`（新規）、`io/mod.rs` | 39 の D2〜D4。まだ呼ばれないので、`#[cfg_attr(not(test), expect(dead_code))]` を付ける |
| `io/square_items/tests.rs`・`fake.rs`（新規、試験だけ） | 訳の試験と、版・再送のキー・検索の遅れ・ページ・失敗を持つ偽の Square |
| `io/square_api.rs` | `ALLOWED` に、読む 2 つを足す。書く `/v2/catalog/object` は `#[cfg(test)]` の行にする。試験だけの `fake::FakeSquare` に、届いた要求を見て答える口を足す。今の物は、決めた応答を順に返すだけで、偽の Square を後ろに置けない。`Client::call` は `now` を受け、今ある `send` に渡す |
| `biz/register_link.rs` | `Link::call` が `now` を受ける（45 §45.4）。`run_once` と通信の部品が、同じ時計を見る |
| `biz/register_items/mod.rs`・`tests.rs`・`tests/world.rs` | 「先に直す芯」の C1〜C5。`differences` は `&mut DbConnection` を受ける |
| `seed_demo.rs`、`src-tauri/tests/seed_test.rs` | 開発用の `--reset` |
| `biz/register_sync.rs`・`biz/register_sync/tests.rs`（新規）、`biz/mod.rs` | 39 の D1。試験の DB と鍵は、`register_link::test_support::Pc` を使う |
| `src-tauri/tests/design_compliance_test.rs` | 39 と `io::square_items`・`biz::register_sync` の対応を 1 行 |
| `docs/ARCHITECTURE.md`・`docs/function-design/39-biz-register-sync.md`・`docs/FUNCTION_DESIGN.md`・`docs/function-design/90-traceability.md` | ID の表に BIZ-12 と IO-14 の 2 行、「未実装」を 1 本目の分だけ外す、対応表の再生成 |

- 使い回す物: 送り直しと失敗の分け方は 45 の `Link::call`、違いと順は 37。依存は足さない。
- 触らない物: 表、`src-tauri/src/db/`、`lib.rs`、`cmd/`、`src/`、`bindings.ts`、`Cargo.toml`、会計の芯、`io/square_sales/`。`square_sales` は同じ形の `Request` を自分で持つが、1 つにまとめるのは、会計を通信につなぐ L4b の 2 本目に任せる。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1　`cargo slot test --lib square_items` の出力に、Test Plan の `test_square_items_req402_` の 5 本が全部 `ok` で出て、`ignored` が 0。0 件でも成功するので、名を見る。39 の D3 の表の全部の行と、D4 の「`Answer` の決め方」の表の全部の欄を、手で書いた期待と比べる。
- AC2　`cargo slot test --lib register_sync` の出力に、Test Plan の `test_register_sync_req402_` の 5 本が全部 `ok` で出て、`ignored` が 0。固定の場面（Test Plan の `…fixed_cases`）と、決まった種の乱数 500 通りで、失敗定義の 1〜4 番目を、偽の Square の側で確かめる。
- AC3　送る要求の本文は、`ITEM`・`TAX`・`MEASUREMENT_UNIT` の 3 種類だけ。`ALLOWED` に、品を消す操作と、まとめて送る操作が無い（45 の今ある試験の一覧を直す）。
- AC4　合成の 3,000 商品と、5,000 点の偽の Square で、全部の読取りの保存（37 の `read`）と、`next`・`done`・`differences` の 1 回ずつの、DB を持つ時間を PR に書く（今は未実測）。`differences` は、新しい候補を保存する回も測る。0.2 秒を越えたら、2 本目の前に直し方を決める。
- AC5　製品の build から書けない。`rg -n -B1 '"/v2/catalog/object"' src/io/square_api.rs` で、`ALLOWED` の当たりが 1 つだけで、すぐ上の行が `#[cfg(test)]`。一覧に無い操作は、45 の D5 が送らずに止める。
- AC6　`cargo slot test --lib register_items` と `cargo slot test --test seed_test` が全部 `ok`。C1〜C5 と `--reset` は、直しを 1 つずつ外すと、Test Plan の当たる試験が落ちる。候補の保存は、`read`・`next`・`differences` の 3 か所を 1 つずつ外し、それぞれの列が落ちる。C5 は、`done` からだけ、レジで色がまとまっている間は名前と税を比べない決まりを外しても、その列が落ちる。
- AC7　`cargo slot test`、`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。`git diff --stat f437c362 -- src src-tauri/Cargo.toml src-tauri/src/db src/lib/bindings.ts`（repo の根元）が空。packet の検査は `WORKFLOW_BASE_SHA=f437c362 bash scripts/doc-consistency-check.sh --target plan`。main を取り込んだら、どちらの起点も、取り込んだ main の SHA に替える。

## Design Readiness

- 引用する設計正本: 39 の全部、37 の SPEC-RITEM-D2〜D6・D8 と「L3b に渡すこと」、45 の SPEC-LINK-D3〜D6 と §45.4、[register-tables](../db-design/register-tables.md) 32・33、[ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D1〜D3・D10・D14。
- 必要な設計成果物: 39 を新しく足し、37 に C1〜C3・C5・C6 を、45 に `Link::call` の `now` を入れ、ADR の L3b の行を 2 本に分けた。DB の変更は無い。
- plan にしかない durable な判断: 無い。
- 判定: ready（審査に出せる）。審査の裁定、owner の答え（TD-1970〜1972）、下の sandbox の答えを写した。残るのは、`Plan Commit` を固定する前の審査だけ。

### sandbox の答え（2026-12-26、owner が実行）

| 聞いたこと | 答え | 39 の決まり |
|---|---|---|
| 消した商品と、消した色が、色の番号で返るか | 変わった分でも全部でも、「消えた物」として返る | D2 |
| 番号でのまとめ読み | 消えた色も商品も、HTTP 200 で「消えた物」と返る。29 色が全部そろい、丸ごと送り直しても 29 のまま | D4 の「番号で読む」 |
| 商品名と SKU が、送ったまま返るか | 商品名の前後の空白（全角も）だけが消える。続いた空白、半角のカナ、全角の英数、`㎝`、`～`、絵文字と、SKU はそのまま | 店の値を作るときに取る（37） |
| 店が税の率を直す・税を消すと、付いた商品はどうなるか | 率では、更新時刻が動かず、変わった分に出ない。消すと、商品から番号が外れ、更新時刻が動き、変わった分に出る | D2 の全部の読み直しは、意味が変わったときだけ |
| 5,037 点の全部の読取り | 1 ページ 1,000 件で 11 ページ 6 秒、100 件で 103 ページ 39 秒 | 1,000 件 |
| 読む間に、前のページの商品を直す | 60 秒重ねた読取りに出た。重ねなくても出た | 60 秒のまま |

39 の「受け入れる穴」などで試していなかった 6 つも、同じ日に試した（TD-1953）。答えは ADR の「Square の挙動」に在り、変えた決まりは無い。試していない物は、39 の各行に書いた。次の 2 つは 2 本目だけに関わるので、その前に sandbox で確かめる。

- 印で探して 0 件のときの応答に、`latest_time` が在るか。無ければ、D2 と同じ読み方では「もう一度送る」がいつも失敗する。
- 続けて作っている間に、Square の画面で商品を直して保存できるか。手順書の注意に使う。

### 作る前に探した楽な方法

| 見た先 | 分かったこと |
|---|---|
| まとめて送る API | 断られた商品の所で止まり、どれかが分からない（ADR の D3）。使わない |
| Webhook・Events API | 受けるサーバーか、使わないと決めた API が要る（45 の D5）。使わない |
| 色だけを送る更新 | 名前と税は商品の側に在るので、2 通りの送り方が要る。全体を送る 1 通りにする |
| 1 件の読取り（番号が path に入る） | 45 の一覧は path を丸ごと比べる。`batch-retrieve` なら変えずに済む |
| 時計を 1 本にまとめる | 39 の D5。順を決める仕組みが要るので、分けるほうが簡単 |

### 決まりを先に試した

L3a の計画と同じ、1 つの試し（合成の Square と合成の店。37 と 39 の決まりを一緒に流す）を使った。裁定が受けた反例は、固定の列に入れた。結果の数は、L3a の packet の「決まりを先に試した」と同じ物なので、ここには写さない。この packet だけの結果は次の 2 つで、C1〜C3・C5 を入れる前の模型の参考値（2026-12-26。`bulk.py` は repo の外）。今の決まりでは未実測。

- 書く要求だけが 30 分断られる場面では、「レジに在るか分からない」が 200 商品のうち 25 商品に出た（`python3 -B bulk.py outage 1`）。
- 500 点を送る間に 7 点を足すと、足した商品は、長くて 1.3 秒で送り始めた。全部で 3.9 分（`python3 -B bulk.py speed 500`。sandbox の秒数を入れた計算）。

1 商品だけが失敗し続けても、ほかの商品が届くことは、`…fixed_cases` で確かめる（未実測）。

試しに無い物: 本物の Square の応答、DB の lock、`settle_open`、`is_current`、「先に直す芯」の C1〜C3・C5。

### 前提・限界

- 39 の「受け入れる穴」。
- この 1 本目は、P7・P14 の端末の分（会計での税、追跡がオフの品が止まらずに売れるか）を待たない。違ったときに変わるのは、`translate.rs` の税の欄か、追跡の欄を 1 つ足すことだけだ（端末の試しの前に作り始めるのは owner の決定、TD-1971）。
- `run_once` は、呼ぶたびに `open` が通信の口を作り直す。乱数 500 通りの試験の時間は未実測。長ければ、通りの数を減らさず、1 通りの中の回数で調える。
- 試しは sandbox の宛先で足りる。本物の宛先での確かめは、店のアカウントでなく試し用のアカウントで、2 本目の後に 1 回行う。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-RSYNC-D1（1 回分の順） | 39 | `register_sync.rs` | `…fixed_cases`・`…random`・`…releases_db_while_calling`・`…panic_keeps_db` | — |
| SPEC-RSYNC-D2（読む） | 39 | `square_items/mod.rs` | `…requests`・`…fixed_cases` | — |
| SPEC-RSYNC-D3（訳）、SPEC-SQ-D2 | 39 | `translate.rs` | `…translates_every_field`・`…updates_only_chosen_fields` | 会計での税は P7 |
| SPEC-RSYNC-D4（送る）、SPEC-SQ-D3 | 39 | `square_items/mod.rs` | `…answers_table`・`…makes_missing_tax` | — |
| SPEC-RSYNC-D5・D6（時計と守り） | 39 | 無い | — | 2 本目 |
| SPEC-RITEM-D2（一致の記録） | 37 | `done` が `NotWritten` を受ける所（C5）。C4 は試験だけ | 下の C4・C5 の行 | — |
| SPEC-RITEM-D4（候補と `link`） | 37 | `differences`・`link`・候補を残す関数（C1〜C3） | 下の C1〜C3 の行 | 画面は L3c |
| SPEC-RITEM-D5・D6 | 37 | `refused` の行を消す所（C3）と、`NotWritten` の受け方（C5） | `…answers_table`・`…fixed_cases`、下の C3・C5 の行 | ほかの決まりは変えない |
| 37 の「L3b に渡すこと」（読取りは同時に 1 本） | 37、39 の D1・D5 | `run_once` は `opened` を 1 つの持ち主から `&mut` で受ける | 2 本目の `…one_reading_at_a_time` | 呼ぶ所が無いので、この PR では重ならない |
| 開発用の `--reset`、register-tables 32・33 | [register-tables](../db-design/register-tables.md) | `seed_demo.rs` | `seed_reset_req402_clears_register_items` | `register_items_started` は 2 本目 |
| SPEC-RITEM-D8 | 37 | 変えない | `…fixed_cases` の、読む間に戻す場面 | 呼ぶのは L8 |
| SPEC-LINK-D3・§45.4 | 45 | `register_sync.rs`。`Link::call` が `now` を受ける | `…stops_when_shop_changed`・`…fixed_cases` | — |
| SPEC-LINK-D4 | 45 | 変えない | 今ある試験 | — |
| SPEC-LINK-D5 | 45 | `ALLOWED` に 3 つ（1 つは試験だけ） | 45 の、操作の一覧の試験を直す | — |
| SPEC-LINK-D6 | 45 | 変えない。訳すだけ | `…answers_table` | — |
| SPEC-SQ-D14（L10 まで入口を開かない） | ADR | 書く操作を製品の build に入れない | AC5 | 2 本目・L10 |
| D-060 の層の経路 | ARCHITECTURE | BIZ → IO | 今ある `architecture_test` | — |

## Test Plan

`…` は、`io` の試験なら `test_square_items_req402_`、`biz` の試験なら `test_register_sync_req402_` を指す。応答は合成し、試しの結果の file を読まない。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D3 | 欄の取り違え。訳せない商品で全部が止まる | unit | `test_square_items_req402_translates_every_field` | `10.0` を 10% と読まない。無効か外税の税を 10% とする。税の無い商品を非課税とする。店舗ごとの額を見ない。店舗の側だけが「会計で決める」形の商品を、色の額で読む。円でない額・額の無い商品・知らない単位で失敗するか、飛ばす。`shared` を見ない |
| D3 | ほかの欄かほかの色を消す | unit | `test_square_items_req402_updates_only_chosen_fields` | 色を 1 つ省く。画像・分類・印を落とす。店舗ごとの額が在るのに全体の額を直す。空の JAN を空の文字で送る。版を付けない |
| D2 | 読む範囲が狭い。消えた色が分からない | unit | `test_square_items_req402_requests` | 60 秒重ねない。PC の時計を使う。続きを捨てる。2 ページ目の失敗で 1 ページ目だけを渡す。消えた色を頼まない。0 件の応答（一覧の欄が無い）を失敗にする。開いて最初の 1 回か、前に在った税の意味が変わったときに、全部を読まない。読めない印で止まる |
| D4 | 失敗の取り違えで 2 つできる。商品が 1 つずつ止まる | unit | `test_square_items_req402_answers_table` | 39 の表の、どれかの欄が違う。版の競合を `Refused` にするか、その場で読み直す。404 か、番号の無い応答か、親が替わった色を「消えた」とする。頼んだ色と違う番号の応答か、番号か版の無い応答を `Accepted` とする。`within` を `Link::call` に渡さない |
| D4 | 税か単位が無くて送れない。使わない税を作る | unit | `test_square_items_req402_makes_missing_tax` | 先に全部を作る。在る物を使わない。作れた後に、商品を続けて送らない。小数 1 桁の m を使う。金額だけの会計に付けるかを書かずに税を作る。送る直前に税が消えたときに `Refused` にする。使わない税が付いた商品が断られたときに `NotSent` にする。断られた後の税の一覧の読み直しが失敗したときに、税が消えたのと同じ `NotSent` にする（`Unknown` が正しい） |
| D1〜D4 | 組み合わせで二重・抜け・上書き | integration（偽の Square と DB） | `test_register_sync_req402_fixed_cases` | 次のどれかで、レジの商品か、店に見せる違いが期待と違う: 作れたのに返事だけが無い。応答を読めないか 408 で、検索にも出ない間に名前を直す。書く前と後で止まり、開き直す。送る前・読んだ後に、店が同じ売価を直す、または消す。30 分つながらない。書く要求だけが 30 分断られる。鍵が途中で断られる。403 が続く。税が消える、率が変わって戻る。使わない税が付いた商品が断られる。読む間、または続けて送る間に、バックアップを戻す。1 商品だけ、読む要求か書く要求が失敗し続ける（版の競合と、先に返事を待つ直しが在る形を含む）。変わった商品が 0 件の間に、商品を足す。選んでから出すまでに PC が眠る。読取りに 60 秒より長くかかる。遅れて検索に出た直しと削除が、次に開いたときに分かる。全部を読む間に前のページが直される。形の変わった商品が在る。`run_once` と `Link::call` は 1 つの合成の時計を見て、障害と眠りの場面では、偽の Square が受けた要求の数も比べる（出す前に止まって、障害を試せていないことを見つけるため） |
| D1〜D4 | 同上 | 性質・失敗の注入 | `test_register_sync_req402_random` | 作る送信の送り直しで、キーを替える。店がレジで直した売価を、聞かずに送る。失敗した商品を、毎回先頭に戻す。鍵が断られたときに、商品を `Refused` で止める。どれも、1 つずつ入れて落ちることを見る |
| D1、45 | 復元で別の店舗の DB に替わった後に書く | integration | `test_register_sync_req402_stops_when_shop_changed` | DB を持つ所のどれかで `is_current` を見ない |
| D1、SPEC-SQ-D1 | 通信の間、画面が止まる | integration | `test_register_sync_req402_releases_db_while_calling` | Mutex を持ったまま通信する |
| D1 | 1 回の panic で、DB を使う画面が全部止まる | integration | `test_register_sync_req402_panic_keeps_db` | panic を lock の外で受ける |
| C1（37 の D4） | 候補になった商品が、次の直しで候補から消え、2 つできる | unit | 今ある `test_register_items_req402_candidate_survives_edits_before_the_first_send` を、候補を初めに保存する関数ごとの 3 列（`read`・`next`・`differences`）に分ける | 3 つの関数のどれかが、候補を保存しない。列ごとに、当たる関数の前にも、直しの前にも、ほかの 2 つを呼ばず、直後に `register_items` の `candidates` を直に読む。店の商品の名前、番号、レジの品の名前を、それぞれ直す。試験の世界の `state`・`counts`・`found` は `differences` を呼んで保存するので、先に呼ぶと、ほかの漏れが隠れる。乱数の試験も同じ訳で見つけられない |
| C2（37 の「関数」） | 消えた品に、古い画面から結べて、外せない | unit | 今ある `test_register_items_req402_link_settles_open_sales` に列を足す | `link` が消えた品を断らない（候補が 2 つ出る → レジで消える → 違うほうに結ぶ → 会計が届く） |
| C3（37 の D4・D6） | 断られた作成をもう一度送るかが、呼ぶ順で変わる | unit | `test_register_items_req402_refused_create_becomes_a_candidate` | 候補を残す所で行を消さない（断られる → 名前の同じ品を読む → 「レジだけに置く」を、間に `next` を呼ぶ・呼ばないの両方で流し、送信が同じにならない）。`unknown` か、返事を待つ行も消す。候補を残す前に消し、送った値での候補を失う |
| C4（37 の D2） | 0 円の表示漏れを、乱数の見張りが見逃す | unit（見張りの確かめ） | 今ある `test_register_items_req402_fixed_operations_keep_the_rules` に列を足す | 名前の問いが在る 0 円の商品で、`differences` が 0 円を出さなくても通る |
| C5（37 の D2） | `NotWritten` で読んだ一致を忘れ、店がレジで戻した値を、聞かずに上書きする | unit | 今ある `test_register_items_req402_rename_keeps_the_price_question` に列を足す | `done` が基準を進めない（100 円を 120 円に直す → 店がレジも 120 円にする → `NotWritten` → 店が 100 円に戻す → 店が選ぶ。`NotWritten` の後に、`next` を挟む列と、60 秒の終わりか開き直しで挟まない列の両方）。`next` の `agree` を外す（店が品を結ぶ → `next` → 次の読取りの前に名前を直す → 聞かずに送る）。`done` が、色がまとまっている間の名前と税まで一致と記録する（赤と青がまとまった品の赤を、名前も税も売価も同じ商品に結ぶ → `next` が売価の一致を記録する → 100 円を 120 円に直し、値札を替える → 次の `next` が直しを選ぶ → 店がレジも 120 円にする → `NotWritten` → 店がアプリの名前と税を直す → レジで色を分ける → 名前と税を店が選ぶ。`done` の直後に `register_items` の `base` を直に読み、売価だけが進み、名前と税の記録が無いことも見る）。試験の側が覚える一致（`World::answered`）は、製品の判定を呼ばずに決める |
| 開発用の `--reset` | レジの商品の在る DB で落ちるか、印だけが残って二重に作る | 結合（DB） | `seed_reset_req402_clears_register_items` | 2 つの表のどちらかか、印が残る。`products` の後に消す。ほかの設定を消す |
| 45 の D5 | 使うと決めていない操作を送る | unit | `test_req905_square_operations_are_listed` | 消す操作か、まとめて送る操作を足す |

### 2 本目に渡す試験

`test_register_items_cmd_req402_` で始める。D5・D6 の決まりなので、1 本目では流せない。

| Failure Mode | Test Name | Would fail if... |
|---|---|---|
| 読取りが重なり、復元の後の取り違えが起きる | `…one_reading_at_a_time` | 「今読む」か、「もう一度送る」の前に印で探す読取りが、command の側で動く。時計の thread が 2 本になる |
| 「もう一度送る」で 2 つできる | `…send_again_looks_for_the_mark` | 続きのページを読まずに 0 件とみなす（もう結んだ品だけの初めのページ。続きのページの失敗）。`latest_time` の無い応答を 0 件とみなす。印で見つかった品を読めないときに作り直す。一度も読み終えていないのに `retry` を呼ぶ。探す間にバックアップを戻し、検索が 0 件で終わると `retry` が通る。同じく、見つかった品を保存する。店舗・印・送信の行の 1 つを比べない。断られた直しで、印を探して止まる |

状態の遷移は、initial（一度も読んでいない）、pending（返事待ち）、success、refetch、restart、failure を `…fixed_cases` が受け持つ。retry（「もう一度送る」）は 2 本目が受け持つ。Writer は、Would fail if の列を 1 つずつ入れて、赤になることを確かめる。
