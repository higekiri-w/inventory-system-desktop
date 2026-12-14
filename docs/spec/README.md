# Spec Index

This directory is the workflow-facing spec index for inventory-system. It does not duplicate product truth. The current source documents remain authoritative.

## Current Source Documents

| Area | Source |
|---|---|
| Requirements inventory and traceability | [要件一覧](requirements.md) ・ [要件と設計・試験の対応表](../function-design/90-traceability.md) |
| Requirements coverage | [requirements-coverage.md](requirements-coverage.md) |
| Architecture and task IDs | [../ARCHITECTURE.md](../ARCHITECTURE.md), `docs/architecture/` |
| Function contracts and DTOs | [../FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md), `docs/function-design/` |
| SQLite schema and persistence | [../DB_DESIGN.md](../DB_DESIGN.md), `docs/db-design/` |
| Screen behavior | [../SCREEN_DESIGN.md](../SCREEN_DESIGN.md) |
| UI technology and visual rules | [../UI_TECH_STACK.md](../UI_TECH_STACK.md) |
| Design decisions | [Decision log](../decision-log.md), [ADR index](../adr/README.md) |
| Development workflow | [../DEV_WORKFLOW.md](../DEV_WORKFLOW.md) |

## Promotion Rules

- [設計の記述方針](../DOC_STYLE_GUIDE.md#設計に残す情報) に従い、実装後も守る条件と判断を [該当する設計正本](../DEV_WORKFLOW.md#design-phase-rules) に残す。過去の判断は [決定の状態と改訂範囲](../decision-log.md#status-の書き方) を確認する。
- 計画書は統合後も元の場所に残す。計画・未決判断・証跡の置き場は [Artifact Map](../DEV_WORKFLOW.md#artifact-map) に従う。
- Use this directory for future split spec files only when a source document becomes too large or when a stable contract needs its own home.
- Do not copy full sections from existing design docs into this index. Link to the source instead.

## Contract Labels

Plan Packets may use existing requirement and design IDs directly:

- `REQ-*`, `SP-*`, and `QR-*` from [requirements-coverage.md](requirements-coverage.md) and the linked screen/function docs.
- `UI-*`, `CMD-*`, `BIZ-*`, `IO-*`, and `MNT-*` from architecture/function design.
- DB table and column names from DB design when the contract is schema-level.

When no existing ID fits a workflow-only contract, use a short `WF-*` label in the Plan Packet and promote it later if it becomes durable.
