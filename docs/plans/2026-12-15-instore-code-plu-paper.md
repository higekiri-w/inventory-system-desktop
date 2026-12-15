# 関門21 ② レジ・PLU・紙

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

PLU のタブ区切り file に出す番号の形（8 桁と店内コード）、Tauri command の DTO（`prepare_plu_export`・`confirm_plu_export_saved`・`list_plu_dirty`・`search_products` の検索条件と、新しい `get_instore_barcodes`）、状態を持つ画面（PLU 書出しの群の選択と再起動の後の確定、商品一覧の選択と印刷）を変えるので R3 にする（DEV_WORKFLOW の Risk Tiers）。設計の計画（[2026-12-08-instore-code-design](2026-12-08-instore-code-design.md) の「移行・wire・後続の実装順」）と backlog の見込みも R3 だ。

R4 には当たらないと読んだ。理由は三つある。まず、migration を足さない。書出しの識別値は既存の `app_settings` の 1 行（`plu_export_id`、plu-tables・22 §30）で、`plu_slots.scanning_code` には桁の CHECK が無い（`src-tauri/src/db/schema_v16.rs` の表の定義）。次に、復元の処理は変えない。復元で `plu_export_id` を消す手順（71 §71.7 手順 6a の 4）は①で入っている（`src-tauri/src/mnt/restore.rs` の `set(PLU_EXPORT_ID_KEY, None)`）。最後に、商品・枠・予約を消さず、店の実データを扱わない。ただし、誤って反映済みにするとレジに古い値段が残る。これは確定の再照合（Scope の S4）と L3 で防ぐ。

## Goal

Goal Invariant:

### 最小完了条件

店主が PLU 書出しの画面で、単独品・JAN-8 の品・元JAN の無い品・色違いの群を 1 つの書出しに載せ、CV17 へ渡せる。file には各品の販売番号の行が 1 行ずつ入り、売価と税率がそろう群は元JAN の行も入る。売価か税率の違う群は、今回の書出しで全色の照会と元JAN 未登録を確かめた群だけを確定でき、アプリを閉じても次の書出しまではその回を確定できる。翌日の締めの全枠照合は、8 桁の枠も、消した元JAN の空の枠も、品を未反映に戻さずに扱う。商品一覧と PLU 書出しの画面から、1 品か選んだ複数品の表とラベルを、割当を確かめた番号だけで刷れる。

### 失敗定義

共有元JAN の一部の品の値段で元JAN の行を書く。売価か税率の違う群を、照会していない色や前の回の確認で反映済みにする。復元の後に割当の合わない番号を書き出す、または刷る。JAN-8 を書き出せない、または翌日の照合で 8 桁の枠を別の番号と見て品を未反映に戻す。刷るたびに番号を振る。

### 非目的

売上・返品・棚卸しで品を選ぶ流れは③、要割当の診断（36 §21）も③、実機での結合と初期投入は④が扱う。レジでの確かめのうち、実在の品の店内コードのラベルをその場の登録で読む確かめ（TD-1171 (3)、初期投入の流れ 2 の「PLU の書込みの予行」の手順 4）と、名指しの 1 品で 8 桁をレジで照会する確かめ（TD-1171 (4)、流れ 3 の (f)）は④に残し、②には置かない。旧JAN の別名（D-122）と、売り切った廃番の品の枠の使い回し（backlog）は入れない。一括売価改定の表（`src/features/products/components/PriceRevisionTable.tsx`）の表示は変えない。backlog はこの表を②の入口に挙げるが、77 に販売番号の契約が無いからだ。②では一括値上げを、群の未反映を作る試験の入口として使う。

## Scope

出所は、[設計計画の Scope](2026-12-08-instore-code-design.md#scope) の契約 4・7 と「移行・wire・後続の実装順」の②の行、[backlog の②の行と表の下の②の段落](../backlog.md#instore-code-d188)だ。設計の正本は 33 §16、25 §12、23 §13.3.1、41 §17.6、67、50 §50.6・UI-01a-D10〜D12、56 UI-09a-D18、plu-tables。Rust の相対パスは `src-tauri/src/` 基準。①が②に渡した契約は、①の packet の「②・③が参照する契約」の表（`check_instore_assignment`・`find_products_by_sales_number`）にある。

- S1 IO-04（25 §12.2–12.3）。`io/plu_formatter.rs` の `PluExportRow` の `jan_code` を `scanning_code` に替える。`validate_scanning_code` は、全桁 0 以外の ASCII 数字 8/13 桁で検査数字が合う番号を、埋めずに通す。IO は BIZ を呼べない（`tests/architecture_test.rs` の io の規則）ので、BIZ の `jan_code` は使わず、今の `is_valid_ean13_code` の検査数字の計算を 8 桁へ広げる。11 列・CP932・CRLF と、`format_plu_row` を照合の値と共用する形は変えない。
- S2 IO-02（23 §13.3.1）。`io/z004_parser.rs` の `parse_plu_register_snapshot` で、8 桁の数字と大文字の `EEEEEE` を 8 桁に戻し、先頭の 0 を保つ。空とするのは 14 桁の全ゼロだけにし、`00000000EEEEEE` のような知らない形は raw のまま占有として返す。売上の行の `normalize_jan` は 8 桁の全ゼロを空にするので、そのままは使わない。
- S3 BIZ-04 の準備（33 §16.2・§16.4）。`biz/plu_export_service.rs` の `prepare_plu_export` は、対象の各商品に販売番号（`instore_code ?? jan_code`。判定は①の `instore_code::is_valid_sales_number`）の 1 行・1 枠を割り当てる。店内コードのある品は、先に `instore_code::check_instore_assignment` で照合し、拒否は `AssignmentMismatch` の要修正にする。今の元JAN が同じ対象品の群は、売価と税率がそろうときだけ D-028 の代表（商品コードの最小）で元JAN の行を 1 行足す。ただし、元JAN の行の番号が群の品の販売番号と同じなら足さない（店内コードの無い単独品で行が 2 つにならない）。そろわない群は各品の行だけにし、Diff ではその群の対象品を全部含める。`validate_plu_jan` の 13 桁限定と `group_representative` の不一致で除外する分岐（`GroupPriceMismatch`）はやめ、`PluExcludedReason` を 33 §16.2 の 5 値に、店内コードの無い品の値を 1 つ足した 6 値にする（TD-1496）。足す値は、今の元JAN の対象品が 2 品以上で売価か税率がそろわない群の、店内コードの無い品に当てる。この品の販売番号は元JAN で、元JAN の行は出せない（TD-1168 (2)）からだ。理由の文は「店内コードがまだありません」で、番号入りCSV の準備で番号を付ける案内を添える。そろう群の店内コードの無い品は、元JAN の行に入るので除外しない。枠は `db/plu_slot_repo.rs` の `find_slots_by_scanning_code`・`find_min_free_slot` を販売番号で使い、同じ番号の管理枠、最小の external、最小の free の順に取る。空きが無ければその品だけ要修正にする。`PluPreparedRow` に `scanning_code`・`row_kind` を足す。同じ TX で毎回新しい `export_id` を作り、`app_settings` の `plu_export_id`（`db/instore_code_repo.rs` の `PLU_EXPORT_ID_KEY`）を置き換える。
- S4 BIZ-04 の確定（33 §16.5）。`PluExportConfirmRequest` に `export_id`・`confirmed_groups` を足す。TX の最初に `plu_export_id` と比べ、違えば何も変えずに拒む（未反映を消さない）。各行は、今の販売番号・割当・枠・対象キー・11 列の hash で、色別の行と元JAN の行を別々に照合し直す。売価か税率の違う群は群ごとに `Confirmed`・`MissingColorRow`・`RowMismatch`・`NotVerified` を返し、`confirmed_groups` に今回の行に無い元JAN があれば拒む。`PluExportConfirmResult` に `groups` を足す。再試行の冪等と `remaining_products` は今のまま保つ。
- S5 BIZ-04 の全枠照合（33 §16.3、33 §16.2 の「対象の商品」）。`import_plu_register_snapshot` の中の `has_target_product`・`mark_target_products_dirty`・`validate_plu_jan` を、「その番号の行を今出す商品」で判定する形に替える。個別の行ならその品、そろう群の元JAN の行なら群の対象品だ。そろわない群の元JAN の枠には対象の商品が無いので、レジで消して空になっても品を未反映に戻さない。発番待ちを解く処理（`release_issue_wait` から `instore_code::resume_issue_after_restore`、①）は変えない。
- S6 BIZ-04 の未反映の一覧（33 §16.6.1、41 §17.6）。`list_plu_dirty` と CMD の `ProductResponse`（`cmd/plu_export_cmd.rs`）に販売番号を足し、条件を満たす群だけ元JAN の行の番号も添える。件数は品の数のまま数える。発番待ちと PLU 書出し待ちを分けて読める値も返す。41 §17.6 は「返す」とだけ決めていて欄の名が無いので、実装の PR で 33 §16.2・41 §17.6 の型に書く。
- S7 BIZ-01（30 §4.4 手順 5a）。`biz/product_service.rs` の `update_product_tracking_plu_rows` が呼ぶ `representative_row` を、S3 の行の形にそろえる（元JAN の行はそろう群だけ）。基準 6b86580f で `rg -n 'representative_row' src-tauri/src` を流すと、`plu_export_service.rs` の外の呼出しは `product_service.rs` の 1 か所だった。
- S8 CMD と生成（41 §17.6、backlog の「各項目の生成義務」）。`cmd/plu_export_cmd.rs` の `prepare_plu_export`・`confirm_plu_export_saved`・`list_plu_dirty` の wire を変え、読むだけの `get_instore_barcodes(product_codes)` を足す。この command は採番も書込みもしない。`lib.rs` の `generate_handler!` と `collect_commands!` の両方に登録し、`src/lib/bindings.ts` を生成し直し、`docs/architecture/cmd-task-specs.md` の CMD-08、mock・fixture、traceability を同期する。`ProductSearchQuery` に省略可の `plu_target` を足し（D-189）、command の `search_products` から BIZ-01 経由で `product_repo::search_products` へ渡す。
- S9 UI-08（67 UI-08-D3・D7・D8、§67.8.1・§67.9・§67.11）。`src/features/plu-export/PluExportPage.tsx` の復帰の状態を version 2（`exportId` と行の種類）にする。version 1 と識別値の欠けた状態では確定させず、再準備へ案内し、新しい未反映を消さない。再起動の後は、保存した対象キーで `getProduct` を読んで確定の要求の `scanning_code` に入れ、保存した枠・行の種類・照合の値は作り直さない。売価か税率の違う群を並べ、両方を照会した群だけを選んで確定し、群ごとの結果を出す。書き出し直すと選択を消す。未反映の商品の欄は `product.jan_code` でなく販売番号を出す。除外と停止の理由は値で分け、文の接頭辞で分けない。発番待ちと PLU 書出し待ちを別々に示し、割当不一致は復元の画面へ案内する。売価か税率の違う群には、レジで元JAN の登録を消す案内を品名と元JAN とともに出す（TD-1168 (2)）。この案内は、`## L3` の「CV17 の写しで元JAN の行だけを消す」の行が PASS したときだけ残す（67 §67.9）。FAIL なら、案内を出さない形に直す前に owner へ戻す（D-188 の Revisit）。
- S10 表とラベルの印刷（67 §67.12a、50 §50.6、56 UI-09a-D18、UI_TECH_STACK の印刷の節）。商品一覧と PLU 書出しの画面から、1 品と選んだ複数品の表とラベルを刷る。`get_instore_barcodes` の結果から、品名・人が読める番号・EAN-13 のバーを描く。新しい runtime の依存は足さず、`window.print()` と印刷の CSS を使う。表では同じ元JAN の仲間を並べ、元JAN の無い品は独立させる。除く品は品名と理由を示し、全部を除けば印刷へ進まない。取消と再印刷でも番号を振らない。`src/features/daily-sales/components/PrintUnsupportedNotice.tsx` の `ponytail:` の comment は「紙を描く画面が 2 つ以上になれば、描いている数を数える形にする」と上限を名指している。②はその 2 つ目に当たるので、数える形に直す。紙は、表を A4 の縦、ラベルを店の用紙の寸法にし、どちらも Windows の印刷の画面 1 つから出す（TD-1496。ラベルは店で用意し、アプリは単品と複数品のバーコードを出す、とした TD-1160 に合う）。選んだ品ごとに 1 枚を刷り、枚数を増やすときは印刷の画面の部数で増やす。ただし、店の用紙が A4 に何面も並ぶシール用紙なら、1 枚に 1 品の形は合わない（回答台帳 TD-1498、店主に問い合わせ中）。ラベルの配置は店の答えで決め、実装では S10 の最後に置く。答えが実装の終わりまでに無ければ、Gated Amendment で直す。商品一覧では、今の表のまま行を選べるようにする（TD-1499・TD-1501・TD-1502）。行を押すとその 1 品を選び、Ctrl を押しながら押すと 1 品ずつ足し外しし、Shift を押しながら押すとそこまでの範囲を選び、押したまま引っ張るとなぞった行を選ぶ。キーボードでも同じことができる。選んだ品はページを移っても覚えておき、画面に選択中の数と「選択を解除」を出す。「刷る」は選んだ品の商品コードを `get_instore_barcodes` に渡す。2 列などの見せ方は関門 20（デザインの刷新）で決める。`src/styles/globals.css` の `@page` は日報の A4 の縦だけを持つので、ラベルを刷るときの用紙の寸法を分けて持つ。Ctrl+P の案内の文は「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品と在庫の画面から印刷してください。」にする（TD-1496）。
- S11 商品一覧（50 UI-01a-D10〜D12、D-189、51 UI-01b-D2）。状態「すべて」の一覧に「レジ」の列（「載せる」「載せない」）と 3 択の絞り込みを置く。`src/features/products/search.ts` で route の検索条件に `plu` を足し、`src/features/products/lib/return-to.ts` で商品修正から同じ条件へ戻す。
- S12 試験の入力物。`io/l3_fixtures.rs` に②の L3 用の合成の DB と SD の写し（全枠の Z004 を含む）を足す。読み戻しの試験で、品ごとの販売番号・枠・群の別が L3 の期待と一致することを固定する。CV17 の写しで確かめる行のために、合成の PLU の file を 2 つ置く。1 つ目は、売価と税率がそろう群の色の行（先頭 `24` の 13 桁）2 行と元JAN の行 1 行だけを持つ。2 つ目は、合成の 8 桁の行 1 行だけを持つ。2 つに分けるのは、8 桁の行が受け入れられなかったときに、1 つ目の確かめを巻き込まないためだ。
- S13 同じ PR の docs の片付け（TD-765 の B）。`docs/Plans.md` の関門 21 の文から②（PLU・紙）を外し、残りを③と初回の実機確認にする。`docs/backlog.md` の②の行と表の下の②の段落は外し、L3 で残った確かめがあれば「残り」として書く。見出しの「②〜④は runtime待ち」、33 の冒頭の「設計済み・runtime待ち（関門 21 の②）」、`docs/FUNCTION_DESIGN.md` の冒頭の「PLU・紙と…runtime待ち」を今の形に直す。実装で決めた欄の名と、足した除外の理由（S3）を 33 §16.2・41 §17.6・67 §67.9 に書く。56 UI-09a-D18 の Ctrl+P の文を S10 の文に替える。67 §67.12a の「未決。②でownerに確かめる」の文は、S10 の紙の決まりと L3 で確かめた実寸に書き換える。`docs/plu-export-and-real-csv-verification.md` の PLU-15 の行には、L3 の CV17 の写しでの取込みの結果を足す（レジでの照会は初回の (f) のまま。TD-1171 (4)）。`docs/initial-load-runbook.md` の流れ 3 の (f) には、L3 で控えた、登録の無い番号を照会したときのレジの表示を、元JAN 未登録の見分け方として書く。

呼出し側の数は次のとおり。基準 6b86580f で `rg -o 'commands\.(preparePluExport|confirmPluExportSaved|listPluDirty|getPluSlotSummary)\(' src -g '!*.test.*' -g '!bindings.ts'` を数えると、`PluExportPage.tsx` に各 1、`src/features/home/hooks/useHomeSummary.ts` に `listPluDirty` が 1 だった。`ProductResponse` は home の mock（`SummaryCards.test.tsx`・`useHomeSummary.test.tsx`・`HomePage.test.tsx`・`BackupRestorePage.flow.test.tsx`）も使うので、型の変更はそれらにも届く。`confirm_plu_export_saved(` は `biz/plu_export_service.rs` の中に 16 か所ある（同じ基準で `rg -c`）。

設計が変わったので、次の既存の試験は期待を直す。どれも削除や弱体化ではなく、直す理由は設計の正本との不一致だ。

- `test_parse_plu_register_snapshot_req907_normalizes_only_register_padding` は `12345678EEEEEE` を raw のまま期待している。23 §13.3.1 は 8 桁に戻すと決めたので、`12345678` を期待し、`00000000EEEEEE` は raw のままを足す。
- `test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan` は JAN-8 を除外と期待している。25 §12.3 b と TD-1156 に合わせて、有効な JAN-8 は書き出し、全桁 0 と検査数字違いは除く形にする（設計計画の Ledger 6）。
- `test_prepare_plu_export_req907_shared_jan_partial_change_excluded_in_diff_and_full` は売価か税率の違う群を `GroupPriceMismatch` で除くと期待している。33 §16.4 手順 3 に合わせて、各色の行を出し、元JAN の行を出さず、Diff は群の全員を含める形にする。
- `test_prepare_plu_export_req402_deduplicates_same_jan_and_confirm_clears_group` は群を 1 行にまとめる形だ。色別の行と元JAN の行を出す形にする。
- `test_prepare_plu_export_req907_all_excluded_message_ties_jan_guidance_to_reason` の「13桁JANを確認してください」は 8/13 桁の文にする。
- `src/features/plu-export/PluExportPage.test.tsx` の version 1 の復帰の試験は、version 1 では確定させない形にする（67 §67.8.1）。

## Acceptance Criteria

次の各項目は、記載した結果がすべてそろえば PASS、それ以外は FAIL。

- AC1 `src-tauri` で `cargo slot test`。下の Test Plan の Rust の試験と、既存の REQ-402・REQ-907 の PLU と全枠照合の試験が通る。期待を直した試験は、Scope の一覧にあるものだけだ。
- AC2 repo 直下で `npm run generate:routes`、続けて `npm test`。PLU 書出し・商品一覧・印刷・home の試験が、Test Plan の結果に一致する。
- AC3 `src-tauri` で `cargo slot run --bin generate_bindings`、`cargo slot run --bin generate_traceability` と同じ command の `-- --check`、repo 直下で `npm run typecheck` がすべて exit 0。生成し直しで差分が増えない。販売番号の先頭の 0 と null を区別し、知らない理由の値は拒む。
- AC4 書出しの file。合成の DB で Full を書き出すと、対象の各品の販売番号がちょうど 1 行ずつあり、売価と税率がそろう群だけ元JAN の行が 1 行ある。8 桁は埋めずに出る。割当不一致・番号不正・空き無しの品と、売価か税率がそろわない群の店内コードの無い品は file に無く、理由つきで要修正に出る。最後の品の理由は「店内コードがまだありません」で、番号入りCSV の準備へ案内する。同じ DB で書き出し直すと、同じ番号は同じ memory No. で、`export_id` は前と違う。
- AC5 確定。売価か税率の違う群 A・B を書き出して保存し、アプリを閉じて開き直す。A だけを選んで確定すると A だけが反映済みになり、B は `NotVerified` で未反映に残る。別の試行で、確定の前に書き出し直してから前の回の `export_id` で確定すると拒まれ、A・B とも未反映のままだ。
- AC6 docs。`bash scripts/doc-consistency-check.sh` が exit 0・ERROR 0。`rg -n 'runtime待ち' docs/function-design/33-biz-plu-export-service.md docs/FUNCTION_DESIGN.md` に②を指す行が無い。`docs/Plans.md` の関門 21 と `docs/backlog.md` の `instore-code-d188` の項目に、②を runtime の残りとして書いた文が無い。`rg -n '店内コードの表とラベルは商品と在庫の画面から' docs/function-design/56-ui-daily-sales.md` が 1 件以上当たる。

## Design Readiness

この lane の着手は owner が 2026-12-15 に承認した（回答台帳 TD-1493）。設計の正本は D-188・D-189、33 §16.2–16.6、25 §12.2–12.3、23 §13.3.1、41 §17.6、67 UI-08-D3・D7・D8・§67.8.1・§67.9・§67.11・§67.12a、50 §50.6・UI-01a-D10〜D12、51 UI-01b-D2、56 UI-09a-D18、plu-tables の `app_settings` の節、71 §71.7 手順 6a の 4・6、30 §4.3・§4.4 手順 5a。これらは設計の lane（PR #343）で正本に入り、①（PR #350）が一部を実装した。②の範囲は、設計計画の契約 4・7 と、その Ledger の 3・6・7・8・12・TD-1168 (2)・制約の行（②の入口）だ。

今の code と照らすと、次のことが分かった。①で入っていた分は、店内コードの欄・採番・予約、`is_valid_sales_number`、`check_instore_assignment`・`find_products_by_sales_number`（どちらも `cfg_attr(not(test), expect(dead_code))` で、②と③が最初の呼出し側になる）、全枠照合の TX の中での発番待ちの解除（33 §16.3）、復元で `plu_export_id` を消すこと、商品一覧の店内コードと元JAN の表示だ。まだ無い分は、Scope の S1〜S11 の全部だ。準備と確定は今も 13 桁の `jan_code` で群を作って 1 行にまとめ、売価か税率の違う群を除外している（`prepare_plu_export` の `GroupPriceMismatch`）。`export_id`・群の確定・行の種類・`get_instore_barcodes`・「レジ」の列と `plu_target` の絞り込みは、code にも bindings にも無い。

設計の空きと、この計画での扱いは次のとおり。

- 41 §17.6 は、未反映の一覧と準備が発番待ち・PLU 書出し待ちを返すと決めているが、欄の名と型が無い。技術の詳細なので、実装の PR で 33 §16.2・41 §17.6 の型に書く（S6）。
- 67 §67.8.1 の version 2 の例は販売番号を保存しない。保存しないもの（JAN）の規則に合わせ、再起動の後は `getProduct` で読み直すと同じ節が決めているので、それに従う（S9）。
- 67 §67.12 は、PLU の file の値の形を変える PR に CV17 とレジの実機の L3 を求める（D-168 の改訂）。②は 8 桁と先頭 `24` の番号を出すので当たる。一方、8 桁をレジで照会する確かめは、owner が導入の夜に置いた（TD-1171 (4)、PLU-15 の「初回(f)で照会」）。そこで、CV17 が写しに取り込めるかは②の L3 で確かめ、レジで照会する確かめは導入の夜のままにする（下の「決まったこと」の 2）。
- 一括売価改定の表は backlog が②の入口に挙げるが、77 に契約が無い。表示は変えず、試験の入口としてだけ使う（非目的）。
- 絶対の保証は「刷るたびに番号を振らない」と「前の回の確認で反映済みにしない」の 2 つだ。前者は `get_instore_barcodes` が書込みを持たないこと、後者は `export_id` の照合を確定の TX の最初に置くことで支え、Test Plan に崩す変更の注入を置く。

### 決まったこと（owner の答え）

起票の時点で owner へ 4 つの問いを出し、2026-12-15 に答えを得た（回答台帳 TD-1496）。答えは「全部おすすめのとおり。ただし、前に答えた所は前の答えを使う」だった。前の答えは TD-1160・TD-1168 (2)・TD-1171 (3)・TD-1171 (4)（いずれも 2026-12-08）で、原文は回答台帳にある。決まったことと、この packet の行き先は次のとおり。

1. 紙と印刷の形（TD-1496、TD-1160）。表は A4 の縦、ラベルは店の用紙の寸法にし、どちらも Windows の印刷の画面 1 つから出す。ラベルは店で用意し、アプリは単品と複数品のバーコードを出す（TD-1160）。選んだ品ごとに 1 枚を刷り、枚数は印刷の画面の部数で増やす。実寸の確かめは `## L3` の「店の紙で刷る」の行に置く。行き先は S10・S13。
2. 実機の確かめの置き場（TD-1496 と、前の答えの TD-1171 (3)・(4)、TD-1168 (2)）。前の答えに当たる確かめは④のままにし、②に二重に置かない。実在の品の紙をレジでその場の登録で読み、取り消して読み直す確かめは予行の日（TD-1171 (3)）、8 桁をレジで照会する確かめは名指しの 1 品で導入の夜（TD-1171 (4)）に行う。値段と税率がそろう群は元JAN の行を書き続け、違う群はレジで元JAN の登録を消す案内を出す（TD-1168 (2)、S3・S9）。前の答えに当たらない 2 つは、②の Ready の前の `## L3` に置く。1 つは、SD の写しと CV17 で、先頭 `24` の行を取り込めるか、元JAN の行だけを消して色の行が残るかを確かめることだ（レジへは書かない）。もう 1 つは、店のレジで登録の無い番号を照会し、出た表示を控えることだ。8 桁の行を CV17 が写しに取り込めるかも、写しへの取込みだけの確かめとして同じ行に入れる。レジへは書かないので、TD-1171 (4) の確かめとは重ならない。行き先は S9・S12・S13 と `## L3`。
3. Ctrl+P の紙の文（TD-1496）。「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品と在庫の画面から印刷してください。」にする。行き先は S10・S13。
4. 古い色違いの群で店内コードの無い品（TD-1496）。売価か税率がそろわない群なら、「店内コードがまだありません」の理由で要修正にし、番号入りCSV の準備へ案内する。行き先は S3・S13。
5. 商品一覧での選び方（2026-12-15、回答台帳 TD-1499・TD-1501・TD-1502）。選んだ品をまとめて刷る。選び方は Google ドライブのように、Ctrl・Shift を押しながらの選択と、引っ張る選択を入れる。今の表のまま行を選べるようにし、見せ方の完成形は関門 20 で決める。ページを移っても選択を覚え、選択中の数と「選択を解除」を出す。行き先は S10 と Test Plan の barcode_print の行。
6. ラベルの用紙（回答台帳 TD-1498、店主に問い合わせ中）。店はラベルの機械を持たず（L-158）、買ったときに付いてきたソフトでバーコードを作っているらしい。A4 に何面も並ぶシール用紙なら、1 の「選んだ品ごとに 1 枚」は合わない。配置は店の答えで決め、実装では最後に置く。

5・6 は、その後の owner との相談で加えた（2026-12-15）。判定は ready だ。設計の正本と上の決まったことで、Scope・AC・Test Plan・`## L3` を書き切れた。ラベルの配置だけは 6 のとおり店の答えを待ち、実装の最後に置く。CV17 とレジの確かめは実装の後の L3 で行い、その結果で S9 の消す案内を残すかが決まる。この扱いは S9 に書いた。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
| --- | --- | --- | --- | --- |
| 設計計画の契約 4（販売番号の 1 行・1 枠）、TD-1156・TD-1172、REQ-402 | 30 §4.3、33 §16.4 手順 2・6、25 §12.3 b | S1・S3 | sales_number_rows、format_8_13 | L3「PLU 書出し」 |
| TD-1168 (2)、D-028、D-117 (1)（条件付き元JAN の行、そろわない群、元JAN の登録を消す案内） | 33 §16.4 手順 3、§16.6、67 UI-08-D8・§67.9 | S3・S7・S9 | sales_number_rows、dirty_tracking、plu_page_groups | L3「PLU 書出し」「CV17 の写しで元JAN の行だけを消す」 |
| TD-1496（店内コードの無い品の除外の理由） | 33 §16.2・§16.4、67 §67.9 | S3・S13 | sales_number_rows | L3「PLU 書出し」 |
| 71 §71.7 手順 6a の 6（割当の照合を②に渡す）、①の `check_instore_assignment` | 33 §16.2・§16.4、41 §17.6、67 §67.9・§67.12a | S3・S8・S10 | assignment_gate | L3「表とラベル」の除外 |
| 33 §16.4 手順 4・5、SPEC-PLS-D3〜D5（枠の採用） | 33 §16.4、plu-tables | S3 | slot_adoption | 非対象（自動試験） |
| UI-08-D7、33 §16.4・§16.5 の識別値 | 33 §16.4・§16.5、plu-tables の `app_settings` の節、41 §17.6、67 §67.8.1、71 §71.7 手順 6a の 4 | S3・S4・S9 | export_id、plu_page_recovery | L3「群ごとの確定と再起動」 |
| TD-1168 (2)、33 §16.5 の群の確定 | 33 §16.2・§16.5、41 §17.6、67 §67.9 | S4・S9 | group_confirm、plu_page_groups | L3「群ごとの確定と再起動」「書き出し直し」 |
| 23 §13.3.1、33 §16.3（8 桁の枠と、対象の商品の無い枠） | 23 §13.3.1、33 §16.2・§16.3 | S2・S5 | snapshot_jan8、snapshot_by_sales_number | L3「翌日の締めの照合」 |
| 33 §16.6.1、41 §17.6（未反映の一覧と待ちの別） | 33 §16.6.1、41 §17.6、67 §67.9 | S6・S9 | dirty_list、plu_page_groups | L3「PLU 書出し」 |
| 30 §4.4 手順 5a（商品の変更で群の行を比べる） | 30 §4.4、33 §16.6 | S7 | dirty_tracking | 非対象（自動試験） |
| 設計計画の契約 7、TD-1159・TD-1160・TD-1496、Q-084（表とラベル、紙の形、Ctrl+P の文） | 67 §67.12a、50 §50.6、41 §17.6 の `get_instore_barcodes`、56 UI-09a-D18 | S8・S10・S13 | instore_barcodes、barcode_print | L3「表とラベル」「店の紙で刷る」 |
| 67 §67.12（PLU の file の値の形を変える PR の実機の確かめ）、TD-1496、TD-1171 (4) | 67 §67.12、`docs/plu-export-and-real-csv-verification.md` PLU-15、`docs/initial-load-runbook.md` 流れ 3 の (f) | S12・S13 | l3_fixtures（②の組） | L3「CV17 の写しで元JAN の行だけを消す」「店のレジで登録の無い番号を照会」。レジでの 8 桁の照会は④（流れ 3 の (f)） |
| D-189、UI-01a-D10〜D12、UI-01b-D2 | 50 §50.4・UI-01a-D10〜D12、51 UI-01b-D2 | S8・S11 | plu_filter | L3「商品一覧のレジの列」 |
| backlog の「各項目の生成義務」、D-052 の C14・C18 | 41 §17.9、`docs/architecture/cmd-task-specs.md` CMD-08、`src/lib/invalidation-contract.ts` | S8 | wire_roundtrip | 非対象（自動試験） |
| TD-765 の B | `docs/Plans.md` 関門 21、`docs/backlog.md` `instore-code-d188` | S13 | AC6 の `rg` と doc-consistency-check | 非対象 |

## Test Plan

Test Name は試験の組だ。Rust の試験は `test_<組>_req<NNN>_` で始め、frontend の試験は名前に組と REQ を入れ、`rg` で引けるようにする。実名は実装の PR で決める。入力・境界の出所は [設計計画の Test Plan](2026-12-08-instore-code-design.md#test-plan) の②の行（「群ごとの PLU 確定（②）」）と、backlog の②の行だ。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
| --- | --- | --- | --- | --- |
| 33 §16.4 手順 2・3 | 群の一部の値段で元JAN を書く・行が重なる | Rust 境界 | sales_number_rows | 単独の 13 桁の品、JAN-8 の品、元JAN の無い品、売価と税率のそろう群（赤・青）、そろわない群（緑・黄）を Full で書き出す。各品の販売番号がちょうど 1 行、そろう群だけ元JAN の行が 1 行（代表は商品コードの最小）、そろわない群には元JAN の行が無い。店内コードの無い単独品は 1 行だけ。Diff で黄だけを未反映にすると、緑の行も含まれる。店内コードの無い品を、そろう群とそろわない群に 1 品ずつ置くと、前者は元JAN の行に入り、後者は「店内コードがまだありません」の理由で要修正になる（TD-1496）。そろう群の判定を外す、または元JAN の行の重なりの除去を外す一時の変更で落ちる。 |
| 25 §12.3 b、TD-1156 | 8 桁を書けない・不正を通す | IO 往復 | format_8_13 | 8 桁（先頭 0 を含む）と 13 桁の有効な番号が、同じ 11 列・CP932 で埋めずに出る。全桁 0 の 8 桁・13 桁、検査数字違い、7 桁・9 桁、英字は `InvalidScanningCode`。照合の値は file の行と同じ byte 列から作る。検査を 13 桁だけに戻す一時の変更で落ちる。 |
| 71 §71.7 手順 6a の 6 | 割当の合わない番号を書く・刷る | Rust＋合成の復元 | assignment_gate | 商品の欠落・予約の欠落・不一致の 3 つを合成で作り、準備は 3 品とも `AssignmentMismatch` の要修正にし、ほかの品は書き出す。`get_instore_barcodes` は同じ 3 品を理由つきで除き、照合できた品だけを返す。どちらも予約と商品を変えない。準備で照合を飛ばす一時の変更で落ちる。 |
| 33 §16.4 手順 4・5 | external を横取りする・枠がずれる | Rust 状態の遷移 | slot_adoption | 同じ販売番号の管理枠があればそれ、無ければ同じ番号の最小の external を採用、無ければ最小の free を予約する。新しく付けた店内コードは、別の番号の external を使わない。空きが無ければその品だけ `NoFreeSlot`。同じ DB で準備し直すと同じ memory No.。既存の `test_prepare_plu_export_req907_adopts_min_external_before_free` と `..._uses_min_free_and_sticky_allocation` の保証を引き継ぐ。 |
| 33 §16.4・§16.5 の識別値 | 前の回の確認で確定する | Rust 状態の遷移・負の試験 | export_id | 準備のたびに `plu_export_id` が新しい値に置き換わり、内容が同じでも値が変わる。準備 1 → 準備 2 → 準備 1 の値で確定すると、拒まれて商品・枠・`plu_dirty` が確定の前と同じ。DB を閉じて開き直しても、準備 2 の値なら確定できる。復元の後は値が無く、どの値でも拒む。照合を外す、または TX の後ろへ動かす一時の変更で落ちる。 |
| 33 §16.5 の群 | 照会していない色・別の群を流用する | Rust 状態の遷移・負の試験 | group_confirm | そろわない群 A・B を書き出す。A だけを `confirmed_groups` に入れると A は `Confirmed`、B は `NotVerified` で未反映のまま。A の色の行を 1 つ落とすと `MissingColorRow`、保存の後に A の 1 品の売価を変えると `RowMismatch`。今回の行に無い元JAN を入れると全体を拒み、何も変えない。同じ要求の再試行は同じ結果を返す。群の照合を色の行の一部だけで判定する一時の変更で落ちる。 |
| 23 §13.3.1 | 8 桁の枠を別の番号と見る | IO 境界 | snapshot_jan8 | `12345678EEEEEE` は `12345678`、`01234565EEEEEE` は先頭の 0 を保った `01234565`、素の 8 桁はそのまま、14 桁の全ゼロだけが空、`00000000EEEEEE` と `123456789012EE` は raw のまま。8 桁の戻しを外す一時の変更で落ちる。 |
| 33 §16.3、§16.2 の対象 | 消した元JAN の枠で群を未反映に戻す | Rust 状態の遷移 | snapshot_by_sales_number | 同じ売価と税率の A・B の群を書き出して確定する（元JAN の枠は active）。一括値上げで A だけを上げ、両方の色の行を確定する。翌日の全枠照合で元JAN の枠が空でも、A・B は未反映に戻らない。そろう群の色の枠が空なら、その品は未反映に戻る。8 桁の品の枠に `EEEEEE` 付きの観測があれば、同じ番号として保つ。判定を `jan_code` の一致に戻す一時の変更で落ちる。 |
| 33 §16.6.1 | 未反映の一覧が番号を取り違える | Rust＋CMD | dirty_list | 各品に販売番号が付き、そろう群だけ元JAN の行の番号が付く。件数は品の数で、元JAN の行を数えない。発番待ちと PLU 書出し待ちを別々に読める。 |
| 30 §4.4 手順 5a | 群の行の変化を見逃す | Rust | dirty_tracking | そろう群の代表を廃番にすると新しい代表が未反映になる。1 品の売価を変えて群がそろわなくなると、その品は未反映になり、次の Diff に群の全員が入る。既存の `test_toggle_discontinue_req907_marks_new_representative_dirty_when_row_changes` と `test_update_product_req907_untarget_marks_new_representative_dirty_when_row_changes` の保証を引き継ぐ。 |
| 67 §67.8.1 | 再起動で確定を失う・古い形で確定する | 画面 | plu_page_recovery | 保存の後に画面を作り直すと、version 2 の状態から確定でき、要求に `exportId` と `getProduct` で読んだ販売番号が入る。version 1、`exportId` の欠け、形の違う状態では確定を呼ばず、再準備へ案内し、未反映の一覧を消さない。確定の失敗では状態を残して再試行でき、成功と「破棄して再書出し」で消える。 |
| 67 §67.9、UI-08-D8 | 選んでいない群を送る・前の選択が残る | 画面 | plu_page_groups | 売価か税率の違う群を品名と元JAN で並べ、レジで元JAN の登録を消す案内を出し、選んだ群だけを `confirmedGroups` で送る。群ごとの結果を出し、`NotVerified` の群は品名と、owner へ知らせる案内を出す。書き出し直すと選択が消え、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」が出る。未反映の欄は販売番号を出す。除外の理由は値で分け、文が同じでも値が違えば別の案内になる。 |
| 41 §17.6 `get_instore_barcodes` | 刷るたびに番号を振る | Rust＋CMD | instore_barcodes | 読むだけで、呼ぶ前と後で採番表・予約・商品が同じ。品名・元JAN・店内コードと、除く品と理由を返す。店内コードの無い品・割当の合わない品は除く。 |
| 67 §67.12a、56 UI-09a-D18 | 違う番号のバーを刷る・全部除いても刷る | 画面 | barcode_print | 既知の 13 桁の番号で、描いたバーの並び（左の 6 桁の組の選び方を含む）が EAN-13 の規則に一致する。同じ元JAN の仲間が並び、元JAN の無い品は別に出る。除く品は品名と理由が出る。全部を除くと `window.print()` を呼ばない。商品一覧で、ページを移っても選択が残り、Shift を押しながらの範囲選択で間の行が全部選ばれ、選択中の数が合い、「選択を解除」で 0 になる。「刷る」は選んだ品だけの商品コードを渡す。ラベルは選んだ品ごとに 1 枚で、表は A4 の縦の印刷の CSS、ラベルはそれと分けた用紙の寸法で描く。紙を描いている間は Ctrl+P の案内を描かず、日報の紙と同時に描いても数が合う。紙を描いていないときの案内は TD-1496 の文と一致する。描いている数を 1 つの印に戻す一時の変更で落ちる。 |
| UI-01a-D10〜D12、UI-01b-D2 | レジの列と絞り込みが食い違う | 画面＋DB | plu_filter | 「レジ」の列が `plu_target` と一致する。3 択で全件を絞った結果と総件数が合う。商品修正から同じ条件に戻り、設定を変えて条件から外れた品は一覧から消える。 |
| 生成義務、D-052 | wire の取り違え | serde＋生成 | wire_roundtrip | 販売番号の先頭の 0 と null を往復で保つ。知らない理由の値・行の種類を拒む。新しい command が両方の登録にある。準備と確定の後に C18・C14 の query が古くなる。 |
| L3 の入力物 | L3 の期待と DB がずれる | 合成の物の読み戻し | l3_fixtures（②の組） | 合成の DB と SD の写しから、各品の販売番号・群の別・枠・照合の後の状態が L3 の表の期待と一致する。CV17 の写しで使う 2 つの PLU の file は、1 つ目が先頭 `24` の色の行 2 行と元JAN の行 1 行、2 つ目が 8 桁の行 1 行だけで、どちらも 11 列・CP932・CRLF で、検査数字が合う。 |

既存の試験の失敗の側の保証（`test_import_plu_register_snapshot_req907_reconciliation_table`、`test_import_plu_register_snapshot_req907_rolls_back_settings_log_and_slots`、`test_confirm_plu_export_saved_req402_rejects_invalid_sets_and_rolls_back`、`test_restore_assignment_req907_req402_jan_cleared_product_is_excluded_from_plu_export_with_reason`）は引き継ぐ。最後の試験は、元JAN を空にされた品の販売番号が無いので `MissingJan` のまま通る見込みだ。

## L3

表の最初の 6 行は、隔離した Windows で、開発の build と S12 の合成の物を使う。残りの 3 行（店の紙で刷る、CV17 の写しで元JAN の行だけを消す、店のレジで登録の無い番号を照会）は 67 §67.12 の実機の確かめで、②の Ready の前に owner か管理者が行う（TD-1496）。どの行も、操作をして記載の結果がすべてそろえば PASS、それ以外は FAIL。

| 画面 | 到達手順 | 合格の形 |
| --- | --- | --- |
| PLU 書出し | 合成の SD の写しを「売上データ取込み」の「SD から読む」で読み、取り込まずに「PLU書出し」を開く。「全件を書き出す」で保存し、保存した file をメモ帳で開く | 上部に「レジの登録状況: …（売上データ取込みで SD を読んだとき。精算 {n} の締め）」が出る。file の `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` の列に、合成の各品の販売番号が 1 行ずつあり、8 桁は 8 桁のまま、先頭の 0 も残っている。売価と税率がそろう群だけ元JAN の行がある。割当の合わない品と、売価か税率がそろわない群の店内コードの無い品は file に無く、「書出しに含めなかった商品（要修正）」に品名と理由が出る。後者の理由は「店内コードがまだありません」で、番号入りCSV の準備へ案内する。未反映の欄に販売番号が出る |
| 群ごとの確定と再起動 | 上の続き。アプリを閉じて開き直し、「PLU書出し」を開く。売価か税率の違う 2 つの群のうち、1 つだけを選んで「この書出しを未反映から外す」を押す | 開き直すと「保存済みで未確認のPLU書出しがあります」が上部に出る。選んだ群は反映済みになり、選ばなかった群は品名と理由つきで未反映に残る。ホームの未反映の数が、反映した品の数だけ減る |
| 書き出し直し | 別の試行。群を選ぶ前に、もう一度「差分を書き出す」で保存する | 前の選択が消え、「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」が出る。どの群も反映済みにならない |
| 翌日の締めの照合 | 上の 2 行目の続き。合成の翌日の SD の写し（元JAN の枠を空にし、8 桁の品の枠に `EEEEEE` 付きの番号を置いたもの）を読む | 「PLU書出し」の未反映の一覧に、反映した群の品も 8 桁の品も戻っていない |
| 商品一覧のレジの列 | 「商品と在庫」を状態「すべて」で開き、「レジ」の絞り込みを 3 つとも選ぶ。1 品の商品修正を開いて保存し、一覧へ戻る | 「レジ」の列に「載せる」か「載せない」が文字で出て、絞り込みと合う。修正から戻ると同じ絞り込みのまま |
| 表とラベル | 商品一覧で 1 品を選んで表を刷る。続けて、同じ元JAN の 2 品と元JAN の無い 1 品、割当の合わない 1 品を選んでラベルを刷る。印刷の画面は 1 度キャンセルしてから刷り直す。割当の合わない品だけを選んで刷ろうとする。Ctrl+P を日報の外の画面で押す | 表とラベルに、品名・人が読める番号・バーが出て、番号は商品の画面の店内コードと同じだ。同じ元JAN の 2 品は並び、元JAN の無い品は別に出る。割当の合わない品は品名と理由つきで除かれる。キャンセルと刷り直しで、商品の画面の店内コードは変わらない。割当の合わない品だけでは、印刷の画面が開かない。Ctrl+P の紙には「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品と在庫の画面から印刷してください。」が出る |
| 店の紙で刷る | 店のプリンターと店のラベルの用紙を使う。開発の build の商品一覧で、1 品の表を刷る。続けて、同じ元JAN の 2 品と元JAN の無い 1 品のラベルを、Windows の印刷の画面から刷る。もう一度、部数を 2 にしてラベルを刷る | どちらも印刷の画面は 1 つだけ開く。表は A4 の縦に収まり、文字とバーが余白で欠けていない。ラベルは用紙の 1 片ずつに収まり、1 片が 2 枚の紙に分かれず、欠けていない。刷った番号は商品の画面の店内コードと同じだ。部数 2 では、各品が 2 枚ずつ出る。紙をレジで読む確かめは、この行では行わない（TD-1171 (3) の予行で行う） |
| CV17 の写しで元JAN の行だけを消す | SD の写しの `AUTOPGM` を、写しと同じ日付の folder の中の別の folder へ複製し、CV17 でその複製の `FILE092P.092` を読む。写しの扱いは初期投入の流れ 2 の「PLU の書込みの予行」と同じで、写しも複製もレジの SD へ戻さない。S12 の 1 つ目の file を取り込み、スキャニング PLU の一覧で 3 行を見る。元JAN の行だけを消し、複製へ SD 用に書き出し、書き出した複製を CV17 で読み直す。続けて、S12 の 2 つ目の file を同じ複製に取り込む | 1 つ目の file の取込みが止まらず、一覧に先頭 `24` の 2 行と元JAN の行が、file と同じ番号・名称・単価で出る。読み直した一覧には色の 2 行が残り、元JAN の行は無い。2 つ目の file の取込みも止まらず、一覧に 8 桁の行が先頭を埋めない 8 桁で出る。レジへは書いていない |
| 店のレジで登録の無い番号を照会 | 店を閉めた後に、店のレジで「PLU呼出 / 商品照会」（PLU-22）を使い、上の「店の紙で刷る」で刷った先頭 `24` のラベルを 1 枚読む。会計はしない | 会計をせずに照会でき、出た表示（画面の文の全文）を管理者の記録に控えた。単価や部門キーを入れず、登録していない。照会を終えた後に、開いた取引が無い |

CV17 の写しの行が FAIL なら、PLU 書出しの画面の消す案内（S9）を残したまま merge しない。止まった段と画面の文を控え、案内の扱いを owner へ戻す（D-188 の Revisit）。2 つ目の file（8 桁）の取込みだけが止まったときも owner へ戻し、導入の夜の (f) より前に扱いを決める（TD-1171 (4)）。照会の行で控えた表示は、S13 のとおり流れ 3 の (f) に書く。

### L3 で見て決める観点

上の表の PASS / FAIL とは別に、owner が画面の流れの中で見てから決めるものだ。決めた結果で文や振舞いが変わるときは、L3 の後に設計と code を直す。

| 観点（出所） | owner が見る画面・操作 | 決めること |
| --- | --- | --- |
| 群の選択の見せ方（67 §67.9） | 「群ごとの確定と再起動」の行の、群の一覧 | 群ごとに「色の行がすべて照会と合った」「元JAN の登録が無いと確かめた」の 2 つを確かめてから選ぶ、という流れが画面から分かるか |
| 印刷のボタンの名前と置き場（67 §67.12a） | 「表とラベル」の行の、商品一覧と PLU 書出しの画面 | ボタンの名前と置き場をこのまま使うか |
