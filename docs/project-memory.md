# Project Memory

## Purpose

Durable memory for the inventory management project.
Use this to survive context loss, handoffs, and long-running work.
Keep it factual and stable.

## Stable Facts

- 導入前のため、保全すべき既存の本番DB・試験DB・控えはない。試験は新しいDBで始め、導入前の旧版DB・控えとの互換は保たない（TD-1161・TD-1162・TD-1258）。
- Product: inventory management system for a single physical handicraft store
- Users:
  - developer: family member with software background
  - operator: non-IT store owner. See [the inventory workflow](#在庫管理の時期と作業) for the transition to the app.
- Method: USDM-driven requirements and design process
- Stack: `Tauri 2.x + React + TypeScript + SQLite`
- Architecture layers: `UI / CMD / BIZ / IO / MNT`
- Public requirements source: `docs/spec/requirements.md` + `docs/spec/requirements-coverage.md` + linked design docs. Owner-retained source material stays outside the repository.

## Business Boundaries

- Single-store local desktop application
- Low concurrency, mostly one operator
- [D-194](adr/2026-12-18-square-register.md)。会計の原本は Square、商品・原価・在庫と評価の原本はアプリが持つ。店の仕事を先に定め、旧機種の制約だけで生じた手順を引き継がない。確かな明細は自動で反映し、金額や数に影響する不明分だけを尋ねる。
- CSV workflows are first-class product behavior
- POS integration should preserve a replaceable adapter boundary: register-specific formats/procedures stay in the adapter, while app-internal sales, report, inventory, import lifecycle, and operator concepts stay in the core model.

## POS Facts

[D-194](adr/2026-12-18-square-register.md) の「Square の挙動」が新しいレジの確認先。以下の CASIO の事実と、それに依る店の手順は当時の観測で、切替前の版にだけ適用する。試験用の端末で分かったことと、店で使う端末で未確認のことを分ける。

- Register family: `CASIO SR-S4000`
- Known CSV families: `Z001`, `Z002`, `Z004`, `Z005`
- Field-check 2026-06-30: current daily report operation uses CASIO PC tool / SD-card `Z001`, `Z002`, and `Z005` as the main report inputs. `Z004` is a PLU/product track and must not be treated as the only current sales import source without a follow-up SALES redesign.
- Field-check 2026-07-06: `Z004` is a confirmed CV17 PLU-by-product sales report, not a future file candidate or PLU master. It has `memory No. / code / name / quantity / amount`, dumps all 5000 slots, and the controlled one-product sale appeared as the only non-zero quantity row in that sample. CV17 presents Z001/Z002/Z004/Z005 in the same report screen family and can write them together; app-core semantics remain split between official aggregates (`Z001/Z002/Z005`) and product-level sales/inventory (`Z004`).
- Confirmed `Z004` characteristics for the existing parser / field-layout enablement:
  - encoding: `CP932`
  - line separators: the parser normalizes `NEL` / CRLF / LF / CR defensively, but the carried-back Z files and SD files are CRLF only and no `NEL` line terminator has been observed (2026-10 redesign fact list; the earlier "may include `NEL`" was not backed by a sample)
  - returns can appear as negative values
- Installed field PC tool observed in 2026-06 field-check is `カシオレジスターツール for SR-S500/SR-C550/SR-S4000/SR-S200`, ProductName `CV-17`, FileVersion/ProductVersion `1.1.1.0`.
- Local field-check reference materials are kept outside the repo at `/home/alice/downloads/inventory-field-check` (`\\wsl.localhost\Ubuntu-26.04\home\alice\downloads\inventory-field-check` from Windows). Use `summaries/` and `approved-readable/manuals/ECRCV17.pdf` for CV17/register-tool facts when needed, but do not commit real CSV/XLSX/PDF outputs, screenshots, register backups, JANs, product names, prices, or store-specific sales/cost data.
- CV17 1.1.1 daily report profiles observed in 2026-07 L3: files that persist in the PC-side `EcrDatas` directory after SD import are layout A, while register-tool explicit export output is layout B. On 2026-10-06 the owner replaced the 2026-08-01 standard procedure (`SD -> CV17 import -> select files from EcrDatas`): daily sales data (Z and EJ) is read by the app directly from the register SD without opening CV17, and CV17 is used only to write PLU data to the register (D-111, the decided design). Selecting files by hand (including the PC-side `EcrDatas` copies) is a fallback, and explicit CV17 export is not a normal path. These layout A/B observations are for the daily reports (Z001/Z002/Z005), and the REQ-401 daily-report parser compatibility should accept both layouts without exposing a layout/source choice in the normal UI. For Z004 (PLU item sales) the owner policy is also to accept both; the real Z004 (on the SD's `XZ_BKUP` and in `EcrDatas`) is layout A, which the parser accepts. The parser also reads a legacy shape, but such files carry no settlement number or machine No., so BIZ-03 rejects them (D-118, `docs/function-design/32-biz-csv-import-service.md`); layout B is not yet supported and stops safely (`docs/function-design/23-io-z004-parser.md`, backlog). The remembered-folder behavior applies only to the hand-selection fallback. Layout A is CP932/CRLF with 7-row preamble, 1 header row, then 4-column data rows (`record code`, `label`, `quantity/count`, `amount`). Layout B is a concatenated export shape with leading meta fields, a header, then 4-column repeated rows. `Z001` / `Z002` dates may be `YYYY/M/D`; `Z005` and some export outputs may use `YYYY-MM-DD`.
- The current Excel report files are overwrite targets, not source data or a daily archive. The store owner answered that the printed pages serve as both the submission to the tax accountant and the store's copy (2026-09-29; this corrects the earlier "not external/tax submissions"). Each day the Z001/Z002/Z005 content is pasted almost as-is into the same Excel file group, which is overwritten before printing; prior daily states do not remain in Excel. The printed pages filed in a binder are therefore the store's only current per-day history.
- Initial deployment baseline: 初導入の事実・owner確認日は下記「Store Premises Facts（現場の前提）」を正とする。本番開始時は同節へ実際の開始日と変わった前提を追記する。この初導入の前提は、開発/試験データを削除してよいという許可ではない。
- Owner rollout intent confirmed 2026-08-01 (gradual move to PLU) was replaced on 2026-10-16 (D-117, owner decision TD-274): the decided design has no phased-onboarding tools (no bulk PLU-target toggle, no migration-status column or filter). The bulk PLU-target button, the migration-status column and the filter were removed from the build by the PLU export redesign runtime (2026-11-26, D-168). Which products are sold by scanning is set per product (`plu_target`, including the product CSV `PLU対象` column), and all target products are written from the first export. Under D-188, a product without an original JAN can be sold by scanning its assigned in-store code (its sales number) if it is a PLU target ([30 §4.2–4.3](function-design/30-biz-product-service.md)). The owner noted that a product without a JAN may be sold either way (TD-1250, 2026-12-10). Department-key sales continue alongside PLU sales; the store facts below record excluded long-dormant items without item codes, discounted items without barcodes, and prepaid special orders whose JAN is unknown when ordered. Z004 layout A is accepted, and the import and inventory pipeline of that time was checked end to end with real Z004 in the owner's Windows L3 (PR #81, 2026-08-18; `docs/plu-export-and-real-csv-verification.md` CSV-09/10). The import path after b1 (2026-10-23) has had L3 only with synthetic Z004, and an end-to-end run with real Z004 is unconfirmed; layout B support and the mixed-period non-PLU end-to-end check remain in the backlog.
- CV17 1.1.1 scanning PLU import/apply profile observed in 2026-07 field gate: use tab-delimited CP932/CRLF `.txt`; 11 columns `メモリNo.` / `ｽｷｬﾆﾝｸﾞｺｰﾄﾞ` / `名称` / `単価` / `課税方式` / `単品売り` / `負単価` / `品番PLU` / `ゼロ単価` / `入力桁制限` / `部門リンク`; PLU total memory is 5000 shared by normal PLU and scanning PLU; scanning PLU starts at 217, the next number after the factory allocation of 216 normal PLU slots (the store has registered only 2 test entries in normal PLU, so the start is not the count of registrations); the CV17 manual has a setting for the scanning-PLU start number (ｽｷｬﾆﾝｸﾞ PLU 開始ﾒﾓﾘ No. in 5.7.2「レジの基本動作の設定」; manual statement, not tried on the store's CV17, and the manual text gives no allowed range), and the store has not changed it and keeps 217 (owner answer 2026-10-07, repo 外の回答台帳 TD-132; D-117 (7)); UI-08 does not add an operator setting and keeps the code-side profile `217..=5000`; `入力桁制限` is `無し`; `単品売り` must be `いいえ` (2026-08-19 Windows native L3: `はい` makes SR-S4000 auto-settle as exact cash and print a receipt on scan-call alone, confirmed by switching T1 to `いいえ` on CV17); the practical external gate is `CV17 TXT import -> PC tool SD settings write -> SR-S4000 設定読み -> barcode/register behavior confirmation`. 2026-12-08: CV17の一覧でJAN-8は埋めなしの8桁だった（観測TD-1172）。D-188 の設計では店内コード、未割当なら元JANを販売番号とし、有効な8桁・13桁をそのまま書き出す。商品コードで補わない（30 §4.3、25 §12、33 §16、67 UI-08-D3）。
- PLU export is app-to-register only; the app cannot confirm reflection at export time. After the next settlement, the Z004 read from the SD shows the codes and names of all 5,000 slots, so code reflection appears in the daily occupancy check (the check compares codes only; D-117, implemented by the PLU export redesign runtime on 2026-11-26), but price, tax and department link are not in Z004 (D-117 (7), correcting the D-011 premise). UI-08 design splits PLU file generation from app-side exported confirmation so `plu_dirty` remains set until the operator explicitly marks the saved PLU file as exported after CV17 import, SD-card write, SR-S4000 read, and representative register call succeed.
- 2026-07-03 field gate: the store-laptop/register-side flow succeeded for the confirmed CV17 `.txt` shape. Treat CV17 import success alone as insufficient. For PR #122, the owner accepted structural equivalence to that confirmed shape as the external gate because the approved-readable file has the same CV17 1.1.1 11-column profile as the app formatter; the latest app-generated `.txt` CV17 / SD-card / SR-S4000 / representative barcode recheck was a follow-up after UI-08 (not a PR #122 blocker) and was done on 2026-07-06 (`docs/plu-export-and-real-csv-verification.md`).

## Settled Design Facts

- DB design is materially complete for the implemented backend. The daily report tables (`daily_report_imports`, `daily_report_*_lines`) for the REQ-401 redesign were implemented in migration v4 (`src-tauri/src/db/schema_v4.rs`). The current table list is in `docs/DB_DESIGN.md` (counts are not copied here).
- Import rollback uses logical invalidation, not physical delete
- CSV import pipeline is `Parse -> Validate -> Preview -> Commit`
- Parse failures are logged to `operation_logs`, not persisted in `csv_imports`
- Multiple `jan_code` matches resolve by `ORDER BY product_code ASC`
- `pos_stock_sync` is an explicit business flag
- `plu_dirty` and `plu_exported_at` track app-side PLU sync state; `plu_exported_at` is not proof of PC-tool acceptance or register reflection
- D-072 / D-117 / REQ-907: free-slot authority is the Z004 full-slot snapshot, read automatically when the daily closing reads the register SD; allocation is sticky by JAN with a persistent memory No.; the app never clears a slot or reuses one for another JAN (a discontinued product's slot stays); both Diff and Full are importable (D-117; implemented by the PLU export redesign runtime on 2026-11-26, D-168). For PLU, CV17 is opened only when PLU data changes (new products, price changes), writing the accumulated unreflected products at once; the app itself moves imported settlement Z files to `XZ_BKUP` (D-149); the store keeps the daily CV17 Z import for the first few days after that version is installed and stops it once settlements are confirmed normal, and keeps the month-end CV17 EJ import until the EJ import (D-121 (A)) lands (D-149 (7)).
- PLU export real-device confirmation and Z004 field-layout enablement belong to one go-live verification flow, while `Z001`/`Z002`/`Z005` remain the official daily-report aggregate track; checklist source: `docs/plu-export-and-real-csv-verification.md`
- POS adapter boundary is a settled architecture constraint (`D-023`): CASIO `Z001`/`Z002`/`Z004`/`Z005`, CV17, SD-card, and PC tool details are adapter facts unless a source design doc explicitly promotes a concept to the app core.
- REQ-401 daily report redesign is a settled design direction (`D-025`): `Z001`/`Z002`/`Z005` create app-internal daily report aggregates, while `Z004` remains item-level product-sales/inventory track after PLU verification. Daily reports must not be expanded into fake `sale_records` or `inventory_movements`.
- `stocktake_items.valuation_cost_price_centi` freezes stocktake valuation
- Stocktake may proceed while CSV import remains allowed (design fact, kept by D-118. The stop ADR `docs/adr/2026-09-23-legacy-stocktake-z004-write-stop.md` was lifted and superseded by the D-118 runtime b1 on 2026-10-23: counts are saved to `stock_counts`, the stock is recomputed from records, and completion does not move stock)

## Key Domain Rules

- Products can use JAN-based codes or department-prefix custom codes
- Length products (fabric etc.) are entered and shown in `m` (D-113); `roll` and `cm` were removed from the unit list at the rebuild starting point of the development and test DB (vB, [22 §16](function-design/22-mnt-migration.md), D-119/D-128). Cost is held in 1/100 yen (`*_centi`, tax-exclusive, D-128)
- Some products must not auto-decrement stock from POS sales import
- Register-processed returns are reflected through CSV import
- Manual return/exchange exists for non-register cases
- Price-revision notices for handicraft goods arrive via one main wholesaler, one notice per maker, as printed/PDF lists carrying barcode / product name / maker code / old & new price
- Non-handicraft categories (hair accessories, aprons, bags, etc.) learn price changes only from receiving slips at reorder, not from wholesaler notices
- Markup ratio (掛率) varies per product and is a derived value (current cost ÷ current selling price), not persisted in a dedicated column
- Cost is set by the wholesaler/maker, not chosen by the store, except occasional seller-negotiated discounts (約定) on bulk orders
- Selling price is the tax-inclusive reference list price (`selling_price` is tax-inclusive); some categories have no reference list price and the store sets price from cost instead
- `suppliers` means maker/brand (the price-revision notice originator), not the wholesaler order channel
- Stock-take valuation population = products registered in the product master only
- A small number of very old items per year (about 1-5) are kept outside the product master (no product code), sold via department key with no item-level sales tracking, and re-registered with a new code/price if reordered
- The operator PC screen is not customer-visible during normal operation
- Price revisions are applied promptly without waiting for any notice-listed effective date; large lists (up to ~400 lines, including non-stocked items) can take several days to work through

## Current Work and History

完了は git log、lane の現在地は helper の status、導入の前の関門・ブロッカー・製品の未決判断は [Plans.md](Plans.md)、未了候補は [Backlog](backlog.md)（D-145）。この文書には進行状態を複製しない。

旧Progress SnapshotとOpen Itemsは [移送前のmemory](archive/harness-context/2026-09-14-project-memory.md) に保存した。未決記録の本文は [過去memoryの未決記録](backlog.md#過去memoryの未決記録)（閉じた記録は [archive の同じ節](archive/2026-10-19-backlog-closed.md#過去memoryの未決記録)）に残し、関係する作業で成立・解消状況を確認する。

重要な判断と理由は [decision-log](decision-log.md) と該当design docを参照する。

## Store Premises Facts（現場の前提、owner確認 2026-09-19）

### 在庫管理の時期と作業

| 調べる場面 | 適用する前提 | 詳細 |
|---|---|---|
| 導入前の在庫 | 紙から Excel を経て、商品一覧はスプレッドシートに移行した。アプリの本番DB・取込履歴はまだない。 | TD-882・1227・1260 |
| 初期投入 | 一覧の控えから作業用の写しを作る。商品コード欄は店が振ったキーではなく現物の番号。先頭が2の13桁もあり、空欄はJANなし。年末の計数後に動いた品を漏れなく追える場合は、その品と未確認品だけ導入時に数を確かめる。 | TD-884・1340・1362（2026-12-13）、[初期投入手順](initial-load-runbook.md) 流れ1、J1〜J5 |
| 運用開始後の在庫 | アプリで管理し、Excel やスプレッドシートの更新を日課にしない。商品CSVを普段の一括登録・更新にも使えるようにし、同じPCでの採番と取込みをアプリ内で終える。初期投入で別のPCへ番号を渡す手順は分ける。表の直接入力と入庫中の新商品追加は [D-191](decision-log.md) を参照。 | TD-1224・1260・1353・1399・1402（2026-12-13）。[商品登録・修正](function-design/51-ui-product-form.md) と [商品CSV](function-design/60-ui-product-import.md) の制約を区別する |
| 入荷・訂正・復元 | [仕入れと品出し](#仕入れと品出し)では[品の区別](#品の区別)と[過不足](#入荷時の過不足)を確認する。復元後のJAN再入力には現設計で商品CSVを使う。[誤登録の訂正](#商品のjanの誤登録)は別途設計する。 | [入庫](function-design/61-ui-receiving.md)、[復元](function-design/68-ui-backup-restore.md) §68.4 |
| 締め・印刷 | 締め後に販売して同日再精算することがある。在庫管理の移行と日報の紙の切替日は別に決める。 | TD-279・1101・560、[日報](function-design/56-ui-daily-sales.md) UI-09a-D19、[月次](function-design/57-ui-monthly-sales.md) UI-09b-D9 |

過去の聞き取りは、確認した時点の記録だ。設計・レビュー・移行の前に、この節の該当する場面と後日の訂正を照合する。既存の回答にも判断に必要な事実がなければ、owner に1問で確認する。答えは、確認日をつけて同じ commit に反映する。本番開始後に変わる前提は、開始日を添えて更新する。

起票の背景: 2026-09-19 の Plan Review round 3 で、「実店舗に本番データが在る」という誤った前提のまま移行設計を議論し、owner へ escalation する事態が起きた。本節は、その再発を防ぐために、散らばった記録から拾った事実と owner の 2026-09-19 の回答を 1 枚にまとめたものだ。種類 1・3〜7（下記）は、owner の直接確認欄が未記入だ。そのため、出典を現物で確認できたものだけを「記録済み（出典つき）」として載せている。種類 2「無いもの」と 15 問の owner 回答は、2026-09-19 に直接確認した。

### 在るもの

- Register is `CASIO SR-S4000` — 2026-06-30 field-check — `docs/project-memory.md`（本文書 POS Facts）
- Store has `カシオレジスターツール for SR-S500/SR-C550/SR-S4000/SR-S200`（CV-17 1.1.1.0）installed on the PC — 2026-06 field-check — `docs/project-memory.md`
- SD card → CV17 import is the existing data-recovery route from register to PC — 2026-08-01 owner判断 — `docs/plu-export-and-real-csv-verification.md`。アプリ導入後の手順は「決めた運用」の SD 一括取込みの行。
- Store also uses CASIO ECR+（スマホアプリ）daily, but it will not be the long-term primary POS integration because it has a planned service end — 2026-06-30 field-check — `docs/plu-export-and-real-csv-verification.md`（decision-log D-022 でも同じ懸念を記録）
  - 店主は 2026-03 のヒアリングで、ECR+（スマホ）が無いと精算できないと答えている — 店主回答（2026-03 ヒアリング）。その後、スマホを切ってレジ本体だけで精算した日が 2026-10 に 5 回あり、どれも精算は済んだ（スマホへの送信は失敗し、データを SD へ控えて次の精算で送る旨が印字された。取扱説明書も SD へ控えられれば精算できるとする。控えは SD の `BACKUP` の `.000` で、作られ方と消え方は `### レジ・レジスターツール` の SD の `BACKUP` と `AUTOPGM` の行）— owner 経由の確認 2026-10-07〜14
  - 今の店は ECR+ を精算のボタンとしてだけ使い、売上は見ていない。化粧品を PLU で登録していた時期は ECR+ で売上を見ていた — owner 伝聞（店から聞いた）2026-10-07・10-12・11-03（repo 外の回答台帳 TD-191・TD-233・TD-584）
- Daily report files (Z001/Z002/Z005) are pasted into an Excel file group almost as-is and overwritten/printed each day; printed pages are filed in a binder — 2026-06-30 field-check — `docs/project-memory.md`
- Developer is a family member of the store owner with a software background — （記録済み） — `docs/project-memory.md`
- Price-revision notices for handicraft goods all pass through one main wholesaler（メーカー兼業）; non-handicraft categories get no such notice and learn price changes only from reorder slips — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- About 80 supplier relationships total: ~5 direct wholesalers/makers, ~43 handicraft makers via wholesaler, ~31 others; the set shrinks over time as suppliers close or merge — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Slip retention duty was 5 years, is now 7 years; about 4 years ago a tax accountant's cost inquiry required checking every retained slip individually — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Register numeric keypad has a decimal point, so quantity × unit price with one decimal digit (e.g. 1.3 × 70円/m) can be entered — 2026-09-15 owner伝聞 — `docs/evidence/hearing-2026-09-14-stock-units.sanitized.md`（追記）
  - PLU に登録した商品を小数の数量で売ると、Z004 の個数は小数 1 桁で出て、EJ と精算レシートにも小数で残る — 店主回答（フォーム）2026-10-07
- Excluded long-dormant items（単品コードなし）are sold via department key + amount, tracked only in the owner's memory — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Of 216 normal PLU slots, only 2 have real store-entered data; the remaining 214 are factory-default `PLU####` placeholders — see also「レジ・レジスターツール」節の訂正事実 — 2026-08-17 実機機械抽出 — `docs/plu-export-and-real-csv-verification.md`
- An 8-digit JAN (JAN-8, valid check digit) product scanned and sold at the register appears in Z004's 14-character code column as the 8 digits left-aligned + `EEEEEE` padding (a 13-digit JAN is 13 digits + `E`); `normalize_jan` reads it as the 8-digit JAN and the row moves that product's stock like a 13-digit JAN row (D-166). The product had no register entry, so the owner registered it as a scanning PLU on the spot (one more scanning PLU slot) — 2026-11-24 訪店（repo 外の回答台帳 TD-877、#289 の 2）
  - この試験販売の翌日にレジで戻す操作を済ませた — owner 確認 2026-12-07（repo 外の回答台帳 TD-1084・TD-1105）
- 10 scanning PLU slots hold an 8-digit code + `EEEEEE` padding; the owner rewrote them for a test and left them because PLU is unused (correcting the earlier "non-handicraft goods" description; the app treats them as `external` either way) — 2026-08-17 実機機械抽出 / owner回答 2026-10-07 — `docs/plu-export-and-real-csv-verification.md`
- Fabric/ribbon/string receiving slips record quantity in `m`. Shown a list of 12 unit words prepared by the asking side (個・枚・本・袋・箱・巻・組・セット・玉・丁・m・cm), the store owner answered that none of them is unused and added no other word; this is not a record that the store counts items in each of the 12 (the words the store owner named unprompted on 2026-08-15 were 個・玉・枚・本・丁, and the 2026-09-12 version of the stock Excel had 0 rows in 巻 and cm; D-119) — 2026-09-14 店主回答（LINE の返信を owner が転記。旧記載の「owner原文」を訂正）— `docs/evidence/hearing-2026-09-14-stock-units.sanitized.md`
- Some items are received boxed and sold individually after unboxing (e.g. one sewing-notion item) — 2026-09-14 owner原文 — `docs/evidence/hearing-2026-09-14-stock-units.sanitized.md`
  - 箱・袋で仕入れてばらす商品は、伝票が 1 袋いくらで、在庫はばらした 1 個あたりで数える（粒で数えるものも、詰め直した小袋もある）。1 個の原価は 1 袋の値段 ÷ 入り数を、小数第 3 位で四捨五入して小数第 2 位まで持つ。切り売りのひも類も同様の商品 — 店主回答（owner 経由の質問票）2026-09-29
- 発注書には、1 枚の中に複数の注文先（問屋・仕入先）を分けて書く — 店主回答 2026-09-05・09-29（repo 外の回答台帳 L-129・TD-057）、`docs/evidence/hearing-2026-09-05-stock-inquiry.sanitized.md`
- Owner already knows almost all discontinued items and defunct suppliers from memory — 2026-09-05 owner原文 — `docs/evidence/hearing-2026-09-05-stock-inquiry.sanitized.md`
- Counting words differ by category: 毛糸=玉, 布=枚, ファスナー=本, はさみ=丁, スナップ=枚, 刺繍糸=本, otherwise mostly 個 — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
  - 在庫計数 Excel では毛糸の単位が「個」になっているが、owner の入力の誤りで、数え方は「玉」。Excel は意味が通るのでそのままでよい — owner 2026-10-07。Excel から「個」で初期投入した毛糸は、登録の後に個数の単位どうしの変更で「玉」へ直せる（D-119）
- 同じ商品の注文先は通常 1 つ。客と約束した日に通常の仕入先の納品が間に合わない場合は、別の注文先から仕入れる — 店主回答 2026-09-29（repo 外の回答台帳 TD-066）
  - `suppliers` はメーカー・ブランドを表す（D-075 (6)）。入庫ごとに納品書の問屋を選べる（D-178、TD-1008）。商品ごとの注文先を使って発注を助ける方針は採用済みで、商品のどこにどう持つかは発注側の設計に残る（repo 外の回答台帳 TD-193、D-178 の Revisit）。
- Maker package renewals can change the maker's product code — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
- Color numbers are commonly used to find/order color-variant products — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
  - 毛糸の染めのロットは仕入れ・在庫で分けない — 店主回答（owner 経由）2026-10-21（repo 外の回答台帳 TD-357）

#### 品の区別

- 同じJANでも色・サイズなどを別々に数える品がある。商品名・規格・現物を照らし、同じ品の二重記入と区別する（TD-163・164・279・334・363）。
- 伝票に1色のJANと全色の合計数だけが載り、現物には色別のJANがあることもある。現物の番号、発注した色、伝票の価格を照合する。伝票の空欄だけでJANなしとは決めない（TD-1325・1341）。
- 問屋から商品群の番号しか届かず、店では個別のJANを調べるのが難しい場合もある（2026-11-17、TD-784）。
- まとめ仕入れの生地には束の番号しかない例、番号自体がない例がある。柄指定できず同条件でまとめて数える例を全品に広げない。同じ生地が単品でも届いた場合の貼替えはあり得るが、在庫を自動で合算する決定はない（TD-1328・1331〜1335）。

#### 価格と取引の記録

- Price-revision notices always carry barcode / product name / maker code / old & new price; one maker's notices lack catalog page references and renewals can confuse identification — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 「約定」: the owner can negotiate a lower cost directly with a sales rep on bulk orders, below the standard reference cost — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 参考上代のないヘア雑貨では、仕入原価を基に店が売価を決める — 2026-08-22 聞き取り（repo 外の回答台帳 L-187）、`docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`

#### 機器と環境

- 店にネットワーク（Wi-Fi・LAN）がある — owner回答2026-09-19
- 店での運用を想定した市販の USB HID バーコードリーダーを owner が用意し（owner 2026-08-09）、店の PC で Excel シートの JAN 入力に使っている — owner回答2026-09-23
- 店の PC は Windows 11 Pro 64-bit、画面は 1366×768・表示倍率 100%、BIZ UDPゴシックが入っている — owner確認 2026-09-29
- プリンタは Canon TR8630（既定のプリンタ、標準 TCP/IP ポート）— owner確認 2026-09-29。2026-11-24 にも標準 TCP/IP ポートでつながっていた。Wi-Fi か有線 LAN かは未確認、Edge からの A4 1 枚の試し刷りは owner の判断で省いた — 2026-11-24 訪店（repo 外の回答台帳 TD-877）
- 店の PC に Microsoft Edge WebView2 Runtime が入っている（MSI の手順書の M9）。Smart App Control はオフ — 2026-11-24 訪店（repo 外の回答台帳 TD-877）

### 無いもの（owner回答 2026-09-19、種類2 全13件）

- 導入前の記録の変遷は[在庫管理の時期と作業](#在庫管理の時期と作業)を参照。2026-09-19・23 の時点では在庫表の定着は未確認で、日々の在庫増減の電子記録はなく、前年の棚卸しリスト（Word 等）が店の PC に残っていた。11月には店で在庫表を更新していた（TD-882）。
- No electronic purchasing/ordering record; paper slips/lists are the base, though some vendor documents arrive as PDF/email — owner回答2026-09-19
- No sales-record system other than the register; daily reports are register → Excel transcription → print only — owner回答2026-09-19
- Single store, not multiple locations — owner回答2026-09-19
- 個別の従業員アカウントは設けず、PC の同時利用は少ない（2026-09-19）。返品・交換の設計は、レジ担当とアプリへの記録者が異なる場合も想定する（TD-1021、[返品・交換](function-design/63-ui-return-exchange.md) UI-03-D25）。
- No off-PC or network backup destination is in use now — owner回答2026-09-19。導入では、アプリが USB メモリへ自動で写す PC の外の控えを型 C（2 本の入れ替え。1 本を差しっぱなし、1 本を owner が持ち帰る）で使い、「外部に保存するなら置き場所は店」（owner回答2026-09-23）はこれで見直した。USB は用意済みで、USB の控えは任意。クラウドは範囲外（外部のサービスに頼らない）— owner決定2026-10-08・2026-10-20・2026-10-22（repo 外の回答台帳 TD-196・TD-346・TD-381）— `docs/decision-log.md`（D-114）
- No accounting/bookkeeping software — owner回答2026-09-19。当時は在庫表が最も近いものだった。
- No barcode label printer in the store; rejected earlier as impractical for a non-IT elderly-adjacent operator and because some items have no JAN — owner回答2026-09-19
- 9 月 23 日の回答では、棚卸しは机の PC と棚を往復して入力していた。9 月 28 日の訪店時には、店主は台に PC を置き、キャスター付きの椅子に座って移動していた。キャスター付きの作業台は、owner は「わからん、ないと思う」と答えた（2026-09-19）— owner 回答・観察 2026-09（repo 外の回答台帳 L-076・L-162・TD-032）
- Only a single PC is in use; more than one PC would only happen if the PC itself is replaced — owner回答2026-09-19

### いまの手作業

- 導入前の日報は SD → CV17 → Z001・Z002・Z005 を Excel に貼付けて上書き → 印刷・綴じ込み（2026-06-30 訪店）。
- 締めで印刷している Excel は 1 シート（売上日報）で、A4 縦・1 ページに縮小して収める。上に年月日、その下に 4 つの枠（売上明細 Z001・取引キー Z002・部門 Z005・PLU Z004）を横に並べ、各枠の列は CSV と同じ（レコード / キャラクター / 個数(件数) / 金額）。行数は Z001 が 28、Z002 が 38、Z005 が 21。PLU の枠は見出しだけで中身は空。1 日 1 枚 — owner確認 2026-09-29
- 締めで印刷する紙は A4 縦。見返すのは日付と印刷のずれの確認だけ。導入後も紙で要るもの = 日報・月の売上・棚卸しの一覧・入荷や廃棄の記録。申告の前に紙で作る集計の用紙の項目 = ページ番号、メーカー、JAN コード（メーカー型番と兼用）、売価、仕入れ価格、数量、金額 — 店主回答（owner 経由の質問票）2026-09-29
- 「月の売上」の紙に部門ごとの月の合計がある — 2026-11-24 訪店（repo 外の回答台帳 TD-877）
- PLU をレジに書いた後の値下げ品の売り方: バーコードのある商品は読んでから値引きキー、バーコードの無い商品は部門キー（今は PLU を使っておらず、全部の商品を部門キーで売る。PLU-24、2026-07-23。2026-09-17 の確かめも同じ） — 店主回答（owner 経由の質問票）2026-09-29
  - 導入の後、1 回の締めの間にアプリからの PLU の反映を 2 回以上することは「ありうる」 — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-148）
  - 毎日の日計明細の精算とは別に PLU だけの精算をする運用にはしない見込み。Z004 は毎回の精算で日報と一緒に出ている — owner 回答 2026-10-07（repo 外の回答台帳 TD-135）。取扱説明書では、日計明細に PLU を含めるかは CV17 の設定（「PLU を含める」）で決まる。店のこの欄は「はい」 — CV17 の取扱説明書（`ECRCV17.pdf` 5.7.4）/ 2026-11-24 訪店で店の PC の CV17 の画面を見た（repo 外の回答台帳 TD-877）
- 2026-09-22 の聞き取りでは締めの間も開店し、日報を印刷してから閉店。締め後の販売は次の追記を参照。
- 1 日の終わりに精算して営業終了が普通で、締めとその後の作業（SD の取込み・印刷）と閉店の間はほぼ無い。締めの後に売ることがあれば、その日にもう一度精算する（月に数回。店主回答 2026-10-16、TD-279）。アプリのために精算後の file を採るときも 1 日に 2 回以上になる — owner 回答 2026-12-07（repo 外の回答台帳 TD-1098・TD-1099・TD-1101）
- 締め（精算）はふだん 17:30 ごろ — owner 回答 2026-12-02（repo 外の回答台帳 TD-1012）
- PC work such as product edits can also happen after the day's register closing — owner回答2026-09-22
- 精算の後にレジを売らずに止めておける時間は場合による（決まった分数は無い）。店を閉めた後に管理者が 1 人で残ってレジの作業をしてよい — 店主回答（owner 経由）2026-12-02（repo 外の回答台帳 TD-1012）
- Product lookup: check name on the shelf first; if absent, search the name on PC to find the maker, check the catalog, or call the supplier; product code is the final tie-breaker — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
- 前回の年末棚卸しは棚順の紙リストを使い、空欄は未計数を表し、新しい品を手書きで追記した — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
  - 10〜11 月時点の見込みでは、2026 年末は商品一覧への記入で棚卸しを終える。年末の実施結果は未確認 — owner 回答 2026-10-20・11-24（repo 外の回答台帳 TD-347・TD-882）。アプリの計数は入力場所に依らず、数えたら保存し、前日分は日付を選ぶ（D-118）。
  - 紙の頃は、数えた品が売れるとその場で数量を直していた（L-063・069、FC-038、CX-054）。年末の棚卸し中に直すのは1日に数品。同じバーコードでも色・サイズ別に数を記入していた（店主回答 2026-10-16、TD-279、Q-078・083）。これは全販売件数を表さない。別の人もレジに立つ（TD-1013）。年末の集計後も導入まで動いた品を漏れなく追えるかは未確認（TD-1363、2026-12-13）。[初期投入の J3](initial-load-runbook.md#入れる前に決めること) の条件と区別する。
  - 新規品の書き足しは、途中に手書きしたり最後にまとめたりで統一されていない（紙のリストに行を挿入できない前提での試行錯誤）。商品の場所はすべて把握している — 店主回答・owner 伝聞 2026-08-20
- 紙で棚卸しをしていた頃は、翌年請求の入荷分を数から外し、廃棄した分を減らして数えた（2026-08-15、FC-081、`docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`）。アプリでの翌年請求分の扱いは下記の TD-1014 に従う。
  - 未会計の取り置きは数に入れる（取り置きは会計の前が多い）。取り寄せは先払いで、先払いの取り寄せ品がお渡し待ちの間に棚卸しになっても数えない。先払いの取り寄せは、受注の時点で JAN が分からないことがあるため、レジで部門キーで金額を打つ — 店主回答（owner 経由の質問票）2026-09-29
  - 棚卸しの途中の入荷のうち、問屋の締め・請求・支払いの周期で請求と支払いが翌年になるものは、12 月末の在庫（評価）に入れない。見分けは問屋の締め日 — 店主回答（owner 経由の質問票）2026-09-29。アプリの棚卸しでは、この品も別に置いた箱を含めて数え、アプリが評価額から外す（紙の棚卸しは数えなかった。D-178、owner の決定 TD-1014）
  - 問屋の締め（repo 外の回答台帳 TD-916・917・926・963・1013 の要旨）:
    - 締め日は 20 日と月末で、12 月も変わらない。現金・前払いは締め日なし。
    - 20 日締めの問屋は、伝票の日付が 12/21 以降の分が翌年の請求。
    - 発注の月の分を翌月に請求する問屋が 1 つあり、12 月の発注分が翌年。
    - 月末締めの問屋は、伝票と品が 12/31 までに届けば年内。
    - 見分けは、どの問屋も伝票の日付。
    - 1 つのメーカーの品はふだん同じ問屋から仕入れる。別の問屋になるのは廃業・権利譲渡・急ぎのときで、年に 1 回あるかないか。
    - 翌年請求の品は箱のままか種類ごとにまとめて置き、棚に出すかは場合による
- 扱いたい商品を、仕入れる前にリストへ書き足しておくことがある（2026-11-17 の「品物が届く前にアプリへ先に入れることがたまにある」〈TD-762〉の中身。届く前に入庫を打つことではない）。手芸用品は品がそろった時点で出荷されるので、届く日は通常は前もって分からない（問屋への入荷が遅れて電話があり、その品を後日に回したときは分かる）。入荷の作業は、基本は値付け替えが先 — 店主回答（owner 経由）2026-11-25（repo 外の回答台帳 TD-888）
- 入荷時は伝票と発注書の数を照合する。不足は電話して赤伝票か先方負担の追送、多過ぎれば売る分は追加の仕入伝票、不要な分は着払いの返送と返品伝票で整える。検品後に値付けして品出しする — 店主回答 2026-03（repo 外の回答台帳 L-131）
- 定番の糸に単品コードがあっても、セール仕入れの伝票にはグループコードが記載された例がある。店は色番と数量を把握し、対象の単品だけ原価を下げた。売価は変えず、その色の仕入れ分が売れたら通常の原価に戻す予定（店主回答、2026-12-13、TD-1370。L-179・TD-1333・1335 の補足）。伝票の表記だけで現物の単品コードの有無や、色別に数えるかは決まらない。通常原価に戻す時点は[仕入れと品出し](#仕入れと品出し)を参照。
- Price revision before app deployment: hand-correct the paper prior-year list's cost/price, re-tag the shelf price, then correct the PC copy of the prior-year list afterward — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
- Price-revision notices: lists up to ~400 lines are worked through over several days, prioritizing high-volume items, without waiting for any listed effective date — 2026-08-21/22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- A heavy stocktake year took about 1 week to transcribe onto the paper list, then 2-3 more days to transcribe into the PC — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
  - この転記期間の記録は、アプリを使えていなかった頃の原始的な運用（Word や手書き）のもので、前提としては正確とは言いにくい — owner 2026-09-23（疑問形の留保つき）
- Old stock with no item code that sells is tracked from memory only and rung up on a department key — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Rounding: maker markup ratios are usually truncated; the store's own cut-sale fractions are rounded up — 2026-08-21 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 棚卸しの評価額の丸め（上の行の価格を決めるときの端数処理とは別）: 商品別の金額を小数第 3 位で四捨五入して小数第 2 位まで持ち、全商品の金額を合計した最終合計で四捨五入する — owner 伝聞 2026-09-24（店主本人の答えを owner が確認）
- 棚卸しは税理士の指示で年 1 回、大晦日時点で行い、報告するのは仕入原価の総額だけ。差異は棚卸しロスとして許容する — 店主回答（2026-03）。owner は年 1 回、多くても 2 回と述べた — owner 2026-08-27
- 年末の棚卸しの時期は毎年変わらない — owner回答2026-09-19
- 棚卸しで数える時間帯は決まっていない — owner 伝聞 2026-09-16
- 10 月からの棚卸しの準備の中身は、値上げ品の原価・売価の確認と訂正、新商品のリストへの追加、原価が分からない品の仕入先への問い合わせ（店主は FAX で確認する — repo 外の回答台帳 L-151） — owner 伝聞 2026-07-07
- 棚卸しの途中でノート PC の蓋を閉じ（家へ持ち帰る場合を含む）、続きを後で入力することはたまにやる。アプリの完成後も続く見込み（今の頻度は Excel の棚卸しシートを埋める作業も込み）— owner回答2026-09-29
- 導入前は値上げの PDF は画面では作業しにくいので、印刷して書き込み、後で PC の棚卸しリストの売価・原価をまとめて直していた（owner 伝聞 2026-08-21）。[運用開始後](#在庫管理の時期と作業)の価格変更は[一括価格改定](function-design/77-ui-bulk-price-revision.md)等を参照。
- 期限切れ・破損品は記録しておらず、棚卸しのときに在庫数を変えてロスとして計上してきた — 店主回答（2026-03）
- 客の返品より交換のほうが多い。無料配布やサンプル提供で在庫が減ることはない — 店主回答 2026-03（repo 外の回答台帳 L-132）
- 客が返品したとき、店はレジで戻すほかに手書きの記録を残さない — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-171）
- 日々は発注書を持って棚を回り、目視で在庫を把握する。正確な数量は年末の棚卸しで前年のリストと比べる — 店主回答 2026-03（repo 外の回答台帳 L-124・L-125）
- 週末と週明けで発注用紙を分ける。発注を月の予算内に絞り、締め日や支払日が異なる仕入れの支払いが同じ月に重ならないようにする — 店主回答 2026-03（repo 外の回答台帳 L-126・L-127）
- 発注方法は取引先ごとに異なる。専用用紙を FAX する、サイトで注文する、現地でスマホで QR を読んで精算所で送信する、現地で品をかごに入れてレジで精算する、の 4 通り — 店主回答 2026-03（repo 外の回答台帳 L-128）
- 季節に合わせて仕入れるのは春夏物だけで、ほかは在庫が切れたときに発注する — 店主回答 2026-03（repo 外の回答台帳 L-183）
- 発注時はメーカー品番で照会し、分からなければ JAN の一部、それも無ければメーカー名＋商品名で仕入先へ照会する。品番と JAN の対応が載る資料は商品によって異なる（カタログの一覧・一覧でない記載・品番だけ・カタログが無く現物確認だけ）— 店主回答（2026-03）
- 廃番は取引先によって、メールや口頭の連絡、発注や訪問、カタログやサイトの品ぞろえの変化で分かる — 店主回答 2026-03（repo 外の回答台帳 L-184）
- 廃番品や売れ残りは返品せず値下げして売る。色焼けした品も値下げする — 店主回答 2026-03（repo 外の回答台帳 L-185）
- 在庫が少ないと感じる数は商品で違う（毛糸・スナップ・編み針・刺繍糸・はさみ類で目安が別、ミシン糸は定番色とそれ以外で分ける）— 店主回答（2026-08-15 フォーム）— `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`

### 営業中の作業と中断（owner回答 2026-09-19、旧記録の訂正）

旧記録「営業中はレジで販売のみ、システム操作なし」（`docs/SCREEN_DESIGN.md` の1日の動線図にあった記述）は誤りだった。owner が同日の会話で明確に訂正し、該当記述は本 commit で是正済み。

- 営業中でも PC 作業がある
- 入荷時の商品登録は営業中に発生し得る
- 商品編集・新規登録・廃番のいずれも営業中に起こり得る、接客で中断されながら
- 上記はいずれも owner回答2026-09-19 が基準。設計・レビューで「営業中はシステム操作が発生しない」という前提を置かない。
- SD を PC に差している間に来客があり、レジを打った経験はない — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-156）
- 店は SD を抜く前に PC で安全な取り外しを行う（owner 回答 2026-11-19、repo 外の回答台帳 TD-812）。店の PC の SD 読取り機は全スロットで既定のクイック削除に設定されていた（2026-11-24 訪店、TD-877）。

### 決めた運用（このアプリの使い方について owner が決めたこと）

#### 商品のJANの誤登録

赤に青のJANを誤って登録した場合、赤の履歴を保ってJANを訂正し、青を本来のJANで登録できるようにする。訂正前の売上の確認は後からでもよい。[締めの画面](function-design/55-ui-csv-import.md#jan訂正後の締めの確認)で、その締めの後から新しい対応でよいかを一度確認する。不明なら後に回し、過去の該当行は別に確認する（2026-12-13、TD-1356・1367、未実装）。メーカーによる番号変更で旧いバーコードの現物も残る場合は [D-122](decision-log.md) の別件。訂正方法の未決点は [Plans](Plans.md#製品の未決判断) を参照。

#### 仕入れと品出し

仕入れごとに下書き・入庫済みの記録・未完了の明細を一緒に確認できるようにする。発注時の控えは任意で、入荷から始めてもよい。アプリへの入力と値付けの順は固定しない（2026-12-13、TD-1358。TD-1342〜1345 を受けた方針、未実装）。検品・入庫・価格変更・値札の貼替え・品出し・レジへの反映を分け、必要な作業だけを残す。アプリが完了を確かめられる作業は自動で片付ける。価格を保存しただけで値札の貼替えやレジへの反映を済みとしない（2026-12-13、TD-1359。未実装）。

発注書1枚と注文先1社、納品書1枚とメーカー1社がそれぞれ対応するとは限らない（L-129、TD-057・361）。

セールで一時的に仕入原価を下げた定番品は、色ごとに仕入れ後の販売数が今回の仕入れ数に達したら「やること」に「通常原価に戻す」を出す。元から2個ある色に3個追加したら、仕入れ後にその色が3個売れた時点で対象になる。2個残っていてよい。金額を確認して1回の操作で戻す。数量などに曖昧さがあれば先に確認する（2026-12-13、TD-1370・1372・1373、未実装）。[入庫後の操作](function-design/61-ui-receiving.md)と[未決点](Plans.md#製品の未決判断)を参照。

店では検品の後に値付けして品出しし、以前はその後で手書きの価格を更新していた（FC-022〜026、L-131）。値付け替えが先という回答があり、導入後に入庫が先になるかは店主の質問だった（TD-888・889）。棚に出したかどうかだけでは在庫に入れるか決まらない。取り寄せの客注は[入庫の対象外](function-design/61-ui-receiving.md)（UI-02-D17、TD-350）。受取済みで翌年請求の品は棚に出さない場合も[棚卸しで数える](function-design/73-ui-stocktake.md)（TD-1013・1014）。

#### 入荷時の過不足

発注合計と納品合計が一致しても、別商品の不足と超過を相殺しない。受取りが決まった分だけ先に入庫する。引取りが未定の超過分は別に置き、在庫に含めない。不足と超過はそれぞれ解決するまで未完了に残す（2026-12-13、TD-1357、REQ-201。未完了の管理は未実装）。

例として5色を各3個発注し、赤2個・青4個・ほか3色が各3個なら、赤2個・青3個・ほか9個の計14個を入庫する。赤1個の不足と青1個の超過が残る。赤の追送を受け取れば赤だけ1個増え、伝票訂正だけなら増えない。青を引き取れば青だけ1個増え、別置きのまま返送すれば在庫からは引かない（L-131）。[未決点](Plans.md#製品の未決判断)を参照。

#### レジと在庫の運用

- （2026-10-16 に置き換え）2026-08-01 の「PLU へ段階的に移す」は D-117（owner 決定 TD-274）で置き換えた。段階導入の道具は持たず、レジで売る商品は商品ごとの欄で決める（商品一覧の一括の PLU 対象化・「PLU」列・絞り込みは PLU の書出しの見直しの runtime〈2026-11-26、D-168〉で外した。D-189 で対象の列と絞り込みを戻す。元JANのない品は既定で載せない） — owner判断2026-10-16 — `docs/decision-log.md`（D-117）
- 毎日の締めでは、アプリの「SD から読む」でレジの SD を直接読み、「まとめて取り込む」で日報（Z001/Z002/Z005）・対象の Z004・EJ の順に取り込む。Z004 の対象は D-172、画面の手順は [売上データ取込み](function-design/55-ui-csv-import.md) UI-07-D17。SD を自動で見つけられなければ場所を選び、予備の手順では file を選ぶ。取り込んだ原本の写しは PC に残す（D-111、D-121、repo 外の回答台帳 TD-265・TD-813）。
- 導入直後の数日は店で CV17 の取込みを先に行い、精算が普段どおり終わるのを確かめてから CV17 の Z 取込みをやめる（D-149 (7)）。EJ の一括取込みを備えた版では、移行後に CV17 を使うのは PLU をレジへ書き込むときだけ。アプリが SD 内の `XZ_BKUP` へ移すのは取込み済みの精算の Z で、EJ は移さない（D-111・D-149）。
- v1.0 gates on including the Z004 automatic-inventory-sync path; the app will not ship v1.0 unfinished in that respect — 2026-08-16 owner裁定 — `docs/decision-log.md`（D-070）
- Long-dormant no-code excluded items are not modeled as a system feature; they stay outside the product master and are re-registered at new price/cost if they come back — 2026-08-22 owner同意 — `docs/decision-log.md`（D-076）
- The ~80 suppliers are not bulk pre-loaded; they get linked incrementally when chosen in flows like bulk price revision — 2026-08-21/22 owner同意 — `docs/decision-log.md`（D-075）
- Weight-based units（g・kg）are not used in this app — 2026-09-13 owner原文 — [共通規則](function-design/10-common-rules.md) SPEC-UNIT-D1 の単位の一覧の段落、`docs/archive/2026-10-19-backlog-closed.md`（単位の拡張 項）
- 店は布・リボン・ひもを 10 cm ごとに切って売り、入庫や棚卸しでもそれより細かい長さは記入しない — 店主回答（owner 経由）2026-10-20・10-21（repo 外の回答台帳 TD-332・TD-364）。残量と仕入れは m 表記、値札は 1 m あたり（2026-09-14 聞き取り）。アプリは 1 cm の精度で長さを受け付け、10 cm 刻みを強制しない（D-119）。
- Scanning-PLU の「単品売り」setting must always be `いいえ`; setting it to `はい` was confirmed on real hardware to make the register auto-settle and print a receipt on scan-call alone — 2026-08-19 Windows native L3実機確認 — `docs/project-memory.md`
- 人は間違える前提で、間違えたときに検知・停止・訂正できる仕組み（起きても補える・実行前に止める・そもそも操作できない）で守り、設計で防げるものを運用に任せない — owner 判断 2026-09-18〜2026-09-23
- 毎日の締めに EJ（電子ジャーナル）の取込みを加えることを owner が了承した（2026-09-23）。店主も日々の締めで取り込めると回答した — 店主回答（owner 経由の質問票）2026-09-29（repo 外の回答台帳 TD-049）

### 利用者

- Developer is a family member of the store owner, with a software background — （記録済み） — `docs/project-memory.md`
- Operator is the store owner (non-IT); they are the one who operates the PC, and design should not omit explanations for them. Owner also operates it on occasion; nobody else does — 2026-09-19 owner回答
- Design must assume a non-IT, possibly elderly, low-vision-adjacent user; readability and distinguishability are treated as functional requirements — （記録済み） — `docs/SCREEN_DESIGN.md`
- One real user has glaucoma; this shaped the accessibility baseline (forced-colors, target size, contrast) — PR #95 Windows native L3 owner所見 — `docs/archive/plans/2026-08-23-ui-list-backbone-d.md`
  - 実利用者は赤と黄色の区別がつかない。文字が小さすぎる可能性もあり、老眼もある — owner 伝聞 2026-06-06
- 普段は PC を操作する人の後ろが壁で、客から画面は見えない。客に画面を見せるのは、メーカーサイトのカタログを見せるときだけ — 2026-08-22 聞き取り（repo 外の回答台帳 L-160）、`docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 店主は、システムの在庫が実在庫と正確に合っていることを望み、ずれるならそのずれを棚卸しでロス（廃棄・万引き等）として出る範囲内にしてほしいと答えている — 店主回答（2026-03）
- CSV 取込み画面の「エラー N 件」が展開できる操作部だと owner 自身も最初は気づかなかった。owner は、IT に不慣れな店主はもっと気づきにくいと判断した — owner判断2026-08-03
- owner は店と家の 2 拠点を行き来し、家で作業するときはノート PC を家へ持って行く（PC は 1 台のまま）— owner回答2026-09-23

### レジ・レジスターツール

- Register model: `CASIO SR-S4000`; main daily inputs are Z001/Z002/Z005, with Z004 as the item-level PLU track — 2026-06-30/2026-07-06 field-check — `docs/project-memory.md`
- 店主のほかに、もう 1 人がレジを打つことがある — owner 回答 2026-12-02（repo 外の回答台帳 TD-1013）
- 支払いは現金と PayPay だけで、カードは無い。市のクーポンや商品券にはレジの商品券キーを使う — owner 回答・店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-186・TD-149）
- レジはリースでなく、店が購入して所有している — 店主回答 2026-09-29・owner 回答 2026-10-07（repo 外の回答台帳 TD-051・TD-188）
- 店はレジ本体の在庫管理機能を使っていない — 店主回答 2026-03（repo 外の回答台帳 L-002）
- 締めの途中でレジが止まり、締めを終えられず店外の人に対応を頼んだことがある — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-154・TD-155）
- 店主はレジの修理も記録の全消去も経験していない。マシン番号の変更は、したことはないと思うとの回答 — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-157・TD-151）
- 金額以外の番号を印字するキーは普段使わず、小数の率で値引きを打った経験はない — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-158・TD-159）
- Normal PLU occupies slots 1-216 (barcode-less, dial-in); scanning PLU is 217+ — 2026-07 field gate — `docs/project-memory.md`
- Of the 216 normal PLU slots, only 2 hold real store data; the rest are unused factory defaults — 2026-08-17 実機機械抽出 — 2026-09-19 owner回答で、この2件はテスト登録だったと確認済み — `docs/plu-export-and-real-csv-verification.md`
- 既存のスキャニング PLU は死蔵で、運用上は存在しないものとして扱ってよい — owner 伝聞 2026-07-06。件数は「約 929」でなく、2026-08-20 の画面で 933、その後もレジ側で名前のある枠が増えている（2026-10-12〜10-14 の Z004）。owner は、この時期にテストの流れでレジの登録を試したと答えた（owner 回答 2026-10-17、repo 外の回答台帳 TD-307。増えた枠がその登録かは照合していない）。アプリは毎日の SD の読取りで Z004 を照合して実数を読むので、件数を設計の前提にしない（D-117 (7)）— 件数の旧記載は `docs/archive/harness-context/2026-09-14-PROJECT_HANDOFF.md`
- 2026-08-20 の店 PC での確認で、スキャニング PLU 領域は既存登録 933 件・空き 3,851・アプリ管理 0 — owner（店 PC での L3 報告）2026-08-20。933 件は、死蔵の約 929 件に owner がテストで登録した検証用スキャニング PLU 4 件（owner 2026-08-15）を足した数と合う（推測）— `docs/archive/plans/2026-08-18-plu-slot-core-implementation.md`
- レジの売上/EJ 保存設定は有効で、SD の Z004 と同じフォルダに EJ（電子ジャーナル）のファイルがある。中身は締めレシートのような普通のジャーナルのテキスト — owner確認 2026-09-17。実物は採取済みで、repo 外の現場資料にある — owner回答2026-09-23
- EJ は日報とは別の CV17「電子ジャーナルを閲覧する」操作で取り込み、取り込むと SD 上では `XZ_BKUP` へ移り、PC 側 `EcrDatas` にも残る。SD 上に 2022-07 以降の約 4 年分がある — 2026-08-15 訪店の実機確認。店で EJ を PC へ取り込むのは月 1 回程度で、日次ではない（店主本人の話と EJ ファイルの日付で確認）— owner回答2026-09-23
- 精算のレシートに出る情報は、全部 EJ の精算票の記録に載っている（owner の見立てで、紙とは照らしていない。これにより、日付・時刻・番号は EJ の照らしで決め、店で紙を見て確かめることはしない）。精算票の記録は、見出しに日付と時刻（分まで）を持つ。題の末尾の番号は、日計明細の精算票では Z001 の精算回数で、Z004 の精算回数とは別の番号（D-183 の Alternatives）。ＰＬＵ の精算票は、Z と照らせた 1 件（持ち帰りの EJ の完了した 3 件のうち）では Z004 の精算回数と同じだった。精算票の記録の時刻は Z004 の精算日時と同じ分か 1 分前で、2 分以上の差と、完了した精算が同じ分に 2 つ続く例は無い。照合した締めの確かめはこの事実に拠る（[D-183](decision-log.md)、[初期投入の手順](initial-load-runbook.md#plu-をレジへ書く)）— owner 2026-12-04、持ち帰りの EJ（2022-07〜2026-10-14）と Z004 160 本を値を出さずに照らした Coordinator の照合、repo 外の回答台帳 TD-1055・TD-1056
- レジの PLU 名称欄は 16 バイトまでで、この制約は動かせない — owner確認 2026-09-17
- CV17 の PLU の一覧の取込み（取扱説明書の記述）: タブ区切りの SJIS、1 行目は列の題、いちばん左はメモリの番号。列は題で対応づき、取り込みたい列だけでよく、順は問わない。選択式の値は画面の文言と同じに書く。取込みを途中で中止すると、中止までの行は取り込まれたまま残る — CV17 の取扱説明書（`ECRCV17.pdf` 5.8、p.73〜75）。取扱説明書はいちばん左の題を「メモリーNo.」と書くが、店の 1.1.1 が受けたのは `メモリNo.`（`docs/function-design/25-io-plu-formatter.md` §12.3）
- CV17 は日報をコピーして貼り付ける元としてだけ使われ、十分に活用されていない。店の CV17 は 1.1.1 で、公式の最新は 2.0.1。CV17 の更新は owner が行う — owner 2026-08-15。店の PC を 2.0.1 へ更新する順（1.1.1 の退避 → 開発 PC の 2.0.1 でアプリの PLU の file の受理を確かめる → 店の PC を更新して PLU の書込みを 1 回確かめる）は owner が承認した（2026-10-07、repo 外の回答台帳 TD-131）。更新した記録と、2.0.1 で確かめた結果の記録は無い
- SD カードは 16GB・FAT32 で使用率は約 4%、PC 側の CV17 履歴は約 416MB — 2026-08-15 訪店記録
- SD の配置: 機種の root は `CASIO\SR500_550_4000\`。精算前の Z は `XZ\yyyy\mm\Znnn_dda.CSV`、EJ は `XZ\EJyymmdd.TXT`（SD 上は大文字の `EJ`）。CV17 で取り込むと `XZ_BKUP` へ 4 桁の連番つきの名前で移る。同じ日・同じ系列の Z が 2 本以上の日があり、接尾字は空白・A・B。旧い `XZ\yyyy\mm\` に名前の規則に合わない file が残る。系列は Z001/Z002/Z004/Z005 だけで Z006/Z009/Z011 は無かった。`XZ_BKUP` の file は PC の `EcrDatas` の file と同じ bytes で、CP932・BOM 無し・CRLF。店の PC の reader で SD は取外し可能な drive として見え、読取り専用の採取の前後で SD の差は 0 — 2026-10-06 店 PC での SD の metadata 採取（名前・形・hash だけ）。取込み前の `XZ` の原本の Z001/Z002/Z005 は、取込み後の `XZ_BKUP` の同じ file と同じ bytes だった（同じ日の 2 つの束の 6 組。Z004 と EJ は比べていない）— 2026-10-23・10-31 の SD の写しの比較（`docs/plans/2026-10-17-sd-direct-read-runtime.md` の Contract Probe P1）、`docs/function-design/29-io-daily-report-parser.md` §29.7.2 の SD-23
  - SD カードは SanDisk Ultra 16GB（表示速度 80MB/s）— owner確認 2026-09-29。CASIO の動作確認一覧との照合は未実施（`docs/plu-export-and-real-csv-verification.md` PLU-04）
- SD の `BACKUP` と `AUTOPGM`（精算データの控えの `.000` と設定の `.092`）— 持ち帰りの SD の写しの手元の照合 2026-10-13〜15・2026-11-03、独立の数え直し 2026-11-03 / 取扱説明書（SR-S4000 日本語版、システム設定 C・SD カード－設定書込み）/ owner 経由の確認 2026-11-03（repo 外の回答台帳 TD-581）
  - `CASIO\SR500_550_4000\BACKUP\yymm\DDHHMMSS.000` は、レジが精算データをスマホへ送れなかったときに SD へ控える file（システム設定 C の「スマートフォン転送失敗時に精算データを SD にバックアップ」）。取扱説明書は、スマホへ送る設定で送れず SD へも控えられないと精算できないとする — 取扱説明書
  - 作られ方と消え方: スマホの Bluetooth を切ってレジだけで精算すれば、送れない状況は毎回起こせる（owner、TD-581）。そのたびに `.000` が 1 本作られるかは、手元の写しでは確かめていない（手元の 6 本は送れなかった精算 1 回ずつに当たる）。溜まった file は、次に Bluetooth を付けてスマホのアプリで精算すると file ごと送られて SD から消える見込み（owner の見立て。持ち帰りの写しで、10-18 の写しに 10-12〜14 の file が無く、10-31 の写しに 1 本も無いことと合う。消すのがレジかアプリかは未確認）— owner 経由の確認 2026-11-03（TD-581）
  - 中身（手元の 6 本、2026-10-12〜18 の精算）: 1 本が 1 回の精算の束。7 つの区間のうち、部門・固定の集計・取引キーの区間は Z001（= Z002 = Z005）の精算回数を、PLU の区間（5000 枠）は Z004 の精算回数を持つ。PLU の区間の名称・コード・金額（上位 nibble の f を負の符号と読んで）は同じ精算の Z004 と全枠で一致し、個数は Z004 の 10^4 倍で記録される（0 でない例は 3 枠だけで、小数の個数の例は無い）。EJ の区間は、前回の精算の次の記録からこの精算までの EJ の記録の番号を欠けなく持つ（6 本とも。番号は欠けないが、精算票の記録は一部の行を持たない）— 持ち帰りの SD の写しの手元の照合、独立の数え直し 2026-11-03
  - `.000` が持つ 1 回の精算の番号として確かめたのは、帳票の系列ごとの精算回数と、精算票の EJ の記録の番号（ほかの区間の中身は数え直していない。ヘッダと file の名前は精算の日時を持つ）。`.000` があれば、Z004 と Z001 の精算回数と EJ の番号の範囲を同じ精算として結べる
  - 形式は、公開されている SR-500 の解析（GitHub `Kraiany/casio-SR-500-scripts` の `FILE092P_092.md`）と同じ系統（32 byte のヘッダの後に、記述のブロックと表のブロックの組が並ぶ）
  - `AUTOPGM\FILE092P.092` は「SD カード－設定書込み」が書くレジの設定（PLU 5000 枠の設定を含む 24 の表）で、売上を持たない（次の精算回数だけを持つ）。内蔵の flash の自動の設定保存も売上データを除く。取扱説明書の SD の操作と自動設定保存に、売上を含めて戻せる全体のバックアップは見当たらない — 取扱説明書・持ち帰りの SD の写しの手元の照合
  - 設定の file の行き来（取扱説明書の記述）: CV17 はレジの設定を自分では持たず、SD の `AUTOPGM\FILE092P.092`（機種ごとに固定の名前の 1 本）か、場所を指定した file を読み込んで編集し、SD か Windows の file へ書き出す。書き出さずに CV17 を閉じると編集中の設定は消える。CV17 で設定する前に、レジの「SD カード－設定書込み」で本体の設定を SD へ書いておく。レジの操作で変えた設定は SD の file に入っておらず、設定書込みをした SD を CV17 に取り込まないと消える。レジの「SD カード－設定読込」は、本体の設定を消して SD の設定で上書きする — CV17 の取扱説明書（`ECRCV17.pdf` の「ツールを使用する上での注意」・2.1.2・2.2.2・5.1・5.2）、取扱説明書（SR-S4000 日本語版、SD カード－設定書込み・設定読込）。owner も、レジと CV17 がそれぞれ SD への読込みと書込みを持ち、互いに書き換える仕組みだと答えた — owner 回答 2026-11-17（repo 外の回答台帳 TD-768）。実機で通した記録は `## POS Facts` の 2026-07 の field gate の行と `docs/plu-export-and-real-csv-verification.md` の PLU-05・PLU-18
  - 店のレジの EJ には「SD設定書込み」の記録が残る: 2022-07-28〜2026-09-30 の EJ 1,505 本で 正常終了 1,543 行・異常終了 5 行（異常終了の 5 日も、その日の精算の SD カード保存は正常終了）。2026-10-05〜10-11 の EJ 7 本は、どれも先頭の記録が前の日付の「SD設定書込み 正常終了」。店はこの操作を手ではしていない（owner 回答 2026-10-17、repo 外の回答台帳 TD-307。店主に聞いた答えか owner の知識かは記録に無い）。何がこの書込みを起こすかは未確認。同じ EJ に「SD設定読込み」は 27 行（全部 正常終了）、「自動設定保存」は 36 行 — 持ち帰りデータの手元集計 2026-10-11、独立の数え直し済み / 持ち帰りの SD の写しの手元の確認 2026-10-13（TD-244）
  - 今の製品は `.000` を読まない（`.000` を使う決定は無い。D-118〈SPEC-STK-CNT-D11〉が在庫に使わないとしたのは EJ）。商品ごとの売れた時点は `.000` からも分からない（PLU の区間は Z004 と同じ精算単位の集計、EJ の区間の行に商品コードは無い）
- PLU export is app-to-register only; the app cannot auto-confirm register-side reflection — （記録済み） — `docs/project-memory.md`
- CV17 shows Z001/Z002/Z004/Z005 in one report-screen family and can write them together — 2026-07-06 field-check — `docs/project-memory.md`
- Files left in PC-side `EcrDatas` after SD import are "layout A"; CV17's explicit export is "layout B" (observed on daily reports; the Z004 parser accepts layout A only, layout B is not yet supported) — 2026-07 L3 — `docs/project-memory.md`
- Z004 returns appear as negative quantity/amount — 2026-08-15 issue #76 実機バッチ — `docs/plu-export-and-real-csv-verification.md`
- Non-JAN custom-code items are currently all sold via department key; there is no item-level register sale or automatic stock decrement for them — 2026-07-23 owner確認 — `docs/plu-export-and-real-csv-verification.md`
- レジの部門は 1〜20。PLU の部門リンクは部門か「ノンリンク」で、部門にリンクしない PLU の合計は日計明細に「ノンリンク」の行で出る — 取扱説明書（SR-S4000 日本語版 p.33・p.35・p.75）。アプリの部門の初期データは 21 で、20 個はレジの部門 1〜20 と 1 対 1（店主回答〈フォーム〉2026-10-07、repo 外の回答台帳 TD-146）、21 個目の名前は「ノンリンク」（`docs/db-design/master-tables.md` の初期データ、2026-03-29 確定）。21 個目がレジのどれに当たるかを店に聞く問いは、問いが古いとして聞き直さず、CV17 の部門リンクに「ノンリンク」をどう書くかの確かめに置き換えた（2026-10-16、repo 外の回答台帳 TD-296）。店の PC の CV17（1.1.1）で SD の設定を読み込み、部門とスキャニング PLU の一覧を書き出して照合した: 部門リンクの選択肢は「ノンリンク」+ 20 部門で、レジの 20 部門の名前と「ノンリンク」はアプリの初期データの 21 部門と文字まで全部一致し、既存のスキャニング PLU が使う部門リンクの値（13 種）も全部アプリの部門名と一致した — 2026-11-24 訪店（C3、repo 外の回答台帳 TD-877）。CV17 の PLU の取込みで受理を確かめた部門リンクの値は 3 部門（`docs/plu-export-and-real-csv-verification.md` の PLU-17）
- レジは、登録の無いバーコードを読むと「新規商品です。単価を入れて部門キーを押してください。」と案内し、単価と部門キーで、その場の登録と売上を同時に行う — 取扱説明書（SR-S4000 日本語版 p.42）。どの枠に入るかと、この働きを止める設定は取扱説明書に書かれていない。店のレジでも、登録の無い商品のバーコードを試しに読んだときにこの案内が出た — 店主回答（owner の中継）2026-10-21（repo 外の回答台帳 TD-356）。店は今この働きを使っておらず、PLU をアプリで扱えるようになれば使うかもしれないと owner は答えた — owner 回答 2026-10-07（TD-133）
- CASIO ECR+（スマホアプリ）has a planned service end and is not the long-term primary integration — 2026-09-19 owner が同じ認識を示し、既存記録との対応を確認済み — `docs/plu-export-and-real-csv-verification.md`（"サービス終了予定があるため長期の primary integration にはしない"）/ `docs/decision-log.md`（D-022 "despite service-end risk"）
  - CASIO の公式ページ（<https://web.casio.jp/ecr/ble/ecr.html>、2026-09-24 確認）では、ECR+ は新規申込受付を 2026年1月4日に終了し、サービス提供は 2028年12月末に終了予定。ECR+ の終了後にレシートの控えをアプリで見られる必要があるかという問いに、owner はまず分からないと答えたうえで、ECR+ が終わるならレジの入替えと同時でないと困り、続かないなら代わりを自分たちで作るしかないと見ている — owner回答2026-09-23。店主は、サービス終了後もレシートの控えを PC で見たいと回答した — 店主回答（フォーム）2026-10-07（repo 外の回答台帳 TD-162）
  - 一方、店主は精算に ECR+ を要すると答えていたが、2026-10 にレジ本体だけで精算できることを確かめた（`### 在るもの` の ECR+ の行）。スマホへ送れなかった精算の SD の控え（`.000`）の作られ方と消え方は `### レジ・レジスターツール` の SD の `BACKUP` と `AUTOPGM` の行。ECR+ の終了の後の運用（Bluetooth を使わない運用への切替え）は `docs/backlog.md`（ECR+ のサービス終了の項）に置く
- 精算の系列（持ち帰りの EJ 1,504 files〈2022-07-28〜2026-09-29〉と 2026-07〜09 の Z 帳票の手元集計）— 持ち帰りデータの手元集計 2026-09-29、数え直し 2026-09-29（Issue #105）
  - 2026-07〜09 の 103 組すべてで、Z001 / Z002 / Z005 の精算回数は同じ値を共有し、Z004 の精算回数はそれより +1。EJ の本文に `日計明細 Z` の題と終わりの印字がある完了した精算 1,618 件（見出しのモード欄は精算 1,593・空 20・点検 3・PGM 2）は、2022-08-18 以降、Z004 に一意に対応する（ヘッダの 4 桁 = machine_no。この期間の持ち帰りデータでは、EJ タイトル末尾 4 桁 + 1 が Z004 の settlement_no と同じ値だった。2 つは別の番号で、ＰＬＵだけの精算が入るたびに差が変わるので、これは 2022-08-18 以降の観測であって、対応づけの規則には使わない。対応づけは時点証拠 ADR の SPEC-STK-TIME-D5a。D-118〈2026-10-16〉で EJ を在庫に使わないことになり、この対応づけは在庫の判定には使わない）。記録の種類は見出しのモード欄ではなく本文の題の行で決める
  - 使い始めの 2022-07-28〜08-17 は差が +1 にならない。Z004 のファイルは 2022-08-13 から始まり、この期間は単独の `PLU Z` 精算 3 件もそれぞれ Z004 を 1 つ使う。日付ごとの件数では、EJ の精算（`日計明細 Z` + `PLU Z`）と Z004 は、Z004 の無い 2022-07-28 と 08-05 を除くすべての日で一致する。Z004 の日付が EJ の印字日より遅れる例は無い。2022 年に中断した精算と再実行で末尾番号が重なる組が 5 組あるため、精算の区切りには終わりの印字がある完了した精算だけを使う。EJ の取引番号は全期間 8,624 件が +1 で連続
  - 逆向き: 本文で数えると、EJ に精算の記録が無い Z004 は 0 件（Z004 1,619 = `日計明細 Z` 1,616 + `PLU Z` 3）。見出しのモード欄で精算を数えると、モード欄が精算でない 25 件を取りこぼし、26 件が欠けて見える。精算の区切りはモード欄で判定しない
  - EJ ファイル名の日付は、そのファイルの最後の精算の日。精算の後の販売と、精算の無かった日の販売は、次に精算した日のファイルに入る。暦日でファイルを選ぶと取りこぼすため、欠けの判定はファイルの有無ではなく取引番号の連続性で行う
- 取消・訂正・値引きなどの EJ の形（持ち帰りの EJ の手元集計）— 持ち帰りデータの手元集計 2026-09-29（Issue #105）
  - 取消（`取引中止`、取引全体を無効にする記録で商品の行を含む）50 件、訂正 59 件、％値引き 57 件、マイナスキー 7 件（最後は 2023-03）、訂正ラベルの無いマイナスの部門行 7 件（2022-08）。全種類の実例があり、試し打ちは要らない
  - 今の parser が知らないモード: `点検` 181、`OFF` 34、`練習` 33（売上に入らないトレーニングの記録と見られる）、`PGM3` 7、`PGM1` 2
- 部門キーで小数 1 桁の数量を売った日（2026-09-29）は、EJ の数量・点数の行、Z001 の `総売` の個数/件数、Z005 のその部門の個数が小数になる（Z002 と Z004 には出ない）。2026-09-29 時点の `daily_report_parser.rs` は Z001 の個数/件数と Z005 の個数を整数でしか読まず、その日の日報の取込み全体が失敗した（その後、Z001 の総売の個数と Z005 の個数を 100 倍の整数〈小数 2 桁まで〉で読むようになった。2026-10-15 の現物の code）。`ej_parser.rs` の `parse_quantity` は整数だけ（今の code も同じ）。PLU の小数の Z004 は 2026-09-30 に試し、店主の回答（上の 2026-10-07 の行）と持ち帰りデータで確かめた — 持ち帰りデータの手元集計 2026-09-29（Issue #105）
- clear した PLU 枠の行は、名前が空・コード全桁 0 のまま、数量と金額を持って次の Z004 に残る（2026-09-28 の検証で 1 行）。2026-09-29 時点の `z004_parser.rs` はコード全桁 0 の行を数量・金額を見ずに空スロットとして読み飛ばしていた（その後 D-103 で、コード全桁 0 で個数か金額が 0 でない行を `InvalidJan` の行エラーにし、0/0 の枠だけを読み飛ばすようになった。2026-10-15 の現物の code）。D-117 で、アプリは clear 行を書かないと決め、PLU の書出しの見直しの runtime（2026-11-26）で外した— 持ち帰りデータの手元集計 2026-09-29（Issue #105）

### 未確認

- 日報・月次の画面の導入前受入（導入の前の関門の 12。実際の日での公式集計・過去日到達・未取込み日の識別・修正と再取込み・backup/restore 後の再現の横並びの確認）は未実施。この受入は日報の紙と月の売上の紙のどちらも置き換えない（日報の紙の切替えは運用開始の後の照合の後で、月の売上の紙は今の作り方を続ける）— `docs/daily-monthly-acceptance-runbook.md` / `docs/function-design/56-ui-daily-sales.md` UI-09a-D13・UI-09a-D19 の (2) / `docs/function-design/57-ui-monthly-sales.md` UI-09b-D9
- CSV export and print behavior have not been end-to-end verified in real use; owner's own characterization is "まともにテストしたことがない" / "印刷は中身を作っていない" — `docs/backlog.md`（CSV出力・印刷の実挙動確認 項）
- Whether the store will want a network (UNC/NAS) backup destination is still open; current handling is low priority pending an explicit need — `docs/backlog.md`（バックアップ保存先のUNC/ネットワークパス対応 項）
- 導入後、値上げのときに紙の前年リストを手で直す作業をやめるかは未確認。owner は、このアプリを渡すことがその作業の代わりになるはずと考えている — owner回答2026-09-23
- スキャニング PLU の開始メモリ No. を 217 から変えられる範囲（通常 PLU の枠を減らす向きを含む）と、変えたときに登録済みの枠がどうなるかは未確認。CV17 の取扱説明書は設定の欄があることだけを書き、範囲は書いていない。owner は変えられる値のはずと理解している（未確認）— owner の理解 2026-11-17（repo 外の回答台帳 TD-773）/ CV17 の取扱説明書（`ECRCV17.pdf` 5.7.2）。店の PC の CV17 の画面でこの欄は 217 だった（変える範囲は見ていない）— 2026-11-24 訪店（repo 外の回答台帳 TD-877）
- CV17 で、SD を差さずに設定の file（SD の写し）を開いて PLU の画面を見られるかは未確認。取扱説明書は、設定の読込みで「ファイルのパスを選択」を選べるとする（`ECRCV17.pdf` 5.2）。owner は、PLU の画面は SD が無いと開かないと思うと答えた（2026-10-07、repo 外の回答台帳 TD-144）。どちらも実機で確かめた記録は無い

owner が既出の記憶があると答えた 2 件は、記録を探索した結果、以下のとおり見つかった（未確認へは回さない）。

- ECR+のサービス終了予定 → 見つかった。`docs/plu-export-and-real-csv-verification.md`「ECR+ は店舗で利用中だが、サービス終了予定があるため長期の primary integration にはしない」/ `docs/decision-log.md` D-022 の Alternatives considered「make ECR+ the primary integration despite service-end risk」
- 部門キー（現行レジ最大20程度）の構成は聞き取りで決めた → 見つかった。`docs/db-design/master-tables.md`「初期データ（全21部門、C-1/C-3 2026-03-29 確定）」は同じ 2026-03-29 の「廃番特価の対応方針（利用者ヒアリングで確定）」と同日の店舗ヒアリングに基づく
