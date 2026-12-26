# Plan Packet: レジとの接続の裏側（鍵の保管・店舗の確かめ・通信の部品）

[Square の ADR](../adr/2026-12-18-square-register.md) の L1 を 2 本に分けた 1 本目。画面につなぐのは 2 本目で、分け方は Scope の終わりに書いた。

## Workflow State

- Risk: R4
- Plan Commit: 2b54f9f2a55ba27681fb4eb041b67187fa6d3634
- Amendments: none

## Risk

Risk: R4

Reason: 店の Square を全部操作できる鍵を受け取って保存する（secret）。通信の crate も直接の依存に足す。DB の表と版は変えない。

## Goal

店の PC のアプリが、店の Square に、店の人の手間を増やさずに、安全につながり続けるようにする。

Goal Invariant:

### 最小完了条件

つなぎ方は、店のアプリの本番の鍵を 1 回貼る形に決まった（owner の決定、repo 外の回答台帳 TD-1932、[D-216](../decision-log.md)）。

鍵を 1 回貼って店舗を確かめると、アプリを閉じても PC を再起動しても、貼り直さずに同じ店舗へつながる。商品を送る処理（L3）と会計を読む処理（L4b）は、確かめ済みの店舗にだけ話す部品を 1 つ受け取る。

### 失敗定義

- DB、バックアップ、設定、診断ログ、操作ログ、画面へ返す値、失敗の文のどれかに鍵が残る。
- つながった後も、コピーの中身に鍵が残っているのに、画面へ知らせない。または、鍵でない物を消す。
- 別の店舗の鍵で、商品を送る部品か売上を読む部品が手に入る。
- 店に配る版が試験の環境につながる、または開発用の版が本番につながる。
- 支払い・返金・品の削除のような、使うと決めていない操作を送れる。
- 届いたか分からない更新を「届いていない」と返し、L3 が別のキーで送り直して品が 2 つになる。

### 非目的

- 商品の送信（L3）、会計の読取り（L4b）、画面（2 本目）、復元の後の照合（L8）。
- ログインの形（PKCE）と、そのための trait・設定・使わない枝。移るときに変わる所は 45 §45.7 に書いた。
- 接続をやめるボタン、別の店舗への切替え、2 つ以上の店舗（45 §45.6）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

設計の正本は [45 レジとの接続](../function-design/45-cmd-register-link.md)。ほかの文書も、この PR の計画の commit で先に直した。

| file（`src-tauri/` から） | 変更 |
|---|---|
| `Cargo.toml`・`Cargo.lock` | 依存 2 か所（下の表） |
| `src/io/clipboard.rs`（新規） | `clear_if_same` |
| `src/io/secret_store.rs`（新規） | `Secret`、`save`・`load`。Windows の外では memory に持つ |
| `src/io/square_api.rs`（新規） | 宛先、版の定数、`Request` と `ALLOWED`、送り直し、`CallError` |
| `src/io/mod.rs`・`src/biz/mod.rs`・`src/cmd/mod.rs` | 登録の行 |
| `src/biz/register_link.rs`（新規） | `check_key`・`connect`・`current`・`open`、`Link`、`LinkState` |
| `src/biz/system_service.rs` | 設定の更新から `register_link` を断る。今ある 2 つの key の配列に足す |
| `src/cmd/register_link_cmd.rs`（新規） | 3 つの command |
| `src/lib.rs` | command の登録 2 か所と `LinkState` の `manage` |
| `../src/lib/bindings.ts` | 生成し直す |
| `tests/design_compliance_test.rs` | 設計書の対応表に、45 と新しい 5 つの module を足す |
| `../docs/function-design/90-traceability.md` | 45 の頭に `> 対応仕様: REQ-905` を足してから、生成し直す |

依存（D-030。版を固定する）:

| 依存 | 使い方 | 理由 |
|---|---|---|
| `reqwest` `=0.13.2`、`default-features = false`、`blocking`・`json`。Windows だけ `native-tls` も | HTTPS の通信 | `Cargo.lock` に同じ版が在るが、tauri が Android と、macOS のほかの Apple の OS だけで使う物だ（2026-12-26 に source で確認）。Windows と Linux では、この crate とその下の crate を今回初めて組み立てる。Windows では OS の TLS と証明書を使う。Linux には TLS を付けない。試験は PC の中の偽の Square と平文で話すので要らない。query は `reqwest::Url` の `query_pairs_mut` で付けるので、feature `query` は足さない |
| `windows-sys` `=0.61.2` に feature `Win32_Security_Credentials`・`Win32_System_DataExchange`・`Win32_System_Memory`・`Win32_System_Ole` | 資格情報の読み書き、コピーの中身の後始末 | 直接の依存として在る crate の feature を足すだけで、`CredWriteW`・`CredReadW`・`CredFree` と、`OpenClipboard`・`GetClipboardData`・`EmptyClipboard`・`GlobalLock` を呼べる。`Win32_System_Ole` は、文字の形式の定数 `CF_UNICODETEXT` だけのために足す。新しい crate は要らない（2026-12-26 に crate の source で確認） |

`Cargo.lock` に増える package の数は `未実測`（この計画では cargo を使っていない）。実装の最初に差分を見て、`Cargo.lock` に増えた名前と、Windows の `cargo tree` に増えた名前を PR に書く。

退けた手段: `keyring` crate（`windows-sys` で足りる）、`ureq`（同じ役の crate が 2 つになる）、WinHTTP を直に呼ぶ（unsafe が増え、Linux で試せない）、`tauri-plugin-http`（画面から通信できるようになる）、`tauri-plugin-clipboard-manager`（依存が増え、比べてから消すまでを 1 続きにできない）、鍵を暗号化した file（自分で守る file が増え、バックアップに混ざる道ができる）。

文書: 45、ADR の D10・P5・L1・X85〜X87 と Square の挙動の表の認証の行、decision-log の D-216、ARCHITECTURE、38 §38.3、70、app_settings の節、[配布の手順書](../msi-distribution-runbook.md)、[初期投入の手順書](../initial-load-runbook.md)、Plans。

**L3a とのつながり**: 商品を送る芯（L3a）が先に main に入る。同じ ADR を直すので、L3a が触る X9・X81 と、その隣の X84 は、この PR では変えていない。L3a が入った後の取込みで、3 行の開始条件の「P5 と認証方式の判断」を「L1（D-216）」に直す。開始条件の言葉だけで、決まりは変わらない。

**2 本目（画面）**: 画面から command を読む土台が main に入ってから始める。L3 と L4b は 2 本目を待たずに始められる。2 本目に渡すこと: 設定の「Squareにログインする」を、鍵を貼る欄（打った字を見せず、つながるか画面を離れたら空にする）と「確かめる」に替え、手順は配布の手順書の「Square につなぐ」とそろえる。コピーの中身を空にするのは `connect_register` がする。`key_left_in_clipboard` が真のときだけ、画面に「別の文字をコピーしてください」と出す。

## Acceptance Criteria

- `cd src-tauri && cargo fmt --check && cargo clippy --all-targets --all-features -- -D warnings && cargo test` が通る。
- 合成の鍵で「つなぐ → 断られる → 貼り直す → バックアップを作る」を通した後、試験の app data の folder の全部の file（DB・WAL・バックアップ）、捕まえたログの行、command の応答と失敗の文に、鍵の文字列が無い（`test_req905_link_key_never_reaches_files_or_replies`）。
- つながった後、コピーの中身が鍵なら空になり、違う文字ならそのまま残る。空にできなければ、つながったまま `key_left_in_clipboard` が真になる。断られたときは、鍵でも残る（`test_req905_link_clears_only_the_pasted_key`）。
- 記録と違う店舗の鍵では、`check_key`・`connect`・`open` の全部が断り、記録も資格情報の鍵も変わらない。
- `connect` の通信の前と後で店舗の記録が替わっていれば、鍵も記録も書かずに断る（`test_req905_link_connect_stops_when_record_changed`）。
- 記録だけが在って鍵が無い DB（別の PC にバックアップを戻した形）で、`current` が `needs_reconnect` を返し、`open` が `NeedsReconnect` を返す。同じ店舗の鍵を貼ると続けられる。
- `LinkState::new(true)` の宛先と資格情報の名前は本番、`new(false)` は sandbox で、試験の build の `default()` は sandbox になる。設定と環境変数で変わらない（`test_req905_square_host_by_build`）。
- 送れる操作（GET か POST と path の組）の一覧が、試験に書いた一覧と一致する。一覧に在る path でも、組が違えば送らない（`test_req905_square_operations_are_listed`）。
- Windows の runner で、資格情報に書いた鍵を読み戻せて、上書きもでき、読み戻した種類と保存の範囲が `CRED_TYPE_GENERIC`・`CRED_PERSIST_LOCAL_MACHINE` で、クリップボードに置いた鍵だけが消える。`windows-observe.yml` は試験が落ちても job が緑になるので、「cargo test: success」の行を読んで確かめる。
- `cargo run --bin generate_bindings` の後の `bindings.ts` の差分が、3 つの command とその型だけ。
- `cargo run --bin generate_traceability -- --check` が通る（設計書の対応表は、1 行目の `cargo test` が見る）。
- `npm run typecheck` が通る。

## Design Readiness

- 引用する設計正本: 45 の SPEC-LINK-D1〜D7 と §45.7、D-216、ADR の SPEC-SQ-D1・D3・D10・D11 と X9・X81・X84〜X87、[43](../function-design/43-cmd-settings-log.md) §43.7、[38](../function-design/38-biz-system-service.md) §38.3、[71](../function-design/71-mnt-backup.md) §71.4。
- 必要な設計成果物: この PR で直した（Scope の「文書」）。
- plan にしかない durable な判断: 無い。方式は D-216、部品の決まりは 45 に在る。依存を選んだ理由はこの packet と PR に置く。
- 前提・制約と延期した gap:
  - 公式の 3 つの文（自分のアカウントだけの連携なら本番で使える、期限が無い、Partner developers は店に鍵を求めてはならない）は、原文の頁で確かめてある。残る不確かさは読み方で、店が自分のアプリを作って自分の PC に貼る形が 3 つ目に当たらない、というのは私たちの読みだ。Square に確かめた答えではない。違うと分かったら、45 §45.7 の道で移る。
  - 「Replace」で前の鍵がすぐ止まることは、公式のフォーラムの担当者の回答で、試していない。
  - 店舗の一覧の欄、でたらめの鍵の 401、期限の欄が無いことは、sandbox で確かめた（2026-12-26）。
- 絶対保証の例外: 鍵を「file に書かない」は、アプリが書く file のことだ。コピーの履歴とほかの PC との共有は、アプリからは消さず、手順書で扱う。memory の dump と、同じ Windows の利用者で動く別のプログラムからは守れない。店の PC はほかの用事にも使われている見込みで（TD-1931）、この残りは owner に見せて決まった。
- 判定: ready。方式が決まり、設計の正本に未解決の問いは無い。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| SPEC-LINK-D1 | 45 §45.2 | `register_link.rs`・`register_link_cmd.rs` | `test_req905_link_connects_then_opens_without_pasting_again` | 鍵を作る手順は 2 本目の L3 |
| SPEC-LINK-D2 | 45 §45.2 | `secret_store.rs`、command の型 | `test_req905_link_key_never_reaches_files_or_replies`、`test_req905_secret_debug_is_masked`、`test_req905_credential_round_trip`（Windows だけ） | memory の dump は非対象 |
| SPEC-LINK-D3 | 45 §45.2・§45.3 | `register_link.rs`・`system_service.rs` | `test_req905_link_rejects_another_shop`、`test_req905_link_connect_stops_when_record_changed`、`test_req905_link_restored_record_without_key`、`test_req905_link_setting_cannot_be_updated`、`test_req905_link_key_save_failure_keeps_record` | 読み直しと書込みを同じ lock の中で続けることは review で見る。店舗の記録が同じ DB への入れ替えは L8 |
| SPEC-LINK-D4 | 45 §45.2・§45.3 | `square_api.rs`・`register_link.rs` | `test_req905_square_host_by_build`、`test_req905_square_does_not_follow_redirect` | — |
| SPEC-LINK-D5 | 45 §45.2 | `square_api.rs` | `test_req905_square_operations_are_listed`、`test_req905_square_retries_then_stops` | L3・L4b が操作を足す |
| SPEC-LINK-D6 | 45 §45.2 | `square_api.rs` | `test_req905_square_errors_split_four_ways` | 前の `call` が届いたかは L3a（37） |
| SPEC-LINK-D7 | 45 §45.2 | `clipboard.rs`・`register_link.rs` | `test_req905_link_clears_only_the_pasted_key`、`test_req905_clipboard_round_trip`（Windows だけ） | 履歴と共有は手順書 |
| 45 §45.7 の乗り換え | 45 §45.7 | code は足さない | — | review で、`Link` の外へ鍵の形が出ていないことを見る |
| 45 §45.3 の `problem` | 45 §45.3 | `register_link.rs` | `test_req905_link_problem_follows_open` | 仕事の途中の 401 は次の `open` まで出ない |
| 45 §45.4 の `is_current` | 45 §45.4 | `register_link.rs` | `test_req905_link_is_current_after_db_swap` | 送る物を選ぶ時に見るのは L3b。同じ店舗の古いバックアップに戻した場合は L4b |
| 45 §45.5 の command | 45 §45.5 | `register_link_cmd.rs`・`lib.rs` | `test_req905_link_commands_run_over_ipc` | 画面は 2 本目 |
| SPEC-SQ-D1（通信の間に DB を占有しない、共通の名に Square を使わない） | ADR | `register_link.rs` | `test_req905_link_releases_db_while_calling` | 名前は review で見る |
| SPEC-SQ-D10・X85〜X87 | ADR | 上の行の全部 | 上の D2・D3 の行 | X9・X81 は L8、X84 は L4b と 2 本目 |
| D-060 の層の経路 | ARCHITECTURE | CMD → BIZ → IO | 今ある `layer_dependency_rules` | — |
| 設計書と module・要件の対応 | 45、90 | `design_compliance_test.rs`・`90-traceability.md` | 今ある `design_compliance_test` と `generate_traceability -- --check` | — |
| MNT-01-D1〜D16 | 71 | 変えない。鍵が DB に無いのでバックアップに入らない | D2 の行の試験がバックアップも見る | 非対象 |

## Test Plan

偽の Square は、試験の中で `std::net::TcpListener` を 1 つ開き、決めた応答を順に返す。届いた要求の header と中身も残す。通信する試験は全部、`LinkState`（45 §45.3）に偽の Square の宛先・試験ごとの資格情報の名前・短い待ち時間を入れて動かす。だから CI は Square へ通信しない。L1 の一覧に POST は無いので、送り直しと失敗の分け方の試験は、一覧の判定の後の処理に合成の POST を渡す。コピーの中身は PC に 1 つなので、`connect` まで進む試験と `clipboard.rs` の試験は、今ある `serial_test` で 1 列にする。鍵の保存と、コピーの後始末の失敗は、Windows の外で使う memory の代わりに、次の 1 回を失敗させる印を試験だけが立てて起こす。

ログの試験は、command が `spawn_blocking` に渡す同期の関数（`CmdError` に直すところまでを含む。45 §45.5）を、`test_tracing::capture` の中で呼ぶ。`capture` は呼んだ thread の行しか集めないので、command から呼ぶと何も集まらないまま通る。先に、断られた回の行（path と 401）が集まっていることを確かめてから、鍵が無いことを見る。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-LINK-D1 | 起動のたびに貼り直しになる | integration | `test_req905_link_connects_then_opens_without_pasting_again` | `connect` が鍵か記録を書かない |
| SPEC-LINK-D2 | 鍵が file・応答・失敗の文に残る | integration | `test_req905_link_key_never_reaches_files_or_replies` | 記録の JSON、ログ、`CmdError` のどれかに鍵を足す。ログの行を捕まえられていない |
| SPEC-LINK-D2 | `{:?}` で鍵が出る | unit | `test_req905_secret_debug_is_masked` | `Secret` か request の型に `derive(Debug)` で中身を出す |
| SPEC-LINK-D2 | Windows で書けない・読めない、次の朝に消えている | unit（Windows） | `test_req905_credential_round_trip` | 種類・長さ・文字の数え方を誤る。保存の範囲を `CRED_PERSIST_SESSION` にする |
| SPEC-LINK-D3 | 別の店舗の鍵を受け付ける | integration | `test_req905_link_rejects_another_shop` | 記録との比較を外す。記録の店舗が営業中でない場合も通す。営業中の店舗が 0 件か、`shop_id` が一覧に無いのに通す。読めない記録を「まだつないでいない」とみなす |
| SPEC-LINK-D3 | 確かめている間に戻したバックアップの記録を書き換える | integration | `test_req905_link_connect_stops_when_record_changed` | 書く前に記録を読み直さない |
| SPEC-LINK-D3 | 別の PC で前の接続が続いて見える | integration | `test_req905_link_restored_record_without_key` | 鍵が無いことを `Unreachable` か「つながっている」にする |
| SPEC-LINK-D3 | 画面から店舗の記録を書き換える | unit | `test_req905_link_setting_cannot_be_updated` | `upsert_setting` の比較から key を外す |
| SPEC-LINK-D3 | 鍵の保存に失敗したのに記録だけが進む | integration | `test_req905_link_key_save_failure_keeps_record` | `connect` が記録を先に書く |
| SPEC-LINK-D4 | 店の版が試験の環境につながる | unit | `test_req905_square_host_by_build` | `new(true)` か `new(false)` の宛先か名前を替える、`default()` の build の見方を逆にする |
| SPEC-LINK-D4 | 鍵が別の宛先へ渡る | integration | `test_req905_square_does_not_follow_redirect` | redirect に従う |
| SPEC-LINK-D5 | 使うと決めていない操作を送れる | unit | `test_req905_square_operations_are_listed` | `ALLOWED` に 1 つ足す、一覧に無い path を送る、`/v2/locations` を POST で送る |
| SPEC-LINK-D5 | すぐあきらめる、または送り続ける | integration | `test_req905_square_retries_then_stops` | 429・503・切断のどれかで送り直さない、400 で送り直す、5 回目を送る、送り直しで中身が変わる、認証か `Square-Version` の header が無い |
| SPEC-LINK-D6 | 届いたか分からない更新を、届いていないと返す | integration | `test_req905_square_errors_split_four_ways` | 送った後の切断に続く 429・401・400・つながらないを `Unanswered` のほかにする、3xx か読めない 200 を `Unanswered` のほかにする、429 だけの失敗を `Unanswered` にする、本文の途中で止まった応答を期限の後も待つ |
| SPEC-LINK-D7 | 鍵がコピーに残る、または関係の無い物を消す | integration | `test_req905_link_clears_only_the_pasted_key` | 比べずに消す、前後の空白で違うとみなす、断られた後にも消す、消せない失敗で `connect` を失敗にする、消せなかったことを返さない |
| SPEC-LINK-D7 | Windows で読めない・消えない | unit（Windows） | `test_req905_clipboard_round_trip` | 文字の形式か、終わりの見方を誤る。閉じ忘れる |
| 45 §45.3 | 切れた鍵の知らせが残る・消える | integration | `test_req905_link_problem_follows_open` | 401 の後に `needs_reconnect` にならない、貼り直しか次の成功で空に戻らない |
| 45 §45.4 | 復元で別の店舗の DB に替わった後に古い結果を書く | integration | `test_req905_link_is_current_after_db_swap` | `is_current` がいつも真を返す |
| 45 §45.5 | command から呼ぶと panic する | integration | `test_req905_link_commands_run_over_ipc` | `spawn_blocking` を外す |
| SPEC-SQ-D1 | 通信の間、ほかの画面が止まる | integration | `test_req905_link_releases_db_while_calling` | Mutex を持ったまま通信する |

「Would fail if...」の変更は、実装の後に 1 つずつ入れて赤になることを確かめる。

## Recovery

- つなぐ途中で失敗しても、店舗の記録は前のまま残る。初めてなら「まだつないでいない」に、つなぎ直しなら前の店舗のままになる。どちらも、もう一度貼れば続けられる。店舗の記録を読めないときだけは、貼り直しでは直らず、DB の失敗として直す。
- 鍵が漏れた、PC を替えた: 配布の手順書の「Square につなぐ」を行う。つなぐたびに鍵を作り直すので、前の鍵は止まる。PC を失ったときは、いちばん先に鍵の作り直しだけを行う。
- 初めてつなぐときに違う店舗を選んだ: 送受信がもう始まっているので、戻さずにアプリを閉じて管理者へ渡す。
- Square がこの鍵の使い方を断った: 45 §45.7 のとおり、鍵を得る所と保管の中身を替える。DB も L3・L4b も変えない。
- この PR を戻す: command を呼ぶ画面がまだ無いので、revert で足りる。DB の版は変わらず、残った `register_link` の行は誰も読まない。資格情報に残った鍵は、Windows の「資格情報マネージャー」で消せる。

## Data Safety

- 試験の鍵・店舗の番号・店の名は合成の値だけを使う。本物の鍵を repo、PR、試験の出力、CI の secret に置かない。
- CI は Square につながない（Test Plan の前書き）。sandbox と本番の確かめは owner が流し、鍵はその場で貼る。
- この PR は会計も商品も読まない。店の DB とバックアップの中身を変えるのは、`app_settings` の 1 行だけ。
