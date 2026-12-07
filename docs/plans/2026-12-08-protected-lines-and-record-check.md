# Plan Packet: 定義の file の変えた行を普通の行に限り、review の報告を record せずに head を進める push を止める

起票: 2026-12-08（起点 `0d33bb3a`、origin/main）。出所は PR #336 の受けなかった指摘と follow-up に回した指摘（裁定の comment issuecomment-7485383760・7486408356・7487475682）、owner の決定（repo 外の回答台帳 TD-1125「すすめていいよ」〈根本は別の lane で正の形に〉・TD-1127「まとめて 1 本にしよ」〈record の抜けの検査と 1 本の R3 に〉）。decision-log の番号は D-186（予約）。

## Workflow State

- Risk: R3
- Plan Commit: pending
- Amendments: none

`Plan Commit`・`Amendments` は `scripts/plan-approve.sh` が書く（手で写さない）。

## Risk

Risk: R3

Reason:
merge の関門の変更で、helper（`scripts/pr-gate.py`、丸ごと保護の path）の packet なしの道の保護の判定と、`scripts/pre-push.sh` の push の停止の条件を変える（DEV_WORKFLOW の Risk Tiers の R3「merge の関門の変更」）。店のデータ・DB・secret・破壊的なデータの lifecycle には触れないので R4 ではない。

## Goal

Goal Invariant:

### 最小完了条件

- packet なしの道（R0〜R2）で、定義の 4 file（helper の `PROTECTED` が挙げる file）を変える PR は、変えた行（追加と削除の行）がすべて「普通の行」（S1）で、head の file 全体が「単純な形」（S1）のときだけ印の検査に進む。普通の行でない行（見出しの行・HTML・fence・区切りの線を含む）を変えると R3 に回る。PR #336 の Final で出た Markdown の別の書き方の迂回（TD-1125 の 3 件と見出しの名の付け替え）が、どれも packet なしの道で止まる。
- 1 行として読めない path の停止の文が、道（packet の有無）に依らない直し方を言う。helper が classifier に渡すすべての path（packet なしの道・packet の道・同期の使い回しの道）で同じ停止が効く。
- packet なしの道で R3 の停止と R2 の停止の両方に当たる PR は、R3 の停止を先に案内する。
- 下の directory の `.claude/settings.json`・`.claude/settings.local.json`・`.claude/agents/`・`.claude/hooks/`・`.codex/` が、root と同じく保護の path になる。
- open の PR の branch に push するとき、remote の今の head に owner の書いた review の報告（`REVIEWED_HEAD=<その head>` の行を持つ PR の comment）があり、helper の record にその head の review（broad か closure）が無ければ、pre-push が push を止め、record の手順を案内する。

### 失敗定義

- packet なしの道で、定義の file の見出しの行・HTML・fence・区切りの線・字下げの code を足す・消す・書き換えて、印の検査を通って merge できる。普通の行だけを変えて、変えていない行の Markdown の読み（見出し・fence・HTML の塊）を変えて merge できる。
- PR #336 で回したような普通の文・表の行・list の項目・空行だけの変更（今の 4 file の書き方）が、packet なしの道で止まる。
- review の報告を PR に置いた head から、その head の record が無いまま head を進める push が通る（pre-push を迂回する既存の緊急の bypass は除く）。計画の review の段（Plan Commit が `pending`）の push、報告の無い head からの push、owner 以外の comment だけの head からの push が止まる。

### 非目的

- 定義の 4 file と保護の名の選び方（D-185 のまま）。印の範囲の本文の比べ・印の対・節の本文全体を囲む検査（D-185 のまま残す）。
- CommonMark の parser を入れる（helper は gh と標準ライブラリだけ。単純な形に限ることで helper の読みと Markdown の読みを一致させる）。
- 下の directory の `.claude/skills/`（Claude Code は skills を下の directory でもそこの file を読み書きした時に読む。root の `.claude/skills/` と `.agents/skills/` もハーネスの文書で保護の path でないので、同じ扱いにそろえる）。
- record の抜けの検査を server 側（GitHub の required check）に置く（今の push の検査と同じ L0 の置き場に足す）。

## Scope

- S1 定義の file の普通の行と単純な形（`scripts/pr-gate.py` の `regions`・`protected_change`・`Gate.protected`）:
  - 普通の行: (a) 空か、ASCII の空白と tab だけの行。(b) 行頭の空白が 0〜3 個（tab は無い）で、その後ろから list の印（`-`・`*`・`+` か 1〜9 桁の数字と `.`・`)` の後に空白か tab）を何回はがしても、残りが空でなく、`#`・`<`・`>`・`` ``` ``・`~~~` で始まらず、`-`・`=`・`_`・`*`・空白・tab だけでできていない行（表の行・普通の文・list の項目・字下げ 1〜3 の続きの行）。(a)(b) とも、行のどこにも `<!--`・`-->` を含まない。
  - 単純な形: fence の外の行が、普通の行・helper の `HEADING` の形の見出し（字下げなし）・行頭の印の行（`<!-- protected:NAME -->`・`<!-- /protected -->`）・1 行で閉じる HTML comment（`<!--` で始まり `-->` で終わり、間に `-->` が無い）・fence の行（字下げなしの `` ``` `` か `~~~` と英数字・`_`・`-` だけの info、閉じは開きと同じ 3 字だけの行）のどれか。fence は開きと閉じが対になる。fence の中の行は形を問わない。
  - packet なしの道で変えた定義の file は、base と head の行の差分（`difflib` の行の比べ）の追加と削除の行がすべて普通の行で、head の file 全体が単純な形のときだけ、今の印の検査（印の対・本文の比べ・節の本文全体を囲む検査）に進む。外れたら、最初に外れた行の番号と中身（`repr`）を名指し、受ける形（普通の文・表の行・list の項目・空行）を言い、「R3 の packet で起票する」で止める（Fable P3: 止める文が受ける形を言わない）。
  - 置き換えて消す（D-127）: `regions` の見出しの書き方の検査（setext の下線・閉じの `#`・字下げの見出しの停止と、そのための前の行の段落の追跡）、見出し 1 の置き場の検査、定義の見出しの重複の検査。見出しの行は packet なしの道で変えられなくなり、これらが守っていた形はどれも「単純な形」か「普通の行」の外で止まる。`test_heading_form_stops` は、消した枝が守っていた形を 1 つずつ新しい test の場合に移して置き換える（Fable P3: pin の足りない 5 枝を全部 pin する）。置き換えの理由を commit と PR に書く。
  - Markdown を読む code は fence の判定を 1 つにする（Fable P3-4: `markdown`・`sections`・`regions` の 3 つ）。packet の読み（`markdown`・`sections`）の振舞いは変えない。1 つにできなければ、残す理由を `ponytail:` comment に書く。
- S2 1 行として読めない path（`scripts/pr-gate.py` の `classify`・`Gate.requirements`）: 停止を helper が classifier に path を渡す 1 か所（`classify`）に移し、`outside()`・`Gate.sync_merges`・`Gate.code_paths` の使い回しの道にも効かせる。停止の文は道に依らない直し方（「path の名を 1 行で読める名に直す」）を言い、`repr` で path を名指す。
- S3 停止の順（`Gate.requirements`）: packet なしの道で、保護の範囲の停止（`Gate.protected` の印の検査を含む）を、R0/R1 の検査の code の停止（「R2 で出す」）より先に置く。
- S4 下の directory の設定（`scripts/pr-gate.py` の `PROTECTED_PATH`）: `.claude/agents/`・`.claude/hooks/`・`.claude/settings.json` を、どの directory のものも大文字小文字を問わず保護の path にし、`.claude/settings.local.json` を足す。下の directory の `.codex/`（その下の全部と、`.codex` という名の path そのもの〈directory の symlink〉）を大文字小文字を問わず保護の path にする。root の `.codex/` は今のとおり（`.codex/bin/` は保護の path、ほかは classifier の `unknown` で止まる）。一次情報（2026-12-08 に確かめた）: Claude Code は下の directory の `.claude/settings.json` をその directory を session の作業の directory にした時に読み（https://code.claude.com/docs/en/settings 「Claude Code reads the shared `.claude/settings.json` from the session's primary working directory」）、`.claude/agents/` は作業の directory から repository の root まで遡って読む（https://code.claude.com/docs/en/sub-agents 「every `.claude/agents/` between there and the repository root is scanned」）。Codex は project の root から作業の directory までの `.codex/config.toml` を、信頼した project で読む（https://learn.chatgpt.com/docs/config-file/config-basic 「For security, Codex loads project `.codex/` layers only when you trust the project.」、config-advanced の「Codex walks from the project root to your current working directory and loads every `.codex/config.toml` it finds.」）。今の classifier はこれらの path を `docs` だけと見る（`printf 'docs/.claude/settings.json\n' | bash scripts/ci/classify-changes.sh --files-from-stdin` の true は `docs` だけ。`docs/.codex/config.toml`・`docs/.claude/agents/x.md` も同じ）。大文字小文字の扱いはどの文書にも書かれていないので、`.claude/rules/` と同じく問わない側に倒す。
- S5 record の抜けの検査（`scripts/pre-push.sh`）: GitHub への push で、branch に open の PR があり、remote の今の head（pre-push の入力の remote の oid、0 でないもの）を H とする。
  - PR の issue comment のうち、author が repository の owner（helper の `OWNER`）で、行頭から `REVIEWED_HEAD=H` の 1 行を持つものを「H の報告」とする。
  - H の報告があり、owner の書いた workflow record の comment（helper の `MARKER` を持つもの）に、`review.broad.head` か `review.closure.head` が H のものが無ければ、push を止める。止める文は H・報告の comment の URL・「record してから push する」と `docs/agent-guidance/merge-evidence.md` の record の手順を名指す。
  - 止めないとき: PR が active な packet を足していて、H の版のその packet の `Plan Commit` が `pending`（計画の review の段。helper は capture できない）。報告が無い。remote の oid が 0（新しい branch）。
  - PR・comment の取得の失敗は、今の Draft の確かめと同じく止める（fail-closed）。
  - 記録できない事情（capture が別の理由で止まる等。checklist の #211 の場合）では、今の緊急の bypass（`INVENTORY_PRE_PUSH_BYPASS_REASON=owner-approved`）を owner の承認で使う。新しい逃げ道は足さない。
- S6 docs:
  - `docs/agent-guidance/merge-evidence.md`: Helper の境界の段（packet なしの道の停止の文）に S1 の普通の行と単純な形、S2 の 1 行として読めない path の停止を書く（Fable P3-2）。`:116` の「1回以上」を座組表の本数の参照だけにする（Sol P3）。record の段に「review の報告を置いた head から head を進める push の前に record する（pre-push が止める。S5）」を 1 文。
  - `docs/decision-log.md`: 新しい D-186（決定 S1〜S5・理由・棄却した案〈個別の書き方を 1 つずつ塞ぐ〈TD-1125 の C〉、CommonMark の parser を入れる、検査を server 側に置く、新しい逃げ道の行〉・Guarantee range・Compatibility・Revisit）。D-185 の Guarantee range の「節の位置は見出しの名で比べるので…follow-up の R3 で正の形に直す（TD-1125）」の文を D-186 への参照に置き換え、Compatibility に 1 行として読めない path の停止を足す（Fable P3-2）。
  - `docs/agent-guidance/rule-map.md`: 保護の範囲の行に S1 の普通の行を、record の行（無ければ足す）に強制の場所（`scripts/pre-push.sh`）を書く。
  - `docs/backlog.md`: D-185 の follow-up の項目から、この lane で済ませた (4) を外す。
- 呼出し側と隣: `scripts/tests/pr-gate.test.py`、`scripts/tests/pre-push.test.sh`、`scripts/tests/run-workflow-tests.sh`（入口、変えない見込み）、`scripts/ci/classify-changes.sh`（変えない）、`scripts/plan-approve.sh`（変えない）、定義の 4 file（中身は変えない。今の 4 file は S1 の単純な形を満たす: 起票の時に S1 の規則を書いた使い捨ての script で 4 file を読み、外れる行は 0 件）。

Non-scope: 定義の file・保護の名の追加、classifier の分類、`plan-approve.sh`・PK5、手元の checklist（repo 外。78 行目の教訓は検査に移した後に Coordinator が消す）、下の directory の `.claude/skills/`（非目的）。

## Acceptance Criteria

- AC1: packet なしの道（R0・R1・R2 のそれぞれ）で、定義の file の次の変更が止まり、理由の文に行の番号と中身・受ける形・「R3 の packet で起票する」が出る: 見出しの行の書き換え・追加・削除（定義の見出しの名の付け替えと、親の見出しの重複を含む）、`<h1>` などの HTML の行、fence の行の追加・削除・ずらし（字下げ 1 の fence を含む）、閉じない `<!--`・`<div>`、`---`・`===`・`-` だけの行、`- # x` のような list の中の見出し、tab か 4 字以上の字下げで始まる行、`<!--`・`-->` を含む普通の文。PR #336 の裁定 issuecomment-7485383760・7486408356 が名指した迂回（HTML の `<h1>`・fence の閉じの長さ・複数行の HTML comment・`## **Review Rules**`・`## Review&#32;Rules`・fence のずらし・全角の空白の行・見出しの名の付け替え・親の見出しの重複）を 1 つずつ再現して、どれも止まるか印の検査で止まる（`scripts/tests/pr-gate.test.py` の `test_defined_file_changed_lines_must_be_plain`・`test_td1125_bypasses_stop` が PASS）。
- AC2: 対照として、定義の file の印の外で、普通の文・表の行・list の項目（字下げ 2〜3 の入れ子を含む）・空行・全角の空白だけの行を足す・消す・書き換える R1 は通る（`test_defined_file_plain_changes_pass` が PASS）。main の定義の 4 file は単純な形を満たす（`test_defined_files_on_main_are_simple` が実物の 4 file を読んで PASS）。
- AC3: 変えていない行に単純な形の外の行（setext の下線・HTML の塊・字下げの code）がある定義の file は、普通の行だけを変えても止まる（`test_defined_file_not_simple_stops` が PASS）。
- AC4: `test_heading_form_stops` が守っていた形（setext の下線 `=`・`-`、閉じの `#`、字下げ 1〜3 の見出し、見出し 1 の置き場、定義の見出しの重複）を、新しい test が 1 つずつ止める。消した test の場合は全部どこかの test に移っている（commit に対応の表）。
- AC5: 1 行として読めない path（`\n`・`\r` ほか `str.splitlines()` が区切る文字を含む path）は、packet なしの道・packet の道・同期の使い回しの道で止まり、文は道に依らず「path の名を 1 行で読める名に直す」を言う（`test_path_must_read_as_one_line` を packet の道と使い回しの道に広げて PASS）。
- AC6: R1 で検査の code と保護の範囲の本文を両方変えた PR は、保護の範囲の停止（R3）を出す（`test_r3_stop_comes_before_r2_stop` が PASS）。
- AC7: packet なしの道（R0・R1・R2）で、`docs/.claude/settings.json`・`docs/.claude/settings.local.json`・`docs/.claude/agents/x.md`・`docs/.claude/hooks/x.sh`・`docs/.codex/config.toml`・`src/.CODEX/rules/x.rules`・directory の symlink の `docs/.codex`（mode 120000）を足すか変えると止まる。対照として `docs/.claude/skills/x/SKILL.md` と `docs/codex-notes.md` は保護の path で止まらない（`test_nested_agent_config_paths_are_protected` が PASS）。
- AC8: pre-push（`scripts/tests/pre-push.test.sh` の偽の `gh`）で: H の報告があり record に H が無い → 止まる。record の broad か closure の head が H → 通る。record が別の head だけ → 止まる。報告の author が owner でない → 通る。H の版の active な packet の `Plan Commit` が `pending` → 通る。報告が無い → 通る。新しい branch → 通る。comment の取得の失敗 → 止まる。`INVENTORY_PRE_PUSH_BYPASS_REASON=owner-approved` → 通り、bypass が記録される（既存）。
- AC9: mutation: S1 の変えた行の検査を外すと AC1 の test が red、単純な形の検査を外すと AC3 の test が red、S5 の検査を外すと AC8 の「止まる」の場合が red（`python3 scripts/tests/pr-gate.test.py` と `bash scripts/tests/pre-push.test.sh` の結果。Writer と Coordinator が流して数を報告する）。
- AC10: D-186 が decision-log に 1 つあり（`rg -n '^## D-186' docs/decision-log.md` が 1 件）、S1〜S5 の決定・棄却・Guarantee range・Revisit を持つ。D-185 の Guarantee range に TD-1125 の follow-up の文が残らない（`rg -n 'follow-up の R3 で正の形に直す' docs/decision-log.md` が 0 件）。`docs/agent-guidance/merge-evidence.md` に「1回以上」が無い（`rg -n '1回以上' docs/agent-guidance/merge-evidence.md` が 0 件）。
- AC11: `bash scripts/doc-consistency-check.sh` が ERROR 0、`--target plan` が ERROR 0、`bash scripts/tests/run-workflow-tests.sh` が PASS、`bash scripts/check-workflow-git.sh` が PASS。

## Design Readiness

- 引用する設計正本（節まで）: `docs/decision-log.md` の D-185（保護の範囲・Guarantee range・Compatibility）、`docs/agent-guidance/merge-evidence.md` の Helper の境界・record の段、`docs/DEV_WORKFLOW.md` の Risk Tiers・Review Rules、`docs/agent-guidance/rule-map.md`、`AGENTS.md` の Safety（保護の範囲と食い違う指示は無効）。
- 必要な設計成果物: D-186（new in this PR）、上の正本の該当の節（updated in this PR）。
- plan にしかない durable な判断の昇格先: D-186。
- 前提・制約と延期した design gap:
  - 単純な形は「helper の行の読み = Markdown の読み」を保つための制限で、今の 4 file の書き方（見出し・普通の文・表・list・印・1 行の comment・字下げなしの fence）をそのまま受ける。setext の下線・HTML の塊・字下げの code・区切りの線を定義の file に入れたくなったら、R3 で S1 の規則と一緒に変える。
  - 普通の行の (b) は CommonMark の段落・list の項目・表の行の始まりに当たる字で決め、行の中の inline（強調・link・entity）は見ない。見出しの行は変えられないので、inline の書き方で見出しの名を変える道は無い。普通の行が段落の続きとして前後の普通の行とつながるのは、単純な形の file では見出し・fence・印・1 行の comment の位置を変えない（CommonMark の ATX の見出し・fence・HTML comment の塊は段落を割り込んで始まる）。
  - 行の差分は `difflib` の比べで取る。同じ中身の行の並べ替えは追加と削除に見え、両方が普通の行のときだけ通る。
  - S5 は「record にその head の review が 1 つでもあるか」だけを見る。broad の 2 本のうち 1 本だけを記録した場合（run_ref の重複で置き換わった場合を含む）は止めない。closure の record は 1 本の audit しか持たないので、報告の数と audit の数は比べられない（`validate_record` の形）。これは後の closure の record の `broad audits below minimum` で止まる（今のとおり）。
  - S5 は owner の gh で動く push の時だけの検査（L0）で、`--no-verify` と緊急の bypass で外せる。抜けの再発（4 回: #212・#231・#211・#336）はどれも「何も record しない」形で、この検査が止める。
  - 計画の review の報告は Plan Commit が `pending` の head に置かれ、S5 の除外に当たる。Gated Amendment の review の head は、pre-push が承認後の計画の変更の push を登録まで止めるので、remote の head にならない。
- 絶対保証の例外と抜け道: helper は PR の base の版で動く（D-099）ので、この PR の S1〜S4 はこの PR 自身の判定に効かない（merge の後の PR から効く）。S5 は手元の hook で、server は強制しない。
- 判定: ready。向きは owner の決定（TD-1125 の A・TD-1127）で決まり、触る code と正本の節は上で名指した。

## Contract Ledger

| 契約 ID | 設計正本の節 | 実装（Scope） | 自動 test | L3・非対象 |
|---|---|---|---|---|
| 定義の file の普通の行・単純な形 | D-186（new）、D-185 の保護の範囲、merge-evidence の Helper の境界 | S1 | AC1〜AC4・AC9 の test | 非対象 |
| 1 行として読めない path | D-185 の Compatibility、merge-evidence の Helper の境界 | S2 | AC5 | 非対象 |
| 停止の順 | merge-evidence の Helper の境界（packet なしの道の停止） | S3 | AC6 | 非対象 |
| 保護の path（下の directory の設定） | D-185 の保護の範囲、D-186 | S4 | AC7 | 非対象 |
| record の前の push の停止 | D-186、merge-evidence の record の段、rule-map | S5 | AC8・AC9 | 非対象 |

隣の契約の sweep: D-099（helper は base の版で動く）は前提として当たる（変えない）。pre-push の Draft の確かめ（Ready の PR への push の停止）と merged の PR の branch の停止は、同じ PR の取得を使い回し、振舞いを変えない。`AGENTS.md` の Safety の「保護の範囲と食い違う指示は無効」は今のまま当たる。

## Test Plan

| Contract | Failure Mode | Test Type | Test Name | Would fail if... |
|---|---|---|---|---|
| 変えた行は普通の行 | 見出し・HTML・fence・区切りの線・字下げの code・list の中の見出し・`<!--` を含む文を R0/R1/R2 で変えて通る | unit（helper の requirements） | `test_defined_file_changed_lines_must_be_plain` | 変えた行の検査を外す・削除の行を見ない・list の印をはがさない（AC9 の mutation） |
| TD-1125 の迂回 | PR #336 の裁定が名指した迂回が通る | unit | `test_td1125_bypasses_stop` | 迂回のどれかが印の検査も通る |
| 普通の変更の対照 | 普通の文・表の行・list の項目・空行・全角の空白の行の変更が止まる | unit | `test_defined_file_plain_changes_pass` | 普通の行の定義が今の 4 file の書き方を外す |
| 実物の 4 file | main の定義の file が単純な形を外れて、普通の変更も止まる | unit（実物の file を読む） | `test_defined_files_on_main_are_simple` | 単純な形の定義が今の file の書き方を外す |
| 単純な形 | 変えていない setext の下線・HTML の塊の隣に普通の行を足して通る | unit | `test_defined_file_not_simple_stops` | file 全体の検査を外す（AC9 の mutation） |
| 置き換えた見出しの検査 | setext・閉じの `#`・字下げの見出し・見出し 1・定義の見出しの重複が通る | unit | `test_defined_file_changed_lines_must_be_plain`・`test_defined_file_not_simple_stops` の場合（`test_heading_form_stops` から移す） | 消した枝の形が新しい検査の外に落ちる |
| 1 行として読めない path | packet の道・使い回しの道で通る、文が「R3 の packet で起票する」と言う | unit | `test_path_must_read_as_one_line`（広げる） | 停止を packet なしの道だけに置く・文を道で変えない |
| 停止の順 | R1 で検査の code と保護の本文を両方変えると「R2 で出す」が先に出る | unit | `test_r3_stop_comes_before_r2_stop` | 順を戻す |
| 下の directory の設定 | `docs/.claude/settings.json` ほかを R0/R1/R2 で足して通る、skills が止まる | unit | `test_nested_agent_config_paths_are_protected` | 下の directory・大文字小文字・symlink を見ない、skills まで止める |
| record の前の push | 報告のある head から record なしで push が通る、計画の段・報告なし・owner 以外の comment で止まる、取得の失敗で通る | shell（偽の `gh`） | `scripts/tests/pre-push.test.sh` の新しい場合（AC8 の 9 つ） | 検査を外す・author を見ない・pending を除かない・失敗を飛ばす（AC9 の mutation） |
| 既存の印の検査 | 印の範囲の本文・印の対・節の本文全体の検査が弱まる | unit（既存） | `test_protected_region_body_change_stops` ほか D-185 の既存の test | 印の検査を消す |
| 既存の pre-push | Draft の確かめ・merged の PR の停止・bypass が変わる | shell（既存） | `scripts/tests/pre-push.test.sh` の既存の場合 | PR の取得の使い回しで既存の判定を変える |

## Plan Review への申し送り

- 固定の問い (1)〜(5) に加え、「この変更で不要になる記述・条件は無いか」と「境界を緩めていないか（普通の行と単純な形の定義に、helper の読みと Markdown の読みがずれる行が残っていないか。消す見出しの検査が守っていた形が新しい規則の外に落ちていないか。S5 の除外が抜け道にならないか）」を問う。
- 普通の行の定義の反例を探すときは、CommonMark の仕様（ATX・setext の見出し、fence、HTML の塊の 7 種、字下げの code、list、区切りの線、段落の続き）を 1 つずつ当てる。
