# Plan Packet: 旧リポジトリ名の審査記録を受け入れる移行措置を終える

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: D-150 の Revisit に従う。審査記録の所属を判定する保護対象の scripts/pr-gate.py を変更するため。

## Goal

Goal Invariant:

### 最小完了条件

現在のリポジトリと対象 PR に属する有効な記録は引き続き利用できる。旧名を含む別のリポジトリの記録を読んだら処理を止め、承認の引継ぎや自動書換えに使わない。

### 失敗定義

旧名の記録で先へ進む、確認に失敗して記録を作り直す、現在名の正常な同期で既存の証拠を落とす。

### 非目的

過去の PR・記録の書換え、既存ブランチの削除、リポジトリ改名、認証・権限・CI の変更、製品や店舗データの操作。

## Scope

- scripts/pr-gate.py の LEGACY_REPO と validate_record の旧名の例外だけを除く。記録の版、PR 番号、所有者、origin、CI と対象の版の照合は維持する。
- scripts/tests/pr-gate.test.py の Records と SyncRecords で移行中の期待だけを更新し、実際の読取りを通す拒否試験を加える。現行名の同期で記録が保たれること、旧名の URL・PR・CI・書込み者を拒否する既存の検査を残す。
- docs/agent-guidance/merge-evidence.md の RecordV1 の後の所属条件を同期。移行の終了条件を定めた docs/decision-log.md の D-150 は履歴として維持。他の作業との共有ファイルはない。

## Acceptance Criteria

- AC1 着手時と統合前に `gh pr list --state open --limit 1000 --json number,createdAt` と全ページの照合で、改名前から未完の PR がないことを確認する。旧 PR の再開などで条件が崩れた場合は、D-150 の適用を再確認するまで統合しない。
- AC2 同じ所有者・同じ PR 番号で repo だけ旧名にした記録は `Gate.server_record` で拒否し、書込みを行わない。旧名を再び許す変更で試験が失敗する。現在名と他の不正値も照合する。
- AC3 現在名の同期で `review.broad` と目視の証拠を維持し、現行名で記録する。既存の旧名・別名拒否と `python3 scripts/tests/pr-gate.test.py`、運用回帰・文書・履歴検査が成功する。

## Design Readiness

- D-150 (1)(2)・Revisit と MG-D6・MG-D13 が根拠。2026-12-14 に `gh pr list --state open --json number,createdAt` で確認した未統合の #356・#357 はともに 2026-12-13 UTC 起票。2026-11-09 時点で開いていたものは残っていない。統合後に過去の記録を読み直す場合も旧名なら停止する。改名前の履歴を現行の証拠に移さない。
- 変更するのは移行例外だけ。専用の記録が無い状態と不正な記録を区別する。実際の PR 操作には対象 PR の base にある helper を使い、新判定は合成記録で検証する。独立審査と owner の承認を維持し、手動の迂回は設けない。

## Contract Ledger

| 契約 ID | 正本 | 実装 | 自動試験 | 非対象 |
|---|---|---|---|---|
| D-150・MG-D6 | RecordV1 の所属 | validate_record、server_record | Records | 過去の記録の編集 |
| MG-D13 | 同期時の引継ぎ | Gate.record の動作維持 | SyncRecords | 実機不要 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-150・MG-D6 | 旧名を受理する | 合成コメント | Records の所属判定と読取り | repo の旧例外を戻す |
| MG-D13 | 現在名の証拠が消える | Git・合成記録 | SyncRecords の同期 | 監査・目視の引継ぎを壊す |
| D-150 | 所有者、URL、CI の照合が緩む | 回帰 | pr-gate.test.py | 旧名を同じ repo と認める |
