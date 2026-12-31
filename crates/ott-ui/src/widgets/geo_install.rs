//! PA10: the GeoIP DB one-click install grammar, shared by the Global
//! Network `GEO-OFFLINE` empty state and the Settings `GEOIP DATABASE` row.
//!
//! The module splits into **pure state→text mapping** ([`GeoDbView`]
//! methods, no egui), a **measure-then-layout seam** ([`lens_stack`] — the
//! painter and the click tests share it) and the **lens empty-state
//! painter** ([`paint_lens_offline`]); the Settings row paints its own
//! D3-grammar row on top of the same text mapping (the two surfaces share
//! vocabulary, not chrome).
//!
//! Design discipline: sharp 0px corners, monochrome inks (`#5C5C5C` frame,
//! `#FFFFFF` action text, `#9A9A9A` live/progress, `#5C5C5C` disabled),
//! `#c40606` never fires (a failed download is an honest degrade, not a
//! critical state — the Global Network contract).

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ott_core::DownloadStatus;

use crate::{
    theme,
    widgets::{global_network::label_node, processes},
};

/// The lens empty-state button label (task-verbatim).
pub const LENS_BUTTON_LABEL: &str = "DOWNLOAD GEOIP DB";
/// The attribution caption under the lens button (T6a: the download target
/// is the DB-IP Lite City file, ~25 MB gzipped; the full CC BY 4.0 credit
/// line lands with T6b).
pub const DB_IP_CAPTION: &str = "DB-IP Lite City · ∼60 MB · CC BY 4.0";
/// Button height (the sharp action grammar).
pub const BTN_H: f32 = 24.0;
/// Button side padding.
pub const BTN_PAD_X: f32 = 14.0;
/// Progress bar height (the thin sharp track).
pub const BAR_H: f32 = 3.0;
/// Gap between the stacked lens lines.
pub const STACK_GAP: f32 = 8.0;
/// Gap between the progress bar and its caption line.
pub const BAR_GAP: f32 = 5.0;
/// Micro line height (the stacked text rows).
pub const LINE_H: f32 = 10.0;

/// A surface action routed back to the app layer (the app starts the
/// downloader; the widget stays IO-free).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeoAction {
    /// The download trigger fired (button click).
    Download,
}

/// The install view the app hands the surfaces each frame: the drop-dir
/// truth (installed file name) + the downloader lifecycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoDbView {
    /// The installed DB file name in the drop dir (`None` = not installed).
    pub installed: Option<String>,
    /// The downloader lifecycle state.
    pub status: DownloadStatus,
}

impl Default for GeoDbView {
    fn default() -> Self {
        Self {
            installed: None,
            status: DownloadStatus::Idle,
        }
    }
}

impl GeoDbView {
    /// `true` while a download/verify run is in flight (the button dims
    /// and stops routing clicks).
    pub fn busy(&self) -> bool {
        matches!(
            self.status,
            DownloadStatus::Downloading { .. } | DownloadStatus::Verifying
        )
    }

    /// The Settings row button label: `UPDATE` once a DB is installed
    /// (the re-download path), `DOWNLOAD` otherwise.
    pub fn settings_button_label(&self) -> &'static str {
        if self.installed.is_some() {
            "UPDATE"
        } else {
            "DOWNLOAD"
        }
    }

    /// The live progress line (the lens status slot): `DOWNLOADING ·
    /// 2.1 / 4.0 MB` while streaming, `VERIFYING DATABASE` while the
    /// verify gate runs; `None` when nothing is in flight.
    pub fn progress_line(&self) -> Option<String> {
        match &self.status {
            DownloadStatus::Downloading { bytes, total } => Some(download_text(*bytes, *total)),
            DownloadStatus::Verifying => Some("VERIFYING DATABASE".to_owned()),
            _ => None,
        }
    }

    /// The honest failure message (`Failed` only; `None` otherwise). The
    /// downloader's messages are UI-ready (PA9 contract).
    pub fn error_line(&self) -> Option<&str> {
        match &self.status {
            DownloadStatus::Failed(msg) => Some(msg),
            _ => None,
        }
    }

    /// The Settings row status text: `NOT INSTALLED` / `LOADED ·
    /// <filename>` / the progress line / `FAILED · <message>`.
    pub fn status_line(&self) -> String {
        match &self.status {
            DownloadStatus::Downloading { bytes, total } => download_text(*bytes, *total),
            DownloadStatus::Verifying => "VERIFYING DATABASE".to_owned(),
            DownloadStatus::Failed(msg) => format!("FAILED · {msg}"),
            _ => match &self.installed {
                Some(name) => format!("LOADED · {name}"),
                None => "NOT INSTALLED".to_owned(),
            },
        }
    }
}

/// The streaming progress text (`DOWNLOADING · 2.1 / 4.0 MB`, or the
/// bytes-only form while the server announced no `content-length`).
fn download_text(bytes: u64, total: Option<u64>) -> String {
    match total {
        Some(total) => format!("DOWNLOADING · {} / {} MB", mib(bytes), mib(total)),
        None => format!("DOWNLOADING · {} MB", mib(bytes)),
    }
}

/// Bytes → megabytes with one decimal (the ~4 MB file reads `4.0`).
fn mib(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_048_576.0)
}

/// The resolved lens empty-state stack geometry (measure-then-layout, the
/// `embedded_layout` idiom): every anchor the painter consumes, so the
/// painter stays dumb and the click tests share the exact rects.
#[derive(Debug, Clone, PartialEq)]
pub struct LensStack {
    /// `CENTER_CENTER` anchor of the `GEO DB NOT LOADED` headline.
    pub headline: Pos2,
    /// The `[DOWNLOAD GEOIP DB]` button rect.
    pub button: Rect,
    /// `CENTER_CENTER` anchor of the attribution caption.
    pub caption: Pos2,
    /// The progress bar rect (`None` = no bar: unknown total, verifying
    /// or an honest failure line).
    pub bar: Option<Rect>,
    /// `CENTER_CENTER` anchor of the progress line (`None` = idle/ready).
    pub progress: Option<Pos2>,
    /// `CENTER_CENTER` anchor of the failure line (`None` = no failure).
    pub error: Option<Pos2>,
}

/// Pure stack layout centered in `body`: headline → button → caption →
/// (progress bar + line | failure line).
pub fn lens_stack(ctx: &egui::Context, body: Rect, view: &GeoDbView) -> LensStack {
    let btn_w =
        processes::measure(ctx, theme::exo(theme::TAG_SIZE), LENS_BUTTON_LABEL) + 2.0 * BTN_PAD_X;
    let status_h = match view.status {
        DownloadStatus::Downloading { total: Some(_), .. } => BAR_H + BAR_GAP + LINE_H,
        DownloadStatus::Downloading { .. }
        | DownloadStatus::Verifying
        | DownloadStatus::Failed(_) => LINE_H,
        _ => 0.0,
    };
    let total_h = LINE_H
        + STACK_GAP
        + BTN_H
        + STACK_GAP
        + LINE_H
        + if status_h > 0.0 {
            STACK_GAP + status_h
        } else {
            0.0
        };
    let mut y = body.center().y - total_h / 2.0;
    let cx = body.center().x;
    let headline = Pos2::new(cx, y + LINE_H / 2.0);
    y += LINE_H + STACK_GAP;
    let button = Rect::from_min_size(Pos2::new(cx - btn_w / 2.0, y), Vec2::new(btn_w, BTN_H));
    y += BTN_H + STACK_GAP;
    let caption = Pos2::new(cx, y + LINE_H / 2.0);
    y += LINE_H;
    let (bar, progress, error) = match view.status {
        DownloadStatus::Downloading { total: Some(_), .. } => {
            let bar = Rect::from_min_size(
                Pos2::new(button.min.x, y + STACK_GAP),
                Vec2::new(btn_w, BAR_H),
            );
            let line = Pos2::new(cx, bar.max.y + BAR_GAP + LINE_H / 2.0);
            (Some(bar), Some(line), None)
        }
        DownloadStatus::Downloading { .. } | DownloadStatus::Verifying => {
            let line = Pos2::new(cx, y + STACK_GAP + LINE_H / 2.0);
            (None, Some(line), None)
        }
        DownloadStatus::Failed(_) => {
            let line = Pos2::new(cx, y + STACK_GAP + LINE_H / 2.0);
            (None, None, Some(line))
        }
        _ => (None, None, None),
    };
    LensStack {
        headline,
        button,
        caption,
        bar,
        progress,
        error,
    }
}

/// Paints the `GEO-OFFLINE` lens empty state centered in `body` over the
/// [`lens_stack`] geometry. Returns [`GeoAction::Download`] when the
/// enabled button was clicked this frame.
pub fn paint_lens_offline(ui: &mut egui::Ui, body: Rect, view: &GeoDbView) -> Option<GeoAction> {
    let ctx = ui.ctx().clone();
    let stack = lens_stack(&ctx, body, view);
    let headline = super::global_network::embedded::GEO_NOTE;

    // Button: hit allocation first (a busy button allocates no click
    // area — the disabled-control contract); the painter borrow follows.
    let enabled = !view.busy();
    let allocated = enabled.then(|| {
        ui.allocate_rect(stack.button, Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    let resp = allocated.as_ref();
    let painter = ui.painter();

    // Headline + caption (the embedded lens shares the headline vocabulary).
    label_node(&ctx, headline);
    painter.text(
        stack.headline,
        Align2::CENTER_CENTER,
        headline,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );
    label_node(&ctx, DB_IP_CAPTION);
    painter.text(
        stack.caption,
        Align2::CENTER_CENTER,
        DB_IP_CAPTION,
        theme::exo(theme::MICRO_SIZE),
        theme::INK_DIM,
    );

    // Button: 1px sharp frame, white action text; hover wash; busy dims.
    let frame = if enabled {
        theme::INK_DIM
    } else {
        theme::GUIDE_SECONDARY
    };
    let ink = if enabled {
        theme::PRIMARY
    } else {
        theme::INK_DIM
    };
    if resp.is_some_and(|r| r.hovered()) {
        painter.rect_filled(
            stack.button,
            theme::RADIUS_SHARP,
            processes::over(theme::BG, 0.1),
        );
    }
    painter.rect_stroke(
        stack.button,
        theme::RADIUS_SHARP,
        Stroke::new(1.0, frame),
        StrokeKind::Middle,
    );
    label_node(&ctx, LENS_BUTTON_LABEL);
    painter.text(
        stack.button.center(),
        Align2::CENTER_CENTER,
        LENS_BUTTON_LABEL,
        theme::exo(theme::TAG_SIZE),
        ink,
    );
    let clicked = resp.is_some_and(|r| r.clicked());
    paint_status_slot(&ctx, painter, &stack, view, body);
    clicked.then_some(GeoAction::Download)
}

/// The status slot under the caption: the live progress (bar + line) while
/// in flight, or the honest failure line — never both, never red (the
/// Global Network contract: a failed download is an honest degrade).
fn paint_status_slot(
    ctx: &egui::Context,
    painter: &egui::Painter,
    stack: &LensStack,
    view: &GeoDbView,
    body: Rect,
) {
    if let Some(bar) = stack.bar {
        if let DownloadStatus::Downloading {
            bytes,
            total: Some(total),
        } = view.status
        {
            let frac = (bytes as f32 / total.max(1) as f32).clamp(0.0, 1.0);
            painter.rect_filled(bar, 0.0, theme::GUIDE_SECONDARY);
            painter.rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, BAR_H)),
                0.0,
                theme::PRIMARY,
            );
        }
    }
    if let Some(line) = view.progress_line() {
        if let Some(anchor) = stack.progress {
            label_node(ctx, &line);
            painter.text(
                anchor,
                Align2::CENTER_CENTER,
                line,
                theme::exo(theme::MICRO_SIZE),
                theme::INK_SUB,
            );
        }
    } else if let (Some(msg), Some(anchor)) = (view.error_line(), stack.error) {
        let font = theme::exo(theme::MICRO_SIZE);
        let shown = processes::truncate(ctx, &font, msg, (body.width() - 24.0).max(40.0));
        label_node(ctx, &shown);
        painter.text(anchor, Align2::CENTER_CENTER, shown, font, theme::INK_SUB);
    }
}

#[cfg(test)]
mod tests;
