#!/bin/zsh
# Builds "Luna key check.app": one question, answered by one press of the real key.
#   build.sh [folder]   (default: face/build)
set -e
cd "${0:A:h}"
out="${1:-../build}/Luna key check.app"
mkdir -p "$out/Contents/MacOS"
swiftc -O -parse-as-library -swift-version 6 -target arm64-apple-macos26.0 KeyProbe.swift -o "$out/Contents/MacOS/KeyProbe"
cat > "$out/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>local.luna.keycheck</string>
  <key>CFBundleName</key><string>Luna key check</string>
  <key>CFBundleExecutable</key><string>KeyProbe</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
</dict></plist>
P
codesign --force --sign - "$out" 2>/dev/null
echo "built $out"
