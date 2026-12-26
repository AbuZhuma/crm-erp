#!/usr/bin/env bash
# Every check before a commit, in the order CI runs them (docs/041). One line per step;
# a failed step prints the tail of its log and stops. Temporary files go to ~/.cache,
# because /tmp is shared with other programs and fills up.
set -uo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT=${CRM_CHECK_DIR:-$HOME/.cache/crm-check}
rm -rf "$OUT"
mkdir -p "$OUT/tmp"
export TMPDIR="$OUT/tmp"
cd "$ROOT"

step() {
  local name=$1
  shift
  local log="$OUT/$name.log"
  local start=$SECONDS
  if "$@" >"$log" 2>&1; then
    printf 'ok    %-8s %3ss\n' "$name" $((SECONDS - start))
  else
    printf 'FAIL  %-8s %3ss  (full log: %s)\n' "$name" $((SECONDS - start)) "$log"
    tail -n 40 "$log"
    exit 1
  fi
}

stripped() {
  cargo run -q -p asset-strip -- web "$OUT/web-min" && node --test "$OUT"/web-min/tests/*.test.mjs
}

step fmt cargo fmt --all
step clippy cargo clippy --all-targets -- -D warnings
step test cargo test
step node node --test web/tests/*.test.mjs
step strip stripped

# A summary of the test counts, then nothing is left behind.
grep -hE '^test result:' "$OUT/test.log" | awk '{p+=$4; f+=$6; i+=$8} END {printf "rust: %d passed, %d failed, %d ignored\n", p, f, i}'
grep -hE '^ℹ (pass|fail) ' "$OUT/node.log" | tr '\n' ' ' | sed 's/ℹ //g; s/ $/\n/'
rm -rf "$OUT"
