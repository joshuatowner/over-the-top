#!/usr/bin/env bash
# T24 gate: keep every non-test Rust source file at or under 500 lines so
# modules stay reviewable. Files under `tests/` (integration-test harnesses)
# are exempt; inline `#[cfg(test)]` modules inside src/ count toward the
# limit — split them into a sibling `tests.rs` submodule when they push a
# source file over (see `layout/` and `app/`).
set -euo pipefail
cd "$(dirname "$0")/.."

LIMIT=500
status=0
while IFS= read -r file; do
  lines=$(wc -l < "$file")
  if [ "$lines" -gt "$LIMIT" ]; then
    echo "FAIL: $file has $lines lines (limit $LIMIT)"
    status=1
  fi
done < <(find crates -name '*.rs' -not -path '*/tests/*' | sort)

if [ "$status" -eq 0 ]; then
  echo "OK: all non-test .rs files are <= $LIMIT lines"
fi
exit "$status"
