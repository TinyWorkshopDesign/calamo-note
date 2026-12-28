#!/bin/sh
# Checks on the simulator of an iPad that a line of the Pencil goes on when iPadOS takes it
# from the view, and still ends when the app is left. Builds the app unless APP is a built one.
# test-pencil-input.sh [simulator id]
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=${WORK:-$HOME/.cache/build/notation/pencil-input}
device=${1:-$(xcrun simctl list devices available | sed -n 's/.*iPad Pro 11-inch.*(\([0-9A-F-]\{36\}\)).*/\1/p' | head -1)}
mkdir -p "$work/runner"
xcrun simctl bootstatus "$device" -b >/dev/null

xcrun --sdk iphonesimulator clang -arch arm64 -mios-simulator-version-min=18.0 -fobjc-arc -dynamiclib \
  -framework UIKit -framework Foundation "$root/apple/Tests/PencilInput/Stand.m" -o "$work/stand.dylib"
cat > "$work/runner/project.yml" <<YML
name: PencilInput
options: {deploymentTarget: {iOS: "18.0"}, bundleIdPrefix: design.tinyworkshop.test}
settings: {base: {SWIFT_VERSION: "5.0", GENERATE_INFOPLIST_FILE: YES}}
targets:
  Host: {type: application, platform: iOS, sources: [Host.swift]}
  PencilInputTests: {type: bundle.ui-testing, platform: iOS, sources: ["$root/apple/Tests/PencilInput/PencilInputTests.swift"], dependencies: [{target: Host}]}
schemes: {Tests: {build: {targets: {Host: all, PencilInputTests: [test]}}, test: {targets: [PencilInputTests]}}}
YML
echo 'import SwiftUI
@main struct Host: App { var body: some Scene { WindowGroup { Text("") } } }' > "$work/runner/Host.swift"
(cd "$work/runner" && xcodegen generate -q)
xcodebuild build-for-testing -project "$work/runner/PencilInput.xcodeproj" -scheme Tests -destination "id=$device" \
  -derivedDataPath "$work/runner/build" -quiet > "$work/runner.log" 2>&1 &
runner=$!
if [ -z "${APP:-}" ]; then
  xcodebuild -project "$root/apple/Notation.xcodeproj" -scheme Notation -destination "id=$device" \
    -derivedDataPath "$work/app" -quiet build > "$work/app.log" 2>&1
  APP=$work/app/Build/Products/Debug-iphonesimulator/Notation.app
fi
wait $runner

xcrun simctl install "$device" "$APP"
caches=$(xcrun simctl get_app_container "$device" design.tinyworkshop.notation data)/Library/Caches
# Only the libraries this test made before.
for name in normal taken left lost ruler edge eraser undo finger; do
  find "$caches" -maxdepth 1 -name "*pencil-$name" -exec rm -r {} +
done
TEST_RUNNER_STAND_LIBRARY="$work/stand.dylib" xcodebuild test-without-building -project "$work/runner/PencilInput.xcodeproj" \
  -scheme Tests -destination "id=$device" -derivedDataPath "$work/runner/build" > "$work/test.log" 2>&1 \
  || { grep -E "error:" "$work/test.log"; exit 1; }
python3 "$root/apple/Tests/PencilInput/check.py" "$caches"
