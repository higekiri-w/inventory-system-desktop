# Plan Packet: 売上取込みで安全な整数の上限を共有する

## Workflow State

- Risk: R3
- Plan Commit: 623dc8ec8bc0f9508492bc1c02fdc6bac23558dd
- Amendments: none

## Risk

Risk: R3

Reason: 取込処理のうち POS の商品別売上の精算回数と電子ジャーナルの記録の合計を扱う。判定の仕様と取込み形式は維持する。

## Goal

Goal Invariant: 精算回数と合計の範囲を維持し、両者の JavaScript の安全上限だけを共有する。

### 最小完了条件

Scope の parse.rs と ej.rs はどちらも `constants::MAX_SAFE_INTEGER` を直接参照する。精算回数の非負と金額の正負の違いを維持する。

### 失敗定義

Scope のいずれかの判定で上限値の転記が残る、精算回数の範囲外を受ける、合計が範囲外なのに値を返す、範囲外の合計だけを理由に記録を落とす、または境界で正しい値が変わる。

### 非目的

#357 と重なる生成器・型定義、過去の DB 移行時の値、画面、精算順、CSV 解析、計算順、保存形式、手順と出力の変更。

## Scope

- src-tauri/src/biz/csv_import_service/parse.rs の MAX_SETTLEMENT_NO と daily_report_import_service/ej.rs の MAX_SAFE_AMOUNT を取り除く。既存の src-tauri/src/constants.rs の MAX_SAFE_INTEGER を両方で直接参照する。二つの判定関数は統合しない。
- 後者の同じファイル内で new_record の合計の試験を追加。前者の既存試験は独立した期待値を維持する。試験は合成入力だけを使う。

起点 8dbe8482 で `git grep -nF 9_007_199_254_740_991 -- src-tauri/src/constants.rs src-tauri/src/biz/csv_import_service/parse.rs src-tauri/src/biz/daily_report_import_service/ej.rs` の出力は順に MAX_SAFE_INTEGER、MAX_SETTLEMENT_NO、MAX_SAFE_AMOUNT の定義各1件。これらのうち共通定数以外の2定義を除く。試験の期待値、DB の過去の値、他機能の値は対象外。参照している設計の節は比較のそばに残す。

## Acceptance Criteria

- `check_settlement_identity` は精算回数 0 から 2^53 − 1 までを許す。メタの欠落と範囲外はプレビューと確定で従来どおり拒否する。
- `new_record` は復元済みの売上だけ明細と調整の金額を足す。和の絶対値が 2^53 − 1 以下なら金額を保ち、範囲外や加算不能なら記録の合計だけを `None` にする。
- 両箇所の上限の直接記述をなくし、試験の境界値を実装に従属させない。対象の Rust 試験、fmt と clippy、文書・対応表の検査で新たな失敗や生成差分なし。

## Design Readiness

docs/function-design/32-biz-csv-import-service.md 冒頭の表の順 1、37-biz-daily-report-import-service.md §37.11 手順 2、10-common-rules.md の安全な整数の範囲を維持。新しい契約なし。実機でだけ観測できる変更なし。

## Contract Ledger

| 契約 ID | 正本 | 実装 | 自動試験 | 非対象 |
|---|---|---|---|---|
| REQ-401 / BIZ-03 / SPEC-STK-CNT-D4 の精算識別 | 32 の表の順 1 | check_settlement_identity | 下表の精算回数の試験 | 入力の読み方、確定の再検証の呼出しは維持 |
| BIZ-08-D9 / IO-08-D6c | 37 §37.11 | new_record | 下表の合計の試験 | DB・復元の判定・画面は維持 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| REQ-401 | 精算回数の取り違え | 既存の取込・negative | test_parse_req401_rejects_missing_or_out_of_range_settlement_no | 上限の受理・超過の拒否・キャッシュの再確認が崩れる |
| BIZ-08-D9 | 合計で不正確な整数を返す、境界を落とす | 合成の売上記録・negative | ej_total_safe_integer | 実装値から導出しない境界値を使い、正負の上限とその外側で Some と None を取り違える。i64::MIN、加算不能、売上以外、未復元で合計を返す。範囲外で本文まで落とす |
| 共通上限 | 片側に旧値を残す | 一時変異 | 上記2件 | 手元で定数だけを一時的に 1 下げ、上記の試験が両方失敗することを確かめる。元に戻して両方再実行する |

通常は取込み前の照合から確定での再検証へ進み、電子ジャーナルは保存用の記録へ変換する。再起動・再試行に使う情報は変えない。既存の精算の試験と電子ジャーナルの保存・閲覧の試験を合わせて確認する。


手元の隔離コピーで、src-tauri から `cargo slot test --lib` に対象試験名を渡す。変異中は両試験の失敗を個別に確認し、constants.rs を元の版と照合してから同じ試験を成功させ、結果とコマンドを PR に記録する。精算回数 0 の確定は既存の rollback_tests.rs、記録の保存は既存の電子ジャーナルの試験でも確認する。文書・対応表は Verification Gates に従い bash scripts/doc-consistency-check.sh と generate_traceability --check を使う。
