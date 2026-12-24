# Plan Packet: 廃棄と取り消しの理由を無くし、月の仕入れと廃棄を読む command を足す

裏側だけで、画面は作らない。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

在庫を動かす 2 つの command の受け方と、表の列を変え、応答の型を持つ command を 1 つ足す（[DEV_WORKFLOW](../DEV_WORKFLOW.md#risk-tiers) の「Tauri command の DTO」）。列は DB の起点から外すので、記録を移す移行は無い。守る店の DB も無い（TD-1161・1258）。業務の記録を消す操作は増えない。だから R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

新しい画面が、商品と数だけで廃棄を保存でき、押すだけで入出庫の記録を取り消せる。月を渡すと、その月の仕入れと廃棄の紙に要る行と合計が 1 回で返る。

### 失敗定義

理由か種別を渡さないと、保存か取り消しができない。取り消した記録か、ほかの月に在庫へ入れた分が紙に載る。1 つの行が 2 回載る。後で原価を変えると、前に刷った月の金額が変わる。長さで売る商品の金額が 100 倍になる。

### 非目的

画面と印刷、CSV の出力、在庫の求め直し、取り消せる記録の種類、棚卸しの紙、数を直した記録の取り消しは変えない。

## Scope

#438（棚卸し）、#439（仕入れの答え）、#440（棚卸しの一覧と数の取り消し）の順の上に積み、その後に merge する（[Stacked train](../DEV_WORKFLOW.md#stacked-train)）。下の file・関数・節・試験の名は `6264bb60` のもの。仕入れを分けて入れる計画（branch `docs/be-receiving-followup`）とは、順を問わない。

**表。** 起点の版の SQL（`src-tauri/src/db/schema_v_base.rs`）を直し、番号を 30 にする。`src-tauri/src/db/migration.rs` の起点の試験（断る版の一覧、番号の比べ、SQL の hash、列の一覧）も替える。27〜29 は、積む先の 3 本が使った番号で、28 は仕入れの確定の計画（branch `feat/draft-no-pending`）も使う。どれの DB も断る。その計画とは、後に入る方が番号を上げる。積む先か main の最大の版がもう 30 以上なら、それより 1 大きくする。

- `receiving_records`・`disposal_records`・`transfer_records`: `cancel_reason` と、その CHECK を外す。取り消したかどうかは `canceled_at` だけで決まる。
- `disposal_items`: `disposal_type`・`reason` を外す。

**Rust（`src-tauri/src/` からの path）。**

- `biz/inventory_service/disposal.rs`・`db/disposal_repo.rs`: `create_disposal` の明細から `disposal_type`・`reason` を外し、理由の検査と、型 `DisposalType` を消す。再送の照合値は、商品・数・原価で作る。詳細の応答からも 2 項目を外す。
- `biz/inventory_service/cancel.rs`・`cmd/inventory_cmd.rs`: `cancel_inventory_record(record_type, record_id)` にし、理由の引数と検査を消す。
- `db/inventory_common.rs`: `get_record_cancel` は `canceled_at` だけを返し、`mark_record_canceled` は理由を受けない。`db/receiving_repo.rs`・`db/disposal_repo.rs`・`db/transfer_repo.rs`: 詳細の応答から `cancel_reason` を外す。
- `db/month_sheet_repo.rs`（新規）・`db/mod.rs`: 月の入庫の明細と、月の廃棄の明細を読む 2 つの関数。在庫に入れた日を引く式も、ここに置く。
- `biz/inventory_service/month_sheet.rs`（新規）・`mod.rs`: `get_month_stock_sheet(conn, month)`。金額と合計は、`biz::unit_amount` の今の関数で求める。
- `cmd/disposal_cmd.rs`・`lib.rs`: command `get_month_stock_sheet` と、2 か所の登録。`src/lib/bindings.ts` は作り直す。
- `src-tauri/tests/design_compliance_test.rs`: 21 と 31 の対応表に、新しい 2 つの module を足す。
- 今ある試験は、下の「消すか書き替える試験」のとおり直す。

**設計正本。**

- [31](../function-design/31-biz-inventory-service.md) の §12.6・§12.6a・§12.6c・§12.8 と、新しい §12.6d。[21](../function-design/21-io-inventory-repo.md) の §10.2・§10.5・§10.5a・§10.5b と、新しい §10.5c。[44](../function-design/44-cmd-inventory.md) の §23.7・§23.7b・§23.13。[65](../function-design/65-inventory-record-traceability.md) の §65.0、TRACE-D4・D10、§65.4.1、§65.5、§65.5b、§65.6.1、§65.7.2、§65.9。[10](../function-design/10-common-rules.md) の「入力の行の数量の加算」のうち、廃棄の行の統合。
- [transaction-tables](../db-design/transaction-tables.md) の「取消の列」と `disposal_items`、[DB_DESIGN](../DB_DESIGN.md) の D-6 の取消の項と CHECK の一覧、`docs/architecture/` の biz（廃棄の入力と検査）と cmd（CMD-05・06）、[22](../function-design/22-mnt-migration.md) §3.1 の起点の番号。
- [Square の ADR](../adr/2026-12-18-square-register.md) の「入庫、返品、手入力、ほかの入出庫」の表の取消の行と、「これまでの決定との関係」の D-163 の行。`docs/backlog.md` の、廃棄の備考の項目の「廃棄は明細の理由のみ」。
- `docs/spec/requirements-coverage.md`: REQ-204 の「理由付きで」と、SP-204 の「種別・理由」を外す。
- [decision-log](../decision-log.md): D-206 を足し、D-163 の (2) の理由と、(5) の引数を置き換える。
- `docs/function-design/90-traceability.md`（生成）。

応答の形は次のとおり。並びは、日付、明細の順にする。

```
get_month_stock_sheet(month: String) -> MonthStockSheet   // month は YYYY-MM

struct MonthStockSheet {
    receivings: Vec<MonthStockLine>,
    receiving_total: i64,       // 円、税抜
    disposals: Vec<MonthStockLine>,
    disposal_total: i64,        // 円、税抜
}
struct MonthStockLine {
    business_date: String,      // 在庫に入れた日か、捨てた日
    partner_name: Option<String>, // 問屋、無ければメーカー。廃棄はいつも None
    product_name: String,
    stock_unit: ProductStockUnit,
    quantity: i64,
    cost_price_centi: i64,      // 記録した時の原価
    line_cost_centi: String,    // SPEC-UNIT-D6
}
```

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: Test Plan の試験が PASS し（`cargo slot test --lib inventory_service`）、右端の誤りを 1 つずつ入れると、その行の試験が FAIL になる。
- AC2: 次の 2 つの `rg` の出力が 0 行（repo の root で流す）。2 つ目は、設計書に残った引数と項目の `reason` を見る。

  ```
  rg -n "cancel_reason|disposal_type|DisposalType|disposal/damage|record_?[iI]d, reason|reason非空|廃棄[^。|]{0,15}(種別|理由)|取消の(日時[^。]{0,20})?理由|取り消す理由|理由(付き|を付け|キーワード|は必須|は header|（例)|同理由|方向 / 理由|空の理由・|ロス原因" src-tauri src docs --glob '!docs/plans/**' --glob '!docs/decision-log.md'
  rg -n '\breason: (String\s*,?\s*$|&str)|record_id, &reason' docs/function-design/{21-io-inventory-repo,31-biz-inventory-service,44-cmd-inventory}.md
  ```

- AC3: 積む先の最大の版の DB を開くと断られ、表・行・版・操作ログが変わらない。起点の番号はその版より大きい（`cargo slot test --lib base_version` が `ok`）。試験には、断る版と比べる版を数で書く（27〜29 を断り、29 より大きい）。起点の番号から計算すると、番号の上げ忘れに気づけない。
- AC4: `cargo slot test`、`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`、`npm test`、`bash scripts/doc-consistency-check.sh`、`cargo slot run --bin generate_traceability -- --check` が exit 0。

## Design Readiness

判定: ready。引用する正本は Scope の「設計正本」と、[10](../function-design/10-common-rules.md) の SPEC-UNIT-D6・D11。長く残す判断は、理由を decision-log、列を transaction-tables、月の決まりを 31 §12.6d に置く。画面が無いので、L3 は置かない。

### 決めたこと

- **理由と種別は、任意にせず、列ごと無くす。** 新しい画面（下絵 45）は、廃棄では商品と数だけを打ち、取り消しは押すだけで、どちらも聞かない。紙にも欄が無く、「廃棄・破損」と 1 つに書く。列を残すと、いつも同じ値を渡すだけになる。無くすことは owner が決めた（TD-1777、2026-12-24）。要ると分かったら、起点か次の版に列を足す。それまでの分は、理由が分からないまま残る。
- **仕入れの月は、在庫の動きの日で決める。** 仕入れを分けて入れると、1 つの入庫記録の中に、違う日の商品が混ざる。記録の日付で決めると、12 月に入れた分が 1 月の紙に載る。日は、入庫記録と商品コードで在庫の動きから 1 つ引く。翌年の候補を拾う式（`stocktake_repo.rs`。仕入れを分けて入れる計画が置く）と同じなので、先に入った側が 1 か所に置き、後の側はそれを呼ぶ。
- 廃棄は、記録の日付と動きの日がいつも同じなので、記録の日付で決める。
- 原価は、記録した時のものを使う。下絵は商品の今の原価で作るが、それだと、値上げの後に刷り直した紙が前と変わる。
- 相手と商品の名前は、記録の詳細と同じく今の名前を出す。問屋とメーカーの両方がある入庫は、問屋を出す。
- 商品を登録したときの初めの在庫は、入庫記録が無いので載らない。
- **「前の月」を止める印は返さない。** 記録の無い月まで戻っても、空の紙に「この月はありません。」と出るだけで困らない。この文は下絵にもうある。
- この PR で、画面に出る文は増えない。「理由は必須です」と「取り消す理由を入れてください」の 2 つが消える。

### 試しの結果

仕入れを分けて入れる計画の試作の copy に、列を外す形と月の紙を載せ、本番の関数で流した。command は `cargo slot test --offline --test scen -- --nocapture`。

- 分けて入れた仕入れ: 12/28 に届いた仕入れの一部を先に入れ、続きの 2 商品を 1/4 に 1 回で入れた。そのうち 1 つは、12/30 に数えて「はい」と答えた品。入庫記録の日付は 1/4 だが、数えた品は 12/30 の行として 12 月に、もう 1 つは 1 月に載った。
- T1 の表と T2 の月は、期待のとおりだった。理由を渡さない取り消しで在庫が元に戻り、2 度目は断られた。その試作に前からある場面 46 本も通った。
- Test Plan の誤り 11 通りを 1 つずつ入れると、どれも T1 か T2 に当たる試しが落ちた。
- 速さ: 5 年分（入庫と廃棄の明細が 30,000 行ずつ）の合成の DB で、500 行ずつの月を読むのに 128 ミリ秒（最適化していない build の 1 回）。索引は足さない。
- 試していないこと: 既存の試験の書き直し、起点の番号を上げること、clippy、`bindings.ts`。

### 並走の計画

| 計画 | 扱い |
|---|---|
| 仕入れを分けて入れる（`docs/be-receiving-followup`） | 順は問わない。在庫に入れた日を引く式を、後の側が呼ぶ |
| 問屋のまとめ（`docs/supplier-merge-slim`） | まとめた後の紙には、まとめた先の名前が出る |
| 画面をつなぐ PR | 廃棄の要求に種別と理由を、取り消しに理由を渡さない。「前の月」はいつも押せる。在庫より多い廃棄を、下絵のとおり止めるかも、そこで決める（裏側は通して知らせる）。入れた後の「原価が違う」は、その入庫を取り消し、直した原価で入れ直す。商品の原価だけを直すと、紙は古い原価のまま残る。紙の仕入れの列の名は「在庫に入れた日」にする。下絵は続きも届いた日の月に載せるが、この計画では入れた月に載る。紙を見せるときに、翌年に払う仕入れも 12 月の合計に入ること（下絵も同じ）を店主に確かめる |

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-204 廃棄の検証と保存 | 31 §12.6・§12.8、44 §23.7、transaction-tables | `create_disposal` | 既存の `test_create_disposal_req204_*`、値を替える `test_disposal_fingerprint_fixed_value_req204` | 数・原価・日付の検査は変えない |
| REQ-206・208 / D-163、TRACE-D4・D10 取り消しと記録 | 31 §12.6c、44 §23.7b、transaction-tables の「取消の列」、65 | `cancel_inventory_record` | 既存の `cancel.rs` の試験、AC2 | 求め直しと、取り消せる種類は変えない |
| REQ-201・204 月の紙（TD-060・106） | 31 §12.6d、21 §10.5c、44 §23.7 | `get_month_stock_sheet`・`month_sheet_repo` | T1・T2 | 印刷と見た目は画面の PR |
| SPEC-UNIT-D6・D11 金額と単位 | 10、31 の「単位と原価の精度の契約」 | 同上。`cost_line_centi`・`cost_total_yen`・`check_safe_integer` を呼ぶ | T1 | 共通の関数は変えない |
| 業務日の形と暦 | 31 の `validate_business_date` | 月に `-01` を付けて、同じ検査に通す | T2 | — |
| MNT-03・REQ-903 起点の版 | 22 | 起点の SQL と番号 | AC3 | 断る仕組みは変えない |
| command の登録と型 | 44 §23.13 | `lib.rs`・`bindings.ts` | `design_compliance_test`・`architecture_test`、生成の差分 | 画面は後 |

## Test Plan

合成のデータだけを使い、期待値は手で計算した値を書く。右端の誤りを 1 つずつ入れて落ちることを確かめ、元に戻してもう一度通す。名前の頭の `test_get_month_stock_sheet_req201_req204_` は省く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 月の行と金額 | ほかの月に入れた分か、取り消した記録が載る。行が重なる。原価を変えると前の月の額が変わる。長さの商品が 100 倍になる | 新規・BIZ | `lines_and_totals` | 記録の日付か、保存した日で月を決める。在庫の動きと直に結んで行を増やす。入庫か廃棄の片方で取り消しを見ない。明細の番号だけで並べる。問屋よりメーカーを先に出す。商品の今の原価を使う。基準の数を 1 にする。行を円に丸めてから足す |
| T2 月の形 | 誤った月を、空の月として返す | 新規・BIZ・negative | `rejects_invalid_month`（`2026-13`・`2026-1`・`2026/12`・空・`abcé-1`・`2026-12-01`） | 月の検査を外す |

T1 の記録は次のとおり。保存した後で、全商品の今の原価を 999.00 円に変えてから、2026 年 12 月を読む。

| 記録 | 中身 | 期待 |
|---|---|---|
| 入庫 12/31（先に保存） | メーカーだけ。C 1個 × 0.46円、C 1個 × 1.00円 | 4・5 行目、`46`・`100` |
| 入庫 12/01 | 問屋とメーカー。B 1.53m × 385.00円、A 3個 × 83.33円 | 1・2 行目、問屋の名前、`58905`・`24999` |
| 入庫 1/4。C の在庫の動きだけを 12/30 に替える | A 1個 × 1.00円、C 2個 × 0.50円 | C だけが 3 行目、`100`。A は 1 月に載る |
| 入庫 11/30 と 1/1、取り消した 12/05 | A | 載らない |
| 廃棄 12/20 | A 2個 × 83.33円、B 0.07m × 385.00円 | `16666`・`2695`、相手は無し |
| 廃棄 11/30、取り消した 12/20 | A | 載らない |

仕入れの合計は 589.05 + 249.99 + 1.00 + 0.46 + 1.00 = 841.50 で 842円、廃棄の合計は 166.66 + 26.95 = 193.61 で 194円。商品 A と B は初めの在庫を持ち、それも載らない。記録の無い月は、空の一覧と合計 0 を返す。

**消すか書き替える試験。** 消すのは、確かめていた決まりが無くなる所だけ。

- 試験ごと消す: `test_create_disposal_req204_validation_empty_reason`、`test_insert_disposal_req204_check_disposal_type`、`test_disposal_items_req204_reason_no_check`。
- 一部を消す。残る確かめの中身と順は変えない。
  - `finite_enum_contract_tests.rs` の `DisposalType` の行。
  - `cancel.rs`: `test_cancel_inventory_record_rejects_and_leaves_db_unchanged_req208` の空の理由の 5 とおり。`test_cancel_receiving_voids_own_movements_and_recomputes_req208` と `inventory_records_status_canceled_for_three_record_types` の、理由の確かめ。
  - `migration.rs` の `test_check_constraints_req208_record_headers`: 日時と理由の片方だけか、空白だけの理由を断る確かめ。
- 期待値を替える: `test_disposal_fingerprint_fixed_value_req204` と、起点の試験の 4 本。列の一覧には `disposal_items` を足す。

ほかの試験は、外した項目を渡している所だけを直す。
