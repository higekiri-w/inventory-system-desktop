# 在庫管理システム アーキテクチャ設計書

## 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1〜D9）の層ごとの責務。

| 所有層 | 新契約の責務 / 詳細 |
|---|---|
| UI | 計数の保存と完了の操作、要再確認と完了の拒否を見せること。中身は、棚卸しをつなぐ PR の設計書が決める（D-200） |
| CMD | 生成 wire・error の変換、PC の今日を BIZ へ渡す。業務条件は置かない。[CMD task](architecture/cmd-task-specs.md)、40/41/42 |
| BIZ | 求め直しの関数（写しを書く唯一の経路）、在庫変動の履歴の合成（鍵の順・絞り込み・ページ）、要再確認の判定、完了の条件と評価額の非遡及。[BIZ task](architecture/biz-task-specs.md)、30/31/35/36 |
| IO | 業務日付きの movement と計数の保存、写しの列の書込みと読取り、在庫変動の履歴の並べない読取り。[IO task](architecture/io-task-specs.md)、20/21 |
| MNT | 起点の schema と、その後の migration。[MNT task](architecture/mnt-task-specs.md) |

会計サービス固有の形式は adapter、計数との前後と要再確認の判定は BIZ が所有する。

> **現行構造の図**: [層・業務データフロー](diagrams/current-system.md)。今の表・列は [DB_DESIGN](DB_DESIGN.md) と `docs/db-design/` の各文書。
> **入力ドキュメント**: `docs/spec/requirements.md`（REQ inventory）、`docs/spec/requirements-coverage.md`（公開要求 coverage）、DB_DESIGN.md（テーブル定義書）

---

## 1. 設計方針

### 本書の位置付け
「要求を仕様化する技術」（清水吉男）のUSDM手法に基づき、要求仕様書（What: システムの外部振る舞い）と実装（コード）の間に置く「タスク設計」レイヤー。システム内部の大きな処理単位（タスク）の分割と、各タスクの振る舞いを定義する。

### 商品の表入力と入庫（D-191）

商品の登録と入庫は、[CMD-01 と CMD-02](architecture/cmd-task-specs.md) を通じて [BIZ-01 と BIZ-02](architecture/biz-task-specs.md) に渡す。入庫の最終確定は BIZ-02 が取引を開始し BIZ-01 の新規登録を同じ取引内で使う。画面から商品登録と入庫を順に送らない。

### 階層構造
```
要求（ヒアリングシート）
  ↓
要求仕様（公開複合正本）← `docs/spec/requirements.md` + `docs/spec/requirements-coverage.md` + linked design docs
  ↓
★ タスク設計（本書）← ARCHITECTURE.md
  ↓
関数設計（詳細設計）← FUNCTION_DESIGN.md / function-design + 実装の型定義・テストを照合
  ↓
実装（Tauri + React + SQLite）
```

### レイヤー分割方針
本書のアーキテクチャ分析テンプレートに基づき、5層に分割する。

| レイヤー | 技術 | 責務 |
|---------|------|------|
| UI層 | React + TypeScript | 表示/UI処理。画面描画、利用者操作の受付、入力バリデーション |
| CMD層 | Tauri Commands（Rust） | フロントエンド↔バックエンドの接点。入口として薄く保つ。業務ルールは持たない |
| BIZ層 | Rust | メイン処理。ビジネスロジック、業務ルールの実行、トランザクション制御 |
| IO層 | Rust + SQLite | 入出力処理。DB操作、ファイルI/O、外部フォーマット変換 |
| MNT層 | Rust | 保守/診断処理。バックアップ、操作ログ、定期メンテナンス |

### CMD層の責務ルール
CMD層は「画面からバックエンドへ渡す入口」であり、以下のみを行う:
- リクエストの型変換（フロントエンドのJSON → Rustの構造体）。有限文字列から内部 enum への変換失敗はこの境界で拒否してよいが、変換後の値に対する業務条件の判定はBIZ層が所有する
- BIZ層の呼び出し
- レスポンスの型変換（Rustの構造体 → フロントエンドのJSON）
- **業務ルール、業務バリデーション、DB操作は一切行わない**

同じ業務条件をCMD層とBIZ層の双方で判定してはならない。CMD層で返す
`CmdError` の `kind` / `message` / `field` は、BIZ層のエラーを変換して保持する
（internal / restore_*系の `error_id` のみCMD境界で付与する。40-cmd-product.md 5.3 CMD-ERR-D1）。
この単一所有ルールを **ARCH-VAL-D1** とする。

wire型変換の失敗と、source designが明示するresource-safetyの早期拒否
（例: [40](function-design/40-cmd-product.md) §5.4 の商品CSVのfile size上限）は業務validationではない。これらはCMD境界で
拒否してよいが、BIZの業務contractを置き換えたり、異なる条件・文言を定義してはならない。

### レイヤー間の呼び出し原則
- UI → CMD → BIZ → IO の一方向のみ。上位層が下位層を呼ぶ
- **UIがIOを直接呼ぶことは禁止**。一括インポートもUI→CMD→BIZ-01→IO-03の順で呼ぶ
- **CMD が IO 層を直接呼ぶことは禁止**（BIZ 経由のみ。`src-tauri/tests/architecture_test.rs` の layer 依存 test が機械検査する。D-060）
- **CMD → MNT の直接呼び出しは、DB 接続所有権の交換を要する保守 orchestration（MNT-01 バックアップ/復元系）に限り正規経路とする**。`AppState.db` Mutex は CMD 層の所有物であり、接続の取り出し・差し替えは CMD にしか実行できないことが根拠。復旧規則・分類の正本は `function-design/71-mnt-backup.md` §71.7 が所有し、CMD はそれを実装するだけで独自の規則を定義しない（D-060）。MNT は BIZ・CMD を呼ばない（同じ layer 依存 test が検査する）。MNT の処理に BIZ の決まりが要るときは、CMD がその関数を引数で渡す（復元の番号の許す組。71 §71.7 ステップ 6a の 6）
- BIZ層同士の呼び出しは許可（例: BIZ-01の商品登録がBIZ-06の棚卸しアイテム追加を呼ぶ）
- IO層同士の呼び出しは許可（例: MNT-03がIO-01を呼ぶ）

### POS Adapter Boundary（レジ換装境界）

[D-194](adr/2026-12-18-square-register.md) では、Rust の連携処理が店舗、認証、外部 ID・版・時刻、金額、単位、ページを検査し、販売と支払いと返金を内部の記録へ変換する。BIZ が同一性、訂正の再適用、在庫の増減、評価と日計を決める。通信中に DB の書込みを保持しない。各取込みの結果と次の読取り位置は同じトランザクションで確定する。画面と CMD には秘密や外部応答を渡さない。商品 CSV は別の入口として残す。

POS連携は、レジ固有の adapter とアプリ内共通モデルの境界を明確に分ける。これは `D-023` の設計判断であり、将来レジが変わったときに商品マスタ、在庫管理、売上レポート、取込み履歴を作り直さず、レジ依存の入出力だけを差し替えるための境界である。

#### 事実確認と設計判断の分離

- 事実確認: 端末と API が受理・返す形、件数、版、操作の手順、匿名化した証跡。
- 設計判断: アプリ内モデル、DB保存先、在庫に反映する条件、取消と訂正の意味、画面導線、レジ変更時に維持する共通 contract。

調査の結果は adapter の事実として記録し、アプリ core の contract へ上げる場合は Design Phase で判断する。

### IO-01（SQLiteデータアクセス層）の実装分割方針
設計上は1タスクだが、実装段階では以下のリポジトリに分割する:
- product_repository（商品マスタ、部門、取引先、価格履歴）
- inventory_repository（在庫変動、入庫、廃棄、振替、計数）
- stocktake_repository（棚卸しヘッダ、棚卸し明細）
- system_repository（操作ログ、設定）

---

## 2. タスク一覧

### UI層（React + TypeScript）

ID は、要件の表と決定の記録が仕事を引く番号に使う。画面の分け方・見た目・操作は `src/ui/` が持つ（[D-200](decision-log.md)）。画面をつなぐ PR が、組ごとの設計書を書く。

| ID | 仕事 | 対応REQ |
|----|------|--------|
| UI-00 | ホーム | REQ-301/302, SP-102-07 |
| UI-01a | 商品検索・一覧 | REQ-103 |
| UI-01b | 商品登録・編集 | REQ-101, 102 |
| UI-01c | 商品一括インポート | REQ-104 |
| UI-02 | 入庫記録 | REQ-201 |
| UI-03 | 返品・交換の記録（L5） | REQ-202 |
| UI-04 | 品を特定できない販売の補い（L5） | REQ-203 |
| UI-05 | 廃棄・破損記録 | REQ-204 |
| UI-02b / UI-03b / UI-04b / UI-05b / UI-07b / UI-10b | 入出庫履歴・記録詳細 | REQ-206, 207, 208 |
| UI-06a | 商品別在庫照会 | REQ-301 |
| UI-06b | 在庫少一覧 | REQ-302 |
| UI-06c | 在庫変動履歴 | REQ-303 |
| UI-07 | 会計の取込みと未処理の確認（L4・L5） | REQ-401 |
| UI-08 | 商品の送信（L3） | REQ-402 |
| UI-09a | 日次売上一覧（L7） | REQ-501 |
| UI-09b | 月次売上集計（L7） | REQ-502 |
| UI-10 | 棚卸し | REQ-205 |
| UI-11a | 閾値設定 | QR系 |
| UI-11b | バックアップ | QR-05 |
| UI-11c | 操作ログ | QR-06 |
| UI-13 | 在庫整合性検証 | REQ-904 |
| UI-14 | 一括価格改定 | REQ-105, 106 |
| UI-15 | 取引先管理 | REQ-106, 107 |
| UI-16 / UI-16b | 詰め替え・切り分け・記録の詳細 | REQ-208, 210 |

### CMD層（Tauriコマンド）

| ID | タスク名 | 呼び出すBIZ | 責務（薄いラッパー） |
|----|---------|-----------|------|
| CMD-01 | 商品コマンド群 | BIZ-01 | 商品CRUD、検索、一括インポートの入口 |
| CMD-02 | 入庫コマンド群 | BIZ-02 | 入庫記録の作成・一覧取得の入口 |
| CMD-05 | 廃棄・破損コマンド群 | BIZ-02 | 廃棄・破損記録の作成・一覧取得の入口 |
| CMD-06 | 在庫照会コマンド群 | BIZ-01, BIZ-02 | 在庫照会・変動履歴の取得と、入出庫の記録の取消（D-163）の入口 |
| CMD-10 | 棚卸しコマンド群 | BIZ-06 | 棚卸し操作の入口 |
| CMD-11 | 設定・ログコマンド群 | BIZ-09, BIZ-07, MNT-01 | 設定CRUD、ログ取得、整合性の検査、バックアップ/復元の入口（D-060） |
| CMD-13 | 振替（詰め替え・切り分け）コマンド群 | BIZ-02 | 振替の記録の作成・詳細取得の入口（一覧は `list_inventory_records`。D-143） |

### BIZ層（ビジネスロジック）

| ID | タスク名 | 対応REQ | 責務 |
|----|---------|---------|------|
| BIZ-01 | 商品管理ロジック | REQ-101〜104 | 商品登録・修正・廃番・店内コードの予約・発番・割当検査・売価変更（price_history記録）・一括インポート（エンコーディング判定＋プレビュー） |
| BIZ-02 | 在庫変動ロジック | REQ-201, 204, 208, 210, 303 | 入庫・廃棄・振替の共通在庫処理。inventory_movements記録と、記録からの写しの求め直し（`recompute_stock`）を同じ TX で実行。入出庫の記録の取消 |
| BIZ-06 | 棚卸しロジック | REQ-205 | 棚卸し開始（全商品のstocktake_items生成）・計数の保存（`stock_counts`。在庫は記録から求め直す）・完了（未計数・要再確認・基準日より後の初期在庫の選択の検査、total_cost計算、valuation_cost_price_centi記録。在庫を動かす movement は作らない。D-118、[35](function-design/35-biz-stocktake-service.md)）。進行中は1件まで制約。新規商品登録時の自動追加 |
| BIZ-07 | 整合性チェックロジック | QR系 | 写しの 4 項目（`stock_quantity`・要再確認の印・範囲）と記録から求め直した値（BIZ-02 の `derive_stock`）の突合。補正は `recompute_stock` で写しを書く（D-118）。差異発見時の利用者確認フロー |
| BIZ-09 | システム設定・操作ログロジック | REQ-902, 905 | 設定一覧取得・設定upsert・操作ログ検索（日付validation所有）・operation_type一覧。system_repoを呼ぶBIZ境界（D-060。仕様詳細は38-biz-system-service.md） |

### IO層（ファイルI/O・DB）

| ID | タスク名 | 責務 |
|----|---------|------|
| IO-01 | SQLiteデータアクセス層 | 全テーブルのCRUD操作。PRAGMA foreign_keys=ON、WAL モード設定、BUSY_TIMEOUT=5000ms。実装時はリポジトリパターンで分割（product/inventory/stocktake/system ほか） |
| IO-03 | 商品マスタCSVインポーター | エンコーディング自動判定（BOM→UTF-8/それ以外→CP932）、ヘッダ検証、プレビューデータ生成。業務ロジック（重複チェック等）はBIZ-01側 |
| IO-05 | レポートCSVエクスポーター | CSV出力。UTF-8 BOM付き（Excel対応） |

### MNT層（保守/診断）

| ID | タスク名 | 責務 |
|----|---------|------|
| MNT-01 | バックアップ・リストア | SQLite の `VACUUM INTO` による backup。自動（その日の初回と設定時刻）/手動。保持日数管理。リストア（バックアップファイルからDB復元）。PC の外の控え（USB メモリへ自動で写して照合）と復元の前の控えの確かめ（D-114） |
| MNT-02 | 操作ログ管理 | operation_logsへの記録（operation_type命名規約に従う）。閲覧画面用のページング取得。保持日数（既定 3000 日、帳簿書類の 7 年に足りる長さ。D-136）を超えたものの自動削除（アプリ起動時1日1回） |
| MNT-03 | スキーママイグレーション | schema_versionテーブルでバージョン管理。アプリ起動時にスキーマバージョン確認→未適用の migration を実行。起点より前の版とアプリより新しい版は断る |
| MNT-04 | アプリケーション診断ログ | tracing基盤による全層横断のファイルログ。エラー箇所・入力データ・モジュール名を記録。日次ローテーション、30日保持。REQ-700対応 |

---

## 3. タスク間の依存関係

### 実装順序（依存関係に基づく）

以下は初期の段階的な開発順序であり、現在の実行時呼出し図や未了作業の一覧ではない。段階の行の tag（`v0.7.0-ui-foundation`〜`v1.0.0`）は計画の時点の名で、作った tag は履歴境界の前の private archive の記録（public repo に tag は無い。[引き継ぎ案内](PROJECT_HANDOFF.md) の履歴境界の節）。v1.0 の release は自動在庫連動の完成まで待つ（D-070）。実行時の関係は [現行構造図](diagrams/current-system.md)、作業の現在地は helper の status と git log、導入の前の関門は [Plans](Plans.md) を参照する（D-145）。

```
第1段階: 基盤
  IO-01（DB層）→ MNT-03（マイグレーション）→ UI-12（共通レイアウト）

第2段階: 商品マスタ
  BIZ-01 → CMD-01 → UI-01a, UI-01b
  （商品の登録・検索・編集ができる状態）

第3段階: 入出庫＋在庫照会
  BIZ-02 → CMD-02〜05 → UI-02〜05
  CMD-06 → UI-06a, UI-06b（UI-06a 内 deep-link、D-047）, UI-06c
  （在庫が動く状態。手動運用で使い始められる）

第4段階: レジ連携
  Square の ADR（D-194）の L3〜L10

第5段階: 棚卸し＋一括インポート
  BIZ-06 → CMD-10 → UI-10（棚卸し）
  IO-03 → BIZ-01 → CMD-01 → UI-01c（一括インポート）
  BIZ-07（整合性チェック）

第5.5段階: 診断ログ基盤（第6段階の前提）
  MNT-04（アプリケーション診断ログ）
  （全層横断のtracing基盤。第6段階以降の実装で最初から活用する）

第6段階: 保守＋仕上げ
  MNT-01（バックアップ）
  MNT-02（操作ログ管理。アプリ起動時cleanupのみ、CMD-11とは非連結）
  CMD-11 → UI-11a/UI-11b/UI-11c（設定・バックアップ・ログ）
  IO-05（CSVエクスポート）

画面は、下絵から移した `src/ui/` を組ごとにつなぐ（D-200）
```

### 第2段階終了時点で利用者に見せられるもの
- 商品マスタの登録・検索・編集ができる
- 利用者が「使い勝手」を早期にフィードバックできる

### 第3段階終了時点で業務運用を開始できるもの
- 手動での入庫・在庫照会が可能
- レジとつながなくても在庫管理の基本操作ができる

---

## 4. 未確定事項

- **Q40（障害時の対応）**: 描く途中の error を受ける所と、失敗と再試行の見せ方は、画面をつなぐ PR で入れる（D-200）。包括的な方針の残りは [backlog](backlog.md) の Q40 の項目が追う

---

## 5-9. タスク仕様（詳細）

各層のタスク仕様は以下のサブドキュメントに記述:

| レイヤー | ファイル | タスク |
|---------|---------|--------|
| BIZ層 | [architecture/biz-task-specs.md](architecture/biz-task-specs.md) | BIZ-01・02・06・07・09 |
| IO層 | [architecture/io-task-specs.md](architecture/io-task-specs.md) | IO-01・03・05 |
| MNT層 | [architecture/mnt-task-specs.md](architecture/mnt-task-specs.md) | MNT-01〜MNT-04 |
| CMD層 | [architecture/cmd-task-specs.md](architecture/cmd-task-specs.md) | CMD-01・02・05・06・10・11 |

---

## 10. 設計判断ログ

| 日付 | 判断 | 理由 |
|------|------|------|
| 2026-03-31 | 5層分割（UI/CMD/BIZ/IO/MNT）を採用 | 本書のアーキテクチャ分析テンプレート（表示/メイン/保守/入出力）に基づく。CMDを独立層にしたのはTauriのコマンド境界がフロントエンド↔バックエンドの明確な接点になるため |
| 2026-03-31 | CMD層は薄いラッパーに限定 | 業務ルールをCMD層に書くとフロントエンドとの結合が強くなる。テスト容易性のためにBIZ層に寄せる |
| 2026-03-31 | IO-01は設計上1タスク、実装時はリポジトリ分割 | 設計文書の粒度としては1タスクが適切。実装時にproduct/inventory/sales/stocktake/systemに分割する方針を明記 |
| 2026-03-31 | 実装順序は6段階 | 依存関係に基づく段階的デリバリー。第2段階で利用者フィードバック取得、第4段階でレジ連携 |
| 2026-03-31 | タスク仕様を3視点（データ/処理/制御）で記述 | 「要求を仕様化する技術」の推奨に従い、実装者が迷わないレベルまでタスク内部を言語化 |
| 2026-03-31 | UIからIOの直接呼び出し禁止を明文化 | レイヤー原則の遵守。一括インポートもUI→CMD→BIZ→IOの順 |
| 2026-04-13 | 診断ログ（MNT-04）をoperation_logs（MNT-02）と独立して導入 | operation_logsは業務監査ログ（利用者向け、SQLite）。診断ログは障害追跡（開発者向け、ファイル）。目的・読者・保持期間が異なるため別系統で管理 |
| 2026-04-13 | 診断ログを第5.5段階として第6段階の前に導入 | 全層横断のインフラであり、第6段階のMNT-01等で最初から活用するため先に基盤を整える |
| 2026-04-13 | ERRORログはCMD層で1回のみ記録する方針 | エラーはIO→BIZ→CMDと伝搬するため、各層でERRORを出すと同じエラーが3回記録される。CMD層のエラー境界で1回だけ記録し、IO層の詳細はDEBUGレベルで追跡可能にする |
| 2026-04-13 | ログ初期化をアプリ起動シーケンスの最初に配置 | DB初期化やマイグレーションの失敗もログに残すため。ログ初期化自体の失敗はstderrフォールバックで対応 |
| 2026-04-13 | 全初期化処理をTauri setup hook内に移動 | Tauri公式推奨: "Don't write code before Tauri starts, write it in the setup hook instead!"。setup hookはウィンドウ作成前に実行される。app.path().app_data_dir()でパス解決でき、dirsクレートの追加が不要。DB初期化の相対パス("inventory.db")もapp_data_dir配下の絶対パスに修正 |
| 2026-04-16 | 画面の部品と見た目の技術を選んだ | [D-200](decision-log.md) で置き換えた。今の技術は [UI_TECH_STACK.md](UI_TECH_STACK.md) |
| 2026-08-30 | CMD-11 の MNT-02 依存記述を実査是正（docs 整合性衛生 batch、本 PR） | `docs/architecture/cmd-task-specs.md` CMD-11 mapping と `rg -n "mnt" src-tauri/src/cmd/` 実査により、CMD-11 配下いずれの command も MNT-02（操作ログ管理）を直接・間接（BIZ-09 経由含む）に消費していないと確認。L153 依存列から MNT-02 を削除し、L228 flow 行を実態（MNT-02 は起動時 cleanup のみで CMD-11 と非連結）へ是正 |
