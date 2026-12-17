> **親文書**: [FUNCTION_DESIGN.md](../FUNCTION_DESIGN.md)
> **入力ドキュメント**: ARCHITECTURE.md（タスク仕様）、[ui-task-specs.md §UI-07](../architecture/ui-task-specs.md)（タスク要求）、[SCREEN_DESIGN.md §CSV取込み画面](../SCREEN_DESIGN.md)（レイアウト判断）、[32-biz-csv-import-service.md](32-biz-csv-import-service.md)（BIZ-03 型定義 + 業務ロジック SSOT）、[41-cmd-pos.md §17.5](41-cmd-pos.md)（CMD-07 シグネチャ + 入出力例）、[2026-05-13-phase-2-ui-07.md](../archive/plans/2026-05-13-phase-2-ui-07.md)（実装プラン、本書の判断根拠）

## 55. UI-07: 売上データ取込み画面

### 計数の置き場と在庫の求め直しの契約（D-118。b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D3・D4・D7）の Z004 タブの側。今の file 選択 → preview → 結果を使い、新しい画面や在庫のスキップの checkbox は作らない。旧 ADR（時点証拠）の準備表示（`get_pos_stock_readiness`）・stock_review・共有 JAN の保留・相殺の確認待ち・同一性の拒否の欠落表示・非連動化の未調整・取消の保留の表示は持たない（置き換えた）。

| 状態 | 表示・操作 | 書込みと回復 |
|---|---|---|
| preview の拒否 | BIZ の message（精算回数の無い file、レジの番号が合わない、同じ精算の別の資料、レジの日付か番号が合わない。[32](32-biz-csv-import-service.md) の新契約の表）を Alert で出す | 取り込まない。「ファイルを選び直す」へ戻す。追加の確認で外さない |
| preview ready | 集計と、知らせ（「精算 n〜m が取り込まれていません」〈1 つなら「精算 n が取り込まれていません」〉、「レジと PC の日付がずれている可能性があります」） | 知らせは取込みを止めない。同じ精算日の別の精算でも追加の確認の step は出さない（Z004） |
| 取込みの結果 | 売上の件数と合計に加え、要再確認の一覧（この取込みで求め直した商品のうち要再確認の商品。「○○は数えた日に売り買い（入出庫）がありました。棚の数を確かめて入れ直してください」、商品・範囲・理由） | 取込みは完了している。一覧から [73](73-ui-stocktake.md) の「入れ直す」へ進む（「入れ直す」は fresh な計数で、取り込み済みの精算と保存の前に入れた入出庫を含む数になる。ADR D3） |
| 取消の結果 | 取消の完了と、要再確認になった商品の一覧 | 補償や保留の step は無い |

- 要再確認は日本語の label と icon を併用し、色だけで示さない。範囲は「4〜5」の形で、長さの商品は m の形（SPEC-UNIT-D3）。
- 取込みの確定と取消は停止 ADR の 5 つの入口と同じ b1 の配布の単位で新しい経路に繋いだ（SPEC-STK-CNT-D12）。要再確認の一覧の各行は「棚卸しの画面で入れ直す」から [73](73-ui-stocktake.md) の「今の数を入れる」（`/stocktake/` の search の `product`）へ進む。取消の結果は `idle` の画面の上に出し、続けて次のファイルを選べる（`useCsvImportFlow` の `rollbackResult`。次のファイルの選択で消える）。

### 55.0 REQ-401再設計ターゲット

#### 画面構成

| 取込みトラック | 既定 | CMD | 保存先 | 用途 |
|---|---|---|---|---|
| 日報取込み | 既定 | CMD-12 `scanRegisterSd` / `commitRegisterSdBulkImport` / `importEjFiles` / `parseAndValidateDailyReportFromSd` / `parseAndValidateDailyReport` / `commitDailyReportImport` / `rollbackDailyReportImport` | `daily_report_imports`, `daily_report_*_lines`, `ej_records` | 公式日報サマリ、支払集計、部門別売上 |
| 商品別CSV取込み（Z004） | PLU運用後の別トラック | CMD-07 `parseAndValidateCsv` / `commitCsvImport` / `rollbackCsvImport` | `csv_imports`, `csv_import_errors`, `sale_records`, `inventory_movements` | 商品別売上、`pos_stock_sync`在庫増減・rollbackは実装済み。IO-02は店舗採取layout Aを受理（parser が読む従来shapeは精算回数・マシンNo. を持たず、BIZ-03 が取り込まない。32 の新契約の表の 1） |

#### 日報取込みの利用者フロー

1. 画面タイトルは「売上データ取込み」。既定タブは「日報取込み」。
2. 標準の手順はレジの SD を直接読む（D-111・D-149、UI-07-D12・D15・D16）。利用者はレジの精算の後に SD をこの PC に差し、「SD から読む」を押す（CMD-12 `scanRegisterSd`）。読取り中のボタンは「SD を読んでいます…終わるまで SD を抜かないでください」にする（UI-07-D15 (2)）。「SD から読む」（自動で見つけた SD のときだけ）は、候補を作る前に、前に取り込んだ精算の Z を SD の中で `XZ_BKUP` へ移す（BIZ-08-D11。利用者の操作は無い）。読み終えると「読み終わりました。SD はレジに戻してください（次の精算に要ります）。」を出し、移せなかったときはその下に UI-07-D15 (7) の文を出し、精算の一覧（UI-07-D15）を出す。日々の主操作は一覧の上の「まとめて取り込む」（UI-07-D17、CMD-12 `commitRegisterSdBulkImport`）で、押すと取り込める日報の束と EJ の控えが入り、項目ごとの結果が出る（「SD から読む → 一覧を見て「まとめて取り込む」→ 結果」）。行の「確認する」（CMD-12 `parseAndValidateDailyReportFromSd`）は、同日追加の確認の要る束（結果の「1 件ずつ確かめてください」）と、1 件ずつ取り込む道として残り、以下の手順 3 のプレビューへ進む。1 件ずつ取り込んだ後は、結果の「SD の一覧へ戻る」で同じ一覧の次の行へ進める（UI-07-D15 (6)）。アプリの取込みは CV17 の取込みに依らない。店は (b) の版で最初の数日の精算が普段どおり終わるのを確かめた後に CV17 の Z の取込みをやめ、それまでは今の順（CV17 の取込み → 「SD から読む」）を続ける（D-149 (7)。画面の文はこの順とも矛盾しない、UI-07-D15 (2)）。CV17 は EJ の取込み（D-121 の (A)）までは月末の EJ の取込みにも使い、(A) の後は PLU のレジへの書込みだけに使う。layout A/B の互換対応は parser の責務で、採取元や layout を選ばせない。
   - 取り込むと、読んだ 3 本の写しをアプリが PC に残す（BIZ-08-D5。利用者の操作は無い）。写しを保存できなかったときは取込みが止まり、CMD-12 が kind `internal` と固定の文（45 §45.7 の `SourceCopyFailed` の行）を返す。UI は既存の `decideRecoverTo`（`src/features/daily-report-import/hooks/useDailyReportImportFlow.ts`、`import_error` 以外は `preview`）で `recoverTo: "preview"` にし、reducer の `import_failed`（`src/features/daily-report-import/reducer.ts` の `dailyReportImportReducer`）が preview・preview token・file 名を `previousState` に保ち、error の「戻る」（`dismiss_error`、同 `dailyReportImportReducer`）で同じ preview に戻る。利用者は空き容量を直してから同じ preview の「取り込む」を押し、同じ token で commit する（CMD の cache は 45 §45.4 手順 7 で残っている）。写しの失敗（kind `internal`）のために commit の失敗の分岐（`decideRecoverTo` の `import_error` → `idle`、それ以外 → `preview`）は変えない（写しの失敗を `import_error` にしないことで preview に戻す）。reducer に足す状態（`scanning`・`sd_list`、recoverTo `sd_list`）は UI-07-D15 (5) が決める（`DailyReportErrorRecoverTo` は `src/features/daily-report-import/types.ts` の `"idle" | "preview" | "sd_list"`）。
   - SD が見つからない・2 枚以上・レジの SD でない・読めないときは、BIZ-08 §37.9 の固定の文を、「SD から読む」ボタンの直下に destructive 系テキスト + アイコンで出す（上部 Alert 帯は取込み済み / 同日追加確認などデータ安全系の状態専用のまま）。SD の読取りが失敗したとき（見つからない・2 枚以上・レジの SD でない・読めない）はいつも、同じ場所に「場所を選ぶ」（folder の選択の dialog、選んだ path を `scanRegisterSd` に渡す）を出す（`src/features/daily-report-import/DailyReportImportPage.tsx` の `scanError !== null`。UI-07-D15 (1) の「見つからなければ出す」を含む）。見つからないときだけに絞らないのは、wire に「見つからない」の構造化された区別が無く（見つからないも 2 枚以上も `import_error` と固定の文だけ。`src-tauri/src/biz/daily_report_import_service/scan.rs` の手順 1）、UI は message の文字列で分岐しない（UI-07-D15 (5) と同じ規則）ためと、2 枚以上・レジの SD でないときも場所を選べば解けるため。
   - 予備の経路「ファイルを選んで取り込む」（UI-07-D16）: native file dialog で Z001/Z002/Z005 を選び、CMD-12 `parseAndValidateDailyReport` を呼ぶ。SD が読めないとき・窓より前の過去の分・PC の `EcrDatas` の写しから取り込むときに使う（SD の上の file を選んでも、SD の入力として扱う。UI-07-D16）。ファイルは 1 つずつ選び足し・個別に外せる（UI-07-D16）。読み取り失敗、サイズ超過は toast に加え、ファイル選択ボタン直下に destructive 系テキスト + アイコンで1スロット表示する。
3. プレビューに対象日、3ファイル名、総売上/純売上、支払集計、部門別集計、部門未対応warningを表示する。
4. 同一bundle取込み済みはブロック。同じ精算を別のファイルから取込み済み（BIZ-08-D4）と、SD の束で精算回数を確かめられないもの（BIZ-08-D6。一覧では「読めません」で、通常はここまで来ない）もブロックし、BIZ の固定の文を出す。同一日別bundleは、BIZ-08-D8（37 §37.10）が確認を残すとき（この束か同じ日の取込みに精算回数が無いとき）だけ既存分を残す追加確認を出す（UI-07-D13）。精算回数のそろう束どうしは確認なしで取り込む。
5. 取込み結果に「日次売上を見る」CTAを表示し、`/reports/daily?date={reportDate}`（取込み対象日）へ遷移する。日次/月次売上画面では日報集計を公式表示し、商品別明細とは混ぜない。
6. 取消は日報取込みの論理rollbackであり、在庫数は変わらないことを結果画面に明示する。取消の入口は 2 つ: 取込みの結果の画面の「取り消す」と、結果の画面を離れた後の「日報の取込みの記録」の行の「取り消す」（§55.12 UI-07-D19）。どちらも同じ確認と取消の後の処理を使う。

#### 既存Z004 UIの扱い

単独・SDとも共有行の選択は§55.2、結果の確認は§55.5。

- `CsvImportPage` の「商品別CSV取込み（Z004）」タブが Z004 商品別CSV取込みトラック（`useCsvImportFlow` / reducer）で、既定のタブ（日報取込み）とは分ける。
- Z004トラックは、PLU登録後にZ004が商品別売上として取得できることを実機確認してから運用主導線に出す。

#### UI判断 ID

- `UI-07-D9`: 日報取込みとZ004商品別取込みを同一テーブル/同一結果として表示しない。理由は、Z001/Z002/Z005は集計日報であり商品別明細や在庫引落しを復元できないため。
- `UI-07-D10`: 日報取込みでは部門未対応をwarningとして表示し、取込み自体は可能にする。理由は、日報の正本性を優先し、部門マスタ修正を後続作業にできるようにするため。
- `UI-07-D11`: Z004取込みはPLU運用後の商品別・在庫連動トラックとして分ける。理由は、レジ変更時に日報主入力と商品別在庫連動のadapter差し替え点を分離するため。
- `UI-07-D12`（2026-10-06 改訂、D-111）: 日報取込みの標準入力元はレジの SD の原本で、アプリが直接読む。アプリは CV17 の取込みを前提にしない（`XZ` と `XZ_BKUP` の両方を読む）。取り込んだ精算の Z はアプリが「SD から読む」の中で `XZ_BKUP` へ移す（D-149、BIZ-08-D11）。店は (b) の版で最初の数日の精算を確かめた後に CV17 の Z の取込みをやめ、EJ は D-121 の (A) まで月末に CV17 で取り込む（D-149 (7)。それまでは D-111 の運用の制約のまま）。CV17 を PLU の書込みだけに使うのは (A) の後。画面の文は、確かめの間の今の順（CV17 の取込み → 「SD から読む」）とも矛盾しない形にする（UI-07-D15 (2)）。layout A/B対応はparserの互換性であり、operator向けに複数の通常手順を提示しない。旧版（2026-08-01）の「CV17取込み後のPC側`EcrDatas`に固定」は置き換えた。手でファイルを選ぶ経路は予備（UI-07-D16）。
- `UI-07-D15`（D-111）: SD の読取りの画面。(1) 「SD から読む」は日報取込みタブの最初の主操作。自動で探して見つからなければ「場所を選ぶ」を出す（owner 決定 2026-10-06: 自動で探し、見つからなければ利用者が選ぶ）。(2) 読取り中のボタンの文は「SD を読んでいます…終わるまで SD を抜かないでください」にする（読取りの中で SD に書く〈BIZ-08-D11〉ので、抜かないことを読取りの間に言う）。読み終えたら、一覧より上に「読み終わりました。SD はレジに戻してください（次の精算に要ります）。」を出す（読んだ内容はアプリが 30 分持ち、その後は読み直しが要る）。この 2 つの文は (b) の版（D-149）から一律で、店が CV17 の Z の取込みを続けている移行の間（D-149 (7)）も矛盾しない（その間も店の順は CV17 の取込み → 「SD から読む」で、読み終えた時には CV17 の取込みは済んでいる）。(b) の前の文の「いつもの取込みが済んでいれば、」は、CV17 の取込みの前に SD を戻させないための条件で、取り込んだ分の片付けをアプリが持ったので外した。(3) 一覧の行は精算ごとで、日付（中身の日付、無ければ folder の日付）・3 ファイル名・状態を出す。状態は色だけで示さず、日本語の label と icon を併用する: 「取り込めます」（行に「確認する」）、「取込み済み」、「同じ精算を取込み済み」、「ファイルがそろっていません」、「読めません」。「同じ精算を取込み済み」の行は、状態の label に並べて「精算 {n}」（候補の `settlement_no`、37 §37.9。数の書き方は §55.12 の記録の一覧の精算回数の列と同じ）を出し、その下に「取り込み直すときは、前の取込みを取り消してから読み直してください。」と「日報の取込みの記録を開く」（§55.12 の画面）を出す（UI-07-D19 の O3 と owner の決定 2026-11-03、repo 外の回答台帳 TD-592。状態の enum で出し分け、message の文字列に依らない）。この状態の候補の `settlement_no` は必ず数（37 §37.9）で、`null` なら「精算 {n}」を出さない（「記録なし」を作らない。型の上だけの場合）。ほかの状態の行には精算回数を出さない（TD-592 の目的は「前の取込み」を記録の一覧の同じ精算回数の行と結ぶことで、その状態の行だけが要る。毎日の行の見た目は変えない）。「読めません」の行は、候補の `unreadable_reason`（37 §37.9 手順 5、D-158）があれば行の下にその文をそのまま出す（文字列で分岐しない）。一覧の上の文は候補の状態の数だけで決める（`DailyReportSdCandidateStatus`、37 §37.9）: (a) `NotImported` が 1 件以上なら文を出さない（一覧の上の「まとめて取り込む」〈UI-07-D17〉か、行の「確認する」から取り込む）。(b) `NotImported` が 0 件で、`Incomplete` か `Unreadable` が 1 件以上なら「取り込める精算はありません。取り込めない精算が N 件あります（「ファイルがそろっていません」「読めません」の行）。」（N は `Incomplete` と `Unreadable` の数の和）。(c) 候補が 0 件、または全件が `Imported` か `SameSettlementImported` なら「新しい日報はありません」（日報だけの話と分かる文。Z004 と EJ は一覧の下の行が持つ。owner の決定、repo 外の回答台帳 TD-997）。(b) のときに「新しい日報はありません」を出さない（取り込めない精算を「無い」と読ませない）。読まなかった名前の file があれば件数だけを「読まなかったファイル N 件」と補足する。(4) プレビューの「ファイルを選び直す」は SD から来たときは一覧（`sd_list`）へ戻る。scan_token が切れているかを UI は確かめない（UI は 30 分の期限を持たない。期限は CMD-12 の scan cache だけが持つ、45 §45.6b 手順 2）。一覧の上には常に「SD から読む」（読み直し）を出し、期限の切れた一覧で「確認する」を押すと (5) の SD から来た parse の失敗になる。(5) 状態の追加: reducer に `scanning`（読取り中、ボタン disabled）と `sd_list`（scan と scan_token を持つ）を足し、`sd_list` → 「確認する」→ 既存の `parsing` → `preview` へ進む。SD から来たこと（一覧の scan と scan_token、「確認する」を押した行の `candidate_key`）は `parsing`・`preview`・`importing`・`result` の状態が持ち続け（手で選んだ経路の状態は持たない）、(4) の「ファイルを選び直す」の行き先、下の parse の失敗の戻り先、(6) の結果から一覧へ戻る操作はそれで決める。取込み（commit）の失敗で preview に戻るとき（写しの失敗を含む。§55.0 の利用者フロー手順 2）は、reducer の `import_failed` が作り直す preview にもそれを引き継ぐ（落とすと、「戻る」の後の「ファイルを選び直す」が一覧でなく最初の画面へ行く）。SD から来た parse の失敗は、CMD-12 `parseAndValidateDailyReportFromSd` の error の kind と message に依らず、すべて `error`（recoverTo `sd_list`、previousState に一覧）にする。決めるのは reducer の `parse_failed` で、失敗した `parsing` が SD から来たことを持つかで分ける（手で選んだ経路の parse の失敗は今どおり recoverTo `idle`）（scan_token の期限切れ〈45 §45.6b 手順 2、`import_error`・固定の文「SD を読んでから時間がたちました。もう一度 SD を読んでください。」〉、取り込めない候補〈同 手順 3、`validation`〉、BIZ-08 の parse の失敗を含む。message の文字列で分岐しない）。「戻る」（reducer の `dismiss_error`）は recoverTo `sd_list` のとき previousState の一覧へ戻す（recoverTo `preview` の分岐と並べる。それ以外は今どおり `idle`）。期限切れなら固定の文のとおり一覧の上の「SD から読む」で読み直す。importing 中の離脱防止（`useBlocker`）は今どおり。scanning 中は block しない（片付け〈BIZ-08-D11〉は CMD-12 の 1 回の呼出しの中で行い、画面を離れても呼出しは止まらず途中で切れないので、画面の移動を止めても SD を守れない。守るのは「SD を抜かない」の文、(2)）。(6) 取込みの成功の後: SD から来た取込みの結果（`result`）には「日次売上を見る」と並べて「SD の一覧へ戻る」を出し、押すと同じ scan と scan_token の一覧（`sd_list`）へ戻る（45 §45.6b 手順 4 の、同じ scan から別の候補を続けて取り込む。SD を読み直さないので、SD をレジに戻した後でも続けられる）。戻った一覧では、いま取り込んだ行（SD から来たことが持つ `candidate_key` の行）の状態を `Imported`（「取込み済み」、「確認する」なし）に替えて出し、ほかの行は scan の時の状態のまま出す（同じ精算の別の bytes の行は「確認する」の preview で BIZ-08-D4 が止める）。日報取込みタブは、取消の応答を待つ間（共有の hook `useRollbackDailyReportImport` の pending）も取込み中と同じく `useBlocker`・`enableBeforeUnload` で画面の移動を止め、「SD の一覧へ戻る」を押せなくする（取消の途中で一覧へ戻ると、取消済みの行が「取込み済み」のまま残る）。取消が失敗すれば `result` のまま押せる。一覧の上の文（(3) の (a)〜(c)）は替えた後の状態の数で決める。替えるのは UI の表示だけで、CMD-12 の scan cache の snapshot は替えない。期限は (4) と同じく CMD-12 だけが持つ。手で選んだ経路の結果には出さない。取消（`rollback_succeeded`）の後は今どおり `idle` へ戻す（取り消した行を一覧へ戻す扱いは持たない。読み直せば scan が「取り込めます」と出す）。(7) 片付けの結果（D-149）: `DailyReportSdScan.tidy_failure`（45 §45.6a、37 §37.12）が `Some` のときだけ、(2) の文の直下に、色だけに頼らない注意の表示（`role="status"` の warning 系テキスト + icon。上部の Alert 帯は使わない。片付けの失敗は取込みとデータの安全に関わらない）で、値ごとの固定の文を出す。`SdWrite`: 「取り込んだ分を SD の中で片付けられませんでした。SD の横のつまみが「LOCK」の側になっていないか確かめ、SD を差し直してから、もう一度「SD から読む」を押してください。同じ表示が続くときは、管理者に伝えてください。片付けができなくても、取込みとレジの精算には差し支えありません。」（読み直しても直らない原因〈`XZ_BKUP` が folder でない等〉もありうるので、続くときの行き先を添える。PR #228 の計画の review の closure の P3-B）。`PcCopy`: 「取り込んだ分の控えを PC に保存できなかったため、SD の中の片付けをしませんでした。PC の空き容量が足りているか確かめてから、もう一度「SD から読む」を押してください。同じ表示が続くときは、管理者に伝えてください。取込みとレジの精算には差し支えありません。」（写しの失敗の原因は空き容量のほかに権限・path の長さ・写しの名前の衝突〈29 §29.8.3 手順 2〉がありうるので、空き容量を原因と言い切らず、続くときの行き先を添える。原因は診断ログ）。`Other`: 「取り込んだ分を SD の中で片付けられませんでした。もう一度「SD から読む」を押しても同じ表示なら、管理者に伝えてください。取込みとレジの精算には差し支えありません。」移せたことと本数は出さない（D-149 (5)、owner の決定 TD-576 の J4。毎日の画面に作業の報告を足さない。本数と path は診断ログ）。`None`（移す物が無かった・全部移せた・「場所を選ぶ」で読んだ）なら何も出さない。文の分け方は wire の enum だけで決め、message の文字列で分岐しない（(5) と同じ規則）。(8) PLU の占有を照合しなかったとき（D-160 (4)、owner の決定 TD-831）: scan の response の `plu_snapshot`（45 §45.6a 手順 2a）の `kind` が `skipped_older` のときだけ、(7) と同じ表示の形で (2) の文の直下に「この SD では、レジの登録状況（PLU の書出しに使う）を読みませんでした。この SD の精算回数が、前にレジの登録状況を読んだときより小さいためです。前に使った古い SD を読んだのでなければ、管理者に伝えてください。取込みとレジの精算には差し支えありません。」を出す（古い SD とレジの精算回数の戻りはアプリから見分けられないので、両方に当たる文にする。33 §16.3 手順 4。owner の決定〈TD-831〉が決めたのは、その場で照合しなかったことと理由を知らせることで、文の最後の 2 文〈行き先の「管理者に伝えてください」と「差し支えありません」〉は D-160 の設計の lane〈PR #292〉が (7) の文の形に合わせて足した文。出所は AI で、owner の原文ではない。D-127）。 照合したとき・既に照合済みのとき（`kind` が `refreshed`・`already_current`。D-183、owner の決定 TD-1027・TD-1028）は、同じ場所に `role="status"` の 1 行（注意の icon なし）で照合した締めを出す: 照合した「レジの登録状況（PLU の書出しに使う）を、{精算日時} の精算（精算 {n}）で読みました。」、既に照合済み「レジの登録状況（PLU の書出しに使う）は、{精算日時} の精算（精算 {n}）で読んであります。」。{精算日時} は `settled_at`（Z004 のメタの日付と時刻。レジの時計）を `Date` に通さず `YYYY-MM-DD HH:mm` にし、`settled_at` が無いときは「{精算日時} の精算（精算 {n}）で」を「精算 {n} の締めで」にする。{n} は Z004 の精算回数で桁区切りなし（§55.12 と同じ書き方）。PLU 書出しの画面の「精算 {n} の締め」（67 UI-08-D11）と同じ数で、2 つの画面が同じ締めを指すと分かる。`unchanged` のときは行を出さない。読み直すと前の行は消えて今の結果の行になる（一覧へ戻っても同じ scan の行は残る）。日報の行の「精算 {n}」（日報の精算回数）とは数が違うことがある（Z004 の精算回数は日報より 1 大きい観測。project-memory）。
- `UI-07-D16`（D-111）: 予備の経路「ファイルを選んで取り込む」。1 ファイルずつ選び足せ、選んだものを個別に外せる（owner 要望 2026-10-06）。選んだファイルは「Z001・Z002・Z005 のどれか」を名前で仮に示し、3 つそろうまで「確認する」を押せない（同じ系列を 2 つ選んだら後から選んだ方を置き換えるか確かめる）。系列の最終判定は IO-07（名前と中身）で、UI の仮の表示を根拠にしない。置き場所は日報取込みタブの中の小さな補助のリンク「ファイルを選んで取り込む」（owner 決定 2026-10-06、D-111。ひとまずの置き場所で、画面のデザインを刷新するときに見直す）。選んだ file は native file dialog の path から読み、その path を CMD-12 §45.3 の `source_path` に入れて渡す（`useDailyReportImportFlow.ts` の `confirmManualFiles`）。path を持たない入力（drag & drop の `File` 等）はこの経路で受けない（SD 上の file かを確かめられないため。日報取込みタブは dialog だけを使う〈`useDailyReportImportFlow.ts` の `chooseFiles`〉）。選んだ file が自動で見つけたレジの SD の上にあれば、BIZ-08 がその file を SD の入力として扱い（37 §37.3 手順 1a）、写しを残し（BIZ-08-D5）、精算回数の無い束を止める（BIZ-08-D6）。SD の上の file を選んだ後、preview の前に SD を抜くと、その file が見つからないので BIZ の固定の文（37 §37.7 の「preview の時に見つからない」の行）で止まり、PC 上の file としては通らない（表示は既存の preview の失敗〈`import_error`〉と同じ）。PC 上の file（`EcrDatas` の写し等）は今どおりで、写しを作らない。前回選択フォルダの記憶（`inventory:daily-report-import:last-dir:v1`）はこの経路だけに使う。選択の一覧の細部（2026-10-17、SD 直読みの runtime の起票で埋めた）: (a) 「ファイルを選んで取り込む」で native file dialog（複数を選べる）を開き、選んだ file を一覧に足す。一覧は `idle` の間だけ hook が持ち、reducer の状態は増やさない（プレビューへ進む〈`parsing`〉か画面を離れると空になる）。この経路から来た preview（SD から来たことを持たない。UI-07-D15 (5)）の「ファイルを選び直す」は native file dialog を開き、1 つ以上選べば `idle` に戻して、選んだ file を空の新しい一覧に (b)〜(d)・(f) の規則で足す（前の preview の 3 つは一覧に戻さない。キャンセルなら preview のまま）。preview から直接 `parsing` へ進む分岐は持たない（`parsing` へ進むのは (e) の「確認する」だけ）。(b) 一覧の行は、仮の系列（名前に `Z001`・`Z002`・`Z005` のどれを含むか。大文字小文字を区別しない。IO-07 の source の判定と同じ手がかり）・file 名・「外す」ボタン。(c) 名前から系列を決められない file は足さず、選択のボタンの直下（既存の 1 スロットの表示）に「Z001・Z002・Z005 のどれかの名前のファイルを選んでください。」を出す。1 回の dialog で同じ系列を 2 つ以上選んだときは、その回の file をどれも足さず、同じ場所に「Z001・Z002・Z005 は 1 つずつ選んでください（同じ種類のファイルが 2 つ以上あります）。」を出す。(d) 一覧にすでにある系列の file を選ぶと、確認の dialog（`src/components/ui/alert-dialog.tsx`）を出す: title「{系列} のファイルを置き換えますか？」、description「選んであった {前の file 名} を外して、{新しい file 名} を使います。」、actions「キャンセル」/「置き換える」。キャンセルでは一覧を変えない。(e) 3 系列がそろうと「確認する」を押せ、押すと 3 つの path・bytes で §45.3 を呼ぶ（既存の `parsing` へ）。(f) 読めない file と 20MB を超える file は足さず、既存の文（「日報ファイルの選択または読み取りに失敗しました」「ファイルサイズが上限(20MB)を超えています」）を同じ場所に出す。hook は `File` を受ける入口を持たない（path を持たないので本経路の契約に合わない）。
- `UI-07-D17`（D-121。(A) の分は (A-1) の runtime〈Plan Packet `docs/plans/2026-11-20-sd-bulk-ej-runtime-a1.md`、`src/features/daily-report-import/components/SdBulkImport.tsx`〉で、控えの画面〈UI-09c〉への link と「レシートの控えを見る」は (A-2) の runtime〈Plan Packet `docs/plans/2026-11-24-ej-receipts-a2.md`〉で実装した。Z004 の行と (B) の数は (B) の runtime〈Plan Packet `docs/plans/2026-11-26-z004-sd-bulk-b.md`〉で実装した）: 締めの一括取込み。UI-07-D15 の一覧の上に主操作「まとめて取り込む」を置き、押すと CMD-12 `commitRegisterSdBulkImport`（45 §45.6c）で日報 → Z004 → EJ の順に取り込む（BIZ-08-D7）。押せるのは、日報の `NotImported` が 1 件以上、`DailyReportSdScan.ej` の `new_count`・`held_count`・`conflict_count`・`unreadable_file_count` のどれかが 1 以上（新しい控えが 0 件でも、保留・食い違い・読めない file の番号・file 名・直し方は結果でしか名指しできないので、同じボタンから結果へ進める。EJ は数えるだけで何も入らないことがある）、または (B) の後は `z004_new_count` か `z004_unreadable_count` が 1 以上のときだけで（`z004_new_count` は 32 の新契約の検査を回さずに一括の対象〈37 §37.10 手順 1 (b)〉を数えるので、押しても Z004 が全部「取り込みませんでした」になることがある。読めなかった Z004 は EJ の読めない file と同じく、押した結果で file 名と直し方を名指しする）、無ければ押せず UI-07-D15 (3) の文のまま。一覧の下に「レシートの控え（EJ）: 新しい控え N 件」を出す（0 件は「新しい控えはありません」。`DailyReportSdScan.ej` が None〈SD に EJ の file が無い。一括取込みの結果にも EJ の項目ができない、37 §37.10 手順 1 (c)〉なら、この行を出さない。読めない file・同じ番号で中身の違う記録があれば「読めない EJ のファイルが N 本あります」「同じ番号で中身の違う控えが N 件あり、取り込みません」を添え、保留があれば下の結果の保留の文を同じ出し方で添える）。(B) の後は一覧の下に、EJ の行と同じ形で「商品別の売上（Z004）: 取り込める売上 N 本」（N は `z004_new_count`。0 本は「商品別の売上（Z004）: 新しい売上はありません」）を出す（日報が取込み済みで Z004 だけが対象のときも、押せる理由が画面に出る。owner の決定、repo 外の回答台帳 TD-997）。`z004_unreadable_count` が 1 以上なら、その下に「読めない商品別の売上（Z004）のファイルが N 本あります」を出す（0 は出さない）。既存の行の「確認する」（1 件ずつの preview）は残す。取込み中は `importing` と同じく離脱を block し、ボタンを disabled にする（一括の応答と、下の手で選ぶ EJ の選択の確定〈file の読込み〉から応答までを待つ間。§55.7 の止める範囲。close の種類は `sd-bulk-import`・`ej-import`）。一括の応答が返ったら、保持中の scan の表示を応答に合わせる（UI-07-D15 (6) と同じく UI の表示だけを替え、CMD-12 の scan cache の snapshot は替えず、SD も読み直さない）: 「取り込みました」の日報の束を `Imported`（「取込み済み」）にし、EJ の項目が `ImportedEj` なら `DailyReportSdScan.ej` を結果の数にする（`new_count` は 0、`held_count`・`conflict_count` は結果の値、`unreadable_file_count` は結果の `unreadable_files` の数）。`z004_new_count` は一括の応答の `z004_new_count`（処理の後に同じ判定で数え直した残り。45 §45.6c）に置き換える（Z004 だけを全部取り込んだ直後に押せて空の結果になるのを防ぐ）。それ以外は scan の時のまま（UI-07-D15 (6) と同じ）。合わせた表示は、同じ scan の間の次の一括と、個別の preview から戻る一覧が引き継ぐ（一括を重ねても、前に入った束と控えを未取込みの表示に戻さない）。結果を出している間は一覧の行を出さず（項目ごとの結果は結果の行が持つ）、37 §37.10 で再読取りに戻るときは「SD から読む」で読み直す。それ以外で、同じ scan で「まとめて取り込む」をもう一度押せるのは、合わせた表示に上の押せる条件の残りがあるか、結果に「ここで止まりました」があるとき（確定済みの項目は飛ばされる。BIZ-08-D7。止まったときは下の文が押し直しを指すので、EJ だけが止まり scan の EJ の数が全部 0 でも押せる）。どちらでもなければ押せない。結果は項目ごとに 1 行で、日本語の label と icon を併用し色だけで示さない。(B) の Z004 の行は精算日と file 名（`RegisterSdBulkSource::Z004` の `settlement_date` と `sd_relative_path` の最後の要素で「{精算日}（{file 名}）」。同じ日の別の精算を見分ける。`settlement_date` が None の項目は file 名だけ）で名指しする: 「取り込みました」（日報は対象日・総売上・純売上、(B) の Z004 は精算日・件数・合計と 32 の新契約の知らせ。Z004 の `ImportResult.status` が `completed_partial`〈取り込まなかった行がある〉なら label を「一部を取り込みました」にし、「取り込まなかった行が N 件あります」〈N は `skipped_count`〉と、その取込みの詳細〈`/csv-import/records/$importId`、`$importId` は `csv_import_id`。[65](65-inventory-record-traceability.md) §65.3 の CSV 取込み詳細で、取り込まなかった行〈エラー行〉を出す既存の画面。`returnTo` は `/csv-import?tab=daily-report`〈DSR-18〉〉へのリンク「取り込まなかった行を見る」を添える。件数と合計だけで「取り込みました」と出すと入らなかった行が黙って消え、読み直しでは同じ hash で取込み済みになって二度と出ない）、「取り込みませんでした」（BIZ の文。scan で読めなかった Z004 は file 名と、37 §37.10 手順 3 の文〈EJ の読めない file と同じ直し方〉）、「1 件ずつ確かめてください」（同日追加の確認が要る束。その結果の行に「確認する」を置き、保持中の scan〈`scan_token` とその行の `candidate_key`〉で 1 件ずつの preview へ進む。SD を読み直さない。preview から戻る一覧は上の合わせた表示）、「ここで止まりました」（wire の `Failed { kind, message }` の message。CMD が 45 §45.7 で変えた文）、「取り込んでいません」（止まった後）。止まったときの案内は、応答の `retry`（45 §45.6c、37 §37.10 のやり直し方の値）だけで選び、message の文字列で分けない（TD-1247 (2)）。`reread` は、項目が 1 つも無い（確定の前に全体を拒んだ）なら「SD を読んだ後に、取り込む売上か商品の登録が変わったため、何も取り込んでいません。「SD から読む」でもう一度読んでください。」、項目があれば「取り込めた分は残っています。「SD から読む」でもう一度読んでください。」を結果の上に出し、「まとめて取り込む」を押せなくする（同じ読取りで押し直しても同じに拒まれる）。`press_again` は「途中で止まりました。取り込めた分は残っています。原因を直してから、もう一度「まとめて取り込む」を押してください。」を出す。やり直し方は scan の表示（`bulk_retry`。応答の `retry` を畳む）の 1 つの値で持ち、押せる・押せないと案内の両方をこの値で決める。押し直せるのは `press_again` だけで、`reread` と知らない値は押せない。`reread` は、「1 件ずつ確かめてください」の「確認する」から一覧へ戻っても、新しい読取りが成功するまで保つ（結果の応答の無い一覧では、項目がある方の文を出す）。「ここで止まりました」の行の文は原因だけで（`PreviewChanged` は CMD が `cause` だけを渡す。45 CMD-12-D2）、直し方はこの案内 1 つにする（1 件ずつの取込みの「ファイルを選び直してください」を SD の画面に出さない）。
  - (B) の選ぶ行（③、D-188、TD-1247）: scan の `z004_unresolved`（45 §45.6a。一括の対象の Z004 のうち選ぶ行のある file ごと、精算回数の昇順）を、一覧の上に file ごとの表で出す。表の見出しは「商品別の売上（Z004） {精算日}（{SD の中の相対パス}）: どの品の売上かを選んでください」（相対パスは `sd_relative_path` の全部。同じ日の別の精算〈SPEC-STK-CNT-D4〉を、別の folder にある同じ名前の file でも見分ける。結果の行も同じ名指しで、精算日が無ければ相対パスだけ）で、行と答え方は Z004 タブの選ぶ行の表（§55.2、`UnresolvedRowsTable`）と同じ。答えは file の hash ごとに画面の中だけに持ち（scan の表示の `z004_answers`）、選び直しでは command を呼ばない。残りの file の全部の選ぶ行に答えるまで「まとめて取り込む」を押せない。押すと、残りの file ごとに `{ file_hash, answers }` を送る（選ぶ行の無い file は送らない）。応答の `committed_z004_hashes` の file は、表と答えから外す（押し直しで、確定した file の答えを求めない）。読み直すと新しい scan の空の答えになり、前の読取りの答えは残らない。EJ は 1 行の項目で、結果は「控え N 件を取り込みました」（0 件は「新しい控えはありませんでした」）と、黙って過ぎないように次をその場で名指しする（owner の設計の原則、repo 外の回答台帳 TD-310）: 欠けがあれば「記録 n〜m の控えがありません」（区間ごと、6 桁の番号）。その場の操作「EJ のファイルを選んで取り込む」（UI-09c-D5 と同じ共有の hook `useImportEjFiles`〈`src/features/daily-report-import/hooks/useImportEjFiles.ts`〉と CMD-12 `importEjFiles`。native の file dialog。結果はその場に出し、欠けはその結果の値〈保存の後の全期間の欠け〉に置き換える。最後に成功した結果は、再試行が失敗しても次の成功・新しい読取り・一括のやり直しまで保ち、再試行の error は別に出す）は、EJ の結果〈一括の結果と、手で選んだ結果の `unreadable_files`〉の `gaps` か `unreadable_files` が空でないときに出す（読めない file の文が指す操作が一括の結果の中ではここにしか無いため、欠けが 0 でも出す。欠けだけが残る日〈一括が押せない〉の入口は控えの画面の UI-09c-D5 が持つ）。保留（`held_count` が 1 以上）があれば「最後の控え N 件は、レジがまだ書き足すファイルの最後のため、今回は入れていません。次に SD を読んだときにもう一度確かめます（店の操作は要りません）」（SD から読んだ file も手で選んだ file も同じ文。いつもう一度確かめるかは 37 §37.11 手順 3 (d)、伸びうるかの判定は出所に依らない）。保留の文は、欠け・読めない file・conflict（放っておくと控えが欠けたままになる知らせ）と分け、注意の色と icon を付けない補足の文として EJ の行の中に出す（`XZ` 直下の EJ には毎日最後の記録があり、締めのたびに 1 件が保留になるので、毎日の注意書きにしない）。(A-1) の Windows L3（PR #294 の L3-2）で、保留の文が毎日出て保留だけでボタンが押せると確かめた。owner の判断で (A) の中では直さず、UI の刷新で文の説明でなく見た目で分かる形にする（2026-11-21、repo 外の回答台帳 TD-858。[backlog](../backlog.md) の「L3 のまとめ回の所感をデザインの刷新の入力にする」の (f)）。それまでは本段の出し方と押せる条件のまま。読めない file（`unreadable_files`。scan で読めなかった file を含む）があれば file 名と「SD を差し直してもう一度読むか、「EJ のファイルを選んで取り込む」で PC の写しを選んでください」。conflict があれば `conflicts` の番号（先頭 100 件。`conflict_count` が 100 を超えたら「ほか N 件」）を `saved` で分けて出す: `saved` が true の番号は「前に取り込んだ控えと食い違う控えがあったため、前の控えを残しました」と、「前の控えは「レシートの控え」で見られます」と番号ごとの控えの画面へのリンク（`/reports/receipts?no=<番号>`。型つきの `Link search={{ no: record_no }}` で 6 桁の文字列のまま渡し、開いた画面が UI-09c-D3 の番号で探す流れで日に移り行を選ぶ）、false の番号は「同じ番号の控えが食い違っていたため、保存していません」（リンクを出さない。開いても控えは無い）。どちらにも「続くときは開発者に知らせてください」を添える（店が直す操作は無い）。件数が 0 の項目（保留・読めない file・conflict・欠け）は行を出さない。(B) の後は要再確認の一覧を §55 冒頭の Z004 の表と同じ形で出す。結果の下に「日次売上を見る」（最後に取り込んだ日報の対象日。日報が入らなければ日付なし）と「レシートの控えを見る」（UI-09c、`/reports/receipts`）。成功の後の invalidation は [UI_TECH_STACK](../UI_TECH_STACK.md) §2.5 の D-052 の C26（一括）と C27（手で選ぶ EJ）。読み終わりの案内（UI-07-D15 (2)、CV17 の取込みと矛盾しない文）は変えない。

### 本書のテンプレ判定（業務ロジックあり版、共通 6 項目）

UI 層関数設計書の 2 段階テンプレ（業務ロジック有無で使い分け、`memory/frontend-function-design-granularity.md`）に従い、UI-07 は**業務ロジックあり版**と判定する。

**判定根拠**:

- CMD 呼び出し: `commands.parseAndValidateCsv` / `commands.commitCsvImport` / `commands.rollbackCsvImport` / `commands.listCsvImports` の 4 件（3 useMutation + 1 useQuery）
- 入力バリデーション: ファイル拡張子 `.csv` / `.txt` + 上限 `CSV_IMPORT_FILE_SIZE_LIMIT`（bindings 生成定数、constants.rs SSOT。D-054）の事前防御（BIZ-03 / CMD-07 でも検証されるが、UI 側でも誤選択を弾く）
- 画面内部 state 駆動のフロー分岐: あり（6 variant discriminated union `CsvImportState` × 10 action の reducer、`useBlocker` の importing 中常時 block）

→ **業務ロジックあり版**（複数 CMD + reducer 駆動分岐 + 排他制御）。共通 6 項目（モジュール構成 / React State / CMD 呼び出し / 利用者操作フロー / エラー表示 / ローディング表示）+ ショートカット・lifecycle / 状態遷移図 / エラーハンドリング備考 / テスト方針の 10 章構成。

| 種別 | 該当 UI |
|---|---|
| 業務ロジックあり版 | UI-00 / UI-shortcuts / UI-07（本書）/ UI-01a/b/c / UI-02〜10 / UI-13 |
| 業務ロジックなし版 | UI-12（[52-ui-shared-layout.md](52-ui-shared-layout.md)） |

UI-00 ([53-ui-home.md](53-ui-home.md)) が「4 useQuery 並列 + 部分障害許容」の初適用例、UI-shortcuts ([54-ui-shortcuts.md](54-ui-shortcuts.md)) が「CMD 呼び出し 0 件 + state 駆動分岐」の初適用例だったのに対し、本書は「3 useMutation + reducer 駆動フロー + commit/rollback の冪等性配慮 + `useBlocker` 排他制御」の初適用例。§55.2 で reducer の遷移表を確定し、§55.8 状態遷移図でその裏側を補完する。

---

### 55.1 モジュール構成

| ファイル | 責務 |
|---|---|
| `src/routes/csv-import.tsx` | TanStack Router file route。`<CsvImportPage />` mount のみに痩せる |
| `src/features/csv-import/CsvImportPage.tsx` | 最上位レイアウト。ページタイトル「売上データ取込み」とタブ（既定 `日報取込み` / `商品別CSV取込み（Z004）`。search `tab` で初期選択、§55.11）を所有する。Z004タブでは「取り込んだ記録を見る（取り消すときはここから）」と既存 `CsvImportFlowPanel` を表示する |
| `src/features/daily-report-import/DailyReportImportPage.tsx` | 日報取込みタブ。SD から読む一覧（UI-07-D15）と予備のファイル選択（UI-07-D16。1 つずつの選択の一覧と置き換えの確認）、プレビュー、同日追加確認、取込み結果、論理取消を描画する |
| `src/features/daily-report-import/types.ts` | `DailyReportImportState`（discriminated union。状態の一覧は UI-07-D15 (5) の `scanning`・`sd_list`、SD から来たことの `sdOrigin`、recoverTo の `"sd_list"` を含む）+ `DailyReportImportAction` 等の日報画面ローカル型 |
| `src/features/daily-report-import/reducer.ts` | 日報取込み state 遷移の純関数。preview snapshot を importing/error 復帰に保持する |
| `src/features/daily-report-import/hooks/useDailyReportImportFlow.ts` | `useReducer + useMutation × 4（SD の scan・SD からの preview・手で選んだ preview・commit）+ useRollbackDailyReportImport + 取込み中だけの useBlocker` を束ねる日報取込み hook。SD は `scanRegisterSd`・`parseAndValidateDailyReportFromSd`（UI-07-D15）、予備の日報ファイル選択は `@tauri-apps/plugin-dialog.open` + `@tauri-apps/plugin-fs.readFile` で選択の一覧を持ち、dialog の path を各要素の `source_path` に入れて CMD-12 を呼ぶ（UI-07-D16）。ファイル選択ダイアログは前回選択フォルダ（localStorage key `inventory:daily-report-import:last-dir:v1`、選んだ時に選択パスから導出して保存）を `defaultPath` に渡して開く。localStorage 不可の環境では記憶のみ無効化し選択フローは継続する（issue #135 派生。CASIO PCツール保存領域の深い年/月ディレクトリを毎回辿る operator 負担の除去）。commit 成功時は D-052-C10 の SSOT helper を適用する（取消の C10 は共有の hook `useRollbackDailyReportImport`） |
| `src/features/daily-report-import/reducer.test.ts` | REQ-401 日報取込み UI state の focused unit tests |
| `src/routes/csv-import.daily-reports.tsx` | 「日報の取込みの記録」の file route（`/csv-import/daily-reports`、search `page`。schema は feature の `types.ts` から import するだけ。UI-07-D19） |
| `src/features/daily-report-import/DailyReportImportRecordsPage.tsx` | 「日報の取込みの記録」。CMD-12 `listDailyReportImports` の一覧と、行の「取り消す」（UI-07-D19） |
| `src/features/daily-report-import/hooks/useRollbackDailyReportImport.ts` | 日報の取消の mutation（成功の Toast 8 秒・D-052-C10 の再取得・失敗の Toast・取消の応答を待つ間の `useBlocker`）。結果の画面と「日報の取込みの記録」が使う（UI-07-D19） |
| `src/features/daily-report-import/components/DailyReportRollbackConfirmDialog.tsx` | 日報の取消の確認（UI-07-D14 の日報の項目）。結果の画面と「日報の取込みの記録」が使う（UI-07-D19） |
| `src/features/csv-import/CsvImportPage.tsx` 内 `CsvImportFlowPanel` | 既存Z004取込みフローの本体。`useCsvImportFlow()` の戻り値を子コンポーネントに分配し、`state.status` で 4 step UI を切替（`ParseStep` / `PreviewStep` / `ImportingStep` / `ResultStep`）+ `error` variant 重ね描き |
| `src/features/csv-import/types.ts` | `CsvImportState`（6 variant discriminated union）+ `CsvImportAction`（10 variant）+ `ErrorRecoverTo` 等の画面ローカル型。選ぶ行の答え（`RowChoice`・`RowChoices`）と、全部に答えたか（`allAnswered`）・確定の要求の回答を作る（`toRowAnswers`）純関数（SD の一括と共用）。search `tab` の値の集合 `CSV_IMPORT_TAB_VALUES` と `csvImportSearchSchema`（UI-STATE-D2、§55.11） |
| `src/features/csv-import/reducer.ts` | `csvImportReducer(state, action): CsvImportState` 純関数。10 action × 6 state の遷移表を 1 箇所に集約。テスト容易性のため副作用ゼロ |
| `src/features/csv-import/hooks/useCsvImportFlow.ts` | `useReducer + useMutation × 2 + useRollbackCsvImport + useBlocker` を束ねる中核 hook。dispatch + 副作用 trigger 関数（`selectFile` / `confirmImport` / `rollback` / `reset`）を露出 |
| `src/features/csv-import/hooks/useRollbackCsvImport.ts` | 取消の mutation（成功の Toast 8 秒・D-052-C9 の再取得・失敗の Toast）。取込みの画面と CSV取込みの詳細が使う（UI-07-D18） |
| `src/features/csv-import/components/RollbackConfirmDialog.tsx` | 取消の確認（開くたびに `previewRollbackCsvImport` を読み、読めるまで「取り消す」を押せない）。取込みの結果の画面と CSV取込みの詳細が使う（UI-07-D18） |
| `src/lib/extractFilename.ts` | 共通 FilePicker の dialog path / drop `File.name` から basename を取り出す純関数。`/` と `\` の両区切りに対応し、Windows WebView2 の絶対パス流入を両経路で防ぐ |
| `src/features/csv-import/lib/formatErrorRow.ts` | pos-tables §12aの種別ごとに日本語の理由を出す。 |
| `src/features/csv-import/components/ParseStep.tsx` | step 1/3。`FileDropzone` + `Loader2` spinner（parsing 中）+ 状態文言 |
| `src/features/csv-import/components/PreviewStep.tsx` | step 2/3。`FileInfo` / `MatchedSummary` / 選ぶ行の表 / 行エラーから進む 2 つの入口 / `ErrorSummary` と知らせ（取り込まれていない精算・日付のずれ）の表示 + 「取り込む」（全部の選ぶ行に答えるまで押せない）「ファイルを選び直す」CTA |
| `src/features/csv-import/components/UnresolvedRowsTable.tsx` | 選ぶ行の表（§55.2）。行ごとに候補の 1 品か「この行は決められない」を選ぶ。Z004 タブのプレビューと SD の一括（UI-07-D17）が使う |
| `src/features/csv-import/components/ErrorRowEntries.tsx` | 行エラーから進む 2 つの入口（§55.5 の「箱の売上と返品・交換の確認」と、復元後の割当不一致の行と復元の画面への入口）。プレビューと CSV取込みの詳細（[65](65-inventory-record-traceability.md) §65.5）が使う |
| `src/features/csv-import/components/ImportingStep.tsx` | step 3/3（commit 進行中）。`Loader2 + animate-spin` + 「取込み中…数百行で約 N 秒かかります」補助文言 + 離脱不可バナー |
| `src/features/csv-import/components/ResultStep.tsx` | 完了表示。4 サマリ（csv_import_id / total_items / total_amount / skipped_count）+ 「売上レポートを見る」（UI-09a 着手済、`navigate({ to: "/reports/daily", search: { date: settlementDate } })` 遷移、Round 1 P1 fix で settlementDate URL state 化）+ 「取り消す」（rollback。確認は `RollbackConfirmDialog`）+ 「ホームに戻る」 |
| `src/features/csv-import/components/ErrorState.tsx` | error variant の表示。CmdError kind 別メッセージ（`related_csv_import_id` が数なら取込みの詳細への link。§55.11）+ 「最初に戻る」or「プレビューに戻る」ボタン（`recoverTo` で分岐）|
| `src/features/csv-import/components/AdditionalImportConfirmDialog.tsx` | 日報取込みタブが使う（Z004 は D-118 の b1 で使わなくなった）。`AdditionalImportConfirmationRequired` 時にactive同日import全件と今回分を示す shadcn `<AlertDialog>`。Esc はcancel（Radix標準）|
| `src/features/csv-import/components/ErrorRowsTable.tsx` | `ErrorSummary.items`（最大 100 件）の表示。`formatErrorRow` の Badge variant で色分け + `normalized_jan === null` で「(不明)」表示 |
| `src/features/csv-import/components/FileDropzone.tsx` | 共通 `FilePicker`（`accept=".csv,.txt"`）を用い、native dialog と drag & drop の両経路を同じ `{ bytes, filename, size }` 契約へ統合する |
| `src/features/csv-import/components/StepIndicator.tsx` | "1/3 ファイル選択" / "2/3 プレビュー" / "3/3 結果" のステップ表示 |

**接続点**:

- `src/routes/csv-import.tsx` が `<CsvImportPage />` を mount。TanStack Router の file-based routing で `/csv-import` パスに自動マップ
- `src/config/navigation.ts` の `ui-07` entry は `to: "/csv-import"` + `status: "active"` のまま、label/title を「売上データ取込み」にする
- `src/lib/query-keys.ts` に prefix helper `csvImportLists` と `dailyReportImportLists` を置く（§55.3 参照）
- `src/lib/bindings.ts` は commit 2 で `parse_and_validate_csv` / `commit_csv_import` / `rollback_csv_import` を specta 経由で自動再生成（`list_csv_imports` は UI-00 commit `2c1ac37` で済）
- CMD-12 実装PRでは `parse_and_validate_daily_report` / `commit_daily_report_import` / `rollback_daily_report_import` / `list_daily_report_imports` も specta 経由で自動再生成する

---

### 55.2 React State

数量・金額・元JAN・行番号と候補の品名／キー／店内番号を並べ、全量が分かる1品か「この行は決められない」を選ぶ。選び直し・戻る・破棄はDBに書かない。SDではfileごとに分ける（UI-07-D17）。

UI-07 は `useReducer + discriminated union` の自力 state 機械（D-1: `feedback-recommend-with-explicit-basis.md` 適用 + Zustand 未導入 verify 済、状態数 6 の直線フロー、並行 / cancel / resume なし）+ 3 useMutation で構成。グローバル state は使わない（UI_TECH_STACK §2.6 維持）。

#### `CsvImportState` 6 variant 定義

```ts
export type CsvImportState =
  | { status: "idle" }
  | { status: "parsing"; filename: string }
  | { status: "preview"; preview: PreviewData; previewToken: string; filename: string; answers: RowChoices }
  | { status: "importing"; preview: PreviewData; previewToken: string; filename: string; answers: RowChoices }
  | { status: "result"; result: ImportResult; settlementDate: string }
  | { status: "error"; error: InvokeError; recoverTo: "idle" | "preview"; previousState: CsvImportState };

// 選ぶ行の 1 つの答え（その行の全量を付ける 1 品か「この行は決められない」）。行番号ごとに持つ
export type RowChoice = { kind: "product"; productCode: string } | { kind: "undecidable" };
export type RowChoices = Readonly<Record<number, RowChoice>>;
```

- `answers` は選ぶ行（`preview.unresolved_rows`）への答えで、画面の中だけに持つ。`parse_succeeded` で空にし、`answer_row` で答え・選び直し、`confirm_import` で `importing` へ、`import_failed(recoverTo: "preview")` で作り直す preview へ持ち越す（確定の失敗で preview に戻っても選択は消えない）。「ファイルを選び直す」（`select_file`）は preview ごと捨てるので、前の選択は残らない。答え・選び直し・戻る・破棄では command を呼ばない

- `previousState` 保持の根拠: error から preview に戻る経路で `preview` / `previewToken` / `filename` を捨てたくない。`recoverTo === "preview"` の時は reducer が `import_failed` 処理内で **preview variant を再構築して** `previousState` に詰める（importing variant をそのまま保存すると `dismiss_error` 側の型 narrow (`previousState.status === "preview"`) で受理できず idle にフォールバックしてしまう、PR #62 Codex Round 1 P2-1 起因の修正）
- `preview` (PreviewData) を `preview` / `importing` の 2 箇所に持つ根拠: `confirm_import` で `preview → importing` 遷移時に PreviewData を捨ててしまうと、`import_failed(recoverTo: "preview")` 時に preview variant を再構築できない。`importing` 中も snapshot として保持し、復帰経路の型安全を担保する
- `previewToken` を `preview` / `importing` の 2 箇所に持つ根拠: BIZ-03 の preview キャッシュは preview_token をキーに 30 分有効。`importing` 中も保持して rollback / 失敗時の再 commit を支える

#### `CsvImportAction` 10 variant 定義

```ts
export type CsvImportAction =
  | { type: "select_file"; filename: string }
  | { type: "parse_succeeded"; preview: PreviewData; previewToken: string }
  | { type: "parse_failed"; error: InvokeError }
  | { type: "answer_row"; lineNo: number; choice: RowChoice }
  | { type: "confirm_import" }
  | { type: "import_succeeded"; result: ImportResult; settlementDate: string }
  | { type: "import_failed"; error: InvokeError; recoverTo: "idle" | "preview" }
  | { type: "dismiss_error" }
  | { type: "rollback_succeeded" }
  | { type: "reset" };
```

`rollback_failed` は別 action にせず、rollback の useMutation `onError` で Sonner トースト + `state` 据え置きとする（rollback 失敗時に state を壊さない設計、`commands.listCsvImports` を再 fetch して result 表示は維持）。

#### reducer 遷移表（純関数 `csvImportReducer`）

| 現 state | action | 遷移先 | 備考 |
|---|---|---|---|
| `idle` | `select_file` | `parsing` | `parseAndValidateMutation.mutate(...)` 副作用は hook 側 |
| `parsing` | `parse_succeeded` | `preview` | preview + previewToken + filename を持ち越し、answers を空にする |
| `preview` | `answer_row` | `preview` | その行の答えを置き換える（選び直し）。command は呼ばない |
| `parsing` | `parse_failed` | `error (recoverTo: "idle")` | filename 等は破棄、idle に戻す |
| `preview` | `confirm_import` | `importing` | preview / previewToken / filename を `importing` state に snapshot として持ち越す（`import_failed(recoverTo: "preview")` 時の復帰経路で preview variant 再構築に必要） |
| `preview` | `select_file` | `parsing` | 「ファイルを選び直す」CTA からの再 parse |
| `importing` | `import_succeeded` | `result` | settlementDate は preview.fileInfo から hook 側で抽出して action に詰める |
| `importing` | `import_failed` | `error (recoverTo: action.recoverTo)` | キャッシュ期限切れ等で「最初に戻る」分岐は kind 判定で hook 側が決定。reducer は `recoverTo === "preview"` の時 importing の preview snapshot から preview variant を再構築して `previousState` に詰める。それ以外は `state` (importing variant) を `previousState` にそのまま入れる |
| `result` | `rollback_succeeded` | `idle` | result 表示を破棄して初期化（取消の結果は hook の `rollbackResult` が `idle` の画面に渡す） |
| `result` | `reset` | `idle` | 「ホームに戻る」CTA からの明示 reset |
| `error` | `dismiss_error` | `previousState` (recoverTo: "preview") or `idle` | previousState を復元 / idle に戻す |
| 任意 state | `reset` | `idle` | 例外フロー（navigation 抜け道）用、commit 5 で 1 箇所のみ呼ぶ |

invalid 遷移（例: `idle` で `parse_succeeded`）は reducer 内で現 state をそのまま返す（state-machine 厳格化は Phase 1 7-7 Vitest 着手後に network test で違反検知できるようになるまで猶予）。

#### 3 useMutation のデータ

| useMutation | 入力 | 出力 |
|---|---|---|
| `parseAndValidateMutation` | `{ fileBytes: number[]; filename: string }` | `{ previewData: PreviewData; previewToken: string }` |
| `commitMutation` | `{ previewToken: string; settlementDate: string; answers: RowAnswer[] }`（`answers` は `toRowAnswers` が選ぶ行の答えから作る。`{ line_no, product_code }` か `{ line_no, undecidable: true }` だけで、数量・金額・候補は送らない。41 §17.5） | `ImportResult` |
| `rollbackMutation`（`useRollbackCsvImport`） | `csvImportId: number` | `RollbackResult` |

`commands.*` 経由は specta 自動 camelCase 化（CMD 引数: `file_bytes` → `fileBytes`、`preview_token` → `previewToken`、`csv_import_id` → `csvImportId`）。struct field は snake_case 直接アクセス（`previewData.file_info.settlement_date` 等、[53-ui-home.md §53.2 bindings.ts subsection](53-ui-home.md) と同方針）。

#### File → Vec<u8> 変換

共通 FilePicker（D-054）から得た `bytes` を `number[]` 化（specta 経由で Rust `Vec<u8>` に直マップ）。上限は CMD-07 で再検証されるが、UI 側でも `size > CSV_IMPORT_FILE_SIZE_LIMIT`（bindings 生成定数）で早期 reject + Sonner トースト（CMD-07 経由のラウンドトリップを避ける）。

#### 派生値

| 派生値 | 計算 | 計算箇所 |
|---|---|---|
| `currentStep` | `state.status === "idle" \|\| "parsing"` → 1、`"preview"` → 2、`"importing" \|\| "result"` → 3 | `CsvImportPage.tsx` render 時直接、`useMemo` 不要 |
| `errorRowsCount` | `state.status === "preview" ? state.preview.error_summary.count : 0` | 同上 |

#### 日報取込みタブの同日追加確認契約（UI-07-D13）

日報の取込みが同じ日の追加の確認を要するとき（preview の状態が `AdditionalImportConfirmationRequired` のときだけ。BIZ-08-D8〈37 §37.10〉で、この束か同じ日の取込みに精算回数が無いとき。精算回数のそろう束どうしは `NoDuplicate` で確認を出さない）、日報取込みタブは上部warning Alertと `AdditionalImportConfirmDialog` を描画する。checkboxだけで確認を代替しない。Z004 タブは同じ精算日の別の精算でも追加の確認を出さない（ADR D4、D-118 の b1）。

- Alert title: `同じ日の取込みがあります`
- Alert description: `既存分を残したまま今回分を追加します。内容を確認してください。`
- Dialog title: `同じ日のデータを追加で取り込みますか？`
- Dialog description: `この操作は既存の取込みを置き換えません。対象日の売上に今回分を追加します。復旧用に書き出した同内容のファイルを選んでいないか確認してください。`
- actions: `キャンセル` / `追加で取り込む`
- status badge: `追加確認`

「既存分」は取込み件数と全active importをscroll可能な一覧で表示する。各行はimport ID、source filenames、金額、取込み日時を含み、総売上/純売上を示す。「今回分」も同じheading順でfilename(s)と件数/金額を示す。同日active importの一部を省略・折畳みしてはならない。

この確認は、byte違い同内容ファイルの意味的重複をoperatorが検知するための残余防御であり、自動的な同内容判定を保証しない。cancelはpreviewを維持し、承認時だけ追加の確認のフラグを true にして commit する（[45](45-cmd-daily-report-import.md)）。

#### 両タブ共通のper-import取消契約（UI-07-D14）

取消対象は現在のresult/preview snapshotにある正確なimport IDで保持し、日付だけで検索して対象を推測しない。Z004はID / 精算日 / filename / 件数 / 金額、日報はID / 対象日 / source filenames / 総売上 / 純売上を確認画面に示す。履歴一覧はimport単位の行を保ち、日付単位に畳まず `date DESC, imported_at DESC, id DESC` で並べる。

取消成功後はD-052のdaily/product/monthly/list/detail consumerをinvalidateして同日の残存aggregateを再取得する。失敗時はresultと対象IDを保持し、同じIDで再試行できる。日報の active same-date snapshot変更エラーは同じtokenで再試行せず、`同日の取込み状況が変わりました。再度プレビューしてください` を表示してファイル選択から新しいpreviewを作る。

---

### 55.3 CMD 呼び出しパターン

確定は41 §17.5、SDは45 §45.6cの行別回答を送る。対象・候補変更なら読み直し、疑いだけなら続行する。

D-4 / D-052 採用 → query key は `src/lib/query-keys.ts`、mutation ごとの invalidation 集合は `src/lib/invalidation-contract.ts` を正本とする。success handler の直書きはタイポと契約 drift を生むため禁止する。

#### 3 useMutation の queryKey 不要 / onSuccess invalidation

useMutation には queryKey を持たせない（TanStack Query v5 仕様、mutation は cache 対象外）。書込み成功時は D-052 SSOT の適用 helper を呼ぶ。

| useMutation | mutationFn | onSuccess invalidation 対象 |
|---|---|---|
| `parseAndValidateMutation` | `(args) => unwrapResult(commands.parseAndValidateCsv(args.fileBytes, args.filename))` | なし（preview はキャッシュ非対象、CMD 層内部 memory cache に保持） |
| `commitMutation` | `(args) => unwrapResult(commands.commitCsvImport(args.previewToken, args.answers))` | D-052-C8 の SSOT helperを適用 |
| `rollbackMutation`（共有の `useRollbackCsvImport`、§55.11） | `(csvImportId) => unwrapResult(commands.rollbackCsvImport(csvImportId))` | D-052-C9 の SSOT helperを適用（集合は C8 と同じでも mutation entry は分離） |

**prefix helper の根拠**: page/perPage で分かれる query を mutation 後に一括で stale 化するため、root/prefix factory を `query-keys.ts` に置く。どの prefix を C8/C9 に含めるかは D-052 SSOT が所有する（TanStack Query v5 の [prefix match](https://tanstack.com/query/v5/docs/framework/react/guides/query-invalidation)）。

#### 1 useQuery（一覧側は本 PR ではホーム画面が既購読のため新設しない）

UI-07 画面内に常設の CSV 取込み履歴一覧は置かない。常設履歴は既存の一覧/詳細経路を使い、本画面では `useQuery({ queryKey: queryKeys.csvImportLists() })` を呼ばない。

6 種対称化後も `/inventory/records` が横断検索の正本であり、UI-07 画面内には CSV 取込み履歴一覧を引き続き置かない。

#### settlementDate 抽出の責務

`settlementDate` は結果表示・rollback state のため、`state.status === "preview"` の `preview.file_info.settlement_date` から `useCsvImportFlow` 内で取り出して action に詰める。daily sales の invalidation は個別日付ではなく D-052-C8/C9 の root/prefix 契約が担う。

#### CMD エラー経路

`unwrapResult` は PR #48 の `src/lib/invoke.ts` で導入済 helper。Result 型 `{ status: "ok"; data } | { status: "error"; error }` を解いて、エラー時は `InvokeError` を throw、成功時は data を返す。useMutation の `onError` で受け取り、`dispatch({ type: "parse_failed" \| "import_failed", error })` する。

#### specta 化対象（commit 2 で実施）

| 関数 | 状態 |
|---|---|
| `parse_and_validate_csv` | **specta 化対象**（commit 2 で `#[specta::specta]` + struct/enum `specta::Type` derive 追加） |
| `commit_csv_import` | 同上 |
| `rollback_csv_import` | 同上 |
| `list_csv_imports` | 既に specta 化済（UI-00 commit `2c1ac37`） |

Phase 2 closeout で `typedInvoke` fallback / baseline 監視は撤去済み。CSV 取込みは `commands.*` + `unwrapResult` の生成 bindings 経路のみを使う。

---

### 55.4 利用者操作フロー

[ui-task-specs.md §UI-07](../architecture/ui-task-specs.md) の業務的概要は本書で重複させず、実装詳細寄りに限定する（`memory/frontend-function-design-granularity.md` 規定）。

**画面遷移時**:

1. `<CsvImportPage />` mount → `useCsvImportFlow()` で reducer 初期化（`{ status: "idle" }`）+ 3 useMutation + `useBlocker` 登録
2. `StepIndicator` "1/3 ファイル選択" + `FileDropzone` 表示

**ファイル選択 / drag&drop**:

3. 共通 FilePicker（accept=".csv,.txt"、native dialog + 任意 drop。D-054）で `{ bytes, filename, size }` 取得 → サイズ判定（`size > CSV_IMPORT_FILE_SIZE_LIMIT` なら Sonner トースト + 早期 reject）→ `number[]` 化 → `dispatch({ type: "select_file", filename })` + `parseAndValidateMutation.mutate({ fileBytes, filename })`
4. parsing 中: `ParseStep` が `Loader2 + animate-spin` + 「ファイルを解析中…」状態文言 + 5 秒目安の補助文言
5. 成功時: `dispatch({ type: "parse_succeeded", preview, previewToken })` → `preview` state へ遷移

**プレビュー確認**:

6. `StepIndicator` "2/3 プレビュー" + `PreviewStep` mount
7. `FileInfo` セクション（精算日 + 元ファイル名 + file_hash 先頭 8 文字）+ `MatchedSummary`（紐付け成功 N 件 / 合計 M 円。品に付いた行だけで、選ぶ前の行は数えない）+ 選ぶ行の表（`unresolved_rows` があるときだけ。`UnresolvedRowsTable`。見出し「どの品の売上かを選んでください」、行ごとに行番号・元JAN・数量・金額と、候補の品名・商品コード・店内コードの radio と「この行は決められない（どの品の売上にも在庫にも入れません）」）+ 行エラーから進む 2 つの入口（§55.5）+ `ErrorSummary`（「エラー詳細を見る（N件）」trigger で展開可能な `ErrorRowsTable`）+ 知らせ（`settlement_gaps`・`settlement_date_after_today`。取込みを止めない）
8. 全部の選ぶ行に答えた後に「取り込む」を押せる（`allAnswered`。選ぶ行が無い file は今までどおりすぐ押せる。Z004 は同じ日の追加の確認を出さない）。答えは選び直せ、`answer_row` で画面の中だけを変える
9. preview の拒否（精算回数の無い file・レジの番号・同じ精算の別の資料・日付か番号の食い違い）は `parse_failed` で ErrorState に BIZ の文を出し、「最初に戻る」でファイルを選び直す
10. 「ファイルを選び直す」CTA → `dispatch({ type: "select_file" })` で再 parse（旧 preview を破棄）

**取込み実行**:

11. `dispatch({ type: "confirm_import" })` → `commitMutation.mutate({ previewToken, settlementDate, answers })`（`answers` は `toRowAnswers(preview.unresolved_rows, state.answers)`）
12. importing 中: `ImportingStep` が `Loader2 + animate-spin` + 「取込み中…数百行で約 N 秒かかります」+ 離脱不可バナー
13. `useBlocker` が `state.status === "importing"` 期間 navigation を block（§55.7）
14. 成功時: `dispatch({ type: "import_succeeded", result, settlementDate })` → `result` state へ遷移 + D-052-C8 の SSOT helper 適用

**結果確認**:

15. `StepIndicator` "3/3 結果" + `ResultStep` mount
16. 4 サマリ表示（csv_import_id / total_items / total_amount / skipped_count）+ status badge（`"completed"` = 成功 / `"completed_partial"` = 部分成功）+ 数え直しが必要な商品（`recheck_targets`。商品・範囲・理由と「棚卸しの画面で入れ直す」）
17. 「売上レポートを見る」CTA → `navigate({ to: "/reports/daily", search: { date: settlementDate } })` で UI-09a 日次売上レポート画面へ遷移、settlementDate を URL state で渡して取込み済 (≠当日) のケースでも対象日のデータを直接表示（UI-09a PR Round 1 P1 fix で確立、`aria-disabled` + Tooltip + `onClick preventDefault` の disabled 状態は撤去済）
18. 「取り消す」CTA → UI-07-D18（§55.11）の共通の確認（対象import ID・summary・取消の前の読取りの名指し）→ 対象IDでrollback → 成功時は日次/商品/月次/一覧/詳細をD-052契約どおりinvalidateし、残存aggregateを再取得してからidleへ戻り、idle の画面の上に取消の結果（取り消した件数と数え直しが必要な商品）を出す
19. 「ホームに戻る」CTA → `router.navigate({ to: "/" })`、Sidebar 経由でもよい

**Error 経路**:

20. parse_failed / import_failed → `error` variant、`ErrorState` 重ね描き、`recoverTo` に従い「最初に戻る」or「プレビューに戻る」CTA（§55.5）

---

### 55.5 エラー表示

#### JAN訂正後の締めの確認

**追加要件（D-188、TD-1367、未実装）**　番号の訂正に関係する品だけ、締めの画面で該当する商品別精算の日時・回数と番号、品名を示す。例えば「この締めの後は、この番号で青だけを売りますか」を一度確認する。分からなければ後に回せる。同じ訂正で確認を終えたら毎回は聞かない。対象の締めが特定できないときに現在の時刻で補わない。

この確認と、その締めまでに実際に売れた品の確認を分ける。[32 §15](32-biz-csv-import-service.md) で決められない行を「やること」に残す案。赤・青を選べず保留した行は商品別の売上にも在庫にもまだ反映していないと示す。売上がないだけで商品別の作業は作らず、返品との相殺の疑いは下記の確認を残す。

#### 箱の売上と返品・交換の確認

元の売りと返品・交換の全明細を調べ、箱のバーコードで売上と返品が相殺され、未反映の在庫があるか確かめる。該当しなければそのまま進む。訂正手順が決まるまでは、未反映の在庫があればownerへ連絡する。preview・取込み履歴の「相殺の疑い」からここを開く。「この行は決められない」「復元後の割当不一致」も元行と別の種別で表示し、後者には品名（欠落時はキー）・番号・原因と復元画面への入口を示す。

2 つの入口（`src/features/csv-import/components/ErrorRowEntries.tsx`。preview と [65](65-inventory-record-traceability.md) §65.5 の CSV取込みの詳細が同じ component を使う）は、選ぶ行が 0 件の file でも出す。

- 相殺の疑い: preview は `ErrorSummary.possible_offset_count`（[32](32-biz-csv-import-service.md) §15.2。`items` の 100 件の枠に依らず全件から数えた件数）が 1 以上のとき、「相殺の疑いの行が N 行あります（取り込んでも、この行は売上にも在庫にも入りません）。」と、開閉のボタン「箱の売上と返品・交換の確認」を出す。開くと「同じ元JAN の箱のバーコードで、売上と返品・交換が相殺されたかもしれません。元の売りと返品・交換の明細を見て、在庫に入っていない分がないか確かめてください。」「入っていない分があれば、管理者に知らせてください（直し方はまだ決まっていません）。何もなければ、そのまま進んでかまいません。」と、入出庫履歴の返品・交換の絞り込みへの link「返品・交換の記録を見る」（`/inventory/records`、search `recordType: "return_record"`）を出す。
- 復元後の割当不一致: preview は `ErrorSummary.items` の `assignment_mismatch` の行と、`items` から外れた `unlisted_assignment_mismatches`（件数の枠を掛けない）を合わせて、「控えを戻した後に店内コードの割当が合わない行が N 行あります。この行は取り込みません。」と、行ごとに「{行番号} 行目: {error_message}」（`error_message` は行を分ける関数が作る、品名〈無ければ商品キー〉・番号・原因の文。32 §15.3 手順 4a）と、復元の画面への link「復元の画面を開く」（`/settings/backup`）を出す。表から外れた行は通常の表へ足さない（エラーの総数は今の `count` のまま、表は `items` の最大 100 件のまま）。

内訳を確認できた場合の訂正対象は在庫と商品別の売上・返品。公式日報の合計は変えない。内訳が分からない行は未解決に残す（D-188 追決定、TD-1360、未実装）。[手順は検討中](../Plans.md#製品の未決判断)。

#### CmdError kind 別表示マトリクス

`unwrapResult` が throw する `InvokeError` は `kind` プロパティを持つ。useMutation `onError` で受け取り、以下の方針で表示する。

| CmdError.kind | 表示 | recoverTo | 補足 |
|---|---|---|---|
| `import_error` | `ErrorState` フルスクリーン表示。「再度ファイルを選択してください」+ メッセージ本文（BIZ-03 由来の日本語）+「最初に戻る」ボタン。`related_csv_import_id` が数（32 の順 4 の拒否）なら Alert の中に取込みの詳細への link（§55.11） | `"idle"` | キャッシュ期限切れ（30 分超）/ プレビュー消失 / 重複ブロック / 精算の識別の拒否。preview に戻っても再利用不可、idle 強制 |
| `validation` | `ErrorState` 表示。recoverTo は元 state による（parsing → idle、importing → preview） | `"idle"` or `"preview"` | サイズ超過 / プレビュー token 不正等、CMD-07 入口で弾かれた防御チェック |
| `internal` | `ErrorState` 表示。題名「エラーが発生しました」+ 本文（`describeError`）+ recoverTo に応じた「最初に戻る」/「プレビューに戻る」ボタン。recoverTo は元 state による（parsing → idle、importing → preview） | `"idle"` or `"preview"` | DB ロック競合等。取込み（commit）の失敗ならプレビューに戻り、同じプレビューから取込みをやり直せる |
| `not_found` ほか上記以外の kind | `internal` と同じ `ErrorState` 表示（題名「エラーが発生しました」） | `"idle"` or `"preview"` | 解析・取込みでは通常発生しないが、発生しても `ErrorState` に出す |

取消（rollback）の失敗は上の表に依らず、kind を問わず `ErrorState` を出さない。Sonner トースト「取り消しに失敗しました。もう一度お試しください」を出し、state は `result` のまま変えない（§55.2 の `rollback_failed` の注記、§55.9「rollback 失敗の UX」）。

`recoverTo` の決定: 取込み（commit）の失敗は hook（`decideRecoverTo`）が kind から決め、`import_error` なら `"idle"`、それ以外は `"preview"`。解析（parse）の失敗は reducer の `parse_failed` が kind を問わず常に `"idle"` にする。

**enum 契約化（D-061）**: `CmdErrorKind` は bindings 由来の generated union であり、`src/lib/invoke.ts` の `CMD_ERROR_KIND` はその 12 値に対する exhaustive 検査付き定数 map である。移行前は `export_error` と restore 3 値の計 4 値が定数 map に欠落していたが、現在は全 12 値を収録する。上記マトリクスの値・表示・recoverTo 分岐は不変。

#### `ErrorState.tsx` の描画ロジック

shadcn `<Alert variant="destructive">` でアイコン + タイトル + 本文 + ボタン。タイトルは kind 別固定文言（「プレビューが利用できません」/「入力に問題があります」/「エラーが発生しました」）、本文は `describeError(error)` 経由（UI-ERR-D1、describe-error-adoption packet A18 是正）。`import_error` / `validation` は §6.4 の素通し semantics により表示文言は従来と不変、recoverTo 分岐も不変。

#### `ErrorRowsTable.tsx` の描画ロジック

`PreviewStep` 内で展開可能な `<Accordion>`（shadcn）で表示、初期は折りたたみ。trigger は件数のみの表示にせず明示的な操作文言とする — 閉時「エラー詳細を見る（N件）」/ 開時「エラー詳細を閉じる（N件）」で切り替え、展開 chevron は文言隣接に置き、行全体 click と keyboard focus を維持する（2026-08-03 owner Windows native L3 P3 起源: 件数のみの trigger + 右端 chevron は非 IT operator が展開可能な操作部と認識できない）。`ErrorSummary.items` は最大 100 件（BIZ-03 制限）、超過時は「他 N 件は CSV ログ参照」と末尾に表示。各行は `<TableRow>` で表示し、pos-tables §12aの種別名と `<Badge>` variant で色分けする。

| error_type | Badge variant | ラベル | 表示時の特記 |
|---|---|---|---|
| `unmatched_product` | `secondary`（青系）| 「未登録 JAN」 | 商品マスタへの新規追加で次回取込み時に紐付け |
| `invalid_format` | `destructive`（赤系）| 「フォーマット異常」 | normalized_jan が null になる可能性あり → 「(不明)」表示 |
| `invalid_jan` | `outline`（橙系）| 「JAN 不正」 | normalized_jan は元の値を表示 |
| `invalid_number` | `outline`（橙系）| 「数値不正」 | raw_quantity / raw_amount を `<code>` で表示 |
| `possible_offset` | `outline` | 「相殺の疑い」 | 箱の売上と返品・交換の確認（上の入口） |
| `undecidable` | `outline` | 「この行は決められない」 | 元行は履歴に残る |
| `assignment_mismatch` | `outline` | 「復元後の割当不一致」 | 品名（無ければ商品キー）・番号・原因は `error_message`。復元の画面への入口は上の入口 |

`normalized_jan === null` のセルは「(不明)」と表示する（`formatErrorRow` で吸収）。

#### retry 戦略

useMutation の retry は TanStack Query v5 default で 3 回。本 PR では `retry: 0` に明示設定（CSV 取込みは状態 mutation のため自動 retry すると preview cache の整合性が崩れる可能性、明示再実行に限定）。

#### Exit 条件（本パターン再検討トリガー）

- 1 取込み当たりの error_rows が >500 件に膨れたら、`PreviewStep` の `<Accordion>` から専用画面 `/csv-import/errors/:previewToken` への分離を検討（表は 100 件までだが、表から外れた割当の不一致の行〈`unlisted_assignment_mismatches`〉は件数の枠を掛けずに入口と一緒に出すので、file の行の上限〈10,000 行〉まで出うる）
- `import_error` の発生率が利用者デモで 10% 超なら、preview キャッシュ TTL を 30 分から 60 分に伸ばす BIZ-03 側の調整を検討

---

### 55.6 ローディング表示

#### Spinner 戦略（step 単位）

各 useMutation の `isPending === true` 中、対応 step の UI を spinner + 状態文言で覆う。

| Step | Spinner | 状態文言 | 補助文言 |
|---|---|---|---|
| `ParseStep`（parsing 中） | `<Loader2 className="size-8 animate-spin">` | 「ファイルを解析中…」 | 「数百行で約 1-3 秒かかります」 |
| `ImportingStep`（importing 中） | 同上 | 「取込み中…」 | 「数百行で約 1-3 秒、数千行で約 5-10 秒かかります」+ 「他の画面に移れません」離脱不可バナー |
| `ResultStep`（rollback 進行中） | inline `<Loader2 className="size-4 animate-spin">` を「取り消す」ボタン内に表示 | ボタンラベル「取り消し中…」 | なし（result 画面は維持） |

**根拠（陳腐演出を採らない理由）**:

- 「点三つ 1 秒ずつ」演出は state-fake で実装すると IPC 完了タイミングと乖離する。`Loader2 + animate-spin` は CSS アニメで完結し、状態文言が IPC 完了を SSOT として可視化する
- Importing 時のみ補助文言「数百行で約 N 秒…」を入れる理由: parsing は 1-3 秒に収束する想定だが、commit は SQLite TX 内で在庫変動 + price_history + sale_records の 3 テーブルに insert + update が走るため、行数依存で 5-10 秒に伸びる。利用者の「固まったか」不安を予防する

#### lucide-react `<Loader2>` 採用

`Loader2` は shadcn/ui で標準的に推奨されるスピナー（lucide-react）。CSS `animate-spin` で 360° 回転、Tailwind `size-8` / `size-4` で大小切替。`<Spinner>` 自作は不要（shadcn 推奨に従う）。

#### Skeleton は使わない

UI-00 ([53-ui-home.md §53.6](53-ui-home.md)) のような Skeleton は本画面では不要。Skeleton は「何を表示するか型は確定しているがデータ未到着」のときに使う UI で、CSV 取込みは「ユーザー操作起点でデータが流れる」フローのため spinner + 状態文言が適切。

#### 初回画面表示時

idle state では特に loading 表示なし。`FileDropzone` が常時 mount され、ファイル選択 / drag&drop を待つ。

---

### 55.7 ショートカット / lifecycle

#### UI-07 固有のショートカット

**なし**。`AdditionalImportConfirmDialog` の Esc キーは Radix `<AlertDialog>` 標準（cancel として動作）。グローバル Ctrl+/ は [54-ui-shortcuts.md](54-ui-shortcuts.md) で実装済、本画面でも `RootLayout` 層からの dispatch でダイアログが開く。

各画面 PR で固有のキー組合せが必要になった場合は `src/features/shortcuts/data.ts` の `SHORTCUTS` 配列に `category: "screen"` で追記（[54-ui-shortcuts.md §54.1 拡張点](54-ui-shortcuts.md)）。UI-07 はファイル選択 + ボタンクリックで完結するため shortcut 追加なし。

#### `useBlocker` による importing 中の常時 block

TanStack Router の `useBlocker` を `useCsvImportFlow`（Z004 タブ）と `useDailyReportImportFlow`（日報取込みタブ。`src/features/daily-report-import/hooks/useDailyReportImportFlow.ts`）の中で同じ形で登録し、それぞれの `state.status === "importing"` 期間中の navigation を block する。日報取込みタブは一括の応答を待つ間（`bulk_importing`）と、手で選ぶ EJ の選択の確定（file の読込み）から応答までを待つ間も同じ hook の同じ条件に含める（UI-07-D17）。手で選ぶ EJ の待ちは共有の hook `useImportEjFiles`（`src/features/daily-report-import/hooks/useImportEjFiles.ts`。UI-09c-D5 の控えの画面も使う）が自分でも `useBlocker` と close の `ej-import` で止め、日報の flow はその待ちを今どおり自分の条件とタブの切替えの止めに含める。本節が持つ進行中の処理のガードの hook（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D1 の `useBlocker` の直接使用の例外）は、この 2 つと `useImportEjFiles` と、取消の応答を待つ間の `useRollbackCsvImport`（下の UI-07-D18）と `useRollbackDailyReportImport`（§55.12 UI-07-D19。日報の取消の止めは結果の画面と「日報の取込みの記録」に共通）。

**設計判断 — 確認ダイアログ無しの常時 block**:

- importing 中に確認ダイアログを出すと、利用者が「はい」を押した場合に commit IPC が完了する前に画面が unmount され、`commitMutation.onSuccess` の invalidation / settlementDate state 反映 / Sonner success トーストが page unmount 後に走る → state が宙に浮く
- 解: 常時 block + 画面上に状態バナー「取込み完了まで他画面に移れません」を ImportingStep 内で表示。利用者は画面外操作（Sidebar クリック / ブラウザバック）が無視されるが、画面内の操作は IPC 完了を待つだけなので体感的な詰まり感はない（数秒〜10 秒程度）
- 止める範囲: route の移動（`useBlocker`）と、リロード等の page の離脱（`enableBeforeUnload`。ブラウザ標準の「変更を保存していない可能性…」確認）と、native の window の close（×・Alt+F4。[UI_TECH_STACK](../UI_TECH_STACK.md) UI-USW-D5）。Tauri の native の close は webview の `beforeunload` を経ないので、本節のガードの hook は `useBlocker` と同じ条件を `useWindowCloseGuard` にも渡す（種類は Z004 の取込み `z004-import`・取消 `z004-rollback`、日報の取込み `daily-report-import`・取消 `daily-report-rollback`、一括の取込み `sd-bulk-import`・手で選ぶ EJ の取込み `ej-import`）。一括は日報ごとの TX で確定するので、下の「半端な状態は残らない」は当たらず、閉じた後は読み直して押せれば押し直す（文言は UI-USW-D5）。close の確認の窓は「待つ」を既定にし、「閉じる」も選べる（応答が返らないときに閉じられない窓にしない。取込みと取消は単一の transaction なので、「閉じる」で閉じた時点が commit の前なら取込み・取消は無かったことになり、後なら済んでいて、半端な状態は残らない。どちらになったかは閉じた後の画面からは分からないので、窓の文が確かめる所を名指し、記録に無ければもう一度取り込むこと・取消済みでなければもう一度取り消すことを言う。文言は UI-USW-D5）。取込み・取消の途中の × に確認の窓を出せるよう、取込みの確定と取消の command は main thread の外で動かす（UI-USW-D5 の 8、[41](41-cmd-pos.md) §17.2、[45](45-cmd-daily-report-import.md) §45.4）。タブの切替えは router の遷移でないので、下の UI-07-D18 と解除の行のとおり `TabsTrigger` の disabled で止める。本節の止めは全てこの範囲

#### 取消の応答を待つ間の block（UI-07-D18）

Z004 の取消（§55.11）の応答を待つ間も、importing と同じ範囲（上の「止める範囲」）で止める。止めは取消の mutation の共有の hook `useRollbackCsvImport` の中の 1 か所に置き（`useBlocker({ shouldBlockFn: () => mutation.isPending, enableBeforeUnload: () => mutation.isPending })`）、取込みの結果の画面と CSV取込みの詳細（[65](65-inventory-record-traceability.md) §65.5a）の両方に効く。理由: 離れた後に取消が失敗すると、知らせが別の画面の Toast だけになり、同じ画面で再試行できない（D-127「問題は起きたその画面で名指し」）。

タブの切替えは router の遷移でなく `useBlocker` が効かない（`TabsContent` は選ばれていないタブの中身を unmount するので、Z004 の flow ごと消える）。Z004 タブの取込み中（`importing`）と取消の応答を待つ間は、2 つの `TabsTrigger` を disabled にする（flow の `isImporting`・`isRollingBack` を panel から `CsvImportPage` へ上げる。flow の置き場は変えない）。取込み中も止める理由: 取込みの確定の command を main thread の外に置くと、取込み中にタブを切り替えて flow が unmount された後の × は、close の止めが集合から外れているので、command の途中で確認なく閉じる（UI-USW-D5 の 8）。止めたときに文は出さない（取消の応答は短く、取消の button の「取り消し中…」と spinner で待っていることが分かる。取込み中は「取込み完了まで他画面に移れません」が出ている）。確認の読取り（preview）の間は止めない（読取りだけで何も書かない）。

#### `useBlocker` の解除タイミング

- `importing` → `result` 遷移時、自動解除
- `importing` → `error` 遷移時、自動解除（error 後の navigation は許可）
- 取消の応答の後（成功・失敗とも）に解く。成功は Toast と D-052 C9 の再取得の後、失敗は失敗の Toast の後（mutation の pending は `onSuccess` / `onError` の後に外れる）。失敗なら元の画面のまま同じ取込みID で再試行できる（§55.9）。本行は Z004 タブの `useRollbackCsvImport`。日報の取消の応答を待つ間の止めは UI-07-D15 (6)・UI-07-D19 で、共有の hook `useRollbackDailyReportImport` の pending の 1 か所で止め、同じく成功の Toast と再取得の後・失敗の Toast の後に解く（結果の画面と「日報の取込みの記録」〈§55.12〉の両方に効く）。日報取込みタブの止め（取込み中〈`importing`〉、一括の応答を待つ間、手で選ぶ EJ の選択の確定から応答までを待つ間〈UI-07-D17〉、取消の応答を待つ間。hook の `isBlocking` で、2 つの `useBlocker`〈flow と共有の取消の hook の pending〉の条件の和）はタブの切替えも止め、上の Z004 の取消と同じく 2 つの `TabsTrigger` を disabled にする（`isBlocking` を `DailyReportImportPage` から `CsvImportPage` へ上げる。flow の置き場は変えない）。止めないと日報の flow が unmount され、取消が失敗した後に戻ると `idle` になって同じ取込みID で再試行できない
- 取消の応答を待っていない `result` と、`error` / `idle` / `parsing` / `preview` の各 state では block しない

#### page unmount 後の state 喪失問題

`useCsvImportFlow` の reducer state は `<CsvImportPage />` unmount で破棄される。`result` state 中に Sidebar 経由で他画面に遷移するとサマリは消える（再訪時は idle に戻る）。これは仕様（一過性の作業画面）として受容。長期 visibility が必要な場合は `commands.listCsvImports` 経由で履歴一覧画面（Phase 3 以降）に振る。

---

### 55.8 状態遷移図

```mermaid
stateDiagram-v2
    [*] --> idle
    idle --> parsing: select_file
    parsing --> preview: parse_succeeded
    parsing --> error_idle: parse_failed (recoverTo=idle)
    preview --> importing: confirm_import
    preview --> preview: answer_row (選ぶ行の答え)
    preview --> parsing: select_file (再選択)
    importing --> result: import_succeeded
    importing --> error_preview: import_failed (recoverTo=preview)
    importing --> error_idle: import_failed (kind=import_error, recoverTo=idle)
    result --> idle: rollback_succeeded
    result --> idle: reset
    error_idle --> idle: dismiss_error
    error_preview --> preview: dismiss_error
    note right of idle
        reset は任意のstateから idle へ戻す
        error_idle / error_preview は error variant の復帰先別表示
    end note
```

ASCII 版（mermaid 非対応環境用）:

```
[idle] --select_file--> [parsing]
[parsing] --parse_succeeded--> [preview]
[parsing] --parse_failed--> [error(recoverTo=idle)]
[preview] --confirm_import--> [importing]
[preview] --answer_row--> [preview]
[preview] --select_file--> [parsing]
[importing] --import_succeeded--> [result]
[importing] --import_failed(generic)--> [error(recoverTo=preview)]
[importing] --import_failed(import_error)--> [error(recoverTo=idle)]
[result] --rollback_succeeded--> [idle]
[result] --reset--> [idle]
[error(recoverTo=idle)] --dismiss_error--> [idle]
[error(recoverTo=preview)] --dismiss_error--> [preview]
[任意のstate] --reset--> [idle]
```

遷移の実装と検証は `src/features/csv-import/reducer.ts` / `reducer.test.ts` を参照する。図のerror復帰先の分岐は実装上の別variantではない。`reset` の任意state受付と、それ以外のinvalid actionでstateを維持する規則を区別する。

---

### 55.9 エラーハンドリング備考

#### `CMD_ERROR_KIND` 型安全分岐

`src/lib/invoke.ts` の `CMD_ERROR_KIND` const は generated `CmdErrorKind` の全 12 値を収録し、`IMPORT_ERROR: "import_error"` を含む。`useCsvImportFlow` 内で kind 別の `recoverTo` 決定を以下の形で書く:

```ts
function decideRecoverTo(error: InvokeError): ErrorRecoverTo {
  if (error.cmdError.kind === CMD_ERROR_KIND.IMPORT_ERROR) return "idle";
  return "preview";
}
```

`decideRecoverTo` は取込み（commit）の `onError` だけが使う（`ErrorRecoverTo` は `"idle" | "preview"`）。解析の失敗は reducer の `parse_failed` が常に `idle` へ戻すため、呼出し元の state を引数に取らない。

直書き `if (error.kind === "import_error")` を禁止する根拠: タイポによる分岐漏れを防ぐ。bindings 由来の `CmdErrorKind` と exhaustive 検査付き `CMD_ERROR_KIND` で TypeScript が静的検査する。

#### preview キャッシュ期限切れの UX

BIZ-03 §15.9 で preview キャッシュは 30 分有効。30 分超過後の commit は `BizError::ImportError("プレビューの有効期限が切れました（30 分）。再度ファイルを選択してください")` → CMD-07 で `CmdError { kind: CmdErrorKind::ImportError, message: "..." }` に変換 → UI で `recoverTo: "idle"` → 「最初に戻る」CTA で idle に戻る。

#### rollback 失敗の UX

`rollbackMutation.onError` で Sonner トースト「取り消しに失敗しました。もう一度お試しください」+ state は `result` 据え置き。対象import IDを変えずに再試行できる。日報の「日報の取込みの記録」（§55.12）の行の取消も同じ文で、失敗しても行と取込みID はそのままで、同じ行から再試行できる（UI-07-D19）。data-corruption は BIZ-03 §15.5 / BIZ-08 §37.5 のTXで保護されているため、UI側で日付検索から別IDを推測しない。

#### `internal` kind の表示

DB ロック競合等の `internal` も、解析・取込みの失敗では他の kind と同じく `ErrorState` を出し、`recoverTo` に従って戻す（§55.5 の表）。取込みの失敗ならプレビューに戻り、利用者は同じプレビューから取込みをやり直せる。トーストだけを出して state を変えないのは取消（rollback）の失敗だけ（上の「rollback 失敗の UX」）。取込みの失敗で state を `importing` のまま残すと、§55.7 の `useBlocker` が画面の移動を止めたまま利用者が抜け出せないため、トーストだけで済ませない。

---

### 55.10 テスト方針

#### 本 PR（Phase 1 7-7 の前）では unit test を置かなかった（当時の記録）

`src/features/csv-import/reducer.ts` は副作用ゼロの純関数。9 action × 6 state = 54 組合せのテスト（13 個の valid 遷移 + 41 個の invalid 遷移網羅）は 7-7 着手後の最優先 retroactive 追加対象とした。今は `src/features/csv-import/reducer.test.ts` ほかの test がある（[53-ui-home.md §53.9 非目的](53-ui-home.md) と同方針）。

#### 実機と実データでの確かめ

実物の Z004（layout A）は 2026-07-06 の店の採取で得た（[実機確認リスト](../plu-export-and-real-csv-verification.md) の CSV-03・CSV-04・CSV-11）。実 Z004 の取込み、販売で在庫が減り返品で戻ること、日次 / 月次売上への反映は、owner の Windows L3（PR #81、2026-08-18。同 CSV-05・CSV-09・CSV-10）で確かめた。b1（2026-10-23）の後の取込みの経路は合成の Z004 だけで L3 しており、実 Z004 での通しは未確認。自動 test は合成 fixture を使い、実データを repo に入れない。

#### 非目的

| やらないこと | 理由 |
|---|---|
| E2E テスト（Playwright 等） | Phase 1 7-7 で Vitest + RTL を先行整備、E2E 範囲は [UI_TECH_STACK §7.2](../UI_TECH_STACK.md) で Phase 2 完了時に再判定（8-9） |
| 視覚回帰テスト（Chromatic / Playwright スクショ） | 現方針見送り（UI_TECH_STACK §7.2）、デザインシステム厳格運用で代替 |
| IPC channel ストリーミングテスト | 本 PR で IPC channel 不採用（§2 確定 2、commit 単一 TX で 200ms/500 行）、再検討トリガは UI_TECH_STACK §7.2 に明記 |
| `parseAndValidateMutation` の cancel 機能 | parsing は 1-3 秒で完結するため cancel 不要。再検討トリガは「parse 平均 2 秒超実測」で UI_TECH_STACK §7.2 に追記 |
| `commitMutation` の cancel 機能 | commit は単一 SQLite TX のため abort 不可能（BIZ-03 設計）。利用者には rollback 経路を提供 |

---

### 55.11 取消の確認と、取り込んだ記録への導線（UI-07-D18）

取込確定後に返品を入力したときは65 §65.5の取込み詳細から「箱の売上と返品・交換の確認」へ進む。

取消の入口は 2 つ: 取込みの結果の画面の「取り消す」（§55.4 の手順 18）と、CSV取込みの詳細の「この取込みを取り消す」（[65](65-inventory-record-traceability.md) §65.5a）。どちらも同じ確認の部品を使い、確認の中身と取消の後の処理を 2 つに分けない。

- 確認（destructive の確認 dialog。DSR-07・DSR-20）: 開いたときに CMD-07 `previewRollbackCsvImport`（[41](41-cmd-pos.md)、[32](32-biz-csv-import-service.md) §15.6b）を読み、次を出す。
  - 対象: 取込みID・精算日・「精算 {n}」・ファイル名・件数・金額（UI-07-D14 の Z004 の項目に精算回数を足した）。
  - 「この取込みだけを取り消します。同じ日の他の取込みは残ります。この取込みの売上と在庫の変動を取り消し、在庫を記録から求め直します。」
  - 要再確認: `recheck_targets` があれば「取り消した後、次の商品は数え直しが必要です（今すでに必要な商品を含みます）」と商品・範囲・理由の一覧（§55 冒頭の Z004 の表の要再確認と同じ部品。日本語の label と icon を併用し、色だけで示さない。`recheck_targets` は取り消した後に要再確認である商品の全部で、取り消す前から要再確認の商品も入るので、取り消したことが原因だとは言わない。この一覧は確認の中なので、入れ直しへ進む操作は置かず、部品は「操作」列と入れ直しの文を出さない形で使う）。無ければ「取り消しても、数え直しが必要になる商品はありません」。
  - 取り込み直し: 「正しい版のファイルがあれば、取り消した後に「商品別CSV取込み（Z004）」で取り込み直してください（精算 {n}）。取り込み直した結果に、数え直しが必要な商品が出ることがあります。」（取り込み直した取込みは、それより前に保存した計数の判定の n の算出に入らない。その精算 k は k ≤ 判定の n なら数に入り、日付で判定されるのは取り込み直した精算が判定の n だった場合だけで、そのとき精算日が計数の日なら要再確認になる。ADR D3・D7。どの商品かは取り込み直す file で決まるので、取込みの結果の要再確認の一覧で名指す）
  - 完了した棚卸し: `affected_stocktakes` があれば、各棚卸しについて「完了した棚卸し（{完了の日付}）の評価額は変わりません。棚卸しの記録の詳細の「差異」「ロス原価」と「完了の後に入った記録による差」が変わることがあります。」（ADR D6 の非遡及。記録の詳細の明細の差異とロス原価は完了の時点のカーソルで切った今 active な精算から〈b1 の版の [35](35-biz-stocktake-service.md) §20.6a の手順 3〉、参考の差は完了の後の比較の範囲の記録から求め直すので、取消でどちらも変わりうる。名指すのは記録の詳細の画面の列の見出し「差異」「ロス原価」と、参考の差の節の名「完了の後に入った記録による差」〈節の aria-label と同じ文字で、見出しはこれに「（参考。評価額は変わりません）」が続く。b1 の `c667d52c` の `src/features/inventory-records/StocktakeRecordDetailPage.tsx` の 189・192・265・267 行〉。`affected_stocktakes` は比較の範囲の判定による候補で、どの数が実際に変わるかは見ないので言い切らない）。無ければ出さない。
  - 読取りの間は「取り消した後のようすを確かめています…」と spinner を出し、「取り消す」を押せない。読取りに失敗したら dialog の中に「取り消した後のようすを読み込めませんでした。閉じてから、もう一度開いてください」を出し、「取り消す」を押せない（何が起きるかを示せないまま取り消させない）。取消済み（kind `validation`）なら、その文（BIZ の message）を出して「取り消す」を押せない。
  - 読取りは dialog を開くたびに行い、cache を使い回さない（query key は `queryKeys.inventoryRecords` の下。取消の再取得〈D-052 C9〉は `inventoryRecords.root()` を含むので、取消の後に残らない）。
- 取消の実行と後: 今の取消の mutation（成功の Toast・D-052 C9 の再取得・失敗の Toast と同じ ID での再試行、§55.9）を 1 つの hook にし、取込みの画面と CSV取込みの詳細の両方がそれを使う。取消の応答を待つ間は、同じ hook が route の移動とリロード等の page の離脱と native の window の close を止め（§55.7 の「止める範囲」）、Z004 タブではタブの切替えも止める（§55.7 の「取消の応答を待つ間の block」）。取消が失敗すれば止めを解き、元の画面のまま同じ取込みID で再試行できる。結果の画面は今の「取消の結果」（§55 冒頭の表）を出す。CSV取込みの詳細は 65 §65.5a。
- 取り込んだ記録への導線: Z004 タブの上に「取り込んだ記録を見る（取り消すときはここから）」を置き、入出庫履歴を種別「CSV取込み」で開く（`/inventory/records?recordType=csv_import`）。取込みの結果の画面を離れた後に誤った版に気づいたときの入口（AGENTS.md の「使い手に押しつけない」）。
- 順 4 の拒否からの導線: [32](32-biz-csv-import-service.md) の冒頭の D-118 の節の表の順 4 の拒否（同じ精算と思われる別の資料が既に取り込まれている。preview と確定の取り直しの両方）は、文が名指す取込みID を error の構造でも持つ（`CmdError.related_csv_import_id`。kind は今の `import_error` のまま。ほかの拒否と error には無い）。取込みの画面の error の表示（§55.5 の `ErrorState` の Alert）は、それが数のときだけ「取込みID {id} の記録を見る（取り消すときはここから）」の link を置き、CSV取込みの詳細（`/csv-import/records/{id}`、`returnTo` は `/csv-import?tab=z004`）を開く。誤った版に気づくのはこの拒否のときが多く、その画面から取消の入口へ進める（AGENTS.md の「使い手に押しつけない」）。
- Z004 タブを直接開く search: `/csv-import` は `tab`（`daily-report` | `z004`）を受け、`z004` なら Z004 タブを開く。欠落・ほかの値は今の既定（日報取込み）。取消の結果の「商品別CSV取込み（Z004）を開く」が使う。タブを切り替えても URL は書き換えない（`tab` は開く時の初期選択だけを決める。同じ画面を開いたまま戻る・進むで search が変わっても、選んでいるタブは変えない）。値の集合は `src/features/csv-import/types.ts` が readonly tuple と Zod schema で持ち、route はその schema を import し、タブの値と導線の search も同じ tuple から導く（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-STATE-D2）。
- 理由: 取り消す前に何が起きるか（取り消した後に要再確認である商品、取り込み直しの要否と番号、完了した棚卸しの評価額と、記録の詳細の差異・ロス原価・参考の差への効き方）を名指し、取り消した後にその場で直せる（AGENTS.md の「使い手に押しつけない」）。2 つの入口で同じ確認にするのは、同じ操作の確認の中身を入口で変えないため（04-backbone の「同じ操作は同じ顔と挙動」）。棄却: 取り込み直したときに数え直しが要る見込みの商品を、取り消した版の行から先に並べる案（取り込み直す正しい版の行で決まるので、先の一覧は外れうる。取り込み直した結果の一覧が正）。

---

### 55.12 日報の取込みの記録と、結果の画面を離れた後の取消（UI-07-D19）

`UI-07-D19`: 日報を取り込んだ後に誤りに気づいたとき、取込みの結果の画面を離れた後でも、その取込みを取り消して正しい束を取り込み直せるようにする（導入の前の関門 12 の前提 A。owner の決定 2026-11-02、repo 外の回答台帳 TD-578 の O3。lane の [Plan Packet](../plans/2026-11-03-daily-report-import-rollback-entry.md)）。日報の取込みは在庫を動かさず入出庫の記録でないので、入出庫履歴（[65](65-inventory-record-traceability.md)）には入れず、売上データ取込みの家族の画面に置く。

決め方: owner の答え（2026-11-03、repo 外の回答台帳 TD-587）: O1〜O5 とも a。O1〜O5 の推奨は起草役（AI）の推奨で、O5 の前提（誤りに気づくのは取り込んで間もない時が多い）は店の事実を確かめていない推測。一覧の精算回数の列は owner の決定（2026-11-03、repo 外の回答台帳 TD-590。出所は lane の計画の review round 1 の P3〈AI の review〉）。

- 入口（O1）: 日報取込みタブの上に「取り込んだ日報の記録を見る（取り消すときはここから）」を置き、「日報の取込みの記録」を開く（Z004 タブの「取り込んだ記録を見る（取り消すときはここから）」と同じ形。§55.11）。タブの state（idle・error・preview・result 等）に依らず出す。BIZ-08-D4 の拒否（[37](37-biz-daily-report-import-service.md) §37.3 手順 8、「前の取込みを取り消してから読み直してください」）は同じタブの preview・error に出るので、拒否の出た画面からこの導線で前の取込みを取り消しに行ける。D4 の error に取込みID を構造で持たせない（同じタブの上に導線があり、wire を変えずに済む。UI は message の文字列で分岐しない、UI-07-D15 (5)）。Sidebar に項目を足さない。棄却: 日次売上の公式の節にも導線を置く（誤りに気づく場面に近いが、レポートの画面に破壊的な操作の入口を足し、要件の外）、日報取込みタブの中に一覧を直接置く（取込みの途中の state と同じ所に一覧を持ち、混ざる）。
- 画面: route `/csv-import/daily-reports`（`/csv-import` の layout route の下）。題「日報の取込みの記録」。題の下に「誤って取り込んだ日報の取込みを取り消せます。取り消しても在庫数は変わりません。取り込み直すときは、売上データ取込みの日報取込みで読み直してください。」。戻る導線は「売上データ取込みへ戻る」（`/csv-import`。既定のタブが日報取込み）。`returnTo` は持たない（入口が 1 つ）。
- 一覧: CMD-12 `listDailyReportImports`（[45](45-cmd-daily-report-import.md) §45.6）を import 単位の行で、対象日・取込み日時・ID の降順（BIZ-08 §37.6、UI-07-D14 の履歴一覧の並び）。列は 対象日・精算回数・取込みID・ファイル名（全部）・総売上・純売上・取込み日時・状態。表の上には、1 ページ以内でも件数と現在位置（`PaginationSummary`）を出す（DSR-22・catalog ⑩・04 原則 6）。精算回数は `settlement_no`（37 §37.6）の数をそのまま（桁区切りなし、先頭の 0 を付けない。Z004 の確認の「精算 {n}」と同じ数）で出し、`null`（D-111 より前の取込み・精算回数の読めない手で選んだ束）は「記録なし」と出す（空の欄や 0 にしない）。精算回数の列を置く理由: 同じ日に取り込んだままの取込みが 2 つ以上ある日（D-071、UI-07-D13）に、BIZ-08-D4 の「前の取込み」（同じ対象日・同じ精算回数）を行から見分け、別の精算を取り消さないため（TD-590。棄却: 列を置かずファイル名の末尾で見分けさせる〈ファイル名は束ごとに 3 つあり、精算回数の位置を使い手が読み解くことになる〉）。状態は日本語の label と icon を併用し、色だけで示さない（`取込み済み`／`取消済み`）。取り消した取込みも出す（O4。取り消せたことを同じ画面で確かめられ、取り消した後も行が消えないので、ページの中の位置がずれず別の行を押し違えない。棄却: 取り込んだままの取込みだけを出す〈CMD-12 の status filter の公開か BIZ の固定の条件が要り、取り消した後に行が消えて位置がずれる〉）。
- 探し方（O5）: 新しい順のページ送りだけ（1 ページ 20 件、`src/components/patterns/Pagination.tsx`）。search は `page`（1 以上の整数。欠落・不正は 1）だけで、値の検証の schema は feature の `src/features/daily-report-import/types.ts` が持ち route は import する（[UI_TECH_STACK](../UI_TECH_STACK.md) UI-STATE-D2）。CMD の `date_from`・`date_to` は渡さない（`null`）。query key は `queryKeys.dailyReportImports(page, perPage)`。広げる条件: 1 ページ目に目当ての日が無いという所感が出たとき（対象日の絞込みを足す）。
- 行の取消（O2）: 状態が `completed` の行だけに「取り消す」を出し（同じ名前の button が行の数だけ並ぶので、accessible name で行を名指す: 「取込みID {id}（{対象日}）を取り消す」。対象日は対象日の列と同じ書き方。応答を待つ間は「…を取り消し中…」。結果の画面の button は名指さない）、押すと結果の画面と同じ確認（destructive の確認 dialog、DSR-20）を開く。確認の項目と文は UI-07-D14 の日報の項目（取込みID・対象日・ファイル名・総売上・純売上）と結果の画面の今の文（title「日報取込みを取り消しますか？」、「この取込みだけを取り消します。同じ日の他の取込みは残ります。取消しても在庫数は変わりません。」、actions「キャンセル」/「取り消す」）で、部品は 1 つ（`DailyReportRollbackConfirmDialog`）。取消の対象は行の取込みID そのもので、日付から ID を推し量らない（UI-07-D14）。棄却: 行から取込みの記録の詳細の画面へ進んで取り消す（Z004 の 65 §65.5a の形。日報には詳細の画面が無く、確認の dialog が UI-07-D14 の項目を全部示すので、詳細の画面は同じ情報の 2 つ目の置き場になる。65 §65.8.1 の「行内に取消/訂正ボタンは置かず」は入出庫履歴の hub の規則で、日報はその hub に入らない）。
- 取消の実行と後: 取消の mutation は 1 つの hook（`useRollbackDailyReportImport`）にし、結果の画面と「日報の取込みの記録」が使う: 成功の Toast「日報取込みを取り消しました」（8 秒）、D-052 C10 の再取得（`invalidationContract.dailyReportImport()`。一覧・日次売上・月次売上の key を含むので集合は変えない）、失敗の Toast「取り消しに失敗しました。もう一度お試しください」（§55.9。行と取込みID はそのままで、同じ行から再試行できる）。成功の後は再取得で行が `取消済み` に替わり「取り消す」が消える。結果の画面は成功の後に今どおり `idle` へ戻す（flow が hook の `onSuccess` で dispatch する）。取消の応答を待つ間は、同じ hook が route の移動とリロード等の page の離脱と native の window の close を止め（§55.7 の「止める範囲」）、「日報の取込みの記録」ではどの行の「取り消す」も押せない（押した行は「取り消し中…」と spinner）。古い一覧から取消済みの取込みを押しても、BIZ の冪等の成功（37 §37.5 手順 3）で別の取込みは変わらない。
- 読込みの状態: 読込み中は隣の一覧の画面（入出庫履歴）と同じ Skeleton（catalog ⑥）で、囲みを `role="status"` にし、画面外（`sr-only`）の文「日報の取込みの記録を読み込んでいます…」で支援技術に読込み中を伝える。0 件と範囲外のページは `EmptyState`（catalog ⑥）。「日報の取込みの記録はまだありません。」は `total_count === 0` のときだけ出す。`total_count` が 1 以上で、開いたページの行が 0（search の `page` が最後のページを越えた）のときは、「このページには記録がありません。」と 1 ページ目への導線「1 ページ目を開く」（search `page` を 1 に）を出し、記録が無いと読ませない。失敗は Alert（失敗を空の一覧に見せない）に CMD の message（`describeError`。例: 37 §37.6 の「既存日報のファイル情報を読み取れません」）と「再試行」を出す（再試行で直らない失敗でも、原因の文がその画面で読める）。
- SD の一覧の「同じ精算を取込み済み」の行（O3・TD-592）: UI-07-D15 (3) のとおり、状態の label に並べて「精算 {n}」、行の下に「取り込み直すときは、前の取込みを取り消してから読み直してください。」と「日報の取込みの記録を開く」を出す。「精算 {n}」は記録の一覧の精算回数の列と同じ数なので、使い手は同じ対象日で同じ精算回数の行を「前の取込み」として選べる（owner の決定 2026-11-03、repo 外の回答台帳 TD-592。出所は lane の計画の review の closure 775 の P3〈AI の review〉。精算回数の列〈TD-590〉だけでは D4 の場面の画面の情報と結び付かなかった）。この行は BIZ-08-D4 と同じ状況（同じ対象日・同じ精算回数で bytes の違う束）で、直し方をその場で名指す（AGENTS.md の「使い手に押しつけない」）。棄却: 変えない（タブの上の導線だけ。行が直し方を名指さず、全件がこの状態なら一覧の上は「新しい日報はありません」になる）。
- 理由: 誤りに気づいたときに、取り込んだ同じ画面の家族から取り消して正しい束を取り込み直せる（D-127）。結果の画面と同じ確認・同じ取消の後の処理にするのは、同じ操作の確認の中身を入口で変えないため（04-backbone の「同じ操作は同じ顔と挙動」。Z004 の UI-07-D18 と同じ形）。
- 受入: 56 UI-09a-D13 の「修正・再取込み後の表示」は、この画面からの取消と取り込み直しで確かめる（[受入の手順書](../daily-monthly-acceptance-runbook.md) の手順 5 の 1〜4 で確かめる）。

---

### 更新履歴

| 日付 | PR | 内容 |
|---|---|---|
| 2026-05-13 | 8-2 UI-07（本 PR commit 1） | 新規作成。実装プラン [2026-05-13-phase-2-ui-07.md](../archive/plans/2026-05-13-phase-2-ui-07.md) §5 関数設計書骨子 + §2 確定済の前提 8 項目を関数設計書形式（業務ロジックあり版テンプレ、3 useMutation + reducer 駆動 + `useBlocker` 排他制御パターンの初適用）で転記。CMD 呼び出しは BIZ-03 / CMD-07 設計書（[32-biz-csv-import-service.md](32-biz-csv-import-service.md) / [41-cmd-pos.md §17.5](41-cmd-pos.md)）と整合 |
| 2026-08-03 | PR #58（gated Amendment 2） | §55.5 ErrorRowsTable の accordion trigger を明示的操作文言（閉「エラー詳細を見る（N件）」/ 開「エラー詳細を閉じる（N件）」）+ 文言隣接 chevron へ改訂。owner Windows native L3 P3 起源（件数のみ trigger は展開可能な操作部と認識できない） |
| 2026-08-16 | PR #79 | SPEC-SDI-D5/D7: 両タブ共通の同日追加Alert/Dialog、全active summary、state/flag、per-import取消と再取得契約を正本化。 |
| 2026-09-24 | ㉘ runtime ①（本 PR） | §55.0 に現行buildの停止の節（SPEC-STOP-D4、Z004 タブの案内の見出し・本文の正本、「取り込む」の無効化）を追加 |
| 2026-09-28 | small-fixes-batch（plan 側で先に訂正） | DOC-2: §55.5 の kind 別表示マトリクスの `internal` / `not_found` の行と recoverTo の決定の文、§55.9 の `decideRecoverTo` の例と `internal` の節を、実装・§55.2 の reducer 遷移表・§55.4 手順 20・§55.8 に合わせる。取消の失敗のトーストは表の外の文に分ける |
| 2026-10-17 | sd-direct-read-runtime（起票、D-111） | UI-07-D16 の選択の一覧の細部（一覧の持ち方、仮の系列、系列の決まらない file と同じ系列の重複の文、置き換えの確認の dialog の文言、`selectFiles` を外す）を埋めた。 |
| 2026-10-17 | sd-bulk-import-design（design、D-121） | UI-07-D17（締めの一括取込みの画面）を proposed で足した。UI-07-D12〜D16 は変えていない。Plan Review round 2 の是正で、EJ の保留の文を出所に依らない文にし、conflict の文を保存済みの有無で分け（無ければリンクを出さない）、scan で読めなかった file も名指しする形にした。Plan Review round 3 の是正で、Z004 の部分成功の表示、保留・食い違い・読めない file だけでもボタンから結果へ進めること、保留の文と出し方を書いた。Final Review の是正で、Z004 の行を精算日（無ければ file 名）で名指しし、scan で読めなかった Z004 の文と、`DailyReportSdScan.ej` が None のときに EJ の行を出さないことを書いた。あわせて、読めなかった Z004 の数（`z004_unreadable_count`）をボタンの条件と一覧の文に入れた。 |
| 2026-10-23 | sd-direct-read-runtime（Plan Review round 1、D-111） | UI-07-D15 (5) に、SD から来たことを `parsing`・`preview`・`importing` が持ち続けること、`import_failed` が preview を作り直すときに引き継ぐこと、`parse_failed` の recoverTo `sd_list` を reducer が状態で決めること、`dismiss_error` の recoverTo `sd_list` の戻り先を足した。 |
| 2026-10-23 | sd-direct-read-runtime（Plan Review round 2、D-111） | UI-07-D16 (a) に、手で選んだ経路の preview の「ファイルを選び直す」の行き先（dialog を開き、選べば `idle` の空の新しい一覧に足す。キャンセルなら preview のまま）と、preview から直接 `parsing` へ進む分岐を持たないことを足した。 Codex 側の是正で、UI-07-D15 (6)（SD から来た取込みの結果から同じ scan の一覧へ戻り、取り込んだ行を「取込み済み」に替えて出す）を足し、(5) の SD から来たことを持つ状態に `result` と選んだ行の `candidate_key` を足した。 |
| 2026-10-23 | stocktake-count-runtime-b1（D-118 の b1） | 冒頭の D-118 の節を現行に。§55.0 の停止の節を外し、Z004 タブの同じ日の追加の確認・state・useMutation・手順を知らせと要再確認の一覧と取消の結果に置き換えた（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)） |
| 2026-10-24 | sd-direct-read-runtime（実装、PR #172） | §55.0 の利用者フロー手順 2・UI-07-D16・§55.1 の Page・`types.ts`・hook の行の未実装の注記・「今の」の注記・lane の注記を実装の記述に直した。 |
| 2026-10-25 | z004-rollback-entry（PR #197） | §55.11（UI-07-D18）を現行に。§55.1 の module の表に共通の確認と取消の mutation の hook、§55.3 の `rollbackMutation` を共有の hook に、§55.4 の手順 18 を共通の確認に、§55.5 の `import_error` の行に順 4 の拒否の link を足した（[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-26 | sd-direct-read-runtime（Final Review の是正、PR #172） | UI-07-D15 (6) に、日報取込みタブが取消の応答を待つ間も画面の移動を止めることを足し、§55.7 の解除の行が Z004 タブの hook の記述であることを添えた。 |
| 2026-10-27 | z004-rollback-entry（PR #197、Gated Amendment 2） | §55.7 に取消の応答を待つ間の block（共有の hook の `useBlocker` と、Z004 タブの `TabsTrigger` の disabled）を足し、解除の行を、取消の応答の後に解くことと、止めない state の書き分けに直した。§55.11 の「取消の実行と後」に同じ止めを足した（Final Review の差し戻し。[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-27 | z004-rollback-entry（PR #197、Gated Amendment 4） | §55.7 の止める範囲を UI_TECH_STACK UI-USW-D4 に合わせた（route の移動とリロード等の page の離脱。native の window の close は保証しない）。「Tauri webview は beforeunload を尊重する」と、取消の止めを window の close まで止めると書いた文（§55.7・§55.11）を直した。§55.7 が名指す進行中の処理のガードの hook に `useDailyReportImportFlow` を足した（Final Review の差し戻し。[Plan Packet](../plans/2026-10-23-z004-rollback-entry.md)） |
| 2026-10-29 | sd-direct-read-runtime（main との同期、PR #172） | §55.7 の解除の行の注記を、PR #197 の取消の解除の行（Z004 タブの `useRollbackCsvImport`）に移し、日報取込みタブの取消の止め（UI-07-D15 (6)）が同じ時点で解くことを添えた。 |
| 2026-10-29 | sd-direct-read-runtime（Final の closure の是正、PR #172） | §55.7 の解除の行の日報取込みタブの注記に、取込み中と取消の応答を待つ間はタブの切替えも止める（2 つの `TabsTrigger` を disabled にする）ことを足した。 |
| 2026-11-02 | xz-bkup-move（起票、D-149） | §55.0 の利用者フロー手順 2 に (b) の後の読取りの段、UI-07-D15 (2) に読取り中と読み終えた文の替え方、(5) の scanning を block しない理由、(7) 片付けの失敗の文を proposed で足した。 |
| 2026-11-02 | xz-bkup-move（Plan Review round 1 の是正、D-149） | §55.0 手順 2 の段と UI-07-D15 (2) に、runtime の commit が旧い文を置き換えることを書いた。(7) の `PcCopy` の文を、空き容量を原因と言い切らず、続くときは管理者へ、の形に直した。 |
| 2026-11-02 | xz-bkup-move（実装、D-149） | §55.0 手順 2 の旧い文と (b) の段を 1 つの本文に置き換え、UI-07-D12 と UI-07-D15 (2) の旧い文を (b) の文と理由で置き換えた（打消しを並べて残さない）。(7) の proposed の注記を外し、`SdWrite` の文に「同じ表示が続くときは、管理者に伝えてください。」を足した。 |
| 2026-11-03 | daily-report-import-rollback-entry（起票、関門 12 の前提 A） | §55.12（UI-07-D19、proposed・未実装）: 日報取込みタブの上の導線、「日報の取込みの記録」の画面、行の取消、共有の確認と取消の hook、SD の一覧の「同じ精算を取込み済み」の行の案内を足した（owner の答え〈2026-11-03、repo 外の回答台帳 TD-587〉: O1〜O5 とも a）。§55.0 の手順 6、UI-07-D15 (3)、§55.1 の module の表、§55.7 の進行中の処理のガードの hook と解除の行、§55.9 の rollback 失敗の UX をそれに合わせた（[Plan Packet](../plans/2026-11-03-daily-report-import-rollback-entry.md)）。 |
| 2026-11-03 | daily-report-import-rollback-entry（計画の review round 1 の是正） | §55.12 の一覧に精算回数の列と `null` の表示「記録なし」を足した（owner の決定 TD-590）。読込みの状態を、空の文は `total_count === 0` のときだけ、ページが範囲を越えたときは 1 ページ目への導線、失敗の Alert に CMD の message に直した。 |
| 2026-11-03 | daily-report-import-rollback-entry（計画の review の closure round 2 の是正） | UI-07-D15 (3) と §55.12 の O3 に、SD の一覧の「同じ精算を取込み済み」の行の「精算 {n}」（`null` とほかの状態の行には出さない）を足した（owner の決定 TD-592。出所は closure 775 の P3〈AI の review〉）。 |
| 2026-11-04 | daily-report-import-rollback-entry（実装、PR #235） | §55.12（UI-07-D19）・§55.0 の手順 6・UI-07-D15 (3)・§55.1 の module の表・§55.7・§55.9 の proposed・未実装の注記を外して実装の記述にした。§55.1 の `useDailyReportImportFlow.ts` の行を `useMutation × 4` と共有の取消の hook に、UI-07-D15 (6) と §55.7 の取消の止めの置き場を共有の hook に直した。 |
| 2026-11-11 | xz-bkup-move（Final Review の是正、PR #228） | UI-07-D15 (5) の scanning を block しない理由から、片付けを入れる前の言い方（「離脱しても副作用が無い」「(b) の lane の後も同じ」）を外した。 |
| 2026-11-11 | daily-report-import-rollback-entry（Final Review round 1 の是正、PR #235） | §55.12 の一覧に上の件数と現在位置（`PaginationSummary`、DSR-22）、行の「取り消す」の行を名指す accessible name、読込み中の Skeleton（`role="status"` と画面外の読込み中の文を保つ）と 0 件・範囲外のページの `EmptyState`（catalog ⑥）を足した。§55.7 の日報取込みタブの `isBlocking` を「2 つの `useBlocker` の条件の和」に直した。 |
| 2026-11-13 | daily-report-import-rollback-entry（受入の手順書の書き足し、PR #235） | §55.12（UI-07-D19）の受入の項の括弧を、済んだ書き足しの義務から、受入の手順書の手順 5 の 1〜4 を引く形に置き換えた。 |
| 2026-11-14 | window-close-guard（plan-first、PR #250） | §55.7 の止める範囲に native の window の close（UI_TECH_STACK UI-USW-D5）を足し、ガードの hook が `useBlocker` と同じ条件を `useWindowCloseGuard` に渡すことと close の確認の窓の形を書いた。§55.11 の「取消の実行と後」の括弧を同じに直した。未実装の注は実装の PR で外す（D-153、owner の決定 TD-689。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-14 | window-close-guard（計画の review round 1 の是正、PR #250） | §55.7 の止める範囲の「閉じて失うのは結果の通知だけ」を、「閉じる」で閉じた時点が commit の前か後かで分けて書き直し（窓の文は、記録に無ければもう一度取り込むこと・取消済みでなければもう一度取り消すことも言う）、取込みの確定と取消の command を main thread の外で動かすこと（UI-USW-D5 の 8）を足した。UI-07-D18 の段落に、Z004 タブは取込み中もタブを切り替えられないことを足した。未実装の注は実装の PR で外す |
| 2026-11-14 | window-close-guard（main の取込みの後、PR #250） | §55.12（UI-07-D19）の「取消の実行と後」の括弧「native の window の close は保証しない」を、§55.11 と同じ形（止める範囲に native の close を含め、未実装の注）に直した |
| 2026-11-15 | window-close-guard（実装、PR #250） | §55.7・§55.11・§55.12 の「未実装」の注を外した。ガードの hook 4 つが `useBlocker` と同じ条件を `useWindowCloseGuard` に渡し、Z004 タブは取込み中もタブを切り替えられない（`CsvImportPage` へ上げる値は `isImporting \|\| isRollingBack`）（UI_TECH_STACK UI-USW-D5、D-153。[Plan Packet](../plans/2026-11-13-window-close-guard.md)） |
| 2026-11-19 | 仕様の見直しの POS の取込みの群（docs、AI の調べ 2026-11-19、TD-774・814） | Z004 トラックの行（従来shapeは BIZ-03 が拒む）、利用者フロー手順 5・既存 Z004 UI の扱いを今の実装に合わせ、§55.10 の 2026-05 の手動シナリオと検証データ戦略を実データでの確かめ（PR #81。b1〈2026-10-23〉の後の取込みの経路は合成の Z004 だけで L3 しており、実 Z004 での通しは未確認）に置き換え、「2026-08-01 evidence sync」の注記（本文と重なり、従来shapeの受理が表の行と食い違う）を消した |
| 2026-11-20 | sd-bulk-ej-runtime-a1（実装、PR #294） | UI-07-D17 の (A) の分を実装し、proposed の注記を外した（Z004 の行と控えの画面への link は (B)・(A-2) の未実装の印を残した）。「EJ のファイルを選んで取り込む」を `gaps` か `unreadable_files` が空でないときに出す形にし、一括と手で選ぶ EJ の応答を待つ間を §55.7 の止める範囲・close の種類・タブの切替えの止めに入れた。§55.0 手順 2 の日々の主操作を一括取込みの操作列にし、行の「確認する」を同日追加の確認の要る束・1 件ずつ取り込む道として残した。手順 4 と UI-07-D13 の同日追加の確認を BIZ-08-D8 の判定への参照にし、UI-07-D15 (3)(a) に「まとめて取り込む」を足した。 |
| 2026-11-25 | ej-receipts-a2（実装、PR #305） | UI-07-D17 の控えの画面への link（「レシートの控えを見る」と、`saved` が true の食い違いの番号ごとの「前の控えは「レシートの控え」で見られます」）を実装して (A-2) の未実装の印を外した。欠けだけが残る日の入口を UI-09c-D5 への参照にし、成功の後の invalidation を UI_TECH_STACK §2.5 の C26・C27 への参照に置き換えた。§55.7 の進行中の処理のガードの hook に、手で選ぶ EJ の共有の hook `useImportEjFiles` を足した（[Plan Packet](../plans/2026-11-24-ej-receipts-a2.md)）。 |
| 2026-12-02 | z004-sd-bulk-b（実装、PR #310） | UI-07-D17 の Z004 の行と (B) の数を実装し、未実装の印を外した。押せる条件の `z004_new_count` の注を一括の対象の数に直し、一括の応答で合わせる表示に `z004_new_count` を足した。Final round 1 の是正で、一覧の下の Z004 の行と UI-07-D15 (3)(c) の「新しい日報はありません」（TD-997）、「取り込まなかった行を見る」の `returnTo`（DSR-18）を足した（[Plan Packet](../plans/2026-11-26-z004-sd-bulk-b.md)）。 |
| 2026-12-03 | plu-snapshot-settlement-no（実装、PR #328） | UI-07-D15 (8) を `plu_snapshot` の `kind` で読む形にし、照合した・既に照合済みのときの照合した締めの 1 行を足した（D-183、[Plan Packet](../plans/2026-12-03-plu-snapshot-settlement-no.md)）。 |
| 2026-12-17 | instore-code-sales（③の実装、[Plan Packet](../plans/2026-12-16-instore-code-sales.md)） | §55.2〜§55.4 に選ぶ行の答え（`answers`・`answer_row`）と確定の回答を足し、手順 7 から警告の件数を外し、手順 8 を全部の選ぶ行に答えた後に取り込める形にした。§55.5 に 2 つの入口を出す元（相殺の疑いの全件の数と、表から外れた割当の不一致の行）と文を書き、Exit 条件の「100 件上限なのであり得ない」を外した（計画の review の closure round 5 の P3-2）。UI-07-D17 に SD の一括の選ぶ行と、やり直し方の値で選ぶ案内を書いた（TD-1247）。文の最後の形は L3 で owner が見て決める。 |
