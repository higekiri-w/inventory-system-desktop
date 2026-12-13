# Plan Packet: 開発時の安全規則に手順を合わせ、窓を閉じる権限の変更を画面テストに通す

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: AGENTS.md Safety に反する手順の是正と、保護対象の変更分類を含む。2026-12-14 の運用整備の依頼。製品の設計書は調査に限る。

## Goal

Goal Invariant:

### 最小完了条件

- 作業開始から検査・審査まで、既存の安全・承認条件に反する操作を案内しない。窓の終了に必要な権限だけを変えたときも既存の T10 が検査対象になる。

### 失敗定義

- 秘密を含みうるファイルの閲覧や未固定の依存取得を勧める。別の文書が承認・審査の条件を上書きする。権限の変更で画面または従来の Rust 側の検査が外れる。

### 非目的

- 製品・実権限・設計書・依存の変更、検査の免除や結果流用、ほかの領域をまたぐ検査の追加、全資料の改稿、個人設定・外部 Skill の変更。

## Scope

- `.agents/skills/` の各 SKILL.md 本文。varlock は秘密を開かずに扱える範囲へ、setting-up-tauri-projects・listening-to-tauri-events・testing-tauri-apps は導入例と CI の手順を現行の環境構築と npm 規則に合わせる。導入済みの使い方や出典は保つ。
- 同じ場所の inventory-workflow-start・inventory-implementation・inventory-code-review・inventory-operator-ui・systematic-debugging・test-design の各 SKILL.md 本文。重複する作業手順・旧い停止条件・承認を伴う投稿・計画の要否と様式を正本参照へ寄せる。docs/TOOLING_SKILL_COMMANDS.md は旧い入口・検査の複製を整理し、出典と利用条件を区別する。docs/templates/windows-l3.md は配布前に合成入力への応答と表示条件を照らす。手元の発注・記録用の写しは公開せず別途正本と照合する。
- scripts/ci/classify-changes.sh の frontend 判定に `src-tauri/capabilities/default.json` を追加。scripts/tests/classify-changes.test.sh 内の分類例と docs/ci.md の Classifier Contract を同期する。
- 照合のみ。Claude 側の既存リンク、各 Skill の冒頭設定、skills-lock.json、scripts/pr-gate.py、scripts/check-workflow-git.sh、scripts/pre-push.sh、scripts/local-ci.sh、.github/workflows/ci.yml、scripts/ci/check-required-jobs.sh、src/hooks/unsaved-changes-guard-sweep.test.ts。新規のジョブ・生成物・計画以外の文書は足さない。

## Acceptance Criteria

- AC1 対象の本文を対照し、旧版の `cat .env.schema` や版なしの `npx tauri`、依存導入・再構築の不適切な指示が解消する。実際の秘密・環境ファイルには触れない。出典とリンクと冒頭設定を照合する。
- AC2 表示だけの修正、状態変更、復元、修正の再失敗、GitHub 投稿の依頼を例に、発注から失敗時の訂正、審査、owner 判断まで正本と同じ経路になる。合成入力で画面に出ない値を目視の必須にしない。実機合否は owner。
- AC3 `bash scripts/tests/classify-changes.test.sh` が成功。権限ファイルだけでも frontend、rust、generated、traceability、rust_drift が true、不要な workflow・env・unknown・docs は false。通常の Rust ソースだけでは画面検査を増やさず、改名・削除と複合変更でも必要な検査を落とさない。
- AC4 `bash scripts/doc-consistency-check.sh` と履歴・運用回帰が成功。変更前から rust=true の対象に限り frontend を足す。MG-D13 の code 判定、計画承認前の検出と既存の検査の合否条件は変えない。

## Design Readiness

- 正本は AGENTS.md の Session Start・Decision and Approval Boundaries・Safety・npm 供給網ガード、DEV_WORKFLOW の Risk Tiers・Workflow State・Review Rules・L3・Verification Gates、AGENT_OPERATING_MANUAL の座組、ci の Classifier Contract と merge-evidence の MG-D4・MG-D13。既存の規則で足り、分類の差だけ ci に反映する。
- T10 は UI-USW-D5 の 6 の権限ファイルを直接読む。現行の分類は `printf '%s\n' src-tauri/capabilities/default.json | bash scripts/ci/classify-changes.sh --files-from-stdin` で rust=true、frontend=false。権限を消す変更を入力とする反例。権限ファイル自体は編集しない。
- ready。保護の定義・承認・実行環境・公開範囲は不変。文書は命令の整合を扱い、外部配布元や将来の再導入まで保証しない。製品の変更と実機確認は対象外。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-030・Safety | AGENTS.md Safety・npm 供給網ガード | 導入と秘密の手順・一覧 | AC1 旧例の検索と差分確認 | 製品変更なし |
| D-034・D-098・D-145・D-185 | Session Start・承認境界・Risk Tiers・Workflow State・Review Rules・座組 | 作業別の手順と参照 | reading-order-drift.test.sh、手順対照 | 同上 |
| L3・D-127 | DEV_WORKFLOW L3・AGENTS.md Working Rules | Windows 配布手順 | AC2 表示条件の机上確認 | 手順のみ |
| MG-D4・UI-USW-D5 | ci Classifier Contract・UI_TECH_STACK 窓を閉じる権限 | frontend の選択と回帰例 | classify-changes.test.sh、T10 | 権限変更なし |
| MG-D13・D-145 | merge-evidence の同期条件・Workflow State | 分類を使う側を照合 | workflow-git-checks.test.sh、pr-gate.test.py、merge-gate.test.sh | 同上 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-030・Safety | 禁止例が残る | 差分・検索 | AC1 | 旧い閲覧・依存追加例を戻す |
| D-034・D-098・D-145・D-185 | 計画や停止を独自に追加 | 机上・CLI | AC2、reading-order-drift.test.sh | R2 にも計画を要求、または無承認の投稿を案内 |
| L3・D-127 | 表示のない値を要求 | 机上 | AC2 | 初回の基準保存だけで精算行の表示を求める |
| MG-D4・UI-USW-D5 | 権限だけの変更を見逃す | CLI | classify-changes.test.sh | 追加前の分類に戻すと frontend が false |
| MG-D13・D-145 | 既存判定が弱まる | CLI | run-workflow-tests.sh | Rust 側の分類や必須ジョブの拒否を失う |
