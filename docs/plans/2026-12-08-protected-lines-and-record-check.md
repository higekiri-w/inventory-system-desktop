# Plan Packet: 定義の file の変えた行を普通の行に限り、review の報告を record せずに head を進める push を止める

起票: 2026-12-08（起点 `0d33bb3a`、origin/main）。出所は PR #336 の受けなかった指摘と follow-up に回した指摘（裁定の comment issuecomment-7485383760・7486408356・7487475682）、owner の決定（repo 外の回答台帳 TD-1125「すすめていいよ」〈根本は別の lane で正の形に〉・TD-1127「まとめて 1 本にしよ」〈record の抜けの検査と 1 本の R3 に〉・TD-1128「頭だけ R3」〈skill の frontmatter〉）。計画の review round 1 の裁定（PR #337 の comment「計画の review round 1 の裁定」）を入れた。closure round 3（同じ段の 3 回目）で受けた P2 4 件が残り、owner が組み直しを選んだ（TD-1130「組み直そうか」。裁定は PR #337 の comment issuecomment-7490539327）。組み直しでは、S1 の普通の行を CommonMark・GFM の block の始まり方の一覧（下の S1 の表）から決め直し、規則を container の印をはがした後の本文に掛け、単純な形を base と head の両方に求め、S4b の探索の directory と頭の閉じを S4 と同じ「path そのものと下」「最初に現れる区切り」の形にした。組み直しの後の round 1（Codex Astra。owner の決定 TD-1131）の受けた指摘で、変えた行の生 HTML の始まり・頭の中の LF のほかの改行・repository のどこでもの symlink と gitlink を足した。round 2 の受けた指摘で、単純な形の生 HTML の始まりを置き換えの表記に限り、既存 test の入口の停止と後段の検査を分けて移すと書いた。round 3 の受けた指摘（段を止めた後、owner の決定 TD-1132「直して、直したところだけを確かめる 1 本」）で、1 行の comment の形を狭め、既存 test の移し替えの単位を S1 のどの条件で止まる場合にも広げた。decision-log の番号は D-186（予約）。

## Workflow State

- Risk: R3
- Plan Commit: 07189b6b16a17453ac4c7627bb5663ea569a3f95
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
merge の関門の変更で、helper（`scripts/pr-gate.py`、丸ごと保護の path）の packet なしの道の保護の判定と、`scripts/pre-push.sh` の push の停止の条件を変える（DEV_WORKFLOW の Risk Tiers の R3「merge の関門の変更」）。店のデータ・DB・secret・破壊的なデータの lifecycle には触れないので R4 ではない。

## Goal

Goal Invariant:

### 最小完了条件

- packet なしの道（R0〜R2）で、定義の 4 file（helper の `PROTECTED` が挙げる file）を変える PR は、変えた行（追加と削除の行）がすべて「普通の行」で生 HTML の始まりを含まず（S1）、base と head の両方の file 全体が「単純な形」（S1）のときだけ印の検査に進む。普通の行でない行を変えると R3 に回る。PR #336 の Final と PR #337 の計画の review で出た Markdown の別の書き方の迂回が、どれも packet なしの道で止まる。
- 1 行として読めない path の停止の文が、道（packet の有無）に依らない直し方を言う。helper が classifier に渡すすべての path で同じ停止が効く。
- packet なしの道で R3 の停止と R2 の停止の両方に当たる PR は、R3 の停止を先に案内する。
- 下の directory の `.claude/settings.json`・`.claude/settings.local.json`・`.claude/agents`・`.claude/hooks`・`.codex` が、path そのものとその下の全部で保護の path になる。
- packet なしの道で、skill と command の file（file 名が `SKILL.md` のものと `.claude/commands/` の下の `.md`）の頭（frontmatter）を変える・hooks や許可を持つ頭で足すと R3 に回る。本文の直しは今のまま通る（TD-1128）。
- review の要る lane（Plan Commit を固定した packet の道と、packet なしの R2）の PR の branch に push するとき、remote の今の head H に owner の書いた review の報告があり、helper の record に H の review の監査が無ければ、pre-push が push を止め、record の手順を案内する。

### 失敗定義

- packet なしの道で、定義の file の見出し・fence・HTML・区切りの線・字下げの code・link の参照の定義を足す・消す・書き換えて、または普通の行だけを変えて変えていない行の Markdown の読み（見出し・fence・印・HTML の塊）を変えて、印の検査を通って merge できる。
- 今の 4 file の書き方の普通の直し（AC2 の対照: 普通の文・表の行・list の項目・空行の追加・削除・書き換え。生 HTML の始まりを含む行〈今は印の外に 9 行〉の直しは R3 に回すと決めたので除く）が、packet なしの道で止まる。
- packet なしの道で、skill・command の file の頭に `hooks`・`allowed-tools` ほかを足す・書き換えて merge できる。
- review の報告を PR に置いた head から、その head の監査の record が無いまま head を進める push が通る（既存の緊急の bypass と `--no-verify` は除く）。R0/R1 の PR、計画の review の段（Plan Commit が `pending`）、報告の無い head、owner 以外の comment だけの head からの push が止まる。

### 非目的

- 定義の 4 file と保護の名の選び方（D-185 のまま）。印の範囲の本文の比べ・印の対・節の本文全体を囲む検査・見出し 1 の置き場・定義の見出しの重複の検査（D-185 のまま残す）。
- CommonMark の parser を入れる（helper は gh と標準ライブラリだけ。単純な形に限ることで helper の読みと Markdown の読みを一致させる）。
- skill・command の本文の保護（TD-1128 で頭だけ）。
- record の抜けの検査を server 側（GitHub の required check）に置く。報告ごとに監査の数を比べる（closure の record は 1 本の監査しか持たない〈`validate_record` の形〉ので、1 本以上の監査があるかを見る）。

## Scope

- S1 定義の file の普通の行と単純な形（`scripts/pr-gate.py` の `regions`・`protected_change`・`Gate.protected`）:
  - 普通の行（正の形）: (a) 空か、ASCII の空白だけの行。(b) 行頭の空白が 0〜3 個で、その後ろから「list の印（`-`・`*`・`+` か 1〜9 桁の数字と `.`・`)`）と、その直後のちょうど 1 つの ASCII の空白、その次が空白でない」を何回でもはがした残り（本文。CommonMark が container の中の行として読む部分）が空でなく、次のどれかで始まる行: Unicode の文字（一般 category `L*`）、Unicode の数字（`N*`。ただし本文が `\d{1,9}[.)]` と空白か行の終わりで始まらない）、`|`、`[`、`(`、1 つの `` ` ``（`` `` `` で始まらない）、`**` とその次の `*`・空白でない字。(a)(b) とも、行のどこにも `]:`・`<!--`・`-->` を含まない。ほかは全部、普通の行でない。許す始まりは今の 4 file の本文の始まりの実測から取った（文字 269・`|` 151・`*` 25・`` ` `` 24・`[` 3・数字 3・`(` 3 行。`*` は全部 `**`。下の測り方）。
  - 普通の行が塞ぐ block の始まり（CommonMark 0.31.2 の Blocks と GFM の表。規則を足すときはこの表の行で足す）:

    | block の始まり | 塞ぐ規則 |
    |---|---|
    | 字下げの code（字下げ 4 字以上・tab） | 行頭の空白は 0〜3 個。tab は単純な形の外。印の後ろはちょうど 1 字で、本文は空白で始まらない |
    | block quote（`>`） | 本文の始まりに無い |
    | list の印（`-`・`+`・`*`・数字と `.`・`)`） | 印は「ちょうど 1 字の空白と空白でない字」が続くときだけはがす。はがせない印（印の直後が行の終わり・空白 2 字以上）は本文に残り、`-`・`+` は始まりに無く、`*` は `**` と `*`・空白でない字に限り、数字は印の形を除く |
    | ATX の見出し（`#`） | 本文の始まりに無い |
    | fence（`` ``` ``・`~~~`） | `~` は始まりに無く、`` ` `` は 1 字だけ |
    | HTML の塊（`<`）と行の途中の生 HTML | 本文の始まりに無い。`]:` と同じく行のどこにも `-->` を含まず、変えた行は行のどこにも生 HTML の始まり（`<` と ASCII の英字・`/`・`!`・`?`）を含まない。base と head の file 全体では、生 HTML の始まりは許す置き換えの表記に限る（単純な形）（行の途中の `<details>` と `</details>` で変えていない見出しを描画の折りたたみの中へ移す道を塞ぐ。組み直しの後の round 1 の報告の例） |
    | setext の下線（`=`・`-`） | 本文の始まりに無い |
    | 区切りの線（`-`・`*`・`_`） | `-`・`_` は始まりに無く、`*` は `**` と `*`・空白でない字に限る |
    | link の参照の定義・脚注の定義（`[`） | `]:` を行のどこにも含まない（複数の行にまたがる label と `\]` を含む label を含めて） |
    | GFM の表（`\|`） | 許す。表は見出し・fence・印・HTML の位置を変えない（ATX・fence・HTML の始まりの判定は表の行の続きより先。closure round 3 の報告が cmark-gfm の `blocks.c` で確かめた） |
    | 段落の続き | 普通の行は上のどの block も始めないので、前の段落の続きか新しい段落になるだけ |

  - 単純な形（正の形）: base と head の file 全体のそれぞれに、改行（`\n`）と ASCII の空白のほかの Unicode の一般 category `C*`・`Z*` の字（`\r`・tab・U+2028・U+2029・U+0085・U+3000・U+200B ほか）が無い（Python の `splitlines()` と CommonMark の行の境を一致させ、見えない字で行の頭を隠す道を塞ぐ）。そのうえで fence の外の行が、普通の行・helper の `HEADING` の形の見出し（字下げなし）・行頭の印の行（`<!-- protected:NAME -->`・`<!-- /protected -->`）・1 行の HTML comment（`<!-- ` で始まり ` -->` で終わり、間に `<`・`>` が無い行。`<!-->`・`--!>` のように HTML の読み手が行の途中で comment を閉じる形を外す。今の 4 file の fence の外で印の行のほかの comment は 0 行）・fence の開き（字下げなしの `` ``` `` か `~~~` の 3 字と、英数字・`_`・`-` だけの info）のどれか。fence の中では、字下げ 0〜3 字の後に開きと同じ字が 3 字以上続く行（info の有無を問わない。CommonMark が閉じと読む行と、今の `regions` が閉じと読む行の両方）は、開きと同じ 3 字だけの行に限り、それが閉じになる。S1 の検査と `regions` は同じ fence の読み（1 つの関数）を使う。fence は file の終わりの前に閉じる。fence の中のほかの行は形を問わない。fence の外の行（印の行〈所定の形と完全一致〉と上の 1 行の HTML comment を除く）に現れる生 HTML の始まり（`<` と ASCII の英字・`/`・`!`・`?`）は、どれも許す置き換えの表記のどれかと閉じの `>` まで完全に一致する（code span の中かどうかを問わず、code span の組が変わっても生 HTML として読まれうる物を名で限る）。許す置き換えの表記は今の 4 file にある 13 種（`git grep -ohE '<[A-Za-z/!?][^>]*>?' -- AGENTS.md docs/DEV_WORKFLOW.md docs/AGENT_OPERATING_MANUAL.md docs/agent-guidance/merge-evidence.md` から印の行を除いて数えた。どれも HTML の要素の名でない）で、helper の定数に置く。表記を足すのは R3（変えた行はこの並びを含めないので、packet なしの道では足せない）。ほかは全部、単純な形でない。
  - packet なしの道で変えた定義の file は、base と head の両方の file 全体が単純な形で（差分は両方を同じ行に分けてから取る）、行の差分（`difflib` の行の比べ）の追加と削除の行がすべて普通の行で、行のどこにも生 HTML の始まり（`<` の後ろに ASCII の英字・`/`・`!`・`?` が続く並び。CommonMark の inline の生 HTML〈開きの tag・閉じの tag・comment・処理命令・宣言・CDATA〉はどれもこの並びで始まる。code span の中かどうかは問わない）を含まないときだけ、今の印の検査（印の対・本文の比べ・節の本文全体を囲む検査・見出し 1 の置き場・定義の見出しの重複）に進む。外れたら、外れた版（base か head）、最初に外れた行の番号と中身（`repr`）を名指し、受ける形（普通の文・表の行・list の項目・空行）を言い、「R3 の packet で起票する」で止める。本文の違いの停止と同じく、同期の案内（`SYNC`「main を取り込んでいなければ先に同期する」）を付ける（base と head の差に、head が取り込んでいない main の変更も出るため）。
  - 置き換えて消す（D-127）: `regions` の今の fence の読み（`line.startswith(fence)`。上の共有の読みに置き換える）、`regions` の見出しの書き方の検査（setext の下線・閉じの `#`・字下げの見出しの停止と、そのための前の行の段落の追跡）と、その docstring の見出しの規則の文。組み直しの前の版にあった個別の規則（行全体が `-`・`=`・`_`・`*` と空白だけの行、印の直後の空白 2 字以上・tab・行の終わり）は、上の表の始まりの規則に含まれるので書かない。これらの形の行は単純な形でないので S1 で先に止まる。見出し 1 の置き場と定義の見出しの重複の検査は残す（行ごとの規則では判定できない）。`test_heading_form_stops` は、消した枝が守っていた形を 1 つずつ新しい test の場合に移して置き換え（pin の足りない 5 枝を全部 pin する）、`test_section_marker_leading_or_trailing_line_stops` の末尾の「保護の外で見出しを足す R1 は通る」の対照は普通の文を足す対照に置き換えて見出しの追加は AC1 の停止の場合に移し、入口の停止と後段の検査を別々に確かめる: S1 のどれかの条件（普通の行でない、生 HTML の始まりを含む、単純な形でない）で後段に届かなくなる既存の場合（変えた行が見出し・印の場合と、普通の行でも置き換えの表記を含む場合。例: `test_r2_dev_workflow_inside_protected_stops_outside_passes` の `docs/DEV_WORKFLOW.md` 107 行目は入口の停止の対照に残し、後段の `印の範囲の本文が違う（plan-fixing）` は同じ印の中の 108 行目の普通の文で確かめる）（同じ test の `trailing heading only` の `### 補足` の追加が「印の対が節の本文全体を囲んでいない」を求める場合、`test_protected_region_body_change_stops` の開始の印の削除が `SYNC` の無いことを求める場合ほか）は、`Gate.requirements` の test では S1 の理由と同期の案内を求める形に直し、後段の検査（印の欠け・重複・置き場・節の本文全体の囲み・見出し 1 の置き場・定義の見出しの重複）は、同じ異常を base と head の両方に置いて普通の文だけを変える場合か、`regions` から `protected_change` まで呼ぶ場合に移して残す（節の本文全体を印で囲む判定は `protected_change` が持つ）。置き換えの理由と移し先の対応の表は PR body の 1 か所に書く（commit は PR を参照する）。
  - Markdown を読む code の fence の判定は、packet の読み（`markdown`・`sections`）の振舞いを変えない。`markdown` は info つきの行でも閉じと読むので S1 の閉じと規則が違う。1 つにしない理由を `ponytail:` comment に書く。
- S2 1 行として読めない path（`scripts/pr-gate.py` の `classify`・`Gate.requirements`）: 停止を helper が classifier に path を渡す 1 か所（`classify`）に移し、packet なしの道・packet の道・`outside()`・`Gate.code_paths` の使い回しの道に効かせる。停止は判定の結果（exit 1。`Gate.reusable` が包み直す exit 2 の入力の誤りにしない）で、文は道に依らない直し方（「path の名を 1 行で読める名に直す」）を言い、`repr` で path を名指す。
- S3 停止の順（`Gate.requirements`）: packet なしの道で、保護の範囲の停止（`Gate.protected`。S1 と S4b を含む）を、R0/R1 の検査の code の停止と `.md` でない workflow の path の停止（「R2 で出す」）より先に置く。
- S4 下の directory の設定（`scripts/pr-gate.py` の `PROTECTED_PATH`）: どの directory のものも大文字小文字を問わず、`.claude/agents`・`.claude/hooks`（path そのもの〈directory の symlink〉とその下の全部）、`.claude/settings.json`・`.claude/settings.local.json`、`.codex`（root でない directory の下の、path そのものとその下の全部）を保護の path にする。root の `.codex/` は今のとおり（`.codex/bin/` は保護の path、`.codex/README.md` は classifier で docs、`.codex/config.toml` は classifier の `unknown` で止まる）。一次情報（2026-12-08 に確かめた）: Claude Code は下の directory の `.claude/settings.json` をその directory を session の作業の directory にした時に読み（https://code.claude.com/docs/en/settings 「Claude Code reads the shared `.claude/settings.json` from the session's primary working directory」）、`.claude/agents/` は作業の directory から repository の root まで遡って読む（https://code.claude.com/docs/en/sub-agents 「every `.claude/agents/` between there and the repository root is scanned」）。Codex は project の root から作業の directory までの `.codex/config.toml` を、信頼した project で読む（https://learn.chatgpt.com/docs/config-file/config-basic 「For security, Codex loads project `.codex/` layers only when you trust the project.」、config-advanced の「Codex walks from the project root to your current working directory and loads every `.codex/config.toml` it finds.」）。今の classifier はこれらの path を `docs` だけと見る（`printf 'docs/.claude/settings.json\n' | bash scripts/ci/classify-changes.sh --files-from-stdin` の true は `docs` だけ。`docs/.codex/config.toml`・`docs/.claude/agents/x.md` も同じ）。大文字小文字の扱いはどの文書にも書かれていないので、`.claude/rules/` と同じく問わない側に倒す。
- S4b skill と command の頭（`scripts/pr-gate.py`。TD-1128）: packet なしの道で、変えた path（rename の旧新を含む）のうち、file 名が大文字小文字を問わず `SKILL.md` のものと、大文字小文字を問わず `.claude/commands/` の下の `.md` を「頭を見る file」とする。頭は byte で決める: file が `---\n` で始まるとき、開きの行の後ろで最初に現れる 3 字 `---`（行のどこでも。値の中・字下げの後ろを含む）が、ちょうど `---` だけの行の頭にあるときだけ、開きからその行までを頭とする。file が BOM（U+FEFF）で始まる、1 行目が `---` で始まるが `---` だけでない、開きの後ろで最初に現れる `---` がちょうど `---` だけの行でない（値の中の `---`、字下げした `---`、`---` の後ろに字がある行）、`---` が無い、のどれかなら区切りが曖昧として止める（Claude Code 2.1.337 の閉じの式は行頭に固定されず、値の中の `---` で頭を終える〈closure round 3 の報告がローカルの 2.1.337 の読み取り処理で確かめた〉。読み手と境界が食い違う形は全部 R3 に回す）。
  - symlink と gitlink（S4b の頭を見る file に限らない）: packet なしの道で、変えた path（rename・copy の旧新を含む、repository のどこでも）の head の git tree の mode が 120000（symlink）か 160000（gitlink）なら止める（「symlink・gitlink の追加・付け替えは R3 の packet で起票する」）。探索の先が親の tree で読めない形（SKILL.md の symlink、探索の directory そのもの・その親〈`docs/.agents`・`docs/.claude`〉・その下の symlink、別の repository の commit を指す gitlink）を、置き場の名の列挙なしで 1 つの規則で塞ぐ。組み直しの前の版の mode の条件（`SKILL.md` が mode 100644、`.claude/skills`・`.agents/skills`・`.claude/commands` の下の 120000）はこの規則に置き換える。普通の file は実行の権限の有無（100644・100755）によらず頭を見る（前の版より頭を見る範囲が広い）。参照先が変わる symlink と gitlink は場所によらず R3 に回す。今の tree の symlink は 18 本（`.claude/skills` の 17 本ほか）、gitlink は 0 本（`git ls-files -s` の mode で数えた）。今ある symlink を変えない直し（指す先の file の本文の直し）は今のとおり通る。
  - status が `modified`・`changed` の file: head の頭が base の頭と byte で同じ（頭が無い同士を含む）でなければ止める。
  - 新しい file（`added`、`renamed`・`copied` の新の path。頭を見る file でなかった path から移る場合を含め、旧の頭は問わない）: 頭が無いか、頭の byte に LF と ASCII の空白のほかの Unicode の一般 category `C*`・`Z*` の字（CR・tab・U+2028 ほか。S1 の単純な形と同じ集合）が無く、LF で分けた頭の行が全部 `name: `・`description: `・`version: ` のどれかと、その直後の、空白・`|`・`>` で始まらない空でない 1 行の値でできているときだけ通す。
  - 止める文は path と理由（「頭が base と違う」「頭に許さない行」「普通の file でない」）を言い、「R3 の packet で起票する」で止める。base と head の取得は `Gate.contents`（取得の失敗は今の定義の file と同じく exit 2 と再実行の案内）。
  - 一次情報（計画の review round 1 の Claude の reviewer が 2026-12-08 に読んだ原文）: https://code.claude.com/docs/en/skills の frontmatter の表「`hooks` | No | Hook definitions as a YAML map keyed by event name, such as `PreToolUse`」「`allowed-tools` | No | Tools Claude can temporarily use without asking permission once this skill is invoked」、https://code.claude.com/docs/en/hooks「hooks can be defined directly in skills and subagents using frontmatter, in the same configuration format as settings-based hooks」。今の repo の skill 20 個の頭の行は `name`・`description`・`version`・`allowed-tools`（2 個）だけ。
- S5 record の抜けの検査（`scripts/pr-gate.py` に関数か小さな subcommand、`scripts/pre-push.sh` がそれを呼ぶ）: GitHub への push で、branch に open の PR があり、pre-push の入力の remote の oid（0 でないもの）を H とする。
  - 対象の PR: H の版で PR が足す active な packet の `Plan Commit` が SHA のもの（packet の道）と、packet が無く PR body の Risk の行が `R2` のもの。R0/R1 と `pending` は対象にしない。packet・PR body の読みは helper の今の読み（`parse_packet`・`body_risk` の行の形）を使う。
  - PR の API の `head.sha` が H と違えば止める（「remote の head が動いた。`git fetch` して再実行」）。
  - H の報告: author が repository の owner（helper の `OWNER`）の PR の issue comment で、前後の空白を除くと `REVIEWED_HEAD=H` になる行を 1 つ以上持つもの（helper の `report_head` と同じ正規化。1 つの comment に複数の報告があってよい）。comment は全 page を読む。
  - 合格: H の報告が無い。または、helper の `Gate.server_record` と同じ読み（owner の `MARKER` の comment がちょうど 1 つ、形と `validate_record` を通る）で得た record の `review.broad` の head が H で audit が 1 本以上あるか、`review.closure` の head が H で `audit` の形（`sync_from` でない）である。outcome（pending・pass・fail）は問わない。それ以外は止める（record が無い・複数・形が崩れた・H の監査が無い）。
  - 止める文は H・報告の comment の URL・回復の手順（origin が GitHub の repository の clean な checkout〈例: 別 dir に `git clone https://github.com/higekiri-w/inventory-system-desktop.git` して `git checkout --detach H`。helper が PR の base と違えば base の版の helper〉で `capture`・`record` してから、元の checkout から push し直す）と `docs/agent-guidance/merge-evidence.md` の record の段を名指す。
  - PR・comment・record・packet の取得の失敗と、H の object が手元に無い場合は止める（fail-closed）。
  - 記録できない事情（capture が別の理由で止まる等）では、今の緊急の bypass（`INVENTORY_PRE_PUSH_BYPASS_REASON=owner-approved`）を owner の承認で使う。新しい逃げ道は足さない。
- S6 docs:
  - `docs/agent-guidance/merge-evidence.md`: Helper の境界の段（packet なしの道の停止の文）に S1 の普通の行と単純な形、S4b の頭の検査、S2 の 1 行として読めない path の停止を書く。116 行目の「1回以上」を座組表の本数の参照だけにする。record の段に「review の報告を置いた head から head を進める push の前に、その head の監査を record する。pre-push が止める（S5）。止まったときの回復の手順」を書く（条件の本文はここ 1 か所）。
  - `docs/ci.md` の Pre-push Contract: S5 の停止を 1 句と、merge-evidence の record の段への link（条件は写さない）。
  - `docs/decision-log.md`: 新しい D-186（決定 S1〜S5・理由・棄却した案〈個別の書き方を 1 つずつ塞ぐ〈TD-1125 の C〉、CommonMark の parser を入れる、skill の置き場を丸ごと保護〈TD-1128 の B〉、検査を server 側に置く、報告ごとに監査の数を比べる、新しい逃げ道の行〉・Guarantee range・Compatibility・Revisit）。D-185 の Guarantee range の「節の位置は見出しの名で比べるので…follow-up の R3 で正の形に直す（TD-1125）」の文を D-186 への参照に置き換え、Compatibility に 1 行として読めない path の停止を足す。
  - `docs/agent-guidance/rule-map.md`: 保護の範囲の行に S1・S4b を、record の行（無ければ足す）に強制の場所（pre-push と helper）を書く。
  - `docs/backlog.md`: D-185 の follow-up の項目から、この lane で済ませた (4) を外す。
- 呼出し側と隣: `scripts/tests/pr-gate.test.py`、`scripts/tests/pre-push.test.sh`、`scripts/tests/run-workflow-tests.sh`（入口、変えない見込み）、`scripts/ci/classify-changes.sh`（変えない）、`scripts/plan-approve.sh`（変えない）、定義の 4 file（S6 が `docs/agent-guidance/merge-evidence.md` を変え、変えた後の 4 file は AC2 が測る）。今の 4 file は組み直した S1 の単純な形を満たす: Coordinator の使い捨ての script（組み直した S1 の規則を書いたもの、repo の外）で `python3 s1-check.py AGENTS.md docs/DEV_WORKFLOW.md docs/AGENT_OPERATING_MANUAL.md docs/agent-guidance/merge-evidence.md` → 4 file とも `non-simple: 0`（2026-12-08、main `0d33bb3a`。計画の版の時点の測定。実装は S6 で `docs/agent-guidance/merge-evidence.md` を変えるので、実装の head では AC2 の test が測る）。本文の始まりの数は同じ 4 file の fence・見出し・印・空行の外の行を、印をはがして最初の字で数えた（同じ日の使い捨ての計測）。

Non-scope: 定義の file・保護の名の追加、classifier の分類、`plan-approve.sh`・PK5、手元の checklist（repo 外。78 行目の教訓は検査に移した後に Coordinator が消す）、skill・command の本文。

## Acceptance Criteria

- AC1: packet なしの道（R0・R1・R2 のそれぞれ）で、定義の file の次の変更が止まり、理由の文に行の番号と中身・受ける形・「R3 の packet で起票する」・同期の案内が出る: 見出しの行の書き換え・追加・削除（定義の見出しの名の付け替えと、親の見出しの重複を含む）、HTML の行、fence の行、`---`・`===`・`-`・`+`・`2.` だけの行、list の印の後ろに空白を 1〜4 字・tab を置いた見出し・fence・HTML（`- # x`・`-  # x`・`- \t# x`・`1.   ## x`・`-   ` + 3 つの backtick・`-  ` + div の HTML の開き）、tab か 4 字以上の字下げで始まる行、link の参照の定義（`[x]: y`・`[^x]: y`・`[label` と `continued]: /new` の 2 行・`\]` を含む label）、list の印の後ろに空白 5 字を置いた文（list の中の字下げの code）、U+2028 を含む行、最初の字が書式の字（U+200B）の行、`<!--`・`-->` を含む普通の文、list の印の後ろの区切りの線・下線（`1. ---`・`+ ***`・`- - -`・`- ===`）、本文が `-`・`_`・`=`・`>`・`~`・`<`・`#` で始まる行、`*` 1 字で始まる本文（`*x`）、本文が数字の印の形の行（`1.`・`- 1.`・`1.  x`）。PR #336 の裁定 issuecomment-7485383760・7486408356 と PR #337 の計画の review round 1〜3 の報告が名指した迂回を 1 つずつ再現して、どれも止まる（`scripts/tests/pr-gate.test.py` の `test_defined_file_changed_lines_must_be_plain`・`test_known_markdown_bypasses_stop` が PASS）。
- AC2: 対照として、定義の file の印の外で、普通の文・表の行（区切りの行を含む）・list の項目（字下げ 2〜3 の入れ子を含む）・`**` の強調・`` ` `` の code・`[` の link・`(` で始まる文・空行を足す・消す・書き換える R1 は通る。全角の空白だけの行は単純な形の外で止まる（`test_defined_file_plain_changes_pass` が PASS）。main の定義の 4 file は単純な形を満たす（`test_defined_files_on_main_are_simple` が実物の 4 file を読んで PASS。S6 で `docs/agent-guidance/merge-evidence.md` を変えるので、実装の head の 4 file で測る）。変えた行に生 HTML の始まり（行の途中の details の開きと閉じの tag、code span の中の山括弧で囲んだ置き換えの名）を置くと止まる（AC1 の test）。
- AC3: 変えていない行に単純な形の外の行（setext の下線・HTML の塊・字下げの code・link の参照の定義、fence の中の長い閉じ〈3 字で開いた fence の中の 4 字の backtick の行〉と info つきの 3 字の backtick の行、`\r`・U+2028・U+3000・U+200B を含む行）がある定義の file は、空行だけを変えても止まる。単純な形の外の字が base にだけある場合（base の見出しの直前の U+2028 を head で LF に置き換える。closure round 3 の報告の例）も止まり、文が外れた版を base と名指す（`test_defined_file_not_simple_stops` が PASS。計画の review round 1 の Codex の報告の 1 件目の並び〈info つきの 3 字の backtick の開き → 4 字の backtick の行 → div の HTML の開きの行 → 文 → 空行 → 3 字の backtick の行〉を含む）。
- AC4: `test_heading_form_stops` が守っていた形（setext の下線 `=`・`-`、閉じの `#`、字下げ 1〜3 の見出し）を新しい test が 1 つずつ止め、見出し 1 の置き場と定義の見出しの重複は、異常な見出しを base と head の両方に置いて文だけを変える場合にも止まる（`test_protected_marker_moved_section_or_new_file_stops` ほか既存の test と新しい場合）。消した test の場合は全部どこかの test に移っている（S1 が指定する PR body の対応の表で確かめる）。
- AC5: 1 行として読めない path は、packet なしの道・packet の道・同期の使い回しの道で止まり、文は道に依らず「path の名を 1 行で読める名に直す」を言い、`reuse undecidable` の文に包まれない（`test_path_must_read_as_one_line` を広げて PASS）。
- AC6: R1 で検査の code と保護の範囲の本文を両方変えた PR は保護の範囲の停止（R3）を出し、検査の code だけの R1 は今のとおり「R2 で出す」を出す（`test_r3_stop_comes_before_r2_stop` と既存の `test_r1_check_code_still_stops`・`test_r1_non_markdown_workflow_path_stops` が PASS）。
- AC7: packet なしの道（R0・R1・R2）で、`docs/.claude/settings.json`・`docs/.claude/settings.local.json`・`docs/.claude/agents/x.md`・`docs/.claude/hooks/x.sh`・`docs/.codex/config.toml`・`src/.CODEX/rules/x.rules`、directory の symlink（mode 120000）の `docs/.claude/agents`・`docs/.claude/hooks`・`docs/.codex` を足すか変えると止まる。対照として `docs/.claude/skills/x/SKILL.md`（頭なし）・`docs/codex-notes.md`・`.codex/README.md` は保護の path で止まらない（`test_nested_agent_config_paths_are_protected` が PASS）。
- AC8: packet なしの道で、`.agents/skills/x/SKILL.md`・`docs/.claude/skills/y/skill.md`・`.claude/commands/z.md` について: 頭の行を 1 字変える・頭に `hooks:` か `allowed-tools:` を足す・頭の無い file に頭を足す・頭を消す → 止まる。新しい file の頭に `hooks:`・`allowed-tools:`・字下げの行・`description: |` → 止まる。SKILL.md を symlink（mode 120000）で足す・`.claude/skills/x` の directory の symlink を足す・付け替える・探索の directory そのもの（`docs/.claude/skills`・`.agents/skills`・`docs/.claude/commands`）を symlink で足す → 止まる。普通の文書を `.claude/commands/` へ copy する → 新しい file として頭を見る。普通の文書を `.claude/commands/` へ rename し頭が同じ → 新しい file として頭を見る。BOM で始まる・`--- ` で始まる・閉じの無い頭・`description:  |`・値の中に `---` がある頭（`description: Plain---text` の後ろに `version: 1` と `---`）・字下げした `---` の後ろにちょうどの `---` がある頭・値の途中に単独の CR がある頭（`description` と `version` を CR だけで区切る）・開きと閉じが CRLF の頭 → 止まる。repository のどこでも、symlink（`docs/.agents`・`docs/.claude`・`docs/x`）と gitlink（mode 160000）を足す・付け替える → 止まる。対照として、`.claude/skills` の今の symlink が指す `.agents/skills/` の下の `SKILL.md` の本文だけを直す → 通る。本文だけの変更、頭が `name`・`description`・`version` だけの新しい file → 通る（`test_skill_frontmatter_changes_stop`・`test_skill_body_and_plain_new_skill_pass` が PASS）。
- AC9: pre-push（`scripts/tests/pre-push.test.sh` の偽の `gh`）で: packet の道（Plan Commit が SHA）と R2 で、H の報告があり record に H の監査が無い → 止まり、文に回復の手順が出る。record の broad の head が H で audit 1 本以上 → 通る。closure の head が H で `audit` → 通る。broad の head が H で audit が空・closure が H で `sync_from` だけ・record が別の head だけ・record が無い・record が 2 つ・record の JSON が崩れた → 止まる。報告の行の後ろに空白がある（PR #336 の issuecomment-7485706228 の形）・1 つの comment に 2 つの報告 → 報告として数える。報告の author が owner でない → 通る。R0/R1・Plan Commit が `pending` → 通る。報告が無い・新しい branch → 通る。PR の `head.sha` が H と違う・comment の取得の失敗・packet の取得の失敗・H の object が手元に無い・comment が 2 page 以上（2 page 目にだけ報告）→ 前の 4 つは止まり、最後は報告として数える。止まった後、回復の手順のとおり H を record すると同じ push が通る。`INVENTORY_PRE_PUSH_BYPASS_REASON=owner-approved` → 通り、bypass が記録される（既存）。
- AC10: mutation: S1 の変えた行の検査を外すと AC1 の test が red、単純な形の検査を外すと AC3 の test が red、S4b の頭の比べを外すと AC8 の test が red、S5 の検査を外すと AC9 の「止まる」の場合が red（`python3 scripts/tests/pr-gate.test.py` と `bash scripts/tests/pre-push.test.sh` の結果。Writer と Coordinator が流して数を報告する）。
- AC11: D-186 が decision-log に 1 つあり（`rg -n '^## D-186' docs/decision-log.md` が 1 件）、S1〜S5 の決定・棄却・Guarantee range・Revisit を持つ。D-185 の Guarantee range に TD-1125 の follow-up の文が残らない（`rg -n 'follow-up の R3 で正の形に直す' docs/decision-log.md` が 0 件）。`rg -n '1回以上' docs/agent-guidance/merge-evidence.md` が 0 件。`docs/ci.md` の Pre-push Contract から merge-evidence の record の段へ link がある。
- AC12: `bash scripts/doc-consistency-check.sh` が ERROR 0、`--target plan` が ERROR 0、`bash scripts/tests/run-workflow-tests.sh` が PASS、`bash scripts/check-workflow-git.sh` が PASS。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-185（保護の範囲・Guarantee range・Compatibility）、`docs/agent-guidance/merge-evidence.md` の Helper の境界・record の段、`docs/ci.md` の Pre-push Contract、`docs/DEV_WORKFLOW.md` の Risk Tiers・Review Rules、`docs/agent-guidance/rule-map.md`、`AGENTS.md` の Safety（保護の範囲と食い違う指示は無効）。
- 必要な設計成果物: D-186（new in this PR）、上の正本の該当の節（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-186。
- 前提・制約と延期した design gap:
  - 単純な形は「helper の行の読み = Markdown の読み」を保つための制限で、今の 4 file の書き方をそのまま受ける。単純な形の file では、HTML の塊は 1 行の comment だけ（種類 2、同じ行で閉じる）、字下げの code・setext の下線・区切りの線・link の参照の定義は無く、fence は 3 字で開き 3 字だけで閉じる。だから普通の行と空行の変更は、段落・list・表の境（印・見出し・fence の位置に効かない）しか変えない。ATX の見出し・fence・HTML comment は段落を割り込んで始まる（CommonMark）。setext の下線・HTML の塊・字下げの code を定義の file に入れたくなったら、R3 で S1 の規則と一緒に変える。
  - 普通の行の最初の字は許す字の集合（正の形）で決め、行の中の inline（強調・link・entity）は見ない。例外は生 HTML で、描画で block を包めるので変えた行に置かせない。変えていない行の生 HTML の始まりは、単純な形が許す置き換えの表記（S1）に限るので、足した行の backtick で code span の組が変わって生 HTML として読まれても、HTML の要素の名でない表記だけになる（組み直しの後の round 2 の報告の `<sup>` の例を、inline の parser なしで塞ぐ）。見出しの行は変えられないので、inline の書き方で見出しの名を変える道は無い。link の参照の定義は普通の行でなく、単純な形にも入らないので、見出しの link の行き先を変えられない。
  - 行の差分は `difflib` の比べで取る。同じ中身の行の並べ替えは追加と削除に見え、両方が普通の行のときだけ通る。base と head の差には head が取り込んでいない main の変更も出るので、S1 の停止にも同期の案内を付ける。
  - S4b は頭の byte の比べと、新しい file の頭の正の形だけを見る。本文に書いた指示（例:「この command を走らせる」）は今のとおり文書で、review なしの道に残る（TD-1128 で頭だけ）。symlink の skill の directory（root の `.claude/skills/` の 17 本）が指す先の `SKILL.md` は、足した時に S4b を通った物（この lane より前の物は今の頭のまま）。
  - S5 は「H の監査が 1 本以上 record にあるか」だけを見る。broad の 2 本のうち 1 本だけを記録した場合は止めず、後の closure の record の `broad audits below minimum` で止まる（今のとおり）。報告を PR の会話の欄（issue comment）に置く今の運用に依る。GitHub の正式な PR review にだけ置いた報告は見ない。
  - S5 は GitHub の PR の branch への push で動く手元の hook の検査（L0。push する人は問わず、見るのは報告と record の author）で、`--no-verify`（`docs/ci.md` が禁じる）と緊急の bypass で外せる。抜けの再発（4 回: #212・#231・#211・#336）はどれも「何も record しない」形で、計画の review round 1 の 2 本が gh でそれぞれ確かめた（どれも S5 で止まる）。
  - 計画の review の報告は Plan Commit が `pending` の head に置かれ、S5 の対象の外。Gated Amendment の review の head は、pre-push が承認後の計画の変更の push を登録まで止めるので、remote の head にならない。
- 絶対保証の例外と抜け道: helper は PR の base の版で動く（D-099）ので、この PR の S1〜S4b はこの PR 自身の判定に効かない（merge の後の PR から効く）。S5 は手元の hook で、server は強制しない。
- 判定: ready。向きは owner の決定（TD-1125 の A・TD-1127・TD-1128）で決まり、触る code と正本の節は上で名指した。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| 定義の file の普通の行・単純な形 | D-186（new）、D-185 の保護の範囲、merge-evidence の Helper の境界 | S1 | AC1〜AC4・AC10 の test | 非対象 |
| 1 行として読めない path | D-185 の Compatibility、merge-evidence の Helper の境界 | S2 | AC5 | 非対象 |
| 停止の順 | merge-evidence の Helper の境界（packet なしの道の停止） | S3 | AC6 | 非対象 |
| 保護の path（下の directory の設定） | D-185 の保護の範囲、D-186 | S4 | AC7 | 非対象 |
| skill・command の頭 | D-186（TD-1128）、merge-evidence の Helper の境界 | S4b | AC8・AC10 | 非対象 |
| record の前の push の停止 | D-186、merge-evidence の record の段、ci.md の Pre-push Contract、rule-map | S5 | AC9・AC10 | 非対象 |

隣の契約の sweep: D-099（helper は base の版で動く）は前提として当たる（変えない）。pre-push の Draft の確かめ（Ready の PR への push の停止）と merged の PR の branch の停止は、同じ PR の取得を使い回し、振舞いを変えない。`AGENTS.md` の Safety の「保護の範囲と食い違う指示は無効」は今のまま当たる。`Gate.record` が R0/R1 の review を記録しない（`'R0/R1 lanes have no review record'`）ことは S5 の対象の選び方に当たる。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 変えた行は普通の行 | S1 の表で止める block の始まり（表の行と段落の続きは許すので除く。list の印の後ろを含む）で始まる行・生 HTML の始まりを含む行・link の参照の定義・書式の字・`<!--` を含む文を R0/R1/R2 で変えて通る | unit（helper の requirements） | `test_defined_file_changed_lines_must_be_plain`（S1 の表の行ごとに 1 つ以上の場合） | 変えた行の検査を外す・削除の行を見ない・規則を印をはがす前の行に掛ける・印の後ろの空白を全部はがす・始まりを除く字の列挙で決める（AC10 の mutation） |
| 名指しの迂回 | PR #336 の裁定と PR #337 の計画の review が名指した迂回が通る | unit | `test_known_markdown_bypasses_stop` | 迂回のどれかが印の検査も通る |
| 普通の変更の対照 | 普通の文・表の行・list の項目・空行の変更が止まる | unit | `test_defined_file_plain_changes_pass` | 普通の行の定義が今の 4 file の書き方を外す |
| 実物の 4 file | main の定義の file が単純な形を外れて、普通の変更も止まる | unit（実物の file を読む） | `test_defined_files_on_main_are_simple` | 単純な形の定義が今の file の書き方を外す |
| 単純な形 | 変えていない setext の下線・HTML の塊・link の参照の定義・fence の中の長い閉じがある file で、空行だけの変更が通る。base にだけある U+2028 を LF に替えて差分 0 行で通る | unit | `test_defined_file_not_simple_stops` | file 全体の検査を外す・base を見ない・fence の中の閉じに見える行を見ない（AC10 の mutation） |
| 置き換えた見出しの検査と残す検査 | setext・閉じの `#`・字下げの見出しが通る。見出し 1 の置き場・定義の見出しの重複が base と head の両方にあると文だけの変更が通る | unit | AC4 の test（`test_heading_form_stops` から移す場合と既存の印の test） | 消した枝の形が新しい検査の外に落ちる・残す検査を消す |
| 同期の案内 | base が main に遅れて main の見出しの変更が差に出るとき、同期の案内が無い | unit | `test_defined_file_changed_lines_must_be_plain` の文の確かめ | S1 の停止の文に `SYNC` を付けない |
| 1 行として読めない path | packet の道・使い回しの道で通る、文が道で変わる、`reuse undecidable` に包まれる | unit | `test_path_must_read_as_one_line`（広げる） | 停止を packet なしの道だけに置く・exit 2 にする |
| 停止の順 | R1 で検査の code と保護の本文を両方変えると「R2 で出す」が先に出る | unit | `test_r3_stop_comes_before_r2_stop` | 順を戻す |
| 下の directory の設定 | `docs/.claude/settings.json` ほかを R0/R1/R2 で足して通る、directory の symlink が通る、skills の頭なしの file・普通の文書が止まる | unit | `test_nested_agent_config_paths_are_protected` | 下の directory・大文字小文字・path そのものを見ない、範囲を広げすぎる |
| skill・command の頭 | 頭の変更・`hooks`・`allowed-tools` を足す・symlink の SKILL.md・探索の directory そのものの symlink・値の中の `---` で終わる頭が通る、本文だけの変更が止まる | unit | `test_skill_frontmatter_changes_stop`・`test_skill_body_and_plain_new_skill_pass` | 頭を比べない・新しい file の頭を見ない・mode を見ない・本文まで止める（AC10 の mutation） |
| record の前の push | 報告のある head から監査の record なしで push が通る、R0/R1・計画の段・報告なし・owner 以外の comment で止まる、取得の失敗で通る、空の audit や `sync_from` を監査と数える、行末の空白の報告を見落とす | shell（偽の `gh`） | `scripts/tests/pre-push.test.sh` の新しい場合（AC9） | 検査を外す・author を見ない・対象の選び方を外す・失敗を飛ばす・record の読みを helper と変える（AC10 の mutation） |
| 既存の印の検査 | 印の範囲の本文・印の対・節の本文全体の検査が弱まる。S1 が入口で先に止めるので、後段の検査を消しても既存の test が通る | unit（既存を移す） | `test_protected_region_body_change_stops` ほか D-185 の既存の test（S1 のどれかの条件で後段に届かない場合は S1 の理由と `SYNC` を求め、後段の検査は両版に同じ異常を置いて普通の文だけを変える場合か `regions` から `protected_change` まで呼ぶ場合で確かめる） | 印の検査を消す・後段の検査を入口の停止の test だけで確かめる |
| 既存の pre-push | Draft の確かめ・merged の PR の停止・bypass が変わる | shell（既存） | `scripts/tests/pre-push.test.sh` の既存の場合 | PR の取得の使い回しで既存の判定を変える |

## Plan Review への申し送り

- 固定の問い (1)〜(5) に加え、「この変更で不要になる記述・条件は無いか」と「境界を緩めていないか（普通の行と単純な形の定義に、helper の読みと Markdown の読みがずれる行が残っていないか。消す見出しの検査が守っていた形が新しい規則の外に落ちていないか。S4b の頭の範囲・S5 の対象の選び方が抜け道にならないか）」を問う。
- 普通の行の定義の反例を探すときは、S1 の表の行ごとに、CommonMark の仕様（ATX・setext の見出し、fence、HTML の塊の 7 種、字下げの code、block quote、list、区切りの線、段落の続き、link の参照の定義）と GFM の表を、印をはがした後の本文と base・head の両方の版に当て、表に無い block の始まりが無いかも問う。
