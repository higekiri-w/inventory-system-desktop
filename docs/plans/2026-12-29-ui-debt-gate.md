# 画面の code に、直書きと大きい関数がこれ以上増えないようにする

## Workflow State

- Risk: R3
- Plan Commit: 158682d178a6aa5033017cf498f6daee96655af3
- Amendments: none

## Risk

Risk: R3

Reason: 保護の範囲（`scripts/pr-gate.py`・`scripts/check-workflow-git.sh`・`scripts/ci/classify-changes.sh`・`.claude/agents/`）と `package.json` に触れる（`docs/DEV_WORKFLOW.md` の Risk Tiers）。アプリの動きと見た目は替えない。

## Goal

画面に直に書いた文・部品を通らないボタン・大きい関数の数が、今より増えたら CI が落ちる。画面をつなぐ列の 5 本を待たずに入れ、5 本の作業は止めない（[D-254](../decision-log.md) の 1）。

Goal Invariant:

### 最小完了条件

- 決めた種類の書き方を足した差分は、直す所の行を示して落ちる。
- まだ main に無い画面の PR（列の 5 本、レジとつなぐ画面の PR #478、時計）は、この PR を取り込んでも、自分の code も一覧も直さずに通る。
- 一覧に足して通そうとした差分、code の注記で外した差分、決まりを緩めた差分が、そのままでは通らない。

### 失敗定義

- 一覧を書き足すだけで、新しい直書きが通る。
- 画面の PR のどれかが、この PR のために、一覧か自分の画面を直す。
- 一覧の file の名を替えただけの差分を、増えたと言う。
- アプリの動き・見た目・試験の期待が替わる。

### 非目的

- 今在る超過を直すこと、一覧の余りを削ること、色の直書きと Rust の関数を見ること。余り・色・Rust は、画面の PR が全部入った後の 1 本（以下「後の 1 本」）が持つ（D-254 の 1）。
- `S` への書込みと file の頭の `let` を断ること。置き場が決まる D-254 の e で足す。
- 新しい依存を足すこと。
- 試験と検査の道具（`src/ui/check/`）に当てること。
- 部品を直に触る所、名の無い数、同じ見出しの 2 か所目を止めること。前の 2 つは D-254 の Alternatives のとおり入れない。3 つ目は、文を移す PR が 0 にした後に検査を足す。

Priority: `Goal Invariant > Acceptance Criteria > supporting evidence`。

## Scope

起点は、置き場の決まりの PR #480（D-253）が入った main。

入れる時は、レジとつなぐ画面か列の 1 本が main に入ったすぐ後にする。後ろの画面の PR は、その時にどのみち画面の code を取り込むので、この PR のために取り込みと確かめ直しが増えない。

### 1. ESLint の決まり（`eslint.config.js`）

`src/**/*.{ts,tsx}` から `src/ui/check/**` と `src/lib/bindings.ts` を除いた所に当てる。`debt/` の 2 つは、AST の形と断る文を渡す小さい関数 1 つを `eslint.config.js` に置いて作る。

| 規則 | 断る物 |
|---|---|
| `debt/words` | 「。」の在る字を、`src/ui/words.ts` の外に書く |
| `debt/terms` | 画面で使わない言葉（`確かめ` の後が `て・る・ら`、`つなが` の後が `ら・り・っ`、`つなぎ直`、`読めません`、`返事がありません`）。`words.ts` にも当てる。断る文に、代わりの言葉の例を書く（確認してください・再接続・取り込めません・応答がありません） |
| `react/forbid-elements` | 素の `<button>`。部品を置く `src/ui/parts.tsx` は除く |
| `complexity` | 分かれ道が 15 を超える関数 |
| `max-lines-per-function` | 50 行を超える関数 |
| `max-lines` | 800 行を超える file。`words.ts` は除く |
| `max-depth` | 入れ子が 3 段を超える所 |
| `max-params` | 引数が 4 つを超える関数 |

同じ所に `linterOptions: { noInlineConfig: true }` を置き、code の注記で lint を外せないようにする。今在る注記 6 行（全部 `jsx-a11y`）が見逃していた分は、3 の一覧に入れる。code は触らないので、注記が効かないという警告が 6 つ出るが、exit は変わらない。

### 2. 消えた前の lint との関係

前の画面に当てていた lint は、commit `68a6560c`（PR #434、画面の入れ替え）が、前の画面と一緒に `eslint.config.js` から消した。今の `src/ui`（`check/` を除く）に、前の上限のまま当てた件数は次のとおり。

| 前の規則 | 入れた commit | main `66015fd4` | 列の終わり `85e46e43` | 扱い |
|---|---|---|---|---|
| 素の `<button>` を断る（`no-restricted-syntax`、error） | `902647b8` より前 | 117 | 123 | 戻す。規則は `react/forbid-elements` に替え、一覧の数をほかの種類と分ける。部品の file は除く |
| `complexity` 40（warn） | `909fe096`（#47） | 1 | 1 | 戻す。上限を 15、error に |
| `max-lines-per-function` 650（warn） | 同上 | 0 | 0 | 戻す。上限を 50、error に |
| `max-depth` 3（warn） | 同上 | 2 | 1 | 同じ上限で戻し、error に |
| `max-params` 4（warn） | 同上 | 1 | 3 | 同じ上限で戻し、error に |
| 決まった色の外の Tailwind の色 class を断る（error） | `902647b8` より前、`76136cf6`（#44）で広げた | 0 | 0 | 戻せない。Tailwind を使わなくなり、この形の class が無い。代わりは、後の 1 本が見る `next.css` の色の直書き |
| まとめて出し直す `index.ts` を断る（error） | `902647b8` より前 | — | — | 戻さない。守っていた 2 つの folder が無い。今の画面に folder ごとの出口は無い |

測り方: `git show 68a6560c^:eslint.config.js` の規則を、対象の path だけ `src/ui` に替えて写しに入れ、`npx eslint src --format json` の件数を規則ごとに数えた（警告は error に替えた）。`902647b8` は公開した履歴の初めの commit で、それより前は引けない。

### 3. 今ある超過の一覧（`eslint-suppressions.json`、新しい file）

ESLint が持つ一括の除外を使う。file と規則ごとに数を持ち、その数を超えれば落ちる。一覧の数は、main と、まだ main に無い画面の PR の全部の HEAD を 1 つずつ数え、file と規則ごとに、いちばん大きい数を取る。

| 版 | words | terms | button | complexity | 関数の行 | file の行 | 深さ | 引数 | `jsx-a11y` |
|---|---|---|---|---|---|---|---|---|---|
| main `66015fd4` | 236 | 31 | 114 | 21 | 23 | 5 | 2 | 1 | 9 |
| 仕入れ `17f0590b` | 240 | 36 | 118 | 24 | 27 | 5 | 2 | 1 | 9 |
| 在庫の履歴 `d04523d9` | 250 | 36 | 119 | 23 | 28 | 5 | 1 | 0 | 9 |
| 棚卸し `ad54f25e` | 257 | 41 | 119 | 26 | 31 | 5 | 1 | 3 | 9 |
| 1 つずつ登録 `cff445fa` | 258 | 41 | 120 | 26 | 32 | 5 | 1 | 3 | 9 |
| 商品 CSV `85e46e43` | 265 | 42 | 120 | 27 | 32 | 6 | 1 | 3 | 9 |
| レジとつなぐ画面 `f84b14c4` | 221 | 18 | 114 | 22 | 24 | 5 | 2 | 1 | 9 |
| 時計 `53098b77` | 243 | 45 | 113 | 21 | 25 | 5 | 2 | 0 | 9 |
| **一覧（file ごとの最大の合計）** | 293 | 68 | 120 | 30 | 35 | 6 | 2 | 3 | 9 |

測り方: それぞれの版の写しに 1 の設定を入れ、`npx eslint .` に、1 の 8 つの規則と、`jsx-a11y` の `click-events-have-key-events`・`no-noninteractive-element-interactions`・`no-noninteractive-tabindex`・`no-static-element-interactions` を 1 つずつ `--suppress-rule` で付けて流し、できた一覧の `count` を規則ごとに足した（`typescript-eslint` は lock と同じ 8.74.0。どの版も exit 0）。`jsx-a11y` の列は 4 つの規則の合計。ほかの規則の誤りは一覧に入らず、exit 1 になる。`--suppress-all` は使わない。

- 実装の時に、この PR の担当が、その時の main と、まだ main に無い画面の PR の全部の HEAD で数え直す。同じ形の表を、版の名と一緒に PR body に書く。
- 後の 1 本が入るまで、一覧を書くのはこの PR だけ。ほかの PR は、減っても触らない。余りが在ると ESLint は落ちるので、`package.json` の `lint`・`lint:fix` と `lefthook.yml` の eslint の行に `--pass-on-unpruned-suppressions` を付け、後の 1 本が外す。
- 置き場は、ESLint の既定の、repo の根にする。`.prettierignore` に 1 行足す（ESLint が書く形と Prettier の形が違う）。
- `scripts/ci/classify-changes.sh` の、frontend の path の並びに足す。足さないと未知の path になり、後の 1 本の後で一覧を減らす PR が、毎回 R3 になる。`scripts/tests/classify-changes.test.sh` の同じ並びにも足す。

### 4. 増えた一覧を断る（`scripts/check-workflow-git.sh`）

検査 `DEBT` を 1 つ足す。この script は保護の path に在り、push のたびに手元で、PR では docs の job で、全部の履歴と起点を持って流れる。起点は、もう引いている `plan_origin` の値を使う。起点と HEAD の `eslint-suppressions.json` を規則ごとに足し、次のどれかなら、名と前後の数を出して ERROR にする。

- 合計が、起点より増えた規則が在る。ただし、起点の `eslint.config.js` に名が無く、HEAD の `eslint.config.js` に名が在る規則は、後から足した規則なので比べない
- `count` に、正の整数でない物が在る（負の数で、足した分を消せる）
- 起点に一覧が在り、HEAD に無い

起点が無い時と、起点に一覧が無い時（この PR）は見ない。試験は `scripts/tests/workflow-git-checks.test.sh` に足す。

### 5. 決まりを緩める差分（`scripts/pr-gate.py`）

`PROTECTED_PATH` に `eslint.config.js` を足し、`scripts/tests/pr-gate.test.py` の `test_protected_paths_stop_no_packet_route` に 1 つ足す。上限を上げる・対象を狭める変更は、R3 の packet と 2 本の審査を通る。lint の引数を持つ `package.json` は、今も `DEPENDENCIES` で R3 になる。

### 6. 文書

- `.claude/agents/writer.md` と `writer-fable.md` の「Minimal implementation」の 3 の終わりに、D-253 の 6 の境を 2 文で足す。`.claude/agents/` は classifier が `rust` と `frontend` を立てるので、`Plan Commit` が `pending` の間に触ると、先走りの検査が落とす。実装の段で入れる。

  > The second place that needs the same behavior is not "for later": before writing it, move the first one into a shared place and use it from both. On-screen sentences and colors go into their one file from the first use (D-253).

- `docs/DEV_WORKFLOW.md` の Verification Gates に、次の 1 項目を足す。

  > 画面の lint が落ちたら、code を直す。後の 1 本（D-254 の 1）が入るまで、`eslint-suppressions.json` に触らない。減っても、そのまま通る。一覧に在る file の名を替える PR も、それまで出さない。その後は、減ったら `npx eslint . --prune-suppressions` を流す。文や関数をほかの file へ移したら、移した先に `--suppress-rule` を当ててから、同じ物を流す。

- `docs/quality/review-checklist.md` のカテゴリ 9 の、大きさの行の「上の 3 行と合わせ、」から終わりまでを、「もう超えている関数と file が、さらに伸びていないか（D-253）」に置き換える。`S` と変数の行は、審査が見るまま残す。
- `docs/agent-guidance/rule-map.md` の D-253 の行の強制を、`npm run lint`・`DEBT`・helper（色と状態の分は文のみ）に替える。
- `docs/decision-log.md` の D-254 の Status を、承認の後に直す。

### 7. 並行の仕事への効き方

この PR が入った後に main を取り込んだ画面の lane は、一覧に在るその file の数を超えて足した分だけ落ち、その分を自分で直す。文は `src/ui/words.ts` に書けば数えない（まだ無ければ、その PR が作る）。前から在る文をもう 1 か所で使う時は、今の表示を呼ぶ。文の移動は b1 でする。ボタンは `parts.tsx` の部品を使い、関数は小さく切り出す。裏側と文書だけの lane には効かない。

## Acceptance Criteria

- AC1: 実装の時の main と、まだ main に無い画面の PR の全部の HEAD に、この PR の `eslint.config.js`・一覧・`package.json` を写しで重ねると、どれも `npm run lint` が exit 0。
- AC2: 写しで、`npx eslint` が、8 つの規則に当たる書き方を、数いっぱいの file か新しい file に 1 つずつ足すと exit 1 になる。file の頭に `/* eslint-disable */` か、複数行の `/* eslint … */` を足しても exit 1 のまま。
- AC3: 写しで、`bash scripts/check-workflow-git.sh` が、一覧の合計を 1 増やす・負の数で相殺する・設定に名の無い規則の除外を足す・一覧を消す、のどれでも `DEBT` の ERROR を出す。file の名だけを替えた一覧、減らした一覧、規則とその一覧を一緒に足した差分では出さない。
- AC4: `eslint-suppressions.json` だけの差分で、classifier が `frontend=true`・`rust=false`・`workflow=false`・`unknown=false` を出す。
- AC5: `git diff <起点> -- src src-tauri` が空。`package.json` の差は `scripts` の 2 行だけで、`package-lock.json` の差は無い。
- AC6: `npm run lint`・`npm run typecheck`・`npm run format:check`・`npm test`・`npm run build`・`bash scripts/tests/run-workflow-tests.sh`・`bash scripts/check-workflow-git.sh`・`bash scripts/doc-consistency-check.sh`（引数なしと `--target plan`）が exit 0 で、doc-consistency-check の `ERROR` は 0。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-253・D-254・D-147、`docs/DEV_WORKFLOW.md` の Risk Tiers・Workflow State・Verification Gates・Implementation Rules、`docs/ci.md` の MG-D4
- 必要な設計成果物: updated in this PR（D-254）。画面・DB・command の設計は替えないので要らない
- plan にしかない durable な判断の昇格先: 時期・止め方・整理の順は D-254。一覧の扱い方は `DEV_WORKFLOW.md`
- 前提・制約と延期した design gap: #480 が先に入ること。一覧の余りは、後の 1 本が削る。状態の決まりは D-254 の e が足す
- 絶対保証の例外と抜け道: 一覧のその file のその規則に余りが在れば、その分だけ、増えても落ちない。同じ規則の中で 1 つ減らして 1 つ足す差分は通る。もう超えている関数と file が伸びることは見ない。「。」の無い短い断りは `debt/words` に当たらない。`words.ts` に文でない物を置くことと、`check/` へ画面の code を移すことは止めない。どれも審査の観点（カテゴリ 9）で見る
- 判定: ready。owner に聞く設計の問いは無い

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-253 の 5（今より増えたら落とす） | decision-log | 1・3 | T1・T2 | 画面が替わらないので L3 は無い |
| D-254 の 1・2（先に入れ、画面の PR を止めない。一覧は 1 か所だけが書く） | decision-log | 3・6 | T2 | 余り・色・Rust は、後の 1 本。ほかの PR が一覧に触らないことは文のみ |
| D-254 の 3（一覧に足す・注記で外す） | decision-log | 1・4 | T1・T3 | 同上 |
| D-254 の 3（決まりを緩める） | decision-log | 5 | T4 | 同上 |
| D-253 の 6・D-147（写しは同じ PR） | decision-log・DEV_WORKFLOW Implementation Rules | 6 | `claude-hooks.test.sh`（2 つの写しが同じ） | 英語の写しと日本語の正本が合うかは審査で見る |
| MG-D4（path の分類） | `docs/ci.md` | 3 | T5 | 同上 |
| D-254 の 4・5（整理の順） | decision-log | 無し | 無し | 非対象。それぞれの PR が持つ |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-253 の 5・D-254 の 3 | 新しい直書きが通る。注記で外せる | CLI（写しで流す。`IIFEs` と `cooked` の設定の行は CI でも見る） | T1 `npx eslint <file>` と、`workflow-git-checks.test.sh` の `LINT-CONFIG` | 8 つの規則のどれかで、数いっぱいの file か新しい file に 1 つ足しても exit 0 になる。`noInlineConfig` を外す。同じ 51 行の関数が、変数に入れる形か、その場で呼ぶ形（`IIFEs`）のどちらかで exit 0 になる。`` `合成\u3002` `` が exit 0 になる。この 2 つの設定のどちらかを元に戻しても `LINT-CONFIG` が通る。801 行の file が、`words.ts` で落ちるか、ほかの名で通る |
| D-254 の 1 | 画面の PR のどれかが、この PR で落ちる | CLI（写しで流す） | T2 `npm run lint` を AC1 の版ごとに | 一覧を main だけの数で作る。`--pass-on-unpruned-suppressions` を外す。どれかの版に、一覧に無い規則の誤り（例: `@typescript-eslint/no-floating-promises`）を 1 つ置いて一覧を作り直しても、exit 0 になる |
| D-254 の 3 | 一覧に足す・負の数で相殺する・消す差分が通る | CLI | T3 `workflow-git-checks.test.sh` の `DEBT` | AC3 の 4 つか、起点の一覧に在る規則の名を設定に書いて増やした時に、ERROR が出ない。AC3 の通る 3 つか、起点に一覧が無い時に ERROR が出る |
| D-254 の 3 | 決まりを緩めた差分が packet なしで通る | unit | T4 `test_protected_paths_stop_no_packet_route` | `eslint.config.js` を R0〜R2 で変えられる |
| MG-D4 | 一覧を減らすだけの PR が R3 になる | CLI | T5 `classify-changes.test.sh` | AC4 の 4 つの値のどれかが違う |

計画の時に、写しで確かめた物:

- 3 の表の 8 つの版のそれぞれに設定と一覧を重ねると、`npx eslint . --pass-on-unpruned-suppressions` が exit 0。余りの無い file（`src/main.tsx`）か新しい file に「。」の在る文を 1 つ足すと、どの版でも exit 1。余りの在る file では exit 0 になる（上の抜け道の 1 つ目）。
- 8 つの規則は、新しい file に当たる書き方を置くと全部落ちた。
- file の頭の `/* eslint-disable */` と、複数行の `/* eslint "debt/words": "off" */` は、どちらも効かず exit 1。
- 4 の数え方の試しの script は、AC3 の落ちる 4 つと `count` が 0 の一覧で落ち、通る 3 つと、起点に一覧が無い時に通った。
