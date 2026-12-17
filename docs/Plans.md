# Plans.md

この file には、導入の前の関門・ブロッカー・製品の決まっていない判断と、その参照先だけを置く（D-145 (12)、TD-487）。ほかのことは次の置き場が持つ。完了は merged の PR と git log、lane の現在地は helper の status、session の進捗と次の見通しは handoff、長い候補一覧は [Backlog](backlog.md) だ。それまでの完了の記録は、[archive](archive/harness-context/2026-09-14-Plans.md) と [完了履歴](archive/harness-context/2026-09-30-Plans-completed.md) に残っている。正本リポジトリの今の名前は、[専用ツール](../scripts/pr-gate.py) の `REPO` を見る（D-077・D-150）。

## ブロッカー

次の lane を止める製品側の blocker は無い。単位の拡張の続きは、次のとおり。

- Z004 と EJ の数量（P）: backlog の「単位の拡張の残りの申し送り」の項目。
- 棚卸しと Z004 の確定: D-118 の (b) の b1（PR #188、2026-10-24）で、新しい経路として再開した。

済んだ経緯は次のとおり。単位の拡張は、店の答えが 2026-09-15 に揃った（POS 数量 1 = 1 m、小数 1 桁で打てる。[聞き取り記録](evidence/hearing-2026-09-14-stock-units.sanitized.md)）。そのうえで、設計（PR #154、2026-10-11、D-113）と単位の runtime（PR #158、2026-10-15）を merge した。原価の lane（C）も PR #184（2026-10-21）で merge した。

## 導入の前の関門

ここに並ぶ関門は、初回の導入の前に決め切るものだ。店の PC に入れて本物のデータが溜まり始めると、直しにくくなるからだ（owner の決定、repo 外の回答台帳 TD-345）。導入の日付は、前もって決めない。関門が全部済んだら、その後の月の初めに入れる（owner の決定 2026-10-27、repo 外の回答台帳 TD-464）。ただし、日報の紙を切り替える日は導入の日とは別で、[56](function-design/56-ui-daily-sales.md) UI-09a-D19 が決める。各関門の中身は、[backlog](backlog.md) の、名前を挙げた項目にある。

- 重み（D-193、owner の決定 2026-12-17、repo 外の回答台帳 TD-1551・TD-1554）: 各関門に「残る」（Square に替えても使う）・「捨てる」（SR-S4000 とともに捨てる）・「中間」を付ける。捨てる側は店で安全に使える所で止めるかを owner に諮り、データを失う所と安全の境界はどちらの側でも緩めない。
- 関門（confirmed）: 番号は他の文書から引くので変えない。済んだ関門はここから外し、済んだことは git log と PR が持つ（D-145 (12)）。
  - 関門 3（中間）: backup を PC の外にも控え、復元を予行する（[PR #155](https://github.com/higekiri-w/inventory-system-desktop/pull/155)、D-114）。
    - 残り: backlog の「backup に、PC の外のコピーと復元の実証が運用として設計されていない」の項目の、「導入の前の関門」の段にある「残り:」が挙げるもの。まだ起票していない lane と手順書も含み、一覧はその段が持つ。
    - 時期: 他の機能の前提ではないので、導入の直前（店でアプリに本物のデータが溜まり始める前）まででよい。
    - USB: 外の控えの USB は用意してある（TD-346）。ただし、USB の控えは任意で、繋ぐことを必須にしない。USB が無くてもアプリは動く（TD-381）。
    - 決めたこと: PC の中の保持日数と、PC の日付での掃除（71 MNT-01-D3）は今のままにする（TD-673）。
    - 済んだこと: 設計は PR #155（2026-10-23、D-114、[packet](archive/plans/2026-10-07-backup-offsite.md)）で済んだ。runtime も (a)（[PR #190](https://github.com/higekiri-w/inventory-system-desktop/pull/190)）と (b)（[PR #194](https://github.com/higekiri-w/inventory-system-desktop/pull/194)）で済んだ。
  - 関門 12（残る。データの入口はレジから替わる）: 日報・月次の画面を、導入の前に受け入れる（[56](function-design/56-ui-daily-sales.md) UI-09a-D13・[57](function-design/57-ui-monthly-sales.md) UI-09b-D9）。owner が candidate から足した（owner の決定 2026-11-02、repo 外の回答台帳 TD-570）。backlog の「日報画面の Excel 印刷・バインダー代替受入判定」。
    - 手順: [受入の手順書](daily-monthly-acceptance-runbook.md) のとおりに行う（[packet](plans/2026-11-02-daily-monthly-acceptance.md)、owner の答え TD-578）。
    - 場所と進め方: 開発用の Windows で行い、店の PC では行わない（O1）。店へ入れる版の MSI を、開発の data folder を退避した後の空の DB に入れる。そこで店の SD の写しを読み、綴りの紙と並べる。
    - 順番: 初期投入の流れ 3 の前に終え、全部が合ったときだけ流れ 3 へ進む。下の precondition-dependent の go-live の検証の流れ（受入台本の第 2 版）には束ねない（O6）。
    - 行わないこと: 月の帳票と比べること（57 UI-09b-D9 の「今の月の帳票との照合」）は、この受入では行わない（owner の決定 2026-12-07、repo 外の回答台帳 TD-1086）。
  - 関門 14（捨てる）: PLU をレジへ書いてから導入する（owner の決定 2026-11-17、repo 外の回答台帳 TD-772。TD-462 の A）。backlog の「PLU をレジへ書く時期と D-070 の自動在庫連動」。
    - 残り: PLU を書く夜の日取りと、その夜に書けなかったときの扱い。どちらも予行の後に owner が決める（TD-1010 の O1・O2）。
    - 書き方: PLU の枠は DB に残る（D-117 (1)）。だから、PLU は店の PC の DB から書く。書く前に、SD の設定 file（`AUTOPGM\FILE092P.092`）を PC へ写す（D-160 (2)）。
    - 済んだこと:
      - 手順書: [初期投入の手順](initial-load-runbook.md) の流れ 3 の [PLU をレジへ書く](initial-load-runbook.md#plu-をレジへ書く) と、流れ 2 の予行（PR #323、[packet](plans/2026-12-01-initial-load-plu-write.md)、D-181）。
      - 前提の lane（PLU の書出しの見直しの runtime、D-117・D-168）は、PR #307 で済んだ。
      - 部門リンクの値は今のまま（アプリの部門名をそのまま出す）に決めた（owner の決定 2026-11-30、repo 外の回答台帳 TD-960）。
      - 交換の片方だけをレジで読む打ち方は「ある」と分かった（店の答え 2026-12-02、repo 外の回答台帳 TD-1013。D-148 の Revisit、TD-575 の Q4）。
      - 明細ごとの問いは、PR #327 で入った（owner の決定 2026-12-02、repo 外の回答台帳 TD-1016）。
  - 関門 20（残る）: デザインの刷新（owner の決定 2026-12-08、repo 外の回答台帳 TD-1143。TD-296・TD-471「導入前にはUI刷新絶対済ますから」）。backlog の「デザインの刷新（v1.0 の前）」。
    - 時期: UI の code に触る lane（関門 21・22 を含む）が全部済んだ後に、最後に行う。先に行うと、後の lane で画面がまた歪むからだ（TD-1142）。設計の lane も、機能の関門が済んでから始める（TD-569）。
    - 導入の前の確かめ（[受入台本](ACCEPTANCE_SCENARIO.md) の第 1 部・関門 12 の受入・初期投入の予行）は、刷新の後の版で行う。だから、刷新はそれらの確かめより前に済ませる。
  - 関門 21（TD-1106、D-188。重みは中身で分かれる: ② の PLU と ③ の売上の取込みは捨てる、② の紙は一部残る〈Square の SKU で足りるかは未確認〉、③ の棚卸しと返品は残る）: 店内コード。設計は済んでいる。残りは、PLU・紙（②）、売上・返品・棚卸し（③）、結合・初期投入（④）の runtime で、その後に初回の実機確認を待つ。商品・CSV・復元（①）は PR #350 で済んだ。直した CSV の準備し直しの修正（backlog の「[直した CSV の準備し直し](backlog.md#instore-csv-corrected-reprepare)」の項目）も④に含め、②と並行して先に直す（owner の決定 2026-12-15、repo 外の回答台帳 TD-1495）。
    - 実装の順番は [backlog](backlog.md) にあり、実在品の紙の登録・再読・取消は [初期投入の予行](initial-load-runbook.md) にある。
  - 関門 22（残る。owner の決定 2026-12-15、repo 外の回答台帳 TD-1495）: 復元の後に、在庫と記録を正しく戻す。復元したときに在庫が黙ってずれる道と、同じ品を二度登録できる道を、導入の前に塞ぐ。
    - 残り: 次の 2 つ。どちらも R4 の見込みで、まだ起票していない。
      - 復元の後の在庫を順に関わらず合わせる仕組みと、復元で消えた記録の洗い出しと入れ直し（backlog の「[復元の後の在庫](backlog.md#restore-stock-baseline)」の項目）
      - 予約の無い品を、復元の前の値を入れた新しい番号の登録として開く入口（backlog の「[予約の無い品の登録の入口](backlog.md#restore-unreserved-register)」の項目）
    - 順番: 1 つ目の在庫の求め方は、関門 21 の③の計画と一緒に決める（売上の取込みと取消を二度作り直さないため）。2 つ目は、「復元の後に直す品」の一覧につなぐ。その一覧には、1 つ目で消えた記録も並ぶようにする。設計はそろえ、実装は分ける。
- 関門（candidate、owner が選んで足す）:
  - 初期投入の手順（backlog の「初期投入の手順」）: 残りは、初回の導入の版の後の予行演習と、店の PC での投入（手順書の流れ 2・流れ 3）だ。CSV を作り（手順書の流れ 1）、流れ 2 の手順 6 で照合するには、Excel のある Windows と店の値札が要る（TD-437）。手順書は [initial-load-runbook.md](initial-load-runbook.md)（[PR #196](https://github.com/higekiri-w/inventory-system-desktop/pull/196)、[packet](archive/plans/2026-10-23-initial-load-procedure.md)）。
- 関門（precondition-dependent）:
  - go-live の検証の流れ（D-070 の配布判定の入口条件）: [受入台本](ACCEPTANCE_SCENARIO.md) の第 2 版で走らせる（[D-180](decision-log.md)）。backlog の「go-live の検証の流れ（受入台本の第 2 版）」。
    1. 同じ MSI で、第 1 部 → 関門 12 の受入 → 初期投入の予行演習（流れ 2）の順に行う。第 1 部は開発用の Windows の合成のデータで行い、Z004 の経路と棚卸しの完了を含む。第 1 部の PASS は、実走記録の MSI の SHA-256 にだけ効く。
    2. 第 2 部は店の PC で行う。PLU をレジへ書いた夜の、次の営業日の締めで見る。これは、初期投入の流れ 3 の (h) と同じ締めだ。
- 導入の後でよいと確かめたもの:
  - ECR+ のサービス終了（2028 年 12 月末予定）
  - 二重起動・途中の電源断（対策済み）
  - v8 より後の migration を足す lane の義務（初回の版の後から当たる）

## 製品の未決判断

- 関門 21 の [JAN誤登録の訂正](project-memory.md#商品のjanの誤登録)（TD-1356）。[商品登録](function-design/30-biz-product-service.md) で、履歴用のキーと現物の番号をどう分けるかを決める。あわせて、訂正した番号での新規登録・検索・CSV の上書きと、[復元](function-design/71-mnt-backup.md) で消えた品や訂正をどう拾うかを決める。
- [訂正をまたぐ精算](function-design/32-biz-csv-import-service.md)（TD-1367）。決めるのは次の 3 つだ。
  - 当時の候補を復元する方法
  - 同じ番号をもう一度訂正したときの範囲
  - 確認した締めを取り消したり、控えに戻したりしたときの再判定

  やることリストからの内訳の入力・訂正と、中断したときに何を保存するかも決まっていない。
- [仕入れと品出し](project-memory.md#仕入れと品出し)（TD-1358・1359）。仕入れをまとめる単位と、必要な作業の判定・完了を何で確かめるかを決める。
  - [入荷時の過不足](project-memory.md#入荷時の過不足)（TD-1357）: 余分に届いた品を後日引き取るとき、在庫に反映する日と追加の伝票の日付をどうするか。未完了の分の解決・取消・棚卸しをどう扱うか。今は [61 UI-02-D20](function-design/61-ui-receiving.md) で、伝票の日付が届いた日より後なら拒んでいる。あわせて、[73](function-design/73-ui-stocktake.md) の受取済みの翌年請求分と、引取未定の別置き分を区別する。
- [定番品のセール仕入れ](project-memory.md#仕入れと品出し)（TD-1370・1372・1373）。どの入庫を一時的な原価の変更とするかを決める。また、返品・精算の取消・売上の訂正・追加の仕入れ・通常の原価の改定を間に挟んだとき、販売数と戻し先をどうするかを決める。さらに、[棚卸し](function-design/35-biz-stocktake-service.md) は完了したときの商品の原価を使う。だから、通常の分とセールの分が残るときの評価の方法も確かめる。
- [箱の売上と返品の相殺](function-design/55-ui-csv-import.md#箱の売上と返品交換の確認)（D-188、TD-1360）。[取込のときの 1 品の選択](function-design/32-biz-csv-import-service.md) では、販売と返品の両方を表せない。決めるのは次の 3 つだ。
  - 後から内訳を確かめた精算と、その元の行を特定する方法
  - 訂正の手順
  - 返品の記録・取込の取消・再取込・棚卸しとの整合
- [棚卸しの完了](function-design/35-biz-stocktake-service.md#完了spec-stk-cnt-d6)（TD-1361）。まだ解決していない相殺が影響しうる商品の範囲を決める。また、締めの後の実数を確かめ済みと判断する根拠を決める。どちらを決めるときも、同じ日の追加の精算、取消・再取込、復元、棚卸しの基準日をまたぐ場合を区別する。
- [初期投入の J3](initial-load-runbook.md#入れる前に決めること)（TD-1362）。年末から導入までに動いた品を漏れなく把握する方法と、絞れないときの扱いを決める。なお、予行の後に数量が変わると、本番用の CSV の SHA-256 も変わる。だから、流れ 3 の同一 CSV の条件を満たす手順を詰める。

L8-2 と L8-5 は、判断を待っているものではない。旧 ⑩ lane から申し送った、記録と実機で見たことだ。どちらもハーネス整備を止める gate ではない。採用も backlog への新しい起票もせず、元の状態のまま置いておく。

- L8-2（badge 無色、⑦ 待ち）・L8-5（記録日時 font 差。[backlog](backlog.md) の L8-5 の項目）は対象外（参照のみ）
- STK-1 / STK-2 の直し方の正本は、[棚卸しの数の置き場と在庫の求め直しの ADR](adr/2026-10-16-stocktake-count-placement.md)（PR #167、2026-10-17 merge、D-118）だ。この ADR は、時点証拠の ADR（PR #85、D-116）を置き換えた。在庫を記録から求め直すので、次の 2 つは仕組みの上で起きない。確定が、数えた後の入出庫を打ち消すこと。後から届いた Z004 が、二重に減らすこと。
  - runtime の (a)（在庫数を記録から求め直して書く形と、計数の置き場の migration）は、PR #176（2026-10-19）で入った。
  - (b) の b1（PR #188、2026-10-24）では、停止 ADR の入口を外し、時点証拠の code を取り除き、STK-1・STK-2 の診断を、新しい経路で通る回帰 test にした。
- SD 直読み（D-111）の未決の A と B は、どちらも決まった。どちらも runtime の既定（消さない・backup に入れない）のままなので、後の「SD 直読みの runtime」の lane を止めない。
  - A（読んだ原本の写しの保持期間と削除）: 消さないと決めた（owner の決定、repo 外の回答台帳 TD-296。D-111 の未決 A の答えの行）。
  - B（写しを backup に含めるか・PC の外へ出すか）: 含めないと決めた（D-114、repo 外の回答台帳 TD-197。D-111 の `Superseded in part by: D-114`）。

元の文脈は [移送前のPlans](archive/harness-context/2026-09-14-Plans.md) にある。関係する製品の作業の中で、owner の判断を得る。

## 参照

- [安定した製品前提](project-memory.md)、[引き継ぎ案内](PROJECT_HANDOFF.md)
- [未了項目・保留・受容済みリスク](backlog.md)
- [移送前のdashboard全文](archive/harness-context/2026-09-14-Plans.md)
