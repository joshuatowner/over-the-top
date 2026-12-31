//! Authentic monochrome OS emblems (OI1 pack): nine pre-rasterized
//! 512×512 white-alpha PNG marks — the real simple-icons / devicons vector
//! logos (exact URLs, SPDX licenses and trademark notes in
//! `refactor/research/v3_polish/os_icons_v2/SOURCES.md`) — embedded with
//! `include_bytes!` and uploaded lazily per context as linear-filtered
//! `egui::TextureHandle`s. The white-alpha mask tints cleanly to
//! [`theme::PRIMARY`] at draw time: zero polygon geometry, zero feather
//! seams, and the anti-aliasing is baked once by librsvg at 512×512 —
//! 5.7× headroom over the 90px hero crest, 11.6× over the 44px identity
//! crest (razor-crisp on 2×/3×/4K displays, zero new crate dependencies).
//!
//! The old PA6 hand-coded fan/polygon silhouettes are retired: the real
//! marks are razor-sharp and instantly recognizable at every size (OI1
//! contact sheet: `os_icons_sheet_v2_1200x640.png`).

use eframe::egui::{self, ColorImage, Pos2, Rect, Vec2};

use crate::theme;

/// The nine OS emblems of the OI1 pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OsIcon {
    /// Arch Linux — the mountain "A".
    Arch,
    /// Ubuntu — the circle-of-friends.
    Ubuntu,
    /// Debian — the open swirl.
    Debian,
    /// Fedora — the f-in-circle.
    Fedora,
    /// NixOS — the snowflake propeller.
    Nixos,
    /// Generic Linux — Tux the penguin (the fallback emblem).
    Linux,
    /// macOS — the bitten apple.
    Macos,
    /// Windows — the four panes.
    Windows,
    /// FreeBSD — the Daemon Byte.
    FreeBSD,
}

impl OsIcon {
    /// Maps a real-world OS name to its emblem: case-insensitive substring
    /// match over the distro token (`Arch Linux`, `Ubuntu 24.04`,
    /// `Debian GNU/Linux`, `NixOS 24.05`, `macOS 14.5`, …); anything else —
    /// including the mock's `Ott Linux` — falls back to the generic Tux.
    pub fn from_os_name(os: &str) -> Self {
        let o = os.to_lowercase();
        if o.contains("arch") {
            Self::Arch
        } else if o.contains("ubuntu") {
            Self::Ubuntu
        } else if o.contains("debian") {
            Self::Debian
        } else if o.contains("fedora") {
            Self::Fedora
        } else if o.contains("nixos") || o.contains("nix ") {
            Self::Nixos
        } else if o.contains("macos")
            || o.contains("mac os")
            || o.contains("osx")
            || o.contains("darwin")
        {
            Self::Macos
        } else if o.contains("windows") {
            Self::Windows
        } else if o.contains("freebsd") {
            Self::FreeBSD
        } else {
            Self::Linux
        }
    }

    /// The embedded 512×512 white-alpha PNG mask of this emblem (the OI1
    /// assets; the normalized SVG sources sit beside the PNGs in
    /// `crates/ott-ui/assets/os_icons/`, licenses in SOURCES.md).
    fn png(self) -> &'static [u8] {
        match self {
            Self::Arch => include_bytes!("../../../assets/os_icons/arch.png"),
            Self::Ubuntu => include_bytes!("../../../assets/os_icons/ubuntu.png"),
            Self::Debian => include_bytes!("../../../assets/os_icons/debian.png"),
            Self::Fedora => include_bytes!("../../../assets/os_icons/fedora.png"),
            Self::Nixos => include_bytes!("../../../assets/os_icons/nixos.png"),
            Self::Linux => include_bytes!("../../../assets/os_icons/linux.png"),
            Self::Macos => include_bytes!("../../../assets/os_icons/macos.png"),
            Self::Windows => include_bytes!("../../../assets/os_icons/windows.png"),
            Self::FreeBSD => include_bytes!("../../../assets/os_icons/freebsd.png"),
        }
    }

    /// Data-store key of this emblem's cached texture handle — namespaced
    /// so no other widget id can collide.
    fn texture_id(self) -> egui::Id {
        egui::Id::unique(("ott-os-icon", self))
    }

    /// This emblem's texture: the embedded PNG decodes once per context and
    /// the handle is cached in the context data store (linear filtering —
    /// the 512×512 mask downscales cleanly to any HUD size). Repeat calls
    /// are a data-store hit: no re-decode, no re-upload.
    fn texture(self, ctx: &egui::Context) -> egui::TextureHandle {
        let id = self.texture_id();
        if let Some(handle) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
            return handle;
        }
        let mask = image::load_from_memory(self.png())
            .expect("embedded OS icon PNG must decode")
            .to_rgba8();
        let size = [mask.width() as usize, mask.height() as usize];
        let handle = ctx.load_texture(
            format!("os_icon_{self:?}"),
            ColorImage::from_rgba_unmultiplied(size, &mask.into_raw()),
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    }

    /// Paints the emblem centered on `center`, fitted to a `size`×`size`
    /// box: the white-alpha mask tinted [`theme::PRIMARY`] at draw time —
    /// the monochrome crest discipline (color is state-only, the mark never
    /// carries hue, and never red).
    pub fn paint(self, painter: &egui::Painter, center: Pos2, size: f32) {
        let handle = self.texture(painter.ctx());
        let rect = Rect::from_center_size(center, Vec2::splat(size));
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(handle.id(), rect, uv, theme::PRIMARY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All nine emblems, in OI1 contact-sheet order.
    const ALL: [OsIcon; 9] = [
        OsIcon::Arch,
        OsIcon::Ubuntu,
        OsIcon::Debian,
        OsIcon::Fedora,
        OsIcon::Nixos,
        OsIcon::Linux,
        OsIcon::Macos,
        OsIcon::Windows,
        OsIcon::FreeBSD,
    ];

    /// The PA7/OI2 contract: real distro strings resolve to their emblem and
    /// anything unknown degrades to the generic Tux fallback (the mapping is
    /// unchanged by the OI2 asset swap).
    #[test]
    fn from_os_name_matches_real_distro_strings() {
        let cases = [
            ("Arch Linux", OsIcon::Arch),
            ("archlinux", OsIcon::Arch),
            ("Ubuntu 24.04", OsIcon::Ubuntu),
            ("Ubuntu 24.04.3 LTS", OsIcon::Ubuntu),
            ("Debian GNU/Linux 12", OsIcon::Debian),
            ("Fedora Linux 41 (Workstation Edition)", OsIcon::Fedora),
            ("NixOS 24.05", OsIcon::Nixos),
            ("Nix Operating System", OsIcon::Nixos),
            ("macOS 14.5", OsIcon::Macos),
            ("Mac OS X", OsIcon::Macos),
            ("Windows 11 Pro", OsIcon::Windows),
            ("FreeBSD 14.1", OsIcon::FreeBSD),
            ("Ott Linux rolling (mock)", OsIcon::Linux),
            ("Linux Mint 22", OsIcon::Linux),
            ("", OsIcon::Linux),
        ];
        for (os, want) in cases {
            assert_eq!(OsIcon::from_os_name(os), want, "os name: {os:?}");
        }
    }

    /// Headless render guard: every emblem paints on a bare egui context
    /// (no wgpu, no fonts) at crest size, sheet size and off-screen origins
    /// without panicking — now through the real texture path (lazy decode +
    /// upload on a renderer-less context).
    #[test]
    fn paint_is_panic_free_headless() {
        let ctx = egui::Context::default();
        let ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("os_icons_render"),
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(640.0, 580.0),
            )),
        );
        let painter = ui.painter();
        for icon in ALL {
            for (center, size) in [
                (Pos2::new(26.0, 40.0), 44.0),
                (Pos2::new(48.0, 48.0), 96.0),
                (Pos2::new(-100.0, -50.0), 12.0),
            ] {
                icon.paint(painter, center, size);
            }
        }
    }

    /// OI2/FI1 contract: every emblem uploads once per context as a
    /// 512×512 texture cached in the context data store; repeat paints hand
    /// back the identical handles (no re-decode, no re-upload).
    #[test]
    fn textures_load_once_per_context_at_512px() {
        let ctx = egui::Context::default();
        let ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("os_icons_textures"),
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(640.0, 580.0),
            )),
        );
        let painter = ui.painter();
        let ids = |ctx: &egui::Context| -> Vec<egui::TextureId> {
            ALL.iter()
                .map(|&icon| {
                    let handle = ctx
                        .data(|d| d.get_temp::<egui::TextureHandle>(icon.texture_id()))
                        .expect("emblem texture cached in the context data store");
                    assert_eq!(handle.resolution(), [512, 512], "{icon:?} mask size");
                    handle.id()
                })
                .collect()
        };
        for icon in ALL {
            icon.paint(painter, Pos2::new(26.0, 40.0), 44.0);
        }
        let first = ids(&ctx);
        // Second paint round: the data-store hit must reuse the handles.
        for icon in ALL {
            icon.paint(painter, Pos2::new(26.0, 40.0), 44.0);
        }
        assert_eq!(
            first,
            ids(&ctx),
            "repeat paints must reuse the cached textures"
        );
    }
}
