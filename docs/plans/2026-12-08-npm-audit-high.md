# Plan Packet: npm の依存 cross-spawn・minimatch・ws の high・critical を名指しの更新で消す

Issue #320 は日次の npm 監視で、2026-12-02 以降、上記の依存を報告している。owner は 2026-12-08 に他の作業と並行して対処することを希望した。同じ日に GitHub の Dependabot の open の alert を見ると、npm の 3 件（34・35・32）のほかに Rust の `cookie`（alert 33、medium、`src-tauri/Cargo.lock`、runtime、GHSA-8wcq-xq25-7fhm「Private cookie nonces can repeat in processes that fork」、影響 `>= 0.14.0, < 0.18.3`）があり、Issue #320 の npm の監視には出ない。open の alert は `gh api repos/higekiri-w/inventory-system-desktop/dependabot/alerts`（Coordinator、2026-12-08 20:50 JST）で 32・33・34・35 の 4 件。owner は 2026-12-03 に Dependabot の alert 32・33 を次に依存を上げるときにまとめて直すと判断した（回答台帳 TD-1029）。今回の更新がその機会に当たるので、cookie も同じ lane で直す。今回の起票はこの packet だけとし、依存・コード・backlog の変更は計画の固定後に別 commit で行う。

## Workflow State

- Risk: R3
- Plan Commit: d29195db73b1552e298c5ea4d0cd32a1614c7a11
- Amendments: none

## Risk

Risk: R3

Reason:
`docs/DEV_WORKFLOW.md` の Risk Tiers にある「依存の追加と更新」に該当する。3 パッケージは lint・test の道具の依存で、試験ビルドの `dist/` に各パッケージ名は現れなかった。製品コードの修正は実行時には消える型表明に限る。Rust の `cookie` は製品の binary に入る runtime の依存（tauri・wry の下）だが、同じ 0.18 系の patch の更新で `Cargo.toml` を変えない。製品の振舞い、DB、店の実データ、secret、不可逆な操作に触れず、R4 の条件はない。

## Goal

Goal Invariant:

### 最小完了条件

- `src-tauri/Cargo.lock` の `cookie` が 0.18.3 になり、Dependabot alert 33 の影響の範囲を外れる。Rust の build・test が今までどおり通る。
- クリーンな install で、親の宣言から影響範囲外の版を再現できる。high 以上の audit と全重大度の audit がともに脆弱性 0 件を返す。
- 新しい lint でも既存の `complexity` 警告だけが残り、型検査、既存テスト、build、format が通る。取込失敗からプレビューに戻れることを確かめるテストの意味を保つ。

### 失敗定義

- 影響範囲の版、旧 override、または予定外の依存差分が残る。供給網ガードの迂回、lint の抑制、テストの弱体化で検査を通した場合も失敗とする。
- install をやり直すと結果が変わる、更新前になかった lint 診断が残る、または製品コードの実行時の判定が変わる。

### 非目的

- major 更新、lint 規則の変更、既存の複雑度警告の解消、製品の仕様・画面や監視運用の変更。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## 調べ

Coordinator が 2026-12-08 18:30〜18:45 JST に Node v24.18.0・npm 12.0.2 で測定した。作業場所は `/tmp/claude-1000/-home-alice-projects-inventory-system-desktop/work/1454/`。`1c799560` から `git worktree add --detach` で作った `base/` と `probe/` を使い、両方で `npm ci --ignore-scripts` を実行した。以下はこの測定の記録で、実装後の合格判定は Acceptance Criteria で行う。

### 更新前の依存と監査

`base/` の `npm audit --audit-level=high` は exit 1、`9 vulnerabilities (8 high, 1 critical)`（`audit-before.txt`）。`npm ls cross-spawn ws minimatch --all` の親子関係と、audit が示した影響範囲は次のとおり。

| 対象 | 更新前の経路 | audit の影響範囲と advisory |
|---|---|---|
| cross-spawn | `eslint@9.39.4` → `cross-spawn@7.0.6` | critical、`7.0.0 - 7.1.0`。Windows のコマンド・引数の注入。GHSA-ghv9-86vm-4v8m、GHSA-m6qr-m48x-3xhh、GHSA-w3gc-668g-rf8f |
| minimatch | `typescript-eslint@8.58.2` → `@typescript-eslint/typescript-estree@8.58.2` → `minimatch@11.0.4 overridden` | high、`7.4.0 - 11.0.7`。GHSA-cf2h-pxjq-68xw、GHSA-c859-jr93-m5j4、GHSA-hqmv-qgp3-jx75。eslint 系の `3.1.5` は範囲外 |
| ws | `happy-dom@21.0.4` → `ws@8.21.0` | high、`8.0.0 - 8.22.2`。GHSA-37g9-w4hg-h9qr |

audit の残り 6 件は `typescript-eslint` 系の親に付いた `Depends on vulnerable versions`。PR #245 の override が固定した minimatch は今回の影響範囲に入る。

`npm view eslint@9.39.4 dependencies.cross-spawn` は `^7.0.6`、`npm view happy-dom@21.0.4 dependencies.ws` は `^8.21.0`。`npm view @typescript-eslint/typescript-estree@<版> dependencies.minimatch` は 8.73.0・8.74.0 とも `^11.0.1` で、8.72.3 は E404（stable なし）。`docs/backlog.md` の解除条件を上流の stable が満たした。

公開日と `min-release-age=7` を照合した時点で選べた同一 major の最新版は typescript-eslint 8.74.0（11-23）、minimatch 11.0.10（11-30）、cross-spawn 7.1.2（11-29）、ws 8.23.1（11-27）。typescript-eslint 8.75.0 と minimatch 11.0.11 は 12-07 公開で 7 日未満だった。採った新版 18 組の公開日は `npm view <pkg> time --json`（Coordinator、2026-12-08 20:55 JST）で引き直し、全部 2026-11-30T19:39Z 以前（最も新しいのは minimatch 11.0.10）で、解決の日の 7 日前より前だった（`publish-dates.txt`）。

### 更新を試した結果

`probe/` で `overrides` を消し、`npm install --ignore-scripts --save-exact typescript-eslint@8.74.0`、`npm update --ignore-scripts cross-spawn ws` の順に実行した。

- `package.json` と `package-lock.json` の前後差分は Scope に示す。lockfile の `packages` のキーの追加・削除はなく、版が変わったキーは表の 18 個。`npm ls cross-spawn ws minimatch --all` には `cross-spawn@7.1.2`、`ws@8.23.1`、typescript-estree 配下に `minimatch@11.0.10`、eslint 系に `minimatch@3.1.5` が出て、`overridden` は消えた。
- `npm audit --audit-level=high` と `npm audit` はともに exit 0、`found 0 vulnerabilities`（`audit-after.txt`、`audit-all.txt`）。
- `npm run typecheck`、`npx vitest run`（215 files・2578 tests passed）、`npm run build` はいずれも exit 0（`tc.txt`、`vitest.txt`、`build.txt`）。`dist/` に対する `grep -rl` では cross-spawn・minimatch・ws の文字列に一致するファイルはなかった。
- 両側で `npm run generate:routes` の後に `npm run lint` を実行した。base は exit 0、`1 problem (0 errors, 1 warning)`（`lint-before.txt`）。probe の 8.74.0 は exit 1、`17 problems (16 errors, 1 warning)`、うち 15 errors が `--fix` の対象。8.73.0 でも同じ 16 件が出た（`lint-873.txt`）。既存の警告は `StocktakePage.tsx:1864:8` の `complexity`。`lint-after.txt` も 8.74.0 の routes 生成後の記録で、`lint-873.txt` と byte で同一（`cmp`）。
- `lint-873.txt` にある `@typescript-eslint/no-unnecessary-type-assertion` の位置を Scope の対象一覧に記した。残る `@typescript-eslint/no-unsafe-class-instance-assignment` は `reducer.test.ts:14` の `const error = {} as InvokeError`。`src/lib/invoke.ts` が定義する `InvokeError` はコンストラクタに `CmdError` と `InvokeErrorContext` を取るクラスである。修正後の lint と format の結果は未実測。

### Rust の cookie（Coordinator、2026-12-08 18:50 JST）

- `Cargo.lock` の `cookie` は 0.18.1 の 1 つだけで、使うのは `tauri` 2.11.1・`tauri-runtime` 2.11.3・`wry` 0.55.1（Python の `tomllib` で `Cargo.lock` の `package` の `dependencies` を引いた）。製品の binary に入る runtime の依存。
- crates.io の index（`https://index.crates.io/co/ok/cookie`）の 0.18 系は 0.18.0〜0.18.3 で、yank は無い。
- `probe/src-tauri` で `cargo slot update -p cookie --precise 0.18.3` → `Updating cookie v0.18.1 -> v0.18.3`。`git diff --stat -- src-tauri/Cargo.lock` は 2 行の追加・2 行の削除（`cookie` の `version` と `checksum`）だけ。build・test は未実測（実装で AC9）。

### 案の比較

- **(a) 採用。** 親を 8.74.0（exact）へ更新し、PR #245 の override を削除する。cross-spawn と ws は親の宣言範囲で名指し更新し、lockfile にだけ反映する。audit の両方が通る組を試せており、新たな lint エラーも下記の箇所に限定できる。
- **(b) 見送り。** 親を 8.58.2 のまま override の minimatch を 11.0.10 に替えれば lint の更新を避けられる。ただし、上流が解消済みの制約をこちらで再び保守することになる。`AGENTS.md` の「継ぎ足さない」（D-127）に従い、解除条件を満たした override を取り除く。
- **(c) 見送り。** cross-spawn 8.0.0・eslint 10 への major 更新は、同じ major で audit が通った今回の目的に不要で、親との互換性を改めて検証する範囲が広がる。

## Scope

起票 commit は本 packet のみ。以下は計画の固定後の実装 PR の変更範囲とする。

- `package.json` は `devDependencies.typescript-eslint` の `^8.58.2` を `8.74.0` に替え、`@typescript-eslint/typescript-estree@8.58.2` をキーとする `overrides` ブロック全体を削除する。他の宣言や script は維持する。
- `package-lock.json` は次表の組にそろえる。左列は `packages` 内のキーから共通の `node_modules/` を除いたもの。同じ行に列挙したキーはすべて同じ旧版・新版に対応する。ルートの devDependency 宣言と npm がこれらの更新に伴って生成する metadata も差分で確認する。キーの追加・削除、表の外の版変更、無関係な metadata 変更は受け入れない。

| キー（`node_modules/` 以下） | 旧版 | 新版 |
|---|---|---|
| `@isaacs/nonrecursive-glob-match` | 1.0.3 | 1.1.0 |
| `@typescript-eslint/eslint-plugin`、`@typescript-eslint/parser`、`@typescript-eslint/project-service`、`@typescript-eslint/scope-manager`、`@typescript-eslint/tsconfig-utils`、`@typescript-eslint/type-utils`、`@typescript-eslint/types`、`@typescript-eslint/typescript-estree`、`@typescript-eslint/utils`、`@typescript-eslint/visitor-keys` | 8.58.2 | 8.74.0 |
| `@typescript-eslint/typescript-estree/node_modules/brace-expansion` | 5.0.12 | 5.1.2 |
| `@typescript-eslint/typescript-estree/node_modules/minimatch` | 11.0.4 | 11.0.10 |
| `@typescript-eslint/typescript-estree/node_modules/semver` | 7.7.4 | 7.8.6 |
| `cross-spawn` | 7.0.6 | 7.1.2 |
| `ignore` | 7.0.5 | 7.0.17 |
| `typescript-eslint` | 8.58.2 | 8.74.0 |
| `ws` | 8.21.0 | 8.23.1 |

lint は次の 8 ファイルに限る。`npm run generate:routes` の後、自動修正は先頭の 7 ファイルのパスを明示して、install 済みの `npx --no-install eslint --fix` に渡す。直すのは 15 件の不要な型表明と、それで未使用になる型 import（`StockTransferPage.test.tsx` の `TransferCreateRequest`）の削除、変えた file の `npx --no-install prettier --write` による整形まで。実行時の式や検証は保つ。`src/features/stocktake/StocktakePage.tsx` の既存の `complexity` 警告は触らない（AC5）。

| ファイル | `lint-873.txt` の行と対処 |
|---|---|
| `src/features/disposal/DisposalPage.test.tsx` | 160 の型表明 |
| `src/features/home/HomePage.test.tsx` | 456 の型表明 |
| `src/features/operation-logs/OperationLogsPage.test.tsx` | 1457 の型表明 |
| `src/features/stock-transfer/StockTransferPage.test.tsx` | 211、424、425、531、532、561 の型表明 |
| `src/features/stocktake/StocktakePage.test.tsx` | 1344、2774、3749 の型表明 |
| `src/hooks/useUnsavedChangesWarning.test.tsx` | 81、91 の型表明 |
| `src/lib/invoke.ts` | 71 の型表明。`isCmdError` の実行時の判定を維持 |
| `src/features/daily-report-import/reducer.test.ts` | 14 を手で直す。`InvokeError` と `CMD_ERROR_KIND` を値として import し、`new InvokeError(cmdError, context)` を作る。`CmdError` も `as` を使わず 5 field を書く: `kind: CMD_ERROR_KIND.INTERNAL`（`docs/function-design/45-cmd-daily-report-import.md` §45.7 の、preview と token を保つ取込みの失敗の種別）、`message`、`field: null`、`error_id: null`、`stocktake_recovery: null`。context は `{ source: "commands", cmd: "commit_daily_report_import" }`。形は `src/features/products/import/reducer.test.ts:35-46` の `invokeError` に倣う。parse の失敗の test が同じ変数を使うのは保ってよい（reducer は `kind`・`cmd` を読まない）。既存の失敗・復帰操作とアサーションを保つ |

`src-tauri/Cargo.lock` は `cookie` の `version` 0.18.1 → 0.18.3 と、その `checksum` の 2 行だけを変える（`cargo slot update -p cookie --precise 0.18.3`。`src-tauri/Cargo.toml` は変えない）。Coordinator が依存の commit に一緒に入れる。

`docs/backlog.md` は実装 PR で 146 行目「`@typescript-eslint/typescript-estree` の下の `minimatch` の `overrides` を外す条件」の項目を削除する。親を上げた時点で役目を終える。270 行目の npm 監視運用、`scripts/npm-security-monitor.sh`、`.npmrc`、`eslint.config.js` は対象外。lint 規則の削除・`eslint-disable` の追加は行わない。

**実装の分担と順番。** Writer の sandbox は network を使えない。

1. Coordinator は計画の固定の後の HEAD の実装用 clone に、review 済みの `probe/package.json` と `probe/package-lock.json` を写す（解決をやり直すと日付で版が変わるため、やり直さない）。`src-tauri/Cargo.lock` は `cargo slot update -p cookie --precise 0.18.3` で作る。写した後に AC1 の設定の確かめ、`npm ci --ignore-scripts`、両 audit を行う。commit の前に、npm の 2 file を `probe/` と `cmp` で比べ、作業ツリーの `git diff -- package.json package-lock.json src-tauri/Cargo.lock` を AC4・AC9 の版の組と照合する。一致したときだけ 3 file を commit 1 にする（push しない）。commit 1 から再構築して AC1 の差分が空であることを確かめる。
2. Writer は commit 1 の上で `npm run generate:routes` の後に lint の表の 8 file を直し、`docs/backlog.md` の 146 行目の項目を削除する。Writer は作業ツリーで、AC5 の lint、AC6 の Vitest、AC7、AC8 の文書検査を offline で流す（commit 前の差分の確かめは `git diff` で見る）。clone の中の Writer は `git add` を拒まれるので、Coordinator が Writer の差分を照合して commit 2 にする。
3. Coordinator は commit 1 と commit 2 がそろった HEAD で、`origin/main...HEAD` を起点にする差分の検査（AC4、AC5・AC6・AC8・AC9 の差分の部分）を流してから push する。依存だけの head を push すると hosted の lint が落ちる。

## Acceptance Criteria

- AC1 再現性と供給網ガード。写した clone で `npm config get ignore-scripts min-release-age min-release-age-exclude` が `true`、`7`、空で、`env` に大文字小文字を問わず `npm_config_` で始まる変数が無い（どちらも記録する）。新版 18 組の公開日が解決の日（2026-12-08）の 7 日前より前であることを `publish-dates.txt` と照合する。Coordinator の `npm ci --ignore-scripts` が exit 0。依存変更の commit から再構築した後、`git diff HEAD -- package.json package-lock.json` が空。
- AC2 監査。`npm audit --audit-level=high` と `npm audit` がともに exit 0 で `found 0 vulnerabilities`。
- AC3 依存の木。`npm ls cross-spawn ws minimatch --all` が exit 0。cross-spawn 7.1.2、ws 8.23.1、typescript-estree 配下の minimatch 11.0.10、eslint 系の minimatch 3.1.5 だけが対象名で現れる。「更新前の依存と監査」の影響範囲の版と `overridden` はない。
- AC4 差分。`git diff --name-only origin/main...HEAD` が、この packet、`package.json`、`package-lock.json`、`src-tauri/Cargo.lock`、lint の表の 8 file、`docs/backlog.md` の部分集合で、`.npmrc` は含まない。`package.json` と `package-lock.json` は `probe/` の file と byte で同じ（`cmp`）。`git diff origin/main...HEAD -- package.json package-lock.json` を照合する。manifest は Scope の 2 か所のみ。lockfile の `packages` のキー集合が前後で一致し、各キーの `version` の差分が Scope の 18 組と旧版・新版まで完全一致する。別の版に解決された場合も失敗とし、そのまま commit しない。
- AC5 lint。`npm run generate:routes` の成功後に `npm run lint` が exit 0、`1 problem (0 errors, 1 warning)`。警告は `StocktakeCompleteDialog`（`src/features/stocktake/StocktakePage.tsx`）の既存 `complexity` のみ。`git diff origin/main...HEAD -- src eslint.config.js` で規則の抑制や実行時の判定変更がないことを確認する。
- AC6 取込失敗からの復帰。`git diff origin/main...HEAD -- src/features/daily-report-import/reducer.test.ts` に `new InvokeError(...)` があり、`InvokeError` も `CmdError` も `as` で偽装しない。`kind` は `CMD_ERROR_KIND.INTERNAL`、context の `cmd` は `commit_daily_report_import`。`npx --no-install vitest run src/features/daily-report-import/reducer.test.ts` が exit 0。既存の `test_daily_report_ui_req401_import_failed_recovers_to_preview` が同じプレビューとトークンへの復帰を確認する。
- AC7 既存の検査。routes 生成後に `npm run typecheck`、`npx --no-install vitest run`（インストール済みの `npx vitest run`）、`npm run build`、`npm run format:check` がすべて exit 0。全テストが通り、既存テストの削除・skip・弱体化はない。
- AC8 文書。`git diff origin/main...HEAD -- docs/backlog.md` が解除条件の項目の削除だけを示す。`bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan` の両方が exit 0 なら PASS、それ以外（起点を解決できない等の異常終了を含む）は FAIL。

- AC9 Rust の cookie。`git diff origin/main...HEAD -- src-tauri/Cargo.lock` が `cookie` の `version`（0.18.3）と `checksum` の 2 行だけ。`src-tauri/Cargo.toml` の差分なし。hosted の Rust の gate（lint・test・drift）が pass。

merge 後、Coordinator は Issue #320 の監視 workflow の次回 run で high 以上が 0 件になるかを確認する。Issue の close・comment は Coordinator が owner に諮る。

## Design Readiness

既存の設計で足りる（existing sufficient）。根拠は `AGENTS.md` の「npm 供給網ガード」（D-030）と「継ぎ足さない」（D-127）、`docs/DEV_WORKFLOW.md` の Risk Tiers・Verification Gates、`.github/workflows/ci.yml` の Frontend job、`docs/backlog.md` の解除条件。監視ルールや横断的な設計判断の追加はない。

- 通常の流れは、開発者のクリーン install → routes 生成 → lint・型検査・テスト・build。再構築時も同じ lockfile を使う。店の操作、再起動後の状態、Tauri command・bindings・route・REQ の登録は変わらない。routes の生成は既存の CI と同じ準備で、生成物を commit する変更はない。`ignore-scripts=true` では `prelint` と `pretypecheck` が自動実行されない。
- 実データ・DB・backup・secret は不要。手で作るエラーはテスト内の合成値に限る。`REQ-401` の既存テスト名・検証内容と、`isCmdError` が型を判定する条件を保つ。
- 外部の前提は「調べ」の Coordinator 測定に基づく。後日の registry の解決結果や advisory の追加は予測せず、実装時に AC2〜4 と照合する。`dist/` の検索が示すのは文字列の不在までで、開発専用であることは依存の経路とも照合した。
- 計画の review に進める。修正後の lint・テスト・format とクリーン install は実装で判定する。Writer は計画を承認しない。

## Contract Ledger

隣接する `REQ-401` の復帰動作と製品側の型判定は既存仕様を保つ。UI・CMD・DB の新規契約はない。

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test・検証 | L3・非対象 |
|---|---|---|---|---|
| D-030 install と cooldown | `AGENTS.md` npm 供給網ガード、`.npmrc` | `ignore-scripts=true`、`min-release-age=7` のまま。除外・迂回なし | AC1・AC4 | 店の操作なし |
| D-030 名指し・exact・lockfile | 同上 | 直接依存は `--save-exact`、親の範囲内で推移的依存だけを名指し更新。新規 runtime 依存なし | AC3・AC4 | 同上 |
| D-030 監査と禁止操作 | 同上 | PR 前の audit。`npm audit fix --force`、一括 update・upgrade、npx の外部取得は使わない | AC2 | 同上 |
| Dependabot alert 33（`cookie`、TD-1029） | `src-tauri/Cargo.lock` | `cookie` 0.18.1 → 0.18.3 の `version` と `checksum` だけ。`Cargo.toml` は変えない | AC9 | 同上 |
| D-127 override の解除条件 | `AGENTS.md` Working Rules、`docs/backlog.md` 146 行目 | 親の更新と一緒に override と終了した項目を削除 | AC3・AC4・AC8 | 同上 |
| Frontend の検証順 | `.github/workflows/ci.yml` Frontend job | routes を先に生成し、規則を保ったまま型表明のみ修正 | AC5・AC7 | 同上 |
| REQ-401 取込失敗からの復帰 | `docs/function-design/90-traceability.md` REQ-401、`reducer.test.ts` | 合成の失敗を本物のクラスで表し、復帰後の値を検証 | AC6・AC7 | fixture の変更のみ |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 再構築 | manifest と lockfile が不一致 | CLI | AC1 クリーン install | lockfile から宣言どおりの依存を再構築できない |
| 影響範囲外の依存 | 高重大度またはそれ以外の advisory が残る | CLI | AC2 両 audit、AC3 依存の木 | minimatch 11.0.4 が残る、または古い override が効く |
| 更新の範囲 | 別の版や依存を巻き込む | 差分照合 | AC4 manifest と lockfile 全キー | 指定外のキーが増減する、表と異なる版に解決される |
| lint の診断 | 未生成の routes や不要な型表明、規則の抑制で結果が変わる | CLI・差分照合 | AC5 生成後の lint と既存警告の照合 | 新しいエラーが残る、既存警告が消える、別の警告に入れ替わる |
| REQ-401 | 型の偽装、または失敗後にプレビューを復元できない | unit・差分照合 | AC6 `test_daily_report_ui_req401_import_failed_recovers_to_preview` | 空オブジェクトを型表明で渡す、復帰時にプレビューかトークンを失う |
| 開発環境の互換性 | 型・実行時・bundle・format の回帰 | CLI | AC7 typecheck・Vitest 全体・build・format:check | 更新後の道具で既存テストやビルドを完走できない、整形漏れが残る |
| Rust の cookie | 影響範囲の版が残る、別の crate を巻き込む、tauri の build が壊れる | 差分照合・CI | AC9 `Cargo.lock` の差分と hosted の Rust の gate | `cookie` 以外の行が変わる、0.18.3 にならない、Rust の build か test が落ちる |
| 解除条件と監視 | 役目を終えた項目が残る、監視項目まで落とす | 差分照合・docs | AC8 backlog 差分と文書検査 | 削除が 146 行目の項目以外に及ぶ、または packet 検査が失敗する |
