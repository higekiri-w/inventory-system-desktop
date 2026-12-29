# 画面の code に、直書きと大きい関数がこれ以上増えないようにする

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

## Risk

Risk: R3

Reason: 保護の範囲（`scripts/pr-gate.py`・`scripts/ci/classify-changes.sh`・`.claude/agents/`）と `package.json` に触れる（`docs/DEV_WORKFLOW.md` の Risk Tiers）。アプリの動きと見た目は替えない。

## Goal

画面に直に書いた文・部品を通らないボタン・大きい関数などが、今より増えたら CI が落ちる。画面をつなぐ列の 5 本を待たずに入れ、5 本の作業は止めない（[D-254](../decision-log.md) の 1）。

Goal Invariant:

### 最小完了条件

- 決めた種類の書き方を足した差分は、直す所の行を示して落ちる。
- もう書き終わっている 5 本と、レジとつなぐ画面（PR #478）・時計は、この PR を取り込んでも、自分の code を直さずに通る。
- 一覧に足して通そうとした差分、行ごとに外した差分、決まりを緩めた差分が、そのままでは通らない。

### 失敗定義

- 一覧を書き足すだけで、新しい直書きが通る。
- 5 本のどれかが、この PR のために、一覧か自分の画面を直す。
- file の名を替えるか分けただけの差分が落ちる。
- アプリの動き・見た目・試験の期待が替わる。

### 非目的

- 今在る超過を直すこと、一覧の余りを削ること、色の直書きと Rust の関数を見ること。余り・色・Rust は、列が入った後の 1 本が持つ（D-254 の 1）。
- 新しい依存を足すこと。
- 試験と検査の道具（`src/ui/check/`）に当てること。
- 部品を直に触る所、名の無い数、同じ見出しの 2 か所目を止めること。前の 2 つは D-254 の Alternatives のとおり入れない。3 つ目は、文を移す PR が 0 にした後に検査を足す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、置き場の決まりの PR #480（D-253）が入った main。

入れる時は、レジとつなぐ画面か列の 1 本が main に入ったすぐ後にする。後ろの画面の PR は、その時にどのみち画面の code を取り込むので、この PR のために取り込みと確かめ直しが増えない。

### 1. ESLint の決まり（`eslint.config.js`）

`src/**/*.{ts,tsx}` から `src/ui/check/**` と `src/lib/bindings.ts` を除いた所に当てる。`debt/` の 3 つは、AST の形と断る文を渡す小さい関数 1 つを `eslint.config.js` に置いて作る。

| 規則 | 断る物 |
|---|---|
| `debt/words` | 「。」の在る字を、`src/ui/words.ts` の外に書く |
| `debt/terms` | 画面で使わない言葉（`確かめ` の後が `て・る・ら`、`つなが` の後が `ら・り・っ`、`つなぎ直`、`読めません`、`返事がありません`）。`words.ts` にも当てる |
| `debt/state` | file の頭の `let` と、`S.○○ =` の書込み |
| `react/forbid-elements` | 素の `<button>`。部品を置く `src/ui/parts.tsx` は除く |
| `complexity` | 分かれ道が 15 を超える関数 |
| `max-lines-per-function` | 50 行を超える関数 |
| `max-lines` | 800 行を超える file。`words.ts` は除く |
| `max-depth` | 入れ子が 3 段を超える所 |
| `max-params` | 引数が 4 つを超える関数 |

### 2. 消えた前の lint との関係

前の画面に当てていた lint は、commit `68a6560c`（PR #434、画面の入れ替え）が、前の画面と一緒に `eslint.config.js` から消した。今の `src/ui`（`check/` を除く）に、前の上限のまま当てた件数は次のとおり。

| 前の規則 | 入れた commit | main `66015fd4` | 列の終わり `85e46e43` | 扱い |
|---|---|---|---|---|
| 素の `<button>` を断る（`no-restricted-syntax`、error） | `902647b8` より前 | 117 | 123 | 戻す。規則は `react/forbid-elements` に替え、一覧の数をほかの種類と分ける。部品の file は除く |
| `complexity` 40（warn） | `909fe096`（#47） | 1 | 1 | 戻す。上限を 15、error に |
| `max-lines-per-function` 650（warn） | 同上 | 0 | 0 | 戻す。上限を 50、error に |
| `max-depth` 3（warn） | 同上 | 2 | 1 | 同じ上限で戻し、error に |
| `max-params` 4（warn） | 同上 | 1 | 3 | 同じ上限で戻し、error に |
| 決まった色の外の Tailwind の色 class を断る（error） | `902647b8` より前、`76136cf6`（#44）で広げた | 0 | 0 | 戻せない。Tailwind を使わなくなり、この形の class が無い。代わりは、列の後の 1 本が見る `next.css` の色の直書き |
| まとめて出し直す `index.ts` を断る（error） | `902647b8` より前 | — | — | 戻さない。守っていた 2 つの folder が無い。今の画面に folder ごとの出口は無い |

測り方: `git show 68a6560c^:eslint.config.js` の規則を、対象の path だけ `src/ui` に替えて写しに入れ、`npx eslint src --format json` の件数を規則ごとに数えた（警告は error に替えた）。`902647b8` は公開した履歴の初めの commit で、それより前は引けない。

### 3. 今ある超過の一覧（`eslint-suppressions.json`、新しい file）

ESLint が持つ一括の除外を使う。file と規則ごとに数を持ち、その数を超えれば落ちる。一覧の数は、次の版を 1 つずつ数え、file と規則ごとに、いちばん大きい数を取る。

| 版 | words | terms | state | button | complexity | 関数の行 | file の行 | 深さ | 引数 |
|---|---|---|---|---|---|---|---|---|---|
| main `66015fd4` | 236 | 31 | 385 | 114 | 21 | 23 | 5 | 2 | 1 |
| 列の終わり（商品 CSV）`85e46e43` | 265 | 42 | 423 | 120 | 27 | 32 | 6 | 1 | 3 |
| レジとつなぐ画面 `92093a36` | 221 | 18 | 396 | 114 | 22 | 24 | 5 | 2 | 1 |
| 時計 `53098b77` | 243 | 45 | 397 | 113 | 21 | 25 | 5 | 2 | 0 |
| 在庫の履歴（「取り消す」を移した版）`6c4123b2` | 250 | 36 | 411 | 119 | 23 | 28 | 5 | 1 | 0 |
| **一覧（file ごとの最大の合計）** | 293 | 68 | 451 | 120 | 30 | 35 | 6 | 2 | 3 |

測り方: それぞれの版の写しに 1 の決まりを入れ、`npx eslint src --suppress-rule <規則>` を 9 つ付けて流し、できた一覧の `count` を足した（`typescript-eslint` は lock と同じ 8.74.0）。実装の時に、その時の main と、まだ入っていない画面の branch の新しい版で数え直し、この表と同じ形の表を PR body に書く。一覧の数を上げるのは、この PR だけ。

- 一覧には、main より多い数と、まだ main に無い file が入る。余りが在ると ESLint は落ちるので、`package.json` の `lint`・`lint:fix` と `lefthook.yml` の eslint の行に `--pass-on-unpruned-suppressions` を付ける。列の後の 1 本が、余りを削って、これを外す。
- 置き場は、ESLint の既定の、repo の根にする。`.prettierignore` に 1 行足す（ESLint が書く形と Prettier の形が違う）。
- `scripts/ci/classify-changes.sh` の、frontend の path の並びに足す。足さないと未知の path になり、一覧を減らすだけの PR が毎回 R3 になる。`scripts/tests/classify-changes.test.sh` の同じ並びにも足す。

### 4. 増えた一覧を断る（`scripts/doc-consistency-check.sh`）

検査 `DEBT` を 1 つ足す。docs の job は、どの PR でも全部の履歴と起点を持って走るので、CI の file は替えない。起点は、今ある `load_plan_scope` の `PLAN_ORIGIN` を使う。起点と HEAD で次の 2 つを数え、増えていれば、名と前後の数を出して ERROR にする。

- `eslint-suppressions.json` の、規則ごとの合計
- `src/`（`src/ui/check/` を除く）の `eslint-disable` と `/* eslint ` の行。3 の 5 つの版は、どれも 6 行（全部 `jsx-a11y`）

起点に一覧が無い時（この PR）は見ない。起点に在って HEAD に無ければ ERROR にする。試験は `scripts/tests/doc-consistency-plan-packet.test.sh` に足す。

### 5. 決まりを緩める差分（`scripts/pr-gate.py`）

`PROTECTED_PATH` に `eslint.config.js` を足し、`scripts/tests/pr-gate.test.py` の `test_protected_paths_stop_no_packet_route` に 1 つ足す。上限を上げる・対象を狭める変更は、R3 の packet と 2 本の審査を通る。lint の引数を持つ `package.json` は、今も `DEPENDENCIES` で R3 になる。

### 6. 文書

- `.claude/agents/writer.md` と `writer-fable.md` の「Minimal implementation」の 3 の終わりに、D-253 の 6 の境を 2 文で足す。`.claude/agents/` は classifier が `rust` と `frontend` を立てるので、`Plan Commit` が `pending` の間に触ると、先走りの検査が落とす。実装の段で入れる。

  > The second place that needs the same behavior is not "for later": before writing it, move the first one into a shared place and use it from both. On-screen sentences and colors go into their one file from the first use (D-253).

- `docs/DEV_WORKFLOW.md` の Verification Gates に、一覧の扱い方を 1 項目足す: 落ちた時は code を直す。直して減ったら `npx eslint . --prune-suppressions` を流し、一緒に commit する。`--suppress-all` と `--suppress-rule` は使わない。取り込みで一覧がぶつかったら、main の側を採ってから `--prune-suppressions` を流す。余りを削るのは列の後の 1 本なので、それまで `--prune-suppressions` は自分が減らした file だけに当てる。
- `docs/quality/review-checklist.md` のカテゴリ 9 の、大きさの行の「増えたことを落とす検査が入るまでは」の句を、「`eslint-suppressions.json` の合計が増えていないか」に替える。
- `docs/agent-guidance/rule-map.md` の D-253 の行の強制を、`npm run lint`・`DEBT`・helper に替える。
- `docs/decision-log.md` の D-254 の Status を、承認の後に直す。

### 7. 並行の仕事への効き方

この PR が入った後に main を取り込んだ画面の lane は、一覧の数を超えて足した分だけ落ち、その分を自分で直す。文は `src/ui/words.ts` に書けば数えない（まだ無ければ、その PR が作る）。裏側と文書だけの lane には効かない。

## Acceptance Criteria

- AC1: 起点の main、列の 5 本の終わり、レジとつなぐ画面、時計の、その時の新しい版に、この PR の `eslint.config.js`・一覧・`package.json` を写しで重ねると、どれも `npm run lint` が exit 0。
- AC2: 写しで、`npx eslint` が、9 つの規則に当たる書き方を、数いっぱいの file か新しい file に 1 つずつ足すと exit 1 になり、足した行を出す。
- AC3: 写しで、`bash scripts/doc-consistency-check.sh` が、一覧の合計を 1 増やす・`eslint-disable` を 1 行足す・一覧を消す、のどれでも `DEBT` の ERROR を出し、file の名だけを替えた一覧では出さない。
- AC4: `eslint-suppressions.json` だけの差分で、classifier が `frontend=true`・`rust=false`・`workflow=false`・`unknown=false` を出す。
- AC5: `git diff <起点> -- src src-tauri` が空。`package.json` の差は `scripts` の 2 行だけで、`package-lock.json` の差は無い。
- AC6: `npm run lint`・`npm run typecheck`・`npm run format:check`・`npm test`・`npm run build`・`bash scripts/tests/run-workflow-tests.sh`・`bash scripts/doc-consistency-check.sh`（引数なしと `--target plan`）が exit 0 で、doc-consistency-check の `ERROR` は 0。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-253・D-254・D-147、`docs/DEV_WORKFLOW.md` の Risk Tiers・Workflow State・Verification Gates・Implementation Rules、`docs/ci.md` の MG-D4
- 必要な設計成果物: updated in this PR（D-254）。画面・DB・command の設計は替えないので要らない
- plan にしかない durable な判断の昇格先: 時期・止め方・整理の順は D-254。一覧の扱い方は `DEV_WORKFLOW.md`
- 前提・制約と延期した design gap: #480 が先に入ること。一覧の余りは、列の後の 1 本が削る。`debt/state` は、状態の持ち方の試し（D-254 の e）の結果で残すかを決める
- 絶対保証の例外と抜け道: 余りの分は、当たる file でだけ増えても落ちない。同じ規則の中で 1 つ減らして 1 つ足す差分は通る。「。」の無い短い断りは `debt/words` に当たらない。`S` を別の名に取ってから書く形は `debt/state` に当たらない。どれも審査の観点（カテゴリ 9）で見る
- 判定: ready。owner に聞く設計の問いは無い

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-253 の 5（今より増えたら落とす） | decision-log | 1・3 | T1・T2 | 画面が替わらないので L3 は無い |
| D-254 の 1（先に入れ、5 本を止めない） | decision-log | 3 | T2 | 余り・色・Rust は、列の後の 1 本 |
| D-254 の 2（一覧に足す・行で外す） | decision-log | 4 | T3 | 同上 |
| D-254 の 2（決まりを緩める） | decision-log | 5 | T4 | 同上 |
| D-253 の 6・D-147（写しは同じ PR） | decision-log・DEV_WORKFLOW Implementation Rules | 6 | `claude-hooks.test.sh`（2 つの写しが同じ） | 英語の写しと日本語の正本が合うかは審査で見る |
| MG-D4（path の分類） | `docs/ci.md` | 3 | T5 | 同上 |
| D-254 の 3・4（整理の順） | decision-log | 無し | 無し | 非対象。それぞれの PR が持つ |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-253 の 5 | 新しい直書きが通る | CLI（写しで流す） | T1 `npx eslint <file>` | 9 つの規則のどれかで、数いっぱいの file か新しい file に 1 つ足しても exit 0 になる |
| D-254 の 1 | 5 本のどれかが、この PR で落ちる | CLI（写しで流す） | T2 `npm run lint` を AC1 の版ごとに | 一覧を main だけの数で作る。`--pass-on-unpruned-suppressions` を外す |
| D-254 の 2 | 一覧に足す・行で外す・一覧を消す差分が通る | CLI | T3 `doc-consistency-plan-packet.test.sh` の `DEBT` | 3 つのどれかで ERROR が出ない。名だけ替えた一覧か、起点に一覧が無い時に ERROR が出る |
| D-254 の 2 | 決まりを緩めた差分が packet なしで通る | unit | T4 `test_protected_paths_stop_no_packet_route` | `eslint.config.js` を R0〜R2 で変えられる |
| MG-D4 | 一覧を減らすだけの PR が R3 になる | CLI | T5 `classify-changes.test.sh` | `unknown=true` か `workflow=true` になる |

計画の時に、写しで確かめた物: 3 の表の版のそれぞれが、一覧を重ねて exit 0。列の終わりの版の `vendor.tsx` と、main の新しい file に「。」の在る文を 1 つ足すと exit 1。行で外すと、ESLint だけでは exit 0 になるので、4 の検査が要る。4 の数え方の試しの script は、一覧に 1 つ足す差分と行で外す差分で落ち、名だけ替えた一覧で通った。
