#!/usr/bin/env bash
set -euo pipefail

SOURCE_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

assert_contains() {
    local file="$1"
    local pattern="$2"
    grep -Fq -- "$pattern" "$file" || fail "$file does not contain: $pattern"
}

assert_not_contains() {
    local file="$1"
    local pattern="$2"
    if grep -Fq -- "$pattern" "$file"; then
        fail "$file unexpectedly contains: $pattern"
    fi
}

assert_last_contains() {
    local file="$1"
    local pattern="$2"
    tail -n 1 "$file" | grep -Fq -- "$pattern" ||
        fail "last line of $file does not contain: $pattern"
}

assert_before() {
    local file="$1"
    local first="$2"
    local second="$3"
    local first_line
    local second_line

    first_line="$(grep -nF -- "$first" "$file" | head -n 1 | cut -d: -f1)"
    second_line="$(grep -nF -- "$second" "$file" | head -n 1 | cut -d: -f1)"
    [[ -n "$first_line" && -n "$second_line" && "$first_line" -lt "$second_line" ]] ||
        fail "$file does not run '$first' before '$second'"
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
repo="$tmp/repo"
bin="$tmp/bin"
mkdir -p "$repo/scripts/ci" "$repo/scripts/tests" "$repo/src-tauri/src" "$bin"
cp "$SOURCE_ROOT/scripts/pre-push.sh" "$repo/scripts/pre-push.sh"
cp "$SOURCE_ROOT/scripts/ci/classify-changes.sh" "$repo/scripts/ci/classify-changes.sh"
cp "$SOURCE_ROOT/scripts/ci/check-doc-trace.sh" "$repo/scripts/ci/"
cp "$SOURCE_ROOT/scripts/pr-gate.py" "$repo/scripts/pr-gate.py"
printf '#!/bin/bash\nexit 0\n' > "$repo/scripts/doc-consistency-check.sh"
printf '#!/bin/bash\nexit 0\n' > "$repo/scripts/check-env-safety.sh"
printf '#!/bin/bash\nexit "${FAKE_WORKFLOW_GIT_EXIT:-0}"\n' > "$repo/scripts/check-workflow-git.sh"

cat > "$bin/gh" <<'EOF'
#!/bin/bash
printf 'gh %s\n' "$*" >> "$CALL_LOG"
if [[ "${FAKE_GH_EXIT:-0}" != "0" ]]; then
    exit "$FAKE_GH_EXIT"
fi
# D-186 (S5): the helper's REST reads (gh api --hostname github.com -X GET -H ACCEPT PATH ...) from files under $FAKE_API.
if [[ "$1" == "api" ]]; then
    path="$8"
    if [[ -n "${FAKE_API_FAIL:-}" && "$path" == *"$FAKE_API_FAIL"* ]]; then
        exit 1
    fi
    # List files hold every page; like gh, answer the first page alone, each page in turn (--paginate) or one array of
    # the pages (--paginate --slurp).
    pages() {
        if [[ " $* " == *" --paginate "* && " $* " == *" --slurp "* ]]; then cat "$file"
        elif [[ " $* " == *" --paginate "* ]]; then jq -c '.[]' "$file"
        else jq -c '.[0]' "$file"; fi
    }
    case "$path" in
        */pulls/7/files*) file="$FAKE_API/files.json" pages "$@" ;;
        */issues/7/comments*) file="$FAKE_API/comments.json" pages "$@" ;;
        */contents/*)
            name="${path#*/contents/}"
            jq -n --rawfile text "$FAKE_API/contents/${name%%\?*}" '{encoding: "base64", content: ($text | @base64)}'
            ;;
        */pulls/7)
            jq -n --arg head "$FAKE_PR_HEAD" --arg body "$FAKE_PR_BODY" --arg base "${FAKE_PR_BASE:-main}" '{number: 7, state: "open", draft: true, body: $body,
                head: {sha: $head, ref: "feature", repo: {full_name: "higekiri-w/inventory-system-desktop"}},
                base: {sha: $head, ref: $base, repo: {full_name: "higekiri-w/inventory-system-desktop"}}}'
            ;;
        *) exit 3 ;;
    esac
    exit 0
fi
head_branch=""
query=""
state=""
while [[ $# -gt 0 ]]; do
    if [[ "$1" == "--head" && $# -ge 2 ]]; then
        head_branch="$2"
        shift 2
    elif [[ "$1" == "--state" && $# -ge 2 ]]; then
        state="$2"
        shift 2
    elif [[ "$1" == "--jq" ]]; then
        query="$2"
        shift 2
    else
        shift
    fi
done
# Run gh's jq expression against synthetic API data instead of pre-filtering the result.
if [[ "$state" == "merged" ]]; then
    if [[ "${FAKE_MERGED_EXIT:-0}" != "0" ]]; then
        exit "$FAKE_MERGED_EXIT"
    fi
    if [[ -n "${FAKE_MERGED_HEAD:-}" && "$head_branch" == "$FAKE_MERGED_HEAD" ]]; then
        printf '[{"number":42}]' | jq -r "$query"
    else
        printf '[]' | jq -r "$query"
    fi
elif [[ -n "${FAKE_READY_HEAD:-}" && "$head_branch" == "$FAKE_READY_HEAD" ]]; then
    printf '[{"isDraft":false,"number":7}]' | jq -r "$query"
elif [[ -n "${FAKE_GH_DRAFT:-}" ]]; then
    printf '[{"isDraft":%s,"number":7}]' "$FAKE_GH_DRAFT" | jq -r "$query"
else
    printf '[]' | jq -r "$query"
fi
EOF

cat > "$bin/npm" <<'EOF'
#!/bin/bash
printf 'npm %s\n' "$*" >> "$CALL_LOG"
if [[ "${FAKE_NPM_FAIL_ON:-}" == "$*" ]]; then
    exit 23
fi
EOF

cat > "$bin/cargo" <<'EOF'
#!/bin/bash
printf 'cargo %s\n' "$*" >> "$CALL_LOG"
if [[ "${FAKE_CARGO_FAIL_ON:-}" == "$*" ]]; then
    exit 24
fi
EOF

chmod +x "$bin/gh" "$bin/npm" "$bin/cargo"
chmod +x "$repo/scripts/pre-push.sh" "$repo/scripts/ci/classify-changes.sh"
chmod +x "$repo/scripts/doc-consistency-check.sh" "$repo/scripts/check-env-safety.sh" "$repo/scripts/check-workflow-git.sh"

git -C "$repo" init -q
git -C "$repo" config user.name test
git -C "$repo" config user.email test@example.invalid
git -C "$repo" remote add origin https://github.com/higekiri-w/inventory-system-desktop.git
printf 'base\n' > "$repo/README.md"
git -C "$repo" add README.md
git -C "$repo" commit -qm base
git -C "$repo" branch -M main
base_sha="$(git -C "$repo" rev-parse HEAD)"
git -C "$repo" switch -qc feature
mkdir -p "$repo/src"
printf 'export {};\n' > "$repo/src/example.ts"
git -C "$repo" add src/example.ts
git -C "$repo" commit -qm frontend
head_sha="$(git -C "$repo" rev-parse HEAD)"

# D-186 (S5): the default API answers: an R2 PR whose head is the pushed remote oid, one plain file, no comments.
api="$tmp/api"
mkdir -p "$api/contents/docs/plans"
printf '[[{"filename":"docs/example.md","status":"modified"}]]' > "$api/files.json"
printf '[[]]' > "$api/comments.json"

run_hook() {
    local draft="$1"
    local bypass="${2:-}"
    local remote_branch="${3:-feature}"
    local ready_head="${4:-}"
    local command_path="${5:-$bin:$PATH}"
    local remote_oid="${6:-$base_sha}"
    local log="$tmp/calls.log"
    : > "$log"
    (
        cd "$repo"
        {
            printf 'refs/heads/feature %s refs/heads/%s %s\n' "$head_sha" "$remote_branch" "$remote_oid"
            if [[ -n "${7:-}" ]]; then
                printf 'refs/heads/other %s refs/heads/other %s\n' "$7" "$remote_oid"
            fi
        } |
            PATH="$command_path" CALL_LOG="$log" FAKE_GH_DRAFT="$draft" \
            FAKE_GH_EXIT="${FAKE_GH_EXIT:-0}" \
            FAKE_MERGED_HEAD="${FAKE_MERGED_HEAD:-}" \
            FAKE_MERGED_EXIT="${FAKE_MERGED_EXIT:-0}" \
            FAKE_NPM_FAIL_ON="${FAKE_NPM_FAIL_ON:-}" \
            FAKE_CARGO_FAIL_ON="${FAKE_CARGO_FAIL_ON:-}" \
            FAKE_WORKFLOW_GIT_EXIT="${FAKE_WORKFLOW_GIT_EXIT:-0}" \
            FAKE_READY_HEAD="$ready_head" \
            FAKE_API="$api" FAKE_PR_BASE="${FAKE_PR_BASE:-main}" FAKE_PR_HEAD="${FAKE_PR_HEAD:-$remote_oid}" FAKE_API_FAIL="${FAKE_API_FAIL:-}" \
            FAKE_PR_BODY="${FAKE_PR_BODY:-Risk: R2（目視: 不要）}" \
            INVENTORY_PRE_PUSH_BYPASS_REASON="$bypass" \
            /bin/bash scripts/pre-push.sh origin https://github.com/example/repo.git
    )
}

run_hook true
assert_contains "$repo/.local/quality-check.log" "PASS "
grep -Fq "workflow-git" "$repo/.local/quality-check.log" || fail "workflow-git check did not run unconditionally"

FAKE_WORKFLOW_GIT_EXIT=9
if run_hook true; then
    fail "workflow-git (PK5) failure was swallowed"
fi
assert_last_contains "$repo/.local/quality-check.log" "FAIL workflow-git"
unset FAKE_WORKFLOW_GIT_EXIT

run_hook true
assert_contains "$tmp/calls.log" "npm run generate:routes"
assert_contains "$tmp/calls.log" "npm run typecheck"
assert_contains "$tmp/calls.log" "npm run lint"
assert_before "$tmp/calls.log" "npm run generate:routes" "npm run typecheck"
assert_before "$tmp/calls.log" "npm run generate:routes" "npm run lint"
if grep -Fq "npm test" "$tmp/calls.log"; then
    fail "pre-push must not run the frontend full suite"
fi

for failed_command in "run generate:routes" "run typecheck" "run lint"; do
    FAKE_NPM_FAIL_ON="$failed_command"
    if run_hook true; then
        fail "frontend command failure was swallowed: npm $failed_command"
    fi
    assert_last_contains "$repo/.local/quality-check.log" "FAIL frontend"
    case "$failed_command" in
        "run generate:routes")
            assert_not_contains "$tmp/calls.log" "npm run typecheck"
            assert_not_contains "$tmp/calls.log" "npm run lint"
            ;;
        "run typecheck")
            assert_not_contains "$tmp/calls.log" "npm run lint"
            ;;
    esac
done
unset FAKE_NPM_FAIL_ON

FAKE_GH_DRAFT=false
if run_hook false; then
    fail "Ready PR push was not blocked"
fi

if run_hook true "" ready-target ready-target; then
    fail "Ready target ref was not blocked when current branch was Draft"
fi

FAKE_GH_EXIT=4
if run_hook true; then
    fail "gh lookup failure did not block the push"
fi
unset FAKE_GH_EXIT
assert_last_contains "$repo/.local/quality-check.log" "FAIL ready-state-lookup"

bin_without_gh="$tmp/bin-without-gh"
mkdir -p "$bin_without_gh"
for command_name in git date mkdir; do
    ln -s "$(command -v "$command_name")" "$bin_without_gh/$command_name"
done
if run_hook true "" feature "" "$bin_without_gh"; then
    fail "missing gh did not block the push"
fi
assert_last_contains "$repo/.local/quality-check.log" "FAIL ready-state-lookup"

run_hook false owner-approved
assert_contains "$repo/.local/quality-check.log" "BYPASS owner-approved"
assert_contains "$repo/.local/quality-check.log" "$head_sha BYPASS owner-approved"

if run_hook false "free form"; then
    fail "free-form bypass reason was accepted"
fi
if grep -Fq "free form" "$repo/.local/quality-check.log"; then
    fail "free-form bypass text leaked into evidence"
fi

# SPEC-WF-HARNESS5-D6: a merged PR's branch is blocked only when no open PR exists.
quality_log="$repo/.local/quality-check.log"
FAKE_MERGED_HEAD=feature
if run_hook "" 2> "$tmp/stderr.log"; then
    fail "push to a merged PR's branch was not blocked"
fi
assert_last_contains "$quality_log" "FAIL merged-pr"
assert_contains "$tmp/stderr.log" "already merged"
assert_contains "$tmp/stderr.log" "new branch"
run_hook true || fail "an open Draft PR was blocked by an older merged PR"
assert_not_contains "$tmp/calls.log" "--state merged"
unset FAKE_MERGED_HEAD
run_hook "" || fail "a branch without any PR was blocked"
assert_last_contains "$quality_log" "PASS "
assert_contains "$tmp/calls.log" "--state merged"
FAKE_MERGED_EXIT=4
if run_hook ""; then
    fail "merged PR lookup failure did not block the push"
fi
assert_last_contains "$quality_log" "FAIL ready-state-lookup"
unset FAKE_MERGED_EXIT

# SPEC-WF-HARNESS5-D7: unstaged edits in pushed files warn without blocking.
warning="WARN: unstaged changes in pushed files"
printf 'export const edited = true;\n' > "$repo/src/example.ts"
run_hook true 2> "$tmp/stderr.log" || fail "unstaged pushed file blocked the push"
assert_contains "$tmp/stderr.log" "$warning"
assert_contains "$tmp/stderr.log" "src/example.ts"
missing_remote="1234567890abcdef1234567890abcdef12345678"
run_hook true "" feature "" "$bin:$PATH" "$missing_remote" 2> "$tmp/stderr.log" ||
    fail "an unknown remote_oid made the hook fail"
assert_not_contains "$tmp/stderr.log" "$warning"
assert_last_contains "$quality_log" "PASS "
git -C "$repo" restore src/example.ts
printf 'edited\n' >> "$repo/README.md"
run_hook true 2> "$tmp/stderr.log"
assert_not_contains "$tmp/stderr.log" "$warning"
git -C "$repo" restore README.md
run_hook true 2> "$tmp/stderr.log"
assert_not_contains "$tmp/stderr.log" "$warning"

printf '#!/bin/bash\nexit 7\n' > "$repo/scripts/ci/classify-changes.sh"
if run_hook true; then
    fail "classifier failure was swallowed"
fi
assert_contains "$repo/.local/quality-check.log" "FAIL classifier"
cp "$SOURCE_ROOT/scripts/ci/classify-changes.sh" "$repo/scripts/ci/classify-changes.sh"
chmod +x "$repo/scripts/ci/classify-changes.sh"

git -C "$repo" switch -q main
git -C "$repo" switch -qc rust-only
printf 'pub fn example() {}\n' > "$repo/src-tauri/src/example.rs"
git -C "$repo" add src-tauri/src/example.rs
git -C "$repo" commit -qm rust
head_sha="$(git -C "$repo" rev-parse HEAD)"
for failed_command in "fmt --check" "clippy --all-targets --all-features -- -D warnings"; do
    FAKE_CARGO_FAIL_ON="$failed_command"
    if run_hook true "" rust-only; then
        fail "Rust command failure was swallowed: cargo $failed_command"
    fi
    assert_last_contains "$repo/.local/quality-check.log" "FAIL rust"
    case "$failed_command" in
        "fmt --check")
            assert_not_contains "$tmp/calls.log" "cargo clippy"
            assert_not_contains "$tmp/calls.log" "cargo test"
            ;;
        "clippy --all-targets --all-features -- -D warnings")
            assert_not_contains "$tmp/calls.log" "cargo test"
            ;;
    esac
done
unset FAKE_CARGO_FAIL_ON
# D-100 D2: the Rust fast gate is fmt + clippy; hosted rust_test owns cargo test.
run_hook true "" rust-only
assert_contains "$tmp/calls.log" "cargo clippy"
assert_not_contains "$tmp/calls.log" "cargo test"

# SPEC-MERGE-EVIDENCE / WF-TRACE-01..04: SPEC-tagged technical tests are valid.
# The real L0 script must use the canonical traceability command, not a name-only regex.
cat > "$repo/src-tauri/src/spec_contract.rs" <<'RUST'
#[test]
fn test_startup_spec_sfv_message_is_not_empty() {
    // SPEC-SFV-D1: synthetic startup message contract, not a business REQ.
    assert!(!"起動処理に失敗しました".is_empty());
}
RUST
git -C "$repo" add src-tauri/src/spec_contract.rs
git -C "$repo" commit -qm spec-contract-test
head_sha="$(git -C "$repo" rev-parse HEAD)"

for route in rust-and-traceability rust-without-traceability; do
    if [[ "$route" == rust-without-traceability ]]; then
        # Independent producer flags: Rust must still require the canonical check.
        sed -i 's/traceability=true/traceability=false/g' "$repo/scripts/ci/classify-changes.sh"
    fi
    run_hook true "" rust-only
    [[ "$(grep -Fc 'cargo run --bin generate_traceability -- --check' "$tmp/calls.log")" == 1 ]] ||
        fail "$route did not run canonical traceability exactly once"
    assert_last_contains "$repo/.local/quality-check.log" "PASS workflow-git+rust+traceability"
    FAKE_CARGO_FAIL_ON="run --bin generate_traceability -- --check"
    if run_hook true "" rust-only; then
        fail "$route swallowed canonical traceability failure"
    fi
    assert_contains "$tmp/calls.log" "cargo run --bin generate_traceability -- --check"
    assert_last_contains "$repo/.local/quality-check.log" "FAIL traceability"
    unset FAKE_CARGO_FAIL_ON
done
cp "$SOURCE_ROOT/scripts/ci/classify-changes.sh" "$repo/scripts/ci/classify-changes.sh"

git -C "$repo" switch -q main
git -C "$repo" switch -qc traceability-only
mkdir -p "$repo/docs/spec" "$repo/src-tauri"
printf '# Synthetic requirements fixture\n' > "$repo/docs/spec/requirements.md"
git -C "$repo" add docs/spec/requirements.md
git -C "$repo" commit -qm traceability-source
head_sha="$(git -C "$repo" rev-parse HEAD)"
run_hook true "" traceability-only
doc_flags="--locked -p inventory-system-dev-tools --no-default-features"
doc_run="run $doc_flags --bin generate_traceability -- --check"
doc_test="test $doc_flags --test doc_design --test doc_import"
assert_not_contains "$tmp/calls.log" "cargo fmt"
for command in "$doc_run" "$doc_test"; do
    [[ "$(grep -Fxc "cargo $command" "$tmp/calls.log")" == 1 ]] || fail "missing or duplicate $command"
done
for FAKE_CARGO_FAIL_ON in "$doc_run" "$doc_test"; do
    if run_hook true "" traceability-only; then
        fail "document gate swallowed $FAKE_CARGO_FAIL_ON failure"
    fi
    assert_last_contains "$repo/.local/quality-check.log" "FAIL traceability"
done
unset FAKE_CARGO_FAIL_ON

run_hook true "" traceability-only "" "" "$base_sha" "$(git -C "$repo" rev-parse feature)"
assert_contains "$tmp/calls.log" "cargo run --bin generate_traceability -- --check"
assert_not_contains "$tmp/calls.log" "doc_design"

# D-190: a shared hook also serves worktrees with the previous nine-key CLI.
cat > "$repo/scripts/ci/classify-changes.sh" <<'OLD'
#!/bin/bash
[[ $# == 4 && "$1" == --base && "$3" == --head ]] || exit 2
printf '%s\n' rust=false rust_drift=true frontend=false docs=true env=false generated=false traceability=true workflow=false unknown=false
OLD
run_hook true "" traceability-only
assert_contains "$tmp/calls.log" "cargo run --bin generate_traceability -- --check"
assert_not_contains "$tmp/calls.log" "doc_design"
cp "$SOURCE_ROOT/scripts/ci/classify-changes.sh" "$repo/scripts/ci/classify-changes.sh"

git -C "$repo" switch -q main
git -C "$repo" switch -qc docs-only
mkdir -p "$repo/docs"
printf 'docs\n' > "$repo/docs/example.md"
git -C "$repo" add docs/example.md
git -C "$repo" commit -qm docs
head_sha="$(git -C "$repo" rev-parse HEAD)"
: > "$tmp/calls.log"
run_hook true "" docs-only
if grep -Fq "npm " "$tmp/calls.log"; then
    fail "docs-only push ran frontend checks"
fi

# D-186 (S5): a review report on the remote head H stops a push until a record holds an audit of H (AC9).
owner=higekiri-w
H="$base_sha"
other="$(git -C "$repo" rev-parse main~0)"
[[ "$other" == "$H" ]] && other="$head_sha"
comment() { # id body [login]
    jq -n --argjson id "$1" --arg body "$2" --arg login "${3:-$owner}" \
        '{id: $id, user: {login: $login}, html_url: ("https://github.com/x/pull/7#issuecomment-" + ($id | tostring)), body: $body, updated_at: "now"}'
}
audit() { printf '{"model":"m","run_ref":"%s","evidence":["https://example.invalid/%s"]}' "$1" "$1"; }
record() { # broad_head audits closure
    jq -n --arg head "$1" --argjson audits "$2" --argjson closure "$3" --arg base "$H" '
        {version: 1, repo: "higekiri-w/inventory-system-desktop", pr: 7, head: $head, base: $base,
         review: {outcome: "pending", broad: {head: $head, base: $base, plan_commit: null, amendments: [], audits: $audits},
                  closure: $closure},
         manual: {outcome: "not-required", evidence: []}, r4: {outcome: "not-required", evidence: []}} as $record
        | {id: 99, user: {login: "higekiri-w"}, html_url: "https://github.com/x/pull/7#issuecomment-99", updated_at: "now",
           body: ("<!-- inventory-workflow-v1 -->\n```json\n" + ($record | tojson) + "\n```")}'
}
page() { jq -s '[.]' > "$api/comments.json"; }
stops() { # name
    if run_hook true 2> "$tmp/stderr.log"; then
        fail "S5: $1 did not stop the push"
    fi
    assert_last_contains "$quality_log" "FAIL review-record"
}
passes() { # name
    run_hook true 2> "$tmp/stderr.log" || fail "S5: $1 stopped the push: $(cat "$tmp/stderr.log")"
    assert_last_contains "$quality_log" "PASS "
}
report="$(comment 1 "見た。
REVIEWED_HEAD=$H")"

printf '%s\n' "$report" | page
stops "R2 report without a record"
for text in "H=$H" "issuecomment-1" "git clone https://github.com/higekiri-w/inventory-system-desktop.git" \
    "git checkout --detach $H" "capture・record" "docs/agent-guidance/merge-evidence.md の record の段"; do
    assert_contains "$tmp/stderr.log" "$text"
done
# Recovery: once H is recorded (as capture and record would write it), the same push passes.
{ printf '%s\n' "$report"; record "$H" "[$(audit r1)]" null; } | page
passes "broad at H with an audit"
{ printf '%s\n' "$report"; record "$other" "[$(audit r1)]" "{\"head\":\"$H\",\"base\":\"$H\",\"audit\":$(audit r2)}"; } | page
passes "audited closure at H"
for name in broad-empty sync-closure other-head two-records broken-json; do
    case "$name" in
        broad-empty) rec="$(record "$H" "[]" null)" ;;
        sync-closure) rec="$(record "$other" "[$(audit r1)]" "{\"head\":\"$H\",\"base\":\"$H\",\"sync_from\":\"$other\"}")" ;;
        other-head) rec="$(record "$other" "[$(audit r1)]" null)" ;;
        two-records) rec="$(record "$H" "[$(audit r1)]" null)"$'\n'"$(record "$H" "[$(audit r1)]" null | jq '.id = 98')" ;;
        broken-json) rec="$(record "$H" "[$(audit r1)]" null | jq '.body = "<!-- inventory-workflow-v1 -->\n```json\n{\n```"')" ;;
    esac
    { printf '%s\n' "$report"; printf '%s\n' "$rec"; } | page
    stops "record $name"
done
# Report forms: trailing spaces (PR #336 issuecomment-7485706228), two reports in one comment, a second page.
comment 2 "  REVIEWED_HEAD=$H   " | page
stops "a report line with spaces around it"
comment 3 "REVIEWED_HEAD=$other
REVIEWED_HEAD=$H" | page
stops "two reports in one comment"
jq -n --argjson first "$(comment 4 'no report')" --argjson second "$report" '[[$first], [$second]]' > "$api/comments.json"
stops "a report on the second page"
assert_contains "$tmp/stderr.log" "record に H の監査が無い"
# Not reports or not lanes with review: another author, no report, R0/R1, a packet still pending, a new branch.
comment 5 "REVIEWED_HEAD=$H" someone-else | page
passes "a report by someone else"
comment 6 "REVIEWED_HEAD=$other" | page
passes "a report on another head"
printf '%s\n' "$report" | page
for body in "Risk: R0（目視: 不要）" "Risk: R1（目視: 要）"; do
    FAKE_PR_BODY="$body"
    passes "$body"
done
unset FAKE_PR_BODY
packet=docs/plans/2026-12-08-x.md
printf '[[{"filename":"%s","status":"added"},{"filename":"docs/example.md","status":"modified"}]]' "$packet" > "$api/files.json"
printf '## Workflow State\n- Risk: R3\n- Plan Commit: pending\n- Amendments: none\n\n## Risk\nRisk: R3\n' > "$api/contents/$packet"
FAKE_PR_BODY="本文に Risk の行なし"
passes "a packet whose Plan Commit is pending"
printf '## Workflow State\n- Risk: R3\n- Plan Commit: %s\n- Amendments: none\n\n## Risk\nRisk: R3\n' "$H" > "$api/contents/$packet"
stops "a packet whose Plan Commit is a SHA"
FAKE_API_FAIL=/contents/
stops "a packet fetch failure"
unset FAKE_API_FAIL
# Final round 1: two active packets stop as Gate.requirements stops them, even when both are still pending.
printf '## Workflow State\n- Risk: R3\n- Plan Commit: pending\n- Amendments: none\n\n## Risk\nRisk: R3\n' > "$api/contents/$packet"
cp "$api/contents/$packet" "$api/contents/docs/plans/2026-12-08-y.md"
printf '[[{"filename":"%s","status":"added"},{"filename":"docs/plans/2026-12-08-y.md","status":"added"}]]' "$packet" > "$api/files.json"
stops "two active packets"
assert_contains "$tmp/stderr.log" "active な packet が 2 つ以上"
unset FAKE_PR_BODY
printf '[[{"filename":"docs/example.md","status":"modified"}]]' > "$api/files.json"
run_hook true "" feature "" "$bin:$PATH" 0000000000000000000000000000000000000000 2> "$tmp/stderr.log" || fail "S5: a new branch was stopped"
# Fail closed: the PR head moved, the comments or the H object cannot be read.
FAKE_PR_HEAD="$other"
stops "a PR head that is not H"
assert_contains "$tmp/stderr.log" "git fetch"
unset FAKE_PR_HEAD
FAKE_API_FAIL=/comments
stops "a comment fetch failure"
unset FAKE_API_FAIL
# A missing H object stops even when the record holds an audit of H (Final round 1).
{ comment 7 "REVIEWED_HEAD=$missing_remote"; record "$missing_remote" "[$(audit r1)]" null; } | page
if run_hook true "" feature "" "$bin:$PATH" "$missing_remote" 2> "$tmp/stderr.log"; then
    fail "S5: a missing H object did not stop the push"
fi
assert_last_contains "$quality_log" "FAIL review-record"
assert_contains "$tmp/stderr.log" "手元に無い"
# Final round 1: a PR whose base is not main (a stacked lane) passes without a report and stops with one.
FAKE_PR_BASE=agent/lead-lane
printf '[[]]' > "$api/comments.json"
passes "a PR on another base without a report"
printf '%s\n' "$report" | page
stops "a PR on another base with a report"
assert_contains "$tmp/stderr.log" "PR repo/base mismatch"
unset FAKE_PR_BASE
# The emergency bypass still passes and is recorded.
printf '%s\n' "$report" | page
run_hook true owner-approved || fail "S5: the bypass did not pass"
assert_last_contains "$quality_log" "BYPASS owner-approved"
printf '[[]]' > "$api/comments.json"

grep -Fq 'classify-changes.sh' "$SOURCE_ROOT/scripts/pre-push.sh" || fail "pre-push does not call the shared classifier"

echo "PASS: pre-push"
