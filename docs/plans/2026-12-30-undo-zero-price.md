# Plan Packet: 売価 0 円の商品に売価を付けて取り消したら、その額をレジへ送らない

店に届く物: 売価 0 円の商品に 500円を付け、レジへ送る前に「取り消す」を押せば、500円は送られない。取り消した後にまた売価を付けると、レジはその売価になり、「値札がまだ」が出る。値札を貼って「替えた」を 1 回押せば消える。初めて売価を付けただけなら、今と同じで何も出ない。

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

0 円、在庫 3 点の商品で、送り始める前に操作した時:

- 初めて 500円を付けただけなら、送る売価は 500円で、「値札がまだ」は出ない。
- 続けて取り消すと、送る売価は 0 円で、レジに無い商品は登録されない。「値札がまだ」は出ない。
- 続けて売価を付けると、500円でも 600円でも、送るのは今の売価で、「値札がまだ」が出る（TD-2167）。どう直しても、「替えた」を押すか、売り切れの後に品が入るまで続く。

1 円以上の札が在ると分かっている商品は、今と同じ。値札を替えるまで、レジは貼ってある額で待つ（TD-1590・TD-1930）。

### 失敗定義

- 取り消した額が、その場か、次に売価を付けた時に、レジへ送られる。
- 取り消した後に売価を付けたのに、「値札がまだ」が出ない。
- 500円で登録し、その札が貼ってある商品を 0 円にしてから 600円にすると、札より先に 600円がレジへ送られる。

### 非目的

- 取り消す前にレジへ送り始めた額を、止めるか消すこと。0 円は送らない（SPEC-RITEM-D2 の 4）ので、届いた額は残る。新しい登録の返事を失った時は、7 分以内なら、取り消した後でも同じ中身で送り直す（SPEC-RITEM-D5）。終わりの形は、初めの送信が届いていた時と同じ。止めるには、2 重の登録を防ぐ決まりを変えることになる。Ready の時に owner へ見せる。
- 取り消さずに打ち直した額。0 → 5,000 → 500円と打ち直すと、今も直した後も 5,000円・「値札がまだ」のままで、この計画では直らない。
- 見本（`src/ui/check/sample/back.ts`）と下絵 46 の「値札がまだ」の計算。見本に 0 円の商品は無く、店の版はこの列をまだ読まない。読む時に、L3c が合わせる。
- 売価を戻すほかの操作（まとめての価格改定、商品 CSV）に「取り消す」を足すこと。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `999eee5b`。商品をレジへ送る時計の PR（`feat/square-clock`、作業中）より先に main へ入れる。それまでは、レジへ商品を書く道が製品に無いので、害は出ない。

| file（`src-tauri/src/` から） | 変更 |
|---|---|
| `biz/product_service.rs` | 印の定数 `TAG_FIRST`・`TAG_UNSURE` を足し、`old_tag_after` を 37 の D3 の表に合わせる |
| `biz/register_items/mod.rs` | `old_tag` は額だけを読む。「値札がまだ」を決める `tag_waits` を足し、`differences` の `old_tags` が使う。`tag_replaced` は `TAG_FIRST` を返さず、`undo_tag_replaced` は `TAG_UNSURE` も受ける。`tag_replaced` の説明に、返すのは額とは限らないと書く |
| `db/product_repo.rs` | `ProductUpdates` の `old_tag_price` の説明だけ。意味は 37 の D3 を指す |
| `biz/register_items/tests.rs` | 試験を 1 つ足す（T1）。今ある試験は変えない |
| `biz/register_items/tests/world.rs` | 乱数の試験の世界に、アプリが持つはずの印（`marks`）を、製品の列とは別に持たせる。初めて付けた間は貼ったとみなし、0 円へ戻した後は、札が分からないとする。空の棚への入荷と「替えた」で消し、控えと一緒に戻す。送る売価と「値札がまだ」が、世界の札と合うかの確かめを足す |
| `docs/function-design/37-biz-register-items.md`・`20-io-product-repo.md`・`30-biz-product-service.md`、`docs/db-design/master-tables.md`、`docs/adr/2026-12-18-square-register.md` | この計画と一緒に直した。20 と 30 は、列の説明を繰り返さず、37 の D3 を指す。ADR は、SPEC-SQ-D3 の「値札と売価」に例外を 1 文足した |
| `docs/function-design/90-traceability.md` | 試験の名から作り直す（生成） |

売価を書く道は、商品の画面・レジの値に合わせる処理（`update_product_in`）と、まとめての価格改定・商品 CSV・仕入れの差額の承諾（`revise_price_in`）の 2 つで、どちらも `old_tag_after` を通る。`apply_stock_change` は、値を見ずに消すので変えない。列・索引・起点の版・command・`bindings.ts`・画面・依存も変えない。

### 採らなかった案

「今」は、0 → 500 → 取り消す で 500円を送る。訳は 37 の D3 にも書いた。

| 案 | 採らない訳 |
|---|---|
| 0 円へ直す時は、いつも忘れる | 500円で登録した商品を 0 → 600円と直すと、札より先に 600円を送る |
| 今の売価が 0 円なら送らないだけ | 0 → 500 → 取り消す → 600 で、500円を送る |
| 売価の履歴で、直前が 0 円かを見る | 500 → 0 → 500 → 取り消す で、500円の札を忘れる |
| 取り消した額を覚えて、次の額と比べる | 0 → 500 → 取り消す → 600 → 取り消す → 500 で、600円の札が在り得るのに知らせない |
| 取り消す時に、画面から前の札の額ごと戻す | 要求と返事に欄が増え、0 → 500 → 取り消す → 600 で知らせない |
| 別の列に持つ | DB の起点の版が上がる |

### 今と後

「まだ」は「値札がまだ」が付くこと。商品の画面に出るのは L3c からで、今の店の版には出ない。送る額が 1 円以上なら、レジに無い商品はその額で登録され、在る商品はその額に直る。0 円なら、無い商品は登録されず、在る商品はレジの前の額が残る。

| 初めの売価（在庫 3 点） | 操作 | 今: 送る額 | 後: 送る額 |
|---|---|---|---|
| 0円 | 500円にする | 500円 | 500円 |
| 0円 | 500円 → 取り消す | **500円、まだ** | **0円** |
| 0円 | 500円 → 取り消す → 600円 | **500円、まだ** | **600円、まだ** |
| 0円 | 500円 → 取り消す → 600円 → 700円 | **500円、まだ** | **700円、まだ** |
| 0円 | 500円 → 取り消す → 500円 | 500円 | **500円、まだ** |
| 0円 | 500円 → 取り消す → 600円 → 「替えた」 | 600円 | 600円 |
| 0円 | 500円 → 600円 | 500円、まだ | 500円、まだ |
| 0円 | 500円 → 600円 → 取り消す | 500円 | 500円 |
| 0円 | 500円 → 品が入る → 取り消す | **500円、まだ** | **0円** |
| 0円 | 500円 → 売り切れて品が入る → 取り消す | 500円、まだ（入った品の札は 500円） | 同じ |
| 0円、在庫 0 | 500円 → 3 点と数える → 取り消す | **500円、まだ** | **0円** |
| 0円、在庫 0 | 500円 → 取り消す → 600円 → 3 点と数える | 600円 | **600円、まだ** |
| 500円 | 0円 → 600円 | 500円、まだ | 500円、まだ |
| 500円 | 0円 → 取り消す | 500円 | 500円 |
| 480円 | 520円の後、取り消す・品が入る・売り切れる | 今ある試験のとおり | 同じ |

まとめての価格改定と CSV の取込みで、同じ額を同じ順に書いた時も、同じ関数を通るので同じ結果になる。

もう `old_tag_price` に残った 500 を直す処理は作らない。店はまだ使い始めておらず、残す DB が無い（[project-memory](../project-memory.md) の Stable Facts）。

### 札を貼った後に取り消した時

0 円の商品（在庫 3 点）で、同じ操作 0 → 500円 → 取り消す → 600円をした時。違うのは、取り消したのが 500円の札を貼る前か後かだけ。

| 取り消した時 | 棚の札 | 今 | 直した後 |
|---|---|---|---|
| 札を貼る前 | 無い | 500円、「値札がまだ」 | 600円、「値札がまだ」 |
| 札を貼った後 | 500円 | 500円、「値札がまだ」 | 600円、「値札がまだ」 |

アプリは札を貼ったことを知らないので、2 行はいつも同じ結果になる。owner は、取り消して別の額を付けた時も教えたほうがよいとした（TD-2167）。どちらの行も 600円の札はまだ貼っていないので、知らせは正しい。

下の行では、札を替えるまで、レジが札より先に 600円になる。値札が先の決まり（TD-1590・TD-1930）の例外になる。レジに 600円を送るのは、TD-2167 を受けた指揮者の案で、owner のはっきりした承認はまだ無い。500円で待たせると、上の行で、取り消した 500円がまたレジへ送られる。

## Acceptance Criteria

- AC1　`cargo slot test --lib old_tag_price` が全部通る。T1 が在り、今ある試験は変わっていない（`git diff origin/main...HEAD -- src-tauri/src/biz/register_items/tests.rs | grep '^-[^-]'` の出力が無い）。
- AC2　`cargo slot test` が全部通る。乱数の試験（`test_register_items_req402_random_operations_keep_the_rules`）の、売価の候補（0 円を含む）・回数・確かめる条件は減らさない。
- AC3　Test Plan の誤りを 1 つずつ入れると、書いた試験が確かめの文（`assertion` の `panicked at`）で落ち、`test result: FAILED` になる。
- AC4　`git diff --name-only origin/main...HEAD` が、Scope の file とこの packet だけを出す。
- AC5　`cargo fmt --check`、`cargo clippy --all-targets --all-features -- -D warnings`、`generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh`（引数なしと `--target plan`）が通る。

## Design Readiness

- 引用する設計正本: [37](../function-design/37-biz-register-items.md) の SPEC-RITEM-D2・D3・D5・D7・D8 と「受け入れる穴」、[20](../function-design/20-io-product-repo.md) の `ProductUpdates`、[30](../function-design/30-biz-product-service.md) §4.4・§4.4.1、[31](../function-design/31-biz-inventory-service.md) §12.2、[52](../function-design/52-ui-write.md) の UI-WRITE-D8、[商品の表](../db-design/master-tables.md)、[ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D3。
- 必要な設計成果物: 37 の D3・「受け入れる穴」・「L3c に渡すこと」、商品の表の `old_tag_price`、20・30 の列の説明、ADR の SPEC-SQ-D3 の例外をこの PR で直した。31・52 は、決め方を 37 に任せているので足りる。
- plan にしかない durable な判断の昇格先: 採った形と、採らなかった形の訳は、37 の D3 に書いた。
- 確かめた前提: 負の数は今まで書かれず、印と取り違える値は無い（売価は 0 円以上で、`old_tag_after` は売価からだけ作り、`undo_tag_replaced` は 0 円以下を断る）。列に CHECK は無い。値の意味を読む製品の code は、`product_service.rs` と `register_items/mod.rs` だけ（`rg old_tag src-tauri/src`。ほかは渡すか、NULL を書くだけ）。決まりは、棚の札を別に持つ計算で、値付け・取り消し・札を貼る・「替えた」とその取り消し・売り切れ・入荷・数え直し・控えの復元を総当たりした。今より悪くなるのは、下の「owner に見せる物」の 2 つの形だけだった。隔離した写しに製品の code と試験を入れ、`cargo slot test --lib` が全部通った（2026-12-30）。
- 時計の版 `77b06272`: 送る額は同じ `values_of` から取り、`old_tags` を読む所は `differences` のほかに無い。確かめる商品の数（`to_look`）にも、「値札がまだ」は入らない。だから、時計の側で直す物は無い。ぶつかるのは、`differences` の `old_tags` の行、`world.rs` の `restore` の頭、37 の「関数」の `tag_replaced` の行（どれも、時計が隣の行を直している）。写しに当てて両方の直しを残すと、値札・乱数・時計の試験が通った（2026-12-30）。後に入る側が、両方を残す。
- 延期した design gap: 見本と下絵の「値札がまだ」（非目的）。
- 絶対保証: 「取り消したら、直す前と同じ」と言うのは、在庫が在り、間に在庫も値札も動かず、まだ送り始めていない時だけ。抜け道は、非目的の、もう送り始めた額。
- owner に見せる物（Ready の時）:
  - 「札を貼った後に取り消した時」の表の下の行。一度取り消した商品は、次に「替えた」を押すまで、札を待たずに今の売価を送る。「値札がまだ」は出る。
  - 知らせが出る時。初めて売価を付けただけなら出ない。一度取り消した後に売価を付けたら、同じ額でも、在庫を後から数えた時でも出て、「替えた」を 1 回押す。
  - 非目的の、もう送り始めた額。
- 判定: ready（計画の確かめの審査に出せる）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-RITEM-D3（`old_tag_price` の決め方と、送る額） | 37、商品の表 | `old_tag_after`・`old_tag` | T1、今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced`、乱数の試験 | 非対象（画面に出るのは L3c から） |
| SPEC-RITEM-D3（「値札がまだ」） | 37 | `tag_waits`・`differences` | T1、乱数の試験 | 非対象（同上） |
| SPEC-RITEM-D3（「替えた」と、その取り消し） | 37 | `tag_replaced`・`undo_tag_replaced` | T1、今ある `test_old_tag_price_req402_refuses_an_outdated_price`・`test_old_tag_price_req402_undo_sends_the_old_price_again` | 非対象（ボタンは L3c） |
| SPEC-RITEM-D3（売り切れの後の入荷で消す） | 37、31 §12.2 | 変えない（`apply_stock_change`） | T1、今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | 非対象 |
| SPEC-SQ-D3（値札を替えた品から送る。一度取り消した品は例外） | ADR | `old_tag_after`・`old_tag`・`tag_waits` | T1、今ある `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | 非対象（同上） |
| SPEC-RITEM-D2（0 円は送らない） | 37 | 変えない（`judge`） | T1 | 非対象 |
| SPEC-RITEM-D5（返事を失った登録は、同じ中身で送り直す） | 37 | 変えない（`next`） | 今ある `test_register_items_req402_lost_reply_never_creates_twice` | 非対象 |
| SPEC-RITEM-D7（レジに合わせる） | 37 | 変えない | 乱数の試験 | 非対象 |
| SPEC-RITEM-D8（控えの後。値札の記録も控えの時に戻る） | 37 | 変えない | T1、乱数の試験 | 非対象 |
| 商品の変更・価格改定 | 20 の `ProductUpdates`、30 §4.4・§4.4.1 | 変えない（呼ぶ関数の中だけが替わる） | T1 が、商品の画面と同じ「商品の変更」だけの道と、価格改定で付けて商品の変更で戻す道を通る | 非対象 |
| UI-WRITE-D8（取り消しは前の売価を送る） | 52 | 変えない | 今ある `src/ui/check/edit.test.ts` | 非対象 |

L3 は置かない。画面の見た目も文も変わらず、レジへ送る道はまだ製品に無い。送る額は自動の試験で見られる。

## Test Plan

T1 は `test_old_tag_price_req402_cancelled_first_price_is_not_sent`（unit）。合成のレジと店（`World`）を使う。「今ある」は `test_old_tag_price_req402_waits_until_the_tag_is_replaced`、「乱数」は `test_register_items_req402_random_operations_keep_the_rules`。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D3 | 取り消した額を、新しい商品として登録する | unit | T1、乱数 | 印を付けない（今の決まり）。0→5,000→0 の後、レジの商品は 0 件、出る訳は「0 円なので送っていない」だけ |
| D3 | 商品の画面の道だけ、印を付けない | unit | T1、乱数 | `update_product_in` だけが印を捨てる。「商品の変更」だけで同じ操作をする |
| D3 | 取り消した後に売価を付けても、知らせない | unit | T1、乱数 | 売価を付けた時に `TAG_UNSURE` を消す。「値札がまだ」に `TAG_UNSURE` を数えない。0→5,000→0 の後、500→600→5,000→0→500円と直す間、売価が 1 円以上なら出る |
| D3 | 取り消した後に、前の額で待つ | unit | T1、乱数 | `TAG_UNSURE` から直した時に、直す前の売価を貼ってある額とみなす。印の数を、額として送る。上の列で、送るのはいつも今の売価 |
| D3 | 要らない時に知らせる | unit | T1、乱数 | 「値札がまだ」を、売価が 0 円の間、初めて付けた間、在庫が 0 の間のどれかで出す |
| D3 | 貼ってある札を忘れる | unit | T1、乱数 | 0 円へ直す時は、いつも忘れる。100円の札で 0→600、0→100→0→600、520→0→600 と直しても、レジは 100円 |
| D3 | 初めて付けた売価の札を、次の値上げで忘れる | unit | 今ある、乱数 | `TAG_FIRST` から別の額へ直しても、印のまま残す。0→110→120 の後に 110 が残る |
| D3 | 「替えた」の後も印が残るか、取り消しで戻らない | unit | T1 | `tag_replaced` が印を消さない、`TAG_UNSURE` を返さない、`TAG_FIRST` を返す。`undo_tag_replaced` が `TAG_UNSURE` を断る |
| D3 | 売り切れの後に入った品の札を忘れる | unit | T1 | 入荷で、印だけを消し忘れる。0→500→売り切れ→入荷→0→600 の後、レジは 500円 |
| D3 | 在庫が 0 の間の操作を忘れる | unit | T1 | 在庫が 0 の間は、印を付けない、`TAG_UNSURE` へ替えない、`TAG_UNSURE` を残さない。数える前に付けて後で取り消す列と、5,000→0→600 と直してから数える列 |
| D3・D8 | 控えを戻すと、知らせが消える | unit | T1、乱数 | 復元で印を消す。控え→「替えた」→復元の後、「値札がまだ」がまた出る |
| D2 | 届いた後に取り消すと、0 円を送る | unit | T1、乱数 | 0 円を送る。レジは前の額のまま、「0 円なので送っていない」が出る |

どれも、隔離した写しに 1 つずつ入れ、確かめの文で落ちるのを見た（2026-12-30）。
