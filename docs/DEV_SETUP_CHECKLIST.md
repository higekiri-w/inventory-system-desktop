# 開発環境構築チェックリスト

> **方針**: WSL2 直接開発を現運用とする。Docker 完結（旧案 C）は §A.1 退役記録に履歴保存

---

## 目次

- §1 環境構成
- §2 前提条件（構築済み）
- §3 リポジトリクローン + Git hook セットアップ
- §4 WSL2 直接開発環境セットアップ
- §5 Tauri プロジェクト初期化（参考、Phase 1〜7 で完了済み）
- §6 第1段階完了 — DB 基盤（v0.1.0-db-layer）
- §7 第2段階完了 — 商品管理ロジック（v0.2.0-product-crud）
- §8 第3段階完了 — 入出庫 + 在庫照会バックエンド（v0.3.0-inventory-backend）
- §9 第4段階完了 — POS 連携（v0.4.0-pos-integration）
- §10 第5段階完了 — レポート + 棚卸し + 一括インポート + CMD 層（v0.5.0）
- §11 第6段階完了 — 保守 + 仕上げ + CMD-02〜06 補完（v0.6.0）
- §12 画面
- §A.1 退役記録: Docker 完結方針（2026-03-31 採用 → 2026-04-03 退役）

---

## 1. 環境構成

### 1.1 現運用（WSL2 直接開発）

```
Windows 11 Home
├── WebView2 Runtime（Windows 11 にプリインストール済み）
└── WSL2 (Ubuntu)
    ├── Rust 1.83+ (stable)
    ├── Node.js 24 LTS（repository の `.node-version` を local / CI 共通で使用）
    ├── npm
    ├── Tauri 2.0 CLI + Linux 依存ライブラリ
    ├── SQLite3 dev libraries
    ├── Claude Code（WSL2 上で直接作業）
    └── Git
```

### 1.2 必要ツール一覧

| ツール | バージョン | 用途 |
|---|---|---|
| Rust | 1.83+ stable | Tauri バックエンド + scripts |
| Node.js | 24.18.0（`.node-version` が正本） | フロントエンド（React 19 + Vite） |
| npm | 12.0.2（D-066 で採用。Node 24 同梱の 11 系から名指し更新） | 依存管理 + lefthook。`allowScripts` / `--allow-git` / `--allow-remote` 既定 off が D-030 の `.npmrc` ガードと併用される |
| ripgrep (`rg`) | apt 経由 | docs / Rust test traceability などの静的チェック |
| WebView2 Runtime | Windows 11 同梱 | Tauri Windows 描画 |
| Visual Studio 2022 Build Tools | 「Desktop development with C++」の workload（Windows native のみ。§4.6） | Windows native の Rust（MSVC）の link |
| Tauri 2 Linux deps | apt 経由 | `libwebkit2gtk-4.1-dev` 等 |
| SQLite | rusqlite bundled | DB アクセス（IO-01） |

### 1.3 退役済み構成

**Docker 完結（旧案 C）** は 2026-03-31 採用、2026-04-03 退役。Docker Desktop WSL Integration の `Engine stopping` 固まりが修復不能となり、WSL2 直接運用に切り替えた。退役経緯と再導入条件は **§A.1 退役記録** および [DOCKER_REPAIR_LOG.md](DOCKER_REPAIR_LOG.md) を参照。

### 1.4 Phase 2 以降の Windows native 移行制約

Tauri 2 on Linux は日本語 IME のインライン入力が未対応（[tauri#11412](https://github.com/tauri-apps/tauri/issues/11412) OPEN）。Phase 1 P0 IPC 疎通までは WSL2 で英字入力検証で進行可能だが、Phase 2 着手時（UI-00 ホーム画面以降、商品名 / 取引先名 / 部門名の日本語入力を伴う全画面）には Windows native ビルドへ移行する。最終デリバリ先は Windows 11 Home（手芸店実機）なので、Phase 2 完了時に Windows ネイティブで MSI ビルドを生成して動作確認する。

根拠: memory `tauri2-linux-ime-limitation.md` / `dev-environment-policy.md`、Plans.md Backlog 「Phase 2 以降 Windows native 開発移行」項目。

---

## 2. 前提条件（構築済み）

- [x] Windows 11 Home
- [x] WSL2 が有効化されている
- [x] Ubuntu ディストリビューションがインストール済み
- [x] Claude Code がインストール済み
- [x] Git がインストール済み
- [x] GitHub アカウント＋SSH キー設定済み

> **不要**: Docker Desktop for Windows（§A.1 退役記録参照）

---

## 3. リポジトリクローン + Git hook セットアップ

### 3.1 GitHub リポジトリ初期化（完了済み）

- [x] GitHub にプライベートリポジトリ作成（`inventory-system`）
- [x] `.gitignore` 生成（Rust + Node.js + Tauri 用）
- [x] WSL2 側でクローン

```bash
git clone https://github.com/higekiri-w/inventory-system-desktop.git /home/alice/projects/inventory-system-desktop
cd /home/alice/projects/inventory-system-desktop
```

### 3.2 Git hook セットアップ

クローン直後に 2 種類の hook をインストールする。

#### pre-push hook（push 増分の fast gate + Ready push guard）

push 前に以下を `scripts/pre-push.sh` の順に実行し、いずれか失敗で push をブロックする（通常の Rust の全試験は Draft の hosted の rust_test が担う）:

- ① workflow git checks（PK5）
- ② Rust 変更時の `cargo fmt --check` / `cargo clippy --all-targets --all-features -- -D warnings`
- ③ `./scripts/doc-consistency-check.sh`（設計書整合 19 項目）
- ④ `./scripts/check-env-safety.sh`（環境変数の名前・本番の禁止設定・個人用ファイルの除外、UI_TECH_STACK §6.9 準拠）
- ⑤ Rust / frontend test / function design / requirements 変更時の traceability check（[文書差分では設計との突合も実行](ci.md#classifier-contract)）
- ⑥ frontend 変更時の `npm run typecheck` / `npm run lint`

pre-push は push 増分の L0 gate であり、PR 全差分の merge evidence ではない。push ごとに走る Draft の hosted の run が `Merge gate` を出し、Ready で回し直さず同じ head の run を merge の CI 根拠にする（D-145 (9)）。手元で全 gate を回したいときだけ `bash scripts/local-ci.sh full`（任意）を使う。

Ready PR への push は stale green 防止のため block する。修正は PR を Draft に戻してから行う。緊急 bypass は raw `--no-verify` ではなく、docs/ci.md が定義する固定 reason token を環境変数で渡して hook を実行し、`.local/quality-check.log` に `BYPASS` を残す。

```bash
INVENTORY_PRE_PUSH_BYPASS_REASON=owner-approved git push
```

```bash
ln -s ../../scripts/pre-push.sh .git/hooks/pre-push
```

複製ではなく symlink にするのは、複製だと後の `scripts/pre-push.sh` の改善が hook に届かないため。`scripts/pre-push.sh` は tracked の mode が実行可能なので `chmod` は要らない。hook は `git rev-parse --show-toplevel` で push した worktree の root を使うので、本体 checkout の版の hook でも検査対象は push した側になる。

実行ログは `.local/quality-check.log` に記録される（`.gitignore` 済み）。

#### lefthook（frontend の pre-commit 自動修正）

commit 時に staged された `*.{ts,tsx,js,jsx}` へ `eslint --fix`、`*.{ts,tsx,js,jsx,json,md,yml,yaml}` へ `prettier --write` を適用する。Rust / 設計書は pre-push が担当するため lefthook は frontend 限定。

```bash
npm ci --ignore-scripts
./node_modules/.bin/lefthook install pre-commit
```

初回と lefthook の起動先の変更後はリポジトリのルートで実行する。導入済みなら依存の再構築は不要。独自の hook がある場合は上書きせずに確認する。通常の起動先はこの checkout の `node_modules/.bin/`。生成された hook では `LEFTHOOK_BIN` が優先されるため、別の実行ファイルを指定しない。欠落時は依存を復旧する。`merge` / `rebase` 中は自動 skip される。

### 3.3 Claude Code auto-memory sandbox 設定（オプション）

Claude Code の auto-memory 機能（`MEMORY.md` / 個別 memory ファイル / `.last_audit` sentinel など）は `~/.claude/projects/<sanitized-cwd>/memory/` に保存される。本リポジトリでは sanitize 後の path が `~/.claude/projects/-home-kosei-projects-inventory-system-public/memory/` で固定だが、ここはデフォルトの sandbox writable mount に含まれないため、Claude 側からの書き込み (`touch .last_audit` や新規 memory ファイル `Write`) が `Read-only file system` で失敗する。

auto-memory を使う場合、project local settings (`./.claude/settings.local.json`、repository `.gitignore` で管理外) に sandbox writable mount を 1 行追加する:

```json
{
  "sandbox": {
    "enabled": true,
    "autoAllowBashIfSandboxed": true,
    "filesystem": {
      "allowWrite": [
        "~/.claude/projects/-home-kosei-projects-inventory-system-public/memory"
      ]
    }
  }
}
```

- `-home-kosei-projects-inventory-system-public` は cwd の絶対パスを `/` → `-` 変換した sanitize 文字列。別ホームディレクトリで作業する場合は適宜置換（例: `/home/alice/inventory-system-public` なら `-home-alice-inventory-system-public`）
- 検証: `touch ~/.claude/projects/-home-kosei-projects-inventory-system-public/memory/.last_audit` で `Read-only file system` が出なくなれば反映済（現セッションで即時反映、restart 不要）
- gitignored ファイルなので team 共有されず、他マシン / 他 user は本節の手順で個別に設定する
- global settings (`~/.claude/settings.json`) に書く方法もあるが、`<sanitized-cwd>` 部分がマシン依存のため project local の方が再利用性は低くスコープが明確
- `denyWithinAllow` 設定で `settings.json` 系ファイル自体は引き続き Bash 経由から保護される（`Edit` tool 経由のみ書ける）

### 3.4 agmsg sandbox 設定（オプション）

`$agmsg` は `~/.agents/skills/agmsg/scripts/` の script だけを使って、Claude Code / Codex / Gemini CLI などの agent 間メッセージを SQLite に記録する。daemon や network は不要だが、Claude Code sandbox 下では `~/.agents/skills/agmsg` が writable mount に含まれないため、受信既読状態や送信記録の更新が失敗する。

`$agmsg` を使う場合、project local settings (`./.claude/settings.local.json`、global gitignore でリポジトリ管理外) に sandbox writable mount を追加する:

```json
{
  "sandbox": {
    "enabled": true,
    "autoAllowBashIfSandboxed": true,
    "filesystem": {
      "allowWrite": [
        "~/.agents/skills/agmsg"
      ]
    }
  }
}
```

- `settings.local.json` は machine-specific で team 共有されない。他マシン / 他 user は本節の手順で個別に設定する
- 操作は必ず `~/.agents/skills/agmsg/scripts/` 配下の script 経由で行う。`teams/` や `db/` を直接読んだり編集したりしない
- tracked `.claude/settings.json` のproject hook inventoryは0本で、`claude-code-harness`もproject scopeでは無効。agmsg delivery modeはrepository hookに依存させず、Claude Code / Codexとも`turn`（ターン終端チェック）または`off`のみを使う
- Claude Code の `Edit` で monitor mode の hook 設定を書こうとすると、auto-mode classifier が self-modification と判定して deny することがある。その場合は user が内容を確認して手作業で配置する
- sandbox が invocation ごとに PID namespace を分ける環境では、monitor の pidfile 生存判定が stale と誤判定されることがある。これは monitor 配信周辺の注意点で、script 経由の inbox / send 自体は引き続き使える

---

## 4. WSL2 直接開発環境セットアップ

旧 §10「WSL2 直接移行チェックリスト」を本セクションに昇格。Phase 5 時点で WSL2 直接運用に切り替え済み（memory `dev-environment-policy.md`）。

### 4.1 Rust インストール

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup component add clippy rustfmt
```

### 4.2 Node.js 24 LTS（repository pin）

```bash
mise install node@$(tr -d '\r\n' < .node-version)
mise exec -- node --version
mise exec -- npm --version
```

> Node version の正本は repository root の `.node-version`。ローカル検証と `actions/setup-node@v6` は同じ exact version を読み、`package.json#engines.node`、`package.json#devEngines.runtime`、`@types/node` は同じ Node 24 major に揃える。`devEngines.runtime.onFail = "error"` により、Node 24 以外での通常の `npm install` / `npm ci` / `npm run` は fail-fast する。user-wide default の変更は必須ではなく、WSL2 では `mise exec -- <command>` で repository pin を明示して実行できる。
>
> npm は D-066 により local で 12 系を採用（`npm install -g npm@12.0.2 --prefix ~/.local/share/mise/installs/node/<version>` で mise の node ディレクトリへ導入。既定 prefix `~/.npm-global` は PATH で mise に隠されるため使わない）。**mise で node を再 install / 更新すると npm は同梱の 11 系に戻るため、npm 12 を再導入すること**。CI は Node 24 同梱の npm 11 系のまま（lockfile は npm 11 / 12 どちらでも `npm ci --ignore-scripts` 差分ゼロを 2026-08-12 に実測済み）。

### 4.3 Tauri 2 Linux 依存ライブラリ

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  build-essential \
  curl \
  wget \
  file \
  ripgrep \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

### 4.4 Tauri CLI

```bash
cargo install tauri-cli --version "^2"
```

### 4.5 動作確認

- [x] `rustc --version` → 1.83 以上
- [x] `node --version` → v24.18.0（`.node-version` / CI 整合）
- [x] プロジェクトディレクトリで `cargo tauri dev` → GUI ウィンドウが表示される
- [x] Claude Code の作業ディレクトリは WSL2 上の `/home/alice/projects/inventory-system-desktop` に固定（プロジェクト外保存禁止。repo 固有の成果物は作業 checkout に保持する: CLAUDE.md「再開とmemory」）

### 4.6 Windows native の開発環境（日本語入力の L3 と MSI の build）

Tauri 2 on Linux の IME 制約（§1.4）のため、日本語入力を伴う L3 と MSI の build は、開発用の Windows の native の clone で行う。MSI の作り方と店への配布は [msi-distribution-runbook.md](msi-distribution-runbook.md)。店の PC の手順はこの節の対象外。

#### クリーンインストールの後の道具の入れ方（L3 の build を始めるまで）

Windows をクリーンインストールした直後の PowerShell では、次のようになった（2026-11-14 の観測）。

- `git --version` は `git version 2.56.0.windows.4` を返した。
- `node`・`npm`・`cargo`・`rustc` は「用語 '…' は … 認識されません」になった。

入れる物と版の決め方は次のとおり。

| 入れる物 | 版の決め方 | 確かめた出どころ |
|---|---|---|
| Node.js（npm 同梱） | repo の `.node-version`（今は 24.18.0）と同じ版 | `.node-version`（§4.2） |
| Rust（rustup） | repo に `rust-toolchain` / `rust-toolchain.toml` は無い（2026-11-14 に確かめた）ので、MSVC の stable（`x86_64-pc-windows-msvc`）。rustup の installer で既定の host triple を MSVC にする。入れ済みなら `rustup default stable-msvc` | [Tauri の Prerequisites](https://v2.tauri.app/start/prerequisites/)（2026-11-14 に WebFetch で確かめた）。L3 の時点の版は Windows が 1.100.0、WSL が 1.99.1（2026-11-14 の観測） |
| Visual Studio 2022 Build Tools | workload の「Desktop development with C++」（ID `Microsoft.VisualStudio.Workload.VCTools`） | [Tauri の Prerequisites](https://v2.tauri.app/start/prerequisites/)・[Build Tools の workload と component の ID](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools?view=vs-2022)（どちらも 2026-11-14 に WebFetch で確かめた） |
| WebView2 Runtime | 入れない（Windows 11 に同梱。無ければ Evergreen Bootstrapper で入れる） | [WebView2 の配布](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)の「The Evergreen WebView2 Runtime will be included as part of the Windows 11 operating system.」（2026-11-14 に WebFetch で確かめた） |

Build Tools の installer は、入れ終わりに「Restart your PC to finish installation.」を出す。Windows を再起動すると、WSL と WSL の中の session も止まる。そのため、WSL 側の作業を区切ってから再起動する（2026-11-14 の観測）。

入れ終わったら、新しい PowerShell の窓で次の 5 行がすべて版を返すことを確かめる:

```powershell
git --version; node --version; npm --version; cargo --version; rustc --version
```

clone と feature ブランチの取り込みは下の「L3 利用者デモのコード同期手順」に進む。

#### クリーンインストールの後に初めて build するときの落とし穴（2026-11-14 の L3 で踏んだ）

- **Windows PowerShell 5.1 で npm が動かない**: 別の窓に開く Windows PowerShell 5.1 で `npm` を打つと、「このシステムではスクリプトの実行が無効になっているため、ファイル C:\Program Files\nodejs\npm.ps1 を読み込むことができません」と出る。
  - → ExecutionPolicy は変えず、`npm.cmd run tauri dev` のように `npm.cmd` で呼ぶ。PowerShell 7 の窓では、`npm` のままで通った。
  - ExecutionPolicy を変えるかは、開発用の PC の持ち主の判断。
- **`tauri dev` の後に `src-tauri/Cargo.toml`・`src/lib/bindings.ts` が「変更あり」になる**: `tauri dev` が LF で書き直した file が、git の autocrlf のため `git status --short` で ` M` に出る（warning は「LF will be replaced by CRLF」だけ）。
  - → `git diff --ignore-cr-at-eol --stat` の出力が空（「LF will be replaced by CRLF」の warning の行を除いて。改行の差だけ）なら、`git restore .` で戻す。
  - 空でなければ戻さず、差の中身を WSL 側で確かめる。
- **Smart App Control が `cargo` を止める**:
  - 2026-11-14 の観測: `tauri dev` の `cargo metadata` が「アプリケーション制御ポリシーによってこのファイルがブロックされました。 (os error 4551)」で止まった（同じ夜の早い時刻の `cargo check --release` は通っていた。その間に Smart App Control の扱いが変わったと推定、未確認）。
  - 公式の FAQ（[What is Smart App Control?](https://support.microsoft.com/en-us/topic/what-is-smart-app-control-285ea03d-fa88-4d56-882e-6698afdb7003)、2026-11-14 に WebFetch で確かめた）は、cloud の判断が付かず署名が無いか不正な app を止めると書き、「There is currently no way to bypass Smart App Control protection for individual apps.」とする。`cargo` がこの理由で止まったかは確かめていない。
  - → 切るかは、開発用の PC の持ち主の判断（この開発用の Windows では owner が切った、repo 外の回答台帳 TD-682）。店の PC は 2026-11-24 にオフだった（[project-memory](project-memory.md) の Store Premises Facts、repo 外の回答台帳 TD-877）。
- **合成の物（L3 の fixture）を folder の選択で選ぶ**: `\\wsl.localhost\...` の path を、native の folder の picker で選べるかは未試行。
  - → `C:\Users\<user>\` の下へ写してから選ぶ（2026-11-14 はこれで選べた）。

#### L3 利用者デモのコード同期手順（merge 前の feature ブランチを Windows native clone へ取り込む）

Phase 2 以降の L3 利用者デモ（8-0 gate）は、WSL2 とは別の Windows 側の clone `C:\Users\Alice\projects\inventory-system-desktop` で実施する（IME インライン入力のため）。clone がまだ無ければ、初回だけ PowerShell で今の repo から作る:

```powershell
git clone https://github.com/higekiri-w/inventory-system-desktop.git C:\Users\Alice\projects\inventory-system-desktop
```

デモ前に GitHub 経由で feature ブランチを取り込む（PowerShell、merge 前なので feature ブランチを触る・main ではない）:

```powershell
cd C:\Users\Alice\projects\inventory-system-desktop
git remote get-url origin                # public repo（inventory-system-desktop）を指しているか必ず確認
git fetch origin
git restore package-lock.json            # ローカル変更で出る、捨ててOK（reset --hard で origin 版に揃う）
git checkout <feature-branch>
git reset --hard origin/<feature-branch> # git log -1 で期待 SHA と一致確認
npm ci --ignore-scripts                  # 環境再構築の標準（D-030 常設ガード、install script 実行なし）
npm run tauri dev                        # ウィンドウ起動 = 取り込み成功
```

**毎回ハマる落とし穴（判断は固定）**:

1. `package-lock.json` がローカル変更扱いで checkout をブロックする → `git restore package-lock.json` で破棄（どのみち reset --hard で origin 版に揃うので保持価値ゼロ）
2. `npm ci --ignore-scripts` 後の `npm audit` 警告 → **無視して進む**（テスト系 devDep 由来が大半）。**`npm audit fix` は走らせない**（一括更新は D-030 でも禁止のまま。更新は WSL 側で名指し package の意図的更新のみ）。読み取り専用の `npm audit` までは可
3. **再 migration は schema 変更がなければ不要**（既存 Windows DB の seed 流用）。デモデータが古い/空なら `cargo run --bin seed_demo_data -- --reset`（決定的 seed）

取り込み前に WSL 側で `git diff --stat <前回tag>..HEAD -- package.json package-lock.json` で依存変更（`npm ci` 要否）、migration / schema 差分（再 migration 要否）を裏取りする（「git pull だけで動かない」事故防止）。

> 出典: PR #67 UI-06a L3 デモ運用（2026-05-21）で確立。詳細判断軸は memory `windows-native-l3-runbook` を参照。

---

## 5. Tauri プロジェクト初期化（参考、Phase 1〜7 で完了済み）

> **状態**: 本プロジェクトは初期スキャフォールド + 第1〜第6段階のバックエンド全層 + 第7段階 Phase 1 UI 基盤の構造整備が完了済み。本セクションは新規環境への再構築時の参考として履歴を残す。

### 5.1 create-tauri-app 手順（履歴）

```bash
cargo install create-tauri-app
cargo create-tauri-app inventory-system \
  --template react-ts \
  --manager npm
```

### 5.2 生成されたディレクトリ構成（初期形）

```
inventory-system/
├── src-tauri/           # Rust（バックエンド）
│   ├── src/
│   │   └── main.rs
│   ├── Cargo.toml
│   └── tauri.conf.json
├── src/                 # React + TypeScript（フロントエンド）
│   ├── App.tsx
│   ├── main.tsx
│   └── ...
├── package.json
├── tsconfig.json
├── vite.config.ts
└── .gitignore
```

### 5.3 現状のディレクトリ構成（拡張後）

ARCHITECTURE.md の 5 層分割（UI / CMD / BIZ / IO / MNT）に従い、`src-tauri/src/{db,biz,cmd,mnt}` に拡張済み。画面は `src/ui/`。詳細は [ARCHITECTURE.md](ARCHITECTURE.md) §1〜§2 を参照。

---

## 6. 第1段階完了 — DB 基盤（v0.1.0-db-layer）

**実装範囲**: IO-01 SQLite データアクセス層初期化 + MNT-03 マイグレーション
**入力ドキュメント**: [FUNCTION_DESIGN.md](FUNCTION_DESIGN.md) §IO-01 / §MNT-03 / [DB_DESIGN.md](DB_DESIGN.md)

- [x] migration.rs: schema_versions テーブル + 初期スキーマ（18 テーブル CREATE TABLE）+ 初期データ INSERT（departments 21 件, app_settings 初期値）
- [x] db/mod.rs: init_database()（PRAGMA foreign_keys=ON + WAL + busy_timeout + migrate 呼び出し）
- [x] CHECK 制約 / FK 制約 / 10 インデックス すべて反映
- [x] テスト 10 本通過（DB 初期化 + 再マイグレーションスキップ + 全 18 テーブル + CHECK 制約）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.1.0-db-layer`

---

## 7. 第2段階完了 — 商品管理ロジック（v0.2.0-product-crud）

**実装範囲**: IO-01 product_repo / inventory_repo / stocktake_repo / system_repo / migration + BIZ-01 product_service
**主要 PR**: PR #1 (product_repo) / PR #2 (サポートリポジトリ群) / PR #3 (BIZ-01 product_service)

- [x] product_repo: 11 関数（find_by_product_code / search_products / insert_product / update_product / find_by_jan_code / find_department_by_id / list_departments / increment_next_seq / list_suppliers / find_or_create_supplier / insert_price_history）
- [x] inventory_repo: insert_movement
- [x] system_repo: insert_operation_log
- [x] stocktake_repo: find_active_stocktake / insert_stocktake_item
- [x] product_service: create_product / update_product / toggle_discontinue / search_products / generate_custom_code
- [x] テスト累計 92 本通過（バリデーション + 重複 product_code + price_history + plu_dirty + 廃番反転 + 棚卸し自動追加 + 独自コード発番連番 + 検索ページング/部門フィルタ）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.2.0-product-crud`
- [x] CMD 層 + UI 層は未実装（バックエンドのみ）

---

## 8. 第3段階完了 — 入出庫 + 在庫照会バックエンド（v0.3.0-inventory-backend）

**実装範囲**: IO-01 inventory_repo 分割 + receiving / return / manual_sale / disposal_repo + sales_repo + migration v2 / BIZ-02 inventory_service
**主要 PR**: PR #4 (FUNCTION_DESIGN 分割) / PR #5 (IO 層 入出庫 + migration v2) / PR #6 (inventory_repo 分割) / PR #7 (BIZ-02) / PR #8 (inventory_service 分割)

- [x] IO 層: inventory_repo を 8 ファイルに分割 + receiving / return / manual_sale / disposal_repo + sales_repo + 共通型
- [x] migration v2: 冪等性カラム追加
- [x] BIZ-02 inventory_service: apply_stock_change（共通在庫処理）+ 4 業務関数（入庫 / 返品 / 手動販売 / 廃棄）
- [x] 冪等性テスト + 整合性テスト
- [x] テスト累計 205 本通過（PR #5 +57 / PR #7 +56 含む）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.3.0-inventory-backend`
- [x] CMD-02〜06（入出庫 + 在庫照会コマンド）と UI 層は未実装（バックエンドのみ、CMD は v0.6.0 で補完）

---

## 9. 第4段階完了 — POS 連携（v0.4.0-pos-integration）

**実装範囲**: IO-02 z004_parser / IO-04 plu_formatter / csv_import_repo / BIZ-03 csv_import_service / BIZ-04 plu_export_service / CMD-07 csv_import_cmd / CMD-08 plu_export_cmd
**主要 PR**: PR #9 (第4段階 POS 連携関数設計書) / PR #10 (共有土台 + E-4 契約固定 + IO-04 設計) / PR #11 (設計-コード突合テスト) / PR #12 (PLU レーン IO-04 + BIZ-04) / PR #13 (CSV IO 層 IO-02 + csv_import_repo) / PR #14 (BIZ-03 CSV 取込みパイプライン) / PR #15 (CMD 層 CMD-07/08 + AppState)

- [x] IO-02 z004_parser: CP932 デコード + 改行正規化（ / \r\n / \n / \r）+ メタ行日付抽出 + 5 フィールド CSV パース + JAN 正規化（純関数、DB 非依存）
- [x] IO-04 plu_formatter: カシオレジスター CV17 互換 TSV / CP932（E-4 オンライン調査確定、2026-04-08）
- [x] csv_import_repo + csv_import_errors テーブル
- [x] BIZ-03 csv_import_service: parse / validate / commit / rollback の 4 段階パイプライン + 重複チェック + ロールバック + csv_import_errors 記録
- [x] BIZ-04 plu_export_service: 全件 / 差分モード + plu_dirty 抽出 + 5000 件上限 + plu_dirty=0 + plu_exported_at 更新
- [x] CMD-07 csv_import_cmd: 4 コマンド / CMD-08 plu_export_cmd: 2 コマンド
- [x] AppState + CmdError 整備
- [x] テスト累計 320 本通過（PR #12 +28 / PR #13 +38 / PR #14 +35 / PR #15 +9 含む）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.4.0-pos-integration`
- [x] UI 層は未実装（バックエンドのみ）。実機 POS レジでの TSV → SD カード → レジ読込みの一連フローは UI-08 着手時（Phase 4 / Plans.md 第10段階 10-3a）に確認

---

## 10. 第5段階完了 — レポート + 棚卸し + 一括インポート + CMD 層（v0.5.0）

**実装範囲**: IO-03 product_csv_importer / BIZ-05 sales_service / BIZ-06 stocktake_service / BIZ-07 integrity_service / BIZ-01 一括インポート拡張 + D-2 統合 / CMD-01 / CMD-09 / CMD-10 / CMD-11 部分
**主要 PR**: PR #19 (IO-03 商品 CSV インポーター) / PR #20 (BIZ-05 売上集計) / PR-4 (BIZ-06 棚卸し + DB 拡張) / PR-5 (BIZ-07 整合性 + BIZ-01 Import + D-2) / PR-6 (CMD 層一括 CMD-01 / CMD-09 / CMD-10 / CMD-11 部分)

- [x] IO-03 product_csv_importer: ParsedRow 対応 + エンコーディング自動判定（BOM → UTF-8 / それ以外 → CP932、D-1 確定仕様）
- [x] BIZ-05 sales_service: get_daily_sales / get_monthly_sales（is_voided=0 のみ対象、商品別 / 部門別 / ランキング / 前月比較）
- [x] BIZ-06 stocktake_service: start_stocktake / update_count / complete_stocktake（差異補正 inventory_movements 記録）
- [x] BIZ-07 integrity_service: run_integrity_check / fix_integrity（stock_quantity 突合 + 利用者確認フロー）
- [x] BIZ-01 拡張: preview_import / commit_import + D-2 plu_dirty / plu_exported_at 統合
- [x] CMD-01 product_cmd: 7 コマンド / CMD-09 sales_cmd: 2 コマンド / CMD-10 stocktake_cmd: 4 コマンド / CMD-11 部分 integrity_cmd: 2 コマンド
- [x] テスト累計 448 本通過（PR #19 +12 / PR #20 +22 / PR-4 +51 / PR-5 +35 / PR-6 +6 / design_compliance +2 含む）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.5.0`

---

## 11. 第6段階完了 — 保守 + 仕上げ + CMD-02〜06 補完（v0.6.0）

**実装範囲**: MNT-01 backup / MNT-02 log_manager / MNT-04 diagnostic_log / IO-05 report_csv_exporter / IO-06 image_manager / system_repo 拡張 / CMD-11 settings_cmd / CMD-02〜05 入出庫コマンド / CMD-06 inventory_cmd
**主要 PR**: PR #25 (MNT-04 診断ログ、Issue #24 自動 Close) / Phase 6 PR-1 (設計書) / PR-2 (IO-05/06 + system_repo 拡張) / PR-3 (MNT-02 ログ管理) / PR-4 (MNT-01 バックアップ) / PR-5 (CMD-11 settings) / CMD-02〜05 補完 / CMD-06 補完

- [x] MNT-01 backup: create_backup（VACUUM INTO）/ restore_backup / check_auto_backup / list_backups
- [x] MNT-02 log_manager: cleanup_old_logs（起動時自動削除、365 日超）
- [x] MNT-04 diagnostic_log: tracing 基盤 + ファイルログ（日次ローテーション、30 日保持、REQ-700）
- [x] IO-05 report_csv_exporter: export_csv（UTF-8 BOM 付き、Excel 対応）
- [x] IO-06 image_manager: save_receipt_image（相対パス管理、`images/receipts/...`）
- [x] system_repo 拡張: 操作ログ取得 + ページング
- [x] CMD-11 settings_cmd: 8 コマンド（settings CRUD / list_logs / backup / restore / save_receipt_image）
- [x] CMD-02〜05: 7 コマンド + BIZ list ラッパー 3 関数（受入 / 返品 / 手動販売 / 廃棄）
- [x] CMD-06 inventory_cmd: 3 コマンド（stock_detail / low_stock / movements）+ IO 3 + BIZ 3
- [x] テスト累計 546 本通過（MNT-04 +13 / Phase 6 PR-2 +24 / PR-3 +6 / PR-4 +16 / PR-5 +14 / CMD-02〜05 +13 / CMD-06 +12 含む）
- [x] cargo clippy 警告ゼロ / cargo fmt --check 準拠
- [x] git tag: `v0.6.0`
- [x] バックエンド全層（IO / BIZ / CMD / MNT）実装完了

> 詳細: [Plans.md](../Plans.md) §Tag Guarantees `v0.6.0` / §Test Count

---

## 12. 画面

下絵 45 から移した画面を、組ごとに本物のデータへつないでいる途中（[D-200](decision-log.md)）。画面だけを見るなら `npm run dev`、アプリの窓で見るなら `npm run tauri dev`。どちらも見本のデータで動く。配布の build（`npm run tauri build`）は、全部の組をつなぐまで止まる。技術は [UI_TECH_STACK.md](UI_TECH_STACK.md)。

---

## A.1 退役記録: Docker 完結方針（2026-03-31 採用 → 2026-04-03 退役）

### 経緯

- **2026-03-31**: 案 C「Docker 完結（第1〜第2段階）→ UI 実装フェーズで WSL2 直接（案 A）に移行」を採用
- **2026-04-03**: Docker Desktop WSL Integration の `Engine stopping` 固まりが修復不能となり退役決定。WSL2 直接運用に全面移行
- **退役後**: 開発コマンドは WSL2 上の Ubuntu で直接実行する。`docker compose` 系コマンドは inventory-system では使用しない

### 修復試行のサマリ

[DOCKER_REPAIR_LOG.md](DOCKER_REPAIR_LOG.md) §「試したこと」に 8 件の試行が記録されている。要点のみ再掲:

- socat workaround 残骸削除 / WSL Integration ON-Apply / `wsl --unregister docker-desktop` / 完全クリーンインストール / Resource Saver OFF / 別 distro (Ubuntu-24.04) / 4.59.0 ダウングレードまで全て同一症状（Engine 再起動の無限ハング）で失敗
- バージョン非依存 + distro 非依存と確定。Docker Desktop の VM 層（`docker-desktop` distro / `wsl-bootstrap` / VHDX マウント）の再起動シーケンスが根本原因と推定
- 最終回避策: docker-ce 29.3.1 へ移行することで Windows 全体の Docker 利用は復旧（別プロジェクトのポートフォリオ web アプリ用、memory `docker-portfolio-dependency.md`）
- 本プロジェクトでは Docker 自体不要のため、回避策ではなく WSL2 直接運用への切替を選択

### 退役時の Docker 構成（履歴）

参考として、退役時の Dockerfile と docker-compose.yml を残す。再導入時の参照用。

```dockerfile
FROM rust:1.83-bookworm

# システム依存パッケージ
RUN apt-get update && apt-get install -y \
    sqlite3 \
    libsqlite3-dev \
    pkg-config \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Node.js 20 LTS
RUN curl -fsSL https://deb.nodesource.com/setup_20.x | bash - \
    && apt-get install -y nodejs \
    && rm -rf /var/lib/apt/lists/*

# Rust コンポーネント
RUN rustup component add clippy rustfmt

# 作業ディレクトリ
WORKDIR /workspace

# Rustのビルドキャッシュを永続化するためのボリュームマウントポイント
ENV CARGO_HOME=/cargo-cache
```

```yaml
services:
  dev:
    build: .
    volumes:
      - .:/workspace
      - cargo-cache:/cargo-cache
      - node-modules:/workspace/src-ui/node_modules
    working_dir: /workspace
    stdin_open: true
    tty: true
    command: /bin/bash

volumes:
  cargo-cache:
  node-modules:
```

### 再導入を検討する条件

- Docker Desktop WSL Integration バグの修復（upstream 対応 or 公式回避手順）
- CI（GitHub Actions）等で multi-arch ビルドが必要になった場合は別途検討（インフラ層のみ Docker 化、開発環境は WSL2 直接維持）

### 関連ドキュメント

- [DOCKER_REPAIR_LOG.md](DOCKER_REPAIR_LOG.md) — 退役時の復旧試行ログ
- memory `dev-environment-policy.md` — WSL2 直接開発採用の判断軸
