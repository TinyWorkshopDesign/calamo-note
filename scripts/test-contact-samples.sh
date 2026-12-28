#!/bin/sh
# Checks on the Mac that a contact draws only its own samples.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cp "$root/apple/Tests/ContactSamplesTests.swift" "$out/main.swift"
xcrun swiftc -swift-version 5 "${1:-$root/apple/Notation/Canvas/ContactSamples.swift}" "$out/main.swift" -o "$out/test"
"$out/test"
