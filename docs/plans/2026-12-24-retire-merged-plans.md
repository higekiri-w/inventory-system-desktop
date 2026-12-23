# Plan Packet: merge 済みの計画を tree から消せるようにする

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason:
`scripts/pr-gate.py`・`scripts/ci/classify-changes.sh`・`scripts/check-workflow-git.sh` は helper の `PROTECTED_PATH` に入る。だから packet なしの道では通れず、Final Review は 2 本になる。

## Goal

Goal Invariant:

### 最小完了条件

- merge 済みの計画（PR の base の tree に在る `docs/plans/` の dated packet）を、移し先を作らずに消す PR が、helper の `status`・`ready`・`merge` を通る。

### 失敗定義

- まだ merge していない計画を足す PR が、`--packet` なしで通る。または、計画を 2 本足す PR が通る。
- 計画の固定（PK5・`plan_drift`）、計画の承認の前の実装を止める検査、保護の範囲の検査のどれかが、今より緩くなる。

### 非目的

- 計画を実際に消すこと。この PR の後の別の PR で行う（下の「計画を消す PR」）。
- `.codex/bin/` の wrapper の見直し。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

終わった計画は tree から消し、branch にだけ残す（D-199、repo 外の回答台帳 TD-1754・1755）。ところが helper は、`docs/plans/` から計画が出るときに `docs/archive/plans/` への移動を求める。その folder はもう無いので、この決まりを消す。

1. **helper**（`scripts/pr-gate.py` の `Gate.requirements`）
   - 移し先を確かめる所と、そのために集めている `leaving`・`moves`・`removed`・`written` を消す。packet ありの道の条件は `active == {--packet の計画}` にする。packet なしの道の `not active` は変えない。
   - 計画を消す PR は、packet なしの道で通す。文書だけの変更で、計画を固定する相手が無いからだ。packet ありの道でも、merge 済みの計画を一緒に消せるようになる。
   - これで緩むのは、merge 済みの計画を消す・移すことだけだ。GitHub の PR の差分で `removed` と rename の旧い名になる path は、必ず base に在る。だから、まだ merge していない計画がこの形で差分に出ることは無い。rename の新しい名は今までどおり active に数える。
   - 採らなかった案: packet ありの道にだけ「ほかの計画を外さない」を残す。review の要らない R0 で消せる物を、review が 2 本ある R3 で止めても、守る物が無い。
2. **helper と検査の comment**: `scripts/pr-gate.py` の `src/routeTree.gen.ts is untracked` と `merged or archived packets`、`scripts/check-workflow-git.sh` の「archive への移動は受ける」を、今の形に直す。
3. **classifier**（`scripts/ci/classify-changes.sh`）
   - `src/routeTree.gen.ts` を外す。この file を作る道具は #434 で無くなった（D-200）。
   - `src-tauri/capabilities/default.json` を frontend の行から外す。この行は、画面の試験 T10 がこの file を直に読むために #359 で足した。T10 は #434 で消え、`src/` に読む所は無い（`git grep -n capabilities -- src` が 0 件）。この file は `src-tauri/*` に当たるので、Rust の検査は今までどおり走る。
4. **試験**（書き直す理由は、契約が D-199 で変わったこと）
   - `scripts/tests/pr-gate.test.py` の `PacketScope`: archive へ移す形を求める 5 本（`test_r0_closeout_archive_move_passes`・`test_r0_closeout_reported_as_remove_and_add_passes`・`test_r0_packet_deletion_without_archive_rejected`・`test_r0_removal_with_preexisting_archive_rejected`・`test_r0_archive_move_without_phase_archive_passes`）と `test_archive_move_reads_no_archive_contents`・`test_r2_archiving_other_lane_packet_rejected`・`test_rename_inside_plans_counts_both_paths` を、下の Test Plan の 2 本に置き換える。ほかの試験は消さない。
   - 同じ file の `test_marker_scan_reads_only_defined_files` は、rename の例の path だけを替える。
   - `scripts/tests/workflow-git-checks.test.sh` の AR5 は、移動を `git rm` に替える。
   - `scripts/tests/classify-changes.test.sh` は、`default.json` が frontend を選ばないことを確かめる形にし、T10 のための改名と削除の試験を消す。
5. **文書**
   - `docs/agent-guidance/merge-evidence.md`: 「Helperの境界」の archive へ移す文を「merge 済みの packet は、どちらの道でも消してよい（D-199）」に置き換える。分類の表から `docs/archive/**` と T10 の文を消す。
   - `docs/decision-log.md` の D-199: Decision に計画の分の branch 名と、D-145 の AR1（archive へ移すときだけ受ける）をここで終えることを足す。Compatibility の「変えない」の文は、この PR で変わったことに置き換える。新しい D は足さない。
   - `docs/DEV_WORKFLOW.md`: Artifact Map の Plan Packet の行と、merge の後の行にある「archive へ移さない」を、「merge の後は消してよい（D-199）」に置き換える。
   - `docs/backlog.md`: 「packet の archive への移送で archive 側の中身を照合しない」の項を消す。移送そのものが無くなる。

この PR に入れない物:

- `scripts/doc-consistency-check.sh` の `docs/archive/` を飛ばす所と、その試験。旧レジを消す PR が同じ file を大きく直しているので、その後に別の PR で消す。
- `scripts/pr-gate.py` の `ROUTES`・`ROUTE_IGNORE`。`src/routes/` は #434 で無くなったが、L3 の結果を使い回す条件の一部なので、消すなら条件ごと見直す。
- `src-tauri/dev-tools/src/bin/generate_traceability.rs` と `src-tauri/tests/import_internal_contract_test.rs` にある `src/routeTree.gen.ts`。後の file は旧レジを消す PR も直す。

### 計画を消す PR

- **道**: 文書だけなら R1 で出せる。79 件の削除と、link を直す文書の path を今の classifier に渡すと、`workflow=false`・`unknown=false` になる。
- **順**: この PR と、旧レジを消す PR が main に入った後に出す。helper は base の版で動くので、この PR より先には通らない。旧レジの PR が先に入ると、直す link も減る。79 件をただ消すと、`bash scripts/doc-consistency-check.sh` は link 切れの ERROR を出す。main（`68a6560c`）では 64 件、旧レジの branch（`256d55cd`）では 13 件だった。link を直さずに消すことは、この検査が止める。
- **先に移す文**: 2 件ある。`2026-12-23-ui-port.md` の「つなぐ段」は、まだ始めていない作業の正本なので backlog へ移す。`2026-12-08-instore-code-design.md` は、backlog の店内コード④が頼る試験の条件を 1 文で移す。ほかは link を外すか、出所を PR 番号に替えれば足りる。
- **残す branch**: 消す直前の main に `keep/old-plans` を立てる。`keep/old-register` は旧レジを消す前の版を指しているので、進めない。push は Coordinator が行う。
- その時に merge 済みの計画は全部が対象になる。この packet と旧レジの packet も、merge の後なら入る。

## Acceptance Criteria

- AC1: merge 済みの計画だけを消す R0 の PR が、fake の GitHub の上で `status`（blocker なし）・`ready`・`merge` を通る。packet ありの道でも、merge 済みの計画の削除を理由に止まらない。
- AC2: 計画を消す差分に、新しい計画の追加か rename が混ざると、packet なしの道は `R2+ active packet requires --packet`、違う `--packet` は `PR diff must touch exactly the --packet active packet` で止まる。計画を 2 本足す PR も、今までどおり止まる。
- AC3: `bash scripts/tests/run-workflow-tests.sh` が exit 0。
- AC4: classifier に `src-tauri/capabilities/default.json` だけを渡すと、`rust=true`・`frontend=false`・`unknown=false` になる。
- AC5: `git grep -nE 'docs/archive/plans|routeTree' -- scripts/pr-gate.py scripts/ci scripts/check-workflow-git.sh scripts/tests/pr-gate.test.py scripts/tests/workflow-git-checks.test.sh docs/agent-guidance docs/DEV_WORKFLOW.md docs/backlog.md` が 0 件。`git grep -n T10 -- docs/agent-guidance scripts/ci scripts/tests/classify-changes.test.sh` も 0 件。
- AC6: `bash scripts/doc-consistency-check.sh` が ERROR なし。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-199・D-145 (5)・D-200、`docs/agent-guidance/merge-evidence.md` の「Helperの境界」と分類の表。
- 必要な設計成果物: updated in this PR（D-199 と merge-evidence）。
- plan にしかない durable な判断の昇格先: 残す branch の名と、どちらの道でも消せることは D-199。
- 前提・制約と延期した design gap: 上の「この PR に入れない物」。
- 絶対保証の例外と抜け道: 計画が今も頼られているかを、helper は見ない。Markdown の link は doc check が止めるが、code の注記や link でない文が計画の名を挙げていても止まらない。計画を消す PR の review で、上の「先に移す文」を確かめる。
- 判定: ready。Scope の 1〜4 は手元の copy で試し、下の結果を得た。5 の文書は、消す行だけを試した。

試した結果（main `68a6560c` からの copy）:

- `ls docs/plans | wc -l` は 79。
- helper・classifier・試験を直した copy で `bash scripts/tests/run-workflow-tests.sh` は exit 0（文書はまだ直していない）。
- 79 件を消した copy では、`bash scripts/ci/check-doc-trace.sh` が exit 0（traceability は ERROR 0・WARN 0）。`run-workflow-tests.sh` は、実の文書の link 切れを見る `doc-consistency-plan-packet.test.sh` だけが落ちた。ほかの試験は通った。link を直した後にこれが通ることは `未実測`。
- 旧レジの branch（`256d55cd`）と `git merge-tree --write-tree` で合わせると、衝突は無かった。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-199 | decision-log D-199 | 1・5 | `test_merged_packet_deletion_passes`、AR5 | 計画の削除そのものは後の PR |
| D-145 (5) active な packet | merge-evidence「Helperの境界」 | 1（`added_packets` は変えない） | `test_deletion_does_not_hide_active_packet`、`test_two_active_packets_in_diff_rejected`、`test_r0_edit_of_active_packet_rejected` | なし |
| D-145 AR1 archive への移動 | merge-evidence「Helperの境界」 | 1・4（消す） | `test_merged_packet_deletion_passes` | なし |
| D-145 AR5 merge 済みの Workflow State | `check-workflow-git.sh` の検査内容 | 2（comment だけ） | `workflow-git-checks.test.sh` | 書換えを止める検査は変えない |
| D-039 PK5・D-145 (3) H2 | DEV_WORKFLOW「計画の固定」 | 変えない | `workflow-git-checks.test.sh` | 非対象 |
| D-185・D-186 保護の範囲 | merge-evidence「Helperの境界」 | 変えない | `Protected` の試験 | 非対象 |
| MG-D4 変更の分類 | merge-evidence の分類の表 | 3・5 | `classify-changes.test.sh` | なし |
| MG-D13 生成物 | merge-evidence | 2（comment だけ。`GENERATED` は変えない） | `pr-gate.test.py` | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-199 | merge 済みの計画を消せない | CLI（fake gh） | `test_merged_packet_deletion_passes` | 移し先を求める決まりを戻す（copy で red を確かめた） |
| D-145 (5) | 削除に紛れた新しい計画が packet なしで通る | CLI（fake gh） | `test_deletion_does_not_hide_active_packet` | `require(not active, …)` を外す（copy で red） |
| D-145 (5) | 計画を 2 本足す PR が通る | CLI（fake gh） | `test_two_active_packets_in_diff_rejected`・`test_diff_across_pages_rejected`（今ある物） | `==` を「含む」に緩める（copy で red） |
| AR5 | 計画の削除を git の検査が止める | shell | `workflow-git-checks.test.sh` の AR5 | 無くなった merge 済みの packet を ERROR にする |
| MG-D4 | 無い試験のために frontend を選ぶ | shell | `classify-changes.test.sh` | frontend の行に `default.json` を戻す（copy で red） |
