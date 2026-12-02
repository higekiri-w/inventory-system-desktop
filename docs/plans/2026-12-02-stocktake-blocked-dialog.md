# Plan Packet: 棚卸しの確定が拒まれたときに「確定できません」の窓を出す

wave に属さない単独の lane（起点 `70cc797f` = PR #306 の merge）。出所は PR #306 の Windows の L3 の後の owner の所感と決定（repo 外の回答台帳 TD-1002・TD-1003・TD-1004）: TD-1002 は L3-4-7 の計測で、今は「確定する」を押すと確認の窓がすぐ閉じ始め、閉じる動きの途中で初期在庫の問いが窓に足され、拒否の枠は「棚卸しを確定する」の上に残る。TD-1003 は、確定が拒まれたら「確定できません」を出して閉じるボタンを付け、理由を見てから閉じる形にしたい、閉じかけの窓に問いが足されて一瞬で消えると見逃したかもと思わせバグと誤認する、という所感。TD-1004 は #306 をそのまま merge し、続けて小さな lane で直す決定。判断の原則は D-175（使い手の操作から自然に期待する結果を正とする、TD-936）と AGENTS.md の「使い手に押しつけない（D-127）」。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「状態を持つ画面・operator の業務の流れ」に当たる: 棚卸しの確定の確認の窓（`StocktakeCompleteDialog`）の開閉と、`completion_blocked` を受けたときの画面の状態（`isConfirmOpen`・`blocked`・`baseDateAnswer`）の遷移を変える。文言・配置だけの R2 にはできない（窓が閉じる時機と、初期在庫の問いに答える道が変わる）。DB・command の DTO・BIZ の判定は変えないので R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 確認の窓で「確定する」を押すと、窓は応答が来るまで開いたまま（ボタンは押せず「確定しています」）で、閉じかけの窓に問いや理由が足される動きが無い。
- 確定が拒まれ、画面で片付ける理由（数え直し・未計数・取り込んでいない精算）があれば、同じ窓が「棚卸しを確定できません」に替わって理由を名指し、使い手が「閉じる」を押すまで閉じない。閉じると、画面の「棚卸しを確定できない理由」の欄で今までどおり片付けられる。
- 拒否の理由が初期在庫の品の選択だけなら、窓は閉じずに「確定できませんでした」と品ごとの問いを同じ窓に出し、選んで「確定する」をもう一度押せる（窓を開き直す手間が無い。下の O1）。

### 失敗定義

- 拒否の後に窓が自動で閉じる、または閉じる動きの途中で中身が変わる（TD-1002 の再発）。
- 拒否の理由を名指さずに窓が閉じる、または「閉じる」を押さずに消える（TD-1003）。
- 確定の送信中に Esc・外側のクリック・「キャンセル」で窓が閉じ、応答の後の知らせを見逃せる。
- 成功・`stocktake_not_in_progress`・`validation` の今の結果（結果画面・上部の Alert と状態の読み直し）が変わる。
- 基準日・12/31 以外の確認・初期在庫の選択の「棚卸し ID と基準日」の組への結び付け（73 UI-10-D4、TD-934・TD-935）が変わる。

### 非目的

- BIZ の `completion_blocked` の判定・`StocktakeRecovery` の形・command の wire（40・35・42）。
- 「棚卸しを確定できない理由」の欄（`CompletionBlockedPanel`）の中身と「0 にする」「入れ直す」の動き。
- 窓の中で未計数を 0 にする・数え直すなどの直す操作を足すこと（直す所は画面の欄のまま）。
- 待ちの間・失敗の後の知らせの全体の形（UI の刷新の入力 (h)・(j)）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

- S1 `src/features/stocktake/StocktakePage.tsx` の `handleCompleteConfirm`: 送信の前の `setIsConfirmOpen(false)` を消し（閉じかけの窓に問いを足す動きを置き換えで無くす）、成功・`stocktake_not_in_progress`・`validation` のときに窓を閉じる（その後の結果は今のまま）。`completion_blocked` のときは窓を開いたまま、今の `setBlocked`・初期在庫の問いの追加（`askedInitialStock`）・一覧の読み直しを行い、今の試行の拒否を窓に渡す。
- S2 同 file の `StocktakeCompleteDialog`: 「確定する」の `AlertDialogAction` は `event.preventDefault()` で押しただけでは閉じない（先例は `src/features/inventory-records/RecordCancel.tsx` の取消の確認の窓。応答を同じ窓で受ける）。送信中はボタンを押せず「確定しています」を出し、Esc・外側のクリックでも閉じない（`onOpenChange` は送信中の閉じを受けない）。
  - 今の試行の拒否に、数え直し・未計数・取り込んでいない精算のどれかがあれば、窓の中身を「棚卸しを確定できません」に替える: `AlertDialogTitle`「棚卸しを確定できません」、`AlertDialogDescription` に理由の group の名（`CompletionBlockedPanel` と同じ「数え直しが必要」「まだ数えていない」「取り込んでいない精算がある」「基準日の後に登録した初期在庫」、品のある group は件数を添える）と「閉じた後、画面の「棚卸しを確定できない理由」で片付けてください」、footer は「閉じる」（`AlertDialogCancel`）1 つ。
  - 今の試行の拒否が初期在庫の品だけなら、確認の窓の中身のまま、問いの上に destructive の `Alert`「確定できませんでした」と「下の商品を選んでから、もう一度「確定する」を押してください」を出す。footer は今の「キャンセル」「確定する」。
  - 窓を閉じた後に「棚卸しを確定する」で開き直すと、確認の窓の中身（題「棚卸しの確定」）から始まる。基準日・確認・答えは今のとおり組に結んで残る。
  - 新しい部品・hook・状態の仕組みは足さない（今の `AlertDialog`・`Alert`・`blocked` の state と、今の試行の拒否を指す最小の state で足りる）。
- S3 `src/features/stocktake/StocktakePage.test.tsx`: Test Plan の T10-B1〜B6 を `describe("T10 基準日の確認の窓（D-167）")` の続きに足す。今の test のうち「確定する」の後に欄（`region`「棚卸しを確定できない理由」）を見るもの（起票の時点で見たのは U7 の 2 本、U15、T10 の 5 本、T18。全部は `rg -n 'name: "確定する"' src/features/stocktake/StocktakePage.test.tsx` の 20 か所から実装のときに洗う）は、窓が開いたままになるので「閉じる」を押す 1 手を足す。assert は消さない。T10 の「確認と初期在庫の問い・選択は棚卸し ID と基準日の組に結び…」は、初期在庫だけの拒否で窓が閉じない形（O1）に合わせて、開き直しの手順を「同じ窓で選ぶ」に替える（組への結び付きと基準日を変えたときに外れる assert は残す）。
- S4 `src/features/stocktake/StocktakePage.suggest.test.tsx`: 確定中の lock の test（「棚卸しを確定する」→「確定する」を未解決の Promise で押す）が、窓が開いたままでも同じ lock を見ているかを実装のときに確かめ、窓の外の要素を引く assert があれば窓の中から見る形に直す（lock の assert は弱めない）。
- S5 `docs/function-design/73-ui-stocktake.md`: UI-10-D4 の「初期在庫の選択」の段落（拒否の後に窓で問う時機）、§73.4 の状態遷移の表（`completing` は窓を開いたまま、`blocked` は「確定できません」の窓を経て欄へ）、§73.7 の 3・4、§73.9 の `stocktake_guard` の行、§73.10 の文言（「棚卸しを確定できません」「閉じた後、画面の「棚卸しを確定できない理由」で片付けてください」「閉じる」「確定できませんでした」「下の商品を選んでから、もう一度「確定する」を押してください」「確定しています」）、§73.12 の T10 の行、更新履歴。設計の正本の更新は実装と同じ PR の Plan Commit の後の commit に入れる。

Non-scope: `src-tauri/**`、`src/lib/bindings.ts`、`CompletionBlockedPanel` の中身、`docs/backlog.md`・`Plans.md`（関門ではない。UI の刷新の入力の (h)・(j) は待ちの間の知らせ・失敗の後の止め方の全体の話で、この窓の話は無いので 1 句を足さない。`rg -n '確定できません|TD-1003|TD-1002' docs/backlog.md` は 0 件、2026-12-02）、`docs/design-system/02-component-catalog.md`（⑧ の「open=false への経路は onConfirm と onCancel」は RecordCancel と同じく応答を同じ窓で受ける例外で、catalog の書き換えは要らないと見る。計画の review の問いに入れる）。

## Acceptance Criteria

- AC1: T10-B1〜B6 と、S3 で手順を直した今の test が `npm test -- src/features/stocktake` で全 PASS。
- AC2: `rg -n 'setIsConfirmOpen\(false\)' src/features/stocktake/StocktakePage.tsx` の一致が `handleCompleteConfirm` の送信（`mutateAsync`）より前に無い（閉じかけの窓に問いを足す動きの削除の検査）。
- AC3: `npm run typecheck`・`npm run lint`・`npx prettier --check` が対象の file で通る。
- AC4: 73 の S5 の節が実装の文言・遷移と一致し、`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-02-stocktake-blocked-dialog.md` が ERROR なし、`bash scripts/check-workflow-git.sh` が OK。
- AC5: `## L3` の L3-1・L3-2 が owner の PASS（Windows の native build で 1 回、helper の manual の record）。

## Design Readiness

- 引用する設計正本（節まで）: 73 UI-10-D4・§73.4 の状態遷移・§73.7・§73.9・§73.10・§73.12・§73.13 の L3-4、`docs/design-system/02-component-catalog.md` の ⑧ Dialog / 確認（状態・アクセシビリティ）、D-167（基準日の packet `2026-11-24-stocktake-base-date.md` の T10・L3-4）、D-175、AGENTS.md「使い手に押しつけない（D-127）」。
- 必要な設計成果物: 73 の S5 の節（updated in this PR）。BIZ・command・DB の正本は変えない（existing sufficient）。
- plan にしかない durable な判断の昇格先: 「確定の応答は確認の窓で受け、画面で片付ける理由があれば窓を『確定できません』に替えて閉じるボタンで閉じる」は 73 UI-10-D4 へ。decision-log の番号は要らないと見る（画面 1 つの局所の判断で、子の ID の UI-10-D4 で足りる）。
- 前提・制約と延期した design gap: Radix の `AlertDialogAction` は押すと閉じ、`event.preventDefault()` で閉じない（repo の先例 4 か所: `RecordCancel.tsx`・`SharedJanCustomCodeDialog.tsx`・`DailyReportImportPage.tsx`・`BackupRestorePage.tsx`。`rg -n -A8 'AlertDialogAction' src --include='*.tsx' | rg preventDefault`、2026-12-02）。閉じた後の focus は Radix の既定で「棚卸しを確定する」へ戻り、欄はその上にある。
- 絶対保証の例外と抜け道: 「送信中は窓が閉じない」は Esc・外側のクリック・「キャンセル」の 3 経路を T10-B2 で見る。アプリの窓ごと閉じる・画面を離れる経路は今のまま（応答は後で着き、`completedResult` か欄に出る）。
- owner に決めてもらう事項: なし（O1 は owner が A に決めた。TD-1005、2026-12-02）。
- 判定: ready。

### O1: 拒否の理由が初期在庫の品の選択だけのとき

操作は「基準日を選んで「確定する」を押し、基準日の後に登録した初期在庫の品があって拒まれる」。今は窓が閉じかけの間に問いが足されて閉じ、欄に「「棚卸しを確定する」で商品ごとに選んでください」が出て、使い手は窓を開き直して選ぶ（TD-1002）。

- A（推奨）: 窓は閉じず、「確定できませんでした」と品ごとの問いが同じ窓に出て、選んで「確定する」をもう一度押す。押した操作の続きがその場で済み、開き直しの 1 手が無くなる（D-175）。閉じるボタンは今の「キャンセル」で、押せば窓が閉じて欄に今の文が残る。
- B: ほかの理由と同じく「棚卸しを確定できません」の窓に替えて「閉じる」だけを出し、閉じた後に開き直して選ぶ（TD-1003 の形を全部の理由でそろえる。開き直しの 1 手は今のまま残る）。

A は TD-934 で決めた「窓で品ごとに選ぶ」を変えず、選ぶ時機だけを早める。B は TD-1003 の文面どおり。A の「キャンセル」が TD-1003 の閉じるボタンに当たるかは owner の読みで、code ではまだ確かめていない。

決定: A（owner、TD-1005、2026-12-02）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-10-D4（確定は常に確認の窓、初期在庫の選択と組への結び付き） | 73 UI-10-D4 | S1・S2・S5 | T10-B3・T10-B5、今の T10 | L3-2 |
| 状態遷移 `confirming_complete`・`completing`・`blocked` | 73 §73.4 | S1・S2・S5 | T10-B1・T10-B2・T10-B5 | L3-1 |
| 確定フロー 3（送信中は全操作 disabled）・4（理由ごとの欄） | 73 §73.7 | S1・S2・S5 | T10-B1・T10-B2・T10-B4、今の U7 | L3-1 |
| `stocktake_guard` の回復、`stocktake_not_in_progress`・`validation` の回復 | 73 §73.9 | S1・S5 | T10-B1・T10-B6、今の T18 | 非対象（再現しにくい経路は自動 test。§73.13） |
| 文言 | 73 §73.10 | S2・S5 | T10-B1・T10-B3 | L3-1・L3-2 |
| テスト設計の起点 | 73 §73.12 | S3・S5 | 本表 | 非対象 |
| Dialog の開閉と a11y（Title + Description、Esc の扱い） | catalog ⑧ | S2 | T10-B1・T10-B2 | L3-1 |
| D-175・D-127（使い手に押しつけない） | AGENTS.md Working Rules、decision-log D-175 | S2（O1） | T10-B3 | L3-2 |
| `completion_blocked` の判定と wire | 40・35・42 | 変えない | 非対象（今の Rust の test） | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| §73.7 の 4・§73.10 | 拒否の後に窓が閉じる・理由を名指さない | component | T10-B1 画面で片付ける理由の拒否は窓を「棚卸しを確定できません」に替え、「閉じる」で閉じると欄が出る | 送信の前の `setIsConfirmOpen(false)` を戻す・拒否で窓を閉じる・題か group の名を出さない・「確定する」を残す |
| §73.7 の 3・catalog ⑧ | 送信中に窓が閉じて応答を見逃す | component | T10-B2 送信中は窓が開いたままで、Esc・外側のクリック・「キャンセル」で閉じず、成功で結果画面へ | `preventDefault` を外す・`onOpenChange` の送信中の guard を外す |
| UI-10-D4（O1 の A） | 初期在庫だけの拒否で開き直しが要る | component | T10-B3 初期在庫だけの拒否は同じ窓に「確定できませんでした」と問いを出し、選んで押すと選択が送られる | 初期在庫だけの拒否で窓を閉じる・「確定できません」の窓に替える・問いを出さない |
| §73.7 の 4 | 混ざった拒否で初期在庫の理由が落ちる | component | T10-B4 数え直し・未計数と初期在庫が混ざった拒否は「確定できません」の窓に両方の group の名が出て、閉じて開き直すと問いが出る | 初期在庫の group を窓の理由から外す・`askedInitialStock` を足さない |
| §73.4 | 開き直しで前の拒否の窓が出る | component | T10-B5 「閉じる」の後に開き直すと題は「棚卸しの確定」で、基準日・確認は残る | 今の試行の拒否を閉じても消さない・開き直しで答えを消す |
| §73.9 | 成功以外の失敗で窓が開いたまま残る | component | T10-B6 `validation` は窓を閉じて上部の Alert に文を出す（`stocktake_not_in_progress` は今の T18 で窓が閉じることを足して見る） | 失敗の経路で窓を閉じない |

状態の遷移: 窓を開く → 送信中（窓は開いたまま、押せない、閉じない。T10-B2）→ 成功（結果画面。T10-B2）／拒否で画面の理由あり（「確定できません」の窓 → 閉じる → 欄。T10-B1・B4）／拒否で初期在庫だけ（同じ窓で問い → 選ぶ → 再送信。T10-B3）／`validation`・`stocktake_not_in_progress`（窓を閉じて今の回復。T10-B6・T18）→ 開き直し（確認の窓から。T10-B5）。mutation の注入: 実装に送信の前の `setIsConfirmOpen(false)` を戻すと T10-B1・B3 が red、`onOpenChange` の guard を外すと T10-B2 が red になることを確かめる。

## L3

Windows の native build で 1 回（`docs/DEV_WORKFLOW.md` の L3 Eligibility: 窓の閉じる動きの途中で中身が変わる見え方〈TD-1002〉は native の描画でしか見られず、新しい tool も故障注入も要らない。用意は画面の操作だけで、取り込む file は D-167 の packet の L3 と同じ店の SD の精算）。

- L3-1 棚卸しの画面 / 数えていない品を残したまま「棚卸しを確定する」を押し、基準日を選んで「確定する」を押す / 窓は閉じずに「棚卸しを確定できません」に替わり、「まだ数えていない」と件数（精算が足りなければ「取り込んでいない精算がある」も）が出て、ボタンは「閉じる」だけ。「閉じる」を押すまで窓は残り、押すと画面に「棚卸しを確定できない理由」の欄が見える。押した直後に中身が一瞬だけ変わって消える動きが無い。
- L3-2 棚卸しの画面 / D-167 の packet の L3-4 と同じ用意（基準日の精算まで取り込み、ほかの品を数え終え、初期在庫つきの商品 B を今日登録して数える）で、基準日を昨日にして「確定する」を押す / 窓は閉じず、同じ窓に「確定できませんでした」と B の問いが出る。B を選んで「確定する」を押すと確定し、結果画面に基準日が出る（O1 が B に決まれば、合格基準を「「棚卸しを確定できません」の窓に B が出て、閉じて開き直すと B の問いがある」に替える）。
