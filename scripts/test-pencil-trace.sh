#!/bin/sh
# Checks the record of suspicious Pencil strokes (PENCIL_DIAGNOSTICS builds) on the Mac.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
mkdir "$out/data"
cp "$root/apple/Tests/PencilTraceTests.swift" "$out/main.swift"
xcrun swiftc -swift-version 5 -D PENCIL_DIAGNOSTICS "$root/apple/Notation/Canvas/PencilTrace.swift" "$out/main.swift" -o "$out/test"
"$out/test" "$out/data"
