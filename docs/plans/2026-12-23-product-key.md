# 商品のキーを番号から切り離し、店内コードを JAN の無い商品だけに付ける

## Workflow State

- Risk: R4
- Plan Commit: 0019b1088dfa68449626af22f162b94b70af1352
- Amendments: none

## Risk

Risk: R4

Reason: 控えを戻すときの番号の引き継ぎ方を変え、採番の 3 表を消す（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers) の「backup の復元」）。誤ると、貼ってあるラベルの番号が別の商品に付く。店の DB はまだ無い（[project-memory](../project-memory.md) の Stable Facts、TD-1161・1258）。

## Goal

owner は、同じ JAN の色違いに店内コードを付けないと決めた（TD-1757、2026-12-23）。番号を持つのは JAN の無い商品だけになる。すると、番号をキーにすることと、色違いのための仲間・枝番・予約が要らなくなる。

Goal Invariant:

### 最小完了条件

- 商品のキー（`product_code`）は中の ID で、番号から作らない。JAN をいつ直しても、記録は元の商品に付いたままになる（TD-1356）。
- JAN の無い商品には、登録と同時に店内コードが 1 つ付く。一度出した番号は、別の商品に付けない（例外は「残る限界」）。
- 番号を読むと、JAN でも店内コードでも、その番号の商品が全部出る。
- 店の人が見る所に、中の ID が出ない。

### 失敗定義

- 店内コードが、ほかの商品の JAN か店内コードと同じになる。
- 前に出した店内コードが、別の商品の店内コードか JAN になる（「残る限界」を除く）。
- JAN を直すと、在庫の記録が別の商品に移るか、正しい商品をその JAN で登録できない。
- 同じ JAN の商品を、店の人に見せずに足す。または、確かめた後も足せない。
- ラベルの番号で、仕入れ・棚卸し・記録の検索から商品が見つからない。
- 数字で探したとき、中の ID の一部に当たって関係の無い商品が出る。

### 非目的

- 画面。登録・訂正・復元の画面は、それぞれをつなぐ PR が作る。
- 同じ JAN の 4 組・31 行に店内コードを付けること。据え置きの端末で色を選べないと分かったときだけ足す（下の「あとで色違いにも付けるとき」）。
- 列と型の名前（`product_code`）を変えること。この列を指す 7 つの表と、command の型の全部に及ぶのに、動きは変わらない。
- 前の JAN のバーコードが付いた現物をどう売るか（D-122、TD-284）。D-194 のとおり L3 で決める。
- 控えの後に直した JAN が、戻すと元に戻ることの案内。関門 22 の「消えた記録の洗い出し」が受け持つ。
- Square への送信と、ラベルの印刷。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

始める条件は、起点の版を直す #445・#440・#443 が main に入っていること。理由は「順番」に書く。

### 1. 表

起点の版（`src-tauri/src/db/schema_v_base.rs`）と、その hash の test を直す。版の番号は、実装の直前の main の最大の版より大きくする（31 以上。一度でも使った番号は使わない）。前の起点で作った開発用の DB と控えは、今ある「使い始める前の版のアプリで作ったものなので開けません」の断りに当たる。

- 消す: `instore_code_groups`・`instore_code_reservations`・`instore_code_csv_lines`。
- 替える: `instore_code_sequence` は `id = 1` の 1 行だけで、欄は `next_no`（1〜100,000,000）。
- `products` は変えない。店内コードの一意の索引は今のまま使う。JAN は一意にしない（色違いは同じ JAN を持つ）。

### 2. 番号の決まり（`biz/instore_code.rs`・`db/instore_code_repo.rs`）

店内コードは `24`＋部門 2 桁＋通し番号 8 桁＋検査数字。部門の桁は見た目だけで、読み返さない（TD-1163）。付けられる部門は 1〜99 に広げ、外の番号は「この部門には店内コードを付けられません」と断る（今は 1〜21。商品の一覧の計画が、店の人の足す部門に使う）。

| 関数 | すること |
|---|---|
| `issue` | 通し番号を 1 つ取って進める。その番号を JAN か店内コードに持つ商品があれば、次を取る |
| `check_jan_is_free` | JAN として入れる番号が、どれかの商品の店内コードか、頭 24 で通し番号が次の番号より前（出したか、復元で飛ばした番号）なら断る。今の商品が持つ番号なら、その商品の名前を出す。持つ商品が無ければ、「番号なしで登録し、ラベルを貼ってください。復元で消えた商品は、一覧から番号なしで入れ直せます」と案内する |
| `is_valid_sales_number` | 今のまま。全桁 0 と、検査数字の合わない番号を、読取りに使う番号として返さない |

頭 24 で、通し番号の所がまだ小さい外の番号は、JAN として登録できなくなる。店の一覧に頭 24 の番号は 0 件なので（2026-12-09 の版の集計）、困る商品は今は無い。出てきたら、番号なしで登録してラベルを貼る。

番号の使い方の列挙、許す組の表（`allows_pair`）、書く前と後の読み比べ、割当の照合、番号から引く 2 つ目の関数（`find_products_by_sales_number`）は消す。番号から引くのは、今ある `lookup_product_number` の 1 つにする。

### 3. 登録と訂正（`biz/product_service.rs`・`product_service/batch.rs`）

登録・まとめて登録・入庫の新しい商品・JAN の訂正は、どれも 1 つの関数 `settle_number` を通る。

- JAN があれば、`check_jan_is_free` を通し、同じ JAN のほかの商品（廃番も含む）が、画面の見せた商品と同じときだけ進む。見せる順は商品名、キーの順とは違うので、並びでなく集合で比べる。まとめて登録と入庫（`group_candidates`）も同じ。違えば、今の商品を返して断る。店内コードは付けない。
- JAN が無ければ、店内コードを 1 つ付ける。

新しい商品のキーは `uuid::Uuid::new_v4()`。依存は増えない。

`update_product` に `jan_code`（null は「JAN がない」、省くと変えない。`supplier_id` と同じ読み方）と `confirmed_candidate_keys` を足す。

- JAN の形と検査数字を確かめる。
- JAN を外した商品に店内コードが無ければ、付ける。
- 後から JAN を入れても、店内コードは残す。貼ってあるラベルがそのまま読める。

`src/ui/check/product-patch.test.ts` は、商品の変更で送れる項目を 8 つに固定している。足した 2 つを加えて 10 にする。

応答から、色違いへの付け直しを知らせる欄（`reassigned_product_codes`・`reassigned`・`warnings`）を消す。

### 4. 控えを戻すとき（`mnt/restore.rs`）

- 次の通し番号は、次の 4 つの一番大きいほうから、いつも 1,000 進める（読めない番号とは重なりうる。「残る限界」の 1 と 2）: 控えの次の番号、今の DB の次の番号、読めた商品の店内コード、消えた商品の一覧の店内コード。読めないものは飛ばす。今の決め方（[D-201](../decision-log.md) の 3）と同じで、枝番が無くなるので幅は 1 つになる。
- 復元で消えた商品の一覧（`restore_missing_products`）は、今の DB の商品のうち、戻した DB に同じキーが無いもの。JAN のある商品も載せる。前の復元の一覧と、控えに入っていた一覧の残りも合わせる。復元のたびに必ず書く。今の DB の商品は、名前の順で全部を返す `list_with_relations` で読み、店内コードのある商品だけを返す `list_with_instore_code` は消す。
- 入れ直しの要求（`reregister`）は、キーだけを受ける。前の店内コードは、保存した一覧からキーで引く。一覧に無いキーは断る。前の番号を別の商品が使っていれば、その番号は使わず、番号なしの入れ直しには新しい番号を付ける。
- 一覧を書くのは復元だけにする。`upsert_setting`（設定の更新）は、`restore_missing_products` を「この設定は、設定の更新からは変えられません」と断る（[38](../function-design/38-biz-system-service.md) §38.3）。書き換えられると、入れ直しに別の商品の番号を渡せてしまう。一覧から 1 行を外す command は、キーだけを受ける形で、復元の画面をつなぐ PR が作る。
- 次の番号か一覧を書けなければ、復元を成功にせず、元の DB へ戻す。
- 消すもの: `has_reservation`、番号を要求で渡す型（`ProductReregisterTarget`）、JAN を空にした商品の一覧（`restore_jan_cleared_products` と型）、`allows_pair` の引数。

### 5. 中の ID を出さない

今は、キーがたまたま JAN か店内コードなので、そのまま見せている所がある。キーが ID になると、全部が意味の無い文字になる。main `f727d5c6` に #445・#440・#443 を重ねた tree で、`product_code` の出る文・検索・並びを引いて洗った。

| 出る所 | 今 | 直した後 |
|---|---|---|
| 失敗の文と注意の文（15 か所） | `商品が見つかりません: {キー}`、`{キー}: 在庫がマイナスになりました（-2）` の形。`product_service.rs` 3、`stocktake_service.rs`・`stock_ledger.rs`・`unit_amount.rs`・`cmd/mod.rs`（「この商品コードは既に使用されています」）各 1、`inventory_service/` の `transfer`・`common` 各 2、`receiving`・`disposal`・`cancel`・`drafts` 各 1 | 商品名にする。商品が無くて名前が分からないときは、「商品が見つかりません」だけにする |
| 操作の記録の見出し（4 か所） | `商品を更新しました: {キー}` | `商品を更新しました: {商品名}`。キーは `detail_json` に残し、画面には出さない |
| 在庫の補正の結果と記録 | キーだけ | `StockAdjustment` と `detail_json` に商品名を足す |
| 言葉で探す（2 か所） | `product_repo.rs` の `push_keyword_condition`（商品の検索と在庫の履歴）、`disposal_repo.rs` の記録の検索が、キーの部分一致も見る | キーを外す。記録の検索には店内コードを足す。外さないと、`49` のような数字が ID の中の字に当たる |
| 番号で引く | `lookup_product_number` はキーも見る | キーを外す。`test_draft_req201_numeric_product_key_is_not_required_to_be_a_jan` は、キーだけに当たる番号では商品が自動で決まらず、選び直しになることを見る形に替える |
| 並び（13 か所） | キーの順に出る。棚卸しの全商品（`list_targets`。#440 の一覧と、終える前の一覧が使う）、棚卸しの記録の明細、数え直す商品の一覧、在庫の食い違いの一覧、記録の一覧の代表の商品、同じ JAN の候補、番号で引いた結果、在庫がマイナスの注意（仕入れ・廃棄・詰め替え・取消）、翌年の分が在庫より多い商品の一覧、商品の検索で値が同じときの順 | 商品名の順、同じならキーの順。直さないと、でたらめな順に見える。`SortKey::ProductCode` は消す |
| 仕入れの問い（`receiving_questions`） | 「もう数えましたか」と聞く商品が、キーの順に出る | 伝票の行の順。応答に商品名が無いので、受けた順のまま返す。今ある `test_receiving_req201_included_answer_does_not_add_again` に、B・A・B と渡すと B・A が返る例を足す |
| CSV | 読む列に「商品コード」、番号入りの写しに「商品コード」と「店内コード」 | 下の 6 |
| 紙 | キーを刷る紙は無い | ラベル（L9）には店内コードを刷る |
| 画面 | 入れ替えた画面は、商品をキーで見分ける | キーは送り返すだけで、描かない。番号は `jan_code` と `instore_code` を出す。40 と 44 に書き、つなぐ PR が確かめる |
| 見本のデータ（`seed_demo.rs`） | 意味のありそうなキー | ID の形のキーにする。描いてしまえば、開発の画面ですぐ分かる |
| 診断の log・下書き・送り直しの表 | キー | 今のまま。店の人は読まない |

### 6. 番号入り CSV の写しと、旧い取込みを消す

- 消す command は 6 つ: `preview_import`・`commit_import`・`prepare_instore_code_csv`・`list_prepared_instore_csvs`・`preview_prepared_instore_csv`・`export_prepared_instore_csv`。
- 消す file: `biz/instore_csv.rs`、`io/product_csv_store.rs`、`io/report_csv_exporter.rs`（使うのは写しだけ）。`biz/instore_csv.rs` のうち、欄を読む `field` と列の名 `COL_JAN`・`COL_INSTORE` は `preview_product_csv` も使うので、`product_service/csv_rows.rs` へ移す。
- `product_service.rs` の、番号の検査と文の組立て（`check_import_numbers`・`describe_number_findings` ほか）と、上書きの取込み。
- CSV を読む部品（`io/product_csv_importer.rs` と、数・単位・原価の読み方）と、大きさ・空・必須の列・同じ名の列を断る `parse_import_file` は、`preview_product_csv` が使うので残す。必須の列から「商品コード」を外す。
- 読み方の契約を見る次の 8 本は、`preview_product_csv` を呼ぶ形に書き直して残す: `test_import_req104_stock_unit_accepts_ten_codes_and_words`、`test_preview_import_req104_stock_unit_code_and_label_normalized`、`test_preview_import_req104_initial_stock_in_meters_for_m_rows`、`test_import_req104_cost_column_parses_two_decimals`、`test_import_req104_price_limits_in_preview_and_commit`、`test_preview_import_req104_missing_headers`、`test_csv_prepare_req104_rejects_duplicate_column`、`test_csv_prepare_req104_shift_into_unnamed_columns_is_field_count_error`。
- 消える試験が見ていた次の 3 つの入力も、残す試験に足す。負の売価は `…_price_limits_…` へ。大きさの上限の超過（CMD を通さず BIZ へ渡す）と、任意の列が無い行（単位は個、初期在庫・JAN・メーカー品番・取引先は null）は `…_missing_headers` へ。JAN の桁と検査数字は、今の `test_preview_product_csv_req104_stops_misread_rows` が見ている。
- `create_product_batch` が CSV の登録も受けるので、CSV の商品にも画面の登録と同じ決まりで番号が付く。

### 7. 文書

- `docs/decision-log.md`: 次の空き番号で決定を足し、D-188・D-122・D-201 に置き換えの行を足す。D-188 のうち、共有する JAN への店内コード、仲間・枝番・予約、番号入りの写しを置き換える。D-201 は、3 の進める幅と、4 の起点の番号を替える。
- [30](../function-design/30-biz-product-service.md) §4.2・§4.3・§4.4 を書き直し、§4.8・§4.9 の旧い取込みを消す。[71](../function-design/71-mnt-backup.md) §71.7 の 2a と 6a、[43](../function-design/43-cmd-settings-log.md) §43.9 の行の形。[38](../function-design/38-biz-system-service.md) §38.3 に、断る key を書く。
- [20](../function-design/20-io-product-repo.md)、[22](../function-design/22-mnt-migration.md)、[26](../function-design/26-io-product-csv-importer.md)、27（消す）、[31](../function-design/31-biz-inventory-service.md)、[35](../function-design/35-biz-stocktake-service.md)、[36](../function-design/36-biz-integrity-check.md)（まだ作っていない割当の診断も消す）、[40](../function-design/40-cmd-product.md)、[42](../function-design/42-cmd-sales-stocktake.md) の取込みの確定、[44](../function-design/44-cmd-inventory.md)、[10](../function-design/10-common-rules.md) の在庫の注意の文の例と、単位の変更の 2 行（CSV の上書き）、[master-tables](../db-design/master-tables.md) §1、`docs/architecture/` の `biz`・`cmd`・`io` の 3 本。
- [Square の ADR](../adr/2026-12-18-square-register.md): D2、O1、D11 の「発番を再開する」（L10 で入口を切り替えるまでは待たない、という決まりは変えない）、L2・L7・L8、「復元の後の番号に残る限界」（5 つを下の「残る限界」に替える）、X1・X8・X81〜X83、「コードと表の行き先」。中身は「Square への効き」に書く。
- [初期投入の手順書](../initial-load-runbook.md): 番号入りの写しを作る・運ぶ・照らす段と、「商品コード」の列の決まり（J2・J4）を消す。頭 24 の番号を、取り込みから外した行も含めて数え、1 件でも在れば止める。控えへ戻す道は、予行（流れ 2 の前文と手順 7）、店の時間切れ、照合が合わないとき（流れ 3 の前文と手順 7）、「なぜ 1 度で入れ切るか」の全部を、取り込みの取り消しに替える。控えへ戻すと、消えた商品の一覧に約 3,000 件が残る。照合が済むまで、次のまとめて登録も取り込みもしない。ラベルは店の DB に入れた後に刷る（予行の DB とは番号がそろわない）。投入の直後に控えを取る。「入れた後に誤りを見つけたら」の表は、JAN も商品の修正で直す形にする。
- [MSI の手順書](../msi-distribution-runbook.md) の「新しい PC は、空の DB のまま商品を登録して使い始めない」の理由。番号がキーと重なる話を、ラベルの番号が重なる話に替える。
- `docs/project-memory.md` の「商品の不変キーを守る」の行と、初期投入・運用開始後の在庫・JAN の誤登録・「入荷・訂正・復元」（復元後の JAN も商品の修正で直す）の 4 つの行、`docs/spec/requirements-coverage.md` の REQ-104・SP-101・SP-104。
- 旧い語は、AC11 の検索で残りを拾う。商品コードで探すと書いてある所は、21・44・65 の検索の条件。27 を消すので、`docs/FUNCTION_DESIGN.md` の索引も直す。
- 済む項目を同じ PR で外す: [backlog](../backlog.md) の「予約の無い品の登録の入口」（(1) と (2) がこの PR で済む。画面の形だけを、復元をつなぐ PR の行に移す）、「店内コード」の割当の診断・初期投入の行と、直した CSV の準備・同じ JAN の色の足し方の段。同じ所の「品名の前に商品コードの完全一致を引く」（TD-1548）も外す。店の人が打つ番号は JAN と店内コードだけになる。[Plans](../Plans.md) の関門 21 の「直した CSV の番号保持、予約と重複の診断」、関門 22 の 2 つ目、「製品の未決判断」の JAN 誤登録の訂正。

### 検査と生成物

`src-tauri/src/lib.rs`（登録の 2 か所と command の一覧）、`src-tauri/tests/seed_test.rs`（見本のキーを名指す）、`src/lib/bindings.ts`、`src-tauri/tests/architecture_test.rs`（例に使う `allows_pair` を別の名にする）、`src-tauri/tests/design_compliance_test.rs`（27 の行を外す）、`docs/function-design/90-traceability.md`。

## 順番

| 順 | PR | この PR との関係 |
|---|---|---|
| 1 | #445（起点の版 28）、#440（29）、#443（30） | 起点の版を直す PR は 1 本ずつ入れる。どれも番号の表と関数には触れない |
| 2 | **この packet**（31 以上） | |
| 3 | 商品の一覧と部門、取り込みの取り消し | どちらの計画も、この計画の後の形で書いてある。取り込みの取り消しは、初期投入の予行より前に入れる |

commit は 3 つに分け、この順に置く: 設計の文書、旧い取込みと写しを消す、キーと番号と復元。

番号入りの写しは、次の PR へ回さず、ここで消す。写しの準備と番号の検査は、仲間・枝番・予約の表を読む。残すと、すぐ消す物を新しい番号の形に書き直すことになる。写しを使うのは最初の投入だけで、店の DB に入れた後にラベルを刷れば要らない。消すことは owner が決めた（TD-1773）。R4 の承認で中身を見せる。

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: `rg -n "instore_code_groups|instore_code_reservations|instore_code_csv_lines|allows_pair|NumberUse|prepare_instore|commit_import|preview_import\b|jan_cleared|has_reservation" src-tauri/src` が 0 件。`bash scripts/check-command-drift.sh` が exit 0。
- AC2: 新しい DB の表が、実装の直前の main より 3 つ少ない。起点の版は、その main の最大の版より大きい。その最大の版までの DB を断り、表・行・版・操作ログが変わらない（`cargo slot test --lib migration`・`base_version`）。
- AC3: 赤に青の JAN を付けて登録し、赤を直した後に、青を本来の JAN で登録できる。赤と青の在庫の記録は、それぞれの商品に残る（T1、`cargo slot test --lib product_key_req101`）。
- AC4: 同じ JAN の商品は、登録・まとめて登録・入庫・JAN の訂正のどれでも、見せた商品と今の商品が同じときだけ足せる。候補が 2 つ以上でも、確かめれば足せる。店内コードは付かない（T2、`cargo slot test --lib product_key_req101`）。
- AC5: 店内コードと同じ番号を JAN に入れる操作は、上の 4 つのどれでも断り、何も書かない。消えた商品のラベルの番号も断る。外の番号を持つ商品があれば、`issue` はその番号を飛ばす（T3・T4 は `cargo slot test --lib req101`、T8 は `cargo slot test --lib restore_missing_req901`）。
- AC6: 復元のときに読めた番号は、次に出ない。同じ PC・新しい PC・まだ 1 つも出していない控え・戻し直し・次の番号の表だけが読めないときで確かめる。書込みに失敗すれば、元の DB へ戻る（T6・T7、`cargo slot test --lib restore_numbering_req901`）。
- AC7: 復元で消えた商品を、同じキーと同じ番号で入れ直せる。2 回目と、一覧に無いキーは断る。JAN と店内コードの両方を持つ商品は、JAN で入れ直しても店内コードが残る。前の番号を別の商品が使っていれば、番号なしの入れ直しには新しい番号が付き、JAN での入れ直しには店内コードが付かない。一覧は設定の更新から変えられない（T8、`cargo slot test --lib restore_missing_req901`・`upsert_setting_req901`）。
- AC8: 「中の ID を出さない」の表の、文・見出し・検索・番号・並びの全部に試験がある（T9〜T11 と、仕入れの問いの試験）。Writer は、`product_code` を日本語の文に入れている所を `format!` から引き直し、0 件になった一覧を PR に書く。
- AC9: `src/ui/check/product-patch.test.ts` が 10 項目で通る。`cargo slot test`・`cargo slot fmt --check`・`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`・`npm test`・`npm run build`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。
- AC10: 消した試験を `git diff origin/main -- src-tauri` で全部拾い、1 本ずつ「対象の機能が無くなった」か、代わりの試験の名前を PR に書く。どちらでもないものは 0。
- AC11: `rg -n "instore_code_(groups|reservations|csv_lines)|仲間番号|枝番|番号入り ?CSV|番号入りの写し|割当検査|照合してから新しい番号|CSV ?の上書き|番号入りの導入用" docs --glob '!docs/decision-log.md' --glob '!docs/plans/**' --glob '!docs/spec/requirements-coverage.md'` が 0 件。

## Design Readiness

引用する設計正本: 30 §4.2〜§4.4・§4.8・§4.9、71 §71.7、38 §38.3、master-tables §1、D-188・D-191・D-122・D-201、Square の ADR の D2・D11・O1。どれも同じ PR で直し、設計の commit を実装の前に置く。

判定: #445・#440・#443 が main に入れば ready。

### 決めたことと理由

- **キーは UUID にする。** 1 から数える番号だと、商品を消した後や、別の PC で作った DB の控えを戻した後に、同じ番号が別の商品を指しうる。UUID なら重ならないので、下書きと、復元で消えた商品の入れ直しが、前のキーをそのまま使える。`uuid` はもう依存に入っている。
- **復元のたびに 1,000 進める。** 同じ PC の続きか、新しい PC かは、次の番号からは見分けられない。通し番号は 1 億近くあり、1,000 ずつ進めても 9 万回以上戻せるので、見分けずに済ませる。幅は TD-1173 の値で、定数 1 つで替えられる。
- **L10 で入口を切り替えるまでは、復元の後の発番を待たない。** ADR の D11 と D-201 の 3 が決めた形のままにする。切り替えた後は、Square との照合が済むまで待つ。その形は L8 が作る。
- **同じ番号かどうかは、1 つの関数で見る。** JAN と店内コードを書くのは、商品を足す関数と直す関数の 2 つだけになる。DB の trigger で守る形は、どの商品の番号と重なったかを文にできないので採らない。
- **出した番号の一覧を持たない。** 次の番号を、読めた番号より前に戻さなければ、読めた番号は使い直さない。
- **消えた商品は、JAN のある商品も一覧に載せる。** キーで比べるので、載せるほうが条件が少ない。今は店内コードのある商品しか載らず、控えの後に JAN で登録した商品が消えても分からない（71 の TD-1356 の段）。
- **戻った JAN と番号が重なっても、控えの商品の JAN はそのままにする。** 「残る限界」の 4 のときの話だ。消えた商品を番号なしで入れ直せば、新しい番号が付く。TD-1278 は、控えの商品の JAN を空にして「直してください」の一覧に載せる決まりで、それをやめる（TD-1772）。R4 の承認で見せる。
- **同じ商品を 2 回入れ直せない。** 同じキーで入れるので、2 回目は「既に登録されています」になる。backlog の「予約の無い品の登録の入口」にある 2 つの反例（画面を読み直して 2 回登録する、前の番号が次の番号と同じになる）は、どちらも起きなくなる。

### あとで色違いにも付けるとき

据え置きの端末で色を選べないと分かったら、`settle_number` の「JAN があれば店内コードは付けない」を、「同じ JAN の商品がほかにあれば、新しい商品と、まだ番号の無い相手に `issue` で付ける」に替える。表・番号の形・復元・検索は変えない。`products` に「JAN があるなら店内コードは空」の CHECK を置かないのは、このためと、JAN を後から入れた商品のため。

### Square への効き

[ADR の D2](../adr/2026-12-18-square-register.md) は SKU にキーを入れるとしている。キーが UUID になると、Square の商品の画面に意味の無い文字が出て、JAN の無い商品はラベルを読んでも引けなくなる。だから次のように直す。

- SKU には、店内コード、無ければ JAN を入れる。JAN は今までどおり JAN の欄にも入れる。
- 送った商品との照らし合わせは、Square へ送る計画（D3・L3）が決める。この PR では決めない。
- L8 で Square の番号と照らして次の番号を進めるときは、頭が 24 というだけで店の番号とみなさない。

`24` の番号を据え置きのスキャナーで読めるかは P1 で確かめる。この PR はその結果を待たない。

### 残る限界

番号が重なると、前のラベルを読んだときに別の商品が出る。気づくまでに付いた記録は、ラベルの刷り直しだけでは直らない。

1. **前の復元の後に出した番号を回収できないまま、その復元より前の控えから始めたとき**（ADR の X83 を広げる）。控えを戻して登録し、次の控えを PC の外へ写す前に PC を失い、新しい PC に前の控えを戻すと重なりうる。戻すのが同じ控えでも、別の控えでも起きる。
2. **失った PC で、控えの後に 1,000 個より多く番号を出していたとき。** 登録を始めた日にまとめて登録し、控えを取る前に PC を失うと起きうる。
3. **頭 24 の元 JAN を持つ商品が、復元で消えたとき。** その番号が、別の商品の店内コードとして出ることがある。
4. **頭 24 の JAN を付けていた商品を直し、同じ番号を店内コードとして出した後に、直す前の控えへ戻したとき。** 前の JAN が戻り、ラベルを読むとその商品が出る。
5. **JAN を外して店内コードを付けた後に、その前の控えへ戻したとき。** 番号が消えて、ラベルを読んでも見つからない。これは、刷り直せば済む。

3 と 4 は、頭 24 の番号を JAN に登録していたときだけ起きる。店の一覧には 0 件で、初期投入の手順書が、在れば止める。1〜3 を閉じるのは ADR の L8 で、Square へ送った商品の分だけになる。

1 と 2 のために、結果は選んだ控えの日時を今と同じく返し、復元の画面が、その日時より後に貼ったラベルのうち登録に無いものを剥がす案内を出す。

### 試しの結果

旧レジを消した試しの copy（元は `5befae01`、旧レジを消す計画の 1 回目の試し）に、上の 1〜4・6 と、5 の文・見出し・検索・並びを仮に実装した。CSV を読む部品は、呼ぶ所が無いまま残した。

| | 前 | 後 | 測り方 |
|---|---|---|---|
| 採番の表 | 4 | 1 | 起点の SQL の `CREATE TABLE` |
| command | 7 つ減る | | `lib.rs` の登録の差 |
| Rust の製品の code | 23,426 行 | 19,655 行 | `mod tests` と試験の file を除いて数えた |
| Rust の関数 | 773 | 675 | 同じ範囲の `fn` |
| Rust の試験 | 918 | 782 | `#[test]`。157 本が消え、21 本を足した |

- 消した試験のうち、Scope 6 の 8 本と、次の 5 本は、残る契約なので書き直して残す: `test_batch_req101_confirmed_set_includes_discontinued_and_ignores_order`（名前の順とキーの順が逆の入力に替える）、`test_batch_req101_unconfirmed_blocks_only_another_batch`、`test_draft_req201_mixed_existing_red_new_blue_green_once`、`test_update_product_req102_detail_json_unchanged_fields_omitted`、`test_wire_revisit_req101_req104_numbers_keep_leading_zero_and_null_and_reject_numeric_input`。今の main にある復元の試験（`mnt/restore_product_tests.rs` の `test_restore_missing_req901_*` と、`mnt/restore.rs` の `test_restore_numbering_req901_*`）も、一覧と番号の契約は残るので、新しい形に直す。商品の用意に `commit_import` を使っているので、登録の関数に替える。
- `cargo slot test --lib` は 740 本が通り、40 本が落ちた。落ちた 40 本は、この変更を入れる前の同じ copy でも落ちる。旧レジを消した試しで直していない試験だ。`cargo slot clippy --lib -- -D warnings` は通った。
- 審査の 2 回目の後に足した試験と案内の文は、対象を絞って流した（`cargo slot test --lib` に、設定の更新・登録・復元の名を渡して 70 本が通った）。上の 740 本の全部は、その前の形で流したもの。CSV の 4 つの入力は、価格だけの CSV の試しの copy にある `preview_product_csv` で流した。
- 審査の 1 回目が挙げた反例のうち 5 つを試験に書いた。直す前の形では 5 つとも落ち、直した形では、同じことを見る Test Plan の試験が通った。反例は、候補が 2 つある確かめ、次の番号の表だけが読めない復元、消えた商品のラベルを JAN に入れること、入れ直しで別の商品の番号を渡すこと、色違いの JAN を棚卸しで読むこと。
- 確かめていない: 結合の試験（`tests/`）、bindings の生成と `src/` の型、今の main と #445・#440・#443 の上での build と試験（上の数は、どれも前の土台のもの）、書き直して残す試験、`seed_demo.rs` と在庫の補正の結果に商品名を足す変更、Windows での動き。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| TD-1356、REQ-101・102（JAN を直しても記録が動かない） | 30 §4.2・§4.4 | 3 | T1・T5 | 訂正の画面は非対象 |
| TD-1757、D-191、BIZ-01-D12（同じ JAN は見せてから足す） | 30 §4.2 | 3 | T2 | 同上 |
| D-188（書き換える）、TD-884・1163（番号の形と、重ならないこと） | 30 §4.3 | 2・3 | T3・T4 | レジで読めるかは P1 |
| TD-108・1173、REQ-901（使い直さない） | 30 §4.3、71 §71.7 | 2・4 | T4・T6・T7 | — |
| TD-1229・1284・1285・1287、MNT-01-D14（消えた商品を入れ直す） | 71 §71.7、30 §4.2、38 §38.3 | 4 | T8 | 復元の画面をつなぐ PR で L3 |
| REQ-103・206・303（探す） | 20 §2.3、21、44 | 5 | T9・T10、今ある `test_batch_req103_lookup_keeps_all_matches_beyond_first_page` | 画面が ID を描かないことは、つなぐ PR |
| BIZ-01-D7（変更の前後の記録）、PRODUCT-PATCH-D1（省いた項目は変えない） | 30 §4.4、40 §5.4 | 3・5 | T5・T11 | — |
| REQ-104、BIZ-01-D13（番号入りの写し） | 30 §4.8・§4.9 | 6（契約ごと消す） | AC1 | — |
| REQ-104、BIZ-01-D8・D10、SPEC-UNIT-D3・D5・D10（CSV の読み方） | 30 §4.8 | 6 | 書き直す 8 本 | — |
| MNT-03-D11、REQ-903（起点の版） | 22 | 1 | AC2、今ある `base_version` の試験 | — |
| D-083 | architecture | 6 | `biz_mnt_direct_db_io_reexport_allowlist` | — |
| CMD の登録・型の生成 | 40 | 6 | `scripts/check-command-drift.sh` | — |

## Test Plan

合成の値だけを使う。店内コードの期待値は、検査数字まで手で書く。右端の誤りは、実装の後に 1 つずつ入れて試験が落ちることを見て、戻す。「試した」は、試しの copy で落ちることを見た誤り。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 TD-1356 | 直した JAN で青を登録できない。記録が移る | BIZ・状態の遷移 | `test_product_key_req101_corrected_jan_returns_each_history_to_its_product` | キーを JAN から作る（試した） |
| T2 TD-1757 | 見せずに足す。確かめても足せない。色違いに番号を付ける | BIZ・negative | `test_product_key_req101_same_jan_needs_the_shown_products_and_gets_no_instore_code`、`test_product_key_req101_shown_products_are_compared_as_a_set`（名前の順とキーの順が逆の 2 商品） | 見せた商品と比べない（試した）。並びで比べる（試した）。色違いに `issue` を呼ぶ（試した） |
| T3 D-188 | 店内コードと同じ番号が JAN に入る | BIZ・negative | `test_product_key_req101_jan_and_instore_code_never_share_a_number`、`test_batch_req101_later_row_jan_equal_to_a_new_number_writes_nothing` | `check_jan_is_free` を抜く（試した） |
| T4 D-188、TD-108・884 | 番号の形が違う。外の番号と重なる。使い切った後に出す。全桁 0 を返す | BIZ・境界 | `test_instore_code_req101_*`（4 本）、`test_batch_req101_zero_jan_is_not_a_sales_number_even_after_reopening`（登録の結果と読み直しの、販売番号の検査だけを残す） | 使っている番号の検査から JAN を外す（試した）。全桁 0 の条件を、判定からか登録の結果から外す（試した）。検査数字の重みを逆にする。上限で止めない |
| T5 REQ-102、PRODUCT-PATCH-D1 | JAN を外した商品に番号が無い。外すたびか、部門を変えると番号が替わる。商品名だけを直すと JAN が消える | BIZ・状態の遷移 | `test_product_key_req102_jan_removed_gets_a_number_and_jan_added_keeps_it`（JSON から読んだ `jan_code` の省略・null・頭が 0 の値で更新し、読み直す）、今ある `test_product_update_request_clearable_fields_omitted_null_value_req102` に `jan_code` を足す、`test_product_key_req102_department_change_keeps_the_number` | 外すたびに `issue` を呼ぶ（試した）。JAN を入れたら店内コードを消す。`jan_code` の省略と null を同じに読む |
| T6 TD-108・1173 | 復元で読めた番号を使い直す | 結合（file） | `test_restore_numbering_req901_never_reissues_numbers_after_the_backup`、`test_restore_numbering_req901_starts_past_every_readable_number` | 幅を 0 にする（試した）。商品と一覧の番号を見ない（試した） |
| T7 REQ-901 | 番号の表が壊れていると復元できない。上限で失敗する。書けないのに成功する | 結合（file）・failure | `test_restore_numbering_req901_unreadable_or_full_counter_does_not_stop_restore`、`test_restore_numbering_req901_write_failure_recovers_current_db` | 今の DB の番号を見ない（試した）。上限で切らない（試した）。次の番号の書込みの失敗を無視する（試した）。一覧の書込みの失敗を無視する（試した） |
| T8 TD-1229、MNT-01-D14 | 消えた商品が一覧から落ちる。2 回入る。ラベルの番号が別の商品に付くか、消える | 結合（file）・retry | `test_restore_missing_req901_product_comes_back_with_its_key_and_number`、`test_upsert_setting_req901_refuses_the_missing_products_list` | 設定の更新で一覧を書ける（試した）。JAN で入れ直すと店内コードを捨てる（試した）。控えに残っていた一覧を見ない（試した）。使っている番号をそのまま渡す（試した）。出した番号を JAN として通す（試した）。JAN のある商品を載せない |
| T9 REQ-103 | ID の一部に当たる。記録の見出しに ID が出る | BIZ・negative | `test_product_key_req103_key_is_not_searched_and_not_shown` | 検索にキーを戻す（試した）。見出しにキーを入れる（試した） |
| T10 REQ-206・303 | ラベルの番号で記録が見つからない。並びがでたらめになる | DB | `test_list_inventory_records_req206_keyword_matches_numbers_not_keys` | 記録の検索にキーを戻す（試した）。代表の商品をキーの順で選ぶ |
| T11 BIZ-01-D7 ほか | 失敗の文に ID が出る | BIZ・表 | `test_messages_req103_never_contain_the_product_key`: 「中の ID を出さない」の文を、無い商品・負の在庫・同じ商品の 2 行で 1 つずつ出し、目印のキーが入っていないことを見る | どれかの文にキーを戻す |
| 残る限界の 1 | 限界を、無いものとして読む | 結合（file） | `test_restore_limit_req901_same_backup_on_two_pcs_reissues_same_number`（今ある試験を、新しい番号の形に直し、別の控えの例を 1 つ足す: 控え①を取る → Q を登録 → 控え②を取る → ①へ戻して A を登録 → 新しい PC に②を戻して B を登録すると、A と同じ番号になる） | 限界が無くなったのに、文書が残る |

## Recovery

- merge の後に誤りが見つかったら、`git revert` で戻す。店のデータは無い。新しい版で作った開発用の DB は、前の版が開けないので作り直す。
- 店に入れた後に、失った商品のラベルが別の商品に当たると分かったら、開発の担当が、誤って付いた記録を調べる。失った商品は新しく登録してラベルを貼り替え、当たった商品は数え直す。どちらの商品の物か判別できない記録は、戻せない。
- 復元の途中の失敗は、今の手順のまま、元の DB へ戻る。番号と一覧の書込みは、確定の前の同じ transaction で行う。

## Data Safety

- 消すのは tracked の file と、これから作る DB の表の定義だけ。手元の DB・控え・写しの CSV の file は消さない。
- 前の起点の版の DB と控えは、断るだけで中身を変えない（AC2）。実装の前に、owner の Windows に残したい DB が無いかを Coordinator が確かめる（版 24 までは無い。TD-1780）。
- 番号を付け誤ると、紙のラベルは後から直せない。だから、番号の重なり（T3・T4）と使い直し（T6〜T8）は、誤りを入れて落ちることまで見る。
- 実データ・控え・secret・台帳の原文を読まず、commit しない。
