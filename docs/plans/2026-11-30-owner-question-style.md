# Plan Packet: owner への問いの書き方を CLAUDE.md に入れ、Human Gate の提示の順を整える（D-179）

wave に属さない単独の lane。出所は owner の決定（repo 外の回答台帳 TD-969、2026-11-30）: 判断を聞くときの書き方の 4 項目を `CLAUDE.md` に入れ、`AGENTS.md` とぶつかる所は「やりたいことを汲んで整える」。ぶつかる所は `AGENTS.md` の Decision and Approval Boundaries の Human Gate の項目（:43）の第 1 文で、決まった順（確認済み事実 → 未解決 gate → 選択肢 → 条件付き推奨）で並べる形が、4 項目の「文章でつなげ、帳票のように並べない」「差のあるときだけ箇条書きで比べる」とぶつかる。汲む中身は、`AGENTS.md` の側の芯（冒頭に判断事項、選べる道を省かない、推奨の確度の区別、前提の判断の前に下流を確定扱いしない）を残し、並べる順と、選択肢を冒頭に置く決まりだけを外すこと。

## Workflow State

- Risk: R3
- Plan Commit: d3b370ce64d3c31870849f6541f7e8473c146226
- Amendments: none

## Risk

Risk: R3

Reason:
`AGENTS.md`・`CLAUDE.md` は classifier が `docs=true workflow=true` を出す手続きの正本で、R2 にできない（`printf '%s\n' AGENTS.md CLAUDE.md docs/decision-log.md docs/plans/2026-11-30-owner-question-style.md | bash scripts/ci/classify-changes.sh --files-from-stdin`、2026-11-30。`docs/DEV_WORKFLOW.md` の Risk Tiers。前例 PR #314 の `docs/plans/2026-11-27-natural-result-principle.md`）。

## Goal

Goal Invariant:

### 最小完了条件

- `CLAUDE.md` に「## owner への問い」の節があり、判断を聞くときの書き方の 5 項目（文章でつなげる、軽い確認は 1 行目に要点、一次情報をそのまま添える、差のあるときだけ箇条書きで比べる、おすすめの確かさを日本語で言い表す）を引ける。
- `AGENTS.md` の Human Gate の項目が、冒頭に判断事項を示し、確認済みの事実・選べる道の全部・条件付きの推奨とその理由を添えて owner の選択を待つ形（並べ方は問わない）になり、推奨の確度の区別と、前提の判断の前に下流を確定扱いしない決まりを残す。
- `docs/decision-log.md` の末尾に D-179 があり、その理由と出所を引ける。

### 失敗定義

- S2 の後に、判断事項を冒頭に示さない・選べる道を省く・推奨の確度を区別しない・前提の判断の前に下流を確定扱いする読みを許す（承認の境界が緩む）。
- `CLAUDE.md` の 5 項目と `AGENTS.md` の Human Gate の項目が、同じ問いに別の並べ方を求めたまま残る。

### 非目的

- Codex 側の書き方（`docs/agent-guidance/`。4 項目を共通の決まりにしない。D-179 の Alternatives）。
- owner への問い合わせの範囲・中継・委任（:48 以降の項目）、店主への問い（Issue に書かない決まり）、コピペ物の書き方（`CLAUDE.md` の「長い作業の報告」の節）。
- 過去の packet・`docs/archive/**` の「確認済み事実:」の見出し（履歴）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

- S1 `CLAUDE.md`: 「## 長い作業の報告」の節の直後（「## 座組と effort」の前）に次の節を 1 つ足す。

  ```markdown
  ## owner への問い

  - 判断を聞くときは、今どうなっているか・何を決めてほしいか・おすすめと理由を、自然な日本語の文章としてつなげて書く。項目名を見出しにして帳票のように並べない。
  - 軽い確認は、最初の 1 行で何を決めてほしいかを出し（おすすめがあれば添える）、背景と理由を 2〜3 文にまとめる。
  - 判断のもとになる一次情報（原文・実測・出所）は、省いたり AI の言い換えだけに丸めたりせず、そのまま添える。要約だけだと owner が別の観点から判断できなくなる。repo に残す文では、owner の所感の原文は回答台帳の ID で引く。
  - 費用・時間・取り返しのつかないリスクなど、選択肢で大事な違いがあるときだけ「選ぶと起きること」を箇条書きで比べる。選択肢に共通する事項は、比べる箇条書きから省く（「追加費用はかかりません」など）。
  - おすすめの確かさ（AGENTS.md の confirmed / candidate / precondition-dependent）は、文の中では「確定」「候補」「前提しだい」と言い表す。
  ```

- S2 `AGENTS.md` Decision and Approval Boundaries の Human Gate の項目（:43）: 第 1 文だけを置き換える。第 2 文以降（推奨の確度の区別、前提の判断の前に下流を確定扱いしない）は変えない。
  - 今: 「未解決 Human Gate は冒頭に判断事項と全ての選択肢を示し、確認済み事実 → 未解決 gate → 選択肢 → 条件付き推奨の順で提示して owner の選択を待つ。」
  - 後: 「未解決 Human Gate は冒頭に判断事項を示し、確認済みの事実・選べる道の全部・条件付きの推奨とその理由を添えて owner の選択を待つ（並べ方は問わない。Claude の書き方は CLAUDE.md）。」
- S3 `docs/decision-log.md`: 末尾（この clone の `origin/main` `2e688957` の最後の見出しは `## D-175`）に次の D-179 を足す（D-174〜D-178 は走っている lane が予約）。file の末尾は D-179 の Revisit の行と改行 1 つで終え、空行を足さない。

  ```markdown
  ## D-179: owner への問いの書き方を CLAUDE.md に置き、Human Gate の提示から並べる順の決まりを外す（2026-11-30）

  - Status: accepted（owner の決定、repo 外の回答台帳 TD-969）
  - Context: owner は、判断を聞くときの書き方（文章でつなげて帳票のように並べない、軽い確認は 1 行目に要点、一次情報をそのまま添える、差のあるときだけ選ぶと起きることを箇条書きで比べる）を CLAUDE.md に入れ、AGENTS.md とぶつかる所はやりたいことを汲んで整えると決めた（TD-969 の要旨）。owner の文の「（またはおすすめ）」は、Human Gate の冒頭の判断事項と両立させるため「おすすめがあれば添える」にした（Coordinator）。ぶつかる所は AGENTS.md の Decision and Approval Boundaries の Human Gate の項目で、確認済み事実 → 未解決 gate → 選択肢 → 条件付き推奨の順で並べる決まりが、文章でつなげる書き方と、選択肢に共通する事項を省く書き方を許さなかった。
  - Decision: CLAUDE.md に「owner への問い」の節を足し、owner の 4 項目と、Coordinator が足した 1 項目（おすすめの確かさを文の中で「確定」「候補」「前提しだい」と言い表す）を置く。AGENTS.md の Human Gate の項目の第 1 文を「冒頭に判断事項を示し、確認済みの事実・選べる道の全部・条件付きの推奨とその理由を添えて owner の選択を待つ（並べ方は問わない）」に置き換える。冒頭の判断事項、選べる道を省かないこと、推奨の確度の区別（confirmed / candidate / precondition-dependent）、前提の判断の前に下流を確定扱いしないことは変えない。外すのは並べる順と、選択肢を冒頭に置く決まりだけ（選べる道は全部を添える）で、承認の境界は緩めない。
  - Why: AGENTS.md の側の芯は owner が選べるための中身で、並べる順はその手段にすぎない。順を外せば、中身を落とさずに owner の求める読みやすい書き方ができる。
  - Alternatives: 4 項目を AGENTS.md に入れて Codex にも当てる（owner は CLAUDE.md に入れると決めた。Codex の書き方は別に観測してから決める）; CLAUDE.md だけに足して AGENTS.md をそのままにする（Claude は AGENTS.md を import して読むので、同じ問いに 2 つの並べ方を求める矛盾が残る）。
  - Revisit: 順を外した後に、owner が判断事項や選べる道を見落とす問いが出たとき、または Codex の問いにも同じ書き方を求めるとき。
  ```

この変更で不要になる記述・条件: 並べる順の決まりの写しを `git grep -n -E "条件付き推奨|全ての選択肢|確認済み事実|未解決 gate|precondition-dependent" -- ':!docs/archive/**' ':!docs/plans/**'` で探した（2026-11-30、`2e688957`）。順の決まりの一致は `AGENTS.md:43` だけで、`docs/AGENT_OPERATING_MANUAL.md`・`.claude/agents/*.md`・`docs/templates/` に写しは無い（`docs/Plans.md`・`docs/backlog.md` の `precondition-dependent`・`candidate` は関門と項目の状態の語で、提示の順ではない）。足す S は無い。

Non-scope: `docs/agent-guidance/`（Codex 側。D-179 の Alternatives）、`.claude/agents/*.md`（D-147 の写しの項目は変えない）、`docs/PROJECT_HANDOFF.md`・`Plans.md`（参照先は変わらない）、過去の packet と `docs/archive/**`。

## Acceptance Criteria

- AC1: `git diff origin/main -- CLAUDE.md` が追加の行だけで、追加が S1 の節（見出しと 5 項目、前後の空行）と一致し、「## 長い作業の報告」の節の後・「## 座組と effort」の前にある。
- AC2: `git diff origin/main -- AGENTS.md` が :43 の 1 行の置換え（削除 1・追加 1）だけで、追加の行が S2 の「後」の文で始まり、第 2 文以降が今の行と同じ。`git grep -n "確認済み事実 → 未解決 gate" -- AGENTS.md` が 0 件。
- AC3: `rg -n "^## D-179" docs/decision-log.md` が 1 件で file の最後の見出し、本文が S3 と一致、`git diff origin/main -- docs/decision-log.md` が追加の行だけ、`tail -c 1 docs/decision-log.md | od -c` が `\n` 1 つで最後の行が空でない。
- AC4: `git diff --check origin/main...HEAD` が出力なし。
- AC5: `bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-11-30-owner-question-style.md` が ERROR なし、`bash scripts/check-workflow-git.sh` が OK。

## Design Readiness

- 引用する設計正本（節まで）: `AGENTS.md` Decision and Approval Boundaries の Human Gate の項目、Working Rules「継ぎ足さない（D-127）」「owner の所感は原文で扱う（D-127）」、`CLAUDE.md`「長い作業の報告」、`docs/DEV_WORKFLOW.md` Risk Tiers。
- 必要な設計成果物: S1・S2・S3 を本 PR で直す（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-179。
- 前提・制約と延期した design gap: Codex 側の書き方は扱わない（D-179 の Revisit）。
- 安全の境界: 「継ぎ足さない（D-127）」は Decision and Approval Boundaries を安全の境界に挙げるので、本 lane は通常の packet・PR の経路で直し、S2 は並べる順と選択肢を冒頭に置く決まりだけを外して、判断事項を冒頭に示す・選べる道を省かない・推奨の確度を区別する・前提の判断の前に下流を確定扱いしない、の 4 つを残すので承認の境界を緩めない。
- 絶対保証の例外と抜け道: 主張しない。文の規則で、機械で検査しない。
- owner に決めてもらう事項: 無い。owner が TD-969 で決め、S1〜S3 の文は Coordinator の案。
- L3: 無し（docs だけ）。
- 判定: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| Human Gate の提示 | AGENTS.md Decision and Approval Boundaries | S2 | 非対象（文。AC2） | 非対象（docs だけ） |
| owner への問い（新設） | CLAUDE.md | S1 | 非対象（文。AC1） | 非対象 |
| D-179 | `docs/decision-log.md` | S3 | 非対象（文。AC3） | 非対象 |
| D-127（継ぎ足さない・安全の境界） | AGENTS.md Working Rules | 変えない（本 lane は packet・PR の経路） | 非対象 | 非対象 |
| D-127（owner の所感は原文で扱う） | AGENTS.md Working Rules | 変えない（S1 の一次情報の項目は同じ向きで、repo に残す文では原文を回答台帳の ID で引くと項目の中に書く） | 非対象 | 非対象 |
| コピペ物の書き方（D-127） | CLAUDE.md「長い作業の報告」 | 変えない（S1 は判断の問いに限る） | 非対象 | 非対象 |
| Risk Tiers | `docs/DEV_WORKFLOW.md` | 変えない（本 packet の Risk） | 非対象 | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| docs の形 | packet・link・decision-log の形が壊れる | CLI（既存） | `scripts/doc-consistency-check.sh`（全体と `--target plan`） | packet の節や decision-log の見出しを壊す |
| 計画の先の実装 | 計画の固定の前に S1〜S3 が入る | git（手順。`scripts/check-workflow-git.sh` は 3 file を先走りの対象にしないので根拠にしない） | 固定の前: `git diff origin/main...HEAD -- AGENTS.md CLAUDE.md docs/decision-log.md` が空。固定の後: `git diff origin/main...<Plan Commit> -- AGENTS.md CLAUDE.md docs/decision-log.md` が空で、`git log --first-parent --oneline <Plan Commit>..HEAD -- AGENTS.md CLAUDE.md docs/decision-log.md` に実装の commit がある | `Plan Commit: pending` のまま 3 file を変える、または 3 file の変更が Plan Commit より前に入る |
| 順の決まりの削除 | 旧い順の決まりが残る | CLI | `git grep -n "確認済み事実 → 未解決 gate" -- AGENTS.md CLAUDE.md` | S2 の後も旧い第 1 文が残る |
| 空白 | 末尾の空白・空行 | CLI（既存） | `git diff --check origin/main...HEAD` | 行末の空白や末尾の空行を足す |
