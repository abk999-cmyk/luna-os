#!/bin/zsh
# Lives a newcomer's first minute through the real app, opened the way a person opens it, with
# the key and the microphone played by the check itself. About 30 seconds; no model, no cost,
# no permissions. Runs under its own name, so it never touches the real Luna's settings.
cd "${0:A:h}"
out=$(mktemp -d "${TMPDIR:-/tmp}/luna-check.XXXXXX")
app=$out/LunaCheck.app
cp -R ${OUT:-build}/Luna.app $app
sed -i '' 's/local.luna.horizon/local.luna.check/' $app/Contents/Info.plist
codesign --force --deep --sign - $app 2>/dev/null
say -o $out/today.aiff "What's on my plate today?" & say -o $out/quiet.aiff "[[slnc 2000]]" & wait
open -g -n --env LUNA_CHECK=$out --env LUNA_HOME=$out/home $app
for i in {1..60}; do [[ -f $out/result.txt ]] && break; sleep 1; done
cat $out/result.txt 2>/dev/null || echo "FAIL the check did not finish"
echo "--- log"; cat $out/home/log.txt
echo $out
