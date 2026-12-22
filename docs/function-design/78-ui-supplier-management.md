# 78. UI-15: 取引先管理

> 対応仕様: REQ-106, REQ-107, REQ-108
>
> 入力ドキュメント: `docs/function-design/20-io-product-repo.md`、`docs/function-design/30-biz-product-service.md`、`docs/function-design/40-cmd-product.md`、`docs/db-design/master-tables.md`、D-052、D-075、D-078、D-178

## 78.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: UI-15 は取引先（メーカー/ブランド）の complete master data を name 昇順で表示し、追加、インライン改名、重複統合を安全に行うシステム管理画面である。各行に関連商品数と入庫記録数を表示し、統合前に影響範囲を operator が判断できるようにする。

**シグネチャ**: frontend の境界は generated `commands.listSuppliersWithUsage` / `commands.createSupplier` / `commands.renameSupplier` / `commands.mergeSuppliers` と各 DTO である。CMD の inline 署名は複製せず、[40-cmd-product.md](40-cmd-product.md) を正とする。

**処理ステップ**: 画面到達時に usage 付き一覧を取得する。追加は既存 command を流用し、改名は対象行内で確定する。統合は消す側の行から開始し、残す側を選んだ後に影響件数と不可逆性を確認して実行する。成功後は該当 query を再取得し、失敗時は入力と選択を保持する。

**エラーハンドリング**: 一覧取得、追加、行単位の改名、統合を別の失敗境界に分ける。1 操作の失敗で正常な他行を隠さず、日本語の error と同じ場所からの再試行導線を出す。

## 78.1 位置付け（SPEC-SUP-D1 / SPEC-SUP-D2 / SPEC-SUP-D10）

UI-15 は、漸進追加で生じた表記揺れや同一メーカー/ブランドの重複を是正する operator-facing 画面である。route は `/settings/suppliers`、route file は `src/routes/settings/suppliers.tsx`、画面本体は `src/features/suppliers/SupplierManagementPage.tsx` とする。サイドバーの見出しの無い組の「取引先管理」から到達する。

取引先の単独削除は提供しない。重複は統合で解消し、約 80 社の事前一括投入も本画面では扱わない。追加導線は REQ-106、改名・統合は REQ-107 の要求正本に従う。問屋（納品書を出す仕入先）は取引先（メーカー/ブランド）とは別の master で、同じ画面の「問屋」の節で登録・修正する（§78.7a、REQ-108、[D-178](../decision-log.md)。D-075 (6) の「問屋は持たない」を改めた）。

## 78.2 Design Intent Trace

| Spec / requirement ID | 設計判断 | 理由 / 捨てた案 |
|---|---|---|
| SPEC-SUP-D1 / SPEC-SUP-D10 | 改名・統合・専用管理画面だけを Deferred から解除し、単独削除・事前一括投入は解除しない。問屋は `suppliers` に入れず、別の master（`wholesalers`）として SPEC-SUP-D12 で扱う（D-178）。 | typo と重複は日常運用で回復手段が必要だが、単独削除は参照の扱いが危険で統合により主要場面を代替できる。 |
| SPEC-SUP-D2 | `/settings/suppliers` のシステム管理画面に、name 昇順一覧・usage 件数・「新しい取引先を追加」を置く。同画面に名前検索 input + scroll 一覧（取得済み一覧の client-side filter、箱の見た目は picker dialog と同じ、DSR-24）を併設する。 | 改名・統合は保守作業で、日常の商品管理操作と分ける。追加は既存の漸進補完を同じ画面からも行えるようにする。 |
| SPEC-SUP-D3 | 改名は trim、空文字拒否、同値 no-op、他行との同名衝突は統合案内付き validation とする。 | UNIQUE error の技術文言を見せず、重複解消の正しい次操作を示す。 |
| SPEC-SUP-D4 | 統合は products と receiving_records を残す側へ付け替えた後に消す側を削除する 1 transaction とする。 | 片側だけの付替えは FK 違反または過去記録の表示欠落を生む。 |
| SPEC-SUP-D5 | 改名時だけ `suppliers.updated_at` を更新する。 | 作成日時と名称変更日時を区別し、用途のない追加列は持たない。 |
| SPEC-SUP-D6 | 統合は「残す側の選択」→「影響件数 + 不可逆性の最終確認」の 2 段階にする。 | 別実体を誤統合した場合の自動復元手段がない。 |
| SPEC-SUP-D7 | rename は D-052 C21、merge は C22 の invalidation 契約を後続実装で追加する。 | UI-01b、UI-14、UI-15 の取引先名や products 系一覧を stale にしない。 |
| SPEC-SUP-D8 | 新規 wire は rename / merge / usage 付き一覧の 3 command。既存 list / create wire は変更しない。 | 既存画面を壊さず UI-15 に必要な境界だけを追加する。 |
| SPEC-SUP-D9 | navigation の見出しの無い組（`main`）に `ui-15` を登録し、route 到達テストを持つ。 | route 実装だけ存在して operator が到達できない failure class を防ぐ。 |
| SPEC-SUP-D11 | 取引先追加の成功時は DSR-19 に適合する完了 toast を出し、返された取引先と追加操作の完了を示す。 | 改名・統合には完了通知がある一方、追加だけ通知がなく、同じ管理画面内の操作結果が非対称だった。 |
| SPEC-SUP-D12（REQ-108 / D-178） | 取引先の一覧の下に「問屋」の節を置き、問屋の名前と「年内の境」を追加・修正する（§78.7a）。名前の検査は SPEC-SUP-D3 と同じ（trim・空の拒否・同名の拒否）。統合・削除・一覧の取込みは持たない。 | 年末の棚卸しの評価で、請求が翌年になる仕入れを問屋の締めで分ける（ADR SPEC-STK-CNT-D6 の「翌年の分」）。問屋は数が少なく（店が用意する対応表を見て画面から入れる。owner の決定 TD-1008 の O1-4）、取込みの機能は要らない。別の画面にしないのは、仕入先の master の保守を 1 か所で済ませるため。 |

## 78.3 画面構成

```text
src/
  routes/settings/suppliers.tsx
  features/suppliers/
    SupplierManagementPage.tsx
    components/
      CreateSupplierDialog.tsx
      SupplierUsageTable.tsx
      RenameSupplierRow.tsx
      MergeSupplierDialog.tsx
    hooks/
      useSuppliersWithUsage.ts
      useRenameSupplier.ts
      useMergeSuppliers.ts
```

- PageHeader: title `取引先管理`、メーカー/ブランドの追加・名称変更・重複統合を行う画面であることを 1 行で説明する
- 一覧上部: primary action `新しい取引先を追加`
- 一覧: `取引先名` / `関連商品数` / `入庫記録数` / `操作`。name 昇順で全件表示する
- 操作: 各行に `名前を変更` と `統合`。状態や失敗は日本語 text、role、icon、ボタン label で示し、色だけに依存しない
- URL search state、paging は持たない。名前検索は取得済み一覧を client-side filter する。利用規模は漸進補完された数十件を想定し、全件取得を維持する

usage 件数は `N件` と単位を付けて表示する。0 件も `0件` と明示し、空欄や色だけで意味を表さない。横幅が不足する場合も取引先名・2 件数・操作を隠さず、table の横スクロールで到達できるようにする。

## 78.4 CMD / DTO 契約（SPEC-SUP-D8）

| generated command / DTO | 用途 |
|---|---|
| `commands.listSuppliersWithUsage()` / `SupplierWithUsage` | name 昇順一覧。`id` / `name` / `product_count` / `receiving_record_count` |
| `commands.createSupplier(name)` / `Supplier` | 「新しい取引先を追加」。既存 wire を無変更で流用 |
| `commands.renameSupplier(supplierId, name)` / `Supplier` | インライン改名 |
| `commands.mergeSuppliers(sourceId, targetId)` / `SupplierMergeResult` | 重複統合。商品・入庫記録の付替え件数を返す |

`SupplierMergeResult` と `SupplierWithUsage` は BIZ-01 所有、CMD は qualified path 参照とする。UI は generated bindings だけを呼び、validation、transaction、operation_log、COUNT を実装しない。

## 78.5 追加（REQ-106 / SPEC-SUP-D2）

1. 一覧上部の `新しい取引先を追加` で dialog を開く
2. `取引先名` を入力し、保存時に UI で trim する。空文字は field error `取引先名を入力してください` とし CMD を呼ばない
3. `commands.createSupplier(name)` を呼ぶ。同名なら既存行が返る既存契約を維持する
4. 成功後は UI-15 の usage 付き一覧だけを再取得し、返された行が一覧に見える状態へ戻す。DSR-19 に適合する完了 toast で返された取引先と追加操作の完了を示し、§78.6 / §78.7 の完了通知と対称にする。duration と toast id は DSR-19 の階層・適用基準に従う。runtime への追加は後続 R3 で行う。既存 inline 追加と同型のため D-052 entry は増やさない
5. 失敗時は dialog と入力値を保持し、field error または再試行可能な Alert を dialog 内に表示する

## 78.6 インライン改名（REQ-107 / SPEC-SUP-D3 / D5）

1. 行の `名前を変更` で取引先名セルを入力欄に切り替え、現在名を初期値にする
2. `保存` / Enter で確定し、`キャンセル` / Escape で現在名に戻す。pending 中は同じ行の入力・保存・キャンセルだけを無効化し、他行の閲覧を妨げない
3. 空文字は field error `取引先名を入力してください` とし、入力を保持する
4. 他行と同名の場合は `同じ名前の取引先があります。重複している場合は「統合」を使ってください。` と表示し、入力を保持する
5. 同値 no-op は成功として編集状態を閉じる。実際に名称が変わった場合は BIZ が updated_at と operation_log `supplier_rename` を更新する
6. 成功後は D-052 C21 に従い取引先 consumer を再取得し、DB の name を表示の正とする
7. 成功後は `取引先名を変更しました` の完了通知（toast）を出す（78.7 統合の完了通知と対称）

## 78.7 統合 dialog（REQ-107 / SPEC-SUP-D4 / D6）

統合開始行を source（消す側）とし、source 行自身は残す側の候補から除外する。

### 段階 1: 残す側の選択

- 見出し `取引先を統合`
- `「<source名>」を統合します。残す取引先を選んでください。` と表示する
- name 昇順の他取引先を select で表示し、未選択では次へ進めない
- `次へ` と `キャンセル` を置く

### 段階 2: 影響件数と最終確認

- `「<source名>」を「<target名>」に統合します。`
- source 行の usage 件数を使い、`<product_count>件の商品 / <receiving_record_count>件の入庫記録が付け替わります` と表示する
- 画面文言の型は「◯件の商品 / ◯件の入庫記録が付け替わります」とし、◯へ source の実件数を入れる
- `統合すると、取引先「<source名>」は取引先一覧から削除され、商品・入庫記録は取引先「<target名>」へ引き継がれます。` と、source 削除と両参照の引き継ぎを同時に明記する
- `この操作は元に戻せません。別の取引先を誤って統合しないよう、名称と件数を確認してください。` と不可逆性を明記する
- destructive action label は `統合する`、戻る action は `残す取引先を選び直す`、中止は `キャンセル` とする

`統合する` pending 中は dialog を閉じる操作と二重送信を無効化する。成功後は dialog を閉じ、`SupplierMergeResult` の 2 件数と一致する完了通知を出して一覧を再取得する。失敗時は段階 2、source / target、件数表示を保持し、`統合できませんでした` と再試行導線を表示する。

## 78.7a 問屋の節（REQ-108 / SPEC-SUP-D12 / D-178）

取引先の一覧の下に、見出し `問屋` の節を置く。説明は「納品書を出す仕入先です。入庫のときに選びます。年内の境を入れると、棚卸しの評価額から翌年の請求になる仕入れを外します。」。

- 一覧: `問屋名` / `年内の境` / `操作`。name 昇順で全件（`commands.listWholesalers()`。paging・検索は持たない。数件〜十数件を想定）。年内の境は、値があれば `12-20 までの伝票が年内`、無ければ `境なし（届いた日で分けます）` と文で出す（記号や空欄で表さない）
- 追加: 一覧の上の欄 `問屋名`（必須）と `年内の境`（任意。`12-20` の形。欄の下に「この日までの伝票が年内です。月末締め・現金・前払いの問屋は空のままにします」）を入れ、`問屋を追加` で `commands.createWholesaler(name, yearEndCutoff)`。境が空なら null を送る。成功で欄を空に戻し、`問屋「<名>」を追加しました` の toast を出す（dialog は置かない。欄が 2 つで、一覧を見ながら入れる）
- 修正: 行の `変更` で、その行の問屋名と年内の境を入力欄に切り替え、`保存` / Enter で `commands.updateWholesaler(wholesalerId, name, yearEndCutoff)`、`キャンセル` / Escape で元に戻す（§78.6 のインライン改名と同じ操作）。成功で `問屋を変更しました` の toast を出す。境を空にして保存すると境なしになる
- 検査: 問屋名の空は UI が `問屋名を入力してください` で止め、CMD を呼ばない。同名・境の形と暦の誤り（`02-29`・`13-01`・`1220` ほか）は BIZ の文（[30](30-biz-product-service.md) §4.7.7）を、追加の欄の下・その行の中に出し、入力を保持する（UI に境の暦の検査を写さない）
- 失敗: 一覧の取得の失敗は節の中に `問屋を読み込めませんでした` と `再試行` を出す（取引先の一覧は隠さない）。追加・修正の失敗は入力を保持し、同じ場所から再試行できる
- 成功の後は D-052 C28 の SSOT helper を適用する（§78.9）
- 境を変えても、完了済みの棚卸しの評価額は変わらない（記録の詳細の参考の差は今の境で出る。[65](65-inventory-record-traceability.md)）。節の説明の下に「境を変えても、完了した棚卸しの評価額は変わりません」を出す

## 78.8 Loading / Empty / Error / Recovery

- Loading: table の列構造を保つ skeleton を表示する。追加 dialog の開閉 state は一覧再取得で失わない
- Empty: `取引先はまだ登録されていません` と表示し、同じ画面内に `新しい取引先を追加` を残す
- 一覧取得失敗: ページ上部 Alert に `取引先を読み込めませんでした` と `再試行` を表示する。0 件と誤認させない
- 追加失敗: dialog 入力を保持する。他行や既存一覧を隠さない
- 改名失敗: 対象行を編集状態のまま保ち、入力値と `再試行` を残す。他行は操作可能なままにする
- 統合失敗: 段階 2 と選択値を保持し、再試行または前段階へ戻れるようにする
- command が not-found を返した場合は一覧が古い可能性を日本語で示し、一覧再取得 action を出す。失敗を成功扱いにしない

## 78.9 Query invalidation（SPEC-SUP-D7）

実装 PR は D-052 に C21 rename / C22 merge を登録し、consumer 全数導出（SPEC-SUPI-D2）により C21 / C22 は同一の 8 key 集合に確定した。集合の正本は decision-log D-052 Contract 行と `src/lib/invalidation-contract.ts` とし、test 側は独立 oracle を持つ。

共通離脱ガード（UI_TECH_STACK §6.11 `useUnsavedChangesWarning`）は UI-USW-D3 (c)〈行単位の即時 DB 保存 + dialog 完結〉により適用しない。

UI-15 の追加成功は自画面一覧の再取得だけを行い、既存 create flow と同様に D-052 entry を追加しない。

問屋の追加・修正の成功は D-052 C28（`wholesalerSave`）を適用する。問屋の名前と境を読む consumer は、問屋の一覧（UI-15 の節と入庫の画面の問屋の欄。`queryKeys.wholesalers()`）、最近の入庫（`receivings.root()`）、入庫の詳細と棚卸しの記録の詳細の参考の差（`inventoryRecords.root()`）の 3 key。集合の正本は UI_TECH_STACK §2.5 と `src/lib/invalidation-contract.ts`。

## 78.10 実装 PR の登録・生成・検証義務（SPEC-SUP-D9）

後続実装 PR は次を完了条件として継承する。

- Tauri 3 command に `#[tauri::command]` / `#[specta::specta]` を対で付け、`collect_commands!` / `generate_handler!` へ登録する
- `cd src-tauri && cargo run --bin generate_bindings` で bindings を再生成し、差分が新規 3 command + BIZ 所有 DTO 2 種の追加と既存 export 不変であることを確認する
- route file を追加し、`npm run generate:routes` で route tree を再生成する
- `src/config/navigation.ts` の見出しの無い組（`main`）に `id: "ui-15"` / `to: "/settings/suppliers"` / `status: "active"` の entry を追加する
- `navigation.test.ts` に REQ-107 を付け、サイドバーから `/settings/suppliers` へ到達できる test を追加する
- RTL / Rust tests は REQ-106 / REQ-107 / SPEC-SUP-D1〜D10 を紐付け、追加、改名、統合、usage 件数、失敗時入力保持、C21/C22 invalidation を検証する
- 後続 R3 の RTL は SPEC-SUP-D11 を紐付け、追加成功時の完了 toast と DSR-19 の duration / toast id 基準を検証する
- human visual confirmation: Windows native で UI-15 への到達、追加 happy path、インライン改名 happy path、統合 happy path、段階 2 の影響件数文言と不可逆文言を目視確認する

## 78.11 テスト観点

- SPEC-SUP-D1 / SPEC-SUP-D10: 単独削除 action がなく、Deferred 境界が維持される
- SPEC-SUP-D2 / D9: サイドバーの「取引先管理」から UI-15 に到達し、名前検索 input・scroll 一覧・name 昇順・商品件数・入庫記録件数・追加導線が表示される。名前検索で取得済み一覧を絞り込める
- SPEC-SUP-D3 / D5: trim、空文字、同値 no-op、他行との同名衝突、updated_at / operation_log の契約が成立する
- SPEC-SUP-D4: products と receiving_records の両参照を付け替えて source を削除し、途中失敗は transaction 全体を rollback する
- SPEC-SUP-D6: 統合が 2 段階で、影響件数、source が一覧から削除されること、商品・入庫記録が target へ引き継がれること、不可逆性の各文言を省略できない
- SPEC-SUP-D7: C21 / C22 が予約された全 consumer を invalidate し、片側の supplier cache だけを更新しない
- SPEC-SUP-D8: existing list / create の wire が不変で、新規 3 command と DTO 2 種だけが generated bindings に追加される
- SPEC-SUP-D11: 追加成功時に返された取引先と完了を示す toast が出て、duration / toast id が DSR-19 の基準に適合する
- SPEC-SUP-D12 / REQ-108: 問屋の節に問屋名と年内の境（境なしの文を含む）が出て、追加と修正が `createWholesaler` / `updateWholesaler` を入力の値（空の境は null）で呼び、BIZ の検査の文がその場に出て入力が残り、成功で C28 の集合を invalidate する
- operator UI: Loading / Empty / Error、件数、validation、完了通知を日本語 text / role / value で assert し、色 class だけの test にしない

## 78.12 Deferred

- 取引先の単独削除、約 80 社の事前一括投入
- 問屋の統合・削除・一覧の取込み（D-178 の O1-4）
- 任意並び替え、paging、bulk rename
- 統合の自動 undo。誤統合時はバックアップ復元を含む別の owner 判断が必要であり、本画面に簡易 undo を設けない

## 78.13 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-12-02 | 翌年の仕入れ（PR #316、D-178） | 問屋の節（§78.7a、SPEC-SUP-D12、REQ-108）を追加。§78.1・SPEC-SUP-D1/D10・§78.12 の「問屋は扱わない」を改め、§78.9 に D-052 C28 を足した（[Plan Packet](../plans/2026-11-30-stocktake-next-year-purchases.md)）。 |
| 2026-09-10 | PR #50 | 取引先ピッカーと同型の名前検索・scroll 一覧を反映し、追加 dialog を canonical 実装へ統合。 |
| 2026-09-10 | PR #49 取引先ピッカー design | SPEC-SUP-D2 に名前検索 input + scroll 一覧を追加し、テスト観点・画面構成を同期。Deferred から検索を解除。closure 是正で SPEC-SUP-D2 の DSR-24 参照を復元。 |
| 2026-08-30 | PR #22 DSR-19 design sync | SPEC-SUP-D11 を追加し、取引先追加成功の完了 toast 契約を正本化（runtime は後続 R3）。 |
| 2026-08-30 | docs 整合性衛生 batch（本 PR） | §78.4 の `SupplierWithUsage` field 表記を実 wire（snake_case、`product_count` / `receiving_record_count`）に是正。 |
| 2026-08-30 | UI 表示磨き batch 第 2 弾 design sync | 統合 stage 2 に source の一覧削除と商品・入庫記録の引き継ぎ文言を明記。 |
| 2026-08-25 | 取引先管理 design-first | SPEC-SUP-D1〜D10、REQ-106/107、UI-15 の追加・改名・統合契約を新設。 |
