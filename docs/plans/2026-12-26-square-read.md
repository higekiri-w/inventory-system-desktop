# Square の会計を読み、会計の芯の型に直す（L4b の 1 本目）

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 日計と在庫の元になる会計を、外の API から読んで訳す。誤ると、売上か品の数が抜けるか二重になる。通信も画面も表の変更も無く、L10 まで製品のどこからも呼ばないので、R4 には当たらない。

## Goal

Square の会計・返金・返品を、漏れも二重も無く、[会計の芯](../function-design/34-biz-sales-service.md)（#451）へ渡す。L4b は次の 2 本に分け、この packet は 1 本目だけを扱う。

| 順 | 中身 | 先に要るもの |
|---|---|---|
| 1 本目（この PR） | 読む順と範囲、読み終えた印、芯の型への訳。通信は、呼ぶ側が渡す関数に任せる | 実装の前に、L3a の PR に載る ADR の直しが main に在ること。L1 は要らない。端末の試し（P2・P4）も待たない（owner の決定、TD-1927） |
| 2 本目 | L1 の通信と L3 の対応の表につなぎ、裏で読む時計と、その場で読む command を作る。L10 まで時計は始めない | 1 本目、L1、L3 |

Goal Invariant:

### 最小完了条件

- 合成の Square を相手に、途中で止まる・2 度読む・遅れて検索に出る・後で直される、のどれが起きても、読み始めた時点で検索に出ていた分の額・商品別・在庫・決まらない行が、1 度に読んだ結果と同じになる。
- 読めない記録が 1 件あっても、ほかの会計は入り、その日が「読めない日」として芯に渡る。

### 失敗定義

- 会計か返金が抜けたまま、読み終えた印だけが先へ進む。
- 同じ会計・返金・戻りが 2 度効く。
- 単位・品・日を、Square の記録に無いのに決めて渡す。
- 客の情報、番号、応答の中身が、ログか error の文に出る。

### 非目的

- 通信、鍵、再試行、店舗の確かめ（L1）。商品の対応の表（L3）。時計・command・画面（2 本目と L5・L7・L10）。
- 芯の型・表・決まりの変更。訳の表を全部の場合に当てて、芯を変えずに渡せることを確かめた。
- 集計する日の決まり。芯の `book` だけが持つ。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

設計の正本は [28](../function-design/28-io-square-sales.md)（SPEC-SQR-D1〜D6）。この packet と同じ commit で入れた。

| file | 変更 |
|---|---|
| `src-tauri/src/io/square_sales/mod.rs`・`translate.rs`（新規）、`src-tauri/src/io/mod.rs` | 28 の関数と訳。`pub(crate) mod` で登録し、`#[cfg_attr(not(test), expect(dead_code))]` を付ける。2 本目で使うと compile が知らせる |
| `src-tauri/src/io/square_sales/tests.rs`・`fake.rs`（新規、試験だけ） | 訳と読む順の試験。`fake.rs` は、検索に出るまでの遅れ・ページ・失敗を持つ合成の Square で、下の試験も使う |
| `src-tauri/src/biz/register_sales/tests.rs`・`tests/reading.rs`（新規） | 合成の Square から読んで芯に保存する、通しの試験。io から biz は呼べないので、ここに置く |
| `src-tauri/src/biz/system_service.rs` | `get_all_settings` が `register_last_read` だけを除いて返す。設定の更新を断る key の一覧（`upsert_setting`）は変えない。印には読めなかった記録の番号が入り、画面には使い道が無い |
| `src-tauri/src/seed_demo.rs`、`src-tauri/tests/seed_test.rs` | 開発用の `--reset`（`delete_all`）が、`sale_moves`・`sale_lines`・`sales`・`sale_payments`・`register_documents`・`store_answers` と、設定の `register_last_read` を消す。外部キーがあるので、6 つの表はこの順で、`products` より前に置く |
| `src-tauri/tests/design_compliance_test.rs` | 28 と module の対応を 1 行足す |
| `docs/adr/2026-12-18-square-register.md` | 下の表の所 |
| `docs/function-design/38-biz-system-service.md` の §38.2、`docs/function-design/28-io-square-sales.md`・`docs/FUNCTION_DESIGN.md`・`docs/function-design/90-traceability.md` | 設定の一覧の但し書き、「未実装」を外す、対応表の再生成 |

`--reset` で `sale_lines`・`sale_moves` だけを消すと、商品を消すときの外部キーの失敗は止まる。しかし、原記録が残るので、読み直しても「前と同じ内容」として飛ばされ、行が二度と作られない。印が残れば、読み直しもされない。だから、会計の 6 つの表と印を一緒に消す。今の起点の SQL で SQLite に表を作り、会計を 1 件入れて試すと、今の順は `products` で外部キーの失敗になり、上の順なら全部消えた（2026-12-26、main は `2a5c4070`。script は repo の外）。

**ADR の直し**。先に L3a の PR（branch `keep/1226-square-send-plan-next`）が main に入り、その直しが同じ行に当たる。だから、それが入ってから、実装の初めの commit で直す。それまでに ADR と 28 が違う所は、この表のとおり 28 を正しいとする。

| 所 | 今 | 直した後と理由 |
|---|---|---|
| D4 の手順 3 | 参照先・未完了・不一致を ID で取り直す | 支払い・返金・戻りの行が指す注文のうち、完了した内容で受け取っていないものだけを番号で読む。支払いの付いていない未完了と、処理中の返金は、変われば更新時刻が動くので、次の読取りに入る |
| D4 の手順 4 | 初回の長い期間を区切って繰り返す | 区切らない。営業を始めた日から読むので初回は短い。長く閉じた後も 1 回で読む |
| D4 の手順 5 | 期間をまたぐ未完了・参照待ちを毎回読む | 消す。理由は手順 3 と同じ |
| D4 の手順 5 の後の段落 | 範囲と未確認の期間を種類別に残す。一覧と単件を突き合わせ、検索から消えた行は単件で確かめる | 残すのは、読み終えた印と、読めない記録がある日だけ。遅れて出た会計は、重ねて読む分と古い範囲が拾う。検索から消えた行は、前の内容のまま残る。取消の根拠にしないのは今と同じ |
| D8 の「金額」の終わり | 返金待ち、参照先の不足、矛盾があれば各取込みで単件を取り直す | 「返金待ちは更新時刻で、参照先の不足は番号で読む（28）」に替える |
| 後続作業の L4b の行 | 始める前に L1・L4a、P2・P4・P11 | 1 本目は L4a だけ、2 本目は L1・L3（1 本目を端末の試しの前に始めるのは owner の決定、TD-1927）。P4 は L5 の、P2・P4 は L6 の開始条件に残る。P11 は、試しでは上限が決まらないと分かったので外す |
| 「後続作業と開始条件」の「これは統合順の判断で」の段落 | L3 と L4b は接続後に別々に進められる | 「L4b の 1 本目は接続の前に、2 本目は L1 と L3 の後に進める」に替える |
| 「会計と在庫の決まりを例で確かめる」の右端の説明 | 試していない条件を仮定して、対応する実装を始めない | 「L4b の 1 本目は除く。端末でしか確かめられない決めごとを 1 か所に置き、答えが違えばそこを直す（TD-1927、28 の D5）」を足す |

この表の file のほかは触らない。`biz/register_sales` の製品の code、表、`lib.rs`、`Cargo.toml`、`src/` は変えない。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。期待は実装の後のもの。

- AC1　`cargo slot test --lib square_sales` が全部 `ok`。28 の訳の表の全部の行と、「場合ごとの結果」の 6 つが、期待した型になる。期待の値は、訳の関数を使わずに手で書く。
- AC2　`cargo slot test --lib register_sales` が全部 `ok`。その中の通しの試験で、決まった種の乱数で作った 20 通りの 40 日分を、いろいろな所で止めながら読み、読み終えるたびに、読み始めた時点で検索に出ていた 7 日以内（ちょうど 7 日を含む）の記録が、その中身で全部入っている。固定の場面（Test Plan の `…fixed_cases`）は、手で書いた期待と一致する。最後の額・商品別・部門別・在庫・決まらない行は、何も起きない Square を 1 度で読んだ結果と同じ。
- AC3　`cargo slot test --lib register_sales` の中で、X10・X11・X12・X13・X15・X16・X17・X18・X19・X22・X24・X43・X52・X53・X54 の Square の側を、合成の応答から始めて通し、ADR の「決まりから出る結果」と一致する。X11 は、止まった後と遅れて出た会計が 1 回ずつ入る所まで、X18 は、間の会計が 1 回ずつ入る所までを見る。2 つの例の「読めない期間を示す」は L8 に渡す。
- AC4　`cargo slot test --test seed_test`・`cargo slot test --lib get_settings`・`cargo slot test --test design_compliance_test`・`cargo slot test --test architecture_test` が `ok`。
- AC5　`cargo slot fmt --check` と `cargo slot clippy --all-targets --all-features -- -D warnings` が exit 0。repo の根元で流す `git diff --stat origin/main -- src-tauri/src/biz/register_sales ':!src-tauri/src/biz/register_sales/tests*' src-tauri/src/db src-tauri/Cargo.toml src/lib/bindings.ts` が空。
- AC6　`bash scripts/doc-consistency-check.sh` が ERROR 0。`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

- 引用する設計正本: 28 の全部、[34](../function-design/34-biz-sales-service.md) の SPEC-REG-D1〜D6、[register-tables](../db-design/register-tables.md) 26、[ADR](../adr/2026-12-18-square-register.md) の SPEC-SQ-D1・D4・D5・D8・D9・D14。
- 必要な設計成果物: 28 を新しく足し、34 の「やらないこと」と register-tables 26 の後から足す項目を合わせた。DB の変更は無い。
- plan にしかない durable な判断: 無い。読み方と訳は 28、範囲の順は ADR に置く。
- owner の決定（TD-1927、2026-12-26）: 1 本目を端末の試し（P2・P4）の前に始める。商品を選ばない会計のメモを、会計の名として 7 年残す。会計は 10 分ごとと、売上の画面を開いたときに読む。
- 前提の版: 商品のキー（#453、`2a5c4070`）が入った main。#453 は、会計の芯・6 つの表・印の置き場を変えていない。商品のキーは中の ID で、この PR の訳には出てこない。対応は、Square の商品の番号とキーの間で L3 が持つ。
- 判定: ready。実装は、L3a の ADR の直しが main に入ってから始める。

### 二重に入らない理由

1. 会計・支払い・返金・行を Square の番号で見分け、同じ番号は置き換える（SPEC-REG-D1）。
2. 1 回分の記録と印を、1 つの transaction で保存する。止まれば、どちらも残らない。
3. 日計は読むたびに和を求めるので、「もう足した」を覚える所が無い。
4. 注文の番号が無い支払いは渡さない。芯が、注文の側の「まだ届いていない受取」と 2 度数える形として、34 が L4b に渡していたものだ。

抜けない理由は、7 日の重なりと古い範囲の巡回にある。どの更新にも、`read_new` か `read_older` のどちらかが必ず当たる。例外は、検索に出るのが、Square から読めなくなった後になる記録だけだ。ADR の「受け入れる穴」にある。

### 前提・限界

- 7 日より遅れて一覧に出た返金は、古い範囲が一巡するまで入らない。実測の遅れは 1 時間ほどまでで、遅れても次の巡回で必ず入るので、番号で毎回読み直す処理は足さない。
- 長い期間を区切る処理と、取得できる期間を過ぎた分を「読めない日」にする処理は、この PR に入れない。初回は営業を始めた日から読むので短い。古いバックアップに戻した後の取り直しは L8 が持つ。X11・X18 の「読めない期間を示す」も L8 に渡す。

### 手元の試し

合成の Square と、芯の新旧の決まり（完了、版、更新時刻の順）だけを写した保存先を Python で作った。答えを手で書いた 13 の場面と、乱数の 12 通りの 40 日分（記録 5,681 件、途中で止めた回 1,777）を読む。訳と、品・部門・日の集計は見ていない。

測った command（2026-12-26、53 秒。script と出力は repo の外の `work/2111/try/`）: `python3 -I sim.py 12`

| 決まり | 13 の場面 | 乱数の 40 日 |
|---|---|---|
| 28 のとおり | 全部合う | 抜け 0・古いまま 0・余分 0。読み始めに在ったのに入らない 0 |
| 審査の前の決まり（`69c41ce4`） | 3 つ外れ | 抜け 47 |
| 未完了で受け取った注文を番号で読まない | 2 つ外れ | 支払い済みなのに注文が済んでいない 382（後では直る） |
| 始めた日より前に作った注文を渡さない | 1 つ外れ | 抜け 47 |
| 7 日ちょうどを含めない | 1 つ外れ | 見つからない |
| 7 日の重なりを無くす | 1 つ外れ | 読み始めに在ったのに入らない 4,273 |
| 古い範囲を読まない | 1 つ外れ | 抜け 3・古いまま 1 |
| 古い範囲を、一番古い印から始める | 1 つ外れ | 抜け 1 |
| 返金の一覧を読まない | 3 つ外れ | 抜け 589 |
| 指す先を番号で読まない | 2 つ外れ | 返品の注文が欠けた回 136（後では入る） |
| ほかの店舗の注文も渡す | 1 つ外れ | 見つからない |
| 始めた日より前に完了した注文も渡す | 1 つ外れ | 余分 19 |
| 読めたページだけ渡す | 1 つ外れ | 見つからない |
| 版を見ない | 1 つ外れ | 見つからない |
| 同じ新旧なら前のほうを残す | 1 つ外れ | 古いまま 130 |

乱数だけでは見つからない誤りが 4 つある。だから、答えを手で書いた固定の場面を Rust の試験にも置く。最後の結果だけを比べると、後の巡回が誤りを隠すので、AC2 は読み終えるたびに比べる。

印を PC の時計で進める誤りと、印だけを先に保存する誤りは、この試しでは見ていない。前者は `…requests` で、後者は芯の今ある試験（`test_register_sales_req401_read_is_all_or_nothing`）で見る。

### 楽な方法を探した結果（2026-12-26）

| 見た先 | 分かったこと |
|---|---|
| 今の code | 保存・新旧・印・「読めない日」の受け口は、芯に全部在る。裏の時計は、自動の控え（#452）の形を 2 本目で使える |
| Square の Webhook・Events API | Webhook は、受けるサーバーが要る。[Events API](https://developer.squareup.com/docs/events-api/overview) は 28 日までで、個人の token が要る。どちらを使っても、抜けを直す読み直しは残る |
| Square の公式の Rust の SDK | [SDK の一覧](https://developer.squareup.com/docs/sdks)に Rust は無い。使う呼び出しは 4 つなので、無くても困らない |
| 注文だけを読む形 | 使えない。注文の中の返金は、番号も状態の言葉も一覧と違い、オフラインの印は支払いにしか無い |

### 未確認の前提

| 分け方 | 前提 | 違ったら |
|---|---|---|
| sandbox | 検索にまだ出ない返品の注文を、番号でまとめて読める（12/21 の 1 件では、番号で読めた） | 28 の D2 を外す。返品の商品別が、次の回に入る |
| sandbox | 注文 500 件・支払い 100 件のページが、1 回 0.45 秒ほどで返る。商品を登録する API の実測から置いた数で、一覧では未実測 | 閉店で待つ時間の見込みと、10 分の間隔を見直す |
| 試し用アカウントを読むだけ | 欄の名と、欄が無いときの形（null か、欄ごと無いか）が、28 の表のとおり。`returns[].uid` が在る。0 件の応答は `{}` かもしれない | 訳の関数を直す |
| 公式の文書 | 支払いには、いつも注文の番号が付く。[支払いを作る API の例](https://developer.squareup.com/reference/square/payments-api/create-payment)では、注文を付けずに送っても、応答に注文の番号が在る。試し用アカウントの支払い 14 件にも在った。必ず付くとは書かれていない | 番号の無い支払いは「読めない日」に出る。額を落とすので、本当に来るなら扱いを決め直す |
| 端末か店 | P2（オフラインの印と時刻）、P4（単位・支払方法・返金のつなぎ。商品券の返金に、何が残るか）、紙の印 | 28 の D5 の関数を 1 つ直す |

**owner が 1 回で流せる試しの案**。sandbox の分は、L1・L3 の試しと 1 本の script にまとめる。1 本目を始める条件にはしない。

| 試し | 作る物・消す物 | 見ること | 答えで変わる所 |
|---|---|---|---|
| sandbox | カードの支払い 100 円を 1 件と、10 円の返金を 1 件作る。Square では消せないので残る | 返金の直後に、返品の注文を番号のまとめ読みで読めるか。同じ時に、検索には出ているか。注文・支払い・返金の 1 ページの秒数。支払いの全部に注文の番号が在るか | 28 の D2 と、D6 の待つ時間 |
| 試し用アカウント | 何も作らない | 12/23 と同じ 17 件の注文・支払い・返金を、欄の名と、無い欄の形を残したまま、番号・名・店舗を伏せて file に書く | 28 の D3。合成の Square の応答を、その形にそろえる |

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-SQR-D1・SPEC-SQ-D4（読む範囲と印） | 28、ADR D4 | `square_sales/mod.rs` | `…requests`・`…pages`・`…fixed_cases`・`…random_days` | 非対象（画面が無い） |
| SPEC-SQR-D2・SPEC-SQ-D8 | 28、ADR D8 | `square_sales/mod.rs` | `…missing_orders`・`…fixed_cases` | 同上 |
| SPEC-SQR-D3・SPEC-SQ-D1・D5 | 28、ADR D1・D5 | `square_sales/translate.rs` | `…translates_every_field`・`…cases` | 同上 |
| SPEC-SQR-D4 | 28 | 両方の file | `…one_bad_record` | 同上 |
| SPEC-SQR-D5・SPEC-SQ-D9 | 28、ADR D9 | `translate.rs` の先頭の 5 つの関数 | `…translates_every_field` | 端末の答えは P2・P4 |
| SPEC-SQR-D6 | 28 | 無い | 無い | 2 本目と L10 |
| SPEC-REG-D1・D2・D4〜D6 | 34 | 変えない | `…fixed_cases`・`…random_days`・`…adr_examples` | 芯の試験は #451 が持つ |
| SPEC-SQ-D10・D14 | ADR | 変えない。店舗は引数で受け、製品から呼ばない | clippy の `expect(dead_code)` | L1・L10 |
| REQ-905・設定の一覧 | 38 §38.2 | `system_service.rs` | `test_get_settings_req905_hides_read_mark` | wire の型は変わらない |
| 開発用の `--reset` | `seed_demo.rs` の comment | `seed_demo.rs` | `seed_reset_req401_clears_register_sales` | — |

## Test Plan

合成の応答は Rust の中に書き、実の会計や試しの結果の file を読まない。名の `…` は、`io` の試験なら `test_square_sales_req401_`、通しの試験なら `test_register_sales_req401_reading_` を指す。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-SQR-D3・D5 | 欄の取り違え | 単体 | `test_square_sales_req401_translates_every_field` | 28 の表のどれかの行で、値か「無いとき」が違う。税を足す、割引を 2 度引く、知らない状態を完了とする、処理中の返金を成立とする、版の無い注文に版を付ける。支払いに、チップを含まない額を使う。返金の `EXTERNAL` を、種類が在るのに商品券としない、種類が無いのに支払方法の名にする。商品を選んだ行か、返品の行の `note` を残す。商品を選ばない販売の行のメモを落とす。別々の返品の行が、同じ番号になる |
| SPEC-SQR-D3 | 場合の取り違え | 単体 | `test_square_sales_req401_cases` | 交換・0 円の交換（支払いの行が在る形と無い形）・金額だけの返金・値下げと割引・単位の無い `1.5`・店に無い品のどれかが、表と違う。商品も元の行も無い品の返品を、金額だけの返金として渡す |
| SPEC-SQR-D1 | 読む範囲が狭い | 単体 | `test_square_sales_req401_requests` | 店舗か `begin_time` を付けない、並びが更新順でない、境の時刻を含めない、PC の時計を使う、番号で読んだ注文の時刻で印を進める、`start` より前に完了した注文を渡す、`start` より前に作って後から完了した注文を落とす、0 件の応答 `{}` で止まる、読めない印で止まる |
| SPEC-SQR-D1 | ページの途中で終わる | 単体・失敗の注入 | `test_square_sales_req401_pages` | 続きの印を捨てる、更新時刻が同じ行がページをまたぐと落ちる、2 ページ目が失敗したのに 1 ページ目だけを返す |
| SPEC-SQR-D2 | 商品が出ない、ほかの店舗が混ざる | 単体 | `test_square_sales_req401_missing_orders` | 検索に出ない返品の注文か、7 日より前の元の注文を足さない。未完了で受け取った注文を、支払いが指しているのに読まない。店舗を付けずに読むか、違う店舗の注文を渡す。番号で読んでも無い注文で止まる。100 件を超える番号を 1 回で送る |
| SPEC-SQR-D4 | 1 件で全部が止まる、黙って落とす | negative・結合（DB） | `test_register_sales_req401_reading_one_bad_record` | 壊れた注文・支払い・返金の 1 件ずつで、ほかの会計が入らない、`unreadable` に日が出ない、次の回で日が消える、直った後も日が残る。芯が断る形を渡す。日の幅が、`created_at` の 3 日前から始まらない、更新時刻が読めないときに読み始めの日で終わらない、終わりが始まりより前になる。12/31 にオフラインで売り、1/1 に届いた注文が読めないとき、12/31 が入らない。壊れた記録に入れたメモ・商品名・番号・額・応答の一部が、log か error の文に出る |
| SPEC-SQR-D1・D2・SPEC-REG-D1 | 抜け・二重・古いまま | 結合（DB） | `test_register_sales_req401_reading_fixed_cases` | 次のどれかで、保存するたびの原記録・印・額・在庫が、手で書いた期待と違う: 読む間に会計が済む。検索に未完了の注文だけが出ている。始める前の保留を後から会計する。始める前に済んだ会計を返品する。古い版が新しい時刻で届く。更新時刻が同じまま支払方法が直る。ちょうど 7 日前の注文が遅れて出る。新しい分を保存した後、古い範囲で止まる。古い範囲が一巡して、9 日遅れた返金が入る |
| SPEC-SQR-D1・SPEC-REG-D1 | 抜け・二重 | 性質・失敗の注入（DB） | `test_register_sales_req401_reading_random_days` | AC2。通信の各回と、保存の途中で止める。遅れは 0 秒〜9 日、PC を閉じるのは 15 日まで。読み終えるたびの比べで 1 件でも足りない |
| ADR の X | 例と違う | 結合（DB） | `test_register_sales_req401_reading_adr_examples` | AC3 の例のどれかの結果が違う |
| SPEC-SQR-D1 | 控えを戻した後に抜ける | 結合（DB） | `test_register_sales_req401_reading_after_older_backup` | 前の DB の写しに戻して読むと、間の会計が抜けるか、二重になる |
| REQ-905 | 印の中身が画面へ出る | 結合 | `test_get_settings_req905_hides_read_mark` | 一覧に `register_last_read` が在る。ほかの設定が欠ける |
| `--reset` | 会計の在る DB で落ちる、行が作り直されない | 結合（DB） | `seed_reset_req401_clears_register_sales` | 会計が 1 件ある DB で落ちる。6 つの表か印が残る。ほかの設定を消す |

画面の状態の遷移は無い。再起動・再試行・失敗は、`…random_days` と `…pages` が見る。

**わざと壊して確かめる**。実装の後、1 つずつ製品の code に入れ、落ちることを見てから戻す。結果は PR に書く。

- 範囲: 7 日の重なりを無くす。境を含めない。返金を読まない。`read_older` を呼ばない。古い範囲を、一番古い印から始める。3 つの種類の印を 1 つにする。`start` の境を、注文を作った日に戻す。
- 指す先: 返品の注文を足さない。元の注文を足さない。未完了で受け取った注文を読まない。違う店舗の注文を渡す。
- 訳: 返金を、注文の中の返金から作る。戻った行の `uid` だけを行の番号にする。単位の無い小数を m とする。0 円の支払いを読めないとする。注文の番号が無い支払いを渡す。支払いの額を `amount_money` に戻す。返金の `EXTERNAL` をそのまま支払方法の名にする。商品も元の行も無い品の返品を渡す。
- 読めない記録: 全部を止める。黙って落とす。次の回で忘れる。日の幅を `created_at` の日から始める。
- 宿題: 印を設定の一覧に出す。`--reset` で原記録か印を残す。
