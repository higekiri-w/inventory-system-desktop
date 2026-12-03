# Plan Packet: 右クリックで WebView2 の元のメニューを、文字の欄では切り取り・コピー・貼り付け・すべて選択の 4 項目に絞り、欄の外では出さない

wave に属さない単独の lane。出所は owner の決定（repo 外の回答台帳。原文は台帳にあり、ここは ID と要旨だけ）: TD-905（2026-11-25）右クリックで WebView2 の既定のメニュー（絵文字・パスワードのインポート・元に戻す・切り取り・コピー・貼り付け・プレーンテキストとして貼り付け・すべて選択・書き込み方向・その他のツール・開発者ツールで調査する）が出るのをやめ、文字の欄の中では「切り取り・コピー・貼り付け・すべて選択」だけを出し、欄の外では何も出さない。TD-984（2026-11-30）S1（文字の欄で 4 項目だけ）・S2（欄の外で何も出ない）・S3（メニューが出ている間も選択の色が残る）は右クリックのメニューとしてよくあるもので、それを満たせるのがよい。TD-980・TD-981（自前のメニューで選択が外れて見える件と、既にあるものの振る舞いを真似る方針）。TD-1030（2026-12-03）試しの版（`agent/context-menu-spike` の `e6716330`）で S1〜S3 が Windows の実機で全部 PASS。TD-1031（2026-12-03）この lane を、WebView2 の元のメニューを 4 項目に絞る形（調べの D。`.local/reports/context-menu-prior-art-2026-11-30.md`）で作り直し、自前のメニューと clipboard の plugin を消す。根拠の原則は `docs/design-system/03-philosophy.md` の *Effortless*（コンテキストメニュー等の Windows 慣習を踏襲）。`docs/backlog.md` に項目は無く、この packet が持つ。前の計画（自前の 4 項目のメニュー。D-171、貼り付けを plugin で読む D-177、TD-907・909・952・958 ほか）のうち、D の形で成り立たなくなるものは「振舞いの差」に挙げて owner に決めてもらう。

## Workflow State

- Risk: R3
- Plan Commit: 6b8c786c218e33c636b33f198bb7f9819441bc96
- Amendments: 1f7b6ac120c841455569b4809120da60089ee2ec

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
- Windows 以外（開発の Linux の WebKitGTK）のメニューを絞ること（振舞いの差の (e)）。
- 自前の toast で貼り付けの失敗を知らせること（振舞いの差の (c)）。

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
  - `docs/decision-log.md` に **D-184**（この packet で予約。番号の根拠は下）: 右クリックのメニューは WebView2 の `ContextMenuRequested` で元のメニューを 4 項目に絞り、欄の外（`IsEditable` が偽）は出さない。Context は TD-952 の許可の窓と TD-980・981・984、試しの S1〜S3 の PASS（TD-1030）。Alternatives は前の自前のメニュー（D-171・D-177。選択が外れて見え、開き直し・focus・許可の窓の手当てが要った）、Tauri の menu API と muda（調べの C。押せない形にできず、貼り付けがキーの合成）、自前のメニュー + `enable_clipboard_access`。Revisit は「振舞いの差」の owner の決定と L3 の結果に合わせて書く。D-171・D-177 の本文は書き換えず、それぞれに `Superseded by: D-184` の 1 行を足す。番号の根拠: 2026-12-03 に WSL の checkout の `refs/remotes/origin/*`（main と open な lane の branch。この sandbox から `git fetch` は 403 で通らず、手元の ref は Coordinator が 2026-12-03 に取ったもの）の `docs/decision-log.md` の `## D-<n>` の見出しの最大が D-182（`agent/return-exchange-per-line`）、packet での予約が D-183（`agent/plu-snapshot-settlement-no`）。実装の S0 の後に `rg -n '^## D-184' docs/decision-log.md` と open な PR の branch で取り直し、使われていれば次の空きに替える。
  - `docs/UI_TECH_STACK.md` §6.13 を D の形に置き換える（UI-CTX-D1 欄の中は元のメニューの 4 項目・欄の外は出さない、UI-CTX-D2 欄かどうかは WebView2 の `IsEditable` で決め、項目の押せる・押せないは WebView2 が決める、UI-CTX-D3 操作は WebView2 の元の命令、UI-CTX-D4 キーボードは WebView2 の元のメニュー。前の D2〜D4 の自前の判定・focus・toast・開き直しの文は消す）。§7.4 の更新履歴に 1 行。
  - `docs/function-design/52-ui-shared-layout.md` §52.1 の接続点の `TextFieldContextMenu` の mount の行と、更新履歴の前の行を消す（main の形に戻す。frontend に接続点が無くなる）。`docs/function-design/68-ui-backup-restore.md` の 3（右クリックのメニューへ focus が移ったときに保存しない）を消す。
  - Rust の置き場の記録: `docs/function-design/70-mnt-diagnostic-log.md` は変えない（§70.7 の `tracing::warn!` の方針の中）。`docs/ARCHITECTURE.md` は変えない（webview の設定は `lib.rs` の起動の流れの中で、層の依存を足さない）。
  - `docs/design-system/03-philosophy.md`（*Effortless* の今の文で足りる）・`docs/SCREEN_DESIGN.md` は変えない。
- S4 生成物: `docs/function-design/90-traceability.md` を作り直す（前の T18 を消すので REQ-901 の参照の数が変わる）。bindings は変わらない。

並走の lane と重なる file の所有（Wave Operation の one-writer。実装の S0 の後に `gh pr list` と各 PR の `files` で取り直す）:

| file | この lane の所有 | 重なる lane |
|---|---|---|
| `docs/decision-log.md` | D-171・D-177 の節（`Superseded by` の 1 行）と D-184 の節だけ | open な lane のそれぞれの D の節（D-178〜D-183）。merge の順で両方を残す |
| `docs/UI_TECH_STACK.md` | §6.13 の全体と §7.4 の自分の行 | S0 の後に取り直す |
| `docs/function-design/52-ui-shared-layout.md`・`68-ui-backup-restore.md` | この lane が足した行を消すことだけ | S0 の後に取り直す |
| `src-tauri/src/lib.rs` | `mod context_menu;` と `.setup` の中の 1 行（と plugin の行を消すこと） | S0 の後に取り直す。`run()` の builder・`invoke_handler` の行に触れない |
| `src-tauri/src/context_menu.rs`・`src-tauri/Cargo.toml` の `cfg(windows)` の 2 行 | 全体 | なし |
| `package.json`・`package-lock.json`・`src-tauri/Cargo.lock`・`src-tauri/capabilities/default.json`・`src/main.tsx`・`BackupRestorePage*.tsx` | この lane が足したものを消すことだけ（main の形に戻す） | S0 の後に取り直す |
| `docs/function-design/90-traceability.md` | 生成物 | 手で解かず取り込んだ後に作り直す（D-098） |

Non-scope: 各画面の file、`tauri.conf.json`、`tauri` 本体と wry の版、`src/features/shortcuts/`、`src/features/operation-logs/OperationLogsPage.tsx` の `navigator.clipboard.writeText`（書込みで、この lane の貼り付けと別）。

## 振舞いの差（owner の決定待ち）

前の計画（自前のメニュー）から D に替えると、使い手に見える振舞いが次のとおり変わりうる。Coordinator は受けて決めず、owner が選ぶ（AGENTS.md「使い手に押しつけない」、D-175）。WebView2 の元の振舞いは試しの S1〜S3（TD-1030）のほかは実機で確かめておらず、「L3 で見る」と書いたものは推測で決めない。推奨はどれも「D の結果（WebView2 の元の振舞い）を受ける」で、理由は TD-984（よくある右クリックのメニューの振る舞いを満たす）と TD-981（既にあるものの振る舞いを真似る）に沿い、手当ての code を足さないため。L3 で使い手が困る結果が出たら、その項目だけを Gated Amendment で直す。

- (a) 日付・月・時刻の欄（`type="date"`・`month`・`time` の input。例は入荷日と、バックアップの画面の時刻）を右クリックする。前の計画: 文字の欄に含めず、何も出さない（TD-909、O2 = a）。D: WebView2 がその欄を `IsEditable` と見ればメニューが出て（4 項目のうち WebView2 が使えると見たもの）、見なければ何も出ない。どちらになるかは未実測で、L3-3 で見る。推奨: どちらでも D の結果を受ける（日付の欄でコピー・貼り付けが出るのは、よくあるメニューの振る舞いで害が無い）。TD-909 を覆すことになるので owner の決定が要る。
- (b) 読取り専用の欄・灰色（`disabled`）の欄・空の欄を右クリックする。前の計画: 読取り専用は切り取り・貼り付けを押せない形、`disabled` は何も出さない、選択の無い欄は切り取り・コピーを押せない形（前の L3-3）。D: 押せる・押せないは WebView2 の元の項目が決める。読取り専用・`disabled` の欄を WebView2 が `IsEditable` と見なければ何も出ず（読取り専用の欄でコピー・すべて選択も出ない）、空の欄の切り取り・コピーが灰色になるか消えるかは WebView2 しだい。どれも未実測で、L3-3 で見る。推奨: D の結果を受ける（読取り専用の欄の文字は Ctrl+C でコピーできる）。
- (c) 何もコピーしていない・画像だけをコピーした状態で「貼り付け」を選ぶ。前の計画: 「貼り付ける文字がありません。貼り付けたい文字をコピーしてから、もう一度お試しください。」の toast を出し、欄を変えない（TD-958）。D: WebView2 の元の「貼り付け」なので toast は出せない。項目が灰色になるか、押しても何も入らないかは WebView2 しだいで、未実測（L3-3 で見る）。推奨: D の結果を受ける（灰色なら、その場で押せないと分かる）。押せて黙って何も入らない形なら、TD-958 の「その場で知らせる」と合わないので、L3 の結果を見て owner がもう一度決める。
- (d) handler の登録に失敗する（店の PC の WebView2 Runtime が `ICoreWebView2_11` の要る 1.0.1185.39 より古い、COM の呼出しの失敗）。前の計画: frontend の listener なので起きない。D: その起動の間は WebView2 の元のメニューが全部（開発者ツールで調査する・印刷を含む）出て、診断ログに `warn` が 1 行残る。推奨: log だけで済ませる（WebView2 Runtime は Windows で自動で更新され、1.0.1185.39 は 2022 年の版で、店の PC の版は L3-4 で記録する。全部止める予備の手当て〈`ICoreWebView2Settings` で既定のメニューを止める〉は起きる見込みの低い場面のための code になる）。
- (e) Windows 以外（開発の Linux の `tauri dev`）で右クリックする。前の計画: どの OS でも自前の 4 項目。D: handler は `cfg(windows)` だけなので、WebKitGTK の元のメニューが全部出る。推奨: そのままにする（店は Windows だけで、開発の画面の違いは使い手に見えない）。
- (f) touch・pen の長押し。前の計画: 何も出さない（前の T16）。D: WebView2 が長押しで `ContextMenuRequested` を出せば、欄の中は 4 項目、欄の外は何も出ない。未実測で、店で touch を使う根拠も無いので L3 の項目にしない。推奨: D の結果を受ける。

## Acceptance Criteria

- AC1: `cd src-tauri && cargo slot test context_menu`（`cargo-slot` が無ければ `cargo test context_menu`）で T1〜T3 が PASS。
- AC2: Test Plan の mutation M1〜M3 を 1 つずつ注入すると、名指しの test で AC1 の command が exit 101、戻すと exit 0。
- AC3: 消したことの確かめ: `rg -n 'TextFieldContextMenu|text-field-context-menu|clipboard-manager|clipboard_manager|movedToTextFieldMenu' src src-tauri/src src-tauri/capabilities src-tauri/Cargo.toml package.json` が 0 件、`rg -n -i 'contextmenu' src` が 0 件（frontend が右クリックを止めない）、`git diff origin/main -- src/main.tsx src-tauri/capabilities/default.json` が空。`src-tauri/Cargo.lock` に main の lock から増えた crate が無い（`git diff origin/main -- src-tauri/Cargo.lock` の `name = ` の行が 0 件）。
- AC4: 既存の frontend の test が全部 PASS（`npx vitest run`）、`npm run typecheck`・`npm run lint`・`npm audit --audit-level=high`・`cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings`・`cargo test`・`cargo run --bin generate_traceability -- --check` が exit 0。Windows の target の compile は L3 の `tauri dev`・`tauri build` で確かめる（この環境に Windows の target が無い。試しの版は owner の `tauri dev` で通った、TD-1030）。
- AC5: `bash scripts/doc-consistency-check.sh` と `--target plan` が ERROR なし。設計正本の UI-CTX-D1〜D4 と D-184 が S3 の置き場にあり（`rg -n 'UI-CTX-D[1-4]' docs/UI_TECH_STACK.md`、`rg -n '^## D-184' docs/decision-log.md`）、D-171・D-177 に `Superseded by: D-184` がある。
- AC6: L3-1〜L3-4 が owner の Windows で PASS し、`python3 scripts/pr-gate.py record --kind manual` の記録がある。「振舞いの差」の (a)〜(f) に owner の決定があり、D-184 と UI_TECH_STACK §6.13 がその決定のとおり。

## Design Readiness

- 引用する設計正本（節まで）: `docs/design-system/03-philosophy.md` の ⑦ Fluent 2 の *Effortless*、`docs/UI_TECH_STACK.md` §6.5.1（WebView2）・§6.13（置き換える）、`docs/function-design/70-mnt-diagnostic-log.md` §70.7（`tracing` の方針）、AGENTS.md「使い手に押しつけない」、D-030（npm 供給網）、D-171・D-177（置き換える）。
- 必要な設計成果物: D-184・UI_TECH_STACK §6.13 と §7.4・52 §52.1 と更新履歴・68 の 3・backlog の 1 行を updated in this PR（S3、plan-first）。03-philosophy・SCREEN_DESIGN・ARCHITECTURE・70 は existing sufficient。
- plan にしかない durable な判断の昇格先: 「元のメニューを `ContextMenuRequested` で絞る」「欄かどうかと押せる・押せないは WebView2 が決める」「振舞いの差の owner の決定」は D-184 と UI-CTX-D1〜D4 へ。
- 確かめた技術の前提:
  - 試しの版 `e6716330` の handler は、Windows の `tauri dev` で compile が通り、S1〜S3 が PASS した（TD-1030）。実機の Name と Kind（`.local/reports/pr309/spike-ctxmenu-log-2026-12-03.txt`、owner が貼った原文）: 元の項目は `inspectElement`・`moreTools`・`print`・`selectAll`・`pasteAndMatchStyle`・`paste`・`copy`・`cut`・`redo`・`undo`・`emoji`・`other` と、Kind 3（区切り線）。`keeps_item` はこの綴りで決める。
  - 依存: `webview2-com` 0.38.2 と `windows-core` 0.61.2 は main の `Cargo.lock` に 1 つずつあり、`webview2-com` 0.38.2 の依存に `windows-core` がある（`git show origin/main:src-tauri/Cargo.lock` で 2026-12-03 に確かめた）。clipboard の plugin を消しても wry の推移の依存として残る。
  - 調べ（`.local/reports/context-menu-prior-art-2026-11-30.md`）: `ICoreWebView2_11` は WebView2 Runtime 1.0.1185.39 以上、`PlatformWebview::controller()` で届く、wry・tauri の公開の設定には無い。
- 未確かめの外の前提と振り分け（Contract Probe は計画の review の前に立てず、どれも Windows の実機でしか見えないので L3 で確かめる。結果が D の形を崩すときは Gated Amendment）:
  - 元のメニューの「貼り付け」で WebView2 の許可の窓（TD-952）が出ないこと → L3-2。見込み: WebView2 の元の命令の貼り付けは、Web の clipboard の API（`navigator.clipboard.readText()`）の許可を通らない（調べの D の行。実機は未確認）。出たら D の形が崩れるので、実装を止めて owner に返す。
  - 元のメニューの切り取り・貼り付けが React の制御された欄の `onChange` に届き、`maxLength` が効くこと → L3-2。見込み: Ctrl+X・Ctrl+V と同じ元の命令で `input` event が出る（未実測）。
  - `IsEditable` の範囲（日付・月・時刻・読取り専用・`disabled`・数字の欄）→ L3-3（振舞いの差の (a)・(b)）。
  - 元のメニューを開くと欄に blur が出るか（出ると保存日数の欄が打ちかけの値を保存する）→ L3-3。出るなら、main の今の振舞い（Alt+Tab で窓を離れたときと同じ保存）と同じで、直すかは owner が決める。
  - 確認の窓（Radix の Dialog）の中の欄で元のメニューを開いても窓が閉じないこと → L3-3。
- 前提・制約: COM の部分は自動 test で見えず、L3 だけが根拠になる（調べの D の「払うもの」）。純粋な関数と、`run()` から呼ぶことは自動 test で固定する。
- 判定: ready。D の形は試しの S1〜S3 の PASS（TD-1030）と owner の決定（TD-1031）で決まっている。未確かめの外の前提は上の振り分けのとおり L3 で取り、「振舞いの差」の owner の決定は実装の S3 の前に要る（D-184 と UI-CTX-D1〜D4 の文がそれで決まる）。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| UI-CTX-D1 欄の中は元のメニューの 4 項目・欄の外は出さない | UI_TECH_STACK §6.13（置き換え）、D-184、03-philosophy の *Effortless* | `context_menu.rs` の handler（`IsEditable` が偽で `SetHandled(true)`、真で `keeps_item` が偽の項目を消す） | T1・T2 | L3-1・L3-2 |
| UI-CTX-D2 欄かどうかと押せる・押せないは WebView2 が決める | UI_TECH_STACK §6.13、振舞いの差 (a)・(b)・(c) | 判定を書かない（`IsEditable` と元の項目の状態のまま） | — | L3-3 |
| UI-CTX-D3 操作は WebView2 の元の命令 | UI_TECH_STACK §6.13、D-184 | 項目を消すだけで、残す 4 項目に触れない | — | L3-2・L3-3 |
| UI-CTX-D4 キーボード・選択の色 | UI_TECH_STACK §6.13 | WebView2 の元のメニュー | — | L3-2 |
| 登録と失敗の記録 | D-184、70 §70.7、振舞いの差 (d) | `run()` の `.setup` の `#[cfg(windows)] context_menu::restrict(app)`、失敗の `tracing::warn!` | T3 | L3-4（診断ログに `warn` が無い） |
| 消す機能（自前のメニュー・clipboard の plugin・capability） | D-171・D-177（`Superseded by: D-184`） | S1 | AC3 の `rg`・`git diff` | 非対象 |
| D-184・D-171・D-177 | decision-log | — | — | 非対象（docs） |

隣の契約の sweep: UI-USW-D5（native の window の close。window の作り方に触れないので非対象）、§5.3 のバーコードの入力（右クリックの間に読まない。非対象）、54 のショートカット（Ctrl+/ の listener と干渉しない。非対象）、68 の保存日数・時刻の欄の blur の保存（前の H6 の手当てを消すので L3-3 で見る）。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D1 残す項目 | 4 項目のどれかが消える、5 つ目の項目（実測の `inspectElement`・`moreTools`・`print`・`pasteAndMatchStyle`・`redo`・`undo`・`emoji`・`other`）が残る | unit（Rust、`context_menu.rs` の `#[cfg(test)]`。Linux で回る） | T1 `keeps_item_keeps_only_cut_copy_paste_select_all` | 判定を常に真にする（M1）、綴りを変える（`selectall` 等）、1 つを外す |
| D1 区切り線 | 区切り線が残り、4 項目の間に線が出る | unit（Rust） | T2 `keeps_item_drops_separators_even_with_a_kept_name` | 区切り線の判定を外す（M2） |
| 登録 | `run()` から呼ばず、全部の元のメニューが出る | unit（Rust、`lib.rs` の source の検査。`lib.rs` の今の `source.find(".setup(|app|")` の test と同じ形） | T3 `setup_registers_context_menu_restriction_on_windows` | `.setup` の中の `context_menu::restrict(app)` の呼出しか `#[cfg(windows)]` を外す・comment にする（M3） |
| D1 欄の外・D2・D3・D4 | COM の handler の振舞い | L3（vitest・Linux の `cargo test` では見えない） | L3-1〜L3-4 | `SetHandled` を外す等（L3-1 で FAIL） |

状態の遷移: 右クリック（メニューキー・Shift+F10）→ WebView2 が `ContextMenuRequested` を出す → `IsEditable` が偽なら Handled で何も出ない / 真なら 4 項目に絞った元のメニュー → 項目を選ぶと WebView2 の元の命令が欄に効く / Esc・外の click で閉じる（WebView2 のまま）。handler の中の COM の失敗はその回だけ `warn` を残して、その回の項目は消し残りうる（その回は元のメニューのまま出うる）。登録の失敗は起動の間ずっと元のメニュー（振舞いの差の (d)）。

mutation（実装の run で 1 つずつ注入して red を確かめ、戻す）: M1 `keeps_item` を常に `true` にする → T1。M2 区切り線の判定を外す → T2。M3 `.setup` の `context_menu::restrict(app)` の呼出しを外す → T3。

## L3

Windows の `tauri dev` で L3-1〜L3-3 を見て、配る build（`npm run tauri build` で作った MSI。`cargo build --release` だけの exe は frontend を埋め込まず `http://localhost:1420` を読むので使わない）で L3-4 を 1 度見る。

- L3-1（S2）入荷の画面・商品の編集の画面・ショートカット一覧の窓（Ctrl+/、欄の無い窓）/ 欄の外（見出し・表・余白・ボタン・確認の窓の本文）を右クリックし、欄の外に focus があるときにメニューキーと Shift+F10 も押す / どれでも何も出ない。
- L3-2（S1・S3・貼り付け）入荷の画面の商品追加の欄 / 文字を打ち、一部を選んで右クリック → 「コピー」、別の欄で右クリック → 「貼り付け」、「すべて選択」→「切り取り」、欄に focus を置いてメニューキーか Shift+F10 → 矢印・Enter・Esc / メニューは「切り取り」「コピー」「貼り付け」「すべて選択」の 4 つだけで区切り線が無い。メニューが出ている間も選んだ文字の色が残る。「貼り付け」で許可の窓（「クリップボードにコピーされたテキストや画像の参照」ブロック / 許可。TD-952）が出ず、貼り付けた文字が欄に入り、その値で検索・保存が動く（表示だけ変わって古い値で動くことが無い）。「すべて選択」→「切り取り」で欄が空になり、検索・保存も空の値で動く。キーで開いたメニューも同じ 4 つで、矢印・Enter・Esc が効く。`maxLength` のある欄（実装の run で `rg -n 'maxLength' src` から 1 つ選び、PR の L3 の台本に名指す）に、長い文字を貼り付けると上限で切れる。観察（合否に数えない）: 貼り付けの後の Ctrl+Z で戻るか、Excel の cell をコピーして貼り付けたときに末尾に空白（改行）が付くか。
- L3-3（振舞いの差の実機の項目）/ 次を右クリックして、出たものを記録する: (a) 日付・月・時刻の欄（入荷日、バックアップの画面の時刻）、(b) 商品の編集の画面の読取り専用の欄・灰色の欄・空の欄、(c) 何もコピーしていない状態（Windows の「設定 → システム → クリップボード → クリア」の後）と、画像だけをコピーした状態での「貼り付け」、入荷の画面の数量の欄で数字を選んで「切り取り」（値と保存が手で消したときと同じ）、確認の窓の中の文字の欄（窓は開いたまま）、バックアップの画面の保存日数の欄で値を打ちかけて右クリック → Esc（打ちかけの値が保存されたか） / 確認の窓が閉じない、数量の欄の切り取りが値と保存に届く、を PASS の条件にし、(a)〜(c) と保存日数の欄は出た結果を owner の「振舞いの差」の決定と照らす（決定と違えば FAIL）。
- L3-4（配る build）MSI を入れた窓 / L3-1 の欄の外の右クリックを 1 つ、L3-2 の 4 項目の確かめと、コピー → 貼り付け（許可の窓が出ない・値が入る）を 1 度ずつ / 開発の build と同じ。WebView2 Runtime の版（`%LOCALAPPDATA%` でなく、Windows の「設定 → アプリ → インストールされているアプリ」の「Microsoft Edge WebView2 ランタイム」の版）と、診断ログの今日の file に右クリックのメニューの `warn` の行が無いことを記録する。
