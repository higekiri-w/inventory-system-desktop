# CI

CIとmerge evidenceの正本。設計理由とwire契約は [merge-evidence.md](agent-guidance/merge-evidence.md)（MG-D1〜D14）。

## 現行契約

GitHubはmainへのPRとCIを強制し、helperはreview/manual/R4を確認する。直接UI merge・確認を飛ばす直接gh mergeは禁止し、GitHub UIがCI成功だけでmerge可能と示し得る残存リスクを受容した契約であって、非CI結果をserverが強制するとは主張しない。

## Verification Ladder

| 層 | 目的 | 証跡 |
|---|---|---|
| L0 pre-push | push増分のfeedback、Ready push拒否 | `.local/quality-check.log` |
| L1 local full（任意） | hosted と同じ gate 一式を手元で回す道具。merge の条件にしない | `.local/ci-evidence/` の log |
| L2 hosted | push ごとの run（Draft を含む）が必要 job の実成功を `Merge gate` へ集約する。Ready で回し直さず、同じ head の run を merge の根拠にする（D-145 (9)） | GitHub の対象 workflow / check |

hostedを最終CI根拠にし、一律のlocal fullやPR本文へのSHA転記をmergeの条件にしない。localで観測した失敗、Windows L3・manual/R4の保護は維持する。

## Hosted Trigger Model

`pull_request`のopened/reopened/synchronize（base=main）と`workflow_dispatch`だけを使う。Ready にしたときは回し直さない（同じ head の CI を 1 回にする。TD-481、D-145 (9)）。pushやbody編集では起動しない。全docsをevent対象とし、path filterと本文skip tokenは廃止した。Draft でも changes と changed 分類の job と aggregate が走り、aggregate は常に `Merge gate` を出す。`pull_request` の event では Draft と Ready で選ぶ job が同じ（`draft` を読むのは消した name 式だけだった）。

aggregate の if は `always()` だけ。changes成功条件をifへ追加すると分類失敗でaggregateがskipされるため禁止。`check-required-jobs.sh`が分類key/値と全jobを検査し、選択されたjobはsuccessだけ、非対象jobはsuccess/skippedを受理する。failure/cancelled/欠落/未知値は拒否する。CI tokenはcontents:read。

### Final Trigger Selection

CI-TRIGGER-D1: 同じHEADへ予防的なdispatchを重ねない。dispatchは常にfull。同じ head の CI は 1 回（D-145 (9)）。

final run = 同じ head の最新の run（`pull_request`〈Draft を含む〉か `workflow_dispatch`）が completed / success で、その check suite に GitHub Actions の `Merge gate` が success でちょうど 1 つある run（`scripts/pr-gate.py` の `Gate.ci`）。

| HEADの状態 | 選ぶtrigger | dispatch前の確認 |
|---|---|---|
| docsを含む全PR | push（opened・synchronize）、再開はreopened。Ready では回し直さない | dispatch しない |
| required final の自動 run または explicit dispatch が作成されない、失敗、または cancel | 原因是正後のrecovery dispatch | 同一 HEAD に、helper が受理する final run も、進行中の run も無いこと |
| 同一 HEAD に helper が受理する final run が既にある | 既存runを使う | Ready再操作もdispatchも不要 |

base付替え等でrunが無い場合も、同一 HEAD に final run が無いこと、または run の失敗/cancel を確認してからrecoveryを選ぶ。

## Risk Routing

一般docsはdocs＋Merge gate。policy docsはdocs＋workflow回帰＋Merge gate。実行制御、tests、未知pathは全gate。Rust/frontend/env/generated/traceabilityの既存分類は保持する。RiskはCI範囲を縮めず、owner/modelが意味から判断する。R3/R4 の計画の固定、独立review、必要manual/R4はCI成功で代替しない。

## Public Standard-Runner Policy

CI-PUBLIC-D1: この repository は public で、現行 workflow は standard GitHub-hosted runner のみを使う。[GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions) と [job execution time](https://docs.github.com/en/actions/how-tos/monitor-workflows/view-job-execution-time) の公式 contract 上、この組み合わせでは Actions の billable execution minutes は発生しないため、private repository 時代の月間 minute 使用率や reset 日を hosted gate の判断条件にしない。larger runner を将来導入する場合は public repository でも課金対象になるため、別の R3 change で費用・security boundary・routing を再設計する。

free minutes と無関係に、runner / Actions service の障害、concurrency、cache、重複実行には運用コストがある。CI-TRIGGER-D1 の 1 HEAD 1 final、Draft 中の hosted と L0 での事前検証、失敗原因を直してからの recovery を維持する。

GitHub Actions が利用不能なら merge を停止し、許可済みの local 作業と証跡を保存する。

## Local Commands

```bash
bash scripts/local-ci.sh changed
bash scripts/local-ci.sh full  # 任意
bash scripts/tests/run-workflow-tests.sh
```

changedはorigin/main（なければmain）とのmerge-baseからPR全差分を分類する。push増分とは異なる。fullはdocs、実履歴PK5、shell syntax、workflow YAML、workflow回帰、Rust fmt/clippy/tests、bindings、traceability、frontend install/routes/typecheck/lint/format/tests/build、envを保持する。npm auditは従来どおりwarn-only。fullは`node_modules`がsymlinkならgateの前に失敗する（`npm ci`がsymlink先を空にするため）。changedは検査しない。

local fullとhosted workflow jobは同じ`run-workflow-tests.sh`を呼び、検証一覧を複製しない。hosted docs jobは全経路でfetch-depth: 0、実PR head/baseを用いてPK5・先走りの検査を実行し、doc check にも `WORKFLOW_BASE_SHA`（PR の base）を渡す（active な packet と新しい path:行 の起点、D-145 (5)(10)）。workflow job も fetch-depth: 0（suite の実 repo の self-pass が起点を要る）。浅い履歴や解決不能baseは成功にしない。Node pinとRuby/ripgrep/Pythonを用意する。

`bash scripts/doc-consistency-check.sh` の通常の設計書チェックで、UI-FORM-D1 の採用表・部品例・決定・技術スタックと、UI-01b の4コマンドの生成状況を検査する。文書だけの変更でも Python 標準ライブラリで確認し、依存関係・実装・生成した型とコマンドの実在は frontend の Vitest で確かめる。

local evidenceは開始/終了のHEADとtree状態を保存し、gate中のHEAD更新・CLEANからDIRTYへの変更を失敗にする。DIRTYは診断用。localでの失敗を無視しない。

## Classifier Contract

`classify-changes.sh`の既存9key（rust/rust_drift/frontend/docs/env/generated/traceability/workflow/unknown）を共有する。workflow=trueはworkflow回帰の意味だけで、consumerがRust/frontendへ再昇格させない。詳細path表はMG-D4。rename/copyの両pathと削除を分類し、未知path/比較不能はfull fallback。

D-190 の対象を選ぶときだけ `--with-doc-trace`（共有フックは旧版の分類器と互換にするため単一 ref を `INVENTORY_DOC_TRACE_REFS=1` で通知）で MG-D4 の `doc_trace` を追加する。true のときは hosted の Rust generated drift、local-ci changed、単一 ref の pre-push が `bash scripts/ci/check-doc-trace.sh` を実行する。対応表の検証に続き、設計と公開関数の突合、取込契約の既存試験を本体なしで実行する。CI の通常経路では型を生成して差分を調べ、対応表も検査する。

## Pre-push Contract

pre-pushは実際のpush先remote_refのReady状態を確認し、Ready pushと照会失敗を拒否する。修正はDraftへ戻す。push先のbranchのPRがopenに無くmergedにあればpushを拒否し、mainから新しいbranchを案内する。pushするfileに未stageの変更があればWARNを出してpushを続ける。review の報告を置いた head の監査を record せずに head を進める push を拒否する（条件と回復は[merge-evidence](agent-guidance/merge-evidence.md#実行手順)の record の段）。Rust、docs、env、traceability、frontend routes/typecheck/lintとPK5・先走りの検査を維持する。修正後は対象検証・改版record・hosted finalを使う。

Rust または traceability 分類では対応表を一度検査する（上記の文書差分以外は `cargo run --bin generate_traceability -- --check`）。T1/T2/T4のERRORをpush拒否、T3を従来どおりWARNとして扱う。全Rust関数名へ`_reqNNN`だけを要求する重複検査は使わない。REQ対象の名前規約と、技術/workflowテストの適用SPEC・設計IDはreviewで確認し、機械検査の成功を全テストの仕様対応の証明にしない。

緊急bypassは既存の固定token（owner-approved/tooling-unavailable/incident-response）でhookに記録する。raw no-verifyは使わない。これはGitHub rulesetのbypassやhelperを省略する許可ではない。

## Stale Green Prevention

正規経路は`python3 scripts/pr-gate.py status|capture|record|ready|merge --pr NUMBER`。helperはPRのbaseと同じ版でだけ動く（違えば`helper differs from base`でbaseの版を使うcommandを示して止まる）。R3/R4は`--packet`、packet なしの道（R0〜R2）は`--risk`と`--manual required|not-required`を明示し、PR body の Risk の行と照合する。capture/server/head/baseが変われば記録し直す。Ready/mergeはowner指示の後、helperがfreshなPR・record・rules・CIを確認する。mergeはmatch-headとstrictを使い、admin fallbackはない。

Ready後の修正はDraftへ戻し、旧greenを流用しない。base同期時のclosureとmanualの使い回しは[merge-evidence](agent-guidance/merge-evidence.md)のMG-D13、Actions停止時の扱いは[merge-evidence](agent-guidance/merge-evidence.md)「Actions停止時」に従う。

## Cache Policy

- actions/cache は `~/.cargo/registry/index/`、`~/.cargo/registry/cache/`、`~/.cargo/git/db/` の依存取得 cache だけを保存する。
- `src-tauri/target/` と `~/.cargo/bin/` は保存しない。
- key は OS + `src-tauri/Cargo.lock` hash、restore key は OS prefix を維持する。
- Rust 3 job は同じ immutable key を使う（Windows observe の job は `runner.os` の key で別の cache を持つ）。cold miss 時は first writer が保存し、他 job の同一 key save 競合は warning として受容する。job 別 key に分けて同じ依存 cache を三重保存しない。
- npm は既存 `actions/setup-node` の `cache: npm` を維持し、`node_modules/` は保存しない。
- 10GB 上限再到達時は cache usage と key 数を確認し、target 等の build output を再追加しない。

## Required Check Impact

requiredはGitHub Actions/15368由来の`Merge gate`。strict、PR必須、bypassなし、削除/force禁止を`.github/merge-gate-ruleset.json`に定義する。helperはcurrent main側のpolicyと実効rulesを照合し、PRが自分の必要reviewやpolicyを緩めない。設定はhelperから変更しない。

## Windows Observe

D-157。ci.yml の job は全部 `ubuntu-latest` で、`cfg(windows)` の code を compile しない。`.github/workflows/windows-observe.yml` は `src-tauri/**` か自身に触れる PR（と `workflow_dispatch`）で、`windows-latest` の上で `cargo test` と `cargo clippy --release --all-targets -- -D warnings` を流す。

- observe（出すだけ）: 2 つの cargo の step は `continue-on-error: true` で、job は成功で終わる。結果（2 つの step の outcome と落ちた test の名）は run の summary と `::warning` の annotation に出す。retry・skip しない。
- `Merge gate` の外: 別の workflow なので ci.yml の `merge_gate` の `needs` と `check-required-jobs.sh` の集合に入らず、helper の CI 根拠（ci.yml の run だけを読む）も変わらない。path filter はこの workflow だけに置く（required でないので、docs だけの PR で cold build と helper の止まりを起こさない）。
- 結果の読み手: `src-tauri/**` に触れる PR では、Coordinator が Ready の承認を求める返答に Windows observe の outcome と落ちた test の名を書く。昇格の数え方はその記録で行う。
- helper の `merge`: 要るのは `mergeable_state == 'clean'`。run の進行中は helper の `merge` が止まりうる（未観測）。止まったら同じ head で完了の後に打ち直す（承認の取り直しも同期も要らない）。
- 保証の例外: checkout・toolchain・cache の step の失敗と job の cancel（job の `timeout-minutes` の時間切れを含む）では job が失敗・cancel で終わり、helper の `merge` が止まる。戻し方は job の再実行で、落ちたのは test でないので test の retry ではない。cargo の step の時間切れ（step の `timeout-minutes`）も例外に置く。step の時間切れは、実際の時間切れを hosted で観測したら observe の側に戻す。
- 初回の結果と時間: 初回（2026-11-17、PR #273 の run <https://github.com/higekiri-w/inventory-system-desktop/actions/runs/44076654226>）は `cargo test`（lib の unittests の実行 file が Windows で起動しない）と `cargo clippy --release`（Windows でだけ出る 3 件）がどちらも failure で、job の実行時間は 439 秒（cold build）。clippy の 3 件は PR #281、lib の test の起動は D-159 で直した。D-159 の lane の run（2026-11-19、PR #286 の <https://github.com/higekiri-w/inventory-system-desktop/actions/runs/44504745664>）では、`cargo test` は lib の unittests が起動して 53 本が落ちた。PR #287 の後の run（<https://github.com/higekiri-w/inventory-system-desktop/actions/runs/44523246270>）では 60 本で、どれも test の前提だった: A 7 本は source を `\n` で探すのに Windows の checkout が CRLF（`.gitattributes` が無い）、B 48 本は Windows の媒体の root の選び方が test の注入した root の列を使わず `NotRemovable`、C 2 本は `pin_to_volume` が返す Volume GUID の形を test が drive 文字の形で期待・注入、D 3 本は file 名の `\`・SD の folder の綴り・B12。B12 は `Recovered("main の退避に失敗: … (os error 32)")` で、test が開いたままにした別の接続の下で main の改名が共有違反で失敗した（元の DB の 2 行が戻り、遺物なし。MNT-01-D4 の安全側。<https://github.com/higekiri-w/inventory-system-desktop/actions/runs/44562295748>）。PR #291 で直した（A は D-161、B は §71.11.2 の root の選び方を両 OS で共通にした）。job は observe で success。
- 昇格（enforce）の条件: Ready の承認を求める返答の記録で、`src-tauri/**` に触れる PR が続けて 10 本（owner の決定、2026-11-17、repo 外の回答台帳 TD-783）、誤検知（Windows の挙動でも test の前提の誤りでもない失敗、flaky の疑い）なしで通り、見つかった Windows の失敗が直っていること。昇格は別の R3 で、`Merge gate` と `check-required-jobs.sh` の変え方を計画する。

## L3 Smoke

D-164（L3 の自動化の E-1）。`.github/workflows/l3-smoke.yml` の job `L3 smoke` は、`windows-latest` の上で release の build（`npm run tauri -- build --no-bundle --config "$RUNNER_TEMP/l3-smoke.conf.json"`）のアプリを `tauri-driver` と `msedgedriver` で起動し、`scripts/ci/l3-smoke-home.mjs` がホーム画面の `<h1>` の表示された文（WebDriver の Get Element Text）が `ホーム` かを確かめる。合えば緑、起動の失敗・時間切れ・文の不一致で赤。見るのは見出し 1 つだけで、L3 を置き換えない（runner の image と店の PC は同じでない）。

- 走る PR（D-015 を変えない）: `pull_request`（main、opened・reopened・synchronize）で、`paths` はこの workflow と `scripts/ci/l3-smoke-home.mjs` の 2 file だけ。`workflow_dispatch` は付けない。product の PR（`src/**`・`src-tauri/**` だけに触れる PR）では通常は起動しない。`continue-on-error` も retry も付けない（赤が目的）ので、赤で helper の `merge`（`mergeable_state == 'clean'`）が止まるのは smoke 自身を変える PR だけ。`Merge gate` の外の別の workflow で、ci.yml・`check-required-jobs.sh`・helper の CI 根拠は変わらない。
- 例外の起動: GitHub は `paths` の差分の判定が時間切れになると workflow を起動する。job の最初の step が同じ three-dot の差分（PR の base と head、2 file）を git で取り、差分が無ければ build と smoke を省いて、summary と `::notice` に「実施保留（対象 2 file に差分なし）」を出して success で終える。この差分の確かめ（checkout か差分の step）に失敗すると、product の PR でも赤になり helper の `merge` が止まりうる。戻し方は job の再実行（smoke の失敗ではないので test の retry ではない）。
- driver の版: `tauri-driver` は `cargo install tauri-driver --locked --version 2.1.0` で pin する。`msedgedriver` は WebView2 の Runtime の版に合わせる必要があるので pin せず、毎回 registry の `pv` を読んで `https://msedgedriver.microsoft.com/<pv>/edgedriver_win64.zip` を落とし、署名が `Valid` で署名者証明書の簡易表示名が `Microsoft Corporation`（大文字・小文字も完全一致）のときだけ使う。`pv` が無い・download の失敗・署名の不一致は赤。log に `pv`・`msedgedriver --version`・署名者の名を出す。
- build の形: build の step が `src-tauri/tauri.conf.json` の `app.windows` を読み、窓ごとに `additionalBrowserArgs` を `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port=0` にした smoke だけの設定の file を `$RUNNER_TEMP/l3-smoke.conf.json` に書いて `--config` で渡す（probe では WebView2 の調べ口の port を開いた build でだけ `msedgedriver` が繋がった。環境変数の port だけで足りない理由は確かめていない）。配る設定（`src-tauri/tauri*.json`・`src-tauri/src`）は変えず、そこに `remote-debugging` の文字列が無いことを `scripts/tests/ci-workflow.test.sh` が検査する。この検査は workflow の検査（classifier の `workflow=true`。smoke を変える PR を含む）でだけ走り、配る設定だけを変える product の PR では走らない。
- 合否: script は見出しが合い、後始末（session の `DELETE` が 2xx、`tauri-driver` の終了を待ちの内に見た）が済んだときだけ、最後に結果の file（step の env の `L3_SMOKE_RESULT`）に `PASS` を書く。step は結果の file が前から在れば赤にし、node の終わり方の code を log に出すだけで合否に使わず（Windows の node は PASS の後に 127 で終わることがある）、結果の file の中身が `PASS` でなければ赤にする。hosted の bash の step は `-e -o pipefail` で走るので、node は `rc=0; node … || rc=$?` の形で呼ぶ。
- 保証の範囲: smoke の exe は窓の `additionalBrowserArgs` だけ配る exe と違う（調べ口の port があり、wry が既定で足す `--autoplay-policy=no-user-gesture-required` が無い）。配る build そのものの起動は確かめていない。
- 期限: script は全体で 300 秒の期限を 1 つ持つ（本処理 270 秒、`DELETE /session` 15 秒、`tauri-driver` の終了待ち 10 秒、残り 5 秒）。期限が切れたら `tauri-driver` を止めて exit 1 で終わる（結果の file は書かない）。`msedgedriver` とアプリは `tauri-driver` が自分を入れる Job Object で一緒に終わる。step の `timeout-minutes: 10` と job の `timeout-minutes: 60` は後ろの止めで、job の時間切れは `cancelled` で `failure` でない。
- 初回の時間: lane の PR の初回の run（<https://github.com/higekiri-w/inventory-system-desktop/actions/runs/45632008058>。step の開始〜終了）で job 9 分 50 秒。内訳は checkout 9 秒、setup-node 17 秒、rust の toolchain 5 秒、cache 5 秒、`npm ci` 17 秒、`cargo install tauri-driver` 52 秒、`msedgedriver` 1 秒、release の build 6 分 52 秒、smoke の step 64 秒（script の `PASS (62 s)`）。registry の cache は当たった。`target/` は cache しないので build は毎回最初から。
- 走る機会: merge の後に走るのは smoke 自身を変える PR だけで、product の PR では走らない。image や WebView2 の更新で壊れても、次に smoke を変えるまで気づかない。
- 次の段: 画面の操作まで機械で通す E-2 に進むかは、lane の PR の記録（時間・壊れやすさ・保守の手間）を見て owner が決める。

## Related Records

[DEV_WORKFLOW](DEV_WORKFLOW.md)、[merge evidence設計とrollout](agent-guidance/merge-evidence.md)、[D-033/D-063と後継判断](decision-log.md)。初回Actions Enableと旧CIの実績はarchive/過去PRの記録を参照する。
