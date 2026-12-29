#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

cargo build --release --locked
bundle="Closet.app/Contents"
mkdir -p "$bundle/MacOS" "$bundle/Resources"
install -m 755 target/release/closet "$bundle/MacOS/Closet"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>Closet</string>
  <key>CFBundleIdentifier</key><string>local.closet</string>
  <key>CFBundleName</key><string>Closet</string>
  <key>CFBundleIconFile</key><string>Closet.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

icons=target/Closet.iconset
mkdir -p "$icons"
magick -size 1024x1024 xc:none -fill '#6950aa' -draw 'roundrectangle 100,100 924,924 186,186' \
    -fill none -stroke white -strokewidth 48 \
    -draw "path 'M 439,368 C 439,265 585,265 585,368 C 585,432 512,432 512,475 L 512,492 M 512,492 L 766,644 Q 803,680 750,690 L 274,690 Q 221,680 258,644 Z'" \
    target/closet-icon.png
for size in 16 32 128 256 512; do
    magick target/closet-icon.png -resize "${size}x${size}" "$icons/icon_${size}x${size}.png"
    magick target/closet-icon.png -resize "$((size*2))x$((size*2))" "$icons/icon_${size}x${size}@2x.png"
done
iconutil -c icns -o "$bundle/Resources/Closet.icns" "$icons"
codesign --force --sign - --timestamp=none Closet.app
codesign --verify --strict Closet.app
