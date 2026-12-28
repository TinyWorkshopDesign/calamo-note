#!/bin/zsh
# Uses tables as a person does, in simulators at the same time.
#   test-tables.sh <simulator id>...       ONLY=testKeypad for one of the tests
#   test-tables.sh mac [app]               the same steps by themselves in a copy of the app with an
#                                          identifier and data of its own, not in front, closed at the end
# A picture of every step is in the result of each simulator, under $WORK.
set -u
root=${0:A:h:h} work=${WORK:-$HOME/.cache/build/notation/table-tests}
[[ $# -gt 0 ]] || { sed -n '3,5p' $0; exit 1 }
mkdir -p $work
if [[ $1 == mac ]]; then
  app=${2:-$work/build-mac/Build/Products/Debug-maccatalyst/Notation.app}
  [[ -n ${2:-} ]] || xcodebuild build -project $root/apple/Notation.xcodeproj -scheme Notation -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' \
    -derivedDataPath $work/build-mac CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM= NOTATION_BUILD_DIR=$work/core-mac > $work/build-mac.log 2>&1 \
    || { grep error: $work/build-mac.log; exit 1 }
  copy=$work/Tables.app
  running() { pgrep -f "^$copy/Contents/MacOS/Notation" }
  close() {
    running >/dev/null || return 0
    kill -TERM $(running)
    for i in {1..20}; do running >/dev/null || return 0; sleep 0.1; done
    kill -KILL $(running)
  }
  trap close EXIT; trap 'exit 1' INT TERM HUP
  close
  mkdir -p $copy/Contents
  # Without the service and the extensions, that would be registered.
  for part in Info.plist PkgInfo MacOS Resources; do ditto $app/Contents/$part $copy/Contents/$part; done
  plutil -replace CFBundleIdentifier -string design.tinyworkshop.notation.sheets $copy/Contents/Info.plist
  plutil -remove CFBundleDocumentTypes $copy/Contents/Info.plist >/dev/null || true
  codesign -f -s - --entitlements $root/apple/Notation/Notation-Mac.entitlements $copy/Contents/MacOS/NotationSearch $copy 2>/dev/null
  out=$work/mac-$(date +%m%d-%H%M%S).txt
  : > $out
  open -g -n --stdout $out $copy --args -testLibrary tables-$RANDOM$RANDOM -openFirst YES -testTableSteps YES -AppleLanguages "(${LANGUAGE:-en})" -AppleLocale ${LOCALE:-en_US}
  for i in {1..120}; do grep -q "^tables: end" $out && break; sleep 0.5; done
  if [[ -n ${PICTURE:-} ]]; then
    xcrun swiftc -O $root/apple/Tests/Sheets/see.swift -o $work/see
    screencapture -x -o -l$($work/see window $(running)) $PICTURE
  fi
  cat $out
  # Only what went well, and the times.
  [[ -z $(grep -v -E '^(tables: )?(ok|time: .*|end)$' $out) ]] && grep -q "^tables: end" $out
  exit
fi
xcodebuild build-for-testing -project $root/apple/Notation.xcodeproj -scheme Notation -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath $work/build ARCHS=arm64 CODE_SIGNING_ALLOWED=NO NOTATION_BUILD_DIR=$work/core > $work/build.log 2>&1 \
  || { grep error: $work/build.log; exit 1 }
# Touches of the Pencil, and a keyboard connected.
xcrun --sdk iphonesimulator clang -arch arm64 -mios-simulator-version-min=18.0 -fobjc-arc -dynamiclib -framework UIKit -framework Foundation \
  $root/apple/Tests/PencilInput/Stand.m -o $work/stand.dylib || exit 1
export TEST_RUNNER_STAND_LIBRARY=$work/stand.dylib
runs=($work/build/Build/Products/*.xctestrun(om[1]))
now=$(date +%m%d-%H%M%S)
typeset -A jobs_of
for id in $@; do
  xcodebuild test-without-building -xctestrun $runs -destination id=$id -parallel-testing-enabled NO \
    ${ONLY:+-only-testing:NotationUITests/TablesTests/$ONLY} -resultBundlePath $work/$now-${id:0:8}.xcresult > $work/${id:0:8}.log 2>&1 &
  pid=$!; jobs_of[$id]=$pid
done
bad=0
for id in $@; do
  wait $jobs_of[$id] || bad=1
  echo "== $id: $work/$now-${id:0:8}.xcresult"
  grep -E "^Test Case .*(passed|failed|skipped)|error:" $work/${id:0:8}.log
done
exit $bad
