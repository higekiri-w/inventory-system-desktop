# Plan Packet: 棚卸しの評価額から翌年の仕入れを問屋の締め日で外す（関門 17 の O1 の E）

起票: 2026-11-30（起点 `2e688957`、main `1167f1d2` に同期）。出所は [棚卸しの基準日の packet](2026-11-24-stocktake-base-date.md)（PR #306）の O1 と、[backlog](../backlog.md) の「取引先の意味（D-075 (6)「suppliers = メーカー/ブランド、問屋は持たない」）の見直し」。owner の決定（repo 外の回答台帳）: 向きは E（問屋の締め日から翌年の仕入れを自動で分ける、TD-898）、lane の分け方は O1-1 = (a)（TD-929）、O1-2〜O1-9 と G17 は Design Readiness の「owner の決定」（TD-999・1008・1009・1014・1015・1019）。店の答えは TD-916・917・926（Q-109）、TD-963（Q-110〜Q-112）、TD-1013（Q-114）。decision-log の番号は D-178（予約）。下書きは #306 の packet の前の版（`aa29a2da` の O1 の段）で、店の答えで見直した差は Design Readiness の「下書きからの見直し」。この lane は #306（merge 済み、D-167）の `stocktakes.base_date` と「基準日の時点の在庫」の関数の上に足す。

## Workflow State

- Risk: R3
- Plan Commit: 6951301102486e9e0339ded2cff678a4b1c84a05
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「DB・migration」（新しい表 `wholesalers`・`stocktake_in_year_receivings` と、`receiving_records`・`stocktake_items` への `ADD COLUMN`）、「Tauri command の DTO」（入庫の作成・取引先の管理・棚卸しの翌年の分の読取りと完了と記録の詳細）、「状態を持つ画面・operator の業務の流れ」（入庫の画面・取引先の管理・計数の画面・完了の確認の窓）に当たる。R4 には当たらないと判断した: migration は `CREATE TABLE` と `ADD COLUMN` だけで、行のある表を作り直さず既存の値を変えない（先例は #306 と v15 の R3。R4 にした v9・v11 は行のある表の作り直し）。変わる数字はこの版より後に完了する棚卸しの評価額だけで、完了済みの評価額は書き換えない（SPEC-STK-VAL-D6）。本番の DB は無い（[project-memory](../project-memory.md)）。計画の review で表の作り直しが要ると分かれば R4 へ上げる。

## Goal

Goal Invariant:

### 最小完了条件

- 基準日（店は大晦日）で棚卸しを完了すると、届いた日が基準日以前でも、締め日のある問屋の伝票の日付がその問屋の年内の境より後の入庫（翌年の請求になる仕入れ）の数量が、評価額から外れる。締め日の無い問屋（月末締め・現金・前払い）の入庫は、基準日で分ける（#306）だけで、ここでは外さない。
- 外す分（翌年の分）は、基準日を選ぶと、完了を止める理由が無くても確定の前に確認の窓に明細で出て、記録の詳細に品ごとの数量で出る。店は窓で明細ごとに「年内の仕入れ」を選んで外さずに済ませられ、その選択は完了で残り、完了の後の差もそれを使う（O1-6）。問屋の決まらない入庫と、境のある問屋が 1 つも無いことは、黙って評価に入れず、確認の窓で名指す（O1-7）。
- 計数の画面（計数の欄の上）と確認の窓と店の手順書が、翌年請求の品も別に置いた箱を含めて数えるよう案内する（O1-8、TD-1019）。

### 失敗定義

- 境の当日以前の伝票の日付の入庫が外れる、または境より後の入庫が評価に入る。
- 締め日の無い問屋の入庫、取り消した入庫、届いた日が基準日より後の入庫（#306 で既に外れる）が、ここで引かれる。
- 問屋の決まらない入庫、または境のある問屋が無いことを、知らせずに評価に入れる。
- 完了を止める理由が無いときに、翌年の分の一覧を見せずに確定する。別の基準日の選択、または今回の読取りが成功する前の一覧、一覧を読んだ後に変わった候補・名指した入庫・境のある問屋の有無で確定する。窓の 0 で止めた品の名指しが今の選択・今の計数と食い違う。問屋の決まらない入庫の数量が単位なしに出る。
- 窓で「年内の仕入れ」を選んだ明細が外れる、または完了の後の差でまた翌年として引かれる。
- 翌年請求の品を数える案内が計数の前に無い（数えない箱の分を引くと二重に外れる。O1-8）。
- 完了の後に入庫を取り消すか問屋の設定を変えると、完了済みの評価額・凍結した翌年の分が変わる（SPEC-STK-VAL-D6）。
- 基準日が NULL の完了済みの棚卸し（#306 より前）と、この版より前に完了した棚卸しの記録の詳細の値が変わる。

### 非目的

- 発注・請求・支払いの管理（問屋ごとの請求額、締めの集計）。
- 商品に注文先を持たせる発注書の分け方（backlog の「取引先の意味（D-075 (6) …）の見直し」の発注の側。この lane は入庫ごとの問屋と年末の評価に要る分だけ）。
- 基準日の入力・精算の境目（#306 の範囲）。
- 締めの種類を型として持つこと（年内の境の月日 1 つで表す。Design Readiness）。
- 問屋の一覧の取込み（O1-4 = (a)）。
- 入庫の記録の編集の経路（直しは取消と入れ直し。65 TRACE-D5・D-163）。

## Scope

翌年の分の定義（S1 で ADR D6 と 35 に書く）: 基準日 B の棚卸しで、翌年の候補は、取り消していない入庫の明細（`receiving_items`。入庫だけで、返品交換・振替・廃棄は入らない）のうち、届いた日（`receiving_date`）が B 以前、伝票の日付（`slip_date`、NULL なら届いた日。O1-3）が、その入庫の問屋（`receiving_records.wholesaler_id`、O1-2）の年内の境（B の年の月日。NULL なら境なし）より後で、かつその境が B より前のもの（O1-9）。商品 p の翌年の分 N(p) は、p の候補のうち店が「年内の仕入れ」と選んでいない明細（O1-6）の数量の和（在庫の単位〈個・cm〉の整数で、和は checked。商品をまたいで足さない）。評価数量は `max(基準日の時点の在庫 − N(p), 0)`（O1-5。基準日の時点の在庫は #306 の初期在庫の選択〈`initial_stock_choices`〉で変わる）。`stocktake_items.next_year_quantity` に残すのは選択の後の N(p)（0 で止める前。在庫 2・N(p) 3 なら 3、評価数量 0）。候補・N(p)・評価数量・0 で止めた品・問屋の決まらない入庫は、BIZ の 1 つの関数（`next_year_breakdown`、名は実装で決める）が求め、翌年の分の読取り・完了・完了の後の差の 3 つが呼ぶ（G2）。

- S1 設計正本（実装より前の commit）: decision-log に D-178（D-075 (6) の「問屋は持たない」を改める。O1-2〜O1-9 の決定。末尾の追記）。ADR [stocktake-count-placement](../adr/2026-10-16-stocktake-count-placement.md) の SPEC-STK-CNT-D6（評価数量・完了の確認・完了の後の差）・D9・Consequences（O1-5 の近似、O1-8 の数え忘れ、例外の受け入れた穴）。[35](../function-design/35-biz-stocktake-service.md) の「完了」・§20.5・§20.6a と、評価数量の式を写している §20.5a SPEC-STK-VAL-D3 と §20.8 INV-3（式を消して D6 の評価数量への参照に。精度・丸め・非遡及はそのまま）。[master-tables](../db-design/master-tables.md) §3 `suppliers` の「問屋（発注チャネル）は保持しない」と「問屋チャネルを保持しない」の設計意図と新しい `wholesalers` の節。[transaction-tables](../db-design/transaction-tables.md) §4-5 `receiving_records`（`slip_date`・`wholesaler_id`）。[tracking](../db-design/tracking-system-tables.md) の `stocktake_items`（`next_year_quantity`）と新しい `stocktake_in_year_receivings`、同じ file の評価数量の旧い式の 2 か所（棚卸しの説明の「評価数量は `max(基準日の時点の在庫, 0)`」と `valuation_quantity` の列定義。今の評価数量は ADR D6 への参照に替え、D-167 の前の完了の説明は残す）。[DB_DESIGN](../DB_DESIGN.md) の表一覧に 2 つの表。[20](../function-design/20-io-product-repo.md) §2.11（`update_stocktake_item_valuation` に `next_year_quantity`、`stocktake_in_year_receivings` の書込みと読み、翌年の候補と問屋の決まらない入庫を読む SQL）。[21](../function-design/21-io-inventory-repo.md) の `insert_receiving_record`（`slip_date`・`wholesaler_id`）と入庫の詳細・最近の一覧の読み。[35](../function-design/35-biz-stocktake-service.md) §20.4 の隣に翌年の分の読取りの節。[40](../function-design/40-cmd-product.md) の回復型の code に `next_year_changed`。[requirements](../spec/requirements.md) の補足に REQ-108（問屋と年内の境を取引先の管理で登録・修正できること。UI-15・BIZ-01、Design Phase 補足・D-178。O1-4 に当たる ID は今の一覧に無い。REQ-107 は取引先〈メーカー/ブランド〉の改名・統合）と、78 の対応仕様に REQ-108。[requirements-coverage](../spec/requirements-coverage.md) には足さない（owner の原典の 42 ID との差集合の契約で、Design Phase の補足は入れない。REQ-108 は requirements の補足・78・Ledger・T10・T13・生成の traceability で追う）。[22](../function-design/22-mnt-migration.md) の §3.1 と新しい節。[31](../function-design/31-biz-inventory-service.md) の入庫と §12.8 の fingerprint（`slip_date`・`wholesaler_id` を入れる）、[44](../function-design/44-cmd-inventory.md) の `create_receiving`。[61](../function-design/61-ui-receiving.md) の UI-02-D7 の隣と §61.4・§61.5（伝票の日付の欄と問屋の欄）と UI-02-D11（最近の入庫に問屋・伝票の日付）。[78](../function-design/78-ui-supplier-management.md)（問屋の一覧と境。§78.1・SPEC-SUP-D1/D10 の行・Non-scope の「問屋チャネル」を改める）、[30](../function-design/30-biz-product-service.md) §4.7 と [20](../function-design/20-io-product-repo.md) §2.5 の隣の問屋の BIZ・IO、[40](../function-design/40-cmd-product.md) の取引先の command の隣の問屋の command。[77](../function-design/77-ui-bulk-price-revision.md) の対象外の「問屋チャネル」を「問屋での絞り込み（問屋は入庫ごとに持つ。D-178）」に。[42](../function-design/42-cmd-sales-stocktake.md) §22.5（S5 の読取りの command と `complete_stocktake` の引数）。[73](../function-design/73-ui-stocktake.md)（UI-10-D4 の確認の窓の翌年の分・名指し・O1-6 の選択、計数の欄の上の O1-8 の案内、§73.10 の文言表に S6 の文、error の表に `stocktake_guard` の `next_year_changed`）。[65](../function-design/65-inventory-record-traceability.md)（§65.5 の入庫の詳細に問屋・伝票の日付、棚卸し詳細の翌年の分と、境を後で変えると完了の後の差が出ることの説明の文、参考の差の列の見出しと説明の文を `next_year_quantity` が NULL でない完了では「基準日の時点の在庫（翌年の分を除く）」にする文〈NULL の完了は今のまま〉）。[cmd-task-specs](../architecture/cmd-task-specs.md) の CMD-01（問屋）・CMD-02 `create_receiving`・CMD-10（`complete_stocktake` の引数と読取りの command）。D-052 の invalidation の新しい行（問屋の作成・改名・境の変更）。[project-memory](../project-memory.md) の Store Premises Facts の棚卸しの行（「翌年の請求の入荷は 12 月末の在庫に数えない」を、アプリでは数えて評価額から外す形〈O1-8〉に改め、締めの事実〈TD-916・917・926・963・1013 の要旨。問屋の名は書かない〉を足す）。
- S2 migration（`schema_v<N>.rs`、版は 22 §21 の規則で実装の時点の `origin/main` の最大 + 1。同期の時点の main は v17〈#306〉）: `CREATE TABLE wholesalers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, year_end_cutoff TEXT CHECK (… 'MM-DD' の形 …), created_at TEXT NOT NULL, updated_at TEXT)`、`CREATE TABLE stocktake_in_year_receivings (stocktake_id INTEGER NOT NULL REFERENCES stocktakes(id), receiving_item_id INTEGER NOT NULL REFERENCES receiving_items(id), PRIMARY KEY (stocktake_id, receiving_item_id))`、`ALTER TABLE receiving_records ADD COLUMN slip_date TEXT`、`ALTER TABLE receiving_records ADD COLUMN wholesaler_id INTEGER REFERENCES wholesalers(id)`、`ALTER TABLE stocktake_items ADD COLUMN next_year_quantity INTEGER`（NULL は「この版より前の完了」）。どの列も NULL を許し、既存の行は NULL のまま。`src-tauri/src/seed_demo.rs` の `delete_all` の表の並びに、`stocktake_in_year_receivings` を両親の表（`stocktakes`・`receiving_items`）より前に、`wholesalers` を `receiving_records` より後に足す（子の表が残ると `DELETE FROM stocktakes` が外部キーで失敗し、`seed_demo_data --reset` が終わらない）。
- S3 BIZ:
  - 問屋の作成・改名・境の変更: 名前の trim・空・重複は SPEC-SUP-D3 と同じ検査。境は `MM-DD` の形と 01-01〜12-31 の暦の日（`02-29` は年で有無が変わるので拒む）、空は NULL（境なし）。
  - 入庫の作成: `slip_date`（任意。形と暦の検査、届いた日より後は拒む。問屋の有無・締めの有無に依らない。AC5）と `wholesaler_id`（任意。あれば存在を検査）。どちらも fingerprint に入れる。
  - 翌年の分の読取り（書込みなし）: 引数は棚卸し・`base_date`・今の `initial_stock_choices`（完了と同じ形）・年内に選んだ明細の id。`base_date` を完了と同じ `validate_base_date` で検査し、定義の関数で候補の明細（明細 id・入庫の id・問屋・伝票の日付・届いた日・商品・数量・在庫の単位。選択に依らず全部）、0 で止まる品（その選択での基準日の時点の在庫と N(p)）、問屋の決まらない入庫（入庫の id と、その入庫の明細ごとの商品・数量・在庫の単位〈`stock_unit`〉・届いた日。1 枚に個数の品と長さの品が混ざっても明細ごとに単位を持ち、数量は保存値のまま返して窓が既存の `formatStockDisplay` で「2 個」「1.3 m」と出す。完了の要求に返す入庫の id は 1 枚につき 1 つ）、境のある問屋の有無を返す。0 で止まる品は選択と計数で変わるので、窓は開くたびと、初期在庫か年内の選択が変わるたびにこの読取りを呼び直す（UI に同じ計算を書かない。G2）。問屋の決まらない入庫は、取り消していない `wholesaler_id` NULL の入庫で、届いた日が「基準日より前の境」のいちばん早い日の翌日から基準日まで（O1-7）。境のある問屋が 1 つも無ければその旨を返し（範囲は定まらないので入庫は名指さない）、境はあっても基準日より前の境が無ければ何も返さない（引く物が無い）。
  - 棚卸しの完了（`stocktake_service.rs`）: 要求に、窓で見せた判断材料を足す: 候補の全部の `{receiving_item_id, in_year}`（`next_year_choices`）、問屋の決まらない入庫の id（`next_year_unassigned_ids`。入庫〈`receiving_records`〉の id で、候補の明細〈`receiving_items`〉の id と混ぜない）、境のある問屋の有無（`next_year_cutoff_exists`）。順序は、`base_date` の検査 → #306 の拒否（`completion_blocked`、書込みなし）→ TX の中で求め直した 3 つとの一致（候補の id の集合、問屋の決まらない入庫の id の集合、有無。欠け・余り・重複・有無の違いは全部 `BizError::StocktakeGuard` の新しい `StocktakeRecoveryCode::NextYearChanged`〈`next_year_changed`、`targets` は空〉と「翌年の仕入れの確認内容が変わりました。一覧を読み直してから確定してください」〈3 つのどれが違っても同じ文で、理由で分けない〉、書込みなし）→ 評価数量・`next_year_quantity`（候補の無い品は 0）・`in_year` の明細を `stocktake_in_year_receivings` へ、を 1 つの TX で書く。0 で止める品・問屋の決まらない入庫・境のある問屋が無いことは完了を止めない。新しい code は `finite_enum_contract_tests.rs` の対にも足す。
  - 完了の後の差（`after_completion_diff`）: 基準日の時点の在庫と範囲の両端（`low`・`high`）のそれぞれから、定義の関数で今の記録と今の境から求め直した N(p)（`stocktake_in_year_receivings` の明細は除く）を引き、それぞれ `max(·, 0)` してから `valuation_quantity` と比べる（完了の後に翌年の分の入庫を取り消したときと、要再確認の品の範囲で偽の差を出さない。T6）。`AfterCompletionDiffItem` の表示の欄（`stock_at_base_date`・`_low`・`_high`）には N(p) を引いて 0 で止めた後の数を入れ、円の差（`valuation_diff_yen`・`_low_yen`・`_high_yen`）も同じ数から求める（列名は S6 の記録の詳細）。境を後で変えると差が出る（65 の説明の文）。`base_date` が NULL か `next_year_quantity` が NULL の完了済みの行は今のまま。
- S4 IO: `wholesalers` の CRUD、入庫の `slip_date`・`wholesaler_id` の読み書き（入庫の詳細と最近の一覧の読みにも）、翌年の候補と問屋の決まらない入庫を読む SQL（取り消していない入庫の明細 × 入庫の問屋の境）、`stocktake_items.next_year_quantity` と `stocktake_in_year_receivings` の書込みと読み。
- S5 CMD・登録・生成物: 問屋の command（一覧・作成・改名・境の変更）。`create_receiving` の要求に `slip_date`・`wholesaler_id`。棚卸しの翌年の分の読取り `preview_next_year_purchases(stocktake_id, base_date, initial_stock_choices, in_year_receiving_item_ids) -> NextYearPreview`（書込みなし。CMD が PC の今日を BIZ へ渡す。名は先例 `preview_stock_count_placement` に倣い、実装で 42 と揃える）。`complete_stocktake` に `next_year_choices: Vec<NextYearChoice { receiving_item_id, in_year }>`・`next_year_unassigned_ids: Vec<i64>`・`next_year_cutoff_exists: bool`（`initial_stock_choices` の隣）。回復型の code に `next_year_changed`（bindings の generated enum）。`StocktakeRecordDetail` の明細に `next_year_quantity`。新しい command は `src-tauri/src/lib.rs` の `collect_commands!`（bindings）と `generate_handler!`（実行時）の両方と、冒頭の CMD-01・CMD-10 の一覧の doc comment に登録し、`test_stocktake_cmd_req205_new_commands_registered` の期待の集合に読取りの command を足す（契約の変更）。`bash scripts/check-command-drift.sh` が一致。`src/lib/bindings.ts`・`docs/function-design/90-traceability.md` は作り直し。
- S6 UI:
  - 入庫の画面: 「伝票の日付」（既定は届いた日、違うときだけ直す。案内の文）と「問屋」（納品書の問屋を選ぶ。選ばなくても保存でき、O1-7 で名指す）。最近の入庫と入庫の詳細（65 §65.5）に問屋と伝票の日付（NULL は「—」と「届いた日と同じ」）。
  - 取引先の管理（UI-15）: 問屋の節（名前と「年内の境」。境は「この日までの伝票が年内」の文で示し、境なしは「境なし（届いた日で分けます）」。O1-4）。
  - 計数の画面（進行中の `/stocktake` の計数の欄の上、開始の直後と再開の時から数の保存の前に出る）: 「翌年請求の品も、別に置いた箱を含めて数えてください。評価額からはアプリが外します」（TD-1019）。
  - 完了の確認の窓（#306 の UI-10-D4。基準日は窓の中で選ぶ）: 窓を開くたび（保持している基準日と選択で。閉じている間に計数・精算・入庫が変わりうるので、同じ基準日でも前の応答を使わない）と、基準日を選ぶたびと、初期在庫か「年内の仕入れ」の選択を変えるたびに読取りの command を今の選択で呼び、読込み中・失敗（確定できず、再試行の button）・成功を出す。確定はその回の成功まで無効にする。応答は呼んだ順の番号で最後の呼出しのものだけを当て、成功も失敗もそれより前の応答は捨てる（`StocktakePage.tsx` の `previewSeqRef` と同じ手法）。成功では、翌年として外す明細の一覧（問屋・伝票の日付・商品・数量〈単位つき〉。無ければ「翌年として外す明細はありません」）と明細ごとの「年内の仕入れ」の選択（O1-6）、0 で止めた品の名指し（O1-5。最後の応答のとおりに出し、選択で消えれば消え、新しく当たれば出る）、問屋の決まらない入庫の名指し（`入庫記録 #ID` の詳細〈65 §65.5〉へのリンク・届いた日と、その下に明細ごとの商品・数量〈`formatStockDisplay` で単位つき〉と「このまま年内として確定できます。問屋が違うときは、入庫の記録を取り消し、問屋を選んで入れ直してください」）、境のある問屋が無いときの「年内の境のある問屋が登録されていません。翌年の請求の仕入れは評価額から外していません（取引先の管理で問屋と境を入れてください）」、O1-8 の「翌年請求の品も、別に置いた箱を含めて数えましたか。評価額からはアプリが外します。数えていない箱があれば、確定せずに窓を閉じ、数えてから確定してください」。完了が `next_year_changed` で拒まれたら、code で見分けて（文言で分岐しない）一覧を読み直し、残る明細の選択は残す。`入庫記録 #ID` のリンクで `/stocktake` を離れると、窓の基準日・初期在庫と年内の選択は残らない（#306 の page の state と同じ。戻ると基準日を選び直し、読取りは空の選択で呼ばれる。選択を残す形にはしない）。
  - 記録の詳細: 翌年の分（NULL と 0 は出さない）。完了の後の差の列名と説明の文は、明細の `next_year_quantity` が NULL でない完了（翌年の分が全部 0 の完了も）では「基準日の時点の在庫（翌年の分を除く）」、NULL の完了は今のまま（`base_date` が NULL なら「完了の時点の在庫」、あれば「基準日の時点の在庫」）。値は S3 の 0 で止めた後の数のまま。
- S7 docs の片付け（実装の PR に入れる）: backlog の「取引先の意味（D-075 (6) …）の見直し」の子の E の項目を済みの形に（発注の側は残す。TD-765 の B）。Plans の関門 17 の行を外す（G17 = (a)）。`docs/ACCEPTANCE_SCENARIO.md` の Step 4 の確定の手順に翌年の分の確かめ。[initial-load-runbook](../initial-load-runbook.md) の「今の事実」の取引先の行の隣に問屋の行（店が用意した問屋と締めの対応表〈TD-900〉を、Coordinator が取引先の管理の問屋の節に画面から入れる。取込みは無い。O1-4）。O1-8 の手順書の節: 店の年末の棚卸しの手順書は repo に無いので、店の PC 向けの現場の手順書（GitHub の Issue、AGENTS.md の Decision and Approval Boundaries）の年末の棚卸しの節に、計数の画面と同じ意味の「翌年請求の品も、別に置いた箱を含めて数える」を書く（Issue は外部書込みなので owner の承認で Coordinator が書く。年末の棚卸しの前）。
- 呼出し側・隣接 test（実装の run で `rg` で確かめて名指す）: `ReceivingCreateRequest { … }` と `create_receiving` の呼出し（BIZ・CMD の test、csv の cross-feature の test、frontend の入庫の test と fixture）、`CompleteStocktakeRequest { … }`（`base_date`・`initial_stock_choices` の隣）、`invalidation-contract.ts` と oracle。

並走の lane と重なる file の所有（Wave Operation。#306・#307・#311 は merge 済みで同期で取り込んだ。実装の時点の open の PR で確かめ直す）:

| file | 本 lane が持つ行・節 | 重なる lane |
|---|---|---|
| ADR の D6・D9・Consequences、35「完了」・§20.5・§20.5a の D3・§20.6a・§20.8 の INV-3、42、73、65、tracking の `stocktake_items`、`stocktake_service.rs`・`stocktake_repo.rs`・`stocktake_cmd.rs`・`StocktakePage.tsx`・`StocktakeRecordDetailPage.tsx` | 翌年の分の文と code（#306 の基準日の文と code の上に足す） | 実装の時点で確かめる |
| `src-tauri/src/lib.rs`、`docs/architecture/cmd-task-specs.md` | 新しい command の登録の行と表の行 | 走っている runtime の lane |
| `src-tauri/src/db/migration.rs`・`db/mod.rs`・`schema_v<N>.rs`、22 §3.1 と自分の節 | 自分の 1 件の登録と schema の file | 走っている migration の lane |
| `docs/decision-log.md` | 末尾の D-178 | 走っている lane |
| `docs/db-design/transaction-tables.md` | §4-5 の `receiving_records` の列 | 実装の時点で確かめる |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成物（取り込んだ後に作り直す） | 走っている runtime の lane の全部 |
| `docs/Plans.md`・`docs/backlog.md` | 関門 17 の行と、上の 2 つの backlog の項目の句 | ほかの関門の行・項目 |

Non-scope: 請求・支払いの記録、発注書、返品交換・振替・廃棄の翌年の扱い（翌年の請求は仕入れの入庫だけ）、Z004 と精算（#306 の O2）、問屋の一覧の取込み、問屋の統合、入庫の記録の編集。

## Acceptance Criteria

- AC1: `cd src-tauri && cargo test --lib` で T1〜T5・T13 が PASS（境の当日は年内・翌日は翌年、境 NULL・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫は引かない、`slip_date` が NULL は届いた日で読む、境は基準日の年で組む、0 で止める、O1-6 の選択どおり、境の `02-29` を拒む）。
- AC2: 基準日を選ぶと、完了を止める理由が無くても確定の前に翌年の分の一覧が出る。問屋の決まらない入庫・境のある問屋が無いこと・0 で止めた品は確認の窓に名指され、評価に黙って入らない（O1-7 は年内として入れて名指す）。0 で止めた品の名指しは窓の今の選択と、開き直した時の今の計数に追う。候補・名指した入庫・境のある問屋の有無が一覧の後に変わった完了は書かずに `next_year_changed` で拒む（`cd src-tauri && cargo test --lib` の T4・T9 と `npm test` の T12 が PASS）。
- AC3: 完了で明細の `next_year_quantity` と「年内の仕入れ」の明細が書かれ、確定の直後の参考の差は空。完了の後に翌年の分の入庫を取り消しても問屋の境を変えても、完了済みの評価額と `next_year_quantity` は変わらず、参考の差は S3 の定義どおり（T6・T7）。
- AC4: migration が空の DB と行のある直前の版の DB に当たり、既存の行の値を変えない（T8）。`migrations()` の連番の既存の test が PASS。
- AC5: 入庫の画面の伝票の日付と問屋が要求に入り、届いた日より後の伝票の日付は保存の前に止まる（問屋に依らない）。最近の入庫と入庫の詳細に問屋と伝票の日付が出る。取引先の管理で問屋と境を作り・直せる。計数の画面と確認の窓に O1-8 の案内の文が出て、確認の窓に翌年の分・O1-6 の選択が出て、記録の詳細に翌年の分が出る（T10・T11・T12、`npm test`）。
- AC6: 既存の test は、要求の field の追加と S5 の登録の期待の集合の他は期待値を変えずに全部 PASS する（`cd src-tauri && cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test`、`npm run typecheck && npm run lint && npm run format:check && npm test && npm run build`）。期待が変わる test は実装の run で `rg` で確かめて PR の差分で名指す。
- AC7: `cargo run --bin generate_bindings` の後の `src/lib/bindings.ts` の差分が S5 の点だけ。`bash scripts/check-command-drift.sh` が一致。`cargo run --bin generate_traceability -- --check` と `bash scripts/doc-consistency-check.sh`・`--target plan` が ERROR なし。
- AC8: mutation（M1〜M7）を 1 つずつ注入すると名指しの test が `cargo test --lib -- <test 名>` で exit 101（red）になり、戻すと exit 0。
- AC9: 「問屋（発注チャネル）は保持しない」の旧い判断が、archive・packet・過去の聞き取りの証拠の外の設計正本に残らない（`rg -n '問屋(（発注チャネル）)?は保持しない|問屋チャネルを保持しない|問屋チャネル' docs --glob '!docs/archive/**' --glob '!docs/plans/**' --glob '!docs/evidence/**'` が decision-log の D-075 の本文〈改めた記録として残す〉・D-078 の Revisit〈今も正しい〉・D-178 だけを返す）。

## Design Readiness

- 引用する設計正本（節まで）: ADR SPEC-STK-CNT-D3（窓）・D6・D7（取消）・D9・Consequences、35「完了」・§20.5・§20.5a（SPEC-STK-VAL-D3・D6）・§20.6a・§20.8、decision-log D-075 (6)・(7)、D-078 の Revisit、D-167（基準日）、D-170（届いた日）、master-tables §3、transaction-tables §4-5、61 UI-02-D7・D8・D11・§61.5、65 §65.5・§65.5b（取消）、73 UI-10-D4（確認の窓の基準日と初期在庫の選択）・§73.10、42 §22.5 の `complete_stocktake`・`preview_stock_count_placement`、cmd-task-specs の CMD-01・02・10、78 §78.1・SPEC-SUP-D3、30 §4.7、20 §2.5、31 §12.8、[initial-load-runbook](../initial-load-runbook.md) の取引先の行（一括では入れない）、project-memory の Store Premises Facts の棚卸しの行。#306 の packet の Scope の「基準日の時点の在庫の定義」。
- 必要な設計成果物: S1 の正本を updated in this PR（実装の PR の最初の commit）。新しい決定は D-178。
- plan にしかない durable な判断の昇格先: 翌年の分の定義と評価数量は ADR D6 と 35、問屋の置き場と D-075 (6) の改めは D-178 と master-tables、伝票の日付と入庫の問屋は transaction-tables と 61、O1-6 の選択の保存は tracking と 35、読取りの command は 42 と cmd-task-specs、O1-8 の案内は 73 と店の手順書、店の締めの事実は project-memory、受け入れた穴は ADR の Consequences。
- 店の事実（repo 外の回答台帳の要旨。問屋の名は書かない）: 締め日は 20 日と月末で、12 月も変わらない。現金・前払いは締め日なし（領収書の日付でその年）。20 日締めの問屋は伝票の日付 12/21 以降が翌年。発注の月の分を翌月に請求する問屋が 1 つあり（以下「翌月請求の問屋」）、12 月の発注分が 1 月の請求で翌年。見分けはどの問屋も伝票の日付（TD-916・917・926）。翌月請求の問屋の伝票の日付は発注日と「思われる」（Q-110。確かめは店へ送らない、TD-1015）。月末締めの問屋は、伝票と商品が 12/31 までに届けば年内（Q-111）。1 つのメーカーの品はいつも同じ問屋から仕入れ、違うのは問屋の廃業・権利譲渡と客の急ぎの緊急だけで年に 1 回あるかないか（Q-112。いずれも TD-963）。翌年請求の品は箱か種類ごとにまとめて置き、棚に出すかは場合による（Q-114、TD-1013）。問屋と締めの対応表は店が作る（TD-900）。
- 問屋の形と年内の境（この日付以前の伝票が年内）:

| 問屋の形 | 年内の境 | 根拠 |
|---|---|---|
| 20 日締め | 12-20 | TD-917 |
| 翌月請求の問屋 | 11-30（11 月の発注分まで年内） | 伝票の日付が発注日であること（Q-110 は「思われる」のまま。外れは O1-6 の窓で直す、TD-1015） |
| 月末締め | なし（NULL） | Q-111: 届いた日 ≤ 基準日で #306 が既に正しく分ける |
| 現金・前払い | なし（NULL） | 領収書の日付でその年。届いていれば棚にある |

- owner の決定（repo 外の回答台帳）:
  - O1-2 = (b)（TD-1008）: 新しい表 `wholesalers` と、入庫の 1 回ごとの `receiving_records.wholesaler_id`。入庫の画面で納品書の問屋を選ぶ（1 枚の納品書は 1 つの問屋から来る）。商品のメーカーに依らず、年に 1 回の別の問屋（Q-112 の例外）もそのまま入る。D-075 (6) の「問屋は持たない」を改める（D-178）。
  - O1-3 = (a)（TD-1008）: 入庫に「伝票の日付」の欄（`slip_date`、NULL を許す。既定は届いた日で、違うときだけ直す）。
  - O1-4 = (a)（TD-1008）: 取引先の管理（UI-15）に問屋の節（名前と年内の境）。初期投入では店が用意した表（TD-900）を見ながら Coordinator が入れ、取込みの機能は作らない。
  - O1-5 = (a)（TD-1008）: 引き算が在庫を超えたら 0 で止め、当たった品を確認の窓で名指す。
  - O1-6 = (a)（TD-1008）: 確認の窓の「翌年として外す明細」の一覧で、明細ごとに「年内の仕入れ（評価に入れる）」を選べる。選んだ明細は完了の TX で棚卸しに結んで残し（`stocktake_in_year_receivings`）、完了の後の差も使う。
  - O1-7 = (a)（TD-1008）: 問屋の決まらない入庫は、届いた日がいちばん早い境の翌日から基準日までの分を、確認の窓に名指し、年内として評価に入れる（完了は止めない）。直し方は入庫の記録の取消と、問屋を選んだ入れ直し（編集の経路は作らない）。境のある問屋が 1 つも無いときもその旨を窓に名指す（黙って入れない設計に戻す直し）。
  - O1-8 = (a)（TD-1014）: アプリの棚卸しでは翌年の分の品も全部数え、アプリが評価額から外す。計数の画面の計数の欄の上（TD-1019、2026-12-02）・確認の窓の文（73）・店の手順書で案内する（Scope の S1・S6・S7）。
  - O1-9 = (a)（TD-1009）: 境は基準日の年の月日として読み、境が基準日より前のときだけ当てる。
  - G17 = (a)（TD-999）: この lane は関門 17 の一部で、関門 17 はこの lane の merge で外す。同期した main の関門 17 の行は #306 の後も翌年の分（PR #316）を残しており、#306 の側の直しは要らない。
- 下書きからの見直し（店の答えによる）:
  - 外した物: 月末締めの問屋の境 12/31 の行と、月末締めについての店への問い（Q-111 で、届いた日 ≤ 基準日の #306 の判定だけで正しい。伝票の日付も見ない）。メーカーから問屋への対応（O1-2 = (b)）。
  - 小さくした物: 翌年の分を引く対象は 20 日締めと翌月請求の問屋の 2 つの形だけになった。境は問屋ごとの月日 1 つ（NULL = 境なし）で足り、締めの種類の型は持たない。月末締めの問屋は「境なし」で登録するか、登録しなければ O1-7 で名指される。
  - 新しく出た物: O1-6〜O1-9 と G17（上の owner の決定）。翌年の分を引く形は、店が翌年の分の品も数えることを前提にする（今の紙の棚卸しは数えない〈TD-053〉。数えない品を引くと二重に外れる）ので、O1-8 の案内を Scope に入れた。
- 絶対保証の例外と抜け道: 「翌年の請求の仕入れは評価に入らない」は、伝票の日付と問屋の入力を信じる（20 日締めで 12/20 以前の日付の伝票の品が 12/21 以降に届いたとき、伝票の日付を既定の届いた日のまま直さないと翌年とみなし、評価額が少なく出る。伝票の日付は届いた日以前なので、逆向きには外れない。窓の一覧で見つければ O1-6 で直せる）。翌年の分の品が年内に売れた分だけ、0 で止めても評価額が少なく出うる（O1-5、ADR の Consequences へ）。翌月請求の問屋の伝票の日付が発注日でなければ、11 月の発注で 12 月の日付の伝票の品を翌年とみなす（Q-110 は確かめない〈TD-1015〉。O1-6 で直す）。翌年の分の品を数え忘れると、引いた分だけ評価額が少なく出る（O1-8 の案内で塞ぐ。ADR の Consequences へ）。問屋を選ばなかった入庫は年内として入る（O1-7 で名指す）。完了の後に境を変えると、参考の差が今の境で出る（評価額は変わらない。65 の文）。入庫の fingerprint に新しい欄を入れても、旧い版で作った入庫を同じ key で新しい版に再送することは起きない: 入庫の画面は再送用の key を永続化・復元せず、再起動のときに新しく作る（`src/features/receiving/ReceivingPage.tsx:130`）。
- 延期した design gap: なし（翌年の分の wire は S3・S5 で決めた。完了の後の差は今の記録と今の境からの求め直しに決めた）。
- 判定: ready。owner の決定（TD-999・1008・1009・1014・1015・1019）と店の答え（TD-963・1013）は済み。計画の review に出せる。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 評価数量（翌年の分） | ADR D6、35「完了」・§20.5・§20.5a D3・§20.8 INV-3 | S3（1 つの関数） | T1〜T3 | L3-3 |
| SPEC-STK-CNT-D6 完了の確認（読取り・翌年の分・名指し・O1-6・O1-8 の案内・`next_year_changed`） | ADR D6、35、40 の回復型、42 §22.5、73 UI-10-D4・§73.10 | S3・S5・S6 | T4・T9・T12 | L3-3 |
| O1-6 の選択の保存 | tracking `stocktake_in_year_receivings`、35 | S2〜S4 | T4・T6 | 非対象 |
| SPEC-STK-CNT-D6 完了の後の差 | ADR D6、35 §20.6a、65 | S3・S6 | T6 | L3-4 |
| SPEC-STK-VAL-D6 非遡及 | 35 §20.5a | 変えない（`next_year_quantity` を凍結） | T7 | 非対象 |
| SPEC-STK-CNT-D3 窓・D7 取消 | ADR D3・D7 | 変えない（取り消した入庫は引かない） | T2 | 非対象 |
| SPEC-STK-CNT-D9 保存の形 | ADR D9、tracking | S2・S4 | T8、`seed_reset_req205_clears_stock_counts` | 非対象 |
| D-075 (6) の改め・D-178 | decision-log、master-tables §3、77・78 | S1・S2 | T8、AC9 の rg | 非対象（docs） |
| D-075 (7) 取引先の漸進補完 | decision-log、initial-load-runbook | 変えない | — | 非対象 |
| `wholesalers` の作成・改名・境（REQ-108、S1 で足す） | master-tables（新しい節）、78、30 §4.7、20 §2.5、40 | S2〜S6 | T13・T10 | L3-1 |
| SPEC-SUP-D3 名前の検査 | 78、master-tables §3 | S3（問屋の名前は D3 と同じ検査） | T13 | 非対象 |
| REQ-201 入庫の伝票の日付と問屋 | 61 UI-02-D7 の隣・D11・§61.4・§61.5、65 §65.5、44、31 | S3・S5・S6 | T5・T11 | L3-2 |
| UI-02-D8・31 §12.8 fingerprint | 61、31 | S3（`slip_date`・`wholesaler_id` を fingerprint に入れる） | T5 | 非対象 |
| D-170 届いた日 | 61 冒頭、ADR Consequences | 変えない（届いた日 ≤ 基準日の判定は #306） | T2 | 非対象 |
| command の登録（CMD-01・02・10） | 40・42・44、cmd-task-specs、`lib.rs` | S5 | T9、`test_stocktake_cmd_req205_new_commands_registered`、`check-command-drift.sh` | 非対象 |
| MNT-03 の新しい節 | 22 | S2 | T8、連番の既存の test | 非対象 |
| D-052 invalidation（問屋・入庫・棚卸し） | UI_TECH_STACK、`invalidation-contract.ts` | S6 | 既存の oracle と新しい行 | 非対象 |
| 65 入庫の詳細・棚卸し詳細 | 65 §65.5・棚卸し詳細 | S6 | T11・T12 | L3-2・L3-4 |
| O1-8 の手順書の節 | 店の現場の手順書（Issue） | S7 | — | 非対象（owner の承認で Coordinator が書く） |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D6 評価数量 | 境の当日の伝票が外れる／翌日が入る | unit | T1 `test_complete_stocktake_req205_next_year_cutoff_boundary` | 境の比べが `>=`（M1） |
| D6 評価数量 | 境なし・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫を引く | unit | T2 `test_complete_stocktake_req205_next_year_skips_null_voided_and_after_base` | 取り消した入庫も引く（M2）・届いた日を見ない（M3） |
| D6 評価数量 | `slip_date` が NULL の入庫を外す／届いた日で読まない、境を完了の日の年で組む（前年の 12-31 を基準日に 1 月に完了する） | unit | T3 `test_complete_stocktake_req205_next_year_slip_date_fallback_and_cutoff_year` | NULL を境の前とみなす・境を完了の日の年で組む（M4） |
| 完了の確認 | 0 を下回る、問屋の決まらない入庫・境のある問屋が無いことを黙って入れる、O1-6 の選択が効かない・残らない、読取りが初期在庫・年内の選択を見ずに 0 で止める品を返す、一覧の後に増えた・消えた候補で確定する、候補は同じで問屋の決まらない入庫が増えたか境のある問屋の有無が変わったまま確定する、その拒否が `next_year_changed` でないか書く | unit | T4 `test_complete_stocktake_req205_next_year_clamp_unassigned_and_choice` | 0 で止めない・名指しを返さない・選択を見ない（M5）・選択を書かない・id の集合と有無を比べない |
| 入庫の入力の検査 | 伝票の日付が届いた日より後（問屋に依らない）、無い問屋の id、`slip_date`・`wholesaler_id` の違う再送を同じ key で受ける | unit | T5 `test_create_receiving_req201_slip_date_and_wholesaler` | 検査が無い・fingerprint に `slip_date`・`wholesaler_id` が無い |
| 完了の後の差 | 確定の直後に差が出る（選んだ明細をまた引く）、完了の後に翌年の分の入庫を取り消すと偽の差が出る、同じ品の候補 A・B（各 2、基準日の在庫 8）で A を年内にして A を取り消すと −2、B を年内にして A を取り消すと 0 にならない、翌年の分を引かずに比べる、要再確認の品（範囲つき）で範囲の両端から N(p) を引かずに偽の差が出る | unit | T6 `test_get_stocktake_record_req206_after_completion_diff_with_next_year`（表示の 3 つの欄 `stock_at_base_date`・`_low`・`_high` と円の差が N(p) を引いて 0 で止めた後の数とそれからの差であることも確かめる） | 差の計算で N(p) を引かない（M6）・保存した選択を見ない（M7）・表示の欄に引く前の数を入れる |
| VAL-D6 | 完了の後の取消・境の変更で `valuation_quantity`・`next_year_quantity`・総額が変わる、NULL の旧記録が変わる、在庫 < N(p) の品（在庫 2・N(p) 3）で `next_year_quantity` が 3 でない | unit | T7 `test_get_stocktake_record_req206_next_year_frozen_and_null_unchanged` | 読取りで求め直した値を保存の値として返す・0 で止めた後の数を残す |
| D9・MNT-03 | 既存の行が変わる・空の DB で当たらない | unit | T8 `migration_v<N>_adds_wholesalers_and_next_year` | 列・表の定義が違う・値を埋める |
| D9 デモの再投入 | 年内の選択の行があるデモ DB の `--reset` が外部キーで失敗する | integration | 既存の `seed_reset_req205_clears_stock_counts`（`src-tauri/tests/seed_test.rs`）に選択の行を足す | `delete_all` の並びで子の表が両親の表より後 |
| wire・登録 | 読取りの応答・`next_year_choices`・詳細の `next_year_quantity` が wire に無い、CMD が `next_year_unassigned_ids` を空に、`next_year_cutoff_exists` を既定値にして BIZ へ渡す（非空の入庫の id 列と実際の有無を CMD 経由で渡し、BIZ の照合まで届くことを確かめる）、完了を止める理由が無いと一覧を返さない、読取りが書く、command が実行時に登録されていない | unit | T9 `test_complete_stocktake_cmd_req205_next_year_wire` と既存の登録の test | 引数名・形が設計と違う・CMD が 2 つの値を落とす・`generate_handler!` に無い |
| 問屋の入力の検査 | 境の月日の誤り（`02-29`・`13-01`・形）、名前の空・重複 | unit | T13 `test_wholesaler_req108_name_and_cutoff_validation` | 検査が無い・`02-29` を通す |
| UI-15 | 問屋を作れない・境を直せない・誤りがその場に出ない | component | T10 `SupplierManagementPage.test.tsx` の問屋の test（名に REQ-108） | 節が無い・error を出さない |
| UI-02 | 伝票の日付と問屋が要求に入らない、届いた日より後で保存できる、既定が届いた日でない、最近の入庫に問屋・伝票の日付が出ない、届いた日・商品・数量が同じ問屋未選択の 2 件の入庫で、確認の窓の名指しから意図した id の `入庫記録 #ID` の詳細を開けず、その詳細に問屋・伝票の日付が出ない、問屋未選択の 1 枚に個数の品 2 と長さの品 130（cm）を入れると、窓の同じ `入庫記録 #ID` の下に「2 個」「1.3 m」と出ない | component | T11 `ReceivingPage.test.tsx`・`OtherRecordDetailPages.test.tsx`・`StocktakePage.test.tsx` の伝票の日付と問屋の test（名に REQ-201） | 欄を送らない・検査が無い・表示しない・名指しのリンクが id を持たない・名指しに単位が無い |
| 73・65 | 計数の欄の上の O1-8 の案内が開始の直後・再開の時に出ない、拒否の理由が無くても確定の前に一覧が出ない、読取りの失敗で確定できる・再試行できない、基準日を変えた後に前の応答・選択を使う、基準日を A→B→A と選び最初の A の応答（成功・失敗の両方）が最後に届くとそれを当てる、確認の窓に名指し・O1-8 の案内が出ない、年内の選択で 0 で止めた品の名指しが消えない・初期在庫の選択で新しく当たる品が名指されない、窓を閉じて計数を直してから同じ基準日で開き直すと名指しが入れ替わらない（翌年の候補 3・在庫 4 で名指し無し → 閉じて 2 に数え直す → 同じ日で開くとその品が名指される。逆向きに消える向きも）・開き直した回の読取りの成功の前に確定できる、`入庫記録 #ID` のリンクで移って戻った後の読取りが空の選択で呼ばれない、選択が要求に入らない、`next_year_changed` の拒否で一覧を読み直さない（code で確かめる。文言で分岐しない）、記録の詳細に翌年の分が出ない（NULL・0 の記録には出ない）、`next_year_quantity` が NULL でない完了（全部 0 も）の完了の後の差の列名・説明の文が「基準日の時点の在庫（翌年の分を除く）」でない、NULL の完了の列名・説明の文（「基準日の時点の在庫」・`base_date` NULL の「完了の時点の在庫」）が変わる | component | T12 `StocktakePage.test.tsx`・`StocktakeRecordDetailPage.test.tsx` の翌年の分の test | 表示を足さない・選択を送らない・呼出しの順番で応答を選ばない・選択の変更や窓を開くことで読み直さない・NULL で切り替えない・列名を `base_date` の有無だけで選ぶ |

状態の遷移（T11・T12）: 入庫の画面は既定（伝票の日付 = 届いた日、問屋は未選択）→ 届いた日を変えると、直していない伝票の日付も追う（直した後は追わない）→ 保存中 → 成功／validation の失敗（入力を保持）。確認の窓は開く → 基準日を選ぶ（#306）→ 翌年の分を読込み中（確定できない）→ 一覧と名指しと O1-8 の案内／読取りの失敗（確定できない、再試行）→ O1-6 か初期在庫の選択（一覧を読み直し、0 で止めた品の名指しを入れ替える）→ 確定 → 成功／`completion_blocked`（#306 の理由。選択は同じ棚卸しと基準日の組で残す）／`next_year_changed`（一覧を読み直し、残る明細の選択は残す）→ 再試行。基準日を変えると一覧を読み直し、前の基準日の応答と O1-6 の選択は使わない（#306 の初期在庫の選択と同じ）。窓を閉じて開き直すと、同じ基準日でも保持している選択で読み直し（読込み中で確定できない）、名指しを入れ替える。`入庫記録 #ID` のリンクで移って戻ると、基準日と選択は残らず、基準日を選ぶと空の選択で読む。

mutation（実装の run で 1 つずつ注入して red を確かめ、戻す）: M1 境の比べを `>=` にする → T1。M2 取り消した入庫も引く → T2。M3 届いた日を見ずに引く → T2。M4 境を基準日の年でなく完了の日の年で組む → T3。M5 O1-6 の選択を無視する → T4。M6 完了の後の差で N(p) を引かない → T6。M7 完了の後の差で保存した「年内の仕入れ」の明細を除かない → T6。

## L3

DB は空の DB から始め、#306 の L3 と同じく同期の後の head の build で作った DB だけを使う。日付は L3 の日に合わせ、基準日 = 昨日、計数日 = 一昨日（#306 の L3 と同じ）、境は「一昨日」の月日にした問屋を作る（実際の 12-20 を待たずに境の前後を作る。境は基準日の年の月日として読むので、基準日と境の日が年をまたぐ 1 月 2 日には L3 をしない。閏年の 3 月 2 日は一昨日が `02-29` で境に使えないので、境と L3-2 の「伝票の日付 = 一昨日」を `02-28` にする。昨日の `03-01` は境の後のまま）。精算の fixture は #306 の L3 と同じ合成の Z004（layout A、CP932・CRLF）の 1〜3 本目（計数日の前日・計数日・基準日）で、完了の条件 1 を解く。問屋の名は合成の名（例: 「問屋 A」）。

- L3-1 取引先の管理 / 問屋「問屋 A」を境「一昨日」で、「問屋 B」を境なしで作り、問屋 A の境を空にしてから戻す / 一覧に 2 つの問屋と境が出て、境なしは「境なし（届いた日で分けます）」の文で示される。
- L3-2 入庫の画面 / 商品 A を届いた日 = 昨日・伝票の日付 = 昨日・問屋 A で 3 個、届いた日 = 昨日・伝票の日付 = 一昨日・問屋 A で 2 個、届いた日 = 昨日・問屋 B で 1 個、届いた日 = 昨日・問屋を選ばずに 1 個入れる。伝票の日付に明日を打つ / 明日は保存できず理由が出る。4 本とも保存でき、最近の入庫に問屋と伝票の日付が出る。
- L3-3 棚卸しの画面 / 開始の直後に計数の欄の上を見る。商品 A を一昨日の日付で数えて保存し、「棚卸しを確定する」から基準日 = 昨日を選ぶ（12/31 以外の確認を入れる） / 計数の欄の上に O1-8 の案内の文が出る。確認の窓に O1-8 の案内の文と、「翌年として外す明細」として問屋 A・伝票の日付 = 昨日・商品 A・3 個だけが出て（伝票の日付 = 一昨日の 2 個と問屋 B の 1 個は出ない）、問屋を選ばなかった 1 個が直し方の文と名指され、その `入庫記録 #ID` から開いた詳細に問屋「—」と伝票の日付が出る。確定すると総額が 3 個の分だけ少ない。
- L3-4 棚卸しの記録の詳細 / 確定の後に、L3-2 の 3 個の入庫を取り消す / 記録の詳細に商品 A の翌年の分 3 が出て、総額は変わらず、参考の差は出ない（S3 の求め直しの形）。
