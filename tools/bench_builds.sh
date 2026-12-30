#!/usr/bin/env bash
# Build-speed measurements. Run from the repo root: tools/bench_builds.sh
set -euo pipefail

t() { local s=$(date +%s.%N); "$@" >/dev/null 2>&1; local e=$(date +%s.%N); awk -v s="$s" -v e="$e" 'BEGIN { printf "%.2f", e - s }'; }

echo "toolchain: $(rustc --version)"
cargo clean >/dev/null 2>&1
echo "cold build (clean target):      $(t cargo build --workspace) s"
touch crates/fabr_core/src/lib.rs; sleep 1
echo "incremental touch fabr_core:    $(t cargo build --workspace) s"
touch crates/fabr_core/src/lib.rs; sleep 1
echo "check (no codegen):             $(t cargo check --workspace) s"
echo "test (warm):                    $(t cargo test --workspace) s"
