# Design Explorations Loop — Iteration Instructions

You are executing **exactly ONE unchecked task** from `refactor/research/design_explorations/TASKS.md` in a fresh context.

## Rules
1. Pick the **first** `- [ ]` task in `refactor/research/design_explorations/TASKS.md`. Do NOT work on any later task.
2. Do **NOT** modify any existing Rust source files (`refactor/poc/crates/**`). Only create files under `refactor/research/design_explorations/`.
3. **Rendering:** Use standalone SVG with exact dimensions matching the task and render every SVG to PNG using:
   `rsvg-convert -w <width> -h <height> <input.svg> -o <output.png>`
   Ensure XML is well-formed (escape `&` as `&amp;`, `<`/`>` in text nodes), no overlapping labels, realistic telemetry values, and crisp typography (`Exo, sans-serif`).
4. **Verification before completing:** Verify every output PNG exists, is non-empty, and has the exact expected dimensions (e.g., `file <png>` or `identify <png>`). If you have vision access, inspect the rendered PNGs once to catch clipping/overlap and fix any defects.
5. **Handoff:**
   - Append **2–4 concise bullets** to `refactor/research/design_explorations/PROGRESS.md` under a `## <Task ID>: <Title>` heading (files created, key design choices, PNG dimensions verified).
   - Mark the completed task `- [x]` in `refactor/research/design_explorations/TASKS.md`.
   - Exit cleanly.

## UX Reviewer Brief (for D5, D6, D7 — identical prompt, independent runs)
You are an independent UX Reviewer & Visual Designer proposing a visual design refresh for Over-the-Top v2 (`refactor/poc/`).

- **Goal:** Keep the intentional complex, precision-instrument HUD aesthetic (do NOT dumb it down into a generic flat SaaS dashboard!), while making it noticeably more palatable, legible, balanced, and cohesive for daily use.
- **Strict independence:** Do **NOT** read any other `ux_refresh_*` folder. Ignore `PROGRESS.md` entries for other UX reviewers.
- **Steps:**
  1. Read `refactor/poc/SPEC.md` (§3–§5) and inspect `refactor/poc/artifacts/dashboard_standard.png` and `refactor/poc/artifacts/dashboard_ultrawide.png` (plus `refactor/poc/reference/v1_reference_full.png` if helpful).
  2. Critique the current design honestly: hierarchy, visual noise, figure-ground separation, typography scale & rhythm, whitespace/breathing room, data encoding clarity, semantic accent restraint, and how all widgets coexist as one unified instrument panel.
  3. Develop **your own** distinct, tasteful refresh direction (e.g., typography/scale tuning, restrained surface elevation, subtle tonal accents, cleaner tick density, improved header/legend rhythm, clearer primary vs. secondary hierarchy, refined spacing).
  4. Build a visual POC in your assigned `refactor/research/design_explorations/ux_refresh_<N>/` directory:
     - `design_refresh_standard.svg` → `design_refresh_standard.png` (`1440×900`)
     - `design_refresh_ultrawide.svg` → `design_refresh_ultrawide.png` (`2400×600`)
     - `UX_REVIEW.md` with: (a) critique of current HUD, (b) your refresh philosophy & design tokens (colors, type scale, spacing, radii), (c) widget-by-widget changes, and (d) concrete steps to port the refresh into `refactor/poc/crates/ott-ui/`.
