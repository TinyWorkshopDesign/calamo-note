#!/bin/sh
# Publishes a version: the computers that keep themselves up to date (scripts/update.sh)
# install it within a few hours.
#
#   scripts/release.sh key    makes the release key, once; asks for its password
#   scripts/release.sh v1.1   signs main as this version and publishes the tag
#
# The key stays on this computer, in ~/.ssh/calamo-release. Keep a copy somewhere safe:
# without it no computer accepts another version until update.sh is turned on again there.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
key=${CALAMO_RELEASE_KEY:-$HOME/.ssh/calamo-release}
signers="$root/scripts/release-signers"
who=release@calamo-note
cd "$root"

fail() { echo "$*" >&2; exit 1; }

case "${1:-}" in
    key)
        [ ! -e "$key" ] || fail "There is a key already: $key"
        [ ! -s "$signers" ] || fail "There is a release key already: scripts/release-signers"
        mkdir -p "$(dirname "$key")"
        ssh-keygen -t ed25519 -C "$who" -f "$key"
        echo "$who namespaces=\"git\" $(cut -d ' ' -f 1,2 "$key.pub")" > "$signers"
        echo "Now commit scripts/release-signers, and keep a copy of $key somewhere safe."
        exit ;;
    v*) tag=$1 ;;
    *) echo "usage: $0 [key|v<version>]" >&2; exit 2 ;;
esac

echo "$tag" | grep -qE '^v[0-9]+(\.[0-9]+){1,2}$' || fail "A version is like v1.1 or v1.1.2."
[ -f "$key" ] || fail "The release key is not here: $key"
grep -qF "$(cut -d ' ' -f 2 "$key.pub")" "$signers" || fail "The key is not the one of scripts/release-signers."
[ "$(git branch --show-current)" = main ] || fail "Versions are made of main."
[ -z "$(git status --porcelain --untracked-files=no)" ] || fail "There are changes that are not committed."
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse FETCH_HEAD)" ] || fail "main is not the same as on GitHub."
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then fail "$tag is there already."; fi

# The same number everywhere; Cargo wants three parts.
short=${tag#v}
full=$short
[ "$(echo "$short" | tr -cd . | wc -c)" -eq 2 ] || full=$short.0
for file in core/Cargo.toml desktop/Cargo.toml; do
    grep -qx "version = \"$full\"" $file || fail "$file does not say $full."
done
if grep 'MARKETING_VERSION:' apple/project.yml | grep -qvF "\"$short\""; then fail "apple/project.yml does not say $short everywhere."; fi
if grep 'MARKETING_VERSION = ' apple/Notation.xcodeproj/project.pbxproj | grep -qvE "= \"?$(echo "$short" | sed 's/\./\\./g')\"?;"; then fail "The Xcode project does not say $short: xcodegen generate."; fi

git -c gpg.format=ssh -c gpg.ssh.program=ssh-keygen -c user.signingkey="$key" tag -s -m "Calamo Note $short" "$tag"
git -c gpg.format=ssh -c gpg.ssh.allowedSignersFile="$signers" verify-tag "$tag"
git push -q origin "refs/tags/$tag"
echo "Published: $tag"
