# Plan Packet: 右クリックで WebView2 の元のメニューを、文字の欄では切り取り・コピー・貼り付け・すべて選択の 4 項目に絞り、欄の外では出さない

wave に属さない単独の lane。出所は owner の決定（repo 外の回答台帳。原文は台帳にあり、ここは ID と要旨だけ）: TD-905（2026-11-25）右クリックで WebView2 の既定のメニュー（絵文字・パスワードのインポート・元に戻す・切り取り・コピー・貼り付け・プレーンテキストとして貼り付け・すべて選択・書き込み方向・その他のツール・開発者ツールで調査する）が出るのをやめ、文字の欄の中では「切り取り・コピー・貼り付け・すべて選択」だけを出し、欄の外では何も出さない。TD-984（2026-11-30）S1（文字の欄で 4 項目だけ）・S2（欄の外で何も出ない）・S3（メニューが出ている間も選択の色が残る）は右クリックのメニューとしてよくあるもので、それを満たせるのがよい。TD-980・TD-981（自前のメニューで選択が外れて見える件と、既にあるものの振る舞いを真似る方針）。TD-1030（2026-12-03）試しの版（`agent/context-menu-spike` の `e6716330`）で S1〜S3 が Windows の実機で全部 PASS。TD-1031（2026-12-03）この lane を、WebView2 の元のメニューを 4 項目に絞る形（調べの D。`.local/reports/context-menu-prior-art-2026-11-30.md`）で作り直し、自前のメニューと clipboard の plugin を消す。根拠の原則は `docs/design-system/03-philosophy.md` の *Effortless*（コンテキストメニュー等の Windows 慣習を踏襲）。`docs/backlog.md` に項目は無く、この packet が持つ。前の計画（自前の 4 項目のメニュー。この PR が足して main に無い D-171、貼り付けを plugin で読む D-177〈どちらも S3 で消す〉、TD-907・909・952・958 ほか）のうち、D の形で成り立たなくなるものは「振舞いの差」に挙げ、TD-1034〜TD-1039（2026-12-03）で owner が決めた（(a)〜(f) の各項目に ID と要旨）。

## Workflow State

- Risk: R3
- Plan Commit: 6b8c786c218e33c636b33f198bb7f9819441bc96
- Amendments: 1f7b6ac120c841455569b4809120da60089ee2ec, 96528f74a28067d1c8a4a6ef3869fe42f9d099fc

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
全画面の文字の欄の右クリック（operator の業務の流れ）を変える横断の振舞いで、Rust に Windows だけの unsafe な COM の code（`cfg(windows)` の `ContextMenuRequested` の handler）を足し、依存を変える（DEV_WORKFLOW の Risk Tiers: 依存に触れる変更は R3）。依存の変更は、crate の `webview2-com =0.38.2`・`windows-core =0.61.2` を `cfg(windows)` の直の依存にする（どちらも wry の推移の依存として main の `src-tauri/Cargo.lock` にある版で、lock に新しい crate は増えない。`git show origin/main:src-tauri/Cargo.lock` で 2026-12-03 に確かめた）ことと、前の計画で足した npm の `@tauri-apps/plugin-clipboard-manager` と crate の `tauri-plugin-clipboard-manager`・capability の `clipboard-manager:allow-read-text` を消すこと。R4 にしない理由: DB・migration・DTO・bindings・backup・店の実データに触れない。handler は WebView2 のメニューの項目を消すか、メニューを出さないだけで、欄の値には触れない（切り取り・貼り付けは WebView2 の元の命令）。

## Goal

Goal Invariant:

### 最小完了条件

- Windows で、文字の欄の中で右クリック（とメニューキー・Shift+F10）をすると、WebView2 の元のメニューが「切り取り」「コピー」「貼り付け」「すべて選択」の 4 項目だけ（区切り線なし）で出て、選んだ操作がその欄に効き、欄の値（React の state）に入る（S1）。
- Windows で、文字の欄の外（見出し・表・余白・ボタン・確認の窓の本文）で右クリックをしても何も出ない（S2）。
- メニューが出ている間も、欄の選択の色が残る（S3）。「貼り付け」で WebView2 の許可の窓が出ない（TD-952 の窓）。

### 失敗定義

- 欄の中で 5 つ目の項目（開発者ツールで調査する・絵文字・その他のツール・印刷・プレーンテキストとして貼り付け・元に戻す・やり直し等）か区切り線が出る。欄の外で何かのメニューが出る。
- 貼り付け・切り取りの後に、画面の表示は変わったのに state に入らず、保存・検索に古い値が使われる。`maxLength` を超えて入る。
- 「貼り付け」で許可の窓が出る（× で閉じると貼り付けが効かなくなる）。
- handler の登録・処理の失敗が診断ログに残らない（黙って元のメニューに戻る）。

### 非目的

- 欄の外の文字（表・見出し）をメニューでコピーすること（TD-905「欄の外では何も出さない」。Ctrl+C は今のまま効く）。
- 元に戻す・やり直しの項目、項目の横のキーの案内を足すこと（前の O3 = a のまま。WebView2 の元の項目の表示名と横の案内は WebView2 のまま）。
- 項目の表示名・見た目・並び順を変えること（WebView2 の元のまま。並び順は `MenuItems` の順）。
- Windows 以外（開発の Linux の WebKitGTK）のメニューを絞ること（振舞いの差の (e)、TD-1038）。
- 自前の toast で貼り付けの失敗を知らせること（振舞いの差の (c)、TD-1036。L3 で黙って何も入らなければ owner に返す）。
## Scope

S の順に行う。

- S0 main との同期: 実装の最初に `origin/main` を取り込む（今の PR は `docs/decision-log.md` ほか docs の 2 file で main と衝突している。2026-12-03 の Coordinator の観測）。`docs/function-design/90-traceability.md` は手で解かず、取り込んだ後に作り直す（D-098）。
- S1 消すもの（前の計画の機能。消す test は消す機能の test で、既存の test を弱める扱いにしない）:
  - `src/components/layout/TextFieldContextMenu.tsx`（自前のメニュー・`document` の `contextmenu` の listener・貼り付けの toast とその文言）と、その test `src/components/layout/TextFieldContextMenu.test.tsx`（前の T1〜T16・T19・T20・T22〜T25）・`src/components/layout/TextFieldContextMenu.mount.test.ts`（前の T17・T21）。
  - `src/main.tsx` の `TextFieldContextMenu` の import と `<RouterProvider>` の包み（main の形に戻す）。
  - `src/features/backup-restore/BackupRestorePage.tsx` の `movedToTextFieldMenu` と 2 つの `onBlur` の分岐（main の形に戻す）と、`BackupRestorePage.test.tsx` の前の T18（自前のメニューへ focus が移ったときに保存しない test）。元のメニューで blur が出るかは L3-3 で見る（下の Design Readiness）。
  - 依存: npm の `@tauri-apps/plugin-clipboard-manager`（`npm uninstall @tauri-apps/plugin-clipboard-manager`。`package.json`・`package-lock.json`）、crate の `tauri-plugin-clipboard-manager`（`src-tauri/Cargo.toml` の行と `src-tauri/Cargo.lock` の推移の crate）、`src-tauri/src/lib.rs` の `.plugin(tauri_plugin_clipboard_manager::init())` と comment、`src-tauri/capabilities/default.json` の `clipboard-manager:allow-read-text`。
  - `docs/backlog.md` の「右クリックのメニュー（UI-12、D-171）」の行（自前のメニューの受容済みリスクで、消す code の話）。
- S2 足すもの: 新しい module `src-tauri/src/context_menu.rs`（`lib.rs` に `mod context_menu;`。`lib.rs` は大きく、純粋な関数と test を 1 か所に置くため）に、試し `e6716330` と同じ形の handler。
  - `restrict(app: &tauri::App)`（`#[cfg(windows)]`）: `main` の webview の `with_webview` で `controller().CoreWebView2()` を `ICoreWebView2_11` に cast し、`add_ContextMenuRequested` で handler を登録する。`run()` の `.setup` の中で、診断ログの初期化（`mnt::diagnostic_log::init_diagnostics`）の後に `#[cfg(windows)] context_menu::restrict(app);` で呼ぶ。
  - handler: `ContextMenuTarget().IsEditable()` が偽なら `SetHandled(true)`（何も出さない）。真なら `MenuItems` を後ろから見て、`keeps_item` が偽の項目を `RemoveValueAtIndex` で消す。
  - 純粋な関数 `keeps_item(is_separator: bool, name: &str) -> bool`（`#[cfg(any(windows, test))]`。Linux の `cargo test` で回り、Linux の build で dead code にならない）: 区切り線は偽、Name が `cut`・`copy`・`paste`・`selectAll` のどれかと一致すれば真、ほかは偽。綴りは実機の log（`.local/reports/pr309/spike-ctxmenu-log-2026-12-03.txt`）の実測のとおり。
  - log は既存の診断ログ（`tracing`、`docs/function-design/70-mnt-diagnostic-log.md` §70.7）に合わせ、`eprintln!` を使わない: 登録の失敗（`main` の window が無い・`with_webview` の失敗・`ICoreWebView2_11` への cast や登録の失敗）と handler の中の COM の失敗は `tracing::warn!`。項目ごとの Name の log（試しの `[ctxmenu] item`）は残さない（綴りは実測済み）。
  - unsafe の各 block に `// SAFETY:` の 1 行（試しの文のとおり）。`Cargo.toml` の `[target.'cfg(windows)'.dependencies]` に `webview2-com = "=0.38.2"`・`windows-core = "=0.61.2"` と、wry の推移の版に合わせる理由の 1 行の comment。`tauri` を上げるときは 2 つも wry の版に合わせて上げる（`ponytail:` comment に書く）。
- S3 設計正本の直し（実装の前に plan-first）:
  - `docs/decision-log.md` に **D-184**（この packet で予約。番号の根拠は下）: 右クリックのメニューは WebView2 の `ContextMenuRequested` で元のメニューを 4 項目に絞り、欄の外（`IsEditable` が偽）は出さない。Context は TD-952 の許可の窓と TD-980・981・984、試しの S1〜S3 の PASS（TD-1030）と、前の自前のメニュー（この PR の前の版。frontend の `contextmenu` で既定のメニューを止めて自前の 4 項目を出し、貼り付けは `navigator.clipboard.readText()` で読んだが、メニューからの呼出しで許可の窓が出て〈TD-952〉clipboard の plugin で読む形に替えた）が main に入らずに置き換わること。Alternatives は前の自前のメニュー（選択が外れて見え〈TD-980〉、開き直し・focus・許可の窓の手当てが要った）、Tauri の menu API と muda（調べの C。押せない形にできず、貼り付けがキーの合成）、自前のメニュー + `enable_clipboard_access`。Decision に「振舞いの差」の owner の決定（TD-1034〜TD-1039）を書く: 日付・月・時刻の欄は WebView2 が書き込める欄と見てメニューが出ても受け、TD-909（O2 = a、何も出さない）を置き換える。読取り専用・`disabled`・空の欄と、何もコピーしていない・画像だけのときの「貼り付け」の項目は WebView2 の元のメニューに任せる。登録の失敗は診断ログに `warn` を 1 行残すだけで、その起動の間は元のメニューが全部出る（TD-1037）。Windows 以外は元のメニューのまま。touch・pen の長押しは WebView2 に任せる。Revisit は、L3-3 で「貼り付け」が押せて黙って何も入らなかったとき（TD-958 の「その場で知らせる」と合わないので owner に諮る）。この PR が足した D-171・D-177 の節は消す（main に無い決定で、`Superseded by` の写しを作らない。要点は上の Context・Alternatives に畳む）。番号の根拠: 2026-12-03 に WSL の checkout の `refs/remotes/origin/*`（main と open な lane の branch。この sandbox から `git fetch` は 403 で通らず、手元の ref は Coordinator が 2026-12-03 に取ったもの）の `docs/decision-log.md` の `## D-<n>` の見出しの最大が D-182（`agent/return-exchange-per-line`）、packet での予約が D-183（`agent/plu-snapshot-settlement-no`）。実装の S0 の後に `rg -n '^## D-184' docs/decision-log.md` と open な PR の branch で取り直し、使われていれば次の空きに替える。
  - `docs/UI_TECH_STACK.md` §6.13 を D の形に置き換える（UI-CTX-D1 欄の中は元のメニューの 4 項目・欄の外は出さない、UI-CTX-D2 欄かどうかは WebView2 の `IsEditable` で決め、項目の押せる・押せないは WebView2 が決める、UI-CTX-D3 操作は WebView2 の元の命令で、メニューを開いたまま同じ欄の別の位置か別の欄を右クリックすると 1 回でその位置に開き直し、操作は最後に右クリックした欄だけに効く〈TD-974・TD-977。WebView2 の元のメニューで合わなければ操作と結果を owner に返す〉、UI-CTX-D4 キーボードは WebView2 の元のメニュー。前の D2〜D4 の自前の判定・focus・toast・閉じる動きの間の開き直しの手当ての文は消す）。§7.4 の更新履歴は、この PR が足した 2 行（2026-11-26・2026-11-28）を消して D の形の 1 行にする。
  - `docs/function-design/52-ui-shared-layout.md` §52.1 の接続点の `TextFieldContextMenu` の mount の行と、更新履歴の前の行を消す（main の形に戻す。frontend に接続点が無くなる）。`docs/function-design/68-ui-backup-restore.md` の 3（右クリックのメニューへ focus が移ったときに保存しない）を消す。
  - Rust の置き場の記録: `docs/function-design/70-mnt-diagnostic-log.md` は変えない（§70.7 の `tracing::warn!` の方針の中）。`docs/ARCHITECTURE.md` は変えない（webview の設定は `lib.rs` の起動の流れの中で、層の依存を足さない）。
  - `docs/design-system/03-philosophy.md`（*Effortless* の今の文で足りる）・`docs/SCREEN_DESIGN.md` は変えない。
- S4 生成物: `docs/function-design/90-traceability.md` を作り直す（前の T18 を消すので REQ-901 の参照の数が変わる）。bindings は変わらない。

並走の lane と重なる file の所有（Wave Operation の one-writer。実装の S0 の後に `gh pr list` と各 PR の `files` で取り直す）:

| file | この lane の所有 | 重なる lane |
|---|---|---|
| `docs/decision-log.md` | D-184 の節と、この PR が足した D-171・D-177 の節を消すことだけ | open な lane のそれぞれの D の節（D-178〜D-183）。merge の順で両方を残す |
| `docs/UI_TECH_STACK.md` | §6.13 の全体と §7.4 の自分の行（この PR が足した 2 行を 1 行にする） | S0 の後に取り直す |
| `docs/function-design/52-ui-shared-layout.md`・`68-ui-backup-restore.md` | この lane が足した行を消すことだけ | S0 の後に取り直す |
| `src-tauri/src/lib.rs` | `mod context_menu;` と `.setup` の中の 1 行（と plugin の行を消すこと） | S0 の後に取り直す。`run()` の builder・`invoke_handler` の行に触れない |
| `src-tauri/src/context_menu.rs`・`src-tauri/Cargo.toml` の `cfg(windows)` の 2 行 | 全体 | なし |
| `package.json`・`package-lock.json`・`src-tauri/Cargo.lock`・`src-tauri/capabilities/default.json`・`src/main.tsx`・`BackupRestorePage*.tsx` | この lane が足したものを消すことだけ（main の形に戻す） | S0 の後に取り直す |
| `docs/function-design/90-traceability.md` | 生成物 | 手で解かず取り込んだ後に作り直す（D-098） |

Non-scope: 各画面の file、`tauri.conf.json`、`tauri` 本体と wry の版、`src/features/shortcuts/`、`src/features/operation-logs/OperationLogsPage.tsx` の `navigator.clipboard.writeText`（書込みで、この lane の貼り付けと別）。

## 振舞いの差（owner の決定済み）

前の計画（自前のメニュー）から D に替えると、使い手に見える振舞いが次のとおり変わりうる。owner が 2026-12-03 に各項目を決めた（repo 外の回答台帳の ID）。WebView2 の元の振舞いは試しの S1〜S3（TD-1030）のほかは実機で確かめておらず、L3-3 で見る。

- (a) 日付・月・時刻の欄（`type="date"`・`month`・`time` の input。例は入荷日と、バックアップの画面の時刻）。TD-1034: WebView2 が `IsEditable` と見てメニューが出ても受け、出なくても受ける。TD-909（O2 = a、何も出さない）を置き換える（D-184）。
- (b) 読取り専用の欄・灰色（`disabled`）の欄・空の欄。TD-1035: 出る・出ない、押せる・押せないは WebView2 の元のメニューに任せる（前の計画の押せない形・何も出さない形を求めない）。
- (c) 何もコピーしていない・画像だけをコピーした状態の「貼り付け」。TD-1036: WebView2 に任せ、toast は出さない。L3-3 で、項目が灰色（押せない）ならそのまま受ける。押せて黙って何も入らないなら、TD-958 の「その場で知らせる」と合わないので、L3 の結果を owner にもう一度諮り、決まるまで AC6 を閉じない（直すなら Gated Amendment）。
- (d) handler の登録に失敗する（WebView2 Runtime が `ICoreWebView2_11` の要る 1.0.1185.39 より古い、COM の呼出しの失敗）。TD-1037: 診断ログに `warn` を 1 行残すだけで、予備の手当て（`ICoreWebView2Settings` で既定のメニューを止める等）は足さない。その起動の間は元のメニューが全部出る。
- (e) Windows 以外（開発の Linux の `tauri dev`）。TD-1038: handler は `cfg(windows)` だけで、WebKitGTK の元のメニューのまま。
- (f) touch・pen の長押し。TD-1039: WebView2 に任せ、L3 の項目にしない。

## Acceptance Criteria

- AC1: `cd src-tauri && cargo slot test context_menu`（`cargo-slot` が無ければ `cargo test context_menu`）で T1〜T3 が PASS。
- AC2: Test Plan の mutation M1〜M3 を 1 つずつ注入すると、名指しの test で AC1 の command が exit 101、戻すと exit 0。
- AC3: 消したことの確かめ: `rg -n 'TextFieldContextMenu|text-field-context-menu|clipboard-manager|clipboard_manager|movedToTextFieldMenu' src src-tauri/src src-tauri/capabilities src-tauri/Cargo.toml package.json` が 0 件、`rg -n -i 'contextmenu' src` が 0 件（frontend が右クリックを止めない）、`git diff origin/main -- src/main.tsx src-tauri/capabilities/default.json` が空。`src-tauri/Cargo.lock` に main の lock から増えた crate が無い（`git diff origin/main -- src-tauri/Cargo.lock` の `name = ` の行が 0 件）。
- AC4: 既存の frontend の test が全部 PASS（`npx vitest run`）、`npm run typecheck`・`npm run lint`・`npm audit --audit-level=high`・`cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings`・`cargo test`・`cargo run --bin generate_traceability -- --check` が exit 0。Windows の target の compile と `cfg(windows)` の code の test・clippy は、hosted の Windows observe（D-157、`docs/ci.md` の Windows Observe。`windows-latest` の `cargo test` と `cargo clippy --release --all-targets -- -D warnings`）で確かめ、owner に L3 を頼む前に、その head の Windows observe の run で `cargo test` と `cargo clippy --release` の step（`.github/workflows/windows-observe.yml` の `id: test`・`id: clippy`）の outcome がどちらも success であることを確かめる（2 つの step は `continue-on-error: true` で、job は cargo が落ちても success で終わる）（この環境に Windows の target が無い。試しの版は owner の `tauri dev` で通った、TD-1030）。
- AC5: `bash scripts/doc-consistency-check.sh` と `--target plan` が ERROR なし。設計正本の UI-CTX-D1〜D4 と D-184 が S3 の置き場にあり（`rg -n 'UI-CTX-D[1-4]' docs/UI_TECH_STACK.md`、`rg -n '^## D-184' docs/decision-log.md`）、この PR が足した D-171・D-177 が消えている（`rg -n 'D-171|D-177' docs src src-tauri --glob '!docs/plans/2026-11-25-context-menu.md'` が 0 件）。
- AC6: L3-1〜L3-4 が owner の Windows で PASS し、`python3 scripts/pr-gate.py record --kind manual` の記録がある。D-184 と UI_TECH_STACK §6.13 が「振舞いの差」の決定（TD-1034〜TD-1039）のとおり。L3-3 の (c) で「貼り付け」が押せて黙って何も入らなかったときと、L3-2 の開き直し（UI-CTX-D3、TD-974・TD-977）が合わなかったときは、owner がもう一度決めるまで閉じない（manual の PASS を record しない。決まった形を D-184・UI-CTX-D3 に書き、直すなら Gated Amendment）。

## Design Readiness

- 引用する設計正本（節まで）: `docs/design-system/03-philosophy.md` の ⑦ Fluent 2 の *Effortless*、`docs/UI_TECH_STACK.md` §6.5.1（WebView2）・§6.13（置き換える）、`docs/function-design/70-mnt-diagnostic-log.md` §70.7（`tracing` の方針）、AGENTS.md「使い手に押しつけない」、D-030（npm 供給網）。
- 必要な設計成果物: D-184・UI_TECH_STACK §6.13 と §7.4・52 §52.1 と更新履歴・68 の 3・backlog の 1 行を updated in this PR、この PR が足した D-171・D-177 を消す（S3、plan-first）。03-philosophy・SCREEN_DESIGN・ARCHITECTURE・70 は existing sufficient。
- plan にしかない durable な判断の昇格先: 「元のメニューを `ContextMenuRequested` で絞る」「欄かどうかと押せる・押せないは WebView2 が決める」「振舞いの差の owner の決定（TD-1034〜TD-1039。TD-909 の置き換えを含む）」は D-184 と UI-CTX-D1〜D4 へ。
- 確かめた技術の前提:
  - 試しの版 `e6716330` の handler は、Windows の `tauri dev` で compile が通り、S1〜S3 が PASS した（TD-1030）。実機の Name と Kind（`.local/reports/pr309/spike-ctxmenu-log-2026-12-03.txt`、owner が貼った原文）: 元の項目は `inspectElement`・`moreTools`・`print`・`selectAll`・`pasteAndMatchStyle`・`paste`・`copy`・`cut`・`redo`・`undo`・`emoji`・`other` と、Kind 3（区切り線）。`keeps_item` はこの綴りで決める。
  - 依存: `webview2-com` 0.38.2 と `windows-core` 0.61.2 は main の `Cargo.lock` に 1 つずつあり、`webview2-com` 0.38.2 の依存に `windows-core` がある（`git show origin/main:src-tauri/Cargo.lock` で 2026-12-03 に確かめた）。clipboard の plugin を消しても wry の推移の依存として残る。
  - 調べ（`.local/reports/context-menu-prior-art-2026-11-30.md`）: `ICoreWebView2_11` は WebView2 Runtime 1.0.1185.39 以上、`PlatformWebview::controller()` で届く、wry・tauri の公開の設定には無い。
- 未確かめの外の前提と振り分け（Contract Probe は計画の review の前に立てず、どれも Windows の実機でしか見えないので L3 で確かめる。結果が D の形を崩すときは Gated Amendment）:
  - 元のメニューの「貼り付け」で WebView2 の許可の窓（TD-952）が出ないこと → L3-2。見込み: WebView2 の元の命令の貼り付けは、Web の clipboard の API（`navigator.clipboard.readText()`）の許可を通らない（調べの D の行。実機は未確認）。出たら D の形が崩れるので、実装を止めて owner に返す。
  - 元のメニューの切り取り・貼り付けが React の制御された欄の `onChange` に届き、`maxLength` が効くこと → L3-2。見込み: Ctrl+X・Ctrl+V と同じ元の命令で `input` event が出る（未実測）。
  - 元のメニューを開いたまま同じ欄の別の位置・別の欄を右クリックすると 1 回で開き直し、操作が最後に右クリックした欄だけに効くこと（UI-CTX-D3、TD-974・TD-977）→ L3-2。合わなければ操作と結果を owner に返す。
  - `IsEditable` の範囲（日付・月・時刻・読取り専用・`disabled`・数字の欄）→ L3-3（振舞いの差の (a)・(b)）。
  - 元のメニューを開くと欄に blur が出るか（出ると保存日数の欄が打ちかけの値を保存する）→ L3-3。出るなら、main の今の振舞い（Alt+Tab で窓を離れたときと同じ保存）と同じで、直すかは owner が決める。
  - 確認の窓（Radix の Dialog）の中の欄で元のメニューを開いても窓が閉じないこと → L3-3。
- 前提・制約: COM の部分は自動 test で見えず、L3 だけが根拠になる（調べの D の「払うもの」）。純粋な関数と、`run()` から呼ぶことは自動 test で固定する。
- 判定: ready。D の形は試しの S1〜S3 の PASS（TD-1030）と owner の決定（TD-1031）で決まっている。「振舞いの差」は TD-1034〜TD-1039 で決まっている。未確かめの外の前提は上の振り分けのとおり L3 で取る。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-CTX-D1 欄の中は元のメニューの 4 項目・欄の外は出さない | UI_TECH_STACK §6.13（置き換え）、D-184、03-philosophy の *Effortless* | `context_menu.rs` の handler（`IsEditable` が偽で `SetHandled(true)`、真で `keeps_item` が偽の項目を消す） | T1・T2 | L3-1・L3-2 |
| UI-CTX-D2 欄かどうかと押せる・押せないは WebView2 が決める | UI_TECH_STACK §6.13、振舞いの差 (a)・(b)・(c) | 判定を書かない（`IsEditable` と元の項目の状態のまま） | — | L3-3 |
| UI-CTX-D3 操作は WebView2 の元の命令。開いたまま別の位置・別の欄の右クリックは 1 回で開き直し、操作は最後に右クリックした欄だけに効く（TD-974・TD-977） | UI_TECH_STACK §6.13、D-184 | 項目を消すだけで、残す 4 項目と開き直しに触れない | — | L3-2・L3-3 |
| UI-CTX-D4 キーボード・選択の色 | UI_TECH_STACK §6.13 | WebView2 の元のメニュー | — | L3-2 |
| 登録と失敗の記録 | D-184、70 §70.7、振舞いの差 (d) | `run()` の `.setup` の `#[cfg(windows)] context_menu::restrict(app)`、失敗の `tracing::warn!` | T3 | L3-4（診断ログに `warn` が無い） |
| 消す機能（自前のメニュー・clipboard の plugin・capability） | D-184 の Context・Alternatives | S1 | AC3 の `rg`・`git diff` | 非対象 |
| D-184（D-171・D-177 を消す） | decision-log | — | AC5 の `rg` | 非対象（docs） |

隣の契約の sweep: UI-USW-D5（native の window の close。window の作り方に触れないので非対象）、§5.3 のバーコードの入力（右クリックの間に読まない。非対象）、54 のショートカット（Ctrl+/ の listener と干渉しない。非対象）、68 の保存日数・時刻の欄の blur の保存（前の H6 の手当てを消すので L3-3 で見る）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D1 残す項目 | 4 項目のどれかが消える、5 つ目の項目（実測の `inspectElement`・`moreTools`・`print`・`pasteAndMatchStyle`・`redo`・`undo`・`emoji`・`other`）が残る | unit（Rust、`context_menu.rs` の `#[cfg(test)]`。Linux で回る） | T1 `keeps_item_keeps_only_cut_copy_paste_select_all` | 判定を常に真にする（M1）、綴りを変える（`selectall` 等）、1 つを外す |
| D1 区切り線 | 区切り線が残り、4 項目の間に線が出る | unit（Rust） | T2 `keeps_item_drops_separators_even_with_a_kept_name` | 区切り線の判定を外す（M2） |
| 登録 | `run()` から呼ばず、全部の元のメニューが出る | unit（Rust、`context_menu.rs` の `#[cfg(test)]` に置く。`include_str!("lib.rs")` を `rfind(".setup(|app|")` から次の `.invoke_handler(` までに切り、その範囲に `"#[cfg(windows)]\n            context_menu::restrict(app);"` があることと、`/*` が無いことを `contains` で見て、範囲の中で `context_menu::restrict(app);` の位置が `init_diagnostics(` の位置より後であることも見る（S2 の順。前に置くと登録の失敗の `warn` が診断ログに出ない）。test が `lib.rs` の外にあるので test 自身の literal に当たらない。main の `test_startup_spec_sfv_t3_database_init_failure_has_operator_message` の範囲の切り方と同じ形） | T3 `setup_registers_context_menu_restriction_on_windows` | `.setup` の中の `context_menu::restrict(app)` の呼出しか `#[cfg(windows)]` を外す、属性と呼出しをまとめて comment にする、`init_diagnostics` の前へ移す（M3） |
| D1 欄の外・D2・D3・D4 | COM の handler の振舞い | L3（vitest・Linux の `cargo test` では見えない） | L3-1〜L3-4 | `SetHandled` を外す等（L3-1 で FAIL） |

状態の遷移: 右クリック（メニューキー・Shift+F10）→ WebView2 が `ContextMenuRequested` を出す → `IsEditable` が偽なら Handled で何も出ない / 真なら 4 項目に絞った元のメニュー → 項目を選ぶと WebView2 の元の命令が欄に効く / Esc・外の click で閉じる（WebView2 のまま）。handler の中の COM の失敗はその回だけ `warn` を残して、その回の項目は消し残りうる（その回は元のメニューのまま出うる）。登録の失敗は起動の間ずっと元のメニュー（振舞いの差の (d)）。

T1〜T3 には契約 ID の comment を付ける（T1・T2 は `// UI-CTX-D1`、T3 は `// UI-CTX-D1 / D-184（登録）`）。

mutation（実装の run で 1 つずつ注入して red を確かめ、戻す）: M1 `keeps_item` を常に `true` にする → T1。M2 区切り線の判定を外す → T2。M3 `.setup` の `context_menu::restrict(app)` の呼出しを外す形と、`#[cfg(windows)]` と呼出しをまとめて comment にする形（行ごとの `//` と `/* */` の両方）、属性と呼出しを `init_diagnostics` の前へ移す形 → どれも T3。

## L3

Windows の `tauri dev` で L3-1〜L3-3 を見て、配る build（`npm run tauri build` で作った MSI。`cargo build --release` だけの exe は frontend を埋め込まず `http://localhost:1420` を読むので使わない）で L3-4 を 1 度見る。

L3 は入荷の保存とバックアップの画面の保存日数の欄に触れる。開発の build と MSI の両方で、合成の DB（`park` で今の DB を退かした空の DB）と、試験専用の空のバックアップ先で行う（開発の build と MSI は同じ `identifier` で、同じデータの folder を使う）。MSI は `docs/msi-distribution-runbook.md` の「確かめる項目」の「予行演習の準備と片付け」で退避と戻しをする。保存日数の欄の項目（L3-3）は、バックアップの画面で保存先を試験専用の空の folder にしてから行う。

- L3-1（S2）入荷の画面・商品の編集の画面・ショートカット一覧の窓（Ctrl+/、欄の無い窓）/ 欄の外（見出し・表・余白・ボタン・確認の窓の本文）を右クリックし、欄の外に focus があるときにメニューキーと Shift+F10 も押す / どれでも何も出ない。
- L3-2（S1・S3・貼り付け）入荷の画面の商品追加の欄 / 文字を打ち、一部を選んで右クリック → 「コピー」、別の欄で右クリック → 「貼り付け」、「すべて選択」→「切り取り」、欄に focus を置いてメニューキーか Shift+F10 → 矢印・Enter・Esc / メニューは「切り取り」「コピー」「貼り付け」「すべて選択」の 4 つだけで区切り線が無い。メニューが出ている間も選んだ文字の色が残る。「貼り付け」で許可の窓（「クリップボードにコピーされたテキストや画像の参照」ブロック / 許可。TD-952）が出ず、貼り付けた文字が欄に入り、その値で検索・保存が動く（表示だけ変わって古い値で動くことが無い）。「すべて選択」→「切り取り」で欄が空になり、検索・保存も空の値で動く。キーで開いたメニューも同じ 4 つで、矢印・Enter・Esc が効く。メニューを開いたまま同じ欄の別の位置と別の欄（「備考」）を右クリックすると、1 回でその位置にその欄のメニューが開き直り、そこで選んだ操作は最後に右クリックした欄だけに効く（TD-974・TD-977）。合わなければ操作と結果を owner に返す（その場で FAIL にしない）。`maxLength` のある欄（実装の run で `rg -n 'maxLength' src` から 1 つ選び、PR の L3 の台本に名指す）に、長い文字を貼り付けると上限で切れる。観察（合否に数えない）: 貼り付けの後の Ctrl+Z で戻るか、Excel の cell をコピーして貼り付けたときに末尾に空白（改行）が付くか。
- L3-3（振舞いの差の実機の項目）/ 次を右クリックして、出たものを記録する: (a) 日付・月・時刻の欄（入荷日、バックアップの画面の時刻）、(b) 商品の編集の画面の読取り専用の欄・灰色の欄・空の欄、(c) 何もコピーしていない状態（Windows の「設定 → システム → クリップボード → クリア」の後）と、画像だけをコピーした状態での「貼り付け」、入荷の画面の数量の欄で数字を選んで「切り取り」（値と保存が手で消したときと同じ）、確認の窓の中の文字の欄（窓は開いたまま）、バックアップの画面の保存日数の欄で値を打ちかけて右クリック → Esc（打ちかけの値が保存されたか） / 確認の窓が閉じない、数量の欄の切り取りが値と保存に届く、(a)・(b) でメニューが出たときは 4 項目の範囲で区切り線が無い、を PASS の条件にする。(a)・(b) の出る・出ない、押せる・押せないは WebView2 に任せて受ける（TD-1034・TD-1035。handler は `IsEditable` が真の欄すべてに効くので、出たときの中身は L3-2 と同じ）。(c) は「貼り付け」が灰色（押せない）か出なければ受け、押せて黙って何も入らなければ結果を owner に返してもう一度諮る（TD-1036）。保存日数の欄は打ちかけの値が保存されたかを記録し、保存されたら owner に返す（Design Readiness の blur の行）。
- L3-4（配る build）MSI を入れた窓 / L3-1 の欄の外の右クリックを 1 つ、L3-2 の 4 項目の確かめと、コピー → 貼り付け（許可の窓が出ない・値が入る）を 1 度ずつ / 開発の build と同じ。WebView2 Runtime の版（`%LOCALAPPDATA%` でなく、Windows の「設定 → アプリ → インストールされているアプリ」の「Microsoft Edge WebView2 ランタイム」の版）と、診断ログの今日の file に右クリックのメニューの `warn` の行が無いことを記録する。
