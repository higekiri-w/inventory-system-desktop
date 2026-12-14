計画の独立審査が必要なときの任意の補助。対象は `$ARGUMENTS` の計画と範囲。

1. [Workflow State](../../docs/DEV_WORKFLOW.md#workflow-state) で対象計画と段階を特定し、[座組](../../docs/AGENT_OPERATING_MANUAL.md#座組) で担当と effort を選ぶ。
2. [発注方法 §5.4](../../docs/AGENT_OPERATING_MANUAL.md#54-read-only-の-reviewer--explorer-への発注書) と [固定の問い](../../docs/templates/subagent-review-packet.md) に従い、独立した新しい会話で読み取り専任の審査を依頼する。編集・commit・push・PR 操作は依頼しない。
3. 初回は他の審査結果を渡さず、置き場所も読ませない。修正確認は前回受けた指摘、変更差分と影響する契約から始める。
4. 全指摘と根拠・最小の修正案を Coordinator に返す。[Review Rules](../../docs/DEV_WORKFLOW.md#review-rules) の終了条件を守り、自動で承認や次の段へ進めない。
