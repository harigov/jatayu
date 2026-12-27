#!/usr/bin/env bash
# Make the key releases are signed with, once, and put each half where it
# belongs:
#
#   the public half   crates/jatayu-app/updater.pub, to be committed
#   the private half  the secrets TAURI_SIGNING_PRIVATE_KEY and
#                     TAURI_SIGNING_PRIVATE_KEY_PASSWORD of the `release`
#                     environment on GitHub, and a file of yours
#
#   scripts/updater-key.sh [file for the private key]
#
# Run it yourself: it asks for a password, and nobody else should hold the
# file. KEEP A COPY of the file and the password somewhere safe. Every copy of
# the app trusts this key and the spare, so without both none of them can ever
# be updated again -- people would have to download a new one by hand. Nobody
# needs the file day to day; the release workflow uses the secrets.
#
# The spare is a second key that every copy trusts as well, for the day the
# first is lost or has to be dropped:
#
#   scripts/updater-key.sh spare <file for the private key>
#
# writes the pair to that file (and to the file ending .pub), sets no secret
# and changes nothing here. Its public half goes in
# crates/jatayu-app/updater-spare.pub. Keep the private half offline and never
# in CI.
#
# Setting the secrets needs `gh` signed in as somebody who may. Where it is
# not, the commands are printed instead. They belong to the environment and not
# to the repository: any branch can read a repository's secrets, and one set
# there is ignored while the environment has one of the same name.
set -euo pipefail
from=$PWD
cd "$(dirname "$0")/.."

# Make a pair in the file named and in the one ending .pub.
generate() {
  if [ -e "$1" ]; then
    echo "$1 already exists; move it, or name another file." >&2
    exit 1
  fi
  [ -d ui/node_modules/@tauri-apps/cli ] || npm --prefix ui ci
  umask 077
  mkdir -p "$(dirname "$1")"
  # It asks for the password itself, twice. `CI` would have it make a key
  # without one and not ask.
  echo "Choose a password for the key."
  env -u CI ui/node_modules/.bin/tauri signer generate --write-keys "$1" >/dev/null
}

if [ "${1:-}" = spare ]; then
  private=${2:?usage: scripts/updater-key.sh spare <file for the private key>}
  # As the caller meant it, not from the top of the repository.
  case $private in /*) ;; *) private=$from/$private ;; esac
  generate "$private"
  echo
  echo "The spare private key is in $private. Keep it and its password offline,"
  echo "and never in CI: not in a GitHub secret, not on a build machine."
  echo "Put its public half in crates/jatayu-app/updater-spare.pub and commit that:"
  echo "  cp '$private.pub' crates/jatayu-app/updater-spare.pub"
  exit 0
fi

public=crates/jatayu-app/updater.pub
private=${1:-$HOME/.config/jatayu-release/updater.key}
repo=$(sed -n 's/^repository = "https:\/\/github.com\/\(.*\)"$/\1/p' Cargo.toml)

if [ -s "$public" ]; then
  echo "$public already holds a key. Copies of the app out there trust that one and the" >&2
  echo "spare; a copy that is sent releases signed by neither is cut off. Empty the file" >&2
  echo "first if you are sure." >&2
  exit 1
fi
generate "$private"
cp "$private.pub" "$public"
chmod 644 "$public"

echo
echo "Setting the secrets of the release environment. Paste the same password when asked."
if gh secret set TAURI_SIGNING_PRIVATE_KEY --env release --repo "$repo" < "$private" &&
  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --env release --repo "$repo"; then
  echo "Set both secrets in the release environment of $repo."
else
  echo
  echo "The secrets were not set. Signed in to gh as somebody who may, run:"
  echo "  gh secret set TAURI_SIGNING_PRIVATE_KEY --env release --repo $repo < '$private'"
  echo "  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --env release --repo $repo"
fi
echo
echo "The private key is in $private. Keep a copy of it and its password."
echo "Now commit $public."
