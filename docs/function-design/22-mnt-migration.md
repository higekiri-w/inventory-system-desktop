## 3. MNT-03: スキーママイグレーション

### 3.1 モジュール構成

[マイグレーション管理](../../src-tauri/src/db/migration.rs) の `migrations()` が適用順を定める。初めの 1 本は起点（`src-tauri/src/db/schema_v_base.rs` の `BASE_SCHEMA`、版は `BASE_VERSION` = 26）で、空の DB に全部の表・索引・初期データを作る。アプリが扱える最大の版は `app_max_version()` が登録から求める。列と表の意味は [db-design](../DB_DESIGN.md) が持つ。

### 3.2 migrate

**関数要求**: schema_versionsテーブルを確認し、未適用のマイグレーションを順番に実行する

**シグネチャ**:
```
fn migrate(conn: &DbConnection) -> Result<(), DbError>
```

**処理ステップ**:
1. 渡された同じ接続で、DDL を発行せずに版を読む（MNT-03-D11）: schema_versionsテーブルの存在チェック（SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='schema_versions')）。存在しない → current_version = 0。存在する → SELECT MAX(version) FROM schema_versions → current_version（NULLなら0）。存在確認・読取りのその他の失敗 → DbError::MigrationFailed（版 0 に倒さない）
2. current_version をコード内のマイグレーションリストの最大 version（app_max。リストから導き、数値を別に書かない）と比べ、current_version > app_max → DbError::SchemaNewerThanApp { db_version: current_version, app_max } を返す。DDL もどの migration も始めない（MNT-03-D11）。0 以外で起点（`BASE_VERSION`）より小さい版（負の版も）→ DbError::SchemaOlderThanBase { db_version } を返す。同じく何も書かない
3. schema_versionsテーブルを確保（CREATE TABLE IF NOT EXISTS）
4. `migrations()` の登録から current_version より大きいものを取得
5. 各マイグレーションについて順番に:
   a. BEGIN
   b. SQLを実行
   c. INSERT INTO schema_versions (version, applied_at) VALUES (?, 現在日時)
   d. COMMIT
   e. いずれかのステップで失敗（c で書いた行が 1 行でないときを含む）→ ROLLBACK → DbError::MigrationFailed(詳細)を返す（詳細にはバージョン番号と失敗SQLの概要を含める）
6. 全て成功 → Ok(())

**エラーハンドリング**:
- DB の版がアプリの最大より新しい → DbError::SchemaNewerThanApp（step 2、論理的な書込みの前。MNT-03-D11）
- DB の版が起点より小さい → DbError::SchemaOlderThanBase（step 2、論理的な書込みの前）
- 版の読取り失敗（schema_versions が無い場合を除く）→ DbError::MigrationFailed
- 個々のマイグレーションSQL失敗 → そのバージョンのROLLBACK。それ以降は実行しない
- エラーメッセージにはバージョン番号と失敗したSQLの概要を含める
- ROLLBACK 自体が失敗した場合の契約は **MNT-03-D1**（下記）に従う。`conn.execute_batch("ROLLBACK;").ok()` のような失敗の無言破棄は禁止

**MNT-03-D1: ROLLBACK / COMMIT 失敗の記録と併合**

- 決定: SQL 実行・バージョン記録の失敗後に実行する ROLLBACK が自身も失敗した場合、(1) `tracing::error!` で記録し、(2) 返す `DbError::MigrationFailed` のメッセージへ元エラーと ROLLBACK エラーを併合し、「transaction 状態不明」であることを明示する（例: `v{n} SQL実行失敗: {e}（ROLLBACK も失敗: {e2}、transaction 状態不明）`）。全 ROLLBACK 箇所に共通ヘルパー（`db/migration_tx.rs`）で適用し、個別再実装をしない
- **COMMIT 失敗も本契約の対象とする（PR #14 Codex P2-3）**: SQLite は SQLITE_BUSY での COMMIT 失敗時に transaction を active のまま残す。COMMIT 失敗時は `Connection::is_autocommit()` で transaction 状態を確認し、transaction 中なら ROLLBACK を試行して結果を上記の併合規則で報告する
- Why: ROLLBACK 失敗を `.ok()` で破棄すると、呼び出し元は transaction が閉じたと誤認する。接続が transaction 中または lock 保持のままなら後続処理が二次エラーを出し、最初の応答だけでは復旧不能状態を診断できない（監査 P3-1 系列の P3-3）
- Rejected alternatives: ROLLBACK 失敗時の自動再試行（lock 起因では悪化するだけで、migration は起動時実行のため再起動が最短復旧）/ ROLLBACK 失敗を独立エラーとして元エラーを差し替える（一次原因を隠す）
- 見直し契機: migration を起動時以外から呼ぶ経路（例: 実行中の restore 後再初期化）を追加するとき

**MNT-03-D11: アプリより新しい版の DB を論理的な書込みの前に拒否する（2026-09-25）**

- 決定: `migrate` は最初の処理として、渡された同じ接続で DDL を発行せずに版を読み（step 1）、`migrations()` の最大 version より新しければ `DbError::SchemaNewerThanApp { db_version, app_max }`、0 以外で起点より小さければ `DbError::SchemaOlderThanBase { db_version }` を返す（step 2）。比較は DB に論理的な書込みをする処理（`schema_versions` の `CREATE TABLE IF NOT EXISTS` 等の DDL、migration の BEGIN、`schema_versions` の INSERT）よりも前に置く。`configure_database` の PRAGMA（`journal_mode = WAL` を含む）の順は変えず、読取りをその前へ動かさない
- 何を書かないか: DB の論理内容（表・行）・`schema_versions`・操作ログ・自動バックアップ。起動では操作ログの削除・起動時の自動バックアップ・復元後処理の補完が `prepare_database` の後にあるため、拒否すればどれも走らない。起こり得る物理的な書込みは SQLite の open / close によるもの（残った `-wal` の取込みと `-wal` / `-shm` の消去〈checkpoint〉と、rollback-journal mode の file〈`VACUUM INTO` で作った backup を復元した直後〉の `journal_mode` の header の書換え）で、どちらも論理内容を変えない
- 同じ接続で DDL の前に読む理由: 別の read-only 接続は DB file が無い初回起動で開けない。同じ接続なら `schema_versions` が無い DB を版 0 と読み、最新版まで migrate できる。`schema_versions` が無いときだけ版 0 とし、その他の読取り失敗を版 0 に倒さない（新しすぎる DB を空の DB と誤認して書き込まないため）
- 起動の文言: lib.rs は `SchemaNewerThanApp` だけを `StartupDatabaseError::SchemaNewerThanApp` へ写し、§12.4 の固有の文言で dialog を出して setup を Err で終える。`DatabaseInit` の「再起動してもう一度」は再起動で直らないため文言を分ける。`SchemaOlderThanBase` も同じく専用の文言を出す。他の init 失敗は `DatabaseInit` のまま。起動は 版の読み → migration の前の控え（§25 の MNT-03-D26。版が起点以上で app_max より小さいときだけ）→ `migrate` の順で、新しすぎる DB と起点より前の DB では控えを作らずに `migrate` の step 2 が拒む
- 復元への波及: 復元は差し替えた file を `open_existing_database` で開く。この関数は、起点の SQL を流す前に、起点より小さい版（版の無い 0 と、負の版も）を `SchemaOlderThanBase` で断る。版の無い file に起点の表を作ると、壊れた控えの復元が空の DB で成功してしまうからだ。空の file から DB を作るのは起動だけにする。新しすぎる版は `migrate` の step 2 が断る。どちらも、既存の「開けなければ現在の DB に戻す」経路で `RestoreError::Recovered` になる（71 §71.7）。復元の前の確かめ（71 §71.12 `inspect_backup`、MNT-01-D9）は step 1 の版の読取り（`read_current_version_without_ddl`）を同じ関数として共有し、起点より小さい版の file を読めない控えとして返す。使える控えかの判定・PC の外への写し・画面の確かめが、この 1 か所を通る。差し替え後の open の拒否は、確かめの後に file が替わったときの最後の守りとして残る
- 回復: 新しすぎる DB は、新しい版のアプリを入れ直せばそのまま開ける（論理内容は不変）。起点より前の DB を開くアプリは配らない。店へ渡した版が無く、残す DB も無いため（[project-memory](../project-memory.md) の Stable Facts、D-201）
- Why: 旧版のアプリが新しい DB に書くと、旧版の知らない列・表・制約を無視した書込みでデータを傷める。書込みの前に止めるのが最も安全
- Rejected alternatives: 読み取り専用で起動（画面ごとの書込み禁止が要り範囲が大きい）/ 警告して続行（書込みが起きる）/ 別の read-only 接続で先に版を読む（初回起動で開けない）
- 見直し契機: SQLite の版を上げて旧版の SQLite が読めない構文を使うとき（旧版では `sqlite_master` の読取りで失敗し `DatabaseInit` に落ちる）、または古い版のアプリで新しい DB を読む互換を設けるとき

### 3.3 起点の schema

**MNT-03-D21: 店に配る版を決めるまでは起点を直し、決めた後は 1 段ずつの移行を足す（D-123、D-201）**

- 決定: 表・列・初期データを変えるときは、店に配る版を決めるまでは `BASE_SCHEMA` を直し、`migration.rs` の test が固定する hash も替える。移行は足さない。配る版を決めた後は起点を直さず、新しい版の移行を `migrations()` に足す。初期データの直しも同じ。`departments` は [master-tables](../db-design/master-tables.md) §2 の「初期データ（全21部門）」と同じ値にする。
- 理由: 店の PC の DB は初回の導入で空から作られるので、起点の直しが店の DB に届く。配った後に起点を直しても、版が同じ店の DB には届かず、新しく作った DB とだけ形が違ってしまう。
- 起点を直した後の開発・試験の DB: 起点の番号も 1 つ上げると、前の形の DB と控えは、中を変えずに断られる（番号を据え置くと、前の形のまま開いてしまう）。使っていた DB は、アプリを止め、データの folder（`src-tauri/tauri.conf.json` の `identifier` の名前の folder。Windows は `%APPDATA%\com.inventory-system.desktop`）ごと別の場所へ移してから起動する（作り直しの手順）。新しい folder に空の DB ができる。控えの保存先を別の folder にしていたら、それも空の folder に替える。同じ folder のままだと、前の控えがその日の控えに数えられて新しい控えができず、前の控えも保存の日数が過ぎると消える。復元の途中の遺物（71 MNT-01-D5）も folder ごと移るので、新しい DB に前の復元の記録は書かれない。
- 棄却: 起点の版の番号を 1 から振り直す（前に作った DB と見分けられず、違う形の DB をそのまま開く）/ 直すたびに移行を足す（開発・試験の DB のためだけの版が、配った後も残る）。
- 再検討: 店に配る版を決めたとき（[Plans](../Plans.md) の導入の前の関門）。

---

## 12. 起動の失敗の知らせ方

### 12.4 lib.rs 起動契約（MNT-03-D4）

- 決定: lib.rs setup hook は、DB の準備の失敗で起動を中止する（fail-closed）。中止時は operator へ可視のエラーダイアログで、原因と直し方を表示し、**表示完了（または表示不能の確定）後にのみ**終了する。詳細は診断ログに記録する
- **表示機構の制約（PR #14 Codex P2-2）**: `tauri_plugin_dialog` の `blocking_show` は公式 API doc が「main thread context で使用してはならない」と明記しており（tauri-plugin-dialog 2.7.1 の vendored source lib.rs:355-356 で確認済み）、setup hook（main thread）での同期表示を機構として指定しない。**実装 PR1 確定形**: Windows は専用 worker thread で Win32 `MessageBoxW` を表示し、setup thread が `join` で表示完了を待ってから `Err` を返す。Contract Probe の native pre-window 表示で可視性を確認済み。thread panic / API 表示不能時も診断ログを残して fail-closed 起動中止を維持する（`blocking_show` worker は main-thread dispatch との相互待ち、callback は pre-window 可視化不能のため不採用）
- Why: 失敗を記録だけして続けると、空の DB が新しく作られ、元のデータが見えなくなる（operator にはデータ全損に見え、空 DB への誤入力も進行する）。可視の起動失敗（データ無傷 + 再試行可能）の方が安全側

MNT-03-D4 の fail-closed + `show_pre_window_fatal`（Windows は `MessageBoxW` worker thread + `join`、非 Windows は既存の `eprintln!` fallback）を、release build で operator から見えなかった起動失敗へ次のとおり拡張する。

| 22 側 decision ID | Plan Packet | 契約 |
|---|---|---|
| MNT-03-D5 | SPEC-SFV-D1 | `app_data_dir` 取得・保存場所作成・`DatabaseInit`・Tauri `.run()` の各失敗は、固有の operator 文言と raw detail を dialog 表示してから Err 伝搬または非 0 終了する。`.run().expect(...)` は使用しない |
| MNT-03-D6 | SPEC-SFV-D2 | 診断ログ初期化前の `app_data_dir` 取得 / 保存場所作成失敗は dialog のみを許容し、ログ初期化の再試行を行わない。当該文言に診断ログ誘導を含めない |
| MNT-03-D7 | SPEC-SFV-D3 | `StartupDatabaseError::DatabaseInit` は具体的な operator 文言を `Some` で返す。`operator_message()` の `Option<String>` signature と将来 variant 用の defensive fallback は維持する |
| MNT-03-D8 | SPEC-SFV-D4 | `.run()` Err 後の dialog 経路を Windows L3 で確認できる debug 限定 hook を設ける。`INVENTORY_SIMULATE_RUN_FAILURE=1` は plugin setup を失敗させて実際の `.run()` Result を Err にし、handler の直接呼出しで代替しない。hook は `#[cfg(debug_assertions)]` により release から排除する |

operator 文言の固定部は次のとおりで、いずれも末尾に改行と raw error detail（`\n{details}`）を付ける。

| 失敗区分 | 固定部 |
|---|---|
| `app_data_dir` | アプリのデータ保存場所を確認できなかったため、起動を中止しました。パソコンを再起動してもう一度お試しください。繰り返し失敗する場合は管理者へ連絡してください。 |
| 保存場所作成 | アプリのデータ保存場所を作成できなかったため、起動を中止しました。ディスクの空き容量を確認し、パソコンを再起動してもう一度お試しください。繰り返し失敗する場合は管理者へ連絡してください。 |
| `DatabaseInit` | データベースの準備に失敗したため、起動を中止しました。アプリを再起動してもう一度お試しください。繰り返し失敗する場合は診断ログ（アプリのデータフォルダ内）を添えて管理者へ連絡してください。 |
| `SchemaNewerThanApp`（MNT-03-D11） | このデータは、より新しい版のアプリで使われています。この版のアプリで書き込むとデータを傷めるおそれがあるため、起動を中止しました（データは変更していません）。新しい版のアプリを入れ直してから起動してください。わからない場合は管理者へ連絡してください。 |
| `SchemaOlderThanBase`（MNT-03-D11） | このデータは、使い始める前の版のアプリで作ったものなので開けません。起動を中止しました（データは変更していません）。管理者へ連絡してください。 |
| `PreMigrationBackup`（MNT-03-D26、§25） | 更新の前の控え（バックアップ）を作れなかったため、起動を中止しました。今回の起動では、データの形を新しい版に切り替える作業を始めていません。試した保存先と理由: {保存先ごとに「場所（理由）」を ・ でつなぐ}。バックアップ用の USB メモリを外しているなら、その USB メモリを差してからもう一度起動してください。表示された理由が空き不足なら、その保存先の空きを作ってからもう一度起動してください。それ以外のときは、この画面の内容を添えて管理者へ連絡してください。 |
| `.run()` | アプリを起動できませんでした。アプリを再起動してもう一度お試しください。繰り返し失敗する場合は管理者へ連絡してください。 |

- 正常起動では fatal 文言生成・dialog 表示を呼ばない。RestoreReconcile（復元の遺物の解消の失敗）の文言は lib.rs の `operator_message` が持つ
- Why: `windows_subsystem = "windows"` の release build では console がなく、dialog のない setup / `.run()` 失敗は operator に原因と対処を伝えられない。既存の app handle 非依存 helper へ合流させ、起動続行や自動回復を追加せず可視性だけを補う
- Rejected alternatives: `tauri_plugin_dialog` の同期表示（上記 main-thread 制約）/ 診断ログ初期化前のログ再試行（filesystem 失敗を再帰させる）/ `.run()` の panic 維持（release で不可視）/ L3 hook から handler を直接呼ぶ低忠実度 simulation（実 `.run()` Err 後の process 状態を検証できない）
- 見直し契機: 非 Windows の配布対象化、起動失敗の自動回復・リトライ、または pre-window dialog 機構自体を置換するとき

## 16. 前の版のアプリへ戻す

**回復**（R4）: `migrate` は migration ごとに COMMIT する（§3.2 の処理ステップ 5）ので、同じ起動で先に成功した migration の版は残る。前の版でそのまま開けるのは、残った版が前の版のアプリの最大以下のとき（その起動の最初の migration で止まったとき）だけで、それ以外は下の手順で更新の前の backup に戻す。更新が成功した後に前の版へ戻す経路は、アプリの中の復元（[71](71-mnt-backup.md) §71.7）では作れない。前の版のアプリは、新しい版の DB で起動を中止し（MNT-03-D11、§12.4 の文言）、復元の画面に届かない。新しい版のアプリで更新の前の backup を復元すると、open の migrate が migration を適用し直す（新しい版のまま古い時点のデータへ戻す経路で、前の版へ戻す経路ではない）。前の版へ戻すのは、管理者がアプリの外で行う次の手順だけにする（店の利用者の操作にしない。本節が正本）。71 の restore の契約（退避・manifest・reconcile）は変えず、この手順はアプリが止まっている間の file の置き換えで、71 の遺物を作らない。

1. 戻す控えを決める。既定は、新しい版の起動が最初の migration の前に作った控え（§25 の MNT-03-D26。前の版のままで、設定の保存先にあり、そこで作れなかった起動の分は既定の `{app_data}/backups` にある）。前の版の扱える版の控えのうち、戻す先の backup（[msi-distribution-runbook](../msi-distribution-runbook.md) の流れ 5 の「前の版と入力の基準」。照合の合わなかった版で流れ 3 をし直しても変わらない）を作った流れ 3 に続く更新の、控えを作った最初の起動のものを選ぶ。この控えを特定できないとき（その更新のどの起動も控えを作らなかったときを含む）だけ、戻す先の backup（更新の前に前の版のアプリで作った手動の backup〈71 §71.4〉で、配布の記録に名前と SHA-256 がある）を使う。migrate の後に作られた backup（起動時の自動の backup〈71 §71.9〉を含む）は、版が前の版のアプリの最大を超えていれば使えない（手順 4 で確かめる）
2. アプリを止める（窓を全部閉じ、プロセスが残っていないことを確かめる）
3. 何も動かす前に、復元の中断の遺物が無いことを確かめる: `{db_path}.restore_manifest`・`{db_path}.restore_manifest.tmp`・`*.restore_backup` のどれかがあれば手順を止める（起動の reconcile〈71 MNT-01-D5〉が扱う状態。手で消さず、file も動かさない）
4. 何も動かす前に、戻す backup を確かめる: backup の写しを別の場所に作り、写しを読み取りだけで開いて、`SELECT MAX(version) FROM schema_versions` が、戻すアプリの起点の版以上、最大の版以下で、`PRAGMA integrity_check` が `ok`。違えば別の backup で確かめ直し、合う backup が無ければ手順を止める（ここまでは `{db_path}` と `-wal`・`-shm` を動かさない）
5. 今の DB を保全する: `{db_path}` と、あれば `{db_path}-wal`・`{db_path}-shm` を、消さずに日付の付いた別の folder へ移す（更新の後に入れたデータはここにだけ残る）
6. 手順 4 で確かめた backup の写しを `{db_path}` に置く（backup は `VACUUM INTO` の 1 file なので `-wal`・`-shm` は置かない）
7. 前の版のアプリを入れて起動する。遺物が無いので reconcile は何もせず、版がそのアプリの扱える範囲なので migrate は開ける

更新の後に入れたデータは戻らない（手順 5 で保全した file にだけ残る）。逆変換の migration は作らない。

## 21. 版の番号の取り直し

**MNT-03-D22 / D-143**: 移行の版の番号は、main へ入る順で取る。先に merge する側が小さい番号を取り、後から merge する側が file 名・`mod` の行・`migrations()` の登録を取り直す（`docs/DEV_WORKFLOW.md` Review Rules の連番の registry の項）。`migrate` は今の版より大きい migration だけを当て、版の欠けを確かめないので、main に欠けを残すと後から足した小さい版が当たらない。欠けと重複は `migration.rs` の test（版が起点から欠けの無い昇順の連番であること）が止める。

取り直す前の番号で migration を通した開発・試験の DB は、取り直した番号の build で開く前に、その migration の前の控えに戻すか、§3.3 の手順で作り直す。戻さずに開くと、同じ番号を取った別の migration が記録済みと見なされて当たらない。

## 25. MNT-03 追加: migration の前の控え（D-162 (4)）

**MNT-03-D26 / D-162 (4) / D-114**（Plan Packet `docs/plans/2026-11-27-migration-backup.md`、導入の前の関門 3 の (3)）: 起動の DB の準備（`src-tauri/src/lib.rs` の `prepare_database_with_init`）は、`init`（`db::open_configured_database`。DB の open と PRAGMA だけ）の後に `read_current_version_without_ddl` で版を読み、`BASE_VERSION <= 版 < app_max_version()` のときだけ、最初の migration の前にその版のままの控えを `create_backup`（[71](71-mnt-backup.md) §71.4）で作ってから `migrate` する。

- 保存先（owner の決定、repo 外の回答台帳 TD-930）: `resolve_backup_dir`（71 §71.9）の保存先。そこで作れなければ、その保存先が既定の `{app_data}/backups` と違うときだけ既定で作る。`resolve_backup_dir` の DB の error（設定を読めない）のときも既定で作る（起動の自動 backup の MNT-01-D2「読めない設定で既定へ fallback しない」は変えない）。既定でも作れなければ migration を 1 つも当てずに起動を止め、窓の前の dialog（§12.4 の MNT-03-D4・D5）に下の文を出す。
- 保ち方（TD-931）: 控えは普通の backup と同じ名前（71 §71.3）と folder で、設定の保存先の控えは通常の保持日数の掃除（MNT-01-D3）が走ったときにその対象になり、PC の外の控え（71 §71.11）にも写る。`backup_enabled` を見ない（設定で外せない）。`cleanup_old_backups` を呼ばない。
- 作らない場合: 版が `app_max_version()` と同じ DB、DB の無い初回の起動（版 0）、起点より前の DB と新しすぎる DB（MNT-03-D11。何も書かずに断る）。
- 順: reconcile（71 MNT-01-D5）の後。前の版の控えの復元（[71 §71.7](71-mnt-backup.md)）の中の migrate は変えない（`open_existing_database` は控えを作らない）。
- 文言の固定部: §12.4 の表の `PreMigrationBackup` の行（末尾の `\n{details}` は DB の版とアプリの扱える版。設定を読めなかったときはその error も）。理由は控えの作成の `Err` の文をそのまま出す。設定を読めなかったときは、試した保存先の 1 つ目を「設定の保存先（設定を読めませんでした）」にする。前の版のアプリを入れ直す案内と、「この起動ではデータを変更していません」の保証は置かない（前の起動で migration が途中まで当たっていると前の版でも開けない。§16「回復」。同じ起動で控えの前に reconcile〈71 MNT-01-D5〉が退避していた DB を戻していることがある）。
- 例外と抜け道: 控えは「その起動の最初の migration の前」の版で、同じ起動で後の migration が止まった DB の次の起動の控えは途中の版になる（最初の起動の控えは残る）。止まる起動を繰り返すと起動のたびに PC の中の保存先に控えが増える（同じ日・同じ版で作らない形は足さない。見直しは再起動の繰返しが運用で起きたとき）。控えは正式名なので §71.8 の今日の backup と定時の後の backup の判定に数える（定時の後に作れば、migration の後の版の自動 backup はその日のうちの起動では作られない）。既定へ移った控え（設定の保存先が別のとき）は、復元の画面の一覧・保持日数の掃除・PC の外の控え・§71.8 の判定のどれにも入らない。owner はこれを例外として受け入れた（TD-957）。USB メモリなどを差し直した後は、手動のバックアップ（バックアップ画面の「今すぐバックアップを作成」）で今のデータを保存できる（作るのは今の DB の控えで、更新の前の控えは既定の場所に残る）。前の版へ戻す管理者の手順（§16「回復」）はこの控えも拾う。控えの後に `create_backup` の手順が前の版の DB へ操作ログ `backup_create` を 1 行書く（控えには入らない）。PRAGMA（`journal_mode = WAL`）は今どおり控えの前に当たる（MNT-03-D11 の物理的な書込みと同じ）。
- Why: migration は版ごとに COMMIT し、前の版のアプリは新しい版の DB を開けない（§16「回復」）。前の版へ戻す材料を更新の前の手作業に頼らず、アプリが戻せない変更の前に作る（D-162 (4)、TD-674・TD-679）。
- Rejected alternatives: 設定の保存先だけ（抜いた USB メモリなどだと差すまで起動できず、設定の画面にも届かない）/ 設定を読めないときは既定を試さずに止める（作れる控えを試さずに起動できなくなる）/ いつも既定の folder（設定の保存先と PC の外の控えに写らない）/ 別の名前・folder にして保持日数の掃除から外す（足す code と画面の扱いが増える）/ 作れなくても warn で続ける（D-162 (4) の「作れなければ止める」に反する）。
- test: 起点の後の移行が無い間は、合成の移行を test の中だけで足して（`db::migration::synthetic`）起動を流す（`lib.rs` の `test_startup_req903_d26_*`）
- 見直し契機: 自動更新（backlog の保留「アプリの自動更新（updater）」）を入れるとき、店の人の更新の手順の lane がこの控えに別の保ち方を要るとしたとき、店の大きさの DB で窓が出るまでの待ちが長すぎたとき（packet の Contract Probe P1）、控えに残すと困る key が増えたとき。
