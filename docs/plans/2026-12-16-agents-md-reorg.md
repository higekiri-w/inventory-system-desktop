# Plan Packet: AGENTS.md を入口の要点に絞り、承認の境界を保護つきの別の文書へ移す

lane 1581。owner の決定（2026-12-15・2026-12-16、repo 外の回答台帳 TD-1502・TD-1503・TD-1508・TD-1510・TD-1513・TD-1518・TD-1530）による。TD-1503 は、良いとされる AGENTS.md の形を手本に AGENTS.md を組み直すことを決めた。TD-1502 は、この repo の PR への comment を Coordinator が承認なしで書いてよいことを決め、TD-1508 は、helper の record もその comment に入ることを決めた。TD-1510 は、承認の境界の新しい文書を、入口の file と同じく常設の委任の外に置くことを決めた。TD-1513 は、review の読む範囲の細部を `docs/code_review.md` へ移してよいこと、owner の所感を原文で扱う決まりと最小の実装の 1 行を AGENTS.md に残すこと、Codex が review で実測せずに判定することへの対処を入れることを決めた。TD-1518 は、D-147 の全文を DEV_WORKFLOW の Implementation Rules へ移してよいこと、ただし D-147 の削らないものの句は AGENTS.md の最小の実装の 1 行に入れることを決めた。TD-1530 は、Windows の Codex Desktop から動かすときの読み方（対応表の K4）を AGENTS.md に残すことを決めた。

この計画の第 1 版（`0d8ea7ec`）は、保護の範囲を全部 AGENTS.md に残す形で、入口が短くならなかった。そこで Coordinator の裁定（2026-12-15）に従い、承認の境界の本文を新しい文書へ移し、helper の保護に入れる形に直した。さらに、計画の review round 1（`97888aab` の監査。Codex と Opus の 2 本）と closure round 2・3（`771881d3`・`656c0570` の監査）の指摘、TD-1513・TD-1518・TD-1530 を入れて、この版にした。この packet は計画だけで、AGENTS.md ほかの本体は計画を固定した後の実装で変える。

## Workflow State

- Risk: R3
- Plan Commit: cf207ff9c563d9bd211c0db042ecc7a08868fbe7
- Amendments: none

## Risk

Risk: R3

Reason: [DEV_WORKFLOW](../DEV_WORKFLOW.md#risk-tiers) の R3「保護の範囲に触れる変更」に当たる。`scripts/pr-gate.py` と `.claude/agents/` の 2 file（どちらも保護の path）を変え、保護の範囲の本文（`approval-boundaries`）を新しい文書へ移し、入口の file（`AGENTS.md`・`CLAUDE.md`）を変えるからだ。あわせて、承認の決まり（TD-1502・TD-1508・TD-1510）と review の決まり（TD-1513）を変える。保護の範囲に触れる packet の道なので、Final Review は Double Audit（独立の 2 本）になる（同じ文書の Review Rules）。

## Goal

Goal Invariant: AGENTS.md を、毎回の session で要る入口・command・作業の規則と、入口で知らないと事故になる線だけにする。承認の境界の本文は新しい文書へ移し、helper の保護で今と同じ強さに守る。規則の意味を変えるのは、Scope の「決めた文」の 1〜5（TD-1502・TD-1508・TD-1510・TD-1513）だけにする。規則を直す道（owner の承認の要否と、helper が求める Risk）が今より軽くなるのは、入口の file から印の外の正本へ移す D-147 の全文（TD-1518）と、review の読む範囲の細部（TD-1513）の 2 つだけにする。ほかの規則は、入口に残すか、移した先でも今より軽い道で変えられない所に置く（行ごとの確かめは Design Readiness の「決めたこと」の 3）。

### 最小完了条件

- AGENTS.md は 200 行未満で、byte は今の 6 割ほどになる（未実測。合否には使わない）。上から、入口・command・作業の規則・owner に聞くことの一覧・記録の置き場・安全・npm の順に読める。
- 承認の境界の本文は `docs/agent-guidance/approval-boundaries.md` の印の中にある。packet なしの道で印の中を変える PR は、今と同じく helper が止めて R3 に回す。AGENTS.md には、依頼の範囲と owner に聞くことの短い一覧（印つき）、本文を先に読む場面、本文への link が残る。
- 今の規則の 1 つ 1 つが、Scope の対応表の置き場で見つかる。意味は、「決めた文」の所だけが変わり、ほかは今と同じ。消した規則は、同じ規則を持つ正本が 1 か所だけ残る。
- Coordinator が、helper の record を含む PR への comment を、owner の承認なしで書ける。ただし、owner の承認や PASS を表す record は、その承認か PASS があるときだけ書く。label・thread の状態・close・Ready・merge・`r4` には、今のまま owner の承認が要る。
- review の判定は、主張ごとに実測か反例の操作列を持ち、実測していない主張は `未実測` と書かれる（TD-1513）。

### 失敗定義

- 今の規則のどれかが、対応表に無いまま消えるか、「決めた文」のほかで意味が変わる。
- 移した承認の境界が、今より軽い道で変えられるようになる。つまり、packet なしの道で印の中を変えられる、または常設の委任でこの文書を owner の承認なしに変えられる（TD-1510）。
- Goal Invariant に挙げた 2 つのほかに、規則を直す道が今より軽くなる。
- helper の record の形・gate の判定・`PROTECTED_PATH` が変わる。
- 既存の試験を弱める・消すことで合わせる。
- 同じ規則が 2 つの file に残り、食い違える余地が増える（D-147 の削らないものの句を AGENTS.md の 1 行と DEV_WORKFLOW の全文の両方に置くのは、TD-1518 による例外）。
- 両方の agent に効く規則を、Codex が読まない所か、読む場面の決まっていない所へ移す。

### 非目的

- record の形・gate の判定・`PROTECTED_PATH`・classifier を変えること。helper で変えるのは保護の定義の付け替えだけ。
- Safety と npm 供給網ガードを AGENTS.md の外へ移すこと（理由は Scope の「Safety と npm 供給網ガードの扱い」）。
- DEV_WORKFLOW・AGENT_OPERATING_MANUAL・code_review・merge-evidence を組み直すこと。直すのは、移して来る文、入口に残す規則の写しを入口への link にする所、link の付け替え、「決めた文」だけ。
- 常設の委任の前の classifier の確かめを helper に移すこと（Design Readiness の延期した所）。
- backlog の「重複 7 種」のうち、この lane で扱わないもの（直接 merge の禁止の 2 か所・独立性・固定の問い）。
- 製品の code と画面。repo の外の手元の checklist と発注の雛形（Coordinator が別に直す）。
- 行数や byte の数を目的にすること。各行は、推測できない事実か、入口で知らないと事故になる線かで残すかを決める。

## Scope

### 決めた文

承認の決まりと review の決まりを変える文は、この節の 1 か所にまとめる。実装はこの文をそのまま入れ、Design Readiness・AC・Test Plan はここを引く。計画を固定した後にこの節を変えると、helper の `plan_drift` が Scope の違いとして止める（`scripts/pr-gate.py` の `plan_sections` は Scope・Acceptance Criteria・Contract Ledger を比べ、Design Readiness は比べない）。

1. 新しい文書の「GitHub への書込み」（対応表の A6。TD-1502・TD-1508）を次の文にする。
   - 「PR のレビューの依頼は、その PR への指摘の投稿を含む。この repo の PR への comment（issue comment。review の報告・helper の record・Writer の記録を含む）は、Coordinator が承認なしで書いてよい（TD-1502・TD-1508）。ただし、owner の承認や PASS を表す record（`--kind r4` と `--kind manual` の pass、`--reuse-approval`）は、その承認か PASS があるときだけ、その pointer を添えて書く。label・thread の状態・Ready・merge・close は、別の明示の承認に従う。」
   - 文の範囲は次のとおりで、文書には足さない。comment は PR の会話の issue comment を指し、GitHub の正式な PR review（`gh pr review`）は含まない。helper は、今の head に本文のある PR review があると同期の record を止める（対応表の A7d）ので、PR review は今のとおり review の依頼の範囲の指摘にだけ使う。Issue（PR でないもの）への書込みは、今のとおり外部の操作として承認が要る（A2）。comment の削除と他人の comment の編集も今のまま。
2. 新しい文書の「owner へ送る問い」（A7a。TD-1502）: 今の列の最後の「PR の label・thread 状態・close・issue comment といった外部書込み」を「PR の label・thread の状態・close といった外部への書込み」にする。列のほかの項目は子の箇条書きに分けるだけで、文を変えない。
3. 新しい文書の「常設の委任」（A7i・A7j。TD-1510）の 2 文を、次のとおりにする。
   - 今の文: 「…入口の file（file 名が大文字小文字を問わず `AGENTS.md`・`CLAUDE.md` のもの）を含まないことを確かめ…」と「入口の file を変える PR と検査の code の R2 は owner の Ready・merge の承認を待つ。」
   - 変えた後の文: 「…入口の file（file 名が大文字小文字を問わず `AGENTS.md`・`CLAUDE.md` のもの）と承認の境界の文書（`docs/agent-guidance/approval-boundaries.md`）を含まないことを確かめ…」と「入口の file・承認の境界の文書を変える PR と検査の code の R2 は owner の Ready・merge の承認を待つ。」
4. record の承認を書いた案内の文を、1 の文に合わせる（TD-1508）。どれも印の外の文で、merge-evidence の 2 か所は `stale-evidence` の印の外にある。
   - `docs/agent-guidance/merge-evidence.md` の状態と非CI記録の「commentへの書込みは当該PRの記録更新の明示承認範囲で行う。」を消す。
   - 同じ文書の実行手順の「以下のrecord/Ready/mergeはその操作のowner指示を得てから実行する。」を、「以下の Ready・merge は、その操作の owner の承認を得てから実行する。record は Coordinator が承認なしで書く。ただし、owner の承認や PASS を表す record は、その承認か PASS があるときだけ、その pointer を添えて書く（承認の境界。TD-1502・TD-1508）。」に置き換える。
   - `.codex/README.md` の PR evidence helper の「record/Ready/mergeは既存の明示承認範囲だけで実行する。」を、「record・Ready・merge の承認の要否は、承認の境界と merge-evidence の実行手順に従う。」に置き換える。
   - 2 つの置き換えの文の「承認の境界」は、実装の版で `docs/agent-guidance/approval-boundaries.md` への link にする。
5. `docs/code_review.md` の Verification Rules の最初の項目に、次の文を置く（TD-1513）。「判定（finding と、問題が無いという判定の両方）の前に、主張ごとに実測（command と出力）か反例の操作列を示す。実測していない主張は `未実測` と書く。」

### 新しい AGENTS.md の骨組み

見出しの名と順は、保護の定義と既存の試験が引く所を保つ。つまり `## Session Start`・`## Working Rules`・`## Decision and Approval Boundaries`・`## Memory Model`・`## Safety`・`## npm 供給網ガード（D-030）` を残し、Safety の直後に npm の節を置き、npm の節を最後にする。新しく足す見出しは `## Commands` の 1 つで、`## Workspace Access` はなくなる。行と byte は目安で、目的にしない（未実測。実装の後に `wc -l -c AGENTS.md` で測って PR に書く）。

| 順 | 節 | 1 行の要旨 | 行の目安 | byte の目安 |
|---|---|---|---|---|
| 0 | 見出しと冒頭 | 何の repo か、製品の正本は `docs/` | 3 | 約 150 |
| 1 | Session Start | 唯一の入口（D-034）。状態を正本から読む手順、作業ごとに読む表（review の行は Contract Audit の句を残し、ほかの細部は code_review.md へ送る）、要るときに読む正本、repo の外の Skill の読み方、指示の置き場の決まり、R3/R4 の fail-closed | 約 20 | 約 3,300 |
| 2 | Commands（新） | WSL の checkout と cwd、`cargo slot`、docs の検査、gate の選び方と hosted の run の使い方、Windows の Codex Desktop から動かすときの読み方（K4。今の 1 行を文を変えずに置く） | 約 7 | 約 1,600 |
| 3 | Working Rules | 層、merge は helper 経由（保護）、振舞いとテスト（保護）、文の決まりの参照 1 行、Plan Packet の数値の主張（W9）、継ぎ足さない、安全の境界を緩めない（保護）、最小の実装の 1 行（全文の置き場、削らないものの句、D-156 の 2 句目）、使い手に押しつけない、owner の所感は原文で扱う | 約 18 | 約 3,500 |
| 4 | Decision and Approval Boundaries | 保護（`approval-entry`、節の本文全体）。依頼の範囲、owner に聞くことの一覧、本文を先に読む場面と本文への link | 約 12 | 約 1,500 |
| 5 | Memory Model | 完了・現在地・進捗・事実・決定・関門の置き場を 1 か所に | 約 5 | 約 500 |
| 6 | Safety | そのまま（保護） | 11 | 1,068 |
| 7 | npm 供給網ガード（D-030） | そのまま（保護） | 8 | 698 |

合計の目安は約 86 行・約 12,300 byte で、今の約 6 割になる（未実測）。Commands の目安のうち約 700 byte は K4 の 1 行だ（`rg -F -- '--lines START:END <path>' AGENTS.md | LC_ALL=C wc -c` の出力 `707`、2026-12-16）。今は 91 行・19,505 byte ある（`wc -l -c AGENTS.md` の出力 `91 19505 AGENTS.md`、2026-12-15）。節ごとの byte は `LC_ALL=C awk '/^## /{if(name)printf "%d %s\n", n, name; name=$0; n=0} name{n+=length($0)+1} END{printf "%d %s\n", n, name}' AGENTS.md` で測り、Session Start 3508・Working Rules 5709・Decision and Approval Boundaries 6734・Workspace Access 1259・Memory Model 384・Safety 1068・npm 供給網ガード 698 だった。承認の境界の印の範囲の本文は 6637 byte ある（`awk` で印の間を切り出して `LC_ALL=C wc -c`）。

半分より多く残るのは、毎回読む必要がある規則を残すからだ。Session Start は唯一の入口（D-034）で、R3〜R4 の行と fail-closed は試験も引く。Safety と npm 供給網ガードは、command を流す前に知らないと事故になる線だ。Working Rules の保護の 3 項目は、変えずに残す。owner の所感を原文で扱う決まりと最小の実装の 1 行は、TD-1513・TD-1518 で残す。W9 と K4 は、入口から出すと直す道が軽くなるので残す（「決めたこと」の 3）。

入口の一覧（`approval-entry` の印の中）には、次の 8 行を置く。文は実装の版で決めるが、どの行も本文（新しい文書）の規則の言い換えで、本文より緩い言い方にしない。

- 依頼の範囲: 質問・説明・調査・review・計画の依頼は、その範囲の確かめと報告まで。変更・修正の依頼は、範囲の中の手元の編集と相応の検証まで。同じ作業・操作の範囲内では、既にある明示の承認を引き継ぐ（A1）。
- Ready・merge（名指しの束の承認と常設の委任は本文）と、R4 の `r4`
- PR の label・thread の状態・close。PR への comment（helper の record を含む）は Coordinator が承認なしで書いてよいが、owner の承認や PASS を表す record は、その承認か PASS があるときだけ書く（「決めた文」の 1）
- 破壊的な操作、外部の操作、高い費用、大きな範囲の拡張、Codex の sandbox の設定の変更（A2・A7b）
- 目的・製品の振舞い・受け入れるリスク・予算・優先順位・範囲の変更
- 店の事実と、実機でしか確かめられない挙動（Windows の L3 を含む）
- 入口の file（`AGENTS.md`・`CLAUDE.md`）と承認の境界の文書を変える PR（TD-1510）
- 本文（新しい文書）を先に読む場面: 作業を止める・縮める・延ばすとき、承認を引き継げるか、求める必要があるかを決めるとき、PR への書込み・委任・Human Gate・owner への問いに当たるとき。ここに無い操作も、本文が owner に送るとするものは owner が決める。

1 行目は、入口だけで依頼の範囲を決められるように置く。最後の行の場面は、A1・A2（承認を引き継ぐのは同じ作業・操作の範囲内だけで、同じ作業の別の外部の操作は改めて確かめる）、A4（許可済みの作業を終えてから承認を求める）、A5（疲労を理由に作業を縮めない）を、判断の前に本文で読ませるためのものだ。

### 新しい文書 `docs/agent-guidance/approval-boundaries.md`

- 見出し 1 は `# 承認の境界` の 1 つで、最初の見出し 2 より前に置く（D-185 の `regions` の決まり）。
- その下に、親の文書とこの文書をいつ読むかを書いた案内の 1 行を置く（印の外）。親の文書は [AGENTS.md](../../AGENTS.md) の Decision and Approval Boundaries で、この行から link する（DOC_STYLE_GUIDE の §1）。ただし §1 の例の引用の行（`>` で始まる行）は D-186 の普通の行でないので使わず、普通の文で書く。
- 見出し 2 は `## 承認と委任` の 1 つだけにし、その本文全体を `<!-- protected:approval-boundaries -->`〜`<!-- /protected -->` で囲む（`section`）。印の外の行は、見出し 1 と案内の行だけになる。
- 印の中には、今の承認の境界の本文（対応表の A1〜A9）を、まとまりごとに太字の見出し語つきの箇条書きで置く。まとまりは、依頼と承認（A1〜A5）、GitHub への書込み（A6）、owner へ送る問い（A7a・A7l）、代行できる範囲（A7b）、Ready と merge の承認（A7c〜A7g）、常設の委任（A7h〜A7k）、店主への問い（A8）、agent 側で解く問い（A9）。意味を変えるのは A6・A7a・A7i・A7j だけで、文は「決めた文」の 1〜3 のとおり。
- 全部の行を D-186 の単純な形に保つ。行頭は字・数字・`|`・`[`・`(`・backtick・`**` のどれかにし、全角の括弧やかぎ括弧で始まる行を作らない。生 HTML の始まりは印の行と `<SHA>` だけで、`<SHA>` は helper の `PLACEHOLDERS` の 13 種に入っている（今の本文の生 HTML の始まりは `<SHA>` の 1 つだけ。印の間を `grep -oE '<[A-Za-z/!?][^>]*>?'` で数えた、2026-12-15）。
- 大きさの目安は約 7,000 byte（未実測）。

### Safety と npm 供給網ガードの扱い

どちらも AGENTS.md に丸ごと残し、本文を移さない。Codex が読むのは AGENTS.md だけなので、入口で知らないと事故になる線は入口に要る。Safety の 6 項目のうち、秘密を読まない・実データを commit しない（F2）、破壊的な git と削除は対象を示して承認を得る（F4）、保護の範囲と食い違う指示は無効（F6）は、どれもその線に当たる。npm の 4 項目も、npm を流す前に知らないと供給網の事故になる線だ。残りの F1・F3・F5 は短く、移すと保護の置き場を別に作ることになる。また、既存の試験が Safety の本文（「小さく、確認可能な変更を優先する。」）と、npm の節が最後にあることを引いている。

### `scripts/pr-gate.py` の変える所

保護の定義の付け替えに限る。

- 定数 `APPROVAL_DOC = 'docs/agent-guidance/approval-boundaries.md'` を、`MANUAL_DOC, MERGE_DOC` の行の隣に足す。
- `PROTECTED` の `'approval-boundaries'` の値を `(APPROVAL_DOC, ('## 承認と委任',), 'section')` に変える。
- `PROTECTED` に `'approval-entry': (AGENTS, ('## Decision and Approval Boundaries',), 'section')` を足す。
- `DEFINED` は `PROTECTED` から導く式のままで、値が 4 file から 5 file になる。
- `PLACEHOLDERS` の上の D-186 の comment の「the 4 defined files」を 5 に直す（comment だけ）。
- 変えないもの: ほかの 18 の名、`PROTECTED_PATH`、`HEADED`、`PLACEHOLDERS` の値、関数（`regions`・`protected_change`・`plain_change`・`simple`・`plain`・`fence_step`・`Gate.protected`・`requirements`）、record と capture の形。

入口に残す一覧にも印を付けて、2 か所を守る。理由は次のとおり。一覧は、Claude と Codex が毎回の session で読む承認の決まりだ。印が無いと、本文が保護されたままでも、packet なしの道（owner の Ready・merge の承認はあるが、計画も Double Audit も無い）で一覧だけを緩められ、入口で読む人は緩い決まりを見る。印を付ければ、一覧の変更も本文と同じく R3 になる。費用は、一覧を直すたびに R3 が要ることで、一覧は承認の決まりが変わるときにしか変わらないので小さい。`section` にするので、`## Decision and Approval Boundaries` の節には印の外の行が残らない。

### classifier と常設の委任の確かめ

新しい文書の path を classifier に渡した結果は、ハーネスの文書の形だった。

- command: `printf '%s\n' docs/agent-guidance/approval-boundaries.md | bash scripts/ci/classify-changes.sh --files-from-stdin`
- 出力: `rust=false rust_drift=false frontend=false docs=true env=false generated=false traceability=false workflow=true unknown=false`（2026-12-15 と 2026-12-16 に同じ。`docs/agent-guidance/*` の行に当たる）
- `PROTECTED_PATH` には当たらない（`python3 -I -B` で `scripts/pr-gate.py` を読み込み、`PROTECTED_PATH.fullmatch` が `False`、2026-12-16）。

だから、委任の条件の文で名指して外さなければ、この文書は D-185 の常設の委任の条件（全部がハーネスの文書、入口の file でない）に入る。helper の側では、変える場所ごとに次のようになる。どれも、`scripts/pr-gate.py` を読み込み、`PROTECTED` を手元の値だけ付け替えて、合成の文書で `plain_change` と `protected_change` を呼んで確かめた（2026-12-15、`python3 -I`。tracked の file は変えていない）。計画の review round 1 の Codex も、隔離した写しで同じ結果を得た。

- 印の中を変える: `印の範囲の本文が違う（approval-boundaries）` で止まり、R3 に回る。R3 は常設の委任の外なので、今の決まりで止まる。
- 同じ節で、終わりの印の後に 1 行を足す: `印の対が節の本文全体を囲んでいない（approval-boundaries）` で止まる。
- 見出しを足す: D-186 の普通の行の決まりで止まる（見出しの行は普通の行でない）。
- 最初の見出し 2 より前の普通の行を足すか書き換える（見出し 1 の前と案内の行を含む）: helper は止めない（どちらの関数も `None` を返した。見出し 1 の前は round 1 の Codex が確かめた）。委任の条件の文が無ければ、ここだけが、R1 の常設の委任で owner の承認も review も無しに merge できる所になる。

そこで、この所を変える PR も、Coordinator が owner の Ready・merge の承認を待つようにする（TD-1510、「決めた文」の 3）。2 文は、承認の境界の文書を、常設の委任が含まない file の列（入口の file と同じ列）と、owner の Ready・merge の承認を待つ PR の列の両方に名指す。だから、この文書のどの行を変える PR も owner の承認を待つ。2 文は印の中にあるので、2 文から文書を外す PR は helper が止めて R3 に回す。これで、移した後も、入口の file にあった今と同じ強さになる。

### 触る file

19 項目で、path は 21（既にある 20 file と新しい 1 file）。

1. `AGENTS.md`: 上の骨組みと下の対応表のとおりに組み直す。`## Decision and Approval Boundaries` の本文を、`approval-entry` の印で囲んだ一覧に置き換える。`safety`・`npm-supply-chain`・`merge-via-helper`・`no-weakening-tests`・`no-patching-boundaries` の印の範囲は byte で変えない。全部の行を D-186 の単純な形に保つ。
2. `docs/agent-guidance/approval-boundaries.md`（新）: 上の形で作る。
3. `scripts/pr-gate.py`: 上の「変える所」だけ。
4. `scripts/tests/pr-gate.test.py`: 新しい試験を Protected の class に 2 つ足す（Test Plan の `test_moved_approval_boundaries_stay_protected` と `test_approval_entry_stays_protected`）。既存の試験で変えるのは次の 2 行だけだ。1 つ目は、`test_defined_files_hold_every_protected_name` の `g.DEFINED` の期待の集合に新しい文書を足す行（守る file が増えるので、期待を広げる向きの直し）。2 つ目は、`test_defined_file_plain_changes_pass` が普通の文を挿す所の `at='## Memory Model\n'` を `at='## Working Rules\n'` にする行で、再編の後は `## Memory Model` の直前が `approval-entry` の終わりの印より後ろ（承認の節の印の外の末尾）になり、helper がそこへ足した文を正しく拒むので、挿す所を印の無い Commands の末尾へ移す。2 つ目は期待（R1 で止まらないこと）・保護の判定・試験の件数を変えない。
5. `scripts/tests/classify-changes.test.sh`: 新しい文書の path を classifier に渡し、9 つの flag の全部（`docs`・`workflow` が true、ほかの 7 つが false）を確かめる所を足す。既にある列と確かめは変えない。
6. `docs/DEV_WORKFLOW.md`: Implementation Rules に D-147 の全文を移す（TD-1518）。移すのは今の AGENTS.md の項目から D-156 の 2 句目を除いた文で、Writer の定義の写しの元になる。Plan Packet Rules の「数値の主張は測定の command と出力を併記するか `未実測` と書く（D-062）。」は、AGENTS.md に残す W9 の写しなので、W9 への link（`../AGENTS.md#working-rules`）を持つ参照の 1 行に置き換える。AGENTS.md の Decision and Approval Boundaries を「委任の項目」「委任の範囲」「問い合わせの行き先」として引く印の外の 4 か所（Risk ごとの最小の流れの R0・R1 の行、Wave Operation、Draft・Ready・merge、承認依頼）を、新しい文書への link に付け替える。`stop-cases` ほか印の範囲は変えない。
7. `docs/code_review.md`: Verification Rules に 2 つの直しを入れる。1 つ目に、Review entry の段落を、Session Start の review の行から移す細部（発注が範囲を決めた review はその範囲から始め、Session Start の全体の読書経路を踏まない、具体的な欠陥の根拠があれば範囲の外も読み理由を書く、修正の確認は前回の findings・修正差分・影響する契約から始める、重大度と出力の形は範囲に関わらずこの文書）で書き直す。今の段落の「Review entry follows `AGENTS.md` `Session Start`.」は Session Start の review の行と互いを指し合うので消し、重なる文（closure の始め方ほか）は 1 つにする。2 つ目に、「決めた文」の 5 を最初の項目に置く。
8. `.claude/agents/writer.md`・`.claude/agents/writer-fable.md`: 「intended copy of the D-147 item in `AGENTS.md` Working Rules; change it in `AGENTS.md`, …」の 1 文の `AGENTS.md` の 2 か所を、`docs/DEV_WORKFLOW.md` の Implementation Rules に付け替える（写しの本文は変えない）。
9. `CLAUDE.md`: AGENTS.md と重なる 2 文を消す（対応表の C1・C2）。`## owner への問い` の節は、確かさの区別の参照「AGENTS.md の confirmed / candidate / precondition-dependent」の参照先を承認の境界の文書に付け替えるだけで、文の中身は変えない（D-179）。
10. `.codex/README.md`: PR evidence helper の承認の文を「決めた文」の 4 にする。
11. `docs/agent-guidance/merge-evidence.md`: 「決めた文」の 4 の 2 か所を直す。Helperの境界の「常設の委任は AGENTS.md の Decision and Approval Boundaries の委任の項目」（AGENTS.md への link つき）を、新しい文書の常設の委任への link に付け替える。どれも `stale-evidence` の印の外。
12. `docs/AGENT_OPERATING_MANUAL.md`: AGENTS.md の Decision and Approval Boundaries を引く印の外の 2 か所（座組の表の Human Gate の行、§5.6 の 4）を、新しい文書への link に付け替える。
13. `docs/quality/review-checklist.md`: PR 操作の承認の行の参照先を新しい文書にする。
14. `.agents/skills/inventory-code-review/SKILL.md`: 承認の範囲の行の link を新しい文書にし、TD-1502 に合わせて issue comment を「別の明示承認が要る」の列から外す。reviewer の投稿は、今のとおり依頼の範囲の指摘だけ。comment の削除と他人の comment の編集には、今のとおり承認が要る。`.claude/skills/inventory-code-review` は同じ本文への symlink（mode 120000）なので、別には直さない。
15. `docs/TOOLING_SKILL_COMMANDS.md`: `../AGENTS.md#workspace-access` を `../AGENTS.md#commands` に付け替える。
16. `docs/agent-guidance/README.md`: 「仕事の入口と権限は AGENTS.md」を、入口は AGENTS.md の Session Start、承認と委任の本文は新しい文書、と分かる文に直し、この directory の file の一覧に新しい文書の行を足す。`docs/agent-guidance/shared.md`: 「AGENTS.md が共通の権限…を所有する」を、権限の本文は新しい文書にあると分かる文に直す。
17. `docs/agent-guidance/rule-map.md`: 常設の委任の行の正本を新しい文書にする。「エージェントへの指示の置き場」の行を 1 つ足す（正本は AGENTS.md の Session Start の 1 行、強制は文のみ）。
18. `docs/decision-log.md`: 新しい D を足す。番号は、起票の時点の次の D-192 を予約する。並走の lane が先に同じ番号で merge したら、この lane が merge の前に採り直す。D-192 に書く中身の一覧はこの項目だけが持つ。組み直しの理由、置き場の決まり（共通の規則は AGENTS.md とそこからの link、Claude だけの補助は CLAUDE.md、Codex だけの補助は `docs/agent-guidance/` と `.codex/README.md`、承認の境界の本文は保護つきの別の文書、入口には印つきの一覧）、owner の決定（TD-1502・TD-1503・TD-1508・TD-1510・TD-1513・TD-1518・TD-1530、2026-12-15・2026-12-16）、「決めた文」の決定、Design Readiness の「決めたこと」の 1〜8、第 1 版と計画の review からの直し（Coordinator の裁定）、手本の出所、棄却した案。過去の entry に `Superseded in part by: D-192` の行を足す: D-093（(2) の行き先の列のうち issue comment と、行き先の置き場）、D-147（規則の正本を AGENTS.md の 1 項目とした所）、D-156（(2) の 1 句目の置き場）、D-185（(3) の委任の外の file と、範囲の正本の置き場）。
19. `docs/backlog.md`: 「ハーネスの文書の軽い道で進める follow-up」の (1) に、AGENTS.md と CLAUDE.md の中の Memory Model の重複は D-192 で 1 つにした、と書き足す（残りの重複は (1) に残す）。

### 照らすだけで変えない file

確かめた結果、次は変えずに済む。

- `scripts/ci/classify-changes.sh`: 新しい文書は今の `docs/agent-guidance/*` の行で `workflow=true` になる。`scripts/doc-consistency-check.sh`: FL の対象の path の列 `docs AGENTS.md CLAUDE.md` が新しい文書を含む。
- `scripts/tests/reading-order-drift.test.sh`: Session Start の R3〜R4 の行と fail-closed、AGENTS.md の「直接UI merge」と「残存リスク」（W1）を残す。`codex-safe-wrappers.test.sh`: 新しい文書は `docs/` の下で、wrapper の allowlist（`docs/*`）で読める。`doc-consistency-plan-packet.test.sh`: AGENTS.md を path として使うだけ。`ci-workflow.test.sh`: DEV_WORKFLOW の CI の契約の文（CI-TRIGGER-D1 ほか）に触れない。
- `scripts/tests/pr-gate.test.py` の既存の試験: AGENTS.md の本文から引く所を全部残すので、Scope の 4 の 2 行のほかは書き換えずに通る。引く所は、1 行目の `# AGENTS.md`、3 行目の冒頭の文、`## Session Start`、`## Working Rules` の直後の空行、`## Memory Model`、`## Safety` の直後の空行、Safety の「小さく、確認可能な変更を優先する。」、`no-weakening-tests` の印の範囲、Safety の終わりの印の直後の npm の節、file の最後の印が `npm-supply-chain` であること。
- DEV_WORKFLOW の `stop-cases` と AGENTS.md の `no-patching-boundaries`: どちらも「AGENTS.md の Decision and Approval Boundaries」を名で引く。この節は AGENTS.md に残り、印つきの一覧から本文へ link するので、引く先は切れない。印の範囲の本文を変えずに済む。
- `.agents/skills/test-design/SKILL.md`: 「AGENTS.md の数値主張規則と同一趣旨」が引く W9 は AGENTS.md に残るので、引く先は変わらない。
- `docs/templates/windows-l3.md`（所感の原文の扱いを `AGENTS.md#working-rules` で引く）と、`.claude/agents/` の reviewer・reviewer-fable・consult-fable（D-156 の 2 句目の写し）: W14 と D-156 の 2 句目は AGENTS.md の Working Rules に残るので、引く先も写しの元も変わらない。
- `docs/PROJECT_HANDOFF.md`・`README.md`・`.claude/rules/` の 2 file・`.claude/commands/` の 2 file・ほかの `.agents/skills/` の SKILL・function-design の「使い手に押しつけない」の引用（W13 は AGENTS.md に残る）。`rg -n 'AGENTS\.md' --glob '!docs/archive/**'` の当たりを 1 つずつ照らした（2026-12-15）。
- dated の記録（`docs/plans/`・`docs/research/`・`docs/archive/`、decision-log の過去の entry の本文）は直さない。

### 今の規則の置き場の対応表

今の AGENTS.md と、重なる CLAUDE.md の規則を、出てくる順に 1 行ずつ並べる。「保護」の列は今の印の名。扱いは、そのまま（文を変えない）・短く（意味を変えずに言い回しを詰める）・分ける（子の箇条書きに分ける）・移す・消す・意味を変えるのどれかにする。「新しい文書」は `docs/agent-guidance/approval-boundaries.md` の `## 承認と委任` の印の中を指す。

| ID | 今の置き場と規則の要旨 | 保護 | 再編の後の置き場 | 扱いと理由 |
|---|---|---|---|---|
| H1 | 冒頭: 何の repo か、製品の正本は `docs/` | — | 冒頭 | そのまま。既存の試験が 3 行目を普通の文として引く |
| S1 | Session Start: この節が唯一の入口（D-034）、依頼が質問・新規・再開のどれかを見分ける | — | Session Start | そのまま |
| S2 | 状態は写しでなく正本から読む（D-145 (1)）、fetch・log・PR の一覧・helper の status の引き方 | — | Session Start | そのまま |
| S3 | handoff・memory・前の調べの値は、行動の根拠にする前に正本で引き直す | — | Session Start | そのまま |
| S4 | 表から資料を選び、既読で変わらない文書を読み直さない | — | Session Start | そのまま |
| S5 | 作業ごとに読む表（質問と調査、R0〜R2、R3〜R4、review、Ready と merge） | — | Session Start と code_review.md の Review entry | 短く。review の行は、読む資料の列と、「発注書が読む範囲を指定した review も、R3/R4 の Contract Audit が求める設計正本は範囲に関わらず読む」の句を残す（TD-1513）。ほかの細部（範囲から始め全体の読書経路を踏まない、具体的な欠陥の根拠で範囲の外を読み理由を書く、修正の確認の始め方、重大度と出力の形）は code_review.md の Review entry へ移す（TD-1513）。R0〜R2 と R3〜R4 の行に、実装するときは DEV_WORKFLOW の Implementation Rules を読む、を足す。R3〜R4 の行の Workflow State・完全・実装と再開の語は残す（reading-order-drift の試験が引く） |
| S6 | 要るときに読む正本（project-memory・ARCHITECTURE・FUNCTION_DESIGN・DB_DESIGN・SCREEN_DESIGN と design-system・DEV_SETUP_CHECKLIST）、PROJECT_HANDOFF は案内、backlog と archive は該当の作業だけ | — | Session Start | 分ける。いつ読むかを添えた箇条書きにする |
| S7 | 座組・effort は座組表、Codex の補助は `docs/agent-guidance/`、Claude の補助は CLAUDE.md、モデルの補助は共通の承認・品質の条件を変えない | — | Session Start | 短く。指示の置き場の決まり（D-192）の 1 行にする。`docs/agent-guidance/` には Codex の補助と、両方の agent が読む merge-evidence・承認の境界を置くと書き、Codex の補助の置き場に `.codex/README.md` を足す |
| S8 | R3/R4 は計画を固定するまで実装・Ready しない、Workflow State の不在・曖昧・不正は fail-closed、古い日付だけで blocker を解かない | — | Session Start | そのまま。reading-order-drift の試験が fail-closed を引く |
| W1 | merge は helper 経由、直接 UI merge の禁止、残存リスク | merge-via-helper | Working Rules | そのまま |
| W2 | `UI -> CMD -> BIZ -> IO/MNT` を保ち、CMD を薄く、業務規則を BIZ に置く | — | Working Rules | そのまま |
| W3 | 振舞いの変更に意味のあるテストと ID、既存テストを不都合で弱めない | no-weakening-tests | Working Rules | そのまま |
| W4 | gate の選び方（DEV_WORKFLOW と ci.md）、実装中は対象の test、push ごとの Draft の hosted の `Merge gate` を merge の根拠にして Ready で回し直さない（D-145 (9)）、full は要るときだけ、成功した検証の繰り返しには理由 | — | Commands | 移して短く |
| W5 | docs の検査と active plan の `--target plan`、Rust・frontend・bindings・traceability の command は Verification Gates を見る | — | Commands | 移す |
| W6 | 完了は PR と git log、現在地は helper の status、進捗は handoff、Plans は関門・ブロッカー・製品の決まっていない判断だけ（D-145 (12)）、参照先が変われば PROJECT_HANDOFF を同期する | — | Memory Model | 移して、今の Memory Model と 1 つにする（同じ置き場の文が 2 か所にあった） |
| W7 | commit と PR の文は DEV_WORKFLOW の Commit / PR Messages、review は code_review.md | — | Working Rules | 短く。W8 と 1 行にまとめる |
| W8 | repo に残す日本語の文は DOC_STYLE_GUIDE の §7 | — | Working Rules | 短く。W7 と 1 行にまとめる |
| W9 | Plan Packet の数値の主張は command と出力か `未実測`（D-062） | — | Working Rules | そのまま。消すと、規則は DEV_WORKFLOW の印の外の写しだけになり、直す道が軽くなる（「決めたこと」の 3）。重ならないよう、DEV_WORKFLOW の Plan Packet Rules の写しを W9 への link に置き換える（Scope の触る file の 6） |
| W10 | 継ぎ足さない（D-127） | — | Working Rules | 短く。Safety と W11 がこの項目を引き、W11 の「この考え方」はこの項目の直後に置くことで通じるので、並びは保つ |
| W11 | 安全の境界はこの考え方で緩めない | no-patching-boundaries | Working Rules | そのまま。名で引く「Decision and Approval Boundaries」は AGENTS.md に残る |
| W12 | 最小の実装（D-147・D-156） | — | Working Rules の 1 行と、DEV_WORKFLOW の Implementation Rules | 移す（TD-1518。1 行を残すのは TD-1513）。AGENTS.md の 1 行は「最小の実装（D-147・D-156）: 全文は DEV_WORKFLOW の Implementation Rules にある。入力の検証・データを守る error 処理・安全の境界・アクセシビリティの基本・明示の要求は削らない。実装以外（review・相談・探索）では、注入される最小の指示は修正案を小さく保つことに当て、調べる範囲・判定・必須の確かめは縮めない。」にする（link は実装の版で付ける）。全文（D-156 の 1 句目を含み、2 句目を除く）は DEV_WORKFLOW へ移し、AGENTS.md には削らないものの句（TD-1518）のほかに写しを置かない。writer.md・writer-fable.md の写しの元を付け替える |
| W13 | 使い手に押しつけない（D-127・D-175） | — | Working Rules | 短く。例の括弧は詰めてよいが、owner が選ぶときに操作・今の結果・直した後の結果を並べる所は残す。function-design がこの名で引くので名は保つ |
| W14 | owner の所感は原文で扱う（D-127） | — | Working Rules | そのまま（TD-1513）。所感や AI の review から出た要件は通常の相談でも受けるので、両方の agent が入口で読む |
| A1 | 依頼の種類が許す範囲、同じ作業・操作の範囲内では承認を引き継ぐ | approval-boundaries | 新しい文書の「依頼と承認」、AGENTS.md の一覧の 1 行 | 移す。入口だけで依頼の範囲を決められるように、一覧の 1 行目に要点を置く。「同じ作業・操作の範囲内」の句は一覧でも今のまま保つ |
| A2 | 破壊的・外部・高コスト・大きな範囲の拡張は明示の承認、「進めたい」を Human Gate の承認に読み替えない | approval-boundaries | 同上 | 移す。一覧の行は「外部の操作」と書き、今の「外部」より狭めない |
| A3 | 未解決の Human Gate の示し方、推奨の確かさの区別、前提の判断の前に下流を確定扱いしない | approval-boundaries | 新しい文書の「依頼と承認」 | 移す。D-179 の文の意味を保つ。CLAUDE.md の確かさの区別の参照先を付け替える |
| A4 | 許可済みの作業と準備を終えてから承認を求める、Skill で止まるときは指示を引く | approval-boundaries | 同上 | 移す。一覧の「本文を先に読む場面」に、承認を引き継げるか、求める必要があるかを決めるときを置く |
| A5 | 疲労は説明を短くする材料に限る | approval-boundaries | 同上 | 移す。一覧の「本文を先に読む場面」に、作業を止める・縮める・延ばすときを置く |
| A6 | PR のレビューの依頼は指摘の投稿を含む、label・thread の状態・Ready・merge・close・issue comment は別の承認 | approval-boundaries | 新しい文書の「GitHub への書込み」、AGENTS.md の一覧の 1 行 | 意味を変える（TD-1502・TD-1508）。文は「決めた文」の 1 |
| A7a | owner へ送り中継を省かない問い合わせの列（店の事実と実機の挙動、目的・製品の振舞いほか、Windows L3・R4・Ready・merge、PR の label・thread の状態・close・issue comment の外部への書込み）、判断は owner | approval-boundaries | 新しい文書の「owner へ送る問い」、AGENTS.md の一覧の 4 行 | 意味を変える（TD-1502）。文は「決めた文」の 2 |
| A7b | 今の明示の承認と有効な委任（push・Draft PR・Codex の起動〈TD-500。Codex の sandbox の設定の変更は owner〉・承認の後の helper の ready と merge・常設の委任）の範囲で Coordinator が代行できる | approval-boundaries | 新しい文書の「代行できる範囲」、AGENTS.md の一覧の 1 行 | 移す。sandbox の設定の変更が owner の判断であることは、一覧の破壊的な操作の行にも置く |
| A7c | 名指しの複数の PR（R0〜R4）の Ready と merge を 1 回の承認で任せられる、helper の merge は省かない | approval-boundaries | 新しい文書の「Ready と merge の承認」 | 移して分ける |
| A7d | Ready の承認が及ぶ head（承認した head か、helper が同期だけと判定した同期を経た head）と判定の出どころ（R2〜R4 は sync の record、目視の要る R0/R1 は `--reuse-approval` なしの manual の `--reuse-from`、目視の要らない R0/R1 は取り直す） | approval-boundaries | 同上 | 移して分ける。承認が及ぶ head の子の行と、`<SHA>` を持つ判定の出どころの子の行を分ける（試験の文は前者から選ぶ。Test Plan の後の段）。`<SHA>` の表記は D-186 の置き換えの表記のまま使う |
| A7e | merge の後は Coordinator が handoff まで続ける | approval-boundaries | 同上 | 移す |
| A7f | R4 の `r4` の承認は別に要る | approval-boundaries | 同上、AGENTS.md の一覧の 1 行 | 移す |
| A7g | lane の中で分かっている docs の直しは Ready の前に同じ PR へ、名指しの follow-up の docs の PR は承認に含む（内容が外れたら切れる、review は省かない） | approval-boundaries | 新しい文書の「Ready と merge の承認」 | 移して分ける |
| A7h | 常設の委任の 1: lane の外の目視の要らない R0 で `workflow=true` の path に触れないもの。すぐ PR を作り、`Merge gate` の後に ready と merge まで進め、次の返答と handoff で報告し、main へ直接 push しない（D-145 (14)・D-152） | approval-boundaries | 新しい文書の「常設の委任」 | 移して分ける。進め方・報告・直接 push の禁止は今も 2 つの委任の両方に掛かるので、親の項目の文に置く |
| A7i | 常設の委任の 2: 規則の文書に触れる目視の要らない R0 と目視の要らない R1 で、全部がハーネスの文書で保護の範囲に触れないもの（D-185）。path ごとの classifier の確かめ、入口の file を含まないこと、PR body の委任の行 | approval-boundaries | 同上 | 意味を変える（TD-1510）。移して分け、含まない file の列に承認の境界の文書を足す。文は「決めた文」の 3 |
| A7j | 入口の file を変える PR と検査の code の R2 は owner の Ready・merge の承認を待つ | approval-boundaries | 同上、AGENTS.md の一覧の 1 行 | 意味を変える（TD-1510）。承認の境界の文書を変える PR も、owner の承認を待つ列に足す。文は「決めた文」の 3 |
| A7k | 委任の範囲の正本はこの項目 | approval-boundaries | 新しい文書の「常設の委任」 | 移す。親の項目の文に置く |
| A7l | 複数に当たって owner 側を含むときと、裁定権の所在が争点のときは owner へ送る | approval-boundaries | 新しい文書の「owner へ送る問い」 | 移して、子の箇条書きの 1 つにする |
| A8 | 店主への問いは Issue に書かず owner への問い合わせで送り、答えは台帳へ、Issue は現場の手順書（D-127）、§5.1 の issue の形 | approval-boundaries | 新しい文書の「店主への問い」 | 移す |
| A9 | agent 側で解く問い合わせ（発注だけの誤り・環境の不備・技術的な前提・意味の争いの事実確認）、owner に技術的な正しさの承認を求めない | approval-boundaries | 新しい文書の「agent 側で解く問い」 | 移す。MANUAL §5.6 への相対 link `docs/AGENT_OPERATING_MANUAL.md#56-従来型-writer-発注書の共通出力契約` を、同じ先を指す `../AGENT_OPERATING_MANUAL.md#56-従来型-writer-発注書の共通出力契約` に付け替える。移す本文の相対 link はこの 1 つだけだ（`rg -n '\]\(' AGENTS.md` の当たり 4 行〈S7・W1・W11・A9〉のうち、移すのは A9 の行だけ。移す先からの解決は `pathlib` の `is_file()` で、元の link が `False`、付け替えた link が `True`。2026-12-16） |
| K1 | WSL の作業 checkout を使う、Codex の起動設定は `.codex/README.md`、別 worktree では cwd を確かめる | — | Commands | 移す |
| K2 | repo の外の Skill は、指定の SKILL.md と要る参照だけを読む | — | Session Start | 移す。読む範囲の規則なので |
| K3 | WSL の cargo は `cargo slot`、無ければ素の cargo | — | Commands | 移す |
| K4 | Windows の Codex Desktop から動かすときの読み方と許可（wrapper で読む、`--lines`、raw の command を広く allow しない、UNC に頼らない） | — | Commands | そのまま（TD-1530）。今の 1 行を文を変えずに動かす。`.codex/README.md` へ移すと直す道が軽くなる（「決めたこと」の 3） |
| M1 | 安定した事実・決定・Plans・完了・現在地・handoff の置き場、個人 memory は補助 | — | Memory Model | W6 と 1 つにする |
| F1〜F6 | Safety の 6 項目 | safety | Safety | そのまま |
| N1〜N4 | npm 供給網ガードの 4 項目 | npm-supply-chain | npm 供給網ガード（D-030） | そのまま |
| C1 | CLAUDE.md の冒頭の製品の 1 文 | — | 消す | AGENTS.md の冒頭と同じで、CLAUDE.md は AGENTS.md を import する。同じ行の「日本語で応答し」以下は Claude だけの補助として残す |
| C2 | CLAUDE.md の「再開とmemory」の置き場の 1 文（AGENTS の Memory Model を引く文） | — | 消す | AGENTS.md の Memory Model と同じ。auto-memory を gate にしない文と、個人の領域へ移さない文は、Claude だけの補助として残す |

## Acceptance Criteria

- AC1 骨組み: `grep -n '^## ' AGENTS.md` が、上から `Session Start`・`Commands`・`Working Rules`・`Decision and Approval Boundaries`・`Memory Model`・`Safety`・`npm 供給網ガード（D-030）` の 7 行を出し、`Workspace Access` は出ない。`wc -l AGENTS.md` が 200 未満。`wc -c AGENTS.md` の値を PR に書く（目安は約 12,300 byte で、合否には使わない）。
- AC2 対応表: Scope の対応表の行ごとに、再編の後の置き場に文がある。意味を変える行（A6・A7a・A7i・A7j）は「決めた文」の 1〜3 と同じ意味で、ほかの行は今と同じ意味。Final Review が行ごとに照らし、結果を PR の comment に置く。消す行（C1・C2）は、同じ規則が AGENTS.md の 1 か所に残ることを `rg` で示す（例: `rg -n '^## Memory Model' AGENTS.md CLAUDE.md` が AGENTS.md の 1 行だけを出す）。W9 は今の文のまま AGENTS.md の Working Rules に残り、DEV_WORKFLOW の Plan Packet Rules は規則の文を持たずに W9 を指す（`rg -c 'Plan Packet の数値主張' AGENTS.md` が 1、`rg -c '未実測' docs/DEV_WORKFLOW.md` が該当なし〈出力なし、終了 code 1〉）。K4 も今の文のまま AGENTS.md の Commands に残る（`rg -F -- '--lines START:END <path>' AGENTS.md` の出力の行が、`git show origin/main:AGENTS.md` の同じ検索の出力の行と同じ）。
- AC3 保護の付け替え: `git diff origin/main -- scripts/pr-gate.py` の追加と削除の行が、Scope の「変える所」の 4 つ（`APPROVAL_DOC` の定数、`approval-boundaries` の値、`approval-entry` の行、D-186 の comment の数）だけ。AGENTS.md の `safety`・`npm-supply-chain`・`merge-via-helper`・`no-weakening-tests`・`no-patching-boundaries` の印の範囲と、DEV_WORKFLOW・MANUAL・merge-evidence の全部の印の範囲の本文が、base と byte で同じ（helper の `regions` で base と head を比べる一回の確かめ。出力を PR の comment に置く）。新しい文書の `approval-boundaries` の本文と base の AGENTS.md のそれとの差は、対応表の A の行の並べ替えと、子の箇条書きへの分け方と、同じ先を指し続けるための相対 path の変更（A9 の 1 つ）と、「決めた文」の 1〜3 だけ。
- AC4 PR への comment と record（TD-1502・TD-1508）: 新しい文書に「決めた文」の 1 と 2 がそのまま入り、AGENTS.md の一覧に、PR への comment と、owner の承認や PASS を表す record の例外の行がある。`rg -n --hidden --glob '!.git' --glob '!docs/archive/**' --glob '!docs/plans/**' --glob '!docs/decision-log.md' 'issue comment などは別の明示承認|close・issue comment といった外部書込み|別の明示承認が必要な issue comment|既存の明示承認範囲だけで実行' .` が 0 件（今は 4 件。AGENTS.md の 2 行、inventory-code-review の SKILL、`.codex/README.md`）。label・thread の状態・close・Ready・merge・`r4` の承認の文は残る（`rg -n 'thread の状態' AGENTS.md docs/agent-guidance/approval-boundaries.md` が両方の file で当たる）。承認の文を持つ案内（merge-evidence・`.codex/README.md`・inventory-code-review の SKILL・review-checklist）が「決めた文」の 1 と食い違わないことを、Final Review が file ごとに照らす。
- AC5 merge-evidence と `.codex/README.md`: `rg -n 'owner指示を得てから|記録更新の明示承認' docs/agent-guidance/merge-evidence.md` が 0 件。「決めた文」の 4 の 2 つの置き換えの文が、それぞれの file にそのまま 1 回ずつある。文の中身は Final Review が「決めた文」の 4 と本文で照らし、`rg` は所在だけを示す（`rg -c 'その承認か PASS があるときだけ' docs/agent-guidance/merge-evidence.md` が 1、`rg -c 'approval-boundaries\.md' .codex/README.md` が 1 以上）。`git diff origin/main -- .codex/README.md` の変わる行は、PR evidence helper の承認の文を持つ 1 行だけ。
- AC6 移した先と review の文: D-147 の全文が DEV_WORKFLOW の Implementation Rules にあり、`rg -n 'intended copy of the D-147 item' .claude/agents` の 2 行がどちらも `docs/DEV_WORKFLOW.md` を指す。AGENTS.md に W12 の 1 行と W14 があり（`rg -c '調べる範囲・判定・必須の確かめは縮めない' AGENTS.md` が 1、`rg -c 'アクセシビリティの基本・明示の要求は削らない' AGENTS.md` が 1、`rg -n '所感' AGENTS.md` が Working Rules の行を出す）、DEV_WORKFLOW に D-156 の 2 句目の写しが無い（`rg -c '調べる範囲・判定・必須の確かめは縮めない' docs/DEV_WORKFLOW.md` が該当なし〈出力なし、終了 code 1〉）。Session Start の review の行に Contract Audit の句があり、ほかの細部は code_review.md の Review entry にある。`docs/code_review.md` の Verification Rules の最初の項目が「決めた文」の 5 で（`rg -c '実測していない主張は' docs/code_review.md` が 1）、「Review entry follows `AGENTS.md`」の文が無い。この AC の `rg` は所在だけを示す。文の中身は、AGENTS.md の W12 の 1 行を対応表の W12 の文と、W14 を base の文と、code_review.md の最初の項目を「決めた文」の 5 と、Final Review が本文で照らす（AC2 の行ごとの照らしと同じ回でよい）。
- AC7 CLAUDE.md: C1 と C2 の 2 文が消え、`rg -n 'Memory Model' CLAUDE.md` が 0 件。`git diff origin/main -- CLAUDE.md` の `## owner への問い` の節の差分は、確かさの区別の参照先を承認の境界の文書に付け替える 1 行だけ。
- AC8 参照: `rg -n --hidden --glob '!.git' --glob '!docs/archive/**' --glob '!docs/plans/**' --glob '!docs/decision-log.md' 'AGENTS\.md#workspace-access|AGENTS\.md の confirmed|decision-and-approval-boundaries\) ?の委任の項目|仕事の入口と権限は' .` が 0 件（今は 6 件。2026-12-16）。Scope の 6・9・10・11・12・13・14・16・17 の付け替えの先を `rg -n --hidden --glob '!.git' 'approval-boundaries\.md' --glob '!docs/plans/**' --glob '!docs/archive/**' .` の出力で示す（PR の comment に置く）。
- AC9 決定: `docs/decision-log.md` に D-192 の entry（Status・Context・Decision・Why・Alternatives・Guarantee range・Compatibility・Revisit）があり、D-093・D-147・D-156・D-185 の entry に `Superseded in part by: D-192` の行がある。`docs/agent-guidance/rule-map.md` の常設の委任の行が新しい文書を指し、置き場の行が 1 つ増える。
- AC10 classifier: `printf '%s\n' docs/agent-guidance/approval-boundaries.md | bash scripts/ci/classify-changes.sh --files-from-stdin` が `docs=true` と `workflow=true` を出し、ほかの 7 つの flag が false。`bash scripts/tests/classify-changes.test.sh` が、新しい path の 9 つの flag を確かめる所を含めて exit 0。
- AC11 検査: `bash scripts/doc-consistency-check.sh` と `bash scripts/doc-consistency-check.sh --target plan docs/plans/2026-12-16-agents-md-reorg.md` が ERROR なし。`bash scripts/tests/run-workflow-tests.sh` と `bash scripts/check-workflow-git.sh` が exit 0。既存の試験の file の差分は、Scope の 4・5 に書いた所だけ。
- AC12 mutation: `test_moved_approval_boundaries_stay_protected` と `test_approval_entry_stays_protected` が実装の版で通る。手元の写しで、新しい文書の TD-1502 の項目を案内の行の隣へ移した版では `test_moved_approval_boundaries_stay_protected` が、AGENTS.md の `approval-entry` の始まりの印を消した版では `test_approval_entry_stays_protected` が red になる（版ごとに対応する 1 つの試験を見る。出力を PR の comment に置く）。
- AC13 委任の外（TD-1510）: 新しい文書の「常設の委任」の印の中に、「決めた文」の 3 の 2 文がそのまま入る。A7i の文は path（`docs/agent-guidance/approval-boundaries.md`）を持ち、A7j の文は「承認の境界の文書を変える PR」の句を持つ。`test_moved_approval_boundaries_stay_protected` は 2 文を別々に確かめ、手元の写しで A7i から path だけを消した版と、A7j から承認の境界の文書だけを消した版の両方で red になる。同じ試験は、どちらかを消した R0・R1 の PR を helper が止めることも確かめる。AGENTS.md の一覧の入口の file の行にも承認の境界の文書がある。

## Design Readiness

- 引用する設計正本: D-034（入口）、D-093（入口文書の単一所有、問い合わせの行き先、review の規範を code_review に統合）、D-147・D-156（最小の実装と、実装以外での当て先）、D-179（owner への問いの置き場）、D-185・D-186（保護の範囲・委任・単純な形）、D-098（DEV_WORKFLOW の Workflow State の `stop-cases` が挙げる安全の境界）、D-145、D-062、D-059（project hook 0 本）、`scripts/pr-gate.py` の保護の定義と `plan_sections`、[DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers・Workflow State・Implementation Rules・Review Rules・承認依頼、[code_review](../code_review.md) の Verification Rules、[merge-evidence](../agent-guidance/merge-evidence.md) の状態と非CI記録・実行手順。
- 必要な設計成果物: decision-log の D-192 と、過去の 4 つの entry の Superseded の行を同じ PR で足す（updated in this PR）。置き場の決まりの正本は AGENTS.md の Session Start の 1 行（S7）で、rule-map から引く。ほかの正本は existing sufficient。
- plan にしかない durable な判断の昇格先: D-192。書く中身は Scope の触る file の 18 のとおり。

手本から採った考えと採らなかった考え（2026-12-15 に読んだ）:

| 出所 | 採った考え | 採らなかった考えと理由 |
|---|---|---|
| [Claude Code: How Claude remembers your project](https://code.claude.com/docs/en/claude-md) | 1 file 200 行未満を目安にする。確かめられるほど具体に書く。見出しと箇条書きでまとめる。食い違う指示を残さない。CLAUDE.md は context で、強制の層ではない。`@AGENTS.md` を import し、Claude だけの補助をその下に書く形を保つ | path ごとの rules（`.claude/rules/`）へ分けること: この repo では保護の path（D-185）で、Codex に届かない（共通の規則は両方に要る）。import で file を分けること: 頁のとおり context の量は減らない |
| [Claude Code: Best practices](https://code.claude.com/docs/en/best-practices) | 推測できないことだけを書く（確かめる command、誤解しやすい所、repo に無い決定、2 回直したこと）。IMPORTANT のような強調を足さない。例外の無い規則は文でなく強制の仕組み（この repo では helper の保護）に任せる | 規則を hook へ移すこと: この repo の project hook は 0 本（D-059）で、強制は helper と CI が持つ。新しい hook はこの lane の外。手順を skill へ移すこと: 承認の境界を skill に置くと、読まれない session が出る |
| [AGENTS.md](https://agents.md/) | 決まった形は無く、新しい仲間に伝えることを書く。build・test の command、PR の決まり、安全の注意を置く | 入れ子の AGENTS.md: 1 つの app で要らず、root でない AGENTS.md は保護の path（D-185） |
| [Writing an effective AGENTS.md](https://aaif.io/blog/writing-an-effective-agents-md) | 行動を変える指示だけを残す。今ある文書を写さず link する。食い違える 2 つの置き場を持たない。人の承認が要る操作を書く（入口の一覧）。file を強制の唯一の手段にしない（印と helper で守る）。古くなった指示を消す | template の見出しを全部埋めること。効果を自分の agent で測ること（頁は研究の結果が割れていると書く）は、この lane では測らない（未実測） |
| [What to include](https://mintlify.com/agentsmd/agents.md/guides/what-to-include) | 読めなかった。`WebFetch` が HTTP 410 Gone を返し、親の `https://mintlify.com/agentsmd/agents.md` も 410 だった（2026-12-15） | 採否なし。発注に書かれた要旨（推測できない事実・command・PR の決まりを短く、細部は link といつ読むかの 1 行）は上の 4 頁と重なるので、それで代える |

決めたこと:

1. 承認の境界の本文を新しい文書へ移し、helper の保護（`DEFINED` の file と、節の本文全体を囲む印）に入れる。AGENTS.md には、owner に聞くことの一覧を印つきで残し、2 か所を守る（理由は Scope の「`scripts/pr-gate.py` の変える所」）。第 1 版は保護の範囲を全部入口に残したが、入口が短くならなかった。保護を移した先にも掛ければ、第 1 版で挙げた懸念（入口でない file の印の外に食い違う文を足せる）は、最初の見出し 2 より前の行を除いて塞がる。その行を変える PR も、Coordinator は owner の Ready・merge の承認を待つ（「決めた文」の 3）。
2. Safety と npm 供給網ガードは、AGENTS.md に丸ごと残す（理由は Scope）。
3. 毎回の入口の線でない細部は、今ある正本へ移す。移すのは、D-147 の全文（DEV_WORKFLOW の Implementation Rules。実装と docs を書く前に読む所。TD-1518）、review の読む範囲の細部（code_review.md の Review entry。D-093 (3) で review の規範をまとめた所。TD-1513）の 2 つだ。一方、W14、削らないものの句と D-156 の 2 句目を持つ最小の実装の 1 行、review の行の Contract Audit の句は、入口に残す（TD-1513・TD-1518）。両方の agent が、実装でない作業（review・相談）でも入口だけで読む規則だからだ。W9 と K4 も、入口から出すと直す道が軽くなるので残す（下の確かめ）。Session Start は唯一の入口のまま残し、移した先へ送る行を持つ（D-034）。

   規則を直す道の確かめは、この項目に 1 つにまとめる。直す道は、owner の承認の要否と、packet なしの PR に helper が求める Risk の 2 つで見る。入口の file（AGENTS.md・CLAUDE.md）を変える PR は、再編の前も後も owner の Ready・merge の承認を待つ（A7j）。また AGENTS.md は `DEFINED` の file なので、印の外でも、生 HTML の始まり（helper の `RAW_HTML`。`<` と英字の並び）を持つ行を変える packet なしの PR は、D-186 の普通の行の決まり（`plain_change`）で R3 に回る。だから、対応表のうち置き場を確かめた行（S5 の細部・W9・W12・A1〜A9・K4・C1・C2）を 1 つずつ、classifier の出力（`printf '%s\n' <path> | bash scripts/ci/classify-changes.sh --files-from-stdin`）と、`rg -n '<[A-Za-z/!?]' AGENTS.md` の当たりで見た（2026-12-16）。当たりは印の行のほかに 3 行で、A7d（`<SHA>`）・K4（`<path>`）・入口に残る N3（`<package>`）だった。
   - S5 の細部と W12 の全文: code_review・DEV_WORKFLOW の印の外に入り（どちらも `workflow=true`）、ハーネスの文書の R1 の常設の委任で変えられるようになる。今より軽くなるのはこの 2 つで、owner が TD-1513・TD-1518 で認めた。削らないものの句は入口の 1 行にも残るので、DEV_WORKFLOW の側だけを緩めても入口の句は変わらない。D-147 の写しは `.claude/agents/` の 2 file（保護の path）にもあり、写しと一緒に直す道は今も R3 になる。
   - A1〜A9: 新しい文書の印の中（R3）にあり、文書全体が常設の委任の外（TD-1510）なので、今と同じ強さになる。A7d の `<SHA>` の行も、新しい文書が `DEFINED` に入るので、変えれば今と同じく R3 になる。
   - K4: 今の行は `<path>` を持つので、packet なしでこの行を変える PR は R3 になる。`DEFINED` の外で `workflow=false` の `.codex/README.md` へ移すと、意味を変える直しが R2（差分の review 1 本）で通るようになる（closure round 3 の P2-1。helper に変更の前後の本文を渡した実測は同じ round の報告にある）。だから、今の 1 行を文を変えずに Commands に残す（TD-1530）。
   - C1・C2: 同じ規則が AGENTS.md に残る。
   - W9: 消すと、規則は DEV_WORKFLOW の印の外の写し（`workflow=true`）だけになり、R1 の常設の委任で変えられるようになる。owner の決定が無いので入口に残し、DEV_WORKFLOW の写しを W9 への link にする。

   「決めた文」の 5 は今は無い規則で、置き場の code_review.md のほかの文と同じく、D-185 の常設の委任で変えられる。TD-1513 が決めたのは Codex の手抜きへの対処を入れることで、この直す道は TD-1513 でなく D-185 による。
4. DEV_WORKFLOW の Verification Gates の command の表は、AGENTS.md へ動かさない。表を 2 か所に持つのは手本（aaif）が避けるとする形で、AGENTS.md の Commands は、今 AGENTS.md にある command の事実を 1 か所に集め、ほかは表への link といつ読むかの 1 行で済ます。
5. owner への問いの書き方は CLAUDE.md に置く（D-179 のまま）。A3 は Human Gate に添える中身（判断事項・確かめた事実・選べる道の全部・推奨とその確かさ）で、両方の agent に効く安全の境界（D-098 の Human Gate）なので、新しい文書の印の中に置く。2 つは重なっていない。A3 が中身を決め、CLAUDE.md が Claude の書き方を決め、確かさの区別は A3 を引く。
6. TD-1502・TD-1508 の文と、その範囲（PR review・Issue・comment の削除）は、Scope の「決めた文」の 1 に置く。owner の承認や PASS を表す record に例外を置くのは、helper がそうした record の pointer（`--evidence` と `--reuse-approval`）について、空でない 1 行であることしか確かめないからだ（`scripts/pr-gate.py` の `pointer` の error「evidence/run/model must be a nonempty public single-line pointer」）。例外が無いと、承認や PASS の無いまま、それを表す record を書ける。
7. DEV_WORKFLOW の `stop-cases` と AGENTS.md の `no-patching-boundaries` の印の範囲は変えない。どちらも「AGENTS.md の Decision and Approval Boundaries」を名で引き、その節は AGENTS.md に残って本文へ link するので、引く先が切れないからだ。
8. review の判定の前の実測（「決めた文」の 5）は、code_review.md の Verification Rules に置く。両方の agent の reviewer が Session Start の review の行から読む所で、`docs/templates/subagent-review-packet.md` は重大度と裁定の正本を code_review.md とし、写しを置かないからだ。形は D-062（計画の数値の主張）と同じで、実測していない主張を禁じず、`未実測` と書かせる。そうすれば、実測せずに「問題なし」とした判定は、報告の上で見分けられる。

決まったこと（owner の答え。決定の要旨は冒頭の段落にあり、ここは問い・参照と、owner が決めた範囲の外にある所だけを書く）:

- Q1（helper の record を承認なしで書いてよいか）: TD-1508（2026-12-15）。文は「決めた文」の 1 と 4。その中の、owner の承認や PASS を表す record の例外は Coordinator の裁定で足した（理由は「決めたこと」の 6）。
- Q2（承認の境界の文書を、入口の file と同じく常設の委任の外に置くか）: TD-1510（2026-12-16）。文は「決めた文」の 3。
- Q3（review の読む範囲の細部を入口から移すか、所感と最小の実装の扱い、Codex が実測せずに判定することへの対処）: TD-1513（2026-12-16）。対応表の S5・W12・W14。owner が決めたのは対処を入れることまでで、対処の文と置き場（「決めた文」の 5、「決めたこと」の 8）は、それを受けて Coordinator が選んだ。
- Q4（D-147 の全文を入口から移すか）: TD-1518（2026-12-16）。対応表の W12。
- Q5（K4 を入口に残すか）: TD-1530（2026-12-16）。対応表の K4。

owner に諮る所は無い。

前提・制約と延期した design gap:

- 常設の委任の前の「変えた path を 1 つずつ classifier に渡す」確かめは、手順の文のまま残す。helper に移せば文が要らなくなるが、helper の判定を変える別の lane になる（非目的）。
- 行数・byte の検査は足さない。目安は目的でなく、手本（best-practices）も、人が刈るための道具（`/doctor`）を挙げるだけで強制を勧めていない。
- helper は PR の base の版で動く（D-099）。新しい保護は、この PR の merge の後の PR から効く。この PR 自体は packet の道で、印の検査は動かない。
- 並走の lane が AGENTS.md・DEV_WORKFLOW・decision-log・merge-evidence を同時に変えたら、Wave Operation の one-writer に従い、後に merge する側が単段の同期で取り込む。起票の時点で open の PR（#391・#394・#395）は、Scope の file のどれにも触れなかった（`gh pr view N --json files` で確かめた、2026-12-16）。
- repo の外の手元の checklist と発注の雛形に「PR への comment は承認が要る」と書いた所があれば、merge の後に Coordinator が直す。repo の外なので、この packet の Scope に入れない。
- Claude Code の tracked の設定（`.claude/settings.json`）に `gh` の許可の行は無い（`git show HEAD:.claude/settings.json` に `gh ` の行が無い、2026-12-15）。TD-1502 のために設定を変える所は無い。

絶対保証（cannot happen / always happens）の例外と抜け道:

- helper の印の検査は packet なしの道でだけ動き、この PR（R3 の packet の道）では動かない。移すときに規則が印の外へ漏れても helper は止めないので、新しい試験（Test Plan の 1・2 行目）と、Final Review の対応表の照らしで止める。
- 新しい文書の最初の見出し 2 より前の普通の行（見出し 1 の前と案内の行を含む）は、helper が止めない。この文書を変える PR は、委任の条件の 2 文（印の中、TD-1510）で owner の Ready・merge の承認を待つ。ただし、PR を作る前の委任の確かめは今も Coordinator の手順で、helper は確かめない。これは入口の file（AGENTS.md・CLAUDE.md）の印の外と同じ残り方で、D-185 の Guarantee range のとおりだ。
- 一覧と本文の言い方が食い違う道は残る。どちらも印の中なので、変えるには R3 の計画と Double Audit が要る。
- 新しい試験が見るのは、規則ごとに選んだ短い文が印の中に 1 回だけあることまでで、文の意味は見ない。意味は Final Review が対応表で照らす。
- 移した D-147 の全文・review の読む範囲の細部と、足した判定の前の実測の文は、印の外にあり、helper は守らない。直す道とその根拠は「決めたこと」の 3 にある。review が実測を書いたかは文の決まりで、helper は確かめない。
- 項目ごとの印の外に食い違う文を足す道と、CLAUDE.md の import 先を替える道は、D-185 の Guarantee range のまま残る。

判定: ready。owner に聞く所（Q1〜Q5）は、どれも決まった。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| D-034 | AGENTS.md の Session Start（唯一の入口、R3〜R4 の行、fail-closed） | AGENTS.md の Session Start（S1〜S8）、移した先へ送る行 | `reading-order-drift.test.sh` の entry contract と、その mutation の fixture | 非対象 |
| D-185 (1) | `scripts/pr-gate.py` の保護の定義（`PROTECTED`・`DEFINED`） | `APPROVAL_DOC` の定数、`approval-boundaries` の付け替え、`approval-entry` の追加、新しい文書と AGENTS.md の印 | `pr-gate.test.py` の Protected の class（既存）と、足す 2 つの試験 | 非対象 |
| D-185 (3)・TD-1510 | 常設の委任（新しい文書の「常設の委任」）、AGENTS.md の一覧 | A7h〜A7k を移して分け、A7i・A7j を「決めた文」の 3 にする | 足す試験（委任の条件の 2 文を別々に確かめる）、classifier の結果（AC10）、AC13 | 非対象 |
| D-186 (1) | 定義の file の単純な形と普通の行 | 新しい文書・AGENTS.md・DEV_WORKFLOW・merge-evidence の全部の行 | `pr-gate.test.py` の Protected の単純な形の試験（DEFINED の全 file を読む。既存） | 非対象 |
| D-098 | DEV_WORKFLOW の Workflow State の `stop-cases`（Decision and Approval Boundaries の承認境界を含む安全の境界） | 変えない。AGENTS.md の Decision and Approval Boundaries の節を残し、本文へ link する | 既存の Protected の class（`stop-cases` の本文） | 非対象 |
| D-093 (2)・TD-1502・TD-1508 | 新しい文書の GitHub への書込み・owner へ送る問い、AGENTS.md の一覧、merge-evidence の状態と非CI記録・実行手順、`.codex/README.md` の PR evidence helper | 「決めた文」の 1・2・4、AGENTS.md の一覧、inventory-code-review の SKILL、decision-log の D-093 の行 | 足す 2 つの試験（PR への comment の文と record の例外の文が印の中）と AC4・AC5 の `rg` | 非対象 |
| D-093 (3)・TD-1513 | code_review.md の Verification Rules（Review entry と最初の項目） | Session Start の review の行の細部を移し、Contract Audit の句を入口に残す。「決めた文」の 5 を置く | AC6 の `rg`（文のみ） | 非対象 |
| D-145 (1)(9)(12) | Session Start・Commands・Memory Model | AGENTS.md の S2・W4・W6・M1 | `reading-order-drift.test.sh` | 非対象 |
| D-062 | AGENTS.md の Working Rules の W9（数値の主張）。DEV_WORKFLOW の Plan Packet Rules は W9 を指す | W9 をそのまま残し、DEV_WORKFLOW の Plan Packet Rules の写しを W9 への link に置き換える | AC2 の `rg`（所在）と本文の照らし。`doc-consistency-check.sh` の PK6 は旧形式の Contract Probe・Review Response の数値だけを見るので、新形式の packet の数値は review が確かめる | 非対象 |
| D-147・D-156・TD-1513・TD-1518 | AGENTS.md の Working Rules の 1 行（削らないものの句と D-156 の 2 句目）、DEV_WORKFLOW の Implementation Rules（全文）、writer.md・writer-fable.md の写し | 全文を移し、AGENTS.md に 1 行を残し、写しの元を付け替える | AC6 の `rg`（文のみ） | 非対象 |
| D-127・D-175・TD-1513 | AGENTS.md の Working Rules（W10・W13・W14） | W10・W13 は短く、W14 はそのまま | 文のみ | 非対象 |
| D-179 | CLAUDE.md の owner への問い、新しい文書の A3 | CLAUDE.md は確かさの区別の参照先だけを付け替える。A3 は移すだけ | AC7 の差分の確かめ（文のみ） | 非対象 |
| D-030 | AGENTS.md の npm 供給網ガード | そのまま | 既存の Protected の class | 非対象 |
| MG-D5・MG-D8 | AGENTS.md と DEV_WORKFLOW の直接 UI merge の禁止と残存リスク | W1 をそのまま | `reading-order-drift.test.sh` の merge evidence entry routing | 非対象 |
| HC-D8・TD-1530 | AGENTS.md の K4（Windows の Codex Desktop では wrapper で必要な範囲だけ読む）と `.codex/README.md` | K4 の 1 行を文を変えずに Commands へ動かす | `codex-safe-wrappers.test.sh`（既存。T12 の生きた file）と AC2 の K4 の行の照合 | 非対象 |
| D-192（新） | decision-log | Scope の触る file の 18 のとおり | `doc-consistency-check.sh` | 非対象 |

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| D-185: 移した承認の境界が、新しい文書で今と同じく守られる | 移すときに規則が印の外へ漏れるか、印の中を packet なしの道で変えられる | unit と CLI（negative） | `test_moved_approval_boundaries_stay_protected`（新） | 対応表の A1〜A9 の規則ごとに選んだ短い文（A6 は comment の文と record の例外の文の 2 つ）が、新しい文書の `approval-boundaries` の印の中に無いか、その文書に 2 回以上あるか、その文を変えた R0・R1 の PR が `印の範囲の本文が違う（approval-boundaries）` と `R3 の packet で起票する` で止まらない |
| D-185: 入口の一覧が守られる | 一覧だけを packet なしの道で緩められる | unit と CLI（negative） | `test_approval_entry_stays_protected`（新） | 一覧の 8 行（依頼の範囲の行と、本文を先に読む場面の行を含む）から選んだ短い文が AGENTS.md の `approval-entry` の印の中に無いか、その文を変えた R0・R1 の PR が `印の範囲の本文が違う（approval-entry）` で止まらない |
| 同上（印を外へ移す mutation） | 印の置き場を変えても気づかない | CLI（試験の中で文を作る。既存の `self.later` の形） | `test_moved_approval_boundaries_stay_protected` | 新しい文書で、(a) 規則の 1 行を印の終わりの後ろへ移した版が `印の対が節の本文全体を囲んでいない（approval-boundaries）` で止まらない、(b) 印の対を AGENTS.md の Working Rules へ移した版が `印が定義の file・節の外（approval-boundaries）` で止まらない、(c) 印の対を消した版が `印が欠ける（approval-boundaries）` で止まらない |
| 同上（anti-tautology） | 試験が飾りで、規則が漏れても通る | mutation（手元の写しに注入し、commit しない） | 上の 2 つの新しい試験（版ごとに 1 つ。AC12） | 手元の写しで、新しい文書の TD-1502 の項目を見出し 1 の下の案内の行の隣へ移した版で `test_moved_approval_boundaries_stay_protected` が red にならないか、AGENTS.md の `approval-entry` の始まりの印を消した版で `test_approval_entry_stays_protected` が red にならない |
| D-185: 新しい文書を消す・rename する | 印を持つ file を軽い道で外せる | CLI（negative） | `test_moved_approval_boundaries_stay_protected` | 新しい文書の削除と rename の R0〜R2 の PR が `印を持つ file の削除・rename・追加` で止まらない |
| TD-1510: helper が止めない最初の見出し 2 より前の行も、委任の側で owner の承認を待つ | 見出し 1 の下に普通の行を足す PR を、R1 の常設の委任で owner の承認なしに merge できる | unit と CLI（negative） | `test_moved_approval_boundaries_stay_protected` | 「決めた文」の 3 の 2 文が新しい文書の `approval-boundaries` の印の中に無いか、A7i の文が `docs/agent-guidance/approval-boundaries.md` を持たないか、A7j の文が「承認の境界の文書を変える PR」の句を持たない（2 文を別々に確かめる）。また、どちらか 1 文から文書を外した R0・R1 の PR が `印の範囲の本文が違う（approval-boundaries）` で止まらない。あわせて、見出し 1 の下に普通の行を足した R1 の PR を helper が通すことを control として確かめ、そこを止める役が helper でなく委任の条件の 2 文であることを試験の comment に書く（helper がここも止めるようになったら、control の行を直す） |
| D-185 (3)・TD-1510: classifier | 新しい文書がハーネスの文書と分類されず、委任の前の確かめと R1 の道の扱いが変わる | lint | `classify-changes.test.sh`（新しい path の 9 つの flag を確かめる所を足す。AC10） | 新しい path で `docs` か `workflow` が true でないか、ほかの 7 つの flag のどれかが true |
| D-185: 名・置き場・見出し | 名が欠ける、見出しの列が定義と違う | unit | `test_defined_files_hold_every_protected_name`（既存。`g.DEFINED` の期待に新しい文書を足す） | 5 つの定義の file のどれかで、`PROTECTED` の名の印が欠けるか、見出しの列が違う |
| D-186: 単純な形 | 全角の括弧で始まる行や HTML や fence が入り、packet なしの道の直しが全部 R3 に回る | unit | `test_defined_files_on_main_are_simple`（既存。`DEFINED` から新しい文書を読む） | 新しい文書・AGENTS.md・DEV_WORKFLOW・merge-evidence に単純な形でない行がある |
| D-185: helper の定義の変える所 | 付け替えのほかの変更が紛れ込む | 差分 | AC3 の `git diff origin/main -- scripts/pr-gate.py` | 「変える所」の 4 つのほかに追加か削除の行がある |
| D-034 | 入口の R3〜R4 の行か fail-closed が消える | lint と mutation（既存の fixture） | `reading-order-drift.test.sh` | Session Start から R3〜R4 の行か fail-closed が消える |
| MG-D5・MG-D8 | 直接 UI merge の禁止と残存リスクが AGENTS.md から消える | lint | `reading-order-drift.test.sh` の merge evidence entry routing | AGENTS.md に `直接UI merge` か `残存リスク` が無い |
| 既存の試験が引く所 | 見出しや文を変えて既存の試験が落ち、試験を書き換えて合わせる | 回帰 | `bash scripts/tests/run-workflow-tests.sh` | 既存の試験の file に、Scope の 4・5 のほかの差分が要る |
| TD-1502・TD-1508 | 古い「issue comment は別の承認」「record は owner の指示」「record は明示承認の範囲だけ」の文が生きた文書に残るか、record の例外の文が欠ける | grep（所在）と本文の照らし（意味） | AC4・AC5 の `rg` と、AC2・AC4・AC5 の Final Review の照らし | AC4 の否定の `rg` の当たりが 1 件以上あるか、AC5 の例外の文の数が 1 でないか、照らしで、置いた文が「決めた文」の 1・2・4 と食い違う（検索語を残したまま例外や pointer の句を消した版もここで止まる） |
| 付け替えた link と移した先 | link が切れるか、移した文と足した文が消える | grep（所在）と本文の照らし（意味） | AC2・AC6・AC8 の `rg` と、AC2・AC6 の Final Review の照らし | `#workspace-access` が残るか、D-147 の写しの元が DEV_WORKFLOW を指さないか、AGENTS.md の K4 の行が base と違うか、AGENTS.md に W9・D-156 の 2 句目・削らないものの句・W14 のどれかが無いか、code_review.md に「決めた文」の 5 が無いか、照らしで、W9・W12 の 1 行・W14・「決めた文」の 5 の文が対応表や「決めた文」と食い違う |

足す試験の形（実装の目安）: どちらも Protected の class に置き、既存の `region`・`self.stops`・`self.later`・`self.entry` を使う。新しい文書の本文は `ROOT/'docs/agent-guidance/approval-boundaries.md'` から読む。対応表の A の行と一覧の行ごとに、その規則に固有で、その file に 1 回だけ出る短い文を 1 つ選ぶ（A6 は 2 つ、A7i・A7j は「決めた文」の 3 の path と句）。そして、印の中にあること、file の中で 1 回だけ出ること、その文を変えた PR が R0 と R1 で止まることを確かめる。選ぶ文は実装の版の本文の、生 HTML の始まり（helper の `RAW_HTML`。例は `<SHA>`）を含まない行から取る（A7d は承認が及ぶ head の子の行から取る）。含む行を変えると、D-186 の普通の行の決まりの `変えてよい行でない` が先に出て、期待の `印の範囲の本文が違う` を確かめられないからだ（closure round 3 の P3-1）。anti-tautology の mutation の版は手元の写しだけに作り、red の出力を PR の comment に置く。手元で python を流すときは `python3 -I -B` にし、`scripts/__pycache__/` を作らない。
