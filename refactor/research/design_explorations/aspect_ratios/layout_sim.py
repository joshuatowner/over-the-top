"""Faithful Python replica of the ott-ui dot-lattice layout engine.

Mirrors `refactor/poc/crates/ott-ui/src/layout/mod.rs` exactly (v1
`points.ts` + `engine/default.tsx` + `engine/row.tsx`) so the audit can
sweep viewport sizes without rebuilding the Rust POC.

All units are points (egui units); ppp = 1 for these audits.
"""

LATTICE = 50.0
LATTICE_PADDING = 25.0
MAX_CPU_CELLS = 6
MIN_CPU_HEIGHT_FRACTION = 0.3
GUTTER_CELLS = 1
NET_MIN_W_CELLS = 14
NET_MIN_H_CELLS = 6
PINGWEB_MIN_CELLS = 6
MIN_PROCESSES_CELLS = 3
ROW_NET_CELLS = 10
ROW_PING_CELLS = 6

PANELS = ["Cpu", "Memory", "Network", "PingWeb", "Processes", "Disk", "Gpu"]


def num_points(dim: float) -> int:
    if dim < LATTICE:
        return 0
    return int((dim - LATTICE) // LATTICE) + 1


def total_cells(dim: float) -> int:
    return max(0, num_points(dim) - 1)


def lattice_margin(dim: float) -> float:
    if dim < LATTICE:
        return 0.0
    return (dim - LATTICE) % LATTICE / 2.0


def point_to_pixel(p: float, margin: float) -> float:
    return LATTICE_PADDING + margin + LATTICE * p


class Lattice:
    def __init__(self, w: float, h: float):
        self.width = w
        self.height = h
        self.margin_x = lattice_margin(w)
        self.margin_y = lattice_margin(h)

    def rect(self, frm, cells):
        x0 = point_to_pixel(frm[0], self.margin_x)
        y0 = point_to_pixel(frm[1], self.margin_y)
        x1 = point_to_pixel(frm[0] + cells[0], self.margin_x)
        y1 = point_to_pixel(frm[1] + cells[1], self.margin_y)
        return (x0, y0, x1, y1)  # (min_x, min_y, max_x, max_y)

    def fits(self, r) -> bool:
        return r[2] <= self.width and r[3] <= self.height


def rect_size(r):
    return (r[2] - r[0], r[3] - r[1])


def cpu_cell_count(mode, grid, w, lat) -> int:
    if mode == "UltraWide":
        return grid[1]
    base = min(MAX_CPU_CELLS, grid[1], grid[0])
    import math

    raised = math.ceil(MIN_CPU_HEIGHT_FRACTION * grid[1])
    if (
        base / grid[1] < MIN_CPU_HEIGHT_FRACTION
        and raised <= grid[0]
        and point_to_pixel(raised, lat.margin_x) <= w
    ):
        return raised
    return base


def standard_band(lat, grid, full_cpu_cells):
    rects = []
    network_width = min(grid[0], NET_MIN_W_CELLS)
    available_network_height = max(0, grid[1] - full_cpu_cells)
    network_height = min(available_network_height, NET_MIN_H_CELLS)
    network_visible = network_width >= NET_MIN_W_CELLS and network_height >= NET_MIN_H_CELLS
    network_total_width = (GUTTER_CELLS + network_width) if network_visible else 0

    pingweb_width = min(max(0, grid[0] - (GUTTER_CELLS + network_width)), PINGWEB_MIN_CELLS)
    pingweb_visible = pingweb_width >= PINGWEB_MIN_CELLS and network_height > 0
    pingweb_total_width = (GUTTER_CELLS + pingweb_width) if pingweb_visible else 0

    if network_visible:
        rects.append(("Network", lat.rect((0, full_cpu_cells), (network_width, network_height))))
    if pingweb_visible:
        rects.append(
            (
                "PingWeb",
                lat.rect(
                    (network_width + GUTTER_CELLS, full_cpu_cells + GUTTER_CELLS),
                    (pingweb_width, max(0, network_height - GUTTER_CELLS * 2)),
                ),
            )
        )

    processes_width = max(0, grid[0] - (network_total_width + pingweb_total_width))
    processes_height = max(0, grid[1] - full_cpu_cells)
    if processes_width >= MIN_PROCESSES_CELLS and processes_height >= MIN_PROCESSES_CELLS:
        rects.append(
            (
                "Processes",
                lat.rect(
                    (network_total_width + pingweb_total_width, full_cpu_cells),
                    (processes_width, processes_height),
                ),
            )
        )

    # v1's un-gated disk quirk: raw net+ping block width, remaining rows.
    disk_height = max(0, grid[1] - (full_cpu_cells + network_height + GUTTER_CELLS))
    disk_width = network_width + pingweb_width + GUTTER_CELLS
    if disk_height > 0 and disk_width > 0:
        rects.append(
            (
                "Disk",
                lat.rect(
                    (0, full_cpu_cells + network_height + GUTTER_CELLS),
                    (disk_width, disk_height),
                ),
            )
        )
    return rects


def ultrawide_panels(lat, grid, cpu_cells, gpu_enabled):
    rects = []
    full_cpu_cells = cpu_cells + GUTTER_CELLS
    memory_height = (
        max(0, grid[1] - GUTTER_CELLS * 3) if gpu_enabled else grid[1]
    )
    network_total_cells = ROW_NET_CELLS + GUTTER_CELLS
    ping_total_cells = ROW_PING_CELLS + GUTTER_CELLS
    memory_width = max(
        0, grid[0] - (full_cpu_cells + network_total_cells + ping_total_cells)
    )
    if memory_width < 1:
        return []

    memory_rect = lat.rect((full_cpu_cells, 0), (memory_width, memory_height))
    if lat.fits(memory_rect):
        rects.append(("Memory", memory_rect))

    if gpu_enabled:
        gpu_rect = lat.rect(
            (full_cpu_cells, max(0, grid[1] - GUTTER_CELLS * 2)),
            (memory_width, GUTTER_CELLS * 2),
        )
        if lat.fits(gpu_rect):
            rects.append(("Gpu", gpu_rect))

    network_x = full_cpu_cells + memory_width + GUTTER_CELLS
    status_x = network_x + ROW_NET_CELLS + GUTTER_CELLS
    lane_height = max(0, grid[1] - GUTTER_CELLS * 4)
    network_rect = lat.rect((network_x, 0), (ROW_NET_CELLS, lane_height))
    if lat.fits(network_rect):
        rects.append(("Network", network_rect))
    ping_rect = lat.rect((status_x, 0), (ROW_PING_CELLS, lane_height))
    if lat.fits(ping_rect):
        rects.append(("PingWeb", ping_rect))

    processes_rect = lat.rect(
        (network_x, max(0, grid[1] - GUTTER_CELLS * 3)),
        (ROW_NET_CELLS + ROW_PING_CELLS + GUTTER_CELLS, GUTTER_CELLS * 3),
    )
    if lat.fits(processes_rect):
        rects.append(("Processes", processes_rect))
    return rects


def compute_layout(w: float, h: float, gpu_enabled: bool = False):
    """Returns dict: mode, grid_cells, rects [(panel, (x0,y0,x1,y1))]."""
    w = max(0.0, w)
    h = max(0.0, h)
    mode = "UltraWide" if w > h * 3.0 else "Standard"
    grid = (total_cells(w), total_cells(h))
    if grid[0] == 0 or grid[1] == 0:
        return {"mode": mode, "grid_cells": grid, "rects": []}

    lat = Lattice(w, h)
    cpu_cells = cpu_cell_count(mode, grid, w, lat)
    rects = []
    cpu_rect = lat.rect((0, 0), (cpu_cells, cpu_cells))
    if cpu_cells >= 1 and lat.fits(cpu_rect):
        rects.append(("Cpu", cpu_rect))
        full_cpu_cells = cpu_cells + GUTTER_CELLS
        if mode == "Standard":
            memory_cells = max(0, grid[0] - full_cpu_cells)
            if memory_cells >= 1:
                memory_rect = lat.rect((full_cpu_cells, 0), (memory_cells, cpu_cells))
                if lat.fits(memory_rect):
                    rects.append(("Memory", memory_rect))
            rects.extend(standard_band(lat, grid, full_cpu_cells))
        else:
            rects.extend(ultrawide_panels(lat, grid, cpu_cells, gpu_enabled))
    return {"mode": mode, "grid_cells": grid, "rects": rects}


def utilization(w, h, rects):
    """Fraction of the viewport covered by widget rects."""
    area = sum((r[2] - r[0]) * (r[3] - r[1]) for _, r in rects)
    return area / (w * h) if w * h > 0 else 0.0
