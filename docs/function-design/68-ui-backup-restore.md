# UI-11b: バックアップ・復元画面

> 親文書: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> 対応REQ: QR-05 / REQ-901
> Design Phase: 2026-07-06。PR #141 で settings / log / backup 系 command bindings は配線済み。実効保存先常時表示（PR #144 L3 / Fable 裁定起源の follow-up）を追記。2026-10-07: PC の外の控えと復元の前の確かめ（D-114、UI-11b-F8〜F10・D14〜D16）を追記。runtime (a)（PR #190）で、一覧の行の入口の控えの確かめ（UI-11b-F9・D15 の一覧の行、§68.7 の `restore_inspecting`・`restore_blocked`・`restore_detail` と「閉じる」）、共通の確認の停止の 2 つの理由（UI-11b-D13）、手動バックアップの失敗の後の一覧の取り直し（§68.4）が入った。PC の外の控え（UI-11b-F8・F10・D14・D16）、「控えを選んで確かめる」の入口（UI-11b-D15 の file の入口）、保存先の選択の確かめ（UI-11b-F3、D-130）は runtime (b)（PR #194）で入った。

UI-11b は、ローカル SQLite DB の手動バックアップ、バックアップ設定、バックアップ一覧、復元を operator が 1 画面で扱うための画面である。backend 契約の正本は [71-mnt-backup.md](71-mnt-backup.md) と [43-cmd-settings-log.md](43-cmd-settings-log.md) に置き、本書は UI 側の状態遷移、文言、安全確認、query cache の扱い、Windows native L3 を固定する。

## 68.1 目的

- 非IT高齢オーナーが、バックアップ作成・保存先確認・復元を単独で完遂できる。
- 復元は DB 全体を過去状態へ戻す destructive 操作として扱い、真の Undo がないことを UI が隠さない。
- DB 破損からの復旧シナリオでは、現在状態を保存できない場合だけ break-glass で復元を続けられる。
- backup 系設定（`backup_enabled` / `backup_time` / `backup_path` / `backup_retention_days`）はこの画面が所有し、UI-11a 閾値設定へ混ぜない。

## 68.2 関数要求

| ID | 要求 |
|---|---|
| UI-11b-F1 | 画面表示時に `commands.getSettings()` と `commands.listBackups()` を読み、バックアップ設定とバックアップ一覧を表示する。 |
| UI-11b-F2 | `backup_enabled` / `backup_time` / `backup_retention_days` を UI-11b で更新できる。 |
| UI-11b-F3 | `backup_path` は native directory picker で選んだパスだけを、`commands.checkBackupDirChoice()` で確かめてから `commands.updateSetting()` に渡す（PC の外の控えの USB メモリの InventoryBackup フォルダは保存先にしない、71 MNT-01-D11）。自由入力欄は作らない。 |
| UI-11b-F4 | 手動バックアップは `commands.createBackup()` を呼び、成功・失敗とも一覧を再取得する（§68.4）。 |
| UI-11b-F5 | 自動バックアップ確認は実装済み。共通レイアウトが mount する `useAutoBackupCheck` の 60 秒 interval（画面に依らない）から `commands.checkAutoBackup()` を呼び、`true` の時は backup list を invalidate/refetch して完了 toast を表示する（UI-11b-D13）。 |
| UI-11b-F6 | 復元は、事前バックアップ作成、詳細提示、最終確認、`commands.restoreBackup({ backup_path })`、cache clear、ホーム遷移、結果 Alert の順で扱う。 |
| UI-11b-F7 | 復元失敗時は CMD 層の再接続契約に合わせ、recoverable failure と double failure を UI 状態として分ける。 |
| UI-11b-F8 | 「PC の外の控え」の card で、用意の状態・最後に PC の外へ写せた日時・差してある媒体・最後の失敗を出し、USB メモリを保存先として用意できる。記録の file が読めないときは「記録を作り直す」でその場で直せ、使わないときは「PC の外の控えをやめる」で用意の前に戻せる（USB の控えは任意、owner 決定 2026-10-22、repo 外の回答台帳 TD-381。UI-11b-D14、71 §71.11・§71.11.5a・§71.11.5b）。 |
| UI-11b-F9 | 復元の詳細へ進む前に `commands.inspectBackup` で控えを確かめ、新しすぎる版・壊れた控え・読めない控えを固有の文言で止める。一覧の行に加え、「控えを選んで確かめる」で選んだ file（USB メモリの上の控え・新しい PC での復元）も同じ流れに入る（UI-11b-D15、71 §71.12・§71.13）。 |
| UI-11b-F10 | 共通レイアウトの確認（UI-11b-D13）が `checkAutoBackup` の後に `checkOffsiteBackup` を呼び、写せなかったときに知らせる（UI-11b-D16）。 |

## 68.3 シグネチャ

UI は PR #141 で生成済みの `commands.*` だけを使う。

| Command | UI 用途 | 戻り値 / 入力 |
|---|---|---|
| `commands.getSettings()` | backup 系設定の初期表示。 | `AppSetting[]` |
| `commands.updateSetting(request)` | backup 系設定の保存。 | `UpdateSettingRequest { key, value }` |
| `commands.createBackup()` | 手動バックアップ、復元前の強制事前バックアップ。 | `BackupResult { file_path, file_name, size_bytes }` |
| `commands.checkAutoBackup()` | 共通レイアウトが mount する `useAutoBackupCheck` の 60 秒 interval（画面に依らない）の自動バックアップ確認（UI-11b-D13）。 | `boolean` |
| `commands.listBackups()` | バックアップ一覧。 | `BackupInfo[]` |
| `commands.getEffectiveBackupDir()` | `backup_path` 未設定時の実効保存先（アプリ既定フォルダ）常時表示。 | `String` |
| `commands.restoreBackup(request)` | 選択バックアップへの復元。 | `RestoreBackupRequest { backup_path }` -> `RestoreBackupResult`（43 §43.9） |
| `commands.getOffsiteBackupStatus()` | 「PC の外の控え」の card とホームの知らせ（D-114）。 | `OffsiteBackupStatus` |
| `commands.prepareOffsiteMedium(request)` | USB メモリを保存先として用意（D-114）。 | `PrepareOffsiteMediumRequest { selected_path }` -> `OffsiteMediumView` |
| `commands.checkOffsiteBackup()` | 共通レイアウトの確認から PC の外へ写す（D-114、UI-11b-D16）。 | `OffsiteCheckResult` |
| `commands.inspectBackup(request)` | 復元の前の確かめと「控えを選んで確かめる」（D-114、UI-11b-D15）。 | `InspectBackupRequest { backup_path }` -> `BackupInspection` |
| `commands.resetOffsiteState()` | 読めない記録の作り直し（D-114、UI-11b-D14、43 §43.8.6）。 | `OffsiteCheckResult` |
| `commands.stopOffsiteBackup()` | PC の外の控えをやめる（D-114、UI-11b-D14、43 §43.8.7）。 | `null` |
| `commands.checkBackupDirChoice(request)` | 保存先に選んだ folder が PC の外の控えの USB メモリの InventoryBackup フォルダでないかの確かめ（D-130、71 MNT-01-D11、43 §43.8.8）。 | `BackupDirChoiceRequest { selected_path }` -> `null` |

## 68.4 処理ステップ

### 初期表示

1. `getSettings` と `listBackups` を並列に読む。
2. `backup_enabled` / `backup_time` / `backup_path` / `backup_retention_days` を UI 用 state に変換する。
3. `BackupInfo.created_at` は和式日時に変換し、`size_bytes` は MB 表示にする。
4. 一覧の先頭行に `最新` Badge を付ける。

### 手動バックアップ

1. `createBackup` を呼ぶ。
2. 成功時は作成ファイル名とサイズを success Alert で表示する。
3. 失敗時は入力・設定 state を保持し、保存先の確認と再試行を促す。
4. 成功・失敗とも `listBackups` を再取得する（公開の後の失敗では確かめ済みの正式名が残りうる、71 §71.4 のエラーハンドリング。一覧は失敗の種類から推し量らない）。

### 保存日数（`backup_retention_days`、D-162 の (3)）

1. 画面の見出しは `保存日数`（71 の「保持日数」と同じ値）。
2. 1 以上の整数（ASCII の数字だけ、i32 の範囲）だけ保存する。空・数字でない・0 以下・小数・前後の空白は BIZ が `ValidationFailed`（「保存日数は 1 以上の整数で入れてください」、38 §38.3）で拒み、保存済みの値は変えない。画面はその理由を今の error の表示（Alert と toast）で出し、欄に入れた値は戻さない（隣の時刻の欄と同じ非制御の input）。

### backup_path 変更

1. native directory picker を開く。
2. operator がキャンセルした場合は何も保存しない。
3. 選択されたディレクトリを `checkBackupDirChoice({ selected_path })` で確かめる。`Err`（PC の外の控えの USB メモリの InventoryBackup フォルダと同じ folder。43 §43.8.2〜§43.8.7 の表の固定の文）か IPC の例外なら保存せず、設定の card の中に文を出し（`CmdError` は `describeError`）、現在の保存先の表示を保つ（`path_update_error`、§68.11 の backup_path 保存失敗）。用意の後に保存先を選ぶ順でも、選んだその画面で止めて名指す（71 MNT-01-D11）。
4. `Ok` のときだけ、選択されたディレクトリを `updateSetting({ key: "backup_path", value })` で保存する（確かめた値と同じ文字列）。
5. 保存後に `listBackups` と `getEffectiveBackupDir` を再取得し、新しい保存先の一覧・表示へ切り替える。

### 実効保存先の常時表示（PR #144 follow-up）

1. 画面表示時に `getEffectiveBackupDir` を読み、バックアップ設定カード内の `backup_path` 導線の近くに「現在の保存先」として常時表示する。
2. `backup_path` が空（未設定）の場合、実効パスはアプリ既定フォルダ（Windows では `AppData/Roaming/com.inventory-system.desktop/backups` 相当）になるため、「保存先が未設定のためアプリ既定フォルダに保存されます」を補足表示する。
3. 取得失敗時は表示行そのものを出さない。手動バックアップ・復元等の他機能は取得失敗の影響を受けない。
4. `backup_path` 保存成功後は本 query を invalidate し、新しい実効保存先へ表示を追随させる。

### PC の外の控え（D-114、UI-11b-D14）

1. 画面表示時に `getOffsiteBackupStatus` を読み、「PC の外の控え」の card に状態を出す（§68.9 の文言）。
2. 「この USB メモリを控えの保存先にする」は native directory picker を開き、選んだ path を `prepareOffsiteMedium` に渡す。cancel は何もしない。成功・失敗とも status を invalidate する（目印・状態の書込みの途中の失敗では、登録が済んでいることがある。card は取り直した status で決める）。成功は「控え N を PC の外の控えの保存先にしました」を success Alert で出す。失敗は `CmdError` の固定の文（43 §43.8.2〜§43.8.7）を card の中に出す。
3. 取得失敗時は card の中に「PC の外の控えの状態を取得できませんでした」と再読込 button を出す。手動バックアップ・復元等の他機能は影響を受けない。
4. `last_failure_kind = state_unreadable` のとき card に「記録を作り直す」button を出す。押すと `resetOffsiteState`（`offsite_resetting`）。成功・失敗とも status と backup list を invalidate する（CMD が先に backup を作る、43 §43.8.6。作り直しの失敗でも backup の作成は済んでいることがある）。card の原因の文と「記録を作り直す」button の有無は、失敗の種類から推し量らず、取り直した status（`last_failure_kind`）で決める（UI-11b-D14）。成功は「PC の外の控えの記録を作り直しました」を success Alert で出す。失敗は `CmdError` の固定の文を card の中に出す（USB メモリが差していない・作り直しを終えられない・新しい版のアプリの記録・写しの失敗。43 §43.8.2〜§43.8.7 の表）。取り直した status は 71 §71.11.5a の失敗の後の状態のとおり: 置き換えの前の失敗では `state_unreadable` のままで、原因の文と button が残り押し直せる。置き換えの後の失敗（親 directory の sync・写し）では読める記録になり、button は出ず、card の文は UI-11b-D14 の規則のまま（`stale` のときだけ原因の文）。
5. 用意の後（`prepared = true`。記録が読めないときを含む）は card に「PC の外の控えをやめる」button を出す。押すと確認の AlertDialog（「PC の外の控えをやめますか。USB メモリへの写しとホームの知らせが止まります。USB メモリの上の控えと PC の中のバックアップは消えません。」、button「やめる」「キャンセル」）を 1 段はさみ、「やめる」で `stopOffsiteBackup`（`offsite_stopping`）。成功・失敗とも status を invalidate し、card の文と「PC の外の控えをやめる」button の有無は取り直した status（`prepared`）で決める。成功は「PC の外の控えをやめました」を success Alert で出す（card は用意の前の文になる）。失敗は固定の文（43 §43.8.2〜§43.8.7 の表）を card の中に出す。取り直した status は 71 §71.11.5b のとおり: 移す前の失敗では用意の後のままで button が残り押し直せる。移した後の親 directory の sync の失敗では用意の前の文になり、button は出ない。

### 復元

> [D-194](../adr/2026-12-18-square-register.md) で替わる。復元後の締め待ちを外す。失った訂正を示し、正しい店舗への再接続と占有・予約の照合が済んでから発番を再開する。 この節の旧機種用の条件を新しい作業の根拠にしない。

1. 一覧行から復元対象を選ぶ。または「控えを選んで確かめる」で native file picker（`.db`）から file を選ぶ（USB メモリの上の控え、新しい PC での復元。UI-11b-D15）。
1a. 選んだ控えに `inspectBackup` を行う（`restore_inspecting`）。`newer_than_app`・`quick_check_ok = false`・`Err` なら `restore_blocked` で固有の文言を出し、復元へ進む button を出さない（UI-11b-D15）。
2. 詳細提示で日時・サイズ・補助的なファイル名 / パスと、確かめの結果（「この控えは戻せます」・商品の数・最後の記録の日時）を表示し、「この時点の状態に戻ります。この控えより後に記録した内容は消えます」を表示する。
3. 第一段として `createBackup` を自動実行する。成功しない限り通常経路では復元へ進めない。
4. 事前バックアップ自体が失敗した場合だけ、break-glass checkbox「今の状態は保存できませんが、復元を続けます」を表示する。operator が自分でチェックした時だけ最終確認へ進める。
5. 最終確認 AlertDialog で「元に戻せません」と対象日時を再掲し、実行ボタンのラベルに対象日時を含める。
6. `restoreBackup({ backup_path })` を呼ぶ。
7. 成功時は React Query cache を `invalidate` ではなく全消去し、ホームへ遷移する。ホームにUI-11b-D11の成功通知と、43 §43.9の結果に応じた次の案内を出す。プロセス再起動は求めない。
   - 43 §43.9が控えの採番表からの再開を返したときは「戻した控えは［作成日時］のものです。それより後に発行したラベルは以前からある商品も含めて剥がしてください。消えた商品を登録し直し、画面に『番号を照合できました』と出た品だけラベルを刷り直してください」と表示する。印刷プレビューは照合済みの品と除外理由を区別する（67 §67.12a）。
   - ホームの復元成功の案内と復元画面から「復元の後に直す品（残り N 件）」の一覧を開ける（TD-1231・TD-1279）。ホームの案内は、直す品があれば「復元の後に直す品が N 件あります。」、続けて毎回「控えを取った日（{日付}）より後の日の売上を取り込んでください。」（{日付} は結果の `backup_created_at`。出し方は下の先頭の項目と同じ）と、link「復元の後に直す品の一覧を開く」を出す。N は品だけを数え（結果の2つの一覧の合計）、先頭の項目は数えない（UI-11b-D17）。一覧は、先頭の項目の後に、1品に1項目を出し、項目ごとに、見出しの文・わけの短い文・操作のボタン1つ・畳んだ「くわしく見る」を置く。直し終わった品は一覧から消える。一覧を開くたびに（商品登録・商品CSVの取込みから戻ったときも）、`getSettings` で71 §71.7 手順6aに保存した43 §43.9の2つの一覧を読み（キーなしは空、JSONを読めない・行の形が違う場合は読取り失敗「復元の後に直す品の一覧を読めませんでした」。行の形は 43 §43.9 の行の形の決まりで、欄が 1 つ欠けても形が違う）、各不変キーを `commands.getProduct` で現在のDBに照会する。照会の読取り失敗は理由を示して再試行できるようにし、直し終わったと数えない。品の残りか先頭の項目がある間は、復元画面に入口を残す（品の残りが0件で先頭の項目だけが残るときの見出しは「復元の後に直す品（残り 0 件）」）。最後の1つ（品か先頭の項目）を片づけたときは「復元の後に直す品は 0 件です」と表示する。品の残りが0件で先頭の項目も無ければ、再訪時の入口は表示しない。項目は、先頭の項目と、品の2種類で、種類1を先に並べる。
   - **先頭の項目: 控えより後の売上の取込み**（品でない項目。UI-11b-D17、TD-1290）。`getSettings` で読んだ `restore_sales_reimport_since`（71 §71.7 手順6a の 7 が復元のたびに書く、控えを取った日時。43 §43.9）が空文字でなければ、品の項目より前に1つ出す（key なし・空文字は出さない。2つの一覧のJSONを読めない・行の形が違うときも、読取り失敗の文の下に出す。`getSettings` そのものの失敗は、印も読めないので、§68.11 の初期読込失敗になり、項目は出ない）。文（{日付} は値の日付の和式「12月1日」、{日時} は「12月1日 21:00」）: 見出し「控えを取った日（{日付}）より後の日の売上を取り込んでください」、わけ「戻したバックアップは {日時} のものです。」「それより後に取り込んだ売上は、戻したときに消えました。」「まだ取り込み直していなければ、レジの売上データをもう一度取り込んでください。」、ボタン「売上データ取込みを開く」（売上の取込みの画面 `/csv-import` へ移る。[55](55-ui-csv-import.md)。search は渡さず、移り先の画面は変えない）。「くわしく見る」は「取り込み終わったら、一覧から外してください。この項目は自動では消えません。」「対応したので一覧から外す」を出す。値が日時として読めない（file 名。71 MNT-01-D15）ときは日付を作り出さず、見出しを「戻したバックアップより後の売上を取り込んでください」、わけの1つ目を「戻したバックアップは {値} です。」にする（ホームの案内も同じ見出しの文）。
   - 一覧から外す操作で保存する残りの行は、ボタンを押した時点で作る。一覧の表示時に行ごとの保存内容を作らない。
   - **種類1: JANを入れ直す品**（`restore_jan_cleared_products`。71 §71.7 手順6a の 6 で元JANを空にした品。TD-1278）。商品の元JANが入っていれば直し終わりで、項目を出さない。文（〇〇はその品、△△は番号を受け取った品の品名。品名が無ければ「商品キー {キー} の品」）: 見出し「〇〇 の JAN を入れ直してください」、わけ「〇〇 の JAN が空になっています。」「前の JAN の番号は、いま △△ に貼ったラベルの店内コードとして使っています。」「〇〇 の箱にある JAN を、商品 CSV で入れてください。」、ボタン「商品 CSV で入れ直す」（商品CSVの取込みの画面 `/products/import` へ、その品の商品キーと品名を渡して移る。JANを直す道はCSVの上書きだけ。51 UI-01b-D5。移り先は品名・商品キーと手順を出し、取込みの後に「復元の後に直す品の一覧へ戻る」を出す。60 UI-01c-D19、TD-1281）。「くわしく見る」は13桁の番号と「〇〇（商品キー {キー}）の JAN から外し、△△（商品キー {キー}）の店内コードに付けました。」、「JAN が無い品や、もう扱わない品は、一覧から外せます。」「対応したので一覧から外す」を出す（入れ直せない品を一覧に残さない。TD-1281）。
   - **種類2: 控えに無い品**（`restore_missing_products`）。商品があれば直し終わりで、項目を出さず、`NotFound` の品だけを出す。文（□□は復元の前の品名〈行の `previous.name`。43 §43.9〉。`previous` が無ければ「商品キー {キー} の品」）: 見出し「□□ をもう一度登録してください」、わけ「□□ は、戻したバックアップに入っていない品です。」「そのため、いまは登録がありません。」「貼ってあるラベルは、そのまま使えます。」、ボタン「□□ を登録し直す」。ボタンはキーと店内コードの組を51 §7.5へ渡す。51 §7.5は、その組の行を保存した一覧から読み、案内に□□を出し、復元の前の値（43 §43.9 の `previous` の欄: 品名・元JAN・部門・取引先・売価・原価・税率・数量単位・在庫数・メーカー品番・「POS販売で在庫を減らす」）を欄に入れた状態で開く。どの欄も直せて、戻したデータに同じ名前の無い部門・取引先は未選択で前の名前を名指す（51 UI-01b-D27、71 MNT-01-D14。TD-1284・TD-1285）。51 §7.5の二択は毎回未選択で開き、選ぶまで保存できない。「レジにも登録する（前の登録があれば今の品名・売価に更新する）」はPLU書出しの未反映となり、枠は33 §16.4で選ぶ。「アプリにだけ登録し直す（レジは変えない）」は書出しの対象外となる（TD-1259）。「くわしく見る」は商品キー・店内コードと、「もう扱わない品は、一覧から外せます。」「対応したので一覧から外す」を出す。予約ありで `previous` が無い行（準備だけの予約を含む。1 組が無い場合は 71 MNT-01-D14）は、登録していた品とは限らないので、見出しを「商品キー {キー} の品 を登録するか確かめてください」、わけを「この番号の予約が残っています。」「復元の前に登録していた品か、商品 CSV で番号を準備しただけの品です。」「必要な品なら登録してください。要らなければ、一覧から外せます。」「貼ってあるラベルは、そのまま使えます。」にする（ボタンと「くわしく見る」は同じ。owner の決定 2026-12-11、repo 外の回答台帳 TD-1299。発注 1550 の Finding X2。文の最後の形は L3 で owner が見て決める）。予約なしの品は同じ番号を指定して登録し直せないので、見出しを「□□ が登録済みか確かめ、まだなら登録してください」、わけの2つ目からを「この番号の予約が見つからないため、同じ番号を指定しては登録できません。」「商品一覧で □□ を探してください。無ければ、商品登録の画面で登録してください。」「登録した品の番号が前の番号と違うときは、ラベルを貼り替えてください。」にする（TD-1229・TD-1232・TD-1237。登録済みかを先に確かめる形と、番号が変わると言い切らない形は、発注 1541 の Finding C1・C2・F1）。`previous` が無い行は、わけの 1 つ目（「□□ は、戻したバックアップに入っていない品です。」）を出さない（登録していた品とは限らない。見出しと 2 つ目からはそのまま。owner の決定 2026-12-11、repo 外の回答台帳 TD-1300）。予約なしの品のボタンは「対応したので一覧から外す」で、値を入れた登録の画面へ移る入口は持たない（UI-11b-D18、TD-1291）。使う人は通常の商品登録（51 §7.5）で入れる。通常の登録は一覧の行と結び付かないので、登録の後の項目は、付いた商品キーで分かれる: 行の商品キーと同じになれば（例: 元JAN の無い品は店内コードが商品キーで、発番の次の候補が前の番号だった場合）、一覧が前のキーで商品を見つけて項目を出さず、違えば項目が残り、使う人が外す（UI-11b-D18 の限界）。登録の手掛かりに、行に `previous` があれば、「くわしく見る」に、商品キー・店内コードに続けて「復元の前の内容です。商品登録の画面で入れるときに使ってください。」と、`previous` の欄の全部を、登録の画面の欄の名前で出す: 商品名・JANコードとメーカー品番（どちらも、無ければ「なし」）・部門・取引先（無ければ「取引先なし」）・売価・原価・税率・数量単位・初期在庫（`previous.stock_quantity`。登録の画面で入れる欄の名前で出す）・「POS販売で在庫を減らす」（「減らす」か「減らさない」）・廃番だったか（「前は廃番でした」か「廃番ではありませんでした」）。数の出し方は登録の画面の欄と同じ（原価は円、初期在庫は欄の単位で、`m` の品は cm を m に直す）。在庫が要再確認だった品（`previous.stock_range` が `null` でない）は、初期在庫の後に「復元の前も要再確認でした（{範囲}）」を添える（TD-1292。{範囲} の形は 51 §7.5 Create 2a と同じ）。値の後に「初期在庫は、復元の直前の在庫数です。棚の数と違えば、棚の数を入れてください。」（発注 1541 の Finding F3。51 §7.5 Create 2a が再登録の画面の初期在庫の欄の下に出す文と同じ趣旨）と、「登録が済んで、この項目が残っていたら、「対応したので一覧から外す」で外してください。」を出す。行に `previous` が無ければ、「くわしく見る」は商品キー・店内コードだけを出す。予約の有無を問わず、`previous.is_discontinued` が真の品は、わけの文の後に「前は廃番でした。」を出し、「くわしく見る」の中（予約ありの品は外す文の前）に「登録すると、表示中の品（廃番でない品）になります。廃番に戻すときは、登録の後に商品の修正の画面で「廃番にする」を押してください。」を出す（UI-11b-D18、TD-1288。登録するか一覧から外すかは使う人が選ぶ）。
   - 「対応したので一覧から外す」は、種類2では予約の有無を問わず、そのキーと番号の組だけを `restore_missing_products` から除き、種類1ではその品だけを `restore_jan_cleared_products` から除き、先頭の項目では `restore_sales_reimport_since` を空文字にして、`updateSetting` で保存する（ほかの key は書かない）。採番表の予約と商品は変えない（種類1の品の元JANは空のまま）。保存中は別の項目の操作と復元を待たせ、成功後に一覧と残数を更新し、失敗時は項目を残す（TD-1261）。保存の後の読み直しに失敗したら、「一覧を読み直す」で読み直せるまで一覧の操作を止める（古い一覧で書き戻さない）。同じ控えを戻し直すと、外した品のうち採番表に予約のある品と種類1の品は71 §71.7 手順6aの検査で再び一覧に出る。予約の無い種類2の品は一覧にしか記録が無いので、外した後は戻し直しても出ない（`carry_instore_record` の候補は採番表の予約と、復元の前の DB の商品と一覧だけ）。その品を通常の商品登録で入れ、その登録で店内コードが発行されていれば、戻し直しがその予約を引き継いだときに、登録した品が予約ありの品として出る（元JAN を入れて単独の品として登録した品は、元JAN が商品キーになり店内コードを発行しないので出ない。UI-11b-D18 の限界 (c)。発注 1544 の Finding K2・G1）。先頭の項目は、外していても、戻し直すたびに再び出る（売上の記録もまた控えの時点へ戻るため。71 MNT-01-D15）。
8. 失敗時は `CmdError.kind`（§68.7）に従って、recoverable failure または restart-required failure を表示する。
   - 移行失敗時も元DBへの復帰結果を示し、復帰できなければ通常画面に戻さない。

## 68.5 Design Decisions

| Decision ID | Decision | Rationale / source |
|---|---|---|
| UI-11b-D2 | 復元前の事前バックアップは強制。`createBackup` 成功前に通常の復元へ進めない。例外は事前バックアップ失敗時だけの break-glass checkbox。 | D-032。通常経路の安全策を弱めず、DB 破損復旧だけを残す。 |
| UI-11b-D3 | 確認は 2 段。一覧選択後の詳細提示と、最終確認 AlertDialog。復元実行ボタンのラベル自体に対象日時を含める。 | D-032。3 段以上は儀式化するため採用しない。 |
| UI-11b-D4 | 復元成功後は React Query cache を全消去し、ホームへ遷移し、成功 Alert を出す。アプリ再起動は不要。 | DB 全体が入れ替わるため invalidate では不足。backend は成功時に新接続を返す。 |
| UI-11b-D5 | restore 失敗 + 退避復元も失敗した double failure は、DSR-03 上部帯の全画面 destructive Alert、restart guidance、画面内操作 disabled で扱う。ページ離脱の強制ブロックはしない。 | 再起動が唯一の解であり、強制ブロックより誘導文言を優先する。 |
| UI-11b-D6 | `backup_enabled` / `backup_time` / `backup_path` / `backup_retention_days` は UI-11b が所有する。 | operator のメンタルモデルは「バックアップのことはバックアップ画面」。UI-11a は業務パラメータのみ。 |
| UI-11b-D7 | バックアップ一覧は和式日時を主情報、MB サイズを副情報、行ごとの復元導線、先頭行 `最新` Badge とする。ファイル名・絶対パスは主表示にしない。 | ファイル名やパスより「いつの控えか」が operator の判断軸。 |
| UI-11b-D8 | `backup_path` 変更は native directory picker のみ。自由入力は不可。現在の保存先は表示のみ。 | PR #125 の file dialog 移行前例に合わせ、WebView path 入力の誤操作を避ける。 |
| UI-11b-D9 | `checkAutoBackup` の呼出しは共通レイアウトが mount する `useAutoBackupCheck` の 60 秒 interval（画面に依らない）で frontend に実装済み（UI-11b-D13）。`true` の時は backup list を invalidate/refetch し、完了 toast を表示する。 | 自動バックアップの実行結果を一覧と利用者通知へ反映する契約。backend / binding も実装済み。 |
| UI-11b-D10 | Windows native L3 で、手動バックアップファイル、復元によるデータ切替、復元前自動バックアップ、backup_path 変更後出力を目視確認する。double failure は自動テスト + 文言目視のみ。 | ファイル実体と DB 入れ替わりは native runtime でしか最終確認できない。 |
| UI-11b-D11 | 復元成功の success Alert はホーム遷移後に表示する one-shot 通知とし、受け渡しは frontend の in-memory flag で行う。router / history state・URL search param は使わない。ホーム component は **mount 時に一度だけ** flag を component-local 表示 state へ取り込み（取り込みと同時に flag を消去）、**その mount 中は Alert を表示し続ける**（他 query の更新や再 render で消さない）。非表示になるのは unmount 後の再訪・reload・アプリ再起動・通常到達（flag なし）のみ。React StrictMode の二重 mount でも表示される Alert は 1 個。navigate が reject された場合は flag を消去し、次回ホーム到達で誤表示しない。復元失敗時は flag を set しない。 | history.state 経由は reload / 履歴再訪で残存し one-shot 性の証明が実装依存になる。in-memory は消滅が構造的に保証される。render 中の module read で consume する実装は StrictMode の discard render が flag を消費し Alert 不可視になり得るため、mount 時取り込み + mount 中表示維持を契約とする（表示寿命を規定しないと PR #144 L3「toast 見落とし」問題を再生産する）。D4 / F6 の「遷移先で success Alert」契約の実装機構を固定する。 |
| UI-11b-D12 | 復元成功 Alert を表示する mount effect は、D11 の one-shot flag を component-local state へ取り込んだ時に `scrollPageToTop()` を呼び、Alert の初期可視性を保証する。flag なしの通常 Home 到達では scroll しない。後続の実装 PR はこの negative test を完了条件とする（DSR-17 分類③）。 | 成功 Alert が下部 scroll 位置のまま画面外になる owner Windows native L3 P2（2026-08-29）。D11 の Alert 表示契約に可視性保証が欠けていた。 |
| UI-11b-D13 | 自動バックアップの確認（71 §71.8 のフロントエンドタイマー）は `useAutoBackupCheck`（backup-restore feature）が持ち、共通レイアウト（UI-12 `RootLayout`）が 1 回 mount する。mount 時に 60 秒の interval を 1 本張り、unmount で外す。mount の瞬間には呼ばない（起動時の確認は Rust の setup hook が持つ）。バックアップ画面は自分の interval を持たない。**実行中の guard**: 前の回の `checkAutoBackup` が解決するまで次の回は呼ばない（backend の Mutex は DB 処理を直列にするが、command の呼出しの積み上がりは防がない）。**通知**（owner 決定 2026-09-25 = (a)）: `true` なら backup list を invalidate し成功 toast `自動バックアップを作成しました`（当日のバックアップが無いときの即時作成を含め、1 日に数回まで）。`false` は何もしない。失敗は連続失敗の最初の 1 回だけ toast `自動バックアップ確認に失敗しました`（id `backup-auto-check-error`）、`true` / `false` が返れば連続失敗を解く。**停止の理由**: 確認を止める理由は 3 つで、どれかが残る間は止める。1 つは state を持たず、回のたびに導く: native の window の close の進行中の止め（取込み・取消の応答を待つ間。[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5 の 8）が集合にある間は、その回を呼ばずに飛ばし、世代番号は進めない（止めが外れた後の次の回から呼ぶ。取込み・取消の command が DB の Mutex を持つ間に main thread の `checkAutoBackup` が Mutex を待つと、× が処理されなくなるため）。残りの 2 つは互いに独立に module scope の in-memory state（UI-11b-D11 と同じ形、reload / 再起動で初期値）に持つ。選択の理由（UI-11b-D15 の控えを選んだ時点の停止。`resumeAutoBackupCheck()`〈画面の unmount・復元の card の「閉じる」〉が外し、復元を始める `holdAutoBackupCheckForRestore()` が復元の理由へ移す）と、復元の理由（実行中の復元の数と fatal。復元の開始と結果だけが変える）。復元の開始は選択の理由を復元の理由へ移す（選択の理由を外し、実行中の復元の数を 1 足す）。それ以外の操作は自分の理由だけを変える: resume は選択の理由だけを外し、復元の結果（release）は復元の理由だけを変える。**復元の間の停止**: `BackupRestorePage` は `commands.restoreBackup` を呼ぶ前に `holdAutoBackupCheckForRestore()`（実行中の復元の数を 1 足し、その画面の選択の理由を復元の理由へ移す）を呼ぶ（実行中の確認の解決は待たない）。D-114 の後は、控えの確かめの開始の時点で UI-11b-D15 の停止（実行中の回の完了を待つ）が先に効いている。世代番号も module scope に持ち、停止（選択の理由を立てる・`holdAutoBackupCheckForRestore()`）のたびに 1 進める。確認は呼ぶ時点の世代を控え、結果（`true` / `false` / 失敗）が届いた時点の世代と違えばその結果を捨てる（invalidate・toast・連続失敗の更新をしない。捨てたときも実行中の guard は解く）。停止の前に始まった確認の結果は、停止中に届いても、停止 → 復元 → 再開の後に届いても捨てられる。復元の結果が `restore_failed_unrecoverable` / `restore_durability_unknown` の 2 種なら `releaseAutoBackupCheckAfterRestore(true)`（実行中の数を 1 減らし、fatal にする。再起動まで外れない）、それ以外（成功・`restore_failed_recovered` などの fatal でない Err・IPC の例外）は `releaseAutoBackupCheckAfterRestore(false)`（実行中の数を 1 減らすだけ。世代番号は戻さない）。選択の理由が無く、実行中の復元が 0 で、fatal でなければ再開する。復元の結果は選択の理由を外さず、`resumeAutoBackupCheck()` は復元の理由を外さない。`BackupRestorePage` は復元の結果の後に `resumeAutoBackupCheck()` を呼ばない。理由: 画面の state（実行中か・fatal か）は離脱で消え、再訪した画面は前の復元を知らない（離脱 → 再訪 → 再離脱で再開させない。PC の外の控えの runtime (a) の Plan Review round 2）。復元の実行中に離れ、再訪して別の控えを選んだ後に前の復元が fatal でない結果で終わっても、新しい選択の理由が残るので、その控えの確かめ・詳細の間は止めたまま（同 round 3）。実行中の復元を数えるのは、先に終わった復元の結果が後の復元の停止を外さないため。 | 71 §71.8 は画面に依らない 60 秒ごとの確認を定めるが、確認がバックアップ画面を開いている間しか動かず、設定時刻のバックアップが取れない日が残っていた。全 route の親である共通レイアウトに置けば test で配線を確かめられる。結果が届いた時点で停止中かだけを見ると、再開の後に届いた古い `true` が成功 toast と一覧の invalidate を起こすため世代番号で比べる。棄却: §71.8 を実装に合わせて弱める / `main.tsx` に置く（配線を source 文字列でしか確かめられない）/ 実行中の確認の解決を待ってから復元する（待機中の確認は lock を取るまで file に触れず、結果を捨てれば足りる）/ 失敗を毎分 toast（売上の入力中などに毎分出る）。 |

| UI-11b-D14 | 「PC の外の控え」の card を設定の card の後に置く（D-114）。主情報は状態の 1 行: 用意の前「PC の外の控えは使っていません（任意。使わなくてもアプリは今までどおり動きます）。使うときは USB メモリを差して「この USB メモリを控えの保存先にする」を押してください。」／ 写せた後「最後に PC の外へ写した控え: 10月7日 9:01（控え 1、確かめ済み）」／ 用意したがまだ写せていない「まだ PC の外へ写せていません」。`stale` なら warning の Alert で、原因の文を次の順で選ぶ（ホームの UI-00-D12 と同じ順と文。ホームでは button の名前の前に「バックアップ画面の」を付ける）: (1) `last_failure_kind = state_unreadable` →「PC の外の控えの記録を読めません。USB メモリを差して「記録を作り直す」を押すか、使わないなら「PC の外の控えをやめる」を押してください。」と button「記録を作り直す」「PC の外の控えをやめる」（§68.4、§68.11）、(2) `local_backup_old`（71 §71.11.5）→「PC の外の控えが {N} 日前のままです。PC の中の新しいバックアップが作られていません。「今すぐバックアップを作成」を押すか、自動バックアップと保存先の設定を確かめてください。」（一度も写せていなければ「PC の外の控えがまだ写せていません。PC の中に新しいバックアップがありません。」に同じ後半）、(3) `last_failure_kind = source_unverified` →「PC の中の最新のバックアップを確かめられないため、PC の外へ写していません。「今すぐバックアップを作成」を押してください。」、(4) `last_failure_kind` が `storage_full` / `verify_mismatch` / `backup_dir_is_medium_folder` →「PC の外の控えが {N} 日写せていません。」（一度も写せていなければ「PC の外の控えがまだ写せていません。」）に、その種類の 43 の固定の文（43 §43.8.2〜§43.8.7 の表。例「USB メモリの空きが足りません」、`backup_dir_is_medium_folder` は「PC の中の保存先が、USB メモリの InventoryBackup フォルダと同じです。「保存先を選ぶ」で PC の中の別のフォルダを選び直してください」〈71 MNT-01-D11〉）を続ける（USB の差し直しでは直らない原因に USB の確認の文を出さない）、(5) それ以外（`io` を含む）→ 用意済みの媒体が見えていない（`attached` が空）なら「PC の外の控えが {N} 日写せていません。USB メモリが差してあるか確かめてください。」（一度も写せていなければ「PC の外の控えがまだ写せていません。USB メモリが差してあるか確かめてください。」）、見えている（`attached` が空でない。例: 書込み禁止の媒体）なら「PC の外の控えが {N} 日写せていません。USB メモリは差してありますが、写せません。いったん抜いて差し直し、直らなければ別の USB メモリを「この USB メモリを控えの保存先にする」で用意してください。」（一度も写せていなければ前半が「PC の外の控えがまだ写せていません。」。差してある媒体の札は副情報が出すので、この文は札を名指さない: 失敗した媒体と差してある媒体が同じとは限らない。design の packet の closeout の申し送り (a)、runtime (b) の起票で決めた、2026-10-23）。副情報: 差してある媒体（「差してある控え: 控え 2」／「用意した USB メモリが差さっていません」）と、`last_failure_kind` の固定の文（43 §43.8.2〜§43.8.7 の表）。記録を読めない（`last_failure_kind = state_unreadable`）ときは差してある媒体の行を出さない（状態と照合できないので `attached` は常に空で〈71 §71.11.5〉、USB メモリが差してあっても「差さっていません」と出てしまう。原因の文 (1) と固定の文が直し方を名指す）。button は「この USB メモリを控えの保存先にする」と「控えを選んで確かめる」、用意の後は「PC の外の控えをやめる」（§68.4 手順 5、確認を 1 段はさむ）。媒体の path は補助テキスト | owner 決定（2026-10-07、repo 外の回答台帳 TD-190 の Q4）「確かめて画面に出す」。PC の中の backup の成功と PC の外の保全の成功を分けて見せる（同じ「最新」Badge にまとめると、USB が抜けていても安心して見える）。札の名前（控え N）は入れ替えの運用で、どの媒体が差してあるかを目で合わせるため。原因の文を分けるのは、直し方が原因で違うため（PC の中の backup が古いと、USB を差し直しても写す元が古いままで知らせが消えない。D-127）。棄却: PC の中の一覧に PC の外の列を足す（行は PC の中の file で、PC の外の写しと 1 対 1 でない）／ 媒体の file の一覧を出す（運用者の判断は「最後に写せた日」だけで足りる）／ 原因を UI が日数から計算する（業務の規則を UI に置く。原因の材料は MNT が `local_backup_old` で返す） |
| UI-11b-D15 | 復元の詳細へ進む前に `inspectBackup` で控えを確かめる（71 MNT-01-D9）。入口は一覧の行と「控えを選んで確かめる」（native file picker、`.db`）の 2 つで、後は同じ state machine（§68.7）を通る。止める文言: 新しすぎる版「この控えは、より新しい版のアプリで作られています。この版のアプリでは戻せません。新しい版のアプリを入れてから戻してください（今のデータは変わっていません）。」／ 壊れた控え「この控えは壊れているため戻せません。別の控えを選んでください。」／ 読めない控え「この控えを読めませんでした。別の控えを選んでください。」。戻せる控えは「この控えは戻せます」と、商品の数・最後の記録の日時（取れたときだけ）を詳細に添える。止めた控えでは事前バックアップを作らず、復元の button を出さない。確かめた後の差し替えの失敗（MNT-03-D11 の最後の守り）は今の `restore_failed_recovered` の表示のまま。**共通の確認の停止**: 控えを選んだ（file picker なら選び終えた）時点で、`inspectBackup` を呼ぶ前に `suspendAutoBackupCheckAndWait()`（停止して世代番号を進め、実行中の回〈`checkAutoBackup` と `checkOffsiteBackup` の両方〉と、実行中の用意・作り直し・やめる〈§68.7 の画面をまたぐ排他〉の完了を待つ promise）を呼ぶ。止めたまま、`restore_blocked` / `restore_detail` / 事前バックアップ / 最終確認を通る。`ready` へ戻る（復元の card の「閉じる」。`restore_blocked` も同じ card の「閉じる」で戻り、「一覧へ戻る」を別に置かない。最終確認の「キャンセル」は `restore_detail` へ戻るだけで再開しない）と `resumeAutoBackupCheck()` を呼び、backup list を invalidate する（停止の待ちで捨てた確認の `true` が作った backup を一覧に出す）。画面を離れた（unmount）ときは `resumeAutoBackupCheck()` を呼ぶ。復元の実行中（`restoring`、`restoreBackup` の結果を待っている）と fatal の 2 種（`restore_failed_unrecoverable` / `restore_durability_unknown`）の後は、UI-11b-D13 の module scope の停止の理由が残るので再開しない（離脱 → 再訪 → 再離脱、再訪した画面の「閉じる」でも同じ）。復元の実行中に離れたときは、`restoreBackup` の結果が届いた時点で UI-11b-D13 の規則（fatal でなければ復元の理由を外し、再訪した画面で控えを選んでいればその選択の理由で止めたまま。fatal なら再起動まで止めたまま）が決める。Why: 媒体の掃除（71 §71.11.4 手順 g）と PC の中の保持日数の掃除が、詳細・最終確認の間に選んだ控えを消しうる（30 本の媒体で最も古い控えを選び、確認の間に 60 秒の確認が新しい控えを写すと、選んだ控えが消えて復元の対象が無くなる。Plan Review round 2）。D13 の「解決を待たない」は DB の lock を取るまで file に触れない `checkAutoBackup` だけの前提で、DB の lock を持たずに媒体の file を消す `checkOffsiteBackup` には成り立たない | 新しすぎる版の backup の復元が「もう一度お試しください」になり、何度試しても失敗する理由が伝わらなかった（`docs/backlog.md` の「保存と起動の守りの follow-up」の (2)）。新しい PC での復元（71 §71.13）は今の一覧（PC の中の保存先）に媒体の控えが出ないので、file を選ぶ入口が要る。「控えを選んで確かめる」と「戻す」を 1 つの入口にし、確かめるだけなら詳細を見て閉じればよい（復元は 2 段の確認〈UI-11b-D3〉が守る）。棄却: 新しい error kind で復元の後に知らせる（MNT-01-D9 の棄却案）／ 「確かめる」と「ファイルから戻す」を別の button にする（同じ選択と確かめを 2 か所に置く） |
| UI-11b-D16 | 共通レイアウトの確認（UI-11b-D13 の `useAutoBackupCheck`）は、`checkAutoBackup` の結果が届いた後（成否に依らず）に同じ回の中で `checkOffsiteBackup` を呼ぶ。mount の瞬間にも 1 回だけ `checkOffsiteBackup` を呼ぶ（起動直後に写し、ホームの知らせが連休明けに出続けないため。`checkAutoBackup` は mount で呼ばない UI-11b-D13 のまま）。実行中の回は `checkAutoBackup` から `checkOffsiteBackup` まで 1 つの `inFlight` とし、mount の 1 回も同じ guard・停止の理由・世代番号で管理する。PC の中の確認の結果が届いた時点で停止中または世代が変わっていれば、offsite は開始しない。開始済みの offsite は UI-11b-D15 の待つ対象に含め、結果の世代が違えば捨てる。停止の解除は UI-11b-D13 の選択と復元の理由の規則に従う（再訪した画面の unmount・「閉じる」でも実行中の復元・fatal の停止を外さない）。結果: 結果の種類に依らず（`not_prepared` / `no_local_backup` / `medium_missing` / `up_to_date` / `copied` と失敗のどれでも。世代番号が違って捨てた結果は除く）PC の外の控えの status を invalidate する（差してある媒体の表示は媒体の抜き差しで変わり、`medium_missing`・`up_to_date` でも変わりうる。日をまたいだ日数も 60 秒ごとに読み直る）。成功の toast は出さない（画面とホームの日時が知らせる）。失敗は連続失敗の最初の 1 回だけ toast「PC の外の控えを写せませんでした」（id `backup-offsite-error`）。`medium_missing` などの失敗でない結果は toast を出さない | 自動バックアップの確認と同じ場所・同じ停止の仕組みに置けば、復元との競合の守りを二重に持たない。毎日の成功を toast にすると営業中に毎朝出る（UI-11b-D13 の成功 toast は自動バックアップの作成に限る）。媒体が抜けているだけでは toast にせず、日数で知らせる（ホーム UI-00-D12、本書 D14）。棄却: 自動バックアップの command の中で写す（DB の Mutex を持ったまま数秒の copy をする）／ 別の interval を張る（停止と世代番号を二重に持つ）／ `copied` と失敗のときだけ invalidate する（抜いた・差し戻した媒体の表示が 60 秒たっても変わらない、Plan Review round 1） |
| UI-11b-D17 | 「復元の後に直す品」の一覧の先頭に、品でない項目「控えを取った日より後の日の売上を取り込んでください」を置き、売上の取込みの画面（`/csv-import`）へ移るボタンを付ける。印は品の2つの一覧と別の key（`restore_sales_reimport_since`。71 MNT-01-D15）で、復元のたびに出る。使う人が「対応したので一覧から外す」で外すまで残り、自動では消えない。残り N 件とホームの件数は品だけを数え、この項目を数えない。この項目が残る間は、品の残りが0件でも入口を残す。文と並びは §68.4 | owner の決定 2026-12-11（repo 外の回答台帳 TD-1289・TD-1290）: 復元の後にすることを一覧にまとめ、載っている物を片づければよい形にして導線を引く。復元は全部の品の在庫と売上を控えの時点へ戻すので、控えより後の売上の取込みはいつも要る。アプリは店が開いていた日を知らないので、取り込み終わったかは使う人が決める。件数に入れないのは、N が「品」の数で、ホームの件数（結果の2つの一覧の合計）と一覧の残数が同じ品を数える決まり（71 §71.7 手順6a の 6）を変えないため。棄却: 2つの一覧に行として混ぜる（71 MNT-01-D15）／ 件数に入れる（「直す品 N 件」が品の数でなくなる）／ 取込みの記録を見て自動で消す（71 MNT-01-D15）／ 売上の取込みの画面に案内と一覧へ戻る link を足す（この lane では足さない。要るかは L3 で見て決める）／ 復元で消えた記録（控えより後の入荷・廃棄・手入力の売上と、ほかの種類の記録）の入れ直しを同じ一覧に出す（次の lane。TD-1297。[backlog](../backlog.md#restore-stock-baseline)） |
| UI-11b-D18 | 控えに無い品の項目は、復元の前に廃番だった品（`previous.is_discontinued`）に「前は廃番でした。」を出す。予約の無い品は、「くわしく見る」に復元の前の値（行の `previous` の欄の全部）を出し、使う人がそれを見て通常の商品登録で入れられるようにする。値を入れた登録の画面へ移る入口（新しい番号の登録）は、この lane では持たない。通常の登録は一覧の行と結び付かないので、項目は、登録済みかを確かめてから登録するよう求め、登録の後に残っていれば使う人が外す。文と並びは §68.4 | owner の決定 2026-12-11（repo 外の回答台帳 TD-1288・TD-1291）。廃番: 登録の要求に廃番の欄が無く、登録し直すと表示中の品になるので、一覧で伝え、登録するか外すかは使う人が選ぶ。予約の無い品: 復元するのに復元の前の情報を絞らない（TD-1284 と同じ理由）ので、値は見せる。値を入れた新しい番号の登録の入口（TD-1287）を次の lane へ移したのは（TD-1291）、計画の変更の review 3 回目（発注 1537）の反例 2 つを、通常の登録要求と一覧の保存を別々に行う作りでは塞げないため: (1) 保存の直後に一覧の更新を失うと、項目が残り、同じ品と初期在庫を二重に登録できる（塞ぐには、登録と一覧から外すことを 1 つの TX で確定する）。(2) 通常の発番は、一覧にしか無い前の番号を使用中と数えないので、新しい番号が前の番号と一致しうる。次の lane の契約は [backlog](../backlog.md#restore-unreserved-register)。棄却: 廃番だったことを伝えない・廃番のまま登録する（71 MNT-01-D14）／ 入口をこの lane に残し、登録の後に一覧が画面の間の記憶でその組を除く（上の (1)・(2)）／ 予約の無い品は商品キーと店内コードだけを出す（商品登録を空から入れ直すことになる）／ 一覧が品名で商品を引いて、登録済みの項目を消す（品名は一意でなく、同じ名前の別の品を登録済みと誤る。確かめるのは使う人にする）。限界（TD-1291 の帰結。発注 1541 の Finding C1・C2・F1 が合成の DB で確かめた。塞ぐのは次の lane）: (a) 登録の後に項目が消えるかは、付いた商品キーで分かれ、登録の前には分からない。前のキーと同じになれば（合成の例: 前のキーも付いた番号も `2402000010016`）、一覧は前のキーで商品を見つけて項目を出さない。違えば（合成の例: 前のキー `2402000010016`、付いた番号 `2402010060018`）項目は残る。そこで文は「この項目は自動では消えません」「新しい番号になります」と言い切らない。(b) (a) で項目が残る場合に、外し忘れると、次に開いたときも同じ項目が出る。登録済みかを確かめずにもう一度登録すると、同じ品が 2 件になる（合成の例: 初期在庫 4 を 2 度入れて 2 品・合計 8）。防ぐのは、登録の前に商品一覧で品名を探すよう求める文だけ。(c) 前の行を外す前に同じ控えを戻し直すと、登録した品と前の行の 2 項目が並ぶことがある。並ぶかは 71 §71.7 手順 6a の 6 の照合で決まる: 前の行を残したまま戻し直し、戻した先に登録した品が無く、前と新しい〈商品キー、店内コード〉の組が違うときで、予約の有無は採用した採番表で組ごとに付く。番号が変わったかでは決まらず、店内コードが同じでも商品キーが違えば 2 項目になる（発注 1547 の Finding R1 の合成の例、TD-1298: 店内コードはどちらも `2402010030011` で、前のキー `2900000000087`〈元JAN をキーに持ち、後から店内コードを付けた品〉が予約なし、新しいキー `2402010030011` が予約あり）。外してから戻し直せば、登録した品の 1 項目だけが出る。2 項目にならない場合（発注 1544 の Finding K2・G1、発注 1547 の Finding S1）: 前と同じキー・番号が付いた品は、前の行が残っていても同じ組にまとまり、1 項目で出る（戻し直しがその予約を引き継げば予約あり）。元JAN を入れて単独の品として登録した品（元JAN が商品キーになり、店内コードを発行しない。30 §4.2 手順 3）は一覧に出ず、外していれば 0 項目、外し忘れは前の項目だけ |

## 68.6 Route / Components

| 要素 | 設計 |
|---|---|
| Route | `/settings/backup` は実装済み。`src/config/navigation.ts` の `ui-11b` も active 化済み。 |
| Page | `BackupRestorePage` の中に「復元の後に直す品」の一覧を置く。表示と入口は§68.4。 |
| Components | `BackupSettingsPanel`, `ManualBackupPanel`, `BackupListTable`, `RestoreDetailPanel`, `RestoreConfirmDialog`, `BackupPathPicker`, `RestoreFatalAlert`, `OffsiteBackupPanel`（D-114） |
| Query hooks | `useBackupSettings`, `useBackupList`, `useEffectiveBackupDir`, `useCreateBackup`, `useUpdateBackupSetting`, `useRestoreBackup`, `useAutoBackupCheck`, `useOffsiteBackupStatus`（D-114。status の読取りだけ）。D-114 の用意・作り直し・やめるは hook の file を分けず、`BackupRestorePage.tsx` の中の `useOffsiteActions` が 3 つの command を呼ぶ（invalidate を page に置く、§68.10）。控えの確かめは page が `commands.inspectBackup` を直接呼ぶ |
| Native API | `@tauri-apps/plugin-dialog` の directory picker（保存先・USB メモリ）と file picker（「控えを選んで確かめる」、`.db`）。自由入力 path は置かない。 |

## 68.7 State Machine

「PC の外の控え」の card の 3 つの button（用意・記録を作り直す・やめる）は、`restoreState.selected` がある間、または `controlsDisabled` の間は disabled にする。詳細・最終確認も選択を保持するため、用意の手順 6・作り直しの手順 7 が確認の本体を呼んで、選んだ控えを掃除する経路を閉じる。復元の card を閉じて未選択になり、busy / fatal でもないときだけ、status に応じた操作を再び有効にする。逆の順も閉じる: `offsite_preparing`・`offsite_resetting`・`offsite_stopping` の間は `isBusy` に入れ、`controlsDisabled` が一覧の行の復元の入口と「控えを選んで確かめる」も止める（用意などの実行中に控えを選べない。runtime (b) の計画の review の closure の P3、2026-11-02）。この排他は画面をまたいでも成り立たせる: `offsite_*` は画面の state で、実行中に画面を離れて戻ると消え、再訪した画面は前の操作を知らない（UI-11b-D13 が復元について扱ったのと同じ形）。そこで用意・作り直し・やめるの command の promise を `useAutoBackupCheck` の module に登録し（`trackOffsiteOperation`。成否に依らず、終わると外れる）、控えを選んだ時点の `suspendAutoBackupCheckAndWait()`（UI-11b-D15。一覧の行と「控えを選んで確かめる」の両方の入口）が、共通の確認の実行中の回と一緒にその完了も待ってから `inspectBackup` を呼ぶ。待つ間は `restore_inspecting` の「控えを確かめています」のままで、新しい文は足さない。再訪した画面で 3 つの button が有効に見えるのは変えない（押しても MNT の lock が直列にし、選択の後は上の規則で disabled になる）。

| State | Entry / action | Next | UI behavior |
|---|---|---|---|
| `loading` | `getSettings` + `listBackups` | `ready` / `load_error` | skeleton または progress を表示。 |
| `ready` | 初期表示完了 | `creating_backup` / `path_selecting` / `restore_inspecting` / `offsite_preparing` / `offsite_resetting` / `offsite_stopping` | 設定、手動作成、一覧、復元導線、PC の外の控えを操作可能。 |
| `offsite_preparing` | directory picker → `prepareOffsiteMedium` | `ready` | cancel は state 変更なし。成功・失敗とも `ready` へ戻り、結果を card の中に出す（D-114、UI-11b-D14）。 |
| `offsite_resetting` | 「記録を作り直す」→ `resetOffsiteState` | `ready` | 画面内の destructive ではない操作を一時 disabled。成功・失敗とも `ready` へ戻り、結果を card の中に出す（D-114、UI-11b-D14、§68.4）。 |
| `offsite_stopping` | 「PC の外の控えをやめる」→ 確認の AlertDialog →「やめる」→ `stopOffsiteBackup` | `ready` | 「キャンセル」は state 変更なし。成功・失敗とも `ready` へ戻り、結果を card の中に出す（D-114、UI-11b-D14、§68.4 手順 5）。 |
| `restore_inspecting` | 一覧行の選択、または「控えを選んで確かめる」の file picker → 共通の確認を止めて、実行中の回と実行中の用意・作り直し・やめる（前の画面で始めたものを含む）の完了を待つ → `inspectBackup` | `restore_detail` / `restore_blocked` / `ready` | file picker の cancel は `ready`（止めない）。確かめの間は「控えを確かめています」を出し、復元の導線と「閉じる」を disabled（D-114、UI-11b-D15）。 |
| `restore_blocked` | 新しすぎる版・壊れた控え・読めない控え | `ready` / `restore_inspecting` | 固有の文言（UI-11b-D15）。復元の button を出さず、事前バックアップを作らない。「閉じる」で `ready`。 |
| `creating_backup` | 手動 `createBackup` | `ready` / `backup_error` | 画面内の destructive ではない操作を一時 disabled。 |
| `path_selecting` | directory picker → `checkBackupDirChoice` → `updateSetting` | `ready` / `path_update_error` | cancel は state 変更なし。確かめの `Err`・例外は保存せず `path_update_error`（§68.4 の backup_path 変更）。 |
| `restore_detail` | 確かめで戻せると分かった控え（一覧行・選んだ file） | `pre_restore_backup` / `ready` | 対象日時・サイズ・確かめの結果・「この控えより後に記録した内容は消えます」を表示。「閉じる」で `ready`。 |
| `pre_restore_backup` | 自動 `createBackup` | `restore_confirm` / `pre_backup_failed` | 成功しない限り通常復元へ進めない。 |
| `pre_backup_failed` | 事前バックアップ失敗 | `restore_confirm` / `restore_detail` / `ready` | break-glass checkbox を表示。checkbox 未チェックでは進行不可。「閉じる」で `ready`。 |
| `restore_confirm` | 最終 AlertDialog | `restoring` / `restore_detail` | 「元に戻せません」と日時を再掲。実行ボタンに日時を含める。 |
| `restoring` | `restoreBackup` | `restore_succeeded` / `restore_failed_recovered` / `restore_failed_unrecoverable` | 画面内操作を disabled。 |
| `restore_succeeded` | CMD が Ok を返す | home route | Query cache を `clear` し、ホームへ遷移して success Alert（one-shot、UI-11b-D11）。Ok の後の `clear`・flag・遷移が失敗しても復元の失敗と表示しない（flag を消し、成功の toast を出す。navigate の reject と同じ fallback）。控えの採番表から再開した復元なら、ホームと同じ控えの日時と剥がす案内（`RestorePeelGuidance`）を復元画面に出す。 |
| `restore_failed_recovered` | CMD が **recoverable 分類**の Err を返す（DB 接続再確立済み） | `ready` | 復元失敗を表示し、一覧を再取得して再試行可能にする。復元の card は未選択へ戻す（再試行は一覧の行を選び直して確かめから。IPC の例外も同じ）。 |
| `restore_failed_unrecoverable` | CMD が **unrecoverable 分類**の Err を返す | terminal | DSR-03 上部帯の full-page destructive Alert、全操作 disabled、「アプリを閉じて、もう一度開いてください」。 |

`restore_backup` の MNT 層は失敗時に DB ファイルを退避から戻すが、有効な接続は返さない。CMD 層は `match` で処理し、「退避復元済み」の失敗に限り **create 能力のない open**（71 §71.7 MNT-01-D4）で再接続を試み、成功すれば recovered connection を Mutex に戻してから Err を返す。UI はこの recoverable failure を通常の再試行可能エラーとして扱う。復元後の状態が確定できない失敗、または no-create 再接続に失敗した double failure が restart-required 状態である（create 能力のある `init_database` を復旧再接続に使うと、main 不在時に空 DB が作られ recoverable に偽装される — MNT-01-D4 参照）。

recoverable / unrecoverable の判別は **CMD が返す構造化された `CmdError.kind`** で行う。確定値は `restore_failed_recovered` / `restore_failed_unrecoverable` / `restore_durability_unknown` であり、**エラーメッセージ文字列の部分一致に依存しない**（順 8 = P3-4 の error 表示統一と前方互換）。D-061（順14）により kind は generated enum `CmdErrorKind` へ型強化済みだが、restore 3 値の値・wire 文字列表現・terminal / recoverable 分岐・表示文言・error_id 併記契約はすべて不変であり、frontend の判別は bindings 由来 literal union を使う。unrecoverable 分類内でも表示文言は結果確定度で異なる — 復元結果が durability 不明のケース（71 MNT-01-D5 (e)(ii)）は失敗を断定せず「復元が完了したか確定できませんでした。アプリを再起動してください。」とし、結果は再起動後の reconcile が確定し、確認手段は §68.11 の best-effort 契約（操作ログが第一手段、記録系障害の持続時は復元対象日時のデータ内容確認）に従う（state machine への影響なし、terminal 分岐のまま。Codex 第 8 round P2-2）。文言（「アプリを再起動してください」等）は表示専用とし、frontend テストも識別子で固定する（PR #14 Codex 再々レビュー P2-2）。

restore_* 3 kind の表示（recoverable の定型 message、fatal Alert）には `CmdError.error_id`（40-cmd-product.md 5.3 CMD-ERR-D1）を「（エラーID: …）」として併記する（監査是正 順8 / D-053）。error_id は診断ログ突合のための correlation 情報であり、本節の文言設計・state machine・recovery 導線は不変。restore_* の表示所有権は本節にあり、共通 `describeError`（UI_TECH_STACK §6.4 UI-ERR-D1）は restore_* 表示には使わない。error_id が欠落した payload では ID 節を省略する。error_id は既存の固定文言と同一テキストノードに結合せず、別要素（例: Alert 内の別 `<p>`）で併記し、既存の完全一致 assertion の書換え範囲を最小化する。

## 68.8 Command Contract

| UI action | Command | Contract note |
|---|---|---|
| 初期設定読込 | `commands.getSettings()` | `AppSetting[]` から backup 系 4 key と、§68.4 の復元の後の 3 key（`restore_missing_products`・`restore_jan_cleared_products`・`restore_sales_reimport_since`）を読む。ほかの key は無視。 |
| 設定保存 | `commands.updateSetting({ key, value })` | UI-11b が保存するのは、backup 系 key と、§68.4 の「対応したので一覧から外す」が書く復元の後の 3 key だけ。`backup_path` は native picker 由来のみで、保存の前に `commands.checkBackupDirChoice({ selected_path })` が `Ok` を返した値だけ（43 §43.8.8）。 |
| 手動 / 事前バックアップ | `commands.createBackup()` | `BackupResult` の `file_name` と `size_bytes` を表示。`file_path` は詳細/補助表示のみ。 |
| 自動バックアップ確認 | `commands.checkAutoBackup()` | 共通レイアウトが mount する `useAutoBackupCheck` の 60 秒 interval（画面に依らない）で呼び、`true` の時は一覧を再取得する（UI-11b-D13）。 |
| 一覧読込 | `commands.listBackups()` | `created_at` は `YYYY-MM-DD HH:MM:SS` 文字列。UI で和式日時へ整形する。 |
| 復元 | `commands.restoreBackup({ backup_path })` | 成功時は再接続の上で 手順7の案内を表示。失敗は§68.7の3種。 |

## 68.9 UI / Wording

- 画面タイトル: `バックアップ・復元`
- ページ説明（① 説明セクション使用パターン、[02-component-catalog.md](../design-system/02-component-catalog.md) ①）: アプリのデータ全体をまとめて保存し、必要なときに元に戻すためのページです。自動バックアップの時刻を設定したり、今すぐ手動でバックアップを作成したり、保存先を選んだりできます。過去のバックアップから復元すると現在の記録は元に戻せませんが、復元の前には自動で今の状態のバックアップが作られます。
- 手動バックアップ button: `今すぐバックアップを作成`
- 保存先表示: `現在の保存先`（`getEffectiveBackupDir` が返す実効パスを表示。`backup_path` 未設定時は「保存先が未設定のためアプリ既定フォルダに保存されます」を補足）
- 保存先変更 button: `保存先を選ぶ`
- backup_path は表示専用。絶対パスは小さめの補助テキストにし、主情報にしない。
- 一覧主表示: `7月3日 21:00` のような和式日時。先頭行に `最新` Badge。
- サイズ表示: `12.4 MB` のような人間可読 MB。
- 復元詳細文言: `この時点の状態に戻ります。この控えより後に記録した内容は消えます`
- break-glass checkbox: `今の状態は保存できませんが、復元を続けます`
- 最終確認 title: `元に戻せません`
- 復元実行 button: `7月3日 21:00 の控えに戻す`
- double failure: `アプリを閉じて、もう一度開いてください`
- PC の外の控え（D-114、UI-11b-D14〜D16）: card の見出し `PC の外の控え`、button `この USB メモリを控えの保存先にする`・`控えを選んで確かめる`、用意の成功 `控え N を PC の外の控えの保存先にしました`、状態の文と止める文言は UI-11b-D14・D15、写せなかった toast `PC の外の控えを写せませんでした`、取得失敗 `PC の外の控えの状態を取得できませんでした`、button `記録を作り直す`、作り直しの成功 `PC の外の控えの記録を作り直しました`、button `PC の外の控えをやめる`、確認の文と button `やめる`・`キャンセル`（§68.4 手順 5）、やめた成功 `PC の外の控えをやめました`。
- 復元の card（UI-11b-D15）: button `閉じる`（控えを選んでから復元の実行の前まで出し、確かめ・事前バックアップの間は disabled）、確かめの間 `控えを確かめています`、戻せる控えの詳細 `この控えは戻せます`・`商品の数: N 件`（0 なら `商品の数: 0 件`、取れないときは行を出さない）・`最後の記録: 7月3日 21:00`（和式日時。取れないときは行を出さない）。「控えを選んで確かめる」で選んだ file の名前が §71.3 の規約に合わず作成日時が取れない（`BackupInspection.created_at = null`）ときは、詳細の見出しと最終確認の文・復元実行 button の日時の代わりに file 名を出す（例 `inventory.db の控えに戻す`。日時を作り出さない。runtime (b) の起票で決めた、2026-10-23）。
- 状態は色だけで表さない。`最新`、`保存先`、`復元できません`、`再起動が必要です` の日本語ラベルを主情報にする。PC の外の控えの古さも日数の文で表す（warning の色だけにしない）。

## 68.10 Query Invalidation

| Event | Query handling |
|---|---|
| 設定保存成功 | backup settings query を invalidate。`backup_path` 変更時は backup list と実効保存先（`getEffectiveBackupDir`）も invalidate。 |
| 手動 `createBackup` の結果（成功・失敗とも） | backup list を invalidate/refetch（公開の後の失敗では正式名が残りうる、§68.4 手動バックアップ）。 |
| 復元の card の「閉じる」 | backup list を invalidate/refetch（停止の待ちで捨てた `checkAutoBackup` の `true` が作った backup を出す、UI-11b-D15）。 |
| `checkAutoBackup` が `true` | backup list を invalidate/refetch し、成功 toast を出す（共通レイアウトが mount する `useAutoBackupCheck` の 60 秒 interval（画面に依らない）、UI-11b-D13）。 |
| `checkOffsiteBackup` の結果（種類に依らず、成功・失敗とも。世代番号が違って捨てた結果を除く） | PC の外の控えの status（`getOffsiteBackupStatus`）を invalidate（ホームの知らせも同じ query key。UI-11b-D16）。 |
| `prepareOffsiteMedium` の結果（成功・失敗とも） | 同じ status を invalidate。 |
| `resetOffsiteState` の結果（成功・失敗とも） | 同じ status と backup list を invalidate（CMD が先に backup を作る、43 §43.8.6）。 |
| `stopOffsiteBackup` の結果（成功・失敗とも） | 同じ status を invalidate（成功ならホームの知らせも消える）。backup list は変わらない（PC の中の backup に触れない）。 |
| 復元成功 | PC の外の控えの status も `queryClient.clear()` で消える（status は DB の外の file から読み直すので、復元で値は変わらない。71 §71.11.1）。 |
| 復元成功 | React Query cache を `queryClient.clear()` で全消去。DB が丸ごと変わるため invalidate ではなく clear。 |
| 復元成功後 | home route へ遷移し、遷移先で success Alert を出す。 |
| 復元失敗 recovered | cache 全消去はしない。backup settings/list を refetch し、再試行可能なエラーとして表示する。 |
| 復元失敗 unrecoverable | cache 操作より restart guidance を優先し、画面内操作を disabled にする。 |

## 68.11 Error / Recovery

| Error | Recovery |
|---|---|
| 初期読込失敗 | 設定/一覧の再読込 button を出す。 |
| 手動バックアップ失敗 | 保存先確認と再試行を促す。入力済み設定は保持する。保存先が固定できない・レジの SD の上（`validation`）なら、43 §43.6 の固定の文で原因と直し方を名指す（レジの SD の上なら見つけた `CASIO\SR500_550_4000` の folder の path と、SD の写しを drive の直下から folder の中へ移すか保存先を選び直すか。D-114、71 §71.4 の「書く先の固定」、MNT-01-D10）。自動バックアップが同じ原因で止まり続けると、PC の外の控えの知らせ（UI-11b-D14 の (2)、ホーム UI-00-D12）がこの button へ導き、ここで原因の folder が名指される。 |
| backup_path 保存失敗 | 選択した path は未保存として扱い、現在の保存先表示を維持する。選んだ folder が PC の外の控えの USB メモリの InventoryBackup フォルダと同じ（`checkBackupDirChoice` の `Err`）なら、43 の固定の文で原因と直し方（PC の中の別のフォルダを選び直す）を名指す（71 MNT-01-D11）。 |
| 実効保存先取得失敗 | 「現在の保存先」表示行のみ非表示。手動バックアップ・復元等の他機能は継続して操作できる。 |
| backup list 空 | `まだバックアップはありません` と表示し、手動作成導線を残す。 |
| PC の外の控えの status 取得失敗 | card の中だけに取得失敗と再読込 button。他の card は操作できる。 |
| PC の外の控えの記録の file が読めない（`last_failure_kind = state_unreadable`） | card に原因の文と「記録を作り直す」button（UI-11b-D14、§68.4）。作り直しは読めない file を元の bytes のまま別の名前へ退避し、差してある控えを登録し直して写す（71 §71.11.5a）。app data の file を手で動かさない。差し直しでは直らないので、USB を確かめる文にしない。新しい版のアプリの記録（`StateUnsupported`）は作り直さず、新しい版のアプリを入れる文（43 §43.8.2〜§43.8.7 の表）。USB メモリが差さっていない（`NoMediumAttached`）ときは、差して作り直すか「PC の外の控えをやめる」かの 2 つを名指す |
| USB の控えを使わない・やめたい | 「PC の外の控えをやめる」（§68.4 手順 5）。状態の file を退避名へ移して用意の前に戻る（71 §71.11.5b）。USB メモリの上の控えと PC の中の backup は消えない。また用意すれば同じ USB メモリを目印から使える |
| PC の中の保存先が USB メモリの InventoryBackup と同じ folder（`last_failure_kind = backup_dir_is_medium_folder`。用意の前に選んだ保存先と、drive 文字の割当ての変化） | 用意は書かずに固定の文を card の中に出す。確認は写さず、card の副情報（`last_failure_kind` の固定の文）と、`stale` なら UI-11b-D14 の (4) の文が「保存先を選ぶ」で選び直す直し方を名指す。選び直した次の確認（60 秒以内）で写る（71 MNT-01-D11） |
| PC の外の控えが古い原因が PC の中の backup（`local_backup_old`、`source_unverified`） | USB の文でなく、「今すぐバックアップを作成」と自動バックアップ・保存先の設定へ導く文（UI-11b-D14）。作成した次の確認（60 秒以内）で写り、知らせが消える |
| USB メモリの用意の失敗 | card の中に固定の文（43 §43.8.2〜§43.8.7 の表。レジの SD・USB メモリでない・新しい版のアプリで用意された媒体・空きなし・写せない・記録を読めない）。status を invalidate し、card は取り直した status で決める（§68.4 手順 2）。 |
| 控えの確かめで止めた（新しすぎる版・壊れた・読めない） | `restore_blocked` の固有の文言（UI-11b-D15）。「閉じる」で `ready` へ戻り、別の控えを選べる。 |
| 事前バックアップ失敗 | 通常復元は block。DB 破損復旧シナリオとして break-glass checkbox を明示した時だけ進める。 |
| restore 失敗 recovered | `バックアップの復元に失敗しました。現在のデータには戻しています。もう一度お試しください。` を表示し、操作可能状態へ戻す。 |
| restore 失敗 unrecoverable | full-page destructive Alert。`バックアップの復元に失敗し、DB接続の復旧もできませんでした。アプリを閉じて、もう一度開いてください。` と表示し、画面内操作を disabled。 |
| restore 結果 durability 不明（71 MNT-01-D5 (e)(ii)） | full-page destructive Alert（unrecoverable と同じ terminal 分岐）。ただし失敗を断定せず `復元が完了したか確定できませんでした。アプリを閉じて、もう一度開いてください。` と表示。結果は再起動後に確定し、完了していた場合は**通常は**操作ログに復元完了（起動時確定）が記録される（記録は best-effort — 記録系の障害が続く場合は現れないことがあり、その場合は復元対象日時のデータ内容で確認する。71 の補完処理契約参照）。 |

復元成功後に真の Undo は存在しない。MNT 層の `.restore_backup` 退避ファイルは成功後に削除されるため、UI は「元に戻せる」印象を与えない。

## 68.12 Windows Native L3

| ID | 確認項目 | 合格基準 |
|---|---|---|
| UI-11b-L3-1 | 手動バックアップ実行 | `createBackup` 成功後、一覧に新しい和式日時行が追加され、保存先ディレクトリに `inventory_backup_YYYYMMDD_HHMMSS.db` が実在する。 |
| UI-11b-L3-2 | 復元実行 | テスト DB で商品数など目視可能な差分を作り、復元後にデータが選択バックアップ時点へ切り替わったことを確認する。 |
| UI-11b-L3-3 | 復元前自動バックアップ | 復元操作の第一段で新しい backup file が作成され、そのファイル実体を保存先で確認できる。 |
| UI-11b-L3-4 | backup_path 変更 | native directory picker で新パスを選び、以降の手動バックアップが新パスへ出力される。 |
| UI-11b-L3-5 | double failure path | 自動テストで状態分岐・文言・操作 disabled・60秒 interval 停止（UI-11b-D13 の停止を指す。共通レイアウトの確認が再起動まで止まったままになる）を担保する。実機での誘発は求めない。 |
| UI-11b-L3-6 | USB メモリの用意と写し（D-114） | 用意の前の文が出る → USB メモリを差して用意 → card に「最後に PC の外へ写した控え: 今日の日時（控え 1、確かめ済み）」が出て、USB メモリの `InventoryBackup` に目印と正式名の `inventory_backup_YYYYMMDD_HHMMSS.db` がある（`.partial` が残らない）。 |
| UI-11b-L3-7 | レジの SD を選んだとき（D-114、MNT-01-D10） | レジの SD（または `CASIO\SR500_550_4000` を置いた試しの媒体）を選ぶと「これはレジの SD カードです…」が出て、SD に何も書かれない（前後で SD の一覧が同じ）。 |
| UI-11b-L3-8 | 2 本目の用意と入れ替え（D-114） | 1 本目を抜いてから 2 本目を差し、「控え 2」として用意する（店の PC は空きの USB の口が 1 つで、2 本を同時に差さない。repo 外の回答台帳 TD-198）→「差してある控え: 控え 2」と今日の日時。2 本目を抜いた状態では「用意した USB メモリが差さっていません」。1 本目を差し直すと 60 秒以内に「差してある控え: 控え 1」（drive 文字が変わってもよい）。 |
| UI-11b-L3-9 | 控えを選んで確かめる（D-114、UI-11b-D15） | USB メモリを差し直した後、その最新の控えを選ぶと「この控えは戻せます」と商品の数・最後の記録の日時が出る。閉じても DB は変わらない。 |
| UI-11b-L3-10 | 保存先に USB メモリの InventoryBackup を選んだとき（D-130、71 MNT-01-D11） | 用意した USB メモリが差してある状態で「保存先を選ぶ」→ その USB メモリの `InventoryBackup` を選ぶと、「PC の中の保存先が、USB メモリの InventoryBackup フォルダと同じです。…」が出て、「現在の保存先」が前と同じ。 |
| UI-11b-L3-11 | 復元の後に直す品（合成DB） | 一覧の先頭に、戻した控えの日付の「…より後の日の売上を取り込んでください」が出て、件数に入らず、ボタンで売上データ取込みへ移れ、外すと消え、戻し直すと再び出る。品が0件でもこの項目が残る間は入口が残る。同じ控えを戻し直し、予約の有無と準備だけの行を確認する。準備だけの行は、見出しが「商品キー … の品 を登録するか確かめてください」で、対応済みにしても予約が残る。再登録の画面は、案内に品名が出て、復元の前の値（43 §43.9 の `previous` の欄）が欄に入って開き、値を直せる。戻したデータに無い取引先は未選択で前の名前が出て、選ぶまで保存できない。レジの扱いを選んで初めて保存でき、残りへ戻る。初期在庫の欄の下に、売上の取込みを先にする案内が出て、在庫が要再確認だった品は復元の前の範囲も出る。前は廃番だった品には「前は廃番でした。」が出る。予約なしは、登録済みかを確かめる見出しと、同じ番号を指定しては登録できない理由が出て、「くわしく見る」に復元の前の値が出る。その値で通常の商品登録から入れ、項目が残っていれば「対応したので一覧から外す」で外せる。最後の1つを片づけると0件、再訪時は入口が消える。 |

L3 証跡に実店舗 DB、実 JAN、実商品名、価格、backup file、log file は入れない。必要な差分確認は synthetic / test DB で行う。

## 68.13 Non-scope

- UI-11a 閾値設定画面。
- UI-11c 操作ログ一覧画面。
- backend `check_auto_backup` の仕様変更（D-114 は今日の backup の判定を正式名だけにした〈MNT-01-D7〉が、画面の契約は変えない）。
- backup retention days の cleanup logic 変更。
- restore_backup 契約の変更（D-114 の確かめ〈UI-11b-D15〉は restore の前に足し、restore の command・error kind・2 段の確認は変えない）。
- 新しすぎる版・壊れた控えを実機で作る manual gate（自動テストで担保。`docs/DEV_WORKFLOW.md` の L3 Eligibility の条件 (3)）。
- PC の外の控えの「古い」の知らせを実機で 3 日待って見る manual gate（状態の file の日時を変える fixture は L3 Eligibility の条件 (3) に当たるので自動テストで担保。文言の目視は runtime の lane の human visual confirmation で扱う）。
- DB 破損状態を実機で意図的に作る manual gate。
