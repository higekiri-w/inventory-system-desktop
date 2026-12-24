## 22. CMD-10: 棚卸しコマンド群 / CMD-01 追加: 一括インポート / CMD-11 部分: 整合性チェック

### 計数の置き場と在庫の求め直しの契約（D-118・D-203）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D5・D6）の CMD-10 の側。

| command | wire 入力 | wire 出力 |
|---|---|---|
| start_stocktake | なし | Result<Stocktake, CmdError> |
| reopen_stocktake | `stocktake_id`（終えた棚卸し） | Result<Stocktake, CmdError>（始めた、差し替える棚卸し） |
| cancel_stocktake | `stocktake_id` | Result<(), CmdError> |
| save_stock_count | request: SaveStockCountRequest（`product_code`・`count_value: i64`・`business_date: String`） | Result<StockCountSaveResult, CmdError>（`id`・`stock`） |
| cancel_stock_count | `count_id` | Result<(), CmdError>（[35](35-biz-stocktake-service.md) の「計数の取り消し」。終えた棚卸しの数は `validation`、無い番号は `not_found`） |
| zero_uncounted_items | `stocktake_id`・`product_codes: Vec<String>` | Result<Vec<StockCountSaveResult>, CmdError> |
| list_recheck_products | なし | Result<Vec<CountRecoveryTarget>, CmdError> |
| read_stocktake_board | `stocktake_id` | Result<Vec<StocktakeBoardItem>, CmdError>（`product_code`・`previous_quantity`・`count_value`・`count_date`・`difference`・`uncounted`・`recheck`。[35](35-biz-stocktake-service.md) の「読取り」。書かない読取り） |
| preview_completion | `stocktake_id`・`base_date`・`initial_stock_choices`・`choices: Vec<StocktakeChangeChoice>` | Result<CompletionPreview, CmdError>（[35](35-biz-stocktake-service.md) §20.4a。書かない読取り） |
| set_receiving_item_year | `receiving_item_id`・`answer: YearAnswer`（`cutoff`・`next_year`） | Result<(), CmdError>（35 §20.4a。断りは `validation`） |

- CMD は PC の今日（`today`、ローカルの日付）を BIZ へ渡す（[35](35-biz-stocktake-service.md) の新契約。BIZ は時計を読まない）。UI から today を受けない。`save_stock_count` の `business_date` は画面が数を受けた日で、今日と違えば BIZ が断る。
- `Stocktake` は `id`・`started_at`・`start_count_id`・`replaces_id`・`status`・`completed_at`・`total_cost`・`base_date`。
- `complete_stocktake` の入力は `stocktake_id`・`base_date`（基準日、`YYYY-MM-DD`）・`initial_stock_choices`（登録日が基準日より後の初期在庫の商品の選択。商品コード → true = 評価に入れる、false = 外す。当たらない商品の選択は BIZ が使わない。D-167）・`shown`（見せた一覧。`preview_completion` の応答をそのまま渡す。商品ごとの選びもこの中の `changes` が運ぶ。CMD は落とさず既定値にも替えずに BIZ へ渡す）で、PC の今日は CMD が渡す。拒否は [40 の回復型](40-cmd-product.md) の `completion_blocked` と `confirmation_changed`。
- get_stocktake_record は、終えたときに書いた明細、差し替えの前後、完了の後の差（35 の新契約の「完了」）を BIZ から透過する。
- `run_integrity_check` / `fix_integrity` の command の署名は変えず、結果の型（`IntegrityMismatch`・`StockAdjustment`）は [36](36-biz-integrity-check.md) の新契約の 4 項目と `differing_fields` を透過する（75）。

上の表の command のシグネチャ（PC の今日は CMD が `chrono::Local` から読んで BIZ へ渡す）:

```
#[tauri::command]
fn save_stock_count(state: State<AppState>, request: SaveStockCountRequest) -> Result<StockCountSaveResult, CmdError>
#[tauri::command]
fn zero_uncounted_items(state: State<AppState>, stocktake_id: i64, product_codes: Vec<String>) -> Result<Vec<StockCountSaveResult>, CmdError>
#[tauri::command]
fn list_recheck_products(state: State<AppState>) -> Result<Vec<CountRecoveryTarget>, CmdError>
#[tauri::command]
fn cancel_stock_count(state: State<AppState>, count_id: i64) -> Result<(), CmdError>
#[tauri::command]
fn read_stocktake_board(state: State<AppState>, stocktake_id: i64) -> Result<Vec<StocktakeBoardItem>, CmdError>
#[tauri::command]
fn set_receiving_item_year(state: State<AppState>, receiving_item_id: i64, answer: YearAnswer) -> Result<(), CmdError>
```

### 22.1 モジュール構成

```
src-tauri/src/
  cmd/
    mod.rs               -- pub mod stocktake_cmd, integrity_cmd
    product_cmd.rs       -- CMD-01（既存スタブ → 5.4節の実装 + import追加）
    stocktake_cmd.rs     -- 棚卸し関連のTauriコマンド（CMD-10）
    integrity_cmd.rs     -- 整合性チェックのTauriコマンド（CMD-11部分）
```

---

### 22.2 CMD層の原則

どの CMD にも当てはまる:
- 薄いラッパー: state.db.lock() → BIZ呼出し → BizError→CmdError変換
- 業務バリデーション、ビジネスロジックは持たない
- wire の有限文字列を内部 enum へ変換する境界処理はCMD責務とする。変換後の値に対する業務条件はBIZだけが判定する
- ファイルの大きさの上限のように、大きな入力を BIZ へ渡す前に弾く検査は置いてよい（BIZ にも同じ検査を置く）

---

### 22.3 BizError → CmdError 変換

40-cmd-product.md 5.3節 の変換ルールに以下を追加:

| BizError | CmdError.kind | CmdError.message |
|----------|--------------|------------------|
| ValidationFailedAt { message, field } | "validation" | message をそのまま使用し、field も保持 |
| StocktakeInProgress(msg) | "stocktake_in_progress" | msg をそのまま使用 |
| StocktakeNotInProgress(msg) | "stocktake_not_in_progress" | msg をそのまま使用 |
| StocktakeGuard { message, recovery } | "stocktake_guard" | message をそのまま使用し、`stocktake_recovery` に recovery を載せる（[40](40-cmd-product.md)） |

**stocktake_in_progress を新設した理由**: 棚卸し開始時の「既に進行中」は一般的なバリデーションエラーとは性質が異なる。UI側で「進行中の棚卸しに移動」等の案内を出すために種別を分ける。

**完了の拒否**: BIZ-06 は未計数・要再確認・基準日より後の初期在庫の選択漏れを `StocktakeGuard`（code `completion_blocked`）で返す。CMD は回復型を写すだけで、対象の選別や回復の可否を判定しない。

---

### 22.5 CMD-10 コマンド

#### get_active_stocktake

**関数要求**: 進行中の棚卸しを取得する（読み取り専用）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_active_stocktake(
    state: State<AppState>,
) -> Result<Option<Stocktake>, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::stocktake_service::get_active_stocktake(&conn) を呼ぶ（IO層 stocktake_repo::find_active_stocktake の薄いラッパー）
3. 進行中の棚卸しがなければ None を返す

#### start_stocktake・reopen_stocktake・cancel_stocktake

**関数要求**: 棚卸しを始める・いちばん新しく終えた棚卸しを戻す・進行中の棚卸しをやめる

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn start_stocktake(state: State<AppState>) -> Result<Stocktake, CmdError>
#[tauri::command]
fn reopen_stocktake(state: State<AppState>, stocktake_id: i64) -> Result<Stocktake, CmdError>
#[tauri::command]
fn cancel_stocktake(state: State<AppState>, stocktake_id: i64) -> Result<(), CmdError>
```

**処理ステップ**: state.db.lock() で接続を取り、同じ名の BIZ の関数（[35](35-biz-stocktake-service.md) §20.3）を呼び、BizError を §22.3 で変換する。

#### save_stock_count・cancel_stock_count・zero_uncounted_items・list_recheck_products・read_stocktake_board

シグネチャと入出力は本書冒頭の D-118 の節の表と code block。CMD は state.db.lock() で接続を取り、日付が要るものには PC の今日（`chrono::Local`）を読んで BIZ（[35](35-biz-stocktake-service.md) §20.4）へ渡し、BizError を §22.3 で変換するだけ（業務条件を置かない）。

#### preview_completion

**関数要求**: 終える前に見せる一覧（合計・翌年の候補と答え・戻した棚卸しで変わった商品）を読む

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn preview_completion(
    state: State<AppState>,
    stocktake_id: i64,
    base_date: String,
    initial_stock_choices: HashMap<String, bool>,
    choices: Vec<StocktakeChangeChoice>,
) -> Result<CompletionPreview, CmdError>
```

**処理ステップ**: state.db.lock() で接続を取り、PC の今日を読んで `biz::stocktake_service::preview_completion`（[35](35-biz-stocktake-service.md) §20.4a）へ渡し、結果をそのまま返す。基準日の形・未来・下限より前・戻した棚卸しの違う日は `validation`、棚卸しの不存在は `not_found`、完了済みは `stocktake_not_in_progress`。完了を止める理由があっても一覧を返す。

#### complete_stocktake

**関数要求**: 棚卸しを確定する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn complete_stocktake(
    state: State<AppState>,
    stocktake_id: i64,
    base_date: String,
    initial_stock_choices: HashMap<String, bool>,
    shown: CompletionPreview,
) -> Result<StocktakeResult, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. CompleteStocktakeRequest { stocktake_id, today: PC の今日, base_date, initial_stock_choices, shown } を構築（基準日の検査は BIZ。[35](35-biz-stocktake-service.md) の「完了」）
3. biz::stocktake_service::complete_stocktake(&mut conn, req) を呼ぶ
4. Ok → StocktakeResult を返す（整合性チェック結果を含む）
5. Err(BizError::StocktakeNotInProgress(msg)) → CmdError { kind: "stocktake_not_in_progress" }
6. Err(BizError::StocktakeGuard { message, recovery }) → CmdError { kind: "stocktake_guard", stocktake_recovery: Some(recovery) }（code `completion_blocked` か `confirmation_changed`。[40](40-cmd-product.md)）
7. Err(other) → CmdError に通常変換（合計金額の範囲の外ほかは "validation"）

#### get_last_completed_stocktake

**関数要求**: 前回の棚卸しを取得する（読み取り専用、UI-10-D5 前回比較用。進行中なら、それより前に終えたもの。[35](35-biz-stocktake-service.md) §20.6b）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_last_completed_stocktake(
    state: State<AppState>,
) -> Result<Option<LastStocktakeSummary>, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::stocktake_service::get_last_completed_stocktake(&conn) を呼ぶ
3. 完了済み棚卸しがなければ None を返す

#### get_stocktake_record

（2026-08-27 追加、[65-inventory-record-traceability.md](65-inventory-record-traceability.md) §65.5）

**関数要求**: 棚卸し記録詳細を取得する（棚卸し詳細画面 `/stocktake/records/$stocktakeId` 用の read-only コマンド）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_stocktake_record(
    state: State<AppState>,
    stocktake_id: i64,
) -> Result<StocktakeRecordDetail, CmdError>
```

**出力型**: [35-biz-stocktake-service.md](35-biz-stocktake-service.md) §20.6a の StocktakeRecordDetail（BIZ 所有 wire DTO）

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::stocktake_service::get_stocktake_record(&conn, stocktake_id) を呼ぶ
3. Ok → StocktakeRecordDetail を返す
4. Err(BizError::NotFound(msg)) → CmdError { kind: "not_found", message: msg }
5. Err(other) → CmdError に通常変換（§22.3）

read-only であり、冪等キー / 操作ログ記録には関与しない。

CMD-10 の command は `get_active_stocktake`・`start_stocktake`・`reopen_stocktake`・`cancel_stocktake`・`read_stocktake_board`・`get_last_completed_stocktake`・`get_stocktake_record`・`set_receiving_item_year`・`save_stock_count`・`cancel_stock_count`・`zero_uncounted_items`・`list_recheck_products`・`preview_completion`・`complete_stocktake` の 14 本（`src-tauri/src/lib.rs` の 2 つの一覧）。

---

### 22.6 CMD-01 追加: 一括インポートコマンド

40-cmd-product.md（5.4節）に以下のコマンドを追加する。

#### preview_import

**関数要求**: 商品マスタCSVのプレビューを返す

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn preview_import(
    state: State<AppState>,
    file_bytes: Vec<u8>,
) -> Result<ImportPreview, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::product_service::preview_import(&conn, &file_bytes) を呼ぶ
3. BIZ層が空ファイルを `ValidationFailed("ファイルが空です")` として拒否する
4. Ok → ImportPreview を返す
5. Err(BizError) → CmdError に変換

#### commit_import

**関数要求**: プレビュー済みの一括インポートを確定する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn commit_import(
    state: State<AppState>,
    valid_rows: Vec<ImportRow>,
    overwrite_codes: Vec<String>,
    external_numbers: String,
) -> Result<ProductImportResult, CmdError>
```

`external_numbers` は入力がない場合も空文字を渡す必須引数（40 §5.4、TD-1352）。準備時の結果に依存せず、BIZ が30 §4.9に従い再検査する。

未実装の別件 D-122 のみ、末尾に `old_jan_aliases: Vec<OldJanAliasAnswer>` を追加する。`old_jan_aliases` は、前の JAN の問い（[30](30-biz-product-service.md) BIZ-01-D9）に「ある」と答えた上書きの行の `{ product_code, old_jan }` の組（`OldJanAliasAnswer`、30 §4.8。`old_jan` は preview の `old_jan_question` の値をそのまま返す）。省略できる引数にはしない（UI は 1 つの build で常に送る。空の一覧が全て「ない」）。generated の呼出しは `commands.commitImport(validRows, overwriteCodes, externalNumbers, oldJanAliases)`。CMD は検査を持たず BIZ に渡すだけ（形の検査と commit の判定は BIZ の §4.9 手順 0b・2 e.）。error の型・field・message・回復は 30 §4.9.2 の判定表（J1〜J7）が持ち、CMD は既存の変換（§22.3 の `ValidationFailedAt` の行と、40 §5.3 の `ValidationFailed → "validation"`）でそのまま写す: `ValidationFailedAt { message, field }` は kind `validation` で field を保ち（現物 `src-tauri/src/cmd/mod.rs` の `impl From<BizError> for CmdError` の `field: Some(field)`、test `test_cmd_error_req205_from_validation_failed_at_preserves_field`）、`ValidationFailed` は kind `validation`・field null になる。field `"old_jan_aliases"` が付くのは判定表の J6 だけ（増える wire はこの field の値だけ）。

確定の TX で行が割当の衝突に当たったときの error（kind `validation`、field null、最初に当たった行を名指す message で確定全体を戻す）と回復は [30](30-biz-product-service.md) §4.9 が持ち、CMD は既存の変換で写す。`ProductImportResult`の形は変えない。

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::product_service::commit_import(&mut conn, valid_rows, overwrite_codes, &external_numbers) を呼ぶ
3. Ok → ProductImportResult を返す
4. Err(BizError) → CmdError に変換

---

### 22.7 CMD-11 部分: 整合性チェックコマンド

CMD-11 のうち、BIZ-07 に対応する2コマンドを本書に置く。
設定・ログ・バックアップコマンドは [43](43-cmd-settings-log.md)。

#### run_integrity_check

**関数要求**: 在庫整合性チェックを実行する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn run_integrity_check(
    state: State<AppState>,
) -> Result<IntegrityResult, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::integrity_service::run_integrity_check(&conn) を呼ぶ
3. Ok → IntegrityResult を返す
4. Err(BizError) → CmdError に変換

#### fix_integrity

**関数要求**: 指定商品の在庫を整合性チェック結果に基づいて補正する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn fix_integrity(
    state: State<AppState>,
    product_codes: Vec<String>,
) -> Result<IntegrityFixResult, CmdError>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::integrity_service::fix_integrity(&mut conn, &product_codes) を呼ぶ
3. BIZ層が空の product_codes を `ValidationFailed("補正対象の商品が指定されていません")` として拒否する
4. Ok → IntegrityFixResult を返す
5. Err(BizError) → CmdError に変換

---

### 22.8 lib.rs コマンド登録

command は、lib.rs の `export_specta_bindings()` 内 `collect_commands![...]`（bindings 生成用）と `.invoke_handler(tauri::generate_handler![...])`（実行時 dispatch 用）の 2 箇所に登録する（collect_commands のみでは bindings は生成されるが IPC 実呼出しが「command not found」になる）。wire の型を変えたら `src/lib/bindings.ts` を generator で再生成する（手で直さない）。

---

### 22.9 非目的

| やらないこと | 理由 | 責務を持つモジュール |
|------------|------|-----------------|
| CMD-11 設定・ログ・バックアップ | 本書の範囲の外 | [43](43-cmd-settings-log.md) |
| 業務バリデーション | BIZ層の責務 | 各BIZサービス |

---

### 22.10 validation test contract

CMD-01 `preview_import`、CMD-11 `fix_integrity` のvalidation / conversion
testは、`tauri::test::mock_builder`でmanaged `AppState`を構築し、対象のproduction
command関数を呼ぶ。test内で `is_empty()`、閾値比較、mode変換、`CmdError`構築を
再実装してはならない。

error期待値はproduction定数・helperからimportせず、source designから独立転記した
`kind` / `message` / `field` を完全一致比較する。productionの各guard / mappingを
削除または反転したとき、対応testがredになることをmutationで確認する。
