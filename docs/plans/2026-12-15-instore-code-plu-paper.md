# 関門21 ②-1 レジ・PLU（紙は②-2 の別の計画）

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

PLU のタブ区切り file に出す番号の形（8 桁と店内コード）、Tauri command の DTO（`prepare_plu_export`・`confirm_plu_export_saved`・`list_plu_dirty`・`get_plu_slot_summary` と、新しい読むだけの `check_plu_export_saved`、止まった理由の `CmdErrorKind` の値）、状態を持つ画面（PLU 書出しの群の確認と、再起動の後の確定）を変えるので R3 にする（DEV_WORKFLOW の Risk Tiers）。設計の計画（[2026-12-08-instore-code-design](2026-12-08-instore-code-design.md) の「移行・wire・後続の実装順」）と backlog の見込みも R3 だ。

R4 には当たらないと読んだ。まず、migration を足さない。書出しの回の記録は既存の `app_settings` の 1 行（`plu_export_id`、plu-tables・22 §30）に置き、②-1 はその値の形を決める（S3）。1f693b71 で `rg -n 'PLU_EXPORT_ID_KEY|plu_export_id' src-tauri/src` を流すと、当たったのは定数・復元の消去・v21 の試験だけで、この行を書く code は無く、移す値も無い。`plu_slots.scanning_code` には桁の CHECK も無い（`src-tauri/src/db/schema_v16.rs`）。次に、復元の処理は変えない。①で入った復元の手順（71 §71.7 手順 6a の 4）は、値の形によらず行を消す。最後に、商品・枠・予約を消さない。開発と自動試験は合成の物だけを使い、店の SD の写しは L3 で管理者が店の外へ持ち出さずに使う。ただし、誤って反映済みにするとレジに古い値段が残る。これは S4 の関数と L3 で防ぐ。

## Goal

Goal Invariant:

### 最小完了条件

店主が PLU 書出しの画面で、単独品・JAN-8 の品・元JAN の無い品・色違いの群を 1 つの書出しに載せ、CV17 へ渡せる。file には各品の販売番号の行が 1 行ずつ入り、売価と税率がそろう群は元JAN の行も入る。売価か税率の違う群は、今回の書出しで全色の照会と元JAN 未登録を確かめた群だけを確定でき、アプリを閉じても次の書出しまではその回を確定できる。翌日の締めの全枠照合は、8 桁の枠も、消した元JAN の空の枠も、品を未反映に戻さずに扱う。表とラベルの印刷（紙）は、②-2 の別の計画が扱う。

### 失敗定義

共有元JAN の一部の品の値段で元JAN の行を書く。その回の書出しに載せていない行の品を反映済みにする（必要な行が欠けた品、別の品に書いた行しか無い品、前の回の行の品、照会していない色）。確定の再送で、その後に生じた未反映を外す。復元の後に割当の合わない番号を書き出す。JAN-8 を書き出せない、または翌日の照合で 8 桁の枠を別の番号と見て品を未反映に戻す。

### 非目的

紙（表とラベルの印刷、`get_instore_barcodes`、商品一覧のレジの列・絞り込み・行の選択、Ctrl+P の案内の文）は、②-2 の別の計画が扱う（回答台帳 TD-1511）。売上・返品・棚卸しで品を選ぶ流れと要割当の診断（36 §21）は③、実機での結合と初期投入は④が扱う。レジでの確かめのうち TD-1171 (3)・(4) に当たるものは④に残す（下の「決まったこと」の 1）。旧JAN の別名（D-122）と、売り切った廃番の品の枠の使い回し（backlog）は入れない。一括売価改定の表（`src/features/products/components/PriceRevisionTable.tsx`）の表示は変えない。backlog はこの表を②の入口に挙げるが、77 に販売番号の契約が無いからだ。②-1 では、一括値上げを群の未反映を作る試験の入口としてだけ使う。

## Scope

出所は、[設計計画の Scope](2026-12-08-instore-code-design.md#scope) の契約 4 と「移行・wire・後続の実装順」の②の行、[backlog の②の行と表の下の②の段落](../backlog.md#instore-code-d188)のうち、レジ・PLU の分だ。設計の正本は Design Readiness に挙げる。Rust の相対パスは `src-tauri/src/` 基準。①が②に渡した契約は、①の packet の「②・③が参照する契約」の表（`check_instore_assignment`・`find_products_by_sales_number`）にある。

②-2 との境。②-2 が使う②-1 の物は無い。②-2 の `get_instore_barcodes` が使う割当の照合（`check_instore_assignment`）と番号の検査（`is_valid_sales_number`）は、①で入っている。両方が触るのは `PluExportPage.tsx` の未反映の一覧（②-1 が販売番号の欄にし、②-2 が選択を足す）と、41 §17.6・67・関門 21・backlog の②の文で、後に merge する側が先の形に合わせる。

- S1 IO-04（25 §12.2–12.3）。`io/plu_formatter.rs` の `PluExportRow` の `jan_code` を `scanning_code` に替える。`validate_scanning_code` は、全桁 0 以外の ASCII 数字 8/13 桁で検査数字が合う番号を、埋めずに通す。そのために、IO の中の検査数字の計算（今の `is_valid_ean13_code`）を 8/13 桁に広げる（8 桁は先頭の重みが 3）。`biz/jan_code.rs` は変えない。商品登録の検査とレジ向けの検査は、同じ規格を別々に実装すると決めてあるからだ（30 の BIZ-01-D1）。2 つがずれないことは、BIZ-01-D1 の検査の例を IO の試験にも別に置いて確かめる（format_8_13）。11 列・CP932・CRLF と、`format_plu_row` を照合の値と共用する形は変えない。
- S2 IO-02（23 §13.3.1）。`io/z004_parser.rs` の `parse_plu_register_snapshot` で、8 桁の数字と大文字の `EEEEEE` を 8 桁に戻し、先頭の 0 を保つ。空とするのは 14 桁の全ゼロだけにし、`00000000EEEEEE` のような知らない形は raw のまま占有として返す。売上の行の `normalize_jan` は 8 桁の全ゼロを空にするので、そのままは使わない。
- S3 BIZ-04 の準備（33 §16.2・§16.4）。`biz/plu_export_service.rs` の `prepare_plu_export` を、販売番号ごとの行に書き直す。品ごとに今必要な行（種類・番号・対象キー）を求める処理は BIZ-04 の 1 か所に置き、S4 の関数、全枠照合（S5）、商品の変更の比べ（S7）も同じものを使う。
  1. 番号。対象の各商品に、販売番号（`instore_code ?? jan_code`。判定は①の `instore_code::is_valid_sales_number`）の行を割り当てる。店内コードのある品は、先に `instore_code::check_instore_assignment` で照合し、拒まれれば `AssignmentMismatch` の要修正にする。除外の結果（`PluExcludedProduct`）には、拒否の `AssignmentRefusal`（キー・番号・原因）を新しい欄 `assignment` でそのまま添える。準備は商品から読むので、原因は予約の欠落と割当の不一致の 2 つだ。
  2. そろう群。今の元JAN が同じ対象品を群にし、2 品以上の群では売価と税率を比べる。どちらもそろえば、D-028 の代表（商品コードの最小）で元JAN の行を 1 行足し、その行の対象キーを群の対象品の全部にする。群の中の店内コードの無い品は、販売番号が元JAN なので、自分の行を持たずに元JAN の行にだけ載る。1 品だけの群は元JAN の行を足さない。
  3. そろわない群。売価か税率が違えば、各品の行だけを出し、元JAN の行は出さない（TD-1168 (2)）。この群の店内コードの無い品は、出せる行が無いので、新しい理由 `MissingInstoreCode` の要修正にする（TD-1496。文は「店内コードがまだありません」で、番号入りCSV の準備へ案内する）。Diff でも、この群の対象品は全部含める。この群の元JAN と対象キーは回の記録に残す（6）。画面へは準備の結果で返さず、画面は S4 の関数から読む。
  4. 枠。行ごとに `db/plu_slot_repo.rs` の `find_slots_by_scanning_code`・`find_min_free_slot` を番号で使い、同じ番号の管理枠、最小の external、最小の free の順に取る。品は、その品の行が全部枠を取れたときだけ書き出す。個別の行が枠を取れなければ、その品だけを `NoFreeSlot` にする。元JAN の行が枠を取れなければ、群の対象品を全部 `NoFreeSlot` にして、群のどの行も書き出さない。元JAN の行を欠いたまま、色の行だけを反映済みにしないためだ。
  5. 理由の値。`validate_plu_jan` の 13 桁限定と、`group_representative` の不一致で除く分岐（`GroupPriceMismatch`）はやめる。`PluExcludedReason` は 33 §16.2 の 5 値に `MissingInstoreCode` を足した 6 値にし、serde と specta を付けて wire にそのまま出す（S8）。
  6. 回の記録。`PluPreparedRow` に `row_kind`（`product` か `original_jan`）を足す。番号は行に持たせない。画面の保存の状態に JAN を置かないためだ（67 §67.8.1）。結果の `target_product_codes` は、行の対象キーから重なりを除いた集合にする。同じ TX で、`app_settings` の `plu_export_id`（`db/instore_code_repo.rs` の `PLU_EXPORT_ID_KEY`）を `{"id": 識別値, "rows_sha256": 行の照合値, "groups": [[元JAN, [対象キー…]]…], "confirmed": []}` で置き換える。識別値は、準備のたびに入れてある依存の `uuid::Uuid::new_v4()` で作る。行の照合値は、行を memory No. の順に並べ、各行を `[種類, memory No., 番号, 対象キーを並べた配列, content_hash]` とした JSON の配列の SHA-256 だ。キーを配列のまま符号化するので、`A`・`BC` と `A`・`B`・`C` は別の値になる。`groups` は 3 のそろわない群で、`confirmed` はこの回の確定を通った品だ（元から反映済みだった品も含む。確定が足す。S4 の 5）。
  7. 止まるとき。照合が済んでいない、対象の商品が 0 件、全部を要修正にした、の 3 つは、何も書かずに止まった理由の値で返す（S8）。前の回の記録はそのまま残る。
- S4 BIZ-04 の確定の決まり（33 §16.5）。決まりは 1 つだ（owner の決定 2026-12-16、回答台帳 TD-1515）。確定で品を反映済みにしてよいのは、今の DB から S3 の規則で書出しを作り直したとき、その品に要る物が全部、キーまで同じ形で、この回の記録にあるときだけだ。要る物は、その品の行（3）と、その品が売価か税率のそろわない群にいるときのその群（4）だ。これを `biz/plu_export_service.rs` の関数 `judge_plu_export` 1 つで守り、5 の 3 つの入口はこの関数だけを通る。
  1. 入力と出力。入力は、要求の識別値と行（S3 の 6 の形）と選んだ群（表示の入口は空）、`plu_export_id` の記録、今の DB だ。2 を通った要求の行に、枠の今の番号を添えた物を「記録の行」と呼ぶ。記録の行は、種類・memory No.・番号・対象キーの配列・照合値を持つ。出力は、決まりを通った品、残す品と理由、そろわない群ごとの結果（元JAN・品と店内コード・結果。今の群と、記録にだけある群）で、使えない回は理由つきで拒む。関数は何も書かない。
  2. 使えない回。次のどれかなら `BizError::PluExportStale` を理由つきで返す。記録が無い（復元の後）。識別値が記録と違う（後から準備した）。行の枠が無いか、`reserved`・`active` でない（全枠照合で予約が外れた）。要求が記録と違う。要求が記録と違うとは、要求の行に枠の今の番号を添えて S3 の 6 と同じに求めた照合値が記録と違う（別の回の行を混ぜた、行を落とした・変えた）か、確定の `confirmed_groups` に記録の群に無い元JAN があることだ。同じ内容を準備し直した後に、新しい識別値と前の回の同じ行を送る要求は、行が同じなので受ける。CMD は理由によらず `plu_export_stale` を返す。
  3. 品の行。記録の行の対象キーに載る品のうち、今も対象（`plu_target=1`・未廃番）の品を判定する。まず、今の DB から、その品に今要る行を S3 の 1〜3 で作り直す（割当の照合と番号の検査を含む。枠は取らない）。作り直した行のどれにも、種類・番号・対象キーの配列が同じ記録の行があり、その行の memory No. で作った 11 列の hash が記録の照合値と同じなら、その品は行を通る。対象キーの配列まで比べるのは、11 列に商品キーが入らないからだ。比べないと、保存の後に元JAN を入れ替えた 2 品が、互いの行で通ってしまう。行を 1 つも作れない品（今の準備なら要修正にする品）は通らない。
     通らない品は、理由つきで残す。記録に同じ番号の行があり、その 11 列が今その番号に要る行と違うときは、今のまま扱う。記録の行の対象キーの最小と今その行を作る品が違えば `representative_changed`、同じなら `content_changed` で、反映済みの品も未反映に戻す。今の品から 11 列を作れないとき（名称を PLU の文字コードで表せないとき）も、11 列が違うと見る。ほかの通らない品は `row_missing` だ。その番号の行が記録に無い品、行はあっても種類か対象キーの配列が違う品、行を作れない品がこれに当たる。`row_missing` の品は変えず、未反映のときだけ結果に載せる。2 つの理由に当たる品は、11 列が違う側の理由で 1 回だけ返す。
  4. そろわない群。判定する品を含む、今のそろわない群（今の元JAN が同じ対象品が 2 品以上いて、売価か税率が違う群）ごとに結果を返す。群の品のどれかの色の行（その品の個別の行）が記録に無ければ `missing_color_row` だ。店内コードの無い品がいる群と、保存の後に品を足した群がこれに当たる。色の行がそろっていても、記録の `groups` に元JAN と対象キーの配列が同じ群が無いか、色の行のどれかが 3 を通らなければ `row_mismatch` だ。保存の後に売価がそろわなくなった群は、記録に群が無いのでここに入る。ほかは確かめを進めてよい群で、選んだ群か、品が全部記録の `confirmed` にある群は `confirmed`、残りは `not_verified` だ。そろわない群の品は、3 に加えて、群が `confirmed` のときだけ決まりを通る。群の一致は両向きに見る。記録の `groups` にある群が、今の DB から作り直すと同じ形（元JAN と対象キーの配列）で無いときも、その群の品は決まりを通らず、記録の元JAN で `row_mismatch` を返す。保存の後に元JAN を直した品や、対象から外した品がいる群がこれに当たる。記録にだけある群は、消す案内を出した元JAN の登録を、確かめないままレジに残しているかもしれないからだ。今の群と元JAN が同じときは、今の群の結果 1 つにまとめ、品を合わせる。通らない品は群の結果で返し、`remaining_products` には載せない（11 列が違う品を未反映に戻すのは 3 と同じ）。
  5. 3 つの入口。
     - 確定（`confirm_plu_export_saved`）。1 つの TX で、`confirmed_groups` も渡して関数を呼ぶ。決まりを通った品の行の枠を `active` にし、通った品のうち記録の `confirmed` にまだ無い品を反映済みにする。通った品は、元から反映済みだった品も含めて、全部を記録の `confirmed` に足す。`updated_count` は、この呼出しで実際に未反映から外した品の数だ。
     - 保存の直後と再起動の後の表示（新しい読むだけの `check_plu_export_saved`）。関数の群の結果を返し、何も書かない。画面は群の一覧と消す案内をこれだけから作り、`getProduct` で元JAN を読み直さない。
     - 確定の再送。同じ要求を同じ command に送る。記録の `confirmed` にある品は、判定はするが外し直さない。だから、応答を失った後の再送も、翌日の照合の後の再送も、その後に生じた未反映を外さない。元から反映済みだった品も `confirmed` に足すのは、その品が翌日の照合で未反映に戻ったときに、再送が外してしまわないためだ。
  6. 記録を書くのは、準備（置き換え）・確定（`confirmed` に足す）・復元（消す。71 §71.7 手順 6a の 4）だけだ。汎用の設定の更新（`biz/system_service.rs` の `upsert_setting`）は、`SNAPSHOT_UNRECORDED_CODES_KEY` と同じに `PLU_EXPORT_ID_KEY` を拒む（38 §38.3）。
- S5 BIZ-04 の全枠照合（33 §16.3、33 §16.2 の「対象の商品」）。`import_plu_register_snapshot` の中の `has_target_product`・`mark_target_products_dirty`・`validate_plu_jan` を、「その番号の行を今出す商品」（S3 の 1 か所で求める）で判定する形に替える。個別の行ならその品、そろう群の元JAN の行なら群の対象品だ。そろわない群の元JAN の枠には対象の商品が無いので、レジで消して空になっても品を未反映に戻さない。`has_target_product`・`mark_target_products_dirty` は BIZ に直に書いた SQL なので、書き換えるついでに `db/product_repo.rs` へ移す。発番待ちを解く処理（`release_issue_wait` から `instore_code::resume_issue_after_restore`、①）は変えない。
- S6 BIZ-04 の未反映の一覧と待ち（33 §16.6.1、41 §17.6）。`list_plu_dirty` と CMD の `ProductResponse`（`cmd/plu_export_cmd.rs`）に販売番号を足し、そろう群の品にだけ元JAN の行の番号も添える。件数は品の数のまま数える。発番待ちと PLU の書出し待ちは店全体の状態で、未反映が 0 件でも返す必要がある。そこで、一覧の行には持たせず、`get_plu_slot_summary` の `PluRegisterSnapshotSummary` に発番待ち（`instore_issue_wait: bool`）を足す。PLU の書出し待ちは、今の照合日時と `has_settlement_no` がそのまま示す。割当不一致は、準備の `excluded` が品ごとに返す。41 §17.6 と 33 §16.6.1 の「一覧が待ちを返す」の文は、この形に直す（S13）。
- S7 BIZ-01（30 §4.4 手順 5a）。`biz/product_service.rs` の `update_product_tracking_plu_rows` が呼ぶ `representative_row` を、S3 の 1 か所の行の形にそろえる（元JAN の行はそろう群だけ）。1f693b71 で `rg -n 'representative_row' src-tauri/src` を流すと、`plu_export_service.rs` の外の呼出しは `product_service.rs` の 1 か所だった。
- S8 CMD と生成（40 §5.3、41 §17.4・§17.6、backlog の「各項目の生成義務」）。
  1. wire。`cmd/plu_export_cmd.rs` の `prepare_plu_export` は `export_id` と行の `row_kind` を返し、`excluded` の理由は生成の enum、割当の拒否は `assignment` で返す。手書きの対応表 `excluded_reason_to_snake_case` と、画面の `formatExcludedReason` の `default` の分岐は消す。`confirm_plu_export_saved` は `export_id`・`prepared_rows`・`confirmed_groups` を受け、`groups` を返す。`product_codes` は行の対象キーの和で決まるので、要求から外す。読むだけの `check_plu_export_saved(export_id, prepared_rows)` を足し、群の結果を返す。`list_plu_dirty` は販売番号の欄を、`get_plu_slot_summary` は `instore_issue_wait` を返す。
  2. 止まった理由。BIZ は理由ごとの `BizError` の variant（`RegisterSnapshotRequired`・`PluExportStale`・`PluNoTargets`・`PluAllExcluded`）で返し、`cmd/mod.rs` の `From<BizError> for CmdError` が同じ名の `CmdErrorKind` の 4 値へ写す。`plu_all_excluded` は、要修正の一覧を `CmdError` の新しい欄 `plu_excluded`（`jan_candidates` と同じ `Option<Box<[T]>>`）で渡す。理由の文は画面だけが持ち、BIZ の `build_all_excluded_message`・`excluded_reason_label` は消す。戻り値の欄でなく `CmdErrorKind` にするのは、4 つとも何も書かずに拒む場面で、TX を戻す `Err` の道（33 §16.1）に乗り、`InstoreIssueWait` と同じ形で画面が `kind` で分けられるからだ。
  3. `CmdError` の大きさと対応表。欄を足すと、`Result<_, CmdError>` が clippy の `result_large_err` に当たる（closure round 2 と round 3 の隔離した検査で 120 byte から 136 byte。この版では未実測）。そこで、`field` と `error_id` を `Option<Box<str>>` にする（同じ検査で、一覧を足しても 120 byte）。値を入れる所は、1f693b71 で `rg -n 'field: Some|error_id: Some' src-tauri/src` を流すと `cmd/mod.rs` の 3 か所だった。`src/lib/invoke.ts` の `CMD_ERROR_KIND` に 4 値を足す（足さないと typecheck が `TS1360` で落ちる）。`CmdErrorKind` は応答だけの値で、`Deserialize` を付けない（40 §5.3）。
  4. 登録と生成。新しい command は `lib.rs` の `generate_handler!` と `collect_commands!` の両方に登録し、`src/lib/bindings.ts` を生成し直す。`docs/architecture/cmd-task-specs.md` の CMD-08 に `check_plu_export_saved` を足す。mock・fixture・traceability を同期する。`src-tauri/src/finite_enum_contract_tests.rs` には、応答だけの `PluExcludedReason`・`PluGroupConfirmOutcome`・`PluRemainingReason` と `CmdErrorKind` の 4 値を `assert_serialize` で、確定の要求に入る `PluRowKind` を往復と `rejects!` で登録する。`check_plu_export_saved` は読むだけだ。画面は保存の直後と復帰の時にその場で呼び、D-052 の invalidation の集合は増やさない。
- S9 UI-08（67 UI-08-D3・D7・D8、§67.7・§67.8.1・§67.9・§67.11）。`src/features/plu-export/PluExportPage.tsx` を次の形にする。
  1. 保存の状態。復帰の状態を version 2 にし、`exportId` と行（種類・memory No.・対象キー・照合の値）を持つ。番号・元JAN・群・`targetProductCodes` は持たない（67 §67.8.1 の「保存しないもの」。群は S4 の関数から読む）。version 1、識別値の欠けた状態、形の違う状態では確定を呼ばず、再準備へ案内し、未反映の一覧を消さない。JSON として読めない状態は消して、通常の画面に戻す（67 §67.11）。
  2. 準備の成功。準備が成功した時点で、保存の前でも、前の保存済みの状態と群の選択を消す（67 §67.7）。そのあと保存を取り消したときと保存に失敗したときは、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」を出し、再保存か書き出し直しへ進める。この後にアプリを開き直しても、前の回の復帰の知らせは出ない。
  3. 群の確認。保存の直後も再起動の後も、`check_plu_export_saved` の結果だけで群を並べる（S4 の 5）。`not_verified` の群には、レジで元JAN の登録を消す案内を、品名と元JAN とともに出し（TD-1168 (2)）、「色の行がすべて照会と合った」「元JAN の登録が無いと確かめた」の 2 つの確かめを置く。両方に印を付けた群だけを `confirmedGroups` に入れる。店内コードの無い品がいる群は、案内も確かめも出さず、その品の品名を挙げて「先に番号入りCSV で店内コードを付けてください」と出す（TD-1505 (1)）。ほかの `missing_color_row`・`row_mismatch` の群も、案内と確かめを出さずに「この群は、今回の書出しでは確かめられません。色の行がそろっていないか、保存の後に商品が変わったためです。もう一度書き出してください。」を出す。消す案内は、`## L3` の「CV17 の写しで元JAN の行だけを消す」が PASS したときだけ残す（67 §67.9）。FAIL なら、案内を出さない形に直す前に owner へ戻す（D-188 の Revisit）。
  4. 確定と結果。確定の要求は、識別値・行・選んだ群の元JAN（`check_plu_export_saved` が返した値）で、番号は送らない。結果は群ごとに出し、`not_verified` の群には品名と、owner へ知らせる案内を出す。`remaining_products` は理由ごとの文で名指す。新しい `row_missing` の文は「今回の書出しに、次の商品に必要な行が入っていなかったため、未反映から外していません。差分をもう一度書き出してください。そのとき『書出しに含めなかった商品（要修正）』に同じ商品が出たら、そこに出る理由を先に直してください。前に保存したファイルは取り込まないでください。」だ。空き枠が無いときのように、書き出し直すだけでは直らない場合があるので、要修正の理由を先に見るよう案内する。
  5. 止まったとき。止まった理由は `CmdErrorKind` の値で分け、文の頭は見ない。`register_snapshot_required` は照合の状態を読み直し、未照合の知らせにまとめる（今の振舞い）。`plu_no_targets` は「PLU書出しが必要な商品はありません。」を出す。`plu_all_excluded` は、要修正の一覧を部分の除外と同じ表で出し、保存へ進まない。`plu_export_stale` は、確定でも表示でも保存済みの状態を消し、再試行の導線を出さずに「この書出しの確認は使えなくなりました。後から別の書出しを準備したか、バックアップから戻したか、レジの登録状況を読んで枠が変わったためです。もう一度書き出してください。」を出す（67 §67.8.1 に戻す直し）。ほかの確定の失敗は、状態を残して再試行できる（67 §67.11）。
  6. そのほか。未反映の商品の欄は、`product.jan_code` でなく販売番号を出す。発番待ち（`instore_issue_wait`）と PLU の書出し待ち（照合待ち）は、別々の知らせで示す。割当不一致の要修正には、`assignment` の番号と原因と、復元の画面への導線を出す。要修正の一覧の上の文は、売価と税率の違いを除く理由から外したので（S3 の 5）、「JANコード・売価・税率に不備がある商品は、商品マスタで修正してください。」を「JANコードに不備がある商品は、商品マスタで修正してください。」に替える。この文を出すのは、JAN の不備（`MissingJan`・`InvalidJanFormat`・`InvalidCheckDigit`）の品が一覧にあるときだけだ。
  7. 部品の分け方。`PluExportPage` の complexity の eslint-disable は、分けずに残す。群の一覧と 2 つの確かめは新しい部品の中に持ち、ページに増える分岐は止まった理由の値の分だけだからだ。分割は backlog の `PluExportPage.tsx` の complexity の項目に残す。
- S12 試験の入力物。`io/l3_fixtures.rs` に②-1 の L3 用の合成の DB と SD の写し（全枠の Z004 を含む）を足す。合成の DB には、そろう群、そろわない群、店内コードの無い品を含むそろわない群、前から元JAN の枠を持つそろわない群を入れる。翌日の写しは、精算回数を 1 つ進め、元JAN の枠と、そろう群の色の枠を 1 つ空にし、8 桁の品の枠に `EEEEEE` 付きの番号を置く。読み戻しの試験で、品ごとの販売番号・枠・群の別が L3 の期待と一致することを固定する。CV17 の写しで確かめる行のために、合成の PLU の file を 2 つ置く。1 つ目は、売価と税率がそろう群の色の行（先頭 `24` の 13 桁）2 行と元JAN の行 1 行だけを持つ。2 つ目は、合成の 8 桁の行 1 行だけを持つ。2 つに分けるのは、8 桁の行が受け入れられなかったときに、1 つ目の確かめを巻き込まないためだ。
- S13 同じ PR の docs の片付け（TD-765 の B）。
  1. 関門と backlog。取り込み先（main）の `docs/Plans.md` の関門 21 の文で、「PLU・紙（②）」を「紙（②-2）」に替え、ほかの完了・未完了の状態は取り込み先のまま保つ。`docs/backlog.md` の②の行と表の下の②の段落は②-2（紙）の分だけを残し、L3 で残った確かめがあれば「残り」として書く。見出しの「②〜④は runtime待ち」は「②-2〜④は runtime待ち」に直す。33 の冒頭の「設計済み・runtime待ち（関門 21 の②）」は実装済みに、`docs/FUNCTION_DESIGN.md` の冒頭の「PLU・紙と…runtime待ち」は「紙と…runtime待ち」に直す。
  2. BIZ・CMD・表の正本。33 §16.2・§16.4・§16.5・§16.6.1 に、欄の名、6 値の除く理由と `assignment`、`PluRowKind`、回の記録の形、S4 の決まりと関数と 3 つの入口、`row_missing`、群の結果の品と店内コードを書く。33 §16.3 の未照合の拒否は `RegisterSnapshotRequired` に直す。41 §17.4 には 4 つの `CmdErrorKind` と `plu_excluded` を書く。41 §17.6 には wire（`check_plu_export_saved`、確定の要求から外す `scanning_code` と `product_codes`、`confirmed_groups`、`groups`、`instore_issue_wait`）と、確定が記録と照らして拒む場面を書き、§17.9 の登録の例に `check_plu_export_saved` を足す。41 §17.7 の「CMDはconfirm時にproduct_codesを中継するだけ」は、識別値・行・選んだ群を中継する形に直す。40 §5.3 に `CmdErrorKind` の値の数、応答だけの値であること、`field`・`error_id` の型を書く。38 §38.3 に `plu_export_id` を拒むことを書く。plu-tables の `app_settings` の節に、記録の形と、書くのは準備・確定・復元だけであることを書く。23 §13.3.1 に、`00000000EEEEEE` は 8 桁に戻さず raw のまま返す 1 行を足す。
  3. 画面の正本。67 §67.4 の手順 7・8 は、`target_product_codes` を復帰の状態に保存する文と「同じ exact product_code set」の文を、識別値と行だけを持つ version 2 の形に直す。67 §67.6 の `PluDirtyProductTable` と `docs/SCREEN_DESIGN.md` の PLU 書出しの「差分対象一覧は商品コード、JANコード」を販売番号に直す。67 §67.7・§67.8・§67.8.1 に、準備の成功で前の状態を消すこと、番号と群を持たない version 2 の形、群を `check_plu_export_saved` から読むことを書き、`get_product` を読む文は消す。67 §67.9 に、TD-1505 (1) の文、2 つの確かめ、確かめられない群の文、`plu_export_stale` と `row_missing` の文、要修正の一覧の上の文（S9 の 6。67 §67.4 の手順 4 が引く文）を書く。67 §67.11 に、止まった理由の値で分けることを書く。
  4. 実機の記録と手順書。`docs/plu-export-and-real-csv-verification.md` の PLU-15 の行に、L3 の CV17 の写しでの取込みの結果を足す。④の確かめは別の行に記録する（分担は「決まったこと」の 1）。`docs/initial-load-runbook.md` の流れ 3 の (e) が backlog の②を参照している所は、PLU-15 の行へ替える。同じ流れの (f) には、L3 で控えた、登録の無い番号を照会したときのレジの表示を、元JAN 未登録の見分け方として書く。書くのは、未登録の表示だと確かめられたときだけだ。

呼出し側の数は次のとおり。1f693b71 で `rg -o 'commands\.(preparePluExport|confirmPluExportSaved|listPluDirty|getPluSlotSummary)\(' src -g '!*.test.*' -g '!bindings.ts'` を数えると、`PluExportPage.tsx` に各 1、`src/features/home/hooks/useHomeSummary.ts` に `listPluDirty` が 1 だった。`ProductResponse` は home の mock（`SummaryCards.test.tsx`・`useHomeSummary.test.tsx`・`HomePage.test.tsx`・`BackupRestorePage.flow.test.tsx`）も使うので、型の変更はそれらにも届く。`confirm_plu_export_saved(` は `biz/plu_export_service.rs` の中に 16 か所ある（同じ版で `rg -c`）。

設計が変わったので、次の表の「変える契約」に当たる既存の試験は期待を直す。どれも削除や弱体化ではなく、直す理由は設計の正本との不一致だ。期待を変えてよい境は、試験の名前でなく、表の「変える契約」と「残す保証」で引く。「影響する試験」は計画を書いた時点で見つけた分で、同じ契約に当たる試験がほかにあれば同じに直す。直した試験は「残す保証」を確かめ続け、表の契約に当たらない期待は変えない（AC1）。準備の結果から要求を作る試験と、画面の試験の mock は、要求と応答の形（`export_id` を足し `product_codes` を外す、version 2 の状態）だけを直す。

| 変える契約 | 影響する試験 | 残す保証 |
| --- | --- | --- |
| 未照合を値で返す（S8 の 2） | `biz/plu_export_service.rs` の `test_prepare_plu_export_req907_requires_snapshot_without_writes`、`export_refused` とその呼出し側。`mnt/restore.rs` の `test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no` と `assert_export_refused`。`PluExportPage.test.tsx` の「REQ-907 / 67 §67.11: prepare が未照合で拒まれたら summary を読み直し…」（mock の error を文の頭から `kind` に替える） | 何も書かずに拒むこと。画面が照合の状態を読み直し、未照合の知らせだけを出すこと |
| 対象 0 件・全部除外を値で返す（S3 の 7、S8 の 2） | `test_prepare_plu_export_req402_empty_returns_validation_error`、`test_prepare_plu_export_req907_all_excluded_message_ties_jan_guidance_to_reason`、`test_prepare_plu_export_req402_fails_when_all_targets_are_excluded_with_details`。`PluExportPage.test.tsx` の「REQ-402 shows JAN correction guidance when all prepared targets are excluded」と「REQ-907 / 67 §67.11: 空き枠の不足だけで書き出せないときは、JAN の確認を案内しない」（mock の error を、`validation` と BIZ の全文から、`plu_all_excluded` と `plu_excluded` の一覧に替える） | 何も書かないこと。品ごとの理由（8/13 桁の形と検査数字を分ける）を返すこと。理由と案内の結び付き（画面の `plu_page_stops` が持つ）。空き枠の不足だけなら JAN の修正を案内しないこと |
| 理由の値を生成の enum で返す（S8 の 1） | `PluExportPage.test.tsx` の「REQ-402 falls back for unknown excluded reason」。`default` の分岐を消すので、生成の全値で表を描き、値ごとの文が出ることの確かめに替える | どの理由でも表に文が出ること。足りない値は `Record<PluExcludedReason, string>` の型で typecheck が拒む |
| 8/13 桁の番号（S1・S2） | `io/z004_parser.rs` の `test_parse_plu_register_snapshot_req907_normalizes_only_register_padding`（`12345678EEEEEE` は `12345678`、`00000000EEEEEE` は raw を足す）。`test_import_plu_register_snapshot_req907_reconciliation_table` の 8 桁の行（対象の商品の無い番号は external）。`test_restore_then_stale_sd_req907_does_not_free_register_slot`（枠に残る番号が 8 桁）。`test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan`（有効な JAN-8 は書き出す） | 14 桁の全ゼロだけを空にすること。表のほかの行。復元の後の古い SD で枠を空けないこと。全桁 0 と検査数字違いを除くこと |
| 販売番号ごとの行（S3） | `test_prepare_plu_export_req907_shared_jan_partial_change_excluded_in_diff_and_full`（各色の行を出し、元JAN の行を出さない）。`test_prepare_plu_export_req402_deduplicates_same_jan_and_confirm_clears_group`（色別の行と元JAN の行）。`seed_demo.rs` の `test_seed_req402_supports_plu_export_three_bucket_demo`（`GroupPriceMismatch` を `MissingInstoreCode` に替える） | Diff に群の全員を含めること。見本の件数 101・102 と除く 3 品。DEDUP の 2 品は店内コードを持たず元JAN の行 1 行だけで、MISMATCH の 2 品は理由だけが替わる（seed に店内コードは無い） |
| 確定の決まり（S4） | `test_restore_then_confirm_of_pre_restore_export_req907_` で始まる `is_decided_by_row_hash`・`rejects_whole_file_when_product_missing_or_jan_differs`（どちらも `PluExportStale` で拒む）。`test_confirm_plu_export_saved_req402_rejects_invalid_sets_and_rolls_back`（手で組んだ行と変えた行は `PluExportStale`。`product_codes` を外すので集合の検査は無くなる）。`test_confirm_plu_export_req907_activates_reserved_slot_and_is_idempotent`（別の枠は `PluExportStale`）。`test_confirm_plu_export_saved_req402_` で始まる `updates_only_requested_products`・`accepts_target_codes_exceeding_row_limit`・`exported_at_updated`・`operation_log_recorded`（要求を準備から作る）。`test_confirm_plu_export_saved_req907_same_row_after_representative_change_updates_only_current_targets`（代表を廃番にした後に残った品は、今要る行の対象キーが記録の行と違うので、11 列が同じでも `row_missing` で残る。TD-1515） | 復元の前の確定を拒むこと。拒むときは何も変えないこと（書込みを拒む接続で見る）。同じ要求の 2 回目が成功し、件数が 0 のこと。この書出しの外の未反映を外さないこと。行の数の上限を超える品を確定できること。`plu_exported_at` と操作ログ。廃番にした前の代表を変えず、数えないこと |
| 復帰の状態の version 2（S9 の 1） | `PluExportPage.test.tsx` の version 1 の状態を使う 8 本（「keeps a saved pending export recovery state without PLU file bytes」「shows an unparsable saved time of a restored pending export as is」「restores saved pending export after returning to the page」「lets the operator discard a restored pending export and re-export」「clears an invalid saved pending export recovery state」「rejects saved pending export recovery state with non-allowed fields」〈`row_kind` は version 2 で要る欄にする〉「shows the CV17 recovery note as a separate warning alert after save」「shows the CV17 recovery note in the restored pending export alert」）と、復帰の確定の 3 本（「REQ-907 / 33 §16.5（D-160 (5)）: 復帰状態からの confirm で…」「…代表の商品が代わって残した商品は…」「…行が変わっていない商品が外れ…」）。「REQ-907 / §67.8.1: D-117 の前の復帰状態（%s）は schema 不一致として捨てる」の「row_kind を持つ行」の場合（version 2 では `row_kind` が要る欄なので、`row_kind` の無い行と知らない値の行を拒む場合に替える） | file の中身を持たないこと。読めない日時をそのまま出すこと。破棄。不正な状態を消すこと。許さない欄を拒むこと。`overLimitWarning` を持つ形と、照合の値の無い行を拒むこと。CV17 の回復の文を 2 か所に出すこと。残した品を理由ごとに名指すこと |
| 未反映の欄を販売番号に（S9 の 6） | `PluExportPage.test.tsx` の「REQ-402 shows JAN codes in the dirty product table」 | 番号の無い品に「未登録」を出すこと |
| 要修正の一覧の上の文から売価と税率を外す（S3 の 5、S9 の 6） | `PluExportPage.test.tsx` の「REQ-402 places the excluded list above the export content section」と「REQ-907 / 67 §67.9: JAN の不備と空き枠の不足が混ざる一覧では、不備がある商品だけに修正を案内する」（固定の文の期待を S9 の 6 の文に替える） | 要修正の一覧を書出しの内容より上に置くこと。JAN の不備がある品にだけ修正を案内すること。空き枠の不足だけの一覧では商品マスタの修正を案内しないこと（「REQ-907 / 67 §67.9: 空き枠の不足で含めなかった商品には、商品マスタの修正を案内しない（理由は商品ごとの行に出す）」は期待を変えない） |

次の既存の試験は、②-1 の変更が通り道に当たるが、期待を変えずに通す。`test_import_plu_register_snapshot_req907_rolls_back_settings_log_and_slots`、`test_restore_assignment_req907_req402_jan_cleared_product_is_excluded_from_plu_export_with_reason`（元JAN を空にされた品は販売番号が無く `MissingJan` のまま）、`test_confirm_plu_export_saved_req907_` で始まる `counts_only_products_that_were_dirty`・`marks_new_representative_dirty_after_discontinue`・`marks_reflected_group_member_dirty_when_row_changed` の 3 本だ。この 3 本は、S4 の 3 と 5 のまま同じ結果になる。代表を廃番にした 1 本は、残った品の 11 列が記録の行と違うので、今と同じ `representative_changed` だ。

## Acceptance Criteria

次の各項目は、記載した結果がすべてそろえば PASS、それ以外は FAIL。

- AC1 `src-tauri` で `cargo slot test` と `cargo slot clippy --all-targets --all-features -- -D warnings`。下の Test Plan の Rust の試験と、既存の REQ-402・REQ-907 の PLU と全枠照合の試験が通り、clippy が `result_large_err` を出さない。既存の試験の期待を変えたのは、Scope の表の「変える契約」に当たる所だけで、直した試験は「残す保証」を確かめ続けている。
- AC2 repo 直下で `npm run generate:routes`、続けて `npm test`。PLU 書出しと home の試験が、Test Plan の結果に一致する。
- AC3 `src-tauri` で `cargo slot run --bin generate_bindings`、`cargo slot run --bin generate_traceability` と同じ command の `-- --check`、repo 直下で `npm run typecheck` がすべて exit 0。生成し直しで差分が増えない。販売番号の先頭の 0 と null を区別する。`finite_enum_contract_tests.rs` に、S8 の 4 の応答だけの enum と `CmdErrorKind` の 4 値が `assert_serialize` で、`PluRowKind` が往復と拒否で入っている。`src/lib/invoke.ts` の `CMD_ERROR_KIND` に 4 値がある。
- AC4 書出しの file。合成の DB で Full を書き出す。file の `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` の列を文字列のまま並べ替え、重複を残した全行が、試験が合成の入力から別に書いた期待の全行と一致する。期待の行は、S3 の 2・3 の規則で番号ごとに 1 行ずつ書く（そろう群の店内コードの無い品は、自分の行を持たずに元JAN の行に載る）。元JAN の行の名称は代表（商品コードの最小の品）の名称だ。8 桁は埋めずに出る。割当の合わない品・番号の不正な品・空き枠の無い品と、売価か税率がそろわない群の店内コードの無い品は、file に無く、`excluded` に理由の値つきで出る。同じ DB で書き出し直すと、同じ番号は同じ memory No. で、`export_id` は前と違う。
- AC5 確定。売価か税率の違う群 A・B を書き出して保存し、閉じて開き直す。開き直した後の群の結果は A・B とも `not_verified` で、A だけを選んで確定すると、A だけが反映済みになり、B は `not_verified` で未反映に残る。別の試行で、確定の前に書き出し直してから前の回の `export_id` で確定すると拒まれ、A・B とも未反映のままだ。確かめは、同じ DB で表示・確定・開き直し・再送を続ける Rust の `judge_entries` の試験と、`## L3` の「群ごとの確定と再起動」「書き出し直し」の行で行う。
- AC6 docs。`bash scripts/doc-consistency-check.sh` が exit 0・ERROR 0。取り込み先の `docs/Plans.md` の関門 21 の文は、「PLU・紙（②）」が「紙（②-2）」に替わったほかは、取り込み先の版と同じだ。`docs/backlog.md` の `instore-code-d188` の項目が runtime の残りとして挙げるのは、②-2・③・④だけだ。`rg -n 'runtime待ち' docs/function-design/33-biz-plu-export-service.md` が 0 件で、`docs/FUNCTION_DESIGN.md` の runtime待ちの文が PLU を挙げない。

## Design Readiness

この lane の着手は owner が 2026-12-15 に承認した（回答台帳 TD-1493）。2026-12-16 に owner が②を 2 本に分け（TD-1511）、この packet は②-1 のレジ・PLU を持つ。設計の正本は D-188、33 §16.2–16.6、25 §12.2–12.3、23 §13.3.1、38 §38.3、40 §5.3、41 §17.4・§17.6・§17.7、67 UI-08-D3・D7・D8・§67.4・§67.7・§67.8.1・§67.9・§67.11、plu-tables の `app_settings` の節、71 §71.7 手順 6a の 4・6、30 の BIZ-01-D1・§4.3・§4.4 手順 5a。これらは設計の lane（PR #343）で正本に入り、①（PR #350）が一部を実装した。②-1 の範囲は、設計計画の契約 4 と、その Ledger の 6・12・TD-1168 (2)・制約の行（②の入口）のうち、レジ・PLU の分だ。

今の code と照らすと、①で入っていた分は、店内コードの欄・採番・予約、`is_valid_sales_number`、`check_instore_assignment`（`cfg_attr(not(test), expect(dead_code))` で、②-1 が最初の呼出し側になる）、全枠照合の TX の中での発番待ちの解除（33 §16.3）、復元で `plu_export_id` を消すことだ。まだ無い分は、Scope の S1〜S9 の全部だ。準備と確定は今も 13 桁の `jan_code` で群を作って 1 行にまとめ、売価か税率の違う群を除外している（`GroupPriceMismatch`）。`PluExcludedReason` は serde を持たず、CMD の手書きの表で文字列にしている。画面は未照合の拒否を、文の頭（`message.startsWith("register_snapshot_required")`）で見分けている。

設計の空きと、この計画での扱いは次のとおり。どれも技術の詳細か、owner が決めた振舞いの書き写しなので、計画で決めて正本へ書く（S13）。

- 確定の決まりの守り方。33 §16.5 は識別値の照合と群の確定を決めているが、今回の行との結び付き方と、品を外す条件がその品のどの行に掛かるかが無い。owner が決まりを 1 つに決めたので（下の「決まったこと」の 4）、それを関数 1 つで守り、記録を既にある `plu_export_id` の 1 行に置く（S3 の 6、S4）。migration も新しい表も要らない。絶対の保証は「今の DB から書き出し直せば行か群が変わる品を、前の記録のまま反映済みにしない」で、許す組と拒む組は Test Plan の表にある。
- 止まった理由の値。67 §67.11 は理由の値で分けると決めているが、wire に値が無い。`CmdErrorKind` の 4 値にする（S8 の 2。理由はそこに書いた）。
- 待ちの返し方。41 §17.6 は、未反映の一覧と準備が発番待ち・PLU 書出し待ちを返すと決めているが、未反映が 0 件のときに返す行が無い。どちらも店全体の状態なので、`get_plu_slot_summary` に持たせる（S6）。
- 再起動の後の番号と群。67 §67.8.1 は `getProduct` の今の値を確定の要求に入れると決めているが、サーバーも今の商品と比べるので何も確かめず、元JAN を直した後には違う番号を消す案内も出しうる。番号と群は要求と画面の状態から外し、S4 の関数が記録と枠から決める。41 と 67 を同じ PR で直す。
- 67 §67.12 は、PLU の file の値の形を変える PR に CV17 とレジの実機の L3 を求める（D-168 の改訂）。②-1 は 8 桁と先頭 `24` の番号を出すので当たる。②-1 と④の分担は、下の「決まったこと」の 1 にある。

### 決まったこと（owner の答え）

起票の時点の 4 つの問いの答え（2026-12-15、回答台帳 TD-1496）と、その後の答えのうち、②-1 に当たるものは次のとおり。前の答え（TD-1160・TD-1168 (2)・TD-1171 (3)・TD-1171 (4)、いずれも 2026-12-08）の原文は回答台帳にある。紙に当たる答え（TD-1496 の 1 と 3、TD-1498・TD-1499・TD-1501・TD-1502・TD-1504・TD-1505 (2)、Q-119）は、②-2 の計画が持つ。

1. 実機の確かめの置き場（TD-1496 と、前の答えの TD-1171 (3)・(4)、TD-1168 (2)）。前の答えに当たる確かめは④のままにし、②-1 に二重に置かない。実在の品をレジでその場の登録で読み、取り消して読み直す確かめは予行の日（TD-1171 (3)）、8 桁をレジで照会する確かめは名指しの 1 品で導入の夜（TD-1171 (4)）に行う。値段と税率がそろう群は元JAN の行を書き続け、違う群はレジで元JAN の登録を消す案内を出す（TD-1168 (2)、S3・S9）。前の答えに当たらない 2 つは、②-1 の Ready の前の `## L3` に置く。1 つは、SD の写しと CV17 で、先頭 `24` の行と 8 桁の行を取り込めるか、元JAN の行だけを消して色の行が残るかを確かめることだ（レジへは書かない）。もう 1 つは、店のレジで登録の無い番号を照会し、出た表示を控えることだ。証跡も同じ分担で残す。②-1 の L3 の記録に書くのは、CV17 の写しへの取込みと、登録の無い番号の照会の表示までだ。レジの SD の設定の読込み、実在の品の紙の読取り、8 桁の照会は④の行に記録し、②-1 の PASS をそれらの PASS に数えない。
2. 古い色違いの群で店内コードの無い品（TD-1496、TD-1505 (1)）。売価か税率がそろわない群なら、「店内コードがまだありません」の理由で要修正にし、番号入りCSV の準備へ案内する（S3）。その群には、元JAN を消す案内も群の確かめも出さず、その品の品名を挙げて「先に番号入りCSV で店内コードを付けてください」と出す（S9）。
3. ②の分け方（TD-1511、2026-12-16）。②を②-1 レジと②-2 紙の 2 本に分け、②-1 をこの PR #391 に残す。
4. 確定の決まり（TD-1515、2026-12-16）。確定できるのは、今の DB から書出しを作り直したときに、その品の行がキーまで含めて保存した記録と同じ品だけにする（S4）。代表を廃番にした後に残った品を、11 列が同じなら確定していた今の振舞いは、この決定で変わる（Scope の表の「確定の決まり」の行）。
5. 照会の前に番号を確かめる資料（TD-1516、2026-12-16）。登録の無い番号を照会する確かめのために、店のレジの SD へ設定を書き出さない。今の登録と合うと確かめられる手元の写しを使う（`## L3`）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
| --- | --- | --- | --- | --- |
| 設計計画の契約 4（販売番号の 1 行・1 枠）、TD-1156・TD-1172、REQ-402 | 30 §4.3・BIZ-01-D1（検査を別々に実装する）、33 §16.4 手順 2・6、25 §12.3 b | S1・S3 | sales_number_rows、format_8_13 | L3「PLU 書出し」 |
| TD-1168 (2)、D-028、D-117 (1)（条件付き元JAN の行、そろわない群、元JAN の登録を消す案内） | 33 §16.4 手順 3、§16.6、67 UI-08-D8・§67.9 | S3・S7・S9 | sales_number_rows、dirty_tracking、plu_page_groups | L3「PLU 書出し」「CV17 の写しで元JAN の行だけを消す」 |
| TD-1496・TD-1505 (1)（店内コードの無い品の除外の理由と、その品を含む群の案内） | 33 §16.2・§16.4・§16.5、67 §67.9 | S3・S4・S9 | sales_number_rows、export_judge、plu_page_groups | L3「PLU 書出し」「群ごとの確定と再起動」 |
| 71 §71.7 手順 6a の 6（割当の照合を②に渡す）、①の `check_instore_assignment` | 30 §4.3、33 §16.2・§16.4、67 §67.9 | S3・S4・S9 | assignment_gate、export_judge | 非対象（自動試験） |
| 33 §16.4 手順 4・5、SPEC-PLS-D3〜D5（枠の採用） | 33 §16.4、plu-tables | S3 | slot_adoption | 非対象（自動試験） |
| 33 §16.5 の確定の決まり（回の記録・品・群・再送）、UI-08-D7、TD-1168 (2)、TD-1515 | 33 §16.2・§16.4・§16.5、plu-tables の `app_settings` の節、38 §38.3、41 §17.6、67 §67.7・§67.8.1・§67.9、71 §71.7 手順 6a の 4 | S3・S4・S8・S9 | export_judge、judge_entries、export_record_guard、plu_page_recovery、plu_page_groups | L3「群ごとの確定と再起動」「書き出し直し」 |
| 67 §67.11 の止まった理由の値（文の頭で分けない） | 33 §16.3・§16.4・§16.5、40 §5.3、41 §17.4・§17.6、67 §67.8.1・§67.11 | S3・S4・S8・S9 | plu_page_stops、plu_page_recovery、wire_roundtrip | 非対象（自動試験） |
| 23 §13.3.1、33 §16.3（8 桁の枠と、対象の商品の無い枠） | 23 §13.3.1、33 §16.2・§16.3 | S2・S5 | snapshot_jan8、snapshot_by_sales_number | L3「翌日の締めの照合」 |
| 33 §16.6.1、41 §17.6（未反映の一覧と待ちの別） | 33 §16.6.1、41 §17.6、67 §67.9 | S6・S9 | dirty_list、plu_page_groups | L3「PLU 書出し」 |
| 30 §4.4 手順 5a（商品の変更で群の行を比べる） | 30 §4.4、33 §16.6 | S7 | dirty_tracking | 非対象（自動試験） |
| 67 §67.12（PLU の file の値の形を変える PR の実機の確かめ）、TD-1496、TD-1516、TD-1171 (4) | 67 §67.12、`docs/plu-export-and-real-csv-verification.md` PLU-15、`docs/initial-load-runbook.md` 流れ 3 の (e)・(f) | S12・S13 | l3_fixtures（②-1 の組） | L3「CV17 の写しで元JAN の行だけを消す」「店のレジで登録の無い番号を照会」。④の分は「決まったこと」の 1 |
| backlog の「各項目の生成義務」、D-052 の C14・C18 | 40 §5.3、41 §17.9、`docs/architecture/cmd-task-specs.md` CMD-08、`src/lib/invalidation-contract.ts` | S8 | wire_roundtrip | 非対象（自動試験） |
| TD-765 の B | `docs/Plans.md` 関門 21、`docs/backlog.md` `instore-code-d188` | S13 | AC6 の `rg` と doc-consistency-check | 非対象 |

## Test Plan

Test Name は試験の組だ。Rust の試験は `test_<組>_req<NNN>_` で始め、frontend の試験は名前に組と REQ を入れ、`rg` で引けるようにする。実名は実装の PR で決める。入力・境界の出所は [設計計画の Test Plan](2026-12-08-instore-code-design.md#test-plan) の②の行（「群ごとの PLU 確定（②）」）と、backlog の②の行だ。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
| --- | --- | --- | --- | --- |
| 33 §16.4 手順 2・3・6 | 群の一部の値段で元JAN を書く・行が重なる・余分な行を出す | Rust 境界 | sales_number_rows | 単独の 13 桁の品、JAN-8 の品、元JAN の無い品、売価と税率のそろう群（赤・青と、店内コードの無い白）、そろわない群（緑・黄と、店内コードの無い黒）を Full で書き出す。file の番号の列を文字列のまま並べ替え、重複を残した全行が、試験が別に書いた期待の全行と一致する。元JAN の行の名称は代表（商品コードの最小の品）の名称だ。元JAN の行の対象キーは赤・青・白で、白は自分の行を持たない。`target_product_codes` に重なりが無い。黒は `MissingInstoreCode` で、文の案内は画面が持つ。Diff で黄だけを未反映にすると、緑の行も含まれる。売価だけを変えた入力と税率だけを変えた入力の、どちらでも群はそろわない側になる。そろう群の判定を外す、白の行を元JAN と同じ番号で別に足す、のどちらの一時の変更でも落ちる。 |
| 25 §12.3 b、TD-1156、BIZ-01-D1 | 8 桁を書けない・不正を通す | IO 往復 | format_8_13 | 8 桁（先頭 0 を含む）と 13 桁の有効な番号が、同じ 11 列・CP932 で埋めずに出る。全桁 0 の 8 桁・13 桁、検査数字違い、7 桁・9 桁、英字は `InvalidScanningCode`。照合の値は file の行と同じ byte 列から作る。IO の検査数字は、BIZ-01-D1 の例を IO の試験に別に置いて確かめる（EAN-13 の `4901234567887` は通り、`4901234567890` は拒む。EAN-8 の `96385074` と `49123456` は通る）。`biz/jan_code.rs` とその試験は変えない。検査を 13 桁だけに戻す一時の変更でも、8 桁の重みを 13 桁と同じ向きにする一時の変更でも落ちる。 |
| 71 §71.7 手順 6a の 6 | 割当の合わない番号を書く・原因を渡せない | Rust＋合成の復元 | assignment_gate | 予約の欠落した品と、割当の合わない品を合成で別々に作る。準備は 2 品とも `AssignmentMismatch` の要修正にし、`assignment` にその品のキー・番号・原因（`reservation_missing`・`mismatch`）が入る。ほかの品は書き出す。予約と商品は変えない。準備で照合を飛ばす一時の変更で落ちる。 |
| 33 §16.4 手順 4・5 | external を横取りする・枠がずれる・元JAN の行を欠く | Rust 状態の遷移 | slot_adoption | 同じ販売番号の管理枠があればそれ、無ければ同じ番号の最小の external を採用、無ければ最小の free を予約する。新しく付けた店内コードは、別の番号の external を使わない。個別の行の空きが無ければその品だけ `NoFreeSlot`。そろう群の元JAN の行だけが空きを取れなければ、群の対象品が全部 `NoFreeSlot` になり、群のどの行も file に無く、色の行の既存の枠は保たれる。同じ DB で準備し直すと同じ memory No.。既存の `test_prepare_plu_export_req907_adopts_min_external_before_free` と `test_prepare_plu_export_req907_uses_min_free_and_sticky_allocation` の保証を引き継ぐ。 |
| 33 §16.5 の確定の決まり、TD-1515 | 別の品に書いた行・載せていない行・前の回の行で確定する、記録に無い群の色を照会なしで確定する | Rust 状態の遷移・負の試験 | export_judge | 下の表の組を、関数を直に呼んで確かめる（再送の 2 行は、確定が記録を書いた後の結果なので、judge_entries が入口から確かめる）。拒む組は `PRAGMA query_only` の接続でも、書込みの error でなく `PluExportStale` の表の理由が返り、商品・枠・`plu_dirty`・記録が前と同じだ。DB を閉じて開き直しても、同じ組は同じ結果になる。行の対象キーの配列を比べない、今の群を記録の群と比べない、記録にだけある群を見ない、群の判定を色の行の一部だけで決める、照合値をキーの連結で作る、のどの一時の変更でも表のどれかの行で落ちる。 |
| 33 §16.5 の 3 つの入口 | 読むだけの入口が書く、確定が関数の結果と違う品を変える、再送でその後の未反映を外す、入口ごとに別の判定をする | Rust＋CMD 状態の遷移 | judge_entries | 同じ合成の DB で、3 つの入口を続けて呼ぶ。まず `check_plu_export_saved` を `PRAGMA query_only` の接続で呼ぶ。書込みの error にならずに群の結果が返り、呼出しの前後で商品・枠・`plu_export_id` の記録が同じだ。次に群 A だけを選んで `confirm_plu_export_saved` を呼ぶ。変わった品は、同じ入力で関数を直に呼んだ結果の「通った品」と同じで、ほかの商品と枠は前と同じだ。続けて DB を閉じて開き直し、表示の入口を読み直すと、A は `confirmed`、B は `not_verified` だ。最後に、表の再送の 2 行を入口から確かめる。確認の前の状態が違う 2 品（未反映の品と、元から反映済みの品）のどちらも、翌日の照合で未反映に戻った後の再送で外れない。表の「全品の元JAN を直す」と「店内コードを付ける」の組は、表示の入口も `row_mismatch`・`missing_color_row` を返し、消す案内を出してよい結果にならない。古い回（記録が無い、識別値が違う、枠が変わった）は、確定の入口を `PRAGMA query_only` の接続で呼んでも `PluExportStale` が返り、何も変わらない。表示の入口が 1 行でも書く、確定が関数の結果と違う品を外す、元から反映済みの品を `confirmed` に足さない、表示か確定の一方で関数を呼ばずに群を作る、のどの一時の変更でも落ちる。 |
| 38 §38.3、33 §16.5 の記録を書く所 | 準備・確定・復元の外から記録を変える | Rust | export_record_guard | 既存の `test_upsert_setting_req907_refuses_observed_numbers_written_only_by_reconcile_and_restore` に `plu_export_id` を足し、`upsert_setting` が拒んで行を書かない。拒否の条件から `PLU_EXPORT_ID_KEY` を外す一時の変更で落ちる。 |
| 23 §13.3.1 | 8 桁の枠を別の番号と見る | IO 境界 | snapshot_jan8 | `12345678EEEEEE` は `12345678`、`01234565EEEEEE` は先頭の 0 を保った `01234565`、素の 8 桁はそのまま、14 桁の全ゼロだけが空、`00000000EEEEEE` と `123456789012EE` は raw のまま。8 桁の戻しを外す一時の変更で落ちる。 |
| 33 §16.3、§16.2 の対象 | 消した元JAN の枠で群を未反映に戻す | Rust 状態の遷移 | snapshot_by_sales_number | 同じ売価と税率の A・B の群を書き出して確定する（元JAN の枠は active）。一括値上げで A だけを上げ、両方の色の行を確定する。翌日の全枠照合が新しい精算回数で `Refreshed` を返したことを先に確かめる。そのうえで、元JAN の枠が空でも A・B は未反映に戻らない。そろう群の色の枠が空なら、その品だけが未反映に戻る。8 桁の品の枠に `EEEEEE` 付きの観測があれば、同じ番号として保つ。判定を `jan_code` の一致に戻す一時の変更で落ちる。 |
| 33 §16.6.1、41 §17.6 | 未反映の一覧が番号を取り違える・待ちを返せない | Rust＋CMD | dirty_list | 各品に販売番号が付き、そろう群の品にだけ元JAN の行の番号が付く。件数は品の数で、元JAN の行を数えない。`get_plu_slot_summary` の `instore_issue_wait` は、未反映が 0 件のときも発番待ちの有無と一致する。 |
| 30 §4.4 手順 5a | 群の行の変化を見逃す | Rust | dirty_tracking | そろう群の代表を廃番にすると、新しい代表が未反映になる。1 品の売価を変えて群がそろわなくなると、その品は未反映になり、次の Diff に群の全員が入る。既存の `test_toggle_discontinue_req907_marks_new_representative_dirty_when_row_changes` と `test_update_product_req907_untarget_marks_new_representative_dirty_when_row_changes` の保証を引き継ぐ。 |
| 67 §67.7・§67.8.1 | 再起動で確定を失う・古い回で確定する・前の選択が残る | 画面 | plu_page_recovery | 保存の後に画面を作り直すと、version 2 の状態から `check_plu_export_saved` を呼んで群を出し、確定できる。要求に `exportId`・行・選んだ群の元JAN が入り、番号は入らない。保存した状態に番号・元JAN・群は無い。version 1、`exportId` の欠け、形の違う状態では確定を呼ばず、再準備へ案内し、未反映の一覧を消さない。読めない JSON は消して通常の画面になる。群 A を選んだ後に B を準備して保存を取り消すと、A の状態と選択が消え、S9 の 2 の文が出る。B の保存に失敗した後に作り直しても、A の復帰の知らせは出ない。表示でも確定でも `plu_export_stale` なら状態を消し、再試行の導線を出さずに S9 の 5 の文を出す。ほかの確定の失敗では状態を残して再試行でき、成功と「破棄して再書出し」で消える。 |
| 67 §67.9、UI-08-D8 | 選んでいない群を送る・確かめの片方だけで送る・違う元JAN を消す案内を出す | 画面 | plu_page_groups | 保存の直後も再起動の後も、群の一覧と消す案内を `check_plu_export_saved` の結果だけから作り、mock の `getProduct` は呼ばれない。S9 の 3 のとおり、`not_verified` の群にだけ案内と 2 つの確かめが出て、両方に印を付けた群だけを `confirmedGroups` で送る。店内コードの無い品を含む群と、ほかの `missing_color_row`・`row_mismatch` の群は、案内と印の欄が無く、それぞれ S9 の 3 の文が出る。結果では、`not_verified` の群に品名と owner へ知らせる案内を出し、`row_missing` の品を S9 の 4 の文で名指す。未反映の欄は販売番号を出す。発番待ちと照合待ちは別々の知らせで出る。 |
| 67 §67.11 | 文の頭で止まった理由を取り違える | 画面 | plu_page_stops | 4 つの `kind` が S9 の 5 のとおりに分かれ、同じ文で `kind` だけが違う 2 つの失敗が別の案内になる。`register_snapshot_required` では汎用の失敗欄と再試行を出さない。`plu_all_excluded` では保存の画面を開かない。表の理由の文は値ごとに分かれ、`MissingInstoreCode` は番号入りCSV へ、`AssignmentMismatch` は `assignment` の番号と原因とともに復元の画面へ案内する。部分の除外では表と保存が両方出る。商品マスタの修正を案内する文（S9 の 6）は、JAN の不備の品があるときだけ出て、空き枠の不足・店内コードなし・割当不一致だけの一覧には出ない。ホームの未反映の数は、一覧の件数（0 件を含む）と同じだ。 |
| 生成義務、D-052、40 §5.3 | wire の取り違え・`CmdError` が大きすぎる | serde＋生成 | wire_roundtrip | 販売番号の先頭の 0 と null を往復で保つ。確定の要求の `PluRowKind` は往復し、知らない値を serde が拒む。応答だけの enum（`PluExcludedReason`・`PluGroupConfirmOutcome`・`PluRemainingReason` と `CmdErrorKind` の 4 値）は `assert_serialize` で値を固定し、`CMD_ERROR_KIND` の対応表に 4 値が無いと typecheck が落ちる。`plu_excluded` は `plu_all_excluded` のときだけ値を持つ。clippy が `result_large_err` を出さない。新しい command が両方の登録にある。準備と確定の後に C18・C14 の query が古くなる。 |
| L3 の入力物 | L3 の期待と DB がずれる | 合成の物の読み戻し | l3_fixtures（②-1 の組） | 合成の DB と SD の写しから、各品の販売番号・群の別・枠・照合の後の状態が L3 の表の期待と一致する。CV17 の写しで使う 2 つの PLU の file は、1 つ目が先頭 `24` の色の行 2 行と元JAN の行 1 行、2 つ目が 8 桁の行 1 行だけで、どちらも 11 列・CP932・CRLF で、検査数字が合う。 |

### 確定の決まりを守る関数の組（export_judge）

S4 の関数に、組ごとに今の DB と要求を渡したときの結果だ。「拒む」組は `PluExportStale` の理由を、ほかの組は通った品・残す品・群の結果を見る。品の名は、そろう群 G（赤が代表、青）と、売価か税率のそろわない 2 品の群 A・B を使う。断りが無ければ、どの品にも店内コードがある。

| 組（準備と保存の後に起きたこと） | 関数の結果 | 出所 |
| --- | --- | --- |
| 復元の後に、復元の前の回の要求を送る | 拒む（記録が無い） | 71 §71.7 手順 6a の 4、既存の復元の 2 本 |
| 準備 1、準備 2 の後に、準備 1 の識別値と行を送る | 拒む（識別値が違う） | 33 §16.5 |
| 同じ内容を準備し直した後に、前の識別値を送る | 拒む（識別値が違う） | 33 §16.4（同じ内容でも新しい識別値） |
| 準備 2 の識別値に、準備 1 の内容の違う行を混ぜる | 拒む（要求が記録と違う） | S4 の 2 |
| 行を 1 つ落とす、行の中のキーを重ねる、行を別の枠にする | 拒む（要求が記録と違う） | S4 の 2、既存の `test_confirm_plu_export_req907_activates_reserved_slot_and_is_idempotent` |
| 対象キーが `A`・`BC` の記録に、11 列が同じで `A`・`B`・`C` の行を送る | 拒む（要求が記録と違う） | S3 の 6 |
| 保存の後の全枠照合で、予約中の枠に別の番号が入った（`reservation_dropped`） | 拒む（枠が変わった） | 33 §16.3・§16.8 |
| 記録の群に無い元JAN を選んで確定する | 拒む（要求が記録と違う） | 33 §16.5 |
| 同じ内容を準備し直した後に、新しい識別値と前の回の同じ内容の行を送る | 受ける。行が同じなので、どちらの回の写しかを区別しない | S4 の 2 |
| 単独の 13 桁・JAN-8・元JAN の無い品と G を Full で書き出す | 全部通る。赤・青は、自分の行と元JAN の行の両方が記録と同じだ | 33 §16.4 |
| 店内コードの無い単独品 P・Q（名称・売価・税率・部門が同じで、元JAN が違う）を Full で書き出す。保存の後に、商品CSV の上書きで 2 品の元JAN を入れ替える | P も Q も `row_missing` で残る。今の番号の行は記録にあり 11 列も同じだが、対象キーが相手の品だ | TD-1515、30 §4.4 手順 5a、33 §16.6 |
| 赤も青も未反映の G を Full で書き出す（そろっているので、記録の群は空）。保存の後に青だけを値上げし、群を選ばずに確定する | 赤も青も通らない。今の群は記録に無いので `row_mismatch` で、消す案内を出してよい結果にならない | TD-1515、TD-1168 (2)、33 §16.5 |
| 保存の後に、G へ売価の違う色を足す | 赤も青も通らない。足した色の行が記録に無いので、今の群は `missing_color_row` だ。足した色は記録に無いので触らない | TD-1515、33 §16.5 |
| 保存の後に、G へ同じ売価と税率の品を足す（商品コードは赤より大きい） | 赤も青も通らず、未反映なら `row_missing` で残る。今要る元JAN の行は対象キーが 3 品で、記録の行は 2 品だ。足した品は触らない | TD-1515 |
| 店内コードの無い 2 品のそろう群（行は元JAN の行だけで、2 品の 11 列は同じ）を書き出す。保存の後に代表を廃番にする | 残った品は通らず、`row_missing` で残る。今要る行は対象キーがその品だけの個別の行で、記録の行は 2 品の元JAN の行だ。廃番にした品は変えない | TD-1515、Scope の表の「確定の決まり」の行 |
| 差分で赤だけが未反映（赤の行と G の元JAN の行）。保存の後に青の名称を変える | 赤は通る。青は自分の行が記録に無いので `row_missing` で残る | S4 の 3 |
| 青の個別の行だけ空き枠が無かった（準備では `NoFreeSlot`） | 赤は通る。青は未反映なら `row_missing` で残る | 33 §16.4 手順 5 |
| G に店内コードの無い白もいる（白は元JAN の行にだけ載る）。保存の後に白に店内コードを付ける | 白は `row_missing` で残る。赤・青は通る | S4 の 3 |
| Full の後に、青の名称だけを変える（代表は赤） | 赤は通る。青は `content_changed` で 1 回だけ残り、`updated_count` は 1 | 33 §16.5 |
| 店内コードの無い単独品の JAN を、保存の後に直す | `row_missing` で残る | 33 §16.6 |
| 確定の後に応答を失い、同じ要求を送り直す | 通った品を外し直さず、`updated_count` は 0。確定した群は `confirmed` | S4 の 5 |
| G の赤が未反映、青が元から反映済みのときに Full で書き出して確定する（`updated_count` は 1）。翌日の照合で赤も青も未反映に戻った後に、同じ要求を送り直す | 赤も青も未反映のままで、`updated_count` は 0 | S4 の 5、33 §16.3 |
| A だけを選んで確定する | A は `confirmed`、B は `not_verified` で未反映のまま | AC5 |
| 群を選ばずに表示の入口から読む | A・B とも `not_verified`（消す案内を出してよい） | S4 の 4・5 |
| 保存の後に、A の 1 品の売価を変える（群はそろわないまま） | A は `row_mismatch` | 33 §16.5 |
| 3 品のそろわない群の 1 品の元JAN だけを、ほかの品に無い番号へ直す（店内コードは同じで、その品の 11 列は変わらない） | 残った 2 品の群は、対象キーの配列が記録の群と違うので `row_mismatch`。直した品も、記録の群が今は同じ形で無いので通らない。3 品とも未反映のまま | TD-1515、33 §16.5 |
| 2 品の群 A の 1 品の元JAN だけを、ほかの品に無い番号へ直す | A は今は群でないが、記録に群があるので `row_mismatch`。2 品とも、自分の行が記録と同じでも未反映のまま | TD-1515、S4 の 4 |
| 保存の後に、A の全品の元JAN を同じ新しい番号へ直す | 今の群（新しい元JAN）は記録に無く、記録の群（前の元JAN）は今は無いので、どちらも `row_mismatch`。消す案内を出してよい結果にならない | 33 §16.5、S4 の 4 |
| A に店内コードの無い品がいる | A は `missing_color_row`。その品は店内コードが空で返る | TD-1505 (1) |
| 上の品に、保存の後に店内コードを付ける | A は `missing_color_row`。その品は店内コードありで返る | 33 §16.5 |

## L3

表の最初の 4 行は、隔離した Windows で、開発の build と S12 の合成の物を使う。残りの 2 行は 67 §67.12 の実機の確かめで、②-1 の Ready の前に owner か管理者が行う（TD-1496）。どの行も、操作をして記載の結果がすべてそろえば PASS、それ以外は FAIL。

| 画面 | 到達手順 | 合格の形 |
| --- | --- | --- |
| PLU 書出し | 合成の SD の写しを「売上データ取込み」の「SD から読む」で読み、取り込まずに「PLU書出し」を開く。「全件を書き出す」で保存し、保存した file をメモ帳で開く | 上部に「レジの登録状況: …（売上データ取込みで SD を読んだとき。精算 {n} の締め）」が出る。file の `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` の列に、合成の各品の販売番号が 1 行ずつあり、8 桁は 8 桁のまま、先頭の 0 も残っている。売価と税率がそろう群だけ元JAN の行がある。割当の合わない品と、売価か税率がそろわない群の店内コードの無い品は file に無く、「書出しに含めなかった商品（要修正）」に品名と理由が出る。後者の理由は「店内コードがまだありません」で、番号入りCSV の準備へ案内する。未反映の欄に販売番号が出る |
| 群ごとの確定と再起動 | 上の続き。アプリを閉じて開き直し、「PLU書出し」を開く。売価か税率の違う群 A の「色の行がすべて照会と合った」にだけ印を付け、群 B の「元JAN の登録が無いと確かめた」にだけ印を付ける。続けて群 A のもう 1 つにも印を付け、「この書出しを未反映から外す」を押す | 開き直すと「保存済みで未確認のPLU書出しがあります」が上部に出る。群 A は反映済みになり、印が片方だけの群 B は品名と理由つきで未反映に残る。店内コードの無い品を含む群には、消す案内と印の欄が無く、その品の品名と「先に番号入りCSV で店内コードを付けてください」が出る。ホームの未反映の数が、反映した品の数だけ減る |
| 書き出し直し | 別の試行。群を 1 つ選んで 2 つの確かめに印を付け、確定せずに「差分を書き出す」を押す。保存先を選ぶ画面でキャンセルする。続けてアプリを閉じて開き直し、「PLU書出し」を開く | キャンセルの後に、前の印が消え、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」が出る。どの群も反映済みにならない。開き直した後に「保存済みで未確認のPLU書出しがあります」は出ない |
| 翌日の締めの照合 | 上の 2 行目の続き。S12 の翌日の SD の写しを「SD から読む」で読み、「PLU書出し」を開く | 先に、「レジの登録状況」の精算回数が写しの新しい回数で、日時がこの読取りの時刻になったことを見る（照合した印。67 §67.12）。そのうえで、未反映の一覧に、枠を空にした色の品だけが戻っている。反映した群のほかの品と 8 桁の品は戻っていない |
| CV17 の写しで元JAN の行だけを消す | SD の写しの `AUTOPGM` を、写しと同じ日付の folder の中の別の folder へ複製し、CV17 でその複製の `FILE092P.092` を読む。写しの扱いは初期投入の流れ 2 の「PLU の書込みの予行」と同じで、写しも複製もレジの SD へ戻さない。S12 の 1 つ目の file を取り込み、一覧で 3 行を見る。消す前に、CV17 でスキャニング PLU の一覧を file へ書き出す（前の一覧）。元JAN の行だけを消し、複製へ SD 用に書き出し、書き出した複製を CV17 で読み直す。読み直した一覧も file へ書き出し（後の一覧）、前の一覧と行ごとに比べる（コマンド プロンプトの `fc`）。2 つの一覧は複製と同じ folder に置き、店の外へ出さない。続けて、S12 の 2 つ目の file を同じ複製に取り込む | 1 つ目の file の取込みが止まらず、一覧に先頭 `24` の 2 行と元JAN の行が、file と同じ番号・名称・単価で出る。前の一覧と後の一覧の違いは、元JAN の登録が無くなったことだけだ。色の 2 行とほかの登録は、memory No.・番号・名称・単価が前と同じだ。2 つ目の file の取込みも止まらず、一覧に 8 桁の行が先頭を埋めない 8 桁で出る。レジへは書いていない |
| 店のレジで登録の無い番号を照会 | 店を閉めて精算した後に、管理者が行う。レジの「SD カード－設定書込み」はしない。店の SD の設定の file を置き換えてしまうからだ（TD-1516）。番号を確かめる資料には、その精算でレジが SD に保存した Z004（全 5,000 枠の番号を持つ。SD の中の場所は project-memory の「SD の配置」の行）を使う。まず、その日の Z004 を PC の日付の付いた folder へ写す。写しが今の登録と合うことは、同じ日の Z004 がその 1 本だけで、その精算の後にレジで商品の登録も「SD カード－設定読込」もしていないことで確かめる。次に、写しをメモ帳で開く。店の品に付いたメーカーのバーコード（JAN）の数字を写しの中で探し、どの行にも無い番号の品を 1 つ選んで、番号を管理者の記録に控える（写しの番号の欄は、13 桁の後ろに `E`、8 桁の後ろに `EEEEEE` が付く）。続けて、レジの「PLU呼出 / 商品照会」（PLU-22）で、その品のバーコードをスキャナで読む。番号を手で打たない。会計はしない。写しは店の外へ出さない | 照会の前に、写しが今の登録と合うことを到達手順の見方で確かめ、選んだ番号が写しのどの行にも無いと確かめた。レジの「SD カード－設定書込み」をしていない。会計をせずに、スキャナで読んで照会できた。出た表示が、登録が無いことを示している。その画面の文の全文を管理者の記録に控えた。単価や部門キーを入れず、登録していない。照会を終えた後に、開いた取引が無い。商品の情報が出たとき、または登録が無いのかを見分けられない表示のときは FAIL |

照会の行は、写しが今の登録と合うと確かめられなければ、照会を始めずに止め、owner へ戻す。同じ日の Z004 が 2 本以上ある、精算の後にレジで登録をした、Z004 を写せないか開けない、のどれかがこれに当たる。レジの SD へ設定を書き出して確かめるかどうかは、そのとき owner が決める（TD-1516）。古い写しに無いだけの番号では照会しない。写しの後にレジで登録した品は、写しに無いからだ。この見方が店で通るかは未実測だ。

CV17 の写しの行が FAIL なら、PLU 書出しの画面の消す案内（S9 の 3）を残したまま merge しない。ほかの登録が変わったときと、前と後の一覧を比べられなかったとき（比べられるかは未実測）も FAIL だ。止まった段と画面の文を控え、案内の扱いを owner へ戻す（D-188 の Revisit）。2 つ目の file（8 桁）の取込みだけが止まったときも owner へ戻し、導入の夜の (f) より前に扱いを決める（TD-1171 (4)）。

照会の行で控えた表示は、未登録の表示だと確かめられたときだけ、S13 の 4 のとおり流れ 3 の (f) に書く。証跡は「決まったこと」の 1 の分担のとおりに分けて残す。

### L3 で見て決める観点

上の表の PASS / FAIL とは別に、owner が画面の流れの中で見てから決めるものだ。決めた結果で文や振舞いが変わるときは、L3 の後に設計と code を直す。

| 観点（出所） | owner が見る画面・操作 | 決めること |
| --- | --- | --- |
| 群の 2 つの確かめの見せ方（67 §67.9） | 「群ごとの確定と再起動」の行の、群の一覧 | 2 つの確かめの並べ方と言葉で、両方を済ませてから選ぶ流れが画面から分かるか |
| 要修正の一覧の上の文（S9 の 6） | 「PLU 書出し」の行の、「書出しに含めなかった商品（要修正）」の一覧 | 売価と税率を外した「JANコードに不備がある商品は、商品マスタで修正してください。」で、何を直せばよいかが分かるか |
