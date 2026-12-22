# 65. 入出庫記録・在庫変動追跡 完成形

## 計数の置き場と在庫の求め直しの契約（D-118。b1・b2 は実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D6）の追跡の側。旧 ADR（時点証拠）の補正区分（completion / rollback_compensation / recount）・独立再実測の記録・移行の版の表示は持たない（置き換えた）。入出庫の業務記録の取消（slice 5）は、記録の movement を無効にして求め直す形（[D-163](../decision-log.md)、§65.7.2）で、逆向きの movement を作らない。b1（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)）で入ったのは下の 2〜4 つ目の項（棚卸しの記録の詳細と入出庫の記録の一覧の棚卸しの件数）。1 つ目の項の在庫変動の履歴の計数の行は b2（[Plan Packet](../plans/2026-10-23-stocktake-count-runtime-b2.md)）で入った。

- 計数は movement を作らない（D-118 の runtime から、棚卸しの確定の補正の movement〈`movement_type='stocktake'`〉は新しく作らない）。商品別の在庫変動の履歴には、計数を「数を確認（{数}、{日付}）」・「数を入れ直し（{数}、{日付}）」の行として movement と並びの鍵の順（新しい順）に混ぜて出す（読取りの合成。計数は `stock_counts` から読む。結果の型・並び・絞り込みは [44](44-cmd-inventory.md) の `list_movements`、表は [66](66-ui-stock-movements.md)）。
- `stock_after` は記録を保存した時点の写しの値で、後入力で前に記録が入っても書き換えない（[tracking](../db-design/tracking-system-tables.md) の同名の契約）。鍵の順に並べ直した推移を求めて見せる機能は持たない（在庫変動の表は `stock_after` を保存した時点の値のまま出し、計数の行の「変動後在庫」は「—」。[66](66-ui-stock-movements.md)）。
- 棚卸し詳細 `/stocktake/records/$stocktakeId` の商品行は、効く計数の値と日付・差（[35](35-biz-stocktake-service.md) の新契約の「読取り」）を出し、「今の数を入れ直す」から [73](73-ui-stocktake.md) の計数へ進める（過去の数の直接の編集は置かない）。完了した評価額は変わらないと明示し（非遡及）、基準日の行（`base_date`）を出し、完了の後に入った記録による差のある明細と評価額の差の合計を参考として出し、決まらない記録による差は要再確認の印と範囲で分けて出す（[35](35-biz-stocktake-service.md) の新契約の「完了」、owner の決定 TD-296）。参考の差の列の見出しと説明の文は「基準日の時点の在庫」で、`base_date` が NULL の行（D-167 の前の完了）は見出し「完了の時点の在庫」と説明「完了の日より前の記録による差」のまま（どちらにも「基準日」を出さない）。初期在庫の選択のある明細（`initial_stock_included`）は「基準日にもう店にあった（評価に入れた）」「基準日の後に届いた（外した）」を出す（[D-167](../decision-log.md)）。
- 棚卸し詳細の翌年の分（[D-178](../decision-log.md)）: 明細の `next_year_quantity` が 1 以上の商品行に「翌年の分: {数量}（評価数量から外した）」を単位つきで出す（NULL と 0 は出さない）。明細の `next_year_quantity` が NULL でない完了（翌年の分が全部 0 の完了も）は、参考の差の列の見出しを「基準日の時点の在庫（翌年の分を除く）」にし、説明の文も「基準日（{日付}）の時点の在庫（翌年の分を除く）と比べて」にして、「問屋の年内の境を後から変えると、今の境で求めた差が出ます（評価額は変わりません）」を添える。値は BIZ が返す、今の記録と今の境から求め直した翌年の分を引いて 0 で止めた後の数（35「完了」）で、画面では引かない。`next_year_quantity` が NULL の完了（翌年の分を持つ版より前の完了）の見出しと説明は上のまま（`base_date` が NULL なら「完了の時点の在庫」、あれば「基準日の時点の在庫」）。
- 入庫の詳細（§65.5）は、問屋（選んでいなければ `—`）と伝票の日付（NULL は `届いた日と同じ`）を出す（D-178。棚卸しの完了の確認の窓が名指す `入庫記録 #ID` の行き先。[73](73-ui-stocktake.md) UI-10-D4）。
- 入出庫の記録の一覧（`list_inventory_records`）の棚卸しの件数は、その棚卸しの明細の数（入庫・廃棄の記録の件数と同じく明細の数。movement からは数えない）。差のある明細は記録の詳細で示す（2026-10-22、b1 の起票で「完了の時点で計数のある明細のうち差が 0 でないものの数」を置き換えた。理由: 差は今の記録から求め直す値で、一覧の SQL では求めず、完了の時点の差を保存する列も持たない）。棚卸しの記録の詳細は補正の movement の一覧を持たない（計数は movement を作らない。今の詳細の「在庫変動」の節は外す）。
- 詳細への到達と復帰は既存の入出庫履歴・商品別 movement・returnTo を使う。新しい route や Sidebar の項目は作らない。

> 対応仕様: REQ-201 / REQ-202 / REQ-203 / REQ-204 / REQ-205 / REQ-303 / REQ-902 / REQ-206 / REQ-207 / REQ-208
>
> 入力ドキュメント: `docs/spec/requirements.md`、`docs/spec/requirements-coverage.md`、`docs/db-design/transaction-tables.md`、`docs/db-design/tracking-system-tables.md`、`docs/function-design/21-io-inventory-repo.md`、`docs/function-design/31-biz-inventory-service.md`、`docs/function-design/44-cmd-inventory.md`、`docs/function-design/55-ui-csv-import.md`、`docs/function-design/61-ui-receiving.md`、`docs/function-design/62-ui-manual-sale.md`、`docs/function-design/63-ui-return-exchange.md`、`docs/function-design/64-ui-disposal.md`、`docs/function-design/72-mnt-log-manager.md`、`docs/SCREEN_DESIGN.md`

本書は、入庫、返品・交換、手動販売出庫、廃棄・破損、CSV取込み、棚卸し補正を「あとから追跡できる」商業用在庫管理の完成形を定義する。振替（詰め替え・切り分け）の記録も同じ形で追う（TRACE-D14、D-143）。各作業画面の下部にある recent list は保存直後の確認 UI であり、業務記録の閲覧・追跡機能の代替ではない。

整合性補正（BIZ-07 fix_integrity）は movement を作らないため在庫変動履歴には現れない。補正の追跡は operation_logs（operation_type='integrity_fix'、old/new 付き、UI-11c 操作ログ画面）で行う（[D-051](../decision-log.md)、36-biz-integrity-check.md §21.4）。

## 65.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: 本書は単一関数ではなく、入出庫系の業務記録一覧・詳細、在庫変動履歴、操作ログ連携、取消/訂正をまたぐ完成形 contract を定義する。後続実装では本書の route、query、status、movement reference、cancel/correct 方針を個別 command / BIZ / IO / UI へ分割する。

**シグネチャ**: 完成形の境界は `listInventoryRecords(query)`、`get*Record(id)`、`getCsvImportRecord(id)`、`getStocktakeRecord(id)`、`listMovements(query)`、`resolveMovementReference(referenceType, referenceId)`、`cancelInventoryRecord(recordType, recordId, reason)`（§65.7.2、D-163。訂正の command は持たない）を基準にする。実装 PR では既存 command 名との互換と生成 binding の具体型を確定する。

**処理ステップ**: §65.1 で役割を分け、§65.2 で設計判断を固定し、§65.3〜§65.5 で route / 一覧 / 詳細を定義し、§65.6〜§65.7 で DB / CMD / BIZ contract を置き、§65.8〜§65.10 で UI / 出力 / 実装スライスへ落とす。

## 65.1 役割分担

| 層 / 記録 | 役割 | 正本か | 主な利用場面 |
|---|---|---:|---|
| 業務記録 | `receiving_records`、`return_records`、`manual_sales`、`disposal_records`、`csv_imports`、`stocktakes` と各明細（振替の `transfer_records` と明細は D-143。TRACE-D14） | はい | 記録IDごとの詳細確認、取消/訂正、CSV出力、印刷、月末確認 |
| 在庫変動履歴 | `inventory_movements` | 在庫推移の台帳 | 商品別に「いつ、何で、何個増減したか」を追う。各行から元業務記録へ戻る |
| 操作ログ | `operation_logs` | 監査・保守ログ | 誰がどの操作をしたか、エラー、バックアップ、ログ削除などを確認する。業務記録の代替にしない |

操作ログは必要だが、在庫がなぜ変わったかを説明する主画面ではない。在庫変動の説明は `inventory_movements` と各業務記録詳細が担う。操作ログは業務記録IDを参照してよいが、在庫の正本にはしない。

## 65.2 設計判断

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-206 / all | TRACE-D1 | 入出庫系の全記録は、作成画面内の直近表示だけでなく、一覧・詳細画面で後から参照できるようにする。 | 商業用在庫管理では月末確認、棚卸し、原因調査、入力ミス確認が必要。recent list だけでは過去記録を追えない。 |
| REQ-207 / movement | TRACE-D2 | 在庫変動履歴の各行は `reference_type + reference_id` から元業務記録の詳細へ遷移できる。元業務記録詳細からも関連 `inventory_movements` を表示する。 | 片方向リンクだけでは「この在庫変動の根拠」と「この記録が動かした在庫」の相互確認ができない。 |
| REQ-902 / logs | TRACE-D3 | 操作ログは監査・保守ログとして残し、業務記録・在庫変動履歴とは役割を分ける。 | operation_logs は柔軟な JSON ログであり、明細・金額・取消/訂正の正本にすると業務仕様が曖昧になる。 |
| REQ-208 / cancel | TRACE-D4 | 業務記録の取消は物理削除しない。ヘッダに取消の日時と理由（必須）を書き、記録の movement を無効にして求め直す（TRACE-D6）。明細・無効にした movement・売上の行は残す。 | 在庫数だけ戻して元記録を消すと、なぜ在庫が戻ったか追えない。記録の詳細・入出庫履歴の「取消済み」と操作ログで、いつ・なぜ取り消したかを追う。2026-11-20、D-163 で「逆方向の在庫変動を追加する」を置き換えた。 |
| REQ-208 / correction | TRACE-D5 | 訂正は「元記録を取り消してから、作成の画面で正しい記録を入れ直す」2 つの操作にする。訂正の command・訂正の列は持たない。 | 既存明細を上書き更新すると、元の入力内容・在庫変動・帳面の根拠が失われる。取消と入れ直しを 1 つの TX にする案（2026-11-20 まで）は、1 台の PC で間に別の書込みが入っても在庫は求め直しで正しく、得るものが少ない（D-163）。 |
| REQ-303 / ledger | TRACE-D6 | 業務記録の取消は、Z004 の取消（ADR SPEC-STK-CNT-D7）と同じく、その記録の movement を `is_voided=1` にし、その商品を同じ TX で求め直す。逆向きの movement は作らない。 | D-118 の後は在庫を記録から求め直すので、逆向きの movement は元の日付で同じ日の計数を要再確認にする（ADR の旧 H5）。無効にする形は要再確認を新しく作らず、Z004 の取消と規則が 1 つになる（D-163。2026-11-20 に「追加行として残す」を置き換えた）。 |
| REQ-206 / UI | TRACE-D7 | Sidebar には作業画面とは別に「入出庫履歴」を置く。各作業画面の recent list には「すべての履歴を見る」導線を置く。 | 作成作業と調査作業は利用タイミングが違う。作成画面に検索・詳細・取消を詰め込むと日常入力が重くなる。 |
| REQ-206 / export | TRACE-D8 | 業務記録一覧と詳細は、月末確認・会計・棚卸し確認用に CSV 出力と印刷/控えを持つ。 | 廃棄・破損のロス原価、入庫実績、手動販売、返品交換は店外説明や紙確認が必要になる。 |
| REQ-206 / image | TRACE-D9 | 画像添付は返品・交換のレシート画像に限らず、廃棄・破損の破損品写真・廃棄根拠写真にも拡張できる設計にする。 | 画像は業務記録の補助証跡。操作ログや在庫変動履歴に直接持たせない。 |
| REQ-206 / duplicate | TRACE-D10 | 同日・同商品・同数量・同理由/同金額に近い記録がある場合、保存前に注意表示する。ブロックではなく確認制にする。 | 二重登録は防ぎたいが、同じ商品が同日に複数回入庫・廃棄されることはあり得る。 |
| REQ-206 / return | TRACE-D11 | 業務記録詳細へ遷移する一覧、作業画面の recent list、保存結果、操作ログの各 link は、search state を含む遷移元 URL を `returnTo` として送る。詳細画面の「前の画面へ戻る」はその遷移元へ戻し、欠落・不正な値は遷移先の既定 hub（現行の業務記録詳細では `/inventory/records`）へフォールバックする（DSR-18）。 | 月末確認、保存直後確認、操作ログ調査では、詳細確認後に元の作業・検索状態へ戻れないと文脈を組み直す必要がある。`returnTo` は URL 由来の入力なので、DSR-15/18 の検証を通し、外部 URL や想定外 path をそのまま使わない。 |
| REQ-206 / search | TRACE-D12 | 入出庫履歴の商品検索欄は共有 `SearchBar` の live 型（`debounceMs=200`）を使い、raw の URL `q` と結線する。Enter は debounce を待たず即時反映し、IME 変換確定中の Enter は検索確定と取り違えない。 | 商品一覧・在庫照会との操作一貫性を保ち、自前の draft / IME guard による挙動 drift をなくす。commit 型や画面固有実装を残す案は、一覧 filter 間で確定方法が分裂するため採用しない。 |
| REQ-206 / REQ-210 / transfer | TRACE-D14 | 振替（詰め替え・切り分け。D-143）の記録は入出庫の業務記録の 1 種（record_type `transfer_record`、ヘッダ `transfer_records`・明細 `transfer_items`、業務日付は `transfer_date`）として、ほかの記録と同じ経路で追う: 入出庫履歴の一覧（種別の選択肢「詰め替え・切り分け」。件数は明細の数、商品・部門の絞り込みは減らす明細と増やす明細の両方）、詳細 `/inventory/transfer/records/$recordId`（記録ID・業務日付・作成日時・状態、「減らした商品」と「増やした商品」の 2 つの表〈商品コード・商品名・部門・数量と単位〉、関連 inventory_movements。原価・金額・種別・理由の欄は持たない）、在庫変動の履歴の元記録（「詰め替え・切り分け #{id}」。画面の語は全て「詰め替え・切り分け」で、「振替」は設計の中の名前）、操作ログの関連記録（`transfer_create`）。作成の画面の recent list は `listInventoryRecords` を種別で絞って読む（[79](79-ui-stock-transfer.md)）。取消はほかの入出庫の記録と同じ（§65.5b・§65.7.2、D-163。記録の全部の明細の movement を無効にし、減らす商品と増やす商品の全部を求め直す。訂正は取り消してから入れ直す、TRACE-D5。2026-11-20 に「向きを入れ替えた振替で戻す」〈D-143 (5)〉を置き換えた。owner の決定 TD-848）。 | 1 つの振替は 2 つ以上の商品の在庫を動かすので、どの商品からどの商品へ移ったかを後から追えないと、端切れや小袋の在庫の出所が分からない。ほかの記録と同じ一覧・詳細・相互リンクに載せ、振替だけの一覧画面を作らない（ヘッダと明細の組で 1 行を足すだけで入出庫履歴に載る。[21](21-io-inventory-repo.md) §10.5a）。 |

## 65.3 完成形ルート

Z004取込み詳細から§65.5の「箱の売上と返品・交換の確認」へ進める。

作成画面は既存 route を維持する。履歴・詳細・追跡は別 route に分ける。

| 目的 | Route | 備考 |
|---|---|---|
| 入出庫履歴ハブ | `/inventory/records` | Sidebar の「ほかの作業」の「入出庫履歴」。全種別横断検索、または種別タブへの入口 |
| 入庫履歴一覧 | `/inventory/receiving/records` | 日付範囲、記録ID、商品、取引先、状態で検索 |
| 入庫記録詳細 | `/inventory/receiving/records/$recordId` | 明細、原価、関連 movements、取消/訂正、CSV/印刷 |
| 返品・交換履歴一覧 | `/inventory/return/records` | 種別、商品、画像有無、状態で検索 |
| 返品・交換詳細 | `/inventory/return/records/$recordId` | 明細（行ごとの「レジで読んだか」と在庫の反映。[63](63-ui-return-exchange.md) UI-03-D25）、レシート画像、関連 movements |
| 手動販売履歴一覧 | `/inventory/manual-sale/records` | 日付、商品、理由、状態で検索 |
| 手動販売詳細 | `/inventory/manual-sale/records/$recordId` | 明細、売上金額、日次売上へのリンク、関連 movements |
| 廃棄・破損履歴一覧 | `/inventory/disposal/records` | 日付、記録ID、商品、部門、種別、理由、状態で検索 |
| 廃棄・破損詳細 | `/inventory/disposal/records/$recordId` | 明細、ロス原価、画像、関連 movements、取消/訂正 |
| CSV取込み履歴一覧 | `/csv-import/records` | 精算日、取込み日時、取込みID、ファイル名、状態で検索 |
| CSV取込み詳細 | `/csv-import/records/$importId` | 取込みサマリ、sale_records、エラー行、関連 movements、rollback 状態 |
| 棚卸し履歴一覧 | `/stocktake/records` | 棚卸し日、棚卸しID、状態、差異件数、ロス/増加原価で検索 |
| 棚卸し詳細 | `/stocktake/records/$stocktakeId` | stocktake_items（効く計数・差異・評価数量・ロス原価・初期在庫の選択・翌年の分）、基準日、完了の後の差（参考。基準日の時点の在庫と比べ、翌年の分を持つ完了は翌年の分を除いた数と比べる。D-178）、状態（進行中・完了） |
| 振替の詳細 | `/inventory/transfer/records/$recordId` | 減らした商品・増やした商品の明細、関連 movements（TRACE-D14、D-143。振替だけの一覧 route は作らず、入出庫履歴ハブで種別を絞る） |
| 在庫変動履歴 | `/stock/$code/movements` | 商品別。各 movement から元業務記録へリンク |
| 在庫の履歴 | `/inventory/history` | 全商品。商品・何があったか・期間で絞り、選んだ行から元業務記録へリンク（[81](81-ui-stock-history.md)） |
| 操作ログ | `/settings/logs` | 監査・保守ログ。業務記録詳細への任意リンクを持てる |

作成 route は `/inventory/receiving`、`/inventory/return`、`/inventory/manual-sale`、`/inventory/disposal`、`/csv-import`、`/stocktake` のままにする。recent list は保存直後の確認に限定し、一覧検索・詳細・取消・訂正は上記 records route へ逃がす。`/inventory/records` は CSV取込みと棚卸しも横断検索に含め、詳細遷移先だけ各 route へ分ける。振替の作成 route は `/inventory/transfer`（UI-16、TRACE-D14、D-143）。

## 65.4 一覧検索

### 65.4.1 共通フィルタ

| フィルタ | 対象 | 備考 |
|---|---|---|
| 日付範囲 | 全業務記録 | 業務日付で検索。created_at ではない |
| 記録ID | 全業務記録 | ID exact match |
| 商品コード / 元JAN / 店内コード / 商品名 | 全業務記録 | 明細 JOIN。商品名は部分一致。商品検索欄は共有 `SearchBar` の live 型（TRACE-D12）を使う。CSV取込みは `sale_records`（rollback 後の `is_voided=1` 行も履歴保持のため対象）、棚卸しは明細（`stocktake_items`）を検索母集団とする（D-118 の b1。進行中の棚卸しも明細で hit する） | 売上・計数の明細は当時の不変キーで結ぶ。
| 部門 | 全業務記録 | 商品 master JOIN。完全な部門 master を選択肢に使う。CSV取込みは `sale_records`、棚卸しは明細（`stocktake_items`）から商品 master へ JOIN する（D-118 の b1） |
| 状態 | 全業務記録 | slice 4d の現行正規化値は `active` / `canceled` / `in_progress`、filter は `all` / `active` / `canceled` / `in_progress`（表示は「すべて / 有効 / 取消済み / 進行中」）。条件は各 SELECT へ重複実装せず、`UNION ALL` 後の外側 derived table へ 1 回適用して WHERE に実反映する。入庫・返品交換・手動販売・廃棄・振替は header の `canceled_at` が NULL なら `active`、値があれば `canceled`（slice 5、D-163。`corrected` は持たない）。`in_progress` は CSV取込み / 棚卸しの正規化契約にのみ属する現行実装値（現行写像で実際に返すのは棚卸しのみ）として区別する |
| 種別 | return / disposal / movement | return/exchange、disposal/damage/other、movement_type |
| 理由キーワード | manual_sale / disposal / cancel | reason / note / cancel_reason |

### 65.4.2 並び替え / ページング

- 一覧は `page` 1 始まり、`per_page` 上限 200。
- 既定 sort は業務日付 DESC、記録ID DESC。
- sort は `business_date`、`record_id`、`created_at`、`product_name`、`department_name`、`loss_cost_total` の範囲に限定する。各画面で対象外の列は非表示にし、sort key としても受け付けない。
- 検索対象が明細 JOIN を含む場合でも、返却単位は業務記録ヘッダ単位にする。明細単位 CSV は export command に分ける。

## 65.5 詳細表示

Z004の取込み詳細には「箱の売上と返品・交換の確認」を常に表示し、55 §55.5の同名の案内を開く。締め後の返品を見返す人も、エラー行の有無にかかわらず同じ入口を使える。

詳細画面は読み取りを主とする。有効な記録（`status === "active"`）に、その種類の取消の操作を出す（§65.5a・§65.5b。取消を持たない種類には出さない）。入れ直しは TRACE-D5。

| 詳細項目 | 入庫 | 返品・交換 | 手動販売 | 廃棄・破損 | CSV取込み | 棚卸し |
|---|---:|---:|---:|---:|---:|---:|
| 記録ID / 業務日付 / 作成日時 / 状態 | yes | yes | yes | yes | 日時は下記の二欄 | yes |
| 明細数 | yes | yes | yes | yes | yes | yes |
| 商品コード / 商品名 / 部門 | yes | yes | yes | yes | yes | yes |
| JAN | no | no | no | no | no | no |
| 数量 / 単位 | yes | yes | yes | yes | yes | yes |
| 原価 / ロス原価 | yes | no | no | yes | no | yes |
| 金額 | no | no | yes | no | yes | no |
| 種別 / 方向 / 理由 | no | yes | yes | yes | no | no |
| レジで読んだか / 在庫の反映（行ごと。63 UI-03-D25、D-182） | no | yes | no | no | no | no |
| 備考 | optional | yes | optional | optional | optional | optional |
| 画像 | optional | receipt | no | optional | no | no |
| 関連 inventory_movements | yes | この保存で在庫を動かした明細のみ（D-148） | yes | yes | yes | yes |
| 取消/訂正情報 | yes | yes | yes | yes | rollback | yes |

CSV取込み詳細のヘッダには「レジの精算日時」「アプリの取込み日時」をこの順に隣接して表示する。レジ欄は [23 §13.3](23-io-z004-parser.md) の Z004 の値を `YYYY-MM-DD HH:MM` で示す。NULL なら `精算日（時刻の記録なし）` の精算日に対象 ID の日付を入れる。アプリ欄は imported_at を秒まで示す。精算票との照合は [project-memory](../project-memory.md) の D-183 を参照する。

入庫の詳細は、header に入庫日（品が届いた日）・伝票の日付（NULL は `届いた日と同じ`）・問屋（NULL は `—`）・取引先を出す（[D-178](../decision-log.md)。問屋と伝票の日付を保存の後に直す経路は無く、直しは取消と入れ直し。TRACE-D5）。

返品・交換詳細の備考は返品理由、交換理由、顧客対応メモの確認に使うため、レシート画像の補足文に混ぜず、独立した `備考` 領域で表示する。本文は通常本文色で読み、入力なしの場合は `—` を muted 表示する。

詳細画面からは在庫照会の商品詳細へ遷移できる。商品別在庫変動履歴から来た場合は、戻り先として movement list の検索条件を保持する。

業務記録詳細への遷移元は、入出庫履歴・在庫変動履歴などの一覧、作業画面の recent list、保存結果、操作ログのいずれでもよい。詳細画面の「前の画面へ戻る」は `returnTo` が表す遷移元 URL へ戻し、遷移元が search state を持つ場合はその条件と page も復元する。`returnTo` の送信・検証・fallback は DSR-18 を正とし、欠落、不正、外部 origin に解決される値、解決後の pathname が `//` 始まりの値は遷移先の既定 hub（現行の業務記録詳細では `/inventory/records`）へフォールバックする。戻った一覧は保持した検索条件で再取得するため、記録の取消・訂正・新規追加などで結果件数が変わることは許容する。

## 65.5a CSV取込み詳細からの取消（TRACE-D13）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

§65.5 の取消 CTA の表示条件を CSV取込み（Z004）の詳細 `/csv-import/records/$importId` に当てる。取消の command は既存の `rollback_csv_import`（[32](32-biz-csv-import-service.md) の取消、ADR SPEC-STK-CNT-D7）で、新しい取消の種類は作らない。

- 表示: 状態が成功・部分成功（`completed`・`completed_partial`。§65.4.1 の正規化で「有効」）の詳細の header の操作に「この取込みを取り消す」を出す。取消済み（`rolled_back`）には出さず、今の「この取込みは取消済みです」の表示のまま。一覧（§65.8.1）の行には置かない。
- 確認: [55](55-ui-csv-import.md) UI-07-D18 の確認（取込みの結果の画面の「取り消す」と同じ確認。取り消した後に要再確認である商品、取り込み直す精算、記録の詳細の差異・ロス原価・参考の差が変わることがある完了した棚卸しを名指す）。
- 成功: Toast（今の取消と同じ表示時間）と D-052 の売上 CSV rollback の entry（C9、`invalidationContract.csvImportRollback`）の再取得で、詳細は取消済みの表示になる。§65.5 の日時の二欄には同じ ID の当時の値を表示する。同じ画面に 55 の「取消の結果」（取り消した件数と、要再確認になった商品の一覧。各行から [73](73-ui-stocktake.md) の入れ直しへ）と、取り込み直しの導線「商品別CSV取込み（Z004）を開く」（UI-07-D18 の `/csv-import?tab=z004`）を出す。取消の結果は表示している取込みのものだけで、別の取込みの詳細へ移ると出さない（同じ route の param が変わっても、詳細の state を取込みID で作り直す）。
- 失敗: Toast「取り消しに失敗しました。もう一度お試しください」を出し、同じ取込みID のまま再試行できる（55 §55.9 の rollback 失敗の UX と同じ）。取消の応答を待つ間は route の移動とリロード等の page の離脱と native の window の close を止め（55 §55.7 の「止める範囲」）、成功・失敗の後に解く（55 §55.7 の「取消の応答を待つ間の block」・§55.11。取込みの結果の画面と同じ共有の hook）。離れた後に失敗すると、知らせが別の画面の Toast だけになり、この画面で再試行できないため。
- 到達: 入出庫履歴（§65.8.1、種別「CSV取込み」）の行、在庫変動履歴の元記録の link（§65.8.2）、売上データ取込みの Z004 タブの「取り込んだ記録を見る」と、同じ精算の別の版の拒否（32 の表の順 4）の Alert の「取込みID {id} の記録を見る」（UI-07-D18）。新しい route や Sidebar の項目は作らない。
- 理由: 取り込んだ後に結果の画面を離れてから誤った版に気づいても、アプリの中で取り消して正しい版を取り込み直せる（ADR D7、AGENTS.md の「使い手に押しつけない」、導入の前の関門の項目〈owner の決定、repo 外の回答台帳 TD-380〉）。置き場は §65.5（詳細で確認してから行う）と §65.8.1（一覧の行に取消を置かない）に従った。棄却: Z004 タブに取込みの履歴の一覧を足して行から取り消す案（§65.8.1 と合わず、入出庫履歴と同じ検索を 2 つ持つ）、専用一覧 `/csv-import/records`（§65.3 の完成形。横断検索で探せるので runway のまま）。

D-191 の確定前は記録一覧・詳細・取消の対象外。確定後は既存の入庫記録IDで追跡する。取消は下書きの復帰でも商品登録の取消でもない。

## 65.5b 入出庫の記録の詳細からの取消（slice 5、D-163）

§65.5 の取消 CTA の表示条件を、入庫・返品交換・手動販売・廃棄・振替の詳細（`/inventory/receiving/records/$recordId`・`/inventory/return/records/$recordId`・`/inventory/manual-sale/records/$recordId`・`/inventory/disposal/records/$recordId`・`/inventory/transfer/records/$recordId`）に当てる。command は `cancelInventoryRecord`（§65.7.2）。

- 表示: 状態が `active` の詳細の header の操作に「この記録を取り消す」を出す。取消済み（`canceled`）には出さず、header の下に「この記録は取消済みです」と取消の日時・理由を出す（状態の badge は文字の「取消済み」で、色だけにしない）。一覧（§65.8.1）・作業画面の recent list の行には置かない。取り消した記録の「関連する在庫変動」の節は空になり（無効にした movement は出さない。§65.8.2）、空の文を「取り消したので、この記録は在庫を動かしていません」にする。明細・原価・金額・備考は取消の前のまま出す。
- 確認: dialog に、取り消すと「この記録で動いた在庫を元に戻します」、手動販売では加えて「{販売日} の日次売上と月次の売上から外れます」、全ての種類で「記録は消さずに『取消済み』で残ります。取消を元に戻す操作はありません。打ち間違いを直すときは、取り消した後に作成の画面で入れ直してください。日付の打ち間違いでなければ、日付は {業務日付} を選んでください（作成の画面の日付は今日が既定です）」「完了した棚卸しの評価額は変わりません（棚卸しの記録の詳細の差異・ロス原価・参考の差は変わることがあります）」を出す。{業務日付} はその記録の業務日付（入庫日・返品日・販売日・廃棄日・振替の日付）。日付を名指すのは、今日の日付で入れ直すと、元の日と今日の間に計数のある商品は在庫が入れ直した数だけ多く（出庫なら少なく）なり、手動販売は売上の日・月がずれるため。取消の理由の欄（必須。前後の空白を除いて空なら「取り消す」を押せない）を置く。
- 成功: Toast「記録を取り消しました」を出し、D-052 の記録の取消の entry（C25。入出庫履歴・記録の詳細・在庫・在庫変動の履歴・商品・日次と月次の売上・棚卸しの記録の詳細と、入庫・返品交換・廃棄の作業画面の直近の一覧〈`receivings`・`returns`・`disposals` の root。どの種類の取消でも同じ集合〉）を再取得する。確かめた取消の結果（取消済みであることと、取消で在庫が負になった商品の文〈成功の応答の `stock_warnings`。作成の画面と同じ文で `negative_stock_warning_message`〉）は詳細の読取りと別に持ち、C25 の再取得の完了を待たずに「この記録は取消済みです」と負の在庫の文を出して「この記録を取り消す」を消す（負の在庫の文が 0 件なら在庫の知らせは出さない）。成功の応答を受けた時点（C25 を当てる前）で、詳細の cache の状態を `canceled`、関連 movement を空に書き換える: 再取得を待つ間も、その間に画面を離れて同じ詳細を開き直しても、状態の badge は「取消済み」、「関連する在庫変動」は空の文で、「有効」・取消の前の movement・「この記録を取り消す」を出さない（成功の応答の負の在庫の文は取り消したその画面の知らせで、開き直した詳細には出さない）。取消の日時・理由は、再取得した詳細が出す（それまでは日時・理由の欄を出さず、空の値を見せない）。詳細の再取得だけが失敗したら、詳細の error の表示に「この記録は取消済みです」と負の在庫の知らせ（下の `canceled` の今の在庫の読取りを含む）を残し、「詳細を読み直せませんでした。「詳細を読み直す」を押してください」と「詳細を読み直す」（詳細の読取りだけをやり直し、取消は送らない）を出す。詳細の cache が `canceled` の記録の再取得が失敗したときも同じ（取り消した画面でなければ確かめた結果を持たないので、詳細の cache の `canceled` で取消済みと分ける）。取消の前の詳細と「入出庫履歴から開き直してください」は出さない（取消が済んだ事実と負の在庫の知らせを、読取りの失敗で失わないため）。
- 送信中: 「取り消す」を押してから応答までは「取り消す」を押せない（2 回目を送らない）。応答を待つ間は route の移動とリロード等の page の離脱と native の window の close を止め、成功は Toast の時点（C25 の再取得の完了を待たない）、失敗・結果不明は下の状態の取り直しが終わった時点で解く（§65.5a と同じ止め。取消の hook が `useBlocker` と `useWindowCloseGuard` の種類 `inventory-record-cancel` を持つ。この hook は [UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D1 の `useBlocker` の直接使用の許可対象。close の確認の窓の文は UI-USW-D5 の表）。離れた後に失敗すると、知らせが別の画面の Toast だけになり、この画面で再試行できないため。
- 失敗・結果不明（拒否の応答、それ以外の error、応答が届かない）: そのたびに同じ詳細（同じ `record_type`・`record_id`）の状態を取り直し、取り直した状態で分ける。取り直しの間と取り直しの失敗の後も、dialog と理由の入力を同じ詳細の中に残す（詳細の読取りの error で画面の全体を error の表示に替えない）。
  - 取り直しも失敗した: 取消が済んだかを言い切らず、dialog に「取り消せたか確かめられませんでした。「状態をもう一度確かめる」を押してください」と「状態をもう一度確かめる」（詳細の読取りだけをやり直し、取消は送らない）を出す。その読取りの間も送信中と同じ止め（route の移動・page の離脱・window の close）を入れ、応答を処理した時点で解く（途中で離れて開き直すと、応答を離れる前の画面が受け、今の画面で再試行も在庫の確かめもできないため）。詳細の画面にも、header の下に「取消の結果未確認」の知らせ（同じ文と「状態をもう一度確かめる」）を出し、状態の badge を「結果未確認」にする（cache に残る取消の前の `active` を「有効」と言い切らない。dialog を閉じた後にも見える）。「取り消す」は、取り直しで `active` を確かめるまで押せない。この確かめられていない状態は記録の種類と ID ごとに持ち（詳細の cache と同じ QueryClient の cache。項目は未確認の間だけ持つ: 取消を試していない記録には作らず、未確認の間は画面を離れても回収させず、確かめたら消す）、画面を離れて同じ詳細を開き直しても残る: 開き直した詳細は、dialog を開く前から同じ知らせと「結果未確認」を出し、dialog の「取り消す」は押せない（詳細の cache に取消の前の `active` が残る間は、読み直さずに 2 回目を送れてしまうため）。開き直した詳細の読取りで分ける: `canceled` を読んだら、下の `canceled` と同じに扱う（取消済みの知らせを出し、未確認になった取消の前の関連 movement の商品の今の在庫を読み、C25 を当て、未確認の状態を消す。1 回だけ（「状態をもう一度確かめる」の読取りと重なって、その読取りが `canceled` を読んでも失敗しても。失敗は未確認に戻さない）。商品が 0 件なら在庫は読まず、在庫の知らせも出さない）。`active` を読んでも未確認は解かず、「状態をもう一度確かめる」で解く（cache の `active` が取消の前の読取りか後の読取りかを見分けないため）。読取りが失敗したら、詳細の error の表示に同じ知らせと「状態をもう一度確かめる」を出し、error の文を「詳細を読み直せませんでした。「状態をもう一度確かめる」を押してください」にする（「入出庫履歴から開き直してください」は出さない）。同じ ID の別の種類の記録には及ばない。履歴から開き直させないのは、「有効」で絞った入出庫履歴からは取り消せた記録が消えて見つからないため。
  - `canceled`（commit の後に応答を失った、別の画面で先に取り消した）: dialog を閉じ、成功と同じく取消済みの知らせを出して C25 を当て、待ちの止めを解く。成功の応答の `stock_warnings` は無いので、取消の前に読んだ詳細の関連 movement（`movements`）の商品だけ今の在庫を `getStockDetail` で読み（`canceled` を確かめた時点で読み始め、C25 の再取得の完了を待たない）、0 未満の商品に作成の画面と同じ文（`{商品コード}: 在庫がマイナスになりました（{在庫}）`。数は `formatLengthOrPlain`〈`src/features/stock-inquiry/lib/format-stock-display.ts`〉で、長さの商品は m）を出す（0 は知らせない。movement の無い明細〈D-148〉の商品は取消が在庫を動かしていないので出さない）。在庫の読取りが商品ごとに失敗したときは、取消済みの表示を保ち、読めなかった商品に「{商品コード}: 在庫を確かめられませんでした」と、その商品の在庫だけを読み直す「{商品コード} の在庫をもう一度確かめる」を出す。読めなかった商品には、cache に残る前の在庫の数を出さない（数は読み直しが成功してから出す。取消の前の数を今の在庫として見せないため）（読めた商品だけを出して終えると、文が無い理由が「負の商品が無い」のか「確かめられていない」のかが分からないため。読んでいる間は「取り消した後の在庫を確かめています…」を出す。owner の決定、repo 外の回答台帳 TD-855）。拒否の応答で届いた文（「この記録は {日時} に取り消し済みです」）はそのまま出す。
  - `active`: Toast「取り消しに失敗しました。もう一度お試しください」（拒否の理由の文があればその文）を出し、dialog と理由の入力を残して同じ記録のまま再試行できる。
- 作業画面の recent list（入庫・返品交換・廃棄の画面の直近の一覧。手動販売と振替は §65.8.1 の一覧の状態を読む）は、取消済みの行に「取消済み」を文字で出す。
- 理由: 打ち間違いをアプリの中で直せるようにする（導入の前の関門 18、owner の決定 TD-833。AGENTS.md の「使い手に押しつけない」）。置き場は §65.5（詳細で確認してから行う）と §65.8.1（一覧の行に取消を置かない）に従い、CSV取込み（§65.5a）と同じ形にした。

## 65.6 DB 完成形

### 65.6.1 業務記録ヘッダ共通フィールド

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

`receiving_records`、`return_records`、`manual_sales`、`disposal_records`、`transfer_records` は次の共通フィールドを持つ完成形にする。`csv_imports.status` と `stocktakes.status` は既存 status を尊重し、同じ意味へ正規化して UI 表示する。

slice 4d の現行実装では、追加 2 種の status を次のように正規化する。

| 種別 | 元 status | 正規化 status |
|---|---|---|
| CSV取込み | `completed` | `active` |
| CSV取込み | `completed_partial` | `active` |
| CSV取込み | `rolled_back` | `canceled` |
| 棚卸し | `completed` | `active` |
| 棚卸し | `in_progress` | `in_progress` |

`completed_partial` は一覧では「有効」に含め、`skipped_count` を含む部分取込みの詳細は詳細画面が担う。

| フィールド | 型 | 意味 |
|---|---|---|
| canceled_at | TEXT NULL | 取消の日時（`YYYY-MM-DDTHH:MM:SS`）。NULL なら有効 |
| cancel_reason | TEXT NULL | 取消の理由。`canceled_at` と両方 NULL か両方あり（CHECK）、ありなら前後の空白を除いて空でない |

状態は `canceled_at` の有無で決まり（NULL = `active`、あり = `canceled`。§65.4.1）、状態の列・訂正の列（2026-11-20 までの `status`・`correction_of_record_id`・`corrected_by_record_id`）は持たない（D-163。訂正は取り消してから入れ直す、TRACE-D5）。列と migration の正本は [transaction](../db-design/transaction-tables.md) の「取消の列」。手動販売の売上の行は `sale_records.manual_sale_id` で元の手動販売を指す（[POS](../db-design/pos-tables.md) §13）。

### 65.6.2 inventory_movements 拡張

`inventory_movements` に列を足さない（D-163。2026-11-20 までの `movement_kind`・`reversal_of_movement_id` は持たない）。業務記録の取消は、CSV取込みの取消と同じく、その記録の movement を消さずに `is_voided=1` にする（TRACE-D6）。無効にした movement は在庫の求め直し・商品別の在庫変動の履歴・記録の詳細の関連 movement に出ない。

### 65.6.3 画像添付

画像添付を返品・交換だけに閉じないため、完成形では共通 `record_attachments` を検討する。

| フィールド | 型 | 意味 |
|---|---|---|
| id | INTEGER | 添付ID |
| record_type | TEXT | `return_record` / `disposal_record` など |
| record_id | INTEGER | 業務記録ID |
| attachment_type | TEXT | `receipt` / `damage_photo` / `disposal_evidence` |
| relative_path | TEXT | アプリデータ配下の相対パス |
| created_at | TEXT | 作成日時 |

UI-03 の既存 `return_records.receipt_image_path` は互換維持し、共通添付へ移す場合は migration と表示互換を設計する。

## 65.7 CMD / BIZ 完成形

### 65.7.1 一覧・詳細

既存 `listReceivings` / `listReturns` / `listDisposals` は recent list も兼ねる簡易一覧である。完成形では検索条件を構造化した query DTO を持つ。

| Command | 目的 |
|---|---|
| `listInventoryRecords(query)` | `/inventory/records` 横断一覧。record_type、日付範囲、商品、部門、状態で検索 |
| `listReceivingRecords(query)` / `getReceivingRecord(id)` | 入庫一覧・詳細 |
| `listReturnRecords(query)` / `getReturnRecord(id)` | 返品・交換一覧・詳細 |
| `listManualSaleRecords(query)` / `getManualSaleRecord(id)` | 手動販売一覧・詳細 |
| `listDisposalRecords(query)` / `getDisposalRecord(id)` | 廃棄・破損一覧・詳細 |
| `listCsvImportRecords(query)` / `getCsvImportRecord(id)` | CSV取込み一覧・詳細。既存 `list_csv_imports` は recent/latest 用の互換 command として残せる |
| `listStocktakeRecords(query)` / `getStocktakeRecord(id)` | 棚卸し一覧・詳細。既存 stocktake command は進行中棚卸し操作用として残す |
| `listMovements(query)` | 商品別の在庫変動の履歴（movement と計数の行、`PaginatedResult<StockHistoryItem>`。[44](44-cmd-inventory.md) の `list_movements`）。movement の行は元記録リンクに必要な `source: { label, route }`、計数の行は棚卸しの記録への `count.source` を返す |
| `listStockHistory(query)` | 全商品の在庫の動きの履歴（`PaginatedResult<StockHistoryRow>`。[44](44-cmd-inventory.md) の `list_stock_history`）。行は分類・商品名・単位と、`listMovements` と同じ `StockHistoryItem` を持つ |
| `resolveMovementReference(referenceType, referenceId)` | movement の参照先がどの route / label へ行くかを返す |

### 65.7.2 取消 / 訂正

> [D-194](../adr/2026-12-18-square-register.md) で替わる。取込み単位の記録と取消を、元の会計と訂正の履歴に替える。 この節の旧機種用の条件を新しい作業の根拠にしない。

取消の command は 1 つ（`cancelInventoryRecord(recordType, recordId, reason)`、[44](44-cmd-inventory.md) §23.7b、BIZ は [31](31-biz-inventory-service.md) §12.6c）。`recordType` は `receiving_record`・`return_record`・`manual_sale`・`disposal_record`・`transfer_record` のどれか。BIZ 層が 1 つの TX で、header の取消の列、記録の movement の無効化と求め直し、操作ログ `inventory_record_cancel` を書く（D-163）。

| 記録 | 無効にするもの |
|---|---|
| 入庫・廃棄 | その記録の movement |
| 返品・交換 | その保存で作った movement（この保存で在庫を動かした明細。D-148）。movement の無い記録は header の取消だけ |
| 手動販売 | その記録の movement と、`manual_sale_id` で結んだ売上の行（`sale_records.is_voided=1`。日次・月次の売上から外れる） |
| 振替 | その記録の明細ごとの movement の全部（減らす商品と増やす商品の両方。D-143 (2)）。全部の商品を求め直す |

取消済みの記録の再取消・無い記録・空の理由・対象の外の種類（CSV取込み〈§65.5a〉・棚卸し）は拒む（validation error・not found）。取消の取消・明細ごとの取消・訂正の command は持たない（TRACE-D5）。

## 65.8 UI 完成形

### 65.8.1 入出庫履歴ハブ

`/inventory/records` は調査用画面である。作成導線ではなく、過去記録の検索・詳細確認・出力への入口とする。

- 上部: 日付範囲、種別、記録ID、商品検索、部門、状態（すべて / 有効 / 取消済み / 進行中）。商品検索は共有 `SearchBar` の live 型（`debounceMs=200`、TRACE-D12）とし、URL `q` の変更時は `page` を既定へ戻す。
- 検索欄の近くに「商品・部門での絞り込みは、CSV取込みでは取込み明細、棚卸しでは差異のあった商品が対象です。」と常時表示する。
- 結果: 記録種別、業務日付、代表商品、状態、記録日時、詳細ボタン。記録IDは一覧の表示列から外す（[UI 磨き batch 3 design](../archive/plans/2026-09-06-ui-polish-batch3-design.md) owner culling 確定、2026-09-06。§65.4.1 の記録ID exact match フィルタは維持）。状態列は「有効」「取消済み」に加えて「進行中」badge を表示し、色だけに依存しない。
- `item_count` は一覧に表示しない（L8-4、owner 2026-09-15）。算出仕様は DTO として維持し、棚卸し以外の 5 種では明細行数、棚卸しでも明細の数を表す（D-118 の b1。補正の movement は作らない）。進行中の棚卸しは代表商品を「-」と表示する。完了した棚卸しで `item_count === 0` の場合は代表商品を「差異なし」と表示する（開始が対象 0 件を拒むので明細 0 件の棚卸しは通常起きない。[backlog](../backlog.md) の「棚卸しの runtime b1 の packet との食い違いの (4)」）。
- 各行は詳細 route へ遷移する。行内に取消/訂正ボタンは置かず、詳細画面で確認してから行う。
- 詳細 route へ遷移するリンクは DSR-18 / TRACE-D11 に従い、search state を含む遷移元 URL を `returnTo` に含める。この hub では現在の `/inventory/records` search state を送り、同じ送信義務を作業画面の recent list、保存結果、操作ログの関連記録 link にも適用する。詳細画面から戻ると各遷移元の状態を復元する。
- **filter-empty reset action**（2026-08-03 batch B、[02-component-catalog.md](../design-system/02-component-catalog.md) ⑥）: §65.4.1 の検索条件（recordType / dateFrom / dateTo / q / recordId / departmentId / status）が既定値以外、かつ結果 0 件のときは EmptyState に「絞り込みを解除」ボタンを表示する。押下で上記検索条件と `page` をすべて既定値へ戻す。既定値のまま 0 件（記録が実在しない）のときは表示しない。

### 65.8.2 在庫変動履歴

`/stock/$code/movements` は商品別在庫照会から開く。各行は次を表示する。

- 日時
- 変動種別
- 増減数量
- 変動後在庫
- 元記録ラベル（例: 入庫記録 #42、廃棄・破損 #7、CSV取込み #12）
- 詳細リンク

取り消した記録（§65.7.2）と取り消した CSV取込みの movement は無効なので出さない（D-163。後の行の変動後在庫は保存した時点の写しのまま）。全商品の「在庫の履歴」（[81](81-ui-stock-history.md)）も同じで、取り消した記録は入出庫履歴の状態「取消済み」で見る。

初期在庫や legacy/corrupt row など `reference_type/reference_id` が欠ける movement は、行自体を表示し、元記録リンクだけを非表示にする。

### 65.8.3 操作ログ

`/settings/logs` はメニューの「ほかの作業」に置く。業務記録詳細と違い、明細表示や取消/訂正は持たない。

- operation_type
- summary
- created_at
- detail_json の要約表示
- 関連 record_type / record_id がある場合だけ詳細リンク

詳細な route/URL state、期間・種別 filter、pagination、detail_json 安全設計、関連記録リンクの許可リスト・ルートマッピング、Windows native L3 は [function-design/74-ui-operation-logs.md](74-ui-operation-logs.md)（UI-11c Design Phase、2026-07-11）を正とする。関連記録リンクを出す `record_type` の許可の列、`record_id` の条件、producer が格納する値、`csv_import` と `stocktake` を許可の列に入れない理由は、74 の UI-11c-D7 と §74.9 が持つ（ここに写さない）。

## 65.9 出力

| 出力 | 対象 | 用途 |
|---|---|---|
| 一覧CSV | 入出庫履歴、種別別履歴 | 月末確認、会計、棚卸し準備 |
| 明細CSV | 廃棄・破損、入庫、手動販売、返品・交換 | ロス原因、仕入実績、手動販売補完の説明 |
| 詳細印刷 | 各記録詳細 | 店舗控え、税理士・棚卸し確認 |

CSV は UTF-8 BOM 付きとし、既存 report export 方針に合わせる。出力は検索条件を反映する。

## 65.10 実装スライス

完成形は一度に実装しない。source docs は完成形を保持し、実装 PR は次の順で小さく切る。

1. DB / BIZ / CMD traceability foundation: record status、detail query、reference resolution。
2. UI-06c 在庫変動履歴: 商品別 movement 表示と元記録リンク。
3. 入出庫履歴ハブ + 廃棄・破損 detail: REQ-204 のロス追跡を最初の具体例にする。
4. 入庫 / 返品・交換 / 手動販売の詳細画面を横展開。
   - `listInventoryRecords(query)` は `receiving_record` / `return_record` / `manual_sale` / `disposal_record` を同じヘッダ列で返し、`all` では4種を業務日付 DESC、記録ID DESC で横断表示する。
   - `getReceivingRecord(id)` / `getReturnRecord(id)` / `getManualSaleRecord(id)` を追加し、各詳細は read-only で header、明細、業務サマリ、関連 movements、商品別 movement への導線を表示する。
   - UI-02 / UI-03 / UI-04 の recent list には「すべての履歴を見る」と detail 導線を置く。UI-04 は PR #115 時点では保存結果からの detail 導線のみだったが、作業画面間の一貫性のため後続 follow-up で recent list を追加する。履歴検索は `/inventory/records` に集約し、作成画面内に検索・取消・訂正を持ち込まない。
   - 返品・交換 detail の保存済み receipt image は初回横展開では添付有無と相対パス表示までとし、asset 表示・削除は画像添付 slice で扱う。
4b. CSV取込み詳細: `getCsvImportRecord(id)` と `/csv-import/records/$importId` 詳細画面を追加し、在庫変動履歴「CSV取込み #n」元記録 link の 404（UI-06c-D7 の未実装 route 表示契約により operator へ露出）を解消する。既存4記録種別の詳細画面と同構造・read-only とし、このスライスでは取消の CTA を置かなかった（取消の入口は §65.5a）。一覧 `/csv-import/records` と `listCsvImportRecords(query)`、棚卸し詳細 route はこのスライスに含めない。横断検索は slice 4d で充足済み、専用一覧は runway 残置とする。backend 設計は [24-io-csv-import-repo.md](24-io-csv-import-repo.md) §14.13a / [32-biz-csv-import-service.md](32-biz-csv-import-service.md) §15.6a / [41-cmd-pos.md](41-cmd-pos.md) §17.5 を正とする。
4c. 棚卸し詳細: `getStocktakeRecord(id)` と `/stocktake/records/$stocktakeId` 詳細画面を追加し、在庫変動履歴「棚卸し #n」元記録 link の 404（UI-06c-D7 の未実装 route 表示契約により operator へ露出。2026-08-26 遷移契約 sweep 起源、owner 裁定 2026-08-27 = slice 4b 同型の詳細先行実装）を解消する。既存 5 記録種別の詳細画面と同構造・read-only とし、取消の操作は置かない（§65.5 の表示条件どおり、棚卸しは取消を持たない）。明細（差異）は [35-biz-stocktake-service.md](35-biz-stocktake-service.md) §20.6a の設計ノートの差異（冒頭の「読取り」の差異。完了した棚卸しは完了の時点のカーソルで求める）を表示し、`system_stock - actual_count` の snapshot 差では定義しない。status は既存 2 値（in_progress / completed）の正規化表示とし、§65.3 の「確定/取消/再開状態」のうち取消・再開は該当機能未実装のため表示対象外。一覧 `/stocktake/records` と `listStocktakeRecords(query)` はこのスライスに含めない。横断検索は slice 4d で充足済み、専用一覧は runway 残置とする。backend 設計は [20-io-product-repo.md](20-io-product-repo.md) §2.11a / [35-biz-stocktake-service.md](35-biz-stocktake-service.md) §20.6a / [42-cmd-sales-stocktake.md](42-cmd-sales-stocktake.md) §22.5 を正とする。
4d. `listInventoryRecords` 6 種対称化: 本 slice は step 4（「4種を業務日付 DESC、記録ID DESC で横断表示する」の記述）の `record_type` 母集団を 6 種へ拡張し、当該記述を supersede する。
   - `record_type` に `csv_import` / `stocktake` を加え、`all` は入庫 / 返品・交換 / 手動販売 / 廃棄・破損 / CSV取込み / 棚卸しの 6 種を横断する。
   - status は §65.6.1 の写像で `active` / `canceled` / `in_progress` に正規化する。filter は「すべて / 有効 / 取消済み / 進行中」の 4 値とし、条件を `UNION ALL` 後の外側 derived table へ 1 回だけ適用して WHERE に実反映する。
   - CSV取込みの明細母集団は `sale_records` とし、TRACE-D6 の履歴保持方針により rollback 後の `is_voided=1` 行も `item_count` / 代表商品へ含める。棚卸しの `item_count` は明細の数（D-118 の b1 で差異件数から置き換えた）。進行中の棚卸しは UI 上の代表商品を「-」とする（明細数は一覧に表示しない、L8-4）。
   - `business_date` は CSV取込みが `settlement_date`、棚卸しが `DATE(COALESCE(completed_at, started_at))`、記録日時は CSV取込みが `imported_at`、棚卸しが `started_at` を使う。
   - `/csv-import/records` / `/stocktake/records` の専用一覧 route と `listCsvImportRecords` / `listStocktakeRecords` は完成形契約のまま runway 残置とし、横断検索の充足を理由に削除しない。
5. 取消 command と UI（入庫・返品交換・手動販売・廃棄・振替。§65.5b・§65.7.2、D-163。lane は [Plan Packet](../plans/2026-11-20-record-cancel.md)、導入の前の関門 18）。訂正は取消の後の入れ直しで、command を持たない。
6. CSV出力 / 印刷 / 廃棄・破損画像添付。
7. 操作ログ UI と業務記録リンク。

各実装 PR は R3 とし、Plan Packet、Test Matrix、review-only sub-agent、必要な Windows native L3 を使う。

## 65.11 Test Focus

- REQ-206 / TRACE-D1: recent list とは別に、過去記録を検索・詳細表示できる。
- REQ-207 / TRACE-D2: movement から元記録へ、元記録から movement へ相互遷移できる。
- REQ-902 / TRACE-D3: operation_logs は業務記録の代替ではなく、関連記録リンク付き監査ログとして表示される。
- REQ-208 / TRACE-D4/D5: 取消は物理削除せず、取消の日時と理由を残し、明細と無効にした movement・売上の行を残す。
- REQ-303 / TRACE-D6: 取消は記録の movement を無効にして求め直し、在庫はその記録が無かった値になり、要再確認を新しく作らない。
- REQ-206 / TRACE-D8/D9: CSV出力、印刷、画像添付は業務記録に紐づく。
- REQ-206 / TRACE-D11: 一覧、作業画面の recent list、保存結果、操作ログの各 link が遷移元 URL を `returnTo` として送り、詳細から戻ると search state を含む各遷移元が復元される。欠落・不正な戻り先は遷移先の既定 hub（現行の業務記録詳細では `/inventory/records`）にフォールバックする。
- REQ-206 / TRACE-D12: 商品検索欄は `debounceMs=200` の live 型で raw `q` と結線し、Enter 即時反映、IME 変換確定 Enter の誤発火防止、`q` 変更時の page reset を維持する。

## 65.12 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-12-23 | PR #423 | §65.3・§65.7.1・§65.8.2 に全商品の「在庫の履歴」（[81](81-ui-stock-history.md)）を足した。 |
| 2026-12-02 | 翌年の仕入れ（PR #316、D-178） | 冒頭の節に棚卸し詳細の翌年の分・参考の差の見出しと説明の切り替え・入庫の詳細の問屋と伝票の日付を足し、§65.3 の棚卸し詳細の行と §65.5 を合わせた（[Plan Packet](../plans/2026-11-30-stocktake-next-year-purchases.md)）。 |
| 2026-09-15 | 表示小修正 batch 2 | L8-4（owner 決定2026-09-15）により一覧の明細数列を撤去。DTO 算出仕様、代表商品分岐、詳細表示の明細数を維持。 |
| 2026-09-09 | PR #46 | ⑮ S5 備考「—」への同期。 |
| 2026-08-30 | PR #20 / DSR-18 | TRACE-D11 を一覧限定から、一覧 / recent list / 保存結果 / 操作ログの遷移元横断契約へ改訂。決定表、詳細表示、UI 実装方針、Test Focus を同期。 |
| 2026-06-27 | Design Phase | 入出庫記録・在庫変動追跡の完成形、操作ログとの役割分担、取消/訂正、出力、実装スライスを定義。 |
| 2026-06-27 | PR #114 L3 feedback | 旧 TRACE-D11 として検索条件付き戻り導線と、不正な `returnTo` のフォールバック方針を追加。 |
| 2026-06-27 | Detail expansion Design Phase | §65.10 slice 4 として入庫 / 返品・交換 / 手動販売 detail、`listInventoryRecords` 4種横断、UI-02/03 recent detail 導線、UI-04 保存結果 detail 導線、返品画像 asset 表示の非 scope を明記。 |
| 2026-06-28 | Manual sale recent follow-up | UI-04 手動販売出庫にも保存直後確認用の recent list と `すべての履歴を見る` / detail 導線を置く方針へ更新。 |
| 2026-06-30 | UI-03 note visibility follow-up | 返品・交換詳細の備考を独立表示し、入力なしの場合も `備考なし` として確認できる方針を追加。 |
| 2026-07-11 | UI-11c Design Phase | §65.8.3 に [74-ui-operation-logs.md](74-ui-operation-logs.md) への正典リンクと、関連記録リンクの明示 contract（許可リスト・record_type未対応。record_idはreceiving/disposal/returnsの3 producerが書き込み済み）を追記。 |
| 2026-08-03 | CSV取込み詳細 Design Phase | §65.10 に slice 4b（CSV取込み詳細 route + `getCsvImportRecord(id)`。PR #57 owner L3 の 404 backlog 起源）を追記。詳細表示項目・route・command 契約は既存 §65.3 / §65.5 / §65.7.1 を変更せず正とする。 |
| 2026-08-03 | ui-polish-batch-b（本 PR） | §65.8.1 に入出庫履歴ハブの filter-empty reset action（catalog ⑥、絞り込み非既定 + 0 件時の「絞り込みを解除」）を追記。 |
| 2026-08-04 | ui-consistency-batch | TRACE-D12 として商品検索欄を共有 `SearchBar` live 型へ統一。§65.5 は owner 裁定の選択肢 A（実態同期）に従い、「商品コード / 商品名 / 部門」を全列 yes のまま維持し、JAN を全列 no の独立行へ分割した。5 詳細画面への JAN 列追加（選択肢 B）は業務上の必要性が生じた場合に再検討する。 |
| 2026-08-27 | 棚卸し詳細 Design Phase | §65.10 に slice 4c（棚卸し詳細 route + `getStocktakeRecord(id)`。2026-08-26 遷移契約 sweep の 404 起票起源、owner 裁定 = 詳細先行実装）を追記し、§65.8.3 の `stocktake` 除外理由を「route 未実装」から「`record_type` producer 0 件」（csv_import と同型）へ差し替え。差異は補正 movement を正とする定義を明記。詳細表示項目・route・command 契約は既存 §65.3 / §65.5 / §65.7.1 を変更せず正とする。 |
| 2026-08-28 | 6 種対称化 Design Phase | owner 裁定 2026-08-27/28 に基づき、§65.10 slice 4d として `/inventory/records` の CSV取込み / 棚卸し横断合流、status 4 値 filter、検索母集団差の operator 注記、棚卸し差異件数表示を確定。 |
| 2026-10-23 | stocktake-count-runtime-b1（D-118 の b1） | 冒頭の D-118 の節の b1 の分を現行に。入出庫の記録の一覧の棚卸しの件数と商品・部門の filter を明細へ、棚卸し詳細の表示を効く計数と完了の後の差に直した（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)） |
| 2026-10-25 | z004-rollback-entry（PR #197） | §65.5a（TRACE-D13）を現行に。§65.10 の 4b の取消の CTA の文を、そのスライスでは置かなかった記録に直した（[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-27 | z004-rollback-entry（PR #197、Gated Amendment 2） | §65.5a の「成功」に取消の結果は表示している取込みのものだけであること、「失敗」に取消の応答を待つ間の止め（55 §55.7・§55.11）を足した（Final Review の差し戻し。[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-27 | stock-transfer の起票（D-143） | TRACE-D14（振替の記録の一覧・詳細・相互リンク）と、§65.1・§65.3 の振替の行を、runtime の前の設計として足した（[Plan Packet](../plans/2026-10-29-stock-transfer.md)） |
| 2026-11-14 | window-close-guard（plan-first、PR #250） | §65.5a の「失敗」の止めに native の window の close（55 §55.7、UI_TECH_STACK UI-USW-D5）を足した。未実装の注は実装の PR で外す（D-153。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-15 | window-close-guard（実装、PR #250） | §65.5a の「失敗」の close の止めの「未実装」の注を外した（詳細の取消は共有の hook `useRollbackCsvImport` が `z004-rollback` を close の止めに入れる。55 §55.7、UI_TECH_STACK UI-USW-D5。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-20 | record-cancel の起票（D-163、導入の前の関門 18） | 取消を記録の movement の無効化と求め直しにした: TRACE-D4・D5・D6、§65.0 のシグネチャ、§65.4.1 の状態、§65.5b（新設）、§65.6.1・§65.6.2・§65.7.2、§65.8.2、§65.10 の slice 1（`movement_kind` を外した）・slice 5、§65.11。逆向きの movement・状態の列・訂正の列と command を外した。振替も同じ取消に入れ、TRACE-D14 を直した（owner の決定 TD-848。[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297） | §65.5b の「失敗・結果不明」の `canceled` に、在庫の読取りが商品ごとに失敗したときの表示とその商品だけの読み直しを足した（owner の決定 TD-855。[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正） | §65.5b: 確かめた取消の結果を詳細の読取りと別に持つ（成功の Toast で待ちの止めを解く、詳細の再取得だけの失敗でも取消済みと負の在庫の知らせを残して「詳細を読み直す」を出す）、確かめられていない状態を記録の種類と ID ごとに持って開き直しても残す、`canceled` を確かめた時点で在庫を読み始める、読めなかった商品に cache の前の数を出さない、を足した。§65.6 の冒頭の「追加設計が必要」の前置きを消し、§65.8.3 の関連記録リンクの種類の列挙を 74 UI-11c-D7 への参照に置き換えた（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正 2） | §65.5b: 成功の応答で詳細の cache の状態と関連 movement を書き換える（再取得を待つ間と、その間の開き直しで「有効」と取消の前の movement を出さない）、確かめられていない状態を詳細の画面にも出す（「取消の結果未確認」の知らせと badge の「結果未確認」）、開き直した詳細の読取りが `canceled`・`active`・失敗のときの扱い、未確認の状態の項目を未確認の間だけ持つ、を足した（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-23 | record-cancel（実装、PR #297、Final Review の是正 3） | §65.5b: 「状態をもう一度確かめる」の読取りの間も送信中と同じ止めを入れる、成功の後の再取得の途中で開き直した詳細の再取得の失敗でも取消済みの知らせと「詳細を読み直す」を残す、未確認の記録の詳細の読取りの失敗で履歴から開き直させない、開き直しの読取りと「状態をもう一度確かめる」が両方 `canceled` でも C25 は 1 回、を足した（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
| 2026-11-24 | record-cancel（実装、PR #297、Final Review の是正 4） | §65.5b: 成功の項の、詳細の再取得の失敗でも取消済みの知らせと「詳細を読み直す」を残す条件を「詳細の cache が `canceled` の記録」に置き換えた（取消をしていない画面で開いた取消済みの記録を含む。実装は変えていない）。開き直しの読取りが `canceled` を読んだ後は、「状態をもう一度確かめる」の読取りが失敗しても未確認に戻さず、C25 は 1 回。close の確認の窓の文（UI_TECH_STACK UI-USW-D5 の表）を、取消が途中とも終わったとも言わない文にした（[Plan Packet](../plans/2026-11-20-record-cancel.md)） |
