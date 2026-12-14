---
name: test-design
description: "Design effective tests before implementation. Use for behavior changes, and especially R3/R4 changes that affect schema, config, runtime behavior, output, policy, metrics, or data safety."
---

# テスト設計

対象の仕様・既存テスト・安全条件を読んでから、[Risk Tiers](../../../docs/DEV_WORKFLOW.md#risk-tiers) に応じて契約と失敗条件を照合する。R0〜R2 は PR 本文、R3/R4 は計画の Design Readiness・Contract Ledger と該当する設計正本を参照する。

## Steps

1. Extract Risk Level.
2. Extract contracts under test from source design docs first, then the PR scope or applicable packet.
3. Extract design decision IDs and source doc sections that the tests should protect.
4. List failure modes.
5. Classify needed tests:
   - contract
   - negative/fail-fast
   - boundary
   - state/policy
   - compatibility/schema
   - main wiring/integration
   - data safety
   - regression
6. Map each failure to the test that would expose it.
7. Propose Red tests.
8. Add mutation-style adequacy questions.
9. List residual test gaps.

## Output

新形式の計画は [Test Plan](../../../docs/templates/plan-packet.md#test-plan) を使う。[Test Design Matrix](../../../docs/templates/test-design-matrix.md) は旧形式用。計画が不要な変更に表を要求しない。

## Rules

- Do not write implementation code unless explicitly asked.
- Do not invent behavior from the Plan Packet when source design docs are missing or ambiguous; return the work to Design Phase or record the design gap.
- Do not optimize for test count; optimize for test effectiveness.
- Prefer tests that cite spec IDs, design decision IDs, or source doc sections when the touched area has traceability.
- Every important test should state what broken implementation it catches.
- Accepted P1/P2 fixes are pinned per `docs/code_review.md` `## Same PR vs Follow-up` (a test that fails on the pre-fix code).
- Test Plan・Test Design Matrix の数値の主張（duration / count / percentage / threshold）は測定コマンドと出力を併記するか、明示的に `未実測` とタグ付けする（D-062、AGENTS.md の数値主張規則と同一趣旨）。
