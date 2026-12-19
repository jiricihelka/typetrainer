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

# A data dir of its own per tape, inherited by the shell VHS runs and
# therefore by the app: the attempt log and recommendation.json both resolve
# under $XDG_DATA_HOME, so a recording neither reads real history nor appends
# junk to it. Wiped on every run, and separate per tape, so the tapes never
# see each other's runs — which is what makes them renderable in parallel
# and every PNG reproducible on its own.
rm -rf "$DATA"
mkdir -p "$OUT" "$DATA"

# The tapes are independent, the box has cores, so render them
# concurrently — one per core by default, override with `JOBS=n`. A failed
# tape prints its VHS log; any failure fails the script (xargs exits 123).
#
# The wall clock here is NOT CPU: a tape is a real-time recording, most of
# its seconds are `Sleep` and typed keystrokes, so even fully parallel the
# batch is as long as its slowest tape (13 and 14 today) and the box looks
# idle. Each tape reports its own wall time to `timings.txt` so the slow
# one is always named; shaving the batch means shaving that tape, not
# adding cores.
JOBS=${JOBS:-$(nproc)}
TIMINGS=$OUT/timings.txt
export DATA OUT TIMINGS
: > "$TIMINGS"
start=$(date +%s)
ls tools/tapes/*.tape | xargs -P "$JOBS" -n1 sh -c '
    tape=$1
    name=$(basename "$tape" .tape)
    log=$OUT/log-$name.txt
    mkdir -p "$DATA/$name"
    t0=$(date +%s%3N)
    if ! XDG_DATA_HOME="$DATA/$name" vhs --quiet "$tape" >"$log" 2>&1; then
        echo "FAILED $tape:" >&2
        cat "$log" >&2
        exit 1
    fi
    rm -f "$log"
    echo "$(( $(date +%s%3N) - t0 ))ms $name" >> "$TIMINGS"
' _
echo "rendered in $(( $(date +%s) - start ))s wall (${JOBS} jobs):"
sort -rn "$TIMINGS"

ls -1 "$OUT"/*.png
