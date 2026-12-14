# 61. UI-02: 入庫記録

> **計数の置き場と在庫の求め直し（D-118。(a) と b1 で実装済み）**: この画面の日付の欄の意味は「品が動いた日」（入庫は品が店に届いた日で、納品書の日付ではない）。在庫が計数に入っているかは、この日付で ADR D3 の窓（[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)）を決める（[31](31-biz-inventory-service.md)）。(a) で入ったのは、この日付を業務日として movement に書くこと（`biz/inventory_service/common.rs` の `validate_business_date`）と、計数と入出庫の窓の計算（`biz/stock_ledger.rs` の `judge` → `from_count` → `derive`）。計数を保存する公開の経路と精算の窓は D-118 の b1 で入った（入出庫の保存は要再確認の一覧を再取得する。UI_TECH_STACK の D-118 の段落）。品が届く前に入庫を入れると、その後の「入れ直す」で届いていない入庫が数に入っているとみなされる（ADR の Consequences）。店主の答え「たまにある」（repo 外の回答台帳 TD-762）は、扱いたい商品をリストへ先に書き足すことで、入庫を先に打つことではなかった（TD-888）。後から打つときも日付は届いた日にする。欄の名は `届いた日` で、欄の下の案内がそれを伝える（D-170）。

> 対応仕様: REQ-201 / REQ-209 / UI-02
>
> 入力ドキュメント: `docs/architecture/ui-task-specs.md` UI-02、`docs/architecture/cmd-task-specs.md` CMD-02、`docs/architecture/biz-task-specs.md` BIZ-02、`docs/function-design/31-biz-inventory-service.md`、`docs/function-design/44-cmd-inventory.md`、`docs/SCREEN_DESIGN.md`、`docs/UI_TECH_STACK.md` §5.3

入庫記録は、仕入れ商品が店舗に届いた時に複数商品の数量と原価をまとめて記録し、商品在庫を加算する operator-facing flow である。UI は商品選択、数量・原価入力、取引先選択、保存結果確認を担当し、在庫加算、入庫伝票・明細・在庫変動履歴・操作ログの永続化は BIZ-02 / CMD-02 に委譲する。

## 61.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: UI-02 は frontend page / hooks / component 群として、入庫ヘッダと明細行を `commands.createReceiving(req)` に渡し、成功時に商品在庫系 query を無効化し、入庫記録結果と最近の入庫一覧を表示する。

**シグネチャ**: frontend の境界は `commands.createReceiving(req)`、`commands.listReceivings(page, perPage, dateFrom, dateTo)`、商品追加用の `commands.searchProducts(query)`、取引先候補用の `commands.listSuppliers()` である。React component の詳細 props は §61.2、command / DTO の詳細は §61.4 に定義する。

**処理ステップ**: 画面全体の状態遷移は §61.3、表示・操作は §61.5、エラー復旧は §61.6 に定義する。

## 61.1 設計判断

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-201 / UI-02 | UI-02-D1 | route は `/inventory/receiving` とし、file route は `src/routes/inventory/receiving.tsx`、画面本体は `src/features/receiving/ReceivingPage.tsx` に置く。 | 入出庫エリアの独立作業であり、商品一覧や在庫照会の query param で mode を切り替えない。将来の UI-03〜05 と route prefix をそろえる。 |
| REQ-201 / CMD-02 | UI-02-D2 | 生成した bindings で [44 §23.4](44-cmd-inventory.md) の入庫・一覧を呼ぶ。D-191 では下書きの操作と確定を分ける。 | 新規行の登録と入庫を別々に送らない。 |
| REQ-201 / suppliers | UI-02-D3 | 取引先候補は `commands.listSuppliers()` 由来の complete master data とする。取引先欄は picker dialog + 『新しい取引先を追加』を経由する（DSR-24）。初回実装の defer は本 packet（⑱）で解除する。 | 取引先は任意項目だが、誤った master 追加は後から直しづらい。UI-01b と同じ候補取得方針にそろえる。 |
| REQ-201 / product add | UI-02-D4 | 商品コード・元JAN・店内コード・商品名を扱う。D-191 で §61.5 の番号照合と新商品の表に切り替える。現行は部分一致検索で1件なら加算、0件なら単品登録へ移る。 | 誤って別の品を増やすことと、入力中の伝票を作り直す手間を防ぐ。 |
| REQ-201 / scanner | UI-02-D5 | バーコードスキャナは HID キーボードとして商品追加欄へ入力される前提にする。初回実装はグローバルスキャン検知を置かず、フォーカス中の入力欄 + Enter で追加し、追加後は商品追加欄へフォーカスを戻す。 | 20ms 間隔などのグローバル検知は入力中の誤検知やフォーカス奪取リスクがある。実店舗確認前に全画面へ広げない。 |
| REQ-201 / rows | UI-02-D6 | 同じ `product_code` を再追加した場合は既存行の数量を +1 し、重複行を増やさない。原価は既存行の値を維持し、必要なら利用者が編集する。 | 連続スキャンでは同一商品の数量増加が自然。重複明細を許すと確認負荷が上がる。原価差のある入庫は手入力で調整できる。 |
| REQ-201 / quantities | UI-02-D7 | 数量は `> 0`（個数の商品は整数、`m` の商品は m で小数 2 桁まで受けて cm に直す。上限は `9999999`）、原価は小数 2 桁までの円 `>= 0`（上限は `999999.99`。送る値は 1/100 円の `cost_price_centi`。`決定（owner、D-113 J2）`、SPEC-UNIT-D5。error の文は `原価は0以上で、小数は2桁までで入力してください`、欄は `inputMode="decimal"`・`step="0.01"`）として保存前に frontend で止める。行の原価の初期値は商品の原価の入力の欄の初期値の文字列（8333 → `83.33`）。原価小計・合計は BIZ が返す値（丸めは TD-023 と同じ、`決定（owner、D-113 J3）`）。[共通規則](10-common-rules.md) SPEC-UNIT-D3・D5・D6。明細の原価は税抜（D-128 (1)）で、列の見出しは `原価（税抜）`、欄の名は `<商品コード> の原価（税抜）`（商品フォームの原価の label〈[51](51-ui-product-form.md) UI-01b-D22〉の書き方）。 | BIZ-02 も同じ validation を持つが、operator-facing form では保存前に日本語 field error を出す。m 表示切替は横断表示方針で扱うため非 scope。 |
| REQ-201 / slip date・wholesaler | UI-02-D20 | ヘッダに `伝票の日付`（任意）と `問屋`（任意）を置く（[D-178](../decision-log.md)、owner の決定 TD-1008 の O1-2・O1-3）。伝票の日付は、直すまでは届いた日と同じ値を出して届いた日の変更に追い、直した後は追わない。送る `slip_date` は、直していなければ null（届いた日と同じ）、直していればその日付。届いた日より後の伝票の日付は保存前に field error `伝票の日付は届いた日より後にできません` で止める（問屋の有無に依らない。BIZ も拒む）。問屋は `commands.listWholesalers()` の一覧から納品書の問屋を選ぶ（既定は `選ばない`。送る `wholesaler_id` は null）。問屋の取得に失敗しても、問屋を選ばない保存は許す。どちらも UI-02-D8 の fingerprint に入るので、直して再送するときは新しい key にする。 | 年末の棚卸しで、請求が翌年になる仕入れを問屋の締めと伝票の日付で分ける（ADR SPEC-STK-CNT-D6 の「翌年の分」）。1 枚の納品書は 1 つの問屋から来るので header に置く。必須にしないのは、月末締め・現金の仕入れでは評価に効かず、年末以外の入庫を止めないため（選ばなかった入庫は棚卸しの完了の確認の窓で名指す。[73](73-ui-stocktake.md) UI-10-D4）。捨てた案: 商品のメーカーから問屋を決める（年に 1 回ある別の問屋からの仕入れを表せない）、伝票の日付を空欄で始める（ふだんは届いた日と同じで、毎回打たせない）。 |
| REQ-201 / idempotency | UI-02-D8 | 現行の create_receiving は備考を除く同一内容の再送だけ元の結果を返す。D-191 の確定は §61.6 で版と結果を照合し、備考を含めて編集を止める。 | 確定したか分からない入庫を別伝票にして二度入れない。 |
| REQ-201 / submit | UI-02-D9 | 入庫確定中はヘッダ、明細、商品追加、戻る/リセット導線を disabled にし、中断可能に見せない。 | backend は単一 TX。UI だけで cancel 可能に見せると在庫反映状態を誤認させる。 |
| REQ-201 / result | UI-02-D10 | 入庫確定後は record_id、登録明細数、stock_warnings、`idempotent_replay` の有無と、保存した商品の一覧（商品コード・商品名と、行ごとの「在庫を見る」）を表示し、「続けて入庫」の導線を出す。「在庫を見る」は商品と在庫の画面を `/products?q=<商品コード>&selected=<商品コード>` で開き、その商品の行の状態（在庫切れ・在庫少・在庫あり、[58](58-ui-stock-inquiry.md) 契約 H）と詳細を出す（D-138、proposed・未実装。今の build は「在庫照会へ戻る」で `/stock` を引数なしで開く）。画面の上の戻る導線は「商品と在庫へ」（`/products` を引数なしで開き、全商品の一覧が出る。[50](50-ui-product-list.md) UI-01a-D1）。 | 店頭作業では連続入庫があり得る。保存済みの証跡は record_id と件数で確認できるようにする。入れた後に時々、限られた商品について在庫が最低限要る数に達したかを確かめる（店主の答え Q-102・TD-423）ので、確かめたい商品だけを 1 回で開ける（Fluent 2 *Relevant*、DSR-19）。引数なしの一覧へ行かせて入れた商品を探し直させない（packet 段 1 の E-02）。限定: `q` は部分一致なので、その商品コードを含む商品が表示件数（既定 100）を超えて該当の商品が 1 ページ目に無いと、`selected` は外れて行は開かない（[58](58-ui-stock-inquiry.md) §58.4。一覧は `q` で絞られたまま残り、pager で届く。データは失わない）。保存の結果から完全一致の 1 行だけを出す形は採らない（統合の画面に別の表示の形を足す）。捨てた案: 保存の結果に在庫の数を出す（保存の結果は保存の後の在庫を返さず、商品ごとに読み直しが要る。基準との比べも出せない）、入れた全商品だけを出した一覧へ行く（商品コードの一覧で絞る検索が無く、command の型を変える）。 |
| REQ-201 / list | UI-02-D11 | 画面下部に最近の入庫記録を `listReceivings(1, 10, null, null)` で表示する。問屋（選んでいなければ `—`）と伝票の日付（null は `届いた日と同じ`）の列を持つ（D-178）。詳細表示・編集・削除は初回実装では扱わない。 | CMD-02 の一覧契約を UI から疎通確認でき、直近伝票の保存結果も確認しやすい。詳細/取消は業務影響が大きく別設計にする。 |
| REQ-201 / cache | UI-02-D12 | 入庫確定時の invalidation は [D-052](../decision-log.md) C4（D-191 では新規行に C1・C23 も適用）と `src/lib/invalidation-contract.ts` を正本とする。 | 入庫で変わる在庫・履歴とその consumer を table.column 導出で一貫して stale 化し、画面側の key 列挙を廃止する。 |
| REQ-201 / UI-02 | UI-02-D13 | Windows native L3 は owner 目視確認を必須にする。確認対象は navigation、取引先候補、商品検索/スキャン相当 Enter 追加、同一商品数量加算、cm 表示、validation、入庫確定中 disable、結果表示、recent list、在庫を見る（D-138 の後。今の build は在庫照会）、新商品入力・再開（D-191 で追加）。 | 新規 operator-facing screen であり、連続入力・日本語商品名・フォーカス戻しは CI だけでは判断しづらい。 |
| REQ-201 / product add suggest | UI-02-D14 | 商品追加欄に live 候補プレビュー（catalog ⑮ ProductAddSuggest / SPEC-SUGGEST-D1〜D11）を追加する。Enter commit 経路（UI-02-D4）とフォーカス戻し（UI-02-D5）は不変。lock source は UI-02-D19 の form lock ref（suggest 層は同じ ref を `isLocked()` として読み、保存 event の中で `invalidateAndClose()` を同期で呼ぶ。新しい lock は作らない）、候補確定は既存の複数件候補テーブル選択と同一 handler。 | variant B。純 autocomplete 型（Enter 追加廃止）はスキャナ Enter が候補 async 読込み前に届くため退行・不採用（owner 方針 2026-08-04）。契約正本は catalog ⑮ に一元化し、画面 doc には画面固有の結線のみ置く（5 画面複製 drift 防止）。 |
| REQ-209 / SPEC-PRV-D8 | UI-02-D15 | 入庫確定時に `ReceivingCreateResult.cost_diffs` があれば原価差分ダイアログを開き、入庫記録が保存済みであることを明示したうえで、商品ごとに「マスタ原価をこの実原価に更新する」か見送る。承諾時は `revise_product_price` を新売価 = 現売価据え置き、新原価 = 入庫実原価で呼ぶ。見送り時は入庫記録を残したまま、商品マスタの原価を変更しない。 | 手芸用品以外は入庫伝票が価格改定の唯一の導線。自動上書きは約定値引きを恒久化する恐れがあるため、商品ごとの確認を必須にする。見送りは無記録とし、差分が残れば次回入庫で再提示する。 |
| REQ-201 / REQ-206 / return | UI-02-D16 | 保存結果と recent list の「詳細を見る」は、search state を含む現在の `/inventory/receiving` URL を `returnTo` として入庫記録詳細へ送る（DSR-18）。 | 詳細確認後に入庫作業画面へ戻れるようにする。送信・検証・fallback の横断規範は DSR-18 を正とし、本書では入庫画面の producer だけを固定する。 |
| REQ-201 / scope | UI-02-D17 | 取り寄せ（客注）の品が届いたときは入庫に記録しない（owner の決定、repo 外の回答台帳 TD-350、2026-10-20）。アプリの検査・画面の文言は足さず、決まりを本書に置く。 | [project-memory](../project-memory.md) の Store Premises Facts の棚卸しの項: 取り寄せは先払いで、受注の時点で JAN が分からないことがあるのでレジで部門キーで打ち、先払いの取り寄せ品はお渡し待ちの間に棚卸しになっても数えない。店の在庫として数えない品を入庫に記録すると、在庫数に入ってしまう。 |
| REQ-201 / REQ-301 / navigation | UI-02-D18 | search の `productCode`（商品コードの string、1〜100 文字）で開いたら、その商品を `getStockDetail(productCode)`（完全一致）で読み、廃番でなければ商品追加欄から 1 件を追加したときと同じ明細を 1 行入れる（数量 1、原価はマスタの原価）。入れた後は URL から `productCode` を外す（`replace`。F5 で 2 行目を入れない）。この `replace` は明細を入れるのと同じ event の中か前に行い、入れた後の再描画を待つ別の effect に分けない（入力が変わると離脱の guard〈`src/hooks/useUnsavedChangesWarning.ts:15` の `shouldBlockFn: () => isDirty`、`src/features/receiving/ReceivingPage.tsx:204` で結線〉が同じ route の search の `replace` も止め、開いた直後に破棄の確認が出て URL に `productCode` が残るため）。見つからない・廃番なら明細を入れず、商品追加欄の下に「商品コード {code} の商品は入庫に追加できません（見つからないか廃番です）」を出す。商品と在庫の画面の行の詳細の「入庫記録」が使う（[58](58-ui-stock-inquiry.md) §58.7。詳細は廃番の商品にこの導線を出さない）（D-138、proposed・未実装）。 | 届いた商品を在庫を見た画面からそのまま入庫へ進め、商品を入れ直させない（Fluent 2 *Relevant*）。商品コードの部分一致の検索（Enter の経路）でなく完全一致で読み、似たコードの商品を入れない。捨てた案: 事前入力しない（今の build。入れ直しの手間が残る）、Enter の経路を再生する（部分一致で候補が出ることがある）。 |
| REQ-201 / async result gate | UI-02-D19 | 商品追加欄の直接検索（UI-02-D4 の Enter・SPEC-SUGGEST-D11 の数字確定・検索ボタン）の応答の採否は、[64](64-ui-disposal.md) UI-05-D15 と同じ形の form lock ref と検索の世代 ref で決める。lock ref は render 中に同期せず、保存 event の先頭で lock、validation・command の失敗の event と reset event（リセット・「続けて入庫」）で unlock、入庫確定成功の後は lock のまま。世代 ref は保存 event の先頭と reset event で進める。直接検索は始めた時点の世代を持ち、応答を、成功・失敗と 0 件・1 件・複数件のどれでも、世代が変わったか lock 中なら捨てる（明細・候補の一覧・案内の文のどれにも反映しない）。明細へ足す handler（直接検索の 1 件・複数件の候補の選択・live 候補の確定）は lock ref を読む。商品を非同期に読んで明細へ足す別の経路（UI-02-D18 の `getStockDetail`、D-138 で未実装）も、実装するときはこの gate に従う。 | 検索を始めた render の `isFormLocked` だけを見ると、入庫確定中・入庫確定成功の後（result panel の表示中）・リセットや「続けて入庫」の後に届いた応答を採る。入庫確定成功の後に採ると result panel が消えて lock が外れ、入庫確定成功で新しくなった key で、前の明細に遅れた商品を足した入庫の記録がもう 1 本できる（2026-11-03 の調べ、vitest の probe で 2 回の create と別の key を確かめた）。UI-02-D9（入庫確定中は商品追加をさせない）と §61.5 の「入庫確定後はフォーム本文を操作不可にする」の是正。保存の開始でも世代を進めるので、保存を押す前に始めた検索は保存の結果によらず捨てる（保存の失敗の後は検索欄の文字が残り、Enter で同じ検索をし直せる）。応答を採る `updateValues` が検索を始めた render の `failedSignature` を見て key の更新を誤る経路も、この捨て方で閉じる。lock ref を世代と別に持つのは、世代と render の disabled が覆わない、保存の click から pending の render までの窓（その間に始まる検索・候補の選択）を閉じるため（UI-05-D15 の型。この窓は jsdom の test で観測できず、保存の event の先頭の代入の順を構造の検査で見る）。不採用: 応答の検索語や form の中身を照らす（同じ語の再検索・同じ中身の form を見分けられない）、5 画面の共有 hook に括り出す（gate は数行で、どの event で世代を進めるかの結線の test は hook にしても画面ごとに要る。catalog ⑮ D9 の「commit 経路のコードの共通化・移動は行わない」とも合う）。 |

## 61.2 Component / Route 構成

```text
src/
  routes/
    inventory/
      receiving.tsx
  features/
    receiving/
      ReceivingPage.tsx
      components/
        ReceivingHeaderForm.tsx
        ReceivingProductSearch.tsx
        ReceivingItemTable.tsx
        ReceivingRecentList.tsx
        ReceivingResultPanel.tsx
      hooks/
        useReceivingForm.ts
        useReceivingOptions.ts
      lib/
        build-receiving-request.ts
        receiving-validation.ts
        receiving-row-utils.ts
        test-fixtures.ts
```

`receiving.tsx` は route と title を管理し、画面本体は `ReceivingPage` に委譲する。`ReceivingPage` は form state、queries、mutation、query invalidation、子コンポーネントへの props 配線を担当する。DTO 組み立てと validation は `lib/` の純関数へ分け、component test と unit test の両方から検証する。

## 61.3 State Model

| State | 意味 | 主な表示 | 次の action |
|---|---|---|---|
| `editing` | 入庫ヘッダ/明細編集中 | header form、商品追加欄、明細表、最近の入庫一覧 | `add_product` / `update_row` / `submit` |
| `searching_product` | 商品追加欄で検索中 | 商品追加欄 loading | `product_found` / `product_candidates` / `product_not_found` / `search_failed` |
| `submitting` | createReceiving 実行中 | form disabled、spinner + 「入庫を記録しています」 | `submit_succeeded` / `submit_failed` |
| `result` | 保存完了 | result panel（保存した商品の一覧と行ごとの在庫を見る）、続けて入庫 | `reset_for_next` / navigation |
| `submit_error` | 保存失敗 | Alert + 入力保持 + 再実行 | `submit_same_request` / `edit_as_new_attempt` |

商品検索の応答の採否は UI-02-D19 に従う。`submit` event は mutation 呼出しより先に form lock ref を lock して検索の世代を進め、validation・command の失敗では入力を保持したまま unlock する。success は `result` と同じく lock を維持し、リセットと `reset_for_next` で unlock して世代を進める。世代が変わる前に始めた `searching_product` の応答（`product_found` / `product_candidates` / `product_not_found` / `search_failed` のどれも）は捨てる。

フォーム state は `receivingDate`, `slipDate`（直していなければ null。UI-02-D20）, `wholesalerId`, `supplierId`, `note`, `rows`, `idempotencyKey` を持つ。`rows` は `productCode`, `productName`, `stockUnit`, `currentStockQuantity`, `quantity`, `costPrice` を持つ UI 内部型とし、command payload には `product_code`, `quantity`, `cost_price_centi` だけを送る。`submit_error` 後に同内容を再送する場合は `idempotencyKey` を保持し、入力を編集して再送する場合は新しい `idempotencyKey` を採番する。

## 61.4 Command / DTO Contract

UI-02 実装 PR では以下を generated binding に出す。

| Command / Type | Existing backend | UI-02 usage |
|---|---|---|
| `commands.createReceiving(req)` | Rust command は既存、generated 未対応 | 入庫ヘッダ + 明細を保存 |
| `commands.listReceivings(page, perPage, dateFrom, dateTo)` | Rust command は既存、generated 未対応 | 最近の入庫記録を表示 |
| `ReceivingCreateRequest` | BIZ type は既存、`specta::Type` 未対応 | create payload |
| `ReceivingItemInput` | BIZ type は既存、`specta::Type` 未対応 | 明細 payload |
| `ReceivingCreateResult` | BIZ type は既存、`specta::Type` 未対応 | 保存結果 |
| `CostDiff` | SPEC-PRV-D8 で追加 | 商品コード・商品名・マスタ原価・入庫実原価の差分 |
| `commands.reviseProductPrice(input)` | 実装 A で生成 | 差分承諾時のマスタ原価更新（新売価は現売価据え置き） |
| `ReceivingRecordWithSupplier` | DB type は既存、`serde::Serialize` のみ | 最近の入庫一覧 |

`createReceiving` payload:

```text
{
  idempotency_key: string,
  supplier_id: number | null,
  receiving_date: "YYYY-MM-DD",
  slip_date: "YYYY-MM-DD" | null,
  wholesaler_id: number | null,
  note: string | null,
  items: [{ product_code: string, quantity: number, cost_price_centi: number }]
}
```

`listReceivings` は `perPage=10` を初期値とし、CMD/BIZ の上限200を UI から超えない。

`ReceivingCreateResult` は既存 field に `cost_diffs: CostDiff[]` を追加するだけで、既存 consumer は無視できる。idempotent replay は空配列を返す（SPEC-PRV-D8）。

## 61.5 表示 / 操作

- PageHeader title は `入庫記録`、subtitle は仕入れ商品の到着時に在庫へ反映する作業であることを短く示す。
- ヘッダは `届いた日`（既定は今日。欄の下に「品物が店に届いた日です。後から入れるときは、届いた日を選んでください。」を出す。D-170）、`伝票の日付`（任意。既定は届いた日。欄の下に「納品書の日付です。届いた日と違うときだけ直してください。」。UI-02-D20）、`問屋`（任意。既定は `選ばない`。欄の下に「納品書の問屋を選びます。年末の棚卸しで、翌年の請求になる仕入れを分けるのに使います。」）、`取引先`（任意）、`備考`（任意）を置く。取引先・問屋の取得失敗時は警告を出し、未指定の保存は許可する。
- 商品追加欄は `商品コード・元JAN・店内コード・商品名で追加` とし、Enter で検索する。候補が複数ある場合は小さな候補リストで商品コード、商品名、部門、現在庫を見せる（catalog ⑮ の取引 4 画面の先頭の列。今の build の候補は現在庫の列を持たない〈packet 段 1 の X-02〉、D-138 の runtime で正本に合わせる）。
- 商品追加欄は入力中に live 候補プレビュー（商品コード・商品名・部門、最大 5 件 + 超過 footer）を表示する（UI-02-D14、挙動契約は catalog ⑮ SPEC-SUGGEST-D1〜D11）。候補は ↓/↑ または click で選択でき、候補未選択の Enter は従来どおり検索を実行する。入力値が変わると候補は即座に閉じる。
- 現行の未登録時の離脱は次の D-191 で置き換える。取引先をその場で追加するときの UI-02-D3 は変えない。
- 明細表は商品コード、商品名、部門、現在庫、単位、入庫数量、原価（見出しは `原価（税抜）`。UI-02-D7）、行削除を表示する（先頭の 4 列は catalog ⑮ の取引 4 画面の共通。今の build の明細は部門・現在庫の列を持たない〈X-02〉、D-138 の runtime で正本に合わせる）。長さの商品の現在庫は m で出し、`m` の商品の数量は m で入力する（[共通規則](10-common-rules.md) SPEC-UNIT-D3）。
- 明細が 0 件の場合、保存ボタンは disabled にし、理由を「商品が追加されていません」と表示する。
- 保存ボタンは `入庫を記録`。保存成功後は result panel へ移り、フォーム本文は操作不可にする。保存結果の「詳細を見る」は UI-02-D16 に従って現在の入庫画面 URL を `returnTo` として送る。保存結果や保存系エラーの Alert はページ先頭側に出るため、保存成功または command 失敗時はページ先頭へスクロールする。
- 保存成功時に `cost_diffs` が 1 件以上なら原価差分ダイアログを表示する。説明文は、入庫の記録は保存済みであること、「マスタ原価をこの実原価に更新する」を選ぶと商品マスタの原価が今回の実原価に変わること、「見送って閉じる」を選ぶと入庫記録はそのまま残り商品マスタの原価は変わらないこと、の 3 点を明記する。各カードは商品名を一意見出しとして、商品コード・マスタ原価・今回の実原価を日本語ラベルで示し、状態を色だけに依存させない。「マスタ原価をこの実原価に更新する」は商品単位で実行し、成功 / 失敗を同じカードで判別できるようにする（UI-02-D15 / DSR-16）。更新成功後はカードのマスタ原価表示を更新後の値へ反映する。全行の更新が完了した場合、ダイアログ下部の閉じるボタンの文言を状態対応（「閉じる」）に変える。原価差分ダイアログは明示ボタンのみで閉じる（外側クリック・Escape・× では閉じない）。
- **伝票がグループコードのセール仕入れ（TD-1370）**　色ごとの単品と数量を特定できるときは、その単品に入庫する。伝票の番号で単品のJANを置き換えない。売価を維持して対象の色だけ原価を変更しても、[入庫明細の実原価](../db-design/transaction-tables.md)は残る。
- **通常原価に戻す（TD-1372・1373、追加要件・未実装）**　[色別の販売数が仕入れ数に達した品](../project-memory.md#仕入れと品出し)は、やることから商品・色・現在の原価・戻す金額を見て1回の操作で通常原価に戻せるようにする。仕入れ前後の販売が同じ精算に含まれて区別できないときは、対象になる数量を先に確認する。色が未解決の売上を推測で足さない。戻すときは売価・在庫数・入庫明細の原価を変えない。[訂正や再入荷などの扱い](../Plans.md#製品の未決判断)は検討中。
- 最近の入庫一覧は日付、伝票の日付、問屋、取引先、備考、記録日時を表示する（UI-02-D11）。「詳細を見る」は UI-02-D16 に従って現在の入庫画面 URL を `returnTo` として送る。作成画面内に詳細本文、編集、取消は出さない。

### 入庫1件の開始から確定まで（UI-02-D21、REQ-201、D-191、実装待ち）

1. **入庫を開く**。前の入力があれば、問屋、届いた日、主な品名、最終保存日時と「続きを開く」「別の入庫を始める」を示す。下書き一覧と最近の入庫済み一覧を分ける。確定待ちは入力中と同じ一覧で状態を示し、編集や削除を許さず、元の要求の照合から始める。確定済みは入庫済みの「確定結果を見る」から辿れる。読込み失敗なら再試行を案内し、0件と決めつけない。既存の下書きに別伝票を混ぜない。下書きのID・品名・入力を URL に載せず、詳細からの returnTo は従来どおり。将来の UI-02-D18 で商品を指定しても、選ぶ前に明細を変更しない。続きなら元の内容を開き、指定品を足すには明示操作が要る。新規なら初期行だけでは保存せず、検索条件を消す操作で再加算しない。
2. **商品を読む**。候補を選択した Enter はその1品だけ。未選択の番号入力は [20](20-io-product-repo.md) の完全一致で照合する。先頭ゼロを保ち、全角数字の貼付けも同じ半角数字列になる。商品名は従来どおり検索。番号の部分一致は手で選べるが自動加算しない。廃番は入庫候補から外す。廃番だけなら商品名と廃番であることを表示し、誤って復活させない。別商品を追加する確認には廃番も含める。候補取得に失敗したら再検索。候補一覧の表示件数で一意と決めない。
3. **既存品と新色**。登録済みの現行品は商品キー、入力中の新規品は行IDで重複を除く。同じ元JANの編集中の新色があれば行も候補に出し、複数なら必ず選ぶ。未完成の行は編集へ戻す。既存品だけ1件なら UI-02-D6 の加算。箱のJANなら「毛糸 赤 3玉 → 4玉」「別の色だった」を追加欄のそばに出す。押したら直前の変更だけ戻す。増やした行は変更直前の入力文字列、作った行はその行だけ外す。原価や他の行を保ち、箱のJANを入れた新色の行を開く。青を3玉と入力したら3玉。青をやめても赤は3玉のまま。時間だけでは消さず、次の読取り・対象行の変更・伝票切替・確定・再起動で古い訂正を無効にする。再開時も明細の直接訂正はできる。
4. **未登録**。「＋ 新商品・別の色を追加」は常に選べ、0件からも同じ [入力表](51-ui-product-form.md) を入庫画面内で開ける。検索語を自動でJANにしない。問屋をメーカーにしない。取引先の選択・追加は UI-02-D3 に従い、新商品と違って追加した取引先はその場で登録済みになる。既存商品を使う場合は既存行への数量反映を確認する。「明細に追加」では新商品の印を付けて下書きに戻す。入力中の表も下書きに含める。表を閉じるだけなら続きが残り、明示して追加をやめた行だけを外す。先の入力やスクロール位置を維持し追加欄へ戻す。未完成行を黙って除いて確定しない。
5. **中断・再開**。初期値・検索・空行だけでは作らず、変更を自動保存する。1伝票ずつ保存を直列化し、書込み中の編集は最新の内容を次に保存する。最新の版を確認するまで「保存中」、確認後に「下書き保存済み」。失敗は「保存できませんでした」と再試行を出す。保存済みの伝票を空にした場合も、最後の入力を外す前に下書きの削除を確認する。削除しない場合は入力に戻る。個別の「下書きを削除」は問屋・日時・品名と対象を示して確認し、直後の「削除を取り消す」と削除済み一覧からの復帰を用意する。自動保存に UI-02-D9 の全面ロックを使わない。切替・離脱は [§6.11](../UI_TECH_STACK.md) に従う。
6. **確定**。今回の受取数だけを行ごとに示し、異なる数量の種類を合算しない。番号や通常原価は勝手に確定しない。表の確認、最新の下書き保存、[入庫確定](31-biz-inventory-service.md) を順に行う。UI-02-D9 の間は操作を止め、検索・サジェスト・直前の訂正を無効にする。読取り順を保ち、切替前の応答や IME 確定後の Enter を重複適用しない。確定成功時にだけ入力中から外し、新しい品と既存品の番号変更、必要な値札・レジ反映を示す。入庫済みの表示を先に出し、原価差は UI-02-D15 に従う。キャッシュの再取得失敗で確定をやり直させない。
7. **検品の過不足**。各3玉の5色で赤2・青4・他各3が届き青の余分を引き取らないなら、赤2・青3・他9の14だけを入庫。赤不足1と青余分1は別の未完了分で、解決まで保持する仕入れ管理は [後続](../Plans.md)。今回の下書きで管理・精算したことにしない。伝票の代表番号だけで色をまとめない。

## 61.6 Error / Recovery

- 商品検索失敗: 商品追加欄の近くに Alert を出し、既存明細は保持する。
- 0件なら「該当する商品がありません」と表示する。現行の「商品登録へ進む」は別画面に移り、未保存の入庫内容を失う。D-191 ではその場の表を案内する。
- 取引先取得失敗: 警告を出し、取引先未指定の保存は許可する。
- 日付不正、届いた日より後の伝票の日付、明細 0 件、数量 0 以下、原価負数: command 呼び出し前に日本語 field error を出す。
- 問屋取得失敗: 警告を出し、問屋を選ばない保存は許可する。
- frontend validation error: エラー箇所が明細表や入力欄の近くに出るため、ページ先頭へはスクロールしない。
- BIZ validation error: form state を保持する。入力を修正して再送する場合は新しい `idempotencyKey` を採番し、同じ key で異なる fingerprint を送らない。
- 現行の create_receiving は同内容なら同じキーで再送する。D-191 は確定前のエラーなら行と欄を示し、下書きを保つ。発番待ち・枯渇は理由と対象品、再開方法を示す。確定結果の不明時は編集・削除・別キー送信を止め、再起動後も [44](44-cmd-inventory.md) で元の版を照合する。入庫されていないと確認できるまで別の要求にしない。
- idempotent replay: result panel に「同じ内容の再送として処理済み」と表示し、二重登録ではないことを示す。
- 原価差分更新失敗: 入庫保存の成功表示は維持し、該当商品の差分行だけ再試行可能にする。見送りは記録せず閉じられ、次回入庫で差分が残れば再提示される。
- 保存の開始・リセット・「続けて入庫」の前に始めた商品検索の応答: 成功・失敗と件数によらず、明細・候補・案内の文に出さない。result panel を消さず、次の保存の payload に載せない（UI-02-D19）。保存の失敗の後は検索欄の文字が残り、operator は同じ検索をし直せる。

## 61.7 Cache / Navigation

- 確定成功時は UI-02-D12 に従う。具体的な query key 集合は `src/lib/invalidation-contract.ts` だけに置く。
- `navigation.ts` の UI-02 は `to: "/inventory/receiving"`, `status: "active"` に切り替える。
- 商品と在庫の画面の行の詳細から入庫へ遷移する場合は `?productCode=...` でその商品を明細に入れて開く（UI-02-D18、D-138）。今の build は事前入力しない。
- 現行の明細・ヘッダの未保存判定は、D-191 では最新の下書き保存の成否と確定状況に置き換える（UI-USW-D1〜5）。

## 61.8 Non-scope / Follow-up

- 入庫作成画面内での入庫伝票詳細表示、編集、取消。履歴調査用の詳細 route は `65-inventory-record-traceability.md` §65.10 の横展開 slice で扱う。
- 入庫明細の CSV import。
- 入庫の確定前に新商品だけを先に正式登録する操作。
- グローバル barcode scan detection。
- cm / m 表示切替。
- 仕入先別原価履歴、発注書連携、レシート/納品書画像添付。
- 入庫後の PLU 書出し誘導。

## 61.9 Test Focus

- UI-02-D1: `/inventory/receiving` route で page title と navigation active が一致する。
- UI-02-D2: `createReceiving` / `listReceivings` が generated binding に存在し、ad hoc invoke を使わない。
- UI-02-D3: `listSuppliers` 失敗時も取引先未指定保存が可能。取引先欄は picker dialog 経由で選択・追加できる（検索 / 追加 / 自動選択で閉じる）。
- UI-02-D4/D5: 現行の Enter 検索を D-191 で番号の完全一致、部分一致だけ、廃番だけ、編集中の色、別色訂正、0件からの追加に分けて試す。
- UI-02-D6: 同一 `product_code` の再追加で数量が +1 され、重複行を増やさない。
- UI-02-D7: 数量/原価（小数 2 桁の円・1/100 円の送信）validation と長さの商品の m の入力と表示。原価差分の dialog の原価は SPEC-UNIT-D5 の formatter（`¥83.33`）で出し、更新は `new_cost_price_centi`（UI-02-D15）。
- UI-02-D8: 従来の再送に加え、D-191 は確定待ちの保存直後と入庫確定直後の各時点で終了し、再起動・更新を挟んでも一覧から同じ要求を照合できる。再送で商品や入庫が増えない。
- UI-02-D9: submitting 中は戻る/リセット/入力/商品追加が disabled になる。
- UI-02-D10: result で record_id、明細数、warning、idempotent replay が読め、入庫確定時にページ先頭へスクロールする。保存した商品ごとの「在庫を見る」を押した先の `/products` で、route の parse の後の `q` と `selected` が商品コードの string（`1234567890123` のような数字だけの値でも）で、その行が開く（href の文字列は見ない。router の直列化は数字だけの値を引用符つきで出す）。引数なしの在庫の画面への link が無い（D-138）。
- UI-02-D18: `productCode` で開くと明細が 1 行入り URL から外れる、F5 で 2 行目が入らない、見つからない・廃番は明細を入れず案内を出す（D-138）。
- UI-02-D11: 最近の入庫一覧を取得し、空/取得失敗/成功を表示できる。問屋と伝票の日付（`—`・`届いた日と同じ`）が出る。
- UI-02-D20: 伝票の日付の既定が届いた日で、届いた日を変えると直していない伝票の日付も追い、直した後は追わない。直した伝票の日付と選んだ問屋が要求に入り、直していなければ null を送る。届いた日より後の伝票の日付は保存の前に止まる（問屋を選んでいなくても）。
- UI-02-D12: 確定成功時の再取得先を独立の test oracle と照合する。既存品だけなら D-052 C4、新規行を含めば C1・C23・C4 の和。下書きだけの保存では在庫を再取得しない。
- UI-02-D13: Windows native L3 で連続入力、フォーカス戻し、日本語表示、保存結果を確認する。
- UI-02-D15: 保存完了時だけ原価差分ダイアログが出て、空配列 / idempotent replay では出ない。説明文から「入庫は保存済み」「更新時は商品マスタ原価が今回の実原価へ変わる」「見送り時は入庫記録を残して商品マスタ原価を変えない」の 3 点を読め、複数商品は一意見出しで識別できる。「マスタ原価をこの実原価に更新する」が `reviseProductPrice` を現売価据え置き・入庫実原価で呼び、見送りは無記録である。
- UI-02-D16: 保存結果と recent list の「詳細を見る」が、現在の入庫画面 URL を `returnTo` として送る。
- UI-02-D19: 入庫確定中・確定成功の後（「続けて入庫」の前）・「続けて入庫」の後・リセットの後・保存の失敗の後に届いた、それより前に始めた検索の応答（成功の 1 件・複数件・0 件、失敗）を反映しない。確定成功の後に届いても result panel が残り、create は 1 回だけ。その後に始めた検索は反映する。保存 event の先頭で lock ref と世代を `mutate` より前に更新する（jsdom の test で観測できないので、code の順の構造の検査で見る）。

- UI-02-D13・D21 の後続 Windows 確認。入庫記録で赤3玉を読み青の箱で4玉 → 別の色だった → 赤3玉。青の入力途中で別画面へ移り、×・Alt+F4 と再起動も試す。保存中は保護され、保存済みなら警告なく同じ伝票1件を再開できる。失敗時は再試行できる。確定後は入庫済みだけが残る。件数・商品・割当・数量・税抜額は合成データで自動照合する。

## 61.10 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-12-02 | 翌年の仕入れ（PR #316、D-178） | UI-02-D20（伝票の日付と問屋の欄）を追加し、UI-02-D11 の最近の入庫に問屋と伝票の日付の列を足した。§61.3・§61.4・§61.5・§61.6・§61.9 を合わせた（[Plan Packet](../plans/2026-11-30-stocktake-next-year-purchases.md)）。 |
| 2026-11-25 | 日付の欄の名（D-170、導入の前の関門 16 を閉じた） | §61.5 のヘッダの日付の欄の名を `届いた日` にし、欄の下の案内を置いた。冒頭の D-118 の注記を店の答え（TD-888）に合わせた。 |
| 2026-11-16 | 原価の欄の税抜（PR #260） | UI-02-D7 に明細の原価の列の見出し `原価（税抜）` と欄の名 `<商品コード> の原価（税抜）` を置いた（D-128 (1)）。 |
| 2026-11-11 | 導入の前の関門 13 の実装（`docs/plans/2026-11-03-stale-direct-search-guard.md`、PR #237） | UI-02-D19・UI-02-D14 を実装した（`ReceivingPage.tsx` の form lock ref と検索の世代 ref、suggest の `isLocked` を lock ref に）。§61.3・§61.6・§61.9 の「未実装」を外した。test は `ReceivingPage.stale-search.test.tsx`。 |
| 2026-11-03 | 導入の前の関門 13 の起票（plan-first、`docs/plans/2026-11-03-stale-direct-search-guard.md`） | UI-02-D19 を追加（未実装）: 直接検索の応答を form lock ref と検索の世代で採否する。UI-02-D14 の lock source を UI-02-D19 の lock ref に改めた（未実装）。§61.3・§61.6・§61.9 を合わせた。2026-11-04 の計画の review round 1 で、lock ref を残す理由と §61.9 の保存 event の lock の確かめ方（構造の検査）を直した。 |
| 2026-10-23 | docs の小口（[Plan Packet](../archive/plans/2026-10-23-docs-small-batch.md) の S5） | UI-02-D17 を追加: 取り寄せ（客注）の品を入庫に記録しない決まり（TD-350）。 |
| 2026-09-10 | PR #50 | 取引先ピッカー runtime を反映。検索・追加後の自動選択と指定なしへの復帰を実装。 |
| 2026-09-10 | PR #49 / DSR-24 | owner Human Gate round 1（2026-09-10）に基づき、UI-02-D3 の defer を解除し、取引先欄へ picker dialog と追加導線を適用。§61.9 に picker dialog の検索・追加・自動選択で閉じるテスト観点を追加。 |
| 2026-08-30 | PR #20 / DSR-18 | UI-02-D16 を追加し、保存結果 / recent list の詳細導線に入庫画面への `returnTo` 送信契約を設定。 |
| 2026-08-30 | UI 表示磨き batch 第 2 弾 design sync | UI-02-D15 の説明文 3 点と、複数商品の一意見出し契約を明記。 |
| 2026-08-22 | 価格改定支援 design-first | SPEC-PRV-D8 / REQ-209 の保存後原価差分ダイアログ（UI-02-D15）を追加。 |
| 2026-08-05 | product add suggest design | UI-02-D14 新設: 商品追加欄の live 候補プレビュー（正本 = catalog ⑮ SPEC-SUGGEST-D1〜D10）。Enter commit 経路・フォーカス戻しは不変。 |
| 2026-08-03 | UI safety net implementation | 入庫 form の dirty 判定を共通離脱ガードへ接続し、保存中 / 保存結果の非 block を実装。 |
| 2026-06-28 | Save result visibility follow-up | 保存成功または command 失敗時はページ先頭へスクロールし、result panel / Alert が画面内に入るようにした。frontend validation は近傍表示のためスクロールしない。 |
| 2026-06-25 | UI-02 Design Phase | route、generated command 方針、商品追加/スキャン前提、明細 validation、冪等キー、query invalidation、recent list、Windows native L3 を整理。 |
