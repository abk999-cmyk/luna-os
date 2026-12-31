#!/bin/zsh
# Plays the demo on screen with the recorded model and saves small pictures of Luna's own
# windows, plus timings, in a fresh folder. About 15 seconds.
cd "${0:A:h}"
out=$(mktemp -d "${TMPDIR:-/tmp}/luna-rehearsal.XXXXXX")
LUNA_REHEARSE=$out LUNA_TIMINGS=$out/timings.jsonl "${OUT:-build}/Luna.app/Contents/MacOS/Luna"
for f in $out/*.jpg; do sips -Z 1000 $f >/dev/null & done; wait
cat $out/timings.jsonl
echo $out
