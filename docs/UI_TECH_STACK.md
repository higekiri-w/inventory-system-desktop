# 画面の技術

> **親文書**: [ARCHITECTURE.md](ARCHITECTURE.md)

画面は、下絵 46 を React と TypeScript に移したもの（`src/ui/`）。見た目・言葉・操作の順は `src/ui/next.css` と画面の code が持ち、下絵と同じに動くかは `src/ui/check/port.test.ts` が確かめる。画面を足すときは、`src/ui/Frame.tsx` の表に書く。欄・ボタン・覚える変数を足すときは `src/ui/check/kinds.json` にも書き、足し忘れは `parts.test.ts` が止める。右の枠の幅は、`src/ui/fit.ts` が、この PC の localStorage の `inventory.paneWidth.v1` にだけ覚える（[D-208](decision-log.md)）。見た目を変える PR は、その HEAD から `src/ui/check/overflow.mjs` で書き出した page を Windows の Chrome で開き、欠け・重なり・はみ出しを見る（CI では流さない）。押す字・足すボタン・字の大きさの決まりは [D-220](decision-log.md) で、消す・やめるボタンには `drop` を付ける。画面の書体は同梱の Noto Sans JP（[D-251](decision-log.md)）で、file と作り方は [`src/ui/fonts/`](../src/ui/fonts/README.md) に在る。部品の library・CSS の道具・画面の道筋の library は使わない（[D-200](decision-log.md)）。command は `src/lib/bindings.ts` に生成された関数から呼び、名を文字列で書いて直に呼ばない。command を呼ぶのは `src/ui/data/` だけ（[50](function-design/50-ui-read.md)）。

店の人がすることの在る知らせは、`src/ui/parts.tsx` の `Notice` で、**警告**だと分かる形にする（赤い枠、丸の「!」、1 行目に起きたことの 1 文を赤い太字で、次の行にすること。語の途中では折らない。印は「警告」と読み上げる）。同じ文を 2 か所に出さず、直す道が在れば、その中にボタンを置く。中のボタンの class は `undo` にする（`main` の形は、`.ask` の外では当たらない）。

画面の文は、ふつうの業務サービスの定番の言い方で書き、独自の言い方を作らない（例: 確認してください・再接続・応答がありません。owner の決定、repo 外の回答台帳 TD-2128〜2130）。1 行目に起きたこと、2 行目にすることを書く。画面に出す文（知らせ・失敗・断り・問い・結果・説明）は、1 つの画面でしか使わない物も `src/ui/words.ts` に集め、画面からは名で呼ぶ。ボタンの名・見出し・状態の名は、2 か所以上で使う物だけを集め、数や名が入る文は引数を取る関数にする（同 TD-2132。前から在る画面の文は、まだ移していない）。[DOC_STYLE_GUIDE](DOC_STYLE_GUIDE.md) の §7 は文書と返答の決まりで、画面の文には当てない。

### 6.9 環境変数設計（.env / VITE_ prefix 公開性）

#### セキュリティ前提

- **Vite `VITE_` prefix 変数はクライアントサイド JS バンドルに平文で埋め込まれる**。bundled output を開けば誰でも読める = **公開情報扱い必須**
- **Tauri デスクトップ配布 binary は逆アセンブル可能**。frontend 側に真の秘密は原理的に置けない
- **秘密情報が必要になった場合**（将来のバックアップ暗号化鍵 / クラウド同期等）は Rust 側 OS keychain (keyring crate) 経由が原則。frontend env には絶対に置かない
- D-194 の認証情報は Rust から OS の資格情報保管機能を使う。設定・DB・控え・ログ・例外文に残さない。店舗が違うときは送受信を止める。認証が切れてもローカルの入庫・計数・照会を止めない。

#### ファイル構成

| ファイル | git 管理 | 用途 | 値の性質 |
|---------|---------|------|---------|
| `.env.example` | commit | 変数一覧テンプレート、ヘッダコメントに公開性原則明記 | 値なし |
| `.env.development` | commit | dev 時デフォルト（`VITE_DEBUG=true`） | 公開可能値のみ |
| `.env.test` | commit | テスト時デフォルト（両方 false） | 公開可能値のみ |
| `.env.production` | commit | 本番ビルド時デフォルト（両方 false 強制） | 公開可能値のみ |
| `.env` | **gitignore** | 個人機固有上書き | 何でも書ける |
| `.env.local` / `.env.*.local` | **gitignore** | 環境別個人機上書き | 同上 |

Vite の読み込み順序は `.env` → `.env.{mode}` → `.env.{mode}.local` → `.env.local`（後勝ち）。

#### 命名規約

- `VITE_DEBUG` と `VITE_MOCK_MODE` は本番で有効化を禁止する予約名。現在のアプリはどちらも読まない。環境変数による IPC のモック切替は行わない。

**禁止命名**:

- `VITE_*_SECRET` / `VITE_*_KEY` / `VITE_*_TOKEN` / `VITE_*_PASSWORD` — バンドル公開されるため原理的にアウト

#### 型定義と値の判定

- 型定義: `src/vite-env.d.ts` に `ImportMetaEnv` interface を拡張
- `VITE_*` の文字列を真偽値として使う場合は **厳格 equality**（`=== 'true'`）で評価し、`'1'` / `'yes'` / 空文字等での意図しない true 判定を防ぐ

#### CI 静的検査

`scripts/check-env-safety.sh` を CI frontend job + pre-push hook に統合:

1. `.env.production` に `VITE_DEBUG=true` / `VITE_MOCK_MODE=true` が無いか（quote / case / trailing comment の bypass 経路に対応。本番で devtools / mock が動く事故防止）
2. `.env.{development,test,production}` の `VITE_*` 変数名に `SECRET` / `TOKEN` / `KEY` / `PASSWORD` が word boundary（underscore 区切り）で含まれないか（誤って VITE_ prefix で秘密を置く事故防止）— `.env.example` はドキュメント目的で除外
3. `.gitignore` に `.env` / `.env.local` / `.env.*.local` が記載されているか
4. `git ls-files` で `.env` / `.env.local` / `.env.*.local` が tracked になっていないか（subfolder 配下 `src-tauri/.env` 等や大文字含む `.env.Development.local` も対象）

失敗時は事故前提で block（CI red、pre-push reject）。pre-push では `scripts/ci/classify-changes.sh` の `env=true` で実行する。

**この検査の限界**:

- typo / うっかり対策であり、変数名を偽装した意図的リーク（例: `VITE_FOO=secret_abc`）は検出できない
- 秘密語の検出範囲は `SECRET` / `TOKEN` / `KEY` / `PASSWORD` のみ。複数形 (`KEYS` / `TOKENS`) や `AUTH` / `CREDENTIAL` / `PRIVATE` / `HASH` 等は現在未対応（必要時に `scripts/check-env-safety.sh` の `CHECK2_PATTERN` に追加）
- 秘密の本格管理は Rust 側 OS keychain (`keyring` crate) 経由が原則

<!-- reviewed: 2026-04-21 -->

### 6.13 文字の欄の右クリックのメニュー

右クリックで WebView2 の元のメニューを、文字の欄の中では「切り取り」「コピー」「貼り付け」「すべて選択」の 4 項目に絞り、欄の外では出さない（owner の決定、repo 外の回答台帳 TD-905・TD-984・TD-1030・TD-1031・TD-1034〜TD-1039。[decision-log](decision-log.md) D-184）。実装は `src-tauri/src/context_menu.rs` で、Windows だけ、`run()` の `.setup` が診断ログの初期化の後に `main` の webview の `ICoreWebView2_11` に `ContextMenuRequested` の handler を登録する。frontend は右クリックを止めない。Windows 以外（開発の Linux の WebKitGTK）は元のメニューのまま。

- **UI-CTX-D1（欄の中は元のメニューの 4 項目・欄の外は出さない）**: 文字の欄（D2）の中の右クリックでは、WebView2 の元のメニューから区切り線と、Name が `cut`・`copy`・`paste`・`selectAll` でない項目（`inspectElement`・`moreTools`・`print`・`pasteAndMatchStyle`・`redo`・`undo`・`emoji`・`other` ほか。綴りは PR #309 の試しの実機の実測）を消し、「切り取り」「コピー」「貼り付け」「すべて選択」の 4 つだけを区切り線なしで出す。欄の外（見出し・表・余白・ボタン・確認の窓の本文）では handler が Handled にして何も出さない。項目の表示名・並び・横のキーの案内は WebView2 の元のまま。欄の外の文字をメニューでコピーすることはしない（Ctrl+C は今のまま効く）。元に戻す・やり直しの項目は出さない（O3 = a）。登録に失敗したとき（WebView2 Runtime が `ICoreWebView2_11` の要る 1.0.1185.39 より古い、COM の呼出しの失敗）は診断ログに `warn` を残し、その起動の間は元のメニューが全部出る（D-184、TD-1037）。touch・pen の長押しは WebView2 に任せる（TD-1039）。
- **UI-CTX-D2（欄かどうかと押せる・押せないは WebView2 が決める）**: 文字の欄かどうかは WebView2 の `ContextMenuTarget().IsEditable()` で決め、自前の判定を書かない。日付・月・時刻の欄は WebView2 が書き込める欄と見てメニューが出ても受け、出なくても受ける（TD-1034。前の O2 = a〈何も出さない〉を置き換える）。読取り専用・`disabled`・空の欄で出る・出ない、項目が押せる・押せないと、何もコピーしていない・画像だけのときの「貼り付け」は WebView2 の元のメニューに任せ、toast は出さない（TD-1035・TD-1036）。
- **UI-CTX-D3（操作は WebView2 の元の命令・開き直し）**: 4 項目の操作は WebView2 の元の命令で、handler は項目を消すだけで残す 4 項目に触れない（切り取り・貼り付けは Ctrl+X・Ctrl+V と同じ元の命令で、欄の `input` event・`maxLength` に届く見込み。Windows の L3 で確かめる）。メニューを開いたまま同じ欄の別の位置か別の欄を右クリックすると、1 回でその位置にその欄のメニューが開き直り、そこで選んだ操作は最後に右クリックした欄だけに効く（TD-974・TD-977。WebView2 の元のメニューで合わなければ、操作と結果を owner に返して決める）。「貼り付け」で WebView2 の許可の窓（TD-952）は出ない見込み（元の命令は Web の clipboard の API の許可を通らない。Windows の L3 で確かめる）。
- **UI-CTX-D4（キーボード・選択の色）**: メニューキー・Shift+F10・矢印・Enter・Esc と、メニューが出ている間も欄の選択の色が残ることは WebView2 の元のメニューのまま（キーで開いたメニューも D1 の handler を通る）。

<!-- reviewed: 2026-12-03 -->
