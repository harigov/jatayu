#!/usr/bin/env bash
# Copies files from a GitHub release into a folder, for the deploy
# (.github/workflows/pages.yml).
#
#   GH_TOKEN=... REPO=owner/name site/_build/fetch.sh <release> <folder> <file>...
#
# A release that isn't there yet, or a file that isn't on it, is told of and
# passes: the pages do without. Anything else that goes wrong is tried three
# times and then fails. GitHub having a bad minute must not replace a site that
# has its videos with one that has none.
set -euo pipefail

release=$1 dir=$2
shift 2
mkdir -p "$dir"
wait=${WAIT:-10}
said=$(mktemp)
trap 'rm -f "$said"' EXIT

for n in 1 2 3; do
  if there=$(gh release view "$release" --repo "$REPO" --json assets --jq '.assets[].name' 2>"$said"); then
    break
  fi
  if grep -qi 'release not found' "$said"; then
    echo "::warning title=No $release release::There is no release tagged $release, so the site goes out without its files."
    exit 0
  fi
  cat "$said" >&2
  if [ "$n" = 3 ]; then
    echo "::error title=Can't read $release::GitHub didn't say what is on the $release release. Nothing is published; run this again."
    exit 1
  fi
  sleep "$((n * wait))"
done

want=() missing=()
for name in "$@"; do
  if grep -qxF -- "$name" <<<"$there"; then want+=(--pattern "$name"); else missing+=("$name"); fi
done
if [ "${#missing[@]}" -gt 0 ]; then
  echo "::warning title=Not on the $release release::${missing[*]}. The site goes out without them."
fi
[ "${#want[@]}" -gt 0 ] || exit 0

for n in 1 2 3; do
  if gh release download "$release" --repo "$REPO" --dir "$dir" --clobber "${want[@]}"; then
    break
  fi
  if [ "$n" = 3 ]; then
    echo "::error title=Can't fetch $release::The files on the $release release didn't all come down. Nothing is published; run this again."
    exit 1
  fi
  sleep "$((n * wait))"
done
ls -la "$dir"
