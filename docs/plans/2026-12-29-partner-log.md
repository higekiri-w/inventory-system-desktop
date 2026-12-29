# Plan Packet: 取引先を足す・替えるときにも操作ログを書き、戻す前の「最後の記録」に出るようにする

店に届く物: 問屋を足す・締め日を替える・問屋を結ぶ・メーカーを足す、だけをした後にバックアップを戻そうとすると、「最後の記録」の時刻が、今のほうが新しいと分かる。画面・押す物・文は変わらない。

## Workflow State

- Risk: R3
- Plan Commit: 32faab17e013c01491ff932f5e407daacbedb32d
- Amendments: none

## Risk

Risk: R3

Reason: DB へ書く中身と、トランザクションの境が変わる（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers)）。表・列・migration・command の引数と返事・`bindings.ts`・画面・依存は変えない。復元の code も変えないので、R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 次の 4 つのどれかで値が変わると、「最後の記録」の時刻がその時刻に進む: メーカーを足す、問屋を足す、問屋の名前か締め日を替える、メーカーの問屋を替える。
- 統合の後にこの 4 つをしても、「統合を取り消す」は、今と同じにその統合を戻す。

### 失敗定義

- 変更は残ったのに記録が無い。または、記録だけが残って変更が無い。
- 何も変わっていないのに記録が増え、「最後の記録」が進む。
- 統合を取り消せなくなる。または、もっと前の統合を取り消す。

### 非目的

- 棚卸しの数の保存、入庫の下書きの保存、設定の変更にも操作ログを書くこと。数の保存に書かないのは [35](../function-design/35-biz-stocktake-service.md) が決めている。消える記録の全種類の洗い出しは、[backlog](../backlog.md#restore-stock-baseline) の (2) の lane が持つ。
- 戻す前に、消える記録の種類や件数を見せること（同じ lane）。
- 今在る 3 つの記録（`supplier_rename`・`partner_merge`・`partner_merge_undo`）の形を変えること。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `999eee5b98889e3dd1f4b52534f4a1310298babe`。決めたことは [30](../function-design/30-biz-product-service.md) §4.7.8 に書いた。

| file | 変更 |
|---|---|
| `src-tauri/src/biz/product_service/supplier.rs` | `create_supplier`・`create_wholesaler`・`update_wholesaler`・`set_supplier_default_wholesaler` の 4 つで、書込みと操作ログを同じトランザクションに入れる。値が変わらなければ書かない |
| `src-tauri/src/biz/product_service/tests.rs` | T1〜T3 |
| `src-tauri/src/biz/inventory_service/drafts/tests.rs` | T4。あわせて、下の「在る試験の足場」の 1 行 |
| `src-tauri/src/biz/inventory_service/receiving.rs` | 試験の足場の 1 行だけ |
| `docs/function-design/90-traceability.md` | 試験の名から作り直す（生成） |

この計画と一緒に書いた文書: 30 の §4.7.2・§4.7.5〜§4.7.8、[43](../function-design/43-cmd-settings-log.md) §43.5.1 の種類の表の 4 行、backlog の (2) の候補の 1 か所、[受入台本](../acceptance-rehearsal.md)の頭の注（「操作の記録を残さない」の文を消した。9 章の手順は変わらない）。

変えない物: `system_repo::latest_partner_log`、`mnt::backup::last_operation_at`、`product_repo` の全部、`cmd/product_cmd.rs`、`src/`。

### 今の値の読み方

- **メーカーを足す**: `find_or_create_supplier` の返事では、新しく作ったかが分からない。先に `list_suppliers` で同じ名前を探し、在ればそれを返す。
- **問屋を結ぶ**: 今の問屋とメーカーの名は、`list_suppliers_with_usage` の行から読む。件数を数えずに今の問屋まで返す関数は在らず（`find_supplier_by_id` と `list_suppliers` は問屋を返さない）、新しい IO の関数は足さない。画面を開くときと同じ読取りが、1 回の保存に 1 回増える。計画の審査が合成の DB で同じ SQL を流すと、メーカー 100・商品 10,000・入庫 10,000 で 102 ms だった（Python の SQLite、5 回の中央値。店の PC では未実測）。問屋を結ぶのはまれなので、これで足りる。

### 在る試験の足場

次の 2 つの試験は、途中で店が締め日を直す場面を `product_service::update_wholesaler` で作り、その前後で操作ログの件数を比べる。4 つが操作ログを書くようになると、この足場の分で 1 件ずれて落ちる。

- `drafts/tests.rs` の `test_draft_req201_lost_reply_returns_the_first_result_and_enters_once`
- `receiving.rs` の `test_receiving_req201_refuses_unanswered_questions`

どちらも、見たいのは「確定の再送」と「断った入庫」が何も書かないことで、締め日の直し方ではない。だから足場の 1 行だけを、操作ログを書かない `product_repo::update_wholesaler` に替える。比べる値と確かめの文は 1 字も変えない。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1　`cargo slot test --lib test_partner` が全部 `ok`。T1〜T4 を含む。
- AC2　Test Plan の誤り M1〜M19 を 1 つずつ製品の code に入れると、AC1 の command で名指しの試験が `FAILED` になり、戻すと `ok` になる。
- AC3　`cargo slot test` が全部 `ok`。在る試験で変えたのは、上の足場の 2 行だけ。
- AC4　`git diff --name-only <起点> HEAD -- src src-tauri` が、Scope の Rust の 4 file だけ。main を取り込んだら、起点をその main の SHA に替える。
- AC5　`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`cargo slot run --bin generate_traceability -- --check`、`bash scripts/check-command-drift.sh`、`bash scripts/doc-consistency-check.sh` が exit 0。

## Design Readiness

- **引用する設計正本**: 30 §4.7.2・§4.7.4〜§4.7.8、20 の `latest_partner_log`、43 §43.5.1、71 §71.12 の手順 4、51 の UI-RST-D2、D-209。
- **設計成果物**: updated in this PR（30・43）。20・40・71・51 は動きが変わらないので足りる。packet にだけ在る判断は無い。

**統合 → 問屋を足す → 統合を取り消す**

`latest_partner_log` は、種類が `partner_merge` か `partner_merge_undo` の行だけを、ID の大きい順に 1 件読む。30 §4.7.5 の取り消しの 1 も「統合と取り消しを合わせていちばん新しい操作ログ」と決めている。

| 順 | 今 | 直した後 |
|---|---|---|
| 統合 → 問屋を足す → 取り消す | その統合を戻す | 同じ |
| 統合 → 消えた名前でメーカーを足す → 取り消す | 名前がもう使われていると断る | 同じ |
| 統合 → 取り消す → 問屋を足す → 取り消す | 取り消せる統合が無いと断る | 同じ |

足す 4 種類は別の名なので、この関数の code を変えずに今の動きのまま残る。改名（`supplier_rename`）が、もう同じ形で入っている。

**トランザクションの始め方**

ほかの 3 つは `&mut DbConnection` を受けて `transaction()` で始める。4 つは `&DbConnection` を受けている。`&mut` に替えると、試験の呼び出しが 6 file で 39 か所、型の検査で落ちる（起点の写しで替えて `cargo slot check --tests` で数えた）。その 6 file のうち 5 つは、画面をつなぐ 5 本の branch のどれかも触っている。そこで、受ける型を変えずに rusqlite の `unchecked_transaction()` で始める。違いは、トランザクションの中から呼ぶ誤りを、組み立ての時でなく流した時のエラーで知ることだけだ。失敗したときに戻る動きは同じ。

**呼び手と lock**

製品の code で 4 つを呼ぶのは、`cmd/product_cmd.rs` の同じ名の command だけ。どれも DB の Mutex を取ってから返すまで持つので、間に自動のバックアップやほかの書込みは入らない。商品の登録・まとめて登録・商品 CSV・入庫・復元の後の入れ直しは、メーカーや問屋の行を作らない（`rg -n 'INTO (suppliers|wholesalers)|find_or_create_supplier' src-tauri/src` の当たりは、試験・見本のデータ・`product_repo.rs` のほかに `supplier.rs` だけ）。画面をつなぐ 5 本の branch でも、Rust の呼び手は増えない（登録の画面が、メーカーを足す時に同じ command を 1 回送るだけ）。だから、1 回の操作で記録が二重になることも、取り込みで大量になることも無い。

**操作ログを種類で見る所**

| 所 | 足した 4 種類の扱い |
|---|---|
| `last_operation_at`（71 §71.12） | バックアップと復元だけを除くので、数える。これが目的 |
| `latest_partner_log`（20） | 見ない |
| 操作ログの一覧と種類の候補（43） | そのまま出る。今の画面は、どちらの command も呼んでいない |
| 復元の補完の照合（71 §71.7） | `backup_restore` だけを見る。変わらない |

**記録を書けなかったとき**: 今は変更だけが残る。直した後は変更も戻り、画面は改名や統合と同じに「もう一度保存」を出す。もう一度保存しても、記録は 1 行だけになる。

**採らなかった形**

| 形 | 採らない訳 |
|---|---|
| 記録を、変更を確定した後に書く | 書けないと、変更だけが残って「最後の記録」が動かない。直したい不具合がそのまま残る |
| 値が変わらなくても書く | 消える変更が無いのに時刻が進む。改名は、もう書かない形だ |
| `last_operation_at` が、メーカーと問屋の表の日時も読む | いつもの問屋を替えても `suppliers.updated_at` は動かない。消える記録の種類を後で並べる lane でも、操作ログが要る |

- **前提・制約と延期した design gap**: 新しい操作ログの時刻が、バックアップに在る「最後の記録」の時刻以下なら、「最後の記録」は進まない。操作ログの時刻は秒までなので、同じ秒の記録と、パソコンの時計を戻した場合がこれに当たる（今在る記録も同じ）。4 つのほかに操作ログを書かない保存は、非目的のとおり残る。
- **絶対保証の抜け道**: 「変更と記録はそろう」は、4 つの関数を通る書込みだけに言う。DB を直に書く見本のデータの道具は通らない。
- **実機の確かめ**: 要らない。変わるのは裏側の書込みだけで、2 つの時刻を並べて出す画面は `restore.test.ts` が見ている。Windows でしか見られない物が無い。
- **owner に聞くこと**: 無い。新しい文・問い・押す物を足さない。
- **判定**: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-SUP-D9 | 30 §4.7.8 | `supplier.rs` の 4 つ | T1・T2・T3 | 非対象 |
| SPEC-PRV-D6 | 30 §4.7.2 | `create_supplier`。同じ名前なら変えずに返す | T2、在る `test_create_supplier_req106_*`・`test_partner_req106_adding_a_known_name_keeps_its_wholesaler` | 非対象 |
| SPEC-SUP-D8・D-209 | 30 §4.7.6 | `set_supplier_default_wholesaler`。無い相手は `NotFound` | T1・T2、在る `test_partner_req107_default_wholesaler_is_one_or_none` | 非対象 |
| D-178 | 30 §4.7.7 | `create_wholesaler`・`update_wholesaler`。名前と境の検査は変えない | T1・T2、在る `test_wholesaler_req108_name_and_cutoff_validation` | 非対象 |
| SPEC-SUP-D4・D-209 | 30 §4.7.5、20 §2.8 | 変えない | T4、在る `test_partner_req107_undo_*` | 非対象 |
| MNT-01-D9、UI-RST-D2 | 71 §71.12、51 | 変えない。値だけが進む | T1、在る `test_last_operation_req901_d9_*` と `restore.test.ts` | 非対象 |
| 種類の表 | 43 §43.5.1 | 4 行を足した | 非対象（表を読む code は無い） | 非対象 |
| REQ-106・107・108 | `90-traceability.md` | 試験の名に付ける | `generate_traceability -- --check` | 非対象 |

除外: SPEC-SUP-D3（改名）は、もう同じ形で書いている。D-051 の、操作ログを同じトランザクションで書く群は、棚卸しなど BIZ ごとの決まりで、変えない。

## Test Plan

T1〜T3 は `biz/product_service/tests.rs`、T4 は `drafts/tests.rs`。T1 と T3 は、次の 9 通りを同じ表から流す。取引先の画面がふだん送る形（問屋なしでメーカーを足す、問屋の無いメーカーに初めて結ぶ、締め日を別の日に替える）を全部入れる。

- メーカーを足す: 問屋つき、問屋なし
- 問屋を足す
- 問屋を替える: 名前だけ、境を `12-20` から `12-31` へ、境を空に
- メーカーの問屋を替える: 別の問屋へ、直接へ、問屋の無いメーカーに初めて結ぶ

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-SUP-D9、MNT-01-D9 | 記録が無い。種類・見出し・前後の値が違う。「最後の記録」が動かない | unit | T1 `test_partner_write_logs_once_with_before_and_after_req106_req107_req108`: 1 回で 1 行だけ増え、種類・`summary`・`detail_json` の全部が決めた値と同じ。保存した行の名と、問屋か境も、決めた値と同じ。`last_operation_at` が None から値に変わる | M1〜M4・M9〜M11・M16〜M19 |
| SPEC-SUP-D9 | 変わっていないのに記録が増える。断ったのに何かが残る | unit | T2 `test_partner_write_without_change_logs_nothing_req106_req107_req108`: もう在る名前でメーカーを足す、同じ名前と境で保存、同じ問屋を選ぶ、断る 6 通り。3 つの表の中身が前と同じ | M12〜M14 |
| SPEC-SUP-D9 | 記録に失敗したのに、変更が残る | unit | T3 `test_partner_write_rolls_back_when_the_log_fails_req106_req107_req108`: 操作ログの INSERT を trigger で失敗させる。`DatabaseError` になり、3 つの表の中身が前と同じ | M5〜M8 |
| SPEC-SUP-D4、D-209 | 統合を取り消せない。もっと前の統合を戻す | integration | T4 `test_partner_req107_undo_skips_other_partner_logs`: 2 回統合し、4 つを全部してから取り消すと、2 回目の統合だけが戻る。もう一度取り消すと断る | M15 |

1 つずつ入れる誤り: M1〜M4 `create_supplier`・`create_wholesaler`・`update_wholesaler`・`set_supplier_default_wholesaler` の順に、操作ログを書かない。M5〜M8 同じ順に、変更を確定した後で操作ログを書く。M9 問屋の名の前と後を逆に残す。M10 境の前に、後の値を残す。M11 結んだ問屋の前に、後の値を残す。M12 同じ名前と境でも書く。M13 同じ問屋でも書く。M14 もう在る名前のメーカーでも書く。M15 `latest_partner_log` が、ほかの種類の記録も見る。M16 `last_operation_at` が `wholesaler_update` を除く。M17 問屋なしでメーカーを足したときだけ、書かない。M18 問屋の無いメーカーに初めて結んだときだけ、書かない。M19 名前を変えず、境を別の日に替えたときだけ、書かない。

状態の移り変わり: 足す・替える・変わらない・断る・記録に失敗、と、統合の後・取り消しの後。どれも 1 回の要求の中で終わり、途中の状態は残らない。

### 試しの結果

起点の写しに、この形を作って確かめた（commit していない）。

- 試験の表を 9 通りにした後は、`cargo slot test --lib` が 1068 件とも `ok`。integration の試験は、表が 6 通りの時に全部 `ok` で、その後は流していない。足場の 2 行を替える前は、上に挙げた 2 つの試験だけが落ちた。
- 誤り M1〜M19 は、どれも表の試験が `FAILED` になった（`cargo slot test --lib test_partner`）。
- 表が 6 通りの時に、商品 CSV をつなぐ branch（`85e46e43`）の上に同じ形を当てても、`cargo slot test --lib` は全部 `ok`。
- `supplier.rs` の増えた行は 76（`git diff --numstat`）。fmt と clippy は exit 0。`generate_traceability` は流していない。
