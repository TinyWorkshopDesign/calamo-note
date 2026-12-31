#!/bin/sh
# Gives the service inside a signed Calamo Note.app the rights of the app, and checks that the
# system lets it start.
#
#   scripts/sign-mac-service.sh <app>
#
# The keychain opens only to a bundle with a provisioning profile that allows it. The one of the
# app is good for the service too, that has the same identifier; Xcode would ask for another,
# and it takes an account to have it.
set -eu
app=$1
service="$app/Contents/Helpers/NotationSearch.bundle"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

codesign -d --extract-certificates="$work/certificate" "$app" 2>/dev/null
codesign -d --entitlements - --xml "$app" > "$work/rights.plist" 2>/dev/null
identity=$(shasum -a 1 "$work/certificate0" | cut -d ' ' -f 1)
cp "$app/Contents/embedded.provisionprofile" "$service/Contents/embedded.provisionprofile"
# The service first: the signature of the app covers it.
for bundle in "$service" "$app"; do
    codesign -f -s "$identity" -o runtime --generate-entitlement-der --entitlements "$work/rights.plist" "$bundle"
done
codesign --verify --deep --strict "$app"

# A good signature is not enough: the system can still refuse to start it.
"$service/Contents/MacOS/NotationSearch" --check || { echo "The system does not let the service of this build start." >&2; exit 1; }
