> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: [ARCHITECTURE.md](../ARCHITECTURE.md), [architecture/biz-task-specs.md §BIZ-08](../architecture/biz-task-specs.md), [DB_DESIGN.md](../DB_DESIGN.md), [db-design/pos-tables.md §12b-12e/B-2](../db-design/pos-tables.md), [29-io-daily-report-parser.md](29-io-daily-report-parser.md)

## 37. BIZ-08: 日報取込みロジック

### 37.1 目的

`daily_report_import_service` は、Z001/Z002/Z005 の日報bundleを `Parse -> Validate -> Preview -> Commit` で取り込むBIZ層サービスである。

入力の束は、レジの SD から読んだ候補（§37.9、標準の経路。D-111）か、利用者が選んだ 3 ファイル（UI-07-D16）。どちらも同じ §37.3〜§37.4 を通る。

日報取込みは、日報サマリ・支払集計・部門別売上の正本を作る。商品別売上や在庫引落しは作らない。Z004商品別CSV取込みはBIZ-03の責務として残す。

### 37.2 型定義

```rust
struct DailyReportPreviewData {
    file_info: DailyReportFileInfo,
    totals: DailyReportTotals,
    payment_summary: Vec<DailyReportPaymentLinePreview>,
    department_summary: Vec<DailyReportDepartmentLinePreview>,
    warnings: Vec<DailyReportWarning>,
    duplicate_check: DailyReportDuplicateCheck,
    preview_created_at: String,
}

struct DailyReportFileInfo {
    report_date: String,
    bundle_hash: String,
    source_files: Vec<DailyReportSourceFileInfo>,
}

struct DailyReportSourceFileInfo {
    source: DailyReportSourceKind, // IO-07で定義
    filename: String,
    file_hash: String,
    size_bytes: usize,
}

struct DailyReportTotals {
    gross_amount: Option<i64>,
    net_amount: Option<i64>,
}

struct DailyReportPaymentLinePreview {
    payment_key: String,
    label: String,
    amount: Option<i64>,
    count: Option<i64>,
    sort_order: i64,
}

struct DailyReportDepartmentLinePreview {
    department_id: Option<i64>,
    raw_department_name: String,
    normalized_department_name: Option<String>,
    amount: i64,
    quantity: Option<f64>, // 単位の数（1.3 等）。IO-07 の quantity_hundredths を quantity_hundredths_to_units で戻した値
    count: Option<i64>,
    sort_order: i64,
}

struct DailyReportWarning {
    code: String,
    message: String,
    source_file: Option<DailyReportSourceKind>,
    line_no: Option<i64>,
}

enum DailyReportDuplicateStatus {
    NoDuplicate,
    AlreadyImported,
    AdditionalImportConfirmationRequired,
}

struct DailyReportDuplicateCheck {
    status: DailyReportDuplicateStatus,
    same_date_imports: Vec<SameDateDailyReportImportSummary>,
}

struct SameDateDailyReportImportSummary {
    id: i64,
    source_filenames: Vec<String>,
    gross_amount: Option<i64>,
    net_amount: Option<i64>,
    imported_at: String,
}

struct DailyReportImportResult {
    daily_report_import_id: i64,
    status: String, // "completed"
    report_date: String,
    gross_amount: Option<i64>,
    net_amount: Option<i64>,
    warning_count: i64,
}

struct DailyReportParseValidateResult {
    preview_data: DailyReportPreviewData,
    cached_preview: CachedDailyReportPreview,
}

struct DailyReportInputFile {
    filename: String,
    bytes: Vec<u8>,
    sd_relative_path: Option<String>, // SD の file だけ Some（IO-09 の relative_path）。写しの保存（BIZ-08-D5）と精算回数の検査（BIZ-08-D6）に使う
    source_path: Option<PathBuf>,     // 手でファイルを選ぶ経路の dialog の path（UI-07-D16、CMD-12 §45.3）。§37.3 手順 1a で SD 上かを確かめる。SD の候補から作る入力は None
}

struct CachedDailyReportPreview {
    created_at: Instant,
    preview_data: DailyReportPreviewData,
    settlement_no: Option<i64>, // IO-07-D5。commit で保存し、TX 内の再検査に使う（BIZ-08-D4）。SD の経路では Some だけ（BIZ-08-D6）
    sd_source_files: Vec<SdSourceFileForCopy>, // `sd_relative_path` が Some の file（SD の候補の 3 本と、手で選んだ SD 上の file〈§37.3 手順 1a〉）。PC 上の file は入れない。commit で写しを書く（BIZ-08-D5）
    active_same_date_import_ids: Vec<i64>,
    summary_lines: Vec<CachedDailyReportSummaryLine>,
    payment_lines: Vec<DailyReportPaymentLinePreview>,
    department_lines: Vec<CachedDailyReportDepartmentLine>,
}

struct SdSourceFileForCopy {
    source: DailyReportSourceKind,
    sd_relative_path: String,
    bytes: Vec<u8>,
}

struct CachedDailyReportSummaryLine {
    line_key: String,
    label: String,
    amount: Option<i64>,
    quantity_hundredths: Option<i64>,
    count: Option<i64>,
    sort_order: i64,
}

struct CachedDailyReportDepartmentLine {
    department_id: Option<i64>,
    raw_department_name: String,
    normalized_department_name: Option<String>,
    amount: i64,
    quantity_hundredths: Option<i64>,
    count: Option<i64>,
    sort_order: i64,
}

struct DailyReportRollbackResult {
    daily_report_import_id: i64,
    status: String, // "rolled_back"
    rolled_back_at: Option<String>,
}

struct ListDailyReportImportsQuery {
    page: i64,
    per_page: i64,
    date_from: Option<String>,
    date_to: Option<String>,
    status: Option<String>,
}

struct DailyReportImport {
    id: i64,
    report_date: String,
    source_adapter: String,
    bundle_hash: String,
    gross_amount: Option<i64>,
    net_amount: Option<i64>,
    status: String,
    imported_at: String,
    rolled_back_at: Option<String>,
    source_files_json: String,
    settlement_no: Option<i64>, // 束の精算回数（IO-07-D5）。NULL は None（24 §14.2、TD-590）
}

// §37.6 の一覧の行（wire。UI-07-D19）
struct DailyReportImportRow {
    id: i64,
    report_date: String,
    source_filenames: Vec<String>, // source_files_json の各要素の filename（§37.6）
    settlement_no: Option<i64>,    // 束の精算回数（IO-07-D5）。NULL（D-111 より前の取込み・精算回数の読めない手で選んだ束）は None
    gross_amount: Option<i64>,
    net_amount: Option<i64>,
    status: String, // "completed" | "rolled_back"（DB の CHECK）
    imported_at: String,
    rolled_back_at: Option<String>,
}
```

`DailyReportSourceKind` と `DailyReportSourceFile` は IO-07（§29.2）を所有元とする。CMD-12 はこの節のDTOを `specta::Type` 付きwire contractとして実装する。`DailyReportImport` は IO の行の型（[24](24-io-csv-import-repo.md) §14.2）で、wire に出さない（一覧の wire は `DailyReportImportRow`。`source_files_json` は §37.4 手順 6 の内部の保存の形なので UI に渡さない）。

個数は commit まで 100 倍の整数（`quantity_hundredths`、IO-07-D2）で運び、wire DTO（`DailyReportDepartmentLinePreview.quantity`）だけを単位の数にする。commit は `CachedDailyReportPreview` の 100 倍の整数をそのまま保存し、wire の `f64` から戻さない（往復の丸めを作らない）。`DailyReportDepartmentLinePreview.quantity` の TypeScript の型は `number | null` のまま変わらない（specta は `i64` も `f64` も `number` にする）。

### 37.3 parse_and_validate_daily_report

**関数要求**: 日報bundleをparse/validateし、commit前のpreviewを返す。

**シグネチャ**:

```rust
fn parse_and_validate_daily_report(
    conn: &DbConnection,
    files: Vec<DailyReportInputFile>,
) -> Result<DailyReportParseValidateResult, BizError>

// 内部関数。手順 1a で root の列を取る処理を引数で受ける。公開の関数は IO-09 `find_register_sd_roots` を渡してこれを呼ぶ。
// test は一時 directory の root を返す closure か、失敗を返す closure を渡す（root を取る処理の失敗を注入できる）
fn parse_and_validate_daily_report_with_sd_lookup(
    conn: &DbConnection,
    files: Vec<DailyReportInputFile>,
    find_sd_roots: impl FnOnce() -> Result<Vec<RegisterSdRoot>, RegisterSdError>,
) -> Result<DailyReportParseValidateResult, BizError>
```

**処理ステップ**:

1. ファイルサイズ上限を検証する。
1a. 手で選んだ file の出所を決める（D-111、UI-07-D16）。判定は preview のこの手順の 1 回だけで、commit では確かめ直さない（commit は cache の bytes と `sd_relative_path` を使い、SD を読まない）。`source_path` が `None` の file（SD の候補から作る入力。`sd_relative_path` はすでに `Some`）は確かめない。`sd_relative_path` が `None` で `source_path` が `Some` の file が 1 本でもあれば:
   - (i) `find_sd_roots` を 1 回呼ぶ（公開の関数では IO-09 `find_register_sd_roots`）。失敗は、SD 上かを確かめられないので `BizError::ImportError("選んだファイルがレジの SD の上にあるかを確かめられませんでした。もう一度選んでください。")` で止める（PC の file として通さない）。
   - (ii) 各 file を IO-09 `locate_in_register_sd_roots(roots, source_path)`（29 §29.7.4 手順 4）で確かめる。`Some` ならその `relative_path` を `sd_relative_path` に入れ、以降はその file を SD の file として扱う（写し BIZ-08-D5、精算回数の検査 BIZ-08-D6）。
   - (iii) `None` の file は、IO-09 `check_selected_file_present(source_path)`（29 §29.7.4 手順 5）でその時点で在り通常の file かを確かめる。`Ok` なら今どおり PC 上の file（`EcrDatas` の写し等）。`Err` なら `BizError::ImportError("選んだファイルが見つからなくなりました。SD から選んだときは、SD をこの PC に差したまま、もう一度選んでください。")` で止める。理由: SD の上の file を選んで読んだ後、この手順の前に SD を抜くと、(i) の root の列が空になって (ii) が `None` を返す。そのまま PC 上の file にすると、写し（BIZ-08-D5）と精算回数の検査（BIZ-08-D6）が黙って外れるため。
2. IO-07 `parse_daily_report_bundle(files)` を呼ぶ。
3. `parse_errors` がある場合は `BizError::ImportError` として返す。
   - **BIZ-08-D1**: 各errorの `source_file` / `filename` / `line_no` / `error_type` / `error_message` を開発者向けdiagnostic WARNへ構造化して記録する。filenameはunknown sourceを含む入力識別用で、diagnostic専用とする。
   - 利用者向けerror messageと `operation_logs.summary` は汎用文言を維持し、raw parse detailをwireまたは `operation_logs.detail_json` へ載せない。
   - **BIZ-08-D2**: ただし `parse_errors` に `settlement_mismatch`（IO-07-D3）が 1 件でもあれば、利用者向けの message と `operation_logs.summary` を次の文にする（他の error が同時にあってもこの文を優先する。選び直せば直る失敗で、汎用文では利用者が同じ 3 ファイルを選び直してしまう）: `別の精算の日報ファイルが混ざっています。ファイル名の「Z001」「Z002」「Z005」より後ろが同じ 3 つを選び直してください。` 文は error_type だけから作り、ファイル名・精算回数・行番号などの raw detail を含めない（BIZ-08-D1 は維持）。日付の不一致だけ（`invalid_date`）の文は変えない（3 本とも精算回数を読める束〈通常の layout A〉では、同じ日に 2 回以上精算した日の混在は精算回数で止まり、別の日の混在も精算回数が違えばこの文になる。読めないファイルの出所は確かめない〈TD-110・TD-111 の受容リスク、IO-07-D3〉）。
   - **BIZ-08-D2a**（数の列の誤り、[D-142](../decision-log.md)・[D-158](../decision-log.md)）: `settlement_mismatch` が無く、`parse_errors` に `number_too_large`（[29](29-io-daily-report-parser.md) IO-07-D6）か `invalid_number`（29 IO-07-D2 の整数の形、D-158）が 1 件でもあれば、利用者向けの message と `operation_logs.summary` を `{列の文}この日の日報は読めません。管理者に知らせてください。` にする（他の error が同時にあってもこの文を優先する）。`{列の文}` は、`number_too_large` が 1 件でもあればその誤りの `error_message`（IO-07-D6 の `{帳票}の{列}の値が大きすぎます`）だけ、無ければ `invalid_number` の誤りの `error_message`（`{帳票}の{列}を変換できません`）だけに `。` を付けたものを、重複を除き、帳票の Z001 → Z002 → Z005 の順、同じ帳票の中は列の左からの順（Z001 は `個数/件数` → `金額`、Z002 は `件数` → `金額`、Z005 は `個数` → `金額`）につないだもの（例 `Z001の金額列の値が大きすぎます。この日の日報は読めません。管理者に知らせてください。`、`Z002の金額列を変換できません。この日の日報は読めません。管理者に知らせてください。`）。店の手で直す道が無い（写しは同じ bytes、SD-22）ので直し方は名指さず、原因を管理者へ伝えられるよう帳票と列を名指す（D-127）。全文は BIZ の 1 つの関数が作り、SD の一覧の `unreadable_reason`（§37.9 手順 5）も同じ文を使う。IO-07 の 2 つの文は帳票と列の語だけで作られ、値・file 名・行番号を含まないので、BIZ-08-D1 の「raw parse detail を載せない」を破らない（BIZ は `number_too_large`・`invalid_number` 以外の `error_message` を利用者へ渡さない）。`operation_logs.detail_json` は今どおり NULL。読み取りだけの段なので、何も書かずに止まる（`daily_report_imports` に行を作らない）。
   - 返却前に `operation_logs.operation_type='daily_report_parse_failed'` を best-effort で記録する。
4. `report_date` を検証する。
   - IO-07はCV17出力上の `YYYY/M/D` / `YYYY-MM-DD` を `YYYY-MM-DD` へ正規化する。BIZ-08では正規化後の日付がYYYY-MM-DD形式でない、暦日として不正、3 sourceで不一致ならエラー。
   - 同じ精算の 3 ファイルか（精算回数の一致）は IO-07 が判定し（IO-07-D3）、手順 3 の `settlement_mismatch` で止まる。束の精算回数は IO-07 が返し（IO-07-D5）、BIZ-08 は `CachedDailyReportPreview.settlement_no` に持って commit で `daily_report_imports.settlement_no` に保存する（§37.4 手順 6。`None` は NULL）。保存した値は BIZ-08-D4 の照合に使う。
   - **BIZ-08-D6**（SD の経路は精算回数のある束だけ）: 入力の 1 本でも `sd_relative_path` が `Some`（SD の経路）で、`settlement_no` が `None`（3 本のどれかで精算回数が読めない。値がそろわない束は手順 3 で止まっている）なら `BizError::ImportError` で止める。文は固定で `この精算の日報は、SD のファイルから精算回数を確かめられないため、SD からは取り込めません。`（raw detail を含めない。BIZ-08-D1）。`operation_logs.operation_type='daily_report_parse_failed'` を best-effort で記録する。手で選んだ束（3 本とも `sd_relative_path` が `None`）は今どおり `None` でも取り込める（D-111 の Guarantee range）。
5. bundle_hashを作る。
   - source順（Z001→Z002→Z005）に `source:file_hash:size` を連結してSHA-256化する。
6. 必須サマリを検証する。
   - adapterが `gross_sales` と `net_sales` の両方を導出できない場合はcommit不可。
7. Z005部門名を `departments.name` と照合する。
   - 一致した行は `department_id` を付与する。
   - 一致しない行はwarningにし、`source_file=Z005`、`department_id=None` のままpreview可能にする。IO line側へ重複したsource fieldは要求しない（IO-07-D1）。
8. 冪等性と同日追加判定を行う。
   - `bundle_hash` が同じ `completed` importあり → AlreadyImported。
   - **BIZ-08-D4**: `settlement_no`（IO-07-D5）が `Some` で、`report_date` と `settlement_no` が同じで `bundle_hash` が違う `completed` importあり（IO の `find_same_settlement_daily_report_import`、[24](24-io-csv-import-repo.md) §14.18a）→ `BizError::ImportError` で止める（追加確認で通さない）。文は固定で `同じ精算の日報が、別のファイルからすでに取り込まれています。二重に数えないため、取り込みません。取り込み直すときは、前の取込みを取り消してから読み直してください。`（raw detail を含めない。BIZ-08-D1）。`operation_logs.operation_type='daily_report_parse_failed'` を best-effort で記録する。`settlement_no` が `None` の束（layout B を含む）と、`settlement_no` が NULL の既存 import（D-111 より前の取込み）は照合しない。
   - `report_date` が同じ別 `completed` importあり → §37.10 の BIZ-08-D8 で決める（この束の `settlement_no` が `Some` で、同じ日の `completed` が全て `settlement_no` を持てば NoDuplicate、それ以外は AdditionalImportConfirmationRequired）。
   - それ以外 → NoDuplicate。
   - 同日active importは `imported_at DESC, id DESC` で全件取得し、`same_date_imports` に写像する。`source_files_json` はBIZで安全に解析して `source_filenames` を取り出し、欠損・破損時はfilenameを捏造せずparse failureとして安全側に止める。hashはwireへ返さない。
   - 同じ順序の全IDを `CachedDailyReportPreview.active_same_date_import_ids` に保持する。
9. `DailyReportParseValidateResult` を返す。
   - `preview_data` はUI表示用のwire DTO。
   - `cached_preview` はcommit用に、summary/payment/department明細の正規化済みsnapshotを保持する。
   - `cached_preview.sd_source_files` には、手順 1a を終えた後に `sd_relative_path` が `Some` の file（SD の候補から作った入力と、手順 1a (ii) で SD 上と分かった手で選んだ file）を、`source`（IO-07 が判定した Z001 / Z002 / Z005）・`sd_relative_path`・`bytes` の組で詰める。`sd_relative_path` が `None` の file（PC 上の file）は入れない。3 本とも `None` なら空（commit は写しを書かず、BIZ-08-D6 の再検査も当たらない。§37.4 手順 2a・2b）。

### 37.4 commit_daily_report_import

**関数要求**: preview済み日報bundleを確定保存する。

**シグネチャ**:

```rust
fn commit_daily_report_import(
    conn: &mut DbConnection,
    cached_preview: CachedDailyReportPreview,
    additional_import_confirmed: bool,
    app_data_dir: &Path, // 写しの置き場所（BIZ-08-D5、IO-10）
) -> Result<DailyReportImportResult, BizError>
```

**処理ステップ**:

1. previewの有効期限を確認する。30分超は `BizError::ImportError`。
2. cached duplicate status と確認flagの組合せを検証する。
   - AlreadyImported → `BizError::IdempotencyConflict`。
   - NoDuplicate は `additional_import_confirmed=false`、AdditionalImportConfirmationRequired は `true` のみ許可し、不一致は `BizError::ValidationFailed`。
2a. **BIZ-08-D6** の再検査: `sd_source_files` が空でない（SD の経路）のに `settlement_no` が `None` なら、写しを書かず DB を変えずに §37.3 手順 4 と同じ文の `BizError::ImportError` を返す（preview を経ずに作られた cache でも通さない。DB の状態に依らない検査なので、写しを書く手順 2b と TX の前に置く）。
2b. **BIZ-08-D5**: `sd_source_files` が空でなければ、TX の前に 3 本の写しを IO-10 `save_pos_source_copy(app_data_dir, sd_relative_path, bytes)` で書く（[29 §29.8](29-io-daily-report-parser.md#298-io-10-sd-から読んだ原本の写しの保存d-111)）。1 本でも失敗したら DB を変えずに `BizError::SourceCopyFailed(std::io::ErrorKind)` を返す（BIZ-08 が `BizError`〈`src-tauri/src/biz/mod.rs`〉に足す variant。wire に出さない。CMD-12 は 45 §45.7 で `CmdError` の kind `internal`・固定の文 `SD から読んだファイルの写しを PC に保存できなかったため、取り込みませんでした。PC の空き容量を確かめて、もう一度取り込んでください。` に変える。`import_error` にしないのは、UI が `import_error` を最初へ戻す扱い〈`src/features/daily-report-import/hooks/useDailyReportImportFlow.ts` の `decideRecoverTo`〉にしているため。preview token は CMD の cache に残り〈45 §45.4 手順 7〉、UI は preview に戻って同じ token で再試行できる〈55 の日報取込みの利用者フローの手順 2〉。診断 WARN に io error の種類を記録）。書けた写しの相対 path を手順 6 の `source_files_json` に入れる。
3. トランザクション開始。
4. TX内で `bundle_hash` のactive一致を最初に再検査する。一致があれば `BizError::IdempotencyConflict` として副作用なしで止める。
4a. TX内で BIZ-08-D4 の照合（同じ `report_date`・同じ `settlement_no`・別 `bundle_hash` の `completed`、24 §14.18a `find_same_settlement_daily_report_import`）を再検査する。`settlement_no` が `None` なら照合しない。一致があれば副作用なしで §37.3 手順 8 と同じ文の `BizError::ImportError` を返す。
5. TX内で同一report_dateのactive import IDを `imported_at DESC, id DESC` で再取得し、cached snapshotと完全一致することを確認する。不一致なら副作用なしで止め、`BizError::PreviewChanged { cause: "同日の取込み状況が変わりました。", fix: "再度プレビューしてください" }` を返す（CMD は 2 つをつないだ文にする。SD の一括の項目は `cause` だけ、45 CMD-12-D2）（CMD は kind `import_error`。読み込み直しが要る拒否を文でなく variant で示す。§37.10 の `retry_of` と 45 §45.4 手順 7 が使う）。
6. 既存importを変更せず、`daily_report_imports` にINSERTする（`settlement_no` を含む。`None` は NULL。24 §14.14 の `NewDailyReportImport.settlement_no`）。`source_files_json` の各要素に、SD の file（`sd_relative_path` が `Some`。SD の候補からの束と、手で選んだ SD 上の file〈§37.3 手順 1a〉の両方）なら `sd_relative_path` と `copy_path`（IO-10 の app_data_dir からの相対 path）を足す（PC 上の file は持たない。読む側〈`parse.rs` の `source_filenames`〉は `filename` だけを読み、無い field を許す）。`source_files_json` は BIZ-08 の内部の serialize 用の型（`source`・`filename`・`file_hash`・`size_bytes` と、省略可の `sd_relative_path`・`copy_path`。既存の 4 つの key の名前と値の形は変えない）で書き、wire 型 `DailyReportSourceFileInfo`（`specta::Type`、`src/lib/bindings.ts`）に field を足さない（`src-tauri/src/biz/daily_report_import_service/commit.rs` の内部の型 `StoredSourceFile`。§45.8 の wire を変えない契約と同じ）。
7. `daily_report_summary_lines` にZ001由来行をINSERTする。
8. `daily_report_payment_lines` にZ002由来行をINSERTする。
9. `daily_report_department_lines` にZ005由来行をINSERTする。
10. COMMIT。
11. `operation_logs` に `daily_report_import` を記録する。
12. operation log 記録に失敗した場合は取込み自体をROLLBACKせず、診断ログまたは後続確認対象として扱う。
13. `DailyReportImportResult` を返す。

commitはinsert-onlyであり、既存の同日parentや配下明細を無効化しない。通常のcommit失敗は同じpreview tokenで再試行できるが、active snapshot不一致は新しいpreviewとtokenを必須とする。

### 37.5 rollback_daily_report_import

**関数要求**: 指定した日報取込みIDだけを論理取消する。同一report_dateの他のcompleted importは残す。

**シグネチャ**:

```rust
fn rollback_daily_report_import(
    conn: &mut DbConnection,
    daily_report_import_id: i64,
) -> Result<DailyReportRollbackResult, BizError>
```

**処理ステップ**:

1. `daily_report_imports.id` で対象を取得する。
2. 存在しない場合は `BizError::NotFound`。
3. すでに `rolled_back` の場合は冪等成功として返す。
4. トランザクション開始。
5. `status='rolled_back'`, `rolled_back_at=now` に更新する。
6. COMMIT。
7. `operation_logs` に `daily_report_rollback` を記録する。
8. operation log 記録に失敗した場合はrollback済み状態を戻さず、診断ログまたは後続確認対象として扱う。

**重要**: 更新条件は指定IDだけとし、同日の他importは変更しない。rollbackしても `sale_records`、`inventory_movements`、`products.stock_quantity` は変更しない。日報取込みは在庫変動を作らないため、補正対象が存在しない。operation logには対象IDを必ず記録する。

### 37.6 list_daily_report_imports

**関数要求**: 日報取込み履歴をページング取得する。

**シグネチャ**:

```rust
fn list_daily_report_imports(
    conn: &DbConnection,
    query: ListDailyReportImportsQuery,
) -> Result<PaginatedResult<DailyReportImportRow>, BizError>
```

**出力**（UI-07-D19）: IO-01 の `list_daily_report_imports`（[24](24-io-csv-import-repo.md) §14.20）の行を `DailyReportImportRow`（§37.2）に写す。`source_filenames` は `source_files_json` の各要素の `filename` を並びのまま取り出す（§37.3 の同じ日の取込みの要約〈`SameDateDailyReportImportSummary.source_filenames`〉と同じ関数を使い、規則を 2 つ持たない。`sd_relative_path`・`copy_path` 等のほかの key は読まない）。`source_files_json` を読めない行があれば、その文の `BizError::ImportError`（「既存日報のファイル情報を読み取れません」）で一覧全体を失敗にする（空の名前にして黙って通さない。行は本アプリだけが書くので、読めないのは壊れた DB のとき）。`settlement_no` は IO の行の値をそのまま写す（owner の決定 2026-11-03、repo 外の回答台帳 TD-590: 同じ日の取込みのうち BIZ-08-D4 の「前の取込み」〈同じ対象日・同じ精算回数〉を一覧の行から見分ける）。`bundle_hash`・`source_files_json`・`source_adapter`・`note` は返さない（UI が使わない内部の値。「日報の取込みの記録」〈[55](55-ui-csv-import.md) §55.12〉が使う値だけにする）。

**検索条件**:
- page / per_page
- date_from / date_to（任意）
- status（任意。既定は全状態）

履歴はimport単位の行を維持し、日付単位にcollapseしない。順序は `report_date DESC, imported_at DESC, id DESC` とする。

**入力ガード**:
- page < 1 → `BizError::ValidationFailed`
- per_page < 1 → `BizError::ValidationFailed`
- per_page > 100 → `BizError::ValidationFailed`

### 37.7 エラー表示に渡す意味

| 条件 | BizError | UI案内 |
|---|---|---|
| Z001/Z002/Z005欠損 | ImportError | 必要な3ファイルを選び直す |
| CP932 decode失敗 | ImportError | PCツールから出力した元ファイルを確認する |
| report_date不一致 | ImportError | 同じ営業日の3ファイルを選ぶ |
| 精算回数不一致（`settlement_mismatch`） | ImportError（BIZ-08-D2 の文） | ファイル名の「Z001」「Z002」「Z005」より後ろが同じ 3 つを選び直す |
| 数の列の誤り（`invalid_number`〈整数の形、D-158〉・`number_too_large`〈IO-07-D6、D-142〉） | ImportError（BIZ-08-D2a の文。帳票と列を名指し、値は出さない） | 管理者に知らせる（写しは同じ bytes で、店の手で直す道は無い） |
| 同一bundle取込み済み | IdempotencyConflict | 取込み済みのため二重取込みしない |
| 同じ精算（同じ対象日・同じ精算回数）を別の bytes で取込み済み（BIZ-08-D4） | ImportError（固定の文） | 二重に数えない。取り込み直すなら前の取込みを取り消してから |
| 手で選んだ file が SD 上かを確かめられない（§37.3 手順 1a (i)） | ImportError（固定の文） | もう一度選ぶ |
| 手で選んだ file が preview の時に見つからない（SD を抜いた等、§37.3 手順 1a (iii)） | ImportError（固定の文） | SD を差したまま、もう一度選ぶ |
| 写しを PC に保存できない（BIZ-08-D5） | SourceCopyFailed（CMD で `internal`・固定の文、45 §45.7） | preview に戻り、同じ token でもう一度取り込む |
| SD の束で精算回数を確かめられない（BIZ-08-D6） | ImportError（固定の文） | SD からは取り込まない（一覧では「読めません」） |
| SD が見つからない・2 つ以上・`XZ` が無い・読めない（BIZ-08-D3） | ImportError（固定の文、§37.9） | SD を差し直す・売上の SD だけを差す・場所を選ぶ |
| 同日別bundleで追加確認なし / 不要なのに確認あり | ValidationFailed | previewの状態に従って追加確認をやり直す |
| 同日active snapshot変更 | ImportError | 同日の取込み状況が変わったため再度previewする |
| 部門未対応 | warning | 取込み可能。部門マスタ対応は後続で確認 |

### 37.8 非目的

- Z004商品別売上のparse/commit/rollback。
- 在庫引落し。
- 商品別ランキングの生成。
- Excel帳票のparse。
- ECR+や他レジ形式の直接取込み。
- 取り込んだ精算の Z を `XZ_BKUP` へ移すこと（§37.12、BIZ-08-D11）のほかの SD への書込み。EJ は移さない（D-149 (2)。EJ の取込み〈D-121 の (A)〉の後に足す）。
- 写しの保持期間・削除（D-111 の未決 A）。写しは backup にも PC の外の控えにも入れない（未決 B、D-114 で決まった。[71](71-mnt-backup.md) の冒頭）。
- `Z006`（グループ）、`Z009`（時間帯別）、`Z011`（担当者）の保存・集計。個人店の初期運用では使わない前提とし、必要性が確認された場合は後続設計で追加する。

### 37.9 scan_register_sd_daily_reports（SD から読む候補、BIZ-08-D3）

対象Z004の未解決行を同じ選択画面へ返す。共有0/0のpreviewだけは同じSDで先に確定予定の精算も含め32 §15.3の下限を選ぶ。

**関数要求**: レジの SD（IO-09、[29 §29.7](29-io-daily-report-parser.md#297-io-09-レジの-sd-の列挙と読取りd-111)）から Z001 / Z002 / Z005 を読み、精算ごとの束を取込みの候補として、取込み済みかの状態つきで返す。読んだ bytes は返り値の snapshot に持ち、preview はその snapshot から作る（SD を読み終えたら抜いてよい。SD-18）。窓の中の Z004 も読み、PLU の占有の照合と締めの一括取込み（§37.10）のために相対 path つきで snapshot に持つ（手順 10、D-117 (3)、D-121）。DB へは書かない。

**シグネチャ**:

```rust
fn scan_register_sd_daily_reports(
    conn: &DbConnection,
    selection: DailyReportSdSelection, // BIZ-08 の型（下）。IO-09 の型にしない
    today: NaiveDate,
    app_data_dir: Option<&Path>,       // 写しの置き場所（手順 2a の片付け、§37.12）。CMD-12 が得られなければ None（45 §45.6a 手順 1a）
) -> Result<DailyReportSdScanResult, BizError>
```

**型**:

```rust
enum DailyReportSdSelection {      // BIZ-08 が持つ。CMD-12 が作って渡す（cmd → io は LAYER_RULES で禁止のため、IO の型にしない）
    Auto,                          // 取外し可能な drive から探す（手順 1 で IO-09 find_register_sd_roots を呼ぶ）
    Selected(PathBuf),             // 利用者が folder の選択で選んだ path（手順 1 で IO-09 resolve_register_sd_root を呼ぶ）
}

struct DailyReportSdScanResult {
    scan: DailyReportSdScan,               // wire（CMD-12 が specta で公開）
    snapshot: DailyReportSdScanSnapshot,   // 内部専用。CMD-12 の scan cache に置く
}

struct DailyReportSdScan {
    volume_label: String,
    scanned_from: String,                  // YYYY-MM-DD（手順 2 の窓の始まり）
    candidates: Vec<DailyReportSdCandidate>,
    skipped_unknown_count: i64,            // 名前の規則に合わず読まなかった file の数（IO-09-D2）
    tidy_failure: Option<RegisterSdTidyFailure>, // 手順 2a の片付けの失敗（§37.12）。None = 移す物が無い・全部移せた・片付けない（Selected）
    ej: Option<RegisterSdEjSummary>,       // §37.10 の「§37.9 に足すもの」(A)
    z004_new_count: i64,                   // §37.10 の「§37.9 に足すもの」(B)
    z004_unreadable_count: i64,            // 同上
    z004_unresolved: Vec<SdUnresolvedFile>, // 手順 10（③、TD-1247 (1)）。一括の対象の Z004 のうち選ぶ行のある file ごとの選ぶ行（精算回数の昇順）
}

struct SdUnresolvedFile {                  // 回答は file の hash ごとに効く（45 §45.6c）
    file_hash: String,
    sd_relative_path: String,
    settlement_date: String,               // YYYY-MM-DD
    rows: Vec<UnresolvedRow>,              // 32 §15.2 の選ぶ行（行番号の昇順）
}

struct DailyReportSdCandidate {
    candidate_key: String,                 // 束の識別（scan の中で一意）。手順 5 で bundle_hash を作れた束（`NotImported`・`Imported`・`SameSettlementImported` と、精算回数の無い `Unreadable`）は bundle_hash（64 桁の hex）。作れなかった束（`Incomplete` と、形・大きさ・parse で外れた `Unreadable`）は "sd:" + その組に在る最初の系列（Z001 → Z002 → Z005 の順）の file の root からの相対 path（IO-09 の `relative_path`、区切りは `\`。area の folder 名を含むので `XZ` と `XZ_BKUP` の組はぶつからない）
    path_date: String,                     // folder と名前の日付（YYYY-MM-DD）
    report_date: Option<String>,           // 中身の日付（読めた束だけ）
    source_filenames: Vec<String>,         // 3 本の file 名（Z001→Z002→Z005。そろわない束はある分）
    settlement_no: Option<i64>,            // 束の精算回数（手順 5 の IO-07 `parse_daily_report_bundle` の値。手順 7・8 が使う値と同じ）。手順 5 まで読めなかった束（`Incomplete`・形・大きさ・parse で外れた `Unreadable`）と精算回数の無い束は None。`SameSettlementImported` は手順 7 で Some のときだけなので必ず Some。wire に載せ、内部の並べ替えの値と同じ出所から作る（55 UI-07-D19。owner の決定 2026-11-03、repo 外の回答台帳 TD-592）
    status: DailyReportSdCandidateStatus,
    unreadable_reason: Option<String>,     // 手順 5 の数の列の誤りで `Unreadable` の束だけ Some（BIZ-08-D2a の全文）。ほかは None。値・file 名・行番号を含まない（D-158）
}

enum DailyReportSdCandidateStatus {
    NotImported,             // 取り込める
    Imported,                // 同じ bundle_hash の completed がある
    SameSettlementImported,  // 同じ report_date・settlement_no の別 bundle_hash の completed がある（BIZ-08-D4）
    Incomplete,              // Z001 / Z002 / Z005 の 3 本がそろわない
    Unreadable,              // 形が外れた（IO-09-D4）・大きすぎる・parse_errors がある・精算回数が読めない（BIZ-08-D6）
}

struct DailyReportSdScanSnapshot {
    created_at: Instant,
    files_by_candidate: HashMap<String, Vec<DailyReportInputFile>>, // NotImported の束だけ
    ej_files: Vec<SdSourceFile>,          // §37.10 の「§37.9 に足すもの」(A)
    ej_unreadable_files: Vec<String>,     // 同上
    z004_files: Vec<SdSourceFile>,        // 手順 10。§37.10 の「§37.9 に足すもの」(B)（PLU の占有の照合と一括取込みの両方が使う）
    z004_unreadable_files: Vec<String>,   // 同上
    z004_target_hashes: BTreeSet<String>, // 読取りの時の一括の対象の Z004 の file_hash（§37.10 手順 1 (b)。TD-1247 (3) の比べの元）
    z004_rows_by_hash: HashMap<String, Vec<MatchedRow>>, // 対象 Z004 の file_hash ごとに、読取り時の各物理行（line_no）と candidates（空集合を含む）を 32 §15.2 と同じ形で持つ
    z004_unresolved: Vec<SdUnresolvedFile>, // wire の z004_unresolved と同じ（一括の回答を照らす）
    committed_z004_hashes: BTreeSet<String>, // この読取りの押下で確定した Z004 の file_hash。scan は空で作り、CMD-12 が一括の結果から足す（45 §45.6c 手順 3a）。BIZ は読むだけ
}
```

**処理ステップ**:

1. root を決める。`Auto` は IO-09 `find_register_sd_roots`。0 件は `BizError::ImportError("SD が見つかりません。レジの SD をこの PC に差してから、もう一度読んでください。")`、2 件以上は `BizError::ImportError("SD が 2 枚以上見つかりました。売上を読む SD だけを差してください。")`。`Selected` は IO-09 `resolve_register_sd_root`、`NotRegisterSd` は `BizError::ImportError("選んだ場所はレジの SD ではありません。SD の中の CASIO の folder か、SD そのものを選んでください。")`。`MissingSalesArea` は `BizError::ImportError("SD に売上の folder（XZ）がありません。レジの SD か確かめてください。")`。
2. 読む範囲（窓）の始まり `from` を決める: `completed` の日報取込みがあれば、その `report_date` の最大と `today` − 30 日の早い方、無ければ `today` − 30 日。30 日は店の EJ の取込みの間隔（店の回答は月 1 回）を目安にした値で、日報の取込みを 1 か月以上空けても窓は最後の取込みの日まで戻るので、日報の候補は落ちない（2026-10 の見直しの事実の一覧の訂正: CV17 の EJ の取込みのログでは遅れの最大は 31 日で 30 日を 1 日越え、32 日以上空いた間隔が 2 回あった。以前の「最大 31 日の遅れを覆う」は数として合わなかった。窓の始まりの規則は変えない）。窓より前の分は候補に出ない（過去の分はファイルを選ぶ経路、UI-07-D16）。
2a. `selection` が `Auto` のときだけ、取り込んだ精算の Z を片付ける（BIZ-08-D11、§37.12）。`app_data_dir` が `Some` なら §37.12 `tidy_register_sd_imported` を呼び、返り値を `DailyReportSdScan.tidy_failure` に入れる。`None` なら呼ばず `Some(Other)`（診断 WARN。写しの置き場所が無いと移せないが、読取りは止めない。BIZ-08-D11 の「片付けの失敗は取込みを止めない」）。`Selected` は呼ばずに `None`。手順 3 の列挙は片付けの後に行うので、移した file は `XZ_BKUP` の側で列挙され、候補の状態は同じ規則（同じ bytes なら `Imported`）で決まる。
3. IO-09 `list_register_sd_entries(root, from)`。`Io` は `BizError::ImportError("SD を読めませんでした。SD を差し直して、もう一度読んでください。")`、`InvalidPath`（root の下の link・junction が SD の外を指す、29 IO-09-D5。差し直しでは直らないので `Io` と文を分ける）は `BizError::ImportError("SD の中に、SD の外の場所を指す folder かファイル（リンク）があるため、読みませんでした。レジの SD そのものを差して読むか、リンクの無い SD の写しを選んでください。")` にし、どちらも途中までの候補を返さない（以下の手順 5 の読取りも同じ）。列挙できたら、`Unknown` の file（名前の規則に合わず読まなかった file。画面は数だけを「読まなかったファイル N 件」と出す、55 UI-07-D15 (3)）の相対 path を診断ログに 1 行で残す（INFO。`Unknown` が 0 本なら出さない。中身は読まず、絶対の root も出さない。どの file を読まなかったかを後から追えるように。PR #228 の Gated Amendment 1。名前の規則を ASCII に限るのは owner の決定 TD-649。読まなかった file の path をログに残し専用の文を足さないのは、owner の問いへの Coordinator の答え〈PR #228 の comment 6773602778〉）。
4. Z001 / Z002 / Z005 の entry を (area、相対 folder、日、接尾字、連番) が同じものごとに組にする（`Z00k_` より後ろが同じ 3 本は同じ精算だった。IO-07-D3。名前は組分けにだけ使い、同じ精算かは手順 5 の中身で決める）。3 系列が 1 本ずつそろわない組は `Incomplete`（読まない）。Z004・Z006 等の系列と EJ は組にしない（Z004 の業務の取込みは BIZ-03、EJ は §37.10 の「§37.9 に足すもの」(A) で手順 9 の後に読み、§37.11 で取り込む。Z004 は手順 10 で読み、PLU の占有の照合と §37.10 の一括取込みに使う。写しの規則 BIZ-08-D5 は EJ も同じ IO-10 で引き継ぐ〈§37.11 手順 4〉）。`Unknown` は組にせず、中身を読まない（使うのは数と手順 3 の診断ログだけ）。
5. そろった組ごとに IO-09 `read_register_sd_file` で 3 本を読む（上限は CMD-12 の 1 file 20MB と同じ値）。1 本でも `TooLarge`、または形が CP932 strict・BOM 無し・CRLF だけ・最終改行ありのどれかを外れたら `Unreadable`（IO-09-D4。推測で読まない）。そろえば IO-07 `parse_daily_report_bundle` を呼び、`parse_errors` があれば `Unreadable`（BIZ-08-D1 の診断 WARN を記録）。数の列の誤り（`invalid_number`・`number_too_large`、`settlement_mismatch` の無い束）は `unreadable_reason` に BIZ-08-D2a の列の文と `この日の日報は読めません。管理者に知らせてください。` を入れる（D-158）。ほかの parse の誤りは出さない。無ければ §37.3 手順 5 と同じ式で `bundle_hash` を作る。
6. 同じ `bundle_hash` の組（`XZ` と `XZ_BKUP` に同じ bytes がある等）は 1 つの候補にまとめる。まとめた候補の 3 本の `sd_relative_path`（写しの path、BIZ-08-D5）と `source_filenames` は、`XZ` の組を優先し、同じ area に 2 つ以上あれば Z001 の相対 path の辞書順で最初の組のものにする。理由: `XZ` はレジが書いた原本の置き場所と名前で、`XZ_BKUP` の名前は CV17 が付けた連番つき（SD-02）。写しの path を CV17 の改名に依らせず、同じ bytes を何度読んでも同じ path にする（IO-10 の `written: false` が効く）。
7. 状態を決める: 同じ `bundle_hash` の `completed` があれば `Imported`。無く、`settlement_no` が `None` なら `Unreadable`（BIZ-08-D6。snapshot に入れない）。`Some` で同じ `report_date`・`settlement_no` の別 `bundle_hash` の `completed` があれば（24 §14.18a）`SameSettlementImported`。それ以外は `NotImported`。`rolled_back` だけの束は `NotImported`（取消の後の取り込み直しを今どおり許す）。
8. 候補を `path_date` の新しい順、同じ日は精算回数の大きい順（読めない束は後ろ、その中は相対 path の順）に並べる。
9. `NotImported` の束の 3 本の bytes を `snapshot.files_by_candidate` に入れる。
10. 窓の中の Z004（`XZ` と `XZ_BKUP`。名前の規則に合うもの）を IO-09 `read_register_sd_file` で読み（上限は手順 5 と同じ）、`Io`・`TooLarge` の file と、手順 5 と同じ形の検査（IO-09-D4）で外れた file は相対 path を `snapshot.z004_unreadable_files` に入れて続け、残りを相対 path つきで `snapshot.z004_files` に入れる（同じ bytes は §37.10 の「§37.9 に足すもの」(B) の規則で 1 つにまとめる）。wire の `z004_new_count` は `z004_files` のうち §37.10 手順 1 (b) の一括の対象の数（一括が項目を決めるのと同じ関数で数える）、`z004_unreadable_count` は `z004_unreadable_files` の数。行数と中身の検査は BIZ-04 が IO-02 `parse_plu_register_snapshot` で行い、`ImportError` なら照合しない（前回を保つ。33 §16.3）。PLU の占有の照合での Z004 の中身の解釈と選択は BIZ-04（[33 §16.3](33-biz-plu-export-service.md)）が行う。CMD-12 は scan の成功の後に `z004_files` の bytes を BIZ-04 `refresh_plu_register_snapshot_from_sd` へ渡し、snapshot には残す（[45 §45.6a](45-cmd-daily-report-import.md)）。DB への書込みはその BIZ-04 の TX で、本関数は DB へ書かない（D-117 (3)。Z004 の業務の取込みは §37.10 の一括と BIZ-03）。読む本数は窓の中の全部で、読む段では絞らない（D-168。形の検査は手順 5 と同じ関数。一括の対象を絞るのは §37.10 手順 1 (b)）。
10a. （③、TD-1247 (1)）一括の対象の Z004（§37.10 手順 1 (b) と同じ関数 `z004_targets` で決める）ごとに、32 の番号を引く関数と行を分ける関数（`csv_import_service` の `lookup_rows`・`classify_rows`）を 1 回だけ呼ぶ（`bulk.rs` の `scan_z004`）。その同じ結果から、`z004_target_hashes`（対象の hash の集合）、`z004_rows_by_hash`（全部の行と候補。候補が 0 件の行も残すので、読取りの後に品が登録されて候補が 0 件から 1 件になった行も確定の確かめ直しが拾う）、選ぶ行（wire と snapshot の `z004_unresolved`）を作る。`z004_new_count` は `z004_target_hashes` の数。共有の 0 個 0 円の行の相殺の疑い（32 §15.3 手順 4b）の期間の下の端は、有効な取込みに、同じ SD で先に確定する予定の精算（対象の Z004 の精算回数と精算日）を足して決める（本節の冒頭。確定は、その時点の有効な取込みで求め直す）。確定の前の 32 の preview が必ず拒む file（DB に依らない検査〈全行の解析エラー・精算日の暦・精算の識別メタ・行数。32 §15.3 手順 2・2a・2b・3〉を、preview と同じ関数 `check_parsed_file` で通らない file）は行を持たず、選ぶ行を返さない（回答を求めない）。対象には残し、一括の結果でその拒否の文を名指す。予定の精算にも入れない。

**preview への接続**: 利用者が `NotImported` の候補を選ぶと、CMD-12 が snapshot の 3 本を §37.3 `parse_and_validate_daily_report` に渡す。preview・commit・同日追加の確認・BIZ-08-D4 は手でファイルを選んだ経路と同じで、SD の経路だけに足す規則は BIZ-08-D6（精算回数のある束だけ）と BIZ-08-D5（写し）の 2 つ。同じ scan の中で同じ精算の別の bytes の束が 2 つ `NotImported` になる場合（原本と取込み後の file が同じ bytes であること〈SD-23。2026-10-31 に日報の 3 系列の 2 つの束で確かめた〉が外れ、CV17 の取込みも使った場合）、先に取り込んだ方の後のもう一方は §37.3 手順 8 の BIZ-08-D4 で止まる。

**BIZ-08-D3（SD の候補の規則）**:

- 決定: SD の `XZ` と `XZ_BKUP` の両方を窓の範囲で読み、精算ごとの束を中身の hash と精算回数で取込み済みと照らす。形の外れた file・そろわない束・名前の規則に合わない file は候補にしない（読まない、または読んでも取り込めない状態で示す）。
- 理由: 精算の分は、アプリが取り込んだ後に `XZ_BKUP` へ移しても（BIZ-08-D11、§37.12。改名だけで bytes を変えない）、CV17 の取込みを誰かが続けても、`XZ` か `XZ_BKUP` のどちらかにある（列挙と読取りの IO-09 は SD を書き換えない。IO-09-D3）。`XZ_BKUP` の file は `EcrDatas` と同じ bytes（SD-22）なので、`EcrDatas` から取り込み済みの分は hash で `Imported` になる。取込み前の原本と取込み後の file が同じ bytes であることは 2026-10-31 に日報の 3 系列の 2 つの束で確かめた（SD-23）。いつか違う bytes になっても、SD から取り込む束は 3 本とも精算回数が読めてそろう束だけなので（BIZ-08-D6）、後から来た方は同じ精算回数の照合（BIZ-08-D4）で止まる。
- 棄却案: file 名・接尾字・連番で取込み済みを決める（SD-08、IO-09-D2）、`XZ` だけを読む（CV17 の取込みを使った日の分を落とす）、窓を設けず全期間を読む（毎回全期間の Z を読む）、選んだ候補を preview の時にもう一度 SD から読む（SD を preview の間ずっと差しておく必要があり、読み終えたらレジへ戻せない）。
- 再検討: CV17 の日次の取込みを店がやめたと確かめられたとき（`XZ_BKUP` の窓を狭められる）。

**BIZ-08-D6（SD の経路は精算回数のある束だけを取り込む）**:

- 決定: SD の経路（scan の候補と、そこから入る preview・commit）では、3 本とも精算回数が読めて値がそろう束（`settlement_no` が `Some`）だけを取り込める。`None` の束は scan で `Unreadable`、preview（§37.3 手順 4）と commit（§37.4 手順 2a）で `ImportError`（固定の文）にする。手で選んだ束の扱い（`None` も取り込める）は変えない。
- 理由: `None` の束を SD から取り込むと DB の `settlement_no` が NULL になり、後で CV17 が移した別の bytes・精算回数ありの同じ精算が、hash でも BIZ-08-D4 でも止まらず、同日追加の確認だけで二重に保存される。SD にあるのはレジの原本で CV17 の書出し（layout B）ではなく、`XZ_BKUP` の Z は全件が layout A の形だった（SD-24）ので、正規の SD の束は止まらない見込み（取込み前の `XZ` の原本も 3 本とも精算回数が読めてそろい、取込み後の `XZ_BKUP` の同じ file と同じ bytes だった。同じ日の 2 つの束の 6 組、2026-10-23・10-31、29 §29.7.2 の SD-23）。
- 棄却案: `None` の束も SD から取り込み、後の照合を対象日と合計の一致で行う（同じ日の 0 円の精算などで誤る）、`None` の束を警告つきで取り込む（利用者が確認すると二重になりうる）、scan だけで止める（preview・commit に別の経路で来た cache を通す）。
- 保証の範囲: 手で選んだ `None` の束（layout B、D-111 より前の取込み）は照合されないので、同じ精算の SD の束と別の bytes なら同日追加の確認で通りうる（D-111 の Guarantee range。layout B は CV17 の明示書出しだけが作り、店は基本使わない）。
- 再検討: 店の CV17 の取込みが原本の中身を書き換えると分かったとき（原本の精算回数が読めない・値が違う可能性があるので、BIZ-08-D4 と本 guard を見直す。2026-10-31 の比較〈29 §29.7.2 の SD-23〉では書き換えていなかった）。

**BIZ-08-D5（読んだ原本の写しを PC に残す、owner 決定 2026-10-06）**:

- 決定: SD から読んで取り込む束の 3 本を、commit の TX の前にアプリのデータ folder の `pos-sources/casio-sr-s4000/sd/` の下へ SD の相対 path を保った名前で書く（IO-10）。commit で書くのは取り込む束だけで、scan が読んだ候補を全部は書かない（scan の中の片付けが、移す組の file を移す前に写すのは BIZ-08-D11、§37.12 手順 3a）。写しを書けなければ取り込まない。
- 理由: 原本は SD にも残る（取り込んだ後に `XZ_BKUP` へ移っても同じ bytes。§37.12）が、SD は静電気等で消えることがあり、CV17 をやめると PC 側に写しが無くなる。取り込んだ精算ごとに PC 側に原本の bytes があれば、日報の行の根拠を後から確かめられる。写しの無い取込みを作らないため、写しの失敗で止める（取込みは SD の file を動かさないので、直してから同じ preview かもう一度読んで取り込める）。TX が失敗して写しだけが残っても、同じ bytes の写しなので害は無く、次の commit では `written: false` になる。
- 棄却案: scan の時に読んだ全部を書く（取り込まない束・読めない file まで残る）、写しの失敗を警告にして取り込む（写しの無い取込みができ、利用者が警告を見落とすと気づけない）、commit の TX の後に書く（DB は取込み済みなのに写しが無い状態ができる）。
- 保証の範囲: 写しは D-111 の後に取り込んだ SD の file だけ（SD の候補からの束と、手で選んだ file のうち自動で見つけた SD の root の下にあるもの〈§37.3 手順 1a〉）。PC 上の file を手で選んだ束（`EcrDatas` 等、すでに PC にある file）は写さない。SD が固定 disk として見える reader では自動で root を見つけないので、その SD の file を手で選ぶと PC 上の file として扱われ、写しも BIZ-08-D6 も効かない（SD を読む経路は「場所を選ぶ」で使える。UI-07-D15）。SD の上の file を選んだ後、preview の前に SD を抜いたときは、その file が見つからないので §37.3 手順 1a (iii) で止まり、PC 上の file としては通らない。preview の後に SD を抜いても、cache の bytes と `sd_relative_path` で写しを書くので外れない。写しは DB の backup（[71](71-mnt-backup.md) の `VACUUM INTO`、DB の 1 file だけ）に入らず、restore は写しを変えない（レシート画像と同じ扱い）。restore で DB が戻ると、DB に無い取込みの写しが残ることがあるが、写しは原本の bytes で、取込みの状態は DB が正本。写しは TX の前（§37.4 手順 2b）に書くので、その後の TX の中の検査（手順 4 の同じ束の取込み済み、手順 4a の BIZ-08-D4、手順 5 の同日の取込みの変化）や INSERT の失敗で取り込まなかった束の写しも `pos-sources/` に残りうる。どの写しが取り込んだ束のものかは、DB の `source_files_json` の `copy_path` が正本で、`pos-sources/` に file があることは取り込んだことを意味しない。

**Z004 と EJ への引継ぎ**（2026-10-16 に D-118 で改めた）: Z004 は §37.10 の一括取込み（(B)、D-172）が、IO-09 の列挙と読取り、同じ窓と scan の snapshot の `z004_files` から 32 の preview と確定を呼ぶ。取込み済みの見分けは、Z004 は file の hash（一括の対象は取り消した分も含めて同じ hash の取込みの無い file。§37.10 手順 1 (b)）と、machine_no・精算回数の照合（[32](32-biz-csv-import-service.md) の「計数の置き場と在庫の求め直しの契約」。同じ精算の別の版は取り込まず、精算回数の無い file は取り込まない）で行う。EJ の読取りと取込み済みの見分け（記録の番号。file の hash では見分けない）は §37.10 の「§37.9 に足すもの」(A) と §37.11。D-116 の全数読取り（`pos_source_scans`・`first_scan_id`・置き場の識別子・読取りの排他）は D-118 で置き換えたので作らない。Z004・日報・EJ を SD から一度に取り込む形（repo 外の回答台帳 TD-265）と EJ の控えの閲覧（TD-264）の設計は §37.10・§37.11（D-121）が決めた。

### 37.10 SD の締めの一括取込み（BIZ-08-D7・D8・D10、D-121）

回答をscan token・file hash・物理行の組に結ぶ。対象の増減・候補の変化・JAN訂正に伴う確認対象の変化（[32 §15](32-biz-csv-import-service.md)、TD-1367、未実装）は再読取り、疑いだけなら各Z004の確定TXで32 §15.4を適用し読み直さない。日報→Z004→EJ、fileごとの原本の写し→確定の順。決められない行等の部分取込みも後続へ進む。手順3の業務拒否はSkipped、確定失敗はFailedで残りはNotAttempted。先に成功した結果は保持する。

本節と §37.11 は D-121 の設計。日報と EJ の分（(A)）は (A-1) の runtime（Plan Packet `docs/plans/2026-11-20-sd-bulk-ej-runtime-a1.md`。`src-tauri/src/biz/daily_report_import_service/bulk.rs`・`ej.rs`・`scan.rs`）で実装した。Z004 の分（(B)。下の (B) の印の field・variant と手順 1 (b)・手順 3）は (B) の runtime（Plan Packet `docs/plans/2026-11-26-z004-sd-bulk-b.md`。同じ 3 file）で実装した。§37.3〜§37.9 の D-111 の契約は書き換えない。§37.9 の snapshot と CMD-12 の scan に足すものは下の「§37.9 に足すもの」に置く。

**関数要求**: 1 回の SD の読取り（§37.9 の scan）で見つけた取り込める日報の束・Z004・EJ を、利用者の 1 回の操作でまとめて取り込む（CV17 の代替、repo 外の回答台帳 TD-265）。各項目は今の取込みの関数（日報は §37.3・§37.4、Z004 は [32](32-biz-csv-import-service.md) の D-118 の新契約、EJ は §37.11）をそのまま順に呼び、項目ごとの結果を返す。

**シグネチャ**:

```rust
fn commit_register_sd_bulk_import(
    conn: &mut DbConnection,
    snapshot: &DailyReportSdScanSnapshot, // §37.9 の snapshot（下の「§37.9 に足すもの」を含む）
    answers_by_file: &[FileAnswers],      // （③）file の hash ごとの選ぶ行への回答。FileAnswers { file_hash, answers: Vec<RowAnswer> }（回答の形は 32 §15.2）
    app_data_dir: &Path,                  // 写しの置き場所（BIZ-08-D5、IO-10）
    today: NaiveDate,                     // CMD が渡す PC の今日（(B)。32 の preview と確定の `today`〈知らせ〉に YYYY-MM-DD で渡す）
) -> Result<RegisterSdBulkResult, BizError>
```

**型**:

```rust
// §37.9 に足すもの（(A)・(B) とも実装済み。SD 直読みの runtime の契約は変えない）
// (A) §37.9 の scan は手順 9 の後に、IO-09 で EJ を読む（`XZ` 直下は全部、`XZ_BKUP` は窓の中。上限は手順 5 と同じ）。
//     手順 10（Z004 の読取り）は EJ の後に行う（順は結果を変えない）。
//     読めた file は全部 ej_files に入れ、`Io`・`TooLarge` で bytes を得られなかった file は名前だけを ej_unreadable_files に入れる。
//     `InvalidPath` は手順 5 と同じく全体の失敗。形の検査は scan でしない（§37.11 手順 1 の 1 か所だけで行う）。ej_files で §37.11 plan_ej_records を呼ぶ
// (A) IO-09 の bytes を受ける純関数 `measure_register_sd_shape(bytes: &[u8]) -> RegisterSdShape`（29 §29.7.6 手順 3）を、
//     §37.11 手順 1（SD の EJ と手で選んだ EJ）も共用する（形の測り方を 2 本にしない）
// DailyReportSdScan（wire）に足す field:
//   ej: Option<RegisterSdEjSummary>, // (A) ej_files と ej_unreadable_files がどちらも空なら None
//   z004_new_count: i64,             // (B) z004_files（下。まとめた後）のうち、§37.10 手順 1 (b) の一括の対象の数（一括が項目を決めるのと同じ関数で数える。32 の新契約の検査は scan で回さない）
//   z004_unreadable_count: i64,      // (B) z004_unreadable_files の数（55 UI-07-D17 のボタンの条件と一覧の文。EJ の unreadable_file_count と同じ役）
// DailyReportSdScanSnapshot に足す field:
//   ej_files: Vec<SdSourceFile>,       // (A) 上で読めた EJ（形の検査の前）
//   ej_unreadable_files: Vec<String>,  // (A) 上で bytes を得られなかった EJ の file 名（相対 path の最後の要素。一括取込みの結果で名指しする）
//   z004_files: Vec<SdSourceFile>,     // (B) 手順 10 で読んだ Z004 を相対 path つきで持つ（PLU の照合の後も残す）。同じ bytes の file は
//                                       //     §37.9 手順 6 と同じ規則（束を file に、bundle_hash を file の hash〈32 の `file_hash`〉に、
//                                       //     Z001 の相対 path を file の相対 path に読み替える）で 1 つにまとめる
//   z004_unreadable_files: Vec<String>, // (B) 手順 10 で除いた Z004（`Io`・`TooLarge`・形の外れ）の相対 path（IO-09 の relative_path）。
//                                       //     EJ の読めなかった file と同じく一括取込みの結果で名指しする（下の手順 3）。bytes が無く同じかを
//                                       //     比べられないので、まとめずに 1 本ずつ数える
struct RegisterSdEjSummary {
    new_count: i64,             // plan_ej_records の new_records の数（保留した記録を含まない）
    held_count: i64,            // plan_ej_records の held_count（55 UI-07-D17 のボタンの条件と保留の文）
    conflict_count: i64,        // plan_ej_records の conflict_count
    unreadable_file_count: i64, // ej_unreadable_files の数 + plan_ej_records の unreadable_files の数
}
struct SdSourceFile {
    sd_relative_path: String, // IO-09 の RegisterSdEntry.relative_path
    bytes: Vec<u8>,
}

struct RegisterSdBulkResult {     // BIZ の内部の型。wire は 45 §45.6c の RegisterSdBulkResponse（CMD が変える）
    items: Vec<RegisterSdBulkItem>, // 処理の順（日報 → Z004〈(B)〉 → EJ）。止まったかは Failed の item の有無で決まる
    z004_new_count: i64,            // (B) 処理の後に、手順 1 (b) と同じ判定で snapshot の z004_files を数え直した残りの数（55 UI-07-D17 が表示を合わせる）
    retry: Option<RetryKind>,       // （③、TD-1247 (2)）止まったときのやり直し方。確定の前に全体を拒んだ（手順 0）か、項目が Failed で止まったときだけ Some
    committed_z004_hashes: Vec<String>, // （③、TD-1247 (3)）この押下で ImportedZ004 になった Z004 の file_hash。CMD-12 が同じ読取りの cache に足す
}

enum RetryKind {                    // wire は snake_case の文字列（`reread`・`press_again`）。55 UI-07-D17 は値で案内を選ぶ
    Reread,                         // SD を読み直す: 対象の増減・回答が読取りの選ぶ行と合わない・候補の変化（`BizError::PreviewChanged`）
    PressAgain,                     // 同じ読取りのまま、もう一度押す: 写しの失敗・DB の失敗ほか（`retry_of` が PreviewChanged 以外をこの値にする）
}

struct RegisterSdBulkItem {
    source: RegisterSdBulkSource,
    outcome: RegisterSdBulkOutcome,
}

enum RegisterSdBulkSource {         // wire は `type` で分ける tagged enum（45 §45.6c）
    DailyReport { candidate_key: String, report_date: Option<String> }, // report_date は手順 1 (a) の parse の値（parse の失敗は None）
    Z004 { sd_relative_path: String, settlement_date: Option<String> }, // (B)。settlement_date は手順 1 (b) の parse_z004 が Ok の file の ParseResult.settlement_date（YYYY-MM-DD）、ほかは None
    Ej,                                 // EJ の file 全部で 1 項目。ej_files と ej_unreadable_files がどちらも空なら項目を作らない
}

enum RegisterSdBulkOutcome {
    ImportedDailyReport(DailyReportImportResult),
    ImportedZ004(ImportResult),          // (B)。32 の新契約の知らせと要再確認の一覧を含む
    ImportedEj(EjImportResult),          // §37.11。新しい記録が 0 件でも ImportedEj（件数で示す）
    Skipped { message: String },         // 業務の検査で取り込まない（scan で読めなかった Z004 を含む。手順 3）。message は各 BIZ の固定の文のまま
    NeedsIndividualConfirmation,         // 日報の同日追加の確認が要る（BIZ-08-D8 の外）
    Failed(BizError),                    // 確定の段の失敗。ここで止まる。CMD が 45 §45.7 の変換を当てて wire の文にする
    NotAttempted,                        // 止まった後の項目
}
```

**処理ステップ**:

0. （③、TD-1247 (3)）何も確定する前に、手順 1 (b) の今の対象の hash の集合を、読取りの時の対象（`snapshot.z004_target_hashes`）から、その読取りで確定した hash（`snapshot.committed_z004_hashes`）を引いた残りと比べる。あわせて回答（`answers_by_file`）を残りの file ごとにまとめ、各 file の回答の行番号の集合が、読取りの時のその file の選ぶ行（`snapshot.z004_unresolved`）の行番号の集合とちょうど同じかを見る。残りに無い hash（確定した file・読取りに無い file）への回答、同じ hash の重複、回答の欠けか余りがあるか、対象の集合が違えば、何も確定せずに `items` を空、`retry` を `Reread` にして返す（項目の結果は作らない）。確定した hash を引くのは、1 本目が確定した後の押し直しが、対象が減ったという理由で拒まれないため。BIZ は状態を持たず、確定した hash は引数の snapshot で受ける。
1. 項目を並べる。順は (a) → (b) → (c)。(a) と (b) の中は、下の鍵の昇順に並べ、鍵の等しい項目どうしは「同じ鍵の順」で決める。
   - (a) 日報: `snapshot.files_by_candidate` の束（§37.9 の `NotImported`）。鍵は IO-07 `parse_daily_report_bundle`（純関数、DB を見ない）で取った中身の (`report_date`, 精算回数)（SD の束は精算回数を持つ。BIZ-08-D6）。parse の失敗した束は先頭に置き（その束どうしは鍵が等しいとみなす）、手順 2 の §37.3 で Skipped になる。§37.3 は並べるために先に呼ばない（同じ日の 2 つ目の束の cache が 1 つ目の確定の前の同日の一覧を持ち、§37.4 手順 5 で止まるため）。
   - (b) Z004（runtime B）: `snapshot.z004_unreadable_files` の各 file を先頭に置き（その file どうしは鍵が等しいとみなす。手順 3 で Skipped）、続けて `snapshot.z004_files` のうち一括の対象の file。一括の対象は、何も確定する前に今の DB で決める（scan の後に入った取込みも拾う）。次のどれかに当たる file は項目にせず、結果にも数にも出さない（D-172。owner の決定 TD-922・TD-924・TD-925）: (i) 同じ hash の取込みが状態に依らず 1 件でもある（24 §14.6a `exists_csv_import_by_file_hash`。取り消した取込みを含む。入れ直しは Z004 タブ）、(ii) IO-02 `parse_z004` が `Ok` で、精算日が 32 §15.3 手順 2a と同じ暦の検査（`NaiveDate::parse_from_str(.., "%Y-%m-%d")`）を通り、最初の商品の登録日（20 §2.3 `find_first_product_created_date`）以前（登録日の精算も飛ばす）、(iii) 商品が 0 件（`None`）で、`parse_z004` が `Ok` で精算日が暦の検査を通る。`parse_z004` の `Err` の file と暦に無い精算日の file は境と比べず今どおり項目にし、32 の拒否の文で名指しする（読めなかった file は上の先頭の項目）。Z004 タブ（32 の `parse_and_validate`）にはこの規則を当てない。対象の判定の DB の読取りが失敗したら、何も確定せずに関数の `Err` にする（手順 5）。鍵は IO-02 `parse_z004`（純関数、DB を見ない。[23](23-io-z004-parser.md)）の `settlement_metadata.settlement_no` を [33 §16.3](33-biz-plu-export-service.md) 手順 1 と同じく 10 進の整数（ASCII の数字だけで `i64` に収まる値）として読んだ値。file 名からは取らない（名前は列挙と組分けの手がかりにだけ使い、精算回数を名前から推測しない。IO-09-D2）。`parse_z004` の `Err` の file と、`settlement_no` が無いか整数として読めない file は読めなかった file の後に置き（その file どうしは鍵が等しいとみなす）、手順 3 の 32 の preview で Skipped になる。 scan時の対象とこの時点の対象をhash・fileごとに照合し、増減なら書込み前に再読取りへ戻す。
   - (c) EJ: `snapshot.ej_files` か `snapshot.ej_unreadable_files` が空でなければ、その全部を 1 項目（`RegisterSdBulkSource::Ej`）。どちらも空なら EJ の項目を作らない。
   - 同じ鍵の順（(a) と (b) の共通）: `XZ` にある項目（日報は束の file の、Z004 はその file の `sd_relative_path` の最初の要素が `XZ`）を先にし、最後に日報は `candidate_key` の辞書順、Z004 は `sd_relative_path` の辞書順にする。鍵の等しい 2 つは、SD-23 が外れて同じ精算の別 bytes が `XZ` と `XZ_BKUP` にある場合で、先の項目が入り、後の項目は日報は BIZ-08-D4、Z004 は 32 の新契約の表の 4 で Skipped になる。`files_by_candidate` は HashMap で、`z004_files` は SD の列挙の順なので、この順を決めないとどちらが入るかが実行ごとに変わる。`XZ` を先にするのは §37.9 手順 6 と同じ理由（レジが書いた原本の置き場所）。
2. 日報の各束（並べた順に 1 束ずつ、前の束の確定の後に）: §37.3 `parse_and_validate_daily_report`（3 本を `sd_relative_path` つき・`source_path` 無しで渡す）を呼ぶ。`Err(BizError::DatabaseError)` は `Failed(err)` にして止める。ほかの `Err`（`ImportError`・`IdempotencyConflict`・`ValidationFailed`）は Skipped（message は BIZ の文のまま）にして次へ進む。`Ok` で `AlreadyImported` は Skipped（`取込み済みです`）、`AdditionalImportConfirmationRequired` は NeedsIndividualConfirmation にして次へ進む。`NoDuplicate` はすぐに §37.4 `commit_daily_report_import(conn, cached_preview, false, app_data_dir)` を呼び、`Ok` は ImportedDailyReport、`Err`（`SourceCopyFailed`・`DatabaseError`・TX の中の再検査の `ImportError`・`IdempotencyConflict` を含む全て）は `Failed(err)` にして止める。
3. Z004 の各 file（runtime B、1 file ずつ。source は `Z004 { sd_relative_path, settlement_date }`）: `z004_unreadable_files` の file は呼ばずに Skipped（`読めないファイルでした。SD を差し直してもう一度読むか、「商品別CSV取込み（Z004）」のタブで PC の写しを選んでください`）にして次へ進む（scan で bytes を得られなかった file も、EJ と同じく一括取込みの結果で名指しする。TD-310）。手順 1 (b) で並べた一括の対象の file は [32](32-biz-csv-import-service.md) の `parse_and_validate`（`CsvParseAndValidateRequest { file_bytes, filename: 相対 path の最後の要素, today }`）を呼ぶ。業務の拒否の `Err`（32 の新契約の表の拒否と重複の拒否の `ImportError`・順 4 の `SettlementConflict`）は Skipped（message は BIZ の文のまま。`SettlementConflict` は `message`）にして次へ進む。`DatabaseError` とそれ以外の `Err` は `Failed(err)` にして止める（手順 2 と同じ形）。通れば IO-10 `save_pos_source_copy(app_data_dir, sd_relative_path, bytes)` で写しを書き（BIZ-08-D5 の引継ぎ。失敗は `Failed(BizError::SourceCopyFailed(kind))` で止め、DB を変えない）、この file hash の回答、`snapshot.z004_rows_by_hash` の元行と候補集合、個別取込みと同じ `CachedSettlement`（[32 §15.2](32-biz-csv-import-service.md)）を 32 §15.4 に渡す。各 Z004 の確定 TX で書込み前に物理行ごとに現在の候補集合と照合し、違えばその file は書き込まず `Failed(BizError::PreviewChanged)` で止め、SD の再読取りに戻す（`z004_rows_by_hash` にその hash が無いときも同じ）。一致すれば §15.4 に従って確定し、対象IDにレジの精算日時を保存する。`Ok` は ImportedZ004（その file の hash を `committed_z004_hashes` に足す）、`Err` は `Failed(err)` にして止める。
4. EJ の項目があれば: §37.11 `import_ej_records(conn, files, app_data_dir)`（`snapshot.ej_files` の各 file を `EjSourceFile { filename: 相対 path の最後の要素, sd_relative_path: Some(..), bytes }` にする。空でも呼ぶ）。`snapshot.ej_unreadable_files` を手順 1 の `unreadable_files` の前に足してから操作ログ（§37.11 手順 5）と結果を作り、`Ok` を ImportedEj にする（scan で読めなかった file も一括取込みの結果で名指しし、操作ログの `unreadable_file_count` も画面と同じ数にする）。`Err`（`SourceCopyFailed`・`DatabaseError`）は `Failed(err)`。
5. 止まったら、残りの項目（EJ の項目を含む）を NotAttempted にして返す。`retry` は最初の `Failed` の `BizError` に `retry_of` を当てた値（`PreviewChanged` は `Reread`、ほかは `PressAgain`。message の文字列で分けない。日報の 1 件ずつの確定で CMD-12 が preview の cache を消すかも同じ関数で決める、45 §45.4 手順 7）で、止まらなければ None。関数の `Err` は snapshot の形の内部の誤りと、手順 1 (b) の一括の対象の判定の DB の読取りの失敗（何も確定する前）だけで、項目の失敗は `Ok` の中の outcome で返す。結果の `z004_new_count` は全項目の後に手順 1 (b) と同じ判定で数え直す（数え直しの読取りが失敗したら、確定した項目の結果を返すために処理の前の対象の数を入れる。多めに出ても押せて何も入らない側に倒れるだけ。45 §45.6c）。
6. 各項目の操作ログは呼んだ関数が今どおり書く（日報の `daily_report_import`、Z004 の取込みのログ、EJ の `ej_import`）。一括の操作そのもののログは足さない。

**BIZ-08-D7（締めの一括取込みの順・TX・失敗）**:

- 決定: 項目ごとに今の関数の TX で確定し、全体を 1 つの TX にしない。順は日報 → Z004 → EJ、それぞれの中は精算の順（古い方から）。業務の検査で取り込めない項目（拒否・取込み済み・同日追加の確認が要る）は飛ばして続け、確定の段の失敗（DB の失敗・写しの失敗・TX の中の再検査で状況が変わった）で止める。止まる前に確定した項目は残る。
- 理由: 日報・Z004・EJ は互いに依らない記録で、どれも今の関数が 1 項目 1 TX で確定し、項目ごとに取り消せる（日報は D-071 の per-import の取消、Z004 は D-118 の SPEC-STK-CNT-D7、EJ は取り消すものが無い）。全体を 1 TX にすると、写し（TX の前に書く、BIZ-08-D5）と Z004 の求め直しを 1 つの TX へ組み直すことになり、1 項目の拒否でその日の全部が入らない。飛ばして続けるのは、拒否が次の読取りでも同じに起きる種類（同じ精算の別の版、レジの番号が合わない、日付と番号の順が合わない）で、止めると以後の項目と EJ が毎回入らなくなるため。確定の段の失敗で止めるのは、同じ原因（容量不足・DB）で続く項目も失敗するため。古い精算から入れるのは、Z004 の欠けの知らせと順の検査（32 の新契約の表の 5）が、取り込み済みの精算との比べで決まるため（新しい方から入れると、入れ終わるまで欠けの知らせが途中で出る）。
- 棄却案: 全体を 1 TX にする（上の理由）。どの失敗でも続ける（容量不足で全項目が同じに失敗し、結果が長くなるだけ）。業務の拒否でも止める（拒否される項目が 1 つ残ると、以後の項目と EJ が毎回入らない）。同じ精算の日報と Z004 を名前で組にして並べる（Z004 の精算回数は日報と別に進み〈backlog の実測と POS 系列の対応の入力 3〉、Z004 と日報の名前の組は確かめていない）。
- 保証の範囲: 確定した項目は、それぞれの今の取込みと同じ記録・同じ取消の経路を持つ。項目の中の途中の状態は残らない（各関数の TX）。TX の前に書いた写しが残っても、同じ bytes の写しで害は無い（次は `written: false`）。対象や候補が変われば SD を読み直す。それ以外のやり直しは同じ scan（30 分以内、CMD-12 の scan cache）も使える。確定済みの項目は日報が `AlreadyImported`、EJ が記録の番号で、飛ばすか数えるだけになり、Z004 は同じ hash の取込みがあるので項目を作らない（手順 1 (b) の (i)）。TX の中の再検査で拒まれた項目は、読み直すと一覧で取り込めない状態に出る。
- 再検討: 同じ精算の日報と Z004 を 1 つの単位で扱う要件が出たとき。1 回の締めで項目が多くなり、1 項目ずつの確定が遅いと分かったとき。

**BIZ-08-D8（日報の同日追加の確認を精算回数の照合で置き換える）**:

- 決定: §37.3 手順 8 の「`report_date` が同じ別 completed import あり → AdditionalImportConfirmationRequired」を次に置き換える。この束の `settlement_no` が `Some` で、同じ `report_date` の active な completed import（手順 8 の同日の全件）が全て `settlement_no` を持つなら `NoDuplicate`（追加の確認なし）。値の等しいものは同じ手順 8 の BIZ-08-D4 で先に止まっている。それ以外（この束の `settlement_no` が `None`、または同じ日に `settlement_no` が NULL の import が 1 件でもある）は今どおり `AdditionalImportConfirmationRequired`。NULL の有無は §37.3 手順 8 が取得済みの同じ日の一覧（24 §14.18 `find_daily_report_imports_by_report_date` の行。行の `DailyReportImport` は `settlement_no` を持つ〈24 §14.2〉）で決め、専用の照会を足さない（一覧は `status = 'completed'` だけなので、取り消した取込みは数えない）。SD の経路と手で選んだ経路で同じ規則（値の有無で決め、経路で分けない）。`same_date_imports`・`active_same_date_import_ids` と §37.4 手順 5 の TX の中の同日の再検査は変えない（preview の後に同じ日の取込みが増えたら止まる）。
- 理由: D-071 の確認は、bytes の違う同じ内容の file（復旧用の書出し等）の二重の計上を利用者が見つけるための残りの守りだった。精算回数がそろう束どうしなら、同じ精算の別の bytes は BIZ-08-D4 が拒み、精算回数の違う束は別の精算である（Z001 / Z002 / Z005 の精算回数は一緒に進み〈D-104〉、日計明細の精算票の題の末尾と 1 対 1 で、使い始めの後は重複が無い〈backlog の実測と POS 系列の対応の入力 1・3・5〉）。確認を残すと、締めの後に売ってもう一度精算した日（店で月に数回、repo 外の回答台帳 TD-279）に、一括取込みが毎回止まる。Z004 の側は D-118 が同じ形に置き換えた。
- 棄却案: 確認を全部残す（上の理由）。確認を全部外す（`settlement_no` が NULL の取込み〈D-111 より前・layout B〉とは別の精算かを決められない）。精算回数の大小で順を検査する（日報は在庫に効かず、順の食い違いを拒む理由が無い。レジの初期化は BIZ-08-D4 と Z004 の側の検査が拾う）。
- 保証の範囲: 精算回数が戻り、同じ日に同じ回数の別の精算が起きた場合は BIZ-08-D4 が拒む（安全側）。別の日に同じ回数が出ても、別の精算として入る（正しい）。`settlement_no` が NULL の取込みが同じ日にある間は確認が残る。
- 再検討: 精算回数を読めない日報が SD に現れたとき。日報の精算回数の重複が観測されたとき。

**BIZ-08-D10（CV17 の取込みとの併存と、`XZ_BKUP` へ移す lane を妨げない約束）**:

- 決定: 店が CV17 の取込みを続ける間（Z は D-149 (7) の確かめが済むまで毎日、EJ は EJ の取込み〈§37.11〉が入るまで月末）、同じ精算を CV17 とアプリの両方が読む前提で、次の表のとおり二重に数えない。一括取込みは SD に書かない（SD の上の file を動かすのは「SD から読む」の中の片付けだけ。BIZ-08-D11、§37.12）。

| 資料 | CV17 が先に移した後に読む（今の順） | アプリが先に読み、後で CV17 が移す | 守り |
|---|---|---|---|
| 日報 | `XZ_BKUP` の束を読む。前日までに入れた分は同じ hash で `Imported` | 次の読取りで `XZ_BKUP` の同じ束が同じ hash で `Imported` | hash と BIZ-08-D4（SD-23 が外れて bytes が違っても精算回数で止まる） |
| Z004（runtime B） | 同じ | 同じ | hash と 32 の新契約の表の 4（同じ machine_no・精算回数の別の hash を拒む） |
| EJ | 月末までは `XZ` 直下の伸びる file、月末の CV17 の取込みの後は `XZ_BKUP` の file を読む | 同じ記録が `XZ` と `XZ_BKUP` の両方に出る | 記録の番号（§37.11）。file の hash・名前では見分けない |

- (b) の lane への約束: 取込み済みかは中身（日報は active な〈completed の〉取込みの束の hash と各 file の hash〈`source_files_json`〉、Z004 は active な〈completed / completed_partial の〉取込みの hash、EJ は記録の番号と文）で決め、SD の上の名前・置き場所に依らないので、(b) が file を移しても見分けは変わらない。(b) は、移す file が取込み済みかをこの記録で決められる。EJ の file の全記録の番号と文が保存済みと一致するのは、§37.11 `plan_ej_records` をその file だけに当てて `new_records` が空・`conflict_count` が 0・`held_count` が 0・`unreadable_files` が空のときだけ（比べ方を 2 本にしない。保留した記録〈§37.11 手順 2〉は plan の新しい記録に入らないので、`held_count` を見ないと `[保存済み, 未保存の最後の記録]` を一致と誤る）。伸びうる file（§37.11 手順 2 の判定。`XZ` 直下の `EJyymmdd.TXT`）は最後の記録が未保存なら `held_count` が 1 以上で、この条件を満たさない。保留した記録をいつ確定し、移す操作とどちらを先にするか（移してから `XZ_BKUP` の file として取り込む、等）は (b) が決める（backlog の申し送り）。conflict を含む `XZ` 直下の EJ も同じく移せず `XZ` に残り続けるので、その扱い（移さずに知らせる等）も (b) が決める。EJ の取込み（§37.11）が入る前に (b) を入れるなら、EJ の file は移さない（移すと CV17 と違い、アプリが控えを持たないまま `XZ` から消える）。
- 理由: CV17 の取込みの有無・順でアプリの結果が変わらないようにする。D-111 の運用の制約と (b) の lane の設計（`_nnnn` の改名・途中の失敗）を本 lane で先取りしない。
- 保証の範囲: アプリが先に読み、CV17 の取込みで原本の bytes が変わった場合（SD-23 の前提が外れた場合）も、日報・Z004 は精算回数で止まり、EJ は記録の文が違えば保存済みを上書きせず知らせる（§37.11 の conflict）。
- (b) の lane の答え（D-149、§37.12 BIZ-08-D11）: 日報の 3 系列は上の約束のとおり各 file の hash で決め、同じ精算の名前の組の Z001・Z002・Z005 の全部が当たるときだけ組ごと移す（一部だけを移すと束が割れる）。Z004 は取込み済みでなく、その組に付けて一緒に移す（D-149 の Why。owner の決定 TD-576 の J1。Why の「Z004 の取込みが main に無く」は (B) の後は当たらないが、片付けの規則は変えない。D-172）。EJ は EJ の取込み（§37.11）の前なので移さない（上の約束の最後の文のとおり）。保留した記録の確定と移す順、conflict を含む EJ の扱いは、EJ を片付けの対象へ足すときに決める（D-149 の Revisit）。

### 37.11 EJ の記録の取込みと閲覧（BIZ-08-D9、D-121）

取込み（`plan_ej_records`・`import_ej_records`、手順 1〜5）は (A-1) の runtime（`src-tauri/src/biz/daily_report_import_service/ej.rs`）で実装した。閲覧（`list_ej_records`・`find_ej_records_by_no`・`get_ej_record`、下の「処理ステップ（閲覧）」と UI-09c）は (A-2) の runtime（Plan Packet `docs/plans/2026-11-24-ej-receipts-a2.md`、同じ `ej.rs`）で実装した。

**関数要求**: EJ の file（SD の `XZ` 直下・`XZ_BKUP`、または利用者が選んだ file）を IO-08 `parse_ej` で記録に分け、まだ保存していない記録の文を `ej_records`（[pos-tables](../db-design/pos-tables.md) の「SD の一括取込みと EJ の控えの契約」）に保存する。保存した記録を日付と記録の番号で引き、レシートの控えとして見せる（UI-09c、[SCREEN_DESIGN](../SCREEN_DESIGN.md) の「レシートの控え画面」）。EJ は在庫に使わない（ADR SPEC-STK-CNT-D11）。

**シグネチャ**:

```rust
fn import_ej_records(
    conn: &mut DbConnection,
    files: Vec<EjSourceFile>,
    app_data_dir: &Path,
) -> Result<EjImportResult, BizError>

fn plan_ej_records(conn: &DbConnection, files: &[EjSourceFile]) -> Result<EjImportPlan, BizError> // DB へ書かない。scan の数え（「新しい控え N 件」）と下の手順 1〜3

fn list_ej_records(conn: &DbConnection, date: Option<String>) -> Result<EjRecordDay, BizError> // 以下の 3 つは閲覧（UI-09c）

fn find_ej_records_by_no(conn: &DbConnection, record_no: String) -> Result<Vec<EjRecordRef>, BizError>

fn get_ej_record(conn: &DbConnection, id: i64) -> Result<EjRecordDetail, BizError>
```

**型**（`EjRecordSummary`・`EjRecordDetail`・`EjRecordRef`・`EjNumberGap`・`EjRecordModeCode`・`EjRecordKindCode` は 24 §14.25 の repo が返すので db の module に置き、BIZ は re-export する。置き場は 24 §14.25）:

```rust
struct EjSourceFile {
    filename: String,                 // file 名（path の最後の要素）。表示と、手順 2 の伸びうるかの判定に使う
    sd_relative_path: Option<String>, // SD の scan から来た file だけ Some（写しを書く）
    bytes: Vec<u8>,
}

struct EjImportPlan {                 // 手順 1〜3 の出力
    new_records: Vec<NewEjRecord>,    // 手順 3 (c) の記録（24 の insert の入力）
    files_with_new: Vec<usize>,       // new_records の記録を持つ file の添字（写しを書く file）
    already_count: i64,               // 手順 3 (b) の鍵の数
    conflict_count: i64,              // 手順 3 (a) の鍵の数
    held_count: i64,                  // 手順 3 (d) の鍵の数
    unreadable_files: Vec<String>,    // 手順 1 で外した file の名前（入力の順）
}

struct EjImportResult {               // 手順 5 の出力
    inserted_count: i64,              // 手順 4 で入れた記録の数
    already_count: i64,               // 手順 4 の TX の中でやり直した手順 3 の値（plan の値を写さない）
    conflict_count: i64,              // 同上
    conflicts: Vec<EjConflict>,       // 手順 3 (a) の鍵（4 桁の欄・番号の昇順、先頭 100 件。画面で名指しする。TD-310）
    held_count: i64,                  // 同上
    unreadable_files: Vec<String>,
    gaps: Vec<EjNumberGap>,           // 保存の後の欠け（手順 5）
}

struct EjConflict {
    machine_prefix: String, // 4 桁の欄
    record_no: String,      // 6 桁
    saved: bool,            // その鍵の記録が保存済みか（TX の中の値）。false は同じ呼出しの中の食い違いで、どの文も保存していない
}

struct EjNumberGap {
    machine_prefix: String, // 4 桁の欄
    from_no: String,        // 6 桁（先頭 0 を保つ）
    to_no: String,          // 6 桁。from_no と同じなら 1 つの番号
}

// 有限の値は生成 enum（D-061・D-064）。response だけなので Serialize だけを derive し、wire は snake_case で
// pos-tables の ej_records.mode・kind の CHECK の値と同じ。DB の TEXT からは明示の match で変え、外れた値は変換の失敗
// （DbError → CMD で internal。D-061 (c)。先例 CsvImportStatus、src-tauri/src/db/sales_repo.rs の CsvImportStatus と row_to_csv_import の match）
enum EjRecordModeCode { Normal, Return, Training, Settlement, Inspection, Program, Program1, Program3, Off, Unrecognized }
enum EjRecordKindCode { Sale, Cancelled, CashMovement, Receipt, Settlement, Inspection, Settings, Training, Unclassified }

struct EjRecordSummary {
    id: i64,
    machine_prefix: String,
    record_no: String,          // 6 桁
    printed_at: String,         // `YYYY-MM-DD HH:MM`（記録のまま。手順 1 (iii) で実在の日時と確かめたものだけ）
    kind: EjRecordKindCode,
    mode: EjRecordModeCode,
    total_amount: Option<i64>,  // 円。復元できた取引だけ（手順 2）
}

struct EjRecordDay {
    date: Option<String>,       // 見せる日（YYYY-MM-DD）。記録が 1 件も無ければ None
    prev_date: Option<String>,  // 記録のある前の日
    next_date: Option<String>,  // 記録のある次の日
    records: Vec<EjRecordSummary>, // 記録の番号の順
    truncated: bool,            // 1 日 1000 件を超えた（先頭 1000 件だけを返した）
    gaps: Vec<EjNumberGap>,     // 全期間の欠け
}

struct EjRecordRef { id: i64, date: String }

struct EjRecordDetail {
    summary: EjRecordSummary,
    body_text: String,          // file の bytes を CRLF で分けた行のうち header_line_no と +1 の見出し 2 行と、本文の行（EjLine.text）を、decode したまま（行末の空白を保つ）"\n" でつないだもの
}
```

**処理ステップ（`plan_ej_records`・`import_ej_records`）**: 形の検査 → 伸びうるかの判定と保留 → 番号と文の比べ → 保存 → 結果の数と名指し、の 1 つの筋で、どの出所（SD の scan、手で選んだ SD の上の file、PC の写し）の file も同じ段を通る。`plan_ej_records` は手順 1〜3 を DB へ書かずに行い、`import_ej_records` は手順 1〜5 を行う（手順 3 は手順 4 の TX の中でやり直す）。

1. 形の検査（入力: 各 `EjSourceFile`。出力: file ごとに「記録の列」か「読めない」）。次のどれかに当たる file は名前を `unreadable_files` に入れ、その file の記録を 1 つも使わない（一部だけを使うと、残りが埋まらない欠けに見えるため）。
   - (i) 形: CP932 strict・BOM 無し・CRLF だけでない（IO-09-D4。§37.10 の「§37.9 に足すもの」の IO-09 `measure_register_sd_shape` で測る。scan では測らず、ここだけで測る）。最終改行が無いことだけでは外さない（手順 2 で最後の記録を保留する）。
   - (ii) IO-08 `parse_ej` の `Err`（`Empty`・`DecodeFailed`・`NoRecords`）。BIZ-08-D1 と同じく診断 WARN に code だけを記録する。
   - (iii) 日時: 記録（先頭断片は記録でない）の `printed_at` のどれかが実在の日時でない（`chrono::NaiveDateTime::parse_from_str(printed_at, "%Y-%m-%d %H:%M")` が失敗する。例 `2026-02-30 12:00`・`2026-10-18 24:00`）。IO-08 の見出しの検査（`src-tauri/src/io/ej_parser.rs` の `parse_header` の `date_ok`）は数字と区切りの位置だけを見るので、これらを通す。閲覧（下）が暦日と翌日で引くので、保存の前に止める。診断 WARN に行番号だけを記録する。
2. 伸びうるかの判定と保留（入力: 読めた file の記録の列と `filename`。出力: file ごとの「比べる記録」と「保留した記録」）。
   - 判定: file 名（`filename` を `\`・`/` で分けた最後の要素）が `^EJ\d{6}_\d{4}\.TXT$`（ASCII の大文字小文字を区別しない。畳み込みと数字は ASCII だけで、29 §29.7.5 手順 4 と同じ `(?i-u)`。IO-09-D2 の EJ の名前の規則のうち連番つきの形）に当たれば「伸びない」、それ以外は全部「伸びうる」。出所・`sd_relative_path` の有無・置き場所では分けず、この 1 つの判定だけを使う。
   - 判定の理由: レジが追記するのは `XZ` 直下の `EJyymmdd.TXT` だけで（29 §29.7.2 の SD-03・SD-09）、連番 `_nnnn` は CV17 が `XZ_BKUP` へ移すときに付け（SD-03・SD-11）、その後レジはその file に書かない。名前は写しにも付いて回る（`EcrDatas` は `XZ_BKUP` と同じ相対 path、SD-22）が、SD の上かは手で選んだ file では決められないことがある（SD が固定 disk に見える reader、PC に写した file。§37.3 手順 1a・BIZ-08-D5 の保証の範囲）。名前の規則に当たらない file（名前を変えた写し等）を「伸びうる」に倒すのは、伸びない file を伸びうるとしても最後の 1 件が遅れて名指しされるだけで、逆は書きかけの記録を保存して完全な記録を永久に conflict にするため。scan が読む EJ は IO-09-D2 で `XZ` 直下は連番なし・`XZ_BKUP` は連番ありだけなので、SD の file ではこの判定は置き場所と一致する。
   - 保留: 「伸びうる」file の最後の記録は、診断の有無に依らず保留する（書きかけかを形からは決められない。取引は必須行の欠けで `IncompleteRecord` になるが、設定・領収書・入金などは途中で切れても診断の無い `NoItems` になる。`src-tauri/src/io/ej_parser.rs` の `check_record` の `NoItems`。`IncompleteRecord` は file の途中の記録にも出るので鍵にしない）。「伸びない」file でも、最終改行が無い（parser が最後の行に `MissingFinalNewline` を出す。同 `build_record` の `MissingFinalNewline`）ときは最後の記録を保留する（途中で切れている）。それ以外の記録は全部「比べる記録」。
   - 各記録（比べる記録と保留した記録）を `NewEjRecord` にする: `machine_prefix` = `number_prefix`、`record_no` = `number`、`printed_at`、`mode`・`kind`（IO-08 の `EjMode`・`EjRecordKind` を `EjRecordModeCode`・`EjRecordKindCode` にする。`Unrecognized(_)` は `Unrecognized`。精算票は `settlement_report`・`settlement_completed` も）、`body_text`（`EjRecordDetail.body_text` と同じ作り方）、`total_amount` = 種類が `Sale` で `Restored` のときだけ、`items` の金額の和 + `adjustments` の金額の和（IO-08-D6c の照合の金額と同じ値。照合が合わない記録は `Restored` にならない。正の訂正で取り消した値引きは parser が `adjustments` から外している〈同 `item_region` の `adjustments.pop()`〉ので足さない）。和の絶対値が安全な整数の範囲（2^53 − 1）を超えたら NULL。それ以外の記録（復元できない取引と、取引以外の全ての種類）は NULL。復元できない記録も文は保存する（控えを見るのに明細の復元は要らない。小数の数量の取引もこれに当たる）。
3. 番号と文の比べ（入力: 全 file の比べる記録と保留した記録、保存済みの文〈24 §14.25 `find_ej_record_texts`〉。出力: 鍵〈`machine_prefix`, `record_no`〉ごとに (a)〜(d) のどれか 1 つ。上から順に当てる）。
   - (a) conflict: 1 つの file の記録（保留した記録を含む）に同じ鍵が 2 回以上ある（文が同じでも。観測の外で、IO-08 の構造所見では番号は記録ごとに +1）。または同じ鍵の比べる記録どうしの文が違う（同じ呼出しの別の file。`XZ` と `XZ_BKUP` 等）。または比べる記録の文が保存済みの文と違う。どの記録も保存せず、保存済みも上書きしない。`EjConflict.saved` はその鍵の保存済みがあるか。診断 WARN に番号だけを記録する（文を載せない）。
   - (b) 済み: 比べる記録（同じ文は 1 つにまとめる）の文が保存済みの文と同じ。または比べる記録が無く、保留した記録の文が保存済みの文と同じ。
   - (c) 新: 比べる記録があり、保存済みが無い。その文（同じ文が 2 つの file にあっても 1 つ）を `new_records` に入れ、その記録を持つ file を `files_with_new` に入れる。同じ鍵の保留した記録は使わない（書きかけの版が完全な版を conflict にしない）。
   - (d) 保留: 比べる記録が無く、保留した記録だけがあり、保存済みが無いか保存済みと文が違う。保存しない。保存済みと文が違っても conflict にしない（書きかけと完全な記録の違いかもしれない）。保留は記録を捨てることではなく、次の読取り（SD の scan でも手で選んだ file でも）でその記録はもう一度手順 1〜3 を通る: file が伸びて最後の記録でなくなるか（`XZ` 直下の EJ には普段、次の締めの記録が足される。29 §29.7.2 の SD-09）、移された連番つきの file で読めば、比べる記録として (a)〜(c) で決まる。店の操作は要らない（利用者向けの文は [55](55-ui-csv-import.md) UI-07-D17）。
   - 数: `already_count`・`conflict_count`・`held_count` はそれぞれ (b)・(a)・(d) の鍵の数（記録の数でない。同じ記録が 2 つの file にあっても 1）。
4. 保存（`import_ej_records` だけ。入力: 手順 3 の結果。出力: 入れた記録）。`files_with_new` の file のうち `sd_relative_path` が `Some` のものを、IO-10 `save_pos_source_copy` で TX の前に書く。1 本でも失敗したら DB を変えずに `BizError::SourceCopyFailed` を返す（BIZ-08-D5 と同じ。手で選んだ file は写さない）。TX を始め、手順 3 を TX の中の保存済みの文でやり直し（plan の後に別の取込みが入った場合）、(c) の記録を 24 §14.25 `insert_ej_record` で入れて COMMIT。保存済みは増えるだけ（insert-only）なので、やり直しで鍵が (c) へ移ることは無く、写しの無い記録は入らない。COMMIT の前の失敗は ROLLBACK で何も入れず `DatabaseError` を返す（写しは残るが同じ bytes の写しで害は無い）。
5. 結果の数と名指し（出力: `EjImportResult`）。`inserted_count` は入れた記録の数、`already_count`・`conflict_count`・`held_count` は手順 4 の TX の中の値、`conflicts` は (a) の鍵を 4 桁の欄・番号の昇順に先頭 100 件（`conflict_count` は全件の数）、`unreadable_files` は手順 1 の名前。操作ログ `ej_import` を best-effort で書く（件数だけ。番号・文・file 名を載せない）。欠けを 24 §14.25 `list_ej_number_gaps` で求めて `gaps` に入れる。COMMIT の後のこの読取りが失敗しても取込みは失敗にせず、`gaps` を空にして診断 WARN を記録する（保存は済んでいる。控えの画面を開くと求め直して出す〈UI-09c-D5〉）。

**処理ステップ（閲覧）**:

- `list_ej_records`: `date` が `None` なら記録のある最も新しい日（無ければ `date: None`・空の一覧）。`Some` は `YYYY-MM-DD` の暦日でなければ `BizError::ValidationFailed("日付の形が正しくありません")`（既存の `crate::biz::inventory_service::validate_business_date` で 10 バイトの ASCII の形を先に見てから暦日を見て、その error をこの文に替える。`2026-1-1` を拒む。翌日は `chrono::NaiveDate` で求めて 24 §14.25 に渡す）。その日（`printed_at` の先頭 10 文字）の記録を記録の番号の順に最大 1000 件返し、超えたら `truncated = true`。`prev_date`・`next_date` は記録のある隣の日。`gaps` は手順 5 と同じ。
- `find_ej_records_by_no`: 1〜6 桁の ASCII 数字でなければ `BizError::ValidationFailed("記録の番号は 6 桁までの数字で入れてください")`。先頭を 0 で埋めて 6 桁にし、同じ番号の記録を全ての 4 桁の欄から返す（レジが 1 台なら 0 件か 1 件）。
- `get_ej_record`: 無ければ `BizError::NotFound("その控えはありません")`。

**BIZ-08-D9（EJ の記録の取込みと閲覧）**:

- 決定: EJ は記録の番号（4 桁の欄 + 6 桁の番号）を鍵に、記録の文（見出しと本文の行）をそのまま保存し、レシートの控えとして見せる。明細の復元の結果は保存せず、取引の合計だけを一覧の手がかりに持つ。保存の規則は手順 1〜5 の 1 つの筋で、出所に依らない: 形・日時の外れた file は使わず名指しする。伸びうる file（名前に連番 `_nnnn` の無い EJ）の最後の記録と、最終改行の無い file の最後の記録は保存を保留する。同じ番号で文の違う記録は保存済みを上書きせず、保存済みの有無とともに知らせる。欠けは番号の連続で決め、区間で知らせる。EJ を在庫・売上の集計・Z004 との照合に使わない。
- 理由: 店が見たいのはレシートの控え（repo 外の回答台帳 TD-162・TD-264）で、明細の復元が要るのは在庫に使うときだけだった。文を保存すれば、復元できない形（小数の数量、未知の行）の取引も控えとして見える。番号は記録ごとに +1 で、file と精算をまたいで戻らず（IO-08 の構造所見）、`XZ` 直下の file は伸び同じ記録が `XZ` と `XZ_BKUP` に入りうるので、file の hash では見分けられない（IO-08.10）。書きかけの記録を保存すると後の完全な記録が永久に conflict になるので、まだ伸びうる file の最後の記録は保存しない。伸びうるかを出所で分けると、手で選んだ `XZ\EJyymmdd.TXT` の書きかけが保存される（手で選んだ file は SD の上かを決められないことがある）ので、名前の 1 つの判定にした。EJ を在庫に使わないのは、D-118（ADR SPEC-STK-CNT-D11、owner の決定 TD-265 の Q2 = A＋B）で在庫を記録の窓と精算の並びで決めることにしたからで、EJ は商品コードを持たず、名称だけでは PLU の販売と部門キーの販売を分けられない（backlog の実測と POS 系列の対応の入力 4 の (d)）。
- 棄却案: 明細（名称・数量・金額）を表に分けて保存する（控えを見るだけなら文で足り、復元できない取引が見えなくなる）。EJ の file を丸ごと DB に入れて見るときに parse する（伸びる file の同じ記録が重複し、番号で引けない）。同じ番号の新しい文で上書きする（レジの記録は変わらないはずで、違いは読み違いか異常の印。上書きすると前の控えが消える）。最後の記録を `IncompleteRecord` のときだけ保留する（設定・領収書・入金などは切れても診断が出ず、`IncompleteRecord` は file の途中の記録にも出る）。伸びうるかを `sd_relative_path`（SD の `XZ` 直下か）で決める（手で選んだ `XZ` 直下の file・PC に写した file を伸びないと誤り、書きかけを保存する）。手で選んだ file も SD の root の下かを確かめて相対 path を持たせる（固定 disk に見える reader と PC の写しで外れ、SD の root を探す失敗の扱いが増える）。どの file の最後の記録も保留する（伸びない file の最後の記録が、最大の番号の後なので欠けにも出ないまま永久に入らない）。日時の外れた記録だけを外す（その番号が埋まらない欠けになる）。欠けを file の有無・名前の日付で決める（精算の後の販売は次の精算の file に入る。IO-08.10）。
- 保証の範囲: 保存するのは手順 1 を通った file の、見出しのある記録だけ。先頭断片（最初の file の見出しの形に当たらない記録）は保存しない。伸びうるかは名前だけで決めるので、利用者が伸びない file を連番つきでない名前に変えて選ぶと最後の記録が保留され（結果で名指しされ、移された元の file を読めば入る）、伸びうる file を連番つきの名前に変えて選ぶと書きかけが保存されうる（名前の付け替えは CV17 と利用者の手でしか起きない）。保留した記録は普段は最大の番号の後なので欠けに出ないが、古い伸びうる file を後から選んだときは欠けとして出て、移された file を選べば埋まる。欠けの知らせは保存した番号の最小から最大の間だけで、アプリを使い始める前の記録は欠けに数えない。窓（§37.9 手順 2）は日報の最後の取込みの日まで戻るが、日報だけを 1 件ずつの経路（行の「確認する」か手で選ぶ経路）で取り込み、一括取込み（EJ）を 30 日より長く使わなかった後は、窓より前の `XZ_BKUP` の EJ を読まないので欠けとして出る（手で file を選んで埋める。UI-09c）。`XZ` 直下の EJ は新しい記録のある日ごとに file 全体を写す（IO-10 は違う bytes を別の名前で足す）ので、写しは約 1 か月分の file が日ごとに 1 本ずつ増える（保持と削除は D-111 の未決 A）。同じ番号の記録が別の 4 桁の欄（別のレジ）にあれば別の記録として持つ。
- 再検討: レジの設定で記録の番号が精算ごとに戻るようになったとき（鍵に日付か精算を足す）。6 桁の番号が 999999 から 000000 へ一周したとき（一周の後の記録は、保存済みの同じ番号と文が違えば (a) の conflict で保存されず、欠けも保存した番号の最小と最大の間で誤って出る。鍵に周回か日付を足す）。控えを金額・商品名で探す要望が出たとき（repo 外の回答台帳の問い。UI-09c の Open Questions）。レジの機種が変わるとき（IO-08 を取り替え、`ej_records` の鍵と伸びうるかの名前の判定を見直す）。CV17 か `XZ_BKUP` へ移す操作の名前の付け方が変わったとき（伸びうるかの判定）。

### 37.12 取り込んだ精算の Z を SD の `XZ_BKUP` へ移す（BIZ-08-D11、D-149）

本節は D-111 (1) の (b) の設計（Plan Packet `docs/plans/2026-11-02-xz-bkup-move.md`。実装は `src-tauri/src/biz/daily_report_import_service/tidy.rs`）。§37.9 の scan は手順 2a で本関数を呼ぶ（引数 `app_data_dir` と `DailyReportSdScan.tidy_failure` も §37.9）。owner は packet の判断事項 J1〜J4 に推奨の既定どおりに答えた（repo 外の回答台帳 TD-576。D-149 の owner の決定の行）。

**関数要求**: 自動で見つけたレジの SD（IO-09）の `XZ` から、前に取り込んだ精算の Z を、同じ精算の名前の組（同じ folder・同じ日・同じ接尾字）ごとに `XZ_BKUP` へ CV17 と同じ形の名前で移す（片付ける）。移す前に、移す file の bytes を PC の写し（IO-10）に置く。DB へは書かない。失敗しても `Err` を返さず、scan を止めない（片付けは取込みに要らない）。

**シグネチャ**:

```rust
fn tidy_register_sd_imported(
    conn: &DbConnection,
    root: &RegisterSdRoot,  // IO-09。§37.9 手順 1 で `Auto` から決めた root だけ
    from: NaiveDate,        // §37.9 手順 2 の窓の始まり
    app_data_dir: &Path,    // 写しの置き場所（IO-10）
) -> Option<RegisterSdTidyFailure> // None = 移す物が無かった・全部移せた・列挙できなかった
```

**型（wire。45 §45.6a で `DailyReportSdScan` に載る）**:

```rust
enum RegisterSdTidyFailure { // 画面の固定の文を選ぶだけ（55 UI-07-D15 (7)）。数と path は診断ログ
    SdWrite, // SD の側の書込みの失敗（IO-11 の Io・移した後の確かめの食い違い）
    PcCopy,  // IO-10 の写しの失敗（原因は空き容量・権限・path の長さ・写しの名前の衝突のどれでもありうる）
    Other,   // DB の読取りの失敗、写しの置き場所（`app_data_dir`）を得られない、IO-11 の InvalidPath・NameRule・NoFreeSequence
}
```

**処理ステップ**:

1. IO-09 `list_register_sd_entries(root, from)`。`Err` なら何もせず `None`（診断 WARN。続く §37.9 手順 3 の列挙が同じ失敗を利用者に出すので、ここで重ねて出さない）。
2. 移す組を決める（SD に書く前に全部を決める）:
   - `XZ` の Z001・Z002・Z004・Z005（`RegisterSdEntryKind::Z`、area `Sales`）を (相対 folder, 日, 接尾字) で組に分ける。それ以外（EJ、ほかの系列、`Unknown`、`XZ_BKUP` の file）は組に入れず、移さない。
   - 組の Z001・Z002・Z005 が 1 本以上あり、その全部を IO-09 `read_register_sd_file`（上限は §37.9 手順 5 と同じ）で読めて、各 file の SHA-256 で 24 §14.18d `exists_completed_daily_report_source_file_hash` が `true` のときだけ、その組を移す。組の Z004 は同じく読めればその組に入れて一緒に移す（owner の決定 TD-576 の J1 の案 B。Z004 は取込み済みかを見ない）。組の Z001・Z002・Z005 の 1 本でも `false` か読めない（`Io`・`TooLarge`。診断 WARN）なら、その組は 1 本も移さない（Z004 が読めないときは、その Z004 を除いて組を移す）。Z001・Z002・Z005 が 1 本も無い組（Z004 だけ）は移さない。
   - DB の `Err` なら何も移さず `Some(Other)`。
3. 組を (相対 folder, 日, 接尾字) の順に 1 組ずつ:
   a. 組の各 file を IO-10 `save_pos_source_copy(app_data_dir, relative_path, bytes)`（手順 2 で読んだ bytes。同じ bytes があれば書かない）。1 本でも `Err` なら、この組と以後の組を移さず `Some(PcCopy)`。
   b. IO-11 `move_register_sd_group_to_backup(root, 組)`（29 §29.9）。組の中の順は Z004 を先に、続けて Z001・Z002・Z005。`moved` の各 file は診断ログに元と先の相対 path を残す（INFO。中身は残さない）。`error` が `Some(Io | Verify)` なら以後の組を移さず `Some(SdWrite)`、ほかの `Some` なら以後の組を移さず `Some(Other)`。
4. 全部移せたか移す組が 0 なら `None`。止めたとき（手順 3a の写しの失敗でも、3b の IO-11 の失敗でも）は、移した本数と残した本数と最初の失敗を診断 WARN に残し、同じ WARN の `not_moved` に、止めた時点でまだ移っていない片付けの対象の全部（止めた組の残り〈3b なら `moved` の後ろの file、3a ならその組の全部〉と、以後の組の全 file）の元の相対 path を残す（D-149 (6)、packet の Recovery。その file は元の場所にあり、移す先の名前は決まっていないので書かない。中身は残さない）。

**BIZ-08-D11（取り込んだ精算の Z を読取りの中で、組ごとに移す）**:

- 決定: 自動で見つけた SD を読むたびに、候補を作る前に、同じ精算の名前の組の Z001・Z002・Z005 の全部の file の hash が completed の日報取込みの file と同じときだけ、その組（同じ名前の Z004 を含む）を PC に写してから `XZ_BKUP` へ 1 つの連番で移す。EJ は移さない。1 本でも失敗したら残りを移さず、読取りは続け、画面に原因と直し方を出す。写しの置き場所が得られないときは片付けを飛ばして失敗として出し、読取りは続ける。
- 理由: D-149 の Why。取込み済みの見分けは BIZ-08-D10 の約束（中身の hash。名前・置き場所に依らない）のとおり。組ごとに決めるのは、scan が束を (folder, 日, 接尾字) と連番で組むので、組の一部だけを移すと `XZ` と `XZ_BKUP` に割れた 2 つの束がどちらも「ファイルがそろっていません」になるため（例: 精算回数が同じで Z001 だけ bytes の違う `SameSettlementImported` の束で、Z002・Z005 だけが取込み済みの bytes に当たる）。組の判定に束の `bundle_hash` でなく各 file の hash を使うのは、途中で止まって組の一部だけが `XZ` に残っても、残りの各 file が前の読取りで当たったのと同じ bytes のまま当たり、次の読取りで残りを移せるため（束の hash では一部だけの組を見分けられない。Z001・Z002・Z005 の全部が `XZ` にあることを条件にしないのも同じ理由）。Z004 を先に移すのは、Z004 は判定に入らないので、Z004 だけが `XZ` に残ると二度と移らないため（Z001・Z002・Z005 のどれかが残る限り、組は次の読取りでまた移る）。残りは IO-11 の手順 4 (a) が移した分と同じ連番に揃える。対象を先に全部決めてから書くのは、DB の読取りの失敗で途中まで移した状態を作らないため。失敗で残りを止めるのは、SD を抜いた・書込み禁止の SD に書き続けないため。写しの置き場所が無いときに scan を止めないのは、片付けが取込みに要らないため。
- 棄却案: D-149 の Alternatives。file ごとに hash で決める（上の割れる束）、束の `bundle_hash` で決める（上の理由）、§37.9 の候補の状態（`Imported`）を流用して候補を作った後に移す（移した file が一覧の上で `XZ` のまま出る。また `Incomplete` の行が移せず残る）、片付けの失敗や写しの置き場所が無いことを `Err` にして scan を止める。
- 保証の範囲: D-149 の Guarantee range。DB は読むだけで、移した記録を DB に持たない（SD の状態は SD が正本で、次の読取りがその時の SD を見る）。restore で DB が古い版に戻ると、その版より後の取込みの file は既に `XZ_BKUP` にあり、scan が窓の中で読むので取り込み直せる（移し戻さない）。組の途中で止まった読取りでは、その scan の一覧に `XZ` の残りと `XZ_BKUP` の移した分が別の「ファイルがそろっていません」の行で出る（片付けの失敗の文と一緒。次の読取りで残りが同じ連番で移れば 1 つの「取込み済み」の行に戻る）。Z001・Z002・Z005 の一部が無い組（途中で止まった組の残りと見分けない）も、残りの全部が当たれば移す（同じ bytes は取込み済みなので失うものは無い）。
- 再検討: D-149 の Revisit。

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-08-16 | PR #79 | SPEC-SDI-D1〜D8: AlreadyImportedを維持しつつ同日別bundleを追加取込みとし、全件summary、TX内snapshot再検証、insert-only commit、per-import rollbackを正本化。 |
| 2026-10-04 | daily-report-import-gaps（plan-first） | BIZ-08-D2: 精算回数の不一致の文。個数を 100 倍の整数で運ぶ cache の型（`CachedDailyReportDepartmentLine`）と wire の `quantity: Option<f64>`（IO-07-D2〜D4、D-104）。 |
| 2026-10-06 | sd-direct-read（design、D-111） | BIZ-08-D3: SD から読む候補（§37.9）。BIZ-08-D4: 同じ精算を別の bytes で取り込まない照合と `settlement_no` の保存。BIZ-08-D5: 読んだ原本の写しを commit の前に PC に残す。 |
| 2026-10-17 | sd-direct-read-runtime（起票、設計 lane の fresh Final broad の P3） | §37.3 手順 9 に `sd_source_files` を詰める手順。BIZ-08-D5 の保証の範囲に、TX の中で拒んだ束の写しも残りうること（取り込んだかは `copy_path` が正本）。§37.9 手順 10（D-117）の実装の lane を明記。 |
| 2026-10-07 | sd-direct-read（Final Review の P3 の是正） | `DailyReportSdCandidate.candidate_key` の bundle_hash を作れない束の値を、組に在る最初の系列（Z001 → Z002 → Z005）の相対 path に固定した。 |
| 2026-10-07 | sd-direct-read（Plan Review round 3 の後の同型指摘の一括是正） | §37.3 手順 1a に SD を抜いた後の file の在否の確認（(iii)）と、root を取る処理を受ける内部関数 `_with_sd_lookup`。写しの失敗を `BizError::SourceCopyFailed` にして UI が preview に戻れる形にした。§37.8 と D5 の「動かさない」を (a) の段階に限った。 |
| 2026-10-07 | sd-direct-read（Plan Review round 2 の是正） | 選択の enum を BIZ-08 の `DailyReportSdSelection` にした（cmd → io の禁止）。手で選んだ SD 上の file を SD の入力にする §37.3 手順 1a。BIZ-08-D4 の照合の repository 関数（24 §14.18a）。§37.4 の手順を 2a（D6）・2b（D5）の順に直した。`source_files_json` を内部の serialize 用の型で書く。同じ bytes の組で `XZ` の path を残す。 |
| 2026-10-07 | sd-direct-read（Plan Review round 1 の是正） | BIZ-08-D6: SD の経路は精算回数のある束だけを取り込む（scan・preview・commit）。§37.3 手順 4 の精算回数の保存の文を IO-07-D5 → cache → DB の契約に直した。 |
| 2026-10-17 | sd-bulk-import-design（design、D-121） | §37.10（BIZ-08-D7 締めの一括取込みの順・TX・失敗、BIZ-08-D8 日報の同日追加の確認を精算回数の照合で置き換える、BIZ-08-D10 CV17 との併存と (b) を妨げない約束）と §37.11（BIZ-08-D9 EJ の記録の取込みと閲覧）を proposed で足した。§37.3〜§37.9 は変えていない。Plan Review round 1 の是正で、内部の結果の `Failed(BizError)` と EJ の項目、日報の並べる鍵、同日の NULL の判定の repo、`XZ` 直下の最後の記録の保留、`body_text` の見出しの取り方、EJ の移動の条件を直した。Plan Review round 2 の是正で、§37.11 の保存の規則を 1 つの筋（形・日時の検査 → 名前による伸びうるかの判定と保留 → 番号と文の比べ → 保存 → 結果）に書き直し（手で選んだ伸びうる file の保留、暦の検査、conflict の保存済みの有無、EJ の kind・mode の生成 enum）、移してよい EJ の条件に `held_count` 0 を足し、scan で読めなかった EJ の file 名を snapshot から一括の結果へ引き継ぎ、§37.10 手順 3 の Z004 の preview の `Err` の行き先を書いた。Plan Review round 3 の是正で、§37.10 手順 1 (a) の並べる鍵に `XZ` の束と `candidate_key` の順を足し、scan の EJ の数えに `held_count` を足し、§37.11 手順 3 (d) に保留した記録を次の読取りでもう一度確かめることを書き、BIZ-08-D9 の再検討に番号の一周を足した。Final Review の是正で、scan で読めなかった Z004 を `z004_unreadable_files` に持ち一括取込みの結果で名指しし、Z004 の項目に精算日（`settlement_date`）を足し、§37.10 手順 1 の同じ鍵の順を日報と Z004 の共通の 1 つの規則にした（Z004 の精算回数は `parse_z004` の識別メタから取る）。あわせて、scan に読めなかった Z004 の数（`z004_unreadable_count`）を足し、同じ bytes の Z004 を §37.9 手順 6 と同じ規則で 1 つにまとめ、Z004 の数えをまとめた後の集合にした。 |
| 2026-10-23 | sd-direct-read-runtime（Plan Review の closure の是正） | §37.9 手順 3 に、IO-09 の `InvalidPath`（root の下の link が SD の外を指す、29 IO-09-D5）の固定の文。`Io` の文と分けた |
| 2026-10-23 | sd-direct-read-runtime（main への同期の当て直し） | §37.8 の写しの行を、D-114 で決まった未決 B（backup と PC の外の控えに写しを入れない）に合わせた。 |
| 2026-10-24 | sd-direct-read-runtime（実装、PR #172） | §37.4 手順 6 の「今の」の注記と、lane で内部の型に替える旨の注記を、実装の内部の型 `StoredSourceFile` の記述に直した。 |
| 2026-10-29 | 日報の紙の runtime（Plan Review round 1 の是正、D-142） | §37.3 手順 3 に BIZ-08-D2a（数の上限の越え〈IO-07-D6 の `number_too_large`〉の利用者向けの文。帳票と列を名指し、値・file 名・行番号を出さない）と §37.7 の行を proposed で足した。 |
| 2026-10-31 | 日報の紙の runtime（実装、D-142） | BIZ-08-D2a と §37.7 の行の proposed の注記を外した。 |
| 2026-11-02 | xz-bkup-move（起票、D-149） | §37.12（BIZ-08-D11 取り込んだ精算の Z を読取りの中で `XZ_BKUP` へ移す）と、§37.9 に足すもの（手順 2a・`app_data_dir`・`tidy_failure`）を proposed で足した。§37.9 の本文は runtime が直す。 |
| 2026-11-02 | xz-bkup-move（Plan Review round 1 の是正、D-149） | §37.12 手順 2・3 と BIZ-08-D11 を、同じ精算の名前の組の Z001・Z002・Z005 の全部が hash で当たるときだけ組ごと移す形に直した（組の中は Z004 を先に、IO-11 の組の関数へ渡す）。§37.9 に足すものの `app_data_dir` を `Option` にし、得られなければ片付けを飛ばして `Some(Other)` にした。§37.10 の (b) の答えの行を合わせた。 |
| 2026-11-02 | xz-bkup-move（実装、D-149） | §37.12 の「§37.9 に足すもの」を §37.9 の本文（シグネチャの `app_data_dir`、`DailyReportSdScan.tidy_failure`、手順 2a）へ移して消し、§37.10 の (b) の答えの行と §37.12 の proposed の注記を外した。 |
| 2026-11-03 | daily-report-import-rollback-entry（起票、55 UI-07-D19） | §37.2 に一覧の行の wire `DailyReportImportRow` を、§37.6 に出力（`source_filenames` の出所、`settlement_no`〈TD-590〉、読めない `source_files_json` は一覧全体の `ImportError`、内部の値を返さない）を proposed・未実装で足した（[Plan Packet](../plans/2026-11-03-daily-report-import-rollback-entry.md)）。 |
| 2026-11-03 | daily-report-import-rollback-entry（計画の review の closure round 2 の是正、55 UI-07-D19） | §37.9 の `DailyReportSdCandidate` に `settlement_no`（手順 5 の値、TD-592）を proposed・未実装で足した。出所は closure 775 の P3（AI の review）と owner の決定 TD-592。 |
| 2026-11-04 | daily-report-import-rollback-entry（実装、PR #235） | §37.2 の `DailyReportImportRow`・`DailyReportImport.settlement_no`、§37.6 の出力、§37.9 の候補の `settlement_no` の proposed・未実装と「今の実装は…」の注記を外し、実装の記述にした。 |
| 2026-11-11 | xz-bkup-move（Final Review の是正、PR #228） | §37.8 の非目的・BIZ-08-D3 の理由・BIZ-08-D5 の決定と理由・BIZ-08-D10 の決定の、SD を動かさない前提の文を、片付け（§37.12、D-149）のある今の振舞いに直した。§37.12 手順 4 に、止めたときの WARN に移せなかった file の相対 path を残すことを足した。 |
| 2026-11-11 | xz-bkup-move（Final Review の closure の是正、PR #228） | §37.12 手順 4 の WARN の `not_moved` を、止めた組の残りだけでなく、止めた時点でまだ移っていない片付けの対象の全部（以後の組の全 file を含む。写しの失敗でも同じ）の元の相対 path にした。 |
| 2026-11-11 | xz-bkup-move（Gated Amendment 1 の実装、PR #228） | §37.9 手順 3 の読まなかった file（`Unknown`）の診断ログを INFO・0 本なら出さない・絶対の root を出さない、と書き、出所を owner の決定（TD-649、名前の規則を ASCII に限る）と Coordinator の答え（path をログに残し専用の文を足さない）に書き分けた。§37.11 手順 2 の伸びうるかの判定の規則に、ASCII だけ（29 §29.7.5 手順 4 と同じ `(?i-u)`）を足した。手順 4 の `Unknown` の扱いを、手順 3 の診断ログと食い違って読めない言い方にした。 |
| 2026-11-17 | number-parse-align（実装、PR #274、D-158） | BIZ-08-D2a を `invalid_number` へ広げ、文の後半を `この日の日報は読めません。管理者に知らせてください。` に置き換えた（§37.7 の行も）。§37.9 の候補に `unreadable_reason` を足し、手順 5 で数の列の誤りの束に同じ文を入れるようにした（[Plan Packet](../plans/2026-11-17-number-parse-align.md)）。 |
| 2026-11-19 | 仕様の見直しの POS の取込みの群（docs、AI の調べ 2026-11-19、TD-774・814） | §37.9 の BIZ-08-D3・D6 と preview への接続の SD-23 を、確かめた事実（2026-10-23・10-31、日報の 3 系列）に置き換え、前後比較を待つ再検討を外した（精算回数の照合は残す）。§37.9 手順 10・§37.10 の「SD 直読みの runtime が実装する」を実装済みの形にした |
| 2026-11-20 | sd-bulk-ej-runtime-a1（実装、PR #294） | §37.10 の日報と EJ の分（(A)）と §37.11 の取込みを実装し、proposed の注記を外した（Z004 の分〈(B)〉と §37.11 の閲覧〈(A-2)〉は未実装の印を残した）。§37.3 手順 8 の同日追加の確認を BIZ-08-D8 への参照にし、BIZ-08-D8 の NULL の判定を取得済みの同じ日の一覧の行で決める形に直した（24 §14.18b を消した）。BIZ-08-D8 の「後続の runtime が直す所」を消した。scan の EJ は手順 10 が未実装なので手順 9 の後に読むと書いた。§37.9 手順 4・末尾の EJ の申し送りを §37.10・§37.11 への参照に、snapshot と wire の型に EJ の field を足した。 |
| 2026-11-25 | ej-receipts-a2（実装、PR #305） | §37.11 の閲覧（`list_ej_records`・`find_ej_records_by_no`・`get_ej_record` と `EjRecordDay`）を実装し、(A-2) の未実装の印を外した。日付の検査に使う既存の関数と、`NotFound` の文を書いた（[Plan Packet](../plans/2026-11-24-ej-receipts-a2.md)）。 |
| 2026-12-02 | z004-sd-bulk-b（実装、PR #310） | §37.9 の型・手順 4・手順 10・末尾の引継ぎを、snapshot の `z004_files`・`z004_unreadable_files` と wire の `z004_new_count`・`z004_unreadable_count` にした（PR #307 の bytes だけの field を外し、同じ Z004 の集合を 1 つにした）。§37.10 の (B) の未実装の印を外し、シグネチャに `today`、手順 1 (b) に一括の対象（D-172。TD-922・TD-924・TD-925）、手順 3 に 32 の `today` と Skipped にする `Err` の名指し、手順 5 に対象の判定の失敗と結果の `z004_new_count` を書いた。BIZ-08-D7 の保証の範囲の Z004 を「項目を作らない」に、BIZ-08-D10 の (b) の lane の答えを D-172 への参照にした（[Plan Packet](../plans/2026-11-26-z004-sd-bulk-b.md)）。 |
| 2026-12-17 | instore-code-sales（③の実装、[Plan Packet](../plans/2026-12-16-instore-code-sales.md)） | §37.9 の wire に `z004_unresolved`（`SdUnresolvedFile`）、snapshot に `z004_target_hashes`・`z004_unresolved`・`committed_z004_hashes` を足し、手順 10a（行を分ける関数を 1 回呼んだ同じ結果から選ぶ行と確定で比べる候補を作る）を書いた。§37.10 のシグネチャに `answers_by_file`、結果に `retry`（`RetryKind`）・`committed_z004_hashes`、手順 0（済んだ hash を引いて対象と回答を比べ、違えば何も確定せずに読み直し）、手順 3・5 のやり直し方を書いた（TD-1247 の 3 件）。§37.4 手順 5 の拒否を `PreviewChanged` にした。 |
