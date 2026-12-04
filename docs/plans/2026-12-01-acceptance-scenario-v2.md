# Plan Packet: 受入台本の第 2 版（go-live の検証の流れ）

起票: 2026-12-01（起点 `a36e6ed2`、origin/main）。出所は [backlog](../backlog.md) の「go-live の検証の流れ（受入台本の第 2 版）」、[Plans](../Plans.md#導入の前の関門) の導入の前の関門の precondition-dependent の 2 つ目、[decision-log](../decision-log.md) D-070 の Decision ⑤ と Impact。起票の時期は owner の決定（repo 外の回答台帳 TD-961: PR #307 の merge の後。#307 は 2026-12-01 に merge 済み）。前提の owner の決定は TD-772（関門 14 の A: PLU を書いてから導入する）、TD-813 の (a)（関門 15: SD から Z004 を取り込む）、TD-578 の O6（関門 12 の受入はこの流れに束ねず、続けて走る順として [受入の手順書](../daily-monthly-acceptance-runbook.md) を引く）、TD-960（PLU の部門リンクは今のまま）。この lane の O1〜O6 は owner が 2026-12-02 に決めた（TD-991・TD-1011・TD-1012。Design Readiness の「owner の決定」）。起票の時に待った lane（PR #306・#310・#312・#316・#323）は 2026-12-04 までに全部 merge され、事実と Scope をその後の main（`7788cfd2`）で照らし直した。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason:
受入台本は D-070 の配布判定（v1.0）の入口条件で、operator の業務の流れ（店の PC で PLU を書いた後の最初の締め、SD の一括取込みでの在庫連動、棚卸しの完了）を受入として定める（DEV_WORKFLOW の Risk Tiers の R3 の「operator の業務の流れ」、R2 と R3 で迷えば R3）。classifier の上では docs だけ（`docs/ACCEPTANCE_SCENARIO.md` は `workflow=true` の path でない）だが、合成の SD の fixture を作る道具に Rust の変更が要るか（Design Readiness の P1）は実装の最初に試すまで決まらない。R4 でない理由: 第 1 部は合成のデータだけを開発用の Windows の退避した data folder で使い、店の実データを店の PC の外へ出さない。第 2 部は店の PC で、レジへの書込み（取り消せない）と店のデータの扱いは初期投入の手順書の節を指すだけで、この台本が新しく持ち出し・復元・書込みの手順を作らない。

## Goal

Goal Invariant:

### 最小完了条件

- 管理者（owner）が第 2 版の台本だけを見て、店へ入れる版の MSI について、Z004 の経路（SD の一括取込みで商品別の売上が在庫連動の商品の在庫を動かす）と棚卸しの完了と結果の画面を含む受入を走らせ、step ごとに PASS/FAIL を決められる（D-070 ⑤。第 1 版が対象外とした所）。
- 導入の後の最初の確かめ（PLU をレジへ書いた後の最初の締めで、バーコードで売った商品の在庫が SD の一括取込みで減る）の順と合格基準が、既存の手順書（初期投入・MSI・関門 12 の受入）の節を指す形で書いてある。
- 第 2 版を走らせる版（初期投入の流れ 2 の前文の「初回の導入の版」の MSI）と、続けて走る順（第 1 部 → 関門 12 の受入 → 初期投入の予行演習）が書いてある。

### 失敗定義

- 第 2 版の PASS が、Z004 の経路・棚卸しの完了を通らずに出せる（第 1 版と同じ範囲で PASS になる）。
- 既存の手順書が持つ手順（MSI の入れ方・data folder の退避と片付け・商品 CSV の投入・PLU の書込み・前の月の日報）を写して 2 か所に持つ。
- 店の実データ（売上の値・SD の file・実の JAN・商品名）を repo に書く、店の PC の DB で復元させる。
- 第 1 版の「Z004 は対象外」の注と「roadmap 項4」の参照が、第 2 版の後も生きた文として残る。

### 非目的

- 関門 12 の受入（日報・月次の画面。TD-578 の O6 で束ねない）。
- PLU の書込みの手順そのもの（PR #323 が初期投入の手順書の流れ 3 の「PLU をレジへ書く」と流れ 2 の「PLU の書込みの予行」に書いた）、(B) の runtime（PR #310）、棚卸しの基準日の runtime（PR #306）、翌年の仕入れを外す runtime（PR #316）、復元の通しの演習（PR #312）。
- 第 1 版の各 step の設計の見直し（画面の文字列を今の版に合わせる直しは実装で行う）。
- Z004 layout B、共有 JAN の群と JAN の無い品の店内コード（Plans の precondition-dependent の 1 つ目）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## 確かめた事実（2026-12-04、`7788cfd2`）

- 第 1 版（`docs/ACCEPTANCE_SCENARIO.md`）は 6 step（日報・入庫と手動販売・在庫少・棚卸し・整合性・backup と復元）を専用の受入 DB で走らせる。7 行目が Z004 と `pos_stock_sync` を対象外とし、Step 4 は完了の拒否までを確かめ（121・141 行目）、終了判定が「roadmap 項4」を引く（191 行目）。第 1 版は 2026-08-13 に owner が L3 で走らせた（[backlog](../backlog.md) の在庫状態表示の filter の項目、PR #74 の comment）。
- 第 1 版の受入テスト商品は JAN が空で「POS販売で在庫を減らす」が「減らさない」（23 行目）。Z004 は JAN だけで商品に引き当たる（backlog の関門 14 の段、32 の JAN の候補）ので、Z004 の経路には JAN と在庫連動を持つ商品が要る。
- SD の一括取込みは Z004 を取り込む（PR #310、`858baf08`。[37](../function-design/37-biz-daily-report-import-service.md) §37.10 手順 1 (b)、55 UI-07-D17）。最初の商品の登録日とそれより前の精算日の Z004、商品が 0 件のときの Z004、同じ hash を一度でも取り込んだ Z004 を項目にしない（D-172）。Z004 タブで選んだ file には当てない（TD-922）。
- 合成の SD の folder の道具: `src-tauri/src/io/l3_fixtures.rs` の ignore の test `write_sd_bulk_l3_fixtures`（`INVENTORY_L3_DAY`・`INVENTORY_L3_OUT`）が、`sd-z`（T−1・T の日報の束、精算日 T−2・T−1・T の layout A の Z004 4 本〈商品の行の JAN は合成の `2900000000018`、T の後の 1 本に登録の無い JAN の行〉、形の外れた Z004 1 本）と、外れた 1 本を除いた `sd-z2` を作る（#310 の S5。code で確かめた、未実行）。
- 棚卸しの完了は、数えた日と基準日に当てた精算の取込みを要する（ADR SPEC-STK-CNT-D6 の条件 1、D-167）。PR #306（`70cc797f`）の S8 で、第 1 版の Step 4 は確認の窓で基準日に今日を選んでから完了の拒否を確かめる（130・141 行目）。PR #316（`ac0fa957`）で、同じ窓が翌年として外す明細を出し、Step 4 の合格基準に「翌年の仕入れ」の行が入った（140 行目、73 UI-10-D4、D-178）。
- PLU の書込みの手順は、初期投入の手順書の流れ 3 の [PLU をレジへ書く](../initial-load-runbook.md#plu-をレジへ書く)（手順 11 の後、同じ夜。(a)〜(k)）と、流れ 2 の [PLU の書込みの予行](../initial-load-runbook.md#plu-の書込みの予行) にある（PR #323、`7788cfd2`。D-181・D-183）。業務の入力は (g) の確定とその後の手動バックアップの後に始め、(h) で翌日の精算の後に「照合した締めの確かめ」（その日の最初の「SD から読む」の画面の照合した締めの 1 行と、残してもらった精算のレシートの枚数・時刻を照らす。D-183）を満たしてから未反映の一覧を見る。PLU を書く夜の日取りと書けなかった夜の扱いは流れ 2 の予行の後に owner が決める（TD-1010 の O1・O2）。精算のレシートの PLU の個数の欄は書いていない。
- 初期投入の流れ 3 は、その日の締めの後に行い、前提で商品が 0 件（試しの商品を作らない）、手順 11 で「運用開始の前の日付の Z004 は取り込まない」を「まとめて取り込む」が飛ばす形で書く（#310 の S6、TD-678・TD-924、D-172）。
- 初期投入の流れ 2 の予行演習は、手順 6 の照合の後に [復元の通しの演習](../initial-load-runbook.md#復元の通しの演習)（PR #312、`887ccd48`、D-174）と、初回の導入の予行では PLU の書込みの予行（店の PC で取った SD の写しを使う）を通す。
- 店の 1 日: 締め（精算）はその日のうちに店を開けたまま行い、その中で SD を PC に通す（[project-memory](../project-memory.md) の Store Premises Facts、repo 外の回答台帳 L-048）。PLU で売った商品の個数は精算レシートと EJ にも残る（project-memory の小数の数量の行、店主回答 2026-10-07）。PC を使うのは店主 1 人（repo 外の回答台帳 L-281）。締めはふだん 17:30 ごろ（TD-1012）。
- 関門 12 の受入と初期投入の予行演習は、どちらも店へ入れる版の MSI を開発用の Windows で、data folder を退避して走らせ、同じ日に続けるときは先の方の「終わった後」を済ませる（[受入の手順書](../daily-monthly-acceptance-runbook.md) の準備の 5、[MSI の手順書](../msi-distribution-runbook.md) の「予行演習の準備と片付け」）。

## Scope

計画の承認の後の実装（docs が中心。P1 の答えで Rust の道具の変更が要れば、その範囲を Gated Amendment で足す）。

- `docs/ACCEPTANCE_SCENARIO.md` を第 2 版に置き換え、第 1 版の step はその中で直して残す（O1）。1 つの file に 2 部（O2）:
  - 冒頭: 第 2 版の目的、誰が・どの PC で・どの版の MSI で（初期投入の流れ 2 の前文の「初回の導入の版」）、走る順（第 1 部 → 関門 12 の受入 → 初期投入の予行演習〈流れ 2〉。O4）。7 行目の「Z004 は対象外」の注と 191 行目の「roadmap 項4」を消し、終了判定は D-070 の配布判定の入口として書く。
  - 第 1 部（開発用の Windows、合成のデータ。配布判定の入口）: 事前準備は MSI の手順書の「予行演習の準備と片付け」を指し（写さない）、受入テスト商品に合成の JAN と在庫連動を持たせる。Step 2 に SD の一括取込みで合成の Z004 を取り込み、在庫が Z004 の個数だけ動くことを足す（D-070 ⑤ の「step 2 の Z004 経路拡張 + synthetic layout A fixture」。37 §37.10、55 UI-07-D17）。Step 4 を、#306・#316 が直した今の Step 4（基準日の選択・翌年の仕入れ）から、棚卸しの完了と結果の画面（基準日、仕入原価の総額、整合性）まで進める（PR #293 で第 1 版から外した分。ADR SPEC-STK-CNT-D6、73 UI-10-D4・§73.7）。2 回（2 日）に分ける（O3）: 1 回目は受入テスト商品の登録だけ。2 回目（登録日の 2 日以上後）に、登録日の翌日以降の精算日の合成の Z004 を「まとめて取り込む」で通す（一括は登録日とそれより前の精算日の Z004 を飛ばす。D-172）。合成の SD の folder の作り方は P1。
  - 第 2 部（店の PC、導入の後の最初の確かめ）: 初期投入の手順書の流れ 3（[PLU をレジへ書く](../initial-load-runbook.md#plu-をレジへ書く) の (g) まで）を終えた翌営業日（導入の最初の締め）の 1 回だけ。この日は流れ 3 の (h) と同じ締めで、(h) の控えを取るその日の最初の「SD から読む」の画面から「まとめて取り込む」を押す（第 2 部のために SD を読み直さない）。精算のレシートは流れ 3 の前提の頼みで残してもらったものを使う。その日のふだんの売上を使い、試し売りの段を持たない。owner がその締め（ふだん 17:30 ごろ）に店の PC の前で見る（O5）。「まとめて取り込む」の結果で、Z004 の行が取り込まれ、売った商品の在庫が減り、要再確認とエラーの行が名指しされることを確かめる。比べ方は、その日の精算レシートの PLU の個数と在庫変動履歴の Z004 の行を 2〜3 品で並べる（O6。紙は店の中で並べるだけで写真にしない）。手順の中身は既存の手順書の節を指し、第 2 部が持つのは順と合格基準だけ。
  - 合格基準の表（step ごと）と FAIL の扱い（第 1 部の FAIL は配布しない、第 2 部の FAIL は直す lane を起こす。店の PC の DB で復元しない）。
- `docs/Plans.md`: precondition-dependent の 2 つ目の行を、第 2 版の形（2 部と走る順）と「第 2 版の台本で走らせる」形に置き換える（関門の番号は変えない。行を足さない）。
- `docs/backlog.md`: 「go-live の検証の流れ（受入台本の第 2 版）」を済みの形に置き換える（TD-765 の B）。
- `docs/initial-load-runbook.md`: 流れ 3 の [PLU をレジへ書く](../initial-load-runbook.md#plu-をレジへ書く) の (h) に、同じ日に第 2 部（台本）を行うことを引く 1 文だけ。
- `docs/decision-log.md`: owner の決定（TD-991・TD-1011）のうち durable な判断（第 1 版を置き換える、1 つの file に 2 部、走る順、第 2 部は導入の最初の締めの 1 回で試し売りをしない）を D-180 に置く。
- 確かめるだけで変えない: `docs/msi-distribution-runbook.md`・`docs/daily-monthly-acceptance-runbook.md`（引くだけ）、初期投入の流れ 2・3 の本文（第 2 部の 1 文の外）、ADR の SPEC-STK-CNT-D6、37 §37.10、55 UI-07-D17、73 UI-10-D4、D-172・D-183。

起票の時に待った lane は全部 merge された（上の「確かめた事実」）。並走の open の PR はこの lane だけ（2026-12-04 の `gh pr list --state open`）で、重なる file は無い。

Non-scope: `src/**`・`src-tauri/**`（P1 で要ると分かったときだけ Gated Amendment で足す）、`scripts/**`・`.github/**`、関門 12 の手順書の本文、MSI の手順書の本文、PLU の書込みの手順の本文。

## Acceptance Criteria

- AC1: 第 2 版の台本が、第 1 部で Z004 の経路（SD の一括取込み → 在庫連動の商品の在庫の変化 → 在庫変動履歴の Z004 の行）と棚卸しの完了と結果の画面を step として持ち、2 回目の合成の Z004 の精算日が受入テスト商品の登録日より後で、各 step に観測できる合格基準（画面・見る値・何と同じなら PASS）がある（`rg -n "まとめて取り込む|棚卸しを確定" docs/ACCEPTANCE_SCENARIO.md` が第 1 部の Step 2 と Step 4 に 1 件以上。Final Review が合格基準の表と照合する）。
- AC2: 台本が引く画面の文字列・ボタンの名は、実装の時点の版の画面の code に在る（`rg -nF "<文字列>" src --glob '!*.test.*' --glob '!src/lib/bindings.ts'` が各 1 件以上。確かめた文字列と件数を報告に書く）。
- AC3: 台本の冒頭が、走らせる版（初回の導入の版の MSI）と走る順（第 1 部 → 関門 12 の受入 → 初期投入の予行演習）を持つ（`rg -n "初回の導入の版|daily-monthly-acceptance-runbook" docs/ACCEPTANCE_SCENARIO.md` が冒頭に各 1 件以上。Final Review が冒頭と照合する）。
- AC4: 旧い前提が消えている: `rg -n "対象外であり|roadmap 項4|第1版は Z004 を取り込まない" docs/ACCEPTANCE_SCENARIO.md` が 0 件。
- AC5: 既存の手順を写していない: 台本の MSI の入れ方・data folder の退避と片付け・PLU の書込み・前の月の日報は、手順書の節への link で書かれ、手順の本文を持たない（Final Review が節ごとに照合する）。
- AC6: repo に店の実データが入らない: `git diff origin/main | rg -n "[0-9]{13}"` の出る行が合成の JAN（`2` から始まる店内の形）だけで、`git diff --name-only origin/main` が `.md` だけ（P1 で Rust の道具を足すときは Gated Amendment でこの行を直す）。
- AC7: `bash scripts/doc-consistency-check.sh` と `--target plan docs/plans/2026-12-01-acceptance-scenario-v2.md` が ERROR 0、`bash scripts/check-workflow-git.sh` が exit 0。
- AC8: 第 2 部が、導入の最初の締めの 1 回で、owner が店の PC の前で、精算レシートの PLU の個数と在庫変動履歴の Z004 の行を 2〜3 品で並べる合格基準を持ち、試し売りの段を持たない（`rg -n "試し売り" docs/ACCEPTANCE_SCENARIO.md` が 0 件。Final Review が第 2 部と照合する）。

## Design Readiness

- 引用する設計正本（節まで）: decision-log D-070（Decision ⑤・Impact）・D-117・D-149 (7)・D-160 (2)・D-172・D-183、ADR [stocktake-count-placement](../adr/2026-10-16-stocktake-count-placement.md) SPEC-STK-CNT-D6、37 §37.9・§37.10、55 UI-07-D17、73 UI-10-D4、68 §68.4、75、project-memory の「go-live verification flow」の行、初期投入の手順書の流れ 2・3（流れ 3 の「PLU をレジへ書く」の (h) と「照合した締めの確かめ」を含む）、MSI の手順書の流れ 2 と「予行演習の準備と片付け」、関門 12 の受入の手順書の準備と判定。
- 必要な設計成果物: 台本は受入の手順で、設計正本の振舞いを変えない（existing sufficient。振舞いは #306・#310・#316 が正本に入れた）。owner の決定（下の O1〜O6）は D-180 へ昇格する（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-180（第 1 版との関係、2 部の分け方、走る順、第 2 部の比べる相手）。台本の手順と合格基準は `docs/ACCEPTANCE_SCENARIO.md`。
- 前提・制約と延期した design gap:
  - P1（実装の最初に確かめる。未実測）: 道具は main にある（上の「確かめた事実」の `write_sd_bulk_l3_fixtures` の `sd-z`・`sd-z2`）。確かめるのは、`INVENTORY_L3_DAY` に 2 回目の日を与えて作った folder が、第 1 部の受入テスト商品（JAN を `2900000000018` にする）で、Step 2 の Z004 の取込み（登録日より後の精算日）と Step 4 の完了の条件（ADR D6 の条件 1）の両方に足りるか。登録の無い JAN の行と形の外れた 1 本を合格基準にどう書くか（`sd-z2` を使うか）も同じ時に決める。足りれば docs だけ、足りなければ道具の変更を Gated Amendment で足す（Risk は R3 のまま）。
  - P2: 第 1 部の日報の Step 1 は第 1 版のまま固定の日付の fixture を「ファイルを選んで取り込む」で入れるか、合成の SD の束を一括で入れるか（実装で決める。日報は在庫を動かさないので Z004 の境の日に当たらない）。
  - P3: 精算レシートのどの欄に PLU の個数が出るか（O6 の比べ方）。#323 で解けていない（流れ 3 は精算のレシートを枚数と最後の時刻にだけ使う）。実装の最初に回答台帳を引き、答えが無ければ owner への問い（店の事実）にする。
- 絶対保証の例外と抜け道: 第 2 部の「売った商品の在庫が減る」は、売った商品が PLU に載り、JAN で 1 つの商品に引き当たり、在庫連動であることに依る。共有 JAN の群と JAN を使わない品は在庫連動の外（ADR SPEC-STK-CNT-D4、初期投入の流れ 1 の手順 2）なので、比べる品から外す。部門キーで売った品は Z004 に出ない。
- 判定: owner の決定は済み（下の O1〜O6）。待った lane は全部 merge された（2026-12-04、`7788cfd2`）ので計画の review へ進む。P1・P3 は実装の最初に確かめる。

### owner の決定（2026-12-02、repo 外の回答台帳。選ばなかった道と理由は台帳）

- O1 第 1 版との関係: 置き換える（TD-991）。
- O2 台本の分け方: 1 つの file に 2 部。第 1 部 = 開発用の Windows の合成のデータで配布判定の入口、第 2 部 = 店の PC で導入の後の最初の締めの確かめ（TD-1011。以下 O6 まで同じ）。
- O3 第 1 部の日の分け方: 2 回（2 日）に分ける。
- O4 開発用の Windows で走らせる順: 第 1 部 → 関門 12 の受入 → 初期投入の予行演習（流れ 2）。
- O5 第 2 部を誰がいつ見るか: owner が導入の翌営業日の締めに店の PC の前で見る。締めはふだん 17:30 ごろ（TD-1012）。
- O6 第 2 部の比べ方: その日の精算レシートの PLU の個数と、在庫変動履歴の Z004 の行を 2〜3 品で並べる。
- 第 2 部は導入の最初の締めの 1 回だけで、その日のふだんの売上を使い、試し売りはしない（TD-1011。台本に試し売りの段を書かない）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-070 ⑤（受入台本の第 2 版の PASS が配布判定の入口） | decision-log D-070 | 台本の冒頭と終了判定 | 非対象（docs。AC1・AC3） | 台本の実走は merge の後（merge の条件でない） |
| SPEC-STK-CNT-D6（完了の条件と評価） | ADR D6、73 UI-10-D4（#306） | 第 1 部の Step 4 | 既存（#306 が持つ） | 非対象 |
| BIZ-08-D7・D10（一括の Z004）・D-172（境の日） | 37 §37.10（#310） | 第 1 部の Step 2 と 2 回の分け方（O3）、第 2 部 | 既存（#310 が持つ） | 非対象 |
| UI-07-D17（一括の結果の画面） | 55（#310） | 第 1 部の Step 2・第 2 部の合格基準の文字列 | 非対象（AC2） | 非対象 |
| 68 §68.4 の復元・75 整合性 | 68・75 | 第 1 部の Step 5・6（第 1 版のまま） | 既存（変えない） | 非対象 |
| 初期投入の流れ 3（PLU をレジへ書く の (g)・(h)・照合した締めの確かめ〈D-183〉、手順 10・11） | initial-load-runbook | 第 2 部が指す、(h) の 1 文 | 非対象（AC5） | 非対象 |
| 予行演習の準備と片付け | msi-distribution-runbook | 第 1 部の事前準備が指す | 非対象（AC5） | 非対象 |
| 関門 12 の受入の順（TD-578 の O6） | daily-monthly-acceptance-runbook の準備の 5 | 台本の冒頭の走る順（O4） | 非対象 | 非対象 |
| go-live の検証の流れ（PLU の実機と Z004 の有効化は 1 つの流れ） | project-memory | 第 2 部（O5・O6、試し売りなし） | 非対象（AC8） | 非対象 |
| D-149 (7)（導入の後の数日は CV17 の Z の取込みを続ける） | decision-log D-149 | 第 2 部の前提として確かめる（変えない） | — | 非対象 |
| D-180（O1〜O6 の決定、TD-991・TD-1011） | decision-log | 末尾の D-180 | — | 非対象（docs） |

隣の契約の sweep: 関門 12 の受入の手順書（束ねない。引くだけ）、PLU の書込みの手順（PLU の lane が持つ。引くだけ）、#312 の復元の演習（店の PC の引越しの手順。第 2 部は復元を使わないので触れない）、#315（restore の後の PLU の照合。台本は PLU を第 1 部で書き出さないので触れない）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-070 ⑤（AC1） | 第 2 版が Z004 の経路や棚卸しの完了を通らずに PASS になる | review（計画の review と Final Review の固定の問い） | 台本の step と合格基準の表の照合 | Step 2 に Z004 の一括が無い、Step 4 が完了の拒否で終わる、2 回目の合成の Z004 の精算日が登録日以前 |
| 画面の文字列（AC2） | 台本の文字列が実装の時点の版に無く、管理者が迷う | CLI | 台本の引用の各文字列に `rg -nF "<文字列>" src`（報告に文字列と件数） | 画面の文字列が変わった（0 件） |
| 走る版と順（AC3） | 走らせる版と走る順が無い | CLI と review | `rg -n "初回の導入の版\|daily-monthly-acceptance-runbook" docs/ACCEPTANCE_SCENARIO.md` と冒頭の照合 | 冒頭に版か走る順が無い |
| 旧い前提の削除（AC4） | 対象外の注と roadmap 項4 が残る | CLI | `rg -n "対象外であり\|roadmap 項4\|第1版は Z004 を取り込まない" docs/ACCEPTANCE_SCENARIO.md` が 0 件 | 注を残して足した |
| 手順の写し（AC5） | 既存の手順書の手順が台本に写って 2 か所になる | review | 台本の事前準備・第 2 部と手順書の節の照合 | MSI の入れ方・退避・PLU の書込みの本文を台本に書いた |
| 実データ（AC6） | 店の値・file が repo に入る | CLI | `git diff origin/main \| rg -n "[0-9]{13}"`、`git diff --name-only origin/main` | 実の JAN・具体の file 名・`.md` の外の file を足した |
| docs の整合（AC7） | link 切れ・packet の形 | CLI | `bash scripts/doc-consistency-check.sh`、`--target plan docs/plans/2026-12-01-acceptance-scenario-v2.md`、`bash scripts/check-workflow-git.sh` | link 切れ、Workflow State の欠け、先走り |
| 第 2 部の形（AC8） | 第 2 部が個数を比べない、試し売りを求める | CLI と review | `rg -n "試し売り" docs/ACCEPTANCE_SCENARIO.md` が 0 件、第 2 部と O5・O6 の照合 | 試し売りの段を書いた、比べる相手が結果の画面だけ |
