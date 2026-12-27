# Third-Party Notices

Over-the-Top itself is licensed under the MIT License (see `LICENSE`).

## Embedded OS Identity Icons (`crates/ott-ui/assets/os_icons/`)

These marks are used purely for **nominative / referential identification** of
the running operating system in the System Info panel. All trademarks belong
to their respective owners; no endorsement or sponsorship is implied.

| Icon | Source | License / Attribution |
| --- | --- | --- |
| `arch` | [simple-icons](https://github.com/simple-icons/simple-icons) (`archlinux.svg`) | CC0-1.0 repo file; Arch Linux trademark. |
| `ubuntu` | [simple-icons](https://github.com/simple-icons/simple-icons) (`ubuntu.svg`) | CC0-1.0 repo file; Canonical Ltd trademark. |
| `debian` | [simple-icons](https://github.com/simple-icons/simple-icons) (`debian.svg`) | Dual-licensed **LGPL-3.0-or-later OR CC-BY-SA-3.0**. © 1999 Software in the Public Interest, Inc.; Debian swirl by Raul Silva. |
| `fedora` | [simple-icons](https://github.com/simple-icons/simple-icons) (`fedora.svg`) | CC0-1.0 repo file; Fedora® / Red Hat trademark (nominative use). |
| `nixos` | [simple-icons](https://github.com/simple-icons/simple-icons) (`nixos.svg`) | **CC-BY-4.0**. Attribution: NixOS (`brand.nixos.org`). |
| `linux` (Tux) | [simple-icons](https://github.com/simple-icons/simple-icons) (`linux.svg`) | © **Larry Ewing** (`lewing@isc.tamu.edu`) and The GIMP — permissive grant for use/modification with acknowledgement. |
| `macos` | [simple-icons](https://github.com/simple-icons/simple-icons) (`apple.svg`) | CC0-1.0 repo file; Apple Inc. trademark (nominative system-UI use). |
| `windows` | [devicons/devicon](https://github.com/devicons/devicon) (`windows11-original.svg`) | **MIT License** (`devicons`); Microsoft Windows trademark. |
| `freebsd` | [simple-icons](https://github.com/simple-icons/simple-icons) (`freebsd.svg`) | CC0-1.0 repo file; FreeBSD Foundation trademark. |

## GeoIP Data (DB-IP Lite)

The Global Network panel's offline GeoIP lens uses **DB-IP Lite** (City),
fetched on demand through the app's one-click installer and resolved purely
locally (no network geolocation calls; the endpoint list stays in memory).

> IP Geolocation by DB-IP (https://db-ip.com) · CC BY 4.0

- License: [Creative Commons Attribution 4.0 International (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/)
- Source: https://download.db-ip.com/free/ (`dbip-city-lite-YYYY-MM.mmdb.gz`, monthly releases)
- The database file is never committed to this repository.

## Fonts & Runtime Dependencies

- **Exo font family** — embedded inside the binary (SIL Open Font License 1.1).
- Rust crate licenses are available via `Cargo.lock` / `cargo metadata`.
