# Plan Packet: 商品追加欄の登録案内と未保存警告を検索結果で判定する

## Workflow State

- Risk: R3
- Plan Commit: c0fcbc487fc526917bd400c7ce356b70c78afaa9
- Amendments: none

## Risk

Risk: R3

Reason: 商品追加欄の状態と、編集中の画面を離れる案内に触れる（`docs/DEV_WORKFLOW.md` Risk Tiers）。

## Goal

Goal Invariant:

### 最小完了条件

表示文の変更で警告や導線まで消える依存を解消する（TD-1441）。直接検索が成功して該当なしと判明した時だけ、従来の条件で商品登録の説明・リンク・未保存警告を出す。表示文を変えても判定が変わらない。

### 失敗定義

検索失敗の文が該当なしの表示と同じ時に登録を勧める、正しい案内が消える、既存の明細や離脱の保護が失われる。

### 非目的

文言・見た目・検索順序・入力中の候補・保存処理・離脱確認の仕様変更、検索全体の共通化、入庫（#357）への適用。

## Scope

- `src/features/` 以下の `disposal/DisposalPage`、`manual-sale/ManualSalePage`、`return-exchange/ReturnExchangePage`、`stock-transfer/StockTransferPage` の各 `.tsx` と `.test.tsx`。直接検索の通知とその表示条件を置き換え、既存の画面テストに回帰例を加える。
- `src/lib/product-search-notice.ts` に通知の型と該当なしの定数だけを置く。通知なしは `null`、通知ありは種類と本文を一緒に持つ。該当なしと通常のメッセージを区別し、独立の真偽値を足さない。詰め替えは `SideSearchState` の中で方向ごとに持つ。
- この計画以外の文書、`src/routes/inventory/` の各入口、`ProductAddSuggest`・`useProductAddSuggest`、`useUnsavedChangesWarning`、`describeError`、共通のテスト用データ、生成物、command・DB は変えない。#357 の変更ファイルと重ねない。

## Acceptance Criteria

- `handleProductSearch` が採用した成功応答の `items.length === 0` の場合だけ、該当なしの通知にする。登録の説明・リンク・警告は通知の種類で判定する。文の一致、候補配列が空、表示定数との参照一致には頼らない。
- 該当なしなら `該当する商品がありません` と戻り方を表示し、`!isFormLocked` の時だけ `商品登録へ進む` が `/products/new` を指す。警告は廃棄・手動販売・返品交換で `values.rows.length > 0`、詰め替えで `hasInputChanges` の時に出す。実際の離脱確認は全画面で `hasInputChanges && !isFormLocked` を維持する。
- 失敗時は `describeError` の文と既存明細を残す。失敗・複数候補・反対側への重複追加の案内には登録の説明・リンク・警告を付けない。検索開始・追加・リセットで従来どおり通知を消し、詰め替えの片側の検索で反対側の通知を消さない。
- `npm test -- src/features/disposal src/features/manual-sale src/features/return-exchange src/features/stock-transfer` は全件 PASS。テストは既存の REQ の組に UI 判断 ID を付ける。対応表は実装後に検査する。`bash scripts/doc-consistency-check.sh --target plan`、`docs/DEV_WORKFLOW.md` Verification Gates の Docs・Frontend・Traceability が exit 0、新規 WARN・ERROR なし。生成差分なし。

## Design Readiness

判定は結果の区別について ready。`docs/SCREEN_DESIGN.md`「返品・交換画面」・§5 が参照する下表の関数設計は、検索成功の `product_not_found` と `search_failed` を既に分けている。表示文は結果を識別する契約に含まれない。新しい業務判断・永続化・共有操作の追加はない。§62.6・§63.6・§64.6 の該当なしの指定文と現行表示の差、各画面の検索失敗時の Alert と現行の表示要素の差は既存の課題。今回は表示も設計上の要求も変えず、解消済みとしない。

## Contract Ledger

関数設計の節は `docs/function-design/` の各章。各画面の §.3・§.5・§.6 の商品追加に限る。

| 契約 ID | 設計正本の節 | 実装 | 自動 test | L3・非対象 |
|---|---|---|---|---|
| REQ-204 / UI-05-D5・D6・D10・D15・D16 | 64 廃棄・破損 | DisposalPage | 下表、既存の no match、stale-search S1〜S8、suggest、T13 | UI-05-D14 の通常操作は不変 |
| REQ-203 / UI-04-D4・D5・D9・D11・D16・D19 | 62 手動販売出庫 | ManualSalePage | 下表、既存の no match、stale-search S1〜S8・MS1/2、suggest、T11 | UI-04-D14 の通常操作は不変 |
| REQ-202 / UI-03-D9・D10・D14・D21・D24 | 63 返品・交換 | ReturnExchangePage | 下表、既存の hides product registration recovery link、stale-search S1〜S8・RX1/2、suggest、T12 | UI-03-D18 の通常操作は不変 |
| REQ-210 / UI-16-D3・D7 | 79 詰め替え・切り分け | StockTransferPage | 下表、U3・U7・U17〜U19 | UI-16-D12 の通常操作は不変 |
| UI-ERR-D1、UI-USW-D1〜D3 | UI_TECH_STACK §6.4・§6.11 | 各画面の失敗・離脱 | 同文の失敗、既存の unsaved-guard、詰め替えは警告と hook 引数の照合 | ダイアログと native close は変更なし |

隣接する catalog ⑮ SPEC-SUGGEST-D1〜D11 の入力中の候補、IME、Enter、追加後の focus、保存時の lock と検索の世代は現状を保つ。手動販売の PLU 確認、返品の方向と画像、詰め替えの重複検査は既存の処理に任せる。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| UI-05-D5、UI-04-D4、UI-03-D9、UI-16-D3 | 同文の検索失敗を該当なしと誤認 | component・negative | 各画面「検索に失敗したら該当なしと同じ文でも商品登録を案内しない」 | 明細ありで validation の失敗を返し、文の表示を待つ。表示文で判定すると説明・リンク・警告の不在の検査が落ちる |
| 同上 | 以前の通知が残る、必要な警告が消える | component | 各画面「該当なしから再検索すると案内が消え再試行できる」 | 初期・未編集の該当なし・明細ありの該当なしでリンクや警告の条件が崩れる。再検索の応答を保留中に案内が残る。失敗後の再試行で商品を追加できない |
| UI-16-D3 | 方向の混同 | component | 「反対側の検索では該当なしの案内を消さない」、既存 U3・U18 | 一方が該当なし、他方が同文の失敗でもリンクが該当なし側だけに残らない。反対側重複を該当なし扱いする |
| 各画面の保存・世代・離脱 | 保存中の離脱、古い応答の混入 | component | 既存の保存中のリンク検査、stale-search、U7・U17・U19、unsaved-guard | 保存・リセット・「続けて」の後に古い結果が入り、保存結果や次の入力に干渉する |
| UI-16-D3 | 保存中に離脱できる | component | U7 に両側入力後の該当なしを追加 | 保存前の登録リンクが応答保留中・成功後にも残る。!isFormLocked を一時的に外してこの失敗を確認する |
| 4 画面の通知 | 警告と離脱の条件の混同 | component | 日付だけ変更して該当なし、複数候補、U3、再マウント | 日付のみの該当なしで文中の警告が詰め替え以外にも出る、詰め替えに出ない、複数候補や U3 の重複で登録を案内する、再マウントで通知が残る |

再検索は直接の command 呼出しで、Query の invalidate / refetch はない。リセット・「続けて」で前の通知を残さず、再訪・再起動時は初期表示に戻る（画面内だけの状態。再マウントで確かめる）。

実装後、表示の判定を一時的に元の文の一致に戻し、同文の失敗の試験が red になることを確認する。変異前後を照合し、元の版に戻して対象を再実行する。L3 は設けない。通常の見た目・操作は変わらず、差は同文の失敗を注入して自動試験で観測できる（`docs/DEV_WORKFLOW.md` L3 Eligibility）。
