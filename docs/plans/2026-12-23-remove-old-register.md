# 旧レジの code・表・設計書を消し、DB の版を 1 つに畳む

## Workflow State

- Risk: R4
- Plan Commit: d488c07abb58a20d0fa87b136d494e9264134756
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
- 控えを戻した直後に、待たずに店内コードを発番でき、復元のときに読めた店内コードをもう一度発番しない。

### 失敗定義

- 棚卸しを、売上が無いことを理由に終えられない。
- 復元の後に、発番が止まったままになる。または、復元のときに読めた店内コードを、別の品にもう一度発番する。
- 戻せない file（版が無い、起点より前の版）を選んで、復元が成功したことになる。または、今の DB を失う。
- 残す契約の test が、移されも書き直されもせずに消える。
- 消した物の説明が、`docs/archive/` か新しい文書に残る。

### 非目的

- 会計を読んで在庫・日計・返品につなぐこと（L4〜L7）。入口を開く L10 まで、開発の版は売上を取り込めない（TD-1755 で了承済み）。
- 画面。画面の入れ替えの計画（`docs/ui-port-plan` の A）が先に消す。
- 復元で読めない番号との重なりを無くすこと。番号の作り方を替える計画か、ADR の L8 が閉じる（「残る限界」）。
- 控えの保存先が旧レジの SD かを確かめる守り（`REGISTER_SD_FOLDER` ほか）。同じ file を直す自動の控えの lane の後に、小さい PR で外す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

始める条件は 1 つ。main の `src/`（生成物の `src/lib/bindings.ts` を除く）に、下の表の command の呼出しが無いこと。

### 消すもの

| 対象 | 中身 |
|---|---|
| Rust の file | `biz/`: `csv_import_service/`・`daily_report_import_service/`・`plu_export_service.rs`・`sales_service.rs`・`stock_ledger/settlement.rs`・`inventory_service/{manual_sale,returns}.rs`。`cmd/`: `csv_import`・`daily_report_import`・`plu_export`・`sales`・`manual_sale`・`return` の `_cmd.rs`。`db/`: `ej`・`plu_slot`・`sales`・`manual_sale`・`return` の `_repo.rs` と `schema_v1.rs`〜`schema_v24.rs`。`io/`: `z004_parser`・`daily_report_parser`・`ej_parser`・`register_sd`・`register_sd_move`・`pos_source_copy`・`plu_formatter`・`image_manager`・`l3_fixtures` |
| command | 上の 6 つの `_cmd.rs` の全部と `save_receipt_image` |
| 表 | `csv_imports`・`csv_import_errors`・`sale_records`・`daily_report_*` の 4 つ・`ej_records`・`plu_slots`・`return_records`・`return_items`・`manual_sales`・`manual_sale_items` |
| 残す表の列 | `products`: `plu_dirty`・`plu_exported_at`・`plu_target`・`pos_stock_sync`。`departments`: `z005_name`・`code_prefix`・`next_seq`。`inventory_movements`: `phase`・`settlement_no`。`stock_counts`: `settlement_no`・`seen_import_id`。`stocktakes`: `cutoff_import_id` |
| 設定の key | `plu_export_id`、`plu_register_snapshot_*`、`instore_issue_wait`・`instore_issue_baseline`、`restore_sales_reimport_since` |
| 残す file の中 | 作業フォルダの旧い DB の取込み（`db/mod.rs` の `migrate_legacy_db` と、起動の呼出し）。移行の前の控えから PLU の照合日時を消す所（`mnt/backup.rs` の `clear_plu_snapshot_at`） |
| 依存 | `base64` |
| 設計書 | `docs/function-design/` の 23・24・25・28・29（2 本）・32・33・34・37・41・45、`docs/db-design/{pos,plu}-tables.md`、置き換え済みの ADR 2 本（`2026-09-18-stocktake-time-evidence.md`・`2026-09-23-legacy-stocktake-z004-write-stop.md`）、`docs/migration-recovery-runbook.md`、`docs/inventory_system_erd.html` |
| 試験のデータと検査 | `tests/fixtures/` の全部。`src-tauri/tests/import_internal_contract_test.rs` は、消した語が戻らないことを見る 2 本（`test_active_sales_import_vocabulary_sweep_i_g1`・`test_sweep_dir_for_tokens_skips_known_generated_paths`）だけを残す。1 本目の 7 語は、`plu_slots`・`sale_records`・`csv_imports`・`daily_report_imports`・`ej_records`・`settlement_no`・`plu_export_service` に置き換える。file の名と `doc_import` の登録は変えない |

34 は、会計の芯（PR #427）の §19.8 が先に main に入っていれば、その節だけを残す。

29 には、残る code の契約が 2 つある。消す前に 71 へ移す。取外しできる drive の並べ方と、Windows の error の窓を抑える guard（§29.7.4 手順 1。`io/removable_drive.rs`）は §71.11.3 へ。既存の file を置き換えない移動（§29.9.1。`io::move_no_replace`）は §71.4.1 へ。

### 絡む所を、外した後にどう動かすか

| 所 | 外した後の動き |
|---|---|
| 在庫の求め直し（`biz/stock_ledger.rs`） | 数を保存すると、その日より前の入出庫は数に入っているとみなし、後の分を足し引きする。同じ日の分は「数え直し」の印を付ける。「入れ直す」なら、保存した時点までの記録は全部入っている。印の理由は、同じ日の入出庫と、同じ日の違う数の 2 つだけになる |
| 棚卸しの完了（`biz/stocktake_service.rs`） | 数え直しと未計数が無く、基準日の後の初期在庫を選んであれば終えられる。売上を読み終えたかの確かめは、L6 で入れる |
| 復元の後の採番（`mnt/restore.rs`・`db/instore_code_repo.rs`） | 待たない。控えの表に、読めた今の表の予約を足す（ぶつかれば控えが勝つ）。次の番号は、控え・今の表・読めた商品・欠けた品の番号の一番大きいほうから、いつも枝番 100・仲間番号 1,000 を進める（TD-1173）。読めないものは飛ばす。引き継ぐかの判定、発番待ちの error と検査、結果の `used_backup_allocation` は消す |
| 復元した事実 | `restore_missing_products` は復元のたびに必ず書く（0 件なら空の配列）。この key が在ることを「復元した DB」の印と決め、43 と 71 に書く。商品 CSV の案内は、つなぐ PR がこれを読む |
| 復元と確かめで開く file（`db/mod.rs`・`mnt/backup.rs`） | 復元で開くときは、起点の SQL の前に、起点より小さい版（版の無い 0 と、負の版も）を全部断り、今の DB に戻す。確かめ（`inspect_backup`）は、版が起点より小さい file を読めない控えとして返す。使える控えかの判定・PC の外への写し・画面の確かめが、この 1 か所を通る。空の file から DB を作るのは起動だけ。22 の MNT-03-D11 の「復元への波及」を、この形に直す |
| 番号の重なりの検査（`biz/instore_code.rs`） | 商品、予約、店内コード、JAN だけを見る |
| 商品の登録・変更・CSV | 「PLU 対象」と「在庫連動」を聞かず、CSV に旧い 2 列があっても読まない。売れた品の在庫を動かすかは、会計の行ごとに決める（L5・L6） |
| 廃棄・仕入れ・詰め替えの取消 | 今と同じ。入出庫を無効にする関数を `db/inventory_repo.rs` に移す |
| 履歴と記録の一覧（`list_stock_history` を含む） | 種類から売上・返品・手で入れる売上・CSV を、行から精算の番号を外す。並びは業務日の順で、同じ日の中は、登録したときの数がいちばん古く、その後は保存した日時の順になる |
| 在庫の詳細 | 「最後に売れた日」を返さない |
| 整合性の検査 | 同じ JAN の品（色違い）を違反として並べない |
| 見本のデータ（`seed_demo.rs`） | 商品と初期在庫だけを入れる |

### DB の版を畳む

1. 起点の版の番号は、main の最大の版より 1 大きくする。1 から振り直すと、古い DB と見分けられなくなる。ほかの lane が先に版を足せば、その表も起点に含め、番号を取り直す。file は `src-tauri/src/db/schema_v_base.rs` にする。`scripts/pr-gate.py` が移行の file と見なす名（`schema_v*.rs`）だから。
2. 起点より前の版の DB は、移行の前の控えも作らず、表・行・版・操作ログを変えずに断る。起動は「使い始める前の版のデータなので開けない」と出して止まる。
3. 起点の SQL の hash を `db/migration.rs` の test で固定する。店に配る版を決めるまでは、起点を直して hash も替えてよい。決めた後は起点を直さず、1 段ずつの移行を足す。この決まりは test の comment に書き、`docs/Plans.md` の導入の前の関門には「配る版で起点を固定したか」の 1 行だけを足す。
4. 移行の前の控えの test（MNT-03-D26）は、起点と合成の移行で確かめる。

### 文書

- `docs/decision-log.md` に次の空き番号で決定を足す。中身は、待たずに消すこと、畳む条件、消した物を branch にだけ残すこと。前からある決定は文を変えず、消した文書への link だけを文字にする。`docs/adr/README.md` は、消す ADR の 2 行を消す。
- [Square の ADR](../adr/2026-12-18-square-register.md): 旧レジを L10 の後まで残す、と言う所を全部直す。
  - L11・L12、O4 の「外す L11」、X89 を消し、残る L の番号は詰めない。X89 を引く 2 か所（例の節の頭の「X1〜X89」と「変更先の表」の文）も直す。入口を開く L10 は残し、L13 を始める条件は L10 にする。
  - D11 の「発番を再開する」は、復元の後に「照合が済むまで発行を待つ」「飛ばす幅で照合を代用しない」の 2 文だけを、「L10 で入口を切り替えるまでは、待たずに幅を飛ばす。切り替えた後は、照合が済むまで待つ」に替える。照合の中身は残す。
  - X81 は切替の後の例なので、「旧レジの締めを待たない」の文だけを消し、照合まで待つ決まりは残す。
  - D12・D14・X56・X88 と「後続作業と開始条件」の前文は、旧い command と閲覧を残す文を消す。D12 の「代替手段が決まるまで L10 に進まない」は残す。
  - L2 の発番の部分、D13、「変更先の表」、関門・決定・「設計書の節の行き先」の表は、消した物と L11・L12 に触れる文を消す。
  - L6 に「売上を読み終えたかを完了の条件に入れる」を、L8 に「残る限界」を書く。
- 残す設計書の旧レジの節を消す: 10・20・21・22・26・30・31・35・36・38・40・42・43・44・65・70・71、`docs/db-design/` の残り、`docs/architecture/`、`DB_DESIGN.md`・`FUNCTION_DESIGN.md`・`ARCHITECTURE.md`、棚卸しの ADR、`docs/diagrams/`。頭にある D-194 の案内のうち、旧機種の条件、旧表と旧い command の扱い、照合を待つ発番の文も消す。「前は…だった」とは書かない。残す節の番号は詰めない。
- 22（`22-mnt-migration.md`）は、版ごとの節（§9〜§11・§13〜§24・§26〜§32）と、旧い DB の取込み（§12 のうち §12.4 の外）も消す。残すのは §3・§25・§12.4・§16「回復」と、短い文にした §21「版の番号の取り直し」。
  - 「回復」は 7 手順を残し、vU・vB と PLU の話だけを消す。手順 4 と MSI の手順書で戻せる控えは、版が、戻すアプリの起点以上、最大以下のもの。
  - 消した節を引く所は直す。§3.3 の MNT-03-D21 が引く作り直しの手順は、「データの folder ごと移して起動する」に替える。§3.2 の MNT-03-D1 のうち `foreign_keys` を戻す段は、使う移行と一緒に消す。
- 手順書: `docs/initial-load-runbook.md` と `docs/msi-distribution-runbook.md` は旧レジの段を消し、「Square の側の手順は、つなぐ段で書く」と 1 行だけ書く。前の版へ戻す手順は 22 §16 を引く。`docs/DEV_SETUP_CHECKLIST.md` の §7〜§11 を消す。
- 要件（`docs/spec/requirements.md` と `requirements-coverage.md` を一緒に直す）: 開発で足した REQ-906・907 は消し、対応表の「拡張の 2 件」の文も直す。REQ-104 の「PLU対象」の記述を消す。REQ-403・SP-402・SP-403 は原典の ID なので行を残し、`superseded` と新しい決定の番号だけにする。REQ-202・203・401・402・501・502・908 は店の仕事として残るので、`deferred` にして新しい担当（L3〜L7）を書く。
- `docs/backlog.md` は、旧レジの語に当たる項目を 1 つずつ見て、旧レジだけの項目を消す。
- 毎回読む所: `docs/project-memory.md`（「POS Facts」「レジ・レジスターツール」は消し、店の仕事の事実は残す）、`project-profile.md`・`quality/review-checklist.md`・`Plans.md`・`DOC_STYLE_GUIDE.md`・`code_review.md`・`AGENT_OPERATING_MANUAL.md`・`DEV_WORKFLOW.md`・`PROJECT_HANDOFF.md`・`README.md`。保護の印の中にある行は残し、別の R3 に回す。
- `AGENTS.md` と `.gitignore` の、店のデータを commit しない守りは残す。

### 検査と生成物

- `scripts/doc-consistency-check.sh`（消す設計書と `schema_v1.rs` を名指す検査）、`design_compliance_test.rs`（対応表）、`architecture_test.rs`（許可の表）、`seed_test.rs`、`finite_enum_contract_tests.rs`、`src/lib/bindings.ts` と `90-traceability.md` の再生成。
- `src/ui/check/product-patch.test.ts`: 商品の変更で送る 10 項目から `pos_stock_sync`・`plu_target` を外し、8 項目にする。設計書 40 の項目の一覧は 30 と重なるので消し、30 の PRODUCT-PATCH-D1 を引く。
- `routeTree.gen.ts` の除外を、`generate_traceability.rs` と、残す `import_internal_contract_test.rs` から外す。`docs/ci.md` の「取込契約の既存試験」は、残す 2 本に合わせて直す。
- Rust の comment のうち、消す設計書を引く所は、残る節へ向け直すか消す。

### 置き場

消した物は `docs/archive/` へ移さず、branch `keep/old-register`（PR #433 の直前の main、`55bc1ac4`）にだけ残す（TD-1754）。Writer の発注書に「読まない」と書く。

## 順番

| 順 | PR | Risk | 中身 |
|---|---|---|---|
| 1 | 計画を消せるようにする | R3 | `scripts/pr-gate.py` と [DEV_WORKFLOW](../DEV_WORKFLOW.md) を直す |
| 2 | 終わった計画を消す | R2 | merge 済みの packet |
| 3 | 画面の入れ替えの A | R3 | 別の計画（`docs/ui-port-plan`） |
| 4 | この packet | R4 | commit は、設計書、旧レジ、返品・手で入れる売上・旧い集計、版を畳む、の順に読む。途中の commit で検査が通ることは求めない |

1・2 は 4 を待たせない。

会計の芯（PR #427）は後に入れるほうが小さい。先に実装を終えたら待たせず、起点に芯の表を含める。

| ほかの計画 | 影響 |
|---|---|
| 店内コードの発番を旧レジの番号と分ける計画（`docs/number-sources-plan`） | 要らなくなる |
| 列を足す計画（仕入れ、取引先・問屋の統合、部門、商品の一覧、理由と月の紙） | 起点への書き足しにするか、起点の次の版にする。部門は、消す 3 列に触れていれば外す |

## Acceptance Criteria

Rust の command は `src-tauri/` で流す。

- AC1: `git ls-files src-tauri/src` に「消すもの」の file が無い。`src/lib/bindings.ts` に「消すもの」の command が無く、`bash scripts/check-command-drift.sh` が exit 0。
- AC2: `cargo slot test --lib migration` が全部 `ok`。新しい DB の表の名の集合が期待と同じで、「消すもの」の表と列が無く、残す表の制約と索引が在る。
- AC3: `rg -in "z00[1245]|\bplu\b|plu_|_plu\b|settlement|精算|csv_import_service|daily_report|register_sd\b|ej_record|cv17|casio|pos_stock_sync|issue_wait" src-tauri/src` の当たりが、控えの保存先の守りだけになる。
- AC4: `cargo slot test --lib stocktake` が全部 `ok`。売上が 0 件の棚卸しを、開始・計数・完了まで進められ、評価数量が基準日で切った在庫になる。
- AC5: `cargo slot test --lib numbering_req901` が全部 `ok`。復元の後の番号が T5〜T10 のとおりになり、すぐ発番できる。
- AC6: `cargo slot test --lib restore` と `cargo slot test --lib base_version` が全部 `ok`。版の無い file と起点より前の版の控えを断り、今の DB の商品・記録・採番が残り、選んだ控えの file が byte 単位で同じ。起点より前の版の DB で起動すると、表・行・版・操作ログが変わらない（WAL の設定と取込みで、file の byte は変わりうる）。
- AC7: `cargo slot test`・`cargo slot fmt --check`・`cargo slot clippy --all-targets --all-features -- -D warnings`、`npm run typecheck`・`npm test`・`npm run build`、`bash scripts/doc-consistency-check.sh`、`bash scripts/ci/check-doc-trace.sh`、`bash scripts/tests/run-workflow-tests.sh` が exit 0。
- AC8: `git diff origin/main -- src-tauri src/ui/check` で消えた test と変えた期待を全部、PR に分けて書く。旧レジだけの file は file の単位で「旧レジだけ」と書く。ほかの file は、消した test ごとに「契約も消える」か、移した先か書き直した test の名前を書く。どちらも書いていないものは 0。
- AC9: `docs/archive/` に file が増えない。Square の ADR の `DOC_RE` を `python3` で流し、「毎回読む所」の当たりが、残す理由を書いた行だけになる。式は、始める時の main から取る（この PR が消す）。`rg -n "L([0-9・]*・)?1[12]\b|X89" docs/adr/2026-12-18-square-register.md` は何も出さない。
- AC10: `rg -n "\b(23|24|25|28|29|32|33|34|37|41|45)( §|-(io|biz|cmd)-)" src-tauri -g '*.rs'`（34 の §19.8 が在れば、それだけ）と `rg -n "[^§\d]22\b[^§]{0,20}(§[^§]{0,12}[・+] ?)*§(9|1[013-57-9]|2[02-46-9]|3[0-2]|12([^.\d]|\.[1-35-9]|$))" src-tauri -g '*.rs'` が何も出さない。

## Design Readiness

- 引用する設計正本: 棚卸しの ADR の SPEC-STK-CNT-D1〜D11、71 §71.4.1・§71.7・§71.11・§71.12、22 §3・§12.4・§16・§21・§25、30 §4.3、43 §43.9、65、Square の ADR の D11〜D14・L2・L6・L8・L10〜L13。
- 必要な設計成果物: この PR で直す（上の「文書」）。
- 既存の test を消す理由: 消す test は、対象の code か、対象の契約が無くなる。残す契約の test は移すか書き直す。
- 前提: 本物のデータの入った DB と控えが無いこと。開発用の Windows にも、残したい物は無い（TD-1780）。
- 延期した gap: 売上を読み終えたかの確かめ（L6）、最後に売れた日（L7）、下の「残る限界」。どれも店に配る版の前に閉じる。
- 判定: ready。

**残る限界**。失った PC の番号は、控えにも今の DB にも無ければ分からない。店の DB が無い間は害が無い。

1. 同じ控えから 2 度始めると、控えの後の 1 個目から同じ番号になる。控えを 2 台目に戻して 1 品登録し、2 台目も失って 3 台目に同じ控えを戻したときに起きる。
2. 控えの後に別の PC で足した色違いのうち、一部だけを番号入り CSV で入れ直すと、次に足す色が、入れ直していない色の値札の番号になる。
3. 控えの後に別の PC で、発番か番号入り CSV の持込みで、飛ばした先の番号まで使っていると重なる。逆に、復元を 10 回ほど重ねると、前からある組の枝番（999 まで）を使い切り、新しい色を足せなくなる。

次の計画（商品のキー）が番号の作り方ごと替えるまでの間は、復元で欠けた品の番号も、番号入り CSV で別の品に付けられ、欠けた品の頭 24 の元 JAN は、別の品の店内コードとして発番されうる。

結果は、選んだ控えの日時を今と同じく返す。画面をつなぐ PR が、その日時より後に貼ったラベルのうち、登録に無い品のものを剥がす案内を出す。

**試しで確かめたこと**。`5befae01` の copy で「消すもの」を消すと、`cargo slot check` と `cargo slot clippy --lib -- -D warnings` が通った。T1〜T3・T5〜T13 と、「移す試験」の表の 1・2 行目（`test_sales_reimport_*` を除く）も通した。PR #434 の `56cc275f` では、始める条件が満ち、消す物が全部在り、`import_internal_contract_test.rs` を 2 本に絞った形と、D26 の 2 本・確定と巻戻しの両方の失敗・復元の中の移行の失敗を合成の移行で流す形が通る。

確かめていない: その tree での本体の build、作業フォルダの旧い DB の取込みと `clear_plu_snapshot_at` を消した形、「移す試験」の表の残り、Windows での起動と断る窓、残す設計書の節を消した後の検査。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| TD-1755、D-194、SPEC-SQ-D11〜D14 | Square の ADR | 消す順を前倒しする。L10 までは照合を待たずに発番する | AC1・AC3・AC9 | 非対象 |
| SPEC-STK-CNT-D1〜D3・D5・D9、REQ-205、XFA-D1〜D4 | 棚卸しの ADR、31・35 | 求め直しから精算を外す | T1・T2 と「移す試験」の表 | 非対象 |
| SPEC-STK-CNT-D4・D7・D8・D11、BIZ-01-D2 | 同上、30 | 契約ごと消す | AC3 | 非対象 |
| SPEC-STK-CNT-D6、D-167・D-178 | 35 | 完了の条件から精算を外す。基準日・翌年の分は変えない | T3・T4 | 非対象 |
| REQ-101・102・104・105、BIZ-01-D8、PRODUCT-PATCH-D1 | 30、40、26 | 旧い 2 項目を外す。登録・変更・CSV・価格の決まりは変えない | 今ある商品の test と `product-patch.test.ts` の書き直し | 非対象 |
| D-188、TD-108・1173、REQ-901 | 30 §4.3、71 §71.7 | 待たずに、いつも先へ進めて採番を続ける | T5〜T10 | 復元の画面をつなぐ PR で L3 |
| MNT-01-D14、REQ-104（準備の対応、TD-1512） | 71 §71.7、43 §43.9 | 控えに無い品の前の値、JAN を空にした品、準備の対応。変えない | 「移す試験」の表 | 同上 |
| MNT-01-D13・D15 | 71 §71.7 | 契約ごと消す | AC3 | 非対象 |
| MNT-01-D9、REQ-901 | 71 §71.12 | 使える控えの判定に、起点の下限を足す | T13 | 非対象 |
| MNT-03-D2〜D8 | 22 §12 | 作業フォルダの旧い DB の取込みを消す。起動の失敗を窓で知らせて止める決まりは変えない | AC7 | 非対象 |
| MNT-03-D1・D11・D21・D22・D26、REQ-903 | 22 §3・§16・§21・§25 | 起点の版と hash、古い版の断り、移行の前の控え、前の版へ戻す手順、番号の取り直し、確定と巻戻しの失敗 | T11・T12・T14 と「移す試験」の表 | 非対象 |
| MNT-03 の残りの D（D9〜D31） | 22 の版ごとの節 | 1 本ずつの移行と一緒に消す。列と表の意味は `docs/db-design/` に残る | AC2 と「移す試験」の表 | 非対象 |
| D-190 | `docs/ci.md` | 検査の登録は変えず、試験の中身だけ減らす | AC7 | 非対象 |
| D-163、REQ-206〜208・210 | 65、31 §12.6c | 取り消せる種類と履歴の種類を減らす | T15 | 非対象 |
| REQ-303、REQ-207 | 44、65 | 履歴から売上の種類と精算の番号を外す | 今ある履歴の test の書き直し | 非対象 |
| REQ-904 | 36 | 同じ JAN の一覧だけを外す。在庫の写しと記録の突合は変えない | 今ある整合性の test の書き直し | 非対象 |
| MNT-01-D7・D8、§71.11.3 | 71（29 から移す） | 置き換えない移動と、drive の並べ方。code は変えない | 今ある控え・PC の外の控えの test | 非対象 |
| D-083 | architecture | 許可の表を減らす | `biz_mnt_direct_db_io_reexport_allowlist` | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| T1 SPEC-STK-CNT-D2・D3 | 数と入出庫の前後の取り違え | 性質 | `test_stock_ledger_req205_prop_*`・`test_stock_ledger_req201_prop_no_counts_is_movement_sum` | 範囲に在庫が入らない、並びで結果が変わる、入れ直しても印が残る |
| T2 SPEC-STK-CNT-D3 | 理由が増える・減る | 結合（DB） | 今ある `test_stock_ledger_req205_*` | 同じ日の入出庫か、違う数の印が落ちる |
| T3 SPEC-STK-CNT-D6 | 売上が無いと終えられない | 結合（DB） | `test_complete_stocktake_req205_without_any_sales_completes` | 精算の条件が残る、未計数を通す、基準日の後の仕入れを評価に入れる |
| T4 SPEC-STK-CNT-D6・D-167・D-178 | 評価額の決まりの巻き添え | 結合（DB） | `biz/stocktake_service.rs` の数の保存・完了・評価額・翌年の分・記録の詳細の test の書き直し | 丸め、翌年の分、0 で止める、完了の後の差のどれかが変わる |
| T5 TD-1173 | 新しい PC で止まる、失った PC の番号を出す | 結合（DB） | `test_restore_numbering_req901_new_pc_issues_at_once_past_lost_numbers` | 発番待ちが残る、新しい PC で先に 1 品登録してあると進めない |
| T6 TD-108 | まだ 1 つも発番していない控え | 結合（DB） | `test_restore_numbering_req901_never_issued_backup_still_skips` | 予約が 0 件なら進めない |
| T7 TD-108 | 読めた番号を別の品に出す | 結合（DB） | `test_restore_numbering_req901_starts_past_every_readable_number` | 大きい番号を持ち込んだ後や、採番の表だけ読めないときに、商品と欠けた品の番号を見ない |
| T8 MNT-01-D14 | 貼ってある番号で登録し直せない | 結合（DB） | `test_restore_numbering_req901_keeps_readable_reservations_for_reregistration` | 今の表の予約を捨てる、ぶつかった予約で控えの品の番号を替える、負けた予約の準備の対応を残す |
| T9 REQ-901 | 上限で復元が失敗する | 境界 | `test_restore_numbering_req901_skip_stops_at_limit` | 進めた値が表の CHECK を越える |
| T10 D-188 | 限界を、無いものとして読む | 結合（DB） | `test_restore_limit_req901_same_backup_on_two_pcs_reissues_same_number` | 残る限界の 1 が変わったのに、文書が残る。結果の日時が、控えの一覧の日時と違う |
| T11 REQ-903 | 古い DB を書き変える | 結合（file） | `test_migration_req903_db_before_base_version_is_refused_without_writes` | WAL か DELETE の DB で、断る前に表を作る・行を変える |
| T12 REQ-903 | 店に配った後に起点を直す | unit | `test_migration_req903_base_schema_is_pinned`・`test_migration_req903_base_version_is_above_every_folded_version` | 起点の SQL を 1 字変える、起点が 24 以下になる |
| T13 REQ-901・903 | 戻せない控えで今の DB を失う | 結合（file） | `test_restore_req901_versionless_file_is_refused_and_current_db_survives`・`test_restore_req903_backup_before_base_version_is_refused` | 0 バイト・版の表なし・版の行なし・負の版・起点より前の版を通す。確かめの後の差替えを通す。今の DB に戻らない |
| T14 MNT-03-D26 | 移行の前の控えの試験が空になる | 結合（file） | 今ある `test_startup_req903_d26_*` を、合成の移行 1 本で流す。下の表の D26 の 2 本 | 起点の後の移行の前に控えを作らない。古い版で控えを作る。後の移行が失敗すると控えが消える。復元の中で控えを作る |
| T15 D-163 | 取消が効かない、よその記録を消す | 結合（DB） | 取消と履歴の test の書き直しと、下の表の取消の 2 本 | 取り消した記録の入出庫が在庫に残る、対象の外の記録を無効にする |

**移す試験**。旧レジか古い版の file の中に在るか、その項目や版に触れているために消えるが、残る契約を見ている。REQ-907 の行を消すと、名に `req907` の付く試験は対応表の検査が落とす。だから、残す試験の名は、復元のものを `req901` に、番号のものを `req101` に替える（既に付いていれば `req907` を外すだけ）。

| 今の置き場 | 残す確かめ |
|---|---|
| `biz/plu_export_service.rs` | `test_restore_missing_req907_*`。`test_restore_assignment_req907_*` のうち書出しを見る 1 本を除く全部。`test_sales_reimport_req901_*`（key を `restore_missing_products` に替える。0 件でも書く、書けなければ元の DB へ戻る、控えの日時） |
| `mnt/restore.rs` | `test_restore_csv_lines_req104_*` のうち版 23 の控えを使う 1 本を除く全部、採番と設定の書込みの失敗の注入 |
| `biz/instore_code.rs` | `test_number_pairs_req101_*` |
| `biz/csv_import_service/tests/cross_feature_tests.rs` | `…_late_import_not_double_counted` を除く 4 本の在庫の側（入庫・廃棄・開き直し・再送を、別に求めた期待値と比べる。数えた後の仕入れ・廃棄を、完了が打ち消さない） |
| `db/sales_repo.rs` | `test_void_movements_req401_by_reference`・`…_no_movement_type_filter` |
| `lib.rs` | D26: `test_startup_req903_vb_stop_after_*` の末尾（後の移行が止まっても、最初の移行の前の控えが残る）。合成の移行 2 本で流し、2 本目を失敗させる。`test_startup_req903_m8_*` のうち、起動を止める文をログに残す所 |
| `mnt/backup.rs` | D26: `test_restore_backup_req903_d26_*`（復元の中の移行の前に、控えを作らない）。起点の版の控えを、合成の移行 1 本を足して戻す |
| `db/schema_v21.rs`・`db/schema_v24.rs` | `…_restore_route_*`（復元の中の移行が失敗したら今の DB へ戻り、控えの byte が変わらない。通れば控えの行が全部残る）。合成の移行で流す |
| `db/schema_v*.rs`・`db/migration.rs` | 残す表の列の定義・初期値・制約・索引を見る所を、起点で作った DB で流す |
| 同上 | `test_v2_req903_d1_commit_and_rollback_failure_*`（確定と巻戻しの両方の失敗）、`test_migration_req903_d1_all_transaction_sites_*`、`vt_stock_transfer_m7_*`（版の番号の欠けと重なり。起点から数える） |

実装の後、次を 1 つずつ入れて、上の test が落ちることを見てから戻す: 進める幅を 0 にする。読めた商品の番号を見ない。今の表の予約を捨てる。上限で止めない。復元で開くときの下限を外す。確かめの下限を外す。版の断りを表を作った後に置く。完了の条件から未計数を外す。同じ日の入出庫を「入っていない」と決める。取消で入出庫を無効にしない。

## Recovery

- merge の後に誤りが見つかったら、`git revert` で戻す。新しい版で作った開発用の DB は、古い code が「新しすぎる」と断るので作り直す。
- ほかの lane が版を足した後は revert が効きにくい。そのときと、旧レジへ戻すときは、`keep/old-register` から要る所だけを取り出す。

## Data Safety

- 消すのは tracked の file と、これから作る DB の表の定義だけ。手元の DB・控え・SD の写しの file は、この PR の code も作業も消さない。
- 開発用の DB を作り直すときは、控えの保存先も空の folder に替える。同じ folder のままだと、古い版の控えがその日の控えに数えられて新しい控えができず、古い控えは保存の日数が過ぎると消える。
- 実データを読まない。試験は合成の値だけを使う。
