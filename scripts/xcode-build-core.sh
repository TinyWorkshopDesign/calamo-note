#!/bin/sh
# Xcode "Run Script" build phase: builds the Rust core for the platform being built.
set -eu
case "${PLATFORM_NAME:-iphonesimulator}" in
    iphoneos) exec "$(dirname "$0")/build-core-apple.sh" ios ;;
    iphonesimulator) exec "$(dirname "$0")/build-core-apple.sh" ios-sim ;;
    # The app runs on the Mac with Mac Catalyst.
    macosx) exec "$(dirname "$0")/build-core-apple.sh" mac ;;
    *) echo "error: unsupported platform $PLATFORM_NAME" >&2; exit 1 ;;
esac
