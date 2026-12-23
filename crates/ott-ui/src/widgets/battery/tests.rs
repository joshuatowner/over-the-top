//! BA3 unit tests: the header resolvers (identity / AC / rate / ETA /
//! health / chip, including the `<LOW_SOC_PCT` red boundary and the
//! smoothed-history precedence), the measure-then-paint layout drop guards,
//! the bolt tessellation and the headless paint contracts (E06 §4 strict
//! zero-gap collapse + the red-only-on-LOW discipline).

use super::*;
use ott_core::{BatteryHistory, BatteryHistorySample, BatteryProvider, MockBatteryProvider};

/// One of the three deterministic r2 mock states (BA1).
fn mock(provider: MockBatteryProvider) -> BatterySnapshot {
    let mut provider = provider;
    provider.sample_battery().expect("mock seam")
}

fn discharging() -> BatterySnapshot {
    mock(MockBatteryProvider::discharging())
}
fn charging() -> BatterySnapshot {
    mock(MockBatteryProvider::charging())
}
fn low() -> BatterySnapshot {
    mock(MockBatteryProvider::low())
}

/// A context with the HUD fonts installed (the galley-measure contract).
fn test_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::font_definitions());
    ctx
}

fn band_rect(width: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, Vec2::new(width, HEADER_BAND_H))
}

/// Identity strip + AC indicator: the state word rides the identity label,
/// the AC indicator hides when the driver reports no usable state.
#[test]
fn identity_and_ac_labels_track_the_state() {
    let d = discharging();
    assert_eq!(identity_label(&d), "BATTERY / DISCHARGING");
    assert_eq!(ac_label(&d), Some("AC OFF"));
    let c = charging();
    assert_eq!(identity_label(&c), "BATTERY / CHARGING");
    assert_eq!(ac_label(&c), Some("AC ON"));
    let full = BatterySnapshot {
        state: BatteryState::Full,
        ..d.clone()
    };
    assert_eq!(identity_label(&full), "BATTERY / FULL");
    assert_eq!(ac_label(&full), Some("AC ON"));
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        power_w: None,
        time_to_empty_s: None,
        time_to_full_s: None,
        ..d.clone()
    };
    assert_eq!(identity_label(&unknown), "BATTERY / UNKNOWN");
    assert_eq!(ac_label(&unknown), None, "no honest AC source → hidden");
}

/// Rate readout: the r2 signed grammar (`DIS -14.2 W` / `CHG +34.0 W`);
/// without a power source the slot hides (never a blank).
#[test]
fn rate_readout_matches_the_r2_grammar() {
    assert_eq!(
        rate_readout(&discharging(), None).as_deref(),
        Some("DIS -14.2 W")
    );
    assert_eq!(
        rate_readout(&charging(), None).as_deref(),
        Some("CHG +34.0 W")
    );
    let rest = BatterySnapshot {
        power_w: None,
        ..discharging()
    };
    assert_eq!(rate_readout(&rest, None), None);
}

/// E06 §3: the header shows the EWMA-smoothed history power, not the raw
/// jittery driver value (a constant −10.0 W series settles at −10.0).
#[test]
fn rate_prefers_the_smoothed_history() {
    let mut history = BatteryHistory::new();
    for i in 0..10 {
        history.push(BatteryHistorySample {
            ts_s: i * 60,
            soc_pct: 46,
            power_w: Some(-10.0),
            plugged: false,
        });
    }
    assert_eq!(
        rate_readout(&discharging(), Some(&history)).as_deref(),
        Some("DIS -10.0 W")
    );
}

/// ETA readout: `ETA 3h 05m` discharging, `FULL IN 1h 42m` charging,
/// sub-hour `38m`; hidden at rest and without a source.
#[test]
fn eta_readout_matches_the_r2_grammar() {
    assert_eq!(
        eta_readout(&discharging(), None).as_deref(),
        Some("ETA 3h 05m")
    );
    assert_eq!(
        eta_readout(&charging(), None).as_deref(),
        Some("FULL IN 1h 42m")
    );
    assert_eq!(eta_readout(&low(), None).as_deref(), Some("ETA 38m"));
    let full = BatterySnapshot {
        state: BatteryState::Full,
        ..discharging()
    };
    assert_eq!(eta_readout(&full, None), None);
    let no_eta = BatterySnapshot {
        time_to_empty_s: None,
        ..discharging()
    };
    assert_eq!(eta_readout(&no_eta, None), None);
}

/// E06 §3: the ETA prefers the BA2 least-squares slope estimate over the
/// raw driver `time_to_empty_now` — a steady 1 %/2 min drain anchored at
/// 45 % smooths to 1h 30m, distinct from the raw 3h 05m.
#[test]
fn eta_prefers_the_smoothed_history() {
    let mut history = BatteryHistory::new();
    for i in 0..6 {
        history.push(BatteryHistorySample {
            ts_s: i * 120,
            soc_pct: 50 - i as u8,
            power_w: Some(-14.0),
            plugged: false,
        });
    }
    assert_eq!(
        eta_readout(&discharging(), Some(&history)).as_deref(),
        Some("ETA 1h 30m")
    );
}

/// Health readout: `HEALTH 94%`; hidden without a design capacity.
#[test]
fn health_readout_hides_without_a_source() {
    assert_eq!(
        health_readout(&discharging()).as_deref(),
        Some("HEALTH 94%")
    );
    let bare = BatterySnapshot {
        health_pct: None,
        ..discharging()
    };
    assert_eq!(health_readout(&bare), None);
}

/// State chip: every state resolves to its label + P0.1 tone, `LOW` fires
/// the `#c40606` Critical strictly below [`LOW_SOC_PCT`] and wins over the
/// charge state, `FULL`/`UNKNOWN` degrade to Quiet.
#[test]
fn state_chip_covers_every_state_with_red_only_below_15() {
    assert_eq!(
        state_chip(&discharging()),
        ("DIS".to_owned(), ChipTone::Live)
    );
    assert_eq!(state_chip(&charging()), ("CHG".to_owned(), ChipTone::Live));
    assert_eq!(state_chip(&low()), ("LOW".to_owned(), ChipTone::Critical));
    // Boundary: LOW fires strictly below LOW_SOC_PCT (15).
    let at_15 = BatterySnapshot {
        soc_pct: LOW_SOC_PCT,
        ..discharging()
    };
    assert_eq!(state_chip(&at_15).0, "DIS");
    let at_14 = BatterySnapshot {
        soc_pct: LOW_SOC_PCT - 1,
        ..discharging()
    };
    assert_eq!(state_chip(&at_14), ("LOW".to_owned(), ChipTone::Critical));
    // Charging at low SoC still announces LOW (critical wins over state).
    let charging_low = BatterySnapshot {
        soc_pct: 12,
        state: BatteryState::Charging,
        ..charging()
    };
    assert_eq!(
        state_chip(&charging_low),
        ("LOW".to_owned(), ChipTone::Critical)
    );
    let full = BatterySnapshot {
        state: BatteryState::Full,
        ..discharging()
    };
    assert_eq!(state_chip(&full), ("FULL".to_owned(), ChipTone::Quiet));
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        ..discharging()
    };
    assert_eq!(
        state_chip(&unknown),
        ("UNKNOWN".to_owned(), ChipTone::Quiet)
    );
}

/// The bolt tints white only while charging (the r2 white-bolt convention);
/// it never carries red.
#[test]
fn bolt_color_is_state_tinted_and_never_red() {
    assert_eq!(bolt_color(&charging()), theme::PRIMARY);
    assert_eq!(bolt_color(&discharging()), theme::INK_DIM);
    assert_eq!(bolt_color(&low()), theme::INK_DIM);
    assert_ne!(bolt_color(&charging()), theme::ERROR);
    assert_ne!(bolt_color(&discharging()), theme::ERROR);
}

/// The bolt tessellation: five non-degenerate triangles covering every
/// vertex of the r2 path (the fan root + blade-quad split contract).
#[test]
fn bolt_triangulation_covers_the_path() {
    let mut used = [false; 7];
    for tri in BOLT_TRIS {
        let [a, b, c] = tri.map(|v| {
            assert!(v < BOLT_VERTS.len(), "vertex index out of range");
            used[v] = true;
            BOLT_VERTS[v]
        });
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        assert!(cross.abs() > 1e-6, "degenerate triangle {tri:?}");
    }
    assert!(used.iter().all(|&u| u), "every bolt vertex is used");
    assert_eq!(BOLT_TRIS.len(), 5);
}

/// The reference 420px card paints every element with strict left-to-right
/// non-overlap (the measure-then-paint contract).
#[test]
fn layout_at_reference_width_paints_every_element() {
    let ctx = test_ctx();
    let rect = band_rect(420.0);
    let snap = discharging();
    let layout = header_layout(&ctx, rect, &snap, None);
    assert!(layout.rate.is_some() && layout.ac.is_some() && layout.eta.is_some());
    assert!(layout.chip.is_some() && layout.health.is_some());

    let identity_w =
        processes::measure(&ctx, theme::exo(theme::MICRO_SIZE), &identity_label(&snap));
    let rate_w = processes::measure(&ctx, theme::exo_medium(theme::TAG_SIZE), "DIS -14.2 W");
    let ac_w = processes::measure(&ctx, theme::exo(theme::CAP_SIZE), "AC OFF");
    let hero_w = processes::measure(&ctx, theme::exo_bold(theme::HERO_SIZE), "46%");
    let eta_w = processes::measure(&ctx, theme::exo(theme::MICRO_SIZE), "ETA 3h 05m");
    let health_w = processes::measure(&ctx, theme::exo(theme::CAP_SIZE), "HEALTH 94%");

    // Identity row: bolt+label, then AC, then rate — left to right.
    let ac = layout.ac.expect("AC anchor");
    assert!(
        ac.x - ac_w >= layout.identity.x + identity_w,
        "AC collides with the identity label"
    );
    assert!(
        ac.x <= rect.max.x - PAD_X - rate_w,
        "AC collides with the rate readout"
    );
    // Hero row: hero, ETA, chip, HEALTH — left to right with clear gaps.
    let eta = layout.eta.expect("ETA anchor");
    assert!(eta.x >= layout.soc.x + hero_w, "ETA collides with the hero");
    let chip = layout.chip.expect("chip rect");
    assert!(chip.min.x >= eta.x + eta_w, "chip collides with the ETA");
    assert!(
        chip.max.x <= rect.max.x - PAD_X - health_w,
        "chip collides with HEALTH"
    );
    // Both rows sit inside the band.
    assert!(chip.min.y >= 0.0 && chip.max.y <= HEADER_BAND_H);
}

/// Every anchor is rect-relative: the widget lands wherever BA5's var_c
/// slot puts it on the lattice, never pinned to y=0.
#[test]
fn layout_anchors_follow_the_rect_offset() {
    let ctx = test_ctx();
    let shift = Vec2::new(7.0, 200.0);
    let rect = Rect::from_min_size(Pos2::new(7.0, 200.0), Vec2::new(420.0, HEADER_BAND_H));
    let layout = header_layout(&ctx, rect, &discharging(), None);
    let origin = header_layout(&ctx, band_rect(420.0), &discharging(), None);
    assert_eq!(layout.soc, origin.soc + shift);
    assert_eq!(layout.identity, origin.identity + shift);
    assert_eq!(layout.rate, origin.rate.map(|p| p + shift));
    assert_eq!(layout.ac, origin.ac.map(|p| p + shift));
    assert_eq!(layout.eta, origin.eta.map(|p| p + shift));
    assert_eq!(layout.chip, origin.chip.map(|r| r.translate(shift)));
    assert_eq!(layout.health, origin.health.map(|p| p + shift));
}

/// Narrow-rect drop guards: the ETA + chip drop cleanly when the hero row
/// runs out of room, the AC indicator drops beside the crowded identity
/// label, and the tier-1 reads (SoC hero, live rate, HEALTH) survive.
#[test]
fn narrow_rect_drops_the_optional_reads_cleanly() {
    let ctx = test_ctx();
    let layout = header_layout(&ctx, band_rect(120.0), &discharging(), None);
    assert!(layout.eta.is_none(), "ETA drops when the room runs out");
    assert!(
        layout.chip.is_none(),
        "the chip drops when the room runs out"
    );
    assert!(layout.ac.is_none(), "AC drops beside the identity label");
    assert!(
        layout.rate.is_some() && layout.health.is_some(),
        "tier-1 reads survive"
    );
    assert_eq!(layout.soc, Pos2::new(PAD_X, HERO_CY));
}

/// Unknown state: the AC indicator and rate hide (no honest source) while
/// the hero, the quiet UNKNOWN chip and HEALTH still paint.
#[test]
fn unknown_state_hides_ac_and_rate() {
    let ctx = test_ctx();
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        power_w: None,
        time_to_empty_s: None,
        time_to_full_s: None,
        ..discharging()
    };
    let layout = header_layout(&ctx, band_rect(420.0), &unknown, None);
    assert!(layout.ac.is_none() && layout.rate.is_none() && layout.eta.is_none());
    assert!(layout.chip.is_some() && layout.health.is_some());
}

/// One headless paint frame of `input` into `rect`; returns the full output
/// (textures delta dropped — the headless contract).
fn paint_frame(input: Option<BatteryHeader<'_>>, rect: Rect) -> egui::FullOutput {
    let ctx = test_ctx();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        },
        |ui| {
            let painter = ui.painter_at(rect);
            paint(ui.ctx(), &painter, rect, input);
        },
    );
    output.textures_delta.clear();
    output
}

/// Every fill/stroke color among the painted path + rect shapes (the red
/// discipline scanner — text inks are pinned by the resolver tests).
fn shape_colors(output: &egui::FullOutput) -> Vec<Color32> {
    let mut colors = Vec::new();
    for clipped in &output.shapes {
        match &clipped.shape {
            egui::epaint::Shape::Path(p) => {
                colors.push(p.fill);
                if let egui::epaint::ColorMode::Solid(c) = &p.stroke.color {
                    colors.push(*c);
                }
            }
            egui::epaint::Shape::Rect(r) => {
                colors.push(r.fill);
                colors.push(r.stroke.color);
            }
            _ => {}
        }
    }
    colors
}

/// E06 §4: the `None` input is the hard zero-gap collapse — not one shape
/// paints (no frame, no border, no separator, no empty header).
#[test]
fn paint_none_is_a_strict_zero_gap() {
    let output = paint_frame(None, band_rect(420.0));
    assert!(
        output.shapes.is_empty(),
        "None must paint nothing, got {} shapes",
        output.shapes.len()
    );
}

/// Red discipline: the discharging and charging headers carry no `#c40606`
/// anywhere (the bolt tints white on charge; the chip stays Live).
#[test]
fn paint_chg_and_dis_carry_no_red() {
    let rect = band_rect(420.0);
    for snap in [discharging(), charging()] {
        let output = paint_frame(Some(BatteryHeader::new(&snap)), rect);
        assert!(!output.shapes.is_empty(), "the header must paint");
        assert!(
            !shape_colors(&output).contains(&theme::ERROR),
            "no red outside the LOW chip state"
        );
    }
}

/// The low state fires `#c40606` — and only on the chip (frame stroke +
/// LED fill); the hero, rate and bolt stay monochrome.
#[test]
fn paint_low_fires_red_on_the_chip_only() {
    let output = paint_frame(Some(BatteryHeader::new(&low())), band_rect(420.0));
    let reds = shape_colors(&output)
        .iter()
        .filter(|&&color| color == theme::ERROR)
        .count();
    assert_eq!(
        reds, 2,
        "exactly the chip frame stroke + LED square carry red"
    );
}
