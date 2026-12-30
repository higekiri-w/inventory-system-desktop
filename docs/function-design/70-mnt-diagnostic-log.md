## MNT-04: アプリケーション診断ログ

### 70.1 モジュール構成

```
src-tauri/src/
  mnt/
    mod.rs               -- pub mod diagnostic_log を追加
    diagnostic_log.rs    -- ログ基盤初期化、古ログ削除（本セクション）
    backup.rs            -- 既存（MNT-01、stub）
    log_manager.rs       -- 既存（MNT-02、stub）
    migration.rs         -- 既存（MNT-03）
  lib.rs                 -- run()内の起動シーケンスにログ初期化を追加
```

---

### 70.2 依存クレート

```toml
# Cargo.toml [dependencies]
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt", "chrono"] }
tracing-appender = "0.2"
```

- tracing: ログマクロ（error!, warn!, info!, debug!）
- tracing-subscriber: フォーマッター、フィルタ、レイヤー合成
- tracing-appender: 日次ファイルローテーション
- chrono: ローカルの時刻（tracing-subscriber の機能 `chrono`。もう入れてある crate を使う）

---

### 70.3 型定義

#### DiagnosticLogConfig構造体

```
struct DiagnosticLogConfig {
    log_dir: PathBuf,          // ログファイルの保存ディレクトリ
    retention_days: u32,       // 保持日数（デフォルト: 30）
    file_prefix: String,       // ファイル名プレフィックス（デフォルト: "app"）
}
```

#### DiagnosticLogError列挙型

```
enum DiagnosticLogError {
    DirectoryCreationFailed(String),  // logs/ディレクトリの作成失敗
    SubscriberInitFailed(String),     // tracing-subscriberの初期化失敗
}
```

この型は、BizError や DbError とは独立している。ログの初期化は DB の接続より前に実行されるので、既存のエラー型の階層には組み込まない。

---

### 70.4 init_diagnostics

**関数要求**: tracing の基盤を初期化し、ファイルへのログの出力を開始する。アプリの起動シーケンスで、最初に呼ばれる

**シグネチャ**:
```
fn init_diagnostics(config: &DiagnosticLogConfig) -> Result<(), DiagnosticLogError>
```

**処理ステップ**:
1. `config.log_dir` のディレクトリが存在するかを確かめる。存在しなければ、`std::fs::create_dir_all` で作る
   - 作成に失敗したら、`DiagnosticLogError::DirectoryCreationFailed` を返す
2. `tracing_appender::rolling::daily(config.log_dir, config.file_prefix)` で、日次ローテーションのアペンダーを作る
   - ファイル名の形式は `{prefix}.YYYY-MM-DD` だ（tracing-appenderのデフォルト動作）。日付と切替えは UTC で決まる（tracing-appender 0.2.4 の `rolling` は `OffsetDateTime::now_utc()` で決める）。そのため、日本時間の 0:00〜8:59 に書いた行は、前の日の名の file に入る。一方、行の時刻（手順 3 の `LocalTime`）は、ローカル時刻のままだ
3. `tracing_subscriber::fmt()` で、フォーマッターを次のように組み立てる:
   - `.with_writer(file_appender)` — ファイルに出力する
   - `.with_ansi(false)` — ファイルに出力するので、ANSI のカラーコードを無効にする
   - `.with_target(true)` — モジュール名を出力する（例: `biz::stocktake_service`）
   - `.with_timer(tracing_subscriber::fmt::time::ChronoLocal::rfc_3339())` — 時刻を ISO 8601 のローカル時刻で書く（MNT-04-D2）
   - `.with_env_filter("inventory_system_tauri_scaffold_lib=info")` — デフォルトは INFO。クレート名でフィルタして、外部の依存のログを抑える
4. `tracing::subscriber::set_global_default` で、グローバルのサブスクライバーとして登録する
   - 失敗したら、`DiagnosticLogError::SubscriberInitFailed` を返す
5. panic の hook を置く（MNT-04-D3）
6. `tracing::info!("診断ログ初期化完了")` を出力して、正常に終わる

**エラーハンドリング**:
- この関数が返すエラーは、呼び出し元（lib.rs の run()）でキャッチする。そのうえで、stderr にフォールバックして出力し、アプリの起動を続ける
- ログの初期化の失敗は、アプリの致命的なエラーにしない。ログが書けなくても、アプリは動くべきだからだ

**MNT-04-D2: 行の時刻はこのパソコンの時刻、file の区切りは世界標準時**

- 決定: 行の時刻は、ずれ（`+09:00`）の付いたローカルの時刻で書く。file の日と区切りは `tracing-appender` の `rolling::daily` のままで、世界標準時の 0 時に替わる。日本では、`app.2026-12-30` に、12月30日の 9 時から翌日の 9 時までが入る
- Why: 操作ログの時刻も、画面に出る番号（`E-20261230-210503-…`。CMD-ERR-D1）も、このパソコンの時刻。行の時刻だけが 9 時間ずれると、突き合わせる人が読み違える
- 区切りを替えない訳: 0.2.4 の `RollingFileAppender` は `OffsetDateTime::now_utc` だけを見て、時計を渡す口が無い。店が開く時刻と区切りが近いので、読む人が「朝 9 時から」と知っていれば足りる
- 替えた日の file には、前の形（終わりが `Z`）と新しい形（`+09:00`）の行が混ざる。ずれが行に書いてあるので、読み分けられる
- 掃除（§70.5）は、ローカルの今日と file の名の日を比べる。ずれは 1 日までで、30 日の保持には障らない

**MNT-04-D3: panic は、起きた場所だけを書く**

- 決定: `init_diagnostics` が、サブスクライバーを登録した後に、`std::panic::set_hook` で hook を 1 つ置く。hook は `tracing::error!` に、`PanicHookInfo::location()` の file・行・桁だけを書き、前から在る hook をそのまま呼ぶ
- Why: 配る版は黒い窓を出さない（`windows_subsystem = "windows"`）ので、標準の hook の文はどこにも残らない。別の thread か `(async)` の command で起きると、画面は返事を待ち続け、後から訳を引けない
- panic の文を書かない訳: 字の途中を切る panic の文には、切ろうとした字（商品の名や打った字）が入る。製品の code の `expect`・`unreachable!` は決まった文なので、場所が分かれば文も分かる
- hook の中で panic を起こさない（起こすと、アプリが止まる）。受けた値を開いたり、lock を取ったりしない。file に書けなければ、`tracing` は標準のエラー出力へ回し、配る版ではそこで捨てられる
- 数を絞らない: panic は 1 回の操作か、60 秒に 1 回の時計で 1 つまで。続いても、1 日に 1,440 行ほどで済む
- `catch_unwind` で受けている所（自動のバックアップ、会計の読取り）は、今の行に加えて、場所の行が 1 つ増える

**MNT-04-D4: 画面の側の失敗は、種類と場所だけを裏側へ送る**

- 決定: 画面は `src/ui/data/fail.ts` の `tell` 1 つを通し、command `record_ui_failure`（[43](43-cmd-settings-log.md) §43.5.2）で 1 行を送る。通すのは、受けていない例外（`window` の `error`）、受けていない `Promise` の失敗（`unhandledrejection`）、`Catch` が受けた例外、`main.tsx` と `data/backup.ts` が今 `console.error` に書いている所
- 送る字: どこで受けたか、例外の種類の名（`TypeError` ほか）、呼び出しの跡のうち `at` で始まる行の、上から 5 つ。`Error` でない物は、型の名だけ
- **例外の文は送らない**。「商品が無い: （名）」のように、画面の code が商品の名を入れる文も、読めない JSON の一部が入る文も在るため。場所が分かれば、文の形は code で分かる
- 同じ字は、窓を読み直すまで 1 回だけ送る。違う字も 50 件まで。描くたびに落ちる誤りが続いても、file を埋めない。2 回目からの時刻は残らない
- 送るのに失敗しても、何もしない。`tell` は例外を投げず、返事を待たず、画面にも何も出さない。送る失敗が、また `unhandledrejection` になって回り続けないようにするためだ
- 書いた後の列（52 の UI-WRITE-D11）には積まない。列が止まっている時こそ、残す物があるため
- 場所は、まとめた後の file（`index-….js` の行と桁）で出る。元の code の場所は、同じ commit を組み立て直して引く
- 送る口を command にした訳: 今ある command に、字を残す物が無い。Tauri の event なら登録は要らないが、画面と裏側の口を `bindings.ts` の 1 つにそろえる形（ADR-002）から外れる。`tauri-plugin-log` は、依存が増え、例外の文もそのまま書く

**書いてはいけない物**

| 物 | 守り |
|---|---|
| Square の鍵 | 型 `Secret` の `Debug` は中身を出さず、`Display` と `Serialize` を持たない（[45](45-cmd-register-link.md)）。通信の失敗には、GET か POST か・path・status・code だけを書き、reqwest の失敗の文は書かない（query が入るため。SPEC-LINK-D6） |
| 会計・支払いの中身 | 読めない応答も、本文でなく「知っている形ではありません」とだけ書く（`biz/register_sales_sync.rs`） |
| 商品の表と入庫の下書きに打った中身 | 種類だけを書く（CMD-ERR-D2、§70.7.1） |
| panic と画面の例外の文 | 場所と種類だけを書く（MNT-04-D3・D4） |

書かれる物: 商品の番号（JAN・キー）と、読んだ CSV の列の名は、断りの文に入って出る。folder の path には Windows の利用者の名が入る。どちらも、管理者が見てよい物として受け入れる。店の人の名とお客さんの名は、アプリに入れる所が無いので出ない。取引先の名は、今の断りの文には入っていない（操作ログには、名を直したときと統合したときに残る）。

抜け道: 環境変数 `RUST_LOG` を付けて起動すると、ほかの crate の細かい記録も出る。鍵の header は `set_sensitive(true)` なので伏せられるが、通信先の URL は出うる。店のパソコンでは `RUST_LOG` を設定しない。

---

### 70.5 cleanup_old_log_files

**関数要求**: 指定した日数を超えた、古いログファイルを削除する。アプリの起動時に呼ばれる

**シグネチャ**:
```
fn cleanup_old_log_files(config: &DiagnosticLogConfig) -> Result<u32, std::io::Error>
```

戻り値は、削除したファイルの数。

**処理ステップ**:
1. `config.log_dir` のディレクトリにあるファイルの一覧を、`std::fs::read_dir` で取る
   - ディレクトリが存在しなければ、Ok(0) を返す。初回の起動時は、ログディレクトリがまだ無い可能性があるからだ
   - NotFound 以外で失敗したら、`std::io::Error` を返す。`Path::exists()` の catch-all で、permission / metadata の error を不存在へ変換することはしない
2. 各ファイルについて、次を行う:
   a. directory entry の取得に失敗したら、entry の error と directory の context を `tracing::warn!` で記録し、次の entry へ進む
   b. ファイル名を Unicode の文字列へ変換できなければ、path と変換の失敗を `tracing::warn!` で記録し、その entry をスキップする
   c. ファイル名が `{prefix}.YYYY-MM-DD` のパターンに一致するかを確かめる（正規表現: `^{prefix}\.\d{4}-\d{2}-\d{2}$`）
   d. パターンに一致しなければ、スキップする（関係ないファイルを消さない）
   e. ファイル名から YYYY-MM-DD の部分を取り出し、`chrono::NaiveDate` にパースする
   f. owned prefix / shape に一致した値で calendar parse に失敗したら、filename と error を `tracing::warn!` で記録し、その entry をスキップする
   g. `chrono::Local::now().date_naive() - file_date > config.retention_days` なら、削除の対象にする
   h. `std::fs::remove_file` で削除する
   i. 削除に失敗したら、`tracing::warn!` で警告を出すが、削除した数には入れない。そのまま次のファイルへ進む
3. 削除したファイルの数を返す

**エラーハンドリング**:
- `read_dir` 自体が失敗したときは、NotFound だけを `Ok(0)` にし、権限問題等は `std::io::Error` として返す。呼び出し元は `tracing::warn!` を出して、起動を続ける
- 個々の entry の取得、filename の変換、owned filename の日付の parse、ファイルの削除のどれに失敗しても、警告を出すだけにする。後に続く entry の処理は中断しない
- この関数はログの初期化（70.4）の後に呼ばれるので、tracing::warn! が使える

**MNT-04-D1: top-level 判定 error は返し、個別 entry failure は記録して継続**

- 決定: NotFound は、初回の起動での正常な空の状態とする。NotFound 以外の top-level の `read_dir` failure は、上位へ返す。cleanup 全体の判定ができなくなるからだ。一方、iterator の中の個別の entry、filename の変換、owned filename の calendar parse、remove の failure は、ほかの entry を削除してよいかの判定を無効にしない。そのため、これらは path / error / context を WARN に残して、その entry だけを skip する
- Why: top-level の error を空の dir へ変えると、保持期限を超えた log が残り続けても、それを観測できなくなる。反対に、個別の entry で全体を abort すると、読める期限超過の log まで掃除できず、可用性を落とす
- Rejected alternatives: `Path::exists()==false` での catch-all の return / `Err(_) => continue` での silent skip / 個別の entry の error での cleanup 全体の abort
- 見直し契機: diagnostic log の filesystem adapter を、専用の service へ置き換えるとき

**entry failure 注入境界（監査順7 Plan Review P2-1）**:

production と test は、次の同じ generic helper を通す。production 専用の別の loop、test 専用の cleanup の implementation、`#[cfg(test)]` だけの entry の処理関数は作らない。

```rust
fn cleanup_log_entries<I>(
    config: &DiagnosticLogConfig,
    today: chrono::NaiveDate,
    entries: I,
) -> u32
where
    I: IntoIterator<Item = std::io::Result<PathBuf>>;
```

production は、`read_dir` の各 `DirEntry` を `entry.map(|entry| entry.path())` で上記の item 型へ変換して渡す。test は、同じ helper へ `Err(io::Error)` と実 tempdir の `PathBuf` を並べて渡し、WARN と、その後に続く削除を検証する。実装レビューでは、public の `cleanup_old_log_files` と failure-injection test の双方がこの helper を呼ぶことを、明示して確認する。あわせて、entry の分類・warn・remove に production-only / test-only の分岐が存在しないことも、明示して確認する。

---

### 70.6 lib.rs 起動シーケンスの変更

**関数要求**: run() を Tauri の setup hook 方式に書き換える。setup の中で、ログ初期化→DB初期化→State管理の順に実行する

**変更前の起動順序**:
```
pub fn run() {
    // DB初期化がBuilder外にある（Tauri非推奨パターン）
    let db_path = "inventory.db";  // 相対パス（CWD依存で不安定）
    let conn = db::init_database(db_path).expect("DB初期化に失敗しました");

    let state = AppState { db: Mutex::new(conn), preview_cache: Mutex::new(HashMap::new()) };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(...)
        .run(...)
        .expect("error while running tauri application");
}
```

**変更後の起動順序（setup hook方式、実装同期版）**:
```
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // app_data_dir: tauri.conf.json の identifier から自動解決
            // Linux: ~/.local/share/com.inventory-system.desktop/
            // Windows: C:\Users\{user}\AppData\Roaming\com.inventory-system.desktop\
            let app_data = run_startup_step(
                StartupFailureKind::AppDataDir,
                || app.path().app_data_dir(),
                show_pre_window_fatal,
            )?;
            run_startup_step(
                StartupFailureKind::CreateAppDataDir,
                || std::fs::create_dir_all(&app_data),
                show_pre_window_fatal,
            )?;

            // 1. 診断ログ初期化（setup内の最初。失敗してもアプリ起動は続行）
            let log_config = DiagnosticLogConfig {
                log_dir: app_data.join("logs"),
                retention_days: 30,
                file_prefix: "app".to_string(),
            };
            if let Err(e) = mnt::diagnostic_log::init_diagnostics(&log_config) {
                eprintln!("警告: 診断ログの初期化に失敗しました: {}", e);
            }

            // 2. 古ログファイル削除（ログ初期化後に実行）
            if let Err(e) = mnt::diagnostic_log::cleanup_old_log_files(&log_config) {
                tracing::warn!(error = %e, "古いログファイルの削除に失敗");
            }

            // 3-4. reconcile → DB初期化。いずれかの失敗も fail-closed（利用者向け固定文言を表示して起動中止）
            let conn = match prepare_database(&app_data) {
                Ok(conn) => conn,
                Err(error) => {
                    if let Some(message) = error.operator_message() {
                        show_pre_window_fatal(&message);
                    }
                    return Err(error.to_string().into());
                }
            };

            // 5. 操作ログ自動削除（DB初期化後に実行。失敗してもアプリ起動は続行）
            if let Err(e) = mnt::log_manager::cleanup_old_logs(&conn) {
                tracing::warn!(error = %e, "操作ログの自動削除に失敗");
            }

            // 6. State管理（setup内でmanage）
            app.manage(AppState {
                db: Mutex::new(conn),
            });

            // 7. 自動の控えの時計（起動の直後の 1 回と 60 秒ごと。State を読むので後に始める）
            run_startup_step(
                StartupFailureKind::Run,
                || {
                    cmd::settings_cmd::start_auto_backup_timer(
                        app.handle().clone(),
                        std::time::Duration::from_secs(60),
                    )
                },
                show_pre_window_fatal,
            )?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![...])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            handle_run_failure(error, show_pre_window_fatal, std::process::exit);
        });
}
```

`app_data_dir` の取得・作成の失敗と、DB 初期化系の失敗と、自動の控えの時計の thread を作れない失敗は、いずれも `.expect()` によるパニックではなく、`run_startup_step` / `handle_run_failure` を介した fail-closed の経路に統一されている（`src-tauri/src/lib.rs` の `run_startup_step` の定義）。この経路では、利用者向けの固定文言を表示し、プロセスを終了する。操作ログの自動削除（MNT-02）は、DB の初期化の後、State の管理の前に実行される。自動の控え（MNT-01）は、State の管理の後に始まる時計が裏側で動かす（71 MNT-01-D16）。どちらも、失敗してもアプリの起動は継続する。

**app_data_dirの取得方針（2026-04-13 設計変更）**:
- Tauri 2.0 の setup hook の中で、`app.path().app_data_dir()` を使用する
- setup hook は、ウィンドウを作成する前に実行される（Tauri公式: "Runs before the main loop, so no windows are yet created"）
- `dirs` クレートを追加する必要は無い。Tauri のパス解決を使うことで、パスの一貫性を保つ
- パスは、`tauri.conf.json` の `identifier: "com.inventory-system.desktop"` から自動で解決される
  - Linux: `~/.local/share/com.inventory-system.desktop/`
  - Windows: `C:\Users\{user}\AppData\Roaming\com.inventory-system.desktop\`

**DB初期化パスの修正（同時実施）**:
- 変更前: `"inventory.db"`（相対パス。CWD依存で不安定）
- 変更後: `app_data.join("inventory.db")`（app_data_dir配下の絶対パス）
- 理由: 相対パスだと、アプリをどのディレクトリから起動したかによって、DB ファイルの場所がブレる。app_data_dir の配下に固定することで、データの永続化先が確定する

**setup hookエラー時の挙動**:
- setup が `Err` を返すと、`tauri::Builder::run()` がエラーで終了する
- DB の初期化の失敗（`init_database` のエラー）は `?` で伝搬し、アプリの起動を中断する。データが無ければ業務ができないからだ
- ログの初期化の失敗は、`if let Err` でキャッチして続行する。ログが無くても、アプリは動くべきだからだ

**テストへの影響**:
- 既存のテストは、DB の初期化パスを `tempfile::tempdir()` 経由で渡しており、setup hook を経由しない。そのため、テストコードへの影響は無い
- init_diagnostics / cleanup_old_log_files は、ユニットテストで独立してテストできる

---

### 70.7 既存コードへのtracing埋め込み方針

#### 70.7.1 CMD層: ERRORログの追加

**対象**: `cmd/mod.rs` の業務エラー変換。商品登録の表と入庫の下書きは、入力の本文が診断ログに残らないように、[CMD-ERR-D2](40-cmd-product.md) に従って記録する。

**方針**: BizError → CmdError の変換時に、全 variant で `tracing::error!` を出力する。こうすると、CMD 層を通る全エラーが、自動的に 1 回だけ記録される。

**変更箇所**: `cmd/mod.rs` の `impl From<BizError> for CmdError`

```
impl From<BizError> for CmdError {
    fn from(err: BizError) -> Self {
        // 全variantでERRORログを出力（エラー境界での1回記録）
        tracing::error!(error = %err, "CMD層エラー");
        match err {
            // ... 既存の変換ロジック（変更なし）
        }
    }
}
```

**補足**:
- `%err` は `Display` トレイトを使う。BizError に `Display` の実装が無ければ、追加する（`{:?}` で代替してもよい）
- CMD 層の各コマンド関数の中で、個別に `tracing::error!` を書く必要は無い。`From` の変換に集約する
- `CmdError::internal()` で CmdError を直接生成するケース（DB接続取得失敗等）では、そのコマンド関数の中で `tracing::error!` を出力する

#### 70.7.2 BIZ層: eprintln! の tracing::warn! 置換

> [D-194](../adr/2026-12-18-square-register.md) の L1 からは、Square との通信の失敗も残す。書くのは GET か POST か・path・status・code だけで、鍵・query・応答の本文は書かない（[45](45-cmd-register-link.md) の SPEC-LINK-D6）。

**対象**: 既存の `eprintln!("警告: 操作ログ記録に失敗しました: {}", e)` を、`tracing::warn!` に置き換える

**置換箇所**:
- `biz/product_service.rs`（1箇所）
- `biz/integrity_service.rs`（2箇所）
- `biz/stocktake_service.rs`（3箇所）
- `biz/inventory_service/receiving.rs`（確認要）

**置換パターン**:
```
// Before
eprintln!("警告: 操作ログ記録に失敗しました: {}", e);

// After
tracing::warn!(error = %e, "操作ログ記録に失敗");
```

#### 70.7.3 BIZ層: INFO/WARNログの追加

**INFOログ追加箇所**（主要処理の完了記録）:
- `biz/product_service.rs`: create_product完了
- `biz/stocktake_service.rs`: 棚卸し開始、棚卸し確定
- `biz/integrity_service.rs`: 整合性チェック完了（不整合件数含む）

**WARNログ追加箇所**（異常だが続行する場面）:
- `biz/inventory_service/common.rs`: apply_stock_change で stock_after < 0（在庫マイナス警告）

**INFOログのフォーマット例**:
```
tracing::info!(
    product_code = %product_code,
    "商品登録完了"
);
```

**WARNログのフォーマット例**:
```
tracing::warn!(
    product_code = %product_code,
    stock_after = stock_after,
    "在庫マイナス警告"
);
```

#### 70.7.4 MNT層: INFOログの追加

**追加箇所**:
- `db/mod.rs`: init_database完了（schema_version、テーブル数を含む）
- `mnt/migration.rs`: マイグレーション実行（バージョン番号を含む）

**フォーマット例**:
```
tracing::info!(
    schema_version = current_version,
    "DB初期化完了"
);

tracing::info!(
    version = version,
    "マイグレーション適用: v{}",
    version
);
```

---

### 70.8 テスト方針

#### ユニットテスト

**cleanup_old_log_files のテスト**:
- `test_cleanup_req700_deletes_old_files`: 31日前のファイルを作成し、cleanup の後に削除されていること
- `test_cleanup_req700_keeps_recent_files`: 29日前のファイルが削除されないこと
- `test_cleanup_req700_ignores_non_matching_files`: プレフィックスが一致しないファイルがスキップされること
- `test_cleanup_req700_empty_directory`: 空のディレクトリで Ok(0) が返ること
- `test_cleanup_req700_nonexistent_directory`: 存在しないディレクトリで Ok(0) が返ること
- `test_cleanup_req700_distinguishes_not_found_from_read_dir_error`: NotFound のときだけ Ok(0) が返り、NotFound 以外では Err が返ること
- `test_cleanup_req700_entry_error_warns_and_continues`: entry error を warn し、後続の削除を継続すること
- `test_cleanup_req700_invalid_calendar_date_warns_and_continues`: owned filename の calendar parse error を warn し、後続の削除を継続すること
- `test_cleanup_req700_non_unicode_filename_warns_and_continues`: non-Unicode の filename を warn し、後続の削除を継続すること（対応する platform のみ）
- `test_cleanup_req700_delete_failure_warns_and_continues`: remove failure を warn し、後続の削除を継続すること

**init_diagnostics のテスト**:
- `test_init_req700_writes_local_time_and_panic_place`: 無い folder が出来る。行の時刻のずれが、このパソコンのずれと同じ。別の thread の panic の場所が残り、文は残らない（MNT-04-D2・D3）

※ `tracing::subscriber::set_global_default` は、プロセスで 1 回しか呼べず、panic の hook もプロセスに 1 つ。そのため、`init_diagnostics` の試験は、試験の実行 file を子のプロセスで呼び直し、出来た file を親が読む

#### 手動検証

- アプリの起動後に、`app_data/logs/` ディレクトリにログファイルが存在すること
- エラーになる操作（無い商品の読取り等）で、ERROR レベルが記録されること
- 在庫がマイナスになる操作で、WARN レベルが記録されること

---

### 70.9 ログ出力フォーマット例

```
2026-04-13T14:30:00.123+09:00  INFO inventory_system_tauri_scaffold_lib::mnt::diagnostic_log: 診断ログ初期化完了
2026-04-13T14:30:00.456+09:00  INFO inventory_system_tauri_scaffold_lib::db: DB初期化完了 schema_version=25
2026-04-13T14:32:01.790+09:00  WARN inventory_system_tauri_scaffold_lib::biz::inventory_service::common: 在庫マイナス警告 product_code="NU-0023" stock_after=-2
2026-04-13T14:33:00.100+09:00 ERROR inventory_system_tauri_scaffold_lib::cmd: CMD層エラー error=DatabaseError(QueryFailed("FOREIGN KEY constraint failed"))
```
