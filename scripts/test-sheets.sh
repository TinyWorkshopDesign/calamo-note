#!/bin/zsh
# Checks that the settings, the sheet for a new notebook and those of tables show what is in them, by reading a
# picture of the window. Uses Debug builds for the test launch arguments.
#   test-sheets.sh mac [app]               a copy with an identifier and data of its own, never in
#                                          front, one at a time, and always closed at the end
#   test-sheets.sh <simulator id> [app]    the app in that simulator; SIZE=466x678 on an iPad for
#                                          the window of an iPhone, SCREEN=1 or 3 for one of
#                                          the two of an iPhone Duo
# Builds the app unless a built one is given. The terminal needs the permission to record the
# screen, and the one for accessibility for the small window of the Mac.
set -eu
root=${0:A:h:h}
where=$1 app=${2:-} work=${WORK:-$HOME/.cache/build/notation/sheets}
mkdir -p $work/shots
see=$work/see-${where:0:8}
xcrun swiftc -O $root/apple/Tests/Sheets/see.swift -o $see
bad=0

build() {  # destination, folder of the products
  xcodebuild -project $root/apple/Notation.xcodeproj -scheme Notation -configuration Debug -destination $1 \
    -derivedDataPath $work/build-$2 ONLY_ACTIVE_ARCH=YES ${@:3} build > $work/build-$2.log 2>&1 \
    || { grep error: $work/build-$2.log; exit 1 }
  app=$work/build-$2/Build/Products/Debug-$2/Notation.app
}

read_it() {  # name, words…: what is not there at once can still be on its way
  local try
  for try in {1..12}; do
    if picture $work/shots/$1.png 2> $work/$1.txt && $see text $work/shots/$1.png ${@:2} 2> $work/$1.txt; then
      echo "ok      $1"; return
    fi
    sleep 0.5
  done
  echo "FAILED  $1: $(cat $work/$1.txt)"; bad=1
}

typeset -A words=(
  settings "Settings|Done|Secure Notes|Assistants|Theme"
  theme "Theme|Apple Light|Apple Dark"
  new "New Notebook|Cancel|Create"
  insert "Insert PDF|Table|4 columns|4 rows"
  size "New Table|Cancel|4 columns|4 rows"
  error "Division by Zero|Go to B3|Edit Formula"
)
typeset -A opens=(settings "-showSettings main" theme "-showSettings theme" new "-showNew YES"
  insert "-openFirst YES -showInsert YES" size "-openFirst YES -showInsert size" error "-openFirst YES -testTables error -testCell 'Calcoli tecnici!B2' -testKeyboard NO")
sheets=(settings theme new insert size error)
common=(-testLibrary sheets -AppleLanguages "(en)" -AppleLocale en_US)

if [[ $where == mac ]]; then
  [[ -n $app ]] || build 'platform=macOS,variant=Mac Catalyst,arch=arm64' maccatalyst CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM=
  copy=$work/Sheets.app
  running() { pgrep -f "^$copy/Contents/MacOS/Notation" }
  close() {
    local i
    # A Mac app does not quit when asked while it shows a sheet.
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
  picture() { screencapture -x -o -l$($see window $(running)) $1 }
  for sheet in $sheets; do
    open -g -n $copy --args $common ${(Q)${(z)opens[$sheet]}}
    # Over the notebooks, with the search field of the toolbar, that the system shows in the same way.
    [[ $opens[$sheet] == *openFirst* ]] && behind=Sample || behind="Titles and contents"
    read_it mac-$sheet ${(s:|:)words[$sheet]} $behind
    if [[ $sheet == settings ]]; then
      if size=$($see size $(running) 500 400); then read_it mac-$sheet-$size Settings Done; else echo "skipped mac-$sheet small"; fi
    fi
    close
  done
else
  # The bar at the side of an iPhone Duo has the plus in its menu.
  [[ -z ${SCREEN:-} ]] || sheets=(${sheets:#insert})
  [[ -n $app ]] || build "id=$where" iphonesimulator
  id=design.tinyworkshop.notation
  xcrun simctl bootstatus $where -b >/dev/null
  xcrun simctl install $where $app
  trap "xcrun simctl terminate $where $id 2>/dev/null || true" EXIT; trap 'exit 1' INT TERM HUP
  picture() { xcrun simctl io $where screenshot ${SCREEN:+--display=$SCREEN} $1 >/dev/null }
  for sheet in $sheets; do
    xcrun simctl launch --terminate-running-process $where $id $common ${(Q)${(z)opens[$sheet]}} ${SIZE:+-testSize} ${SIZE:-} >/dev/null
    # The window takes its size a while after the start.
    [[ -z ${SIZE:-} ]] || sleep 3
    read_it ${where:0:8}-$sheet${SIZE:+-$SIZE}${SCREEN:+-screen$SCREEN} ${(s:|:)words[$sheet]}
  done
fi
exit $bad
