//! BA3/U6 unit tests: the rail-stat resolver (the shared tag rule's live
//! status readout, including the honest drop grammar), the header resolvers
//! (rate / wattage / ETA / health / chip, the `<LOW_SOC_PCT` red boundary,
//! the smoothed-history precedence), the measure-then-paint layout drop
//! guards + the content-top rhythm, the bolt tessellation and the headless
//! paint contracts (E06 §4 strict zero-gap collapse + the red-only-on-LOW
//! discipline + the straddling rail).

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

/// U6: the rail stat — the live status readout cut into the shared tag
/// rule: `{soc}% · {AC} · {rate}` with the honest drop grammar (no AC
/// source hides the indicator, no power source hides the rate, a stat with
/// nothing but the SoC falls back to the state word).
#[test]
fn rail_stat_grammar_covers_every_state() {
    let d = discharging();
    assert_eq!(rail_stat(&d, None), "46% · AC OFF · DIS -14.2 W");
    let c = charging();
    assert_eq!(rail_stat(&c, None), "78% · AC ON · CHG +34.0 W");
    // Full on AC at rest: no measurable rate → the stat stops at AC.
    let full = BatterySnapshot {
        soc_pct: 100,
        power_w: None,
        state: BatteryState::Full,
        ..d.clone()
    };
    assert_eq!(rail_stat(&full, None), "100% · AC ON");
    // A source-less discharging pack: the rate hides, AC still reads.
    let rest = BatterySnapshot {
        power_w: None,
        ..d.clone()
    };
    assert_eq!(rail_stat(&rest, None), "46% · AC OFF");
    // Unknown: no honest AC source and no rate → the state word closes it.
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        power_w: None,
        time_to_empty_s: None,
        time_to_full_s: None,
        ..d.clone()
    };
    assert_eq!(rail_stat(&unknown, None), "46% · UNKNOWN");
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

/// FUP5: the hero-row wattage slot — the bare signed `-14.2 W` / `+34.0 W`
/// grammar (EWMA-smoothed like the rate readout, E06 §3); hidden without a source.
#[test]
fn wattage_readout_is_signed_and_hides_without_a_source() {
    let dis = wattage_readout(&discharging(), None);
    assert_eq!(dis.as_deref(), Some("-14.2 W"));
    let chg = wattage_readout(&charging(), None);
    assert_eq!(chg.as_deref(), Some("+34.0 W"));
    let rest = BatterySnapshot {
        power_w: None,
        ..discharging()
    };
    assert_eq!(wattage_readout(&rest, None), None);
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

/// State chip: every state resolves to its label + P0.1 tone — or `None` at
/// `Full` (FUP5: no badge at rest). `LOW` fires the `#c40606` Critical
/// strictly below [`LOW_SOC_PCT`] and wins over the charge state.
#[test]
fn state_chip_covers_every_state_with_red_only_below_15() {
    assert_eq!(state_chip(&discharging()).unwrap().0, "DIS");
    assert_eq!(state_chip(&discharging()).unwrap().1, ChipTone::Live);
    assert_eq!(state_chip(&charging()).unwrap().0, "CHG");
    assert_eq!(state_chip(&charging()).unwrap().1, ChipTone::Live);
    assert_eq!(state_chip(&low()).unwrap().0, "LOW");
    assert_eq!(state_chip(&low()).unwrap().1, ChipTone::Critical);
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        ..discharging()
    };
    assert_eq!(state_chip(&unknown).unwrap().0, "UNKNOWN");
    assert_eq!(state_chip(&unknown).unwrap().1, ChipTone::Quiet);
}

/// The LOW boundary (strictly below [`LOW_SOC_PCT`], critical wins over the
/// charge state) + FUP5: Full drops the chip — but LOW still fires below it.
#[test]
fn state_chip_low_boundary_and_the_full_drop() {
    let at_15 = BatterySnapshot {
        soc_pct: LOW_SOC_PCT,
        ..discharging()
    };
    assert_eq!(state_chip(&at_15).unwrap().0, "DIS");
    let at_14 = BatterySnapshot {
        soc_pct: LOW_SOC_PCT - 1,
        ..discharging()
    };
    assert_eq!(state_chip(&at_14).unwrap().0, "LOW");
    assert_eq!(state_chip(&at_14).unwrap().1, ChipTone::Critical);
    // Charging at low SoC still announces LOW (critical wins over state).
    let charging_low = BatterySnapshot {
        soc_pct: 12,
        state: BatteryState::Charging,
        ..charging()
    };
    assert_eq!(state_chip(&charging_low).unwrap().0, "LOW");
    assert_eq!(state_chip(&charging_low).unwrap().1, ChipTone::Critical);
    // FUP5: Full carries NO chip.
    let full = BatterySnapshot {
        state: BatteryState::Full,
        ..discharging()
    };
    assert_eq!(state_chip(&full), None, "Full drops the chip");
    let full_low = BatterySnapshot {
        soc_pct: 10,
        state: BatteryState::Full,
        ..charging()
    };
    assert_eq!(state_chip(&full_low).unwrap().0, "LOW");
    assert_eq!(state_chip(&full_low).unwrap().1, ChipTone::Critical);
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

/// The reference 420px card paints the hero row with strict left-to-right
/// non-overlap (the measure-then-paint contract), on the shared content-top
/// rhythm below the tag rule (U6).
#[test]
fn layout_at_reference_width_paints_every_element() {
    let ctx = test_ctx();
    let rect = band_rect(420.0);
    let snap = discharging();
    let layout = header_layout(&ctx, rect, &snap, None);
    assert!(layout.wattage.is_some() && layout.eta.is_some());
    assert!(layout.chip.is_some() && layout.health.is_some());

    let hero_w = processes::measure(&ctx, theme::exo_bold(theme::HERO_SIZE), "46%");
    let eta_w = processes::measure(&ctx, theme::exo(theme::MICRO_SIZE), "ETA 3h 05m");
    let health_w = processes::measure(&ctx, theme::exo(theme::CAP_SIZE), "HEALTH 94%");

    // The bolt hugs the left inset; the SoC hero rides clear of it.
    assert_eq!(layout.bolt, Pos2::new(PAD_X, HERO_CY - BOLT_H / 2.0));
    assert_eq!(layout.soc.x, PAD_X + BOLT_W + BOLT_GAP);
    // Hero row: hero, wattage, ETA, chip, HEALTH — clear gaps left to right.
    let watt = layout.wattage.expect("wattage anchor");
    let watt_w = processes::measure(&ctx, theme::exo(theme::MICRO_SIZE), "-14.2 W");
    assert!(
        watt.x >= layout.soc.x + hero_w,
        "wattage collides with the hero"
    );
    let eta = layout.eta.expect("ETA anchor");
    assert!(eta.x >= watt.x + watt_w, "ETA collides with the wattage");
    let chip = layout.chip.expect("chip rect");
    assert!(chip.min.x >= eta.x + eta_w, "chip collides with the ETA");
    assert!(
        chip.max.x <= rect.max.x - PAD_X - health_w,
        "chip collides with HEALTH"
    );
    // U6/T4: the hero row is the first content row — its centerline sits
    // [`framing::TITLE_CONTENT_GAP`] + the row half-height below the rail,
    // and the whole row stays inside the header band.
    assert_eq!(layout.soc.y, framing::content_top(rect) + 10.0);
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
    assert_eq!(layout.bolt, origin.bolt + shift);
    assert_eq!(layout.soc, origin.soc + shift);
    assert_eq!(layout.wattage, origin.wattage.map(|p| p + shift));
    assert_eq!(layout.eta, origin.eta.map(|p| p + shift));
    assert_eq!(layout.chip, origin.chip.map(|r| r.translate(shift)));
    assert_eq!(layout.health, origin.health.map(|p| p + shift));
}

/// Narrow-rect drop guards: the ETA + chip drop cleanly when the hero row
/// runs out of room, while the tier-1 reads (SoC hero + bolt, HEALTH)
/// survive.
#[test]
fn narrow_rect_drops_the_optional_reads_cleanly() {
    let ctx = test_ctx();
    let layout = header_layout(&ctx, band_rect(120.0), &discharging(), None);
    assert!(layout.wattage.is_none(), "wattage drops with the room");
    assert!(layout.eta.is_none(), "ETA drops when the room runs out");
    assert!(
        layout.chip.is_none(),
        "the chip drops when the room runs out"
    );
    assert!(layout.health.is_some(), "the HEALTH readout survives");
    assert_eq!(layout.soc, Pos2::new(PAD_X + BOLT_W + BOLT_GAP, HERO_CY));
}

/// Unknown state: the hero, the quiet UNKNOWN chip and HEALTH still paint
/// (the rail stat's degradation is pinned by the resolver test).
#[test]
fn unknown_state_keeps_the_hero_row() {
    let ctx = test_ctx();
    let unknown = BatterySnapshot {
        state: BatteryState::Unknown,
        power_w: None,
        time_to_empty_s: None,
        time_to_full_s: None,
        ..discharging()
    };
    let layout = header_layout(&ctx, band_rect(420.0), &unknown, None);
    assert!(layout.eta.is_none());
    assert!(
        layout.wattage.is_none(),
        "no power source hides the wattage"
    );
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

/// U6: the header rail straddles the rect top on the shared pixel snap —
/// the headless frame carries horizontal rule segments (edge stubs + the
/// middle span knocked clear of the texts) at `rect.min.y + 0.5`.
#[test]
fn paint_rail_straddles_the_snapped_rule_y() {
    let rect = band_rect(420.0);
    let output = paint_frame(Some(BatteryHeader::new(&discharging())), rect);
    let rule_y = rect.min.y.round() + 0.5;
    let mut rule_spans = 0;
    for clipped in &output.shapes {
        if let egui::epaint::Shape::LineSegment { points, .. } = &clipped.shape {
            if points[0].y == rule_y && points[1].y == rule_y && points[0].x != points[1].x {
                rule_spans += 1;
            }
        }
    }
    assert!(
        rule_spans >= 2,
        "the tag rule's stub + middle segments must paint at the snapped y, got {rule_spans}"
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

/// FUP5: the wattage slot paints on its layout anchor with a power source;
/// the Full-at-rest frame paints nothing there — both dropped slots stay clean.
#[test]
fn paint_wattage_slot_follows_the_power_source() {
    let rect = band_rect(420.0);
    let with_power = discharging();
    let layout = header_layout(&test_ctx(), rect, &with_power, None);
    let anchor = layout.wattage.expect("the wattage anchor");
    let paints_at = |o: &egui::FullOutput, x: f32| {
        o.shapes.iter().any(|c| {
            matches!(
                &c.shape,
                egui::epaint::Shape::Text(t) if (t.pos.x - x).abs() < 0.5
            )
        })
    };
    let some = paint_frame(Some(BatteryHeader::new(&with_power)), rect);
    assert!(paints_at(&some, anchor.x), "wattage paints on anchor");
    let full_rest = BatterySnapshot {
        soc_pct: 100,
        power_w: None,
        state: BatteryState::Full,
        ..discharging()
    };
    let none = paint_frame(Some(BatteryHeader::new(&full_rest)), rect);
    assert!(!paints_at(&none, anchor.x), "hides at Full rest");
}
