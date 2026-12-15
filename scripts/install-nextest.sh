#!/usr/bin/env bash
# Install cargo-nextest's prebuilt binary and check it against a SHA-256
# pinned here, for CI's JUnit reports (`.config/nextest.toml`).
#
#   scripts/install-nextest.sh [bindir]      # default: $CARGO_HOME/bin
#
# `cargo install cargo-nextest` compiles it for several minutes on every
# fresh runner; the release archive is twelve megabytes. It is a program the
# test step then runs over the whole checkout, so it is held to the same
# standard as the sherpa-onnx archives (`scripts/sherpa-archives.sh`): a
# changed release asset fails here, loudly, instead of being run.
#
# Linux only, on x86_64 and aarch64 -- what CI runs. Anywhere else:
# `cargo install cargo-nextest --locked --version <version below>`.
#
# To move to a newer release, change `version` and both digests, which are
# GitHub's own for each asset:
#   gh api repos/nextest-rs/nextest/releases/tags/cargo-nextest-<version> \
#     -q '.assets[] | select(.name|test("unknown-linux-gnu.tar.gz$")) | [.name,.digest] | @tsv'
set -euo pipefail

version=0.9.152

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    target=x86_64-unknown-linux-gnu
    want=d039b43c3e0958441b6ad0a39c8884d018b3d2e8fb9928f209074b1100b5e17a ;;
  Linux-aarch64 | Linux-arm64)
    target=aarch64-unknown-linux-gnu
    want=ca1f81a5b86533eb45ab97e0064aa88e925e53aab9a698ca6331a7cad1f85f07 ;;
  *)
    echo "no pinned cargo-nextest for $(uname -s)-$(uname -m);" >&2
    echo "run: cargo install cargo-nextest --locked --version $version" >&2
    exit 1 ;;
esac

bindir=${1:-${CARGO_HOME:-$HOME/.cargo}/bin}

# Already there, at this version: nothing to download.
if "$bindir/cargo-nextest" nextest --version 2>/dev/null | grep -q "^cargo-nextest $version "; then
  echo "cargo-nextest $version: already installed"
  exit 0
fi

# Read from stdin, not by name: see `sha256` in sherpa-archives.sh.
sha256() {
  if command -v sha256sum >/dev/null; then sha256sum <"$1" | cut -d' ' -f1
  else shasum -a 256 <"$1" | cut -d' ' -f1
  fi
}

archive="cargo-nextest-$version-$target.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

curl -fsSL --retry 3 -o "$tmp/$archive" \
  "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-$version/$archive"
got=$(sha256 "$tmp/$archive")
if [ "$got" != "$want" ]; then
  echo "$archive: SHA-256 $got, expected $want" >&2
  exit 1
fi

# One member, `cargo-nextest`, and nothing else is taken from the archive.
mkdir -p "$bindir"
tar -xzf "$tmp/$archive" -C "$bindir" cargo-nextest
chmod +x "$bindir/cargo-nextest"
echo "$archive: ok, installed to $bindir"
