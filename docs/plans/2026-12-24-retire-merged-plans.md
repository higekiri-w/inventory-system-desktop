# Plan Packet: merge 済みの計画を tree から消せるようにする

## Workflow State

- Risk: R3
- Plan Commit: 8ccd34c9a31fa63d931e38f28df5074fc7be2cfe
- Amendments: none

## Risk

Risk: R3

Reason:
`scripts/pr-gate.py` と `scripts/check-workflow-git.sh` は helper の `PROTECTED_PATH` に入る。だから packet なしの道では通れず、Final Review は 2 本になる。

## Goal

Goal Invariant:

### 最小完了条件

- merge 済みの計画（PR の差分の起点の tree に在る `docs/plans/` の dated packet）を、移し先を作らずに消す PR が、helper の `status`・`ready`・`merge` を通る。

### 失敗定義

- まだ merge していない計画を足す PR が、`--packet` なしで通る。または、計画を 2 本足す PR が通る。
- 計画の固定（PK5・`plan_drift`）、計画の承認の前の実装を止める検査、保護の範囲の検査のどれかが、今より緩くなる。

### 非目的

- 計画を実際に消すこと。この PR の後の別の PR で行う（下の「計画を消す PR」）。
- `.codex/bin/` の wrapper の見直し。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

終わった計画は tree から消し、branch にだけ残す（D-199、repo 外の回答台帳 TD-1754・1755）。ところが D-199 は merge 済みの計画をその時の対象から外していて、helper は、`docs/plans/` から計画が出るときに `docs/archive/plans/` への移動を求める。その folder はもう無いので、この決まりを消す。decision-log には D を 1 つ足す。番号は merge の時の次の空き番号（見込みは D-202）で、この packet では「新しい D」と書く。

1. **helper**（`scripts/pr-gate.py` の `Gate.requirements`）
   - 移し先を確かめる所と、そのために集めている `leaving`・`moves`・`removed`・`written` を消す。packet ありの道の条件は `active == {--packet の計画}` にする。packet なしの道の `not active` は変えない。
   - `paths` を作る所で、`renamed` の `previous_filename` を必須にする。欠けていれば、今と同じ exit 2 で止まる。今は `moves` を作る所が止めているので、ここを足さずに `moves` を消すと、保護の path を別の名に変えた PR が、旧い名を見ないまま通る。
   - 計画を消す PR は、packet なしの道で通す。文書だけの変更で、計画を固定する相手が無いからだ。packet ありの道でも、merge 済みの計画を一緒に消せるようになる。
   - これで緩むのは、merge 済みの計画を消す・移すことだけだ。GitHub の PR の差分で `removed` と rename の旧い名になる path は、差分の起点（merge-base）の tree に在る。だから、まだ merge していない計画がこの形で差分に出ることは無い。rename の新しい名は今までどおり active に数える。
   - 採らなかった案: packet ありの道にだけ「ほかの計画を外さない」を残す。同じ計画は review の要らない R0 で消せるので、review が 2 本ある R3 で止めても、消えることは防げない。
2. **comment**: `scripts/pr-gate.py` の `merged or archived packets` と、`scripts/check-workflow-git.sh` の「archive への移動は受ける」を、今の形に直す。
3. **試験**（書き直す理由は、契約が新しい D で変わること）
   - `scripts/tests/pr-gate.test.py` の `PacketScope`: 次の 8 本を、下の Test Plan の 3 本に置き換える。ほかの試験は消さない。
     - archive へ移す形を求める物: `test_r0_closeout_archive_move_passes`・`test_r0_closeout_reported_as_remove_and_add_passes`・`test_r0_packet_deletion_without_archive_rejected`・`test_r0_removal_with_preexisting_archive_rejected`・`test_r0_archive_move_without_phase_archive_passes`・`test_archive_move_reads_no_archive_contents`
     - 旧い名も数える物: `test_r2_archiving_other_lane_packet_rejected`・`test_rename_inside_plans_counts_both_paths`
   - 同じ file の `test_marker_scan_reads_only_defined_files` は、rename の例の path だけを替える。
   - `scripts/tests/workflow-git-checks.test.sh` の AR5 は、移動を `git rm` に替える。
4. **文書**
   - `docs/agent-guidance/merge-evidence.md`
     - 「Helperの境界」: archive へ移す文を「merge 済みの packet は、どちらの道でも消してよい（新しい D の番号）」に置き換える。同じ段落の「差分が他の packet を `docs/plans/` から外さないことを確かめる」と「触るpacketは差分の`filename`と`previous_filename`で決め」は消し、`renamed` に旧い名が無ければ exit 2 になることを書く。
     - 「Actions停止時」の「packet は `docs/plans/` に残り」は、merge 済みの packet は後の PR で消してよい、という文に替える。
     - 分類の表から `docs/archive/**` を消す。
   - `docs/decision-log.md`
     - 新しい D を足す。中身は 3 つだけ。(1) merge 済みの計画は、移し先を作らずに消してよい。(2) 消した計画は branch `keep/old-plans` に残し、計画を消す PR の直前の main に立てる。(3) `docs/plans/` を離れる packet を archive へ移す決まり（D-097）は、ここで終える。
     - D-199 と D-097 には、「Superseded in part by: 新しい D」の行だけを足す。main に入った決定の本文は書き換えない（D-126）。
   - `docs/DEV_WORKFLOW.md`: Artifact Map の Plan Packet の行の「archive へ移さない」を、「merge の後は、後の PR で消してよい（新しい D の番号）」に置き換える。merge の後の行からは「packet を archive へ移さず」を消す。
   - `docs/backlog.md`: 「packet の archive への移送で archive 側の中身を照合しない」の項を消す。移送そのものが無くなる。

この PR に入れない物:

- `scripts/ci/classify-changes.sh` の `src-tauri/capabilities/default.json` の行と、merge-evidence の T10 の文。計画を消すのには要らない。読んでいた画面の試験は #434 で消えたが、× で閉じるときの守りを新しい画面に入れると、また要るかもしれない。
- 同じ file の `src/routeTree.gen.ts`。`scripts/pr-gate.py` の comment、`src-tauri/dev-tools/src/bin/generate_traceability.rs`、`src-tauri/tests/import_internal_contract_test.rs` にも同じ名が残るので、後でまとめて消す。
- `scripts/doc-consistency-check.sh` の `docs/archive/` を飛ばす所と、その試験。旧レジを消す PR が同じ file を大きく直しているので、その後に別の PR で消す。
- `scripts/pr-gate.py` の `ROUTES`・`ROUTE_IGNORE`。`src/routes/` は #434 で無くなったが、L3 の結果を使い回す条件の一部なので、消すなら条件ごと見直す。

### 計画を消す PR

- **道**: 文書だけなら R1 で出せる。79 件の削除と、link を直す文書の path を今の classifier に渡すと、`workflow=false`・`unknown=false` になる。
- **順**: この PR と、旧レジを消す PR が main に入った後に出す。helper は base の版で動くので、この PR より先には通らない。旧レジの PR が先に入ると、直す link も減る。79 件をただ消すと、`bash scripts/doc-consistency-check.sh` は link 切れの ERROR を出す。main（`68a6560c`）では 64 件、旧レジの branch（`256d55cd`）では 13 件だった。link を直さずに消すことは、この検査が止める。
- **消す前の確かめ**: R1 には review が無い。だから、消す PR を作る担当が、消す計画の全部について、まだ始めていない作業と、まだ決めていないことが計画の中だけに残っていないかを確かめる。残っていれば先に正本へ移し、確かめた結果を PR の本文に書く。
- **残す branch**: 消す直前の main に `keep/old-plans` を立てる。`keep/old-register` は旧レジを消す前の版を指しているので、進めない。push は Coordinator が行う。
- その時に merge 済みの計画は全部が対象になる。この packet と旧レジの packet も、merge の後なら入る。

先に移すと今分かっている物は、次の表のとおり。これで全部とは限らない。移す先はどれも `docs/backlog.md` にある。

| 計画 | 移す物 | 移す先の項 |
|---|---|---|
| `2026-12-23-ui-port.md` | 「つなぐ段」の決まりと順の表。「アプリの殻」の表（無くなった守りを、どの PR で入れ直すか） | 「画面をつなぐ（v1.0 の前）」 |
| 同じ計画の「見本の版を店に入れない仕組み」 | 「データは見本で、保存されません」の印は、つなぐ段の 1 本目で外す。配布の build の止めは、最後の組をつなぐ PR まで残す。D-200 の Revisit は両方を最後に外すと読めるが、本文は書き換えず（D-126）、1 本目の行に書く | 同上 |
| `2026-12-23-stocktake-zero-guard.md` | 数の保存の応答を失った後に「0 にする」と、確認の窓の件数より 0 にした件数が少ないことがある。この見せ方を、新しい棚卸しの画面の計画で決める | 同上（棚卸しの行） |
| `2026-12-08-instore-code-design.md` | ④の試験の失敗の条件 2 つ。(1) 取消の後の選び直しを省いている。(2) 新規案内・登録・売上を残さない取消・再読時の単価の確認・再取消の後に開いた取引が無いことの、どれかを欠いたまま流れ 3 へ進む | 「店内コード（D-188）」の④の文。Test Plan への link と置き換える |
| `2026-12-10-instore-code-products-csv.md` | まだ決めていないこと（TD-1424）。CSV の訂正で別の番号が付き、二重に登録しうることをどこで知らせるか。番号が重なる 2 行のうち、前から登録のある側に何と出すか。復元の後の登録し直しで何を見せ、済んだ項目をどう外すか | 「店内コード（D-188）」の①の文。元の節（「L3 で見て決める観点」）は `keep/old-plans` の path で引き、前の画面の文言は写さない |

## Acceptance Criteria

- AC1: merge 済みの計画だけを消す R0 の PR が、fake の GitHub の上で `status`（blocker なし）・`ready`・`merge` を通る。packet ありの道では、自分の計画の追加と別の計画の削除が一緒にあっても、正しい `--packet` なら `workflow record missing`（review 待ち）まで進む。
- AC2: 計画を消す差分に、新しい計画の追加か、日付つきの名への rename が混ざると、packet なしの道は `R2+ active packet requires --packet`、違う `--packet` は `PR diff must touch exactly the --packet active packet` で止まる。計画を 2 本足す PR も、今までどおり止まる。
- AC3: `renamed` に `previous_filename` が無い応答では、`status`・`ready`・`merge` がどれも exit 2 で止まる。
- AC4: `bash scripts/tests/run-workflow-tests.sh` が exit 0。
- AC5: 次の 2 つの `git grep` が何も出さず、exit 1 になる。
  - `git grep -nE 'docs/archive/|archive へ(移さ|の移)' -- scripts/pr-gate.py scripts/check-workflow-git.sh scripts/tests/pr-gate.test.py scripts/tests/workflow-git-checks.test.sh docs/agent-guidance docs/DEV_WORKFLOW.md docs/backlog.md`
  - ``git grep -nE '他の packet を `docs/plans/` から外さない|`previous_filename`で決め|`docs/plans/` に残り' -- docs/agent-guidance``
- AC6: `git diff --numstat "$(git merge-base origin/main HEAD)" -- docs/decision-log.md` の 2 つ目の数（消した行）が 0。古い決定の本文に残る `docs/archive/` の語は直さず、AC5 も decision-log を見ない。
- AC7: `bash scripts/doc-consistency-check.sh` が ERROR なし。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-199・D-097・D-126・D-145 (5)、`docs/agent-guidance/merge-evidence.md` の「Helperの境界」。
- 必要な設計成果物: updated in this PR（新しい D と merge-evidence）。
- plan にしかない durable な判断の昇格先: 残す branch の名と、移し先なしで消せることは新しい D。どちらの道でも消せることは merge-evidence。
- 前提・制約と延期した design gap: 上の「この PR に入れない物」。
- 絶対保証の例外と抜け道: 計画が今も頼られているかを、helper は見ない。Markdown の link は doc check が止めるが、code の注記や link でない文が計画の名を挙げていても止まらない。だから「消す前の確かめ」を人が行う。
- 判定: ready。Scope の全部を手元の copy で試し、下の結果を得た。

試した結果（main `68a6560c` からの copy）:

- `ls docs/plans | wc -l` は 79。
- Scope の 1〜4 を入れた copy で、`bash scripts/tests/run-workflow-tests.sh` は exit 0、`bash scripts/doc-consistency-check.sh` は ERROR なし、AC5 の検索は 2 つとも 0 件。
- 79 件を消した copy では、`bash scripts/ci/check-doc-trace.sh` が exit 0（traceability は ERROR 0・WARN 0）。`run-workflow-tests.sh` は、実の文書の link 切れを見る `doc-consistency-plan-packet.test.sh` だけが落ちた。ほかの試験は通った。link を直した後にこれが通ることは `未実測`。
- Scope の 1〜4 を入れた copy を、旧レジの branch（`256d55cd`）と `git merge-tree --write-tree` で合わせると、衝突は `docs/decision-log.md` の末尾の 1 か所だけだった。どちらも末尾に D を足すためで、`git merge-file --union` で両方の D がそのまま残る。後から入る側が、番号を確かめて合わせる。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| 新しい D（D-199 の一部を置き換える） | decision-log の新しい D | 1・4 | `test_merged_packet_deletion_passes`、AR5 | 計画の削除そのものは後の PR |
| D-145 (5) active な packet | merge-evidence「Helperの境界」 | 1（`added_packets` は変えない） | `test_deletion_does_not_hide_active_packet`、`test_two_active_packets_in_diff_rejected`、`test_r0_edit_of_active_packet_rejected` | なし |
| D-097 離れる packet の移し先 | decision-log D-097（Superseded の行だけ足す）、merge-evidence「Helperの境界」 | 1・3・4（消す） | `test_merged_packet_deletion_passes` | D-097 のほかの決まりは変えない |
| D-145 AR5 merge 済みの Workflow State | `check-workflow-git.sh` の検査内容 | 2（comment だけ） | `workflow-git-checks.test.sh` | 書換えを止める検査は変えない |
| D-039 PK5・D-145 (3) H2 | DEV_WORKFLOW「計画の固定」 | 変えない | `workflow-git-checks.test.sh` | 非対象 |
| D-185・D-186 保護の範囲 | merge-evidence「Helperの境界」 | 1（rename の旧い名を必須にして保つ） | `test_rename_without_old_name_is_input_error`、`Protected` の試験 | なし |

## Test Plan

右端の誤りは、copy に 1 つずつ入れて red になることを確かめた。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 新しい D | merge 済みの計画を、どちらかの道で消せない | CLI（fake gh） | `test_merged_packet_deletion_passes`。packet なしは削除 2 件で `merge` まで。packet ありは、自分の計画の追加と別の計画の削除、追加と `docs/plans/` の外への rename、別の計画から自分の計画への rename の 3 通り | 移し先を求める決まりを戻す。packet ありの道だけ、別の計画の削除か rename の旧い名を拒む |
| D-145 (5) | 削除に紛れた新しい計画が packet なしで通る | CLI（fake gh） | `test_deletion_does_not_hide_active_packet`。削除に、計画の追加と、日付つきの名どうしの rename を混ぜる | `require(not active, …)` を外す。rename の新しい名を active に数えない |
| D-145 (5) | 計画を 2 本足す PR が通る | CLI（fake gh） | `test_two_active_packets_in_diff_rejected`・`test_diff_across_pages_rejected`（今ある物） | `==` を「含む」に緩める |
| D-185・D-186 | 旧い名の無い rename が、保護の検査を抜ける | CLI（fake gh） | `test_rename_without_old_name_is_input_error`。`scripts/pr-gate.py` の rename を、旧い名ありでは保護の path として拒み、無しでは 3 つの操作とも exit 2 | 旧い名が無ければ新しい名で代える形に戻す |
| AR5 | 計画の削除を git の検査が止める | shell | `workflow-git-checks.test.sh` の AR5 | 無くなった merge 済みの packet を ERROR にする |
