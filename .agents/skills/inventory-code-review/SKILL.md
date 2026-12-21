---
name: inventory-code-review
description: Use this skill when reviewing implementation in this inventory management system, specifically to check alignment with architecture, function design, and database design. Combines with the engineering-review skill for general review philosophy.
allowed-tools: Read, Grep, Glob, Bash
---

# 在庫管理システムの審査

[Session Start](../../../AGENTS.md#session-start) の review の行と [重大度・報告形式](../../../docs/code_review.md) に従う。初回は対象の設計正本を直接読み、修正確認は前回指摘・是正差分・影響する契約から始める。

- [設計の参照先](references/source-map.md) と [在庫固有の観点](references/review-checklist.md) を使い、処理・エラー・在庫数と移動履歴の一貫性を照合する。層の境界と復元時の例外は [アーキテクチャ](../../../docs/ARCHITECTURE.md) を参照する。
- R3/R4 の最終審査では [Contract Audit](../../../docs/DEV_WORKFLOW.md#contract-audit-r3r4) と [固定の問い](../../../docs/templates/subagent-review-packet.md) に従う。計画の表にあることだけで、実装・テスト・目視が契約を満たすとは判断しない。
- [承認の範囲](../../../docs/agent-guidance/approval-boundaries.md) を確認する。投稿は GitHub PR のレビュー依頼で許可された指摘だけにする。comment の削除と他人の comment の編集には、別の明示承認が要る。動作確認の投稿はしない。読み取り専任なら投稿せず報告を返す。
