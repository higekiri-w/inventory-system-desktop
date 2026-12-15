# 直した CSV の準備し直しで、写しの店内コードが空になる件（関門 21 の④、TD-1307）

## Workflow State

- Risk: R4
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R4

移行を足し、復元が引き継ぐ採番表の一組の中身を変えるので、R4 にする（`docs/DEV_WORKFLOW.md` の Risk Tiers の「破壊的なデータの lifecycle、backup の復元」）。理由は二つある。まず、v24 の移行で、予約の表（`instore_code_reservations`）の CSV の 2 列を新しい表へ移してから外す。既存の予約の記録の形を変えるので、22 §31 の「移行や復元で既存記録を作り直す必要が生じたら別途 R4 を判断する」に当たる。次に、復元は採番表を一組で引き継ぐ（71 §71.7 手順 6a の 5）。新しい表をその一組に入れ、今の採番表を採るときも、控えにある新しい表の行を残す。だから、復元が戻す中身が変わる。

移行があるので、packet なしの道は使えない（`scripts/pr-gate.py` の `MIGRATION`）。Final Review は R3 でも 2 本だ。R4 にすると、加えて `r4` の明示の承認と、Final Review の Double Audit が要る。復元に触れずに R3 で済ませる案（Design Readiness の案 3）は、控えの後に準備した訂正版が、戻した後にまた空になる道を残すので採らない。

## Goal

この packet の「準備の対応」（以下「対応」）は、CSV の内容（内容hash の全桁）と元行から、その行の準備が使った予約への結び付きを指す。

Goal Invariant:

### 最小完了条件

同じ PC で、確定の前にも準備していた訂正版の CSV を、写しを確定した後に準備し直すと、前と同じ番号の入った同じ写しが返る。確定の後に初めて準備した訂正版では、番号のある既存品の店内コードの欄を、今までどおり空のままにする。控えを戻した後も、戻す前に準備した訂正版で同じ結果になる。控えを続けて戻しても、後の控えにある対応は残る。

### 失敗定義

次のどれかが起きたら失敗とする。

- 番号の入っていた写しを準備し直すと、欄が空になる。
- 確定の後に初めて準備した訂正版の写しに、今の番号が入る（2 つの場合を取り違える）。
- すでに番号がある品に、店内コードの欄が空の写しを上書きしたら、その品の番号か採番表が上書きの前と変わる。新しい品の取込みで、写しの番号を商品と予約に保存するのは正常だ（AC1 が確かめる）。
- 移行か復元で、予約か対応を落とす。対応が別の予約を指す。または、途中で止まって半端な表が残る。

### 非目的

- 商品コードが空の要採番の行は、CSV を直して準備すると、別の番号を取りうる。これは今の設計の限界で、変えない（30 §4.8 の最後の段落、60 UI-01c-D20 の「CSVの内容を直すとき」）。
- この版を入れる前に、確定の前に準備した訂正版の対応は回復しない。DB に残っていないからだ。ただし、店で使っている DB はまだ無い（`docs/Plans.md` の「導入の前の関門」のとおり、導入の前）。
- 今の採番表を採らない復元（今の表を読めないか、今の表では控えの予約か次の番号を保てない。71 §71.7 手順 6a の 5）では、今の DB だけにある対応は引き継がない。選んだ控えにもその訂正版の対応が無ければ、戻した後に準備し直しても欄は空になる。
- 画面・文言・Tauri command の wire は変えない。
- 写しのファイル名の先頭 8 桁で前の写しを探す形にはしない。
- 実機での確かめは④で行う。初期投入の手順書の「準備用の DB で再準備しない」決まり（`docs/initial-load-runbook.md` の流れ 1）も変えない。

## Scope

起点は main の 1126f6e1（起票は e7088a90。#392 の merge の後に取り込んだ）。Rust の相対パスは `src-tauri/src/` 基準。

- S1 移行（22 の新しい §32、MNT-03-D31）。`db/schema_v24.rs` を足し、`db/migration.rs` と `db/mod.rs` に登録する。版は、今の最新の 23 の次にする（`rg -n "version: 2[0-9]," src-tauri/src/db/migration.rs` の出力は 150・155・160・165 行で、版 20〜23）。並走する lane が先に 24 を使ったら、後に merge する側が次の空き番を取る。移行は 1 つの TX で、次の順に行う（形は 22 §30 の v21 と同じ）。
  1. 予約の表から、`csv_content_hash`・`csv_line_no` のどちらかが埋まっている行の（内容hash の全桁、元行、店内コード）の組を読む。片方の列だけが NULL の行があれば、黙って捨てずに移行を止める。
  2. 新しい表 `instore_code_csv_lines` を作る。列は、内容hash の全桁・元行・使った予約の店内コードで、主キーは内容hash と元行。店内コードは `instore_code_reservations(instore_code)` を外部キーで指す。
  3. 1 で読んだ組を、新しい表へ写す。
  4. 予約の表から、その 2 列を外す（`ALTER TABLE … DROP COLUMN`）。
  5. 次の 3 つを確かめる。新しい表の全行が、1 で読んだ組の集合と同じこと（予約先の店内コードまで比べる）。予約の残りの列が、全行で前と同じこと。`PRAGMA foreign_key_check` が 0 行であること。

  どの段で止まっても全体を戻し、版を進めない。手順 4 の DROP COLUMN は、外部キーが有効な TX の中で通る。計画の review round 1（b727d922）の 2 本の実測が、同梱の SQLite 3.45.0（`src-tauri/Cargo.lock` の `libsqlite3-sys` 0.28.0、その crate の `sqlite3/sqlite3.h` の `SQLITE_VERSION`）で、それぞれ確かめた（probe の code は repo に無い。v24 の実物は、AC3 の試験が確かめる）。
  - Opus の実測（隔離した crate、`rusqlite` 0.31.0 の bundled）。v21 と同じ予約の表を作り、`foreign_keys=ON` で BEGIN → 外部キー付きの新しい表を作る → `INSERT … SELECT` → DROP COLUMN を 2 回、の順に流した。全部 Ok で、`foreign_key_check` は 0 行。ROLLBACK で 2 列も新しい表も元に戻った。
  - Codex の実測（lane の隔離コピーの `migration::migrate` で作った v23、同梱の SQLite、`foreign_keys=1`）。予約 3 行のうち CSV の列のある 2 行を移して 2 列を外し、開き直すと、予約 3 行・対応 2 行・外部キーの違反 0 件。予約先だけを入れ替えてから巻き戻すと、元の schema と予約の全行に戻った。外す 2 列を使う索引・trigger・view・ほかの表からの参照は 0 件（予約の表の索引は主キー 1 と UNIQUE 2）。
- S2 採番表の読み書き（`db/instore_code_repo.rs`）。`insert_reservation` は CSV の引数を外す。呼び出しは 6 か所ある（`rg -n "insert_reservation\(" src-tauri/src` で、定義を除くと、本番が `biz/instore_code.rs` に 3、試験が同じ file に 2 と `biz/product_service.rs` に 1）。準備の対応を 1 行足す関数を置く。`list_reservations_by_csv_hash` は新しい表から引く（呼び出し側の形は変えない）。`AllocationTables` に対応の行を持たせ、`read_allocation` と `replace_allocation` で予約と一緒に読み書きする。外部キーがあるので、消すときは対応を先に、足すときは予約の後にする。`covers` の比べ方（予約の先頭の 4 列）は変えない。対応は割当ではないので比べない（今の CSV の 2 列と同じ扱い）。ただし、`covers` の comment の「CSV の出所・作成日時は割当ではない」は、2 列を外すと合わなくなるので、作成日時だけを言う形に直す。
- S3 準備（`biz/instore_code.rs` の `issue`、`biz/instore_csv.rs`）。準備から呼ぶ `issue` は、CSV の引数があれば、（内容hash、元行）から使った予約への対応を、同じ TX に 1 行書く。書く所は 1 か所にする。`issue` には、キーの予約を使い直す道と、新しく発番する道がある。道ごとに書くと、片方で書き忘れても気付けない。そこで、2 つの道の結果が 1 つの予約にそろった後で書く。30 §4.8 の①は、新しい表から読む。①で埋めた行には `issue` を呼ばないので、同じ（内容hash、元行）に 2 行目は書かない。もし書けば主キーで止まり、準備全体が戻る。フォームの登録（CSV の引数なし）は変えない。
- S4 復元（`mnt/restore.rs` の `carry_instore_record`、71 §71.7 の手順 6a の 5）。今の採番表を採らないときは、控えの採番表が対応ごと残る。今の採番表を採るときは、今の側の対応に、控えにある対応を足してから `replace_allocation` へ渡す。足すのは、採った予約の表に同じ店内コードの予約がある対応だけだ。同じ（内容hash、元行）が今の側にもあれば、今の側を残し、控えの側は足さない（理由は Design Readiness）。足し方の規則は、`AllocationTables` の関数として `covers` の隣に置く（表の中の行は `db/instore_code_repo.rs` の外から見えない）。呼ぶのは `carry_instore_record` の、採ると決めた所の 1 か所だ。`replace_allocation` は、渡された表に置き換えるだけのままにする。復元の試験は `mnt/restore.rs` の試験に置く（② の PR #391 が触る `biz/plu_export_service.rs` を避ける）。
- S5 試験。下の Test Plan の行を足す。`biz/instore_csv.rs` の `test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers` からは、`shortcut:` の comment（TD-1307 を指す 2 行）を外す。あわせて、確定の後に初めて準備した訂正版をもう一度準備しても空のままで、その内容の対応が 0 行であることの確かめを足す。`test_csv_prepare_req104_readback_mismatch_names_line_and_column_without_reserving` には、`read_allocation` の結果が準備の前と同じであることの比較を足す（今は一覧・予約の数・次の仲間番号だけを比べている）。今の期待は弱めない。
- S6 正本の同期（同じ PR）。
  - 30 §4.8: ①を「この内容（内容hash の全桁）の元行に、前の準備が使った予約（新しく発番したものも、キーの予約を使い直したものも）の番号を、先に行へ入れる」にする。2 つの場合も書く。確定の前にも準備した訂正版は同じ写しを返し、確定の後に初めて準備した訂正版は割当のある既存品の欄を空にする。決定・理由・採らない案は、子の ID BIZ-01-D13 で置く。
  - master §1「店内コードの予約」と、`docs/DB_DESIGN.md` の表一覧の 1 行目: 新しい表の名前・列・制約と、1 つの予約に対応が何行も付くことを書く。
  - 22 §32（v24、MNT-03-D31）を足す。
  - 71 §71.7 の手順 2a と 6a の 5: 一組で引き継ぐ採番表に、準備の対応を含める。6a の 5 には、S4 の規則と、その理由（控えを続けて戻しても、後の控えにしか無い対応を失わない）を書く。
  - 60 §60.3「準備した画面で取り込む」の 5: 「このPCで元行に予約した番号」を、使い直した予約を含む言い方にする。
  - `docs/function-design/90-traceability.md` を `cd src-tauri && cargo slot run --bin generate_traceability` で作り直す（試験を足すと件数が変わる）。
- S7 片付け（TD-765 の B、同じ PR）。`docs/backlog.md` の `instore-csv-corrected-reprepare` の項目を外す。merge 済みの `docs/plans/2026-12-10-instore-code-products-csv.md` には、その anchor への link が 2 つある（Scope の REQ-104 の行と、L3 の観点の表の TD-1307 の行。`rg -c "instore-csv-corrected-reprepare"` で 2）。どちらもこの packet へ付け替える。変えるのは link だけで、Workflow State の節には触れない（DEV_WORKFLOW の Workflow State 節は、merge 済みの packet の link の直しを許し、Workflow State の節の変更を ERROR にする）。`docs/Plans.md` の関門 21 の行からは、「直した CSV の準備し直しの修正（backlog の…の項目）も④に含め、②と並行して先に直す（owner の決定 2026-12-15、repo 外の回答台帳 TD-1495）。」の 1 文を外す（#392 で入った文で、この lane の merge で済む。外さないと、AC6 が名指す `docs/Plans.md` に anchor が残る）。
- 変えないもの: CMD・DTO・生成 bindings・frontend、30 §4.3 の許す組と `assign`、復元で採番表を採るかどうかの判定（`covers`）、`docs/initial-load-runbook.md`、`docs/Plans.md` の S7 の 1 文の外。
- 並走する lane との重なり（起票の時点で `git diff --name-only` で確かめた）。PR #392 は merge 済みで、取り込んだ（backlog の項目の行は書き換わったが、外すことは変わらない）。PR #391（②）は、今の差分が packet だけで、その packet の Scope が `biz/product_service.rs` を挙げる。この lane がその file で変えるのは、試験の `insert_reservation` の呼び出し 1 行だけだ。#391 は migration を足さない（同じ packet の Risk の節）。

## Acceptance Criteria

次の各項目は、書いた結果がすべてそろえば PASS、それ以外は FAIL。

- AC1（REQ-104、確定の前にも準備した訂正版）。A（同じ元JAN の 2 色 N-1・N-2 は店内コードが空、N-3 は番号あり）を準備し、品名だけ直した B を確定の前に準備する。B の写しを確定すると、3 品の店内コードが写しの番号になり、N-3 の予約が足される（新しい品の取込みは、写しの番号を商品と予約に保存する。30 §4.9 手順 2）。その後に B を準備し直し、続けて A も準備し直す。A・B のどちらも、返る写しの全 byte とファイル名が、最初の写しと同じになる。N-1・N-2 の予約には、A の内容からの対応と B の内容からの対応が、どちらも残る。準備し直しの前後で、一覧の件数、予約の数、次の仲間番号は変わらない。`src-tauri` で `cargo slot test --lib csv_prepare` が通る。
- AC2（REQ-104、確定の後に初めて準備した訂正版）。A の写しを確定してから B を初めて準備すると、N-1・N-2 の欄は空になる。もう一度準備しても空で、B の内容の対応は 0 行。その写しを上書きで取り込んでも、3 品の店内コードと `read_allocation` の結果は、上書きの前と同じ（`test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers`）。
- AC3（REQ-903、移行）。合成の v23 を開くと、版が 24 になる（新しい DB も 24 まで進む）。次の 3 つがそろう。
  - 予約の表の列は `group_no, branch_no, product_code, instore_code, created_at` だけで、全行の残りの列が前と同じ。
  - 対応の表の全行が、列を外す前に読んだ（内容hash の全桁、元行、店内コード）の組の集合と同じ。`PRAGMA foreign_key_check` は 0 行。
  - 失敗の側は 2 つ確かめる。写した後に 2 行の予約先だけを入れ替えた場合と、片方の列だけが NULL の行がある v23 を開いた場合だ。どちらも移行が止まり、版は 23 のままで、`sqlite_master` の全行と全表の全行が前と同じ。
- AC4（REQ-104・REQ-901、復元）。次の 5 つがそろう。
  - 1 回の復元。元JAN だけで登録済みの N-1 と、新しい N-2 の A を準備し、控えを取る。その後に B を準備し、今の採番表を採る復元（`covers` が真）をしてから B を準備し直すと、前の B の写しと同じ番号が入る。
  - 控えを続けて戻す復元。同じ元JAN の 2 色だけの A を準備して古い控えを取り、B を準備・確定して新しい控えを取る（CSV に番号のある新しい品は入れない。確定で予約が増えると、今の採番表を採らない道に入るからだ）。初期の DB に古い控え、新しい控えの順に戻してから B を準備し直すと、前の B の写しと同じ番号が入る。
  - 同じ（内容hash、元行）が、今の側と控えの側で別の予約を指すとき。今の採番表を採る復元の後に、その組は今の側の 1 行だけになる（`read_allocation` で比べる）。
  - 今の採番表を採らない復元（今の表を読めない）。復元の後の対応の全行が、控えのものと同じ（`read_allocation` で比べる）。
  - 対応の書込みを拒む控えを戻す復元。`RestoreError::Recovered` が返り、開き直した DB の予約と対応の全行が復元の前と同じで、復元した DB の接続は返らない。
- AC5（回帰と生成）。`src-tauri` で `cargo slot test` が exit 0 になる（既存の REQ-101・104・901・903・907 の試験を含む）。`cargo slot run --bin generate_bindings` の後に、同じ `src-tauri` から流す `git diff --exit-code -- ../src/lib/bindings.ts` が 0 で、wire は変わらない。`cargo slot run --bin generate_traceability -- --check` が exit 0。
- AC6（docs）。`bash scripts/doc-consistency-check.sh` が ERROR 0。repo の root で流す `rg -n 'instore-csv-corrected-reprepare' docs/backlog.md docs/Plans.md docs/plans/2026-12-10-instore-code-products-csv.md` と `rg -n 'shortcut: 確定の前に直したCSV' src-tauri` は、どちらも終了コード 1（当たりなし）。検索自体の error（終了コード 2）は FAIL。`rg -c '2026-12-15-instore-csv-reprepare\.md' docs/plans/2026-12-10-instore-code-products-csv.md` は 2 で、旧計画書の link 2 か所（S7）がこの packet を指す。

## Design Readiness

正本は振舞いを決めていて、足りないのは記録の形だけだ。30 §4.8 の①は、前の準備がこの内容の元行に予約した番号を先に行へ入れ、同じ写しを返すと決めている。ところが今の code は、その準備が新しく作った予約だけを、予約の行の 2 列に残す（`db/instore_code_repo.rs` の `insert_reservation`）。キーの予約を使い直した行は、何も残さない。`biz/instore_code.rs` の `issue` は、キーに予約があれば、それを返すだけだからだ。そのため確定の後には、①が使い直しの行を埋められない。直すのは、この記録の形と、それを読む所・引き継ぐ所だ。

出所は次のとおり。

- owner の決定は 2 つある。TD-1307（2026-12-12）で、#350 には既知の限界として入れ、merge の後に起票すると決めた。TD-1495（2026-12-15）で、関門 21 の④に含め、②と並行して先に直すと決めた。どちらも repo の外の回答台帳にある。
- 再現と原因は、調べ（発注 1575、repo の外）の「3.」による。調べは合成の試験で、確定の後の再準備で N-1・N-2 が空になることを確かめている。確定の前の B の準備で DB の全表の全行が変わらないことも、調べの報告にある。ただし、この起票では code を読んで同じ道を確かめただけで、どちらも未実測だ（表の数も測っていない）。
- 確定の後に初めて準備した訂正版で、割当のある既存品の欄を空にするのは、30 §4.8 の今の設計だ（上書きで店内コードの列が空なら割当を保つ）。この lane は変えない。

比べた案は次の 6 つで、案 1 を採る。

| 案 | 中身 | 採否と理由 |
|---|---|---|
| 1 | 対応を新しい表に全部置く。v24 で今の 2 列から移して 2 列は外す。復元では採番表の一組として引き継ぎ、今の採番表を採るときも控えの対応を残す（S4） | 採る。同じ事実を 1 か所に持ち、復元の後も対応が残る。R4 になる |
| 2 | 予約の行の 2 列を、最後に準備した内容で上書きする | 採らない。B を準備すると A の対応が消え、A を確定の後に準備し直すと空になる（AC1 の最後の、A の準備し直しが落ちる） |
| 3 | 最初の対応は予約の行に残し、使い直しの対応だけを新しい表に足す。復元では引き継がない | 採らない。同じ種類の事実を 2 か所に持つ。加えて、復元の手順 6a の 6 は、準備だけの予約の番号も、同じキーで番号が空の品へ戻す（`mnt/restore.rs` の `restore_empty_instore_code` の呼び出し）。だから「元JAN だけで登録済みの N-1 → A を準備 → 控え → B を準備 → 控えを戻す → B を準備し直す」で、B の対応が控えに無く、N-1 の欄が空になる。引き継ぐなら復元に手が入り、案 1 と同じく R4 になる |
| 4 | 今の割当で空欄を埋める | 採らない。確定の後に初めて準備した訂正版にまで番号が入り、2 つの場合を取り違える |
| 5 | 写しのファイル（名前の先頭 8 桁）から前の番号を探す | 採らない。8 桁では同じ写しと決められない（30 §4.8）。写しは控えに入らず、DB の TX の外にある |
| 6 | 実行するときに CREATE TABLE で表を足す（発注 1560 の形） | 採らない。版の外なので、移行・控え・復元の決まりに乗らない |

案 1 の復元は、採った一組の対応だけを残す形では足りない。`covers` は対応を比べないからだ。古い控え、新しい控えの順に続けて戻すと、2 回目の復元は今の側（古い控えの表）を採り、新しい控えにしか無い B の対応を落とす。計画の review round 1 の Codex が、v23 の 2 列で同じ形を作って確かめた（順に戻すと、B の対応が 2 行から 0 行になり、両方の欄が空になった）。そこで、今の採番表を採るときも、控えの対応を S4 の規則で残す。

owner に決めてもらうことは無い。案 1 は、ほかの案が残す道を塞ぐ直し方で、受け入れるリスクを足さないからだ。R4 にするので、Ready のときに `r4` の明示の承認が要る。案 3 を選べば R3 で済むが、上の道を残すことを受け入れることになる。

L3 は置かない。画面・文言・wire は変わらず、違いは写しの欄の値だけなので、自動の試験で見られる（DEV_WORKFLOW の L3 Eligibility）。同じ番号を実機で持ち運べるかは、④で確かめる。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装の入口 | 自動の試験 | L3・後続 |
|---|---|---|---|---|
| REQ-104、BIZ-01-D13（新設）、UI-01c-D20、TD-1307 | 30 §4.8 の①と最後の段落、60 §60.3「準備した画面で取り込む」の 5 | `instore_csv::prepare_instore_code_csv` の①、`instore_code::issue` の CSV の引数 | csv_prepare（`test_csv_prepare_req104_re_prepare_after_commit_returns_same_copy`、`test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers`、UI-01c-D20 の `test_prepared_import_req104_direct_commit_numberless_correction`、足す訂正版の試験） | L3 なし。実機は④ |
| REQ-104 | 30 §4.8 の⑤⑥（失敗で予約・対応・採番位置を残さない） | 準備の TX | `test_csv_prepare_req104_recheck_rejects_both_reused_numbers_and_rolls_back`、`test_csv_prepare_req104_readback_mismatch_names_line_and_column_without_reserving` | — |
| REQ-104、D-188 | 30 §4.3（`assign` と許す組）、30 §4.9 手順 2。どちらも変えない | 写しの確定 | `test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers`（上書きで番号と採番表が変わらない）、足す訂正版の試験（新しい品の取込みで、写しの番号を商品と予約に保存する） | — |
| D-188 | master §1、`docs/DB_DESIGN.md` の表一覧 | `db/instore_code_repo.rs`（予約と対応の読み書き、`AllocationTables`） | csv_prepare、migrate | — |
| REQ-903、MNT-03-D31（新設）、MNT-03-D26、MNT-03-D11、MNT-03-D1 | 22 §32（新設）・§25・§3.2 | `db/schema_v24.rs`、`db/migration.rs`。失敗で戻す所と COMMIT は、MNT-03-D1 の共有の helper（`rollback_after_error`・`commit_transaction`）だけを使う | migrate（足す: v23 から、失敗の 2 つ、新しい DB、復元の経路）。同じ形の既存の試験は、v21 の `test_migrate_v20_req903_verification_failure_rolls_back_whole_migration` | `docs/migration-recovery-runbook.md` |
| REQ-901、D-188、MNT-01-D13、MNT-01-D5 | 71 §71.7 の手順 2a・6a の 5・8 | `mnt/restore.rs` の `carry_instore_record`（採ると決めた所で控えの対応を足す）、`read_allocation`・`replace_allocation` | restore（`test_restore_backup_req907_carries_plu_record_set_from_current_db`、`test_restore_backup_req907_carry_write_failure_recovers`、足す引継ぎの試験と、対応の書込みの失敗の試験） | — |
| TD-765 の B | `docs/backlog.md` | S7 | AC6 の `rg` と doc-consistency-check | — |

## Test Plan

Test Name は試験の組と、足す試験の中身だ。実名は実装の PR で決め、Rust は `test_` と組の名と REQ の番号で始めて `rg` で引けるようにする。状態の遷移のうち、再起動（開き直し）は移行の行、再試行は再準備の行が受け持つ。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 30 §4.8 の①、TD-1307 | 番号の入っていた写しが空になる。A の対応を B で上書きする | Rust・状態の遷移（準備 → 訂正版の準備 → 確定 → 両方の再準備） | csv_prepare（足す: 確定の前にも準備した訂正版と元の A を、確定の後に準備し直す） | AC1 のどれかが崩れる（A か B の写しの全 byte・ファイル名、N-1・N-2 の予約に残る両方の内容からの対応、N-3 の番号の保存、一覧の件数・予約の数・次の仲間番号）。mutation: `issue` が使い直しの対応を書かない一時の変更を入れると、N-1・N-2 が空になって落ちる。戻すと通る |
| 30 §4.8（確定の後に初めて準備した訂正版） | 2 つの場合を取り違え、番号を入れる | Rust・negative | `test_csv_prepare_req104_blank_copy_after_commit_keeps_assigned_numbers`（S5 で確かめを足す） | 初めての準備でも、もう一度の準備でも、N-1・N-2 の欄に番号が入る。B の内容の対応が 1 行でもある。上書きの取込みで、品の番号か `read_allocation` の結果が変わる。mutation: ①の後に今の割当で空欄を埋める一時の変更を入れると落ちる |
| 30 §4.8 の①（同じ内容の再準備、商品コードが空の行） | 対応を新しい表から読むようにして、今通る再準備が退行する | Rust・回帰 | `test_csv_prepare_req104_re_prepare_after_commit_returns_same_copy`、`test_prepared_import_req104_direct_commit_numberless_correction` | A を確定した後の再準備が、同じ写しを返さない。商品コードが空の行で、同じ内容なら同じ予約、売価だけ違えば別の番号と元の予約が残る、が崩れる |
| 30 §4.8 の⑤⑥ | 失敗した準備の対応が残る | Rust・失敗の注入 | `test_csv_prepare_req104_recheck_rejects_both_reused_numbers_and_rolls_back`、`test_csv_prepare_req104_readback_mismatch_names_line_and_column_without_reserving`（S5 で比較を足す） | 使い直した予約の対応を含め、`read_allocation` の結果（S2 で対応を含める）が準備の前と違う |
| 22 §32（v24）、MNT-03-D1 | 予約か対応を落とす。対応が別の予約を指す。途中で止まり、半端な表が残る | Rust・移行・失敗の注入 | migrate（足す: v23 から v24、予約先の入れ替え、片方の列だけが NULL、新しい DB、復元の経路） | `migrate_up_to` で版 23 まで作り、CSV の列のある予約と無い予約を混ぜた合成の DB を開くと、AC3 の成功の側のどれかが崩れる。AC3 の失敗の 2 つで、移行が通るか、行を黙って捨てるか、失敗の後の版・`sqlite_master`・全表の全行が前と違う（予約先の入れ替えは、v21 の確かめの hook と同じ形の、試験の hook で入れる）。v23 の控えを戻すと、開くときの移行で同じ結果にならない |
| 71 §71.7 の手順 6a の 5 | 復元で対応を落とし、戻した後の再準備が空になる | Rust・状態の遷移（復元） | restore（足す: 控えの後に準備した訂正版、控えを続けて戻す、別の予約を指す組、今の採番表を採らない復元） | AC4 の 1 つ目か 2 つ目の操作の列で、戻した後に準備し直した B の写しの番号が前と違う。同じ（内容hash、元行）が両側で別の予約を指す組（合成の DB で予約先を書き換えて作る）が、今の側の 1 行にならない。今の採番表を採らない復元で、対応が控えの全行と違う。mutation は 2 つ。`replace_allocation` で、対応を入れ直す所だけを外すと、1 つ目が落ちる（消す所は残す。両方外すと、予約を消す所で外部キーに当たり、別の理由で落ちる）。`carry_instore_record` で控えの対応を足さないと、2 つ目が落ちる |
| 71 §71.7 の手順 8（MNT-01-D5） | 対応の書込みの失敗で、半端な DB を公開する | Rust・失敗の注入 | restore（足す: 対応の書込みを拒む控えを戻す） | 今の DB に CSV の準備で予約と対応を作り、準備の前に取った控え（今の採番表を採れる）に、対応の表への INSERT だけを拒む trigger を入れて戻すと、AC4 の 5 つ目のどれかが崩れる。既存の `test_restore_backup_req907_carry_write_failure_recovers` は、今の DB に予約を作らないので、対応の書込みを通らない。変えずに回帰として残す |

mutation と書いた行は、Contract Audit の mutation の確かめとして、実際に一時の変更を入れて落ちることを確かめ、戻して通ることを確かめる。そのとき、準備し直しの写しは別の合成の保存先へ出して、番号を比べる。同じ保存先だと、番号の違う写しが同じ秒に同じ名前になり、番号を比べる前に掲載の失敗で落ちるからだ（review round 1 で再現した）。落ちた理由が番号の違いであることまで見る。

## Recovery

- 移行の前に、起動の処理が控えを作る（22 §25、MNT-03-D26）。v24 の途中で失敗したら、同じ TX で全体を戻す。版は 23 のままで起動を止め、v21 と同じ形の文を出す（`db/schema_v21.rs` の `VERIFY_FAILED`。22 §24 の vP の形）。
- 前の版のアプリへ戻すときは、`docs/migration-recovery-runbook.md` の手順で、移行の前の控えを前の版で戻す。前の版は、版 24 の DB を開かずに止まる（MNT-03-D11）。戻すと、更新の後に作った予約・対応・商品は消える（同じ runbook の「戻らないもの」）。
- 復元の中で対応の書込みが失敗したら、今の巻き戻し（71 §71.7 手順 8、MNT-01-D5）で元の DB に戻す。
- 試験は合成の DB で行う。移行の前の控えと、復元の前の退避と、それぞれの版を特定してから行い、成功を確かめる前に元の物を消さない。

## Data Safety

- 試験には、合成の CSV、`migrate_up_to` で作る合成の v23、合成の控えだけを使う。生成した DB・控え・写しは、試験の一時の場所（`tempfile`）に置き、追跡しない。実 POS・店の DB・控え・Excel・secret・回答台帳の原文は読まず、commit しない。
- 移行は、予約の行を消さない。2 列を対応の表へ写し、予約先の店内コードまで元の組と比べてから終える。合わなければ全体を戻す。予約先まで比べるのは、対応が別の予約を指すと、誤りが写しの欄で止まらないからだ。商品コードが空の行では、準備が予約から商品コードと店内コードの両方を補う（`biz/instore_csv.rs` の `expected_cell`・`numbered`）。だから、その写しの上書きは別の品に及ぶ（review round 1 の Codex の実測。合成の DB で 2 行の予約先を入れ替えると、行エラーも番号の衝突も出ずに、2 品の品名が入れ替わった）。
- 復元で採番表を採るかどうか（`covers`）は変えない。対応は割当ではないので比べない。採った一組の対応は全部引き継ぎ、今の採番表を採るときは、控えの対応も S4 の規則で残す。
