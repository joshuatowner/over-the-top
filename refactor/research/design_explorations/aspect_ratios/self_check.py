"""Self-check: layout_sim must reproduce every vector in the Rust tests.

Run: python3 self_check.py  (from the aspect_ratios/ directory)
"""

from layout_sim import compute_layout


def rect_at(layout, panel):
    for p, r in layout["rects"]:
        if p == panel:
            return r
    return None


def assert_rect(layout, panel, x0, y0, x1, y1):
    r = rect_at(layout, panel)
    assert r is not None, f"{panel} missing from layout"
    assert (r[0], r[1], r[2], r[3]) == (x0, y0, x1, y1), f"{panel}: {r} != {(x0, y0, x1, y1)}"


def check(label, cond):
    assert cond, f"FAILED: {label}"
    print(f"ok  - {label}")


# lattice math (tests.rs::lattice_math_matches_v1_point_to_pixel)
from layout_sim import num_points, total_cells, lattice_margin, point_to_pixel

check("num_points(1800)=36", num_points(1800.0) == 36)
check("total_cells(1800)=35", total_cells(1800.0) == 35)
check("margin(1800)=0", lattice_margin(1800.0) == 0.0)
check("num_points(1440)=28", num_points(1440.0) == 28)
check("total_cells(1440)=27", total_cells(1440.0) == 27)
check("margin(1440)=20", lattice_margin(1440.0) == 20.0)
check("point_to_pixel(0,20)=45", point_to_pixel(0.0, 20.0) == 45.0)
check("point_to_pixel(7,20)=395", point_to_pixel(7.0, 20.0) == 395.0)
check("num_points(49)=0", num_points(49.0) == 0)
check("total_cells(49)=0", total_cells(49.0) == 0)

# standard_1800x1000_exact_budget
L = compute_layout(1800, 1000)
check("1800x1000 mode", L["mode"] == "Standard")
check("1800x1000 grid (35,19)", L["grid_cells"] == (35, 19))
check("1800x1000 6 rects", len(L["rects"]) == 6)
assert_rect(L, "Cpu", 25, 25, 325, 325)
assert_rect(L, "Memory", 375, 25, 1775, 325)

# standard_1440x900_exact_budget
L = compute_layout(1440, 900)
check("1440x900 grid (27,17)", L["grid_cells"] == (27, 17))
check("1440x900 6 rects", len(L["rects"]) == 6)
assert_rect(L, "Cpu", 45, 25, 345, 325)
assert_rect(L, "Memory", 395, 25, 1395, 325)

# standard_1024x768_centers_lattice
L = compute_layout(1024, 768)
check("1024x768 grid (19,14)", L["grid_cells"] == (19, 14))
assert_rect(L, "Cpu", 37, 34, 337, 334)
assert_rect(L, "Memory", 387, 34, 987, 334)

# ultrawide_2400x600_exact_budget
L = compute_layout(2400, 600)
check("2400x600 mode", L["mode"] == "UltraWide")
check("2400x600 grid (47,11)", L["grid_cells"] == (47, 11))
check("2400x600 5 rects", len(L["rects"]) == 5)
assert_rect(L, "Cpu", 25, 25, 575, 575)
assert_rect(L, "Memory", 625, 25, 1475, 575)

# standard_1800x1000_places_all_v1_widgets
L = compute_layout(1800, 1000)
assert_rect(L, "Network", 25, 375, 725, 675)
assert_rect(L, "PingWeb", 775, 425, 1075, 625)
assert_rect(L, "Processes", 1125, 375, 1775, 975)
assert_rect(L, "Disk", 25, 725, 1075, 975)
print("ok  - 1800x1000 all-widget budget")

# standard_1440x900_places_all_v1_widgets
L = compute_layout(1440, 900)
assert_rect(L, "Network", 45, 375, 745, 675)
assert_rect(L, "PingWeb", 795, 425, 1095, 625)
assert_rect(L, "Processes", 1145, 375, 1395, 875)
assert_rect(L, "Disk", 45, 725, 1095, 875)
print("ok  - 1440x900 all-widget budget")

# ultrawide_2400x600_places_row_widgets
L = compute_layout(2400, 600)
assert_rect(L, "Network", 1525, 25, 2025, 375)
assert_rect(L, "PingWeb", 2075, 25, 2375, 375)
assert_rect(L, "Processes", 1525, 425, 2375, 575)
check("2400x600 no GPU by default", rect_at(L, "Gpu") is None)
print("ok  - 2400x600 row-widget budget")

# ultrawide_gpu_toggle
L = compute_layout(2400, 600, gpu_enabled=True)
check("2400x600+gpu 6 rects", len(L["rects"]) == 6)
assert_rect(L, "Memory", 625, 25, 1475, 425)
assert_rect(L, "Gpu", 625, 475, 1475, 575)
print("ok  - 2400x600 GPU toggle")

# standard_conditional_hiding_matches_v1_minimums
L = compute_layout(300, 700)
check("300x700 grid (5,13)", L["grid_cells"] == (5, 13))
check("300x700 no Network", rect_at(L, "Network") is None)
check("300x700 no PingWeb", rect_at(L, "PingWeb") is None)
assert_rect(L, "Processes", 25, 325, 275, 675)
check("300x700 no Disk", rect_at(L, "Disk") is None)

L = compute_layout(775, 425)
check("775x425 grid (14,7)", L["grid_cells"] == (14, 7))
for p in ("Network", "PingWeb", "Processes", "Disk"):
    check(f"775x425 no {p}", rect_at(L, p) is None)

L = compute_layout(825, 725)
check("825x725 grid (15,13)", L["grid_cells"] == (15, 13))
assert_rect(L, "Network", 37.5, 387.5, 737.5, 687.5)
check("825x725 no PingWeb", rect_at(L, "PingWeb") is None)
check("825x725 no Processes", rect_at(L, "Processes") is None)
check("825x725 no Disk", rect_at(L, "Disk") is None)

# mode boundary
check("900x300 Standard at 3:1", compute_layout(900, 300)["mode"] == "Standard")
check("900.1x300 UltraWide", compute_layout(900.1, 300)["mode"] == "UltraWide")

# cpu raise rules
L = compute_layout(500, 1100)
r = rect_at(L, "Cpu")
check("500x1100 cpu raised to 7 (350px)", (r[2] - r[0]) == 350.0)
L = compute_layout(340, 1000)
r = rect_at(L, "Cpu")
check("340x1000 cpu kept at 5 (250px)", (r[2] - r[0]) == 250.0)
check("340x1000 no Memory", rect_at(L, "Memory") is None)
check("340x1000 Processes present", rect_at(L, "Processes") is not None)
check("340x1000 Disk present", rect_at(L, "Disk") is not None)

# degenerate sizes do not panic
for size in [(0, 0), (1, 1), (49, 49), (100, 0), (-5, 300)]:
    L = compute_layout(float(size[0]), float(size[1]))
    for _, r in L["rects"]:
        assert r[0] >= 0 and r[1] >= 0 and r[2] <= size[0] and r[3] <= size[1], f"escape {size}"
check("degenerate sizes safe", True)

print("\nALL CHECKS PASSED — replica matches the Rust engine.")
