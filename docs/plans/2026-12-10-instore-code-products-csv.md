# 関門21 ① 商品・CSV・移行と復元後の発番

## Workflow State

- Risk: R4
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R4

商品・CSV・追加移行は R3。控えから稼働 DB を入れ替え、復元前の予約を引き継ぎ、新しい番号を発行できる時点を変えるため、①全体には R4 を適用する（DEV_WORKFLOW の Risk Tiers、71 §71.7）。TD-1256（2026-12-10）の今回の範囲は計画の草稿まで。

## Goal

Goal Invariant:

### 最小完了条件

店員が単独品・色違い・元JANのない品をフォームと商品CSVから登録できる。先に登録した品の履歴と紙の番号を保ち、控えを戻した後も、回復した予約が指す品にだけその番号を使える。

### 失敗定義

再送や戻し直しで在庫・割当が増える、昔の紙が別品を指すのにその危険を知らせず発番する、または未準備のCSVから一部だけ確定する。

### 非目的

PLUの出力・印刷・商品一覧の絞込みは②、売上・返品・棚卸しの解決と整合性診断の完成は③、実機での結合・初期投入は④。D-122 の別名登録は別件。

## Scope

実装時の範囲。出所は[設計計画の Scope](2026-12-08-instore-code-design.md#scope)内の「正本へ入れる契約」「設計を固定した後の変更先」「移行・wire・後続の実装順」と[backlog の①・各項目の生成義務](../backlog.md#instore-code-d188)。Rust の相対パスは `src-tauri/src/` 基準。

- 移行は `db/migration.rs` の v20（`schema_v20::SETTLED_AT`）の次に v21 を追加。旧版は `db/schema_v1.rs::get_initial_schema` と `migrate_up_to` から作る。旧版の定義を新仕様にすると試験の出発点が失われる。22 §30 の追加列・予約・再送・行エラー表の再構築と検査を同じトランザクションで完了する。
- 商品は `biz/product_service.rs` の generate_custom_code、create_product、update_product_tracking_plu_rows、update_product、shared_jan_conflict、import_code_shape_errors、preview_import、commit_import。番号検査は `biz/jan_code.rs::validate`。検索・旧発番・共有群は `db/product_repo.rs` の search_products、increment_next_seq、find_by_jan_code、list_shared_jan_conflicts。単独のキー照会と複数候補を区別し、後者を使う返品・Z004の既存呼出しを保つ。CSVの列の有無は `io/product_csv_importer.rs::parse_product_csv` で読む。
- 指紋の計算は `biz/inventory_service/common.rs::compute_fingerprint` をBIZで共用する。既存の本番呼出しは receiving、returns、manual_sale、disposal、transfer の5箇所（基準 293f11ed、`rg -n 'compute_fingerprint\(' src-tauri/src/biz` の定義・テストを除外）。これらの要求のハッシュを保ち、商品では確認したキー・復元指定を含む要求全体を識別する。
- 復元は `mnt/backup.rs::inspect_backup` の読取り専用検査、`mnt/restore.rs::restore_backup_with_ops` の回収・接続交換・再オープン・失敗時復帰、`biz/plu_export_service.rs` の refresh_plu_register_snapshot_from_sd → import_plu_register_snapshot の全枠照合で一続きにする。①は同一の割当検査を両回復経路に接続し、②・③が有効・欠落・不一致を判別できるようにする。
- `cmd/product_cmd.rs`・`cmd/settings_cmd.rs` と `cmd/mod.rs` の JanInUse 分岐を下表に合わせる。商品画面は `src/features/products/` の ProductFormPage（createMutation.onError）、ProductForm、SharedJanCustomCodeDialog、product-form-request、ProductImportPage、useProductImportFlow（toggleOverwrite）、ProductImportPreview と reducer。復元は BackupRestorePage → HomePage の成功案内／未登録一覧 → 商品登録 → 残り一覧と、restore-success-notification・既存 route の受渡し。旧部門欄によるボタン制御・旧共有確認時の一律非連動化を取り除く。
- `src/lib/invalidation-contract.ts` の C23 は保存結果の既存キーでも再取得。C26 と `query-keys.ts` の stockMovements.list・priceRevision.history の消費側、直リンク再訪を照合し、SD取込自体の契約は③。商品登録・CSV・整合性の旧期待、products／stock-inquiry の test-fixtures、通常の seed_demo・db/test_support と移行失敗専用の旧キー fixture を分ける。④の結合 fixture は④が扱う。
- `lib.rs` の run（generate_handler!）と export_specta_bindings → export_bindings_to（collect_commands!）、`src/lib/bindings.ts`、`docs/architecture/cmd-task-specs.md`、呼出し・mock・traceability を同じ変更で同期する。①を実装したPRで `docs/Plans.md` の関門21を②③④と実機の残りに更新し、backlog の①と付随する試験段落は済んだ範囲を外す。部分完了なら残りに書き換える。

### ②・③が参照する契約

| 境界         | ①が渡す値と入口                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      | 後続の使い方                                                                                                                                                                                     |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| DB・検索     | products.product_code は不変の TEXT PK、jan_code は非一意の TEXT NULL、instore_code は部分一意の TEXT NULL。所属は department_id。pos_stock_sync と plu_target は別の真偽値。販売番号は instore_code ?? jan_code。master §1 の予約（仲間＋枝番、13桁、発行先キー）と現在の商品の対応を照合する。                                                                                                                                                                                                                                                                     | ②は販売番号と割当の一致でPLU・紙を作る。③は固有番号なら1品、共有元JANなら候補集合を扱う。履歴・URLは不変キー。                                                                                   |
| 商品 command | create_product / createProduct は ProductCreateRequest（idempotency_key、群追加の確認と既存キー、再登録ならキーと番号）→ ProductCreateResult（product_code、instore_code、変更した既存キー、warnings）。update_product / updateProduct は ProductUpdateRequest（generated 入力は ProductUpdateRequest_Deserialize）→ ProductUpdateResult。get_product / getProduct と search_products / searchProducts は ProductWithRelations の Product を単品／PaginatedResult で返す。list_departments / listDepartments の Department から code_prefix・next_seq の公開を終了。 | 未割当は null、全番号は JSON string。②が ProductSearchQuery.plu_target と PluPreparedRow を実装し、③が候補からキーを明示選択する。②が list_plu_dirty の ProductResponse にも同じ番号表現を渡す。 |
| CSV・失敗    | prepare_instore_code_csv / prepareInstoreCodeCsv は対象CSVのバイト列と対象外の外部番号の文字列配列を受け、対象行だけの番号入りCSVの写しを返す。preview_import / previewImport の ImportRow.instore_code は string または null、ImportPreview.needs_number_lines は行番号配列、has_number_conflict は boolean。commit_import / commitImport は選択した ImportRow と上書きキーを再照合して ProductImportResult を返す。create・prepare の発番待ちは CmdError の識別値で伝える。                                                                                        | 先頭ゼロを保持し、発番待ち・割当不一致を表示文から推定しない。③用の csv_import_errors.error_type は possible_offset、undecidable、assignment_mismatch を追加。                                   |
| 復元         | inspect_backup / inspectBackup は BackupInspection。restore_backup / restoreBackup は RestoreBackupRequest → RestoreBackupResult（used_backup_allocation、backup_created_at、欠落品のキー・番号・予約有無・任意の品名／元JAN）。app_settings の restore_missing_products を get_settings / getSettings、update_setting / updateSetting で扱う。instore_issue_wait・instore_issue_baseline はPLU待ちと別管理。plu_export_id は復元時に失効。                                                                                                                          | ②・③は回復できない割当を出力・在庫処理に渡さず、原因と復元先を示す。新しい書出し識別値の発行と照合は②。                                                                                          |

基準 293f11ed の直接呼出しを `rg -o 'commands\.(createProduct|updateProduct|getProduct|searchProducts|listDepartments|previewImport|commitImport|restoreBackup)\(' src -g '!*.test.*' -g '!bindings.ts'` で数えた。順に 1・1・2・10・6・1・1・1。検索は商品・一括売価改定・在庫照会・商品追加候補・入庫・返品・手動販売・廃棄・振替・棚卸しに届く。

## Acceptance Criteria

- Rust は `src-tauri` で `cargo slot test`（integration test を含む全部）。Test Plan の新設予定の試験が実際に走り、既存の REQ-101/102/104/901/903/907 とともに全て PASS。特に合成 v20 を通常起動と復元の双方に通し、移行途中と復帰途中の失敗を別々に注入する。既存行・FK・版・控えに予期しない差があれば失敗。
- UI は repo 直下で `npm test -- src/features/products src/features/backup-restore src/features/home src/lib/invalidation-contract`。Test Plan のフォーム・CSV・一覧再訪を操作し、正常行が混在して確定できる、再送で番号が変わる、読取り失敗で残数が減る、のいずれも失敗。
- `src-tauri` で `cargo slot run --bin generate_bindings`、`cargo slot run --bin generate_traceability` と `cargo slot run --bin generate_traceability -- --check`、repo 直下で `npm run typecheck`。上表を実際の登録と生成結果・不正入力の試験で照合し、生成し直して差分が増えず全て exit 0。数値化した番号、欠落列と空欄の混同、未知のエラー値を成功扱いすれば失敗。

## Design Readiness

正本は[設計計画の Contract Ledger](2026-12-08-instore-code-design.md#contract-ledger)と下表の節、D-188・D-189。既存設計で発番・CSV・移行・復元順は足りている。判定は not ready。次の3件を選び、製品契約が変われば同じPRで該当の正本・判断記録を更新する。元JAN訂正の扱いは D-188 の Revisit に従う。実機での紙の再読は④。回復できない割当の限界は Recovery に示す。

### owner への問い

1. **①の分け方。** 今は旧部門発番で、復元処理はPLUの記録を引き継ぐ。**1本（R4）を推奨**。v21・商品・CSVと restore／全枠照合を一緒に通し、番号を発行する版には復元後の停止と再開も備える。差分とWindows確認は広くなる。**2本**なら先に R4 で v21、控えの検査・復元、予約照合・待ちと解除、復元結果の読取りまでを作る。後の R3 でその契約を消費する商品・CSV・再登録画面を有効にする。先の部は予約／待ち・エラー列と RestoreBackupResult、後の部は商品・CSV command と生成型を渡す。先の部は旧発番を許したまま v21 にした中間版で旧キーが増えない対策も要る。逆順では復元直後に番号を再使用しうる。分割は各差分を小さくするが、両部で移行後DB・復元画面・bindings の接続を検証する。どちらも②・③の着手は①完了後。
2. **元JANなしの品を元の番号で登録し直すとき、レジに載せる設定も戻すか。** 68 §68.4 → 51 §7.5 で予約のある品を選ぶ。現行ビルドにはこの導線がなく、設計上はキー・番号・元JANを渡す。30 BIZ-01-D2 の新規既定はオフ。**利用者がオンに戻す案を推奨**。フォームでレジ対象を確認して保存し、選ばなければオフ。以前オンだった品には一操作増える。**引き継ぐ案**なら復元前に確認できた対象値を欠落一覧と再登録フォームへ渡し、以前オンならオンを提案する。明示変更を優先し、情報を回収できなければ通常のオフにする。71 §71.7 と43 §43.9 の回収項目には旧対象値がなく、予約だけから対象だったかは判らない。確認範囲は設計と現行 command。実際のレジ設定を推定しない。
3. **旧試験DBを開く／控えを戻す時の保護（TD-1233）。** 現行 v20 は旧キーを作り、22 §30 は旧キーがあればDDL前に停止、未割当の共有群はデータを保ち要割当とする。**両方残す案を推奨**。該当時だけ退避／旧版利用または割当確認が要る。**両方省く案**なら旧形式を含む開発・試験DBを新仕様で継続利用できる保証を外し、合成fixtureを作り直す。**片方だけ**なら、旧キー検出だけを残すと共有群の未割当を移行時に案内しない。要割当だけを残すと旧形式のキーが新DBに入る。いずれの省略も商品キー・履歴の削除や自動付替えは含まず、通常の割当検査は保つ。D-188 Compatibility、v1/v20、旧形式を作る現行コードを確認。対象DBを全て退避・再作成できるかは未確認で、TD-1161は既存データの削除承認ではない。

## Contract Ledger

| 契約 ID                                    | 設計正本の節                          | 実装入口                                     | 自動試験（下表）                  | L3・後続                |
| ------------------------------------------ | ------------------------------------- | -------------------------------------------- | --------------------------------- | ----------------------- |
| D-188、IO-01-D5、BIZ-01-D1/D6/D11          | master §1–2、20 §2.3/2.11、30 §4.2–4  | 商品・予約・候補検索、CMD-01                 | allocation、replay、csv_roundtrip | 商品登録。紙は②         |
| BIZ-01-D2、D-189                           | 30 §4.2/4.9、51 §7.5                  | フォーム・CSV                                | plu_defaults                      | 商品登録。レジ列は②     |
| BIZ-01-D5/D8/D10、UI-01c-D8/D18            | 26 §18、30 §4.8–9、40 §5.4、60        | parser・prepare・preview・commit・上書き選択 | csv_prepare、csv_roundtrip        | CSV取込                 |
| 22 §30、D-188 Compatibility                | master §1、pos-tables §12a、22 §16/30 | v21・通常起動・控えの検査                    | migrate_v20                       | 新種別を消費するZ004は③ |
| MNT-01-D13、TD-1170・1173                  | 33 §16.3、71 §71.7/11/13              | restore・照合TX                              | restore_wait、restore_limit       | 復元                    |
| TD-1229・1231・1232・1237・1240、UI-01b-D2 | 30 §4.2、43 §43.9、51 §7.5、68 §68.4  | 復元結果・欠落一覧・再登録                   | restore_missing                   | UI-11b-L3-11            |
| D-052 C23/C26、CMD-01                      | 40 §5.4、43 §43.9、UI_TECH_STACK      | lib.rs・生成・query key・mock                | wire_revisit                      | 直リンク。SD回答は③     |

## Test Plan

下記は実装時の試験名（予定）。入力・数値境界の出所は[設計計画の Test Plan](2026-12-08-instore-code-design.md#test-plan)と backlog ①。各試験に対象 REQ を付ける。

| Contract              | Failure Mode                   | Test Type            | Test Name       | Would fail if...                                                                                                                                                                                                                                                                                                             |
| --------------------- | ------------------------------ | -------------------- | --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 30 §4.2–3             | 二重発番・別品へ再使用         | Rust 境界・競合      | allocation      | 部門をまたいで同じ仲間＋枝番を予約できる、部門変更で紙が変わる、枝番999／仲間99999が使えない、次が折り返す、または停止理由と対処が出ない。既存JAN・キー・廃番予約・external枠と双方向に照合し、同じ元JANと本人の番号は通す。                                                                                                 |
| 30 §4.2               | 再送で商品・在庫が増える       | Rust TX・失敗注入    | replay          | 確認して色を追加し、確定直後に応答を落として同じ鍵で再送。結果が異なる、追加品・初期在庫movement・その予約が各1件以外、既存品のキー・履歴・連動が変化すれば失敗。同鍵別内容は拒否、途中失敗なら両品の変更が残らない。                                                                                                        |
| TD-1230・1238         | 対象外番号の流用・未準備の確定 | Rust＋画面           | csv_prepare     | 対象外行だけの外部番号を避け、両コード空・店内コード空の共有行（キー有／無）だけを発番。単独JANのキー漏れとCSV外の品への色追加を別々の行エラーにする。コピー保存取消→同じ原本で再準備して予約が増える、原本が変わる、previewが書く、番号衝突または未準備行と正常行の混在で確定できれば失敗。                                 |
| 30 §4.3/4.8–9         | Aの上書き漏れ・別PCで枝番変更  | Rust DB再読・CSV往復 | csv_roundtrip   | 未割当A＋同じ元JANの新色Bを準備し、A上書き＋B新規で確定。DBを開き直してAのキー・履歴と両方の準備番号を照合。元JAN訂正→行を並べ替えた番号入りCSVを別の合成DBに取込→色追加で、既発行番号が変わるか訂正先の最小仲間の最大枝番より先を使わなければ失敗。8桁上書き、元JANなし、列欠落と空欄、確定直前の衝突も対照にする。         |
| D-189                 | 暗黙にレジ対象化・解除         | フォーム＋CSV        | plu_defaults    | 通常／共有で有効な販売番号＋元JANありなら1、元JANなしなら0を提案。フォーム明示操作・CSVの1/0が勝たない、上書き空欄が既存値を変える、再登録が選択済み方針と違えば失敗。                                                                                                                                                       |
| 22 §30                | 旧行の喪失・部分移行           | 合成DB統合           | migrate_v20     | 同一内容のv20を init_database と inspect_backup → restore_backup → open_existing_database に通し、旧行の全キー・値、FK、確定売上・計数、旧エラーを照合。新3種を保存し未知値を拒否。中途失敗で版／行が変わる、旧キー（他部門・廃番・CSV由来）が選択方針に反する、検査で控えが変わる、失敗後の元DB復帰結果を誤って示せば失敗。 |
| 33 §16.3・71 §71.7    | 早期解除・二重繰上げ           | 合成全枠・TX失敗     | restore_wait    | 新PCで復元→再復元→初回SDで基準設定→再復元→同じSD→後の締めの全枠照合中に失敗→再起動・再試行→再読・再復元。待ちと基準を保ち、成功時だけ既知予約を回復し所有者不明枠を塞ぎ、枝番+100・仲間+1000が一度だけ進む。照合済みPLUだけ引継げる同PCではPLU書出し可、新規発番を要する登録・CSV準備だけは待つ。                            |
| D-188 Guarantee range | 再使用を防げると誤案内         | 合成反例             | restore_limit   | 設計 Test Plan「同じ控えを2回戻す限界」の紙と再発行番号13桁を比較。割当を失ったときに控え以降の既存品を含む紙の除去案内が欠ければ失敗。                                                                                                                                                                                      |
| 68 §68.4              | 未登録行消失・他品への割当     | 合成復元＋画面       | restore_missing | 同じ控えを2回戻して予約あり／なしの両行を保持。ありは元JANを渡し同じキー・番号で保存して残りへ戻る。なしは理由つきで再登録不可。再訪／再起動で残り、対応済み保存の失敗でも残り、成功時だけ0件。予約とキー不一致・既登録なら保存前拒否。                                                                                      |
| 40・43・D-052         | wire・cacheの取り違え          | Rust serde＋画面     | wire_revisit    | 先頭ゼロの文字列・nullが往復せず、数値入力が通る、保存後再取得と商品・履歴の直リンク再訪で相手の番号が古い、または読取りエラーをNotFoundと扱えば失敗。                                                                                                                                                                       |

既存の test_create_product_req101_shared_jan_custom_code_rolls_back_on_late_failure、test_commit_import_req104_revalidates_code_shape_before_tx、test_restore_backup_req901_runs_migration、test_restore_backup_req907_carries_plu_record_set_from_current_db の失敗側の保証を引き継ぐ。実装で外部番号の照合を外す、待ち解除を照合TXの外へ出す変更をそれぞれ一時注入し、csv_prepare、restore_wait が失敗することを確かめ、戻して同じ試験を通す。

## L3

Windows の隔離した合成DBで商品登録→色追加→一覧再訪、商品CSV（UTF-8 BOM／CP932）→対象外番号入力→番号入り写しの保存・再読→上書き確定を操作する。Aの履歴・両品の番号と「レジに載せる」提案を見比べる。合成控えを復元し、ホームと復元画面の入口から UI-11b-L3-11 を実行。再登録の表示、予約なしの理由、対応後0件、再訪時の入口消失まで観測する。

## Recovery

移行前の控え・復元前の退避一式と版を特定してから合成DBで行う。移行失敗はTXを戻し、復元失敗は既存の manifest と rollback_after_failure で元一式を復帰し再オープンする。復帰不能・永続化不明なら操作を止め、退避と控えを保存し、成功表示を出さない。控え・予約・枠のどれにもない番号は、繰上げ幅を超えた場合と、発番後の控えを外へ写す前の再喪失で再使用しうる（71 §71.11/13）。対象の紙を外す案内まで試す。

## Data Safety

合成CSV・合成SDバイト列・合成v20の構築コードだけを試験に使う。生成したDB・控え・退避・出力CSVは隔離した試験用一時領域に置き、追跡しない。実POS・店舗DB・控え・Excel・秘密情報・回答台帳の原文は取り込まない。
