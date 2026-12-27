//! P2 (CPU_HOTSPOT_PLAN): the memory block-matrix mesh cache. The memory
//! widget repaints every frame while its telemetry arrives on a calm
//! cadence (T19: the 5s memory poll) — between ticks the RAM/swap cell
//! grids are bit-identical frame after frame, yet O2 rebuilt every cell
//! quad every frame (~1.7k cells at the 1440×900 lattice: the `cell_states`
//! Vec alloc plus hundreds of `push_cell` path builds per grid). This
//! module tessellates each grid ONCE per `(grid rect, filled cells,
//! pixels_per_point)` into a single `Arc<egui::Mesh>` and rides it as one
//! `Shape::Mesh` add per frame — steady-state frames pay zero per-frame
//! cell rebuilds (the CO1 land-mesh cache applied to the memory widget).
//!
//! Key: the lit-cell count (`filled`) is the complete usage signature —
//! under the T19 binary cell language (there is NO crit/mid-gray tier:
//! `CellState` is strictly Free/Active) and the deterministic count-based
//! fill (V-10), the state vector is a pure function of `(cells, filled)`
//! and the shuffle permutation a pure function of the grid size (implied
//! by the rect). Two snapshots with different `(active, total)` bytes but
//! the same lit count hit the same mesh; `filled_cells` pins that the key
//! and [`cell_states`] can never disagree.
//!
//! Render identity: the cached mesh is the O2 free/active mesh pair merged
//! free-then-active through `epaint::Mesh::append_ref` — the exact triangle
//! order of the two-add emission, same vertices, same indices (cells never
//! overlap and both tiers share `TextureId::default()`).
//! `cell_mesh_tests` pins the merge against an independent re-run of the
//! legacy per-frame path, plus the hit/invalidation contract.
//!
//! Slots: one single-slot cache per grid (RAM + swap each — the widget
//! carries one lattice rect per grid, so a resize/move/DPI change or a
//! telemetry tick that alters the lit count is the only thing that can
//! invalidate; a returning old key rebuilds, exactly like the CO1 lens
//! slots). The T19 fill-order permutation rides along as a private field:
//! it exists solely to feed the mesh rebuilds (regenerating on grid-size
//! change only), so the cache owns it and the call sites carry one state
//! field instead of two.

use std::sync::Arc;

use eframe::egui::{self, Rect};

use super::{
    cell_states, filled_cells, grid_metrics, push_grid, shuffled_accessors, CellGrid, CellMeshes,
    PermutationCache, CELL_PITCH, SWAP_ROWS,
};

/// P2: the RAM + swap block-matrix mesh cache (one slot per grid) plus the
/// T19 fill-order permutation the rebuilds feed from, owned by the app and
/// threaded through [`super::paint`].
#[derive(Default)]
pub struct CellMeshCache {
    /// T19: the shuffled fill-order permutation, cached per grid size and
    /// regenerated only on resize (the mesh rebuilds below ride it).
    permutations: PermutationCache,
    ram: MeshSlot,
    swap: MeshSlot,
}

impl CellMeshCache {
    /// The cached RAM grid mesh for `body`: rebuilt only when
    /// `(body, filled, pixels_per_point)` changes, so unchanged frames
    /// between telemetry ticks submit the cached [`Arc`] instead of
    /// rebuilding the cell quads.
    pub fn ram_mesh(
        &mut self,
        body: Rect,
        active: u64,
        total: u64,
        pixels_per_point: f32,
    ) -> Arc<egui::Mesh> {
        let metrics = grid_metrics(body.size());
        let filled = filled_cells(metrics.rows * metrics.columns, active, total);
        let key = (body, filled, pixels_per_point);
        if let Some(mesh) = self.ram.get(&key) {
            return Arc::clone(mesh);
        }
        let mesh = Arc::new(build_ram_mesh(
            body,
            active,
            total,
            pixels_per_point,
            &mut self.permutations,
        ));
        self.ram.put(key, Arc::clone(&mesh));
        mesh
    }

    /// The cached swap-band mesh for `band`: the 2-row tier's own
    /// deterministic shuffle runs on rebuild only (the band is tiny, and
    /// the RAM permutation cache stays single-slot). Same
    /// `(band, filled, pixels_per_point)` key contract as [`Self::ram_mesh`].
    pub fn swap_mesh(
        &mut self,
        band: Rect,
        used: u64,
        total: u64,
        pixels_per_point: f32,
    ) -> Arc<egui::Mesh> {
        let columns = (band.width() / CELL_PITCH).floor() as usize;
        let filled = filled_cells(SWAP_ROWS * columns, used, total);
        let key = (band, filled, pixels_per_point);
        if let Some(mesh) = self.swap.get(&key) {
            return Arc::clone(mesh);
        }
        let mesh = Arc::new(build_swap_mesh(band, used, total, pixels_per_point));
        self.swap.put(key, Arc::clone(&mesh));
        mesh
    }
}

/// One cached slot: the `(grid rect, filled cells, pixels_per_point)` key +
/// the merged cell mesh (the invariant: `key.is_some() ⟺ mesh.is_some()`).
#[derive(Default)]
struct MeshSlot {
    key: Option<(Rect, usize, f32)>,
    mesh: Option<Arc<egui::Mesh>>,
}

impl MeshSlot {
    /// The cached mesh when `key` matches (a hit), else `None`.
    fn get(&self, key: &(Rect, usize, f32)) -> Option<&Arc<egui::Mesh>> {
        if self.key.as_ref() == Some(key) {
            self.mesh.as_ref()
        } else {
            None
        }
    }

    /// Take the slot for `key` (the single slot: a returning old key
    /// rebuilds again, exactly like the CO1 lens slots).
    fn put(&mut self, key: (Rect, usize, f32), mesh: Arc<egui::Mesh>) {
        self.key = Some(key);
        self.mesh = Some(mesh);
    }
}

/// The RAM grid rebuild: exactly the O2 per-frame path (count-based fill,
/// cached shuffle permutation, column-major `push_grid`) merged into the
/// single mesh the cache stores — the cached mesh is the legacy emission's
/// geometry by construction.
fn build_ram_mesh(
    body: Rect,
    active: u64,
    total: u64,
    pixels_per_point: f32,
    permutations: &mut PermutationCache,
) -> egui::Mesh {
    let metrics = grid_metrics(body.size());
    let states = cell_states(metrics.rows * metrics.columns, active, total);
    let accessors = permutations.accessors(metrics.rows, metrics.columns);
    let mut meshes = CellMeshes::default();
    push_grid(
        &mut meshes,
        &CellGrid {
            origin: body.min + metrics.offset,
            rows: metrics.rows,
            columns: metrics.columns,
            states: &states,
            accessors,
        },
        pixels_per_point,
    );
    meshes.into_mesh()
}

/// The swap-band rebuild: V-10 (QA verify) — the tier rides the RAM matrix's
/// exact fill rule: count-based `cell_states` over the deterministic
/// Fisher-Yates `shuffled_accessors` order (v1 `UsageGrid.resetGrid`), the
/// 2-row band's own shuffle (the band is tiny, ~160 cells, and the RAM
/// permutation cache stays single-slot), so sparse usage scatters isolated
/// lit cells by design; contiguity is not part of the swap tier's contract
/// and this is no fill-rule regression. Column-major `push_grid`, merged
/// into the single mesh the cache stores.
fn build_swap_mesh(band: Rect, used: u64, total: u64, pixels_per_point: f32) -> egui::Mesh {
    let columns = (band.width() / CELL_PITCH).floor() as usize;
    let states = cell_states(SWAP_ROWS * columns, used, total);
    let accessors = shuffled_accessors(states.len());
    let mut meshes = CellMeshes::default();
    push_grid(
        &mut meshes,
        &CellGrid {
            origin: band.min + grid_metrics(band.size()).offset,
            rows: SWAP_ROWS,
            columns,
            states: &states,
            accessors: &accessors,
        },
        pixels_per_point,
    );
    meshes.into_mesh()
}
