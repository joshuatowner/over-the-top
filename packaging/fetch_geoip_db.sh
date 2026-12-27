#!/usr/bin/env bash
# T6c — Fetch + validate the bundled DB-IP Lite City MMDB for release CI.
#
# Downloads the current month's dbip-city-lite-YYYY-MM.mmdb.gz from DB-IP's
# free endpoint, falling back to the previous month when the new monthly
# release has not been published yet (DB-IP republishes around the 1st; the
# same two-candidate order ott-core's in-app downloader uses). Gunzips the
# winner into the destination and verifies it:
#
#   * non-trivial size (>= 8 MiB floor — the live file is ~60 MB gzipped /
#     ~125 MB decompressed), and
#   * the MMDB metadata marker 0xAB 0xCD 0xEF + "MaxMind.com" in the file's
#     last MiB (the marker is NOT at byte 0 — the data section comes first
#     and the marker sits just before the small metadata map at the tail;
#     the maxminddb crate rfinds it the same way).
#
# The MMDB is a redistributed third-party dataset — it is NEVER committed
# to git (see .gitignore). CI runs this in the release workflow's geoip-db
# job and passes the file to each packaging job; locally you can run it
# yourself:
#
#   ./packaging/fetch_geoip_db.sh packaging/geoip/dbip-city-lite.mmdb
#
# Usage: fetch_geoip_db.sh <dest-dbip-city-lite.mmdb>
set -euo pipefail

DEST="${1:?usage: fetch_geoip_db.sh <dest-dbip-city-lite.mmdb>}"
BASE="https://download.db-ip.com/free"
MIN_BYTES=$((8 * 1024 * 1024))
# MMDB metadata marker (14 bytes): AB CD EF + "MaxMind.com" — matched as a
# fixed string with LC_ALL=C grep so the raw bytes are literal.
MMDB_MARKER=$'\xab\xcd\xefMaxMind.com'

now="$(date -u +%Y-%m)"
# GNU date (Linux CI) first, BSD date (macOS local runs) as the fallback.
prev="$(date -u -d 'last month' +%Y-%m 2>/dev/null || date -u -v-1m +%Y-%m)"

tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT

fetch_month() { # $1=YYYY-MM → gz lands in $tmpdir/db.mmdb.gz
  # --fail: HTTP >= 400 is a hard error; 404 (month not published yet) is
  # NOT in curl's transient-retry set, so the fallback fires immediately.
  if curl --fail --silent --show-error --location --retry 3 \
      -o "$tmpdir/db.mmdb.gz" \
      "$BASE/dbip-city-lite-$1.mmdb.gz"; then
    return 0
  fi
  rm -f "$tmpdir/db.mmdb.gz"
  return 1
}

if fetch_month "$now"; then
  echo "==> fetched current-month release ($now)"
elif fetch_month "$prev"; then
  echo "==> $now not published yet — using previous month ($prev)"
else
  echo "FATAL: DB-IP has published neither $now nor $prev at $BASE" >&2
  exit 1
fi

mkdir -p "$(dirname "$DEST")"
gunzip -c "$tmpdir/db.mmdb.gz" > "$DEST"

size="$(wc -c < "$DEST" | tr -d ' ')"
if [ "$size" -lt "$MIN_BYTES" ]; then
  echo "FATAL: $DEST is only $size bytes (< $MIN_BYTES) — not a City DB" >&2
  exit 1
fi
if ! tail -c 1048576 "$DEST" | LC_ALL=C grep -Faq "$MMDB_MARKER"; then
  echo "FATAL: $DEST has no MMDB metadata marker in its last MiB — corrupt or wrong format" >&2
  exit 1
fi

echo "==> OK: $DEST — $size bytes, MMDB header verified"