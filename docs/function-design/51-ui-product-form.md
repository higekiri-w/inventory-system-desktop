## 7. UI-01b: 商品登録・修正

### 計数の置き場と在庫の求め直しの契約（D-118。1〜3 つ目の項目は b1、在庫数の表示は b2、2 つ目の項の案内の場所・文・focus は画面の小口の lane で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D4・D8）の商品フォームの側。拒否と回復先は [30](30-biz-product-service.md) と [40](40-cmd-product.md) から受ける。旧 ADR（時点証拠）の `ej_unverified` の間の在庫連動の提案値 false と拒否の文言、非連動化の警告と「在庫数は未調整です」の案内は持たない（置き換えた）。

- 群追加後は既存品の割当も再取得する。各品の連動を保つ。
- 在庫連動を始める（false → true）の保存が `recount_required` で拒否されたら、在庫の節の「数量単位」と「POS販売で在庫を減らす」の行のすぐ下（同じ節の中、全幅）に warning の案内（見出し「「POS販売で在庫を減らす」にできません」、文「「減らさない」の間の売上が在庫の数に入っているか確認できません。「今の数を入れる」で棚の数を入れてから、もう一度「減らす」にして保存してください」。「入っていません」と断定しない: `recount_required` は、売上が効く計数に入らないときのほか、入るか決まらないとき・効く計数どうしが衝突しているときにも返る〈ADR D8、30〉）と、「今の数を入れる」の導線（回復先の `active_count`・`count_now` のどちらも [73](73-ui-stocktake.md) の「今の数を入れる」の入口。`/stocktake/` の search に `product`〈商品コード〉と `returnTo`〈`/products/{商品コード}/edit`〉を渡す）を出し、案内へ focus を移す（保存の button から離れた所に出るので、出たことを見落とさない。focus は案内の領域で、導線の button ではない: Enter で離れない）。画面の語は欄の名と値（「減らす」「減らさない」）で書き、画面に無い「在庫連動」を使わない。商品フォームは BIZ の message（[30](30-biz-product-service.md)。商品一括 import の行の error に出し、そこでは列名「POS在庫連動」〈[60](60-ui-product-import.md)〉が画面にある）を出さず、型（`recount_required`）で分岐して上の文を出す（画面の小口の lane〈[packet](../plans/2026-10-27-stocktake-screen-fixes.md)〉で、b1 の L3 の owner の所感〈repo 外の回答台帳 TD-433〉から決めた）。入力値を保つ。導線は route の遷移なので、既存の離脱の確認（UI-USW-D1・D2。在庫連動の checkbox を変えたので dirty）を通る: 「破棄して移動」で離れ、「編集を続ける」なら留まる（guard を外さない。未保存の入力を持ち越さない）。戻った商品フォームは DB の値（在庫連動は付いていない）で開くので、利用者は在庫連動を付け直して保存する。商品フォーム自身の `returnTo`（UI-01b-D2）は棚卸しへ渡さず、戻った後の保存は `/products` へ戻る（b1 の Plan Review round 3 の是正）。
- 在庫連動をやめる（true → false）は警告も確認も出さない。
- 在庫数の表示（b2）: 修正の画面の読取り専用の「現在庫」は、写しが要再確認（`stock_recheck`）なら範囲（棚卸しの画面の要再確認の一覧と同じ `formatStockOrRange` の形「{low}〜{high} {単位}」。例「8〜9 個」「4〜4.5 m」）を出し、欄の label の隣に「要再確認」の①状態の badge（文字と icon。色だけで示さない。[66](66-ui-stock-movements.md) と同じ部品 `StockRecheckBadge`）を出す。要再確認でなければ今の 1 つの値。範囲の文字は form の値の baseline と同じ値なので、何も変えなければ dirty にならず離脱の確認も出ない（検証も送信もしない）。badge の要否は `ProductFormPage` が商品の結果の `stock_recheck` を `ProductForm` の prop `stockRecheck` で渡す（[40](40-cmd-product.md) の商品の結果の列）。登録の画面は変えない。

> 対応仕様: REQ-101 / REQ-102 / REQ-106 / UI-01b
>
> 入力ドキュメント: `docs/architecture/ui-task-specs.md` UI-01b、`docs/SCREEN_DESIGN.md` 商品登録・修正画面、`docs/function-design/30-biz-product-service.md` `create_product` / `update_product` / `toggle_discontinue` / `get_product`、`docs/function-design/40-cmd-product.md` CMD-01、`docs/function-design/20-io-product-repo.md` products / departments / suppliers

商品登録・修正は、商品マスタを作成・更新する operator-facing form である。商品と在庫の画面（UI-01a、D-138。今の build は商品検索・一覧）からの新規登録 / 修正導線を受け、既存の BIZ-01 / CMD-01 契約を generated binding 経由で呼び出す。

説明書作成時は、商品登録と入庫記録の役割差を明記する。商品登録は商品マスタ作成と初期在庫の設定に使い、通常の仕入で在庫を増やす作業は UI-02 入庫記録で行う。

## 7.1 設計判断

> [D-194](../adr/2026-12-18-square-register.md) で替わる。登録と値札交換を分ける。表の未確認結果を商品の送信済みと取り違えない。 この節の旧機種用の条件を新しい作業の根拠にしない。

| Spec | Decision ID | 決定 | 理由 / 不採用案 |
|---|---|---|---|
| REQ-101 / UI-01b | UI-01b-D1 | route は `/products/new` と `/products/$code/edit` に分ける。file route は `src/routes/products/new.tsx` と `src/routes/products/$code.edit.tsx`。 | create / edit の状態差が大きいため path で mode を明示する。query param だけで mode を切り替える案は、直接 URL 共有時に意図が読み取りにくいため不採用。 |
| REQ-101 / REQ-102 | UI-01b-D2 | 保存成功後は来た一覧へ戻る。68 §68.4からの再登録では「復元の後に直す品」の一覧を直接開く（TD-1231）。`returnTo` search param は `/products` 一覧 route とその search params だけ許可し、それ以外は `/products` に戻す（許す範囲は D-138 でも変えない）。作る側は `buildProductListReturnTo`（`src/features/products/lib/return-to.ts`、`URLSearchParams` の手組み）で、受け口は同じ file の `parseProductListSearchFromReturnTo` が既知の key を型つきで読み直して `navigate({ to: "/products", search })` へ渡す（`src/routes/products/$code.edit.tsx`。中身は router の parseSearch を通らない）。D-189 の実装（関門 21 の②）で、両方の関数に「レジ」の検索条件 `plu` を足す。D-138 の後（proposed・未実装）は、両方の関数に統合の画面の URL state の `status`・`selected`（[50](50-ui-product-list.md) §50.4）を足し、行の詳細の「商品修正」はこの作る側で組んだ値を渡す（50 UI-01a-D17、[58](58-ui-stock-inquiry.md) §58.7）。在庫切れ・在庫少の一覧（`status=low_stock`）や開いていた行から直しても、保存・戻るで来た一覧とその行へ戻る。修正した品がその条件から外れたときは、50 §50.4・58 §58.4 に従って行の選択を外す。例外: 在庫連動を始める拒否（`recount_required`）の回復で棚卸しを経た後の保存は `/products` に着く（b1〈PR #188〉の Plan Review round 3 の決定。本書の冒頭の b1 の文と同じ）。今の build はこれらの key を持たず、在庫照会から来ると `returnTo` が無く商品一覧へ着く。 | UI-01a の検索条件 URL state を保って戻れるようにする。一方でフォーム route、import route、外部 URL、他画面 route を `returnTo` に許すと保存後の循環や誤遷移を生むため、許可しない。作る側に router の href（`location.href`）を使わない: router の search の直列化は JSON として読める文字列（`1234567890123` のような数字だけの商品コード）を引用符つきで出し（lockfile の `@tanstack/router-core` 1.171.3 の `src/searchParams.ts` の `stringifySearchWith`。JSON として読める string を `stringify` し直す）、受け口の `URLSearchParams.get` は引用符ごと受けるので、検索語が引用符つきになり 0 件になる。受け口を引用符つきの値も外す形に広げる案は採らない（利用者が引用符ごと検索した語と区別できない）。入れ子の `returnTo`（棚卸しへ渡す `returnTo` の中に一覧の `returnTo` を持たせる）で例外をなくす案は b1 の決定を変えるので本書では採らず、[backlog](../backlog.md) の「商品と在庫の画面の統合の runtime」の候補に置いた。 |
| CMD-01 / UI-01b | UI-01b-D3 | UI は tauri-specta で生成済みの `commands.createProduct` / `commands.updateProduct` / `commands.toggleDiscontinue` / `commands.listSuppliers` を使う。generated binding の正本は `src/lib/bindings.ts` とする。 | `typedInvoke` fallback は Phase 2 closeout で退役済み。UI-01b だけ ad hoc invoke に戻す案は contract drift のため不採用。 |
| REQ-101 | UI-01b-D4 | 元JANは任意。必要な店内コードは保存時に割り当てる。 | 誤った部門制限を設けない。 |
| REQ-102 / SP-102-04 | UI-01b-D5 | edit mode では `product_code` と `jan_code` と `stock_quantity` を読取専用にする。`stock_unit` は長さの単位の商品だけ読取専用（個数の単位の商品は UI-01b-D23）。 | `product_code` 変更不可は DB 設計と仕様で確定済み。`ProductUpdateRequest` は `stock_quantity` を更新しない（`stock_unit` は個数の単位どうしの変更だけ。BIZ-01-D8）。単位変更の範囲は D-119 で個数の単位どうしに限って決めた（UI-01b-D23。種類をまたぐ変更は在庫履歴・閾値・POS 連動の数の意味を変えるので採らない）。`stock_unit` の読取専用は UI-01b-D23（D-119）が個数の単位の商品について置き換える（UI-01b-D22 の末尾の「edit mode の単位は読取専用」も同じ）。 |
| REQ-102 / D-119 | UI-01b-D23 | （owner の決定 U2 = b）edit mode で、今の単位が個数の種類の商品は、数量単位の select を個数の単位だけ（D1 の表の順）で出して変えられる。長さの単位（`m`）の商品は今どおり読取専用（select は押せず、今の語が読める）。変えたときだけ `updateProduct` の `stock_unit` に値を入れる（変えていなければ送らない）。送る判定は登録の単位で行い、登録の単位が長さの商品は form の値によらず `stock_unit` を送らない（`buildUpdateProductRequest`。読取専用の select を経ない値を送らない）。select の下に 1 文 `単位の語だけが変わり、在庫の数は変わりません。過去の記録も新しい語で表示されます。` を出す（個数の単位の商品の edit mode だけ）。BIZ が拒んだとき（`在庫単位は個数の単位どうしでだけ変えられます`）は保存の error として出す。「現在庫」の欄は保存するまで登録の単位の語のまま出す（保存すると一覧へ戻る。UI-01b-D14）。在庫の節の説明文: create は `初期在庫と数量単位を設定します。登録後は、数量単位を個数の単位どうし（例: 個 → 玉）でだけ変更できます。`、edit の個数の単位の商品は `現在庫は変更できません。数量単位は個数の単位どうしでだけ変更できます。`、edit の長さの単位の商品は今の `現在庫と数量単位は登録後に変更できません。` のまま。保存の後、productUpdate の無効化の範囲（[UI_TECH_STACK](../UI_TECH_STACK.md) の D-052）に無い画面（記録詳細・売上の画面）は次の再取得まで古い語で出ることがある（数は同じ。範囲を広げない）。 | 在庫 Excel から初期投入した毛糸が「個」で入り、「玉」に直せない（2026-10 の見直しの文書の食い違い）。個数の単位は価格の基準数量がどれも 1 で、数の意味が変わらない（[共通規則](10-common-rules.md) SPEC-UNIT-D2）。不採用: 在庫 0 なら種類をまたいで直せる（在庫 0 でも過去の明細の意味が変わる）。 |
| REQ-101 / REQ-102 / D-119 | UI-01b-D24 | （owner の決定 U7 = b。原価の lane で実装、`ProductForm.tsx` の `CostPackHelper` と `src/lib/unit-quantity.ts` の `unitCostFromPack`）選んでいる数量単位が個数の単位のときだけ、原価の欄の下に「袋の値段から出す」の補助を置く（長さの単位〈`m`〉では出さない。create mode で単位を長さの単位に変えたら補助を閉じて隠し、原価の欄は変えない）。開くと `袋の値段（円）` と `入り数` の 2 つの欄と「原価に入れる」が出て、押すと [共通規則](10-common-rules.md) SPEC-UNIT-D5 の入力の補助の値（1/100 円未満を四捨五入）を原価の欄に入れる。袋の値段は原価と同じ入力の規則、入り数は 1 以上 `9999999` 以下の整数で、外れれば `入り数は1以上の整数で入力してください`・原価の欄と同じ文を補助の欄に出し、原価の欄を変えない。2 つの欄の値は保存しない。補助を閉じて開き直すと 2 つの欄は空から始まる（前の値を持ち越さない。原価の lane の起票で決めた: 保存しない値を画面に残すと、別の商品の袋の値段で原価を入れうる）。 | 店はばらす商品の 1 個の原価を袋の値段 ÷ 入り数で手で出している（2026-09-29 の店主の回答）。原価の入力は原価の lane で変わるので同じ所に足し、持つ値は増やさない。不採用: 入り数を商品に持つ（SPEC-UNIT-D5 の不採用 (a)）。 |
| REQ-101 / REQ-102 / D-122 | UI-01b-D25 | （proposed・未実装、JAN の別名の runtime の lane）商品フォームは前の JAN の問い（[30](30-biz-product-service.md) BIZ-01-D9）を出さない。edit mode の JAN は読取専用のまま（UI-01b-D11）で、JAN を直すのは商品 CSV の上書き（UI-01c-D17）だけ。create で入れた JAN がほかの商品の前の JAN の別名だったときは、DB の trigger が別名を消し、その番号の売上は新しい商品へ入る（警告は出さない）。edit で JAN を変えられるようにするときは、同じ問いと答えの運び方を足す（BIZ-01-D9 の Revisit）。 | 群追加はUI-01b-D26、別名はD-122の別件。 |
| REQ-101 | UI-01b-D26 | 元JANが一致する既存品を品名で示す。同じ商品なら選んで戻り、別商品なら追加を確認する。 | 30 §4.2の同じTXで既存品にも未割当分を振る。 |
| REQ-101 / REQ-907 | UI-01b-D27 | 68 §68.4 の「□□ を登録し直す」から開いた登録の画面は、復元の前の値の 1 組（43 §43.9 の `previous`、71 MNT-01-D14）を欄に入れた状態で開き、どの欄も直せる。画面の上に、どの品を登録し直しているか（品名）を出す。値は route の search で受けず、search の商品キーと店内コードの組で、保存した一覧（`restore_missing_products`）の行を開くたびに読む。部門と取引先は名前で今の候補を引き、同じ名前が無ければ未選択で開いて前の名前を名指し、選ぶまで保存しない。初期在庫には復元の前の在庫数を入れ、在庫が要再確認だった品は、欄の下に当時の範囲を見せる（TD-1292）。レジへの登録の二択は入れず、毎回未選択で開く（TD-1259）。開き方は §7.5 Create 2a。 | owner の決定 2026-12-11（repo 外の回答台帳 TD-1284・TD-1285・TD-1292）: 復元するのに復元の前の情報を絞らない。前は商品キー・店内コード・元JAN だけを受け、品名は空・部門は未選択で開き、どの品かが移った先に出なかった。不採用: 品名だけを渡す・今のまま（TD-1284 で退けた）／ 値を全部 route の search で渡す（欄が 10 を超え、数値と `null` の読み分けを route と一覧の 2 か所に持つ。一覧の行を正本にし、reload でも同じ値で開く）／ 無い部門・取引先を似た候補や「取引先なし」に寄せて開く（黙って別の値になる。D-127）／ 在庫数を入れず 0 で開く（TD-1285 で退けた）／ 要再確認だった品も代表の値だけを入れて範囲を見せない（確かでなかった在庫が確かな 1 つの数に見える。TD-1292）。 |
| REQ-101 / REQ-907 | UI-01b-D29 | UI-01b-D27 で復元の前の在庫数を入れて開いたときは、初期在庫の欄の下に、売上の取込みを先にする順の案内と、先に取り込んだ売上がこの品の在庫から引かれない場合の案内を出す。文は §7.5 Create 2a。 | owner の決定 2026-12-11（repo 外の回答台帳 TD-1286・TD-1289）: 入れるのは復元の直前の在庫数（TD-1285 のまま）。売上が二重に引かれうる条件と、順では合わない分は、71 MNT-01-D14 の Guarantee range だけが持つ（ここに写さない。発注 1550 の Finding X5）。画面の文は短く保ち、条件を並べない: 二重は「ことがあります」と言い、先に取り込んだ売上は、取り込んだ記録の「明細」を確かめてから初期在庫を棚の数に合わせるよう求める（発注 1537 の Finding 3、発注 1541 の Finding C3・F4、発注 1544 の Finding K3。文の最後の形は L3 で owner が見て決める）。順に関わらず合う仕組みは次の lane（[backlog](../backlog.md#restore-stock-baseline)）。不採用: 在庫数を入れず前の数を見せるだけ・仕組みを同じ lane に入れる（TD-1289 で退けた）／ 二重になる条件と合わない分を欄の下に全部並べる（文が長くなり、順の案内が埋もれる。条件は 71 に置く）。 |
| REQ-101 / pos_stock_sync | UI-01b-D6 | create mode で長さの単位（`stock_unit='m'`）にした場合は `pos_stock_sync=false` を提案し、利用者は toggle で true に戻せる。BIZ は UI から受け取った値を尊重する。 | 長さの単位だけで POS 在庫同期を決める案は、DB_DESIGN の `pos_stock_sync` 明示フラグ方針に反する。 |
| REQ-101 / REQ-106 / suppliers | UI-01b-D7 | 取引先候補は `commands.listSuppliers()` 由来の complete master data とし、取引先ピッカー dialog（DSR-24）内の「新しい取引先を追加」から `CreateSupplierDialog` を経由して `commands.createSupplier(name)` を呼べる。 | SPEC-PRV-D6 / UI-01b-D21 で漸進追加を scope 化した。約 80 社の事前投入はせず、必要なメーカー/ブランドだけを form の文脈で追加する。 |
| REQ-101 / REQ-102 | UI-01b-D8 | form は部分障害を分ける。部門候補取得失敗は保存不可、取引先候補取得失敗は取引先未指定なら保存可能、edit の `getProduct` 失敗は form 本体を出さず一覧へ戻る導線を出す。 | 商品登録で部門は必須、取引先は任意。全取得が成功するまで画面全体を空にする案は、復旧操作を阻害するため不採用。 |
| REQ-101 / REQ-102 | UI-01b-D9 | 日本語入力を伴う form のため、実装 PR では Windows native L3 を計画する。 | Tauri 2 Linux WebView には IME 制約があり、商品名・メーカー品番・取引先名の入力品質は Linux だけでは判断できない。 |
| REQ-102 | PRODUCT-PATCH-D1 | edit保存はgenerated `ProductUpdateRequest_Deserialize`を直接使う。通常fieldはomitted/null=no update・value=set、`supplier_id` / `maker_code`はomitted=no update・null=clear・value=setとする。 | `Partial<ProductUpdateRequest_Deserialize>` と保存時castはgenerated wire契約の誤りを隠すため不採用。 |
| REQ-101 / REQ-102 | UI-01b-D10 | form を「商品の識別」「分類と取引先」「価格」「在庫」の基本 4 セクションに分割し、edit mode は第 5 セクション「価格履歴」（UI-01b-D20）を末尾に加える。各セクション見出しは h2 `text-xl font-semibold` + Separator + 1 行説明とし、メーカー品番は「商品の識別」に置く。 | 1 列のフラットな入力列は、非IT利用者が入力順を把握しづらい。意味の塊でグルーピングし、入力の流れを明示する。section ごとの説明で登録後変更できない項目を予告する。 |
| REQ-102 | UI-01b-D11 | read-only 入力（商品コード / edit の JANコード・現在庫）は `readOnly` + `bg-muted` で示す。数量単位 select は、個数の単位の商品は個数の単位だけの候補で変更でき、長さの単位の商品は `disabled` で押せず今の語が読める（D-119。UI-01b-D23）。 | `disabled` の opacity-50 は値が読みづらく、read-only と操作不能の意味が混ざる。表示専用の値は読める muted 背景にする。`<select>` は readOnly 属性が効かないため数量単位だけ `disabled` を残す。 |
| REQ-101 / REQ-102 | UI-01b-D12 | 必須項目（商品名・部門・売価・原価、create 時は初期在庫）のラベルに `（必須）` を付ける。色で必須を符号化しない。JANコードは対象外。 | 非IT利用者には必須項目が分かりやすい方がよい。色（赤 * 等）だけの符号化は [design-system/00-foundations.md §業務ステータスの視認性](../design-system/00-foundations.md) に反するため、テキストで明示する。JAN は任意（必要な品に店内コードを発行する）ため必須にしない。 |
| REQ-102 | UI-01b-D13 | 「廃番にする」操作は確認ダイアログ（`DiscontinueConfirmDialog`、shadcn AlertDialog）を通す。「表示に戻す」は確認なしで直接実行する。 | 廃番化は一覧の通常表示から外れる片方向の状態変更で、誤操作の影響が大きいため確認する。復帰は影響が小さく、戻す操作にさらに確認を挟むと操作が重くなるため直接実行する。共通判断は design-system DSR-07 / component catalog ⑧を参照する。 |
| REQ-101 / REQ-102 | UI-01b-D14 | 保存成功は `toast.success`（`id: "product-save-success"`、`duration: 5000`）で示し、navigate より前に発火する。create は登録した商品コードを含め、edit は保存完了を伝える。 | 保存後すぐ一覧へ戻るため、成功は一覧に遷移してからでなく form 上の通知で確実に伝える。id 固定で連打時に通知が積み重ならないようにする。alert を画面内に残すと遷移と二重になるため toast を使う。 |
| REQ-101 / REQ-102 | UI-01b-D15 | create、update、廃番化・復帰の成功時 invalidation は [D-052](../decision-log.md) C1/C2 と `src/lib/invalidation-contract.ts` を正本とし、form 内に query key 集合を列挙しない。 | 商品・在庫・PLU・棚卸し consumer への追随を mutation 単位の SSOT で保証し、page と設計書の二重管理を避ける。 |
| REQ-101 / REQ-402 | UI-01b-D16 | create の JAN 欄は全角数字を半角へ正規化する。適用点は composition 中でない onChange（キー入力・paste を含む全経路）と onCompositionEnd の確定値の 2 点。値全体が数字（半角/全角）の場合のみ写像し、混在値は無変換、composition 中は不加工。NFKC・trim 変更・記号/かな変換・チェックディジット補正は行わない。util は `normalizeComposedDigits` / `isComposedDigitsOnly` の既存実装を import 流用し、複製・挙動変更を禁止する。 | 日本語 IME 下のスキャナ/手入力・paste で全角数字が残ると保存 validation（UI-01b-D17）と PLU 提案（UI-01b-D18）が誤動作する（PR #65 初回 L3 の IME blocker 起源）。catalog ⑮ SPEC-SUGGEST-D11/D12 と同一写像で挙動を揃える。JAN 欄専用の別実装は D11 と drift するため不採用。 |
| REQ-101 | UI-01b-D17 | create 保存時、jan_code 非 null なら「trim -> UI-01b-D16 と同一写像の全角→半角正規化 -> 検証」の順で適用し、正規化後の値が ASCII 数字 8 桁または 13 桁かつモジュラス 10 チェックディジット整合であることを必須とする。保存値は正規化後の値とする。この pipeline は frontend（`src/features/products/lib/jan-code.ts` 新設 + `product-form-request.ts`）が実行し、BIZ（BIZ-01-D1）は正規化後 wire 値を検証のみ行い再正規化しない。ISBN-10 は許容しない（本は 13 桁 JAN〈EAN-13/ISBN-13〉で登録 = owner 裁定 2026-08-11）。 | 手入力 typo・読み違いの防御（実バーコードはチェックディジット整合が保証される）。warn-only は防御にならず不採用。元JANは任意。 |
| REQ-402 | UI-01b-D18 | 通常の新規は正規化後の元JANがあり販売番号が有効ならオン（共有元JANの品も含む）、元JANがなければオフを提案する。利用者が選んだ値を優先する。 | 30 BIZ-01-D2、D-189。 |
| REQ-402 / D-117 | UI-01b-D19 | edit mode は memory No.（「レジメモリNo.」）を表示しない（D-117 (5) で撤去）。廃番解除は `plu_target` を自動復帰させず、必要なら利用者が明示して再対象化する（再対象化すると前と同じ PLU の枠を使う）。 | 店主が番号を見る場面が無い（売上は JAN で商品へたどる）。廃番解除だけで意図せずレジ再登録されることを防ぐ。 |
| REQ-102 / SPEC-PRV-D9 | UI-01b-D20 | edit mode に第 5 セクション「価格履歴」を置き、直近 10 件を表示する。「すべて表示」は limit 100 で再取得し、create mode ではセクション自体を出さない。空は「価格履歴はまだありません」、取得中は「読み込み中…」、取得失敗は inline error と「再試行」を表示する。 | 過去の価格を商品修正の文脈で確認し、紙の前年リスト参照を置き換える。price_history に契機カラムがないため変更契機の列は表示しない。 |
| REQ-106 / SPEC-PRV-D6 | UI-01b-D21 | 「分類と取引先」セクションの取引先ピッカー dialog（DSR-24）内に「新しい取引先を追加」導線を置く。name は trim、空文字を拒否し、同名は既存行を返したうえで complete master data を再取得する。 | `suppliers` はメーカー/ブランドを漸進補完する。改名・統合は UI-15（[78-ui-supplier-management.md](78-ui-supplier-management.md)）で扱う。約 80 社の事前一括投入は扱わない。 |
| REQ-101 / REQ-102 / D-113 | UI-01b-D22 | 数量単位の select は [共通規則](10-common-rules.md) SPEC-UNIT-D1 の 10 個を表示の語で並べる（個・枚・本・袋・箱・組・セット・玉・丁・m。`玉` は `決定（owner、D-113 J1）`。巻・cm は vB で外した: D-128）。既定は `pcs`（個）。UI-01b-D6 の `pos_stock_sync` の自動提案は、長さの単位（m）で `false`・個数の単位で `true`。（D-113 で予定した「`get_pos_stock_readiness` が `ej_unverified` を返す間は全単位で `false`」の分岐は、D-118 で準備照会と `ej_unverified` を持たなくなったので作らない。）利用者が checkbox を触った後（touched）は提案で値を変えない（今の UI-01b-D6 と冒頭の規則のまま）。長さの単位のとき、売価・原価の label に `（1 m あたり）` を添える（例: `売価（必須、1 m あたり）`）。初期在庫は m の商品では m で受けて cm に直す（SPEC-UNIT-D3）。原価の欄の label は `原価（税抜、必須）`（長さの単位では `原価（税抜、必須、1 m あたり）`。D-113・D-128。`決定（owner、D-113 J2）`）、価格の節の説明は `売価は税込の円の整数、原価は税抜の円で小数 2 桁まで入力します。長さ（m）の商品は 1 m あたりの値段です。`。原価は [共通規則](10-common-rules.md) SPEC-UNIT-D5 の入力の規則で受け、原価の欄は `inputMode="decimal"`。売価は `999999`、原価は `999999.99`（1/100 円で `99999999`）、初期在庫は `999999999`（m の商品は cm にした値）を上限にする。edit mode の単位は、長さの単位の商品は読取専用、個数の単位の商品は個数の単位どうしで変えられ（SPEC-UNIT-D2、UI-01b-D23）、現在庫は単位つきで出す（`27.5 m`・`20 個`。SPEC-UNIT-D3 の表示する所の表の 13）。 | 単位の語は店の答え（Store Premises Facts、2026-09-14）の語から、在庫の Excel で 0 行の巻・cm を外した 10 個（D-119・D-128）。長さの商品の値札・伝票は 1 m あたりで、価格欄に基準が無いと 1 cm あたりと読み違える（Backlog「原価 × 数量の式が価格の基準数量を持たない残り」(4)）。説明を `税抜の整数` と書くと master-tables の売価〈税込〉と食い違う。不採用: 単位を 2 段の select（種類 → 語）にする（10 個は 1 段で選べる）。 |

## 7.2 Component / Route 構成

```
src/
  routes/
    products/
      new.tsx              -- create route
      $code.edit.tsx       -- edit route
  features/
    products/
      ProductFormPage.tsx
      components/
        ProductForm.tsx                -- create は 4、edit は価格履歴を加えた 5 セクション（UI-01b-D10 / D20）
        PriceHistorySection.tsx        -- edit mode の価格履歴（UI-01b-D20）
        StockUnitField.tsx
        DiscontinueConfirmDialog.tsx   -- 廃番確認（UI-01b-D13）
        （別品を追加するときの確認はUI-01b-D26）
```

既存 UI-01a は `src/features/products` 配下に実装済みのため、UI-01b も同 feature に置く。商品コード / 部門 / 取引先の入力は `ProductForm` 内のセクションに inline で持たせ、shared 化は複数画面で再利用が必要になった時点で別 PR に切り出す。`ProductForm` は内部の `FormSection`（h2 見出し + Separator + 説明）で「商品の識別」「分類と取引先」「価格」「在庫」を構成し、edit mode だけ第 5 セクション「価格履歴」を末尾に加える（UI-01b-D10 / UI-01b-D20）。

## 7.3 Route / State

### `/products/new`

- mode: `create`
- search params:
  - `returnTo?: string`
  - `reregisterCode?: string`・`reregisterInstore?: string`（復元の後の再登録の商品キーと店内コード。2 つそろったときだけ再登録として開く。番号なので文字列だけを受け、先頭の 0 を保つ。欄に入れる値は search で受けない。UI-01b-D27）
- 初期値（復元の後の再登録は §7.5 Create 2a が上書きする）:
  - `jan_code = ""`
  - `name = ""`
  - `department_id = null`
  - `selling_price = 0`
  - `cost_price_centi = 0`
  - `tax_rate = "10"`
  - `stock_unit = "pcs"`
  - `initial_stock = 0`
  - `maker_code = ""`
  - `supplier_id = null`
  - `pos_stock_sync = true`

### `/products/$code/edit`

- mode: `edit`
- path param:
  - `code: string`
- search params:
  - `returnTo?: string`
- 初回表示時に `commands.getProduct(code)` を呼ぶ。
- `product_code`, `jan_code`, `stock_quantity`, `created_at`, `updated_at` は表示のみ。`stock_unit` は長さの単位の商品だけ表示のみ（個数の単位の商品は個数の単位どうしで変えられる。UI-01b-D23）。

## 7.4 Command / DTO Contract

UI-01b は以下の generated binding を使用する。

| Command | Existing backend | UI-01b usage |
|---|---|---|
| `commands.getProduct(productCode)` | generated 済み | edit 初期表示 |
| `commands.listDepartments()` | generated 済み | 必須部門候補 |
| `commands.listSuppliers()` | generated 済み | 任意取引先候補 |
| `commands.createSupplier(name)` | 実装 A で生成 | 新しい取引先（メーカー/ブランド）の追加 |
| `commands.listPriceHistory(productCode, limit)` | 実装 A で生成 | edit mode の価格履歴（直近 10 件 / すべて表示 100 件） |
| `commands.createProduct(req)` | generated 済み | create 保存 |
| `commands.updateProduct(productCode, req)` | generated 済み | edit 保存 |
| `commands.toggleDiscontinue(productCode)` | generated 済み | edit 廃番 / 復帰 |

`ProductCreateRequest` / `ProductCreateResult` / `ProductUpdateRequest` / `ProductUpdateResult` / `Supplier` は `specta::Type` を付与し、`src/lib/bindings.ts` に生成して commit する。

`PRODUCT-PATCH-D1` により、`commands.updateProduct` の入力は全property optionalのgenerated `ProductUpdateRequest_Deserialize`を正とする。`ProductUpdateRequest_Serialize`、手書きの `Partial` alias、保存時の型assertionをcommand入力契約の代用にしない。

## 7.5 Form Behavior

### Create

1. departments / suppliers を取得する。
2. 商品コード欄:
   - 元JANはあれば入力する。通常の新規登録でJAN無しの品は「保存時に店内コードを発行」と表示する。
   - JAN 欄の全角数字は UI-01b-D16 に従い半角へ正規化する（composition 中でない onChange と onCompositionEnd の 2 点で適用、paste 経由を含む。composition 中は不加工）。
2a. 復元の後の再登録（68 §68.4 の「□□ を登録し直す」から開いたとき。UI-01b-D27）は、次のとおりに開く。保存時は30 §4.2の再登録要求として渡す（一覧が入口を出さない予約の無い行の組で開いたときも同じで、BIZ が予約を照合して保存を拒む）。
   - 行を読む: 開くたびに `getSettings` で `restore_missing_products` を読み（前の読取りの結果を使い回さない）、search の商品キーと店内コードの組に当たる行を探す。読取りの失敗（`getSettings` の失敗、43 §43.9 の行の形の決まりに合わない一覧）は、form を出さず「復元の前の内容を読めませんでした」と、再試行と「復元の後に直す品」の一覧へ戻る導線を出す（既定の値で黙って開かない）。組に当たる行が無いとき（例: 一覧から外した後の再訪）と、行の `previous` が `null` のとき（準備だけの予約、復元の前の商品も前回の一覧も読めなかった品）は、通常の新規と同じ初期値で開く。
   - 案内: 画面の上の案内に「□□ を、前と同じ番号で登録し直します」（□□は `previous.name`。無ければ「商品キー {キー} の品」。68 §68.4 と同じ呼び方）と、商品キー・店内コード（変えられません）を出す。`previous` があれば「復元の前の内容を入れてあります。違うところは直してから保存してください。」、無ければ「この品は、復元の前の内容が残っていません。商品名などを入れてください。」を添える。
   - 入れる欄: 商品名・JANコード（TD-1240）・メーカー品番・売価・原価・税率・数量単位・「POS販売で在庫を減らす」に `previous` の値を入れる。どの欄も通常の新規と同じに直せて、同じ検証（§7.6）を通る。入れた値は読込み値として離脱の基準にする（開いただけでは未保存の変更にしない）。「POS販売で在庫を減らす」は利用者が選んだ値として扱い、数量単位を変えても手順 4 の提案で書き換えない。
   - 部門・取引先: `previous` の名前と同じ名前の候補があれば、それを選んだ状態で開く（ID が違っていても名前で決める）。無ければ未選択で開き、欄の下に、部門は「復元の前の部門「{名前}」は、いまの部門にありません。部門を選び直してください。」、取引先は「復元の前の取引先「{名前}」は、いまの取引先にありません。取引先を選び直してください。同じ名前は「新しい取引先を追加」で足せます。」を出す。部門は必須の検証が保存を止める。取引先は、利用者が取引先ピッカーで選ぶ（今ある取引先・「新しい取引先を追加」で足した取引先・「取引先なし」のどれか）まで保存せず、「取引先を選び直してから保存してください」を出す。取引先の候補を取得できない間も同じで、利用者が選ぶまで保存しない（理由は UI-01b-D8 の取得失敗の警告が示す。UI-01b-D8 の「取引先未指定なら保存可能」は、前の取引先が無い品だけ）。今は部門を足す・名前を変える操作が無いので、部門が無い場合は起きない見込みだが、起きたときの扱いは取引先と同じ規則にする。
   - 初期在庫: `previous.stock_quantity`（その品が欠けた復元の直前の在庫数）を、欄の単位に直して入れる（`m` の品は cm を m に。SPEC-UNIT-D3）。欄の下に「復元の前の在庫数を入れてあります。棚の数と違えば直してください。」を出す。在庫が要再確認だった品（`previous.stock_range` が `null` でない）は、続けて「復元の前も要再確認でした（{範囲}）。」を出す（TD-1292。{範囲} は修正の画面の「現在庫」と同じ `formatStockOrRange` の形で、例「7〜12 個」。欄には代表の値が入り、使う人が棚の数に直せる）。その下に、順の案内「控えを取った日より後の日の売上は、この品を登録する前に取り込んでください。上の在庫数にもう入っている売上を、登録した後に取り込むと、その分が二重に引かれることがあります。」と、「復元の前にまだ取り込んでいなかった売上は、先に取り込むと、この品の在庫から引かれません。「売上データ取込み」の「商品別CSV取込み（Z004）」タブの「取り込んだ記録を見る」から、その精算の「詳細を見る」を開き、「明細」でこの品の売上が別の品に入っていないかを確かめてから、初期在庫を棚の数に合わせてください。」を出す（UI-01b-D29、TD-1286・TD-1289。二重になる条件と、この文では合わない分は 71 MNT-01-D14 の Guarantee range。確かめる先は、入出庫履歴の行の「詳細を見る」で開く CSV取込みの詳細の「明細」〈商品コード・商品名で照合先を確かめる。65 §65.5〉で、取込みの完了の画面〈集計だけで品名が出ない〉ではない。発注 1544 の Finding K3、発注 1547 の Finding R3）。負の数もそのまま入れ、0 以上に直すまで §7.6 の検証が保存を止める（0 に寄せない）。保存で作られる在庫の記録は通常の登録と同じ（30 §4.2 手順 5 の初期在庫）で、ほかの記録を作らない・変えない（TD-1285）。
   - 入れない欄: レジへの登録（手順 4b の二択。TD-1259）と、廃番の印（`previous.is_discontinued`。登録の要求に廃番の欄が無く、登録した品は表示中になる。68 §68.4 の一覧が伝える。TD-1288）。
3. 必須項目を入力する。
4. 長さの単位（`m`）に変えた場合、`pos_stock_sync=false` を提案する。個数の単位に変えた場合は既定の `true` を復元する。自動提案は `onPosStockSyncSuggest`（touched を立てない）経路を使い、利用者の checkbox 操作（touched を立てる `onPosStockSyncChange`）と区別する。利用者が toggle を触った後（touched=true）はどちらの単位変更でも提案を発火しない。
4b. 通常の新規登録では UI-01b-D18 の初期値を使う。復元後の再登録では毎回、次の二択を未選択で開き、選ぶまで保存できない（TD-1259）。通常のチェック欄とJAN入力による自動提案は出さない。再訪時は今回の一覧の取得成功を待ち、前回のキャッシュや通常の新規用の初期化で復元値を上書きしない。

    - 「レジにも登録する（前の登録があれば今の品名・売価に更新する）」を選ぶと、PLU書出しの未反映一覧に載る。次の書出しは33 §16.4に従って枠を選び、書き出した内容をレジに取り込むと反映される。
    - 「アプリにだけ登録し直す（レジは変えない）」を選ぶと、PLU書出しの対象から外れ、以後アプリで売価を変えてもレジには届かない。

5. 初回登録前に再送キーを用意して40に渡す。応答喪失の再送は同じキー・内容で行い（候補を確認して送った後なら、入力が同じ間は確認済みの候補のキーも同じまま送る。BIZ が候補の集合を返して拒んだときは、集合が空でも確認済みの候補を解き、次の送信は候補の確認からやり直す）、成功後の次の登録には新しいキーを使う。通常の群追加の確認はUI-01b-D26に従う。
6. 成功時は保存された `product_code` を含む成功 toast（`toast.success`、`id: "product-save-success"`、`duration: 5000`）を navigate より前に発火し、UI-01b-D2の戻り先へ遷移する。通常の登録では許可された `returnTo` または `/products` へ戻る（UI-01b-D14）。

### まとめて登録（UI-01b-D30、REQ-101、D-191）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。登録と値札交換を分ける。表の未確認結果を商品の送信済みと取り違えない。 この節の旧機種用の条件を新しい作業の根拠にしない。

商品一覧 → 商品登録 → 「まとめて登録」。通常の新規登録だけに置く。既存の編集・復元再登録・CSV は別の操作。単品の入力を黙って捨てず、表から戻る際も未保存の変更には §6.11 の確認を使う。入力途中の手動保存は入庫だけ。両方の表で各行のゴミ箱は行番号を読み上げ、該当行だけを外す（TD-1461）。入力表は [入庫](61-ui-receiving.md) と共用する。

1. 最初は1行。「＋ 行を追加」で末尾に1行を作り商品名へ移る。部門・単位・税率・選んだ取引先を次の行に提案し、各行で変更できる。既に入力した他の行を書き換えない。商品名、現物のJAN、税込売価、税抜原価を並べ、メーカー品番、取引先、レジ対象、在庫連動などの設定を行ごとに開ける。単品の入力検査・提案・明示選択の優先を守る。各欄の読み上げ名に行と項目名を含める。
2. JAN は確認前・番号なし・番号ありを区別。確認前は確定できない。「同じJANの色違いを追加」だけが確認済みの現物のJANを渡す。商品名・メーカー品番・数量・商品キーを複写しない。通常の追加はJANも空。自動で行をまとめない。行を外したら次の行、末尾なら前行か「＋ 行を追加」へ移る。確認内容が変わる編集で古い照合を無効にする。
3. 通常は商品だけ。「棚にある分を入力」を開いた行だけ単品の初期在庫と同じ検査を行う。開いたままの空欄は要入力。未指定は初期在庫の記録なし。入庫で開いた表はこの欄を持たず、実際の受取数と実原価を入れる。新商品の通常原価には実原価を提案し、手で直した後は連動させない。実原価と同じ額でも手動の印を保存する。再開後のレジ対象と在庫連動は保存値を優先し、JAN・単位の変更で上書きしない。
4. 「内容を確認」で [40](40-cmd-product.md) の照合結果を表示。同じJANを持つ商品（廃番を明示）と今回の各行を一緒に見せる。既存品なら新規行から外し、別品の場合だけ確認する。既存品の変更や初期在庫の転記はしない。全行を外したら確定不可。原価・数量は [共通規則](10-common-rules.md) を使う。先頭ゼロを含む番号を全桁表示する。
5. 「まとめて登録」後は処理中の二重操作を止める。行と欄を示すエラーなら全行を保って訂正する。結果不明なら編集を止め同じ要求で照合する。再起動後も表を開くたびに[未確認の登録結果](40-cmd-product.md)を先に調べる（TD-1453）。未確認なら日時・登録時の品名・行別の番号・警告を表示し、利用者が確認するまで新しい表を送れない。照合や確認の失敗は再試行を案内し、未登録と決めつけない。未送信の表は自動保存しない。確定前に終了した場合は結果も商品も残らない。控えを復元した場合は復元時点までの結果しか照合できず、それ以降の成否を推測しない。確定後は品名・各行の最終販売番号・番号の変わった既存品を示す。値札やレジ反映が必要な対象を区別し、再取得失敗は登録失敗と分ける。「結果を確認して続ける」は空の表へ、「結果を確認して一覧へ戻る」は UI-01b-D2 の一覧条件へ戻す。単品に未保存の入力があれば離脱確認を保つ。確認の記録が失敗したら結果を表示したまま再試行する。再読込みは D-052 の C1・C23。

### Edit

1. `commands.getProduct(productCode)` で既存商品を取得する。
2. editable fields:
   - `name`
   - `department_id`
   - `selling_price`
   - `cost_price_centi`
   - `tax_rate`
   - `maker_code`
   - `supplier_id`
   - `pos_stock_sync`
   - `stock_unit`（個数の単位の商品だけ。候補は個数の単位だけ、UI-01b-D23）
   - `plu_target`（D-028。off→on に変更した場合、その商品は PLU 未反映（plu_dirty=1）扱いになり UI-08 の差分に現れることを補足文言で示す）
3. read-only fields:
   - `product_code`
   - `jan_code`
   - `stock_quantity`
   - `stock_unit`（長さの単位の商品。UI-01b-D23）
4. 保存時は変更されたfieldだけをgenerated `ProductUpdateRequest_Deserialize`へ入れる（PRODUCT-PATCH-D1）。
   - 通常field: unchangedはomitted、valueは設定。nullもbackendではno updateだが、unchangedの代わりにnullを送らない。
   - supplier未指定へ戻す: `supplier_id: null`（Rustの `Some(None)`、clear）。
   - maker_code空へ戻す: `maker_code: null`（Rustの `Some(None)`、clear）。
   - clear可能fieldのunchangedはomittedにし、nullと区別する。
5. 廃番 / 復帰は edit mode だけに出す。状態は色だけでなく「廃番」「表示中」の日本語 badge と button label で示す。「廃番にする」は確認ダイアログ（`DiscontinueConfirmDialog`）を通し、「表示に戻す」は確認なしで直接実行する（UI-01b-D13）。
6. 第 5 セクション「価格履歴」で `commands.listPriceHistory(productCode, 10)` の結果を新しい順に表示する。「すべて表示」で limit 100 を再取得する。create mode では表示しない（UI-01b-D20）。

### 取引先ピッカーからの追加（Create / Edit 共通、UI-01b-D21）

- 取引先の選択は取引先ピッカー dialog（DSR-24）を経由し、『新しい取引先を追加』は picker dialog 内から既存 `CreateSupplierDialog`（`src/features/suppliers/components/CreateSupplierDialog.tsx` を正、`onCreated: (supplier) => Promise<void>` 契約へ統合）を開く。現行の inline 常設パネル（`showSupplierInput` state、独立した 3 つ目の実装）は撤去し、trim・空文字拒否・同名衝突・失敗時入力保持の validation は `CreateSupplierDialog` に委譲する。
- 入力 name は trim し、空文字は field error として CMD を呼ばない
- `commands.createSupplier(name)` 成功後は `listSuppliers` を再取得し、返された supplier を選択状態にできる
- 追加失敗時は入力を保持して再試行できる。既存の商品 form 保存値を失わない
- 改名・統合は UI-15（[78-ui-supplier-management.md](78-ui-supplier-management.md)）で扱う。約 80 社の事前一括投入は扱わない

## 7.6 Validation / Error / Recovery

Frontend validation:

- `name`: 空文字 → `商品名を入力してください`
- `department_id`: 未選択 → `部門を選択してください`
- `selling_price`: 0 未満または整数でない → `売価は0以上の整数で入力してください`。`999999` を越える → `売価が大きすぎます`
- `cost_price_centi`: 原価の欄が `^[0-9]+(\.[0-9]{1,2})?$`（前後の空白を除く）に合わない → `原価は0以上で、小数は2桁までで入力してください`。`999999.99` を越える → `原価が大きすぎます`（SPEC-UNIT-D5。欄の値は円、送る値は 1/100 円）
- `initial_stock`: create mode で 0 未満または整数でない → `初期在庫は0以上の整数で入力してください`
  - `m` の商品は m で小数 2 桁まで受けて cm に直す（0 は受ける、既定の `0` のまま登録できる）。error の文は [共通規則](10-common-rules.md) SPEC-UNIT-D3 の 0 を受ける欄の文 `数量は0以上で、小数は2桁までの m で入力してください`。個数の単位の商品は上の文。在庫の数量が `999999999` を越える → `在庫数が大きすぎます`
- `tax_rate`: `"10" | "8" | "0"` 以外 → `税率を選択してください`
- `stock_unit`: create mode で 10 個の code（UI-01b-D22）以外 → `数量単位を選択してください`。edit mode の個数の単位の商品は select が個数の単位だけを出す（UI-01b-D23。種類をまたぐ値は BIZ が拒み、保存の error に出す）
- 30 §4.3の発番待ちを受けたら、画面に再試行できる時点を示す。
- `jan_code` 非 null（create のみ、UI-01b-D17）: trim と正規化を適用した後の値が ASCII 数字 8 桁または 13 桁でない → `JANコードは13桁または8桁で入力してください`
- `jan_code` 非 null（create のみ、UI-01b-D17）: 桁数を満たすがモジュラス 10 チェックディジット整合でない → `JANコードのチェックディジットが一致しません。入力値を確認してください`
- 上記 2 検査の実体は `src/features/products/lib/jan-code.ts`（named export、UI-01b-D18 の suggest 評価 pipeline と共用）が所有し、`product-form-request.ts` への inline 実装は禁止する。

**enum 契約化（D-061）**: `tax_rate` / `stock_unit` の SSOT は generated union で、frontend は bindings 由来型を利用する。select guard・validation 文言・UI 挙動は不変。

Error recovery:

- 部門候補取得失敗: 部門必須のため保存不可。再読み込み / 一覧へ戻る導線を出す。
- 取引先候補取得失敗: 警告を出す。取引先未指定なら保存可能（復元の後の再登録で前の取引先がある品は保存しない。§7.5 Create 2a）。
- 復元の後の再登録で `restore_missing_products` を読めない: form を出さず、再試行と「復元の後に直す品」の一覧へ戻る導線を出す（§7.5 Create 2a）。
- `getProduct` not found: form を出さず「商品が見つかりません」を表示し、一覧へ戻る導線を出す。
- save validation / duplicate: field error または form-level alert を出し、入力値は保持する。
- save internal error: form-level alert を出し、保存ボタンを再度押せる状態に戻す。
- 取引先追加エラー: inline error を出し、取引先名と商品 form の入力を保持して再試行可能にする。
- 商品 form の初期値 / 読込み値を baseline として `useUnsavedChangesWarning` へ接続し、create / update 成功時は一覧遷移前に提出値へ baseline を同期して離脱ガードを解除する（UI-USW-D1）。

## 7.7 Non-scope / Follow-up

- 商品コードの手入力登録。
- edit mode での `stock_quantity` 変更。
- 長さの表示の切替 UI（長さの単位は `m` だけで、表示は m の形。SPEC-UNIT-D3）。
- dedicated scanner UX / 連続スキャン検知。
- supplier / department select の shared component 化。
- ISBN-10の正規化は対象外。

## 7.8 Test Focus

- route mode: `/products/new` は create、`/products/$code/edit` は edit。
- generated command: `createProduct` / `updateProduct` / `toggleDiscontinue` / `listSuppliers` が binding に存在する。
- generated patch contract: `ProductUpdateRequest_Deserialize`の全propertyがoptionalで、builderの戻り値と`commands.updateProduct`入力がこの型へcastなしで直結する（PRODUCT-PATCH-D1）。
- 通常・JAN無し・別品追加・応答喪失後の再送。
- edit payload: read-only fieldsを送らず、通常fieldのunchangedをomitし、`stock_unit` は登録の単位が個数の単位の商品で変えたときだけ送り（UI-01b-D23）、`supplier_id` / `maker_code`のomitted/null/valueを区別できる。
- 長さの単位（`stock_unit='m'`）時の `pos_stock_sync=false` 提案と手動 override。
- 原価の 1/100 円（`83.33` → 8333、修正の画面の初期値 `83.33`）、税抜の label と説明、「袋の値段から出す」の補助（個数の単位だけ、`m` で閉じて隠れる、開き直すと空、保存の request に入らない）（UI-01b-D22・D24、SPEC-UNIT-D5）。
- 部門取得失敗 / 取引先取得失敗 / `getProduct` not found / duplicate save error の復旧。
- UI-01b-D26は取消で変更なし、追加で既存品も再取得し、キー・連動を維持する。
- UI-01b-D27: 復元の後の再登録は、案内に品名が出て、復元の前の値が欄に入って開き、直した値で保存できる。復元の値でオフの「POS販売で在庫を減らす」は、数量単位だけを別の個数の単位に変えて保存してもオフのまま。在庫が要再確認だった品は、初期在庫の欄の下に当時の範囲が出る。レジの二択は未選択。同じ名前の無い部門・取引先は未選択で前の名前を名指し、選ぶまで保存しない。`previous` が `null`・行が無い組は通常の初期値で開く。一覧の読取りの失敗は form を出さない。route は商品キーと店内コードだけを渡す。
- UI-01b-D29: 復元の前の在庫数を入れて開いたときだけ、初期在庫の欄の下に、順の案内と、初期在庫を棚の数に合わせる案内が出る。`previous` が `null` の行と通常の新規には出ない。
- 廃番状態は日本語 badge + button label で示し、色だけにしない。
- form は create で基本 4 セクション、edit で「価格履歴」を加えた 5 セクションに分かれ、h2 見出しを持つ（UI-01b-D10 / D20）。
- read-only 入力（商品コード / edit の JANコード・現在庫）は `readonly` 属性を持ち、数量単位 select は、個数の単位の商品は個数の単位だけの候補で変更でき、長さの単位の商品は `disabled` で押せず今の語が読める（UI-01b-D11・UI-01b-D23）。
- 必須項目（商品名・部門・売価・原価、create 時は初期在庫）のラベルに `（必須）` が含まれる（UI-01b-D12）。
- 「廃番にする」は確認ダイアログを出し、キャンセルで状態が変わらない。「表示に戻す」は確認なしで直接実行する（UI-01b-D13）。
- 保存成功時に `toast.success`（`id: "product-save-success"`）が navigate より前に発火する（UI-01b-D14）。
- UI-01b-D20: edit mode のみ第 5 セクション「価格履歴」が表示され、直近 10 件と「すべて表示」100 件を新しい順に取得する。create mode では表示しない。
- UI-01b-D21: 取引先ピッカー dialog 内の「新しい取引先を追加」から `CreateSupplierDialog` を開き、trim・空文字拒否・同名既存行返却・候補再取得・失敗時入力保持が成立する。改名・統合は UI-15（[78-ui-supplier-management.md](78-ui-supplier-management.md)）で扱い、約 80 社の事前一括投入は扱わない。
- Windows native L3: 日本語入力、Tab 移動、保存後遷移、廃番 / 復帰の視認性。

## 7.9 変更履歴

| 日付 | 版 | 内容 |
|---|---|---|
| 2026-12-11 | 店内コードの①（PR #350） | UI-01b-D29（初期在庫の欄の下の、売上の取込みを先にする順の案内と、初期在庫を棚の数に合わせる案内。TD-1286・TD-1289）を追加。廃番の印は欄に入れない（TD-1288）。在庫が要再確認だった品は範囲を見せる（TD-1292。UI-01b-D27）。UI-01b-D28 は欠番: 予約の無い控えに無い品を新しい番号で登録する入口（TD-1287）は、TD-1291 で次の lane へ移した（[backlog](../backlog.md#restore-unreserved-register)）。§7.5 Create 2a・§7.6・§7.8 を合わせた（設計だけ。実装は計画の固定の後）。 |
| 2026-12-11 | 店内コードの①（PR #350） | UI-01b-D27（復元の後の再登録を、復元の前の値を入れた状態で開く。TD-1284・TD-1285）を追加。§7.3 に再登録の search を書き、§7.5 Create 2a・§7.6・§7.8 を合わせた（設計だけ。実装は計画の固定の後）。 |
| 2026-10-31 | JAN が重複したときの独自コードでの新規登録の lane の実装（PR #212） | UI-01b-D26 と §7.2 の file tree の印を「D-141 proposed・実装済み」にした（D-141 の Status は owner の確認まで proposed）。ダイアログの高さの上限と文の scroll・button の固定を UI-01b-D26 に足した（Final Review の是正）。 |
| 2026-10-27 | JAN が重複したときの独自コードでの新規登録の lane の起票（D-141） | UI-01b-D26（JAN を他の商品が使っているときの確認のダイアログと、独自コードで送り直す道）を追加（proposed・未実装）。冒頭の共有 JAN の項の field を `pos_stock_sync` だけにし、UI-01b-D25 の「商品コードの重複で止まる」、§7.5 Create 5・§7.6・§7.8 を合わせた。 |
| 2026-10-27 | 画面の小口の実装（PR #210） | D-118 の節の 2 つ目の項（在庫連動を始める拒否の案内の場所・見出しと文・focus）を実装済みの記述にした（[Plan Packet](../plans/2026-10-27-stocktake-screen-fixes.md)）。 |
| 2026-10-21 | 原価の lane の実装（PR #184） | UI-01b-D22 の 10 個の単位・税抜の label と説明・原価の 1/100 円の入力、UI-01b-D24 の補助、UI-01b-D6 の長さの単位（m）を現行の記述に直した。§7.6 の `cost_price_centi` の検証の文と上限、§7.7・§7.8 の `cm` の記述を直した。 |
| 2026-10-21 | 原価の lane の起票（D-128） | UI-01b-D22 に原価の lane の後の原価の label（`原価（税抜、必須）`）と価格の節の説明を置いた（原価は税抜、店の答え TD-331）。UI-01b-D24 に、補助を開き直すと 2 つの欄が空から始まることを足した（proposed・未実装のまま）。 |
| 2026-10-17 | JAN の別名の design lane（D-122） | UI-01b-D25（商品フォームは前の JAN の問いを出さず、edit の JAN は読取専用のまま、create で別名の JAN を入れたときの扱い）を追加。 |
| 2026-10-17 | 単位の語の直しの lane の起票 | UI-01b-D23 に、送る判定を登録の単位で行うこと、在庫の節の説明文 3 つ、「現在庫」の欄の語、productUpdate の無効化の範囲の外の画面の語を足した（proposed・未実装、D-119。D-119 の Final Review の P3〈Fable #1〉の是正を含む）。Plan Review round 1 の是正で、長さの単位の商品の select の候補の文を外し（disabled の並びは決めない）、UI-01b-D11 と §7.8 の「数量単位 select は disabled を維持」に本 lane の後の規則を proposed で添えた。 |
| 2026-10-17 | 単位・数量・原価の精度の見直しの design lane | UI-01b-D23（個数の単位の商品の単位の語を edit mode で直す）と UI-01b-D24（原価の「袋の値段から出す」の補助）を追加し、UI-01b-D5 の読取専用を D23 が置き換えると書いた（proposed・未実装、D-119）。 |
| 2026-10-08 | 単位の拡張 design lane | UI-01b-D22 の `玉`・原価の小数を owner の決定（D-113 J1・J2、TD-195）に改めた。 |
| 2026-10-07 | 単位の拡張 design lane | UI-01b-D22 を追加（proposed・未実装、D-113）: 数量単位 12 種、長さの単位の価格欄の `1 m あたり`、初期在庫の m 入力、価格の節の説明の文。 |
| 2026-09-10 | PR #50 | 取引先ピッカー runtime を反映し、CreateSupplierDialog の canonical path を suppliers 配下へ統合。 |
| 2026-09-10 | PR #49 取引先ピッカー design | 取引先選択を DSR-24 経由へ改訂。独立した 3 つ目の inline 実装の撤去と CreateSupplierDialog への validation 委譲を明記。 |
| 2026-08-22 | 価格改定支援 design-first | SPEC-PRV-D6 / D9 を昇格。UI-01b-D7 を inline 追加対応へ改訂し、UI-01b-D20（価格履歴）/ D21（取引先追加）を追加。 |
| 2026-08-11 | JAN 専用欄正規化 design | UI-01b-D16〜D18 を追加（JAN 欄の全角→半角正規化 / 保存時 JAN-8/13 + チェックディジット validation / PLU 提案の正規化後評価と BIZ 二重実装契約）。§7.5 / §7.6 / §7.7 を整合。実装は後続 PR。 |
| 2026-08-03 | UI safety net implementation | 商品 form の dirty 判定を共通離脱ガードへ接続し、保存成功時の baseline 同期を実装。 |
| 2026-06-09 | UI-01b Design Phase | TanStack Router route、generated command 方針、supplier 候補、JANなし商品コード、edit read-only fields、cm / m defer、Windows native L3 を Design Phase 基準で整理。 |
| 2026-06-12 | UI-01b polish | UI-01b-D10〜D12 を追加（4 セクション分割、read-only 表示、必須項目ラベル）。§7.2 を実装構成へ更新。 |
| 2026-06-12 | UI-01b polish | UI-01b-D13 を追加（廃番にするの確認ダイアログ、表示に戻すは直接実行）。§7.5 step 5 を整合。 |
| 2026-06-12 | UI-01b polish | UI-01b-D14 を追加（保存成功 toast）。§7.5 Create step 6 を整合。 |
| 2026-06-12 | PR #95 Codex P2 対応 | §7.5 Create step 4 を更新: 自動提案（`onPosStockSyncSuggest`）と利用者 override（`onPosStockSyncChange`）を分離。pcs→cm で false 提案、cm→pcs で true 復元。touched=true 後は提案を発火しない。 |
| 2026-07-03 | D-028 Design Phase | §7.5 Create 4b と Edit editable fields に `plu_target`（レジにバーコード登録する）を追加。JAN 13桁数字判定からの初期値提案 + 変更可、off→on で PLU未反映扱い。実装は後続 R3 PR。 |
| 2026-06-12 | PR #95 lost update 修正 | `ProductFormProps.onValuesChange` を `(values: ProductFormValues) => void` から `React.Dispatch<React.SetStateAction<ProductFormValues>>` に変更。`update()` を functional update（`onValuesChange((prev) => ({ ...prev, [key]: value }))`）に変更し、同一 tick の連続 state 更新（単位変更 + POS 同期提案）による lost update を解消。 |
| 2026-06-25 | UI-02 L3 feedback | 説明書作成時に、商品登録は商品マスタ作成、入庫記録は通常仕入の在庫加算であることを明記する注意を追加。 |
| 2026-07-29 | PRODUCT-PATCH-D1 follow-up | §7.1 / §7.4 の UI-01b command statusを現行generated bindingに同期。 |
| 2026-08-16 | PR #79 | Design-system adjacency: UI-01b-D13の先例参照をDSR-07 / component catalog ⑧へ正本化。 |
