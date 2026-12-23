# Plan Packet: 棚卸しで、同じ JAN の色違いを選んでから数える

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: Tauri の command を 1 つ足し、状態を持つ画面と、数を付ける相手の決め方を変える（`docs/DEV_WORKFLOW.md` の Risk Tiers）。違う色に数が付くと、在庫と年末の評価額が狂う。DB の表・migration・保存済みのデータの書換えは無いので、R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 赤と青が同じ JAN を持つとき、その JAN を読むと両方が候補に出る。選んだ色にだけ数が付く。
- 1 色だけの商品は、今と同じ「読む → 数 → Enter」で数えられ、操作は増えない。
- 完了済みの棚卸しに数を入れようとしたら、完了済みだと分かる文が出る。

### 失敗定義

- 同じ JAN の品を、アプリが黙って 1 つに決める。選んだ品と違う品の数量欄が開く。
- 「今の数を入れる」で保存した数が、進行中の棚卸しの明細に付かない。
- 次の品を探し始めたのに、前の品の数量欄が残っていて保存できる。次に読んだ番号が、前の文字の後ろにつながる。

### 非目的

- 在庫整合性検証での番号の診断（36 §21）、売上の取込み・返品・PLU、復元の後の直し方。
- 画面の見た目の作り直し（D-196）、候補の表への列の追加、棚の順に並べること。
- 商品名の検索が 1 件に絞れたときに自動で選ぶ動き（UI-10-D2）と、該当なしの文。今のまま残す。

## 操作の表

| 操作 | 今の結果 | 直した後の結果 |
|---|---|---|
| 1 色だけの商品の JAN か店内コードを読む | 数量欄が開き、そこへ入力の位置が移る | 同じ |
| 赤と青に共通の JAN を読む | 明細 ID の小さい色の数量欄が黙って開く | 候補の表に赤と青が出る。「選択」を押すと、その色の数量欄が開く |
| 候補から赤を選ぶ（赤の商品コードが共通の JAN と同じ） | 青の数量欄が開くことがある | 赤の数量欄が開く |
| 赤だけに付いた店内コードを読む（赤の商品コードが共通の JAN と同じ） | 青の数量欄が開くことがある | 赤の数量欄が開く |
| 赤の「今の数を入れる」から保存する | 在庫は変わるが、棚卸しでは未計数のまま残ることがある | 赤の明細に数が付く |
| 赤の数量欄に数を打ち、保存せずに次を探して候補が出る | 赤の数量欄が残り、保存できる | 探し始めた時点で赤の数量欄が閉じる。打った数は保存しない（次が 1 件に決まるときに消えるのは、今と同じ） |
| 候補が出たまま、次の番号を読む | 前の文字の後ろにつながり、見つからない | 前の文字と置き換わり、次の番号だけを探す |
| 割当の合わない店内コードを読む（控えを戻した後に起こりうる） | 番号を持つ品が黙って開くか、対象に無いと出る | 数量欄を開かず、理由と直し方を出す。商品名で探せば数えられる |
| 完了済みの棚卸しに数を保存する | 「この明細は別の商品です」 | 「この棚卸しは既に完了しています」と出て、画面が今の状態に替わる |
| 完了済みの棚卸しで「0 にする」 | 「この商品は棚卸しの対象にありません: {商品コード}」 | 同上 |

## Scope

### S1 番号から数える品を引く（BIZ・CMD）

- `src-tauri/src/biz/stocktake_service.rs` に `lookup_stocktake_items(conn, stocktake_id, number) -> Result<Vec<StocktakeItemDetail>, BizError>` を足す。順番は次のとおり。
  1. 今ある `instore_code::find_products_by_sales_number` で、店内コード、元 JAN の順に商品を引く。
  2. 番号でどの商品にも当たらないときだけ、同じ値を商品コードの完全一致で引く（TD-1548）。
  3. 当たった商品ごとに `find_stocktake_item` で明細を引く。1 件でも複数でも、当たった分を全部返す。
- 割当が合わないとき（`SalesNumberLookup::Refused`）は `BizError::ValidationFailed` を返し、JAN や商品名の検索へ進めない。文は「店内コード {番号} の割当が合わないため、数える品を決められません（{品名。商品が無ければ商品コード}: {原因}）。控えを戻した後なら「バックアップ・復元」の画面で確かめてください。商品名で探せば数えられます」。原因は `AssignmentRefusalReason` の 3 つを 1 か所で文にする。画面は文で分岐しない。
- `src-tauri/src/db/stocktake_repo.rs` の `find_stocktake_item_by_code` は、商品コードの完全一致だけにする（JAN の条件・`ORDER BY`・`LIMIT` を消す）。`find_stocktake_item` は、選び終えた商品コードから明細を引く入口として残す。
- `src-tauri/src/cmd/stocktake_cmd.rs` に薄い `lookup_stocktake_items`、`src-tauri/src/lib.rs` の 2 つの一覧に登録、`src/lib/bindings.ts` を生成し直す。DTO は足さない。
- `src-tauri/src/biz/instore_code.rs` と `src-tauri/src/db/product_repo.rs` の `find_by_instore_code` から、使い始めて要らなくなる `expect(dead_code)` を消す。

### S2 完了済みの棚卸しへの保存（BIZ）

- `save_stock_count` は、明細の商品が違えば今の `ValidationFailed`、同じなら今ある `in_progress_stocktake` で確かめて `StocktakeNotInProgress` を返す。
- `zero_uncounted_items` は、同じ TX の頭で `in_progress_stocktake` を呼ぶ。進行中の棚卸しに無い商品の拒否は今のまま。
- 画面は変えない。`src/features/stocktake/StocktakePage.tsx` は、数の保存でも「0 にする」でも `stocktake_not_in_progress` を受けて状態を読み直す分岐を既に持つ。

### S3 検索欄と候補（UI）

- `src/features/stocktake/StocktakePage.tsx` の `resolveItem` は、最初に `lookup_stocktake_items` を呼ぶ。1 件なら数量欄へ、2 件以上なら今ある候補の表へ、0 件なら今の商品名の検索へ進む。候補・入力中の候補・商品名の検索の 1 件・直リンクは、今のまま `find_stocktake_item` に商品コードを渡す。探している間の「対象を確認」の表示も保つ。
- 探し始めた時点（Enter・「対象を確認」・数字の変換の確定・候補の選択）で、前の品の数量欄を閉じる。検索欄から探したときは、入力の位置を検索欄に置き、今の文字を選んだ状態にする。応答を待ってから消すと、待つ間に読んだ番号まで消えるので、応答の前に行う。
- 前の品の欄が残らなくなるので、保存の応答と欄の品を比べる `selectedCodeRef` を `StocktakeCountEntry` から消す。「今の数を入れる」の欄の照合は残す。
- 候補の案内「候補から商品を選んでください」に `role="status"` を付ける。入力の位置が検索欄に残るので、画面を読み上げる道具にも候補が出たことを伝えるため。

### S4 設計正本

- 35: 冒頭の「計数の保存」「完了」、§20.4 の読取りと処理ステップ、§20.10。42: `find_stocktake_item`、新しい command、CMD-10 の一覧。73: 冒頭の「実装待ち」、UI-10-D2・D8・D11、§73.4・§73.5・§73.8〜§73.10・§73.12・§73.13。20 §2.11 は今の文で足りるかを確かめる。
- `docs/decision-log.md` の D-188 に、引く順番（TD-1548）を追決定として足す。`docs/SCREEN_DESIGN.md` の棚卸し画面、`docs/architecture/cmd-task-specs.md` の CMD-10 に反映する。`docs/Plans.md` の関門 21 から「棚卸しでの品の選択」を外し、`docs/backlog.md` の `instore-code-d188` の ③ から棚卸しの品の選択を外す。`docs/function-design/90-traceability.md` は生成し直す。

### 先に入った変更との重なり

- PR #428（main `1937ba7f`）は、完了済みの棚卸しへの数の保存と「0 にする」を `ValidationFailed` と書いた。S2 はこれを `StocktakeNotInProgress` に戻すので、35 §20.10、73 の UI-10-D8・§73.8 の「計数の保存」の行・§73.9 の `stocktake_not_in_progress` と `validation` の行・§73.12 の T13 の注記を書き直す。35 §20.4、42 の `find_stocktake_item`、73 冒頭の「（D-188。実装待ち）」と、42 の「今の code は」の段落も外す。実装は #428 を含む main に同期してから始める。
- PR #423 も `src-tauri/src/lib.rs`・`src-tauri/src/db/product_repo.rs`・`src/lib/bindings.ts`・`docs/function-design/90-traceability.md`・`docs/SCREEN_DESIGN.md` に触れる。この lane が触るのは棚卸しの登録の行と `find_by_instore_code` の属性の行だけ。生成物は、後に入る側が作り直す。

## Acceptance Criteria

- AC1: `lookup_stocktake_items` は、赤（商品コード＝JAN）と、後から色を足した青で、共通の JAN なら 2 件、それぞれの店内コードは 1 件、どこにも無い番号は 0 件を返す。廃番の色も候補に入る。
- AC2: 番号 X が A の商品コードで B の JAN でもあるとき、X を読むと B だけを返す（TD-1548）。A の商品コードを指定した `find_stocktake_item` は A を返す。
- AC3: 割当の合わない店内コードは `ValidationFailed` で拒む。同じ番号を JAN に持つ別の品を返さず、画面は商品名の検索を呼ばない。同じ品を商品コードで指定すれば明細を返す。
- AC4: 候補を選ぶまで数量欄は無く、`save_stock_count` を呼べない。選んで保存した要求の `product_code` と `stocktake_item_id` は選んだ品のもの。直リンクからの保存でも同じ。
- AC5: 候補が出た後も入力の位置は検索欄（`stocktake-code`）にあり、続けて打った番号だけで次を探す。1 色だけの商品で、入力の位置の移り方（検索欄 → 数量欄 → 検索欄）は変わらない。
- AC6: 完了済みの棚卸しへの保存と「0 にする」は `StocktakeNotInProgress` を返し、何も書かない。別の商品の明細は今の拒否のまま。
- AC7: 下の Test Plan と、`docs/DEV_WORKFLOW.md` の Verification Gates の Docs・Active plan packet・Rust・Tauri command DTOs・Frontend・Traceability が exit 0。`npm run lint` は 0 errors で、新しい WARN なし。`src-tauri/tests/design_compliance_test.rs` の許可の一覧は増やさず、35 と 42 の code block に署名を書いて通す。

## Design Readiness

判定: ready。

**再現**: main `8a4c3efb` の写しで、アプリの登録の処理（色の追加）を使って赤と青を作り、失敗定義の誤りが全部起きることを試験で確かめた。同じ写しで S1〜S3 を試作し、同じ操作が直ることと、下の「直す既存の試験」のほかに落ちる棚卸しの試験が無いことも確かめた。試作は branch に入れていない。

**決めたことと、採らなかった形**

- 1 件か複数かは BIZ が決め、画面は返った件数で進むだけにする。35 §20.4・42・73 §73.5 は、棚卸しの読取りが候補と割当の不一致を返すと既に決めている。入庫の `lookup_product_number` を画面から呼ぶ形は、command を足さずに済む。しかし、割当の合わない番号でも商品を返すので、71 §71.7 の手順 6a の「欠落・不一致は計数に渡さない」を破る。また、番号と商品コードを一度に引くので、TD-1548 の順番を画面が作り直すことになる。
- 番号が A の商品コードで B の JAN でもあるときは、TD-1548 の文のとおり B に決まる。商品コードは「番号で見つからなければ」引くものだからだ。A は、入力中の候補か商品名の検索から選べる。両方を候補に出す形は決定と違い、JAN を読んだときの操作が増えるので採らない。
- `find_stocktake_item` に種別の引数と、結果の種類を表す型を足す形（#395）は採らない。番号から引く口と、選び終えた商品コードから引く口を分ければ、今ある型だけで足りる。
- 候補の表に「取り消す」は置かない。73 UI-10-D11 は「取消で検索欄に戻す」と書くが、入力の位置は検索欄から動かず、次を読めば候補は消える。取り消すための操作が要らない。73 の文もそう書き直す。使い手に見える違いなので、計画の固定の前に、上の操作の表と一緒に owner に見せる。
- 番号を読んだ後に検索欄を空にする形は採らない。商品名で探したときに、打った語を直せなくなる。文字を選んだ状態にすれば、次の読取りは置き換わり、打ち直しもできる。

**直す既存の試験**（どれも、設計正本と違う今の動きを正しい結果にしている）

- `test_find_stocktake_item_by_code_req205_same_jan_returns_lowest_item_id` と `test_find_stocktake_item_by_code_req205_jan_code_match`: 20 §2.11 と違う。別の品の JAN では引けないことを見る試験に替える。JAN で引く確かめは `lookup_stocktake_items` の試験へ移す。
- `test_find_stocktake_item_req205_passes_through_repo_result` と `test_find_stocktake_item_req205_cmd_calls_command_and_returns_some`: 渡す値を商品コードに替える。`test_stocktake_cmd_req205_new_commands_registered` は一覧に 1 つ足す。
- `test_save_stock_count_req205_rejects_mismatched_stocktake_item`: 完了済みの明細の期待だけを `StocktakeNotInProgress` に替える。
- `StocktakePage.test.tsx` の SC1: 候補の表と前の品の数量欄が並ぶ状態を期待している。候補が出ている間は primary が無く、選んだ後は「数を保存」の 1 つ、に替える。
- 同じ file の「U1 late save response for product A keeps product B's field」: B を探し始めた時点で A の欄が閉じ、A を保存できないことを見る試験に替える。守る結果（A の保存が B の欄を消さない）は変えない。
- ほかの画面の試験は、検索欄から探すときの mock を `lookupStocktakeItems` に替えるだけで、期待は変えない。

**残る限界**: 番号の割当が正しいかは、採番表と商品の記録だけで判断する。現物に違う紙が貼られていても、アプリには分からない。そのため、数量欄の品名を保存の前に見る。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-205 / D-188・TD-1548 | 35 §20.4、20 §2.11、42 `find_stocktake_item` | S1 | T1〜T4・T10 | L3-1・L3-2 |
| BIZ-01-D6 | 30 §4.3、71 §71.7 手順 6a | S1（読むだけ） | T3・T7 | 発番・復元は非対象 |
| SPEC-STK-CNT-D5・D6 | 35「計数の保存」「完了」、§20.10 | S2 | T5・T6 | 完了の条件と評価額は非対象 |
| UI-10-D2 | 73 §73.5、§73.9 | S1・S3 | T7・T8、既存 T21・T22・T23 | L3-1・L3-2 |
| UI-10-D8 | 73 §73.8・§73.9 | S2 | T5・T6、既存 T13 | L3 で起こせない |
| UI-10-D11 | 73 §73.5 | S3 | T8・T9、既存 T17 | L3-1 |
| UI-10-D12・SPEC-SUGGEST-D1・D2・D8・D10 | 73、catalog ⑮ | S3（入力中の候補の後は今の経路） | 既存 W5/W7・W8・W12・W17 | 変えない |
| UI-10-D13 | 73 §73.6 | 廃番の印は候補の表に残る | 既存 SC6・SC9 | 変えない |
| 「今の数を入れる」 | 73 冒頭の表 | S1 | T4、既存 U9 | 閉じ方・戻り先は変えない |
| D-052 | 73 §73.11 | 読取りの追加だけ | 既存 U15 | 変えない |
| UI-10-D1・D3〜D7・D9・D10 | 73 | 触らない | 既存 | 非対象 |

## Test Plan

試験には REQ-205 と契約の ID を付ける。Rust は合成した SQLite、画面は mock した command で流す。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 35 §20.4 | 共通の JAN を 1 色に決める | Rust | T1 `test_lookup_stocktake_items_req205_shared_jan_returns_every_color` | 先頭の 1 件だけ返す、廃番を落とす、店内コードで 2 件返す |
| TD-1548 | 順番が違う | Rust | T2 `test_lookup_stocktake_items_req205_number_before_product_code` | 商品コードを先に引く、和集合で返す、番号に当たらない商品コードを引かない |
| 71 §71.7 | 割当の合わない品を渡す | Rust・negative | T3 `test_lookup_stocktake_items_req205_refuses_mismatched_assignment` | 3 つの原因のどれかで品を返す、JAN で救済する、空を返す |
| 20 §2.11 | 選んだ品と違う品を返す | Rust | T4 `test_find_stocktake_item_req205_matches_product_code_only` | JAN の条件を戻す。赤の明細 ID で保存した後、赤が未計数に残る |
| 35「計数の保存」 | 完了済みを別の商品と言う | Rust・negative | T5 `test_save_stock_count_req205_completed_stocktake_is_not_in_progress` | 判定を 1 つに戻す、拒否の前に計数を書く |
| 35「完了」 | 完了済みを対象外と言う | Rust・negative | T6 `test_zero_uncounted_items_req205_completed_stocktake_is_not_in_progress` | 状態を見ない、拒否の前に計数を書く |
| 73 §73.5 | 未選択で数える、別の品へ進む | component・状態の遷移 | T7 「共有の JAN は候補から選ぶまで数量欄を出さない」「割当の合わない番号では商品名の検索へ進まない」 | 複数件の先頭を選ぶ、失敗を 0 件として扱う。選ぶ → 保存 → 同じ JAN を再び読む、と失敗 → 読み直しも通す |
| UI-10-D11 | 前の品の欄が残る | component・状態の遷移 | T8 「次を探し始めたら前の品の数量欄を閉じる」 | 探し始めに欄を閉じる行を消す。応答待ち・候補あり・該当なし・失敗の 4 つで見る |
| UI-10-D11 | 番号がつながる | component | T9 「候補が出たまま次を読むと次の番号だけを探す」 | 文字を選ぶ行を消す、応答の後に選ぶ（応答を待たせたまま次を打つ場合も見る） |
| CMD-10 | 登録・型の食い違い | Rust・生成 | T10 `test_lookup_stocktake_items_req205_cmd_returns_list_and_validation_error` | 登録の片方を忘れる、拒否を `internal` で返す |

T1〜T9 は、実装の前に red を確かめる。実装の後は、「Would fail if」の最初の変更を 1 つずつ入れて red になることを確かめてから戻す。遅い応答は既存の U1（late search response）、再訪と直リンクの読み直しは既存の U9、保存後の一覧の更新は既存の U15 と T15 が見る。再起動で残る状態は増えない。

## L3

Windows の開発用のアプリで、合成した商品だけを使って確かめる。担当者は先に、同じ JAN の「赤」と「青」（青は商品登録の画面から色を足す）と、JAN の違う商品を 1 つ用意する。バーコードを読む機器があればそれで、無ければ番号を打って Enter を押す。

| # | 画面・操作 | 合格の見え方 |
|---|---|---|
| L3-1 | 「棚卸し」を開き、進行中でなければ「棚卸しを開始する」を押す。「商品を検索・スキャン」の欄で赤と青の共通の JAN を読む。そのままマウスに触らず、JAN の違う商品を読む | 1 回目で「候補から商品を選んでください」の下に赤と青が並び、「実際の数」の欄は出ない。2 回目で候補が消え、2 つ目の商品の名前と「実際の数」の欄が出て、入力の位置がそこへ移る |
| L3-2 | 共通の JAN をもう一度読み、赤の行の「選択」を押す。数を打って Enter を押す | 「実際の数」の左に赤の名前が出る。保存すると「{赤の名前} を {数}（{日付}）で保存しました」と出て、入力の位置が検索欄へ戻る。下の一覧で赤の行の「最終カウント」に今日の日付が入り、青の行は「—」のまま |
| L3-3 | 日本語入力を入れたまま、検索欄に共通の JAN を全角の数字で打って確定する。続けて JAN の違う商品の番号を同じように打って確定する | 1 回目は候補が 1 度だけ出る。2 回目は 2 つ目の商品の「実際の数」の欄が出て、番号がつながらない |

割当の合わない番号と、完了済みの棚卸しへの保存は、DB の細工が要るので L3 に入れず、T3・T5・T6 で見る。
