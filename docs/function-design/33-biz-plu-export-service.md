## 16. BIZ-04: PLU書出しロジック

> **D-072 / D-117 / REQ-907**: app 管理 slot は app、既存登録はレジを authority とする。毎日の締めの SD の読取りで Z004 の全スロットの占有を照合した後、JAN 単位の memory No. を永続予約し、Diff / Full とも CV17 へ投入できる（SPEC-PLS-D2、D3、D5）。アプリは枠を消さず（clear 行を書かない）、別の JAN に使い回さない（D-117 (1)）。

### 16.1 モジュール構成

```
src-tauri/src/
  biz/
    plu_export_service.rs
```

BIZ-04 は transaction と業務状態遷移を所有する。固定幅 Z004 の解釈は IO-02、slot CRUD は `db::plu_slot_repo`、CV17 向け 11 field 生成は IO-04 に委譲する。

**関数要求**: レジ占有 snapshot の照合、PLU slot の冪等予約、Diff / Full 行準備、保存後 confirm を一貫した transaction 境界で提供する。

**シグネチャ**: 各公開関数の Rust 形状は §16.3〜§16.5 に定義する。

**処理ステップ**: 占有の照合（毎日の SD の読取り）→ prepare → external save / register operation → confirm の順で処理し、詳細は §16.3〜§16.6 に定義する。

**エラーハンドリング**: validation / snapshot conflict / no-free-slot / IO・DB failure を区別し、transaction failure は部分状態を残さず rollback する。回復契約は §16.8 を正本とする。

### 16.2 型定義

```rust
enum PluExportMode { Diff, Full }

enum PluSlotStatus { Free, External, Reserved, Active }

enum PluExcludedReason {
    MissingJan,
    InvalidJanFormat,
    InvalidCheckDigit,
    GroupPriceMismatch,
    NoFreeSlot,
}

struct PluPreparedRow {
    memory_no: i64,
    target_product_codes: Vec<String>,
    content_hash: String, // 照合の値（下）
}

struct PluExportPreparedResult {
    plu_output: PluFileOutput,
    count: usize,
    target_product_codes: Vec<String>,
    prepared_rows: Vec<PluPreparedRow>,
    excluded: Vec<PluExcludedProduct>,
}

struct PluRegisterSnapshotSummary {
    snapshot_at: Option<String>,
    has_settlement_no: bool,    // key `plu_register_snapshot_settlement_no` があるか（§16.8 の知らせの場合分け）
    settlement_no: Option<i64>, // 最後に照合した締めの精算回数。照合日時があり key を整数として読めるときだけ Some（D-183）
}

struct PluRegisterSnapshotSettlement { // 照合に使った締め（§16.3 手順 2 で選んだ 1 本の Z004）
    settlement_no: i64,          // 精算回数
    settled_at: Option<String>,  // IO-02 の `settled_at`（`YYYY-MM-DDTHH:MM`、レジの時計）。読めなければ None
}

struct PluExportConfirmResult {
    updated_count: usize,                         // 未反映から外した商品の数
    confirmed_at: String,
    remaining_products: Vec<PluRemainingProduct>, // 未反映に残した、今も対象の商品（§16.5）
}

struct PluRemainingProduct {
    product_code: String,
    name: String,
    reason: PluRemainingReason, // 残した理由（§16.5）
}

enum PluRemainingReason { // wire は snake_case
    RepresentativeChanged, // `representative_changed`: 保存の後に、同じ JAN の代表の商品が代わった
    ContentChanged,        // `content_changed`: 代表は同じで、出力の行の中身が変わった
}
```

`content_hash`（照合の値）は、IO-04 が file に書くその行の全 11 列（メモリNo.〜部門リンク。[25 §12](25-io-plu-formatter.md)）の CP932 の byte 列（行末の CRLF を含まない）の SHA-256 の hex。prepare が行ごとに返し、confirm が今の商品から同じ値を求め直して比べる（§16.5、D-160 (5)・D-168）。入力はこの byte 列だけなので、名称を変えても CP932 の 16 バイトへの切り詰めで落ちる末尾だけの変更は同じ値になる。JAN・名称・価格の生の値を含まないので、UI の復帰状態（[67 §67.8.1](67-ui-plu-export.md)）に持てる。

`PluRegisterSnapshotSummary` は最後に照合した日時と、最後に照合した精算回数の記録があるか（`has_settlement_no`）と、照合した締めの精算回数（`settlement_no`）を返す。`settlement_no` は照合日時があるときだけ返す: key と照合日時を書くのは照合の TX だけで、照合日時が無いとき（未照合・restore の後・migration の後・待つ印で精算回数を覚えただけ）の key は照合した締めとは限らない。key を整数として読めないときも `None`（D-183、DR-3）。空き・外部・アプリ管理・競合の件数は返さず、画面に出さない（D-117 (5)、UI-08-D11）。件数は照合の operation_logs にだけ残す（§16.3）。

`NoFreeSlot` の operator 文言は「レジの空きスロットがありません」とする。件数上限との比較ではなく、snapshot 後に `free` slot がないという実状態を表す。

「対象の JAN」は、`plu_target=1`・未廃番の商品が持つ、13 桁数字かつ check digit 有効な JAN とする（§16.4 step 2 と同じ）。

### 16.3 占有の照合（BIZ-04-D3 / SPEC-PLS-D2、D-117 (3)）

#### 入力の経路

毎日の締めの売上データ取込みで、CMD-12 がレジの SD を読んだとき（[45 §45.6a](45-cmd-daily-report-import.md) `scan_register_sd`）に照合する。BIZ-08 の SD の読取り（[37 §37.9](37-biz-daily-report-import-service.md)）は、読取りの窓の中の Z004（`XZ` と `XZ_BKUP`）を読取り専用で読み、相対 path つきで scan の snapshot の `z004_files` に入れて返す（DB へは書かない。同じ Z004 を SD の一括取込みも使う、37 §37.10）。CMD-12 は scan の成功の後、同じ DB 接続を持ったまま `z004_files` の bytes で `refresh_plu_register_snapshot_from_sd` を呼ぶ。店主が Z004 の file を選んで読む step は持たない（UI-08-D11）。

```rust
pub fn refresh_plu_register_snapshot_from_sd(
    conn: &mut DbConnection,
    z004_files: &[Vec<u8>],
) -> Result<PluRegisterSnapshotRefresh, BizError>

pub enum PluRegisterSnapshotRefresh { // wire は `kind`（snake_case）で分ける tagged enum（45 §45.6a 手順 2a）
    Refreshed(PluRegisterSnapshotSettlement),      // 選んだ締めで照合した
    AlreadyCurrent(PluRegisterSnapshotSettlement), // 等しくて照合しなかったが、照合日時があり今の照合がこの締めのもの（D-183）
    SkippedOlder, // 選んだ Z004 の精算回数が key より小さくて照合しなかった（手順 2。D-160 (4)）
    Unchanged,    // ほかの照合しないとき・使える Z004 が無いとき
}
```

1. 各 bytes の精算の識別メタ（IO-02 の `settlement_metadata` の `settlement_no` と `settled_at`。[23](23-io-z004-parser.md) の「精算の識別メタ」。23 の型は文字列のまま変えない）を読み、`db::plu_slot_repo::parse_settlement_no` で 10 進の整数として読む（ASCII の数字だけで、`i64` に収まる値。前の 0 は許す。restore のステップ 6a と同じ 1 か所の読み方）。読めない bytes・読めない値は使わない。
2. 読めた中で `settlement_no` が最大の 1 本を選ぶ（同じ値が 2 本以上あれば、bytes が同じならどれでもよく、違えば照合しない。`tracing::warn!` で記録する）。精算日時や file 名の日付では選ばない（レジの時計に依らない）。選んだ 1 本の精算回数を、`app_settings` の key `plu_register_snapshot_settlement_no`（最後に照合した Z004 の精算回数、10 進の整数の文字列）と比べる: key が無ければ照合する。key の値より大きければ照合する。小さければ照合しない（`tracing::warn!`、前回の照合を保つ。古い SD を読んだとき）。等しければ照合しない（既に写した観測。warn しない。同じ日に SD を読み直したとき、書込みの前のレジを写した Z004 で、confirm したばかりの枠を `missing_on_register` で未反映へ戻さないため）。`plu_register_snapshot_at` が無いとき（1 組を引き継がなかった restore の後と migration の後。§16.8）も、等しければ照合しない（backup の後にレジへ書いた枠は、同じ精算の Z004 に写っていない。照合すると空きと見て、別の商品に同じ枠を割り当てうる。owner の決定 2026-11-28、repo 外の回答台帳 TD-954）。1 組を引き継いだ restore の後は、等しい SD は上の「既に写した観測」に当たる。key の値が整数として読めなければ照合しない（`tracing::warn!`）。

   待つ印（`app_settings` の key `plu_register_snapshot_wait_next_close`。一度も照合していない DB〈新しい PC〉に戻した restore が置く。§16.8、D-176 (2)）があるときだけ、選んだ 1 本の精算回数 N と key の比べを次の表に替える。戻した後に最初に読んだ SD の締めは、前の PC がレジへ入れた枠より前かもしれないので照合に使わず、精算回数だけを覚える。待つ印は行があるかだけを見て、値を読まない。

   | N と精算回数の key | 結果 |
   |---|---|
   | key が無い、または N が key より大きい | 照合しない。1 つの TX で key を N にし、待つ印を消す |
   | N が key と等しい | 照合しない。待つ印を消す（backup がその締めの照合の後のもの。次の締めの SD は上の規則で照合する） |
   | N が key より小さい | 上の規則のまま照合しない（待つ印は残す。古い SD を基準にしない） |
   | key が整数として読めない | 上の規則のまま照合しない（待つ印は残す） |

   使える Z004 が無い・同じ値で中身が違うときも待つ印は残す。書込みの失敗は照合の失敗と同じ `Err` で、待つ印が残るので次の読取りでやり直す。待つ印を消した後は上の規則だけが働く: key より大きい SD で照合し、照合日時が入って書出しが戻る。待つ印が無ければ、新しく入れた店の最初の読取りは今までどおり照合する。

3. 手順 2 で精算回数が key より小さくて照合しないときは `SkippedOlder`。待つ印が無く、選んだ 1 本の精算回数が key と等しく、`plu_register_snapshot_at` があるとき（既に写した観測）は `AlreadyCurrent` で、選んだ 1 本の精算回数と `settled_at` を返す（照合日時があれば key は最後に照合した精算回数なので、今の照合はこの締めのもの。何も書かない。D-183）。ほかの照合しないとき（照合日時の無い等しい SD・待つ印の分岐・読めない key）・使える Z004 が無いとき・同じ値で中身が違うときは `Unchanged`（どれも前回の照合を保つ。変わるのは、待つ印の表の精算回数の key と待つ印だけ）。照合するときは下の `import_plu_register_snapshot` に bytes と精算回数を渡し、成功すれば選んだ 1 本の精算回数と `settled_at` を `Refreshed` で返す。`settled_at` は人が今夜の締めと照らすためだけに返し、手順 2 の選び方には使わない（レジの時計。メタの「時刻」が壊れていれば `None` で、照合は今どおり成り立つ）。`AlreadyCurrent` は同じ読取りの中で最大の精算回数が key と等しいことで決まり、前回の照合の Z004 と内容を比べない（別々の読取りで同じ精算回数・別の bytes の Z004 が来ると、前回と違う中身でも既に照合済みとし今回の `settled_at` を返す。Z004 は精算と 1 対 1 で精算回数は締めごとに増えるので、店では精算回数が戻ったときだけで、そのときは `SkippedOlder` に倒れる。[project-memory](../project-memory.md) の Z004 の行）。
4. CMD-12 は `Err` を scan の失敗にしない（日報の候補の一覧は返す）。`tracing::warn!` で記録し、前回の照合を保ち、応答は `Unchanged` にする。`SkippedOlder` のときは、SD を読んだその場（売上データ取込みの読み終えた画面）で、照合しなかったことと理由（この SD の精算回数が前回の照合より小さい）を知らせる（[45 §45.6a](45-cmd-daily-report-import.md) 手順 2a、[55](55-ui-csv-import.md) UI-07-D15 (8)、D-160 (4)）。古い SD とレジの精算回数の戻りはアプリから見分けられない。`Refreshed`・`AlreadyCurrent` のときは同じ場所で照合した締め（精算日時と精算回数）を 1 行で出す（UI-07-D15 (8)、D-183）。ほかに利用者に見えるのは UI-08 の最終照合日時と照合した締めの精算回数の 1 行（UI-08-D11）だけである。

照合済みの記録は、最後に照合した Z004 の精算回数（上の key）だけを持つ。DB の restore は、この key を `plu_slots` の全行・照合日時・待つ印と 1 組で復元の前の DB から引き継ぎ、古い方へ戻さない（§16.8）。レジの初期化・修理で精算回数が戻ると、その後の Z004 は key より小さいので照合が止まり、SD を読むたびに手順 4 の知らせが出る。開発者が key を消して照合を戻す（D-117 の Revisit。自動の脱出は持たない）。占有の照合は Z004 の取込み（`csv_imports`・売上・在庫）を作らない（D-118 で、旧 ADR〈時点証拠〉の資料の受領と全数読取りは作らないことになった）。占有の照合（[37](37-biz-daily-report-import-service.md) §37.9 の手順 10 で読んだ Z004 を BIZ-04 が照合する）の後に Z004 を取り込む順と TX の分け方は、37 §37.10（手順 3。Z004 の bytes を持つ `z004_files` は PLU の照合の後も残す）と BIZ-08-D7（D-121。項目ごとの TX、順は日報 → Z004 → EJ）が決めた。runtime は [backlog](../backlog.md) の「Z004 を SD の一括取込みに入れる runtime（B）」。停止 ADR の Z004 の業務 commit の停止（SPEC-STOP-D1）は、売上・在庫を作らない占有の照合に及ばない。

#### import_plu_register_snapshot

```rust
fn import_plu_register_snapshot(
    conn: &mut DbConnection,
    raw_bytes: &[u8],
    settlement_no: i64,
) -> Result<(), BizError>
```

BIZ の `import_plu_register_snapshot` は照合の本体として残し、`refresh_plu_register_snapshot_from_sd` だけが呼ぶ。同名の CMD（[41 §17.6](41-cmd-pos.md)、店主が FilePicker で選んだ Z004 を渡す command）は撤去した。

IO-02 の全スロット占有読取り mode が返す `(memory_no, raw_code)` を、**1 transaction** で `plu_slots` と照合する。途中失敗時は slot、app_settings、operation_logs をまとめて rollback する。

| レジ観測 | 現在 status | 結果 |
|---|---|---|
| 空 | free / external | free。scanning_code を NULL |
| 空 | reserved | reserved を維持 |
| 空 | active | active を維持し `missing_on_register`。その JAN の `plu_target=1` の商品を dirty |
| 同一コード | reserved | active。activated_at を更新 |
| 同一コード | active / external | 現 status を維持 |
| occupied | free | 対象の JAN と一致し、その JAN に `reserved` / `active` slot が無ければ active として採用（activated_at）。その JAN が `reserved` / `active` slot を既に持つなら、観測した枠は external（観測コードを保持。アプリの枠と memory No. は変えない。`duplicate_on_register`）。それ以外は external |
| 別コード | reserved | 観測値を external とし `reservation_dropped`。その JAN は次の prepare で枠を取り直す |
| 別コード | active（その JAN に対象の商品がある） | app の active を維持し conflict。その JAN の `plu_target=1` の商品を dirty |
| 別コード | active（その JAN に対象の商品が無い。売るのをやめた商品・JAN を直した商品の前の JAN の枠） | 観測値を external とする（`slot_released_on_register`）。アプリが書く商品が無いので、レジ側の登録を書き直さない |
| 別コード | external | 観測値で external を更新 |

表の判定は、どの枠も照合の前の状態（今の TX が始まる前の `plu_slots`）で行い、同じ照合の中で先に変えた枠の結果を後の枠の判定に使わない。ただし同じ Z004 の中で同じ JAN を複数の枠で観測したときの扱いは、次の最小番号の規則が 1 つに決める。free slot 上で同一の対象の JAN が複数観測され、その JAN に `reserved` / `active` slot が無い場合は、最小 memory No. だけを active として採用し、残りを external にする（観測コードを保持。`plu_slots` の partial UNIQUE は `reserved` / `active` だけにかかるので、同じコードの external は複数あってよい。[plu-tables](../db-design/plu-tables.md)）。

照合の規則は、割当て後・反映前のレジ側の変化（予約中の枠に別のコードが入る、アプリが持つ JAN をレジが別の枠に持つ）を含めて D-117 (4) で残す。アプリはレジ側の重複を消さない（clear 行を持たない）。売上は JAN で商品へたどるので在庫は誤らないが、レジがどちらの枠で売るかによってレジの値段が前の値段になりうる（D-117 の Guarantee range）。

照合後、同じ TX で `app_settings` の key `plu_register_snapshot_at` と `plu_register_snapshot_settlement_no`（渡された精算回数）を更新し、件数（free / external / app 管理 / conflict / missing / dropped / duplicate / released）を operation_logs（`plu_register_snapshot_import`）に記録する。実コード・名称・単価は log に含めない。

照合日時（`plu_register_snapshot_at`）が無い状態（一度も照合していない・migration の後・restore の後に照合日時が無い〈1 組を引き継がなかったときと、復元の前の DB に照合日時が無かったとき〉。§16.8）の `prepare_plu_export` は `BizError::ValidationFailed`（reason=`register_snapshot_required`、文言「レジの登録状況の照合が済んでいないので書き出せません。PLU 書出しの画面の案内に従ってください」）で拒否する（読む前に空きを仮定しない gate。D-117 (3)）。文言は止まった理由に依らず、理由ごとの直し方は UI-08 の未照合の知らせが持つ（[67 §67.9](67-ui-plu-export.md)）。

```rust
pub fn get_plu_slot_summary(conn: &DbConnection) -> Result<PluRegisterSnapshotSummary, BizError>
```

`plu_register_snapshot_at`（未照合は `None`）と、key `plu_register_snapshot_settlement_no` があるか（`has_settlement_no`）と、照合日時があり key を `parse_settlement_no` で読めるときの精算回数（`settlement_no`。§16.2）を read-only で返す。

### 16.4 prepare_plu_export（BIZ-04-D4 / SPEC-PLS-D3、D5）

```rust
fn prepare_plu_export(
    conn: &mut DbConnection,
    req: PluExportPrepareRequest,
) -> Result<PluExportPreparedResult, BizError>
```

prepare は **1 transaction** で対象抽出、JAN bucket / dedup、slot 予約、IO-04 行生成まで行う。

1. snapshot gate を検査する。
2. `plu_target=1`、未廃番、13 桁数字かつ check digit 有効な JAN を対象にする。出力の候補の JAN は、Full は対象の JAN の全部、Diff は未反映（`plu_dirty=1`）の対象の商品を 1 つでも持つ JAN。JAN 不備（Diff は未反映の商品だけ）と同一 JAN の売価・税率不一致は理由付き `excluded` とし、既存 slot を変更せず出力もしない。
3. 同一 JAN 群は、Diff も Full も、その JAN の対象の商品の全員で作る（未反映の商品だけで作らない。共有 JAN の片方だけ売価・税率を直すと、未反映の商品だけの群は不一致を見逃して書き出す。D-168）。D-028 の代表行規則を維持し、`target_product_codes` へ群の全 member を持つ。
4. 既存 `reserved` / `active` slot は sticky allocation として再利用する（対象外にした後に対象へ戻した商品も、前と同じ枠を使う）。
5. `reserved` / `active` を持たない JAN は、同一コードの `external` slot があれば新規予約せず、memory No. が最小のその slot を `active`（activated_at=now）として採用する（レジ既存登録の app 管理への移行）。`external` も無ければ memory No. が最小の `free` slot を `reserved` にする。空きがなければ `NoFreeSlot` へ積み、他の JAN の生成を続ける。固定件数との比較で prepare 全体を拒否しない。
6. Diff は未反映の対象の商品を持つ JAN の product 行（手順 2 の候補）、Full は対象の JAN の `reserved` / `active` slot の product 行を作る。`external` / `free` と、対象の商品を持たない JAN の slot（売るのをやめた商品・JAN を変えた商品の前の JAN）はどちらにも含めない。
7. 要修正判定中の JAN に既存 slot がある場合、その slot を維持し、Diff / Full とも出力しない。
8. IO-04 へ `memory_no` 付き行を渡し、行ごとの照合の値（§16.2 の `content_hash`）を `prepared_rows` に入れる。成功時に予約を commit し、同じ snapshot と商品状態での再 prepare は同じ memory No. を返す。

対象行がない場合は validation error とし、文に除外した商品の商品コードと理由を並べる。13 桁 JAN を確かめる案内は、JAN の理由（未登録・13 桁でない・check digit 不正）の商品があるときだけ文に入れる（空き枠の不足と売価・税率の不一致は、JAN を直しても書き出せない）。prepare 成功は CV17 / レジ反映の証明ではなく、商品 `plu_dirty` と `plu_exported_at` は confirm まで変更しない。

### 16.5 confirm_plu_export_saved（BIZ-04-D5 / SPEC-PLS-D4、D5）

```rust
fn confirm_plu_export_saved(
    conn: &mut DbConnection,
    req: PluExportConfirmRequest,
) -> Result<PluExportConfirmResult, BizError>
```

prepare が返した exact `memory_no` / product_code set を **1 transaction** で再検証する。重複（1 行の中の同じ商品コードを含む）、範囲外、存在しない slot、期待 status と不一致の payload は全体を拒否する。

- 出力の行の照合（D-160 (5)、D-168）: 行ごとに、その枠の JAN の今の対象の商品の全員から prepare と同じ規則（§16.4 手順 3 の代表行、IO-04 の 1 行）で照合の値を求め直し、request の `content_hash` と比べる。合否はこの値（file に書く行の byte 列）だけで決める。
- 一致する product 行: `reserved -> active`、`activated_at=now`（照合で既に active なら維持）。その行の商品のうち今も対象の商品（`plu_target=1`・未廃番）を `plu_dirty=0`, `plu_exported_at=now` にする。`updated_count` は、このうち確認の前に `plu_dirty=1` だった商品の数（反映済みだった商品を、外した数に入れない）。群の代表が替わっても行が同じなら一致する（レジの登録はもう正しい）。
- 一致しない product 行（保存の後に名称・売価・税率・部門リンクのどれかが変わって行が変わった、群が不一致になった、群の代表が替わった、今の商品を PLU の文字コードで表せず行を作れない、対象の商品が無くなった）: 枠を変えず、その行の商品のうち今も対象の商品（`plu_target=1`・未廃番）を未反映にして `remaining_products`（商品コード・名称・理由）で返す。理由は行ごとに 1 つで、今の群の代表（最小の商品コード）が保存の時点の代表（`target_product_codes` の最小の商品コード。prepare は群の全員を入れる。§16.4 手順 3）と違えば `representative_changed`、同じなら `content_changed`（知らせの文を場合で分ける。owner の決定 2026-11-27、repo 外の回答台帳 TD-951）。反映済みだった商品も `plu_dirty=1` にする（共有 JAN の代表を廃番にした後は、残った商品が新しい代表になり、レジの行を書き直す要がある。owner の決定 2026-11-27、repo 外の回答台帳 TD-947）。もう対象でない商品（廃番・対象外）は、一致する行でも一致しない行でも変えず、数えず、返さない（廃番にした前の代表を、外した数に入れない）。`remaining_products` の商品はどれも未反映の一覧（§16.6.1）にあり、次の Diff の候補になる。error にしない（ほかの行は外す）。UI がその場で名指しして、理由ごとの文で書き出し直すよう知らせる（[67 §67.9](67-ui-plu-export.md)）。保存した file はその商品の古い内容を持つので、外すと店主が直した値がレジへ行かないまま反映済みになる。
- retry: 既に同じ結果へ遷移済みなら idempotent success とする。別 JAN / 別 status への変化は拒否する。
- operation_logs: 外した product 件数（`updated_count`）、残した件数、confirmed_at を記録し、実コードを記録しない。

書出しと「未反映から外す」の 2 段は D-027 の理由で残す（CV17 の取込みに失敗しても、外すまでは同じ商品が差分に残る）。通常の経路では confirm で既に `active` なので、次の締めの照合は「同一コード × active」（維持）になり、反映したコードが観測で裏づく（照合はコードだけを比べる）。confirm をしなかった枠だけが、照合の「同一コード × reserved」で `reserved -> active` になる。単価・課税方式・部門リンクの反映は Z004 に無く、精算の前には分からないので、照合を「未反映から外す」の代わりにしない（D-117 (6)・(7)）。

### 16.6 商品の状態が変わったときの枠（BIZ-04-D6 / SPEC-PLS-D4、D-117 (1)）

枠は JAN ごとに永続し、アプリは解放しない。BIZ-01 から BIZ-04 の解放を呼ぶ契機は無い。

| 商品の変化 | 枠 | 商品 |
|---|---|---|
| `plu_target: 1 -> 0`、廃番化（同時に `plu_target=0`） | 状態を変えない（`reserved` / `active` のまま）。Diff / Full に出さない。レジには前の登録が残る | 同じ JAN の対象の商品の群がレジへ出す行（§16.4 手順 3 の代表行、IO-04 の 1 行）が変わるときは、残る代表を `plu_dirty=1`（[30 §4.4](30-biz-product-service.md) 手順 5a。確認〈§16.5〉を終えた後に代表を対象外・廃番にしても、残った代表が未反映の一覧と次の Diff に出る）。行が同じなら変えない |
| `plu_target: 0 -> 1`（廃番解除の後の再対象化を含む） | その JAN の枠があれば次の prepare で同じ枠を使う | `plu_dirty=1` |
| `plu_target=1` の商品の `jan_code` の変更 | 前の JAN の枠は状態を変えず残す。新しい JAN は次の prepare で枠を予約する | `plu_dirty=1`。前の JAN の群がレジへ出す行が変わるときは、その群の残る代表も `plu_dirty=1`（同上） |

前の JAN の枠のバーコードでレジが売った分は、次の Z004 にその JAN の行で出る。その JAN を持つ商品が無ければ、取込みは `unmatched_product` の行エラーで知らせる（[32](32-biz-csv-import-service.md) §15.3 手順 4 b〈Stage 2〉。黙って誤った商品へ付けない）。同じ商品へたどる経路は前の JAN の別名（D-122、proposed・未実装。[30](30-biz-product-service.md) BIZ-01-D9、[master-tables](../db-design/master-tables.md) §1a）: JAN を直すときに前の番号の現物が「ある」と答えた商品だけ、取込みがその JAN の行を別名で同じ商品へ入れる。別名は枠と独立で、本節の枠の扱い（状態を変えず残し、書き出さない）・§16.3 の照合・prepare・confirm は別名を読まず書かない。前の JAN の枠の値段はレジに残った前の値段のまま（売るのをやめた商品と同じ受け入れ済みの限界、D-117 の Guarantee range）。廃番解除は `plu_target` を自動復帰させない。

枠を解放する関数（`release_plu_slot_for_jan`）は D-117 (1) で撤去した。

#### 16.6.1 list_plu_dirty

```rust
fn list_plu_dirty(conn: &DbConnection) -> Result<Vec<Product>, BizError>
```

`plu_target=1 AND plu_dirty=1 AND is_discontinued=0` の商品（未反映の、対象の商品。§16.2 の「対象」と同じ範囲で、廃番の商品は入れない）を product_code 順で返す read-only query。UI-00 の `PluNotificationBar` と UI-08 の既存 preview 契約を維持し、slot 予約・snapshot・集計状態を変更しない。未反映の商品は溜まり、店主は PLU を変えるとき（新商品・値段の変更）に CV17 をまとめて開いて 1 回で反映する（D-117 (6)）。

### 16.7 IO / repository への依存

| 依存 | 用途 |
|---|---|
| `io::z004_parser::parse_plu_register_snapshot` | layout A 全スロット占有の読取り |
| `io::z004_parser::parse_z004` の `ParseResult.settlement_metadata`（精算の識別メタ） | 照合に使う Z004 の選択（§16.3 手順 1）。選ぶための関数を IO-02 に足さない（`extract_settlement_metadata` は private のまま）。`parse_z004` が `Err` の bytes は読めない bytes として使わない（D-168） |
| `db::plu_slot_repo` | snapshot 照合、最小空き予約、sticky 取得、confirm の状態遷移、精算回数の読み方（`parse_settlement_no`）と PLU の記録の 3 つの key 名（restore と同じものを使う） |
| `db::product_repo` | PLU target 抽出、同一 JAN 群、dirty 更新（restore の後に対象の全部を未反映に戻すのは MNT-01 が `mark_all_plu_targets_dirty` で行う。71 §71.7 ステップ 6a） |
| `io::plu_formatter::generate_plu_tsv` | memory No. 付き product 行の 11 field 出力（1 行の byte 列は IO-04 の `format_plu_row`。照合の値の入力も同じ関数。[25 §12.6](25-io-plu-formatter.md)） |
| `db::operation_log_repo` | snapshot / prepare / confirm の要約記録 |

### 16.8 Error / Recovery

- 保存キャンセル・保存失敗: 同じ mode を再 prepare すると予約済み memory No. を再利用する。
- CV17 取込み失敗: Diff か Full を書き出し直す（前に保存した file は使わない。保存の後の SD の読取りの照合で枠が変わりうるため〈予約中の枠の `reservation_dropped`、対象の商品を持たない JAN の枠の external 化。§16.3〉。書き出し直しは sticky で同じ memory No. を使い、照合で枠が変わっていれば新しい枠を取る。`plu_dirty` は confirm まで残る〈D-027〉）。
- DB の restore の後: restore（[71 §71.7](71-mnt-backup.md) `restore_backup` のステップ 6a、MNT-01-D13、D-176）は、PLU の記録の 1 組（`plu_slots` の全行・`plu_register_snapshot_settlement_no`・`plu_register_snapshot_at`・待つ印）を復元の前の DB から引き継ぎ、古い方へ戻さない。復元の前の DB に照合日時があれば、書出しは restore の前と同じに続けられ、restore の前に最後に読んだ SD と同じ精算回数の SD・それより古い SD は照合しない（§16.3 手順 2）。引き継がないとき（復元の前の DB に精算回数の key が無い・backup の方が精算回数が大きい・復元の前の DB を読めない。71 のステップ 6a の表）は、照合日時を消し、既存の gate（§16.3 の `register_snapshot_required`）で次に照合するまで書出しを止める。このとき backup の時点と等しい精算回数の SD も照合しない（§16.3 手順 2）。復元の前の DB に精算回数の key が無い（新しい PC）ときは待つ印が付き、戻した後に最初に読んだ SD では精算回数を覚えるだけで、それより後の締めの SD を読むまで書出しが止まる（§16.3 手順 2 の待つ印の表）。止まっている間、UI-08 は止まった理由と直し方を知らせる（[67 §67.9](67-ui-plu-export.md)。`has_settlement_no` が true なら snapshot required after restore、false なら snapshot required）。restore はあわせて、復元した DB の PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す: 商品の値段・名称は backup の時点へ戻り、レジは戻らないので、次の差分が JAN ごとに同じ枠（引き継いだ枠の sticky）へ復元した DB の内容で書き直す。restore の前に保存した書出しの confirm は、今の規則（§16.5）のまま決まる。前の版の DB は、起動と復元の open が流す migration（[22 §24](22-mnt-migration.md) の手順 6）が照合日時を消す（D-168）。残る限界は D-176 の Guarantee range が持つ。
- snapshot conflict: active slot を勝手に external / free へ変えず、商品を dirty にする（次の書出しでアプリのコードを書き直す）。
- 占有の照合の失敗: BIZ-08 は IO-09-D4 の形の検査で外れた Z004 と読めない Z004 を除いて渡す（37 §37.9 手順 10）。行数と中身の検査は IO-02 `parse_plu_register_snapshot` が行い、`ImportError` なら照合しない。どちらも前回の照合を保ち、CMD-12 の scan は失敗にしない（§16.3）。
- `NoFreeSlot`: 該当 JAN だけを excluded とし、既存 slot と他の生成行を保持する。

### 16.9 対応不変条件

- 同一 JAN は同一 memory No. を sticky に使い、prepare 順序や画面 filter で番号を変えない。
- app は Z004 snapshot なしに空き slot を仮定しない。
- app は枠を消さず、アプリ管理の枠（`reserved` / `active`）の JAN をアプリの操作で別の JAN に変えない（使い回さない）。DB の restore も、復元の前の DB のアプリ管理の枠を 1 組で引き継ぎ、backup の時点の空きへ戻さない（引き継がない場合は 71 §71.7 ステップ 6a の表。§16.8）。アプリ管理の枠が別のコードの枠になるのは、照合でレジ側に別のコードを観測したとき（予約中の枠の `reservation_dropped`、対象の商品を持たない JAN の枠の external 化）だけである。`external` と `free` の観測の更新は §16.3 の照合の表に従う。
- `external` / `free` と対象の商品を持たない JAN の slot は出力しない。要修正中の既存 slot は維持して出力しない。
- Diff / Full とも CV17 投入可能。Full は対象の JAN の app 管理 slot 全体、Diff は未反映の対象。
- slot 状態は売上、在庫、会計集計へ影響させない（SPEC-PLS-D8）。
