# 関門21 ② レジ・PLU・紙

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

PLU のタブ区切り file に出す番号の形（8 桁と店内コード）、Tauri command の DTO（`prepare_plu_export`・`confirm_plu_export_saved`・`list_plu_dirty`・`get_plu_slot_summary`・`search_products` の検索条件と、新しい `get_instore_barcodes`、止まった理由の `CmdErrorKind` の値）、状態を持つ画面（PLU 書出しの群の選択と再起動の後の確定、商品一覧の選択と印刷）を変えるので R3 にする（DEV_WORKFLOW の Risk Tiers）。設計の計画（[2026-12-08-instore-code-design](2026-12-08-instore-code-design.md) の「移行・wire・後続の実装順」）と backlog の見込みも R3 だ。

R4 には当たらないと読んだ。理由は三つある。まず、migration を足さない。書出しの回の記録は既存の `app_settings` の 1 行（`plu_export_id`、plu-tables・22 §30）に置き、②はその値の形を決める（S3）。①の版にはこの行を書く code が無いので、移す値も無い。7fd1b689 で `rg -n 'PLU_EXPORT_ID_KEY|plu_export_id' src-tauri/src` を流すと、当たったのは定数（`db/instore_code_repo.rs`）、復元の消去（`mnt/restore.rs`）、v21 の試験（`db/schema_v21.rs`）だけだった。`plu_slots.scanning_code` には桁の CHECK も無い（`src-tauri/src/db/schema_v16.rs` の表の定義）。次に、復元の処理は変えない。復元で `plu_export_id` を消す手順（71 §71.7 手順 6a の 4）は①で入っていて、値の形によらず行を消す（`mnt/restore.rs` の `set(PLU_EXPORT_ID_KEY, None)`）。最後に、商品・枠・予約を消さない。開発と自動試験は合成の物だけを使い、店の SD の写しは L3 で管理者が店の外へ持ち出さずに使う。ただし、誤って反映済みにするとレジに古い値段が残る。これは確定の照合（S4）と L3 で防ぐ。

## Goal

Goal Invariant:

### 最小完了条件

店主が PLU 書出しの画面で、単独品・JAN-8 の品・元JAN の無い品・色違いの群を 1 つの書出しに載せ、CV17 へ渡せる。file には各品の販売番号の行が 1 行ずつ入り、売価と税率がそろう群は元JAN の行も入る。売価か税率の違う群は、今回の書出しで全色の照会と元JAN 未登録を確かめた群だけを確定でき、アプリを閉じても次の書出しまではその回を確定できる。翌日の締めの全枠照合は、8 桁の枠も、消した元JAN の空の枠も、品を未反映に戻さずに扱う。商品一覧と PLU 書出しの画面から、1 品か選んだ複数品の表とラベルを、割当を確かめた番号だけで刷れる。

### 失敗定義

共有元JAN の一部の品の値段で元JAN の行を書く。売価か税率の違う群を、照会していない色や前の回の確認で反映済みにする。前の書出しの行を今の回に混ぜた確定や、1 品を載せた 2 つの行の片方だけの照合で、品を反映済みにする。復元の後に割当の合わない番号を書き出す、または刷る。JAN-8 を書き出せない、または翌日の照合で 8 桁の枠を別の番号と見て品を未反映に戻す。刷るたびに番号を振る。

### 非目的

売上・返品・棚卸しで品を選ぶ流れは③、要割当の診断（36 §21）も③、実機での結合と初期投入は④が扱う。レジでの確かめのうち、実在の品の店内コードのラベルをその場の登録で読む確かめ（TD-1171 (3)、初期投入の流れ 2 の「PLU の書込みの予行」の手順 4）と、名指しの 1 品で 8 桁をレジで照会する確かめ（TD-1171 (4)、流れ 3 の (f)）は④に残し、②には置かない。旧JAN の別名（D-122）と、売り切った廃番の品の枠の使い回し（backlog）は入れない。一括売価改定の表（`src/features/products/components/PriceRevisionTable.tsx`）の表示は変えない。backlog はこの表を②の入口に挙げるが、77 に販売番号の契約が無いからだ。②では一括値上げを、群の未反映を作る試験の入口として使う。商品一覧の詳細の開き方（50 UI-01a-D17）は関門 20 で決め直す（TD-1505 (2)）。ラベルの寸法と配置は、店の答えまで決めない（S10）。

## Scope

出所は、[設計計画の Scope](2026-12-08-instore-code-design.md#scope) の契約 4・7 と「移行・wire・後続の実装順」の②の行、[backlog の②の行と表の下の②の段落](../backlog.md#instore-code-d188)だ。設計の正本は 33 §16、25 §12、23 §13.3.1、41 §17.6、67、50 §50.6・UI-01a-D10〜D12、56 UI-09a-D18、plu-tables。Rust の相対パスは `src-tauri/src/` 基準。①が②に渡した契約は、①の packet の「②・③が参照する契約」の表（`check_instore_assignment`・`find_products_by_sales_number`）にある。

- S1 IO-04（25 §12.2–12.3）。`io/plu_formatter.rs` の `PluExportRow` の `jan_code` を `scanning_code` に替える。`validate_scanning_code` は、全桁 0 以外の ASCII 数字 8/13 桁で検査数字が合う番号を、埋めずに通す。検査数字の計算は IO の 1 か所に置く。今の `is_valid_ean13_code` を 8/13 桁に広げ（8 桁は先頭の重みが 3）、`biz/jan_code.rs` の `check_digit`・`ean13_check_digit` はそれを呼ぶ形に寄せる。寄せる先を IO にするのは、IO は BIZ を呼べない（`tests/architecture_test.rs` の io の規則）が、BIZ は IO を呼べるからだ。11 列・CP932・CRLF と、`format_plu_row` を照合の値と共用する形は変えない。
- S2 IO-02（23 §13.3.1）。`io/z004_parser.rs` の `parse_plu_register_snapshot` で、8 桁の数字と大文字の `EEEEEE` を 8 桁に戻し、先頭の 0 を保つ。空とするのは 14 桁の全ゼロだけにし、`00000000EEEEEE` のような知らない形は raw のまま占有として返す。売上の行の `normalize_jan` は 8 桁の全ゼロを空にするので、そのままは使わない。
- S3 BIZ-04 の準備（33 §16.2・§16.4）。`biz/plu_export_service.rs` の `prepare_plu_export` を、販売番号ごとの行に書き直す。
  1. 番号。対象の各商品に、販売番号（`instore_code ?? jan_code`。判定は①の `instore_code::is_valid_sales_number`）の行を割り当てる。店内コードのある品は、先に `instore_code::check_instore_assignment` で照合し、拒まれれば `AssignmentMismatch` の要修正にする。準備は商品から読むので、拒む理由は予約の欠落と割当の不一致の 2 つだ。商品の欠落は準備には現れない。復元で欠けた品は、68 §68.4 の一覧が `restore_missing_products` で示し、そこで準備だけの予約とも見分けている。
  2. そろう群。今の元JAN が同じ対象品を群にし、2 品以上の群では売価と税率を比べる。どちらもそろえば、D-028 の代表（商品コードの最小）で元JAN の行を 1 行足し、その行の対象キーを群の対象品の全部にする。群の中の店内コードの無い品は、販売番号が元JAN なので、自分の行を持たずに元JAN の行にだけ載る。1 品だけの群は元JAN の行を足さない。
  3. そろわない群。売価か税率が違えば、各品の行だけを出し、元JAN の行は出さない（TD-1168 (2)）。この群の店内コードの無い品は、出せる行が無いので、新しい理由 `MissingInstoreCode` の要修正にする（TD-1496。文は「店内コードがまだありません」で、番号入りCSV の準備へ案内する）。Diff でも、この群の対象品は全部含める。準備の結果には、この群の元JAN と対象キーの組を `mixed_groups` で返す。
  4. 枠。行ごとに `db/plu_slot_repo.rs` の `find_slots_by_scanning_code`・`find_min_free_slot` を番号で使い、同じ番号の管理枠、最小の external、最小の free の順に取る。品は、その品の行が全部枠を取れたときだけ書き出す。個別の行が枠を取れなければ、その品だけを `NoFreeSlot` にする。元JAN の行が枠を取れなければ、群の対象品を全部 `NoFreeSlot` にして、群のどの行も書き出さない。元JAN の行を欠いたまま、色の行だけを反映済みにしないためだ。
  5. 理由の値。`validate_plu_jan` の 13 桁限定と、`group_representative` の不一致で除く分岐（`GroupPriceMismatch`）はやめる。`PluExcludedReason` は 33 §16.2 の 5 値に `MissingInstoreCode` を足した 6 値にし、serde と specta を付けて wire にそのまま出す（S8）。
  6. 回の記録。`PluPreparedRow` に `row_kind`（`product` か `original_jan`）を足し、番号は行に持たせない（確定は枠から読む。S4）。結果の `target_product_codes` は、行の対象キーから重なりを除いた集合にする。同じ TX で新しい `export_id` を作り、`app_settings` の `plu_export_id`（`db/instore_code_repo.rs` の `PLU_EXPORT_ID_KEY`）を、識別値・行の照合値・そろわない群の 3 つを持つ JSON（`{"id": …, "rows_sha256": …, "mixed_groups": {元JAN: [対象キー…]}}`）で置き換える。行の照合値は、行を memory No. の順に並べ、各行の種類・memory No.・並べた対象キー・`content_hash` をつないだ文字列の SHA-256 だ。内容が同じでも、識別値は毎回変わる。
  7. 止まるとき。照合が済んでいない、対象の商品が 0 件、全部を要修正にした、の 3 つは、何も書かずに止まった理由の値で返す（S8）。前の回の記録はそのまま残る。
- S4 BIZ-04 の確定（33 §16.5）。`PluExportConfirmRequest` に `export_id`・`confirmed_groups` を足し、`PluExportConfirmResult` に `groups` を足す。確定は 1 つの TX で次の順に行う。
  1. 回の照合。TX の最初に `plu_export_id` の値を読み、識別値と、要求の行から求めた行の照合値が、どちらも記録と同じことを確かめる。記録が無い（復元の後）、識別値が違う（後から準備した）、行の照合値が違う（別の回の行を混ぜた）のどれでも、何も書かずに古い回の拒否で返す。`confirmed_groups` に記録の群に無い元JAN があるときも、同じに拒む。確定は記録を消さない。応答を失った再試行が同じ結果を返せるようにするためだ。
  2. 集合の検査。要求の商品の集合が、行の対象キーの和集合と一致しなければ拒む。1 品が自分の行と元JAN の行の 2 つに載るのは正しい形なので、行をまたぐ重なりでは拒まない。1 行の中の同じ商品コードと、同じ memory No. の行は拒む。
  3. 行の照合。各行を、枠の番号（準備の時の番号）と枠の状態、今の商品、対象キー、11 列の hash で照合し直す。個別の行は、枠の番号がその品の今の販売番号と同じで、店内コードなら `check_instore_assignment` を通り、今の商品から作った hash が同じことを求める。元JAN の行は、枠の番号が今の元JAN と同じで、その元JAN の今の対象品の集合が行の対象キーと同じで、売価と税率がそろい、代表から作った hash が同じことを求める。番号が変わった品（店内コードを付けた、JAN を直した、割当が拒まれた）は、`PluRemainingReason` に足す `NumberChanged` で残す。
  4. 品の判定。品を未反映から外すのは、その品を含む今回の行が全部照合を通ったときだけだ。1 つでも通らなければ、その品は未反映に残し、`remaining_products` に 1 回だけ載せる。外した品の数（`updated_count`）も、品ごとに 1 回だけ数える。商品の更新は、全部の行の照合を終えた後に、品ごとに 1 回だけ行う。
  5. 群の判定。売価か税率の違う群は、記録の群（元JAN と準備の時の対象キー）ごとに結果を返す。今の対象品のどれかの色の行が今回の行に無ければ `MissingColorRow`、色の行のどれかが 3 を通らないか、今の対象品の集合が準備の時と違えば `RowMismatch`、全部通っても `confirmed_groups` に無ければ `NotVerified`、ほかは `Confirmed` だ。`Confirmed` の群の品だけを外し、ほかの群の品は 4 を通っても未反映に残す。

  再試行の冪等は今のまま保つ。枠の状態が準備の時と違うとき（照合で予約中の枠に別の番号が入ったとき）に全体を拒むのも、今のままだ。
- S5 BIZ-04 の全枠照合（33 §16.3、33 §16.2 の「対象の商品」）。`import_plu_register_snapshot` の中の `has_target_product`・`mark_target_products_dirty`・`validate_plu_jan` を、「その番号の行を今出す商品」で判定する形に替える。個別の行ならその品、そろう群の元JAN の行なら群の対象品だ。そろわない群の元JAN の枠には対象の商品が無いので、レジで消して空になっても品を未反映に戻さない。`has_target_product`・`mark_target_products_dirty` は BIZ に直に書いた SQL なので、書き換えるついでに `db/product_repo.rs` へ移す。発番待ちを解く処理（`release_issue_wait` から `instore_code::resume_issue_after_restore`、①）は変えない。
- S6 BIZ-04 の未反映の一覧と待ち（33 §16.6.1、41 §17.6）。`list_plu_dirty` と CMD の `ProductResponse`（`cmd/plu_export_cmd.rs`）に販売番号を足し、そろう群の品にだけ元JAN の行の番号も添える。件数は品の数のまま数える。発番待ちと PLU の書出し待ちは店全体の状態で、未反映が 0 件でも返す必要がある。そこで、一覧の行には持たせず、`get_plu_slot_summary` の `PluRegisterSnapshotSummary` に発番待ち（`instore_issue_wait: bool`）を足す。PLU の書出し待ちは、今の照合日時と `has_settlement_no` がそのまま示す。割当不一致は、準備の `excluded` が品ごとに返す。41 §17.6 と 33 §16.6.1 の「一覧が待ちを返す」の文は、この形に直す（S13）。
- S7 BIZ-01（30 §4.4 手順 5a）。`biz/product_service.rs` の `update_product_tracking_plu_rows` が呼ぶ `representative_row` を、S3 の行の形にそろえる（元JAN の行はそろう群だけ）。基準 6b86580f で `rg -n 'representative_row' src-tauri/src` を流すと、`plu_export_service.rs` の外の呼出しは `product_service.rs` の 1 か所だった。
- S8 CMD と生成（41 §17.4・§17.6、backlog の「各項目の生成義務」）。
  1. 準備・確定・一覧・要約の wire。`cmd/plu_export_cmd.rs` の `prepare_plu_export` は `export_id`・`mixed_groups`・行の `row_kind` を返し、`excluded` の理由は生成の enum で返す。手書きの対応表 `excluded_reason_to_snake_case` と、画面の `formatExcludedReason` の `default` の分岐は消す。`confirm_plu_export_saved` は `export_id`・`confirmed_groups` を受けて `groups` を返し、行から `scanning_code` を外す。`list_plu_dirty` は販売番号の欄を、`get_plu_slot_summary` は `instore_issue_wait` を返す。
  2. 止まった理由。BIZ は理由ごとの `BizError` の variant で返し、`cmd/mod.rs` の `From<BizError> for CmdError` が同じ名の `CmdErrorKind` の 4 値（`register_snapshot_required`・`plu_export_stale`・`plu_no_targets`・`plu_all_excluded`）へ写す。`plu_all_excluded` は、要修正の一覧を `CmdError` の新しい欄 `plu_excluded` で渡す（`jan_candidates` と同じ形）。理由の文は画面だけが持ち、BIZ の `build_all_excluded_message`・`excluded_reason_label` は消す。戻り値の欄でなく `CmdErrorKind` にするのは、4 つとも何も書かずに拒む場面で、TX を戻す `Err` の道（33 §16.1）に乗り、`InstoreIssueWait` と同じ形で画面が `kind` で分けられるからだ。
  3. `get_instore_barcodes(product_codes)`。BIZ の持ち主は `biz/instore_code.rs`（30 §4.3）で、`get_instore_barcodes(conn, product_codes) -> Result<InstoreBarcodes, BizError>` を読むだけの関数として足す。採番も書込みもしない。出力は、照合できた品（`product_code`・`name`・`original_jan: Option<String>`・`instore_code`）の一覧と、除く品（`product_code`・`name: Option<String>`・`reason`）の一覧だ。除く理由 `InstoreBarcodeExcludedReason` は `product_missing`（キーの商品が無い）・`no_instore_code`・`reservation_missing`・`assignment_mismatch`・`invalid_number`（割当は合うが番号が販売番号として正しくない）の 5 値にする。廃番とレジの対象外は除かない。ラベルを貼ってから「載せる」にする流れ（D-189）があるからだ。空と重複の入力は拒む。CMD は BIZ の型をそのまま wire に出す。
  4. 登録と生成。新しい command は `lib.rs` の `generate_handler!` と `collect_commands!` の両方に登録し、`src/lib/bindings.ts` を生成し直す。`docs/architecture/cmd-task-specs.md` の CMD-08 の説明は既に `get_instore_barcodes` を挙げているので、そのまま使う。mock・fixture・traceability を同期する。`src-tauri/src/finite_enum_contract_tests.rs` に、`PluExcludedReason`・`PluRowKind`・`PluGroupConfirmOutcome`・`PluRemainingReason`・`InstoreBarcodeExcludedReason` と、`CmdErrorKind` の 4 値を登録する。
  5. 検索の条件。`ProductSearchQuery` に省略可の `plu_target` を足し（D-189）、command の `search_products` から BIZ-01 経由で `product_repo::search_products` へ渡す。
- S9 UI-08（67 UI-08-D3・D7・D8、§67.7・§67.8.1・§67.9・§67.11）。`src/features/plu-export/PluExportPage.tsx` を次の形にする。
  1. 保存の状態。復帰の状態を version 2 にし、`exportId`、行（種類・memory No.・対象キー・照合の値）、そろわない群の対象キーを持つ。番号と元JAN は持たない（67 §67.8.1 の「保存しないもの」）。version 1、識別値の欠けた状態、形の違う状態では確定を呼ばず、再準備へ案内し、未反映の一覧を消さない。JSON として読めない状態は消して、通常の画面に戻す（67 §67.11）。
  2. 準備の成功。準備が成功した時点で、保存の前でも、前の保存済みの状態と群の選択を消す（67 §67.7）。そのあと保存を取り消したときと保存に失敗したときは、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」を出し、再保存か書き出し直しへ進める。この後にアプリを開き直しても、前の回の復帰の知らせは出ない。
  3. 群の選択。売価か税率の違う群は、保存した対象キーで `getProduct` を読んで、品名と今の元JAN を並べる。保存の直後も再起動の後も、この同じ道で並べる。群ごとに「色の行がすべて照会と合った」「元JAN の登録が無いと確かめた」の 2 つの確かめを置き、両方に印を付けた群だけを `confirmedGroups` に入れる。片方だけでは選んだことにならない。群に店内コードの無い品がいるときは、消す案内も 2 つの確かめも出さず、その品の品名を挙げて「先に番号入りCSV で店内コードを付けてください」と出す（TD-1505 (1)）。ほかの群には、レジで元JAN の登録を消す案内を、品名と元JAN とともに出す（TD-1168 (2)）。この案内は、`## L3` の「CV17 の写しで元JAN の行だけを消す」が PASS したときだけ残す（67 §67.9）。FAIL なら、案内を出さない形に直す前に owner へ戻す（D-188 の Revisit）。
  4. 確定と結果。確定の要求は、識別値・行・対象キー・選んだ群の元JAN（`getProduct` で読んだ値）で、番号は送らない。結果は群ごとに出し、`NotVerified` の群には品名と、owner へ知らせる案内を出す。`remaining_products` は理由ごとの文で名指す。
  5. 止まったとき。止まった理由は `CmdErrorKind` の値で分け、文の頭は見ない。`register_snapshot_required` は照合の状態を読み直し、未照合の知らせにまとめる（今の振舞い）。`plu_no_targets` は「PLU書出しが必要な商品はありません。」を出す。`plu_all_excluded` は、要修正の一覧を部分の除外と同じ表で出し、保存へ進まない。`plu_export_stale` は保存済みの状態を消し、再試行の導線を出さずに「この書出しの確認は使えなくなりました。後から別の書出しを準備したか、バックアップから戻したためです。もう一度書き出してください。」を出す（67 §67.8.1 に戻す直し）。ほかの確定の失敗は、状態を残して再試行できる（67 §67.11）。
  6. そのほか。未反映の商品の欄は、`product.jan_code` でなく販売番号を出す。発番待ち（`instore_issue_wait`）と PLU の書出し待ち（照合待ち）は、別々の知らせで示す。割当不一致の要修正には、復元の画面への導線を出す。
  7. 部品の分け方。`PluExportPage` の complexity の eslint-disable は、分けずに残す。群の一覧と 2 つの確かめは新しい部品の中に持ち、ページに増える分岐は止まった理由の値の分だけだからだ。分割は backlog の `PluExportPage.tsx` の complexity の項目に残す。
- S10 表とラベルの印刷（67 §67.12a、50 §50.6、56 UI-09a-D18、UI_TECH_STACK の印刷の節）。
  1. 刷る内容。「商品管理」の「商品検索・一覧」と「PLU書出し」の 2 つの画面から、1 品か選んだ複数品の表とラベルを刷る。「刷る」は選んだ品の商品コードを `get_instore_barcodes` に渡し、その結果から品名・人が読める番号・EAN-13 のバーを描く。照合できた品には「番号を照合できました」と出す。表では同じ元JAN の仲間を並べ、元JAN の無い品は独立させる。除く品は品名と理由を示し、全部を除けば印刷へ進まない。取消と再印刷でも番号を振らない。新しい runtime の依存は足さず、`window.print()` と印刷の CSS を使う。
  2. 品を選ぶ操作（TD-1499・TD-1501・TD-1502・TD-1505 (2)）。商品一覧の表と、PLU 書出しの未反映の一覧は、同じ選び方の部品を使う。行を押すと、その 1 品だけを選ぶ。Ctrl を押しながら押すと 1 品ずつ足し外しし、Shift を押しながら押すと起点の行から押した行までを足し、押したまま引っ張るとなぞった行を選ぶ。Shift の範囲は今のページの行の中だけで、ページを移ると範囲の起点を消す。キーボードでは、行にフォーカスして Space で足し外しし、Shift と上下の矢印で範囲を広げる。選択はページを移っても検索の条件を変えても覚え、画面に選択中の数と「選択を解除」を出す。選択は URL に持たない（50 §50.4 の `selected` は行の詳細のもので、別の物だ）。「修正」を押しても選択は変えず、商品修正から戻ったときも残す（戻ったときに残すのは、計画の review の Codex P2-9「意図せず印刷対象を変更しない」から出た要件で、`## L3` の合否には入れない）。詳細はダブルクリックか「詳細」ボタンで開く前提にし、50 UI-01a-D17 は関門 20 で決め直す（S13）。2 列などの見せ方も、関門 20 で決める。
  3. 用紙と部数。表は A4 の縦で刷る。ラベルで固定する契約は「選んだ 1 品ごとにラベルを 1 片出す」だけだ。寸法・余白・列・段・刷り始めの面は、店の答え（回答台帳 Q-119、TD-1498・TD-1504。店はエーワンの「ラベル屋さん10」を使っているらしい）まで決めない。表もラベルも Windows の印刷の画面 1 つから出し、枚数は印刷の画面の部数で増やす（TD-1496・TD-1160）。`src/styles/globals.css` の `@page` は日報の A4 の縦だけを持つので、ラベルの用紙の寸法は分けて持つ。ラベルの配置は、実装の最後に置く。店の答えが Scope・AC・Ledger を変えるなら、答えの時期によらず、Gated Amendment と計画の review を経て、`plan-approve.sh --amend` の後に実装する。答えが無いまま実装の終わりに来たら、Coordinator が、ラベルを後の lane へ分けるかどうかを owner に諮る。
  4. 印刷中の案内。`src/features/daily-sales/components/PrintUnsupportedNotice.tsx` の `ponytail:` の comment は、紙を描く画面が 2 つ以上になれば、描いている数を数える形にすると上限を名指している。②はその 2 つ目なので、描いている紙を数える形に直す。`ExportBar.tsx` は印刷の後と画面を離れるときの両方で終わりを知らせるので、同じ紙が 2 度知らせても、数は 1 度だけ減らす。Ctrl+P の案内の文は「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。」にする。TD-1496 の Q3 で決めたのは入口を名指すことなので、名前は今の画面に合わせる。統合の後の名（「商品と在庫」）にするのは、D-138 を実装する時だ。
- S11 商品一覧（50 UI-01a-D10〜D12、D-189、51 UI-01b-D2）。今の「商品検索・一覧」の一覧に、「レジ」の列（「載せる」「載せない」）と 3 択の絞り込みを置く。50 UI-01a-D10 の状態「すべて」は統合（D-138）の後の形で、今の build ではこの一覧がそれに当たる。`src/features/products/search.ts` で route の検索条件に `plu` を足し、`src/features/products/lib/return-to.ts` で商品修正から同じ条件へ戻す。`src/features/products/ProductListPage.tsx` の `isFilterDefault` と「絞り込みを解除」にも `plu` を含める（50 §50.7）。
- S12 試験の入力物。`io/l3_fixtures.rs` に②の L3 用の合成の DB と SD の写し（全枠の Z004 を含む）を足す。合成の DB には、そろう群、そろわない群、店内コードの無い品を含むそろわない群、前から元JAN の枠を持つそろわない群を入れる。翌日の写しは、精算回数を 1 つ進め、元JAN の枠と、そろう群の色の枠を 1 つ空にし、8 桁の品の枠に `EEEEEE` 付きの番号を置く。読み戻しの試験で、品ごとの販売番号・枠・群の別が L3 の期待と一致することを固定する。CV17 の写しで確かめる行のために、合成の PLU の file を 2 つ置く。1 つ目は、売価と税率がそろう群の色の行（先頭 `24` の 13 桁）2 行と元JAN の行 1 行だけを持つ。2 つ目は、合成の 8 桁の行 1 行だけを持つ。2 つに分けるのは、8 桁の行が受け入れられなかったときに、1 つ目の確かめを巻き込まないためだ。
- S13 同じ PR の docs の片付け（TD-765 の B）。
  1. 関門と backlog。`docs/Plans.md` の関門 21 の文から「PLU・紙（②）と」の語だけを外す。`docs/backlog.md` の②の行と表の下の②の段落は外し、L3 で残った確かめがあれば「残り」として書く。見出しの「②〜④は runtime待ち」は「③・④は runtime待ち」に直す。「商品と在庫の画面の統合の runtime」の項目には、行の押下を印刷の選択に使ったので、UI-01a-D17 の詳細の開き方を関門 20 で決め直すこと（TD-1505 (2)）を書く。33 の冒頭の「設計済み・runtime待ち（関門 21 の②）」と、`docs/FUNCTION_DESIGN.md` の冒頭の「PLU・紙と…runtime待ち」を今の形に直す。
  2. BIZ・CMD・表の正本。33 §16.2・§16.4・§16.5・§16.6.1 に、欄の名、6 値の除く理由、`PluRowKind`、`mixed_groups`、回の記録の形、1 品が 2 つの行に載るときの数え方、`NumberChanged`、止まった理由を書く。41 §17.6 は wire（行から外す `scanning_code`、`confirmed_groups`、`groups`、`instore_issue_wait`、`get_instore_barcodes` の型と除く理由の値）と、確定が回の記録と照らして拒む場面、§17.4 は 4 つの `CmdErrorKind` と `plu_excluded`、§17.9 の登録の例は `get_instore_barcodes` を足す。30 §4.3 に `get_instore_barcodes` の BIZ の型を、plu-tables の `app_settings` の節に `plu_export_id` の値の形を書く。23 §13.3.1 に、`00000000EEEEEE` は 8 桁に戻さず raw のまま返す 1 行を足す。
  3. 画面の正本。67 §67.6 の `PluDirtyProductTable` と `docs/SCREEN_DESIGN.md` の PLU 書出しの「差分対象一覧は商品コード、JANコード」を販売番号に直す。67 §67.7・§67.8.1 に、準備の成功で前の状態を消すことと、番号を持たない version 2 の形を書く。67 §67.9 に、TD-1505 (1) の文、2 つの確かめ、`plu_export_stale` と `NumberChanged` の文を書き、「商品欠落時はキー」の文は `get_instore_barcodes` の除外に当てる形に直す。67 §67.11 に、止まった理由の値で分けることを書く。50 §50.6 に S10 の 2 の選び方を書き、§50.2 の UI-01a-D17 の行に関門 20 で決め直す印を付ける。56 UI-09a-D18 の Ctrl+P の文を S10 の 4 の文に替える。67 §67.12a の「未決。②でownerに確かめる」の文は、S10 の 3 の固定の契約と、店の答えまで決めない項目に書き換える。
  4. 実機の記録と手順書。`docs/plu-export-and-real-csv-verification.md` の PLU-15 の行に、L3 の CV17 の写しでの取込みの結果を足す。②の範囲は写しへの取込みまでで、レジの SD の設定の読込み・実在の品の読取り・8 桁の照会は④の行として別に記録する（TD-1171 (3)・(4)）。`docs/initial-load-runbook.md` の流れ 3 の (e) が backlog の②を参照している所は、PLU-15 の行へ替える。同じ流れの (f) には、L3 で控えた、登録の無い番号を照会したときのレジの表示を、元JAN 未登録の見分け方として書く。書くのは、未登録の表示だと確かめられたときだけだ。

呼出し側の数は次のとおり。基準 6b86580f で `rg -o 'commands\.(preparePluExport|confirmPluExportSaved|listPluDirty|getPluSlotSummary)\(' src -g '!*.test.*' -g '!bindings.ts'` を数えると、`PluExportPage.tsx` に各 1、`src/features/home/hooks/useHomeSummary.ts` に `listPluDirty` が 1 だった。`ProductResponse` は home の mock（`SummaryCards.test.tsx`・`useHomeSummary.test.tsx`・`HomePage.test.tsx`・`BackupRestorePage.flow.test.tsx`）も使うので、型の変更はそれらにも届く。`confirm_plu_export_saved(` は `biz/plu_export_service.rs` の中に 16 か所ある（同じ基準で `rg -c`）。

設計が変わったので、次の既存の試験は期待を直す。どれも削除や弱体化ではなく、直す理由は設計の正本との不一致だ。復元の前の確定を拒むこと、旧形式の状態を拒むこと、JSON の不正な入力を消すこと、全枠照合の失敗で変更を戻すこと（`test_import_plu_register_snapshot_req907_rolls_back_settings_log_and_slots`）の保証は、変えた後も残す。

- `io/z004_parser.rs` の `test_parse_plu_register_snapshot_req907_normalizes_only_register_padding`。`12345678EEEEEE` を raw のまま期待している。23 §13.3.1 は 8 桁に戻すと決めたので `12345678` を期待し、`00000000EEEEEE` は raw のままを足す。
- `test_import_plu_register_snapshot_req907_reconciliation_table`。8 桁に続く `EEEEEE` を raw のまま扱う行がある。23 §13.3.1 で 8 桁に戻し、対象の商品の無い番号は external にする。8 桁の行のほかの、表の行の期待は変えない。
- `test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan`。JAN-8 を除外と期待している。25 §12.3 b と TD-1156 に合わせて、有効な JAN-8 は書き出し、全桁 0 と検査数字違いは除く形にする（設計計画の Ledger 6）。
- `test_prepare_plu_export_req907_shared_jan_partial_change_excluded_in_diff_and_full`。売価か税率の違う群を `GroupPriceMismatch` で除くと期待している。33 §16.4 手順 3 に合わせて、各色の行を出し、元JAN の行を出さず、Diff は群の全員を含める形にする。
- `test_prepare_plu_export_req402_deduplicates_same_jan_and_confirm_clears_group`。群を 1 行にまとめる形だ。色別の行と元JAN の行を出す形にする。
- `test_prepare_plu_export_req907_all_excluded_message_ties_jan_guidance_to_reason` と `test_prepare_plu_export_req402_fails_when_all_targets_are_excluded_with_details`。全部を除いたときの文に、13 桁に限った案内を期待している。理由の文は画面だけが持つ形にした（S8 の 2）ので、`plu_all_excluded` の値と、各品の理由の値（8/13 桁の形と検査数字を分ける）を期待する。理由と案内の結び付きは、画面の `plu_page_stops` が確かめる。
- `test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash`。復元の前の書出しで、一致した 1 品を確定すると期待している。復元は識別値を消す（71 §71.7 手順 6a の 4）ので、全体を `plu_export_stale` で拒み、商品も枠も変わらないことを期待する。
- `test_restore_then_confirm_of_pre_restore_export_req907_rejects_whole_file_when_product_missing_or_jan_differs`。全体を拒んで何も変えない期待はそのままで、拒む理由が `plu_export_stale` になる。回の照合が先に効くからだ。
- `test_confirm_plu_export_saved_req402_rejects_invalid_sets_and_rolls_back`。手で組んだ行（`prepared_rows_for_codes`）を使っている。回の照合が先に効くので、準備した行から要求を作る。行を変えた要求は `plu_export_stale` で、要求の商品の空と重複、1 行の中の同じ商品コードは今の検査で拒むと期待する。途中で更新しない期待は変えない。
- `test_confirm_plu_export_saved_req402_exported_at_updated` と `test_confirm_plu_export_saved_req402_operation_log_recorded`。期待は変えず、要求を準備の結果から作る形に直す。識別値と行の照合値が要るからだ。
- `src-tauri/src/seed_demo.rs` の `test_seed_req402_supports_plu_export_three_bucket_demo`。消す `GroupPriceMismatch` を参照し、件数 101・102 を期待している。そろわない群は各品の行を出す（33 §16.4 手順 3）。見本の品は店内コードを持たない（`rg -n 'instore' src-tauri/src/seed_demo.rs` は 0 件）ので、その群の 2 品は `MissingInstoreCode` になり、件数も変わる。件数は実装の PR で合成の入力から数え直す（未実測）。
- `src/features/plu-export/PluExportPage.test.tsx` の「REQ-402 shows JAN correction guidance when all prepared targets are excluded」。文の中の 13 桁の案内を期待している。`plu_all_excluded` の値と `plu_excluded` の一覧から、理由ごとの案内を出す形にする。
- 同じ file の「REQ-907 / 67 §67.11: prepare が未照合で拒まれたら summary を読み直し、未照合の知らせだけを出す（汎用の失敗欄と再試行を出さない）」。mock の error を、文の頭の `register_snapshot_required:` から `kind` の値に替える。期待は変えない。
- 同じ file の version 1 の状態を使う 8 本（「keeps a saved pending export recovery state without PLU file bytes」「shows an unparsable saved time of a restored pending export as is」「restores saved pending export after returning to the page」「lets the operator discard a restored pending export and re-export」「clears an invalid saved pending export recovery state」「rejects saved pending export recovery state with non-allowed fields」「shows the CV17 recovery note as a separate warning alert after save」「shows the CV17 recovery note in the restored pending export alert」）。67 §67.8.1 は version 1 で確定させないので、状態を version 2 に直す。file の中身を持たないこと、読めない日時をそのまま出すこと、破棄、不正な状態を消すこと、許さない欄を拒むこと、CV17 の回復の文を 2 か所に出すことの保証は残す。
- `src/features/daily-sales/components/ExportBar.test.tsx` の `PRINT_NOTICE` と、`src/components/layout/RootLayout.test.tsx` の案内の文。Ctrl+P の文を S10 の 4 の文に替える（TD-1496、今の画面の名）。

## Acceptance Criteria

次の各項目は、記載した結果がすべてそろえば PASS、それ以外は FAIL。

- AC1 `src-tauri` で `cargo slot test`。下の Test Plan の Rust の試験と、既存の REQ-402・REQ-907 の PLU と全枠照合の試験が通る。期待を直した試験は、Scope の一覧にあるものだけだ。
- AC2 repo 直下で `npm run generate:routes`、続けて `npm test`。PLU 書出し・商品一覧・印刷・home の試験が、Test Plan の結果に一致する。
- AC3 `src-tauri` で `cargo slot run --bin generate_bindings`、`cargo slot run --bin generate_traceability` と同じ command の `-- --check`、repo 直下で `npm run typecheck` がすべて exit 0。生成し直しで差分が増えない。販売番号の先頭の 0 と null を区別し、知らない理由の値は拒む。`finite_enum_contract_tests.rs` に、S8 の 4 の enum と `CmdErrorKind` の 4 値がある。
- AC4 書出しの file。合成の DB で Full を書き出す。file の `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` の列の全行の集合が、試験が合成の入力から別に書いた期待の集合と過不足なく一致する。期待の集合は、対象の各品の販売番号に 1 行と、売価と税率がそろう群の元JAN に 1 行だ。8 桁は埋めずに出る。割当の合わない品・番号の不正な品・空き枠の無い品と、売価か税率がそろわない群の店内コードの無い品は、file に無く、`excluded` に理由の値つきで出る。同じ DB で書き出し直すと、同じ番号は同じ memory No. で、`export_id` は前と違う。
- AC5 確定。売価か税率の違う群 A・B を書き出して保存し、閉じて開き直す。A だけを選んで確定すると、A だけが反映済みになり、B は `NotVerified` で未反映に残る。別の試行で、確定の前に書き出し直してから前の回の `export_id` で確定すると拒まれ、A・B とも未反映のままだ。確かめは、DB を閉じて開き直す Rust の `group_confirm`・`export_id` の試験と、アプリを閉じて開き直す `## L3` の「群ごとの確定と再起動」「書き出し直し」の行で行う。
- AC6 docs。`bash scripts/doc-consistency-check.sh` が exit 0・ERROR 0。`docs/Plans.md` の関門 21 の文が挙げる残りは、①の Windows L3・③の runtime・初回の実機確認だけだ。`docs/backlog.md` の `instore-code-d188` の項目が runtime の残りとして挙げるのは③・④だけだ。`rg -n 'runtime待ち' docs/function-design/33-biz-plu-export-service.md docs/FUNCTION_DESIGN.md` に②を指す行が無い。`rg -n '店内コードの表とラベルは商品検索・一覧の画面から' docs/function-design/56-ui-daily-sales.md` が 1 件以上当たる。

## Design Readiness

この lane の着手は owner が 2026-12-15 に承認した（回答台帳 TD-1493）。設計の正本は D-188・D-189、33 §16.2–16.6、25 §12.2–12.3、23 §13.3.1、41 §17.6、67 UI-08-D3・D7・D8・§67.7・§67.8.1・§67.9・§67.11・§67.12a、50 §50.6・UI-01a-D10〜D12、51 UI-01b-D2、56 UI-09a-D18、plu-tables の `app_settings` の節、71 §71.7 手順 6a の 4・6、30 §4.3・§4.4 手順 5a。これらは設計の lane（PR #343）で正本に入り、①（PR #350）が一部を実装した。②の範囲は、設計計画の契約 4・7 と、その Ledger の 3・6・7・8・12・TD-1168 (2)・制約の行（②の入口）だ。

今の code と照らすと、次のことが分かった。①で入っていた分は、店内コードの欄・採番・予約、`is_valid_sales_number`、`check_instore_assignment`・`find_products_by_sales_number`（どちらも `cfg_attr(not(test), expect(dead_code))` で、②と③が最初の呼出し側になる）、全枠照合の TX の中での発番待ちの解除（33 §16.3）、復元で `plu_export_id` を消すこと、商品一覧の店内コードと元JAN の表示だ。まだ無い分は、Scope の S1〜S11 の全部だ。準備と確定は今も 13 桁の `jan_code` で群を作って 1 行にまとめ、売価か税率の違う群を除外している（`prepare_plu_export` の `GroupPriceMismatch`）。`PluExcludedReason` は serde を持たず、CMD の手書きの表で文字列にしている。画面は未照合の拒否を、文の頭（`message.startsWith("register_snapshot_required")`）で見分けている。`export_id`・群の確定・行の種類・`get_instore_barcodes`・「レジ」の列と `plu_target` の絞り込みは、code にも bindings にも無い。

設計の空きと、この計画での扱いは次のとおり。どれも技術の詳細か、owner が決めた振舞いの書き写しなので、計画で決めて正本へ書く（S13）。

- 回の記録の形。33 §16.5 は識別値の照合を決めているが、今回の行との結び付き方が無い。識別値だけでは、後の回の識別値に前の回の行を混ぜた要求を拒めない。`plu_export_id` の値に、識別値・行の照合値・そろわない群を入れる（S3 の 6、S4 の 1）。既にある 1 行を使うので、migration も新しい表も要らない。
- 1 品が 2 つの行に載るときの数え方。そろう群の店内コードのある品は、自分の行と元JAN の行の 2 つに載る。33 §16.5 には、この数え方が無い。S4 の 2・4 の形にする。
- 止まった理由の値。67 §67.11 は理由の値で分けると決めているが、wire に値が無い。`CmdErrorKind` の 4 値にする（S8 の 2。理由はそこに書いた）。
- 待ちの返し方。41 §17.6 は、未反映の一覧と準備が発番待ち・PLU 書出し待ちを返すと決めているが、未反映が 0 件のときに返す行が無い。どちらも店全体の状態なので、`get_plu_slot_summary` に持たせる（S6）。
- 再起動の後の番号。67 §67.8.1 は `getProduct` の今の値を確定の要求の `scanning_code` に入れると決めている。しかし、サーバーも今の商品と比べるので、今の値同士の比べになり、何も確かめない。番号は要求から外し、サーバーが枠に残った準備の時の番号と今の商品を比べる（S4 の 3）。41 と 67 を同じ PR で直す。
- 商品一覧の選び方。50 §50.6 に選択の契約が無く、行の押下で詳細を開く UI-01a-D17（D-138、未実装）と食い違う。owner の決定（下の 7）で行の押下を選択にし、50 §50.6 に書き、UI-01a-D17 は関門 20 で決め直す（S10 の 2、S13）。
- ラベルの用紙。寸法と配置は店の答え待ちで、固定するのは「選んだ 1 品ごとに 1 片」だけにする（S10 の 3）。
- 67 §67.12 は、PLU の file の値の形を変える PR に CV17 とレジの実機の L3 を求める（D-168 の改訂）。②は 8 桁と先頭 `24` の番号を出すので当たる。一方、8 桁をレジで照会する確かめは、owner が導入の夜に置いた（TD-1171 (4)、PLU-15 の「初回(f)で照会」）。そこで、CV17 が写しに取り込めるかは②の L3 で確かめ、レジで照会する確かめは導入の夜のままにする（下の「決まったこと」の 2）。
- 一括売価改定の表は backlog が②の入口に挙げるが、77 に契約が無い。表示は変えず、試験の入口としてだけ使う（非目的）。
- 絶対の保証は「刷るたびに番号を振らない」と「前の回の確認で反映済みにしない」の 2 つだ。前者は、`get_instore_barcodes` が書込みを持たないことで支え、書込みを拒む接続で取得できる試験を置く。後者は、回の照合を確定の TX の最初に置くことで支え、書込みを拒む接続で拒否が返る（書込みに届く前に拒む）試験を置く。

### 決まったこと（owner の答え）

起票の時点で owner へ 4 つの問いを出し、2026-12-15 に答えを得た（回答台帳 TD-1496）。答えは「全部おすすめのとおり。ただし、前に答えた所は前の答えを使う」だった。前の答えは TD-1160・TD-1168 (2)・TD-1171 (3)・TD-1171 (4)（いずれも 2026-12-08）で、原文は回答台帳にある。決まったことと、この packet の行き先は次のとおり。

1. 紙と印刷の形（TD-1496、TD-1160）。表は A4 の縦、ラベルは店の用紙にし、どちらも Windows の印刷の画面 1 つから出す。ラベルは店で用意し、アプリは単品と複数品のバーコードを出す（TD-1160）。選んだ品ごとに刷り、枚数は印刷の画面の部数で増やす。6 の答えを待つ間に固定するのは、選んだ 1 品ごとに 1 片を出すことだけだ。実寸の確かめは `## L3` の「店の紙で刷る」の行に置く。行き先は S10・S13。
2. 実機の確かめの置き場（TD-1496 と、前の答えの TD-1171 (3)・(4)、TD-1168 (2)）。前の答えに当たる確かめは④のままにし、②に二重に置かない。実在の品の紙をレジでその場の登録で読み、取り消して読み直す確かめは予行の日（TD-1171 (3)）、8 桁をレジで照会する確かめは名指しの 1 品で導入の夜（TD-1171 (4)）に行う。値段と税率がそろう群は元JAN の行を書き続け、違う群はレジで元JAN の登録を消す案内を出す（TD-1168 (2)、S3・S9）。前の答えに当たらない 2 つは、②の Ready の前の `## L3` に置く。1 つは、SD の写しと CV17 で、先頭 `24` の行を取り込めるか、元JAN の行だけを消して色の行が残るかを確かめることだ（レジへは書かない）。もう 1 つは、店のレジで登録の無い番号を照会し、出た表示を控えることだ。8 桁の行を CV17 が写しに取り込めるかも、写しへの取込みだけの確かめとして同じ行に入れる。レジへは書かないので、TD-1171 (4) の確かめとは重ならない。行き先は S9・S12・S13 と `## L3`。
3. Ctrl+P の紙の文（TD-1496）。入口を名指す文にする。名前は今の画面に合わせ、「店内コードの表とラベルは商品検索・一覧の画面から」とする（S10 の 4）。行き先は S10・S13。
4. 古い色違いの群で店内コードの無い品（TD-1496）。売価か税率がそろわない群なら、「店内コードがまだありません」の理由で要修正にし、番号入りCSV の準備へ案内する。行き先は S3・S13。
5. 商品一覧での選び方（回答台帳 TD-1499・TD-1501・TD-1502）。選んだ品をまとめて刷る。選び方は Google ドライブのように、Ctrl・Shift を押しながらの選択と、引っ張る選択を入れる。今の表のまま行を選べるようにし、見せ方の完成形は関門 20 で決める。ページを移っても選択を覚え、選択中の数と「選択を解除」を出す。行き先は S10 と Test Plan の barcode_print の行。
6. ラベルの用紙（回答台帳 Q-119、TD-1498・TD-1504、店主に問い合わせ中）。店はラベルの機械を持たず（L-158）、エーワンの「ラベル屋さん10」でバーコードを作っているらしい。A4 に何面も並ぶシール用紙なら、寸法と配置は答えで決める。扱いは S10 の 3。
7. 2026-12-15 の追加の答え（回答台帳 TD-1505。原文「1はおすすめ、2もおすすめでやってみる」）。(1) 売価か税率のそろわない群に店内コードの無い品がいるときは、元JAN を消す案内も群の選択も出さず、その品の品名を挙げて「先に番号入りCSV で店内コードを付けてください」と出す。(2) 商品一覧で行を押すとその品を選び、詳細はダブルクリックか「詳細」ボタンで開く前提にする。50 UI-01a-D17 は関門 20 で決め直す。行き先は S9・S10・S13。

5〜7 は、その後の owner との相談で加えた（2026-12-15）。表の印刷と商品の選び方は決まった。ラベルの寸法と配置は店の答えを待ち、S10 の 3 のとおり扱う。CV17 とレジの確かめは実装の後の L3 で行い、その結果で S9 の消す案内を残すかが決まる。この扱いは S9 の 3 に書いた。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
| --- | --- | --- | --- | --- |
| 設計計画の契約 4（販売番号の 1 行・1 枠）、TD-1156・TD-1172、REQ-402 | 30 §4.3、33 §16.4 手順 2・6、25 §12.3 b | S1・S3 | sales_number_rows、format_8_13 | L3「PLU 書出し」 |
| TD-1168 (2)、D-028、D-117 (1)（条件付き元JAN の行、そろわない群、元JAN の登録を消す案内） | 33 §16.4 手順 3、§16.6、67 UI-08-D8・§67.9 | S3・S7・S9 | sales_number_rows、dirty_tracking、plu_page_groups | L3「PLU 書出し」「CV17 の写しで元JAN の行だけを消す」 |
| TD-1496・TD-1505 (1)（店内コードの無い品の除外の理由と、その品を含む群の案内） | 33 §16.2・§16.4、67 §67.9 | S3・S9・S13 | sales_number_rows、plu_page_groups、plu_page_stops | L3「PLU 書出し」「群ごとの確定と再起動」 |
| 71 §71.7 手順 6a の 6（割当の照合を②に渡す）、①の `check_instore_assignment` | 30 §4.3、33 §16.2・§16.4、41 §17.6、67 §67.9・§67.12a | S3・S8・S10 | assignment_gate、instore_barcodes | L3「表とラベル（複数品のラベル）」 |
| 33 §16.4 手順 4・5、SPEC-PLS-D3〜D5（枠の採用） | 33 §16.4、plu-tables | S3 | slot_adoption | 非対象（自動試験） |
| UI-08-D7、33 §16.4・§16.5 の回の記録（識別値・行の照合値・群） | 33 §16.4・§16.5、plu-tables の `app_settings` の節、41 §17.6、67 §67.7・§67.8.1、71 §71.7 手順 6a の 4 | S3・S4・S9 | export_id、plu_page_recovery | L3「群ごとの確定と再起動」「書き出し直し」 |
| TD-1168 (2)、33 §16.5 の群の確定と、1 品が 2 つの行に載るときの数え方 | 33 §16.2・§16.5、41 §17.6、67 §67.9 | S4・S9 | group_confirm、row_confirm、plu_page_groups | L3「群ごとの確定と再起動」 |
| 67 §67.11 の止まった理由の値（文の頭で分けない） | 33 §16.3・§16.4・§16.5、41 §17.4・§17.6、67 §67.8.1・§67.11 | S3・S4・S8・S9 | plu_page_stops、plu_page_recovery、wire_roundtrip | 非対象（自動試験） |
| 23 §13.3.1、33 §16.3（8 桁の枠と、対象の商品の無い枠） | 23 §13.3.1、33 §16.2・§16.3 | S2・S5 | snapshot_jan8、snapshot_by_sales_number | L3「翌日の締めの照合」 |
| 33 §16.6.1、41 §17.6（未反映の一覧と待ちの別） | 33 §16.6.1、41 §17.6、67 §67.9 | S6・S9 | dirty_list、plu_page_groups | L3「PLU 書出し」 |
| 30 §4.4 手順 5a（商品の変更で群の行を比べる） | 30 §4.4、33 §16.6 | S7 | dirty_tracking | 非対象（自動試験） |
| 設計計画の契約 7、TD-1159・TD-1160・TD-1496・TD-1498、Q-084（表とラベル、紙の形、Ctrl+P の文） | 67 §67.12a、41 §17.6 の `get_instore_barcodes`、30 §4.3、56 UI-09a-D18 | S8・S10・S13 | instore_barcodes、barcode_print | L3「表とラベル」の 7 行、「店の紙で刷る」 |
| TD-1499・TD-1501・TD-1502・TD-1505 (2)（商品一覧の選び方） | 50 §50.6、50 UI-01a-D17 | S10・S13 | barcode_print | L3「表とラベル（選ぶ操作）」 |
| 67 §67.12（PLU の file の値の形を変える PR の実機の確かめ）、TD-1496、TD-1171 (4) | 67 §67.12、`docs/plu-export-and-real-csv-verification.md` PLU-15、`docs/initial-load-runbook.md` 流れ 3 の (e)・(f) | S12・S13 | l3_fixtures（②の組） | L3「CV17 の写しで元JAN の行だけを消す」「店のレジで登録の無い番号を照会」。レジでの 8 桁の照会は④（流れ 3 の (f)） |
| D-189、UI-01a-D10〜D12、UI-01b-D2 | 50 §50.4・§50.7・UI-01a-D10〜D12、51 UI-01b-D2 | S8・S11 | plu_filter | L3「商品一覧のレジの列」 |
| backlog の「各項目の生成義務」、D-052 の C14・C18 | 41 §17.9、`docs/architecture/cmd-task-specs.md` CMD-08、`src/lib/invalidation-contract.ts` | S8 | wire_roundtrip | 非対象（自動試験） |
| TD-765 の B | `docs/Plans.md` 関門 21、`docs/backlog.md` `instore-code-d188` | S13 | AC6 の `rg` と doc-consistency-check | 非対象 |

## Test Plan

Test Name は試験の組だ。Rust の試験は `test_<組>_req<NNN>_` で始め、frontend の試験は名前に組と REQ を入れ、`rg` で引けるようにする。実名は実装の PR で決める。入力・境界の出所は [設計計画の Test Plan](2026-12-08-instore-code-design.md#test-plan) の②の行（「群ごとの PLU 確定（②）」）と、backlog の②の行だ。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
| --- | --- | --- | --- | --- |
| 33 §16.4 手順 2・3・6 | 群の一部の値段で元JAN を書く・行が重なる・余分な行を出す | Rust 境界 | sales_number_rows | 単独の 13 桁の品、JAN-8 の品、元JAN の無い品、売価と税率のそろう群（赤・青と、店内コードの無い白）、そろわない群（緑・黄と、店内コードの無い黒）を Full で書き出す。file の全行の番号の集合が、試験が別に書いた期待の集合（各品の販売番号に 1 行、そろう群の元JAN に 1 行）と過不足なく一致する。元JAN の行の対象キーは赤・青・白で、白は自分の行を持たない。`target_product_codes` に重なりが無い。黒は `MissingInstoreCode` で、文の案内は画面が持つ。Diff で黄だけを未反映にすると、緑の行も含まれる。売価だけを変えた入力と税率だけを変えた入力の、どちらでも群はそろわない側になる。そろう群の判定を外す、または白の行を元JAN の行と別に足す一時の変更で落ちる。 |
| 25 §12.3 b、TD-1156 | 8 桁を書けない・不正を通す | IO 往復 | format_8_13 | 8 桁（先頭 0 を含む）と 13 桁の有効な番号が、同じ 11 列・CP932 で埋めずに出る。全桁 0 の 8 桁・13 桁、検査数字違い、7 桁・9 桁、英字は `InvalidScanningCode`。照合の値は file の行と同じ byte 列から作る。検査数字の計算を IO に寄せた後も、`biz/jan_code.rs` の既存の試験（EAN-13・EAN-8）が通る。検査を 13 桁だけに戻す一時の変更で落ちる。 |
| 71 §71.7 手順 6a の 6 | 割当の合わない番号を書く | Rust＋合成の復元 | assignment_gate | 予約の欠落した品と、割当の合わない品を合成で別々に作る。準備は 2 品とも `AssignmentMismatch` の要修正にし、ほかの品は書き出す。予約と商品は変えない。準備で照合を飛ばす一時の変更で落ちる。商品の欠落は準備に現れないので、`instore_barcodes` で試す。 |
| 33 §16.4 手順 4・5 | external を横取りする・枠がずれる・元JAN の行を欠く | Rust 状態の遷移 | slot_adoption | 同じ販売番号の管理枠があればそれ、無ければ同じ番号の最小の external を採用、無ければ最小の free を予約する。新しく付けた店内コードは、別の番号の external を使わない。個別の行の空きが無ければその品だけ `NoFreeSlot`。そろう群の元JAN の行だけが空きを取れなければ、群の対象品が全部 `NoFreeSlot` になり、群のどの行も file に無く、色の行の既存の枠は保たれる。同じ DB で準備し直すと同じ memory No.。既存の `test_prepare_plu_export_req907_adopts_min_external_before_free` と `test_prepare_plu_export_req907_uses_min_free_and_sticky_allocation` の保証を引き継ぐ。 |
| 33 §16.4・§16.5 の回の記録 | 前の回の行や確認で確定する | Rust 状態の遷移・負の試験 | export_id | 準備のたびに識別値が変わり、内容が同じなら行の照合値は同じ。準備 1 → 準備 2 → 準備 1 の識別値での確定、準備 2 の識別値に準備 1 の行を混ぜた確定、同じ内容を準備し直した後の前の識別値での確定は、どれも `plu_export_stale` で拒まれる。拒む試験は `PRAGMA query_only` の接続で確定を呼び、書込みの error でなく拒否が返ることと、商品・枠・`plu_dirty` が前と同じことを見る。DB を閉じて開き直しても、準備 2 の値なら確定できる。復元の後は記録が無く、どの値でも拒む。照合を外す、または照合を commit の後へ動かす一時の変更で落ちる。 |
| 33 §16.5 の群 | 照会していない色・別の群を流用する | Rust 状態の遷移・負の試験 | group_confirm | そろわない群 A・B を書き出す。A だけを `confirmed_groups` に入れると、A は `Confirmed`、B は `NotVerified` で未反映のまま。A の色の行を 1 つ落とすと、落とす色が先でも後でも `MissingColorRow`。保存の後に A の 1 品の売価を変えると `RowMismatch`。保存の後に A の 1 品の元JAN だけを直す（店内コードは同じ）と、その品の 11 列は変わらないが、群の対象品が準備の時と違うので `RowMismatch`。店内コードの無い品を含む群を選ぶと `MissingColorRow`。記録の群に無い元JAN を入れると、全体を `plu_export_stale` で拒む。同じ要求の再試行は同じ結果を返す。群の照合を色の行の一部だけで判定する一時の変更で落ちる。 |
| 33 §16.5 の行と品の数え方 | 1 品の 2 つの行の片方だけで外す・二重に数える | Rust 状態の遷移 | row_confirm | そろう群 G（A と B。どちらも店内コードあり、A が代表）を Full で書き出すと、A の行・B の行・元JAN の行 J[A,B] の 3 行になり、要求の商品の集合 {A,B} で確定できる。保存の後に B の名称だけを変えると（代表は A なので J の hash は同じ）、A は外れ、B は `remaining_products` に 1 回だけ載り、`updated_count` は 1。保存の後に G へ同じ売価と税率の品を足すと、J の対象が変わるので A・B とも残る。店内コードの無い C を含むそろう群では、C は元JAN の行にだけ載り、その行が通れば外れ、数えるのも 1 回だけ。保存の後に店内コードの無い単独品の JAN を直すと、その品は `NumberChanged` で残る。要求の商品の集合が行の対象の和集合と違えば拒む。行ごとに未反映を付け外しする（後の行が前の行の結果を上書きする）一時の変更で落ちる。 |
| 23 §13.3.1 | 8 桁の枠を別の番号と見る | IO 境界 | snapshot_jan8 | `12345678EEEEEE` は `12345678`、`01234565EEEEEE` は先頭の 0 を保った `01234565`、素の 8 桁はそのまま、14 桁の全ゼロだけが空、`00000000EEEEEE` と `123456789012EE` は raw のまま。8 桁の戻しを外す一時の変更で落ちる。 |
| 33 §16.3、§16.2 の対象 | 消した元JAN の枠で群を未反映に戻す | Rust 状態の遷移 | snapshot_by_sales_number | 同じ売価と税率の A・B の群を書き出して確定する（元JAN の枠は active）。一括値上げで A だけを上げ、両方の色の行を確定する。翌日の全枠照合が新しい精算回数で `Refreshed` を返したことを先に確かめる。そのうえで、元JAN の枠が空でも A・B は未反映に戻らない。そろう群の色の枠が空なら、その品だけが未反映に戻る。8 桁の品の枠に `EEEEEE` 付きの観測があれば、同じ番号として保つ。判定を `jan_code` の一致に戻す一時の変更で落ちる。 |
| 33 §16.6.1、41 §17.6 | 未反映の一覧が番号を取り違える・待ちを返せない | Rust＋CMD | dirty_list | 各品に販売番号が付き、そろう群の品にだけ元JAN の行の番号が付く。件数は品の数で、元JAN の行を数えない。`get_plu_slot_summary` の `instore_issue_wait` は、未反映が 0 件のときも発番待ちの有無と一致する。 |
| 30 §4.4 手順 5a | 群の行の変化を見逃す | Rust | dirty_tracking | そろう群の代表を廃番にすると、新しい代表が未反映になる。1 品の売価を変えて群がそろわなくなると、その品は未反映になり、次の Diff に群の全員が入る。既存の `test_toggle_discontinue_req907_marks_new_representative_dirty_when_row_changes` と `test_update_product_req907_untarget_marks_new_representative_dirty_when_row_changes` の保証を引き継ぐ。 |
| 67 §67.7・§67.8.1 | 再起動で確定を失う・古い回で確定する・前の選択が残る | 画面 | plu_page_recovery | 保存の後に画面を作り直すと、version 2 の状態から確定でき、要求に `exportId`・行・選んだ群の元JAN が入り、番号は入らない。version 1、`exportId` の欠け、形の違う状態では確定を呼ばず、再準備へ案内し、未反映の一覧を消さない。読めない JSON は消して通常の画面になる。群 A を選んだ後に B を準備して保存を取り消すと、A の状態と選択が消え、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」が出る。B の保存に失敗した後に画面を作り直しても、A の復帰の知らせは出ない。`plu_export_stale` の失敗では状態を消し、再試行の導線を出さない。ほかの確定の失敗では状態を残して再試行でき、成功と「破棄して再書出し」で消える。 |
| 67 §67.9、UI-08-D8 | 選んでいない群を送る・確かめの片方だけで送る | 画面 | plu_page_groups | 売価か税率の違う群を、`getProduct` で読んだ品名と元JAN で並べる（保存の直後も再起動の後も同じ）。「色の行がすべて照会と合った」だけ、または「元JAN の登録が無いと確かめた」だけに印を付けた群は送らず、両方に印を付けた群だけを `confirmedGroups` で送る。店内コードの無い品を含む群には、消す案内と印の欄が無く、その品の品名と「先に番号入りCSV で店内コードを付けてください」が出る（TD-1505 (1)）。ほかの群には、レジで元JAN の登録を消す案内が出る。群ごとの結果を出し、`NotVerified` の群には品名と owner へ知らせる案内を出す。未反映の欄は販売番号を出す。発番待ちと照合待ちは別々の知らせで出る。 |
| 67 §67.11 | 文の頭で止まった理由を取り違える | 画面 | plu_page_stops | `register_snapshot_required` は照合の状態を読み直し、汎用の失敗欄と再試行を出さない。`plu_no_targets` は「PLU書出しが必要な商品はありません。」を出す。`plu_all_excluded` は `plu_excluded` の一覧を部分の除外と同じ表で出し、保存の画面を開かない。表の理由の文は値ごとに分かれ、`MissingInstoreCode` は番号入りCSV へ案内する。同じ文で `kind` だけが違う 2 つの失敗が、別の案内になる。部分の除外では表と保存が両方出る。ホームの未反映の数は、一覧の件数（0 件を含む）と同じだ。 |
| 41 §17.6 `get_instore_barcodes` | 刷るたびに番号を振る・割当の合わない番号を刷る | Rust＋CMD | instore_barcodes | `PRAGMA query_only` の接続でも取得でき、書込みを足す一時の変更で落ちる。照合できた品の品名・元JAN・店内コードを返す。除く理由を 1 つずつ別の品で作り、どれも理由の値つきで除く: 無いキー（`product_missing`）、店内コードの無い品（`no_instore_code`）、予約の欠落（`reservation_missing`）、割当の不一致（`assignment_mismatch`）、割当は合うが検査数字の違う番号（`invalid_number`）。空と重複の入力は拒む。 |
| 67 §67.12a、50 §50.6、56 UI-09a-D18 | 違う番号のバーを刷る・全部除いても刷る・選択が食い違う | 画面 | barcode_print | 既知の 13 桁の番号で、描いたバーの並び（左の 6 桁の組の選び方を含む）が EAN-13 の規則に一致する。同じ元JAN の仲間が並び、元JAN の無い品は別に出る。照合できた品には「番号を照合できました」、除く品には品名と理由が出る。全部を除くと `window.print()` を呼ばない。選び方は、行の押下で 1 品だけ、Ctrl で足し外し、Shift で今のページの中の範囲、引っ張るとなぞった行、Space で足し外し、Shift と上下の矢印で範囲が選ばれる。ページを移ると Shift の起点が消え、選択は残る。検索の条件を変えても選択中の数は変わらない。「選択を解除」で 0 になる。「修正」を押しても選択は変わらず、商品修正から戻っても残る。「商品管理」の「商品検索・一覧」（`/products`）と「PLU書出し」（`/products/plu-export`）の両方で、メニューから入って 1 品と複数品を選び、刷るまで進め、「刷る」は選んだ品だけの商品コードを渡す。ラベルは選んだ 1 品ごとに 1 片で、表は A4 の縦の印刷の CSS、ラベルはそれと分けた用紙の寸法で描く。紙を描いている間は Ctrl+P の案内を描かず、2 つの紙の一方だけを閉じた時点でも描かない。同じ紙が終わりを 2 度知らせても、数は 1 度だけ減る。紙を描いていないときの案内は S10 の 4 の文と一致する。描いている数を 1 つの印に戻す一時の変更で落ちる。 |
| UI-01a-D10〜D12、UI-01b-D2、50 §50.7 | レジの列と絞り込みが食い違う・解除で戻らない | 画面＋DB | plu_filter | 「レジ」の列が `plu_target` と一致する。3 択で全件を絞った結果と総件数が合う。`plu_target` の省略・null・false・true を区別して送り、旧い `plu=pending` は「すべて」として読む。「レジ」だけで 0 件にすると「絞り込みを解除」が出て、押すと全件に戻り、並び順と表示件数は保たれる。商品修正から同じ条件に戻り、設定を変えて条件から外れた品は一覧から消える。 |
| 生成義務、D-052 | wire の取り違え | serde＋生成 | wire_roundtrip | 販売番号の先頭の 0 と null を往復で保つ。知らない理由の値・行の種類・群の結果・`kind` を拒む。`plu_excluded` は `plu_all_excluded` のときだけ値を持つ。新しい command が両方の登録にある。準備と確定の後に C18・C14 の query が古くなる。 |
| L3 の入力物 | L3 の期待と DB がずれる | 合成の物の読み戻し | l3_fixtures（②の組） | 合成の DB と SD の写しから、各品の販売番号・群の別・枠・照合の後の状態が L3 の表の期待と一致する。CV17 の写しで使う 2 つの PLU の file は、1 つ目が先頭 `24` の色の行 2 行と元JAN の行 1 行、2 つ目が 8 桁の行 1 行だけで、どちらも 11 列・CP932・CRLF で、検査数字が合う。 |

既存の試験の失敗の側の保証（`test_import_plu_register_snapshot_req907_reconciliation_table` の残りの行、`test_import_plu_register_snapshot_req907_rolls_back_settings_log_and_slots`、`test_confirm_plu_export_saved_req402_rejects_invalid_sets_and_rolls_back` の途中で更新しないこと、`test_restore_assignment_req907_req402_jan_cleared_product_is_excluded_from_plu_export_with_reason`）は引き継ぐ。最後の試験は、元JAN を空にされた品の販売番号が無いので `MissingJan` のまま通る見込みだ。

## L3

表の最初の 12 行は、隔離した Windows で、開発の build と S12 の合成の物を使う。残りの 3 行（店の紙で刷る、CV17 の写しで元JAN の行だけを消す、店のレジで登録の無い番号を照会）は 67 §67.12 の実機の確かめで、②の Ready の前に owner か管理者が行う（TD-1496）。どの行も、操作をして記載の結果がすべてそろえば PASS、それ以外は FAIL。

| 画面 | 到達手順 | 合格の形 |
| --- | --- | --- |
| PLU 書出し | 合成の SD の写しを「売上データ取込み」の「SD から読む」で読み、取り込まずに「PLU書出し」を開く。「全件を書き出す」で保存し、保存した file をメモ帳で開く | 上部に「レジの登録状況: …（売上データ取込みで SD を読んだとき。精算 {n} の締め）」が出る。file の `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` の列に、合成の各品の販売番号が 1 行ずつあり、8 桁は 8 桁のまま、先頭の 0 も残っている。売価と税率がそろう群だけ元JAN の行がある。割当の合わない品と、売価か税率がそろわない群の店内コードの無い品は file に無く、「書出しに含めなかった商品（要修正）」に品名と理由が出る。後者の理由は「店内コードがまだありません」で、番号入りCSV の準備へ案内する。未反映の欄に販売番号が出る |
| 群ごとの確定と再起動 | 上の続き。アプリを閉じて開き直し、「PLU書出し」を開く。売価か税率の違う群 A の「色の行がすべて照会と合った」にだけ印を付け、群 B の「元JAN の登録が無いと確かめた」にだけ印を付ける。続けて群 A のもう 1 つにも印を付け、「この書出しを未反映から外す」を押す | 開き直すと「保存済みで未確認のPLU書出しがあります」が上部に出る。群 A は反映済みになり、印が片方だけの群 B は品名と理由つきで未反映に残る。店内コードの無い品を含む群には、消す案内と印の欄が無く、その品の品名と「先に番号入りCSV で店内コードを付けてください」が出る。ホームの未反映の数が、反映した品の数だけ減る |
| 書き出し直し | 別の試行。群を 1 つ選んで 2 つの確かめに印を付け、確定せずに「差分を書き出す」を押す。保存先を選ぶ画面でキャンセルする。続けてアプリを閉じて開き直し、「PLU書出し」を開く | キャンセルの後に、前の印が消え、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」が出る。どの群も反映済みにならない。開き直した後に「保存済みで未確認のPLU書出しがあります」は出ない |
| 翌日の締めの照合 | 上の 2 行目の続き。S12 の翌日の SD の写しを「SD から読む」で読み、「PLU書出し」を開く | 先に、「レジの登録状況」の精算回数が写しの新しい回数で、日時がこの読取りの時刻になったことを見る（照合した印。67 §67.12）。そのうえで、未反映の一覧に、枠を空にした色の品だけが戻っている。反映した群のほかの品と 8 桁の品は戻っていない |
| 商品一覧のレジの列 | 左のメニューで「商品管理」を開き、「商品検索・一覧」を押す。「レジ」の絞り込みを 3 つとも選ぶ。検索の語を入れて 0 件にし、「絞り込みを解除」を押す。1 品の「修正」を開いて保存し、一覧へ戻る | 「レジ」の列に「載せる」か「載せない」が文字で出て、絞り込みと合う。「絞り込みを解除」で全件に戻る。修正から戻ると同じ絞り込みのまま |
| 表とラベル（1 品の表） | 「商品検索・一覧」で 1 品の行を押して選び、表を刷る | 表に品名・人が読める番号・バーが出る。番号は商品の画面の店内コードと同じで、「番号を照合できました」が出る |
| 表とラベル（選ぶ操作） | 同じ一覧で、Ctrl を押しながら 2 品を押す。Shift を押しながら離れた行を押す。押したまま 3 行を引っ張る。行にフォーカスして Space と、Shift と下の矢印を押す。次のページへ移って 1 品を Ctrl で足し、前のページへ戻る。「選択を解除」を押す | どの操作でも、選んだ行と画面の選択中の数が合う。ページを移っても前のページの選択が残る。「選択を解除」で選択中の数が 0 になる |
| 表とラベル（複数品のラベル） | 同じ元JAN の 2 品と元JAN の無い 1 品、割当の合わない 1 品を選んでラベルを刷る | 同じ元JAN の 2 品は並び、元JAN の無い品は別に出る。選んだ品ごとに 1 片ずつ出る。割当の合わない品は、品名と理由つきで除かれる |
| 表とラベル（取消と刷り直し） | 上の続き。印刷の画面を 1 度キャンセルしてから刷り直す | 商品の画面の店内コードが、キャンセルと刷り直しの前と同じだ |
| 表とラベル（全部を除く） | 割当の合わない品だけを選んで刷ろうとする | 印刷の画面が開かず、その品の品名と理由が出る |
| 表とラベル（PLU 書出しの画面から） | 「PLU書出し」の未反映の一覧で、1 品を選んで表を刷る。続けて 2 品を選んでラベルを刷る | どちらも「商品検索・一覧」から刷ったときと同じ形で出る |
| 表とラベル（Ctrl+P） | 「商品検索・一覧」に戻る。表もラベルも刷っていない状態で Ctrl+P を押す | 印刷プレビューの先頭に「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。」が出る |
| 店の紙で刷る | 店のプリンターと店のラベルの用紙を使う。開発の build の「商品検索・一覧」で、1 品の表を刷る。続けて、同じ元JAN の 2 品と元JAN の無い 1 品のラベルを、Windows の印刷の画面から刷る。もう一度、部数を 2 にしてラベルを刷る | どちらも印刷の画面は 1 つだけ開く。表は A4 の縦に収まり、文字とバーが余白で欠けていない。ラベルは選んだ 1 品ごとに 1 片で、用紙の片に収まり、1 片が 2 枚の紙に分かれず、欠けていない。寸法と配置は、店の答えで決めたもの（S10 の 3）を使う。刷った番号は商品の画面の店内コードと同じだ。部数 2 では、各品が 2 片ずつ出る。紙をレジで読む確かめは、この行では行わない（TD-1171 (3) の予行で行う） |
| CV17 の写しで元JAN の行だけを消す | SD の写しの `AUTOPGM` を、写しと同じ日付の folder の中の別の folder へ複製し、CV17 でその複製の `FILE092P.092` を読む。写しの扱いは初期投入の流れ 2 の「PLU の書込みの予行」と同じで、写しも複製もレジの SD へ戻さない。取り込む前に、スキャニング PLU の一覧で、下の行の照会に使う先頭 `24` の番号が無いことを見て、管理者の記録に控える。S12 の 1 つ目の file を取り込み、一覧で 3 行を見る。元JAN の行だけを消し、複製へ SD 用に書き出し、書き出した複製を CV17 で読み直す。続けて、S12 の 2 つ目の file を同じ複製に取り込む | 照会に使う番号が、取り込む前の一覧に無い。1 つ目の file の取込みが止まらず、一覧に先頭 `24` の 2 行と元JAN の行が、file と同じ番号・名称・単価で出る。読み直した一覧には色の 2 行が残り、元JAN の行は無い。2 つ目の file の取込みも止まらず、一覧に 8 桁の行が先頭を埋めない 8 桁で出る。レジへは書いていない |
| 店のレジで登録の無い番号を照会 | 店を閉めた後に、店のレジで「PLU呼出 / 商品照会」（PLU-22）を使う。上の「店の紙で刷る」で刷った先頭 `24` のラベルのうち、上の行で一覧に無いと確かめた番号の 1 枚を、スキャナで読む。番号を手で打たない。会計はしない | 会計をせずに、スキャナで読んで照会できた。出た表示が、登録が無いことを示している。その画面の文の全文を管理者の記録に控えた。単価や部門キーを入れず、登録していない。照会を終えた後に、開いた取引が無い。商品の情報が出たとき、または登録が無いのかを見分けられない表示のときは FAIL |

CV17 の写しの行が FAIL なら、PLU 書出しの画面の消す案内（S9 の 3）を残したまま merge しない。止まった段と画面の文を控え、案内の扱いを owner へ戻す（D-188 の Revisit）。2 つ目の file（8 桁）の取込みだけが止まったときも owner へ戻し、導入の夜の (f) より前に扱いを決める（TD-1171 (4)）。

「店の紙で刷る」が FAIL なら、owner へ戻す。67 §67.12a の次案は、実寸の PDF を作って刷る形だ。

照会の行で控えた表示は、未登録の表示だと確かめられたときだけ、S13 の 4 のとおり流れ 3 の (f) に書く。

証跡は、②と④で分けて残す。②の L3 の記録に書くのは、CV17 の写しへの取込みまでと、登録の無い番号の照会の表示だ。レジの SD の設定の読込み、実在の品の紙の読取り、8 桁の照会は④の確かめで（TD-1171 (3)・(4)）、②の PASS をそれらの PASS に数えない。

### L3 で見て決める観点

上の表の PASS / FAIL とは別に、owner が画面の流れの中で見てから決めるものだ。決めた結果で文や振舞いが変わるときは、L3 の後に設計と code を直す。

| 観点（出所） | owner が見る画面・操作 | 決めること |
| --- | --- | --- |
| 群の 2 つの確かめの見せ方（67 §67.9） | 「群ごとの確定と再起動」の行の、群の一覧 | 2 つの確かめの並べ方と言葉で、両方を済ませてから選ぶ流れが画面から分かるか |
| 印刷のボタンの名前と置き場（67 §67.12a） | 「表とラベル」の行の、商品一覧と PLU 書出しの画面 | ボタンの名前と置き場をこのまま使うか |
| 押すと引っ張るで、ほかの選択が外れる形（TD-1501。Google ドライブと同じ形にした） | 「表とラベル（選ぶ操作）」の行 | ほかのページで選んだ品も外れる形でよいか |
