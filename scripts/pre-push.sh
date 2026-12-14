#!/usr/bin/env bash
# L0 pre-push gate. Merge evidence uses pr-gate (MG-D7).

set -euo pipefail

REPO_ROOT="$(git rev-parse --show-toplevel)"
LOG_DIR="$REPO_ROOT/.local"
LOG_FILE="$LOG_DIR/quality-check.log"
CLASSIFIER="$REPO_ROOT/scripts/ci/classify-changes.sh"
COMMIT_HASH="$(git rev-parse HEAD)"
TIMESTAMP="$(date '+%Y-%m-%dT%H:%M:%S%z')"
REMOTE="${1:-origin}"
REMOTE_URL="${2:-}"

mkdir -p "$LOG_DIR"

append_check() {
    local name="$1"
    CHECKS_RUN="${CHECKS_RUN:+$CHECKS_RUN+}$name"
}

record_outcome() {
    local outcome="$1"
    local detail="$2"
    local recorded=false
    local index

    for index in "${!PUSH_LOCAL_OIDS[@]}"; do
        if [[ "${PUSH_LOCAL_OIDS[$index]}" == "$zero_sha" ]]; then
            continue
        fi
        printf '%s %s %s %s %s\n' \
            "$TIMESTAMP" "${PUSH_LOCAL_OIDS[$index]}" "$outcome" "$detail" "${PUSH_REMOTE_REFS[$index]}" >> "$LOG_FILE"
        recorded=true
    done

    if [[ "$recorded" == "false" ]]; then
        printf '%s %s %s %s no-push-ref\n' "$TIMESTAMP" "$COMMIT_HASH" "$outcome" "$detail" >> "$LOG_FILE"
    fi
}

fail_gate() {
    local name="$1"
    record_outcome FAIL "$name"
    exit 1
}

classification_value() {
    local key="$1"
    printf '%s\n' "$CLASSIFICATION" | awk -F= -v key="$key" '$1 == key { print $2 }'
}

zero_sha="0000000000000000000000000000000000000000"
declare -a PUSH_LOCAL_REFS=()
declare -a PUSH_LOCAL_OIDS=()
declare -a PUSH_REMOTE_REFS=()
declare -a PUSH_REMOTE_OIDS=()

while read -r local_ref local_oid remote_ref remote_oid; do
    [[ -z "${local_ref:-}" ]] && continue
    PUSH_LOCAL_REFS+=("$local_ref")
    PUSH_LOCAL_OIDS+=("$local_oid")
    PUSH_REMOTE_REFS+=("$remote_ref")
    PUSH_REMOTE_OIDS+=("$remote_oid")
done

bypass_reason="${INVENTORY_PRE_PUSH_BYPASS_REASON:-}"
if [[ -n "$bypass_reason" ]]; then
    case "$bypass_reason" in
        owner-approved|tooling-unavailable|incident-response)
            record_outcome BYPASS "$bypass_reason"
            echo "[pre-push] Emergency bypass recorded: $bypass_reason"
            exit 0
            ;;
        *)
            echo "[pre-push] Invalid bypass token." >&2
            echo "Allowed: owner-approved, tooling-unavailable, incident-response" >&2
            exit 2
            ;;
    esac
fi

if [[ -z "$REMOTE_URL" ]]; then
    REMOTE_URL="$(git remote get-url "$REMOTE" 2>/dev/null || true)"
fi

if [[ "$REMOTE_URL" == *github.com* ]]; then
    if ! command -v gh >/dev/null 2>&1; then
        echo "[pre-push] gh is required to verify Draft state for a GitHub push." >&2
        fail_gate ready-state-lookup
    fi

    for index in "${!PUSH_LOCAL_OIDS[@]}"; do
        [[ "${PUSH_LOCAL_OIDS[$index]}" == "$zero_sha" ]] && continue
        [[ "${PUSH_REMOTE_REFS[$index]}" == refs/heads/* ]] || continue
        branch="${PUSH_REMOTE_REFS[$index]#refs/heads/}"

        if ! pr_state="$(gh pr list --head "$branch" --state open --json isDraft,number --jq 'if length == 0 then empty else "\(.[0].isDraft) \(.[0].number)" end')"; then
            echo "[pre-push] GitHub PR state lookup failed for $branch; blocking safely." >&2
            fail_gate ready-state-lookup
        fi
        pr_draft="${pr_state%% *}"
        pr_number="${pr_state#* }"

        case "$pr_draft" in
            false)
                echo "[pre-push] PR for $branch is Ready. Return it to Draft before pushing a new HEAD." >&2
                fail_gate ready-state
                ;;
            true|"")
                ;;
            *)
                echo "[pre-push] Unexpected PR state for $branch; blocking safely." >&2
                fail_gate ready-state-lookup
                ;;
        esac

        # D-186 (S5): a review report on the remote head is recorded before a push moves the head past it.
        remote_oid="${PUSH_REMOTE_OIDS[$index]}"
        if [[ "$pr_draft" == true && "$remote_oid" != "$zero_sha" ]]; then
            if ! python3 "$REPO_ROOT/scripts/pr-gate.py" prepush --pr "$pr_number" --remote-head "$remote_oid" > /dev/null; then
                echo "[pre-push] Review record check failed for $branch (PR #$pr_number); see the message above." >&2
                fail_gate review-record
            fi
        fi

        # SPEC-WF-HARNESS5-D6: an open PR wins; only a branch with no open PR is checked for a merged one.
        if [[ -z "$pr_draft" ]]; then
            if ! merged_pr="$(gh pr list --head "$branch" --state merged --json number --jq 'if length == 0 then empty else .[0].number end')"; then
                echo "[pre-push] GitHub PR state lookup failed for $branch; blocking safely." >&2
                fail_gate ready-state-lookup
            fi
            if [[ -n "$merged_pr" ]]; then
                echo "[pre-push] PR #$merged_pr for $branch is already merged; create a new branch from main with a new name (a reused name stays blocked)." >&2
                fail_gate merged-pr
            fi
        fi
    done
fi

# Push range start shared by the unstaged warning and the classification.
push_range_base() {
    local local_oid="$1"
    local remote_oid="$2"
    local base=""
    if [[ "$remote_oid" != "$zero_sha" ]]; then
        printf '%s' "$remote_oid"
        return
    fi
    if git rev-parse --verify 'origin/main^{commit}' >/dev/null 2>&1; then
        base="$(git merge-base origin/main "$local_oid" 2>/dev/null || true)"
    fi
    if [[ -z "$base" ]] && git rev-parse --verify 'main^{commit}' >/dev/null 2>&1; then
        base="$(git merge-base main "$local_oid" 2>/dev/null || true)"
    fi
    printf '%s' "$base"
}

# SPEC-WF-HARNESS5-D7: warn, never block, when a pushed file of the HEAD ref still has unstaged edits.
for index in "${!PUSH_LOCAL_OIDS[@]}"; do
    local_oid="${PUSH_LOCAL_OIDS[$index]}"
    [[ "$local_oid" == "$COMMIT_HASH" ]] || continue
    base="$(push_range_base "$local_oid" "${PUSH_REMOTE_OIDS[$index]}")"
    [[ -n "$base" ]] || continue
    pushed="$(git diff --name-only "$base" "$local_oid" 2>/dev/null)" || true
    unstaged="$(git diff --name-only)"
    [[ -n "$pushed" && -n "$unstaged" ]] || continue
    both="$(grep -Fx -f <(printf '%s\n' "$pushed") <<< "$unstaged" || true)"
    if [[ -n "$both" ]]; then
        echo "[pre-push] WARN: unstaged changes in pushed files: ${both//$'\n'/ }" >&2
    fi
done

declare -A CLASSIFIED=(
    [rust]=false
    [rust_drift]=false
    [frontend]=false
    [docs]=false
    [env]=false
    [generated]=false
    [traceability]=false
    [doc_trace]=false
    [workflow]=false
    [unknown]=false
)

merge_classification() {
    local result="$1"
    local key
    for key in "${!CLASSIFIED[@]}"; do
        if [[ "$(printf '%s\n' "$result" | awk -F= -v key="$key" '$1 == key { print $2 }')" == "true" ]]; then
            CLASSIFIED[$key]=true
        fi
    done
}

classify_and_merge() {
    local result
    if ! result="$("$CLASSIFIER" "$@")"; then
        echo "[pre-push] Changed-file classification failed; blocking safely." >&2
        fail_gate classifier
    fi
    merge_classification "$result"
}

if [[ "${#PUSH_LOCAL_OIDS[@]}" -eq 0 ]]; then
    classify_and_merge --all
fi

for index in "${!PUSH_LOCAL_OIDS[@]}"; do
    local_oid="${PUSH_LOCAL_OIDS[$index]}"
    remote_oid="${PUSH_REMOTE_OIDS[$index]}"
    [[ "$local_oid" == "$zero_sha" ]] && continue

    base="$(push_range_base "$local_oid" "$remote_oid")"
    if [[ -z "$base" ]]; then
        classify_and_merge --all
    else
        if [[ "${#PUSH_LOCAL_OIDS[@]}" == 1 ]]; then
            classify_and_merge --with-doc-trace --base "$base" --head "$local_oid"
        else
            classify_and_merge --base "$base" --head "$local_oid"
        fi
    fi
done

CLASSIFICATION=""
for key in rust rust_drift frontend docs env generated traceability workflow unknown doc_trace; do
    CLASSIFICATION+="${key}=${CLASSIFIED[$key]}"$'\n'
done

CHECKS_RUN=""

# PK5 (Plan Commit ancestry) は変更ファイルの classification に関係なく毎回実行する
# pre-merge gate（push 増分の変更ファイルではなくブランチ全体の git 履歴状態そのものに
# 対する検査のため）。hosted docsもfull historyで同じPK5を実行する。
echo "[pre-push] Workflow git checks (PK5)"
append_check workflow-git
bash "$REPO_ROOT/scripts/check-workflow-git.sh" || fail_gate workflow-git

if [[ "$(classification_value rust)" == "true" ]]; then
    echo "[pre-push] Rust fast gate"
    append_check rust
    (
        cd "$REPO_ROOT/src-tauri" || exit "$?"
        echo "  cargo fmt --check"
        cargo fmt --check || exit "$?"
        echo "  cargo clippy --all-targets --all-features -- -D warnings"
        cargo clippy --all-targets --all-features -- -D warnings || exit "$?"
    ) || fail_gate rust
fi

if [[ "$(classification_value docs)" == "true" ]]; then
    echo "[pre-push] Design doc consistency"
    append_check docs
    bash "$REPO_ROOT/scripts/doc-consistency-check.sh" || fail_gate doc-consistency
fi

if [[ "$(classification_value env)" == "true" ]]; then
    echo "[pre-push] Env safety"
    append_check env-safety
    bash "$REPO_ROOT/scripts/check-env-safety.sh" || fail_gate env-safety
fi

if [[ "$(classification_value rust)" == "true" || "$(classification_value traceability)" == "true" ]]; then
    echo "[pre-push] Traceability"
    append_check traceability
    (
        cd "$REPO_ROOT/src-tauri" || exit "$?"
        if [[ "$(classification_value doc_trace)" == true ]]; then
            bash "$REPO_ROOT/scripts/ci/check-doc-trace.sh" || exit "$?"
        else
            cargo run --bin generate_traceability -- --check || exit "$?"
        fi
    ) || fail_gate traceability
fi

if [[ "$(classification_value frontend)" == "true" ]]; then
    echo "[pre-push] Frontend fast gate"
    append_check frontend
    (
        cd "$REPO_ROOT" || exit "$?"
        echo "  npm run generate:routes"
        npm run generate:routes || exit "$?"
        echo "  npm run typecheck"
        npm run typecheck || exit "$?"
        echo "  npm run lint"
        npm run lint || exit "$?"
    ) || fail_gate frontend
fi

if [[ -n "$CHECKS_RUN" ]]; then
    record_outcome PASS "$CHECKS_RUN"
    echo "[pre-push] All selected checks passed"
else
    record_outcome SKIP no-target-changes
    echo "[pre-push] No target changes"
fi
