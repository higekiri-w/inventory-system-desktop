# Plan Packet: AGENTS.md を毎回要る共通の規則と入口に組み直す

lane 1581。owner の決定（2026-12-15、repo 外の回答台帳 TD-1502・TD-1503）による。TD-1503 は、良いとされる AGENTS.md の形を手本に AGENTS.md を組み直すことを決め、TD-1502 は、この repo の PR への comment を Coordinator が承認なしで書いてよいことを決めた。この packet は計画だけで、AGENTS.md ほかの本体は計画を固定した後の実装で変える。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 保護の範囲（`scripts/pr-gate.py` の保護の定義が名指す `approval-boundaries` の印の範囲の本文）と入口の file（`AGENTS.md`・`CLAUDE.md`）を変え、承認の線を 1 つ変える（TD-1502）ので、[DEV_WORKFLOW](../DEV_WORKFLOW.md#risk-tiers) の R3「保護の範囲に触れる変更」に当たる。保護の範囲に触れる packet の道なので、Final Review は Double Audit（独立の 2 本）になる（同じ文書の Review Rules）。

## Goal

Goal Invariant: Claude と Codex が毎回の session で読む AGENTS.md を、推測できない事実と行動を変える規則だけにして、読みやすく組み直す。今の規則は全部、置き場が変わっても同じ意味で残り、保護の範囲にあった規則は保護の範囲に残る。意味を変えるのは、PR への comment の 1 点（TD-1502）だけにする。

### 最小完了条件

- AGENTS.md を上から読むと、入口（Session Start）・command・作業の規則・承認の境界・記録の置き場・安全の順に並び、200 行未満に収まる。
- 今の AGENTS.md の規則の 1 つ 1 つが、Scope の対応表の置き場で、同じ意味のまま見つかる。消した規則は、同じ規則を持つ正本が 1 か所だけ残る。
- Coordinator が、この repo の PR へ comment を owner の承認なしで書ける。label・thread の状態・close・Ready・merge・`r4` の承認は今のまま残る。
- AGENTS.md にある保護の 6 つの名は、名・置き場の見出し・file が今のままで、組み直した規則が全部その印の中にある。

### 失敗定義

- 今の規則のどれかが、対応表に無いまま消えるか、意味が変わる。
- 保護の範囲にあった規則が印の外へ出て、packet なしの道（R0〜R2）で変えられるようになる。
- 既存の試験を書き換える・弱める・消すことで合わせる。
- 同じ規則が 2 つの file に残り、食い違える余地が増える。
- 両方の agent に効く規則を、Codex が読まない CLAUDE.md だけへ移す。

### 非目的

- helper の保護の定義（`PROTECTED`・`PROTECTED_PATH`）、record の形、gate の判定を変えること。
- DEV_WORKFLOW・AGENT_OPERATING_MANUAL・merge-evidence を組み直すこと。直すのは、AGENTS.md と結ぶ文と、TD-1502 に当たる文だけ。
- D-147 の項目の文を書き直すこと。`.claude/agents/writer.md`・`writer-fable.md` の写しと同じ文を保つ。
- 常設の委任の前の classifier の確かめを helper に移すこと（Design Readiness の延期した所）。
- backlog の「重複 7 種」のうち、この lane で扱わないもの（直接 merge の禁止の 2 か所・独立性・固定の問い）。
- 製品の code と画面。repo の外の手元の checklist と発注の雛形（Coordinator が別に直す）。
- 行数や byte の数を目的にすること。各行は、推測できない事実か、行動を変えるかで残すかを決める。

## Scope

### 新しい AGENTS.md の骨組み

見出しの名と順は、保護の定義と既存の試験が引く所をそのまま保つ。つまり `## Session Start`・`## Working Rules`・`## Decision and Approval Boundaries`・`## Memory Model`・`## Safety`・`## npm 供給網ガード（D-030）` を残し、Safety の直後に npm の節を置き、npm の節を最後にする。新しく足す見出しは `## Commands` の 1 つで、`## Workspace Access` はなくなる。行と byte は目安で、目的にしない（未実測。実装の後に `wc -l -c AGENTS.md` で測って PR に書く）。

| 順 | 節 | 1 行の要旨 | 行の目安 | byte の目安 |
|---|---|---|---|---|
| 0 | 見出しと冒頭 | 何の repo か、製品の正本は `docs/` | 3 | 約 200 |
| 1 | Session Start | 唯一の入口（D-034）。状態を正本から読む手順、作業ごとに読む表、要るときに読む正本の一覧、指示の置き場の決まり、R3/R4 の fail-closed | 約 22 | 約 3,600 |
| 2 | Commands（新） | WSL の checkout と cwd、`cargo slot`、docs の検査、gate の選び方と hosted の run の使い方、Windows の Codex Desktop の案内 1 行 | 約 8 | 約 1,500 |
| 3 | Working Rules | 層、振舞いとテスト、commit と PR、日本語の文、継ぎ足さない、最小の実装、使い手に押しつけない、所感の原文。保護の 3 項目はそのまま | 約 20 | 約 4,600 |
| 4 | Decision and Approval Boundaries | 承認の境界（保護）。依頼と承認、GitHub への書込み、owner へ送る問い、代行できる範囲、Ready と merge の承認、常設の委任、店主への問い、agent 側で解く問いを、まとまりごとに子の箇条書きにする | 約 30 | 約 6,500 |
| 5 | Memory Model | 完了・現在地・進捗・事実・決定・関門の置き場を 1 か所に | 約 5 | 約 600 |
| 6 | Safety | そのまま（保護） | 11 | 1,068 |
| 7 | npm 供給網ガード（D-030） | そのまま（保護） | 8 | 698 |

今の AGENTS.md は 91 行・19,505 byte ある（`wc -l -c AGENTS.md` の出力 `91 19505 AGENTS.md`、2026-12-15）。節ごとの byte は `LC_ALL=C awk '/^## /{if(name)printf "%d %s\n", n, name; name=$0; n=0} name{n+=length($0)+1} END{printf "%d %s\n", n, name}' AGENTS.md` で測り、Session Start 3508・Working Rules 5709・Decision and Approval Boundaries 6734・Workspace Access 1259・Memory Model 384・Safety 1068・npm 供給網ガード 698 だった。承認の境界のうち、owner へ送る問い合わせの 1 項目だけで 3988 byte ある（`grep '^- owner へ送り' AGENTS.md | LC_ALL=C wc -c`）。

byte の目安の合計は約 18,800 で、大きくは減らない。保護の 6 か所を入口の file に残すからで、理由は Design Readiness の「決めたこと」の 1 に書く。この組み直しで得るものは 3 つある。長い 1 項目を開いて読める形にすること、command の事実を 1 か所に集めること、重複と Codex だけの手順を外すことだ。

### 移す先の文書

新しい文書は作らない。AGENTS.md の外へ出すのは次の 2 つだけで、どちらも今ある正本に寄せる。

- Workspace Access の、Windows の Codex Desktop の段落（対応表の K4）は `.codex/README.md` へ移す。この file は Codex の起動設定と許可の正本で、Working Directory・Policy Principles・「必要な範囲だけ読む」の節に大半が既にある。無いのは 3 点（wrapper がこの repo の物かを確かめる、repo-relative の wrapper に repo の外の path を渡さない、PowerShell の相対 path に頼らない）だけなので、その 3 点を足す。AGENTS.md には、いつ読むかを添えた 1 行だけを残す。
- Working Rules の D-062 の項目（対応表の W9）は、移さずに消す。同じ規則を [DEV_WORKFLOW](../DEV_WORKFLOW.md#plan-packet-rules) の Plan Packet Rules が持ち、R3/R4 の packet を書くときは Session Start の表がそこへ送るからだ。

### 触る file

1. `AGENTS.md`: 上の骨組みと下の対応表のとおりに組み直す。保護の 6 つの印の対は、名と置き場の見出しを変えない。`safety`・`npm-supply-chain`・`merge-via-helper`・`no-weakening-tests`・`no-patching-boundaries` の印の範囲は byte で変えない。`approval-boundaries` の印の範囲で変えるのは、対応表の A の行の並べ替えと言い回しの詰めと、TD-1502 の 2 か所だけ。全部の行を D-186 の単純な形に保つ。つまり、行頭は字・数字・`|`・`[`・`(`・backtick・`**` のどれかにし、全角の括弧やかぎ括弧で始まる行を作らない。
2. `CLAUDE.md`: AGENTS.md と重なる 2 文を消す（対応表の C1・C2）。owner への問いの節は変えない（D-179。「決めたこと」の 4）。
3. `.codex/README.md`: K4 の 3 点を Working Directory か Policy Principles に足す。その節に合わせて英語で書き、古い root の path を書かない。
4. `docs/agent-guidance/merge-evidence.md`: TD-1502 に当たる 2 文を、Design Readiness の Q1 の答えに合わせて直す。状態と非CI記録の「commentへの書込みは当該PRの記録更新の明示承認範囲で行う。」と、実行手順の「以下のrecord/Ready/mergeはその操作のowner指示を得てから実行する。」の 2 つで、どちらも `stale-evidence` の印の外にある。
5. `.agents/skills/inventory-code-review/SKILL.md`: 承認の範囲の行を、新しい承認の境界に合わせる。reviewer の投稿は今のとおり依頼の範囲の指摘だけで、comment の削除と他人の comment の編集には今のとおり承認が要る。`.claude/skills/inventory-code-review` は同じ本文への symlink なので、別には直さない。
6. `.agents/skills/test-design/SKILL.md`: 「AGENTS.md の数値主張規則と同一趣旨」を、DEV_WORKFLOW の Plan Packet Rules への参照に付け替える。
7. `docs/TOOLING_SKILL_COMMANDS.md`: `../AGENTS.md#workspace-access` を `../AGENTS.md#commands` に付け替える。
8. `docs/agent-guidance/rule-map.md`: 「エージェントへの指示の置き場」の行を 1 つ足す。正本は AGENTS.md の Session Start の 1 行（対応表の S7）で、強制は文のみ。
9. `docs/decision-log.md`: 新しい D を足す。番号は、起票の時点の次の D-192 を予約する。並走の lane が先に同じ番号で merge したら、この lane が merge の前に採り直す。中身は、組み直しの理由、置き場の決まり（共通の規則は AGENTS.md とそこからの link、Claude だけの補助は CLAUDE.md、Codex だけの補助は `docs/agent-guidance/` と `.codex/README.md`、保護の範囲は入口の file に残す）、owner の決定（TD-1502・TD-1503、2026-12-15）、手本の出所、棄却した案（Design Readiness）、Q1 の答え。D-093 の entry に `Superseded in part by: D-192` の行（(2) の行き先の列のうち issue comment）を足す。
10. `scripts/tests/pr-gate.test.py`: Protected の class に試験を 1 つ足す（Test Plan の `test_approval_boundaries_rules_stay_protected`）。既存の試験は変えない。
11. `docs/backlog.md`: 「ハーネスの文書の軽い道で進める follow-up」の (1) に、AGENTS.md と CLAUDE.md の中の Memory Model の重複は D-192 で 1 つにした、と書き足す（残りの重複は (1) に残す）。

### 照らすだけで変えない file

次の file は、確かめた結果、変えずに済む。理由はどれも、AGENTS.md の見出しの名と保護の名を変えないので引いている所が切れないか、中身に AGENTS.md の文を持たないかのどちらかだ。

- `scripts/pr-gate.py`: `PROTECTED` の AGENTS.md の 6 つの名・見出し・file は今のままで、付け替えは無い。`scripts/ci/classify-changes.sh`: AGENTS.md と CLAUDE.md の分類は今のままで、新しい path も無い。`scripts/doc-consistency-check.sh`: FL の対象の path の列（`docs AGENTS.md CLAUDE.md`）は今のまま。
- `scripts/tests/reading-order-drift.test.sh`: Session Start の R3〜R4 の行と fail-closed、AGENTS.md の「直接UI merge」と「残存リスク」を残す。`classify-changes.test.sh` と `doc-consistency-plan-packet.test.sh` は AGENTS.md を path として使うだけ。`codex-safe-wrappers.test.sh` は T12 の生きた file に AGENTS.md・CLAUDE.md・`.codex/README.md` を持つので、足す文に古い root の path を書かない。
- `scripts/tests/pr-gate.test.py` の既存の試験: AGENTS.md の本文から引く所を全部残すので、書き換えずに通る。引く所は、1 行目の `# AGENTS.md`、3 行目の冒頭の文、`## Session Start`、`## Working Rules` の直後の空行、`## Memory Model`、`## Safety` の直後の空行、Safety の「小さく、確認可能な変更を優先する。」、Safety の終わりの印の直後の npm の節、file の最後の印が `npm-supply-chain` であること。
- `docs/DEV_WORKFLOW.md`・`docs/AGENT_OPERATING_MANUAL.md`・`docs/quality/review-checklist.md`・`docs/code_review.md`・`docs/PROJECT_HANDOFF.md`・`docs/agent-guidance/README.md`・`docs/agent-guidance/shared.md`・`README.md`・`docs/templates/windows-l3.md`・`.claude/rules/` の 2 file・`.claude/agents/` の 5 file・`.claude/commands/` の 2 file・ほかの `.agents/skills/` の SKILL・function-design の「使い手に押しつけない」の引用。見出しと項目の名を保つので切れない（`rg -n 'AGENTS\.md' --glob '!docs/archive/**'` の当たりを 1 つずつ照らした、2026-12-15）。
- dated の記録（`docs/plans/`・`docs/research/`・`docs/archive/`、decision-log の過去の entry の本文）は直さない。

### 今の規則の置き場の対応表

今の AGENTS.md と、重なる CLAUDE.md の規則を、出てくる順に 1 行ずつ並べる。「保護」の列は今の印の名。扱いは、そのまま（文を変えない）・短く（意味を変えずに言い回しを詰める）・開く（子の箇条書きに分ける）・移す・消す・意味を変えるのどれかにする。

| ID | 今の置き場と規則の要旨 | 保護 | 再編の後の置き場 | 扱いと理由 |
|---|---|---|---|---|
| H1 | 冒頭: 何の repo か、製品の正本は `docs/` | — | 冒頭 | そのまま。既存の試験が 3 行目を普通の文として引く |
| S1 | Session Start: この節が唯一の入口（D-034）、依頼が質問・新規・再開のどれかを見分ける | — | Session Start | そのまま |
| S2 | 状態は写しでなく正本から読む（D-145 (1)）、fetch・log・PR の一覧・helper の status の引き方 | — | Session Start | そのまま |
| S3 | handoff・memory・前の調べの値は、行動の根拠にする前に正本で引き直す | — | Session Start | そのまま |
| S4 | 表から資料を選び、既読で変わらない文書を読み直さない | — | Session Start | そのまま |
| S5 | 作業ごとに読む表（質問と調査、R0〜R2、R3〜R4、review、Ready と merge） | — | Session Start | そのまま。reading-order-drift の試験が R3〜R4 の行を引く |
| S6 | 要るときに読む正本（project-memory・ARCHITECTURE・FUNCTION_DESIGN・DB_DESIGN・SCREEN_DESIGN と design-system・DEV_SETUP_CHECKLIST）、PROJECT_HANDOFF は案内、backlog と archive は該当の作業だけ | — | Session Start | 開く。いつ読むかを添えた箇条書きにする |
| S7 | 座組・effort は座組表、Codex の補助は `docs/agent-guidance/`、Claude の補助は CLAUDE.md、モデルの補助は共通の承認・品質の条件を変えない | — | Session Start | 短く。指示の置き場の決まり（D-192）の 1 行にし、Codex の補助の置き場に `.codex/README.md` を足す |
| S8 | R3/R4 は計画を固定するまで実装・Ready しない、Workflow State の不在・曖昧・不正は fail-closed、古い日付だけで blocker を解かない | — | Session Start | そのまま。reading-order-drift の試験が fail-closed を引く |
| W1 | merge は helper 経由、直接 UI merge の禁止、残存リスク | merge-via-helper | Working Rules | そのまま |
| W2 | `UI -> CMD -> BIZ -> IO/MNT` を保ち、CMD を薄く、業務規則を BIZ に置く | — | Working Rules | そのまま |
| W3 | 振舞いの変更に意味のあるテストと ID、既存テストを不都合で弱めない | no-weakening-tests | Working Rules | そのまま |
| W4 | gate の選び方（DEV_WORKFLOW と ci.md）、実装中は対象の test、push ごとの Draft の hosted の `Merge gate` を merge の根拠にして Ready で回し直さない（D-145 (9)）、full は要るときだけ、成功した検証の繰り返しには理由 | — | Commands | 移して短く |
| W5 | docs の検査と active plan の `--target plan`、Rust・frontend・bindings・traceability の command は Verification Gates を見る | — | Commands | 移す |
| W6 | 完了は PR と git log、現在地は helper の status、進捗は handoff、Plans は関門・ブロッカー・製品の決まっていない判断だけ（D-145 (12)）、参照先が変われば PROJECT_HANDOFF を同期する | — | Memory Model | 移して、今の Memory Model と 1 つにする（同じ置き場の文が 2 か所にあった） |
| W7 | commit と PR の文は DEV_WORKFLOW の Commit / PR Messages、review は code_review.md | — | Working Rules | そのまま |
| W8 | repo に残す日本語の文は DOC_STYLE_GUIDE の §7 | — | Working Rules | そのまま |
| W9 | Plan Packet の数値の主張は command と出力か `未実測`（D-062） | — | 消す | DEV_WORKFLOW の Plan Packet Rules に同じ規則がある。test-design の SKILL の参照を付け替える |
| W10 | 継ぎ足さない（D-127） | — | Working Rules | そのまま。Safety と W11 がこの項目を引き、W11 の「この考え方」はこの項目の直後に置くことで通じるので、並びも保つ |
| W11 | 安全の境界はこの考え方で緩めない | no-patching-boundaries | Working Rules | そのまま |
| W12 | 最小の実装（D-147・D-156） | — | Working Rules | そのまま。writer.md・writer-fable.md の写しと同じ文を保つ |
| W13 | 使い手に押しつけない（D-127・D-175） | — | Working Rules | そのまま。function-design がこの名で引く |
| W14 | owner の所感は原文で扱う（D-127） | — | Working Rules | そのまま。windows-l3 の手順書が Working Rules を引く |
| A1 | 依頼の種類が許す範囲、同じ作業の範囲では承認を引き継ぐ | approval-boundaries | 承認の境界の「依頼と承認」 | 短く |
| A2 | 破壊的・外部・高コスト・大きな範囲の拡張は明示の承認、「進めたい」を Human Gate の承認に読み替えない | approval-boundaries | 同上 | 短く |
| A3 | 未解決の Human Gate の示し方、推奨の確かさの区別、前提の判断の前に下流を確定扱いしない | approval-boundaries | 同上 | 短く。D-179 の文の意味を保つ |
| A4 | 許可済みの作業と準備を終えてから承認を求める、Skill で止まるときは指示を引く | approval-boundaries | 同上 | 短く |
| A5 | 疲労は説明を短くする材料に限る | approval-boundaries | 同上 | 短く |
| A6 | PR のレビューの依頼は指摘の投稿を含む、label・thread の状態・Ready・merge・close・issue comment は別の承認 | approval-boundaries | 承認の境界の「GitHub への書込み」 | 意味を変える（TD-1502）。issue comment を別の承認の列から外し、Coordinator が PR へ comment を承認なしで書いてよいとする。文は Design Readiness の「決めたこと」の 5 |
| A7a | owner へ送り中継を省かない問い合わせの列（店の事実と実機の挙動、目的・製品の振舞いほか、Windows L3・R4・Ready・merge、PR の label・thread の状態・close・issue comment の外部への書込み）、判断は owner | approval-boundaries | 承認の境界の「owner へ送る問い」 | 意味を変える（TD-1502）。列から issue comment を外す。ほかは子の箇条書きに開くだけ |
| A7b | 今の明示の承認と有効な委任（push・Draft PR・Codex の起動〈TD-500〉・承認の後の helper の ready と merge・常設の委任）の範囲で Coordinator が代行できる | approval-boundaries | 承認の境界の「代行できる範囲」 | 短く |
| A7c | 名指しの複数の PR（R0〜R4）の Ready と merge を 1 回の承認で任せられる、helper の merge は省かない | approval-boundaries | 承認の境界の「Ready と merge の承認」 | 開く |
| A7d | Ready の承認が及ぶ head（承認した head か、helper が同期だけと判定した同期を経た head）と判定の出どころ（R2〜R4 は sync の record、目視の要る R0/R1 は `--reuse-approval` なしの manual の `--reuse-from`、目視の要らない R0/R1 は取り直す） | approval-boundaries | 同上 | 開く。`<SHA>` の表記は D-186 の置き換えの表記のまま使う |
| A7e | merge の後は Coordinator が handoff まで続ける | approval-boundaries | 同上 | そのまま |
| A7f | R4 の `r4` の承認は別に要る | approval-boundaries | 同上 | そのまま |
| A7g | lane の中で分かっている docs の直しは Ready の前に同じ PR へ、名指しの follow-up の docs の PR は承認に含む（内容が外れたら切れる、review は省かない） | approval-boundaries | 同上 | 開く |
| A7h | 常設の委任の 1: lane の外の目視の要らない R0 で `workflow=true` の path に触れないもの。すぐ PR を作り、`Merge gate` の後に ready と merge まで進め、次の返答と handoff で報告し、main へ直接 push しない（D-145 (14)・D-152） | approval-boundaries | 承認の境界の「常設の委任」 | 開く。進め方・報告・直接 push の禁止は今も 2 つの委任の両方に掛かるので、親の項目の文に置く |
| A7i | 常設の委任の 2: 規則の文書に触れる目視の要らない R0 と目視の要らない R1 で、全部がハーネスの文書で保護の範囲に触れないもの（D-185）。path ごとの classifier の確かめ、入口の file を含まないこと、PR body の委任の行 | approval-boundaries | 同上 | 開く |
| A7j | 入口の file を変える PR と検査の code の R2 は owner の Ready・merge の承認を待つ | approval-boundaries | 同上 | そのまま |
| A7k | 委任の範囲の正本はこの項目 | approval-boundaries | 同上 | そのまま。「常設の委任」の親の文に置く |
| A7l | 複数に当たって owner 側を含むときと、裁定権の所在が争点のときは owner へ送る | approval-boundaries | 承認の境界の「owner へ送る問い」 | 子の箇条書きの 1 つにする |
| A8 | 店主への問いは Issue に書かず owner への問い合わせで送り、答えは台帳へ、Issue は現場の手順書（D-127）、§5.1 の issue の形 | approval-boundaries | 承認の境界 | そのまま |
| A9 | agent 側で解く問い合わせ（発注だけの誤り・環境の不備・技術的な前提・意味の争いの事実確認）、owner に技術的な正しさの承認を求めない | approval-boundaries | 承認の境界 | そのまま |
| K1 | WSL の作業 checkout を使う、Codex の起動設定は `.codex/README.md`、別 worktree では cwd を確かめる | — | Commands | 移す |
| K2 | repo の外の Skill は、指定の SKILL.md と要る参照だけを読む | — | Session Start | 移す。読む範囲の規則なので |
| K3 | WSL の cargo は `cargo slot`、無ければ素の cargo | — | Commands | 移す |
| K4 | Windows の Codex Desktop から動かすときの読み方と許可（wrapper で読む、`--lines`、raw の command を広く allow しない、UNC に頼らない） | — | `.codex/README.md` と、Commands の案内 1 行 | 移す。Codex だけの手順で、大半が `.codex/README.md` に既にある |
| M1 | 安定した事実・決定・Plans・完了・現在地・handoff の置き場、個人 memory は補助 | — | Memory Model | W6 と 1 つにする |
| F1〜F6 | Safety の 6 項目 | safety | Safety | そのまま |
| N1〜N4 | npm 供給網ガードの 4 項目 | npm-supply-chain | npm 供給網ガード（D-030） | そのまま |
| C1 | CLAUDE.md の冒頭の製品の 1 文 | — | 消す | AGENTS.md の冒頭と同じで、CLAUDE.md は AGENTS.md を import する。同じ行の「日本語で応答し」以下は Claude だけの補助として残す |
| C2 | CLAUDE.md の「再開とmemory」の置き場の 1 文（AGENTS の Memory Model を引く文） | — | 消す | AGENTS.md の Memory Model と同じ。auto-memory を gate にしない文と、個人の領域へ移さない文は、Claude だけの補助として残す |

## Acceptance Criteria

- AC1 骨組み: `grep -n '^## ' AGENTS.md` が、上から `Session Start`・`Commands`・`Working Rules`・`Decision and Approval Boundaries`・`Memory Model`・`Safety`・`npm 供給網ガード（D-030）` の 7 行を出し、`Workspace Access` は出ない。`wc -l AGENTS.md` が 200 未満。
- AC2 対応表: Scope の対応表の行ごとに、再編の後の置き場に同じ意味の文がある。Final Review が行ごとに照らし、結果を PR の comment に置く。消す行（W9・C1・C2）は、同じ規則が生きた文書の 1 か所に残ることを `rg` で示す（例: `rg -n '数値の主張' docs/DEV_WORKFLOW.md` が Plan Packet Rules の 1 行を出す）。
- AC3 保護: `git diff origin/main -- scripts/pr-gate.py` が空。AGENTS.md の `safety`・`npm-supply-chain`・`merge-via-helper`・`no-weakening-tests`・`no-patching-boundaries` の印の範囲の本文が、base と byte で同じ（helper の `regions` で base と head を比べる一回の確かめで、出力を PR の comment に置く）。`approval-boundaries` の本文の差は、対応表の A の行と TD-1502 の 2 か所だけ。
- AC4 TD-1502: 承認の境界に、Design Readiness の「決めたこと」の 5 の文が Q1 の答えの形で入る。`rg -n 'issue comment などは別の明示承認|close・issue comment といった外部書込み|別の明示承認が必要な issue comment' --glob '!docs/archive/**' --glob '!docs/plans/**' --glob '!docs/decision-log.md' .` が 0 件。label・thread の状態・close・Ready・merge・`r4` の承認の文は残る（`rg -n 'thread の状態' AGENTS.md` が 1 件以上）。
- AC5 merge-evidence: 状態と非CI記録の comment の文と、実行手順の record の指示が、Q1 で選んだ案の文になる（`rg -n 'owner指示を得てから|記録更新の明示承認' docs/agent-guidance/merge-evidence.md` の出力を PR の comment に置く）。
- AC6 移した先: `.codex/README.md` に K4 の 3 点が英語で入り、AGENTS.md の Windows の Codex Desktop の記述は Commands の 1 行だけになる（`rg -c 'Codex Desktop' AGENTS.md` が 1）。
- AC7 CLAUDE.md: C1 と C2 の 2 文が消え、`rg -n 'Memory Model' CLAUDE.md` が 0 件。`## owner への問い` の節は `git diff origin/main -- CLAUDE.md` に出ない。
- AC8 参照: `rg -n 'AGENTS\.md#workspace-access|AGENTS\.md の数値主張' --glob '!docs/archive/**' --glob '!docs/plans/**' .` が 0 件。
- AC9 決定: `docs/decision-log.md` に D-192 の entry（Status・Context・Decision・Why・Alternatives・Guarantee range・Compatibility・Revisit）があり、D-093 の entry に `Superseded in part by: D-192` の行がある。`docs/agent-guidance/rule-map.md` の表に置き場の行が 1 つ増える。
- AC10 検査: `bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-16-agents-md-reorg.md` が ERROR なし、`bash scripts/tests/run-workflow-tests.sh` と `bash scripts/check-workflow-git.sh` が exit 0。既存の試験の file の差分は、`pr-gate.test.py` に足す 1 つの試験だけ。
- AC11 mutation: `test_approval_boundaries_rules_stay_protected` が実装の版で通り、Test Plan の mutation の 2 つの版で red になる（出力を PR の comment に置く）。

## Design Readiness

- 引用する設計正本: D-034（入口）、D-093（入口文書の単一所有、問い合わせの行き先）、D-179（owner への問いの置き場）、D-185・D-186（保護の範囲・委任・単純な形）、D-098（DEV_WORKFLOW の Workflow State の `stop-cases` が挙げる安全の境界）、D-145、D-059（project hook 0 本）、`scripts/pr-gate.py` の保護の定義、[DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers・Workflow State・Review Rules、[merge-evidence](../agent-guidance/merge-evidence.md) の状態と非CI記録・実行手順。
- 必要な設計成果物: decision-log の D-192 を同じ PR で足す（updated in this PR）。置き場の決まりの正本は AGENTS.md の Session Start の 1 行（S7）で、rule-map から引く。ほかの正本は existing sufficient。
- plan にしかない durable な判断の昇格先: 下の「決めたこと」の 1〜5 と Q1 の答えを D-192 に書く。

手本から採った考えと採らなかった考え（2026-12-15 に読んだ）:

| 出所 | 採った考え | 採らなかった考えと理由 |
|---|---|---|
| [Claude Code: How Claude remembers your project](https://code.claude.com/docs/en/claude-md) | 1 file 200 行未満を目安にする。確かめられるほど具体に書く。見出しと箇条書きでまとめる。食い違う指示を残さない。CLAUDE.md は context で、強制の層ではない。`@AGENTS.md` を import し、Claude だけの補助をその下に書く形を保つ | path ごとの rules（`.claude/rules/`）へ分けること: この repo では保護の path（D-185）で、Codex に届かない（共通の規則は両方に要る）。import で file を分けること: 頁のとおり context の量は減らない |
| [Claude Code: Best practices](https://code.claude.com/docs/en/best-practices) | 推測できないことだけを書く（確かめる command、誤解しやすい所、repo に無い決定、2 回直したこと）。IMPORTANT のような強調を足さない。例外の無い規則は hook・deny・設定に任せる | 規則を hook へ移すこと: この repo の project hook は 0 本（D-059）で、強制は helper と CI が持つ。新しい hook はこの lane の外。手順を skill へ移すこと: 承認の境界を skill に置くと、読まれない session が出る |
| [AGENTS.md](https://agents.md/) | 決まった形は無く、新しい仲間に伝えることを書く。build・test の command、PR の決まり、安全の注意を置く | 入れ子の AGENTS.md: 1 つの app で要らず、root でない AGENTS.md は保護の path（D-185） |
| [Writing an effective AGENTS.md](https://aaif.io/blog/writing-an-effective-agents-md) | 行動を変える指示だけを残す。今ある文書を写さず link する。食い違える 2 つの置き場を持たない。人の承認が要る操作を書く。file を強制の唯一の手段にしない。古くなった指示を消す | template の見出しを全部埋めること。効果を自分の agent で測ること（頁は研究の結果が割れていると書く）は、この lane では測らない（未実測） |
| [What to include](https://mintlify.com/agentsmd/agents.md/guides/what-to-include) | 読めなかった。`WebFetch` が HTTP 410 Gone を返し、親の `https://mintlify.com/agentsmd/agents.md` も 410 だった（2026-12-15） | 採否なし。発注に書かれた要旨（推測できない事実・command・PR の決まりを短く、細部は link といつ読むかの 1 行）は上の 4 頁と重なるので、それで代える |

決めたこと:

1. 保護の 6 か所は入口の file（AGENTS.md）に残し、細部を別の file へ移さない。理由は 3 つある。まず、委任（D-185）は入口の file を常設の委任から外していて、D-185 の Guarantee range は「項目ごとの印の外に食い違う項目を足す道」を、この除外と Safety の 1 文で扱うと書いている。承認の境界の細部を入口でない file の印へ移すと、その隣に食い違う文を足す PR が、R1 の常設の委任で owner の承認なしに merge できるようになり、守りが 1 つ減る。それを防ぐには委任の除外に新しい file を足す必要があり、それは承認の線の変更になる。次に、承認の境界は毎回の session で効く規則で、手本（aaif）も人の承認が要る操作を AGENTS.md に書くとしている。最後に、移さなければ helper の定義の付け替えが要らない。
2. 新しい文書を作らない。外へ出すのは K4（`.codex/README.md`）と、消す W9・C1・C2 だけにする。
3. DEV_WORKFLOW の Verification Gates の command の表は AGENTS.md へ動かさない。動かすと、表の直しが入口の file の変更になって R1 の常設の委任から外れ、owner の承認が要るようになる（承認の線が変わる）。表を 2 か所に持つのも、手本（aaif）が避けるとする形だ。そこで AGENTS.md の Commands は、今 AGENTS.md にある command の事実（docs の検査・`cargo slot`・hosted の run の使い方）を 1 か所に集め、ほかは表への link といつ読むかの 1 行で済ます。
4. owner への問いの書き方は CLAUDE.md に置く（D-179 のまま）。AGENTS.md の A3 は Human Gate に添える中身（判断事項・確かめた事実・選べる道の全部・推奨とその確かさ）で、両方の agent に効く安全の境界（D-098 の Human Gate）なので、AGENTS.md の印の中に残す。2 つは重なっていない。A3 が中身を決め、CLAUDE.md が Claude の書き方を決める。
5. TD-1502 の文は、承認の境界の「GitHub への書込み」の項目に次のとおり置く。括弧の中の「helper の record」の所は、Q1 の答えで変わる。
   - 「PR のレビューの依頼は、その PR への指摘の投稿を含む。この repo の PR への comment（issue comment。review の報告・helper の record・Writer の記録を含む）は、Coordinator が承認なしで書いてよい（TD-1502）。label・thread の状態・Ready・merge・close は、別の明示の承認に従う。」
   - ここでの comment は PR の会話の issue comment を指し、GitHub の正式な PR review（`gh pr review`）は含まない。helper は本文のある PR review を数えていて（merge-evidence の実行手順の `PR_REVIEWS`）、今の head にそれがあると同期の record が止まる（対応表の A7d）。だから PR review は、今のとおり review の依頼の範囲の指摘にだけ使う。Issue（PR でないもの）への書込みは、今のとおり外部への書込みとして承認が要る（A2）。comment の削除と他人の comment の編集も今のまま。

owner に諮る所（今の文・変えた後の文・理由）: 組み直しの中で、TD-1502 のほかに意味を変えたほうがよいと思った所は無かった。TD-1502 の読み方で 1 つだけ、owner に聞く所がある。

- Q1: helper の record を、Coordinator が承認なしで書いてよいか。TD-1502 の列にある「helper の record に添える comment」は、record が書く専用の comment そのものとも、record に添えて置く別の comment とも読める。どちらに読むかで、merge-evidence の 2 文と、上の TD-1502 の文の括弧の 1 語が変わる。
  - 今の文: 実行手順「以下のrecord/Ready/mergeはその操作のowner指示を得てから実行する。」と、状態と非CI記録「commentへの書込みは当該PRの記録更新の明示承認範囲で行う。」
  - 案 A（推奨）: 実行手順を「以下の Ready・merge は、その操作の owner の承認を得てから実行する。record は Coordinator が承認なしで書く（TD-1502）。」にし、状態と非CI記録の文を消す。TD-1502 の文の括弧は「helper の record」のまま。
  - 案 B: record は今のまま owner の指示を得てから書く。実行手順の文は変えず、状態と非CI記録の文を「record の専用 comment への書込みは、当該 PR の記録更新の明示承認の範囲で行う。」にする。TD-1502 の文の括弧は「helper の record に添える comment」にする。
  - 推奨の理由: record は PR への comment なので、書いてよいかは TD-1502 が決めた範囲に入る。record の中身の正しさは helper が確かめている（capture の head との照合、evidence が空でないこと）。また、manual は L3 ほかの確かめと承認をまとめた結果であることと、`r4` にはその head の明示の承認が要ることは、merge-evidence の状態と非CI記録の文が今のまま持つ。ただし、どちらの読み方が owner の意図かは、まだ確かめていない。
  - 聞く時: 計画の review の後、計画を固定する前に Coordinator が owner に聞く。答えと日付をこの項目に書いてから `scripts/plan-approve.sh` を回す。

前提・制約と延期した design gap:

- 常設の委任の前の「変えた path を 1 つずつ classifier に渡す」確かめは、手順の文のまま残す。helper に移せば文が要らなくなるが、helper の判定を変える別の lane になる（非目的）。
- 行数・byte の検査は足さない。目安は目的でなく、手本（best-practices）も、人が刈るための道具（`/doctor`）を挙げるだけで強制を勧めていない。
- 並走の lane が AGENTS.md・decision-log・merge-evidence を同時に変えたら、Wave Operation の one-writer に従い、後に merge する側が単段の同期で取り込む。起票の時点で open の PR（#391・#394・#395）は、この lane の file に触れない（`gh pr view N --json files` で確かめた、2026-12-15）。
- repo の外の手元の checklist と発注の雛形に「PR への comment は承認が要る」と書いた所があれば、merge の後に Coordinator が直す。repo の外なので、この packet の Scope に入れない。
- Claude Code の tracked の設定（`.claude/settings.json`）に `gh` の許可の行は無い（`git show HEAD:.claude/settings.json` に `gh ` の行が無い、2026-12-15）。TD-1502 のために設定を変える所は無い。

絶対保証（cannot happen / always happens）の例外と抜け道:

- helper の印の検査は packet なしの道でだけ動き、この PR（R3 の packet の道）では動かない。組み直しで規則が印の外へ漏れても helper は止めないので、新しい試験（Test Plan の 1 行目）と、Final Review の対応表の照らしで止める。
- 項目ごとの印の外に食い違う文を足す道と、CLAUDE.md の import 先を替える道は、D-185 の Guarantee range のまま残る。入口の file は常設の委任の外で、owner の承認が要る。
- 新しい試験が見るのは、規則ごとに選んだ短い文が印の中に 1 回だけあることまでで、文の意味は見ない。意味は Final Review が対応表で照らす。

判定: ready。ただし Q1 の答えが出るまで計画を固定しない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-034 | AGENTS.md の Session Start（唯一の入口、R3〜R4 の行、fail-closed） | AGENTS.md の Session Start（S1〜S8） | `reading-order-drift.test.sh` の entry contract と、その mutation の fixture | 非対象 |
| D-185 (1) | `scripts/pr-gate.py` の保護の定義（AGENTS.md の 6 つの名・見出し・`section` と `item`） | AGENTS.md の保護の 6 か所（名・見出し・順を保つ）。`pr-gate.py` は変えない | `pr-gate.test.py` の Protected の class（既存）と、足す approval-boundaries の試験 | 非対象 |
| D-185 (3) | AGENTS.md の承認の境界の常設の委任 | A7h〜A7k を子の箇条書きに開き、意味は変えない | 足す approval-boundaries の試験（委任の文が印の中） | 非対象 |
| D-186 (1) | 定義の file の単純な形と普通の行 | AGENTS.md と merge-evidence.md の全部の行 | `pr-gate.test.py` の Protected の単純な形の試験（DEFINED の全 file を読む。既存） | 非対象 |
| D-098 | DEV_WORKFLOW の Workflow State の `stop-cases`（Decision and Approval Boundaries の承認境界を含む安全の境界） | 変えない。AGENTS.md の見出しの名を保つ | 既存の Protected の class（`stop-cases` の本文） | 非対象 |
| D-093 (2)・TD-1502 | AGENTS.md の承認の境界（GitHub への書込み・owner へ送る問い）、merge-evidence の状態と非CI記録・実行手順 | AGENTS.md の A6・A7a、merge-evidence.md の 2 文、inventory-code-review の SKILL、decision-log の D-093 の行 | 足す approval-boundaries の試験（TD-1502 の文が印の中）と AC4 の `rg` | 非対象 |
| D-145 (1)(9)(12) | Session Start・Commands・Memory Model | AGENTS.md の S2・W4・W6・M1 | `reading-order-drift.test.sh` | 非対象 |
| D-062 | DEV_WORKFLOW の Plan Packet Rules（数値の主張） | AGENTS.md の W9 を消す、test-design の SKILL の参照を付け替える | `doc-consistency-check.sh` の PK6（既存） | 非対象 |
| D-127・D-147・D-156・D-175 | AGENTS.md の Working Rules | そのまま（W10〜W14）。D-147 は writer.md・writer-fable.md の写しと同じ文 | 文のみ | 非対象 |
| D-179 | CLAUDE.md の owner への問い、AGENTS.md の A3 | 変えない | 文のみ | 非対象 |
| D-030 | AGENTS.md の npm 供給網ガード | そのまま | 既存の Protected の class | 非対象 |
| MG-D5・MG-D8 | AGENTS.md と DEV_WORKFLOW の直接 UI merge の禁止と残存リスク | W1 をそのまま | `reading-order-drift.test.sh` の merge evidence entry routing | 非対象 |
| HC-D8 | `.codex/README.md` の必要な範囲だけ読む | K4 の 3 点を足す | `codex-safe-wrappers.test.sh`（既存。T12 の生きた file） | 非対象 |
| D-192（新） | decision-log | 置き場の決まり、TD-1502・TD-1503、棄却した案、Q1 の答え | `doc-consistency-check.sh` | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-185: 承認の境界の規則が、組み直しの後も全部印の中にある | 組み直しで規則が別の節や CLAUDE.md へ漏れ、packet なしの R0 で変えられるようになる | unit と CLI（negative） | `test_approval_boundaries_rules_stay_protected`（新） | 対応表の A1〜A9 の規則ごとに選んだ短い文が `approval-boundaries` の印の中に無いか、AGENTS.md に 2 回以上あるか、その文を変えた R0 の PR が `印の範囲の本文が違う（approval-boundaries）` で止まらない |
| 同上（mutation） | 試験が飾りで、規則が漏れても通る | mutation（手元の写しに注入し、commit しない） | 同上 | 手元の写しで TD-1502 の項目を (a) `<!-- /protected -->` の直後の同じ節へ、(b) `## Memory Model` の下へ移した 2 つの版で、試験が red にならない |
| D-185: 名・置き場・見出しが変わらない（付け替えをしない） | 見出しの名を変えて印が定義の節の外になる、名が欠ける | unit | `test_defined_files_hold_every_protected_name`（既存、変えない） | AGENTS.md の 6 つの名のどれかが欠けるか、見出しの列が `PROTECTED` と違う |
| 同上（mutation） | 試験が AGENTS.md の変化に気づかない | mutation（手元の写し） | `test_defined_files_hold_every_protected_name` | 手元の写しで `<!-- protected:approval-boundaries -->` の行を消した版で red にならない |
| 同上（negative） | 変えない 5 つの印の本文を R0 で変えられる | CLI | `test_protected_region_body_change_stops` ほか既存の Protected の試験（変えない） | safety の本文の変更が R0〜R2 で止まらない |
| D-185: helper の定義を変えない | 付け替えが紛れ込む | 差分 | AC3 の `git diff origin/main -- scripts/pr-gate.py` | 差分が出る |
| D-186: 単純な形 | 全角の括弧で始まる行や HTML や fence が入り、packet なしの道の直しが全部 R3 に回る | unit | Protected の単純な形の試験（既存。DEFINED の全 file） | AGENTS.md か merge-evidence.md に単純な形でない行がある |
| D-034 | 入口の R3〜R4 の行か fail-closed が消える | lint と mutation（既存の fixture） | `reading-order-drift.test.sh` | Session Start から R3〜R4 の行か fail-closed が消える |
| MG-D5・MG-D8 | 直接 UI merge の禁止と残存リスクが AGENTS.md から消える | lint | `reading-order-drift.test.sh` の merge evidence entry routing | AGENTS.md に `直接UI merge` か `残存リスク` が無い |
| 既存の試験が引く所 | 見出しや文を変えて既存の試験が落ち、試験を書き換えて合わせる | 回帰 | `bash scripts/tests/run-workflow-tests.sh` | 既存の試験の file に、足す 1 つの試験のほかの差分が要る |
| TD-1502 | 古い「issue comment は別の承認」の文が生きた文書に残る | grep（negative） | AC4 の `rg` | 当たりが 1 件以上ある |
| 移した先 | K4 の 3 点が AGENTS.md からも `.codex/README.md` からも消える | grep | AC6 | `.codex/README.md` に 3 点の文が無い |
| 付け替えた link | `#workspace-access` の link が切れる | grep | AC8 の `rg` | 当たりが 1 件以上ある |

足す試験の形（実装の目安）: Protected の class に置く。対応表の A の行ごとに、その規則に固有で AGENTS.md に 1 回だけ出る短い文を 1 つ選び、`region(AGENTS_TEXT,'approval-boundaries')` の中にあることと、AGENTS.md 全体で 1 回だけ出ることを確かめる。そのうえで文ごとに、その文を変えた AGENTS.md の R0 の PR を既存の `self.stops` で流し、`印の範囲の本文が違う（approval-boundaries）` が出ることを確かめる。選ぶ文は実装の版の本文から取る。mutation の版は手元の写しだけに作り、red の出力を PR の comment に置く。
