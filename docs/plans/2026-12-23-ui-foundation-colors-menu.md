# Plan Packet: 新しい UI の色・書体・窓の大きさ・左のメニュー

## Workflow State

- Risk: R3
- Plan Commit: ddc01e5643f4c4b1600cdd03a6cc650b1df00e2c
- Amendments: none

## Risk

Risk: R3

Reason: 左のメニューの並びを替え、operator が作業を始める入口を変える（`docs/DEV_WORKFLOW.md` Risk Tiers の「operator の業務の流れ」）。色・書体・窓だけなら R2 だが、同じ部品と同じ決まりを触るので 1 本にする。

## Goal

Goal Invariant:

### 最小完了条件

- 左のメニューが新しい並びになり、今ある 24 の入口の全部に、メニューからそのまま行ける。
- 今ある全部の画面が新しい色と書体で出て、文字は 4.5:1、操作の枠は 3:1 以上の比を保つ。押せない状態の部品は WCAG の基準の対象外なので、今の薄さのままにし、この約束に入れない。
- 店の PC（1366×768、Windows の表示倍率 100%）で、アプリの表示サイズが「標準」のとき、開いたときも、いちばん小さくしたときも、窓が画面に収まる。

### 失敗定義

- 24 の入口のどれかに行けない。旧いレジの作業が、切替の前に使えなくなる。
- 在庫切れ・取得の失敗・取り消し済みのような知らせが読めなくなる。
- コントラスト テーマで、現在地・選んだ所・focus のどれかが見分けられない。

### 非目的

- 画面の形、画面と項目の名、確認の窓、toast、表示サイズの仕組み、URL、command、DB の変更。
- 日報の紙の見た目の変更。旧いレジの作業の廃止（切替の後に [ADR](../adr/2026-12-18-square-register.md) の L11 で行う）。
- 新しい画面の枠と部品、山吹の色。使う画面がまだ無いので、使う画面の計画で足す。

## Scope

### 決めること

**メニュー**。3 つの組にし、上から次の順に置く。どの項目も今の `id`・`to`・`search`・`activeMatch`・名のまま動かす。

| 組 | 見出し | 項目 |
|---|---|---|
| `main` | なし | ホーム / 入庫記録 / 商品検索・一覧 / 商品登録 / 一括価格改定 / 日次売上 / 棚卸し / 入出庫履歴 / 取引先管理 / バックアップ・復元 / 在庫少の基準 |
| `other` | ほかの作業 | 在庫照会 / 在庫少一覧 / 月次売上 / 一括インポート / 廃棄・破損 / 詰め替え・切り分け / 操作ログ / 整合性検証 |
| `current-register` | 今のレジの作業 | 売上データ取込み / PLU書出し / レシートの控え / 返品・交換 / 手動販売出庫 |

- 項目の名は、その画面を新しくする PR で、見出し・窓の題・手順書の語と一緒に替える。ここで名だけ替えると、「仕入れ」を押して「入庫記録」が開く。「設定」を押しても、開くのは在庫少の基準だけになる。
- 項目の字は 16px にする（04 原則 1）。見出しの絵は外す。触れたときは下線を出す。面の色が触れたときの色と同じになり、地の色では分からないからだ。
- 在庫照会を在庫少一覧より前に置く。`deriveTitle` は、同じ `to` を持つ項目のうち先頭の題を窓に出すので、逆にすると在庫照会の窓の題が「在庫少一覧」になる。

**現在地と、選んだ所**。どちらも黒の地に白い太字にし、左端の線をやめる。黒の塗りを使うのは、「いまここ」、「いま選んでいる」と、今のままの説明の吹き出し（`tooltip.tsx`）で、強調の段には数えない。CSV の取込みの `Tabs` は今の形のままにする。

- 見た目は `selection-tone.ts` の共有の class に置き、メニュー、`SegmentedControl`、日次・月次の切替、在庫の状態のボタン、入庫の一覧の 3 つのボタン（`DraftList.tsx`）が同じ物を使う。`DraftList.tsx` は `Button` の `outline` に共有の class を足すだけにし、切替の処理は変えない。
- 選んだ所は、マウスで触れたときも黒の地と白い文字のままにする。共有の class に触れたときの色も書き、`Button` の触れたときの色を打ち消す。
- コントラスト テーマでは、触れたときも含めて、地を `Highlight`、文字と絵を `HighlightText` にし、`forced-color-adjust: none` を付ける。付けないと、Chromium が文字の後ろにテーマの背景色の板を塗り、文字が読めなくなる。
- 選んだ所の focus ring は不透明にする。`<Link>` は元の class と `activeProps` の class をつなぐだけなので、同じ property の class が両方にあると、CSS で後に出た方が勝つ。だから、ring の色・枠の色・字の太さは元の class（`SidebarLink.tsx` の `focusRingClass`、`segmentedControlItemClass`）に置かず、選んだ側と選んでいない側に分けて置く。

**色**。`:root` の値を全体で一度に替える。下に無い `--warning*`・`--success*`・`--rank-top*`・`--destructive-soft`・`--destructive-border`・`--destructive-strong` は今の値のままにする。

| token | 値 |
|---|---|
| `--background`・`--popover`・`--control-surface`・`--primary-foreground`・`--destructive-foreground` | `#ffffff` |
| `--foreground` と、`card`・`popover`・`accent`・`secondary` の `-foreground` | `#111111` |
| `--card` | `#f2f6fa` |
| `--muted`・`--accent`・`--secondary`・`--list-head` | `#e6ebf1` |
| `--muted-foreground` | `#4a4a4a` |
| `--border` | `#c3cad2` |
| `--border-strong`（`--input` が参照） | `#767676` |
| `--primary`・`--ring`・`--ongoing`・`--ongoing-border` | `#0067c0` |
| `--ongoing-soft` | `#dbe9f8` |
| `--ongoing-strong` | `#00549d` |
| `--destructive` | `#b3261e` |

00 の色の表は、変える token を 1 行に 1 つずつ、値と組にして書く。DS3 が、行の最初の token と最初の値だけを比べるからだ。

一括インポートの警告文（`ProductImportPreview.tsx`）は `text-warning-strong` に替える。今の `text-warning-emphasis` は、カードの中の行に触れたときの地で 4.5:1 を切る。

**書体**。`--font-sans` の先頭に `"BIZ UDPGothic", "BIZ UDPゴシック"` を置き、今の並びを後ろに残す。同梱も依存の追加もしない。日報の紙は、字の幅が変わると枚数が変わりうる。だから、今の書体の並びを紙の側で名指しして、変えない。

**窓**。最小を 1024×680 にし、`preventOverflow` を `true` にする。開くときの 1280×800 は変えない。画面に入らなければ、Tauri が作業領域に合わせて縮める。幅の最小は、1280 が要る画面ができる PR で上げる。

### 変える file

- 色と書体: `src/styles/globals.css`・`globals.test.ts`、`src/features/daily-sales/components/DailyReportSheet.tsx` と test、`eslint.config.js`（2 か所の色の禁止に `stone` を足す）。
- `stone` の直書きを token に替える 8 file（`rg -l '\bstone-[0-9]' src -g '*.ts' -g '*.tsx' -g '!*.test.*'` で 8 行、2026-12-23）: `src/components/ui/` の `selection-tone.ts`・`progress.tsx`、`src/components/layout/` の `SidebarHeader.tsx`・`SidebarLink.tsx`、`src/components/patterns/EmptyState.tsx`、`src/features/` の `stock-inquiry/components/StockStatusBadge.tsx`・`daily-sales/components/ProductTable.tsx`・`return-exchange/ReturnExchangePage.tsx`。
- 選んだ所: `src/components/ui/segmented-control.tsx` と test、`src/features/receiving/DraftList.tsx` と `ReceivingPage.test.tsx`、`src/components/sales/TabsHeader.test.tsx`。`TabsHeader.tsx` と `stock-inquiry/components/StatusChips.tsx` は、共有の class を通して変わる。
- 警告文: `src/features/products/import/ProductImportPreview.tsx` と test。
- メニュー: `src/config/navigation.ts`・`navigation.test.ts`、`src/components/layout/` の `Sidebar.tsx`・`SidebarArea.tsx`・`Sidebar.test.tsx`・`SidebarLink.test.tsx`・`RootLayout.test.tsx`、`src/features/stock-transfer/StockTransferNavigation.test.tsx`、`src/features/integrity-check/IntegrityCheckPage.test.tsx`（見出しの名を引く comment だけ）。
- 色の class を固定した test と、旧い比を書いた comment: `src/features/stock-inquiry/components/ProductListTable.test.tsx`・`ProductListTable.tsx`。
- 窓: `src-tauri/tauri.conf.json`、`src-tauri/tests/bundle_identity_test.rs`。
- 色・書体・選んだ所の正本: `docs/design-system/` の `README.md`（「移行中の作り方」）・`00-foundations.md`・`01-decision-rules.md`（DSR-01・21・22）・`02-component-catalog.md`・`03-philosophy.md`（消す backlog の項目を引く行と、旧い色の値）・`04-backbone.md`、`docs/UI_TECH_STACK.md`（§5.4 の focus ring を含む）、`docs/quality/review-checklist.md`（DSR-21 の行）、`docs/function-design/` の 53・56・57・58 の `stone` の記述と、56 の紙の書体。
- メニューの正本: `docs/function-design/52-ui-shared-layout.md`（§52.1・52.3・52.4・52.6）、`docs/SCREEN_DESIGN.md`（§2・§6 と、置き場をエリアの名で書いた行）、`docs/architecture/ui-task-specs.md`、`docs/diagrams/current-system.md`、`docs/function-design/` の 50（UI-01a-D14）・53・60・61・62・64・65（`/settings/logs` の置き場の 1 行）・67・74・77・78・79・80 の置き場の記述。AC11 の検索に当たらない行もあるので、次は名指しで直す: `docs/SCREEN_DESIGN.md` の取引先管理への遷移の行、UI-16 の行と、「操作ログはシステム管理画面に置き」の行（置き場だけを替え、業務記録の代替にしない決まりは残す）、74 §74.1 の主動線と §74.15 の L3-1、77 の navigation の行、78 の SPEC-SUP-D9 とサイドバーからの到達を書いた 2 行、79 の UI-16-D1 の 3 行。画面の仕事の分類（78 の「システム管理画面」、74 の種類の表）は変えない。
- 窓の正本: 00 と `docs/SCREEN_DESIGN.md` と `docs/UI_TECH_STACK.md` の窓の大きさ、`docs/function-design/75-ui-integrity-check.md` §75.10。
- 決定と backlog: `docs/decision-log.md` に新しい決定を 1 つ足し、D-091・D-094・D-138 に一部を置き換えた印を付ける。`docs/backlog.md` から、済んだ「最小ウィンドウ」と「空状態の説明文の色」を外す。「runtime lane B（書体）」と「card の面色を白へ寄せる」は、L3-2 で確かめる分だけを閉じ、残り（書体は店主が通常の距離で読み分けられるか、card は触れたときの見え方）を関門 20 で確かめる項目に書き直す。
- 生成物: `docs/function-design/90-traceability.md` は、drift が出たときだけ作り直す。
- 照合だけ: `RootLayout.tsx`、`src/features/home/components/ActionButton.tsx`（項目を `id` で引く）、`src/lib/app-router.ts`、`WindowCloseDialog.tsx`。

## Acceptance Criteria

- AC1: 24 の項目（`rg -c 'id: "ui-' src/config/navigation.ts` で 24、2026-12-23）の `id`・`to`・`search`・`activeMatch`・`label`・`title` が変更の前と同じで、組と順が上の表と同じ。
- AC2: `Sidebar` は、見出しの無い 11 項目、「ほかの作業」、「今のレジの作業」、表示サイズの順に描く。見出しはこの 2 つだけで、機種の名を含まない。
- AC3: 現在地は黒の地と白い太字と `aria-current="page"` で示し、左端の線が無い。`activeMatch` を持つ項目と持たない項目で、class の集合の全部が同じ。日次・月次の切替と `SegmentedControl` の選んだ側も、同じように一致する。
- AC4: `/stock?status=low_stock` では在庫少一覧だけが、`/stock` では在庫照会だけが現在地になる（UI-12-D1 を変えない）。`/stock` の窓の題は「在庫管理システム - 在庫照会」のまま。
- AC5: `globals.css` の値から計算した比が、次を満たす。00 に同じ組を書く。「50% の `--muted`」のような透過は、試験の中で下の地と混ぜてから比べる。
  - `globals.test.ts` が 4.5:1 以上を求める組（文字）:
    - `--foreground`・`--muted-foreground`・`--primary`・`--destructive`・`--destructive-strong`・`--warning-strong`・`--success-strong` を、`--background`・`--card`・`--muted`・`--ongoing-soft` と、`--card` に 50% の `--muted` を重ねた地（カードの中の触れた行）の上に置いた組。
    - `--warning-emphasis` を、`--background`・`--card` と、`--background` に 50% の `--muted` を重ねた地の上に置いた組。
    - `--ongoing-strong` と `--ongoing-soft`、注意・完了・危険の `-strong` と自分の `-soft`（注意と危険は 90% の `-strong` でも）、`--success` と `--success-soft`、`--rank-top-badge-text` と `--rank-top-badge-bg`、`--popover-foreground` と `--popover`。
    - 60% の `--foreground` を、`--background`・`--muted` の上に置いた組（選んでいない切替とタブ）。
    - `--primary-foreground` を `--primary`・90% の `--primary`・`--warning-emphasis` の上に、`--destructive-foreground` を `--destructive`・90% の `--destructive` の上に、`--background` を `--foreground` の上に置いた組。
  - `globals.test.ts` が 3:1 以上を求める組（枠と印）:
    - `--border-strong`・`--ring`・`--ongoing` を、`--background`・`--card`・`--muted`・`--ongoing-soft` の上に置いた組。
    - `--ring` と `--foreground`、`--ongoing-border` と `--ongoing-soft`。
    - 印の `--success` を `--background`・`--card`・カードの中の触れた行の上に、`--success-emphasis` を `--card` の上に、`--warning` を `--warning-soft` の上に置いた組。
- AC6: `npm run lint` が、今の色の禁止が見る範囲（features・patterns・ui・layout の test 以外）で `stone` の直書きを error にし、違反は 0 件。上の `rg -l` も 0 行になる。
- AC7: `bash scripts/doc-consistency-check.sh` が ERROR 0。上の色の表の token は、どれも DS3 が 00 と `globals.css` を比べる対象に入る。
- AC8: 窓の最小が 1024×680、`preventOverflow` が `true`。
- AC9: `DailyReportSheet` の紙は、今の書体の並びを自分で名指しし、`--font-sans` の変更で変わらない。
- AC10: Frontend と Rust の gate（`docs/DEV_WORKFLOW.md` Verification Gates）が通る。直してよい既存の test は、色・枠・字の太さ・focus ring の class と値、メニューの組と順を固定したものだけ。文言・role・遷移の test は直さない。
- AC11: 旧い 4 エリアを置き場として書いた文が残らない。`git grep` と、`navigation.ts` との照らし合わせで確かめる。
  - `git grep -nE '毎日の業務|[4４] ?エリア|(入出庫|商品管理|システム管理)の?エリア' -- docs/SCREEN_DESIGN.md docs/architecture docs/diagrams docs/design-system docs/function-design src ':!docs/design-system/reference'` の一致が、更新履歴の行だけになる。
  - 52 §52.4 の `NavArea` の型と表、`docs/diagrams/current-system.md` の画面の所属の矢印が、`src/config/navigation.ts` の 3 つの組と 24 の項目に一致する。図には今、レシートの控えと詰め替え・切り分けの矢印が無いので足す。
- AC12: 入庫の一覧の 3 つのボタンは、`aria-pressed` が `true` の 1 つだけが共有の class の見た目になる。選んだボタンの class に、`outline` の触れたときの色（`hover:bg-accent`・`hover:text-accent-foreground`）が残らない。

## Design Readiness

**前提**: D-196 は main に入り、この branch も取り込んである。関門 20 の順と「刷新に束ねる項目」の扱いは、その文に従う。

**正本に書く順**: 計画を固定した後に、正本と code を同じ PR で直す。DS3 は 00 と `globals.css` の片方だけの変更を ERROR にするので、色はこの 2 つを同じ commit に入れる。上の「決めること」は 00・52・decision-log へ移し、この packet だけに残さない。

**下絵から値を替えた所**: 下絵のボタンの枠 `#aeb8c3` は、白の上で 3:1 に届かない。下絵が入力欄と区切りに使う `#767676` を、操作の枠の全部に使う。`--border` は、下絵の最後の値 `#d8dfe7` でなく、その前の濃い `#c3cad2` にする。構造の線を一段濃くする決まり（DSR-22）を保つためだ。`--list-head` は下絵の `#e9eff5` でなく `--muted` と同じにし、`--ongoing-border` は `--primary` と同じにして、近い色を増やさない。残りは下絵 45 の値だ。

**色を全体で替える理由**: 新しい画面だけに別の色を当てると、`body` の直下に出る Dialog・Select・toast が旧い色で残る。旧い画面だけが使う token も、その画面が残る間は消さない。

**書体を決める理由**: D-091 (4) は、店の PC での見比べで決めるとしていた。D-196 で方向が固まった下絵はこの書体で描いてあり、店の PC にも入っている（[project-memory](../project-memory.md) の「機器と環境」）。読めるかどうかは L3 で見る。最後の色合いと店主の確かめはまだ決まっていない（TD-1672）ので、関門 20 の全体の調整に残す。そのとき替えるのは値だけで済む。

導入は切替の後のため（[Plans](../Plans.md)）、旧いレジの入口を最後にまとめる。

**外す今の決まり**（D-196 により、理由と一緒に書く。owner の言葉から取った分と、この計画が広げた分を分ける）:

| 決まり | どう外すか | owner の言葉 | この計画が広げた分 |
|---|---|---|---|
| 00 の暖かい灰色の 4 つの根拠、`SCREEN_DESIGN.md` §6 の暖色 | 青みの灰にする | 下絵の右の面の、黄ばんだような色をやめる（TD-1712） | ほかの面と線も同じ系統にそろえる |
| D-094 の操作・進行中・muted の値 | 上の表の値にする。色の役割と段の考え方は残す | 色の決まりは組み直してよい（TD-1662）。白黒を基本に、青は「いま扱っている所」で一旦進める（TD-1672、暫定） | 操作の色も同じ青にする。1 つずつの値 |
| DSR-21、00 と 04 の「現在地は細いバー」「選んだ所は stone」 | どちらも黒の塗りにする | カードの左端に色を付ける飾りは避けたい（TD-1662） | メニューの左端の線もやめ、下絵の黒の塗りにする。現在地と選んだ所は置き場所で見分ける |
| 52 と `SCREEN_DESIGN.md` の 4 エリア | 3 つの組にする | 左のメニューは、どんな機能があるか見て分かるように残す（TD-1382） | 3 つの分け方と順 |
| D-138 のメニューの置き場と項目の名（未実装） | 置き場は上の表、名は画面の計画で決める。2 つの画面を 1 つにする決定は変えない | なし | 全部 |
| 04 原則 11 と DSR-22 の、表示倍率 125%・150% と、実際の使い手での確認 | この PR では行わず、関門 20 へ送る。決まりは残す | なし | 店の PC は 100% で、画面の形もこれから替わるので、形が決まってから 1 回で見る。1366×768 では、125% 以上にすると最小の窓も画面に収まらない（計算） |

一覧の現在行の左端の線（DSR-22、04 原則 10）は、旧い画面が使っているので色だけ替える。形は画面ごとの計画で替える。

**刷新の項目の振り分け**（backlog「デザインの刷新（v1.0 の前）」）:

- 入れる: 書体と card の面色（L3-2 で確かめる分まで。残りは関門 20）、「見た目・UX」の節の最小ウィンドウと空状態の文の色。
- 外して画面の計画へ送る: 棚卸し画面 D1、商品と在庫の統合、日計（Z001）の表、日報の取込みの所感 4 点、L3 のまとめ回の所感、「見た目・UX」の節の残り。どれも 1 つの画面の形か文の話で、色とメニューでは解けない。
- 外して関門 20 へ送る: ボタンの高さ。画面の形が決まらないと比べられない。

**受入への影響**: 名を替えないので、受入台本・日報の受入の手順書・初期投入の手順書は変えない。この 3 つは旧い 4 エリアの名を使っていない（`git grep -nE '毎日の業務|[4４] ?エリア'` を 3 つに当てて 0 件、2026-12-23）。

**窓の大きさの根拠**: 1366×768 の画面からタスクバー 48 と題の帯 31 を引くと、中身の高さは 689 になる（計算。店の PC では未実測）。今の最小 720 はこれを超える。Tauri の設定の最小は、枠と題を含まない大きさとして扱われる（`tao` 0.35.3 の `WM_GETMINMAXINFO`）。`preventOverflow` は作業領域と比べて縮める（`tauri-runtime-wry` 2.11.3）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-12（並びと到達） | 52 §52.3・52.4 | `navigation.ts`、`Sidebar.tsx`、`SidebarArea.tsx` | `navigation.test.ts`、`Sidebar.test.tsx`、`StockTransferNavigation.test.tsx` | L3-1 |
| UI-12（窓の題） | 52 §52.5（変えない） | `navigation.ts` の順 | `RootLayout.test.tsx` | 非対象 |
| UI-12-D1 | 52 §52.6 | `SidebarLink.tsx` | `SidebarLink.test.tsx` | L3-1 |
| DSR-21 | 01 DSR-21、02 ⑤、UI_TECH_STACK §5.4 | `selection-tone.ts`、`SidebarLink.tsx`、`segmented-control.tsx`、`DraftList.tsx` | `SidebarLink.test.tsx`、`segmented-control.test.tsx`、`TabsHeader.test.tsx`、`ReceivingPage.test.tsx` | L3-1・L3-4 |
| DSR-08・DSR-22（比） | 00 カラーパレット | `globals.css`、`ProductImportPreview.tsx` | `globals.test.ts`、`ProductImportPreview.test.tsx`、DS3 | L3-2 |
| DSR-08（直書きの禁止） | 01 DSR-08 | `eslint.config.js`、8 file | `npm run lint` | 非対象 |
| 書体 | 00 書体、56 UI-09a-D18（紙の書体を書き足す） | `globals.css`、`DailyReportSheet.tsx` | `globals.test.ts`、`DailyReportSheet.test.tsx` | L3-2 |
| 窓の大きさ | 00「デスクトップアプリ前提の UI 設計制約」 | `tauri.conf.json` | `bundle_identity_test.rs` | L3-3 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| UI-12 | 入口が消える、行き先が変わる | Vitest | `navigation.test.ts`「UI-12: 24 の入口が同じ id・行き先・名で残る」。期待値は変更の前の版から手で写す | 1 項目を外す、`to`・`search`・`activeMatch`・`title` のどれかを変える |
| UI-12 | 組と順が違う | Vitest | 同「UI-12: 3 つの組と順が 52 §52.4 と同じ」 | 2 項目を入れ替える、旧いレジの作業を別の組に入れる |
| UI-12 | 見出しが欠ける・余る | Vitest | `SidebarLink.test.tsx`「UI-12: 見出しはほかの作業と今のレジの作業だけ」（実物の `SidebarArea` を描く） | `main` に見出しを出す |
| UI-12 | 窓の題が別の画面の名になる | Vitest | `RootLayout.test.tsx`「UI-12: /stock の題は在庫照会」 | 在庫少一覧を在庫照会より前に置く |
| UI-12-D1 | 2 つが同時に現在地になる | Vitest（状態の遷移） | 今の `SidebarLink.test.tsx` の UI-12-D1 の組を、項目の組の名だけ直して使う | `activeMatch` を外す |
| DSR-21 | 現在地が分からない、2 つの描き方で見た目が割れる | Vitest | 同「DSR-21: 現在地は黒の地で、左端の線を持たない」と、今の経路 parity (c)。(c) は枠だけでなく、class の集合の全部を比べる | 地か `aria-current` を外す、線を戻す、片方だけ文字の色か ring を変える |
| DSR-21 | 日次・月次の切替だけ、選んだ所の見た目や ring が割れる | Vitest | `TabsHeader.test.tsx`「DSR-21: 選んだ側の class は SegmentedControl と同じ」。どちらの側にも `focus-visible:ring-2` があることも見る | `segmentedControlItemClass` に薄い ring・透明の枠・字の太さのどれかを戻す、`focus-visible:ring-2` を外す |
| DSR-21 | 入庫の一覧で、選んだボタンと触れたボタンが同じ見た目になる | Vitest（状態の遷移） | `ReceivingPage.test.tsx`「DSR-21: 入庫の一覧は選んだボタンだけが黒の地になる」。押し替えて前のボタンが戻ることと、描いたボタンの class に `outline` の触れたときの色が残らないことも見る | 選んだ所の共有の class を外し、`secondary` と `outline` の切替に戻す。共有の class から触れたときの色を外す |
| DSR-21 | コントラスト テーマで、選んだ所が消えるか文字が読めなくなる | Vitest | `segmented-control.test.tsx`「DSR-21: 選んだ所は触れたときも forced-colors でも同じ色」。`selection-tone.ts` の 2 つの定数（在庫の状態のボタン用と、ほかの物用）で、`forced-color-adjust-none` と、ふだんと触れたときの地・文字を見る | どれかの class を外す |
| DSR-22 | 比が足りない色に替わる | Vitest | `globals.test.ts`「DSR-22: 文字は 4.5:1、操作の枠は 3:1 以上」。AC5 の組を `:root` の値から計算する | `--border-strong` を `#aeb8c3` にする |
| DSR-22 | 触れた行の上の警告文が 4.5:1 を切る | Vitest | `ProductImportPreview.test.tsx`「DSR-22: 警告文は warning-strong で出す」 | `text-warning-emphasis` に戻す |
| DSR-08 | 文書と実物の色が違う | CLI | `doc-consistency-check.sh` の DS3 | 片方の値だけ変える（`--popover-foreground` でも試す） |
| DSR-08 | 直書きが戻る | CLI（negative） | `npm run lint` | `EmptyState.tsx` に `text-stone-500` を戻す |
| forced-colors | focus が消える | Vitest | 今の `globals.test.ts` の SC13 | 規則を消す |
| UI-09a-D18 | 紙の書体が変わる | Vitest | `DailyReportSheet.test.tsx`「UI-09a-D18: 紙は書体を名指しする」 | 紙の書体の指定を外す |
| 窓の大きさ | 店の PC の画面からはみ出す | Rust | `bundle_identity_test.rs` の `window_fits_store_pc` | 最小の高さを 720 に戻す、`preventOverflow` を外す |

mutation の注入は、入口を 1 つ外す、在庫少一覧を先に置く、`--border-strong` を `#aeb8c3` にする、`forced-color-adjust-none` を外す、`focus-visible:ring-ring/50` を `focusRingClass` に戻す、共有の class から触れたときの色を外す、の 6 つで行い、それぞれ red になることを見てから戻す。

## L3

Windows の配布版で見る。画面は 1366×768、Windows の表示倍率は 100% にする。左下の「表示サイズ」は「標準」にしておく。

合成の商品を 3 つ入れた DB を渡す。

- 「L3見本 刺しゅう糸 25番 とても長い名前の赤 8m」: 番号 `4900000000016`、売価 123,456円。1個だけあった在庫を、その日の手動販売で 0 にしてある。
- 「L3見本 少ない糸」: 在庫 1個。「在庫少の基準」の一般商品は 3個にしておく。
- 「L3見本 足りる糸」: 在庫 10個。

表が横に長いときは、表の下のスクロールバーで送って見てよい。

- L3-1 左のメニュー。アプリを開いた直後に、上の 11 項目（ホームから在庫少の基準まで）が、メニューを動かさなくても全部見える。24 の項目を上から順に押すと、押した項目だけが黒い地に白い字になり、画面の見出しが押した名になる。ただし、次の 3 つは見出しが違ってよい。
  - 一括インポートは「商品一括インポート」。
  - 整合性検証は「在庫整合性検証」。
  - 在庫少一覧は「在庫照会」で、「在庫少」のボタンが選ばれている。
- L3-2 色と書体。
  - ホームの入口の囲みが、まわりの地と見分けられる。
  - 商品検索・一覧と一括価格改定で「L3見本」を探し、日次売上で、手動販売をした日を開く。長い名前と売価が、欠けも重なりもせずに読める。売価は、商品検索・一覧では `￥123,456`、一括価格改定と日次売上では `¥123,456` と出る。一括価格改定では、番号 `4900000000016` の 13桁も全部読める。
  - 在庫照会の「すべて」で「L3見本」を探す。刺しゅう糸の「在庫切れ」と、足りる糸の「在庫あり」の印が読める。次に「在庫少」を押す。少ない糸の「在庫少」の印が読める。
- L3-3 窓。アプリを開いたとき、題の帯と下の端が画面の中にある。窓の端をつかんでいちばん小さくしても、下の端がタスクバーに隠れない。次に「表示サイズ」を「特大」にしてアプリを閉じ、開き直す。大きい字のまま開き、左下の「表示サイズ」で「標準」に戻せる。
- L3-4 選んだ所。はじめにふだんの表示で、次にコントラスト テーマで、同じことを見る。コントラスト テーマは、Windows の「設定 → アクセシビリティ → コントラスト テーマ」で 1 つ選んで適用し、見終わったら「なし」に戻して適用する。
  - 見る場所は、月次売上の「日次」「月次」、月次売上の「商品別ランキング」「部門別構成比」、入庫記録の「入力中の入庫」「確定結果を見る」「削除した下書き」の 3 か所。「日次」を押すと日次売上に移る。
  - マウス: ボタンに順に重ね、別のボタンを押してから、もう一度重ねる。選んでいるボタンだけがいつも黒い地に白い字（コントラスト テーマでは、ほかと違う色の地）で、重ねても変わらず、文字が読める。押した後のボタンのまわりに、濃い枠が残らない。
  - Tab キー: 月次売上の 2 か所で、選んでいる側と選んでいない側に順に移る。どちらに移っても、そのボタンのまわりに枠が出て、いまいる所が分かる。ふだんの表示では、選んでいない側の枠は薄くてよい。
  - コントラスト テーマでは、左のメニューと、在庫照会の「すべて」「在庫切れ」「在庫少」も見る。選んでいる所だけが違う色の地で、重ねても文字が読める。左のメニューと入庫記録の 3 つのボタンは Tab キーで移る。在庫照会は Tab キーで「すべて」に入り、右矢印キーで「在庫切れ」「在庫少」へ移る。どこでも、いまいる所に枠が出る。
