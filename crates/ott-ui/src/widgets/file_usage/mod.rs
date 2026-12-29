//! FU4: File Usage Calculator frame — the `detail_shell` chrome around the
//! visualization: the `[SUNBURST │ TREEMAP]` mode toggle in the header band,
//! the stats band, the breadcrumb drill bar and the sorted GB-desc folder
//! ledger with `1 SKIPPED` / `MOUNT-BOUNDARY` chips, the indeterminate
//! `SCANNING` treatment and the non-destructive `Reveal` / `Copy path` row
//! actions (`05_file_usage_r2` chrome grammar, E14 §3–§5).
//!
//! Scope split per TASKS FU4/FU5: this surface owns everything *around* the
//! graphic (chrome, state, ledger); the viz body is painted by [`viz`] (the
//! FU5 sunburst/treemap painters). The scanner itself
//! ([`ott_core::file_usage`], FU2) streams [`ScanEvent`]s into
//! [`FileUsageState::apply`]; the deterministic E12 §9 mock replays the
//! 128.0 GB contract tree so the frame never waits on a real walk.
//!
//! State grammar (E14 §3): [`ScanState::Scanning`] is strictly indeterminate
//! — live `GB SCANNED · DIRS · FILES` counters and a sweeping marker, never
//! a percentage (the denominator does not exist until the walk ends); the
//! terminal states settle the hero into the determinate `128.0 GB / 512 GB`
//! readout and their chips (`COMPLETED` / `CANCELLED` / `PARTIAL` / `ERROR`).
//!
//! Red discipline: `#c40606` never fires in this feature (no ≥90% / critical
//! / firing state — the r2 palette note); the ledger bars ride the
//! white→`#383838` luminance rank ladder ([`rank_color`]) — the sunburst's
//! FU3 Option A branch hues ([`viz::palette`]) are the one approved colour
//! exception. Row actions are the only per-row affordances, strictly
//! non-destructive (E14 §5: Reveal + Copy path; zero delete/move/rename).

pub mod chrome;
pub mod ledger;
pub mod partition;
pub mod viz;

mod fmt;
mod ledger_foot;
mod pitch;
pub use fmt::{comma, elapsed_s, gb1, rank_color};
pub use partition::PartitionInfo;

use eframe::egui::{self, Rect};
use ott_core::{FileNode, NodeFlags, Progress, ScanEvent, ScanSummary, TopFile};

/// The two visualization modes of the `[SUNBURST │ TREEMAP]` toggle (cell
/// order = declaration order, R05 grammar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VizMode {
    /// Concentric area-honest rings (the r2 hero).
    #[default]
    Sunburst,
    /// Squarified area = GB treemap (the working surface).
    Treemap,
}

impl VizMode {
    /// The toggle cell labels (upper-case micro-caps, R05 grammar).
    pub const OPTIONS: [&'static str; 2] = ["SUNBURST", "TREEMAP"];

    /// Cell index of this mode (toggle hit-test order).
    pub const fn index(self) -> usize {
        match self {
            Self::Sunburst => 0,
            Self::Treemap => 1,
        }
    }
}

/// The scan phase of a [`FileUsageState`] (E14 §3 state machine; `Scanning`
/// is the indeterminate phase, the rest settle the header).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ScanState {
    /// Walk in flight — indeterminate counters, cancel offered.
    #[default]
    Scanning,
    /// Walk finished uncapped — the determinate hero.
    Completed,
    /// User-cancelled — partial arena kept and labeled.
    Cancelled,
    /// `max_nodes` cap truncated the walk — results stay navigable.
    Partial,
    /// Unrecoverable (root unreadable etc.) — dim error chip, rest live.
    Failed(String),
}

/// `Reveal` action seam (E14 §5): the platform opener is injected by the
/// app layer (`xdg-open` parent dir etc.); the widget stays zero-shell.
pub trait RevealOpener {
    /// Hand `path` to the platform file manager (mutates nothing).
    fn reveal(&self, path: &str);
}

/// Default opener: records nothing — the widget itself spawns no process
/// (zero-shell grammar); the real opener lands with the app trigger.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopReveal;

impl RevealOpener for NoopReveal {
    fn reveal(&self, _path: &str) {}
}

/// One file-usage frame's owned state: the accumulated arena, the drill
/// stack, the mode and the scan phase. The shell/ledger painters are pure
/// over this; interaction mutates it in place.
#[derive(Debug, Clone, Default)]
pub struct FileUsageState {
    root_label: String,
    volume: Option<String>,
    partition: Option<PartitionInfo>,
    dedup: bool,
    mode: VizMode,
    drill: Vec<u32>,
    arena: Vec<FileNode>,
    top_files: Vec<TopFile>,
    summary: Option<ScanSummary>,
    progress: Option<Progress>,
    state: ScanState,
    cancel_requested: bool,
    copy_note: Option<(String, f64)>,
}

impl FileUsageState {
    /// Fresh indeterminate state over a scan root label (volume unknown
    /// until the caller sets it).
    pub fn new(root_label: &str) -> Self {
        Self {
            root_label: root_label.to_owned(),
            ..Default::default()
        }
    }

    /// The deterministic E12 §9 mock as a completed frame (FU4 visuals and
    /// tests never wait on a real scan).
    pub fn mock_completed() -> Self {
        let tree = ott_core::mock_file_usage_tree();
        Self {
            root_label: "~".to_owned(),
            volume: Some("512 GB".to_owned()),
            partition: Some(PartitionInfo {
                used_bytes: tree.summary.total_bytes,
                total_bytes: 512 * ott_core::MOCK_GB,
            }),
            dedup: false,
            arena: tree.nodes,
            top_files: tree.top_files,
            summary: Some(tree.summary),
            state: ScanState::Completed,
            ..Default::default()
        }
    }

    /// Assemble a state from an explicit arena (test seam + the FU6 app
    /// trigger feeding the real scanner stream).
    pub fn from_arena(
        root_label: &str,
        nodes: Vec<FileNode>,
        top_files: Vec<TopFile>,
        summary: Option<ScanSummary>,
        state: ScanState,
    ) -> Self {
        Self {
            root_label: root_label.to_owned(),
            arena: nodes,
            top_files,
            summary,
            state,
            ..Default::default()
        }
    }

    /// Consume one streamed scanner event (FU2 contract: terminal events
    /// close the scan; capped walks settle into [`ScanState::Partial`]).
    pub fn apply(&mut self, ev: &ScanEvent) {
        match ev {
            ScanEvent::DirFinished(d) => {
                if (d.idx as usize) >= self.arena.len() {
                    self.arena.resize(d.idx as usize + 1, empty_node());
                }
                self.arena[d.idx as usize] = d.node.clone();
            }
            ScanEvent::Progress(p) => self.progress = Some(*p),
            ScanEvent::Done(summary) => {
                self.settle(
                    summary,
                    if summary.capped {
                        ScanState::Partial
                    } else {
                        ScanState::Completed
                    },
                );
            }
            ScanEvent::Cancelled(summary) => self.settle(summary, ScanState::Cancelled),
            ScanEvent::Failed { reason } => {
                self.state = ScanState::Failed(reason.clone());
            }
        }
    }

    /// Terminal payload landing (shared by Done/Cancelled).
    fn settle(&mut self, summary: &ScanSummary, state: ScanState) {
        self.top_files = summary.top_files.clone();
        self.summary = Some(summary.clone());
        self.state = state;
    }

    /// Volume label for the meta/stats readout (`None` degrades to `—`).
    pub fn volume(&self) -> Option<&str> {
        self.volume.as_deref()
    }

    /// Set the scanned volume label (FU6 trigger: the disk's mounted size).
    pub fn set_volume(&mut self, volume: impl Into<String>) {
        self.volume = Some(volume.into());
    }

    /// Set the mounted-volume partition stats (FU2 top band: the real
    /// statvfs join off the last good deep-dive frame).
    pub fn set_partition(&mut self, used_bytes: u64, total_bytes: u64) {
        self.partition = Some(PartitionInfo {
            used_bytes,
            total_bytes,
        });
    }

    /// The mounted-volume partition stats (FU2 top band; `None` hides it).
    pub fn partition(&self) -> Option<PartitionInfo> {
        self.partition
    }

    /// The `[SUNBURST │ TREEMAP]` cell clicked (out-of-range = no-op).
    pub fn select_mode(&mut self, clicked: Option<usize>) {
        if clicked == Some(VizMode::Sunburst.index()) {
            self.mode = VizMode::Sunburst;
        } else if clicked == Some(VizMode::Treemap.index()) {
            self.mode = VizMode::Treemap;
        }
    }

    /// Current visualization mode.
    pub fn mode(&self) -> VizMode {
        self.mode
    }

    /// The drill stack, root-first (empty = volume root).
    pub fn drill(&self) -> &[u32] {
        &self.drill
    }

    /// The arena node a drill stack entry points at (`None` if gone).
    pub fn node(&self, idx: u32) -> Option<&FileNode> {
        self.arena.get(idx as usize)
    }

    /// The whole arena (FU5 layout input).
    pub fn arena(&self) -> &[FileNode] {
        &self.arena
    }

    /// The arena index the ledger/viz currently describes.
    pub fn current(&self) -> u32 {
        self.drill.last().copied().unwrap_or(0)
    }

    /// Current directory's children, size-descending with a name tiebreak
    /// (the ledger/viz order; [`NodeFlags::MOUNT_BOUNDARY`] stubs included —
    /// zero size sorts them last, the chips carry their story).
    pub fn children(&self) -> Vec<u32> {
        let cur = self.current();
        let mut kids: Vec<u32> = (0..self.arena.len() as u32)
            .filter(|&i| {
                self.arena
                    .get(i as usize)
                    .is_some_and(|n| n.parent == cur && i != cur)
            })
            .collect();
        kids.sort_by(|&a, &b| {
            let (sa, sb) = (
                self.arena[a as usize].size_bytes,
                self.arena[b as usize].size_bytes,
            );
            sb.cmp(&sa).then_with(|| {
                self.arena[a as usize]
                    .name
                    .cmp(&self.arena[b as usize].name)
            })
        });
        kids
    }

    /// Drill into a child arena index (ignored when it is not a child of
    /// the current node — the breadcrumb/ledger only offer real children).
    pub fn drill_into(&mut self, idx: u32) {
        let is_child = self
            .node(idx)
            .is_some_and(|n| n.parent == self.current() && idx != self.current());
        if is_child {
            self.drill.push(idx);
        }
    }

    /// Drill to any *descendant* of the current node (the FU5 viz click
    /// parity): push the unvisited ancestor chain down to `idx`, so the
    /// breadcrumb and ledger re-root exactly as for a direct child. No-op
    /// when `idx` is not a descendant (or the arena lost the chain).
    pub fn drill_into_deep(&mut self, idx: u32) {
        let cur = self.current();
        if idx == cur {
            return;
        }
        let mut chain: Vec<u32> = Vec::new();
        let mut n = idx;
        let mut hit = false;
        for _ in 0..self.arena.len() + 1 {
            let Some(node) = self.node(n) else { break };
            if node.parent == cur {
                chain.push(n);
                hit = true;
                break;
            }
            if node.parent == n {
                break; // self-parented stub: refuse rather than cycle
            }
            chain.push(n);
            n = node.parent;
        }
        if hit {
            chain.reverse();
            self.drill.extend(chain);
        }
    }

    /// Pop one breadcrumb level (root = no-op).
    pub fn pop(&mut self) {
        self.drill.pop();
    }

    /// Jump to breadcrumb depth `depth` (0 = root, k = keep k levels).
    pub fn jump(&mut self, depth: usize) {
        self.drill.truncate(depth);
    }

    /// Whether a breadcrumb level is poppable.
    pub fn can_pop(&self) -> bool {
        !self.drill.is_empty()
    }

    /// Full display path of an arena node: component names joined under the
    /// root label; a name starting with `/` is the documented mock absolute
    /// exception (`/mnt/nas`) and renders verbatim.
    pub fn path(&self, idx: u32) -> String {
        let Some(node) = self.node(idx) else {
            return self.root_label.clone();
        };
        if node.name.starts_with('/') {
            return node.name.clone();
        }
        let mut names: Vec<&str> = vec![node.name.as_str()];
        let mut parent = node.parent;
        while parent != u32::MAX {
            let Some(p) = self.node(parent) else { break };
            names.push(p.name.as_str());
            parent = p.parent;
        }
        names.reverse();
        names.join("/")
    }

    /// The bounded largest-files ledger (FU2 top-K heap).
    pub fn top_files(&self) -> &[TopFile] {
        &self.top_files
    }

    /// Terminal summary of the last walk (indeterminate while scanning).
    pub fn summary(&self) -> Option<&ScanSummary> {
        self.summary.as_ref()
    }

    /// Latest throttled progress tick (scanning counters).
    pub fn progress(&self) -> Option<Progress> {
        self.progress
    }

    /// Current scan phase.
    pub fn state(&self) -> &ScanState {
        &self.state
    }

    /// Scan root label (`~` in the mock contract).
    pub fn root_label(&self) -> &str {
        &self.root_label
    }

    /// Dedup mode of the walk (false = du-style count-per-path).
    pub fn dedup(&self) -> bool {
        self.dedup
    }

    /// Flag a user cancel for the app layer to consume (FU4 seam: the job
    /// handle's `AtomicBool` lands with the FU6 trigger wiring).
    pub fn request_cancel(&mut self) {
        self.cancel_requested = true;
    }

    /// Take the pending cancel request (one-shot).
    pub fn take_cancel_request(&mut self) -> bool {
        std::mem::take(&mut self.cancel_requested)
    }

    /// Record a `Copy path` action at egui time `now` (footer feedback).
    pub fn note_copy(&mut self, path: &str, now: f64) {
        self.copy_note = Some((path.to_owned(), now));
    }

    /// The copy feedback while fresh (`COPY_PATH_FRESH_S` window), else
    /// `None`.
    pub fn copy_fresh(&self, now: f64) -> Option<&str> {
        let (path, t) = self.copy_note.as_ref()?;
        (now - t < COPY_PATH_FRESH_S).then_some(path.as_str())
    }
}

/// Seconds a `Copy path` footer note stays visible.
pub const COPY_PATH_FRESH_S: f64 = 2.0;

/// The shell title (r2 title-bar grammar: `FILE USAGE`).
pub const TITLE: &str = "FILE USAGE";

/// Register a painter-only string as an `accesskit::Role::Label` node so it
/// reaches the semantic tree (the shared widget grammar — painter text never
/// reaches the widget tree on its own).
pub(crate) fn label_node(ctx: &egui::Context, text: &str) {
    ctx.accesskit_node_builder(egui::Id::unique(("file_usage_label", text)), |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(text);
    });
}

/// Placeholder node for arena indices streamed out of order (the FU2
/// scanner sends parents first, so this never paints meaningfully).
fn empty_node() -> FileNode {
    FileNode {
        parent: u32::MAX,
        name: String::new(),
        size_bytes: 0,
        self_bytes: 0,
        file_count: 0,
        dir_count: 0,
        skipped: 0,
        flags: NodeFlags::empty(),
    }
}

/// Renders the whole file-usage surface into the shell content `rect`:
/// header-band extras (meta + mode toggle) → FU2 partition band → stats
/// band → breadcrumb bar → body (viz frame left, ledger right).
/// `sunburst_depth` is the FU1 config depth the sunburst ring layout
/// reads. Interaction (toggle, breadcrumb, drill, row actions) is owned
/// here; the painters stay pure over [`FileUsageState`].
pub fn render(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut FileUsageState,
    opener: &dyn RevealOpener,
    sunburst_depth: usize,
) {
    chrome::paint_header_band(ui, rect, state);
    let part_rect = Rect::from_min_size(
        rect.min,
        eframe::egui::Vec2::new(rect.width(), partition::PART_H),
    );
    let stats_top = partition::paint(ui, part_rect, state);
    let stats_rect = Rect::from_min_size(
        eframe::egui::pos2(rect.min.x, stats_top),
        eframe::egui::Vec2::new(rect.width(), (rect.max.y - stats_top).max(0.0)),
    );
    let stats_bottom = chrome::paint_stats(ui, stats_rect, state);
    let crumb_rect = Rect::from_min_size(
        eframe::egui::pos2(rect.min.x, stats_bottom),
        eframe::egui::Vec2::new(rect.width(), chrome::BREAD_H),
    );
    let body_top = chrome::paint_breadcrumb(ui, crumb_rect, state);
    let body = Rect::from_min_size(
        eframe::egui::pos2(rect.min.x, body_top),
        eframe::egui::Vec2::new(rect.width(), (rect.max.y - body_top).max(0.0)),
    );
    let split = (body.width() - chrome::COL_GAP) * chrome::LEFT_COL_FRAC;
    let left = Rect::from_min_size(body.min, eframe::egui::Vec2::new(split, body.height()));
    let right = Rect::from_min_size(
        eframe::egui::pos2(body.min.x + split + chrome::COL_GAP, body.min.y),
        eframe::egui::Vec2::new(
            (body.width() - split - chrome::COL_GAP).max(0.0),
            body.height(),
        ),
    );
    chrome::paint_viz_frame(ui, left);
    viz::paint(ui, left, state, sunburst_depth);
    ledger::paint_ledger(ui, right, state, opener);
}

#[cfg(test)]
mod tests;
