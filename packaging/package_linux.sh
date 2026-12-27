#!/usr/bin/env bash
# PK5 — Over-the-Top local Linux packaging POC.
#
# Builds the release binary, stages a self-contained FHS-style tree (binary +
# desktop entry + hicolor icon set rendered from over-the-top.svg + AppStream
# metainfo + license + bundled DB-IP Lite City GeoIP DB when present), then
# produces in dist/:
#
#   over-the-top-<version>-linux-<arch>.tar.gz   portable tarball (always)
#   over-the-top_<version>_<debarch>.deb         .deb built with ar/tar
#                                                (dpkg-deb-free path)
#   SHA256SUMS.txt                               checksums of both artifacts
#
# .AppImage needs appimagetool + linuxdeploy (not on this host); the exact CI
# install recipe is documented in
# refactor/research/packaging_ci/04_LINUX_POC.md §4 instead.
#
# Requirements: cargo, rsvg-convert (librsvg2-bin) or ImageMagick, GNU tar,
# gzip, strip, sha256sum, ar (binutils) for the .deb. desktop-file-validate
# and appstreamcli run when present (validation gates, skipped otherwise).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
POC_DIR="$(dirname "$SCRIPT_DIR")"
REPO_ROOT="$POC_DIR"

APP_ID="over-the-top"   # desktop/metainfo/icon base name
BIN_NAME="ott-ui"       # cargo binary produced by the workspace
DIST="$SCRIPT_DIR/dist"
ICON_SIZES=(16 22 24 32 48 64 128 256 512)

VERSION="$(grep -m1 '^version = ' "$POC_DIR/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64)  DEB_ARCH="amd64" ;;
  aarch64) DEB_ARCH="arm64" ;;
  *)       DEB_ARCH="$ARCH" ;;
esac

echo "==> Building $BIN_NAME $VERSION (release, default features)"
( cd "$POC_DIR" && cargo build --release -p "$BIN_NAME" )
BIN="$POC_DIR/target/release/$BIN_NAME"
[ -x "$BIN" ] || { echo "FATAL: $BIN not found after build" >&2; exit 1; }

render_icon() { # $1=size(px) $2=dest.png
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w "$1" -h "$1" "$SCRIPT_DIR/$APP_ID.svg" -o "$2"
  elif command -v magick >/dev/null 2>&1; then
    magick -background none -density 384 "$SCRIPT_DIR/$APP_ID.svg" \
      -resize "${1}x${1}" "$2"
  else
    echo "FATAL: need rsvg-convert (librsvg2-bin) or ImageMagick for icons" >&2
    exit 1
  fi
}

echo "==> Staging FHS tree"
rm -rf "$DIST"
STAGE="$DIST/$APP_ID"
mkdir -p "$STAGE/usr/bin" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/metainfo" \
         "$STAGE/usr/share/doc/$APP_ID"
install -m 755 "$BIN" "$STAGE/usr/bin/$BIN_NAME"
strip --strip-unneeded "$STAGE/usr/bin/$BIN_NAME"
for size in "${ICON_SIZES[@]}"; do
  mkdir -p "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps"
  render_icon "$size" \
    "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
done
install -m 644 "$SCRIPT_DIR/$APP_ID.desktop" \
  "$STAGE/usr/share/applications/$APP_ID.desktop"
install -m 644 "$SCRIPT_DIR/$APP_ID.appdata.xml" \
  "$STAGE/usr/share/metainfo/$APP_ID.appdata.xml"
install -m 644 "$REPO_ROOT/LICENSE" \
  "$STAGE/usr/share/doc/$APP_ID/copyright"
install -m 644 "$REPO_ROOT/THIRD_PARTY_NOTICES.md" \
  "$STAGE/usr/share/doc/$APP_ID/THIRD_PARTY_NOTICES.md"

# T6c: bundled DB-IP Lite City (redistributed dataset — never committed to
# git). CI points OTT_GEOIP_DB at the geoip-db job's artifact; local runs
# may drop packaging/geoip/dbip-city-lite.mmdb (gitignored) or fetch it
# with packaging/fetch_geoip_db.sh. No DB = honest skip: ott-core falls
# back to its in-app downloader.
GEOIP_SRC="${OTT_GEOIP_DB:-$SCRIPT_DIR/geoip/dbip-city-lite.mmdb}"
if [ -f "$GEOIP_SRC" ]; then
  echo "==> Staging bundled GeoIP DB from $GEOIP_SRC"
  geo_size="$(wc -c < "$GEOIP_SRC" | tr -d ' ')"
  # MMDB metadata marker (AB CD EF + "MaxMind.com") — it sits just before
  # the metadata map at the file's tail, NOT at byte 0 (the maxminddb crate
  # rfinds it); a 1 MiB tail window is ample. Fixed-string + LC_ALL=C so the
  # raw bytes match literally.
  if [ "$geo_size" -lt $((8 * 1024 * 1024)) ] \
     || ! tail -c 1048576 "$GEOIP_SRC" | LC_ALL=C grep -Faq $'\xab\xcd\xefMaxMind.com'; then
    echo "FATAL: $GEOIP_SRC fails MMDB validation (size=$geo_size)" >&2
    exit 1
  fi
  mkdir -p "$STAGE/usr/share/over-the-top/geoip"
  install -m 644 "$GEOIP_SRC" \
    "$STAGE/usr/share/over-the-top/geoip/dbip-city-lite.mmdb"
else
  echo "NOTE: no bundled GeoIP DB (looked for \$OTT_GEOIP_DB /"
  echo "      $GEOIP_SRC) — skipping; the app falls back to its in-app"
  echo "      DB-IP downloader."
fi

echo "==> Validating metadata"
if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
  echo "    desktop-file-validate: OK"
else
  echo "    SKIP desktop-file-validate (not installed)"
fi
if command -v appstreamcli >/dev/null 2>&1; then
  appstreamcli validate --no-color \
    "$STAGE/usr/share/metainfo/$APP_ID.appdata.xml"
else
  echo "    SKIP appstreamcli validate (not installed)"
fi

TARBALL="$DIST/$APP_ID-$VERSION-linux-$ARCH.tar.gz"
echo "==> Packing $TARBALL"
tar -czf "$TARBALL" -C "$DIST" "$APP_ID"

ARTIFACTS=("$TARBALL")
DEB=""
if command -v ar >/dev/null 2>&1; then
  echo "==> Building .deb (ar/tar path — dpkg-deb not required)"
  DEB_DIR="$DIST/deb"
  mkdir -p "$DEB_DIR"
  # Installed-Size is in KiB of the unpacked tree, per Debian policy.
  INSTALLED_KB="$(du -sk "$STAGE/usr" | cut -f1)"
  cat > "$DEB_DIR/control" <<EOF
Package: $APP_ID
Version: $VERSION
Architecture: $DEB_ARCH
Maintainer: Joshua Towner <josh@towner.xyz>
Installed-Size: $INSTALLED_KB
Section: utils
Priority: optional
Homepage: https://github.com/joshuatowner/over-the-top
Description: native GPU-accelerated desktop system monitor
 Over-the-Top is a native, monochrome HUD system monitor built in Rust with
 egui/eframe: concentric CPU dial, memory block-matrix, dotflow network
 lanes, process/disk lists and optional NVML GPU/VRAM telemetry.
 .
 Hand-built with ar/tar because dpkg-deb is absent on this host; run
 install-tests on a dpkg system or in CI (see 04_LINUX_POC.md).
EOF
  # dpkg convention: data members are ./usr/..., control is a plain file.
  tar -czf "$DEB_DIR/data.tar.gz" -C "$STAGE" ./usr
  tar -czf "$DEB_DIR/control.tar.gz" -C "$DEB_DIR" control
  printf '2.0\n' > "$DEB_DIR/debian-binary"
  DEB="$DIST/${APP_ID}_${VERSION}_${DEB_ARCH}.deb"
  ( cd "$DEB_DIR" && ar rc "$DEB" debian-binary control.tar.gz data.tar.gz )
  ARTIFACTS+=("$DEB")
else
  echo "==> SKIP .deb: 'ar' not found (install binutils)"
fi

echo "==> Writing SHA256SUMS.txt"
( cd "$DIST" && sha256sum "${ARTIFACTS[@]##*/}" > SHA256SUMS.txt )

echo
echo "==> Artifacts in $DIST:"
ls -lh "${ARTIFACTS[@]}" "$DIST/SHA256SUMS.txt"
if [ -z "$DEB" ]; then
  echo "NOTE: .AppImage requires appimagetool + linuxdeploy; see"
  echo "      refactor/research/packaging_ci/04_LINUX_POC.md §4 for the CI recipe."
fi
