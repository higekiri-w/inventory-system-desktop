---
name: inventory-implementation
description: Implement inventory-system code or documentation changes against its approved scope and source contracts. Reviews alone use the review skills.
---

# 実装と検証

[Session Start](../../../AGENTS.md#session-start) で現在地を確認する。R3/R4 は [Workflow State](../../../docs/DEV_WORKFLOW.md#workflow-state) の承認済み計画と対象版を照合し、計画を固定する前に実装しない。

## Work

- `git status --short --branch` で既存変更を確認し、必要な設計正本と対象のコード・テストを読む。UI / command / DB / workflow のうち関係する境界だけを辿る。
- 値や判定を足す前に、同じ仕様を使う側から定義元を探す。仕様変更で一緒に変わるものは既存の定数・関数・生成経路を使う。値が偶然同じだけのものや、過去の DB 形式を再現する値は分ける。
- 設計が不足していれば [Design Phase](../../../docs/DEV_WORKFLOW.md#design-phase-rules) へ戻る。業務規則は BIZ、CMD は薄く保つ。
- 振舞いの変更は可能な範囲で失敗再現 → 最小修正 → 対象テストの順に進め、意味のある REQ / spec ID を付ける。既存テストを通すために仕様を弱めず、テストの保護はAGENTSのWorking Rulesに従う。
- DTO / command の変更は bindings、route の変更は route tree、REQ の変更は traceability の生成義務を確認する。該当する正本を同じ変更で同期する。
- scope 内で判明した失敗を解消し、許可された完了条件まで進める。追加の仕様判断・破壊的操作・未解決 Human Gate は owner へ返す。

## 検証と引き渡し

対象テストと `bash scripts/local-ci.sh changed` の扱いは [Verification Gates](../../../docs/DEV_WORKFLOW.md#verification-gates) と [CI](../../../docs/ci.md) を確認する。[Draft・Ready・merge](../../../docs/DEV_WORKFLOW.md#draftreadymerge) と [Review Rules](../../../docs/DEV_WORKFLOW.md#review-rules) に従い、独立審査が必要な場合は Draft の対象版を capture してから依頼する。報告には変更範囲、確認した版・結果、残る判断と未確認事項を含める。
