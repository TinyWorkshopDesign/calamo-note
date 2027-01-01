#!/bin/sh
# Checks scripts/update.sh and scripts/release.sh on Linux or on the Mac, with a repository,
# keys and a home folder of its own: nothing is built, installed or started.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$out"' EXIT
export HOME="$out/home" GIT_CONFIG_NOSYSTEM=1 CALAMO_UPDATE_SOURCE="$out/remote.git" CALAMO_RELEASE_KEY="$out/key"
unset XDG_CONFIG_HOME XDG_DATA_HOME CALAMO_UPDATE_HOME 2>/dev/null || true
mkdir -p "$HOME" "$out/bin"
# These write down that they were called.
for name in launchctl systemctl osascript notify-send; do
    printf '#!/bin/sh\necho "%s $*" >> "%s/calls"\n' $name "$out" > "$out/bin/$name"
done
# "on" wants it to be there; no version of this test needs it.
printf '#!/bin/sh\nexit 1\n' > "$out/bin/cargo"
chmod +x "$out/bin/"*
export PATH="$out/bin:$PATH"
# The app that is installed, on the Mac and on Linux.
export NOTATION_APP="$out/Calamo Note.app"
mkdir -p "$NOTATION_APP/Contents" "$HOME/.local/bin"
app_says() {
    printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>\n' "$1" > "$NOTATION_APP/Contents/Info.plist"
    printf '#!/bin/sh\n[ "$1" = --version ] && echo "%s"\n' "$1" > "$HOME/.local/bin/notation"
    chmod +x "$HOME/.local/bin/notation"
}
git config --global user.name test
git config --global user.email test@example.invalid
git config --global init.defaultBranch main
git config --global advice.detachedHead false

failures=0
check() { # $1 what, then a command that must succeed
    what=$1; shift
    if "$@" >/dev/null 2>&1; then echo "ok      $what"; else echo "FAILED  $what"; failures=$((failures + 1)); fi
}
refused() { ! "$@"; }
has() { [ "$(cat "$HOME/.local/share/calamo-note-updates/installed")" = "$1" ]; }
ran() { [ "$(cat "$out/installs" 2>/dev/null | wc -l | tr -d ' ')" = "$1" ]; }
says() { grep -q "$1" "$out/calls"; }

work="$out/work"
git init -q --bare "$CALAMO_UPDATE_SOURCE"
git init -q "$work"
git -C "$work" remote add origin "$CALAMO_UPDATE_SOURCE"
mkdir -p "$work/scripts" "$work/desktop" "$work/core" "$work/apple/Notation.xcodeproj"
cp "$root/scripts/update.sh" "$root/scripts/release.sh" "$work/scripts/"

# Installs by writing down its version; ends with what $out/result says.
installer='#!/bin/sh
result=$(cat "'$out'/result" 2>/dev/null || echo 0)
[ "$result" != 0 ] || cat "$(dirname "$0")/../version" >> "'$out'/installs"
exit "$result"'
echo "$installer" > "$work/scripts/install-mac.sh"
echo "$installer" > "$work/desktop/install.sh"
chmod +x "$work/scripts/"*.sh "$work/desktop/install.sh"

version() { # $1 like 1.1: written everywhere and pushed
    echo "$1" > "$work/version"
    for part in core desktop; do printf '[package]\nversion = "%s.0"\n' "$1" > "$work/$part/Cargo.toml"; done
    printf 'MARKETING_VERSION: "%s"\n' "$1" > "$work/apple/project.yml"
    printf 'MARKETING_VERSION = %s;\n' "$1" > "$work/apple/Notation.xcodeproj/project.pbxproj"
    git -C "$work" add -A
    git -C "$work" commit -q -m "Version $1"
    git -C "$work" push -q origin main
}
update="$HOME/.local/share/calamo-note-updates/update.sh"
publish() { git -C "$work" push -q --force origin "refs/tags/$1"; }

version 1.0
check "without a release key it can not be turned on" refused "$work/scripts/update.sh" on
ssh-keygen -q -t ed25519 -N '' -C release@calamo-note -f "$out/key"
echo "release@calamo-note namespaces=\"git\" $(cut -d ' ' -f 1,2 "$out/key.pub")" > "$work/scripts/release-signers"
version 1.0.1
version 1.0
check "a second key is refused" refused "$work/scripts/release.sh" key
# The files are of 1.0: what counts is the app.
app_says 'no version'
CALAMO_UPDATE_HOME="$out/first" "$work/scripts/update.sh" on >/dev/null 2>&1
check "an app that does not say its version is taken for an old one" grep -qx v0.0 "$out/first/installed"
app_says 0.9
CALAMO_UPDATE_HOME="$out/second" "$work/scripts/update.sh" on >/dev/null 2>&1
check "with newer files, the version installed is that of the app" grep -qx v0.9 "$out/second/installed"
app_says 1.0
check "it is turned on" "$work/scripts/update.sh" on
check "a timer is started" grep -qE 'launchctl bootstrap|systemctl --user enable' "$out/calls"
check "the version of the app is written down" has v1.0
git -C "$work" tag -a -m x v1.0 && publish v1.0
check "the same version is not installed again" "$update" now
check "nothing was installed" ran 0

version 1.1
check "a version that the files do not say is refused" refused "$work/scripts/release.sh" v1.2
check "a version is published" "$work/scripts/release.sh" v1.1
check "it is installed" "$update" now
check "it was, once" ran 1
check "it is written down" has v1.1
check "the person is told" says 'Updated to version 1.1'
check "a second time there is nothing to do" "$update" alone
check "nothing else was installed" ran 1

# What must not be installed.
version 1.2
git -C "$work" tag -a -m x v1.2 && publish v1.2
check "a tag that is not signed is refused" refused "$update" now
git -C "$work" tag -d v1.2 >/dev/null
git -C "$work" tag v1.2 && publish v1.2
check "a tag without a signature or a message is refused" refused "$update" now
git -C "$work" tag -d v1.2 >/dev/null
ssh-keygen -q -t ed25519 -N '' -C release@calamo-note -f "$out/other"
git -C "$work" -c gpg.format=ssh -c user.signingkey="$out/other" tag -s -m x v1.2 && publish v1.2
check "one signed with another key is refused" refused "$update" now
echo "release@calamo-note $(cut -d ' ' -f 1,2 "$out/other.pub")" > "$out/theirs"
git config --global gpg.ssh.allowedSignersFile "$out/theirs"
check "also if the settings of git accept it" refused "$update" now
git -C "$work" tag -d v1.2 >/dev/null
git -C "$work" push -q --force origin "$(git -C "$work" rev-parse refs/tags/v1.1):refs/tags/v9.0"
check "an old signed tag with a new name is refused" refused "$update" now
git -C "$work" push -q origin :refs/tags/v9.0 :refs/tags/v1.2
check "nothing of these was installed" ran 1
check "the version is still the same" has v1.1

# The app is open, then a failure, then it works.
check "another version is published" "$work/scripts/release.sh" v1.2
echo 75 > "$out/result"
check "with the app open it waits" "$update" alone
check "the version stays the old one" has v1.1
check "the person is asked to quit" says 'once you quit'
echo 1 > "$out/result"
check "a failure is told" refused "$update" alone
check "after a failure the old version stays" has v1.1
echo 0 > "$out/result"
check "alone, it is not tried again at once" "$update" alone
check "nothing was installed after the failure" ran 1
check "asked, it is" "$update" now
check "now it is installed" has v1.2

# v1.10 comes after v1.9.
version 1.9; "$work/scripts/release.sh" v1.9 >/dev/null 2>&1; "$update" now >/dev/null
mkdir -p "$HOME/.local/share/calamo-note-updates/busy"
version 1.10; "$work/scripts/release.sh" v1.10 >/dev/null 2>&1; "$update" now >/dev/null
check "1.10 comes after 1.9 and recovers from a stale lock" has v1.10
check "it is turned off" "$update" off
check "it does not look by itself any more" sh -c '"$1" status | grep -q "itself: no"' - "$update"

if [ $failures = 0 ]; then echo "All passed."; else echo "$failures failed."; exit 1; fi
