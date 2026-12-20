#!/usr/bin/env bash
set -euo pipefail
export PATH="$HOME/.local/bin:$PATH"

# Runs the Over-the-Top feasibility study using `local-subagent loop`
# (fresh context per iteration, Markdown task checklist, stall breaker, and optional steering).
#
# Usage:
#   ./run_loop.sh                      # Run full feasibility study (up to 25 iters)
#   MAX_ITERS=1 ./run_loop.sh          # Smoke-test a single iteration
#   CHECKPOINT=1 ./run_loop.sh         # Enable --checkpoint git auto-commits per progressing iter
#   VERBOSE=1 ./run_loop.sh            # Mirror live progress ticks to stderr

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

MAX_ITERS="${MAX_ITERS:-25}"
MAX_STALLS="${MAX_STALLS:-4}"
MAX_ERRORS="${MAX_ERRORS:-4}"
MAX_MODEL_CALLS="${MAX_MODEL_CALLS:-150}"
MAX_TOOL_CALLS="${MAX_TOOL_CALLS:-100}"
TIMEOUT="${TIMEOUT:-0}"
TOTAL_TIMEOUT="${TOTAL_TIMEOUT:-0}"
SLEEP="${SLEEP:-3}"
# Default MCPs come from --preset coder (searxng, crawl4ai, parallel).
# Set MCP_SERVERS to override (e.g. MCP_SERVERS=searxng,crawl4ai).
MCP_SERVERS="${MCP_SERVERS:-}"

EXTRA_ARGS=()
if [[ "${CHECKPOINT:-0}" == "1" ]]; then
  EXTRA_ARGS+=(--checkpoint)
fi
if [[ "${VERBOSE:-0}" == "1" ]]; then
  EXTRA_ARGS+=(--verbose)
fi

if [[ -n "$MCP_SERVERS" ]]; then
  EXTRA_ARGS+=(--mcp "$MCP_SERVERS")
fi

exec local-subagent loop \
  --tasks "$SCRIPT_DIR/TASKS.md" \
  --prompt-file "$SCRIPT_DIR/PROMPT.md" \
  --steer-file "$SCRIPT_DIR/STEER.md" \
  --promise "ALL_TASKS_COMPLETE" \
  --preset coder \
  --role "Feasibility Researcher" \
  --cwd "$REPO_ROOT" \
  --max-iters "$MAX_ITERS" \
  --max-stalls "$MAX_STALLS" \
  --max-errors "$MAX_ERRORS" \
  --max-model-calls "$MAX_MODEL_CALLS" \
  --max-tool-calls "$MAX_TOOL_CALLS" \
  --timeout "$TIMEOUT" \
  --total-timeout "$TOTAL_TIMEOUT" \
  --sleep "$SLEEP" \
  "${EXTRA_ARGS[@]}"
