# Plan Packet: 旧レジの SD を避ける守りを外す

店に届く物: 前のレジの SD の写しがパソコンか USB メモリに残っていても、バックアップが止まらず、USB メモリのバックアップも一覧に出る。画面・押す物・問いは増えない。

## Workflow State

- Risk: R4
- Plan Commit: 052b8d49f785db721ca6136e69900bec830d9db9
- Amendments: none

## Risk

Risk: R4

Reason: 守りで止まっていた所でも、古いバックアップの自動の掃除が動くようになるため（[project-profile](../project-profile.md) の R4 の例の「automatic backup deletion」）。消す物の決まり（名・日数・本数）と、復元の code は変えない。

## Goal

Goal Invariant:

### 最小完了条件

- 旧レジの SD の folder が在るかどうかが、バックアップをとる・消す・USB メモリへ写す・USB メモリの一覧に出す、のどれにも効かない。
- それ以外の動きは、今と同じ。

### 失敗定義

- 保存先を確かめられないのに書くか、消す。確かめた後に drive が入れ替わり、別の drive に書くか、別の drive の物を消す。
- USB メモリへの写し・一覧・復元が、今と違う動きをする。
- 無いボタン（「保存先を選ぶ」）を押すよう案内する文が残る。

### 非目的

- USB メモリを写す先に決める画面（[backlog](../backlog.md#offsite-screen)）。保存先を変える所（D-221）。
- まだ画面から呼ばない、USB メモリの 4 つの command（用意・状態・作り直し・やめる）を消すこと。USB メモリの画面が使う。
- 文に残る「控え」を「バックアップ」に直すこと（TD-1926）。USB メモリの画面が直す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `ba276e28`。

### 1. 何を残し、何を消すか

画面が書く設定は、とる時刻だけ（`src/ui/data/backup.ts` の `askTime`）。`backup_path` の初めの値は空（`schema_v_base.rs`）で、保存先はいつも、アプリのデータの folder の `backups` になる。USB メモリを用意する command も、画面はまだ呼ばない。

| 起きる操作の列 | 今の画面から起きるか | 今の守り | 決め |
|---|---|---|---|
| パソコンの `C:\` の直下に、前のレジの SD の写しが在る | 起きる | とらない・消さない（パソコンの一覧には、今も出る） | **消す**。守りが害になる側。止まっていた掃除も、決まりどおりに動き出す |
| USB メモリの直下に、前のレジの SD の写しが在る | 起きる | 一覧に出さない。用意してあっても、写さない・消さない | **消す**。同じ |
| 前のレジの SD を差したまま、アプリを使う | 起きる | 一覧に出さない・写さない | **消す**。目印が無いので、守りが無くても出さず、書かない |
| 保存先に、USB メモリの `InventoryBackup` を選ぶ | 起きない（選ぶ所が無い） | `check_backup_dir_choice` | **消す** |
| 保存先が `InventoryBackup` と同じ folder のまま、USB メモリを用意する | 起きない（どちらの操作も無い） | 用意の判定（`BackupDirIsMediumFolder`） | 残す |
| 同じ folder のまま、時計が 60 秒ごとに確かめる | 新しい店では起きない。時計は今も動くので、前の開発の版で両方を決めたパソコンなら起きる | 確認の判定（同じ） | 残す |
| バックアップをとる間に、drive が入れ替わる | 保存先がパソコンの中なので、ほぼ起きない。USB メモリへの写しでは起きる | 書く先の固定（`pin_to_volume`） | 残す。USB メモリと同じ関数 |
| 保存先を確かめられない（ふつうでない drive） | ほぼ起きない | 書かない。「選び直してください」と言う | 書かないことは残し、**文だけ消す**。空きが足りないときと同じ、ふつうの失敗になる |

用意と確認の判定は、今の店では起きないが残す。無いと、写せていないのに「写すものが無い」と答え、黙ったままになる。USB メモリの画面か、保存先を変える所（Google ドライブに今の folder を入れられないとき。D-221 の Revisit）を作れば起きうるので、消しても作り直しになる。訳は [D-242](../decision-log.md) に置いた。

### 2. 触る file

| file（`src-tauri/src/` から） | すること |
|---|---|
| `io/mod.rs` | `REGISTER_SD_FOLDER` を消す |
| `mnt/backup.rs` | `BackupDirError`・`register_sd_folder_above`・`pin_backup_dir` を消す。`create_backup_with` と `cleanup_old_backups` は `pin_to_volume` を直に呼び、失敗なら今と同じく、書かずに `DbError::QueryFailed`、消さずに `io::Error` を返す。どちらの文にも OS の理由を入れる（診断ログに残すため）。`PinnedPath` も消し、`pin_to_volume` は実体の `PathBuf` を返す（`normalized` を読む製品の code が無くなる）。固定のしかたは変えない |
| `mnt/offsite.rs` | `RegisterSd`（2 つの型と `kind()`）・`register_sd_folder`・`is_register_sd` と、用意の手順 3・`find_media` の判定を消す。`check_backup_dir_choice`・`choice_with` を消す。`is_backup_dir` の判定は変えない |
| `cmd/settings_cmd.rs` | `check_backup_dir_choice`・`BackupDirChoiceRequest`・`EMPTY_BACKUP_DIR_CHOICE`・`backup_dir_error` と、`offsite_error` の `RegisterSd` を消す。`create_backup_at` は `create_backup` の失敗を `BACKUP_FAILED` に、`run_auto_backup` は `check_auto_backup` の失敗を `AUTO_BACKUP_FAILED` にするだけにする。`BACKUP_DIR_IS_MEDIUM_FOLDER` は 43 の新しい文にする |
| `lib.rs` | command の登録 2 か所から外す |
| `src/lib/bindings.ts`（repo の root から） | 生成し直す |
| 上の file の試験 | 下の表と Test Plan |
| `docs/backlog.md`・`docs/function-design/90-traceability.md` | 「控えの保存先が旧レジの SD かを確かめる守りを外す」の項を消す。90 は生成し直す |

71・43・ADR・D-242（D-114 と D-130 の印も）・`docs/FUNCTION_DESIGN.md` の一覧・backlog の「自動 backup の確認の失敗で原因を名指す」は、この計画と一緒に直した。backlog の「保存先の drive が見えないときに差し直しを名指す」は、保存先を選べず、直す先の文も無くなるので消した。code の comment にある節と決定の番号も、消えた物（§43.8.8、§71.11.5c）を指さないように直す。用意の手順は、前の 3 が消えて 3a が 3 になった。

### 3. 消す試験（1 つ）と、替える試験（12）

| 今の試験 | すること | 無くなる決まり |
|---|---|---|
| `test_create_backup_req901_d10_refuses_register_sd_root` | 材料はそのまま、期待を逆にして T11 にする | 71 の MNT-01-D10 の「レジの SD の上に書かない」 |
| `test_offsite_req901_d10_prepare_and_copy_refuse_register_sd_root` | 同じく T12 にする | 同じ。§71.11.2 の手順 3、§71.11.3 |
| `test_check_backup_dir_choice_req901_d11_refuses_only_medium_folder` | 消す。中の folder と媒体の root を止めないことは、T5 の用意の試験が見る | 71 §71.11.5c、43 §43.8.8、D-130 の (2) |
| `test_auto_backup_timer_req901_d16_failure_names_the_folder_cause` | 期待の文だけを `AUTO_BACKUP_FAILED` に替える | 43 §43.7 の「保存先が原因なら §43.6 の表の文」 |
| `test_pin_backup_dir_req901_d10_follows_links_to_actual_folder` | (2)・(3) を消し、(1) を残して T4 の名にする | MNT-01-D10 の SD の判定 |
| `test_create_backup_req901_d10_unpinnable_writes_nothing_and_names_cause` | SD の部分を消し、文の期待を替えて T1 の名にする | 43 §43.6 の表 |
| `test_create_backup_req901_d10_writes_only_to_pinned_volume`・`test_cleanup_old_backups_req901_d10_deletes_only_on_pinned_volume` | 入れ替わる先を、SD でなく、ただの別の folder にする | 無し |
| `test_pin_to_volume_req901_d10_normalizes_before_pinning`・`test_create_backup_req901_metadata_error_propagates_without_success_log` | `PathBuf` を受ける形に替える。前のほうは `normalized` の比べを外す（実体の path の比べは残る） | 無し |
| `test_reset_offsite_cmd_req901_creates_backup_before_reset` | 作成を失敗させる材料を、SD でなく、保存先の名で置いた file に替える | 無し |
| `test_offsite_cmd_req901_maps_errors_to_fixed_kinds`・`test_inspect_backup_cmd_req901_runs_off_main_thread` | 消えた値と command を外し、文を替える | 43 §43.8.8、`RegisterSd` の行 |

## Acceptance Criteria

Rust の command は `src-tauri/` で、頭に `cargo slot` を付けて流す。

- AC1: `test --lib` と、repo の root の `npm test` が exit 0。Test Plan の T1〜T12 を含む。
- AC2: N1〜N15 を 1 つずつ製品の code に入れると、`cargo slot test --lib` で名指しの試験が検査の文で `FAILED` になり、戻すと `ok` になる。落ちた文を記録する。メモリの上限や強制終了で落ちた物は数えない。
- AC3: repo の root で、次の 2 つが何も出さず、`rg` が exit 1 になる。起点の版では、どちらも当たる。
  - 消した名と文: `rg -in 'register_sd_folder|is_register_sd|RegisterSd|"register_sd"|check_?backup_?dir_?choice|BackupDirChoice|BackupDirError|pin_backup_dir|PinnedPath|保存先を選ぶ|folder を選び直|43\.8\.8|71\.11\.5c' src src-tauri/src`
  - 製品の code に残る旧レジの folder の名（T11・T12 は合成の folder に使うので、試験の前までを見る）: `for f in $(rg --files src-tauri/src -g '*.rs'); do sed '/^mod tests {/,$d' "$f"; done | rg -i 'sr500|casio|レジの SD'`
- AC4: `git diff --name-only <起点> HEAD -- src src-tauri` が、Scope の 2 の 6 file だけ（`restore.rs`・`removable_drive.rs`・画面・依存は変わらない）。main を取り込んだら、起点はその main の SHA にする。
- AC5: `fmt --check`、`clippy --all-targets --all-features -- -D warnings`、`check --release`、`run --bin generate_traceability -- --check`、repo の root の `npm run typecheck`・`npm run build`・`bash scripts/check-command-drift.sh`・`bash scripts/doc-consistency-check.sh` が exit 0。bindings を生成し直しても差が出ない。

## Design Readiness

- 引用する設計正本: [71](../function-design/71-mnt-backup.md) §71.4・§71.5・§71.11.1〜§71.11.4・§71.11.7 と MNT-01-D10・D11、[43](../function-design/43-cmd-settings-log.md) §43.6・§43.7・§43.8.2〜§43.8.7・§43.11、[51](../function-design/51-ui-restore.md) の UI-RST-D6、D-114・D-130・D-201・D-221。
- 設計成果物: updated in this PR。計画にだけ在る判断は無い。
- ADR（D-194）の D-114 の行は、SD の検出を「誤書込みを防ぐ代替か維持を判断する」まで消さないと決めていた。代わりは、保存先を画面から変えられないこと（D-221）と、用意して目印を置き、登録した USB メモリにだけ書くこと（MNT-01-D8）。D-242 に書いた。
- code を読んで確かめたこと（`ba276e28`）:
  - `last_failure` に `register_sd` が書かれることは無い。`RegisterSd` を返すのは用意だけで、用意の失敗は状態の file に残さない。だから、値を消しても前の記録は読める。
  - `src/ui` は `OffsiteFailureKind` も、消す command も使っていない。
  - `restore.rs` は、消す関数をどれも呼ばない。
- 前提: 旧レジは、アプリからもう使わない（TD-1755、D-201）。アプリは、SD から売上を取り込まず、用意していない媒体に自動で書かない。
- 外の前提: 無い。Windows だけの code（`final_path`、drive の列挙）は変えない。
- 絶対保証の抜け道: 「SD に書く道が無い」は、今の画面からの話。DB の `backup_path` を直に書き換えた場合は含まない（D-242 の Guarantee range）。
- owner に聞く物: 無い。旧レジの物を待たずに消すこと（TD-1755）も、保存先を見せるだけにすること（D-221、TD-1976 の 12）も決まっている。
- 判定: ready。

### 始められる時と、並行の計画と当たる file

計画の審査が終わって固定すれば、すぐ始められる。待っていた #466 は main に入った。USB メモリの画面は、この PR を待つ。

| 当たる相手 | file | 解き方 |
|---|---|---|
| #467（`feat/square-item-sync`） | `io/mod.rs`（別の行を足す）、ADR | 後に入る側が main を取り込む |
| 消えた商品（`feat/lost-products`） | 43・71・ADR の別の節 | 文だけ |
| 時計の 2 本目（`docs/square-clock-2-plan`）、CSV の取り消し（`docs/csv-undo-plan`） | 71・ADR（CSV は 43 も）の別の節 | 文だけ |
| 仕入れ（`docs/receiving-rest-plan` の作業場所）、商品のボタン（`feat/product-buttons`）、`docs/undo-confirm-plan` | `lib.rs` の登録の列、`bindings.ts` | 後に入る側が `bindings.ts` を生成し直す |
| #465 ほか | `backlog.md`・`decision-log.md` | 入れる時に解く |

`mnt/backup.rs`・`mnt/offsite.rs`・`cmd/settings_cmd.rs` を変えている、まだ main に無い branch は見つけていない（2026-12-27、commit ずみの版だけ）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D10（SD の判定を消し、固定を残す） | 71 §71.4・§71.5 | `backup.rs` | T1〜T4・T11、AC3 | 非対象（画面に出ない） |
| MNT-01-D11（用意と確認に残す） | 71 §71.11.2 手順 3c、§71.11.4 手順 3 | `offsite.rs`。判定は変えない | T5 | 非対象（用意する画面が無い） |
| 保存先の選択の確かめ（消す） | 71 §71.11.5c、43 §43.8.8 | `offsite.rs`・`settings_cmd.rs`・`lib.rs`・`bindings.ts` | AC3、`check-command-drift.sh` | 非対象 |
| 43 §43.6・§43.7・§43.8.6 の文 | 43 | `settings_cmd.rs` | T1・T7・T8 | 非対象 |
| 43 §43.8.2〜§43.8.7 のエラーの表 | 43 | `settings_cmd.rs` | T6 | 非対象 |
| `OffsiteFailureKind`・`OffsiteError` の値 | 71 §71.11.1 | `offsite.rs`・`bindings.ts` | T5・T6 | 非対象 |
| MNT-01-D8・D12・D18（写し・一覧） | 71 §71.11 | 用意と `find_media` から SD の判定を外すだけ | T9・T12 | 非対象 |
| MNT-01-D3・D16・D17（日数・時計・戻した後の 1 本） | 71 §71.8 | 変えない | T3・T7 と、今ある `test_check_auto_backup_req901_*`・`test_auto_backup_timer_req901_d16_*` | 非対象 |
| 復元（MNT-01-D1〜D6・D19、UI-RST-D1〜D6） | 71 §71.7、51 | 変えない | T10 | 非対象 |
| D-114・D-130・D-201・D-221、ADR の D-114 の行 | decision-log、ADR | D-242 | 非対象 | 非対象 |

除外: MNT-03-D26（更新の前の 1 本）は `create_backup` を呼ぶだけで、保存先を確かめられないときの失敗の型も変わらない（今ある `test_startup_req903_d26_*`）。

## Test Plan

T10 の画面の試験のほかは Rust（合成の DB と一時の folder）。「今ある」は、名も期待も変えない。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-01-D10、43 §43.6 | 確かめられない保存先に書くか、消す。無いボタンを案内する | unit | T1 `test_create_backup_req901_d10_unpinnable_writes_nothing`（名を替える。作成も掃除も失敗し、folder の中が前後で同じ。画面へは `internal` と `BACKUP_FAILED` の文） | N1: 作成が、固定に失敗したら元の path で続ける。N2: 掃除が同じことをする |
| MNT-01-D10 | 固定の後に入れ替わった先へ書く | unit | T2 `test_create_backup_req901_d10_writes_only_to_pinned_volume` | N3: 作成が、固定した path でなく `backup_dir` を使う |
| MNT-01-D10 | 入れ替わった先の物を消す | unit | T3 `test_cleanup_old_backups_req901_d10_deletes_only_on_pinned_volume` | N4: 掃除が、固定した path でなく `backup_dir` を読む |
| MNT-01-D10 | link や `..` を含む保存先で、とれなくなる | unit | T4 `test_create_backup_req901_d10_follows_links_to_actual_folder`（名を替える）、`test_pin_to_volume_req901_d10_normalizes_before_pinning` | N5: `pin_to_volume` が正規化を飛ばす（後のほうが落ちる） |
| MNT-01-D11 | 写せていないのに、写したと見せる | unit | T5 今ある `test_prepare_offsite_req901_d11_backup_dir_same_folder_is_refused`・`test_check_offsite_req901_d11_backup_dir_same_folder_writes_nothing` | N6: 用意の判定も一緒に消す。N7: 確認の判定も一緒に消す |
| 43 §43.8.2〜§43.8.7 | 無いボタンを案内する | unit | T6 `test_offsite_cmd_req901_maps_errors_to_fixed_kinds` | N8: `BACKUP_DIR_IS_MEDIUM_FOLDER` を前の文のままにする |
| 43 §43.7 | 自動でとれない理由が、前の文か、内側の英字になる | unit | T7 `test_auto_backup_timer_req901_d16_failure_names_the_folder_cause`、今ある `test_auto_backup_timer_req901_d16_medium_copy_runs_after_local_failure` | N9: `AUTO_BACKUP_FAILED` でなく、失敗の中身を文にする。N15: 固定の失敗のときだけ、前の文を返す（初めのほうだけが落ちる） |
| 43 §43.8.6 | とれていないのに、USB メモリの記録を作り直す | unit | T8 `test_reset_offsite_cmd_req901_creates_backup_before_reset` | N10: 作成の失敗を捨てて続ける |
| MNT-01-D8・D18 | USB メモリへの写しと一覧が変わる | unit | T9 今ある `test_check_offsite_req901_d8_*`・`test_prepare_offsite_req901_d8_*`・`test_list_medium_backups_req901_d18_needs_no_state_and_writes_nothing` | `find_media` から、link か目印の判定まで消す |
| 復元 | 戻す動きが変わる | unit・integration | T10 今ある `test_restore_backup_req901_*`・`test_restore_req901_d8_does_not_touch_offsite_state`、`src/ui/check/restore.test.ts` | 復元の code か、画面が読む command を変える |
| MNT-01-D10・D3 | 旧レジの SD の写しが在ると、とれないか、古い物が残り続ける | unit | T11 `test_create_backup_req901_d10_old_register_folder_changes_nothing`（保存先の祖先に合成の SD の folder を置く。1 本とれ、30 日の掃除で 31 日前の物だけが消え、30 日前の物と SD の folder の中は残る） | N11: 作成の守りを戻す。N12: 掃除の守りを戻す |
| MNT-01-D8・D18 | 旧レジの SD の写しが在る USB メモリに、写らないか、一覧に出ない | unit | T12 `test_offsite_req901_d8_old_register_folder_changes_nothing`（媒体の root に合成の SD の folder を置く。用意と写しができ、次の 1 本も写り、2 本とも一覧に出る。SD の folder の中は変わらない） | N13: 用意の守りを戻す。N14: `find_media` の守りを戻す |

L3 は置かない。画面の形も、ふだん出る文も変わらず、Windows だけの code も変えない。

## Recovery

- merge の後に誤りが見つかったら、`git revert` で戻す。表・設定・状態の file の形は変えないので、前の版もそのまま読める。
- 戻しても、掃除に消された世代は戻らない。消えるのは、守りで止まっていた所に在った、パソコンの 30 日を超えた物と、USB メモリの新しい 30 本より古い物だけ。どちらも、確かめた新しい 1 本ができた後にだけ消す。
- 店に入れる前なので、店のバックアップはまだ 1 つも無い。

## Data Safety

- 試験は、合成の DB と、一時の folder に作った合成の SD の folder だけを使う。本物のデータの folder・USB メモリ・SD は開かず、commit しない。
