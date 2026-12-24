# ADR Index

New durable architecture decisions should use [../templates/adr.md](../templates/adr.md) and live in this directory.

## Existing Decision Records

- [会計は Square、商品と在庫の台帳はアプリ（D-194）](2026-12-18-square-register.md)。会計、在庫、棚卸し、閉店と導入の設計。実機と店の確認事項を含む。

- [棚卸しの数を計数として残し、在庫数は記録から求め直す（accepted、D-118）](2026-10-16-stocktake-count-placement.md): 計数の置き場、在庫数の求め直し、決まらない記録だけの要再確認、完了と評価額。

ADR-001 to ADR-004 were decided for the previous screens. Their text is only in the branch `keep/old-ui` ([D-200](../decision-log.md)).

| ID | Decision | Now |
|---|---|---|
| ADR-001 | Router selection | Not used (D-200) |
| ADR-002 | Invoke type generation | In force: `src/lib/bindings.ts` is generated from Rust and committed |
| ADR-003 | Query cache strategy | Not used (D-200) |
| ADR-004 | Invoke wrapper | Not used. Commands are called through the generated functions ([UI_TECH_STACK](../UI_TECH_STACK.md)) |

## Rules

- Create a new ADR when a decision changes architecture, workflow gates, data safety, UI framework direction, command wire shape, persistence strategy, or external integration policy.
- Reference ADRs from Plan Packets and source docs when a change depends on the decision.
