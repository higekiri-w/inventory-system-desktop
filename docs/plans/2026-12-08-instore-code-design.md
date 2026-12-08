# 関門21　JANで見分けられない商品とJANの無い商品の店内コード設計

## Workflow State

- Risk: R3
- Plan Commit: 1d6106a85ac8cccf9fc0e78015ecb26a0a39e8b8
- Amendments: none

## Risk

Risk: R3

この発注は計画書のみ。計画の独立review・固定後、別発注で同じPRの設計正本を直す。後続が実装するDB、PLU TSV、Z004、Tauri commandの入出力、商品登録・一括取込み・棚卸しの画面遷移を決めるため、設計もR3とする。

移行案はv19の後に追加する非破壊のmigration。旧部門コードの商品があれば開く前に止める（22 §16・§19、v9・v10の起点検査）。TD-1161は変換を用意しない根拠であり、既存行を消してよいという判断ではない。旧行の変換・削除、従来の復元・退避の打切りを伴う案はR4。今回決めるのは設計の変更先まで。後続①のうち restore・backup の処理と案内文、復元後の発番待ちは R4 見込み（DEV_WORKFLOW の Risk Tiers、PR #315 の Risk）。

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

owner の決定と事実は Ledger に TD ごとに示す。2026-12-08 の TD-1163 は先頭 `24` と発番時の部門表示、TD-1165 は部門1〜20とレジの部門キーの並びの確認。21（ノンリンク）もアプリの部門IDを使う。別欄に店内コードを持ち商品キーを保つこと、部門変更後も紙の番号を保つことは Coordinator 案。紙の部門2桁と現在の所属が違う品が生じる。返品の明細別判定は D-182、同日の締めは TD-1155 の問いに対する Coordinator の訂正による。

1. **商品・発番**。元JANは任意・非一意の `products.jan_code`。新欄 `products.instore_code TEXT NULL` は値があるときだけ一意とし、DBのCHECKで先頭 `24`・ASCII数字ちょうど13桁を求める。形は `24` ＋ 発番時の部門2桁 ＋ 仲間5桁 ＋ 枝番3桁 ＋ EAN-13の検査数字1桁。BIZは既存のJAN検査数字検証を共用する。部門は `departments.id` をゼロ埋めする（`01`〜`21`）。番号から部門を引かない。仲間・枝番の桁を読むのは採番表が持込み・回復した番号を照合し次の値へ繰り上げるときだけ。群の表示・検索・所属判定には使わない。所属部門は必ず `products.department_id` から引き、部門を付け替えても発行済みの店内コードはそのまま使う。
   表示と選択は現在の元JANでまとめ、元JANの無い品は1品で一つの仲間とする。通常品のキーは元JAN、JAN無しと新規の共有群の行は店内コードをキーにする。後から仲間を追加するときは既存品を品名で示し、別商品として追加する確認後、同じ書込みトランザクションで既存品にも未割当分のみ振る。保存済みキー・元JAN・既存の連動設定・FKは維持する。発行済みの番号は仲間が増えても振り直さない。
   **元JANの訂正（Coordinator 案、Ready で owner に示す）**。訂正は品の元JANと候補集合を変える。発行済み番号・紙・商品キーは保つ。例（合成）として、元JAN X の赤を Y に訂正すると、一覧・紙では赤は Y の青と並ぶ。赤は X で発行した番号、青は Y で発行した番号のまま。次に Y の緑を足すときは現在の Y の行のうち最小の仲間番号で次の枝番を振る。割当済みの行がなければ新しい仲間番号を予約する。
2. **衝突と再使用**。Coordinator 案では採番表を在庫DB内に置く（D-176 Alternatives の二重書込み・移送漏れを避ける）。仲間ができたときに店で一つの順に仲間番号（`00001`〜`99999`）を一度だけ振る。採番表に元JANと仲間番号の対応（元JAN無しは品ごと、訂正後の仲間の選び方は契約1）、店で次に振る仲間番号、仲間ごとに次に振る枝番（`001`〜`999`）を持つ。新しい品にはその仲間の次の枝番を振る。採番表は仲間番号と枝番の組を一意に予約する。同じ仲間でも品ごとに発番時の部門2桁が違ってよく、部門を変えて同じ組を使うことはできない。
   画面は初回登録前に `idempotency_key` を用意し、応答を失った再送でも同じ鍵を渡す。書込みロック下で再送キー・要求の fingerprint・結果、発行先の不変キーと予約、商品・初期在庫・群・PLU未反映を1トランザクションで確定する。既存の再送方式（21:531 の `find_by_idempotency_key`、`db/schema_v2.rs:144`）に従い、同じ要求なら保存済みの商品と番号を返し、同じ鍵で内容が違えば拒む。失敗は一括で戻し、確定前は印刷しない。廃番後も予約を残す。
   新規・CSV・上書きとも元JAN・不変キー・割当済み番号（廃番を含む）、CSV全行の元JANとキー、既知の全占有枠（externalを含む）を正規化し、店内コードの13桁全体を両方向に照合する。本人のキー＝店内コード、仲間の元JAN＝最初の品の元JANキーは正当。元JAN同士の一致だけで拒まない。TD-884の外部番号も元JANとして先に全件を照合する。新発番が占有に当たれば次へ、持込みの番号や後着JANが他品の店内番号と衝突すれば行・相手・欄を示して停止。入力違いは元資料を確かめ訂正して再検査する。実際の番号の重複なら割当を動かさず開発の担当（owner）へ連絡する。番号の由来を先頭だけで判定しない。新しい枝番が必要でその仲間の `999` を使用済み、または新しい仲間が必要で `99999` を使用済みなら、発番を止める。折り返しも欠番の再使用もしない。その画面に該当する原因と対処を示す。文案「店内コードを発行できません。［この元JANの枝番を使い切りました／店の仲間番号を使い切りました］。登録済みの品なら、その品を選んでください。新しい品なら、開発の担当（owner）に、発番範囲を使い切ったことを連絡してください」。
3. **初期投入**。CSVに文字列の任意列「店内コード」を持たせる。予行と本番で使う同じ番号入りCSVを一度作る。新規準備操作で対象全行・レジ占有を先読みし、必要行だけ番号を割り当てた写しを保存する（元資料を上書きしない）。外部番号は対象外行の分も候補から除く。確定用previewは読取りだけ。番号のない要採番行を黙って通さず準備操作へ案内する。同じ元fileの再準備は内容hashと元行で同じ予約を返し、店内コード列をExcelの元表へ文字列で戻す。訂正・並べ替え・CSV再作成でも番号を保ち、新しい要採番行だけ準備する。以後はその写しを使い、行順・品名を同一商品の鍵にしない。確定・再取込みは不変キーと既存の割当で照合し、既存キーは上書き候補として比較・明示選択、既発行番号の別商品への付替えを拒む。採番元の異なる予行用DBと本番への初回投入には番号入りCSVだけを渡す。受入側で元JAN・発行先キー・13桁と仲間・枝番の組を採番表に照合し、全行・占有を再検査する。同じ予約は維持し、訂正済みの元JANに複数の仲間番号があっても受け入れる。番号・組と発行先キーの割当が食い違う場合は行を示して停止する。確定時に商品と予約を同時に保存し、次の仲間番号・各仲間の次の枝番をそれぞれ受入済みの最大値より先に進める。別PCで次の色を足すときも契約1の最小の仲間番号を使う。新規の単独JAN-8/13はキー＝元JAN。上書きで列省略なら割当を維持。D10 F2は通常品の8/13桁キーで元JAN空を拒否し、割当を確認できる元JAN無し品だけ通す。指数表記・元JANの検査数字・単位変更の拒否は残す。
4. **レジ番号・PLU**。出力番号は `instore_code ?? jan_code`。販売番号は全桁ゼロ以外のASCII数字8/13桁で検査数字が合うもの。初期提案・書出し・印刷で共用し、既存の不正値は要修正にする。8桁も13桁も埋めずにそのまま書き出す（TD-1172）。商品キーの暗黙の代用なし。差分・全件とも対象の各商品にその番号の1行・1枠。owner の決定（TD-1168 (2)）。色の売価・税率がそろう群は元JANの代表行も1行書き続ける（D-028）。箱で売れた分は取込みで色を選ぶ。どちらかが違う群は個別番号だけを書き、レジの元JAN登録を消す手順を品名・元JANとともに案内する（D-117 (1)）。色別行が照会で一致し、元JANもレジで未登録と確認できた群だけ反映済みにする。消せない・照会できない群は未反映のまま、該当品と原因を示してownerへ案内する。対象・連動・未反映は個別。フォームとCSV新規のPLU対象の初期提案は有効な販売番号（JAN-8を含む）から行い、明示設定を優先し、上書きで対象欄が空なら既存値を保つ。元JAN→店内番号に変われば対象の旧準備行を確定できず、当該品を未反映にする。旧枠は自動解放しない。同じ販売番号の管理枠→同番号の最小external→最小free、空きなしはその品を要修正。新たに生成する番号で既存externalを横取りしない。初回は番号入りCSVを準備する前にSDを読み、商品登録前の日のZ004も売上取込と独立に占有照合へ使う。
   **復元・Guarantee range（Coordinator 案）**。同じPCでは 71 §71.7 手順6a で復元直前の採番表（廃番・予約・次の値を含む）を引き継ぐ。復元先の予約を取り落とす古い表は採用せず、新PCと同じ回復条件を使う。6aと新PCの回復直後に同じ割当検査を通す。同じ不変キーで割当が空なら戻し、一致なら保つ。売上・棚卸し・PLU・印刷には照合できた番号だけを渡す。商品欠落・割当不一致なら予約を保ち、各入口で対象の品名（商品欠落時は記録にあるキー）・番号・原因と復元画面への導線を示す。6a の書込み失敗は手順8へ戻す。PLU の占有・待つ印は D-176 に従う。
   **owner の決定（TD-1170 (2)・TD-1173）**。新PC（71 §71.13）と直前の表を回収できない復元では、控えの採番表から再開する。発番とPLUはD-176 (2)の同じ印で待つ。最初のSDで精算回数を覚え、それより後の締めで全枠の照合が通れば、レジに書いた番号を予約に戻す。再開時に各仲間の次の枝番を100、店の次の仲間番号を1,000進める。繰上げと待ちの解除は同じ確定で一度だけ行い、範囲を使い切れば契約2に従う。幅はBIZの定数 `RESTORE_BRANCH_SKIP` と `RESTORE_GROUP_SKIP` の値だけで調整する。案内文案「戻した控えは［控えの作成日時］のものです。それより後に登録した商品のラベルを剥がし、登録を戻してから刷り直してください」。
5. **Z004・返品**。parserは物理行・符号付き数量・金額・正規化番号を保持する。BIZは店内番号の一致→元JANの候補全件（設計済みD-122の旧JANは両方0件のときだけ）の順。キーが元JANと同じ最初の商品を優先しない。owner の決定（TD-1170 (1)）。数量・金額とも0なら回答を求めず無取引として除く。ただし共有元JANの群に、その精算日と同じ返品日の有効な戻り明細（`register_processed=true`）があれば、相殺の疑いとしてその行だけ一覧に残す。0/0は売上・movementを作らない。数量・金額の少なくとも一方が非ゼロなら、単独は自動、0件は既存の行エラー。共有行はpreviewに元JAN、行番号、数量・金額、候補のキー・品名・店内番号を返す。owner の決定（TD-1168 (1)）。行の全量を帰属できる1品、または「この行は決められない」を回答する。混在・内訳不明なら後者とし、既存の `csv_import_errors` に元行と理由を残す（「一部を取り込みました」）。その行の売上・movementを作らず、ほかの行は確定する。生の単位と候補集合はtokenのcacheに保つ。選択・選び直し・破棄はDBに書かない。確定時はtoken、行、0/0の返品条件、重複/余剰/欠落回答、選択キーと現候補集合をTX内で再検査し、変化時は再preview。1品を選んだ行だけその品の単位で換算し上限・連動を判定。売上は選んだキー、movementは連動品だけ。確定後の訂正は取込IDの取消→再取込みで再選択する。精算の重複拒否・時系列・再計算は維持する。
6. **SDと当日の締め**。SD読取りで対象Z004の未解決行を同じ選択画面へ集める。scan token・fileの識別（hash）・物理行を組にし、同じ行番号の別fileへの回答流用を拒む。回答が必要な共有行には1品か「この行は決められない」を回答し、個別と同じ32の規則で該当行だけ行エラーにする。日報・同一Z004のほかの行・ほかのZ004・EJは続ける（37 §37.10 BIZ-08-D7）。対象の増減・候補の変化は再読取りへ戻す。日報→対象Z004→EJの順、fileごとの原本の写し→確定、先に成功した項目の結果と重複防止を維持する。返品は31 §12.4の明細ごとの回答を使う。読んだ連動品は返品保存時のmovementなし。当日の締めで品に帰属できた負の行だけ戻し、共有の0/0・混在も契約5と同じ判定に通す。未読行・Z004で動かない非連動品は従来どおり保存で動かす。交換の片側だけ読んだ場合も行別。読んだ番号をboolから推測しない。
7. **棚卸し・帳票**。棚卸しID内で固有の店内番号/単独JANならその明細、共有元JANなら同群の候補から品名で明示選択して数量欄へ進む。未選択・取消で計数なし。候補クリック・品名検索1件・直リンク `search.product` はすべて指定済みキーの完全一致で同じ棚卸し内の明細へ進む。画面と紙では同じ元JANの仲間を並べ、品名・人が読める店内番号・バーコードで区別する。元JAN無しは独立した品。紙の表と商品タグ用ラベルは同じ番号を使う。単品と選択した複数品を既存画面から印刷プレビューへ送り、契約4で割当を照合できた有効な店内コードのある品だけ刷る。除く品は品名と理由を示し、全部除けば印刷に進まない。再印刷で採番しない。

### 設計を固定した後の変更先

パスは `docs/` 基準。番号だけで参照する機能設計は `function-design/` 内の次のファイル。各行は改訂する節と差分を表す。

| 正本 | 節・入れ替える契約 |
|---|---|
| decision-log.md | D-188を予約。Decisionは契約1〜7とLedger、Whyは品別在庫・既存履歴と同日締め、Alternativesは下記、Guarantee rangeは一意または選択済み連動品（当日内の相殺と31 §12.4・D-148の保存後の連動/JAN変更を除く）、新PC等でレジに未登録の古いラベルと再発番が重なりうるのは、最後の控えの後に同じ仲間で100を超える枝番、または店で1,000を超える仲間番号を振った場合だけ。導入日の大量発番は番号入りCSVを入れ直せば同じ番号に戻る、Compatibilityは移行停止と履歴保持、出所はTD-1168・TD-1170〜1173の決定と観測・TD-1163とTD-1165の範囲・Coordinator案を区別、RevisitはCV17・初回紙読取り・集約行・採番回復。D-028（集約・貼付け）、D-106（部門発番）、D-117（枠の鍵）、D-118（D4）、D-140（F2）、D-141（登録）、D-148（返品判定）、D-165（方向の具体化）、D-166（候補1・F2・PLU）、D-176（6aの採番表引継ぎ）、D-180（第2部の保証）、D-187（(3)の検証時点）に `Superseded in part by: D-188` と対象だけ追記。D-122の別名は別機能。既決本文は保存。 |
| adr/2026-10-16-stocktake-count-placement.md | SPEC-STK-CNT-D4の先頭割当と群全体の連動禁止、D10・D12の旧違反診断を置換。D7の取消・D8の再計数・精算順は継承。 |
| db-design/master-tables.md | §1/1a/2。instore_codeの列・制約、在庫DB内の採番表・再送キーと結果、仲間＋枝番の一意性と13桁全体の双方向の衝突検査、元JAN群と別名、5パターンを更新。旧 `code_prefix`・`next_seq` の利用を廃止（TD-1161）。部門2桁は `departments.id`（1〜20のみレジの部門キーに対応、21はノンリンク）で、部門に欄を足さない。 |
| DB_DESIGN.md | テーブル一覧のproducts・departmentsと詳細への対応。採番表・控え・復元後の割当の関係は master §1 と71 §71.7へ。 |
| function-design/20-io-product-repo.md | §2.3・2.11、IO-01-D5。キー検索と販売番号・元JANの候補検索を分ける。部門別採番APIを除き、検索・件数・ページングの母集団をそろえる。 |
| function-design/22-mnt-migration.md | §16・18・19・25・28に続く新migration。既存キー・FK・行を保つ列と一意索引を追加し、採番表と再送キー・結果の表を新設。旧発番列は利用・公開を止め、既存行を書き換えて列値を消す移行はしない。旧形式の判定と停止文は下記。 |
| function-design/26-io-product-csv-importer.md | §18.2–3。任意列と空・欠落を区別する文字列読取り、BOM/CP932、採番済みCSV往復。 |
| function-design/30-biz-product-service.md | §4.2–4.4、4.8–4.9、BIZ-01-D6・D10を割当・CSV契約へ置換。元JAN訂正後の次の枝番、販売番号の非ゼロ検査。D11の旧確認再送と既存群の一括非連動化を廃す。D8の単位・再計数、D9の別名の境界を明示。 |
| function-design/25-io-plu-formatter.md | §12.2–4。CV17のスキャニングコード列と検査数字。8/13桁とも番号をそのまま出す（TD-1172）。11列・文字コード・行hashの対象を保つ。 |
| function-design/33-biz-plu-export-service.md | §16.2–8。販売番号ごとの対象、占有・採用・予約・要修正・確定の再照合。色別行と、売価・税率一致時の元JAN代表行を別々に再照合する。売価・税率が違う群の確定は契約4の色別行一致と元JAN未登録の両方を要する。復元後の割当不一致は準備・確定の対象から外す。 |
| db-design/plu-tables.md | §25のscanning_code、external・管理枠の一意範囲と復元後の照合。 |
| function-design/23-io-z004-parser.md | §13.2・13.3.1・13.4–5。売上の正規化と占有snapshotの番号を区別。後者も既知のJAN-8詰めを解く。全ゼロの既知の空枠表現と未知の占有を区別し、後者を空きにしない。 |
| function-design/24-io-csv-import-repo.md | §14.2・14.10–12。解決後のキー・元行、当時のstock_linked、取消はimport ID。「この行は決められない」は確定時に行エラーとして保存し、売上・movementを作らない。 |
| db-design/pos-tables.md | sale_recordsと§12の照合手順・複数候補・確定時の写しを改訂。 |
| function-design/32-biz-csv-import-service.md | §15.2–5・15.9。共有0/0の除外と同日の返品による行エラー（回答不要）、ほかの共有行の回答、復元後に割当が食い違う番号の行エラー、選択後の換算・決められない行の部分取込み、確定TX・取消・再試行。 |
| function-design/37-biz-daily-report-import-service.md | §37.9–10。個別と同じ1品／決められないの回答。部分取込み後も日報・ほかのZ004・EJを処理する。途中失敗はBIZ-08-D7。 |
| function-design/55-ui-csv-import.md | §55.0・55.2–3、UI-07-D17。単独・SDの選択、決められない行・相殺の疑い・復元後の割当不一致の一覧、戻る・再読取り・確定・取消。 |
| function-design/31-biz-inventory-service.md | §12.4と入出庫履歴検索。選んだ品とregister_processedで反映元を決め、履歴は販売番号でも探せる。 |
| db-design/transaction-tables.md | return_items.register_processedの理由・例から共有群の例外を除く。 |
| db-design/tracking-system-tables.md | inventory_movementsの返品・Z004例を31 §12.4へ合わせる。 |
| function-design/63-ui-return-exchange.md | UI-03-D23・D25。紙・ラベルか箱の番号をレジで読んだかを明細ごとに聞き、保存時か当日の締めかを品に合わせて示す。 |
| function-design/35-biz-stocktake-service.md | §20.4・20.9。候補解決と計数保存を分け、契約4の割当不一致を計数に渡さない。 |
| function-design/73-ui-stocktake.md | UI-10-D2・D11・D12、§73.5・73.8。バーコードの選択と指定済みキーの3入口（契約7）、取消・キーボード復帰。 |
| function-design/36-biz-integrity-check.md | §21のshared_jan_conflictsを廃し、要割当の欠落・番号衝突を名指す。正しい共有群を違反にしない。自動付替えなし。 |
| function-design/75-ui-integrity-check.md | UI-13の共有群の違反一覧・直し方を新しい診断に替える。 |
| function-design/40-cmd-product.md | CMD-01。create_productの群追加確認と商品キー決定前の再送キー（契約2）、get_product/search_productsの元JAN・店内番号、list_departmentsの旧発番欄の廃止、§5.4に未掲載のpreview_import/commit_importの節を設け、店内コード列を定義。新設prepare_instore_code_csvは準備するCSVの写しを返す。 |
| function-design/41-cmd-pos.md | §17.5・17.6。parse_and_validate_csvに未選択行、commit_csv_importにtoken＋1品／決められないの行別回答。prepare_plu_export/list_plu_dirty/confirm_plu_export_savedの色別行と条件付き元JAN代表行の区別・元JAN未登録の確認を含む群別の確定結果、復元後の共通の待ちと番号別の割当不一致を返す。印刷用get_instore_barcodes(product_codes)は割当照合済みの品名・元JAN・店内番号と印刷対象外の品・理由を返す読取り。 |
| function-design/42-cmd-sales-stocktake.md | CMD-10 find_stocktake_itemの単一/複数/なしの結果、指定済みキーの全入口で完全一致。run_integrity_checkの診断型。 |
| function-design/45-cmd-daily-report-import.md | §45.6a・c。scan_register_sdの未解決行、commit_register_sd_bulk_importのfile別・行別の1品／決められないの回答を同じscan tokenに結ぶ。 |
| function-design/50-ui-product-list.md | §50.2・50.5–6。訂正後の現在の元JANによるグループ表示と品名・販売番号、1商品/複数選択から印刷する導線。 |
| function-design/51-ui-product-form.md | UI-01b-D5・D17・D18・D26。旧ダイアログ・部門拒否を撤去し、同品の重複と別品の追加を選び分ける。先登録品も再取得。発番待ちは契約4の次の締めを案内。 |
| function-design/58-ui-stock-inquiry.md | 商品・在庫少の検索/選択を店内番号でも動かす。明細へのリンクは不変キー。 |
| function-design/60-ui-product-import.md | UI-01c-D6・D7・D16–18、§60.3–6。準備済みCSV、行別の衝突、上書き・再preview・確定。新規発番を要する準備の待ちは契約4と同じ。 |
| function-design/65-inventory-record-traceability.md | 一覧の明細JOINの検索対象に店内番号。売上・計数の当時のキーを保持。 |
| function-design/67-ui-plu-export.md | UI-08-D3・D7・D8、§67.8.1・67.9。販売番号別の準備/保存済み行・要修正、元JAN代表行を出す条件、削除と未登録の照会、群ごとの未反映・ownerへの案内。発番とPLUに共通の待ちは次の締め、割当不一致は復元画面を案内。新節に表/ラベル出力。旧ブラウザ保存形式は再準備へ誘導し、新しい未反映を消さない。 |
| function-design/68-ui-backup-restore.md | 復元の失敗時の案内に旧版起因の停止と復旧先。新PC等では戻した控えの日時とラベルの刷り直しを契約4の文で案内。 |
| function-design/71-mnt-backup.md | §71.7 手順6a・8、§71.9・71.12・71.13。控えの日時、6aと回復直後の割当検査、次の締めでの予約回復・繰上げと発番再開（契約4）、書込み失敗と旧版起点検査での元DB復帰。 |
| SCREEN_DESIGN.md | 登録・表示列、独自コードの認知負荷（341、396–400行）。品名・元JANのまとまり・販売番号、選択・帳票への導線を示す。 |
| ARCHITECTURE.md | UI-01b・BIZ-01等の責務表。BIZで番号と取込みを判断。 |
| FUNCTION_DESIGN.md | 冒頭のD-118の要約と機能一覧。該当の新契約を引く。 |
| architecture/biz-task-specs.md | BIZ-01/02/03/04/07/08。部門発番・群非連動・先頭割当・無条件の元JAN集約を正本への参照に替える。 |
| architecture/io-task-specs.md | IO-01/02/03/04。番号検索、CSV列、売上と占有・出力の形式を区別する。 |
| architecture/ui-task-specs.md | UI-01b/c・07・08・10。部門による拒否を撤去し、選択と印刷の入口を同期。 |
| UI_TECH_STACK.md | D-052 C23・C26。群追加・取込後に既存品も再取得、非連動化用の条件を除く。 |
| function-design/53-ui-home.md:62・72-mnt-log-manager.md:67 | JAN無しを一律に対象外とする説明、共有JANだけで違反とする通知を置換。 |
| function-design/21-io-inventory-repo.md:327・44-cmd-inventory.md:497、61-ui-receiving.md:26,123・62-ui-manual-sale.md:26,123・64-ui-disposal.md:27,117・79-ui-stock-transfer.md:98 | 入庫・手動販売・廃棄・振替の候補と履歴検索の番号を20 §2.11とそろえる。 |
| UI_TECH_STACK.md:597–598・function-design/56-ui-daily-sales.md UI-09a-D18 | 表とラベルも既存の `window.print()` と印刷CSSを使い、日報と呼出し元を区別する。バーコードはEAN-13のバーを描画し、新しいruntime依存は予定しない。 |
| project-memory.md:44・design-system/reference/mockup-d-import-export.html:152,199 | 13桁の観測には時点を添え、現行の初期提案は25・33の有効な販売番号にそろえる。 |
| plu-export-and-real-csv-verification.md | PLU確認項目・検証用データのJAN無しの期待値（205行）。過去の実機観測は保持し、8桁のPLU出力はTD-1172を引く。 |
| ACCEPTANCE_SCENARIO.md | 第2部の「見る品」、順2–5・判定(3)。ふだん実際に売れた連動品で、固有番号または共有元JANの選択を通して当日の減少を確認。小数の数量の非対応・部門キー、送り・(h)の判定は保持。 |
| initial-load-runbook.md | J2/J4、流れ1手順2・4・5（67・97・116行）。採番前は元資料、準備後のキー・元JAN・店内コードの組は準備処理と読取り専用previewで検査する。流れ2手順4はpreviewの行別判定、手順6とこれを引く流れ3手順6は取込後の商品ごとの販売番号・連動設定とCSVの一致を確かめる。店内コード列を文字列で元表へ戻し、流れ2/3で訂正しても同じ番号入りCSVを使う。異なる割当で作り直した場合は予行の紙を使わない。98–99行の13→8桁訂正後は毎回、最終表で群の行数・元JAN数・対象品数・異なる出力番号数（売価・税率がそろう元JAN行も含む）・除外数を再集計し(d)へ。予行と導入の確認はDesign Readiness。(f)は8/13桁を一緒に照会する。売価・税率が違う群は色別行の一致と元JAN未登録を確認したときだけ(g)で確定。(h)は通常の枠照合。 |
| backlog.md | 38行のDATA-2と104行の店内コード項目を下記の順・Risk・code・試験・probeを持つruntime項目に置換。D-122は未実装の別件。 |
| Plans.md | 「導入の前の関門」21は設計済み・runtimeと初回実機確認待ち。20は21を含むUI変更後、その後の版で受入第1部→関門12→予行。 |
| function-design/90-traceability.md | REQ/spec参照の増減時のみ再生成しdriftを確認。手編集しない。 |

### 移行・wire・後続の実装順

起動と控えの再オープンの両方で、DDLの前に旧部門接頭辞＋ハイフン＋連番の商品キーを全部門・廃番込みで検出する（30 §4.3、商品CSV由来も対象）。停止文案「部門の旧コードを使う商品があるため、このDBを移行できません。元のDBと控えを保管してください。開発・試験用は22 §16の退避手順で空のDBから開始できます。元の記録を使う場合は対応する旧版で開いてください」。復元時は「選んだ控えの移行で停止しました」を付け、元DB復帰の成否を実際の結果で示す。復帰失敗を成功にしない。既存の数字キー・FK・確定済み売上/計数を再割当しない。割当のない旧い共有群は要割当として表示し、登録操作で確認して付与。migrationで連動をONにしない。

番号はJSON/CSVとも文字列。未割当の返却はnull。個別の行別回答は `{line_no, product_code}`（1品）または `{line_no, undecidable: true}`（この行は決められない）のいずれかを行ごとに配列に入れる。SDも同じ要素をscan token内のfile hash別に束ねる。数量・金額・候補をUIから確定値として受けない。単独・一括とも回答を要する非ゼロの共有行が無い従来入力は空回答と同義。商品を指定する既存URL・query keyはproduct_codeを運ぶ。印刷操作は既存の商品一覧/PLU画面に置き、新規routeは不要。

次をbacklogのruntime項目に引き渡す。パスの `db/`・`biz/`・`cmd/`・`io/`・`mnt/` は `src-tauri/src/`、`features/` は `src/` 以下。行は起票時の入口。①のrestore・backupの処理と文、復元後の発番待ちはR4見込み（#315）。①で分割するかは起票時に決める。ほかはR3見込み。設計→①→②・③→④の順で、②・③は①の同じ番号契約を使用する。

| 後続 | 型・JSON・関数・fixtureの変更先と試験 |
|---|---|
| ① 商品・CSV・移行 | `db/migration.rs:50`（現行v19は143行）、新しい版、`db/schema_v1.rs:16,30`は旧fixtureの基線。起動/復元は `mnt/restore.rs:489,619`、`mnt/backup.rs:574`。合成旧版を通常起動・復元の両方に通し旧行/途中失敗の前後を照合。 `biz/product_service.rs:166,221,405,472,1410,1554,1593,1919`、`biz/jan_code.rs:18`、`db/product_repo.rs:420,802,820,944`、`io/product_csv_importer.rs:55`。`biz/inventory_service/common.rs:38` の `compute_fingerprint`（現 `pub(super)`）を商品登録と既存の呼出し元が共用できるBIZ内へ移す。共有化を双方同時に確定。確定直後の応答喪失と再送で商品・初期在庫・割当が各1件。 `cmd/product_cmd.rs:20,76,90,248,274`、`cmd/mod.rs:195`、`features/products/ProductFormPage.tsx:155,284`・SharedJanCustomCodeDialog・product-form-request・import/useProductImportFlow.ts:117。旧C23と登録/CSV/整合性のmockを更新。正常seedと旧移行用fixtureを分ける。 |
| ② レジ・PLU・紙 | `biz/plu_export_service.rs:154,237,384,509,700,724,737`、`io/plu_formatter.rs:145,188`、`io/z004_parser.rs:238,294`、`db/plu_slot_repo.rs:97,123`、`db/product_repo.rs:847,903`。契約4の割当検査→同じ販売番号のprepare/confirm/翌日照合→印刷。 `cmd/plu_export_cmd.rs:84,122,162`、`features/plu-export/PluExportPage.tsx:105,317,660`、ProductTable・PriceRevisionTable。旧localStorageと新準備行の混在で未反映を落とさない。有効な8/13桁は同じ書出しに載せる。停止理由の案内は値で選び、表示文の接頭辞に依存しない。 |
| ③ Z004・SD・返品・棚卸し | `biz/csv_import_service/{mod.rs:43,parse.rs:218,commit.rs:56,rollback.rs:92}`、`db/sales_repo.rs:60,557`、`cmd/csv_import_cmd.rs:41,118`、`cmd/daily_report_import_cmd.rs:102,386`、`biz/daily_report_import_service/bulk.rs:29,214`。 `biz/inventory_service/returns.rs:191`・`cmd/return_cmd.rs:16`・ReturnExchangePage、`db/stocktake_repo.rs:529`・`biz/stocktake_service.rs:799`・`cmd/stocktake_cmd.rs:110`・StocktakePage.tsx:987、`biz/integrity_service.rs:136`・IntegrityCheckPage。単独/SDの画面とcache、棚卸しの読取り・候補クリック・品名1件・直リンクと取消、途中の候補変更・期限切れを試す。 |
| ④ 結合・初期投入 | `db/disposal_repo.rs:464`の履歴LIKE、`features/stock-inquiry/lib/filter-low-stock-list.ts:41`、`src/components/patterns/useProductAddSuggest.ts:90`の入庫・返品・手動販売・廃棄・振替、集計 `biz/sales_service.rs:250,388` の既存キーを通して確認。 `src-tauri/src/seed_demo.rs:220,329,552`、`db/test_support.rs:26`、`io/l3_fixtures.rs:98,115,138,652,980`、`tests/fixtures/z004/setup-products.sql`と同README、商品/取込のtest-fixtures・画面mock。合成の通常/共有/JAN無し/JAN-8→紙→売上・返品→翌日照合→取消、通常の失敗と再起動を試す。 |
| 各項目の生成義務 | commandを増減する項目自身が `src-tauri/src/lib.rs:342,356` の登録とSpecta生成、`src/lib/bindings.ts:1087,1536,1656,1691`（ImportRow、PluPreparedRow、ProductCreateRequest、ProductResponse等）、callerとmock・wire往復・不正入力・traceabilityを同期。 `src/lib/invalidation-contract.ts`のC23/C26と `src/lib/query-keys.ts:58,108`、直リンクの再訪も対象。 |

## Acceptance Criteria

以下は**設計正本の改訂後**の合格基準。起票時に実施する検査はAC4の2本と今回の差分確認。

- AC1　`git diff --name-only 1c799560 HEAD -- docs` と Scope の正本表を突き合わせる。各行の節に担当する契約・後続の検証があり、条件付きの自動生成物は生成結果と一致する。ledgerの全行に行き先がある。
- AC2　`rg -n '独自コード|code_prefix|next_seq|先頭.{0,15}(商品|SKU|紐付)|共有.{0,24}在庫連動の外|13 ?桁.{0,16}(だけ|のみ|必須)|同一JAN価格不一致|群の代表|代表の行|代表行|representative|shared_jan|接頭辞|在庫連動の外|13桁' docs -g '!**/archive/**' -g '!**/research/**'`。33・41・67・runbook:217の代表行は売価・税率一致時だけ正当。見本HTMLと観測記録も含め各hitを判定し、新規発番・選択・出力の現行指示としての旧前提は0件。時点を明示した図（current-system.md・schema v12のER図）・履歴・実測・旧版停止条件・merge済みpacket/D本文とこの計画の旧契約の引用は区別する。 `rg -n 'Superseded in part by: D-188|^## D-188' docs/decision-log.md` でScope記載の旧Dから置換先へたどれる。
- AC3　`rg -n 'D-188|店内コード|00000' docs/{initial-load-runbook.md,ACCEPTANCE_SCENARIO.md,backlog.md,Plans.md}`。流れ1手順2・4・5と流れ2手順4・6、流れ3手順6の参照から旧条件を外す。共有連動・JAN無し連動・明示的非連動の3例でpreviewの判定と取込後の販売番号・連動設定が一致し、J2/J4・最終表からの再集計・(d)/(f)と第2部が同じ販売番号を指す。backlogは実装順・code・probeを持ち、関門21は設計済み/runtime待ち、20の順序は同じ。
- AC4　`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-08-instore-code-design.md` がともにexit 0、ERROR 0。WARNは件数と内容を確認する。
- AC5　`git diff --exit-code 1c799560 -- . ':(exclude)docs/**'` は出力なし・exit 0。 `git status --short` とAC1で、起票時は当packetだけ、設計完了時もScope外の変更がない。

## Design Readiness

設計の入力はScopeの正本表の各節、30 BIZ-01-D1・D6–11、23 SPEC-Z4A-D5、31 §12.4、33 §16.3–6、ADR SPEC-STK-CNT-D4・D7・D8、D-028・117・118・122・123・140・141・148・165・166・176・180・182・187。今回の成果物は本計画、固定後に同じPRでD-188・各層の契約・runbook・受入・backlogへ移す。合成例だけをrepoに置き、店の番号・取引・資料・機器の出力・番号入りCSVは店側で扱う。準備に使うSDの写しはrunbook:170の2か所に限る。

**外部の前提と完了条件**

- **返品と精算の営業日（TD-1170 (1)）**。以下は `src-tauri/src/` 基準。`biz/inventory_service/returns.rs:138,271,305–309` と `db/return_repo.rs:159,177` は返品日を検査して親に保存し、明細に親ID・商品キー・方向・読取回答を保存する。`io/z004_parser.rs:158–201` がZ004から精算日を取り、`biz/csv_import_service/commit.rs:131,159` はその日を売上日・在庫の営業日に使う。有効な番号の0/0は `io/z004_parser.rs:378–382` を通り、`biz/csv_import_service/parse.rs:212–218` で商品照合前に除かれる（32 §15.3）。SD一括も `biz/daily_report_import_service/bulk.rs:214–251` で同じ取込みを使う。入力された親の返品日＝Z004内の精算日、取消なし、群の品の戻り明細（in）かつ読取あり、でその営業日の該当記録の有無を判定できる。同日内の精算回・読んだ番号・実際の相殺までは特定できない。
- **8桁（owner の決定、TD-1172の観測に基づく）**。CV17のスキャニングPLU一覧では、店がその場で登録したJAN-8は埋めのない8桁。読取り・会計・Z004の8桁＋`E` 6文字・戻しはTD-877・TD-1084（project-memory.md:113）。PLUには13桁と同じく番号をそのまま出し、導入の夜の(f)で一緒に照会する。
- 先頭 `24` はTD-1163で決まり、店の外部番号との衝突は本計画では未実測。初回準備時に照合する。店の機種は `project-memory.md` のRegister familyにあるCASIO SR-S4000。Coordinatorが2026-12-08に確認した同機種の取扱説明書（repo外）では、JAN-8/13・EAN-8/13・UPC-AのPLUタイプとUPC-Eを扱う（p.41）。未登録のバーコードはその場で登録して売上にでき（p.42）、同じコードの二重登録はE104で拒まれる（p.143）。価格・重量を埋め込む型（NON-PLU）、先頭20〜29の特別扱い、レジによる検査数字の検証について記載はない。
  **owner の決定（TD-1171 (3)、D-187 (3)）**。流れ2で扱うSDの写しはCV17で確認し、レジへ戻さない。予行の日に、本番で売る実在の品の `24` の紙ラベル1枚を店のレジで読む。「新規商品です」が出る → 単価と部門キーで登録 → 取引を取り消して売上を残さない → 同じラベルを再読して新規の案内が出ず登録した単価が出る、の全てでPASS（project-memory.md:282）。それ以外はFAIL。流れ3に進まずownerへ戻す（D-187のRevisit）。レジに残した登録は導入の夜のPLU書込みで上書きし、(f)で会計せず名称・単価・課税方式・部門リンクを照会する。
- 後続②で管理者がSD設定の写しを使い、CV17で対象の元JANだけを削除して色別登録が残るかを確認する。削除手順の案内は確認後に限る。削除不能・他の登録への影響・本番(f)で照会不能ならその群は未反映に残し、対象と原因を示してownerへ戻す。
- ラベル寸法と出力先は未決。②で下記のowner回答を受け、実寸の単品/一括の紙・ラベルで余白、欠け、改ページ、読取りを確かめる。合成fixtureはレジの受理・用紙の適合の証拠に数えない。

**採らない案**　8桁の自店発番では既存JANとの衝突を解決できない。番号に仲間を出さない店全体の連番は、TD-1163の部門表示とCoordinator案の仲間・枝番の区別に合わない。キーの再採番は全FK・紙・履歴を巻き込む。売価・税率の違う群に元JANの代表価格を出す案、代表商品に箱の売上を自動帰属する案はTD-1168 (1)(2)に反する。旧コード温存/変換、返品記録への読取番号の追加入力、JAN無しの部門キー販売への誘導、previewのたびの自動採番、ラベル専用機への依存は採らない。それぞれ旧行での停止、明細の既存回答、同一番号の表とラベル、番号入りCSV、店の用紙で足りる。

### owner への問い

- ラベル用紙の幅・高さ、余白、列/段の数（ロールなら1片の寸法）と、印刷画面から実寸で出す形が店の機器で使えるか。案はWindowsの印刷ダイアログ1つで表とラベルを出すこと。単品・一括が同じ操作で済む。印刷経路が合わない場合の次案は実寸PDF。画像出力や専用機を前提にしない。

## Contract Ledger

後続test欄は現行の期待値を確認できる入口。旧動作を固定しているtestは不変条件を新設計に移してから差し替える。文書・実機で判定する契約も、対応する合成試験と区別した。

| 契約・根拠 | 正本の節 | 後続の検証・既存testから引き継ぐ点 |
|---|---|---|
| 1 導入前、必要な商品にだけ付与（TD-881・1106） | D-188、Plans 関門21、30 §4.2 | ④ 通常/共有/JAN無しの合成往復。test_l3_fixtures_req401_req104_generated_files_parse_back |
| 2 部門発番の全廃（TD-1161） | 20 §2.3、30 D6/D11、22 | ① test_create_product_req101_custom_code_after_csv_import → CSV取込後も採番表に従い仲間ごとの次の枝番、旧形式を受けない |
| 3 商品ごとに1つ、品名で識別、元JANでまとめる（TD-1157・555、Q-083） | 30 §4.2、50 §50.6、67 帳票 | ①② ProductTable.test.tsx、群に追加後も既存キーと履歴保持、画面と紙の並び一致 |
| 4 共有元JANだけ選択（TD-1154）、owner の決定 TD-1168 (1)・TD-1170 (1) | ADR D4、32 §15.3–4、55 UI-07 | ③ test_parse_and_validate_req401_multiple_jan_hits・test_commit_req401_shared_jan_row_records_sale_only → 選択商品のみ売上・連動。個別/SDとも共有0/0は同日・同群のレジで読んだ返品ありだけ相殺の疑い、別日・別群・未読・取消済みだけなら除外。どちらも回答不要。非ゼロの混在・内訳不明は該当行だけエラー。取消→再取込みで再選択 |
| 5 返品は明細ごと、当日の締め（D-182、TD-1155は同日の処理への問いと訂正） | 31 §12.4、63 D23/D25、32 | ③ test_create_return_req202_register_processed_shared_jan_moves_stock → 保存と締めの合計が1回、test_commit_csv_import_req401_jan8_negative_row_restores_stock |
| 6 JAN-8出力、J4（TD-1156、owner の決定 TD-1172） | 25 §12、33 §16、23 §13.3.1、runbook J4 | ② test_prepare_plu_export_req402_excludes_products_without_valid_13_digit_jan・test_parse_plu_register_snapshot_req907_normalizes_only_register_padding → 先頭ゼロを保つ8桁の出力、Z004側だけの詰めと不正形。8/13桁を(f)で一緒に照会 |
| 7 表からラベルへ移行可（TD-1159、Q-084） | D-028への追記、67 帳票、runbook (f) | ② 同一商品の表とタグの読取値一致、紙で確認 |
| 8 単品・一括出力（TD-1160） | 41 CMD-08、50・67 | ② PluExportPage.test.tsxに到達・選択・印刷取消/再印刷、品と枚数の一致 |
| 9 owner の決定 TD-1171 (3)、TD-1153 | D-187 (3)、runbook 流れ2・3(f)、受入第2部 | ④ TD-1168 (3)の予行日を保ち、Coordinator案の名称・単価一致を訂正。実在品の新規案内→単価・部門キー→取引取消→同じ紙の再読で新規案内なし・単価一致がPASS。ほかは流れ3へ進まずD-187のRevisitでownerへ |
| 10 今回だけの独立review（TD-1158） | D-188の出所・DEV_WORKFLOW Review Rules | 固定前の独立2本。担当はTD-1158で指定、座組表は変更しない。runtimeのtest対象外 |
| 11 案・13桁の衝突を両向きに検査（TD-884） | master §1・2、30 D6/D10、33 §16 | ① test_preview_import_req104_keeps_accepted_code_forms・test_create_product_req101_jan_in_use_by_product_code_only → external・同一CSV・廃番・上書き競合 |
| 12 Coordinator 案・キー固定と別欄、先登録品へ追加 | 20 §2.3、30・33・31・32、42 | ①②③ test_create_product_req101_shared_jan_custom_code_rolls_back_on_late_failure・test_confirm_plu_export_saved_req907_clears_only_rows_with_unchanged_content → 全FK維持・旧準備の拒否 |
| owner の決定 TD-1168 (2) | D-028・D-117、33 §16、41・67、runbook:217 | ② 売価・税率がそろう群は色別行と元JAN行、箱の売上は色を選択。片方でも異なれば色別行一致かつ元JAN未登録だけ反映済み。残存・削除不能・照会不能の群は未反映と連絡先を確認 |
| 13 owner の決定（TD-1163）・先頭 `24`、発番時の部門表示。仲間＋枝番の一意予約はCoordinator案 | 30 D6、50 §50.6、67 | ① test_generate_custom_code_req101_counts_codes_in_other_departments → 別部門間でも仲間＋枝番が重複しない。後から加えた品だけが次の枝番になり、仲間の追加・部門の付け替えで既発行番号は変わらず、同じ元JANの品が並ぶ。部門は商品欄から取得。仲間・枝番の桁の利用は持込み・回復時の照合と繰上げだけ。枝番・仲間番号それぞれの最後は発行でき、次の要求は画面に原因と対処を示して停止 |
| 制約・予約・復元後の発番（owner の決定 TD-1170 (2)・TD-1173） | master §1、22・71 §71.7 | ① test_generate_custom_code_req101_requires_borrowed_transaction → 同時予約・失敗の巻戻し、同PCで同じキーの割当復帰、新PC等は初回SDで待ち、次の締めの全枠照合で予約を戻し、枝番+100・仲間番号+1,000を一度だけ適用して再開。①の両回復経路で同じ割当検査、②PLU・印刷と③売上・棚卸しの各入口で欠落/不一致番号を拒否 |
| CSVの再現性・通常品のJAN消失防止 | 26 §18、30 D10、60 D18 | ① test_commit_import_req104_revalidates_code_shape_before_tx、画面から準備・再取得、元JAN訂正→並べ替えてCSV再作成→別PC取込み→色追加で、紙は元の番号、新しい色はその元JANの最小の仲間番号でその仲間の最大枝番より先、衝突は書込み前停止、8桁上書き・元JANなしの対照 |
| SDのfile別回答（TD-1168 (1)・TD-1170 (1)、共有0/0は契約5、非ゼロで決められない行は行エラー、日報・他Z004・EJを継続）、取消・再試行 | 37 §37.10、45 §45.6c、24 §14.11、32 §15.9 | ③ test_bulk_req401_z004_moves_stock_and_recheck・test_void_sale_records_req401_by_import・test_commit_req401_rejects_when_original_jan_now_matches_other_product |
| 棚卸しの明示選択・履歴の検索 | 20 §2.11、35 §20.4、73 D2、65 | ③④ test_find_stocktake_item_by_code_req205_same_jan_returns_lowest_item_id → 番号読取り、候補クリック・品名1件・直リンクで指定キー完全一致、取消、test_list_inventory_records_req206_filter_and_count_same_population |
| 旧DBと控えの停止・回復 | 22 §16・新migration、68・71 §71.7 | ① test_migration_req903_vb_stops_on_rows_in_each_table_without_changes・test_restore_backup_req901_runs_migration・test_restore_backup_req907_carries_plu_record_set_from_current_db |
| PLUの枠・確定、群診断の置換 | 33 §16、36 §21、75、ADR D8/D10 | ②③ test_prepare_plu_export_req907_adopts_min_external_before_free・test_run_integrity_check_req904_lists_shared_jan_conflicts・test_update_product_req102_start_stock_link_requires_recount |
| 初期投入の再集計と受入 | runbook流れ1手順2・98行・(d)、流れ2手順4・6、流れ3手順6、D-180、第2部 | ④ 13桁共有群を8桁へ訂正しても分類は共有のまま。元JAN群の数と異なる出力番号の数を別に算出。共有連動品・JAN無し連動品・明示的非連動品を準備・previewから当日の在庫まで照合。test_l3_fixtures_req401_sd_bulk_inputs_read_back |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 正本とD-188 | 旧契約が生きる | rg照合 | AC1・AC2 旧前提と置換先 | 先頭割当・群非連動・13桁限定が現役の操作を指す |
| 普通の一日 | 売れても別品に付く | reviewの固定の問い1 | 単独/共有/JAN無しの登録→紙→売上・返品→当日締め→翌日照合 | 品別キー・単位・在庫の反映元、再試行のどれかを追えない |
| 登録と生成 | 実装しても到達できない | reviewの固定の問い2 | CMD・生成型・既存画面から単品/複数を印刷 | Rust登録・生成bindings・呼出し側・trace・到達testの担当が欠ける |
| 外部形式・機器 | 無効な番号や未確認のラベルを通す | reviewの固定の問い3 | 有効な8/13桁を通常出力し(f)で照会。予行日の `24` はLedger 9の4操作と再読結果で判定 | 新規案内・登録・売上を残さない取消・再読時の単価確認のいずれかを欠いて流れ3に進む |
| データと根拠 | 旧行を消す、実値・原文を公開する | reviewの固定の問い4・5 | 旧控えの失敗時回復・TDと案の区別 | 復元先失敗で元DBに戻れない、実値をfixtureにする、案を決定済みと書く |
| 初期投入・受入 | 同じCSVで別品、訂正後の見込みが旧件数 | 文書の検査 | AC3 J2/J4・流れ1手順2・流れ2手順4/6・流れ3手順6と(d)/(f) | 数字キーと元JANの手照合や共有一律非連動が残る、行を並べ替えるとキーが変わる、共有のまま13→8に直すと再集計を通らない |
| 設計だけの変更 | code混入・packet不備 | 文書の検査 | AC4・AC5 | いずれか非ゼロ、Scope外の差分がある |
| runtimeへの試験引渡し | 正常系だけ通る | backlogの文書検査 | ①–④の状態遷移・negative・mutation | Ledger 13の別部門・仲間への追加・部門変更・両上限の合成試験または部門参照元の確認が欠ける。①元JAN訂正で既発行番号・紙・キーを変える、別PCで訂正先の最小の仲間番号を使わない、13桁の衝突照合を外す、②8桁の枠正規化を外す、③先頭自動選択/返品の二重反映に戻す、④取消後の再選択を省く、の各変更で落ちる試験を特定できない |
