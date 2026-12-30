# Plan Packet: 診断ログを書けなくても起動し、panic と画面の側の失敗を残し、PC の時刻で書く

店に届く物: 画面は何も変わらない。その日の診断ログの file に書けない時も、アプリが開くようになる。店でおかしくなった時は、後から管理者が診断ログを見ると、裏側が panic した所と、「この画面を開けません」「データを読めませんでした」「保存できませんでした」になった所が、画面に出た番号と同じ時計で残っている（owner の決定、repo 外の回答台帳 TD-2205 の目的）。

始められる時: 計画が固まれば、すぐ。画面をつなぐ列・整理・「点検」の画面（`docs/behind-screen-plan`）を待たない。「点検」は、この PR が書く 70 の決まりを使う。

## Workflow State

- Risk: R3
- Plan Commit: 094385fbf5e494ad733fd65c03a04e88f03a35a0
- Amendments: none

## Risk

Risk: R3

Reason: Tauri command を 1 つ足し、起動の順の初めと、書込みの列の失敗の受け口に触れる（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers)）。DB・画面の文・画面の動き・依存は変えない。

## Goal

Goal Invariant:

### 最小完了条件

1. その日の診断ログの file を開けなくても、アプリは起動し、ふだんどおり使える。
2. 裏側のどの thread の panic も、画面の側で受けて捨てていた例外も、受けていない例外も、種類と場所の 1 行が残る。
3. 行の時刻が、操作ログと、画面に出る番号の時刻と同じ時計で読める。

### 失敗定義

- ログを書けない時・送る口が失敗した時・panic の hook が動いた時に、アプリの動きか画面が変わる。
- 商品の名・打った字・会計の中身・鍵が、この PR の足す口から診断ログに入る。
- 同じ失敗の続け打ちで、file が埋まる。

### 非目的

- file の区切りを PC の 0 時にすること（70 の MNT-04-D2 に訳）。
- 失敗を店の人に知らせること、画面の文を足すこと、外へ送ること。
- 診断ログを画面で読むこと（「点検」の計画が持つ）。
- 前から在る行の中身を替えること。断りの文に商品の名が入ること、自動のバックアップとレジの command の panic の文が入ることは、70 に事実として書くだけにする。
- `(async)` の command が panic した時に、画面が返事を待ち続けること。残すだけで、直さない。
- 場所を元の code の行に直して書くこと。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `bcb88d9e`。

| file | 変更 |
|---|---|
| `src-tauri/src/mnt/diagnostic_log.rs` | `init_diagnostics`: 失敗を返す `builder` に替え、ずれを覚える時計（tracing の timer と hook が共に使う）と、panic の hook を足す。試験 |
| `src-tauri/src/cmd/settings_cmd.rs` | `record_ui_failure`。試験 |
| `src-tauri/src/lib.rs` | command の登録 2 か所。`init_diagnostics` に版を渡す |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成し直す |
| `src/ui/data/fail.ts`（新しい） | `tell(where, e, parts?)` |
| `src/main.tsx` | `window` の `error` と `unhandledrejection`、`createRoot` の `onCaughtError`、`open()` の 3 つの受け口、× の受け口の 1 つ |
| `src/ui/data/load.ts` | `read` が、例外を `tell` に渡す |
| `src/ui/data/send.ts` | 返事を失った所で `tell` を呼ぶ |
| `src/ui/data/goods.ts` | `askNow` が、窓を読み直す前に `tell` を呼ぶ |
| `src/ui/data/box.ts` | 途中の仕入れ 1 件を開けない所 |
| `src/ui/data/backup.ts` | 復元の `ask`・`saved`・`forgetDone`・`newId` と、今 `console.error` に書いている 2 か所 |
| `src/ui/check/sample/back.ts` | 見本の裏側に `recordUiFailure` |
| `src/ui/check/fail.test.ts`（新しい） | U1〜U4 |
| `src/ui/check/port.test.ts` | command を呼んでよい `data/` の file の一覧に `fail` を足す |
| `src/ui/check/load.test.ts`・`partner.test.ts`・`edit.test.ts` | 偽の裏側の頭に 1 行ずつ。下の「在る試験の足場」 |

変えない物: `src/ui/Frame.tsx`・`src/ui/parts.tsx`（`Catch`）、`src-tauri/Cargo.toml`・`Cargo.lock`、`package.json`、`scripts/check-command-drift.sh`。

`tell` の書き方で決めておくこと:

- 送る所は `async` の関数にして、`await` を `try` で囲む。`.catch` を直に呼ばない。見本の裏側の返事は `then` だけを持つためだ。
- 今 `console.error` に出している物は、`tell` の中で今と同じに出す。
- `Error` でない物を捨てるのは `tell` の中の 1 か所。
- 数える 5 つ・50 件と、裏側の 1,000 字には、名を付ける。

### 在る試験の足場

3 つの試験の file は、偽の裏側に届いた command を全部数えて比べる。この PR の後は、失敗の場面で `record_ui_failure` が 1 つ増え、その分で落ちる。見たいのは、読む・書く command の順なので、偽の裏側の頭で、この command だけを数えずに返す 1 行を足す。期待する値と確かめの文は 1 字も変えない。

### 一緒に書いた設計

[70](../function-design/70-mnt-diagnostic-log.md)（MNT-04-D2〜D4、「書いてはいけない物と、入ることがある物」、§70.2・§70.4・§70.6・§70.8）、[43](../function-design/43-cmd-settings-log.md) §43.5.2、[50](../function-design/50-ui-read.md) の UI-READ-D5、REQ-701、`docs/architecture/cmd-task-specs.md`、`docs/FUNCTION_DESIGN.md`。

## Acceptance Criteria

Rust は `src-tauri/` で `cargo slot` を付けて流す。

- AC1　`cargo slot test` が全部 `ok`（R1〜R6 と integration を含む）。`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`cargo slot run --bin generate_traceability -- --check`、`bash scripts/check-command-drift.sh` が exit 0。
- AC2　`npm test` が全部通る（U1〜U4 を含む）。下絵との比べは、操作のたびに違い 0。`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build` が exit 0。
- AC3　Test Plan の誤り M1〜M25 を 1 つずつ入れると、名指しの試験が `FAILED`（画面は `AssertionError`）になり、戻すと `ok` になる。
- AC4　`git diff <起点> -- src-tauri/Cargo.toml src-tauri/Cargo.lock package.json package-lock.json src-tauri/capabilities scripts src/ui/Frame.tsx src/ui/parts.tsx` が空。
- AC5　`rg -n 'console\.error|catch \{|catch\(\(\) =>' src --glob '!src/ui/check/**' --glob '!src/lib/bindings.ts'` の当たりが、次だけ: `fail.ts` の 2 つ、`main.tsx` の × の受け口を置けない所、`fit.ts` の 2 つ、`sales.tsx` と `sheet.tsx` の印刷。`then` の 2 つ目の関数は、この `rg` では数えない。今は 3 つで、`send.ts` の返事を失った所と `askNow` は `tell` に渡し、`backup.ts` の `or` は画面に出す（例外は、手前の `read` が渡している）。
- AC6　`git diff <起点> -- src/ui/check/load.test.ts src/ui/check/partner.test.ts src/ui/check/edit.test.ts` が、file ごとに足した 1 行だけ。
- AC7　`bash scripts/doc-consistency-check.sh` と `--target plan` が ERROR 0。

## Design Readiness

- **引用する設計正本**: 70 の §70.2・§70.4〜§70.8 と MNT-04-D1〜D4、43 §43.5.2・§43.7、40 の CMD-ERR-D1・D2、45 の SPEC-LINK-D6、50 の UI-READ-D1・D5、51 の UI-RST-D3・D4、52 の UI-WRITE-D1・D3・D7・D11、71 の MNT-01-D16、REQ-701〜703、ADR-002、D-153。
- **設計成果物**: updated in this PR。packet にだけ在る判断は、`tell` の書き方の 4 つだけ。
- **当日の file を開けない時**: 今は `rolling::daily` が、DB の初期化より前に panic し、アプリが開かない。小さい試しで、その日の名の folder を置いて再現した（`initializing rolling file appender failed`）。`builder` は失敗を返し、`lib.rs` の今の `if let Err` が受けて続く。途中で次の日の file を開けない時は、crate が前の日の file に書き続ける（0.2.4 の `refresh_writer`）。
- **hook の確かめ**: 同じ試しで、別の thread の panic と、`catch_unwind` で受けた panic の後も動き続けた。その日の file を開けない時も、サブスクライバーを登録できない時も同じで、後の場合は hook の行が残った。hook の行と tracing の行は、同じ file に、起きた順に入った。
- **画面の側の確かめ**: `tell` を写しに下書きし、裏側だけを偽にして開いた。

| 場面 | 送った字 |
|---|---|
| 開く途中で画面の code が落ちる | `open TypeError` と、`goods.ts`・`load.ts`・`main.tsx` の場所 |
| 保存した後の読み直しで落ちる | `reread goods TypeError` と、`goods.ts` の場所。口が返す・断る・返事をしない、のどれでも、すぐに窓を 1 回読み直し、それまでに「保存しています」は出ない |
| 描けない物を子に渡す | 5 つとも React の中で、最後の 1 つが描いていた部品 `goods.tsx:627:16` |
| 文が 3 行で、終わりが `at SAMPLE001.js:1:2`、`name` も `SAMPLE001` | `reread goods other` と、本当の跡の場所だけ |
| 裏側が保存を断る（番号つき、文字） | 送らない |
| 裏側が起動の読取りを断る（番号つき、文字） | `open boot Error` と、`load.ts` の断りの行の場所 |

- **在る試験**: 同じ下書きで、`load`・`partner`・`edit`・`send`・`restore`・`receive`・`port`（下絵との比べを含む）の 7 つを流した。足場の 1 行ずつ（`port` は file の一覧）を足すと全部通り、期待は変えていない。型の検査も通った。
- **くり返しの止め方**: 画面は、窓を読み直すまで同じ字を 1 回、違う字も 50 件まで。裏側は 1 件 1,000 字まで。panic は数を絞らない（MNT-04-D3 に訳）。
- **前提・制約と延期した design gap**: 例外の文を残さないので、同じ場所で違う訳の失敗は見分けられない。文字の断りは残さない。起動の時に Windows へ時刻のずれを聞けないと、今と同じに起動が止まる（すぐ後の、古い file の掃除も `chrono::Local` を使う。この PR は変えない）。起動の `setup` の初めより前の panic と、`main.tsx` を読み込む前の失敗は残らない。WebView2 で、跡の形と、窓が替わる前に送り終えるか（終えなければ残らない）は未実測。跡の形は、試験の Node と同じ V8 の物。取り出せない時も、受けた所・画面・種類は残る。
- **絶対保証の抜け道**: 「中身を書かない」は、この PR が足す口に言う。前から在る行に入る物は、70 の表のとおり。
- **実機の確かめ**: 要らない。起動・panic・時刻は、子のプロセスで本当の `init_diagnostics` を動かして見る。店の版での見え方は、「点検」の L3-2 が見る。
- **owner に聞くこと**: 無い。
- **判定**: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-702（初期化に失敗しても起動を続ける） | REQ-700 の文書、70 §70.4 | `diagnostic_log.rs` の `builder` | R1 | 非対象 |
| MNT-04-D3 | 70 §70.4 | `diagnostic_log.rs` の hook、`lib.rs` の版 | R1・R2 | 非対象 |
| MNT-04-D2 | 70 §70.4 | `diagnostic_log.rs` の時計 | R3・R6 | 非対象 |
| MNT-04-D4 | 70 §70.4 | `fail.ts` と、呼ぶ 6 file | U1〜U4、AC5 | 非対象 |
| 43 §43.5.2 | 43 | `settings_cmd.rs`・`lib.rs` | R4・R5、`check-command-drift.sh` | 非対象 |
| 書いてはいけない物 | 70 §70.4 | 足す口だけ | R2・U2 | 非対象 |
| MNT-04-D1 | 70 §70.5 | 変えない | 在る `test_cleanup_req700_*` | 非対象 |
| MNT-01-D16、43 §43.7（自動のバックアップの panic は、訳の文を書き、次の回へ進む） | 71、43 | 変えない。hook の行が 1 つ増える | 在る `test_auto_backup_timer_req901_d16_*` | 非対象 |
| CMD-ERR-D1・D2 | 40 | 変えない | 在る `error_boundary_static_test.rs` と `cmd/mod.rs` の試験 | 非対象 |
| SPEC-LINK-D6 | 45 | 変えない | 在る `square_api.rs` の試験 | 非対象 |
| UI-READ-D1・D5 | 50 | 見え方は変えない | 在る `load.test.ts` の「読めなければ 0 商品と言わず…」と「描く間の例外は、その画面だけで受ける」 | 非対象 |
| UI-WRITE-D1・D3・D7・D11 | 52 | 見え方と列は変えない | 在る `send.test.ts`・`partner.test.ts`・`edit.test.ts` の「書けた後に読めなければ…」 | 非対象 |
| UI-RST-D3・D4 | 51 | 見え方は変えない | 在る `restore.test.ts` の「戻した後に窓を読み直せなければ…」「結果を置けないか、返事の形が違っても、読み直す…」 | 非対象 |
| UI-RCV-D1（開けない 1 件） | 53 | 見え方は変えない | 在る `receive.test.ts` の「読めない 1 件だけを「開けません」にする」 | 非対象 |
| D-153 の (4)（受け口が壊れても閉じられる） | decision-log、52 の UI-WRITE-D11 の 4 | `main.tsx` の × の受け口 | U4、在る `send.test.ts` の × の試験 | 非対象 |
| REQ-700 | `90-traceability.md` | 試験の名に付ける | `generate_traceability -- --check` | 非対象 |

## Test Plan

R1〜R3 は、試験の実行 file を子のプロセスで呼び直す（`--exact` と `--nocapture`）。登録も hook もプロセスに 1 つなので、ほかの試験と混ぜない。親は、子の試験が 1 件動いたことと exit 0 と、子の出した字と、出来た file を見る。子は、本当の `init_diagnostics` を呼ぶ。画面は `src/ui/check/fail.test.ts`（店の版 `src/main.tsx` を、偽の裏側で開く。開き直すたびに `window` の受け口が重なるので、試験ごとに外す）。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| REQ-702、MNT-04-D3 | ログを書けないと、アプリが起動しないか、panic の後に止まる | integration | R1 `test_init_req700_unwritable_log_never_stops_the_app`: その日の名の folder を先に置く。`init_diagnostics` は `Err` を返す。続けて、別の thread の panic と、`catch_unwind` で受ける panic の後も、子は終わりの字まで出す | M1 `rolling::daily` に戻す。M2 hook が、file を開けない時に `unwrap` する |
| MNT-04-D3、書いてはいけない物 | panic が残らない。中身まで残る。前の hook が消える | integration | R2 `test_init_req700_panic_leaves_time_version_and_place`: 文に見本の商品の名を入れた panic。行は、時刻・`ERROR panic`・版・場所の 1 行で、商品の名は無い。その名は、子の標準のエラー出力には出る。サブスクライバーを先に登録しておき `init_diagnostics` が `Err` を返す時も、同じ行が残る | M3 hook を置かない。M4 hook が文も書く。M5 前の hook を呼ばない。M6 hook が tracing を通す。M7 版を書かない |
| MNT-04-D2 | 時刻がずれる。2 種類の行が別の file に入る | integration | R3 `test_init_req700_all_lines_use_the_pc_clock_and_one_file`: tracing の行 → panic → tracing の行。3 行が、`cleanup_old_log_files` が見る名の 1 つの file に、この順に在る。どの行の時刻のずれも、`chrono::Local` のずれと同じ字で、`Z` でない（世界標準時の PC では `+00:00`） | M8 timer を外す。M9 hook が、名を別に作る（`panic.log` ほか） |
| MNT-04-D2・D3 | 朝 9 時より前の panic が、別の名の file に入る | unit | R6 `test_log_file_name_req700_is_the_utc_day`: hook が使う、時刻から file の名を作る関数に、日本の 12月31日 8時59分と 9時00分を渡す。名は `app.2026-12-30` と `app.2026-12-31` | M10 ローカルの日で名を作る |
| 43 §43.5.2 | 長い字か改行で、file が崩れる | unit | R4 `test_record_ui_failure_req700_writes_one_short_line`: 1,000 字ちょうど、1,001 字（多 byte）、改行の入った字。1 行だけ増え、残る字の数を比べる | M11 上限を外す。M12 改行をそのまま書く |
| 43 §43.5.2 | 書く間、窓が止まる | static | R5 在る `test_inspect_backup_cmd_req901_runs_off_main_thread` の名の一覧に足す | M13 `(async)` を外す |
| MNT-04-D4 | 受けて捨てた失敗が残らない | integration | U1「失敗の所ごとに、1 行を送る」: 70 の「受けた所」の表の全部。`error`・`promise` は、試験が event を作って渡す（happy-dom では、押した時の例外が `window` に届かない）。どれも、受けた所・画面の `id`・種類が決めた値と同じで、場所が 1〜5 つ。描く間の例外なら、部品の場所も 1 つ | M14 `error` を受けない。M15 `unhandledrejection` を受けない。M16 `onCaughtError` を渡さない。M17 `open()` の初めの読取りで呼ばない。M18 `send.ts` の返事を失った所で呼ばない。M19 `askNow` で呼ばない |
| 書いてはいけない物 | 商品の名・打った字を送る | integration | U2「文も、文に似せた跡も、名も送らない」: 見本の商品の名 `SAMPLE001` を、文の 1 行目、`at` で始まる 2 行目、`at SAMPLE001.js:1:2` で終わる 3 行目、`name` に入れた例外。`name` が複数行で文が空の例外と、複数行の `name` の中に文と同じ字が在る例外も。送った字に商品の名が無く、本当の跡の場所は在る（文が空の時だけ、場所は無い）。ふつうの `TypeError` と、読めない JSON の例外は、起きた場所を送る。裏側が断った商品の書込みと、開いた後の読取り（番号つき、文字）、字だけの `promise` の失敗は、1 件も送らない | M20 文の後ろだけに絞るのをやめるか、文を頭から探す。M21 `Error` でない物も送る。M22 `name` をそのまま送る |
| MNT-04-D4 | 続け打ちで file が埋まる | integration | U3「同じ失敗は 1 回、違う失敗も 50 件まで」: 同じ例外を 3 回、場所の違う例外を 60 通り | M23 同じ字も送る。M24 上限を外す |
| MNT-04-D4、D-153 の (4) | 送る失敗で、画面が変わるか、送り続ける | integration | U4「送れなくても、何も変わらない」: 口が例外を投げる、返事をしない、の 2 通りで、保存の失敗、描けない画面、書けた後の読み直しの例外（`askNow`）、復元の結果を置けない所、跡が `null` か読めない例外を起こす。送るのは同じ字を 1 回だけ（描けない画面は、描く所と初めの画面を開く所の 2 件。跡が `null` なら場所の無い 1 件、読めなければ 0 件）で、受けていない `Promise` を数えて 0。窓の読み直しは 1 回で、書込みは増えない。画面の字は、送れた時と同じ。× を押すと閉じる | M25 送る所の `try` を外すか、字の組立てを `try` の外へ出すか、送り終えるのを待つ（`await tell`） |

状態の移り変わり: 開く前・開いている途中・開いた後のそれぞれの失敗、同じ失敗のくり返し、上限の後、送れない時、窓の読み直しの後（数え直す）、初期化が 3 つの所のどれかで失敗した後（folder・file・登録）。
