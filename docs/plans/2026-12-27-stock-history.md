# 画面をつなぐ: 在庫の履歴を店のデータから見て、間違えた廃棄と数を取り消せるようにする

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 状態を持つ画面から在庫の記録を取り消し、command の引数を 1 つ替える（`docs/DEV_WORKFLOW.md` の Risk Tiers）。DB の形と依存は変えない。

## Goal

在庫がいつ・なぜ増えたか減ったかを、店のデータで見られる。間違えた廃棄と、打ち間違えた数は、何日後でも、そこから取り消せる。

Goal Invariant:

### 最小完了条件

- 仕入れ・廃棄・数の直しをすると、アプリを開き直しても、在庫の履歴に新しい順で出る。
- 商品の画面で見つかる字なら、在庫の履歴でも同じ商品の記録が見つかる。
- 履歴で廃棄か数を取り消すと、その記録だけが無くなり、在庫が、それを入れなかった値になる。
- 商品の右の面に、その商品の新しい動き 2 件が出る。

### 失敗定義

- 見ている記録と違う記録を取り消す。続けて押した 2 回目で、もう 1 つ取り消す。
- 取り消した記録、前に探した商品の記録を、今の結果として見せる。
- 読めなかったのに「記録はありません」と言う。
- 実際に無かった在庫の数を見せる。
- 画面の在庫の数が、裏側の在庫と違う。

### 非目的

- 売価の一括変更（別の PR。D-226 の 5）。
- 売れた・返品の行と「この会計を見る」。会計から在庫を動かす PR（L6）が足す。店の版は、全部の画面をつなぐまで配らない（D-200）。
- ばらした記録の取り消し。ばらす操作をつなぐ PR が、一緒に動く商品を見せる所と足す。この PR では、ばらす画面がまだ無いので、店のデータにこの記録はできない。
- 仕入れの取り消し。仕入れの画面が持つ（D-223）。
- 「仕入れと廃棄の紙を見る」。月の紙をつなぐ PR が持つ。ボタンを出さない。
- 取り消した記録を、後から一覧で見ること。取り消しを取り消すこと。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、商品のボタン（D-217）と仕入れ（D-223）が入った main。D-217 から、商品のキー（`Item.key`）、1 商品の読み直し（`askNow`）、`today`、右の面の 0.5 秒、`askUncount`・`askUnloss` を使う。D-223 から、入庫の記録の番号で済みの仕入れを開く所を使う。棚卸し（D-224）とは、どちらが先でもよい。先に入るほうが、今日の出入りの文を作る関数と、`list_stock_history` の async を足し、後のほうはそれを使う。棚卸しが先なら、その画面の `list_stock_history` の呼び方と試験の期待を、新しい引数に直す。1 つの PR で出す。

### 1. 分け方

| | 店に届く物 | 足りない裏側 |
|---|---|---|
| 1（この PR） | 在庫の履歴を見て、廃棄と数を取り消せる。商品の右に最近の動き | 無い。`list_stock_history` の引数を替えるだけ |
| 2 | 値上げの時に、何商品もの売価を 1 度に直せる | `docs/backlog.md` の「売価の一括変更」の行 |
| 3 | 月の仕入れと廃棄の紙を刷れる | 無い（`get_month_stock_sheet` が在る） |

履歴と売価は、使う command も、間違えたときに起きることも重ならない。

### 2. 決めたこと

[56](../function-design/56-ui-history.md) の UI-HIST-D1〜D7 と D-226 に書いた。ここには、使う command だけを置く。

| 操作 | 送る物 | 返事の後 |
|---|---|---|
| 画面に入る、戻る、絞る、探す | `list_stock_history`（商品のキーの並び、期間の始まり、種類、1 ページ目、200 件） | 一覧と件数 |
| 廃棄を取り消す | `cancel_inventory_record`（`disposal_record`、番号） | `get_product` で在庫を読み、一覧を読み直す |
| 数を取り消す | `cancel_stock_count`（番号） | 同じ |
| 商品を選ぶ、直した後 | `list_stock_history`（そのキー 1 つ、期間なし） | 最近の動き 2 件と、今日の出入り |

### 3. file

| file | すること |
|---|---|
| `src/ui/data/hist.ts`（足す） | 読む要求、行の形（`toRow`）、1 つずつ読んで古い返事を捨てる所、今日の出入り。`screens/hist.tsx` の `events` をここへ移す。見本の裏側と、まだ見本のままのバックアップの画面だけが使い、最後につなぐ PR が消す |
| `src/ui/data/goods.ts` | `screens/goods.tsx` の `found` と `same` の、字と商品を比べる所を移し、2 つの画面が使う。取り消す要求は D-217 の物を使う |
| `src/ui/data/types.ts`・`src/ui/state.ts` | `Happened` を、種類・番号・増減（無ければ null）・その後の在庫を持つ形に。`before` を消す。`wpick` は種類と番号。`live` に `hist` |
| `src/ui/screens/hist.tsx` | 一覧と右の面を、読んだ行から描く。すべての期間、読んでいます、読めなかった面、もう無い記録、取り消した後の面、0.5 秒。会計・ばらした・紙の所は `on` の条件に入れる |
| `src/ui/screens/goods.tsx` | 最近の動きを読む。2 件分の高さ。「在庫数を直す」の間の、今日の出入り。`on("hist")` を消す |
| `src/ui/screens/backup.tsx` | `events` を読む場所だけ |
| `src/ui/next.css` | 年つきの日の幅、2 件分の高さ |
| `src/ui/check/sample/back.ts` | `list_stock_history` に、見本の動きで、その場で答える。取り消しは D-217 の答え方に、履歴の行の番号を足す。会計の行は、本物の `group` にまだ無いので、見本の返事だけが別の欄（言葉と会計）を持ち、`toRow` がそのまま渡す。L6 が本物の `group` に替えて消す |
| `src/ui/check/mock/nimotsu-45.html` | 下の「下絵も直す所」 |
| `src/ui/check/hist.test.ts`（足す）・`load.test.ts`・`port.test.ts`・`kinds.json`・`steps.mjs`・`names.mjs`・`confirm.mjs`・`tour.mjs`・`mock/checks/` の `check16`・`check21` | T1〜T3 |
| `src-tauri/src/db/inventory_repo.rs`・`biz/inventory_service/list.rs` | `product_code`・`keyword` を、`product_codes` に。検索語の長さの上限と、語の条件を消す |
| `src-tauri/src/cmd/inventory_cmd.rs` | `list_stock_history` を `#[tauri::command(async)]` に |
| `src-tauri/src/biz/stocktake_service.rs` | 試験の中の要求 1 つを、新しい引数に |
| `src-tauri/tests/design_compliance_test.rs` | 設計書の対応表に `56-ui-history.md` の 1 行（Rust の関数を持たない） |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成し直す |
| `docs/spec/requirements-coverage.md` | REQ-303 を `partial` から戻し、見る画面を書く |
| 56（足す）・20・21・44・50、D-226、`docs/FUNCTION_DESIGN.md`・`docs/architecture/cmd-task-specs.md`・`docs/backlog.md` | この計画と一緒に書いた |

下絵も直す所。アプリだけを直すと、下絵との比べが違いを出す。

| 操作 | 今の下絵 | 直した後 |
|---|---|---|
| 記録を選ぶ | 「前16→後12本」と、引き算で作った前の在庫が出る | 「その後の在庫 12本」と「今の在庫」 |
| 数を直した・棚卸しで数えた行 | 増減に「−2」 | 「—」。その後の在庫に、数えた数 |
| 期間 | 30日・7日・今日 | 「すべての期間」を足す。商品か探す字が無い間は選べない |
| 商品の画面から来る | 30日 | すべての期間 |
| 廃棄を取り消す | 一覧の初めの記録が選ばれ、下の帯で言う | 何を取り消したかと、在庫の前と後が、右の面に出る。次の記録は選ばれない |
| 仕入れた・棚卸しで数えた・登録したときの数を選ぶ | 取り消せない訳が出ない（仕入れたは、仕入れへのボタンだけ） | 棚卸しと登録の数には、直し方の文が出る。仕入れたは同じ |
| 右の面 | 番号が出ない | JAN か店内コードが出る |
| 「在庫数を直す」を押す | 今日の出入りが出ない | 数の欄の上に「今日、2玉届いて、1玉捨てました。」 |

### 4. owner に決めてもらう物

無い。最近の動きを新しい 2 件だけ残すこと（TD-1717）と、履歴から戻せること（TD-1976 の 5）は決まっている。

### 5. owner に見せる物

決めてもらう物ではなく、この PR で見えるようになる動き。

| 操作 | 結果 |
|---|---|
| 1 週間前の廃棄を、履歴で取り消す | 確かめる窓は出ない。在庫に戻り、右に前と後の数が出る。間違えて取り消したら、廃棄をもう一度打つ |
| 取り消した廃棄を、翌日に探す | 履歴には出ない。取り消したことは、画面では見られない |
| 売れた分を探す | まだ出ない。会計を読む PR で出る |
| 仕入れの打ち間違いを、履歴で見つける | 「この仕入れを見る」で仕入れへ移り、そこで取り消す |
| 終えた棚卸しの数を選ぶ | 取り消すボタンは無く、「在庫数を直す」で打つよう出る |
| 棚卸しの途中で数えた商品を見る | 終えるまでは「数を直した」、終えると「棚卸しで数えた」と出る |

## Acceptance Criteria

- AC1: `npm test` が exit 0。下絵との比べは、操作のたびに違い 0 で、許す違いを増やさない。
- AC2: Test Plan の誤り M1〜M38 を 1 つずつ入れると、M1〜M34 は `hist.test.ts`、M35〜M38 は `cargo test` の、確かめの文（`AssertionError`、Rust は panic の文）が落ちる。強制終了は「落ちた」に数えない。
- AC3: `cargo test`・`cargo run --bin generate_traceability -- --check`・`bash scripts/check-command-drift.sh`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh` が exit 0。
- AC4: `git diff --name-only origin/main...HEAD -- src-tauri/src/db/migration.rs package.json package-lock.json` が何も出さない。
- AC5: `rg -n 'HISTORY_KEYWORD_MAX_LEN|filter\.words' src-tauri/src` が何も出さない。
- AC6: 画面の字にも属性にも、商品のキーが出ない（`hist.test.ts` の M34 と、今在る `load.test.ts`）。
- AC7: Ready の前に、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、main の結果に無い誤りの行が無い。年つきの日と、m の商品の数を含む一覧、取り消した後の面、直し方の文が出た面を、`tour.mjs` の道に足す。幅は 1366×768 を含める。
- AC8: owner が L3-1・L3-2 を見て、結果が `PASS`。

守りの一覧 `guards-history.md`（repo の外）の行:

| 行 | どうするか | 試験 |
|---|---|---|
| 1 取り消す前の応答を出さない | 1 つずつ読み、条件・画面・取り消しの後先で捨てる | T1 の 3、M8〜M11 |
| 2 今の在庫の query の key | 当たらない。query の置き場が無く、今の在庫は、商品の画面と同じ 1 つの値を出す | T1 の 5、M18 |
| 3 件数を言い切らない、失敗と 0 件 | 読む間は空、失敗は別の面 | T1 の 4、M12〜M14 |
| 4 黙って先頭に替えない | もう無いと言う。取り消した記録を見る道は作らない（非目的） | T1 の 5・8、M19・M27 |
| 5 焦点 | 同じ記録の行か、右の面の題 | T1 の 8、M28 |
| 6 種類と番号の組 | そのとおり | T1 の 1、M4 |
| 7 引き算で作らない、範囲 | そのとおり。下絵も直す | T1 の 1・5、M2・M3 |
| 8 全期間 | 商品か字が在るときだけ | T1 の 2、M7 |
| 9 0 件の勧め | 何も勧めない | T1 の 4 |
| 10 右端 | 測る | AC7 |

## Design Readiness

- 引用する設計正本: [56](../function-design/56-ui-history.md)、[52](../function-design/52-ui-write.md) の UI-WRITE-D1〜D3・D5 と、D-217 の UI-WRITE-D7・D8、[50](../function-design/50-ui-read.md) の UI-READ-D1〜D4・D7、[44](../function-design/44-cmd-inventory.md) §23.7b・§23.8〜§23.10、[21](../function-design/21-io-inventory-repo.md)、[31](../function-design/31-biz-inventory-service.md) §12.6c、[35](../function-design/35-biz-stocktake-service.md) の「計数の取り消し」、[65](../function-design/65-inventory-record-traceability.md) の D-118 の節と TRACE-D4・D6、[ADR](../adr/2026-10-16-stocktake-count-placement.md)、D-200・D-203・D-214・D-217・D-223・D-226。
- 必要な設計成果物: 56 を足し、20・21・44・50 を直した。31・35・65 は、裏側の動きを変えないので足りる。
- plan にしかない durable な判断の昇格先: 無い。
- 前提・制約: 店の PC は 1 台、窓は 1 つ、使う人は同時に 1 人（52 の前提と同じ）。
- 確かめた前提（code と、先に入る計画を読んだ）:
  - `list_stock_history` は、2 つの表を読んで 1 度に並べてからページを切る。1 回の返事は、DB の 1 つの lock の中で作られる（`cmd/inventory_cmd.rs`・`list.rs`）。
  - `cancel_stock_count` は、終えた棚卸しに使った数を断り、もう取り消した数には何もせず成功する。`cancel_inventory_record` は 2 度目を断る。どちらも 1 つの TX で、在庫を求め直す。
  - `group` が `adjusted` の行は、どれも `count.id` を持ち、終えた棚卸しに使われていない（`count_row`）。
  - 廃棄を書く画面は、商品のボタンの計画（D-217）の右の面だけで、1 件に 1 商品（`askLoss`）。だから、取り消した後に読み直すのは 1 商品で足りる。1 件に何商品も入れる画面を作る PR は、ここを直す。
  - 今の裏側の検索は `LIKE` で、ひらがなとカタカナ、全角と半角をそろえない（`product_repo.rs` の `push_keyword_condition`）。画面の `plain` はそろえる。
  - `list_stock_history` を呼ぶ画面は、まだ main に無い。棚卸しの計画（D-224）だけが呼ぶ。
- 確かめていない前提:
  - 3,000 個ほどのキーを 1 つの SQL に並べても、SQLite の変数の上限に当たらないこと（同梱の SQLite の初めの値は 32,766 個。`rg -n "define SQLITE_MAX_VARIABLE_NUMBER"` で `libsqlite3-sys-0.28.0` の `sqlite3.c` を見た）。T4 の 1 で、4,000 個を渡して見る。
  - 店の PC での速さ。44 も未実測。L3-1 で、字を打つのが引っかからないことを見る。
  - 見本の裏側が、その場で答える形で、下絵との比べが通ること。取引先と商品のボタンは同じ形で通っているが、履歴では試しを作っていない。実装の初めに `check16` で見る。
- 延期した design gap: 会計が入ってから 200 件を越える分の見方（L6）。
- 絶対保証の抜け道: 56 の「受け入れる穴」のとおり。「見ている記録だけを取り消す」のは、右の面に出ている 1 件を、種類と番号で送るため。1 回の返事の中には抜けも二重も無いが、200 件より古い分は出ない。
- 不要になる物: 裏側の検索語（100 字の上限、語の条件）、`Happened.before`、`on("hist")`。
- 判定: ready。固定の前に、先に入る計画（D-217・D-223・D-224）の最後の形と、Scope の名を合わせる。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-HIST-D1、REQ-303 | 56 | `data/hist.ts`・`hist.tsx` | T1 の 1・2・12 | L3-1 |
| UI-HIST-D2 | 56 | `data/goods.ts`・`data/hist.ts` | T1 の 2 | L3-1 |
| UI-HIST-D3 | 56 | `data/hist.ts` | T1 の 3・4 | 非対象（バックアップと重ねる手順が要る） |
| UI-HIST-D4、SPEC-UNIT-D2 | 56、10 | `toRow`・`hist.tsx` | T1 の 1 | L3-1 |
| UI-HIST-D5 | 56 | `hist.tsx` | T1 の 5・8 | 非対象 |
| UI-HIST-D6、REQ-208 | 56 | `hist.tsx`・`data/goods.ts` | T1 の 5〜7 | L3-2 |
| UI-HIST-D7、D-203 | 56、decision-log | `goods.tsx`・`data/hist.ts` | T1 の 9・10 | L3-1 |
| UI-WRITE-D1〜D3・D5 | 52 | `send` を使う | T1 の 5・7 | L3-2 |
| UI-WRITE-D7・D8 | 52（D-217） | `askNow` で読み直す。商品の画面の「取り消す」は変えない | T1 の 5・7 | 非対象 |
| UI-READ-D1・D4 | 50 | 開くときには読まない。`live` に `hist` | T1 の 11、T2 | 非対象 |
| UI-READ-D2、D-214 の 1 | 50、decision-log | 商品はキーで結び、画面に出さない | T1 の 2・11 | 非対象 |
| UI-READ-D3・D7 | 50 | 在庫の範囲と、番号の決まりの関数を共に使う | T1 の 2・5、今在る `load.test.ts` | 非対象 |
| 44 §23.8〜§23.10 | 44、21 | `product_codes`、async | T4 | 非対象 |
| 31 §12.6c、SPEC-STK-CNT-D7、TRACE-D4・D6 | 31、35、65、ADR | 変えない。番号を送る | T1 の 5・6、今在る `cancel.rs`・`stocktake_service.rs` の試験 | L3-2 |
| UI-RCV-D6 | 53（D-223） | 履歴からは移るだけ | T1 の 6 | 非対象 |
| D-200 | decision-log | 下絵とアプリを同じに直す | T3 | 非対象 |

除外: D-207・D-215（確認の窓と結果の表）は、履歴の取り消しが窓を通らない。UI-WRITE-D10 も同じ。SPEC-RITEM-D3（値札）は、廃棄の取り消しで裏側が戻し、画面は何も送らない。`list_movements` は、引数も返事も変えない。`list_inventory_records`・`get_disposal_record`・`get_month_stock_sheet` は呼ばない。

## Test Plan

T1 は `src/ui/check/hist.test.ts`（足す）。店の版の入口を happy-dom で開き、裏側の返事を好きな時に返す。名の頭に REQ-303・REQ-208 か UI-HIST の番号を付ける。T2 は `load.test.ts`・`port.test.ts`・`parts.test.ts`。T3 は下絵との比べ。T4 は Rust。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| UI-HIST-D1・D4 | 無かった数を見せる。違う日に見える | integration | T1 の 1「6 つの種類の行を、書いてある値のまま出す」（m の商品、去年の日、業務日と違う日に書いた行、番号が同じ動きと数） | M1 m を 100 で割らない。M2 前の在庫を引き算で出す。M3 数の行に増減を作る。M4 行を番号だけで見分ける。M5 年を出さない。M6 違う日に書いた時刻を、その日の時刻に見せる |
| UI-HIST-D1・D2 | 商品の画面で見つかる字で、0 件になる。同じ名の別の商品が混ざる | integration | T1 の 2「打った字に合う商品のキーを送る」（ひらがな、全角、番号の全部、番号の一部、廃番、合う商品なし、商品の画面から来た同じ名の 2 商品、字を消した後の期間） | M7 全期間を外さない。M15 字のまま比べる。M16 廃番を除く。M17 商品の画面から、名で探す |
| UI-HIST-D3 | 前の字の結果や、取り消した記録が出る | integration | T1 の 3「遅れて来た返事は、今の条件の物だけを出す」 | M8 条件を見ずに出す。M9 2 つ同時に読む。M10 取り消しの前に読み始めた返事を出す。M11 離れた画面を描く |
| UI-HIST-D3 | 読めないのに、記録が無いと言う | integration | T1 の 4「読む間・読めない・0 件を、別に見せる」 | M12 読む間に前の件数を残す。M13 失敗を 0 件にする。M14 もう一度読むで、前の条件を読む |
| UI-HIST-D6・D5 | 2 つ取り消す。違う在庫を見せる | integration | T1 の 5「廃棄を取り消すと、その 1 件だけが無くなる」（続けて 2 回押す、範囲になる在庫、m の商品） | M18 在庫を画面で足す。M19 次の記録を選ぶ。M20 0.5 秒を外す。M21 動きの番号を、記録の番号として送る |
| UI-HIST-D6 | 終えた棚卸しや仕入れを取り消す | integration | T1 の 6「数は取り消せて、ほかの種類には、取り消すボタンが無い」 | M22 数を廃棄の command で送る。M23 棚卸しの数に、ボタンを出す。M24 仕入れに、ボタンを出す |
| UI-HIST-D6、UI-WRITE-D3 | 書けたのに失敗と言う。断られた後に、古い在庫が残る | integration | T1 の 7「断られた・失敗した・返事を失った取り消し」 | M25 断られても読み直さない。M26 書けた後に読めないのを、失敗と言う |
| UI-HIST-D5 | 仕入れから戻ると、別の記録を見ている | integration | T1 の 8「戻った時に、選んだ記録が無ければ、そう言う」 | M27 初めの記録を選ぶ。M28 焦点が body に落ちる |
| UI-HIST-D7 | 前の商品の動きを出す。ボタンが動く | integration | T1 の 9「最近の動きは、選んでいる商品の新しい 2 件」（矢印で素早く移る、廃棄の後、取り消した後、読めない、動きが無い） | M29 遅れた返事を描く。M30 直した後に読み直さない。M31 高さを空けない（class の有無で見る） |
| UI-HIST-D7、D-203 | 控えた後の出入りに気づかない | integration | T1 の 10「在庫数を直す間、今日の出入りを出す」 | M32 昨日の分を足す。M33 今日の動きが無い時に「ありません」と言う |
| AC6、UI-READ-D4 | キーが出る。まだ使えない所が出る | integration | T1 の 11「キーを出さず、会計・ばらした・紙の所を出さない」 | M34 行の属性にキーを書く |
| UI-HIST-D1 | 200 件が全部だと思う | integration | T1 の 12「200 件を越えたら、全部の件数と、新しい 200 件だと言う」 | 件数に行の数を出す |
| UI-READ-D4 | つないだ画面が「まだ使えません」のまま | integration | T2「つないでいない画面は…」に、履歴のボタンを足す | `live` に足さない |
| D-200 | 下絵と動きがずれる | integration | T3 | 下絵だけ、かアプリだけを直す |
| 44 §23.8 | 頼んでいない商品の記録が混ざる | unit | T4 の 1 `test_list_stock_history_req303_product_codes_are_exact`（1 つ、2 つ、空の並び、頭が同じキー、4,000 個） | M35 空の並びを、全部の商品と読む。M36 数の側だけ絞らない |
| 44 §23.8 | 全部の商品・全部の期間を黙って読む | unit | T4 の 2 `test_list_stock_history_req303_rejects_invalid_date_page_and_unbounded_query`（期待を直す） | M37 断るのをやめる |
| UI-WRITE-D5 | 待つ間に窓が固まる | unit | T4 の 3 `test_list_stock_history_req303_runs_off_main_thread`（棚卸しが先なら、その試験で足りる） | M38 `#[tauri::command]` に戻す |

状態の移り変わり:

| 段 | 見る物 | どこで |
|---|---|---|
| 入口と出口 | 目次から、商品の右の面から、仕入れへ行って戻る、読んでいる途中で離れる | T1 の 2・3・8 |
| 値の形 | m、範囲の在庫、0 件、200 件越え、去年、同じ名の 2 商品、番号の重なる 2 種類 | T1 の 1・2・5・12 |
| 印の寿命 | 選んだ記録（取り消すか、条件で外れるまで）、取り消した後の面（ほかの行を押すまで）、断られた訳（同じ） | T1 の 5・7・8 |
| 順番と割り込み | 読む間に打つ、読む間に取り消す、続けて押す、返事を失ってもう一度 | T1 の 3・5・7 |
| 開き直し | 取り消した後に開き直す | L3-2 |
| 見た目と手 | 右端、2 件分の高さ、焦点 | AC7、T1 の 8・9 |

今在る試験で、期待を替える物:

| 試験 | 前 → 後 | 理由 |
|---|---|---|
| `check16` | 「前16→後12本」→「その後の在庫12本」と今の在庫。数を直した行の増減「−2」の類 → 「—」 | 前の在庫は、実際に無かった数になることがある（44 の `list_stock_history`） |
| `check21` | ばらした記録を取り消した後、次の記録が選ばれる → 取り消した結果が出る。最近の動きと履歴を比べる所は、増減の無い行の形に合わせる | UI-HIST-D4・D6 |
| `steps.mjs`・`names.mjs`・`confirm.mjs` | 履歴の右の面と、取り消した後の文 | 同じ |
| `load.test.ts` | 商品の画面のボタンに「在庫の履歴を見る」。目次の「在庫の履歴」が開く | つなぐため |
| `test_list_stock_history_req303_product_code_is_exact` | キー 1 つ → キーの並び（上の T4 の 1 に広げる） | 引数が替わる |
| `test_list_stock_history_req303_keyword_requires_every_word`・`…_keyword_length_limit` | 消す | 試す物（裏側の検索語）を無くす。全部の語が入る商品だけを選ぶことは、T1 の 2 が画面の側で見る。商品の検索の試験（`product_repo.rs`）は残る |
| `stocktake_service.rs` の履歴を読む試験 | 要求の書き方だけ | 引数が替わる |

## L3

開発用の Windows で、合成の DB を使い、`npm run tauri dev` を動かして続ける。DB は Coordinator が、同じ commit の `src-tauri` で `cargo run --bin seed_demo_data -- --db <新しい file>` で作って渡す（「毛糸 #02」は 2個）。開発用のデータの置き方は、読む土台の L3 と同じ。店の PC では流さない。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 見る、探す | 「商品」で「毛糸 #02」を選び、「廃棄・破損」で `1` を引く | 右の面の「最近の動き」に「今日 廃棄・破損 −1」が出る。下のボタンの場所は動かない |
| | 「在庫数を直す」を押す | 数の欄の上に「今日、1個捨てました。」と出る |
| | `5` と打って決め、「在庫の履歴を見る」を押す | 上から「数を直した」（その後の在庫 5）、「廃棄・破損 −1」（1）、「登録したときの数」（2）が並ぶ |
| | 探す欄を消し、全角で `毛糸　＃０２` と打つ | 打つのが引っかからない。同じ 2 つの記録が出る（30日なので、登録したときの数は出ない） |
| L3-2 取り消す | 「数を直した」の行を押し、「この記録を取り消す」を素早く 2 回押す | 右に、取り消したことと「前5→後1個」が出る。「廃棄・破損」の行は残っている |
| | 「廃棄・破損」の行を押して取り消し、アプリを閉じて開き直す | 開き直しても、「毛糸 #02」は 2個で、2 つの記録は履歴に無い |
