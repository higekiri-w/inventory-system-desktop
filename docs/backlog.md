# Backlog

この file は、未了の作業・保留・受容済みのリスクの参照先で、作業を選ぶときに読む。次のものは、ここでなく別の所が持つ（D-145）。

- 完了: git log
- lane の現在地: helper の status
- 導入の前の関門・ブロッカー・製品の未決判断: [Plans.md](Plans.md)

古い記載だけで、今も未実装だ・blocker だと断定しない。着手するときに、関係する正本と実装を照合する。この file には、元の本文・未決判断・参照先を移送した。

## Backlog（未了）

項目は次の 3 つの小節に分けている（owner 2026-09-11「着手対象と保留と記録目的で分けたほうが良い」）。

- **着手対象**: やると決めたもの（順番未定）
- **保留**: 要望・実需・顕在化を待つもの（着手判断は owner）
- **記録目的**: 受容済みリスクや revisit 条件付きで、行動を待つ項目ではないもの

2026-09-11 棚卸し: 済み 6 件（mockup-d-lists 定数名同期 / command drift 検出〈⑯〉/ bindings trailing whitespace〈再生成後 0 件〉/ eslint 保守性 rule〈⑯〉/ palette ban の ui・layout glob〈⑫〉/ drift 同期 PR #37 の P3）+ 完了ポインタ 5 行 + UI-15 改名の double-click（`RenameSupplierRow.tsx` の `mutation.isPending` disabled で対処済み）を除去。

### 着手対象

[D-194](adr/2026-12-18-square-register.md) の後続作業を優先する。棚卸しでの商品の選択と店内コードの印刷は下の「[店内コード](#instore-code-d188)」、消えた訂正の確認と復元後の在庫は L8、初期投入と受入は L13 で扱う。過去の記録から新たな作業を起こさない。

#### やると決めたもの（順番未定）

- **ハーネスの文書の軽い道で進める follow-up**（出所: 手続きの監査〈repo 外の記録、2026-12-06〜07〉と owner の決定 TD-1109。[D-185](decision-log.md) の軽い道〈保護の範囲に触れないハーネスの文書の R1〉で進める）:
  - (1) 同じ規則が 2〜7 か所に書かれている重複 7 種（再開の手順・Memory Model・直接 merge の禁止・独立性・固定の問い・委任ほか）を正本の 1 か所と link にまとめる。保護の範囲の印の中の文は R3 の packet で扱う。AGENTS.md と CLAUDE.md の中の Memory Model の重複は [D-192](decision-log.md) で 1 つにした（残りの重複はこの項目に残す）。
  - (2) 手元の checklist（repo 外）を、飛ばすと戻せない項目だけを場面から引く形に絞る。
  - (3) [規則の地図](agent-guidance/rule-map.md) に D-185 の lane が触った規則より後の行を足す（出所は repo 外の監査の規則の地図）。
  - (4) 合格条件（AC）の書き方を見直すか。まだ決まっていない。監査の 2 本で案が分かれた。1 つは、判定の手順を台本へ移し、AC には合格の形だけを書く案。もう 1 つは、解釈が割れた条件を、開始の状態・操作・見える結果の 1 例に書き換える案だ。
- **棚卸しの数の置き場と在庫数の求め直しの runtime** の残りの申し送り（本体の (a)・(b) は #176・#188・#193 で済んだ）:
  - 単位の拡張の項目から上げた ⑤ への申し送り（⑤〈棚卸しの再開〉は D-118 でこの runtime に置き換わった。親の「単位の拡張」は 2026-10-19 に閉じた）:
    - 棚卸し記録詳細のロス原価の合計（円）も、棚卸しの確定で評価額の総額と同じ範囲の検査に通す。⑤ の Matrix に fixture（原価と在庫が上限の商品 10 個）を足す。
    - 棚卸しの実数の上限を掛ける担当を ⑤ に揃える（packet の申し送りは「U か ⑤」）。棚卸し ③（PR #152）は実数 N を 0 以上 9007199254740991 以下で受け、test が端の値の成功を固定しているので、U か ⑤ が N の上限を在庫の上限へ書き換える。（2026-10-11 に、⑤ が N の上限を在庫の上限 `999999999` に書き換えると決めた。）
    - U の起票で ⑤ へ送ったもの（2026-10-11。理由は U の packet の「C・P・⑤ へ送るもの」）: 棚卸しの計数の画面の m の入力と表示（共通規則 SPEC-UNIT-D3 の「表示する所」の表の 7）、`StocktakeRecordDetailItem` の `stock_unit`（SPEC-UNIT-D11）、棚卸しの補正の note の m の形、棚卸し記録詳細のロス原価を BIZ から返す形にすること（下の「原価 × 数量 … 残り」の (3)）、L3-5。
    - ⑤（棚卸しの再開）: D-118 で「棚卸しの数の置き場と在庫数の求め直しの runtime」に置き換わる（PR #167）。上の「U の起票で ⑤ へ送ったもの」は変えない。U3 = a で棚卸しの実数の m の入力は SPEC-UNIT-D3 のまま（小数 2 桁、刻みを強制しない）。原価の lane が先に入って cm を外せば、⑤ の fixture から cm の分岐が消える。Risk は変わらない。
- **棚卸しの基準日の runtime**（済み。導入の前の関門 17、D-167、PR #306）: 完了の確認の窓で基準日を選び、評価額と完了の後の差を基準日の終わりの時点の在庫で求める（ADR SPEC-STK-CNT-D6、[35](function-design/35-biz-stocktake-service.md) の「完了」）。範囲は基準日と O2（TD-894）で、問屋の締め日で翌年の仕入れを分ける E は次の lane（O1-1 = (a)、TD-929。下の「取引先の意味」の項目の子）で済んだ（PR #316、D-178）。
- **DATA-2**: 同じ JAN の色違いの売上は、切替後に [D-194](adr/2026-12-18-square-register.md) の D2 で、売れた色の商品に結ぶ。
- **card の触れたときの見え方**（関門 20 で確かめる。「card の面色を白へ寄せる」〈owner 2026-09-16 の所感、2026-09-27 に runtime lane A から分けた〉の残り）: `--card` を薄い青みの灰に、触れたときの地を一段濃い灰にした（D-198）。ホームの入口の囲みがまわりの地と見分けられるかは、PR #422 の L3-2 で見る。残るのは、マウスで触れたときに card と行の地の変わり方が分かるかで、画面の形が決まってから店の PC で見る。分かりにくければ `--accent` か `--card` の値を替える。
- **取引先の意味（D-075 (6)「suppliers = メーカー/ブランド、問屋は持たない」）の見直し**（design-first、owner の決定 TD-193 で入れる・lane は未起票、店主回答 2026-09-29 起源）: 発注書を分ける「取引先」は注文先（問屋・仕入先）で、同じ商品を 2 つ以上の注文先から仕入れるのは緊急時だけ（お客様に約束した日に通常の仕入れ先の納品が間に合わないとき）。一方 D-075 (6) は `suppliers` をメーカー/ブランド（値上げ連絡の主体）に固定し、問屋（発注チャネル）を保持しないとしている。owner は注文先を入れると決めた（repo 外の回答台帳 TD-193、2026-10-07: 商品に注文先を持たせる設計を足す。D-075 (6) の見直し）。入庫ごとの問屋は D-178 で入れ、D-075 (6) の「問屋は持たない」を改めた（下の子）。商品に注文先を持たせる発注の側の設計の lane は未起票。2026-10-20 の点検: 問屋の納品書 1 枚に複数のメーカーが載ると入庫の見出しの取引先で表せず、軸を入れる前の入庫記録は後から埋まらない。店主の答えは「はい（問屋による）」（repo 外の回答台帳の問い Q-095、TD-361）。入庫の 1 回ごとに問屋を記録しておきたいかの店主の答えは a（Q-104、TD-761。問いは TD-731）で、下の子で入れた。商品に注文先を持たせるだけなら、導入の後に足しても前の記録を壊さない（AI の調べ、2026-11-16。新しい列で足す場合で、`suppliers` の意味を変える案は除く。導入の後に足せば関門 3 の更新・migration の前の保全の対象の migration になる）。
  - 問屋の締め日で翌年の仕入れを年末の評価額から外す（済み。E。owner の決定 TD-898・TD-929、D-178、PR #316）: 問屋と年内の境を取引先の管理で持ち、入庫の 1 回ごとに納品書の問屋と伝票の日付を選び（O1-2 = (b)、TD-1008）、棚卸しの完了で翌年の分を評価数量から外す（ADR SPEC-STK-CNT-D6）。商品に注文先を持たせる発注の側は親の項目に残る。
- **単位の拡張の残りの申し送り**（旧名: 「単位の拡張」〈decision-log が引く〉。その項目〈設計 PR #154・D-113、単位の runtime PR #158、見直し D-119〉を 2026-10-19 に閉じたときに、生きている子を上げた。原価の分は下の「原価の lane（C）」、棚卸しの分は上の「棚卸しの数の置き場と在庫数の求め直しの runtime」の子）:
  - 単位の runtime の lane の follow-up（PR #158 の Final Review broad の P3 と未確認事項、2026-10-15。U では直していない。次に同じ文書・code を触る lane か小口のまとめで行う）:
    - S7 の対象の行の外に残る古い型・SQL・表示例を現行の契約に同期する（Codex P3・Fable P3）: `31ec7501` の時点で `docs/function-design/20-io-product-repo.md:196`（消した `ProductUpdates.stock_unit`）・`6cac578c` の時点で `docs/function-design/20-io-product-repo.md:751-754`（単位を含まない月次の部門の行と SUM）・`:907`（旧 3 要素の tuple）。
    - 作りの重複の整理（実装の diff の over-engineering だけを見る読みの P3。振舞いは変えない）: 入庫と廃棄の test helper `limit_lines_900`・`setup_total_limit_db` の写し、`stock_unit` を書き換える test helper 3 つ、3 つの `*-row-utils.ts` の同じ `nextQuantity`、呼出し元が 1 つの `parsePriceInput`。
- **原価の lane（C）** の残り（本体は #184 で済んだ）:
  - 2026-10-20 の決定（repo 外の回答台帳 TD-345 ほか）: vB は初回の導入の版の条件（[Plans の導入の前の関門](Plans.md#導入の前の関門)、D-123 (4)）。10 cm の刻みは TD-332。刻みを検査するかは店主の答え（repo 外の回答台帳の問い Q-098、TD-351。2026-10-21 に店主の答えがあり、判断待ち）で決める。正本の未決の 2 件（SPEC-UNIT-D2 の理由、SPEC-UNIT-D5 と master-tables の `cost_price` の税）は起票で写す（→ 起票で写した: D-128、SPEC-UNIT-D2・D5、master-tables）。
  - 原価の端数の入力（店主回答 2026-09-29）: 箱・袋で仕入れてばらす商品の 1 個の原価は、1 袋の値段 ÷ 入り数を小数第 3 位で四捨五入して小数第 2 位まで持つ。伝票は 1 袋いくらで、在庫はばらした 1 個あたりで数える（粒で数えるものも、詰め直した小袋もあり、切り売りのひも類も同様）。下の「原価 × 数量の式が価格の基準数量を持たない残り」の端数の規則（(1)(2)）の入力にもなる。
- **店に聞く: 長さの商品の在庫の減らし方と原価の税**（D-119 の U5・U6。owner が店に聞く。問いは repo 外の回答台帳の未回答の問いに置く）: (U5) 「切り売りの商品を、測った長さをレジに数量で打って売るやり方に変えられるか」。答えが無い間は今のまま。答えで変わる所は [共通規則](function-design/10-common-rules.md) SPEC-UNIT-D4 の未決の項。(U6) 「税理士に出す仕入原価の総額は税抜か税込か」。答えが無い間は原価の lane を起票しない。答えで変わる所は SPEC-UNIT-D5 の未決の項。 → (U6) は答えが出た（repo 外の回答台帳 TD-331、税抜き）。
- **復元の B1 の test が Windows で狙いの経路に届かない**（出所: PR #291 の計画の review round 1 の Opus の P3〈AI の review 由来〉）: `test_restore_req901_b1_evacuation_failure_preserves_real_wal_snapshot` は別の接続 `reader` を開いたまま復元し、開いた file の改名に頼る。Windows では B12 と同じく main の退避が共有違反（`os error 32`、PR #291 の B12 の観測）で先に失敗して `Recovered` になり、注入した WAL・SHM の退避の失敗を通らずに通る（空振り。B1 の Windows の結果の中身は未確認）。直し方の候補: 各注入の場合で復元の前に余分な接続（`reader` と、最初の `conn`）をすべて閉じ、`SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE` で close の後も WAL を残して（B12 と同じ、PR #291）、指定した WAL・SHM の注入点に届いたことを確かめる。
- **owner の Windows の clone の手順の安全**（出所: PR #291 の計画の review round 1〜3、owner の決定 TD-837）: [DEV_SETUP_CHECKLIST](DEV_SETUP_CHECKLIST.md) の「クリーンインストールの後に初めて build するときの落とし穴」の `git restore .`、[MSI の手順書](msi-distribution-runbook.md) の「流れ 1: MSI を作る」の `git restore package-lock.json`、[DEV_SETUP_CHECKLIST](DEV_SETUP_CHECKLIST.md) の「L3 利用者デモのコード同期手順」の `git reset --hard` は、`assume-unchanged` の編集や意図した未 stage の編集を消しうる。D-161 の `.gitattributes` の後に新しい clone へ移るときの置き場と、固定の path の手順との関係も決める。D-161 の後の前の clone では、手順書が除く warning の文と逆向きの文が出うる（未実測）。PR #291 はこれらの手順書を変えない（D-161 の後も前の clone では今の文が当たる）。
- **L3 の自動化の E-1 の後の残り（E-2・E-3）**（owner の決定 2026-11-19、repo 外の回答台帳 TD-805 の A。E-1〈hosted の Windows で起動してホームが出ることを機械で確かめる smoke〉は D-164 で入れた）: E-1 の lane の PR の記録（時間・壊れやすさ・保守の手間）を見て、E-2（1 つの lane の `## L3` の項目を機械で通す）に進むかを owner が決める。E-3 で D-015（E2E を関門にしない）と [DEV_WORKFLOW](DEV_WORKFLOW.md) の L3 の文を改め、人の L3 の前に機械が同じ項目を通し、人は見た目と実機だけを見る形にする。新しい npm の依存は名指しで承認を得る（D-030）。機械にできない所: 見た目の所感、本物のレジ、アプリの外の窓（フォルダーの選択）。
- **Windows observe の report の検査の深さの残り 3 つ**（出所: PR #273 の Final の closure round 3 の Claude 側の P3〈AI の review 由来。round の天井で backlog に振った〉）: (1) report の `run` の中に単引用符で書いた `${{ … }}` の式は文字のまま流れ、検査が偽の green になる。(2) clippy の outcome の出力（summary の行と `::warning`）は実行の検査の外。(3) 評価できない式を拒む検査の pin の mutant が cargo test の側の式で、その検査を見分けない（clippy の側の式に替える）。今の workflow の出力は正しく、昇格（enforce）の lane の前に直す。
- **Windows の Codex Desktop の安全な読取りの wrapper が `src-tauri/dev-tools` を読めない**（出所: PR #201 の Plan Review round 3 の Claude 側 P3、2026-10-24。PR #201 の merge の後に当たる）: `.codex/bin` の `read-safe-file.sh`・`search-safe-files.sh`・`list-safe-files.sh` の path の allowlist と既定の root は `src-tauri/src`・`src-tauri/tests` を名指しし、PR #201 で開発用の bin を移す `src-tauri/dev-tools` を含まない。Windows の Codex Desktop の経路（AGENTS.md の Commands）では、移した bin を read の wrapper が拒み、search・list の既定の root からも黙って外れる。WSL から起動する Codex と Claude Code には当たらない。`.codex/bin` は安全の境界なので、PR #201 の範囲の外で、通常の packet・PR の経路で足すかを決める。
- **`bundle_identity_test` の `[[bin]]` の検査が行末の comment 付きの行を見逃す**（出所: PR #201 の Final Review の Fable 5 の P3、2026-10-29。PR #201 の merge の後に当たる）: `bundled_binaries_are_main_only_d137` は `l.trim() == "[[bin]]"` の逐語一致で、`[[bin]] # comment` の行（cargo は受理し、tauri-cli は bundle に入れる）を見逃す。plain な `[[bin]]` は red になり、multi-line の崩れは red に倒れるので実害は低い。直し方の一案: `l.split('#').next().unwrap_or("").trim() == "[[bin]]"`。
- **棚卸しの runtime b1 の packet との食い違いの (4)**（出所: PR #188 の本文の Follow-up。(1)〜(3) は #210 で裁定して閉じた）: (4) 入出庫の記録の一覧の棚卸しの行の「差異なし」の表示は、件数を明細の数にした後は通常届かない（`InventoryRecordsPage.tsx` が Scope の外だった）。
- **`biz` の `MovementRecord` の re-export と D-083 の許可表**（出所: PR #193〈棚卸しの runtime b2〉の Final Review の Codex 側 F4〈P3、defer〉と PR の Follow-up）: b2 の後は CMD が `StockHistoryItem` を使い、`src-tauri/src/biz/mod.rs` の `MovementRecord` の re-export を使う所が無いが、`src-tauri/tests/architecture_test.rs` の D-083 の許可表（`biz_mnt_direct_db_io_reexport_allowlist`）が同じ再公開を要求し欠落も検出するので、re-export と unused の抑制を残している。直すなら、D-083 の許可表を縮める判断を記録し、re-export・抑制・許可表の entry を一緒に外す小口。残しても壊れる経路は見つかっていない（closure の判断）。
- **初期投入の手順**（初回の導入の前、candidate の関門。[Plans の導入の前の関門](Plans.md#導入の前の関門)、repo 外の回答台帳 TD-345）: 管理者の手順書 [initial-load-runbook.md](initial-load-runbook.md) が持つ（起票 2026-10-23、R4、docs だけ）。業務の入力を始めた後は、誤りを手順書の「入れた後に誤りを見つけたら」の表で直す（単位の種類をまたぐ誤りはアプリの中で直せない）。業務の入力の前なら、取り込みの取り消しで戻す（手順書の流れ 3 の手順 7。取り消す操作は、予行の前に別の PR で入れる）。owner の判断事項は手順書の「入れる前に決めること」の表。残る作業: 初回の導入の版と在庫 Excel の写しが揃った後の予行演習（流れ 2）と店の PC での投入（流れ 3）。在庫管理のシートには、発注しただけでまだ届いていない商品の行もある（repo 外の回答台帳 TD-888）ので、初期在庫を作るときにその行の数を確かめる。CSV 作りと照合には Excel のある Windows と店の値札が要る（手順書の流れ 1、流れ 2 の手順 6。repo 外の回答台帳 TD-437）。
- **商品 CSV のプレビューで黙って入る形の行を止める** の起票で決める候補の残り（本体は #209 で済み、候補は入れなかった）:
  - 起票で決める候補（出所: 上の lane の Plan Review の AI の調べ。owner の確認の前に必須にしない）: (1) `JANコード` が 13 桁で `00000` から始まる行（8 桁の JAN に 13 桁の Excel の形式を当てた値。EAN-8 の重みが 13 桁の位置でもそろうのでチェックディジットが合い、読取りの検査を通る。日本の 13 桁の JAN の実物には無い形。手順書の流れ 1 の手順 4 が今は手で数える。含めたら手順書のその確かめを外す）。(2) 読取りの結果に新しい行の原価 × 初期在庫の合計を出し、Excel の同じ合計と比べられるようにする（出所: 同じ lane の Plan Review round 3。Excel の CSV の保存か `TEXT` の形式で表示の桁に丸まった原価・`m` の初期在庫は正しい形の数で、行の検査では止められない。手順書の流れ 1 の手順 4 が今は置き換える前に全部の行で元の値と比べる）。
- **PR #216 の merge の後の follow-up（原価を直しに行く導線・廃番の商品を詰め替えの検索に含める）**（owner の決定 2026-11-14、repo 外の回答台帳 TD-684・TD-686〜TD-688: どちらも #216 の中で直さず、#216 の merge の後の別の lane にする。起票はこの項目の外）: (ii) 詰め替え・切り分けの保存の後に、先の商品の原価を使い手が直しに行ける導線（保存の後のボタンか、その場の dialog）。アプリが原価を自動で書くことはしない（TD-684・TD-687）。(iv) 詰め替えの商品の追加欄の検索に廃番の商品を含める（廃番の商品を 1 つに詰めてセットで売る売り方を妨げない。出所は PR #216 の AI の review、owner の決定 TD-686・TD-688）。#216 の packet の (i)〜(iv) の決定のうち、残りの (i) 画面の置き場と語（独立の画面「詰め替え・切り分け」、TD-683）と (iii) 1 つの記録の明細の数（元も先も複数行、TD-685）は #216 の今のままで、(ii)（原価を動かさない）と (iv)（廃番を含めない）も #216 の中では今のまま。(ii) の導線はデザインの刷新の入力の「L3 のまとめ回（2026-11-14）の所感をデザインの刷新の入力にする」の (e) からも指す。
- **画面をつなぐ（v1.0 の前）**。画面は下絵から移した物に替わった（[D-200](decision-log.md)）。次に、画面の中身を JSX に書き替え終えてから、組ごとの PR で本物のデータへつなぐ。全部つないだら、[関門 20](Plans.md#導入の前の関門)で UI 全体を調整し、確認する（D-196）。
  - つなぐ PR で守ること:
    - 商品を名で引く所は、その画面を開ける PR が、商品そのものか商品のキー（`product_code`）に替える。キーは送り返すだけで、描かない。番号は `jan_code` と `instore_code` を出す（[40](function-design/40-cmd-product.md)）。つなぐ PR ごとに、キーが画面に出ていないことを確かめる。
    - 書く所は、[52](function-design/52-ui-write.md) の `send` を使う。確認の窓を通る物と、続けて打つ物は、52 の「ほかの画面が使うとき」の直しを、その PR が入れる。
    - 「今日」と「2026」を直に書いてある所は、日付の関数に替える。
    - 直した所に残す「取り消す」は、[52](function-design/52-ui-write.md) の UI-WRITE-D8 の形にする。棚卸しをつなぐ PR は、数の取り消しも足す（`cancel_stock_count`）。保存に失敗した後に、キーボードで別の商品へ移ってから「もう一度保存」を押しても、その商品に入らないことを試験に入れる。紙に控えた数を後で打つ人のために、打つ前に、その商品の今日の出入りを見せる（D-203）。商品の画面の「在庫数を直す」の側は、右の面の「最近の動き」を出す PR が受け持つ。レジ合わせと値札の画面（L3c）は、値札の「替えた」の取り消しを足す。
    - 数の欄は、`shared.ts` の `amount` で読み、返る訳を欄の下に出す（[52](function-design/52-ui-write.md) の UI-WRITE-D7）。仕入れの原価と売価、登録の原価と売価、CSV、売価の一括変更、設定、棚に戻す数は、まだ数字だけを拾って読むので、83.33円が 8333円になる。棚卸しと仕入れの数の欄は、読めない字に訳を出さない。欄を離れると、棚卸しは記録した数に戻り、仕入れは空になって、前に打った数を失う。どちらも、その画面をつなぐ PR が直す。
    - 備考・処分価格・知らせる数をつなぐ PR は、書いた値で比べて「取り消す」を出す。備考に「なし」と書いたときと、部門の決まりが後で変わったときに、表に出した前の値と違う値へ戻さない。
    - 変えた契約は新しい試験に移し、役目を終えた下絵との比べと見本を消す。許す違いの一覧を増やし続けない。
    - file を選ぶ plugin の JS の側は外してある。使う組をつなぐ PR で足し直す（D-030）。
    - つなぐ組の BIZ・CMD・IO・DB の設計書から、消した画面の説明を取り除く。業務の決まりは残す。
    - 復元で消えた商品の一覧（`missing_products`）を、復元の前の値と同じキーで、まとめて 1 回で入れ直す（TD-1927 の 10。`create_product` の `reregister`。2 回目は断られる）。入れ直す行と入れない行を 1 回で決める command は、復元をつなぐ PR の次の PR が作る。入口のボタンの名前と案内の文、済んだことをどう知らせるかは、そのときに owner が見て決める（TD-1287）。同じ PR で、文を 3 つ直す（PR #453 の審査の残り）: [71](function-design/71-mnt-backup.md) の MNT-01-D14 の Guarantee range に「一覧に載らなかった商品は、通常の登録で入れ直す」を足し、「同じ復元で消えた商品の頭が 24」の「同じ復元で」を取る。`mnt/restore_product_tests.rs` の `test_restore_missing_req901_number_shared_by_two_products_goes_to_neither` の comment の「復元の前に読めた物で」を、「71 §71.7 手順 6a の 2 で数える番号で」にする。
    - D-207 の 6。確認の窓の一覧を要求に載せる。決めた一覧と答えは、保存できたと分かるまで消さない（返事を待つ間に消すと、失敗した後に窓からやり直しになる）。
    - 確認の窓が出る画面を初めて開ける PR は、窓のボタンを素早く 2 回押し、WebView2 でも 2 回目が捨てられることを Windows で見る（D-215）。
  - 売価の一括変更で、決めた後に行を外しても結果が残る。取り消すと、外した行まで戻る（D-215 の範囲の外）。
  - バックアップの画面の見え方 3 つ（TD-1986。とった成功を、とった行に出す。右の面の題と行を、言葉の途中で折らない。「はがしてください」に、登録し直して貼り替える道を足す）。
  - 守りの一覧（下の表の file 名）は、repo の外の `.local/reports/ui-port/` にある。つなぐ計画は、受け持つ行を 1 件ずつ AC にする。旧レジを消す前に書いたので、今は無い欄や設定に依る行は、今の仕様で書き直してから使う。当たるのは、`guards-shell.md` の 11、`guards-products.md` の f・g、`guards-sales.md` の売上の CSV の行だ。`guards-shell.md` は組をまたぐので、行ごとに入れる PR を次のように決めてある。
    - 1〜13（控えから戻す）で残るのは 4 つ。9 は関門 22（[復元の後の在庫](#restore-stock-baseline)）、10 と 12 は消えた商品を入れ直す PR、11 は Square の L8。
    - 17（USB メモリに写す）は[USB メモリの画面](#offsite-screen)、28（とれていないと知らせる。バックアップの画面を開いたままのときも）はホームをつなぐ PR。
    - 26（打ちかけのまま × で閉じる）は、登録と仕入れをつなぐ PR。
    - 自動の回は裏側が動かす。画面は、始めない・止めない・待たない（`guards-shell.md` の 3・6・18 と D-153 の (8) の、自動の回の部分）。控えを選んだらすぐ `inspect_backup` を呼ぶ。
    - 21・22（データを開けないとき）は枠、23〜25（ホームと印刷）はホーム・売上・紙をつなぐ PR。
    - 30（在庫数を記録に合わせる）は下絵に場面が無いので、場面を足すかを先に決める。
  - つなぐ順。足りるものと足りないものは 2026-12-23 に調べたので、起票のときに `src/lib/bindings.ts` と照らし直す。足りないものは、店に配る版の前に埋める。

    | 順 | 組 | 足りるもの | 足りないもの | 足りない間の見せ方 | 守りの一覧 |
    |---|---|---|---|---|---|
    | 2 | 登録 | 商品の作成と変更、番号の照会 | 名前・大きさ・色の列、備考、処分価格、ばらす相手、知らせる数 | 欄を出さない | `guards-products.md` |
    | 2 | 仕入れ | 下書きの 5 つ、`listReceivings`・`getReceivingRecord` | 今回だけ安い、値札の印 | 数がまだの行があるときは「在庫に入れる」を押せない（[D-250](decision-log.md)） | `guards-receiving.md` |
    | 3 | 商品の操作の残り（売価・在庫数・廃棄・廃番は、[52](function-design/52-ui-write.md) でつないだ） | ばらす（`createTransfer`） | 備考、処分価格、商品ごとの知らせる数、ばらす相手。値札の印はレジ合わせの画面（L3c） | 出さない | `guards-products.md`・`guards-sales.md` |
    | 3 | 履歴・売価 | `listStockHistory`・`reviseProductPrice` | 途中のリストの保存 | 閉じるときに、消えると伝える | `guards-history.md`・`guards-products.md` |
    | 3 | まとめて・CSV | 表の登録と結果の確認、CSV の読取り | 備考、打ちかけの保存、近い名前の候補 | 備考を出さない | `guards-products.md` |
    | 4 | 棚卸しと紙 | 棚卸しの全部、`listReceivings`・`listDisposals` | 今日売れた数。終えるときに基準日を選ぶ所と、翌年に払う箱も数える案内（下絵に無い）。終えた棚卸しを戻す command（TD-1758）。数の保存の返事が届かなかった後の見せ方（「残りをまとめて 0 にする」で 0 にした件数が、確認の窓の件数より少ないことがある） | 売れた数と「戻す」は出さない。基準日と案内が付くまで「終える」を押せない | `guards-stocktake.md` |
    | 5 | 設定。1 つずつ別の PR にする | 設定の読み書き。バックアップの決まりは入れた（[D-221](decision-log.md)） | 文字の大きさ（TD-1739・1740。見せ方の直し D-220 の後）、部門ごとの知らせ方（部門の表に 2 列。商品の一覧の計画の後。「おまかせ」は L6）、部門を消す・足す（消した印の列と command。その後）、日付つきの税率（L7） | 「まだ使えません」 | `guards-shell.md` |
    | 6 | 売上・レジ | なし | 会計を読む・直す、接続、印刷の記録、在庫の詳細の「最後に売れた日」（L7） | 「まだ使えません」 | `guards-sales.md`、[ADR](adr/2026-12-18-square-register.md) の L1〜L8 |
    | 7 | 枠とホーム | 上を集める | × で閉じるときの窓（下絵に無い） | つなぐ計画で決める | `guards-shell.md` |
  - <a id="offsite-screen"></a>**USB メモリを、写す先に決める操作と、写したかの表示**（店に配る版の後に入れる。先に Google ドライブの同期で始める。owner の決定、repo 外の回答台帳 TD-1976 の 13）。バックアップから戻す画面（[51](function-design/51-ui-restore.md)）は、USB メモリの物を一覧に出して戻すところまでで、写す先を決めず、写したかも言わない。それまで、画面から写す先を決める所は無い。決めてあるパソコンでは、裏側の時計が今までどおり写す。守ること（出所は AI の審査。code を読んで、起きうると確かめた列）:
    - **押した USB メモリにだけ書く。** 今の `prepare_offsite_medium` は path を受け取り、その drive に今差さっている物を登録する。起きる列: 新しいパソコンに USB メモリ A を差し、画面に A が出る → A を抜き、前のパソコンで 30 本たまった B を同じ口に差す → A のつもりで押す → B が登録され、新しい 1 本が写り、B のいちばん古い 1 本が掃除で消える。画面が見せた物の `medium_id`（USB メモリの目印に在る）を要求に入れ、裏側が、書き始める前に同じ物かを確かめる。違えば何も書かず、画面は読み直す。目印がまだ無い USB メモリを初めて用意するときの形は、起票で決める。
    - **2 本目も登録できる。** 店は 2 本を入れ替えて使う（D-114 の型 C）。起きる列: 新しいパソコンで 1 本目を登録する → 次の訪問で 2 本目に差し替える → `get_offsite_backup_status` の `prepared` は、1 本でも登録が在れば真なので、「決めていないときだけボタンを出す」形だと、2 本目を登録する所が無く、写らないまま過ぎる。差してある物が登録済みかは `attached` で見分け、ボタンは、戻した結果の面でなく、いつでも開ける所に置く。
    - **USB メモリに前から在る物を、USB メモリから読んで確かめられる。** 一覧の行は、同じ名の物がこのパソコンにも在ると、このパソコンの物を確かめる（51 の UI-RST-D2）。パソコンに 30 日残る（71 の MNT-01-D3）ので、入れ替えて差した USB メモリの物を読む機会が、ほとんど無い。USB メモリの物の path を直に `inspect_backup` へ渡して見せ、71 §71.13 の「短い確かめ」に足す。
    - **「写しました」は、裏側の写した記録で言う。** USB メモリに同じ名の物が在るかでは決めない。起きる列 1: 前のパソコンが作った同じ名の別の物が USB メモリに在る → 新しい 1 本は、上書きしない決まりで写らない → 名だけを見ると「写しました」になる。起きる列 2: 戻した後の 1 本が出来た後、USB メモリを差す前に「今すぐバックアップ」を押す → 写るのは新しいほうだけ → 前の 1 本の名を待つと、いつまでも「まだ」のままになる。裏側は、写した物の名・USB メモリ・照合の値を 1 組だけ持つ（`OffsiteCopyRecord`）が、画面へは時刻と札の名しか返していない。
    - **登録し直した後に写った 1 本を、USB メモリの側で確かめられる。** 起きる列: 新しいパソコンに戻す → USB メモリを登録し直す → 写った 1 本は、同じ名の物がこのパソコンにも在るので、一覧の行を押すと、このパソコンの物を確かめる（51 の UI-RST-D2）→ USB メモリの物がこわれていても気づかない。写す操作を入れる PR が、USB メモリの物の path を直に `inspect_backup` へ渡して見せ、[71](function-design/71-mnt-backup.md) §71.13 の「本番の復元」の合格に足す。
    - **30 本で足りるかを決める。** 1 日 2 本とるようになった（[D-221](decision-log.md)）ので、USB メモリに残る 30 本は、約 15 営業日ぶんになる。
    - **USB メモリの状態を読めなくても、パソコンの中のバックアップの成功と失敗は出す。** 2 つを 1 度に読んで、片方の失敗で両方の表示を止めない。
    - **新しいパソコンで戻した後に、登録を促す。** 登録の記録は前のパソコンの中に在るので、戻しても付いて来ない。起きる列: パソコンが壊れる → 新しいパソコンで、USB メモリから戻す → USB メモリは差したまま → 1 本も写らない → 2 台目も失うと、戻した日より後が無い。促すのは、戻した後の 1 本が出来てから（[71](function-design/71-mnt-backup.md) の MNT-01-D17）。先に登録すると、起動のときに出来た空の 1 本が最新として写る。
    - USB メモリを用意する文と、札の名に残る「控え」を「バックアップ」に直す（TD-1926）。保存先を変えられるようにするときは、戻したデータに、前のパソコンの保存先が入って来る件を一緒に決める。
  - 候補（TD-1263）: DB と既定のバックアップの保存場所を1画面で確認できるようにする。
  - 在庫から外す品（TD-852）はアプリで廃番にする。レジには登録が残り、読めば前の登録で売れること、廃番の品も売り手の判断で部門と金額で売れることを注記する。廃番・在庫から外す操作の導線と、廃番を含む登録済みの全商品を棚卸しの母集団とする決まり（[35](function-design/35-biz-stocktake-service.md) §20.3）との関係を刷新で決める（TD-1253）。
  - 2026-11-17 の owner の方針（repo 外の回答台帳 TD-785）: エラー・案内の文を刷新の一環で一挙に見直す。形は分類を頭に出す。分類の名は既にある `error_type` を使う（番号のエラーコードの体系まで作るかは刷新の lane で決める）。
- **導入に効くかもしれないもの（関門に載せない）**（出所: 2026-10-27 の取りこぼしの洗い出し〈repo の外〉。関門に足すかは owner が選ぶ。中身は各項目）: (1) 2026-10-21 の店主の答えを受けた判断（問い Q-093 は「一括価格改定の運用支援 3 点」、Q-094 は JAN の別名で、作らないと決めた〈TD-1927〉、Q-096 は「商品の品番の検索」、Q-098 は「原価の lane（C）」の 2026-10-20 の決定）。(2) 評価方法の届出（repo 外の回答台帳の問い Q-099。店主の答えは「分からない」）。(3) 商品ごとの最低限の在庫数（repo 外の回答台帳の問い Q-103）。(4) 更新・migration の前の保全（D-114 の Revisit）→ 関門 3 の残りへ移った（TD-674・TD-679。「backup に、PC の外のコピーと復元の実証が運用として設計されていない」の「導入の前の関門」の段の (2)）。(5) 注文先の軸（「取引先の意味（D-075 (6)「suppliers = メーカー/ブランド、問屋は持たない」）の見直し」、問い Q-104〈TD-731〉。Q-095 は回答済み。軸を入れる前の入庫記録は後から埋まらない）。(6) 店が導入の後も紙で要るもの（[project-memory](project-memory.md) の締めの紙の行。日報と月次は [D-194](adr/2026-12-18-square-register.md) の L7、業務記録の印刷は [65](function-design/65-inventory-record-traceability.md) TRACE-D8 と「入出庫履歴の完成形 runway 残余」）。
- **起点の後の migration を足す lane の義務**（PR #170 の Final Review の Claude 側 O3、2026-10-18）: 22 のその migration の節に、前の版へ戻すときに 22 §16 の回復の手順を使えるか（使えないなら理由と代わりの扱い）を書く。無いと、その migration を含む版から手順書の流れ 5 の 2 で戻せない（DB を戻さず修正版で前へ進むだけになる）。
- CSV 出力・印刷の実挙動確認（owner run 3 原文「まともにテストしたことがない」「印刷は中身を作っていない」）: end-to-end で叩いて紙面 / 出力 file の実態を証跡化してから要否を裁定 → 2026-10-17: 日次の印刷は作ると決めた（D-120）。日報と月次の紙は [D-194](adr/2026-12-18-square-register.md) の L7 で作り直す。商品 CSV の書出しの実挙動確認は残る。
- **`.codex/` に残る旧い path を、今の環境に直す**（owner の決定、repo 外の回答台帳 TD-607〜609・TD-637）: `.codex/README.md`・`.codex/bin/codex-inventory`・`codex-inventory-bar` が、作り直す前の home と旧い checkout を指している。`codex-inventory` は使い続けるので直す。Windows の Codex Desktop は使わないので、その項目は消すかを起票で決める。`.codex/bin/read-safe-file.sh` の許可の一覧からは、消えた `components.json` を外す。[DEV_SETUP_CHECKLIST](DEV_SETUP_CHECKLIST.md) §3.3 の旧い path は `scripts/tests/codex-safe-wrappers.test.sh` の T13 が固定しているので、一緒に直す。安全の境界なので packet の経路で行い、review は Codex 2 本にする（TD-609）。
- <a id="instore-code-d188"></a>**店内コード（[D-214](decision-log.md)、関門 21）**。店内コードは JAN の無い商品だけに付く。残りは次の 2 つ。

| 後続・Risk見込み | 実装の入口・試験 |
|---|---|
| 棚卸しで数える商品の選択（R3） | 番号だけで数える商品を決めると、同じ JAN の赤と青を取り違える（TD-1748）。番号から候補を出して選ぶ動きを、棚卸しの画面をつなぐときに `lookup_product_number` で作る。候補を選ばずに次を読んだとき、番号が前の番号の後ろにつながらないようにする。欄を空にするか、文字を選んでおくかは、画面をつなぐ計画で決める。参考の実装と試験は PR #395 の `1c079b32`（`biz/stocktake_service.rs`・`features/stocktake/StocktakePage.tsx`）と、棚卸しの説明を直した `79d5ee1b`（branch `keep/instore-code-sales-final-r2`）。候補の選択・品名 1 件・直リンク・取消と、途中で候補が変わったときを試す。 |
| 店内コードの紙とラベル（R3、[D-194](adr/2026-12-18-square-register.md) の L9） | 刷るのは JAN の無い品だけ（O1）。店の用紙は 60265 と 31297 で、用紙と刷り始める面を選べるようにする（TD-1514・1517）。使いかけの用紙の扱いは TD-1528 で決めた。試し刷りには新しい紙を使う。印刷する品の選び方で決まっているのは、ページを移っても選択を残すこと、Shift で広げた範囲は縮められること、選択を変えたら前の照合の結果を消すことだ（TD-1499・1501・1502 (1)・1505 (2)・1545・1546）。行を押す操作と、検索条件を変えたときや別のページで選び直したときに前の選択を残すかは、新しい画面で決める。紙に出す条件は [SPEC-SQ-D2](adr/2026-12-18-square-register.md) が持つ。参考の実装と試験は PR #397 の `5aa02465` と、選んでいない品まで刷る誤りなどを直した続きの `05abdc5d`（branch `keep/instore-code-paper-final-r1`。最後の commit は審査を受けていない）。`features/products/paper/` と `features/daily-sales/hooks/usePrintFlow.ts`、同じ branch の設計書の 67 §67.12a（用紙の寸法とバーの余白・線の幅）と 50 §50.6（選び方）を見る（50 §50.6 と試験には、上のまだ決めていない操作も入っている）。決まっていないこと: (1) 31297 は幅 20 mm で、規格の最小のバーコード（29.8 mm）が入らない。縮める・バーコード無し・使わないのどれにするかは、刷った片を見て owner が決める。(2) 60265 で長い品名の末尾が切れてよいか（計算では全角約 11 字まで、未実測）。(3) WebView2 が実寸で刷れるか。残っている誤り: 一覧から消えて選択から外れた品が、また現れた後に Shift の範囲を縮めると、選択に戻る。`keepOnlyVisible` の誤りなので、この設定は移さない。 |

旧レジのために決めた確かめから、次の観点を引き継ぐ。Square での操作と合否はまだ決まっていない。[ADR](adr/2026-12-18-square-register.md) の P1 と O1 の結果を受けて、L13 で決める。

- 売上を取り消して取り込み直した後に、品をもう一度選ばせるか。
- 紙の番号を初めて読んでから取り消すまでに、次がそろうか。
  - 新規の案内が出て、登録できる。
  - 取り消しても、売上が残らない。
  - 読み直すと、登録した単価が出る。
  - もう一度取り消した後に、開いた取引が残らない。

[D-194](adr/2026-12-18-square-register.md) の D2・D11 で、欠けた色の販売を残る同じ JAN の品に自動で付けない。

- 同じ JAN の色違いを足すとき、売価・税率の差を知らせるか（TD-554）は利用後の見直し候補。
- <a id="restore-stock-baseline"></a>**復元の後の在庫を順に関わらず合わせる仕組みと、復元で消えた記録の洗い出しと入れ直し**（関門 22〈owner の決定 2026-12-15、repo 外の回答台帳 TD-1495〉。次の lane。R4 見込み〈在庫の数を変える。起票で決める〉。出所: owner の決定 2026-12-11、repo 外の回答台帳 TD-1289・TD-1290・TD-1297）:
  - (1) 復元後の在庫（TD-1289）。[D-194](adr/2026-12-18-square-register.md) の D11・L8 で、復元前に読めた保存期間内の会計原本を保ち、店舗・会計・行・版と、どの増減が既に効いたかを照らす。登録し直す前に読んだ明細も対象にし、別の品に付いたときは元の増減を戻す。前の在庫が 10 個で未反映の販売が 1 個なら、前の値からは一度引く。実物を数えて 9 個と入れたなら、数える前の販売を重ねて引かない。前後や元の記録が不明なら D6・D7 に従い、全件を引き直さない。訂正・取消・同じ控えの戻し直しと在庫の再計算（D-118）を X73〜X87 で試す。復元の前に要再確認だった品は、初期在庫の欄を空で開き、ありうる幅を見せて、数えた数を入れてもらう（TD-1506 (2)・TD-1507）。在庫の判定は今、`stock_ledger` の `judge` と、棚卸しの評価（`complete_stocktake` の完了条件・評価数量・差異）に分かれている。決まりを替えるときは、同じ判定を使い、在庫の数・幅・理由を一緒に試す。
  - (2) 復元で消えた記録の洗い出しと入れ直し（TD-1290。owner の決定 2026-12-11、repo 外の回答台帳 TD-1297）: 会計原本は (1) で守る。店の訂正など控えの後に入力した内容は元の DB と照らす（復元が読める時点は 71 §71.7 手順 2a）。種類を絞らず、控えより後の記録の全種類を、復元の前の DB と戻した DB の操作ログの差分から洗い出し、「これをしていました。復元で消えたので、この作業をしてください」と、「復元の後に直す品」の一覧で促す。候補: 入荷・廃棄、詰め替え・切り分け（D-143）、棚卸しの数、取引先の改名・まとめ・まとめの取り消し（`supplier_rename`・`partner_merge`・`partner_merge_undo`）、商品の修正。起票で最初に確かめること: 操作ログに全種類が残っているか（足りない種類は、その lane でログに足す）。起票で決める: 残す記録の欄、持つ場所、入れ直しを画面がどこまで手伝うか。見せ方は 2 段（owner の決定 2026-12-11、repo 外の回答台帳 TD-1293〜1295）: 復元の最終確認で、消える記録を種類ごとの件数と日付で見せ、復元の後は一覧に 1 件ずつ並べて入れ直しを促す。自動では入れ直さない（復元は今の DB に何かがあるときにするので、直したい物まで戻しうる）。復元の前の DB を読めないときは、読めなかったので出せないと言う。一覧は、項目から開いた入力の画面で保存したら自動で済みにし、それ以外（ふだんの画面から入れた・入れ直さない）は使う人が「入れ直した」「入れ直さない」で済みにする。済んだ項目は消さずに「済み」として下に残し、「N 件中 M 件済み」を出す（①の品の項目の「直し終わると消える」をそろえるかも起票で決める）。ご褒美や動きの演出は入れない。入れ直した記録を後で取り消したときに項目を戻すか、入力の画面が中身を入れた状態で開けるかも起票で確かめる。あわせて、バックアップの画面の説明の最後に「戻すと、控えを取った後の訂正などが消えます。何を入れ直すかは、戻すときに一覧で出します。」の 1 行を足す（言い回しは画面と合わせて決める）。
- **商品の品番の検索**（repo 外の回答台帳 TD-340・TD-341、2026-10-20）: 品番の欄（`maker_code`）は 1 欄・非一意のままでよい。検索で全角半角・大文字小文字・ハイフン・空白・`#` の揺れを吸収し、空白区切りの複数語を AND にする案（migration なしの見込み、未実測。SPEC-PRV-D2 とテストの同期）。`#` の後ろを色番として切り出さない（メーカーで意味が違う）。商品一覧に品番の列が無い（UI を整えるターンの材料）。欄の名前を問屋の品番も入れてよいと分かる名前にするか（repo 外の回答台帳の問い Q-096 の答えを入力に。2026-10-21 に店主の答えがあり、判断待ち）。
- **日報の切替と月次の受入**。切替日は店主確認を待つ。[関門 12](Plans.md#導入の前の関門) と [D-194](adr/2026-12-18-square-register.md) を使う。
  - レジ締め時の確認に使っている Excel 貼付け・印刷は、アプリで丸ごと置き換えるつもり（owner 2026-09-16。2026-08-01 には、置き換えられるかは使い手次第とも述べた）。日報の印刷機能はあってもよい。紙はやめていく方針だが、目の悪さもあって紙のほうが見やすい場面がある（owner 2026-09-19）。
- **workflow の軽量化 3 段**: 発注の構造化と発注前検査 → Amendment の影響別扱い → 重複文書の統合、を別々の変更で進める（㉗ の dogfood 所見起源、owner disposition 2026-09-22）。1 段目のうち script・schema を伴わない文書だけの部分（普通の一日の操作列・Writer 停止時の規則・問い合わせの行き先）は完了（PR #90、2026-09-22 merge）。~~1 段目の残り（発注 schema〈WriterOrderV1〉・発注前検査の script）~~ → 閉じた（2026-10-08 整理: 発注は repo 外〈`.local/`〉の雛形と checklist で運用し、今の workflow で問題が起きていない。repo 外の回答台帳 TD-189 で「開発の進め方」の項目は優先を一段下げた）。2 段目（Amendment の影響別扱い）は未着手。3 段目（重複文書の統合）は入口の分を完了（PR #117、2026-09-28 merge: `CLAUDE.md` と `AGENTS.md` の重複、薄い wrapper の Skill・rules・commands、project-profile の重複した節を削り、`pr-review-prompt` template は `docs/code_review.md` へ統合済みで PR4 での移入は要らない）。`docs/TOOLING_SKILL_COMMANDS.md` の DEV_SETUP への吸収（監査 P12）は未割当。 3 段目は PR4（PR #128、2026-09-30 merge）が `docs/DEV_WORKFLOW.md` の重複（Design Phase の列挙・Contract Audit・Impact Review Lenses の表・問い合わせの行き先の表）と template の契約の 4 節を統合した。1 段目の残りと 2 段目は PR4 の非目的のまま（前者は監査 §3.S が delete と判定した Codex Writer 時代の対策、後者は helper の Amendments の扱いに及ぶ）。
- **AGENT_OPERATING_MANUAL の全面的な縮約と agent-guidance の統合**（ハーネス刷新 PR2 の非目的、別 PR）: 残す節の書き直し・節番号の振り直し（PR #113 で §3.1・§3.2・§3.4・§5.5・§5.7 が欠番）・§5.2 と §5.3 の整理と、`docs/agent-guidance/` の `shared.md` の README への統合。
- **backup に、PC の外のコピーと復元の実証が運用として設計されていない**: `docs/function-design/71-mnt-backup.md` は `VACUUM INTO`・自動 backup・保持日数での掃除・復元の退避と巻き戻しを持つが、保存先は同じ PC。店の PC は laptop 1 台で、故障・盗難で台帳と履歴を同時に失う。v1.0 の前に必須: PC を失っても残るコピー（取り外せる外部媒体を別の場所に保管する方式が初期案）、ファイル存在と使える backup の区別（作成途中を成功世代に入れない、外部コピーの照合）、ローカル成功と PC 外の保全成功を分けた表示、復元の予行演習、更新・migration は必要な保全に成功しなければ開始しない。既存の「バックアップ保存先の UNC / ネットワークパス対応」entry（保留）とは別の項目として起票する。起源: 2026-09-22 の外部設計相談（owner 実施）で指摘、Coordinator が現物で確認。
  - 着手（2026-10-07）: design lane（D-114、owner 決定 TD-190 の Q4「外付けの保存先へ自動で書き、確かめて画面に出す」）。本項のうち、PC を失っても残るコピー（USB メモリへ自動で写す）・file 存在と使える backup の区別（作業名 → 確かめ → 正式名、読み戻しの照合）・PC の中と PC の外の成功を分けた表示・復元の予行演習の手順を設計した。運用の型は C（2 本の入れ替え、owner 決定 2026-10-08、D-114）。runtime は後続の lane（design の merge の後に起票）。更新・migration の前の保全（D-114 の Revisit）の決定は下の導入の前の関門の (2)。着手の時点では、MSI の手順書（`docs/msi-distribution-runbook.md` の流れ 3）が、更新の前に今の版で手動の backup を作り PC の外へ写す手順を持ち、アプリは保全の成否で更新を止めなかった（今の振舞いは下の (2) の MNT-03-D26）。手順書の流れ 3 の手順 4 に、更新の前の backup は媒体の `InventoryBackup\` の外に置くと書いた（2026-10-23、PC の外の控えの runtime の起票の commit。71 §71.11.7）。
  - 導入の前の関門（[Plans の導入の前の関門](Plans.md#導入の前の関門)、repo 外の回答台帳 TD-345、2026-10-20）: 他の機能の前提ではなく、導入の直前（店でアプリに本物のデータが溜まり始める前）まででよい（外の控えの USB は用意済み、TD-346）。2026-10-20 に足した 3 点と更新・migration の前の保全は、関門 3 の残りの調べ（AI の調べ、2026-11-13、repo 外）の後に owner が決めた（repo 外の回答台帳 TD-672〜TD-675・TD-679・TD-690、2026-11-20 の TD-841〜TD-844。まとめは D-162）: (1) PC の中の backup の保持は 30 日にする（71 MNT-01-D3。TD-1975 が TD-673 の A を替えた）。(2) 更新・migration の前の保全: アプリが migration の前に控えを作り、作れなければ止める lane は済み（[22](function-design/22-mnt-migration.md) §25 の MNT-03-D26）。残るのは、店の人が流せる更新の手順（owner がいなくても更新できるように）を作る lane（TD-674・TD-679）。更新の手順は控えの lane とは別の lane（TD-932。管理者の復旧の手順〈[22](function-design/22-mnt-migration.md) §16「回復」〉で戻すのは起動が作った更新の前の控えを既定にする、も更新の手順の lane が持つ。アプリの中に手順を作る・画面に tips を出す案は下の「L3 のまとめ回（2026-11-14）の所感をデザインの刷新の入力にする」の (h)）。理想はアプリが自分で更新を入れる自動更新で、これは別の設計の問い（保留の「アプリの自動更新（updater）」）。どちらも導入の前のまま（TD-843）。(3) 復元の通しの演習（71 §71.13）は初期投入の予行（[initial-load-runbook.md](initial-load-runbook.md) の流れ 2）の data で、開発用の Windows の data folder を退避して同じ PC で戻し、合格は「戻す前に控えた数と合う」。関門 12 の受入とは別の日でよい（TD-842。TD-675 の「同じ日」を改めた）。PC の入れ替え・故障の時の引越しの手順書も作る（TD-675）。残り: (2) の更新の手順の lane。(3) の手順書は入った（owner の決定 D-174）: 通しの演習は [initial-load-runbook.md の「復元の通しの演習」](initial-load-runbook.md#復元の通しの演習)、PC の入れ替えと DB の外の物の扱いは [msi-distribution-runbook.md の流れ 6](msi-distribution-runbook.md#流れ-6-pc-を入れ替える)。演習そのものは owner が導入の前に流す（71 §71.13 の「いつ」）。
  - 設計: PR #155（2026-10-23 merge、D-114）で済み。D-114 の設計が扱うのは、PC の外の控え（runtime は下の「PC の外の控えの runtime」）と、新しい PC で媒体の控えから戻す手順（71 §71.13 の本番の復元）まで。PC の中の保持日数と日付での掃除（71 MNT-01-D3）は D-114 で変えていない（上の (1)）。更新・migration の前の保全（D-114 の Revisit）は上の (2)。
  - 控えの置き場をクラウドにも広げる（owner の決定 2026-12-18、repo 外の回答台帳 TD-1569・TD-1575）: 関門 3 の作業として扱う。まだ起票していない。配る版では、これが PC の外の控えになる（TD-1976 の 13）。店へ入れる前に、開発用の Windows で、[71](function-design/71-mnt-backup.md) §71.13 の Google ドライブの形を通し、同期を入れる手順（どのアカウントか、隠れた folder を入れられるか）を手順書に書く。
- **PC の外の控えの runtime** の残りの申し送り（本体の (a)・(b) は #190・#194 で済んだ）:
  - (a) の申し送り（出所: PR #190 の Final Review・closure の裁定〈AI の review〉と Windows native L3〈owner、2026-11-02、PR #190 の issuecomment-6574270497〉。どれも merge を止めない follow-up。自動の確認の失敗の文は下の「自動 backup の確認の失敗で原因を名指す」）: (2) `mnt::restore` の test の Windows の分岐の source の検査が、括弧と引数の区切りを手書きで解析している。既にある依存の `syn` に置き換える（Codex P3-5。今は正しく、mutant 3 種が red）。(3) [71](function-design/71-mnt-backup.md) §71.3 の「ASCII かの確認」を「数字かの確認」と書く（任意）。(4) 保存先を USB メモリなどへ変えた後、既定の保存先（アプリの既定の folder）へ戻す手段が画面に無い（L3 の片付けは既定の folder を選び直した）。
  - (b) の残り（出所: 先の日付の backup の lane の起票の調べ〈AI の調べ、2026-11-19〉。owner の確認の前の要件にしない）: 控えの一覧（71 §71.6）は名前の日時の新しい順なので、PC の日付より先の日付の名前の file が先頭に出る（71 MNT-01-D12 は一覧を変えない）。
- **原価 × 数量の式が価格の基準数量を持たない残り（評価額 lane の Q3、owner 2026-09-25「含めず backlog」）**: 長さ商品（cm）で金額が 100 倍になる既知の不整合。(1) 入庫の原価小計・原価合計（式の正本 `32273dc2` の時点で `docs/function-design/21-io-inventory-repo.md:103`）、(2) 廃棄のロス原価と入力画面の合計（同 `:354`）、(3) 棚卸し記録詳細のロス原価（画面が計算、棚卸しの runtime (b) で BIZ から返す形にするのが筋）、(4) 商品フォームの価格欄に「1 m あたり」を出す表示（単位の拡張 lane の m の入力・表示と一緒に）。(1)(2) は仕入れ伝票・廃棄の端数の規則が店に未確認。どれも評価額 lane の前からある誤りで悪化していない（master-tables と 35 §20.5a に既知の不整合として明記）。
  - 設計（2026-10-07、D-113）: (1)(2)(3) は BIZ の共通関数 SPEC-UNIT-D6（行を 1/100 円で四捨五入、合計を円で四捨五入。入庫も同じ〈owner の決定 J3〉、廃棄は TD-023 に合わせて L3 で owner が確かめる）、(4) は UI-01b-D22。(3) を BIZ へ移す lane は単位の runtime の lane と棚卸し ⑤ の起票時に決める。 → 単位の runtime の lane の起票で ⑤ に決めた（2026-10-11。(1)(2)(4) は単位の runtime の lane が実装した〈PR #158〉。残りは (3)）。 ⑤ は D-118 で棚卸しの runtime (b) に置き換わった。
- **店主が書体を読み分けられるか**（関門 20 で確かめる。「デザインの決まり runtime lane B（書体）」の残り）: 画面の書体は Meiryo UI、無ければ BIZ UDPゴシックにする（D-220 の 4。どちらも同梱しない）。文字が欠けたり重なったりしないかは、`docs/plans/2026-12-26-look.md` の AC5 と L3 で見る。残るのは、店主がふだんの距離で数字と似た字を読み分けられるかで、画面の形が決まってから店の PC で見る。読み分けられなければ、00 の書体の節の条件で選び直す（同梱するなら D-030 に従う）。
- **`.claude/settings.json` に `disableSkillShellExecution: true` を入れる**（owner 決定 TD-081、2026-09-29。PR5〈#127〉の G1 で後回しにした follow-up）: skill の body の `!` command（invoke 時に shell を実行する）を設定で止める。今は 0 件で、運用に影響しない。settings は classifier の実行制御（full）で、hook test が監査する（D-099 の残すリスク (1)）。
- **操作ログの掃除の記録「（{cutoff_date}以前）」を実際の境に合わせる**（画面に出る文言の変更。起源: PR #198〈操作ログの保持の lane〉の Plan Review round 3 の P3。保持の lane の前からある食い違いで、同じ lane では直さない）: `log_cleanup` の summary「操作ログを{N}件削除しました（{cutoff_date}以前）」（[72](function-design/72-mnt-log-manager.md) §72.4 の手順 5、`src-tauri/src/mnt/log_manager.rs` の `cleanup_old_logs`、DB_DESIGN の D-5 の「削除の記録」の例）は、cutoff の日の記録も消したと読める。掃除は `created_at` が cutoff の日の 0 時より前の行だけを消すので（[20](function-design/20-io-product-repo.md) §2.8 の `delete_old_logs`）、cutoff の日の記録は残り、72 MNT-02-D1 の「N 日後の日まで残る」と 1 日食い違う。操作ログの画面で店主が cutoff の日の記録は無いと読み違える。文言を「{cutoff_date}より前」にする等（72・DB_DESIGN の例・code を同時に直す）。
  - 同じ所の申し送り（出所: PR #198 の Final Review broad の Claude 側 P3 2 件、2026-10-26 の closeout で記録）: (1) `src-tauri/src/mnt/log_manager.rs` の `cleanup_old_logs` が summary の cutoff を `delete_old_logs` と別に unchecked の日付の引き算で求め直す（2 重の計算で、`today` と `delete_old_logs` の中の `Local::now()` も別の取得。0 時を跨ぐと summary の日付が実際の境と 1 日ずれうる）。上の文言の直しと同じ lane で、`delete_old_logs` が使った cutoff を返して summary に使う形にする。(2) `src-tauri/src/db/system_repo.rs` の `test_delete_old_logs_req902_removes_old` の comment「400日前のログ」が固定日付 `2025-01-01` と合わない（test は正しい。comment だけを直す）。
- **古い先例（archive）を書式の見本にして起きる食い違いの棚卸し**（起源: PR #140 で archive の先例から Amendments を 8 桁で書き、helper が 40 桁しか受けず capture から止まった。owner 2026-10-05「表面化しないだけのケースもありそう」）: 現行の検査（helper・PK・CI）が受ける形と、雛形・正本・checklist が書く形の差を read-only で洗い出す。小さな lane で扱う。
- **並走の本数と共有 file の Ready をずらす規則を正本にする**（起源: 4 lane〈PR #138〜#141〉が `docs/decision-log.md` の末尾を共有し、merge のたびに取込みと closure が要った。owner と合意の方向、2026-10-05）: 並走は 2〜3 本まで、共有 file（`docs/decision-log.md` の末尾など）を触る lane の Ready をずらす。置き場所は `docs/DEV_WORKFLOW.md` の Wave Operation 付近を想定。
- **安全境界の lane の Final Review の Claude 側の枠を共通の正本で決める**（D-127、2026-10-19。起源: docs の棚卸しの lane「進め方と書き方の規則」の Plan Review round 2）: 安全境界（safe wrapper・path traversal・repo の外の参照・execpolicy）の敵対的な検証は Claude の subagent に発注できず（`CLAUDE.md` `## 座組と effort`）、Coordinator の inline の review は fresh context でない。この分野の lane の Claude 側の枠を、座組表（`docs/AGENT_OPERATING_MANUAL.md` `## 座組`）か DEV_WORKFLOW の Double Audit で決める。
- **docs の棚卸し lane 2b「file:行 の検査」**（R3 見込み。起源: repo 外の回答台帳 TD-353〈lane 2 を 2a の書き換えと 2b の検査に分けた〉と PR #183〈2a、2026-10-21 merge〉）: file:行 の引用について、path が在る・行番号が file の行数の内・どの file を指すかが曖昧でない、を `scripts/doc-consistency-check.sh` で検査する（D-125、Plans の lane 2 の文の検査の句）。2a で「lane 2b へ送る」にした workflow の 2 file（`docs/ci.md`・`docs/agent-guidance/merge-evidence.md`）の引用は検査を入れる前に直し、2a で残した行の 3 つの形（library の名前と版を添えた行、この file の「〈commit〉の時点で」と書いた行、変更履歴の表の行）は検査から外す。

### 保留（要望・実需・顕在化待ち）


#### 見た目・UX

- **商品 CSV の取込みエラーを状況と直し方に分けて表示する**。現在は「インポートに失敗しました」の下に `BizError::ImportError` の文をそのまま 1 本出している。実需を見て起票する（出所は 2026-12-12 の owner の決定〈repo 外の回答台帳 TD-1311〉と PR #350 の closure round 3）。

- 廃棄・破損画面にヘッダ備考（任意）がない（入庫には備考あり。owner 所感 2026-09-03。DB 列追加を伴う R3 のため Lane 3〜5 で廃棄・破損画面を触る際に同乗候補、母集団は 35-biz と DB_DESIGN で裁定）
- **商品の一括インポートのプレビューで取り込む行を全部見られるようにする**（owner の所感 2026-11-16、repo 外の回答台帳 TD-737。出所は PR #260 の Windows native の目視で、合成の商品 9,000 件を取り込んだとき。採るかは後で owner が決める）: 初期投入のような数千行でも、取り込まれる行を画面で全部確かめられるようにする案だ。owner の見込みでは、初期投入の外で 100 行を超えることはまず無い。採るなら頁送りか全件の表示で、全行を描くと重いことと合わせて、取込みの画面をつなぐときに決める。
- **棚卸しを終える前の、翌年の分の一覧の行に、入庫の番号を出す**（候補。出所: PR #316 の Final round 1 の Codex の review、comment issuecomment-7373312887。AI の review が出所で、owner の確認の前に Human Gate の必須にしない）: 伝票の日付が無くなり（D-204）、行に出す日は届いた日になる。同じ日・問屋・商品・数量の 2 件は、それでも見分けられず、片方だけの答えを替えられない（終えるときの評価額はどちらでも同じ。違いは、後で片方の入庫を取り消したときの参考の差だけ）。応答に既にある `receiving_record_id` を、行と答えの欄の説明に出す案。棚卸しの画面をつなぐときに owner が決める。

#### 機能・運用

- **商品 CSV の preview で error の行をその場で直す経路**（出所: 原価の lane C の Plan Review round 1 の AI review。owner の確認の前に必須にしない）: 今の preview は行の error を出し、直すには CSV を外で直して選び直す（今の CSV の error の全部に共通）。原価の lane は error の文で直し方を名指すまでにした（[共通規則](function-design/10-common-rules.md) SPEC-UNIT-D10。例: `在庫単位` の `cm` の行は m で入れ、初期在庫の cm の数を 100 で割る）。preview の画面の中で行の値を直して再検証する経路を置くかを、要望が出たら決める。
- **自動 backup の確認の失敗で原因を名指す**（出所: PR #155 の Final Review の AI review。owner の確認の前に必須にしない）: バックアップの画面には、自動でとれていないことと、その文（`get_auto_backup_failure`、[43](function-design/43-cmd-settings-log.md) §43.7）が出る。ほかの画面には出ない。文は、設定を読めないとき以外、空きが無いときも保存先に書けないときも「自動のバックアップをとれませんでした」で、原因と直し方を分けていない。前の画面の Windows native L3（2026-11-02、PR #190 の issuecomment-6574270497）でも、理由と直し方を言わないことを owner が見た（AGENTS の「使い手に押しつけない」）。残りは、原因ごとに直し方を見せること。
- 棚卸しの操作ログ（`stocktake_start`・`stocktake_complete`）に、記録の種類と ID（`record_type`・`record_id`）を持たせるか。実際に要る場面が出たら決める（2026-09-01 の owner の裁定で据置き）。
- ISBN-10の読取りは別件。バーコードの無い本には、ほかの商品と同じく店内コードが付く。
- receipt 添付の follow-up（画像表示・削除・orphan cleanup・共通添付化）。
- 一括価格改定の運用支援 3 点（新売価算出補助・複数行一括確定・改定前入力の長期保持）。 → 2026-10-20 の点検: メーカーの値上げは品名の単位（全色に 1 つの値段）で来る。全色が同じ値段に変わるか（repo 外の回答台帳の問い Q-093。2026-10-21 に店主の答えがあり、判断待ち）が PASS なら、複数行の一括確定を v1.0 に上げる候補。
- 取引先一覧の操作性（検索・sort・paging・bulk rename）。
- バックアップ保存先の UNC / ネットワークパス対応（PR #149 L3 で発見、既存 MNT-01 挙動）: UNC パス指定時 `VACUUM INTO` が「database is locked」で失敗する。対処候補 = ①設定時に UNC を検証して拒否 ②ローカル一時ファイルへ `VACUUM INTO` → 保存先へコピーの 2 段構え ③エラー文言の改善。優先度は店舗運用でネットワーク保存先を使う要望が出るまで低。
- restore 遅延成功の DB log 非依存な起動通知（PR #14 Codex 第 7 round P2-2 起源）: durability 不明で終わった restore が再起動後の reconcile で committed 回復した事実を、UI 起動通知（toast 等）で operator へ渡す強化。二重障害系列（電断 + operation_log 書込みの持続障害）のみで必要になるため優先度低。
- バックアップ一覧の肥大化 UX（保持日数で自然減のため優先度低）。
- **商品ごとの最低限の在庫数**（出所: 店主の答え Q-102〈repo 外の回答台帳 TD-423〉。D-138 の Revisit。owner の確認の前に必須にしない）: 店主は入れた後に時々、限られた商品（1 単位でできることが限られる品）について在庫が最低限要る数に達したかを確かめる。D-138 は今の在庫少の基準（個数の単位と長さの単位の 2 つの値）との比べを状態の欄で見せる。商品ごとに違う数で比べたいかを owner に問う。要るなら、商品の field・商品フォームの欄・`list_low_stock` の判定・商品 CSV の列を足す lane（R3 以上、DB の列）。
- **アプリの自動更新（updater）**（設計の問い。起票はしない。owner の要望 2026-11-13、repo 外の回答台帳 TD-679: Windows や Claude の更新のように、アプリが自分で更新を入れるのが理想）: 今の更新は管理者が MSI を入れる手作業（[msi-distribution-runbook.md](msi-distribution-runbook.md) の流れ 3 の更新の前の backup と流れ 4）。decision-log の D-132（MSI の製品名・upgrade code・`identifier`・installer を MSI だけにする）の Revisit に「updater（自動更新）を入れるとき」があり、これに当たるので、入れるときは D-132 を見直す。前提として決めること: 署名の鍵の管理（更新の file の署名の鍵をどこに置き、誰が持つか）、更新の置き場（公開 repo の GitHub の Releases に置くなら binary が公開になる）、更新を当てる時機（いつ確かめ、いつ入れるか）、migration の前の控え（「backup に、PC の外のコピーと復元の実証が運用として設計されていない」の導入の前の関門の (3)。アプリが migration の前に控えを作り、作れなければ止める lane）が先に要ること。店にはネットワーク（Wi-Fi・LAN）がある（[project-memory](project-memory.md) の `### 在るもの` の行、owner の回答 2026-09-19）が、店の PC が常にインターネットに繋がっているかは未確認。

#### workflow / test / lint / docs

- **PR #216 の merge の後に直す docs と comment**（出所: PR #216 の Final Review・closure の P3 と Coordinator の裁定〈AI の review。PR #216 の issuecomment-6574247044 ほか〉。#216 の branch にある記述なので、merge の後の docs の PR で直す。振舞いに影響なし）: (1) `docs/FUNCTION_DESIGN.md` の UI-16 の索引の行の `D-052-C23` を `D-052-C24` に（今の C23 は D-141 の `productCreateSharedJan`）。(2) decision-log の D-052 に `- Superseded in part by: D-143（C24 = stockTransfer）` の行を足す（#216 が D-052 の Contract 行に書き足した版で C23 が抜けた形を、読み手が辿れるように）。(3) [10](function-design/10-common-rules.md) の入力の上限の表の在庫の行の「在庫を書く所の全部が書く直前に `check_stock_range` を通る」（#216 の版）を、求め直した写しは更新の直前に検査し、初期在庫の INSERT は入口で検証した値を使い同じ TX で求め直す、と時点を分ける（Codex P3）。(4) 同じ 10 の集計の規則の「`apply_stock_change` の今の `checked_add` と同じ扱い」の括弧を削る（同じ関数に `checked_add` は無く、在庫の checked の加算は `stock_ledger` にある。main からある記述。Codex P3）。(5) `docs/FUNCTION_DESIGN.md` の BIZ-02 の索引の行に `create_transfer` を足す（Fable P3）。(6) #216 の movement の種類の鎖の型の限界（新しい variant を match に足しても鎖につながなければ列から漏れうる。F3 の裁定）に D-147 の `ponytail:` comment を足す。→ (1)・(5) は済み（2026-11-17）。
- **`scripts/check-workflow-git.sh` の PK5 の差分の取得の `wait "$!"`（`294ba366` の時点で `scripts/check-workflow-git.sh:155`）は前提に依る**: process substitution で読んだ `git diff` の失敗を `wait "$!"` で拾う形は、loop と `wait` の間に別の background や process substitution が無いことに依存する。そこを触るときはこの前提を崩さない（急がない。PR #123 closure 2〈Fable 5.1〉P3 起源、対応不要の注意）。
- **衝突を解いた版の manual の再利用（観測）**: owner は PR #123 で manual の再利用の条件を緩めなかった（2026-09-29）。D-144（2026-10-27）で、生成物（`docs/function-design/90-traceability.md`・`src/lib/bindings.ts`）の衝突の再生成と、`docs/decision-log.md` の末尾の追記どうしの衝突を union の結果で解いた同期は、manual を使い回せるようになった（[merge-evidence](agent-guidance/merge-evidence.md) MG-D13）。owner は 2026-11-14 に規則を直すと決め（TD-704）、2026-11-15 に、L3 の後の lane の手（同期の衝突の解消と lane の commit）が docs と frontend の test の file の中なら closure の review と owner の承認で使い回す形に決めた（TD-723・TD-724。範囲は TD-706、test の file の根拠は TD-714 で JS の runtime module に入らないこと）。→ 済み（[PR #257](https://github.com/higekiri-w/inventory-system-desktop/pull/257)、D-154）
- Codex exec バッチ発注 + Coordinator 監視の runbook（AGENT_OPERATING_MANUAL に節を足す候補。旧 §5.7〈変則 provenance 監査〉は PR #113 で削除、owner 提案 2026-09-08）: §5.4 / §5.6 は発注書の中身 profile のみで起動機構が未文書化。owner 端末側（`.local/codex-orders/NN-*.md` 発注書、`codex exec -s danger-full-access --ignore-rules -c agents.enabled=false -c model_reasoning_effort=medium "$(<file)" > log 2>&1`、`/tmp/codex-NN` worktree と完了後 detach、session id 明記、`HEAD:branch` push 禁止、報告 1 回契約）と Coordinator 側（30 分 wakeup、log は末尾 tail のみ、完了判定 = 最終報告 block、完了時の自動後続 = origin tip と END_HEAD_SHA 照合 → PR body 転記 → Sonnet 一次 → 裁定 → L3 依頼）を 2 役 1 本で。同時に DEV_WORKFLOW の L1 手順へ「L1 full（任意、merge の条件でない。D-100）は 1 worktree 1 run（並走すると開始時 TREE_STATE=DIRTY でその run の結果が無効、2026-09-08 実発生）」を 1 行
- Workflow 自走化 第 3 層（自走ドライバ）: 単一エントリポイントが状態ファイル群から次の dependency-ready フェーズを決定 → 実行 → gate 通過で状態更新、を人間ゲートに当たるまでループする構想。前提 = 第 2 層完了、3 層構想の経緯は第 2 層着手時の Design Phase で decision-log / 設計書へ昇格予定。
- `scripts/check-command-drift.sh` の「D の収集漏れ N 件」message に対処ヒント（`#[tauri::command]` と `pub fn` の間の未対応区切りを疑う旨）を添える（⑯ Sonnet closure P3、no-action 記録）
- architecture_test の re-export 洗浄検出強化（cmd が biz/mnt の re-export 経由で db symbol を消費する間接依存は現行の use 行 literal match で検出不能 — 順12 実装 AMD2 で実証。cmd-task-specs に検出境界を明記済み、検出強化は将来判断）。⑯ で起票（C′ = allow list による直接再公開の増加禁止のみ、D-083。alias/type alias 洗浄の A 拡張は Non-scope のまま Backlog 残置）
- Writer 発注書 template / 手順の follow-up 4 件（PR #82 closure comment 起源）: (1) `docs/templates/plan-packet.md` Registration 表の `operator 画面新設・改名・削除` 行は右列が `navigation.ts` entry 有効化のみで、削除・改名時の義務が読めない。`function-design doc 新設` 行だけ `新設・改名・削除` への拡張から漏れており、doc 削除時は `build_doc_to_modules_map()` の stale key が機械検出されない。(2) `docs/DEV_WORKFLOW.md` 訂正 sweep の live 定義（Workflow State fields, Scope, AC, Test Plan, Review Focus 等）に、`Plans.md` entry の現在地や gate 完了の主張のような status 記述を明示的に含める。(3) `docs/AGENT_OPERATING_MANUAL.md` §5.6 手順 2 の「指定する doc 節は `rg` で番号の実在と内容の一致を確認する」で、`rg` 手段を追加した際に旧文にあった対象との一致確認が脱落している。(4) archive 済み packet の AC5 / Scope の曖昧表現（既知 WARN M1）は archive のため対象外とし、追加是正は追わない。
- 型生成の失敗検出（PR #88）の follow-up 4 件（PR #88 Final Review（2026-09-22）起源）: (1) 型生成 CLI の smoke check — 合成関数 `export_bindings_to` の中の specta export / 整形 / 定数追記の失敗伝播、CLI の `exit(1)`、`run()` が起動を続けることを固定する自動 test が無い（reviewer の mutant 実測で生存）。production に失敗注入の seam を足さない方針のまま、隔離 fixture の再実行可能な smoke check として残せるかを検討する。(2) 失敗時の cleanup が他者の一時 file を消さないことを固定する test が無い（closure の mutant 実測で生存）。最初の候補を他者が確保 + 出力先を directory にして置換段で失敗させ、他者の file が残ることを見る test 1 本で足りる。(3) 一時 file の確保に失敗したときの error message が「export に失敗しました（出力先 path）」になり、実際の原因（親 directory が書込み不可など）へ辿りにくい。確保の段と親 directory が分かる message にする。(4) Windows native での `create_new` / rename による置換は未実測。次に Windows native で `tauri dev` を起動したとき、起動 log に「TS bindings の置換に失敗しました」等の警告が出ないことを確認する。
- **棚卸しの期間の旧表記の残りを店の事実に合わせる**（code comment 1 行）: 棚卸しの期間（準備〈10 月〜〉と年末の正式カウントを分ける）の docs の旧表記は PR #93・#203 で直し、35 の 2 句は PR #188 が外した。残りは `src-tauri/src/biz/stocktake_service.rs` の module doc の期間の句「年末の長期作業（10月〜大晦日）」（code comment 1 行）で、code の file を触る後の lane で直す。PR #93 packet の Non-scope と Final Review broad（Opus）の closeout 申し送り起源。
- 既存の research ADR を `docs/adr/` へ物理的に移すか、ADR index からの link のままにするか（`docs/project-profile.md` の `## Open Questions` から移送。PR #117 で同節を削除）。
- 既に tracked の POS sample / reference data を tracked のまま残すか（data safety、owner 判断。`docs/project-profile.md` の `## Open Questions` から移送。PR #117 で同節を削除）。今後 tracked に置くレジの sample は合成の fixture だけにすると決めた（owner の決定 TD-296、repo 外の回答台帳。2026-10-19 に前提を直した）。
- **ハーネス刷新 PR4（#128）の Final Review で見送った P3 と closure の観察**: (1) `docs/DEV_WORKFLOW.md` の Risk Tiers の R2 の行が Final Review に触れない（base から同じ。Fable 5.1 F-2）。(2) PK4 の field 検査の test が並列実行で 1 回だけ失敗し、逐次では PASS（closure 162〈Codex GPT-6.1 Sol〉の観察、原因は分かっていない）。再び起きたら並列の条件を記録して原因を追う。
- **ハーネス刷新 PR5（#127）の Final Review で見送った P3**: (1) ~~helper の自己照合の停止 message の復帰 command の末尾が literal の `…`（Codex A3・観察の Sol S4。packet の S3 が message を literal と決めたため、直すには Amendment が要った。安全側に止まり、operator が引数を補えば動く）~~ → 解消（PR #142、2026-10-05 merge: 復帰 command が元の引数を `shlex.join` で並べた、そのまま貼って動く command になった〈D-107 (5)〉）。(2) hosted の docs job が runner image の ruby に頼る（ruby を入れる手順が無い。無ければ fail-closed。Fable 5.1 F-1）。
- **review の報告の形に監査した commit の欄が無い**: `docs/code_review.md` の `## Output Shape` に、reviewer が監査した commit を書く欄が無い。helper の `--reviewed-head` は merge-evidence の実行手順で「報告の監査した commit、無ければ発注した review packet の `対象差分と内容commit` 欄」から写す（PR5 の Plan Review round 2 の Opus #2 起源。PR4 への申し送りだったが、PR4〈#128〉は確信度の欄だけを足した）。
- **検査 script と test の小口の整理（PR #136）の Final Review で見送った P3 と既知の残り**: (1) `scripts/check-workflow-git.sh` の PK5（`check_plan_commit_ancestry`）は Plan Commit / Amendments の現在値と履歴を file 全体から読むので、packet の本文の前文に `- Plan Commit:` で始まる箇条があると誤る（本 lane の D4 で範囲外にした。今も悪化していない）。(2) PK4 の重複の検査で helper の `GateError` 以外の例外（不正な UTF-8 など）も `python3 と scripts/pr-gate.py が必要です` と出て原因に辿り着けない（fail-closed は保たれる。message を変えるなら test の literal も同時に）。(3) `scripts/tests/doc-consistency-plan-packet.test.sh` の PK4-DUP-7 で `fail` の直前の写し戻し 1 行は `fail` が exit するので効いていない（害は無い）。`scripts/**` は workflow 分類なので、次に同 file を触る lane で扱う。
- **検査の flake 2 つ**（出所: 2026-10-27 の取りこぼしの洗い出し〈repo の外〉。どちらも 1 回だけ観測し、原因は未確認）: (1) `bash scripts/doc-consistency-check.sh --target plan` の PK1 が 1 回だけ ERROR（SIGPIPE の見込み）。(2) `src-tauri/tests/architecture_test.rs` の `biz_mnt_direct_db_io_reexport_allowlist` が共有の `CARGO_TARGET_DIR` で 1 回 FAILED（共有の target が効いた見込み）。直すときは workflow の lane で行い、他の lane と並走させない（検査の script と共有の target を他の lane の検証が同時に使う）。
- **Rust の新しい版の release の build で `tauri-specta` が使われない依存と出る**（出所: PR #228 の L3 の AC12、2026-11-14。開発用の Windows の Rust 1.100.0 の `cargo check --release` が `unused dependency tauri-specta`〈`cargo::unused_dependencies` の warning〉を出した。WSL の Rust 1.99.1 では出ない）: `tauri-specta` は `src-tauri/Cargo.toml` の `[dependencies]` にあり、使うのは `src-tauri/src/lib.rs` の `export_bindings_to`（`#[cfg(debug_assertions)]`）だけなので、release の build では使われない。CI は Rust の版を固定せず（`.github/workflows/ci.yml` の 3 つの job が `dtolnay/rust-toolchain@stable`）、stable が上がると自動で新しい版になる。warning を error にする設定は ci.yml の `cargo clippy --all-targets --all-features -- -D warnings` だけで、`RUSTFLAGS`・`src-tauri/.cargo/`・`Cargo.toml` の lint の設定は無い（2026-11-14 に `rg -n 'RUSTFLAGS|deny|warnings'` で確かめた）。CI の Rust の job は clippy と `cargo test` で、どちらも release でない（`debug_assertions` が効いて `tauri-specta` は使われる）ので、新しい版でもこの warning で CI が red になることは無い見込み（推定。新しい版の CI では未実測。`-D warnings` が cargo 自身の lint に掛かるかも未確認）。MSI の build（`tauri build`、release）では warning が出るだけ。直すなら、依存を debug の build だけのもの（bindings の生成の側）へ寄せる形を、CI の版が上がって出方を見てから決める。
- **無くなった物を見る検査と、その説明を消す**（R3。`scripts/pr-gate.py` と `docs/agent-guidance/merge-evidence.md`・`docs/DEV_WORKFLOW.md` の保護の範囲に触れる）:
  - (1) `scripts/ci/classify-changes.sh` の `src-tauri/capabilities/default.json` の行と、merge-evidence の「画面テスト T10」の文。読んでいた試験は消えた。ただし、× で閉じるときの守りを新しい画面に入れると、また要るかもしれない。
  - (2) 同じ file の `src/routeTree.gen.ts` と、`scripts/pr-gate.py` の comment に残る同じ名。
  - (3) `scripts/doc-consistency-check.sh` の、`docs/archive/` の packet を飛ばす所（`is_archived_plan_path`）とその試験。
  - (4) `scripts/pr-gate.py` の `ROUTES`・`ROUTE_IGNORE` と、merge-evidence の `src/routes/**` の説明。L3 の結果を使い回す条件の一部なので、条件ごと見直す。`docs/DEV_WORKFLOW.md` の L3 の節にある、消した画面の例も一緒に見る。
- **`src-tauri/src/lib.rs` の `test_startup_req901_b10_guard_registration_precedes_mutation_setup` が恒真になりうる**（出所: PR #309 の計画の review round 1 の AI の review〈Claude 側 `reviewer` の P3-6〉。owner の確認の前に必須にしない）: `include_str!("lib.rs")` に `find` を掛けるので、`tauri_plugin_single_instance::init` と `.setup(|app|` が test 自身の literal に当たり、`run()` の並びが崩れても PASS しうる。直すなら `rfind` で `run()` の側を引くか、test を `lib.rs` の外に置く（PR #309 の T3 と同じ形）。

### 記録目的（受容済みリスク・revisit 条件付き）

- `0a83374b` の時点で `docs/function-design/40-cmd-product.md:279` の言い換えで field 名の明示が落ちた件（Opus P3-3、衛生 batch 4 Final Review round 2、2026-09-15）: per_page check の否定文脈検出を直す際に元の精度へ戻す。
- `ponytail:` comment の配置（Opus P3-4、衛生 batch 4 Final Review round 2、2026-09-15）: test 側だけでなく checker の `case` 行の直上にも置く。
- 在庫少閾値の非数値 fallback 可視化（UI-11a 実装時の事実確認起源）: BIZ `list_low_stock` が `stock_low_threshold` / `stock_low_threshold_fabric` の非数値値を無警告で fallback する（ログ・operation_logs 記録なし）。DB 直接操作以外で非数値が入る経路が現状ないため優先度低。
- 確定処理の所要時間を件数増で実測（棚卸しカウント画面の磨き batch owner 判断 2026-09-02 起源、C7 見送り分。「体感待ちなし、件数増で 1 秒超なら progress を検討、処理高速化に投資する方が良い」との owner 判断を受け、実測が先行事項として残る）。
- 棚卸しカウント除外の長期滞留在庫（issue #91、2026-08-22 回答済み）: 除外基準は年数でなく原価根拠の有無（伝票保管義務範囲外で廃棄済み・取引先データなし・バーコードなし・販売に適さない見た目）、規模は例年 1〜2 点・多い年で 4〜5 点。owner 提案どおりシステムでは表現しない（除外品は単品コード非付与 = 商品マスタ外、部門と金額で商品非連動販売、復活時は新規登録）。35-biz-stocktake-service.md への母集団明記のみ残作業、owner 同意で close 候補。
- 低優先 deferred 11 件の集約追跡（N8〜N19: CSV import 拡張 / cm・m 表示切替 / global scanner detection / shortcut 拡張 / REQ-704・705 / 操作ログ CSV / 状態チップ件数・廃番 toggle / 棚卸し中止・sort・履歴 / 商品個別閾値 / ダークモード。要望発生時に個別裁定）。
- npm dependency-security 常設 monitoring の運用（日次〈06:00 JST〉+ manual dispatch で `npm audit` high+ と監視 advisory の state 変化を check し issue 通知。監視対象 advisory の追加・整理は `scripts/npm-security-monitor.sh` の `WATCHED_ADVISORIES` を編集）。
- visual regression の再評価トリガー（全画面横断 typography / density 変更時、Phase 3 の最初の画面横断 workflow 計画時、Phase 4 完了後の `v1.0.0` 候補前に再評価する契約）。smoke E2E は D-164（L3 の自動化の E-1、TD-805）で始めた。

## 過去memoryの未決記録

以下は旧memoryの原文。現在の成立・解消状況は未確認であり、新しい義務や全作業の blocker にしない。関係する項目の着手時に正本と照合する。

- `Q40` failure-handling detail（包括的な障害時対応の方針。失敗と再試行の見せ方は、画面をつなぐ PR が組ごとに決める〈D-200〉。2026-10-19 に旧 handoff の「システム設計後に再確認」の Q40 をこの行へまとめた。`docs/ARCHITECTURE.md` の Q40 の行がこの項目を指す）

## 旧handoffの未完了・確認事項

以下も過去記録の保持であり、新しい全作業共通のblockerにはしない。元の採否と除外条件を保持し、関連する作業で現在の解消根拠を確認する。

### 開発環境の既知事項
- **WSL2 直接開発に移行済み（2026-04 以降）**: 当初 Docker 完結（案 C）で開始したが、UI 実装フェーズで GUI 確認頻度が上がり WSL2 直接開発（案 A）に切替済み。Docker は退役（`memory/dev-environment-policy.md`）。詳細経緯は `docs/DOCKER_REPAIR_LOG.md` 参照。PR-B #54 (private archive) で `docs/DEV_SETUP_CHECKLIST.md` に WSL2 ベース転換を正式反映済み（§A.1 退役記録に Docker 完結方針を移動）
- **Tauri 2 on Linux 日本語 IME 制約**: tauri#11412 OPEN（WSL2 固有でなく Ubuntu ネイティブでも再現）。Phase 1 P0 IPC 疎通は英字入力で検証完了。Phase 2 以降の operator-facing L3 は Windows native ビルドで実施する（`memory/tauri2-linux-ime-limitation.md`）

### 設計フェーズの懸案 → 全解消
A〜D 群（A: DB / B: CSV取込み / C: 独自コード・マスタ / D: 設計送り 5 項目）は全て確定済み。要求仕様 130 本 / 18 テーブル / 5 層 37 タスク / 関数設計（第 1〜4 + 第 7 段階 UI 基盤）は実装に反映済。Q40（障害時対応）の残りは上の `Q40` の項目が追う（PR #6 棚卸し delta 検証 P3 起源の表記同期、2026-08-26）

---

### 旧Plansの確認記録

- 上記以外のブロッカーなし。Fable exit runway は完了済み。Phase 4 第1スライス（UI-11b）は PR #144（履歴境界の前の番号で private archive の記録。[引き継ぎ案内](PROJECT_HANDOFF.md) の履歴境界の節）の Fable 裁定 P2/P3 修正後に再確認。
