## 17. CMD-07: Z004商品別CSV取込みコマンド群 / CMD-08: PLU書出しコマンド群

### 計数の置き場と在庫の求め直しの契約（D-118。b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D4・D7）の CMD-07 の側。公開の parse_and_validate_csv の bytes / filename、commit_csv_import の previewToken、rollback_csv_import の import ID は変えない。旧 ADR（時点証拠）の準備照会（`get_pos_stock_readiness`）・stock_review・保留と取消の保留の回復型・source の cache は持たない（置き換えた）。

- 同じ日の追加の確認のフラグは Z004 では使わない（同じ精算日の別の精算は確認なしに入る。[32](32-biz-csv-import-service.md) の新契約）。b1 で入力から外し、bindings と UI-07 を同じ変更で直した。
- preview の拒否（精算回数の無い file・別の machine_no・同じ精算の別版・精算の順の食い違い）は既存の `import_error` kind と BIZ の message で返す（回復型に載せない）。
- preview と ImportResult に知らせ（`settlement_gaps: Vec<SettlementGap>`: 欠けた精算回数の区間〈`{ from: i64, to: i64 }`。1 つなら from = to〉の一覧と、`settlement_date_after_today: bool`。32 の新契約）を足した。ImportResult と RollbackResult に、求め直しの後に要再確認になった商品の一覧（`recheck_targets: Vec<CountRecoveryTarget>`、[40](40-cmd-product.md)）を足す。売上 0 の正常な完了を失敗に変えない。
- CMD は PC の今日（ローカルの日付）を BIZ へ渡す（精算日が今日より後の知らせのため）。
- preview token は確定の成功のときだけ消す（拒否・失敗では消さない）。今の同じ日の取込みの状況の変化を message の文字列で見て消す分岐は、同じ日の追加の確認を Z004 で使わなくなるので外す（2026-10-22、b1 の起票で決めた。preview の後に状況が変わった拒否は、同じ token で確定し直しても同じ拒否になり、30 分の期限で消える。message の文字列で分岐しない）。
- commit と rollback は停止 ADR の 5 つの入口を外すのと同じ b1 の配布の単位で新しい経路に繋いだ（SPEC-STK-CNT-D12）。

### 17.1 モジュール構成

```
src-tauri/src/
  cmd/
    mod.rs               -- pub mod csv_import_cmd, pub mod plu_export_cmd を追加
    product_cmd.rs       -- 既存（CMD-01）
    csv_import_cmd.rs    -- CSV取込み関連のTauriコマンド（CMD-07）
    plu_export_cmd.rs    -- PLU書出し関連のTauriコマンド（CMD-08）
```

---

### 17.2 CMD層の原則

CMD層は薄いラッパー。以下のみを行う:

1. state.db.lock() でDB接続を取得
2. キャッシュ操作が必要なコマンド（parse_and_validate_csv, commit_csv_import）では state.preview_cache.lock() でキャッシュを取得
3. BIZ層の関数を呼び出す
4. BizError → CmdError に変換して返す

**やらないこと**:
- 業務バリデーション（BIZ層の責務）
- ビジネスロジック（BIZ層の責務）
- ファイルパス検証（フロントエンド側の責務）
- file_hash算出（IO-02の責務）

**例外（CMD層で行う防御的入力チェック）**:
- ファイルサイズ上限の早期チェック（巨大バイト列をBIZ層に渡す前に弾く。BIZ層にも同じチェックあり）
- preview_tokenのUUID形式チェック（不正トークンをBIZ層に渡す前に弾く）
- これらは業務バリデーションではなく、入力形式の防御的チェック

**ファイルバイト列の受け渡し方針**:
フロントエンドがFileAPIで読み込んだバイナリを `Vec<u8>` としてTauriコマンドに渡す。CMD層はバイト列をそのままBIZ層に中継する。

**実行の thread**: `commit_csv_import` と `rollback_csv_import` は `#[tauri::command(async)]` で定義し、取込みと取消の transaction を main thread で動かさない。main thread で動く間は window の event が処理されず、native の window の close（×・Alt+F4）に確認の窓を出せないため（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5 の 8）。形は [43](43-cmd-settings-log.md) §43.8.2 の「実行の thread」と同じで、関数は sync のまま `(async)` を付け、`#[specta::specta]` と §17.9 の登録は変えない（wire と生成 bindings は変わらない）。DB の Mutex と cache の Mutex の取り方と順（§17.5）は変えない。source の検査を 1 本置く（`settings_cmd.rs` の test `test_inspect_backup_cmd_req901_runs_off_main_thread` と同じ判定: command の属性が `tauri::command(async)` か、関数が `async fn`。判定の本体は [45](45-cmd-daily-report-import.md) §45.4 の検査と共有し、`src-tauri/src/cmd/mod.rs` の test 用の関数に置く）。CMD-07・CMD-08 のほかの command の実行の thread は変えない。

---

### 17.3 AppState の拡張

CSV取込みのPreviewキャッシュをAppStateに追加する。

```
struct AppState {
    db: Mutex<Connection>,
    preview_cache: Mutex<HashMap<String, CachedPreview>>,  // BIZ-03用
    daily_report_preview_cache: Mutex<HashMap<String, CachedDailyReportPreview>>,  // BIZ-08用（45）
    register_sd_scan_cache: Mutex<HashMap<String, DailyReportSdScanSnapshot>>,  // SD の scan（45 CMD-12-D1）
}
```

CMD層では以下のパターンでロックを取得する:

**ロック区間最小化**: BIZロジック実行中はキャッシュロックを保持しない
**デッドロック防止**: DB Mutex と cache Mutex を同時に保持しない（短時間のcache操作→unlock→DB lock→BIZ→cache操作の順序で分離）

```
// DB接続のみ必要な場合（prepare_plu_export, confirm_plu_export_saved, list_plu_dirty等）
let mut conn = state.db.lock().map_err(|_| ...)?;
let result = biz::some_function(&mut conn, ...);

// DB接続 + キャッシュの両方が必要な場合（parse_and_validate, commit等）
// パターン: cache lock → 短時間操作 → cache unlock → DB lock → BIZ呼出し → cache lock → 後処理
{
    let mut cache = state.preview_cache.lock().map_err(|_| ...)?;
    // キャッシュからデータ取得（短時間でunlock）
} // cache lock解放
let mut conn = state.db.lock().map_err(|_| ...)?;
let result = biz::some_function(&mut conn, ...);
{
    let mut cache = state.preview_cache.lock().map_err(|_| ...)?;
    // キャッシュ更新（短時間でunlock）
}
```

---

### 17.4 BizError → CmdError 変換（POS連携追加分）

既存の変換ルール（40-cmd-product.md 5.3節）に以下を追加:

| BizError | CmdError.kind | CmdError.message |
|----------|--------------|------------------|
| ImportError(msg) | "import_error" | msg をそのまま使用 |
| SettlementConflict { message, csv_import_id } | "import_error" | message をそのまま使用。`related_csv_import_id: Some(csv_import_id)`（[32](32-biz-csv-import-service.md) の表の順 4 の拒否だけ。ほかの変換と CMD が作る error は None で、wire は null。TS では任意の field） |
| PreviewChanged { cause, fix } | "import_error" | `cause` と `fix` をつないだ文（32 §15.4 手順 3 の確定の確かめ直しの拒否。日報の同じ日の取込みの変化〈37 §37.4 手順 5〉も同じ variant） |
| ExportError(msg) | "export_error" | msg をそのまま使用 |
| IdempotencyConflict(msg) | "idempotency_conflict" | msg をそのまま使用 |
| ValidationFailed(msg) | "validation" | msg をそのまま使用（既存） |
| NotFound(msg) | "not_found" | msg をそのまま使用（既存） |
| DatabaseError(_) | "internal" | "データベースエラーが発生しました。もう一度お試しください"（既存。error_id: Some(発行) — 40-cmd-product.md 5.3 CMD-ERR-D1 参照） |

**import_error を新設した理由**: CSV取込み固有のエラー（ファイル形式不正、重複ブロック、キャッシュ期限切れ等）は validation とは性質が異なる。UI側で「再度ファイルを選択してください」等のCSV取込み固有の案内を出すために種別を分ける。

**export_error を新設した理由（BIZ-04-D2、監査是正 順8 / P7b-3）**: `import_error` は取込み画面の recovery 分岐（プレビューキャッシュ消失 → ファイル再選択）と結びついた種別であり、PLU書出し（export）失敗を `import_error` で返すと、取込み向け recovery 文言・分岐へ誤誘導する。書出し系の失敗（PluFormatError 由来等）は `export_error` として分離し、取込み語彙を書出し経路に持ち込まない。

**enum 契約化（D-061）**: `import_error` / `export_error` / `idempotency_conflict` の3値は D-061 (d) により `CmdErrorKind` の variant となる（40 §5.3 参照）。値・分岐・文言は不変。

---

### 17.5 CMD-07 コマンド

#### parse_and_validate_csv

previewに元JAN・物理行・数量・金額と候補のキー／品名／店内番号を返す。単独・共有0/0には回答を求めない。

**関数要求**: Z004ファイルを受け取り、BIZ-03のparse_and_validateを呼び出してプレビューデータを返す

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn parse_and_validate_csv(
    state: State<AppState>,
    file_bytes: Vec<u8>,
    filename: String,
) -> Result<ParseAndValidateResponse, CmdError>
```

**入力型**:
```
// Tauriコマンドの引数（フロントエンドからJSON経由）
file_bytes: Vec<u8>   // FileAPIで読み込んだZ004ファイルのバイト列
filename: String       // ファイル名（例: "Z004_260321"）
```

**出力型**:
```
struct ParseAndValidateResponse {
    preview_data: PreviewData,   // BIZ-03の型をそのまま使用
    preview_token: String,       // commit時に送り返すトークン
}
```

`PreviewData` は知らせ（`settlement_gaps`・`settlement_date_after_today`）を持ち、同じ日の取込みの一覧は持たない（D-118 の b1。32 §15.2）。CMD は PC の今日（`chrono::Local`）を BIZ へ渡す。

**処理ステップ**（17.3のロック区間最小化パターンに従う）:
1. file_bytes.len() > 20 * 1024 * 1024 → CmdError { kind: "validation", message: "ファイルサイズが上限(20MB)を超えています", field: None } を即返却
2. state.db.lock() でDB接続を取得
3. CsvParseAndValidateRequest { file_bytes, filename } を構築
4. biz::csv_import_service::parse_and_validate(&conn, req) を呼ぶ（BIZ実行中はcache lockなし）
5. Ok → state.preview_cache.lock() でキャッシュにpreview_tokenを保存 → ParseAndValidateResponse を返す
6. Err(BizError) → CmdError に変換して返す

**設計判断 — サイズチェックの二重実施**: CMD層でもサイズチェックを行う理由は、20MBのバイト列をBIZ層に渡す前に弾くことでメモリ効率を改善するため。BIZ層にも同じチェックがあるが（15.3節ステップ1）、CMD層での早期リターンは防御的プログラミング。

**入力例**:
```json
{
  "file_bytes": [131, 80, 131, ...],
  "filename": "Z004_260321"
}
```
※ file_bytes はCP932バイト列の10進表記

**出力例**:
```json
{
  "preview_data": {
    "file_info": {
      "filename": "Z004_260321",
      "settlement_date": "2026-03-21",
      "file_hash": "a1b2c3d4e5f6..."
    },
    "matched_summary": {
      "count": 45,
      "total_amount": 28500
    },
    "unresolved_rows": [
      {
        "line_no": 20,
        "normalized_jan": "4900000091011",
        "quantity": 1,
        "amount": 500,
        "candidates": [
          { "product_code": "2401091010011", "name": "赤", "instore_code": "2401091010011" },
          { "product_code": "2401091010028", "name": "青", "instore_code": "2401091010028" }
        ]
      }
    ],
    "error_summary": {
      "count": 3,
      "items": [
        {
          "line_no": 12,
          "normalized_jan": "4973167064078",
          "name": "ﾎﾞﾀﾝ ﾊﾞﾗ",
          "raw_quantity": "2",
          "raw_amount": "440",
          "error_type": "unmatched_product",
          "error_message": "JAN 4973167064078 に該当する商品がありません"
        }
      ],
      "possible_offset_count": 0,
      "unlisted_assignment_mismatches": []
    },
    "settlement_gaps": [],
    "settlement_date_after_today": false,
    "preview_created_at": "2026-03-21T19:30:00"
  },
  "preview_token": "550e8400-e29b-41d4-a716-446655440000"
}
```

---

#### commit_csv_import

tokenと行別回答の配列を受け、個々に `{line_no, product_code}` または `{line_no, undecidable: true}` を32 §15.4へ渡す。未解決行なしの従来入力は空回答。番号は文字列。

**関数要求**: プレビュー済みデータの取込みを確定する。preview_tokenでキャッシュを復元してBIZ-03のcommitを実行する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // §17.2 の「実行の thread」
fn commit_csv_import(
    state: State<AppState>,
    preview_token: String,
    answers: Vec<RowAnswer>, // 選ぶ行が無ければ空の配列（引数は省かない。生成 bindings で必須）
) -> Result<ImportResult, CmdError>
```

**入力型**:
```
preview_token: String       // parse_and_validate_csvが返したトークン
answers: Vec<RowAnswer>     // 未解決の物理行ごとに1回答
// RowAnswer は untagged で、ProductAnswer { line_no, product_code } か UndecidableAnswer { line_no, undecidable } の
// どちらかだけ（どちらも知らない欄を拒む。両方の欄・どちらの欄も無い形は deserialize の誤り）。undecidable が false は BIZ が拒む
```

**出力型**:
```
// BIZ-03のImportResultをそのまま使用
struct ImportResult {
    csv_import_id: i64,
    status: CsvImportStatus, // "completed" / "completed_partial"
    total_items: i64,
    total_amount: i64,
    skipped_count: i64,
    settlement_gaps: Vec<SettlementGap>,
    settlement_date_after_today: bool,
    recheck_targets: Vec<CountRecoveryTarget>, // 求め直しの後に要再確認になった商品（40）
}
```

**処理ステップ**（17.3のロック区間最小化パターンに従う）:
1. preview_token のUUID形式バリデーション（非UUID → CmdError { kind: "validation" } で即返却）
2. state.preview_cache.lock() → preview_tokenでキャッシュからデータ取得 → unlock
3. キャッシュミス（不存在/追い出し/再起動） → CmdError { kind: "import_error", message: "プレビューが見つかりません。再度ファイルを選択してください" }
   - 有効期限切れ（created_at.elapsed() > 30分） → cache.remove → CmdError { kind: "import_error", message: "プレビューの有効期限が切れました（30分）。再度ファイルを選択してください" }
4. state.db.lock() でDB接続を取得
5. tokenで取得した元行・候補とその行別回答、PCの今日をCommitRequestに渡す。数量・金額・候補を利用者の入力から復元しない。
6. biz::csv_import_service::commit_csv_import(&mut conn, req) を呼ぶ（BIZ実行中はcache lockなし）
7. Ok → state.preview_cache.lock() → キャッシュからtoken削除 → ImportResult を返す
8. Err(BizError) → CmdError に変換して返す。拒否・失敗ではキャッシュを保持する（token を消すのは手順 7 の成功のときだけ。message の文字列で分岐しない。preview の後に状況が変わった拒否は、同じ token で確定し直しても同じ拒否になり、30 分の期限で消える）

**入力例**:
```json
{
  "preview_token": "550e8400-e29b-41d4-a716-446655440000",
  "answers": [
    { "line_no": 20, "product_code": "2401091010028" },
    { "line_no": 21, "undecidable": true }
  ]
}
```

**出力例**:
```json
{
  "csv_import_id": 1,
  "status": "completed_partial",
  "total_items": 45,
  "total_amount": 28500,
  "skipped_count": 3,
  "settlement_gaps": [],
  "settlement_date_after_today": false,
  "recheck_targets": []
}
```

---

#### rollback_csv_import

**関数要求**: 指定したCSV取込みをロールバック（論理無効化）する

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command(async)] // §17.2 の「実行の thread」
fn rollback_csv_import(
    state: State<AppState>,
    csv_import_id: i64,
) -> Result<RollbackResult, CmdError>
```

**入力型**:
```
csv_import_id: i64   // ロールバック対象のCSV取込みID
```

**出力型**:
```
// BIZ-03のRollbackResultをそのまま使用
struct RollbackResult {
    success: bool,
    voided_sale_count: u64,
    voided_movement_count: usize,
    recheck_targets: Vec<CountRecoveryTarget>, // 補償の movement は作らない（ADR D7）
}
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::csv_import_service::rollback_csv_import(&mut conn, csv_import_id) を呼ぶ
3. Ok → RollbackResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**入力例**:
```json
{
  "csv_import_id": 5
}
```

**出力例**:
```json
{
  "success": true,
  "voided_sale_count": 45,
  "voided_movement_count": 42,
  "recheck_targets": []
}
```

---

#### list_csv_imports

**関数要求**: CSV取込み履歴の一覧を返す。ページング対応

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_csv_imports(
    state: State<AppState>,
    page: u32,
    per_page: u32,
) -> Result<PaginatedResult<CsvImport>, CmdError>
```

**入力型**:
```
page: u32       // ページ番号（1始まり）
per_page: u32   // 1ページあたりの件数（上限200、BIZ/IO層でクランプ）
```

**出力型**:
```
// 共通型PaginatedResultを使用
PaginatedResult<CsvImport> {
    items: Vec<CsvImport>,
    total_count: u32,
    page: u32,
    per_page: u32,
}
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::csv_import_service::list_csv_imports(&conn, page, per_page) を呼ぶ
3. Ok → PaginatedResult をそのまま返す
4. Err(BizError) → CmdError に変換して返す

**入力例**:
```json
{
  "page": 1,
  "per_page": 20
}
```

**出力例**:
```json
{
  "items": [
    {
      "id": 3,
      "filename": "Z004_260323",
      "settlement_date": "2026-03-23",
      "file_hash": "f1e2d3c4b5a6...",
      "total_items": 52,
      "total_amount": 34200,
      "skipped_count": 1,
      "status": "completed_partial",
      "imported_at": "2026-03-23T19:45:00"
    },
    {
      "id": 2,
      "filename": "Z004_260322",
      "settlement_date": "2026-03-22",
      "file_hash": "a9b8c7d6e5f4...",
      "total_items": 38,
      "total_amount": 21600,
      "skipped_count": 0,
      "status": "completed",
      "imported_at": "2026-03-22T19:30:00"
    }
  ],
  "total_count": 15,
  "page": 1,
  "per_page": 20
}
```

---

#### get_csv_import_record

**関数要求**: CSV取込み記録詳細を取得し、ヘッダ、sale_records 明細、エラー行、関連在庫変動、rollback 状態を表示できる形で返す（[65-inventory-record-traceability.md](65-inventory-record-traceability.md) §65.3 `/csv-import/records/$importId` / §65.5 CSV取込み列）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn get_csv_import_record(
    state: State<AppState>,
    import_id: i64,
) -> Result<CsvImportRecordDetail, CmdError>
```

**出力型**: [32-biz-csv-import-service.md](32-biz-csv-import-service.md) §15.6a の CsvImportRecordDetail（必須キー `settled_at` は文字列または JSON null。movements は source 補完済み）

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::csv_import_service::get_csv_import_record(&conn, import_id) を呼ぶ
3. Ok → CsvImportRecordDetail をそのまま返す
4. Err(BizError::NotFound) → CmdError.kind="not_found" に変換して返す
5. Err(other) → 17.4 の変換表に従い CmdError に変換して返す

read-only command であり、preview キャッシュ・idempotency・operation log 記録には関与しない（[31-biz-inventory-service.md](31-biz-inventory-service.md) §12.6a の read-only 責務分離と同じ）。

#### preview_rollback_csv_import

**関数要求**: 取消の確認（[55](55-ui-csv-import.md) UI-07-D18）が、取り消す前に何が起きるかを読む。[32-biz-csv-import-service.md](32-biz-csv-import-service.md) §15.6b を呼ぶだけで、何も書かない（BIZ が取消を TX の中で当てて戻す。BIZ-03-D2）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
#[specta::specta]
fn preview_rollback_csv_import(
    state: State<AppState>,
    csv_import_id: i64,
) -> Result<RollbackPreview, CmdError>
```

**出力型**: [32-biz-csv-import-service.md](32-biz-csv-import-service.md) §15.6b の RollbackPreview

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::csv_import_service::preview_rollback_csv_import(&mut conn, csv_import_id) を呼ぶ
3. Ok → RollbackPreview をそのまま返す
4. Err(BizError::NotFound) → kind `not_found`、Err(BizError::ValidationFailed)（取消済み）→ kind `validation`
5. Err(other) → 17.4 の変換表に従い CmdError に変換して返す

preview キャッシュ・idempotency・operation log 記録には関与しない（get_csv_import_record と同じ）。登録は §17.9 の 2 面（`src-tauri/src/lib.rs` の Specta の登録〈`collect_commands!`〉と runtime の登録〈`tauri::generate_handler!`〉）。2 面と宣言・bindings の wire 名の一致は `scripts/check-command-drift.sh` が静的に確かめる。

---

### 17.6 CMD-08 コマンド

#### prepare_plu_export

prepare と list_plu_dirty は対象品別行と条件付き元JAN代表行を区別する。発番待ち・PLU待ち・番号別割当不一致を返す。prepareは同じ中身でも毎回新しい export_id を返す。

**関数要求**: CV17 1.1.1向けPLUタブ区切りテキストを生成して返す。フロントエンドが保存先を選び、保存する。prepare は slot 予約を 1 transaction で永続化するが、商品を反映済みにはしない（CMD-08-D3 / SPEC-PLS-D3〜D5）

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn prepare_plu_export(
    state: State<AppState>,
    mode: String,
) -> Result<PluExportPrepareResponse, CmdError>
```

**入力型**:
```
mode: String   // "full" または "diff"
```

**出力型**:
```
// CMD層はBIZ-04のPluExportPreparedResultをフロントエンド向けに変換して返す
struct PluExportPrepareResponse {
    bytes_base64: String,            // PluFileOutput.bytes をbase64エンコード
    suggested_filename: String,      // PluFileOutput.suggested_filename（例: PLU_20260408.txt）
    content_type: String,            // PluFileOutput.content_type
    encoding: String,                // PluFileOutput.encoding
    export_id: String,
    count: usize, // 個別行と条件付き元JAN行の合計
    target_product_codes: Vec<String>,
    prepared_rows: Vec<PluPreparedRow>, // memory_no、exact product set、照合の値（BIZ の型をそのまま wire に出す）
    excluded: Vec<PluExcludedProductResponse>,  // 要修正一覧（D-028）
}

struct PluPreparedRow {
    memory_no: i64,
    scanning_code: String,
    row_kind: PluRowKind, // 個別行または条件付き元JAN行
    target_product_codes: Vec<String>,
    content_hash: String, // 照合の値（33 §16.2・§16.5。IO-04 が file に書いたこの行の全 11 列の CP932 の byte 列の SHA-256、hex）
}
```

D-117 (1)・(5) で `over_limit_warning`（常に false の互換 field）と `row_kind`（product | clear）を外した。`content_hash` は D-168 で足した（UI は中身を解釈せず、confirm へそのまま返す）。

```

// 要修正一覧の1件（BIZ-04のPluExcludedProductをフロントエンド向けに変換）
struct PluExcludedProductResponse {
    product_code: String,
    jan_code: Option<String>,
    name: String,
    memory_no: Option<i64>, // 既存 slot がある要修正行だけ Some。slot は維持し非出力
    reason: PluExcludedReason, // 33 §16.2の理由値
                     // BIZのPluExcludedReason列挙型をsnake_case文字列で表現。日本語文言への変換はUI側（67-ui excluded reasons 参照）
}
```

**処理ステップ**:
1. mode文字列 → ExportMode変換
   - "full" → ExportMode::Full
   - "diff" → ExportMode::Diff
   - その他 → CmdError { kind: "validation", message: "書出しモードは 'full' または 'diff' を指定してください", field: Some("mode") }
2. state.db.lock() でDB接続を取得
3. PluExportPrepareRequest { mode: export_mode } を構築
4. biz::plu_export_service::prepare_plu_export(&mut conn, req) を呼ぶ（slot 予約 TX を BIZ-04 が所有）
   - 一度も照合していなければ `register_snapshot_required`。番号不備、復元後の割当不一致、空きなしは BizError にならず `excluded`（要修正リスト）として Ok で返る。固定件数との比較は行わない
5. Ok → PluExportPreparedResult を PluExportPrepareResponse に変換（bytes → base64エンコード）して返す
6. Err(BizError) → CmdError に変換して返す

**設計判断 — mode の型（D-061 で改訂）**: `ExportMode` generated enum を直受けする。旧手動変換と無効値時の `validation` 文言は退役し、不正値は serde deserialize 拒否へ統一した（UI は固定 toggle からのみ呼び出されるため到達不能）。正常値の wire 表現（`"full"` / `"diff"`）と利用者可視の挙動は不変。

**入力例**:
```json
{
  "mode": "diff"
}
```

**出力例**:
```json
{
  "bytes_base64": "g1CDLi4u",
  "suggested_filename": "PLU_20260408.txt",
  "content_type": "text/tab-separated-values",
  "encoding": "CP932",
  "export_id": "synthetic-export",
  "count": 1,
  "target_product_codes": ["12345670"],
  "excluded": [],
  "prepared_rows": [{"memory_no":217,"scanning_code":"12345670","row_kind":"product","target_product_codes":["12345670"],"content_hash":"（照合値）"}]
}
```
※ bytes_base64 はCP932バイト列のbase64エンコード。フロントエンド側でbase64デコードし、native save dialogで選んだ保存先に書き込む。CV17 1.1.1 の import dialog では `.txt` を既定拡張子として扱う。

---

#### confirm_plu_export_saved

保存した export_id、準備行と両方を照会した群（色別行一致・元JAN未登録）を受け、33 §16.5のTXで照合した群別結果を返す。

**関数要求**: 今回保存した行と群別の照会を33 §16.5で再検証し、条件を満たす商品だけ反映済みにする。

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn confirm_plu_export_saved(
    state: State<AppState>,
    export_id: String,
    confirmed_groups: Vec<String>, // 色別行一致と元JAN未登録を照会した元JAN
    product_codes: Vec<String>,
    prepared_rows: Vec<PluPreparedRow>,
) -> Result<PluExportConfirmResponse, CmdError>
```

**入力型**:
```
export_id: String、confirmed_groups: Vec<String>
product_codes: Vec<String>   // prepare_plu_exportが返したtarget_product_codes
prepared_rows: Vec<PluPreparedRow> // prepare が返した exact memory_no / product set / 照合の値
```

**出力型**:
```
struct PluExportConfirmResponse {
    updated_count: usize,            // 未反映から外した商品の数
    groups: Vec<PluGroupConfirmResult>, // 33 §16.2の型をそのまま返す。結果と理由の判定は同 §16.5
    confirmed_at: String,
    remaining_products: Vec<PluRemainingProduct>, // 保存した行が今の商品と合わず、未反映に残した商品（33 §16.5）。UI がその場で名指しして、理由ごとの文で知らせる（67 §67.9）
}

struct PluRemainingProduct {
    product_code: String,
    name: String,
    reason: PluRemainingReason, // wire は `representative_changed`（代表の商品が代わった） | `content_changed`（出力の行の中身が変わった）。見分けは BIZ-04（33 §16.5）
}
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. export_id・product_codes・prepared_rows・confirmed_groups を PluExportConfirmRequest に渡す。
3. biz::plu_export_service::confirm_plu_export_saved(&mut conn, req) を呼ぶ
4. Ok → PluExportConfirmResponse に変換して返す
5. Err(BizError) → CmdError に変換して返す

**設計判断 — confirmを別コマンドにする理由**:
- `prepare_plu_export` はファイル生成だけであり、保存キャンセル、保存失敗、PCツール投入失敗を回復できるように `plu_dirty` を残す
- `confirm_plu_export_saved` は利用者が保存済み扱いにすると明示した後だけ呼ぶ
- product_codes と memory_no は prepare 結果の exact set とし、prepare後に別商品・別 slot が変化しても巻き込まない
- 照合の値が今の商品と合わない行の、今も対象の商品は未反映に残し、error にせず結果の `remaining_products` で理由つきで返す（外せる行は外す。D-168、33 §16.5）

---

#### import_plu_register_snapshot（CMD-08-D4。D-117 (3) で撤去）

占有は毎日の締めの SD の読取り（CMD-12 [§45.6a](45-cmd-daily-report-import.md) `scan_register_sd`）が BIZ-04 `refresh_plu_register_snapshot_from_sd` を呼んで照合する（[33 §16.3](33-biz-plu-export-service.md)）。店主が FilePicker で Z004 を選ぶ command は撤去した（command・specta の登録・bindings・UI・test も無い）。

#### get_plu_slot_summary（CMD-08-D5 / SPEC-PLS-D2、D7）

```rust
#[tauri::command]
#[specta::specta]
fn get_plu_slot_summary(
    state: State<AppState>,
) -> Result<PluRegisterSnapshotSummary, CmdError>
```

`app_settings` から最後に照合した日時（`snapshot_at`。未照合は null）と、最後に照合した精算回数の記録があるか（`has_settlement_no`。UI-08 が未照合の知らせの文を分ける。[67 §67.9](67-ui-plu-export.md)）と、照合した締めの精算回数（`settlement_no`。照合日時があるときだけ。UI-08-D11、D-183）を read-only で返す。BIZ の `PluRegisterSnapshotSummary` をそのまま wire に出し、件数の field（free / external / app managed / conflict / 解除待ち）は持たない（D-117 (5)）。prepare の gate 判定は BIZ-04 が行う。

---

#### list_plu_dirty

**関数要求**: PLU書出しが必要な商品（plu_target=1・plu_dirty=1・未廃番）の一覧を返す。UI-08の差分対象プレビュー用

**シグネチャ（Tauriコマンド）**:
```
#[tauri::command]
fn list_plu_dirty(
    state: State<AppState>,
) -> Result<Vec<ProductResponse>, CmdError>
```

**入力型**: なし

**出力型**:
```
// 商品ごとに現在の元JAN・店内コード・販売番号と、該当するときだけ元JAN行の番号を返す。
Vec<ProductResponse>
```

**処理ステップ**:
1. state.db.lock() でDB接続を取得
2. biz::plu_export_service::list_plu_dirty(&conn) を呼ぶ
3. Ok → Vec<Product> を Vec<ProductResponse> に変換して返す
4. Err(BizError) → CmdError に変換して返す

**設計判断 — 戻り値の型**: BIZ層が返す `Vec<Product>` をそのままフロントエンドに返さず、`ProductResponse` に変換する。CMD-01と同じ商品レスポンス型を使うことで、フロントエンドの型定義を統一する。

**入力例**: なし（引数なし）

**出力例**:
```json
[
  {
    "product_code": "4976383262108",
    "jan_code": "4976383262108",
    "name": "ハマナカ アミアミ極太 col.42",
    "department_id": 3,
    "department_name": "毛糸",
    "selling_price": 648,
    "cost_price_centi": 11100,
    "stock_quantity": 14,
    "plu_dirty": true,
    "plu_exported_at": null
  },
  {
    "product_code": "2401000010019",
    "jan_code": null,
    "instore_code": "2401000010019",
    "scanning_code": "2401000010019",
    "name": "ヘアゴム花柄 ピンク",
    "department_id": 2,
    "department_name": "ヘア雑貨",
    "selling_price": 880,
    "cost_price_centi": 44000,
    "stock_quantity": 5,
    "plu_dirty": true,
    "plu_exported_at": "2026-03-15T15:00:00"
  }
]
```

---

#### get_instore_barcodes(product_codes)

指定キーを読取り、照合済みの品名・元JAN・店内コードと印刷対象外の品・理由を返す。採番や書込みをしない。

### 17.7 非目的

CMD-07/CMD-08が**やらないこと**を明示する。

| やらないこと | 理由 | 責務を持つモジュール |
|------------|------|-----------------|
| ファイル解析（CP932デコード等） | IO層の責務 | IO-02 z004_parser |
| file_hash算出 | IO層の責務 | IO-02 z004_parser |
| マスタ照合 | BIZ層の責務 | BIZ-03 csv_import_service |
| 在庫変動処理 | BIZ層の責務 | BIZ-02 inventory_service（BIZ-03経由） |
| PLU上限チェック | BIZ層の責務 | BIZ-04 plu_export_service |
| plu_dirty更新 | BIZ層の責務。CMDはconfirm時にproduct_codesを中継するだけ | BIZ-04 plu_export_service |
| ファイルパス検証 | フロントエンドの責務 | UI-07, UI-08 |
| ファイル保存 | フロントエンドの責務 | UI-08 |

---

### 17.8 対応不変条件

| 不変条件 | 本モジュールでの対応 |
|---------|-----------------|
| INV-6: file_hash自然冪等性 | BIZ層に委譲。CMD層はparse_and_validate/commitをそのまま中継するのみ |
| INV-1: quantity符号変換 | BIZ層に委譲。CMD層は符号変換に関与しない |
| INV-8: products物理DELETE禁止 | CMD層はproductsのDELETE操作を持たない |

---

### 17.9 lib.rs へのコマンド登録

```
// lib.rs の collect_commands と invoke_handler の両方（下の段落）
.invoke_handler(tauri::generate_handler![
    // CMD-01（既存）
    cmd::product_cmd::create_product,
    cmd::product_cmd::update_product,
    cmd::product_cmd::toggle_discontinue,
    cmd::product_cmd::search_products,
    cmd::product_cmd::get_product,
    // CMD-07（新規）
    cmd::csv_import_cmd::parse_and_validate_csv,
    cmd::csv_import_cmd::commit_csv_import,
    cmd::csv_import_cmd::rollback_csv_import,
    cmd::csv_import_cmd::preview_rollback_csv_import,
    cmd::csv_import_cmd::list_csv_imports,
    cmd::csv_import_cmd::get_csv_import_record,
    // CMD-08（新規）
    cmd::plu_export_cmd::prepare_plu_export,
    cmd::plu_export_cmd::confirm_plu_export_saved,
    cmd::plu_export_cmd::get_plu_slot_summary,
    cmd::plu_export_cmd::list_plu_dirty,
])
```

現行実装（`lib.rs`）では command 登録は 2 箇所に分離している: `export_specta_bindings()` 内の `collect_commands![...]`（bindings 生成用）と `.invoke_handler(tauri::generate_handler![...])`（実行時 dispatch 用）。新規 command は**両方**へ登録する。collect_commands のみでは bindings diff が clean のまま IPC 実呼出しが「command not found」になる（CSV取込み詳細 Design Phase、Plan Review round 1 P2 起源）。

wire の型を変えたら `src/lib/bindings.ts` を generator で再生成する（生成物の手編集は禁止）。Z004 の同じ日の追加の確認の型と引数は D-118 の b1 で外した（日報の取込みの同日追加の確認は [45](45-cmd-daily-report-import.md) のまま）。

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-08-16 | PR #79 | SPEC-SDI-D3/D4: same-date summary DTO、`additional_import_confirmed`、snapshot mismatch時のtoken破棄、bindings再生成義務を正本化。 |
| 2026-10-23 | stocktake-count-runtime-b1（D-118 の b1） | 冒頭の D-118 の節を現行に。commit_csv_import から同じ日の追加の確認のフラグを外し、token は成功のときだけ消す。知らせと `recheck_targets`、停止の注記を外した（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)） |
| 2026-10-25 | z004-rollback-entry（PR #197） | CMD-07 に `preview_rollback_csv_import` を足し（§17.5、§17.9 の 2 面に登録）、§17.4 に順 4 の拒否の `SettlementConflict` → kind `import_error`・`related_csv_import_id` の行を足した（[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-11-14 | window-close-guard（計画の review round 1 の是正、PR #250） | §17.2 に「実行の thread」を足した（`commit_csv_import`・`rollback_csv_import` を `#[tauri::command(async)]` にする。UI_TECH_STACK UI-USW-D5 の 8、D-153）。未実装の注は実装の PR で外し、§17.5 の 2 つのシグネチャの属性も同じ PR で直す（[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-15 | window-close-guard（実装、PR #250） | §17.2 の「実行の thread」の「未実装」の注を外し、§17.5 の `commit_csv_import`・`rollback_csv_import` のシグネチャの属性を `#[tauri::command(async)]` に直した。source の検査の判定の本体は `src-tauri/src/cmd/mod.rs` の test 用の関数に置いた（wire と生成 bindings は変わらない。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-19 | 仕様の見直しの POS の取込みの群、AI の調べ 2026-11-19、TD-774・814 | §17.3 の AppState を実装の 4 つの field に、§17.9 の登録先を lib.rs にし、CMD-08 の登録に `import_plu_register_snapshot`・`get_plu_slot_summary` を足した。2026-06-30 の注記を外した。 |
| 2026-12-17 | instore-code-sales（③の実装、[Plan Packet](../plans/2026-12-16-instore-code-sales.md)） | §17.4 に `PreviewChanged` の変換を足した。§17.5 の `parse_and_validate_csv` の出力例を今の `PreviewData`（`unresolved_rows`、`ErrorSummary` の 2 つの値。`MatchedSummary.warnings` は外した）に、`commit_csv_import` の `answers` を省かない引数にし、入力例に回答を足した。 |
