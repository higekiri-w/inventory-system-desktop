# モデル差分メモ

公式確認日: 2026-12-12（GPT-6.3 Astra と GPT-6.2 Sol の節。Claude Code の節は 2026-09-25）。実モデルが明示された場合だけ該当する補助を使う。設定によるモデル選択や、repositoryでの性能改善の実測結果ではない。

## Effort の選定

Claude 側・Codex 側とも、effort の値と決定日は [AGENT_OPERATING_MANUAL の座組](../AGENT_OPERATING_MANUAL.md#座組) の effort 列が持ち、ここには書かない。effort の選び方の owner 方針（2026-09-14、総 token で効率を判断する）は同じ座組の表の下の注記「effort の選び方」を読む。

## GPT-6.3 Astra

`gpt-6.3-astra`（2026-12-11 公開）。reasoning effort は `low`・`medium`・`high`・`xhigh`・`max`（[gpt-6.3-astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra)）。Codex 向けの prompting の案内（GPT-6.2 の [Prompting GPT-6.2 in Codex](https://learn.chatgpt.com/guides/prompting-gpt-6-2-astra) にあたる頁）は、確認日の時点で無い。出たら読み、この節を直す。

[Using GPT-6.3](https://developers.openai.com/api/docs/guides/latest-model) の助言: GPT-6.2 Astra からは、reasoning effort を含むほかの設定を保ったまま model だけ替えてよい。書式・code の作法・frontend の広い指示を 1 つずつ外して試し、使う側が頼る書式は残す（この repo では発注の Output。報告の 1 行目の `REVIEWED_HEAD=` を helper が読む）。同じ頁が名指す振舞いと例文: 理由が通るなら判断を保ち、誤りなら誤りを名指して直す。結果の確かめ方を書き、別の結果に差し替える前に確かめさせる。一部だけ阻まれたら、残りを仕上げ、できなかった所と理由を書かせる。他人に向けた文では、関係の無い背景と途中の考えを省かせる。

## GPT-6.2 Sol

`gpt-6.2-sol`。reasoning effort は `low`・`medium`・`high`・`xhigh`・`max`（[Models](https://developers.openai.com/api/docs/models)）。

[Prompting GPT-6.2 in Codex](https://learn.chatgpt.com/guides/prompting-gpt-6-2-astra)（この頁は、助言が GPT-6.2 Astra と GPT-6.2 Sol の両方に当たると書く）: 完了の条件と、念入りにする所を書く。高い effort は、長い作業の最後の確かめまで粘るのを助ける。effort の目安は、ざっと見るなら medium、1 つの疑わしい原因を複数の system にまたいで追うなら high、複数の原因が絡みうるなら xhigh。

発注の effort の値は、どの model も [座組](../AGENT_OPERATING_MANUAL.md#座組) が正本で、この節の目安で上書きしない。

## 未知のモデル

共通契約を使う。共通の短い依頼で不足が観測された箇所にだけ補助を追加する。ある model 向けの傾向を別の model へ自動継承しない。effort の選び方を model 間で機械的に揃えない。過去の effort の比べはその model・その設定での観測に限り、通常運用への推奨や品質保証にしない。

## Claude Code との共有境界

共有workflowの契約は同じ。Claudeのモデル補助は `CLAUDE.md` とAnthropicの当該モデル向けガイドを参照する。CLIの設定とAPI専用パラメータを混同しない。

根拠: [Claude Code best practices](https://code.claude.com/docs/en/best-practices)、[Claude model-specific prompting](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/claude-prompting-best-practices)。
