# 画面をつなぐ: 設定から Square の鍵を貼ってつなぎ、今つながっているかが分かる

[Square の ADR](../adr/2026-12-18-square-register.md) の L1 の 2 本目。1 本目（裏側）は `docs/plans/2026-12-26-register-link.md`。

## Workflow State

- Risk: R4
- Plan Commit: cb3b800927bce0acf57e00471f9ac05ab9f1c6db
- Amendments: a1ebd8299d3bff9cd76ecf5f776c663ee42d1a8f

## Risk

Risk: R4

Reason: 店の Square を全部操作できる鍵（secret）を、初めて画面で受け取る。欄の作り方を誤ると、WebView2 の自動入力や画面の属性に鍵が残る。1 本目と同じ理由で、いちばん高い側で見る。DB の形と版・依存は変えない。

## Goal

店の PC で、設定の「レジとの接続」に鍵を貼ると店の Square につながり、つながった・切れた・鍵が古い、が画面で分かるようにする。この計画の「鍵」は、Square の画面の「Access token」のことで、アプリの画面と配布の手順書では「アクセストークン」と書く。

Goal Invariant:

### 最小完了条件

- 初めてのとき、鍵を貼って「確認」を押すと、店の名が出る。「接続する」を押すと「接続しました」に替わり、アプリを開き直しても、貼り直さずにつながっている。
- 設定を開くと、今つながっているか、回線が切れているか、鍵が古いかが、その時に Square に確かめた結果で見える。回線が戻れば、待つか「もう一度試す」を押すと、つながった形に替わる。
- 鍵が古いときは、その場の欄に新しい鍵を貼ると、前と同じ店に、聞かれずにつながる。

### 失敗定義

- 鍵が、画面の文・属性・`sessionStorage`・`localStorage`・`console`・WebView2 の自動入力のどこかに残る。画面を離れた後も、欄に残る。
- つながっていないのに「接続済みです」と言う。確かめる前に言うことを含む。
- 選んでいない店につなぐ。店を見せずに、初めての店につなぐ。
- つなぐ途中にもう一度押せて、片方が失敗と言う。
- コピーに鍵が残ったかもしれないのに、言わない。

### 非目的

- 商品を送ること、会計を読むこと、「今すぐ受け取る」「最後に受け取った」「レジの商品と合わせる」（L3b・L3c・L4b・L5）。「レジへ送り始める」も、L3b の 2 本目が足す。今までどおり、つなぐまで出さない。
- 設定のほかの決まり（文字の大きさ、知らせ、部門、消費税）。
- つながらないことを、ほかの画面で知らせること。ホームをつなぐ PR が、通信しない `get_register_link` を読んで出す。
- 接続をやめる、別の店舗へ替える（45 §45.6）。ログインの形（45 §45.7）。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は main `2c46a180`（#477 まで）か、その後。待つ PR は無い。仕入れ（D-223）が作る 52 の UI-WRITE-D11 も待たず、後から入る側が合わせる（6 節）。どちらでも、この画面の要求は `send` に `quiet` を付けた 1 件のままで、`look`・`what`・`read` は付けない。

画面の決まりは [58](../function-design/58-ui-register-link.md) の UI-LINK-D1〜D3、裏側に足す物は [45](../function-design/45-cmd-register-link.md) §45.3 の `recheck` と §45.5 の `check_register_link`。どちらも、この計画と一緒に書いた。

### 1. 裏側（`src-tauri/` から）

| file | すること |
|---|---|
| `src/biz/register_link.rs` | `recheck` を足す。`open` の、記録を読んだ後の確かめを 1 つの関数に分け、両方で使う。試験 R1〜R3 |
| `src/cmd/register_link_cmd.rs`・`src/lib.rs`（登録 2 か所）・`../src/lib/bindings.ts` | `check_register_link` を足し、生成し直す。今ある IPC の試験と、鍵が残らない試験に、この command を足す |
| `tests/design_compliance_test.rs` | 設計書の対応表に `58-ui-register-link.md` の 1 行を足す。Rust の関数を持たないので、中身は空 |

足りない裏側はこの 1 つだけ。`get_register_link` は、起動の後に 1 度も `open` していないと、鍵が古くても問題なしと返す。`open` を通る製品の code は `read_register_sales` だけで、画面も時計もまだ呼ばない。L3b の 2 本目が入れば時計が 1 分ごとに呼ぶが、回線を直した人や Square で鍵を作り直した人が、開いた時に今の答えを見る役は残る。

### 2. 画面

| file | すること |
|---|---|
| `src/ui/screens/connect.tsx`（足す） | 右の面、開いた時の確かめ、30 秒ごとの確かめ直し、鍵の欄、店舗、つながった後。欄・店・断りの文をまとめて空にする `blank`。`config.tsx` の `Reg`・`Login`・`Check`・`Received`・`regNow` を移して替える。まだ読まない値と操作は、`on("sales")`・`on("link")` のときだけ出す（UI-READ-D4） |
| `src/ui/screens/config.tsx` | まだつないでいない決まりを、一覧に出さない。`cpaint` が、描き直す前に `blank` を呼ぶ。左の「レジとの接続」を押したら、確かめ直す。「設定」は「レジとの接続」を選んだ形で開く。目次の「文字の大きさ」から来たときは、右の面に「まだ使えません」「この設定は準備中です。」。一覧の 1 文を、`linkView` でも描き直す |
| `src/ui/data/config.ts` | `askNow`・`askJoin`。裏側の返事を、画面に出してよい文だけに直す。`connect.tsx` が使う裏側の型も、ここから出す。画面の file が `bindings.ts` を読むと、`port.test.ts` が落ちる。見本の売上のための `reg` は、そのまま残す |
| `src/ui/screens/shell.tsx` | `enter` が `blank` を呼ぶ |
| `src/ui/parts.tsx`・`next.css`・下絵 | 警告の部品 `Notice` と、その見た目。まだ main に無い。使うのは売上（D-241）・ホーム・バックアップの画面も同じで、先に入る PR が足し、後の PR はそれを使う。この PR が先なら、使う「警告」だけを足し、「注意」は足さない。形は、売上の計画の決まり（`docs/UI_TECH_STACK.md` に足す文）に合わせる |
| `src/ui/next.css` | 欄の目のボタンを消す 1 行（UI-LINK-D1） |
| `src/ui/words.ts`（足す） | この PR が足した画面の文（知らせ・失敗・断り・問い・結果・説明）の全部。画面からは名で呼ぶ。ボタンの名・見出し・状態の名は、2 か所以上で使う物だけを置く（repo 外の回答台帳 TD-2132）。main に前から在る画面の文は移さない |
| `src/ui/state.ts` | `live` に `config` を足す。分け目の名 `rules`（設定のうち、まだつないでいない物の全部）を型に足す |

気を付けること（試しで踏んだか、code を読んで分かったこと）:

- 店の版では、`reg.state` を `"on"` にしない。商品と売価の文（`data/price.ts`・`goods.tsx`）が `reg.ok` を見て「レジも変わりました」と言うが、商品はまだ送っていない。今の接続は `connect.tsx` が別に持つ。
- 鍵の欄を持つ間は、`patch` だけで描く。`redraw` は欄を作り直し、貼った鍵が消える。だから `config.tsx` の `press`（終わりに `show` を呼ぶ）を通さない。
- 欄が外れた時（`ref` の後始末）に店を消しても、描き終えた後なので、店が画面に残る。だから `blank` は、描き直す前に呼ぶ。
- `cpaint` は、描く外で一覧の 1 文を呼ぶ。その関数の中で `useKey` を呼ぶと、例外で止まる。
- 「もう一度試す」は、開いた時と同じ確かめの関数を、30 秒の時計が動いている間だけ呼ぶ。時計が止まっているのは、確かめが走っている間だけなので、要求は 2 つにならない。
- 試験で `console` を見るときは、渡した物を `String` と `JSON.stringify` の両方で字にする。後のほうだけだと、`Error` の文に入った鍵を見逃す。

### 3. 検査

| file | すること |
|---|---|
| `src/ui/check/connect.test.ts`（足す） | T1〜T5・T7 |
| `src/ui/check/load.test.ts` | つないでいない画面の試験: 「設定」は開く、「文字の大きさ」は「この設定は準備中です。」、読む command に `check_register_link` が増える（設定と文字の大きさで 1 回ずつ） |
| `src/ui/check/port.test.ts` | command を呼んでよい file に `data/config.ts` を足す。「足した所」の写しに、`next.css` の 1 行を足す |
| `src/ui/check/sample/back.ts` | 見本の裏側に 3 つの command を足す。今の `reg.state` から返す。返事は、続けて `.then` できる形で、その場で返す。`data/config.ts` は `async`・`await` を使わず `.then` でつなぐ。検査の操作は、返事をその場で受ける前提で書いてあるためだ |
| `src/ui/check/mock/`（下絵と `checks/check20.mjs`・`check22.mjs`）・`steps.mjs`・`names.mjs`・`after.mjs`・`tour.mjs`・`kinds.json` | 下の「下絵も直す所」に合わせる。鍵の欄に字を入れる操作を、ログインの代わりに入れる |

下絵も直す所:

| 今の下絵 | 直した後 | 理由 |
|---|---|---|
| 「Squareにログインする」 | 鍵の欄と「確認」。鍵が古いときは「再接続する」 | D-216 |
| 「この店につなぎますか」の表に「使い道　本番」 | 事業者と店舗だけ | 店に配る版は本番にしかつながらない（ADR の D10） |
| 「ちがう店です」 | 無い。「接続後は、店舗を変更できません。店舗が違う場合は、アクセストークンを貼り直してください。」と言う | UI-LINK-D3 |
| つなぎ直すときも、店を見せて聞く | 聞かずにつなぐ | 同じ |
| 「もう一度つなぐ」を押すと、下の帯に「まだつながりません。…」 | 帯に出さない。警告を残したまま確かめ、だめならボタンが戻る。30 秒ごとにも確かめる | UI-LINK-D2 |
| 「レジとつながりません。」「つなぎ直しが必要です。」が赤い字だけ | 警告の部品 | TD-2017 |
| つないだ後、下の帯に「つなぎました。」 | 右の面が「接続しました」に替わる | 下の表の 2 |
| つながっているときに、鍵を貼る道が無い | 「アクセストークンを変更」 | UI-LINK-D2 |

見本では、初めてつなぐと、今までどおり「レジの商品と合わせる」を開く（`on("link")`）。

### 4. 文書

58・45・[配布の手順書](../msi-distribution-runbook.md)の「Square に接続する」・`docs/FUNCTION_DESIGN.md` の索引は、この計画と一緒に直した。残りは実装と同じ commit で直す。

- 45 の「状態」の行を「実装済み」にする。
- `docs/backlog.md` のつなぐ順の表: 順 6 の「足りないもの」から「接続」を外す。順 7 に「つながらないこと・つなぎ直しが要ることの知らせ（`get_register_link` を読む）」を足す。
- `docs/diagrams/current-system.md` の、command を呼ぶ画面に「レジとの接続」を足す。
- `docs/UI_TECH_STACK.md` に、警告の部品の決まりを足す（main にまだ無ければ）。初めの文の後で改行することと、画面の文は、ふつうの業務サービスの定番の言い方で書くこと（owner の決定、repo 外の回答台帳 TD-2128〜2130）も足す。`docs/DOC_STYLE_GUIDE.md` の §7 に、画面の文には当てないと足す。
- `90-traceability.md` を生成し直す（Rust の試験の数が変わる）。

### 5. owner に見せる物

計画の承認を求めるときに、この表のまま見せる。どの行も、店の答えか owner の決定に沿っていて、新しく聞く物は無い。「手順書」は repo に在る管理者向けの文書で、店の人の手元にどう置くかはまだ決まっていないと、1 行で添える。

| 店の場面 | 今の結果 | 直した後の結果 | 店の答え・前の決定 |
|---|---|---|---|
| 1. 初めてレジとつなぐ | 「まだ使えません」 | 「手順書の「Square に接続する」に沿って、Squareでアクセストークンを再発行してコピーし、下の欄に貼り付けてください。」と欄が出る。貼って「確認」。店の名が出たら「接続する」。押すのは 2 回 | ブラウザーからコピーしてアプリに貼る（TD-1931・TD-1932） |
| 2. つながった | 場面が無い | 右の面の題が「接続しました」に替わり、店の名が出る。コピーに鍵が残ったかもしれないときだけ、その下に警告を出す | 打っていた場所を、結果の面に替える形がよい（TD-1906） |
| 3. 違う店の名が出た | 「ちがう店です」を押す（下絵） | 店の名の上に「接続後は、店舗を変更できません。店舗が違う場合は、アクセストークンを貼り直してください。」と出る。貼り直すと、前の店は消える。ボタンは無い | ボタンは置かず、短い文で伝える（TD-2102） |
| 4. 店の回線が切れた日に、設定を開く | 場面が無い | 「レジに接続できません。」「インターネット接続を確認してください。」の警告と「もう一度試す」。押すとすぐに 1 回確かめ、だめなら同じ警告のまま。押さなくても、回線が戻ると、30 秒ほどで「接続済みです」に替わる | もう一度確かめるボタンを置く（TD-2102。名の「もう一度試す」は TD-2128〜2130 の表）。警告だと分かる形にする（TD-2017） |
| 5. 鍵を作り直した後や、パソコンを替えた後に、設定を開く | 場面が無い | 警告「レジとの再接続が必要です。」と、行 1 と同じ案内と欄が出る。新しい鍵を貼って「再接続する」で終わる。同じ店かは聞かない | 前と同じ店だけを受け付ける（D-216、45 の SPEC-LINK-D3） |
| 6. 「設定」を開く | 「まだ使えません」 | 「レジとの接続」だけが出る。目次の「文字の大きさ」は、まだ「まだ使えません」 | 組ごとに順に入れる（D-200） |

### 6. ほかの計画との境

- 仕入れから商品 CSV までの画面の列（写し `keep/1228-b-csv-152ff38d`、main へはまだ）と、同じ file を触る。どちらが先でもよく、後から入るほうが、main を取り込んで合わせる。
  - 重なる file: `src-tauri/src/lib.rs`・`src-tauri/tests/design_compliance_test.rs`・`src/lib/bindings.ts`（生成）、`src/ui/` の `parts.tsx`・`next.css`・`state.ts`・`data/config.ts`・`screens/shell.tsx`、`src/ui/check/` の `load.test.ts`・`port.test.ts`・`sample/back.ts`・`mock/nimotsu-46.html`・`mock/checks/check20.mjs`・`steps.mjs`・`names.mjs`・`after.mjs`・`tour.mjs`・`kinds.json`、`docs/` の `FUNCTION_DESIGN.md`・`backlog.md`・`function-design/90-traceability.md`（生成）。`config.tsx`・`register_link.rs`・`register_link_cmd.rs` は重ならない。
  - 列が先なら、`shell.tsx` の `enter` は替えない。列が足す `Route` の `leave`（画面を離れるときに呼ぶ）へ、`Frame.tsx` で `blank` を渡す。0.5 秒の守りも、列が足す `shared.ts` の `soon` を使う。
- 「アクセストークンを変更」「再接続する」「もう一度試す」の見た目は、D-220 の決まりで選ぶ。
- 「レジへ送り始める」と、送る前の数・「あと○商品」は、L3b の 2 本目（`docs/plans/2026-12-27-square-clock.md`、D-235）が足す。出す場所は、58 の UI-LINK-D2 に空けてある。この PR は、そこに何も出さない。受け取った売上の数は L5 が足す。
- 配布の手順書の「Square に接続する」は、L3b の 2 本目も直す。この計画は、節の名、節の全部の言葉（「つなぐ」を「接続する」、「鍵」を「アクセストークン」）、この節を指す link（配布の手順書の流れ 6 と、初回の導入の手順書）を替える。流れ 6 の鍵の文も、同じ言葉に替える。あちらが替えるのは、節の初めの説明（つなぐだけでは送らず、「レジへ送り始める」を押してから送る）と、後ろの 2 節。どちらが先でも、両方を残す。

## Acceptance Criteria

- AC1: `cargo test`・`npm test` が exit 0 で、R1〜R4 と T1〜T7 を含む。
- AC2: Test Plan に挙げた誤りを 1 通りずつ入れると、当たる試験が、検査の文（`AssertionError`・`panicked at`）で落ちる。メモリの上限・強制終了・時間切れで落ちた物は数えない。
- AC3: `git diff origin/main...HEAD -- src-tauri/src/db src-tauri/capabilities src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock package.json package-lock.json src-tauri/src/io` が空。
- AC4: `bindings.ts` の差が、`checkRegisterLink` の 1 つだけ。`bash scripts/check-command-drift.sh` が exit 0。
- AC5: `cargo fmt --check`・`cargo clippy --all-targets --all-features -- -D warnings`・`cargo check --release`・`npm run typecheck`・`npm run lint`・`npm run format:check`・`npm run build`・`bash scripts/doc-consistency-check.sh`・`cargo run --bin generate_traceability -- --check` が exit 0。
- AC6: 下絵との比べは、操作のたびに違い 0 で、許す違いを増やさない。`rg -n 'reglogin|regno|Squareにログイン|使い道|つなぎ直しが要' src/ui` が何も出さない。
- AC7: owner が L3-1〜L3-4 を見て、結果が `PASS`。
- AC8: Ready の前に、Coordinator が、この PR の HEAD から `overflow.mjs` で書き出した page を Windows の Chrome で流す。`DONE` で、「誤り」の段に、main の結果に無い `#cpane`・`#clist` の行が無い。

## Design Readiness

- 引用する設計正本: 58（この PR で足す）、45 の SPEC-LINK-D1〜D7・§45.3・§45.5・§45.6、ADR の X85・X87、52 の UI-WRITE-D1・D3、50 の UI-READ-D4、D-216・D-200、ADR の D10。
- 必要な設計成果物: updated in this PR。`docs/decision-log.md` には足さない。つなぎ方は D-216、画面の決まりは 58 が持ち、警告の決まりは `docs/UI_TECH_STACK.md` が持つ（D-241 が main に無ければ、番号は引かない）。
- 守りの一覧（repo の外の `guards-*.md`）: レジとの接続に当たる行は無い（`guards-shell.md` の終わりに、裏側がまだ無いと在るだけ）。守りは 45 と、1 本目の審査の裁定から取った。
- 1 本目の審査から受けた物: 店舗の記録を DB に書けなかった場合（R1）、形の違う 2xx（R2）、`connect` が走っている間は押せなくする（UI-LINK-D3、T1）。
- 前提・制約: 窓は 1 つ、店舗は 1 つ。店の PC はほかの用事にも使われている見込みで（TD-1931）、同じ Windows の利用者で動く悪いプログラムからは守れない（D-216 の Guarantee range のまま）。
- 絶対保証の抜け道: 58 の「受け入れる穴」。JavaScript の文字は消した時を選べないので、memory の中の鍵は、つないだ後もしばらく残りうる。45 と同じく、memory の dump は守る範囲に入れない。
- 未実測の前提（L3 で見る）: Windows の資格情報に書いた鍵が、アプリと PC の再起動の後も読めること。コピーの中身が空になること。Windows の TLS で Square と話せること。WebView2 の欄に、目のボタンが出ないこと。Square の sandbox の画面にも「Replace」が在るか。
- まだ確かめられない前提: 本番の、作ったばかりのアプリでも「Replace」を押せるか、前の鍵がすぐ止まるか。店の本番のアカウントで初めてつなぐ時（L13）に見る。止まらなくても、「アクセストークンを変更」で新しい鍵に替えられる。
- 判定: ready。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-LINK-D1、SPEC-LINK-D2・X85 | 58、45 §45.2 | `connect.tsx`・`data/config.ts`・`config.tsx`・`shell.tsx`・`next.css` | T1〜T5（貼った後・待つ間・返事の後に見る）、T6、R4 | L3-1。memory の dump は非対象 |
| UI-LINK-D2、45 §45.3 の `recheck`・`problem` | 58、45 | `connect.tsx`・`register_link.rs` | T3〜T5・T7、R3 | L3-2・L3-3・L3-4 |
| UI-LINK-D3、SPEC-LINK-D1・D3・X87 | 58、45 | `connect.tsx`・`data/config.ts` | T1〜T3。裏側は、今ある `test_req905_link_rejects_another_shop` | L3-1・L3-3 |
| SPEC-LINK-D3（記録を書けない） | 45 §45.3 の `connect` | 変えない | R1 | 非対象（故障を入れる手順は L3 に置かない） |
| SPEC-LINK-D6（読めない成功の応答） | 45 | 変えない | R2 | 非対象 |
| SPEC-LINK-D7 | 45 | `connect.tsx` の `key_left_in_clipboard` | T3。裏側は、今ある `test_req905_link_clears_only_the_pasted_key` | L3-1 |
| 45 §45.5 の command | 45 | `register_link_cmd.rs`・`lib.rs`・`bindings.ts` | R4、`check-command-drift.sh` | — |
| UI-WRITE-D1・D3、CMD-ERR-D1 | 52 | `connect.tsx` | T1・T2 | L3-1 |
| UI-READ-D4、D-200 | 50 | `state.ts`・`config.tsx`・下絵 | T5・T6 | — |
| SPEC-LINK-D4・D5、SPEC-SQ-D1 | 45、ADR | 変えない | 今ある試験 | 非対象 |

除外: UI-WRITE-D11（送る列）は、仕入れの PR が作って試験も持つ。D-207（確認の窓）は、動かす商品の一覧が無いので通らない。

## Test Plan

R は `cargo test`、T1〜T5・T7 は `src/ui/check/connect.test.ts`、T6 は `load.test.ts`・`port.test.ts` と、下絵との比べ。Rust の試験は、1 本目と同じ、試験の中の偽の Square だけを使う。

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| SPEC-LINK-D3 | 店舗を書けなかったのに、つながったと言う。書けていないのにコピーを消す | integration | R1 `test_req905_link_record_save_failure_can_be_retried`。`app_settings` に、`register_link` の書込みだけを断る trigger を置く。初めてと、つなぎ直しの両方で、返事が DB の失敗、記録は前のまま、コピーの中身もそのまま。初めてなら `current` は `None`。trigger を外して同じ鍵でもう一度つなぐと通る | N1・N2 |
| SPEC-LINK-D6 | 形の違う 2xx を「店が無い」と読み、鍵が悪いと案内する | integration | R2 `test_req905_link_misshaped_shops_are_unreachable`。`{"locations":{}}`、`{"locations":[{"name":"店"}]}`、`{"locations":null}`、`"店"` の 200 で、`check_key` と `connect` が `Unreachable`、`open` の後の `problem` が `unreachable`。記録も鍵も変わらない。`{}` だけは 0 件（Square は、無い欄を省く） | N3・N4 |
| 45 §45.3 の `recheck` | 起動の直後に、古い鍵を「問題なし」と言う | integration | R3 `test_req905_link_recheck_asks_square`。起動したばかりの状態で、200・401・503 が順に、問題なし・`needs_reconnect`・`unreachable` になる。記録が無ければ `None`、鍵が無ければ `needs_reconnect` で、どちらも通信しない。鍵が在り、`problem` が空のまま、初めの 1 回の読取りだけを断つと、DB の失敗が返る（`rusqlite::ffi` の `sqlite3_progress_handler`。依存は足さない） | N5・N6・N9 |
| 45 §45.5、SPEC-LINK-D2 | 呼ぶと panic する。確かめずに、覚えている状態を返す。返事に鍵が入る | integration | R4 今ある `test_req905_link_commands_run_over_ipc` と `test_req905_link_key_never_reaches_files_or_replies` に、`check_register_link` と同じ形の command を足し、401 の後に `needs_reconnect` が返ることを見る | N7・N8 |
| UI-LINK-D1・D3 | 選んでいない店につなぐ。待つ間にもう一度押せる。鍵が残る | integration | T1「初めて: 確かめると店が出て、名を見て選んだ店につなぐ」。店舗 2 つ。画面に出た事業者と店舗の名でボタンを選び、その店舗の番号を送ったことを見る | M1・M3・M6・M8・M9・M15・M22・M29・M30・M32・M40・M51 |
| UI-LINK-D1・D3 | 前の鍵の店につなぐ。断られた訳が見えない。失敗が上の帯へ行き、鍵が残る | integration | T2「別の鍵に替えたら、前の鍵の店は消える。断られたら欄の下に出し、同じ鍵でもう一度押せる」。`check_register_key` と、店を選んだ後の `connect_register` の、両方を失敗させる | M4・M5・M10〜M12・M23・M33 |
| UI-LINK-D2・D3、SPEC-LINK-D7 | 鍵が古いのに気づけない。同じ店か聞く。コピーに残ったと言わない。貼り直しに失敗したのに「接続済みです」と並ぶ | integration | T3「鍵が古い: 前と同じ店なら、聞かずにつなぐ。コピーに残れば言う。貼り直す間は、前の状態を言わない」 | M7・M13・M20・M26・M34・M35・M50 |
| UI-LINK-D2 | 回線が戻っても替わらない。左の一覧から戻ると、確かめが止まったまま。見ていないのに通信し続ける。押せる物が無いのに「もう一度お試しください。」と言う。赤い字だけで、警告だと分からない | integration | T4「つながらない間だけ 30 秒ごとに見て、戻ったら替わる」。「商品」と「文字の大きさ」に居る間は見ず、左の「レジとの接続」を押すと見る | M16〜M18・M24・M36・M37・M39・M50 |
| UI-LINK-D2 | 押しても 30 秒待つ。要求が 2 つ走る。だめだった時に警告かボタンが消える。新しい鍵を貼っている途中で、古い返事が欄を消す | integration | T7「「もう一度試す」は、30 秒を待たずに 1 回だけ確かめる。だめなら、同じ警告とボタンに戻る」。ボタンは警告の中に在る。30 秒の確かめが走っている間も、返事の直後（30 秒の確かめが自分で面を替えた時も）も押す。つながった返事で替わる。待つ間に離れて戻る → 「もう一度試す」を押す → 鍵を断られる → 新しい鍵を貼る → 離れる前の成功が届く → 30 秒、の後も、つなぎ直しの警告と貼った鍵が残り、送る物は増えない | M42〜M49・M52・M53 |
| UI-LINK-D1・D2 | 離れた後も欄に鍵が在る。欄だけ空になり、前の鍵の店が残る。遅れた返事で、古い状態に戻る。DB の失敗を、まだつないでいないと言う | integration | T5「開き直す・離れる・探すで、欄と店を始めに戻し、前の返事は使わない」 | M2・M14・M21・M25・M27・M38・M41 |
| UI-READ-D4、D-200 | まだ使えない決まりが出る。下絵と動きがずれる | integration | T6 今ある「つないでいない画面は…」・CSS の写し・command を呼ぶ file の試験と、下絵との比べ | M27、下絵だけかアプリだけを直す |

状態の移り変わり: 開いた直後（確かめる前）→ 5 つの返事（T3〜T5）、送っている間（T1・T3）、断り・失敗・返事なし（T2）、もう一度（T2）、つながった後（T1・T3）、開き直し（T3・T5）、回線の戻り（T4・T7）、貼り直しの途中（T3）、設定の中の行き来（T4・T5）、アプリの開き直し（R3・L3-2）。

裏側に入れる誤り: N1 記録の書込みの失敗を捨てて、つながったと返す。N2 記録を書く前に、コピーを空にする。N3 形の違う応答を、0 件とみなす（`unwrap_or_default`）。N4 店舗の番号に `serde(default)` を付ける。N5 `recheck` が、Square に確かめずに `current` を返す。N6 確かめの失敗（`needs_reconnect`・`unreachable`）を、command の失敗として返す。N7 command の中身が、`recheck` でなく `current` を呼ぶ。N8 失敗の文に、鍵を足す。N9 `recheck` を、`open` の後に `current` を呼ぶ形にする。

製品の `check_register_link` そのものは、IPC の試験を通らない（1 本目の 3 つと同じ。登録の検査が、型の引数の付いた command を受けない）。`off_runtime` に渡す 1 行は review で見て、動くことは L3-2 で見る。

画面に入れる誤り（M19・M28・M31 は、決まりごと消した）: M1 欄を `type="text"` にする。M2 画面を離れても、欄を空にしない。M3 鍵を属性に写す。M4 文字だけの返事を、そのまま出す。M5 例外の中身を出す。M6 続け押しを受ける。M7 前と同じ店でも聞く。M8 初めてでも、聞かずにつなぐ。M9 選んだ店でなく 1 つ目につなぐ、または、画面に出す店の名だけを入れ替える（2 つ）。M10 鍵を打ち替えても、店を残す。M11 断られた訳を出さない。M12 診断ログの番号を出さない。M13 コピーに残ったことを言わない。M14 遅れた返事を使う。M15 つないだ後、状態を替えない。M16 30 秒ごとに見ない。M17 つながっていても見続ける。M18 画面を離れても見続ける。M20 開くたびに確かめない。M21 DB の失敗を、まだつないでいないとする。M22 待つ間に、窓を止めない。M23 失敗を上の帯に出す。M24 つながっていないのに、一覧でつながっていると言う。M25 確かめる途中を、一覧で言わない。M26 Enter を受けない。M27 まだつないでいない決まりを出す。M29 つないだ後も、欄を残す。M30 つながっても、欄を空にしない。M32 返事を待つ間だけ、鍵を属性に写す。M33 最後の `connect_register` の失敗だけを、上の帯に出す、または、要求をオブジェクトのまま `console` に出す（2 つ）。M34 貼り直す間も、右の面で前の状態を言う。M35 同じく、左の一覧で言う。M36 つながらない面に「アクセストークンを変更」を出す。M37 左の「レジとの接続」を押しても、確かめ直さない。M38 面を作り直す前に、欄・店・断りの文を空にしない。M39 開いた時の確かめの失敗に、「もう一度お試しください。」と言う。M40 つないだ直後に「接続済みです。」を重ねる。M41 断りの文だけを残す。M42 「もう一度試す」を出さない。M43 押しても確かめない。M44 確かめが走っている間に押すと、もう 1 つ送る。M45 待つ間も、ボタンを残す。M46 返事の直後の押しを受ける、または、30 秒の確かめの返事の後だけ受ける（2 つ）。M47 押しても、焦点を題へ移さない。M48 だめだった後も「確認中です」のまま、または、待つ間に警告を消す（2 つ）。M49 押した後は、30 秒ごとの確かめをやめる。M50 4 つの警告（つながらない・つなぎ直し・コピーした鍵・状態を読めない）の 1 つを、赤い字だけにする（4 つ）。M51 後から替えられないことを言わない。M52 もう一度つないで鍵を断られても、つながらないままにする。M53 もう一度つないだ時の返事だけ、古くても使う。

### 試しの結果

画面の側だけを、main `2c46a180` の写しの上に作って確かめた（製品の code にはしない。写しは repo の外）。`bindings.ts` の 1 つは手で足した。裏側・下絵・見本の裏側・下絵との比べと、画面の列の上での動きは、試していない。

- 製品の 6 file で +86 −110（`git diff --numstat`。`bindings.ts` を除く）、足した `connect.tsx` が 237 行、`connect.test.ts` が 384 行（`wc -l`）。
- T1〜T5・T7 と、`port.test.ts` の CSS・command の 2 つは通った。`load.test.ts` は、Scope の 3 に書いた 1 つの試験だけが、増えた `check_register_link` の 2 回で落ちた（ほかの 28 件は通った）。
- 画面の誤り 57 通りは、どれも `connect.test.ts` が検査の文（`AssertionError`）で落ちた。

## L3

開発用の Windows で、合成の DB を使い、`npm run tauri dev` を動かして続ける。開発用の build は、Square の試験の環境（sandbox）にだけつながる。使う鍵は、owner の試し用のアカウントの、Developer Console の「Sandbox」の側の物。店の PC と本番の鍵は使わない。鍵は、アプリの伏せ字の欄のほかに貼らない。

始める前に:

- [予行演習の準備と片付け](../msi-distribution-runbook.md#確かめる項目)の「始める前に」のとおり、アプリを全部止め、開発用のデータの folder 2 つを別の名へ退避する。開発用の版も同じ folder の DB を使うので、退避しないと、開発用の DB に試しの店舗が残る。Coordinator が、同じ commit の `src-tauri` の `seed_demo_data` で作った合成の DB を、`%APPDATA%\com.inventory-system.desktop\inventory.db` に置く。
- Windows の「資格情報マネージャー」の「Windows 資格情報」に `InventorySystem/Square/sandbox` が在れば、owner が、消してよい試しの物と確かめてから消す。
- 配布の手順書の「[Square に接続する](../msi-distribution-runbook.md#square-に接続する)」の手順 1（コピーの共有を切る）をする。

終わったら、途中でやめたときも、不合格のときも、同じ節の手順 5・6（コピーの後始末）をしてから、「予行演習の準備と片付け」の「終わった後」のとおりに戻す。

| | 操作 | そのすぐ後に見る物（合格） |
|---|---|---|
| L3-1 初めてつなぐ | 「設定」を押す | 右の面の題が「Squareに接続」で、「Squareのアクセストークン」の欄が在る |
| | Square の画面で Sandbox の Access token をコピーし、欄に貼って「確認」を押す | 欄は黒い丸だけで、字は見えず、欄の右に目の形のボタンが無い。欄の下に「この店舗に接続しますか」と、試し用の事業者と店舗の名が出る |
| | 「接続する」を押す | 右の面の題が「接続しました」に替わり、欄が消える |
| | 「アクセストークンを変更」を押し、空の欄で Ctrl と V を押す。見たら、送らずに「商品」を押す | 欄に何も入らない。前の段で「アクセストークンがクリップボードに残っています。」と出ていたら、入ってもよい |
| L3-2 残る | アプリを閉じ、パソコンを再起動して、アプリの「設定」を開く | 鍵を貼らずに、「接続済みです。」と、同じ事業者と店舗が出る |
| L3-3 鍵が古い | Square の画面で、Sandbox の鍵を作り直す（「Replace」）。アプリで「商品」、「設定」の順に押す | 「レジとの再接続が必要です。」と、鍵の欄が出る |
| | 新しい鍵をコピーして貼り、「再接続する」を押す | 店を聞かれずに、「接続しました」に替わる |
| L3-4 回線が切れる | パソコンの Wi-Fi を切り（LAN なら線を抜き）、「商品」、「設定」の順に押す | 「レジに接続できません。」と「インターネット接続を確認してください。」が出る |
| | Wi-Fi を切ったまま、「もう一度試す」を押す | 「確認中です」の後に、同じ文とボタンが戻る。「確認中です」は、見えないほど短くてもよい |
| | Wi-Fi を戻し、パソコンがつながったのを見てから、「もう一度試す」を押す（もう「接続済みです。」に替わっていたら、それでよい） | 「接続済みです。」に替わる。同じ警告に戻ったら、1 秒待ってもう一度押すと替わる |
| | もう一度 Wi-Fi を切り、「商品」、「設定」の順に押す。「レジに接続できません。」が出たら Wi-Fi を戻し、何も押さずに 1 分待つ | 「接続済みです。」に替わる |

L3-3 で、Sandbox の鍵を作り直すボタンが無ければ、代わりに「資格情報マネージャー」で `InventorySystem/Square/sandbox` を消して、「商品」、「設定」の順に押す。見る物は同じ。どちらでしたかを、結果に書く。

## Recovery

- つなぐのに失敗した: 店舗の記録は前のまま残る。もう一度貼れば続けられる（45 §45.3、R1）。
- 鍵が漏れたかもしれない: 手順書の「Square に接続する」で作り直し、「アクセストークンを変更」か、出てきた欄に貼る。
- 初めてつなぐときに違う店を選んだ: この PR だけの版では、まだ何も送らず、受け取らない。アプリを閉じて、管理者が記録 `register_link` を直す。L3b・L4b が入った後の扱いは、45 §45.6 のまま。
- この PR を戻す: revert で足りる。DB の版も形も変わらない。`register_link` の記録と資格情報の鍵は残るが、読む所が無くなるだけで、もう一度入れればそのまま使える。鍵だけを消したければ、「資格情報マネージャー」で消す。

## Data Safety

- 試験の鍵・店舗・事業者の名は、全部、合成の値。本物の鍵を、repo・PR・試験の出力・CI の secret・報告に置かない。
- CI は Square につながない。L3 で使うのは試験の環境の鍵だけで、owner がその場で貼り、Coordinator にも渡さない。L3 の画面を写すときは、Square の画面を入れない。
- 店の DB で変わるのは、`app_settings` の `register_link` の 1 行だけ。Square の側には、何も書かない（店舗の一覧を読むだけ）。
