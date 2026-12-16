#!/bin/sh
# Render one PNG per screen of the TUI into target/screenshots/ with VHS.
#
# Must run inside the Nix dev shell (that is where `vhs` comes from):
#
#     nix develop -c bash tools/screenshots.sh
#
# Tapes live in tools/tapes/ and are the product here: they are what makes a UI
# change reviewable as an image. See tools/README.md for the contract a tape
# obeys and the VHS 2.0 syntax traps (there is no `Run`, no `--out`).
set -eu

cd "$(dirname "$0")/.."

BIN=${TT_BIN:-./target/debug/typetrainer}
OUT=$PWD/target/screenshots
DATA=$OUT/data

if ! command -v vhs >/dev/null 2>&1; then
    echo "no vhs on PATH — run this inside the dev shell:" >&2
    echo "  nix develop -c bash tools/screenshots.sh" >&2
    exit 1
fi

# One build for every tape, so a screenshot is never of a stale binary.
cargo build -p typetrainer-tui
[ -x "$BIN" ] || {
    echo "expected the binary at $BIN" >&2
    exit 1
}

# A data dir of its own, inherited by the shell VHS runs and therefore by the
# app: the attempt log and recommendation.json both resolve under $XDG_DATA_HOME,
# so a recording neither reads real history nor appends junk to it. Wiped on
# every run, which is what makes the stats screen reproducible.
rm -rf "$DATA"
mkdir -p "$OUT" "$DATA"
export XDG_DATA_HOME="$DATA"

for tape in tools/tapes/*.tape; do
    vhs --quiet "$tape"
done

ls -1 "$OUT"/*.png
