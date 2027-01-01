#!/bin/sh
# Keeps Calamo Note up to date on Linux and on the Mac: looks for a newer version, builds
# it here and installs it. The app itself never uses the network.
#
#   scripts/update.sh on      look by itself, every three hours, from now on
#   scripts/update.sh off     not any more
#   scripts/update.sh now     look now
#   scripts/update.sh status  what is installed, and whether it looks by itself
#
# Only tags signed with the release key are taken (scripts/release.sh). The key is the one
# that was there when this was turned on, or that a version signed with it brought: who
# takes over the repository can not reach the computers that are up to date.
set -eu
umask 022
PATH="$PATH:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin"
export PATH

here=$(cd "$(dirname "$0")" && pwd)
source=${CALAMO_UPDATE_SOURCE:-https://github.com/TinyWorkshopDesign/calamo-note.git}
# No spaces in it: some build settings do not take them.
home=${CALAMO_UPDATE_HOME:-$HOME/.local/share/calamo-note-updates}
code="$home/source"
label=design.tinyworkshop.notation.update
agent="$HOME/Library/LaunchAgents/$label.plist"
units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
system=$(uname -s)

fail() { echo "$*" >&2; exit 1; }

tell() {
    echo "$1"
    # Only words of this script and checked version numbers get here.
    case $system in
        Darwin) osascript -e "display notification \"$1\" with title \"Calamo Note\"" >/dev/null 2>&1 || true ;;
        *) if command -v notify-send >/dev/null; then notify-send "Calamo Note" "$1" 2>/dev/null || true; fi ;;
    esac
}

installed() { cat "$home/installed" 2>/dev/null || echo v0.0; }

# What the app itself says; those before 1.1 can not on Linux, and are updated.
version_of_app() {
    case $system in
        Darwin) found=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "${NOTATION_APP:-/Applications/Calamo Note.app}/Contents/Info.plist" 2>/dev/null) || found= ;;
        *) found=$("$HOME/.local/bin/notation" --version 2>/dev/null) || found= ;;
    esac
    if echo "$found" | grep -qE '^[0-9]+(\.[0-9]+){1,2}$'; then echo "v$found"; else echo v0.0; fi
}

# Whether version $1 comes after $2: v1.10 after v1.9, v1.0.0 the same as v1.0.
is_newer() {
    printf '%s %s\n' "${1#v}" "${2#v}" | awk '{
        split($1, a, "."); split($2, b, ".")
        for (i = 1; i <= 3; i++) if (a[i] + 0 != b[i] + 0) exit !(a[i] + 0 > b[i] + 0)
        exit 1 }'
}

# The settings of the person must not change what counts as a good signature.
is_signed() {
    [ "$(git -C "$code" cat-file -t "refs/tags/$1")" = tag ] || return 1
    # An old signed tag under a new name is not a new version.
    [ "$(git -C "$code" cat-file tag "refs/tags/$1" | sed -n '/^$/q;s/^tag //p')" = "$1" ] || return 1
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git -C "$code" -c gpg.format=ssh -c gpg.ssh.program=ssh-keygen \
        -c gpg.ssh.allowedSignersFile="$home/signers" -c gpg.minTrustLevel=fully verify-tag "refs/tags/$1" >/dev/null 2>&1
}

keep_tools() { # $1: the scripts folder they are taken from
    for name in update.sh release-signers; do
        to=$name
        [ "$name" = release-signers ] && to=signers
        cp "$1/$name" "$home/.$to.new"
        mv "$home/.$to.new" "$home/$to"
    done
    chmod 755 "$home/update.sh"
}

look() { # $1: "asked", or "alone" when the timer does
    [ -s "$home/signers" ] || fail "Turn it on first: scripts/update.sh on"
    if ! mkdir "$home/busy" 2>/dev/null; then
        pid=$(cat "$home/busy/pid" 2>/dev/null || true)
        case $pid in
            ''|*[!0-9]*) ;;
            *) if [ "$pid" -gt 0 ] && kill -0 "$pid" 2>/dev/null; then fail "Another update is going on."; fi ;;
        esac
    fi
    echo $$ > "$home/busy/pid"
    trap 'rm -rf "$home/busy"' EXIT
    trap 'exit 1' INT TERM

    [ -d "$code/.git" ] || git init -q "$code"
    git -C "$code" fetch -q --force --prune --no-tags "$source" '+refs/tags/v*:refs/tags/v*' || fail "The versions can not be reached now."
    tag=$(git -C "$code" tag --list --sort=-v:refname | grep -E '^v[0-9]{1,6}(\.[0-9]{1,6}){1,2}$' | head -n 1 || true)
    now=$(installed)
    if [ -z "$tag" ] || ! is_newer "$tag" "$now"; then
        [ "$1" = alone ] || echo "Up to date: $now."
        return 0
    fi
    is_signed "$tag" || fail "$tag is not signed with the release key: it was not installed."
    # One that does not build is not tried again and again: once a day.
    if [ "$1" = alone ] && [ "$(cat "$home/failed" 2>/dev/null)" = "$tag" ] && [ -n "$(find "$home/failed" -mtime -1)" ]; then return 0; fi

    git -C "$code" checkout -q --force --detach "refs/tags/$tag"
    git -C "$code" clean -fdxq
    case $system in
        Darwin) installer="$code/scripts/install-mac.sh" ;;
        *) installer="$code/desktop/install.sh" ;;
    esac
    result=0
    "$installer" || result=$?
    case $result in
        0) ;;
        75) # Ready, but the app is open.
            if [ "$1" = asked ] || [ "$(cat "$home/waiting" 2>/dev/null)" != "$tag" ]; then tell "Version ${tag#v} is ready: it is installed once you quit the app."; fi
            echo "$tag" > "$home/waiting"
            return 0 ;;
        *)
            echo "$tag" > "$home/failed"
            tell "Version ${tag#v} could not be installed. The one you have is still there."
            return 1 ;;
    esac
    echo "$tag" > "$home/installed"
    rm -f "$home/failed" "$home/waiting"
    keep_tools "$code/scripts"
    tell "Updated to version ${tag#v}."
}

turn_on() {
    for tool in git ssh-keygen cargo; do command -v $tool >/dev/null || fail "$tool is needed."; done
    if [ "$here" != "$home" ]; then
        grep -q ssh- "$here/release-signers" 2>/dev/null || fail "There is no release key yet: see scripts/release.sh"
        mkdir -p "$home"
        keep_tools "$here"
        # Not the version of these files, that can be newer than the app.
        [ -f "$home/installed" ] || version_of_app > "$home/installed"
    fi
    case $system in
        Darwin)
            mkdir -p "$HOME/Library/LaunchAgents"
            cat > "$agent" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>$label</string>
	<key>ProgramArguments</key><array><string>/bin/sh</string><string>$home/update.sh</string><string>alone</string></array>
	<key>StartInterval</key><integer>10800</integer>
	<key>ProcessType</key><string>Background</string>
	<key>StandardOutPath</key><string>$home/log</string>
	<key>StandardErrorPath</key><string>$home/log</string>
</dict>
</plist>
END
            launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
            launchctl bootstrap "gui/$(id -u)" "$agent" ;;
        *)
            command -v systemctl >/dev/null || fail "Without systemd it can not look by itself: use scripts/update.sh now"
            mkdir -p "$units"
            cat > "$units/calamo-note-update.service" <<END
[Unit]
Description=Looks for a newer Calamo Note

[Service]
Type=oneshot
ExecStart=/bin/sh "$home/update.sh" alone
Nice=10
END
            cat > "$units/calamo-note-update.timer" <<END
[Unit]
Description=Looks for a newer Calamo Note

[Timer]
OnStartupSec=5min
OnUnitActiveSec=3h

[Install]
WantedBy=timers.target
END
            systemctl --user daemon-reload
            systemctl --user enable --now calamo-note-update.timer ;;
    esac
    echo "Calamo Note is kept up to date from now on. Installed: $(installed)."
}

turn_off() {
    case $system in
        Darwin)
            launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
            rm -f "$agent" ;;
        *)
            systemctl --user disable --now calamo-note-update.timer 2>/dev/null || true
            rm -f "$units/calamo-note-update.service" "$units/calamo-note-update.timer" ;;
    esac
    echo "Calamo Note does not look for updates by itself any more."
}

case "${1:-}" in
    on) turn_on ;;
    off) turn_off ;;
    now) look asked ;;
    alone) look alone ;;
    status)
        echo "Installed: $(installed)"
        if [ -f "$agent" ] || [ -f "$units/calamo-note-update.timer" ]; then echo "Looks by itself: yes"; else echo "Looks by itself: no"; fi ;;
    *) echo "usage: $0 [on|off|now|status]" >&2; exit 2 ;;
esac
