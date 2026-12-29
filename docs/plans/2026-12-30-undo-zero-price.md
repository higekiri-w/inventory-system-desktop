# Plan Packet: 売価 0 円の商品に売価を付けて取り消したら、その額をレジへ送らない

店に届く物: 売価 0 円の商品に 500円を付け、「取り消す」を押せば、レジへ送る額も付ける前に戻る。画面・押す物・問い・文は変わらない。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

レジへ送る売価の決まり（[37](../function-design/37-biz-register-items.md) の SPEC-RITEM-D3）と、`products.old_tag_price` の値の意味を変えるため（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers) の「DB」「レジとの送受信」）。R2 は、表示だけの修正、開発の道具と docs、検査の code に限るので当たらない。行を消す処理と復元の code は無いので、R4 にも当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 売価 0 円、在庫 3 点の商品に 500円を付けて取り消すと、レジへ送る額も「値札がまだ」も、付ける前と同じになる。レジに無い商品は、登録されない。
- 値札を貼った商品の売価は、値札を替えるまで、貼ってある額のままレジへ送る（TD-1590・TD-1930）。

### 失敗定義

- 取り消した額が、その場か、次に売価を付けた時に、レジへ送られる。
- 500円の札が貼ってある商品を 0 円にしてから 600円にすると、札より先に 600円がレジへ送られる。

### 非目的

- 取り消す前にレジへ届いた額を、レジから消すこと。0 円は送らない（SPEC-RITEM-D2 の 4）。
- 37 の「受け入れる穴」に足した 2 つを塞ぐこと。どちらも、0 円から付けた売価を、取り消しでなく自分で 2 回以上打ち直した時だけ起きる。
- 見本（`src/ui/check/sample/back.ts`）と下絵 46 の「値札がまだ」の計算。見本に 0 円の商品は無く、店の版はこの印をまだ読まない。読む時に、L3c が合わせる。
- 売価を戻すほかの操作（まとめての価格改定、商品 CSV）に「取り消す」を足すこと。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `999eee5b`。商品をレジへ送る時計の PR（`feat/square-clock`、作業中）より先に main へ入れる。それまでは、レジへ商品を書く道が製品に無いので、害は出ない。

| file（`src-tauri/src/` から） | 変更 |
|---|---|
| `biz/product_service.rs` | `old_tag_after` の 1 か所。「貼ってある額が 0 円なら待たない」の条件を消し、0 を印として残す。印は、0 円へ直す時だけ読む |
| `biz/register_items/mod.rs` | `old_tag` は 1 円以上だけを札の額とみなす。`tag_replaced` は印の 0 を返さない |
| `biz/register_items/tests.rs` | 試験を 1 つ足す（T1）。今ある試験は変えない |
| `biz/register_items/tests/world.rs` | 乱数の試験の世界は、0 円から売価を付けた瞬間に札を貼ったとみなす。次に 0 円へ戻したら、貼っていなかったことにする（`fresh`。控えと一緒に戻す）。印の 0 は、札の額として読まない |
| `docs/function-design/37-biz-register-items.md`・`docs/db-design/master-tables.md` | この計画と一緒に直した |
| `docs/function-design/90-traceability.md` | 試験の名から作り直す（生成） |

売価を書く道は、商品の画面・レジの値に合わせる処理（`update_product_in`）と、まとめての価格改定・商品 CSV・仕入れの差額の承諾（`revise_price_in`）の 2 つで、どちらも `old_tag_after` を通る。だから、直す所は 1 つで足りる。列・索引・起点の版・command・`bindings.ts`・画面・依存は変えない。

### 案の比べ

| 案 | 0→500→取り消す | 500→0→600 | 480→520→0→取り消す | 足す物 |
|---|---|---|---|---|
| 今 | **500円を送る** | 500円 | 480円 | — |
| (a) 0 円へ直す時は、いつも待たない | 送らない | **600円を送る**（札は 500円） | **520円を送る**（札は 480円） | 条件 1 つ |
| (b) 取り消しの時に、直す前の札の額ごと戻す | 送らない | 500円 | 480円 | 要求と返事の欄。画面の code も変わる |
| (c) 今の売価が 0 円なら送らない | 送らない。ただし **500円が残り、次に 600円を付けても 500円を送る** | 500円 | 480円 | 条件 1 つ |
| (d) 売価の履歴で、直前が 0 円だったかを見る | 送らない | 500円 | 480円。ただし 500→0→500→取り消す で、**500円の札を忘れる** | 履歴を読む関数 |
| **採る形**: 0 円から付けた印として、同じ列に 0 を残す | 送らない | 500円 | 480円 | 無し（条件の置き換え） |

札の額を忘れるか、貼っていない額を覚えるかは、「今の 500円は、札の無い 0 円から付けたのか」が分からないと決められない。今の列は、0 円から付けた時も、値札を替え終えた時も NULL で、2 つを見分けられない。0 は今まで書かれない値なので、印に使える。

売価が 0・100・200・300円の 4 つ、在庫が 3 点の時に、決まりを小さい計算に写し、行き着く全部の状態から 1 回直して戻すと、送る額が変わる組は、今 3、(a) 6、(d) 3、採る形 0（2026-12-30、手元の script。repo には入れない）。

### 今と後

「まだ」は「値札がまだ」が付くこと。商品の画面にこの印が出るのは L3c からで、今の店の版には出ない。送る額が 1 円以上なら、レジに無い商品はその額で登録され、在る商品はその額に直る。0 円なら、無い商品は登録されず、在る商品はレジの前の額が残る。

| 初めの売価（在庫 3 点） | 操作 | 今: 送る額 | 後: 送る額 |
|---|---|---|---|
| 0円 | 500円にする | 500円 | 500円 |
| 0円 | 500円 → 取り消す | **500円、まだ** | **0円** |
| 0円 | 5,000円 → 取り消す → 500円 | **5,000円、まだ** | **500円** |
| 0円 | 500円 → 600円 | 500円、まだ | 500円、まだ |
| 0円 | 500円 → 600円 → 取り消す | 500円 | 500円 |
| 500円 | 0円（わざと） | 500円、まだ | 500円、まだ |
| 500円 | 0円 → 600円 | 500円、まだ | 500円、まだ |
| 500円 | 0円 → 取り消す | 500円 | 500円 |
| 480円 | 520円 | 480円、まだ | 480円、まだ |
| 480円 | 520円 → 取り消す | 480円 | 480円 |
| 480円 | 520円 → 品が入る → 取り消す | 480円 | 480円 |
| 480円 | 520円 → 売り切れる → 取り消す | 520円の後、480円 | 同じ |
| 480円 | 520円 → 売り切れて品が入る → 取り消す | 520円、まだ（入った品の札は 520円。TD-1936） | 同じ |
| 0円 | 500円 → 品が入る → 取り消す | **500円、まだ** | **0円** |
| 0円 | 500円 → 売り切れる → 取り消す | 0円 | 0円 |
| 0円 | 500円 → 売り切れて品が入る → 取り消す | 500円、まだ（入った品の札は 500円） | 同じ |
| 0円 | 500円の札を貼り、後でわざと 0円 → 600円 | 500円、まだ | **600円**（37 の「受け入れる穴」） |

売価の一括変更と CSV の取込みで、同じ額を同じ順に書いた時も、同じ関数を通るので同じ結果になる。

もう `old_tag_price` に残った 500 を直す処理は作らない。店はまだ使い始めておらず、残す DB が無い（[project-memory](../project-memory.md) の Stable Facts）。

## Acceptance Criteria

- AC1　`cargo slot test --lib old_tag_price` が全部通る。T1 が在り、今ある 3 つの試験の中身は変わっていない（`git diff origin/main...HEAD -- src-tauri/src/biz/register_items/tests.rs | grep '^-[^-]'` の出力が無い）。
- AC2　`cargo slot test` が全部通る。乱数の試験（`test_register_items_req402_random_operations_keep_the_rules`）の、売価の候補（0 円を含む）・回数・確かめる条件は減らさない。
- AC3　Test Plan の誤りを 1 つずつ入れると、書いた試験が確かめの文（`assertion` の `panicked at`）で落ち、`test result: FAILED` になる。
- AC4　`git diff --name-only origin/main...HEAD` が、Scope の file とこの packet だけを出す。
- AC5　`cargo fmt --check`、`cargo clippy --all-targets --all-features -- -D warnings`、`generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh`（引数なしと `--target plan`）が通る。

## Design Readiness

- 引用する設計正本: [37](../function-design/37-biz-register-items.md) の SPEC-RITEM-D2・D3・D7・D8 と「受け入れる穴」、[30](../function-design/30-biz-product-service.md) §4.4・§4.4.1、[31](../function-design/31-biz-inventory-service.md) §12.2、[52](../function-design/52-ui-write.md) の UI-WRITE-D8、[商品の表](../db-design/master-tables.md)。
- 必要な設計成果物: 37 の D3 と「受け入れる穴」、商品の表の `old_tag_price` をこの PR で直した。30・31・52 は、決め方を 37 に任せているので足りる。
- plan にしかない durable な判断の昇格先: 採らなかった形と訳は、37 の D3 に書いた。
- 確かめた前提: 0 は今まで書かれない（`old_tag_after` は貼ってある額が 0 円なら None、`undo_tag_replaced` は 0 円以下を断る）。列に CHECK は無い。`old_tag_price` を読む製品の code は、Scope の 2 つの file だけ（`rg old_tag_price src-tauri/src`）。隔離した写しに製品の code と試験を入れ、`cargo slot test --lib` が全部通った（2026-12-30）。
- 時計の作業中の版 `1d954f4e` には、製品の code と `tests.rs` がそのまま入り、`world.rs` の `restore` の頭の 2 行だけがぶつかる（写しで `git apply --3way`）。後に入る側が、両方の直しを残す。
- 延期した design gap: 見本と下絵の「値札がまだ」（非目的）。
- 絶対保証: 「取り消したら、直す前と同じ」と言うのは、在庫が在り、間に在庫も値札も動いていない時だけ。抜け道は 37 の「受け入れる穴」と、非目的の、もう届いた額。
- owner に聞く物: 無い。値札が先（TD-1590）、レジは貼ってある額（TD-1930）、珍しい場合を問いや文に書き足さない（TD-1775）は決まっている。
- 判定: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-RITEM-D3（貼ってある額、印の 0） | 37、商品の表 | `old_tag_after`・`old_tag` | T1、今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced`、乱数の試験 | 非対象（画面に出るのは L3c から） |
| SPEC-RITEM-D3（「替えた」と、その取り消し） | 37 | `tag_replaced` | T1、今ある `test_old_tag_price_req402_refuses_an_outdated_price`・`test_old_tag_price_req402_undo_sends_the_old_price_again` | 非対象（ボタンは L3c） |
| SPEC-RITEM-D3（売り切れの後の入荷で消す） | 37、31 §12.2 | 変えない（`apply_stock_change`） | 今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | 非対象 |
| SPEC-RITEM-D2（0 円は送らない） | 37 | 変えない（`judge`） | T1 | 非対象 |
| SPEC-RITEM-D7・D8（レジに合わせる、控えの後） | 37 | 変えない | 乱数の試験 | 非対象 |
| 商品の変更・価格改定 | 30 §4.4・§4.4.1 | 変えない（呼ぶ関数の中だけが替わる） | T1 が 2 つの道を代わる代わる通る | 非対象 |
| UI-WRITE-D8（取り消しは前の売価を送る） | 52 | 変えない | 今ある `src/ui/check/edit.test.ts` | 非対象 |

L3 は置かない。画面の見た目も文も変わらず、レジへ送る道はまだ製品に無い。送る額は自動の試験で見られる。

## Test Plan

T1 は `test_old_tag_price_req402_zero_price_comes_back_without_a_tag`（unit）。合成のレジと店（`World`）で、売価を書く 2 つの道を代わる代わる使う。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D3 | 0 円の商品に付けて取り消した額を、新しい商品として登録する | unit | T1 | 0 円から付けた時に印を残さない（今の決まり）。0→5,000→0 の後、レジの商品は 0 件、出る訳は「0 円なので送っていない」だけ |
| D3 | 取り消した額が残り、次に付けた売価の代わりに送られる | unit | T1 | 今の売価が 0 円の時に送らないだけにする（案 c）。0→5,000→0→500 の後、レジは 500円で「値札がまだ」は 0 件 |
| D3 | 0 円を通ると、貼ってある札を忘れる | unit | T1 | 0 円へ直す時は、いつも待たない（案 a）。100円の札で 0→600、0→100→0→600（案 d も落ちる）、520→0→600 と直しても、レジは 100円 |
| D3 | 0 円から付けた売価の札を、次の値上げで忘れる | unit | 今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | 印の 0 を、ほかの額へ直す時も貼ってある額として読む。0→110→120 の後に 110 が残る |
| D3 | 印の 0 を、札の額として扱う | unit | T1、今ある `test_register_items_req402_new_products_and_price_changes_come_first` | `old_tag` が 0 も返す。0→100 の後、レジに 100円で届き、「値札がまだ」の数に入らない |
| D3 | 「替えた」が、消した額として 0 を返す | unit | T1 | `tag_replaced` が印の 0 をそのまま返す |
| D2 | 届いた後に取り消すと、0 円を送る | unit | T1 | 0 円を送る。レジは 500円のまま、「0 円なので送っていない」が出る |
| D3・D7・D8 | 操作が重なると、札と違う額を送る | unit | 今ある `test_register_items_req402_random_operations_keep_the_rules` | 世界の側に `fresh` の決まりを入れないと、種 400・748 が「札と違う額を送った」で落ちる。世界だけを新しくして今の決まりへ戻すと、種 288・400・748 が落ちる |

D2 の行のほかは、どれも隔離した写しに 1 つずつ入れ、確かめの文で落ちるのを見た（2026-12-30）。D2 の決まりは変えないので、入れていない。
