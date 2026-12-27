# 商品に備考を書いて探せるようにし、処分価格の印を付けられるようにする

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 商品の表に列を 2 つ足し、状態を持つ画面から書く（`docs/DEV_WORKFLOW.md` の Risk Tiers）。復元の code（`mnt/restore.rs`）の動きと依存は変えない。

## Goal

商品に「先の丸いほう」「入口の左の引き出し」のような備考を書き、その字で探せる。値下げして売り切る商品に「処分価格」の印を付けると、メーカーで絞って全部を選ぶ値上げに、混ざらなくなる。

Goal Invariant:

### 最小完了条件

- 商品の右の面と、登録・内容を直す画面で、備考を書ける。アプリを開き直しても残り、商品の画面でその字を打つと見つかる。
- 「処分価格」を押すと印が付き、続けて新しい売価を打てる。少なくなっても知らせない。
- 40 色の毛糸を 2 回値下げする日に、印も売価も、色の数だけ押さなくてよい。
- 直した所の「取り消す」で、前の備考と、前の印に戻る。印に続けて売価を決めたら、両方が 1 回で戻る。

### 失敗定義

- 印を付けるか外しただけで、売価・値札の額・レジへ送る額・原価・在庫・棚卸しの額のどれかが動く。
- 印の付いた商品が、「全部選ぶ」で値上げに入るか、「処分価格」と見せないまま上がる。
- 備考にだけ当たった商品が、名で合う商品の代わりに選ばれる。
- 備考を直したつもりで、ほかの欄か、別の商品の備考が替わる。備考を直していない保存で、備考が消える。
- 書けていないのに書けたように見せる。

### 非目的

- まとめて登録と商品 CSV の備考・印（2 本目）、ばらす（3 本目）、知らせる数、値札の「替えた」。
- 復元で消えた商品を入れ直すときに、備考と印も戻すこと。`mnt/restore.rs` の値の形が変わる R4 なので、名前の 3 つの欄を戻す小さい PR（D-232 の「1 の残り」）にまとめる。この PR の後、店が使い始めるより前に出す。
- 探し方をそろえること（D-247）。
- 処分の値下げを、棚卸しの評価額に反映すること。値引き率を決めておくこと。
- 裏側の `list_low_stock`。どの画面からも呼ばれていない。画面の「少ない」は `few` 1 つが決める。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

### 1. 分け方

| 本 | 店に届く物 | 先に要る物 |
|---|---|---|
| 1（この packet） | 備考を書いて探せる。処分価格の印を付けられる | 下の「いつ始められるか」 |
| 2 | まとめて登録の表と商品 CSV で、備考と印も一緒に入る（無くてもよい列 2 つ）。CSV の「まとめて変える」の対象から処分価格の商品を外し、1 行ずつの変更は残す。店の初めの投入より前に入れる | 1、まとめて登録の画面、CSV の取り消し（D-230） |
| 3 | 袋をばらして 1 個ずつにできる（REQ-210） | 商品のボタン（D-217）。1 と 2 は待たない |

2 を分けるのは、店の人に見える物（1 商品ずつ書く／まとめて入れる）が違い、2 が触る表と CSV に、まだ main に無い画面が 2 つ在るためだ。

### 2. いつ始められるか

起点は、商品のボタン（D-217）・登録（D-225）・商品 CSV（D-227）・売価の一括変更（D-231）・名前の 3 つの欄（D-232）・探し方（D-247）が入った main。使う物の名か形が替わっていたら、固定の前にこの packet を合わせる。

- D-217・D-223: `write`・`Did`・`askNow`・`send`。`write` が失敗の訳を出す欄に、備考の欄も数える。
- D-225: `faults`・`toNew`・`changed`・`factsOf`。
- D-231: `split`・`cands`、1 行の状態の列、確認の窓の「お知らせ」（`why`）、`reprice.test.ts`。
- D-247: 探す関数。備考を渡せて、合い方を 3 つに分けて返す形（50 の UI-READ-D7 の 4）。計画はまだ commit されていないので、固定の前に照らす。違う形なら、T2 と M17・M18 を合わせる。

ほかの並行の計画とは、起点の番号だけが当たる。後に入る側が上げる。

起点の main にだけ在る文書は、実装の初めの commit で直す。

| 文書 | 直す所 |
|---|---|
| 59 の UI-PRICE-D1 | まとめる条件に、処分価格の印が同じことを足す。一覧から選ぶ窓に出さないことと、「処分価格」と出す所を、D-248 の 2 から引く |
| 55 の UI-REG-D1・D4 | 置き場の無い欄から備考を外す。写さない欄に備考を足す |
| `docs/backlog.md` の「商品に足す列」 | 「1 の残り」に `note`・`is_clearance` を足し、先に要る物にこの PR を足す。順 2 は、上の 1 の表の 2 本目に書き換える。「つなぐ PR で守ること」の「書いた値で比べて「取り消す」を出す」から、備考と処分価格を外す |

### 3. 起きること

決まりは [50](../function-design/50-ui-read.md) の UI-READ-D7 の 4、[52](../function-design/52-ui-write.md) の UI-WRITE-D12、[30](../function-design/30-biz-product-service.md) の BIZ-01-D20、[D-248](../decision-log.md) に書いた。

| 押す物 | 送る物 | 書けた後 |
|---|---|---|
| 「備考を書く」→ 打つ →「この備考にする」 | `update_product`（`note` だけ。空なら null） | 右の面に備考。「✓ 備考　前：なし　取り消す」 |
| 「処分価格」を付ける | `update_product`（`is_clearance: true` だけ） | 「新しい売価」の欄が開く。下の帯「処分価格にしました。売価は500円のままです。」 |
| そこで 350 と打って「売価を変える」 | `update_product`（`selling_price` だけ） | 「取り消す」を押すと、`update_product`（前の `selling_price` と `is_clearance: false`）を 1 回。値札とレジは、今までの値下げと同じ |
| 印の後の「仲間の40商品も処分価格に」 | 印の無い色違いへ、`update_product`（`is_clearance: true` だけ）を順に | 欄が閉じ、「並太毛糸の40商品を処分価格にしました。売価は変わっていません。」 |
| そこで「やめる」 | 無し | 印だけが残る |
| 「処分価格」を外す | `update_product`（`is_clearance: false` だけ） | 売価は今のまま。欄は開かない |
| 「登録する」・「この内容に直す」 | 今の要求に `note`（直すときは、変えたときだけ） | 今と同じ |

### 4. owner に決めてほしい物

おすすめの形で仮に書いた。絵を見て決めてもらう。

| | 店の場面 | 今の計画の形 | 直した後の結果 | おすすめ |
|---|---|---|---|---|
| 1 | 40 色の毛糸を、500円から 350円、別の日に 250円へ下げる。その後、同じメーカーの値上げが来る | 処分価格の商品は、売価の一括変更のどこからも外す。1 日目は 85 回押し、3 回打つ。2 日目は 121 回押し、41 回打つ。値上げの日は 6 回押し、2 回打つ | 外すのは「一覧から選ぶ」窓だけ。番号か名で探せば入れられ、「処分価格」と出る。1 日目は 7 回押し、3 回打つ。2 日目は 5 回押し、2 回打つ。値上げの日は 6 回押し、2 回打つ | 直した後。値上げの日は同じ手数で、毛糸は 250円のまま。代わりに、自分で名を打って入れれば値上げもできる。仮 |
| 2 | 売れ残り 1 商品を安くしようと「処分価格」を押す | 下絵は印だけが付く。値下げは「売価を変える」を押し直す | 印が付き、そのまま新しい売価を打てる。値段を変えないなら「やめる」。押し間違えたら、1 回の「取り消す」で売価と印の両方が戻る | 直した後。押す人は値段を下げたい。仮 |
| 3 | 処分価格の商品が、残り 1 つになる | 「少ない」と知らせない | 同じ | このまま。売り切りたい商品なので、減るのは望みどおり。仮 |

数は、下絵の写しに 40 色を足し、happy-dom で操作を流して数えた（repo の外の `work/2524` で `node count.mjs`。Enter も 1 回、欄に字を入れるのを 1 回と数える）。今の計画の 1 日目は、先に一括変更で値下げしてから印を付ける、いちばん少ない道。

違うほうを選んだときに直す所。1 は、Goal の 40 色の項、D-248 の 2 の 1 つ目、`cands`、T4 と M20〜M22。2 は、52 の UI-WRITE-D12 の 2 つ目の項、D-248 の 3 の前半、`setSale` の欄を開く所、T1 の 4・5、M10・M15・M23・M24。3 は、D-248 の 2 の 2 つ目、`few`。

### 5. file

| file | すること |
|---|---|
| `src-tauri/src/db/schema_v_base.rs`・`migration.rs` の試験 | `products` に `note TEXT` と `is_clearance INTEGER NOT NULL DEFAULT 0 CHECK (is_clearance IN (0, 1))`。`BASE_VERSION` を、実装の直前の main の次の番号に上げ、固定の hash・列の一覧・使った番号の上限を替える |
| `src-tauri/src/db/product_repo.rs` | `Product` に 2 列、`NewProduct` に `note`、`ProductUpdates` に 2 つ。`Product` を読む SELECT の全部（`maker_code` で `rg` して、抜けを見る）と `insert_product`・`update_product` |
| `src-tauri/src/biz/product_service.rs` | 要求の型 2 つ、備考の空白を取る関数 1 つ（登録と直すの両方が呼ぶ）、fingerprint、操作ログの 2 つの key |
| `src-tauri/src/biz/product_service/batch.rs`、`NewProduct`・`Product`・登録の要求を組む試験 | 備考なしで渡す 1 行だけ。`BatchProduct` と、それを組む `drafts.rs`・`csv_rows.rs` は変えない |
| `src/lib/bindings.ts` | 生成し直す |
| `src/ui/data/goods.ts`・`regist.ts` | `toItem`・`factsOf`・`askNow` に備考と印。`askNote`・`askSale`。`toNew`・`changed` に備考 |
| `src/ui/screens/goods.tsx` | `At` に `sale`・`note`。備考と印を `write` で送る。印の後に売価の欄を開き、「仲間の○商品も処分価格に」を出す。`Did` は値で比べる。`found`・`aim`・`lookUp`・`NoteHit` と、商品名をまとめる所が、探す関数の 1 つの返りを見る。備考と印のボタン・絞り込み・探す欄の言葉から `on("goodsEdit")`・`on("list")` を外す |
| `src/ui/state.ts` | `goodsEdit` を消す。知らせる数のボタンは `on("list")` に替え、出さないまま |
| `src/ui/screens/regist.tsx` | 備考の欄を出す |
| `src/ui/screens/reprice.tsx` | 今の `!i.sale` を、一覧から選ぶ窓だけに移す。まとめる鍵に印。候補・状態の列・確認の窓の `why` に「処分価格」 |
| 下絵（`src/ui/check/mock/` の今の版）と、その検査 | 下の表 |
| `src/ui/check/` の `edit`・`load`・`regist`・`reprice`・`product-patch` の各 `.test.ts`、`sample/back.ts`、`kinds.json` | Test Plan の T1〜T5 |
| 20・30・50・52、master-tables、`biz-task-specs.md`、D-248、`docs/FUNCTION_DESIGN.md` | この計画と一緒に書いた |
| 55・59・`docs/backlog.md` | 上の 2 の表 |
| `docs/function-design/22-mnt-migration.md`・`90-traceability.md` | 起点の番号。生成し直す |

下絵も直す所。アプリだけを直すと、下絵との比べが違いを出す。

| 操作 | 今の下絵 | 直した後 |
|---|---|---|
| 処分価格を付ける | 印だけ。焦点は「売価を変える」 | 「新しい売価」の欄が開き、焦点が入る |
| 付けた・外したときの文 | 「…を処分価格にしました。」 | 後ろに「売価は500円のままです。」 |
| 印を付けた直後 | 仲間のボタンは無い | 「仲間の5商品も処分価格に」が出る |
| 備考か印を直した後 | 「取り消す」が出ない | 売価や廃番と同じに出る |
| 名と備考の両方に当たる字を打つ | 名の順に混ざって並び、先頭が選ばれる | 備考だけの商品は後ろ。名で合う商品を選ぶ |
| 一括変更で、処分価格の商品の名か番号を打つ | 「見つかりません。」か「…は、処分価格の商品です。」 | 候補に「180円、処分価格」と出て、入れられる。リストと確認の窓にも「処分価格」 |

## Acceptance Criteria

- AC1: `cargo test` と `npm test` が exit 0 で、Test Plan の R1〜R4 と T1〜T5 を含む。下絵との比べは違い 0 で、許す違いを増やさない。
- AC2: Test Plan の誤り M1〜M28 を 1 つずつ入れると、受け持つ試験が、確かめの文（`AssertionError`、Rust は panic の文）で落ちる。組み立てられない物と強制終了は数えない。
- AC3: `cargo clippy --all-targets --all-features -- -D warnings`・`cargo run --bin generate_traceability -- --check`・`bash scripts/check-command-drift.sh`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh` が exit 0。
- AC4: `rg -n 'goodsEdit' src/ui` が何も出さない。`git diff --name-only origin/main...HEAD -- package.json package-lock.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/capabilities` が何も出さない。`git diff origin/main...HEAD -- src-tauri/src/mnt/restore.rs` の差は、在っても `#[cfg(test)]` の中だけ。
- AC5: 前の番号の DB を開くと断られ、中は変わらない。`cargo test base_version` が exit 0（今在る `test_migration_req903_db_before_base_version_is_refused_without_writes` を含む）。
- AC6: Ready の前に、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、main の結果に無い誤りの行が無い。`tour.mjs` の道に、40 字の備考の付いた商品の右の面、備考で見つかった行、「仲間の○商品も処分価格に」、処分価格の 40 色の行とその確認の窓を足す。
- AC7: owner が L3-1 を見て、結果が `PASS`。

## Design Readiness

- 引用する設計正本: [master-tables](../db-design/master-tables.md) §1、[20](../function-design/20-io-product-repo.md) §2.3、[22](../function-design/22-mnt-migration.md) §3.3、30 §4.2・§4.4、[35](../function-design/35-biz-stocktake-service.md) §20.5a、[37](../function-design/37-biz-register-items.md) の SPEC-RITEM-D2・D3、50、52、D-201・D-217・D-225・D-231・D-232・D-248。
- 必要な設計成果物: updated in this PR。55・59 と backlog の 1 行ずつは、起点の main に入ってから（Scope の 2）。決まりは D-248 と 52 に在る。
- plan にしかない durable な判断の昇格先: 無い。
- 確かめたこと:
  - 下絵の写しに 3 と 5 の動きを入れ、happy-dom で操作の列を流した。リストに入れて 550 と打った後で 1 色に印を付けると、行が分かれ、リストと確認の窓に「処分価格」と出る。備考だけの商品を選んだまま名を打つと、名で合う商品に替わる。印に続けた値下げを取り消すと、両方が戻る（repo の外の `node seq.mjs`、出力の終わりは「合格 12」）。
  - 売価を書く所は `update_product` と `revise_price_in` の 2 つだけで、`old_tag_price` は売価が変わる時だけ決まる（37 の SPEC-RITEM-D3 と `product_service.rs`）。レジへ送るかは、商品の値を比べて決まり、比べる値に備考と印は入らない（`list_register_products` が読む列）。
- 復元の前の読取り（`salvage_products`）は、商品の行を同じ形で読む。備考が字として読めないほど傷んだ商品は、今の名前や品番と同じに、読めない行として扱われる。
- 確かめていない前提: Rust での変更の大きさ。登録・CSV・名前の欄・売価の一括変更の実装は、まだ main に無いので、関数の名は計画から引いた。40 商品へ順に送る時間（長ければ「保存しています」が出る。UI-WRITE-D5）。本物の browser での見た目。
- 今の DB からの移し方: 移行は足さず、起点を直す（22 §3.3、D-201）。店に配る版を決めた後にずれ込んだら、`ALTER TABLE` 2 行の移行になる（SQLite 3.46.1 の一時の表で、2 列とも足せ、`is_clearance = 2` は CHECK で断られた。アプリに同梱の版では未実測）。
- 絶対保証の抜け道: D-248 の Guarantee range のとおり。
- 判定: ready。owner の答え 3 つは仮で入れてあり、違えば 4 の表の所だけを消す。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| BIZ-01-D20（登録）、REQ-101 | 30 §4.2 | `product_service.rs`・`product_repo.rs` | R1 | 非対象 |
| BIZ-01-D20（直す）、REQ-102、PRODUCT-PATCH-D1、BIZ-01-D7 | 30 §4.4 | 同上 | R2、`product-patch.test.ts` | L3-1 |
| BIZ-01-D20（額を動かさない）、SPEC-RITEM-D2・D3 | 30 §4.4、37 | 変えない | R3 | 非対象 |
| 35 §20.5a（棚卸しの額） | 35 | 変えない | R3 | 非対象 |
| MNT-03-D11・D21・D22、master §1 | 22、master-tables | 起点の列と番号 | R4、今在る起点の試験 | 非対象 |
| UI-READ-D3・D4 | 50 | `toItem`、`goodsEdit` を消す | T2 | 非対象 |
| UI-READ-D7 の 4、REQ-103 | 50 | `goods.tsx` | T2 | L3-1 |
| UI-WRITE-D12（備考） | 52 | `goods.tsx`・`regist.tsx` | T1 の 1・2・6、T3 | L3-1 |
| UI-WRITE-D12（印）、UI-WRITE-D8 | 52 | `goods.tsx` の `setSale`・`Did` | T1 の 3〜5・7 | L3-1 |
| D-248 の 2（一括変更）、UI-PRICE-D1、REQ-105 | decision-log、59（D-231） | `reprice.tsx` | T4、T5 | 非対象 |
| D-248 の 2（知らせない） | decision-log | `config.tsx` の `few`（変えない） | T5（今在る `check17.mjs` の「知らせから外れる」） | 非対象 |
| UI-WRITE-D1・D3・D7 | 52 | `write` を使い、備考の欄の失敗も受ける | T1 の 6・7 | 非対象 |
| UI-REG-D3・D4・D5 | 55（D-225） | `toNew`・`changed`。色違いの行には欄を出さない | T3 | 非対象 |
| D-200 | decision-log | 下絵とアプリを同じに直す | T5 | 非対象 |

除外: 店内コードと番号の決まり（30 §4.3）と在庫の求め直し（D-118）は、2 つの列を見ない。`search_products` の字の検索は変えない。画面は、全部を読んでから自分で探す（UI-READ-D1）。UI-WRITE-D7・D8、55、59 は、起点の main に入る設計で、この branch にはまだ無い。

## Test Plan

R は Rust、T1 は `edit.test.ts`、T2 は `load.test.ts`、T3 は `regist.test.ts`、T4 は `reprice.test.ts`、T5 は下絵との比べ。期待する値は手で書く。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| BIZ-01-D20 | 空白だけの備考が残る。備考だけを直した送り直しに、前の結果が返る | integration・negative・retry | R1 `test_create_product_req101_keeps_note`（前後の空白・空白だけ・null、登録した印が 0、同じ鍵で備考だけが違う要求の断り） | M1〜M3 |
| BIZ-01-D20・D7、PRODUCT-PATCH-D1 | 売価だけを直すと備考が消える。直したことがログに残らない | integration | R2 `test_update_product_req102_note_and_clearance`（JSON から読んだ省略・null・値、`get_product` と `search_products` の両方で読み直す、ログの前後、同じ値ではログに key が無い） | M4〜M7 |
| BIZ-01-D20、SPEC-RITEM-D2・D3、35 §20.5a | 印で額が動く | integration | R3 `test_update_product_req102_clearance_moves_no_money`（同じ合成の初めの状態を 2 つ作り、片方だけに印を付ける。値札がまだの商品と、レジへ送る物が在る商品を含める。`products` の行は 2 つの列と `updated_at` のほかが同じ。`price_history`・`inventory_movements` の行が増えない。`register_items::next` が送る商品と額・`differences`・`preview_completion` の返事が、2 つで同じ。初めに、送る商品が 1 つ以上在ることを見る。印を外した後も同じ） | M8・M9 |
| MNT-03-D22、master §1 | 前の形の DB をそのまま開く。印に 2 が入る | integration・negative | R4 今在る起点の試験の列の一覧と番号の上限、`is_clearance = 2` の断り | 番号を上げない。CHECK を外す |
| UI-WRITE-D12 | 備考と一緒にほかの欄を送る。空にしても消えない。変えていないのに送る。古い「取り消す」が残る | integration | T1 の 1「備考。変えた備考だけを送り、取り消すと前の字を送る。空は null」（「左の棚」を「なし」と書き、内容を直す画面で空にすると、「取り消す」が消える列を含む）、2「変えずに決めると、何も送らない」 | M11〜M13・M27 |
| UI-WRITE-D12 | 印と一緒に売価を送る。もう一度押すまで値下げできない。取り消しても印が残る | integration | T1 の 3「処分価格。印だけを送り、外すときは false」、4「付けたら売価の欄が開き、打って決めるまで売価は送らない。決めた後の取り消すは、売価と印を 1 回で戻す。やめると印だけが残り、その後の売価の取り消すは売価だけ」、5「取り消した後と、外した後は、売価の欄を開かない」 | M10・M14・M15・M23・M24 |
| UI-WRITE-D12 | 仲間に付かない。前から在った印まで外す。書けたのに出ない | integration・failure・retry | T1 の 7「仲間の印」（5 色のうち 1 色は前から印が在り、1 色は廃番。送った相手の列を比べ、取り消す。2 つ目で失敗させ、「保存しない」で 1 つ目に印が出ることと、「もう一度保存」で全部に付くこと） | M25・M26 |
| UI-WRITE-D3 | 失敗したのに、備考が替わって見えるか、打った字が消える | integration・failure・retry | T1 の 6「備考の保存に失敗したら、字が残り、もう一度保存で同じ物を送る。断られたら欄の下に訳」 | M16 |
| UI-READ-D3・D4・D7 | 備考で見つからない。関係の無い備考が出る。別の商品の売価を直す | integration | T2「備考の字で見つかり、備考を出す。番号・店内コードで見つかったら出さない」「備考に「乙と同じ棚」と書いた甲を選んだまま「乙」と打つと、乙が先に並んで選ばれ、甲は後ろに備考つき。行で甲を選ぶと Enter でも残る」（同じ商品名が前と後ろに在る組で、名の升の数が行と合うことも見る）「処分価格だけ・出さない。知らせる数と値札の欄は、まだ出ない」 | M17・M18・M28 |
| UI-REG-D3・D4・D5 | 登録で備考が落ちる。備考だけを直すと名も送る。色違いか、写した商品に前の備考が付く | integration | T3「備考を送り、直すときは変えた備考だけ。色違いにも、似た商品から写しても、入らない」 | M19 |
| D-248 の 2 | 印の商品が黙って値上げに混ざる。2 回目の値下げで入れられない | integration | T4「処分価格は、一覧から選ぶ窓にだけ出ない」（名と番号では入る。リストに入れて売価を打った後で 1 色に印を付けると、行が分かれ、打った字は両方に残り、候補・リスト・確認の窓に「処分価格」と出る） | M20〜M22 |
| D-200 | 下絵と動きがずれる | integration | T5 | 下絵だけ、かアプリだけを直す |

状態の移り変わり: 初め（備考なし・印なし）は T1 の 1・3、待つ間と失敗ともう一度は T1 の 6 と今在る `edit.test.ts`、書けた後の読み直しは R2 と T1、開き直しは R2（書いた後に `search_products` で読む）と L3-1。

1 つずつ入れる誤り: M1 空白を取らない。M2 空の備考を空の字で書く。M3 fingerprint に備考を入れない。M4 省いた備考を NULL で書く。M5 null の備考を「変えない」と読む。M6 `search_products` の SELECT で、2 つの列を入れ替える。M7 操作ログに印を書かない。M8 印を書くとき `old_tag_price` を NULL にする。M9 印が付いた商品を、レジへ送る額から外す。M10 印の後に売価の欄を開かない。M11 備考と一緒に、画面の売価も送る。M12 空の備考で送らない。M13 変わっていなくても送る。M14 外すときも true を送る。M15 取り消した後も売価の欄を開く。M16 返事の前に、画面の備考を替える。M17 探す字に備考を入れない。M18 備考だけの商品を、名の順に混ぜる形と、後ろに並べても選んだままにする形（別々に入れる）。M19 色違いを続けるときと、似た商品から写すときに、備考を写す（別々に入れる）。M20 一覧から選ぶ窓に、処分価格の商品を出す形と、名で探しても出さない形（別々に入れる）。M21 候補・リスト・確認の窓の 1 つで「処分価格」を出さない（別々に入れる）。M22 まとめる鍵に印を入れない。M23 続けて決めた売価の取り消しで、印を戻さない。M24 「やめる」の後の売価の取り消しで、印も外す。M25 仲間の取り消しで、前から在った印も外す形と、廃番の色にも送る形（別々に入れる）。M26 仲間の途中で失敗したとき、書けた商品の印を画面に入れない。M27 備考の「取り消す」を、画面に出す字で比べる。M28 店内コードで合った商品を、備考で合ったと数える。

今在る試験で、期待を替える物:

| 試験 | 前 → 後 | 理由 |
|---|---|---|
| `load.test.ts` の、探す欄の言葉 | 「名前、色、番号で探す」 → 「名前、色、番号、備考で探す」 | 備考を読む |
| `regist.test.ts` の、置き場の無い欄 | 備考を出さない → 出す。知らせる数・ばらす相手は出さないまま | 列ができる |
| 下絵の検査 `check17.mjs` の、一括変更で「ファスナー 30cm」 | 「見つかりません」 → 候補に「180円、処分価格」。一覧から選ぶ窓には出ない | D-248 の 2 |
| 起点の hash・列の一覧・番号 | 新しい値 | 起点を直す（MNT-03-D21） |

## L3

開発用の Windows で、合成の DB を使い、`npm run tauri dev` を動かして続ける。店の PC では流さない。今の開発用のデータの退避と、合成の DB の置き方は `docs/templates/windows-l3.md` に従う。始める前に、Coordinator が、同じ commit の `seed_demo_data` で作った新しい DB を、アプリが開く場所に置き、使う商品（備考も印も無く、売価が 100円以上）の名と今の売価を書いて渡す。下では A と呼ぶ。A の名か売価が違えば、別の DB なので、始めない。Windows で見るのは、日本語の変換を決める Enter が、本物の IME でしか試せないためだ。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 書いて、開き直す | 「商品」で、A を押し、名と売価が紙と同じことを見る。「備考を書く」を押して「ひだりのたな」と打ち、漢字に変換して Enter で決める | 変換が決まるだけで、まだ保存されない。欄に「左の棚」が残る |
| | 「この備考にする」を押し、続けて「処分価格」を押す | 右の面の題の横に「処分価格」が付き、「新しい売価」の欄にカーソルが在る |
| | 今より 10 円安い額を打って「売価を変える」を押し、アプリを閉じて開き直し、「左の棚」で探す | その商品が 1 つだけ出て、備考と「処分価格」と、下げた売価が残っている |
