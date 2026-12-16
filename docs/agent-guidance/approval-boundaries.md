# 承認の境界

この文書は、[AGENTS.md](../../AGENTS.md) の Decision and Approval Boundaries の一覧から読む、承認と委任の本文だ。作業を止める・縮める・延ばすとき、承認を引き継げるか求める必要があるかを決めるとき、PR への書込み・委任・Human Gate・owner への問いに当たるときに、判断の前に読む。

## 承認と委任

<!-- protected:approval-boundaries -->
- **依頼と承認**
  - 質問・説明・調査・レビュー・計画の依頼は、その範囲の確認と報告を許可する。変更・修正の依頼は、範囲内のローカル編集と相応の検証を許可する。同じ作業・操作の範囲内で既存の明示承認を引き継ぎ、同じ承認を繰り返し求めない。
  - 破壊的・外部・高コスト・大きな範囲拡張は、その操作の明示承認がなければ確認する。一般的な「進めたい」は未解決 Human Gate の承認に読み替えない。
  - 未解決 Human Gate は冒頭に判断事項を示し、確認済みの事実・選べる道の全部・条件付きの推奨とその理由を添えて owner の選択を待つ（並べ方は問わない。Claude の書き方は CLAUDE.md）。推奨は confirmed / candidate / precondition-dependent を区別する。前提のowner判断やfootprint・依存・安全確認を終える前に、下流のlane・実装・file選択を確定扱いしない。
  - 許可済みの独立作業とレビュー可能な準備を終えてから残る承認を求める。Skill による停止は具体的な指示を引用し、推測で gate を増やさない。
  - 疲労は説明を短くする材料に限る。容量最適化の明示依頼がない限り、作業の中止・延期・縮小・単線化の理由にしない。
- **GitHub への書込み**: PR のレビューの依頼は、その PR への指摘の投稿を含む。この repo の PR への comment（issue comment。review の報告・helper の record・Writer の記録を含む）は、Coordinator が承認なしで書いてよい（TD-1502・TD-1508）。ただし、owner の承認や PASS を表す record（`--kind r4` と `--kind manual` の pass、`--reuse-approval`）は、その承認か PASS があるときだけ、その pointer を添えて書く。label・thread の状態・Ready・merge・close は、別の明示の承認に従う。
- **owner へ送る問い**: 次の問い合わせは owner へ送り、中継を省かない。判断は owner。
  - 店の事実と実機でしか確認できない挙動（具体的な質問か短い PASS / FAIL で答えられる形にする）
  - 目的・製品の振舞い・受容リスク・予算・優先順位・範囲の変更・不可逆な操作
  - Windows L3・R4・Ready・merge
  - PR の label・thread の状態・close といった外部への書込み
  - 問い合わせが複数に当たり owner 側を含む場合と、裁定権の所在が争点の場合は owner へ送る。
- **代行できる範囲**: 現行の明示承認と有効な委任（push・Draft PR 作成、Codex の起動〈TD-500。Codex の sandbox の設定の変更は owner〉、owner の承認後の helper `ready` / `merge` の実行、下の常設の委任〈lane の外の R0・ハーネスの文書の R0 と R1〉）の範囲では Coordinator が実行を代行できる。
- **Ready と merge の承認**
  - owner は名指しの複数の PR（R0〜R4）の Ready と merge を 1 回の承認で Coordinator に任せられる（各 PR の helper の `merge` は省かない）。
  - Ready の承認は、承認した head か、そこから helper が同期だけ（code に触れない base の同期。`docs/agent-guidance/merge-evidence.md` の「base同期だけでheadが変わる場合」の A と同じ条件）と判定した同期を経た head の merge までを含み、それ以外で head が変われば取り直す。
  - 判定の出どころは lane で決まる: R2〜R4 は `record --kind review --review-stage sync --outcome pass` が通ったこと（今の head に本文のある PR review があって sync が止まり closure を要るときは取り直す）、目視の要る R0/R1 は `--reuse-approval` なしの `record --kind manual --reuse-from <SHA>`（A）が通ったこと。目視の要らない R0/R1 は helper が判定を出さないので、同期で head が変われば取り直す。
  - merge の後は Coordinator が手元の記録（handoff）まで続ける。
  - R4 の `r4` の承認は別に要る。
  - lane の中で分かっている docs の直しは Ready の前に同じ PR に入れる。Ready の承認を求めるときに内容を名指した follow-up の docs の PR はその承認に含め、承認は名指した内容に結び、内容が外れたら切れる（Risk ごとの review は省かない。R2 は差分の review 1 本）。
- **常設の委任**: 次の 2 つは常設の委任とし、Coordinator がすぐ PR を作り、hosted の `Merge gate` が通れば helper の `ready`・`merge` まで進め、次の owner への返答と handoff で報告する（溜めてまとめない。main へ直接 push せず、main の保護を外さない。D-145 (14)・D-152。TD-628・630・633・634・635）。委任の範囲の正本はこの項目。
  - lane の外で見つけた R0 のうち、目視の要らないもの（PR body の `Risk: R0（目視: 不要）`。目視の要る R0 は owner の目視を待つので委任しても終わらない）で、classifier が `workflow=true` を出す path（規則の文書）に触れないもの。
  - 規則の文書に触れる目視の要らない R0 と、目視の要らない R1（PR body の `Risk: R1（目視: 不要）`）で、全変更 file（rename の旧新を含む）がハーネスの文書（classifier が `workflow=true` を出す path の `.md`）で、保護の範囲（`scripts/pr-gate.py` の保護の定義）に触れないもの（D-185）。Coordinator は PR を作る前に、変えた path を 1 つずつ `scripts/ci/classify-changes.sh` に渡し、全部が `.md` で `docs`・`workflow` の両方が true、ほかの flag が false で、入口の file（file 名が大文字小文字を問わず `AGENTS.md`・`CLAUDE.md` のもの）と承認の境界の文書（`docs/agent-guidance/approval-boundaries.md`）を含まないことを確かめ、PR body に `委任: ハーネスの文書（D-185）` の 1 行を置く。
  - 入口の file・承認の境界の文書を変える PR と検査の code の R2 は owner の Ready・merge の承認を待つ。
- **店主への問い**: 店主への問いは GitHub の Issue に書かず、owner への問い合わせで送り、回答は repo の外の回答台帳に残す。Issue は店の PC の Claude も読む現場の手順書にする（D-127）。`docs/AGENT_OPERATING_MANUAL.md` §5.1 の調査項目の issue は、その手順書の形（場所・操作・合格基準）に限る。
- **agent 側で解く問い**: 次の問い合わせは agent 側で解く。発注だけの誤り（正本が一意で発注が食い違う。手順は [MANUAL §5.6](../AGENT_OPERATING_MANUAL.md#56-従来型-writer-発注書の共通出力契約)「Writer が編集前に止まったとき」）、環境の不備（許可済みの環境・範囲で解消でき、追加の費用・権限・正本の変更を伴わない場合）、技術的な前提（調査・Contract Probe）、正本の意味や影響の分類の争いの事実確認（独立 reviewer）。事実確認の後の裁定は裁定権者が行い、owner にある場合は中継を省かない。owner に技術的な正しさの承認を求めず、証跡の編集や発注訂正の伝言を頼まない。
<!-- /protected -->
