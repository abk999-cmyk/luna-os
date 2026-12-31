#!/bin/zsh
# Builds Luna.app: the Rust core and the Swift face, side by side in one bundle.
# OUT=<folder> puts it somewhere else than build/, so a running Luna is never built over.
set -e
cd "${0:A:h}"
(cd ../core && cargo build --release --quiet)
swift build -c release --quiet -j ${CARGO_BUILD_JOBS:-6}
app=${OUT:-build}/Luna.app
mkdir -p "$app/Contents/MacOS"
cp Info.plist "$app/Contents/"
cp .build/release/Luna "$app/Contents/MacOS/Luna"
cp "${CARGO_TARGET_DIR:-../core/target}/release/luna-core" "$app/Contents/MacOS/luna-core"
codesign --force --deep --sign - "$app" 2>/dev/null
echo "built ${app:a}"
