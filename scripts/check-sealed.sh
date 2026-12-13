#!/bin/sh
# Check the Swift that opens the iPhone's sealed notifications. On a Mac:
#   scripts/check-sealed.sh
set -eu
cd "$(dirname "$0")/../crates/jatayu-phone/ios"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
swiftc -swift-version 5 -o "$out/check" Sources/Sealed.swift Tests/SealedCheck.swift
"$out/check"
