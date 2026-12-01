# アプリの配布・更新・前の版へ戻す手順（管理者向け）

> **対象**: アプリを管理する人。店の利用者の操作にしない。
> **引く正本**: 起動の拒否は [22-mnt-migration.md](function-design/22-mnt-migration.md) §3.2 の MNT-03-D11、前の版へ戻す DB の手順は [22](function-design/22-mnt-migration.md) §16 の「回復」とその写しの [migration-recovery-runbook.md](migration-recovery-runbook.md)（以下 runbook）、backup と復元は [71-mnt-backup.md](function-design/71-mnt-backup.md) と [68-ui-backup-restore.md](function-design/68-ui-backup-restore.md)。本書は正本の契約を引いて手順を並べ、正本に無い所は安全側に倒した管理者の判断を足す（初回の導入の条件、保管の規則、更新を始めない条件、起動の後の照合、前へ進むか戻すかの場面の分け方、起動しないときの保全、予行演習の退避と復帰）。食い違えば正本が正しい。
> **未確認の点**: 実機で確かめていない振舞いは「未確認（M*n*）」と書き、確かめ方を末尾の [確かめる項目](#確かめる項目) に載せる。M1〜M8 は 2026-10-24 に開発用の Windows で一度にまとめて確かめ（予行演習）、結果で本書を書き換えた。M9 は 2026-11-24 に店の PC で確かめた。

## 今の事実

repo の現物で確かめた（2026-10-17、`src-tauri/tauri.conf.json`・`.github/workflows/`・`src-tauri/src/lib.rs`・`src-tauri/src/db/`）。Tauri の振舞いは公式の資料で確かめた（同日。URL は各行）。

| 項目 | 今の値・振舞い | 出所 |
|---|---|---|
| MSI を作れる場所 | Windows の上だけ（WiX は Windows でしか動かない）。CI に Windows の build は無いので、開発用の Windows の clone で作る | [Tauri Windows Installer](https://v2.tauri.app/distribute/windows-installer/)、`.github/workflows/` |
| 作る installer の種類 | `bundle.targets` が `"msi"`（[decision-log](decision-log.md) D-132 (4)）。MSI だけができ、NSIS の setup.exe はできない（M1、2026-10-24 に確かめた） | `src-tauri/tauri.conf.json`（2026-10-24 に確かめた） |
| 製品名 | `productName` と窓の題（`app.windows[0].title`）は「在庫管理システム」、WiX の言語（`bundle.windows.wix.language`）は `ja-JP`（D-132 (1)） | `src-tauri/tauri.conf.json`（2026-10-24 に確かめた） |
| 更新の判定の鍵（upgrade code） | `bundle.windows.wix.upgradeCode` に `9a951e09-cc62-5404-be40-7dfe6250fee3` を固定した（D-132 (2)。雛形の名 `inventory-system-tauri-scaffold` の `productName` から作られた既定の値）。指定が無いと `productName` から作られる（`<productName>.exe.app.x64` の UUID v5）。更新のたびに同じでなければならない。`npm run tauri -- inspect wix-upgrade-code` は 2 行を出す: `Default WiX Upgrade Code, derived from 在庫管理システム: 0928b25a-2e81-56ce-b22a-c840966cac58`（今の製品名から作った既定の値。使われない）と `Application Upgrade Code override: 9a951e09-cc62-5404-be40-7dfe6250fee3`（設定の固定の値。MSI に使われる）。既定の値へ直さない | `src-tauri/tauri.conf.json`、[Tauri config: WixConfig](https://v2.tauri.app/reference/config/)、tauri-cli 2.11.1 の `inspect wix-upgrade-code`（2026-10-24 に確かめた） |
| 版 | `version` は `0.1.0`。MSI の版はここから作られ、形は `major.minor.patch.build`（major と minor は 255 まで、patch と build は 65,535 まで） | `src-tauri/tauri.conf.json`、[Tauri config: WixConfig](https://v2.tauri.app/reference/config/) |
| 古い版の上書き | `allowDowngrades` の既定は `true`（新しい版が入っていても古い版を入れられる）。tauri.conf.json に指定は無い | [Tauri config: WindowsConfig](https://v2.tauri.app/reference/config/) |
| 署名 | 無い（`certificateThumbprint`・`signCommand` の指定が無い）。署名はアプリの実行には要らない。browser から download した file では SmartScreen の警告が出得る | `src-tauri/tauri.conf.json`、[Tauri Windows code signing](https://v2.tauri.app/distribute/sign/windows/) |
| WebView2 | 既定の `downloadBootstrapper`（WebView2 が無いときに download して入れる。network が要る）。Windows 11 には WebView2 が入っている | [Tauri Windows Installer](https://v2.tauri.app/distribute/windows-installer/)、[DEV_SETUP_CHECKLIST.md](DEV_SETUP_CHECKLIST.md) §1.2 |
| MSI に入る実行 file | main の 1 つだけ。開発用の bin（`generate_bindings`・`generate_traceability`・`seed_demo_data`）は workspace の member `src-tauri/dev-tools` にあり、tauri-bundler は tauri の crate の bin だけを入れる（[decision-log](decision-log.md) D-137） | tauri-cli 2.11.1 の `get_binaries`、tauri-bundler の `generate_binaries_data` |
| データの folder | `identifier`（`com.inventory-system.desktop`、D-132 (3)）の名の folder（Windows では `%APPDATA%\com.inventory-system.desktop`）。DB は `inventory.db`。開発中の `npm run tauri dev` のアプリも同じ folder を使う | `src-tauri/tauri.conf.json`、`src-tauri/src/lib.rs` の `prepare_database_with_init`、68 §68.4「実効保存先の常時表示」（2026-10-24 に確かめた） |
| データの folder に DB が無い起動 | 起動の作業フォルダーに `inventory.db` があれば、それを取り込む。無ければ空の DB を作る | 22 §12、`src-tauri/src/lib.rs` の `prepare_database_with_init` |
| backup の保存先 | 設定の `backup_path`。未設定ならデータの folder の `backups` | 71 §71.9 |
| 起動時の自動の backup | migration の後に作られる。その起動で DB の版が前の版の扱える版を超えていれば、その backup は前の版では開けない | 71 §71.9、22 §16「回復」手順 1 |
| migration の当たり方 | 起動のたびに、DB の版より新しい migration を 1 つずつ当て、1 つごとに COMMIT する。失敗した migration だけが戻り、同じ起動で先に COMMIT した migration の版は残る。COMMIT の後の後始末の失敗でも起動は止まり、そのときは版が記録済み | 22 §3.2 の処理ステップ 5・MNT-03-D1、22 §16「回復」、`src-tauri/src/db/migration.rs` の `migrate` |
| 新しすぎる DB | アプリが扱える版より DB の版が新しいと、DB の論理内容を変えずに起動を止め、「このデータは、より新しい版のアプリで使われています。…」を出す。文言の末尾に「（データの版: *N*、このアプリが扱える版: *M*）」が付く | 22 §3.2 MNT-03-D11・§12.4 の文言の表、`src-tauri/src/db/mod.rs` の `DbError` の表示 |
| 起動を止めた文言の控え | 診断ログ（データの folder の `logs`）が使えれば、起動を止めた文言は表示と同じものがそこにも記録される。データの folder の確認・作成で止まったときはログの初期化の前なので記録されず、ログの初期化が失敗したとき（起動は続く）も記録されない。画面に出た文言は必ず全文を控える | `src-tauri/src/lib.rs` の `record_pre_window_fatal` と `run` の setup の順（データの folder の確認・作成〈`StartupFailureKind::AppDataDir`・`CreateAppDataDir`〉 → ログの初期化〈`DiagnosticLogConfig`〉 → DB の準備〈`prepare_database`〉）、22 §12.4 の MNT-03-D6 |

## 初回の導入の前に決めること

- **製品名は「在庫管理システム」にし、upgrade code は `9a951e09-cc62-5404-be40-7dfe6250fee3` で固定する（[decision-log](decision-log.md) D-132 (1)(2)）。** upgrade code は指定が無いと `productName` から作られる（[今の事実](#今の事実) の upgrade code の行。公式の資料で確かめた）ので、固定しないまま初回の導入の後に製品名を変えると、次の MSI は更新にならず別のアプリとして並んで入る見込み。固定する値は、製品名を変える前の既定の値（雛形の名から作られた値。公式の CLI の `tauri inspect wix-upgrade-code` の印字）で、`bundle.windows.wix.upgradeCode` に書き、製品名の変更と同じ commit に入れる。以後 upgrade code を変えない（変えた MSI は前の版を置き換えず、別のアプリとして入る）。固定が効くことは M4 で確かめた（2026-10-24）。日本語の製品名なので WiX の言語を `ja-JP` にする。
- **初回の導入（リリース）の版は、DB の作り直しの起点の migration を全部含む版にする。** 作り直しの起点の migration（22 §16 の vB と、D-118 の棚卸しの runtime の migration。22 §16 の「DB の作り直しと順」）は、行のある DB で止まり、止まった後の進め方が開発・試験 DB の作り直しになっている。店の PC へ初めて入れる版がそれを含まないと、後の更新がその migration で止まり、店の DB を作り直す経路になる。owner の決定（repo 外の回答台帳 TD-311、2026-10-17）: リリースの前（店の PC への初回の導入の前）は開発・試験 DB を何度作り直してもよい。初回の導入をリリースとし、その版はそれまでの作り直しの起点の migration を全部含む。リリースの後は作り直さない。初回の導入では DB が空から作られるので、それらの migration は行の無い DB に当たって止まらない。
- **`identifier` は `com.inventory-system.desktop` にし、その後は変えない（[decision-log](decision-log.md) D-132 (3)）。** データの folder（`%APPDATA%` の下の `identifier` の名の folder）と WebView の保存の folder（`%LOCALAPPDATA%` の下の同じ名の folder）の名なので、変えた版は前のデータを見ずに空の DB で起動する。
- **版の付け方。** 配布する MSI ごとに `version` を前より大きくする。版を上げずに作った MSI は、同じ版の前の MSI の上に聞かれずにそのまま入って置き換わり、「設定 → アプリ」の版も変わらない（M5、2026-10-24）ので、どの MSI が入っているかを版で見分けられなくなる。上げずに配布しない。`1.0.0-rc.1` のような後ろの付いた版は MSI の版の形（数字 4 つまで）に無いので使わない。

## 配布の記録

配布ごとに 1 行を、repo の外（管理者の保管場所）に残す。店の事実や日付を repo に書かない。

| 欄 | 中身 |
|---|---|
| アプリの版 | `tauri.conf.json` の `version` |
| commit | MSI を作った commit の SHA |
| 扱える DB の版 | その commit の `src-tauri/src/db/migration.rs` の `migrations()` の最大の `version`。その版が起動できたときの DB の版で、前の版へ戻すときの「旧版の最大の版」になる |
| MSI | file の名前と SHA-256 |
| 更新の前の backup | file の名前と SHA-256、写しの場所（流れ 3） |
| 確認の結果 | 流れ 4 の起動の後の確認 |
| 止まったときの写し | 流れ 5 の「アプリが起動しないときの保全」を行ったときだけ: file の名前と SHA-256、写しの場所 |

配布した MSI は前の版の分も消さずに保管する。前の版の MSI と、その版から更新したときの更新の前の backup の写し（流れ 3）は、owner が「その版へ戻す可能性を閉じる」と決めるまで一緒に保つ。

## 流れ 1: MSI を作る

開発用の Windows の clone（[DEV_SETUP_CHECKLIST.md](DEV_SETUP_CHECKLIST.md) §4.6 の `C:\Users\Alice\projects\inventory-system-desktop`）で、PowerShell から行う。

1. 配布する commit を checkout し、`git status` に変更が無いことと、`git log -1` が配布する commit であることを確かめる。変更が `package-lock.json` だけなら、[DEV_SETUP_CHECKLIST.md](DEV_SETUP_CHECKLIST.md) §4.6 の「毎回ハマる落とし穴」の 1 のとおり `git restore package-lock.json` で捨てて確かめ直す。`tauri dev` の後の改行だけの変更（§4.6 の「クリーンインストールの後に初めて build するときの落とし穴」の autocrlf の項）なら、その項のとおり `git diff --ignore-cr-at-eol --stat` の出力が空（「LF will be replaced by CRLF」の warning の行を除いて）のときだけ `git restore .` で戻して確かめ直す。それ以外の変更があれば、その clone の MSI を配布しない。
2. `npm ci --ignore-scripts`（[AGENTS.md](../AGENTS.md) の npm 供給網ガード、D-030）。
3. `npm run tauri build`。route の生成は build の中の Vite の plugin が行う。`failed to run light.exe` で止まったら、Windows の「設定 → アプリ → オプション機能 → Windows のその他の機能」で VBSCRIPT を有効にしてやり直す（[Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/)、2026-10-17 に確かめた）。それ以外で止まったら、その commit の MSI を配布しない。
4. 出来た MSI を `src-tauri\target\release\bundle\msi\` で探す。file の名前は `在庫管理システム_{version}_x64_ja-JP.msi` の形で、`bundle\` の下にできる installer は MSI だけ（M1、2026-10-24）。
5. `Get-FileHash <MSI の path> -Algorithm SHA256` を取り、配布の記録に MSI の名前・SHA-256・commit・扱える DB の版を書く。

## 流れ 2: 初回の導入

前提: [初回の導入の前に決めること](#初回の導入の前に決めること) が済み、予行演習（M1〜M8）と店の PC の M9 が済んでいる。

1. MSI を USB メモリ等で店の PC へ写し、写した file の SHA-256 が配布の記録と同じことを `Get-FileHash` で確かめる。違えば入れない。
2. MSI を開いて入れる。管理者の確認（UAC）が出て、全員向けに Program Files の下の製品名の folder へ入る（M2）。browser を通さずに写した MSI では SmartScreen の警告は出ない（M3。どちらも 2026-10-24 に開発用の Windows で確かめた）。警告が出たら、SHA-256 が記録と同じときだけ続ける。
3. 起動の前に、アプリを起動するショートカットの作業フォルダー（ショートカットのプロパティの「作業フォルダー」。MSI のショートカットでは入った folder。M2）に `inventory.db` が無いことを確かめる。あれば起動せずに止める（データの folder に DB が無い初回の起動は、作業フォルダーの `inventory.db` を取り込む。[今の事実](#今の事実)）。
4. アプリを起動し、ホームが出ることと、データの folder（`%APPDATA%\com.inventory-system.desktop`）に `inventory.db` ができたことを確かめる。起動しなければ入力を始めず、画面に出た文言を末尾の詳細まで全文控えて止める。
5. 設定の「バックアップ・復元」で保存先を確かめ、手動バックアップを 1 回作る（68）。
6. 配布の記録の確認の結果を書く。

## 流れ 3: 更新の前の backup

更新の前に、**今入っている版のアプリで** backup を作る。新しい版のアプリも、最初の migration の前にその版のままの控えを自動で作り、作れなければ migration を始めずに起動を止める（22 §25 の MNT-03-D26）が、この流れはそれとは別に今までどおり行う。その後の起動時の自動の backup は migration の後に作られるので、前の版へ戻すときに使えないことがある（71 §71.9、22 §16「回復」手順 1）。新しい版に migration があるかに関わらず、毎回この流れを行う。保存先の USB メモリなどを外したまま新しい版を起動したときは、更新の前の控えは既定の場所（データの folder の `backups`）にできる。USB メモリなどを差し直した後は、今ある手動のバックアップ（バックアップ画面の「今すぐバックアップを作成」）で今のデータを保存できる（更新の前の控えを USB へ写すものではなく、控えは既定の場所に残る）。

1. アプリへの入力を止める。
2. 代表の商品をいくつか選び、在庫の数を控える（流れ 4 の手順 5 で比べる）。流れ 5 から前へ進むために流れ 3 をし直すときの控え方は、流れ 5 の「前へ進むときの照合」のとおり。
3. 設定の「バックアップ・復元」で手動バックアップを作り、出来た file の名前（`inventory_backup_YYYYMMDD_HHMMSS.db`）を控える。
4. その file を、backup の保存先の外の、日付の付いた folder と PC の外の媒体の 2 か所へ写す。backup の保存先の中だけだと、保持日数を過ぎて消される（71 §71.5）。PC の外の媒体が PC の外の控えに用意した USB メモリ（D-114）なら、媒体の `InventoryBackup\` の外の folder に置く。中の規約の名前の file はアプリが写しとして数え、新しい 30 本を超えると消す（71 §71.11.7）。元の file と写し 2 つの SHA-256 が同じことを `Get-FileHash` で確かめる。
5. 配布の記録の「更新の前の backup」に、file の名前と SHA-256、写しの場所を書く。流れ 5 から流れ 3 をし直して前の版と戻す先の backup が変わらないとき（流れ 5 の「前の版と入力の基準」）は、追加の写しと書く。
6. アプリの窓を全部閉じ、タスク マネージャーでプロセス（「在庫管理システム」の名で出る。M2）が残っていないことを確かめる。

手順 3・4 のどれかが失敗したら（SHA-256 が 1 つでも違うときを含む）、更新を始めない。

## 流れ 4: 版を更新する

1. 流れ 3 を済ませる。
2. 新しい版の MSI を店の PC へ写し、SHA-256 を配布の記録と照らす。違えば入れない。
3. アプリが動いていないことを確かめてから MSI を開く。前の版が新しい版に差し替わり（「設定 → アプリ」は 1 つのまま）、データの folder の DB と中身は残る（M4）。アプリが動いたまま MSI を開くと、Windows の「使用中のファイル」の画面が出て、既定の「アプリケーションを終了してから再起動する」のまま OK を押すと、アプリが閉じられ、更新の後に立ち上がり直す（M8。どちらも 2026-10-24 に開発用の Windows で確かめた）。
4. アプリを起動する。これが新しい版の最初の起動で、このときに新しい版の migration が 1 つずつ DB に当たる。
5. 起動の後に確かめる: 代表の商品が出る、その在庫の数が流れ 3 の手順 2 で控えた数と同じ、過去の日報が出る、取込みの履歴が出る、「バックアップ・復元」の一覧が出る。**全部が合ったときだけ業務の入力を始める。** 1 つでも合わなければ入力を始めず、合わなかった項目と見えた値を控え、アプリを閉じて止める。前へ進むか戻すかは、流れ 5 の場面 1 で決める。
6. 配布の記録の確認の結果を書く。流れ 3 の写しは、[配布の記録](#配布の記録) の保管のとおり、前の版の MSI と一緒に保つ。

起動が止まったときは、入力を始めず、画面に出た文言を末尾の詳細まで全文控える（診断ログに残るとは限らない。[今の事実](#今の事実) の「起動を止めた文言の控え」）。

- 「このデータは、より新しい版のアプリで使われています。…」が出た: 入れた MSI が DB より古い。DB の論理内容は変わっていない（MNT-03-D11）。配布の記録から、「扱える DB の版」が文言の末尾の「データの版: *N*」と同じで、「確認の結果」で照合が全部合ったことのある版の MSI を選んで入れ直す（今入れた MSI は扱える版が *N* より小さいので選ばれない）。入れ直した後は流れ 4 の手順 5 で照合する。そういう MSI が記録に無ければ、入れずに止める。
- それ以外の文言（「データベースの準備に失敗したため、起動を中止しました。…」など）: 新しい版を使い続けない。DB が今どの版にあるかは、この文言では決まらない。流れ 5 の場面 2 で、前へ進むか戻すかを決める。22 §16 の migration の「止まった後の進め方」のうち DB の作り直し（vB など）は開発・試験 DB の手順で、店の DB に当てない（店の PC の版は、作り直しの起点の migration を初回の導入で済ませている。[初回の導入の前に決めること](#初回の導入の前に決めること)）。

## 流れ 5: 起動が止まったとき・不具合のときに前へ進むか戻す

新しい版を使い続けられないとき（流れ 4 で起動か照合が止まった、翌日以降に不具合が見つかった、入力を続けた後で起動が止まった）は、前へ進む（原因を直した修正版を入れる）か、前の版へ戻すかを owner が決める。**決めるまで今の DB を動かさない。** 下の「前の版と入力の基準」で入力の有無を、「場面を決める」で今の DB の版を知り、表の行で何をするかを決める。新しい版の起動が「このデータは、より新しい版のアプリで使われています。…」で止まったときは、この流れに入らず、流れ 4 の「起動が止まったとき」の 1 つ目のとおり MSI を選び直す。

戻し方は、**今の DB の版**が前の版の扱える版（配布の記録の、前の版の行の「扱える DB の版」）以下かで決まる。前の版のアプリがそのまま開けるのは、今の DB に残った版が前の版の扱える版以下のときだけ（22 §16「回復」）。

**前の版と入力の基準**（場面 1・2、表、下の 1〜3 はこれを引く）: 前の版は、最後に流れ 3 を行った版で、そのとき作った backup を**戻す先の backup** と呼ぶ。下の 2 で実際に戻す file の選び方は、22 §16「回復」の手順 1 と [migration-recovery-runbook.md](migration-recovery-runbook.md) の手順 1 のとおりで、流れ 3 で作った backup とは限らない（戻すアプリの版と、入力の有無・照合の基準は変わらない）。ただし、流れ 4 で入れた版（新しい版・修正版）のうち、照合（流れ 4 の手順 5。下の「前へ進むときの照合」を含む）で 1 度も入力を始めてよいと決まっていない版で流れ 3 をし直したときは、前の版と戻す先の backup を変えない（照合の合わなかった状態を戻す先にしない）。そのとき作った backup は、配布の記録に追加の写しと書いて、戻す先の backup と同じく保つ。入力の有無は、戻す先の backup より後に業務の入力をしたかの 1 つで決める。どの版で入力したかや、どの版の起動が止まったかでは決めない。修正版を何度入れても、入力を始めてよいと決まったことのある版で流れ 3 をし直すまで、前の版と戻す先の backup とこの基準は変わらない（例 1: 前の版で流れ 3 をした後に新しい版で入力し、その版の再起動が止まり、修正版の最初の起動も止まったときは、入力の後。例 2: 版 A で流れ 3 をし、版 B の照合が合わず、B で流れ 3 をし直して修正版 C を入れ、C の照合も合わないか起動が止まったときは、前の版は A、戻す先の backup は A で作ったもの、入力の前）。

**アプリが起動しないときの保全**（今入っている版が起動しないとき、前の版か修正版の MSI を入れる前に毎回行う）: アプリの中で backup を作れないので、アプリのプロセス（「在庫管理システム」の名で出る。M2）が残っていないことをタスク マネージャーで確かめてから、データの folder の `inventory.db` と、あれば `inventory.db-wal`・`inventory.db-shm` を、元の file はそのままにして、日付の付いた folder と PC の外の媒体の 2 か所へ写す。元の file と写しの SHA-256 が file ごとに同じことを `Get-FileHash` で確かめ、配布の記録の「止まったときの写し」に書く。どれかが失敗したら MSI を入れない。この写しは、MSI を入れる前の状態を残すもの（前の版を上から入れても、アンインストールしても、データの folder の DB は残る〈M6・M7、2026-10-24〉。起動しない今の DB をそのまま控えておく）で、前の版へ戻すのに使う file は下の 2 のとおりに選ぶ。

**場面を決める**（DB を動かさずに決める）:

- **場面 1: 新しい版が 1 度でも流れ 4 の手順 5（起動の後の照合）まで進んだ。** 照合が合わなかった、翌日以降に不具合が見つかった、入力を続けた後で起動が止まった、のどれも場面 1。migration は最初の起動で全部当たっている（1 つでも失敗すれば起動が止まる。22 §3.2 の処理ステップ 5・6）ので、今の DB の版は配布の記録の新しい版の行の「扱える DB の版」。入力の有無は上の基準のまま。表の行で決める。
- **場面 2: 流れ 4 の手順 4 で、新しい版の最初の起動が止まった。** 入力の有無は上の基準のまま（この起動が止まったことでは決まらない）。止まる前に COMMIT した migration の版は残り、COMMIT の後で止まることもある（[今の事実](#今の事実) の migration の当たり方）ので、文言に出る migration の番号から版を決めない。下の 1 の手順で前の版の MSI を入れて起動し、その結果で今の DB の版を決め、表の行で決める。
  - 前の版が開いた: 今の DB の版は前の版の扱える版以下。1 で戻ったことになる。
  - 前の版が「このデータは、より新しい版のアプリで使われています。…」で止まった: 文言の末尾の「データの版: *N*」が今の DB の版で、前の版の扱える版を超える。DB の論理内容は変わっていない（MNT-03-D11）。
  - 前の版もそれ以外の文言で止まった: 版が分からないので、配布の記録の版で安全側に決める。新しい版の行の「扱える DB の版」が前の版の行より大きければ、前の版の扱える版を超えたものとする。同じなら、この更新で版は上がっていないので、前の版の起動の失敗として文言を全文控えて止める（表へ進まない）。

| 今の DB の版と入力（上の基準） | 戻すとき | 前へ進むとき |
|---|---|---|
| 前の版の扱える版以下（入力の前・後とも） | 下の 1。DB を動かさないので、失うものは無く、入力も残る | 前の版か新しい版の起動する方で、流れ 3 から修正版へ更新する。どちらも起動しなければ下の 3 |
| 前の版の扱える版を超え、入力の前 | 下の 2。失うものは無い | 新しい版が起動するなら、流れ 3 から修正版へ更新する。起動しなければ下の 3 |
| 前の版の扱える版を超え、入力の後 | 下の 2。入力は戻らない（runbook の手順 5 で保全した今の DB にだけ残る） | 上の行と同じ |

**前へ進むときの照合**（修正版での流れ 4 の手順 5）も全項目の一致を求め、在庫の数は流れ 3 の手順 2 の控えと比べる。起動する版で流れ 3 をし直して前へ進むときは、その手順 2 で、し直す前の戻す先の backup より後に入力が無ければ、控え直さずにそれまでの控えを使い（照合が合わなかった版の数を控えにしない）、入力があればし直した流れ 3 の版で控える。控えを取れないのは、今入っている版が起動しないうえに入力の後のとき（下の 3 と、下の 1 で新しい版が起動しないとき）だけで、そのときだけ、在庫の数の外の項目が全部合い、owner が在庫の数を見て入力を始めると決めたときに始める。下の 3 で入力が無ければ、それまでの控えと比べる。

1. **今の DB の版が前の版の扱える版以下で、戻すとき**（場面 2 の版の確かめもこの手順）: 新しい版が起動するなら、先に新しい版で、戻す先の backup より後に入力があれば流れ 3 の手順 2 と同じく代表の商品の在庫の数を控え（下の「戻した後の照合」で比べる）、手動バックアップを作り、流れ 3 の手順 4 と同じく 2 か所へ写して SHA-256 を確かめる（この DB の版は前の版で開ける。前の版の MSI を上から入れても DB は残る〈M6〉が、入れる前の状態を残す）。起動しないなら、上の「アプリが起動しないときの保全」をする。アプリを閉じ、プロセスが残っていないことを確かめてから、前の版の MSI を入れる（`allowDowngrades` が既定の `true` で、新しい版の上に前の版の MSI は止まらずに入り、前の版に置き換わる。データの folder の DB はそのまま残る。M6、2026-10-24）。DB は動かさず、そのまま起動する。開いたら、下の「戻した後の照合」をする。「このデータは、より新しい版のアプリで使われています。…」で止まったら、今の DB の版は前の版の扱える版を超えている。DB は変わっていない（MNT-03-D11）ので、表の超える行に従う。
2. **今の DB の版が前の版の扱える版を超え、戻すとき**: 前の版のアプリは今の DB を開けない（MNT-03-D11）。アプリの中の復元も前の版へは戻せない。runbook の 7 手順で戻し（戻す file は runbook の手順 1 のとおりに選び、その写しを使う）、最後に前の版の MSI を入れる（1 の確かめで入れ済みなら、runbook の手順 7 は起動だけ）。今の DB は runbook の手順 5 で保全され、戻す先の backup より後の入力はそこにだけ残る。
   - runbook は v8 を例に書いてある。v8 より後の migration を含む版から戻すときは、その migration の 22 の節に戻す手順があるかを確かめる。無ければ DB を戻さず、修正版で前へ進む。
   - runbook の手順 4 は `sqlite3` の CLI を使う。店の PC に `sqlite3` は入っていない見込みなので、backup の写しを開発用の PC で確かめる。確かめた写しそのものを店の PC へ写し戻し、SHA-256 が開発用の PC で取った値と同じことを確かめてから、runbook の手順 6 でその写しを置く。

**戻した後の照合**（1・2 で前の版が開いた後、入力を始める前）: 流れ 4 の手順 5 の項目を全部確かめ、全部が合ったときだけ業務の入力を始める。在庫の数を比べる控えは、2 では戻す先の backup を作った流れ 3 の手順 2 の控え。1 では、戻す先の backup より後に入力が無ければその控え、入力があれば 1 で新しい版が起動したときに控えた数で、新しい版が起動せず入力の後なら上の「前へ進むときの照合」の控えを取れないときの段のとおり。1 つでも合わなければ、流れ 4 の手順 5 と同じく入力を始めずに止め、owner に諮る。

3. **前へ進むが、今入っている版が起動しないとき**: 流れ 3 はアプリが起動することを前提にしているので、代わりに次の順で行う。
   1. 上の「アプリが起動しないときの保全」をする。
   2. 戻す先の backup の写し（流れ 3）と前の版の MSI は、[配布の記録](#配布の記録) の保管のとおり保つ（修正版でも直らず、上の 2 で戻すときに使う）。
   3. 修正版の MSI を流れ 1 で作り、流れ 4 の手順 2 から入れる。DB は動かさない（修正版の最初の起動で、その migration が当たるだけ）。修正版の起動も止まったら、修正版を新しい版として場面 2 から決める。前の版と戻す先の backup と入力の有無は、上の基準のまま変わらない。
   4. 照合の在庫の数は、表の下の「前へ進むときの照合」のとおりに比べる。

DB を戻しても、レジの側（PLU の登録・販売）は戻らない。戻した時点の後に PLU を書き出していたら、そのまま書き出し直さず、レジとの対応を確かめてから扱う。売上の取込みも、戻した取込みの履歴との関係を確かめてから行う。

## 確かめる項目

M1〜M8 は開発用の Windows（店の PC ではない）で、試験用のデータだけで確かめる。店のデータを使わない。owner の手が要る操作なので、M1〜M8 を一度の回にまとめる。M9 は店の PC で、初回の導入の前に確かめる。結果は配布の記録と同じ場所に残し、本書の「未確認」を結果で書き換える。M1〜M8 は 2026-10-24 に、M9 は 2026-11-24 に確かめ、下の表の「結果」の列と本文に書いた。

予行演習の準備と片付け（MSI のアプリと開発中のアプリは `identifier` が同じで、同じデータの folder〈`%APPDATA%\com.inventory-system.desktop`〉と同じ WebView の保存の folder〈`%LOCALAPPDATA%\com.inventory-system.desktop`。[22](function-design/22-mnt-migration.md) §16 の「確かめた前提」、[packet](archive/plans/2026-10-23-msi-fix.md) の Contract Probe P10〉を使う。M7 のアンインストールと試験用のデータの投入が、開発に使っているものに当たらないようにする）:

- 始める前に: MSI のアプリと開発中のアプリ（`npm run tauri dev`）を全部止め、タスク マネージャーでプロセスが残っていないことを確かめてから、開発用の Windows の `%APPDATA%\com.inventory-system.desktop` と `%LOCALAPPDATA%\com.inventory-system.desktop` のそれぞれについて、あったか無かったかを配布の記録と同じ場所に控え、あった物は丸ごと別名（日付の付いた名）へ退避して、その名も控える。
- 版 A の MSI を入れた後、**最初の起動の前に**、アプリを起動するショートカットの作業フォルダーに `inventory.db` が無いことを確かめる。あれば起動しない（データの folder に DB が無い起動は、作業フォルダーの `inventory.db` を取り込み〈22 §12〉、試験用のデータに混ざる）。M7 の後など、データの folder に `inventory.db` が無い状態で起動する前も毎回同じ。
- 試験用のデータは、版 A の MSI を一度起動してアプリを止めた後、`src-tauri` で版 A と同じ commit を checkout して `cargo run --bin seed_demo_data -- --db "$env:APPDATA\com.inventory-system.desktop\inventory.db"` で投入する。版 B の commit で投入すると DB が版 B の版になり、版 A が起動を止める（MNT-03-D11）。
- 終わった後は次の順で戻す: (1) MSI のアプリと開発中のアプリを全部止め、プロセスが残っていないことを確かめる。(2) 予行演習で出来た `%APPDATA%\com.inventory-system.desktop` と `%LOCALAPPDATA%\com.inventory-system.desktop`（試験用の folder）があれば、それぞれ消さずに別の名へ変えて保全する。(3) `%APPDATA%` と `%LOCALAPPDATA%` のどちらにも `com.inventory-system.desktop` の名の folder が無いことを確かめる。あれば (1) からやり直し、無いと確かめるまで次へ進まない。(4) 始める前に「あった」と控えた folder だけ、退避した名を `com.inventory-system.desktop` に戻す。「無かった」と控えた folder は戻す物が無いので、(3) で確かめた無い状態のままにする。(5) `%APPDATA%` 側を戻したときは、中に `inventory.db` があることと、開発中のアプリを起動して開発のデータが出ることを確かめる。`%APPDATA%` 側が始める前に無かったときは、開発中のアプリの次の起動は空の DB を作る（片付けの不合格でない。起動の前に、その作業フォルダーに `inventory.db` が無いことを上の 2 つ目の段と同じく確かめる）。

| ID | 確かめること | 確かめ方 | 結果で変わる所 | 結果（2026-10-24、開発用の Windows） |
|---|---|---|---|---|
| M1 | MSI の出来る場所と file の名前、MSI だけが出来るか（`bundle.targets` が `"msi"` で NSIS が出来ないか。D-132 (4)） | 流れ 1 を行い、`src-tauri\target\release\bundle\` の中を見る | 流れ 1 の手順 4 | `bundle\msi\` に `在庫管理システム_{version}_x64_ja-JP.msi` が 1 つできて、`nsis\` には何もできない |
| M2 | 入れるときに管理者の確認が出るか、入る場所（全員向けか自分だけか）、ショートカットの作業フォルダー | MSI を入れ、UAC の表示と、スタートメニューと「設定 → アプリ」に出る名前と入った folder を見る。アプリを起動するショートカットのプロパティの「作業フォルダー」を見る | 流れ 2 の手順 2・3 | UAC が出る。全員向けに Program Files の下の製品名の folder へ入り、スタートメニューと「設定 → アプリ」に「在庫管理システム」が文字化けせずに 1 つ出る。ショートカットの作業フォルダーは入った folder。タスク マネージャーには「在庫管理システム」の名で出る |
| M3 | USB で写した MSI で SmartScreen の警告が出るか | 流れ 2 の手順 1・2 を、browser を通さずに写した file で行う | 流れ 2 の手順 2 | 出ない（UAC は出る） |
| M4 | 版を上げた MSI が前の版に差し替わり、データの folder と DB が残るか。upgrade code の固定が効くか | 版 A で試験用のデータを入れ、版 B（版 A と同じ migration で版の数だけ上げた）を入れて起動し、データが同じことを見る。upgrade code を固定した設定（`9a951e09-cc62-5404-be40-7dfe6250fee3`、D-132 (2)）で、製品名だけを変えて版の数を上げた MSI を入れ、「設定 → アプリ」に 1 つだけ出ることを見る（DB の版は変わらない） | 流れ 4 の手順 3、[初回の導入の前に決めること](#初回の導入の前に決めること) | 版を上げた MSI も製品名を変えた MSI も前の版を置き換え、「設定 → アプリ」は 1 つのまま、在庫照会で控えた商品の在庫の数は同じ。製品名を変えた更新の後は、古い名のスタートメニューのショートカット・デスクトップのショートカット・入った folder の uninstall のショートカットが残る（製品名を固定するので普段の更新では起きない） |
| M5 | 同じ版の MSI をもう一度入れたときの振舞い | 版 A を入れた上に、同じ版で作り直した MSI を入れる | [初回の導入の前に決めること](#初回の導入の前に決めること) | 聞かれずにそのまま置き換わり、「設定 → アプリ」は 1 つ |
| M6 | 新しい版の上に前の版の MSI を入れられるか（`allowDowngrades`） | 版 B（migration の無い組で）で、試験用のデータの代表の商品・その在庫の数・履歴を控えてからアプリを止め、版 B の上に版 A を入れる。「設定 → アプリ」で版が版 A になり、版 A を起動して控えた商品・在庫の数・履歴が同じであることを見る。両方が合ったときだけ合格 | 流れ 5 の 1 | 合格。止まらずに入り、版 A に置き換わり、控えた商品・在庫の数が同じ |
| M7 | アンインストールでデータの folder が残るか。MSI で入れた版で WebView の保存の folder が出来るか・残るか（場所は 22 §16 の「確かめた前提」と packet の P10） | 準備で退避した後の試験用のデータで、アンインストールして `%APPDATA%\com.inventory-system.desktop` を見る。版 A の最初の起動の後とアンインストールの後に、`%LOCALAPPDATA%` の中に `com.inventory-system.desktop` の folder があるかだけを見る（準備で退避した後なので、出来ていればアプリが作ったもの） | 流れ 5 の 1（前の版を入れる前の backup）、流れ 5（アンインストールを手順に入れるか）、確かめる項目の準備と片付け | アンインストールの後も、`%APPDATA%\com.inventory-system.desktop`（DB を含む）と `%LOCALAPPDATA%\com.inventory-system.desktop` は残る |
| M8 | アプリが動いたまま MSI を開いたときの振舞い | 版 A を起動したまま版 B を入れる | 流れ 4 の手順 3 | Windows の「使用中のファイル」の画面が出て、既定の「アプリケーションを終了してから再起動する」のまま OK を押すと、アプリが閉じられ、更新の後に立ち上がり直す |
| M9 | 店の PC に WebView2 が入っているか | 店の PC の「設定 → アプリ」で「Microsoft Edge WebView2 Runtime」を探す（初回の導入の前） | 流れ 2（network の無い所での導入の要否） | 確かめた（2026-11-24、店の PC に「Microsoft Edge WebView2 Runtime」がある。あわせて Smart App Control はオフ。repo 外の回答台帳 TD-877） |
