#!/bin/sh
# Checks on the Mac that a secure notebook whose lock can not be read is never taken for one
# in clear. It is built with the files of the service, and touches only a temporary folder.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
target=${CARGO_TARGET_DIR:-$HOME/.cache/build/notation/cargo}
out=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$out"' EXIT
CARGO_TARGET_DIR="$target" cargo build --quiet --locked --manifest-path "$root/core/Cargo.toml" -p notation-ffi
cp "$root/apple/Tests/UnreadableLockTests.swift" "$out/main.swift"
app="$root/apple/Notation"
# The same as the target NotationSearch in apple/project.yml.
find "$app/Core" "$app/Storage" "$app/Assist" -name '*.swift' \
    ! -name LeavingWatch.swift ! -name ScanDocument.swift ! -name SiriIntents.swift > "$out/files"
for name in AppFont Covers PaperTexture Renderer Tables TextBoxes TextFormatting Thumbnails; do
    echo "$app/Canvas/$name.swift"
done >> "$out/files"
printf '%s\n' "$root/apple/SearchService/UIKitNames.swift" "$out/main.swift" >> "$out/files"
xcrun swiftc -swift-version 5 -D DEBUG -Onone -suppress-warnings -target arm64-apple-macos15.0 \
    -I "$root/core/notation-ffi/include" -L "$target/debug" -lnotation_ffi \
    -module-name UnreadableLock "@$out/files" -o "$out/test"
CFFIXED_USER_HOME="$out/home" "$out/test" "$out"
