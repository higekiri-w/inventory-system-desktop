# 60. UI-01c: 商品一括インポート

## 計数の置き場と在庫の求め直しの契約（D-118。(a) と b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D4・D8）の商品一括インポートの側。(a) で入ったのは下の 3 つ目（新規行の初期在庫の movement と写しの求め直し。`biz/product_service.rs` の `recompute_stock` の呼出し）。1・2 つ目（共有 JAN と連動を始める行の拒否、確定の TX で拒まれたときの表示）は b1（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)。画面・reducer・wire は変えず、BIZ の拒否と画面の test を足した）。拒否は [30](30-biz-product-service.md) の新契約。旧 ADR（時点証拠）の `ej_unverified` の間の拒否と既定値 false、非連動化の警告と未調整の回復先は持たない（置き換えた）。

- 再計数の要件は30 BIZ-01-D8。元JANの共有だけで連動を拒まない。
- preview の後に登録や売上が変わったか、上書きを選んだ行どうしが当たって、確定の TX で行が拒まれたとき（[30](30-biz-product-service.md) の D-118 の節。確定全体が戻り、何も取り込まれない）は、今の commit の失敗と同じく Alert に BIZ の文（行を名指し、「その行をスキップにするか、ファイルを選び直してもう一度読み込んでください」）を出し、「戻る」で preview と上書きの選択に戻る（kind `validation` は preview へ戻る今の分岐。画面・reducer・wire は変えない）。利用者はその場で行をスキップにするか、ファイルを選び直す（b1 の Plan Review round 2 の是正）。
- 新規行の初期在庫は初期在庫の movement として入り、写しは求め直しで決まる（30 の契約。(a) で実装済み。表示は今のまま）。

> 対応仕様: REQ-104 / UI-01c
>
> 入力ドキュメント: `docs/architecture/ui-task-specs.md` UI-01c、`docs/SCREEN_DESIGN.md` 一括インポート画面、`docs/UI_TECH_STACK.md` §6.5.4、`docs/function-design/26-io-product-csv-importer.md`、`docs/function-design/30-biz-product-service.md` `preview_import` / `commit_import`、`docs/function-design/40-cmd-product.md`、`docs/function-design/42-cmd-sales-stocktake.md` §22.6

商品一括インポートは、初期導入や大きな商品マスタ更新時に CSV から商品をまとめて登録・更新する operator-facing flow である。通常の個別登録 UI-01b と同じ BIZ-01 / CMD-01 契約を使い、UI はファイル選択、プレビュー、重複行の扱い、確定結果の確認を担当する。CSV のパース・業務バリデーション・DB 書込みは UI に置かない。

## 60.0 関数要求 / シグネチャ / 処理ステップの扱い

**関数要求**: UI-01c は frontend page / reducer / component 群として、商品マスタ CSV の file bytes を generated CMD へ渡し、preview 結果を表示し、利用者が選んだ import target だけを commit する。

**シグネチャ**は §60.4、画面構成は §60.2 を参照する。

**処理ステップ**: 画面全体の状態遷移は §60.3、利用者操作と表示分岐は §60.5、エラー復旧は §60.6 に定義する。

## 60.1 設計判断

> [D-194](../adr/2026-12-18-square-register.md) で替わる。商品 CSV を残し、枠の確認と送信用の設定を分ける。 この節の旧機種用の条件を新しい作業の根拠にしない。

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-104 / UI-01c | UI-01c-D1 | route は `/products/import` とし、file route は `src/routes/products/import.tsx`、画面本体は `src/features/products/ProductImportPage.tsx` に置く。 | 独立作業であり（メニューでは「ほかの作業」に置く）、商品一覧や商品フォームの query param で mode を切り替えると preview / commit state が混ざる。 |
| REQ-104 / CMD-01 | UI-01c-D2 | UI は準備・preview・commit を §60.4 の生成済み binding から呼ぶ。 | 商品の `ProductImportResult` と売上の `ImportResult` を区別し、独自の invoke を使わない。 |
| REQ-104 / UI-01c | UI-01c-D3 | ファイル選択は UI-07 と同じ plain `<input type="file" accept=".csv,.txt">` + drag/drop で始める。`@tauri-apps/plugin-dialog` は導入しない。Windows native では HTML5 drag/drop を frontend に届かせるため、Tauri main window の `dragDropEnabled` を `false` にする。 | plugin-dialog は npm / cargo 依存、Tauri 登録、capability 追加を伴う。UI-01c 単独で導入すると scope が増える。Tauri 既定の file-drop event は Windows で HTML drop event を奪うため、今回の dropzone 実装とは相性が悪い。将来のネイティブダイアログ統合は UI_TECH_STACK §6.5.4 の再検討対象に残す。 |
| REQ-104 / UI-01c | UI-01c-D4 | 画面状態は `idle` / `previewing` / `preview` / `committing` / `result` / `error` の discriminated union + reducer にする。preview 結果は画面 state に保持し、server cache は作らない。 | BIZ-01 設計が「プレビュー結果はフロントエンド側で保持し、commit 時に送信」としている。Zustand / XState は cancel/resume/並行状態がない初回実装では過剰。 |
| REQ-104 / UI-01c | UI-01c-D5 | プレビューは新規登録可能行、エラー行、重複行、要採番の行番号を示す。画面上部に件数サマリを置き、新規登録可能行と重複行の詳細テーブルは先頭 50 行までを既定表示にする（エラー行の詳細テーブルは UI-01c-D18 で全件）。重複行は「次の 50 件を表示」で 51 件目以降も出して選べる（選べない行の上書きを確定できないままにしない。選んだ行は表示の件数によらず確定に入る）。 | 商品マスタは数千行規模になり得る。全行を無制限に描画すると重く、利用者の判断に必要な先頭確認と件数確認を優先する。 |
| REQ-104 / duplicate | UI-01c-D6 | 重複行は既定で「スキップ」にし、行ごとに「上書き」を選べる。全重複をまとめて上書きする操作は初回実装では置かない。 | 上書きは既存商品情報を変える操作で影響が大きい。大量一括上書きは誤操作時の被害が大きいため、初回は行単位で明示選択させる。 |
| REQ-104 / duplicate | UI-01c-D7 | `上書き` を 1 件以上選んで「インポート実行」を押した場合は確認ダイアログを出す。全件新規または重複全スキップなら確認なしで commit する。 | 上書きは破壊的に近い状態変更で、DSR-07 の確認境界に該当する。新規登録だけなら通常の保存操作であり、不要な確認は挟まない。 |
| REQ-104 / UI-01c | UI-01c-D8 | 通常の行エラーは該当行を除く。`has_number_conflict` が真、または `needs_number_lines` が空でない間は確定不可。準備で判明した番号衝突と、対象外番号を引き継ぐか未選択の間の停止・解除は§60.3（TD-1350・1351・1385）。 | 別品への予約の付替えを防ぐ。 |
| REQ-104 / UI-01c | UI-01c-D9 | `valid_rows.length === 0` かつ上書き選択 0 件の場合、「インポート実行」ボタンは disabled にし、理由を日本語で表示する。 | 操作可能に見えて何も起きない状態は避ける。disabled だけにせず、何が不足しているかをテキストで伝える。 |
| REQ-104 / products cache | UI-01c-D10 | commit 成功後の invalidation は [D-052](../decision-log.md) C3 と `src/lib/invalidation-contract.ts` を正本とし、結果画面から `/products` へ戻る導線を出す。 | 商品 master・在庫・PLU・棚卸し consumer を一貫して stale 化し、画面側の key 列挙を廃止する。 |
| REQ-104 / UI-01c | UI-01c-D11 | 完了画面は `created_count` / `updated_count` / `skipped_count` をサマリカードまたは数値帯で示し、「商品と在庫へ戻る」「別のCSVを取り込む」の 2 動線に絞る（画面名は D-138 の後〈proposed・未実装〉。今の build の完了の link は「商品一覧を確認」〈`src/features/products/ProductImportPage.tsx:97`〉、見出しの戻る〈`:26`〉は「商品一覧へ戻る」）。 | 初期投入作業では連続取込もあり得る。完了後の次の一手を明示しつつ、余分な action を増やさない。 |
| REQ-104 / UI-01c | UI-01c-D12 | 画面を離れても DB 書込み途中の cancel/resume は提供しない。`committing` 中は画面内操作を disabled にし、commit 完了後の結果で確認する。 | backend commit は単一 TX。途中 cancel は設計されておらず、UI だけでキャンセル可能に見せると誤認を招く。 |
| REQ-104 / UI-01c | UI-01c-D13 | Windows native L3 は owner 目視確認を必須にする。確認対象は FilePicker（native dialog + 任意 drop、D-054/UI-01c-D14）、エラー行と重複行の区別、上書き確認、日本語文言、結果サマリ、商品と在庫の画面への戻り導線（D-138 の後。今の build は商品一覧）。 | 新規 operator-facing screen であり、CSV 作業は初期導入時に失敗影響が大きい。CI / unit test だけでは視認性と操作の分かりやすさを判断できない。 |
| REQ-104 / UI-01c | UI-01c-D14 | ファイル選択を共通 FilePicker（native dialog + 任意 drop、D-054）へ移行し、UI-01c-D3 の plain input 方式を supersede する。`dragDropEnabled: false` は drop 維持のため据え置き。 | D3 の却下理由（plugin-dialog 未導入・scope 増）は foundation PR（2026-06-26）と日報 PR #125 の path-based 実証で解消済み。WebView2 白画面バグの再発面を picker 一箇所へ集約する。 |
| REQ-104 / limit | UI-01c-D15 | 商品 import は CMD 早期拒否 + BIZ（`preview_import`）安全網の**二重**で `CSV_IMPORT_FILE_SIZE_LIMIT`（constants.rs）超過を validation error で拒否する（D-054）。 | UI だけが拒否する未仕様上限は直接 IPC で bypass 可能。売上 / 日報が持つ CMD 早期拒否 + BIZ 安全網の既存二重防御パターン（ARCHITECTURE resource-safety 例外）と同型に揃える。 |
| REQ-104 | UI-01c-D16 | 新規で `PLU対象` が空欄か列がない場合、元JANなしは `0`、元JANがあり販売番号が有効なら `1` とする（共有元JANの品を含む。30 BIZ-01-D2）。明示した `1` / `0` を優先する。 | 上書きの空欄は既存設定を保持する。 |
| REQ-104 / D-122 | UI-01c-D17 | （proposed・未実装、JAN の別名の runtime の lane）重複行の `old_jan_question` が `Some(前の JAN)` で、その行に `上書き` を選んだときだけ、同じ行に「前の番号（{前の JAN}）のバーコードが付いた現物は店にありますか」と `ある` / `ない` の二択を出す（既定 `ない`。radio と文字で示し、色だけで示さない）。送る集合は [30](30-biz-product-service.md) §4.9.2 と同じ 1 式 `{ (r.import_row.product_code, r.old_jan_question) \| r ∈ duplicate_rows, r.old_jan_question が Some, r に「上書き」を選んだ, r の答えが「ある」 }` で、`oldJanAliases`（`{ product_code, old_jan }` の配列。`old_jan` は `old_jan_question` の値をそのまま入れ、UI で書き換えない）として commit に送る。`スキップ` に戻した行の答えは送らない（選択は保持してよい）。問いを出してよい行は BIZ の `old_jan_question` だけで決め、UI が見るのはその行自身の `上書き` の選択だけで、**ほかの**重複行の上書きの選択から UI が問いの出し入れを判定し直さない（判定の規則を UI に写さない。ほかの行の選択に依る条件は commit の判定表の J6 が判定する。30 §4.9.2）。`ImportRow.warnings` は新規登録候補の行と重複行の両方で、行の中に text + icon で出す（別名の warning を含む。[30](30-biz-product-service.md) BIZ-01-D9）。あわせて warning を持つ行（新規登録候補の行と重複行）は、詳細テーブルの先頭 50 行の制限（UI-01c-D5）と別に、一覧の上に件数と、行ごとの行の番号（`line_no`）と warning の文を全件まとめて出す（warning を持つ行が無ければまとめを出さない）。commit の判定表の J5 は行の `warnings` にある別名の warning を利用者に見せた証拠として扱うので、51 件目以降の行の warning も画面に出す。UI は warning の文を解析せず種類で分けないので、warningは同行にも示す。commit の失敗は §60.6 の commit の失敗と同じく preview・答え・上書きの選択を保ったまま Alert に BIZ の message を出し、次の操作を [30](30-biz-product-service.md) §4.9.2 の判定表の「回復」の列のとおり error の field で分けて示す（message の文と回復は判定表だけが持ち、UI は message を解析しない）: field が `old_jan_aliases`（判定表の J6）→ 名指された P の答えを `ない` に直すか Q の行を `スキップ` にして、preview をやり直さずにもう一度「取り込む」（ファイルの選び直しを求めない）。field なし → ファイルを選び直して preview し直す導線。 | owner の決定（repo 外の回答台帳 TD-284・TD-286）。入力の誤りの訂正（前の番号の現物は無い）とメーカーの番号の変更（前のバーコードの在庫が残る）を分け、前の番号で売れた分を同じ商品へたどる。既定を `ない` にして黙って誤った商品へ付けない。問いを上書きを選んだ行にだけ出すのは、上書きしない行は JAN が変わらないため。答えを wire の別の一覧にするのは、`overwriteCodes` と同じ「選んだ行の product_code」の形にそろえるため（`ImportRow` に field を足すと新規行にも意味の無い欄ができる）。問いで見せた前の JAN を組で返すのは、preview の後に JAN が別の値へ変わったとき、問いで見せていない番号を別名にしないため（commit が DB の今の JAN と照らす）。 |
| REQ-104 / D-140 | UI-01c-D18 | エラー行の詳細テーブルは UI-01c-D5 の先頭 50 行の制限に掛けず、全件を行の番号（`line_no`）と内容（`errors` を ` / ` で結んだ BIZ の文）で出す。表の上に `エラー行は取り込みません。各行の案内を確認してください。CSVを直したときは「ファイルを選び直す」で読み込み直してください` を出す。UI は文を解析せず、種類で分けず、色だけで示さない。新規登録候補と重複行の表の 50 行の制限は変えない。 | 商品 CSV の取込みは、黙って入る形の行を行の error で名指して止める（[30](30-biz-product-service.md) BIZ-01-D10、owner の決定 repo 外の回答台帳 TD-421・TD-426）。初期投入は数千行で、51 行目より後のエラー行が「他 N 件」に隠れると、どの行を直すかがその画面で分からない（D-127 の使い手に押しつけない）。エラー行は CSV を直すための一覧なので全件が要り、正常な行は件数と先頭の確認で足りる。却下: 50 行と「他 N 件」のまま（直す行を名指せない）、ページ送り（操作が増え、全体を見渡せない）、エラー行の一覧の file の書出し（新しい保存の経路と FilePicker の保存の追加が要る。画面の全件で足りる）。全行がエラーの数千行の file でも 1 つの表で描く（行は文字だけで、行ごとの操作を持たない）。 |
| REQ-104 / TD-1402 | UI-01c-D20 | 準備直後は、照合した写しからそのまま取り込める。一覧から開き直した写しは閲覧・持出しに限る（§60.3）。 | 同じPCで書出し・選び直しを求めず、準備したときの対象外番号を確定にも渡す。一覧にはその入力が残らない。 |
| REQ-907 / TD-1281 | UI-01c-D19 | 「復元の後に直す品」の一覧（[68](68-ui-backup-restore.md) §68.4 の種類1）の「商品 CSV で入れ直す」から移ったときだけ、画面の上に、その品の JAN を入れ直す案内を出す。品は route の search（`fixJanCode` = 商品キー、`fixJanName` = 品名。どちらも文字列で受け、先頭の 0 を保つ）で受け、2 つそろったときだけ出す。見出し「{品名} の JAN を入れ直します」、「商品キー {キー}」、手順の 6 行「商品 CSV の {品名} の行で、「商品コード」の欄に商品キー {キー} を書きます。」「同じ行の「JANコード」の欄に、箱にある JAN を書きます。」「商品名・売価などのほかの欄は、今の登録と同じ内容にします（CSV の内容で上書きします）。」「その商品 CSV を、この画面の「ファイルを選択」で読み込みます。」「「既存商品との重複」の表で、{キー} の「上書き」を選びます。」「「インポート実行」を押し、確認の「上書きして実行」を押します。」、結びの「取り込みが済むと、「復元の後に直す品の一覧へ戻る」が出ます。」。案内は `result` の前まで出し続け、`result` では「復元の後に直す品の一覧へ戻る」の link（`/settings/backup`）を先頭に出す（戻った訪問で、一覧が直し終わった結果を出す。68 §68.4）。一覧を経ずに開いた画面には、案内も link も出さない。 | 元JAN を直す道は CSV の上書きだけ（51 UI-01b-D5）で、移り先がファイルを選ぶだけの画面だと、どの品の行に何を書き、どこで上書きを選ぶかが分からない（owner の決定、repo 外の回答台帳 TD-1281。D-127 の「起きたその画面で直し方を名指す」）。ほかの欄の行を置くのは、上書きが CSV の内容で品名・売価も書き換えるため。棄却: この画面で JAN だけを入れる欄を足す（JAN を直す道を 2 つにしない）／ 品を画面の間の記憶で渡す（reload で消える。再登録の search と同じ形にする）。 |

## 60.2 Component / Route 構成

```text
src/
  routes/
    products/
      import.tsx
  features/
    products/
      ProductImportPage.tsx
      import/
        useProductImportFlow.ts
        reducer.ts
        types.ts
        NumberedCsv.tsx
        ProductImportDropzone.tsx
        ProductImportPreview.tsx
```

`products/import.tsx` が画面を開き、`ProductImportPage` は結果と各操作を表示する。`useProductImportFlow` がファイル選択・準備・確定・キャッシュ更新を扱い、上書き対象は reducer で保持する。上書き確認は `ProductImportPreview` で行う。

## 60.3 State Machine

作成した番号入りCSVの一覧を読めなければ理由を表示し、「一覧を読み直す」で一覧だけを再取得する。写しを保存した後に内容を表示できなければ、保存したファイル名と理由を示す。「写しの内容をもう一度確かめる」は、同じファイル名と同じ照合条件で `previewPreparedInstoreCsv` を呼ぶ。準備直後なら照合済みの行数と対象外番号も保つ。

「番号入りCSVを準備」は、要採番の行があるときと、要採番が0行でも新規・上書き候補に店内コード入りの行があるとき（番号を変えない訂正版）に出す。準備の間はファイルの選び直しと、確定・上書きの選択・上書きの確認の実行を待たせる（表示名・行・書出しの対象を同じ選択のものにし、準備が番号を予約している間に同じ行を確定しない）。準備の採番前・採番後のどちらで番号衝突が分かっても、その回の全件を準備欄に表示する（30 §4.3、40 §5.4、TD-1337）。行ごとの改行を保ち、長い番号は折り返す。文は解析せず、先頭だけに切らない。失敗時は元のプレビューと対象外番号の入力を残し、写しの確認へ進まない。

準備で番号衝突を検出したら（40 §5.4 の `kind` と `field` で判定）、同じ取込み画面を開いている間、元のCSVの内容ごとに確定を止める（2026-12-13、TD-1350・1351）。ファイル名によらず元のバイト列が同じなら、別のファイルや画面内のリセットを挟んでも対象外番号の入力と停止理由を復元する。上書き確認を含め、表示と確定処理の両方で止める。入力を直して再準備するよう案内する。入力変更や後の失敗で停止を解かない。その内容の再準備に成功したときだけその停止を解き、UI-01c-D20 に従って今回の写しを開く。画面を閉じた後には持ち越さない。もともと確定できるCSVで写しの保存だけが失敗した場合は直接取込みを残す。準備の成否で要採番・既知の衝突などほかの停止条件を外さない。

初回選択・選び直し・ドロップでは、FilePicker が同じ操作で受け取った `onReadStart` と `onSelect` を使う。クリックの途中で画面が再描画されても、その操作で選んだ CSV はプレビューに進める。後から別のファイルを選んだときは、前の読取りが遅れて届いても反映しない。選び直しの開始から読取りの間は、前の元CSVや写しの準備・確定・書出しを表示と処理の両方で止める。対象外番号の訂正と別の選択はできる。最新の読取りだけが待機を解く。取消・読取り失敗のときは同じ操作の `onReadEnd` で元の表示を使えるようにし、成功時は新しいCSVの確認に移る。

**選び直した元CSVの対象外番号（2026-12-13、TD-1385）**　同じ画面内で直前に編集していた元CSVの内容と入力を保持する。新しい元CSVのプレビューと内容照合の両方が成功したときに、次の順で扱う。 内容の照合には画面で元のバイト列から `crypto.subtle.digest("SHA-256", …)` で求めた全桁を使う。

1. 準備で止めた内容なら、その内容の最新入力（消して空にした場合を含む）と停止理由を復元する。直前と同じ内容でも、別の内容を経由しても同じ。停止していない直前と同じ内容なら、その入力をそのまま戻す。
2. 内容が異なり、直前の入力に空白以外があれば、前後のファイル名と前の件数を示し「前の番号を引き継ぐ」「別の取込みとして空で始める」を選んでもらう。既定の選択は置かない。引き継ぐのは先頭の0や入力誤りを含む入力文字列だけ。以前の上書き選択・確認・照合結果は使わない。入力がなければ空で始める。
3. 未選択の間は選ぶ理由を示し、準備・上書き確認・確定を表示と処理の両方で止める。選んだら新しい内容の入力を確認・訂正できるようにし、§60.4 で照合する。準備ボタンを出さない場合も引き継いだ番号を隠さない。新しい内容での選択は、他の内容の停止を解除しない。

選択待ちのまま選び直す、リセットする、プレビューや内容照合が失敗する、保存済みの写しを読取り専用で開く、のいずれでも直前の元CSVの入力を失わない。一覧から開く写しには引継ぎを尋ねず、準備も確定もしない。内容を判定できない場合は選び直せるようにして確定を許さない。古い応答・操作で現在の選択を変えない。画面を離れたら保持を終える。

写しが `CSV_IMPORT_FILE_SIZE_LIMIT` を超えたら大きさの超過と、今回の保存・新規予約が0件であることを表示して止める（CSVを分ける案内はしない。分けると同じ元JANの行が互いに見えない）。保存・一覧追加・予約確定は行わない。上限内なら `{app_data}/product-csv/` に自動保存し、全行を読み戻して照合する（30 §4.8）。一致したら次の手順でその写しを開く。照合の不一致は行番号と欄（列数違いなら行番号と理由）を示し、一覧・予約を増やさない。予約確定後の一覧への保存失敗では再準備を案内する（30 §4.8）。詳細表の表示件数はUI-01c-D5・D18に従う。

**準備した画面で取り込む（UI-01c-D20）**

1. 準備しただけでは商品を登録しない。今回の元CSVから渡した対象外番号の入力（空文字と先頭の0も保つ）、準備結果のファイル名・照合行数・写しのハッシュを一緒に保持する。準備成功後はそのハッシュを指定して自動で写しを読み、確認表を開く。別のCSVへの引継ぎは尋ねない。必要な値の欠落、ハッシュの形式不正・不一致、読取り失敗では確定を許さない。一時的な読取り失敗は再試行で検査を省かず、準備を重ねずに再読できる。照合情報が欠けた場合や写しの不一致（40 §5.4 の `validation`・`field=expected_sha256`）は再読ボタンを出さず、元CSVの選び直しを案内する。
2. 「全 N 行を照合しました」「まだ取り込んでいません。」を示す。確定可能なときだけ「このPCに登録する場合は、内容を確認して『インポート実行』を押してください。」と続ける。停止中は理由と直し方を優先する。対象0件で重複候補があれば「更新する商品の『上書き』を選んでください。」と案内する。対象外番号があるときは件数と番号を確認できるようにする。写しの行と対象外番号は直接編集させない。対象外番号だけを直すときは、変更していない元CSVを選び直す。同じ画面での入力の復元は上記の規則に従う。「CSVの内容を直すとき」に「元のCSVを変更して準備し直すと、新しい番号が付くことがあります。このPCで予約した番号はそのまま残ります。番号を保つには、番号入りの写しを書き出し、番号を文字のまま残して直してください。」を示す。取込み前の品を印刷・レジ反映済みと扱わない。新しい確認表では準備前の上書き選択と確認を使わない。準備前に上書きを選んでいたら、準備後に選び直す旨を準備ボタンの近くに示す。
3. 写しに対しても D5〜D9 の件数・停止・上書き選択・確認を適用する。準備操作は出さない。「インポート実行」で §60.4 の確定へ進み、ファイル保存や再選択を挟まない。「USB などへ書き出す」は任意で、書出し・キャンセル・戻るでは確定しない。確認を閉じたら選択を保持。確定中は二重実行、選び直し、書出し、戻る、上書き変更を受けない。古い確認・読取り・再試行で別の選択を確定しない。
4. 確定を拒否されたら「戻る」で同じ写しの確認表・対象外番号・上書き選択を復元し、選び直せるようにする。元CSV扱いに戻さず、古い上書き確認を使わない。成功時は通常の結果へ進む。完了・リセット・別の選択・画面離脱で今回の写しから確定できる状態を終える。元CSVの入力と停止の保持期間は上記のまま。
5. 一覧から再度開いた写しは、同じ名前でも「確認用です。取り込むには元のCSVを選んで準備してください。」と示す。直前の入力を流用しない。準備、上書き選択、確定は表示せず、処理も受けない。このPCで元行に予約した番号は、同じバイト列の元CSVを同じDBで再準備するときに照合する（30 §4.8）。画面を離れていたら対象外番号は再入力する。一覧にも上記の訂正時の注意を出す。新たな保存先や入力の永続化は設けない。

一覧には準備に成功した写しを新しい順に並べる。選んだ行で再確認でき、店のPCに運ぶときは「USB などへ書き出す」を使う（TD-1262・TD-1263）。発番待ちは51と同じ案内にする。

| State | 意味 | 主な表示 | 次の action |
|---|---|---|---|
| `idle` | ファイル未選択 | ドロップゾーン、CSV列の説明、注意文、作成した番号入りCSVの一覧 | `file_selected` |
| `previewing` | CSV を backend で preview 中 | spinner + 「CSVを確認しています」 | `preview_succeeded` / `preview_failed` |
| `preview` | preview 表示中 | 引継ぎが未選択なら二択を表示し選択まで書込み不可。件数サマリ、エラー行、重複行、取込ボタン | `toggle_overwrite` / `commit_requested` / `reset` |
| `committing` | commit 実行中 | 操作 disabled、spinner + 「取り込んでいます」 | `commit_succeeded` / `commit_failed` |
| `result` | commit 完了 | 新規/更新/スキップ件数、次の導線 | `reset` / `/products` へ遷移 |
| `error` | ファイル全体エラーまたは commit 失敗 | Alert + 再試行 / ファイル選択へ戻る | `reset` / `retry_preview` |

写しの `prepared` は一覧なら `{ origin: "list", fileName }`、今回なら `{ origin: "current", fileName, rowCount, sha256, externalNumbers }`。元CSVでは持たない。今回の情報を再読、`preview` → `committing` → 拒否時の `error.previousState` → `preview` で保持する。

`preview` state は `preview: ImportPreview` と `overwriteCodes: string[]` を持つ。`overwriteCodes` は重複行の `product_code` だけを含める。（proposed・未実装、D-122）前の JAN の問いに `ある` と答えた重複行の `product_code` の集合 `oldJanYesCodes: Set<string>` を持つ（既定は空 = 全て `ない`。UI-01c-D17）。`commit` payload は以下で組み立てる。

```text
overwriteCodeSet = new Set(overwriteCodes)
validRows = [
  ...preview.valid_rows,
  ...preview.duplicate_rows
    .filter(row => overwriteCodeSet.has(row.import_row.product_code))
    .map(row => row.import_row)
]
overwriteCodes = Array.from(overwriteCodeSet)
externalNumbers = 今回の写しなら準備時の入力、元CSVなら現在の入力（未入力は空文字）
oldJanAliases = preview.duplicate_rows   // proposed・未実装、D-122（30 §4.9.2 と同じ 1 式。配列化の前の Set で filter する）
  .filter(row => row.old_jan_question !== null
    && overwriteCodeSet.has(row.import_row.product_code)
    && oldJanYesCodes.has(row.import_row.product_code))
  .map(row => ({ product_code: row.import_row.product_code, old_jan: row.old_jan_question }))
```

## 60.4 Command / DTO Contract

「番号入りCSVを準備」と確定で同じ対象外番号欄を参照する。準備では、選んだ取込対象CSVと、元表から「対象外行の外部番号」欄に1行1番号で貼り付けた文字列を一緒に40 §5.4へ渡す。対象外番号がなければ空欄でよい。先頭の0を保ち、入力した番号と件数を確認できる。対象外番号は照合だけに使い、写しには出さない。照合結果の表示と成功時のpreviewは§60.3に従う。

確定では、準備の押し忘れや失敗があっても、確定する行・上書き選択とその時点の入力をまとめて渡す（TD-1352）。入力がなければ空文字を渡す。上書き確認中に対象が変われば古い確認を使わない。確定の検査で書式不正や番号衝突があれば全体を戻し、入力と上書き選択を残して訂正できる。§60.3 の停止中は確定を呼ばない。照合できるのはその取込みに渡した番号だけ。準備直後は写しの preview から上の式で行を組み、準備時の入力を渡す。一覧からの読取り専用表示では確定しない。

商品CSVの生成済み型は `src/lib/bindings.ts`、引数と結果は次の設計を参照する。

| Command / Type | Existing backend | UI-01c usage |
|---|---|---|
| `commands.prepareInstoreCodeCsv(fileBytes, externalNumbers)` | 40 §5.4 | 対象CSVと対象外番号から番号入りの写しを保存し、照合した写しのハッシュを受け取る |
| `commands.listPreparedInstoreCsvs()` | 40 §5.4 | 準備に成功した写しの一覧（新しい順） |
| `commands.previewPreparedInstoreCsv(fileName, expectedSha256)` | 40 §5.4 | 準備直後・その再試行は `copy_sha256` を渡し、一覧の閲覧では null を渡す |
| `commands.exportPreparedInstoreCsv(fileName, destinationPath)` | 40 §5.4 | 選んだ写しを、選んだ保存先へ同じ内容で書き出す |
| `commands.previewImport(fileBytes)` | 40 §5.4 | file bytes を preview し、行分類を表示 |
| `commands.commitImport(validRows, overwriteCodes, externalNumbers)` | [42 §22.6](42-cmd-sales-stocktake.md#commit_import) | 新規行と選択した上書き行を確定する。D-122 の前のJANの問い（UI-01c-D17）は別件・未実装。 |
| `ImportPreview`、`ImportRow`、`ImportErrorRow`、`ImportDuplicateRow` | 30 §4.8 | preview の行分類と上書き選択 |
| `ProductImportResult` | 30 §4.9 | 新規・更新・スキップの件数 |

## 60.5 表示 / 操作

> [D-194](../adr/2026-12-18-square-register.md) で替わる。商品 CSV を残し、枠の確認と送信用の設定を分ける。 この節の旧機種用の条件を新しい作業の根拠にしない。

- PageHeader title は `商品一括インポート`。普段の登録・更新にも使う。
- ページ説明（① 説明セクション使用パターン、[02-component-catalog.md](../design-system/02-component-catalog.md) ①）: CSVファイルから複数の商品をまとめて登録・更新するページです。ファイルを選ぶと新規登録候補・既存商品との重複・エラー・要採番を確認でき、重複行は初期状態でスキップされるので上書きする行だけ個別に選んで取り込みます。取り込みを実行すると、新規登録・上書き更新・スキップの件数が画面に表示されます。
- `idle` では必要列を明示する: `商品コード`, `商品名`, `部門ID`, `売価`, `原価`, `税率`。任意列は `在庫単位`, `初期在庫`, `JANコード`, `店内コード`, `メーカー品番`, `取引先ID`, `POS在庫連動`, `PLU対象`。
- CSV テンプレート出力は初回 UI-01c 実装では非 scope。必要列の説明を画面内に置く。
- `preview` では上部に件数サマリを置く: 新規登録候補、エラー行、重複行、上書き選択数、要採番行。要採番なら `needs_number_lines` の行番号と準備の操作を示す。
- 新規と上書き候補の各行に、取り込んだ場合の販売番号（先頭0を含む全桁、番号なしは「なし」）、レジ登録対象、在庫連動を表示する。新規は店内コード、なければ元JANを販売番号とし、レジ登録対象・在庫連動は検証後の明示値を優先する。省略時はそれぞれ BIZ-01-D2（全桁0は対象外）、連動あり。上書き候補は30 §4.8 の `after_sales_number`・`after_plu_target`・`after_pos_stock_sync` を使う（TD-1386）。表示用の値で空欄を埋めず、上書きを選んだ行だけ元の `import_row` を確定に渡す。訂正後は再preview。
- エラー行は行番号 + エラーメッセージを日本語で表示する。色だけで示さない。一覧と案内はUI-01c-D18に従う。
- 重複行は行番号 + 商品コード + 商品名 + `スキップ / 上書き` の二択で示す。既定はスキップ。
- 取込ボタンは UI-01c-D19 の案内と同じ「インポート実行」。上書きを選んだ場合は確認で「上書きして実行」を押すまで確定しない。
- `committing` 中は取込ボタン、ファイル選択、上書き切替を disabled にする。戻る / reset は commit 完了後に出す。
- `result` では `created_count`, `updated_count`, `skipped_count` を数値で示し、`商品と在庫へ戻る` と `別のCSVを取り込む` を出す（UI-01c-D11。今の build は `商品一覧を確認`）。 スキップ件数は確定時の重複候補のうち上書きを選ばなかった行の数。行エラーは含めない。
- 「復元の後に直す品」の一覧から移ったときの案内と、`result` の「復元の後に直す品の一覧へ戻る」は UI-01c-D19。

## 60.6 Error / Recovery

プレビューと準備での番号衝突・付替えは UI-01c-D8 で確定を止め、30 §4.3 の行別の案内を全件表示する（形式の誤りが同時にあっても同じ）。確定の拒否は30 §4.9の先頭の理由を表示する。上書きの選び直しで解消しうる場合は「戻る」でプレビューと選択に戻り、相手の行を選んで確定し直せる。

- ファイル空: CMD validation error を Alert に表示し、ファイル選択へ戻れる。
- 文字コード判別不能 / 必須列不足: file-level error として Alert に表示し、別ファイルを選べる。
- 行エラー: preview 内で取り込まれない行として表示する（全件。UI-01c-D18）。新規または上書き選択が1行以上あり、UI-01c-D8の停止理由がないときだけ確定できる。直した CSV は「ファイルを選び直す」でその場で読み込み直せる。
- UI-01c-D8の停止理由がなく、取り込む対象が0件の場合: commit button は disabled。重複候補があれば「更新する商品の『上書き』を選んでください。」、なければ「登録できる行がありません」と表示する。
- commit internal error: preview state を保持し、再度 commit できる状態へ戻す。ファイル再選択を強制しない。
- 上書き確認 cancel: preview state と overwrite selection を保持する。

## 60.7 Cache / Navigation

- commit 成功時は D-052-C3 の SSOT helper を適用する。具体的な query key 集合は `src/lib/invalidation-contract.ts` だけに置く。
- `/products` への戻りは既定検索条件でよい。UI-01c は一覧検索条件の `returnTo` を持たない。
- `navigation.ts` の UI-01c は `to: "/products/import"`, `status: "active"` に切り替える。

## 60.8 Non-scope / Follow-up

- CSV テンプレートのダウンロード。
- preview 結果の server-side token / cache 化。
- CSV 列マッピング UI。
- 全重複行の一括上書き。
- import 中断 / cancel / resume。
- import 履歴画面。

## 60.9 Test Focus

- UI-01c-D1: `/products/import` route で page title と navigation active が一致する。
- UI-01c-D2: 準備・`previewImport`・`commitImport` が generated binding に存在し、ad hoc invoke を使わない。
- UI-01c-D14: FilePicker（native dialog + 任意 drop）から bytes を `previewImport` に渡せる。
- UI-01c-D4: reducer が `idle -> previewing -> preview -> committing -> result` と error / reset を正しく遷移する。
- UI-01c-D5: preview 件数サマリ、エラー行、重複行が日本語ラベルで読める。
- UI-01c-D6/D7: 重複行は既定スキップ、上書き選択時のみ確認ダイアログが出る。
- UI-01c-D8/D9: 通常の行エラーと正常行なら正常行を確定できる。正常行に要採番・番号衝突・割当不一致のいずれかが混じる場合と、確定対象0件では、理由を示して確定を止める。元のプレビューで確定できても、準備で対象外番号との衝突が分かったら上書き確認を含めて確定を止める。同一内容の再選択、衝突後の保存失敗、保存だけが失敗した場合を区別する。 別内容の元CSVでは引継ぎと空での開始を別々に試し、停止中の内容に戻ったときは二択で停止を回避できないことを確認する。
- UI-01c-D10: commit 成功時の実呼出し集合が D-052-C3 の独立 test oracle と完全一致する。
- UI-01c-D11: result で `created_count` / `updated_count` / `skipped_count` と次の導線が表示される。
- UI-01c-D12: committing 中は操作が disabled になり、cancel 可能に見せない。
- UI-01c-D13: Windows native L3 で FilePicker（native dialog + 任意 drop）、エラー・重複の見分け、上書き確認、結果導線を確認する。
- UI-01c-D16: 共有連動品、JAN無し連動品、明示的非連動品の販売番号・設定が取込後と一致する。上書き候補は同じ入力で登録済みの割当・設定だけ違う場合も区別でき、選ばなかった行のCSV入力を適用しない。
- UI-01c-D20: 準備直後の実行・上書き取消・確定拒否後の再選択・表示失敗からの再読・同名の写しの差替え・一覧再訪を区別し、ボタンの有無と生成コマンドの引数・呼出し回数を確かめる。
- UI-01c-D19: search に品があるときだけ品名・商品キー・手順が出て、取込みの後に一覧へ戻る link が出る。直接開いた画面には出ない。route は商品キーの先頭の 0 を保って画面へ渡す。
- UI-01c-D18: 51 件目以降のエラー行も行の番号と BIZ の文（原因と直し方）で出て、表の上に取り込まない旨と直し方の文が出る。
- UI-01c-D17（proposed・未実装、D-122）: `old_jan_question` のある重複行で `上書き` を選んだときだけ問いが出て既定が `ない`、`ある` かつ `上書き` の行だけが `oldJanAliases` に入り、`old_jan` が `old_jan_question` の値と同じで、`スキップ` に戻した行は入らない。field `old_jan_aliases` の error の後は preview・答え・選択が残り、答えを `ない` に直すとファイルを選び直さずに確定し直せる。ほかの失敗の message では preview し直す導線が出る。warning が重複行にも出る。新規登録候補の 51 件目の行の warning も、一覧の上のまとめに行の番号と文で出る。

## 60.10 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-06-25 | UI-01c Design Phase | route、generated command 方針、file input 例外、reducer state、preview/duplicate/commit UX、query invalidation、Windows native L3 を整理。 |
| 2026-10-17 | JAN の別名の design lane（D-122） | UI-01c-D17（前の JAN の問い、`oldJanAliases`、重複行の warning）を追加。実装は JAN の別名の runtime の lane。 |
| 2026-10-27 | 商品 CSV のプレビューの検査の lane（D-140） | UI-01c-D18（エラー行の全件表示と直し方の文）を追加し、UI-01c-D16 の warning の対象を BIZ-01-D10 の後の形に合わせた。 |
| 2026-12-11 | 店内コードの①（PR #350） | UI-01c-D19（「復元の後に直す品」の一覧から移ったときの JAN の入れ直しの案内と、一覧へ戻る link。TD-1281）を追加。 |
