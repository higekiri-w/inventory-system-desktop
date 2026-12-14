---
name: systematic-debugging
description: Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes
---

# 不具合の原因を調べる

症状だけを直すと、同じ原因で別の場所でも失敗する。修正に入る前に、どこで期待した振る舞いから外れたかを確かめる。

失敗する操作や入力を再現し、正常な例や最近の変更と照らし合わせる。層をまたぐ場合は、境界で渡した値と受け取った値を比べる。
失敗した場所にすでに誤った値が届いていれば、呼び出しを遡って、その値が最初に生じた場所を探す。

仮説は一つずつ、条件を一つ変えて確かめる。修正前に元の失敗を再現するテストを実行し、原因を直した後に同じテストが通ることを確かめる。

同じ失敗が再発したら、試した修正・残る症状・設計の前提を照合する。担当交代と相談は [座組](../../../docs/AGENT_OPERATING_MANUAL.md#座組)、審査の終了は [Review Rules](../../../docs/DEV_WORKFLOW.md#review-rules) に従う。

- 呼び出し元を辿って値の出所を調べるときは [root-cause-tracing.md](root-cause-tracing.md) を参照する。
- 不正な値が複数の層を通り抜けたときは [defense-in-depth.md](defense-in-depth.md) を参照する。
- 非同期のテストが待ち時間によって通ったり落ちたりするときは [condition-based-waiting.md](condition-based-waiting.md) を参照する。
