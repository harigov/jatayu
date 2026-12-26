#!/usr/bin/env bash
# Pack the Mac app that is compiled already, in target/release, and check what
# came out. Leaves Jatayu.app and the .dmg under target/release/bundle, and
# dist/Jatayu_<version>_aarch64.app.tar.gz, which a Mac updates itself from.
#
#   BUNDLES=app,dmg VERSION=<version> scripts/pack-mac-app.sh
#
# With the Tauri CLI's APPLE_* variables set (release.yml's `mac` job) it is
# signed with a Developer ID and notarised. Without, it is signed ad hoc, as
# tauri.conf.json says.
set -euo pipefail
: "${BUNDLES:?}" "${VERSION:?}"
cd "$(dirname "$0")/../crates/jatayu-app"

[ -n "${APPLE_CERTIFICATE:-}" ] || echo "::warning::no Developer ID certificate, so the Mac app is signed ad hoc"
npm --prefix ../../ui exec --no -- tauri bundle --bundles "$BUNDLES"

app=../../target/release/bundle/macos/Jatayu.app
codesign --verify --deep --strict --verbose=2 "$app"
codesign --display --entitlements - "$app"
if [ -n "${APPLE_CERTIFICATE:-}" ]; then
  xcrun stapler validate "$app"
  spctl --assess --type execute --verbose "$app"
fi
# No `._` files, which would be strangers in a signed app.
mkdir -p ../../dist
COPYFILE_DISABLE=1 tar -czf "../../dist/Jatayu_${VERSION}_aarch64.app.tar.gz" \
  -C "$(dirname "$app")" Jatayu.app
