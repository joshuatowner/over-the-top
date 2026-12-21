# D3 — Settings Page UX: Two Alternatives

Two 1440×900 full-dashboard-context mockups proposing how Over-the-Top v2
should expose its **Settings** surface (poll intervals CPU/memory/GPU,
`history_samples`, GPU toggle, network interface selector, ping & web URL
targets, theme preset selector, config path + validation error banner
(`#c40606`) + hot-reload status, save/reset).

| File | Alternative | Pattern |
| :--- | :--- | :--- |
| `settings_alt1.svg` → `.png` | Categorized sidebar modal overlay | Process Detail chrome + category nav + compact form column |
| `settings_alt2.svg` → `.png` | Lattice-aligned full-screen HUD sheet | Dashboard replaced; two 650px ledger columns + TOML preview |

Regenerate: `python3 gen_mocks.py` (imports the D1 base from `../swap/gen_mocks.py`
for the dashboard backdrop). Render:
`FONTCONFIG_FILE=/tmp/opencode/fonts.conf rsvg-convert -w 1440 -h 900 <in.svg> -o <out.png>`.
Both PNGs verified `1440x900` via `identify`.

## Shared control grammar (settings design tokens)

One vocabulary of monochrome HUD controls so either surface reads as the
same instrument (SPEC §3 palette; no new colors beyond the reserved
`ERROR #c40606`):

- **Field row:** label `#808080` regular Exo (13px modal / 15px sheet) left,
  control right-aligned to the column edge — same secondary/primary split as
  the sysinfo ledger.
- **Stepper:** `[-] [value] [+]` — 26px square buttons with `#444444` stroke
  and stroke-drawn glyphs (font-independent, like `paint_close`); 110×26
  value box, white 13px centered. States: invalid → `#c40606` border;
  disabled (GPU off) → `#333333` border + `#808080` text.
- **Toggle:** 46×22 `#444` track + 14px square knob (white ON / `#808080`
  OFF) + ON/OFF state word — no color, position + brightness only.
- **Dropdown / text field:** h26 `#444` box, left value, caret as two strokes.
- **Preset chips:** 110×28; selected = `#AAAAAA` border + bold white + white
  swatch square; unselected = `#444` + `#808080` + `#4D4D4D` swatch.
- **Sections:** bold white title over a `#AAAAAA` rule (`HEAD_RULE`).
- **Buttons:** v1 `.process-action-buttons` band (38px, `#444` stroke):
  `RESET DEFAULTS` secondary (stroke + white text), `SAVE` primary inverted
  (white fill / `#242424` text) for primary-vs-secondary hierarchy.
- **Banner:** `#c40606` text on the `process_detail` BANNER_H precedent —
  alt1 centered band above the buttons, alt2 left-bar strip under the header.
- **Hot-reload readout:** `header_run` bold label + regular value in the
  header (`HOT RELOAD | PAUSED` red on error, `LIVE` white otherwise).

## Alt 1 — Categorized sidebar modal overlay

- **Geometry:** backdrop `#000` @ alpha 140/255 over the live dashboard;
  panel **1160×700 centered at (140, 100)**, `#242424` fill + 1px `#444`
  stroke; header (bold `SETTINGS`, hot-reload run, ✕) over a `#444` rule at
  y=158.5; **210px sidebar at x=160** with 38px items + 6px gaps, selected
  category = `#3A3A3A` band (v1 `.selected-row` white-alpha-10) + bold white;
  single 850px form column at x=410, 28px row pitch, 10px section gaps;
  banner cy=720; button band cy=761 (right-aligned).
- **State shown:** invalid in-form edit — CPU poll `0 ms` with a `#c40606`
  stepper border, banner `poll_interval_ms = 0 must be 100-10000 ms; last
  valid value kept`, watcher `PAUSED (1 INVALID FIELD)`, GPU poll dimmed
  because the GPU strip toggle is OFF.
- **Trigger:** proposed `,` key (or a future header target); `Esc`/✕/backdrop
  closes; modal is the top hit-test layer while the dashboard keeps polling
  behind the dim.
- **Pros:** zero layout disruption; reuses the most-reviewed modal chrome;
  sidebar gives orientation for a long form; compact 28px rhythm fits every
  section on one screen without scrolling.
- **Cons:** occludes ~63% of the screen; 1160px wide needs ≥1260px viewports
  (below that the sidebar must collapse or the panel shrink like
  `modal_geometry`'s SCREEN_MARGIN cap); dense rows read quieter than the
  instrument surfaces around them.

## Alt 2 — Lattice-aligned full-screen HUD sheet

- **Geometry:** dashboard fully replaced; header `SETTINGS` 20px bold at
  (45, 50) + hot-reload run right, `#444` hairline y=75.5; banner strip
  y≈91-109 (3px red bar + 14px red text); two **650px (= 13 cells) columns
  at x=45 / x=745 with a 1-cell gutter**, 44px row pitch, 32px section gaps,
  15px type; `CONFIG PREVIEW` ledger (30px rows, key `#808080` / value
  `#FFFFFF`); footer `#444` hairline y=800.5 grounding the sheet, key hint
  left, SAVE/RESET band right at cy=845.
- **State shown:** external TOML validation error — watcher LIVE but
  `config.toml line 3: unknown field poll_intervall_ms - ignored; default
  kept`; preview shows the draft SAVE would write.
- **Trigger:** same `,` key toggles sheet ↔ dashboard; the sheet is a sibling
  view in the app state machine (like a `ViewMode` arm), not an overlay.
- **Pros:** maximum legibility (44px pitch, 15px type, full 650px control
  columns); the preview ledger ties UI state to the file on disk; no
  occlusion; lattice dots stay visible so the HUD is still "on".
- **Cons:** loses all live telemetry while open; biggest new layout surface
  to build/test; at ultrawide (>3:1) the two columns would reflow to a
  three-column row layout (unexplored here); very small viewports need a
  ScrollArea fallback (1440×900 fits exactly).

## Validation & hot-reload UX

Today `ott-core/src/config.rs` fails **silently**: a malformed file falls
back to defaults for the *whole* config. The settings surface should make
failures visible and partial:

1. **Per-key validation:** `Config` gains a `validate()` pass returning
   `Vec<ConfigError { key, message }>` (ranges: poll ≥ 100ms, samples
   10..=600, preset ∈ known list, targets non-empty).
2. **Last-good-value semantics:** an invalid edit never applies; the field
   shows the typed value with a `#c40606` border while the engine keeps the
   previous good config (alt1 banner states this explicitly).
3. **Watcher status:** header readout `LIVE` / `PAUSED`; PAUSED while any
   error exists (form or file). External edits revalidate on change (mtime
   poll or `notify`), and ignored keys are reported (alt2 banner) instead of
   silently dropping the whole file.
4. **Apply path:** `SAVE` serializes the draft to `Config::default_config_path()`
   (only enabled with zero errors); `RESET DEFAULTS` restores `Config::default()`;
   the hot reload then re-points the poll threads without restart.

## Migration from `config.toml`

- The five existing keys keep their names, units and defaults
  (`poll_interval_ms`, `memory_poll_interval_ms`, `history_samples`,
  `gpu_enabled`, `gpu_poll_interval_ms`) — a v2 config file is still valid
  v2.1 config.
- New settings land in **namespaced sections** (`[network]` interface /
  ping_target / web_target, `[theme]` preset, …) so `#[serde(default)]`
  keeps partial files working; the preview ledger (alt2) shows exactly what
  SAVE will write.
- Unknown keys change from "silent whole-file fallback" to "ignore the key +
  warn in the banner" — existing files never lose their valid settings.
- `Config::default_config_path()` feeds the CONFIG PATH field; the field is
  read-only in the mocks (editing the path is a file-manager action).

## Comparison

| | Alt 1 modal | Alt 2 sheet |
| :--- | :--- | :--- |
| Open / close | `,` / `Esc`·✕·backdrop | `,` / `Esc` |
| Live data behind | yes (dimmed) | no |
| New layout code | panel + sidebar + form in overlay | full second screen + scroll fallback |
| Small-viewport risk | sidebar collapse / panel clip | column overflow → scroll |
| Feels like | Process Detail precedent | a mode of the instrument |

Neither mock touches `refactor/poc/crates/**` (research-only).