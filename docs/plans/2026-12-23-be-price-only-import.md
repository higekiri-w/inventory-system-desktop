# Plan Packet: 商品 CSV で、新しい商品を足し、選んだ商品の売価と原価だけを直す（裏側）

## Workflow State

- Risk: R3
- Plan Commit: 2c0faad0f9e2a942682c95ee2b4ce8255a5fef02
- Amendments: 56a405473bc43f050dd5cd015eed7dfc762e8e89

## Risk

Risk: R3

Reason:
Tauri command を 1 つ足し、登録の command の引数と応答に項目を足すため（DEV_WORKFLOW の Risk Tiers の「Tauri command の DTO」）。誤ると、選んでいない項目が CSV の値に変わるか、一部の商品だけが入る。表は変えず、行も消さないので R4 ではない。

## Goal

Goal Invariant:

### 最小完了条件

- 商品 CSV を読むと、行ごとに、店のどの商品と同じか、どれと似ているか、新しいかが分かる。
- 1 回の確定で、新しい商品を足すことと、選んだ商品の売価か原価を直すことが、全部済むか、全部やめになる。

### 失敗定義

- 選んでいない項目（品名・部門・税率・JAN・メーカー・在庫と、選んでいないほうの値段）が変わる。
- 読めない数や崩れた番号が、0 や別の番号として入る。
- 途中で失敗したのに、一部の商品だけが入るか変わる。

### 非目的

- 画面。
- 大きさ・色・備考などの列。その列を足す計画（`docs/be-product-list` の後の「登録の入口」）が持つ。
- JAN の直しと、旧い取込み（`preview_import`・`commit_import`・番号入りの写し）を消すこと。商品のキーの計画（`docs/product-key-plan`、e80bb327）が持つ。
- 取り込みの取り消し（`docs/be-csv-import-undo`）。
- 税抜の売価を税込に直すこと。`売価` の列は税込として読む。
- 問屋の値上げの表の取り込み。会社ごとに形が違うので、補助しない（TD-1706）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

旧レジを消す実装（`docs/remove-old-register`、256d55cd）の上に積む（[Stacked train](../DEV_WORKFLOW.md#stacked-train)）。Ready は、それが main に入ってからにする。この後に商品のキー、その後に取り込みの取り消しが続く。棚卸しと仕入れの計画とは、どちらが先でもよい。

1. 振舞いを変えない整え（別の commit）。`src-tauri/src/biz/product_service.rs` で次の 2 つを切り出す。
   - `revise_product_price` の中身を、開いている transaction を受ける `revise_price_in` にする。
   - `preview_rows` の欄の読取り（品名・部門・売価・原価・税率・単位・初期在庫）を 1 つの関数にする。旧い取込みの文と並びは変えない。
2. `src-tauri/src/biz/product_service/csv_rows.rs`（新規）: `preview_product_csv`。あわせて、`src-tauri/src/io/product_csv_importer.rs` の `split_csv_fields` で、引用符の崩れた行を見つけ、`parse_errors` に入れる。崩れとは、欄の途中で引用符が始まる、閉じた引用符の後に字が続く、閉じていない、の 3 つ。見出しの行が崩れていれば、file ごと断る。`src-tauri/src/biz/instore_csv.rs` は、`parse_errors` を全部、列の数の誤りと案内している。番号入りの写しの準備の文と、書いた写しの読み戻しの文の 2 つを、「列の数か引用符が合わない」に替える。
3. `src-tauri/src/biz/product_service/batch.rs`: `ProductBatchRequest` と `ProductBatchResult` に `price_changes` を足し、`create_product_batch` の同じ transaction で直す。この欄の無い前の結果は読まない（理由は Design Readiness）。
4. `src-tauri/src/db/product_repo.rs`: 廃番を含む全部の商品を、部門名と取引先名つきで 1 回で読む `list_with_relations`。
5. `src-tauri/src/cmd/product_cmd.rs`（main thread で動かさない）、`src-tauri/src/lib.rs`（登録の 2 か所と、command の一覧の comment）、`src/lib/bindings.ts`（生成）。
6. 設計: `docs/function-design/30-biz-product-service.md` の §4.2（BIZ-01-D12 の「既存品への上書きは受けない」を「売価と原価の直しだけを受ける」に替え、CSV の新しい行どうしが同じ JAN のときは、画面で「取り込む」を押したことを別の商品だという確かめにする、と書く）・§4.4.1・新しい §4.8.1（BIZ-01-D14・D15）、`docs/function-design/40-cmd-product.md` の「商品の表」と §5.4、`docs/function-design/20-io-product-repo.md`、`docs/architecture/cmd-task-specs.md` の CMD-01、`docs/function-design/26-io-product-csv-importer.md`（崩れた引用符）、`docs/function-design/10-common-rules.md` の上限の表（売価・原価・初期在庫を掛ける所に、この 2 つの command を足す）、`docs/db-design/master-tables.md` の再送表の照合値と結果、`docs/function-design/90-traceability.md`（生成）。

表は変えないので、起点の版はそのままにする。

### 作る形

**読取り** `preview_product_csv(file_bytes) -> { rows, shop, error_rows }`。DB は変えない。

- `rows` の 1 行: `line_no`、`name`、`jan_code`、`department_id`、`selling_price`（空欄は null）、`cost_price_centi`、`tax_rate`、`stock_unit`、`initial_stock`、`maker_code`、`supplier_id`、`same`（同じと決まった商品のキーか null）、`near`（同じ商品かを聞く相手のキーの一覧）。どちらも無い行が、新しい商品である。
- `shop`: `same` と `near` が指す店の商品。今ある `ProductWithRelations` を、1 商品につき 1 回だけ入れる。
- `error_rows`: 今ある `ImportErrorRow`（行番号・元の欄・理由の一覧）。

**確定** `create_product_batch(req)`。`req.price_changes` の 1 件は、`product_code` と、替える値の `selling_price`・`cost_price_centi`。null の項目には触れない。応答の `price_changes` の 1 件は、キー、商品名、売価と原価の前と後。「変えない」は、送らないことで表す。

## Acceptance Criteria

読取り

- AC1　行ごとに、店の商品から候補を集める。廃番も含める。店内コードの欄があればその商品、無ければ JAN の欄の番号を JAN か店内コードに持つ商品、番号の欄が両方とも空なら、品名が同じか、片方がもう片方の先頭にある商品。
- AC2　候補のうち、品名も同じか、店内コードが当たった商品が 1 つだけなら、それを `same` にする。ほかは、候補の全部を `near` に入れる。
- AC3　品名は、空白を除き、全角の英数と記号（`￥` を含む）を半角にし、英字を小文字にして比べる。
- AC4　`商品コード` の列の値は使わない。
- AC5　売価が空の行は `selling_price` を null で返す。0 にも error にもしない。
- AC6　次の行は `error_rows` に入れ、`rows` に入れない: 8 桁か 13 桁の数字でない JAN（`4.90123E+12` を含む）、検査数字の合わない JAN、店に無い店内コード、読めない売価・原価・初期在庫（`約10`・`不明`）、店に無い部門か取引先、引用符の崩れた行（`5""20`、閉じていない `"25`）。空の file、大きすぎる file、同じ名の列のある file は、file ごと断る。

確定

- AC7　売価だけを選んだ商品は、売価と更新日時だけが変わる。原価だけなら、原価と更新日時だけが変わる。どちらも、価格の履歴 1 行（前と後の 4 つの値）と操作ログ 1 行が、1 商品の改定と同じ形で残る。送られた値が今と同じなら、履歴もログも書かず、応答の `price_changes` にも入れない。
- AC8　次のどれかがあれば、欄の名 `<キー>.price` と文を返し、新しい商品・番号・先に書いた売価を全部戻す: 範囲の外の値、同じ商品が 2 回ある、商品が無い。新しい商品の行が断られたときも、売価の直しを戻す。文にキーを出さない。
- AC9　`rows` が空で、`price_changes` だけの要求も受ける。どちらも空なら断る。
- AC10　同じ鍵と同じ内容の再送は、もう一度書かずに前の結果を返す。直しの内容が違えば断る。結果が未確認の間は、起動し直しても `get_unconfirmed_product_batch` で直しの結果まで読める。
- AC11　`cargo slot test`・`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`bash scripts/check-command-drift.sh`、`bash scripts/doc-consistency-check.sh` が exit 0。既存の試験は期待値を変えない（`ProductBatchRequest` を組む補助に空の一覧を足す行と、Scope 2 で替える案内の 2 文は除く）。

## Design Readiness

- 引用する設計正本: 30 §4.2 の BIZ-01-D12、§4.4.1、§4.8。40 の「商品の表」と §5.4。[D-191](../decision-log.md)。master-tables の「商品の表の再送（D-191）」。設計は同じ PR で直す。
- 判定: ready。引用した節と、使う関数は、どれも 256d55cd にある。

決めたことと理由は次のとおり。

- **確定を `create_product_batch` に入れる。** 再送、未確認の結果、起動し直した後の確かめが、そのまま使える。別々に送ると、片方だけ済むことがある。
- **直せるのは売価と原価だけにする。** 下絵が CSV から直すのはこの 2 つだけだ。ほかの項目は、書く道を作らないので変わらない。
- **番号が同じでも、品名が違えば聞く。** 下絵の「JAN が同じなら同じ商品」とは違うが、owner が 2026-12-24 に決めた（TD-1779）。店に赤だけがあるときに同じ JAN の青を書いた CSV を読むと、聞かなければ青が足されず、赤の売価が変わりうる。店で品名を直した商品を古い CSV で読むと、その行は聞く。店内コードは 1 商品に 1 つなので、品名が違っても聞かない。
- **見せた値と今の値を比べない。** 店の人は「520円に変える」と、替えた後の値を選ぶ。読んだ後に値段が変わっていても、選んだ値になれば思ったとおりだ。選んでいない項目は送らないので、古い値で上書きしない。
- **同じ商品の行が 2 つあっても、読取りでは止めない。** 両方で値段を変えようとしたときだけ、確定で断る。片方を「変えない」にすれば済む。
- **読取りを別の command にする。** `preview_import` は、売価の無い行を error にし、店の商品を商品コードで探す。決まりが違うので、項目を足すだけでは済まない。欄の読み方は Scope 1 の関数を両方が使う。
- **引用符の崩れは、共用の `split_csv_fields` で止める。** 今は `5""20` を 520、`0123""4565` を `01234565` と読み、字が消えたことに誰も気づけない。JAN の検査に届くころには正しい 8 桁になっているので、分ける所で見るしかない。旧い取込みも同じ行を error にする。列の数が違う行の文は、今のままにする。
- **この欄の無い前の結果は読まない。** 店へ配った版は無く、導入の前の DB との互換は保たない（`docs/project-memory.md` の Stable Facts、D-201）。D-191 の「版をまたいで照合する」は、配った後の版どうしの決まりとして残る。
- **file の検査は、今の `parse_import_file` を通す。** 大きさ・空・必須の列・同じ名の列を断る所は、ここにしか無い。必須の列には `商品コード` が残るが、次の商品のキーの PR が外す（計画の Scope 6）。それまで、この command を呼ぶ画面は無い。
- **似た商品はキーだけを行に入れ、商品の中身は 1 回だけ返す。** 似た商品が 1 行に最大 188 ある 3,000 行の CSV で、中身を行ごとに入れた前の試しの応答は 309 MB（出力 `MEASURE worst: … json 309468242 bytes`）、キーだけなら 24 MB だった。

比べる前に、半角カナを全角に直すことはしない。Rust の側に部品が無いためだ。候補が漏れても「新しい商品」と出るだけなので、店の CSV で漏れたら足す。code に `ponytail:` の印を残す。

### 画面に出る文

| 文 | いつ |
|---|---|
| 店の商品と同じですか | `near` のある行（下絵の問い） |
| 売価が違う／売価を決める | `same` の売価が違う行／売価が空の新しい行（下絵の問い） |
| JANコードが8桁か13桁の数字ではありません: … | AC6 |
| JANコードの最後の桁が合いません: … | AC6 |
| 店内コード … の商品が店にありません | AC6 |
| 「商品名」: 2 行で変えようとしています | AC8 |

数・部門・取引先・範囲の文は、今あるものを使う。

### 画面をつなぐ計画へ

- JAN のある行で「別の商品」を選んだら、その JAN の `confirmations` を組む。
- CSV の新しい行どうしが同じ JAN のときは、問いを足さない（TD-1775）。画面は行を全部並べて見せ、「取り込む」を押したことを確かめとして、全部の組の `confirmations` を 1 回で送る。
- `acknowledge_product_batch` は、次のまとめて登録か取り込みを確定する直前だけに送る。決まりの本体は、取り込みの取り消しの計画（`docs/be-csv-import-undo`、14d1bf7e）が 30 と 40 に書く。
- 応答の欄 `<キー>.price` は、行を探すためだけに使う。
- 表への貼り付けで届くのは、画面が数に直した後の値なので、読めない文字だったかは裏側には分からない。JAN は文字のまま送り、読めない数はその欄で止める。

### ほかの計画との重なり

| 計画 | 扱い |
|---|---|
| 商品のキー（e80bb327） | この PR の後。始める条件と Scope 6 は、この形で満たす。`stops_misread_rows` には、向こうが足すとした JAN の入力（7 桁・12 桁・全角・検査数字の誤り 2 つと、正しい 13 桁・8 桁）を初めから入れる |
| 仕入れを分けて入れる（81d90c13）、商品の列と一覧 | `revise_product_price` から書く所を出す整えが重なる。先に入った側の関数を使う |
| 全部の計画 | `lib.rs`・`bindings.ts` は、後の側が合わせて生成し直す |

BIZ-01-D14・D15 は、今の main とほかの計画に使われていない番号である。

### 試しの結果

商品のキーの計画の試しの copy（旧レジを消し、キーを UUID にした形）に、旧レジを消した copy の `parse_import_file` を戻し、この形を載せた。command は `cargo slot test --offline --lib`（対象は読取り・表の登録・価格の改定）。

- 対象の試験が全部通った（出力 `37 passed; 0 failed`）。右端の誤りを 1 つずつ入れると、どれも対応する試験が落ちた。`test_batch_req104_bad_price_change_undoes_everything` の 3 つは前の形で入れたもので、今の形では流し直していない。入れていないのは「新しい商品が 0 の要求を断る」と、Scope 1 の切り出しの誤り。
- 店の商品 CSV に似せた合成の 3,000 行あまり（同じ JAN の色違いと、番号の無い行を混ぜる。割合は TD-1584）では、空の店に入れるときも、入れた後に同じ CSV を読み直すときも、聞く行は 0 だった（出力 `MEASURE read again (rows,same,near,error)` の `near` が 0）。同じ JAN の組の確かめは、全部の組を 1 回で送って通った。品名と番号が両方とも同じ商品が 2 つある場合は、この CSV に入れていない。
- 似た商品が 1 行に最大 188 ある 3,000 行の CSV で、読取りは 0.3〜1.7 秒（最適化していない build。出力は 334・1484・1678 ms）、応答は 24 MB（出力 `MEASURE preview … json 24141901 bytes`）。
- 確かめていない: 旧い取込みと同じ code の中での切り出し（この copy では旧い取込みが消えている）、command の登録と bindings、clippy、256d55cd の上での build。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| BIZ-01-D14（新。選んだ項目だけの直し）、REQ-104 | 30 §4.8.1 | 3 | `test_batch_req104_price_change_touches_only_the_chosen_field`、`test_batch_req104_bad_price_change_undoes_everything` | 画面は非対象 |
| BIZ-01-D15（新。店の商品と並べる読取り）、REQ-104 | 30 §4.8.1 | 2・4 | `test_preview_product_csv_req104_places_each_row_beside_shop_products`、`test_preview_product_csv_req104_stops_misread_rows`、`test_preview_product_csv_req104_returns_every_cell` | 同上 |
| BIZ-01-D12・D-191・TD-1453（表の登録、再送、未確認の結果） | 30 §4.2、40「商品の表」、master-tables「商品の表の再送（D-191）」 | 3 | 既存の `test_batch_req101_*`、`test_batch_req104_price_change_touches_only_the_chosen_field` | 番号の付け方と、裏側が `confirmations` を求める決まりは変えない |
| SPEC-PRV-D5・REQ-105 | 30 §4.4.1 | 1 | 既存の `test_revise_product_price_*` | 1 商品の改定の動きは変えない |
| BIZ-01-D8・SPEC-UNIT-D5・D10（単位・原価・上限） | 30、10 の「入力の上限と安全な整数の範囲」 | 1 | 既存の `test_import_req104_*`・`test_preview_import_req104_*` | 読み方は変えない。引用符の崩れた行だけは、旧い取込みでも行の error になる |
| IO-03（引用符） | 26 | 2 | `test_parse_csv_req104_rejects_broken_quotes`、`test_csv_prepare_req104_shift_into_unnamed_columns_is_field_count_error` と `test_csv_prepare_req104_readback_mismatch_names_line_and_column_without_reserving`（案内の文） | — |
| BIZ-01-VAL-D1（空の file）、大きさの上限、同じ名の列 | 30 §4.8、40 §5.4 | 2・5 | `test_preview_product_csv_req104_rejects_empty_and_oversize_file` | — |
| CMD-01 の登録・型の生成・main thread で動かさない | 40 | 5 | `test_batch_req201_draft_commands_are_async`、`scripts/check-command-drift.sh` | — |

## Test Plan

合成の値だけを使う。期待値は手で書き、実装の関数から作らない。新しい試験は、右端の誤りを 1 つずつ入れて落ちることを確かめ、元に戻してもう一度通す。

読取りの試験の店と CSV は次のとおり。

- 店: JAN A の「ＡＢ糸 赤」（同じ JAN のほかの色は無い）。JAN B の「毛糸 赤」と「毛糸 青」。店内コード C の「かぎ針 5号」と、番号の無い「かぎ針 6号」（廃番）。
- CSV と期待値:

| 行 | 内容 | 期待 |
|---|---|---|
| 2 | JAN A、`AB糸 青` | `near` = A の赤 |
| 3 | JAN B、`毛糸　赤`（全角の空白） | `same` = 赤 |
| 4 | JAN B、`毛糸 緑` | `near` = 赤と青 |
| 5 | 店内コードの欄に C、`別の名前` | `same` = 5号 |
| 6 | JAN の欄に C、`別の名前` | `same` = 5号 |
| 7 | 番号なし、`かぎ針`、売価は空 | `near` = 5号と 6号。`selling_price` は null |
| 8 | 番号なし、`かぎ針 ６号`（全角の 6） | `same` = 6号 |
| 9 | 店に無い JAN、`かぎ針` | どちらも空 |
| 10 | 商品コードの欄に「ＡＢ糸 赤」のキー、番号なし、`丸ゴム`、初期在庫 3 | どちらも空。`initial_stock` は 3、`stock_unit` は `pcs` |
| 13 | 番号なし、`かぎ針 5号 竹`（店の品名のほうが短い） | `near` = 5号 |
| 14 | JAN A と店内コード C の両方、`AB糸 赤` | `same` = 5号 |
| 15 | 番号なし、`￥玉`（店に `¥玉` を足す） | `same` = `¥玉` |

11 と 12 は、実装の時に足した行（品名も番号も同じ商品が 2 つある。英字の小文字）。

直しの試験の商品は、売価 500 円・原価 83.33 円（`8333`）で始める。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| BIZ-01-D15 | 別の商品を同じとみなす。似た商品を見落とす。要らない問いを出す | 新規・BIZ | `test_preview_product_csv_req104_places_each_row_beside_shop_products`（上の表） | JAN が 1 つ当たれば品名を見ない。店内コードが当たっても品名で聞く。2 つ当たると先頭を選ぶ。全角と空白をそろえない。廃番を外す。JAN のある行にも品名の候補を出す。`商品コード` の列で引く。空の売価を 0 にする |
| BIZ-01-D15 | 崩れた番号や読めない数が入る | 新規・BIZ・negative | `test_preview_product_csv_req104_stops_misread_rows`: AC6 の行の誤りを 1 行に 1 つずつ置き、正しい JAN（13 桁・8 桁）の 2 行を混ぜる。行番号・理由の書き出し・理由が 1 つだけであることを見る | JAN の検査を呼ばない。空でない読めない売価を null にする。店に無い店内コードを黙って捨てる |
| BIZ-01-D15 | 読んだ値が別の欄に入る。読めない行が黙って消える | 新規・BIZ | `test_preview_product_csv_req104_returns_every_cell`: 全部の欄を既定でない値にした 1 行（部門 2・税率 8・単位 `m`・初期在庫 1.5・JAN・メーカー品番・取引先あり）を、手で書いた期待値と比べる。原価の読めない行を先、列の足りない行を後に置き、`error_rows` が行の順で、元の欄が残ることを見る | 原価に売価を入れる。部門・税率・単位を決め打ちにする。JAN・メーカー品番・取引先を返さない。列の数が違う行を捨てる。`error_rows` を並べない |
| IO-03 | 崩れた引用符の数や番号が、別の値になる | 新規・IO・negative | `test_parse_csv_req104_rejects_broken_quotes`: `5""20`、`"5"20`、閉じていない `"25` を 1 行に 1 つずつ置き、正しい `"500"`・`"5""号"`・空の `""` を混ぜる。見出しが崩れた file は断る | 3 つの崩れのどれかを通す。正しい引用符を断る |
| 空・大きさ・同じ名の列 | 空の file を 0 件として成功にする。大きすぎる file を BIZ に渡す。2 つある売価の片方を読む | 新規・CMD・negative | `test_preview_product_csv_req104_rejects_empty_and_oversize_file`: 今の `test_import_products_req104_rejects_oversize_file` と同じ形で command を呼ぶ。上限ちょうどの file は読め、1 byte 多いと CMD の文 `ファイルサイズが上限(20MB)を超えています` で断る（BIZ の文は括弧が全角なので、どちらが断ったか分かる） | CMD の大きさの検査を外す。`parse_import_file` を通さない |
| BIZ-01-D14、D-191・TD-1453 | 選んでいない項目が変わる。履歴が残らないか 2 行になる。起動し直すと結果が消える | 新規・BIZ・retry・restart | `test_batch_req104_price_change_touches_only_the_chosen_field`: P-1 は売価だけ 520 円、P-2 は原価だけ 90 円（`9000`）、P-3 は今と同じ 500 円。商品の全部の列を前と比べ、違うのは AC7 の列だけ。P-3 は何も変わらず、応答は 2 件、`product_price_revise` の操作ログは 2 行。履歴は P-1 が `500→520`・`8333→8333`、P-2 が `500→500`・`8333→9000` の 1 行ずつ。2 回送っても 1 行のまま。DB を開き直すと、未確認の結果に 500 と 520 がある。530 に変えた同じ鍵は断られる | 選ばない項目に 0 を書く。履歴か操作ログを書かない。変わらない直しを応答に入れる。照合値に直しを入れない。結果に直しを保存しない。新しい商品が 0 の要求を断る |
| BIZ-01-D14 | 一部だけ書く | 新規・BIZ・negative | `test_batch_req104_bad_price_change_undoes_everything`: 正しい直し 1 件と新しい商品 2 件に、AC8 の誤りを 1 つずつ足す。次の番号・商品・履歴・再送表が前と同じ。続けて、新しい商品の 2 行目の品名を空にしても、先の売価が戻る。直して送ると 2 件の登録と 1 件の直しが済む | 直しを登録と別の transaction にする。同じ商品の 2 件目を通す。文にキーを出す |
| SPEC-PRV-D5、BIZ-01-D8 | 切り出しで、1 商品の改定か、旧い取込みの読み方が変わる | 既存 | `test_revise_product_price_*`、`test_preview_import_req104_*`・`test_import_req104_*` | 途中の失敗で戻らない。変わらない改定がログを書く。error の文か並びが変わる |
