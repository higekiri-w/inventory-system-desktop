# Plan Packet: 窓の終了権限の変更を既存の画面テストに通す

## Workflow State

- Risk: R3
- Plan Commit: e0f1fe44ee67a7c9b661b2f5848e2fbc2adea4ab
- Amendments: none

## Risk

Risk: R3

Reason: 2026-12-14 の運用整備の依頼。scripts/pr-gate.py の PROTECTED_PATH に含まれる分類器を変更する。

## Goal

Goal Invariant:

### 最小完了条件

- src-tauri/capabilities/default.json だけを変えたときも、既存の T10 で窓を閉じる権限が main にあることを確かめる。Rust 側の検査も残す。

### 失敗定義

- 権限を落としても T10 が対象外。従来の検査を減らす。無関係な Rust の変更にまで画面検査を足す。

### 非目的

- 権限・製品・設計書・承認規則の変更、他の対象の選び直し、新しいジョブ・テストスイート、結果の再利用。

## Scope

- scripts/ci/classify-changes.sh の frontend の正条件に上記パスの完全一致を加える。scripts/tests/classify-changes.test.sh の既存分類例と docs/agent-guidance/merge-evidence.md の MG-D4 の分類表「その他」を同期する。
- 照合のみ。docs/ci.md の Classifier Contract、scripts/local-ci.sh、scripts/pre-push.sh、.github/workflows/ci.yml、scripts/ci/check-required-jobs.sh、scripts/check-workflow-git.sh、scripts/pr-gate.py、src/hooks/unsaved-changes-guard-sweep.test.ts の T10。生成物は変えない。

## Acceptance Criteria

- AC1 `bash scripts/tests/classify-changes.test.sh` で権限だけなら frontend・rust・rust_drift・generated・traceability が true、docs・env・workflow・unknown は false。通常の src-tauri/src/lib.rs だけでは frontend は false。改名は両側、削除と複合変更も判定する。
- AC2 `node_modules/.bin/vitest run src/hooks/unsaved-changes-guard-sweep.test.ts -t T10` が通り、隔離した合成変更で allow-destroy を外すと失敗する。実際の窓や利用者の設定は変えない。
- AC3 `bash scripts/ci/check-required-jobs.sh` は新しい分類で必須の画面検査が skipped または failure なら拒否し、必要な検査が全て成功なら受理。通常の運用回帰 `bash scripts/tests/run-workflow-tests.sh`、文書・履歴の検査が成功。人の承認範囲を変えない。

## Design Readiness

- UI_TECH_STACK の UI-USW-D5 の 6 と T10、ci の Classifier Contract、merge-evidence の MG-D4・MG-D13、DEV_WORKFLOW の Workflow State が正本。選択条件と理由は MG-D4 へ。製品変更、登録と生成、実機操作、外部依存追加なし。
- `printf '%s\n' src-tauri/capabilities/default.json | bash scripts/ci/classify-changes.sh --files-from-stdin` は現行で rust=true、frontend=false。`rg -n 'src-tauri/' src -g '*.test.ts' -g '*.test.tsx'` は T10 の直接読取りと月次売上のコメント。`rg '"capabilities"' src-tauri/tauri.conf.json` は該当なし。動的な参照の網羅は主張しない。
- ready。分類出力のキー・型を保つ。追加対象は既に rust=true なので計画前の検出・MG-D13 の code 判定を変えない。push 前の画面検査は静的検査までで、T10 は local-ci と hosted の画面検査で行う。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-USW-D5 の 6・MG-D4 | 窓の終了と分類表 | frontend 条件と分類例 | T10、classify-changes.test.sh | 製品変更なし |
| MG-D4・D-145 | ci Classifier Contract、Workflow State | 既存の集約と先走り検査を照合 | merge-gate.test.sh、workflow-git-checks.test.sh | 同上 |
| MG-D13 | merge-evidence 同期の code 判定 | helper への影響を照合 | pr-gate.test.py | 同上 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MG-D4 | 画面または Rust が外れる | CLI | classify-changes.test.sh | 追加する分類を戻すか通常の Rust にも適用 |
| UI-USW-D5 の 6 | 窓を閉じられない | Vitest | T10 | 合成変更で権限を外す |
| MG-D4・MG-D13・D-145 | 合否の境界が変わる | CLI | AC3 合成入力・run-workflow-tests.sh | 必須検査の欠落を通す、code 扱いが消える |
