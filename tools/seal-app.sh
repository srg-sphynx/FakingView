#!/bin/sh
# Seals an unsigned FakingView.app with an ad-hoc signature: the alert helper first, then the app,
# so the signature covers Info.plist, every resource and the nested helper.
# Usage: tools/seal-app.sh <path/to/FakingView.app>
#
# The Rust linker signs only the executable. A bundle left that way has a signature that covers
# none of its resources, and Gatekeeper reports a downloaded copy as "damaged" with no way to open
# it. A sealed ad-hoc bundle is reported as from an unidentified developer instead, which
# Privacy & Security can allow. This is not Developer ID signing or notarization.
#
# Run it after the last file is added to the bundle: any later change breaks the seal.
set -eu

app="${1:?usage: seal-app.sh <path/to/FakingView.app>}"
helper="$app/Contents/Library/LoginItems/FakingViewAlertAgent.app"

if [ ! -d "$app" ] || [ "$(basename "$app")" != "FakingView.app" ]; then
    echo "error: $app is not a FakingView.app" >&2
    exit 1
fi
if codesign -dvv "$app" 2>&1 | grep -q '^Authority='; then
    echo "error: $app is signed with a certificate; re-run tools/bundle.sh instead of sealing it" >&2
    exit 1
fi

# Finder metadata (com.apple.FinderInfo, resource forks) is not allowed inside a signed bundle.
xattr -cr "$app"
if [ -d "$helper" ]; then
    codesign --force --sign - "$helper"
fi
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "Sealed $app with an ad-hoc signature"
