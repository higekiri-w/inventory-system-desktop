# Plans.md

導入の前の関門・ブロッカー・製品の決まっていない判断と参照だけを置く（D-145 (12)、TD-487）。完了は merged の PR と git log、lane の現在地は helper の status、session の進捗と次の見通しは handoff、長い候補一覧は [Backlog](backlog.md)。それまでの完了の記録は [archive](archive/harness-context/2026-09-14-Plans.md) と [完了履歴](archive/harness-context/2026-09-30-Plans-completed.md) に残る。正本リポジトリの現在名は [専用ツール](../scripts/pr-gate.py) の `REPO` を参照（D-077・D-150）。

## ブロッカー

次 lane を止める製品側のblockerはない。単位の拡張の店回答は 2026-09-15 に揃い（POS 数量 1 = 1 m、小数 1 桁で打てる。[聞き取り記録](evidence/hearing-2026-09-14-stock-units.sanitized.md)）、設計（PR #154、2026-10-11、D-113）と単位の runtime（PR #158、2026-10-15）は merge 済み。原価の lane（C）は PR #184（2026-10-21）で merge 済み。残る Z004 と EJ の数量（P）は backlog の「単位の拡張の残りの申し送り」の項目、棚卸しと Z004 の確定は D-118 の (b) の b1（PR #188、2026-10-24）で新しい経路として再開した。

## 導入の前の関門

店の PC に入れて本物のデータが溜まり始めた後では直しにくいものを、初回の導入の前に決め切る（owner の決定、repo 外の回答台帳 TD-345）。導入の時期は関門が揃い次第で、日付を決めず、導入は関門が全部済んだ後の月の初めにする（owner の決定 2026-10-27、repo 外の回答台帳 TD-464）。日報の紙の切替えの日は導入の日と別で、[56](function-design/56-ui-daily-sales.md) UI-09a-D19 が決める。各項目の中身は [backlog](backlog.md) の名前を挙げた項目に置く。

- 関門（confirmed。番号は他の文書から引くので固定し、済んだ関門は外す。済んだことは git log と PR が持つ。D-145 (12)）:
  - 関門 3: backup の PC の外の控えと復元の予行（[PR #155](https://github.com/higekiri-w/inventory-system-desktop/pull/155)、D-114）。他の機能の前提ではないので、導入の直前（店でアプリに本物のデータが溜まり始める前）まででよい。外の控えの USB は用意済み（TD-346）。USB の控えは任意（USB が無くてもアプリは動き、繋ぐことを必須にしない。TD-381）。backlog の「backup に、PC の外のコピーと復元の実証が運用として設計されていない」。→ 設計は済み: PR #155（2026-10-23、D-114、[packet](archive/plans/2026-10-07-backup-offsite.md)）。runtime は (a)（[PR #190](https://github.com/higekiri-w/inventory-system-desktop/pull/190)）と (b)（[PR #194](https://github.com/higekiri-w/inventory-system-desktop/pull/194)）で済み。残りは backlog の「backup に、PC の外のコピーと復元の実証が運用として設計されていない」の「導入の前の関門」の段の「残り:」が挙げるもの（未起票の lane と手順書を含む。一覧はその段が持つ）。PC の中の保持日数と PC の日付での掃除（71 MNT-01-D3）は今のままと決めた（TD-673）。
  - 関門 12: 日報・月次の画面の導入前受入（[56](function-design/56-ui-daily-sales.md) UI-09a-D13・[57](function-design/57-ui-monthly-sales.md) UI-09b-D9）（owner の決定 2026-11-02、repo 外の回答台帳 TD-570 で candidate から足した）。手順は [受入の手順書](daily-monthly-acceptance-runbook.md)（[packet](plans/2026-11-02-daily-monthly-acceptance.md)、owner の答え TD-578）。場は開発用の Windows で、店へ入れる版の MSI を開発の data folder を退避した後の空の DB に入れ、店の SD の写しを読んで綴りの紙と並べる（店の PC では行わない。O1）。初期投入の流れ 3 の前に終え、全部が合ったときだけ流れ 3 へ進む。下の precondition-dependent の go-live の検証の流れ（受入台本の第 2 版）には束ねない（O6）。月の帳票との照合（57 UI-09b-D9）はこの受入では行わない（owner の決定 2026-12-07、repo 外の回答台帳 TD-1086）。backlog の「日報画面の Excel 印刷・バインダー代替受入判定」。
  - 関門 14: PLU をレジへ書いてから導入する（owner の決定 2026-11-17、repo 外の回答台帳 TD-772。TD-462 の A）。前提の lane（PLU の書出しの見直しの runtime、D-117・D-168）は PR #307 で済んだ。部門リンクの値は今のまま（アプリの部門名をそのまま出す）に決めた（owner の決定 2026-11-30、repo 外の回答台帳 TD-960）。交換の片方だけをレジで読む打ち方は「ある」と分かった（店の答え 2026-12-02、repo 外の回答台帳 TD-1013。D-148 の Revisit、TD-575 の Q4）。明細ごとの問いは PR #327 で入った（owner の決定 2026-12-02、repo 外の回答台帳 TD-1016）。PLU の枠は DB に残る（D-117 (1)）ので、PLU は店の PC の DB から書き、書く前に SD の設定 file（`AUTOPGM\FILE092P.092`）を PC へ写す（D-160 (2)）。→ 手順書は済み: [初期投入の手順](initial-load-runbook.md) の流れ 3 の [PLU をレジへ書く](initial-load-runbook.md#plu-をレジへ書く) と流れ 2 の予行（PR #323、[packet](plans/2026-12-01-initial-load-plu-write.md)、D-181）。残り: 予行の後に owner が決める、PLU を書く夜の日取りとその夜に書けなかったときの扱い（TD-1010 の O1・O2）。backlog の「PLU をレジへ書く時期と D-070 の自動在庫連動」。
  - 関門 20: デザインの刷新（owner の決定 2026-12-08、repo 外の回答台帳 TD-1143。TD-296・TD-471「導入前にはUI刷新絶対済ますから」）。UI の code に触る lane（関門 21 を含む）が全部済んだ後に、最後に行う（先に行うと後の lane で画面がまた歪む。TD-1142）。導入の前の確かめ（[受入台本](ACCEPTANCE_SCENARIO.md) の第 1 部・関門 12 の受入・初期投入の予行）は刷新の後の版で行うので、その前に済ませる。設計の lane も機能の関門が済んでから始める（TD-569）。backlog の「デザインの刷新（v1.0 の前）」。
  - 関門 21（TD-1106、D-188）: 店内コードは設計済み。商品・CSV・復元（①）は Windows L3、PLU・紙（②）と売上・返品・棚卸し（③）は runtime、その後に初回実機確認を待つ。実装順は [backlog](backlog.md)、実在品の紙の登録・再読・取消は [初期投入の予行](initial-load-runbook.md)。関門20は21を含むUI変更後、その版で受入第1部→関門12→予行の順。
- 関門（candidate、owner が選んで足す）:
  - 初期投入の手順（backlog の「初期投入の手順」）: 手順書は [initial-load-runbook.md](initial-load-runbook.md)（[PR #196](https://github.com/higekiri-w/inventory-system-desktop/pull/196)、[packet](archive/plans/2026-10-23-initial-load-procedure.md)）。残りは初回の導入の版の後の予行演習と店の PC での投入（手順書の流れ 2・流れ 3）で、CSV 作りと照合に Excel のある Windows と店の値札が要る（手順書の流れ 1、流れ 2 の手順 6。TD-437）。
- 関門（precondition-dependent）:
  - go-live の検証の流れ（D-070 の配布判定の入口条件）: [受入台本](ACCEPTANCE_SCENARIO.md) の第 2 版で走らせる（[D-180](decision-log.md)）。第 1 部（開発用の Windows の合成のデータで、Z004 の経路と棚卸しの完了を含む。PASS は実走記録の MSI の SHA-256 にだけ効く）→ 関門 12 の受入 → 初期投入の予行演習（流れ 2）の順に同じ MSI で行い、第 2 部（店の PC）は PLU をレジへ書いた夜の次の営業日の締めで、初期投入の流れ 3 の (h) と同じ締めに見る。backlog の「go-live の検証の流れ（受入台本の第 2 版）」。
- 導入の後でよいと確かめたもの: ECR+ のサービス終了（2028 年 12 月末予定）、二重起動・途中の電源断（対策済み）、v8 より後の migration を足す lane の義務（初回の版の後から当たる）。

## 製品の未決判断

- 関門21の [JAN誤登録の訂正](project-memory.md#商品のjanの誤登録)（TD-1356）。[商品登録](function-design/30-biz-product-service.md)で履歴用のキーと現物の番号をどう分けるか。訂正した番号での新規登録・検索・CSV上書きと、[復元](function-design/71-mnt-backup.md)で消えた品や訂正の拾い方を決める。
- [訂正をまたぐ精算](function-design/32-biz-csv-import-service.md)（TD-1367）。当時の候補を復元する方法、同じ番号を再度訂正したときの範囲、確認した締めを取り消したり控えに戻したりした場合の再判定を決める。やることリストからの内訳の入力・訂正と中断時の保存範囲も未決。
- [仕入れと品出し](project-memory.md#仕入れと品出し)（TD-1358・1359）。仕入れをまとめる単位と、必要な作業の判定・完了を何で確かめるか。[入荷時の過不足](project-memory.md#入荷時の過不足)（TD-1357）では、余分に届いた品を後日引き取る場合の在庫への反映日と追加伝票の日付、未完了分の解決・取消・棚卸しをどう扱うか。現行は [61 UI-02-D20](function-design/61-ui-receiving.md) で伝票日が届いた日より後なら拒む。[73](function-design/73-ui-stocktake.md) の受取済みの翌年請求分と、引取未定の別置き分を区別する。
- [定番品のセール仕入れ](project-memory.md#仕入れと品出し)（TD-1370・1372・1373）。どの入庫を一時的な原価変更とするか、返品・精算取消・売上の訂正・追加仕入れ・通常原価の改定を挟んだときの販売数と戻し先を決める。[棚卸し](function-design/35-biz-stocktake-service.md)は完了時の商品原価を使うため、通常分とセール分が残るときの評価方法も確認する。
- [箱の売上と返品の相殺](function-design/55-ui-csv-import.md#箱の売上と返品交換の確認)（D-188、TD-1360）。[取込時の1品の選択](function-design/32-biz-csv-import-service.md)では販売と返品の両方を表せない。後から内訳を確認した精算と元行を特定する方法、訂正の手順、返品の記録・取込取消・再取込・棚卸しとの整合を決める。
- [棚卸しの完了](function-design/35-biz-stocktake-service.md#完了spec-stk-cnt-d6)（TD-1361）。未解決の相殺が影響しうる商品の範囲と、締め後の実数を確認済みと判断する根拠を決める。同日の追加精算、取消・再取込、復元、棚卸しの基準日をまたぐ場合も区別する。
- [初期投入の J3](initial-load-runbook.md#入れる前に決めること)（TD-1362）。年末から導入までに動いた品を漏れなく把握する方法と、絞れないときの扱いを決める。予行後に数量が変わると本番用 CSV の SHA-256 も変わる。流れ 3 の同一 CSV の条件を満たす手順を詰める。

L8-2/L8-5は旧⑩laneからの記録・実機観測の申し送りで、判断待ちではない。いずれもハーネス整備を止めるgateではなく、採用や新規backlog起票を行わずに元の状態を保持する。

- L8-2（badge 無色、⑦ 待ち）・L8-5（記録日時 font 差。[backlog](backlog.md) の L8-5 の項目）は対象外（参照のみ）
- STK-1 / STK-2の直し方は、時点証拠 ADR（PR #85、D-116）を置き換えた[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（PR #167、2026-10-17 merge、D-118）が正本。記録から在庫を求め直すので、確定が数えた後の入出庫を打ち消す・後着の Z004 が二重に減らす形が構造上起きない。runtime の (a)（在庫数を記録から求め直して書く形と計数の置き場の migration）は PR #176（2026-10-19）で入り、(b) の b1（PR #188、2026-10-24）で停止 ADR の入口を外し、時点証拠の code を撤去し、STK-1・STK-2 の診断を新しい経路で通る回帰 test にした。
- SD 直読み（D-111）の未決 A（読んだ原本の写しの保持期間と削除）は消さないと決めた（owner の決定、repo 外の回答台帳 TD-296。D-111 の未決 A の答えの行）。B（写しを backup に含めるか・PC の外へ出すか）は含めないと決めた（D-114、repo 外の回答台帳 TD-197。D-111 の `Superseded in part by: D-114`）。どちらも runtime の既定（消さない・backup に入れない）のままで、後続の「SD 直読みの runtime」の lane を止めない。

元の文脈は [移送前のPlans](archive/harness-context/2026-09-14-Plans.md)。関連する製品作業でownerの判断を得る。

## 参照

- [安定した製品前提](project-memory.md)、[引き継ぎ案内](PROJECT_HANDOFF.md)
- [未了項目・保留・受容済みリスク](backlog.md)
- [移送前のdashboard全文](archive/harness-context/2026-09-14-Plans.md)
