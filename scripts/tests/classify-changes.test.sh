#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CLASSIFIER="$REPO_ROOT/scripts/ci/classify-changes.sh"

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

value_for() {
    local output="$1"
    local key="$2"
    printf '%s\n' "$output" | awk -F= -v key="$key" '$1 == key { print $2 }'
}

assert_value() {
    local output="$1"
    local key="$2"
    local expected="$3"
    local actual
    actual="$(value_for "$output" "$key")"
    [[ "$actual" == "$expected" ]] || fail "$key expected $expected, got ${actual:-missing}"
}

assert_contract() {
    local output="$1"
    local count
    count="$(printf '%s\n' "$output" | awk 'NF { count++ } END { print count + 0 }')"
    [[ "$count" == "9" ]] || fail "expected 9 output lines, got $count"
    for key in rust rust_drift frontend docs env generated traceability workflow unknown; do
        local value
        value="$(value_for "$output" "$key")"
        [[ "$value" == "true" || "$value" == "false" ]] || fail "$key is not boolean"
    done
}

classify_paths() {
    printf '%s\n' "$@" | "$CLASSIFIER" --files-from-stdin
}

[[ -x "$CLASSIFIER" ]] || fail "shared classifier is missing or not executable"

# SPEC-MERGE-EVIDENCE / MG-D3/D4: policy needs regressions without Rust/frontend.
# SPEC-WF-HARNESS5-D1: review-checklist is policy; plugin contents stay policy (the manifest is full).
for path in AGENTS.md CLAUDE.md docs/ci.md docs/DEV_WORKFLOW.md docs/agent-guidance/shared.md docs/templates/plan-packet.md docs/quality/review-checklist.md .agents/skills/example/SKILL.md .agents/skills/example/hooks/hooks.json .claude/rules/commands.md .claude/commands/check.md .github/pull_request_template.md; do
    output="$(classify_paths "$path")"
    assert_value "$output" docs true
    assert_value "$output" workflow true
    assert_value "$output" rust false
    assert_value "$output" frontend false
done

# D-192 / D-185 (3): the approval boundaries document is a harness doc (docs and workflow only); the standing
# delegation leaves it out by name, not by flag.
output="$(classify_paths docs/agent-guidance/approval-boundaries.md)"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" workflow true
for key in rust rust_drift frontend env generated traceability unknown; do
    assert_value "$output" "$key" false
done

# SPEC-WF-HARNESS5-D1: unrelated docs stay out of workflow.
for path in docs/backlog.md docs/quality/other.md; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    assert_value "$output" docs true
    assert_value "$output" workflow false
done

output="$(classify_paths docs/ci.md)"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" rust false
assert_value "$output" frontend false
assert_value "$output" unknown false

for path in src/features/example/view.tsx public/favicon.ico index.html package.json package-lock.json .npmrc tsconfig.json vite.config.ts vitest.config.ts eslint.config.js prettier.config.js .prettierrc.json .prettierignore components.json tailwind.config.ts; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    assert_value "$output" frontend true
    assert_value "$output" unknown false
done

# MG-D4 / D-254: 一覧だけの差分は frontend だけを選ぶ。
output="$(classify_paths eslint-suppressions.json)"
assert_contract "$output"
assert_value "$output" frontend true
for key in rust workflow unknown; do
    assert_value "$output" "$key" false
done

# MG-D4 / UI-USW-D5 の 6: T10 が窓の権限ファイルを直接読む。
for path in src-tauri/src/lib.rs src-tauri/capabilities/secondary.json src-tauri/capabilities/default.json; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    for key in rust generated traceability rust_drift; do
        assert_value "$output" "$key" true
    done
    for key in docs env workflow unknown; do
        assert_value "$output" "$key" false
    done
    if [[ "$path" == src-tauri/capabilities/default.json ]]; then
        assert_value "$output" frontend true
    else
        assert_value "$output" frontend false
    fi
done

output="$(classify_paths src/features/example/view.test.tsx)"
assert_contract "$output"
assert_value "$output" frontend true
assert_value "$output" traceability true
assert_value "$output" rust_drift true

output="$(classify_paths config/.env.local)"
assert_contract "$output"
assert_value "$output" frontend true
assert_value "$output" env true

output="$(classify_paths src/lib/bindings.ts)"
assert_contract "$output"
assert_value "$output" generated true
assert_value "$output" rust_drift true

# MG-D4 / O-P3-5 / SPEC-WF-HARNESS5-D1: control paths stay full, not merely workflow=true.
for path in scripts/local-ci.sh .github/merge-gate-ruleset.json .codex/bin/read-safe-file.sh .claude/settings.json .claude/hooks/check-plan-on-exit.sh .claude/agents/reviewer.md .claude/agents/sub/writer.md .agents/skills/example/.claude-plugin/plugin.json .claude/skills/example/.claude-plugin/plugin.json; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    for key in rust rust_drift frontend docs env generated traceability workflow; do
        assert_value "$output" "$key" true
    done
    assert_value "$output" unknown false
done

output="$(classify_paths .github/pull_request_template.md)"
assert_contract "$output"
assert_value "$output" workflow true
assert_value "$output" unknown false

# D-059 / SPEC-HOOK-01 / CH6: Claude settings, hooks, and commands route to workflow.
for path in .claude/settings.json .claude/hooks/check-plan-on-exit.sh .claude/commands/plan-rally.md; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    assert_value "$output" workflow true
    assert_value "$output" unknown false
done

output="$(classify_paths .claude/skills/example/SKILL.md)"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" workflow true
assert_value "$output" unknown false

for path in mystery.xyz unknown/deep/file.bin; do
    output="$(classify_paths "$path")"
    assert_contract "$output"
    for key in rust rust_drift frontend docs env generated traceability workflow unknown; do
        assert_value "$output" "$key" true
    done
done

output="$(cd "$REPO_ROOT" && "$CLASSIFIER" --base does-not-exist --head HEAD 2>/dev/null)"
assert_contract "$output"
for key in rust rust_drift frontend docs env generated traceability workflow unknown; do
    assert_value "$output" "$key" true
done

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
git -C "$tmp" init -q
git -C "$tmp" config user.name test
git -C "$tmp" config user.email test@example.invalid
printf 'base\n' > "$tmp/README.md"
mkdir -p "$tmp/src"
printf 'export const removed = true;\n' > "$tmp/src/removed.ts"
git -C "$tmp" add README.md src/removed.ts
git -C "$tmp" commit -qm base
git -C "$tmp" branch -M main
base_sha="$(git -C "$tmp" rev-parse HEAD)"
git -C "$tmp" update-ref refs/remotes/origin/main "$base_sha"
git -C "$tmp" switch -qc feature
mkdir -p "$tmp/docs"
printf 'docs\n' > "$tmp/docs/example.md"
git -C "$tmp" add docs/example.md
git -C "$tmp" commit -qm docs
mkdir -p "$tmp/src"
printf 'export {};\n' > "$tmp/src/example.ts"
git -C "$tmp" add src/example.ts
git -C "$tmp" commit -qm frontend

output="$(cd "$tmp" && "$CLASSIFIER")"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" frontend true
assert_value "$output" unknown false

git -C "$tmp" update-ref -d refs/remotes/origin/main
output="$(cd "$tmp" && "$CLASSIFIER")"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" frontend true
assert_value "$output" unknown false

git -C "$tmp" switch -q main
git -C "$tmp" update-ref refs/remotes/origin/main "$base_sha"
git -C "$tmp" switch -qc delete-only
git -C "$tmp" rm -q src/removed.ts
git -C "$tmp" commit -qm delete-frontend
output="$(cd "$tmp" && "$CLASSIFIER")"
assert_contract "$output"
assert_value "$output" frontend true
assert_value "$output" unknown false

git -C "$tmp" switch -q main
git -C "$tmp" switch -qc rename-only
mkdir -p "$tmp/docs"
git -C "$tmp" mv src/removed.ts docs/renamed.md
git -C "$tmp" commit -qm rename-frontend-to-docs
output="$(cd "$tmp" && "$CLASSIFIER")"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" frontend true
assert_value "$output" unknown false

git -C "$tmp" switch -q main
git -C "$tmp" switch -qc copy-only
mkdir -p "$tmp/docs"
cp "$tmp/src/removed.ts" "$tmp/docs/copied.md"
git -C "$tmp" add docs/copied.md
git -C "$tmp" commit -qm copy-frontend-to-docs
output="$(cd "$tmp" && "$CLASSIFIER")"
assert_contract "$output"
assert_value "$output" docs true
assert_value "$output" frontend true
assert_value "$output" unknown false

# MG-D4: 権限を含む改名の旧側・新側と削除。改名は複数パスの合成も兼ねる。
capability=src-tauri/capabilities/default.json
mkdir -p "$tmp/src-tauri/capabilities"
git -C "$tmp" mv README.md "$capability"
git -C "$tmp" commit -qm rename-to-capability
assert_capability_diff() {
    output="$(cd "$tmp" && "$CLASSIFIER" --base "$1" --head "$2")"
    assert_value "$output" frontend true
    assert_value "$output" rust true
    assert_value "$output" docs "$3"
    assert_value "$output" unknown false
}
assert_capability_diff HEAD^ HEAD true
assert_capability_diff HEAD HEAD^ true
git -C "$tmp" rm -q "$capability"
git -C "$tmp" commit -qm delete-capability
assert_capability_diff HEAD^ HEAD false

# D-190: opt in without changing the classifier used by the approval helper.
doc_trace() {
    printf '%s\n' "${@:2}" | "$CLASSIFIER" --with-doc-trace --files-from-stdin |
        grep -qx "doc_trace=$1" || fail "doc_trace: $*"
}
req=docs/spec/requirements.md
doc_trace true "$req"
output="$(printf '%s\n' docs/function-design/example.md docs/ci.md docs/FUNCTION_DESIGN.md | "$CLASSIFIER" --with-doc-trace --files-from-stdin)"
assert_value "$output" doc_trace true
assert_value "$output" workflow true
doc_trace false docs/ci.md
for other in README.md docs/example.txt docs/function-design/90-traceability.md src/lib/bindings.ts src/example.test.ts src-tauri/build.rs scripts/ci/check-doc-trace.sh unclassified; do
    doc_trace false "$req" "$other"
done
assert_value "$("$CLASSIFIER" --with-doc-trace --all)" doc_trace false
assert_value "$("$CLASSIFIER" --with-doc-trace --base missing --head HEAD)" doc_trace false
git -C "$tmp" switch -q main
mkdir -p "$tmp/docs/spec"
cp "$tmp/README.md" "$tmp/$req"
git -C "$tmp" add "$req"
git -C "$tmp" commit -qm copy-from-root
doc_diff() {
    output="$(cd "$tmp" && "$CLASSIFIER" --with-doc-trace --base "$1" --head "$2")"
    assert_value "$output" doc_trace "$3"
}
doc_diff HEAD^ HEAD false
doc_diff HEAD HEAD^ true
git -C "$tmp" mv "$req" "$tmp/other.md"
git -C "$tmp" commit -qm move-to-root
doc_diff HEAD^ HEAD false
doc_diff HEAD HEAD^ false
printf 'ambiguous\n' > "$tmp/docs/spec/"$'requirements.md\ndocs.md'
git -C "$tmp" add docs/spec
git -C "$tmp" commit -qm newline
doc_diff HEAD^ HEAD false
assert_value "$output" unknown true

echo "PASS: classify-changes"
