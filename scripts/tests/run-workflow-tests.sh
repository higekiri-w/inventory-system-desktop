#!/usr/bin/env bash
# SPEC-MERGE-EVIDENCE / MG-D4: one inventory for local and hosted workflow gates.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
while IFS= read -r shell_file; do
    bash -n "$shell_file"
done < <(rg --files --hidden scripts .codex/bin -g '*.sh' | sort)
ruby -e "require 'yaml'; ARGV.each { |path| YAML.parse_file(path) }" .github/workflows/ci.yml .github/workflows/npm-security-monitor.yml .github/workflows/windows-observe.yml .github/workflows/l3-smoke.yml

# 各組を別のプロセスグループに置き、中断時はその子孫にも終了を伝える。
set -m
python_log=$(mktemp)
cleanup() {
    local pid
    for pid in $(jobs -p); do
        kill -- "-$pid" 2>/dev/null || true
    done
    wait
    rm -f "$python_log"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

python3 scripts/tests/pr-gate.test.py </dev/null > "$python_log" 2>&1 &
python_pid=$!
(
    bash scripts/tests/classify-changes.test.sh
    bash scripts/tests/check-command-drift.test.sh
    bash scripts/tests/pre-push.test.sh
    bash scripts/tests/local-ci.test.sh
    bash scripts/tests/codex-safe-wrappers.test.sh
    bash scripts/tests/claude-hooks.test.sh
    bash scripts/tests/public-sanitization.test.sh
    bash scripts/tests/doc-consistency-plan-packet.test.sh
    bash scripts/tests/workflow-git-checks.test.sh
    bash scripts/tests/plan-approve.test.sh
    bash scripts/tests/reading-order-drift.test.sh
    bash scripts/tests/ci-workflow.test.sh
    bash scripts/tests/merge-gate.test.sh
) </dev/null &
shell_pid=$!

# ログと失敗時の終了コードは従来の検査順を優先する。
shell_rc=0
python_rc=0
wait "$shell_pid" || shell_rc=$?
wait "$python_pid" || python_rc=$?
cat "$python_log" >&2
if ((shell_rc)); then exit "$shell_rc"; fi
exit "$python_rc"
