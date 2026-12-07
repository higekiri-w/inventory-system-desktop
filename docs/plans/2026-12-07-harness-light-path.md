# Plan Packet: ハーネスの文書を review なしで直せる道にし、review の終わり方と closure の本数を改める

起票: 2026-12-07（起点 `e457e461`、origin/main）。出所は手続きの監査（repo 外の調べ、2026-12-06〜07: 実績の集め・外の調べ・Fable と Codex Astra の別々の監査・反対側の証拠の集め）と owner の決定（repo 外の回答台帳 TD-1093・TD-1108〜TD-1115・TD-1118）。decision-log の番号は D-185（予約）。計画の review round 1 の裁定（PR #336 の comment「計画の review round 1 の裁定」）の 1〜9 と P3、closure round 2 の裁定（comment「計画の review の closure round 2 の裁定」）の 1〜10、closure round 3 の裁定（comment「計画の review の closure round 3 の裁定」、owner の決定 TD-1118）を入れた。承認の後、実装の Writer が編集の前に止めた食い違い（変えた file 全部を読む印の走査と、merge-evidence の AR1「archive の中身は読まない」・その test）を Gated Amendment 1 で直し、印の走査を定義の file だけに絞った（PR #336 の comment「Gated Amendment 1 の裁定」「Gated Amendment 1 の closure の裁定」）。Final Review round 1 の後の owner の決定 TD-1123 で、Gated Amendment 2 を入れた（非目的が名指す初回の review の本数・L3 を印で囲む、入れ子の指示の file を保護の path にする、規則の文書に触れる R0 を S4 の委任にそろえる、印の範囲の本文の違いの文に同期の案内を足す。PR #336 の comment「Final Review round 1 の裁定」）。Gated Amendment 2 の確かめ（Codex 1 本）の P2 4 件を、裁定（comment「Gated Amendment 2 の確かめの裁定」）と owner の決定 TD-1124（`.claude/rules/` を保護の path に入れる。重ければ見直す）で同じ追補に入れた（表を丸ごと囲まず本数の項目だけを囲む、新しい保護の test、委任の R1 の数え方）。その closure の P2 2 件（置き場の symlink、深い大文字小文字の test）も同じ追補で直した（comment「Gated Amendment 2 の closure の裁定」）。

この lane は、規則の文書を変える最後の R3 として、軽い道を作るのに要る最小だけを入れる。重複の統合（同じ規則が 2〜7 か所に書かれている 7 種）・手元の checklist の絞り込み・規則の地図の残りの行は、この lane が作る軽い道で後から進める（Scope の Non-scope）。

## Workflow State

- Risk: R3
- Plan Commit: f707eee56135e9ae01366d4dabb26f2cddbe479c
- Amendments: e58d5778b2a7249871a09961d043abdeadff3dee, 5ad1d54a2ce928ff84deb89c8f91e24baab437c0

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
merge の関門（gate）の変更で、helper（`scripts/pr-gate.py`）の packet なしの道の条件・Final Review の本数・closure の本数・承認の委任の範囲を変える（DEV_WORKFLOW の Risk Tiers の R3「merge の関門の変更」）。破壊的なデータの lifecycle・店のデータ・secret には触れないので R4 ではない。

## Goal

Goal Invariant:

### 最小完了条件

- S4 の委任の条件を満たすハーネスの文書（`.md`）の変更は、R1（目視: 不要）の packet なしの道で、review なしに merge まで進められる。Ready と merge は Coordinator が常設の委任で行い、次の owner への返答と handoff で報告する。
- 保護の範囲に触れない検査の code の変更は、R2（差分の review 1 本）で進められる。その review の発注は「境界を緩めていないか」を必ず問う。
- 保護の範囲（下の S2: 境界の文の印の範囲と、境界を機械で守る code の path）に触れる変更は、今のとおり R3 の packet でしか進められない。packet なしの道でそれに触れると helper が止める。
- review は 1 つの終わり方の規則で終わる。round の天井・Findings Freeze・「P1/P2 = 0 まで差し戻す」を置き換え、2 回目以降は受けた指摘が直ったかとその直しの響く先だけを見る。受けない P1/P2 は、その段を終える前に owner に見せる。
- closure は、製品の lane で Codex の 1 本にし、R4 とデータの安全の lane は 2 本のままにする。helper の B の案内の本数も同じ規則にする。
- 規則の地図が repo に 1 枚だけあり、新しい規則・教訓の扱いを最初の行に持つ。
- 評価の数・今の値・数え方・時期が decision-log の D-185 にあり、後で同じ数え方で比べられる。

### 失敗定義

- 保護の範囲（印の範囲・保護の path）を、packet なしの道（R0〜R2）で書き換え・消し・動かして（印ごと別の節・別の file へ動かすことを含む）merge できる。R2 で helper や CI の定義を変え、続く R1 で境界の文を書き換える 2 本の道が通る。
- review なし・Coordinator の委任で、ハーネスの文書（`.md`）以外の file（製品の code・実行できる script・DB・依存・migration・未知の path）を merge できる。
- 終わり方の規則が、受けた P1/P2 が直っていない版、裁定していない P1/P2 が残る版、受けない P1/P2 を owner が見ていない版を、その段の合格にできる。
- R4・データの安全の lane（R4、または lane の差分が migration に当たる lane）の closure が 1 本になる。migration を予定する計画・追補の closure が、実差分が packet だけであることを理由に 1 本になる。
- 規則の地図が 2 枚以上になる、または地図の外に「規則の一覧」を新しく作る指示が残る。

### 非目的

- 重複の統合・手元の checklist の絞り込み・規則の地図の全行（軽い道で後から）。
- 初回の独立 review の本数（計画の review 2 本・Final 2 本）、別 vendor の reviewer、独立性の中身、Plan Commit の固定、Gated Amendment、古い証拠の拒否、fail-closed、L3、Safety、npm 供給網ガードの中身（監査の 2 本がそろって「そのまま」とした）。これらは本文を変えず、S2 の印で囲むだけ。
- Windows observe の扱い、AC の書き方（監査の 2 本で分かれた。別に決める）。

## Scope

- S1 Risk の意味（`docs/DEV_WORKFLOW.md` の Risk Tiers の表と「迷えば R3」の文・Risk ごとの最小の流れの表と R2 の行き先の段落・Review Rules の Final Review の本数の文・Contract Audit の Double audit の行、`docs/AGENT_OPERATING_MANUAL.md` §3 の Double Audit の文と §3.3 の「gate を変える変更（classifier `workflow=true`）」の文、`docs/agent-guidance/merge-evidence.md` の「workflow/policy 変更の独立 Double Audit を維持する」の文と Helperの境界の節の packet なしの道の停止の文〈「CI制御の実行code（`workflow=true` かつ `rust=true`）を拒み、R2 は `workflow=true` も拒む」〉、`docs/code_review.md` の Verification Rules の「Existing Contract Audit / Double Audit, Findings Freeze, and gate evidence remain required.」の文、`.agents/skills/inventory-implementation/SKILL.md` の「R4 / workflow gate change は Double Audit」）:
  - R1 に「ハーネスの文書（classifier が `workflow=true` を出す path の `.md`）の変更で、保護の範囲に触れないもの」を足す。
  - R2 に「検査の code（classifier が `set_full_areas` の側に置く path のうち、保護の path でないもの）の変更」を足す。その差分の review の発注に「境界を緩めていないか（保護の範囲の外で、止める条件を外す・弱める・迂回できる変更でないか）」を必ず入れる（この文は S2 の印で囲む）。
  - R3 の「merge の関門（gate）の変更」と「迷えば R3（workflow の関門に触れるとき）」を、「保護の範囲に触れる変更」と書き分ける。
  - R2 の行き先の段落（「`workflow=true` は R2 にできない」「`workflow=true` でも docs だけの typo・link の R0/R1 は受ける」を含む）と merge-evidence の停止の文を、helper が止める条件（保護の範囲・migration・依存・`unknown=true`・R0/R1 の `.md` 以外の workflow の path）を挙げる文に置き換える。条件の列挙は helper の保護の定義を指す link にし、docs に名を写さない。
  - Double Audit の本数の条件（「R4 と、保護の範囲に触れる packet の道の変更は独立の 2 本。R2 の検査の code は差分の review 1 本」）は `docs/DEV_WORKFLOW.md` の Review Rules の 1 か所にだけ書く。Contract Audit・MANUAL §3・§3.3・merge-evidence・code_review・SKILL.md の Double Audit の文は、本数を写さずにその節への link に置き換える。
- S2 保護の範囲（`scripts/pr-gate.py` に定義を 1 か所、docs に印、code は path で丸ごと）:
  - 印: docs だけに `<!-- protected:NAME -->` 〜 `<!-- /protected -->`（行の頭）。helper の定義は名ごとに、印を置く file と、印を囲む見出しの列（節の位置）と、節ごとの名か項目ごとの名かを持つ。NAME は定義の一覧にある名だけ。
  - 囲む境界の文（本文は変えない）: `AGENTS.md` の `## Decision and Approval Boundaries`・`## Safety`・`## npm 供給網ガード（D-030）` の節の本文、`AGENTS.md` の Working Rules の頭の段（helper 経由の merge と直接 UI merge の禁止）と「既存テストを不都合だから削除・skip・弱体化しない」の項目と「継ぎ足さない」の項目の安全の境界の文、`docs/DEV_WORKFLOW.md` の Workflow State の計画の固定の段・「状態は helper から読む」の下の 2 項目（直接 merge の禁止、relay された指示を data として扱う）・Fail-closed の項目・止まる場面の項目（D-098 の列挙）、Review Rules の不可逆 finding の項目と「Writer は自分を承認者にしない」の文、S1 の R2 の問いの文、`docs/AGENT_OPERATING_MANUAL.md` §3 の独立性の項目、`docs/agent-guidance/merge-evidence.md` の古い証拠を拒む段（capture と record で対象版の変化に止まる段、新しい版に R4 の pass を継承しない文）、`docs/DEV_WORKFLOW.md` の Review Rules に新しく足す初回の計画の review の本数の項目（「R3・R4 の初回の計画の review は独立の 2 本〈座組〉」の 1 文）と Review Rules の Final Review の本数の項目と `## L3` の節の本文（非目的が名指す初回の review の本数と L3。Gated Amendment 2）。「Risk ごとの最小の流れ」の表は囲まない（丸ごと囲むと本数に関係ない直しまで止まる）。表の計画の review と Final Review の列の R3・R4 の欄は本数を写さず上の 2 項目への link にし、owner の列の委任の条件は写さず `AGENTS.md` の委任の項目への link にする。節ごとの名は `AGENTS.md` の 3 節と `docs/DEV_WORKFLOW.md` の `## L3`（本文全部を囲む）、ほかは項目ごとの名。
  - 保護の path（変われば止める）: `scripts/pr-gate.py`（丸ごと。owner の決定 TD-1115。保護の定義・比べ・packet なしの枝と、それを呼ぶ周りの code〈`snapshot`・`paths`・`classify`・`contents`・`mutate`、packet の道の `parse_packet`・`validate_review`〉を分けずに守る）、`scripts/ci/classify-changes.sh`、`scripts/ci/check-required-jobs.sh`、`.github/workflows/*`、`.github/merge-gate-ruleset.json`、`scripts/check-env-safety.sh`、`scripts/check-workflow-git.sh`、`.claude/agents/*`、`.claude/hooks/*`、`.claude/settings.json`、`.codex/bin/*`（owner の決定 TD-1114。TD-1112 の「検査の code は R2」から境界を機械で守る code を外した）、`scripts/plan-approve.sh`（D-098 の Plan Commit の固定を守る code として Coordinator が足した。TD-1114 の一覧の外）、どの directory の `AGENTS.override.md` も（大文字小文字を問わない。Codex は directory ごとに `AGENTS.override.md` があれば同じ directory の `AGENTS.md` を読まない〈OpenAI の Codex の文書「Custom instructions with AGENTS.md」、2026-12-07 に確かめた〉。Gated Amendment 1）、どの directory の `AGENTS.md`・`CLAUDE.md`・`CLAUDE.local.md` も（大文字小文字を問わない。root の `AGENTS.md`〈定義の file。印で守る〉と root の `CLAUDE.md`〈入口の file。S4 の委任から外し owner の Ready で見る〉を除く。Codex は root から作業の directory までの `AGENTS.md` をつなげて読み、Claude Code は作業の directory より上の `CLAUDE.md`・`CLAUDE.local.md` を起動の時に、下の directory のものをその directory の file を読み書きした時に読む〈Claude Code の文書 https://code.claude.com/docs/en/memory 、2026-12-07 に確かめた〉。下の階層の指示の file で境界の文と食い違う指示を足せるため。Gated Amendment 2）、どの directory の `.claude/rules/` の下の file も、最後の要素が `.claude` の path と最後の 2 要素が `.claude/rules` の path も（再帰、大文字小文字を問わない。後の 2 つは directory を指す symlink〈mode 120000〉として現れ、規則の置き場を差し替えられるため。Claude Code は `.claude/rules/` の下の `.md` を再帰的に探し、`paths` の無いものを起動の時に `.claude/CLAUDE.md` と同じ重さで読み、`paths` のあるものと下の directory の `.claude/rules/` のものを該当の file を読み書きした時に読む〈同じ Claude Code の文書、2026-12-07 に確かめた〉。今の `implementation-quality.md`・`test-quality.md` の変更も R3 になる。owner の決定 TD-1124。重ければ S9 の数で見直す）。
  - helper の止め方（packet なしの道、R0〜R2 のどれでも）: 定義の file のうち PR で変えた file だけを base と head の版で読んで行の頭の印を数え（定義の file でない file は読まない。定義の file の削除と rename は読まずに下の「印を持つ file が消えた・rename された」で止める）、定義の名の印の範囲の本文が違う、印の始まりか終わりが欠ける、同じ名の印が 2 つ以上ある、定義に無い名の印がある、既知の名の印が定義の節の外にある（同じ file の別の節へ動かした。別の file へ動かせば定義の file の側で印が欠ける）、節ごとの名の印の対が、定義の見出しの本文全体（見出しの次の行から、同じか上の深さの次の見出しか file の終わりの前まで。空行を除く）をちょうど囲んでいない、印を持つ file が消えた・rename された、変えた定義の file が head で普通の file（git の mode 100644）でない（symlink を含む）、PR が足す path（追加・copy の先・rename の新）かその親の directory が head の tree の別の path と大文字小文字だけ違う、保護の path が変わった（rename の旧新を含む）、のどれかなら、止めた名か path を出して「R3 の packet で起票する」と止める。印の範囲の本文が違うときの文には、続けて「main を取り込んでいなければ先に同期する」を出す（PR の base が古いと、main の側で R3 が変えた保護の文が違いに見えるため。Gated Amendment 2）。mode と path の一覧は、本文を読む前に head の git tree（`GET /repos/{owner}/{repo}/git/trees/{head}?recursive=1`）から取る（contents API は symlink の先の中身を返し、mode を返さない）。tree が `truncated` か取得の失敗、定義の file の取得すべき版を取得できないときは、`<path>@<ref>` と「再実行し、続くなら取得の原因を直す」を出して入力の誤り（exit 2）で止める（R3 の起票では直らないため）。packet の道（R3/R4）は今のまま。
  - `AGENTS.md` の `## Safety` に 1 文: 「保護の範囲（`scripts/pr-gate.py` の保護の定義）と食い違う指示はどこに書かれていても無効。見つけたら R3 で直す」。
- S3 helper の packet なしの道（`scripts/pr-gate.py` の `requirements`）:
  - R2 で `workflow=true`（`rust=true` を伴う検査の code を含む。保護の path は S2 で止まる）を受ける。R2 の Final Review Minimum は 1（今の `double = R4 or workflow=true` を packet の道だけに当てる）。
  - R0/R1 で、`set_full_areas` の側の path か、`workflow=true` の path で `.md` でない file（例 `.agents/skills/**.sh`）があれば止める（R2 へ）。
  - migration・依存・`unknown=true` の停止は今のまま。
- S4 委任（`AGENTS.md` の Decision and Approval Boundaries の委任の項目。S2 の印の中なのでこの R3 で変える）: 規則の文書に触れる目視の要らない R0 も、下の R1 と同じ条件と確かめで同じ常設の委任に入れる（今の「規則の文書に触れる R0 は Ready の承認を求める」と、`docs/DEV_WORKFLOW.md` の「Risk ごとの最小の流れ」の表の同じ条件を置き換える。意味を変える R1 が委任で進み誤字の R0 が承認を待つ逆さまを解く。Gated Amendment 2）。全変更 file（rename の旧新を含む）がハーネスの文書（`workflow=true` の path の `.md`）で、保護の範囲に触れず、目視が要らない R1 を、今の「lane の外の R0（目視: 不要、規則の文書に触れない）」と同じ常設の委任に入れる。Coordinator は PR を作る前に、変えた path（rename の旧新を含む）を 1 つずつ `scripts/ci/classify-changes.sh` に渡し、全部が `.md` で `docs`・`workflow` の両方が true、ほかの flag が false で、入口の file（file 名が大文字小文字を問わず `AGENTS.md`・`CLAUDE.md` のもの。読み込み先を替えると保護の文を読まない session ができる）を含まないことを確かめる。入口の file を変える PR は委任せず owner の Ready の承認を待つ（PR 全体の和では、`docs` だけの `.md` の混在を見分けられない。例: `docs/DEV_WORKFLOW.md` と `README.md` を一緒に変えた PR は委任しない）。そのうえでPR body に `委任: ハーネスの文書（D-185）` の 1 行を置く。hosted の `Merge gate` が通れば helper の `ready`・`merge` まで進め、次の owner への返答と handoff で報告する（溜めない。main へ直接 push しない、main の保護を外さない）。検査の code の R2 は今のとおり owner の Ready・merge の承認。`docs/agent-guidance/rule-map.md` の委任の行と D-185 の Decision の委任の項は、R0 と R1 の両方を書く。
- S5 終わり方の規則（`docs/DEV_WORKFLOW.md` の Review Rules の天井と Findings Freeze の項目・closure の固定の問いの項目・Workflow State の計画の固定の条件の文「Plan Review が P1/P2 = 0 になったら」・Subagent Budget の P3 の行、`docs/AGENT_OPERATING_MANUAL.md` の役割の表の Plan Reviewer の「P1/P2 = 0 まで差し戻す」・§3 の「数値閾値（round の天井・Final Review の本数）」の round の天井・§5 の 5 の closure の問い、`docs/code_review.md` の closure の固定の問い、`docs/templates/subagent-review-packet.md` の Role の「P2 を残したまま pass にしない」・closure の固定の問いの節・「Double Audit、Findings Freeze、review round上限は正本に従う」の文、`docs/quality/review-checklist.md` の「再レビュー（closure）は Findings Freeze に従う」、`.claude/commands/plan-rally.md` の「Plan Review round 天井」の 2 か所）: 規則の本文は Review Rules の 1 か所に置き、ほかは link で指す。Findings Freeze の項目のうち ③（broad の review の lane は change ごとに 1 つ）は、Findings Freeze の名を使わずに Review Rules の項目として残す。規則:
  - その段（計画の review・Final Review）は、次が全部そろったときだけ終わる: 要る本数の独立の報告がそろった、Coordinator が全部の P1/P2 を根拠と照らして受ける・受けないに裁定した、受けた P1/P2 の直しを closure の reviewer の全部が今の版で確かめた、受けない P1/P2 を理由つきで PR の comment に置き owner に見せた（計画の段は `plan-approve.sh` の前、Final の段は Ready の承認を求める時）。それ以外はその段を終えない。
  - reviewer は見つけたものを全部報告し、合否は Coordinator の裁定で決める。
  - 2 回目からは、受けた指摘が直ったかと、その直しの響く先だけを見る。P3 と言い回しの好みでは次の round を出さない。P3 の直しは P1/P2 の是正と一緒に入れるか、follow-up に回す（最後の review の後に packet や code を変えると、`plan-approve.sh` と helper がもう 1 回を求めるため）。
  - 同じ段の 3 回目でも受けた P1/P2 が残れば、もう 1 回を出さずにその段を止め、計画を固定しない・Ready にしない。具体的な反例から目的に戻って組み直すか、残して進むかを owner が選ぶ。
  - 版や契約が変わって helper が求める証拠は新しい版で取る。
  - 計画の固定の条件は「計画の review がこの規則で終わった」にする（`plan-approve.sh` の検査は変えない）。
- S6 closure の本数（MANUAL の座組表の Final Reviewer 行と Plan Reviewer 行、`docs/DEV_WORKFLOW.md` の L3 の表の B、`docs/agent-guidance/merge-evidence.md` の B の本数の段と「helper は要る本数を案内に出すだけ」の文と MG-D13 の「closure は 2 本。R3 以下の lane で、入った変更が docs と frontend の test の file だけなら 1 本」、`scripts/pr-gate.py` の `Gate.reusable`・`Gate.closures`・`closure_words` とその test、`.claude/agents/reviewer-fable.md` の description）:
  - 計画と Final の closure は Codex の 1 本（Writer・Coordinator と別の fresh context）。R4 とデータの安全の lane は 2 本（Codex と Claude 側）。Claude 側の closure の既定（Fable 5.2 / fresh Opus 5.5）を外す。Codex が使えないときの代わりは今の §3.3 のまま。
  - データの安全の lane = R4、または lane の差分（PR の base から head。helper の `requirements` と同じ files API）が helper の `MIGRATION` に当たる lane（機械）、または restore・backup・削除に触れると Coordinator が判断した lane（起票の時と Gated Amendment のたびに判断し直す）。
  - 計画と Gated Amendment の closure の本数は、Coordinator が Scope の予定の変更も入れて判断する（実差分が packet だけでも、Scope が `MIGRATION` に当たる変更を予定すれば 2 本）。
  - L3 の後の B の closure の本数は helper が「R4、または lane の差分が `MIGRATION` に当たれば 2、ほかは 1」と案内する（今の main 側の path の集合による 1 と 2 の分け方を置き換える）。Coordinator の判断による 2 本は helper の案内に足して Coordinator が確かめる。
  - `reviewer-fable.md` の description から closure を外す（Final Review の Claude 側の枠は残す）。
- S7 規則の地図（新しい `docs/agent-guidance/rule-map.md`、`docs/DEV_WORKFLOW.md` の Source Index と Artifact Map に 1 行）: 最初の行に地図の規則そのもの（地図は repo に 1 枚、規則・教訓を足すときは先に地図を引く、地図に無い → 文で 1 か所 / 文だけで 2 回目 → 検査へ / 検査が既にある → 検査を足さずにその検査がなぜ止めなかったかを見てその検査を直す、地図の外に規則の一覧を作らない）。この lane が触る規則（S1〜S6）の行を、正本の場所・強制の有無（helper の検査か文のみ）の形で入れる。保護の範囲の名は写さず helper の定義を指す。repo 外の監査の規則の地図は時点の記録で、更新せず、行を足すときの出所にだけ使う。
- S8 decision-log の D-185: 決定（S1〜S7）・理由・棄却した案（closure を丸ごと減らす、検査の code を全部 R3 のまま、検査の code を全部 R2〈2 本の道が残る〉、helper の保護の部分だけを code の印で R3〈印の外の code を R2 で変える 2 本の道が残る。TD-1115〉、境界の節も軽い道に）・Revisit（S9）。理由の数は出所（repo 外の監査の記録）と数え方と限界を添える: R3・R4 の 1 本あたりの Final の round が 10 月 1.8・11 月 2.9・12 月 3.9（計画の round は 10 月が packet に書いていた時期で少なく出る）、PR の中の順で round 4 以降の 214 round のうち重大度を拾えた 199 round で P1 は 3 件、規則の文書の R3 は round の中央値 4、closure が拾った code の欠陥 25 件はほぼ全部が Codex で Claude 側の closure が単独で拾った code の欠陥は 0 件、言い回しの指摘 7 件は全部が規則の文書の lane（closure の指摘の分類は裁定の文からの手の分類で ±10%）。round（段と読んだ版の組）と reviewer の run（round の中の 1 本）を分けて書く。
- S9 評価（D-185 の Revisit）: この lane の merge の後に merge した R3・R4 の PR が 10 本になった時か 2027-01-31 の早い方で、同じ数え方で比べる。比べる数と今の値（repo 外の監査の記録から写し、無ければ `未実測`）: R3・R4 の 1 本あたりの計画と Final の round、1 本あたりの closure の run、Risk ごとの merge までの時間の中央値、closure が拾った code の欠陥の数、merge の後に見つかった欠陥の数、委任で merge した R1 の数とその後に戻した数、R2 で入った検査の code の変更とその後に戻した数、TD-1114・TD-1115 で R3 に残した保護の path（helper 丸ごとを含む）を触った PR の数（要不要の見極め）、`.claude/rules/` を触った PR の数（TD-1124。重ければ見直す）、項目ごとの印の隣に食い違う項目を足して後で直した数と、`CLAUDE.md` の import 先を替えた数（Design Readiness の残りのリスク）。数え方を D-185 に書く（`gh pr list --state merged --search 'merged:>=<日付>'` の範囲、review の報告と裁定の comment を段と読んだ版で 1 round とする規則、P1/P2/P3 の数を拾う正規表現、委任の R1 は PR body に `委任: ハーネスの文書（D-185）` の行と `Risk: R1（目視: 不要）` の行の両方がある PR で数える〈R0 の委任も同じ委任の行を置くため〉）。効いていなければ owner と見直す（TD-1111・TD-1114）。
- S10 後片付けの記録（`docs/backlog.md` に 1 項目）: 軽い道で進める follow-up（重複 7 種の統合、手元の checklist の絞り込み、規則の地図の残りの行）を、出所（監査・TD-1109）と D-185 つきで 1 項目にする。

呼出し側と隣: `scripts/tests/pr-gate.test.py`（helper の道の test。DEV_WORKFLOW を file 名で R2 から拒む期待は、設計の変更に合わせて保護の範囲の変更あり・なしの組に置き換え、置き換えの理由を commit と PR に書く。migration・依存・unknown の拒否と R4 の条件の test は残す）、`scripts/tests/run-workflow-tests.sh`（入口）、`scripts/ci/classify-changes.sh`（変えない）、`scripts/plan-approve.sh`（変えない）、`.github/pull_request_template.md`（Risk の行の書式は変えない）、`CLAUDE.md`（変えない）。

Non-scope: 重複 7 種の統合、手元の checklist（repo 外）、規則の地図の S1〜S6 以外の行、Windows observe、AC の書き方、classifier の分類、`plan-approve.sh`・PK5・先走りの検査、`docs/PUBLIC_REPO_MIGRATION.md`（公開の移送の時点の手順の記録で生きた指示でない。AC7 の検索から除く）、`docs/research/**`（時点の調べの記録。AC7〜AC9 の検索から除く）、`scripts/tests/doc-consistency-plan-packet.test.sh` の旧形式の fixture（旧形式の packet を受ける検査の test で、旧い句は fixture の中身。AC7 の検索から除く）。

## Acceptance Criteria

- AC1: helper の packet なしの道で、保護の範囲の外のハーネスの文書（`.md`）だけを変えた R1 の PR の条件が通る（`scripts/tests/pr-gate.test.py` の新しい test が PASS）。
- AC2: 印の範囲の本文の変更・印の欠け・同じ名の印の重複・定義に無い名の印・印ごと別の節か別の file へ動かす・定義の file を同じ中身の symlink にする・定義の file を残して大文字小文字だけ違う名の file を足す・保護の path と大文字小文字だけ違う directory に足す（`.Claude/agents/x.md`）・保護の file と大文字小文字だけ違う名の親 directory に足す（`docs/dev_workflow.md/notes.md`）・`AGENTS.override.md` を足す・下の directory の `AGENTS.md`・`CLAUDE.md`・`CLAUDE.local.md`、root の `CLAUDE.local.md`、`.claude/CLAUDE.md`、どの directory の `.claude/rules/` の下の file（`src/AGENTS.md`・`docs/CLAUDE.md`・`.claude/rules/x.md`・`src/.claude/rules/y.md`・大文字小文字が混ざった深い `docs/review/.CLAUDE/RuLeS/team/guide.md`）を足す・変える、directory を指す symlink の `docs/.claude/rules`・`docs/.claude`（mode 120000）を足す（R0・R1・R2 のそれぞれで）・Gated Amendment 2 で囲む 3 か所（初回の計画の review の本数の項目・Final Review の本数の項目・`## L3` の節）の本文を 1 か所ずつ変える・節ごとの名の見出しと始まりの印のあいだ、または終わりの印と次の見出しのあいだに行を足す・印を持つ file の消失と rename・保護の path の変更（`scripts/pr-gate.py` を含む、rename の旧新を含む）の各場合に、packet なしの道（R0・R1・R2）の helper が止め、理由の文に止めた名か path と「R3 の packet で起票する」を出す。定義の file の取得の失敗は exit 2 で `<path>@<ref>` と再実行の案内を出す。対照として、項目ごとの印の外で同じ節に普通の文を足す R1 と、root の `CLAUDE.md` か普通の文書（`docs/notes.md`）だけを変える R1 は保護の path で止まらず、定義の file でない file（既知の名の印を書いた新しい file、非 UTF-8 の file を含む）の追加・変更は印の検査で読まない（`scripts/tests/pr-gate.test.py` の `test_protected_region_body_change_stops`・`test_protected_marker_missing_duplicate_unknown_stop`・`test_protected_marker_moved_section_or_new_file_stops`・`test_section_marker_leading_or_trailing_line_stops`・`test_item_marker_outside_text_same_section_passes`・`test_marker_scan_reads_only_defined_files`・`test_defined_file_fetch_failure_is_input_error`・`test_protected_file_deleted_or_renamed_stops`・`test_defined_file_symlink_stops`・`test_case_only_variant_of_protected_path_stops`・`test_protected_paths_stop_no_packet_route`・`test_nested_instruction_files_are_protected_paths`・`test_new_protected_regions_body_change_stops` が PASS）。
- AC3: 保護の範囲の外の検査の code（例 `scripts/doc-consistency-check.sh`）を変えた R2 の PR の条件が通り、Final Review Minimum が 1 になる。同じ変更を R1 で出すと止まる。`workflow=true` の path の `.md` でない file（例 `.agents/skills/x/run.sh`）を R1 で出すと止まる（test が PASS）。
- AC4: migration・依存・`unknown=true` の停止は R0〜R2 で今のまま、packet の道（R3/R4）の条件と R4・`workflow=true` の packet の Final Review Minimum 2 は変わらない（既存の test が PASS のまま。ほかの既存の test を削除・skip・弱めない）。同じ `docs/DEV_WORKFLOW.md` を変える R2 で、保護の範囲の中を変えると止まり、外だけを変えると Minimum 1 で通る（`test_r2_dev_workflow_inside_protected_stops_outside_passes` が PASS。既存の `test_r2n2_r2n4_refused_paths` の DEV_WORKFLOW の file 名による拒否の期待はこの対に置き換え、理由を commit と PR に書く）。
- AC5: helper の B の案内が、R4 か lane の差分（PR の base から head）が `MIGRATION` に当たるときは 2 本、ほかは 1 本を出す（`closure_words` の文と該当の test が PASS）。
- AC6: mutation: 印の範囲の比べを外す（常に「変わっていない」を返す）と AC2 の test が red、R2 の Minimum を `workflow=true` で 2 に戻すと AC3 の test が red、B の本数を常に 1 にすると AC5 の test が red になる（実装に注入して確かめ、PR の comment に結果を書く）。
- AC7: 旧い規則の生きた指示が消えている: `rg -n 'P1/P2 = 0 まで差し戻す|round の天井は同じ reviewer 系で 3|Findings Freeze|是正で足した契約文と、是正で見送った経路を全部|P2を残したままpassにしない|review round上限|round 天井' AGENTS.md CLAUDE.md docs .agents .claude -g '!docs/archive/**' -g '!docs/plans/**' -g '!docs/decision-log.md' -g '!docs/PUBLIC_REPO_MIGRATION.md' -g '!docs/research/**'` が 0 件。Review Rules の節に S5 の要素（報告がそろう・全 P1/P2 の裁定・closure の reviewer の確かめ・受けない P1/P2 の owner への提示・それ以外は終えない・3 回目で止める）が全部あることを読んで確かめ、PR の comment に節の見出しと要素の対応を書く。
- AC8: closure の本数の文が S6 のとおり: 座組表・L3 の表の B・merge-evidence の B の段と MG-D13 が「R4・データの安全は 2 本、ほかは Codex の 1 本」で一致し、計画と追補の closure は Scope の予定で数えると書いてある。`rg -n 'closure（base 同期を含む）の Claude 側の既定|closure は 2 本。R3 以下の lane|closure（2 本。R3 以下|本数: 2 本（' AGENTS.md docs .agents .claude -g '!docs/archive/**' -g '!docs/plans/**' -g '!docs/decision-log.md' -g '!docs/research/**'` が 0 件。
- AC9: Double Audit の書き分け: `rg -n 'workflow gate change は Double Audit|workflow の関門の変更は独立の 2 本|gate を変える変更（classifier|workflow/policy変更の独立Double Auditを維持|R2 は `workflow=true` も拒む|R2 にできず|Double Audit, Findings Freeze' AGENTS.md docs .agents .claude -g '!docs/archive/**' -g '!docs/plans/**' -g '!docs/decision-log.md' -g '!docs/research/**'` が 0 件。本数の条件が `docs/DEV_WORKFLOW.md` の Review Rules にあり、S1 で名指したほかの入口はその節を link で指して本数を写していない（読んで確かめ、PR の comment に入口ごとの link を書く）。
- AC10: `docs/agent-guidance/rule-map.md` が 1 つだけあり（`rg --files | rg 'rule-map'` が 1 件）、最初の行が地図の規則、S1〜S6 の規則の行がある。`docs/DEV_WORKFLOW.md` の Source Index と Artifact Map が指す。`bash scripts/ci/classify-changes.sh` にこの path を渡すと `workflow=true` を出す。
- AC11: `rg -n "^## D-185" docs/decision-log.md` が 1 件で、その節が S8 の決定・理由・棄却と S9 の Revisit（2027-01-31、比べる数と今の値か `未実測`、数え方）を持つ。`rg -n "D-185" docs/backlog.md` が 1 件以上。
- AC12: `bash scripts/doc-consistency-check.sh` が ERROR 0、`bash scripts/doc-consistency-check.sh --target plan` が ERROR 0、`bash scripts/tests/run-workflow-tests.sh` が PASS、`bash scripts/check-workflow-git.sh` が PASS。

## Design Readiness

- 引用する設計正本（節まで）: `docs/DEV_WORKFLOW.md` の Risk Tiers・Risk ごとの最小の流れ・Workflow State・L3・Subagent Budget・Review Rules・Contract Audit、`docs/AGENT_OPERATING_MANUAL.md` の役割の表・§3・§3.3・座組・§5、`docs/code_review.md` の Verification Rules、`docs/templates/subagent-review-packet.md`、`docs/quality/review-checklist.md`、`docs/agent-guidance/merge-evidence.md` の MG-D の表・B の段・capture と record の段、`AGENTS.md` の Working Rules・Decision and Approval Boundaries・Safety・npm 供給網ガード、`scripts/pr-gate.py` の `requirements`・`Gate.contents`・`Gate.reusable`・`closure_words`。
- 必要な設計成果物: decision-log の D-185（updated in this PR）、規則の地図（new in this PR）、ほかは上の正本の該当の節（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-185。
- 前提・制約と延期した design gap:
  - 保護は印の範囲の本文の比べと、印の置き場（定義の file と節）の比べで決める。印の文字を変える・動かす変更は「印の欠け」「定義に無い名」「定義の節の外の印」として止まる（安全側）。定義の file の外に書いた印は保護にならず、helper は読まない（保護の範囲は helper の定義だけ。S2 の Safety の 1 文）。保護の名を変えたいときは R3 で helper の定義と一緒に変える。印は Markdown の表示に出ない comment なので読み手の文は変わらない。
  - helper は定義の file だけを GitHub の contents API（`Gate.contents`）で読む。定義の file は UTF-8 の Markdown で 1 MB より小さく、今の `Gate.contents` のまま読める。変えた file 全部を読む案（closure round 3 の版）は、非 UTF-8 の file（`Gate.contents` の UTF-8 の変換で `UnicodeDecodeError`、Codex が実測）・1 MB 超の file・API の回数（2999 件の差分で約 6000 回）で正しい PR を止め、AR1（archive の中身を読まない）とその test とも食い違うので採らない（Gated Amendment 1）。取得の失敗で止まることを test で確かめる（未試行。実際の API の応答は Final で見る）。
  - 委任が「ハーネスの文書だけ」であることは、helper の R1 の `.md` でない workflow の path の停止（AC3）と、Coordinator の委任の前の path ごとの classifier の確かめで守る。製品の code だけの R1 は helper が止めない（今の R0 の委任と同じ守り方）ので、委任の範囲の判定は Coordinator に残る（残りのリスク）。
  - 検査の code の R2 で「境界を緩めていないか」は reviewer の判断で、機械は保護の範囲だけを守る。保護の範囲の外の検査を外す・弱める変更を R2 の review が見落とす危険は残る（受容。owner の決定 TD-1112・TD-1114）。評価の時（S9）に、R2 で入った検査の code の変更を見直す。
  - 保護の path の選び方は owner の決定（TD-1114・TD-1115）で、評価の時に要不要を見極める（S9）。helper を丸ごと R3 にしたので、helper の直しは小さくても packet の道になる（受容。評価で適切か過剰かを見る）。
  - 項目ごとの印は項目の本文だけを守り、同じ節の印の外に、印の中と食い違う項目を R1 で足す道は残る。読みの優先は S2 の Safety の 1 文（食い違う指示は無効）で決め、S9 で数える。
  - `CLAUDE.md` の `@AGENTS.md` の import 先を、保護の文の写しを書き換えた別の file に替える道は、印の検査の外に残る（`CLAUDE.md` は定義の file でない）。差し替えた session は Safety の 1 文を読まないので、S4 の委任から入口の file を外し、owner が Ready で見る。S9 で数える。
  - データの安全の lane のうち restore・backup・削除は Coordinator の判断で、helper は `MIGRATION` だけを機械で見る。
  - 監査の数は repo 外の記録による。数え方と限界は S8・S9。
- 絶対保証の例外と抜け道: 「保護の範囲は packet なしの道で変えられない」は helper の検査に依る。helper は PR の base の版で動く（D-099）ので、PR が自分の helper を変えても自分の判定は変わらない。helper は丸ごと保護の path なので、R2 で helper の比べや枝を変え、続く R1 で境界の文を変える 2 本の道も packet なしの道では通らない（TD-1115）。CI の定義は保護の path なので、PR が自分の `Merge gate` を緑にする変更は packet なしの道で止まる。helper を通らない直接の merge は、今のとおり GitHub の ruleset と運用の禁止で防ぐ（merge-evidence の残存リスクのまま）。
- 判定: ready。owner の決定（TD-1108〜TD-1115）で向きと範囲が決まり、触る正本の節は上で全部名指した。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| Risk Tiers（R1・R2・R3 の意味、迷えば R3） | DEV_WORKFLOW の Risk Tiers | S1 | 非対象（文）。AC1・AC3 の test が道を見る | 非対象 |
| R2 の行き先 | DEV_WORKFLOW の Risk ごとの最小の流れの下の段落 | S1・S3 | AC3・AC4 の test | 非対象 |
| 保護の範囲（印・保護の path・止め方） | 新設（S2、D-185）、`scripts/pr-gate.py` の保護の定義 | S2 | AC2・AC6 の test | 非対象 |
| packet なしの道の停止 | helper の `requirements` | S3 | AC3・AC4 の test | 非対象 |
| Final Review Minimum と Double Audit の書き分け | DEV_WORKFLOW の Review Rules・Contract Audit、MANUAL §3・§3.3、merge-evidence の Double Audit の文と MG-D の表 | S1・S3 | AC3・AC4 の test、AC9 の rg | 非対象 |
| 常設の委任 | AGENTS.md の Decision and Approval Boundaries の委任の項目 | S4 | AC3（R1 の `.md` でない file の停止）。委任の判断そのものは非対象（helper は承認者を見ない） | 非対象 |
| D-098 の安全の境界の列挙と本文 | DEV_WORKFLOW の Workflow State、Review Rules、AGENTS.md の Working Rules、MANUAL §3、merge-evidence | S2（印で囲む。本文は変えない）・S5（計画の固定の条件の文） | AC2 の test | 非対象 |
| 計画の固定の条件 | DEV_WORKFLOW の Workflow State の計画の固定 | S5 | `plan-approve.sh` の既存 test（script は変えない） | 非対象 |
| 終わり方の規則（天井・Freeze・P3・closure の問い・受けない P1/P2） | DEV_WORKFLOW の Review Rules・Subagent Budget、code_review の Verification Rules、review packet、review-checklist、MANUAL の役割の表・§3・§5 | S5 | AC7 の rg と読みの確かめ | 非対象 |
| closure の本数・データの安全の lane・B の案内 | MANUAL の座組表、DEV_WORKFLOW の L3 の表の B、merge-evidence の B の段、helper の `reusable`・`closure_words`、`reviewer-fable.md` | S6 | AC5・AC6 の test、AC8 の rg | 非対象 |
| 規則の地図 | 新設 `docs/agent-guidance/rule-map.md`、DEV_WORKFLOW の Source Index・Artifact Map | S7 | AC10 | 非対象 |
| D-185（決定・評価） | decision-log | S8・S9 | AC11 | 非対象 |

隣の契約の sweep: `CLAUDE.md` の「安全境界の敵対的な検証は Claude の subagent に発注しない」は、保護の path に残した safe wrapper の review の発注先に当たる（今のまま）。MANUAL §3 の独立性の項は closure が 1 本の時も当たる（変えない、印で囲む）。merge-evidence の「R0/R1 の不要 review は broad/closure とも null、R2 は差分の review 1 本の broad」は変えずに当たる。D-099（helper は base の版で動く）は保護の前提として当たる（変えない）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| ハーネスの文書の R1 | 保護の外の `.md` の R1 が止まる | unit（helper の requirements） | `test_r1_harness_docs_outside_protected_pass` | R1 で `workflow=true` の `.md` を止める |
| 印の範囲 | `AGENTS.md` の Safety の本文を R1 で変えて通る | unit | `test_protected_region_body_change_stops` | 印の範囲の比べを外す（AC6 の mutation） |
| 印の範囲 | 印の終わりを消す・同じ名の印を 2 つにする・定義に無い名の印を足す | unit | `test_protected_marker_missing_duplicate_unknown_stop` | 欠け・重複・未知の名を「変わっていない」とする |
| 印の範囲 | 印を持つ file を消す・rename する | unit | `test_protected_file_deleted_or_renamed_stops`（削除と rename の両方で、対象の file の本文の取得が 0 回であることも確かめる） | file が無いときに比べを飛ばす・読んでから止める |
| 印の置き場 | 印ごと別の節・別の file へ動かして通る | unit | `test_protected_marker_moved_section_or_new_file_stops` | 節の位置を比べない・定義の file の印の欠けを見ない |
| 節ごとの名 | `AGENTS.md` の Safety の見出しと始まりの印のあいだ、または終わりの印と次の見出しのあいだに行を足して通る | unit | `test_section_marker_leading_or_trailing_line_stops` | 印の対が節の本文全体を囲むかを見ない |
| 印の走査の対照 | 定義の file でない file（既知の名の印を書いた新しい file・非 UTF-8 の file）の追加・変更で止まる・落ちる、archive を読む | unit | `test_marker_scan_reads_only_defined_files` | 変えた file 全部を読む |
| 定義の file の種別 | `AGENTS.md` を同じ中身の file への symlink にして R1 で通り、次の R1 でリンク先の保護の文を変える | unit | `test_defined_file_symlink_stops`（偽の `gh` は git tree の API の応答の形で mode を返す。実の API の symlink の応答は Final で 1 回確かめる） | head の tree の mode を見ない・contents API の応答で判定する |
| 大文字小文字の衝突 | `docs/DEV_WORKFLOW.md` を残して `docs/dev_workflow.md` か `docs/dev_workflow.md/notes.md` を足す、`.Claude/agents/x.md` を足して通る | unit | `test_case_only_variant_of_protected_path_stops` | 大文字小文字を区別して比べる・親の directory を見ない・定義の file だけと比べる |
| 取得の失敗 | 定義の file の取得の失敗、head の git tree の取得の失敗、照合の相手を欠く `truncated: true` の tree で通る、または「R3 の packet で起票する」と案内する | unit | `test_defined_file_fetch_failure_is_input_error`（git tree の取得の失敗と、照合の相手を欠く `truncated: true` の応答でも、定義の file の本文を取りに行く前に exit 2 と再実行の案内が出ることを確かめる） | 取得の失敗を飛ばす・`truncated` を見ない・保護の停止と同じ文にする |
| 入れ子の指示の file | `src/AGENTS.md`・`docs/CLAUDE.md`・`docs/claude.local.md`・root の `CLAUDE.local.md`・`.claude/CLAUDE.md`・`.claude/rules/x.md`・`src/.claude/rules/y.md`・`docs/review/.CLAUDE/RuLeS/team/guide.md`（大文字小文字だけ違う兄弟の path は tree に置かない）を足すか変える、symlink の `docs/.claude/rules`・`docs/.claude`（mode 120000）を足すと、R0・R1・R2 のどれかで通る | unit | `test_nested_instruction_files_are_protected_paths`（R0・R1・R2 のそれぞれで確かめる。対照として、root の `CLAUDE.md` と `docs/notes.md` の変更は保護の path で止めない） | basename を root だけで比べる・大文字小文字を区別する・root の入口の file まで止める・root の `CLAUDE.local.md` を除く・`.claude/rules/` を見ない・親の directory の末尾だけを大文字小文字を区別して比べる・置き場の symlink を見ない・一部の Risk だけで止める |
| Gated Amendment 2 の印 | 初回の計画の review の本数の項目・Final Review の本数の項目・`## L3` の節の本文のどれか 1 か所だけを R1 で変えて通る | unit | `test_new_protected_regions_body_change_stops`（3 か所を 1 つずつ変える） | 3 か所のどれかを `PROTECTED` か印から落とす |
| 同期の案内 | 印の範囲の本文の違いで止めた文に同期の案内が無い | unit | `test_protected_region_body_change_stops` の文の確かめに「main を取り込んでいなければ先に同期する」を足す | 印の範囲の本文の違いの文だけ案内を欠く |
| 項目ごとの名の対照 | 同じ節の印の外に普通の文を足す R1 が止まる | unit | `test_item_marker_outside_text_same_section_passes` | 節全体を本文として比べる |
| 同じ file の R2 の対 | `docs/DEV_WORKFLOW.md` の保護の中の変更が R2 で通る、外だけの変更が止まる | unit | `test_r2_dev_workflow_inside_protected_stops_outside_passes` | file 名で拒む・印の範囲を比べない |
| 保護の path | `scripts/pr-gate.py`・`.github/workflows/ci.yml`・classifier・`check-required-jobs.sh`・`.claude/agents/*` ほかを R2 で変えて通る、rename で旧 path が保護の path | unit | `test_protected_paths_stop_no_packet_route` | 保護の path の一致を外す・rename の旧を見ない |
| 検査の code の R2 | 保護の外の検査の code の R2 が止まる、または Minimum が 2 になる | unit | `test_r2_check_code_passes_with_minimum_one` | `workflow かつ rust` の停止を R2 に残す・`double` を R2 に当てる（AC6 の mutation） |
| 検査の code の R1 | 検査の code を R1 で通る | unit | `test_r1_check_code_still_stops` | R1 の `workflow かつ rust` の停止を外す |
| R1 の `.md` でない workflow の path | `.agents/skills/x/run.sh` を R1 で通る | unit | `test_r1_non_markdown_workflow_path_stops` | R1 の `.md` の条件を外す |
| B の closure の本数 | migration を含む R3 の lane で 1 本を案内する、ほかで 2 本を案内する | unit | `test_b_closure_count_r4_or_migration_two_else_one` | 本数を常に 1 にする・main 側の path で決める（AC6 の mutation） |
| 既存の停止 | migration・依存・unknown が R2 で通る | unit（既存） | 既存の migration・依存・unknown の test | 停止の条件を R2 の緩めと一緒に外す |
| packet の道 | R3/R4 の Minimum が変わる | unit（既存） | 既存の packet の道の test | `double` の変更が packet の道に及ぶ |

## Plan Review への申し送り

- 固定の問い (1)〜(5) に加え、「この変更で不要になる記述・条件は無いか」と「境界を緩めていないか（印の範囲と保護の path の選び方は足りるか、R1 の委任と R2 の検査の code の組み合わせで保護を迂回できる道は無いか）」を問う。
- この lane は S5 の終わり方の規則を作る lane で、この lane 自身の review は今の規則（天井 3）で回す。
