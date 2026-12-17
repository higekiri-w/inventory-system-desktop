# UI-08: PLU書出し

> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **対応REQ**: REQ-402
> **Design Phase**: 2026-08-18 D-072 / REQ-907 PLU slot 永続割当・Z004 占有読込みへ更新（SPEC-PLS-D2、D5、D7）。2026-10-16 D-117: 占有は毎日の締めの SD の読取りで自動で照合し、Z004 を選ぶ step・占有の件数の要約・clear 行の解除待ち・`over_limit_warning` を外す（runtime は PLU の書出しの見直しの lane で入れた。D-160 (1)、D-168）。2026-11-26 D-168: 保存の後に出力の行が変わった商品は「未反映から外す」で外さず、その場で名指しして知らせる

## 67.1 目的

UI-08 は、商品マスタから CASIO PCツール用 PLUタブ区切りテキストを作成し、利用者が保存したファイルを PCツール / SDカード / レジへ手動投入できるようにする operator-facing flow である。

アプリが保証するのは「対象商品からCP932 PLUファイルを生成し、利用者が保存済みとして扱う対象を記録する」までである。CV17の受理、SDカード書出し、SR-S4000への反映は外部手順で、アプリはその場では確かめられない。レジに入ったコードは、次の締めで SD を読んだときの Z004 の照合に現れる（[33 §16.3](33-biz-plu-export-service.md)）が、単価・課税方式・部門リンクの反映は Z004 に無い（D-117 (7)、D-011 の前提の訂正）。店主は PLU を変えるとき（新商品・値段の変更）にこの画面と CV17 を開き、溜まった未反映をまとめて 1 回で書き出す（D-117 (6)）。

## 67.2 関数要求

**関数要求**: UI-08は、PLUファイルの作成、native save dialogでの保存、保存済み確認、差分対象プレビューを1画面で扱う。ファイル生成時点ではDBを更新せず、利用者が保存済み扱いを明示した後にだけ `confirm_plu_export_saved` を呼ぶ。

## 67.3 シグネチャ

```
function PluExportPage(): JSX.Element
```

主要入力はURL route `/products/plu-export` とコマンド結果である。search paramsでmodeを永続化せず、画面内stateでDiff/Fullを切り替える。

## 67.4 処理ステップ

1. `commands.listPluDirty()` で未反映商品を取得し、その件数を Diff 対象件数として表示する
2. 利用者がDiffまたはFullを選ぶ
3. `getPluSlotSummary` を読み、`snapshot_at` があれば「レジの登録状況: {日時}（売上データ取込みで SD を読んだとき。精算 {n} の締め）」を above the fold に 1 行で出す（{n} は `settlement_no`。`settlement_no` が null のときは「。精算 {n} の締め」を出さない。D-183）。日時は `snapshot_at`（DB の時差なしの `YYYY-MM-DDTHH:MM:SS`）を `Date` に通さず、共有 `formatDateTime`（`src/lib/date-time.ts`）で `YYYY-MM-DD HH:mm:ss` にして出す。`snapshot_at` が無ければ、書出しの前に warning の Alert と売上データ取込み（`/csv-import`）への導線を出す（UI-08-D11）。文は `has_settlement_no` で分ける（§67.9）: false（一度も照合していない）は snapshot required、true（前に照合した後に照合日時が消えた）は snapshot required after restore。占有の件数は出さない
4. `commands.preparePluExport({ mode })` を呼び、今回の識別値、`bytes_base64`、memory No. と照合の値（`content_hash`。[33 §16.2](33-biz-plu-export-service.md)）付き prepared rows、`target_product_codes`、`excluded`（要修正一覧）を受け取る。成功後は slot 状態が変わり得るため D-052-C18 の SSOT helper を適用する。`excluded` が空でなければ理由付き一覧を表示し、除外の理由に合う案内を出す（§67.9 の excluded list lead）
5. native save dialogで保存先を選び、CP932 PLUファイルバイト列を書き込む
6. 保存キャンセルまたは保存失敗では `confirm_plu_export_saved` を呼ばず、未反映を残す
7. 保存成功後は 今回の識別値、`target_product_codes`、prepared rows（memory No. と照合の値）、保存先、件数、文字コード、保存日時を復帰用 `localStorage` に保存する。PLUファイル本文 (`bytes_base64`) は保存しない
8. 画面再表示時に保存済み未確認の復帰状態があれば、ページ上部に `保存済みで未確認のPLU書出しがあります` を表示し、同じ exact product_code set で未反映解除できる導線を出す。保存日時は保存形の `savedAt`（`toISOString()` の UTC）を読むときだけローカル時刻へ直し、`YYYY-MM-DD HH:mm:ss` で出す（解釈できない値はそのまま出す）。保存する形は変えない
9. 今回の保存済み行・識別値・両方の照会を済ませて選んだ群で確定し、群別結果を表示する。
10. confirm成功後に D-052-C14 の SSOT helper を適用し、復帰状態を削除して未反映解除結果を表示する。結果の `remaining_products`（保存した行が今の商品と合わず、BIZ-04 が未反映に残した、今も対象の商品。33 §16.5）が空でなければ、その場で商品名と商品コードを名指しして、`reason` ごとの文で書き出し直すよう知らせる（§67.9）。外した商品が 1 件も無ければ「未反映から外しました」は出さない

## 67.5 Design Decisions

| Root | Decision ID | Decision | Why |
|---|---|---|---|
| REQ-402 / D-072 / D-027 | UI-08-D1 | PLUファイル生成とPLU未反映解除を分離する。`prepare_plu_export` は slot 予約を永続化するが商品を反映済みにせず、`confirm_plu_export_saved` が reserved→active と `plu_dirty=false` を同時確定する（D-117 (6) で 2 段を残す）。 | 生成成功だけでは外部投入成功を意味しない一方、再 prepare でも同じ memory No. を使う必要がある。CV17 の取込みに失敗しても、外すまでは同じ商品が差分に残る（D-027）。 |
| REQ-402 / adapter boundary | UI-08-D2 | UI文言では「アプリで確認できるのはPLUファイル保存まで」と明示し、レジ反映済みとは書かない。 | D-011/D-023。アプリはその場では反映を確かめられず、次の締めの Z004 の照合で分かるのもコードだけ（単価・課税方式・部門リンクは分からない。D-117 (7)）。誤って反映確認済みに見せると運用リスクになる。 |
| REQ-402 | UI-08-D3 | 25 §12の11列・CP932・CRLFで有効な8/13桁の販売番号を出す。 | CV17の形式。 |
| REQ-402 / recovery | UI-08-D4 | 保存キャンセル・保存失敗では `plu_dirty` と予約を残し、再保存または再生成を案内する。CV17取込み失敗以降は Diff / Full の書出し直しだけで回復する（前に保存した file は取り込まない）。 | 書き出し直しは memory No. が永続しているので同じ枠を使い、保存の後の照合で枠が変わっていれば新しい枠を取る。前に保存した file は、その間にレジ側で変わった枠を上書きしうる（33 §16.8）。`plu_dirty` は confirm まで残る（D-027）。 |
| REQ-402 / safety | UI-08-D5 | 書くたびの SD 設定書込みの案内は出さない（D-160 (3)）。初回の書込みの前に SD の設定 file を PC へ写す（D-160 (2)。初期投入の手順の側）。実バックアップファイルはrepoに入れない。217〜5000 の **4,784 slot** は固定件数上限との比較ではなく、snapshot と永続状態で空き・管理範囲を判定する。件数の上限の警告は出さない（`over_limit_warning` は D-117 (5) で撤去）。 | owner の決定（TD-779 の 4）。案内を外した後に残る限界（CV17 が読む SD の設定 file が、レジで後から変えた設定を持たなければ、その設定は書込みで消える。初回の前に写しを取る）は [decision-log](../decision-log.md) D-160 の Guarantee range が持つ。 |
| REQ-402 | UI-08-D8 | 商品別と条件付き元JAN行を区別し、除く品には理由を示す。 | 33 §16.4。 |
| REQ-402 / D-072 | UI-08-D9 | Diff / Full とも CV17 へ投入できる。Full は対象の商品の app 管理 slot 全体の再同期、Diff は未反映の対象と説明する。前に保存した file は取り込まない（UI-08-D4）。 | `plu_slots` により memory No. が固定され、部分 import の暫定リスクを解消した。旧 file にはこの保証がない。 |
| REQ-402 / status visibility | UI-08-D6 | PLUファイル保存、保存失敗、キャンセル、未反映解除結果はページ上部の注意文直下に表示し、状態遷移後はページ先頭へスクロールする。ページ全体は既存業務画面と同じ内側余白を持つ。confirm失敗は成功色の保存済み表示に混ぜず、失敗タイトルと再試行導線を持つ別 Alert にする。 | 保存後の `この書出しを未反映から外す` は次操作の要であり、下部に出すと利用者が見落とす。confirm失敗が成功表示に混ざると未反映解除に失敗した事実を見落とす。UI-02/03/04/05 の保存結果 visibility follow-up と DSR-01 の共通レイアウト継承に合わせる。 |
| REQ-402 / D-028 L3 | UI-08-D10 | 注意情報はページ上部圏に集約する: 要修正一覧（excluded）は状態表示 section の直後・コンテンツ 2 カラムより前に置き、見出しに warning アイコン + 説明 1 行を添える。CV17 回復手順文言は保存完了の成功 Alert に埋めず、warning トーンの独立 Alert（タイトル `PCツールに取り込めなかった場合の回復手順`）とし、restored pending Alert 内にも同文を強調表示する。 | PR #124 L3 の owner 指摘（要修正一覧が最下部でスクロールしないと見えない / 事故防止文言が埋もれている）。安全側の案内は視線が最初に通る場所 + 強調（色のみ不可）で初めて効く。memory feedback-operator-ui-critical-notes-placement、DSR-03（データ安全系 = 上部 Alert 帯）整合。 |
| REQ-402 | UI-08-D7 | 保存後は§67.8.1から再起動後も同じ回を確認できる。 | 再準備で前回の確認を失効させる。 |
| REQ-907 / D-117 | UI-08-D11 | 占有は毎日の締めの売上データ取込みで SD を読んだときに自動で照合する（[33 §16.3](33-biz-plu-export-service.md)）。この画面は Z004 を選ぶ step と占有の件数の要約を持たず、最終照合日時と照合した締めの精算回数を 1 行で出す（精算回数は照合の入力の識別で、件数ではない。SD を読み終えた画面〈55 UI-07-D15 (8)〉の「精算 {n}」と同じ数で、2 つの画面が同じ締めを指すと分かる。精算日時はこの画面に残さない。D-183）。一度も照合していなければ、書出しより先に売上データ取込みへの導線を出す。前に照合した後に照合日時が消えて書出しが止まっているとき（restore の後に照合日時が無いとき。33 §16.8）は、同じ導線に、止まった理由と直し方の文を出す（§67.9。owner の決定 2026-11-28、repo 外の回答台帳 TD-954）。Diff 件数は `listPluDirty` 件数とし、0 のときだけ Diff を無効化する。 | 店は締めで毎日 SD を PC に差して読む（D-111）ので、店主の操作を 1 つ増やさずに、既存登録を空きと推測しない gate を保てる（SPEC-PLS-D2、D5、D7）。件数の表示を要する反例は無く、競合は商品を未反映に戻す規則が受け持つ（D-117 (5)）。旧形（FilePicker の step、件数の要約、解除待ちの説明）は D-117 で置き換えた。 |

## 67.6 Route / Components

想定routeは `/products/plu-export`。商品管理エリアの独立画面として扱い、商品一覧のsearch paramsでmode切替しない。

主要component:

- `PluExportPage`: page orchestration、query/mutation、save dialog、状態分岐
- `PluDirtySummary`: 差分件数、最終書出し目安、0件空状態
- `PluRegisterSnapshotPanel`: 最終照合日時と照合した締めの精算回数の 1 行と、未照合のときの売上データ取込みへの導線（above the fold）
- `PluExportModePanel`: Diff / Full の二択、対象件数、import note（§67.9）
- `PluDirtyProductTable`: 差分対象商品一覧（`plu_target=1` の商品のみが対象。対象外商品はここに現れない）。商品コード、JANコード、商品名、売価、在庫を表示し、JAN未登録は `未登録` と出す。長さの商品の在庫は m で出す（[共通規則](10-common-rules.md) SPEC-UNIT-D3 の「表示する所」の表の 9 行目）
- `PluExcludedTable`: 番号不備・割当不一致・空き枠不足は品名・理由・該当する対処を表示する。
- `PluExportResultPanel`: ページ上部の状態表示。保存結果、confirm導線、外部手順、未反映解除結果を注意文直下に出す

## 67.7 State Machine

| State | Meaning | Allowed actions |
|---|---|---|
| `idle` | 差分一覧を表示中 | mode変更、prepare開始 |
| `preparing` | `prepare_plu_export` 実行中 | 操作disabled |
| `save_dialog` | 保存先選択・保存処理中 | 操作disabled |
| `saved` | PLUファイル保存済み、まだ未反映解除していない | 再保存、Diff再生成、書出し済み確認 |
| `restored_pending` | 画面再表示時に保存済み未確認状態を復元した | 書出し済み確認、破棄して再書出し |
| `confirming_exported` | `confirm_plu_export_saved` 実行中 | 操作disabled |
| `confirmed` | app-side exported state更新済み | 差分一覧再取得、商品と在庫へ戻る（D-138 の後。proposed・未実装、今の build に戻る導線は無い）、PCツール手順確認 |
| `error` | prepare/save/confirm 失敗 | 再試行、戻る |

保存キャンセル・失敗では確定せず、未反映を残して再保存・書出し直しへ戻す。2回目を準備した時点で前の保存済み状態・群の選択を確定対象から外す。新しい回をキャンセルした場合も「新しい書出しを準備したため、前の確認は使えません。もう一度書き出してください」と示す。

## 67.8 Command Contract

| Command | Input | Output | UI handling |
|---|---|---|---|
| `commands.listPluDirty()` | none | `ProductResponse[]` | 差分対象一覧（`plu_target=1`・`plu_dirty=1`・未廃番、D-028）。0件は空状態でエラーではない |
| `commands.getPluSlotSummary()` | なし | `snapshot_at`, `has_settlement_no`, `settlement_no` | 最終照合日時と照合した締めの精算回数（`settlement_no`。照合日時があるときだけ来る）を above the fold に表示。null なら売上データ取込みへの導線（文は `has_settlement_no` で分ける。§67.9） |
| `commands.preparePluExport({ mode })` | `"diff"` / `"full"` | `export_id`, `bytes_base64`, `suggested_filename`, `content_type`, `encoding`, `count`, `target_product_codes`, `prepared_rows[memory_no, content_hash]`, `excluded` | 未照合は `register_snapshot_required`。`no_free_slot` を含む要修正は生成から除外。slot 予約・external の採用は永続化し、成功後は D-052-C18 の SSOT helper を適用 |
| `commands.confirmPluExportSaved` | 保存済み行・対象キー・今回の識別値・確認済み群 | 更新件数・群別結果・未反映と理由 | 33 §16.5に従って一覧を更新する。 |

`target_product_codes` はprepare時のexact setである。confirm時にUIが現在の差分一覧から再計算しない。

**enum 契約化（D-061）**: `preparePluExport({ mode })` は bindings 由来の `ExportMode` generated union を利用する。値・wire 表現は不変。

### 67.8.1 Browser Recovery Contract

保存済み状態は既存の localStorage key `inventory:plu-export:pending:v1` に置く。version 2は回の識別値と準備行を持つ。再表示だけでは再準備せず、再起動後もDBと照合する。

```json
{
  "version": 2,
  "exportId": "synthetic-export",
  "mode": "diff",
  "savedAt": "2026-07-01T12:00:00.000Z",
  "savedPath": "PLU_20260701.txt",
  "suggestedFilename": "PLU_20260701.txt",
  "count": 1,
  "encoding": "CP932",
  "targetProductCodes": ["sample-key"],
  "preparedRows": [
    { "memory_no": 217, "row_kind": "product", "target_product_codes": ["sample-key"], "content_hash": "（SHA-256のhex）" }
  ]
}
```

- 保存しないもの: `bytes_base64`、PLUファイル本文、JAN、商品名、価格、実PLUファイル、PCツール/SDカード/レジ側の結果。照合の値（`content_hash`）は file の 1 行の hash で、JAN・商品名・価格の生の値を含まない
- 旧形式・識別値欠落・不一致なら確定を許さず再準備へ案内する。新しい未反映を消さない。
- 再準備で群の選択を消す。再起動後も、保存した対象キーで40 §5.4の `get_product` を読み、個別行は販売番号、元JAN行はその元JANを41 §17.6の確定要求の `scanning_code` に渡す。保存時の枠・行の種類・対象キー・照合値は作り直さない。回の識別値と今回照会した群を送り、33 §16.5が現在の割当・販売番号と保存時の行をDBで再照合する。
- confirm成功時と `破棄して再書出し` 実行時に削除する。confirm失敗時は保持し、再試行できるようにする

## 67.9 UI / Wording

- ページタイトル: `PLU書出し`
- ページ説明（① 説明セクション使用パターン、[02-component-catalog.md](../design-system/02-component-catalog.md) ①）: レジに登録する商品のファイルを作るページです。レジの登録状況は、毎日の売上データ取込みでレジの SD を読むと自動で読み込まれます。『差分を書き出す』（未反映の商品だけ）か『全件を書き出す』を選んで保存し、レジスターツールで取り込んでレジへ反映した後、『この書出しを未反映から外す』を押して確定します。
- Diff mode label: `差分を書き出す`
- Full mode label: `全件を書き出す`
- confirm button: `この書出しを未反映から外す`
- result note: `アプリで確認できるのはPLUファイル保存までです。PCツールへの取込み、SDカード書出し、レジ読込みは手動で確認してください。`
- snapshot status: `レジの登録状況: {YYYY-MM-DD HH:mm:ss}（売上データ取込みで SD を読んだとき。精算 {n} の締め）`（{n} は `settlement_no`。桁区切りなし。null のときは `。精算 {n} の締め` を出さない。D-183）。未照合の 2 つの知らせは精算回数を出さない
- snapshot required（`snapshot_at` が無く `has_settlement_no` が false。一度も照合していない）: `レジの登録状況がまだ読まれていません。売上データ取込みでレジの SD を一度読んでください。` / action `売上データ取込みへ`（warning の Alert。1 文目を title、2 文目を本文にする）
- snapshot required after restore（`snapshot_at` が無く `has_settlement_no` が true。前に照合した後に照合日時が消えた）: `バックアップから戻した（またはアプリを新しい版にした）ので、今は書き出せません。売上データ取込みでレジの SD を読んでください。読んでも書き出せないときは、次の締め（精算）の後にもう一度読んでください。` / action `売上データ取込みへ`（warning の Alert。1 文目を title、残りを本文にする。今の SD を読めば直る場面がある〈待つ印が無く、今の SD の精算回数が記録より大きいとき〉ので、まず読むことを案内し、だめなとき〈記録と同じ精算の SD は照合しない。新しい PC に戻した後は待つ印があり、最初に読んだ SD では精算回数を覚えるだけで照合しない。33 §16.3 手順 2〉の次の締めを添える〈owner の決定、repo 外の回答台帳 TD-976〉。この状態になるのは、restore の後に照合日時が無いとき〈71 §71.7 ステップ 6a の表の、1 組を引き継がない行と、復元の前の DB に照合日時が無かった引き継ぐ行。1 組を引き継いで照合日時がある restore の後は、この知らせは出ず、書出しは止まらない〉と、精算回数の記録がある DB の照合日時を migration が消した後で、文は両方に当たる形にする。精算回数の key の無い backup を新しい PC に戻した後は、最初の SD を読むまで snapshot required の側になる。[22 §24](22-mnt-migration.md) の migration は、前の版の DB が精算回数の key を持たないので snapshot required の側になる。owner の決定 2026-11-28、repo 外の回答台帳 TD-954）
- failure note before confirm: `PCツールに取り込めなかった場合は、差分または全件を書き出し直してください。前に保存したファイルは取り込まないでください（保存の後にレジの登録状況が変わっていると、レジの登録を上書きします）。`（UI-08-D10: 独立 warning Alert と restored pending Alert の両方に出る 1 つの文字列）
- 発番待ちとPLU書出し待ちを別々に示す。割当不一致なら品名（商品欠落時はキー）・番号・原因と復元画面への導線を出す。
- excluded list title: `書出しに含めなかった商品（要修正）`
- 要修正は番号・検査数字・空き枠・復元不一致の原因別。価格か税率の違う群は色別に書き、品名と元JANを示す。CV17で元JANだけを消せると②で確認した後に限り、削除とレジ照会（色別行一致・元JAN未登録）を案内する。確認できた群だけ選択可能、残りは未反映のままownerへ。
- import note: `Diff / Full ともレジへ投入できます。`
- remaining after confirm（33 §16.5、D-168。warning の Alert）: title `未反映のまま残した商品があります`。本文は `reason` ごとに、文と、その理由で残した商品の `{商品名}（{商品コード}）` の一覧を出す（owner の決定 2026-11-27、repo 外の回答台帳 TD-951）。`representative_changed`: `保存の後に、同じJANの代表の商品が代わったため、次の商品は未反映から外していません。差分をもう一度書き出して、レジスターツールで取り込んでください。前に保存したファイルは取り込まないでください。`、`content_changed`: `保存の後に商品の内容（名称・売価・税率・部門）が変わったため、次の商品は未反映から外していません。差分をもう一度書き出して、レジスターツールで取り込んでください。前に保存したファイルは取り込まないでください。`
- restored pending title: `保存済みで未確認のPLU書出しがあります`
- discard button: `破棄して再書出し`

保存、保存失敗、キャンセル、未反映解除結果はページ上部の注意文直下に出す。保存後確認ボタンを差分一覧や書出し設定の下に置かない。保存後は `この書出しを未反映から外す` を主動線とし、再書出しボタンは副導線として表示する。要修正一覧（excluded）は状態表示の直後・コンテンツ 2 カラムより前に置き、見出しに warning アイコンを添える（UI-08-D10。色のみで符号化しない）。

状態は色だけで示さない。`未反映`, `保存済み`, `未反映から外しました`, `レジ反映は未確認` の日本語ラベルを主情報にする。

## 67.10 Query Invalidation

- prepare成功: D-052-C18 の SSOT helper で slot summary を invalidate する。`plu_dirty` は変わらないが、予約・external採用で slot status が変わり得る
- 売上データ取込みの SD の読取り（CMD-12 `scan_register_sd`）成功: 占有の照合で `snapshot_at` と、missing・conflict の商品の `plu_dirty` が変わり得るので slot summary と未反映一覧を stale 化する。走っている読取り（照合の前に始まったもの）は先に取り消す（遅れて返った古い応答が新しい扱いになり、この画面が未照合のまま残るのを防ぐ）（D-052 の C17。Z004 を選ぶ snapshot の取込みの C17 をこの規則に置き換えた。D-168）
- save cancel / save failure: invalidateしない
- 商品 update / 廃番 toggle 成功: D-052-C2、confirm成功: D-052-C14 を適用し、いずれも slot summary を stale 化する。具体的な query key 集合と除外判断は本書へ複製しない。

## 67.11 Error / Recovery

- Diff対象0件: `listPluDirty` が 0 なら prepareを呼ばず、空状態で「PLU書出しが必要な商品はありません。」を表示する（何が無いかを言う、DSR-11。2026-10-24 に今の build の文へ合わせた、D-138 の design lane の X-06）。Full書出しは選べる
- prepare 失敗ではBIZの理由値で分岐し、未照合なら照合状態を読み直す。文の接頭辞で判定しない。ほかは原因を表示して再準備へ戻す。
- 未照合: warning の Alert（§67.9 の snapshot required。restore の後に書出しが止まっているときは snapshot required after restore で、止まった理由と直し方を名指しする）と「売上データ取込みへ」の link を出す。フォーカスは移さない（画面を開いただけでフォーカスを奪うと、読上げと keyboard の操作を妨げる。link は Tab で届く）
- 番号不備・割当不一致・空きなしは当該品だけ除外し、理由を示す。
- save cancel: dirtyは残る。トーストだけで済ませず、画面上に再保存導線を残す
- save failure: Alert + 再保存 / 再生成
- confirm failure: destructive Alert + `もう一度未反映から外す`。confirmが失敗しても保存済みPLUファイル自体は残るが、`PLUファイルを保存しました` の成功 Alert には混ぜない
- restored pending: 保存後に画面遷移、アプリ終了、PC再起動があっても、次回 `/products/plu-export` 表示時にページ上部へ復帰Alertを出す。利用者は `この書出しを未反映から外す` または `破棄して再書出し` を選べる
- invalid recovery state: `localStorage` のJSON不正やschema不一致は削除し、エラー表示ではなく通常の画面に戻す
- save cancel / save failure / save success / confirm success / confirm failure はページ先頭へスクロールし、上部の状態表示を利用者がすぐ読めるようにする

## 67.12 Windows Native L3 / Manual Gate

UI-08 implementation PRでは Windows native L3 と外部手順確認を必須にする。

- navigation: sidebarから `/products/plu-export` へ入れる
- Diff 0件 / Diffあり / Full の表示差
- native save dialogで推奨ファイル名 `PLU_{YYYYMMDD}.txt` が出る
- 保存キャンセル時に未反映が消えない
- 締めの売上データ取込みで SD を読んで新たに照合したとき（`Refreshed`）だけ、この画面の最終照合日時がその読取りの時刻になり、「精算 {n} の締め」が SD を読み終えた画面の「精算 {n}」と同じ数になる（D-183）。同じ締めの SD の読み直し（`AlreadyCurrent`）と古い SD（`SkippedOlder`）では照合しないので（33 §16.3）、最終照合日時と精算回数は前の照合のまま。未照合の DB では売上データ取込みへの導線が出て、書出しが拒まれる
- 保存後、confirm前なら同じ memory No. で Diff / Full を再書出しでき、どちらも CV17 へ投入できる
- 保存後確認ボタンと保存失敗時の再保存導線がページ上部に見える
- 保存後、画面遷移またはアプリ再起動相当の再表示でも `保存済みで未確認のPLU書出しがあります` がページ上部に出て、保存先・件数・文字コードを確認できる
- 復帰Alertから `この書出しを未反映から外す` と `破棄して再書出し` の両方を選べる
- confirm後に未反映件数が減り、ホーム通知も更新される
- 画面文言が「レジ反映済み」と誤読されない
- （PLU の file の行の形を変える PR だけ。下の適用範囲）CV17 1.1.1へ保存済み `.txt` を投入し、受理可否、列差異、エラー文言を匿名化して記録する
- （同上）CV17 import が通っても、SD-card書出し / SR-S4000設定読込 / register scan-call が通るまで外部manual gateは未通過とする

**適用範囲（D-073、2026-08-19）**: CV17 / SR-S4000 を伴う Windows native L3 は、(1) PLU file 形状（IO-04 出力の header / field / 値）、(2) レジ向け field 値（固定列・課税方式・部門リンク等）、(3) UI-08 の書出し・confirm・復帰の operator flow、のいずれかに触れる PR に必須とする。いずれにも触れない PR（商品 CSV の `PLU対象` 列等）は human visual confirmation で足り、レジ実機と CV17 を要さない。

**適用範囲の改訂（D-168、2026-11-26。owner の決定、repo 外の回答台帳 TD-902）**: PLU の file の行の形（IO-04 の出力の header・field・値の形。(1)(2)）を変えない PR は、記録のある前の実機の確かめ（[plu-export-and-real-csv-verification](../plu-export-and-real-csv-verification.md) の PLU-21 の行）で CV17 の受理を受け、CV17・レジの実機の L3 を置かない。(3) の operator flow は開発の build の Windows native L3 で見る。行の形を変える PR は今までどおり CV17・レジの実機の L3 を置く。前の実機の確かめが支える範囲と未実測の範囲は D-168 の Guarantee range。

## 67.12a 店内コードの表・ラベル（D-188）

商品一覧またはPLU画面で単品／選択した複数品を指定し、41の get_instore_barcodes の結果を印刷プレビューに渡す。現在の元JANの仲間を並べ、元JANの無い品は独立させる（並びは 30 §4.3）。品名・人が読める番号・同じ番号のEAN-13のバーを表とラベルに印刷する。照合できた有効な店内コードのある品には「番号を照合できました」と表示して印刷対象にする。除外品は品名（無ければ商品コード）・番号（あれば）・理由と直し方を表示し、全件除外なら印刷に進まない。取消・再印刷で採番しない。

**入口と手順**。「商品検索・一覧」の表と、PLU書出しの「未反映商品」の一覧の上に、選択中の数と「選択を解除」と並べて、「表を印刷」、ラベルの用紙と刷り始める面の欄、「ラベルを印刷」を置く。品の選び方は [50 §50.6](50-ui-product-list.md)。選んだ品が 0 品のときは、2 つのボタンを `aria-disabled` にし、ボタンの下に「印刷する品を選んでください」を文で出す。押すたびに、選んだ品の商品コードだけで `getInstoreBarcodes` を呼び、押した時点の DB で照合する。押した時点の選択・用紙・刷り始める面を 1 組で持ち、読取りを待つ間に変えても、その組で紙を描く。待ち・離脱・失敗の扱いは日報の紙と同じ hook（`usePrintFlow`）が持つ。読取りを待つ間は、もう一度押しても受けない。待つ間に画面を離れたら刷らない。読取りが失敗したら、前の結果と前の紙を出さずに失敗を出し、もう一度押せる。照合の結果と読取りの失敗は押した時点の選択のもので、選択が変わったら（行を押して選び直す・足し外しする・「選択を解除」を押す）消す（TD-1545）。読取りを待つ間に選択を変えたときは、紙は押した時点の品で刷り、届いた結果は今の選択の下に出さない。照合できた品が 1 品以上あれば、紙を描いてから `window.print()` を 1 回呼ぶ。紙を描く間は Ctrl+P の案内を描かない（[56](56-ui-daily-sales.md) UI-09a-D18）。

除く品の文と直し方は、次の表のとおりだ。

| 理由 | 画面の文 | 直し方 |
| --- | --- | --- |
| `no_instore_code` | 「店内コードがまだありません」 | 「同じ元JAN の品と一緒に、番号入りCSV を準備して取り込むと番号が付きます」と、「一括インポート」（`/products/import`）への導線 |
| `standalone` | 「店内コードがまだありません」 | 「この品は今の販売番号 {元JAN} で売る品で、店内コードの表とラベルの対象ではありません」。導線は出さない |
| `product_missing` | 「商品が見つかりません」 | 「一覧を読み直して、選び直してください」 |
| `assignment_mismatch` | §67.9 の割当不一致の文（`assignment` の番号と原因） | 「バックアップ・復元」（`/settings/backup`）への導線と、「『復元の後に直す品』にこの品がない場合は、印刷せず管理者に知らせてください」。予約を失っただけの品は 68 §68.4 の一覧に出ないことがあり、復元は DB 全体を戻す操作なので、復元の実行は促さない |
| `invalid_number` | 番号のある品は「店内コードの形が正しくありません」。番号の無い品は、元JAN があれば「元JAN {元JAN} は販売番号に使えません」、無ければ「この品には販売番号がありません」 | 「この品は刷りません。管理者に知らせてください」。商品修正の画面では番号を直せないからだ（元JAN もそこでは読むだけ。51 UI-01b-D5） |

**紙**。表とラベルは別々に刷り、どちらも Windows の印刷の画面を 1 回だけ開く。枚数は印刷の画面の部数で増やす。表は A4 の縦で、`src/styles/globals.css` の日報と同じ `@page`（余白 10 mm）を使う。ラベルは名前つきの `@page label-sheet`（余白 0）で、紙 1 枚を A4 の実寸の箱にし、片を紙の左上からの mm で置く。

**バー**。EAN-13 のバーは、新しい依存を足さずに画面の code で描く。表とラベルは、同じ 1 つの関数が作ったバーと番号の文字を使う。バーの左に 11 module、右に 7 module の空き（クワイエットゾーン）を取る。module の幅（細いバーの幅）は 0.264 mm 以上にする（GS1 General Specifications 5 章の EAN-13 の X 寸法の最小 0.264 mm・目標 0.330 mm）。表は 0.33 mm、60265 は 0.3 mm だ。これを下回るのは 31297 の試し刷りの候補だけだ。

**ラベルの用紙**。店が使う 2 つの用紙だけを扱う（TD-1514）。「ラベルを印刷」の横に、用紙（60265 か 31297。既定は 60265）と刷り始める面（既定は 1）の欄を置く（TD-1517）。値は、メーカーの製品の頁の書式図（F65A4-1・F200A4-1。2026-12-16 に読んだ）から取った。

| 品番 | 面数 | 1 片 | 上の余白 | 左の余白 | 列の間隔 | 段の間隔 | 1 片に描く物 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 60265 | 65（5 列 × 13 段） | 38.1 × 21.2 mm | 10.92 mm | 4.75 mm | 2.5 mm | 0 | 品名（1 行）・番号・バー |
| 31297 | 200（8 列 × 25 段） | 20 × 8 mm | 12.5 mm | 14.5 mm | 3 mm | 3 mm | 試し刷りの候補: 番号・縮めたバー |

31297 は、1 片の幅 20 mm が、空きを含む 113 module を最小の 0.264 mm で描いた 29.8 mm に足りない。そのため 1 片の中身は、owner が `## L3` の「店の紙で刷る（31297）」で刷った片を見て、次の 3 つから決める（packet [2026-12-16-instore-code-paper](../plans/2026-12-16-instore-code-paper.md) の S4 の 4）。決まるまでは、試し刷りの候補の「縮めた形」（品名を描かず、バーと番号を縮める）で描く。

- 縮めた形。採るときは、この節と UI_TECH_STACK §6.5.5 に 31297 だけの例外（品名を描かない・番号の文字が 9 pt 未満・バーが規格の最小を下回る）を owner の決定の ID つきで書く。
- バーコード無しにする。
- 用紙の選択肢から外す。

面は、左上を 1 とし、左から右へ、段を上から下へ数える。刷り始める面の欄は、1 以上で面数以下の整数だけを受ける。空・0・小数・面数より大きい数（31297 で 66 以上を入れてから 60265 に替えたときを含む）では刷らずに、欄の下に「1 から {面数} までの数を入れてください」を出す。並びの 1 品目を選んだ面に置き、2 品目からは面の番号の順に置く。最後の面を越えたら、次の紙の 1 面目から続け、1 片を 2 枚の紙にまたがせない。部数を 2 にすると、2 部目も同じ面から始まる。

**実寸と読取り（未確認）**。WebView2 で名前つきの `@page` と実寸が効くかは、まだ確かめていない。packet の `## L3` の「店の紙で刷る」の後に、この文をその結果に書き換える。合わなければ、次案は実寸の PDF だ。刷った紙をレジで読む確かめ（同じ品の表とラベルの読取値の一致）は、④の予行の日に行う（TD-1171 (3)、TD-1496 の Q2）。

## 67.13 Non-scope

- レジ反映の自動確認
- PLU export history table
- PLUファイル本文のbrowser storage保存
- Z004商品別売上の再評価
- SALES daily report implementation
- 実PLU/実CSV/レジバックアップファイルのrepo保存
