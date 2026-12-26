# 画面をつなぐ: バックアップから戻し、戻した後に新しいバックアップをとる

## Workflow State

- Risk: R4
- Plan Commit: 30f67f844b5253e807c6e8fb5f212614be6e21ee
- Amendments: none

## Risk

Risk: R4

Reason: 店のデータの全部を前の時点へ戻す操作を、画面から初めて呼べるようにする（`docs/DEV_WORKFLOW.md` の Risk Tiers の「backup の復元」）。戻す処理（[71](../function-design/71-mnt-backup.md) §71.7）で変えるのは、手順 6a に印を 1 つ足すことだけ。

## Goal

パソコンが壊れたか、間違えて直したときに、店の人が画面だけで、前のバックアップに戻せるようにする。続けてパソコンを失っても困らないように、戻した後のバックアップも残す。

Goal Invariant:

### 最小完了条件

- バックアップの画面に、いちばん新しいバックアップが 1 つ出る。「もっと前に戻す」を押すと、このパソコンの中と USB メモリの物が、新しい順に全部出る。
- 選ぶと、戻せるかと、今と戻した後の違い（商品の数、最後の記録の時刻）が見える。確かめて戻すと、戻した時点のデータで画面が始まる。
- 戻した後の中身のバックアップが、裏側の時計の次の回（1 分ほど）で 1 本、パソコンの中にできる。とれなければ、とれるまで試し、理由を出す。
- 新しいパソコンでも、USB メモリを差せば、同じ画面から戻せる。

### 失敗定義

- 今の内容を残せていないのに、そう知らせずに戻す。
- 戻せなかったのに戻したと言う。戻したのに、戻せなかったと言う。戻せたか分からないのに、どちらかだと言う。
- 戻した後に、戻す前の打ちかけや要求が、戻したデータに書かれる。
- 戻した後のバックアップが無いまま、「今日の分はある」として次の日まで気づかない。

### 非目的

- 消えた商品を入れ直すこと。次の PR で行う（下の「分け方」）。この PR は、消えた商品の一覧を見せるまで。
- 復元の後の在庫、消えた仕入れや廃棄の一覧と入れ直し（[関門 22](../Plans.md#導入の前の関門)、[backlog](../backlog.md#restore-stock-baseline)）。
- 売上をレジから受け取り直すこと（[Square の ADR](../adr/2026-12-18-square-register.md) の L8）。この版の画面は「売上は自動で戻る」と言わない。
- USB メモリを写す先に決めることと、写したかを見せること（[backlog](../backlog.md#offsite-screen)。設定とバックアップの組）。全部の画面がつながるまで店に配らない（D-200）ので、間が空いても店は困らない。
- とる時刻・残す日数・保存先を変えること（同じ組）。今の画面に在る、見本の「バックアップの決まり」の 3 つの欄は消す。
- データを開けずにアプリが始まらないときの画面（枠の組）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、読む土台（#455）と、取引先を書く計画（`docs/plans/2026-12-26-partner-write.md`）が入った main。Rust の path は `src-tauri/src/` を起点に書く。

### 1. 裏側

決まりは、設計書に書いた（この計画と一緒に直した）。ここには、file ごとにすることだけを置く。

| | file | すること | 設計書 |
|---|---|---|---|
| S1 | `db/system_repo.rs`・`mnt/restore.rs`・`mnt/backup.rs`・`biz/system_service.rs` | 印の key `restored_backup`。`carry_instore_record` を呼ぶトランザクションの中で空にする 1 行。`check_auto_backup` の初めで、空なら 1 本とって名を書く。設定の更新から断る key に足す | 71 の MNT-01-D17、手順 6a・§71.8 手順 0 |
| S2 | `cmd/settings_cmd.rs`・`cmd/mod.rs` | `RestoreBackupRequest` に `request_id`。番号と結果を持つ static の Mutex と、それを見る `restore_once`。今の `restore_backup` の中身は、名を替えて中で呼ぶ。`CmdError` に `Clone` を足す | 71 の MNT-01-D19 |
| S3 | `mnt/offsite.rs`・`cmd/settings_cmd.rs` | command `list_medium_backups` | 71 §71.11.6a（MNT-01-D18） |
| S4 | `mnt/backup.rs`・`cmd/settings_cmd.rs` | 最後の記録を読む関数を 1 つにし、バックアップと復元の記録を除く。command `get_backup_screen_state` | 71 §71.12 手順 4、43 §43.8.0 |
| S5 | `cmd/settings_cmd.rs`・`cmd/product_cmd.rs` | `create_backup`・`restore_backup`・`list_backups` と、窓を読み直すたびに呼ぶ `list_suppliers_with_usage`・`list_wholesalers` を `#[tauri::command(async)]` にする | 43 §43.8.2 の「実行の thread」、40 の取引先の節 |
| S6 | `cmd/settings_cmd.rs` | 文の 2 つを「バックアップ」にする。`AUTO_BACKUP_FAILED` は「自動のバックアップをとれませんでした」、`UNREADABLE_BACKUP` は「このバックアップを読めませんでした。別のバックアップを選んでください。」 | 43 §43.7・§43.8.5 |
| S7 | `lib.rs` の 2 つの登録・`src/lib/bindings.ts` | 足した 2 つの command と、型 | 43 §43.11 |

`check_auto_backup` の、今日の分の数え方と、`mnt/restore.rs` のほかの手順は変えない。

### 2. 画面

決まりは [51](../function-design/51-ui-restore.md) の UI-RST-D1〜D4 に書いた。ここには file だけを置く。

| file | すること |
|---|---|
| `src/ui/data/send.ts` | 要求に `quiet` を足す。渡すと、待つ間、上の帯に「保存しています」を出さない |
| `src/ui/data/backup.ts`（足す） | `list_backups`・`list_medium_backups`・`inspect_backup`・`get_backup_screen_state`・`create_backup`・`restore_backup`・`get_auto_backup_failure` を呼ぶ。残して戻すまでを 1 つの要求にする。戻した結果を `sessionStorage` に置く。アプリを閉じる |
| `src/ui/screens/backup.tsx` | 見本のデータの上で動く前の中身を消し、書き直す |
| `src/ui/screens/shell.tsx`・`state.ts` | 戻した結果が在れば、初めにバックアップの画面を開く。`live` に `backup` を足す |
| `src/ui/data/load.ts` | `read` を export する |
| `src/ui/next.css` | 足した所の並びに、窓 `#udlg` の行と、「戻しています」の面を薄くしない行を足す |
| `state.ts`・`types.ts`・`data/{box,take,config}.ts`・`box.tsx`・`screens/{hist,take,bulk,home}.tsx` | 前の中身だけが使っていた `insertDelivery`・`forgetCount`・`forget` 4 つ・`Lost`・`S.rl` などを消す。`baks` と `addBackup` のうち、`boot.tsx` が使う `baks` は残す。ホームの「バックアップから戻した後」の行も消す |

確認の窓（D-207）は通さない。だから、[52](../function-design/52-ui-write.md) の「ほかの画面が使うとき」が挙げる `guard` と `confirm.tsx` の直しは、この PR では入れない。

### 3. 検査

| file | すること |
|---|---|
| `src/ui/check/restore.test.ts`（足す） | 下の T9〜T15 |
| `sample/{back,config}.ts`・`build.mjs` | 見本の裏側に上の command を足す。戻した後の場面 `restored` を足す。窓を閉じる `@tauri-apps/api/window` も、見本に差し替える |
| `record.mjs`・`walk.mjs` | 下絵と比べる記録から `main#backup` を外す。乱数の操作は、この画面では目次へ出るだけにする |
| `steps.mjs`・`confirm.mjs`・`names.mjs`・`mock/checks/check{16,21,22}.mjs` | 前の中身で戻す操作を消す |
| `tour.mjs`・`kinds.json` | 新しいボタンへの道と分け方を足し、無くなった物を消す |
| `load.test.ts`・`port.test.ts` | 期待を替える（Test Plan の表） |

「見本：次の保存に失敗する」は、ほかの画面の失敗の検査が使うので、検査の版だけに残す（`on("all")`）。まだつないでいない画面の失敗を全部 `send` で受けたら消す。

### 4. 文書

51・71・43・40、`docs/backlog.md` の USB メモリの項（[写す先に決める操作](../backlog.md#offsite-screen)）と消えた商品の行、`docs/msi-distribution-runbook.md` の最後の記録の文は、この計画と一緒に直した。残りは実装と同じ commit で直す。

- 52: 「ほかの画面が使うとき」の「バックアップから戻す」の行を、「使える。待っていることと失敗は、右の面に出す（[51](../function-design/51-ui-restore.md) の UI-RST-D3 の `quiet`）」に替える。
- 71 §71.10 の試験の表。38 §38.3 の、設定の更新から断る key に `restored_backup` を足す。`docs/architecture/mnt-task-specs.md` の自動バックアップの条件に、戻した後の 1 本を足す。
- [Square の ADR](../adr/2026-12-18-square-register.md) の、ラベルを剥がす案内の文（「復元の後の番号に残る限界」と、「受け入れる穴」の X83 の行の「選んだ控えの日時より後に貼った」）を、51 の UI-RST-D4 の形（日時で選ばせず、読んで商品が出ない物）に合わせる。
- `docs/decision-log.md` に D-219 を足す。D-032 のうち、画面の部品と戻った後の行き先だけを替える: 確かめは右の面で 1 回、残せないときの続け方はチェックでなくボタン、戻した後はホームでなくバックアップの画面。戻す前に必ず残すことと、残せないときだけ本人が認めて続けることは変えない。
- `docs/backlog.md`:「つなぐ PR で守ること」のラベルを剥がす案内の行を消す。守りの一覧の 1〜13 は、残る 9（関門 22）・10 と 12（次の PR）・11（L8）だけにする。つなぐ順の表の「設定とバックアップ」から復元を外す。PC の外の控えの (a) の (1) を消す。
- `docs/initial-load-runbook.md` の「復元の通しの演習」: 手順 2・5 の、file の名で選ぶ所を、名の中の日付と時刻で選ぶ形にする。画面は名を出さず、同じ分の物が並んだときだけ秒まで出すので、名の 14 桁と 1 つに決まる。演習では、データの folder を退避して商品が 0 件なので、同じ名の物がパソコンに在っても、USB メモリの物を読む。
- `src-tauri/tests/design_compliance_test.rs` の設計書の対応表に `51-ui-restore.md` の 1 行を足す。Rust の関数を持たないので、中身は空。
- `90-traceability.md` を生成し直す。`docs/diagrams/current-system.md` の、つないだ画面の文にバックアップを足す。

### 5. owner に見せる物

使い手に見える動きのうち、下絵に無いか、下絵と違う物。計画の承認を求めるときに、この表のまま見せる。owner に決めてもらう物は無い。

| 店の場面 | 今の結果 | 直した後の結果 |
|---|---|---|
| 間違えて直したので、昨日へ戻したい。「バックアップ」を開き、いちばん新しい行を押す | 消える記録の種類と数が出る（見本の数） | 商品の数と最後の記録の時刻が、今と戻した後で並ぶ（TD-1927 の 9） |
| 「…に戻す」を押す | すぐ終わる（見本） | 数秒、「戻しています」と出て、ほかの所は押せない。終わると画面が開き直り、バックアップの画面に「…に戻しました」と出る。ホームには移らない |
| 戻した後、続けて店を開ける | 新しいバックアップの知らせは無い | 1 分ほどで「新しいバックアップ とりました」に変わり、左の一覧も読み直す。とれなくても店は続けられ、理由が出る（TD-1927 の 8） |
| ディスクがいっぱいで、今の内容を残せない | 場面が無い | 「今の内容を残せません」と理由が出て止まる。「残さずに戻す」を押したときだけ進む。前の決まり（D-032）のチェックの欄は、このボタンに替わる |
| 戻している途中で故障し、戻せたか分からない | 場面が無い | 「アプリを開き直してください」と出る。押せるのは「アプリを閉じる」だけ |
| 戻す時点を間違えた | 一覧から、戻す前の物を探す | 結果の面を閉じるまでは、「戻す前の内容に戻す」を押せる。閉じた後も、残した物は、残す日数（初めは 3 日）の間、一覧から選べる |
| パソコンのバックアップがこわれていて、USB メモリの物は無事 | 場面が無い | 同じ行を押せば、USB メモリの物で戻せる。どちらを使うかは聞かない |
| 新しいパソコンに替えて、「バックアップ」を開く | 場面が無い | いちばん新しい 1 つでなく、初めから全部が出て、USB メモリの物が上に並ぶ（TD-1927 の 7 の例外）。差していなければ「USBメモリを差してください。」と出る |
| 「バックアップ」の画面で、とる時刻・残す日数・USB メモリの欄を探す | 3 つの欄が在る（見本） | 欄が無い。設定とバックアップをつなぐときに、本物の値で入れる |

### 6. 分け方

| PR | 使い手に届く物 | 主な中身 |
|---|---|---|
| 1（この packet、R4） | バックアップから戻せる。戻した後のバックアップが残る | 上の全部 |
| 2（R4 の見込み） | 消えた商品を、まとめて 1 回で入れ直せる（owner の決定、repo 外の回答台帳 TD-1927 の 10・TD-1285・TD-1288・TD-1506） | 一覧を読む command と、入れ直す行・入れない行を 1 つの取引で決める command |
| Square の L8（R4） | 新しいパソコンでも、レジに送ってあった商品と売上が戻る | ADR の D11・X82・X83 |

1 本目だけが入っても、消えた商品の一覧は DB に残り、失われない。店に配る版は、まだ作れない（D-200）。

## Acceptance Criteria

- AC1: `cargo test` と `npm test` が exit 0 で、Test Plan の T1〜T15 を含む。
- AC2: Test Plan の誤り M1〜M88（M25・M71 は欠番）を 1 つずつ入れると、M1〜M14 は `cargo test`、M15〜M88 は `npm test` の当たる試験が落ちる（exit code が 0 でない）。落ちた文も記録する。待ちが足りずに落ちただけの物は数えない。
- AC3: `git diff origin/main...HEAD -- src-tauri/src/db/migration.rs src-tauri/src/db/schema_v_base.rs src-tauri/capabilities package.json package-lock.json src-tauri/Cargo.toml src-tauri/Cargo.lock` が空。`git diff origin/main...HEAD -- src-tauri/src/mnt/restore.rs` のうち、`mod tests` の外の差は、印を空にする所だけ。
- AC4: `cargo fmt --check`・`cargo clippy --all-targets --all-features -- -D warnings`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh`・`bash scripts/check-command-drift.sh`・`cargo run --bin generate_traceability -- --check` が exit 0。`generate_bindings` の後に差分が無い。
- AC5: `git diff origin/main...HEAD -- src/ui/check/partner.test.ts src/ui/screens/vendor.tsx` が空で、`partner.test.ts` が通る。
- AC6: `rg -n '自動で受け取り直|自動で戻る|控え|listLogs|[oO]ffsite' src/ui/screens/backup.tsx src/ui/data/backup.ts` が何も出さず、`rg -n '(AUTO_BACKUP_FAILED|UNREADABLE_BACKUP): &str = .*控え' src-tauri/src/cmd/settings_cmd.rs` も何も出さない。
- AC7: owner が L3-1〜L3-4 を見て、結果が `PASS`。
- AC8: Ready の前に、Coordinator が、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、「誤り」の段に `#backup` と `#udlg` の行が無い。

## Design Readiness

- 引用する設計正本: [51](../function-design/51-ui-restore.md)、[71](../function-design/71-mnt-backup.md) §71.7・§71.8・§71.11・§71.12・§71.13、[43](../function-design/43-cmd-settings-log.md) §43.6〜§43.9、[40](../function-design/40-cmd-product.md) の取引先の節（4 つとも、この計画と一緒に直した）。52 の UI-WRITE-D1〜D3・D5、D-032・D-191・D-200・D-207・D-213・D-214、Square の ADR の「復元の後の番号に残る限界」。
- 受け持つ守りの一覧（repo の外の `guards-shell.md`）: 1（UI-RST-D3 と D-032）・2（UI-RST-D2）・4（UI-WRITE-D1）・5（UI-RST-D4）・6 と 7（UI-RST-D3 の表と MNT-01-D19）・8（MNT-01-D17）・13（UI-RST-D4 のラベルの文）。3 は D-213 で済み。9 は種類ごとの件数を関門 22 が足す。10・12 は次の PR、11 は L8。
- 裏側の code を読んで確かめたこと:
  - 印を書く所: `restore_backup_with_ops` の `carry_instore_record` は、`conn.transaction()` と `tx.commit()` の間に在り、その後に manifest を `committed` にする。ここに足せば、戻した DB には必ず印が在り、戻せなかった DB には無い。`upsert_setting` は、書けた行が 1 行でなければ失敗にする。
  - 印を書き換える道: `app_settings` に書く製品の code は `system_repo::upsert_setting` だけで、画面から届くのは `biz::system_service::upsert_setting` の 1 つ。そこで断る。
  - `restore_backup` の `internal` は 3 か所（保存先を取れない、DB の Mutex を取れない、仮の接続を開けない）で、どれも接続を取り出す前に返る。1 回目が途中で落ちて Mutex が壊れた後の 2 回目だけは「元のまま」と言えないので、MNT-01-D19 が先に受ける。
  - 窓を読み直すたびに `load.ts` が呼ぶ 3 つのうち、`search_products` はもう `(async)` で、残る 2 つが画面を動かす thread で DB を待つ。戻した直後は、ちょうど時計が 1 本とる間に重なる。
  - `list_medium_backups` に要る物（媒体を探す `find_media`、正式な名の物を集める `official_copies`、直列にする `lock`、掃除から外す `exempt_from_cleanup`）は、全部在る。
- 前提・制約: 保存先を変える画面はまだ無いので、保存先は既定の folder。
- 絶対保証の抜け道: 51 の「受け入れる穴」と、71 の MNT-01-D17 の「残ること」。
- 前提の調べ（2026-12-26）:
  - Tauri v2 の公式の文書（https://v2.tauri.app/develop/calling-rust/ ）: `async` の無い command は、`#[tauri::command(async)]` を付けない限り、画面を動かす thread で走る。
  - Tauri 2.11.1 の `scripts/ipc-protocol.js`: 返事の読取りに失敗すると、同じ要求を `postMessage` でもう 1 度送る。
  - MDN（https://developer.mozilla.org/en-US/docs/Web/API/Window/sessionStorage ）: `sessionStorage` は読み直しでは残り、窓を閉じると消える。
  - MDN（https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog ）: `closedby="none"` の窓は、作った側が決めた方法でだけ閉じる。`showModal()` の既定は、Esc で閉じる。
  - MDN（https://developer.mozilla.org/en-US/docs/Web/API/Crypto/randomUUID と https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts ）: `crypto.randomUUID()` は安全な文脈でだけ使え、`localhost` と、`.localhost` で終わる名は `http` でも当たる。このアプリの Windows の版は `http://tauri.localhost` で開く（tauri 2.11.1 の `src/manager/mod.rs`）。
- 未確認の前提: 戻すのにかかる時間、WebView2 で読み直しの後に結果が残ること、本物の USB メモリの物が一覧に出て戻せること。L3 で見る。
- 判定: ready（#455 と、取引先の #457 は main に入った）。設計に、未決は無い。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D17（新）、D-213 | 71 §71.7 手順 6a・§71.8、38 §38.3 | S1 | T1〜T3 | L3-1 |
| MNT-01-D19（新） | 71 §71.7、43 §43.9 | S2、`data/backup.ts` | T4・T11 | 非対象（返事を失わせる手順が無い） |
| MNT-01-D18（新）、D8・D12・D16 | 71 §71.11・§71.8 | S3 | T5・T6 | L3-2・L3-3 |
| MNT-01-D9 | 71 §71.12、43 §43.8.0 | S4、`data/backup.ts` | T7・T10 | L3-2 |
| MNT-01-D1・D5・D14 | 71 §71.7 | 印のほかは変えない（AC3） | 今ある test。起動で止まる 3 つは、今ある `test_startup_req901_b6_fail_closed_reconcile_is_operator_visible_before_init` | 非対象 |
| MNT-01-D4、CMD-ERR-D1 | 71 §71.7「失敗時の契約」、43 §43.9 | `data/backup.ts`・`backup.tsx` | T13、今ある `test_restore_backup_req905_maps_all_failure_kinds_without_message_parsing` | 非対象（故障を入れる手順は L3 に置かない） |
| UI-RST-D1（新）、43 §43.7 | 51 | `data/backup.ts`・`backup.tsx` | T9 | L3-2・L3-3 |
| UI-RST-D2（新） | 51 | `data/backup.ts`・`backup.tsx` | T10 | L3-2 |
| UI-RST-D3（新）、UI-WRITE-D1・D3・D5 | 51、52 | `send.ts`・`data/backup.ts`・`backup.tsx` | T11〜T13、AC5 | L3-1 |
| D-032、D-219（新） | decision-log | `backup.tsx` | T12 | L3-1 |
| UI-RST-D4（新）、D-191、復元の後の番号に残る限界 | 51、Square の ADR | `data/backup.ts`・`shell.tsx`・`backup.tsx` | T14・T15 | L3-1・L3-3・L3-4 |
| 71 §71.11.2（写す先に決める）・写したかの表示 | 71、[backlog](../backlog.md#offsite-screen) | 入れない | AC6 | 非対象（設定とバックアップの組） |
| §43.6・§43.8・§43.9、UI-WRITE-D5 | 43、40 | S5・S6・S7 | T8、AC4・AC6 | 非対象 |
| D-200 | decision-log | Scope の 3 | `port.test.ts`・`parts.test.ts` | AC8 |
| D-030 | npm の供給網 | 依存を変えない（AC3） | — | 非対象 |

除外: D-207（確認の窓）の 7 つの操作に、復元は入っていない。D-191 の、伝票と入庫の履歴を照らす案内は、消えた記録の一覧を出す関門 22 が受け持つ（71 の「入庫の下書きと復元の境界」）。30 §4.2 の `reregister` は、次の PR が呼ぶ。

## Test Plan

T1〜T8 は Rust（合成の DB と一時の folder）。T9〜T15 は `src/ui/check/restore.test.ts`（店の版の入口を happy-dom で開き、裏側の返事だけを `mockIPC` で、好きな時に返す）。試験の名に REQ-901 を付ける。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-01-D17 | 戻した後の 1 本が無い。増え続ける。とれないまま諦める | unit | T1「印が空なら、今日の分が在っても、自動を切ってあっても 1 本とって名を入れ、次の回はとらない。とれなければ空のまま、次の回でとる。印が無いか名なら、今までどおり」（`mnt/backup.rs`） | M2〜M5 |
| MNT-01-D17 | 戻したのに印が無い。閉じると忘れる。別の中身をとる | integration | T2「戻した後に、操作ログを書けなくても、DB を開き直しても、最初の回が戻した中身でとる。印に前の名が入ったバックアップへ戻しても、また 1 本とる。戻せなかった後は、印が変わらない」（`cmd/settings_cmd.rs`） | M1・M7 |
| MNT-01-D17、38 §38.3 | 印を書けないのに、戻したことにする。設定の更新で印が変わる | unit | T3（今ある `test_restore_numbering_req901_write_failure_recovers_current_db` に、印の 2 つを足す。今ある `test_upsert_setting_req901_refuses_the_missing_products_list` に key を足す） | M6・M8 |
| MNT-01-D19 | 送り直しで 2 度戻す。戻したのに「元のまま」と返す | unit | T4「同じ番号は 1 回だけ動かし、同じ結果を返す。動いている間に来た物は待つ。途中で落ちた番号は、分からないと返す。違う番号は動かす」（`cmd/settings_cmd.rs` の `restore_once`） | M9・M10 |
| MNT-01-D18 | 新しいパソコンで USB メモリの物が出ない。目印の無い drive を読む。確かめと復元に渡せない path を返す | unit | T5「記録の無い PC でも、目印のある USB メモリの正式な名の物だけを新しい順に返し、何も書かない。返した path で `inspect_backup` が通る」（`mnt/offsite.rs`） | M11・M12 |
| MNT-01-D16・D18 | 一覧に出した物が、選ぶ前に、次の回の掃除で消える | integration | T6「返した名は、30 本を超えても残る。一覧に出していない古い物は消える」（`cmd/settings_cmd.rs`） | M13 |
| MNT-01-D9 | 何もしていない日も、消える記録が在るように見える | unit | T7「最後の記録は、バックアップと復元を除く。今の DB と、バックアップの file で、同じ値になる」（`mnt/backup.rs`） | M14 |
| §43.6・§43.8・§43.9、40 | 戻す間か、戻して読み直す間に、窓が止まる | unit | T8（今ある `test_inspect_backup_cmd_req901_runs_off_main_thread` の名の列に、`create_backup`・`restore_backup`・`list_backups`・`list_medium_backups`・`get_backup_screen_state` を、`product_cmd.rs` の `test_batch_req201_draft_commands_are_async` に、取引先を読む 2 つを足す） | どれかの `(async)` を外す |
| UI-RST-D1 | 読み終える前の物、古い物、空の物、先の名の物を、最新として勧める。2 つを見分けられない。抜いた USB メモリの物を選べる。読めない理由が出ない | integration | T9（名が「UI-RST-D1」で始まる 11 件） | M15〜M24・M26・M27・M64〜M66・M68・M75・M76・M78 |
| UI-RST-D2、MNT-01-D9 | こわれた物に戻すボタンが出る。良い USB メモリの物へ届かない。空の物へ進む。確かめた物と違う物を戻す。前の返事で戻し始める | integration | T10（名が「UI-RST-D2」で始まる 8 件） | M28〜M34・M67・M69・M77 |
| UI-RST-D3、MNT-01-D19 | 2 回目の押しが、確かめを飛ばすか、2 回送る。別の復元に同じ番号を付ける。とった物が一覧に出ない | integration | T11「2 度押しでも 1 回ずつ送る…」「戻すたびに、違う番号を付ける…」「今すぐバックアップ…」 | M35・M37〜M39・M62 |
| D-032、UI-RST-D3 | 今の内容を残せないのに、黙って戻す | integration | T12「今の内容を残せなければ止まる…」を、断り・失敗・例外で | M36 |
| MNT-01-D4、UI-RST-D3 | 分からないのに元のままと言う。元のままなのに、アプリを閉じさせるか、「戻しています」のまま残る | integration | T13「元のまま。続けられる」を 2 つの `kind` で、「戻せたかが分からない…」を 4 つの返事で、「USB メモリの物から戻して…」 | M40〜M46・M63 |
| UI-RST-D4、D-191 | 古い画面から、戻したデータへ書く。前の結果を出す。戻したのに、戻せなかったと言う。送っていないのに「戻しています」と出す | integration | T14「2 度押しでも…」の終わり、「結果を置けないか、返事の形が違っても…」「前の結果を消せなければ…」「番号を作れなければ…」 | M47〜M51・M74 |
| UI-RST-D4、MNT-01-D17 | 戻す前の物や先の名の物を「とりました」と言う。とれた後も、前の理由や前の一覧を出す。とれないと閉じられない。戻す間の面や、戻せなかった文が消える。別の物を「戻す前の内容」にする | integration | T15「読み直した後に、結果と…」「とれたら、一覧も…」「行を選んだ後は…」「…「やめる」を押すと…」「行を選ぶ前に…」「残さずに戻すと…」「「戻す前の内容に戻す」は…」「新しいパソコンで戻した後は…」 | M52〜M61・M70・M72・M73・M79〜M88 |

Rust の試験が今の code で書けることは、次の関数を読んで確かめた。書いても流してもいない。

- T1: `setup_test_db` と、規約の名の file を置く今の形。失敗は `set_step_hook` の `vacuumed` で入れる。時刻を比べないので、時計を差し替えなくてよい。
- T2: `db::init_database` で path の分かる DB を作り、`timer_app` に渡す（`backup_time` が空なので、23 時をまたいでも結果が変わらない）。`mnt_backup::create_backup`、`mnt_backup::restore_backup`、`db::open_existing_database`、`auto_backup_tick` を、1 つの thread で呼ぶ。印に前の名が入った物は、1 本とった後に、もう 1 本 `create_backup` で作る。操作ログの失敗は、戻す元の file に trigger を足して入れる（今ある試験と同じ）。
- T1・T2 とも、名が秒までで、同じ名を上書きしないので、続けてとる間に 1.1 秒待つ。
- T4: `restore_once` は、番号・持ち場の Mutex・動かす関数を受けるので、DB 無しで試せる。落ちる形は `catch_unwind` で受け、壊れた Mutex を `into_inner` で開ける。
- T5: `Fx`・`put_backup`・`snapshot`。T6: 別の module なので、`offsite_medium_root` と `place_good_backups` を使う。掃除から外す名の組は、試験の全部で 1 つなので、ほかの試験が使わない日付の名にする。
- 今ある試験のうち、`restore_product_tests.rs` の、戻した DB の全部の表を比べる試験は、比べない設定の行に `restored_backup` を足す。

1 つずつ入れる誤り:

- 裏側: M1 戻すときに、印を空にしない。M2 今日の分が在れば、印を見ない。M3 とった後に、名を入れない。M4 とれなくても、名を入れる。M5 自動を切ってあると、印を見ない。M6 印を、復元が決まった後（`committed` の後）に書き、書けなくても続ける。M7 印の行が無いときだけ、空にする。M8 設定の更新から、印を書ける。M9 同じ番号でも、もう一度動かす。M10 途中で落ちた番号を、`internal` で返す。M11 PC の側の記録に在る USB メモリだけを返す。M12 目印を見ない。M13 名を掃除から外さない。M14 最後の記録に、バックアップの記録を入れる。
- 一覧: M15 初めから全部を出す。M16 商品が無くても、USB メモリの物を先にしない。M17 同じ名を 2 行にする。M18 同じ分でも秒を出さない。M19 年を出さない。M20 今より先の名の物を、最新にする。M21 今より先の名の物しか無いのに「最後は」と言う。M22 このパソコンに空の物が在ると、USB メモリを差すように言わない。M23 読み直す間、前の一覧を残す。M24 前の読取りの返事も使う。M26 一覧を読めない理由を出さない。M27 自動でとれていない理由を出さない。
- 確かめ: M28 `quick_check_ok` を見ない。M29 `newer_than_app` を見ない。M30 読めない物に、戻すボタンを出す。M31 パソコンの物がこわれていれば、諦める。M32 商品が無くても、パソコンの物から確かめる。M33 前の確かめの返事も使う。M34 一覧を読み直しても、選んだ物を残す。
- 戻す: M35 替わった直後の押しを受ける。M36 残す失敗を無視して戻す。M37 待つ間、上の帯に「保存しています」を出す。M38 番号を時計から作る。M39 番号が、窓を読み直すと初めに戻る。M40 `restore_failed_recovered` を、分からないにする。M41 `internal` を、分からないにする。M42 `restore_failed_unrecoverable` を、元のままにする。M43 `restore_durability_unknown` を、元のままにする。M44 読めない返事を、元のままにする。M45 元のままで終わった後、右の面を戻さない。M46 USB メモリの物でも、差さっているかを言わない。
- 戻した後: M47 前の結果を消せなくても、戻す。M48 結果の形が違うと、読み直さない。M49 読み直さない。M50 成功で、窓の止めを解く。M51 前の結果を捨てない。M52 読み直した後に、この画面を開かない。M53 印でなく、一覧の物で「とりました」と言う。M54 とった後も、前の理由を出す。M55 とったかを読めないと、理由も出さない。M56 とれないと「閉じる」を出さない。M57 閉じても、結果を消さない。M58 廃番だったことを出さない。M59 廃番でない物にも、廃番と出す。M60 番号の無い商品に「undefined」と出す。M61 戻す前の物でなく、いちばん新しい物を開く。
- ほか: M62「今すぐバックアップ」の後、一覧を読み直さない。M63 分からないときの窓が、Esc で閉じる。
- 一覧と確かめの続き: M64 どちらかの一覧を待たずに、行を出す。M65 今の内容を待たずに、関係の無い時刻を最後の記録に出す。M66 このパソコンの一覧が 0 件だと、読み終えたと見ない。M67 商品が無いとき、確かめた物でなく、同じ名のパソコンの物を戻す。M68 読めないと分かっても、済んだとしない。M69 新しい版の物でも、次の置き場へ進む。
- 戻した後の続き: M70「とりました」に変わっても、読み直さない。M72「戻す前の内容に戻す」で、同じ名をまとめた行を開く。M73 このパソコンに無くても、同じ名の物を開く。M74 番号を作れない失敗を受けない。M75 入り直しても、全部の行のまま。
- 上の 2 つの続き: M76 商品が無いときだけ、USB メモリの一覧を待たない。M77 商品が無いとき、USB メモリの物が戻せないと、このパソコンの物へ進む。M78 一覧を読めないと、自動でとれていない理由を隠す。M79 行を選んだ後も、印を見る。M80 行を選ぶ前に見始めた返事を、選んだ後に使う。M81 戻す要求を送った後だけ、印を見る。M82 とれたときに、2 回読み直す。M83 結果を閉じると、印を見ない。M84 戻す前の物がこわれていると、同じ名の USB メモリの物を開く。M85 残さずに戻すと、前の結果の物を「戻す前の内容」にする。M86 同じく、今戻した物を「戻す前の内容」にする。M87 とれたときの読み直しで、「戻せませんでした」を消す。M88「やめる」の後も、行を選んだままにするか、印を見直さない。

状態の移り変わり（段の順に見た）:

| 段 | 見る物 | どこで |
|---|---|---|
| 入口と出口 | 左の目次、読み直した後。行、「もっと前に戻す」、「戻す前の内容に戻す」、「今すぐバックアップ」、「アプリを閉じる」 | T9〜T15 |
| 値の形 | 0 件、1 件、両方に在る名、片方だけこわれている、同じ分、年をまたぐ、今より先、今より先の物だけ、両方とも戻せて中身が違う、新しい版、読めない、商品が 0、起動の時の空の物だけ、番号の無い消えた商品、廃番 | T9・T10・T15 |
| 印の寿命 | 裏側の印（戻す・とる・とれない・開き直す・もう一度戻す・戻せない）、確かめた結果（選び直す・読み直す・出て戻る）、戻した結果（閉じるまで。次に戻すと捨てる。捨てられない）、番号（窓を読み直した後、時計を直した後） | T1・T2・T10・T11・T14・T15 |
| 順番と割り込み | 2 度押し、一覧と確かめの返事が前後する、読み直す間に選ぶ、残せずにやめてもう一度、残さずに戻す、元のままでもう一度、続けてもう一度戻す、要求の送り直し、戻した直後に閉じる、読み直しが遅れる、3 つの読取りの 1 つだけが遅い・読めない、行を選んだ後・やめた後・戻す間・結果を閉じた後に 1 本とれる | T2・T4・T9〜T15 |
| まわり | 取引先の書込み（AC5）、読み直した後の商品と取引先、裏側の時計、USB メモリの掃除、起動で止まる形 | T2・T6・T8・T15、L3-1 |
| 見た目と手 | 長い名の消えた商品、窓、焦点（段が替わったら題へ） | T12、AC8、L3-4 |

戻す間の × は、今ある、復元の途中で止める試験（`mnt/restore.rs`）と起動の片付けの試験が見る。

下絵との比べから外す操作の行き先: 戻す前の物が選べることは T15、自分でとった物が一覧に出ることは T11、確かめと「やめる」は T10・T12、戻した後の数と、消えた記録の入れ直しは関門 22、消えた商品の入れ直しは次の PR、売上の受け取り直しは L8。

今在る試験で、期待を替える物:

| 試験 | 前 → 後 | 理由 |
|---|---|---|
| `load.test.ts` の「D-200: つないでいない画面は…」 | 「まだ使えません」の画面を 1 つ減らし、バックアップの画面のボタンと、開いたときに呼ぶ読取りの command 4 つを足す | バックアップを開ける |
| `port.test.ts` の command の試験と CSS の試験 | `backup.ts` と、足した CSS の行を足す | 呼ぶ file と、窓の見た目が増える |
| `settings_cmd.rs` の 3 か所 | 「控え」→「バックアップ」 | S6 |

### 試しの結果

画面の側だけを、取引先の試しの code（52 の今の形）の上に作って確かめた（製品の code にはしない。差分は repo の外）。

- T9〜T15 が通り、M15〜M88 は、どれも `restore.test.ts` が落ちた。審査の反例のうち、直すと決めた画面の物は、全部この試験に入れた。
- `quiet` を足した後も、`partner.test.ts` が、1 行も変えずに通った。
- 下絵との比べは、上の「3. 検査」の直しを入れて、`steps`・`check12`・`14`・`16`・`17`・`19`・`21`・`22`・乱数 3 種と、`names`・`parts`、CSS の試験が通った。残りは流していない。

## L3

開発用の Windows で、合成の DB と、試し専用の USB メモリ 1 本を使い、`npm run tauri dev` で L3-1〜L3-4 を続ける。店の PC では流さない。手順書と、次の用意をする script（repo の外）は、Coordinator が渡す。

- 始める前に、[予行演習の準備と片付け](../msi-distribution-runbook.md#確かめる項目) の「始める前に」のとおり、アプリを全部止め、開発用のデータの folder 2 つを別の名へ退避して、名を控える。終わったら、同じ所の「終わった後」のとおりに戻す。消さない。
- 商品の在る合成の DB を置く。この DB も、下のバックアップの中も、`backup_enabled` は 0 にする（自動の 1 本が、操作の途中に入らないようにするため。戻した後の 1 本は、0 でもとる）。USB メモリには、目印と、このパソコンに無い 1 か月前のバックアップを 1 本置く。その中にも商品が在り、その中にだけ、取引先「見本USB問屋」が在る。USB メモリを差してから始め、終わりまで差したままにする。パソコンの側の記録（71 §71.11.1）も置き、時計がこの USB メモリへ写す形にする。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 戻す | 「バックアップ」で「今すぐバックアップ」を押す。「取引先」の「問屋」で `見本問屋` を足す。「バックアップ」に戻り、いちばん新しい行、「この時点に戻す」、「（日と時刻）に戻す」の順に押す | 「戻しています」の間も、窓が「応答なし」にならない。画面が開き直り、「…に戻しました」と出る。1 分ほどで「新しいバックアップ」が「とりました」になる。「取引先」に「見本問屋」が無い |
| L3-2 もっと前 | 「バックアップ」で「閉じる」、「もっと前に戻す」の順に押す。「USBメモリ」とだけ書いてある、1 か月前の行を押し、「この時点に戻す」、「（日と時刻）に戻す」と進む | 行を押すと、商品の数と最後の記録が、今と戻した後で並ぶ。戻した後、「取引先」の「問屋」に「見本USB問屋」が在る |
| L3-3 新しいパソコンの形 | 「バックアップ」に戻り、「とりました」を見てから「もっと前に戻す」を押す。いちばん上の行が「このパソコン・USBメモリ」になるまで、少し待っては「USBメモリをもう一度見る」を押す。アプリを閉じ、script で、今のデータの folder 2 つを別の名へ移す。アプリを開き、「バックアップ」を開く。いちばん上の行、「この時点に戻す」、「（日と時刻）に戻す」の順に押す | 初めから全部の行が出て、いちばん上に「USBメモリ」の行が在る。押すと、商品の数の「今」が 0、「戻した後」が 0 でない。戻した後、1 分ほどで「とりました」になり、「取引先」の「問屋」に「見本USB問屋」が在る |
| L3-4 言葉 | L3-1 で、確かめの面と、戻した後の面を読む | 何が消えて、次に何をすればよいかが、読み返さずに分かる |

## Recovery

- merge の後に code の誤りが見つかったら、`git revert` で戻す。DB の形も、バックアップの名の形も変えない。印の設定 1 行は残るが、前の版は読まないので害は無い。
- `git revert` で戻るのは code だけ。店の人が戻して消えた記録は、戻す前にとったバックアップからだけ戻せる。
- 戻す途中の失敗は、71 §71.7 のまま、元の DB へ戻るか、次の起動の片付けで決まる。片付けられなければ、アプリはデータを守るために起動を止め、次にすることを出す（MNT-01-D5）。
- 戻す時点を間違えたら、結果の面の「戻す前の内容に戻す」か、「もっと前に戻す」の一覧から、戻す前の物を選ぶ。戻せるのは、その物が残っている間だけ。「残さずに戻す」を選んだときは戻せない。

## Data Safety

- 使うのは合成の DB とバックアップだけ。店の DB・バックアップ・USB メモリ・log を開かず、commit しない。
- 試験は一時の folder の中だけで動かし、開発用のデータの folder に触れない。
- L3 では、開発用の PC の、アプリのデータの folder 2 つを、消さずに別の名へ移す。移した名を控え、終わったら戻す。USB メモリは試し専用にし、店の物を使わない。
