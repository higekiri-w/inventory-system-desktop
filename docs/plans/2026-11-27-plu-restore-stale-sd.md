# Plan Packet: restore の後に、レジで使われている PLU の枠に重ねて書く道を塞ぐ（古い SD の照合と、restore の前に書き出した枠）

起票: 2026-11-27。出所は PR #307（PLU の書出しの見直しの runtime、R4）の Final が合成で再現した 2 つの経路と、それを直すという owner の決定。#307 の中で直すと Amendment と fresh broad の Final 2 本が要るので、#307 の直後の別の lane にした。実装は #307 の merge と、この branch の `origin/main` への同期の後に始める（Scope）。

- 経路ア（古い SD）: Codex 1174、PR #307 の issuecomment-7220169252。直すという owner の決定は repo 外の回答台帳 TD-948。
- 経路イ（restore の前に書き出した枠）: PR #307 の Final（fresh broad、head `80aedcef`）の P1。owner の決定（repo 外の回答台帳 TD-971、2026-11-30）の要旨は、塞げるならどの lane でもよい、で、Coordinator が #307 を遅らせないためこの lane で塞ぐと決めた。#307 は Guarantee range に「#315 で塞ぐ」と書いて先へ進む。
- 商品の側のずれ（restore の後に、レジと違う値段のまま反映済みに見える）: この lane の計画の段で見つけ、owner が restore の後は PLU の対象の商品を全部未反映に戻すと決めた（repo 外の回答台帳 TD-976、2026-11-30。DR-6）。

## Workflow State

- Risk: R4
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R4

Reason:
`docs/DEV_WORKFLOW.md` Risk Tiers の R4 の「backup の復元」に当たる: restore（71 §71.7 `restore_backup`）のステップ 6a に、復元の前の DB から PLU の枠の表と精算回数を読み、復元した DB へ書く手順と、復元した DB の PLU の対象の商品を未反映に戻す手順を足し、その書込みの失敗を復元の失敗（元の DB への巻き戻し）にする。守る対象は、レジに書いたら DB を戻しても戻らない PLU の枠（D-168 の Why (1) と同じ物差し。先例は #307 の packet の Risk の (2)）。

## Goal

Goal Invariant:

restore は DB を backup の時点へ戻すが、レジは戻らない。レジの PLU の枠についてアプリが持つ記録（`plu_slots` の全行と、最後に照合した精算回数）を、restore で古い方へ戻さない。戻すと、レジで使われている枠を空きと見て別の商品に割り当てうる。経路は 2 つある。商品の側（値段・名称・未反映の印）は backup の時点へ戻すので、restore の後は PLU の対象の商品を全部未反映にし、次の差分でレジをアプリの値にそろえられるようにする（DR-6）。

- 経路ア（古い SD）: 精算 40 で backup → 45 で 217 番の占有を照合 → 40 へ restore → 217 番が空だった精算 42 の SD を読む → 42 は 40 より新しいので照合が成り立ち、217 番を予約する。SD の物（カード）の入れ替えの話でなく、SD の中身の精算の新しさの話で、古い SD の中身を新しい SD に丸ごと写しても同じく起きうる（owner の理解の確かめ、repo 外の回答台帳 TD-966）。
- 経路イ（restore の前に書き出した枠）: 精算 42 を照合してから backup → 商品 A を 217 番に書き出す → レジが 43 を締める（217 番はまだ空）→ A をレジへ入れて確認する → restore → 精算 43 の SD を読むと照合が通り、217 番が空きに見えて商品 B に割り当てる。古い SD でなく、レジに差している今の SD で起きる。backup の時点と restore の直前の精算回数はどちらも 42 なので、精算回数だけを引き継いでも塞がらない。

### 最小完了条件

- 同じ PC で backup を restore した後の DB は、`plu_slots` の全行と最後に照合した精算回数が、復元の前の DB のものになる（backup の方が精算回数が大きいとき・復元の前の DB が一度も照合していないときは backup のまま）。
- 経路ア（精算 40 で backup → 45 で 217 番の占有を照合 → 40 へ restore → 217 番が空の精算 42 の SD を読む）で、照合せず、217 番が空きとして予約されない。照合しなかったことと理由は、SD を読んだその場（売上データ取込みの読み終えた画面）に今の知らせ（55 UI-07-D15 (8)）で出る。精算 45 より新しい SD を読めば照合し、書出しが戻る。
- 経路イで、restore の後に精算 43 の SD で照合しても、217 番は商品 A の JAN の枠のままで、商品 B の行に 217 番が出ない。
- 最初の照合より前に作った backup（精算回数の key が無い）を戻した後、restore の前に最後に読んだ SD と同じ精算の SD では照合しない。
- restore の後、PLU の対象の商品が全部、未反映の一覧に出る。backup の後に値段を直してレジへ入れて確認した商品が、前の値段で反映済みのまま残らず、次の差分が復元した DB の値で同じ枠へ書き直す（DR-6）。
- 店の操作は増えない（restore の操作も SD を読む操作も今のまま。restore の後の最初の差分は全件と同じ大きさになる）。画面の文は変えない。

### 失敗定義

- restore の後に、restore の前の最後の照合より小さい精算回数の Z004 で照合が成り立つ（`plu_slots` か `plu_register_snapshot_at` が変わる）。
- restore の前の DB でアプリ管理（`reserved` / `active`）だった枠が、restore の後の書出しで別の JAN に割り当てられる（照合がレジ側に別のコードを観測して、今の規則〈33 §16.3 の表〉で外れた枠を除く）。
- 引き継ぎの書込みが失敗したのに、復元した DB の接続が公開される。
- 復元した DB の `plu_slots` に、復元の前の DB の行と backup の行が混ざる（一部の行だけが引き継がれる）。
- 引き継ぎで、復元した DB の精算回数が backup の値より小さくなる。backup の方が精算回数が大きいのに、`plu_slots` が復元の前の DB のものに置き換わる。
- 引き継ぐものの読取りの失敗で、店が restore できなくなる（DR-2）。
- restore の後に、PLU の対象の商品が反映済み（`plu_dirty=0`）のまま残る。対象でない商品が未反映になる。未反映に戻す書込みが失敗したのに、復元した DB の接続が公開される。
- restore の前と後で、`plu_slots`・PLU の 2 つの key・対象の商品の `plu_dirty` の外の DB の内容・backup・PC の外の控え（`offsite-backup.json`）・restore の manifest の契約（MNT-01-D1・D4・D5）が変わる。

### 非目的

- レジの精算回数が戻ったとき（初期化・修理）の照合の脱出（D-117 の Revisit のまま）。
- 同じ精算回数の SD で restore の後の照合が止まること（D-168 の Guarantee range の「同じ日の backup を restore した後」）の解消。この lane の引き継ぎで起きる場面が増えるが、受け入れる（DR-3）。
- PC を失って新しい PC に restore するとき（71 §71.13 の本番の復元）に、古い PC の枠の表と最後の照合を新しい PC へ運ぶこと（DR-4）と、新しい PC に戻した日の経路イを塞ぐこと（DR-5 で受け入れた。書き出す前に選ばせる確認の窓は `docs/backlog.md` のデザインの刷新の入力）。
- restore の後に対象の商品が全部未反映になった理由を名指す文を画面に足すこと（UI の文を変えない。Design Readiness の前提）。
- CV17・SR-S4000 の実機の L3（行の形を変えない。D-168 (7)）。
- #307 の Scope（照合の規則・gate・migration・Diff の群・confirm の照合・prepare の割当て）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。AC や証跡作業が Goal Invariant を前進させない場合は、Goal を置き換えず簡略化・defer・削除する。

## Scope

着手の条件: PR #307 が main に merge され、この branch を `origin/main` に単段で同期した後に実装を始める。#307 の Final の是正で 71 §71.7 ステップ 6a・33 §16.3・§16.4・§16.8・D-168・`plu_slots` の列と状態の文や code が変わっていれば、下の S1〜S3 をその版に当て直す（変わり方が塞ぐ形に触れれば計画の review をやり直す）。#307 が Guarantee range に足す経路イの「#315 で塞ぐ」の文は、S3 で置き換える（足された場所は同期の後に AC13 の `rg` で当てる）。

塞ぐ形: restore で失われるのは、復元の前の DB が持つ `plu_slots`（レジの枠の観測と、アプリが JAN に割り当てた枠）と、`app_settings` の key `plu_register_snapshot_settlement_no`（最後に照合した精算回数）。restore がこの 1 組を復元の前の DB から読み、復元の前の DB の精算回数が backup 以上なら、復元した DB の `plu_slots` の全行と key を 1 つの TX で置き換える（ステップ 6a の照合日時の削除の後）。新しい置き場・列・状態・migration を作らない（比べた候補は Design Readiness）。照合の規則（33 §16.3）・prepare の割当て（33 §16.4 手順 4〜5）・confirm（33 §16.5）は変えない: 引き継いだ精算回数より小さい SD は今の `SkippedOlder` になり、引き継いだ `reserved` / `active` の枠は今の sticky と空き探しの規則で別の JAN に渡らない。あわせて同じステップ 6a で、復元した DB の PLU の対象の商品を全部 `plu_dirty=1` にする（DR-6）。未反映の一覧・Diff・confirm の規則（33 §16.4・§16.5・§16.6.1）は変えない: 全部が今の一覧に出て、今の Diff が今の枠へ書き直し、今の confirm が外す。

- S1 restore（71 §71.7 ステップ 2〜3 と 6a、MNT-01-D13）: `src-tauri/src/mnt/restore.rs` の `restore_backup_with_ops`。
  - 読む: `drop(current_conn)` の前に、今の接続で key `plu_register_snapshot_settlement_no` と `plu_slots` の全行（今ある `plu_slot_repo::list_slots`）を読む。退避した file を後から開いて読まない（checkpoint が終わらないまま退避すると最後の更新は WAL にあり、退避の名前の WAL を SQLite は main に結び付けない）。
  - 決める: ステップ 6a の `install_result` の中、`plu_register_snapshot_at` の削除の後に、復元した DB の同じ key を読んで下の表で決める。精算回数の読み方は S2 の 1 か所。

    | 復元の前の DB の key | backup の key | 復元した DB に残すもの |
    |---|---|---|
    | 無い（一度も照合していない。新しい PC・作り直した DB） | どれでも | backup のまま（何も書かない） |
    | 整数 | 無い・整数として読めない・復元の前の DB 以下 | 復元の前の DB の `plu_slots` の全行と key |
    | 整数 | 復元の前の DB より大きい | backup のまま（何も書かない） |
    | 整数として読めない文字列 | どれでも | 復元の前の DB の `plu_slots` の全行と、その文字列のままの key（照合は今の規則〈key が読めなければ照合しない〉で止まったまま。DR-2） |
    | 読むときに SQL の error（key・`plu_slots` のどちらでも） | どれでも | backup のまま。`tracing::warn!` を残して復元を続ける（DR-2） |

  - 書く: 復元の前の DB のものを残すときは、1 つの TX で `plu_slots` の全行（S2 の `replace_all_slots`）と key（`system_repo::upsert_setting`）を書く（片方だけ・一部の行だけを書かない。失敗の後に途中の DB が残らないことは下の巻き戻しが持ち、TX は 4,784 行〈plu-tables §25〉の書込みを 1 回にまとめる）。書込みの失敗は照合日時の削除の失敗と同じく `install_result` の `Err` にし、ステップ 8 の巻き戻しで `RestoreError::Recovered`（復元した DB の接続を公開しない）。
  - 未反映に戻す（DR-6）: ステップ 6a の `install_result` の中、`plu_register_snapshot_at` の削除の後に、復元した DB の PLU の対象の商品（`plu_target=1`）を全部 `plu_dirty=1` にする（S2 の `mark_all_plu_targets_dirty`）。上の表のどの行でも行う（引き継がないとき・新しい PC・SQL の error のときも）。`plu_exported_at`・`updated_at`・対象でない商品は変えない。書込みの失敗は上と同じく `install_result` の `Err`（`RestoreError::Recovered`）。
  - 引き継がないもの: 商品の側のほかの列（`plu_exported_at`・`plu_target`・売価・名称）、操作ログ、`plu_register_snapshot_at`（今までどおり消す）。復元の前の DB の `plu_dirty` も引き継がない（上の規則で決まる）。
  - 起動時の reconcile（`reconcile_restore_with_ops`）と `cleanup_committed` には足さない（引き継ぎは `committed` の前に復元した DB に入っているので、中断しても元の DB か引き継ぎ済みの DB のどちらかが残る。MNT-01-D5 の不変条件のまま）。
  - test: restore だけで見られるものは同じ file の test module（今の `test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no` の隣）。restore と照合・書出しを通しで見るもの（AC5〜AC8・AC10）は、合成の Z004 と商品の seed の helper がある `src-tauri/src/biz/plu_export_service.rs` の test module から `crate::mnt::backup::{create_backup, restore_backup}` を呼ぶ（production の公開範囲を広げない）。
- S2 db の repository（D-147 の 4。MNT は BIZ を呼ばないので、restore が使うものを db に置く）。`src-tauri/src/db/plu_slot_repo.rs`:
  - 精算回数の読み方と 2 つの key 名: 今は BIZ-04 の private な `parse_settlement_no` と定数（`SNAPSHOT_AT_KEY`・`SNAPSHOT_SETTLEMENT_NO_KEY`）が `src-tauri/src/biz/plu_export_service.rs` にあり、`src-tauri/src/mnt/restore.rs` は key 名を文字列で持つ。ここへ移し、両方がここを使う（読み方は今の規則のまま: ASCII の数字だけ、`i64` に収まる、前の 0 を許す）。`rg -n 'plu_register_snapshot_(at|settlement_no)|parse_settlement_no' src-tauri/src` で production の呼出し側を全部当てる（test の文字列はそのままでよい）。
  - `replace_all_slots`（新しい関数 1 つ）: 呼出し側の TX の中で、全行をいったん空き（`status='free'`・`scanning_code` が NULL）にしてから、渡された行を memory No. ごとに今ある `update_slot` で書く。行ごとに上書きするだけだと、同じ JAN の `reserved` / `active` が途中で 2 行になり、partial UNIQUE（plu-tables §25）で落ちる。渡された行の memory No. が復元した DB に無ければ、今の `update_slot` の error で TX ごと戻る。
  - `src-tauri/src/db/product_repo.rs` に `mark_all_plu_targets_dirty`（新しい関数 1 つ。`UPDATE products SET plu_dirty=1 WHERE plu_target=1`）。条件は今の BIZ-04 の `mark_target_products_dirty`（照合の missing・conflict で使う。JAN で絞る）と同じ `plu_target=1` で、廃番の商品は廃番化で対象から外れている（33 §16.6）。BIZ-04 の関数は変えない。
- S3 設計正本（実装の PR で書き換える。計画の段では書かない）:
  - `docs/function-design/71-mnt-backup.md` §71.7 のステップ 6a と MNT-01-D13（題・決定・Why・Rejected alternatives・Guarantee range）、§71.10 の MNT-01-D13 の行。
  - `docs/function-design/33-biz-plu-export-service.md` §16.8 の「DB の restore の後」（「受け入れる限界」と「PR #315 の引き継ぎで塞ぐ」の文を、引き継ぎの文に置き換える）、§16.3 の「照合済みの記録」の段落（restore が引き継ぐことを 1 文）、§16.9 の「アプリ管理の枠の JAN をアプリの操作で別の JAN に変えない」（restore でも戻さないことを 1 文）。
  - `docs/db-design/plu-tables.md` の §25 の役割（restore で古い方へ戻さない）、`db::plu_slot_repo` の責務（全行の置き換え）、key `plu_register_snapshot_settlement_no` の行。
  - `docs/db-design/master-tables.md` の `plu_dirty` の行と「plu_dirtyフラグの理由」（ON の契機に restore を足す）、`docs/function-design/20-io-product-repo.md` §2.3（`mark_all_plu_targets_dirty`）。33 §16.8 の「DB の restore の後」には、対象の商品を全部未反映に戻すことも書く。
  - `docs/decision-log.md` に D-176（予約済み）を足し、D-160 (7) の Guarantee range・Why と D-168 の Guarantee range の該当の文（「D-160 (7) の穴。直さずに受け入れる」「最初の照合より前に作った backup…」と、#307 が足す経路イの「#315 で塞ぐ」）に `Superseded in part by: D-176` を付ける。D-176 の中身は次のとおり。
    - Decision: (1) restore は、復元の前の DB の `plu_slots` の全行と最後に照合した精算回数を 1 組として、S1 の表で復元した DB へ残す。(2) restore は、復元した DB の PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す（owner の決定 TD-976）。位置はどちらもステップ 6a（照合日時の削除の後・`committed` の前）で、書込みの失敗は復元の失敗にする。照合・prepare・confirm・未反映の一覧の規則と、引き継いだ枠を解く規則（33 §16.3 の表）は変えない。
    - Guarantee range: (a) 読むときに SQL の error が出て引き継げなかったとき（DR-2）は、D-168 の範囲の穴（経路ア・イ）が残る。(b) restore の前に最後に読んだ SD と同じ精算回数の SD では照合せず、次の締めの後の SD を読むまで書出しが止まる（その間は UI-08 が止まった理由と直し方を出す。DR-3）。(c) 新しい PC への restore は引き継ぐものが無い（DR-4）。新しい PC に戻した日の経路イは受け入れる（DR-5、owner の決定 TD-975。起きる条件は Design Readiness の DR-5 の 3 つを D-176 にそのまま書く）。(d) 未反映に戻すのは印だけで、レジの中身は次の差分を CV17 でレジへ入れるまで backup の後の値のまま。restore の後の最初の差分は全件と同じ大きさになる。backup の後に作った商品（復元した DB に無い）と、復元した DB で対象でない商品のレジの登録は残り、引き継いだ枠は「対象の商品を持たない JAN の枠」（33 §16.6）として残る（アプリは枠を消さない。D-117 (1)）。(e) 開発者が key を消した後（D-117 の Revisit）と、backup の方が精算回数が大きいとき（別の系列の DB）は引き継がない。
    - Revisit: D-168 の「restore の後の同じ日の SD で書出しが止まることが店で困るとき」を、restore の後に次の締めまで止まることが店で困るとき、に置き換えて持つ。新しい PC への restore で経路イが店で起きたとき・確認の窓をデザインの刷新で入れるとき（DR-5）。restore の後の最初の差分が全件になることが店で困るとき（DR-6）。
  - traceability: 新しい test が REQ-907 を使うので `cd src-tauri && cargo run --bin generate_traceability` で `docs/function-design/90-traceability.md` を作り直す。

Non-scope: `src-tauri/src/lib.rs`・`src-tauri/src/db/mod.rs`・`src-tauri/src/db/migration.rs`（#311 の範囲。この lane は migration を足さない）、`offsite-backup.json` と PC の外の控え（§71.11）、22 の migration の手順、67 の UI-08、55 の UI-07。

## Acceptance Criteria

- AC1（S1、引き継ぐ側）: 復元の前の DB の key が `45`、backup の key が `40` で、2 つの DB の `plu_slots` が違う（同じ JAN を、復元の前の DB は 217 番の `active`、backup は 218 番の `reserved` で持つ組を含む）とき、`restore_backup` の後の接続で、`plu_slots` の全行・全列が復元の前の DB と同じ、key `plu_register_snapshot_settlement_no` が `45`、`plu_register_snapshot_at` が無く、`prepare_plu_export` が `register_snapshot_required` で拒まれ、`PluRegisterSnapshotSummary` の `has_settlement_no` が true（UI-08 が止まった理由と直し方を出す側。DR-3）。`plu_slots`・2 つの key・対象の商品の `plu_dirty` の外は backup のまま（今の test の supplier の確かめと、商品の売価・`plu_exported_at` が backup の値のままであること）。
- AC2（S1、引き継がない側と境）: backup の key が復元の前の DB より大きい（backup `50`・復元の前 `45`）なら、`plu_slots` の全行と key が backup のまま。復元の前の DB に key が無ければ（`plu_slots` に `reserved` の行があっても）backup のまま。どちらにも無ければ key は無いまま。等しい（`42` と `42`）・backup に key が無い・backup の key が整数として読めないときは、復元の前の DB の全行と key。
- AC3（S1・DR-2）: 復元の前の DB の key が整数として読めないとき、復元した DB の `plu_slots` は復元の前の DB の全行、key はその文字列のままで、続く `refresh_plu_register_snapshot_from_sd` が照合しない（`Unchanged`）。key か `plu_slots` を読むときに SQL の error が出るときは、backup のまま `restore_backup` が成功して `tracing::warn!` を残す。
- AC4（S1）: 復元した DB の中の trigger が key `plu_register_snapshot_settlement_no` の `INSERT`・`UPDATE` を拒むとき、また `plu_slots` の `UPDATE` を拒むとき、`products` の `plu_dirty` の `UPDATE` を拒むとき、`restore_backup` が `RestoreError::Recovered` を返し、元の DB に戻り（key が `45` のまま、`plu_slots` が復元の前のまま）、restore の遺物（manifest・`.restore_backup`）が残らない。
- AC5（経路ア）: 精算 40 で作った backup、精算 45 で 217 番が埋まった Z004 で照合した DB から restore し、217 番が空の精算 42 の Z004 で `refresh_plu_register_snapshot_from_sd` を呼ぶと `SkippedOlder` が返り、`plu_slots`・`plu_register_snapshot_at` が変わらず、`prepare_plu_export` が `register_snapshot_required` で拒まれる。続けて 217 番が埋まった精算 46 の Z004 で `Refreshed` になり、217 番が `external`、次の `prepare_plu_export` が 217 番を予約しない。
- AC6（経路イ）: 精算 42 の Z004（217 番が空）で照合 → backup → 商品 A の Diff が 217 番を取る → confirm → restore → 217 番が空の精算 43 の Z004 で `Refreshed` → 商品 B だけを対象・未反映にした Diff で、B の行が 217 番でなく（file に `000217` と B の JAN の組が無い）、217 番が A の JAN の `active` のまま。
- AC7（key の無い backup）: 一度も照合していない DB の backup を作り、精算 42 の Z004 で照合してから restore すると、同じ精算 42 の Z004 で `refresh_plu_register_snapshot_from_sd` が照合せず（`Unchanged`）、`prepare_plu_export` が `register_snapshot_required` で拒まれる。
- AC8（confirm、変えない規則の確かめ）: restore の前に保存した書出し（backup の後の prepare の結果）を restore の後に `confirm_plu_export_saved` へ渡すと、枠の状態の検査で拒まれず、行の照合（33 §16.5）で決まる（復元した DB の商品から求めた行が同じなら未反映から外れ、違えば `remaining_products` に残る）。
- AC9（S1・S2、DR-6）: backup に、対象で反映済み・対象で未反映・対象でない反映済み・廃番（対象でない）の商品があるとき、`restore_backup` の後の接続で、対象の 2 つが `plu_dirty=1`、対象でない 2 つは backup の値のまま、どの商品も `plu_exported_at`・`updated_at`・売価が backup のまま。復元の前の DB に key が無い（引き継がない側）ときも同じ。
- AC10（DR-6 の通し）: 精算 42 の Z004 で照合 → 商品 A の Diff と confirm（未反映 0 件）→ backup → A の売価を変える → Diff と confirm（未反映 0 件）→ restore → 217 番に A の JAN が載った精算 43 の Z004 で `Refreshed`（空の Z004 だと今の照合の missing が A を未反映にするので、DR-6 を確かめられない）→ `list_plu_dirty` に A が出て、Diff の A の行が backup の時点の売価で、restore の前と同じ memory No.。
- AC11（S2）: BIZ-04 の照合の既存の test（33 §16.3 の手順 2 の等しい・小さい・読めない・無い）と restore の既存の test（`test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no`）が期待値を変えずに通る。`rg -n '"plu_register_snapshot_(at|settlement_no)"' src-tauri/src` の hit のうち `#[cfg(test)]` の module の外のものが `src-tauri/src/db/plu_slot_repo.rs` の定数だけ（hit ごとに実読で確かめる）。`replace_all_slots` は、2 つの枠の間で JAN が入れ替わる行の組を UNIQUE 違反なしに書き、TX を rollback すると元の行に戻る。
- AC12（mutation）: 引き継ぎの書込みを外す（M1）と AC1・AC5・AC6・AC7 の test が red、引き継ぐのを精算回数だけにする（M2。経路イの前の計画の形）と AC1・AC6 の test が red、比べずに常に復元の前の DB のものを書く（M3）と AC2 の test が red、読めない文字列を捨てる・SQL の error で復元を止める（M4）と AC3 の test が red、書込みの error を握りつぶす（M5。引き継ぎと未反映に戻す書込みの両方）と AC4 の test が red、`replace_all_slots` で先に全行を空きにしない（M6）と AC1 と `replace_all_slots` の test が red、未反映に戻す書込みを外す（M7）と AC9・AC10 の test が red、`plu_target=1` の条件を外す（M8）と AC9 の test が red（`cd src-tauri && cargo test --lib -- <test 名>` が exit 101）。戻すと exit 0。
- AC13（S3、置き換えの検査）: 33 §16.8 と 71 の MNT-01-D13 の今の文に「restore の前の最後の照合より小さい精算回数の SD は、restore の後に照合しうる」の形の受け入れの文が無く（`rg -n '最後の照合より小さい' docs/function-design/33-biz-plu-export-service.md docs/function-design/71-mnt-backup.md` が、引き継ぎを書いた文と D-176 を引く文の外で 0 件）、先送りの文が残っておらず（`rg -n '#315[^。]*塞ぐ' docs --glob '!docs/plans/**'` が 0 件）、D-160 と D-168 に `Superseded in part by: D-176` の行がある。
- AC14（gate）: `docs/DEV_WORKFLOW.md` Verification Gates の Rust・traceability・docs の command が通り、`bash scripts/doc-consistency-check.sh` が ERROR 0。bindings の diff が無い。

## Design Readiness

- 引用する設計正本（節まで）: 71 §71.7（ステップ 2〜3・6a・7・8、MNT-01-D1・D4・D5・D13）と §71.10・§71.13、33 §16.3（手順 2〜4、照合の表、照合済みの記録の段落）・§16.4（手順 2・4〜6）・§16.5・§16.6・§16.6.1・§16.7・§16.8・§16.9、20 §2.3 の `find_plu_dirty_products`、`docs/db-design/master-tables.md` の `plu_dirty`、`docs/db-design/plu-tables.md` の §25（列・partial UNIQUE・状態遷移）と `app_settings` の key の表、D-117 の (1) と Revisit、D-160 (4)(7)、D-168 の (3) と Guarantee range、55 UI-07-D15 (8)、45 §45.6a 手順 2a、67 §67.9 の snapshot required after restore と §67.11 の未照合・UI-08-D11。いずれも #307 の branch の版（`1c25ba53`）で読んだ（#307 の merge の後に S3 を当て直す）。
- 必要な設計成果物: updated in the implementation PR（S3。71 §71.7 ステップ 6a・MNT-01-D13・§71.10、33 §16.3・§16.8・§16.9、plu-tables、master-tables の `plu_dirty`、20 §2.3、D-176）。55・45・67 は existing sufficient: 今の `SkippedOlder` の知らせの文「この SD の精算回数が、前にレジの登録状況を読んだときより小さいためです。前に使った古い SD を読んだのでなければ、管理者に伝えてください。」は、restore の前に読んだ照合にもそのまま当たる。67 §67.9 の snapshot required after restore（「次の締め（精算）の後に、売上データ取込みでレジの SD を読むと、書き出せるようになります。」）は、引き継いだ key で `has_settlement_no` が true になるので、restore の後にそのまま出る。
- L3: 置かない。UI の文と分岐を変えず（55・45・67 は existing sufficient）、確かめるものは restore と合成の SD の状態で、作るのに故障注入の手順が要る（L3 Eligibility の (3) を満たさない）ので自動 test に置く。DR-6 で変わるのは未反映の件数（今の一覧と通知に出る数）で、文と分岐は今のまま。
- plan にしかない durable な判断の昇格先: 置き場と形の比べ、引き継ぎの規則（1 組で置き換える・S1 の表・失敗は巻き戻し・読めないときの扱い）は D-176 と MNT-01-D13 へ。D-160 (7) の「restore の直後に古い SD を止めるのは backup の時点の値だけ」と D-168 の Guarantee range の受け入れ（TD-948 で owner が直すと決め、TD-966 の DR-1 で確かめた）は D-176 が置き換える。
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
  | a `plu_slots` の全行と精算回数を 1 組で置き換える（採る） | 規則は S1 の表 1 つ。行を混ぜないので、2 つの DB の行の組合せの場合分けが無い。精算回数の引き継ぎ（経路ア）と同じ仕組みになる。復元の前の DB の空き・外部の観測（backup より新しい）も一緒に残る | 採る |
  | b 復元の前の DB の `reserved` / `active` の行だけを、復元した DB の同じ memory No. へ上書きする | 同じ JAN を backup が別の枠で `reserved` / `active` に持つと partial UNIQUE に当たるので、当たった相手の行をどうするかの規則が要る（相手の行も復元の前の DB のものにすると、その行の JAN でまた当たりうる。解き切ると a に近づく）。精算回数は別の規則（`max`）のまま 2 本立て | 採らない（場合分けが増え、確かめにくい） |
  | c 守る枠の一覧を新しい表か key に持ち、prepare の空き探しと照合が読む | 新しい schema と migration（#311 と重なる）、prepare と照合の両方の規則の変更、一覧を解く規則 | 採らない（今の `reserved` / `active` と 33 §16.3 の表が同じ役をする） |
  | d restore の後に最初に読んだ SD では照合せず、精算回数を覚えるだけにする | 新しい状態（覚えたかどうか）と照合の分岐。枠を引き継がないので、restore の前に保存した file を restore の後にレジへ入れると 217 番が別の商品と重なりうる。経路アは精算回数の引き継ぎが別に要る | 採らない |

- 未反映に戻す位置の比べ（DR-6）:

  | 位置 | 何が要るか | 採否 |
  |---|---|---|
  | ステップ 6a（照合日時の削除の後・`committed` の前。採る） | repository の関数 1 つと呼出し 1 行。restore という出来事に 1 回だけ結び付き、失敗は今の巻き戻しに載る。接続を公開する前に済むので、未反映の一覧と通知が restore の直後から合う | 採る |
  | 照合の前の読み込み（`refresh_plu_register_snapshot_from_sd` で照合日時が無いとき） | 照合日時が無いのは restore の後だけでなく、一度も照合していない DB と migration の後（22 §24 手順 6）にもあるので、restore だけを見分ける印が新しく要る。照合しない SD（等しい・小さい精算回数）では走らず、それまで一覧が反映済みのまま | 採らない |
  | `committed` の後（`cleanup_committed`・起動時の補完） | 失敗しても接続を返すので、反映済みのままの DB を公開しうる（MNT-01-D13 の Rejected alternatives と同じ理由） | 採らない |

- 前提・制約と延期した design gap:
  - 同じ PC では、復元の前の DB の精算回数は backup 以上になる（backup はその DB の過去の写しで、key は大きいときだけ更新される〈33 §16.3 手順 2〉。引き継ぎが入った後は restore でも下がらない）。backup の方が大きいのは別の系列の DB（新しい PC・作り直した DB・開発者が key を直した後）で、そのときは backup のまま。
  - 引き継いだ枠を解く新しい規則を作らない。`reserved` の枠は、次の照合でレジが同じコードなら `active`、別のコードなら `external`（`reservation_dropped`）、空なら `reserved` のまま。`active` の枠は、同じコードなら維持、空なら維持して未反映、別のコードなら対象の商品があれば維持して未反映（conflict）、無ければ `external`（`slot_released_on_register`）。レジに入れなかった書出しの枠はアプリが空きに戻さない（D-117 (1)。その JAN の商品があれば次の書出しが同じ枠を使う。枠は 4,784 行〈plu-tables §25〉）。
  - 商品の側は引き継がない（restore の目的は商品・在庫・売上を backup の時点へ戻すこと）。対象の商品は全部未反映に戻り（DR-6）、次の Diff が JAN ごとに同じ枠（引き継いだ枠の sticky。枠が無ければ今の規則で取る）へ復元した DB の内容で書き直す。Diff の候補は未反映の対象の商品を持つ JAN（33 §16.4 手順 2）なので、restore の後の最初の Diff は Full と同じ行になり、JAN の不備の商品も Full と同じく要修正に出る。引き継いだ枠の JAN の商品が復元した DB に無い・対象でないときは、枠は「対象の商品を持たない JAN の枠」（33 §16.6）として残る（D-176 の Guarantee range の (d)）。
  - 全部が未反映になった理由を名指す文は足さない（UI の文を変えない）。restore の後、照合までは PLU 書出しの画面の snapshot required after restore が restore を名指す。照合の後は未反映の件数だけが見える。
  - DR-2（owner の決定は精算回数の key について）を、経路イで足した `plu_slots` の読みにも同じ向きで当てた（計画の判断）: key が読めない文字列なら枠の表も復元の前の DB のものを残し（止まっていた状態を解かない）、key か `plu_slots` を読むときに SQL の error が出れば 1 組とも引き継がず復元を続ける。片方だけを引き継ぐ形は作らない。
  - 同じ PC の restore だけを塞ぐ。新しい PC への restore（71 §71.13 の本番の復元）は復元の前の DB が空なので引き継ぐものが無い（DR-4・DR-5）。
- 絶対保証（cannot happen / always happens）の例外と抜け道: 「同じ PC の restore の後、restore の前の最後の照合より小さい SD では照合しない」「restore の前の DB でアプリ管理だった枠を、restore の後に別の JAN に割り当てない」の抜け道は、(i) 引き継ぐものを読むときに SQL の error が出たとき（DR-2。そのとき D-168 の範囲の穴が残る）、(ii) 新しい PC への restore（DR-4・DR-5）、(iii) 開発者が key を消した後（D-117 の Revisit。key が無いので引き継がない）、(iv) backup の方が精算回数が大きいとき（別の系列の DB）。D-176 の Guarantee range に書く。(ii) の経路イは DR-5 で受け入れた。「restore の後、PLU の対象の商品は全部未反映」には抜け道を作らない（引き継ぎの表のどの行でも行い、書けなければ復元を失敗にする）。
- 決定（owner、repo 外の回答台帳 TD-966、2026-11-30。DR-1〜DR-4 は全部推奨どおり）:
  - DR-1: D-160 (7) の Guarantee range「restore の直後に古い SD を止めるのは backup の時点の精算回数だけ」と D-168 の Guarantee range の受け入れを D-176 で置き換える（置き場の候補 1 で塞ぐ。TD-948 の決定の確かめ）。
  - DR-2: 復元の前の DB の key が整数として読めなければ、その文字列をそのまま引き継いで照合を今の規則（key が読めなければ照合しない）で止める（restore の前から止まっていた状態を restore で解かない）。読むときに SQL の error が出れば、backup の値のまま復元を終えて記録だけ残す（今の DB が壊れているときの直し方が restore なので、PLU の値のために復元を止めない。D-127）。
  - DR-3: 引き継ぐと、restore の前に最後に読んだ SD（多くはレジに差している今の SD）と同じ精算回数の SD は照合しない（33 §16.3 手順 2 の「等しければ照合しない」は照合日時が無くても同じ）。照合日時は消えているので、次の締めの後の SD を読むまで書出しが `register_snapshot_required` で止まる。今の D-168 でも同じ日の backup を restore した後に起きるが、この lane で restore の後のほとんどで起きるようになる。これを受け入れ、D-176 の Guarantee range に書く。止まっている間は、#307 の PLU 書出しの画面の知らせ（67 §67.9 の snapshot required after restore）が理由と直し方を名指す（D-127 を満たす）ので、SD を読む画面に知らせを足さない。
  - DR-4: 新しい PC への restore で古い PC の最後の照合が失われ、backup の時点より新しく最後の照合より古い SD で照合しうることを受け入れ、D-176 の Guarantee range に書く（照合は毎日の締めでレジに差している今の SD を読むので、古い SD の中身を読まなければ起きない）。§71.13 の手順と PC の外の控えは変えない。
- 決定（Coordinator、repo 外の回答台帳 TD-971 の owner の決定の範囲、2026-11-30）: 経路イをこの lane で塞ぐ。
- 決定（owner、repo 外の回答台帳 TD-975・TD-976、2026-11-30）:
  - DR-5（TD-975）: 新しい PC への restore での経路イを受け入れ、D-176 の Guarantee range に書く。code を足さない。DR-4 の理由（古い SD の中身を読まなければ起きない）は経路イに当たらない（経路イはレジに差している今の SD で起きる）ので、問い直した。起きる条件は 3 つが重なること: (1) 前の PC が、レジの最後の締めの後に PLU をレジへ入れていた、(2) PC の外の控えがその締めより前の照合のもの（同じ精算の照合の後の控えなら、33 §16.3 手順 2 の「等しければ照合しない」で次の締めまで止まる）、(3) 新しい PC に戻してから、レジを次に締める前に SD を読んで PLU を書き出す（PC を失った後にレジを 1 回でも締めていれば、その SD に前の PC の書込みが写るので起きない）。書き出す前に重ね書きのおそれを知らせて選ばせる確認の窓は、`docs/backlog.md` のデザインの刷新の入力に置いた。
  - DR-6（TD-976）: restore の後は、PLU の対象の商品を全部未反映（`plu_dirty=1`）に戻す。restore で商品の値段・名称・未反映の印が backup の時点へ戻り、レジの中身とずれたまま反映済みに見える（backup の後に値段を直してレジへ入れて確認 → restore → アプリは前の値段で反映済み、レジは後の値段で、次の差分にも出ない）のを、黙って残さない。全部を未反映に戻すと、次の差分でレジがアプリの値にそろう（最初の差分は全件と同じ大きさになる）。
- 判定: ready（DR-1〜DR-4 は TD-966、DR-5・DR-6 は TD-975・TD-976 で決まった）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| MNT-01-D13（restore の後の照合日時・精算回数・枠の表・未反映の印） | 71 §71.7 ステップ 6a、MNT-01-D13 | S1・S3 | `test_restore_backup_req907_marks_all_plu_target_products_dirty`・`test_restore_backup_req907_carries_slots_and_settlement_no_from_current_db`・`test_restore_backup_req907_keeps_backup_slots_when_backup_is_newer_or_current_has_no_key`・`test_restore_backup_req907_unreadable_current_state_follows_dr2`・`test_restore_backup_req907_carry_write_failure_recovers` | 非対象（L3 Eligibility の (3): 合成の SD と restore の状態が要る） |
| MNT-01-D1・D4・D5（巻き戻し・失敗の分類・manifest の中断の契約） | 71 §71.7 ステップ 3.5〜8、MNT-01-D5 | S1（ステップ 6a の失敗を今の `install_result` の巻き戻しに載せるだけ。変えない） | `test_restore_backup_req907_carry_write_failure_recovers`、既存の restore の test | 非対象 |
| BIZ-04-D3 / SPEC-PLS-D2（占有の照合の規則と gate） | 33 §16.3 手順 1〜4 と照合の表、plu-tables の key の表 | S2（読み方の移動だけ。規則は変えない。引き継いだ枠は今の表で解ける） | `test_parse_settlement_no_req907_ascii_digits_only`、既存の `refresh_plu_register_snapshot_from_sd` の test | 非対象 |
| BIZ-04-D4 / SPEC-PLS-D3（prepare の Diff の候補と割当て: sticky → 同じコードの `external` → 最小の空き） | 33 §16.4 手順 2・4〜6 | 変えない（引き継いだ `reserved` / `active` が今の規則で別の JAN に渡らない。restore の後の Diff は対象の全部が候補になる） | `test_restore_then_sd_closed_before_register_write_req907_keeps_slot_for_written_jan`・`test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | 非対象 |
| 33 §16.6.1 `list_plu_dirty`・20 §2.3 `find_plu_dirty_products`（未反映の一覧。UI-00 の `PluNotificationBar` と UI-08 の Diff の件数の出どころ） | 33 §16.6.1、20 §2.3 | 変えない（restore の後に対象の全部が出る） | `test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | 非対象（UI の文と分岐を変えない） |
| `products.plu_dirty` の ON・OFF の契機（D-027。30 §4.4 の BIZ-01 の契機は変えない） | master-tables の `plu_dirty`、20 §2.3 | S1・S2・S3（ON の契機に restore を足す） | `test_restore_backup_req907_marks_all_plu_target_products_dirty` | 非対象 |
| BIZ-04-D5 / SPEC-PLS-D4（confirm の枠の検査と行の照合） | 33 §16.5 | 変えない（restore の前に保存した書出しの confirm が、引き継いだ枠で枠の検査を通り、行の照合で決まる） | `test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash` | 非対象（UI の文と分岐を変えない） |
| BIZ-04-D6・33 §16.9（アプリは枠を消さず、アプリ管理の枠を別の JAN に使い回さない。D-117 (1)） | 33 §16.6・§16.9 | S1・S3（restore でも戻さない、を §16.9 に 1 文） | `test_restore_then_sd_closed_before_register_write_req907_keeps_slot_for_written_jan` | 非対象 |
| SPEC-PLS-D1（`plu_slots` の列・partial UNIQUE・状態遷移） | plu-tables §25 | S2（`replace_all_slots`。列・状態の値・遷移は変えない） | `test_replace_all_slots_req907_swaps_jan_between_slots_and_rolls_back` | 非対象 |
| 33 §16.8 の「DB の restore の後」 | 33 §16.8 | S3 | `test_restore_then_stale_sd_req907_does_not_free_register_slot`・`test_restore_then_sd_closed_before_register_write_req907_keeps_slot_for_written_jan`・`test_restore_keyless_backup_then_same_sd_req907_stays_stopped` | 非対象 |
| D-160 (7)・D-168 の Guarantee range（受け入れた穴と、#315 への先送り） | decision-log の D-160・D-168 | S3（D-176 で置き換え） | 同上の 3 本 | 非対象 |
| D-160 (4)・UI-07-D15 (8)・45 §45.6a 手順 2a（古い SD の知らせ） | 55 UI-07-D15 (8)、45 §45.6a | 変えない（今の `SkippedOlder` の知らせが restore の後にも出る） | `test_restore_then_stale_sd_req907_does_not_free_register_slot`（`SkippedOlder` が返ること） | 非対象 |
| UI-08-D11・67 §67.9 の snapshot required after restore（restore の後に止まった理由と直し方） | 67 §67.9・§67.11 | 変えない（引き継いだ key で `has_settlement_no` が true になり、今の知らせが出る。DR-3） | `test_restore_backup_req907_carries_slots_and_settlement_no_from_current_db`（`has_settlement_no` が true） | 非対象（UI の文と分岐を変えない） |
| 22 §24 手順 6（migration が照合日時を消す） | 22 §24 | 変えない（精算回数の key と `plu_slots` の行は migration で消さない。この lane は migration を足さない） | 既存 | 非対象 |
| 71 §71.13 の本番の復元 | 71 §71.13 | 変えない（DR-4・DR-5。D-176 の Guarantee range に書く） | `test_restore_backup_req907_keeps_backup_slots_when_backup_is_newer_or_current_has_no_key`（復元の前の DB に key が無ければ backup のまま） | 非対象 |
| §71.11 PC の外の控え（`offsite-backup.json`） | 71 §71.11 | 変えない（置き場の候補 2・4 を採らない） | — | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| MNT-01-D13 引き継ぎ（success） | restore で枠の表と最後の照合の精算回数が backup の時点へ戻る。行ごとの上書きが partial UNIQUE で落ちる | integration（`src-tauri/src/mnt/restore.rs` の test module。実 file の SQLite） | `test_restore_backup_req907_carries_slots_and_settlement_no_from_current_db` | 引き継ぎの書込みを外す（M1）、精算回数だけを引き継ぐ（M2）、先に全行を空きにしない（M6）、読む位置を `drop(current_conn)` の後にする、商品の売価・`plu_exported_at` まで引き継ぐ、復元の後に `has_settlement_no` が false になる |
| MNT-01-D13 引き継がない側と境（edge） | backup の方が新しいのに枠の表を置き換える、一度も照合していない DB（新しい PC）の空の表で backup の枠を消す、等しいときに引き継がない | integration | `test_restore_backup_req907_keeps_backup_slots_when_backup_is_newer_or_current_has_no_key` | 比べずに常に復元の前の DB のものを書く（M3）、等しいときを backup のままにする、key が無いときに key を消す・空にする |
| MNT-01-D13 読めない（negative、DR-2） | 読めない値で照合の止まりが解ける、読めない DB で restore が止まる | integration（SQL の error は、復元の前の DB の `plu_slots` を別の名前にして作る。production に hook を足さない） | `test_restore_backup_req907_unreadable_current_state_follows_dr2` | 読めない文字列を捨てて backup の値にする・SQL の error で復元を止める（M4）、key だけ・枠だけを片方引き継ぐ |
| MNT-01-D13・D5 書込みの失敗（failure → rollback） | 引き継ぎに失敗したのに復元した DB の接続を公開する、枠の表が途中まで書かれた DB が残る | integration（backup の中の trigger で key の `INSERT`・`UPDATE`、`plu_slots` の `UPDATE`、`products` の `plu_dirty` の `UPDATE` を拒む） | `test_restore_backup_req907_carry_write_failure_recovers` | 書込みの error を握りつぶす（M5）、巻き戻しの後に restore の遺物が残る |
| 33 §16.3 手順 2 × restore（経路ア、restore → stale SD → refetch） | restore の後の古い SD で照合し、レジで使われている枠を空きとして予約する | integration（restore と BIZ-04 を同じ test で。合成の Z004。`src-tauri/src/biz/plu_export_service.rs` の test module） | `test_restore_then_stale_sd_req907_does_not_free_register_slot` | M1、または `refresh_plu_register_snapshot_from_sd` の比べを等しい・小さいでも照合する形にする |
| 33 §16.4 手順 4〜5・§16.9 × restore（経路イ。PR #307 の Final の P1 の合成の手順） | restore の前にレジへ書いた枠を、書込みの前の締めの SD で空きと見て別の商品に割り当てる | integration（同上。精算 42 で照合 → backup → A の Diff と confirm → restore → 精算 43〈217 番が空〉で照合 → B の Diff） | `test_restore_then_sd_closed_before_register_write_req907_keeps_slot_for_written_jan` | M1、M2（精算回数だけの引き継ぎでは今の #307 と同じく B の行に 217 番が出る）、prepare が `reserved` / `active` の枠を空き探しに入れる |
| 33 §16.3 手順 2 × restore（key の無い backup） | 最初の照合より前の backup を戻した後、同じ精算の SD で照合する | integration（同上） | `test_restore_keyless_backup_then_same_sd_req907_stays_stopped` | M1、backup に key が無いときを backup のままにする |
| 33 §16.5 × restore（confirm） | restore の前に保存した書出しの confirm が、行の中身を見ずに通る・一律に拒まれる | integration（同上。行が同じ場合と、復元した DB の商品の値段が違う場合） | `test_restore_then_confirm_of_pre_restore_export_req907_is_decided_by_row_hash` | confirm の行の照合を外す、M1（枠が空きに戻り、枠の検査で拒まれる） |
| MNT-01-D13 未反映に戻す（DR-6、success・edge） | restore の後に対象の商品が反映済みのまま残る、対象でない商品まで未反映になる、引き継がない側（新しい PC）で戻さない | integration（`src-tauri/src/mnt/restore.rs` の test module） | `test_restore_backup_req907_marks_all_plu_target_products_dirty` | 未反映に戻す書込みを外す（M7）、`plu_target=1` の条件を外す（M8）、引き継ぐときだけ戻す、`plu_exported_at`・`updated_at` を書き換える |
| 33 §16.4 手順 2・§16.6.1 × restore（DR-6 の通し。backup → 値段を直して反映・確認 → restore → 照合 → 差分） | backup の後に直してレジへ入れた商品が、restore の後に前の値段で反映済みのまま残り、次の差分に出ない | integration（`src-tauri/src/biz/plu_export_service.rs` の test module。合成の売価。restore の後の Z004 は A の JAN が枠に載ったもの） | `test_restore_then_diff_req907_rewrites_product_confirmed_after_backup` | M7（今の #307 では A が未反映の一覧に出ず、Diff が拒まれる） |
| S2 読み方の 1 か所 | BIZ-04 と restore で精算回数の読み方が食い違う | unit（`src-tauri/src/db/plu_slot_repo.rs`） | `test_parse_settlement_no_req907_ascii_digits_only` | 前の 0・符号・全角の数字・`i64` を超える値の扱いを変える |
| S2 全行の置き換え | 行ごとの上書きが partial UNIQUE で落ちる、失敗の後に一部の行だけが残る | unit（同上） | `test_replace_all_slots_req907_swaps_jan_between_slots_and_rolls_back` | M6、memory No. が無い行の error を握りつぶす |
| 既存の回帰 | restore の照合日時の削除と BIZ-04 の照合の規則が変わる | integration / unit | `test_restore_backup_req907_clears_snapshot_at_keeps_settlement_no`、`refresh_plu_register_snapshot_from_sd` の既存の test | S1・S2 で既存の振舞いを変える |

状態の遷移: initial（復元の前の DB に key が無い）・success（引き継ぐ）・failure（書込みの失敗 → 巻き戻し → 元の DB で再試行できる）・restart（`committed` の前の中断は元の DB、後は引き継ぎ済みの DB。MNT-01-D5 の既存の test が持つ）・refetch（restore の後の古い SD → 新しい SD、restore の後の書込みの前の締めの SD → 書出し）・invalidate（restore で対象の商品が全部未反映に戻る → 差分 → confirm で外れる）を上の表で持つ。mutation は M1〜M8 を実装に注入して red を確かめる（AC12）。

## Recovery

- この lane の変更は restore の手順の中の `plu_slots`・key 1 つ・対象の商品の `plu_dirty` の書込みで、schema・migration は無い。戻すときは実装の PR を revert する（revert の後の build は D-168 の形に戻る。引き継いだ行と値、未反映の印は DB に残るが、どれも今の列・状態・意味のままなので害が無い）。
- 未反映に戻した印が余分でも、次の差分が同じ内容を同じ枠へ書き直すだけで、レジの別の枠には触れない。外すのは今の confirm。
- 引き継ぎか未反映に戻す書込みが店の PC で失敗すると、restore は元の DB へ戻って `restore_failed_recovered` を返す（今の巻き戻しの経路）。店は同じ操作をやり直せる。続けて失敗するなら開発者が原因を見る（今の照合日時の削除の失敗と同じ扱い）。
- 引き継いだ値が誤って大きいときは照合が止まり（`SkippedOlder` の知らせが出る）、引き継いだ枠が誤ってアプリ管理のときはその枠を別の商品に使わない。どちらも書出しが止まる・枠を使わない側に倒れ、レジの枠を重ねて書く側には倒れない。枠の誤りは次の照合が今の表で直し（レジ側に別のコードがあれば外れる）、精算回数の誤りの直し方は D-117 の Revisit と同じ（開発者が key を直す）。

## Data Safety

- 実 POS の file・実 DB・実 SD・backup・secret を読まない・commit しない。test の DB・backup・Z004 は test の中で作る合成だけ（精算回数・枠・コード・売価は合成の値。今の `snapshot_bytes`・`valid_jan_from_seed` の形）。
- 店の実際の精算回数・JAN・枠の番号・売価を repo に書かない。
- restore の test は `tempfile::tempdir()` の下だけで file を作り、作業の checkout の外の path を使わない。
