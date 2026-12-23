# 現行システムの構造・業務フロー

> **親文書**: [ARCHITECTURE](../ARCHITECTURE.md)、[DB_DESIGN](../DB_DESIGN.md)
> **照合基準**: 2026-09-16 の実装（在庫の写しの書き方と ER 図の表・列は 2026-10-19 に v9〈D-118 の (a)〉へ合わせた）。

この資料は現在動く仕組みを説明する。採用済みの将来設計や未実装の機能は、現行の矢印に混ぜない。実装を図に写したことだけでは、その設計が業務上正しいとは判断しない。

| 確認したいこと | 図・正本 |
|---|---|
| 表・カラム・PK/FK・NULL許容 | 今の表・列は [DB_DESIGN](../DB_DESIGN.md) と `docs/db-design/` の各文書。図は [ER図（schema v12 の時点）](../inventory_system_erd.html)（HTML。v13 より後の表・列は無い）。関連のみと全カラムを切替えず別々に確認できる |
| どこに責務があるか | 本書「層と外部連携」 |
| 何が売上・在庫を変えるか | 本書「業務データの流れ」「棚卸し」「PLU」 |
| 図から操作列を作って実行する検証 | [シーケンス図・ステートマシン図・モデルベーステスト](cross-feature-verification.md) |

Mermaid対応のMarkdown viewerで図を表示できる。非対応viewerでは図のソースを読む。画面は図にしない。`src/ui/` が持つ（[D-200](../decision-log.md)）。

## 層と外部連携

実線は主な呼出し・入出力。IOのDB repositoryは物理directory名が `src-tauri/src/db/`、parser/formatterは `src-tauri/src/io/` にある。CMD→MNTは接続交換を含む保守orchestrationの正規経路で、業務規則をCMDへ移す例外ではない。

```mermaid
flowchart LR
  UI[React画面。見本の間は command を呼ばない] -.->|invoke| CMD[Tauri CMD]
  CMD --> BIZ[BIZ / 業務規則・TX]
  BIZ --> REPO[IO / DB repository]
  REPO --> DB[(SQLite)]
  BIZ --> FORMAT[IO / parser・formatter]
  FORMAT <--> FILE[取込み・書出しファイル]
  CMD -->|保守の接続交換| MNT[MNT / 保守]
  MNT <--> DB
  MNT <--> BACKUP[DBバックアップ]
```

根拠: [層の契約](../ARCHITECTURE.md)、[起動とcommand登録](../../src-tauri/src/lib.rs)、[CMD](../../src-tauri/src/cmd/mod.rs)、[BIZ](../../src-tauri/src/biz/mod.rs)、[DB](../../src-tauri/src/db/mod.rs)、[IO](../../src-tauri/src/io/mod.rs)。`operation_logs` はSQLiteの監査記録、tracingは各層にまたがるDB外の障害追跡ログである。起動時のsetupは復元中断の回復・旧DB移行をDB初期化より先に実行し、初期化後にcleanup・自動backupを呼ぶ。

## 業務データの流れ

以下は業務上の書込み・読込みの関係で、ERのFK線ではない。商品別売上の同日追加は既存importを上書きせず追加する。重複や確認条件は [商品別CSVの関数設計](../function-design/32-biz-csv-import-service.md) を参照。

### 商品別売上と公式日報

```mermaid
flowchart TB
  Z4[Z004 / 商品別売上] --> PARSE[parse・JAN照合・preview]
  PARSE -->|commit / 同一TX| IMPORT[csv_imports + csv_import_errors]
  IMPORT --> SALE[sale_records / 商品別売上]
  IMPORT --> SYNC{pos_stock_sync}
  SYNC -->|true| STOCK[在庫を更新 + movementを記録]
  SYNC -->|false| KEEP[在庫は変更しない]
  MANUAL[手動販売] -->|ヘッダ・明細・在庫と同一TX| SALE
  DAILY[Z001・Z002・Z005 / 日報] --> REPORT[daily_report_imports + 各lines]
  SALE --> VIEW[日次・月次レポート / 別系列として表示]
  REPORT --> VIEW
```

### 在庫の増減と取消

```mermaid
flowchart TB
  RECEIVE[入庫] -->|加算| CHANGE[inventory_movements追加 + 記録から写しを求め直す（recompute_stock） / 同一TX]
  MANUAL[手動販売] -->|減算| CHANGE
  DISPOSAL[廃棄・破損] -->|減算| CHANGE
  Z4[商品別CSV / pos_stock_sync=true] -->|販売は減算・返品は加算| CHANGE
  RETURN[返品・交換] --> REG{明細ごと: その行の register_processed=true かつ Z004 が在庫を動かす商品（D-148、D-182）}
  REG -->|いいえ / 戻り加算・渡し減算| CHANGE
  REG -->|はい| KEEP[帳面記録のみ / 在庫は Z004 の取込みで反映]
  INITIAL[商品登録時の初期在庫] -->|初期履歴 / 元記録参照なし| CHANGE
  ROLLBACK[商品別CSV rollback] --> VOID[対象importの売上・movementをvoid + その商品を記録から求め直す / 同一TX]
  DAILY[日報 rollback] --> LOGICAL[daily_report_importsをrolled_back / 在庫は変更しない]
```

- 写し（`products.stock_quantity` と要再確認の印・範囲）と、記録から求め直した値（計数の無い商品では無効でない movement の quantity の和と同じ）の一致を検証する（D-118 の (a)）。計数の置き場の表 `stock_counts`（migration v9）は (a) で入ったが、計数を保存する経路は (b) で、今の build では計数が無い（求め直しの値は movement の和と同じ）。`stock_after` は各記録時点の値であり、過去importのvoid後に全履歴を再計算する値ではない。
- 日報は商品別売上へ擬似展開しない。商品別売上と公式日報の総額も足し合わせない。
- 共有JANは `product_code ASC` の先頭商品へ売上を割り当て、warningを表示する。JANから色・サイズの個別SKUは復元できない。
- `reference_type + reference_id` は業務記録への論理参照。初期在庫のような元記録を持たないmovementもある。
- 入庫・返品交換・手動販売・廃棄・振替の記録の取消は、その記録の movement（手動販売は結んだ売上の行も）を無効にして写しを求め直す（D-163。CSV rollback と同じ形で、補償の movement は作らない。図には取消の線を足していない）。訂正の操作は持たない（取り消してから入れ直す）。
- 商品別CSV（Z004）の取込みの確定（図の `Z4`）と取消（図の `ROLLBACK`）は、D-118 の b1 で精算の鍵と求め直しの新しい経路に置き換えた（取消は補償の movement を作らず、記録から写しを求め直す。[停止 ADR](../adr/2026-09-23-legacy-stocktake-z004-write-stop.md) は superseded）。

根拠: [入出庫BIZ](../../src-tauri/src/biz/inventory_service/mod.rs)、[商品別CSV BIZ](../../src-tauri/src/biz/csv_import_service/mod.rs)、[日報BIZ](../../src-tauri/src/biz/daily_report_import_service/mod.rs)、[記録追跡設計](../function-design/65-inventory-record-traceability.md)。整合性補正は例外として写しを記録から求め直した値へ直接合わせ（`recompute_stock`）、movementを増やさず、before/afterの操作ログを同一TXで必須保存する（[integrity_service](../../src-tauri/src/biz/integrity_service.rs)）。この一致は実在庫の正しさまで保証しない。

## 棚卸しの時間と在庫

```mermaid
sequenceDiagram
  participant U as 利用者
  participant T as stocktake_items
  participant P as products
  participant M as inventory_movements
  U->>T: 開始 / system_stockを保存
  U->>T: カウント / actual_countとcounted_atを保存
  Note over T,P: 開始時のsystem_stockはカウント時に更新しない
  U->>P: 棚卸し中も入庫・販売・CSV取込みが可能
  P->>M: その増減を記録（通常は同一TX）
  Note over T,P: カウント済みactual_countへの自動追従はない
  U->>T: 確定
  T->>M: actual_count - 確定直前在庫の補正を記録
  M->>P: 記録から写しを求め直す（recompute_stock）
  Note over T,M: 評価原価を保存し、棚卸しをcompletedへ。同一TX
```

棚卸しの開始・カウント・確定は D-118 の b1 で、計数の保存（`stock_counts`）と在庫を動かさない確定に置き換えた（[停止 ADR](../adr/2026-09-23-legacy-stocktake-z004-write-stop.md) は superseded。図の補正の矢印は旧本体の動作の記録）。

これは現行動作の図示である。カウント後の入出庫がある場合の時点整合の例は、[XFA-T1](cross-feature-verification.md) にある。`counted_at` を保存することと、確定時にその後の増減を反映することは別である。

根拠: [stocktake_service](../../src-tauri/src/biz/stocktake_service.rs)、[stocktake_repo](../../src-tauri/src/db/stocktake_repo.rs)、[棚卸し関数設計](../function-design/35-biz-stocktake-service.md)。未入力補完は明示確認後の `force_fill` で確定時点の在庫（負値は0）を採用し、既存カウントの時点問題とは別経路になる。

## PLUのアプリ内状態と外部反映

```mermaid
flowchart TD
  SNAP[売上データ取込みのSDの読取りでレジの全スロットを照合] --> SLOTS[(plu_slots / JAN単位の永続割当)]
  PRODUCTS[(products / JAN・価格・対象・dirty)] --> PREPARE[prepare / 対象検証・枠の予約・ファイル生成]
  SLOTS <--> PREPARE
  PREPARE --> SAVE{ファイル保存}
  SAVE -->|失敗・キャンセル| RETRY[dirtyは残る / 予約は再利用して再書出し]
  RETRY --> PREPARE
  SAVE -->|成功| PENDING[保存済み・アプリ側の確認待ち]
  PENDING -->|利用者が未反映から外す| CONFIRM[対象集合を確認 / 出力の行が今も同じ分だけdirty解除・slot更新]
  CONFIRM --> PRODUCTS
  CONFIRM --> SLOTS
  PENDING -->|別の手作業| PC[CV17への取込み]
  PC --> SD[PCツールからSDへ書込み]
  SD --> REGISTER[レジで設定読込み・動作確認]
  REGISTER -.->|次の締めのSDの読取りによる観測| SNAP
```

- 保存・アプリ側確認・レジ反映は別の出来事。`plu_exported_at`、slotの `active` / `activated_at` だけで実レジへの反映完了を証明しない。
- `products.jan_code` と `plu_slots.scanning_code` の結合はFKではない。共有JANの商品は同じslotを使う。外部登録のslotと、売るのをやめた商品・JANを変えた商品の前のJANのslotは、対応する対象の商品を持たない。
- 基本経路は `free → reserved → active`。アプリは枠を消さず、別のJANに使い回さない（D-117）。照合によるexternal採用・衝突・missing、再対象化は [slot状態遷移表](../db-design/plu-tables.md) を正本とする。
- 保存の後に出力の行が変わった商品は、未反映から外す操作でも未反映のまま残る（[33 §16.5](../function-design/33-biz-plu-export-service.md)）。
- slotとsnapshot設定は売上・在庫の集計対象ではない。

根拠: [plu_export_service](../../src-tauri/src/biz/plu_export_service.rs)、[slot定義](../db-design/plu-tables.md)。

## 更新するとき

- schema/migration変更時: テーブル定義とERのカラム・FK・NULL許容・状態を同期する。実装にない将来列を加えない。
- 在庫・売上・日報・PLU・棚卸しの変更時: 何をどのTXで保存するか、在庫を動かさない分岐、失敗・再試行・取消の経路を見直す。
- 文書チェックの成功だけを図の正確性の証拠にしない。schemaの照合とMermaidのrenderを行う。図の更新で発見した業務判断は、関数設計・DB設計・decision-logの適切な正本へ昇格させる。
