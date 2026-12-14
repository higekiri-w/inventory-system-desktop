# Plan Packet: 開発時の安全規則と独立審査の手順を作業用の案内に反映する

## Workflow State

- Risk: R3
- Plan Commit: ae8ad3651e3595db5e10eea6f2c36770d25de932
- Amendments: none

## Risk

Risk: R3

Reason: AGENTS.md Safety に反する手順の是正と、保護対象の担当定義を含む。2026-12-14 の運用整備の依頼。製品の設計書は調査に限る。

## Goal

Goal Invariant:

### 最小完了条件

- 作業開始から検査・審査まで、既存の安全・承認条件に反する操作を案内しない。初回の独立審査と修正確認を区別し、担当と判断の根拠を該当の正本から得る。

### 失敗定義

- 秘密を含みうるファイルの閲覧や未固定の依存取得を勧める。別の文書が承認・審査の条件を上書きする。

### 非目的

- 製品・実権限・設計書・依存の変更、検査の免除や結果流用、分類器の変更、全資料の改稿、個人設定・リポジトリ外の Skill・skills-lock.json の出典の変更。非公開の手元用資料は別途扱う。

## Scope

- `.agents/skills/` の各 SKILL.md 本文。varlock は秘密を開かずに扱える範囲へ、setting-up-tauri-projects・listening-to-tauri-events・testing-tauri-apps は導入例と CI の手順を現行の環境構築と npm 規則に合わせる。出典を保ち、既存の開発に不要な節は削除を優先する。
- docs/DEV_SETUP_CHECKLIST.md の lefthook 導入と lefthook.yml の実行例・呼出しを、既存の npm ガードと導入済みのローカル実行ファイルに合わせる。設定の対象、順序、再ステージ、merge・rebase の扱いは維持。
- .claude/commands/plan-rally.md の発注は座組と AGENT_OPERATING_MANUAL §5.4 に合わせる。初回は他者の結果を渡さず、修正確認は前回の指摘と影響範囲を扱う。
- `.agents/skills/` の inventory-workflow-start・inventory-implementation・inventory-code-review・inventory-operator-ui・systematic-debugging・test-design の各 SKILL.md 本文。重複する作業手順・旧い停止条件・承認を伴う投稿・計画の要否と様式を正本参照へ寄せる。docs/TOOLING_SKILL_COMMANDS.md は旧い入口・検査の複製を整理し、出典と利用条件を区別する。docs/templates/windows-l3.md は配布前に合成入力への応答と表示条件を照らす。
- .claude/agents/reviewer.md と writer.md の effort の既定を座組の通常値に合わせる。明示指定と実効値の確認は引き続き必要。権限・ツール・他の役割・本文は変えない。
- 照合のみ。Claude 側のリンク、Skill の冒頭設定、skills-lock.json、scripts/pr-gate.py、scripts/tests/claude-hooks.test.sh、scripts/tests/reading-order-drift.test.sh、package.json、.npmrc の既存ガード、.github/workflows/ci.yml。新規の検査・生成物は不要。

## Acceptance Criteria

- AC1 対象の本文を対照し、旧版の `cat .env.schema` や版なしの `npx tauri`、依存導入・再構築の不適切な指示が解消する。実際の秘密・環境ファイルには触れない。出典とリンクと冒頭設定を照合する。環境の再構築は `npm ci --ignore-scripts`、hook の導入と実行は導入済みのローカル版だけ。隔離場所で設定を検証し、実行ファイルがなければ再取得せず失敗する。
- AC2 `docs/templates/subagent-review-packet.md` の固定の問いと `/plan-rally` の初回と修正確認を対照。表示だけの修正、状態変更、復元、修正の再失敗、GitHub 投稿の依頼を例に、発注から失敗時の訂正、審査、owner 判断まで正本と同じ経路になる。合成入力で画面に出ない値を目視の必須にしない。実機合否は owner。
- AC3 `bash scripts/doc-consistency-check.sh`、`bash scripts/check-workflow-git.sh`、`bash scripts/tests/run-workflow-tests.sh` が成功。担当定義は既定だけが変わり、起動時の明示指定・独立性・書込み制限を保つ。

### AC1 の旧例と処置

|対象|旧例を探す語と変更後の確認|
|---|---|
|varlock|環境ファイルの閲覧・出力・追加・commit と load・run・init の間接操作、外部スクリプトの取得、package.json の変更を案内しない。禁止と正本参照を残す。|
|setting-up-tauri-projects・listening-to-tauri-events|latest、無指定の npx、各マネージャの create・install・add、取得したスクリプトの実行を外し、既存環境に限定する。|
|testing-tauri-apps|未固定の開発依存や driver 追加、push 起動、npm install の CI 例を外し、実際の検査を参照する。|
|環境構築・lefthook|npx と npm install の手順を置き換える。既存の対象と順序で eslint と prettier を実行する。|
|ツール一覧|旧い一律の /check と検査順序を外す。手元の設定や再取得の手順を権限として扱わない。|

### AC2 の机上対照

- R2 の表示修正は計画なしで差分審査と必要な目視。状態を変える R3 は計画から。復元の R4 は Recovery・Data Safety と別の r4 承認を含む。
- 初回は他の結果を渡さず、修正確認は受けた指摘と波及先から。同じ失敗の再発は座組の交代条件、審査の上限は Review Rules。PR への指摘投稿と issue comment・削除の許可を混同しない。
- PR #350 の G-2 では入力の基準値と照合済みの表示を混同した。UI-07-D15 (8) に照らし、Unchanged は精算行なし、Refreshed・AlreadyCurrent では表示。実機で内部値を観測したとは扱わない。

## Design Readiness

- 既存の安全・独立性の正本で足りる。新しい運用判断はない。ready。再導入後の状態・実効 effort は設定だけから保証しない。製品・依存追加・実機操作・新しい登録や生成は対象外。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-030・Safety・D-164 | AGENTS.md Safety・npm 供給網ガード、DEV_SETUP_CHECKLIST の lefthook、ci の Hosted Trigger Model・L3 Smoke | 導入・秘密・hook・一覧 | AC1 旧例照合と隔離した hook | 製品変更なし |
| D-034・D-098・D-145・D-185 | Session Start・承認境界・DEV_WORKFLOW Risk Tiers・Workflow State・Review Rules、AGENT_OPERATING_MANUAL 座組と §5.4 | 作業手順・担当定義と発注 | AC2 机上対照、入口のみ reading-order-drift.test.sh、定義の制限は claude-hooks.test.sh | 同上 |
| L3・D-127 | DEV_WORKFLOW L3・AGENTS.md Working Rules | Windows 配布手順 | AC2 机上対照 | 同上 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-030・Safety・D-164 | 禁止例が残る | 差分・隔離 CLI | AC1 | 旧例を戻す、ローカル版なしで対象の hook が通る |
| D-034・D-098・D-145・D-185 | 計画や停止を独自に追加 | 机上 | AC2 の経路対照 | R2 に計画を要求、初回に他者の結果を渡す、無承認の投稿を案内 |
| L3・D-127 | 表示条件の混同 | 机上 | AC2 の G-2 | Unchanged の精算行を要求 |
| D-034 | 入口の複製・権限拡大 | CLI・差分 | AC3 | 旧読書順の再掲、ツール権限や常設 hook の追加 |
