# 設計書レビューチェックリスト

レジの切替に伴う読み替えは [D-194](../adr/2026-12-18-square-register.md)。旧レジの帳票と取込み取消の例は、同じ会計から作る集計、返金と実物の区別、訂正と再取得の確認に読み替える。旧版の確認は切替まで保つ。

> 設計書PRのレビュー時に使用する。9カテゴリと設計判断レンズを固定観点とする。観点の後出し追加を防ぐ。

## 運用ルール

1. **レビュー前**: PR が無い段階（Plan Review）では `./scripts/doc-consistency-check.sh` の既定 mode を手元で回し、機械検出可能な不整合をゼロにする。PR の後（Final Review・closure）は hosted の docs job（`Design doc consistency`）の結果を読み、手元で回すのは hosted の赤の再現と `--target plan` の plan 固有の検査だけ
2. **レビュー時**: 下記9カテゴリと設計判断レンズ、および `docs/code_review.md` の Blocking Review Focus を観点とし、カテゴリ外の指摘も severity を付けて返す
3. **返却時**: 見つけた指摘は件数で落とさない。カテゴリ外の指摘はカテゴリ外と明示して返す
4. **PR 操作**: PR への指摘投稿と、それ以外の PR 操作の承認は [承認の境界](../agent-guidance/approval-boundaries.md) に従う
5. **再レビュー**: 再レビュー（closure）は `docs/DEV_WORKFLOW.md` Review Rules の終わり方の規則に従う

## 9カテゴリ

### 1. 型・契約の整合

- [ ] 対象版の宣言（Tauri は Rust と生成済みの型）で、引数の順序・型、戻り値、フィールド名と型を呼出し元・使用箇所と照合したか
- [ ] エラー型の変換経路が正しいか（IO→BIZ→CMD の各層で適切な変換）

### 2. 責務境界

- [ ] IO層がBizError/CmdErrorを参照していないか
- [ ] CMD層がDbErrorを参照していないか
- [ ] BIZ層がキャッシュやAppStateを直接操作していないか
- [ ] CMD層が業務ロジック（バリデーション以外）を持っていないか
- [ ] 案内文だけを書き換えても、操作の可否や警告の表示条件は変わらないか。
- [ ] 変更した関数に別の責務が混ざっていないか。変更で不要になった分岐や互換処理を残す根拠があるか。

### 3. TX境界・データ整合

- [ ] operation_log の TX 境界が設計正本と一致しているか（既定 = TX外 best-effort〈旧・第4段階先決事項D-6〉。source design が明記する例外 = BIZ-01 商品更新系 / BIZ-02 業務記録系 / BIZ-07 fix_integrity〈D-051〉は TX内必須）
- [ ] TX範囲が明示されているか（開始・コミット・ロールバック）
- [ ] 同日別hashの追加取込みがinsert-onlyで、同一hash再検査とactive same-date snapshot再検証が同一TX内か
- [ ] TOCTOU防止（TX内の再チェック）が必要な箇所に入っているか

### 4. エラーハンドリング

- [ ] 各エラーパスのBizErrorバリアント/メッセージが設計書と一致しているか
- [ ] ログ記録失敗時の方針（「警告のみ」等）が明記されているか
- [ ] 冪等性の方針が明記されているか（2回目呼出し時の挙動）

### 5. 用語・命名

- [ ] CSV / PLUファイル の使い分けが正しいか（PLU関連=CV17向け `.txt` タブ区切り、Z004関連=CSV）
- [ ] 関数名が設計書間で一致しているか（_for_plu等のサフィックス）
- [ ] 業務上の上限を一つ変えたとき、判定・表示・Rust と画面の間で変更漏れが起きないか。共有する定数や生成元を確認し、独立した試験の期待値は残す。

### 6. 入出力例・手順

- [ ] 処理ステップの番号が連番か（欠番なし）
- [ ] 入力例・出力例が型定義と一致しているか
- [ ] 例や手順で使う値の出所を辿れ、結果を変える分岐や順序の理由が分かるか

### 7. 防御・境界値

- [ ] LIMIT に ORDER BY が付いているか
- [ ] ページングに per_page 上限があるか
- [ ] ファイルサイズ・行数の上限チェックがあるか
- [ ] ロック取得パターンが方針と一致しているか（同時保持しない）

### 8. 設計-コード整合

- [ ] [設計に残す情報](../DOC_STYLE_GUIDE.md#設計に残す情報) の変更を同じ差分で反映したか。宣言の参照先、例外、未実装の条件を確かめ、旧手順や生成元の古いコメントが現行の説明に混ざっていないか
- [ ] 新規 pub 関数を追加した場合、設計書に記載があるか（なければ allowlist に追加理由を明記）
- [ ] テスト・設計書・REQ インベントリを変更した場合、[該当する経路](../ci.md#classifier-contract)で対応表の `--check` が通ったか（drift 時は再生成して commit）
- [ ] 設計書・code の comment が code と文書の箇所を行番号で引いていないか（引き方は [DOC_STYLE_GUIDE.md](../DOC_STYLE_GUIDE.md) §1 の箇所の引き方。D-125）

### 9. Operator UI visibility

- [ ] 既存画面の共通レイアウト、spacing、typography、色トークン、テーブル / カード / チップ表現を継承しており、ページごとに別アプリのような見た目になっていないか（DSR-01）。件数行（`Pagination`/`PaginationSummary`）は本文 16px 最低線（04 原則 1）の例外として 14px muted 補助情報を許容する（owner 決定 2026-09-05、Plans ④ R2-1）
- [ ] 業務ステータスが色だけで符号化されていないか（日本語ラベル + アイコン / 形 / 位置 / バッジ / 状態列などの非色シグナルがあるか）（DSR-08）
- [ ] 非IT系・高齢利用者が通常距離で主要テキスト、数値、状態を読める設計か（DSR-13）
- [ ] `在庫切れ` / `在庫少` / `商品コード` / `売上明細数` などの表示文言が業務上の意味と一致しているか（DSR-11）
- [ ] テーブル、カード、チップの密度・幅・truncate が主要値の理解を壊していないか（DSR-12）
- [ ] keyboard focus、active state、filter selection が色以外でも判別できるか（DSR-02）
- [ ] 現在地と選択状態が DSR-21 に従い、`selection-tone.ts` の共有の class（黒の地に白い太字）を使い、触れたとき・focus・コントラスト テーマでも見分けられるか
- [ ] 状態を変える control は、変更後も到達可能で、元に戻す / 別状態へ移る recovery path が残っているか（例: 表示拡大後に表示サイズ control へ戻れる）（DSR-07）
- [ ] Select / filter の候補を現在の filtered result から派生していないか。派生する場合、選択後に候補が現在値だけへ縮退せず、他候補へ直接切り替えられるか（DSR-10）
- [ ] 明細行を持つフォームでは、行の追加 / 編集 / 削除 / 再追加後に validation error が stale 表示されないか。変更・削除された行のエラーだけ消え、未変更行のエラーは残るか（DSR-07）
- [ ] operator-facing UI flow / status の変更で Windows native L3 が必要か、必要なら Plan / PR evidence に記録されているか（DSR-08）
- [ ] 同型情報（複数件の同じ形のレコード）の表示形式が DSR-16 の判断フロー（比較目的 = 列を揃えた表・structured list / レコード固有操作あり = 一意見出しの summary card / 単一レコード確認 = definition list）に適合するか。囲み（border/カード）を比較目的の反復で唯一のグループ信号にしていないか
- [ ] 画面遷移 scroll が DSR-17 の 3+1 分類（同一画面内の状態遷移 = event-driven 先頭 scroll / 一覧→詳細→戻り = 位置復元が本則 / Home 帰着 one-shot = flag 消費時のみの条件付き先頭 scroll / 主ナビゲーション操作 = 復元 cache より優先して遷移先先頭）に沿っているか。主ナビの発火契機を route component の mount と混同せず、無条件の mount 一律 scroll を導入していないか。UI-11b-D12 の negative 契約を router の遷移時位置決めへ広げていないか
- [ ] 「前の画面へ戻る」導線が DSR-18 に従い、業務記録詳細への link は search state を含む遷移元 URL を `returnTo` として送っているか。欠落・不正時は遷移先ごとの既定 hub へ fallback し、共通 helper は DSR-15 の origin 一致・解決後の pathname 検証を下回っていないか
- [ ] 作成・保存成功の feedback が DSR-19 に従い、同じ作業文脈へ戻る flow では toast を最低保証し、確認・継続操作がある場合は result panel、専用 result step / 結果画面では持続的結果表示を使い分けているか。duration の 3s / 5s / 8s 階層と、重複し得る通知だけに適用する toast id の範囲が適切か
- [ ] destructive 確認 dialog が DSR-20 に従い、Action は `variant="destructive"`、DOM 順は Cancel → Action、`sm` 以上は Cancel 左 / Action 右、narrow は Action 上 / Cancel 下になっているか。Esc / 外側クリックは cancel ブリッジを本則とし、硬化時は適用条件を満たして明示 prop を使い、Cancel 文言から後状態を判別できるか
- [ ] 一覧の器（toolbar 2 段・上下の件数と現在位置・sticky header・識別列 opt-in、識別列 mapping は DSR-22 の分類表に従う）と現在の行（左端バー + 淡い背景 + badge/文言の 3 点）、UI 部品の枠（操作枠 3:1 は interactive 部品限定 / 構造線を一段濃く / Badge は文字 4.5:1・枠線〈tone 固有色または `--border`〉必須・非中立の状態 badge は icon も必須（中立 tone は任意）・soft 背景単独は不可）、低視力 L3（forced-colors / DPI 125〜150% / 当たり判定 24×24）が DSR-22 に従っているか。同型情報のグループ化（DSR-16）・現在地と選択状態の見せ方（DSR-21）と主題を混同していないか
- [ ] 状態 badge が①状態=outline+icon+soft tone（非中立のみ icon 必須、中立 tone は任意）／②分類=secondary pill+`--border`枠／③強調=琥珀 pill+`--warning`枠（最新・上書き件数は `--warning-emphasis` の塗り、ランキング 1 位は `--rank-top-*` の薄い地と行の地。owner の現行の決定）の badge 3 種構成に従っているか。badge に既定の塗りは無く、③強調は class で指定する（04-backbone 原則 4、DSR-22、decision-log D-094）
- [ ] 各要素の色の役割と強調の段が `docs/design-system/00-foundations.md` の色の役割表・強調の段階・迷いやすい場面に従っているか（要素ごとに役割は 1 つ、行と行内の badge は別の要素、段 3 は 1 画面に 1 か所、段 4 は操作の塗りを 1 画面に 1 つで dialog の危険の塗りは数に入れない〈DSR-20〉）。役割の無い色・00 に登録されていない token を使っていないか。危険・失敗の Alert に site で icon を書いていないか（部品が三角 icon を描く）、失敗でない知らせに危険の赤を使っていないか（DSR-08、DSR-01）
- [ ] 業務上の増減数値（±）が記号 + 文言に加えて色（+ = `text-success-strong` / − = `text-destructive-strong` / 0 = `text-muted-foreground`）で示されているか（DSR-08）
- [ ] page root は `PageShell`（`src/components/patterns/PageShell.tsx`）、一覧の器は `ListShell`（`src/components/patterns/ListShell.tsx`）を経由しているか。`p-6` 直書き root や自前 pagination/skeleton の再実装になっていないか（04 原則 6、DSR-22、Lane 2）
- [ ] プルダウンが native `<select>` でなく shadcn `Select` になっているか。空値 sentinel を `SelectItem value=""` にしていないか（DSR-23）
- [ ] 選択・漸進的な complete master data・追加導線の 3 条件を満たす候補が picker dialog に統一され、対象外の候補へ適用を広げていないか。追加後の自動選択 A/B の未決状態、枠外固定 footer、dialog 重ねの (A) 推奨 / (B) fallback と WebView2 実機確認義務が保持されているか（DSR-24）

## 設計判断レンズ（model-neutral 必須観点）

1. Layer: UI→CMD→BIZ→IO 一方向か。CMD に業務ルールが増えていないか。architecture_test の例外 allowlist を増やす変更は理由を doc に書いたか。
2. POS boundary: CASIO 語彙（Z00x/CV17/SR-S4000/CP932）が BIZ/CMD/UI の契約に新規混入していないか。機械ガードなし、レビューが最後の砦。混入が正当なら design doc に理由を書く（UI-07-D9 前例）。
3. Vendor literal: `casio_sr_s4000` 等のベンダー識別子を新たに埋め込むなら、既存の分散点を増やさず定数 / adapter 側へ。
4. Operator: 非IT高齢オーナーが単独で完遂できるか。失敗時に画面が次の手を告げるか。色のみの状態符号化は禁止。
5. Manual gate: アプリが自動確認できない外部反映（PCツール/SD/レジ）を「確認済み」と偽装する UI 文言になっていないか（D-027 原則）。
6. Data safety: 復元・削除・rollback は取り返しがつくか。物理削除ではなく状態遷移か（D-6 原則）。実データ・JAN・価格を fixture / docs / PR に入れていないか。
7. CSV/report semantics: `daily_report_*`（公式日報）と `sale_records`（商品別正本）を混ぜていないか。日報を `sale_records` / `inventory_movements` へ擬似展開していないか（D-025）。
8. Rollback 非対称: `csv_import` = 物理 void / `daily_report` = 論理取消。新しい取込みを作るならどちらの semantics か明示したか。
9. Idempotency: 書き込み系に冪等キーはあるか（migration v2 契約）。
10. Docs vs Plan Packet: durable な判断を Plan Packet に置き逃げしていないか。昇格先は decision-log / function-design / DB_DESIGN。
11. REQ/test trace: REQ対象のRustテストは規約どおりREQ番号を関数名に含めているか。技術/workflowテストは適用するSPEC・設計IDとの対応を確認し、REQを捏造しない。canonical traceability check（T1/T2/T4はERROR、T3はWARN）がgreenか。
12. Fixture 信頼: adapter 系は synthetic fixture green を信じず実サンプル local gate を AC に（PR #125 の教訓）。

## 観点外（次回以降の候補として蓄積）

カテゴリ外の指摘は今回 severity を付けて返し、このセクションにはカテゴリの追加候補だけをメモする。

- （なし）

---

## 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-12-23 | 新しい UI の土台（D-198） | カテゴリ 9 の DSR-21 の行を、現在地と選んだ所の共有の黒の塗りに合わせた。 |
| 2026-10-19 | PR #179 | カテゴリ 8 に箇所の引き方（D-125）の確認行を追加。 |
| 2026-09-24 | デザインの決まりの組み直し | カテゴリ 9 に色の役割と強調の段階（役割の無い色・未登録 token を含む、移行中は現行の部品の形だけ可）を見る行を追加。badge の行を 04 原則 4 に合わせ（ランキング 1 位は順位と太字の試し）、DSR-21 の行の現在地の表現を操作の役割色の細いバーへ。 |
| 2026-09-10 | PR #49 | カテゴリ 9 に DSR-24（追加導線を伴う master 参照の picker dialog 統一）対応行を追加。 |
| 2026-09-05 | 本 PR | カテゴリ 9 に badge 3 種構成・増減数値の色の 2 行を追加、`:86` の枠 3:1 記述を interactive 部品限定へ narrow 化。 |
| 2026-09-05 | ⑧ native select 統一 | カテゴリ 9 に DSR-23（プルダウンは shadcn Select に統一）対応行を追加。 |
| 2026-09-03 | UI 一覧の背骨 D — Lane 2 | カテゴリ 9 に「page root は `PageShell`、一覧の器は `ListShell`」の確認行を追加。 |
| 2026-09-03 | 本 PR | カテゴリ 9 に DSR-22（一覧の器・現在行・UI 部品枠のコントラスト）対応行を追加。 |
| 2026-08-16 | PR #79 | D-071 / SPEC-SDI-D4: TXレビュー観点を同日追加のinsert-only + snapshot再検証へ更新。 |
