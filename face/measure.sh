#!/bin/zsh
# Measures the demo with a synthesised voice, the real recogniser, the live model and the
# real screen. Costs about a twentieth of a cent. Prints times in milliseconds, one line for
# each sentence. About 20 seconds.
cd "${0:A:h}"
out=$(mktemp -d "${TMPDIR:-/tmp}/luna-measure.XXXXXX")
say -o $out/1.aiff "What's on my plate today?" &
say -o $out/2.aiff "When is the dentist?" &
say -o $out/3.aiff "Move it to Thursday, um, no, Friday, and tell them." &
say -o $out/4.aiff "Make it a bit warmer." &
say -o $out/5.aiff "Send it." &
wait
LUNA_REHEARSE=$out LUNA_VOICES=$out LUNA_TIMINGS=$out/timings.jsonl "${OUT:-build}/Luna.app/Contents/MacOS/Luna"
cat $out/timings.jsonl
echo $out
