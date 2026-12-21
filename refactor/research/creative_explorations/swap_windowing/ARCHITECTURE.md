# C3 — Swap Alt 1 Refinement + Inline vs. Native WM Window Architecture

Companion to `swap_alt1_refined.svg|png` (1440×900, dims verified via
`identify`). Research sources: egui 0.38 `viewport` module docs (docs.rs),
DeepWiki "Multiple Viewports" (emilk/egui @ d802a9), emilk/egui issues
[#7885](https://github.com/emilk/egui/issues/7885) (open) and
[#9332](https://github.com/emilk/egui/issues/9332) (open, filed against
egui-winit 0.38.1), plus a read-through of `ott-ui` `main.rs`,
`app/mod.rs`, `app/panels.rs`. No Rust sources were modified.

---

## 0. Swap Alt 1 margin polish (what changed vs. `design_explorations/swap`)

The original Alt 1 spent its 276px Memory content budget **exactly flush**
(20 header + 220 body + 16 sub-header + 20 band = 276): the SWAP sub-header
was jammed against the RAM matrix bottom and the swap band against the
widget's bottom inset. The refined mock keeps the same 1000×300 lattice
envelope (nothing downstream shifts) and rebalances:

| Tier | y-range | Air |
| --- | --- | --- |
| MEMORY header row | 37–57 | — |
| RAM matrix (16×81, was 18×81) | 67–255 | 10px below header |
| hairline tier separator `#333` @ 266.5 | 1px crisp | 11.5px below matrix |
| SWAP sub-header band (12px type) | 266–282 | — |
| swap band (2×81, same cell language) | 286–306 | 4px below sub-header |
| bottom margin | 306–313 | 6.5px + 12px inset |

Dropping two matrix rows buys the air; the quiet `#333` hairline (verified
single pixel row, RGB 51,51,51 — no antialias) gives the swap tier its own
band without a SaaS card. Everything else (dot lattice, CPU dial contrast,
network dotflow, stroked hexes, process ledger) is byte-identical to the
original mock.

---

## 1. Pure content functions, decoupled from the container shell

**Today's state.** `OverTheTopApp::ui` (`app/mod.rs`) is the single entry
point: it paints the dot-grid background, dispatches `paint_panels`
(`app/panels.rs`) and then the T35 inline modal
(`paint_process_detail_modal`). The widgets themselves are *already* pure
content functions — `widgets::cpu::paint(CpuPaint{…})`,
`widgets::memory::paint(ctx, painter, rect, …)` etc. take
`(ctx, painter, rect, data)` and know nothing about windows. The impurity is
one level up: `ui()` fuses "which surface am I drawing into" with "what do I
draw".

**Spec.** Introduce `ott-ui/src/app/content.rs` with two mode-agnostic
renderers:

```rust
/// Everything the sysinfo surface needs for one frame. Borrowed, never owned.
pub struct SysinfoFrame<'a> {
    pub snapshot: &'a ott_core::SystemSnapshot,
    pub memory: &'a ott_core::MemorySnapshot,
    pub cpu_history: &'a widgets::cpu::CpuHistory,
    pub cpu_anims: &'a widgets::cpu::CpuAnims,
    pub now_ms: u64,
    // …network state, partitions, gpu, net_status, probes…
}

pub fn render_sysinfo(ui: &mut egui::Ui, area: egui::Rect, f: &SysinfoFrame<'_>);
pub fn render_settings(ui: &mut egui::Ui, area: egui::Rect, s: &mut SettingsState);
```

- `render_sysinfo` owns the dot-lattice background + the six-panel dispatch
  (the body of today's `ui()` minus snapshot acquisition). `area` is the
  lattice rect the shell computed — the root viewport's full screen, the
  modal's inner rect, or a native viewport's ui rect.
- All **mutable state stays in `OverTheTopApp`** (cadences, history rings,
  permutation cache, probe state, sort order); content fns receive it by
  reference, mirroring the existing `paint_panels` signature style. The
  T6 never-block contract and F7 repaint-on-demand discipline live in the
  shell, not the content.
- Interaction results (e.g. `widgets::processes::paint` returning
  `Option<String>` "open detail") are **returned** from the content fn or
  stashed in a small `ContentEvents` struct the shell drains — the content
  never decides *how* a detail view opens. That decision is §2.

This is a code-move, not a redesign: `paint_panels` + the dot-grid call move
behind `render_sysinfo`, and `paint_process_detail_modal` becomes one of
three shells that call the same content.

## 2. `detail_window_mode` config option

`ott_core::Config` gains:

```toml
detail_window_mode = "auto"   # auto | inline_modal | inline_full | native_window
```

```rust
#[derive(Default, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DetailWindowMode { Auto, InlineModal, InlineFull, NativeWindow }
```

Shell behavior in `ui()`:

| Mode | Surface | egui mechanics |
| --- | --- | --- |
| `auto` | threshold on the root viewport: short side ≥ 800px → Alt 1 refined inline modal; compact → Alt 2-style inline full | existing T35 overlay / view-layer swap |
| `inline_modal` | Alt 1 refined overlay on the root viewport | today's `paint_process_detail_modal` pattern (painter overlay, dim backdrop) |
| `inline_full` | root viewport switches content (view-layer enum `View::Sysinfo \| View::Settings`) | plain state; back affordance in the header |
| `native_window` | real OS window per detail surface | `ctx.show_viewport_deferred(id, ViewportBuilder::new().with_title(…).with_inner_size([960, 540]), \|vctx, class\| render_sysinfo(vctx, …))` **every frame while open**; detect user close via the `class` becoming closing and drop the state |

`auto` is thus trivially switchable to pinned `inline_modal` /
`inline_full` / `native_window` with no other code paths. **Deferred, not
immediate:** egui 0.38's deferred viewports "run independently with their
own event loops and are repainted separately" (non-blocking), while
`show_viewport_immediate` blocks the parent like a modal — and in-process
inline modal already provides that semantic for free. With a live poller
driving repaints, deferred also lets the detail window arm its own
`request_repaint_after` cadence without waking the root.

## 3. Native WM windows: pros / cons / platform caveats / complexity

**Pros**
- True OS presence: taskbar/Alt-Tab entry, second-monitor placement,
  independent resize/minimize; the dashboard stays fully visible underneath
  (no modal occlusion of live telemetry).
- Zero UI duplication: the native shell is ~30 lines around the *same*
  `render_sysinfo` from §1.
- Independent repaint scheduling per viewport (deferred class).

**Cons / costs**
- Each viewport owns a winit `Window`, an `egui_winit::State`, and its own
  GL/wgpu surface (egui #7885: FPS falls with window count — 13k→7k for one
  extra window in a synthetic stress; both glow and wgpu affected). One
  detail window is fine on any dGPU; this rules out "open ten windows".
- Memory/GPU: per-surface swapchain images (typically 2–3 framebuffers) +
  duplicated paint jobs per viewport; small in absolute terms, but it is
  per-window VRAM on iGPU/softbuffer paths.
- **Web/wasm unsupported**: eframe native only; on web the request falls
  back to embedded viewports (`Context::embed_viewports`, default true on
  web, set false by eframe on supported platforms). OTT is desktop-only
  today, so this is a future-cost note, not a blocker.
- **Headless CI / egui_kittest**: snapshot tests run single-viewport;
  `native_window` must be excluded (gate on `OTT_HEADLESS`, which already
  shrinks the root to 1×1).

**Platform caveats**
- **Linux Wayland**: the compositor owns geometry/decorations — winit's
  `with_position` is best-effort/ignored and decorations can't be stripped
  server-side. Known open bug at exactly our versions: egui #9332 (filed
  2026-12-19 against egui-winit 0.38.1 / winit 0.30.13): after a programmatic
  `ViewportCommand::InnerSize`, AT-SPI keeps reporting the *old* window
  bounds (accessibility extents wrong; drawing is fine). Acceptable for an
  opt-in power feature; document it.
- **Linux X11**: positioning/decorations work as expected; only the
  per-window performance overhead applies.
- **macOS**: one NSWindow per viewport works; new windows appear on the
  active Space only; per-window Retina scale handled by winit.
- **Windows**: multiple HWNDs are first-class; per-monitor DPI handled.

**Implementation complexity (estimate)**
- §1 content extraction: **small** — mostly moving `paint_panels` +
  dot-grid call into `content.rs`; widgets untouched; test seams preserved.
- §2 config enum + `auto` threshold + view-layer swap: **small** — one
  ott-core field, one helper, unit tests.
- §3 native viewport wiring: **medium** (~2–3 days) — per-frame deferred
  call, close detection, per-viewport repaint arming, headless gating, and
  the Wayland caveat in docs.

**Recommendation:** ship `auto` + `inline_modal` + `inline_full` first (all
zero-new-native-resource paths, and the refined Alt 1 is the inline-modal
visual spec). Land `native_window` behind the config opt-in as a power-user
flag once §1 extraction is in, with the Wayland #9332 note in the README.