# Plan Packet: 診断ログを PC の時刻で書き、panic と画面の側の失敗も残す

店に届く物: 画面は何も変わらない。店でおかしくなった時に、後から管理者が診断ログを見ると、画面に出た番号と同じ時刻で行を探せて、裏側が panic した所と、「この画面を開けません」になった訳の場所も分かる（owner の決定、repo 外の回答台帳 TD-2205 の目的）。

始められる時: 計画が固まれば、すぐ。画面をつなぐ列・整理・「点検」の画面（`docs/behind-screen-plan`）を待たない。「点検」は、この PR が書く 70 の決まりを使う。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: Tauri command を 1 つ足し、`Cargo.toml`・`Cargo.lock` を変える（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers)）。DB・画面の文・画面の動きは変えない。

依存: `tracing-subscriber` の版（0.3.23）は変えず、機能 `chrono` を足す。引く crate `chrono` は、もう直に使っている物なので、`Cargo.lock` に増えるのは、`tracing-subscriber` の依存の並びの 1 行だけの見込み（crate の `Cargo.toml` の `[dependencies.chrono]` を読んだ。組み立ては流していない）。npm の依存は変えないので、D-030 の決まりは当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 診断ログの行の時刻が、操作ログと、画面に出る番号の時刻と同じ時計で読める。
- 裏側のどの thread の panic も、起きた場所が 1 行残る。
- 画面の側の、受けていない例外・受けていない `Promise` の失敗・「この画面を開けません」の元の例外が、種類と場所の 1 行で残る。

### 失敗定義

- 商品の名・打った字・会計の中身・鍵が、新しく診断ログに入る。
- ログを書けない時や、送る口が失敗した時に、アプリの動きか画面が変わる。
- 同じ失敗の続け打ちで、file が埋まる。

### 非目的

- file の区切りを PC の 0 時にすること（70 の MNT-04-D2 に訳）。
- 失敗を店の人に知らせること、画面の文を足すこと、外へ送ること。
- 診断ログを画面で読むこと（「点検」の計画が持つ）。
- `(async)` の command が panic した時に、画面が返事を待ち続けること。残すだけで、直さない。
- 書込みの返事を失った時（`data/send.ts`）と、初めの読取りの失敗を送ること。どちらも、画面が文で言い、裏側が断った物は番号つきで残っている。
- 場所を元の code の行に直して書くこと。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `bcb88d9e`。

| file | 変更 |
|---|---|
| `src-tauri/Cargo.toml`・`src-tauri/Cargo.lock` | `tracing-subscriber` に機能 `chrono` |
| `src-tauri/src/mnt/diagnostic_log.rs` | `init_diagnostics` に timer と panic の hook。試験 |
| `src-tauri/src/cmd/settings_cmd.rs` | `record_ui_failure`。試験 |
| `src-tauri/src/lib.rs` | command の登録 2 か所 |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成し直す |
| `src/ui/data/fail.ts`（新しい） | `tell(where, e)`。`console.error` にも、今と同じに出す |
| `src/main.tsx` | `window` の `error` と `unhandledrejection` を受ける 2 行を、`watch()` より前に置く。今の `console.error` 4 か所を `tell` に替える |
| `src/ui/data/backup.ts` | 今の `console.error` 2 か所を `tell` に替える |
| `src/ui/parts.tsx`・`src/ui/Frame.tsx` | `Catch` の `broke` に、受けた例外を渡す。`Frame.tsx` の `broke` が `tell` を呼ぶ |
| `src/ui/check/sample/back.ts` | 見本の裏側に `recordUiFailure` |
| `src/ui/check/fail.test.ts`（新しい） | U1〜U3 |
| `src/ui/check/port.test.ts` | command を呼んでよい `data/` の file の一覧に `fail` を足す。ほかの期待は替えない |

`tell` の書き方で決めておくこと:

- 送る所は `async` の関数にして、`await` を `try` で囲む。`.catch` を直に呼ばない。見本の裏側の返事は `then` だけを持つためだ。
- `Error` の `stack` のうち、空白と `at ` で始まる行だけを取る。初めの行には例外の文が入るので、使わない。
- 数える 5 つ・50 件・1,000 字には、名を付ける。

この計画と一緒に書いた設計: [70](../function-design/70-mnt-diagnostic-log.md)（MNT-04-D2〜D4、「書いてはいけない物」、§70.2・§70.4・§70.8）、[43](../function-design/43-cmd-settings-log.md) §43.5.2、[50](../function-design/50-ui-read.md) の UI-READ-D5、REQ-701、`docs/architecture/cmd-task-specs.md`、`docs/FUNCTION_DESIGN.md`。

## Acceptance Criteria

Rust は `src-tauri/` で `cargo slot` を付けて流す。

- AC1　`cargo slot test` が全部 `ok`（R1〜R3 と integration を含む）。`cargo slot fmt --check`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`cargo slot run --bin generate_traceability -- --check`、`bash scripts/check-command-drift.sh` が exit 0。
- AC2　`npm test` が全部通る（U1〜U3 を含む）。下絵との比べは、操作のたびに違い 0。`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build` が exit 0。
- AC3　Test Plan の誤り M1〜M17 を 1 つずつ入れると、名指しの試験が `FAILED`（画面は `AssertionError`）になり、戻すと `ok` になる。
- AC4　`git diff <起点> -- src-tauri/Cargo.lock` の足した行が `"chrono",` の 1 行だけで、`package.json`・`package-lock.json`・`src-tauri/capabilities` の差が空。
- AC5　`rg -n 'console\.error' src --glob '!src/ui/check/**'` の当たりが `src/ui/data/fail.ts` の 1 行だけ。
- AC6　`bash scripts/doc-consistency-check.sh` と `--target plan` が ERROR 0。

## Design Readiness

- **引用する設計正本**: 70 の §70.2・§70.4・§70.5・§70.7・§70.8 と MNT-04-D1〜D4、43 §43.5.2、40 の CMD-ERR-D1・D2、45 の SPEC-LINK-D6、50 の UI-READ-D5、52 の UI-WRITE-D11、71 の MNT-01-D16、ADR-002、D-153。
- **設計成果物**: updated in this PR。packet にだけ在る判断は、`tell` の書き方の 3 つだけ。
- **時刻の見立て**: 今の code は timer を渡さず、0.3.23 の既定 `SystemTime` は世界標準時で書く（crate の source）。設計（70 §70.4）は、初めからローカルと書いていた。
- **panic を書く形の比べ**: 文も書く形は、字の途中を切る panic で、切ろうとした字が残る。製品の code で panic しうる所は、決まった文の `expect`・`unreachable!`・`assert!` と、文に値の出ない `unwrap` だけなので（試験を除いて `rg` で見た）、場所で足りる。
- **画面の側を送る形の比べ**: 今ある command に字を残す口は無い。event と `tauri-plugin-log` を採らない訳は MNT-04-D4。
- **くり返しの止め方**: 画面は、窓を読み直すまで同じ字を 1 回、違う字も 50 件まで。裏側は 1 件 1,000 字まで。1 回の読み直しで足せるのは、多くて 5 万字。panic は数を絞らない（MNT-04-D3 に訳）。
- **前提・制約と延期した design gap**: 例外の文を残さないので、同じ場所で違う訳の失敗は見分けられない。場所は、まとめた後の file の行と桁になる。同じ commit を組み立て直せば引ける見込みだが、確かめていない。起動の `setup` より前の panic と、画面の file を読み込む前の失敗は残らない。thread が終わる途中（thread の値を片付けた後）の panic で hook が書こうとすると、アプリが止まりうる。製品の code に、その時に動く物は無い。
- **絶対保証の抜け道**: 「中身を書かない」は、この PR が足す 3 つの口に言う。前から在る行は、70 の「書いてはいけない物」のとおり。
- **実機の確かめ**: 要らない。時刻と panic は、子のプロセスで本当の `init_diagnostics` を動かして見る。呼び出しの跡の形は、WebView2 も試験の Node も同じ V8 の物。店の版での見え方は、「点検」の L3-2 が見る。
- **owner に聞くこと**: 無い。
- **判定**: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-04-D2 | 70 §70.4 | `diagnostic_log.rs`・`Cargo.toml` | R1 | 非対象 |
| MNT-04-D3 | 70 §70.4 | `diagnostic_log.rs` | R1 | 非対象 |
| MNT-04-D4 | 70 §70.4 | `fail.ts`・`main.tsx`・`backup.ts`・`parts.tsx`・`Frame.tsx` | U1・U2・U3 | 非対象 |
| 43 §43.5.2 | 43 | `settings_cmd.rs`・`lib.rs` | R2・R3、`check-command-drift.sh` | 非対象 |
| 書いてはいけない物 | 70 §70.4 | 3 つの口 | R1・U1 | 非対象 |
| MNT-04-D1 | 70 §70.5 | 変えない | 在る `test_cleanup_req700_*` | 非対象 |
| CMD-ERR-D1・D2 | 40 | 変えない | 在る `error_boundary_static_test.rs` と `cmd/mod.rs` の試験 | 非対象 |
| SPEC-LINK-D6 | 45 | 変えない | 在る `square_api.rs` の試験 | 非対象 |
| UI-READ-D5 | 50 | 画面の見え方は変えない | 在る `load.test.ts` の「描く間の例外は、その画面だけで受ける」 | 非対象 |
| D-153 の (4)（受け口が壊れても閉じられる） | decision-log、52 の UI-WRITE-D11 の 4 | `main.tsx` の × の受け口。`console.error` を `tell` に替えるだけ | U3、在る × の試験 | 非対象 |
| UI-RST-D3 | 51 | `backup.ts`。記録の口だけを替える | 在る `restore.test.ts` | 非対象 |
| REQ-700 | `90-traceability.md` | 試験の名に付ける | `generate_traceability -- --check` | 非対象 |

除外: MNT-01-D16（自動のバックアップの panic の受け方）は変えない。場所の行が 1 つ増えるだけ。

## Test Plan

Rust は `diagnostic_log.rs` と `settings_cmd.rs`、画面は `src/ui/check/fail.test.ts`（店の版 `src/main.tsx` を、偽の裏側で開く。`load.test.ts` と同じ形）。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-04-D2・D3 | 時刻がずれる。panic が残らないか、中身まで残る | integration | R1 `test_init_req700_writes_local_time_and_panic_place`: 試験の実行 file を、子のプロセスで `TZ=Asia/Tokyo` にして呼び直す。子は本当の `init_diagnostics` を呼び、別の thread で、見本の商品の名を文に入れて panic する。親が file を読む。行の時刻の終わりは `+09:00`、panic の行に `diagnostic_log.rs` と行の番号が在り、商品の名は無い。子の標準のエラー出力には、今までどおり文が出る | M1 timer を外す。M2 hook を置かない。M3 hook が文も書く。M4 前の hook を呼ばない |
| 43 §43.5.2 | 長い字か改行で、file が崩れる | unit | R2 `test_record_ui_failure_req700_writes_one_short_line`: 1,000 字ちょうど、1,001 字（多 byte）、改行の入った字。1 行だけ増え、残る字の数を比べる | M5 上限を外す。M6 改行をそのまま書く |
| 43 §43.5.2 | 書く間、窓が止まる | static | R3 在る `test_inspect_backup_cmd_req901_runs_off_main_thread` の名の一覧に足す | M7 `(async)` を外す |
| MNT-04-D4、書いてはいけない物 | 残らない。中身まで送る | integration | U1「受けていない失敗と、開けない画面を、種類と場所だけで送る」: 押した時の例外、受けていない `Promise`、`Error` でない失敗、描く間の例外、画面の file を読み込めない時の 5 通り。どれも文に見本の商品の名を入れる。送った字の全部に、受けた所・種類の名・`at` の行が在り、商品の名が無い。`at` の行は 5 つまで | M8 `error` を受けない。M9 `unhandledrejection` を受けない。M10 `Catch` が渡さない。M11 `main.tsx` の読込みの失敗を送らない。M12 例外の文も送る。M13 `stack` を初めの行から取る |
| MNT-04-D4 | 続け打ちで file が埋まる | integration | U2「同じ失敗は 1 回、違う失敗も 50 件まで」: 同じ例外を 3 回、場所の違う例外を 60 通り | M14 同じ字も送る。M15 上限を外す |
| MNT-04-D4、D-153 の (4) | 送る失敗で、画面が変わるか、送り続ける | integration | U3「送れなくても、何も変わらない」: 裏側が断る、返事をしない、の 2 通り。送るのは 1 回だけで、受けていない `Promise` が増えない。画面の字は、送れた時と同じ。× を押すと閉じる | M16 `try` を外す。M17 返事を待ってから画面を替える |

状態の移り変わり: 開く前・開いている途中・開いた後のそれぞれの失敗、同じ失敗のくり返し、上限の後、送れない時、窓の読み直しの後（数え直す）。
