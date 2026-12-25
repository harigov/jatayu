#!/usr/bin/env bash
# Build the rig's APK, with the app's own Gradle wrapper and what Gradle has
# already fetched. The APK and everything on the way to it go to
# ~/.cache/jatayu-lessons/keyboard-rig/build. `./build.sh --online` where the
# cache has not got it all.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../../.." && pwd)"
out="$HOME/.cache/jatayu-lessons/keyboard-rig"
# shellcheck disable=SC1091
. "$repo/scripts/android-env.sh"
offline=--offline
[ "${1:-}" = --online ] && offline=
mkdir -p "$out"
"$repo/crates/jatayu-app/gen/android/gradlew" -p "$here" --project-cache-dir "$out/gradle" --no-daemon $offline -q :app:assembleDebug
ls -l "$out/build/app/outputs/apk/debug/app-debug.apk"
