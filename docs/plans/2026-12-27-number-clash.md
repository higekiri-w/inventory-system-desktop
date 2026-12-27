# Plan Packet: 新しく付ける店内コードが、レジに在る番号と重ならないようにする

D-194 の L2。店に届く物: JAN の無い商品を登録したとき、レジに先に在る商品と同じ番号のラベルができない。画面・押す物・問いは増えない。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

ラベルに刷って後から替えない番号の決まり（[30](../function-design/30-biz-product-service.md) §4.3、BIZ-01-D6）を変えるため。表・列・索引・command・`bindings.ts`・画面・通信は変えない。R2 は、表示だけの修正、開発の道具と docs、検査の code に限るので当たらない（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers)）。行を消す処理も、復元の code の変更も無いので、R4 にも当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 前に読んだレジの商品が SKU か JAN に持つ番号は、新しい店内コードとして出ない。
- 登録は、レジの状態のせいで止まらない。

### 失敗定義

- レジの商品を読んだ後に付けた店内コードが、そのどれかの SKU か JAN と同じになる。
- つないでいない、初めて読み終えていない、ネットが切れているという理由で、登録が止まるか、待つか、問いが出る。
- 復元で消えた商品を入れ直すとき、レジに在るその商品自身の番号を見て、貼ってあるラベルと違う番号を付ける。

### 非目的

- レジの画面で後から足された番号との重なりを、無くすこと（[37](../function-design/37-biz-register-items.md) の「受け入れる穴」）。
- 復元の後、L10 から、照合が済むまで番号付けを待つこと。ADR の D11 が決めていて、L8 が作る。ラベルを刷ること（L9）。候補の画面（L3c）。
- JAN として打った番号を、レジの商品と照らすこと。同じ JAN の商品がレジに在るのは、ふつうのことだ。
- 付けた番号を、後から別の番号に替える機能。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `859583b1`。

| file（`src-tauri/src/` から） | 変更 |
|---|---|
| `db/register_items_repo.rs` | `is_number_seen(conn, number)` を 1 つ足す。`register_items` の `seen` の `$.sku` か `$.jan` が、番号と同じ行が在るか。`json_extract` は、同じ file の `is_item_sold` で使っている。行は絞らない（`product_code`・`register_only`・`gone` を見ない）。頭の comment の「JSON の中身も読まない」を直す。全部の行を見るので、`ponytail:` comment に限界と、索引を足す条件を書く |
| `biz/instore_code.rs` | `issue` の繰り返しの条件に、上の関数を 1 つ足す。`issue` の comment も直す |
| `biz/instore_code/tests.rs`・`biz/product_service/tests.rs`・`mnt/restore_product_tests.rs` | Test Plan の T1〜T3 |
| `docs/function-design/30-biz-product-service.md`・`docs/db-design/register-tables.md` | 「未実装」の印を外す |
| `docs/Plans.md` の関門 21 | 「L2 で、店内コードを Square の番号とも照らす。」を消す |
| `docs/function-design/90-traceability.md` | 試験の名から作り直す（生成） |

番号を付ける所は `instore_code::issue` の 1 つで、製品の code で呼ぶのは `product_service::settle_number` だけ（`rg -n 'instore_code::issue' src-tauri/src` の当たりは `product_service.rs` の 1 行）。登録・まとめて登録・商品 CSV・仕入れの新しい商品・JAN を外したときが、どれもここを通る。入口ごとの検査は足さない。

変えない物: `product_repo::is_number_used`、`check_jan_is_free`、`register_items`（biz）の全部、`mnt/restore.rs`、`schema_v_base.rs`、`src/`。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1　`cargo slot test --lib instore_code`、`cargo slot test --lib product_service`、`cargo slot test --lib restore_missing` が全部 `ok`。T1〜T3 を含む。
- AC2　Test Plan の「Would fail if」の誤りを 1 つずつ製品の code に入れると、AC1 の `cargo slot test` で名指しの試験が検査の文で `FAILED` になり、戻すと `ok` になる。
- AC3　`cargo slot test` が全部 `ok`。今ある試験の期待は変えない。
- AC4　`git diff --name-only <起点> HEAD -- src src-tauri` が、Scope の Rust の 5 file だけ。起点は `859583b103cf497ba46a3c0aab40b727d105efe9`。main を取り込んだら、その main の SHA に替える。
- AC5　`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`cargo slot run --bin generate_traceability -- --check`、`bash scripts/doc-consistency-check.sh` が exit 0。

## Design Readiness

- **引用する設計正本**: 30 §4.3・§4.2 手順 3、37 の SPEC-RITEM-D4、[レジの商品の表](../db-design/register-tables.md) の 32、[Square の ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D2・D11 と L2。
- **設計成果物**: updated in this PR。30 §4.3（飛ばす決まり、止めない決まり、前の番号を戻す判定には使わない訳）、37 の受け入れる穴・L3b に渡すこと、32、ADR の L2 の行・「復元の後の番号に残る限界」・コードの行き先、[初期投入の手順書](../initial-load-runbook.md)の流れ 3 の手順 3・10、[配布の手順書](../msi-distribution-runbook.md)の「Square につなぐ」の初め。packet にだけ在る判断は無い。新しい決定の番号は使わない（D-214 の中の決まりを足すだけ）。

**番号の入り方**（main と PR #467 の `a84094a0` の code を読んだ）

- 表 `register_items` と `seen` は main に在る。#467 は表を変えず、Square の商品を読む部品を足す。
- `seen` は `ItemValues` の JSON。`sku` は Square の色の `sku`、`jan` は `upc` を、字のまま入れる（`io/square_items/translate.rs` の `color_item`）。空なら無し。
- 読んだ品は、結んでいなくても、「レジだけに置く」でも、行が在る。レジで消えても行と `seen` は残る（`biz/register_items/mod.rs` の `saw`）。一度も見ないうちに消えた品には行が無いが、Square も番号を返さない（ADR の Square の挙動）。
- 今の main では、読む関数をまだ誰も呼ばない。L3b の 2 本目が入って店がつなぐまで、表は空で、付く番号は今と同じ。

**ADR の形から替えた所**: ADR は、`is_number_used` に Square の番号を足すと書いていた。この関数は、復元で消えた商品に前の番号を戻せるかの判定も使う（`product_service.rs` の `insert_valid_product`。消えた商品の計画の BIZ-01-D16 も同じ）。そこへ足すと、レジに残っているその商品自身を見て、「使われている」と答え、貼ってあるラベルの番号を捨てる。だから `issue` だけに足す。戻せずに新しい番号を付けるときは、入れ直しでも `issue` を通る。

**レジの状態ごとの動き**

| 状態 | 番号を付けるとき |
|---|---|
| つないでいない、初めて読み終えるまで | 商品の番号だけを見る（今と同じ） |
| 一度読んだ後。つながっていても、切れていても | 前に読んだレジの番号も飛ばす |
| バックアップを戻した後 | 戻した分で飛ばし、通し番号は今までどおり 1,000 進める。L10 からは、照合が済むまで待つ（ADR の D11、L8） |

**初期投入の順を替える**: 手順書は、CSV を入れてラベルを刷り、それからつなぐ順だった。それで番号が重なると、聞かずに別の品と結ぶことがあり（37 の D4 の 2）、レジの番号を直しても、現物の古いバーコードは残る。だから、つないでレジの商品を読み終えてから、CSV を入れる順にする。

- つないだだけでは、レジへ何も送らない（TD-1972。L3b の 2 本目が作る）。手順書は、そこまで入った版で初めて使う。
- アプリを店に入れるのは、レジを Square に替えた後（TD-1560）。先につないでも、旧レジの営業には当たらない。
- 取り込みを取り消せるのは、入れた商品がレジの商品と結ばれる前だけ。結ぶのは `read` だけなので、読み終えたら、最初のバックアップを写すまで PC のネットを切る。

**採らなかった形**

| 形 | 採らない訳 |
|---|---|
| 登録のたびに Square へ聞く | ネットが切れると登録が止まるか、遅くなる |
| 番号の列と索引を `register_items` に足す | DB の起点の版が上がり、今の DB とバックアップが開けなくなる。ふつうの時の速さは、下のとおり足りる |
| 頭が 24 の番号の次から始める | ほかの店や卸が付けた頭 24 の番号（TD-884）1 つで、通し番号が遠くへ飛ぶ。ADR の D11 も、頭 24 だけで店の番号とみなさないと決めている |

**ふつうの時の速さ**: レジの商品 4,000 行（合成）を全部見て、1 回 3.1 ms（SQLite 3.46.1、メモリの中、WSL、2026-12-27）。1 点の登録では気づかない。初期投入で店内コードが要る約 325 点（番号の空欄の行、TD-281）でも、計算で 1 秒ほど。飛ばす番号が続けて在れば、その数だけ繰り返す。店の PC と、本物の DB では未実測。測った command:

```bash
python3 -c 'import sqlite3,json,timeit as t
c=sqlite3.connect(":memory:");c.execute("create table r(seen text)")
c.executemany("insert into r values(?)",[(json.dumps(dict(name=f"合成の毛糸 並太 {i}",price_yen=550,tax_rate="10",jan=f"49{i:011}",sku=f"49{i:011}",meter=False,shared=False)),) for i in range(4000)])
q="select exists(select 1 from r where ? in (json_extract(seen,\"$.sku\"),json_extract(seen,\"$.jan\")))"
print(sqlite3.sqlite_version,round(t.timeit(lambda:c.execute(q,("2401000000010",)).fetchone(),number=50)*20,1),"ms")'
```

- **前提と残る物**: レジの画面で後から足された番号は、次に読むまで見えない（37 の「受け入れる穴」）。SKU の字の前後に空白などが在れば、同じと見ない。同じ番号が 2 つ在るとき、据え置きの端末のスキャナーで選べるかは未確認（ADR の P1）。
- **絶対保証**: 「重ならない」と言うのは、前に読んだレジの番号とだけ。
- **owner に聞く物**: 無い。下のとおり決まっている。

| 決まっている事 | 出所 | 所感か決定か |
|---|---|---|
| 店内コードは JAN の無い品だけに残す（O1） | TD-1563「おすすめでいいよ」 | 決定 |
| 使わなくなった番号を、別の商品に回さない | TD-108 | 決定 |
| 頭 2 の 13 桁には、店の外で付いた番号が在る | TD-884 | 店の事実 |
| 珍しい場合を、問いや文に書き足さない | TD-1775 | 決定（方針） |
| 復元の後に番号が重なりうる場合を受け入れる | TD-1647・TD-1848・TD-1928 | 決定 |

- **判定**: ready。

### 始められる時と、並行の計画と当たる file

計画の審査が終わって固定すれば、すぐ始められる。待つ PR は無い。#467 も待たない。L8 と L9 は、この PR を待つ。初期投入の前に入れる。

| 当たる相手 | file | 解き方 |
|---|---|---|
| #467（`feat/square-item-sync`） | 37 と ADR。Rust は重ならない | 後に入る側が main を取り込む |
| 消えた商品の入れ直し（`docs/lost-products-plan`） | `restore_product_tests.rs`、`product_service/tests.rs`、30、ADR | あちらは `reregister` を消し、試験の `put_back` を書き替える。後に入る側が、T3 の入れ直しの呼び方を合わせる。`is_number_used` を変えないので、製品の code は当たらない |
| 時計の 2 本目（`docs/square-clock-2-plan`） | 37、ADR、手順書 2 つ、39 | 文だけ。手順書は、この PR の順を残す。39 の「手順 10 まで、鍵を貼らない」は「押さない」に替える |
| CSV の取り消し（`docs/csv-undo-plan`） | 37、30、32、初期投入の手順書 | 文だけ。取り消せるのは「つなぐ前」でなく「レジの商品と結ぶ前」 |
| 名前の列（`docs/name-columns-plan`） | 37、30、ADR | 文だけ |
| 登録（`feat/regist`） | 30。0 だけの JAN を断る直しを入れるなら、`instore_code.rs` の別の関数 | 文と、離れた行 |

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| BIZ-01-D6（飛ばす決まり） | 30 §4.3 | `issue`、`is_number_seen` | T1 | 非対象（画面に出ない） |
| BIZ-01-D6（登録を止めない） | 30 §4.3 | `issue` | T2 | 非対象 |
| BIZ-01-D6（1 つの入口、番号を戻さない、使い切り） | 30 §4.3 | 変えない | 今ある `test_instore_code_req101_*`、`test_product_key_req102_jan_removed_gets_a_number_and_jan_added_keeps_it`、`test_batch_req101_*`、`test_draft_req101_req201_number_exhaustion_only_blocks_new_numbers` | 非対象 |
| 入れ直しの番号 | 30 §4.2 手順 3、71 §71.7 | 変えない（`is_number_used`） | T3、今ある `test_restore_missing_req901_*` | 非対象 |
| 初期投入の順 | 手順書の流れ 3 の手順 3・10、37 の「L3b に渡すこと」 | この PR で直した（文書だけ） | 非対象 | 店の PC での投入（[関門](../Plans.md#導入の前の関門)） |
| `register_items` の `seen` | register-tables の 32 | `is_number_seen` | T1（製品の `read` で書いた行を読む） | 非対象 |
| SPEC-SQ-D11（発番の再開） | ADR | 変えない | 非対象 | L8 |

## Test Plan

T1〜T3 は、レジの商品を製品の `register_items::read` で保存する。JSON を手で書くと、項目の名前が変わったときに気づけない。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| BIZ-01-D6 | レジに在る番号を付ける | unit（T1） | `test_instore_code_req101_skips_numbers_the_register_has` | 通し番号 1 を SKU に持ち、店の商品に結んだ品、2 を JAN だけに持つ品、3 の「レジだけに置く」の品、4 の、読んだ後に消えた品が在ると、次は 5。検査を外すか、結んだ品を除くと 1、JAN を見ないと 2、「レジだけに置く」を除くと 3、消えた品を除くと 4 が出て落ちる。次の番号が 6 で、前へ戻らないことも見る |
| BIZ-01-D6 | 頭 24 だけで店の番号とみなし、余計に飛ばす | unit（T1 の後半） | 同上 | 部門だけが違い、通し番号の所が 6 の番号をレジに置く。先に、付ける側の部門の 6 の番号で `is_number_seen` が偽なのを直に見て、次に `issue` で 6 が付くのを見る。通し番号や頭だけで比べると、初めの検査で落ちる（`issue` だけだと、番号を使い切るまで回る） |
| BIZ-01-D6 | レジのせいで登録が止まる | unit（T2） | `test_create_product_req101_register_numbers_never_stop_registration` | 一度も読んでいない間に登録すると、通し番号 1 が付いて成功する。2 を持つ品を読んだ後の登録も、error にならず 3 が付く。重なりか「まだ読んでいない」で error を返すと落ちる |
| 30 §4.2 手順 3 | 入れ直した商品のラベルが読めなくなる | integration（T3、本物の `restore_backup`） | `test_restore_missing_req901_own_item_on_the_register_keeps_the_number` | 復元で消えた商品の印と番号を持つ品をレジから読んだ後に入れ直すと、前と同じ番号が付き、次の番号が進まない。検査を `is_number_used` に足すと、新しい番号が付いて落ちる |

状態の遷移は、読む前（T2）・読んだ後（T1・T2）・消えた後（T1）・復元の後（T3）で見る。送り直しは、今ある `test_replay_req101_same_key_and_content_returns_saved_result_without_second_write` が見る。画面の状態は無い。
