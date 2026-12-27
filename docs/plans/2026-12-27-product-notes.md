# 商品に備考を書いて探せるようにし、処分価格の印を付けられるようにする

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 商品の表に列を 2 つ足し、状態を持つ画面から書く（`docs/DEV_WORKFLOW.md` の Risk Tiers）。復元の code（`mnt/restore.rs`）の動きと依存は変えない。

## Goal

商品に「先の丸いほう」「入口の左の引き出し」のような備考を書き、その字で探せる。値下げして売り切る商品に「処分価格」の印を付けると、メーカーの値上げをまとめて入れても、下げた値段が戻らない。

Goal Invariant:

### 最小完了条件

- 商品の右の面と、登録・内容を直す画面で、備考を書ける。アプリを開き直しても残り、商品の画面でその字を打つと見つかる。
- 「処分価格」を押すと印が付き、続けて新しい売価を打てる。印の付いた商品は、売価の一括変更に出ず、少なくなっても知らせない。
- 直した所の「取り消す」で、前の備考と、前の印に戻る。

### 失敗定義

- 印を付けるか外しただけで、売価・値札の額・レジへ送る額・原価・在庫・棚卸しの額のどれかが動く。
- 印の付いた商品が、値上げの一括変更で上がる。
- 備考を直したつもりで、ほかの欄か、別の商品の備考が替わる。備考を直していない保存で、備考が消える。
- 書けていないのに書けたように見せる。

### 非目的

- まとめて登録と商品 CSV の備考・印（2 本目）、ばらす（3 本目）、知らせる数、値札の「替えた」。
- 消えた商品を入れ直すときに、備考と印も戻すこと。`mnt/restore.rs` の値の形が変わる R4 なので、消えた商品の入れ直しの PR（D-222）が、名前の 3 つの欄と一緒に持つ。足すまでは、備考なし・印なしで戻る。
- 探し方をそろえること（空白を気にしない、どの画面でも品番で見つかる）。並行の計画が持つ。
- 処分の値下げを、棚卸しの評価額に反映すること。値引き率を決めておくこと。
- 裏側の `list_low_stock`。どの画面からも呼ばれていない。画面の「少ない」は `few` 1 つが決める。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

### 1. 分け方

| 本 | 店に届く物 | 先に要る物 |
|---|---|---|
| 1（この packet） | 備考を書いて探せる。処分価格の印を付けられる | 下の「いつ始められるか」 |
| 2 | まとめて登録の表と商品 CSV で、備考と印も一緒に入る。店の初めの投入より前に入れる | 1、まとめて登録の画面、CSV の取り消し（D-230） |
| 3 | 袋をばらして 1 個ずつにできる（REQ-210） | 商品のボタン（D-217）。1 と 2 は待たない |

2 を分けるのは、店の人に見える物（1 商品ずつ書く／まとめて入れる）が違い、2 が触る表と CSV に、まだ main に無い画面が 2 つ在るためだ。

### 2. いつ始められるか

起点は、商品のボタン（D-217）・登録（D-225）・商品 CSV（D-227）・名前の 3 つの欄（D-232）が入った main。ここで使う `write`・`Did`・`askNow`（D-217）と、`faults`・`toNew`・`changed`・`factsOf`（D-225）は、そこに在る。名が替わっていたら、固定の前にこの packet を合わせる。計画の審査は今から始められる。

| 並行の計画・PR | 当たる file | 決めておくこと |
|---|---|---|
| 名前の 3 つの欄（D-232） | `schema_v_base.rs`・`product_repo.rs`・`product_service.rs`・`goods.tsx`・`regist.tsx` | この PR が後 |
| 探し方（2505） | `goods.tsx` の `found`、`shared.ts`、`reprice.tsx` の `cands` | 探す関数は向こうが持つ。この PR は、商品の画面が渡す欄に `note` を足すだけ。後に入る側が合わせる |
| 売価の一括変更（D-231） | `reprice.tsx` の `findHits`・`cands` | 印の商品を出さない条件 `!i.sale` を残す。訳を名でも出すのは、この PR |
| CSV の取り消し（D-230）、部門、棚卸しと仕入れの計画 | `schema_v_base.rs`・`migration.rs` | 起点の番号は、後に入る側が上げる |
| まとめて登録（64 の設計書） | `batch.rs` | この PR は `BatchProduct` を変えない |
| 消えた商品の入れ直し（D-222） | `mnt/restore.rs` | 向こうが後なら、前の値に `note`・`is_clearance` も足す |

### 3. 起きること

決まりは [68](../function-design/68-ui-product-notes.md) の UI-NOTE-D1〜D4、[30](../function-design/30-biz-product-service.md) の BIZ-01-D20、D-248 に書いた。

| 押す物 | 送る物 | 書けた後 |
|---|---|---|
| 「備考を書く」→ 打つ →「この備考にする」 | `update_product`（`note` だけ。空なら null） | 右の面に備考。「✓ 備考　前：なし　取り消す」 |
| 「処分価格」を付ける | `update_product`（`is_clearance: true` だけ） | 「新しい売価」の欄が開く。下の帯「処分価格にしました。売価は500円のままです。」 |
| そこで 350 と打って「売価を変える」 | `update_product`（`selling_price` だけ） | 売価の「取り消す」。値札とレジは、今までの値下げと同じ |
| そこで「やめる」 | 無し | 印だけが残る |
| 「処分価格」を外す | `update_product`（`is_clearance: false` だけ） | 売価は今のまま。欄は開かない |
| 「登録する」・「この内容に直す」 | 今の要求に `note`（直すときは、変えたときだけ） | 今と同じ |

### 4. owner に決めてほしい物

おすすめの形で仮に書いた。絵を見て決めてもらう。

| | 店の場面 | 今の結果（下絵） | 直した後の結果 | おすすめ |
|---|---|---|---|---|
| 1 | 売れ残りを安くしようと「処分価格」を押す | 印だけが付く。値下げは「売価を変える」を押し直す | 印が付き、そのまま新しい売価を打てる。値段を変えないなら「やめる」 | 直した後。押す人は値段を下げたい。仮 |
| 2 | 下げた商品の、メーカーの値上げが来る。売り切りたい商品が残り 1 つになる | 下絵は「一括変更に出さない、知らせない」。owner の答えはまだ無い | 同じ | 下絵のまま。仮。外したい物があれば、その条件だけを消せる |

1 で「印だけ」なら消す所: 68 の UI-NOTE-D2 の 1 つ目と 2 つ目、D-248 の 3、`setSale` の欄を開く所、T1 の 4 と M10。

### 5. file

| file | すること |
|---|---|
| `src-tauri/src/db/schema_v_base.rs`・`migration.rs` の試験 | `products` に `note TEXT` と `is_clearance INTEGER NOT NULL DEFAULT 0 CHECK (is_clearance IN (0, 1))`。`BASE_VERSION` を、実装の直前の main の次の番号に上げ、固定の hash・列の一覧・使った番号の上限を替える |
| `src-tauri/src/db/product_repo.rs` | `Product` に 2 列、`NewProduct` に `note`、`ProductUpdates` に 2 つ。`Product` を読む SELECT の全部（`maker_code` で `rg` して、抜けを見る）と `insert_product`・`update_product` |
| `src-tauri/src/biz/product_service.rs` | 要求の型 2 つ、備考の空白を取る関数 1 つ（登録と直すの両方が呼ぶ）、fingerprint、操作ログの 2 つの key |
| `src-tauri/src/biz/product_service/batch.rs`、`NewProduct`・`Product`・登録の要求を組む試験 | 備考なしで渡す 1 行だけ。`BatchProduct` と、それを組む `drafts.rs`・`csv_rows.rs` は変えない |
| `src/lib/bindings.ts` | 生成し直す |
| `src/ui/data/goods.ts`・`regist.ts` | `toItem`・`factsOf`・`askNow` に備考と印。`askNote`・`askSale`。`toNew`・`changed` に備考 |
| `src/ui/screens/goods.tsx` | `At` に `sale`・`note`。備考と印を `write` で送る。印の後に売価の欄を開く。備考と印のボタン・絞り込み・探す欄の言葉から `on("goodsEdit")`・`on("list")` を外す。備考でだけ見つかったかを見る所に、店内コードも入れる |
| `src/ui/state.ts` | `goodsEdit` を消す。知らせる数のボタンは `on("list")` に替え、出さないまま |
| `src/ui/screens/regist.tsx` | 備考の欄を出す |
| `src/ui/screens/reprice.tsx` | 1 つも出せないときの訳を、名でも出す |
| 下絵（`src/ui/check/mock/` の今の版）と、その検査 | 下の表 |
| `src/ui/check/` の `edit`・`load`・`regist`・`reprice`・`product-patch` の各 `.test.ts`、`sample/back.ts`、`kinds.json` | Test Plan の T1〜T5 |
| 20・30・50・68、master-tables、`biz-task-specs.md`、D-248、`docs/FUNCTION_DESIGN.md`・`docs/backlog.md` | この計画と一緒に書いた |
| `docs/function-design/22-mnt-migration.md`・`90-traceability.md` | 起点の番号。生成し直す |

下絵も直す所。アプリだけを直すと、下絵との比べが違いを出す。

| 操作 | 今の下絵 | 直した後 |
|---|---|---|
| 処分価格を付ける | 印だけ。焦点は「売価を変える」 | 「新しい売価」の欄が開き、焦点が入る |
| 付けた・外したときの文 | 「…を処分価格にしました。」 | 後ろに「売価は500円のままです。」 |
| 備考か印を直した後 | 「取り消す」が出ない | 売価や廃番と同じに出る |
| 一括変更で、処分価格の商品の名を打つ | 「見つかりません。」 | 「…は、処分価格の商品です。」 |

## Acceptance Criteria

- AC1: `cargo test` と `npm test` が exit 0 で、Test Plan の R1〜R4 と T1〜T5 を含む。下絵との比べは違い 0 で、許す違いを増やさない。
- AC2: Test Plan の誤り M1〜M20 を 1 つずつ入れると、受け持つ試験が、確かめの文（`AssertionError`、Rust は panic の文）で落ちる。組み立てられない物と強制終了は数えない。
- AC3: `cargo clippy --all-targets --all-features -- -D warnings`・`cargo run --bin generate_traceability -- --check`・`bash scripts/check-command-drift.sh`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh` が exit 0。
- AC4: `rg -n 'goodsEdit' src/ui` が何も出さない。`git diff --name-only origin/main...HEAD -- package.json package-lock.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/capabilities` が何も出さない。`git diff origin/main...HEAD -- src-tauri/src/mnt/restore.rs` の差は、在っても `#[cfg(test)]` の中だけ。
- AC5: 前の番号の DB を開くと断られ、中は変わらない。`cargo test base_version` が exit 0（今在る `test_migration_req903_db_before_base_version_is_refused_without_writes` を含む）。
- AC6: Ready の前に、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、main の結果に無い誤りの行が無い。`tour.mjs` の道に、40 字の備考の付いた商品の右の面と、備考で見つかった行を足す。
- AC7: owner が L3-1 を見て、結果が `PASS`。

## Design Readiness

- 引用する設計正本: [master-tables](../db-design/master-tables.md) §1、[20](../function-design/20-io-product-repo.md) §2.3、[22](../function-design/22-mnt-migration.md) §3.3、[30](../function-design/30-biz-product-service.md) §4.2・§4.4、[35](../function-design/35-biz-stocktake-service.md) §20.5a、[37](../function-design/37-biz-register-items.md) の SPEC-RITEM-D2・D3、[50](../function-design/50-ui-read.md)、[52](../function-design/52-ui-write.md)、[68](../function-design/68-ui-product-notes.md)、D-201・D-217・D-225・D-231・D-232・D-248。
- 必要な設計成果物: updated in this PR。
- plan にしかない durable な判断の昇格先: 無い。
- 確かめたこと:
  - 下絵 `5c5a97b6` の写しに 3 の表の動きを入れ、happy-dom で 9 つの場面を開いた。見えているボタンを 1 つずつ、開き直しながら押し、279 回で例外 0（repo の外の `press.mjs`）。備考・印・値下げの「取り消す」で、前の値に戻った。
  - 同じ写しで `tsc --noEmit` が出した誤りは 4 つで、どれも、まだ無い `note`・`is_clearance` の型だけ。
  - 売価を書く所は `update_product` と `revise_price_in` の 2 つだけで、`old_tag_price` は売価が変わる時だけ決まる（37 の SPEC-RITEM-D3 と `product_service.rs`）。レジへ送るかは、商品の値を比べて決まり、比べる値に備考と印は入らない（`list_register_products` が読む列）。
- 復元の前の読取り（`salvage_products`）は、商品の行を同じ形で読む。備考が字として読めないほど傷んだ商品は、今の名前や品番と同じに、読めない行として扱われる。
- 確かめていない前提: Rust での変更の大きさ。登録・CSV・名前の欄の実装は、まだ main に無いので、関数の名は計画から引いた。本物の browser での見た目。
- 今の DB からの移し方: 移行は足さず、起点を直す（22 §3.3、D-201）。店に配る版を決めた後にずれ込んだら、`ALTER TABLE` 2 行の移行になる（SQLite 3.46.1 の一時の表で、2 列とも足せ、`is_clearance = 2` は CHECK で断られた。アプリに同梱の版では未実測）。
- 絶対保証の抜け道: D-248 の Guarantee range と、68 の「受け入れる穴」のとおり。
- 判定: ready。owner の答え 2 つは仮で入れてあり、違えば 4 の表の所だけを消す。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| BIZ-01-D20（登録）、REQ-101 | 30 §4.2 | `product_service.rs`・`product_repo.rs` | R1 | 非対象 |
| BIZ-01-D20（直す）、REQ-102、PRODUCT-PATCH-D1、BIZ-01-D7 | 30 §4.4 | 同上 | R2、`product-patch.test.ts` | L3-1 |
| BIZ-01-D20（額を動かさない）、SPEC-RITEM-D2・D3 | 30 §4.4、37 | 変えない | R3 | 非対象 |
| 35 §20.5a（棚卸しの額） | 35 | 変えない | R3 | 非対象 |
| MNT-03-D11・D21・D22、master §1 | 22、master-tables | 起点の列と番号 | R4、今在る起点の試験 | 非対象 |
| UI-READ-D3・D4 | 50 | `toItem`、`goodsEdit` を消す | T2 | 非対象 |
| UI-NOTE-D1、REQ-103 | 68 | `goods.tsx`・`regist.tsx` | T1 の 1・2、T2、T3 | L3-1 |
| UI-NOTE-D2 | 68 | `goods.tsx` | T1 の 3〜5 | L3-1 |
| UI-NOTE-D3、REQ-105 | 68 | `reprice.tsx`・`config.tsx` の `few`（変えない） | T2・T4・T5（今在る `check17.mjs` の「知らせから外れる」）、R3 | 非対象 |
| UI-NOTE-D4、UI-WRITE-D8 | 68、52 | `At`・`write` | T1 の 1・3・5 | 非対象 |
| UI-WRITE-D1・D3・D7 | 52 | `write` をそのまま使う | T1 の 6 | 非対象 |
| UI-REG-D3・D5・D8 | 55（D-225） | `toNew`・`changed`。色違いの行には欄を出さない | T3 | 非対象 |
| D-200 | decision-log | 下絵とアプリを同じに直す | T5 | 非対象 |

除外: 店内コードと番号の決まり（30 §4.3）と在庫の求め直し（D-118）は、2 つの列を見ない。`search_products` の字の検索は変えない。画面は、全部を読んでから自分で探す（UI-READ-D1）。UI-WRITE-D7・D8 と 55 は、起点の main に入る設計で、この branch にはまだ無い。

## Test Plan

R は Rust、T1 は `edit.test.ts`、T2 は `load.test.ts`、T3 は `regist.test.ts`、T4 は `reprice.test.ts`、T5 は下絵との比べ。期待する値は手で書く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| BIZ-01-D20 | 空白だけの備考が残る。備考だけを直した送り直しに、前の結果が返る | integration・negative・retry | R1 `test_create_product_req101_keeps_note`（前後の空白・空白だけ・null、登録した印が 0、同じ鍵で備考だけが違う要求の断り） | M1〜M3 |
| BIZ-01-D20・D7、PRODUCT-PATCH-D1 | 売価だけを直すと備考が消える。直したことがログに残らない | integration | R2 `test_update_product_req102_note_and_clearance`（JSON から読んだ省略・null・値、`get_product` と `search_products` の両方で読み直す、ログの前後、同じ値ではログに key が無い） | M4〜M7 |
| BIZ-01-D20、SPEC-RITEM-D2・D3、35 §20.5a | 印で額が動く | integration | R3 `test_update_product_req102_clearance_moves_no_money`（値札がまだの商品に印を付け、外す。`products` の行は 2 つの列と `updated_at` のほかが同じ。`price_history`・`inventory_movements` の行が増えない。`register_items::next`・`differences` と、`preview_completion` の返事が前と同じ） | M8・M9 |
| MNT-03-D22、master §1 | 前の形の DB をそのまま開く。印に 2 が入る | integration・negative | R4 今在る起点の試験の列の一覧と番号の上限、`is_clearance = 2` の断り | 番号を上げない。CHECK を外す |
| UI-NOTE-D1・D4 | 備考と一緒にほかの欄を送る。空にしても消えない。変えていないのに送る | integration | T1 の 1「備考。変えた備考だけを送り、取り消すと前の字を送る。空は null」、2「変えずに決めると、何も送らない」 | M11〜M13 |
| UI-NOTE-D2 | 印と一緒に売価を送る。もう一度押すまで値下げできない。やめると印が消える | integration | T1 の 3「処分価格。印だけを送り、外すときは false」、4「付けたら売価の欄が開き、打って決めるまで売価は送らない。やめると印だけが残る」、5「取り消した後と、外した後は、売価の欄を開かない」 | M10・M14・M15 |
| UI-WRITE-D3 | 失敗したのに、備考が替わって見えるか、打った字が消える | integration・failure・retry | T1 の 6「備考の保存に失敗したら、字が残り、もう一度保存で同じ物を送る。断られたら欄の下に訳」 | M16 |
| UI-NOTE-D1、UI-READ-D3・D4 | 備考で見つからない。店内コードで見つけた商品に、関係の無い備考が出る | integration | T2「備考の字で見つかり、備考を出す。番号・店内コードで見つかったら出さない」「処分価格だけ・出さない。知らせる数と値札の欄は、まだ出ない」 | M17・M18 |
| UI-REG-D3・D5・D8 | 登録で備考が落ちる。備考だけを直すと名も送る。色違いに前の備考が付く | integration | T3「備考を送り、直すときは変えた備考だけ。色違いには写さない」 | M19 |
| UI-NOTE-D3 | 印の商品が値上げに混ざる。名で探すと「見つかりません」とだけ言う | integration | T4「処分価格は出さず、1 つも出せなければ、番号でも名でも訳を出す」 | M20、`!i.sale` を外す |
| D-200 | 下絵と動きがずれる | integration | T5 | 下絵だけ、かアプリだけを直す |

状態の移り変わり: 初め（備考なし・印なし）は T1 の 1・3、待つ間と失敗ともう一度は T1 の 6 と今在る `edit.test.ts`、書けた後の読み直しは R2 と T1、開き直しは R2（書いた後に `search_products` で読む）と L3-1。

1 つずつ入れる誤り: M1 空白を取らない。M2 空の備考を空の字で書く。M3 fingerprint に備考を入れない。M4 省いた備考を NULL で書く。M5 null の備考を「変えない」と読む。M6 `search_products` の SELECT で、2 つの列を入れ替える。M7 操作ログに印を書かない。M8 印を書くとき `old_tag_price` を NULL にする。M9 印が付いた商品を、レジへ送る額から外す。M10 印の後に売価の欄を開かない。M11 備考と一緒に、画面の売価も送る。M12 空の備考で送らない。M13 変わっていなくても送る。M14 外すときも true を送る。M15 取り消した後も売価の欄を開く。M16 返事の前に、画面の備考を替える。M17 探す字に備考を入れない。M18 備考でだけ見つかったかを見る所から、店内コードを外す。M19 色違いを続けるとき、備考を空にしない。M20 一括変更の訳を、番号のときだけ出す。

今在る試験で、期待を替える物:

| 試験 | 前 → 後 | 理由 |
|---|---|---|
| `load.test.ts` の、探す欄の言葉 | 「名前、色、番号で探す」 → 「名前、色、番号、備考で探す」 | 備考を読む |
| `regist.test.ts` の、置き場の無い欄 | 備考を出さない → 出す。知らせる数・ばらす相手は出さないまま | 列ができる |
| 下絵の検査 `check17.mjs` の、一括変更で「ファスナー 30cm」 | 「見つかりません」 → 「処分価格の商品です」 | UI-NOTE-D3 |
| 起点の hash・列の一覧・番号 | 新しい値 | 起点を直す（MNT-03-D21） |

## L3

開発用の Windows で、合成の DB を使い、`npm run tauri dev` を動かして続ける。DB は Coordinator が、同じ commit の `src-tauri` で `cargo run --bin seed_demo_data -- --db <新しい file>` で作って渡す。店の PC では流さない。Windows で見るのは、日本語の変換を決める Enter が、本物の IME でしか試せないためだ。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 書いて、開き直す | 「商品」で、いちばん上の商品を押し、「備考を書く」を押して「ひだりのたな」と打ち、漢字に変換して Enter で決める | 変換が決まるだけで、まだ保存されない。欄に「左の棚」が残る |
| | 「この備考にする」を押し、続けて「処分価格」を押す | 右の面の題の横に「処分価格」が付き、「新しい売価」の欄にカーソルが在る |
| | 今より 10 円安い額を打って「売価を変える」を押し、アプリを閉じて開き直し、「左の棚」で探す | その商品が 1 つだけ出て、備考と「処分価格」と、下げた売価が残っている |
