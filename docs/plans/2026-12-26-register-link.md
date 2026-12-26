# Plan Packet: レジとの接続の裏側（鍵の保管・店舗の確かめ・通信の部品）

[Square の ADR](../adr/2026-12-18-square-register.md) の L1 を 2 本に分けた 1 本目。画面につなぐのは 2 本目で、分け方は Scope の終わりに書いた。

## Workflow State

- Risk: R4
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R4

店の Square を全部操作できる鍵を受け取って保存する（secret）。通信の crate も直接の依存に足す。DB の表と版は変えない。

## Goal

店の PC のアプリが、店の Square に、店の人の手間を増やさずに、安全につながり続けるようにする。

Goal Invariant:

### 最小完了条件

鍵を 1 回貼って店舗を確かめると、アプリを閉じても PC を再起動しても、貼り直さずに同じ店舗へつながる。商品を送る処理（L3）と会計を読む処理（L4b）は、確かめ済みの店舗にだけ話す部品を 1 つ受け取る。

### 失敗定義

- DB、控え、設定、診断ログ、操作ログ、画面へ返す値、失敗の文のどれかに鍵が残る。
- 別の店舗の鍵で、商品を送る部品か売上を読む部品が手に入る。
- 店に配る版が試験の環境につながる、または開発用の版が本番につながる。
- 支払い・返金・品の削除のような、使うと決めていない操作を送れる。
- 届いたか分からない更新を「断られた」と返し、L3 が別のキーで送り直して品が 2 つになる。

### 非目的

- 商品の送信（L3）、会計の読取り（L4b）、画面（2 本目）、復元の後の照合（L8）。
- 接続をやめるボタン、別の店舗への切替え、2 つ以上の店舗（45 §45.6）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

設計の正本は [45 レジとの接続](../function-design/45-cmd-register-link.md)。この packet と同じ commit で入れた。

| file（`src-tauri/` から） | 変更 |
|---|---|
| `Cargo.toml`・`Cargo.lock` | 依存 2 か所（下の表） |
| `src/io/secret_store.rs`（新規） | `Secret`、`save`・`load`。Windows の外では memory に持つ |
| `src/io/square_api.rs`（新規） | 宛先、版の定数、`Op`、送り直し、`CallError` |
| `src/io/mod.rs`・`src/biz/mod.rs`・`src/cmd/mod.rs` | 登録の行 |
| `src/biz/register_link.rs`（新規） | `check_key`・`connect`・`current`・`open`、`Link`、`LinkHealth` |
| `src/biz/system_service.rs` | 設定の更新から `register_link` を断る。`register_last_read` の横に並べる |
| `src/cmd/register_link_cmd.rs`（新規） | 3 つの command |
| `src/lib.rs` | command の登録 2 か所と `LinkHealth` の `manage` |
| `../src/lib/bindings.ts` | 生成し直す |

依存（D-030。版を固定する）:

| 依存 | 使い方 | 理由 |
|---|---|---|
| `reqwest` `=0.13.2`、`default-features = false`、`blocking`・`json`。Windows だけ `native-tls` も | HTTPS の通信 | tauri の依存として同じ版が `Cargo.lock` に在る（2026-12-26 に確認）。今は TLS が付いていないので feature を足す。Windows では OS の TLS と証明書を使う。Linux には TLS を付けない。試験は PC の中の偽の Square と平文で話すので要らない |
| `windows-sys` `=0.61.2` に feature `Win32_Security_Credentials` | 資格情報の読み書き | 直接の依存として在る crate の feature を 1 つ足すだけで、`CredWriteW`・`CredReadW`・`CredFree` を呼べる（2026-12-26 に crate の source で確認） |

`Cargo.lock` に増える package の数は `未実測`（この計画では cargo を使っていない）。実装の最初に差分を見て、PR に名前を書く。

退けた手段: `keyring` crate（`windows-sys` で足りる）、`ureq`（同じ役の crate が 2 つになる）、WinHTTP を直に呼ぶ（unsafe が増え、Linux で試せない）、`tauri-plugin-http`（画面から通信できるようになる）、鍵を暗号化した file（自分で守る file が増え、控えに混ざる道ができる）。

文書（owner が方式を選んだ後、計画の review の前に、この branch の別の commit で直す）:

| 文書 | 直す所 |
|---|---|
| `docs/adr/2026-12-18-square-register.md` | D10 の「権限だけに絞る」を「送れる操作をアプリの側で絞る」へ。D10 の「認証の方式は P5 と owner の判断待ち」以下を、決まった方式へ。「本番と試験の別を示す」を「配る版は本番にしかつながらない」へ。Square の挙動の表の OAuth の 4 行、P5 の状態、L1 の開始条件、X9・X81・X84〜X87 の開始条件 |
| `docs/decision-log.md` | 認証の方式の決定を 1 項目。番号は main の最新の次 |
| `docs/function-design/45-cmd-register-link.md` | 「仮」の印を外す |
| `docs/function-design/38-biz-system-service.md`・`docs/db-design/tracking-system-tables.md` | `register_link` を設定の更新から断ること、key の説明 |
| `docs/ARCHITECTURE.md`・`docs/architecture/` の 3 つ | タスク ID の行。「画面と CMD には秘密を渡さない」を「貼るときの 2 回だけ受け取り、返さない」へ |
| `docs/function-design/70-mnt-diagnostic-log.md` | 通信の失敗で残すもの（操作の名・status・code） |

ADR には、main にまだ無い直し（branch `keep/1226-square-adr-sandbox` の `137c64d2`）がある。直す所は重ならないが、先に入った側に合わせて取り込む。

**2 本目（画面）**: 設定の「レジとのつながり」の「Squareにログインする」を、鍵を貼る欄と手順に替え、下絵とアプリの両方をそろえて command につなぐ。画面から command を読む土台が main に入ってから始める。L3 と L4b は 2 本目を待たずに始められる。

## Acceptance Criteria

- `cd src-tauri && cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test` が通る。
- 合成の鍵で「つなぐ → 断られる → 貼り直す → 控えを作る」を通した後、試験の app data の folder の全部の file（DB・WAL・控え・ログ）と、command の応答と失敗の文に、鍵の文字列が無い。
- 記録と違う店舗の鍵では、`check_key`・`connect`・`open` の全部が断り、記録も資格情報の鍵も変わらない。
- 記録だけが在って鍵が無い DB（別の PC に控えを戻した形）で、`current` が `needs_key` を返し、`open` が `NeedsKey` を返す。同じ店舗の鍵を貼ると続けられる。
- release の宛先は本番、開発用の宛先は sandbox だけで、設定と環境変数で変わらない。
- 送れる操作の一覧が、試験に書いた method と path の組と一致する。
- Windows の runner で、資格情報に書いた鍵を読み戻せて、上書きもできる。`windows-observe.yml` は試験が落ちても job が緑になるので、「cargo test: success」の行を読んで確かめる。
- `cargo run --bin generate_bindings` の後の `bindings.ts` の差分が、3 つの command とその型だけ。
- `npm run typecheck` が通る。

## Design Readiness

- 引用する設計正本: 45 の SPEC-LINK-D1〜D6、ADR の SPEC-SQ-D1・D3・D10・D11 と X9・X81・X84〜X87、[43](../function-design/43-cmd-settings-log.md) §43.7、[38](../function-design/38-biz-system-service.md) §38.3、[71](../function-design/71-mnt-backup.md) §71.4。
- 必要な設計成果物: 45 を新規に作った。ADR ほかは Scope の表のとおり、方式が決まってから直す。
- plan にしかない durable な判断: 無い。依存を選んだ理由はこの packet と PR に置く。
- 前提・制約と延期した gap:
  - 公式の文書は、自分のアカウントだけの連携にこの鍵を認める一方、「Partner developers」が店に鍵を求めることを禁じる。店の名義のアプリを店が作り、店の PC にだけ貼る形は前者に当たると読んだ。Square に確かめてはいない。
  - 「Replace」で前の鍵がすぐ止まることは、公式のフォーラムの担当者の回答で、試していない。
- 絶対保証の例外: 鍵を「file に書かない」は、アプリが書く file のことだ。Windows の clipboard の履歴、memory の dump、同じ Windows の利用者で動く別のプログラムからは守れない。
- 判定: **not ready**。owner が方式を選んでいない。PKCE が選ばれたら、SPEC-LINK-D1・D2 と command を作り直す。SPEC-LINK-D3〜D6 と `Link` の形は変わらない。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-LINK-D1 | 45 §45.2 | `register_link.rs`・`register_link_cmd.rs` | `test_req905_link_connects_then_opens_without_pasting_again` | 鍵を作る手順は 2 本目の L3 |
| SPEC-LINK-D2 | 45 §45.2 | `secret_store.rs`、command の型 | `test_req905_link_key_never_reaches_files_or_replies`、`test_req905_secret_debug_is_masked`、`test_req905_credential_round_trip`（Windows だけ） | clipboard と memory は非対象 |
| SPEC-LINK-D3 | 45 §45.2・§45.3 | `register_link.rs`・`system_service.rs` | `test_req905_link_rejects_another_shop`、`test_req905_link_restored_record_without_key`、`test_req905_link_setting_cannot_be_updated` | — |
| SPEC-LINK-D4 | 45 §45.2 | `square_api.rs` | `test_req905_square_host_by_build`、`test_req905_square_does_not_follow_redirect` | — |
| SPEC-LINK-D5 | 45 §45.2 | `square_api.rs` | `test_req905_square_ops_are_listed`、`test_req905_square_retries_then_stops` | L3・L4b が操作を足す |
| SPEC-LINK-D6 | 45 §45.2 | `square_api.rs` | `test_req905_square_errors_split_three_ways` | — |
| 45 §45.4 の `is_current` | 45 §45.4 | `register_link.rs` | `test_req905_link_is_current_after_db_swap` | 同じ店舗の古い控えに戻した場合は L4b |
| 45 §45.5 の command | 45 §45.5 | `register_link_cmd.rs`・`lib.rs` | `test_req905_link_commands_run_over_ipc` | 画面は 2 本目 |
| SPEC-SQ-D1（通信の間に DB を占有しない、共通の名に Square を使わない） | ADR | `register_link.rs` | `test_req905_link_releases_db_while_calling` | 名前は review で見る |
| SPEC-SQ-D10・X85〜X87 | ADR | 上の行の全部 | 上の D2・D3 の行 | X9・X81 は L8、X84 は L4b と 2 本目 |
| D-060 の層の経路 | ARCHITECTURE | CMD → BIZ → IO | 今ある `layer_dependency_rules` | — |
| MNT-01-D1〜D16 | 71 | 変えない。鍵が DB に無いので控えに入らない | D2 の行の試験が控えも見る | 非対象 |

## Test Plan

偽の Square は、試験の中で `std::net::TcpListener` を 1 つ開き、決めた応答を順に返す。届いた要求の header と中身も残す。通信の試験は待ち時間を引数で 0 にする。資格情報の名前は試験ごとに変える。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-LINK-D1 | 起動のたびに貼り直しになる | integration | `test_req905_link_connects_then_opens_without_pasting_again` | `connect` が鍵か記録を書かない |
| SPEC-LINK-D2 | 鍵が file・応答・失敗の文に残る | integration | `test_req905_link_key_never_reaches_files_or_replies` | 記録の JSON、ログ、`CmdError` のどれかに鍵を足す |
| SPEC-LINK-D2 | `{:?}` で鍵が出る | unit | `test_req905_secret_debug_is_masked` | `Secret` か request の型に `derive(Debug)` で中身を出す |
| SPEC-LINK-D2 | Windows で書けない・読めない | unit（Windows） | `test_req905_credential_round_trip` | 種類・長さ・文字の数え方を誤る |
| SPEC-LINK-D3 | 別の店舗の鍵を受け付ける | integration | `test_req905_link_rejects_another_shop` | 記録との比較を外す。記録の店舗が営業中でない場合も通す |
| SPEC-LINK-D3 | 別の PC で前の接続が続いて見える | integration | `test_req905_link_restored_record_without_key` | 鍵が無いことを `Unreachable` か「つながっている」にする |
| SPEC-LINK-D3 | 画面から店舗の記録を書き換える | unit | `test_req905_link_setting_cannot_be_updated` | `upsert_setting` の比較から key を外す |
| SPEC-LINK-D3 | 鍵の保存に失敗したのに記録だけが進む | integration | `test_req905_link_key_save_failure_keeps_record` | `connect` が記録を先に書く |
| SPEC-LINK-D4 | 店の版が試験の環境につながる | unit | `test_req905_square_host_by_build` | 宛先の分け方を逆にする |
| SPEC-LINK-D4 | 鍵が別の宛先へ渡る | integration | `test_req905_square_does_not_follow_redirect` | redirect に従う |
| SPEC-LINK-D5 | 使うと決めていない操作が足される | unit | `test_req905_square_ops_are_listed` | `Op` に 1 つ足して一覧に書かない |
| SPEC-LINK-D5 | すぐあきらめる、または送り続ける | integration | `test_req905_square_retries_then_stops` | 429・503・切断のどれかで送り直さない、400 で送り直す、5 回目を送る、送り直しで中身が変わる |
| SPEC-LINK-D6 | 分からない更新を断られたと返す | unit | `test_req905_square_errors_split_three_ways` | 切断の後の 429、または読めない 200 を `Refused` にする |
| 45 §45.3 | 切れた鍵の知らせが残る・消える | integration | `test_req905_link_health_follows_open` | 401 の後に `needs_key` にならない、貼り直しか次の成功で空に戻らない |
| 45 §45.4 | 復元で別の店舗の DB に替わった後に古い結果を書く | integration | `test_req905_link_is_current_after_db_swap` | `is_current` がいつも真を返す |
| 45 §45.5 | command から呼ぶと panic する | integration | `test_req905_link_commands_run_over_ipc` | `spawn_blocking` を外す |
| SPEC-SQ-D1 | 通信の間、ほかの画面が止まる | integration | `test_req905_link_releases_db_while_calling` | Mutex を持ったまま通信する |

「Would fail if...」の変更は、実装の後に 1 つずつ入れて赤になることを確かめる。

## Recovery

- つなぐ途中で失敗しても、店舗の記録は前のまま残る。初めてなら「まだつないでいない」に、つなぎ直しなら前の店舗のままになる。どちらも、もう一度貼れば続けられる。
- 鍵が漏れた、PC を失った、PC を替えた: Developer Console の「Replace」で新しい鍵を作り、使う PC に貼る。前の鍵は止まる。
- この PR を戻す: command を呼ぶ画面がまだ無いので、revert で足りる。DB の版は変わらず、残った `register_link` の行は誰も読まない。資格情報に残った鍵は、Windows の「資格情報マネージャー」で消せる。

## Data Safety

- 試験の鍵・店舗の番号・店の名は合成の値だけを使う。本物の鍵を repo、PR、試験の出力、CI の secret に置かない。
- CI は Square につながない。sandbox と本番の確かめは owner が流し、鍵はその場で貼る。
- この PR は会計も商品も読まない。店の DB と控えの中身を変えるのは、`app_settings` の 1 行だけ。
