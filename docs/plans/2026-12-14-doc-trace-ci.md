# Plan Packet: 文書だけの差分で対応表と設計の整合性を直接検査する

## Workflow State

- Risk: R3
- Plan Commit: 5cf6cd413e90b87ef9eb809d9ff6f58c2453e2e0
- Amendments: none

## Risk

Risk: R3

Reason: 2026-12-14 TD-1431。必須 CI の選択と Cargo の依存関係を変える。誤った省略と通常の検査漏れを防ぐ。

## Goal

Goal Invariant:

### 最小完了条件

対応表の検査が必要で型生成の対象を含まない既知の文書だけなら、本体も Tauri の OS 依存も導入・ビルドせず、その版の対応表と設計・実装間の既存契約を検査する。次の push でも各検査は現在の入力で実行する。

### 失敗定義

対象外で型生成が外れる。通常の試験が減るか重複する。必須の処理が飛んでも成功する。別の版の合否で代用する。

### 非目的

製品・製品文書・生成物の変更、他の経路の短縮、結果キャッシュ、新ジョブ、速度の保証、実機判定・承認の変更。短縮幅は未実測。

## Scope

- scripts/ci/classify-changes.sh の既存の差分走査で明示指定時だけ doc_trace を追加出力。通常と helper 用の既存出力は維持。改名・コピーの両側、削除を含め全パスが docs/ 配下の Markdown で docs・traceability・rust_drift が true、generated・rust・frontend・env・unknown が false の場合だけ true。workflow は独立に維持。Git から行に変換できない改行入りのパスは unknown の全検査へ。unknown 時は従来項目が全て true で doc_trace だけ false。
- src-tauri/dev-tools/Cargo.toml の本体依存を既定で有効な機能にし、本体を使う generate_bindings と seed_demo_data にその機能を要求。generate_traceability は単独で使えるまま。既存 syn の full を開発依存へ加え、src-tauri/Cargo.lock の既存版を維持する。src-tauri/tests/design_compliance_test.rs と src-tauri/tests/import_internal_contract_test.rs は dev-tools から同一ソースを別名の明示選択専用テストとして参照し、両起点で同じ入力を読む。元のテスト名・位置・検査内容は維持。
- scripts/ci/check-doc-trace.sh で src-tauri から cargo run と cargo test に --locked -p inventory-system-dev-tools --no-default-features を付け、対応表の --check、上記両対象の明示実行を共有。scripts/local-ci.sh changed、scripts/pre-push.sh、.github/workflows/ci.yml の rust_drift で選択。通常系は従来のコマンド。複数 ref の push は従来経路を維持。pre-push は増分、changed と hosted は各自の従来の比較範囲。
- hosted の通常経路は OS 依存、型生成と git diff、対応表を保つ。scripts/ci/check-required-jobs.sh で分類、必須ジョブと実行された経路の証拠を照合する。証拠は必須処理の終了後の成功結果だけを使う。scripts/tests/ の classify-changes、ci-workflow、merge-gate、local-ci、pre-push の各 .test.sh と関連 fixture を同期。
- docs/decision-log.md の D-190、docs/ci.md、docs/agent-guidance/merge-evidence.md に選択と理由を記録。docs/DEV_WORKFLOW.md、docs/quality/review-checklist.md と docs/DEV_SETUP_CHECKLIST.md は実行案内が変わる箇所だけ。scripts/pr-gate.py、scripts/check-workflow-git.sh、workspace の既定、両 build.rs、本体の型生成入力と生成器本体は照合のみ。

## Acceptance Criteria

- AC1 設計・REQ の単独と複合で選択する。一般文書だけ、docs/ 外を含む変更、対応表そのもの、型・画面・ビルド・MG-D4 の全検査対象の実行制御の変更、未知・全件・比較不能では選ばない。規則の文書との複合は分離と workflow の両方を実行する。改名・コピー・削除・改行の実差分も検査。MG-D13・PK5 の判定を変えない。
- AC2 軽い経路は cargo tree --locked -p inventory-system-dev-tools --no-default-features で本体・Tauri・webkit2gtk がなく、通常と同じ入力で合格する。隔離コピーの対応表の破損、関数名・取込型の設計の不一致はそれぞれ失敗する。リポジトリ外の mktemp -d に追跡ファイルから隔離コピーを作り、本体の公開関数名の不一致、除去済み語彙の src-tauri/src と src/ 各々への混入でも別名の該当試験が失敗する。入力ディレクトリが無ければ失敗させる。通常の cargo test では元の両対象を各一回実行し、両方の開発用 bin と対応表の試験も従来どおり使える。lock の外から版を追加しない。
- AC3 hosted・手元の対象経路で対応表と両試験を各一回実行し、どれが失敗しても拒否する。通常の Rust 検査に別名の実行を足さない。hosted は必須ジョブの欠落・skipped、分類の欠落・矛盾、必須の実行結果の欠落・選択との不一致を拒否する。merge-gate.test.sh で通常と分離の双方を合成入力で検証。
- AC4 文書・履歴・運用回帰と実 PR の全検査を通す（`Merge gate` が success）。ci-workflow.test.sh で実 YAML の作業場所、証拠の接続、分離時に OS 依存と型生成を外す条件を確かめ、条件の削除・反転を拒否する。既存の GitHub のジョブ名、権限と承認を維持する。実 PR は全件であり、分離の初回 hosted 確認は統合後の該当 PR に残ることを明示する。

## Design Readiness

- MG-D2・MG-D4（merge-evidence の CIとmain保護）、ci の Classifier Contract、D-137・D-159 を基準に、選択を D-190 へ記録してから実装する。既存の traceability と generated は独立だが、hosted の rust_drift は両方を実行し、dev-tools は本体へ直接依存している（.github/workflows/ci.yml、src-tauri/dev-tools/Cargo.toml）。設計と実装の突合は既存の Rust 試験を使う。開発用 bin が呼ぶ export_specta_bindings は Rust の登録から生成する。本体や生成器が文書を読み始める場合は D-190 の再検討対象。
- 対象の文書差分だけでは型定義の偶発的なずれを拾わなくなる。生成元・生成結果の変更と全件実行で従来どおり検査する。別版の成功には入力と環境の同一性を保証できない。Cargo の対象選択と依存、既存試験の読取位置を実測してから完了とする。製品の登録・実機・外部サービスや新規 crate は不要。

- `rg -n 'include_(str|bytes)!|include!\(|docs/' src-tauri/src src-tauri/build.rs src-tauri/dev-tools` で docs/ を型生成に取り込む箇所なし。対応表生成器の文書読取は対象。将来の動的な参照まで保証しない。`rg 'inventory_system_tauri_scaffold|tauri::|syn::visit' src-tauri/{dev-tools/src/bin/generate_traceability,tests/design_compliance_test,tests/import_internal_contract_test}.rs` は設計突合の正規表現のみ。`rg '^edition|^resolver' src-tauri/{,dev-tools/}Cargo.toml` は両方 edition 2021、明示 resolver なし。依存の実際の分離は AC2 で判断する。
- D-190 で D-100 の通常経路、D-137 の既定機能との両立、対応表そのものも変わる場合の検査範囲を記す。実行案内の旧表現を `rg '既存9key|generate_traceability -- --check|hosted の drift'` で確認し、履歴と有効な通常の手順を区別する。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MG-D4・MG-D13 | ci 分類・Pre-push Contract、同期の drift | 分類と各呼出し | classify-changes、pre-push、local-ci、pr-gate | 製品変更なし |
| D-137・D-159 | 開発用 bin とリンク | dev-tools、既存試験 | workspace_membership_test、bundle_identity_test、AC2 | 配布設定は不変 |
| WF-TRACE-01〜04・D-190 | 対応表と文書差分 | check-doc-trace | AC2・AC3 | 実機不要 |
| MG-D2・D-145 | CIとmain保護 | rust_drift と集約 | merge-gate、ci-workflow、workflow-git-checks | 人の承認は維持 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MG-D4 | 旧パス・複合変更を無視 | Git | classify-changes.test.sh、pre-push.test.sh | 型生成の対象でも分離する |
| D-137・D-159 | 本体の混入、通常の試験漏れ | Cargo | AC2、bundle_identity_test、workspace_membership_test | 通常 bin が消える、試験を重ねる |
| WF-TRACE-01〜04・D-190 | 誤った成功 | 隔離変異・CLI | AC2、local-ci.test.sh、pre-push.test.sh | 設計・本体・画面の読取先がずれる、失敗を飲む |
| MG-D2・MG-D13・D-145 | 必須検査の省略 | CLI | merge-gate.test.sh、ci-workflow.test.sh、run-workflow-tests.sh | OS 依存と型生成の条件を反転、証拠・履歴検査を外す |
