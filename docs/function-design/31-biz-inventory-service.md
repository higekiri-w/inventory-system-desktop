## 12. BIZ-02: 在庫変動ロジック

### 計数の置き場と在庫の求め直しの契約（D-118）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D1〜D3）の BIZ の中心。会計の売上は、Square の売上から在庫を求める段（[D-194](../adr/2026-12-18-square-register.md) の L6）で足す。

- 求め直しの関数（module `biz::stock_ledger`。シグネチャは下の「求め直しの関数のシグネチャ」）: `derive_stock`（読取りだけ。整合性の検査〈[36](36-biz-integrity-check.md)〉が使う）と、`recompute_stock`（`derive_stock` と同じ規則で求め、写し〈`stock_quantity`・`stock_recheck`・`stock_range_low`・`stock_range_high`〉を同じ TX で書く）。`DerivedStock` は `stock`（写しの値）、`range: Option<(i64, i64)>`（最小と最大。あれば要再確認）。その商品の、取り消していないいちばん新しい計数 1 つを土台にし、ADR D3 の判定表で、それに入っていない `is_voided=0` の movement の和・決まらない記録・範囲を求める。計算は `derive_ledger`（計数・movement・基準日を引数に取り、DB を読まない）が持ち、棚卸しの評価と完了の後の差（[35](35-biz-stocktake-service.md)）も同じ関数に、使う計数と基準日を渡す。写しを書くのは `recompute_stock` だけ（[21](21-io-inventory-repo.md) の `update_stock_quantity` を呼ぶのはこの関数 1 つ）。
- 求め直す商品は ADR の横断の表の「求め直す商品」の列（D2 の原理: 求め直しの入力が変わる TX は、その入力に依る全ての商品を求め直す）。
- `apply_stock_change` は、movement を業務日付きで INSERT してから、その商品を `recompute_stock` で求め直す。呼ぶのは入出庫の 3 業務（入庫・廃棄・振替）で、header の日付を渡す（日付の意味は品が動いた日〈入庫は品が届いた日で、納品書の日付ではない〉で、ADR D3 の入出庫の窓はこの日付に依る）。`stock_after` は、同じ TX で求め直した写しの値を、その TX で書いた新しい movement に書く。順は、movement を仮の `stock_after`（NOT NULL のため）で INSERT し、`recompute_stock` の後に同じ TX でその TX の新しい movement の `stock_after` だけを UPDATE する（後入力で前に入った記録があっても既存の movement は書き換えない）。在庫の上限の検査（`999999999`）は `recompute_stock` が写しを書く直前の 1 か所に置く（求めた値と範囲の両端に当てる）。
- 振替（下の §12.6b の `create_transfer`、D-143）も同じ形で `apply_stock_change` を呼ぶ（header の日付 `transfer_date`。日付の意味は品を詰め替え・切り分けた日）。
- 入出庫の 3 業務の `stock_after`: `apply_stock_change` は呼出しごとに、その呼出しが INSERT した movement（id で指す）の `stock_after` だけを、その直後の `recompute_stock` の写しの値で書く。同じ要求に同じ商品の明細が複数あれば、明細の順の途中の値になる。
- 業務日の形と暦の検査（`validate_business_date`。業務日を書く側の検査の唯一の置き場）: `biz` の共有の関数 1 つで、(1) 形: 長さ 10 バイトの ASCII で、5・8 文字目が `-`、ほかの 8 文字が数字（`[0-9]{4}-[0-9]{2}-[0-9]{2}`）。合わなければ「日付の形式が不正です（YYYY-MM-DD）」。(2) 暦: 形の合う文字列を `chrono::NaiveDate::parse_from_str(_, "%Y-%m-%d")` で読み、読めなければ「存在しない日付です」。どちらも `ValidationFailed`。形を先に見るのは、chrono の `%Y-%m-%d` が `2026-4-7`・` 2026-04-07`・`+2026-04-07` を読み、`-0001-04-07`・`+10000-04-07` は読んで同じ文字列に書き戻すので、読めることも書き戻しの一致も 10 文字の形を保証しないため（形の合う文字列では、読めることと SQLite の `date(d) IS d` が一致し、読んだ日付の書き戻しは入力と同じ。packet の Contract Probe P6・P7）。入庫・廃棄・振替の 3 つの `create_*` は header の日付（`receiving_date`・`disposal_date`・`transfer_date`）を、DB を見ない検証の段（冪等の再送の判定と TX より前）でこの関数に通し、外れたら何も書かない。窓の判定（ADR D3）は日付を文字列の大小で比べるので、形の違う日付を黙って通さない（DB の CHECK は形だけを見る。[tracking](../db-design/tracking-system-tables.md)）。初期在庫の movement の業務日は、商品を登録した TX の PC の今日（`chrono::Local` を `%Y-%m-%d` で書く）。
- 冪等な要求の再送は新しい movement を作らない。
- list_inventory_records の棚卸し差異の集計は [65](65-inventory-record-traceability.md) の新契約に従う（計数は movement を作らない）。

求め直しの関数のシグネチャ（crate の外から呼ばないので `pub(crate)`。`recompute_stock` は `apply_stock_change` と同じく第 1 引数を借りた transaction にし、TX の内側に限ることを型で強制する。`src-tauri/tests/design_compliance_test.rs` の allowlist には足さない）:

```rust
pub(crate) fn derive_stock(conn: &DbConnection, product_code: &str) -> Result<DerivedStock, BizError>
pub(crate) fn recompute_stock(tx: &rusqlite::Transaction<'_>, product_code: &str) -> Result<DerivedStock, BizError>
```

### 単位と原価の精度の契約（D-113）

[共通規則](10-common-rules.md) SPEC-UNIT-D2・D5・D6・D11 の BIZ-02 の側。単位・上限・行の金額・原価の 1/100 円は現行の契約。

- 入庫・廃棄の Request の `quantity` は在庫の数量の正の整数（長さの商品は cm）。m の入力は UI が cm に直して送る（SPEC-UNIT-D3）。BIZ の検証（INV-1a）は上限を持つ（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」）: 1 明細の数量は 1 以上 `9999999`。`quantity <= 0` の検証の隣（`src-tauri/src/biz/inventory_service/receiving.rs` の `create_receiving`・`src-tauri/src/biz/inventory_service/disposal.rs` の `create_disposal`）で全明細を検査する。越えれば `ValidationFailed`（`明細{n}: 数量が大きすぎます`）で何も書かない。`apply_stock_change` は、計算の後の `stock_after` の絶対値が在庫の上限 `999999999` を越えれば、書く前に `ValidationFailed`（`在庫数が大きすぎます`）で TX 全体を戻す（`recompute_stock` が写しを書く直前の検査。上の D-118 の節）。`create_receiving`・`create_disposal` は、保存の前に明細から行の金額（`cost_line_centi`）と合計（`cost_total_yen`）を求めて `check_safe_integer`（`±9007199254740991`）に通し、範囲外は `ValidationFailed`（`合計金額が大きすぎます`）で TX 全体を戻す（在庫・記録・明細・変動・操作ログを書かない。`src-tauri/src/biz/inventory_service/receiving.rs`・`src-tauri/src/biz/inventory_service/disposal.rs` の `check_safe_integer` の呼出し）。保存した明細は書き換えないので、記録詳細（§12.6a）が同じ明細から求める合計は検査した値と同じになり、記録詳細の読取りに範囲の検査を置かない。
- 入庫・廃棄の明細の原価は `cost_price_centi`（1/100 円、`決定（owner、D-113 J2）`。原価の lane、D-128）。BIZ は明細の原価も 0 以上・`99999999`（`999999.99` 円。`MAX_COST_PRICE_CENTI`）以下を負の検査の隣（`src-tauri/src/biz/inventory_service/receiving.rs` の `create_receiving`・`src-tauri/src/biz/inventory_service/disposal.rs` の `create_disposal` の `MAX_COST_PRICE_CENTI` の検査）で検査し、超えれば `ValidationFailed("原価が大きすぎます")`（SPEC-UNIT-D5。UI を通らない IPC でも上限を超える値を保存しない）。§12.3 の原価の差分（CostDiff）は 1/100 円の値で完全一致を比べる。§12.8 の fingerprint の item 行の原価は 1/100 円の 10 進文字列にする。
- §12.6a の入庫・廃棄の記録詳細は、明細の数量・原価・商品の単位から行の金額と合計を BIZ が求める（SPEC-UNIT-D6。`biz::unit_amount`）。IO は金額を計算しない（[21](21-io-inventory-repo.md) §10.2・§10.5 の手順 3）。wire は行の金額を 1/100 円の整数の十進の文字列（`line_cost_centi`・`line_loss_cost_centi`。i128 の値を損失なく運ぶ。SPEC-UNIT-D6）、合計を円の整数（`total_cost`・`total_loss_cost`、今の型のまま）で返す。入庫の丸めは TD-023 と同じ（`決定（owner、D-113 J3）`）、廃棄も TD-023 に合わせる。
- 記録詳細と入出庫の行の `stock_unit` は `ProductStockUnit`（SPEC-UNIT-D11）。
- 入庫・廃棄の保存の結果の在庫警告 `stock_warnings`（`{商品名}: 在庫がマイナスになりました（{stock_after}）`。`src-tauri/src/biz/inventory_service/` の `receiving.rs`・`disposal.rs` の `create_*` が同じ関数〈`negative_stock_warning_message`〉で書く）は、長さの商品（`m`）の `stock_after` を SPEC-UNIT-D3 の m の形に整形して入れる（-30 → `（-0.3 m）`）。個数の商品の文は `（-2）`。整形は TS の formatter と同じ規則の Rust の関数 1 つ（`format_length_m`）で行い、golden の表を共有する（SPEC-UNIT-D9）。owner の決定 TD-203（SPEC-UNIT-D3 の表示する所の表の 10）。

### 12.1 モジュール構成

```
src-tauri/src/
  biz/
    mod.rs                -- pub mod inventory_service を追加
    product_service.rs    -- 既存（BIZ-01）
    inventory_service.rs  -- 在庫変動の業務ロジック（本セクション。振替は inventory_service/transfer.rs、§12.6b、D-143）
    stock_ledger.rs       -- 在庫の求め直し（入出庫が計数に入るかの判定、範囲の計算、写しの書込み）
```

### 12.2 apply_stock_change（共通在庫変動 — 内部関数）

**関数要求**: 商品の在庫数を変動させ、inventory_movements に履歴を記録する。全ての入出庫処理から呼ばれる共通内部関数

**シグネチャ**:
```
fn apply_stock_change(      // pub(crate)
    conn: &Transaction<'_>, // 借りた transaction（rusqlite::Transaction）。通常の接続は渡せない
    product_code: &str,
    business_date: &str,    // 並びの鍵の業務日（YYYY-MM-DD。形と暦は呼出し元が validate_business_date で検査済み）
    quantity: i64,          // 在庫視点: +増加 / -減少（BIZ層が符号変換済み）
    movement_type: MovementType,
    reference_type: ReferenceType,
    reference_id: i64,
    note: Option<&str>,
    in_count_id: Option<i64>, // もう数えてあるか（§12.3）。仕入れのほかは None = 業務日で決める
) -> Result<StockChangeOutcome, BizError>
```

**StockChangeOutcome構造体**:
- stock_after: i64（求め直した写しの値）
- negative_stock_warning: bool（stock_after < 0 なら true）
- stock_unit: ProductStockUnit（商品の単位。在庫警告の文の整形に使う）

**前提条件**: この関数は呼び出し元のトランザクション内で実行される。第 1 引数を借りた transaction（`&rusqlite::Transaction<'_>`）にし、TX の内側に限ることを型で強制する（通常の接続を渡すコードはコンパイルできない。repo 関数へは `Deref` で `&DbConnection` として渡る）。自身ではトランザクションを開始しない。inventory_movements の INSERT・写しの求め直し（`recompute_stock`）・その movement の `stock_after` の UPDATE は同一TX内で常にセットで実行される。いずれかが失敗した場合、呼び出し元のTX全体がROLLBACKされる（rusqlite::Transaction RAII による自動ROLLBACK）

**処理ステップ**:
1. product_repo::find_by_product_code(conn, product_code) → product
   - None → BizError::NotFound("商品が見つかりません: {product_code}")
   - quantity が正で、在庫の多いほう（要再確認なら範囲の上、ほかは写し）が 0 以下なら、`old_tag_price` を NULL にする。売り切れの後に入った品には、今の売価の値札が付いている（[37](37-biz-register-items.md) の SPEC-RITEM-D3）
2. inventory_repo::insert_movement(conn, &NewMovement { product_code, movement_type, quantity, stock_after: 今の写しの stock_quantity（仮の値。NOT NULL のため）, reference_type: Some(reference_type), reference_id: Some(reference_id), note, business_date, in_count_id }) → movement_id
3. biz::stock_ledger::recompute_stock(conn, product_code) → stock_after = 求め直した写しの値（写しを書く。在庫の上限の外は書く前に `ValidationFailed("在庫数が大きすぎます")` で TX 全体を戻す）
4. [21](21-io-inventory-repo.md) の `update_movement_stock_after(conn, movement_id, stock_after)`（この呼出しが INSERT した movement だけ）
5. StockChangeOutcome { stock_after, negative_stock_warning: stock_after < 0, stock_unit: product.stock_unit } を返す

---

### 12.3 create_receiving（入庫記録）

**関数要求**: 入庫記録ヘッダと明細を登録し、各明細について在庫を増加させる

**シグネチャ**:
```
fn create_receiving(conn: &mut DbConnection, req: ReceivingCreateRequest) -> Result<ReceivingCreateResult, BizError>
```

**ReceivingCreateRequest構造体**:
- idempotency_key: String（UI/caller が1保存試行単位の安定キーとして生成し、CMD層は中継する。BIZ層は空文字・長さ制限・重複時 fingerprint 一致を検証する）
- supplier_id: Option<i64>
- receiving_date: String（YYYY-MM-DD）
- wholesaler_id: Option<i64>（納品書の問屋。D-178）
- note: Option<String>
- items: Vec<ReceivingItemInput>
- year_answer: Option<YearAnswer>（年内に払うか翌年に払うか。`cutoff`〈聞いた境。`MM-DD`〉と `next_year`。聞かれなければ None。D-204）
- count_answers: Vec<CountAnswer>（もう数えてあるか。`count_id`〈聞いた計数〉と `included`〈true = その数に入れて数えた〉。D-204）

**ReceivingItemInput構造体**:
- product_code: String
- quantity: i64（正の整数のみ）
- cost_price_centi: i64

**ReceivingCreateResult構造体**:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>
- cost_diffs: Vec<CostDiff>（SPEC-PRV-D8 / REQ-209）

**CostDiff構造体**:
- product_code: String
- product_name: String
- master_cost_price_centi: i64
- received_cost_price_centi: i64

**在庫に入れる前に聞くこと**（D-204）:
```
fn receiving_questions(conn, wholesaler_id: Option<i64>, receiving_date: &str, product_codes) -> Result<ReceivingQuestions, BizError>
struct ReceivingQuestions { year_end_cutoff: Option<String>, counted: Vec<CountedProduct> }
struct CountedProduct { product_code: String, count_id: i64, count_value: i64, business_date: String }
```

| 聞くこと | 聞く条件 | 答えの書き方 |
|---|---|---|
| 年内に払うか翌年に払うか（仕入れに 1 回） | 問屋に年内の境があり、届いた日の月日が境より後（境の日は聞かない） | 全部の明細に `next_year` と `asked_cutoff`。聞かなければ両方 NULL |
| もう数えてあるか（商品ごと） | 商品の、取り消していないいちばん新しい計数の日が、届いた日か、それより後 | 動きの `in_count_id`。「はい」は計数の ID、「まだ」と聞かないときは 0（どの計数にも入っていない） |

- `counted` は、受けた商品の順（伝票の行の順）。同じ商品の明細が 2 つあっても、聞くのは 1 回。読取りだけで、画面の読取り（[44](44-cmd-inventory.md) §23.4）と、下の手順 5 の確かめが同じこの関数を呼ぶ。
- `in_count_id` を在庫の求め直しでどう使うかは ADR SPEC-STK-CNT-D3 の「仕入れの答え」、答えの残る限界は同じ ADR の Consequences。
- 年内か翌年かの答えは、棚卸しを終える前の一覧で明細ごとに替えられる（[35](35-biz-stocktake-service.md) §20.4a）。

**不変条件**: created=true ↔ idempotent_replay=false、created=false ↔ idempotent_replay=true。この2組み合わせ以外は生成しない

**処理ステップ**:
0. **業務日の検査（DB を見ない検証の段。冪等性チェックと TX より前）**: `validate_business_date(&req.receiving_date)`。外れたら `ValidationFailed` で何も書かない（上の「業務日の形と暦の検査」）
1. **冪等性チェック**（INV-5）
   - inventory_repo::find_receiving_by_idempotency_key(conn, &req.idempotency_key)
   - Some((existing_id, existing_fp)) の場合:
     - request_fingerprint を計算し、existing_fp と比較
     - 一致 → ReceivingCreateResult { record_id: existing_id, created: false, idempotent_replay: true, stock_warnings: [], cost_diffs: [] } を返す
     - 不一致 → BizError::IdempotencyConflict("同じ冪等キーで異なる内容のリクエストです")
2. **バリデーション（TX外）**
   a. items が空 → BizError::ValidationFailed("明細が1件以上必要です")
   b. 各item: quantity <= 0 → ValidationFailed、cost_price_centi < 0 → ValidationFailed、product_codeの存在チェック
   c. supplier_idがSome → 存在チェック
   d. wholesaler_idがSome → 存在チェック。無ければ NotFound（「問屋が見つかりません: {id}」。c の取引先と同じ扱い。D-178）
3. **request_fingerprint を計算**
4. **トランザクション開始**（conn.transaction()）
5. inventory_repo::insert_receiving_record(&tx, record) → record_id。続けて同じ TX で `receiving_questions` を求め直し、聞いた境と `year_answer`、聞いた計数の ID と `count_answers` を比べる。過不足か重なりがあれば `ValidationFailedAt`（field `receiving_questions`、「在庫に入れる前に、確かめることがあります」）で TX 全体を戻す。画面は聞くことを読み直して聞く
6. 各item: insert_receiving_item（年内か翌年かの答えつき）+ apply_stock_change(receiving_date, +quantity, Receiving, ReceivingRecord, record_id, in_count_id)
7. system_repo::insert_operation_log(operation_type="receiving_create")（`detail_json` は `record_type: "receiving_record"`・`record_id`・`item_count`・`warning_count`・`idempotency_key`）
8. **COMMIT**
9. ReceivingCreateResult の既存 field（record_id / created=true / idempotent_replay=false / stock_warnings）を構成する
10. **COMMIT 後の原価差分検出（SPEC-PRV-D8）**
   - 保存 transaction とは別の読取りで、各明細の `cost_price_centi` と現在の `products.cost_price_centi` を完全一致比較する
   - 不一致を `CostDiff { product_code, product_name, master_cost_price_centi, received_cost_price_centi }` として `cost_diffs` に積み、ReceivingCreateResult として返す
   - 差分検出は **保存 transaction の成否に影響しない**。検出失敗を理由に保存済み入庫を rollback しない
   - idempotent replay 時は step 1 で `cost_diffs: []` を返し、再提示しない

**request_fingerprint 正規化**:
- ヘッダ行: "{supplier_id}|{receiving_date}|{wholesaler_id}|{year_answer}"（`year_answer` は "{cutoff}:{next_year}"。問屋か答えの違う再送を同じ key で受けない。D-178・D-204）
- item行: "{product_code}|{quantity}|{cost_price_centi}" と、答えごとの "count|{count_id}|{included}"
- item行を行文字列全体の辞書順ASCでソート
- ヘッダ行 + item行を "\n" で結合 → SHA-256 hex digest（小文字64文字）
- 型の正規化: 整数→10進文字列（先頭ゼロなし）、Option None→"null"、日付→YYYY-MM-DD（10文字固定）
- 再送の照合は、聞くことの求め直しより前にある。保存の後に数え直しても、同じ要求の再送は前の結果を返す

---

#### 下書きからの確定（BIZ-02、REQ-201・209、D-191）

> [D-194](../adr/2026-12-18-square-register.md) で、下書きと確定の再送を商品の送信から分ける。

1. [下書き](../db-design/transaction-tables.md) の保存と確定を分離する。下書きの保存では業務記録・番号・在庫を作らない。確定は 1 つのトランザクションで書く（D-205）。書込みロックを取り、送信のキーで入庫記録を探して、次のとおりに分ける。

   | キーの入庫 | 照合値 | 下書き | 結果 |
   |---|---|---|---|
   | ある | 同じ | その入庫を指す | 前の結果を返す。何も書かない |
   | ある | 同じ | 別の入庫を指す | 競合として断る |
   | ある | 違う | 問わない | 競合として断る |
   | 無い | — | 入力中で、版が同じ | 答えを確かめて確定する |
   | 無い | — | 版が違う、削除済み、確定済み | 競合として断る |

   キーを先に見るのは、確定で版が進み、聞くことの答えも後から変わりうるため。版や答えを先に見ると、返事を失った後の再送まで断ってしまう。

   照合値は、確定の要求（下書きの ID・版・キー・別の商品だと確かめた内容・2 つの答え〈§12.3〉）だけから作り、`draft-v2:` を付けて入庫記録の `request_fingerprint` に残す。入力の中身は、保存のたびに版が進んで版が決めるので入れない。答えは下書きに保存せず、版では決まらないので入れる。§12.8 の照合値にはこの頭が付かないので、`create_receiving` の入庫と同じキーは「照合値が違う」になる。
2. 保存した版を使って検証。原価・数量の途中の入力はこの時点で [共通規則](10-common-rules.md) に従って検査し、欠落を0で補わない。問屋、取引先、既存商品、原価・数量・合計金額は §12.3 と同じ。§12.3 の聞くことは下書きの届いた日で求め、答えは確定の要求で受ける。在庫に入れるときに聞くことなので、下書きには保存しない。答えに過不足があれば確定を断り、下書きは入力中のまま残る。既存品は再読込みし、廃番・欠落・単位変更・商品名の変更は行を示して確認に戻す。番号から自動で追加・加算した行は、先頭ゼロを保った照合番号ごとに当時の唯一の有効な商品キーを保持する。繰り返し読んだ同じ根拠はまとめる。直前の加算を戻すと根拠も直前に戻る。[20](20-io-product-repo.md) の完全一致で再開時と確定の書込みロック下（今回の新商品登録前）に再照合し、同じ1件でなくなった行だけを確認に戻す。番号に対し手で選び直したらその自動選択の根拠を外して保存し直す。既存のキー・単位・廃番検査と新規行の別品確認は省かない。新規行に初期在庫を指定できない。実原価は入庫明細に、通常原価は商品に記録する。
3. [30 §4.2](30-biz-product-service.md) の一括登録を同じトランザクション内で実行し、行IDを登録した商品のキーへ解決する。既存行を含め、1商品1明細を検査する。新しい番号が必要なときだけ、番号の使い切りで伝票全体を止め、何も残さず入力へ戻す。既存品だけの別伝票まで止めない。
4. §12.3 の伝票・明細・在庫変動・ログを書き、確定結果と下書きの確定済みへの変更も同時に確定する。版は確定で 1 つ進む。途中で失敗したときも、答えの過不足で断ったときも、商品と番号を含め全体を戻し、版は進めない。同じ内容か、答えだけを直した要求なら、同じ版と同じキーでもう一度確定できる。計数などのない赤2玉と赤・青・緑各3玉なら、入庫3明細・計9玉、実原価が各300円なら税抜2,700円、現在庫は順に5・3・3。12日着の赤3玉を、13日に5玉と数えた後で入力すれば、5玉に入れて数えたかを聞く。「はい」なら履歴は+3で現在庫は5、「まだ」なら現在庫は8。数えた日に着いた分も同じで、要再確認にはならない（D-204）。
5. 成功後だけ原価差を調べ、再送では再提示しない。取消は [65](65-inventory-record-traceability.md) の D-163。入庫の移動を無効にして在庫を求め直し、商品・番号・履歴・元の確定結果を残す。古い確定を再送しても入庫は復活しない。正しい訂正は別の入庫で行う。

### 12.6 create_disposal（廃棄・破損記録）

**関数要求**: 廃棄・破損記録を登録し、在庫を減少させる

**シグネチャ**:
```
fn create_disposal(conn: &mut DbConnection, req: DisposalCreateRequest) -> Result<DisposalCreateResult, BizError>
```

**DisposalCreateRequest構造体**:
- idempotency_key: String
- disposal_date: String（YYYY-MM-DD）
- items: Vec<DisposalItemInput>

**DisposalItemInput構造体**:
- product_code: String
- quantity: i64（正の整数のみ）
- cost_price_centi: i64

**DisposalCreateResult構造体**:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>

**処理ステップ**:
0. **業務日の検査（DB を見ない検証の段。冪等性チェックと TX より前）**: `validate_business_date(&req.disposal_date)`
1. **冪等性チェック**（同パターン）
2. **バリデーション**: items空、各item の quantity/cost_price_centi/product_code検証
3. **request_fingerprint計算**
   - ヘッダ行: "{disposal_date}"
   - item行: "{product_code}|{quantity}|{cost_price_centi}"
4. **TX開始**
5. insert_disposal_record → record_id
6. 各item: insert_disposal_item + apply_stock_change(disposal_date, None, -quantity, Disposal, DisposalRecord, record_id)
7. **操作ログ**(operation_type="disposal_create")（`detail_json` は `record_type: "disposal_record"`・`record_id`・`item_count`・`warning_count`・`idempotency_key`）
8. **COMMIT**

---

### 12.6b create_transfer（振替〈詰め替え・切り分け〉の記録。D-143）

**関数要求**: 1 つの振替の記録を登録し、減らす商品（元）の在庫を減らし、増やす商品（先）の在庫を増やす。両方を 1 つの TX で動かし、片方だけが動いた状態を残さない。原価は動かさない（D-143 (4)）。module は `biz::inventory_service::transfer`（`src-tauri/src/biz/inventory_service/transfer.rs`）。

**シグネチャ**:
```
fn create_transfer(conn: &mut DbConnection, req: TransferCreateRequest) -> Result<TransferCreateResult, BizError>
```

**TransferCreateRequest構造体**:
- idempotency_key: String
- transfer_date: String（YYYY-MM-DD。詰め替え・切り分けた日）
- items: Vec<TransferItemInput>

**TransferItemInput構造体**:
- product_code: String
- direction: TransferDirection（`"out"` = 減らす / `"in"` = 増やす。generated enum、D-061）
- quantity: i64（正の整数。その商品の在庫の数量の単位〈個数は 1 単位、長さは cm〉。SPEC-UNIT-D2）

**TransferCreateResult構造体**（廃棄の `DisposalCreateResult` と同じ形）:
- record_id: i64
- created: bool
- idempotent_replay: bool
- stock_warnings: Vec<String>

**処理ステップ**（検証は全て書く前。順は廃棄の §12.6 と同じで、振替だけの検査は手順 1 と 5 の 2 つ）:
0. **冪等キーの検査**: trim して空なら `ValidationFailed("冪等性キーは必須です")`、255 文字を越えれば `ValidationFailed("冪等性キーは255文字以内です")`
1. **明細の形の検査（DB を見ない）**: items が空なら `ValidationFailed("明細が1件以上必要です")`。減らす明細と増やす明細のどちらかが無ければ `ValidationFailed("減らす商品と増やす商品を1つ以上ずつ入れてください")`
2. **業務日の検査**: `validate_business_date(&req.transfer_date)`（「業務日の形と暦の検査」）
3. **request_fingerprint 計算**: ヘッダ行 `"{transfer_date}"`、item 行 `"{direction}|{product_code}|{quantity}"`（§12.8 の正規化。行は辞書順に並べる）
4. **冪等性チェック**（同パターン。同じ key と同じ fingerprint は `idempotent_replay`、違えば `IdempotencyConflict`）
5. **明細の検証（DB 参照あり。明細の番号は items の順の 1 から）**: quantity が 0 以下なら `明細{n}: 数量は1以上必要です`、`MAX_LINE_QUANTITY` を越えれば `明細{n}: 数量が大きすぎます`（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」(a)）。同じ product_code が items に 2 回目に現れたら `明細{n}: 同じ商品が2回入っています（{product_code}）`（向きを問わない。減らす商品を同じ記録で増やすことはできない）。商品が無ければ `BizError::NotFound("商品が見つかりません: {product_code}")`
6. **TX開始**
7. insert_transfer_record → record_id（IO が冪等キーの重複を返したら、廃棄の §12.6 と同じく再送の判定へ回す）
8. 各 item を items の順に: insert_transfer_item + apply_stock_change(transfer_date, 減らす明細は -quantity・増やす明細は +quantity, Transfer, TransferRecord, record_id, None)。在庫が負になった商品は `negative_stock_warning_message` を `stock_warnings` に足す（商品名の順、同じ名はキーの順。重複なし。廃棄と同じ）
9. **操作ログ**（operation_type=`"transfer_create"`、summary `詰め替え・切り分け記録作成（{明細の数}明細）`、detail_json は `record_type: "transfer_record"`・`record_id`・`out_count`・`in_count`・`warning_count`・`idempotency_key`）
10. **COMMIT**

**在庫の求め直しとの関係（D-118）**: 各明細の movement は `apply_stock_change` が業務日 `transfer_date` で書き、その商品を求め直す（上の「計数の置き場と在庫の求め直しの契約」の入出庫と同じ。ADR SPEC-STK-CNT-D3 の判定表の「入出庫の movement」の行）。求め直しは movement の種類で分けないので `biz::stock_ledger` は変えない。初期在庫の印（`reference_type IS NULL AND movement_type = 'receiving'`）に振替の movement は当たらない（`reference_type` が `transfer_record`）。

**原価・金額**: 明細に原価を持たず、金額を求めない（円の合計の検査〈共通規則 (c)〉は当たらない）。商品の原価（`products.cost_price_centi`）を読まず書かない。

**read**: `get_transfer_record(conn, record_id)` は §12.6a のとおり、IO の `get_transfer_record_detail`（[21](21-io-inventory-repo.md) §10.5a）の NotFound を `BizError::NotFound("詰め替え・切り分けの記録が見つかりません: {record_id}")` に変え、movements の `source` を補う（`resolve_movement_source` の `TransferRecord` は label `詰め替え・切り分け #{id}`・route `/inventory/transfer/records/{id}`）。

**enum 契約化（D-061 / D-064）**: `direction` は generated enum `TransferDirection` で検査し、DB の CHECK（`transfer_items.direction`）と同じ値の集合を持つ。

---

### 12.6a 業務記録詳細 read 関数

**関数要求**: 入出庫履歴・在庫変動追跡の詳細画面用に、業務記録ヘッダ、明細、関連 `inventory_movements` を読み取り専用で返す。BIZ 層は IO 層の detail に対して `MovementRecord.source` を補完し、存在しない記録は `BizError::NotFound` に変換する。

**シグネチャ**:
```
fn get_receiving_record(conn: &DbConnection, record_id: i64) -> Result<ReceivingRecordDetail, BizError>
fn get_disposal_record(conn: &DbConnection, record_id: i64) -> Result<DisposalRecordDetail, BizError>
fn get_transfer_record(conn: &DbConnection, record_id: i64) -> Result<TransferRecordDetail, BizError>  // §12.6b、D-143
```

**処理ステップ**:
1. 対応する IO detail 関数を呼ぶ
2. IO 層の NotFound は記録種別名を含む `BizError::NotFound` に変換する
3. その他の IO エラーは `BizError::DatabaseError` に変換する
4. detail.movements の各行に対して `reference_type/reference_id` から `MovementSourceLink` を補完する

**設計判断 — read-only の責務分離**:
詳細取得は過去記録の確認用途であり、取消/訂正、CSV出力、印刷は別 slice に分ける。CMD 層は read command を thin wrapper とし、表示用集計（原価合計）は IO/BIZ の DTO に入れて UI で再計算しない。取消（§12.6c）の後の詳細は、`status` を `canceled_at` の有無で `active`・`canceled` にし、取消の日時（`canceled_at`）を返す（入庫・廃棄・振替の 3 つ。D-163）。

---

### 12.6c cancel_inventory_record（入出庫の記録の取消。D-163）

**関数要求**: 打ち間違えて保存した入庫・廃棄・振替の記録を取り消す。記録を消さず、header に取消の日時を書き、その記録の movement を無効にし、触れた商品を求め直す（ADR SPEC-STK-CNT-D7。逆向きの movement は作らない。[65](65-inventory-record-traceability.md) §65.7.2・TRACE-D4・D6）。

**シグネチャ**:
```
fn cancel_inventory_record(conn: &mut DbConnection, record_type: ReferenceType, record_id: i64) -> Result<RecordCancelResult, BizError>
fn preview_record_cancel(conn: &mut DbConnection, record_type: ReferenceType, record_id: i64) -> Result<RecordCancelResult, BizError>
// RecordCancelResult { stock_warnings: Vec<String>, stocks: Vec<CancelStock> }
//   stock_warnings: create と同じ負の在庫の文。商品名の順・重複なし
//   stocks: 触れた商品の、取り消す前と後の在庫。商品のキーの順・重複なし
// CancelStock { product_code: String, before: CancelStockValue, after: CancelStockValue }
// CancelStockValue { stock_quantity: i64, stock_range_low: Option<i64>, stock_range_high: Option<i64> }
```

**処理ステップ**（全て 1 つの TX）:
1. `record_type` が `ReceivingRecord`・`DisposalRecord`・`TransferRecord` 以外なら `ValidationFailed`（「この種類の記録は取り消せません」）。TX を開く前に検査する
2. TX 開始。header を読み、無ければ `NotFound`。`canceled_at` があれば `ValidationFailed`（「この記録は {canceled_at} に取り消し済みです」）
3. header に `canceled_at`（今の日時、`created_at` と同じ形）を `UPDATE … WHERE id = ? AND canceled_at IS NULL` で書き（`inventory_common::mark_record_canceled`。[21](21-io-inventory-repo.md) §10.5b）、変わった行が 1 でなければ `ValidationFailed`（手順 2 と同じ文。同じ TX の中なので通常は届かない）
4. `inventory_repo::void_movements_by_reference(tx, record_type, record_id)`で無効にし、返った商品を重複なく `recompute_stock` で求め直す。求め直した在庫か範囲の端が上限を外れれば（`check_stock_range`）その error を返して TX 全体を戻す（header・movement・商品の写し・操作ログは取消の前のまま）。振替は明細ごとの movement（§12.6b の手順 8。減らす商品と増やす商品の全部）が返り、その全部の商品を求め直す
5. 求め直した在庫が負の商品を `negative_stock_warning_message` で `stock_warnings` に入れる
6. 操作ログ `inventory_record_cancel`（detail: `record_type`・`record_id`・無効にした movement の数 `voided_movement_count`）を同じ TX で書く（74 の関連記録の link は `record_type`・`record_id` で当たる）
7. COMMIT

**設計判断**:
- 取消は要再確認を新しく作らない: 無効にした movement は求め直しの和と D3 の判定に入らず、土台の計数は変わらない（決まらない movement が減るだけ）。取消の後の在庫・範囲は、同じ計数から対象の記録の movement だけを除いて求め直した値（「その記録が無かった」値）と同じ。完了した棚卸しの明細（差異・評価数量・評価原価）と総額は変えない。記録の詳細の参考の差は、求め直した在庫から ADR SPEC-STK-CNT-D6 の判定のまま出る（取消のための判定は持たない）。
- 冪等キーを持たない: 取消済みの再取消は手順 2 で拒み、DB を変えない。画面は失敗・結果不明のたびに詳細を取り直し、取消済みなら成功と同じ再取得と今の在庫の知らせを出す（65 §65.5b の「失敗・結果不明」）。
- 取消の取消・明細ごとの取消・訂正は持たない（TRACE-D5。取り消してから入れ直す）。
- `preview_record_cancel` は、取り消す前のダイアログ（[52](52-ui-write.md) の UI-WRITE-D12）に出す在庫を返す。上の手順 1〜6 を同じ関数で流し、COMMIT せずに TX を戻す。何も書かれず、断る条件も同じ。見せた数と、取り消した後の数を、別の計算で作らないためだ。`stocks` の前は、手順 4 で求め直す直前の商品の写し、後は求め直した値。

**enum 契約化（D-061 / D-064）**: `record_type` は既存の generated enum `ReferenceType` を使い、取り消せる 3 つの値の集合は BIZ の 1 か所の match に置く（残りの `stocktake` は手順 1 で拒む）。command の入力にするので `ReferenceType` に `Deserialize` を足す（44 §23.7b）。

---

### 12.6d get_month_stock_sheet（月の仕入れと廃棄の紙。D-206）

**関数要求**: 月の仕入れと廃棄の紙に要る行と、それぞれの合計（円、税抜）を 1 回で返す。取り消した記録は載せない。

**シグネチャ**:
```
fn get_month_stock_sheet(conn: &DbConnection, month: &str) -> Result<MonthStockSheet, BizError>
// MonthStockSheet { receivings: Vec<MonthStockLine>, receiving_total: i64, disposals: Vec<MonthStockLine>, disposal_total: i64 }
```

**処理ステップ**:
1. `month` に `-01` を付けて `validate_business_date` に通す。外れたら `ValidationFailed`
2. [21](21-io-inventory-repo.md) §10.5c の 2 つの関数で行を読む
3. 行の金額と合計を SPEC-UNIT-D6 で求める（`cost_line_centi`・`cost_total_yen`・`check_safe_integer`）

**月の決まり**:
- 仕入れは、在庫の動きの日で決める。1 つの入庫記録の中に、違う日に在庫へ入れた商品が混ざりうる。
- 廃棄は、記録の日付と動きの日がいつも同じなので、記録の日付で決める。
- 原価は記録した時のもの、相手と商品の名前は今のものを使う。後で原価を変えても、前の月の金額は変わらない。
- 商品を登録したときの初めの在庫は、入庫記録が無いので載らない。
- 記録の無い月は、空の一覧と合計 0 を返す。

---

### 12.7 エラーハンドリング（BizError 追加）

```
enum BizError {
    ValidationFailed(String),
    NotFound(String),
    DuplicateProductCode(String),
    DatabaseError(DbError),
    ImportError(String),
    IdempotencyConflict(String),  // ← 新規追加
}
```

**IdempotencyConflict**: 同じ冪等キーで異なる内容のリクエスト。CMD層では CmdError { kind: "idempotency_conflict" } に変換

---

### 12.8 request_fingerprint 正規化仕様

下書きからの確定の照合値は「下書きからの確定」1 が決め、以下を使わない。

**原則**: 業務結果に影響するフィールドのみ含める。備考等の補足情報は除外

**関数別フィールド一覧**:

| 関数 | ヘッダ（含める） | ヘッダ（除外） | item（含める） | item（除外） |
|------|----------------|---------------|---------------|-------------|
| create_receiving | supplier_id, receiving_date, wholesaler_id, year_answer | note | product_code, quantity, cost_price_centi。答えごとに count_id, included | — |
| create_disposal | disposal_date | — | product_code, quantity, cost_price_centi | — |

**正規化手順**:
1. ヘッダ固有値を先頭行に生成
2. 各itemの行文字列を生成
3. item行を行文字列全体の辞書順ASCでソート（同一product_codeでも安定）
4. ヘッダ行 + ソート済みitem行を "\n" で結合
5. SHA-256 hex digest（小文字64文字）

**型の正規化ルール**:
- 整数: 10進文字列、符号付き、先頭ゼロなし（"500", "-3"）
- Option<T>: None → "null", Some(v) → vの文字列表現
- bool: "true" / "false"
- 日付: YYYY-MM-DD（10文字固定）。時刻部分があれば切り捨て
- 文字列: UTF-8そのまま

---
