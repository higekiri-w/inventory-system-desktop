# Plan Packet: 棚卸しの評価額から翌年の仕入れを問屋の締め日で外す（関門 17 の O1 の E）

起票: 2026-11-30（起点 `2e688957`、main `1167f1d2` に同期）。出所は [棚卸しの基準日の packet](2026-11-24-stocktake-base-date.md)（PR #306）の O1 と、[backlog](../backlog.md) の「取引先の意味（D-075 (6)「suppliers = メーカー/ブランド、問屋は持たない」）の見直し」。owner の決定（repo 外の回答台帳）: 向きは E（問屋の締め日から翌年の仕入れを自動で分ける、TD-898）、lane の分け方は O1-1 = (a)（TD-929）、O1-2〜O1-9 と G17 は Design Readiness の「owner の決定」（TD-999・1008・1009・1014・1015）。店の答えは TD-916・917・926（Q-109）、TD-963（Q-110〜Q-112）、TD-1013（Q-114）。decision-log の番号は D-178（予約）。下書きは #306 の packet の前の版（`aa29a2da` の O1 の段）で、店の答えで見直した差は Design Readiness の「下書きからの見直し」。この lane は #306（merge 済み、D-167）の `stocktakes.base_date` と「基準日の時点の在庫」の関数の上に足す。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「DB・migration」（新しい表 `wholesalers` と、`receiving_records`・`stocktake_items` への `ADD COLUMN`）、「Tauri command の DTO」（入庫の作成・取引先の管理・棚卸しの完了と記録の詳細）、「状態を持つ画面・operator の業務の流れ」（入庫の画面・取引先の管理・完了の確認の窓）に当たる。R4 には当たらないと判断した: migration は `CREATE TABLE` と `ADD COLUMN` だけで、行のある表を作り直さず既存の値を変えない（先例は #306 と v15 の R3。R4 にした v9・v11 は行のある表の作り直し）。変わる数字はこの版より後に完了する棚卸しの評価額だけで、完了済みの評価額は書き換えない（SPEC-STK-VAL-D6）。本番の DB は無い（[project-memory](../project-memory.md)）。計画の review で表の作り直しが要ると分かれば R4 へ上げる。

## Goal

Goal Invariant:

### 最小完了条件

- 基準日（店は大晦日）で棚卸しを完了すると、届いた日が基準日以前でも、締め日のある問屋の伝票の日付がその問屋の年内の境より後の入庫（翌年の請求になる仕入れ）の数量が、評価額から外れる。締め日の無い問屋（月末締め・現金・前払い）の入庫は、基準日で分ける（#306）だけで、ここでは外さない。
- 外した分（翌年の分）は、完了の確認の窓と棚卸しの記録の詳細に品ごとの数量で出る。店は窓で明細ごとに「年内の仕入れ」を選んで外さずに済ませられる（O1-6）。問屋の決まらない入庫は、黙って評価に入れず、確認の窓で名指す（O1-7）。
- 確認の窓と店の手順書が、翌年の分の品も棚にあれば数えるよう案内する（O1-8）。

### 失敗定義

- 境の当日以前の伝票の日付の入庫が外れる、または境より後の入庫が評価に入る。
- 締め日の無い問屋の入庫、取り消した入庫、届いた日が基準日より後の入庫（#306 で既に外れる）が、ここで引かれる。
- 問屋の決まらない入庫を、知らせずに評価に入れる。
- 窓で「年内の仕入れ」を選んだ明細が外れる。
- 翌年の分の品を数える案内が無い（数えない品を引くと二重に外れる。O1-8）。
- 完了の後に入庫を取り消すか問屋の設定を変えると、完了済みの評価額・凍結した翌年の分が変わる（SPEC-STK-VAL-D6）。
- 基準日が NULL の完了済みの棚卸し（#306 より前）と、この版より前に完了した棚卸しの記録の詳細の値が変わる。

### 非目的

- 発注・請求・支払いの管理（問屋ごとの請求額、締めの集計）。
- 商品に注文先を持たせる発注書の分け方（backlog の「取引先の意味（D-075 (6) …）の見直し」の発注の側。この lane は入庫ごとの問屋と年末の評価に要る分だけ）。
- 基準日の入力・精算の境目（#306 の範囲）。
- 締めの種類を型として持つこと（年内の境の月日 1 つで表す。Design Readiness）。
- 問屋の一覧の取込み（O1-4 = (a)）。

## Scope

翌年の分の定義（S1 で ADR D6 と 35 に書く）: 基準日 B の棚卸しで、商品 p の翌年の分 N(p) は、取り消していない入庫の明細のうち、p の明細で、届いた日（`receiving_date`）が B 以前、伝票の日付（`slip_date`、NULL なら届いた日。O1-3）が、その入庫の問屋（`receiving_records.wholesaler_id`、O1-2）の年内の境（B の年の月日。NULL なら境なし）より後で、かつその境が B より前のもの（O1-9）の数量の和。評価数量は `max(基準日の時点の在庫 − N(p), 0)`（O1-5）。確認の窓で店が「年内の仕入れ」と選んだ明細（O1-6）は N(p) に入れない。

- S1 設計正本（実装より前の commit）: decision-log に D-178（D-075 (6) の「問屋は持たない」を改める。O1-2〜O1-9 の決定。末尾の追記）。ADR [stocktake-count-placement](../adr/2026-10-16-stocktake-count-placement.md) の SPEC-STK-CNT-D6（評価数量・完了の確認・完了の後の差）・D9・Consequences（O1-5 の近似、O1-8 の数え忘れ、例外の受け入れた穴）。[35](../function-design/35-biz-stocktake-service.md) の「完了」・§20.5・§20.6a。[master-tables](../db-design/master-tables.md) §3 `suppliers` の「問屋チャネルを保持しない」の設計意図と新しい `wholesalers` の節。[transaction-tables](../db-design/transaction-tables.md) §4-5 `receiving_records`（`slip_date`・`wholesaler_id`）。[tracking](../db-design/tracking-system-tables.md) の `stocktake_items`（`next_year_quantity`）。[22](../function-design/22-mnt-migration.md) の §3.1 と新しい節。[31](../function-design/31-biz-inventory-service.md) の入庫と §12.8 の fingerprint（`slip_date`・`wholesaler_id` を入れる）、[44](../function-design/44-cmd-inventory.md) の `create_receiving`。[61](../function-design/61-ui-receiving.md) の UI-02-D7 の隣と §61.4・§61.5（伝票の日付の欄と問屋の欄）。[78](../function-design/78-ui-supplier-management.md)（問屋の一覧と境。§78.1 の「問屋チャネル … 扱わない」を改める）と [40](../function-design/40-cmd-product.md) の取引先の command の隣の問屋の command。[42](../function-design/42-cmd-sales-stocktake.md)・[73](../function-design/73-ui-stocktake.md)（UI-10-D4 の確認の窓の翌年の分・名指し・O1-6 の選択、§73.10 の文言表に O1-8 の案内の文「翌年の請求になる品も、棚にあればほかの品と同じく数えます。アプリが評価額から外します」）・[65](../function-design/65-inventory-record-traceability.md)（棚卸し詳細の翌年の分）。D-052 の invalidation の新しい行（問屋の作成・改名・境の変更）。[project-memory](../project-memory.md) の Store Premises Facts の棚卸しの行（「翌年の請求の入荷は 12 月末の在庫に数えない」を、アプリでは数えて評価額から外す形〈O1-8〉に改め、締めの事実〈TD-916・917・926・963・1013 の要旨。問屋の名は書かない〉を足す）。
- S2 migration（`schema_v<N>.rs`、版は 22 §21 の規則で実装の時点の `origin/main` の最大 + 1。同期の時点の main は v17〈#306〉）: `CREATE TABLE wholesalers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, year_end_cutoff TEXT CHECK (… 'MM-DD' の形 …), created_at TEXT NOT NULL, updated_at TEXT)`、`ALTER TABLE receiving_records ADD COLUMN slip_date TEXT`、`ALTER TABLE receiving_records ADD COLUMN wholesaler_id INTEGER REFERENCES wholesalers(id)`、`ALTER TABLE stocktake_items ADD COLUMN next_year_quantity INTEGER`（NULL は「この版より前の完了」）。どれも NULL を許し、既存の行は NULL のまま。
- S3 BIZ: 問屋の作成・改名・境の変更（名前の trim・空・重複は SPEC-SUP-D3 と同じ検査、境は月日の暦の検査）。入庫の作成に `slip_date`（届いた日以前、形と暦の検査）と `wholesaler_id`（任意。あれば存在を検査）。どちらも fingerprint に入れる。棚卸しの完了（`stocktake_service.rs`）: 上の定義の N(p) を TX の中で求め、評価数量に当て、明細の `next_year_quantity` に書く。問屋の決まらない入庫（O1-7）と、引き算で 0 を下回った品（O1-5）は完了を止めずに確認の窓へ返す（wire は S1、延期した design gap）。完了の後の差（`after_completion_diff`）は、基準日の時点の在庫から同じ定義で今の記録から求め直した N(p) を引いて `valuation_quantity` と比べる（完了の後に翌年の分の入庫を取り消したときに偽の差を出さない。T6）。`base_date` が NULL か `next_year_quantity` が NULL の完了済みの行は今のまま。
- S4 IO: `wholesalers` の CRUD、入庫の `slip_date`・`wholesaler_id` の読み書き、翌年の分の候補を読む SQL（取り消していない入庫の明細 × 入庫の問屋の境）、`stocktake_items.next_year_quantity` の書込みと記録の詳細の読み。
- S5 CMD と生成物: 問屋の command（一覧・作成・改名・境の変更）、`create_receiving` の要求に `slip_date`・`wholesaler_id`、`complete_stocktake` の要求に O1-6 の選択（#306 の `initial_stock_choices` の隣）、確認の窓に出す翌年の分の読み（S1）、`StocktakeRecordDetail` の明細に `next_year_quantity`。`src/lib/bindings.ts`・`docs/function-design/90-traceability.md` は作り直し。
- S6 UI: 入庫の画面に「伝票の日付」（既定は届いた日、違うときだけ直す。案内の文）と「問屋」（納品書の問屋を選ぶ。選ばなくても保存でき、O1-7 で名指す）。取引先の管理（UI-15）に問屋の節（名前と「年内の境」。境は「この日までの伝票が年内」の文で示す。O1-4）。完了の確認の窓（#306 の UI-10-D4。基準日は窓の中で選ぶ）に、選んだ基準日での翌年として外す明細の一覧（問屋・伝票の日付・商品・数量）と明細ごとの「年内の仕入れ」の選択（O1-6）、問屋の決まらない入庫の名指し（O1-7）、0 で止めた品の名指し（O1-5）、O1-8 の案内の文。記録の詳細に翌年の分。
- S7 docs の片付け（実装の PR に入れる）: backlog の「取引先の意味（D-075 (6) …）の見直し」の子の E の項目を済みの形に（発注の側は残す。TD-765 の B）。Plans の関門 17 の行を外す（G17 = (a)）。`docs/ACCEPTANCE_SCENARIO.md` の Step 4 の確定の手順に翌年の分の確かめ。[initial-load-runbook](../initial-load-runbook.md) の「今の事実」の取引先の行の隣に問屋の行（取引先の管理の問屋の節に、店の Excel の対応表を見ながら Coordinator が入れる。取込みは無い。O1-4）。O1-8 の手順書の節: 店の年末の棚卸しの手順書は repo に無いので、店の PC 向けの現場の手順書（GitHub の Issue、AGENTS.md の Decision and Approval Boundaries）の年末の棚卸しの節に「翌年の請求になる品も、まとめて置いた箱を含めて数える」を書く（Issue は外部書込みなので owner の承認で Coordinator が書く。年末の棚卸しの前）。
- 呼出し側・隣接 test（実装の run で `rg` で確かめて名指す）: `ReceivingCreateRequest { … }` と `create_receiving` の呼出し（BIZ・CMD の test、csv の cross-feature の test、frontend の入庫の test と fixture）、`CompleteStocktakeRequest { … }`（`base_date`・`initial_stock_choices` の隣）、`invalidation-contract.ts` と oracle。

並走の lane と重なる file の所有（Wave Operation。#306・#307・#311 は merge 済みで同期で取り込んだ。実装の時点の open の PR で確かめ直す）:

| file | 本 lane が持つ行・節 | 重なる lane |
|---|---|---|
| ADR の D6・D9・Consequences、35「完了」・§20.5・§20.6a、42、73、65、tracking の `stocktake_items`、`stocktake_service.rs`・`stocktake_repo.rs`・`StocktakePage.tsx`・`StocktakeRecordDetailPage.tsx` | 翌年の分の文と code（#306 の基準日の文と code の上に足す） | 実装の時点で確かめる |
| `src-tauri/src/db/migration.rs`・`db/mod.rs`・`schema_v<N>.rs`、22 §3.1 と自分の節 | 自分の 1 件の登録と schema の file | 走っている migration の lane |
| `docs/decision-log.md` | 末尾の D-178 | 走っている lane |
| `docs/db-design/transaction-tables.md` | §4-5 の `receiving_records` の列 | 実装の時点で確かめる |
| `src/lib/bindings.ts`・`docs/function-design/90-traceability.md` | 生成物（取り込んだ後に作り直す） | 走っている runtime の lane の全部 |
| `docs/Plans.md`・`docs/backlog.md` | 関門 17 の行と、上の 2 つの backlog の項目の句 | ほかの関門の行・項目 |

Non-scope: 請求・支払いの記録、発注書、返品交換・振替・廃棄の翌年の扱い（翌年の請求は仕入れの入庫だけ）、締めの無い問屋の伝票の日付の検査、Z004 と精算（#306 の O2）、問屋の一覧の取込み、問屋の統合。

## Acceptance Criteria

- AC1: `cd src-tauri && cargo test --lib` で T1〜T5 が PASS（境の当日は年内・翌日は翌年、境 NULL・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫は引かない、`slip_date` が NULL は届いた日で読む、0 で止める、O1-6 の選択どおり）。
- AC2: 問屋の決まらない入庫と 0 で止めた品は、完了の確認の窓に名指され、評価に黙って入らない（O1-7 は年内として入れて名指す。`cd src-tauri && cargo test --lib` の T4・T9 と `npm test` の T12 が PASS）。
- AC3: 完了で明細の `next_year_quantity` が書かれ、完了の後に翌年の分の入庫を取り消しても問屋の境を変えても、完了済みの評価額と `next_year_quantity` は変わらず、参考の差は S3 の定義どおり（T6・T7）。
- AC4: migration が空の DB と行のある直前の版の DB に当たり、既存の行の値を変えない（T8）。`migrations()` の連番の既存の test が PASS。
- AC5: 入庫の画面の伝票の日付と問屋が要求に入り、届いた日より後の伝票の日付は保存の前に止まる。取引先の管理で問屋と境を作り・直せる。確認の窓に翌年の分・O1-6 の選択・O1-8 の案内の文が出て、記録の詳細に翌年の分が出る（T10・T11・T12、`npm test`）。
- AC6: 既存の test は、要求の field の追加の他は期待値を変えずに全部 PASS する（`cd src-tauri && cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test`、`npm run typecheck && npm run lint && npm run format:check && npm test && npm run build`）。期待が変わる test は実装の run で `rg` で確かめて PR の差分で名指す。
- AC7: `cargo run --bin generate_bindings` の後の `src/lib/bindings.ts` の差分が S5 の点だけ。`cargo run --bin generate_traceability -- --check` と `bash scripts/doc-consistency-check.sh`・`--target plan` が ERROR なし。
- AC8: mutation（M1〜M6）を 1 つずつ注入すると名指しの test が `cargo test --lib -- <test 名>` で exit 101（red）になり、戻すと exit 0。
- AC9: 「問屋（発注チャネル）は保持しない」の旧い文が、`docs/archive`・merge 済みの packet の外の設計正本に残らない（`rg -n '問屋(（発注チャネル）)?は保持しない|問屋チャネルを保持しない|問屋チャネル' docs --glob '!docs/archive/**' --glob '!docs/plans/**'` が D-075 の本文〈改めた記録として残す〉と D-178 だけを返す）。

## Design Readiness

- 引用する設計正本（節まで）: ADR SPEC-STK-CNT-D3（窓）・D6・D7（取消）・D9・Consequences、35「完了」・§20.5・§20.5a（SPEC-STK-VAL-D6）・§20.6a、decision-log D-075 (6)・(7)、D-167（基準日）、D-170（届いた日）、master-tables §3、transaction-tables §4-5、61 UI-02-D7・D8・§61.5、73 UI-10-D4（確認の窓の基準日と初期在庫の選択）・§73.10、42 の `complete_stocktake`、78 §78.1・SPEC-SUP-D3、31 §12.8、[initial-load-runbook](../initial-load-runbook.md) の取引先の行（一括では入れない）、project-memory の Store Premises Facts の棚卸しの行。#306 の packet の Scope の「基準日の時点の在庫の定義」。
- 必要な設計成果物: S1 の正本を updated in this PR（実装の PR の最初の commit）。新しい決定は D-178。
- plan にしかない durable な判断の昇格先: 翌年の分の定義と評価数量は ADR D6 と 35、問屋の置き場と D-075 (6) の改めは D-178 と master-tables、伝票の日付と入庫の問屋は transaction-tables と 61、O1-8 の案内は 73 と店の手順書、店の締めの事実は project-memory、受け入れた穴は ADR の Consequences。
- 店の事実（repo 外の回答台帳の要旨。問屋の名は書かない）: 締め日は 20 日と月末で、12 月も変わらない。現金・前払いは締め日なし（領収書の日付でその年）。20 日締めの問屋は伝票の日付 12/21 以降が翌年。発注の月の分を翌月に請求する問屋が 1 つあり（以下「翌月請求の問屋」）、12 月の発注分が 1 月の請求で翌年。見分けはどの問屋も伝票の日付（TD-916・917・926）。翌月請求の問屋の伝票の日付は発注日と「思われる」（Q-110。確かめは店へ送らない、TD-1015）。月末締めの問屋は、伝票と商品が 12/31 までに届けば年内（Q-111）。1 つのメーカーの品はいつも同じ問屋から仕入れ、違うのは問屋の廃業・権利譲渡と客の急ぎの緊急だけで年に 1 回あるかないか（Q-112。いずれも TD-963）。翌年請求の品は箱か種類ごとにまとめて置き、棚に出すかは場合による（Q-114、TD-1013）。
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
  - O1-4 = (a)（TD-1008）: 取引先の管理（UI-15）に問屋の節（名前と年内の境）。初期投入では店の Excel の表を見ながら Coordinator が入れ、取込みの機能は作らない。
  - O1-5 = (a)（TD-1008）: 引き算が在庫を超えたら 0 で止め、当たった品を確認の窓で名指す。
  - O1-6 = (a)（TD-1008）: 確認の窓の「翌年として外す明細」の一覧で、明細ごとに「年内の仕入れ（評価に入れる）」を選べる（選択は完了で残す）。
  - O1-7 = (a)（TD-1008）: 問屋の決まらない入庫は、届いた日がいちばん早い境の翌日から基準日までの分を、確認の窓に件数と商品で名指し、年内として評価に入れる（完了は止めない。直し方は入庫の詳細か取引先の管理）。
  - O1-8 = (a)（TD-1014）: アプリの棚卸しでは翌年の分の品も全部数え、アプリが評価額から外す。確認の窓の文（73）と店の手順書で案内する（Scope の S1・S6・S7）。
  - O1-9 = (a)（TD-1009）: 境は基準日の年の月日として読み、境が基準日より前のときだけ当てる。
  - G17 = (a)（TD-999）: この lane は関門 17 の一部で、関門 17 はこの lane の merge で外す。同期した main の関門 17 の行は #306 の後も翌年の分（PR #316）を残しており、#306 の側の直しは要らない。
- 下書きからの見直し（店の答えによる）:
  - 外した物: 月末締めの問屋の境 12/31 の行と、月末締めについての店への問い（Q-111 で、届いた日 ≤ 基準日の #306 の判定だけで正しい。伝票の日付も見ない）。メーカーから問屋への対応（O1-2 = (b)）。
  - 小さくした物: 翌年の分を引く対象は 20 日締めと翌月請求の問屋の 2 つの形だけになった。境は問屋ごとの月日 1 つ（NULL = 境なし）で足り、締めの種類の型は持たない。月末締めの問屋は「境なし」で登録するか、登録しなければ O1-7 で名指される。
  - 新しく出た物: O1-6〜O1-9 と G17（上の owner の決定）。翌年の分を引く形は、店が翌年の分の品も数えることを前提にする（今の紙の棚卸しは数えない〈TD-053〉。数えない品を引くと二重に外れる）ので、O1-8 の案内を Scope に入れた。
- 絶対保証の例外と抜け道: 「翌年の請求の仕入れは評価に入らない」は、伝票の日付と問屋の入力を信じる（20 日締めで 12/20 以前の日付の伝票の品が 12/21 以降に届いたとき、伝票の日付を既定の届いた日のまま直さないと翌年とみなし、評価額が少なく出る。伝票の日付は届いた日以前なので、逆向きには外れない。窓の一覧で見つければ O1-6 で直せる）。翌年の分の品が年内に売れた分だけ、0 で止めても評価額が少なく出うる（O1-5、ADR の Consequences へ）。翌月請求の問屋の伝票の日付が発注日でなければ、11 月の発注で 12 月の日付の伝票の品を翌年とみなす（Q-110 は確かめない〈TD-1015〉。O1-6 で直す）。翌年の分の品を数え忘れると、引いた分だけ評価額が少なく出る（O1-8 の案内で塞ぐ。ADR の Consequences へ）。問屋を選ばなかった入庫は年内として入る（O1-7 で名指す）。
- 延期した design gap（S1 で決める）: 翌年として外す明細・問屋の決まらない入庫・0 で止めた品の wire（40・42）。基準日は確認の窓の中で選ぶ（#306、UI-10-D4）ので、一覧は基準日を選んだ後に読む。#306 の初期在庫の選択（`completion_blocked` の `initial_stock_after_base_date` で返し、選択を `initial_stock_choices` で送り、棚卸し ID と基準日の組に結ぶ）に倣うか、基準日を選ぶたびに読む別の command にするか（O1-5・O1-7 は完了を止めないので、`completion_blocked` に載せるなら止めない理由として分ける）。完了の後の差で N(p) を今の記録と今の境で求め直すか、凍結した値を使うか（S3 は求め直し。境を後で変えたときに差が出ることを 65 の説明の文に書く）。
- 判定: ready。owner の決定（TD-999・1008・1009・1014・1015）と店の答え（TD-963・1013）は済み。計画の review に出せる。上の延期した design gap は S1 で決める。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 評価数量（翌年の分） | ADR D6、35「完了」・§20.5 | S3 | T1〜T3 | L3-3 |
| SPEC-STK-CNT-D6 完了の確認（翌年の分・名指し・O1-6・O1-8 の案内） | ADR D6、35、40・42、73 UI-10-D4・§73.10 | S3・S5・S6 | T4・T9・T12 | L3-3 |
| SPEC-STK-CNT-D6 完了の後の差 | ADR D6、35 §20.6a、65 | S3・S6 | T6 | L3-4 |
| SPEC-STK-VAL-D6 非遡及 | 35 §20.5a | 変えない（`next_year_quantity` を凍結） | T7 | 非対象 |
| SPEC-STK-CNT-D3 窓・D7 取消 | ADR D3・D7 | 変えない（取り消した入庫は引かない） | T2 | 非対象 |
| SPEC-STK-CNT-D9 保存の形 | ADR D9、tracking | S2・S4 | T8 | 非対象 |
| D-075 (6) の改め・D-178 | decision-log、master-tables §3 | S1・S2 | T8 | 非対象（docs） |
| D-075 (7) 取引先の漸進補完 | decision-log、initial-load-runbook | 変えない | — | 非対象 |
| `wholesalers` の作成・改名・境 | master-tables（新しい節）、78、40 | S2〜S6 | T5・T10 | L3-1 |
| SPEC-SUP-D3 名前の検査 | 78、master-tables §3 | S3（問屋の名前は D3 と同じ検査） | T5 | 非対象 |
| REQ-201 入庫の伝票の日付と問屋 | 61 UI-02-D7 の隣・§61.4・§61.5、44、31 | S3・S5・S6 | T5・T11 | L3-2 |
| UI-02-D8・31 §12.8 fingerprint | 61、31 | S3（`slip_date`・`wholesaler_id` を fingerprint に入れる） | T5 | 非対象 |
| D-170 届いた日 | 61 冒頭、ADR Consequences | 変えない（届いた日 ≤ 基準日の判定は #306） | T2 | 非対象 |
| MNT-03 の新しい節 | 22 | S2 | T8、連番の既存の test | 非対象 |
| D-052 invalidation（問屋・入庫・棚卸し） | UI_TECH_STACK、`invalidation-contract.ts` | S6 | 既存の oracle と新しい行 | 非対象 |
| 65 棚卸し詳細 | 65 | S6 | T12 | L3-4 |
| O1-8 の手順書の節 | 店の現場の手順書（Issue） | S7 | — | 非対象（owner の承認で Coordinator が書く） |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D6 評価数量 | 境の当日の伝票が外れる／翌日が入る | unit | T1 `test_complete_stocktake_req205_next_year_cutoff_boundary` | 境の比べが `>=`（M1） |
| D6 評価数量 | 境なし・締めの無い問屋・取り消した入庫・届いた日が基準日より後の入庫を引く | unit | T2 `test_complete_stocktake_req205_next_year_skips_null_voided_and_after_base` | 取り消した入庫も引く（M2）・届いた日を見ない（M3） |
| D6 評価数量 | `slip_date` が NULL の入庫を外す／届いた日で読まない、境が基準日より後でも当てる | unit | T3 `test_complete_stocktake_req205_next_year_slip_date_fallback_and_cutoff_year` | NULL を境の前とみなす・境と基準日を比べない（M4） |
| 完了の確認 | 0 を下回る、問屋の決まらない入庫を黙って入れる、O1-6 の選択が効かない | unit | T4 `test_complete_stocktake_req205_next_year_clamp_unassigned_and_choice` | 0 で止めない・名指しを返さない・選択を見ない（M5） |
| 問屋と入庫の入力の検査 | 境の月日の誤り、名前の空・重複、伝票の日付が届いた日より後、無い問屋の id、`slip_date`・`wholesaler_id` の違う再送を同じ key で受ける | unit | T5 `test_wholesaler_and_receiving_slip_date_validation` | 検査が無い・fingerprint に `slip_date`・`wholesaler_id` が無い |
| 完了の後の差 | 完了の後に翌年の分の入庫を取り消すと偽の差が出る／翌年の分を引かずに比べる | unit | T6 `test_get_stocktake_record_req206_after_completion_diff_with_next_year` | 差の計算で N(p) を引かない（M6） |
| VAL-D6 | 完了の後の取消・境の変更で `valuation_quantity`・`next_year_quantity`・総額が変わる、NULL の旧記録が変わる | unit | T7 `test_get_stocktake_record_req206_next_year_frozen_and_null_unchanged` | 読取りで求め直した値を保存の値として返す |
| D9・MNT-03 | 既存の行が変わる・空の DB で当たらない | unit | T8 `migration_v<N>_adds_wholesalers_and_next_year` | 列の定義が違う・値を埋める |
| wire | 翌年の分・名指し・選択が wire に無い | unit | T9 `test_complete_stocktake_cmd_req205_next_year_wire` | 引数名・形が設計と違う |
| UI-15 | 問屋を作れない・境を直せない・誤りがその場に出ない | component | T10 `SupplierManagementPage.test.tsx` の問屋の test | 節が無い・error を出さない |
| UI-02 | 伝票の日付と問屋が要求に入らない、届いた日より後で保存できる、既定が届いた日でない | component | T11 `ReceivingPage.test.tsx` の伝票の日付と問屋の test | 欄を送らない・検査が無い |
| 73・65 | 確認の窓に翌年の分・名指し・O1-8 の案内が出ない、選択が要求に入らない、基準日を変えても前の選択を送る、記録の詳細に翌年の分が出ない（NULL の旧記録には出ない） | component | T12 `StocktakePage.test.tsx`・`StocktakeRecordDetailPage.test.tsx` の翌年の分の test | 表示を足さない・選択を送らない・選択を基準日に結ばない・NULL で切り替えない |

状態の遷移（T11・T12）: 入庫の画面は既定（伝票の日付 = 届いた日、問屋は未選択）→ 届いた日を変えると、直していない伝票の日付も追う（直した後は追わない）→ 保存中 → 成功／validation の失敗（入力を保持）。確認の窓は開く → 基準日を選ぶ（#306）→ 翌年の分を読む → 読込み中 → 一覧と名指しと O1-8 の案内 → O1-6 の選択 → 確定 → 成功（結果に翌年の分）／`completion_blocked`（#306 の理由。選択は同じ棚卸しと基準日の組で残す）→ 再試行。基準日を変えると一覧を読み直し、前の基準日の O1-6 の選択は送らない（#306 の初期在庫の選択と同じ）。

mutation（実装の run で 1 つずつ注入して red を確かめ、戻す）: M1 境の比べを `>=` にする → T1。M2 取り消した入庫も引く → T2。M3 届いた日を見ずに引く → T2。M4 境と基準日を比べない → T3。M5 O1-6 の選択を無視する → T4。M6 完了の後の差で N(p) を引かない → T6。

## L3

DB は空の DB から始め、#306 の L3 と同じく同期の後の head の build で作った DB だけを使う。日付は L3 の日に合わせ、基準日 = 昨日、境は「昨日の前日」の月日にした問屋を作る（実際の 12-20 を待たずに境の前後を作る。境は基準日の年の月日として読むので、基準日と境の日が年をまたぐ 1 月 2 日には L3 をしない）。精算の fixture は #306 の L3 と同じ合成の Z004（layout A、CP932・CRLF）で、基準日までの精算を取り込んで完了の条件 1 を解く。問屋の名は合成の名（例: 「問屋 A」）。

- L3-1 取引先の管理 / 問屋「問屋 A」を境「昨日の前日」で、「問屋 B」を境なしで作り、問屋 A の境を空にしてから戻す / 一覧に 2 つの問屋と境が出て、境なしは「境なし（届いた日で分けます）」の文で示される。
- L3-2 入庫の画面 / 商品 A を届いた日 = 昨日・伝票の日付 = 昨日・問屋 A で 3 個、届いた日 = 昨日・伝票の日付 = 一昨日・問屋 A で 2 個、届いた日 = 昨日・問屋 B で 1 個、届いた日 = 昨日・問屋を選ばずに 1 個入れる。伝票の日付に明日を打つ / 明日は保存できず理由が出る。4 本とも保存できる。
- L3-3 棚卸しの画面 / 商品 A を一昨日の前日の日付で数えて保存し、「棚卸しを確定する」から基準日 = 昨日を選ぶ（12/31 以外の確認を入れる） / 確認の窓に O1-8 の案内の文と、「翌年として外す明細」として問屋 A・伝票の日付 = 昨日・商品 A・3 個だけが出て（伝票の日付 = 一昨日の 2 個と問屋 B の 1 個は出ない）、問屋を選ばなかった 1 個が名指される。確定すると総額が 3 個の分だけ少ない。
- L3-4 棚卸しの記録の詳細 / 確定の後に、L3-2 の 3 個の入庫を取り消す / 記録の詳細に商品 A の翌年の分 3 が出て、総額は変わらず、参考の差は出ない（S3 の求め直しの形）。
