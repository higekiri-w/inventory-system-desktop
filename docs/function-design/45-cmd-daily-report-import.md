> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: [architecture/cmd-task-specs.md §CMD-12](../architecture/cmd-task-specs.md), [37-biz-daily-report-import-service.md](37-biz-daily-report-import-service.md)

## 45. CMD-12: 日報取込みコマンド群

### 45.1 モジュール構成

```text
src-tauri/src/
  cmd/
    daily_report_import_cmd.rs
```

CMD-12 は薄いラッパーであり、Z001/Z002/Z005のsource判定、部門照合、重複判定、日報保存判断はBIZ-08へ委譲する。

### 45.2 AppState

既存のCSV preview cacheと同じAppState内に、型を分けた日報preview cacheを追加する。

```rust
struct AppState {
    db: Mutex<Connection>,
    preview_cache: Mutex<HashMap<String, CachedPreview>>,
    daily_report_preview_cache: Mutex<HashMap<String, CachedDailyReportPreview>>,
    register_sd_scan_cache: Mutex<HashMap<String, DailyReportSdScanSnapshot>>, // CMD-12-D1
}
```

DB Mutex と cache Mutex は同時に長時間保持しない。CMD-07と同じく、cache取得/更新は短時間で分ける。

### 45.3 parse_and_validate_daily_report

**関数要求**: フロントエンドから渡された3ファイルをBIZ-08へ渡し、previewとpreview_tokenを返す。

**シグネチャ**:

```rust
#[tauri::command]
fn parse_and_validate_daily_report(
    state: State<AppState>,
    files: Vec<DailyReportSourceFileRequest>,
) -> Result<DailyReportPreviewResponse, CmdError>
```

**入力型**:

```rust
struct DailyReportSourceFileRequest {
    filename: String,
    file_bytes: Vec<u8>,
    #[serde(default)]
    source_path: Option<String>, // D-111 で足す。native dialog で選んだ file の path（UI-07-D16）。省略は None
}
```

`source_path` は BIZ-08 §37.3 手順 1a が、選んだ file がレジの SD の上にあるかを確かめるためだけに使う（CMD は path を解釈しない）。CMD は `DailyReportInputFile { filename, bytes, sd_relative_path: None, source_path: source_path.map(PathBuf::from) }` を作って渡す。空文字の `source_path` は `None` と同じに扱う。

**出力型**:

```rust
struct DailyReportPreviewResponse {
    preview_data: DailyReportPreviewData,
    preview_token: String,
}
```

`DailyReportPreviewData`、`DailyReportImportResult`、`DailyReportRollbackResult`、`DailyReportImportRow` は [37.2](37-biz-daily-report-import-service.md#372-型定義) のDTOを所有元とする（`DailyReportImportRow` は BIZ-08 の struct で、`sales_repo` の行の型 `DailyReportImport` は wire に出さない。55 UI-07-D19）。CMD-12実装では、UIに返すDTOに `specta::Type` を付けてTauri wire型として公開する。`CachedDailyReportPreview` はAppState内部専用であり、wire型にはしない。

`DailyReportPreviewData.duplicate_check` のwire形状は `status: DailyReportDuplicateStatus` と `same_date_imports: Vec<SameDateDailyReportImportSummary>` で固定する。summaryは `id / source_filenames / gross_amount / net_amount / imported_at` を持ち、順序は `imported_at DESC, id DESC`。hashと単一parent fieldは公開しない。

**処理ステップ**:
1. `files.len()` が3以外なら `CmdError.kind="validation"`。
2. 各ファイルが20MBを超える場合は `CmdError.kind="validation"`。
3. DB接続を取得する。
4. BIZ-08 `parse_and_validate_daily_report` を呼ぶ。
5. 成功時、UUID preview_tokenを生成し `daily_report_preview_cache` に保存する。
6. preview responseを返す。

### 45.4 commit_daily_report_import

**シグネチャ**:

```rust
#[tauri::command(async)] // 下の「実行の thread」
fn commit_daily_report_import(
    state: State<AppState>,
    app: tauri::AppHandle, // D-111 で足す。Tauri が注入し、wire（bindings の引数）は変わらない
    preview_token: String,
    additional_import_confirmed: bool,
) -> Result<DailyReportImportResult, CmdError>
```

`app` は Tauri が注入する。手順 3a の `app_data_dir` は command が test 用の `commit_daily_report_import_with_state`（`src-tauri/src/cmd/daily_report_import_cmd.rs`）を呼ぶ前に取り、解決済みの `app_data_dir: &Path` を引数で渡す（取れなければ cache に触れずに `internal`。test は一時 directory を渡す）。このため手順 3a は番号に反して手順 1 より前に行い、観測できる差は token が不正（手順 1〜3 の失敗）かつ `app_data_dir` を取れないときに、手順 1〜3 の error でなく手順 3a の `internal` が返る（期限切れの token も cache から消えない）ことだけである（`src-tauri/src/cmd/daily_report_import_cmd.rs` の `commit_daily_report_import`）。

**実行の thread**: `commit_daily_report_import` と §45.5 の `rollback_daily_report_import` は `#[tauri::command(async)]` で定義し、取込みと取消の transaction と写しの書込み（手順 5 の先の BIZ-08-D5）を main thread で動かさない。main thread で動く間は window の event が処理されず、native の window の close（×・Alt+F4）に確認の窓を出せないため（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5 の 8）。形は [43](43-cmd-settings-log.md) §43.8.2 の「実行の thread」と同じで、関数は sync のまま `(async)` を付け、`#[specta::specta]` と登録（§45.8）は変えない（wire と生成 bindings は変わらない）。処理ステップと Mutex の取り方は変えない。source の検査を 1 本置く（[41](41-cmd-pos.md) §17.2 の「実行の thread」と同じ判定）。§45.6c の `commit_register_sd_bulk_import`・`import_ej_files` も同じ理由で `(async)` にする（写しと TX を伴う）。§45.6c の控えの閲覧の 3 command（`list_ej_records`・`find_ej_records_by_no`・`get_ej_record`）も `(async)` にする: 読むだけだが、同じ控えの画面から手で選ぶ EJ の `import_ej_files` が DB の Mutex を持つ間に閲覧が main thread で Mutex を待つと、× と Alt+F4 の確認の窓が止まるため（UI-USW-D5 の 8）。閲覧が重なって async runtime の worker が尽きると、「閉じる」は取込みが終わるまで遅れる（UI-USW-D5 の 8 の末尾と同じ）。CMD-12 のそのほかの command の実行の thread は変えない。

**処理ステップ**:
1. preview_tokenのUUID形式を検証する。
2. `daily_report_preview_cache` からcached previewを取得する。
3. cache miss / 期限切れは `CmdError.kind="import_error"`。
3a. `app.path().app_data_dir()` で写しの置き場所を取る（実行は手順 1 より前。上の注記。`settings_cmd.rs` の `get_backup_dir` / `restore_backup` と同じ取り方）。失敗は `CmdError::internal("アプリデータの保存先を取得できませんでした", e)` で、cache は残す。
4. DB接続を取得する。
5. `additional_import_confirmed` と手順 3a の `app_data_dir` をBIZ-08 `commit_daily_report_import` へ渡す（写しを書くかは BIZ-08-D5 が決め、CMD は書く規則を持たない）。Rust wire名はこのsnake_case、TypeScript生成名は `additionalImportConfirmed` とする。
6. 成功時、cacheからtokenを削除する。
7. 通常の失敗時はcacheを残して再試行可能にする。ただし読み込み直しが要る拒否（BIZ-08 の `retry_of` が `Reread` を返す `BizError::PreviewChanged`。37 §37.4 手順 5 の同日の取込みの変化）はtokenを削除し、新しいpreview/tokenを要求する。message の文字列（`.contains`）で決めない（37 §37.10 の一括のやり直し方と同じ値で決める）。

### 45.5 rollback_daily_report_import

```rust
#[tauri::command(async)] // §45.4 の「実行の thread」
fn rollback_daily_report_import(
    state: State<AppState>,
    daily_report_import_id: i64,
) -> Result<DailyReportRollbackResult, CmdError>
```

BIZ-08 `rollback_daily_report_import` を呼ぶ。指定IDだけを取消し、同日の他importは残す。成功時の frontend query invalidation は [D-052](../decision-log.md) C10 と `src/lib/invalidation-contract.ts` を正本とする。sale_records / inventory_movements / products は変わらない。

### 45.6 list_daily_report_imports

```rust
#[tauri::command]
fn list_daily_report_imports(
    state: State<AppState>,
    page: i64,
    per_page: i64,
    date_from: Option<String>,
    date_to: Option<String>,
) -> Result<PaginatedResult<DailyReportImportRow>, CmdError>
```

出力の行は BIZ-08 §37.6 の `DailyReportImportRow`（対象日・取込みID・`source_filenames`・精算回数〈`settlement_no`、NULL は null〉・総売上・純売上・状態・取込み日時・取消日時）で、CMD は写さず素通しにする。呼ぶのは「日報の取込みの記録」（[55](55-ui-csv-import.md) §55.12）。

**入力ガード**:
- page < 1 → `CmdError.kind="validation"`
- per_page < 1 → `CmdError.kind="validation"`
- per_page > 100 → `CmdError.kind="validation"`

status filter は第1スライスでは公開しない。BIZ-08のquery型には内部拡張用に `status` を残し、CMD-12からは `None` を渡す。

### 45.6a scan_register_sd（CMD-12-D1、D-111）

scan_register_sd は対象fileのhash別に未解決行と候補を返す（`scan.z004_unresolved`。37 §37.9 手順 10a の `SdUnresolvedFile` の列。CMD は写さず素通しにする）。共有0/0の疑いは37 §37.9に従う。

**関数要求**: レジの SD を BIZ-08 §37.9 で読み、候補の一覧と scan_token を返す。

```rust
#[tauri::command]
fn scan_register_sd(
    state: State<AppState>,
    app: tauri::AppHandle,         // 写しの置き場所（app_data_dir）を得る（D-149、BIZ-08-D11 の片付け）
    selected_path: Option<String>, // None = 自動で探す。Some = 利用者が folder の選択で選んだ path
) -> Result<RegisterSdScanResponse, CmdError>

struct RegisterSdScanResponse {
    scan: DailyReportSdScan, // 37 §37.9（選ぶ行は scan.z004_unresolved。hash・物理行・候補）
    scan_token: String,
    plu_snapshot: PluRegisterSnapshotRefresh, // 手順 2a（33 §16.3。D-160 (4)・D-183）
}
```

候補の `DailyReportSdCandidate` は `settlement_no: Option<i64>`（37 §37.9）を持つ（55 UI-07-D19、owner の決定 2026-11-03、repo 外の回答台帳 TD-592）。数の列の誤りで `Unreadable` の束の理由の文 `unreadable_reason: Option<String>`（37 §37.9 手順 5、D-158）も持つ。CMD は写さず素通しにし、bindings を再生成する（§45.8）。

**処理ステップ**:
1. `selected_path` を BIZ-08 の `DailyReportSdSelection`（37 §37.9。`None` → `Auto`、`Some` → `Selected(PathBuf)`）にする。CMD は IO-09 の型を使わない（`src-tauri/tests/architecture_test.rs` の LAYER_RULES で cmd → io は禁止）。空文字は `CmdError.kind="validation"`。
1a. §45.4 手順 3a と同じ取り方で `app_data_dir` を得る（D-149、BIZ-08-D11）。得られなければ error にせず `None` にする（診断 WARN）。BIZ が片付けを飛ばして `tidy_failure = Some(Other)` にし、読取りは続く（§45.4 の commit と違い、scan は写しを書かなくても読める）。`selected_path` が `Some` でも渡し、使うかは BIZ が決める（37 §37.9 手順 2a）。
2. DB接続を取得し、BIZ-08 `scan_register_sd_daily_reports(conn, selection, PC の今日の日付, app_data_dir)` を呼ぶ。SD を読む間（窓の範囲の小さな file と照合。利用者は 1 人）は DB の Mutex を持ったままでよい。BIZ の片付け（37 §37.12）もこの中で行う（SD の書込みは数本の改名）。CMD は SD の書込みの規則を持たず（CMD-12-D1）、`DailyReportSdScan.tidy_failure`（`Option<RegisterSdTidyFailure>`、specta の enum で `"SdWrite" | "PcCopy" | "Other"`）を変えずに返す。
2a. 成功時、同じ DB 接続を持ったまま BIZ-04 `refresh_plu_register_snapshot_from_sd(conn, <snapshot.z004_files の各 file の bytes>)` を呼ぶ（PLU の占有の照合、[33 §16.3](33-biz-plu-export-service.md)、D-117 (3)）。戻り値をそのまま response の `plu_snapshot` に入れる（wire は `kind` で分ける tagged enum: `refreshed`・`already_current` は照合した締めの `settlement_no`・`settled_at` を同じ object に持ち、ほかは `skipped_older`・`unchanged`。55 UI-07-D15 (8)、D-160 (4)・D-183）。`Err` は scan の失敗にせず、`tracing::warn!` で記録して `unchanged` にし、手順 3 へ進む。照合の後も `z004_files` を空にせず、手順 3 で snapshot ごと cache に入れる（§45.6c の (B)。一括取込みが同じ Z004 を使う）。
3. 成功時、UUID の scan_token を作り、`register_sd_scan_cache` を空にしてから、37 §37.9 の読取り時の候補集合を含む snapshot を入れる（同時に持つ scan は最新の 1 つだけ）。
4. response を返す。

### 45.6b parse_and_validate_daily_report_from_sd（CMD-12-D1）

```rust
#[tauri::command]
fn parse_and_validate_daily_report_from_sd(
    state: State<AppState>,
    scan_token: String,
    candidate_key: String,
) -> Result<DailyReportPreviewResponse, CmdError>
```

**処理ステップ**:
1. scan_token の UUID 形式を検証する。
2. `register_sd_scan_cache` から snapshot を取得する。miss または作成から 30 分超は `CmdError.kind="import_error"`、message `SD を読んでから時間がたちました。もう一度 SD を読んでください。`。UI はこの kind・message で分岐せず、SD から来たほかの失敗と同じく一覧（`sd_list`）へ戻し、一覧の「SD から読む」で読み直させる（55 UI-07-D15 (4)・(5)）。
3. `files_by_candidate[candidate_key]` が無ければ `CmdError.kind="validation"`（取り込めない候補）。
4. 以降は §45.3 の手順 3〜6 と同じ（BIZ-08 `parse_and_validate_daily_report` に 3 本を `sd_relative_path` つきで渡し、preview_token を返す）。commit は §45.4（手順 3a で取った `app_data_dir` を BIZ-08 に渡す。写しの置き場所、BIZ-08-D5）。snapshot は消さない（同じ scan から別の候補を続けて取り込める）。

**CMD-12-D1**: CMD は scan の snapshot を AppState に置いて渡すだけで、SD の探し方・候補の規則・状態の判定を持たない（BIZ-08-D3）。CMD は IO-09 を直接呼ばない（ARCHITECTURE のレイヤー間の呼び出し原則、`src-tauri/tests/architecture_test.rs`）。snapshot を AppState に置くのは、SD を読み終えたらすぐレジへ戻せるようにするため（SD-18）。棄却案: scan の結果の bytes を UI へ返して UI から §45.3 を呼ぶ（取り込まない Z004 等は持たないが、日報だけでも wire に生バイトを往復させ、UI が束を組める余地を作る）、preview のたびに SD を読み直す（SD を差したままにする必要がある）。

### 45.6c 一括取込みと EJ の控えのコマンド（CMD-12-D2、D-121）

commit_register_sd_bulk_import は同じscan token内でfile hash別に41 §17.5の行別回答を受ける。BIZ はその token の snapshot を使い、各 Z004 の書込み前に 37 §37.10 手順 3 で候補集合を照合する。ほかのfileの同じ行番号への流用を拒否する。従来の未解決行なしの入力は空回答。

`commit_register_sd_bulk_import` と `import_ej_files` は (A-1) の runtime（Plan Packet `docs/plans/2026-11-20-sd-bulk-ej-runtime-a1.md`、`src-tauri/src/cmd/daily_report_import_cmd.rs`）で、閲覧の 3 command（`list_ej_records`・`find_ej_records_by_no`・`get_ej_record`）は (A-2) の runtime（Plan Packet `docs/plans/2026-11-24-ej-receipts-a2.md`、同じ file）で実装した。Z004 の分（下の (B)）は (B) の runtime（Plan Packet `docs/plans/2026-11-26-z004-sd-bulk-b.md`、同じ file）で実装した。§45.6a・§45.6b（D-111、実装済み）は変えず、scan に次を足す: (A、実装済み) BIZ-08 の scan が EJ も読み、`DailyReportSdScan` の `ej`（`RegisterSdEjSummary`）と snapshot の `ej_files`・`ej_unreadable_files` を返す（37 §37.10 の「§37.9 に足すもの」）。CMD は今どおり scan の結果を返し snapshot を cache に置くだけで、EJ を読まない。(B) §45.6a 手順 2a の後に Z004 の bytes を空にせず、相対 path つきで snapshot の `z004_files` に残す（PLU の照合は今どおり。BIZ-08 の scan は読めなかった Z004 の相対 path を `z004_unreadable_files` に返す。37 §37.10 の「§37.9 に足すもの」）。`DailyReportSdScan` の `z004_new_count`（37 §37.10 手順 1 (b) の一括の対象の Z004 の数。取り消した分を含めて同じ hash の取込みのある file と、運用開始の前の精算の file を数えない。D-172）と `z004_unreadable_count`（読めなかった Z004 の数）を UI のボタンの有効化に使う（どちらも 37 §37.10。同じ bytes の Z004 は BIZ が 1 つにまとめた後に数える）。32 の新契約の検査は scan では回さない（数が多めに出て、押しても何も入らない側に倒れるだけで害が無い）。

```rust
#[tauri::command(async)] // §45.4 の「実行の thread」
fn commit_register_sd_bulk_import(
    app: tauri::AppHandle,
    state: State<AppState>,
    scan_token: String,
    answers_by_file: Vec<FileAnswers>, // 残りの file のうち選ぶ行のある file ごとの { file_hash, answers }。選ぶ行が無ければ空の配列（引数は省かない）。照らすのは BIZ（37 §37.10 手順 0）
) -> Result<RegisterSdBulkResponse, CmdError> // 下の wire の型。37 §37.10 の内部の型から CMD が変える

struct RegisterSdBulkResponse {
    items: Vec<RegisterSdBulkItemDto>,
    z004_new_count: i64, // (B) 37 の RegisterSdBulkResult.z004_new_count（処理の後に数え直した一括の対象の Z004 の残り。55 UI-07-D17 が表示を合わせる）
    retry: Option<RetryKind>, // （③）37 の RegisterSdBulkResult.retry をそのまま（`"reread"`・`"press_again"`・null）。55 UI-07-D17 は値で案内を選ぶ
    committed_z004_hashes: Vec<String>, // （③）37 の RegisterSdBulkResult.committed_z004_hashes をそのまま（手順 3a で cache にも足した）
}
struct RegisterSdBulkItemDto { source: RegisterSdBulkSource, outcome: RegisterSdBulkOutcomeDto } // source は 37 の enum をそのまま公開
// RegisterSdBulkSource と RegisterSdBulkOutcomeDto の wire は `type` で分ける tagged enum（`#[serde(tag = "type")]`。
// 中身のある variant は field をその object に並べる。例 `{ "type": "Failed", "kind": "internal", "message": "…" }`）
enum RegisterSdBulkOutcomeDto {
    ImportedDailyReport(DailyReportImportResult),
    ImportedZ004(ImportResult),   // (B)
    ImportedEj(EjImportResult),
    Skipped { message: String },
    NeedsIndividualConfirmation,
    Failed { kind: CmdErrorKind, message: String }, // BizError に §45.7 の変換を当てた CmdError の kind（生成 enum、D-061 (d)）と message
    NotAttempted,
}

#[tauri::command(async)] // §45.4 の「実行の thread」
fn import_ej_files(
    app: tauri::AppHandle,
    state: State<AppState>,
    files: Vec<EjFileRequest>, // { filename: String, file_bytes: Vec<u8> }。手で選んだ EJ。1 file 20MB まで
) -> Result<EjImportResult, CmdError>

// 以下の 3 つは控えの閲覧（UI-09c）。読むだけ
#[tauri::command(async)] // §45.4 の「実行の thread」（import_ej_files が持つ Mutex を main thread で待たない）
fn list_ej_records(state: State<AppState>, date: Option<String>) -> Result<EjRecordDay, CmdError>

#[tauri::command(async)] // 同上
fn find_ej_records_by_no(state: State<AppState>, record_no: String) -> Result<Vec<EjRecordRef>, CmdError>

#[tauri::command(async)] // 同上
fn get_ej_record(state: State<AppState>, id: i64) -> Result<EjRecordDetail, CmdError>
```

**処理ステップ（`commit_register_sd_bulk_import`）**:
1. scan_token の UUID の形を検証し、`register_sd_scan_cache` から snapshot を取る。無い・30 分超は §45.6b 手順 2 と同じ kind・文。
2. `app_data_dir` を §45.4 手順 3a と同じく取る。
3. DB の接続を取り、BIZ-08 `commit_register_sd_bulk_import(conn, &snapshot, answers_by_file, app_data_dir, PC の今日の日付)` を呼ぶ（今日は 32 の知らせに使う。37 §37.10）。項目の成否は response の中で返し、`Err` だけを §45.7 で変える。
3a. （③、TD-1247 (3)）BIZ の結果の `committed_z004_hashes` が空でなければ、`register_sd_scan_cache` の同じ scan_token の entry の `committed_z004_hashes` に足す（hash を計算し直さない。別の scan_token の entry と、読み直して入れ替わった entry には足さない）。押し直しでは BIZ がこの値を引いて対象を比べる（37 §37.10 手順 0）。
4. 成功の後、UI が D-052 の C26（`src/lib/invalidation-contract.ts` の `sdBulkImport`。日報の取込みの C10 の 3 key と、控えの query の prefix `queryKeys.ejRecords.root()`〈`["ej-records"]`。UI-09c の日の一覧・番号で探す・控えの文の query をこの下に置く〉）を無効にする（UI-07-D17。今の契約は [UI_TECH_STACK](../UI_TECH_STACK.md) §2.5）。(B) で Z004 の確定（D-052 の C8 `csvImportCommit`）の key のうち C10 と重ならないものを C26 に足した（hook からの無効化は C26 の 1 回のまま）。snapshot は消さない。37 §37.10 が再読取りを求めた場合は「SD から読む」で新しい token を得る。それ以外のやり直しは同じ token を使える（BIZ-08-D7）。

**処理ステップ（`import_ej_files`）**: 各 file の大きさを検証し（20MB を超えたら `validation`）、`EjSourceFile { filename, sd_relative_path: None, bytes }` にして BIZ-08 `import_ej_records` を呼ぶ。手で選んだ file は写さない（37 §37.11 手順 4）。SD の上の file かを確かめない（最後の記録を保留するかは BIZ が file 名で決める。37 §37.11 手順 2）。成功の後に UI が無効にするのは D-052 の C27（`invalidationContract.ejImport`。控えの prefix `queryKeys.ejRecords.root()` だけで、日報・在庫・売上を変えない。[UI_TECH_STACK](../UI_TECH_STACK.md) §2.5）。

**CMD-12-D2**: 一括取込みと EJ の控えの command も CMD-12 に置く（同じ scan cache と SD の経路を使うため。閲覧の 3 command は読むだけ）。CMD は項目の順・飛ばす規則・EJ の比べ方を持たない（BIZ-08-D7・D9）。BIZ の `RegisterSdBulkOutcome::Failed(BizError)` は、CMD が §45.7 の `impl From<BizError> for CmdError` を 1 か所で当てて `Failed { kind, message }` にする（`SourceCopyFailed` は §45.7 の固定の文、`DatabaseError` は固定の文、`ImportError` などは BIZ の文のまま。io error の kind は診断にだけ出す。文字列の照合で種類を決めない）。ただし `PreviewChanged { cause, fix }` は kind `import_error` と `cause` だけにする（1 件ずつの取込みの直し方 `fix` を SD の行に出さない。直し方は応答の `retry` の案内 1 つ、55 UI-07-D17）。有限の値は wire でも生成 enum にする（D-061・D-064）: `Failed` の `kind` は `CmdErrorKind`、`EjRecordSummary` の `kind`・`mode` は 37 §37.11 の `EjRecordKindCode`・`EjRecordModeCode`（response だけ）。`String` に戻さない。登録は §45.8 と同じく `collect_commands!` と `generate_handler!` の両方。

### 45.7 CmdError変換

| BIZ-08 error | CmdError.kind | message |
|---|---|---|
| ImportError(msg) | import_error | msgをそのまま使用 |
| IdempotencyConflict(msg) | idempotency_conflict | msgをそのまま使用 |
| ValidationFailed(msg) | validation | msgをそのまま使用 |
| NotFound(msg) | not_found | msgをそのまま使用 |
| PreviewChanged { cause, fix }（③。37 §37.4 手順 5 の同日の取込みの変化、32 §15.4 手順 3 の確定の確かめ直しの拒否） | import_error | `cause` と `fix` をつないだ文（SD の一括の項目は `cause` だけ。CMD-12-D2）。token を消すかと一括のやり直し方は variant で決める（§45.4 手順 7、37 §37.10） |
| DatabaseError(_) | internal | データベースエラーが発生しました。もう一度お試しください |
| SourceCopyFailed(kind)（D-111、BIZ-08-D5） | internal（`CmdError::internal`、`error_id` つき。io error の kind は診断にだけ出す） | SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。PC の空き容量を確かめて、もう一度取り込んでください。 |

`SourceCopyFailed` を `import_error` にしない: UI は commit の `import_error` を最初へ戻す（`src/features/daily-report-import/hooks/useDailyReportImportFlow.ts` の `decideRecoverTo`）ので、`import_error` にすると preview と token を失う。`internal` なら `decideRecoverTo` が `preview` を返し、§45.4 手順 7 の「通常の失敗は cache を残す」で token も残るので、同じ preview・同じ token で再試行できる（55 の日報取込みの利用者フローの手順 2）。`impl From<BizError> for CmdError`（`src-tauri/src/cmd/mod.rs`）に分岐を足す。

### 45.8 生成bindings

SPEC-SDI-D3を実装する同一commitでは `#[specta::specta]` と `specta::Type` deriveを維持し、`DailyReportDuplicateStatus` / `DailyReportDuplicateCheck` / `SameDateDailyReportImportSummary` / commit引数を含む `src/lib/bindings.ts` をgeneratorで再生成する。生成物の手編集は禁止する。D-111 の `scan_register_sd` / `parse_and_validate_daily_report_from_sd` は、`lib.rs` の specta の `collect_commands!`（今は `src-tauri/src/lib.rs` の `export_bindings_to`）と runtime の `tauri::generate_handler!`（同 `run`）の両方に登録し（どちらか一方だけだと、`scripts/check-command-drift.sh`〈`bash scripts/doc-consistency-check.sh` の Command registry drift、`D=` 宣言・`H=` generate_handler・`S=` collect_commands・`T=` bindings の 4 つの集合の一致〉が失敗する。件数は正本に書かず、この 4 つの集合が一致することだけを契約にする）、`DailyReportSdScan` / `DailyReportSdCandidate` / `DailyReportSdCandidateStatus` / `RegisterSdScanResponse` を含めて再生成する。一覧の出力の型は `DailyReportImportRow`（§45.6、UI-07-D19）で、bindings に `DailyReportImport` の型と `source_files_json` 等の内部の値は出ない。SD の読取りの結果と候補の出力の field（`settlement_no`・`unreadable_reason`・`tidy_failure` ほか）は §45.6a が持つ。入力の `DailyReportSourceFileRequest` の省略可の `source_path`（§45.3）は `#[serde(default)]` で、省いた呼出しは今どおり PC 上の file として通る。preview の cache の `settlement_no` と `source_files_json` の `sd_relative_path`・`copy_path` は内部の cache と DB だけで、wire に出さない（精算回数を wire に出すのは一覧の行〈§45.6〉と SD の候補〈§45.6a〉だけ。37 §37.4 手順 6）。

対象:
- `parse_and_validate_daily_report`
- `commit_daily_report_import`
- `rollback_daily_report_import`
- `list_daily_report_imports`

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-08-16 | PR #79 | SPEC-SDI-D3/D4: same-date summary DTO、`additional_import_confirmed`、snapshot mismatch時のtoken破棄、per-import rollback、bindings再生成義務を正本化。 |
| 2026-10-06 | sd-direct-read（design、D-111） | CMD-12-D1: `scan_register_sd` と `parse_and_validate_daily_report_from_sd`、AppState の scan cache。 |
| 2026-10-17 | sd-direct-read-runtime（起票） | §45.6a 手順 2a（D-117 の占有の照合）の実装の lane を明記した。 |
| 2026-10-07 | sd-direct-read（Final Review の P3 の是正） | §45.6b 手順 2 の期限切れを UI が一覧へ戻す扱いを 55 UI-07-D15 に合わせた。§45.8 から command registry の件数を消し、4 つの集合の一致だけを契約にした。 |
| 2026-10-07 | sd-direct-read（Plan Review round 3 の後の同型指摘の一括是正） | §45.7 に `SourceCopyFailed` → `internal`（写しの失敗の後に UI が preview と token に戻れる）。§45.8 に新しい 2 command の `generate_handler!` への登録と command registry の gate。 |
| 2026-10-07 | sd-direct-read（Plan Review round 2 の是正） | §45.3 の `DailyReportSourceFileRequest.source_path`（手で選んだ SD 上の file を SD の入力にする、37 §37.3 手順 1a）。§45.6a の選択の enum を BIZ-08 の `DailyReportSdSelection` にした（cmd → io の禁止）。§45.8 の wire の契約を足す field に合わせた。 |
| 2026-10-07 | sd-direct-read（Plan Review round 1 の是正） | §45.4 の commit に `app: tauri::AppHandle` と `app_data_dir` の取り方（手順 3a）を足した（BIZ-08-D5 の写しの置き場所）。 |
| 2026-10-17 | sd-bulk-import-design（design、D-121） | §45.6c（CMD-12-D2）: 一括取込みと EJ の控えの command と、scan に後から足す EJ の数え・Z004 の bytes を proposed で足した。§45.6a・§45.6b は変えていない。Plan Review round 2 の是正で、`Failed` の kind と EJ の kind・mode を生成 enum にし、scan の `ej_unreadable_files` と手で選んだ EJ の保留の判定の置き場を書いた。Plan Review round 3 の是正で、一括取込みと手で選ぶ EJ の取込みの後に無効にする控えの query の key を書いた。Final Review の是正で、(B) の scan が返す `z004_unreadable_files` を書いた。あわせて `z004_unreadable_count` を書いた。 |
| 2026-10-24 | sd-direct-read-runtime（実装、PR #172） | §45.3・§45.4・§45.8 の「今の実装」の注記と lane の注記を実装の記述に直した。§45.4 手順 3a の `app_data_dir` は command が `commit_daily_report_import_with_state` を呼ぶ前に取る。 |
| 2026-11-02 | xz-bkup-move（起票、D-149） | §45.6a に (b) の lane で足すもの（`app` と `app_data_dir` を BIZ-08 の scan へ渡す、`DailyReportSdScan.tidy_failure`）を proposed で足した。 |
| 2026-11-02 | xz-bkup-move（Plan Review round 1 の是正、D-149） | §45.6a の (b) の lane で足すものの `app_data_dir` を得られないときを、`internal` で scan を止める形から、`None` を渡して BIZ が片付けを飛ばす形に直した（BIZ-08-D11）。 |
| 2026-11-02 | xz-bkup-move（実装、D-149） | §45.6a の (b) の lane で足すものを、シグネチャの `app` と手順 1a・2 の本文に置き換えた（proposed の注記を外した）。 |
| 2026-11-03 | daily-report-import-rollback-entry（起票、55 UI-07-D19） | §45.3 の DTO の所有、§45.6 の出力の型（`DailyReportImportRow`。精算回数を含む、TD-590）と呼ぶ画面、§45.8 の再生成の対象を proposed・未実装で足した（[Plan Packet](../plans/2026-11-03-daily-report-import-rollback-entry.md)）。 |
| 2026-11-03 | daily-report-import-rollback-entry（計画の review の closure round 2 の是正、55 UI-07-D19） | §45.6a に候補の `settlement_no`（TD-592）、§45.8 にその再生成を proposed・未実装で足した。出所は closure 775 の P3（AI の review）と owner の決定 TD-592。 |
| 2026-11-04 | daily-report-import-rollback-entry（実装、PR #235） | §45.3・§45.6・§45.6a・§45.8 の proposed・未実装の注記を外し、実装の記述にした（bindings は再生成）。§45.8 の wire に出さない精算回数を preview の cache の値と書き分けた。 |
| 2026-11-14 | window-close-guard（計画の review round 1 の是正、PR #250） | §45.4 に「実行の thread」を足した（`commit_daily_report_import`・`rollback_daily_report_import` を `#[tauri::command(async)]` にする。UI_TECH_STACK UI-USW-D5 の 8、D-153）。未実装の注は実装の PR で外し、§45.4・§45.5 のシグネチャの属性も同じ PR で直す（[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-15 | window-close-guard（実装、PR #250） | §45.4 の「実行の thread」の「未実装」の注を外し、§45.4・§45.5 の `commit_daily_report_import`・`rollback_daily_report_import` のシグネチャの属性を `#[tauri::command(async)]` に直した（wire と生成 bindings は変わらない。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-19 | docs の直し（PR #250 の base 同期の closure 987 の P3） | §45.8 の「既存の command と DTO の wire は `source_path` を足すほかは変えない」を外し、出力の field は §45.6a に任せ、入力の `source_path` の互換だけを書く形にした（`unreadable_reason`〈#274〉・`tidy_failure`〈#228〉と食い違っていた）。 |
| 2026-11-19 | 仕様の見直しの POS の取込みの群（docs、AI の調べ 2026-11-19、TD-774・814） | §45.6a 手順 2a・§45.6c の「SD 直読みの runtime が実装する」を実装済みの形にした |
| 2026-11-20 | sd-bulk-ej-runtime-a1（実装、PR #294） | §45.6c の `commit_register_sd_bulk_import`・`import_ej_files` を `#[tauri::command(async)]` で実装し（§45.4 の「実行の thread」にも足した）、proposed の注記を外した。閲覧の 3 command と Z004 の分には未実装の印を残した。wire の tagged enum（`type`）と、(A-1) の invalidation（`dailyReportImport` だけ。控えの key は (A-2)）を書いた。 |
| 2026-11-25 | ej-receipts-a2（実装、PR #305） | §45.6c の閲覧の 3 command を `#[tauri::command(async)]` で実装し（§45.4 の「実行の thread」に理由を書いた）、(A-2) の未実装の印を外した。手順 4 と `import_ej_files` の成功の後の invalidation を、UI_TECH_STACK §2.5 の D-052 の C26・C27 を指す文に置き換えた（[Plan Packet](../plans/2026-11-24-ej-receipts-a2.md)）。 |
| 2026-12-02 | z004-sd-bulk-b（実装、PR #310） | §45.6a 手順 2a を、照合に `z004_files` の bytes を渡し、照合の後も Z004 を cache に残す形にした。§45.6c の (B) の未実装の印を外し、`z004_new_count` の数え方を 37 §37.10 手順 1 (b) の一括の対象（D-172）に、`RegisterSdBulkResponse` に `z004_new_count`、手順 3 に PC の今日、手順 4 に C26 へ足した C8 の key を書いた（[Plan Packet](../plans/2026-11-26-z004-sd-bulk-b.md)）。 |
| 2026-12-03 | plu-snapshot-settlement-no（実装、PR #328） | §45.6a の `RegisterSdScanResponse` の `plu_snapshot_skipped_older` を、照合の結果を照合した締めつきで表す `plu_snapshot` に置き換え、手順 2a を合わせた（D-183、[Plan Packet](../plans/2026-12-03-plu-snapshot-settlement-no.md)）。 |
| 2026-12-17 | instore-code-sales（③の実装、[Plan Packet](../plans/2026-12-16-instore-code-sales.md)） | §45.6a の選ぶ行を `scan.z004_unresolved` の素通しにし、§45.6c の `RegisterSdBulkResponse` に `retry`・`committed_z004_hashes`、手順 3a（確定した hash を同じ scan_token の cache に足す）を足した。§45.4 手順 7 を、message の文字列でなく `PreviewChanged`（`retry_of`）で token を消す形にし、§45.7 に `PreviewChanged` を足した（TD-1247）。 |
