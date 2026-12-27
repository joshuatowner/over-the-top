//! T3: the dotflow vertical-space regression — the TX/RX lanes keep a
//! comfortable band at the four review aspect ratios (standard, ultra-wide,
//! compact, portrait) in both GPU states, and the standard regime's funding
//! rule keeps its contract: the disk band's Voronoi floor never starves the
//! instrument band below the comfort floor, and the band only yields the disk
//! when the reclaimed rows actually restore a comfortable dotflow.

use crate::layout::{active_panels, LayoutOptions, Panel};
use crate::widgets::network::{content_rect, lane_geometry, DOT_RADIUS, LANES};

/// T3: the minimum comfortable dotflow lane-band height in px. The widget's
/// grammar: 15 lane rows ride a `(band − 10)` guide span at a `span/16`
/// pitch; a 5px pitch (the 4px dot diameter + 1px of clearance) keeps every
/// dot strictly clear of its neighbours — 10 + 16·5 = 90px. The 1440×900
/// anchor seats 118px bands (~6.8px pitch); the old 3c/150px portrait strip
/// only reached 43px (~2.1px pitch, colliding dots).
const MIN_LANE_BAND_PX: f32 = 90.0;

/// The four T3 review aspect ratios: standard, ultra-wide, compact, portrait.
const VIEWPORTS: [(f32, f32); 4] = [
    (1440.0, 900.0),
    (2560.0, 733.0),
    (1280.0, 720.0),
    (900.0, 1440.0),
];

fn rects_at(w: f32, h: f32) -> Vec<(Panel, egui::Rect)> {
    active_panels(
        egui::vec2(w, h),
        LayoutOptions {
            gpu_enabled: true,
            ..Default::default()
        },
    )
}

/// T3: every review viewport seats the Network dotflow with comfortable
/// lanes — both bands clear the 90px floor, stay equal, and the lane pitch
/// clears the dot diameter.
#[test]
fn dotflow_lanes_keep_a_comfortable_height_at_every_review_aspect_ratio() {
    for (w, h) in VIEWPORTS {
        for gpu in [false, true] {
            let rects = active_panels(
                egui::vec2(w, h),
                LayoutOptions {
                    gpu_enabled: gpu,
                    ..Default::default()
                },
            );
            let (_, net) = rects
                .iter()
                .find(|(p, _)| *p == Panel::Network)
                .unwrap_or_else(|| panic!("{w}x{h} gpu={gpu}: the Network dotflow is missing"));
            let geo = lane_geometry(content_rect(*net));
            let pitch = (geo.up.height() - 10.0) / (LANES as f32 + 1.0);
            assert!(
                geo.up.height() >= MIN_LANE_BAND_PX,
                "{w}x{h} gpu={gpu}: the dotflow lanes only get {:?} — {:.1}px bands < {MIN_LANE_BAND_PX}px",
                net,
                geo.up.height()
            );
            assert!(
                (geo.up.height() - geo.down.height()).abs() < f32::EPSILON,
                "{w}x{h} gpu={gpu}: the TX/RX bands differ"
            );
            assert!(
                pitch > 2.0 * DOT_RADIUS,
                "{w}x{h} gpu={gpu}: the {pitch:.2}px lane pitch collides the 4px dots"
            );
        }
    }
}

/// T3: the standard funding contract — at the compact anchor the disk band's
/// 3c floor would starve the instrument band to 2c (the dotflow vanished), so
/// the disk band yields and the dotflow lands at the 5c comfort floor; at the
/// 900p anchor the band already clears the comfort floor, so the disk keeps
/// its 3c band. The portrait anchor keeps its disk band above the floor.
#[test]
fn standard_short_windows_yield_the_disk_band_to_the_dotflow() {
    // 1280×720 (24×13): the disk floor would starve the band to 2c, so the
    // disk yields and the reclaimed rows land the dotflow at its 5c comfort.
    let compact = rects_at(1280.0, 720.0);
    assert!(
        !compact.iter().any(|(p, _)| *p == Panel::Disk),
        "1280x720: the starved disk floor must yield to the dotflow"
    );
    let net = compact
        .iter()
        .find(|(p, _)| *p == Panel::Network)
        .expect("1280x720: the dotflow lands")
        .1;
    assert_eq!(net.height(), 250.0, "1280x720: the 5c comfort band");

    // 1440×900 (27×17): the band clears 5c with the disk floor in place.
    let standard = rects_at(1440.0, 900.0);
    assert!(
        standard.iter().any(|(p, _)| *p == Panel::Disk),
        "1440x900: the disk band keeps its floor"
    );
    assert_eq!(
        standard
            .iter()
            .find(|(p, _)| *p == Panel::Network)
            .expect("1440x900: the dotflow lands")
            .1
            .height(),
        300.0,
        "1440x900: the anchor band is unchanged"
    );

    // 900×1440 portrait (17×27): the 5c strip keeps the disk over its floor.
    let portrait = rects_at(900.0, 1440.0);
    assert!(
        portrait.iter().any(|(p, _)| *p == Panel::Disk),
        "900x1440: the portrait disk band keeps its floor"
    );
}
