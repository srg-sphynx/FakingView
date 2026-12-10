#!/bin/sh
# Builds a compressed, read-only drag-to-Applications disk image using macOS tools.
# Usage: tools/make-dmg.sh <path/to/FakingView.app> <out.dmg>
set -eu

app="${1:?usage: make-dmg.sh <path/to/FakingView.app> <out.dmg>}"
out="${2:?usage: make-dmg.sh <path/to/FakingView.app> <out.dmg>}"

if [ ! -d "$app" ] || [ "$(basename "$app")" != "FakingView.app" ]; then
    echo "error: $app is not a FakingView.app" >&2
    exit 1
fi

# A downloaded copy of a bundle whose signature does not cover its resources is "damaged" to
# Gatekeeper and cannot be opened. Seal an unsigned bundle with tools/seal-app.sh first.
if ! /usr/bin/codesign --verify --deep --strict "$app"; then
    echo "error: $app has no valid signature; run tools/seal-app.sh after its last file is added" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/volume"
/usr/bin/ditto "$app" "$work/volume/FakingView.app"
ln -s /Applications "$work/volume/Applications"

image="$work/FakingView.dmg"
/usr/bin/hdiutil create -volname FakingView -srcfolder "$work/volume" \
    -format UDZO "$image"
/usr/bin/hdiutil verify "$image" >/dev/null
# The copy inside the image must still verify.
mount="$work/mount"
mkdir "$mount"
/usr/bin/hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$image"
status=0
/usr/bin/codesign --verify --deep --strict "$mount/FakingView.app" || status=$?
/usr/bin/hdiutil detach -quiet "$mount"
if [ "$status" -ne 0 ]; then
    echo "error: FakingView.app inside $image does not verify" >&2
    exit 1
fi
mkdir -p "$(dirname "$out")"
mv "$image" "$out"
echo "Built $out"
