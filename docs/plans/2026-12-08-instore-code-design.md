# 関門21　JANで見分けられない商品とJANの無い商品の店内コード設計

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

この発注は計画書のみ。計画の独立review・固定後、別発注で同じPRの設計正本を直す。後続が実装するDB、PLU TSV、Z004、Tauri commandの入出力、商品登録・一括取込み・棚卸しの画面遷移を決めるため、設計もR3とする。

移行案はv19の後に追加する非破壊のmigration。旧部門コードの商品があれば開く前に止める（22 §16・§19、v9・v10の起点検査）。TD-1161は変換を用意しない根拠であり、既存行を消してよいという判断ではない。旧行の変換・削除、従来の復元・退避の打切りを伴う案はR4。本案は既存の復元処理を通して同じ起点検査に掛ける。後続がその境界を越える場合はR3のまま進めない。

## Goal

Goal Invariant:

### 最小完了条件

設計正本だけで、通常品、元JANを共有する別商品、元JANの無い商品を登録し、紙で売り、当日の締めで売上・返品を該当商品の在庫に一度だけ反映し、翌日も同じ番号で売る流れを追える。どの操作で商品の選択が要るか、確定前に戻る道、確定後に取り消す単位、実機で初めて判定できる条件を特定できる。

### 失敗定義

先に登録した品の履歴が別の商品へ移る、共有JANで先頭の品に売上・計数が付く、古い紙で新しい品が売れる、8桁を出力できても翌日の枠照合で消失扱いになる、または設計だけで関門21を完了扱いにする。

### 非目的

旧コードの読替え・履歴の再分類、JAN別名機能（D-122）の先行実装、精算の識別・取消規則の変更、部門キー売上の商品別推定、関門20の画面刷新は扱わない。設計書には新しい契約と「runtime待ち」を明記する。今回は正本・code・設定・生成物に手を入れない。

## Scope

### 正本へ入れる契約

以下は設計案。導入前に実施すること、部門コード全廃、品ごとの割当、共有JANの選択、返品、JAN-8出力、紙・ラベルの使用と単品・一括出力、初回書込みでの確かめ、今回のreview編成はowner判断（Ledger）。番号の形と、部門の付け替えで番号を変えないことは2026-12-08のowner決定（TD-1163）。店内コードを別欄に持ち、商品の主キーを変えないのはCoordinator案。表示用の部門2桁の出所は「owner への問い」の4番目で確認する。

1. **商品・発番**。元JANは任意・非一意の `products.jan_code`。新欄 `products.instore_code TEXT NULL` は値があるときだけ一意とし、DBのCHECKで先頭 `24`・ASCII数字ちょうど13桁を求める。形は `24` ＋ 発番時の部門2桁 ＋ 仲間5桁 ＋ 枝番3桁 ＋ EAN-13の検査数字1桁。BIZは既存のJAN検査数字検証を共用する。部門2桁は人が読む表示だけで、アプリは番号を分解して部門・仲間を引かない。所属部門は必ず `products.department_id` から引き、部門を付け替えても発行済みの店内コードはそのまま使う。
   同じ元JANの品を一つの仲間とし、元JANの無い品は1品で一つの仲間とする。通常品のキーは元JAN、JAN無しと新規の共有群の行は店内コードをキーにする。後から仲間を追加するときは既存品を品名で示し、別商品として追加する確認後、同じ書込みトランザクションで既存品にも未割当分のみ振る。保存済みキー・元JAN・既存の連動設定・FKは維持する。発行済みの番号は仲間が増えても振り直さない。
2. **衝突と再使用**。店用の採番台帳（アプリ管理のSQLite、在庫DBの復元対象外）は、仲間ができたときに店で一つの順に仲間番号（`00001`〜`99999`）を一度だけ振る。台帳に元JANと仲間番号の対応（元JAN無しは品ごとの対応）、店で次に振る仲間番号、仲間ごとに次に振る枝番（`001`〜`999`）を持つ。新しい品にはその仲間の次の枝番を振る。台帳は仲間番号と枝番の組を一意に予約する。同じ仲間でも品ごとに発番時の部門2桁が違ってよく、部門を変えて同じ組を使うことはできない。
   書込みロック下で発行先・仲間・枝番・13桁の番号を予約し、商品を保存する前に台帳へ永続化する。商品・群・PLU未反映の変更は商品DBの1トランザクション。予約後に保存が失敗しても欠番としてよい。確定前は印刷不可。予約は発行先の不変キーと対にして残し、応答喪失・廃番・復元後も別の品への再使用を拒む。
   新規・CSV・上書きとも元JAN・不変キー・割当済み番号（廃番を含む）、CSV全行の元JANとキー、既知の全占有枠（externalを含む）を正規化し、店内コードの13桁全体を両方向に照合する。本人のキー＝店内コード、仲間の元JAN＝最初の品の元JANキーは正当。元JAN同士の一致だけで拒まない。TD-884の外部番号も元JANとして先に全件を照合する。新発番が占有に当たれば次へ、持込みの番号や後着JANが他品の店内番号と衝突すれば行・相手・欄を示して停止。番号の由来を先頭だけで判定しない。新しい枝番が必要でその仲間の `999` を使用済み、または新しい仲間が必要で `99999` を使用済みなら、発番を止める。折り返しも欠番の再使用もしない。その画面に該当する原因と対処を示す。文案「店内コードを発行できません。［この元JANの枝番を使い切りました／店の仲間番号を使い切りました］。登録済みの品なら、その品を選んでください。新しい品なら、発番範囲の見直しを管理者に依頼してください」。
3. **初期投入**。CSVに文字列の任意列「店内コード」を持たせる。予行と本番で使う同じ番号入りCSVを一度作る。新規準備操作で対象全行・レジ占有を先読みし、必要行だけ番号を割り当てた写しを保存する（元資料を上書きしない）。外部番号は対象外行の分も候補から除く。確定用previewは読取りだけ。番号のない要採番行を黙って通さず準備操作へ案内する。同じ元fileの再準備は内容hashと元行で同じ予約を返し、編集・並べ替えは番号入りの写しで行う。以後はその写しを使い、行順・品名を同一商品の鍵にしない。確定・再取込みは不変キーと既存の割当で照合し、既存キーは上書き候補として比較・明示選択、既発行番号の別商品への付替えを拒む。採番元の異なる予行用DBと本番への初回投入も、準備時の予約記録で元JAN・仲間・枝番・発行先・13桁を受入側の台帳と照合し、全行・占有を再検査する。同じ予約は維持し、対応が食い違う場合は行を示して停止する。受け入れる予約を先に永続化し、仲間番号と各仲間の枝番を既予約の先まで進める。新規の単独JAN-8/13はキー＝元JAN。上書きで列省略なら割当を維持。D10 F2は通常品の8/13桁キーで元JAN空を拒否し、割当を確認できる元JAN無し品だけ通す。指数表記・元JANの検査数字・単位変更の拒否は残す。
4. **レジ番号・PLU**。出力番号は `instore_code ?? jan_code`（8/13桁）。商品キーの暗黙の代用なし。差分・全件とも対象の各商品にその番号の1行・1枠。共有元JANの代表行や価格・税率の群内一致条件を廃す。対象・連動・未反映は個別。フォームとCSV新規のPLU対象の初期提案は有効な販売番号（JAN-8を含む）から行い、明示設定を優先し、上書きで対象欄が空なら既存値を保つ。元JAN→店内番号に変われば対象の旧準備行を確定できず、当該品を未反映にする。旧枠は自動解放しない。同じ販売番号の管理枠→同番号の最小external→最小free、空きなしはその品を要修正。新たに生成する番号で既存externalを横取りしない。初回・復元後は完全な占有照合まで発番・書出しを待つ。初期投入では番号入りCSVの準備前にSDを読み、商品登録前の日のZ004も売上取込と独立に占有照合へ使う。印刷済み番号も復元で再発行しない。台帳の世代・仲間番号と各枝番の予約履歴が確認できないPCでは採番を止め、最新の採番台帳を回復して照合する。復元そのものは従来どおり。採番台帳の控えには最終発行以降の版が必要。予約履歴の連続性を実証できなければ新規発番を再開しない。紛失時の回復成立性は後続の合成試験で扱う。
5. **Z004・返品**。parserは物理行・符号付き数量・金額・正規化番号を保持する。BIZは店内番号の一致→元JANの候補全件（設計済みD-122の旧JANは両方0件のときだけ）の順。キーが元JANと同じ最初の商品を優先しない。単独は自動、0件は既存の行エラー。複数ならpreviewに元JAN、行番号、数量・金額、候補のキー・品名・店内番号を返す。未選択行は生の単位と候補集合をtokenのcacheに保つ。行の全量を帰属できる品を選ぶまでそのZ004は確定不可。選択・選び直し・破棄はDBに書かない。確定時はtoken、行、重複/余剰/欠落回答、選択キーと現候補集合をTX内で再検査し、変化時は再preview。選択後にその品の単位で換算し上限・連動を判定。売上は選んだキー、movementは連動品だけ。確定後の訂正は取込IDの取消→再取込みで再選択する。精算の重複拒否・時系列・再計算は維持する。
6. **SDと当日の締め**。SD読取りで対象Z004の未解決行を同じ選択画面へ集める。scan token・fileの識別（hash）・物理行を組にし、同じ行番号の別fileへの回答流用を拒む。全回答後に一括確定。対象の増減・候補の変化は再読取りへ戻す。日報→対象Z004→EJの順、fileごとの原本の写し→確定、先に成功した項目の結果と重複防止を維持する。返品は31 §12.4の明細ごとの回答を使う。読んだ連動品は返品保存時のmovementなし、当日の締めの負のZ004で戻す（共有元JANは選択）。未読行・Z004で動かない非連動品は従来どおり保存で動かす。交換の片側だけ読んだ場合も行別。読んだ番号をboolから推測しない。
7. **棚卸し・帳票**。棚卸しID内で固有の店内番号/単独JANならその明細、共有元JANなら同群の候補から品名で明示選択して数量欄へ進む。未選択・取消で計数なし。商品を指定した候補クリックは商品キーで直接その明細へ進み、再度バーコードとして解釈しない。画面と紙では同じ元JANの仲間を並べ、品名・人が読める店内番号・バーコードで区別する。元JAN無しは独立した品。紙の表と商品タグ用ラベルは同じ番号を使う。単品と選択した複数品を既存画面から印刷プレビューへ送り、再印刷で採番しない。

### 設計を固定した後の変更先

パスは `docs/` 基準。番号だけで参照する機能設計は `function-design/` 内の次のファイル。各行は改訂する節と差分を表す。

| 正本 | 節・入れ替える契約 |
|---|---|
| decision-log.md | D-188を予約。DecisionはTD-1163の番号の形・仲間＋枝番の採番・部門表示の不変性を含む上記とLedger、Whyは品別在庫・既存履歴と同日締め、Alternativesは下記、Guarantee rangeは一意または選択済み連動品、Compatibilityは移行停止と履歴保持、出所はTD、RevisitはCV17・初回紙読取り・集約行・採番回復。D-028（集約・貼付け）、D-106（部門発番）、D-117（枠の鍵）、D-118（D4）、D-140（F2）、D-141（登録）、D-148（返品判定）、D-165（方向の具体化）、D-166（候補1・F2・PLU）、D-180（第2部の保証）、D-187（(3)の検証時点）に `Superseded in part by: D-188` と対象だけ追記。D-122の別名は別機能。既決本文は保存。 |
| adr/2026-10-16-stocktake-count-placement.md | SPEC-STK-CNT-D4の先頭割当と群全体の連動禁止、D10・D12の旧違反診断を置換。D7の取消・D8の再計数・精算順は継承。 |
| db-design/master-tables.md | §1/1a/2。instore_codeの列・制約、仲間＋枝番の一意性と13桁全体の双方向の衝突検査、元JAN群と別名、5パターンを更新。旧 `code_prefix`・`next_seq` の利用を廃止（TD-1161）。発番時に使う部門2桁の出所はowner確認待ち。推す案は任意のレジ部門番号（01〜99、未設定は発番時に00）。 |
| DB_DESIGN.md | テーブル一覧のproducts・departmentsと詳細への対応。店舗の採番台帳と業務DB・控えの関係。 |
| function-design/20-io-product-repo.md | §2.3・2.11、IO-01-D5。キー検索と販売番号・元JANの候補検索を分ける。部門別採番APIを除き、検索・件数・ページングの母集団をそろえる。 |
| function-design/22-mnt-migration.md | §16・18・19・25・28に続く新migration。既存キー・FK・行を保つ列と一意索引を追加。旧発番列は利用・公開を止め、既存行を書き換えて列値を消す移行はしない。旧形式の判定と停止文は下記。 |
| function-design/26-io-product-csv-importer.md | §18.2–3。任意列と空・欠落を区別する文字列読取り、BOM/CP932、採番済みCSV往復。 |
| function-design/30-biz-product-service.md | §4.2–4.4、4.8–4.9、BIZ-01-D6・D10を割当・CSV契約へ置換。D11再送と既存群の一括非連動化を廃す。D8の単位・再計数、D9の別名の境界を明示。 |
| function-design/25-io-plu-formatter.md | §12.2–4。CV17のスキャニングコード列と検査数字。8桁のファイル表現は実機probeの結果を採る。11列・文字コード・行hashの対象を保つ。 |
| function-design/33-biz-plu-export-service.md | §16.2–8。販売番号ごとの対象、占有・採用・予約・要修正・確定の再照合。元JANの代表交代に依存する処理を除く。 |
| db-design/plu-tables.md | §25のscanning_code、external・管理枠の一意範囲と復元後の照合。 |
| function-design/23-io-z004-parser.md | §13.2・13.3.1・13.4–5。売上の正規化と占有snapshotの番号を区別。後者も既知のJAN-8詰めを解く。未知コード・空枠は区別。 |
| function-design/24-io-csv-import-repo.md | §14.2・14.10–12。解決後のキー・元行、当時のstock_linked、取消はimport ID。未選択を確定売上/行エラーとして保存しない。 |
| db-design/pos-tables.md | sale_recordsと§12の照合手順・複数候補・確定時の写しを改訂。 |
| function-design/32-biz-csv-import-service.md | §15.2–5・15.9。未選択cache、選択後の換算、確定TX・取消・再試行。 |
| function-design/37-biz-daily-report-import-service.md | §37.9–10。SDの対象条件を保ち選択を先に集め、途中失敗は項目別の結果を返す。 |
| function-design/55-ui-csv-import.md | §55.0・55.2–3、UI-07-D17。単独・SDの選択、未選択表示、戻る・再読取り・確定・取消。 |
| function-design/31-biz-inventory-service.md | §12.4と入出庫履歴検索。選んだ品とregister_processedで反映元を決め、履歴は販売番号でも探せる。 |
| db-design/transaction-tables.md | return_items.register_processedの理由・例から共有群の例外を除く。 |
| db-design/tracking-system-tables.md | inventory_movementsの返品・Z004例を31 §12.4へ合わせる。 |
| function-design/63-ui-return-exchange.md | UI-03-D23・D25。明細ごとの質問、保存時か当日の締めかを品に合わせて示す。 |
| function-design/35-biz-stocktake-service.md | §20.4・20.9。候補解決と計数保存を分ける。 |
| function-design/73-ui-stocktake.md | UI-10-D2・D11・D12、§73.5・73.8。共有元JANの選択、取消・キーボード復帰。 |
| function-design/36-biz-integrity-check.md | §21のshared_jan_conflictsを廃し、要割当の欠落・番号衝突を名指す。正しい共有群を違反にしない。自動付替えなし。 |
| function-design/75-ui-integrity-check.md | UI-13の共有群の違反一覧・直し方を新しい診断に替える。 |
| function-design/40-cmd-product.md | CMD-01。create_productの群追加確認を明示する入力、get_product/search_productsの元JAN・店内番号、list_departmentsの旧発番欄の廃止と、問い4で任意のレジ部門番号を採る場合の入出力、preview_import/commit_importの店内コード列。新設prepare_instore_code_csvは準備するCSVの写しを返す。 |
| function-design/41-cmd-pos.md | §17.5・17.6。parse_and_validate_csvに未選択行、commit_csv_importにtoken＋行別回答。prepare_plu_export/list_plu_dirty/confirm_plu_export_savedの表示番号と準備行の照合。印刷用get_instore_barcodes(product_codes)は確定済みの品名・元JAN・店内番号を返す読取り。 |
| function-design/42-cmd-sales-stocktake.md | CMD-10 find_stocktake_itemの単一/複数/なしの結果、選択済みキーでの指定。run_integrity_checkの診断型。 |
| function-design/45-cmd-daily-report-import.md | §45.6a・c。scan_register_sdの未解決行、commit_register_sd_bulk_importのfile別・行別回答を同じscan tokenに結ぶ。 |
| function-design/50-ui-product-list.md | §50.2・50.5–6。元JANグループ表示と品名・販売番号、1商品/複数選択から印刷する導線。 |
| function-design/51-ui-product-form.md | UI-01b-D5・D17・D18・D26。旧ダイアログ・部門拒否を撤去し、同品の重複と別品の追加を選び分ける。先登録品も再取得。 |
| function-design/58-ui-stock-inquiry.md | 商品・在庫少の検索/選択を店内番号でも動かす。明細へのリンクは不変キー。 |
| function-design/60-ui-product-import.md | UI-01c-D6・D7・D16–18、§60.3–6。準備済みCSV、行別の衝突、上書き・再preview・確定。 |
| function-design/65-inventory-record-traceability.md | 一覧の明細JOINの検索対象に店内番号。売上・計数の当時のキーを保持。 |
| function-design/67-ui-plu-export.md | UI-08-D3・D7・D8、§67.8.1・67.9。販売番号別の準備/保存済み行・要修正、新節に表/ラベル出力。旧ブラウザ保存形式は再準備へ誘導し、新しい未反映を消さない。 |
| function-design/68-ui-backup-restore.md | 復元の失敗時の案内に旧版起因の停止と復旧先。 |
| function-design/71-mnt-backup.md | §71.7・71.9。旧版起点検査の伝播と失敗時の元DBの復帰、採番の継続条件。 |
| SCREEN_DESIGN.md | 登録・表示列、独自コードの認知負荷（341、396–400行）。品名・元JANのまとまり・販売番号、選択・帳票への導線を示す。 |
| ARCHITECTURE.md | UI-01b・BIZ-01等の責務表。BIZで番号と取込みを判断。 |
| FUNCTION_DESIGN.md | 冒頭のD-118の要約と機能一覧。該当の新契約を引く。 |
| architecture/biz-task-specs.md | BIZ-01/02/03/04/07/08。部門発番・群非連動・先頭割当・元JAN集約を正本への参照に替える。 |
| architecture/io-task-specs.md | IO-01/02/03/04。番号検索、CSV列、売上と占有・出力の形式を区別する。 |
| architecture/ui-task-specs.md | UI-01b/c・07・08・10。部門による拒否を撤去し、選択と印刷の入口を同期。 |
| UI_TECH_STACK.md | D-052 C23・C26。群追加・取込後に既存品も再取得、非連動化用の条件を除く。 |
| plu-export-and-real-csv-verification.md | PLU確認項目・検証用データのJAN無しの期待値（205行）。過去の実機観測は保持し、新形式のprobeを引く。 |
| ACCEPTANCE_SCENARIO.md | 第2部の「見る品」、順2–5・判定(3)。ふだん実際に売れた連動品で、固有番号または共有元JANの選択を通して当日の減少を確認。小数の数量の非対応・部門キー、送り・(h)の判定は保持。 |
| initial-load-runbook.md | J2・J4、流れ1手順2–5・75行付近、流れ2の予行・流れ3(d)–(h)・投入後訂正。部門ごとの手採番と接頭辞の停止を除き、JAN無し・共有群は準備済みCSV、単独8桁は元JANをキーにする。98–99行の00000付きJANを8桁に直した**全場合**に最終表から手順2の13桁群の行数・異なる元JAN数、対象商品数・異なる出力番号数・除外数を再集計。(d)はこの控えを使用。初回(f)に紙で店内番号の品名と値段を照会。 |
| backlog.md | 38行のDATA-2と104行の店内コード項目を下記の順・Risk・code・試験・probeを持つruntime項目に置換。D-122は未実装の別件。 |
| Plans.md | 「導入の前の関門」21は設計済み・runtimeと初回実機確認待ち。20は21を含むUI変更後、その後の版で受入第1部→関門12→予行。 |
| function-design/90-traceability.md | REQ/spec参照の増減時のみ再生成しdriftを確認。手編集しない。 |

### 移行・wire・後続の実装順

起動と控えの再オープンの両方で、DDLの前に旧部門接頭辞＋ハイフン＋連番の商品キーを全部門・廃番込みで検出する（30 §4.3、商品CSV由来も対象）。停止文案「部門の旧コードを使う商品があるため、このDBを移行できません。元のDBと控えを保管してください。開発・試験用は22 §16の退避手順で空のDBから開始できます。元の記録を使う場合は対応する旧版で開いてください」。復元時は「選んだ控えの移行で停止しました」を付け、元DB復帰の成否を実際の結果で示す。復帰失敗を成功にしない。既存の数字キー・FK・確定済み売上/計数を再割当しない。割当のない旧い共有群は要割当として表示し、登録操作で確認して付与。migrationで連動をONにしない。

番号はJSON/CSVとも文字列。未割当の返却はnull。選択回答は `{line_no, product_code}` の配列、SDではfile単位に束ねる。数量・金額・候補をUIから確定値として受けない。単独・一括とも未選択行が無い従来入力は空回答と同義。商品を指定する既存URL・query keyはproduct_codeを運ぶ。印刷操作は既存の商品一覧/PLU画面に置き、新規routeは不要。

次をbacklogのruntime項目に引き渡す。パスの `db/`・`biz/`・`cmd/`・`io/`・`mnt/` は `src-tauri/src/`、`features/` は `src/` 以下。行は起票時の入口。全項目はR3見込み。設計→①→②・③→④の順で、②・③は①の同じ番号契約を使用する。

| 後続 | 型・JSON・関数・fixtureの変更先と試験 |
|---|---|
| ① 商品・CSV・移行 | `db/migration.rs:50`（現行v19は143行）、新しい版、`db/schema_v1.rs:16,30`は旧fixtureの基線。起動/復元は `mnt/restore.rs:489,619`、`mnt/backup.rs:574`。合成旧版を通常起動・復元の両方に通し旧行/途中失敗の前後を照合。 `biz/product_service.rs:166,221,405,472,1410,1554,1593,1919`、`biz/jan_code.rs:18`、`db/product_repo.rs:420,802,820,944`、`io/product_csv_importer.rs:55`。共有化を双方同時に確定。 `cmd/product_cmd.rs:20,76,90,248,274`、`cmd/mod.rs:195`、`features/products/ProductFormPage.tsx:155,284`・SharedJanCustomCodeDialog・product-form-request・import/useProductImportFlow.ts:117。旧C23と登録/CSV/整合性のmockを更新。正常seedと旧移行用fixtureを分ける。 |
| ② レジ・PLU・紙 | `biz/plu_export_service.rs:154,237,384,509,700,724,737`、`io/plu_formatter.rs:145,188`、`io/z004_parser.rs:238,294`、`db/plu_slot_repo.rs:97,123`、`db/product_repo.rs:847,903`。CV17 probe→同じ販売番号のprepare/confirm/翌日照合→印刷。 `cmd/plu_export_cmd.rs:84,122,162`、`features/plu-export/PluExportPage.tsx:105,317,660`、ProductTable・PriceRevisionTable。旧localStorageと新準備行の混在で未反映を落とさない。実機確認は初回の予行/書込みへ。 |
| ③ Z004・SD・返品・棚卸し | `biz/csv_import_service/{mod.rs:43,parse.rs:218,commit.rs:56,rollback.rs:92}`、`db/sales_repo.rs:60,557`、`cmd/csv_import_cmd.rs:41,118`、`cmd/daily_report_import_cmd.rs:102,386`、`biz/daily_report_import_service/bulk.rs:29,214`。 `biz/inventory_service/returns.rs:191`・`cmd/return_cmd.rs:16`・ReturnExchangePage、`db/stocktake_repo.rs:529`・`biz/stocktake_service.rs:799`・`cmd/stocktake_cmd.rs:110`・StocktakePage.tsx:987、`biz/integrity_service.rs:136`・IntegrityCheckPage。単独/SDの画面とcache、棚卸しの選択と取消、途中の候補変更・期限切れを試す。 |
| ④ 結合・初期投入 | `db/disposal_repo.rs:464`の履歴LIKE、`features/stock-inquiry/lib/filter-low-stock-list.ts:41`、`src/components/patterns/useProductAddSuggest.ts:90`の入庫・返品・手動販売・廃棄・振替、集計 `biz/sales_service.rs:250,388` の既存キーを通して確認。 `src-tauri/src/seed_demo.rs:220,329,552`、`db/test_support.rs:26`、`io/l3_fixtures.rs:98,115,138,652,980`、`tests/fixtures/z004/setup-products.sql`と同README、商品/取込のtest-fixtures・画面mock。合成の通常/共有/JAN無し/JAN-8→紙→売上・返品→翌日照合→取消、通常の失敗と再起動を試す。 |
| 各項目の生成義務 | commandを増減する項目自身が `src-tauri/src/lib.rs:342,356` の登録とSpecta生成、`src/lib/bindings.ts:1087,1536,1656,1691`（ImportRow、PluPreparedRow、ProductCreateRequest、ProductResponse等）、callerとmock・wire往復・不正入力・traceabilityを同期。 `src/lib/invalidation-contract.ts`のC23/C26と `src/lib/query-keys.ts:58,108`、直リンクの再訪も対象。 |

## Acceptance Criteria

以下は**設計正本の改訂後**の合格基準。起票時に実施する検査はAC4の2本と今回の差分確認。

- AC1　`git diff --name-only 1c799560 HEAD -- docs` と Scope の正本表を突き合わせる。各行の節に担当する契約・後続の検証があり、条件付きの自動生成物は生成結果と一致する。ledgerの全行に行き先がある。
- AC2　`rg -n '独自コード|code_prefix|next_seq|先頭.{0,15}(商品|SKU|紐付)|共有.{0,24}在庫連動の外|13 ?桁.{0,16}(だけ|のみ|必須)|同一JAN価格不一致' docs -g '!**/archive/**' -g '!**/research/**'`。各hitを節で判定し、新規発番・選択・出力の現行指示としての旧前提は0件。時点を明示した図（current-system.md・schema v12のER図）・履歴・実測・旧版停止条件・merge済みpacket/D本文とこの計画の旧契約の引用は区別する。 `rg -n 'Superseded in part by: D-188|^## D-188' docs/decision-log.md` でScope記載の旧Dから置換先へたどれる。
- AC3　`rg -n 'D-188|店内コード|00000' docs/{initial-load-runbook.md,ACCEPTANCE_SCENARIO.md,backlog.md,Plans.md}`。J2/J4・最終表からの再集計・(d)/(f)と第2部が同じ販売番号を指す。backlogは実装順・code・probeを持ち、関門21は設計済み/runtime待ち、20の順序は同じ。
- AC4　`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-08-instore-code-design.md` がともにexit 0、ERROR 0。WARNは件数と内容を確認する。
- AC5　`git diff --exit-code 1c799560 -- . ':(exclude)docs/**'` は出力なし・exit 0。 `git status --short` とAC1で、起票時は当packetだけ、設計完了時もScope外の変更がない。

## Design Readiness

設計の入力はScopeの正本表の各節、30 BIZ-01-D1・D6–11、23 SPEC-Z4A-D5、31 §12.4、33 §16.3–6、ADR SPEC-STK-CNT-D4・D7・D8、D-028・117・118・122・140・141・148・165・166・180・182・187。今回の成果物は本計画、固定後に同じPRでD-188・各層の契約・runbook・受入・backlogへ移す。合成例だけをrepoに置き、店の番号・取引・資料・機器の出力は店側で扱う。

**外部の前提と完了条件**

- JAN-8のCV17入力は未確認。②のContract Probeで、2026-11-24にレジへ直に登録した8桁PLUが残っていれば、スキャニングPLU一覧をCV17から書き出してコード列の先頭ゼロ・桁・詰め・区切りを確認。残っていなければ予行環境で合成のJAN-8を登録して一覧を書き出す。観測した形式の合成行をCV17へ再入力し、紙で呼出し、翌締めのZ004占有照合で同じ枠を認識することまで試す。Z004の `EEEEEE` をTSVへ転記する根拠にはしない。未確認なら8桁を要修正として明示し、②の完了にはしない。
- 先頭 `24` はTD-1163で決まり、Coordinatorの集計では在庫管理のシートの外の番号にこの先頭は使われていない。店の機種は `project-memory.md` のRegister familyにあるCASIO SR-S4000。Coordinatorが2026-12-08に確認した同機種の取扱説明書（repo外）では、JAN-8/13・EAN-8/13・UPC-AのPLUタイプとUPC-Eを扱う（p.41）。未登録のバーコードはその場で登録して売上にでき（p.42）、同じコードの二重登録はE104で拒まれる（p.143）。価格・重量を埋め込む型（NON-PLU）、先頭20〜29の特別扱い、レジによる検査数字の検証について記載はない。
  `24` で始まる店内コードで通常のスキャニングPLUを呼び出せることは説明書からの推定。紙を読めただけでは該当商品の呼出しを確認できない（TD-1104/1105/1153）。流れ2の予行を含む初回のPLU書込み(f)で、発行した紙を会計なしで照会し、登録した品名と値段がともに一致したときにD-187 (3)を閉じる。未登録表示・不一致は確定前にrunbookの回復へ。専用の訪店を足さない。
- ラベル寸法と出力先は未決。②で下記のowner回答を受け、実寸の単品/一括の紙・ラベルで余白、欠け、改ページ、読取りを確かめる。合成fixtureはレジの受理・用紙の適合の証拠に数えない。

**採らない案**　8桁の自店発番では既存JANとの衝突を解決できない。番号に仲間を出さない店全体の連番は、ownerが番号の形から仲間と発番時の部門を読めることを選んだため採らない（TD-1163）。キーの再採番は全FK・紙・履歴を巻き込む。共有元JAN用の余分なPLU行と先頭商品への売上は品別の数量・値段を保証できない。旧コード温存/変換、返品記録への読取番号の追加入力、JAN無しの部門キー販売への誘導、previewのたびの自動採番、ラベル専用機への依存は採らない。それぞれ旧行での停止、明細の既存回答、同一番号の表とラベル、番号入りCSV、店の用紙で足りる。

### owner への問い

- ラベル用紙の幅・高さ、余白、列/段の数（ロールなら1片の寸法）と、印刷画面から実寸で出す形が店の機器で使えるか。案はWindowsの印刷ダイアログ1つで表とラベルを出すこと。単品・一括が同じ操作で済む。印刷経路が合わない場合の次案は実寸PDF。画像出力や専用機を前提にしない。
- 11月24日に直に登録した8桁PLUは今も残っているか。あればその一覧を最初のprobeに使う案を推す。書式調査のためにレジの登録を変更せずに済む。
- 同じ締めに共有元JANで複数品を売り、Z004の1枠の数量・金額に混ざった場合、店では内訳が分かるか。内訳不明時は当該Z004の確定を保留して固有番号の紙を案内する案を推す。1品を選ばせると別品の在庫に付くため。実際に混在し、店が内訳を特定できる場合は品別数量・金額の分割入力を別案としてowner判断に戻す。売上と返品が相殺され0/0になった行もZ004だけでは復元できない。
- 商品を登録するとき、店内コードに印字する部門の2桁には、どの番号を使いましょうか。今の部門マスタにはレジの部門番号を入れる欄がなく、部門の頭文字と連番を使う旧コードは廃止します（TD-1161）。案Aは、旧コード用の欄に代えて、レジの部門番号（01〜99）を任意で登録できるようにします。空欄でも `00` を印字して発番を続けます。案Bは、欄を増やさずアプリの部門ID（`departments.id`）を2桁で印字しますが、店で見慣れた番号とは限らず、100以上のIDは収まりません。Coordinatorは、店の人がレジの部門キーと同じ番号を紙で読める案Aを推します。

## Contract Ledger

後続test欄は現行の期待値を確認できる入口。旧動作を固定しているtestは不変条件を新設計に移してから差し替える。文書・実機で判定する契約も、対応する合成試験と区別した。

| 契約・根拠 | 正本の節 | 後続の検証・既存testから引き継ぐ点 |
|---|---|---|
| 1 導入前、必要な商品にだけ付与（TD-881・1106） | D-188、Plans 関門21、30 §4.2 | ④ 通常/共有/JAN無しの合成往復。test_l3_fixtures_req401_req104_generated_files_parse_back |
| 2 部門発番の全廃（TD-1161） | 20 §2.3、30 D6/D11、22 | ① test_create_product_req101_custom_code_after_csv_import → CSV取込後も台帳に従い仲間ごとの次の枝番、旧形式を受けない |
| 3 商品ごとに1つ、品名で識別、元JANでまとめる（TD-1157・555、Q-083） | 30 §4.2、50 §50.6、67 帳票 | ①② ProductTable.test.tsx、群に追加後も既存キーと履歴保持、画面と紙の並び一致 |
| 4 共有元JANだけ選択（TD-1154） | ADR D4、32 §15.3–4、55 UI-07 | ③ test_parse_and_validate_req401_multiple_jan_hits・test_commit_req401_shared_jan_row_records_sale_only → 未回答拒否・選択商品の売上と連動 |
| 5 返品は明細ごと、当日の締め（TD-1155、D-182） | 31 §12.4、63 D23/D25、32 | ③ test_create_return_req202_register_processed_shared_jan_moves_stock → 保存と締めの合計が1回、test_commit_csv_import_req401_jan8_negative_row_restores_stock |
| 6 JAN-8出力、J4（TD-1156） | 25 §12、33 §16、23 §13.3.1、runbook J4 | ② test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan・test_parse_plu_register_snapshot_req907_normalizes_only_register_padding → 詰めの往復と不正形 |
| 7 表からラベルへ移行可（TD-1159、Q-084） | D-028への追記、67 帳票、runbook (f) | ② 同一商品の表とタグの読取値一致、紙で確認 |
| 8 単品・一括出力（TD-1160） | 41 CMD-08、50・67 | ② PluExportPage.test.tsxに到達・選択・印刷取消/再印刷、品と枚数の一致 |
| 9 別訪店なし、初回書込みで名前・値段（TD-1153） | D-187 (3)、runbook (f)、受入第2部 | ④ 予行/初回の照会、合成のtest_seed_req402_supports_plu_export_three_bucket_demoだけでは閉じない |
| 10 今回だけの独立review（TD-1158） | D-188の出所・DEV_WORKFLOW Review Rules | 固定前の独立2本。担当はTD-1158で指定、座組表は変更しない。runtimeのtest対象外 |
| 11 案・13桁の衝突を両向きに検査（TD-884） | master §1・2、30 D6/D10、33 §16 | ① test_preview_import_req104_keeps_accepted_code_forms・test_create_product_req101_jan_in_use_by_product_code_only → external・同一CSV・廃番・上書き競合 |
| 12 案・キー固定、レジ番号1本、先登録品へ追加 | 20 §2.3、30・33・31・32、42 | ①②③ test_create_product_req101_shared_jan_custom_code_rolls_back_on_late_failure・test_confirm_plu_export_saved_req907_clears_only_rows_with_unchanged_content → 全FK維持・旧準備の拒否 |
| 13 owner の決定（TD-1163）・先頭 `24`、発番時の部門表示、仲間＋枝番で一意 | 30 D6、50 §50.6、67 | ① test_generate_custom_code_req101_counts_codes_in_other_departments → 別部門間でも仲間＋枝番が重複しない。後から加えた品だけが次の枝番になり、仲間の追加・部門の付け替えで既発行番号は変わらず、同じ元JANの品が並ぶ。コードの参照箇所で番号から部門・仲間を読まないことを確認。枝番・仲間番号それぞれの最後は発行でき、次の要求は画面に原因と対処を示して停止 |
| 制約・予約・失敗/復元後の再使用防止 | master §1、22・71 §71.7 | ① test_generate_custom_code_req101_requires_borrowed_transaction → 同時予約・遅い失敗・復元後の紙の番号を再使用しない |
| CSVの再現性・通常品のJAN消失防止 | 26 §18、30 D10、60 D18 | ① test_commit_import_req104_revalidates_code_shape_before_tx、行並替え/再preview/再取込、8桁上書き・元JANなしの対照 |
| SDのfile別回答、取消・再試行 | 37 §37.10、45 §45.6c、24 §14.11、32 §15.9 | ③ test_bulk_req401_z004_moves_stock_and_recheck・test_void_sale_records_req401_by_import・test_commit_req401_rejects_when_original_jan_now_matches_other_product |
| 棚卸しの明示選択・履歴の検索 | 20 §2.11、35 §20.4、73 D2、65 | ③④ test_find_stocktake_item_by_code_req205_same_jan_returns_lowest_item_id → 候補選択/取消、test_list_inventory_records_req206_filter_and_count_same_population |
| 旧DBと控えの停止・回復 | 22 §16・新migration、68・71 §71.7 | ① test_migration_req903_vb_stops_on_rows_in_each_table_without_changes・test_restore_backup_req901_runs_migration・test_restore_backup_req907_carries_plu_record_set_from_current_db |
| PLUの枠・確定、群診断の置換 | 33 §16、36 §21、75、ADR D8/D10 | ②③ test_prepare_plu_export_req907_adopts_min_external_before_free・test_run_integrity_check_req904_lists_shared_jan_conflicts・test_update_product_req102_start_stock_link_requires_recount |
| 初期投入の再集計と受入 | runbook手順2・98行・(d)、D-180、第2部 | ④ 13桁共有群を8桁へ訂正しても分類は共有のまま。元JAN群の数と異なる出力番号の数を別に算出。test_l3_fixtures_req401_sd_bulk_inputs_read_back |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 正本とD-188 | 旧契約が生きる | rg照合 | AC1・AC2 旧前提と置換先 | 先頭割当・群非連動・13桁限定が現役の操作を指す |
| 普通の一日 | 売れても別品に付く | reviewの固定の問い1 | 単独/共有/JAN無しの登録→紙→売上・返品→当日締め→翌日照合 | 品別キー・単位・在庫の反映元、再試行のどれかを追えない |
| 登録と生成 | 実装しても到達できない | reviewの固定の問い2 | CMD・生成型・既存画面から単品/複数を印刷 | Rust登録・生成bindings・呼出し側・trace・到達testの担当が欠ける |
| 外部形式・機器 | 未確認の詰めや紙寸法を固定する | reviewの固定の問い3 | JAN-8往復・初回の紙照会 | Z004の詰めだけでCV17入力を決める、PC画面で紙の代用をする |
| データと根拠 | 旧行を消す、実値・原文を公開する | reviewの固定の問い4・5 | 旧控えの失敗時回復・TDと案の区別 | 復元先失敗で元DBに戻れない、実値をfixtureにする、案を決定済みと書く |
| 初期投入・受入 | 同じCSVで別品、訂正後の見込みが旧件数 | 文書の検査 | AC3 J2/J4・手順2・(d)/(f) | 行を並べ替えるとキーが変わる、共有のまま13→8に直すと再集計を通らない |
| 設計だけの変更 | code混入・packet不備 | 文書の検査 | AC4・AC5 | いずれか非ゼロ、Scope外の差分がある |
| runtimeへの試験引渡し | 正常系だけ通る | backlogの文書検査 | ①–④の状態遷移・negative・mutation | Ledger 13の別部門・仲間への追加・部門変更・両上限の合成試験または部門参照元の確認が欠ける。①13桁の衝突照合を外す、②8桁の枠正規化を外す、③先頭自動選択/返品の二重反映に戻す、④取消後の再選択を省く、の各変更で落ちる試験を特定できない |
