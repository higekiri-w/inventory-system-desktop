# 旧レジの code・表・設計書を消し、DB の版を 1 つに畳む

## Workflow State

- Risk: R4
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R4

Reason: 表と列を消し、復元の後の採番の決め方を変え、これより前の版の DB と控えを開けなくする（[Risk Tiers](../DEV_WORKFLOW.md#risk-tiers) の「破壊的なデータの lifecycle、backup の復元」）。守るべき本番の DB・試験の DB・控えは無い（[project-memory](../project-memory.md) の Stable Facts、TD-1161・1162・1258）。

## Goal

owner は、Square への切替を待たずに、旧レジの code・表・設計書を main から消すと決めた（TD-1755、2026-12-23）。古いものが目に入ると、次の設計の入力になってしまうからだ（TD-1753・1754）。D-194 の L11・L12 を切替の後に置いた順と、TD-1733 の「入口の切替まで残す」は、この決定で置き換える。

Goal Invariant:

### 最小完了条件

- 旧レジの読取り・書出し・取込みと、画面の無くなった返品・手で入れる売上・旧い売上の集計が、code・表・設計書のどれにも無い。
- 残る仕事（商品、取引先、仕入れ、廃棄、詰め替え、在庫、棚卸し、控え、設定、ログ）が、売上の記録が 1 件も無くても最後まで動く。
- 控えを戻した直後に、待たずに店内コードを発番でき、控えの後に出した番号を使い直さない。

### 失敗定義

- 棚卸しを、売上が無いことを理由に終えられない。
- 復元の後に、発番が止まったままになる。または、前に出した番号が別の品に付く。
- 古い版の DB か控えを開いたときに、file が書き変わる、または空の DB で始まる。
- 残す契約の test が、書き直されずに消える。
- 消した物の説明が、`docs/archive/` か新しい文書に残る。

### 非目的

- 会計を読んで在庫・日計・返品につなぐこと（L4〜L7）。それまで、開発の版は売上を取り込めない（TD-1755 で了承済み）。
- 画面。旧レジ用の画面は、画面の入替えの PR（`docs/ui-port-plan`）が先に消す。
- 控えの保存先が旧レジの SD かを確かめる守り（`REGISTER_SD_FOLDER` ほか）。同じ file を直す自動の控えの lane の後に、小さい PR で外す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

始める条件は 2 つ。画面の入替えの PR が main に入っていること（今の画面が、消す command を呼んでいる）。実装済みの [PR #423](https://github.com/higekiri-w/inventory-system-desktop/pull/423) が先に入っていること。

数は、`5befae01` の隔離した copy で実際に消して測った。測り方は「試しの結果」に書く。

### 消すもの

| 対象 | 数 | 中身 |
|---|---|---|
| Rust の file | 47（ほかに版の file 24） | `biz/`: `csv_import_service/`・`daily_report_import_service/`・`plu_export_service.rs`・`sales_service.rs`・`stock_ledger/settlement.rs`・`inventory_service/{manual_sale,returns}.rs`。`cmd/`: `csv_import`・`daily_report_import`・`plu_export`・`sales`・`manual_sale`・`return` の `_cmd.rs`。`db/`: `ej`・`plu_slot`・`sales`・`manual_sale`・`return` の `_repo.rs`。`io/`: `z004_parser`・`daily_report_parser`・`ej_parser`・`register_sd`・`register_sd_move`・`pos_source_copy`・`plu_formatter`・`image_manager`・`l3_fixtures` |
| command | 31（105 → 74） | 上の 6 つの `_cmd.rs` の全部と `save_receipt_image` |
| 表 | 13（37 → 24） | `csv_imports`・`csv_import_errors`・`sale_records`・`daily_report_*` の 4 つ・`ej_records`・`plu_slots`・`return_records`・`return_items`・`manual_sales`・`manual_sale_items` |
| 残す表の列 | 12 | `products`: `plu_dirty`・`plu_exported_at`・`plu_target`・`pos_stock_sync`。`departments`: `z005_name`・`code_prefix`・`next_seq`。`inventory_movements`: `phase`・`settlement_no`。`stock_counts`: `settlement_no`・`seen_import_id`。`stocktakes`: `cutoff_import_id` |
| 設定の key | 8 | `plu_export_id`、`plu_register_snapshot_*` の 4 つ、`instore_issue_wait`・`instore_issue_baseline`、`restore_sales_reimport_since` |
| 依存 | 1 | `base64` |
| 設計書 | 15 file、6,945 行 | `docs/function-design/` の 23・24・25・29（2 本）・32・33・34・37・41・45、`docs/db-design/{pos,plu}-tables.md`、置き換え済みの ADR 2 本（`2026-09-18-stocktake-time-evidence.md`・`2026-09-23-legacy-stocktake-z004-write-stop.md`） |
| 試験のデータと検査 | 34 file と 1 本 | `tests/fixtures/` の全部、`src-tauri/tests/import_internal_contract_test.rs`。手順書 `docs/plu-export-and-real-csv-verification.md` ほかは画面の入替えの PR が消すので、残っていればここで消す |

34 は、会計の芯（PR #427）の §19.8 が先に main に入っていれば、その節だけを残す。

### 絡む所を、外した後にどう動かすか

| 所 | 外した後の動き |
|---|---|
| 在庫の求め直し（`biz/stock_ledger.rs`） | 数を保存すると、その日より前の入出庫は数に入っているとみなし、後の分を足し引きする。同じ日の分は「数え直し」の印を付ける。「入れ直す」なら、保存した時点までの記録は全部入っている。印の理由は、同じ日の入出庫と、同じ日の違う数の 2 つだけになる |
| 棚卸しの完了（`biz/stocktake_service.rs`） | 数え直しと未計数が無く、基準日の後の初期在庫を選んであれば終えられる。売上を読み終えたかの確かめは、会計を在庫につなぐ L6 で新しく入れる。それまでは売上が無いので、評価額に漏れは出ない |
| 復元の後の採番（`mnt/restore.rs`・`db/instore_code_repo.rs`） | 待たない。今の採番の表が控えの予約を全部含めば、そのまま引き継ぐ。読めない、初期のまま（新しい PC）、控えの予約が欠けるときは、控えの表を使い、次の番号を両方の大きいほうから枝番 100・仲間番号 1,000 だけ進める（TD-1173）。番号は使い直さない（TD-108）。発番待ちの error と検査は消す |
| 番号の重なりの検査（`biz/instore_code.rs`） | 商品、予約、店内コード、JAN だけを見る。旧レジに入っている番号との重なりは見ない |
| 商品の登録・変更・CSV | 「PLU 対象」と「在庫連動」を聞かず、CSV に旧い 2 列があっても読まない。売価を直しても、書出し待ちの印は付かない。売れた品の在庫を動かすかは、会計の行ごとに決める（L5・L6） |
| 廃棄・仕入れ・詰め替えの取消 | 今と同じ。無効にする入出庫を引く関数を `db/inventory_repo.rs` に移す |
| 履歴と記録の一覧 | 種類から売上・返品・手で入れる売上・CSV を外す。並びは、業務日、保存した日時の順になる |
| 在庫の詳細 | 「最後に売れた日」を返さない。L7 で会計から返す |
| 整合性の検査 | 同じ JAN の品を違反として並べない。色違いは正しい登録だからだ |
| 見本のデータ（`seed_demo.rs`） | 商品と初期在庫だけを入れる |

### DB の版を畳む

| | 消す migration を 1 本足す | 起点の版に畳む（採る） |
|---|---|---|
| 書くもの | 13 表と、5 表の 12 列を消す SQL と、残す行が変わらない試験 | 今の形をそのまま書いた SQL 1 本 |
| 残るもの | 版の file 24 本と、旧レジの表の定義 | 無し |
| 今の DB と控え | 引き継げる | 引き継げない。引き継ぐ相手が無い |

1. 起点の版の番号は、main の最大の版より 1 大きくする。今は v24 までなので v25。1 から振り直すと、古い DB と見分けられなくなる。ほかの lane が先に版を足せば、その表も起点に含め、番号を取り直す。
2. 起点より前の版の DB は、移行の前の控えも作らず、何も書かずに断る。起動は「使い始める前の版のデータなので開けない」と出して止まる。控えから戻すときも同じ理由で断り、今の DB に戻る。
3. 店に入れる版から後は、起点を直さず、1 段ずつの移行を足す。移行の前に取った控えへ戻せることを、導入の前の関門に書く（`docs/Plans.md`、[22](../function-design/22-mnt-migration.md)）。
4. 起動の前の控えの test（MNT-03-D26）は、当てる移行が 1 本も無いと成り立たない。版の一覧を引数で渡し、起点と合成の 1 本で確かめる。

### 文書

- `docs/decision-log.md` に次の空き番号で決定を足す。中身は、待たずに消すこと、畳む条件の 3 つ、消した物を branch にだけ残すこと。[Square の ADR](../adr/2026-12-18-square-register.md) は、L2 の発番の部分・L10〜L12・D13・D14・「変更先の表」・「設計書の節の行き先」を消すか直す。L6 に「売上を読み終えたかを完了の条件に入れる」を書く。
- 残す設計書の旧レジの節を消す: 10・20・21・22・26・30・31・35・36・38・40・42・43・44・65・70・71、`docs/db-design/` の残り 3 本、`docs/architecture/` の 5 本、`DB_DESIGN.md`・`FUNCTION_DESIGN.md`・`ARCHITECTURE.md`、棚卸しの ADR、`docs/diagrams/` の 2 本。「前は…だった」とは書かない。
- 要件: REQ-403・906・907 を消す。REQ-202・203・401・402・501・502・908 は店の仕事として残るので、`deferred` にして新しい担当（L3〜L7）を書く。
- `docs/backlog.md`: 旧レジの語に当たる 85 項目を 1 つずつ見て、旧レジだけの項目を消す。
- 毎回読む所: `docs/project-memory.md`（当たる行 132。「POS Facts」「レジ・レジスターツール」は消し、店の仕事の事実は残す）、`project-profile.md` 27、`quality/review-checklist.md` 8、`Plans.md` 8、`DOC_STYLE_GUIDE.md` 5、`code_review.md` 4、`AGENT_OPERATING_MANUAL.md` 4、`DEV_WORKFLOW.md` 4、`PROJECT_HANDOFF.md` 3、`README.md` 2。`CLAUDE.md` と自前の skill は 0。`AGENTS.md` の 1 行は、店のデータを commit しない守りなので残す。
- 保護の範囲: この PR は触らない。上の `DEV_WORKFLOW.md`・`AGENT_OPERATING_MANUAL.md` の行が印の中にあれば、残して別の R3 に回す。
- `.gitignore` の実データの規則は消さない。手元に残る file を commit しないための守りだ。

### 検査と生成物

`scripts/doc-consistency-check.sh`（消す設計書を名指す検査）、`design_compliance_test.rs`（対応表）、`architecture_test.rs`（許可の表 11 行）、`seed_test.rs`、`finite_enum_contract_tests.rs`、`src/lib/bindings.ts` と `90-traceability.md` の再生成。

### 置き場

消した物は `docs/archive/` へ移さず、branch `keep/old-register` にだけ残す（TD-1754）。指すのは、下の表の 1 本目を merge する直前の main。branch は Coordinator が上げ、Writer の発注書に「読まない」と書く。

## 順番

| 順 | PR | Risk | 中身 |
|---|---|---|---|
| 1 | 古い文書 | R2 | `docs/archive/` 559 file・`docs/research/` 23 file・`docs/plans/test-matrices/` 12 file（計 131,339 行）を消し、指す link を文字にする |
| 2 | 計画を消せるようにする | R3 | `scripts/pr-gate.py` は、merge 済みの計画を `docs/archive/plans/` へ移すときしか `docs/plans/` から外せない。merge 済みなら消してよい形にする。[DEV_WORKFLOW](../DEV_WORKFLOW.md) の「merge の後も動かさない」も直す |
| 3 | 終わった計画 | R2 | `docs/plans/` の merge 済みの 77 file（17,452 行）を消す |
| 4 | 画面の入替え | R3 | 別の計画 |
| 5 | この packet | R4 | commit は 4 つに分ける: 旧レジの code と復元の採番と完了の条件、返品・手で入れる売上・旧い集計、版を畳む、文書 |

- 1〜3 は code と無関係に、すぐ始められる。Markdown は 190,925 行から 42,134 行になる。
- 1 は、`scripts/tests/codex-safe-wrappers.test.sh` が名指す file を 1 か所替える。
- 5 を 2 本に分ける案は採らない。先に code だけを消すと、必ず値の要る列に意味の無い値を書き続ける code と test を、一度書いてから消すことになる。計画の審査で畳む部分に P1 が残れば、3 つ目の commit を別の PR に分ける。

**会計の芯（PR #427）は、これの後に入れるほうが小さい。** どちらも旧い表と新しい表を結ばないので、重なるのは登録の行と版の番号だけだ。先に消せば、芯の migration は起点の次の 1 本になり、起点に芯の 7 表を混ぜずに済む。Rust の test も 1,959 本から 1,000 本前後に減る。芯が先に実装を終えたら待たせず、起点に 7 表を含める。

| ほかの計画 | 影響 |
|---|---|
| 店内コードの発番を旧レジの番号と分ける計画（`docs/number-sources-plan`） | 要らなくなる。この PR が番号の出どころごと消す |
| 棚卸しの裏側の直し、数の取消、棚卸しの一覧 | 同じ関数を直す。後に入れれば、精算の条件と「在庫連動」の失敗定義が消えて小さくなる |
| 価格だけの CSV | 後に入れる。旧い 2 列の読取りを切り出さずに済む |
| 仕入れの見込み、仕入れの続き、取引先・問屋の統合、部門、商品の一覧、理由と月の紙 | 列を足すものは、版の番号だけを取り直す。部門は、消す 3 列に触れていれば外す |
| 自動の控え | `AppState` の欄が 1 つになるので、後のほうが小さい |

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: `git ls-files src-tauri/src` に「消すもの」の file が無い。`bash scripts/check-command-drift.sh` が exit 0。
- AC2: 新しい DB の表が 24 で、「消すもの」の列が無い（`cargo slot test --lib migration`）。
- AC3: `rg -in "z00[1245]|\bplu\b|plu_|_plu\b|settlement|精算|csv_import_service|daily_report|register_sd\b|ej_record|cv17|casio|pos_stock_sync|issue_wait" src-tauri/src` の当たりが、控えの保存先の守りだけになる。
- AC4: `cargo slot test --lib stocktake` が全部 `ok`。売上が 0 件の棚卸しを、開始・計数・完了まで進められ、評価数量が基準日で切った在庫になる。
- AC5: `cargo slot test --lib numbering_req901` が全部 `ok`。復元の後の採番が、Test Plan の 6 つの場面で決めた番号になり、すぐ発番できる。
- AC6: `cargo slot test --lib base_version` が全部 `ok`。版 1 と 24 の DB を起動と復元で断り、file の中身が 1 byte も変わらない。
- AC7: `cargo slot test`・`cargo slot fmt --check`・`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`・`npm test`・`npm run build`、`bash scripts/doc-consistency-check.sh`、`generate_traceability -- --check`、`bash scripts/tests/run-workflow-tests.sh` が exit 0。
- AC8: 残る file から消えた test を `git diff origin/main -- src-tauri` で全部拾い、1 本ずつ「旧レジの契約だけ」か、書き直した test の名前を PR に書く。どちらでもないものは 0。
- AC9: `docs/archive/` に file が増えない。`python3` で ADR の `DOC_RE` を流し、「毎回読む所」の当たりが、残す理由を書いた行だけになる。

## Design Readiness

- 引用する設計正本: 棚卸しの ADR の SPEC-STK-CNT-D1〜D11、71 §71.7（MNT-01-D13・D15）、22 §3・§25（MNT-03-D11・D26）、30 §4.3、Square の ADR の D13・D14・L2・L10〜L12。
- 必要な設計成果物: この PR で直す（上の「文書」）。設計の commit を実装の前に置く。
- 既存の test を消す理由: AGENTS.md が禁じるのは、通らない test を都合で外して、残る守りを弱めることだ。消す test は、対象の code か、対象の契約が無くなる。残す契約の test は書き直す。
- 前提: 本物のデータの入った DB と控えが無いこと。開発用の DB は作り直す。実装を始める前に、owner の Windows に残したい DB が無いかを Coordinator が確かめる。
- 延期した gap: 売上を読み終えたかの確かめ（L6）、最後に売れた日（L7）、控えの後に出した番号を Square と照らすこと（L8）。どれも店に配る版の前に閉じる。
- 絶対保証の抜け道: 「番号を使い直さない」は、控えの後に別の PC で、仲間を 1,000 個より多く、または 1 つの仲間で枝番を 100 より多く出していると破れる。今の幅と同じ限界で、L8 が Square の品と照らして閉じる。
- 判定: ready。

### 試しの結果

`5befae01` の隔離した copy で、この packet の「消すもの」を全部消した。

- 製品の code は、削除 56,474 行・追加 194 行（test の直しを除く。消した file の中の test は含む。`git diff HEAD`）で `cargo slot check` と `cargo slot clippy --lib -- -D warnings` が通った。`bindings.ts` は 1,081 行減る。
- Rust の test は、`#[test]` の数で 2,014 本。865 本は消した file の中にあり、一緒に消える。残る file から 205 本が compile できずに外れ、そのうち旧レジの契約だけのものがおよそ 95 本、書き直して残すものがおよそ 110 本（名前で分けた概数。棚卸しの 32 本、復元の 16 本が多い）。
- 残りを流すと、lib の 864 本が通り、52 本が落ちた。ほかに `architecture_test` の許可の表の 1 本が落ちた。理由は全部、消した列・表・項目を test が直に書いているか、数と一覧の期待が古いことだった。この 53 本も書き直すか、旧レジの契約なら消す。
- 上の 864 本には、新しい test 10 本（売上 0 件の完了、採番の 6 つの場面、版の断り 3 本）と、数を直した求め直しの性質の test が入っている。
- 設計書 15 本と試験のデータを消すと、文書の検査の error は 13 件だけだった（図の link 7、`cmd/mod.rs` の comment 5、31 の関数名 1）。
- 順番の 1〜3 を全部消した copy で、`doc-consistency-check.sh`、`generate_traceability -- --check`、`run-workflow-tests.sh` が通った。1 だけの copy も、文書の検査が error 0 で通り、終わった計画の link 切れが警告 20 件で出る。`pr-gate.py` の今の試験が、計画を消すだけの差分を止めることも確かめた。
- 確かめていない: 画面の入替えの後の copy での build、Windows での起動、`pr-gate.py` の直し、残す設計書の節を消した後の検査。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| TD-1755、D-194、SPEC-SQ-D13・D14 | Square の ADR | 消す順を前倒しする | AC1・AC3 | 非対象 |
| SPEC-STK-CNT-D1〜D3・D5・D9、REQ-205 | 棚卸しの ADR、31・35 | 求め直しから精算を外す | T1・T2 | 非対象 |
| SPEC-STK-CNT-D4・D7・D8・D11、BIZ-01-D2 | 同上、30 | 契約ごと消す | AC3 | 非対象 |
| SPEC-STK-CNT-D6、D-167・D-178 | 35 | 完了の条件から精算を外す。基準日・翌年の分は変えない | T3・T4 | 非対象 |
| MNT-01-D13・D15 | 71 §71.7 | 契約ごと消す | AC3 | 非対象 |
| D-188、TD-108・1173、REQ-901 | 30 §4.3、71 §71.7 | 待たずに採番を続ける | T5〜T10 | 復元の画面をつなぐ PR で L3 |
| MNT-03-D11・D26、REQ-903 | 22 §3・§25 | 起点の版、古い版の断り、移行の前の控え | T11〜T14 | 非対象 |
| D-163、REQ-206〜208 | 65、31 §12.6c | 取り消せる種類と履歴の種類を減らす | T15 | 非対象 |
| D-083 | architecture | 許可の表を減らす | `biz_mnt_direct_db_io_reexport_allowlist` | 非対象 |
| D-030 | npm の供給網 | npm の依存は変えない | 非対象 | 非対象 |

## Test Plan

T1〜T3・T5〜T13 は試しで書き、通ることを見た。`Test Name` はその名前。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 SPEC-STK-CNT-D2・D3 | 数と入出庫の前後の取り違え | 性質 | `test_stock_ledger_req205_prop_*`・`test_stock_ledger_req201_prop_no_counts_is_movement_sum` | 小さい入力 11,679 通りのどれかで、範囲に在庫が入らない、並びで結果が変わる、入れ直しても印が残る |
| T2 SPEC-STK-CNT-D3 | 理由が増える・減る | 結合（DB） | 今ある `test_stock_ledger_req205_*` | 同じ日の入出庫か、違う数の印が落ちる |
| T3 SPEC-STK-CNT-D6 | 売上が無いと終えられない | 結合（DB） | `test_complete_stocktake_req205_without_any_sales_completes` | 精算の条件が残る、未計数を通す、基準日の後の仕入れを評価に入れる |
| T4 SPEC-STK-CNT-D6・D-167・D-178 | 評価額の決まりの巻き添え | 結合（DB） | 外れた 32 本（完了、評価額、翌年の分、記録の詳細）の書き直し | 丸め、翌年の分、0 で止める、完了の後の差のどれかが変わる |
| T5 TD-1173 | 新しい PC で止まる・二重に進む | 結合（DB） | `test_restore_numbering_req901_new_pc_skips_once_and_issues_at_once` | 発番待ちが残る、進めない、戻し直しでもう一度進める |
| T6 TD-108 | まだ 1 つも発番していない控え | 結合（DB） | `test_restore_numbering_req901_never_issued_backup_still_skips` | 初期の表をそのまま使い、前の PC が控えの後に出した番号を出す |
| T7 REQ-901 | 今の DB が読めない | 結合（DB） | `test_restore_numbering_req901_unreadable_current_db_skips` | 復元ごと失敗する、進めずに控えの続きから出す |
| T8 REQ-901 | 同じ PC で番号を無駄にする | 結合（DB） | `test_restore_numbering_req901_same_pc_keeps_current_table` | 今の表を捨てる、控えの後の番号を使い直す |
| T9 REQ-901 | 控えの予約が今の表に無い | 結合（DB） | `test_restore_numbering_req901_other_lineage_starts_from_larger_side` | 大きいほうを取らず、今の DB が出した番号へ戻る |
| T10 REQ-901 | 上限で復元が失敗する | 境界 | `test_restore_numbering_req901_skip_stops_at_limit` | 進めた値が表の CHECK を越える |
| T11 REQ-903 | 古い DB を書き変える | 結合（file） | `test_migration_req903_db_before_base_version_is_refused_without_writes` | 版 1 か 24 を通す、断る前に表を作る |
| T12 REQ-903 | 番号の使い直し | 結合（DB） | `test_migration_req903_base_version_is_above_every_folded_version` | 起点が 24 以下になる |
| T13 REQ-901・903 | 古い控えで今の DB を失う | 結合（file） | `test_restore_req903_backup_before_base_version_is_refused` | 控えを通す、今の DB に戻らない、控えの file が変わる |
| T14 MNT-03-D26 | 移行の前の控えの試験が空になる | 結合（file） | 今ある `test_startup_req903_d26_*` を、合成の移行 1 本で流す | 起点の後の移行の前に控えを作らない。古い版で控えを作る |
| T15 D-163 | 取消が効かない | 結合（DB） | 外れた取消と履歴の test の書き直し | 取り消した記録の入出庫が在庫に残る |
| 復元の割当 | 途中の失敗で今の DB を失う | 失敗の注入 | 今ある `test_restore_csv_lines_*`・`test_restore_assignment_*` | 採番の書込みの失敗で、復元の前の DB に戻らない |

実装の後、次を 1 つずつ入れて、上の test が落ちることを見てから戻す: 進める幅を 0 にする。大きいほうを取らない。初期の表を引き継ぐ。上限で止めない。版の断りを表を作った後に置く。完了の条件から未計数を外す。同じ日の入出庫を「入っていない」と決める。取消で入出庫を無効にしない。

## Recovery

- merge の後に誤りが見つかったら、`git revert` で戻す。店のデータは無いので、code だけが戻ればよい。新しい版で作った開発用の DB は、古い code が「新しすぎる」と断るので作り直す。
- ほかの lane が版を足した後は revert が効きにくい。そのときは `keep/old-register` から要る所だけを取り出す。
- Square をやめて旧レジへ戻す場合も、同じ branch から戻す。手間がかかることは TD-1755 で見せてある。

## Data Safety

- 消すのは tracked の file と、これから作る DB の表の定義だけ。手元の DB・控え・SD の写しの file は、この PR の code も作業も消さない。
- 古い版の DB と控えは、断るだけで中身を変えない（AC6）。使い終わった開発用の file を消すのは owner が決める。
- 実データを読まない。試験は合成の値だけを使う。
