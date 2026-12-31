#!/bin/sh
# Builds Calamo Note for this Mac and puts it in Applications, signed by the same team as
# the copy that is there: with another one it would lose its settings and Touch ID.
#
#   NOTATION_TEAM=<team> scripts/install-mac.sh   the first time
#   scripts/install-mac.sh                        then
#
# Ends with 75 if everything is ready but the app is open: run it again once it is closed.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
app=${NOTATION_APP:-/Applications/Calamo Note.app}
derived="${NOTATION_BUILD_DIR:-$HOME/.cache/build/notation}/mac-install"
new="$derived/Build/Products/Release-maccatalyst/Notation.app"
service="gui/$(id -u)/design.tinyworkshop.notation.search"

team_of() { codesign -dv "$1" 2>&1 | sed -n 's/^TeamIdentifier=//p' | grep -v '^not set$' || true; }
is_open() { pgrep -f "^$app/Contents/MacOS/Notation( |\$)" >/dev/null; }

team=${NOTATION_TEAM:-}
[ -n "$team" ] || team=$(team_of "$app")
[ -n "$team" ] || { echo "Which team signs it? NOTATION_TEAM=<team> $0" >&2; exit 1; }

# What was built while the app was open is not built again.
state="$(git -C "$root" rev-parse HEAD 2>/dev/null || true) $team"
[ -z "$(git -C "$root" status --porcelain 2>/dev/null || echo unknown)" ] || state=
if [ -z "$state" ] || [ ! -d "$new" ] || [ "$(cat "$derived/built" 2>/dev/null)" != "$state" ]; then
    mkdir -p "$derived"
    rm -f "$derived/built"
    xcodebuild -quiet -project "$root/apple/Notation.xcodeproj" -scheme Notation -configuration Release \
        -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' -derivedDataPath "$derived" \
        DEVELOPMENT_TEAM="$team" NOTATION_MAC_ENTITLEMENTS=Notation-Mac-Signed -allowProvisioningUpdates build
    "$root/scripts/sign-mac-service.sh" "$new"
    [ "$(team_of "$new")" = "$team" ] || { echo "It was signed by another team." >&2; exit 1; }
    echo "$state" > "$derived/built"
fi

if is_open; then echo "Calamo Note is open."; exit 75; fi

# Beside the old one, then in its place.
folder=$(dirname "$app")
next="$folder/.calamo-note.new"
old="$folder/.calamo-note.old"
rm -rf "$next" "$old"
ditto "$new" "$next"
if [ -e "$app" ]; then mv "$app" "$old"; fi
if ! mv "$next" "$app"; then
    [ ! -e "$old" ] || mv "$old" "$app"
    exit 1
fi
rm -rf "$old" "$new" "$derived/built"
# The service still runs from the old one. If its place in the app changed, the app registers it
# again when it is opened.
if [ -z "${NOTATION_APP:-}" ]; then launchctl kickstart -k "$service" 2>/dev/null || true; fi
echo "Installed: $app"
echo "Open it once, if Always Ready is on: it puts the new service in place of the old one."
