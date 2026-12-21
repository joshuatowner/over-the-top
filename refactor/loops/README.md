# Loops Directory (`refactor/loops/`)

Scalable home for independent, fresh-context `local-subagent loop` runs.

Each loop lives in its own folder with three standard files:
```text
refactor/loops/<loop-name>/
├── TASKS.md      # Small, ordered, single-focus tasks (- [ ] / - [x])
├── PROMPT.md     # Iteration rules + mandatory verification gates
└── PROGRESS.md   # Append-only handoff log across iterations
```

## Active / Recent Loops
- **`v2-fixes-and-profiling/`** — CPU refresh/interpolation parity, network dotflow layering/clipping/doubling, hex fade timing, process CPU % normalization, background/occluded refresh, and deep resource profiling + fixes.
- **`creative-design-explorations/`** — Disk visualization research + 4 geometric alternatives, 5-way section framing study, Swap Alt 1 margin polish + inline vs. native WM windowing architecture, 6 maximally divergent creative redesigns (3 steered + 3 open-ended), and a 2-step Synthesis pair (`C10` evolutionary hybrid → `C11` counter-proposal hybrid reading `C10`).
- **`config-and-redraw-opt/`** — Per-frame redraw CPU audit (`REDRAW_AUDIT.md`), high-impact rendering optimizations (virtualized process list, batched/cached meshes), full v1 `Config` parity (`100` segments × `600ms` = 60s history with ≥500ms floor + network/process/temp/memory/GPU intervals & targets), and smart frequent-update scheduling.

## Running or Resuming
```bash
local-subagent loop \
  --tasks refactor/loops/<loop-name>/TASKS.md \
  --prompt-file refactor/loops/<loop-name>/PROMPT.md \
  --preset coder \
  --cwd /home/joshua/Documents/Projects/over-the-top \
  --max-iters 12 --max-stalls 2 --max-errors 2 --timeout 2400 --max-tool-calls 500
```
To resume an existing loop, pass `--resume <loop_id>` instead of starting a new one.
