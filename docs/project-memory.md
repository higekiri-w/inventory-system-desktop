# Project Memory

## Purpose

Durable memory for the inventory management project.
Use this to survive context loss, handoffs, and long-running work.
Keep it factual and stable.

## Stable Facts

- 導入前のため、保全すべき既存の本番DB・試験DB・控えはない。試験は新しいDBで始め、導入前の版のDB・控えとの互換は保たない（TD-1161・TD-1162・TD-1258、D-201）。この前提は、開発・試験のデータを消してよいという許可ではない。本番を始めたら、開始日と変わった前提を下の「Store Premises Facts」に足す。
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
- [D-194](adr/2026-12-18-square-register.md)。会計の原本は Square、商品・原価・在庫と評価の原本はアプリが持つ。店の仕事を先に定める。確かな明細は自動で反映し、金額や数に影響する不明分だけを尋ねる。
- CSV workflows are first-class product behavior
- The register link keeps a replaceable adapter boundary ([ARCHITECTURE](ARCHITECTURE.md#pos-adapter-boundaryレジ換装境界), D-023): register-specific formats/procedures stay in the adapter, while app-internal sales, report, inventory, import lifecycle, and operator concepts stay in the core model.

## Settled Design Facts

- 日計・月計は、同じ会計明細を商品・部門・支払別に照らして求める。別の売上として加算しない（D-194）。
- The current table list is in `docs/DB_DESIGN.md` (counts are not copied here).
- 同じ JAN の先頭の品を自動で選ばない。販売当時の店舗と販売単位の対応を使う。対応が不明なら金額は残し、品の特定を待つ（D-194）。
- `stocktake_items.valuation_cost_price_centi` freezes stocktake valuation
- Inventory work continues during a stocktake (D-118): counts are saved to `stock_counts`, the stock is recomputed from records, and completion does not move stock

## Key Domain Rules

- 商品のキーは中の ID で、番号から作らず、保存後は変えず、店の人に見せない。店の人が読む番号は JAN と店内コードの 2 つ。店内コードは JAN の無い商品だけに付き、一度出した番号は使い直さない（[D-214](decision-log.md)）。
- Length products (fabric etc.) are entered and shown in `m` (D-113); `roll` and `cm` are not in the unit list (D-119/D-128). Cost is held in 1/100 yen (`*_centi`, tax-exclusive, D-128)
- 店の在庫から販売した分（会計済みの預かり品を含む。TD-1645）と、実際に戻った分を一度だけ反映する。先払いと金額だけの返金では在庫を動かさない。元の会計と品目行を照合し、レジを通らない返品の扱いは実例を確認して決める（D-194）。
- Price-revision notices for handicraft goods arrive via one main wholesaler, one notice per maker, as printed/PDF lists carrying barcode / product name / maker code / old & new price
- Non-handicraft categories (hair accessories, aprons, bags, etc.) learn price changes only from receiving slips at reorder, not from wholesaler notices
- Markup ratio (掛率) varies per product and is a derived value (current cost ÷ current selling price), not persisted in a dedicated column
- Cost is set by the wholesaler/maker, not chosen by the store, except occasional seller-negotiated discounts (約定) on bulk orders
- Selling price is the tax-inclusive reference list price (`selling_price` is tax-inclusive); some categories have no reference list price and the store sets price from cost instead
- `suppliers` means maker/brand (the price-revision notice originator), not the wholesaler order channel
- Stock-take valuation population = products registered in the product master only
- A small number of very old items per year (about 1-5) are kept outside the product master (no product code), sold without item-level tracking (see D-194 for sales without an identified item), and re-registered with a new code/price if reordered
- The operator PC screen is not customer-visible during normal operation
- Price revisions are applied promptly without waiting for any notice-listed effective date; large lists (up to ~400 lines, including non-stocked items) can take several days to work through

## Current Work and History

完了は git log、lane の現在地は helper の status、導入の前の関門・ブロッカー・製品の未決判断は [Plans.md](Plans.md)、未了候補は [Backlog](backlog.md)（D-145）。この文書には進行状態を複製しない。

未決記録の本文は [過去memoryの未決記録](backlog.md#過去memoryの未決記録)に残し、関係する作業で成立・解消状況を確認する。

重要な判断と理由は [decision-log](decision-log.md) と該当design docを参照する。

## Store Premises Facts（現場の前提、owner確認 2026-09-19）

### 在庫管理の時期と作業

| 調べる場面 | 適用する前提 | 詳細 |
|---|---|---|
| 導入前の在庫 | 紙から Excel を経て、商品一覧はスプレッドシートに移行した。アプリの本番DB・取込履歴はまだない。 | TD-882・1227・1260 |
| 初期投入 | 一覧の控えから作業用の写しを作る。商品コード欄は店が振ったキーではなく現物の番号。先頭が2の13桁もあり、空欄はJANなし。年末の計数後に動いた品を漏れなく追える場合は、その品と未確認品だけ導入時に数を確かめる。 | TD-884・1340・1362（2026-12-13）、[初期投入手順](initial-load-runbook.md) 流れ1 |
| 運用開始後の在庫 | アプリで管理し、Excel やスプレッドシートの更新を日課にしない。商品CSVを、普段の一括登録と、売価・原価の直しにも使えるようにする。番号は、入れた PC のアプリが付ける。表の直接入力と入庫中の新商品追加は [D-191](decision-log.md) を参照。 | TD-1224・1260・1353・1399・1402（2026-12-13）、TD-1773 |
| 入荷・訂正・復元 | [仕入れと品出し](#仕入れと品出し)では[品の区別](#品の区別)と[過不足](#入荷時の過不足)を確認する。JANの[誤登録](#商品のjanの誤登録)も、復元で戻ったJANも、商品の変更で直す。 | 入庫、[71](function-design/71-mnt-backup.md) §71.7 |
| 締め・印刷 | 日報は毎日刷る。締め後にも販売することがある。紙の内容と、替える日までの紙の扱いを店主に確かめる。 | TD-279・1101・560・1597、[D-194](adr/2026-12-18-square-register.md) の D9・関門 12 |

過去の聞き取りは、確認した時点の記録だ。設計・レビュー・移行の前に、この節の該当する場面と後日の訂正を照合する。既存の回答にも判断に必要な事実がなければ、owner に1問で確認する。答えは、確認日をつけて同じ commit に反映する。本番開始後に変わる前提は、開始日を添えて更新する。

起票の背景: 2026-09-19 の Plan Review round 3 で、「実店舗に本番データが在る」という誤った前提のまま移行設計を議論し、owner へ escalation する事態が起きた。本節は、その再発を防ぐために、散らばった記録から拾った事実と owner の 2026-09-19 の回答を 1 枚にまとめたものだ。種類 1・3〜7（下記）は、owner の直接確認欄が未記入だ。そのため、出典を現物で確認できたものだけを「記録済み（出典つき）」として載せている。種類 2「無いもの」と 15 問の owner 回答は、2026-09-19 に直接確認した。

### 在るもの

- Developer is a family member of the store owner with a software background — （記録済み） — `docs/project-memory.md`
- Price-revision notices for handicraft goods all pass through one main wholesaler（メーカー兼業）; non-handicraft categories get no such notice and learn price changes only from reorder slips — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- About 80 supplier relationships total: ~5 direct wholesalers/makers, ~43 handicraft makers via wholesaler, ~31 others; the set shrinks over time as suppliers close or merge — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Slip retention duty was 5 years, is now 7 years; about 4 years ago a tax accountant's cost inquiry required checking every retained slip individually — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Excluded long-dormant items（単品コードなし）are sold by amount only, tracked only in the owner's memory — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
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
- 日報は毎日 Excel に写して印刷し、綴じる。綴じた紙が、店に残るただ 1 つの日ごとの履歴で、税理士への提出と店の控えを兼ねる（店主回答 2026-09-29）。
- No sales-record system other than the register; daily reports are register → Excel transcription → print only — owner回答2026-09-19
- Single store, not multiple locations — owner回答2026-09-19
- 個別の従業員アカウントは設けず、PC の同時利用は少ない（2026-09-19）。返品・交換の設計は、レジ担当とアプリへの記録者が異なる場合も想定する（TD-1021）。
- No off-PC or network backup destination is in use now — owner回答2026-09-19。導入では、アプリが USB メモリへ自動で写す PC の外の控えを型 C（2 本の入れ替え。1 本を差しっぱなし、1 本を owner が持ち帰る）で使い、「外部に保存するなら置き場所は店」（owner回答2026-09-23）はこれで見直した。USB は用意済みで、USB の控えは任意（TD-196・TD-346・TD-381）。配る版では、先に Google ドライブの同期で PC の外に残し、USB メモリの画面はその後に入れる — owner決定2026-10-08〜2026-10-22・2026-12-18・2026-12-27（repo 外の回答台帳 TD-1569・TD-1575・TD-1976 の 13）— `docs/decision-log.md`（D-114）
- No accounting/bookkeeping software — owner回答2026-09-19。当時は在庫表が最も近いものだった。
- No barcode label printer in the store; rejected earlier as impractical for a non-IT elderly-adjacent operator and because some items have no JAN — owner回答2026-09-19
- 9 月 23 日の回答では、棚卸しは机の PC と棚を往復して入力していた。9 月 28 日の訪店時には、店主は台に PC を置き、キャスター付きの椅子に座って移動していた。キャスター付きの作業台は、owner は「わからん、ないと思う」と答えた（2026-09-19）— owner 回答・観察 2026-09（repo 外の回答台帳 L-076・L-162・TD-032）
- Only a single PC is in use; more than one PC would only happen if the PC itself is replaced — owner回答2026-09-19

### いまの手作業

- 締めで印刷している Excel は 1 シート（売上日報）で、A4 縦・1 ページに縮小して収める。上に年月日、その下に売上の明細・支払・部門の枠を横に並べる。1 日 1 枚 — owner確認 2026-09-29
- 締めで印刷する紙は A4 縦。見返すのは日付と印刷のずれの確認だけ。導入後も紙で要るもの = 日報・月の売上・棚卸しの一覧・入荷や廃棄の記録。申告の前に紙で作る集計の用紙の項目 = ページ番号、メーカー、JAN コード（メーカー型番と兼用）、売価、仕入れ価格、数量、金額 — 店主回答（owner 経由の質問票）2026-09-29
- 「月の売上」の紙に部門ごとの月の合計がある — 2026-11-24 訪店（repo 外の回答台帳 TD-877）
- 値下げ品の売り方: バーコードのある商品は読んでから値引き、バーコードの無い商品は部門と金額で打つ — 店主回答（owner 経由の質問票）2026-09-29
- 2026-09-22 の聞き取りでは締めの間も開店し、日報を印刷してから閉店。締め後の販売は次の追記を参照。
- 1 日の終わりに精算して営業終了が普通で、締めとその後の作業（印刷）と閉店の間はほぼ無い。締めの後に売ることがあれば、その日にもう一度精算する（月に数回。店主回答 2026-10-16、TD-279）。
- 締め（精算）はふだん 17:30 ごろ — owner 回答 2026-12-02（repo 外の回答台帳 TD-1012）
- PC work such as product edits can also happen after the day's register closing — owner回答2026-09-22
- 精算の後にレジを売らずに止めておける時間は場合による（決まった分数は無い）。店を閉めた後に管理者が 1 人で残ってレジの作業をしてよい — 店主回答（owner 経由）2026-12-02（repo 外の回答台帳 TD-1012）
- Product lookup: check name on the shelf first; if absent, search the name on PC to find the maker, check the catalog, or call the supplier; product code is the final tie-breaker — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
- 前回の年末棚卸しは棚順の紙リストを使い、空欄は未計数を表し、新しい品を手書きで追記した — 2026-08-15 owner原文 — `docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`
  - 10〜11 月時点の見込みでは、2026 年末は商品一覧への記入で棚卸しを終える。年末の実施結果は未確認 — owner 回答 2026-10-20・11-24（repo 外の回答台帳 TD-347・TD-882）。アプリの計数は入力場所に依らず、数えたら保存する。入れるのはその時に棚にある数だけで、紙に書いた前の日の数を日付を選んで入れる道は無い（TD-1765、D-203）。
  - 紙の頃は、数えた品が売れるとその場で数量を直していた（L-063・069、FC-038、CX-054）。年末の棚卸し中に直すのは1日に数品。同じバーコードでも色・サイズ別に数を記入していた（店主回答 2026-10-16、TD-279、Q-078・083）。これは全販売件数を表さない。別の人もレジに立つ（TD-1013）。年末の集計後も導入まで動いた品を漏れなく追えるかは未確認（TD-1363、2026-12-13）。[初期投入の J3](initial-load-runbook.md#入れる前に決めること) の条件と区別する。
  - 新規品の書き足しは、途中に手書きしたり最後にまとめたりで統一されていない（紙のリストに行を挿入できない前提での試行錯誤）。商品の場所はすべて把握している — 店主回答・owner 伝聞 2026-08-20
- 紙で棚卸しをしていた頃は、翌年請求の入荷分を数から外し、廃棄した分を減らして数えた（2026-08-15、FC-081、`docs/evidence/issue-76/form-response-2026-08-15.sanitized.md`）。アプリでの翌年請求分の扱いは下記の TD-1014 に従う。
  - 未会計の取り置きは数に入れる（取り置きは会計の前が多い）。取り寄せは先払いで、先払いの取り寄せ品がお渡し待ちの間に棚卸しになっても数えない。先払いの取り寄せは、受注の時点で JAN が分からないことがあるため、レジで部門と金額を打つ — 店主回答（owner 経由の質問票）2026-09-29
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
- Old stock with no item code that sells is tracked from memory only and rung up by department and amount — 2026-08-22 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- Rounding: maker markup ratios are usually truncated; the store's own cut-sale fractions are rounded up — 2026-08-21 owner原文 — `docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 棚卸しの評価額の丸め（上の行の価格を決めるときの端数処理とは別）: 商品別の金額を小数第 3 位で四捨五入して小数第 2 位まで持ち、全商品の金額を合計した最終合計で四捨五入する — owner 伝聞 2026-09-24（店主本人の答えを owner が確認）
- 棚卸しは税理士の指示で年 1 回、大晦日時点で行い、報告するのは仕入原価の総額だけ。差異は棚卸しロスとして許容する — 店主回答（2026-03）。owner は年 1 回、多くても 2 回と述べた — owner 2026-08-27
- 年末の棚卸しの時期は毎年変わらない — owner回答2026-09-19
- 棚卸しで数える時間帯は決まっていない — owner 伝聞 2026-09-16
- 10 月からの棚卸しの準備の中身は、値上げ品の原価・売価の確認と訂正、新商品のリストへの追加、原価が分からない品の仕入先への問い合わせ（店主は FAX で確認する — repo 外の回答台帳 L-151） — owner 伝聞 2026-07-07
- 棚卸しの途中でノート PC の蓋を閉じ（家へ持ち帰る場合を含む）、続きを後で入力することはたまにやる。アプリの完成後も続く見込み（今の頻度は Excel の棚卸しシートを埋める作業も込み）— owner回答2026-09-29
- 導入前は値上げの PDF は画面では作業しにくいので、印刷して書き込み、後で PC の棚卸しリストの売価・原価をまとめて直していた（owner 伝聞 2026-08-21）。[運用開始後](#在庫管理の時期と作業)の価格変更は一括価格改定等を参照。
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

旧記録「営業中はレジで販売のみ、システム操作なし」（画面の設計書の1日の動線図にあった記述）は誤りだった。owner が同日の会話で明確に訂正し、該当記述は本 commit で是正済み。

- 営業中でも PC 作業がある
- 入荷時の商品登録は営業中に発生し得る
- 商品編集・新規登録・廃番のいずれも営業中に起こり得る、接客で中断されながら
- 上記はいずれも owner回答2026-09-19 が基準。設計・レビューで「営業中はシステム操作が発生しない」という前提を置かない。

### 決めた運用（このアプリの使い方について owner が決めたこと）

#### 商品のJANの誤登録

赤に青のJANを誤って登録した場合、商品の変更で赤のJANを直し、青を本来のJANで登録する。それぞれの履歴は元の商品に付いたまま動かない（[30](function-design/30-biz-product-service.md) §4.3）。訂正前の売上の確認は後からでもよい。締めの画面で、その締めの後から新しい対応でよいかを一度確認する。不明なら後に回し、過去の該当行は別に確認する（2026-12-13、TD-1356・1367。締めの画面の確認は未実装）。メーカーによる番号変更で旧いバーコードの現物も残る場合は [D-122](decision-log.md) の別件。

#### 仕入れと品出し

仕入れごとに下書き・入庫済みの記録・未完了の明細を一緒に確認できるようにする。発注時の控えは任意で、入荷から始めてもよい。アプリへの入力と値付けの順は固定しない（2026-12-13、TD-1358。TD-1342〜1345 を受けた方針、未実装）。検品・入庫・価格変更・値札の貼替え・品出し・レジへの反映を分け、必要な作業だけを残す。アプリが完了を確かめられる作業は自動で片付ける。価格を保存しただけで値札の貼替えやレジへの反映を済みとしない（2026-12-13、TD-1359。未実装）。

発注書1枚と注文先1社、納品書1枚とメーカー1社がそれぞれ対応するとは限らない（L-129、TD-057・361）。

セールで一時的に仕入原価を下げた定番品は、色ごとに仕入れ後の販売数が今回の仕入れ数に達したら「やること」に「通常原価に戻す」を出す。元から2個ある色に3個追加したら、仕入れ後にその色が3個売れた時点で対象になる。2個残っていてよい。金額を確認して1回の操作で戻す。数量などに曖昧さがあれば先に確認する（2026-12-13、TD-1370・1372・1373、未実装）。入庫後の操作と[未決点](Plans.md#製品の未決判断)を参照。

店では検品の後に値付けして品出しし、以前はその後で手書きの価格を更新していた（FC-022〜026、L-131）。値付け替えが先という回答があり、導入後に入庫が先になるかは店主の質問だった（TD-888・889）。棚に出したかどうかだけでは在庫に入れるか決まらない。取り寄せの客注は入庫の対象外（UI-02-D17、TD-350）。受取済みで翌年請求の品は棚に出さない場合も棚卸しで数える（TD-1013・1014）。

#### 入荷時の過不足

発注合計と納品合計が一致しても、別商品の不足と超過を相殺しない。受取りが決まった分だけ先に入庫する。引取りが未定の超過分は別に置き、在庫に含めない（2026-12-13、TD-1357、REQ-201）。不足と超過を、アプリは自動では残さない。後で届いた分は届いた日に、買い取ると決めた分は決めた日に、新しい仕入れとして入れる（2026-12-27、[D-250](decision-log.md)）。

例として5色を各3個発注し、赤2個・青4個・ほか3色が各3個なら、赤2個・青3個・ほか9個の計14個を入庫する。赤1個の不足と青1個の超過は、電話と伝票で片付ける。赤の追送を受け取れば赤だけ1個増え、伝票訂正だけなら増えない。青を買い取れば青だけ1個増え、別置きのまま返送すれば在庫からは引かない（L-131）。[未決点](Plans.md#製品の未決判断)を参照。

#### 注意: 商品を選ばず、金額だけを打った会計

**レジでは、できるだけ商品を選んで会計する。金額だけを打つのは、どうしても商品を選べないときだけにする。** 金額だけの会計でも受け取った額は正しく残るが、何が売れたかはレジにもアプリにも残らない。だから、次の 2 つが起きる。

- **在庫が減らない。** 店の在庫にある品だったなら、後でその会計に商品を結ぶまで、アプリの在庫は実際より多いままになる（[Square の ADR](adr/2026-12-18-square-register.md) の X40。結ぶ画面は L5 で作る。未実装）。
- **税は 10% として扱う。** アプリが Square に作る 10% の内税を、金額だけの会計にも付ける。付けないと、レシートの消費税にその分が入らない。客から受け取る額は変わらない。ただし、8% の品を金額だけで打つとレシートに 10% と出るので、8% の品は必ず商品を選ぶ（owner の決定 2026-12-26、TD-1970。L3b で作る。未実装）。

今のレジで金額を打って売る場面として、記録に残っているのは次の 3 つだ。新しいレジに替えた後も、同じ場面で起きうる。

| 場面 | 出所 |
|---|---|
| 廃番にして、在庫から外した品を売る | TD-852・853・1253 |
| バーコードの無い値下げ品を売る。店主がいないときに起きやすい | TD-052 |
| 取り寄せの代金を先に受け取るが、JAN がまだ分からない | TD-065 |

Square では、商品を選ばない「任意の金額」に税を付けるかを、税の設定で選べる（[公式の案内](https://squareup.com/help/jp/ja/article/5061-create-and-manage-your-tax-settings)、2026-12-26 に確認）。店の人が Square の画面でこの設定を切ると、上の 10% は付かなくなる。

店に渡す使い方の紙には、「できるだけ商品を選ぶ。8% の品は必ず選ぶ」の 1 行を入れる（ADR の L13）。

#### レジと在庫の運用

- 会計の売上を在庫に自動で反映するまで、v1.0 を出さない（owner 裁定 2026-08-16、D-070。会計の側は D-194）
- Long-dormant no-code excluded items are not modeled as a system feature; they stay outside the product master and are re-registered at new price/cost if they come back — 2026-08-22 owner同意 — `docs/decision-log.md`（D-076）
- The ~80 suppliers are not bulk pre-loaded; they get linked incrementally when chosen in flows like bulk price revision — 2026-08-21/22 owner同意 — `docs/decision-log.md`（D-075）
- Weight-based units（g・kg）are not used in this app — 2026-09-13 owner原文 — [共通規則](function-design/10-common-rules.md) SPEC-UNIT-D1 の単位の一覧の段落
- 店は布・リボン・ひもを 10 cm ごとに切って売り、入庫や棚卸しでもそれより細かい長さは記入しない — 店主回答（owner 経由）2026-10-20・10-21（repo 外の回答台帳 TD-332・TD-364）。残量と仕入れは m 表記、値札は 1 m あたり（2026-09-14 聞き取り）。アプリは 1 cm の精度で長さを受け付け、10 cm 刻みを強制しない（D-119）。
- 人は間違える前提で、間違えたときに検知・停止・訂正できる仕組み（起きても補える・実行前に止める・そもそも操作できない）で守り、設計で防げるものを運用に任せない — owner 判断 2026-09-18〜2026-09-23

### 利用者

- Developer is a family member of the store owner, with a software background — （記録済み） — `docs/project-memory.md`
- Operator is the store owner (non-IT); they are the one who operates the PC, and design should not omit explanations for them. Owner also operates it on occasion; nobody else does — 2026-09-19 owner回答
- Design must assume a non-IT, possibly elderly, low-vision-adjacent user; readability and distinguishability are treated as functional requirements — （記録済み）
- One real user has glaucoma; this shaped the accessibility baseline (forced-colors, target size, contrast) — PR #95 Windows native L3 owner所見
  - 実利用者は赤と黄色の区別がつかない。文字が小さすぎる可能性もあり、老眼もある — owner 伝聞 2026-06-06
- 普段は PC を操作する人の後ろが壁で、客から画面は見えない。客に画面を見せるのは、メーカーサイトのカタログを見せるときだけ — 2026-08-22 聞き取り（repo 外の回答台帳 L-160）、`docs/evidence/issue-90/hearing-2026-08-21-22.sanitized.md`
- 店主は、システムの在庫が実在庫と正確に合っていることを望み、ずれるならそのずれを棚卸しでロス（廃棄・万引き等）として出る範囲内にしてほしいと答えている — 店主回答（2026-03）
- CSV 取込み画面の「エラー N 件」が展開できる操作部だと owner 自身も最初は気づかなかった。owner は、IT に不慣れな店主はもっと気づきにくいと判断した — owner判断2026-08-03
- owner は店と家の 2 拠点を行き来し、家で作業するときはノート PC を家へ持って行く（PC は 1 台のまま）— owner回答2026-09-23

### 未確認

- 日報と月次の画面は[関門 12](Plans.md#導入の前の関門)で確認する。過去日への移動、未取得と売上のない日の区別、訂正・再取得・復元後の内訳と印刷した版との差は実機で未確認。日報の用紙を替える日と移行中の紙は店主と決める。月の売上の紙は別に扱う（D-194）。
- CSV export and print behavior have not been end-to-end verified in real use; owner's own characterization is "まともにテストしたことがない" / "印刷は中身を作っていない" — `docs/backlog.md`（CSV出力・印刷の実挙動確認 項）
- Whether the store will want a network (UNC/NAS) backup destination is still open; current handling is low priority pending an explicit need — `docs/backlog.md`（バックアップ保存先のUNC/ネットワークパス対応 項）
- 導入後、値上げのときに紙の前年リストを手で直す作業をやめるかは未確認。owner は、このアプリを渡すことがその作業の代わりになるはずと考えている — owner回答2026-09-23

owner が既出の記憶があると答えた次の件は、記録を探索した結果、以下のとおり見つかった（未確認へは回さない）。

- レジの部門（最大20程度）の構成は聞き取りで決めた → 見つかった。`docs/db-design/master-tables.md`「初期データ（全21部門、C-1/C-3 2026-03-29 確定）」は同じ 2026-03-29 の「廃番特価の対応方針（利用者ヒアリングで確定）」と同日の店舗ヒアリングに基づく
