# Plan Packet: restore の後に、レジで使われている PLU の枠に重ねて書く道を塞ぐ（古い SD の照合と、restore の前に書き出した枠）

起票: 2026-11-27。出所は PR #307（PLU の書出しの見直しの runtime、R4）の Final が合成で再現した 2 つの経路と、それを直すという owner の決定。#307 の中で直すと Amendment と fresh broad の Final 2 本が要るので、#307 の直後の別の lane にした。実装は #307 の merge と、この branch の `origin/main` への同期の後に始める（Scope）。

- 経路ア（古い SD）: Codex 1174、PR #307 の issuecomment-7220169252。直すという owner の決定は repo 外の回答台帳 TD-948。
- 経路イ（restore の前に書き出した枠）: PR #307 の Final（fresh broad、head `80aedcef`）の P1。owner の決定（repo 外の回答台帳 TD-971、2026-11-30）の要旨は、塞げるならどの lane でもよい、で、Coordinator が #307 を遅らせないためこの lane で塞ぐと決めた。#307 は Guarantee range に「#315 で塞ぐ」と書いて先へ進む。
- 商品の側のずれ（restore の後に、レジと違う値段のまま反映済みに見える）: この lane の計画の段で見つけ、owner が restore の後は PLU の対象の商品を全部未反映に戻すと決めた（repo 外の回答台帳 TD-976、2026-11-30。DR-6）。
- 同じ PC の restore の後に書出しを止めない: 計画の review round 1 で、枠の表と精算回数を引き継げば照合日時を消す理由が無くなると分かり、owner が照合日時も 1 組として残すと決めた（repo 外の回答台帳 TD-979。DR-3）。
- 新しい PC に戻した後の経路イ: 計画の closure round 2 で、#307 の restore の後の知らせ（まず今の SD を読む）に従うと新しい PC で照合が通ると分かり、owner が次の締めの後の SD を読むまで書出しを止めると決めた（repo 外の回答台帳 TD-982、2026-11-30。DR-5）。

## Workflow State

- Risk: R4
- Plan Commit: f61860b90a8b06378050a7fb6cc95705c6a39156
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R4

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R4 の「backup の復元」に当たる: restore（71 §71.7 `restore_backup`）のステップ 6a に、復元の前の DB から PLU の記録の 1 組（枠の表・精算回数・照合日時・次の締めを待つ印）を読み、復元した DB へ書く手順と、復元した DB の PLU の対象の商品を未反映に戻す手順を足し、その書込みの失敗を復元の失敗（元の DB への巻き戻し）にする。あわせて、照合（BIZ-04 の 33 §16.3 手順 2）に、新しい PC に戻した後の待つ印の分岐を 1 つ足す。守る対象は、レジに書いたら DB を戻しても戻らない PLU の枠（D-168 の Why (1) と同じ物差し。先例は #307 の packet の Risk の (2)）。

## Goal

Goal Invariant:

restore は DB を backup の時点へ戻すが、レジは戻らない。レジの PLU の枠についてアプリが持つ記録の 1 組（`plu_slots` の全行、最後に照合した精算回数、最後に照合した日時、次の締めを待つ印）を、restore で古い方へ戻さない。戻すと、レジで使われている枠を空きと見て別の商品に割り当てうる。経路は 2 つある。1 組を残せて照合日時がある restore の後は、PLU の記録が restore の直前と同じなので、書出しを止めない（owner の決定、repo 外の回答台帳 TD-979）。残すものが無い新しい PC では、戻した後に最初に読んだ SD では照合せず、それより後の締めの SD を読むまで書出しを止める（owner の決定、repo 外の回答台帳 TD-982）。商品の側（値段・名称・未反映の印）は backup の時点へ戻すので、restore の後は PLU の対象の商品を全部未反映にし、次の差分でレジをアプリの値にそろえられるようにする（DR-6）。

- 経路ア（古い SD）: 精算 40 で backup → 45 で 217 番の占有を照合 → 40 へ restore → 217 番が空だった精算 42 の SD を読む → 42 は 40 より新しいので照合が成り立ち、217 番を予約する。SD の物（カード）の入れ替えの話でなく、SD の中身の精算の新しさの話で、古い SD の中身を新しい SD に丸ごと写しても同じく起きうる（owner の理解の確かめ、repo 外の回答台帳 TD-966）。
- 経路イ（restore の前に書き出した枠）: 精算 42 を照合してから backup → 商品 A を 217 番に書き出す → レジが 43 を締める（217 番はまだ空）→ A をレジへ入れて確認する → restore → 精算 43 の SD を読むと照合が通り、217 番が空きに見えて商品 B に割り当てる。古い SD でなく、レジに差している今の SD で起きる。backup の時点と restore の直前の精算回数はどちらも 42 なので、精算回数だけを引き継いでも塞がらない。新しい PC に戻したときは引き継ぐ枠の表が無いので、同じ経路を「今の SD では照合しない」で塞ぐ。

### 最小完了条件

- 同じ PC で backup を restore した後の DB は、PLU の記録の 1 組が復元の前の DB のものになり、復元の前の DB に照合日時があれば、書出しは restore の前と同じに続けられる（引き継がない場合は S1 の表。そのときは backup のままで、次の照合まで書出しが止まる）。
- 経路ア（精算 40 で backup → 45 で 217 番の占有を照合 → 40 へ restore → 217 番が空の精算 42 の SD を読む）で、照合せず、217 番が空きとして予約されない。照合しなかったことと理由は、SD を読んだその場（売上データ取込みの読み終えた画面）に今の知らせ（55 UI-07-D15 (8)）で出る。
- 経路イで、restore の直後に SD を読まずに書き出しても、精算 43 の SD で照合した後に書き出しても、217 番は商品 A の JAN の枠のままで、商品 B の行に 217 番が出ない。
- 新しい PC（一度も照合していない DB）に backup を戻した後、最初に読んだ SD（backup の時点より後の締めでも）では照合せず、書出しは止まったまま。それより後の締めの SD を読むと照合し、書出しが戻る。止まっている間、PLU 書出しの画面は今の知らせ（67 §67.9）を出す。
- 最初の照合より前に作った backup（精算回数の key が無い）を戻した後、restore の前に最後に読んだ SD と同じ精算の SD では照合せず、枠の表は restore の前のまま。
- restore の直後、PLU の対象の商品が全部、未反映の一覧に出る。backup の後に値段を直してレジへ入れて確認した商品が、前の値段で反映済みのまま残らず、次の差分が復元した DB の値で同じ枠へ書き直す（DR-6）。
- 店の操作は増えない（restore の操作も SD を読む操作も今のまま）。画面の文と分岐は変えない。

### 失敗定義

- restore の後に、restore の前の最後の照合より小さい精算回数の Z004 で照合が成り立つ（`plu_slots` か `plu_register_snapshot_at` が変わる）。
- restore の前の DB でアプリ管理（`reserved` / `active`）だった枠が、restore の後の書出しで別の JAN に割り当てられる（照合がレジ側に別のコードを観測して、今の規則〈33 §16.3 の表〉で外れた枠を除く）。
- 復元した DB の PLU の記録が 1 組でなくなる: `plu_slots` に復元の前の DB の行と backup の行が混ざる、引き継ぐ行で枠の表・精算回数・照合日時・待つ印のどれかだけが引き継がれる、引き継がない行で待つ印の外が引き継がれる・復元の前の DB の待つ印が落ちる。
- 復元の前の DB の `plu_slots` に行の欠けがあるのに置き換えて、欠けた番号の backup の枠が空きになる。
- 引き継がない restore の後に照合日時が残り、照合の前に書出しが通る。引き継ぐ restore で、復元の前の DB に照合日時が無かったのに backup の照合日時が残る。
- 新しい PC に戻した後、最初に読んだ SD で照合が成り立つ。または、待つ印が消えず、後の締めの SD を読んでも照合が始まらない。restore をしていない DB（新しく入れた店）の最初の SD の読取りで照合しなくなる。
- backup の方が精算回数が大きいのに、PLU の記録が復元の前の DB のものに置き換わる。
- 復元した DB への書込み（引き継ぎ・待つ印・未反映に戻す）が失敗したのに、復元した DB の接続が公開される。
- 復元の前の DB の読取りの失敗で、店が restore できなくなる（DR-2）。
- restore の直後に、PLU の対象の商品が反映済み（`plu_dirty=0`）のまま残る。対象でない商品が未反映になる。
- restore の前と後で、`plu_slots`・PLU の 3 つの key・対象の商品の `plu_dirty` の外の DB の内容・backup・PC の外の控え（`offsite-backup.json`）・restore の manifest の契約（MNT-01-D1・D4・D5）が変わる。

### 非目的

- レジの精算回数が戻ったとき（初期化・修理）の照合の脱出（D-117 の Revisit のまま）。
- 引き継がない restore のうち、復元の前の DB に精算回数の key があった行（S1 の表の、backup の方が新しい・SQL の error・行の欠け）の後に、backup の時点と等しい精算回数の SD を読んでも照合せず、次の締めの後の SD を読むまで書出しが止まることの解消（#307 のまま。待つ印が無ければ、backup より後の締めの SD を読めば照合する）。同じ精算回数の SD を照合しない規則（33 §16.3 手順 2）も変えない。
- PC を失って新しい PC に restore するとき（71 §71.13 の本番の復元）に、古い PC の PLU の記録を新しい PC へ運ぶこと（DR-4）。
- restore の後に対象の商品が全部未反映になった理由を名指す文を画面に足すこと（UI の文を変えない。Design Readiness の前提）。
- 整数として読めない精算回数の key を引き継いだ DB を、店が画面の案内で直せるようにすること（開発者が key を直す。DR-2、計画の review round 1 の裁定 7）。
- CV17・SR-S4000 の実機の L3（行の形を変えない。D-168 (7)）。
- #307 の Scope のうち、S4 の 1 分岐（待つ印があるときの手順 2）の外（照合の表・gate・migration・Diff の群・confirm の照合・prepare の割当て）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

着手の条件: PR #307 が main に merge され、この branch を `origin/main` に単段で同期した後に実装を始める。#307 の Final の是正で 71 §71.7 ステップ 6a・33 §16.3・§16.4・§16.8・67 §67.9・D-168・`plu_slots` の列と状態の文や code が変わっていれば、下の S1〜S4 をその版に当て直す（変わり方が塞ぐ形に触れれば計画の review をやり直す）。#307 が 33 §16.8 に足した「#315 で塞ぐ」の文は、S3 で置き換える。D-168 の本文の同じ文は決定の履歴なので消さず、`Superseded in part by: D-176` の行で引く（AC14）。

塞ぐ形: restore で失われるのは、復元の前の DB が持つ PLU の記録の 1 組: `plu_slots`（レジの枠の観測と、アプリが JAN に割り当てた枠）と、`app_settings` の 3 つの key、`plu_register_snapshot_settlement_no`（最後に照合した精算回数）・`plu_register_snapshot_at`（最後に照合した日時）・`plu_register_snapshot_wait_next_close`（次の締めを待つ印。この lane が足す。値は見ず、行があるかだけを見る）。restore がこの 1 組を復元の前の DB から読み、S1 の表で引き継ぐと決まれば、復元した DB の 1 組を 1 つの TX で置き換える（ステップ 6a）。引き継がないと決まれば、今までどおり照合日時を消して次の照合まで書出しを止め、復元の前の DB に精算回数の key が無い（新しい PC）ときは待つ印を置き、復元の前の DB に待つ印があれば残す。新しい表・列・状態・migration を作らない（比べた候補は Design Readiness）。照合の表（33 §16.3）・prepare の gate と割当て（33 §16.3・§16.4 手順 4〜5）・confirm（33 §16.5）は変えない: 引き継いだ精算回数より小さい SD は今の `SkippedOlder` になり、引き継いだ `reserved` / `active` の枠は今の sticky と空き探しの規則で別の JAN に渡らない。照合に足すのは、待つ印があるときの手順 2 の 1 分岐（S4）だけ。あわせて同じステップ 6a で、復元した DB の PLU の対象の商品を全部 `plu_dirty=1` にする（DR-6）。未反映の一覧・Diff・confirm の規則（33 §16.4・§16.5・§16.6.1）は変えない: 全部が今の一覧に出て、今の Diff が今の枠へ書き直し、今の confirm が外す。

- S1 restore（71 §71.7 ステップ 2〜3 と 6a、MNT-01-D13）: `src-tauri/src/mnt/restore.rs` の `restore_backup_with_ops`。
  - 読む（`drop(current_conn)` の前、今の接続で）: 3 つの key と、`plu_slots` の全行（今ある `plu_slot_repo::list_slots`）。読んだ行の番号が 217〜5000 の全件（4,784 行。plu-tables §25 の CHECK と事前投入）と一致するかを、ここで確かめる（0 行も欠け）。退避した file を後から開いて読まない（checkpoint が終わらないまま退避すると最後の更新は WAL にあり、退避の名前の WAL を SQLite は main に結び付けない）。
  - ステップ 6a（`install_result` の中）の順。復元した DB への読み書きのどれが失敗しても `install_result` の `Err` にし、ステップ 8 の巻き戻しで `RestoreError::Recovered`（復元した DB の接続を公開しない）。
    1. 復元した DB の key `plu_register_snapshot_settlement_no` を読み、下の表で行を決める（最後の行〈読めない・行の欠け〉は、復元の前の DB の key の値に依らず、ほかの行より先に当てる）。精算回数は S2 の 1 か所の読み方で整数にして比べる（文字列のまま比べない。前の 0 のある値と無い値は等しい）。
    2. PLU の対象の商品（`plu_target=1`）を全部 `plu_dirty=1` にする（DR-6。S2 の `mark_all_plu_targets_dirty`。下の表のどの行でも。対象が 0 件なら何も変えずに成功）。`plu_exported_at`・`updated_at`・対象でない商品は変えない。
    3. 決めた行のとおりに PLU の記録を書く。
       - 引き継ぐ行: 1 つの TX で、`plu_slots` の全行（S2 の `replace_all_slots`）と 3 つの key を、復元の前の DB と同じにする。復元の前の DB に値がある key は、その文字列をそのまま書く。値が無い key は消す（backup の照合日時・待つ印を残さない）。一部だけを書かない（失敗の後に途中の DB が残らないことは巻き戻しが持ち、TX は 4,784 行の書込みを 1 回にまとめる）。
       - 復元の前の DB に精算回数の key が無い行: 照合日時を消し、待つ印を書く（backup に精算回数の key が無くても書く）。
       - ほかの引き継がない行: 照合日時を消す。復元の前の DB に待つ印があれば（SQL の error の行では、待つ印の key を読めたとき）待つ印を書く。backup の待つ印は消さない。

    | 復元の前の DB | backup の key | 復元した DB の PLU の記録 | restore の後の書出し |
    |---|---|---|---|
    | 精算回数の key が無い（一度も照合していない: 新しい PC・作り直した DB。前の版から更新して最初の照合の前） | どれでも | backup のまま（照合日時は消す）。待つ印を置く | 最初に読んだ SD では照合せず、それより後の締めの SD を読むまで止まる（S4。DR-5） |
    | key が整数 | 無い・整数として読めない・復元の前の DB 以下（等しいを含む） | 復元の前の DB の 1 組 | restore の前と同じ（復元の前の DB に照合日時があれば続けられ、無ければ次の照合まで止まる） |
    | key が整数 | 復元の前の DB より大きい | backup のまま（照合日時は消す）。待つ印は、復元の前の DB か backup にあれば置く | 次の照合まで止まる |
    | key が整数として読めない文字列（空文字・`i64` を超える値を含む） | どれでも | 復元の前の DB の 1 組（key はその文字列のまま。照合は今の規則〈key が読めなければ照合しない〉で止まったまま。DR-2） | restore の前と同じ |
    | 読むときに SQL の error（3 つの key・`plu_slots` のどれでも）、または `plu_slots` の番号が 217〜5000 の全件と一致しない | どれでも | backup のまま（照合日時は消す）。待つ印は、復元の前の DB か backup にあれば置く。`tracing::warn!` を残して復元を続ける（DR-2） | 次の照合まで止まる |

  - 引き継がないもの: 商品の側の列（`plu_exported_at`・`plu_target`・売価・名称。`plu_dirty` は手順 2 で決まり、復元の前の DB の値は使わない）と操作ログ。
  - 起動時の reconcile（`reconcile_restore_with_ops`）と `cleanup_committed` には足さない（ステップ 6a は `committed` の前に済むので、中断しても元の DB か、6a を終えた DB のどちらかが残る。MNT-01-D5 の不変条件のまま）。
  - test: restore だけで見られるものは同じ file の test module（今の `test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no` の隣）。restore と照合・書出しを通しで見るもの（AC5〜AC9・AC11）は、合成の Z004 と商品の seed の helper がある `src-tauri/src/biz/plu_export_service.rs` の test module から `crate::mnt::backup::{create_backup, restore_backup}` を呼ぶ（production の公開範囲を広げない）。
- S2 db の repository（D-147 の 4。MNT は BIZ を呼ばないので、restore が使うものを db に置く）。`src-tauri/src/db/plu_slot_repo.rs`:
  - 精算回数の読み方と 3 つの key 名: 今は BIZ-04 の private な `parse_settlement_no` と定数（`SNAPSHOT_AT_KEY`・`SNAPSHOT_SETTLEMENT_NO_KEY`）が `src-tauri/src/biz/plu_export_service.rs` にあり、`src-tauri/src/mnt/restore.rs` は key 名を文字列で持つ。ここへ移し、待つ印の key 名を足して、両方がここを使う（読み方は今の規則のまま: ASCII の数字だけ、`i64` に収まる、前の 0 を許す）。`rg -n 'plu_register_snapshot_(at|settlement_no|wait_next_close)|parse_settlement_no' src-tauri/src --glob '!**/schema_v*.rs'` で production の呼出し側を全部当てる（test の文字列はそのままでよい）。過去の migration（`src-tauri/src/db/schema_v*.rs`）は、その版の時点の key 名を literal のまま持つ（定数に寄せない）。
  - `replace_all_slots`（新しい関数 1 つ）: 呼出し側の TX の中で、全行をいったん空き（`status='free'`・`scanning_code` が NULL）にしてから、渡された行を memory No. ごとに今ある `update_slot` で書く。行ごとに上書きするだけだと、同じ JAN の `reserved` / `active` が途中で 2 行になり、partial UNIQUE（plu-tables §25）で落ちる。渡す行が全件であることは呼ぶ側（S1 の読む段）が確かめる。渡された行の memory No. が書く先に無ければ、今の `update_slot` の error で TX ごと戻る。
  - `src-tauri/src/db/product_repo.rs` に `mark_all_plu_targets_dirty`（新しい関数 1 つ。`UPDATE products SET plu_dirty=1 WHERE plu_target=1`）。条件は今の BIZ-04 の `mark_target_products_dirty`（照合の missing・conflict で使う。JAN で絞る）と同じ `plu_target=1` で、廃番の商品は廃番化で対象から外れている（33 §16.6）。BIZ-04 の関数は変えない。
- S3 設計正本（実装の PR で書き換える。計画の段では書かない）:
  - `docs/function-design/71-mnt-backup.md` §71.7 のステップ 6a（S1 の順と表に書き直す）と MNT-01-D13（題・決定・Why・Rejected alternatives・Guarantee range。「照合日時を消す」だけの決定を、1 組を残すか、消して止めるか、待つ印を置くかの決定に書き直す）、§71.10 の MNT-01-D13 の行。
  - `docs/function-design/33-biz-plu-export-service.md`: §16.3 手順 2〜3（待つ印があるときの分岐〈S4〉を足し、`Unchanged` の説明の「何も変えない」を、待つ印の分岐では精算回数の key と待つ印が変わる、に当て直し、照合日時が無いときも等しければ照合しない理由の文を、引き継がなかった restore の後と migration の後、に当て直す。引き継いだ restore の後は、等しい SD は今の「既に写した観測」に当たる）、§16.3 の gate の段落の括弧「（一度も照合していない・restore の後。§16.8）」（restore の後で照合日時が無いのは S1 の表の場合、に当て直す）、§16.3 の「照合済みの記録」の段落（restore が 1 組を引き継ぐことを 1 文）、§16.7 の依存の表（`db::plu_slot_repo`・`db::product_repo` の用途）、§16.8 の「DB の restore の後」（段落ごと書き直す。「受け入れる限界」と「PR #315 で塞ぐ」の 2 つの文を消し、1 組の引き継ぎ・引き継がないときの止まり・新しい PC の待ち・対象の商品を未反映に戻すことを書く）、§16.9 の「アプリ管理の枠の JAN をアプリの操作で別の JAN に変えない」（restore でも戻さないことを 1 文）。
  - `docs/function-design/67-ui-plu-export.md`: UI-08-D11 の括弧「（restore の後。33 §16.8）」と、§67.9 の snapshot required after restore の説明の文（この状態になる場合を「restore の後に照合日時が無いとき」に、今の SD を読めば直る場面と直らない場面を S1 の表に当て直す）。UI の文と code は変えない。
  - `docs/db-design/plu-tables.md` の §25 の役割（restore で古い方へ戻さない）、`db::plu_slot_repo` の責務（全行の置き換え、精算回数の読み方と key 名）、`app_settings` の key の表（2 つの key の行を直し、待つ印の行を足す）。`docs/function-design/20-io-product-repo.md` §2.3 の `db::plu_slot_repo`（IO-01-D4。`replace_all_slots`・読み方・key 名）と `mark_all_plu_targets_dirty`、`docs/architecture/io-task-specs.md` の plu_slot_repository の行。
  - `docs/db-design/master-tables.md` の `plu_dirty` の行と「plu_dirtyフラグの理由」（ON の契機に restore を足す）。
  - `docs/decision-log.md` に D-176（予約済み）を足し、D-160 (7) の Decision・Guarantee range・Why と、D-168 の (3) の restore の文・Guarantee range の該当の文（「D-160 (7) の穴。直さずに受け入れる」「同じ日の backup を restore した後は…止まる」「最初の照合より前に作った backup…」と、経路イの「#315 で塞ぐ」）を `Superseded in part by: D-176` の行で引く（本文は消さない）。D-176 の中身は次のとおり。
    - Decision: (1) restore は、復元の前の DB の PLU の記録の 1 組（`plu_slots` の全行・最後に照合した精算回数・最後に照合した日時・待つ印）を、S1 の表で復元した DB へ残す。残した後に照合日時があれば書出しを止めない（owner の決定 TD-979）。残さないときは、今までどおり照合日時を消して次の照合まで止める。(2) 復元の前の DB に精算回数の key が無い restore（新しい PC）の後は、最初に読んだ SD では照合せず精算回数を覚えるだけにし、それより後の締めの SD で照合する（owner の決定 TD-982。最初の SD を読む前に別の backup で戻し直しても、待つ印を残して待ちを外さない）。(3) restore は、復元した DB の PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す（owner の決定 TD-976）。restore の側の位置はどれもステップ 6a（`committed` の前）で、復元した DB への書込みの失敗は復元の失敗にする。照合の表・prepare・confirm・未反映の一覧の規則と、引き継いだ枠を解く規則（33 §16.3 の表）は変えない。
    - Guarantee range: (a) 復元の前の DB を読むときに SQL の error が出たとき（DR-2）と、`plu_slots` の行が欠けていたときは、読めた待つ印の外を引き継がず、D-168 の範囲の穴（経路ア・イ）が残る。(b) restore の後に照合日時がある DB（引き継いだ restore で、復元の前の DB に照合日時があったとき）は、書出しを続けられる。restore の前に最後に読んだ SD と同じ精算回数の SD は照合しない（既に写した観測）。restore の後に照合日時が無い DB（引き継がない restore と、引き継いだ restore で復元の前の DB に照合日時が無かったとき）は、次に照合するまで書出しが止まり、その間 UI-08 が今の知らせ（67 §67.9。精算回数の key があれば snapshot required after restore、無ければ snapshot required）を出す。(c) 新しい PC への restore は引き継ぐものが無い（DR-4）。戻した後は、最初に読んだ SD より後の締めの SD を読むまで書出しが止まる（DR-5）。残る限界は 2 つ: 最初に読んだのが古い SD（レジの今より古い中身）だと、次に今の SD を読んだときに照合が通り、その締めの後に前の PC がレジへ入れた枠を空きと見うる（DR-4 と同じく、古い SD の中身を読まなければ起きない）。最初の読取りが遅れると、その読取りの次の締めまで止まる（知らせの文は、まず読むことを案内する）。(d) 未反映に戻すのは印だけで、レジの中身は次の差分を CV17 でレジへ入れるまで backup の後の値のまま。restore の直後は対象の商品が全部未反映で、その後に confirm で外した分を除いて次の差分に出る。backup の後に作った商品（復元した DB に無い）と、復元した DB で対象でない商品のレジの登録は残り、引き継いだ枠は「対象の商品を持たない JAN の枠」（33 §16.6）として残る（アプリは枠を消さない。D-117 (1)）。(e) 開発者が key を消した後（D-117 の Revisit。新しい PC と同じ行に当たり、待つ印が付く）は引き継がない。backup の方が精算回数が大きいとき（別の系列の DB か、新しい PC に戻した後により新しい backup で戻し直したとき）は、待つ印の外を引き継がない。(f) v16 より前の版から更新して最初の照合の前の DB は、精算回数の key が無いまま `reserved` / `active` の枠を持てる（22 §24 の migration は枠を保ち、key を作らない）。この DB からは引き継がない（新しい PC と同じ行に当たる）。店に入る最初の版は #307 より後なので、店の DB では起きない（D-168 の「本番の DB は無い」）。(g) 整数として読めない key を引き継いだ DB は、照合が止まったままで、画面の案内では直らない。開発者が key を直す（DR-2）。
    - Revisit: D-168 の「restore の後の同じ日の SD で書出しが止まることが店で困るとき」を、新しい PC に戻した後に次の締めまで止まることが店で困るとき、に置き換えて持つ。restore の直後に対象の商品が全部未反映になることが店で困るとき（DR-6）。
  - traceability: 新しい test が REQ-907 を使うので `cd src-tauri && cargo run --bin generate_traceability` で `docs/function-design/90-traceability.md` を作り直す。
- S4 照合の 1 分岐（BIZ-04、33 §16.3 手順 2）: `src-tauri/src/biz/plu_export_service.rs` の `refresh_plu_register_snapshot_from_sd`。Z004 を選ぶ所（手順 1〜2 の、精算回数が最大の 1 本と、同じ値で中身の違う Z004 の扱い）は今のまま。待つ印が無ければ、比べも今のまま（新しく入れた店の最初の読取りは、今までどおり照合する）。待つ印があるときだけ、選んだ Z004 の精算回数 N と key の比べを次の表にする。

  | N と精算回数の key | 結果 |
  |---|---|
  | key が無い、または N が key より大きい | 照合しない。1 つの TX で key を N にし、待つ印を消す。`Unchanged` を返す |
  | N が key と等しい | 照合しない。待つ印を消す。`Unchanged` を返す（backup がその締めの照合の後のもの。次の締めの SD は今の規則で照合する） |
  | N が key より小さい | 今のまま `SkippedOlder`（待つ印は残す。古い SD を基準にしない） |
  | key が整数として読めない | 今のまま `Unchanged`（待つ印は残す） |

  使える Z004 が無い・同じ値で中身が違うときは今のまま `Unchanged`（待つ印は残す）。書込みの失敗は今の照合の失敗と同じ `Err`（CMD-12 は scan を失敗にせず、待つ印が残るので次の読取りでやり直す）。待つ印を消した後は今の規則だけが働く: key より大きい SD で照合し、照合日時が入って書出しが戻る。戻り値の型・CMD・bindings・画面は変えない。

Non-scope: `src-tauri/src/lib.rs`・`src-tauri/src/db/mod.rs`・`src-tauri/src/db/migration.rs`・`src-tauri/src/db/schema_v*.rs`（#311 の範囲。この lane は migration を足さず、過去の migration を変えない。待つ印は `app_settings` の行で、schema を変えない）、`offsite-backup.json` と PC の外の控え（§71.11）、22 の migration の手順、67 の UI-08 の文と code、55 の UI-07、`docs/backlog.md`。

## Acceptance Criteria

- AC1（S1、引き継ぐ側）: 復元の前の DB の key が `45`・照合日時が T、backup の key が `40`・照合日時が T とは別の値で、2 つの DB の `plu_slots` が違う（同じ JAN を、復元の前の DB は 217 番の `active`、backup は 218 番の `reserved` で持つ組を含む）とき、`restore_backup` の後の接続で、`plu_slots` の全行・全列が復元の前の DB と同じ、key `plu_register_snapshot_settlement_no` が `45`、`PluRegisterSnapshotSummary` の `snapshot_at` が T（文字列がそのまま）で `has_settlement_no` が true、待つ印が無い（backup に待つ印があっても消える）。復元の前の DB に照合日時が無く待つ印がある（key は `45`）ときは、復元した DB にも照合日時が無く（backup の値が残らない）、待つ印があり、`prepare_plu_export` が `register_snapshot_required` で拒まれる。どちらも、`plu_slots`・3 つの key・対象の商品の `plu_dirty` の外は backup のまま（今の test の supplier の確かめと、商品の売価・`plu_exported_at` が backup の値のままであること）。
- AC2（S1、引き継がない側と境）: backup の key が復元の前の DB より大きい（backup `50`・復元の前 `45`）とき、復元の前の DB に key が無い（`plu_slots` に `reserved` の行と照合日時があっても。前の版から更新して最初の照合の前の形）とき、どちらにも key が無いときは、`plu_slots` の全行と精算回数の key が backup のまま（無ければ無いまま）で、照合日時が無く、`prepare_plu_export` が `register_snapshot_required` で拒まれ、backup に key があれば `has_settlement_no` が true。待つ印は、復元の前の DB に key が無い 2 つの場合にあり、backup の方が大きい場合は、復元の前の DB か backup にあればあり、どちらにも無ければ無い。等しい（`42` と `042`）・backup に key が無い・backup の key が整数として読めないときは、復元の前の DB の 1 組（AC1 と同じ確かめ）。
- AC3（S1・DR-2・行の欠け）: 復元の前の DB の key が整数として読めない（空文字を含む）とき、復元した DB の PLU の記録は復元の前の DB の 1 組で、key はその文字列のまま、続く `refresh_plu_register_snapshot_from_sd` が照合しない（`Unchanged`）。3 つの key か `plu_slots` を読むときに SQL の error が出るとき、また復元の前の DB の `plu_slots` から 217 番の行だけが欠けている・行が 0 件のとき（key は整数、backup の 217 番は商品 A の JAN の `active`）は、`restore_backup` が成功して `tracing::warn!` を残し、復元した DB の `plu_slots` の全行と精算回数の key が backup のまま（217 番が A の `active` のまま）で、照合日時が無い。行の欠けの場合に復元の前の DB に待つ印があれば、復元した DB にも待つ印がある。
- AC4（S1）: 復元した DB の中の trigger が、精算回数の key の書込み、照合日時の key の書込みと `DELETE`、待つ印の key の書込みと `DELETE`、`plu_slots` の `UPDATE`、`products` の `plu_dirty` の `UPDATE` のどれかを拒むとき（引き継ぐ行と、引き継がない行のそれぞれで、その行が行う書込みについて）、`restore_backup` が `RestoreError::Recovered` を返し、元の DB に戻り（key が `45`・照合日時が T のまま、`plu_slots` と商品の `plu_dirty` が復元の前のまま）、restore の遺物（manifest・`.restore_backup`）が残らない。
- AC5（経路ア）: 精算 40 で作った backup、精算 45 で 217 番が別のコードで埋まった Z004 で照合した DB から restore し、217 番が空の精算 42 の Z004 で `refresh_plu_register_snapshot_from_sd` を呼ぶと `SkippedOlder` が返り、`plu_slots`・`plu_register_snapshot_at` が変わらない。続く `prepare_plu_export` は通り、217 番（`external`）を予約しない。続けて 217 番が埋まった精算 46 の Z004 で `Refreshed` になり、217 番が `external` のまま。
- AC6（経路イ）: 精算 42 の Z004（217 番が空）で照合 → backup → 商品 A の Diff が 217 番を取る → confirm → restore。商品 B は JAN が A より小さく（prepare は JAN の昇順に枠を取るので、枠の表が backup へ戻っていれば B が 217 番を取る）、restore の後に対象にする。(1) restore の直後に SD を読まずに Diff を呼ぶと通り、B の行が 218 番で、217 番が A の JAN の `active` のまま。(2) 別の run で、restore の後に 217 番が空の精算 43 の Z004 で `Refreshed` にしてから Diff を呼んでも同じ（file に `000217` と B の JAN の組が無い）。
- AC7（key の無い backup）: 一度も照合していない DB の backup を作り、精算 42 の Z004 で照合して商品 A の Diff（217 番）を取ってから restore すると、復元した DB の PLU の記録が復元の前の DB の 1 組で、同じ精算 42 の Z004 で `refresh_plu_register_snapshot_from_sd` が照合せず（`Unchanged`）、217 番が A の JAN の枠のまま。
- AC8（S1・S4、新しい PC。DR-5）: 一度も照合していない DB（精算回数の key が無い）へ、key が `42`・217 番が空きの backup を restore する。(1) 217 番が空の精算 43 の Z004 で `refresh_plu_register_snapshot_from_sd` が `Unchanged` を返し、`plu_slots` が変わらず、照合日時が無いまま、key が `43`、待つ印が消え、`prepare_plu_export` が `register_snapshot_required` で拒まれる。同じ 43 をもう一度読んでも何も変わらない。続けて 217 番が別のコードで埋まった精算 44 の Z004 で `Refreshed` になり、217 番が `external`、`prepare_plu_export` が通って 217 番を予約しない。(2) 別の run で、最初に backup と同じ精算 42 を読むと、照合せず、key が `42` のまま、待つ印が消え、次の 43 で `Refreshed`。(3) 別の run で、最初に精算 41 を読むと `SkippedOlder` で、待つ印が残る。(4) backup に key が無い場合は、最初の 43 で key が `43` になり、照合しない。(5) restore をしていない DB（待つ印が無く、key も無い）は、最初の Z004 で今までどおり `Refreshed`。(6) 別の run で、先に key が `40`・217 番が空きの backup を restore し、SD を読まずに key が `42` の backup を restore すると、key が `42`、照合日時が無く、待つ印がある。続きは (1) と同じ（精算 43 は覚えるだけで、精算 44 で初めて `Refreshed` になり、217 番を予約しない）。
- AC9（confirm、変えない規則の確かめ）: restore の前に保存した書出し（backup の後の prepare の結果）を restore の後に `confirm_plu_export_saved` へ渡す。(1) 行の商品が復元した DB に在り、JAN が枠と合うとき: 枠の状態の検査で拒まれず、行の照合（33 §16.5）で決まる。未反映から外す・`remaining_products` に返すのは、保存の時の商品のうち restore の後も対象（`plu_target=1`・未廃番）のものだけ（復元した DB の商品から求めた行が同じなら外れ、違えば残る）。restore で対象でなくなった商品（backup の時点で対象でなかった商品）は変えず、数えず、返さない。(2) 複数の行のうち 1 行の商品が復元した DB に無い（backup の後に作った商品）とき、または 1 行の商品の JAN が backup の時点へ戻って枠と合わないとき: 今の規則どおり全体が拒まれ（`NotFound`・`ValidationFailed`）、ほかの行の商品も未反映のまま、枠の状態も変わらない（店は今の「破棄して再書出し」で進める。67 の restored pending）。
- AC10（S1・S2、DR-6）: backup に、対象で反映済み・対象で未反映・対象でない反映済み・廃番（対象でない）の商品があるとき、`restore_backup` の後の接続で、対象の 2 つが `plu_dirty=1`、対象でない 2 つは backup の値のまま、どの商品も `plu_exported_at`・`updated_at`・売価が backup のまま。引き継がない側（復元の前の DB に key が無い）でも同じ。対象の商品が 0 件の backup でも `restore_backup` が成功する。
- AC11（DR-6 の通し）: 精算 42 の Z004 で照合 → 商品 A の Diff と confirm（未反映 0 件）→ backup → A の売価を変える → Diff と confirm（未反映 0 件）→ restore → SD を読まずに、`list_plu_dirty` に A が出て、Diff の A の行が backup の時点の売価で、restore の前と同じ memory No.。
- AC12（S2）: BIZ-04 の照合の既存の test（33 §16.3 の手順 2 の等しい・小さい・読めない・無い）が期待値を変えずに通る。restore の既存の test（`test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no`）は Test Plan の「既存の test の直し」のとおりに直して通る。`rg -n '"plu_register_snapshot_(at|settlement_no|wait_next_close)"' src-tauri/src --glob '!**/schema_v*.rs'` の hit のうち `#[cfg(test)]` の module の外のものが `src-tauri/src/db/plu_slot_repo.rs` の定数だけ（hit ごとに実読で確かめる。過去の migration の literal は検査の外）。`replace_all_slots` は、2 つの枠の間で JAN が入れ替わる行の組を UNIQUE 違反なしに書き、TX を rollback すると元の行に戻る。
- AC13（mutation）: 次を実装に注入すると、名指した AC の test が red（`cd src-tauri && cargo test --lib -- <test 名>` が exit 101）で、戻すと exit 0。

  | 注入 | 中身 | red になる test |
  |---|---|---|
  | M1 | 引き継ぎの書込みを全部外す | AC1・AC5・AC6・AC7 |
  | M2 | 枠の表だけ引き継がない（精算回数と照合日時は引き継ぐ。経路イの前の計画の形に当たる） | AC1・AC6 |
  | M3 | 比べずに常に復元の前の DB のものを書く | AC2 |
  | M4 | 読めない文字列を捨てる・SQL の error で復元を止める | AC3 |
  | M5 | 復元した DB への書込みの error を握りつぶす（引き継ぎ・待つ印・未反映に戻す書込み） | AC4 |
  | M6 | `replace_all_slots` で先に全行を空きにしない | AC1 と `replace_all_slots` の test |
  | M7 | 未反映に戻す書込みを外す | AC10・AC11 |
  | M8 | `plu_target=1` の条件を外す | AC10 |
  | M9 | `plu_slots` の番号が全件かの確かめを外す | AC3（217 番が空きになる） |
  | M10 | 引き継がない分岐で照合日時を消さない | AC2 |
  | M11 | 引き継ぐ分岐で照合日時を書かない（backup の値のままにする） | AC1 |
  | M12 | 復元の前の DB に key が無い行で待つ印を置かない | AC2・AC8 の (1) |
  | M13 | 待つ印があっても今の比べで照合する | AC8 の (1)(4) |
  | M14 | 等しいときに待つ印を消さない・基準を取った後も待つ印を消さない | AC8 の (1)(2)（後の締めで `Refreshed` にならない） |
  | M15 | 小さい精算回数の SD で待つ印を消す・key を下げる | AC8 の (3) |
  | M16 | 待つ印が無い DB でも最初の読取りを覚えるだけにする | AC8 の (5) |
  | M17 | 引き継ぐ分岐で待つ印を書かない | AC1 |
  | M18 | 引き継ぐ分岐で、復元の前の DB に無い照合日時・待つ印を消さない（backup の値を残す） | AC1 |
  | M19 | 引き継ぐ分岐でも照合日時を一律に消す（前の計画の順） | AC1・AC6 の (1) |
  | M20 | 引き継がない行で、復元の前の DB の待つ印を書かない（backup のままにする） | AC2・AC3・AC8 の (6) |
  | M21 | 復元した DB の key の読みの error を key が無いものとして扱う | `test_restore_backup_req907_carry_write_failure_recovers` の BLOB の例（Test Plan） |

- AC14（S3、置き換えの検査）: 33 §16.8 と 71 の MNT-01-D13 の今の文に「restore の前の最後の照合より小さい精算回数の SD は、restore の後に照合しうる」の形の受け入れの文が無く（`rg -n '最後の照合より小さい' docs/function-design/33-biz-plu-export-service.md docs/function-design/71-mnt-backup.md` が、引き継ぎを書いた文と D-176 を引く文の外で 0 件）、今の仕様の文に先送りの文が残っておらず（`rg -n '#315[^。]*塞ぐ' docs --glob '!docs/plans/**' --glob '!docs/decision-log.md'` が 0 件。D-168 の本文は決定の履歴なので検査の外で、消さない）、D-160 と D-168 に `Superseded in part by: D-176` の行がある。
- AC15（gate）: `docs/DEV_WORKFLOW.md` Verification Gates の Rust・traceability・docs の command が通り、`bash scripts/doc-consistency-check.sh` が ERROR 0。bindings の diff が無い。

## Design Readiness

- 引用する設計正本（節まで）: 71 §71.7（ステップ 2〜3・6a・7・8、MNT-01-D1・D4・D5・D13）と §71.10・§71.13、33 §16.3（手順 2〜4、照合の表、gate、照合済みの記録の段落）・§16.4（手順 2・4〜6）・§16.5・§16.6・§16.6.1・§16.7・§16.8・§16.9、20 §2.3 の `db::plu_slot_repo`（IO-01-D4）と `find_plu_dirty_products`、`docs/architecture/io-task-specs.md` の plu_slot_repository、`docs/db-design/master-tables.md` の `plu_dirty`、`docs/db-design/plu-tables.md` の §25（列・CHECK・事前投入・partial UNIQUE・状態遷移）と `app_settings` の key の表、22 §24（migration が枠を保ち、照合日時を消し、精算回数の key を作らない）、D-117 の (1) と Revisit、D-160 (4)(7)、D-168 の (3) と Guarantee range、55 UI-07-D15 (8)、45 §45.6a 手順 2a、67 §67.9 の snapshot required・snapshot required after restore と restored pending、§67.11 の未照合・UI-08-D11。#307 の branch の版（`c9a94089`。Final の closure round 2 の是正 `5ca06399` と main の同期を含む）で読んだ（#307 の merge の後に S3 を当て直す）。
- 必要な設計成果物: updated in the implementation PR（S3。71 §71.7 ステップ 6a・MNT-01-D13・§71.10、33 §16.3・§16.7・§16.8・§16.9、67 の UI-08-D11 の括弧と §67.9 の説明の文、plu-tables、20 §2.3、io-task-specs、master-tables の `plu_dirty`、D-176）。UI の文と分岐は existing sufficient（画面が文を分けるのは、今と同じく照合日時の有無と `has_settlement_no` だけ）:
  - SD を読んだ画面の `SkippedOlder` の知らせ（55 UI-07-D15 (8)）は、restore の前に読んだ照合より古い SD にもそのまま当たる。
  - restore の後に照合日時がある DB では、未照合の知らせは出ず、今の最終照合日時の 1 行が restore の前と同じ日時で出る。
  - restore の後に照合日時が無く精算回数の key がある DB では、今の snapshot required after restore が出る: 「バックアップから戻した（またはアプリを新しい版にした）ので、今は書き出せません。売上データ取込みでレジの SD を読んでください。読んでも書き出せないときは、次の締め（精算）の後にもう一度読んでください。」（67 §67.9。#307 の TD-976 の文）。新しい PC に戻した後は、この案内どおりにまず今の SD を読むと精算回数だけが覚えられ（S4）、書出しは止まったままなので、文の後半の「次の締めの後にもう一度」がそのまま次の手になる。
  - restore の後に照合日時も精算回数の key も無い DB（key の無い backup を新しい PC に戻した）では、今の snapshot required（「レジの登録状況がまだ読まれていません。売上データ取込みでレジの SD を一度読んでください。」）が出て、読むと key が入り、上の snapshot required after restore に替わる。
- L3: 置かない。UI の文と分岐を変えず、確かめるものは restore と合成の SD の状態で、作るのに故障注入の手順が要る（L3 Eligibility の (3) を満たさない）ので自動 test に置く。DR-6 で変わるのは未反映の件数（今の一覧と通知に出る数）で、文と分岐は今のまま。
- plan にしかない durable な判断の昇格先: 置き場と形の比べ、引き継ぎの規則（1 組で置き換える・S1 の順と表・失敗は巻き戻し・読めないときと行の欠けの扱い）、新しい PC の待ち方（S4）は D-176 と MNT-01-D13・33 §16.3 へ。D-160 (7) と D-168 の (3)（restore は照合日時だけを消す）・Guarantee range の受け入れ（TD-948 で owner が直すと決め、TD-966 の DR-1 で確かめ、TD-979 で止めない形にした）は D-176 が置き換える。
- 置き場の比べ（D-147。既にある仕組みを先に使う）:

  | 候補 | 何が要るか | restore で戻らないか | 引越し（#312） | 採否 |
  |---|---|---|---|---|
  | 1 restore が復元の前の DB から読み、復元した DB へ書く（採る） | ステップ 6a に読みと書きを 1 組。新しい file・schema・migration は無い | 戻らない（`committed` の前に復元した DB に入る。失敗は今の巻き戻し） | DB の中なので、DB と一緒に運ばれる。「DB の外の物」の一覧は増えない | 採る |
  | 2 app data の file（`offsite-backup.json` と同じ置き場の新しい file） | 照合と書出しのたびに DB の TX の外で file を書く（DB と file の 2 か所の書込みで、片方だけ成功する形が増える）。無い・壊れた・書けないの扱い、§71.11.5a のような作り直しの道 | 戻らない | #312 の「DB の外の物」に入り、引越しで写し忘れると値が無い | 採らない（候補 1 で足り、壊れ方が増える） |
  | 3 backup の manifest・backup の file の metadata | backup は SQLite の写しで、backup ごとの manifest は無い（`{db_path}.restore_manifest` は復元の途中だけの file）。値は backup の時点のもので、後の照合と書出しを持たない | — | — | 採らない（失われる値が backup の後に生まれる） |
  | 4 `offsite-backup.json`・PC の外の媒体の目印 | 写すのは媒体を差している時だけ。§71.11 の状態の file の形（`format`）を変える | 戻らない | 媒体で運べる（PC を失っても残る） | 採らない（DR-4） |

- 引き継ぐ形の比べ（経路イ。出発点は PR #307 の Final の修正案「restore の直前にアプリが予約・使用していた枠と JAN の対応を守る」）:

  | 形 | 何が要るか | 採否 |
  |---|---|---|
  | a `plu_slots` の全行・精算回数・照合日時・待つ印を 1 組で置き換える（採る） | 規則は S1 の表 1 つ。行を混ぜないので、2 つの DB の行の組合せの場合分けが無い。精算回数の引き継ぎ（経路ア）と同じ仕組みになる。復元の前の DB の空き・外部の観測（backup より新しい）も一緒に残る。PLU の記録が restore の直前と同じになるので、書出しを止める理由が無い | 採る |
  | b 復元の前の DB の `reserved` / `active` の行だけを、復元した DB の同じ memory No. へ上書きする | 同じ JAN を backup が別の枠で `reserved` / `active` に持つと partial UNIQUE に当たるので、当たった相手の行をどうするかの規則が要る（相手の行も復元の前の DB のものにすると、その行の JAN でまた当たりうる。解き切ると a に近づく）。精算回数は別の規則（`max`）のまま 2 本立て。空き・外部の観測は backup の時点へ戻るので、書出しは次の照合まで止める要がある | 採らない（場合分けが増え、確かめにくい） |
  | c 守る枠の一覧を新しい表か key に持ち、prepare の空き探しと照合が読む | 新しい schema と migration（#311 と重なる）、prepare と照合の両方の規則の変更、一覧を解く規則 | 採らない（今の `reserved` / `active` と 33 §16.3 の表が同じ役をする） |

- 新しい PC の待ち方の比べ（DR-5。owner の決定 TD-982 は「次の締めの後の SD を読むまで止める」。restore の時点で、アプリはレジの今の精算回数を知らない。知れるのは、戻した後に最初に読んだ SD から）:

  | 形 | 塞がる範囲 | 何が要るか | 採否 |
  |---|---|---|---|
  | ア 精算回数の key を backup の値 + 1 にする（新しい値・状態を足さない） | backup がレジの今の締めの 1 つ前のときだけ合う。backup が 2 つ以上前（持ち帰っていた媒体の控え）だと、今の SD の精算回数が key より大きくて照合が通り、穴が残る。backup が今の締めと同じなら、止まりが 1 日余計に延びる。backup に key が無ければ使えない | restore の 1 行 | 採らない（backup の古さに依る） |
  | イ 待つ印を置き、最初に読んだ SD の精算回数を今ある key に覚える（採る） | backup の古さに依らない。覚えた後は、今ある比べ（等しい・小さいは照合しない）が止める | `app_settings` の行 1 つ（schema・migration は無い）と、手順 2 の分岐 1 つ（S4） | 採る |
  | ウ 印を持たず、一度も照合していない DB の最初の読取りを全部「覚えるだけ」にする | 新しい PC は塞がる | 新しく入れた店の最初の日の書出しが 1 日止まり、今の知らせ「一度読んでください」と食い違う。#307 の規則を restore の外まで変える | 採らない |
  | エ 画面の案内だけにする（読むのを次の締めまで待ってもらう） | 店の人が先に読むと通る | 文の変更と L3 | 採らない（止めるのが店の人の注意になる。D-127） |

- 未反映に戻す位置の比べ（DR-6）:

  | 位置 | 何が要るか | 採否 |
  |---|---|---|
  | ステップ 6a（照合日時の削除の後・`committed` の前。採る） | repository の関数 1 つと呼出し 1 行。restore という出来事に 1 回だけ結び付き、失敗は今の巻き戻しに載る。接続を公開する前に済むので、未反映の一覧と通知が restore の直後から合う | 採る |
  | 照合の前の読み込み（`refresh_plu_register_snapshot_from_sd` で照合日時が無いとき） | 照合日時が無いのは restore の後だけでなく、一度も照合していない DB と migration の後（22 §24）にもあり、引き継いだ restore の後には照合日時がある。照合しない SD（等しい・小さい精算回数）では走らず、それまで一覧が反映済みのまま | 採らない |
  | `committed` の後（`cleanup_committed`・起動時の補完） | 失敗しても接続を返すので、反映済みのままの DB を公開しうる（MNT-01-D13 の Rejected alternatives と同じ理由） | 採らない |

- 前提・制約と延期した design gap:
  - 同じ PC では、復元の前の DB の精算回数は backup 以上になる（backup はその DB の過去の写しで、key は大きいときだけ更新される〈33 §16.3 手順 2〉。引き継ぎが入った後は restore でも下がらない）。backup の方が大きいのは、別の系列の DB（作り直した DB・開発者が key を直した後）か、新しい PC に戻した後に SD を読まずにより新しい backup で戻し直したときで、そのときは backup のまま（待つ印は S1 の表）。
  - 引き継いだ restore の後に書出しを止めない理由: 書出しの gate（33 §16.3）が守るのは「読む前に空きを仮定しない」で、restore が照合日時を消してきたのは、復元した枠の表が backup の時点の古い観測だから（D-160 (7) の Why）。1 組を引き継ぐと枠の表・精算回数・照合日時が restore の直前と同じで、restore の前に書き出せていた状態と PLU の記録が変わらない。restore の前に照合日時が無かった DB は、無いまま引き継ぐので止まったまま。
  - 新しい PC の待ち（S4）が塞ぐ理由: 前の PC がレジへ入れた枠は、入れた後の最初の締めの Z004 に写る。新しい PC に戻した後に最初に読んだ SD の締めは、戻すより前のもの（前の PC の書込みの前かもしれない）なので照合に使わず、その精算回数だけを覚える。それより後の締めは戻した後のものなので、前の PC の書込みが全部写っている。待つ印を新しく付けるのは、復元の前の DB に精算回数の key が無い行だけで（TD-982 の対象）、ほかの引き継がない行（SQL の error・行の欠け・backup の方が新しい）は、すでにある待つ印を残す（戻し直しで待ちを外さない。枠と精算回数は DR-2 と D-176 の Guarantee range の (a)(e) のまま）。
  - 引き継いだ枠を解く新しい規則を作らない。`reserved` の枠は、次の照合でレジが同じコードなら `active`、別のコードなら `external`（`reservation_dropped`）、空なら `reserved` のまま。`active` の枠は、同じコードなら維持、空なら維持して未反映、別のコードなら対象の商品が無ければ `external`（`slot_released_on_register`）、対象の商品があれば枠を保って未反映にし（conflict）、次の差分がその枠へアプリの商品を書き直す（レジ側の別のコードに重ねる経路。lane の前からあり、D-168 の Guarantee range が持つ。この lane は広げない）。レジに入れなかった書出しの枠はアプリが空きに戻さない（D-117 (1)。その JAN の商品があれば次の書出しが同じ枠を使う）。
  - 商品の側は引き継がない（restore の目的は商品・在庫・売上を backup の時点へ戻すこと）。対象の商品は restore の直後に全部未反映になり（DR-6）、次の Diff が JAN ごとに同じ枠（引き継いだ枠の sticky。枠が無ければ今の規則で取る）へ復元した DB の内容で書き直す。Diff の候補は未反映の対象の商品を持つ JAN（33 §16.4 手順 2）なので、restore の直後の Diff は Full と同じ行になり、JAN の不備の商品も Full と同じく要修正に出る（restore の前に保存した書出しを先に confirm すれば、一致した行の商品は外れる。AC9）。引き継いだ枠の JAN の商品が復元した DB に無い・対象でないときは、枠は「対象の商品を持たない JAN の枠」（33 §16.6）として残る（D-176 の Guarantee range の (d)）。
  - 全部が未反映になった理由を名指す文は足さない（UI の文を変えない）。未反映の件数は restore の成功の直後から増えて見える（照合で増えるのではない）。
  - DR-2（owner の決定は精算回数の key について）を、後から足した `plu_slots`・照合日時・待つ印の読みにも同じ向きで当てた（計画の判断）: key が読めない文字列なら 1 組を復元の前の DB のもので残し（止まっていた状態を解かない）、どれかを読むときに SQL の error が出れば、読めた待つ印の外は引き継がず復元を続ける。`plu_slots` の行の欠けも SQL の error と同じ扱いにする（計画の review round 1 の裁定 1。置き換えは先に全行を空きにするので、欠けた番号の backup の枠が空きになる）。待つ印の外で、一部だけを引き継ぐ形は作らない。
  - 境界（足した規則ごと）: 番号の範囲は 217 と 5000 の両端を含む 4,784 行で、0 行・1 行の欠けはどちらも引き継がない。精算回数は `i64` の整数として比べ、等しいは S1 では引き継ぐ側・S4 では待つ印を消して照合しない側、`0` は整数、空文字と `i64` を超える値は読めない文字列。照合日時は文字列をそのまま写し、整形し直さない（復元の前の DB に無ければ、引き継ぐ行でも backup の値を消して無いままにする）。待つ印は行があるかだけを見て、値（空文字を含む）を読まない。対象の商品が 0 件でも成功する。順は S1 の手順 1〜3 で、復元の前の DB の読みは `drop(current_conn)` の前（失敗は引き継がないだけ）、復元した DB の読み書きは全部 `committed` の前（失敗は巻き戻し）。S4 の key の書込みと待つ印の削除は 1 つの TX で、失敗すれば待つ印が残る（止まる側）。
  - 同じ PC の restore の経路ア・イは引き継ぎで塞ぐ。新しい PC への restore（71 §71.13 の本番の復元）は復元の前の DB が空なので引き継ぐものが無く（DR-4）、経路イは待ちで塞ぐ（DR-5）。
- 絶対保証（cannot happen / always happens）の例外と抜け道: 「同じ PC の restore の後、restore の前の最後の照合より小さい SD では照合しない」「restore の前の DB でアプリ管理だった枠を、restore の後に別の JAN に割り当てない」の抜け道は、(i) 復元の前の DB を読むときに SQL の error が出たとき・`plu_slots` の行が欠けていたとき（DR-2。そのとき D-168 の範囲の穴が残る）、(ii) 新しい PC への restore（DR-4。経路イは DR-5 の待ちで塞ぎ、残るのは最初に古い SD を読んだとき）、(iii) backup の方が精算回数が大きいとき（別の系列の DB。新しい PC でより新しい backup へ戻し直したときもこの行に当たるが、同じ系列の新しい方の記録になり、待つ印は残る）。開発者が key を消した後と、v16 より前の版から更新して最初の照合の前の DB は、新しい PC と同じ行に当たって待つ印が付く（引き継ぎは無い。D-176 の Guarantee range の (e)(f)）。D-176 の Guarantee range に書く。「restore の直後、PLU の対象の商品は全部未反映」には抜け道を作らない（S1 の表のどの行でも行い、書けなければ復元を失敗にする）。
- 決定（owner、repo 外の回答台帳 TD-966、2026-11-30。DR-1・DR-2・DR-4 は推奨どおり。DR-3 は下の TD-979 で改めた）:
  - DR-1: D-160 (7) の Guarantee range「restore の直後に古い SD を止めるのは backup の時点の精算回数だけ」と D-168 の Guarantee range の受け入れを D-176 で置き換える（置き場の候補 1 で塞ぐ。TD-948 の決定の確かめ）。
  - DR-2: 復元の前の DB の key が整数として読めなければ、その文字列をそのまま引き継いで照合を今の規則（key が読めなければ照合しない）で止める（restore の前から止まっていた状態を restore で解かない）。読むときに SQL の error が出れば、backup の値のまま復元を終えて記録だけ残す（今の DB が壊れているときの直し方が restore なので、PLU の値のために復元を止めない。D-127）。
  - DR-4: 新しい PC への restore で古い PC の最後の照合が失われ、backup の時点より新しく最後の照合より古い SD で照合しうることを受け入れ、D-176 の Guarantee range に書く（照合は毎日の締めでレジに差している今の SD を読むので、古い SD の中身を読まなければ起きない）。§71.13 の手順と PC の外の控えは変えない。
- 決定（Coordinator、repo 外の回答台帳 TD-971 の owner の決定の範囲、2026-11-30）: 経路イをこの lane で塞ぐ。
- 決定（owner、repo 外の回答台帳 TD-976、2026-11-30）:
  - DR-6: restore の後は、PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す。restore で商品の値段・名称・未反映の印が backup の時点へ戻り、レジの中身とずれたまま反映済みに見える（backup の後に値段を直してレジへ入れて確認 → restore → アプリは前の値段で反映済み、レジは後の値段で、次の差分にも出ない）のを、黙って残さない。全部を未反映に戻すと、次の差分でレジがアプリの値にそろう。
- 決定（owner、repo 外の回答台帳 TD-979。計画の review round 1 の Claude 側の P2 を受けた）:
  - DR-3: 引き継ぐ restore では、照合日時も復元の前の DB の値（無ければ無いまま）で `plu_slots`・精算回数と 1 組として残し、復元の前の DB に照合日時があれば、同じ PC の restore の後も PLU の書出しを止めずに続けられるようにする。引き継がない restore（新しい PC、backup の方が新しい、SQL の error、行の欠け）は、今までどおり照合日時を消して次の照合まで止める。前の DR-3（TD-966。引き継いでも照合日時を消し、次の締めの後の SD を読むまで止まることを受け入れる）はこの決定で置き換えた。restore の前に最後に読んだ SD と同じ精算回数の SD を照合しないこと（33 §16.3 手順 2）は変わらない。
- 決定（owner、repo 外の回答台帳 TD-982、2026-11-30。計画の closure round 2 の Claude 側の P2 を受けた）:
  - DR-5: 新しい PC（restore の前の DB に精算回数の key が無い）に戻した後は、次の締めの後の SD を読むまで書出しを止める。#307 の restore の後の知らせ（TD-976）は「まず今の SD を読む」を案内するので、新しい PC ではその案内どおりに読むと照合が通り、経路イの条件（前の PC がレジの最後の締めの後に PLU をレジへ入れていて、PC の外の控えがその前のもの）に入る。前の DR-5（TD-975。この場面を受け入れて code を足さない）はこの決定で置き換えた。形は上の比べのイ（待つ印と S4）で、画面の文と分岐は変えない。
- 計画の review round 1（head `12d9d7f8`）の裁定は PR #315 の issuecomment-7280160358。裁定 7（読めない key を引き継いだ DB の案内）は受けず、非目的と D-176 の Guarantee range の (g) に書いた。
- 判定: ready（DR-1・DR-2・DR-4 は TD-966、DR-6 は TD-976、DR-3 は TD-979、DR-5 は TD-982 で決まった）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D13（restore の後の PLU の記録の 1 組・待つ印・未反映の印） | 71 §71.7 ステップ 6a、MNT-01-D13 | S1・S3 | `test_restore_backup_req907_carries_plu_record_set_from_current_db`・`test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried`・`test_restore_backup_req907_unreadable_or_incomplete_current_state_follows_dr2`・`test_restore_backup_req907_carry_write_failure_recovers`・`test_restore_backup_req907_marks_all_plu_target_products_dirty` | 非対象（L3 Eligibility の (3): 合成の SD と restore の状態が要る） |
| MNT-01-D1・D4・D5（巻き戻し・失敗の分類・manifest の中断の契約） | 71 §71.7 ステップ 3.5〜8、MNT-01-D5 | S1（ステップ 6a の失敗を今の `install_result` の巻き戻しに載せるだけ。変えない） | `test_restore_backup_req907_carry_write_failure_recovers`、既存の restore の test | 非対象 |
| D-160 (7)・D-168 (3)（restore は照合日時だけを消す）と Guarantee range（受け入れた穴、同じ日の backup の後の止まり、#315 への先送り） | decision-log の D-160・D-168 | S3（D-176 で置き換え。本文は消さず `Superseded in part by` で引く） | `test_restore_backup_req907_carries_plu_record_set_from_current_db`・`test_restore_then_stale_sd_req907_does_not_free_register_slot`・`test_restore_then_export_req907_keeps_slot_written_before_restore`・`test_restore_keyless_backup_then_same_sd_req907_keeps_current_record_without_reconcile` | 非対象 |
| BIZ-04-D3 / SPEC-PLS-D2（占有の照合の規則と gate） | 33 §16.3 手順 1〜4・照合の表・gate、plu-tables の key の表 | S4（待つ印があるときの手順 2 の 1 分岐。印が無いときの比べ・Z004 の選び方・照合の表・gate は変えない）、S2（読み方と key 名の移動）、S3（手順 2 と gate の段落の文の当て直し） | `test_refresh_plu_register_snapshot_from_sd_req907_wait_flag_records_first_sd_without_reconcile`・`test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd`・`test_parse_settlement_no_req907_ascii_digits_only`、既存の `refresh_plu_register_snapshot_from_sd` の test | 非対象 |
| CMD-12・45 §45.6a 手順 2a（scan の後の照合の呼出しと戻り値の扱い） | 45 §45.6a | 変えない（S4 は今の `Unchanged`・`SkippedOlder` を返し、型・wire・bindings を変えない） | `test_refresh_plu_register_snapshot_from_sd_req907_wait_flag_records_first_sd_without_reconcile`（戻り値） | 非対象 |
| BIZ-04-D4 / SPEC-PLS-D3（prepare の Diff の候補と割当て: sticky → 同じコードの `external` → 最小の空き） | 33 §16.4 手順 2・4〜6 | 変えない（引き継いだ `reserved` / `active` が今の規則で別の JAN に渡らない。restore の直後の Diff は対象の全部が候補になる） | `test_restore_then_export_req907_keeps_slot_written_before_restore`・`test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | 非対象 |
| 33 §16.6.1 `list_plu_dirty`・20 §2.3 `find_plu_dirty_products`（未反映の一覧。UI-00 の `PluNotificationBar` と UI-08 の Diff の件数の出どころ） | 33 §16.6.1、20 §2.3 | 変えない（restore の直後に対象の全部が出る） | `test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | 非対象（UI の文と分岐を変えない） |
| `products.plu_dirty` の ON・OFF の契機（D-027。30 §4.4 の BIZ-01 の契機は変えない） | master-tables の `plu_dirty`、20 §2.3 | S1・S2・S3（ON の契機に restore を足す） | `test_restore_backup_req907_marks_all_plu_target_products_dirty` | 非対象 |
| BIZ-04-D5 / SPEC-PLS-D4（confirm の集合・枠・JAN の検査と行の照合） | 33 §16.5 | 変えない（restore の前に保存した書出しの confirm が、引き継いだ枠で枠の検査を通り、商品が在って JAN が合えば行の照合で決まる。外す・返すのは今も対象の商品だけ。商品が無い・JAN が合わなければ今の規則で全体を拒む） | `test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash`・`test_restore_then_confirm_of_pre_restore_export_req907_rejects_whole_file_when_product_missing_or_jan_differs` | 非対象（UI の文と分岐を変えない） |
| BIZ-04-D6・33 §16.9（アプリは枠を消さず、アプリ管理の枠を別の JAN に使い回さない。D-117 (1)） | 33 §16.6・§16.9 | S1・S3（restore でも戻さない、を §16.9 に 1 文） | `test_restore_then_export_req907_keeps_slot_written_before_restore` | 非対象 |
| IO-01-D4 / SPEC-PLS-D1（`db::plu_slot_repo` と `plu_slots` の列・CHECK・partial UNIQUE・状態遷移） | 20 §2.3、plu-tables §25、io-task-specs、33 §16.7 | S2（`replace_all_slots`、読み方と key 名。列・状態の値・遷移は変えない）、S3 | `test_replace_all_slots_req907_swaps_jan_between_slots_and_rolls_back`・`test_parse_settlement_no_req907_ascii_digits_only` | 非対象 |
| 33 §16.8 の「DB の restore の後」 | 33 §16.8 | S3（段落ごと書き直す） | `test_restore_then_stale_sd_req907_does_not_free_register_slot`・`test_restore_then_export_req907_keeps_slot_written_before_restore`・`test_restore_keyless_backup_then_same_sd_req907_keeps_current_record_without_reconcile`・`test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd` | 非対象 |
| D-160 (4)・UI-07-D15 (8)・45 §45.6a 手順 2a（古い SD の知らせ） | 55 UI-07-D15 (8)、45 §45.6a | 変えない（今の `SkippedOlder` の知らせが restore の後にも出る） | `test_restore_then_stale_sd_req907_does_not_free_register_slot`（`SkippedOlder` が返ること） | 非対象 |
| UI-08-D11・67 §67.9 の snapshot required と snapshot required after restore（止まった理由と直し方） | 67 §67.9・§67.11 | UI の文と code は変えない（restore の後に照合日時が無い DB で、精算回数の key の有無に合う今の知らせが出る。照合日時がある DB では出ない）。S3（UI-08-D11 の括弧と §67.9 の説明の文の当て直し） | `test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried`（照合日時が無く `has_settlement_no` が true）・`test_restore_backup_req907_carries_plu_record_set_from_current_db`（`snapshot_at` がある場合と無い場合）・`test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd`（最初の SD の後も照合日時が無く `has_settlement_no` が true） | 非対象（UI の文と分岐を変えない） |
| 22 §24（migration が枠を保ち、照合日時を消し、精算回数の key を作らない） | 22 §24 | 変えない（この lane は migration を足さず、過去の migration の literal も変えない。更新の直後・最初の照合の前の DB からは引き継がない） | `test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried`（key が無く `reserved` の行がある形） | 非対象 |
| 71 §71.13 の本番の復元 | 71 §71.13 | 手順は変えない（DR-4。戻した後の書出しは DR-5 の待ちで止まり、今の知らせが出る。D-176 の Guarantee range に書く） | `test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd` | 非対象 |
| §71.11 PC の外の控え（`offsite-backup.json`） | 71 §71.11 | 変えない（置き場の候補 2・4 を採らない） | — | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-01-D13 引き継ぎ（success） | restore で PLU の記録が backup の時点へ戻る。1 組の一部だけが引き継がれる。行ごとの上書きが partial UNIQUE で落ちる。照合日時が無かった DB で backup の照合日時が残る。backup の待つ印が残る | integration（`src-tauri/src/mnt/restore.rs` の test module。実 file の SQLite） | `test_restore_backup_req907_carries_plu_record_set_from_current_db` | M1、M2、M6、M11、M17、M18、M19、商品の売価・`plu_exported_at` まで引き継ぐ、照合日時を整形し直す |
| MNT-01-D13 引き継がない側と境（edge） | backup の方が新しいのに PLU の記録を置き換える、一度も照合していない DB（新しい PC）の空の表で backup の枠を消す、引き継がないのに照合日時が残って書出しが通る、新しい PC で待つ印が付かない、等しいときに引き継がない、精算回数を文字列のまま比べる | integration | `test_restore_backup_req907_keeps_backup_record_and_stops_export_when_not_carried` | M3、M10、M12、M20、等しいときを backup のままにする、`42` と `042` を違う値として扱う、key が無いときに key を消す・空にする |
| MNT-01-D13 読めない・行の欠け（negative、DR-2） | 読めない値で照合の止まりが解ける、読めない DB で restore が止まる、欠けた番号の backup の枠が空きになる | integration（SQL の error は、復元の前の DB の `plu_slots` を別の名前にして作り、復元の前の DB だけに待つ印〈`plu_register_snapshot_wait_next_close`〉を置いて、復元した DB にも待つ印があることを確かめる〈計画の固定の後の確かめ 1235 の P2〉。行の欠けは、復元の前の DB の 217 番の行を消す場合と全行を消す場合。production に hook を足さない） | `test_restore_backup_req907_unreadable_or_incomplete_current_state_follows_dr2` | M4、M9、M20、待つ印の外で 1 組の一部だけを引き継ぐ |
| MNT-01-D13・D5 書込みの失敗（failure → rollback） | 復元した DB への書込みに失敗したのに接続を公開する | integration（backup の中の trigger で、精算回数の key の書込み、照合日時の key の書込みと `DELETE`、待つ印の key の書込みと `DELETE`、`plu_slots` の `UPDATE`、`products` の `plu_dirty` の `UPDATE` を 1 つずつ拒む。引き継ぐ行と引き継がない行の両方） | `test_restore_backup_req907_carry_write_failure_recovers` | M5、M21、巻き戻しの後に restore の遺物が残る |
| 33 §16.3 手順 2 × restore（経路ア、restore → stale SD → refetch） | restore の後の古い SD で照合し、レジで使われている枠を空きとして予約する | integration（restore と BIZ-04 を同じ test で。合成の Z004。`src-tauri/src/biz/plu_export_service.rs` の test module） | `test_restore_then_stale_sd_req907_does_not_free_register_slot` | M1、または `refresh_plu_register_snapshot_from_sd` の比べを等しい・小さいでも照合する形にする |
| 33 §16.3 の gate・§16.4 手順 4〜5・§16.9 × restore（経路イ。PR #307 の Final の P1 の合成の手順。restore の直後に SD を読まない場合と、書込みの前の締めの SD を読む場合） | restore の前にレジへ書いた枠を、空きと見て別の商品に割り当てる。同じ PC の restore の後に書出しが止まる | integration（同上。精算 42 で照合 → backup → A の Diff と confirm → restore →〈SD を読まない／精算 43 の 217 番が空の Z004 で照合〉→ JAN が A より小さい B を対象にして Diff） | `test_restore_then_export_req907_keeps_slot_written_before_restore` | M1、M2（枠の表が backup へ戻り、JAN の小さい B が 217 番を取る）、M19（restore の直後の Diff が gate で拒まれる）、prepare が `reserved` / `active` の枠を空き探しに入れる |
| 33 §16.3 手順 2 × restore（key の無い backup） | 最初の照合より前の backup を戻した後、同じ精算の SD で照合して、restore の前に取った枠を空きにする | integration（同上） | `test_restore_keyless_backup_then_same_sd_req907_keeps_current_record_without_reconcile` | M1、backup に key が無いときを backup のままにする |
| 33 §16.3 手順 2 の待つ印の分岐（S4、initial → pending → success・negative） | 待つ印があるのに最初の SD で照合する、覚えた後も待つ印が残って照合が始まらない、古い SD を基準にする、待つ印の無い DB の最初の読取りで照合しない | unit（`src-tauri/src/biz/plu_export_service.rs` の test module。`app_settings` を直に置く。N が key より大きい・等しい・小さい、key が無い・読めない、使える Z004 が無い、待つ印が無い） | `test_refresh_plu_register_snapshot_from_sd_req907_wait_flag_records_first_sd_without_reconcile` | M13、M14、M15、M16、key の書込みと待つ印の削除を別々にして片方だけ残す |
| 33 §16.3 手順 2 × restore（新しい PC の経路イ、restore → 今の SD → 次の締めの SD） | 新しい PC に戻した後、今の SD で照合が通り、前の PC がレジへ入れた枠を空きと見る。次の締めの SD を読んでも書出しが戻らない | integration（同上。一度も照合していない DB へ key 42 の backup を restore → 精算 43〈217 番が空〉→ 精算 44〈217 番が別のコード〉。最初に 42・41 を読む場合、backup に key が無い場合、先に key 40 の backup を戻して SD を読まずに key 42 の backup で戻し直す場合） | `test_restore_on_db_without_settlement_no_req907_waits_for_close_after_first_sd` | M12、M13、M14、M15、M20 |
| 33 §16.5 × restore（confirm、行の照合） | restore の前に保存した書出しの confirm が、行の中身を見ずに通る・枠の状態で一律に拒まれる。restore で対象でなくなった商品を外す・書き出し直す商品として返す | integration（同上。行が同じ場合、復元した DB の商品の値段が違う場合、backup の時点で対象でなかった商品を backup の後に対象にして保存した場合） | `test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash` | confirm の行の照合を外す、M1（枠が空きに戻り、枠の検査で拒まれる）、対象でない商品を `remaining_products` に返す・`updated_count` に数える |
| 33 §16.5 × restore（confirm、全体の拒否） | 復元した DB に無い商品・JAN が戻った商品を含む書出しの confirm で、ほかの行だけが未反映から外れる・枠が変わる | integration（同上。複数の行の file で、1 行が backup の後に作った商品の場合と、1 行の商品の JAN を backup の後に変えていた場合） | `test_restore_then_confirm_of_pre_restore_export_req907_rejects_whole_file_when_product_missing_or_jan_differs` | confirm が商品の無い行・JAN の合わない行を飛ばして残りを外す |
| MNT-01-D13 未反映に戻す（DR-6、success・edge） | restore の直後に対象の商品が反映済みのまま残る、対象でない商品まで未反映になる、引き継がない側（新しい PC）で戻さない、対象が 0 件で失敗する | integration（`src-tauri/src/mnt/restore.rs` の test module） | `test_restore_backup_req907_marks_all_plu_target_products_dirty` | M7、M8、引き継ぐときだけ戻す、`plu_exported_at`・`updated_at` を書き換える |
| 33 §16.4 手順 2・§16.6.1 × restore（DR-6 の通し。backup → 値段を直して反映・確認 → restore → 差分） | backup の後に直してレジへ入れた商品が、restore の後に前の値段で反映済みのまま残り、次の差分に出ない | integration（`src-tauri/src/biz/plu_export_service.rs` の test module。合成の売価。restore の後に SD を読まない） | `test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | M7（A が未反映の一覧に出ず、Diff が未反映なしで拒まれる） |
| S2 読み方の 1 か所 | BIZ-04 と restore で精算回数の読み方が食い違う | unit（`src-tauri/src/db/plu_slot_repo.rs`） | `test_parse_settlement_no_req907_ascii_digits_only` | 前の 0・符号・全角の数字・空文字・`i64` を超える値の扱いを変える |
| S2 全行の置き換え | 行ごとの上書きが partial UNIQUE で落ちる、失敗の後に一部の行だけが残る | unit（同上） | `test_replace_all_slots_req907_swaps_jan_between_slots_and_rolls_back` | M6、memory No. が無い行の error を握りつぶす |
| 既存の test の直し（MNT-01-D13） | 引き継ぐ分岐で照合日時を一律に消す前の形の期待が残る | integration（`src-tauri/src/mnt/restore.rs` の test module） | `test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no` | 前半（復元の前の DB に key が無い: 照合日時が消え、精算回数は backup のまま、書出しが拒まれる）は期待値を変えない。後半（照合日時の `DELETE` を拒む backup を、前半で戻した DB へ restore する）は直す: この restore は復元の前の DB の key が backup と等しく、引き継ぐ分岐に入る。照合日時を消すのは、復元の前の DB に照合日時が無いからで、どの restore でも消すからではない。`Recovered` で元の DB に戻る期待は残し、error の文の断片（今は「照合日時の削除に失敗」）の期待は、引き継ぎの書込みの失敗の文に合わせて直す。理由: 引き継ぐ分岐では照合日時を一律には消さない（TD-979）。設計正本 33 §16.8・71 のステップ 6a（S3 で書き直す）と合わせる |
| 既存の test の直し（BIZ-04、33 §16.3 手順 2・§16.8） | 同じ PC の同じ日の backup の restore で照合日時が消える、という前の形の fixture が残る | integration（`src-tauri/src/biz/plu_export_service.rs` の test module） | `test_refresh_plu_register_snapshot_from_sd_req907_not_carried_restore_stays_stopped_on_equal_settlement_no`（前の名は `…_same_day_restore_stays_stopped_on_equal_settlement_no`） | 期待値（照合日時が無く `has_settlement_no` が true、等しい精算回数の SD は `Unchanged` で何も変わらない、書出しが拒まれる、次の精算の SD で `Refreshed`、Diff が 218 番）は変えない。直すのは fixture と名前。理由: 同じ PC の同じ日の backup の restore は、S1 で 1 組を引き継いで照合日時が残る（TD-979）ので、この test が見る「照合日時が無く精算回数が等しい」状態にならない。restore の前に復元の前の DB の精算回数の key を backup より小さくし（S1 の表の「backup の方が大きい」行）、引き継がない restore でその状態を作る（実装の段で見つけた。計画の Test Plan は、この test が restore を通ることを数えていなかった） |
| 既存の回帰（BIZ-04） | 待つ印の無い DB の照合の規則が変わる | unit | `refresh_plu_register_snapshot_from_sd` の既存の test（どれも待つ印を置かない。期待値を変えない） | S2・S4 で既存の振舞いを変える |

状態の遷移: initial（復元の前の DB に key が無い → 待つ印）・pending（最初の SD で精算回数を覚え、待つ印が消える）・success（引き継ぐ → 書出しが続く、待ちの後の締めの SD → 照合 → 書出しが戻る）・failure（復元した DB への書込みの失敗 → 巻き戻し → 元の DB で再試行できる。S4 の書込みの失敗 → 待つ印が残り、次の読取りでやり直す）・restart（`committed` の前の中断は元の DB、後は 6a を終えた DB。MNT-01-D5 の既存の test が持つ）・refetch（restore の後の古い SD → 新しい SD、restore の後の書込みの前の締めの SD → 書出し）・invalidate（restore で対象の商品が全部未反映に戻る → 差分 → confirm で外れる）を上の表で持つ。mutation は M1〜M21 を実装に注入して red を確かめる（AC13）。復元した DB の key を読むときの SQL の error（S1 の手順 1）は、合成の backup の精算回数の key の `value` に BLOB（`X'3530'`）を入れた 1 例で、AC4 と同じ結果（`RestoreError::Recovered`・元の DB・restore の遺物なし）を確かめる（`test_restore_backup_req907_carry_write_failure_recovers` に置く。`get_setting` は値を `String` で読むので、行が無い・整数として読めない文字列のどちらとも違う error になり、production に hook は足さない。M21 は復元が成功して red）。

## Recovery

- この lane の変更は restore の手順の中の `plu_slots`・3 つの key・対象の商品の `plu_dirty` の書込みと、照合の手順 2 の 1 分岐で、schema・migration は無い。戻すときは実装の PR を revert する（revert の後の build は D-168 の形に戻る。引き継いだ行と値、未反映の印は DB に残るが、どれも今の列・状態・意味のままなので害が無い。待つ印の行がある DB は、この lane の版で次の締めの後の SD の照合〈待つ印が消え、照合日時が入る〉を済ませてから、revert の後の build で書出しを再開する。revert の後の build は待つ印を読まず、最初に読んだ SD で照合するので、済ませる前に書き出すと新しい PC の待ち〈DR-5〉が外れる）。
- 未反映に戻した印が余分でも、次の差分が復元した DB の内容をその JAN の枠へ書き直すだけで、枠の決め方は今の prepare のまま（別の JAN の枠には書かない）。外すのは今の confirm。
- 復元した DB への書込み（引き継ぎ・待つ印・未反映に戻す）が店の PC で失敗すると、restore は元の DB へ戻って `restore_failed_recovered` を返す（今の巻き戻しの経路）。店は同じ操作をやり直せる。続けて失敗するなら開発者が原因を見る（今の照合日時の削除の失敗と同じ扱い）。
- 引き継いだ精算回数が誤って大きいときは照合が止まる（`SkippedOlder` の知らせが出る。直し方は D-117 の Revisit と同じで、開発者が key を直す）。引き継いだ枠が誤ってアプリ管理のときは、その枠を別の JAN に割り当てない側に倒れ、その後は今の照合の表（33 §16.3）のとおりに動く: レジが空なら枠を保つ。レジが別のコードで、`reserved` か対象の商品の無い `active` なら `external` に外れる。レジが別のコードで、対象の商品のある `active` なら枠を保って未反映にし、次の差分がその枠へアプリの商品を書き直す（レジ側の別のコードに重ねうる。D-168 の Guarantee range の経路で、照合が外してくれるとは限らない）。この組が疑われるときは、書き出す前に開発者がその枠の行を直す。
- 引き継いだ restore の後に書出しを止めたいとき（引き継ぎの誤りが疑われるとき）は、開発者が `plu_register_snapshot_at` を消す。今の gate が次の照合まで書出しを止める。
- 待つ印が残ったまま照合が始まらないとき（読む SD がどれも key より小さい・key が読めない）は、止まる側に倒れている。SD を読んだ画面に古い SD の知らせが出るか、key が読めない形（DR-2）で、開発者が key を直す。待つ印だけを手で消すと、次の SD が key より大きければ照合が通る（新しい PC の待ちを飛ばす）ので、レジを締めた後の SD であることを確かめてから消す。

## Data Safety

- 実 POS の file・実 DB・実 SD・backup・secret を読まない・commit しない。test の DB・backup・Z004 は test の中で作る合成だけ（精算回数・枠・コード・売価・日時は合成の値。今の `snapshot_bytes`・`valid_jan_from_seed` の形）。
- 店の実際の精算回数・JAN・枠の番号・売価を repo に書かない。
- restore の test は `tempfile::tempdir()` の下だけで file を作り、作業の checkout の外の path を使わない。
