//! QW8b/N4 unit tests: the tally band's drop-guard `+N` overflow chip —
//! split out of `tests.rs` for the workspace line budget.

use eframe::egui::{pos2, vec2, Rect};

/// QW8b/N4: the tally band's edge never silently drops a chip — the dropped
/// tail gets a `+N` chip in the same frame grammar (the drop-guard
/// announcement every sibling overflow uses: `+N MORE ROWS` and friends).
#[test]
fn tally_band_announces_overflow_with_a_plus_n_chip() {
    let ctx = eframe::egui::Context::default();
    ctx.set_fonts(crate::theme::font_definitions());
    // A band too narrow for the caption + 12 chips.
    let band = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, super::TALLY_H));
    let tally: Vec<(String, usize)> = (0..12).map(|i| (format!("C{i}"), 1)).collect();
    let mut output = ctx.run_ui(
        eframe::egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 760.0))),
            ..Default::default()
        },
        |ui| super::bands::paint_tally_band(ui, band, &tally, false),
    );
    output.textures_delta.clear();
    let texts: Vec<&str> = output
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            eframe::egui::epaint::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    let plus = texts
        .iter()
        .find(|t| t.starts_with('+'))
        .copied()
        .expect("the dropped chips must be announced with a +N chip");
    let announced: usize = plus.trim_start_matches('+').parse().expect("+N label");
    let drawn = texts
        .iter()
        .filter(|t| t.starts_with('C') && t[1..].chars().all(|c| c.is_ascii_digit()))
        .count();
    assert_eq!(
        drawn + announced,
        tally.len(),
        "the band carries every chip, drawn or announced"
    );
    assert!(drawn > 0 && announced > 0, "the band really overflowed");
}
