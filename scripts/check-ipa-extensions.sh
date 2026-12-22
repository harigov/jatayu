#!/usr/bin/env bash
# Refuse an iPhone app whose extensions cannot reach what the app keeps for
# them.
#
#   scripts/check-ipa-extensions.sh Jatayu.ipa     (on a Mac)
#
# The keyboard's connection and the key that opens sealed notifications are in
# an App Group. An extension signed without it still installs and runs, finds
# nothing, and says it was never set up -- as every TestFlight build did until
# this was written. Apple's upload does not mind, so this has to.
set -euo pipefail

group="group.app.jatayu.Jatayu"
ipa=${1:?usage: check-ipa-extensions.sh <app.ipa>}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
unzip -q "$ipa" -d "$dir"
app=$(echo "$dir"/Payload/*.app)

bad=0
for bundle in "$app" "$app/PlugIns/JatayuKeyboard.appex" "$app/PlugIns/NotificationService.appex"; do
  name=$(basename "$bundle")
  plist="$dir/entitlements.plist"
  if codesign -d --entitlements - --xml "$bundle" > "$plist" 2> /dev/null \
    && /usr/libexec/PlistBuddy -c "Print :com.apple.security.application-groups" "$plist" 2> /dev/null \
      | grep -qF "$group"; then
    echo "$name: in $group"
  else
    echo "error: $name is not signed for $group" >&2
    bad=1
  fi
done
exit "$bad"
