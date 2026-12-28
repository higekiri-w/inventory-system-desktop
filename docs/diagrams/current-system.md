# 現行システムの構造・業務フロー

> **親文書**: [ARCHITECTURE](../ARCHITECTURE.md)、[DB_DESIGN](../DB_DESIGN.md)
> **照合基準**: 起点の schema（`src-tauri/src/db/schema_v_base.rs`）と同じ版の実装。

この資料は現在動く仕組みを説明する。採用済みの将来設計や未実装の機能は、現行の矢印に混ぜない。実装を図に写したことだけでは、その設計が業務上正しいとは判断しない。

| 確認したいこと | 図・正本 |
|---|---|
| 表・カラム・PK/FK・NULL許容 | 今の表・列は [DB_DESIGN](../DB_DESIGN.md) と `docs/db-design/` の各文書。起点の SQL は `src-tauri/src/db/schema_v_base.rs` |
| どこに責務があるか | 本書「層と外部連携」 |
| 何が在庫を変えるか | 本書「業務データの流れ」「棚卸し」 |
| 図から操作列を作って実行する検証 | [シーケンス図・ステートマシン図・モデルベーステスト](cross-feature-verification.md) |

Mermaid対応のMarkdown viewerで図を表示できる。非対応viewerでは図のソースを読む。画面は図にしない。`src/ui/` が持つ（[D-200](../decision-log.md)）。

## 層と外部連携

実線は主な呼出し・入出力。IOのDB repositoryは物理directory名が `src-tauri/src/db/`、parser/formatterは `src-tauri/src/io/` にある。CMD→MNTは接続交換を含む保守orchestrationの正規経路で、業務規則をCMDへ移す例外ではない。

```mermaid
flowchart LR
  UI[React画面。商品と取引先とバックアップとレジとのつながりだけが command を呼ぶ] -.->|invoke| CMD[Tauri CMD]
  CMD --> BIZ[BIZ / 業務規則・TX]
  BIZ --> REPO[IO / DB repository]
  REPO --> DB[(SQLite)]
  BIZ --> FORMAT[IO / parser・formatter]
  FORMAT <--> FILE[取込み・書出しファイル]
  CMD -->|保守の接続交換| MNT[MNT / 保守]
  MNT <--> DB
  MNT <--> BACKUP[DBバックアップ]
```

根拠: [層の契約](../ARCHITECTURE.md)、[起動とcommand登録](../../src-tauri/src/lib.rs)、[CMD](../../src-tauri/src/cmd/mod.rs)、[BIZ](../../src-tauri/src/biz/mod.rs)、[DB](../../src-tauri/src/db/mod.rs)、[IO](../../src-tauri/src/io/mod.rs)。`operation_logs` はSQLiteの監査記録、tracingは各層にまたがるDB外の障害追跡ログである。起動時のsetupは復元中断の回復をDB初期化より先に実行し、初期化後にcleanup・自動backupを呼ぶ。

## 業務データの流れ

以下は業務上の書込み・読込みの関係で、ERのFK線ではない。会計の売上と返品は、[Square の ADR](../adr/2026-12-18-square-register.md) の L4〜L6 で足す。

### 在庫の増減と取消

```mermaid
flowchart TB
  RECEIVE[入庫] -->|加算| CHANGE[inventory_movements追加 + 記録から写しを求め直す（recompute_stock） / 同一TX]
  DISPOSAL[廃棄・破損] -->|減算| CHANGE
  TRANSFER[振替] -->|減らす品は減算・増やす品は加算| CHANGE
  INITIAL[商品登録時の初期在庫] -->|初期履歴 / 元記録参照なし| CHANGE
  COUNT[計数の保存・取り消し] --> RECOMPUTE[stock_countsへ追加・取り消した日時を書く + 記録から写しを求め直す / 同一TX]
  CANCEL[入庫・廃棄・振替の取消] --> VOID[その記録のmovementをvoid + その商品を記録から求め直す / 同一TX]
```

- 写し（`products.stock_quantity` と要再確認の印・範囲）と、記録から求め直した値（計数の無い商品では無効でない movement の quantity の和と同じ）の一致を検証する（D-118）。`stock_after` は各記録時点の値。
- `reference_type + reference_id` は業務記録への論理参照。初期在庫のような元記録を持たないmovementもある。
- 取消は補償の movement を作らない（D-163）。訂正の操作は持たない（取り消してから入れ直す）。

根拠: [入出庫BIZ](../../src-tauri/src/biz/inventory_service/mod.rs)、[記録追跡設計](../function-design/65-inventory-record-traceability.md)。整合性補正は例外として写しを記録から求め直した値へ直接合わせ（`recompute_stock`）、movementを増やさず、before/afterの操作ログを同一TXで必須保存する（[integrity_service](../../src-tauri/src/biz/integrity_service.rs)）。この一致は実在庫の正しさまで保証しない。

## 棚卸しの時間と在庫

```mermaid
sequenceDiagram
  participant U as 利用者
  participant H as stocktakes
  participant T as stocktake_items
  participant C as stock_counts
  participant P as products
  participant M as inventory_movements
  U->>H: 開始 / 始めた時の計数の印だけを書く
  U->>C: 今の数を保存（消さない。後の数だけが効く。取り消した数は効かない）
  C->>P: 記録から写しを求め直す（recompute_stock）
  U->>M: 棚卸し中も入庫・廃棄・振替が可能
  M->>P: 記録から写しを求め直す（計数に入っている記録は足さない）
  U->>H: 確定 / 総額と基準日を書く
  H->>T: 商品ごとの明細（使った計数・評価数量・評価原価）を書く
  Note over T,M: 確定は在庫を動かさず、movementを作らない
  U->>H: 戻す / 終えた行を変えず、差し替える行を始める
```

計数とその後の入出庫の前後の例は、[横断の検証](cross-feature-verification.md) にある。

根拠: [stocktake_service](../../src-tauri/src/biz/stocktake_service.rs)、[stocktake_repo](../../src-tauri/src/db/stocktake_repo.rs)、[棚卸し関数設計](../function-design/35-biz-stocktake-service.md)。

## 更新するとき

- schema/migration変更時: テーブル定義のカラム・FK・NULL許容・状態を同期する。実装にない将来列を加えない。
- 在庫・棚卸し・会計の取込みの変更時: 何をどのTXで保存するか、在庫を動かさない分岐、失敗・再試行・取消の経路を見直す。
- 文書チェックの成功だけを図の正確性の証拠にしない。schemaの照合とMermaidのrenderを行う。図の更新で発見した業務判断は、関数設計・DB設計・decision-logの適切な正本へ昇格させる。
