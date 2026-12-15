# 関門21 ②-2 紙（店内コードの表とラベル、商品一覧の選択とレジの列）

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

新しい Tauri command（`get_instore_barcodes`）の DTO と、`search_products` の検索の条件（`plu_target`）の wire を足し、route の検索の状態（`plu`）と、状態を持つ画面（ページをまたぐ行の選択と、印刷の流れ）を変えるので R3 にする（DEV_WORKFLOW の Risk Tiers）。

R4 には当たらない。理由は三つある。まず、DB に書かない。`get_instore_barcodes` は読むだけで、採番も予約も商品の更新もしない（S1。書込みを拒む接続で試す）。次に、migration を足さず、復元の処理も変えない。`products.plu_target` の列は前からあり、割当を照合する `instore_code::check_instore_assignment` は①（PR #350）で入っている。最後に、店の実データを使わない。開発と自動試験は合成の物だけを使い、`## L3` の「店の紙で刷る」も、店のプリンターと用紙に S7 の合成の DB の番号を刷るだけだ。

## Goal

Goal Invariant:

### 最小完了条件

店主が「商品検索・一覧」と「PLU書出し」の画面で、1 品か、選んだ複数品の表とラベルを刷れる。刷るのは割当を照合できた店内コードの品だけで、表は A4 の縦、ラベルは選んだ 1 品ごとに 1 片だ。商品一覧では、ページをまたいで選んだ品を、選択中の数と「選択を解除」とともに覚えておける。また、「レジ」の列と絞り込みで、レジに載せる品と載せない品を見分けられる。

### 失敗定義

次のどれかが起きれば失敗だ。

- 割当の合わない番号や、検査数字の違う番号のバーを刷る。
- 同じ品の表とラベルに、違う番号を刷る。
- 刷るたびに（取消と刷り直しでも）番号を振る。
- 全部を除いたのに印刷へ進む。または、除いた品を理由と直し方なしで落とす。
- 選んでいない品を刷る。

### 非目的

PLU の書出し・確定・翌日の照合と、レジでの照会は②-1（PR #391）が扱う。②を 2 本に分けたのは owner の決定だ（回答台帳 TD-1511、2026-12-16）。売上・返品・棚卸しは③（PR #395）、実機での結合と初期投入は④が扱う。紙をレジで読む確かめは、④の予行の日に行う（TD-1171 (3)）。ラベルの寸法と配置は、店の答え（回答台帳 Q-119）まで決めない（S4）。商品一覧の詳細の開き方（50 UI-01a-D17）と、選び方の見せ方の完成形は関門 20 で決める（TD-1501・TD-1505 (2)）。画面の名前は今のメニューのままにし、統合の後の名（「商品と在庫」）にするのは D-138 を実装する時だ。

## Scope

出所は、[設計計画の Scope](2026-12-08-instore-code-design.md#scope) の契約 7 と、契約 4 の復元の段のうち印刷の入口の分、[backlog の②の行](../backlog.md#instore-code-d188) のうち紙と商品一覧の分だ。設計の正本は Design Readiness に挙げる。Rust の相対パスは `src-tauri/src/`、画面の相対パスは `src/` 基準。

- S1 `get_instore_barcodes`（30 §4.3、41 §17.6）。
  1. BIZ。持ち主は `biz/instore_code.rs` で、`get_instore_barcodes(conn, product_codes) -> Result<InstoreBarcodes, BizError>` を読むだけの関数として足す。空の入力と、同じキーが 2 回ある入力は、何も読まずに `ValidationFailed` で拒む。
  2. 品ごとの判定。キーごとに、次の順で最初に当たった所で決める。
     - 商品があり、店内コードが無い → `no_instore_code`（番号は空）。
     - 商品が無く、同じキーの予約（`instore_code_repo::find_reservation_by_product_code`）も無い → `product_missing`（番号は空）。
     - 番号（商品の店内コード。商品が無ければ予約の番号）とキーを `check_instore_assignment` に渡し、拒まれた → `AssignmentRefusal` の理由・キー・番号をそのまま引き継ぐ。`ProductMissing` は `product_missing`、`ReservationMissing` は `reservation_missing`、`Mismatch` は `assignment_mismatch` にする。
     - 割当は合うが、`is_valid_sales_number` が偽 → `invalid_number`。DB の CHECK は桁の数と先頭の `24` だけを見て、検査数字は見ないからだ。
     - ほかは照合できた品にする。廃番の品とレジの対象外の品も除かない。ラベルを貼ってから「載せる」にする流れ（D-189）があるからだ。
  3. 出力。照合できた品（`product_code`・`name`・`original_jan: Option<String>`・`instore_code`）の一覧と、除く品（`product_code`・`name: Option<String>`・`instore_code: Option<String>`・`reason`）の一覧を返す。品名が空なのは商品の無い品だけで、画面はそこにキーを出す。番号が空なのは、`no_instore_code` と、予約も無い `product_missing` だけだ。照合できた品は、元JAN のある品を元JAN ごとにまとめ（元JAN の順、仲間の中は商品コードの順）、その後に元JAN の無い品を商品コードの順に置く。表とラベルは、この並びをそのまま使う。除く品は入力の順に返す。除く理由 `InstoreBarcodeExcludedReason` は上の 5 値で、serde（snake_case）と specta を付ける。
  4. CMD と生成。`cmd/plu_export_cmd.rs` に command を足し（41 §17.6 の CMD-08）、BIZ の型をそのまま wire に出す。`lib.rs` の `generate_handler!` と `collect_commands!` の両方に登録し、`src/lib/bindings.ts` を生成し直す。`docs/architecture/cmd-task-specs.md` の CMD-08 は既にこの command を挙げているので、そのまま使う。`src-tauri/src/finite_enum_contract_tests.rs` の応答だけの enum の試験に 5 値を登録する。
- S2 印刷（67 §67.12a、UI_TECH_STACK §6.5.5）。
  1. 入口。「商品検索・一覧」の表と「PLU書出し」の未反映の一覧の上に、選択中の数と並べて「表を印刷」「ラベルを印刷」を置く。名前と置き場は、`## L3` の観点で owner が見て決める。どちらのボタンも、押すたびに選んだ品の商品コードだけで `getInstoreBarcodes` を呼ぶ。結果を cache から使い回さず、押した時点の DB で照合する。
  2. 結果の見せ方。照合できた品には「番号を照合できました」を出す。除く品には、品名（無ければ商品コード）・番号（あれば）・理由の文を出す。割当の 3 つの理由（`product_missing`・`reservation_missing`・`assignment_mismatch`）には、「バックアップ・復元」の画面（`/settings/backup`）への導線を添える。設計計画の契約 4 の復元の段が、各入口で品名・番号・原因と復元の画面への導線を示すと決めているからだ。全部を除いたときは印刷へ進まない。
  3. 紙。照合できた品が 1 品以上あれば、紙を描き、DOM に出た後で `window.print()` を 1 回呼ぶ（日報の `ExportBar.tsx` と同じ順）。表とラベルは別々に刷り、どちらも Windows の印刷の画面を 1 回だけ開く。枚数は、印刷の画面の部数で増やす（TD-1496 の Q1、TD-1160）。表もラベルも、品名・人が読める番号・同じ番号の EAN-13 のバーを持つ。表は A4 の縦で、`src/styles/globals.css` の今の `@page` をそのまま使う。ラベルは S4 に従う。
  4. バー。EAN-13 のバーは、新しい依存を足さずに画面の code で描く（UI_TECH_STACK §6.5.5）。表とラベルは、同じ 1 つの関数が作ったバーと番号の文字を使う。
  5. 番号を振らない。S1 が読むだけなので、取消と刷り直しでも番号は変わらない。
- S3 品を選ぶ操作（50 §50.6、TD-1499・TD-1501・TD-1502・TD-1505 (2)）。
  1. 部品。商品一覧の表と、PLU 書出しの未反映の一覧は、同じ選び方の部品を使う。選択は画面ごとに別々に持つ。
  2. 操作。
     - 行を押すと、その 1 品だけを選ぶ。
     - Ctrl を押しながら押すと、1 品ずつ足し外しする。
     - Shift を押しながら押すと、起点の行から押した行までを足す。範囲は今のページの行の中だけで、ページを移ると起点を消す。起点の無いときの Shift の押下は、普通の押下と同じに扱う。
     - 押したまま引っ張ると、なぞった行を選ぶ。
     - キーボードでは、行にフォーカスして Space で足し外しし、Shift と上下の矢印で範囲を広げる。

     普通に押したときと引っ張ったときに、ほかのページの選択まで外れるのは、TD-1499 の「Google ドライブのように」に合わせた実装案だ。owner が決めた振舞いではないので、`## L3` の観点で owner が見て決める。
  3. 覚えておく。選択はページを移っても検索の条件を変えても覚え、画面に選択中の数と「選択を解除」を出す（TD-1502）。選択は URL に持たない。50 §50.4 の `selected` は行の詳細のもので、別の物だからだ。「修正」を押しても選択は変えず、商品修正から戻ったときも残す。戻ったときに残すのは、計画の review の Codex P2-9「意図せず印刷対象を変更しない」から出た要件で、`## L3` の合否には入れない。
  4. 読み上げと見た目。表は `role="grid"` と `aria-multiselectable` を持ち、選んだ行は `aria-selected` と、色に頼らない印で示す。既にある `src/features/ej-receipts/EjReceiptsPage.tsx` の行の選択の形に合わせ、design-system の「色だけで符号化しない」に従う。
  5. 詳細。詳細はダブルクリックか「詳細」ボタンで開く前提にする。この lane では詳細を作らず、50 UI-01a-D17 は関門 20 で決め直す（S8）。2 列などの見せ方も関門 20 で決める。
- S4 ラベルの用紙（67 §67.12a、TD-1498・TD-1504、回答台帳 Q-119）。
  1. 固定する契約は「選んだ 1 品ごとにラベルを 1 片出す」だけだ。寸法・余白・列・段・刷り始めの面は、Q-119 の答えまで決めない。店はラベルプリンタを持たず、エーワンの「ラベル屋さん10」でシールを作っているらしい（owner の又聞き）。
  2. `globals.css` の `@page` は日報と表の A4 の縦なので、ラベルの用紙の寸法は分けて持つ。ラベルの配置は、実装の最後に置く。
  3. 答えで決めた値は 67 §67.12a に書く。答えが Scope・AC・Ledger を変えるときは、答えの時期によらず、Gated Amendment と計画の review を経て、`plan-approve.sh --amend` の後に実装する。たとえば、刷り始めの面を選ぶ操作を足すときがそれに当たる。答えが無いまま実装の終わりに来たら、Coordinator が、ラベルを後の lane へ分けるかどうかを owner に諮る。
- S5 Ctrl+P の案内（56 UI-09a-D18、TD-1496 の Q3）。
  1. `src/features/daily-sales/components/PrintUnsupportedNotice.tsx` の `ponytail:` の comment は、紙を描く画面が 2 つ以上になれば描いている数を数える形にする、と上限を名指している。この lane がその 2 つ目なので、紙ごとの印で数える形に直す。描き始めで印を足し、終わりで外し、印が 1 つでもあれば案内を描かない。`ExportBar.tsx` は印刷の後と画面を離れるときの両方で終わりを知らせるので、同じ紙の印は 2 度外しても 1 度だけ減る形にする。
  2. 案内の文は「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。」にする。TD-1496 の Q3 で決めたのは入口を名指すことなので、名前は今の画面に合わせる。
- S6 商品一覧のレジの列と絞り込み（50 UI-01a-D10〜D12・§50.4・§50.7、20 §2.3、40 §5.4、51 UI-01b-D2、D-189）。
  1. 検索。`db/product_repo.rs` の `ProductSearchQuery` に、省略できる `plu_target: Option<bool>`（`#[serde(default)]`）を足す。`search_products` は、値があれば COUNT とページの取得の両方を `p.plu_target = ?` で絞る（20 §2.3）。command と BIZ-01 は、今のまま query を渡す。
  2. 画面。`src/features/products/search.ts` で、route の検索の条件に `plu`（`all`・`on`・`off`。既定は `all` で、知らない値と旧い `pending` も `all`）を足し、`plu_target` へ null・true・false で写す（50 §50.4）。`src/features/products/lib/return-to.ts` で、商品修正から同じ条件へ戻す。`ProductListPage.tsx` に「レジ」の 3 択を置き、`isFilterDefault` と「絞り込みを解除」にも `plu` を含める（50 §50.7）。`ProductTable.tsx` には「レジ」の列（「載せる」「載せない」）を、在庫数と操作の間に置く。50 UI-01a-D16 の 9 列の並びは統合（D-138）の後の形なので、今の build ではレジを操作の列の前に置く。
- S7 試験の入力物。`io/l3_fixtures.rs` に、②-2 の L3 用の合成の DB を作る組を足す。
  1. 入れる品。
     - 同じ元JAN の 2 品（店内コードあり。レジの対象で、未反映）
     - 元JAN の無い 1 品（店内コードあり）
     - 割当の合わない 1 品（店内コードはあるが、予約を消した品）
     - 店内コードのある廃番の 1 品と、レジの対象外の 1 品
     - 表示件数 50 で 2 ページになる数（合わせて 51 品以上）
  2. 予約を消すのは、通常の操作では作れないので、予約の表から直に消す。①の組が要再確認の範囲を直に書くのと同じ扱いだ。
  3. 読み戻しの試験で、`## L3` の表の期待と一致することを固定する。期待は、どの品が照合でき、どの品が何の理由で除かれるかと、レジの 3 択ごとの件数だ。Coordinator は、`docs/templates/windows-l3.md` に沿ってこの DB を L3 の PC に置く。
- S8 同じ PR の docs の同期（TD-765 の B）。
  1. 関門と backlog。取り込み先の `docs/Plans.md` の関門 21 の文から、紙（②-2）を残りとして挙げる語だけを外し、ほかの済み・残りの記述はそのまま保つ。取り込み先の `docs/backlog.md` の `instore-code-d188` の項目も同じく、紙と商品一覧の分だけを外し、L3 で残った確かめがあれば「残り」として書く。同じ file の「商品と在庫の画面の統合の runtime」の項目に、行の押下を印刷の選択に使ったので、UI-01a-D17 の詳細の開き方を関門 20 で決め直すこと（TD-1505 (2)）を書く。`docs/FUNCTION_DESIGN.md` の冒頭の D-188 の文から、紙を runtime待ちとして挙げる語を外す。
  2. BIZ・CMD の正本。30 §4.3 に、`get_instore_barcodes` の BIZ の型、判定の順、並びを書く。41 §17.6 の `get_instore_barcodes(product_codes)` に wire の型と 5 つの理由の値を書き、§17.9 の登録の例に足す。
  3. 画面の正本。67 §67.12a の「未決。②でownerに確かめる。」の文を、S4 の固定の契約と、Q-119 の答えまで決めない項目に書き換える。同じ節に、除く品へ番号と復元の画面への導線を出すこと（S2 の 2）を足す。50 §50.6 に S3 の選び方とレジの列を書き、§50.2 の UI-01a-D17 の行に、関門 20 で決め直す印を付ける。56 UI-09a-D18 の Ctrl+P の文を S5 の 2 の文に替え、描いている紙を数えることを書く。

### 期待を直す既存の試験

設計の正本との食い違いで直す試験は、次の表の試験だけだ。どれも削除や弱体化ではなく、残す保証は変えた後も確かめる。

| 変える契約 | 影響する試験 | 残す保証 |
| --- | --- | --- |
| 50 §50.4 の `plu` を検索の条件に戻す（D-189。既定と、旧い値・知らない値は `all`） | `src/features/products/search.test.ts` の「REQ-907 / UI-01a-D10〜D12（撤去）: URL に残った plu を無視し、検索の payload に運ばない」と「UI-01a-D2/D4: normalizes invalid URL values before command payload」（正規化の結果に `plu` が加わる）、`src/features/products/ProductListPage.test.tsx` の「REQ-907 / UI-01a-D10〜D12（撤去）: PLU表示・PLU 一括操作を持たず、URL に残った plu を検索の payload に運ばない」 | 旧い `plu=pending` で絞り込まない（`plu` は `all`、`plu_target` は null）。ほかの欄の無効な値の直し方。PLU の移行の表示・一括操作・「PLU」の列を出さない |
| 50 §50.4 の「すべて」は `plu_target = null` | `search.test.ts` の「UI-01a-D1/D3: defaults to active products payload」「UI-01a-D2/D3: maps URL params to generated enum payload」、`src/features/products/hooks/useProductList.test.tsx` の「UI-01a-D1/D3: initial render searches active products with safe defaults」 | ほかの欄の値 |
| UI-01a-D10 の「レジ」の列 | `src/features/products/components/ProductTable.test.tsx` の「REQ-105 UI-01a-D13 places cost immediately after selling price and renders the value」の見出しの並び | 原価が売価の右隣にある |
| 56 UI-09a-D18 の Ctrl+P の文（TD-1496 の Q3） | `src/features/daily-sales/components/ExportBar.test.tsx` の `PRINT_NOTICE`、`src/components/layout/RootLayout.test.tsx` の「UI-09a-D18: どの画面にも印刷のときだけ出す案内を 1 行置く」 | 紙を描いている間は描かない。画面を離れたときと `window.print()` が throw したときに戻る。画面には出さず、印刷のときだけ出す |

### ②-1 との境と、並走する lane との重なり

起票の時点で `git diff --name-only origin/main...origin/<branch>` を流した。PR #391・#394・#395 の差分は、どれも packet の 1 file だけだった。

- 使う物。②-2 が使うのは、①で入った `biz/instore_code.rs` の `check_instore_assignment`・`AssignmentRefusal`・`AssignmentRefusalReason`・`is_valid_sales_number` と、`db/instore_code_repo.rs` の `find_reservation_by_product_code` だけだ。②-1 が新しく作る物（書出しの記録、確定を守る関数、止まった理由の値）は使わない。
- merge の順。②-1（PR #391）を先に merge する。②-1 は準備で `check_instore_assignment` を呼び始め、上の 3 つ（関数と 2 つの型）の `cfg_attr(not(test), expect(dead_code))` の印を外す。②-2 は、②-1 の merge を含む main と同期してから Ready にする。②-1 の merge より前に②-2 の実装を進めるときは、②-2 も同じ 3 つの印を外し、同期のときに同じ行の変更を合わせる。
- ②-1 と同じ file。1f693b71 の packet の②-1 の範囲から読むと、次が重なる。
  - `src/features/plu-export/PluExportPage.tsx` と同じ名の試験。②-1 は保存の状態・群の選択・未反映の欄を書き直し、②-2 は未反映の一覧に選択と印刷を足す。未反映の一覧の行は両方が触るので、②-2 は同期のときに、②-1 の欄（販売番号）の上に選択を載せ直す。
  - `cmd/plu_export_cmd.rs`（②-1 は wire を変え、②-2 は command を 1 つ足す）、`lib.rs` の登録、`finite_enum_contract_tests.rs`、`db/product_repo.rs`（②-1 は全枠照合の 2 つの関数を移し、②-2 は `search_products` の条件を足す）、`io/l3_fixtures.rs`（どちらも組を足す）、`src/lib/bindings.ts`（生成し直しで合わせる）。
  - docs。67（②-1 は §67.6〜§67.11、②-2 は §67.12a）、41 §17.6（②-1 は準備・確定・一覧の wire、②-2 は `get_instore_barcodes`）と §17.9、`docs/Plans.md` の関門 21 の文、`docs/backlog.md` の `instore-code-d188` の項目、`docs/FUNCTION_DESIGN.md` の冒頭の文。Plans・backlog・FUNCTION_DESIGN は、どちらの lane も、取り込み先の文から自分の分だけを外す（S8 の 1）。
- ③（PR #395）。③は `find_products_by_sales_number` を呼び始めるので、上の 3 つを含む 6 つの印を外す。ほかに、`io/l3_fixtures.rs`、`db/product_repo.rs`（③は `list_shared_jan_conflicts` を外す）、`src/lib/bindings.ts`、`docs/Plans.md` の関門 21、`docs/backlog.md` の `instore-code-d188` が重なる。②-2 と③の merge の順は決めず、後に merge する側が同じ行の変更を合わせる。
- PR #394 は `biz/instore_code.rs` の `issue` と採番表の読み書きを変える。②-2 は同じ file に関数を足すだけで、同じ関数には触らない。

## Acceptance Criteria

次の各項目は、記載した結果がすべてそろえば PASS、それ以外は FAIL。

- AC1 `src-tauri` で `cargo slot test`。Test Plan の Rust の試験（`instore_barcodes`、`plu_filter` の DB の側、`wire_roundtrip`、`l3_fixtures`）と既存の試験が通る。既存の Rust の試験の期待は変えない。`ProductSearchQuery` の struct の式に欄を足すのは、期待の変更に数えない。
- AC2 repo 直下で `npm run generate:routes`、続けて `npm test`。`row_select`・`barcode_print`・`print_notice`・`plu_filter` の画面の試験が通る。既存の試験で期待を変えたのは、Scope の「期待を直す既存の試験」の表の試験だけだ。
- AC3 `src-tauri` で `cargo slot run --bin generate_bindings` と `cargo slot run --bin generate_traceability -- --check`、repo 直下で `npm run typecheck` と `bash scripts/check-command-drift.sh` が、すべて exit 0。生成し直しで差分が増えない。`src/lib/bindings.ts` に `getInstoreBarcodes` と、`ProductSearchQuery` の `plu_target?: boolean | null` がある。
- AC4 刷るたびに番号を振らない。`instore_barcodes` の試験が、`PRAGMA query_only` の接続で `get_instore_barcodes` を呼び、書込みを拒まれずに結果を得る。
- AC5 docs。`bash scripts/doc-consistency-check.sh` が exit 0・ERROR 0。`git diff origin/main...HEAD -- docs/Plans.md` の変更は関門 21 の行だけで、外したのは紙（②-2）を残りとして挙げる語だけだ。`rg -n '店内コードの表とラベルは商品検索・一覧の画面から' docs/function-design/56-ui-daily-sales.md` が 1 件以上当たり、`rg -n '②でownerに確かめる' docs/function-design/67-ui-plu-export.md` は 0 件だ。

## Design Readiness

この lane は、関門 21 の②を 2 本に分けた紙の側だ（owner の決定 TD-1511）。②の着手の承認（TD-1493、2026-12-15）を引き継ぐ。設計の正本は、D-188・D-189、67 §67.12a、50 §50.4・§50.6・§50.7・UI-01a-D10〜D12・D17、51 UI-01b-D2、56 UI-09a-D18、41 §17.6・§17.9、30 §4.3、20 §2.3、40 §5.4、UI_TECH_STACK §6.5.5、`docs/architecture/cmd-task-specs.md` の CMD-08 だ。これらは設計の lane（PR #343）で正本に入った。②-2 の範囲は、設計計画の契約 7 と、その Ledger の 7・8 だ。

今の code と照らすと、次のことが分かった。①で入っていた分は、店内コードの欄と予約、`check_instore_assignment`（`cfg_attr(not(test), expect(dead_code))` の印つきで、②-1・②-2・③が最初の呼出し側になる）、`is_valid_sales_number`、商品一覧の店内コードと元JAN の表示だ。まだ無い分は、Scope の S1〜S7 の全部だ。起票の時点の origin/main（1126f6e1）で `rg -n 'get_instore_barcodes|getInstoreBarcodes' src src-tauri/src` は 0 件で、`src/features/products/search.ts` と `ProductSearchQuery` に `plu` も `plu_target` も無い。

設計の空きと、この計画での扱いは次のとおり。どれも技術の詳細か、owner が決めた振舞いの書き写しなので、計画で決めて正本へ書く（S8）。

- `get_instore_barcodes` の型。41 §17.6 は 1 行の説明だけで、出力の型・除く理由・BIZ の持ち主が無い。S1 で決める。
- 除く品の番号と直し方。67 §67.12a は品名と理由だけを出すと書くが、設計計画の契約 4 の復元の段は、各入口で品名（無ければキー）・番号・原因と、復元の画面への導線を出すと決めている。S1 の 3 と S2 の 2 でそろえる。
- 選び方。50 §50.6 に選択の契約が無く、行の押下で詳細を開く UI-01a-D17（D-138、未実装）と食い違う。owner の決定（下の 3）で行の押下を選択にする（S3）。
- ラベルの用紙。寸法と配置は店の答えを待ち、S4 のとおり扱う。
- 絶対の保証は「刷るたびに番号を振らない」だ。`get_instore_barcodes` が書込みを持たないことで支え、書込みを拒む接続で取得できる試験を置く（AC4）。

### 決まったこと（owner の答え）

原文は、repo の外の回答台帳にある。

1. 紙と印刷の形（TD-1160、TD-1496 の Q1）。ラベルは店で用意し、アプリは単品と複数品のバーコードを出す。表は A4 の縦、ラベルは店の用紙にし、どちらも Windows の印刷の画面から出す。行き先は S2・S4。
2. Ctrl+P の紙の文（TD-1496 の Q3）。表とラベルの入口を名指す。行き先は S5。
3. 選び方（TD-1499・TD-1501・TD-1502・TD-1505 (2)）。選んだ品をまとめて刷り、Google ドライブのように選ぶ。今の表のまま行を選び、ページを移っても選択を覚える。行を押すと選び、UI-01a-D17 は関門 20 で決め直す。行き先は S3。
4. ラベルの用紙（TD-1498・TD-1504、Q-119）。店の答えを待つ。行き先は S4。
5. ②の分け方（TD-1511）。②をレジ（②-1）と紙（②-2）に分ける。行き先は非目的と、Scope の「②-1 との境」。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
| --- | --- | --- | --- | --- |
| 設計計画の契約 7・Ledger 7・8、TD-1159・TD-1160・Q-084（単品と複数品の表とラベル。同じ品は表とラベルで同じ番号） | 67 §67.12a、41 §17.6、30 §4.3、UI_TECH_STACK §6.5.5 | S1・S2 | instore_barcodes、barcode_print | L3「表とラベル（1 品の表）」「（複数品のラベル）」「（取消と刷り直し）」「（PLU 書出しの画面から）」 |
| 71 §71.7 手順 6a の 6、設計計画の契約 4 の復元の段（照合できた番号だけを刷る。除く品は品名〈無ければキー〉・番号・原因と、復元の画面への導線） | 30 §4.3、41 §17.6、67 §67.12a | S1・S2 | instore_barcodes、barcode_print | L3「表とラベル（複数品のラベル）」「（全部を除く）」 |
| TD-1499・TD-1501・TD-1502・TD-1505 (2)（選び方） | 50 §50.6、50 UI-01a-D17 | S3 | row_select | L3「表とラベル（選ぶ操作）」 |
| TD-1496 の Q1、TD-1498・TD-1504、Q-119（紙の形とラベルの用紙） | 67 §67.12a、UI_TECH_STACK §6.5.5 | S2・S4 | barcode_print | L3「店の紙で刷る」 |
| TD-1496 の Q3、UI-09a-D18（Ctrl+P の文と、描いている紙の数） | 56 UI-09a-D18 | S5 | print_notice | L3「表とラベル（Ctrl+P）」 |
| D-189、UI-01a-D10〜D12、UI-01b-D2（レジの列と絞り込み） | 20 §2.3、40 §5.4、50 §50.4・§50.7・UI-01a-D10〜D12、51 UI-01b-D2 | S6 | plu_filter | L3「商品一覧のレジの列」 |
| backlog の「各項目の生成義務」 | 41 §17.9、`docs/architecture/cmd-task-specs.md` CMD-08 | S1・S6 | wire_roundtrip | 非対象（自動試験） |
| L3 の入力物 | `docs/templates/windows-l3.md` | S7 | l3_fixtures（②-2 の組） | L3 の最初の 8 行の入力 |
| TD-765 の B | `docs/Plans.md` 関門 21、`docs/backlog.md` `instore-code-d188`、`docs/FUNCTION_DESIGN.md` | S8 | AC5 の `git diff`・`rg` と doc-consistency-check | 非対象 |

## Test Plan

Test Name は試験の組だ。Rust の試験は `test_<組>_req<NNN>_` で始め、frontend の試験は名前に組と REQ を入れ、`rg` で引けるようにする。REQ は、`get_instore_barcodes` が REQ-101（BIZ-01 の店内コード）、商品一覧が REQ-103、PLU 書出しの画面が REQ-402 だ。実名は実装の PR で決める。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
| --- | --- | --- | --- | --- |
| 41 §17.6、30 §4.3 | 割当の合わない番号を刷る・刷るたびに番号を振る・除く品の番号を落とす | Rust＋CMD・負の試験 | instore_barcodes | (a) 正常。同じ元JAN の 2 品・元JAN の無い品・廃番の品・レジの対象外の品（どれも有効な店内コード）が、品名・元JAN・店内コードつきで照合できた側に出る。並びは S1 の 3 のとおりで、同じ元JAN の 2 品が隣り合い、元JAN の無い品がその後だ。(b) 除く。理由ごとに別の品を作り、どれも S1 の 2 の理由・キー・番号で除く。予約の残る無いキーは `product_missing` で予約の番号つき、予約も無い無いキーは `product_missing` で番号が空、店内コードの無い品は `no_instore_code`、予約を消した品は `reservation_missing`、別の品に予約した番号を持つ品は `assignment_mismatch`、割当は合うが検査数字の違う番号は `invalid_number` だ。品名が空なのは無いキーの 2 つだけだ。(c) 空の入力と重複のある入力は `ValidationFailed`。(d) `PRAGMA query_only` の接続でも、(a)(b) と同じ結果を得る。照合を飛ばす一時の変更（(b) の 2 品が照合できた側に出る）、廃番を除く一時の変更、書込みを足す一時の変更で落ちる。 |
| 50 §50.6 | 選択が操作と食い違う・ページや条件を変えて選択を失う | 画面 | row_select | 商品一覧で、行の押下は 1 品だけを選び、ほかのページの選択も外れる。Ctrl は足し外し、Shift は起点から今のページの中の範囲、引っ張るとなぞった行だけ、Space は足し外し、Shift と上下の矢印は範囲を広げる。ページを移ると Shift の起点が消え、次の Shift の押下は普通の押下と同じになり、選択は残る。検索の条件を変えても選択中の数は変わらず、「選択を解除」で 0 になる。「修正」を押しても選択は変わらず、商品修正から戻っても残る。選択は URL に出ない。表は `aria-multiselectable` を持ち、選んだ行は `aria-selected` と、色でない印を持つ。PLU 書出しの未反映の一覧でも同じ部品で同じ操作ができ、2 つの画面の選択は混ざらない。ページを移ると選択を消す一時の変更と、Shift の範囲をページの外まで広げる一時の変更で落ちる。 |
| 67 §67.12a、UI_TECH_STACK §6.5.5 | 違う番号のバーを刷る・表とラベルで番号が違う・全部を除いても刷る・選んでいない品を刷る | 画面 | barcode_print | (a) バー。合成の番号 `2401000010019` で、描いたバーの並び（95 の module。左の 6 桁の組の選び方を含む）が、試験に文字列で書いた期待と一致する。同じ品を表とラベルに出し、両方のバーと人が読む番号が、同じ期待と一致する。(b) 流れ。メニューの「商品管理」から「商品検索・一覧」（`/products`）と「PLU書出し」（`/products/plu-export`）へ入り、どちらでも 1 品と複数品を選んで刷るまで進む。`getInstoreBarcodes` には選んだ品の商品コードだけが渡り、押すたびに呼ばれる。(c) 結果。照合できた品に「番号を照合できました」が出る。除く品には品名（無ければ商品コード）・番号（あれば）・理由の文が出て、割当の 3 つの理由には「バックアップ・復元」への導線が付く。全部を除くと `window.print()` を呼ばない。(d) 紙。ラベルは照合できた 1 品ごとに 1 片だ。表は今の A4 の縦の `@page` で描き、ラベルは表と別の用紙の指定を持つ。1 回の押下で `window.print()` は 1 回だけ呼ばれる。ラベルの番号を元JAN から作る一時の変更と、全部を除いても印刷する一時の変更で落ちる。 |
| 56 UI-09a-D18 | 紙に Ctrl+P の案内が混ざる・紙が無いのに案内が消える | 画面 | print_notice | 紙を描いている間は案内を描かない。2 つの紙の一方だけを閉じた時点でも描かない。同じ紙が終わりを 2 度知らせても、もう一方の紙が残っていれば描かない。紙が 1 つも無いときの案内の文は、S5 の 2 の文と一致する。`ExportBar.test.tsx` の既存の保証（画面を離れたときと、`window.print()` が throw したときに戻る）は残る。描いている数を 1 つの印に戻す一時の変更で落ちる。 |
| 20 §2.3、50 §50.4・§50.7・UI-01a-D10〜D12、51 UI-01b-D2 | レジの列と絞り込みが食い違う・解除で戻らない | 画面＋DB | plu_filter | DB の側。`plu_target` が無い・null・false・true の要求を受け、無いと null は絞り込まず、false と true は COUNT とページの取得の両方を同じ条件で絞る。画面の側。「レジ」の列の文字が `plu_target` と一致する。3 択が null・true・false を送り、旧い `plu=pending` は「すべて」として読む。「レジ」だけで 0 件にすると「絞り込みを解除」が出て、押すと全件に戻り、並び順と表示件数は保たれる。商品修正から同じ条件に戻り、設定を変えて条件から外れた品は一覧から消える。`isFilterDefault` から `plu` を外す一時の変更で落ちる。 |
| backlog の生成義務 | 登録の漏れ・wire の取り違え | serde＋生成 | wire_roundtrip | `get_instore_barcodes` が `generate_handler!` と `collect_commands!` の両方にある（`check-command-drift.sh`）。`InstoreBarcodeExcludedReason` の 5 値の wire の文字列が、`finite_enum_contract_tests.rs` の応答だけの enum の試験にある。除く品の `name` と `instore_code` の空は、JSON の null で出る。 |
| L3 の入力物 | L3 の期待と DB がずれる | 合成の物の読み戻し | l3_fixtures（②-2 の組） | S7 の DB で、全部のキーを `get_instore_barcodes` に渡した結果（照合できた品と、除く品の理由）と、レジの 3 択ごとの件数と、品の総数（51 以上）が、`## L3` の表の期待と一致する。 |

## L3

最初の 8 行は、隔離した Windows で、開発の build と S7 の合成の DB を使う。最後の「店の紙で刷る」は 67 §67.12a の実機の確かめで、②-2 の Ready の前に、owner か管理者が店のプリンターと店のラベルの用紙で行う（TD-1496）。どの行も、操作をして記載の結果がすべてそろえば PASS、それ以外は FAIL。

| 画面 | 到達手順 | 合格の形 |
| --- | --- | --- |
| 商品一覧のレジの列 | 左のメニューで「商品管理」を開き、「商品検索・一覧」を押す。「レジ」の絞り込みを「載せる」「載せない」「すべて」の順に選ぶ。検索の語を入れて 0 件にし、「絞り込みを解除」を押す。1 品の「修正」を開いて保存し、一覧へ戻る | 「レジ」の列に「載せる」か「載せない」が文字で出て、選んだ絞り込みと合う。「絞り込みを解除」で全件に戻る。修正から戻ると、同じ絞り込みのままだ |
| 表とラベル（1 品の表） | 「商品検索・一覧」で、店内コードのある 1 品の行を押して選び、「表を印刷」を押す | 画面に「番号を照合できました」が出て、印刷の画面が 1 つ開く。プレビューの表に、品名・人が読める番号・バーが出る。番号は、一覧のその品の「店内コード」と同じだ |
| 表とラベル（選ぶ操作） | 表示件数を 50 にする。(1) Ctrl を押しながら 2 品を押す。(2) Shift を押しながら離れた行を押す。(3) 押したまま 3 行を引っ張る。(4) 行にフォーカスして Space を押し、続けて Shift と下の矢印を押す。(5) 次のページへ移り、Ctrl を押しながら 1 品を押してから、前のページへ戻る。(6) もう一度次のページへ移り、1 品を普通に押す。(7) 前のページへ戻って Ctrl を押しながら 1 品を足し、次のページへ移って 2 行を引っ張る。(8) 「選択を解除」を押す | どの操作の後も、選んだ行の印と、画面の選択中の数が合う。(5) で前のページへ戻ると、前のページの選択が残っている。(6) の後の選択中の数は 1 で、(7) の後は 2 だ。(8) で選択中の数が 0 になる |
| 表とラベル（複数品のラベル） | 同じ元JAN の 2 品と、元JAN の無い 1 品と、割当の合わない 1 品（S7 の予約を消した品）を選び、「ラベルを印刷」を押す | 画面では、割当の合わない品が品名・番号・理由つきで除かれ、「バックアップ・復元」への導線が付く。ほかの 3 品には「番号を照合できました」が出る。プレビューでは、同じ元JAN の 2 品が隣り合い、元JAN の無い品はその後に出て、照合できた 1 品ごとにラベルが 1 片ずつある |
| 表とラベル（取消と刷り直し） | 上の続き。印刷の画面を 1 度キャンセルし、もう一度「ラベルを印刷」を押して刷る | 一覧のそれぞれの品の「店内コード」が、キャンセルと刷り直しの前と同じだ |
| 表とラベル（全部を除く） | 割当の合わない品だけを選び、「表を印刷」を押す | 印刷の画面が開かず、その品の品名・番号・理由が出る |
| 表とラベル（PLU 書出しの画面から） | 「PLU書出し」を開き、未反映の一覧で 1 品を選んで「表を印刷」を押す。続けて 2 品を選んで「ラベルを印刷」を押す | どちらも、「商品検索・一覧」から刷ったときと同じ形で出る |
| 表とラベル（Ctrl+P） | 「商品検索・一覧」に戻る。表もラベルも刷っていない状態で Ctrl+P を押す | 印刷のプレビューの先頭に「この画面の印刷には対応していません。日報は日次売上の画面の「日報を印刷」から、店内コードの表とラベルは商品検索・一覧の画面から印刷してください。」が出る |
| 店の紙で刷る | 店のプリンターと、店のラベルの用紙を使う。開発の build の「商品検索・一覧」で、1 品の表を刷る。続けて、同じ元JAN の 2 品と元JAN の無い 1 品のラベルを刷る。もう一度、印刷の画面で部数を 2 にしてラベルを刷る。刷ったラベルは合成の番号なので、商品に貼らない | どれも印刷の画面は 1 つだけ開く。表は A4 の縦に収まり、文字とバーが余白で欠けていない。ラベルは選んだ 1 品ごとに 1 片で、用紙の片に収まり、1 片が 2 枚の紙に分かれず、欠けていない。寸法と配置は、店の答えで決めたもの（S4）だ。刷った番号は、一覧の「店内コード」と同じだ。部数 2 では、各品が 2 片ずつ出る。紙をレジで読む確かめは、この行では行わない（TD-1171 (3) の予行で行う） |

「店の紙で刷る」が FAIL なら、owner へ戻す。67 §67.12a の次案は、実寸の PDF を作って刷る形だ。

### L3 で見て決める観点

上の表の PASS / FAIL とは別に、owner が画面の流れの中で見てから決めるものだ。決めた結果で文や振舞いが変わるときは、L3 の後に設計と code を直す。

| 観点（出所） | owner が見る画面・操作 | 決めること |
| --- | --- | --- |
| 印刷のボタンの名前と置き場（67 §67.12a） | 「表とラベル」の行の、2 つの画面 | 「表を印刷」「ラベルを印刷」の名前と置き場を、このまま使うか |
| 普通に押す・引っ張るで、ほかのページの選択まで外れる形（TD-1499・TD-1502。外れる部分は、Google ドライブに合わせた実装案） | 「表とラベル（選ぶ操作）」の (6)・(7) | この形でよいか。ほかのページの選択を残す形にするか |
