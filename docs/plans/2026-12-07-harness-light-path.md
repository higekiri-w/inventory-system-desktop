# Plan Packet: ハーネスの文書を review なしで直せる道にし、review の終わり方と closure の本数を改める

起票: 2026-12-07（起点 `e457e461`、origin/main）。出所は手続きの監査（repo 外の調べ、2026-12-06〜07: 実績の集め・外の調べ・Fable と Codex Astra の別々の監査・反対側の証拠の集め）と owner の決定（repo 外の回答台帳 TD-1093・TD-1108〜TD-1112）。decision-log の番号は D-185（予約）。

この lane は、規則の文書を変える最後の R3 として、軽い道を作るのに要る最小だけを入れる。重複の統合（同じ規則が 2〜7 か所に書かれている 7 種）・手元の checklist の絞り込み・規則の地図の残りの行は、この lane が作る軽い道で後から進める（Scope の Non-scope）。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
merge の関門（gate）の変更で、helper（`scripts/pr-gate.py`）の packet なしの道の条件・Final Review の本数・closure の本数・承認の委任の範囲を変える（DEV_WORKFLOW の Risk Tiers の R3「merge の関門の変更」）。破壊的なデータの lifecycle・店のデータ・secret には触れないので R4 ではない。

## Goal

Goal Invariant:

### 最小完了条件

- 境界の節（下の「保護の節」）に触れないハーネスの文書の変更は、R1（目視: 不要）の packet なしの道で、review なしに merge まで進められる。Ready と merge は Coordinator が常設の委任で行い、次の owner への返答と handoff で報告する。
- 検査の code（helper・doc-check・CI の script と workflow）の変更は、R2（差分の review 1 本）で進められる。その review の発注は「境界を緩めていないか」を必ず問う。
- 保護の節・保護の path に触れる変更は、今のとおり R3 の packet でしか進められない。packet なしの道でそれに触れると helper が止める。
- review は 1 つの終わり方の規則で終わる。round の天井・Findings Freeze・「P1/P2 = 0 まで差し戻す」を置き換え、2 回目以降は受けた指摘が直ったかとその直しの響く先だけを見る。
- closure は、製品の lane で Codex の 1 本にし、R4 とデータの安全（migration・restore・backup・削除）の lane は 2 本のままにする。
- 規則の地図が repo に 1 枚だけあり、新しい規則・教訓の扱い（地図に無い → 文で 1 か所 / 文だけで 2 回目 → 検査へ / 検査が既にある → その検査を直す）を最初の行に持つ。
- 評価の数と時期が decision-log の D-185 の Revisit にあり、後で同じ数え方で比べられる。

### 失敗定義

- 保護の節・保護の path を、packet なしの道（R0〜R2）で書き換えて merge できる。
- review なし・Coordinator の委任で、製品の code・DB・依存・migration・未知の path に触れる変更を merge できる。
- 終わり方の規則が、受けた P1/P2 が直っていない版や、裁定していない P1/P2 が残る版を合格にできる。
- R4・データの安全の lane の closure が 1 本になる。
- 規則の地図が 2 枚以上になる、または地図の外に「規則の一覧」を新しく作る指示が残る。

### 非目的

- 重複の統合・手元の checklist の絞り込み・規則の地図の全行（軽い道で後から）。
- 初回の独立 review の本数（計画の review 2 本・Final 2 本）、別 vendor の reviewer、独立性の中身、Plan Commit の固定、Gated Amendment、古い証拠の拒否、fail-closed、L3、Safety、npm 供給網ガードの中身（監査の 2 本がそろって「そのまま」とした）。
- Windows observe の扱い（監査の 2 本で分かれた。別に決める）。
- AC の書き方（判定の手順の本文を AC に置かない案。監査の 2 本で分かれた。別に決める）。

## Scope

- S1 Risk の意味（`docs/DEV_WORKFLOW.md` の Risk Tiers・Risk ごとの最小の流れ・R2 の行き先の段落）: R1 に「ハーネスの文書の変更（保護の節を除く）」を足す。R2 に「検査の code の変更」を足し、その差分の review の発注に「境界を緩めていないか（保護の節・保護の path の外で、止める条件を外す・弱める・迂回できる変更でないか）」を必ず入れると書く。R2 の行き先の段落の「`workflow=true` は R2 にできない」を、保護の節・保護の path・migration・依存・未知の path だけを R3 へ送る文に置き換える。ハーネスの文書 = classifier が `workflow=true` を出す path のうち、`set_full_areas` の側（code の path）でないもの。検査の code = `set_full_areas` の側のうち保護の path でないもの。
- S2 保護の節と保護の path（`scripts/pr-gate.py`、1 か所に定義）: 保護の節 = `AGENTS.md` の `## Decision and Approval Boundaries`・`## Safety`・`## npm 供給網ガード（D-030）`、`docs/DEV_WORKFLOW.md` の `## Workflow State`、`scripts/pr-gate.py` の中の保護の定義そのもの（印の comment で囲んだ範囲）。保護の path = `.github/merge-gate-ruleset.json`（server の保護）、`.claude/settings.json`（tool 権限・sandbox）、`.codex/bin/*`（safe wrapper）。packet なしの道で、base と head の間で保護の節の本文（見出しから次の同じ深さの見出しまで）が違う・保護の節の見出しが消えた・保護の path が変わった、のどれかなら、R3 の packet で起票するよう止める。packet の道（R3/R4）は今のまま。
- S3 helper の packet なしの道（`scripts/pr-gate.py` の `requirements`）: R2 で `workflow=true`（`rust=true` を伴う検査の code を含む）を受ける。R0/R1 で `set_full_areas` の側の path があれば今のとおり止める（検査の code は R2）。R2 の Final Review Minimum は `workflow=true` でも 1（今の `double = R4 or workflow=true` を packet の道だけに当てる）。migration・依存・`unknown=true` の停止は今のまま。
- S4 委任（`AGENTS.md` の Decision and Approval Boundaries の委任の項目）: ハーネスの文書だけを変え、保護の節に触れない R1（目視: 不要）を、今の「lane の外の R0（目視: 不要、規則の文書に触れない）」と同じ常設の委任に入れる。Coordinator が PR を作り、hosted の `Merge gate` が通れば helper の `ready`・`merge` まで進め、次の owner への返答と handoff で報告する（溜めない。main へ直接 push しない、main の保護を外さない）。検査の code の R2 は今のとおり owner の Ready・merge の承認。
- S5 終わり方の規則（`docs/DEV_WORKFLOW.md` の Review Rules・Workflow State の計画の固定の条件の文・Subagent Budget の P3 の行、`docs/AGENT_OPERATING_MANUAL.md` の役割の表の Plan Reviewer の「P1/P2 = 0 まで差し戻す」、`docs/code_review.md` の closure の固定の問い、`docs/templates/subagent-review-packet.md` の Role の「P2 を残したまま pass にしない」と closure の固定の問い、MANUAL §5 の判定の問い）: round の天井・Findings Freeze・closure の固定の問い（足した契約文と見送った経路を全部挙げる）を、1 つの規則に置き換える。規則: 初回の独立の報告がそろい、Coordinator が根拠を照らして裁定し、受けた P1/P2 が直ったことを確かめたら、その段を終える。reviewer は見つけたものを全部報告し、合否は Coordinator の裁定で決める（受けない P1/P2 は理由つきで PR の comment に残し、Ready の承認を求めるときに owner に見せる）。2 回目からは、受けた指摘が直ったかと、その直しの響く先だけを見る。P3 と言い回しの好みでは次の round を出さない。同じ段の 3 回目でも受けた P1/P2 が残れば、もう 1 回を出さずにその段を止め、具体的な反例から目的に戻って組み直す（組み直すか、残して進むかは owner が選ぶ）。版や契約が変わって helper が求める証拠は新しい版で取る。計画の固定の条件は「計画の review がこの規則で終わった」にする（`plan-approve.sh` の検査は変えない）。
- S6 closure の本数（MANUAL の座組表の Final Reviewer 行・Plan Reviewer 行の closure の扱い、`docs/DEV_WORKFLOW.md` の L3 の表の B、`docs/agent-guidance/merge-evidence.md` の B の本数の段と「workflow/policy 変更の独立 Double Audit を維持する」の文）: 計画と Final の closure は Codex の 1 本（Writer・Coordinator と別の fresh context）。R4 とデータの安全の lane は 2 本（Codex と Claude 側）。Claude 側の closure の既定（Fable 5.2 / fresh Opus 5.5）を外す。Codex が使えないときの代わりは今の §3.3 のまま。L3 の後の B の closure は、R4 で 2 本、ほかは 1 本。helper は closure の本数を数えないので code は変えない。
- S7 規則の地図（新しい `docs/rule-map.md`、`docs/DEV_WORKFLOW.md` の Source Index と Artifact Map に 1 行）: 最初の行に地図の規則そのもの（地図は 1 枚、規則・教訓を足すときは先に地図を引く、地図に無い → 文で 1 か所 / 文だけで 2 回目 → 検査へ / 検査が既にある → 検査を足さずにその検査を直す。地図の外に規則の一覧を作らない）。この lane が触る規則（S1〜S6）の行を、正本の場所・強制の有無（helper の検査名か文のみ）の形で入れる。ほかの規則の行は軽い道で足す（地図に無い規則は、見つけた時に足す）。
- S8 decision-log の D-185: 決定（S1〜S7）・理由（監査の数: R3・R4 の 1 本あたりの Final の round が 10 月 1.8・11 月 2.9・12 月 3.9、round 3 より後の P1 は 199 round で 3 件、規則の文書の R3 は round の中央値 4、closure が拾った code の欠陥 25 件はほぼ全部が Codex、Claude 側の closure が単独で拾った code の欠陥は 0 件、言い回しの指摘 7 件は全部が規則の文書の lane。数の出所は repo 外の監査の記録で、数え方を 1 文で書く）・棄却した案（closure を丸ごと減らす、検査の code を R3 のまま、境界の節も軽い道に）・Revisit（下の S9）。
- S9 評価（D-185 の Revisit）: この lane の merge の後に merge した R3・R4 の PR が 10 本になった時か 2026-01-31 の早い方で、同じ数え方で比べる。比べる数: 1 本あたりの計画と Final の round、1 本あたりの closure の run の数、merge までの時間の中央値、closure が拾った code の欠陥（実装すると振舞いが壊れるもの）の数、merge の後に見つかった欠陥の数、R1 の委任で merge したハーネスの PR の数とその後に戻した数。効いていなければ owner と見直す（TD-1111）。
- S10 後片付けの記録（`docs/backlog.md` に 1 項目）: 軽い道で進める follow-up（重複 7 種の統合、手元の checklist の絞り込み、規則の地図の残りの行）を、出所（監査・TD-1109）つきで 1 項目にする。

呼出し側と隣: `scripts/tests/pr-gate.test.py`（helper の道の test）、`scripts/tests/run-workflow-tests.sh`（入口）、`scripts/ci/classify-changes.sh`（変えない。path の分類はそのまま使う）、`scripts/plan-approve.sh`（変えない）、`.github/pull_request_template.md`（Risk の行の書式は変えない）、`docs/agent-guidance/merge-evidence.md` の MG-D の表（R2 の broad 1 本の文は変えない）、`CLAUDE.md`（変えない。安全境界の review の発注先の段はそのまま）。

Non-scope: 重複 7 種の統合、手元の checklist（repo 外）、規則の地図の S1〜S6 以外の行、Windows observe、AC の書き方、classifier の分類、`plan-approve.sh`・PK5・先走りの検査。

## Acceptance Criteria

- AC1: helper の packet なしの道で、ハーネスの文書だけ（保護の節の外）を変えた R1 の PR の条件が通る（`scripts/tests/pr-gate.test.py` の新しい test が PASS）。
- AC2: 保護の節（`AGENTS.md` の 3 節・`docs/DEV_WORKFLOW.md` の Workflow State・helper の中の保護の定義）の本文を変えた・見出しを消した、または保護の path を変えた packet なしの PR は、R0・R1・R2 のどれでも helper が止め、理由の文に「R3 の packet で起票する」と止めた節か path の名を出す（test が PASS）。
- AC3: 検査の code（例 `scripts/pr-gate.py` の保護の定義の外、`scripts/doc-consistency-check.sh`）を変えた R2 の PR の条件が通り、Final Review Minimum が 1 になる。同じ変更を R1 で出すと止まる（test が PASS）。
- AC4: migration・依存・`unknown=true` の停止は R0〜R2 で今のまま（既存の test が PASS のまま。既存の test を削除・skip・弱めない）。
- AC5: packet の道（R3/R4）の条件は変わらない（既存の test が PASS のまま）。R4・`workflow=true` の packet の Final Review Minimum は 2 のまま。
- AC6: mutation: 保護の節の比べを外す（常に「変わっていない」を返す）と、AC2 の test が red になる。R2 の Minimum を `workflow=true` で 2 に戻すと AC3 の test が red になる（実装に注入して確かめ、PR の comment に結果を書く）。
- AC7: `docs/DEV_WORKFLOW.md`・`docs/AGENT_OPERATING_MANUAL.md`・`docs/code_review.md`・`docs/templates/subagent-review-packet.md`・`docs/agent-guidance/merge-evidence.md`・`AGENTS.md` から、旧い規則の生きた指示が消えている: `rg -n 'P1/P2 = 0 まで差し戻す|round の天井は同じ reviewer 系で 3|Findings Freeze|是正で足した契約文と、是正で見送った経路を全部|P2を残したままpassにしない'` が docs/archive・decision-log・docs/plans の外で 0 件（decision-log と archive の記録は書き換えない）。新しい規則の文は S5 の内容を 1 か所（DEV_WORKFLOW の Review Rules）に持ち、ほかは link で指す。
- AC8: closure の本数の文が S6 のとおり: 座組表・L3 の表の B・merge-evidence の B の本数の段が「R4・データの安全は 2 本、ほかは Codex の 1 本」で一致し、Claude 側の closure の既定の文が残っていない（`rg -n 'closure（base 同期を含む）の Claude 側の既定'` が 0 件）。
- AC9: `docs/rule-map.md` が 1 つだけあり、最初の行が地図の規則、S1〜S6 の規則の行がある。`docs/DEV_WORKFLOW.md` の Source Index と Artifact Map が指す。ほかの生きた docs に「規則の一覧」を新しく作る指示が無い。
- AC10: `rg -n "^## D-185" docs/decision-log.md` が 1 件で、その節が S8 の決定・理由・棄却と S9 の Revisit を持つ。`docs/backlog.md` に S10 の 1 項目がある（`rg -n "D-185" docs/backlog.md` が 1 件以上）。
- AC11: `bash scripts/doc-consistency-check.sh` が ERROR 0、`bash scripts/doc-consistency-check.sh --target plan` が ERROR 0、`bash scripts/tests/run-workflow-tests.sh` が PASS、`bash scripts/check-workflow-git.sh` が PASS。

## Design Readiness

- 引用する設計正本（節まで）: `docs/DEV_WORKFLOW.md` の Risk Tiers・Risk ごとの最小の流れ・Workflow State・L3・Subagent Budget・Review Rules・Contract Audit の Double audit、`docs/AGENT_OPERATING_MANUAL.md` の役割の表・§3・座組・§5、`docs/code_review.md` の Verification Rules、`docs/templates/subagent-review-packet.md`、`docs/agent-guidance/merge-evidence.md` の MG-D の表・B の段、`AGENTS.md` の Working Rules の「継ぎ足さない」と Decision and Approval Boundaries。
- 必要な設計成果物: decision-log の D-185（updated in this PR）。規則の地図（`docs/rule-map.md`、new in this PR）。ほかは上の正本の該当の節を直す（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-185。
- 前提・制約と延期した design gap:
  - 保護の節の比べは見出しの文字列で節を決める。見出しの文字を変える変更は「保護の節の見出しが消えた」として止まる（安全側）。保護の節の名を変えたいときは R3 で helper の定義と一緒に変える。
  - 「データの安全の lane」の判定は Coordinator の判断（起票の時点で migration・restore・backup・削除に触れる lane）。helper は closure の本数を数えないので機械では強制しない（今と同じ。merge-evidence の B の段の「helper は走った closure の本数を数えない」）。
  - 検査の code の R2 で「境界を緩めていないか」は reviewer の判断で、機械は保護の節・保護の path だけを守る。検査を外す・弱める変更を R2 の review が見落とす危険は残る（受容。owner の決定 TD-1112、監査の 2 本の「強制に移す」の方向）。評価の時（S9）に、R2 で入った検査の code の変更を見直す。
  - 保護の path に `.claude/settings.json`・`.codex/bin/*`・`.github/merge-gate-ruleset.json` を入れたのは Coordinator の判断（owner は「検査の code は R2」と決めた。この 3 つは検査でなく権限・safe wrapper・server の保護で、AGENTS.md の Safety と「main の保護を外さない」の側と読んだ）。計画の review で異論があれば owner に諮る。
  - 監査の数は repo 外の記録（実績の集めと反対側の証拠の集め）による。数え方: PR の comment の review の報告と裁定を、段と読んだ版で 1 round とし、P1/P2/P3 は報告の先頭の数を正規表現で拾った（10 月の計画の round は packet に書いていた時期のため少なく出る）。closure の指摘の分類は裁定の文からの手の分類で ±10%。D-185 にこの限界を書く。
- 絶対保証の例外と抜け道: 「保護の節は packet なしの道で変えられない」は helper の検査に依る。helper を通らない直接の merge は、今のとおり GitHub の ruleset と運用の禁止で防ぐ（merge-evidence の残存リスクのまま）。保護の定義を helper の中に置くので、定義を外す変更は保護の節に当たり止まる。
- 判定: ready。owner の決定（TD-1108〜TD-1112）で向きと範囲が決まり、触る正本の節は上で全部名指した。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| Risk Tiers（R1・R2 の意味） | DEV_WORKFLOW の Risk Tiers | S1 | 非対象（文）。AC1・AC3 の test が道を見る | 非対象 |
| R2 の行き先（`workflow=true` は R2 にできない） | DEV_WORKFLOW の Risk ごとの最小の流れの下の段落 | S1・S3 | AC3・AC4 の test | 非対象 |
| 保護の節・保護の path | 新設（S2。D-185） | S2 | AC2・AC6 の test | 非対象 |
| packet なしの道の停止（migration・依存・unknown・workflow かつ rust） | DEV_WORKFLOW の同じ段落、helper の `requirements` | S3 | AC3・AC4 の既存と新しい test | 非対象 |
| Final Review Minimum（R2 = 1、R4・workflow の packet = 2） | DEV_WORKFLOW の Review Rules の Final Review の本数、merge-evidence の MG-D の表 | S3 | AC3・AC5 の test | 非対象 |
| 常設の委任 | AGENTS.md の Decision and Approval Boundaries の委任の項目 | S4 | 非対象（承認の境界の文。helper は承認者を見ない） | 非対象 |
| D-098 の安全の境界の列挙（独立 review・Plan Commit の固定ほか） | DEV_WORKFLOW の Workflow State | S5（計画の固定の条件の文だけ。列挙は変えない）・S6（closure の本数） | 非対象（文） | 非対象 |
| 計画の固定の条件（P1/P2 = 0） | DEV_WORKFLOW の Workflow State の計画の固定 | S5 | `plan-approve.sh` の既存 test（script は変えない） | 非対象 |
| round の天井・Findings Freeze・P3・closure の固定の問い | DEV_WORKFLOW の Review Rules・Subagent Budget、code_review の Verification Rules、review packet | S5 | 非対象（文）。AC7 の rg | 非対象 |
| Plan Reviewer の差し戻し | MANUAL の役割の表 | S5 | AC7 の rg | 非対象 |
| closure の本数・Claude 側の既定 | MANUAL の座組表、DEV_WORKFLOW の L3 の表の B、merge-evidence の B の段・Double Audit の文 | S6 | AC8 の rg | 非対象 |
| Contract Audit の Double audit（R4 と workflow の関門の変更は 2 本） | DEV_WORKFLOW の Contract Audit | S3・S6（packet の道は 2 本のまま、R2 の検査の code は 1 本と書き分ける） | AC5 の test | 非対象 |
| 規則の地図 | 新設 `docs/rule-map.md`、DEV_WORKFLOW の Source Index・Artifact Map | S7 | AC9 | 非対象 |
| D-185 | decision-log | S8・S9 | AC10 | 非対象 |

隣の契約の sweep: `CLAUDE.md` の「安全境界の敵対的な検証は Claude の subagent に発注しない」は R2 の検査の code の review の発注先に当たる（保護の path の `.codex/bin/*` は R3 に残すので、safe wrapper の review は今のまま）。MANUAL §3 の独立性の項は closure の本数が 1 本の時も当たる（変えない）。merge-evidence の「R0/R1 の不要 review は broad/closure とも null、R2 は差分の review 1 本の broad」は変えずに当たる。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| ハーネスの文書の R1 | 境界の外のハーネスの文書の R1 が止まる | unit（helper の requirements） | `test_r1_harness_docs_outside_protected_sections_pass` | R1 で `workflow=true` の docs を止める |
| 保護の節 | `AGENTS.md` の Safety の本文を R1 で変えて通る | unit | `test_protected_section_body_change_stops_no_packet_route` | 保護の節の比べを外す（AC6 の mutation） |
| 保護の節 | 保護の節の見出しを消す・名を変えて通る | unit | `test_protected_section_heading_removed_stops` | 見出しが無いときに「変わっていない」とする |
| 保護の節 | Workflow State の本文を R2 で変えて通る | unit | `test_workflow_state_change_stops_r2` | R2 だけ比べを飛ばす |
| 保護の定義 | helper の保護の定義を R2 で外して通る | unit | `test_protection_definition_change_stops_r2` | 印の範囲を保護に入れない |
| 保護の path | `.github/merge-gate-ruleset.json`・`.claude/settings.json`・`.codex/bin/*` を R2 で変えて通る | unit | `test_protected_paths_stop_no_packet_route` | 保護の path の一致を外す |
| 検査の code の R2 | 検査の code の R2 が止まる、または Minimum が 2 になる | unit | `test_r2_check_code_passes_with_minimum_one` | `workflow かつ rust` の停止を R2 に残す・`double` を R2 に当てる（AC6 の mutation） |
| 検査の code の R1 | 検査の code を R1 で通る | unit | `test_r1_check_code_still_stops` | R1 の `workflow かつ rust` の停止を外す |
| 既存の停止 | migration・依存・unknown が R2 で通る | unit（既存） | 既存の migration・依存・unknown の test | 停止の条件を R2 の緩めと一緒に外す |
| packet の道 | R3/R4 の Minimum が変わる | unit（既存） | 既存の packet の道の test | `double` の変更が packet の道に及ぶ |

## Plan Review への申し送り

- 固定の問い (1)〜(5) に加え、「この変更で不要になる記述・条件は無いか」（AGENTS.md の継ぎ足さない）と「境界を緩めていないか（保護の節・保護の path の選び方は足りるか、R1 の委任と R2 の検査の code の組み合わせで保護を迂回できる道は無いか）」を問う。
- この lane は S5 の終わり方の規則を作る lane で、この lane 自身の review は今の規則（天井 3）で回す。
