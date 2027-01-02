//! The v3_preview target registry — the CLI-name → canvas-size → frame-plan
//! → builder table split out of the crate root for the line budget. One
//! entry per exportable surface; the root drives [`TargetSpec::run`] over
//! the wgpu harness and exports the 1:1 PNG.

use egui_kittest::Harness;

use super::{
    al4, bat, build_production, cpu, dd, fi1, fu, gpu_strip, hub, icons, net, si3, t3, PreviewApp,
};

/// One exportable preview target.
pub(crate) struct TargetSpec {
    /// CLI name: `cargo run -p ott-ui --example v3_preview -- <name>`.
    pub(crate) name: &'static str,
    /// Canvas size in points; `pixels_per_point` is pinned to 1.0, so the
    /// exported PNG is exactly 1:1 pixels.
    pub(crate) size: [f32; 2],
    /// The deterministic frame plan before the final `render()`: warm-up
    /// steps, optional interaction events, settle steps.
    pub(crate) run: fn(&mut Harness<'_, PreviewApp>),
    /// App builder handed to the harness (installs the theme).
    pub(crate) build: fn(&mut eframe::CreationContext<'_>) -> PreviewApp,
}

/// The registered targets — append one entry per new V3 preview surface.
pub(crate) const TARGETS: &[TargetSpec] = &[
    TargetSpec {
        name: "cpu_dial_zoom",
        size: [640.0, 640.0],
        run: cpu::run_cpu_dial,
        build: cpu::build_cpu_dial,
    },
    TargetSpec {
        name: "sysinfo_modal",
        size: [1440.0, 900.0],
        run: si3::run_sysinfo_modal,
        build: build_production,
    },
    TargetSpec {
        name: "sysinfo_alt3",
        size: [640.0, 580.0],
        run: si3::run_sysinfo_alt3,
        build: si3::build_sysinfo_alt3,
    },
    TargetSpec {
        name: "w3_sysinfo_varc_initial_1280x760",
        size: [1280.0, 760.0],
        run: si3::run_w3_sysinfo_varc_initial,
        build: build_production,
    },
    TargetSpec {
        name: "w3_sysinfo_varc_scrolled_1280x760",
        size: [1280.0, 760.0],
        run: si3::run_w3_sysinfo_varc_scrolled,
        build: build_production,
    },
    TargetSpec {
        name: "os_icons_identity",
        size: [640.0, 742.0],
        run: icons::run_os_icons,
        build: icons::build_os_icons,
    },
    TargetSpec {
        name: "battery_horizon_420x120_chg",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_charging,
    },
    TargetSpec {
        name: "battery_horizon_420x120_dis",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_discharging,
    },
    TargetSpec {
        name: "battery_horizon_420x120_low",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_low,
    },
    TargetSpec {
        name: "battery_horizon_420x120_full",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_full,
    },
    TargetSpec {
        name: "battery_horizon_420x120_awaiting",
        size: [420.0, 120.0],
        run: bat::run_battery_card,
        build: bat::build_battery_card_awaiting,
    },
    TargetSpec {
        name: "dashboard_1440x900_battery_on",
        size: [1440.0, 900.0],
        run: bat::run_dashboard_battery_on,
        build: bat::build_dashboard_battery_on,
    },
    TargetSpec {
        name: "dashboard_1440x900_battery_off",
        size: [1440.0, 900.0],
        run: bat::run_dashboard_battery_off,
        build: build_production,
    },
    TargetSpec {
        name: "disk_detail_nvme0n1_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_nvme,
    },
    TargetSpec {
        name: "disk_detail_sda_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_sda,
    },
    TargetSpec {
        name: "disk_detail_sdb_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_sdb,
    },
    TargetSpec {
        name: "disk_detail_smart_nvme0n1_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_smart_nvme,
    },
    TargetSpec {
        name: "disk_detail_smart_sda_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_smart_sda,
    },
    TargetSpec {
        name: "disk_detail_smart_sdb_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_smart_sdb,
    },
    TargetSpec {
        name: "disk_detail_live_1120x720",
        size: [1120.0, 720.0],
        run: dd::run_disk_detail,
        build: dd::build_disk_detail_live,
    },
    TargetSpec {
        name: "file_usage_sunburst_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_completed,
    },
    TargetSpec {
        name: "file_usage_treemap_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_treemap,
    },
    TargetSpec {
        name: "file_usage_scanning_1120x720",
        size: [1120.0, 720.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_scanning,
    },
    TargetSpec {
        name: "file_usage_sunburst_deep_1280x760",
        size: [1280.0, 760.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_sunburst_deep,
    },
    TargetSpec {
        name: "file_usage_treemap_deep_1280x760",
        size: [1280.0, 760.0],
        run: fu::run_file_usage,
        build: fu::build_file_usage_treemap_deep,
    },
    // FU5: the expanded-modal verification shot — the inline-modal surface
    // with the header expand button clicked through (the `expanded_modal.png`
    // mock state over the sunburst_a dataset).
    TargetSpec {
        name: "file_usage_expanded_1440x900",
        size: [1440.0, 900.0],
        run: fu::run_file_usage_expanded,
        build: fu::build_file_usage_expanded,
    },
    TargetSpec {
        name: "global_net_2d_map_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net,
    },
    TargetSpec {
        name: "global_net_2d_map_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net_hover,
        build: net::build_global_net,
    },
    TargetSpec {
        name: "global_net_discord_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_discord,
    },
    TargetSpec {
        name: "global_net_3d_globe_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_3d,
    },
    TargetSpec {
        name: "global_net_3d_globe_rotated_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_3d_rotated,
    },
    TargetSpec {
        name: "global_net_3d_globe_polar_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_3d_polar,
    },
    // NM3: the globe at the task's max zoom (2.5×) over the City-DB
    // showcase — the US-metros zoom verification shot.
    TargetSpec {
        name: "global_net_3d_globe_zoomed_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_3d_zoomed,
    },
    TargetSpec {
        name: "global_net_3d_globe_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net_3d_hover,
        build: net::build_global_net_3d,
    },
    TargetSpec {
        name: "global_net_offline_download_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_offline,
    },
    TargetSpec {
        name: "global_net_city_2d_map_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_city,
    },
    TargetSpec {
        name: "global_net_city_3d_globe_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_city_3d,
    },
    TargetSpec {
        name: "global_net_city_2d_map_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net_city_hover,
        build: net::build_global_net_city,
    },
    TargetSpec {
        name: "w2_dense_2d_map_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_dense,
    },
    TargetSpec {
        name: "w2_dense_2d_map_bay_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_dense_map_bay_hover,
        build: net::build_global_net_dense,
    },
    TargetSpec {
        name: "w2_dense_2d_map_eu_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_dense_map_eu_hover,
        build: net::build_global_net_dense,
    },
    TargetSpec {
        name: "w2_dense_3d_globe_1280x760",
        size: [1280.0, 760.0],
        run: net::run_global_net,
        build: net::build_global_net_dense_3d,
    },
    TargetSpec {
        name: "w2_dense_3d_globe_hover_1280x760",
        size: [1280.0, 760.0],
        run: net::run_dense_3d_hover,
        build: net::build_global_net_dense_3d,
    },
    TargetSpec {
        name: "dashboard_1440x900_embedded_global_net",
        size: [1440.0, 900.0],
        run: net::run_dashboard_global_net,
        build: build_production,
    },
    TargetSpec {
        name: "global_net_embedded_640x260",
        size: [640.0, 260.0],
        run: net::run_global_net,
        build: net::build_global_net_embedded,
    },
    TargetSpec {
        name: "net_hub_global_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_global,
    },
    TargetSpec {
        name: "net_hub_ports_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_ports,
    },
    TargetSpec {
        name: "net_hub_ports_busy_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_ports_busy,
    },
    TargetSpec {
        name: "net_hub_global_scrolled_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub_scrolled,
        build: hub::build_net_hub_global,
    },
    TargetSpec {
        name: "net_hub_ports_busy_scrolled_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub_ports_scrolled,
        build: hub::build_net_hub_ports_busy,
    },
    TargetSpec {
        name: "net_hub_diag_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_diag,
    },
    TargetSpec {
        name: "net_hub_wifi_1280x760",
        size: [1280.0, 760.0],
        run: hub::run_net_hub,
        build: hub::build_net_hub_wifi,
    },
    // W1b (Round 4 Option C): the unified title bar at both anchor sizes —
    // the quiet state (dim 0), the firing grammar under a warn-seeded and a
    // crit-seeded engine (the bar's state is count-driven; the severity
    // ladder lives in the drawer) and the drawer-open dropdown.
    TargetSpec {
        name: "t9_calm_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_t9_calm,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_warn_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_t9_warn,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_crit_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_t9_crit,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_drawer_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_t9_drawer_1440,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_calm_hdmi1_2560x733",
        size: [2560.0, 733.0],
        run: al4::run_t9_calm,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_warn_hdmi1_2560x733",
        size: [2560.0, 733.0],
        run: al4::run_t9_warn,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_crit_hdmi1_2560x733",
        size: [2560.0, 733.0],
        run: al4::run_t9_crit,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "t9_drawer_hdmi1_2560x733",
        size: [2560.0, 733.0],
        run: al4::run_t9_drawer_2560,
        build: al4::build_title_bar_on,
    },
    // The hostname-title target: the SysInfo shell opened through the real
    // left-title click (the bar's `user@hostname` title interaction).
    TargetSpec {
        name: "titlebar_hostname_sysinfo_1440x900",
        size: [1440.0, 900.0],
        run: al4::run_titlebar_hostname_sysinfo,
        build: al4::build_title_bar_on,
    },
    TargetSpec {
        name: "final_1440x900",
        size: [1440.0, 900.0],
        run: fi1::run_final,
        build: fi1::build_final,
    },
    TargetSpec {
        name: "final_2560x733",
        size: [2560.0, 733.0],
        run: fi1::run_final,
        build: fi1::build_final,
    },
    TargetSpec {
        name: "dashboard_standard",
        size: [1440.0, 900.0],
        run: gpu_strip::run_live_dashboard,
        build: gpu_strip::build_live_dashboard,
    },
    TargetSpec {
        name: "dashboard_ultrawide_gpu",
        size: [2560.0, 733.0],
        run: gpu_strip::run_live_dashboard,
        build: gpu_strip::build_live_dashboard,
    },
    TargetSpec {
        name: "gpu_strip_v1_live",
        size: [520.0, 120.0],
        run: gpu_strip::run_gpu_strip,
        build: gpu_strip::build_gpu_strip_live,
    },
    TargetSpec {
        name: "gpu_strip_v1_degraded",
        size: [520.0, 120.0],
        run: gpu_strip::run_gpu_strip,
        build: gpu_strip::build_gpu_strip_degraded,
    },
    // T3: the four dotflow review aspect ratios — the production dashboard
    // over the pre-seeded mock provider (the lane-height before/after shots).
    TargetSpec {
        name: "net_dotflow_standard_1440x900",
        size: [1440.0, 900.0],
        run: t3::run_t3_dashboard,
        build: build_production,
    },
    TargetSpec {
        name: "net_dotflow_ultrawide_2560x733",
        size: [2560.0, 733.0],
        run: t3::run_t3_dashboard,
        build: build_production,
    },
    TargetSpec {
        name: "net_dotflow_compact_1280x720",
        size: [1280.0, 720.0],
        run: t3::run_t3_dashboard,
        build: build_production,
    },
    TargetSpec {
        name: "net_dotflow_portrait_900x1440",
        size: [900.0, 1440.0],
        run: t3::run_t3_dashboard,
        build: build_production,
    },
];
