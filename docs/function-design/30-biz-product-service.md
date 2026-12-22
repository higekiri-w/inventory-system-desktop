## 4. BIZ-01: 商品管理ロジック

### 計数の置き場と在庫の求め直しの契約（D-118。(a) と b1 で実装済み）

[棚卸しの数の置き場と在庫の求め直しの ADR](../adr/2026-10-16-stocktake-count-placement.md)（SPEC-STK-CNT-D2・D4・D8）の BIZ-01 の側。旧 ADR（時点証拠）の版・非連動化の記録・`ej_unverified` による有効化の拒否と既定値 false・本番前 preflight は持たない（置き換えた）。(a)（ADR SPEC-STK-CNT-D12）で入ったのは 1 つ目の項目（`ProductUpdates.stock_quantity` を外し、初期在庫の movement〈業務日は登録した TX の PC の今日〉と `recompute_stock`）。共有 JAN と在庫連動を始める検査の項目は b1（[Plan Packet](../archive/plans/2026-10-22-stocktake-count-runtime-b1.md)）で入った。

- 汎用 `ProductUpdates` の `stock_quantity` 欄は外した（[20](20-io-product-repo.md)。production で `Some` を渡す呼出しは無かった）。create と商品一括 import の新規行は、初期数量を初期在庫の movement（`business_date` = 登録日、`phase=0`）として同じ TX で INSERT し、[31](31-biz-inventory-service.md) の `recompute_stock` で写しを書く。商品一括 import の既存商品の上書きは在庫を変えない（今のまま）。
- 同じ元JANの品は各品の連動を保つ。登録とCSVの割当検査は§4.2–3・§4.8–9。
- 在庫連動を始める（SPEC-STK-CNT-D8）: 既存の商品の false → true は、連動なしで取り込んだ Z004 の売上（`sale_records`、`is_voided=0`、`stock_linked=0`、個数 ≠ 0 か金額 ≠ 0）が全て効く計数に確実に入っている（ADR D3 の判定表で「入る」）ときだけ許す。「入っていない」か「決まらない」売上があるとき、効く計数が衝突しているとき、効く計数が無く連動なしの売上が 1 件でもあるときは `recount_required` で拒否し、message「連動しない間の売上があります。今の数を入れてから在庫連動にしてください」と回復先（[40](40-cmd-product.md) の回復型。進行中の棚卸しにその商品の明細があれば action `active_count`、なければ `count_now`）を返す。効く計数が無い商品は、連動なしの売上が 1 件でもあれば拒否する。true → false は記録も確認も要らない。`pos_stock_sync` の既定値（新規の商品・商品一括 import の省略時の true、DB の `DEFAULT 1`）は変えない。

既存の価格改定・supplier・PLU の枠（D-117 で解放しない。[33 §16.6](33-biz-plu-export-service.md)）・初期在庫の意味は不変。拒否理由と回復先は[共通 error の新契約](40-cmd-product.md)で型付きに渡し、DB / 数量範囲外は従来の失敗経路で TX 全体を戻す。

### 単位と原価の精度の契約（D-113、BIZ-01-D8）

[共通規則](10-common-rules.md) SPEC-UNIT-D1・D5・D10・D11 の BIZ-01 の側。単位・原価の 1/100 円・上限・商品 CSV の単位と初期在庫と原価は現行の契約。

- `stock_unit` は 10 個の code の `ProductStockUnit`（`ball` を含む。`決定（owner、D-113 J1）`）。create の検証は wire の enum のまま。update と商品 CSV の上書きは個数の単位どうしの変更だけを許す（下の 2 つの段）。`roll`・`cm` は開発・試験 DB の作り直しの起点（vB）で一覧から外した（D-119・D-128。共通規則 SPEC-UNIT-D1）。
- （D-119。owner の決定 U2 = b）update と商品 CSV の上書きで、個数の種類の単位どうしの変更だけを許す（共通規則 SPEC-UNIT-D2）。`ProductUpdateRequest` に通常 field の `stock_unit: Option<ProductStockUnit>`（omitted / null は更新しない）を足し、`ProductUpdates.stock_unit` で UPDATE する。検査は §4.4 の手順 2 で（手順 2 の今の検査〈商品名・売価・原価・部門・取引先〉の後）、値を持ち今の単位と違うとき、今の単位と新しい単位がどちらも `stock_unit_kind` = `Count` でなければ `ValidationFailed("在庫単位は個数の単位どうしでだけ変えられます")`。値が今の単位と同じなら、省くのは `stock_unit` の SET と detail_json の key `stock_unit` だけ（通常の UPDATE とログ行は §4.4 の手順 5・6 の今の契約のまま。BIZ-01-D7 の「変更した」の規則）。在庫・明細・価格は変えない（個数の単位の価格の基準数量はどれも 1）。単位の変更は `plu_dirty` の理由にならない（PLU の file は単位を持たない。§4.4 の手順 4 の売価の変更・手順 4b の対象化・手順 4c の名称・部門・税率の変更だけが立てる）。操作ログは BIZ-01-D7 の規則で key `stock_unit` に `{"old": code, "new": code}` を書く（商品 CSV の上書きの経路も同じ形、下の上書きの段）。
- 原価は `cost_price_centi`（1/100 円、`決定（owner、D-113 J2）`。原価の lane、D-128）。create・update・revise_product_price・CSV 取込みの検証は「0 以上、`99999999`（`999999.99` 円）以下」（[共通規則](10-common-rules.md) の「入力の上限と安全な整数の範囲」）。上限を超えたら `ValidationFailed("原価が大きすぎます")`（CSV は preview の行の error）。price_history の原価も 1/100 円。原価を書く操作ログは 2 つで全部: BIZ-01-D7 の商品修正のログと、`revise_product_price` の `product_price_revise` のログ（一括の価格改定と入庫の原価差分のダイアログ〈UI-02-D15〉から書く）。どちらも detail_json の原価の key は `cost_price_centi`、値は 1/100 円の整数（同じ key に円と 1/100 円が混ざると、後から区別できない。ログは書き換えない契約）。原価の 1/100 円は開発・試験 DB を作り直した起点で入れる（D-119、22 §16 の vB）ので、key `cost_price`（円）の記録はその DB に無く、読む側（[74](74-ui-operation-logs.md) §74.8）は `cost_price_centi` だけを知ればよい。
- 売価・原価・初期在庫の上限（共通規則の同じ節）: create・update・revise_product_price・CSV 取込みの売価は 0 以上 `999999`（越えれば `売価が大きすぎます`）、原価は 1/100 円で 0 以上 `99999999`（`MAX_COST_PRICE_CENTI`。越えれば `原価が大きすぎます`）、create と CSV 取込みの初期在庫は 0 以上 `999999999`（越えれば `在庫数が大きすぎます`。`m` の行は cm にした後の値で比べる）。CSV は preview の行の error にし、commit は wire の行を信頼せず TX の中で同じ上限を確かめて、越えれば `ValidationFailed` で TX 全体を戻す。初期在庫の負は、create が `初期在庫は0以上で入力してください`、商品 CSV（preview の行の error と commit）が `初期在庫の値が不正です: '{値}'`。
- 一括インポート（§4.8・§4.9）の任意列 `在庫単位` は、前後の空白を除いた値が 10 個の code か表示の語（`個` `枚` `本` `袋` `箱` `組` `セット` `玉` `丁` `m`）なら code に直す。空は `None`（INSERT で `pcs`、今どおり）。それ以外は preview の行の error `在庫単位が正しくありません: {値}`（commit も新規の行の単位を 10 個の code と確かめる）。vB で外した `cm`・`巻`・`roll` の行の error には、preview と commit の両方で `retired_stock_unit_hint` の直し方を添える（共通規則 SPEC-UNIT-D10）。
- 上書き（§4.9 の `overwrite_codes`）の単位（D-119）: 正規化した `在庫単位` が既存の商品の単位と違う行は、今の単位と CSV の単位がどちらも個数の種類なら単位を `ProductUpdates.stock_unit` で上書きする。種類をまたぐか、どちらかが長さの単位なら行の error `在庫単位は個数の単位どうしでだけ変えられます（登録: {登録の語}、CSV: {値}）`。commit は wire の行を信頼せず、TX の中で同じ規則で再検証し、外れれば `ValidationFailed` で TX 全体を戻す（文の `{値}` は wire の行の code）。wire の行の単位が 10 個の code に無ければ、新規の行と同じ `在庫単位が正しくありません: {code}` で TX 全体を戻す（preview は code に正規化した行だけを返すので、preview を通らない wire にだけ当たる）。空は今の単位のまま。種類をまたいで上書きできると、`m` の商品を `ball` で上書きしたときに在庫の 100 が 100 cm から 100 玉に、過去の入庫の明細（今の単位を JOIN して金額を求める）の意味も変わる。
  - `plu_dirty`: 上書きの行が、上書きで書く列（§4.9 の手順 2 a. の UPDATE が書く JAN・商品名・部門・売価・原価・税率と、CSV が値を持つときだけ書く取引先・メーカー品番・在庫連動・PLU対象）のうち `在庫単位` の他は全て既存の商品と同じ（単位だけの変更）なら `plu_dirty` を変えない（単位の変更は `plu_dirty` の理由にならない、上の update の段と同じ）。それ以外の上書きの行は §4.9 の手順 2 d. のとおり `plu_dirty=1`。
  - 操作ログ: 単位を変えた商品ごとに、同じ TX の中で `product_update` のログを 1 行書き、summary は商品修正と同じ `商品を更新しました: {商品コード}`、detail_json は BIZ-01-D7 の形で key `stock_unit` だけを持つ（`{"stock_unit":{"old":code,"new":code}}`。同じ行で他の列が変わっても、上書きの経路は単位の key だけを書く。他の列の前後は今どおり記録しない）。§4.9 の手順 4 の件数の要約のログ（TX の外）は今のまま。理由: 商品修正の経路と同じ種類・同じ形なので操作ログ画面の読み方が 1 つで済み、TX の中なので単位を変えた commit にだけ必ず残り、商品ごとに元の単位を追える（件数の要約に前後の一覧を入れる案は TX の外で、書けなかったときに元の単位を失う）。
- `初期在庫` は、同じ行の正規化した `在庫単位` が `m` なら m の数として SPEC-UNIT-D3 の入力の規則で cm にする（`25` → 2500、`26.15` → 2615、`25.155` は行の error `初期在庫の値が不正です: '25.155'`）。それ以外の単位と空は今の整数の parse のまま。`在庫単位` が行の error の行は `初期在庫` を読まない（単位が決まらない）。Coordinator が店の事実（台帳 L-214）から決めた（2026-10-08）。`原価` の列は小数 2 桁までの円を `parse_hundredths`（`初期在庫` の m と同じ関数）で 1/100 円にする（SPEC-UNIT-D5・D10。行の error の分け方は D10）。`売価` は整数のまま。
- 在庫計数 Excel の売価・原価は税抜で、アプリの売価は税込（台帳 TD-166）。Excel から作る CSV の換算は初期投入の作業の範囲で、本契約は CSV の値をそのまま読む。

### 4.1 モジュール構成

```
src-tauri/src/
  biz/
    mod.rs
    product_service.rs  -- 商品管理の業務ロジック
```

### 4.2 create_product

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: 商品・必要な店内コード・初期在庫を同時に登録する。

**シグネチャ**:
```
fn create_product(conn: &mut DbConnection, req: ProductCreateRequest) -> Result<ProductCreateResult, BizError>
```

**ProductCreateRequest構造体**:
- jan_code: Option<String>（元JAN）
- name: String
- department_id: i64
- selling_price: i64
- cost_price_centi: i64
- tax_rate: ProductTaxRate（"10" / "8" / "0"）
- stock_unit: ProductStockUnit（10 個の code。共通規則 SPEC-UNIT-D1）
- initial_stock: i64（0なら在庫なし）
- maker_code: Option<String>
- supplier_id: Option<i64>
- pos_stock_sync: bool
- plu_target: bool（BIZ-01-D2 の提案または利用者が明示した値）。
- 初回送信前に用意した idempotency_key、別品追加時は表示した既存品のキーと確認。
- 復元後の再登録に限り、欠落品の不変キーと予約の店内コードを文字列の組で渡す（TD-1229）。

**ProductCreateResult構造体**:
- product_code、instore_code（未割当はnull）、群で割当が変わった既存キー。
- warnings: Vec<String>（商品登録時の通知）。

**処理ステップ**:
1. **バリデーション**
   a. name が空文字 → BizError::ValidationFailed("商品名は必須です")
   b. selling_price < 0 → BizError::ValidationFailed("売価は0以上で入力してください")
   c. cost_price_centi < 0 → BizError::ValidationFailed("原価は0以上で入力してください")
   d. tax_rate / stock_unit は wire 境界で `ProductTaxRate` / `ProductStockUnit` として型検査済み
   e. department_idの存在チェック → product_repo::find_department_by_id()。None → BizError::ValidationFailed("指定された部門が存在しません")
   f. supplier_idがSomeの場合 → 存在チェック。None → BizError::ValidationFailed("指定された取引先が存在しません")
   g. jan_codeがSomeの場合 → BIZ-01-D1 の JAN 形式検証（ASCII 数字 8/13 桁 + チェックディジット。違反は ValidationFailed）

**enum 契約化（D-061 / D-064、二層化）**: wire 経路（CMD 境界の request/response）は tax_rate/stock_unit を generated enum で型検査する。一方、file 由来の `ImportRow.tax_rate: String` / `stock_unit: Option<String>` は維持する。file 経路の値域 guard は BIZ が持つ: tax_rate と stock_unit（preview が code か表示の語を code に正規化し、missing / 空文字は `None` のまま保持して INSERT 時に `"pcs"`、一覧に無い値は行の error。BIZ-01-D8）。

**設計判断（BIZ-01-D1、JAN 形式 validation、2026-08-11。適用の経路は 2026-10-27 に BIZ-01-D10 で改めた）**: step 1g として jan_code が Some の場合の形式検証を追加する。適用は手入力 create 経路と商品 CSV の取込み（preview_import の行の検証と commit_import の TX を開く前の再検証。BIZ-01-D10、D-140。判定は下の core validator を共有し、文は経路ごとに持つ）。Z004 の取込み（商品を作らない）と既存 DB 行は対象外。edit は jan_code 変更不可（product_repo 契約）のため対象外。検証対象は受領済みの正規化後 wire 値であり、trim と全角→半角正規化は 51 UI-01b-D17（frontend）が実行済み、BIZ は再正規化しない。検証内容 = ASCII 数字 8 桁または 13 桁、かつモジュラス 10 チェックディジット整合。違反は `ValidationFailed`（文言は 51 UI-01b-D17 の 2 文言と完全一致）。チェックディジット判定は BIZ 所有の core validator（新設 module）が行い、CASIO adapter（io/plu_formatter）の CV17 出力検証関数は共有しない — adapter 詳細を core 契約へ昇格しない（[ARCHITECTURE.md POS Adapter Boundary](../ARCHITECTURE.md) / D-023）。EAN-8 は 7 桁データ部の先頭桁（idx 0）に重み 3 を割り当てる交互配分（idx 偶数 = 3 / 奇数 = 1）で、EAN-13（idx 偶数 = 1 / 奇数 = 3）とは重み配分の偶奇が逆である（既存 adapter 関数のコピー実装禁止）。core validator（BIZ）/ frontend validator（51 の `jan-code.ts`）/ adapter validator（IO-04）は同一 GS1 標準の意図的独立実装とし、golden 独立転記 oracle は 2 profile で拘束する: EAN-13 は三側共通（valid `4901234567887` / invalid `4901234567890`、偶奇反転 mutation の kill case = `4901234567887`）、EAN-8（GS1 公表例 `96385074` / synthetic `49123456`、kill case = `49123456`）は 販売番号を検証する三側で照合する。ISBN-10 は許容しない（本は 13 桁 JAN で登録 = owner 裁定 2026-08-11）。

**BIZ-01-D2**: 新規登録のフォームと CSV では、元JAN（`jan_code`）があり販売番号（§4.3）が有効なら `PLU対象` に `1` を提案する。共有元JANと店内コードの両方がある品もこれに含む。元JANがなく店内コードだけの品は `0` を提案する。フォームでの操作と CSV の明示値 `1` / `0` を優先する（D-189）。復元後の再登録は51 §7.5の明示選択を受ける（TD-1259）。

2. 書込みロック下で再送キーと要求の fingerprint（再登録では指定したキーと番号も含む）を照合する。同じ要求なら保存済みの結果を返し、同じ鍵で別の内容なら拒否する。
3. 再送に該当しない復元後の再登録では、同じ書込みロック下で指定キーの商品が欠落したままか、予約の発行先キーと13桁の番号が指定の組に一致するかを照合し、§4.3の衝突検査を通す。商品が既にある場合や照合に失敗した場合は書込み前に拒否する。一致した組をそのまま使って手順4へ進む。新しい番号を振らず、採番位置も進めない。
   通常の新規単独品は元JANをキーにする。JAN無し・共有群の新規行は§4.3の店内コードをキーにする。同じ元JANの候補を不変キーと品名の組で返す。確認画面が返したキー集合を、書込みロック下の候補集合と照合する。差があれば変更前に新しい候補で再確認を求め、一致した群に限り、同じTXで未割当の既存品にも番号を振る。既存キー・元JAN・FK・連動設定・発行済み番号を保つ。販売番号が変わった対象品を未反映にする。

4. **productsにINSERT**
   - NewProduct構造体を構築してproduct_repo::insert_product()を呼ぶ
   - plu_dirty = true, plu_exported_at = None
   - pos_stock_sync = req.pos_stock_sync
   - plu_target = req.plu_target（D-028。plu_target=0 の商品は plu_dirty=true のままでも抽出・通知クエリの plu_target 条件で対象外になるため、plu_dirty の値は分岐しない）

5. **初期在庫の記録**（initial_stock > 0 の場合のみ）
   - inventory_repo::insert_movement() を呼ぶ
   - movement_type = "receiving", quantity = initial_stock, stock_after = initial_stock
   - reference_type = None, reference_id = None（初期投入は特定の入庫記録に紐付かない）
   - note = "初期在庫投入"

6. **棚卸し中チェック**
   - stocktake_repo::find_active_stocktake() を呼ぶ
   - Some(stocktake) → stocktake_repo::insert_stocktake_item() を呼ぶ
     - stocktake_id = stocktake.id, product_code, system_stock = initial_stock, actual_count = None

7. **操作ログ記録**
   - system_repo::insert_operation_log() を呼ぶ
   - operation_type = "product_create"
   - summary = "商品を登録しました: {name} ({product_code})"
   - detail_json = None

8. 再送キー・fingerprint・商品と発行番号を含む結果を保存してCOMMIT。

9. **結果返却**
   - 再送表に同じTXで保存した商品キー・番号を返す。

**エラーハンドリング**:
- バリデーション失敗 → BizError::ValidationFailed(message)。トランザクション開始前なのでROLLBACK不要
- 商品・予約・再送結果・初期在庫・PLU未反映のどれかが失敗すれば全体を戻す。確定前は印刷不可。
- DB操作失敗（INSERT等）→ RAII自動ROLLBACK → BizError::DatabaseError(DbError)
- 棚卸しアイテム追加失敗 → RAII自動ROLLBACK → BizError::DatabaseError(DbError)

**BIZ-01-D11**: 同じ品の二重登録を避ける確認では、既存品を選んで戻れる。群追加は§4.2手順3で行う。

#### 表の新規登録（BIZ-01-D12、REQ-101、D-191）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

番号の照合は [40](40-cmd-product.md) から BIZ-01 が受け、[20](20-io-product-repo.md) の完全一致で候補を返す。表の再送・未確認の照会と確認も BIZ-01 が担当し、IO で商品と再送表を読み書きする。

- [40](40-cmd-product.md) の表全体が一つの要求。空表、空または重複した行識別子を拒否。入力検査、JANの正規化後の検査、番号なし、単位、上限、レジ対象は単品と同じ。復元再登録の指定や既存品への上書きは受けない。
- 書込みロックを取る。再送は [再送表](../db-design/master-tables.md) で照合し、同じ内容なら商品が変わっていても元の結果を返す。次に全行を検査。元JAN別に既存の不変キー（廃番込み）と表の行識別子をまとめ、確認された集合と照合する。既存があるか新規が複数なら別品の確認が必要。確認後に変わったら新候補を示して全体を戻す。番号なし同士は群にしない。
- 新規行の順で §4.2 手順3〜7を同じトランザクション内で共用する。先に同じ表で作った行だけを照合済みの群に加える。単品の公開関数をループしない。初期在庫は単独表の指定行だけ、入庫経由は初期在庫を指定せず、初期在庫の記録も作らない。棚卸し中は新商品を未計数で追加。基準日後の初期在庫の選択は D-167 (5) のまま。
- 登録表と [入庫確定](31-biz-inventory-service.md) も §4.3 の書込みの入口。全行の元JANを発番時の競合検査に含める。発番待ち、番号不足、占有の増加なら行と理由を返し全体を戻す。既存品の不変キー・取引履歴を保ち、番号が付いた品のレジ未反映を記録する。
- 先頭行が当初単独でも次の行で番号が付く。全行を書いた後で確定番号を読み、行ごとの対応と既存品の変更を区別して返す。単独表は同じ要求の再送を先に照合する。別の未確認結果があれば新規登録を止める。登録時の品名を含む結果と未確認の印を業務記録と同じトランザクションで保存し確定する。確定前に落ちれば全部が戻り、確定後に応答を失えば再起動後も結果を確認できる。表示だけで印を外さない。入庫では呼出し元が入庫・ログ・結果を一緒に確定する。途中の失敗は採番位置・予約・棚卸し行・ログも戻す。

### 4.3 店内コードの発番（BIZ-01-D6、D-188）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

形式は `24`＋発番時の部門2桁（01〜21）＋店全体で振る仲間5桁（00001〜99999）＋枝番3桁（001〜999）＋EAN-13の検査数字。BIZは既存のJAN検証を共用する。販売番号は `instore_code ?? jan_code`。全桁ゼロを除くASCII数字8/13桁で検査数字が合うことを確認する。商品キーで補わない。

群は現在の元JANで決め、元JAN無しは1品1群。所属は products.department_id で決める。既発行番号の部門を読み取って使わず、部門変更でも振り直さない。仲間・枝番の桁は持込み・回復時の照合と繰上げだけに使う。新しい仲間・枝番は在庫DBの予約表（master §1）の次の値を使い、別部門でも同じ組を予約できない。

②・③は `check_instore_assignment(conn, product_code, instore_code)` で発行先と予約を照合する。照合できれば利用可、できなければ予約を残して理由とキー・番号を返す（71 §71.7 手順6a）。`find_products_by_sales_number(conn, number)` は店内コードの予約・割当を先に照合し、該当する予約・割当がなければ元JANで候補を引く。割当不一致を元JANの検索で救済しない。

発番待ちの間は、新しい番号を要する商品登録とCSV準備を、理由を識別できる結果で予約前に拒否する。再開条件は33 §16.3。

発番・持込み・元JAN訂正とも、番号の占有は「書いた後の状態」の1か所で守る。番号の使い方は、品の不変キー・元JAN・店内コード、予約（廃番・準備だけを含む）、レジの枠（`plu_slots` の記録と、SDで観測したが記録に無い番号。33 §16.3）、商品CSVの準備・確定で入力された対象外行の外部番号で、`instore_code::read_number_uses` が商品・予約・枠・観測の記録から1回で読む。書込みの入口（フォームの登録・色追加・再登録、CSVのpreview・確定・準備、D-191 の表登録と新商品を含む入庫確定）は、TXの頭で状態を読み、書き、書いた後にもう一度読んで、`instore_code::new_violations` が返す新しい一致があれば何も残さずに止める（採番位置も戻る）。13桁全体を双方向に見る。両方の使い方が書く前からあった組は見ない（その書込みが作った一致だけを止める）。新しい発番（`instore_code::issue`）は、書く前に読んだ状態にある番号を飛ばす（準備は同じCSVの全行の番号と対象外行の外部番号も飛ばす）。発行番号を商品キーにするかによらず、準備だけの品も含め、別番号の予約の発行先キーになっている候補も飛ばす。後から発番した品が先に準備した写しの確定を妨げないようにする。既存のキーを指定したときの予約の再利用は変えない。同じ番号の2つの使い方の一致を許すかは、純粋関数 `instore_code::allows_pair` の1か所が決める（DBを読まない。引数は2つの使い方と、その番号の書く前・書いた後の使い方の全部）:

| 組 | 許す条件 |
|---|---|
| 元JAN と 元JAN | 常に許す |
| 元JAN と レジの枠・対象外行の外部番号 | 常に許す（枠・外部番号は元JANとして扱い、先頭だけで由来を推定しない） |
| 元JAN・外部番号 と 店内コード・予約 | 常に拒む（本人でも。自分の店内コードを自分の元JANにはできない） |
| 品Pのキー と 品Qの元JAN | P＝Q。または、Pの元JANも同じ番号（単独品）。または、書く前からPがそのキーで居て、書く前にその番号を元JANに持つ品が居た（先登録品の元JANキー。TD-1272・TD-1274） |
| 品Pのキー と 対象外行の外部番号 | Pの元JANも同じ番号。または、書く前からPが居た |
| 品Pのキー と 品Qの店内コード・予約 | P＝Q だけ |
| 品Pのキー と レジの枠 | Pの元JANも同じ番号。または、書く前にPへの予約がその番号だった。または、書く前からPが居た（本人の旧い枠） |
| 品Pの店内コード と 品Qへの予約 | P＝Q だけ |
| 品Pの店内コード・予約 と レジの枠 | 書く前にPへの予約がその番号だった |
| 別の品どうしのキー・店内コード・予約 | 常に拒む |

書く前の事実を見るのは、キーと他品の元JANの3つ目の条件、キーと枠（外部番号）、店内コード・予約と枠の3か所だけで、ほかは書いた後の状態だけで決まる。先登録品かどうかは番号の形でなく、書く前からその品がそのキーで居ることで決める。同じCSVが上書きで元JANを変える品は、書いた後の値で相手になる（その品の今の元JANは書いた後には無いので相手にならず、新しい元JANは新しい使い方として見る。TD-1274）。登録済みの品どうしの元JANの入れ替えと、直した品の今の元JANを新しい品が取る取込みは、3つ目の条件で通る。

CSVのpreviewと準備は、確定と同じ「行を書いて、書いた後の状態で見る」処理（`product_service::check_import_numbers`）をSAVEPOINTの中で試し、必ず戻す（DBは変わらない）。確定は同じ処理をTXで流し、当たれば全体を戻す。確定に入らない行（previewの行エラーの行と、商品コードが空の行）は書かず、その番号は書いた後の状態に「この使い方を足したら」として同じ許す組に通す（行どうしの重なりは、相手が行エラーでも示す）。書かない行の番号は、ほかの行の一致を許す根拠にしない: 行エラーの行は、元JANを直す行にも同じ元JANの相手の行（§4.8）にも数えない。対象外行の外部番号は、行が持ち込む番号とだけ比べる（このCSVが触れない登録済みの品の番号との一致は、この取込みが作った重なりではないので止めない）。

**CSVの番号の判定と案内（REQ-104、TD-1277・1336〜1338）**。行エラーが増えなくなった最後の検査（§4.8 手順4）で、`check_import_numbers` の結果から次の表で判定する。その後に `describe_number_findings` が表示をまとめる。文の順位や件数で判定を変えない。

| 検出した事実 | preview・準備での扱い | 案内に残す内容 |
|---|---|---|
| 許さない番号の一致（同じ行・別の行・登録済みの品・予約・レジの枠・対象外行の外部番号）、別品との仲間番号と枝番の重複 | 番号衝突 | 自分の欄・番号と相手。CSVの別の行なら両方の行に相手の行番号と欄。同じ行の欄どうしなら両欄を示して1回。仲間番号と枝番の重複では両方の店内コードを示す |
| 発行先の付替え、同じ品への別番号の持込み | 番号衝突 | 発行先の品または既に発行した番号と、元の写しに戻す案内 |
| 店内コードの形式不正、CSV外の品への色追加（§4.8） | それだけなら行エラー | 形式の直し方、または§4.8の追加方法。形式が違う値も上の一致を検査し、衝突もあれば両方示す |
| 要採番（§4.8） | 準備で発番、確定は不可 | 対象行と番号入りCSVの準備へ進む案内 |

番号衝突があれば `has_number_conflict` を真にして全行の確定を止める。準備は検出した番号衝突をすべて返して止める（§4.8）。通常の行エラーだけならその行を除く。確定では渡された行を改めて検査し、表のどれに当たっても全体を戻す（§4.9）。

CSVの照合では、同じ仲間番号・枝番の別品が複数あれば各行からほかの全行を示し、同じ組の重複で書かない行も登録済みの割当・予約と照合する。品への別番号の持込みと、他品に予約済みの番号の持込みが同時なら両方を残す。試しの書込みで初めてできた割当・予約との重なりは、そのCSV行との衝突にまとめる。取り消す仮の番号を「発行した」とは案内しない。検査前からある予約は、発行先の行がCSVにもあるというだけでは除かない。フォームの単独の拒否理由の選び方は変えない。

同じ行の同じ番号について、相手と原因、解決に必要な操作が同じときだけ1件にまとめ、関係する欄をすべて示す。相手はCSVの行、登録済みの品のキー、レジの枠などで区別する。同じ枠でも記録と観測で番号が異なれば別々に示す。別の行や別の原因の文を、最初の文だけで置き換えない。順は元の行順、行内は店内コード・商品コード・JANコードの順。複数欄をまとめたときは先の欄の位置に出す。

相手の行の訂正が反映されれば重なりが解けるときは、その行番号・確定に入らない理由・直し方を示す。確定に入らなかった品はキーと品名で示す。上書きしても残る店内コード・予約が原因なら、上書きで解消できるとは案内しない。

「このキーにこの13桁を付ける」は `instore_code::assign` の1か所が持つ。番号での予約・（仲間、枝番）での予約・キーでの予約・その番号を持つ商品・そのキーの商品の今の番号の5つを引き、別の品に発行・予約した番号（付替え）と、そのキーに発行・予約済みの別の番号（登録済みで番号が空の品への、準備だけの予約を含む）を、相手・番号を示して拒む。通れば予約を保存し（同じ予約は保つ）、店の次の仲間番号とその仲間の次の枝番を受入済みの最大値より先に保つ。入口の欄に写せない一致は、「番号 N が〈品の元JAN〉と〈品の店内コード〉で重なるため保存を止めました。開発の担当へ連絡してください」の形で、番号と両方の使い方を示して止める。

採番表（予約・準備の対応・仲間・次の値）と登録の再送表に 1 行を書く書込みは、`instore_code_repo::write_one_row` の 1 か所を通り、書けた行が 1 行でなければ失敗にする。trigger などで error なしに 0 行で終わっても、書けたことにせず、呼出し側の TX（登録・準備・確定・復元）全体を戻す。予約の無い商品を登録しないためだ。通さないのは、0 行でも正しい書込み（もうある仲間の受入れ、表の確認、番号が空のときだけ戻す復元の書込み）と、複数の行を書く書込みだ。復元では、最後の書込みを終えてから採番表・商品の番号・設定を読み直す（71 §71.7 手順 6a の 8）。発番を再開するときも、照合を確定する前に採番表と発番待ちの状態を確かめる（33 §16.3）。

新発番では占有済みの番号を飛ばす。元資料を確かめ再検査し、実在する重複なら割当を動かさずownerへ連絡する。CSVの新しい行で商品コードだけが、記録にあるレジの枠の番号と重なるときは、枠の番号と「PLUをレジへ書いても、この登録は残る」（枠はアプリが外さない。33 §16.6。`reserved` の枠はアプリが確保してまだレジへ書いていないこともあるので、代わりに「アプリがこの番号を予約しています」）を示し、直し方を次の順で示す: その番号がその商品のJANならJANコードの欄にも同じ番号を入れる（自分の元JANと同じ番号のキーは枠と重ねてよい）、違うなら商品コードを別の番号にする、どちらにも当たらなければ開発の担当へ連絡する。店内コードと枠の重なり（同じ番号の商品コードも当たるときは両欄を示す。自分の店内コードを元JANにはできない）と、レジで観測しただけで記録に無い番号（次の書出しと締めで外れうる）は、この文にせず相手を示す文のままにする。レジで観測した番号の記録（`plu_register_snapshot_unrecorded_codes`）を読めないときは、占有を無いものとして通さず、原因と直し方（売上データ取込みでレジのSDを読む。直らなければ次の締めの後にもう一度読む。それでも直らなければ開発の担当へ連絡）の文で止める。記録を作り直すのは全枠照合だけで、同じ締めのSDの読み直しでは照合しない（33 §16.3）。

必要な枝番または仲間番号を使い切ったときは該当する原因を示して停止する。折返し・欠番の再使用はしない。登録済みならその品を選び、新規なら開発の担当（owner）へ発番範囲を使い切ったと連絡する。

**元JAN訂正（Coordinator案、Readyでownerに示す）**: 訂正した品は新しい元JANの候補に移る。紙・商品キー・発行済み番号を保ち、次の追加は訂正先の現在の行に割り当てた最小の仲間番号で次の枝番を使う。未割当だけなら新しい仲間番号を予約する。このうち、元JANをキーにした先登録品の訂正を通すこと（訂正の後も、その商品キーと残る仲間の元JANが同じ番号のまま重なることを許す）は owner が決めた（TD-1272）。

**誤登録の訂正で残る課題（REQ-101・102・104、TD-1356）**　赤の元JANを青の番号から正しい番号に直し、青の番号を元JANに持つ品がなくなると、後日登録する青のキーが §4.2 では赤の既存キーと重なる。共有群に仲間が残る場合や同じCSVでの訂正（TD-1272・1274）と区別する。現物を読むときは赤の履歴用のキーだけで赤に決めず、既存の赤の履歴を開くときはそのキーで赤を開けること。今のCSVでは同じキーは上書き候補になるため、青の新規登録で赤の上書きを選ばせない。[実現方法は未決](../Plans.md#製品の未決判断)。

### 4.4 update_product

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

**関数要求**: 商品情報を更新する。売価/原価が変わった場合はprice_historyに記録し、売価・名称・部門・税率の変更時はplu_dirty=1にする（名称・部門・税率は D-160 (5)）。原価のみの変更では plu_dirty を立てない

**シグネチャ**:
```
fn update_product(conn: &mut DbConnection, product_code: &str, req: &ProductUpdateRequest) -> Result<ProductUpdateResult, BizError>
```

**ProductUpdateRequest構造体**: 全フィールドがOption型
- name, department_id, selling_price, cost_price_centi, tax_rate, maker_code, supplier_id, pos_stock_sync, plu_target
- stock_unit（通常 field。BIZ-01-D8 の個数の単位どうしの検査）

**部分更新wire契約（PRODUCT-PATCH-D1 / REQ-102）**:

| field群 | JSON omitted | JSON null | JSON value |
|---|---|---|---|
| 通常field: `name`, `department_id`, `selling_price`, `cost_price_centi`, `tax_rate`, `pos_stock_sync`, `plu_target`, `stock_unit` | 更新しない | 更新しない | 値を設定する |
| clear可能field: `supplier_id`, `maker_code` | 更新しない | 値をclearする | 値を設定する |

Rustでは通常fieldを `Option<T>`、clear可能fieldを `Option<Option<T>>` とし、後者はmissingとnullを区別するcustom deserializerを維持する。`ProductUpdateRequest` 全体にserde defaultを明示して、tauri-spectaがcommand入力用のgenerated `ProductUpdateRequest_Deserialize`を全property optionalとして生成できるようにする。`ProductUpdateRequest_Serialize` はcommand入力契約ではなく、frontendは `_Deserialize` を直接使う。

**処理ステップ**:
1. product_repo::find_by_product_code(product_code) → existing
   - None → BizError::NotFound("商品が見つかりません")
2. バリデーション（Someのフィールドのみ。create_productと同じルール）
   - stock_unit は上の検査の後に、今の単位との個数の単位どうしの変更だけを許す（BIZ-01-D8）
3. **トランザクション開始（BEGIN）**
4. **価格変更チェック**
   - selling_priceまたはcost_price_centiがSomeで、既存値と異なる場合:
     - product_repo::insert_price_history() を呼ぶ
     - old_selling = existing.selling_price, new_selling = req.selling_price.unwrap_or(existing.selling_price)
     - old_cost_centi, new_cost_centiも同様
   - selling_priceが変わった場合 → updatesにplu_dirty=trueを追加
4b. **plu_target / JAN 遷移チェック**（BIZ-01-D3 / SPEC-PLS-D4、D-117 (1)）
   - plu_target が Some で既存値 0 → 1 に変わる場合 → updatesにplu_dirty=trueを追加（レジ登録が新たに必要になったため）
   - 1 → 0 の場合は PLU の枠の状態を変えない（枠は残り、その商品は書出しに出なくなる。同じ JAN の群がレジへ出す行が変わるときは、手順 5a が残る代表を未反映にする。[33 §16.6](33-biz-plu-export-service.md)）
   - CSV 上書き等の許可された経路で jan_code が変わる場合も、旧 JAN の枠を変えない。変更後の plu_target が 1 なら updatesにplu_dirty=trueを追加（新しい JAN のレジ登録が要るため）
4c. **PLU の file の欄の変更チェック**（D-160 (5)。出所は AI の review、owner が採った〈TD-779 の 5〉）
   - name・department_id・tax_rate のどれかが Some で既存値と異なる場合 → updatesにplu_dirty=trueを追加（PLU の file の `名称`・`部門リンク`・`課税方式` が変わり、書き出さないとレジの登録が古いまま残るため。[25 §12](25-io-plu-formatter.md)）
5. **productsをUPDATE**
   - ProductUpdatesを構築してproduct_repo::update_product()を呼ぶ
5a. 登録・更新・廃番・CSV上書きで既存の販売番号が変われば、対象品を未反映にして旧準備の確定を拒む。元JAN・売価・税率・対象が変化した群は33 §16.4の条件付き元JAN行と各品の行を前後で比較し、必要な再書出しを差分に含める。
6. **操作ログ記録**
   - operation_type = "product_update"
   - detail_json = 変更した field ごとの変更前後（BIZ-01-D7）。変更した field が 1 つも無ければ null（ログの行は書く）
7. **COMMIT**

**エラーハンドリング**:
- 商品が見つからない → BizError::NotFound
- バリデーション失敗 → BizError::ValidationFailed
- DB操作失敗 → ROLLBACK → BizError::DatabaseError

**設計判断（BIZ-01-D7、商品修正の操作ログの detail_json、2026-10-06）**: detail_json は JSON object で、変更した field ごとに key を 1 つ持ち、値は `{"old": 変更前, "new": 変更後}` とする。key は ProductUpdateRequest の field 名（`name` / `department_id` / `supplier_id` / `selling_price` / `cost_price_centi` / `tax_rate` / `maker_code` / `pos_stock_sync` / `plu_target` / `stock_unit`）。「変更した」は、request の field が値を持ち（clear 可能 field の JSON null を含む。PRODUCT-PATCH-D1）、更新前の商品の値と違うこと。値を持っても更新前と同じ field は書かない。値の型: `name` は文字列、`maker_code` は文字列か null（clear）、`department_id`・`selling_price`・`cost_price_centi` は整数、`supplier_id` は整数か null（clear）、`tax_rate` は DB と同じ文字列（`"10"` / `"8"` / `"0"`）、`pos_stock_sync`・`plu_target` は真偽値、`stock_unit` は code の文字列（`"pcs"` 等）。部門・取引先は products 表が持つ ID のまま書き、名前を引かない。JSON は serde_json で組み立て、文字列を手で連結しない（商品名の `"` や `\` で壊れた JSON を作らない）。key の順序は契約にしない。読む側は操作ログ画面（74 §74.8 の既知 key 要約と技術情報の raw JSON）。この形より前に書かれた記録（売価・原価の片方だけが変わっても両方を持つ）は書き換えない。
- 却下 (a) 売価・原価のどちらかが変わったら両方を書く今の形を残し、他の field だけを足す: field ごとに規則が違い、読む側が key の有無で「変えた field」を判断できない。
- 却下 (b) request が値を持つ field を、変更の有無に関わらず全部書く: 変えていない値が並び、何を変えたかが読み取りにくい（owner の L3 所感 2026-09-10「更新したのに詳細情報なし」の起点は、何を変えたかが残らないこと）。
- 却下 (c) 変更後の値だけを書く: step 6 の「変更前後」と `db-design/tracking-system-tables.md` §18 の「商品修正なら変更前後のフィールド名・値」に反する。
- Revisit: ProductUpdateRequest に field を足すとき（同じ規則で detail に足す）。操作ログ画面に商品修正専用の表示（名前の解決や「旧 → 新」の整形）を作るとき。

---

### 4.4.1 revise_product_price（SPEC-PRV-D5 / REQ-105）

**関数要求**: UI-14 の行単位確定と UI-02 の入庫原価差分承諾から、売価・原価だけを安全に改定する

```rust
fn revise_product_price(
    conn: &mut DbConnection,
    input: PriceRevisionInput,
) -> Result<PriceRevisionResult, BizError>
```

- `PriceRevisionInput { product_code, new_selling_price: i64, new_cost_price_centi: i64, assign_supplier_id: Option<i64> }`
- `PriceRevisionResult { product_code, changed: bool, plu_dirty_set: bool, supplier_assigned: bool }`

**処理ステップ**:

1. 商品を取得し、不存在は `BizError::NotFound` とする。`new_selling_price`（円）/ `new_cost_price_centi`（1/100 円）は 0 以上の整数だけを受け付ける
2. 売価・原価とも現値と同じなら価格改定は no-op（`changed=false`）。price_history と `product_price_revise` operation log は書かない
3. 変更がある場合は 1 transaction で、価格改定用の部分更新、price_history の old/new 4 値（`old_selling` / `new_selling` / `old_cost_centi` / `new_cost_centi`）、`system_repo::insert_operation_log(operation_type = "product_price_revise")` を書く
4. `plu_dirty` は売価変更時のみ 1 にする。**原価のみの変更では plu_dirty を立てない**（PLU TSV に原価列はない）
5. `assign_supplier_id` が Some の場合も、**supplier_id が NULL のときだけ**設定する。既存の非 NULL 値は上書きしない（SPEC-PRV-D6）。結果の `supplier_assigned` はこの成否を表す
6. 途中失敗は products / price_history / operation_logs の変更をまとめて rollback する

既存 `update_product` の全項目 request を UI-14 から流用せず、この関数が意図した価格 field と漸進的な supplier 紐付けだけを所有する。

---

### 4.5 toggle_discontinue

**関数要求**: 商品の廃番フラグを反転する（BIZ-01-D3 / SPEC-PLS-D4）

**シグネチャ**:
```
fn toggle_discontinue(conn: &mut DbConnection, product_code: &str) -> Result<bool, BizError>
```

**処理ステップ**:
1. product_repo::find_by_product_code(product_code) → existing
   - None → BizError::NotFound
2. new_status = !existing.is_discontinued
3. **トランザクション開始**
4. 廃番化（new_status=true）は `plu_target=0` も同時更新する。PLU の枠は変えない（D-117 (1)）。廃番解除は `plu_target` を自動で 1 に戻さない
5. product_repo::update_product() を呼ぶ。廃番解除時は `plu_dirty` / `plu_target` の既存値を尊重する
5a. 手順 5 の UPDATE は §4.4 の手順 5a を通る（切替で同じ JAN の群がレジへ出す行が変わっていれば、切替の後の代表を `plu_dirty=1` にする）
6. system_repo::insert_operation_log(operation_type="product_discontinue")
7. **COMMIT**
8. new_statusを返す（trueなら廃番になった、falseなら復帰した）

---

### 4.6 search_products（BIZ層のラッパー）

**関数要求**: 検索条件をIO層に渡して商品一覧を取得する。BIZ層では追加の業務ロジックなし

**シグネチャ**:
```
fn search_products(conn: &DbConnection, query: ProductSearchQuery) -> Result<PaginatedResult<ProductWithRelations>, BizError>
```

**処理ステップ**:
1. product_repo::search_products(conn, &query) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

---

### 4.7 list_departments（BIZ層のラッパー）

**関数要求**: UI の部門選択候補として、departments 初期データを全件取得する。商品検索結果から候補を派生しない。

**シグネチャ**:
```
fn list_departments(conn: &DbConnection) -> Result<Vec<Department>, BizError>
```

**処理ステップ**:
1. product_repo::list_departments(conn) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

**設計判断**: UI-01a 商品検索・一覧の部門フィルタは全 21 部門を候補として表示する必要がある。`search_products` の現在ページ `items` から部門候補を作ると、検索条件・ページング・廃番状態で候補が欠けるため採用しない。

---

### 4.7.1 list_suppliers（BIZ層のラッパー）

**関数要求**: UI-01b の取引先選択候補として、取引先マスタ全件を取得する。取引先は任意項目だが、選択候補は current product / current page から派生しない。

**シグネチャ**:
```
fn list_suppliers(conn: &DbConnection) -> Result<Vec<product_repo::Supplier>, BizError>
```

**処理ステップ**:
1. product_repo::list_suppliers(conn) を呼ぶ
2. 結果をそのまま返す（DbError → BizError::DatabaseErrorに変換）

**設計判断（SPEC-PRV-D6）**: 初回 UI-01b で保留した inline 新規取引先作成は、価格改定支援の Design Phase で `create_supplier` として消化する。候補一覧は引き続き complete master data を正とする。

### 4.7.2 create_supplier（SPEC-PRV-D6 / REQ-106）

```rust
fn create_supplier(
    conn: &DbConnection,
    name: String,
) -> Result<product_repo::Supplier, BizError>
```

1. `name` を trim し、空文字は `BizError::ValidationFailed` とする
2. `product_repo::find_or_create_supplier` を呼ぶ
3. 同名が既に存在する場合は新規行を作らず既存行を返す

### 4.7.3 list_price_history（SPEC-PRV-D9 / REQ-102）

```rust
fn list_price_history(
    conn: &DbConnection,
    product_code: String,
    limit: u32,
) -> Result<Vec<product_repo::PriceHistoryEntry>, BizError>
```

- `changed_at DESC, id DESC` で返す
- limit は既定 10・上限 100 とし、超過は 100 に丸める
- `product_code` 不存在時は読取り専用契約として空配列を返す

### 4.7.4 rename_supplier（SPEC-SUP-D3 / REQ-107）

```rust
fn rename_supplier(
    conn: &mut DbConnection,
    supplier_id: i64,
    name: String,
) -> Result<product_repo::Supplier, BizError>
```

1. `supplier_id` の取引先を取得し、不存在は `BizError::NotFound` とする
2. `name` を trim し、空文字は `BizError::ValidationFailed` とする
3. trim 後の name が現在名と同じなら既存 `Supplier` を返し、DB 更新と操作ログ記録は行わない
4. 他の取引先が同じ name を使っている場合は `BizError::ValidationFailed` とし、UI が「統合」を案内できる validation message を返す
5. 1 transaction を開始し、`product_repo::rename_supplier` で name と `updated_at` を現在日時へ更新する
6. 同じ transaction 内で `insert_operation_log(operation_type = "supplier_rename")` を呼び、取引先 ID と変更前後の名称を記録する
7. 全処理成功で commit し、更新後の `Supplier` を返す。途中失敗は rollback する

### 4.7.5 merge_suppliers（SPEC-SUP-D4 / REQ-107）

```rust
struct SupplierMergeResult {
    products_updated: i64,
    receiving_records_updated: i64,
}

fn merge_suppliers(
    conn: &mut DbConnection,
    source_id: i64,
    target_id: i64,
) -> Result<SupplierMergeResult, BizError>
```

1. `source_id == target_id` は `BizError::ValidationFailed` とする
2. source（消す側）と target（残す側）をそれぞれ取得し、どちらかが不存在なら `BizError::NotFound` とする
3. 1 transaction を開始する
4. `product_repo::merge_suppliers` を呼び、products と receiving_records の `supplier_id` を target へ付け替えてから source 行を DELETE する
5. 同じ transaction 内で `insert_operation_log(operation_type = "supplier_merge")` を呼び、source / target の ID・名称と `products_updated` / `receiving_records_updated` を記録する
6. 全処理成功で commit し、`SupplierMergeResult` を返す。途中失敗は 2 UPDATE・DELETE・操作ログをまとめて rollback する

統合は同一実体の重複解消であり、単独削除の代替ではない。成功後の再実行は source 不在として not-found を返し、黙って成功扱いにはしない。

### 4.7.6 list_suppliers_with_usage（SPEC-SUP-D8 / REQ-107）

```rust
struct SupplierWithUsage {
    id: i64,
    name: String,
    product_count: i64,
    receiving_record_count: i64,
}

fn list_suppliers_with_usage(
    conn: &DbConnection,
) -> Result<Vec<SupplierWithUsage>, BizError>
```

1. `product_repo::list_suppliers_with_usage` を呼ぶ
2. IO 内部行を BIZ 所有の `SupplierWithUsage` に変換する
3. name 昇順と 0 件取引先の包含を維持して返す

### 4.7.7 問屋の一覧・作成・変更（D-178 / REQ-108）

```rust
fn list_wholesalers(conn: &DbConnection) -> Result<Vec<product_repo::Wholesaler>, BizError>
fn create_wholesaler(conn: &DbConnection, name: &str, year_end_cutoff: Option<&str>) -> Result<product_repo::Wholesaler, BizError>
fn update_wholesaler(conn: &DbConnection, wholesaler_id: i64, name: &str, year_end_cutoff: Option<&str>) -> Result<product_repo::Wholesaler, BizError>
```

1. 名前は trim し、空は `ValidationFailed`（「問屋名を入力してください」）。同じ名前の別の行があれば `ValidationFailed`（「同じ名前の問屋が既にあります」。SPEC-SUP-D3 と同じ検査。作成でも既存の行を返さない: 境の違う行を黙って返さないため）
2. 年内の境は trim し、空と None は境なし（NULL）。値があれば `MM-DD` の形（2 桁の数字・`-`・2 桁の数字）と、閏年でない年の暦の日（01-01〜12-31）であることを検査する。`02-29` は年で有無が変わるので拒む。外れれば `ValidationFailed`（「年内の境は 12-20 のように月と日を 2 桁ずつで入力してください（2 月 29 日は使えません）」）
3. `update_wholesaler` は不存在の ID を `NotFound`、名前も境も同じなら書かずに今の行を返す（同値 no-op）。変わるときは `product_repo::update_wholesaler` で `updated_at` と一緒に書く
4. 1 つの文の書込みなので TX を開かない。操作ログは書かない（改名・統合の `supplier_rename`・`supplier_merge` と違い、過去の記録の参照を付け替えない。境の変更が完了済みの評価額を変えないことは [35](35-biz-stocktake-service.md) の「完了」）

問屋の統合・削除は持たない（[master-tables](../db-design/master-tables.md) §3a）。

---

### 4.8 一括インポート: preview_import

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

**要採番行（TD-1230・TD-1238）** は、店内コードが空（上書きなら既存品にも割当がない）で、次のどちらかを満たす行を指す。①商品コードと元JANがともに空。②同じ空でない元JANの別商品が取込対象のCSVにある。②は商品コード記入済みの行も含む。CSVに載らない既存品と同じ元JANの色を追加する行は、準備・previewとも採番対象から外し、相手の品名と「この色は商品登録の画面から足してください（そこなら両方に番号が付きます）」を行エラーで示す。既存品の元JANを、CSVに載らない既存品と同じ元JANへ直す上書きの行も同じ行エラーにし、相手の品名と「その商品の行もこのCSVに入れて、番号入りCSVの準備からやり直してください」を示す（修正の画面では元JANを直せない。51 UI-01b-D5）。相手の既存品の行がCSVにあっても行エラーなら、その行は確定に入らないのでCSVに載らないのと同じに扱い、相手の行の行番号と「行エラーを直して、もう一度読み込んでください」を示す（§4.3）。

準備と preview は、同名の列があれば列名と両方の位置を示し、元のCSVの列を直すよう伝えて止める（名前の空の列が複数ある場合は、フィールド数が見出しと一致する行でそのどれかに値があるときだけ、各列の位置を示して止める）。

準備（`instore_csv::prepare_instore_code_csv`）は preview の芯（`product_service::preview_parsed`）の上で、次の順に進める。①この内容（内容hash の全桁）の元行に、前の準備が使った予約（新しく発番したものも、キーの予約を使い直したものも）の番号を、先に行へ入れる（下の BIZ-01-D13。写しの再利用は後述の全バイト一致の場合だけ）。②その行で preview の芯を、対象外行の外部番号を足して流す。番号衝突（§4.3）が1件でもあれば、その回の全件を行別に返し、採番位置・予約・写しの一覧を変えずに止める（写しに外部番号を含めない。別のPCでの確定に備えて準備でも検査する）。③要採番行は芯が決める。使い直す予約も含め、同じ元JANに使う最小の仲間を新規発番の前に決める。行エラーの行は確定に入らないので、同じ元JANの相手に数えず、発番もしない。仲間は、確定に入る行を試しに書いた後の状態から読んだ、その元JANの仲間の最小の番号（同じCSVが元JANを直して仲間に入る品も数える）。④要採番行に発番する。確定に入る行が持ち込む（仲間、枝番）より先から発番し、今の占有・このCSVの全行の番号・外部番号を飛ばす。既存品のキーを保ち、要採番行の空の店内コード欄と、空なら商品コード欄に発行番号を入れる。⑤写しを作って保存し、読み戻して照合する（下）。⑥番号を入れた行をもう一度 preview の芯に通し、要採番行と番号衝突が0件のときだけ予約を確定する。再検査で番号衝突があれば②と同様に全件を返す。失敗時は仮の写しを残さず、新しい予約・準備の対応・採番位置の変更を戻す。対象行だけを IO の `report_csv_exporter::export_csv`（`escape_csv_field` 共用）で BOM 付き UTF-8 にする。

生成した写しが `preview_import` と共通の `constants::CSV_IMPORT_FILE_SIZE_LIMIT` を超えたら、大きさの超過を返し、保存・一覧追加・予約確定は行わない。上限内なら原本を保って `{app_data}/product-csv/` に仮の名前で自動保存し（一覧に載る名前にするのは予約の確定の後。書込みの失敗・不一致では残さない）、写しをCSVとして読み戻す。行数と各行の採番欄以外の全項目は入力と、採番した欄はその行への割当と照合する。全行一致したら予約を確定し、一覧に載せ、照合を通った読み戻しのバイト列から求めた SHA-256 全桁を返す。準備では商品を登録しない。準備直後の再読では `instore_csv::read_prepared_instore_csv` がその値を同じ写しの確認に使う。期待値を指定して一致しない場合は `ValidationFailedAt` の `expected_sha256` で拒否し、読取り失敗と区別する（40 §5.4、60 UI-01c-D20）。照合するバイト列と preview に渡すバイト列は同じ読取りの結果を使う。ファイル名末尾の元CSVのハッシュの一部では写しの一致を判定できない。値の不一致なら該当行番号と欄を返す。列数がずれた行はその行番号と列数の不一致を示し、欄を推測しない。仮保存・読戻し・再検査の失敗で予約について案内するときは、今回新たに予約しなかったことだけを伝える。以前の予約は消えない。予約確定後に一覧への掲載だけが失敗したら、確定した予約は保持し「番号入りCSVを一覧に保存できませんでした。もう一度準備してください」と案内する。同じ入力の再試行では予約を再利用する（40 §5.4、60 §60.3–4、TD-1262・TD-1263）。元CSVと同じ内容hashの先頭8桁を持ち、今回生成した写しと全バイトが一致する既存の写しだけを再利用する。内容が変わっていればそのファイルを置換せず、新しく仮保存から照合する。同じ秒の同名衝突は掲載失敗として扱い、次の秒以降に再準備できる。

同じPCで取り込むときは、確認した写しの行をそのまま §4.9 へ渡す。初期投入などで元表へ転記するときは番号列を文字列で戻す。並べ替え・訂正後は既発行番号で照合し、新しい行だけ準備する（要採番行が0行の訂正版も、番号を変えずに同じ準備で照合・写しの保存・書出しへ進める）。確定用previewに要採番行が残れば準備へ戻す。行順・品名で品を同定しない。商品コードが空の要採番行（元JANがない場合と同じ元JANの別商品がある場合）は、売価の訂正や文字コードの変更だけでも元CSVの内容hashが変わり、前の予約は残ったまま別の番号を取りうる。番号を維持して訂正する場合は写しの割当を保つ。控えを戻した後は、内容を変えなくても同じことが起きる。復元が、その行の準備の対応を引き継がないからだ（71 §71.7 手順 6a の 5。取込みの画面の案内は 60 UI-01c-D21）。

**準備の対応（BIZ-01-D13、REQ-104、TD-1307）**

「準備の対応」は、CSV の内容（内容hash の全桁）と元行から、その行の準備が使った予約への結び付きを指す。表は `instore_code_csv_lines`（[master §1](../db-design/master-tables.md)）。

- 決定: 準備は、発番した行ごとに、準備の対応を発番と同じ TX で 1 行残す。新しく発番した行も、商品キーにもうある予約を使い直した行も残す。書く所は `instore_code::issue` の 1 か所で、使い直す道と新しく発番する道の結果が 1 つの予約に決まった後に書く。①はこの対応を読む。①が番号を入れた行には発番しないので、同じ内容の同じ元行に 2 行目は書かない（書けば主キーで止まり、準備全体が戻る）。書いた行が 1 行でないときも、対応を書けたことにせず、準備全体を戻す。フォームの登録は対応を残さない。
- 2 つの場合: 写しを確定する前にも準備していた訂正版は、確定の後に準備し直すと、前と同じ番号の入った同じ写しを返す（元の CSV も同じ）。確定の後に初めて準備した訂正版は、その内容の対応が無いので、割当のある既存品の店内コードの欄を空にする。もう一度準備しても空のままで、対応も増えない。この写しを上書きで取り込んでも、店内コードの列が空なので割当を保つ（§4.9）。
- 復元との関係: 控えを戻すと、復元は対応の一部を引き継がない（71 §71.7 手順 6a の 5）。引き継がなかった対応の行は、①が番号を入れないので、同じ写しを返す決まりの外になる。
- 理由: 前の形は、準備が新しく作った予約だけを、予約の行の 2 列（内容hash・元行）に残していた。キーの予約を使い直した行は何も残さなかったので、写しを確定した後には、①がその行を埋められなかった。また、1 つの予約を、内容の違う CSV や別の元行が何度も使うので、予約の行の列では全部を持てない。
- 採らない案: 予約の行の 2 列を、最後に準備した内容で上書きする（訂正版を準備すると、元の内容の対応が消える）。最初の対応は予約の行に残し、使い直しの対応だけを新しい表に足す（同じ種類の事実を 2 か所に持つ）。今の割当で空欄を埋める（確定の後に初めて準備した訂正版にまで番号が入り、2 つの場合を取り違える）。写しのファイル名の先頭 8 桁から前の番号を探す（8 桁では同じ写しと決められず、写しは控えに入らない）。実行するときに表を足す（版の外なので、移行・控え・復元の決まりに乗らない）。


**関数要求**: 商品マスタCSVファイルをパースし、各行を正常/エラー/重複/要採番に分類したプレビューデータを返す。番号の検査は、確定と同じ書込みをSAVEPOINTで試して必ず戻す（DBは変わらない）

**シグネチャ**:
```
fn preview_import(conn: &DbConnection, file_bytes: &[u8]) -> Result<ImportPreview, BizError>
```

**ImportPreview構造体**:
```
struct ImportPreview {
    valid_rows: Vec<ImportRow>,       // 正常行（新規登録可能）
    error_rows: Vec<ImportErrorRow>,  // バリデーションエラー行
    duplicate_rows: Vec<ImportDuplicateRow>, // product_code が既存の行
    needs_number_lines: Vec<usize>,   // 要採番の元行番号。該当なしは空配列
    has_number_conflict: bool,        // §4.3の衝突・割当不一致を含むときだけtrue
}
```

**ImportRow構造体**:
```
struct ImportRow {
    line_no: usize,
    product_code: String,
    name: String,
    department_id: i64,
    selling_price: i64,
    cost_price_centi: i64,
    tax_rate: String,
    stock_unit: Option<String>,     // 省略時 "pcs"
    initial_stock: Option<i64>,     // 省略時 0
    jan_code: Option<String>,
    maker_code: Option<String>,
    supplier_id: Option<i64>,
    pos_stock_sync: Option<bool>,   // 省略時 true
    plu_target: Option<bool>,       // 任意列の明示設定
    instore_code: Option<String>,   // 元の列の有無はIO-03で区別
    warnings: Vec<String>,
}
```

**ImportDuplicateRow構造体**:
```
struct ImportDuplicateRow {
    line_no: usize,
    import_row: ImportRow,
    existing_product_code: String,
    after_sales_number: Option<String>, // 以下3項目は上書きした場合の確認用（TD-1386）
    after_plu_target: bool,
    after_pos_stock_sync: bool,
    old_jan_question: Option<String>, // proposed・未実装（JAN の別名の runtime の lane、D-122）。前の JAN の問いを出す行だけ Some(前の JAN)。§4.9.2
}
```

**OldJanAliasAnswer構造体**（proposed・未実装、D-122。`commit_import` の入力。Deserialize）:
```
struct OldJanAliasAnswer {
    product_code: String, // 問いに「ある」と答えた上書きの行の商品コード
    old_jan: String,      // その行の `old_jan_question` の値（問いで見せた前の JAN）をそのまま返す
}
```

**処理ステップ**:

1. **入力バリデーション**
   - file_bytes が空 → BizError::ValidationFailed("ファイルが空です")
   - この空入力条件はBIZ-01だけが所有する（**BIZ-01-VAL-D1**）

2. **IO-03 呼出し**
   - io::product_csv_importer::parse_product_csv(file_bytes) → ImportParseResult
   - Err → BizError::ImportError(メッセージ)

3. **ヘッダ検証**（必須列の確認）
   - 必須列: "商品コード", "商品名", "部門ID", "売価", "原価", "税率"
   - 不足 → BizError::ImportError("必須列が不足しています: {不足列名}")
   - 任意列 `PLU対象` は `1` / `0` / 空欄だけを受理する。それ以外は行 error とし、IO-03 は raw 値の parse だけを担う（BIZ-01-D4 / SPEC-PLS-D6）
   - 列なし・空欄は、新規なら BIZ-01-D2 の提案を使い、上書きなら既存値を保つ。

4. **各行のバリデーション**
   - 商品コード: 空で要採番行にも上記の色追加の行エラーにも当たらなければ「商品コードが空です」の行エラーにする。値があれば 100 文字（UTF-16 code unit）以内であること。超過は「商品コードは100文字以内で入力してください」（BIZ-01-D5）
   - 商品名: 空でないこと
   - 部門ID: 整数変換可能、departments に存在すること
   - 売価: 0以上の整数。原価: 小数 2 桁までの円（SPEC-UNIT-D10 の `原価` の行の error の分け方）
   - 税率: '10', '8', '0' のいずれか
   - BIZ-01-D10の形の検査と、§4.3の番号の検査（`check_import_numbers`。§4.9 手順 1 と同じ関数）を、商品コードが空の行を含む全行に適用する。番号の検査は、行エラーの無い行を確定と同じ書込みでSAVEPOINTの中に試しに書き、書いた後の状態で見て、必ず戻す。上書き候補は既存キーで比較し、行ごとに明示選択する。在庫連動を始める検査（§4.9）に当たる上書き候補も行エラーにする。
   - 検証に失敗した行は error_rows に入れる。ほかの要採番行は needs_number_lines に入れる。どちらも重複チェックには渡さない。
   - 行エラーの行は確定に入らないので試しに書かず、§4.3 の検査と上の要採番行の分類では、元JANを直す行・同じ元JANの相手の行に数えない。行エラーの行を除くと別の行が行エラーになりうるので、行エラーが増えなくなるまで全行の検査と試しの書込みを見直す（行エラーの無いCSVは1回）。

5. **重複チェック**
   - product_code で product_repo::find_by_product_code(conn, code) を検索
   - 既存あり → duplicate_rows に追加。プレビュー時点の登録値と検証済みの入力から、§4.9 の上書きと同じ規則で結果を求める（TD-1386）。販売番号は§4.9 手順2で決まる店内コード、なければ同手順の元JAN、両方なければ null。商品キーで代用しない。レジ登録対象と在庫連動はそれぞれ明示値を反映し、空欄・列なしなら既存値を保つ。確認用の3項目は `import_row` に混ぜず、確定では受け取らない。
   - 既存なし → valid_rows に追加
   - （proposed・未実装、JAN の別名の runtime の lane、D-122）全行の分類の後に、duplicate_rows の各行の `old_jan_question` を §4.9.2 の preview の判定で決め、JAN が別の商品の別名に当たる行（valid_rows と duplicate_rows）に §4.9.2 の warning を足す

5. **結果返却**
   - `ImportPreview` を返す。

**エラーハンドリング**:
- IO-03 パース失敗 → BizError::ImportError(メッセージ)
- ヘッダ不足 → BizError::ImportError(メッセージ)
- DB読み取り失敗 → BizError::DatabaseError(DbError)

---

### 4.9 一括インポート: commit_import

**関数要求**: プレビュー済みの正常行と上書き対象行をDBに一括登録する

**シグネチャ**:
```
fn commit_import(
    conn: &mut DbConnection,
    valid_rows: Vec<ImportRow>,
    overwrite_codes: Vec<String>,
    external_numbers: &str,
) -> Result<ProductImportResult, BizError>
```

**ProductImportResult構造体**:
```
struct ProductImportResult {
    created_count: usize,
    updated_count: usize,
    skipped_count: usize,
}
```

**処理ステップ**:

0. **商品コードの上限と、商品コード・JANコードの形の再検証**（BIZ-01-D5・BIZ-01-D10）
   - TX を開く前に valid_rows の全行を §4.8 step 4 と同じ判定で調べる（wire から来る行を信頼しない）
   - 1 行でも 100 文字（UTF-16 code unit）を超えれば BizError::ValidationFailed("商品コードは100文字以内で入力してください") を返し、DB を変えない（正常な行も登録しない）
   - 1 行でも BIZ-01-D10 の形に当たれば、valid_rows の順で最初に当たった行の、preview の行の error と同じ最初の文で BizError::ValidationFailed を返し、DB を変えない（正常な行も登録しない）。店内コード欄がない場合の割当照合には登録済みの状態も使う。
   - 準備を経たかにかかわらず `external_numbers` は準備と同じ `instore_csv::parse_external_numbers` で検査する（TD-1352、2026-12-13）。空文字は入力なし。数字以外を含む行があれば行番号を示して全体を拒み、照合前の失敗を「衝突なし」と扱わない。

0b. （proposed・未実装、D-122）**前の JAN の答えの形の検査**: TX を開く前に §4.9.2 の判定表の「TX を開く前」の行（J1・J2）を確かめ、満たさなければその行の error を返し、DB を変えない

1. **TX開始**。予行DB・本番DBとも、書込みロック下で選択した行と手順 0 の外部番号集合を同時に `check_import_numbers` に渡す。手順 2 の行を書き、書いた後の状態で、番号の一致（§4.3）と同じ元JANの群（§4.8）を見る（§4.8 手順 4 と同じ処理。行の文も、下の品の名指しを除いて同じ）。当たれば、渡された順で最初の行を名指して確定全体を戻す（どの行も書かない。採番位置も戻る）。店内コードの割当は `instore_code::assign` が照合し、別の品への付替えと、予約済みの品への別の番号の持込みは、品・番号を示して拒む。同じCSVで元JANを変える品を書いた後の値で見るのは、確定の対象の行だけ（§4.3）。元JANを直す行の上書きを外した確定は、その品の今の元JANと当たれば止まる。確定に入っていない品の元JAN・キーとの重なりで、その品の元JANの訂正で解消しうるときだけ（元JANを別の値にする、または元JANをそのキーに合わせると§4.3で許す組になり、同じ品の店内コード・予約との衝突も残らない場合）、行の文の直し方を「このCSVに{キー}「{品名}」の行があれば、その行の上書きも選んでから確定してください。無ければ、元の資料を確かめて直し、もう一度読み込んでください」にする（確定は選ばなかった行を受け取らないので行番号は示さない。重複行の表はキーと品名を出す。画面に残って選び直せるので、この文にはファイルの選び直しを付けない）。元JANの訂正で仲間番号が複数でも受け入れ、別品への付替えは行を示して拒否する。色の追加は§4.8の既存品を確定対象で再照合し、必要な相手の行が欠けたら、相手の品（キーと品名）を名指して同じ形の文（「このCSVに{キー}「{品名}」の行があれば、その行の上書きも選んでから確定してください。無ければ、」に§4.8 の色追加の行エラーの直し方を続ける）を返し、確定全体を戻し、永続変更を残さず、上書きの選択に戻れる。

2. **各行を処理**（TX内で直接 repo 関数を呼ぶ。create_product / update_product の BIZ 関数は内部でTXを開始するため、ネストTX回避のために呼ばない）
   - valid_rows の各行について、a・b とも、店内コードの割当は商品と予約を同じ TX で保存する。同一の予約は保ち、店の次の仲間番号と各仲間の次の枝番は受入済みの各最大値より先に保つ。上書きは不変キーを変えず、店内コードは既存の割当を保つ（列なし・空欄でも同じ。別の番号は拒否）。既存の割当がなければ入力された店内コードを使う。元JANは入力値に置き換え、空欄・列なしなら消す。行は渡された順に書く。元JANには一意の制約が無く、店内コードと予約は足すだけなので、同じ確定の中の元JANの入れ替えや、直す前の元JANと同じ番号の新しい行は、書く順によらず通る。
   a. overwrite_codes に product_code が含まれる → product_repo::update_product で直接更新
   b. overwrite_codes に含まれない → product_repo::insert_product で直接INSERT
   c. 新規登録の場合:
      - PLU対象の明示値を優先し、省略時は§4.2の初期提案。
      - initial_stock > 0 → inventory_repo::insert_movement に receiving として記録
      - 進行中の棚卸し → stocktake_repo::insert_stocktake_item に自動追加
   d. 上書き更新の場合: `PLU対象` 列に `1` / `0` がある行だけ plu_target を更新する。列なし / 空欄は既存値を保持する。1→0 と JAN 変更は §4.4 の 4b と同じく PLU の枠を変えない。上書きの UPDATE は §4.4 の手順 5a を通り、対象外化・JAN の変更で前の JAN の群がレジへ出す行が変わっていれば、その群の残る代表を `plu_dirty=1` にする（上書きは今どおり plu_target の値によらず plu_dirty=1。JAN の変更もこれで未反映になる。ただし単位だけを変える行は plu_dirty を変えず、単位を変えた商品ごとに TX の中で `product_update` のログを書く。BIZ-01-D8 の上書きの段、D-119）
   e. （proposed・未実装、D-122）前の JAN の別名: 手順 1 の直後（行を処理する前）に §4.9.2 の判定表の「行を処理する前」の行（J3〜J5）を、全行を処理した後（COMMIT の前）に「全行を処理した後」の行（J6・J7）を、表の順に確かめる。全て満たせば組ごとに `product_repo::insert_jan_alias(old_jan, product_code)` で別名を書く。満たさない行があれば、その行の error（型・field・message は判定表）を返し、TX 全体を戻す。JAN を持った商品の別名は、DB の trigger が手順 a〜c の INSERT / UPDATE の中で消す（BIZ は消さない）

3. **COMMIT**（tx.commit()）

4. **TX外: 操作ログ記録**
   - operation_type: "product_import"
   - summary: "商品一括インポート: 新規{created}件、更新{updated}件"

5. **結果返却**
   - ProductImportResult { created_count, updated_count, skipped_count }

**エラーハンドリング**:
- TX内でのDB操作失敗 → BizError::DatabaseError（TX自動ロールバック）
- 個別行のバリデーションエラー → preview_import で事前に検出済みのため通常到達しない。商品コードの上限と、商品コード・JANコードの形は step 0 で再検証する（BIZ-01-D5・BIZ-01-D10）
- 割当不一致・上書きの競合・在庫連動開始時の再計数条件はTX内で取り直し、違えば部分確定しない。
- （proposed・未実装、D-122）前の JAN の答えの形・別名の判定を満たさない → §4.9.2 の判定表の行の error（step 0b の行は DB を変えず、step 2 e. の行は TX 全体を戻す）

**設計判断（BIZ-01-D5、商品コードの長さ上限、2026-09-25）**: 商品コードの上限は 100 文字（owner 決定 2026-09-25）。在庫照会の route search `selected` / `q` の上限 100 と揃え、「登録できるのに照会で選べない」食い違いを消す。数え方は UTF-16 code unit（Rust は `encode_utf16().count()`、定数 `constants::PRODUCT_CODE_MAX_LEN`。frontend の route search は `src/lib/utf16-string.ts` の `utf16String` で数える。zod 4.6 の `.max()` は code point で数え直すので使わない。D-151）。文字数（`chars().count()`）では BMP 外の文字で照会より多く通し、byte 数（`len()`）ではかなで照会より少なく通すため採らない。判定は BIZ に置き、任意の文字列が入る唯一の経路である商品 CSV の取込み（preview_import の行検証と commit_import の TX 前の再検証）で閉じる。手入力の create_product は JAN（BIZ-01-D1）か §4.3 の発番で上限に届かず、update_product は product_code を変えないため判定を置かない。DB CHECK は置かない: `products.product_code` を外部キーで参照する定義が 8 あり、SQLite は CHECK の追加に `products` の再作成が要る一方、上の BIZ の判定で入口が閉じるため。

**BIZ-01-D10**: 文字列の形をpreviewと確定で再検査し、F2の割当はDB・持込み予約と照合する。

| # | 当たる行 | 行の error の文（`{値}` は CSV の値） |
|---|---|---|
| F1 | `商品コード` か `JANコード` が指数の形（ASCII 数字が 1 つ以上、任意で `.` と ASCII 数字 1 つ以上、`E` か `e`、`+`、ASCII 数字 1 つ以上。例 `4.90123E+12`・`5E+12`）。列ごとに判定し、両方が当たれば 2 つ出す | `{列}が指数の形です: '{値}'。Excel が桁を落として書いた値です。元の Excel でその列を文字列の値にして（TEXT の列）保存し直してください。セルを選んだときの上の欄（数式バー）に E+ が出るなら、元の資料から全部の桁を入れ直してください`（`{列}` は `商品コード` か `JANコード`。直し方は初期投入の手順書の流れ 1 の手順 4 の `TEXT` の列と同じで、普通は列ごとに 1 回で直り、使い手に 1 行ずつ打ち直させない。D-127） |
| F2 | 通常品の数字8/13桁のキーで元JANが空（列なしを含む）。割当を確認できた元JAN無し品だけ通す | 行・欄を示し、元資料のJANを戻して再検査する。 |
| F3 | `JANコード` が空でなく F1 に当たらず、BIZ-01-D1 の core validator（`biz::jan_code::validate`）が長さか文字で外す | `JANコードが8桁か13桁の数字ではありません: '{値}'。先頭の0が落ちていないかを見て、商品のバーコードの数字を元の資料から文字列で入れ直してください` |
| F4 | `JANコード` が空でなく F1 に当たらず、同じ validator がチェックディジットで外す | `JANコードのチェックディジットが合いません: '{値}'。商品のバーコードの数字を元の資料から入れ直してください` |

- 行の errors の中の順: 形の検査の文は全部、`JANコード` を読んだ直後の 1 か所に、上の表の順（F1 の `商品コード`、F1 の `JANコード`、F2、F3、F4）で入れる（F1 の `JANコード` と F3・F4 は排他、F2 と F1 の `JANコード` も排他）。行の error は今と同じく `ImportErrorRow.errors` の文字列で、wire の型は変えない。
- 単位変更の拒否、指数表記・元JANの検査数字の検査は全経路で維持する。
- 文を手入力の create（51 UI-01b-D17 と完全一致の 2 文）と分ける理由: CSV の行は Excel で直すので、原因の見当（先頭の 0、Excel の桁落ち）と直す場所（元の資料、文字列で入れる）を名指す。判定（validator）は共有し、文だけを経路が持つ。
- 旧DBの互換は22の新migration、割当済み商品の訂正は§4.3に従う。

---

### 4.9.1 bulk_set_plu_target（BIZ-01-D4。D-117 (2) で撤去）

> [D-194](../adr/2026-12-18-square-register.md) で替わる。番号の占有と商品の送信を分ける。登録結果の再照合と送信の再試行を混ぜない。 この節の旧機種用の条件を新しい作業の根拠にしない。

商品一覧の絞り込みに一致する全件を「PLU 対象にする / 外す」段階導入の道具は撤去した（関数・command・bindings・UI・test も無い）。どの商品をレジで売るかは、商品ごとの `plu_target`（UI-01b）と商品 CSV の任意列 `PLU対象`（§4.8、UI-01c）で決める。

### 4.9.2 前の JAN の別名（BIZ-01-D9、proposed・未実装、D-122）

**関数要求**: 商品の JAN を直すときに「前の番号のバーコードが付いた現物は店にありますか」を 1 回聞き、「ある」と答えた商品だけ、前の JAN をその商品の別名として残す（owner の決定、repo 外の回答台帳 TD-284・TD-286）。「ない」（既定）なら別名を作らず、前の JAN で売れた分は売上の取込みの `unmatched_product` の行エラーで知らせる（[32](32-biz-csv-import-service.md) §15.3 手順 4 b。黙って誤った商品へ付けない）。別名の表と不変条件は [master-tables](../db-design/master-tables.md) §1a。

**別名を作る条件**（3 つ全てを満たす商品だけ、前の JAN を別名にする）:

1. 直す前の JAN（`A`）が空でない。
2. 直す前に `A` を持つ商品がその商品 1 つだけ（`find_by_jan_code(A)` が 1 件）。共有 JAN（同じ JAN を複数の商品が持つ）の商品は、たどる先が 1 つに決まらないので聞かない。
3. 直した後に `A` を持つ商品が無い（同じ取込みの他の行が `A` を持つなら別名を作らない。その行の商品が `A` で引き当たる）。

問いを出すかと別名が成り立つかは分けて決める: 問いは下の「preview の判定」が上書きの選択に依らない部分だけで出し（広めに出る）、別名が成り立つかは下の「commit の判定」が実際の選択で決める。JAN を空にする変更（`A` → なし）も「直す」に入る。PLU の枠の有無・状態（`reserved` / `active` / `external` / 無し）は条件にしない（D-122 (2)。レジがアプリの JAN を別の枠にも持つ観測〈`external`〉があり、アプリはレジの枠を全部は知らない）。

**経路**: 今 JAN を変える経路は商品 CSV の上書き（§4.9）だけ（商品フォームの edit は JAN を読取専用にする。UI-01b-D11）。JAN を変える経路を新しく作るときは、同じ問いの条件・答えの運び方・commit の判定をその経路に入れ、入れるまでは別名を作らない（答えの無い経路の既定は「ない」）。商品が JAN を持つ全ての経路（商品フォームの新規〈§4.2〉、商品 CSV の新規と上書き、将来の経路）で、その JAN の別名は DB の trigger が消す（BIZ は消さない。master-tables §1a）。

**preview の判定**（§4.8 手順 5）: duplicate_rows の行 `r`（既存の商品 `P`）について、`P.jan_code = Some(A)`、`r.import_row.jan_code ≠ Some(A)`、DB で `A` を持つ商品が `P` だけ、新規の行（valid_rows）が `A` を持たない、の全てを満たせば `old_jan_question = Some(A)`、それ以外は `None`。上書きの選択に依らない条件だけで決める（ほかの重複行は、上書きするかが preview の時点で分からないので数えない。問いは広めに出る。ほかの重複行 `Q` の新しい JAN が `A` でも問いは出し、`Q` も上書きにして「ある」と答えた場合は commit の判定表の J6 が扱う）。**ほかの**重複行の上書きの選択から UI が問いの出し入れを判定し直す形は、判定の規則を UI に写すので採らない（判定は BIZ の 1 か所。その行自身の上書きの選択で問いを見せるかは [60](60-ui-product-import.md) UI-01c-D17）。

**preview の warning**（§4.8 手順 5）: 行の JAN が別名の表にあり、その別名の商品が行の商品と違うとき、`ImportRow.warnings` に「JAN {A} は商品 {別名の商品コード} の前の番号として売上をたどっています。取り込むと、この番号の売上はこの行の商品へ入ります」を足す（取込みは拒まない。DB の trigger が別名を消す）。行の商品が別名の商品と同じ（前の JAN へ戻した）ときは出さない。下の J5 はこの warning を利用者に見せた証拠として扱い、画面が 50 行の表示の制限と別に全件を見せる（[60](60-ui-product-import.md) UI-01c-D17）。

**答えの運び方**: UI-01c は `old_jan_question` が `Some` の重複行に問いを出し（既定「ない」）、送る集合を次の 1 式で作って `commit_import` の `old_jan_aliases` に載せる（[60](60-ui-product-import.md) UI-01c-D17 も同じ式、[42](42-cmd-sales-stocktake.md) §22.6）: `{ (r.import_row.product_code, r.old_jan_question) | r ∈ duplicate_rows, r.old_jan_question が Some, r に「上書き」を選んだ, r の答えが「ある」 }`。`old_jan` は問いで見せた値をそのまま返す（UI は書き換えない）。空の一覧は全て「ない」。

**commit の判定**（§4.9 手順 0b・2 e.。判定・error・回復の置き場はこの表だけで、§4.9・[42](42-cmd-sales-stocktake.md) §22.6・[60](60-ui-product-import.md) UI-01c-D17 はこの表を引く）: 下の行を上から順に確かめ、最初に満たさない行の error を返す。組 `(P, A)` は `old_jan_aliases` の 1 つの組（`P` = `product_code`、`A` = `old_jan`）で、組と行は送られた順に見る。J1・J2 は TX を開く前で DB を変えない。J3〜J7 は TX の中で、満たさなければ TX 全体を戻す（preview の後に DB が変わった場合。答えを黙って捨てず、問いで見せていない番号を別名にせず、別名の warning を見せずに別名を消さない〈TD-310 の原則〉）。名指す `{Q}`・`{商品コード}` が複数あるときは valid_rows の順で最初の行の商品。全ての行を満たせば組ごとに `insert_jan_alias(A, P)`。

| # | 時点 | 条件 | 満たさないときの error（型・field・message） | 回復（[60](60-ui-product-import.md) UI-01c-D17） |
|---|---|---|---|---|
| J1 | TX を開く前（手順 0b） | 各組の `product_code` が `overwrite_codes` にあり、`old_jan` が空でない | `BizError::ValidationFailed`（field なし）「前の番号の答えは、上書きする行にだけ付けられます」 | UI が上の「答えの運び方」の 1 式で送る限り起きない。起きたら preview し直す |
| J2 | TX を開く前（手順 0b） | 同じ `product_code` に違う `old_jan` の組が無い（同じ組の重複は 1 つとして扱う） | `BizError::ValidationFailed`（field なし）「前の番号の答えが同じ商品に 2 つあります」 | J1 と同じ |
| J3 | 行を処理する前（手順 2 e.） | 組ごとに、商品 `P` があり、`P.jan_code = A`（問いで見せた前の JAN と DB の今の JAN が同じ） | `BizError::ValidationFailed`（field なし）「商品 {P} の JAN が確認の後に変わりました。もう一度プレビューしてください」 | ファイルを選び直して preview し直す（preview が今の DB で問いを出し直す） |
| J4 | 行を処理する前（手順 2 e.） | 組ごとに、`A` を持つ商品が `P` だけ | `BizError::ValidationFailed`（field なし）「前の番号 {A} を商品 {P} のほかにも持つ商品があります（共有になりました）。もう一度プレビューしてください」 | J3 と同じ（共有になった `A` には問いは出なくなり、`A` の売上は [32](32-biz-csv-import-service.md) §15.3 手順 4 b の既存の共有 / 1 件ヒットの規則に従う） |
| J5 | 行を処理する前（手順 2 e.） | 答えの有無に依らず、取込みの行（valid_rows の新規の行と上書きを選んだ重複行）ごとに、行の JAN `A` が別名の表にあり、その別名の商品 `X` が行の商品と違うなら、行の `warnings` に、`A` と今の `X` で上の「preview の warning」の文を作った文字列と一致する要素がある（preview の後に別の取込みで別名ができた、または別名の商品が変わった行を見つける） | `BizError::ValidationFailed`（field なし）「前の番号 {A} が確認の後に商品 {X} の別名になりました。もう一度プレビューしてください」 | J3 と同じ（preview し直すと warning が出て、その画面で取り込むかを決められる） |
| J6 | 全行を処理した後（手順 2 e.、COMMIT の前） | 組ごとに、上書きを選んだ別の重複行 `Q` が `A` を持たない（実際の `overwrite_codes` で判定する条件 3） | `BizError::ValidationFailedAt { field: "old_jan_aliases", message }`、message「商品 {Q} の行が前の番号 {A} を使うので、商品 {P} の問いは『ない』にしてください」 | UI が preview・答え・上書きの選択を保ったまま message を出し、`P` の答えを「ない」に直すか `Q` をスキップすれば、preview をやり直さずにもう一度確定できる（field `old_jan_aliases` はこの行だけで、増える wire はこの field の値だけ） |
| J7 | 全行を処理した後（手順 2 e.、COMMIT の前） | 組ごとに、J6 のほかに `A` を持つ商品が無い（`P` の行が `A` を直していない、新規の行が `A` を持つ。preview の後に変わった場合だけ起きる） | `BizError::ValidationFailed`（field なし）「前の番号 {A} を取込みの後も持つ商品があります（{商品コード}）。もう一度プレビューしてください」 | J3 と同じ |

UI は回復を field の値で分ける（field `old_jan_aliases` = J6、field なし = ほかの行）。CMD は既存の変換で型と field をそのまま写す（[42](42-cmd-sales-stocktake.md) §22.3・§22.6）。

**そのほかの限界**（受け入れ済み。D-122 の Guarantee range）: 先に別の経路（別の CSV の取込み）で前の JAN を直して「ない」と答えた後に、「ある」にする手段は無い（問いは JAN を直すときの 1 回だけ。別名を消す画面を持たないことと対）。

**共有元JANとの関係**: 店内コード・現在の元JANに候補があればD-122の別名を使わない。

**理由と却下**（詳細は decision-log D-122）: 問いを JAN を変える経路の 1 か所に置き、消すのは DB の trigger に任せる。却下: 前の JAN の枠（`plu_slots`）の列に別名を持たせる（D-117 の round 1 の形。枠の状態の CHECK と照合の遷移に継ぎ目ができる）、JAN を書く経路ごとに別名を消す（経路の挙げ漏れで古い別名が生き返る）、`product_repo` の INSERT / UPDATE の関数の中で消す（`products.jan_code` を別の SQL で書く将来の経路・migration が漏れる）、答えの合わない commit で別名を書かずに続ける（「ある」の答えが黙って消え、その番号の売上が行エラーになる理由が分からない）。

**Revisit**: 商品フォームの edit で JAN を変えられるようにするとき（同じ問いを足す）。別名の一覧・削除の画面が要る事情が出たとき（誤って「ある」と答えた別名を消すには、今はその JAN を持つ商品を登録するか開発者が消す）。売上の引き当て以外（商品検索・棚卸し・入庫のバーコードの読取り）でも前の JAN を引きたい事情が出たとき。

### 4.10 BizError列挙型（Phase 5 拡張）

```
enum BizError {
    ValidationFailed(String),
    ValidationFailedAt { message: String, field: String },
    NotFound(String),
    DuplicateProductCode(String),
    DatabaseError(DbError),
    ImportError(String),
    IdempotencyConflict(String),
    StocktakeInProgress(String),      // Phase 5 追加: BIZ-06（進行中の棚卸しが存在）
    StocktakeNotInProgress(String),   // Phase 5 追加: BIZ-06（棚卸しが完了済み）
}
```

`ValidationFailedAt` は、業務 validation をBIZ層に一本化したまま
`CmdError.field` を保持する必要がある場合に使う。CMD変換後は
`CmdError { kind: "validation", message, field: Some(field) }` となる。
field を持たない既存 validation は `ValidationFailed(String)` を維持する。

**設計判断 — UncountedItemsExist を設けない理由**: BIZ-06 の complete_stocktake は未入力商品がある場合に `ValidationFailed` を返す（メッセージに件数を含める）。専用バリアントは不要。CMD層は `ValidationFailed` のメッセージ内容でUI表示を分岐できる。
