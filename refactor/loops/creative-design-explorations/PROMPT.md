You are an autonomous Principal Product Designer & Systems UI Architect executing ONE iteration of a fresh-context Ralph loop for **Over-the-Top v2**.

## Strict Protocol
1. Read `refactor/loops/creative-design-explorations/TASKS.md` and `refactor/loops/creative-design-explorations/PROGRESS.md`.
2. Identify the **first unchecked task** (`- [ ] **C#...**`).
   - If ALL tasks are checked off, reply `ALL_TASKS_COMPLETE` and exit immediately without editing files.
3. **Frozen plan rule:** Implement ONLY that single task. Do NOT modify existing Rust source files under `refactor/poc/crates/`. All outputs go under `refactor/research/creative_explorations/`.
4. **Strict isolation for C4–C9:** When executing any of C4–C9, do **NOT** read other `creative_dir_*` or `creative_open_*` folders or their `PROGRESS.md` entries. Maximize genuine creative divergence!
5. **Non-negotiable HUD anchors (C4–C11):**
   - Keep intentional complex precision-instrument density (never dumb down into a generic SaaS card grid).
   - Keep the **CPU dial ring contrast as-is** (do not dim the outer history ring away).
   - Keep the **dense vertical-column network dotflow** (not a sparse scatter or solid filled audio wave).
   - Use **crisp 2–3px stroked Ping/Web hexagons** (red outline for `ERR`, white/gray outline for `OK`).
   - Ensure Process names are legible without ugly truncation (`chrome`, `rust-analyzer` readable).
6. **SVG → PNG Rendering Discipline:**
   - Ensure `/tmp/opencode/fonts.conf` points at `/home/joshua/Documents/Projects/over-the-top/refactor/poc/crates/ott-ui/fonts/` and render with:
     `FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w <W> -h <H> <in.svg> -o <out.png>`
   - Note: `rsvg-convert` on this host silently drops `<textPath>` — place curved labels (like the CPU GHz arc) with per-glyph `<text>` positioning or a crisp horizontal/windowed label.
   - Always escape XML entities (`&amp;`, `&lt;`, `&gt;`), use half-pixel coordinates for crisp 1px hairlines, and avoid overlapping text.
7. **Mandatory Visual Self-Check:**
   - Verify every output PNG exists, is non-empty, and has exact expected dimensions (`identify <png>` or `file <png>`).
   - Open EVERY generated PNG with your vision tool and inspect critically for clipping, overlaps, unreadable contrast, or broken geometry. Fix any defect and re-render before marking `- [x]`.
8. **Handoff:**
   - Append **2–4 concise bullets** to `refactor/loops/creative-design-explorations/PROGRESS.md` (files created, key design choices, PNG dimensions verified).
   - Mark ONLY the completed task `- [x]` in `refactor/loops/creative-design-explorations/TASKS.md`.
   - Reply concisely and exit cleanly.
