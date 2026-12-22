# Plan Packet: 数えた商品を 0 の一括で上書きしない

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

在庫を書く command が拒む条件を変える。拒む条件を誤ると、数えた在庫が 0 になるか、棚卸しを終えられなくなる。表の変更はない。

## Goal

Goal Invariant:

### 最小完了条件

`zero_uncounted_items` に、進行中の棚卸しでもう数えた商品が 1 つでも混ざったら、何も書かずに断る。断られた画面では、古い一覧で同じ要求を繰り返さず、残りの作業を続けられるようにする。進捗と一覧を読むとき、明細ごとに計数の表の全体を探さないようにする。

### 失敗定義

数えた商品が 0 になる。まだの商品を 0 にできない。断ったのに一部だけ書かれる。断られた後も、数えた商品が「まだ数えていない」に残る。進捗・一覧・完了の判定の結果が今と変わる。

### 非目的

画面は、断られたときの回復のほかは変えない。「在庫なしをまとめて選ぶ」画面と、そこで使う新しい読取りは足さない。計数の前後の判定（SPEC-STK-CNT-D3）、完了の条件、`save_stock_count` での数え直しと、DB の表・索引・生成型は変えない。

## Scope

- `src-tauri/src/biz/stocktake_service.rs`: `zero_uncounted_items` の、書く前に全ての商品を確かめる段で、取引の中の `list_uncounted_items` を 1 回読み、明細がそこに無い商品を断る。商品ごとに計数を探す読取りは足さない。試験を足す。
- `src-tauri/src/db/stocktake_repo.rs`: `count_uncounted_items`・`list_uncounted_items`・`get_stocktake_progress`・`list_stocktake_items`・`list_items_for_completion` の、明細ごとに `stock_counts` を頭から探す条件を、計数済みの明細の id の集まりとの照合に替える。集まりを読む SQL は 1 か所に置く。試験を足す。
- `src/features/stocktake/StocktakePage.tsx`・`StocktakePage.test.tsx`: `handleZero` が `validation` で断られたときの回復。
- `docs/function-design/35-biz-stocktake-service.md` の「未計数を片付ける操作」と §20.4 に、断る条件と文を書く。`20-io-product-repo.md` §2.11 の `list_stocktake_items` にある SQL の写しを、「明細を参照する計数がある」という条件に替える。`73-ui-stocktake.md` §73.9 に、0 の一括が断られたときの回復を足す。`docs/function-design/90-traceability.md` を作り直す。

## Acceptance Criteria

- 進行中の棚卸しの明細を参照する計数が 1 つでもある商品が要求に混ざると、`ValidationFailed` を返す。文は「もう数えた商品があります（商品コード: {商品コード}）。今回は 0 にしませんでした。明細の「未入力のみ表示」で残りを確かめてください」とし、最初に当たった 1 つを示す。計数の値・日付・種類、要再確認かどうかは問わない。同じ要求のまだの商品も含め、計数・在庫・明細を 1 行も変えない。
- 明細を参照しない計数（棚卸しの外で直した数）だけがある商品は、今までどおり 0 にできる。
- 明細の無い商品と未来の日付を断る今の条件と文、まだの商品だけの要求の結果、1 つの取引で書くことは変わらない。
- 応答を失って同じ要求を送り直すと、1 回目が済んでいれば断る。在庫は 1 回目の結果のまま変わらない。
- `handleZero` が `validation` で断られたら、画面は BIZ の文を出し、「まだ数えていない」の一覧を外して、明細を読み直す。同じ商品の並びをもう一度送れる状態を残さない。明細の「未入力のみ表示」には、今の残りだけが出る。全部が保存済みなら 0 件になる。ほかの理由（数え直しなど）の一覧は残す。
- 進捗、未計数の一覧、絞り込みのある一覧とその件数、完了の検査の結果は、今と同じ。対象は、計数なし・計数 1 つ・同じ明細に計数 2 つ以上・明細を参照しない計数だけ・別の棚卸しの計数。
- 上の 5 つの読取りの実行計画に、明細ごとに `stock_counts` を頭から読む段（`CORRELATED SCALAR SUBQUERY`）が無い。3,023 明細を全部数えた合成の DB で、進捗の読取りの時間を変更の前後で測り、PR に書く。合否には使わない。

## Design Readiness

[35](../function-design/35-biz-stocktake-service.md)の操作の名と目的は「未計数を片付ける」で、[棚卸しの ADR](../adr/2026-10-16-stocktake-count-placement.md) の SPEC-STK-CNT-D6 も未計数の商品の片付け方として 0 を挙げる。数えた商品の扱いは書かれておらず、今の実装は確かめずに 0 の計数を足す（`src-tauri/src/biz/stocktake_service.rs` の `zero_uncounted_items`）。今の画面は、数を保存すると一覧からその商品を外すので、ふだんは数えた商品を渡さない。数の保存が済んだのに画面が応答を受け取れなかったときは、数えた商品が古い一覧に残る。そのまま「残りをまとめて 0 にする」を押すと、数えた数が 0 で上書きされうる。店主や owner の判断が要る変更ではない。

数えた商品を 0 に直すときは、今までどおり `save_stock_count` で 1 つずつ保存する。

普段の操作と確認は増えない。実機で応答だけを失わせる手順は無いので、L3 は置かず、画面の試験で守る。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 の未計数を片付ける操作、REQ-205 | 35「完了」の未計数を片付ける操作、§20.4 | `zero_uncounted_items` | `test_zero_uncounted_items_req205_counted_product_rejects_whole_request`、`test_zero_uncounted_items_req205_second_insert_failure_writes_nothing`、既存 `test_zero_uncounted_items_req205_one_tx_per_request` | — |
| 0 の一括が断られたときの回復、REQ-205 | [73 §73.9](../function-design/73-ui-stocktake.md) | `handleZero` | `StocktakePage.test.tsx` の「0 の一括が断られると、古い一覧を外して読み直す」 | 実機で起こせないので L3 は置かない |
| 完了の `uncounted`、REQ-205 | 35「完了」の表 | `list_items_for_completion`・`list_uncounted_items` | `test_counted_reads_req205_agree_on_reference_cases`、完了の既存試験 | 完了の条件は変えない |
| 進捗と一覧、REQ-205 | 35 §20.3・§20.6、[20 §2.11](../function-design/20-io-product-repo.md) | `get_stocktake_progress`・`count_uncounted_items`・`list_stocktake_items` | 同上、`test_counted_reads_req205_do_not_scan_counts_per_item` | 並びとページは変えない |

## Test Plan

合成データだけを使う。新しい試験は、右端の誤りを 1 つずつ入れて失敗を確かめ、元に戻して再度通す。

- 0 の守りの試験は、前の日の既定の計数だけを持つ商品と、今日の「入れ直す」の計数だけを持つ商品の 2 つで確かめる。要求は 1 つずつ分け、どちらもまだの商品を先に並べる。
- 途中の失敗の試験は、まだの商品 2 つを渡し、2 つ目の計数の INSERT を合成 DB の一時のトリガーで失敗させる。1 つ目の計数・在庫・明細も元のままであることを見る。
- 実行計画の試験は、関数が使う SQL そのものを見る。試験の側に SQL を写さない。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 未計数を片付ける操作 | 前の日に 5 と数えた商品が、後の日の 0 で消える。まだの商品だけ先に書かれる | 新規・BIZ・negative | `test_zero_uncounted_items_req205_counted_product_rejects_whole_request` | 計数の有無の検査を外す。同じ日や既定の計数だけを見る。明細を参照しない計数まで断る |
| 同上 | 途中の保存に失敗したとき、先の商品だけが 0 になる | 新規・BIZ・negative | `test_zero_uncounted_items_req205_second_insert_failure_writes_nothing` | 商品ごとに commit する |
| 同上 | 送り直しで在庫が変わる | 新規・BIZ・状態の遷移（上の試験の中） | 同上 | 2 回目を成功にして計数を足す |
| 断られたときの回復 | 古い一覧が残り、同じ要求を繰り返す | 新規・画面 | `StocktakePage.test.tsx` の「0 の一括が断られると、古い一覧を外して読み直す」 | 「まだ数えていない」を外さない。明細を読み直さない。ほかの理由の一覧まで消す。残りがある場合と、全部が保存済みの場合の両方で見る |
| 完了・進捗・一覧 | 書き換えで数え済みの判定がずれる | 新規・DB | `test_counted_reads_req205_agree_on_reference_cases` | 明細を参照しない計数の NULL を集まりに含めて `NOT IN` が空になる（未計数の一覧と完了の読取りで見る）。商品コードで照合して別の棚卸しの計数を数える。結合に替えて計数 2 つの明細を 2 回数える |
| 進捗 | 数えるほど遅くなる | 新規・DB（実行計画） | `test_counted_reads_req205_do_not_scan_counts_per_item` | 5 つのどれかを、明細ごとに探す形へ戻す |
| 完了 | 片付けた後に終えられない | 既存 | `test_zero_uncounted_items_req205_one_tx_per_request` | 0 の計数が明細を参照しない |
