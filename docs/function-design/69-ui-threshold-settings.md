# 69. UI-11a: 閾値設定画面（ThresholdSettingsPage）

> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: [architecture/ui-task-specs.md](../architecture/ui-task-specs.md) UI-11a、[DB_DESIGN.md](../DB_DESIGN.md) 設計方針メモ D-4、[db-design/tracking-system-tables.md](../db-design/tracking-system-tables.md) app_settings、[43-cmd-settings-log.md](43-cmd-settings-log.md)、[68-ui-backup-restore.md](68-ui-backup-restore.md)（設定エリアの先行画面）
> **対応タスク / 仕様**: UI-11a（QR系、D-4 在庫少閾値）

## 69.1 目的

在庫少判定の基準値を、利用者が画面から変更できるようにする。基準値は、一般商品では個数、生地では cm で表す。基準値は `app_settings` の `stock_low_threshold` / `stock_low_threshold_fabric` に保存され、BIZ 層の在庫少判定（`list_low_stock`、UI-00 ホームサマリ、UI-06a 在庫少一覧）がそれを参照する。

開発側のタスク名は「閾値設定画面」だ。ただし、operator 向けの画面名とナビゲーションラベルは「在庫少の基準」とする（UI-11a-D6）。

## 69.2 関数要求

- 今の基準値 2 件を表示し、数値を入力して変更・保存できる（D-4: 最小値 1、0 以下は拒否）。
- 保存は既存の CMD-11 `update_setting` だけで完結し、新規の CMD と DB の変更を伴わない。
- 保存した値は、在庫少判定を参照する画面に、次の取得から反映される。その画面はホームと「商品と在庫」だ（後者は D-138 の後〈proposed・未実装〉の画面名で、今の build では在庫照会）。

## 69.3 Design Decisions

### UI-11a-D1: この画面が所有する app_settings key は 2 件に限定する

- **決定**: UI-11a が読み書きするのは、`stock_low_threshold` と `stock_low_threshold_fabric` だけだ。`getSettings` の戻りからこの 2 key だけを取り出し、ほかの key は無視する。これは、68-ui で backup の 4 key を取り出すパターンを踏襲したものだ。
- **Why**: 内部の key を並べる汎用エディタは、非 IT の利用者には誤操作のリスクが高い。また、UI-11b-D6 は backup 系の 4 key の所有を UI-11b に固定した。それと対称になるよう、在庫少基準の 2 key の所有を UI-11a に固定する。
- **Rejected**: app_settings の全 key を汎用テーブルで編集する案（`backup_path` 等を壊せてしまう）。`tax_rate_standard` / `tax_rate_reduced` / `log_retention_days` を同じ画面に置く案。これらは在庫少とは業務の文脈が別だ。だから、変更の頻度や誤って変えたときの影響の検討は、この画面のスコープに持ち込まない。編集 UI が要ると分かった時点で、該当するドメインの画面の Design Phase で扱う。
- **Revisit trigger**: 商品個別閾値 `custom_low_threshold`（D-4 の将来拡張）を採用する時。または、利用者からほかの運用パラメータを変更したいという要望が出た時。

### UI-11a-D2: 保存は単一「保存する」ボタン、変更した key のみ順次 update_setting

- **決定**: 主動線は「保存する」ボタン 1 個にする（DSR-01）。保存するときは、変更した（dirty になった）key だけを順に `updateSetting` で送る。確認ダイアログは挟まない。値を入れ直して再保存すれば戻せる、可逆な操作だからだ（DSR-07）。
- **Why**: 既存の CMD は 1 key ずつの upsert で、2 key のために一括更新の CMD を新設するのは過剰だ。また、変更していない key を送らなければ、部分失敗のときに「何が変わったか」を事実どおりに説明できる。
- **Rejected**: 一括更新の CMD を新設する案（CMD が増え、スライスが肥大する）。フロント側で擬似的に all-or-nothing にする案。DB 側に rollback の手段が無いので、実際は片方だけ保存された状態を隠し、原子性があるかのような嘘の表示になる。
- **Revisit trigger**: 設定の key が増えて、順次送信の失敗の組合せを説明するのが困難になった時。

### UI-11a-D3: 入力検証は frontend（zod schema、既存フォームパターン）で整数 1〜99999、CMD/BIZ は変更しない

- **決定**: 両フィールドとも「整数のみ・最小 1・最大 99999・空欄拒否」とする。最小 1 は D-4 で決めた値だ。最大 99999 は、この設計で追加する sanity bound だ。`update_setting` 側には、key 別の業務バリデーションを追加しない。
- **Why**: 最大値は、HID バーコードスキャナの誤爆や打鍵ミスで入る桁外れの値を遮断するための上限だ。誤爆とは、数値欄にフォーカスがある間にスキャンして、13 桁の JAN が入力されることを指す。この上限は、業務上の最大の想定在庫（生地でも 99999cm = 約 1km）を大きく超えない。また、`update_setting` は汎用 KVS の薄いラッパーだ。key 別のルールを持たせると、CMD 層に業務ルールを置かないというレイヤー原則に反する。
- **Rejected**: CMD/BIZ 層に閾値専用のバリデーションを追加する案（レイヤー原則に反し、本スライスの scope の外でもある）。上限を置かない案（誤爆の事故を許す）。
- **Revisit trigger**: DB の直接操作以外の更新経路（インポート等）が増えて、frontend の検証だけでは不正な値の混入を防げなくなった時。
- **実装 PR での確認事項**: 設定値が数値でないとき、BIZ 側（`list_low_stock` の閾値読み出し）が今どう振る舞うかを、実コードで確認する。防御が無ければ backlog に起票する（本設計では BIZ の挙動を変更しない）。

### UI-11a-D4: 反映は「保存 = 即時」、UI 側は query invalidation で追随

- **決定**: 保存が完了した時点で、次の判定から新しい基準が使われる。BIZ は在庫少判定のたびに `app_settings` を読むからだ（[44-cmd-inventory.md](44-cmd-inventory.md) `list_low_stock`）。UI 側は、保存に成功した後、settings を取得する query と在庫少系の query を invalidate する（§69.10）。
- **Why**: backend にはキャッシュ層が無いので、反映のための仕組みを追加する必要はない。これで、ui-task-specs.md の「変更は即時反映（次回の在庫少一覧から適用）」をそのまま満たす。
- **Rejected**: 反映専用のイベント通知や、再起動の要求（過剰）。

### UI-11a-D5: route は `/settings/thresholds`、URL search state なし

- **決定**: route は、`/settings/backup`（UI-11b）と並ぶ `/settings/thresholds` だ。この画面はフォーム単体で、共有・復元したい表示状態を持たない。そのため、search param は定義しない。route は実装済みで、`src/config/navigation.ts` の `ui-11a` エントリも active 化済みだ（UI-11b と同じ運用）。
- **Why**: 状態を URL にするのは、「復元・共有する価値のある状態」に適用する原則だ。2 入力のフォームには、それに当たる状態が無い。
- **Rejected**: 閾値・バックアップ・ログを `/settings` の 1 画面に同居させる案（ARCHITECTURE.md の UI-11a/11b/11c の分割と、UI-11b-D6 の画面別の所有に反する）。

### UI-11a-D6: operator 向け名称は「在庫少の基準」、「閾値」は画面に出さない

- **決定**: ナビゲーションラベル、ウィンドウタイトル、ページの h1 は、「在庫少の基準」に統一済みだ（`navigation.ts` の `ui-11a` の label / title も「在庫少の基準」へ変更済み）。「閾値」という語は、operator 向けの画面の文言に使わない。ただし、開発ドキュメント上のタスク名「閾値設定画面」は従来どおりとする。
- **Why**: 「閾値」は、非 IT の利用者には読めない専門語だ。ドメインの語「在庫少」を主語にした表示名のほうが、実態と一致する（表示名と実態の一致原則）。また、sidebar・タイトル・h1 が一致しないと迷いを生むので、3 点を同時に揃える。
- **Rejected**: 「閾値設定」のまま実装する案（専門語）。「設定」だけの汎称にする案（バックアップ・ログと区別できない）。

### UI-11a-D7: Windows native L3 は軽量 2 項目

- **決定**: L3 は §69.12 の 2 項目のみとする。この画面は数値入力だけで日本語 IME に依存しないので、IME の制約は L3 を必須にする根拠にしない。それでも、保存してから在庫少判定へ反映されるまでの operator の導線は、実機で 1 回目視する。
- **Why**: UI-11b の「native runtime でしか確認できない項目だけを L3 にする」方針を踏襲する。この画面は、ファイルや DB の実体の操作を伴わない。

### UI-11a-D8: field descriptor を schema・抽出・保存の単一所有者にする

- **決定**: UI-11a が所有する 2 field について、field 名・`app_settings` key・日本語の label・保存の順・validation schema は、feature-local の単一の descriptor から導出する。`ThresholdField`、初期値の抽出、issue path guard、dirty field の列挙、`update_setting` の entry は、同じ field の集合を descriptor の外へ複製しない。
- **Why**: 片側だけの変更を、型検査と descriptor の test で止めるためだ。片側だけの変更とは、schema だけに field を追加して保存されない場合や、保存側だけに field を追加して form の値が存在しない場合を指す。既存の 2 key、一般商品→生地の順、1〜99999、dirty-only、部分失敗の表示は変えない。
- **Rejected**: Zod object と保存用の union/map を別々に手書きし、一致を test だけで監視する案（新しい field を追加するときに、同期する箇所が残る）。汎用の settings editor にする案（UI-11a-D1 に反する）。

## 69.4 Route / Components

```
src/routes/settings/thresholds.tsx      … route 定義（search param なし）
src/features/threshold-settings/
  ThresholdSettingsPage.tsx             … 画面本体（PageHeader + 入力区画〈`<section>`、見出しなし〉+ 保存ボタン）
  hooks/useThresholdSettings.ts         … getSettings を包む useQuery + 2 key 抽出
  hooks/useSaveThresholds.ts            … dirty key の順次 updateSetting を包む useMutation
  lib/extract-thresholds.ts             … AppSetting[] → { stockLowThreshold, stockLowThresholdFabric }（純関数）
  lib/threshold-form-schema.ts          … zod schema（整数 1〜99999、§69.7 の文言）
```

- 共通部品は `patterns/PageHeader` / `FieldError` を再利用する。入力区画には h2 が不要なので、`FormSection`（パターン④、title 必須）は使わない。代わりに、④ の DOM から h2 を除いた形（説明 `<p>` + `Separator` + 入力）を画面の中に持つ（owner 判断 2026-09-15、PR #64）。
- ディレクトリは `src/features/threshold-settings/` で、既存の feature の実配置の規約（例: UI-11b = `src/features/backup-restore/`）に合わせている。

### シグネチャ

次の擬似シグネチャは、TypeScript レベルの契約だ。ファイルの配置と同様に、細部は実装 PR で確定する。

```ts
// AppSetting[] から所有 2 key を抽出（純関数、DB 非依存）
function extractThresholds(settings: AppSetting[]): {
  stockLowThreshold: string;        // stock_low_threshold の raw value
  stockLowThresholdFabric: string;  // stock_low_threshold_fabric の raw value
}

// getSettings を包む useQuery + 抽出
function useThresholdSettings(): UseQueryResult<ThresholdValues, InvokeError>

// dirty key のみ順次 updateSetting。失敗 key を含む結果を返す
function useSaveThresholds(): UseMutationResult<ThresholdSaveResult, InvokeError, ThresholdSaveRequest>
```

## 69.5 処理ステップ / 状態

**処理ステップ**:

1. 画面を表示するときに `commands.getSettings()` を実行し、`extract-thresholds` で 2 key を抽出して、フォームの初期値にする。
2. 利用者が数値を編集する。フォームは既存のパターン（useState + errors record）で作り、dirty の判定を未保存のフラグとして保持する。react-hook-form は本 repo で使っていないので、導入しない。
3. 「保存する」が押されたら、zod で検証し（§69.7）、dirty な key だけを順に `commands.updateSetting()` で送る。
4. 全件が成功したら、成功の toast を出し、D-052-C13 を適用し（§69.10）、フォームを保存した値で pristine にする。部分成功でも、成功した field が 1 件以上あれば、同じ C13 を適用する。
5. 一部が失敗したら、§69.8 の部分失敗の表示を出す。

**画面状態**: 次の 4 つを持つ。UI-11b のような多段の state machine は持たない。get/update だけの単純な画面だからだ。

- `loading`: Skeleton を出す。
- `load-error`: 上部に Alert と再試行を出す。
- `ready`: pristine では保存ボタンが disabled、dirty では enabled。
- `saving`: 保存ボタンも入力も disabled にして、二重送信を防ぐ。

## 69.6 Command Contract

新規の CMD は無い。使うのは既存の CMD-11（[43-cmd-settings-log.md](43-cmd-settings-log.md) §43.3-43.4。generated bindings には PR #141 で登録済み）だけだ。

| 呼び出し | generated binding | 戻り |
|---|---|---|
| 設定取得 | `commands.getSettings()` | `AppSetting[]`（`{ key, value, updated_at }`、value は文字列） |
| 設定保存 | `commands.updateSetting({ key, value })` | `null`（`system_repo` upsert） |

- wire の上では、value は文字列だ。数値化と検証は UI 側の責務とする（UI-11a-D3）。
- 対象 key は `stock_low_threshold`（初期値 "3"）と `stock_low_threshold_fabric`（初期値 "500"）。

## 69.7 入力検証

| ルール | エラー文言（FieldError、`role="alert"`） |
|---|---|
| 空欄 | 「1〜99999の整数を入力してください」 |
| 整数以外（小数・文字） | 「1〜99999の整数を入力してください」 |
| 1 未満 | 「1〜99999の整数を入力してください」（D-4: 0 以下拒否） |
| 99999 超 | 「1〜99999の整数を入力してください」（UI-11a-D3 sanity bound） |

- 検証エラーは、発生源のすぐ近くにある、インラインの 1 スロットに出す（DSR-03）。検証エラーがある間は、保存を実行しない。
- 保存済みの既存値が数値として読み取れない場合（DB の直接操作等の異常系）は、該当フィールドを空欄で表示し、FieldError「現在の設定値が読み取れません。正しい値を入力して保存してください」を出す。正しい値を保存すれば回復する。

## 69.8 保存フロー / Error / Recovery

- **取得失敗**（`getSettings` エラー）: 画面の上部に、destructive の Alert「設定を読み込めませんでした」と再試行ボタンを出す。フォームは出さない（DSR-03 の、回復導線つきの Alert）。
- **保存失敗（全件）**: 保存ボタンの近くに inline の Alert（destructive）「保存に失敗しました。もう一度保存してください」を出し、`toast.error` も併用する。入力値は保持するので、もう一度「保存する」を押せば再試行になる。
- **保存失敗（部分）**: 順次送信のうち失敗した key を、日本語のフィールド名で明示する。例: 「生地の基準の保存に失敗しました。一般商品の基準は保存済みです。もう一度保存してください」。あわせて、settings query を refetch して、保存済みの実際の値を表示し直す。失敗したフィールドの入力値は保持する。再保存のときは、dirty な失敗分だけが送られる（UI-11a-D2 の帰結）。
- 保存が成功しても失敗しても、画面は遷移しない。`scrollPageToTop()` も使わない。フォームと結果の表示が 1 画面に収まり、遷移の後に見落とす問題が発生しないからだ。

## 69.9 UI / Wording

| 場所 | 文言 |
|---|---|
| ナビ / タイトル / h1 | 在庫少の基準 |
| PageHeader 説明 | 在庫がこの数以下になったら「在庫少」としてお知らせします |
| 区画 見出し | （なし、説明文のみ。owner 判断 2026-09-15） |
| 区画 説明 | 保存すると、ホームと「商品と在庫」の在庫少の判定にすぐ反映されます（D-138 の後の文。proposed・未実装で、今の build は「ホームと在庫照会の在庫少の判定」） |
| フィールド 1 ラベル | 一般商品の基準（必須） |
| フィールド 1 補足 | 在庫がこの個数以下になったら在庫少（初期値: 3個） |
| フィールド 2 ラベル | 生地の基準（必須） |
| フィールド 2 補足 | 在庫がこの長さ以下になったら在庫少（初期値: 500cm = 5m） |
| 保存ボタン | 保存する |
| 成功 toast | 在庫少の基準を保存しました（一般商品: {n}個以下 / 生地: {m}cm以下） |

- 必須は、ラベルの中の「（必須）」で示す（DSR-06）。単位（個 / cm）は入力欄の隣に常に表示し、色に意味を持たせない（DSR-08）。
- 成功の toast は、保存した値を含む具体的な文言にする。id は安定した `threshold-save-success` とする（パターン⑦ の id 規約）。
- フォームは 1 セクションにする。意味の境界が 1 つだからだ（DSR-09）。数値入力の見た目は、既存の数量入力のパターン（入庫記録等）に合わせる。

## 69.10 Query Invalidation

設定の保存が 1 件以上成功した場合は、[D-052](../decision-log.md) C13 の SSOT helper を適用する。全成功と部分成功の両方が当たる。失敗だけで、成功した field が 0 件の場合は、invalidate しない。具体的な query key の集合は、`src/lib/invalidation-contract.ts` だけに置く。

## 69.11 テスト設計の起点

RTL で確かめる。assertion は text / role / value で行い、色 class だけの assert は不可とする。

- 検証の 4 系統（空欄 / 非整数 / 0 / 100000）で、FieldError の文言が出て、`updateSetting` が呼ばれない。
- pristine では保存ボタンが disabled で、編集すると enabled になる。
- 全成功と部分成功（成功 field 1 件以上）の両方で、実際の呼出しの集合が、D-052-C13 の独立した test oracle と完全に一致する。
- 片方の key だけを編集して保存すると、`updateSetting` が該当の key についてだけ 1 回呼ばれる（UI-11a-D2）。
- 部分失敗のとき、失敗したフィールドの名前を含む Alert が出る（§69.8 の文言）。
- `getSettings` が失敗すると、上部に Alert と再試行が出る。
- 既存値が数値でないとき、空欄と回復の文言が出る（§69.7）。

## 69.12 Windows Native L3

| # | 確認項目 | 合格基準 |
|---|---|---|
| L3-1 | 基準値を変更して保存 → ホームと「商品と在庫」を開く（D-138 の後。今の build は在庫照会） | 在庫少の件数・一覧が新しい基準で変わって見える |
| L3-2 | アプリを再起動して本画面を開く | 保存した値が表示されている |

この画面は数値入力だけで日本語 IME に依存しないので、L3 はこの 2 項目に限定する（UI-11a-D7）。実店舗のデータを含む証跡は、repo に残さない。

## 69.13 Non-scope

- `backup_enabled` / `backup_time` / `backup_path` / `backup_retention_days` の表示・編集（UI-11b 所有、UI-11b-D6）
- `tax_rate_standard` / `tax_rate_reduced` / `log_retention_days` / `log_last_cleanup_date` / `last_plu_export_at` の編集 UI（UI-11a-D1）
- 商品個別閾値 `custom_low_threshold`（D-4 の将来拡張）
- 未保存の変更で離脱を止めるガードの独自実装。本画面は UI_TECH_STACK §6.11 `useUnsavedChangesWarning` の適用対象で、2026-08-03 の UI 安全網 batch で、既存の isDirty を共通の hook へ接続する。本画面が独自のガードを持つことはしない。
- 実装では、既存の `values` / `savedValues` の比較を、そのまま共通の `useUnsavedChangesWarning` へ接続する。ガードは、保存に成功したときの `setSavedValues(submittedValues)` で解除する。
- CMD / BIZ 層への閾値バリデーションの追加と、BIZ の閾値読み出しの挙動の変更（UI-11a-D3）

### 更新履歴

| 日付 | PR | 内容 |
|------|-----|------|
| 2026-09-15 | 表示小修正 batch 2 | owner 方針に基づき区画見出しを外し説明文のみ、入力エラーを「1〜99999の整数を入力してください」に統一。4種の保存拒否ルールは維持。§69.4 の画面構成を同期。 |
| 2026-08-03 | UI safety net implementation | 既存 isDirty を共通離脱ガードへ接続し、保存成功後の非 block を test で固定 |
| 2026-07-06 | - | UI-11a Design Phase 初版（UI-11a-D1〜D7） |
| 2026-07-07 | - | 実装反映の drift 修正: 実配置は `features/threshold-settings/`（`features/settings/` は存在せず、UI-11b 実体は `backup-restore/`）、フォームは既存パターン（useState + zod safeParse、RHF 不使用）。保存は最初の失敗 key で停止し「保存済み」表示を事実に限定 |
| 2026-07-29 | wave 4 plan-first | UI-11a-D8を追加。2 fieldのdescriptorをschema・抽出・保存の単一所有者とし、operator-visible挙動は不変 |
