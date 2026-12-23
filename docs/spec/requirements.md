# REQ インベントリ

> 一覧の名称と対応タスクは切替前の要求を指す。追跡表の `covered` は現行タスクと試験への対応を表す。切替後の目的は補足と [対応表](requirements-coverage.md) に記す。Square での合格は、それぞれの実装時にタスクと試験を更新して確かめる。

> **親文書**: [README.md](README.md)（spec index）
> **出典**: owner が repo 外で保管する要求原典の REQ 17 本 + 開発拡張 ID 9 本（コードコメント / Design Phase 由来）+ Design Phase 補足 ID 8 本 + 原典 SP 復活対応 ID 1 本。公開要求の全 ID 対応と状態は [requirements-coverage.md](requirements-coverage.md) を正とする
> **役割**: `generate_traceability` bin（`cargo run --bin generate_traceability -- --check`）の T2 phantom REQ 判定 / T3 テスト 0 本 WARN の判定基盤。本表にない REQ ID をテストが使うと CI / pre-push が ERROR になる
> **coverage**: `required` はテスト 0 本なら T3 WARN、`deferred` は未実装要求として T3 WARN 対象外。実装着手時に `required` へ戻す。
> **更新規約**: owner 保管原典の変更を採用するときは、本表、[requirements-coverage.md](requirements-coverage.md)、対応 design、traceability を同じ変更で同期する。原典の文面や機微な業務事実は公開 repository へ転記しない

## REQ 一覧（35 行）

| REQ ID | 名称 | 対応タスク | 出典 | coverage |
|---|---|---|---|---|
| REQ-101 | 商品を新規登録できること | UI-01b, BIZ-01 | 要求仕様書 v2.1 | required |
| REQ-102 | 商品情報を修正できること | UI-01b（価格履歴セクション）, BIZ-01 | 要求仕様書 v2.1 | required |
| REQ-103 | 商品を検索・一覧表示できること | UI-01a, BIZ-01 | 要求仕様書 v2.1 | required |
| REQ-104 | 商品マスタをCSVから一括インポートできること（任意列 `PLU対象` は 1 / 0 / 空欄） | UI-01c, BIZ-01 | 要求仕様書 v2.1 + D-072 | required |
| REQ-105 | 取引先（メーカー）・部門で商品を絞り込み、売価・原価を一括で改定できること | UI-14, BIZ-01 | 要求仕様書 v2.1（SP-102-08） | required |
| REQ-106 | 取引先（メーカー/ブランド）を商品登録・価格改定・取引先管理画面から追加登録できること | UI-01b, UI-14, UI-15, BIZ-01 | Design Phase 補足 2026-08-22 / owner 裁定 2026-08-25 | required |
| REQ-107 | 取引先（メーカー/ブランド）の名称を変更し、重複した取引先を統合できること | UI-15, BIZ-01 | Design Phase 補足 2026-08-25 | required |
| REQ-108 | 問屋（納品書を出す仕入先）と年内の境を取引先の管理で登録・修正できること | UI-15, BIZ-01 | Design Phase 補足 2026-12-02（D-178） | required |
| REQ-201 | 仕入れによる入庫を記録できること | UI-02, BIZ-02 | 要求仕様書 v2.1 | required |
| REQ-202 | 顧客返品・交換による入庫を記録できること | UI-03, BIZ-02 | 要求仕様書 v2.1 | required |
| REQ-203 | CSV取込みで記録されない販売出庫を手動で記録できること | UI-04, BIZ-02 | 要求仕様書 v2.1 | required |
| REQ-204 | 廃棄・破損による出庫を記録できること | UI-05, BIZ-02 | 要求仕様書 v2.1 | required |
| REQ-205 | 棚卸しによる在庫数の補正ができること | UI-10, BIZ-06 | 要求仕様書 v2.1 | required |
| REQ-206 | 入出庫系の業務記録を後から一覧・詳細で追跡できること | UI-02b, UI-03b, UI-04b, UI-05b, UI-07b, UI-10b | Design Phase 補足 2026-06-27 | required |
| REQ-207 | 在庫変動履歴から元業務記録へ相互参照できること | UI-06c, BIZ-02 | Design Phase 補足 2026-06-27 | required |
| REQ-208 | 入出庫系の業務記録を物理削除せず取消・訂正できること | UI-02b, UI-03b, UI-04b, UI-05b, UI-16b, BIZ-02 | Design Phase 補足 2026-06-27 | required |
| REQ-209 | 仕入入庫の明細原価が商品マスタの原価と異なる場合に検知し、マスタ原価の更新を提案できること | UI-02, BIZ-02 | Design Phase 補足 2026-08-22 | required |
| REQ-210 | 仕入れた品を別の商品に詰め替え・切り分けた在庫の動きを記録できること | UI-16, UI-16b, BIZ-02 | Design Phase 補足 2026-10-27（D-143） | required |
| REQ-301 | 商品別の在庫数を照会できること | UI-00, UI-06a | 要求仕様書 v2.1 | required |
| REQ-302 | 在庫切れ・在庫少の商品を一覧表示できること | UI-00, UI-06b | 要求仕様書 v2.1 | required |
| REQ-303 | 在庫変動履歴を、商品ごとにも全商品でも時系列で参照できること | UI-06c, BIZ-02 | 要求仕様書 v2.1 + owner 決定 2026-12-23（台帳 TD-1748） | required |
| REQ-401 | 旧レジの売上データの取込み（日報は Z001/Z002/Z005、商品別は Z004） | UI-07, IO-07, BIZ-08, CMD-12, BIZ-03 | 要求仕様書 v2.1 + D-022 + D-025 | required |
| REQ-402 | 商品マスタからPLU登録用データを生成し、永続 memory No. でレジに書き出せること | UI-08, BIZ-04 | 要求仕様書 v2.1 + D-072 | required |
| REQ-403 | POS CSVの部門別集計とシステムの売上記録を突合し、整合性を検証できること | 未割当（UI-13/REQ-904とは別） | owner 保管原典 | deferred |
| REQ-501 | 日次の売上一覧に商品コード・商品名・数量・金額を表示する（JAN とは異なる場合がある） | UI-09a, BIZ-05 | 要求仕様書 v2.1 | required |
| REQ-502 | 月次の売上集計・傾向を表示できること | UI-09b, BIZ-05 | 要求仕様書 v2.1 | required |
| REQ-700 | 診断ログ | MNT-04 | 開発拡張 | required |
| REQ-901 | バックアップ | MNT-01, UI-11b | 開発拡張 | required |
| REQ-902 | ログ管理（操作ログ記録/一覧/自動削除） | MNT-02 | 開発拡張 | required |
| REQ-903 | マイグレーション/DB基盤（初期化/スキーマ更新） | MNT-03, IO-01 | 開発拡張 | required |
| REQ-904 | 整合性チェック（在庫数突合/修復） | BIZ-07, UI-13 | 開発拡張 | required |
| REQ-905 | 設定管理（設定CRUD/エラー変換） | CMD-11, UI-11a | 開発拡張 | required |
| REQ-906 | 画像管理（レシート画像保存） | IO-06 | 開発拡張 | required |
| REQ-907 | PLU slot のレジ占有を毎日の SD の読取りで照合し、JAN ごとの永続割当を安全に管理できること | BIZ-04, BIZ-01, BIZ-08, UI-08 | 開発拡張（D-072、D-117） | required |
| REQ-908 | レジの電子ジャーナル（EJ）の記録をレシートの控えとして日付と番号で探し、記録のまま見られること | BIZ-08, CMD-12, UI-09c | 開発拡張（D-121） | required |

## 補足

[D-194](../adr/2026-12-18-square-register.md) で切替後の目的が変わる要求は次のとおり。その他の要求は目的を保つ。

- REQ-104　商品を CSV からまとめて登録する。旧列「PLU対象」は移行前の入力に限り、商品の送信許可には使わない。
- REQ-202　返品・交換で店に戻った品と渡した品を記録し、元の会計と照らして一度ずつ在庫に反映する。
- REQ-203　自動で品を特定できない販売を元の明細から補い、販売出庫を記録する。レジ外の販売を別に手入力する必要は店に確認する。
- REQ-205　実数と販売・返品の前後から在庫と基準日の評価を求め、結果に影響する不明分だけを確かめる。
- REQ-401　完了した会計と成立した返金を取り込み、再取得しても金額と在庫を二重に動かさない。
- REQ-402　値札を替えた品の売価と商品情報を Square に送り、既存の品と照合する。初回登録と再送で品を増やさない。
- REQ-403　旧レジとの部門別照合は別集計が不要になる時点で終了予定。切替前の要求は保留。
- REQ-501　日次の明細を商品名・JAN・単位別の数量・金額とともに示し、商品別・部門別・支払別の日報を刷れること。
- REQ-502　月次の売上と傾向を明細から集計し、商品名と JAN を確認できること。
- REQ-907　旧レジの枠の割当・占有照合は切替で終了する。店内コードの発番・予約・重複防止は別に残す。
- REQ-908　日付と番号で元の会計を特定し、記録どおりに見られること。明細を7年保持し、過去分の探し方は代替を確かめてから切り替える。

- 開発拡張 ID（REQ-700, REQ-901〜908）は owner 保管原典の ID 集合には含まれない。REQ-907 は D-072 の design-first 契約として追加し、D-117 で解放・bulk onboarding・段階移行状態を外した（runtime は PLU の書出しの見直しの lane で入れた。D-168）。REQ-908 は D-121 のレシートの控え（UI-09c）の runtime（Plan Packet `docs/plans/2026-11-24-ej-receipts-a2.md`）で採番した。
- Design Phase 補足 ID（REQ-106 / REQ-107 / REQ-108 / REQ-206〜210）は既存要求の実装・聞き取りで露出した横断要件である。
- REQ-107 は取引先管理の実装により `coverage=required` とする。
- REQ-108 は翌年の仕入れを評価額から外す lane（D-178）で足した。owner の原典の ID 集合との差集合を持つ requirements-coverage には入れず、30 §4.7.7・テストの REQ-108・生成の traceability で追う。
- REQ-208 は入出庫の記録の取消の実装（D-163）により `coverage=required` とする（訂正は取り消してから入れ直す。65 TRACE-D5）。
- REQ-106 / REQ-209 は価格改定支援の設計契約（SPEC-PRV-D11）として `coverage=required` とする。
- REQ-403 と SP-403 は旧レジとの部門別照合。二つの集計を突き合わせる必要がなくなるまで deferred を保つ。在庫の整合性（REQ-904）は残す。
- SP-NNN / QR-NN / `UI-NNx-Dn`（設計決定 ID）は本表の対象外（traceability v1 の Non-scope）。
