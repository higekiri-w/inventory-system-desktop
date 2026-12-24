# Plan Packet: 仕入れの確定を 1 回の書込みにし、「確定待ち」を無くす

## Workflow State

- Risk: R3
- Plan Commit: 473dd1c59d5d5774791cf3468f29a1e7233d67de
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
- 失敗した後、同じ内容で、または答えだけを直して、もう一度押せない。

### 非目的

- 画面、command の数と引数、入れる数・日付・原価の決まり、聞くことと答えの決まり（D-204）。
- 1 つの仕入れを何度かに分けて入れること。確定の記録を別の表に移すのも、その計画で行う。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

#435（旧レジを消す）、#438（棚卸し）、#439（仕入れの答え）の順の上に積み、その後に merge する（[Stacked train](../DEV_WORKFLOW.md#stacked-train)）。積む先では、前の画面は無く（下書きの型を使う TypeScript は、生成する `src/lib/bindings.ts` だけ）、DB の版は起点の 1 つだけなので、画面の直しも移行も要らない。下の file・関数・試験の名は `63304624` のもの。

- DB の起点の SQL（`src-tauri/src/db/schema_v_base.rs`）: `receiving_drafts` から `request_key`・`request_json` の 2 列と、それを見る CHECK 2 本を外す。状態は `editing`・`deleted`・`committed` の 3 つにする。起点の版の番号は、積む先と main の最大の版より 1 大きくする（積む先が 27 なので 28）。古い形の開発用の DB を、同じ番号のまま開かせないため。
- `src-tauri/src/biz/inventory_service/drafts.rs`: `commit_receiving_draft` を 1 つのトランザクションにする。`Pending`・`saved_request`・`matching_request`・`reserve`・`apply` を消す。`ReceivingDraft` から `pending` と `committed_request` を外す。
- `src-tauri/src/db/receiving_draft_repo.rs`: 上の 2 列の読み書き、`has_request`、一覧の 2 つ目の状態を消す。`finish` は入力中から確定済みへ移す。
- `src-tauri/src/biz/inventory_service/receiving.rs`: 確定待ちのキーを見る 1 か所を消す。同じキーは、入庫記録の一意と照合値で断れる。
- 試験: `src-tauri/src/biz/inventory_service/drafts/tests.rs` と、`src-tauri/src/db/migration.rs` の起点の版の試験（断る版の一覧、番号の比べ、起点の SQL の hash）。
- 設計の文書:
  - `docs/decision-log.md`: D-205 を足す。確定は 1 つのトランザクションで書き、送信直前の記録は持たない。D-191 の本文は変えず（D-126）、`Superseded in part by: D-205` の行を足して、「確定時は二重入庫を防ぐため送信直前の記録を維持する」が置き換わったことを書く。
  - `docs/db-design/transaction-tables.md` の `receiving_drafts` と `docs/DB_DESIGN.md` の表の一覧: 列、状態、照合値の頭（`draft-v2:`）、確定の 2 項。
  - `docs/function-design/31-biz-inventory-service.md` の「下書きからの確定」1・4 と §12.8 の冒頭、`44-cmd-inventory.md` の「下書きと確定」: 確定待ちと `committed_request` の文を消し、下の「再送の見分け方」に替える。
  - `docs/function-design/22-mnt-migration.md` の起点の番号。`71-mnt-backup.md` の「入庫の下書きと復元の境界」の「待ち状態を含め」と、`docs/adr/2026-12-18-square-register.md` の「保存した要求を新しい既定値で作り直さない」は、指す物が無くなるので消す。
  - `src/lib/bindings.ts` と `docs/function-design/90-traceability.md` は作り直す。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: Contract Ledger の C1〜C4 のとおりになる（`cargo slot test --lib test_draft_` の T1〜T5 が PASS）。
- AC2: 次の 2 つの `rg` の出力が 0 行（どちらも exit 1）。
  - `rg -n -i 'pending|確定待ち|request_json|request_key|has_request|committed_request|draft-v1' src/biz/inventory_service src/db/receiving_draft_repo.rs src/db/schema_v_base.rs ../src/lib/bindings.ts ../docs/db-design/transaction-tables.md ../docs/function-design/44-cmd-inventory.md`
  - `rg -n '確定待ち|request_json|request_key|committed_request' ../docs --glob '!**/{plans,archive,research}/**' --glob '!**/decision-log.md'`
- AC3: `cargo slot test`、`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が通る。
- AC4: 積む先の最大の版の DB を開くと断られ、表・行・版・操作ログが変わらない。起点の番号はその版より大きい（`cargo slot test --lib base_version` が `ok`）。試験には、その版を数で書く（27）。

## Design Readiness

- 引用する設計正本: [transaction-tables](../db-design/transaction-tables.md) の `receiving_drafts`、[31](../function-design/31-biz-inventory-service.md) の §12.3・「下書きからの確定」・§12.8、[44](../function-design/44-cmd-inventory.md) の「下書きと確定」、[22](../function-design/22-mnt-migration.md)、[D-191・D-204](../decision-log.md)。31 の §12.3 と D-204 は変えず、ほかはこの PR で直す（updated in this PR）。
- 長く残す判断の置き場: 理由は decision-log、列と状態は transaction-tables、再送の見分け方は 31。

**再送の見分け方。** 書込みロックを取り、送信のキーで入庫記録を探す。照合値は、要求（下書きの ID・版・キー・別の商品だと確かめた内容・`year_answer`・`count_answers`）だけから作り、入庫記録の `request_fingerprint` に `draft-v2:` を付けて残す。入力の中身は入れない。保存するたびに版が進むので、版が中身を決めるからだ。2 つの答えは下書きに保存せず、版では決まらないので、要求から入れる。

| キーの入庫 | 照合値 | 下書き | 結果 |
|---|---|---|---|
| ある | 同じ | その入庫を指す | 前の結果を返す。何も書かない |
| ある | 同じ | 別の入庫を指す | 競合として断る |
| ある | 違う（答えだけを替えた再送も） | 問わない | 競合として断る |
| 無い | — | 入力中で、版が同じ | 答えを確かめて確定する |
| 無い | — | 版が違う、削除済み、確定済み | 競合として断る |

「入力中で版が同じ」を先に見ると、確定した後の再送を断ってしまう。聞くことを先に求め直しても、確定の後に店が境を直したり数え直したりしただけで断ってしまう。だからキーを先に見る。

**版の進み方。** 確定で 1 つ進む。失敗では進まない。同じ内容なら、開き直さずにもう一度押せる。答えに過不足があって断ったときも、商品と番号を含めて全部戻り、下書きは入力中のまま残る。答えだけを直せば、同じ版と同じキーでもう一度押せる。

**落ちたとき。** commit の前なら何も残らず、後なら確定済みになっている。仕入れを分けて入れる計画の試しで、別の process を `abort` で落とし、前後のどちらでも、同じ要求の再送で 1 回だけ入ることを確かめてある。書き終えたことの保証は SQLite の commit に頼り、ほかの記録と変わらない。

**試しの結果。** `63304624` の隔離した copy で実装した。

- T1〜T5 と AC4 の場面が、Test Plan の期待どおりだった。設計の文書は直していないので、AC2 は code と `src/lib/bindings.ts` の分だけが 0 行になった。
- Test Plan の誤りと、起点の番号を 27 のままにする誤りを 1 つずつ入れると、どれも対象の試験が落ちた。

**採らなかった案。**

- 仕入れを分けて入れる計画と一緒に入れる: 取引先のまとめが、消える状態の扱いを先に作ることになる。
- 確定の記録の表（`receiving_draft_commits`）もここで作る: 1 つの仕入れに確定が 1 回の間は、今の 2 列で足りる。

判定: ready。未決の設計の問いは無い。画面が無いので、L3 は置かない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| C1 送信のキーは一意で、中身か答えの違う再送と、旧方式の入庫と同じキーを断る（REQ-201、D-191・D-204） | 31「下書きからの確定」1・4、§12.8 | `drafts.rs`・`receiving.rs` | T1、既存 `test_draft_req201_stale_version_and_duplicate_legacy_key_are_rejected` | 画面は無い |
| C2 同じ要求の再送には、入庫を取り消した後でも、境や計数が変わった後でも、前の結果を返す | 31 の 5 | `drafts.rs` | T1、既存 `test_draft_req201_req205_req208_new_products_stay_uncounted_and_replay_keeps_cancellation` | 非対象 |
| C3 商品・番号・入庫・在庫・ログ・下書きの状態は、全部書くか、何も書かない。失敗でも、答えの過不足で断っても、版は進まない | 31 の 2・3・4、transaction-tables | `drafts.rs`・`receiving_draft_repo.rs` | T2・T3 | 非対象 |
| C4 確定の応答、下書きの `record_id`、キーで見つけた入庫の 3 つの ID が食い違えば、結果を返さない。確定済みは一覧から結果を読め、保存・削除・復帰はできない | transaction-tables | `drafts.rs`・`receiving_draft_repo.rs` | T1・T4 | 非対象 |
| 自動で選んだ番号の確かめ直し、1 商品 1 明細、廃番、単位 | 31 の 2・3 | 変えない | T5、既存の `test_draft_*` | 非対象 |
| MNT-03・REQ-903 / 起点の版 | 22 | 起点の SQL と番号 | AC4 | 断る仕組みは変えない |

## Test Plan

合成データだけを使う。右端の誤りを 1 つずつ入れて落ちることを確かめ、元に戻してもう一度通す。名前の頭の `test_draft_req201_` は省く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1（C1・C2・C4） | 返事を失った後に 2 回入る。違う要求が前の結果を受け取る。入れた仕入れを一覧で見つけられない | 新規・BIZ・restart と retry | `lost_reply_returns_the_first_result_and_enters_once` | キーより先に版か状態を見る。照合値を見ずに前の結果を返す。確認の内容・版・年の答え（境と、どちらの年か）・数の答え（計数の ID と、入れて数えたか）のどれかを照合値に入れない。確定済みの一覧に出さない。数えた商品の在庫の動きが欠ける。`auto_numbers` の無い入力を空として読まない。`product_name` の無い応答を読めないか、読めても再送を断る。再送で、数えた商品の在庫・明細の答え・在庫の動きと入庫の結び付きのどれかを変える |
| T2（C3） | 一部だけが残る。断られた後に押せない | 書き直し・BIZ・失敗の注入 | `last_item_or_log_failure_undoes_everything` | 商品か入庫を先に commit する。下書きの状態を別のトランザクションで書く。失敗で版を進める。答えの過不足を見ない |
| T3（C3） | 番号が残る。もう一度押せない | 書き直し・BIZ・negative | `test_draft_req101_req201_number_exhaustion_only_blocks_new_numbers` | 失敗で版を進める。採番を戻さない |
| T4（C4） | 別の入庫の結果を見せる | 書き直し・BIZ・negative | `inconsistent_result_never_identifies_a_commit` | 応答の ID と `record_id` を比べない。キーで見つけた入庫と `record_id` を比べない |
| T5 | 開いた後に増えた色違いを見落とす | 書き直し・BIZ | `rechecks_automatic_numbers_after_resume_and_inside_commit` | 確定の中で候補を調べ直さない |

- T1: 境のある問屋の、新しい商品 2 つと、届いた日の後に 5 と数えた商品 1 つの仕入れを保存し、`auto_numbers` を消して開き直すと、空として読める。2 つの答えを付けて確定し、応答の `product_name` を消してから、DB を開き直す。入力中の一覧には無く、確定済みの一覧に 1 件出て、その ID から入庫の結果を読める。在庫は、新しい 2 つが 3 ずつ、数えた商品は 5 のまま。明細 3 行に、年の答えと聞いた境が残る。件数は、商品 3、`reference_id` がその入庫を指す在庫の動き 3、入庫 1。続けて、保存・削除・復帰を断ることを見てから、境を直し、数え直してから同じ要求を送る。`product_name` の無いまま前の結果が返り、行数と採番、商品ごとの在庫、明細の答え、入庫に結び付いた在庫の動きが、送り直す前と同じ。続けて、キーだけ、版だけ、キーと版、確認の内容だけ、下書きの ID だけ、どちらの年かだけ、聞いた境だけ、入れて数えたかだけ、計数の ID だけを変えた 9 つを送ると、どれも競合になり、同じ確かめがもう一度通る。
- T2: 明細の 2 行目、操作ログ、下書きの状態の 3 つの書込みを、1 つずつ合成 DB のトリガーで失敗させる。別に、T1 の仕入れで、聞いた後に境を直した古い答え、年の答えが無い、数の答えが無い、聞いていない計数への答えが多い、の 4 つを送り、`receiving_questions` の誤りで断る。どれも、行数と採番が前のままで、下書きは入力中の版 1。トリガーを外すか答えを直して、同じ版と同じキーで送ると、1 回だけ入る。トリガーの 3 つでは、下書きを直して保存し（版 2）、その版で送っても 1 回だけ入る。
- T4: 応答の ID だけを替えた場合と、`record_id` と応答の ID をそろって在る別の入庫に替えた場合の 2 つを見る。

既存の試験のうち、次の 2 本は確定待ちそのものを試しているので、置き換える。

- `restart_before_and_after_commit` は T1 と T2 に。再送で 2 回入らないこと、開き直した後に確定済みの一覧から結果を読めること、確定済みを保存・削除・復帰できないこと、`auto_numbers` の無い入力を空として読むこと、`product_name` の無い応答を読めて、消したまま同じ要求を送り直せることと、送り直した後の商品・在庫の動き・入庫の件数は、T1 が引き継ぐ。答えの確かめは、答えを替えた再送の競合と、送り直した後に明細に残る答えと商品ごとの在庫を T1 が、古い境の答えを断って答え直せることを T2 が引き継ぐ。
- `inconsistent_saved_request_never_identifies_a_commit` は T4 に。応答・下書き・キーで見つけた入庫の 3 つの ID の一致だけを引き継ぐ。保存した要求との食い違いの確かめは、保存する要求が無くなるので消える。

ほかに、次を直す。

- `equal_timestamps_across_pages_include_pending_once` は、名を `equal_timestamps_across_pages_list_each_once` に替え、確定待ちの 1 行を外す。同じ時刻の下書きがページをまたいで 1 回ずつ並ぶことだけを見る。
- C1 と C2 の既存の 2 本は、`committed_request` を読む所だけを、保存した版と再送の結果を見る形に替える。
