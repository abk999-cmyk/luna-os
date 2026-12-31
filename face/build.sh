#!/bin/zsh
# Builds Luna.app: the Rust core and the Swift face, side by side in one bundle.
set -e
cd "${0:A:h}"
(cd ../core && cargo build --release --quiet) &
core=$!
swift build -c release --quiet
wait $core
app=build/Luna.app
rm -rf $app && mkdir -p $app/Contents/MacOS
cp Info.plist $app/Contents/
cp .build/release/Luna $app/Contents/MacOS/Luna
cp ../core/target/release/luna-core $app/Contents/MacOS/luna-core
codesign --force --deep --sign - $app 2>/dev/null
echo "built face/$app"
