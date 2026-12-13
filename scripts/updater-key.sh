#!/usr/bin/env bash
# Make the key releases are signed with, once, and put each half where it
# belongs:
#
#   the public half   crates/jatayu-app/updater.pub, to be committed
#   the private half  the repository's secrets TAURI_SIGNING_PRIVATE_KEY and
#                     TAURI_SIGNING_PRIVATE_KEY_PASSWORD, and a file of yours
#
#   scripts/updater-key.sh [file for the private key]
#
# Run it yourself: it asks for a password, and nobody else should hold the
# file. KEEP A COPY of the file and the password somewhere safe. Every copy of
# the app trusts this one key, so without it none of them can ever be updated
# again -- people would have to download a new one by hand. Nobody needs the
# file day to day; the release workflow uses the secrets.
#
# Setting the secrets needs `gh` signed in as somebody who may. Where it is
# not, the commands are printed instead.
set -euo pipefail
cd "$(dirname "$0")/.."

public=crates/jatayu-app/updater.pub
private=${1:-$HOME/.config/jatayu-release/updater.key}
repo=$(sed -n 's/^repository = "https:\/\/github.com\/\(.*\)"$/\1/p' Cargo.toml)

if [ -s "$public" ]; then
  echo "$public already holds a key. Copies of the app out there trust only that one;" >&2
  echo "replacing it cuts them off. Empty the file first if you are sure." >&2
  exit 1
fi
if [ -e "$private" ]; then
  echo "$private already exists; move it, or name another file." >&2
  exit 1
fi
[ -d ui/node_modules/@tauri-apps/cli ] || npm --prefix ui ci

umask 077
mkdir -p "$(dirname "$private")"
# It asks for the password itself, twice. `CI` would have it make a key
# without one and not ask.
echo "Choose a password for the key."
env -u CI ui/node_modules/.bin/tauri signer generate --write-keys "$private" >/dev/null
cp "$private.pub" "$public"
chmod 644 "$public"

echo
echo "Setting the repository's secrets. Paste the same password when asked."
if gh secret set TAURI_SIGNING_PRIVATE_KEY --repo "$repo" < "$private" &&
  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo "$repo"; then
  echo "Set both secrets on $repo."
else
  echo
  echo "The secrets were not set. Signed in to gh as somebody who may, run:"
  echo "  gh secret set TAURI_SIGNING_PRIVATE_KEY --repo $repo < '$private'"
  echo "  gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo $repo"
fi
echo
echo "The private key is in $private. Keep a copy of it and its password."
echo "Now commit $public."
