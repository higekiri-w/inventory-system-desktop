# Plan Packet: 棚卸しの評価額から翌年の仕入れを問屋の締め日で外す（関門 17 の O1 の E）

起票: 2026-11-30（起点 `2e688957`）。出所は棚卸しの基準日の packet（PR #306 の branch の `docs/plans/2026-11-24-stocktake-base-date.md`、`Plan Commit` は `e624336d`。#306 の merge の前は main に無いので link にしない）の O1 と、[backlog](../backlog.md) の「取引先の意味（D-075 (6)「suppliers = メーカー/ブランド、問屋は持たない」）の見直し」。owner の決定（repo 外の回答台帳）: 向きは E（問屋の締め日から翌年の仕入れを自動で分ける、TD-898）、lane の分け方は O1-1 = (a)（E は #306 の次の lane で、O1-2〜O1-5 はこの lane で決める、TD-929）。店の答えは TD-916・917・926（Q-109）と TD-963（Q-110〜Q-112、2026-11-30）。decision-log の番号は D-178（予約。D-167〜D-177 は走っている lane が使う）。下書きは #306 の packet の前の版（`aa29a2da` の O1 の段）で、店の答えで見直した差は Design Readiness の「下書きからの見直し」。実装は #306 の merge の後（この lane は #306 の `stocktakes.base_date` と「基準日の時点の在庫」の関数の上に足す）。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「DB・migration」（新しい表 `wholesalers` と、`receiving_records`・`stocktake_items` と O1-2 の答えにより `suppliers` への `ADD COLUMN`）、「Tauri command の DTO」（入庫の作成・取引先の管理・棚卸しの完了と記録の詳細）、「状態を持つ画面・operator の業務の流れ」（入庫の画面・取引先の管理・完了の確認の窓）に当たる。R4 には当たらないと判断した: migration は `CREATE TABLE` と `ADD COLUMN` だけで、行のある表を作り直さず既存の値を変えない（先例は #306 と v15 の R3。R4 にした v9・v11 は行のある表の作り直し）。変わる数字はこの版より後に完了する棚卸しの評価額だけで、完了済みの評価額は書き換えない（SPEC-STK-VAL-D6）。本番の DB は無い（[project-memory](../project-memory.md)）。計画の review で表の作り直しが要ると分かれば R4 へ上げる。

## Goal

Goal Invariant:

### 最小完了条件

- 基準日（店は大晦日）で棚卸しを完了すると、届いた日が基準日以前でも、締め日のある問屋の伝票の日付がその問屋の年内の境より後の入庫（翌年の請求になる仕入れ）の数量が、評価額から外れる。締め日の無い問屋（月末締め・現金・前払い）の入庫は、基準日で分ける（#306）だけで、ここでは外さない。
- 外した分（翌年の分）は、完了の確認の窓と棚卸しの記録の詳細に品ごとの数量で出る。問屋が決まらず外すか決められない入庫は、黙って評価に入れず、確認の窓で名指す（O1-7）。

### 失敗定義

- 境の当日以前の伝票の日付の入庫が外れる、または境より後の入庫が評価に入る。
- 締め日の無い問屋の入庫、取り消した入庫、届いた日が基準日より後の入庫（#306 で既に外れる）が、ここで引かれる。
- 問屋の決まらない入庫を、知らせずに評価に入れる。
- 完了の後に入庫を取り消すか問屋の設定を変えると、完了済みの評価額・凍結した翌年の分が変わる（SPEC-STK-VAL-D6）。
- 基準日が NULL の完了済みの棚卸し（#306 より前）と、この版より前に完了した棚卸しの記録の詳細の値が変わる。

### 非目的

- 発注・請求・支払いの管理（問屋ごとの請求額、締めの集計）。
- 商品に注文先を持たせる発注書の分け方（backlog の「取引先の意味（D-075 (6) …）の見直し」の発注の側。O1-2 で選ぶ置き場がその土台になりうるが、この lane は年末の評価に要る分だけ）。
- 基準日の入力・精算の境目（#306 の範囲）。
- 締めの種類を型として持つこと（年内の境の月日 1 つで表す。Design Readiness）。

## Scope

O1-2〜O1-9 の答え（Design Readiness）で形が変わる所は「（O1-n）」と書く。下は推奨（candidate）の形で、答えが違えば計画の review の前に Scope 以下を直す。

翌年の分の定義（S1 で ADR D6 と 35 に書く）: 基準日 B の棚卸しで、商品 p の翌年の分 N(p) は、取り消していない入庫の明細のうち、p の明細で、届いた日（`receiving_date`）が B 以前、伝票の日付（`slip_date`、NULL なら届いた日。O1-3）が、その入庫の問屋（O1-2）の年内の境（B の年の月日。NULL なら境なし）より後で、かつその境が B より前のものの数量の和。評価数量は `max(基準日の時点の在庫 − N(p), 0)`（O1-5）。確認の窓で店が「年内の仕入れ」と選んだ明細（O1-6）は N(p) に入れない。

- S1 設計正本（実装より前の commit）: decision-log に D-178（D-075 (6) の「問屋は持たない」を改める。O1-2〜O1-9 の答え。末尾の追記）。ADR [stocktake-count-placement](../adr/2026-10-16-stocktake-count-placement.md) の SPEC-STK-CNT-D6（評価数量・完了の確認・完了の後の差）・D9・Consequences（O1-5 の近似と、例外の受け入れた穴）。[35](../function-design/35-biz-stocktake-service.md) の「完了」・§20.5・§20.6a。[master-tables](../db-design/master-tables.md) §3 `suppliers` の役割と「問屋チャネルを保持しない」の設計意図（O1-2）と新しい `wholesalers` の節。[transaction-tables](../db-design/transaction-tables.md) §4-5 `receiving_records`（`slip_date`、O1-2 (b) なら `wholesaler_id`）。[tracking](../db-design/tracking-system-tables.md) の `stocktake_items`（`next_year_quantity`）。[22](../function-design/22-mnt-migration.md) の §3.1 と新しい節。[31](../function-design/31-biz-inventory-service.md) の入庫と §12.8 の fingerprint（`slip_date` を入れる）、[44](../function-design/44-cmd-inventory.md) の `create_receiving`。[61](../function-design/61-ui-receiving.md) の UI-02-D7 の隣と §61.4・§61.5（伝票の日付の欄、O1-2 (b) なら問屋の欄）。[78](../function-design/78-ui-supplier-management.md)（問屋の一覧と境、O1-2 (a) ならメーカーごとの問屋。§78.1 の「問屋チャネル … 扱わない」を改める）と [40](../function-design/40-cmd-product.md) の取引先の command（SPEC-SUP-D4 の統合で `wholesaler_id` をどう残すか、O1-2 (a) のとき）。[42](../function-design/42-cmd-sales-stocktake.md)・[73](../function-design/73-ui-stocktake.md)（確認の窓の翌年の分と名指し）・[65](../function-design/65-inventory-record-traceability.md)（棚卸し詳細の翌年の分）。D-052 の invalidation の新しい行（問屋の作成・改名・境の変更）。[project-memory](../project-memory.md) の Store Premises Facts の棚卸しの行に締めの事実（TD-916・917・926・963 の要旨。問屋の名は書かない）。
- S2 migration（`schema_v<N>.rs`、版は 22 §21 の規則で実装の時点の `origin/main` の最大 + 1。#306・#307 の後）: `CREATE TABLE wholesalers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, year_end_cutoff TEXT CHECK (… 'MM-DD' の形 …), created_at TEXT NOT NULL, updated_at TEXT)`、`ALTER TABLE receiving_records ADD COLUMN slip_date TEXT`（O1-3）、O1-2 (b) なら `ALTER TABLE receiving_records ADD COLUMN wholesaler_id INTEGER REFERENCES wholesalers(id)`、(a) なら `ALTER TABLE suppliers ADD COLUMN wholesaler_id INTEGER REFERENCES wholesalers(id)`、`ALTER TABLE stocktake_items ADD COLUMN next_year_quantity INTEGER`（NULL は「この版より前の完了」）。どれも NULL を許し、既存の行は NULL のまま。
- S3 BIZ: 問屋の作成・改名・境の変更（名前の trim・空・重複は SPEC-SUP-D3 と同じ検査、境は月日の暦の検査）。入庫の作成に `slip_date`（届いた日以前、形と暦の検査。fingerprint に入れる）と O1-2 (b) の `wholesaler_id`。棚卸しの完了（`stocktake_service.rs`）: 上の定義の N(p) を TX の中で求め、評価数量に当て、明細の `next_year_quantity` に書く。問屋の決まらない入庫（O1-7）と、引き算で 0 を下回った品（O1-5）を `completion_blocked` でなく確認の窓へ返す形（S1 で 40 の hint の形を決める）。完了の後の差（`after_completion_diff`）は、基準日の時点の在庫から同じ定義で今の記録から求め直した N(p) を引いて `valuation_quantity` と比べる（完了の後に翌年の分の入庫を取り消したときに偽の差を出さない。S1 で決め、T6 で確かめる）。`base_date` が NULL か `next_year_quantity` が NULL の完了済みの行は今のまま。
- S4 IO: `wholesalers` の CRUD、入庫の `slip_date`（と (b) の `wholesaler_id`）の読み書き、翌年の分の候補を読む SQL（取り消していない入庫の明細 × 問屋の境）、`stocktake_items.next_year_quantity` の書込みと記録の詳細の読み。
- S5 CMD と生成物: 問屋の command（一覧・作成・改名・境の変更。O1-2 (a) ならメーカーへの割当て）、`create_receiving` の要求に `slip_date`（(b) なら `wholesaler_id`）、`complete_stocktake` の要求に O1-6 の選択、確認の窓に出す翌年の分の読み（S1 で既存の command に足すか決める）、`StocktakeRecordDetail` の明細に `next_year_quantity`。`src/lib/bindings.ts`・`docs/function-design/90-traceability.md` は作り直し。
- S6 UI: 入庫の画面に「伝票の日付」（既定は届いた日、違うときだけ直す。案内の文）と (b) の「問屋」。取引先の管理（UI-15）に問屋の節（名前と「年内の境」。境は「この日までの伝票が年内」の文で示す。O1-4）。完了の確認の窓に翌年として外す明細の一覧（問屋・伝票の日付・商品・数量）と、問屋の決まらない入庫の名指し（O1-7）、0 で止めた品の名指し（O1-5）、O1-6 の選択。記録の詳細に翌年の分。
- S7 docs の片付け（実装の PR に入れる）: backlog の「取引先の意味（D-075 (6) …）の見直し」を、年末の評価の分が済んだ形に（発注の側は残す。TD-765 の B）。Plans の関門 17 の行（G17 の答えによる）。`docs/ACCEPTANCE_SCENARIO.md` の棚卸しの確定の手順に翌年の分の確かめ。
- 呼出し側・隣接 test（実装の run で `rg` で確かめて名指す）: `ReceivingCreateRequest { … }` と `create_receiving` の呼出し（BIZ・CMD の test、csv の cross-feature の test、frontend の入庫の test と fixture）、`CompleteStocktakeRequest { … }`（#306 が足す `base_date` の隣）、取引先の統合の test（(a) のとき）、`invalidation-contract.ts` と oracle。

並走の lane と重なる file の所有（Wave Operation）:

| file | 本 lane が持つ行・節 | 重なる lane |
|---|---|---|
| ADR の D6・D9・Consequences、35「完了」・§20.5・§20.6a、42、73、65、tracking の `stocktake_items`、`stocktake_service.rs`・`stocktake_repo.rs`・`StocktakePage.tsx`・`StocktakeRecordDetailPage.tsx` | 翌年の分の文と code（#306 の基準日の文と code の上に足す） | #306（先に merge。この lane は #306 の merge の後に実装を始める） |
| `src-tauri/src/db/migration.rs`・`db/mod.rs`・`schema_v<N>.rs`、22 §3.1 と自分の節 | 自分の 1 件の登録と schema の file | #306・#307・#311 |
| `docs/decision-log.md` | 末尾の D-178 | D-167〜D-177 の lane |
| `docs/db-design/transaction-tables.md` | §4-5 の `receiving_records` の列 | #306（`stocktakes` の側。節が違う） |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成物（取り込んだ後に作り直す） | 走っている runtime の lane の全部 |
| `docs/Plans.md`・`docs/backlog.md` | 関門 17 の行の翌年の分の句と、上の 2 つの backlog の項目の句 | #306（関門 17 の行と「棚卸しの基準日の runtime」）、#311（関門 3 の段） |

Non-scope: 請求・支払いの記録、発注書、返品交換・振替・廃棄の翌年の扱い（翌年の請求は仕入れの入庫だけ）、締めの無い問屋の伝票の日付の検査、Z004 と精算（#306 の O2）。

## Acceptance Criteria

- AC1: `cd src-tauri && cargo test --lib` で T1〜T5 が PASS（境の当日は年内・翌日は翌年、境 NULL・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫は引かない、`slip_date` が NULL は届いた日で読む、0 で止める、O1-6 の選択どおり）。
- AC2: 問屋の決まらない入庫と 0 で止めた品は、完了の確認の窓に名指され、評価に黙って入らない（O1-7 の答えの形。`cd src-tauri && cargo test --lib` の T4・T9 と `npm test` の T12 が PASS）。
- AC3: 完了で明細の `next_year_quantity` が書かれ、完了の後に翌年の分の入庫を取り消しても問屋の境を変えても、完了済みの評価額と `next_year_quantity` は変わらず、参考の差は S3 の定義どおり（T6・T7）。
- AC4: migration が空の DB と行のある直前の版の DB に当たり、既存の行の値を変えない（T8）。`migrations()` の連番の既存の test が PASS。
- AC5: 入庫の画面の伝票の日付（と (b) の問屋）が要求に入り、届いた日より後の伝票の日付は保存の前に止まる。取引先の管理で問屋と境を作り・直せる。確認の窓と記録の詳細に翌年の分が出る（T10・T11・T12、`npm test`）。
- AC6: 既存の test は、要求の field の追加の他は期待値を変えずに全部 PASS する（`cd src-tauri && cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test`、`npm run typecheck && npm run lint && npm run format:check && npm test && npm run build`）。期待が変わる test は実装の run で `rg` で確かめて PR の差分で名指す。
- AC7: `cargo run --bin generate_bindings` の後の `src/lib/bindings.ts` の差分が S5 の点だけ。`cargo run --bin generate_traceability -- --check` と `bash scripts/doc-consistency-check.sh`・`--target plan` が ERROR なし。
- AC8: mutation（M1〜M6）を 1 つずつ注入すると名指しの test が `cargo test --lib -- <test 名>` で exit 101（red）になり、戻すと exit 0。
- AC9: 「問屋（発注チャネル）は保持しない」の旧い文が、`docs/archive`・merge 済みの packet の外の設計正本に残らない（`rg -n '問屋(（発注チャネル）)?は保持しない|問屋チャネルを保持しない|問屋チャネル' docs --glob '!docs/archive/**' --glob '!docs/plans/**'` が D-075 の本文〈改めた記録として残す〉と D-178 だけを返す）。

## Design Readiness

- 引用する設計正本（節まで）: ADR SPEC-STK-CNT-D3（窓）・D6・D7（取消）・D9・Consequences、35「完了」・§20.5・§20.5a（SPEC-STK-VAL-D6）・§20.6a、decision-log D-075 (6)・(7)、D-170（届いた日）、master-tables §3、transaction-tables §4-5、61 UI-02-D7・D8・§61.5、78 §78.1・SPEC-SUP-D3・D4、31 §12.8、[initial-load-runbook](../initial-load-runbook.md) の取引先の行（一括では入れない）、project-memory の Store Premises Facts の棚卸しの行。#306 の packet の Scope の「基準日の時点の在庫の定義」。
- 必要な設計成果物: S1 の正本を updated in this PR（実装の PR の最初の commit）。新しい決定は D-178。
- plan にしかない durable な判断の昇格先: 翌年の分の定義と評価数量は ADR D6 と 35、問屋の置き場と D-075 (6) の改めは D-178 と master-tables、伝票の日付は transaction-tables と 61、店の締めの事実は project-memory、受け入れた穴は ADR の Consequences。
- 店の事実（repo 外の回答台帳の要旨。問屋の名は書かない）: 締め日は 20 日と月末で、12 月も変わらない。現金・前払いは締め日なし（領収書の日付でその年）。20 日締めの問屋は伝票の日付 12/21 以降が翌年。発注の月の分を翌月に請求する問屋が 1 つあり（以下「翌月請求の問屋」）、12 月の発注分が 1 月の請求で翌年。見分けはどの問屋も伝票の日付（TD-916・917・926）。翌月請求の問屋の伝票の日付は発注日と「思われる」（Q-110、確定でない）。月末締めの問屋は、伝票と商品が 12/31 までに届けば年内（Q-111）。1 つのメーカーの品はいつも同じ問屋から仕入れ、違うのは問屋の廃業・権利譲渡と客の急ぎの緊急だけで年に 1 回あるかないか（Q-112。いずれも TD-963）。
- 問屋の形と年内の境（この日付以前の伝票が年内）:

| 問屋の形 | 年内の境 | 根拠・未確かめ |
|---|---|---|
| 20 日締め | 12-20 | TD-917 |
| 翌月請求の問屋 | 11-30（11 月の発注分まで年内） | 伝票の日付が発注日であること（Q-110 は「思われる」。precondition） |
| 月末締め | なし（NULL） | Q-111: 届いた日 ≤ 基準日で #306 が既に正しく分ける |
| 現金・前払い | なし（NULL） | 領収書の日付でその年。届いていれば棚にある |

- 下書きからの見直し（店の答えによる）:
  - 外した物: 月末締めの問屋の境 12/31 の行と、月末締めについての店への問い 2（Q-111 で、届いた日 ≤ 基準日の #306 の判定だけで正しい。伝票の日付も見ない）。O1-1（TD-929 で決定）。店への問い 3（Q-112 で答えが出た）。
  - 小さくした物: 翌年の分を引く対象は 20 日締めと翌月請求の問屋の 2 つの形だけになった。境は問屋ごとの月日 1 つ（NULL = 境なし）のままで足り、締めの種類の型も、月末締めの問屋を登録する要も無い（O1-7 の (b) を選ばない限り）。下書きの `wholesalers` の形は残すが、月末締めは「境なし」に入れるだけになる。
  - 新しく出た物: O1-2 (a) の前提はメーカーと問屋の対応（Q-112 で成り立つ）だけでなく、商品にメーカー（`products.supplier_id`）が入っていることにも依る。初期投入は取引先を一括で入れない（initial-load-runbook、D-075 (7)）ので、導入の時点でほとんどの商品のメーカーが NULL になり、(a) ではほとんどの入庫の問屋が決まらない。これで O1-2 の推奨を (b) に変えた（下の表）。また、翌年の分を引く形は、店が翌年の分の品も棚で数えることを前提にする（今の紙の棚卸しは数えない〈TD-053〉。数えない品を引くと二重に外れる。O1-8）。関門 17 の閉じ方（G17）。
- 絶対保証の例外と抜け道: 「翌年の請求の仕入れは評価に入らない」は、伝票の日付と問屋の入力を信じる（20 日締めで 12/20 以前の日付の伝票の品が 12/21 以降に届いたとき、伝票の日付を既定の届いた日のまま直さないと翌年とみなし、評価額が少なく出る。伝票の日付は届いた日以前なので、逆向きには外れない）。翌年の分の品が年内に売れた分だけ、0 で止めても評価額が少なく出うる（O1-5、ADR の Consequences へ）。翌月請求の問屋の伝票の日付が発注日でなければ、11 月の発注で 12 月の日付の伝票の品を翌年とみなす（Q-110、O1-6 で直せる形を推奨）。問屋の例外（Q-112）は O1-2 (b) なら入庫ごとに実際の問屋を選んで解ける。
- 延期した design gap（S1 で決める）: 問屋の決まらない入庫・0 で止めた品・翌年の分の一覧の wire（40・42。`completion_blocked` に入れるか、確認の窓が開くときに読む別の結果か）。完了の後の差で N(p) を今の記録と今の境で求め直すか、凍結した値を使うか（S3 の推奨は求め直し。境を後で変えたときに差が出ることを 65 の説明の文に書く）。O1-2 (a) のとき、取引先の統合（SPEC-SUP-D4）で残す側の `wholesaler_id` が NULL なら消す側の値を採るか。
- 判定: not ready。O1-2〜O1-9 と G17 の owner の答えと、店への問い（Q-110 の確かめ、O1-8）の後に、Scope 以下を答えの形に直して計画の review の前提として ready にする。

### owner に決めてもらう事項

推奨の印: confirmed（決定済み）/ candidate（今の事実で推す）/ precondition-dependent（前提の答えで変わる）。

| 事項 | 選択肢 | 推奨 |
|---|---|---|
| O1-2 問屋の置き場 | (a) 新しい表 `wholesalers` とメーカーから問屋への対応 `suppliers.wholesaler_id`。入庫の明細の問屋は商品のメーカーから引き、入庫の画面に問屋の操作を足さない。(b) `wholesalers` と、入庫の 1 回ごとの `receiving_records.wholesaler_id`（入庫の画面で納品書の問屋を選ぶ。1 枚の納品書は 1 つの問屋から来る）。(c) `suppliers` に問屋も入れて種別の列で分ける。(d) 表を足さず、`suppliers` に年内の境の月日を直に持つ | precondition-dependent: 今の事実では (b)。Q-112 で (a) の「いつも同じ問屋」は成り立つが、(a) は商品にメーカーが入っていることにも依り、初期投入は取引先を一括で入れない（D-075 (7)）ので、導入の時点の入庫のほとんどで問屋が決まらない。(b) は納品書に書いてある事実を 1 回選ぶだけで、商品のメーカーに依らず、年に 1 回の別の問屋（Q-112 の例外）もそのまま正しく入り、店主の「入庫ごとに問屋を残したい」（Q-104 の a、TD-761）にも合う。初期投入で Excel のメーカーの列から `取引先ID` を入れる（D-075 (7) を改める）と決めるなら (a)。(c) はメーカーと問屋が同じ一覧に混ざり D-075 (6) の値上げ連絡の意味を壊すので採らない。(d) は問屋の性質を各メーカーに写し、境が変われば全メーカーを直すので採らない。どれも D-075 (6) の「問屋は持たない」を改める（D-178） |
| O1-3 伝票の日付 | (a) 入庫に「伝票の日付」の欄（`receiving_records.slip_date`、NULL を許す。既定は届いた日で、違うときだけ直す）。(b) 届いた日で代える | candidate: (a)。20 日締めで 12/20 以前の日付の伝票の品が 12/21 以降に届くと、(b) は翌年とみなして評価額が少なく出る。翌月請求の問屋の分は Q-110 の確かめが前提（precondition） |
| O1-4 問屋の一覧の置き場 | (a) 取引先の管理（UI-15）に問屋の節（名前と年内の境。O1-2 (a) ならメーカーごとの問屋も）。(b) 店が作った表（Excel）を取り込む | candidate: (a)。O1-2 (b) なら入れるのは境のある問屋の数行だけで、取込みの形式・検査を足さずに済み、その画面で直せる |
| O1-5 引き算が在庫を超えるとき | (a) 0 で止め、当たった品を確認の窓で名指す。(b) 0 で止めるだけ | candidate: (a)。近似は同じで (a) は黙らない。ADR の Consequences の受け入れた穴に足す |
| O1-6 自動の判定が外れたとき（新。Q-110 の外れ、O1-2 (a) の例外） | (a) 確認の窓の「翌年として外す明細」の一覧で、明細ごとに「年内の仕入れ（評価に入れる）」を選べる（選択は完了で残す）。(b) 一覧を出すだけで直せない（ADR の受け入れた穴にする）。(c) 何も出さない | candidate: (a)。その場で直せる（AGENTS.md「使い手に押しつけない」）うえ、Q-110 が外れても完了を止めずに済む。precondition: O1-2 が (b) で Q-110 が確かめられたら、外れは入力の誤りだけになるので (b) まで小さくしてよい |
| O1-7 問屋の決まらない入庫（新。O1-2 (b) で問屋を選ばなかった入庫、(a) でメーカーか対応の無い商品） | (a) 届いた日がいちばん早い境の翌日から基準日までの分を、確認の窓に件数と商品で名指し、年内として評価に入れる（完了は止めない。直し方は入庫の詳細か取引先の管理）。(b) 名指して、問屋を決めるまで完了を止める。(c) 年内として黙って入れる | candidate: (a)。(c) は黙って誤る。(b) は大晦日の完了を入力の手直しで止める。(a) で月末締めの問屋の入庫が毎年名指されるのがうるさければ、月末締めの問屋も「境なし」で登録すれば消える |
| O1-8 翌年の分の品を棚卸しで数えるか（新） | (a) アプリでは翌年の分の品も棚にあれば数え、アプリが評価額から外す（確認の窓と手順書に書く）。(b) 今までどおり数えない（アプリは引かない。E の自動の分けは要らなくなる） | candidate: (a)。アプリの計数は在庫そのもの（ADR D2）で、数えない品は在庫から消え、翌年の分を引くと二重に外れる。TD-898 の「自動で分ける」も (a) の形。店に確かめる（下の問い 2） |
| O1-9 境を当てる基準日（新） | (a) 境は基準日の年の月日として読み、境が基準日より前のときだけ当てる（年 2 回目の棚卸しでは 12 月の境は当たらない）。(b) 基準日が 12/31 のときだけ当てる | candidate: (a)。比べ 1 回で同じ結果になり、12/31 以外の基準日を特別扱いしない |
| G17 関門 17 の閉じ方（新） | (a) この lane は関門 17 の一部で、関門 17 はこの lane の merge で外す（#306 の S8「関門 17 の行を外す」は、この lane の句を残す形に直す。#306 は計画を固定済みなので Gated Amendment か、#306 の実装の PR の Plans の差分を Coordinator が裁く）。(b) 関門 17 は #306 で閉じ、翌年の分は関門に載せない（年末の評価が翌年の分だけ多く出るまま導入しうる）。(c) 翌年の分を新しい関門にする | candidate: (a)。関門 17 の前提の項目（backlog の「棚卸しの基準日の runtime」）が翌年請求の入荷の扱いを含み、O1 の E は関門 17 の lane の中で決まった（TD-898）。導入の時期と関門は owner が持つ |

店への問い（owner が店に聞く。台帳は Coordinator が引く）: 1「翌月請求の問屋の伝票を 1 枚見て、伝票に印刷された日付が『頼んだ日』か『送った日』かを確かめてください（11 月の終わりに頼んで 12 月に届いた品の伝票があればそれで）」（Q-110 の確かめ。O1-3・O1-6）。2「アプリで棚卸しをするとき、翌年の請求になる品も棚にあれば、ほかの品と同じく数えてよいですか（アプリが年末の評価額から外します）」（O1-8）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 評価数量（翌年の分） | ADR D6、35「完了」・§20.5 | S3 | T1〜T3 | L3-3 |
| SPEC-STK-CNT-D6 完了の確認（翌年の分・名指し・O1-6） | ADR D6、35、40・42、73 | S3・S5・S6 | T4・T9・T12 | L3-3 |
| SPEC-STK-CNT-D6 完了の後の差 | ADR D6、35 §20.6a、65 | S3・S6 | T6 | L3-4 |
| SPEC-STK-VAL-D6 非遡及 | 35 §20.5a | 変えない（`next_year_quantity` を凍結） | T7 | 非対象 |
| SPEC-STK-CNT-D3 窓・D7 取消 | ADR D3・D7 | 変えない（取り消した入庫は引かない） | T2 | 非対象 |
| SPEC-STK-CNT-D9 保存の形 | ADR D9、tracking | S2・S4 | T8 | 非対象 |
| D-075 (6) の改め・D-178 | decision-log、master-tables §3 | S1・S2 | T8 | 非対象（docs） |
| D-075 (7) 取引先の漸進補完 | decision-log、initial-load-runbook | 変えない（O1-2 (a) を選ぶなら改める） | — | 非対象 |
| `wholesalers` の作成・改名・境 | master-tables（新しい節）、78、40 | S2〜S6 | T5・T10 | L3-1 |
| SPEC-SUP-D3 名前の検査・D4 統合 | 78、master-tables §3 | S3（問屋の名前は D3 と同じ検査。D4 は O1-2 (a) のときだけ） | T5 | 非対象 |
| REQ-201 入庫の伝票の日付（と (b) の問屋） | 61 UI-02-D7 の隣・§61.4・§61.5、44、31 | S3・S5・S6 | T5・T11 | L3-2 |
| UI-02-D8・31 §12.8 fingerprint | 61、31 | S3（`slip_date`〈と `wholesaler_id`〉を fingerprint に入れる） | T5 | 非対象 |
| D-170 届いた日 | 61 冒頭、ADR Consequences | 変えない（届いた日 ≤ 基準日の判定は #306） | T2 | 非対象 |
| MNT-03 の新しい節 | 22 | S2 | T8、連番の既存の test | 非対象 |
| D-052 invalidation（問屋・入庫・棚卸し） | UI_TECH_STACK、`invalidation-contract.ts` | S6 | 既存の oracle と新しい行 | 非対象 |
| 65 棚卸し詳細 | 65 | S6 | T12 | L3-4 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D6 評価数量 | 境の当日の伝票が外れる／翌日が入る | unit | T1 `test_complete_stocktake_req205_next_year_cutoff_boundary` | 境の比べが `>=`（M1） |
| D6 評価数量 | 境なし・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫を引く | unit | T2 `test_complete_stocktake_req205_next_year_skips_null_voided_and_after_base` | 取り消した入庫も引く（M2）・届いた日を見ない（M3） |
| D6 評価数量 | `slip_date` が NULL の入庫を外す／届いた日で読まない、境が基準日より後でも当てる | unit | T3 `test_complete_stocktake_req205_next_year_slip_date_fallback_and_cutoff_year` | NULL を境の前とみなす・境と基準日を比べない（M4） |
| 完了の確認 | 0 を下回る、問屋の決まらない入庫を黙って入れる、O1-6 の選択が効かない | unit | T4 `test_complete_stocktake_req205_next_year_clamp_unassigned_and_choice` | 0 で止めない・名指しを返さない・選択を見ない（M5） |
| 問屋と入庫の入力の検査 | 境の月日の誤り、名前の空・重複、伝票の日付が届いた日より後、`slip_date` の違う再送を同じ key で受ける | unit | T5 `test_wholesaler_and_receiving_slip_date_validation` | 検査が無い・fingerprint に `slip_date` が無い |
| 完了の後の差 | 完了の後に翌年の分の入庫を取り消すと偽の差が出る／翌年の分を引かずに比べる | unit | T6 `test_get_stocktake_record_req206_after_completion_diff_with_next_year` | 差の計算で N(p) を引かない（M6） |
| VAL-D6 | 完了の後の取消・境の変更で `valuation_quantity`・`next_year_quantity`・総額が変わる、NULL の旧記録が変わる | unit | T7 `test_get_stocktake_record_req206_next_year_frozen_and_null_unchanged` | 読取りで求め直した値を保存の値として返す |
| D9・MNT-03 | 既存の行が変わる・空の DB で当たらない | unit | T8 `migration_v<N>_adds_wholesalers_and_next_year` | 列の定義が違う・値を埋める |
| wire | 翌年の分・名指し・選択が wire に無い | unit | T9 `test_complete_stocktake_cmd_req205_next_year_wire` | 引数名・形が設計と違う |
| UI-15 | 問屋を作れない・境を直せない・誤りがその場に出ない | component | T10 `SupplierManagementPage.test.tsx` の問屋の test | 節が無い・error を出さない |
| UI-02 | 伝票の日付（と (b) の問屋）が要求に入らない、届いた日より後で保存できる、既定が届いた日でない | component | T11 `ReceivingPage.test.tsx` の伝票の日付の test | 欄を送らない・検査が無い |
| 73・65 | 確認の窓に翌年の分・名指しが出ない、選択が要求に入らない、記録の詳細に翌年の分が出ない（NULL の旧記録には出ない） | component | T12 `StocktakePage.test.tsx`・`StocktakeRecordDetailPage.test.tsx` の翌年の分の test | 表示を足さない・選択を送らない・NULL で切り替えない |

状態の遷移（T11・T12）: 入庫の画面は既定（伝票の日付 = 届いた日）→ 届いた日を変えると、直していない伝票の日付も追う（直した後は追わない）→ 保存中 → 成功／validation の失敗（入力を保持）。確認の窓は開く（翌年の分を読む）→ 読込み中 → 一覧と名指し → O1-6 の選択 → 確定 → 成功（結果に翌年の分）／`completion_blocked`（#306 の理由。選択は同じ棚卸しと基準日の組で残す）→ 再試行。

mutation（実装の run で 1 つずつ注入して red を確かめ、戻す）: M1 境の比べを `>=` にする → T1。M2 取り消した入庫も引く → T2。M3 届いた日を見ずに引く → T2。M4 境と基準日を比べない → T3。M5 O1-6 の選択を無視する → T4。M6 完了の後の差で N(p) を引かない → T6。

## L3

DB は空の DB から始め、#306 の L3 と同じく同期の後の head の build で作った DB だけを使う。日付は L3 の日に合わせ、基準日 = 昨日、境は「昨日の前日」の月日にした問屋を作る（実際の 12-20 を待たずに境の前後を作る。境は基準日の年の月日として読むので、基準日と境の日が年をまたぐ 1 月 2 日には L3 をしない）。精算の fixture は #306 の L3 と同じ合成の Z004（layout A、CP932・CRLF）で、基準日までの精算を取り込んで完了の条件 1 を解く。問屋の名は合成の名（例: 「問屋 A」）。

- L3-1 取引先の管理 / 問屋「問屋 A」を境「昨日の前日」で、「問屋 B」を境なしで作り、問屋 A の境を空にしてから戻す / 一覧に 2 つの問屋と境が出て、境なしは「境なし（届いた日で分けます）」の文で示される。
- L3-2 入庫の画面 / 商品 A を届いた日 = 昨日、伝票の日付 = 昨日で問屋 A から 3 個、商品 A を届いた日 = 昨日、伝票の日付 = 一昨日で問屋 A から 2 個、商品 A を届いた日 = 昨日で問屋 B から 1 個入れる（O1-2 (b) の形。(a) なら商品のメーカーを問屋 A・B に割り当てて分ける）。伝票の日付に明日を打つ / 明日は保存できず理由が出る。3 本とも保存できる。
- L3-3 棚卸しの画面 / 商品 A を一昨日の前日の日付で数えて保存し、「棚卸しを確定する」から基準日 = 昨日を選ぶ / 確認の窓に「翌年として外す明細」として問屋 A・伝票の日付 = 昨日・商品 A・3 個だけが出る（伝票の日付 = 一昨日の 2 個と問屋 B の 1 個は出ない）。確定すると総額が 3 個の分だけ少ない。
- L3-4 棚卸しの記録の詳細 / 確定の後に、L3-2 の 3 個の入庫を取り消す / 記録の詳細に商品 A の翌年の分 3 が出て、総額は変わらず、参考の差は出ない（S3 の求め直しの形）。
