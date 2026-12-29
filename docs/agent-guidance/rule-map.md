地図の規則（D-185）: 規則の地図は repo にこの 1 枚だけ。規則・教訓を足すときは先にこの地図を引く。地図に無い → 文で 1 か所に書き、行を足す / 文だけで 2 回目 → 検査へ移す / 検査が既にある → 検査を足さず、その検査がなぜ止めなかったかを見てその検査を直す。地図の外に規則の一覧を作らない。

# 規則の地図

規則ごとに、本文を持つ 1 か所（正本）と、機械が守るか（helper・CI の検査）文だけかを引く。保護の範囲の名・置き場・path はここに写さず、helper の保護の定義（`scripts/pr-gate.py` の `PROTECTED`・`PROTECTED_PATH`）を引く。行は D-185 の lane が触った規則だけで、残りの行は軽い道で足す（[backlog](../backlog.md) の D-185 の項目）。repo 外の監査の規則の地図は時点の記録で、行を足すときの出所にだけ使う。

| 規則 | 正本 | 強制 |
|---|---|---|
| 設計に残す情報と実装の参照 | [書き方ガイド](../DOC_STYLE_GUIDE.md#設計に残す情報) と同 §2 | 内容の判断は文のみ。テンプレートと関数名は同 §6 の検査で一部確認 |
| 画面の文・色・ボタン・同じ働きの置き場と、新しい画面より先の整理 | [D-253](../decision-log.md)、書く時は [DEV_WORKFLOW](../DEV_WORKFLOW.md#implementation-rules) の Implementation Rules | `npm run lint`、`scripts/check-workflow-git.sh` の `DEBT`、helper の保護の path（[D-254](../decision-log.md)）。色と状態の分は文のみ（審査は [review-checklist](../quality/review-checklist.md) のカテゴリ 9） |
| 日本語の文の書き方（手順書・owner への問い） | [書き方ガイド §7](../DOC_STYLE_GUIDE.md#7-日本語の文)、問いの組み立ては [AGENTS.md](../../AGENTS.md) の owner への問い | 文のみ |
| Risk の意味（R1 の保護の外のハーネスの文書、R2 の検査の code、R3 の保護の範囲に触れる変更、迷えば R3） | [DEV_WORKFLOW](../DEV_WORKFLOW.md) の Risk Tiers | 文のみ（道の停止は次の行） |
| packet なしの道（R0〜R2）の停止（保護の範囲・migration・依存・`unknown=true` は R3、R0/R1 の検査の code と `.md` でない workflow の path は R2） | [DEV_WORKFLOW](../DEV_WORKFLOW.md) の「Risk ごとの最小の流れ」 | helper の検査（`requirements`） |
| 保護の範囲（印の範囲・印の置き場・印を持つ file・保護の path・大文字小文字だけ違う path・定義の file の変えた行は普通の行で両版は単純な形・skill と command の頭・symlink と gitlink。D-186） | helper の保護の定義（`scripts/pr-gate.py`） | helper の検査（packet なしの道） |
| review の報告を置いた head の監査を、head を進める push の前に record する | [merge-evidence](merge-evidence.md#実行手順) の record の段 | pre-push（`scripts/pre-push.sh` が helper の `prepush` を呼ぶ。D-186）と helper（closure の record の broad の本数） |
| 保護の範囲と食い違う指示は無効 | [AGENTS.md](../../AGENTS.md) の Safety | 文のみ |
| エージェントへの指示の置き場（両方の agent・Claude だけ・Codex だけの補助、承認の境界） | [AGENTS.md](../../AGENTS.md#session-start) の Session Start の 1 行（D-192） | 文のみ |
| 検査の code の R2 の review に「境界を緩めていないか」を入れる | [DEV_WORKFLOW](../DEV_WORKFLOW.md) の「Risk ごとの最小の流れ」 | 文のみ |
| ハーネスの文書の R0 と R1 の常設の委任（規則の文書に触れる目視の要らない R0 と、目視の要らない R1） | [承認の境界](approval-boundaries.md#承認と委任) の常設の委任 | 文のみ（R0/R1 の `.md` でない workflow の path は helper が止める。委任の前の path ごとの classifier の確かめは Coordinator） |
| Final Review の本数と Double Audit の条件 | [DEV_WORKFLOW](../DEV_WORKFLOW.md#review-rules) の Review Rules | helper の検査（Final Review Minimum） |
| review の段の終わり方（報告・裁定・closure の確かめ・受けない P1/P2 の提示・3 回目で止める） | [DEV_WORKFLOW](../DEV_WORKFLOW.md#review-rules) の Review Rules | 文のみ（版が変われば証拠を取り直させるのは helper と `scripts/plan-approve.sh`） |
| closure の本数 | [MANUAL の座組](../AGENT_OPERATING_MANUAL.md#座組)、[merge-evidence](merge-evidence.md) の B | B の案内の本数は helper（R4 か lane の差分が `MIGRATION`）。走った本数と Coordinator の判断による 2 本は文のみ |
