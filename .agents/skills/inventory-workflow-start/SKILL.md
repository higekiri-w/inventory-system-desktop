---
name: inventory-workflow-start
description: Route inventory-system development starts and resumes to the applicable workflow. Use when choosing the next development step; standalone questions and reviews use their own route.
---

# 作業の開始と再開

[Session Start](../../../AGENTS.md#session-start) の該当する行を使う。[Risk Tiers](../../../docs/DEV_WORKFLOW.md#risk-tiers) と [Source Index](../../../docs/DEV_WORKFLOW.md#source-index) から対象の規則・設計を選ぶ。

再開時は承認された計画と変更案、実装された範囲、未解決の判断を区別する。Plan Commit の SHA だけで実装済みとは判断しない。設計不足は [Design Phase](../../../docs/DEV_WORKFLOW.md#design-phase-rules)、役割と可用性は [運用マニュアル](../../../docs/AGENT_OPERATING_MANUAL.md#座組) を参照する。

## Handoff

- 実装: `inventory-implementation`。この repo では generic `implementation` を重ねて実行しない。
- operator UI: `inventory-operator-ui`。製品の表示・操作契約を優先する。
- review: `inventory-code-review`。初回監査と既存指摘の closure を区別する。

進捗は必要な現在地・次の行動・未解決判断を短く共有する。承認依頼は [承認依頼](../../../docs/DEV_WORKFLOW.md#承認依頼)、完了は [Done Definition](../../../docs/DEV_WORKFLOW.md#done-definition) に従う。固定の kickoff/final テンプレートを全依頼に出力しない。
