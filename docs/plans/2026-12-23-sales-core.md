# 会計の芯: レジの会計を保存し、日と月の額を読むたびに求める

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

表を足す migration と、後の段が全部頼る保存・計算の決まりを入れる。画面・command・通信は無く、旧い表・在庫・画面は変えない。足すのは空の表だけで、今ある行を書き換えないので R4 には当たらない。

## Goal

会計の取込みは、[Square の ADR](../adr/2026-12-18-square-register.md) の L4a から始める（owner の決定、TD-1733、2026-12-23）。この PR が入れるのは、その先頭の 1 本だ。まだどこからも呼ばない。

Goal Invariant:

### 最小完了条件

合成の会計を渡すと、受け取った額・返した額・商品別と部門別の内訳・動いた品と数・まだ決まらない行が、ADR の例のとおりに出る。同じ会計を何度読み直しても、どの順で届いても、結果は変わらない。どちらが新しいか決められない食い違いだけは、完了・成立した内容（どちらもそうなら先に入ったほう）を保ち、決まらない記録として示す。

### 失敗定義

- 読み直し、届く順、ページの途中の失敗のどれかで、額か品の数が二重になる、または欠ける。
- 品・日・新旧が決まらない会計を、黙ってどれかに決める、または額ごと落とす。
- 店が直した内容や、売れたときの部門が、読み直しで消える。
- 今の売上・在庫・棚卸し・画面の結果が変わる。

### 非目的

- Square との通信と、応答を訳すこと（L4b）。店が答える画面と command（L5）。在庫と棚卸しへつなぐこと（L6）。日次・月次の画面と日報の紙（L7）。復元での引継ぎ（L8）。旧レジの取込みを止める、消すこと（L10〜L12）。
- 返品と返金の日が違うときの出し方と、日が決まらない会計があるときの棚卸しの完了条件（SPEC-SQ-D7、X47）を決めること。
- レジを選ぶ設定、レジ共通の trait、レジや接続先を見分ける欄。

## Scope

設計の正本は、この packet と同じ commit で先に入れた。[Design Phase Rules](../DEV_WORKFLOW.md#design-phase-rules) が、表と業務の決まりの設計を計画の前に求めるからだ。計画の審査も、packet の写しでなく正本そのものを見られる。

| 正本 | 決めていること |
|---|---|
| [レジの会計の表](../db-design/register-tables.md) | 7 つの表の列・制約・索引、作り直せない値 |
| [34 §19.8](../function-design/34-biz-sales-service.md) | 型、SPEC-REG-D1〜D7、関数と処理の順、やらないこと |
| [DB_DESIGN](../DB_DESIGN.md) | 表の一覧、レジから受けた日時を UTC で持つこと |

実装で触る file（`src-tauri/src/` からの path）:

| file | 変更 |
|---|---|
| `io/register_document.rs`（新規）、`io/mod.rs` | adapter が渡す型 |
| `db/register_sales_repo.rs`（新規）、`db/mod.rs` | 7 つの表の読み書き。`pub(crate) mod` で登録する |
| `db/schema_vN.rs`（新規）、`db/mod.rs`、`db/migration.rs` | 7 つの空の表と索引を作る SQL の migration |
| `biz/register_sales/`（新規。`mod.rs`・`outcome.rs`・`book.rs`・`stock.rs` と試験）、`biz/mod.rs` | 34 §19.8 の関数 |
| `docs/function-design/22-mnt-migration.md` | 新しい版の節（末尾の節の次の番号） |
| 上の正本、`docs/FUNCTION_DESIGN.md`、`docs/function-design/90-traceability.md` | 「設計済み・未実装」を外す、対応表の再生成 |

- **表の更新の番号**: `N` は、実装する時点の main の次の番号にする。#394 が `schema_v24.rs` を使っているので、先に入った側が小さい番号を取り、後の側が file 名・`mod` の行・登録・22 の節を取り直す（22 §21 の決まり）。中身はどちらの順でも同じ。仮の番号で開いた試験用の DB は使い回さない。
- **使われない code**: 製品のどこからも呼ばないので、そのままでは `dead_code` の警告が `-D warnings` で止まる。今の repo の書き方に合わせ、`biz/mod.rs` の `register_sales` の行にだけ `#[cfg_attr(not(test), expect(dead_code))]` を付ける。`allow` にしないのは、L4b・L5・L6 で全部が使われた時に、消し忘れを compile が知らせるからだ。`db` と `io` の側には付けない（`register_sales` から使われるので警告が出ない）。試験だけが使う関数を製品の code に置かない。
- **使い回すもの**: 数量の変換は `biz::product_service::parse_hundredths`、単位の種類は `biz::unit_amount::stock_unit_kind`、上限は `constants::MAX_LINE_QUANTITY`、商品は `db::product_repo::find_by_product_code`。依存は足さない。
- 旧い表、`inventory_movements`、`products` の値、`sales_service.rs`・`sales_repo.rs`・`stock_ledger.rs`、`lib.rs` の command の登録、`src/` には触れない。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。期待は実装の後のもので、まだ実測していない。

- AC1　`cargo slot test --lib register_sales` で、Test Plan の試験が全部 `ok`。合成の会計 13 件は、額・商品別・支払別・割引・動いた品と数・決まらない行・売れた日の幅（オフラインの 4 件は、どれも記録した日の 3 日前から）が期待と一致する。オフラインの 4 件の日計は、実際の日に入れる仮の決まり（SPEC-REG-D6）で、1 件が端末の日、3 件が「日が決まらない額」になる。
- AC2　`cargo slot test --lib register_sales` の中で、X10・X14・X15・X16・X17・X19〜X22・X31・X40・X42〜X45・X49〜X55・X58 を、それぞれ名前に番号を持つ試験で通す。結果は ADR の「決まりから出る結果」と一致する。X31 は、幅が 12/29〜1/1 になり、日の答えでその日だけになるところまで見る。
- AC3　`cargo slot test --lib register_sales` の中で、13 件と AC2 の会計の記録を、決まった種の乱数で並べ替えた 20 通りの順で 1 件ずつ届け、同じものを 2 回届けても、3 つの読取りの結果が同じ。外すのは、新旧が同じで値が食い違う組だけで、そこでも、決まらないと示すことは同じ。店の答えは、その行が届いた後のいろいろな所で当てる。1 件届くか答えるたびに、4 つの写しが、全部を求め直した結果と同じ。`first_read_no` は、着く順の比べからだけ外す。
- AC4　`cargo slot test --lib migration` が `ok`。新しい DB と、商品・売上・在庫変動を持つ直前の版の DB の両方で migration が通り、今ある表の行が変わらない。表の制約が、主キーの NULL、整数でない額・数量・増減、支払方法が NULL で名前だけある行、正本に無い値を断る。始まりでない行を指す読取りは、`receive` と `finish_read` が断る。
- AC5　旧い動きが変わらない。`cargo slot test` が全部 `ok` で、既存の試験の file に差分が無い（`git diff --stat` で確かめる。migration の版を数える試験を除く）。`rg -n "register_sales::|register_sales_repo::" src-tauri/src --glob '!**/biz/register_sales/**'` の当たりが 0。
- AC6　`cargo slot fmt --check` と `cargo slot clippy --all-targets --all-features -- -D warnings` が exit 0。`src/lib/bindings.ts` に差分が無い。
- AC7　`rg -in "square|smaregi" src-tauri/src/biz/register_sales src-tauri/src/db/register_sales_repo.rs src-tauri/src/io/register_document.rs` の当たりが 0。
- AC8　`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan` が ERROR 0。`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

- **足りるか**: 表・型・決まり・関数は、上の 3 つの正本にある。実装する人が選ぶのは、SQL の書き方と file の中の分け方だけだ。
- **根拠**: repo の外の Python の試作で、7 つの表を正本の列と制約で作り、SPEC-REG-D1〜D7 を組み合わせて流した（2026-12-23）。合成の会計 13 件、AC2 の例、審査の反例が期待と一致した。でたらめな会計 1,500 組の 72,142 段で、変わった会計だけの求め直しと全部の求め直しが同じだった。新旧の決め方は、81 通りの内容の入替えと重複 5,502,897 組で、成立した内容を読んだ後に店に見える所が届く順に依らなかった。Rust ではまだ何も動かしていない。
- **試作と違う所**: 試作の SQLite は 3.46.1 で、製品は 3.45.0。SQL は 1 会計ずつ引く書き方なので、速さは見ていない。
- **残る穴**: 成立した内容をまだ読んでいない間は相手を置かないので、新旧が同じで値が食い違うと、先に届いたほうが残り、決まらないとは示さない。たとえば未完了と取消が同じ版・同じ時刻なら、途中まで受け取ったお金が日計に入るかどうかが届く順で変わる。もっと新しい内容か、成立した内容が届けば直る。
- **仮の決まり**: 集計する日（SPEC-REG-D6）は、店主の答え（Q-405 ほか）の前に作る。求めた日を保存しないので、答えが違っても `book` とその試験だけを直せば済む。まだ誰も呼ばないので、店の数字には出ない。
- **前提が崩れるとき**: 据え置きの端末の試し（P2・P4）で、品や元の行を見分けられないと分かれば、ADR の見直しになり、この芯の一部も作り直しになる。先に始める費用として受ける（TD-1733）。
- **並行する変更**: #394 は migration の番号だけが重なる。#421〜#423 の計画とは、触る file が重ならない見込みだ。`db/mod.rs`・`biz/mod.rs` の行の追加は、両方を残す。

## Contract Ledger

| 契約 | 正本 | 実装 | 確かめ方 |
|---|---|---|---|
| SPEC-SQ-D1・REQ-401 | ADR D1、register-tables | `io/register_document.rs`。共通の名前に特定のレジの語を使わない | AC7 |
| SPEC-SQ-D4・SPEC-REG-D1・REQ-401 | 34 §19.8、register-tables 26・27 | `receive`・`begin_read`・`finish_read`。ページごとに全部か無し、新旧、決まらない相手、足りない欄、成立の日 | AC1〜AC3 |
| SPEC-SQ-D5・D8・SPEC-REG-D2・D3・REQ-202 | 34 §19.8、register-tables 29・30 | `outcome.rs`・`settle`。行の結論、返品のたどり方、部門の持ち越し | AC1〜AC3 |
| SPEC-SQ-D4・D9・SPEC-REG-D4〜D6・REQ-501・502 | 34 §19.8、register-tables 28・31 | `book.rs`。受取の額、日の幅、集計する日、期間の和、決まらない記録の件数。返金は `receive` が自分の番号で直に更新する | AC1〜AC3 |
| SPEC-SQ-D5・SPEC-REG-D7・REQ-203 | 34 §19.8、register-tables 32 | `answer_line`・`answer_day`・`withdraw_answer` | AC2・AC3 |
| 在庫の側へ渡す形（SPEC-SQ-D6・D7 の入力） | 34 §19.8 の型 | `stock.rs`。`sale_effects`・`open_sales`・`read_coverage` | AC1・AC2 |
| INV-1・INV-1a、SPEC-UNIT-D2〜D4・D11 | 10 | 符号は `outcome.rs` だけ、端数を丸めない、個数と長さを足さない、上限とあふれ | AC1・AC2 |
| MNT-03・REQ-903 | 22 §3.2・§21・§25 | 空の表を足す migration | AC4 |
| SPEC-SQ-D14、D-025・D-118 | ADR D14、31、35 | 旧い入口・在庫・画面に触れない | AC5・AC6 |
| D-052、D-061・D-064 | UI_TECH_STACK、DB_DESIGN | 対象外。command も画面も無く、wire に出る値が無い。L5 で決める | AC6 |

## Test Plan

試験のデータは、アプリの型で手で組む。合成の会計も Rust の中に書き、repo の外の file を読まない。先に失敗する試験を書く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-REG-D1〜D5 | 会計の種類の取り違え | 結合（DB） | `test_register_sales_req401_synthetic_cases` | 13 件のどれかで、額・内訳・動いた数・決まらない行・日の幅が違う |
| SPEC-SQ-D4・D5・D8 | ADR の例と違う | 結合（DB） | `test_register_sales_req401_x10` ほか、例ごとに 1 つ | AC2 の例のどれかの結果が違う。X53 は、支払いの行が無い場合と 0 円の行がある場合の両方を見る |
| SPEC-REG-D1 | 届く順と読み直しで変わる | 性質 | `test_register_sales_req401_order_and_reread` | 直に関わる返品を求め直さない（返品の後に元の会計・訂正・ほかの返品が届いても結果が古いまま）、支払いが指す会計が変わったときに前の会計を直さない。返品の指す行が a から b に変わるか、元の行が消えたときに、ほかの返品が古いまま残る。答えた後に届いた返品や支払いで答えが消える |
| SPEC-REG-D1 | ページが半分だけ残る | 失敗の注入 | `test_register_sales_req401_page_is_all_or_nothing` | 検査を通った 3 件目の書込みを、試験用の trigger で失敗させる。1・2 件目が残る、前のページが消える、読み終えた印が進む |
| SPEC-REG-D1 | 新旧の取り違え | 結合（DB） | `test_register_sales_req401_x17` | 食い違いを後から来たほうで上書きする、黙って捨てる、古い内容で戻す。版より更新日時を先に比べる。次のどれかの全部の順で、結果か、決まらない記録の件数が変わる: 未完了が完了より先に入る、版の有無が混じる 3 件（6 順）、完了の後の取消、未完了の食い違いがある間に来る中間の完了。もっと新しい完了が届いても相手が残る |
| SPEC-REG-D1 | 返金の日がずれる | 結合（DB） | `test_register_sales_req401_refund_day_is_first_settled` | 読み直すたびに返金の日を新しい更新日時に動かす。古い内容で `settled_at` だけが早まる順で、返金の日と、取消の会計の受取の日が直らない |
| 在庫の側へ渡す形 | 数える前に読めた売上を取り違える | 結合（DB） | `test_register_sales_req205_first_read_no` | 読み直しや訂正で番号が進む、同じ読取りの次のページと同じ番号になる、読み終えていない読取りを終わったものとして渡す、始めたときの確かめの番号や読めない期間を落とす |
| SPEC-REG-D3 | 過去の部門別が変わる | 結合（DB） | `test_register_sales_req501_department_is_kept` | 商品を別の部門へ移した後の読み直しで部門が変わる、品を替えたのに前の部門が残る、返品が今の部門から引かれる。青と答えて取り消した赤、「在庫は動かない」と答えて取り消した赤が、今の部門になる |
| SPEC-REG-D5・D7 | 日の答えが片方だけに効く | 結合（DB） | `test_register_sales_req203_moved_day` | 日の答えをお金か行の片方にしか当てない、日の答えを付けた会計への、後日の返金まで動かす、記録した日より後の日を受ける |
| SPEC-REG-D5・D6 | 疑いのある日を確かな日にする | 単体 | `test_register_sales_req501_uncertain_days` | 紙から打った日・オフラインの日・端末の時刻が無い日を 1 日に決める、日が決まらない額が 2 回出る・消える。X31 の幅が 1/1 だけになる。つながったままの会計の幅が 1 日でなくなる。支払いの相手が付く・替わる・消えるときに幅が変わらない、着く順で幅が変わる。日が決まらない 0 円の交換が、件数にも出ない |
| SPEC-REG-D6 | 月と日の和が合わない | 性質 | `test_register_sales_req502_days_add_up` | 1 か月の結果が、その月の各日の和と違う。月の後に記録されたオフラインの会計を落とす。会計が届いていない返金を落とす。手で書いた期待の額と違う。記録 1/5・端末 12/31 の会計が 12 月に出ない。端末の時刻が無い会計が、2 つの月の「日が決まらない額」に出る。12/31 と 1/1 に分けた返金が、期間の中の分だけで割り当てられる |
| SPEC-REG-D2・SPEC-UNIT-D2〜D4 | 端数と単位 | 単体 | `test_register_sales_req401_whole_quantity` | `1.0` と `1` が違う、`0.29` m が 28 cm になる、1.555 m や 1.5 個を丸める、個数の 1 を 1 m と読む |
| SPEC-UNIT-D3 | 個数と長さを足す | 結合（DB） | `test_register_sales_req501_count_and_length` | 3 個と 1.5 m の部門が 153 になる、数量の分からない行を 0 か 1 個にする。店が直した数を使わない。金額だけの返金の 1 を数える |
| SPEC-UNIT-D11 | 上限とあふれ | 境界 | `test_register_sales_req401_limits` | 9,999,999 を断る、10,000,000 を通す、在庫の和の大きさで決まらない行を選ぶ（届く順で変わる）、`i64` を超える和を黙って返す。和があふれたときに `ValidationFailed` でなく panic になる |
| SPEC-REG-D2・D7 | 返しすぎ | 結合（DB） | `test_register_sales_req202_open_sales` | 売った数を超えて戻す、絞れない行を空の候補で渡す。店が答えた返品を合計に入れない。答えた返品より、答えていない返品を先に数える。売った数を直しても、保存した答えが効かない。戻った行・自分・無い行を元の行にする |
| 在庫の側へ渡す形 | 戻りと渡しを別々に渡す | 結合（DB） | `test_register_sales_req202_effects_are_netted` | 1.5 m 戻して 1 m 売り直した会計が、＋50 cm の 1 つにならない |
| SPEC-REG-D1・D7 | 壊れた入力 | negative | `test_register_sales_req401_rejects_bad_input` | 番号が空、日時が読めない、負の額、重なる行の番号、終わった読取りへのページ、登録の無い品への答えを通す。error の文に番号や品名が出る |
| SPEC-REG-D4 | 動いていないお金が入る、動いたお金が欠ける | 結合（DB） | `test_register_sales_req401_money_that_moved` | 失敗・処理中の支払いを受取に数える。取消の会計の返金だけを引く（返金が会計、別の返品、何も指さない、の 3 通り）。会計を指さない返金が、ほかの会計がある DB で欠ける |
| SPEC-REG-D1・D6 | 決まらない記録が、どこにも見えない | 結合（DB） | `test_register_sales_req501_undecided_records` | 会計・支払い・返金のどれかの相手を数えない。反映した内容が入る日と違う日に数える、2 回数える。日が決まらない会計、会計を指さない返金、会計を待つ支払い、0 円の返金の分が落ちる |
| SPEC-REG-D6 | 戻り行の数量と割引 | 単体 | `test_register_sales_req501_returned_lines` | 0 円の戻り行の数量と割引が残る。2 日に分けた返金で、数量か割引を 2 回引く |
| SPEC-REG-D7 | 答えと在庫が食い違う | 失敗の注入 | `test_register_sales_req203_answer_is_all_or_nothing` | 行の答え・日の答え・取消のそれぞれで、写しの書込みを trigger で失敗させる。答えだけが残る、取消だけが効く |
| MNT-03 | 今のデータを壊す | migration | `test_migration_adds_register_sales_tables_req903` | 直前の版の DB で失敗する、今ある行が変わる、CHECK が正本に無い値を通す、二度当たる。主キーの NULL、0.5、支払方法が NULL で名前だけある行を通す |

会計を指さない返金の試験には、`sales` に行がある DB を使う。空の DB だと、`sale_id NOT IN (…)` と書いて NULL を落とす誤りが見えない（試作で見逃した）。

**わざと壊して確かめる**。実装の後、次の 44 個を 1 つずつ製品の code に入れ、上の試験が落ちることを見てから戻す。結果は PR に書く。試作では、決まりを 63 通りに 1 つずつ壊し、63 個とも落ちた。

- はじめの試作で使った 21 個のうちの 19 個。部門を持ち越さない。日の答えをお金に当てない。行に当てない。後日の返金まで動かす。初めて読んだ番号を進める。読み終えない読取りも終わったことにする。ページを半分残す。食い違いを上書きする。黙って捨てる。成立した内容を、未完了か取消で置き換える。古い内容で戻す。返金の日を動かす。紙の日を確かとする。オフラインの日を確かとする。端末の時刻が無い日も確かとする。記録より後の日を受ける。和の上限で行を選ぶ。売った数を超えて戻す。渡す前に差し引かない。
- 残りの 2 個のうち、未送信の確かめより前に始めた読取りも数える誤りは、比べるのが棚卸しの側なので L6 で使う。ここでは番号をそのまま渡すことだけを見る。消えた訂正を自動で戻す誤りは、作る所が入る L8 で使う。
- 新旧と、決まらない記録の 9 個。版より更新日時を先に比べる。版の無い内容を一番新しいとする。もっと新しい成立でも相手を消さない。反映が替わると相手を捨てる。相手を後から来た内容で上書きする。成立の日時だけの変化を保存しない。支払いの相手が付く・替わる・消えるときに求め直さない。決まらない記録を、記録した日に数える。会計の無い返金の、決まらない分を数えない。
- 行・お金・日の 12 個。直前の品の部門だけを持ち越す。店が答えた返品を合計に入れない。戻った行を元の行に使う。前の内容が指した元の行を忘れる。失敗した支払いを、まだ届いていない受取に数える。取消の会計の受取を落とす。会計を指さない返金を落とす。0 円の戻り行を落とす。日が決まらない会計を数えない。期間の中の返金だけを割り当てる。支払いの食い違いを幅に入れない。答えだけを先に確定する。
- 製品の形で新しく要るものの 4 個。`settle` がほかの返品を求め直さない。月の後に記録されたオフラインの会計を引かない。個数と長さを足す。あふれを検査しない足し算にする。
