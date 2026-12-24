# Plan Packet: 仕入れの確定を 1 回の書込みにし、「確定待ち」を無くす

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

在庫を増やす確定と、その再送の見分け方を替える。誤ると、同じ仕入れが 2 回入る。表の形も変わるが、DB の起点を直に書き直すので、前からある記録を作り替える移行は無い。前の版の開発用の DB と控えは開けなくなるが、守る店の DB は無い（TD-1161・1258）。だから R4 ではない。

## Goal

いまの確定は、「確定待ち」を書く、在庫に入れる、失敗したら入力中へ戻す、の 3 回に分かれている。間の状態があるので、再開・競合・取引先の付け替えのそれぞれに、その扱いが要る。1 回の書込みにすれば、途中で落ちても「何も入っていない」か「全部入った」のどちらかになり、間の状態は要らない。

後に続く「取引先と問屋をまとめる」計画と、「仕入れを何度かに分けて入れる」計画（branch `docs/be-receiving-followup`）は、どちらもこの形を土台にする。

Goal Invariant:

### 最小完了条件

仕入れの確定が 1 つのトランザクションで終わり、「確定待ち」が表・code・応答のどこにも無い。

### 失敗定義

- 返事を失った後にもう一度押すと、2 回入る。または、前の結果が返らない。
- 中身の違う要求が、前の確定の結果を受け取る。
- 途中で失敗したのに、商品・番号・入庫・在庫・仕入れの状態のどれかが残る。
- 失敗した後、同じ内容でもう一度押せない。

### 非目的

- 画面、command の数と引数、入れる数・日付・原価の決まり。
- 1 つの仕入れを何度かに分けて入れること。確定の記録を別の表に移すのも、その計画で行う。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

始める条件は、旧レジを消す計画（branch `docs/remove-old-register`）の PR が main に入っていること。その前に、今の画面はもう消えている。まだなら始めない。先に始めると、すぐ消す画面の直しと、R4 の移行が要るからだ。

- DB の起点の SQL: `receiving_drafts` から `request_key`・`request_json` の 2 列と、それを見る CHECK 2 本を外す。状態は `editing`・`deleted`・`committed` の 3 つにする。起点の版の番号は、main の最大の版より 1 大きくし、その間に足された移行は起点に含める。古い形の開発用の DB を、同じ番号のまま開かせないため。
- `src-tauri/src/biz/inventory_service/drafts.rs`: `commit_receiving_draft` を 1 つのトランザクションにする。`Pending`・`saved_request`・`matching_request`・`reserve`・`apply` を消す。`ReceivingDraft` から `pending` と `committed_request` を外す。
- `src-tauri/src/db/receiving_draft_repo.rs`: 上の 2 列の読み書き、`has_request`、一覧の 2 つ目の状態を消す。`finish` は入力中から確定済みへ移す。
- `src-tauri/src/biz/inventory_service/receiving.rs`: 確定待ちのキーを見る 1 か所を消す。同じキーは、入庫記録の一意と照合値で断れる。
- 試験: `src-tauri/src/biz/inventory_service/drafts/tests.rs`。
- 設計の文書:
  - `docs/decision-log.md`: 新しい D。D-191 の「確定時は二重入庫を防ぐため送信直前の記録を維持する」を、「確定は 1 つのトランザクションで書き、送信直前の記録は持たない」に替える。D-191 のその文は消し、新しい D を指す。
  - `docs/db-design/transaction-tables.md` の `receiving_drafts` と `docs/DB_DESIGN.md` の表の一覧: 列、状態、確定の 2 項。
  - `docs/function-design/31-biz-inventory-service.md` の「下書きからの確定」1・4、`44-cmd-inventory.md` §23.4: 確定待ちと `committed_request` の文を消し、下の「再送の見分け方」に替える。
  - `docs/adr/2026-12-18-square-register.md` と `docs/UI_TECH_STACK.md` に「確定待ち」と上の 2 列の名が残っていれば、外す。
  - `src/lib/bindings.ts` と `docs/function-design/90-traceability.md` は作り直す。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: Contract Ledger の C1〜C4 のとおりになる（`cargo slot test --lib test_draft_` の T1〜T5 が PASS）。
- AC2: `rg -n '"pending"|request_json|request_key|has_request|committed_request' src/biz/inventory_service src/db/receiving_draft_repo.rs` と、起点の SQL の `receiving_drafts` に、下書きの当たりが無い。`rg -n '確定待ち|request_json|request_key' ../docs --glob '!**/{plans,archive,research}/**' --glob '!**/decision-log.md'` に、入庫の下書きの当たりが無い。
- AC3: `cargo slot test`、`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が通る。

## Design Readiness

- 引用する設計正本: [transaction-tables](../db-design/transaction-tables.md) の `receiving_drafts`、[31](../function-design/31-biz-inventory-service.md) の「下書きからの確定」と §12.8、[44](../function-design/44-cmd-inventory.md) §23.4、[D-191](../decision-log.md)。この PR で直す（updated in this PR）。
- 長く残す判断の置き場: 理由は decision-log、列と状態は transaction-tables、再送の見分け方は 31。

**再送の見分け方。** 書込みロックを取り、送信のキーで入庫記録を探す。照合値は、要求（下書きの ID・版・キー・別の商品だと確かめた内容）だけから作り、入庫記録の `request_fingerprint` に `draft-v2:` を付けて残す。入力の中身は入れない。保存するたびに版が進むので、版が中身を決めるからだ。

| キーの入庫 | 照合値 | 下書き | 結果 |
|---|---|---|---|
| ある | 同じ | その入庫を指す | 前の結果を返す。何も書かない |
| ある | 同じ | 別の入庫を指す | 競合として断る |
| ある | 違う | 問わない | 競合として断る |
| 無い | — | 入力中で、版が同じ | 確定する |
| 無い | — | 版が違う、削除済み、確定済み | 競合として断る |

「入力中で版が同じ」を先に見ると、確定した後の再送を断ってしまう。だからキーを先に見る。

**版の進み方。** 確定で 1 つ進む。失敗では進まない。同じ内容なら、開き直さずにもう一度押せる。

**落ちたとき。** commit の前なら何も残らず、後なら確定済みになっている。仕入れを分けて入れる計画の試しで、別の process を `abort` で落とし、前後のどちらでも、同じ要求の再送で 1 回だけ入ることを確かめてある。書き終えたことの保証は SQLite の commit に頼り、ほかの記録と変わらない。

**試しの結果。** main `aa3790e3` の隔離した copy で実装した。版を畳む前なので、表は v22 の定義を直に書き替えた。

- 返事を失った後の再送、途中の失敗、開き直した後の確定済みの一覧、食い違う記録の 4 つの場面が、Test Plan の期待どおりだった。
- Test Plan の誤りのうち 9 個（キーより先に版と状態を見る、照合値を見ない、照合値に確認の内容を入れない、照合値に版を入れない、状態を別に書く、応答の ID を比べない、キーで見つけた入庫と `record_id` を比べない、確定済みの一覧に出さない、候補を調べ直さない）を 1 つずつ入れると、どれも T1〜T5 の対象の試験が落ちた。

**採らなかった案。**

- 仕入れを分けて入れる計画と一緒に入れる: 取引先のまとめが、消える状態の扱いを先に作ることになる。
- 確定の記録の表（`receiving_draft_commits`）もここで作る: 1 つの仕入れに確定が 1 回の間は、今の 2 列で足りる。

判定: ready。未決の設計の問いは無い。画面が無いので、L3 は置かない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| C1 送信のキーは一意で、中身の違う再送と、旧方式の入庫と同じキーを断る（REQ-201、D-191） | 31「下書きからの確定」1・4、§12.8 | `drafts.rs`・`receiving.rs` | T1、既存 `test_draft_req201_stale_version_and_duplicate_legacy_key_are_rejected` | 画面は無い |
| C2 同じ要求の再送には、入庫を取り消した後でも、前の結果を返す | 31 の 5 | `drafts.rs` | T1、既存 `test_draft_req201_req205_req208_new_products_stay_uncounted_and_replay_keeps_cancellation` | 非対象 |
| C3 商品・番号・入庫・在庫・ログ・下書きの状態は、全部書くか、何も書かない。失敗で版は進まない | 31 の 3・4、transaction-tables | `drafts.rs`・`receiving_draft_repo.rs` | T2・T3 | 非対象 |
| C4 確定の応答、下書きの `record_id`、キーで見つけた入庫の 3 つの ID が食い違えば、結果を返さない。確定済みは一覧から結果を読め、保存・削除・復帰はできない | transaction-tables | `drafts.rs`・`receiving_draft_repo.rs` | T1・T4 | 非対象 |
| 自動で選んだ番号の確かめ直し、1 商品 1 明細、廃番、単位 | 31 の 2・3 | 変えない | T5、既存の `test_draft_*` | 非対象 |

## Test Plan

合成データだけを使う。右端の誤りを 1 つずつ入れて落ちることを確かめ、元に戻してもう一度通す。名前の頭の `test_draft_req201_` は省く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1（C1・C2・C4） | 返事を失った後に 2 回入る。違う要求が前の結果を受け取る。入れた仕入れを一覧で見つけられない | 新規・BIZ・restart と retry | `lost_reply_returns_the_first_result_and_enters_once` | キーより先に版か状態を見る。照合値を見ずに前の結果を返す。確認の内容か版を照合値に入れない。確定済みの一覧に出さない |
| T2（C3） | 一部だけが残る | 書き直し・BIZ・失敗の注入 | `last_item_or_log_failure_undoes_everything` | 商品か入庫を先に commit する。下書きの状態を別のトランザクションで書く。失敗で版を進める |
| T3（C3） | 番号が残る。もう一度押せない | 書き直し・BIZ・negative | `test_draft_req101_req201_issue_wait_or_exhaustion_only_blocks_new_numbers`（旧レジを消す PR が名を替えていれば、その名） | 失敗で版を進める。採番を戻さない |
| T4（C4） | 別の入庫の結果を見せる | 書き直し・BIZ・negative | `inconsistent_result_never_identifies_a_commit` | 応答の ID と `record_id` を比べない。キーで見つけた入庫と `record_id` を比べない |
| T5 | 開いた後に増えた色違いを見落とす | 書き直し・BIZ | `rechecks_automatic_numbers_after_resume_and_inside_commit` | 確定の中で候補を調べ直さない |

- T1: 新しい商品 2 つの仕入れを確定し、DB を開き直す。入力中の一覧には無く、確定済みの一覧に 1 件出て、その ID から入庫の結果を読め、商品 2 つの在庫が 3 ずつある。続けて、同じ要求を送る。前の結果が返り、行数も在庫も変わらない。続けて、キーだけ、版だけ、キーと版、確認の内容だけ、下書きの ID だけを変えた 5 つを送ると、どれも競合になる。
- T2: 明細の 2 行目、操作ログ、下書きの状態の 3 つの書込みを、1 つずつ合成 DB のトリガーで失敗させる。
- T4: 応答の ID だけを替えた場合と、`record_id` と応答の ID をそろって在る別の入庫に替えた場合の 2 つを見る。

既存の試験のうち、次の 2 本は確定待ちそのものを試しているので、T1 と T4 に置き換える。再送で 2 回入らないこと、開き直した後に確定済みの一覧から結果を読めること、食い違う記録を読まないことの確かめは残る。

- `restart_before_and_after_commit`
- `inconsistent_saved_request_never_identifies_a_commit`

ほかに `equal_timestamps_across_pages_include_pending_once` は、確定待ちの 1 行を外し、同じ時刻の下書きがページをまたいで 1 回ずつ並ぶことだけを見る。
