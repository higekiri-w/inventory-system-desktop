# ADR Index

New durable architecture decisions should use [../templates/adr.md](../templates/adr.md) and live in this directory.

## Existing Decision Records

- [会計は Square、商品と在庫の台帳はアプリ（D-194）](2026-12-18-square-register.md)。会計、在庫、棚卸し、閉店と導入の設計。実機と店の確認事項を含む。

- [棚卸しの数と売上の前後を精算の並びで決め、在庫数は記録から求め直す（accepted）](2026-10-16-stocktake-count-placement.md): 計数の置き場（日付と精算の並び）、在庫数の求め直し、決まらない記録だけの要再確認、Z004 の精算回数による識別と欠けの知らせ、完了と評価額。D-118 の design 出力（実装の状態は ADR の Status の節）。
- [棚卸しと後着売上の時点証拠（superseded）](2026-09-18-stocktake-time-evidence.md): 計数窓、資料受領、判定不能からの再実測、取消と移行。㉗のdesign出力。2026-10-16 に上の ADR（D-118）へ置き換えた。
- [旧棚卸しとZ004業務commit・取消の一時停止（superseded）](2026-09-23-legacy-stocktake-z004-write-stop.md): 5 つの BIZ 入口の停止、既存 kind の停止 error、旧本体の保持、画面の案内と無効化、再現 fixture。㉘ runtime ①。2026-10-23 に D-118 の runtime の b1 で解除し、上の ADR へ置き換えた。

ADR-001 to ADR-004 are kept in [UI_TECH_STACK](../UI_TECH_STACK.md).

| ID | Decision | Section |
|---|---|---|
| ADR-001 | Router selection | §7.1 |
| ADR-002 | Invoke type generation | §2.5 |
| ADR-003 | Query cache strategy | §2.5 |
| ADR-004 | Invoke wrapper | §2.5 |

## Rules

- Create a new ADR when a decision changes architecture, workflow gates, data safety, UI framework direction, command wire shape, persistence strategy, or external integration policy.
- Reference ADRs from Plan Packets and source docs when a change depends on the decision.
