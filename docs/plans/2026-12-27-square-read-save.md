# Square の会計を読んで保存し、読めなかった日を残す（L4b の 2 本目）

## Workflow State

- Risk: R3
- Plan Commit: 84d91cab72d58e877946bb65cb3d7800f98c80a0
- Amendments: 221c1d843e0509d4d431701633404e2b9e0a612e

## Risk

Risk: R3

Reason: 日計と在庫の元になる会計を Square から読んで、初めて DB に保存する。誤ると、売上が抜けるか、読めていない日が 0 円に見える。Square には何も書かず、鍵にも表にも触れない。時計は始めず、画面も呼ばないので、R4 には当たらない。

## Goal

[1 本目](2026-12-26-square-read.md)の読取り（[28](../function-design/28-io-square-sales.md)）、接続の `Link`（[45](../function-design/45-cmd-register-link.md)）、会計の芯（[34](../function-design/34-biz-sales-service.md)）をつなぎ、会計を読んで保存する所までを作る。

この PR で、店の人に見える物は増えない。入口を Square に切り替えた時（L10）に、売上の画面を開けばその場の売上が出て、最後に読めたのがいつかも分かるための土台になる。

Goal Invariant:

### 最小完了条件

- 偽の Square を相手に、読む・保存する・もう一度読むを繰り返すと、会計の額と日付が 1 回分ずつ残る。通信が切れる、アプリが止まる、時計と画面が重なる、読む間に商品を結ぶ、読む間にバックアップを戻す、のどれが起きても、次に読めば同じ結果になる。
- 最後に成功した読取りを始めた時の PC の時刻（`read_at`）と、読めない記録がある日が、会計と一緒に残る。

### 失敗定義

- 会計か返金が抜けたまま、印か `read_at` だけが替わる。
- よその店舗の支払い・返金・注文が、原記録・額・印のどれかに入る。
- つながらない回で、`read_at` が替わるか、読めないと分かっている日が消える。
- 通信を待つ間、店の画面が止まる。1 回の失敗で、後の読取りか、DB を使う画面が止まる。
- L10 の前に、製品の時計か画面が会計を読む。

### 非目的

- 在庫を動かすこと（L6）、店の答えの画面（L5）、売上の画面と紙（L7）、時計を始めること（L10）、復元の後の照合と取り直しの範囲（L8）。
- 集計する日の決まり、商品の時計（L3b）を変えること。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

設計の正本は 28 の SPEC-SQR-D1〜D4・D6・D7 と、34 の SPEC-REG-D1。計画と、その Amendment の commit で入れた。

**始める条件**: 商品の時計の 1 本目（L3b、branch `feat/square-item-sync`）が main に入っていること。その PR が作る物を 3 つ使う。`Link::call` が `now` を受ける形、`FakeSquare::answering`（要求を見て答える試験の口）、`biz/register_sync.rs` の `with_db`。

### 先に直す物（初めの commit）

1 本目の確かめで見つかり、ここで直すと決めた 2 つ。Final Review の発注で、直ったかを 1 つずつ名指しで確かめる。

| 番号 | 直す所 | 直さないと起きること |
|---|---|---|
| R1 | `square_sales` の `opened` の 1 か所で、店舗の番号が在って頼んだ店舗と違う行を除く。一覧も番号でのまとめ読みも必ずここを通り、印を進める前になる。`in_scope` は `closed_at` だけを見る。番号が無いか空の注文は、今のまま読めない記録にする | Square がよその店舗の支払いか返金を混ぜて返すと、その額が自店の日計に入り、印もよその店の時刻で進む |
| R2 | `square_sales` が自分で持つ `Request` を消し、`square_api::Request` を使う | 同じ形の型が 2 つ残り、通信に渡すたびに詰め替えが要る |

### 触る file

`src-tauri/src/` からの path。「重なる」は、L3b の 1 本目も直す file。

| file | 変更 | 重なる |
|---|---|---|
| `io/square_sales/mod.rs` | R1・R2。`opened` は、読めたと言える形の応答と続きの印だけを通す（28 の D1）。番号でのまとめ読みも、ここを通る（D2）。続きが在るのに最後のページと読むと、返金が抜けるため。`Shop.start` の注記を 28 の D1 に合わせる | |
| `io/square_sales/tests.rs`・`fake.rs` | R1 と、応答と続きの印の試験。合成の Square に、よその店舗の行も混ぜて返す切替えと、path と中身で受ける口を足す | |
| `io/square_sales/translate.rs` | 欄の読み方を 1 つにし、在って `null` の欄を「無い」と読まない（28 の D3）。返品の一覧の `null` を空と読むと、200 円の日計が 500 円になるため | |
| `io/register_document.rs` | 新旧の比べ方（`Age`）を `biz/register_sales/mod.rs` から移し、保存と、読めない日を消すときの両方で使う（34 の SPEC-REG-D1、28 の D4）。別々に決めると、読めない日が早く消えるか、いつまでも残るため | |
| `io/mod.rs` | `square_sales` の `expect(dead_code)` を外す | ○ |
| `io/square_api.rs` | `ALLOWED` に、読む 4 つを足す。`POST /v2/orders/search`・`POST /v2/orders/batch-retrieve`・`GET /v2/payments`・`GET /v2/refunds`。一覧の試験 | ○ |
| `biz/register_link.rs` | `with_db` を `register_sync.rs` から移し、2 つの時計で使う（45 §45.4）。panic の文は「レジの処理が途中で止まりました」にする。使い始めた物の `expect(dead_code)` を外す | ○ |
| `biz/register_sync.rs` | `with_db` と `db_error` を消し、移した物を呼ぶ。動きは変えない | ○ |
| `biz/register_sync/tests.rs` | `db_error` を直に呼ぶ `test_register_sync_req402_panic_keeps_db` の終わりを、移した `with_db` に断りを返す仕事を渡して見る形に替える | ○ |
| `biz/register_sales/mod.rs`・`tests.rs`・`tests/reading.rs`・`tests/rules.rs`、`biz/register_items/tests.rs` | `ReadEnd` に `read_at` を足す（34）。`DaySpan` を外から使えるようにする。ほかは、`ReadEnd` を作る試験の 1 行ずつ。`mod.rs` の頭の「まだどこからも呼ばない」を消す | ○（`register_items/tests.rs`） |
| `biz/register_sales_sync.rs`・`biz/register_sales_sync/tests.rs`（新規）、`biz/mod.rs` | 28 の D6 | ○（`biz/mod.rs`） |
| `cmd/register_sales_cmd.rs`（新規）、`cmd/mod.rs` | 28 の D7。時計を始める関数は、L10 まで呼ばないので `#[cfg_attr(not(test), expect(dead_code))]` を付ける | |
| `cmd/register_link_cmd.rs` | `off_runtime` を `cmd` の中で使えるようにする | |
| `lib.rs`、`src/lib/bindings.ts` | `read_register_sales` の登録（2 か所）と、生成し直し。時計は始めない | |
| `src-tauri/tests/design_compliance_test.rs` | 28 の行に `biz::register_sales_sync`・`cmd::register_sales_cmd` を足す | ○ |
| `docs/ARCHITECTURE.md`・28・`docs/function-design/90-traceability.md` | ID の表に BIZ-13 と CMD-15、28 の「未実装」の行を消す、対応表の再生成 | ○（28 を除く） |
| 39 | SPEC-RSYNC-D2 に、商品の側は `null` を「無い」と読むと書く。28 の決まりと違うため。時計の節（D5）が指す先を、28 の D7 に直す | |
| 34 の頭、`docs/FUNCTION_DESIGN.md` の BIZ-05 の行、`docs/db-design/register-tables.md` の頭 | 会計の芯を「まだどこからも呼ばない」とする句を消す。register-tables は「会計の表は L10 まで空のまま」に替える | |

- 使い回す物: 送り直しと失敗の分け方は `Link::call`、対応は `register_items::links`、保存は `receive`、時計の形は自動の控え（`start_auto_backup_timer`）。依存は足さない。
- 触らない物: 表と `db/`、`Cargo.toml`、`io/square_items/`、`src/` の画面、`biz/system_service.rs`（`register_last_read` は、もう設定の一覧に出ず、設定の更新からも書けない）、`seed_demo.rs`（`--reset` は、もうこの key を消す）。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。0 件でも成功するので、試験の名が出て `ok` で、`ignored` が 0 なのを見る。

- AC1（R1）　`cargo slot test --lib square_sales` に `test_square_sales_req401_other_shop` が在り、全部 `ok`。よその店舗の注文・支払い・返金を直に返す合成の応答で、原記録・指す先の要求・印のどれにも出ない。
- AC2（R2）　`rg -n 'struct Request\b' src/io` の当たりが `square_api.rs` の 1 つだけ。
- AC3　`cargo slot test --lib register_sales_sync` に、Test Plan の `test_register_sales_sync_req401_` の 3 本が在り、全部 `ok`。
- AC4　`cargo slot test --lib register_sales_cmd` に、Test Plan の `test_register_sales_cmd_req401_` の 2 本が在り、全部 `ok`。
- AC5　L10 の前に動かない。`rg -n 'start_register_sales_timer' src/lib.rs` が 0 件。`rg -n 'readRegisterSales|read_register_sales' ../src --glob '!**/bindings.ts'` が 0 件。
- AC6　`bindings.ts` の差分が、`read_register_sales` とその型だけ。`npm run typecheck`（repo の根元）が exit 0。
- AC7　保存の間に DB を持つ時間を、合成の会計と `cargo slot test --release` の build で測り、PR に command と出力を書く（今は未実測）。7 日分の 350 会計を読み直した回と、初めの 3,000 会計の回。7 日分が 0.2 秒を越えたら、L10 の前に直し方を決める。
- AC8　`cargo slot test`、`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。`git diff --stat origin/main -- src ':!src/lib/bindings.ts' src-tauri/Cargo.toml src-tauri/src/db src-tauri/src/io/square_items`（repo の根元）が空。

## Design Readiness

- 引用する設計正本: 28 の全部、34 の SPEC-REG-D1・`receive`、45 の SPEC-LINK-D3〜D6 と §45.4、37 の `links`、[71](../function-design/71-mnt-backup.md) の MNT-01-D16、[register-tables](../db-design/register-tables.md) の `register_last_read`、[ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D4・D9・D10・D14。39 は L3b の branch に在る。
- 必要な設計成果物: 28 の D1・D6・D7、34 の `ReadEnd`、45 の `with_db`、register-tables の key の形、ADR の L4b の行を直した。DB の変更は無い。
- `register_last_read` の値の形が変わるが、移し替えは要らない。書く関数を製品が呼んだことが無く、値の在る DB が無いからだ。
- plan にしかない durable な判断: 無い。新しい決定の番号（D-229）も使わない。決まりは ADR と 28 の中に収まる。
- 判定: ready（計画の審査に出せる）。

### 普通の一日（L10 の後）

朝にアプリを開くと、時計が裏で 1 回読む。昨日の閉店の後に届いた会計も、ここで入る。営業中は 10 分ごとに読む。店を閉める前に売上の画面を開くと、前の数字が出たまま 3〜4 秒で読み終え、数字が替わる。店の人が押す物も、決める物も無い。

ネットが切れた日は、数字と、最後に読めた時刻がそのまま残る。店の人は何もしなくてよい。つながれば、次の 10 分か、売上の画面を開いた時に、切れた所から読む。鍵が使えなくなった時だけ、設定の画面がつなぎ直しを案内する（45）。

### 簡単な形を先に探した

| 見た物 | 結果 |
|---|---|
| 「今すぐ読む」ボタン | 作らない。売上の画面を開くことが、読む合図になる |
| いつから読むかを店に聞く、設定に持つ | 作らない。店が Square に替えると決めた月の初めを定数にする（28 の D1）。Square の会計は、全部これより後になる |
| 失敗の知らせを別に持つ | 作らない。つなぎ直しの案内は 45 の `problem` が、最後に読めた時刻は `read_at` が持つ |
| 読めなかった日の表 | 作らない。示すのは、最後に読めた時刻（`read_at`）と、読めないと分かっている日まで。1 日ずつの印を持つと、読み直しのたびに消す決まりが要る |
| 順番の lock をやめ、保存の前の見比べだけにする | やめない。二重にはならないが、画面から読んだ回が捨てられ、直前の会計が日報に出ないことがある |
| 商品の時計と 1 本にまとめる | まとめない。初めの 3,000 商品を送る間、会計が待つ（39 の D5 と同じ） |
| 5 秒ごとに起きる仕組み（39） | 使わない。会計には、急いで送る物が無い |

### owner に聞く物

無い。考えた物と、もう在る答えは次のとおり。

| 場面 | 店の答え・前の決定 | この計画の形 |
|---|---|---|
| 会計をいつ読むか | 10 分ごとと、売上の画面を開いたとき（TD-1927 の 17） | そのまま |
| 閉店の日報に、今日の売上が全部出るか | 日報は毎日刷る（TD-1597）。店を閉める前に、取込みと印刷まで済ませる（L-048、L-298） | 売上の画面を開いた時に、その場で読む。重なっても、前の回の結果で済ませない |
| いつの会計から読むか | Square への切替えは 2026-12-17 に決めた。アプリを店に入れるのは、レジを替えた後（TD-1560） | 2026-12-01 から。アプリを入れる前の Square の売上も入る |
| 店の Square で練習した会計 | 試しは、店の本番のアカウントでなく、owner の試し用のアカウントで行う（TD-1572） | 除く仕組みは作らない。店のアカウントで打てば、その日の売上に出る。返金すれば 0 円に戻る（28 の「受け入れる穴」）。切替えの手順に書くのは L10 |

### 前提・限界

- 店舗の番号の無い応答で一度「読めない記録」になった注文が、後でよその店舗の番号で返ると、その日が読めない日のまま残る。Square が 2 度違う壊れ方をした時だけなので、塞がない。
- 応答の 1 件に番号が無いと、その回は全部失敗する（28 の `BadReply`）。続けば `read_at` が止まったままになり、画面では、最後に読めた時刻が古いことで分かる。
- 会計の量は、1 日 50 会計の仮の数。満ちたページの秒数は測れていない（28 の D7）。
- 端末の答え（P2・P4）を待たない。違ったときに変わるのは `translate.rs` だけ（28 の D5）。
- 本物の Square にも sandbox にもつながない。応答の形は、1 本目が使った試しの結果に合わせてある。

## Contract Ledger

`…` は Test Plan と同じ。

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-SQR-D1（よその店舗・`start`・応答と続きの印の形） | 28 | `square_sales/mod.rs`（R1、`opened`）、`register_sales_sync.rs` の定数 | `test_square_sales_req401_other_shop`・`test_square_sales_req401_pages`・`…fixed_cases` | 画面が無い |
| 28 の「型と関数」（`Request`） | 28、45 の D5 | R2 | AC2、今ある `square_sales` の試験 | — |
| SPEC-SQR-D2・D5 | 28 | どの注文を足すかと、D5 は変えない。D2 の番号でのまとめ読みの応答は、D1 と同じ `opened` で開く | 今ある試験。応答の形は D1 の `test_square_sales_req401_pages` | 端末の答えは P2・P4 |
| SPEC-SQR-D3（在って `null` の欄） | 28 | `square_sales/translate.rs` | `test_square_sales_req401_translates_every_field`・`test_register_sales_req401_reading_one_bad_record` | 端末の答えは P2・P4 |
| SPEC-SQR-D4（読めない日） | 28、34 の SPEC-REG-D1 | `square_sales/mod.rs`・`square_sales/translate.rs`、`register_document.rs` の `Age`。`DaySpan` に直して渡す | `…fixed_cases`、`test_register_sales_req401_reading_same_order_as_saving`・`test_register_sales_req401_reading_stale_content_keeps_days`・`test_register_sales_req401_reading_unreadable_over_midnight` | 見せ方は L7 |
| SPEC-SQR-D6（1 回分） | 28 | `register_sales_sync.rs` | `…fixed_cases`・`…one_at_a_time`・`…releases_db_while_calling` | — |
| SPEC-SQR-D7（時計と command） | 28 | `register_sales_cmd.rs`・`lib.rs` | `…timer`・`…over_ipc`、AC5 | 始めるのも呼ぶのも L10 |
| SPEC-REG-D1・`ReadEnd` | 34、register-tables | `register_sales/mod.rs` | `test_register_sales_req401_read_is_all_or_nothing`（`read_at` を足す）・`…fixed_cases` | — |
| SPEC-REG-D2〜D7 | 34 | 変えない | 今ある試験 | — |
| 37 の `links` | 37 | 呼ぶだけ | `…fixed_cases` の、読む間に結ぶ場面 | — |
| SPEC-LINK-D3・§45.4 | 45 | `with_db` を移す | `…fixed_cases` の店舗が替わる場面、`test_register_sync_req402_panic_keeps_db`（L3b の 1 本目） | — |
| SPEC-LINK-D4・D6 | 45 | 変えない | 今ある試験、`…fixed_cases` の失敗の場面 | — |
| SPEC-LINK-D5（送れる操作） | 45 | `ALLOWED` に読む 4 つ | `test_req905_square_operations_are_listed`（一覧を直す） | — |
| SPEC-RSYNC-D1（DB を持つ所） | 39 | `register_sync.rs` は移した物を呼ぶだけ | 今ある試験 | — |
| SPEC-RSYNC-D2（応答の形） | 39 | 説明だけ。`io/square_items/` は変えない | 今ある試験 | — |
| 45 §45.5（`off_runtime`） | 45 | 見える範囲だけ | `…over_ipc`、今ある試験 | — |
| MNT-01-D16（時計の形） | 71 | 形を借りるだけ | — | 控えの時計は変えない |
| 設定の一覧・更新・`--reset` | 38 §38.2・§38.3 | 変えない（key は同じ） | 今ある試験 | — |
| SPEC-SQ-D4・X11・X13・X17・X18 | ADR | 上の全部 | `…fixed_cases`・`…one_at_a_time` | 取得できる期間を過ぎた分は L8 |
| SPEC-SQ-D9・X84（読めていない範囲） | ADR | 最後に読めた時刻（`read_at`）、読めないと分かっている日、`problem` を返す | `…over_ipc` | `read_at` は範囲の境にならない。範囲の見せ方は L7・L10 |
| SPEC-SQ-D14 | ADR | 時計を始めない | AC5 | L10 |
| D-060 の層の経路 | ARCHITECTURE | CMD → BIZ → IO | 今ある `architecture_test` | — |

## Test Plan

`…` は、`biz` の試験なら `test_register_sales_sync_req401_`、`cmd` の試験なら `test_register_sales_cmd_req401_` を指す。偽の Square は `FakeSquare::answering` の後ろに 1 本目の合成の Square を置き、DB と鍵は `register_link::test_support::Pc` を使う。期待は手で書く。実の会計も、試しの結果の file も読まない。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-SQR-D1（R1） | よその店の額が入る | unit・negative | `test_square_sales_req401_other_shop` | よその店舗の支払い・返金・注文のどれか 1 種類を除かない。印を進めた後に除く（よその店の行だけが新しいとき、印が動く）。よその店の支払いが指す注文を番号で読みに行く。番号でまとめて読んだ、よその店の注文を渡す。店舗の番号が空の注文まで除き、読めない日が消える。2 ページ目か、古い範囲では除かない |
| SPEC-SQR-D6、SPEC-REG-D1、X11・X13・X18 | 抜け・二重・読めていない日が 0 円に見える | integration（偽の Square と DB） | `…fixed_cases` | 次のどれかで、保存するたびの原記録・日ごとの額・対応する品・印・`read_at`・読めない日が、手で書いた期待と違う。一度も読んでいない所から読む。2 度読む。日本時間の 0 時をまたいで読む（`read_at` は読み始めの 23 時 59 分で、読み終えた 0 時 1 分にならない）。2 ページ目の要求が、初回も送り直しの 3 回も全部切れる（受けた要求の数も見る。何も替わらない）。つながらない・鍵が断られる・応答の形が違う（`read_at` が替わらず、次の回が同じ所から読む。形が違う回は、診断ログに 1 行だけ出て、応答の中身は出ない）。PC の時計が 10 分進んだまま 12/31 の 23 時 55 分に読み、23 時 58 分に会計し、次の読取りが失敗する（`read_at` は 1/1 の 0 時 5 分のままで、会計はまだ無い。つながった回で 12/31 に入る。初めの回に、更新時刻の読めない記録を 1 件置く。読めない日の終わりは `today` の 1/1 で、世界時の 12/31 にならない）。開き直す。3 週間閉じてから開く。読めない記録が 1 件在り、後で直る。古い範囲だけを読んだ回（`read_at` が進まない）。古い範囲で失敗する（新しい分は残る）。読む間に商品を結ぶ（保存した時に品が決まる）。読む間に前のバックアップの DB に替わる（何も書かず、次の回で間の会計が入る）。読む間に別の店舗の DB に替わる。2026-12-01 より前の会計。よその店舗の支払いと返金が混ざる（R1 を、額と印の側でも見る） |
| SPEC-SQR-D6 の 1、X17 | 時計と画面が重なり、直前の会計が出ない | integration（thread） | `…one_at_a_time` | 順番の lock を外す。後の要求を、前の回の結果で済ませる。前の回の注文の一覧の応答で止め、2 つ目を呼び、会計を 1 件足す。止めている間に、試験の thread で順番の lock を `try_lock` すると `WouldBlock` になる。放すと、2 つ目の店舗の確かめが、前の回の返金の一覧より後に届き、足した会計が入る。前の回が panic した後も、次の回が読める |
| SPEC-SQR-D6、SPEC-SQ-D1 | 通信の間、画面が止まる | integration | `…releases_db_while_calling` | 偽の Square が答える間に、DB の lock を取れない |
| SPEC-SQR-D7 | 時計が 1 回で終わる。人が古い範囲まで待つ | integration（mock の app） | `…timer` | 起動の直後に読まない。2 回目が動かない。1 回が失敗か panic した後に止まる。`New` の後に `Older` を読まない。まだつないでいないのに通信する |
| SPEC-SQR-D7、SPEC-SQ-D9 | 画面から呼ぶと落ちる。読めないことが分からない | integration（IPC） | `…over_ipc` | async の runtime の上で通信を待ち、panic する。command が `Older` まで読む。つながらない・鍵が使えないときに、`Err` にするか、前の `read_at` を消すか、`problem` を取り違える。まだつないでいないときに失敗にする。DB の失敗を `problem` にする。始まりの分からない日を落とす |
| SPEC-REG-D1 | 印だけ・時刻だけが進む | integration（DB） | 今ある `test_register_sales_req401_read_is_all_or_nothing` に `read_at` を足す | 保存の途中の失敗で、`read_at` だけが残る |
| SPEC-LINK-D5 | 使うと決めていない操作を送る | unit | 今ある `test_req905_square_operations_are_listed` | 支払いを作る（`POST /v2/payments`）か、返金する（`POST /v2/refunds`）操作が通る |

状態の遷移は、initial（一度も読んでいない）、success、refetch、failure、retry、restart を `…fixed_cases`、pending（前の回を待つ）を `…one_at_a_time`、revisit（画面を開き直す）を `…over_ipc` が受け持つ。invalidate（読んだ後に画面の数字を替える）は L7・L10。

Writer は、Would fail if の列を 1 つずつ製品の code に入れ、当たる試験が検査の文で落ちることを確かめ、結果を PR に書く。落ちた訳がメモリの上限か強制終了なら、数えない。
