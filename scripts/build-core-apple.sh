#!/bin/sh
# Builds the Rust core (notation-ffi) as static libraries for Apple platforms.
#
#   scripts/build-core-apple.sh ios          device (aarch64-apple-ios)
#   scripts/build-core-apple.sh ios-sim      simulator (aarch64-apple-ios-sim)
#   scripts/build-core-apple.sh mac          Mac app (aarch64-apple-ios-macabi, Mac Catalyst)
#   scripts/build-core-apple.sh mac-service  service of the Mac app, a program without UIKit (aarch64-apple-darwin)
#   scripts/build-core-apple.sh xcframework  the first two, packaged as NotationCore.xcframework (default)
#
# Output (outside the repo): $NOTATION_BUILD_DIR (default ~/.cache/build/notation)
#   lib/iphoneos/libnotation_ffi.a
#   lib/iphonesimulator/libnotation_ffi.a
#   lib/maccatalyst/libnotation_ffi.a
#   lib/macosx/libnotation_ffi.a
#   NotationCore.xcframework
# Cargo's own output goes to $CARGO_TARGET_DIR (default $NOTATION_BUILD_DIR/cargo).
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_DIR="${NOTATION_BUILD_DIR:-$HOME/.cache/build/notation}"
TARGET_DIR="${CARGO_TARGET_DIR:-$BUILD_DIR/cargo}"
PROFILE="${NOTATION_CORE_PROFILE:-release}"
DEPLOYMENT="${IPHONEOS_DEPLOYMENT_TARGET:-18.0}"
CARGO="$(command -v cargo || echo "$HOME/.cargo/bin/cargo")"

build_one() { # $1 rust target, $2 platform dir name
    # Xcode exports SDKROOT and friends for the iOS SDK; host build scripts and
    # proc macros must not see them, so cargo runs with a minimal environment.
    env -i HOME="$HOME" PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        CARGO_TARGET_DIR="$TARGET_DIR" IPHONEOS_DEPLOYMENT_TARGET="$DEPLOYMENT" MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}" \
        ${RUSTUP_TOOLCHAIN:+RUSTUP_TOOLCHAIN="$RUSTUP_TOOLCHAIN"} \
        "$CARGO" build --manifest-path "$ROOT/core/Cargo.toml" -p notation-ffi \
        --target "$1" --profile "$PROFILE" --locked
    mkdir -p "$BUILD_DIR/lib/$2"
    src="$TARGET_DIR/$1/$PROFILE/libnotation_ffi.a"
    dst="$BUILD_DIR/lib/$2/libnotation_ffi.a"
    # Only touch the copy when it changed, so Xcode does not relink for nothing.
    if ! cmp -s "$src" "$dst"; then cp "$src" "$dst"; fi
}

case "${1:-xcframework}" in
    ios) build_one aarch64-apple-ios iphoneos ;;
    ios-sim) build_one aarch64-apple-ios-sim iphonesimulator ;;
    mac) build_one aarch64-apple-ios-macabi maccatalyst ;;
    mac-service) build_one aarch64-apple-darwin macosx ;;
    xcframework)
        build_one aarch64-apple-ios iphoneos
        build_one aarch64-apple-ios-sim iphonesimulator
        rm -rf "$BUILD_DIR/NotationCore.xcframework"
        xcodebuild -create-xcframework \
            -library "$BUILD_DIR/lib/iphoneos/libnotation_ffi.a" -headers "$ROOT/core/notation-ffi/include" \
            -library "$BUILD_DIR/lib/iphonesimulator/libnotation_ffi.a" -headers "$ROOT/core/notation-ffi/include" \
            -output "$BUILD_DIR/NotationCore.xcframework"
        echo "$BUILD_DIR/NotationCore.xcframework"
        ;;
    *) echo "usage: $0 [ios|ios-sim|mac|mac-service|xcframework]" >&2; exit 2 ;;
esac
