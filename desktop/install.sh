#!/bin/sh
# Builds Notation and installs it for this user: the program in ~/.local/bin, and what
# the desktop needs to show it among the others. Run it again to update.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
id=design.tinyworkshop.notation
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/build/notation/desktop}"

command -v cargo >/dev/null || { echo "Rust is needed: on Arch, sudo pacman -S --needed rust base-devel"; exit 1; }
cargo build --release --locked --manifest-path "$here/Cargo.toml"

# Beside the old one, then in its place: it may be running.
mkdir -p "$HOME/.local/bin" "$data/applications" "$data/icons/hicolor/1024x1024/apps"
cp "$CARGO_TARGET_DIR/release/notation" "$HOME/.local/bin/.notation.new"
mv "$HOME/.local/bin/.notation.new" "$HOME/.local/bin/notation"
cp "$here/../apple/Notation/Assets.xcassets/AppIcon.appiconset/light.png" "$data/icons/hicolor/1024x1024/apps/$id.png"
cat > "$data/applications/$id.desktop" <<END
[Desktop Entry]
Type=Application
Name=Notation
Comment=Handwritten notes
Comment[it]=Appunti a mano
Exec="$HOME/.local/bin/notation" %f
Icon=$id
Categories=Office;Education;
StartupWMClass=$id
END
echo "Installed. Open Notation from the menu, or with ~/.local/bin/notation"
