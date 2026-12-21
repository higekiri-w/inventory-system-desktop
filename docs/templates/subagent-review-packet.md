# Review Packet（Plan Review・Final Review・差分の review）

独立レビューへ、下の対象情報を埋めて渡す。手順・Risk・承認は [DEV_WORKFLOW.md](../DEV_WORKFLOW.md)、重大度と裁定は [code_review.md](../code_review.md) を正本とし、ここに複製しない。

## Role

read-only の独立 reviewer。tracked file の編集、patch適用、git/PRの変更、範囲外の清掃は禁止。subagent を起動しない（depth 1）。作者の説明とvalidationはclaimとして、対象の正本・差分・実行結果で確認する。初回監査か既存findingのclosureかを区別する。まず検出範囲を確保し、correctness・契約・テスト・文書drift・互換性・データ安全の問題を軽微さや不確実さだけで黙って落とさない。見つけたものは全部報告し、採否と合否は Coordinator の裁定へ渡す（段の終わり方は [DEV_WORKFLOW.md](../DEV_WORKFLOW.md#review-rules) の Review Rules）。

## Target

- Risk / stage（計画の review / Final Review / R2 の差分の review / closure）:
- Plan Packet（R3/R4）。R0〜R2 は PR body の 5 行:
- Source design / critical contracts:
- Contract Ledger（旧 packet は Contract Coverage Ledger と Test Design Matrix）:
- 対象差分（branch と範囲）:
- 初回監査 / closure、既存findings:
- Claimed validationと必要な証拠の場所:
- 読ませないもの（同じ round で 2 本以上の review を回すときの各 reviewer。Plan Review・Final Review とも、Double Audit を含む）: 他の reviewer の結果が置かれた場所すべて（例: PR body、PR の comment / review、Coordinator が保存した local の報告 file、是正 commit の件名・本文。旧形式の packet では `## Review Response` の段落も）。その発注の本文にも他の reviewer の結果とそれ由来の観点を書かない（closure・是正の発注は前回 findings から始めてよい）。[AGENT_OPERATING_MANUAL.md](../AGENT_OPERATING_MANUAL.md) §3 の独立性の項

## 報告の先頭の 1 行

読んだ版を報告の 1 行で返す: `REVIEWED_HEAD=<40 桁の小文字 hex>`（`git rev-parse HEAD` の値。1 行だけ）。Coordinator は `python3 scripts/pr-gate.py record --report <報告の file>` で記録し、helper が capture の head と照合する（D-145 (10)）。

## 計画の review の固定の問い

計画の review（Plan Review）では packet の節の代わりに次を必ず答える（[DEV_WORKFLOW.md](../DEV_WORKFLOW.md) Review Rules）。

1. **普通の一日**。初期状態から操作、利用者が得る結果、翌日の起動・再試行までを追う。開発手順の変更なら、発注から停止と訂正、review、owner の判断までを追う。
   - 普段の操作で目的を達成できるか。判定の冒頭で `成立 / 具体的な反例あり / 外部前提が未確認` のどれかを答える。不成立なら最短の入力と状態の変化、期待した結果との差を示す。危険な結果を防げるかは別に答える。
   - 例外への対策で、普段の操作や確認が増えるのは誰か。実例と試験用の仮定を分け、起こりやすさと影響を分かる範囲で確かめる。普段の負担と開発・保守の手間に見合うか。間違いにくい操作と、その場での訂正や障害時の復旧手順で安全に対応できないか。
2. 登録と生成: Tauri command の登録と bindings の再生成、function-design の新設と対応表、REQ の traceability の再生成、route の生成、operator 画面の到達導線（navigation と到達 test）、文書の新設・改名の索引の義務が Scope と Contract Ledger に漏れていないか。
3. 外の前提: 確かめていない外の前提（library・OS・機器・外の tool・CSV/TSV の形）と、それを確かめる最小の実験。JSON・CSV・設定・cache・command の DTO・生成 bindings に触れるなら producer・consumer・型・精度と範囲・往復・不正な入力・互換。
4. データの安全: 店の実データ・secret を commit しない、local だけ・合成だけの置き場が分かれているか（R4 は packet の `## Data Safety` と照らす）。
5. 前提の出所: 計画の事実と数が実測（command と出力）か出所付きか。owner の要望を AI の要約で裁定していないか。
6. Risk: R2 以下として出された差分では、Risk の判定が正しいか（状態を持つ画面・migration・依存の追加・契約の変更でないか）。
7. 検査の code の R2 では、[DEV_WORKFLOW.md](../DEV_WORKFLOW.md#risk-ごとの最小の流れ) の「Risk ごとの最小の流れ」にある必須の問いに答える。

## closure の固定の問い

[DEV_WORKFLOW.md](../DEV_WORKFLOW.md#review-rules) の Review Rules の closure の固定の問いに答える。

## Contract Audit

R3/R4 は [Contract Audit](../DEV_WORKFLOW.md#contract-audit-r3r4) をsource docsから実施する。Ledgerの行が存在するだけでなく、実装とテストが契約に合うこと、未記載の契約、状態遷移、隣接patternの移植漏れ、test oracleの検出力を確認する。実mutationによるred確認は隔離fixtureで行い、tracked成果物を変更しない。自動化できない確認は L3 の条件に従い、対象画面・到達手順・観測可能な合格基準を示す。

状態遷移・証跡・Readyの変更を扱う場合は、[Workflow State](../DEV_WORKFLOW.md#workflow-state) と [ci.md](../ci.md) の該当契約を直接確認する。専用record/head/base・必要broad/closure/manual/R4・実効rules/CIを確認し、廃止済みの SHA 照合を要求しない。

closureは前回指摘と修正差分、影響する契約から確認する。新しい影響や重大欠陥の根拠があれば拡張し、その理由を示す。既読で変更のない全資料の再読を独自に要求しない。

## Output

findingの書式と重大度は [code_review.md](../code_review.md) の `## Output Shape` と `## Finding Severity` に従う。
