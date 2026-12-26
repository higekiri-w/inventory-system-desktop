# 商品をレジへ送る芯: 店の商品とレジの商品を結び、違いから送る物を求める

## Workflow State

- Risk: R3
- Plan Commit: 5f17982e1cf06aa1aadeaf90cf2e9022d3fa02f6
- Amendments: 3fd11e62b6ff16e14398d74c0d6f10adc67b2b14

## Risk

Risk: R3

DB の起点に 2 つの表と 1 つの列を足し、売価を直す所と品が入る所で、貼ってある値札の額を残すか消す。レジへ何を送るかを決める、後の段が頼る決まりでもある。通信・画面・command は足さない。行を消す処理も移し替えも無く、控えを戻す code に触れないので、R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

合成のレジの商品を渡すと、結ぶ物、店が選ぶ物、次に送る 1 つが、[37](../function-design/37-biz-register-items.md) のとおりに出る。返事を失っても、アプリを閉じても、控えを戻しても、同じ商品をレジに 2 つ作らず、送れていない商品を黙って落とさない。

### 失敗定義

- 店の人が何もしていないのに、同じ商品がレジに 2 つできる（37 の「受け入れる穴」と、下の「残る限界」を除く）。
- 送れていない商品が、これから送る物にも、店が見る物にも出ない。
- レジの側で直した値を、店が選ぶ前にアプリの値で上書きする。
- 値札を替える前に、直した売価を送る。0 円を送る。
- いくつかの商品の送信が失敗し続けている間、ほかの商品が届かない。
- 今の商品の登録・変更・仕入れの結果が変わる。

### 非目的

- Square との通信、訳、動かす時計、command（L3b）。画面（L3c）。鍵と再試行（L1）。
- 控えを戻す処理から `forget_base` を呼ぶこと（L8）。店内コードをレジの番号とも照らすこと（L2）。
- 会計で使った品の付け替え（L5）。
- レジの在庫の数、画像、分類を送ること。レジで色をまとめて作った商品の、名前と税を直すこと。
- 商品ごとの、送った履歴の画面。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、商品のキー（#453）が入った main。

### 分け方

| 順 | PR | 中身 | 始める条件 |
|---|---|---|---|
| L3a | **この packet** | 表、違いの求め方、送る品の選び方、結果の受け方、値札の記録 | 無い |
| L3b | 送受信 | Square の型との訳、1 点ずつの送信、時計、command | L1・L3a、P7・P14 |
| L3c | 画面 | 「レジの商品と合わせる」・商品・ホーム・設定。合格の条件と下絵の直しは 37 の「L3c に渡すこと」 | L3b、同じ画面をつなぐ PR、P15、商品の取込み範囲の決定 |

L3a を先に出すのは、会計の芯（L4a）と同じ理由だ。難しいのは、返事を失った後と、両側で直した後の決まりで、これは通信が無くても全部試せる。L1 は待たない。

### 設計の正本

この packet と同じ branch で、先に入れた。

| 正本 | 決めていること |
|---|---|
| [37](../function-design/37-biz-register-items.md) | 型、SPEC-RITEM-D1〜D8、関数、L3b と L3c に渡すこと |
| [レジの商品の表](../db-design/register-tables.md) | 32 と 33、読んだ所の印 |
| [商品の表](../db-design/master-tables.md) | `old_tag_price` |
| [初期投入の手順書](../initial-load-runbook.md) | レジにつなぐのは、取り込みの照合が合って最初の backup を作った後 |
| [Square の ADR](../adr/2026-12-18-square-register.md) | D2・D3、Square の挙動、P3・P17、L3a〜L3c、X1・X2・X4・X8・X9・X81。sandbox の試し（2026-12-25・26）の答えを入れた |

### 実装で触る file

`src-tauri/src/` からの path。

| file | 変更 |
|---|---|
| `io/register_item.rs`（新規）、`io/mod.rs` | adapter と受け渡す型（`RegisterItem`・`ItemValues`・`Step`・`Sending`・`Answer`）。io は biz を使えないので、ここに置く |
| `db/register_items_repo.rs`（新規）、`db/mod.rs` | 2 つの表の読み書き |
| `biz/register_items/`（新規。`mod.rs`・`judge.rs`・`tests.rs`）、`biz/mod.rs` | 37 の関数（`tag_replaced`・`undo_tag_replaced` もここに置く）。まだどこからも呼ばないので、`biz/mod.rs` の行と、L3b の adapter だけが作る `Answer` に `#[cfg_attr(not(test), expect(dead_code))]` を付ける |
| `biz/product_service.rs` | `update_product` の中身を、開いている transaction で動く `update_product_in` に分ける（`revise_price_in` と同じ形）。`update_product_in` と `revise_price_in` が、`old_tag_price` を決める 1 つの関数を通る |
| `biz/inventory_service/common.rs` | `apply_stock_change` が、在庫の多いほうも 0 以下の商品の数を増やすとき、`old_tag_price` を NULL にする（TD-1936） |
| `db/product_repo.rs` | `ProductUpdates` に `old_tag_price`。`Product` には足さない（command の型を変えないため）。読む関数を 1 つ足す |
| `biz/system_service.rs` | 設定の更新から `register_items_read` を断る。今ある一覧に key を 1 つ足す |
| `db/schema_v_base.rs`、`db/migration.rs`、`db/test_support.rs` | 表 2 つ・列 1 つ・索引 1 つと、起点の番号・hash・一覧・`seed_every_table` |
| `lib.rs`・`mnt/restore.rs` の試験、`mnt/restore_product_tests.rs`（列が 1 つ増えて、行の先頭の byte の数が 1 ずれる）、`src-tauri/tests/design_compliance_test.rs` | 断る版の数。37 の登録 |
| `docs/function-design/22-mnt-migration.md`・`docs/decision-log.md`（D-201）・`docs/function-design/38-biz-system-service.md`・`docs/function-design/30-biz-product-service.md`（§4.4 から 37 の D3 を指す）・`docs/function-design/20-io-product-repo.md`（`ProductUpdates` の列と、価格改定が書く列）・`docs/function-design/31-biz-inventory-service.md`（§12.2 から 37 の D3 を指す）・`docs/spec/requirements.md`・`docs/spec/requirements-coverage.md`（REQ-402 の行）・`docs/function-design/90-traceability.md`（生成） | 同期 |
| 上の設計の正本、`docs/FUNCTION_DESIGN.md`、`docs/DB_DESIGN.md`（番号つきの一覧の 32・33 と、分類の表） | 「設計済み・未実装」を外す |

- **起点の番号**は、実装の直前の main の最大の版より大きくする。今の main が 33 なので、34 以上になる。
- **使い回すもの**: 対応を足した後の求め直しは `biz::register_sales::settle_open`、設定は `system_repo` の `get_setting`・`upsert_setting`、キーは `uuid`、時刻は `chrono`。依存は足さない。
- 登録・まとめて登録・仕入れの確定に、レジへ送るための記録は足さない。送る物を違いから求めるからだ。`src/`・`src/lib/bindings.ts`・`mnt/restore.rs` の製品の code・会計の芯も変えない。
- **前の JAN の別名（D-122）は作らない（TD-1927）。** 売上はレジの番号でたどるので、集計には要らない。前のバーコードが付いた現物は、レジの画面で商品を選べば売れる。バーコードが変わる商品は年に数品（TD-360）。未実装の設計を、同じ PR で消す: `master-tables.md` の §1a、`20-io-product-repo.md` の IO-01-D5、`30-biz-product-service.md` の §4.9、`docs/DB_DESIGN.md` の表の一覧の 1a、`docs/architecture/biz-task-specs.md` の「前の JAN の別名」、`docs/backlog.md` の「JAN の別名の runtime」。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1　`cargo slot test --lib register_items` で、Test Plan の `register_items` の試験が全部 `ok`。
- AC2　乱数の試験 `test_register_items_req402_random_operations_keep_the_rules` が、決まった種の 1,000 通りで `ok`。登録、売価（0 円を含む）と名前と税と番号の直し、値札の交換と取り消し、売り切れと入荷、数の打ち間違いと直し、廃番、レジの側の直し（空の売価と税を含む）・まとめ・削除、両側の選択、結ぶ・外す・もう一度送る、返事の消失、`NotSent`、`Refused`、送る前と後の停止、続けて失敗する商品、変わった分だけの読取り、遅れて出る検索、控えを戻すこと、PC の時計のずれと眠り（選んでから出すまでを含む）、番号で読む要求か書く要求だけが失敗し続ける商品、開き直しての全部の読取り、「レジだけに置く」、番号の無い手作りの品、前後に空白の在る商品名を混ぜ、送ってから返事が来るまでの間と、読んでから保存するまでの間にも操作を入れる。失敗定義の 1〜5 番目を確かめ、5 番目は、3 商品が失敗し続けている最中に見る。現物の札の額・店の直し・品の正しい相手は、製品の判断の関数と B を使わずに追う。名前も番号も単位も同じで、人にも分けられない組は、正しい相手を書き替えずに、件数だけを出す。同じ file に、Test Plan の T12 の固定の列も置く。
- AC3　`cargo slot test --lib old_tag_price` が `ok`。37 の D3 の表の 3 行、0 円から直したとき、在庫の写しが 0 で範囲が 0〜1 のとき、売り切れて入荷したとき（仕入れと、詰め替え・切り分け）、数を 0 と打って直したとき、廃棄を取り消したとき、前の額へ戻したとき、2 回続けて直したとき、画面に出ていた売価が古いときを見る。まとめての価格改定と商品 CSV の売価の直しが途中で失敗すれば、値札の額も全部戻る。「替えた」を取り消すと、次に送る物が前の額になり、送る物を選ぶ前に取り消せば何も送らない。
- AC4　合成の 3,000 商品で、まだ 1 つも無いレジへ、`next` と `done` の繰り返しで全部を送り終える。途中で止めて DB を開き直しても続きから進み、同じ商品を 2 度作らない。途中で直した、レジに在って送れる売価か、途中で登録した商品は、次の 1 回で出る。両方なら、直し、登録の順に続けて出る。`next` 1 回の時間を PR に書く（今は未実測。Square の側は、5,000 点が在る時で 1 点 0.46 秒）。
- AC5　`cargo slot test --lib migration`・`cargo slot test --lib base_version` が `ok`。新しい DB に 2 つの表と列ができ、実装の直前の main の最大の版の DB と控えは、起動でも復元でも断られ、中身が変わらない。
- AC6　前からの動きが変わらない。`cargo slot test` が全部 `ok`。`git diff origin/main -- src src-tauri/src/mnt src-tauri/src/biz/register_sales` に、`mnt/restore.rs` と `mnt/restore_product_tests.rs` の試験のほかの差分が無い。
- AC7　`rg -in "square" src-tauri/src/biz/register_items src-tauri/src/db/register_items_repo.rs src-tauri/src/io/register_item.rs` の当たりが 0。
- AC8　`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

- **引用する設計正本**: 37、register-tables の 32・33、master-tables の §1、ADR の SPEC-SQ-D1〜D3・D11。どれも updated in this PR。34 の `ItemLinks` と `settle_open` は、変えずに使う。
- **作る前に探した楽な方法**（公式の文書は 2026-12-26 に確認）:

| 探した物 | 分かったこと | 使い方 |
|---|---|---|
| [外の台帳との同期](https://developer.squareup.com/docs/catalog-api/sync-with-external-system) | 両側に相手の番号を持たせる形を勧めている | アプリはレジの番号を保存し、レジの品には印を付ける。返事を失った後と、控えを戻した後の対応が、これで決まる |
| [変わった商品の読取り](https://developer.squareup.com/docs/catalog-api/webhooks) | 前の応答の `latest_time` から後だけを、削除も含めて読める | 毎回の全部の読取りは要らない。印は DB に置く |
| [商品の更新](https://developer.squareup.com/reference/square/catalog-api/upsert-catalog-object) | 1 つの店で同時に 1 件しか受けず、ほかは 429 で断る | 1 点ずつ送る形のままでよい。並べて送っても速くならない |
| [再送のキー](https://developer.squareup.com/docs/build-basics/common-api-patterns/idempotency) | 期限が書かれていない | sandbox で確かめた 10 分の中で終わるように、7 分までに送り始める |
| 今の code | 会計の芯に、対応を足した側が呼ぶ `settle_open` が在る。自動の控えに、裏で動く thread が在る | そのまま使う。送る待ちの一覧の表は作らない |

- **決まりを先に試した**: 37 と、後の時計（L3b の設計書 39）の決まりを、1 つの合成の Square と合成の店で流した（2026-12-26、Python、通信なし。file は repo の外）。固定の操作の列 136 本が ok（`python3 -I -B final.py fixed`）。乱数の操作は 40,000 通りで違反 0（`python3 -I -B final.py random 0 1000` から 1,000 ずつ 40 本。人にも分けられない組は 6 つ）。審査と反例探しで受けた操作の列は、固定の列に入れた（取り込みの取り消しは表の決まりなので除く。受け入れる穴のうち、時計が 3 分より多く戻る場合は流していない）。
- **誤りを入れて試した**: 決まりを 93 個、1 つずつ外すか前の形に戻した。固定の列の回（`python3 -I -B final.py faults 0`）では、93 個とも落ちた。乱数の回（`python3 -I -B final.py faults 100`）で、乱数 100 通りで落ちたのは 30 個。乱数の回は先に流した物で、そのとき固定の列で落ちなかった 1 個（`findall`）は、列を足した後の固定の回で落ちた。落ちにくい物が在るので、Rust の試験でも固定の列を使う。会計の求め直しは、この試しに入っていない。
- **Rust の実装での測定**（2026-12-26、WSL）: 3,000 商品を送り終えるまでの `next` は、最適化した組み立てで平均 4.3 ms・最大 11.9 ms（`cargo slot test --release --lib three_thousand -- --nocapture` の出力「next 3004 回: 平均 4.319372ms、最大 11.862955ms」）。乱数は 40,000 通りで違反 0、人にも分けられない組は 7 つ（乱数の試験の種の数を 40,000 に替えて流した）。誤りは 116 個を 1 つずつ入れ、115 個が固定の試験で落ちた。残る 1 個は、候補を送った値で見るときに、送った店内コードを見ない形で、店内コードは後から消えないので動きが変わらない。
- **大量の登録の間に返事を失うと**（同じ試し、1 点 0.45 秒）: 届いていれば、次の読取りで結ばれ、店には何も見えない。届いていなければ、ほかの新しい商品の後に送り直す。260 点なら 2 分、650 点なら 5 分で届いた。1,000 点では 7 分を過ぎ、「レジに在るか分からない」と「もう一度送る」が出た。
- **失敗し続ける商品が在ると**（同じ試し）: 3 回失敗してから回復した直しは、失敗し続ける商品が 3 つなら 4 分、12 なら 13 分で届いた。新しい商品の作成が届かず、返事も無いときは、3 つなら 4 分で届き、6 つなら 7 分を過ぎて「レジに在るか分からない」になった。
- **残る限界**: 37 の「受け入れる穴」のほかに 1 つ。控えを戻してすぐ全部を読んだとき、直前に作った品が検索にまだ出ていないと、2 つ目を作る。後から出た品は、結ばれていない品として出る。sandbox では、作って 0.2 秒で変わった分の読取りに出た（TD-1934）。
- **値が後で決まる物**: 無い。`RESEND_WINDOW` は 7 分に決めた（37 の D5）。日をまたぐ再送の 2 回目（2026-12-27 13:23 以降）の答えは待たない。読む間隔と重ねる幅は L3b が決める。
- **前提が崩れるとき**: P1 で、据え置きの端末が色を選べなければ、店内コードを付ける相手が変わる（D-214 の Revisit）が、SKU の作り方は同じだ。
- **「替えた」の取り消し**（TD-1927）: 値札を待つ間も、レジの売価を貼ってある額に合わせる（TD-1930）。取り消しは特別な処理なしで成り立つ。上の試しに、取り消しも入っている。
- **売り切れた商品**（TD-1936）: 在庫が無くなった時に「値札がまだ」が消え、レジも新しい売価にする。`old_tag_price` を消すのは、その後に品が入った時（37 の D3）。
- **登録したときに古い札が残る品**（ADR の X1。owner に見せる）: 登録の欄は足さない。古い札の額で登録してから売価を直せば、札を替えるまで、レジは古い札の額になる。初めから新しい売価で登録すると、レジは札より先に新しい額になる。
- 判定: ready。

### L1 に求める物

1. 認証・版の header・店舗の確かめを済ませ、1 件の要求を送って、次の 4 つを見分けて返すこと: 受けた（2xx の本文）、断られた（エラーの一覧つき）、受け付けられていないのが確か（つながらない・期限切れ・混み合い）、分からない。
2. 自動の送り直しで、呼ぶ側が渡したキーと本文を変えないこと。呼ぶ側が「この間だけ出してよい」時刻の範囲（37 の `within`）を渡したら、初めの回も送り直しも、出す直前に UTC の時刻と比べ、外なら出さないこと。L1 の実装で 45 の D5 に足す。入るまで、L3b は送り始めない。
3. 混み合い（429）の待ち方。会計の読取りと商品の送信が、同じ待ち方を使うこと。
4. 今つながっているか、つなぎ直しが要るかを読めること。別の店舗に替わったときに、前の要求の答えを渡さないこと。

### sandbox の答え（P17、済み）

2026-12-26 に owner が流した（TD-1933〜1935・1937・1946・1953）。右の列は、答えで 37 のどこが決まったか。

| 聞いたこと | 答え | 37 の決まり |
|---|---|---|
| `user_data` の印は、単件・一覧・変わった分の読取りで返り、API で直した後も残るか | 残る。印で検索もできる | D4 の 1 が成り立つ。印は `user_data` に入れる |
| Square の画面に字が見えるか。画面で名前を直した後も残るか | 商品の画面で探したが、見つからなかった。残る | 同じ |
| 画面で商品を複製すると、印も写るか | 写らない。JAN は写る | 写しは D4 の 3 の候補になり、店が答える。写しを取り違えて結ばない |
| 同じキーでもう一度送る（同じ中身で 10 分後。中身を替えて直後） | 品は増えない。中身を替えると 400 で断られ、初めの値のまま | D5 の `RESEND_WINDOW` は、時計のずれと届くまでの時間に 3 分を空けて、7 分 |
| 8 桁の JAN を番号の欄に入れて送る | 受けて、同じ 8 桁で返る | D2 のまま、そのまま送って比べる |
| 消した商品を読むと、何が返るか | 変わった分でも全部でも、消えたと分かる形で返る。付いているのは番号と名前だけ。番号での 1 件の読取りは 404 | D6 の `gone` は、`register_items` に行の在る品だけに当てる。無い品は「受け入れる穴」。消えたと言うのは、消えたと分かる形で返った物だけ（39） |
| 変わった分の読取りの境 | 前の応答の `latest_time` から続けて、抜けは無い。ちょうど同じ時刻の物は入らない。読んでいる間に直した物も、次の読取りに出た | `read` は同じ品を何度読んでも結果が同じなので、短く重ねて読む（L3b） |
| 商品が 5,000 点在る時の秒数 | 登録 0.46 秒、番号で読む・直す・読む 0.99 秒、変わった分の読取り 0.29 秒（どれも平均）。全部の読取りは 51 ページで 20 秒 | 1 点ずつ送る形のまま。3,000 点なら約 23 分（計算） |

端末か店でしか分からない物: 8 桁の JAN と `24` の番号をスキャナーで読めるか（P1）、据え置きの端末に売価が出るまでの時間（P6）、追跡がオフの品が止まらずに売れるか（P14）、3,000 商品が入った後の端末の検索の速さ（P10）、店の回線で 1 点を送る時間。どれも L3a の決まりを変えない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-RITEM-D1（一覧を持たない） | 37 | `register_items` の `next` | T1・T12 | 画面は L3c |
| SPEC-RITEM-D2（違いの判断） | 37 | `judge.rs` | T2・T3・T12 | — |
| SPEC-RITEM-D3（値札）、TD-1590・1927・1930・1936 | 37、master-tables §1 | `product_service`・`product_repo`・`apply_stock_change`・`tag_replaced`・`undo_tag_replaced` | T4・T5・T15 | 印の画面は L3c |
| SPEC-RITEM-D4（結び方）、SPEC-SQ-D2 | 37、register-tables 32 | `read`・`link`・`unlink` | T6・T7 | 会計で使った品の付け替えは L5 |
| SPEC-RITEM-D5（次の 1 つ） | 37、register-tables 33 | `next` | T1・T8・T9・T11 | 送信と、返事が無い間の止め方は L3b |
| SPEC-RITEM-D6（結果）、SPEC-SQ-D3 | 37 | `done`・`retry` | T8・T9・T12 | 税の用意と、「もう一度送る」の前に印で探すことは L3b |
| SPEC-RITEM-D7（選び方） | 37 | `choose`・`update_product_in` | T10・T12 | 画面は L3c |
| SPEC-RITEM-D8（控えの後）、SPEC-SQ-D11 | 37 | `forget_base` | T11・T12 | 呼ぶのは L8 |
| 34 の `settle_open`・`ItemLinks` | 34 | `link`・`read`・`links` | T7 | 芯は変えない |
| 設定の更新で書けない key | 38 §38.3 | `system_service` | T13 | — |
| 起点の版と、断る版 | 22 §3、D-201 | `schema_v_base`・`migration` | T14 | — |
| 商品の変更・価格改定・再送 | 30 §4.4・§4.4.1 | `product_service` | 今ある試験・T4 | 応答の型は変えない |
| 在庫の増減 | 31 §12.2 | `apply_stock_change` | 今ある試験・T4 | 数の求め方は変えない |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D1・D5 | T1 登録・まとめて登録・仕入れの確定の商品が送られない。初めの大量の送信の後ろで待たされる。0 円の商品が黙って落ちる | unit | `test_register_items_req402_new_products_and_price_changes_come_first`、`test_register_items_req402_three_thousand_products_go_on_after_restart`（AC4） | 直しと新しい商品を先にする順を外す。全部読む前に送る。0 円を送る。0 円を `differences` に出さない |
| D2 | T2 D2 の表の行のどれかか、`shared` の除外が違う。一致していない値を B にする | unit | `test_register_items_req402_judges_each_field` | 行の順を入れ替える。`shared` の名前を送る。JAN を選ぶ間に SKU を送る。B の空と、B が無いことを同じにする。返った値が違っても、送った値を B にする。商品名の前後の空白を残す |
| D2 | T3 改名を送っただけで、または、書かずに読んだ値がたまたま同じなだけで、選ぶ前の売価の違いが消える（X3） | unit | `test_register_items_req402_rename_keeps_the_price_question` | B をまとめて進める。`NotWritten` か、印で結んだだけで B を進める（作成の返事を失い、アプリの売価を直してから、印で結ぶ） |
| D3 | T4 値札を替える前に送る（X5・X6）。札が無いのに前の額のままになる。数を打ち間違えて直すと、前の額を忘れる | unit | `test_old_tag_price_req402_waits_until_the_tag_is_replaced` | `old_tag_price` を見ない。片方の書く所だけで決める。在庫を写しだけで見る。0 円の札を残す。売り切れの間も前の額を送る。0 になった時に NULL にする。その後の入荷で NULL にしない。売価が変わらない保存でも決め直す |
| D3 | T5 古い画面の「替えた」で、新しい売価まで送る | unit | `test_old_tag_price_req402_refuses_an_outdated_price` | 売価を比べない。別の札がまだのときも取り消す |
| D2・D3 | T15 「替えた」を取り消しても、レジが新しい額のまま残る（TD-1927） | unit | `test_old_tag_price_req402_undo_sends_the_old_price_again` | A に、貼ってある額でなく売価を使う |
| D4 | T6 色違いや、店が作り直した品を取り違える。候補が在るのに新しく作る（X1・X8）。外した品をまた結ぶ | unit | `test_register_items_req402_links_only_a_unique_match`、`test_register_items_req402_mark_links_only_the_same_unit`、`test_register_items_req402_candidate_stays_until_the_shop_answers` | 名前だけか、番号だけで結ぶ。名前だけが同じ品が在るのに作る。JAN が違うか、片側だけ空でも結ぶ。`meter` を見ない。消えた品が在る商品も番号で結ぶ。同じ印が 2 つでも結ぶ。候補の間も作る。返事を待つ作成の候補を、今の値だけで見る（待つ間に、名前か番号を直す。送った番号と、レジの SKU だけが同じ組も見る）。候補の間に、「もう一度送る」（7 分を過ぎた後）か、断られた後の訂正で、作る送信の行を消す。個数と m の違う物を、印で結ぶ。`unlink` で `register_only` にしない。`register_only` を `link` のほかでやめられる |
| D4、34 | T7 先に読んだ会計が、結んだ後も決まらない | unit | `test_register_items_req402_link_settles_open_sales` | `settle_open` を呼ばない。`gone` の行を `links` から外す。途中の失敗で、対応か会計の片方だけが残る |
| D5・D6 | T8 返事を失った後に二重に作る。直後、続く `NotSent` か `Refused` の後、時間を過ぎた後、時計が戻った後、選んでから出すまでの眠りの後（X4）。取り消した直しを送る | unit | `test_register_items_req402_lost_reply_never_creates_twice` | キーを作り直す。2 回目からの `NotSent` で行を消すか、`Refused` で止める。時間を見ない。経過が負なのに待つ。`within` が無いか、広い。印で結ばない。直す送信を、保存した中身のまま送り直す。もう無い `send_key` か、止まった行への結果を受ける。`unknown` の行を、値を直しただけで消す |
| D6 | T9 1 つ断られるか、いくつかの返事が無いままだと、後ろが止まる（返事が無ければ止め、読取りの後に続ける動きを通し、失敗の最中に見る）。同じ品を送り続ける。番号で読めない商品が、何も出ずに止まる。直し終えた商品に「断られた」が残る。店が消した品を、廃番から戻したときも含めて作り直す | unit | `test_register_items_req402_stopped_product_does_not_block_others` | `refused` を止めない。待つ行を先にする。待つ行を、試した回数か、時計の時刻の順で選ぶ（2 回失敗してから回復した直しが、後から書込みだけが失敗し続ける商品の後ろで、届かない）。`done` が、行が待つまま残っても続けてよいと返す（同じ回に同じ作成を何度も出す）。`differences` の、これから送る数と返事を待つ数が、未送信 1・返事待ち 1・断られた 1 を置いて 1 と 1 にならない。断られた値を直した直後に、これから送る数に入らない。直す送信の `Refused` で止めない。送る物が無くなっても `refused` の行を残す。SKU が違って返っても止めない。`gone` を見ない |
| D7 | T10 見せた後に変わった値で決まる。検査に通らない値が入る | unit | `test_register_items_req402_choice_uses_the_shown_values` | 見せた両側のどちらか（`shared` を含む）を比べない。空の売価か税を「変えない」として通す。商品の変更の検査を通さない |
| D5・D8 | T11 開き直した後と、控えを戻した後に、古い値か古い番号を送る（X9）。消えた品を「送れている」とする。読んでいる間に戻すと、送った商品をもう一度作る | integration | `test_register_items_req402_restart_and_restored_copy` | B を空にしない。待っていた送信を続ける。前の「もう一度送る」の答えを使う。全部を読む回に、消えた品を受けない。`read` が `started` を、`next` が `read_to` を比べない |
| D1〜D8 | T12 組み合わせで壊れる | unit（乱数と、固定の操作の列） | `test_register_items_req402_random_operations_keep_the_rules`、`test_register_items_req402_fixed_operations_keep_the_rules` | 値札を見ずに送る。B をまとめて進める。ほかの行の誤りは、固定の列で 1 つずつ落とす |
| 38 | T13 設定の更新から印を進める | unit | `test_upsert_setting_req901_refuses_register_items_read` | key を一覧に足さない |
| 22 | T14 前の版の DB を開く。1 つの商品がレジの 2 つの品に結ばれる | unit | `test_check_constraints_req402_register_items`、今ある `base_version` の試験 | 起点の番号を上げない。一意の索引か CHECK を外す |

先に読んだ会計は、`done` が返事を受けて結んだときにも決まる（T7）。別の商品に結んである番号が返っても、付け替えない（T8）。設定の更新の試験（T13）は `test_upsert_setting_req901_refuses_register_items_read`。

状態の遷移は、initial（一度も読んでいない）、pending（返事待ち）、success、refetch（読み直し）、restart、failure、retry を T1・T8・T9・T11 が受け持つ。Writer は、Would fail if の列を 1 つずつ注入して red を確かめる。
