# 画面をつなぐ: バックアップを毎日とる時刻を選べて、30 日ぶん残る

## Workflow State

- Risk: R4
- Plan Commit: 0d0737e8a29b7be3ba1534be4c1242b25c21ce1a
- Amendments: none

## Risk

Risk: R4

Reason: パソコンの中の古いバックアップを自動で消す日数を、3 日から 30 日に替える。店の設定（3 日）より消える物は減り、店の人が日数を変える所も無いが、直すのは、戻せない物を消す処理そのものなので、高い側で見る（`docs/DEV_WORKFLOW.md` の Risk Tiers の「破壊的なデータの lifecycle」と、Design Phase Rules の「高い側の Risk で比べる」）。

## Goal

バックアップの画面で、毎日とる時刻とこのパソコンの保存先が見え、時刻を選び直すと残るようにする。続けて休んでも、前のバックアップが残るようにする。

Goal Invariant:

### 最小完了条件

- 「バックアップ」を開くと、毎日とる時刻と、このパソコンの保存先が、本物の値で見える。時刻を選ぶと、開き直しても残り、裏側の時計がその時刻で動く。
- 新しく入れたアプリは、何も選ばなくても、毎日 16 時にとる。
- パソコンの中のバックアップは、30 日残る。

### 失敗定義

- 30 日の内のバックアップが、自動で消える。
- 画面の時刻と違う時刻で動く。書けていないのに、変わったと見せる。
- 自動でとっていないのに、毎日とると言う。

### 非目的

- 残す日数を画面に出すこと、選ばせること（owner の決定、repo 外の回答台帳 TD-1975）。一覧の「もっと前に戻す」に、残っている物が全部出る。
- 文字の大きさ。TD-1739（字だけ大きくする）は、全部の画面の CSS を変えるので、見せ方の直し（D-220）の後の別の PR にする。「設定」の画面は、それまで「まだ使えません」のまま。
- USB メモリを写す先に決めることと、写せたかを見せること（[backlog](../backlog.md#offsite-screen)。下の「分け方」）。
- 保存先を変えること、自動のバックアップを切ること・入れること（D-221 の 3）。
- ほかの画面で、とれていないと知らせること。ホームをつなぐ組が入れる。
- 旧レジの SD カードを避ける守りと、保存先を選び直すよう案内する文を直すこと（[backlog](../backlog.md) の「控えの保存先が旧レジの SD かを確かめる守りを外す」）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、商品を送る芯（#459、起点の版 34）と、復元の画面（`docs/plans/2026-12-26-restore-screen.md`）が入った main。Rust の path は `src-tauri/src/` を起点に書く。

### 1. 裏側

command・表・列・DB の版は足さない。

| | file | すること | 設計書 |
|---|---|---|---|
| S1 | `mnt/backup.rs` | 残す日数を、決まった値 30 日の 1 つにする。設定を読む枝と、読めないときに掃除を飛ばす枝を消す。`test_check_auto_backup_req901_d17_takes_one_while_the_mark_is_empty`（復元の PR）の 10 日前の物は、31 日前に替える。今の日数の試験 4 つ（`test_run_cleanup_req901_d3_*` の 3 つと `test_check_auto_backup_req901_d3_db_error_skips_cleanup_but_keeps_backup`）を、T1 に替える。`cleanup_old_backups` は変えない | 71 の MNT-01-D3 |
| S2 | `mnt/backup.rs`・`cmd/settings_cmd.rs`・`src/lib/bindings.ts` | `check_auto_backup` の中の「自動でとるか」と「とる時刻」を、1 つずつの関数に出す。`get_backup_screen_state` が、同じ関数の答えを `auto_backup`・`backup_time` で返す。型を生成し直す | 43 §43.8.0、71 §71.8 |
| S3 | `biz/system_service.rs` | `backup_retention_days` の検査と試験を消す。`backup_time` は、空か、時計が読める時刻のときだけ保存する | 38 §38.3 |
| S4 | `db/schema_v_base.rs`・`db/migration.rs`・`db/system_repo.rs` | `backup_time` の初めの値を `16:00` にし、`backup_retention_days` の行を消す。起点の hash と、初めの設定の数を見る試験 2 つを、9 件から 8 件に替える。起点の版は上げない。表の形が同じなので、同じ版で前に作った DB を断る理由が無い | D-221、22 の MNT-03-D21 |
| S5 | `cmd/settings_cmd.rs` | `update_setting`・`get_effective_backup_dir` を `#[tauri::command(async)]` にする。`test_auto_backup_timer_req901_d16_panic_anywhere_leaves_next_run_usable` の区間から、日数の読取りを消す | 43 §43.8.2 の「実行の thread」 |

`mnt/backup.rs` の `test_check_auto_backup_req901_already_backed_up` の、初めの値が 23:00 だと書いた説明 2 行も消す。

### 2. 画面

| file | すること |
|---|---|
| `src/ui/data/backup.ts` | `readNow` が、時刻・切ってあること・保存先も返す。`update_setting` を呼ぶ `askTime` |
| `src/ui/screens/backup.tsx` | 何も選んでいないときの右の面を「バックアップの決まり」にする（51 の UI-RST-D6）。題の「どこまで戻しますか」は消す。左の、とれない理由の下に、切ってあることを別の行で出す |

### 3. 検査

| file | すること |
|---|---|
| `src/ui/check/restore.test.ts` | T5〜T9 を足す。偽の返事に、時刻と保存先を足す。何も選んでいない右の面の期待を替える |
| `src/ui/check/load.test.ts` | バックアップを開いたときに読む command に、`get_effective_backup_dir` を足す |
| `src/ui/check/sample/back.ts`・`kinds.json` | 見本の裏側に、上の値と command を足す。選ぶ欄 `#utime` を足す |

下絵との比べは変えない。バックアップの画面は、復元の PR が、比べる対象から外している。

### 4. 文書

38・43・51・71・72・[tracking](../db-design/tracking-system-tables.md)・DB_DESIGN・mnt-task-specs・D-221・Plans・project-memory、backlog の USB メモリ・クラウド・旧レジの SD の項、2 つの手順書の Google ドライブの 1 文は、この計画と一緒に直した。残りは実装と同じ commit で直す。

- `docs/initial-load-runbook.md`: 「backup の保持」の行を 30 日にし、出所を `mnt/backup.rs` と 71 の MNT-01-D3 に替える。流れ 3 の手順 8 は、次の文に替える。「バックアップの画面を開き、切ってあると出ていないこと、時刻が 16時 になっていること、保存先が出ていることを見る。店がもっと早くパソコンを切るなら、早い時刻を選ぶ。PC の外の控えを用意する（保存先の folder を Google ドライブと同期する。71 §71.13、関門 3）。今日の物がドライブの側に出るまで、業務の入力を始めない」
- 71 §71.13 の「本番の復元」と、`docs/msi-distribution-runbook.md` の、新しいパソコンで保存先を選び直す所: 選び直す所が無く、設定も空のままなので、消す。
- `docs/backlog.md` の「つなぐ順」の表の「設定とバックアップ」の行を、下の分け方に替える。守りの一覧は、14〜16 を消し、17 を USB メモリの PR、28 をホームの組に移し、29 は、保存先を変える所を置かないので消す。
- `90-traceability.md` を生成し直す。

### 5. バックアップがとれない・消えすぎる列

| 起きる列 | 結果 |
|---|---|
| 3 日続けて店を休み、次の朝に開く | 前の物は残る（30 日の内）。3 日のままなら、全部消えていた |
| ディスクの空きが無い | とれない。古い物も消えない（掃除は、1 本とれた後にだけ動く）ので、空きは自分では増えない。とれない理由は、バックアップの画面に出る。残る数は、1 日 2 本で 60 本ほどに増える。試しの DB は 1 本約 1MB（TD-1975）で、店の DB の大きさは未実測 |
| 時刻を、パソコンを切った後にする | その日の分は、朝の 1 本だけになる。選べるのは 16時 まで |
| 時刻を、今より前に替える | その時刻より後の物がまだ無ければ、時計の次の回が 1 本とる。害は無い |
| 読めない時刻が入っている | 「決まった時刻にはとりません」と出る。裏側は、読めない時刻を保存しない（S3） |
| 自動を切ってある店のデータを開く、そこへ戻す | 「毎日の自動バックアップは切ってあります。」と出る。戻した後の 1 本はとり、そのことは別に出る |
| 前の時点へ戻す | とる時刻は、その時点の値になる。残す日数は変わらない |
| パソコンの日付がずれる | 先へずれると、ずれた日数だけ、残る日が減る。昔の日付でとった物は、直した後に消える。前から在る列で、3 日より起きにくくなる |
| 前の版で、日数を 30 日より長くするか、読めない値にしてある | 31 日前からの物が消える。店に配った版はまだ無いので、当たる店は無い |

### 6. owner に見せる物

owner に見せた。初めの 1 つは、おすすめのとおりに決まった（TD-1976 の 12）。

| 店の場面 | 今の結果 | 直した後の結果 | おすすめ |
|---|---|---|---|
| **決まった。** 新しく入れたアプリを、設定を変えずに使う | 毎日 23 時にとる。店は、早い日は 16 時半、平日は 17 時 10 分にパソコンを切る（TD-1593）ので、とれるのは朝に開いたときの 1 本だけ | 毎日 16 時にもとる。その日の 16 時までの分が残り、その後の分は、次の朝の 1 本に入る | 初めを 16時 にする。早い日に間に合う中で、いちばん遅い。導入の日に合わせる手間（TD-844）も減る |
| 3 日続けて休み、次の朝に開く | 前のバックアップが全部消え、今朝の 1 本だけになる | 30 日ぶん残る（TD-1975） | 決定ずみ |
| 「バックアップ」を開く | 題の「どこまで戻しますか」だけが出る | 「バックアップの決まり」と、毎日とる時刻、このパソコンの保存先が出る。保存先は、見えるだけ（L-224） | — |
| 自動を切ってある店のデータを開く | 何も言わない | 「毎日の自動バックアップは切ってあります。」と出る | — |

### 7. 分け方

| PR | 使い手に届く物 | 足りない裏側 | 待つ物 |
|---|---|---|---|
| この packet | とる時刻を選べて、30 日ぶん残る | 無し | #459、復元の画面 |
| 文字の大きさ（R3 の見込み） | 選んだ大きさで、字だけが大きくなり、開き直しても残る（TD-1739・1740） | 無し | 見せ方の直し（D-220） |
| USB メモリ（R4 の見込み） | 差してある USB メモリに写すと決められ、最後にいつ写せたかが分かる | 差してある物の一覧、押した物と同じかの確かめ、写せた物の名 | この packet、旧レジの SD の守りを外す PR |
| 部門ごとの知らせ方（R3 の見込み） | 在庫が少ないときの知らせ方を、部門ごとに選べる | 部門の表に 2 列。「おまかせ」は、売れた数（Square の L6） | 商品の一覧の計画 |
| 部門を消す・足す（R3 の見込み） | 使わない部門を消し、要る部門を足せる | 消した印の列と command | 上と同じ表なので、その後 |
| 消費税の率（R3 の見込み） | 消費税が変わる日を、前もって入れておける | 日付つきの率の表 | Square の L7 |

USB メモリの PR は、店に配る版の後に入れる（TD-1976 の 13）。配る版の PC の外の控えは、Google ドライブの同期にし、店へ入れる前に関門 3 で通す（71 §71.13）。

## Acceptance Criteria

- AC1: `cargo test` と `npm test` が exit 0 で、Test Plan の T1〜T9 を含む。
- AC2: Test Plan の誤りを 1 つずつ入れると、N1〜N13 は `cargo test`、M1〜M17 は `npm test` の当たる試験が、期待との違いで落ちる。落ちた文も記録する。待ちが足りないか、メモリの上限や強制終了で落ちた物は数えない。
- AC3: `git diff origin/main...HEAD -- src-tauri/src/mnt/offsite.rs src-tauri/src/mnt/restore.rs src-tauri/capabilities package.json package-lock.json src-tauri/Cargo.toml src-tauri/Cargo.lock` が空。`cleanup_old_backups` の中身に差が無い。`schema_v_base.rs` の差は、設定の 2 行だけ。
- AC4: `generate_bindings` と `cargo run --bin generate_traceability` で生成し直した後、`cargo fmt --check`・`cargo clippy --all-targets --all-features -- -D warnings`・`cargo check --release`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh`・`bash scripts/check-command-drift.sh`・`cargo run --bin generate_traceability -- --check` が exit 0。
- AC5: `rg -n 'どこまで戻しますか' src/ui docs/function-design`、`rg -n 'backup_retention_days' src src-tauri/src docs/function-design docs/db-design docs/architecture`（T1 と 71 の試験の表の、前の行が在る場合だけを除く）、`rg -n '23:00|保持日数は 3 日' docs/initial-load-runbook.md src-tauri/src/db/schema_v_base.rs src-tauri/src/mnt/backup.rs` が何も出さない。
- AC6: owner が L3-1 を見て、結果が `PASS`。
- AC7: Ready の前に、Coordinator が、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、「画面と窓」の行に `backup` が在り、「誤り」と「名が箱からはみ出す」のどちらの段にも、`backup` の、main の結果に無い行が無い。選ぶ欄の字の欠けは、この page では測らないので、L3-1 で見る。

## Design Readiness

- 引用する設計正本: [51](../function-design/51-ui-restore.md) の UI-RST-D1・D3・D4・D6、[52](../function-design/52-ui-write.md) の UI-WRITE-D1〜D3・D5、[38](../function-design/38-biz-system-service.md) §38.3、[43](../function-design/43-cmd-settings-log.md) §43.4・§43.8.0〜§43.8.2、[71](../function-design/71-mnt-backup.md) の MNT-01-D3・D16・D17 と §71.5・§71.8、[22](../function-design/22-mnt-migration.md) §3.3、D-162・D-221。
- 受け持つ守りの一覧（repo の外の `guards-shell.md`）: 14（送る形は `16:00`）・15（保存してある時刻を出し、読めなければ保存もさせない）・28 のうち、切ってあると分かること。16 は、日数を選ぶ所が無いので当たらない。29 は、保存先を変える所を置かないので当たらない。
- 裏側の code を読んで確かめたこと:
  - `backup_time` と `backup_retention_days` を読むのは `mnt/backup.rs` だけで、毎回 DB から読む。だから、書いた時刻は時計の次の回から効く。
  - 掃除を呼ぶのは `check_auto_backup` の 2 か所で、どちらも 1 本とれた直後。手動・戻す前・戻した後の 1 本（MNT-01-D17）・更新の前の 1 本は、掃除をしない。
  - `backup_enabled` と `backup_path` を書く画面は、この PR の後も無い。新しい DB では、`1` と空。
- 絶対保証の抜け道: 「30 日残る」のは、自動の掃除に対してだけ。人が file を消す、パソコンの日付がずれる、パソコンが壊れる、は含まない。
- 前提の調べ（2026-12-26）: `<select value>` は、`onChange` の後に `value` を替えなければ、欄が元の値に戻る。入れてある react-dom 19.2.4 の `restoreStateOfTarget` を読み、試しでも、返事の前は前の時刻のままだった。
- 未確認の前提: Google ドライブの同期に、今の保存先（`%APPDATA%` の下の、ふつうは見えない folder）を入れられること。入れられなければ、保存先を変える所が要る（D-221 の Revisit）。この PR の完了には要らない。
- 判定: ready（#459 と復元の画面が main に入ってから始める）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D3（替える）、D-221 の 1 | 71 §71.5・§71.8 | S1 | T1 | 非対象（日付を進める手順が要る） |
| §71.8 手順 1・5、MNT-01-D16・D17 | 71 | S2。動きは変えない | T2、T1、今ある `test_check_auto_backup_req901_*`・`test_auto_backup_timer_req901_d16_*` | 非対象 |
| 43 §43.8.0 | 43 | S2 | T2 | L3-1 |
| 38 §38.3 手順 1（替える） | 38 | S3 | T3 | 非対象 |
| D-221 の 2、MNT-03-D21 | decision-log、22 §3.3 | S4 | T4、今ある `test_migration_req903_base_schema_is_pinned` | L3-1 |
| 43 §43.4・§43.8.1、実行の thread、UI-WRITE-D5 | 43、52 | S5 | T4 | 非対象 |
| UI-RST-D6（新）、UI-RST-D1、D-221 の 3 | 51 | `data/backup.ts`・`backup.tsx` | T5〜T9 | L3-1 |
| UI-RST-D3・D4 | 51 | 何も選んでいない右の面だけを替える | 復元の PR の `restore.test.ts` | 非対象（復元の L3 が見た） |
| UI-WRITE-D1〜D3 | 52 | `send` を使う | T7・T8 | 非対象 |
| D-162 の (1)・(3)・(6) | decision-log | D-221 が置き換える | T1・T3・T4 | 非対象 |
| REQ-901・REQ-903・REQ-905 | `90-traceability.md` | 試験に付け、生成し直す | T1〜T9 | 非対象 |

除外: MNT-01-D8〜D12（USB メモリ）は変えない。写す元は、いちばん新しい 1 本で、残す日数に依らない。MNT-01-D12 の先の日付の物は、その日付から 30 日過ぎるまで残るようになるだけで、扱いは同じ。MNT-03-D26 の更新の前の 1 本も、30 日残る。D-030 は、依存を変えない（AC3）。

## Test Plan

T1〜T4 は Rust（合成の DB と一時の folder）。T5〜T9 は `src/ui/check/restore.test.ts`（店の版の入口を happy-dom で開き、裏側の返事だけを偽の物にする）。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-01-D3 | 30 日の内の物が消える。いつまでも消えない。前の設定が効く | unit | T1 `test_check_auto_backup_req901_d3_keeps_thirty_days`（足す。30 日前と 31 日前の物を置いて 1 本とると、30 日前だけが残る。設定に `backup_retention_days` の `3`・`abc` が在っても同じ） | N1〜N3 |
| §71.8、43 §43.8.0 | 画面の時刻と、時計の時刻が違う。切ってあるのに、とると言う | unit | T2 `test_backup_screen_state_req901_time_is_what_the_timer_reads`（足す。`16:00`・`9:00` は HH:MM で返り、空・`24:60`・`1600` は無い。`backup_enabled` が `0` か、行が無ければ偽） | N4・N5 |
| 38 §38.3 | 読めない時刻が残り、黙ってとらない | unit | T3 `test_upsert_setting_req901_backup_time_is_readable_by_the_timer`（足す。`16時`・`24:00`・`1600`・空白だけ・全角を断り、前の値が残る。`00:00`・`16:00`・`23:59`・空は通る。ほかの key は、今ある `test_upsert_setting_req905_other_keys_are_not_validated`。説明を時刻の検査に替え、`backup_time` の行を外す） | N6〜N8 |
| D-221 の 2、実行の thread | 新しい店で、パソコンを切った後の時刻になる。とっている間に窓が固まる | unit | T4（今ある `test_get_all_settings_req905_returns_seeded_settings` を、初めの設定 8 件の key の列と、時刻が `16:00` であることの比べにする。今ある `test_inspect_backup_cmd_req901_runs_off_main_thread` の名の列に、2 つを足す） | N9〜N12 |
| UI-RST-D6 | 違う時刻を見せる | integration | T5「UI-RST-D6: 毎日とる時刻が %s なら「%s」と出す」 | M1〜M3 |
| UI-RST-D1・D6 | 切ってあるのに言わない。切ってあることと、戻した後の 1 本のことが、片方を隠す | integration | T6「UI-RST-D6: 自動を切ってあれば、そう言い、時刻を出さない。戻した後の 1 本のことは、別に出す」（1 本を待つ間、とれないとき、とれた後の 3 つで見る） | M4〜M6・M16 |
| UI-RST-D6、UI-WRITE-D1・D2 | 書ける前に変わったと見せる。別の設定に書く | integration | T7「UI-RST-D6: 選んだ時刻だけを送り、書けたら読み直して見せる」 | M7〜M12 |
| UI-RST-D6、UI-WRITE-D3 | 失敗したのに、変わったと見せる | integration | T8「UI-RST-D6: 書けなければ、前の時刻のまま。もう一度保存は、同じ物を送る」 | M13・M14 |
| UI-RST-D1・D6 | 読めないのに時刻を出す。遅れた返事で、前の値に戻る。「読んでいます。」のまま止まる | integration | T9「UI-RST-D6: 読めるまで時刻を出さない。遅れて届いた前の返事は、使わない」「UI-RST-D6: 戻した後の 1 本が出来て、（印を見ている間・一覧を読み直す間）に時刻を書けても、一覧と新しい時刻が出る」 | M11・M15・M17 |

1 つずつ入れる誤り:

- 裏側: N1 日数を 3 にする。N2 日数を 31 にする。N3 日数を、前の設定から読む。N4 時刻を、読めるか見ずにそのまま返す。N5 切ってあっても、とると返す。N6 時刻を確かめない。N7 空の時刻を断る。N8 時刻の確かめを、ほかの key にも掛ける。N9 初めの時刻を `23:00` のままにする（hash は、その SQL に合わせる。T4 の値の比べで落ちることを見る）。N10 日数の行を残す（同じ）。N11・N12 2 つの command の `(async)` を、1 つずつ外す。N13 戻した後の 1 本をとる回でも、掃除をする（31 日前の物が消えて、復元の PR の試験が落ちる）。
- 画面: M1 候補に無い時刻を出さない。M2 分のある時刻を、時だけで出す。M3 時刻が無くても、16時 と出す。M4 切ってあっても言わない。M5 切ってあっても時刻を出す。M6 とれない理由が在ると、切ってあることを出さない。M7 返事の前に値を変える。M8 画面の言葉（16時）を送る。M9 別の設定に書く。M10 書けた後、読み直さない。M11 書けた後、読み直さずに、途中の読取りだけを捨てる。M12 書けた後、焦点を題へ移さない。M13 断られた理由を出さない。M14 失敗しても、書けたとする。M15 読めないか、読む間に、時刻を出す。M16 保存先を出さない。M17 遅れて届いた返事も使う。

状態の移り変わり（段の順に見た）:

| 段 | 見る物 | どこで |
|---|---|---|
| 入口と出口 | 左の目次、戻した結果を閉じた後、「やめる」の後 | T5〜T9、復元の `restore.test.ts` |
| 値の形 | 候補に在る、無い（23時、9時30分）、空、読めない。自動が切ってある、設定の行が無い | T2・T5・T6 |
| 印の寿命 | 時刻（画面に入るたびと、書けた後に読む）、下の帯の文（画面を出るまで） | T7・T9 |
| 順番と割り込み | 返事を待つ間の 2 つ目、失敗してもう一度、「保存しない」、断られる、前の読取りの失敗が後の成功の後に届く、書く間に、5 秒ごとの読取りか、一覧の読み直しが重なる | T7〜T9 |
| まわり | 裏側の時計、掃除、戻した後の 1 本 | T1・T2・T9、今ある試験 |
| 見た目と手 | 長い保存先の折り返し、選ぶ欄の字の欠け、キーボードで選ぶ | AC7、L3-1 |

今在る試験で、期待を替える物:

| 試験 | 前 → 後 | 理由 |
|---|---|---|
| `test_run_cleanup_req901_d3_*` の 3 つ、`test_check_auto_backup_req901_d3_db_error_skips_cleanup_but_keeps_backup`、`test_upsert_setting_req901_backup_retention_days_accepts_only_positive_integers` | 消す。T1 に替える | 日数を設定から読まなくなり、確かめる枝が無い（TD-1975） |
| `test_check_auto_backup_req901_d17_takes_one_while_the_mark_is_empty` | 10 日前の物 → 31 日前の物 | 30 日残すと、10 日前の物は掃除が動いても残り、誤りを見つけられない |
| `restore.test.ts` の、何も選んでいない右の面 | 「どこまで戻しますか」→「バックアップの決まり」と欄 | UI-RST-D6 |
| `load.test.ts` の「D-200: つないでいない画面は…」 | バックアップを開いたときの command を 1 つ足す | 保存先を読む |

試験の書き方: happy-dom の `selectedOptions` は、初めの答えを覚えたまま返す。選んである時刻は `selectedIndex` で読む。

### 試しの結果

復元の画面の実装（branch `feat/restore-screen` の `e6512cce`）の写しの上に、画面の側だけを作って確かめた。製品の code にはしない。Rust は読んだだけで、流していない。

- 見たのは、1 つ前の版（`c92419d2`）の形。`ulimit -d 4000000; CARGO=npx ~/.cargo/bin/cargo-slot vitest run --maxWorkers=2 --maxConcurrency=2` で、`restore.test.ts`・`partner.test.ts`・`load.test.ts` が `Tests  110 passed (110)`、`parts.test.ts`・`names.test.ts`・`load.test.ts` が `Tests  34 passed (34)`。下絵との比べは、67 件のうち 10 件だけを流した。
- その後に替えた 2 つ（書けた後に全部を読み直すこと、切ってあることを別の行に出すこと）と、それを見る T6・T7・T9 の終わりは、まだ流していない。M1〜M17 も、この形では流していない。AC2 が見る。

## L3

開発用の Windows で、合成の DB を使い、`npm run tauri dev` で L3-1 を見る。店の PC では流さない。手順書（repo の外）は、Coordinator が渡す。

- 始める前に、[予行演習の準備と片付け](../msi-distribution-runbook.md#確かめる項目) の「始める前に」のとおり、アプリを全部止め、開発用のデータの folder 2 つを別の名へ退避して、名を控える。終わったら「終わった後」のとおりに戻す。消さない。
- 何も置かずに起動する。空の DB が、この PR の初めの値で出来る。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 決まり | 「バックアップ」を押す。毎日とる時刻で「12時」を、次にキーボードで「15時」を選ぶ。アプリを × で閉じ、もう一度開いて「バックアップ」を押す | 初めは「16時」と、このパソコンの保存先が出る。どちらの字も、欠けたり、はみ出したりしない。選ぶと「毎日12時にとります。」のように出る。開き直しても「15時」のまま |

## Recovery

- merge の後に code の誤りが見つかったら、`git revert` で戻す。表の形は変えない。選んだ時刻は店のデータに残り、前の版も同じ key を読む。
- 店に配った後に戻す commit では、`mnt/backup.rs` の `DEFAULT_RETENTION_DAYS` を 30 にし、起点の SQL は戻さない（22 の MNT-03-D21）。前の版は、日数の設定の行が無ければこの値で掃除するので、3 のまま戻すと、次に 1 本とれたときに 3 日より前の物が消えるためだ。店ですることは無い。
- 掃除に消された物は、パソコンの中からは戻せない。USB メモリに写してあれば、新しい 30 本の中から戻せる。

## Data Safety

- 使うのは合成の DB とバックアップだけ。店の DB・バックアップ・USB メモリ・log を開かず、commit しない。
- Rust の試験は `tempfile` の一時の folder、画面の試験はメモリの中の偽の返事だけを使い、開発用のデータの folder（`%APPDATA%` と `%LOCALAPPDATA%` の下の `com.inventory-system.desktop`）に触れない。
- L3 では、その 2 つの folder を、消さずに同じ親の下の別の名へ移し、名を控えて、終わったら戻す。L3 の記録と退避の名は、repo の外の `.local/` に置く。
