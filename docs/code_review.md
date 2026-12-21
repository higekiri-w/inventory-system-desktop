# Code Review Overlay

レジの切替に伴う読み替えは [D-194](adr/2026-12-18-square-register.md)。旧レジの形式に対応する確認は、会計・支払い・返金の照合、数量の単位、重複と再開、商品送信の結果に読み替える。審査の条件は変えない。

Use this alongside [quality/review-checklist.md](quality/review-checklist.md). The checklist defines the inventory-specific categories; this file defines review discipline and escalation.

## Source Order

関係する設計正本から契約を確認し、live code・diff・tests・生成物と照合する。対象に応じて ARCHITECTURE / FUNCTION_DESIGN / DB_DESIGN / SCREEN_DESIGN / UI_TECH_STACK の該当節を選び、無関係な設計書の全文を読む順序にはしない。

Risk / workflow が関係する場合は project-profile / DEV_WORKFLOW、R3/R4 は対象packetの Design Readiness を確認する（R0〜R2 は packet が無く PR body の 5 行。D-145）。作者の説明・validation log・AIコメントは現物で検証するclaimであり、sourceの代用にしない。durableな設計判断がPlanだけにある場合は、明示されたdesign-only scopeや具体的なfollow-upがなければdriftとして扱う。

店の事実は [Source Index](DEV_WORKFLOW.md#source-index) に従う。手元で根拠を確認できない場合は、判定に影響する点を Coordinator に返す。

## Blocking Review Focus

- Bugs, behavioral regressions, data loss, unsafe defaults, or broken runtime paths.
- Drift from `UI -> CMD -> BIZ -> IO/MNT`.
- CMD gaining business rules, UI duplicating BIZ rules, or IO/MNT leaking higher-layer error types.
- SQLite schema, migration, FK/CHECK/index, transaction, or stock consistency drift.
- POS CSV parsing, CP932/NEL handling, JAN normalization, negative return handling, duplicate import, or rollback drift.
- PLU file format, encoding, dirty/exported state, register workflow messaging, or 5000 PLU limit drift.
- Tauri command argument/return shape, `CmdError`, tauri-specta registration, or `src/lib/bindings.ts` drift.
- Report CSV schema, BOM/encoding, filename, or export UX contract drift.
- UI route/search state, daily operator workflow, Japanese labels, query invalidation, import/unsaved guards, or Windows native behavior drift.
- Missing tests for changed contracts, negative paths, compatibility, data safety, or main wiring.
- 保守者として読めるか（命名、理由の comment、賢い圧縮より退屈な構造、関数の長さ）。読めない変更は P2（owner 2026-09-07）。
- 作り込みすぎ（既にある helper・標準機能の再実装、使わない柔軟さ、実装が 1 つの抽象、承認済みの要件に無い依存・推測の機能。D-147）。finding は削る所と置き換えを名指し、同じ振舞いと安全が保てる根拠を添える。重大度は P3。作り込みすぎだけを理由に P2 にしない（保守者が読めない具体〈どこが・なぜ〉を示せるときは上の P2 の規則による）。

## Finding Severity

| Severity | Use when |
|---|---|
| P1 | Data loss, destructive behavior, committed secret/store data, broken default runtime, unsafe schema/runtime break. |
| P2 | Contract violation, missing critical test, misleading UI/report/output, layer-boundary drift, data safety gap, compatibility break. |
| P3 | Non-blocking robustness, docs/status drift, maintainability, small test clarity issue. 保守者が読めない変更は P2（Blocking Review Focus）。 |

Risk tier describes the change. Severity describes each finding.

## Verification Rules

実装後の状態は helper status と [MG-D5〜D8](agent-guidance/merge-evidence.md) の server record・CI で確認し、record の対象 head/base、broad/closure、manual/R4、実効 rules を検査する。reviewer は専用 record を編集しない。

Review entry（読む範囲）: 初回の review は、触れた設計正本の契約を直接読む。発注書が読む範囲を指定した review（例: Codex の review-only 発注）は、その範囲から始め、Session Start の全体の読書経路は踏まない。具体的な欠陥の根拠があれば範囲の外も読み、理由を報告に書く。修正の確認（closure）は、前回の findings・修正差分・影響する契約と test から始め、新しく影響する振舞いか具体的な欠陥の根拠があるときだけ広げる。重大度と出力形式は、読む範囲に関わらずこの文書に従う。Contract Audit と gate の証拠は省かない。Double Audit の本数と review の段の終わり方は [DEV_WORKFLOW Review Rules](DEV_WORKFLOW.md#review-rules)。

- 判定（finding と、問題が無いという判定の両方）の前に、主張ごとに実測（command と出力）か反例の操作列を示す。実測していない主張は `未実測` と書く。
- P1 must include direct evidence: file/line, command output, schema contract, or reproducible path.
- Split the problem claim from the suggested fix. A weak fix idea does not weaken a real finding.
- Search for drift before final review when renaming or changing a contract:
  `rg -n "<old-term>|<new-term>|<related-term>" docs src src-tauri scripts`.
- Check generated bindings after command or DTO changes.
- Check active plans with `bash scripts/doc-consistency-check.sh --target plan` when workflow artifacts changed.
- For R3/R4 work, check whether Design Phase completed before implementation: source design docs are cited as sufficient or updated in the same PR. For R2 (packet なし), check that the Risk is right (not a stateful screen, migration, dependency, or contract change).
- For R3/R4 work, check the `Contract Ledger` (old packets: `Design Intent Trace` and `Trace Matrix`): contract / design decision IDs, source design sections, implementation targets, and test targets should be connected.
- Treat Plan Packet-only design rationale as drift when it is durable and absent from source design docs, `docs/decision-log.md`, or ADRs.
- For UI changes affecting operator flow, state whether Windows native L3 verification is required.
- data safety の review では `git status --short` を見て、実 POS / 店舗の成果物が ignored のままかを確かめる。
- Before claiming that a file is absent, stale, duplicated, or divergent, confirm its file type with `git ls-files -s` (mode `120000` is a symlink) or `eza -l` (the symlink arrow). A static `git log` or a line-count difference in `diff --stat` is not evidence of a duplicate by itself.
- Closure of an accepted P1/P2 confirms its pin: the pinning test (or L3 item / sweep) is in the diff and reverting the fix turns it red. A missing pin keeps that finding open; it is not a new finding.
- closure の固定の問いと段の終わり方は [DEV_WORKFLOW](DEV_WORKFLOW.md#review-rules) の Review Rules（D-185）。

## Same PR vs Follow-up

Fix in the same PR:

- Broken behavior introduced by the PR.
- Source-of-truth or generated-file drift created by the PR.
- Missing tests for the changed contract.
- Data safety or layer-boundary gaps.
- Review findings that block a correct merge.
- Pin each accepted P1/P2 finding whose fix changes behavior an automated test can observe (product runtime or workflow scripts) with a test that fails on the pre-fix code and passes after the fix, and report the red→green commands. When no automated test can observe it (visual, Windows native, hardware), add an L3 checklist item instead; docs-only findings go through the drift-fix sweep. Do not weaken an existing test to get green; when no test can be added, stop and report why instead of fixing.

Track as follow-up:

- Existing unrelated debt.
- New feature expansion outside the Plan Packet.
- Optional polish that does not affect the changed contract.
- Tooling improvements discovered while reviewing but not needed for this merge.

## Final Review Protocol

- Use [templates/subagent-review-packet.md](templates/subagent-review-packet.md) for review orders (R3/R4 and the R2 差分の review).
- The reviewer is read-only and findings-only.
- The implementer verifies every finding independently before fixing, rejecting, or deferring.
- 言葉を足す修正案は、足さないと実際に起きる具体の失敗（どの agent・run・操作で何が起きるか）を示せるときだけ受ける（D-156）。

## External PR Review Request

外部 reviewer（Codex 等）へ PR review を依頼するときは、次を渡す。

- PR context: Repo / PR / Title / Branch / Commit。
- In scope と Non-scope。
- Critical Contracts（対象 PR で壊してはならない契約）。
- 作者の検証結果。reviewer はそれを claim として扱い、現物で確かめる。

reviewer は実装しない。findings first で返し、style・命名・将来の拡張・明示された non-scope で block しない。重大度・closure・出力形式はこの文書の他の節に従う。

## Output Shape

Lead with findings. finding ごとに確信度を添える。

```md
## Findings
- P2（確信度: 高）- path:line - issue / impact / smallest safe fix

## Verification Performed
- command -> result

## Residual Risks
- risk or test gap
```

If no blocking issue is found, say `No blocking findings.` and list remaining test gaps or residual risks. 必要な時だけ unresolved questions / verification gaps / merge-split judgment を付け、findings を複数の要約節で繰り返さない。
