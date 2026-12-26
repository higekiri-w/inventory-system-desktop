# 商品をレジへ送る芯: 店の商品とレジの商品を結び、違いから送る物を求める

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

DB の起点に 2 つの表と 1 つの列を足し、売価を直す所で、値札を替えたかを残す。レジへ何を送るかを決める、後の段が頼る決まりでもある。通信・画面・command は足さない。行を消す処理も移し替えも無く、控えを戻す code に触れないので、R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

合成のレジの商品を渡すと、結ぶ物、店が選ぶ物、次に送る 1 つが、[37](../function-design/37-biz-register-items.md) のとおりに出る。返事を失っても、アプリを閉じても、控えを戻しても、同じ商品をレジに 2 つ作らず、送れていない商品を黙って落とさない。

### 失敗定義

- 店の人が何もしていないのに、同じ商品がレジに 2 つできる（「残る限界」を除く）。
- 送れていない商品が、これから送る物にも、店が見る物にも出ない。
- レジの側で直した値を、店が選ぶ前にアプリの値で上書きする。
- 値札を替える前に、直した売価を送る。
- 今の商品の登録・変更・仕入れの結果が変わる。

### 非目的

- Square との通信、訳、動かす時計、command（L3b）。画面（L3c）。鍵と再試行（L1）。
- 控えを戻す処理から `forget_base` を呼ぶこと（L8）。店内コードをレジの番号とも照らすこと（L2）。
- 会計で使った品の付け替え（L5）。
- レジの在庫の数、画像、分類を送ること。レジで色をまとめて作った商品の、名前と税を直すこと。
- 商品ごとの、送った履歴の画面。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、商品のキー（#453）が入った main（`2a5c4070`）。L1 は待たない。

### 分け方

| 順 | PR | 中身 | 始める条件 |
|---|---|---|---|
| L3a | **この packet** | 表、違いの求め方、送る品の選び方、結果の受け方、値札の記録 | 無い |
| L3b | 送受信 | Square の型との訳、1 点ずつの送信、時計、command | L1・L3a、P7・P14・P17 |
| L3c | 画面 | 「レジの商品と合わせる」・商品・ホーム・設定。合格の条件と下絵の直しは 37 の「L3c に渡すこと」 | L3b、同じ画面をつなぐ PR、P15 |

L3a を先に出すのは、会計の芯（L4a）と同じ理由だ。難しいのは、返事を失った後と、両側で直した後の決まりで、これは通信が無くても全部試せる。L1 は認証の方式の決定を待つが、L3a は待たずに進められる。

### 設計の正本

この packet と同じ branch で、先に入れた。

| 正本 | 決めていること |
|---|---|
| [37](../function-design/37-biz-register-items.md) | 型、SPEC-RITEM-D1〜D8、関数、L3b と L3c に渡すこと |
| [レジの商品の表](../db-design/register-tables.md) | 32 と 33、読んだ所の印 |
| [商品の表](../db-design/master-tables.md) | `old_tag_price` |
| [Square の ADR](../adr/2026-12-18-square-register.md) | D2・D3、Square の挙動、P3・P17、L3a〜L3c、X1・X2・X4・X8・X81。sandbox の試し（2026-12-25・26）の答えを入れた |

### 実装で触る file

`src-tauri/src/` からの path。

| file | 変更 |
|---|---|
| `io/register_item.rs`（新規）、`io/mod.rs` | adapter が渡す型 |
| `db/register_items_repo.rs`（新規）、`db/mod.rs` | 2 つの表の読み書き |
| `biz/register_items/`（新規。`mod.rs`・`judge.rs`・`tests.rs`）、`biz/mod.rs` | 37 の関数。まだどこからも呼ばないので、`biz/mod.rs` の行にだけ `#[cfg_attr(not(test), expect(dead_code))]` を付ける |
| `biz/product_service.rs` | `update_product` の中身を、開いている transaction で動く `update_product_in` に分ける（`revise_price_in` と同じ形）。`update_product_in` と `revise_price_in` が、`old_tag_price` を決める 1 つの関数を通る。`tag_replaced` と `undo_tag_replaced` を足す |
| `db/product_repo.rs` | `ProductUpdates` に `old_tag_price`。`Product` には足さない（command の型を変えないため）。読む関数を 1 つ足す |
| `biz/system_service.rs` | 設定の更新から `register_items_read` を断る。今ある一覧に key を 1 つ足す |
| `db/schema_v_base.rs`、`db/migration.rs`、`db/test_support.rs` | 表 2 つ・列 1 つ・索引 1 つと、起点の番号・hash・一覧・`seed_every_table` |
| `lib.rs`・`mnt/restore.rs` の試験、`src-tauri/tests/design_compliance_test.rs` | 断る版の数。37 の登録 |
| `docs/function-design/22-mnt-migration.md`・`docs/decision-log.md`（D-201）・`docs/function-design/38-biz-system-service.md`・`docs/function-design/30-biz-product-service.md`（§4.4 から 37 の D3 を指す）・`docs/function-design/90-traceability.md` | 同期 |
| 上の設計の正本、`docs/FUNCTION_DESIGN.md`、`docs/DB_DESIGN.md` | 「設計済み・未実装」を外す |

- **起点の番号**は、実装の直前の main の最大の版より大きくする。今の main（`2a5c4070`）が 33 なので、34 以上になる。
- **使い回すもの**: 対応を足した後の求め直しは `biz::register_sales::settle_open`、設定は `system_repo` の `get_setting`・`upsert_setting`、キーは `uuid`、時刻は `chrono`。依存は足さない。
- 登録・まとめて登録・仕入れの確定は変えない。送る物を違いから求めるので、書き足す所が無い。`src/`・`src/lib/bindings.ts`・`mnt/restore.rs` の製品の code・会計の芯も変えない。
- **前の JAN の別名（D-122）は作らない（TD-1927）。** 売上はレジの番号でたどるので、集計には要らない。前のバーコードが付いた現物は、レジの画面で商品を選べば売れる。バーコードが変わる商品は年に数品（TD-360）。未実装の設計を、同じ PR で消す: `master-tables.md` の §1a、`20-io-product-repo.md` の IO-01-D5、`30-biz-product-service.md` の §4.9、`docs/DB_DESIGN.md` の表の一覧の 1a、`docs/architecture/biz-task-specs.md` の「前の JAN の別名」、`docs/backlog.md` の「JAN の別名の runtime」。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1　`cargo slot test --lib register_items` で、Test Plan の `register_items` の試験が全部 `ok`。
- AC2　乱数の試験 `test_register_items_req402_random_operations_keep_the_rules` が、決まった種の 1,000 通りで `ok`。登録、売価と名前の直し、値札の交換、レジの側の直しと削除、返事の消失、送る前と後の停止、遅れて出る検索、控えを戻すことを混ぜ、失敗定義の 1〜4 番目を毎回確かめる。
- AC3　`cargo slot test --lib old_tag_price` が `ok`。37 の D3 の表の 3 行、前の額へ戻したとき、2 回続けて直したとき、画面に出ていた売価が古いときを見る。「替えた」を取り消すと、次に送る物が前の額になり、送る前に取り消せば何も送らない。
- AC4　合成の 3,000 商品で、まだ 1 つも無いレジへ、`next` と `done` の繰り返しで全部を送り終える。途中で止めて DB を開き直しても続きから進み、同じ商品を 2 度作らない。途中で直した売価と、途中で登録した商品は、次の 1 回で出る。`next` 1 回の時間を PR に書く（今は未実測）。
- AC5　`cargo slot test --lib migration`・`cargo slot test --lib base_version` が `ok`。新しい DB に 2 つの表と列ができ、実装の直前の main の最大の版の DB と控えは、起動でも復元でも断られ、中身が変わらない。
- AC6　前からの動きが変わらない。`cargo slot test` が全部 `ok`。`git diff origin/main -- src src-tauri/src/mnt src-tauri/src/biz/register_sales` に、`mnt/restore.rs` の試験のほかの差分が無い。
- AC7　`rg -in "square" src-tauri/src/biz/register_items src-tauri/src/db/register_items_repo.rs src-tauri/src/io/register_item.rs` の当たりが 0。
- AC8　`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

- **引用する設計正本**: 37、register-tables の 32・33、master-tables の §1、ADR の SPEC-SQ-D1〜D3・D11、34 の `ItemLinks` と `settle_open`。どれも updated in this PR。
- **作る前に探した楽な方法**（公式の文書は 2026-12-26 に確認）:

| 探した物 | 分かったこと | 使い方 |
|---|---|---|
| [外の台帳との同期](https://developer.squareup.com/docs/catalog-api/sync-with-external-system) | 両側に相手の番号を持たせる形を勧めている | アプリはレジの番号を保存し、レジの品には印を付ける。返事を失った後と、控えを戻した後の対応が、これで決まる |
| [変わった商品の読取り](https://developer.squareup.com/docs/catalog-api/webhooks) | 前の応答の `latest_time` から後だけを、削除も含めて読める | 毎回の全部の読取りは要らない。印は DB に置く |
| [商品の更新](https://developer.squareup.com/reference/square/catalog-api/upsert-catalog-object) | 1 つの店で同時に 1 件しか受けず、ほかは 429 で断る | 1 点ずつ送る形のままでよい。並べて送っても速くならない |
| [再送のキー](https://developer.squareup.com/docs/build-basics/common-api-patterns/idempotency) | 期限が書かれていない | 確かめた時間の中だけ使う |
| 今の code | 会計の芯に、対応を足した側が呼ぶ `settle_open` が在る。自動の控えに、裏で動く thread が在る | そのまま使う。送る待ちの一覧の表は作らない |

- **決まりを先に試した**: 37 の決まりだけを書いた合成のレジで、乱数の操作 60 回と、その後に全部を送り終えるまでを、20,000 通り流した（2026-12-26、Python、通信なし。`python3 -I model.py`。file は repo の外）。違反は 0 件。その間に、返事を失ったのが 105,194 回、レジで消えたのが 15,130 回、分からないまま止めたのが 1,924 回あった。決まりを 1 つずつ外すと、どれも違反が出た。

| 外した決まり | 出た違反（20,000 通りのうち） |
|---|---|
| 印で結ぶ（D4 の 1） | 二重 322、在るのに止まる 3,823 |
| 時間を過ぎたら送り直さない（D5） | 二重 224 |
| B を項目ごとに進める（D2） | レジの直しを上書き 4,105 |
| 控えを戻したら B を空にして読み直す（D8） | 二重 212、上書き 402 |
| 控えを戻したら、待っている送信を続けない（D8） | 上書き 20 |

  「B を項目ごとに」は、初めの案（品ごとにまとめて進める）で違反が出て直した決まりだ。Rust の実装ではまだ確かめていない。この試しに、名前と番号での結び方、税、JAN、色をまとめた商品は入っていない。
- **残る限界**: 控えを戻してすぐ全部を読んだとき、直前に作った品が検索にまだ出ていないと、2 つ目を作る（同じ試しで、戻す時間を 0 にすると二重 157）。後から出た品は、結ばれていない品として「レジの商品と合わせる」に出る。sandbox で見た遅れは 7 秒まで。
- **値が後で決まる物**: `RESEND_WINDOW`。日をまたぐ再送の 2 回目（2026-12-27 13:23 以降）で、品が増えなければ 24 時間、増えるか流していなければ、P17 と一緒に確かめる 10 分にする。数は L3b で決めてよく、この PR の試験は定数を使って境の前後を見る。
- **前提が崩れるとき**: P17 で、印が店の画面に出るか編集で消えれば、店に見せない独自項目に替える。変わるのは L3b の訳だけで、表と決まりは変わらない。P1 で、据え置きの端末が色を選べなければ、店内コードを付ける相手が変わる（D-214 の Revisit）が、SKU の作り方は同じだ。
- **「替えた」の取り消し**（TD-1927）: 値札を待つ間も、レジの売価を貼ってある額に合わせる（TD-1930）。取り消しは特別な処理なしで成り立つ。決まりをこの形に替え、取り消しも混ぜた模型で、20,000 通りの違反は 0 件（2026-12-26、`python3 -I model_a.py`。file は repo の外）。
- 判定: ready。

### L1 に求める物

1. 認証・版の header・店舗の確かめを済ませ、1 件の要求を送って、次の 4 つを見分けて返すこと: 答えが在る（本文と状態の番号）、断られた（エラーの一覧つき）、受け付けられていないのが確か（つながらない・期限切れ・混み合い）、分からない。
2. 自動の送り直しで、呼ぶ側が渡したキーと本文を変えないこと。
3. 混み合い（429）の待ち方。会計の読取りと商品の送信が、同じ待ち方を使うこと。
4. 今つながっているか、つなぎ直しが要るかを読めること。別の店舗に替わったときに、前の要求の答えを渡さないこと。

### sandbox で 1 回だけ確かめること（P17）

owner が流す。script は別の発注で作る。商品 3 点と m の単位 1 つを作り、全部消す。会計は作らない。

| すること | 答えで変わる所 |
|---|---|
| `user_data` に印を入れて作り、単件・一覧・変わった分の読取りで返るかを見る | 返らなければ、独自項目に替える |
| 印を保って売価を直し、もう一度読む | 消えれば同上 |
| script が止まり、owner が sandbox の管理画面でその商品を開く。印の字が見えるかを答え、名前を 1 字直して保存する。続きで読み直す | 見えるか消えれば同上 |
| 作ってから、変わった分の読取りに出るまでの秒数を測る | `RESEND_WINDOW` を過ぎた後に、どれだけ待てば「在るか分からない」を減らせるか |
| 10 分あけて、同じキー・同じ中身をもう一度送る | `RESEND_WINDOW` を 10 分にできるか |
| 8 桁の JAN を番号の欄に入れて送る | 断られるなら、8 桁の JAN は SKU にだけ入れ、番号の欄は空で送り、比べない |

端末か店でしか分からない物: 8 桁の JAN と `24` の番号をスキャナーで読めるか（P1）、据え置きの端末に売価が出るまでの時間（P6）、追跡がオフの品が止まらずに売れるか（P14）、3,000 商品が入った後の検索の速さ（P10）、店の回線で 1 点を送る時間。どれも L3a の決まりを変えない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-RITEM-D1（一覧を持たない） | 37 | `register_items` の `next` | T1・T12 | 画面は L3c |
| SPEC-RITEM-D2（違いの判断） | 37 | `judge.rs` | T2・T3・T12 | — |
| SPEC-RITEM-D3（値札）、TD-1590・1927・1930 | 37、master-tables §1 | `product_service`・`product_repo` | T4・T5・T15 | 印の画面は L3c |
| SPEC-RITEM-D4（結び方）、SPEC-SQ-D2 | 37、register-tables 32 | `read`・`link`・`unlink` | T6・T7 | 会計で使った品の付け替えは L5 |
| SPEC-RITEM-D5（次の 1 つ） | 37、register-tables 33 | `next` | T1・T8・T11 | 送信は L3b |
| SPEC-RITEM-D6（結果）、SPEC-SQ-D3 | 37 | `done`・`retry` | T8・T9・T12 | 税の番号の読み直しは L3b |
| SPEC-RITEM-D7（選び方） | 37 | `choose`・`update_product_in` | T10 | 画面は L3c |
| SPEC-RITEM-D8（控えの後）、SPEC-SQ-D11 | 37 | `forget_base` | T11・T12 | 呼ぶのは L8 |
| 34 の `settle_open`・`ItemLinks` | 34 | `link`・`read`・`links` | T7 | 芯は変えない |
| 設定の更新で書けない key | 38 §38.3 | `system_service` | T13 | — |
| 起点の版と、断る版 | 22 §3、D-201 | `schema_v_base`・`migration` | T14 | — |
| 商品の変更・価格改定・再送 | 30 §4.4・§4.4.1 | `product_service` | 今ある試験 | 応答の型は変えない |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D1・D5 | T1 登録・まとめて登録・仕入れの確定の商品が送られない。初めの大量の送信の後ろで待たされる | unit | `test_register_items_req402_new_products_and_price_changes_come_first` | 直しと新しい商品を先にする順を外す。全部読む前に送る |
| D2 | T2 表の 5 行のどれかが違う | unit | `test_register_items_req402_judges_each_field` | 行の順を入れ替える。`shared` の名前を送る |
| D2 | T3 改名を送っただけで、選ぶ前の売価の違いが消える（X3） | unit | `test_register_items_req402_rename_keeps_the_price_question` | B をまとめて進める |
| D3 | T4 値札を替える前に送る（X5・X6） | unit | `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | `old_tag_price` を見ない。片方の書く所だけで決める |
| D3 | T5 古い画面の「替えた」で、新しい売価まで送る | unit | `test_old_tag_price_req402_refuses_an_outdated_price` | 売価を比べない |
| D2・D3 | T15 「替えた」を取り消しても、レジが新しい額のまま残る（TD-1927） | unit | `test_old_tag_price_req402_undo_sends_the_old_price_again` | A に、貼ってある額でなく売価を使う |
| D4 | T6 色違いを取り違える。候補が在るのに新しく作る（X1・X8） | unit | `test_register_items_req402_links_only_a_unique_match` | 番号だけで結ぶ。候補の間も作る |
| D4、34 | T7 先に読んだ会計が、結んだ後も決まらない | unit | `test_register_items_req402_link_settles_open_sales` | `settle_open` を呼ばない。`gone` の行を `links` から外す |
| D5・D6 | T8 返事を失った後に二重に作る。直後と、時間を過ぎた後（X4） | unit | `test_register_items_req402_lost_reply_never_creates_twice` | キーを作り直す。時間を見ない。印で結ばない |
| D6 | T9 1 つ断られると後ろが止まる。同じ品を送り続ける。店が消した品を作り直す | unit | `test_register_items_req402_stopped_product_does_not_block_others` | `refused` を止めない。`gone` を止めない |
| D7 | T10 見せた後に変わった値で決まる。検査に通らない値が入る | unit | `test_register_items_req402_choice_uses_the_shown_values` | S を比べない。商品の変更の検査を通さない |
| D5・D8 | T11 開き直した後と、控えを戻した後に、古い値を送る（X9） | integration | `test_register_items_req402_restart_and_restored_copy` | B を空にしない。待っていた送信を続ける |
| D1〜D8 | T12 組み合わせで壊れる | unit（乱数） | `test_register_items_req402_random_operations_keep_the_rules` | Design Readiness の表の 5 つを、1 つずつ外す |
| 38 | T13 設定の更新から印を進める | unit | `test_upsert_setting_req901_refuses_register_items_read` | key を一覧に足さない |
| 22 | T14 前の版の DB を開く。1 つの商品がレジの 2 つの品に結ばれる | unit | `test_check_constraints_req402_register_items`、今ある `base_version` の試験 | 起点の番号を上げない。一意の索引を外す |

状態の遷移は、initial（一度も読んでいない）、pending（返事待ち）、success、refetch（読み直し）、restart、failure、retry を T1・T8・T9・T11 が受け持つ。Writer は、Would fail if の列を 1 つずつ注入して red を確かめる。
