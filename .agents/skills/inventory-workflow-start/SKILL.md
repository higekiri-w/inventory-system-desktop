---
name: inventory-workflow-start
description: Route inventory-system development starts and resumes to the applicable workflow. Use when choosing the next development step; standalone questions and reviews use their own route.
---

# Inventory Workflow Start

[AGENTS.md の Session Start](../../../AGENTS.md#session-start) に従い、依頼に合う入口と次の行動を選ぶ。ここに読書順序・phase 表・gate を複製しない。

- [Risk Tiers](../../../docs/DEV_WORKFLOW.md#risk-tiers) で影響を分類し、[Source Index](../../../docs/DEV_WORKFLOW.md#source-index) で判断に必要な正本を選ぶ。R0〜R2 に無関係な packet を適用しない。
- R3/R4 の再開は [Workflow State](../../../docs/DEV_WORKFLOW.md#workflow-state) と対象 PR の status を照合する。Plan Commit の SHA だけで実装済みとは判断しない。最新の承認版と変更案の差、未解決の設計・承認、既に通った工程を分ける。
- 設計不足は [Design Phase](../../../docs/DEV_WORKFLOW.md#design-phase-rules) で解消し、計画の固定前は実装へ渡さない。役割と利用不能時の対応は [Agent Operating Manual](../../../docs/AGENT_OPERATING_MANUAL.md#3-role-assignment役割割当の制約とavailability) を参照する。

## Handoff

- 実装: `inventory-implementation`。この repo では generic `implementation` を重ねて実行しない。
- operator UI: `inventory-operator-ui`。製品の表示・操作契約を優先する。
- review: `inventory-code-review`。初回監査と既存指摘の closure を区別する。

進捗は必要な現在地・次の行動・未解決判断を短く共有する。承認依頼は [承認依頼](../../../docs/DEV_WORKFLOW.md#承認依頼)、完了は [Done Definition](../../../docs/DEV_WORKFLOW.md#done-definition) に従う。固定の kickoff/final テンプレートを全依頼に出力しない。
