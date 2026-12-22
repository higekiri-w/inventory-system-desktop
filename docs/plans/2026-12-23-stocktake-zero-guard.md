# Plan Packet: 数えた商品を 0 の一括で上書きしない

## Workflow State

- Risk: R3
- Plan Commit: 3aa0cc353006e821c4acbfbd3d56504cf17d64f9
- Amendments: none

## Risk

Risk: R3

在庫を書く command が、どの商品に書くかを変える。選び方を誤ると、数えた在庫が 0 になるか、まだの商品が残って棚卸しを終えられなくなる。表の変更はない。

## Goal

Goal Invariant:

### 最小完了条件

`zero_uncounted_items` は、渡された商品のうち、まだ数えていないものだけを 0 にする。もう数えた商品は何も変えず、成功を返す。進捗と一覧を読むとき、明細ごとに計数の表の全体を探さないようにする。

### 失敗定義

数えた商品が 0 になる。まだの商品を 0 にできない。数えた商品が混ざると全体を断る。途中で失敗したのに一部だけ書かれる。進捗・一覧・完了の判定の結果が今と変わる。

### 非目的

画面、command の引数と戻り値の型、DB の表・索引、計数の前後の判定（SPEC-STK-CNT-D3）、完了の条件、`save_stock_count` での数え直しは変えない。「在庫なしをまとめて選ぶ」画面は足さない。

## Scope

- `src-tauri/src/biz/stocktake_service.rs`: `zero_uncounted_items` で、全ての商品の明細を確かめた後、同じ取引の中の `list_uncounted_items` を 1 回読んで明細の id の集まりにし、書く商品を 1 つずつそこから取り除く。取り除けた商品だけに書くので、数えた商品にも、要求に 2 回入った商品の 2 回目にも書かない。試験を足す。
- `src-tauri/src/db/stocktake_repo.rs`: `list_uncounted_items`・`get_stocktake_progress`・`list_stocktake_items`・`list_items_for_completion` の、明細ごとに `stock_counts` を頭から探す条件を、計数済みの明細の id の集まりとの照合に替える。集まりを読む SQL は 1 か所に置く。試験を足す。どこからも呼ばれていない `count_uncounted_items` は、その試験 `test_count_uncounted_items_req205` と一緒に消す（同じ数は `get_stocktake_progress` が返す）。
- `docs/function-design/35-biz-stocktake-service.md` の「未計数を片付ける操作」と §20.4 に、数えた商品を変えないことと戻り値の中身を書く。`20-io-product-repo.md` §2.11 の `list_stocktake_items` にある SQL の写しを、「明細を参照する計数がある」という条件に替え、`count_uncounted_items` の項を消し、`list_uncounted_items` の使い道を 0 の一括だけに直す。`docs/function-design/90-traceability.md` を作り直す。

## Acceptance Criteria

- 要求の商品のうち、進行中の棚卸しの明細を参照する計数が 1 つでもあるものには、計数を足さない。その商品の計数・在庫・明細は 1 行も変わらない。計数の値・日付・種類、要再確認かどうかは問わない。
- 同じ要求のまだの商品は、今までどおり値 0 の計数で片付く。要求に同じ商品が 2 回あっても、足す計数は 1 つ。要求に無い商品には書かない。戻り値は、今回 0 にした商品の結果だけにする。全部が数え済みなら、何も書かずに空の一覧で成功する。
- 応答を失って同じ要求を送り直しても成功し、計数も在庫も 1 回目の結果のまま変わらない。
- 明細を参照しない計数（棚卸しの外で直した数）だけがある商品は、今までどおり 0 にできる。
- 明細の無い商品と未来の日付は、今と同じ文で断り、何も書かない。書込みは 1 つの取引で行い、途中で失敗したら 1 行も残さない。
- 進捗、未計数の一覧、絞り込みのある一覧とその件数、完了の検査の結果は、今と同じ。対象は、計数なし・計数 1 つ・同じ明細に計数 2 つ以上・明細を参照しない計数だけ・別の棚卸しの計数。
- 書き換えた 4 つの読取りの実行計画に、明細ごとに `stock_counts` を頭から読む段（`CORRELATED SCALAR SUBQUERY`）が無い。3,023 明細を全部数えた合成の DB で、進捗の読取りの時間を変更の前後で測り、PR に書く。合否には使わない。

## Design Readiness

[35](../function-design/35-biz-stocktake-service.md) の操作の名と目的は「未計数を片付ける」で、[棚卸しの ADR](../adr/2026-10-16-stocktake-count-placement.md) の SPEC-STK-CNT-D6 も、未計数の商品の片付け方として 0 を挙げる。数えた商品の扱いは書かれておらず、今の実装は確かめずに 0 の計数を足す（`src-tauri/src/biz/stocktake_service.rs` の `zero_uncounted_items`）。

今の画面は、数を保存すると一覧からその商品を外すので、ふだんは数えた商品を渡さない。数の保存が済んだのに画面が応答を受け取れなかったときは、数えた商品が古い一覧に残り、「残りをまとめて 0 にする」で上書きされうる。

数えた商品が混ざったら全体を断る形は採らない。断ると、画面に案内と一覧の作り直しが要り、使う人は残りの商品を選び直すことになる（2026-12-23 に owner が組み直しを選んだ）。

画面を変えないのは、`handleZero`（`src/features/stocktake/StocktakePage.tsx`）が、成功すると戻り値に依らず、送った商品を全部「まだ数えていない」から外し、一覧と進捗を読み直すため。数えた商品もそこから外れるのが正しい。戻り値が空の場合は、既存の `StocktakePage.test.tsx` が見ている。

保存の応答を失うと、数の入力欄に保存前の在庫が残り、数え直して解けた理由も「棚卸しを確定できない理由」に残る。この 2 つは今の画面にもある。そのまま 0 の一括をすると、変更の後は結果が 2 つ変わる。数えた商品は要再確認にならないので、画面の上の一覧に「入れ直す」が出ない。確認の窓の件数より、0 にした件数が少ないことがある。どちらも、正しい数が残った結果である。応答を失ったときの見せ方は、新しい棚卸しの画面の計画で決める。

数えた商品を 0 に直すときは、今までどおり `save_stock_count` で 1 つずつ保存する。普段の操作と確認は増えない。実機で応答だけを失わせる手順は無いので、L3 は置かない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-STK-CNT-D6 の未計数を片付ける操作、REQ-205 | 35「完了」の未計数を片付ける操作、§20.4 | `zero_uncounted_items`・`list_uncounted_items` | `test_zero_uncounted_items_req205_keeps_counted_products`、`test_zero_uncounted_items_req205_second_insert_failure_writes_nothing`、既存 `test_zero_uncounted_items_req205_one_tx_per_request` | 画面は変えない |
| 完了の `uncounted`、REQ-205 | 35「完了」の表 | `list_items_for_completion` | `test_counted_reads_req205_agree_on_reference_cases`、完了の既存試験 | 完了の条件は変えない |
| 進捗と一覧、REQ-205 | 35 §20.3・§20.6、[20 §2.11](../function-design/20-io-product-repo.md) | `get_stocktake_progress`・`list_stocktake_items` | 同じ `test_counted_reads_req205_agree_on_reference_cases`、`test_counted_reads_req205_do_not_scan_counts_per_item` | 並びとページは変えない |

## Test Plan

合成データだけを使う。新しい試験は、右端の誤りを 1 つずつ入れて失敗を確かめ、元に戻して再度通す。

- 数えた商品を守る試験は、次の商品を 1 つの要求で渡す: 前の日の既定の計数だけ、前の日の「入れ直す」の計数だけ、今日の「入れ直す」の計数だけ、明細を参照しない前の日の計数だけ、計数なし（2 回入れる）。はじめの 3 つは変わらず、あとの 2 つが 0 になり、足した計数が 1 つずつで、戻り値の id がその計数と過不足なく合うことを見る。計数の無い商品をもう 1 つ用意して要求に入れず、変わらないことも見る。続けて同じ要求を送り直し、空の一覧で成功して何も変わらないことを見る。
- 途中の失敗の試験は、まだの商品 2 つを渡し、2 つ目の計数の INSERT を合成 DB の一時のトリガーで失敗させる。1 つ目の計数・在庫・明細も元のままであることを見る。
- 実行計画の試験は、関数が使う SQL そのものを見る。試験の側に SQL を写さない。`list_stocktake_items` は、件数と明細、計数済みと未計数の 4 つの SQL を全部見る。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 未計数を片付ける操作 | 前の日に 5 と数えた商品が、後の日の 0 で消える。まだの商品が残る。送り直しで在庫が変わる | 新規・BIZ・状態の遷移 | `test_zero_uncounted_items_req205_keeps_counted_products` | 計数の有無を見ずに書く。今日の計数か既定の計数だけを数え済みとみなす。要求に無い商品にも書く。2 回入った商品に 2 回書く。戻り値を空にする。明細を参照しない計数まで数え済みとみなす。数えた商品が混ざると断る |
| 同上 | 途中の保存に失敗したとき、先の商品だけが 0 になる | 新規・BIZ・negative | `test_zero_uncounted_items_req205_second_insert_failure_writes_nothing` | 商品ごとに commit する |
| 同上 | 明細の無い商品が混ざったのに一部を書く。片付けた後に終えられない | 既存 | `test_zero_uncounted_items_req205_one_tx_per_request` | 明細の確かめを書込みの後に移して commit する。0 の計数が明細を参照しない |
| 完了・進捗・一覧 | 書き換えで数え済みの判定がずれる | 新規・DB | `test_counted_reads_req205_agree_on_reference_cases` | 明細を参照しない計数の NULL を集まりに含めて `NOT IN` が空になる（未計数の一覧と完了の読取りで見る）。商品コードで照合して別の棚卸しの計数を数える。結合に替えて計数 2 つの明細を 2 回数える |
| 進捗 | 数えるほど遅くなる | 新規・DB（実行計画） | `test_counted_reads_req205_do_not_scan_counts_per_item` | 4 つの読取りのどれかを、明細ごとに探す形へ戻す |
