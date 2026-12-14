#!/usr/bin/env bash
# D-190: 同じソースを本体のビルドなしで検査する。
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../../src-tauri"
tools=(--locked -p inventory-system-dev-tools --no-default-features)
cargo run "${tools[@]}" --bin generate_traceability -- --check
cargo test "${tools[@]}" --test doc_design --test doc_import
