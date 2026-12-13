---
name: inventory-operator-ui
description: "Use instead of generic frontend-design/web-design-guidelines when designing, implementing, or reviewing operator-facing UI in inventory-system, especially stock status, tables, badges, filters, summary cards, active states, Japanese labels, readability, accessibility, or Windows native L3 for a non-IT older store operator. Read SCREEN_DESIGN, UI_TECH_STACK, quality/review-checklist, and the relevant function design; prioritize business readability over visual novelty; forbid color-only state encoding."
---

# 在庫管理画面の操作性

[Session Start](../../../AGENTS.md#session-start) と [Risk Tiers](../../../docs/DEV_WORKFLOW.md#risk-tiers) に従い、対象画面の仕様と [デザインシステム](../../../docs/design-system/README.md) を優先する。次の観点は仕様の代わりにしない。

## 操作を確かめる

- 店で繰り返す作業について、説明を読まずに入口と次の操作を見つけられるか、キーボードで進めるかを確かめる。状態を変えた後も、解除・訂正・別の候補への切替に手が届くことを確認する。
- 絞り込み候補がマスタ全体から来るか、現在の結果から来るかを確認する。選ぶとその候補だけになり、直接切り替えられなくなる例を試す。
- 状態は色だけに頼らず、日本語の文言や形、位置、アイコンを用途に応じて組み合わせる。文言・役割・値をテストし、色のクラス名だけで合格にしない。
- 共通の表示倍率や幅で、隣の列と見分けられるか、重要な値を確認できるかを確かめる。[商品一覧](../../../docs/function-design/50-ui-product-list.md) の JAN は先頭の 0 を含む全桁を保つ。
- 見やすさを目的とする変更は該当の DSR を確かめ、なければ先に設計する。近くの画面と既存の共通部品を基準にし、差が必要な理由を示す。装飾のために依存を増やさない。

報告は変更に関係する画面・操作、検証結果、残る [目視・実機確認](../../../docs/DEV_WORKFLOW.md#l3) を示す。状態を読めない、区別できないという実機の問題は機能上の指摘として扱う。
