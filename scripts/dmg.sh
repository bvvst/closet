#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

case "${1:-release}" in
    local) prefix="Apple Development:"; output=Closet-local.dmg ;;
    release) prefix="Developer ID Application:"; output=Closet.dmg
        profile=${NOTARY_PROFILE:-Closet} ;;
    *) echo "Usage: $0 [local|release]" >&2; exit 2 ;;
esac
identity=$(security find-identity -v -p codesigning | awk -v prefix="$prefix" 'index($0, prefix) {print $2}')
if [ "${#identity}" != 40 ]; then
    echo "Expected one valid $prefix signing identity in Keychain" >&2
    exit 1
fi
scripts/package-macos.sh
work=$(mktemp -d "$PWD/target/dmg.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/volume"
app="$work/volume/Closet.app"
ditto Closet.app "$app"
seed="$app/Contents/Resources/Wardrobe"
mkdir -p "$seed/processed"
echo '{"items":[],"collections":[{"name":"All","items":[]}]}' > "$seed/closet.json"
codesign --force --options runtime --timestamp --sign "$identity" "$app"
codesign --verify --strict --deep "$app"
ln -s /Applications "$work/volume/Applications"
image="$work/Closet.dmg"
hdiutil create -volname Closet -srcfolder "$work/volume" -format UDZO "$image"
codesign --timestamp --sign "$identity" "$image"
codesign --verify --strict "$image"
hdiutil verify "$image"
if [ "$output" = Closet.dmg ]; then
    cp "$image" target/Closet-signed.dmg
    xcrun notarytool submit "$image" --keychain-profile "$profile" --wait
    xcrun stapler staple "$image"
    xcrun stapler validate "$image"
    spctl --assess --type open --context context:primary-signature "$image"
fi
mv "$image" "target/$output"
echo "$PWD/target/$output"
