# 開発ツールとスキルの参照先

対象の作業は [Session Start](../AGENTS.md#session-start) から選ぶ。

| 用途 | 参照先 |
|---|---|
| 初期構築と再構築 | [環境構築](DEV_SETUP_CHECKLIST.md)、[npm 供給網ガード](../AGENTS.md#npm-供給網ガードd-030) |
| 起動・ビルドと検査 | [npm scripts](../package.json)、[Verification Gates](DEV_WORKFLOW.md#verification-gates)、[CI](ci.md)。WSL の cargo は [Workspace Access](../AGENTS.md#workspace-access) に従う |
| 依頼の範囲で品質を確認 | [`/check`](../.claude/commands/check.md)。検査だけの依頼で書き換えない |
| 独立した計画審査を発注 | [`/plan-rally`](../.claude/commands/plan-rally.md)、[座組](AGENT_OPERATING_MANUAL.md#座組) |

## スキルの選択

`.agents/skills/<名前>/SKILL.md` が手順の実体。一部は `.claude/skills/` からも同じファイルを参照する。開始・実装・審査の使い分けは [既存資産 router 表](AGENT_OPERATING_MANUAL.md#4-既存資産-router-表) を参照する。作業者向け画面は inventory-operator-ui、テストの設計は test-design、原因の調査は systematic-debugging を必要なときに使う。製品仕様と安全・承認条件はリポジトリの正本に従う。

## 外部スキルの出典

[skills-lock.json](../skills-lock.json) は導入元の記録。対象の本文にはこのリポジトリ向けの修正がある。更新時は導入例や秘密の取扱いが [Safety](../AGENTS.md#safety) と npm 供給網ガードに合うか確認する。

- `dchuk/claude-code-tauri-skills`
  - calling-frontend-from-tauri-rust
  - calling-rust-from-tauri-frontend
  - configuring-tauri-apps
  - configuring-tauri-capabilities
  - configuring-tauri-permissions
  - debugging-tauri-apps
  - distributing-tauri-for-windows
  - listening-to-tauri-events
  - setting-up-tauri-projects
  - testing-tauri-apps
  - understanding-tauri-architecture

- `obra/superpowers`
  - systematic-debugging
  - test-driven-development

- `wrsmith108/varlock-claude-skill`
  - varlock
