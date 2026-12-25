# 自動の控えを、画面に頼らずアプリの裏側で動かす

## Workflow State

- Risk: R4
- Plan Commit: 830ab59524f42af2684bdf5c2119ec47574ba9e5
- Amendments: none

## Risk

Risk: R4

復元の書込み（71 §71.7）は変えない。それでも R4 にするのは、控えを消す掃除の動き方を変えるからだ（`docs/DEV_WORKFLOW.md` の Risk Tiers の「破壊的なデータの lifecycle、backup の復元」）。時計を裏側に置くと、使う人が控えの一覧を見て選んでいる間も掃除が動く。その間の守りを誤ると、これから戻そうとしている控えが消える。

## Goal

Goal Invariant:

### 最小完了条件

アプリが開いている間は、どの画面が出ていても、画面が何も呼ばなくても、その日の最初の控えと、決めた時刻の控えと、USB メモリへの写しが動く。そのうえで、一覧に出した控えと、選んで確かめた控えは、アプリを閉じるまで自動の掃除で消えない。

### 失敗定義

次のどれかが起きたら失敗とする。

- 画面が command を呼ばないと、控えか写しが動かない。または、1 回の失敗や panic の後に、次の回が動かない。
- 一覧に出した控えか、選んで確かめた控えが、PC の中か USB メモリの掃除で消える。
- 回が重なって、同じ回の控えが 2 本できる。
- 復元が DB を持っている間に控えをとる。または、復元が「結果の分からない失敗」で終わった後に、空の DB の控えを作る。
- 控えをとれない状態が続いているのに、画面がそれを読めない。

### 非目的

- 画面の変更。失敗の知らせ方と、戻した後にもう 1 本とること（`docs/backlog.md` の「画面をつなぐ」が受け持ちを決めた、守りの一覧の `guards-shell.md` の 8・28）は、画面をつなぐ lane で行う。
- `backup_time` の保存のときの検査。読めない時刻だと定時の控えをとらず、warn の log だけが出る（71 §71.8）。この動きは変えない。
- アプリを閉じるときに控えをとること。アプリが開いていない間に動く仕組み。
- table・migration・依存の追加。

## Scope

起点は main `f727d5c6`。Rust の path は `src-tauri/src/` を起点に書く。

- S1 時計（`cmd/settings_cmd.rs`・`lib.rs`）。`start_auto_backup_timer(app, 間隔)` が `std::thread` を 1 本作り、「1 回動かす → 間隔だけ待つ」を繰り返す。`run` の setup が、`app.manage(AppState …)` の後に 60 秒で 1 回だけ呼ぶ。thread を作れなければ、データの folder を作れないときと同じ `run_startup_step` で知らせ、起動を止める（文は `StartupFailureKind::Run`）。間隔を引数にするのは、2 回目が動くことを試験で見るためだけだ。
  - 起動の直後の回が今の `run_startup_auto_backup` の代わりになるので、その関数と呼出しを消す。
  - 呼ぶ画面の無い command `check_auto_backup` と `check_offsite_backup` を消す（`cmd/settings_cmd.rs`・`lib.rs` の 2 つの登録と、CMD-11 の command を並べた comment・`src/lib/bindings.ts`）。`check_offsite_backup_core` も消す。残すのは、MNT の同じ名前の関数だけ。
- S2 1 回の中身（`cmd/settings_cmd.rs` の `auto_backup_tick`）。
  1. DB の Mutex を取り、その guard を持ったまま、保存先を読んで、今ある `mnt::backup::check_auto_backup` を呼ぶ。判定から控えの公開と掃除までの間、Mutex を持ち続ける。この中の panic は、guard の内側の `catch_unwind` で受けて失敗にする。外側で受けると Mutex が使えなくなり、DB を使う command が、アプリを開き直すまで全部失敗する。結果を S3 に記録する。
  2. Mutex を放してから、1 で読んだ保存先を今ある `mnt::offsite::check_offsite_backup` に渡す。DB は持ち直さない。1 が失敗しても呼ぶ（保存先を読めなかった回だけは呼ばない）。失敗の種類は、今までどおり PC 側の状態の file が持つ（`get_offsite_backup_status` の `last_failure_kind`）。ここの panic は別の `catch_unwind` で受け、診断ログにだけ残す。
  3. 診断ログには、panic の文（`&str` か `String`）を取り出して書く。
- S3 PC の中の控えの失敗を読む command（`cmd/settings_cmd.rs`・`lib.rs` の 2 つの登録・`src/lib/bindings.ts`）。
  - `get_auto_backup_failure()` は引数が無く、`Result<Option<AutoBackupFailure>, CmdError>` を返す。`AutoBackupFailure` は `since`（続いている失敗の最初の時刻。`YYYY-MM-DD HH:MM:SS`）と `message`（最後の失敗の、画面に出せる文）だけを持つ。
  - 失敗が続く間は `since` を変えず、`message` だけを新しくする。1 の結果が `Ok` なら（控えの時刻でない回と、自動の控えが無効の回を含む）null に戻す。画面は、`since` が null から値に変わったときに 1 回だけ知らせればよい。
  - 失敗したときだけ `pin_backup_dir` で保存先を確かめ、保存先が原因なら今ある `backup_dir_error` の文（何が悪く、どう直すか）を使う。保存先の設定を読めないときは、今ある `get_backup_dir` の文のままにする。それ以外は、panic も含めて「自動の控えをとれませんでした」にする。
  - 値は memory だけに置き、`AppState` と別の managed state（`AutoBackupHealth`）にする。`start_auto_backup_timer` が、thread を作る前に置く。閉じれば消えるが、次の起動の最初の回がすぐに入れ直す。`AppState` に足さないのは、`AppState` を組み立てる試験を変えずに済むからだ。
- S4 一覧に出した控えと、選んだ控えを消さない（`mnt/backup.rs`・`mnt/offsite.rs`・`cmd/settings_cmd.rs`）。
  - `mnt::backup` に、掃除から外す file 名の組を 1 つ置く。`inspect_backup` の command は、確かめる前に、渡された path の file 名を足す。`list_backups` の command は、返す名前を全部、DB の Mutex を放す前に足す（試験から呼べるように、中身を `list_backups_core` に分ける）。同じ名前の MNT の関数の中には置かない。USB メモリへ写す側もそれを呼ぶので、見ていない控えまで掃除から外れてしまう。外す操作は無く、アプリを閉じると消える。
  - 控えを消す 2 か所（`cleanup_old_backups` と、`copy_to_medium` の手順 4g）は、この組の lock を持ったまま消し、組にある名前を飛ばす。組の lock は、poison でもそのまま使う。飛ばした分だけ、日数か 30 本を超えて残る。アプリを開き直すと守りが外れ、次に控えか写しがとれて掃除が動いた時に減る。
  - path でなく名前で比べる。USB メモリの掃除は volume の識別の path で動き、選んだ path は drive 文字の形なので、path では一致しない。同じ名前の写しは PC と USB メモリの両方で残る。控えは失わないが、その分の場所を使う。
- S5 設計正本（実装と同じ PR）。
  - `docs/function-design/71-mnt-backup.md`: MNT-01-D16（下の Design Readiness）を足す。直すのは、§71.1・§71.5・§71.8・§71.9・§71.10・§71.11.4（呼ぶ所、手順 4g、排他の表）・§71.11.7（新しい 30 本を残して古いものを消すという文）・§71.13（確かめの間に確認が止まり、閉じると再開するという文）。
  - `docs/function-design/43-cmd-settings-log.md`: §43.7 を `get_auto_backup_failure` の節に置き換え、§43.8.3 を消す。§43.1 の command の数・§43.8・§43.8.2〜43.8.7 の前文と「実行の thread」・§43.8.5・§43.11・§43.12 を合わせる。§43.8.3 を引く所は MNT-01-D16 へ向け直す。
  - `docs/function-design/70-mnt-diagnostic-log.md` と `72-mnt-log-manager.md` の起動の順（70 は、失敗したときに起動を止める所も）、`docs/architecture/mnt-task-specs.md`・`cmd-task-specs.md`。
  - `docs/decision-log.md`: 次の空き番号で決定を足す。窓を閉じるときに控えの終わりを待たない点と、(8) の「進行中の止めの間は、自動バックアップの確認を呼ばない」をやめる点で D-153 を改めるので、D-153 にそれを指す 1 行を足す。
  - `docs/backlog.md` の「自動 backup の確認の失敗で原因を名指す」に、裏側が原因の文を返すようになったことを書く。「画面をつなぐ」の守りの一覧の割当から 18 を外し、次の文を足す。「自動の回は裏側が動かす。画面は、始めない・止めない・待たない（`guards-shell.md` の 3・6・18 と D-153 の (8) の、自動の回の部分）。控えを選んだらすぐ `inspect_backup` を、保存先を替えたらすぐ `list_backups` を呼ぶ」。申し送りの (a) の (1) から、60 秒の自動の確認が再開するという句を消す。`docs/function-design/90-traceability.md` は再生成する。

Non-scope: `src/` の `bindings.ts` のほかの file。

### 並走の lane との重なり

command を足す裏側の lane とは、`lib.rs` の登録と `src/lib/bindings.ts` が重なる。後から入る側が main に合わせ、`bindings.ts` を再生成する。

## Acceptance Criteria

- AC1 画面から何も呼ばずに、起動の直後の回と、間隔の後の回が動く（T1）。
- AC2 今日の控えがまだ無いとき、4 本の thread が同時に 1 回分を動かしても、控えは 1 本で、`true` を返すのは 1 回だけになる（T2）。控えをとれなかった回でも、写しは動く（T11）。
- AC3 DB の Mutex をほかの操作が持つ間は控えができず、放した後にできる（T3）。空の接続に替わった後の回は、控えも保存先の folder も作らない（T4）。
- AC4 掃除の後も、選んで確かめた控えは PC の中にも USB メモリにも残り、一覧に出した控えは PC の中に残る。同じくらい古い別の file は消える（T5・T6）。
- AC5 失敗が続く間は `since` が変わらず、とれたら null に戻る。PC の中の folder として確かめられない保存先では、`message` が手動の控えと同じ文になる（T7・T8）。
- AC6 1 回の中のどこで panic しても、普段の保存・控えの確かめ・次の回が動き、診断ログに理由が残る。控えをとる途中の panic は、失敗として読める（T9）。
- AC7 `cargo slot test`・`cargo slot fmt --check`・`cargo slot clippy --all-targets -- -D warnings`・`npm run typecheck`・`bash scripts/check-command-drift.sh`・`bash scripts/doc-consistency-check.sh` が exit 0。
- AC8 `src/lib/bindings.ts` の差分は、2 つの command が消え、`getAutoBackupFailure` と `AutoBackupFailure` が増えるだけ。`rg -n "checkAutoBackup|checkOffsiteBackup|settings_cmd::check_(auto|offsite)_backup\b|check_offsite_backup_core|run_startup_auto_backup" src src-tauri/src` が何も出さない。

## Design Readiness

- 引用する設計正本: 71 §71.5・§71.7〜§71.9・§71.11.4・§71.12、43 §43.8・§43.8.2・§43.8.5、D-114・D-153。Tauri の公式の文書は次の 2 つを使う。
  - 別の thread からは、`AppHandle` を clone して `state()` で state を読む（https://v2.tauri.app/develop/state-management/ ）。
  - `App::run` は戻らず、終わると process をそのまま終える（https://docs.rs/tauri/latest/tauri/struct.App.html ）。
- 必要な設計成果物: S5（updated in this PR）。
- 正本へ昇格する判断: MNT-01-D16。中身は次の 6 つ。
  1. 時計は裏側の専用の thread 1 本が持つ。控えも写しも file を待つ同期の処理なので、非同期の runtime の上に置かない。時刻の予約はせず、毎回 PC の時計で判定し直す。だから、PC が眠っていた間の分は、起きた後の回で動く。
  2. DB の Mutex は 1 回に 1 度だけ取り、放してから USB メモリへ写す。掃除から外す組の lock はどこで取ってもよいが、持っている間にほかの lock を取らない。
  3. 保存の途中と復元の間は、DB の Mutex を待つ。`try_lock` で飛ばす形にはしない。飛ばすと、次の回まで控えが遅れるからだ。
  4. 控えを選んでいる間は、回を止めずに、一覧に出した控えと、選んだ控えを掃除から外す。止める形は、画面が「やめた」を伝え忘れると控えが 1 本もできなくなる。守りたいのは戻す元が消えないことで、それは掃除の側で直に守れる。守るのは正式名（`.db`）の控えだけなので、画面は、一覧の控えと `.db` の file だけを選ばせる。
  5. 終了の途中は待たずに終える。途中の作業名は `.db.partial` で、一覧にも今日の判定にも入らず、次に控えをとるか写すときに消える（71 §71.4 手順 3、§71.11.4 手順 4b）。横に SQLite の `.db.partial-journal`（1 KB ほど）が残ることがあり、これは消えないが、控えとして数えない。
  6. 二重に動かさない守りは足さない。DB の Mutex の中で「今日の控えがあるか」を見てからとるので、回が重なっても、後の回は `false` になる。写しも、今ある USB メモリの lock と「同じ名前・同じ size があれば写さない」で 1 回になる。
- 棄てた案: 画面が止める・再開する command を足す（上の 4）。時間が来たら自動で再開する止め方（確かめている途中に再開すれば同じ害が出る）。Tauri の event で失敗を知らせる（画面の読み直しの間に届いた分を失う）。失敗を DB か file に残す（DB を読めないことも原因になる。起動の直後の回が入れ直すので要らない）。
- 前提・制約と延期した gap:
  - 控えをとる間は DB の Mutex を持つので、その間に画面が送った、DB を使う command は待つ。main thread で動く command なら、× もその間は待つ。隔離した copy の debug build で、合成の DB の控えは 4,993,024 bytes で 137 ms、44,941,312 bytes で 491 ms だった（`cargo slot test --lib … probe_vacuum_time -- --nocapture`、2026-12-23。店の PC の速さではない）。
  - 試しは、command を 2 つ消した形の隔離した copy（`5befae01`）で行った。`cargo slot test --lib` が 1967 passed・0 failed・9 ignored（2026-12-24）。その後に直した T3・T9 と、移す既存の test 1 本は、T1〜T11 と一緒に流し直した。一覧に出した控えを守る形は、main `f727d5c6` に当てた copy で、T1〜T11 と、設定・控え・起動の既存の test を流した。`cargo slot test --lib -- settings_cmd:: mnt::backup:: mnt::offsite:: test_startup_` が 162 passed・0 failed（2026-12-25）。その後に直した T5 は、main `411f8e6c` に当てた copy で T6 と一緒に流し、2 passed・0 failed（同日）。今の main での lib の test の全部と clippy は未実測。
- 絶対保証の例外と抜け道:
  - 「一覧に出した控えと、選んだ控えは消えない」は、自動の掃除に対してだけ言う。使う人がエクスプローラーで消す、USB メモリを抜く、アプリを閉じて開き直す場合は含めない。
  - 「開いている間は動く」の例外は 3 つある。`backup_enabled` が `1` でない、`backup_time` を読めない（定時の分だけ）、窓を閉じたのが控えをとる途中だった場合だ。3 つ目では、正式な名になる前ならその回の控えは残らず、なった後なら残る。データは DB にある。次に開いた直後の回が、その日の控えが要るかを決め直す。
- 判定: ready。未決の問いは無い。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D16（新） | 71 §71.8 | S1・S2・S4 | T1〜T6・T9・T11 | 画面が無いので L3 は置かない |
| 71 §71.8 の判定（その日の最初と、定時の後の 1 本） | 71 §71.8 | 変えない。S2 が呼ぶ | 既存の `test_check_auto_backup_req901_*` | 非対象: `backup_time` の検査 |
| 起動の時の控え | 71 §71.9、70、72 | S1（setup の手順 6 を、最初の回に置き換える） | T1・T10 | — |
| MNT-01-D2（保存先を読めなければ動かない） | 71 §71.9 | S2 | T10 | — |
| MNT-01-D3（日数を確定できたときだけ掃除） | 71 §71.5・§71.8 | S4 は飛ばす名前を足すだけ | 既存の test と T5 | — |
| MNT-01-D8・D12（写しと 30 本の掃除） | 71 §71.11.4 手順 4g・排他の表 | S4 | T6 と、既存の `test_offsite_req901_d8_serializes_check_with_prepare_reset_stop` | — |
| MNT-01-D9（確かめ）と、控えの一覧 | 71 §71.12、43 §43.8・§43.8.5 | S4（名前を足す。結果は変えない） | T5・T6 と、既存の `test_inspect_backup_cmd_req901_maps_errors_to_validation` | — |
| MNT-01-D1・D4・D5（復元） | 71 §71.7、43 §43.9 | 変えない | T3・T4 と既存の test | 非対象: 復元の書込みと error の分け方 |
| MNT-01-D10（保存先の確かめ） | 71 §71.4、43 §43.6 | S3（文を使い回す） | T8 | — |
| CMD-11 `get_auto_backup_failure`（新） | 43 §43.7 | S3 | T7・T8・T9 | 画面の知らせ方は、つなぐ lane |
| CMD-11 `check_auto_backup`・`check_offsite_backup` | 43 §43.7・§43.8.3 | S1（消す） | AC8、下の「消す test」 | — |
| D-153（窓を閉じる） | decision-log | S1。回は main thread の外で動く | T3 | 今の main に、窓を閉じるときの止めは無い（画面をつなぐ lane が入れる）。ここでは足さない |
| MNT-03-D26（更新の前の控え） | 22 §25、71 §71.9 | 変えない。時計は migration の後に始まる | 既存の `test_startup_req903_d26_*` | — |

## Test Plan

名前の前に `test_auto_backup_timer_req901_d16_` が付く。置き場は `cmd/settings_cmd.rs` の test module で、今ある `offsite_app`・`set_test_media`・`set_step_hook` を使う。T1・T3 は、`AutoBackupHealth` を test の側で置かず、`start_auto_backup_timer` に置かせる。T1 は、控えの設定も初めの値のままにする。失敗は、画面と同じ `get_auto_backup_failure` で読む。T5・T6 で使う正常な控えは、`create_backup` で作った合成の DB の写しにする。選ぶ控えは、確かめが成功すること（`quick_check_ok` が真）も見る。掃除から外す組は test どうしで共有されるので、T5 と T6 で名前を分ける。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D16 の 1 | T1 時計が 1 回で終わる | integration | `runs_at_start_and_again`: 間隔 20 ms で始め、控えが 1 本できるのを待ってその file を消すと、もう 1 本できる。終わりに `backup_enabled` を `0` にして、残る thread に書かせない | 繰返しを外す。`AutoBackupHealth` を置かない |
| D16 の 6 | T2 二重に動く | integration | `concurrent_runs_make_one_backup`: 4 本の thread を `Barrier` でそろえる。期待は、`true` が 1 回・正式名が 1 本 | state の Mutex を取らず、同じ DB の別の接続でとる |
| D16 の 3 | T3 保存か復元の途中に動く | integration | `waits_while_db_is_held`: Mutex を持って時計を始め、500 ms の間は正式名が 0 本。放すと 10 秒以内に 1 本。終わりは T1 と同じ | state の Mutex を取らず、同じ DB の別の接続でとる |
| 復元の後 | T4 空の DB の控えができる | integration | `stand_in_connection_writes_nothing`: state の DB を memory の空の接続にして 1 回動かす。期待は、保存先の folder が無いまま・失敗が Some | 保存先と `backup_enabled` を読めないときに、どちらも既定の値で進める |
| D16 の 4 | T5 一覧に出した控えか、選んだ控えが PC の中で消える | integration | `chosen_backup_survives_local_cleanup`: 残す日数 3。`…20200101_010205` と `…20200101_010206` の 2 本だけがある時に一覧を出す。その後に `…20200101_010203` と `…20200101_010204` を置き、前だけを `inspect_backup` に渡す。1 回動かすと、`…010204` だけが消え、一覧に出した 2 本は両方残る | 掃除が組を見ない。どちらかの command が名前を足さない。一覧の先頭しか名前を足さない |
| D16 の 4 | T6 選んだ控えが USB メモリで消える | integration | `chosen_backup_survives_medium_cleanup`: 残す日数 3。`…20200102_010203` と `…20200102_010204` を媒体と PC の中の両方に、2020 年 2 月 1 日〜29 日の 29 本を媒体に置く。`offsite_status` を 1 回呼び、媒体の側の前だけを確かめる。1 回動かすと媒体は今日の 1 本が足されて 32 本になり、30 本より後の 2 本のうち前だけが残って 31 本になる。PC の中でも前だけが残る | 手順 4g が組を見ない。path で比べる。MNT の `list_backups` の中で名前を足す |
| S3 | T7 失敗の始まりが動く・消えない | integration | `failure_keeps_first_time_then_clears`: 保存先の場所に同じ名前の file を置き、1.1 秒あけて 2 回動かす。`since` は 1 回目のまま。file を除いて動かすと null・控え 1 本 | 毎回の時刻で上書きする。成功で消さない。command がいつも null を返す |
| S3 | T8 原因が分からない | integration | `failure_names_the_folder_cause`: 保存先の固定を `set_step_hook` の `pin_to_volume` で失敗させて 1 回動かす。`message` は `backup_dir_error` の文の全文と一致する | 原因の確かめを外す |
| S2 | T9 panic の後に、控え・保存・確かめが止まる | integration | `panic_anywhere_leaves_next_run_usable`: 下の区間で 1 回ずつ panic させる。どれも、診断ログに理由があり、`update_setting`・`get_settings`・`inspect_backup` が成功し、次の 1 回で失敗が null・PC と媒体に同じ 1 本。次の 1 回で保存先を読むのは 1 度だけ。失敗が Some になるのは DB を持つ区間だけで、`message` は「自動の控えをとれませんでした」。1 か所は、文が `&str` になる panic にする。写す前で panic した回は、媒体が 0 本 | `catch_unwind` を外す。guard の外で受ける。写しの前に DB を持ち直す。組の lock を `.unwrap()` にする。写しの側の panic を S3 に記録する。理由を書かない。panic の文を `message` に出す |
| S2 の 2 | T11 控えをとれないと、写しも止まる | integration | `medium_copy_runs_after_local_failure`: 前の日の控えが PC にあり、媒体には無い（動かす前に確かめる）。控えの作成を `set_step_hook` で失敗させて 1 回動かす。期待は、失敗が Some・媒体に前の日の控えが写る | 1 が失敗した回で 2 を呼ばない |
| D2・起動の順 | T10 保存先を読めないのに既定の folder へとる | integration | `unreadable_dir_setting_makes_no_backup`: `fail_setting_read("backup_path")` で 1 回動かす。期待は、`backups` が無い・失敗の `message` が `get_backup_dir` の文。`../lib.rs` の source を読み、時計を始める行が `app.manage(AppState` の後にあることも見る | 読めないときに既定へ倒す。state より先に始める |

T9 で panic させる区間。

| 区間 | 持っている lock |
|---|---|
| 保存先の読取り、控えの作業名の前・後、公開の後、残す日数の読取り | DB |
| PC の中の掃除 | DB と、掃除から外す組 |
| USB メモリの lock を取った後、写す前、写しの公開の前 | USB メモリ |
| USB メモリの掃除 | USB メモリと、掃除から外す組 |

観測点は、設定の読取り（`get_backup_setting`）と組の lock の 2 か所に `run_step_hook` を足し、ほかは今あるものを使う。時計の始まりは T1 が見る。

**消す test・直す test** と、残る契約の移し先。

| test | 残る契約 | 移し先 |
|---|---|---|
| `test_startup_req901_d2_resolve_error_warns_and_skips_auto_backup`（消す） | 保存先を読めないときは控えをとらない | T10。見る所を、warn の log から、画面が読む失敗の値に移す |
| `test_check_auto_backup_req905_dberror_to_cmderror`（消す） | 無効なら `false`。DB の error を固定の文にする | 既存の `test_check_auto_backup_req901_disabled` と `test_get_backup_dir_req901_d2_maps_db_error_to_internal` |
| `test_inspect_backup_cmd_req901_runs_off_main_thread`（一覧から `check_offsite_backup` の 1 行だけを消す） | 写しで画面を止めない | T3。始めた thread は、回が DB を待つ間も先へ進む |
| `test_resolve_backup_dir_req901_d2_all_callers_handle_result_contract`（`lib.rs` の数の期待を 2 から 1 に直す） | 保存先を読む所は、どれも読取りの失敗を受ける | 残る 1 つは移行の前の控え。時計は `get_backup_dir` を通るので、同じ test の `settings_cmd.rs` の側と T10 が守る |
| `test_check_offsite_cmd_req901_releases_db_lock_before_copy`（呼ぶ所を `auto_backup_tick` に直す） | 写す間は DB の Mutex を持たない。始めに読んだ保存先から写し終える（71 §71.11.4 の排他の表） | 同じ test。保存先を既定と違う folder にし、写す直前に別の folder へ替える。その回は替える前の控え、次の回は替えた後の控えが媒体に写り、中身が同じ。既定の folder はできない |


わざと壊す誤りは、T1〜T11 を先に書いた隔離した copy で 1 つずつ入れ、落ちるのを見た（2026-12-24。`list_backups` の 2 行と、一覧の先頭の行は 2026-12-25）。実装でも、同じ誤りをもう一度流す。

| 誤り | 落ちた test |
|---|---|
| PC の中の掃除が組を見ない | T5・T6 |
| USB メモリの掃除が組を見ない | T6 |
| `inspect_backup` の command が名前を足さない | T5・T6 |
| `list_backups` の command が名前を足さない | T5 |
| 一覧の先頭しか名前を足さない | T5 |
| MNT の `list_backups` の中で名前を足す | T6 |
| 確かめに失敗したときだけ名前を足す | T5・T6 |
| path で比べる | T6 |
| `get_auto_backup_failure` がいつも null を返す | T4・T7〜T11 |
| 控えの側の panic を guard の外で受ける | T9 |
| 控えの側の `catch_unwind` を外す | T9 |
| 写しの側の `catch_unwind` を外す | T9 |
| 写しの側の panic を S3 に記録する | T9 |
| 写しの前に DB を持ち直して保存先を読む | T9 |
| DB を持ったまま写す | `…_releases_db_lock_before_copy` |
| 写しにだけ、既定の folder を渡す | `…_releases_db_lock_before_copy` |
| 控えも写しも、既定の folder を使う | `…_releases_db_lock_before_copy` |
| 写しの側の panic の後に、同じ回で写し直す | T9 |
| 組の lock を `.unwrap()` にする | T9 |
| panic の理由を書かない（控えの側、写しの側） | T9 |
| `&str` の panic の理由だけを捨てる | T9 |
| 控えの側の panic の文を `message` に出す | T9 |
| `start_auto_backup_timer` が `AutoBackupHealth` を置かない | T1・T3 |
| 失敗の時刻を毎回上書きする | T7 |
| 成功で失敗を消さない | T7・T9 |
| 写しを呼ばない | T6・T9・T11 |
| 控えをとれなかった回で、写しを呼ばない | T11 |
| state の Mutex を取らず、同じ DB の別の接続でとる | T2・T3 |
| 時計の繰返しを外す | T1 |
| 原因の確かめを外す | T8 |
| state より先に時計を始める | T10 |
| 保存先を読めないときに、既定の folder へ倒す | T10 |
| 上に加えて、`backup_enabled` を読めないときに有効とみなす | T4・T10 |

最後の行は、`backup_enabled` の側だけでは落ちない。保存先の読取りが先に止めるからだ。

## Recovery

- 掃除で消えた控えは戻らない。USB メモリを使っていれば、PC の中で消えた控えの写しが残っていることがある。USB メモリの側で消えた写しは戻せない。
- 消しすぎる誤りが分かったときは、アプリを閉じ、控えの folder を別の場所へ写し、USB メモリを抜き、直した版で開く。掃除は保存先の folder と USB メモリの中だけを消すので、写した物には届かない。
- 消さなすぎる誤りでは、今ある控えを失わない。ただし、余分に残った分で空きが足りなくなると、新しい控えか写しをとれない。アプリを開き直すと守りが外れ、次に控えか写しがとれて掃除が動いた時に減る。
- code は revert せず、修正の PR で直す。DB・設定・状態の file・控えの名前の形は変えないので、revert しても data は読める。ただし、前の版は、開いた時だけ、その日の控えと決めた時刻を見る。開いたままの確認と、USB メモリへの自動の写しは動かない。

## Data Safety

- 消す決まり（残す日数と 30 本）は変えず、一覧に出した名前と、選んで確かめた名前を除く。ただし、今は開いた時にだけ動く掃除が、開いている間も動く。
- 一覧を出す前と、アプリを開き直した後は、日数を過ぎた控えが消える。前の控えが在る folder を保存先に選んだときと、控えから戻して、残す日数と保存先がその控えの時の値に戻ったときも同じだ。
- 時計が書くのは、今ある MNT の 2 つの関数が書く物だけ（保存先の控えと作業名、媒体の写しと作業名、PC 側の状態の file、操作ログの 1 行）。
- commit しないもの: 実の DB・控え・媒体の file・診断ログ。test の入力は一時の folder の合成の DB と、合成の名前の file だけにする。
- 試作は repo の外の隔離した copy にだけ置き、この branch に入れない。
