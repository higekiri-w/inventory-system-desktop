# Plan Packet: PLU の占有の照合で、照合した締め（精算回数と精算日時）を画面に出す（#323 の前提）

起票: 2026-12-03。出所は PR #323（初回の本番の PLU の書込みを初期投入の手順に書く、R4）の計画の review の round 3〜5 の P2（PR #323 の issuecomment-7346367087・7350663348・7351234551）。#323 の手順書は、レジの占有を「今夜の締め」で照合したことを、精算の前の SD の読取りと、精算の後の「最終照合日時」の更新と、PC の時計の時刻の控えで間接に確かめていて、この代わりの確かめの周りに P2 が続いた（round 3 の Claude P3-4 が「照合した Z004 を画面に並べれば精算の前の読取りを省ける」と指摘）。owner は照合した締めの番号を画面に出す lane を先に作り、#323 の精算の前の読取りと時刻の控えを無くすと決めた（repo 外の回答台帳 TD-1027、2026-12-03）。照合した締めの示し方と出す所は owner が決めた（TD-1028、2026-12-03。下の「owner の決定」）。#323 はこの lane の merge まで止まる。導入の作業は閉店の後に owner が 1 人で行い、締めはふだん 17:30 ごろ（TD-1012）。

## Workflow State

- Risk: R3
- Plan Commit: 0809068d1da08f60f8c66f49b255770779170ac7
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「Tauri command の DTO」と「状態を持つ画面」に当たる: BIZ-04 の照合の戻り値（33 §16.3 `PluRegisterSnapshotRefresh`）と slot summary（33 §16.2 `PluRegisterSnapshotSummary`）、CMD-12 の scan の応答（45 §45.6a 手順 2a の `RegisterSdScanResponse`）、生成 bindings、売上データ取込みの SD を読み終えた画面（55 UI-07-D15 (8)）と PLU 書出しの画面（67 UI-08-D11）の表示を変える。migration・新しい `app_settings` の key・restore（71 §71.7 ステップ 6a）は変えない（Design Readiness の DR-2）。

## Goal

Goal Invariant:

閉店の後に管理者がレジの SD を読んだとき、アプリがレジの PLU の占有をどの締め（精算）の Z004 で照合したかを、画面の文だけで分かるようにする。管理者は、その夜の精算の日時（Z のレシートと今日の日付）と照らして「今夜の締めで照合した」と判断でき、精算の前の SD の読取りと PC の時計の時刻の控えに頼らない。

### 最小完了条件

- 売上データ取込みで「SD から読む」を押し、アプリが新しい締めで占有を照合したとき、読み終えた画面に、照合に使った締めの精算日時（Z004 のメタの「日付」「時刻」。レジの時計）と精算回数（Z004 の精算回数）が 1 行で出る。
- 同じ締めの SD を読み直したとき（既に照合済みで照合し直さないとき）も、読み終えた画面に、今の照合がその締めのものだと 1 行で出る（O3）。
- PLU 書出しの画面の「レジの登録状況: 」の行に、今の最終照合日時に並べて、照合した締めの精算回数が出る。SD を読み終えた画面の精算回数と同じ数なので、2 つの画面が同じ締めを指すと分かる。
- 照合していない読取り（古い SD・待つ印で精算回数を覚えただけ・使える Z004 が無い・同じ精算回数で中身の違う Z004・照合の失敗・照合日時の無い DB の等しい SD）では、照合したとは出さない。古い SD の知らせ（UI-07-D15 (8)）と PLU 書出しの画面の未照合の知らせ（§67.9）は今のまま。
- 店の操作は増えない（押すボタンも順も今のまま）。

### 失敗定義

- 読み終えた画面が、今回の読取りで照合していない（照合した・既に照合済みでない）のに照合した締めとして精算回数か精算日時を出すか、出した値が今回の読取りで照合に使った Z004（33 §16.3 手順 2 で選んだ 1 本）のものと違う（窓の中の別の Z004・前回の照合の値・PC の時計の時刻を出す）。
- PLU 書出しの画面が、DB に残る最後の照合の精算回数と違う数を出すか、照合日時が無いのに（restore の後・待つ印で覚えただけ）精算回数を出す。古い SD を読んだ後に前の照合の数を出すのは正しい（L3-2）。
- 照合の規則（Z004 の選び方・key との比べ・待つ印・gate・照合の表）、照合の TX、`app_settings` の key、restore・migration の振舞いが変わる。
- 精算日時を読めない Z004（メタの「時刻」が壊れている）で照合したときに、画面が空の日時・`null`・PC の時刻を出すか、照合をやめる。
- 占有の件数（空き・外部・アプリ管理・競合）を画面に出す（D-117 (5)・UI-08-D11 のまま出さない）。

### 非目的

- 照合の規則・選び方・gate・restore の 1 組・待つ印の変更（D-117 (3)・D-160・D-176 のまま）。
- PLU 書出しの画面に精算日時を残すこと（O2 の外。残すには精算日時の key を足し、restore の 1 組に入れる要がある。DR-2）。
- 古い SD の知らせ（UI-07-D15 (8)）の文に精算回数を入れること、照合しなかった理由の場合分けを増やすこと。
- 読めない Z004 を照合に使わなかったことの PLU 用の知らせ（O4。今の「読めない商品別の売上（Z004）のファイルが N 本あります」のまま。DR-5）。
- 日報の精算回数（SD の一覧の「精算 {n}」・記録の一覧の精算回数の列）と Z004 の精算回数の違いを画面で説明すること（DR-4）。
- #323 の手順書の改訂（この lane の merge の後に #323 が行う。下の「後続」）。
- CV17・SR-S4000 の実機の L3（PLU の file の形とレジの操作は変えない）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

下の S1〜S5 は owner の決定（O1〜O4、下の「owner の決定」）の形で書く。今ある型と表示を使い、新しい仕組み（key・table・command）を足さない（AGENTS.md の「継ぎ足さない」・D-147）。

- S1 BIZ-04（`src-tauri/src/biz/plu_export_service.rs`、33 §16.2・§16.3）
  - `read_settlement_no`（Z004 の bytes から精算回数を読む private な関数）を、同じ `parse_z004` の `settlement_metadata` から精算回数と `settled_at`（IO-02 が組み立てる `YYYY-MM-DDTHH:MM`。23 の `SettlementMetadata`。読めなければ `None`）の 2 つを返す形に置き換える。精算回数の読み方（`plu_slot_repo::parse_settlement_no`）と Z004 の選び方（33 §16.3 手順 1〜2）は変えない。IO-02 は変えない（選ぶための関数を足さない、33 §16.7）。
  - `PluRegisterSnapshotRefresh::Refreshed` の中身を、今の `PluRegisterSnapshotSummary`（呼ぶ側の CMD は読んでいない。`rg -n 'Refreshed\(' src-tauri/src` で確かめる）から、照合した締めの値（精算回数 `i64` と精算日時 `Option<String>`。名は実装で決め、33 §16.2 に書く）に置き換える。
  - 今の `Unchanged` のうち「選んだ 1 本の精算回数が key と等しく、照合日時がある」（既に写した観測。33 §16.3 手順 2）だけを、照合した締めの値を持つ別の結果（例 `AlreadyCurrent`）に分ける（O3）。照合日時が無い DB の等しい SD（引き継がなかった restore の後・migration の後）と、待つ印の分岐は今の `Unchanged` のまま（照合していない）。照合日時の有無は今の `system_repo::get_setting(conn, SNAPSHOT_AT_KEY)` で読む（新しい関数を足さない）。照合の TX と書く値は変えない。
  - `PluRegisterSnapshotSummary` は `has_settlement_no: bool` を今の意味（key がある）のまま残し、照合日時があり key を `plu_slot_repo::parse_settlement_no` で読めるときだけ `Some` になる `settlement_no: Option<i64>` を足す（DR-3）。UI-08 の未照合の知らせの場合分け（§67.9）は `has_settlement_no` を読むので変わらない。`get_plu_slot_summary` の read-only は変えない。
- S2 CMD-12（`src-tauri/src/cmd/daily_report_import_cmd.rs`、45 §45.6a 手順 2a）: `RegisterSdScanResponse` の `plu_snapshot_skipped_older: bool` を、照合の結果を 1 つで表す field（照合した・既に照合済み〈どちらも精算回数と精算日時つき〉・古くて照合しなかった・ほか）に置き換える。`Err` は今どおり scan の失敗にせず「ほか」にする。`get_plu_slot_summary`（`src-tauri/src/cmd/plu_export_cmd.rs`）は S1 の DTO をそのまま返す。
- S3 bindings: `src/lib/bindings.ts` を生成し直す（手で書かない）。
- S4 UI
  - 売上データ取込み（`src/features/daily-report-import/`）: `types.ts` の `DailyReportSdScanView`、`hooks/useDailyReportImportFlow.ts` の scan の畳み込み、`reducer.ts`（あれば）、`DailyReportImportPage.tsx` の読み終えた画面。照合した・既に照合済みのとき、「読み終わりました。…」の下（古い SD の知らせと同じ場所）に `role="status"` で 1 行を出す。文の案（O1）: 照合した「レジの登録状況（PLU の書出しに使う）を、{精算日時} の精算（精算 {n}）で読みました。」、既に照合済み「レジの登録状況（PLU の書出しに使う）は、{精算日時} の精算（精算 {n}）で読んであります。」。精算日時が無いときは「精算 {n} の締めで」にする。精算日時は既存の `formatDateTime`（`src/lib/date-time.ts`）で `YYYY-MM-DD HH:mm`（Z004 の時刻は分まで）にし、`Date` に通さない。精算回数は「精算 {n}」（桁区切りなし。§55.12 と Z004 の確認の画面と同じ書き方）。古い SD の知らせ（`PLU_SNAPSHOT_SKIPPED_OLDER_TEXT`）の文と出す条件は変えない。
  - PLU 書出し（`src/features/plu-export/PluExportPage.tsx`）: 「レジの登録状況: {日時}（売上データ取込みで SD を読んだとき）」を「レジの登録状況: {日時}（売上データ取込みで SD を読んだとき。精算 {n} の締め）」にする（1 行のまま。精算回数が無い照合済みの DB は今の文）。未照合の知らせ（§67.9）の場合分けは `has_settlement_no` のまま。
  - 呼ぶ側と test・mock: `rg -n 'plu_snapshot_skipped_older|has_settlement_no' src src-tauri/src` の全部（`src/routes/-sd-bulk-ej-route.test.tsx`、`src/features/csv-import/CsvImportPage.daily-tabs.test.tsx`、`src/features/daily-report-import/` の `DailyReportImportPage.sd.test.tsx`・`reducer.test.ts`・`hooks/useDailyReportImportFlow.test.tsx`・`types.ts`、`src/features/plu-export/PluExportPage.test.tsx`、`src-tauri/src/io/l3_fixtures.rs` の `plu_snapshot`）を新しい field に合わせる（`plu_snapshot_skipped_older` は置き換えた field に、summary の mock には `settlement_no` を足す。assert を弱めない）。`has_settlement_no` の assert（`src-tauri/src/mnt/restore.rs`・`plu_export_service.rs` の test）は変えない。
- S5 設計正本（実装の PR で書き換える。計画の段では書かない）
  - `docs/decision-log.md` に D-183（予約。並走の #316 = D-178、#322 = D-180、#323 = D-181、#327 = D-182 と重ねない）: 照合した締め（精算回数と精算日時）を SD を読み終えた画面に、精算回数を PLU 書出しの画面に出す。D-117 (5)（件数を出さない）・UI-08-D11（最終照合日時の 1 行）と食い違わないこと（出すのは件数でなく、照合の入力の識別。行は 1 行のまま）、D-160 (4) の知らせは変えないこと、精算日時はレジの時計で照合の選び方には使わないこと（33 §16.3 手順 2）を書く。
  - `docs/function-design/33-biz-plu-export-service.md` §16.2（`PluRegisterSnapshotSummary` と照合した締めの型）・§16.3（`PluRegisterSnapshotRefresh` の結果と手順 3・4 の「利用者に見えるのは UI-08 の最終照合日時だけ」の文）。
  - `docs/function-design/41-cmd-pos.md` の `get_plu_slot_summary`（CMD-08-D5）の応答、`docs/architecture/cmd-task-specs.md` の `get_plu_slot_summary` の行。
  - `docs/function-design/45-cmd-daily-report-import.md` §45.6a の応答と手順 2a。
  - `docs/function-design/55-ui-csv-import.md` UI-07-D15 (8)（照合した・既に照合済みの行を足す）。
  - `docs/function-design/67-ui-plu-export.md` §67.4 手順 3・UI-08-D11・§67.6 の `PluRegisterSnapshotPanel`・§67.8 の `getPluSlotSummary` の行・§67.9・§67.12、`docs/SCREEN_DESIGN.md` の PLU 書出しのレジの登録状況の行。
  - traceability: 新しい test が REQ-907 を使うので `cd src-tauri && cargo slot run --bin generate_traceability` で `docs/function-design/90-traceability.md` を作り直す。

Non-scope の file: `src-tauri/src/io/z004_parser.rs`（`settled_at` は今ある）、`src-tauri/src/mnt/restore.rs` の本体、`src-tauri/src/db/` の migration と `plu_slot_repo`、`src-tauri/src/biz/daily_report_import_service/scan.rs`（読めない Z004 の扱いと数は今のまま）。

## Acceptance Criteria

- AC1（S1）: 新しい締めで照合した `refresh_plu_register_snapshot_from_sd` は、選んだ 1 本の精算回数と `settled_at` を返す。窓に精算回数の違う Z004 が複数あるとき、返すのは最大の 1 本の値（ほかの Z004 の値でない）。メタの「時刻」が壊れた Z004 で照合したときは、精算日時が `None` で照合は今どおり成り立つ。
- AC2（S1、O3）: 照合日時があり、選んだ精算回数が key と等しいとき、結果は既に照合済み（精算回数と精算日時つき）で、`plu_slots`・`app_settings`・操作ログを変えない。照合日時が無い DB の等しい SD、待つ印の分岐（key が無い・大きい・等しい）、使える Z004 が無い、同じ精算回数で中身の違う Z004 は、今の `Unchanged` のまま値を持たない。古い SD は今の `SkippedOlder` のまま。
- AC3（S1）: `get_plu_slot_summary` の `settlement_no` は、照合日時があり key を整数として読めるときだけ `Some`。照合日時が無い（未照合・restore の後・migration の後・待つ印で覚えただけ）ときと key を整数として読めないときは `None`。`has_settlement_no` は今の意味のままで、§67.9 の場合分けと restore の test（`restore.rs`・`plu_export_service.rs`）の `has_settlement_no` の assert は変えずに PASS する（DR-3）。
- AC4（S2）: `scan_register_sd` の応答は、照合した・既に照合済みのときに精算回数と精算日時を、古い SD のときに古い SD の結果を、ほか（`Err` を含む）のときにそのどちらでもない結果を返し、日報の候補と cache の `z004_files` は今どおり返る。
- AC5（S4）: 読み終えた画面に、照合した・既に照合済みのときだけ S4 の文の 1 行が出て、読み直すと前の行が消えて今の結果の行になる。古い SD のときは今の知らせだけが出る。ほかのときは行が出ない。精算日時が無いときは「精算 {n} の締めで」の文になる（`DailyReportImportPage.sd.test.tsx` が PASS）。
- AC6（S4）: PLU 書出しの画面の「レジの登録状況: 」の行に「精算 {n} の締め」が出て、1 行のまま。未照合の 2 つの知らせ（§67.9）は今の文と条件のまま出て、精算回数を出さない。件数を出さない。
- AC7（S3）: bindings を生成し直した差分が S1・S2 の DTO の変更だけ（`git diff --stat src/lib/bindings.ts` の変更が `PluRegisterSnapshotSummary` と `RegisterSdScanResponse` の周りだけ）。
- AC8: 対象の Rust test（`cargo slot test` の `plu_export_service`・`daily_report_import_cmd`・`restore`・`l3_fixtures` の module）と frontend の test（S4 の file）が全 PASS。`bash scripts/doc-consistency-check.sh` が ERROR なし。

## Design Readiness

- 引用する設計正本（節まで）: 33 §16.2・§16.3（照合の key・`SkippedOlder`・`Unchanged`・手順 4）・§16.7・§16.8、23 の `SettlementMetadata`（`settled_at` は POS が印字した精算日時、parser は時計の信用を認定しない）、45 §45.6a 手順 2a、55 UI-07-D15 (3)・(8)、67 §67.4 手順 3・UI-08-D11・§67.8・§67.9・§67.10、71 §71.7 ステップ 6a の表、D-117 (3)・(5)、D-160 (4)・(7)、D-176、project-memory の Z004 と日報の精算回数の行（同じ精算の組で Z004 の精算回数は Z001 / Z002 / Z005 より +1。2026-07〜09 の 103 組の観測）。
- 必要な設計成果物: updated in this PR（S5。33・45・55・67・decision-log の D-183）。DB 設計は existing sufficient（key と table を変えない）。71 は existing sufficient（restore を変えない。DR-2）。
- plan にしかない durable な判断の昇格先: D-183 と 33 §16.2・§16.3、55 UI-07-D15 (8)、67 UI-08-D11。
- 前提・制約と延期した design gap:
  - DR-1 精算日時はレジの時計（Z004 のメタの「日付」「時刻」）。照合の選び方には使わず（33 §16.3 手順 2）、画面で人が今夜の締めと照らすためだけに出す。レジの時計が狂っていると管理者は今夜と判断できず書かない側に倒れる（誤って書く側には倒れない）。
  - DR-2 PLU 書出しの画面に精算日時を残すには、精算日時を `app_settings` に足し、restore の 1 組（71 §71.7 ステップ 6a、D-176）に入れる要がある（入れないと、1 組を引き継いだ restore の後に backup の精算日時が残り、照合した締めと食い違う。操作ログから読む案も、操作ログは restore で引き継がないので同じ食い違いになる）。O2 はこれを避け、PLU 書出しの画面には精算回数だけを出す。精算回数は既にある key `plu_register_snapshot_settlement_no` が 1 組で引き継がれる。
  - DR-3 summary は `has_settlement_no: bool` を今の意味のまま残し、照合日時があり `parse_settlement_no` で読めるときだけ `Some` の `settlement_no: Option<i64>` を足す（round 1 の裁定）。置き換えると restore の後（key あり・照合日時なし）と未照合を見分けられず、§67.9 の「バックアップから戻した…」の知らせが消える。十進の文字列では返さない（精算回数が 2^53 を超える場面が無い）。照合日時があるとき key は最後に照合した精算回数である: key と照合日時を書くのは照合の TX（33 §16.3、同じ TX）だけで、待つ印の分岐は照合日時の無いときにだけ起きる（待つ印を置く restore の行はどれも照合日時を消し、待つ印がある間は照合しない）。restore の引き継ぐ行は 1 組を同じ DB から写し、migration は照合日時だけを消す。71 の「key が整数として読めない文字列」の行で引き継いだ DB（開発者が key を壊したときだけ）は `settlement_no` が `None` で、PLU 書出しの画面は精算回数の無い今の文になる。S1 の test（AC3）で確かめる。
  - DR-4 SD の一覧の「精算 {n}」と記録の一覧の精算回数は日報（Z001 / Z002 / Z005）の精算回数で、Z004 の精算回数はそれより 1 大きい観測がある（project-memory。規則ではなく、PLU だけの精算が入ると差が変わる）。同じ読み終えた画面に日報の行の「精算 {n}」と照合の行の「精算 {n+1}」が並ぶと、管理者が数の違いに戸惑いうる。O1 で精算日時を主に読ませ、精算回数は 2 つの画面を結ぶためと書くのはこのため。Z のレシートにどの精算回数が印字されるかは未確認（店への問い Q1）。
  - DR-5 読み終えた画面の「読めない商品別の売上（Z004）のファイルが N 本あります」（`SdBulkImport.tsx`）の `z004_unreadable_count` が数えるのは、SD から file を読めなかったもの（大きすぎる・IO の失敗）と外形の違反だけ（`scan.rs` 手順 10）。file は読めてもメタの精算回数を読めない Z004 は、BIZ-04 が照合の入力から黙って除き（`read_settlement_no` が `None`）、この数に入らない。どちらでも今夜の Z004 を使えずに前の締めで照合したときは、出る精算日時が今夜でないので管理者は書かない側に倒れる。PLU 用の知らせは足さない（O4）。
- 絶対保証の例外と抜け道: 「照合していない読取りで照合した締めを出さない」は例外なく成り立つ（読めない key を引き継いだ DB は `settlement_no` が `None`。DR-3）。抜け道は、`Unchanged` の分岐を足す・並べ替えるときに既に照合済みへ落ちる誤り（AC2 の test が照合日時の無い等しい SD で確かめる）。残るリスク: 同じ精算回数で中身の違う Z004 を別の読取りで読むと既に照合済みの行に今回の Z004 の日時が出るが、Z004 は精算と一意に対応し精算回数は締めごとに増える（project-memory の Z004 の行）ので、同じ番号で中身が違うのは番号が戻ったときだけで、そのときは古い SD（`SkippedOlder`）に倒れる（round 1 の裁定で受けない）。
- 判定: ready（O1〜O4 は TD-1028 で決まり、DR-3 の形は round 1 の裁定で決めた）。

## owner の決定（TD-1028、2026-12-03）

- O1 締めは精算回数と精算日時の両方で示す。
- O2 SD を読み終えた画面に精算日時と精算回数、PLU 書出しの画面に精算回数を出す（新しい key なし、R3 のまま。DR-2）。
- O3 同じ締めを読み直したとき（既に照合済み）にも読み終えた画面に出す。
- O4 読めない Z004 を照合に使わなかったことを PLU 用に別に知らせない（DR-5）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-907 / BIZ-04-D3（照合の規則・選び方・key との比べ・待つ印） | 33 §16.3 手順 1〜3 | S1（規則は変えず、結果に値を足す・等しいを分ける） | 既存の `test_refresh_plu_register_snapshot_from_sd_req907_*` を全 PASS のまま（結果の名だけ合わせる）と S1 の新しい test | 非対象 |
| 33 §16.2 `PluRegisterSnapshotSummary`（`settlement_no` を足す、`has_settlement_no` は今のまま） | 33 §16.2・§16.3 `get_plu_slot_summary`、41 `get_plu_slot_summary`（CMD-08-D5） | S1 | S1 の新しい test（AC3）と既存の `has_settlement_no` の assert（変えない） | L3-2 |
| 33 §16.3 `PluRegisterSnapshotRefresh`（照合した締めの値・既に照合済み） | 33 §16.3 手順 3・4 | S1 | S1 の新しい test（AC1・AC2） | L3-1 |
| D-117 (5) / UI-08-D11（件数を出さない、最終照合日時の 1 行） | decision-log・67 §67.5 | S4（1 行のまま、件数を出さない） | `PluExportPage.test.tsx` の UI-08-D11 の test | L3-2 |
| D-160 (4) / UI-07-D15 (8) / 45 §45.6a 手順 2a（古い SD の知らせ・scan の応答） | decision-log・55・45 | S2・S4 | `test_scan_register_sd_req907_refreshes_snapshot_and_reports_skipped_older`（合わせる）、`DailyReportImportPage.sd.test.tsx` の UI-07-D15 (8) の test（合わせる） | L3-1 |
| §67.9 の未照合の 2 つの知らせ（`has_settlement_no` の場合分け、変えない） | 67 §67.9 | S1・S4（結果を変えない） | `PluExportPage.test.tsx` の UI-08-D11 の 2 つの test | 非対象（既存） |
| §67.10 / D-052 の C17（SD の読取りの成功で slot summary を stale にする） | 67 §67.10 | 変えない | 既存 | 非対象 |
| D-176 / 71 §71.7 ステップ 6a（restore の 1 組） | decision-log・71 | 変えない（DR-2・DR-3 の前提） | `restore.rs` の既存 test（変えない） | 非対象 |
| 23 `SettlementMetadata.settled_at` | 23 | 読むだけ（変えない） | 既存の `z004_parser.rs` の test | 非対象 |
| D-183（照合した締めを画面に出す） | decision-log（S5） | S1〜S5 | 上の全部 | L3-1・L3-2 |

隣の契約の sweep: 33 §16.4 の gate（`register_snapshot_required`）・§16.5 の confirm・§16.8 の restore の後は、summary の field を読まない（`rg -n 'has_settlement_no' src-tauri/src` が BIZ の summary と restore の test だけ）ので除外。37 §37.10 の一括取込みは `z004_files` を読むだけで照合の結果を読まないので除外。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| AC1 照合した締めの値 | 前回の照合・窓の別の Z004・PC の時計の値を返す | unit（Rust） | `test_refresh_plu_register_snapshot_from_sd_req907_refreshed_returns_selected_settlement` | 返す精算回数・精算日時を最大の 1 本でなく最初・最後に読んだ Z004 から取るとき（mutation: 選んだ bytes と別の bytes のメタを返す） |
| AC1 精算日時の欠け | 時刻の壊れた Z004 で照合をやめる・空の日時を返す | unit（Rust） | 同じ test の時刻の壊れた行 | `settled_at` が `None` のときに `Unchanged` にするか `Some("")` を返すとき |
| AC2 既に照合済みと照合していない等しい SD の分け | 照合日時の無い DB・待つ印で既に照合済みを返す | unit（Rust） | `test_refresh_plu_register_snapshot_from_sd_req907_equal_settlement_no_is_current_only_with_snapshot_at` | 同じ読取り内で最大の精算回数が key と等しいときの分岐で照合日時を見ないとき（mutation: 照合日時の検査を外す。別々の読取りの Z004 の内容は比べない。33 §16.3 手順 3・D-183 の Guarantee range） |
| AC2 状態を変えない | 既に照合済みで枠・key・操作ログを書く | unit（Rust） | 同じ test の前後の比べ | 既に照合済みで TX を開いて書くとき |
| AC3 summary の精算回数 | 未照合・restore の後に番号を出す、§67.9 の場合分けが変わる | unit（Rust） | `test_get_plu_slot_summary_req907_settlement_no_only_with_snapshot_at` | 照合日時が無いのに `settlement_no` を返すとき、読めない key で `Some` を返すとき、`has_settlement_no` の意味を変えるとき（restore の test の assert が落ちる） |
| AC4 scan の応答 | 照合の結果が wire に載らない・`Err` で scan が失敗する | unit（Rust、CMD） | `test_scan_register_sd_req907_refreshes_snapshot_and_reports_skipped_older`（照合した・既に照合済み・古い SD・ほかの 4 つの結果に広げる） | 応答の field が照合の結果と食い違うとき |
| AC5 読み終えた画面 | 照合していないのに照合の行を出す、読み直しで前の行が残る | component（Vitest） | `DailyReportImportPage.sd.test.tsx` の UI-07-D15 (8) の test を 4 つの結果の table にする | 結果の種類と行の出し分けが食い違うとき、精算日時の無い文が出ないとき |
| AC5 flow の畳み込み | scan の結果が state に載らない | unit（Vitest） | `useDailyReportImportFlow.test.tsx` の scan の畳み込みの test（合わせる） | 新しい field を state に写さないとき |
| AC6 PLU 書出しの行 | 未照合の知らせに番号を出す、件数を出す、2 行になる | component（Vitest） | `PluExportPage.test.tsx` の「REQ-907 / UI-08-D11: 照合済みでは最終照合日時の 1 行だけを出し…」を精算回数つきに、未照合の 2 つの test に精算回数を出さない assert を足す | 行の文が変わらないとき、未照合で番号が出るとき |
| AC7 bindings | 手で書いた bindings が生成と食い違う | CLI | 生成の差分の検査（CI の bindings の job） | 生成し直さないとき |

状態の遷移: 初回（key なし → 照合した）・次の締め（照合した）・同じ締めの読み直し（既に照合済み）・古い SD（`SkippedOlder`）・restore の後の等しい SD（`Unchanged`）・待つ印（`Unchanged`）・照合の失敗（ほか）を S1 と S2 の test の行にする。frontend は読み直し（前の結果の行が消える）を AC5 で見る。

## L3

- 売上データ取込み（日報取込み）/ PLU の L3 の合成の SD（`src-tauri/src/io/l3_fixtures.rs` の `plu_snapshot` の `sd-a`。精算回数 101〜130）を「場所を選ぶ」で読む / 読み終えた画面に「レジの登録状況（PLU の書出しに使う）を、{sd-a の最大の精算の日時} の精算（精算 130）で読みました。」が 1 行で出て、もう一度読むと「…で読んであります。」の行に替わる（L3-1）。続けて `sd-b` を読むと今の古い SD の知らせだけが出る。
- PLU 書出し / L3-1 の後（`sd-b` を読んだ後）に開く / 「レジの登録状況: {日時}（売上データ取込みで SD を読んだとき。精算 130 の締め）」が 1 行で出て、件数は出ない（DB に残る最後の照合の 130。L3-2）。

fixture の精算日時は fixture の作り方で決まる値で、実装の後に L3 の依頼で値を名指す。

## 後続（#323 の packet で直す所。この lane では #323 の file を変えない）

この lane の merge の後、#323 は `docs/plans/2026-12-01-initial-load-plu-write.md` の S1 の (b)・(h)・(k)、流れ 3 の前文と手順 10 の 1 の控えの指示、AC12、Test Plan の AC12 の行、Design Readiness の「受けた重なり」（Guarantee range）を、照合した締めを画面で見る形に置き換える: (b) は精算の後の最初の「SD から読む」の読み終えた画面で、照合した締めの精算日時が今夜の最後の精算（Z のレシートの日時）と同じことを見て、PLU 書出しの画面の「精算 {n} の締め」が同じ数であることを見る（精算の前の読取り・PC の時計の時刻の控え・精算を 2 回以上した夜の除外・「最初の読取りの結果で判定する」の注意を外す。2 回以上精算した夜も最後の精算の日時と合えば書ける）。(h) は翌日の精算の後の読取りで、照合した締めが翌日の日時であることを見てから未反映の一覧を見る（(b) の読取りへの結び付けを外す）。(k) の管理者の記録の「(b)・(h) で控えた時刻」を照合した締めの精算日時と精算回数にする。前の締めで照合したまま書く道は、精算日時が今夜でないことで画面から分かるので、「受けた重なり」の段落は照合した締めの日時で判定する文に置き換える。この判定は、Z のレシートの日時と Z004 のメタの日時が分まで一致するという、まだ確かめていない前提に依る。#323 は予行でこれを 1 度確かめ、意図した締めを 1 つに決められないとき（同じ分に複数の精算がある・日時が出ない・合わない）は書かない、を (b) の条件にする。
