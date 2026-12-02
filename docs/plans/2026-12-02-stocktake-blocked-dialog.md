# Plan Packet: 棚卸しの確定が拒まれたときに「確定できません」の窓を出す

wave に属さない単独の lane（起点 `70cc797f` = PR #306 の merge）。出所は PR #306 の Windows の L3 の後の owner の所感と決定（repo 外の回答台帳 TD-1002・TD-1003・TD-1004）: TD-1002 は L3-4-7 の計測で、今は「確定する」を押すと確認の窓がすぐ閉じ始め、閉じる動きの途中で初期在庫の問いが窓に足され、拒否の枠は「棚卸しを確定する」の上に残る。TD-1003 は、確定が拒まれたら「確定できません」を出して閉じるボタンを付け、理由を見てから閉じる形にしたい、閉じかけの窓に問いが足されて一瞬で消えると見逃したかもと思わせバグと誤認する、という所感。TD-1004 は #306 をそのまま merge し、続けて小さな lane で直す決定。判断の原則は D-175（使い手の操作から自然に期待する結果を正とする、TD-936）と AGENTS.md の「使い手に押しつけない（D-127）」。

## Workflow State

- Risk: R3
- Plan Commit: 2635020af9b28f27b631edfc69afd770746e0536
- Amendments: d2f6f99faedf3e3c81c5ed48c4eab44b7a097121

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R3 の「状態を持つ画面・operator の業務の流れ」に当たる: 棚卸しの確定の確認の窓（`StocktakeCompleteDialog`）の開閉と、`completion_blocked` を受けたときの画面の状態（`isConfirmOpen`・`blocked`・`baseDateAnswer`）の遷移を変える。文言・配置だけの R2 にはできない（窓が閉じる時機と、初期在庫の問いに答える道が変わる）。DB・command の DTO・BIZ の判定は変えないので R4 には当たらない。

## Goal

Goal Invariant:

### 最小完了条件

- 確認の窓で「確定する」を押すと、窓は応答が来るまで開いたまま（ボタンは押せず「確定しています」）で、閉じかけの窓に問いや理由が足される動きが無い。
- 確定が拒まれ、画面で片付ける理由（数え直し・未計数・取り込んでいない精算）があれば、同じ窓が「棚卸しを確定できません」に替わって理由を名指し、使い手が「閉じる」を押すか Esc を押すまで閉じない（TD-1006）。閉じると focus が画面の「棚卸しを確定できない理由」の欄の見出しへ移り、欄で今までどおり片付けられる。
- 拒否の理由が初期在庫の品の選択だけなら、窓は閉じずに「確定できませんでした」と品ごとの問いを同じ窓に出し、選んで「確定する」をもう一度押せる（窓を開き直す手間が無い。下の O1）。

### 失敗定義

- 拒否の後に窓が自動で閉じる、または閉じる動きの途中で中身が変わる（TD-1002 の再発）。
- 拒否の理由を名指さずに窓が閉じる、または「閉じる」・Esc の前に消える（TD-1003）。
- 確定の送信中に Esc・外側のクリック・「キャンセル」で窓が閉じ、応答の後の知らせを見逃せる。
- `completion_blocked` 以外の応答（成功・`stocktake_not_in_progress`・`validation`・未知の `stocktake_recovery.code`・db・internal ほかの kind）の後に窓が開いたまま残る、または今の結果（結果画面・上部の Alert と状態・一覧の読み直し）が変わる。
- 基準日・12/31 以外の確認・初期在庫の選択の「棚卸し ID と基準日」の組への結び付け（73 UI-10-D4、TD-934・TD-935）が変わる。

### 非目的

- BIZ の `completion_blocked` の判定・`StocktakeRecovery` の形・command の wire（40・35・42）。
- 「棚卸しを確定できない理由」の欄（`CompletionBlockedPanel`）の中身と「0 にする」「入れ直す」の動き（S2 の group の列の共有は表示を変えない整え）。
- 窓の中で未計数を 0 にする・数え直すなどの直す操作を足すこと（直す所は画面の欄のまま）。
- 待ちの間・失敗の後の知らせの全体の形（UI の刷新の入力 (h)・(j)）。
- 成功と `completion_blocked` 以外の失敗の後の focus（今も `body`。結果の見出し・上部の Alert へ移す案は採らない）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

- S1 `src/features/stocktake/StocktakePage.tsx` の `handleCompleteConfirm` と画面の本体:
  - 送信の前の `setIsConfirmOpen(false)` を消す（閉じかけの窓に問いを足す動きを置き換えで無くす）。
  - `completion_blocked` 以外の応答では全部窓を閉じ、その後は今の結果に戻る: 成功（結果画面）、`stocktake_not_in_progress`（上部の Alert と状態の読み直し）、`validation`・未知の `stocktake_recovery.code`・その他の kind（db・internal 等。最後の catch の上部の Alert と一覧の読み直し）。
  - `completion_blocked` のときは窓を開いたまま、今の `setBlocked`・初期在庫の問いの追加（`askedInitialStock`）・一覧の読み直しを行い、今の試行が拒まれた旗（1 つ）を立てる。窓の中身は今の `blocked` とこの旗から導き、拒否の写しは持たない。旗は窓を開く（「棚卸しを確定する」の `onClick`）・送り直す・基準日を変える、のどれかで外す。窓を閉じる（「閉じる」・「キャンセル」・Esc）では外さない（`src/components/ui/alert-dialog.tsx:53` の閉じる動き〈200ms〉の間も中身は今の props で描かれるので、閉じた瞬間に外すと閉じかけの窓が「棚卸しの確定」に戻る。TD-1002 の失敗定義）。
  - 画面側の `<p role="status">確定しています</p>` と「棚卸しを確定する」の spinner（`StocktakePage.tsx:741`・`746-750`）は、送信中は窓の裏で見えないので消し、送信中の知らせは窓の中の「確定しています」に置き換える。
  - 「棚卸しを確定できない理由」の欄の見出し（今の `h2`）に ref と `tabIndex={-1}` を付け、窓を閉じた後、欄が出ていれば focus の先にする（「棚卸しを確定する」は `AlertDialogTrigger` でないので、Radix は閉じた後の focus を戻さず `body` に落ちる。round 1 の Codex の実測）。
- S2 同 file の `StocktakeCompleteDialog` と理由の group の列:
  - 先に別の commit（振舞いを変えない整え）で、`CompletionBlockedPanel` が持つ理由の group の分け方を純関数 1 つに出し、group の列（理由の分類・名・対象品）を窓と欄の両方がそこから引く。名は「数え直しが必要」「まだ数えていない」「取り込んでいない精算がある」「基準日の後に登録した初期在庫」。窓は品のある group に件数を添える（「取り込んでいない精算がある」は品があっても件数を添えない。TD-1007）。欄の表示は変えない。
  - 窓の出し分けは次の式で決める: 画面で片付ける理由がある ⇔ `recheck`・`uncounted`・`settlement_pending` のどれかの target があるか、`recovery.settlement_pending !== null`。どれも無く `initial_stock_after_base_date` の target があれば初期在庫だけ。
  - 「確定する」の `AlertDialogAction` は `event.preventDefault()` で押しただけでは閉じない（先例は `src/features/inventory-records/RecordCancel.tsx` の取消の確認の窓。応答を同じ窓で受ける）。送信中はボタンを押せず窓の中に「確定しています」を出し、「キャンセル」は disabled。送信中の Esc は `AlertDialogContent` の `onEscapeKeyDown` で止める（catalog ⑧・DSR-20 の硬化）。画面の本体が渡す `onOpenChange` は、送信を始めたその場で立つ lock の ref が立っている間の `onOpenChange(false)` を止め（描画を挟まずに届いた「キャンセル」・Esc でも閉じない）、ref は `completion_blocked` を受けたときと窓を開くときに外す（`RecordCancel` の形）。外側のクリックは Radix の AlertDialog が常に止める（`react-alert-dialog/dist/index.mjs:75-76`）。
  - 今の試行が拒まれ、画面で片付ける理由があれば、窓の中身を「棚卸しを確定できません」に替える: `AlertDialogTitle`「棚卸しを確定できません」、`AlertDialogDescription` に理由の group の列（上の純関数から。初期在庫の品が混ざれば「基準日の後に登録した初期在庫」も出る）と「閉じた後、画面の「棚卸しを確定できない理由」で片付けてください」、footer は「閉じる」（`AlertDialogCancel`）1 つ。替わったら ref で「閉じる」へ focus を移す。この窓では Esc を止めず、Esc は「閉じる」と同じ結果（窓が閉じ、focus が欄の見出しへ移る）にする（TD-1006）。窓が閉じたら、欄が出ていれば（`blocked !== null`）`AlertDialogContent` の `onCloseAutoFocus` で既定を止めて欄の見出しへ移す。欄が無ければ既定のまま（今と同じ）。初期在庫だけの窓の「キャンセル」もこれで欄の見出しへ移る。
  - 今の試行の拒否が初期在庫の品だけなら、確認の窓の中身のまま、問いの上に destructive の `Alert`「確定できませんでした」と「下の商品を選んでから、もう一度「確定する」を押してください」を出す。footer は今の「キャンセル」「確定する」。基準日を変えると、この `Alert` と問いが消えて確認の窓の中身に戻る（S1 の旗と今の `onBaseDateChange`）。
  - 窓を閉じた後に「棚卸しを確定する」で開き直すと、確認の窓の中身（題「棚卸しの確定」）から始まる。基準日・確認・答えは今のとおり組に結んで残る。
  - 新しい部品・カスタム hook は足さない。上の送信の lock（ref と表示の state）で、応答を受けて自動で閉じる間も待機表示とボタンの無効化を保つ。
- S3 `src/features/stocktake/StocktakePage.test.tsx`: Test Plan の T10-B1〜B6 を `describe("T10 基準日の確認の窓（D-167）")` の続きに足す。今の test のうち「確定する」の後に欄（`region`「棚卸しを確定できない理由」）を見るもの（起票の時点で見たのは U7 の 2 本、U15、T10 の 5 本、T18。全部は `rg -n 'name: "確定する"' src/features/stocktake/StocktakePage.test.tsx` の 20 か所から実装のときに洗う）は、窓が開いたままになるので「閉じる」を押す 1 手を足す。assert は消さない。T10 の「確認と初期在庫の問い・選択は棚卸し ID と基準日の組に結び…」は、初期在庫だけの拒否で窓が閉じない形（O1）に合わせて、開き直しの手順を「同じ窓で選ぶ」に替える（組への結び付きと基準日を変えたときに外れる assert は残す）。窓が開いている間に窓の外を role で引く assert は `{ hidden: true }` を付ける（assert の中身は変えない）。対象は T14 と U7 unknown: T14 は送信前に取った背景の「棚卸しを確定する」の `disabled` を見続け、「確定しています」は `within(dialog)` で見る。U7 unknown には `expect(screen.queryByRole("alertdialog")).toBeNull()` を足す。
- S4 `src/features/stocktake/StocktakePage.suggest.test.tsx`: 確定中の lock の test W12（「棚卸しを確定する」→「確定する」を未解決の Promise で押す）は、窓が開いている間は窓の外が `aria-hidden` になるので、`queryByRole("listbox")` の否定に `{ hidden: true }` を付けて候補が DOM から消えたことを見る。無効化の呼出し順の assert は残す（lock の assert は弱めない）。
- S5 `docs/function-design/73-ui-stocktake.md`: 拒否がそのまま欄へ行く前提の文を、各 1 句で「窓を経て欄へ行く」形に直す。対象は冒頭 D-118 の「完了」の行、UI-10-F5、UI-10-D4 の「初期在庫の選択」の段落（拒否の後に窓で問う時機）、UI-10-D6（spinner は窓の中の「確定しています」）、UI-10-D8 の `stocktake_guard`、§73.9 の `stocktake_guard` の行（未知の code も窓を閉じて上部の Alert）、§73.12 の 2 項（送信中の spinner と全操作 disabled、`stocktake_guard` の理由ごとの一覧）と T10 の行、§73.13 の L3-4。遷移は §73.7 にまとめる（3 を「窓の中で『確定しています』、窓の外の操作は窓が覆う」に、4 を窓の出し分けの式・「閉じる」と Esc・閉じた後の focus に。送信中の Esc は `onEscapeKeyDown` で止め、「棚卸しを確定できません」の窓では止めない、という範囲もここに書く）。§73.4 の状態遷移の表は `completing` を「窓の中で『確定しています』、窓の外の操作は窓が覆う」に、`blocked` を初期在庫だけの経路（同じ窓で問う）も載る書き方にする。§73.10 は今の欄の見出し「棚卸しを確定できません。次の理由を片付けてください」と新しい窓の題「棚卸しを確定できません」を分けて書き、窓の文言（「閉じた後、画面の「棚卸しを確定できない理由」で片付けてください」「閉じる」「確定できませんでした」「下の商品を選んでから、もう一度「確定する」を押してください」「確定しています」）を足す。更新履歴。`docs/ACCEPTANCE_SCENARIO.md` の Step 4 の第1層の 6（「確定する」の直後に「棚卸しを確定できない理由」を確認する手順）を「窓で理由を見て、『閉じる』か Esc で閉じてから欄を見る」に直す。設計の正本の更新は実装と同じ PR の Plan Commit の後の commit に入れる。

Non-scope: `src-tauri/**`、`src/lib/bindings.ts`、`CompletionBlockedPanel` の表示（S2 の純関数への整えは表示を変えない）、`docs/backlog.md`・`Plans.md`（関門ではない。UI の刷新の入力の (h)・(j) は待ちの間の知らせ・失敗の後の止め方の全体の話で、この窓の話は無いので 1 句を足さない。`rg -n '確定できません|TD-1003|TD-1002' docs/backlog.md` は 0 件、2026-12-02）、`docs/design-system/02-component-catalog.md`（⑧ の「open=false への経路は onConfirm と onCancel」は RecordCancel と同じく応答を同じ窓で受ける例外で、catalog の書き換えは要らない。round 1 で 2 本ともこの読みを妥当とした。⑧ の「open」の行に 1 句足す案は採らない）。

## Acceptance Criteria

- AC1: T10-B1〜B6 と、S3・S4 で手順を直した今の test が `npm test -- src/features/stocktake` で全 PASS。
- AC2: 送信中に窓が開いていることを T10-B2 が見て、Test Plan の mutation の注入の全部で、それぞれ名指しの test が `npm test -- src/features/stocktake` で red になる（列挙は Test Plan の状態の遷移の段落の 1 か所）。
- AC3: `npm run typecheck`・`npm run lint`・`npx prettier --check` が対象の file で通る。
- AC4: 73 の S5 の節が実装の文言・遷移と一致し、`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-02-stocktake-blocked-dialog.md` が ERROR なし、`bash scripts/check-workflow-git.sh` が OK。
- AC5: `## L3` の L3-1・L3-2 が owner の PASS（Windows の native build で 1 回、helper の manual の record）。

## Design Readiness

- 引用する設計正本（節まで）: 73 冒頭 D-118 の「完了」・UI-10-F5・UI-10-D4・UI-10-D6・UI-10-D8・§73.4 の状態遷移・§73.7・§73.9・§73.10・§73.12・§73.13 の L3-4、`docs/design-system/02-component-catalog.md` の ⑧ Dialog / 確認（状態・アクセシビリティ）、D-167（基準日の packet `2026-11-24-stocktake-base-date.md` の T10・L3）、D-175、AGENTS.md「使い手に押しつけない（D-127）」。
- 必要な設計成果物: 73 の S5 の節（updated in this PR）。BIZ・command・DB の正本は変えない（existing sufficient）。
- plan にしかない durable な判断の昇格先: 「確定の応答は確認の窓で受け、画面で片付ける理由があれば窓を『確定できません』に替えて『閉じる』か Esc で閉じ、閉じたら欄の見出しへ focus を移す」は 73 UI-10-D4 と §73.7 へ。decision-log の番号は要らないと見る（画面 1 つの局所の判断で、子の ID の UI-10-D4 で足りる）。
- 前提・制約と延期した design gap: Radix の `AlertDialogAction` は押すと閉じ、`event.preventDefault()` で閉じない（repo の先例 4 か所: `RecordCancel.tsx`・`SharedJanCustomCodeDialog.tsx`・`DailyReportImportPage.tsx`・`BackupRestorePage.tsx`。`rg -n -A8 'AlertDialogAction' src --include='*.tsx' | rg preventDefault`、2026-12-02）。Radix の AlertDialog は外側のクリックを常に止める（`react-alert-dialog/dist/index.mjs:75-76`）。窓が開いている間、窓の外は `aria-hidden` になり既定の role の query から消える（round 1 の 2 本の probe）。閉じた後の focus は Radix の既定では `body` に落ちる（「棚卸しを確定する」は trigger でない。round 1 の Codex の実測）ので、S1・S2 で欄の見出しへ移す。BIZ は理由を全部集めて 1 回で返し、精算の案内（`settlement_pending`）は target が空でも付く（`src-tauri/src/biz/stocktake_service.rs:1228` 付近）。
- 絶対保証の例外と抜け道: 「送信中は窓が閉じない」は Esc（`onOpenChange` の guard と `onEscapeKeyDown`）・「キャンセル」（disabled）を T10-B2 で見る。外側のクリックは Radix が常に止めるので変異で赤くならず、T10-B2 では振舞いの確かめとして見る。アプリの窓ごと閉じる・画面を離れる経路は今のまま（応答は後で着き、`completedResult` か欄に出る）。
- owner に決めてもらう事項: なし（O1 は owner が A に決めた。TD-1005、2026-12-02。「棚卸しを確定できません」の窓の Esc は owner が決めた。TD-1006、2026-12-02）。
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
| 状態遷移 `confirming_complete`・`completing`・`blocked` | 73 §73.4・§73.7 | S1・S2・S5 | T10-B1・T10-B2・T10-B3・T10-B5 | L3-1・L3-2 |
| 確定フロー 3（送信中は窓の中で「確定しています」、窓の外は窓が覆う）・4（窓の出し分け・欄） | 73 §73.7、UI-10-D6、UI-10-F5、冒頭 D-118 の「完了」 | S1・S2・S5 | T10-B1・T10-B2・T10-B4、今の U7・T14 | L3-1 |
| `stocktake_guard` の回復（未知の code を含む）、`stocktake_not_in_progress`・`validation` ほかの回復 | 73 §73.9、UI-10-D8 | S1・S5 | T10-B1・T10-B6、今の U7 unknown・T18 | 非対象（再現しにくい経路は自動 test。§73.13） |
| 文言（欄の見出しと窓の題を分ける） | 73 §73.10 | S2・S5 | T10-B1・T10-B3 | L3-1・L3-2 |
| テスト設計の起点 | 73 §73.12 | S3・S4・S5 | 本表 | 非対象 |
| Dialog の開閉と a11y（Title + Description、Esc の扱い、focus） | catalog ⑧、73 §73.7、TD-1006 | S1・S2 | T10-B1・T10-B2・T10-B3 | L3-1・L3-2 |
| D-175・D-127（使い手に押しつけない） | AGENTS.md Working Rules、decision-log D-175 | S2（O1） | T10-B3 | L3-2 |
| `completion_blocked` の判定と wire | 40・35・42 | 変えない | 非対象（今の Rust の test） | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| §73.7 の 4・§73.10・TD-1006 | 拒否の後に窓が閉じる・理由を名指さない・閉じた後に focus を失う | component | T10-B1 画面で片付ける理由の拒否は窓を「棚卸しを確定できません」に替えて「閉じる」へ focus を移し、「閉じる」で閉じると欄が出て focus が欄の見出しにある。Esc でも同じく窓が閉じ、欄が見え、focus が欄の見出しにある | 送信の前に窓を閉じる・拒否で窓を閉じる・題か group の名を出さない・「確定する」を残す・「閉じる」へ focus を移さない・閉じた後に欄の見出しへ focus を移さない（`toHaveFocus()` を 2 か所）・拒否の窓で Esc を止める |
| §73.7 の 3・catalog ⑧ | 送信中に窓が閉じて応答を見逃す | component | T10-B2 送信中は窓が開いたままで、窓の中に「確定しています」が出て、Esc・外側のクリック・「キャンセル」で閉じず、成功で窓が閉じて結果画面へ | 送信中に窓が閉じる、または「キャンセル」が有効になる（変異は下の mutation の注入の列挙）。外側のクリックは Radix の AlertDialog が常に止める（`react-alert-dialog/dist/index.mjs:75-76`）ので変異で赤くならない |
| UI-10-D4（O1 の A） | 初期在庫だけの拒否で開き直しが要る・基準日を変えても前の拒否の案内が残る | component | T10-B3 初期在庫だけの拒否は同じ窓に「確定できませんでした」と問いを出し、選んで押すと選択が送られる。基準日を変えると「確定できませんでした」と問いが消え、確認の窓の中身に戻り、新しい日付の要求に前の選択が入らない。「キャンセル」で閉じると focus が欄の見出しにあり、欄に「基準日の後に登録した初期在庫」が出ている | 初期在庫だけの拒否で窓を閉じる・「確定できません」の窓に替える・問いを出さない・基準日を変えても旗を外さない・欄が出ているのに閉じた後に欄の見出しへ focus を移さない |
| §73.7 の 4 | 精算の案内や混ざった拒否で理由が落ちる・誤って初期在庫だけに分ける | component | T10-B4 入力 3 つ: (a) 数え直し・未計数と初期在庫が混ざった拒否、(b) `targets` が空で `settlement_pending` だけ、(c) 精算の案内 + 初期在庫の品。どれも「棚卸しを確定できません」に替わり、(a)・(c) は両方の理由の group の名が出て、閉じて開き直すと初期在庫の問いが出る | 初期在庫の group を窓の理由から外す・`askedInitialStock` を足さない・`recovery.settlement_pending` を出し分けの式から外す |
| §73.4 | 開き直しで前の拒否の窓が出る | component | T10-B5 「閉じる」の後に開き直すと題は「棚卸しの確定」で、基準日・確認は残る | 開き直しで旗を外さない・開き直しで答えを消す |
| §73.9 | `completion_blocked` 以外の失敗で窓が開いたまま残る | component | T10-B6 応答を保留して窓が開いていることを見てから `validation` を返し、窓が閉じて上部の Alert が読める（`stocktake_not_in_progress` は今の T18 で、未知の code は今の U7 unknown で窓が閉じることを足して見る） | catch で窓を閉じない |

状態の遷移: 窓を開く → 送信中（窓は開いたまま、窓の中で「確定しています」、押せない、閉じない。T10-B2）→ 成功（窓を閉じて結果画面。T10-B2）／拒否で画面の理由あり（「確定できません」の窓 → 「閉じる」か Esc → 欄、focus は欄の見出し。T10-B1・B4）／拒否で初期在庫だけ（同じ窓で問い → 選ぶ → 再送信、または基準日を変えて確認の窓へ。T10-B3）／`completion_blocked` 以外の失敗（窓を閉じて今の回復。T10-B6・T18・U7 unknown）→ 開き直し（確認の窓から。T10-B5）。mutation の注入（実装の run で 1 つずつ入れて red を確かめ、戻す）: 送信の前に窓を閉じる → T10-B1・B3、`onOpenChange` の guard を外す → T10-B9 の 2 本（「確定する」の直後、描画を挟まずに届いた「キャンセル」・Esc）、guard と「確定する」の `preventDefault` を両方外す → T10-B2、guard と送信中の `onEscapeKeyDown` を両方外す → T10-B2（どちらも片方だけでは guard が止める）、送信中の「キャンセル」を押せる → T10-B2、catch で窓を閉じない → T10-B6・U7 unknown、出し分けの式から `recovery.settlement_pending` を外す → T10-B4。

## L3

Windows の native build で 1 回（`docs/DEV_WORKFLOW.md` の L3 Eligibility: 窓の閉じる動きの途中で中身が変わる見え方〈TD-1002〉は native の描画でしか見られず、新しい tool も故障注入も要らない）。

用意は D-167 の packet（`docs/plans/2026-11-24-stocktake-base-date.md`）の `## L3` に揃える: DB は TD-892 の `park` で空の DB から始め、この PR の head の build で作った隔離した試験 DB だけを使う（店の DB・前の試しの DB を使わない）。精算は同じ packet と同じ形の合成の Z004（layout A、CP932・CRLF、精算回数つき、連番、対象の商品を動かさない）で、一昨日・昨日・今日の 3 本を取り込む（今日までの精算がそろう。一昨日の分は基準日 = 昨日の既定の計数の (iii) を解く。`src-tauri/src/biz/stocktake_service.rs` の `complete_stocktake` の基準日の検査）。商品 A と C を「初期在庫（必須）」0（0 は初期在庫の記録を作らない）、商品 B を「初期在庫（必須）」5 で今日登録してから「棚卸しを開始する」。A と B を今日の日付で「数を保存」し、C は数えずに残す。

- L3-1 棚卸しの画面 / 用意の状態で「棚卸しを確定する」を押し、基準日に今日を選んで 12/31 でない確認を入れ（今日が 12/31 なら確認は出ないのでそのまま）、「確定する」を押す / 窓は閉じずに「棚卸しを確定できません」に替わり、「まだ数えていない」と件数 1 が出て（基準日が今日なので B は問われず、精算はそろっている）、ボタンは「閉じる」だけ。「閉じる」か Esc を押すまで窓は残り、押すと画面に「棚卸しを確定できない理由」の欄が見える。「閉じる」か Esc を押すと、窓は「棚卸しを確定できません」の中身のまま消える（中身が一瞬だけ変わって消える動きが無い）。
- L3-2 棚卸しの画面 / L3-1 の後、欄の「まだ数えていない」で C を今日の日付で「0 にする」。「棚卸しを確定する」で開き直し、基準日を昨日に変えて 12/31 でない確認を入れ（昨日が 12/31 なら確認は出ないのでそのまま）、「確定する」を押す / 窓は閉じず、同じ窓に「確定できませんでした」と B の問いが出る。ここで「キャンセル」を押すと、窓は中身が替わらずに消え、欄に「基準日の後に登録した初期在庫」が出る。もう一度「棚卸しを確定する」で開き直すと、題は「棚卸しの確定」で「確定できませんでした」は出ず、基準日（昨日）と B の問いが残り、確認の欄がある日付ならその check も残っている。B を選んで「確定する」を押すと確定し、結果画面に基準日（昨日）が出る（TD-1005）。
