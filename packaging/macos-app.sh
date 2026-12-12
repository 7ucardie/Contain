#!/bin/sh
# Wrap the contain binary in Contain.app with the app icon (needs sips and iconutil).
# Usage: packaging/macos-app.sh <binary> <version> <dest-dir>
# SIGN_IDENTITY: a Developer ID in the keychain to sign with; unset signs ad hoc.
set -e
bin="$1"; version="$2"; dest="$3"
root="$(cd "$(dirname "$0")/.." && pwd)"
app="$dest/Contain.app/Contents"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

rm -rf "$dest/Contain.app"
mkdir -p "$app/MacOS" "$app/Resources" "$work/icon.iconset"
cp "$bin" "$app/MacOS/contain"

for s in 16 32 128 256 512; do
  sips -z "$s" "$s" "$root/assets/contain.png" --out "$work/icon.iconset/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z "$d" "$d" "$root/assets/contain.png" --out "$work/icon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$work/icon.iconset" -o "$app/Resources/contain.icns"

cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Contain</string>
  <key>CFBundleDisplayName</key><string>Contain</string>
  <key>CFBundleIdentifier</key><string>io.github.7ucardie.contain</string>
  <key>CFBundleExecutable</key><string>contain</string>
  <key>CFBundleIconFile</key><string>contain</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
if [ -n "$SIGN_IDENTITY" ]; then
  # Notarization needs the hardened runtime and a secure timestamp. No entitlements: Contain
  # signals the user's own processes, moves files the user can move, and runs Apple's own ps and
  # osascript, which asks for the password for pf.
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$dest/Contain.app"
else
  # Ad-hoc signature: an unsigned bundle downloaded on Apple Silicon is reported as "damaged";
  # signed ad hoc it gets the normal "Open Anyway" prompt.
  codesign --force --deep --sign - "$dest/Contain.app"
fi
echo "Built $dest/Contain.app"
