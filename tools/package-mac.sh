#!/bin/sh
# Builds dist/grampad-mac.dmg. Run it on a Mac.
# The app is put together in a temporary folder: Finder tags files on the Desktop,
# and those tags break the signature.
set -eu
cd "$(dirname "$0")/.."
T="${CARGO_TARGET_DIR:-target}"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Keep the builder's home folder path out of the program.
export RUSTFLAGS="--remap-path-prefix=$PWD=/grampad --remap-path-prefix=$HOME=/home --remap-path-prefix=$T=/build"
cargo build --release --target-dir "$T"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/grampad.app"
mkdir -p dist
rm -f dist/grampad-mac.dmg
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$T/release/grampad" "$APP/Contents/MacOS/"
cp assets/icon.icns "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>grampad</string>
<key>CFBundleExecutable</key><string>grampad</string>
<key>CFBundleIdentifier</key><string>io.github.ravi-paribrajak.grampad</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
xattr -cr "$APP"
codesign --force --sign - "$APP"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "grampad $V" -srcfolder "$STAGE" -format UDZO dist/grampad-mac.dmg
echo "Made dist/grampad-mac.dmg"
