#!/bin/sh
# Installs Beresta for this user on Linux: the app and the beresta command
# in ~/.local/bin, the icon, and a desktop entry, so Beresta appears among
# the applications. Run from the unpacked download, or by
# tools/install-app.sh after a build, with the folder holding the two
# programs and the icon as its argument.
#
# Usage: install.sh [folder]     (the folder of this script by default)
set -e

FROM="${1:-$(dirname "$0")}"
NAME="beresta"
TITLE="Beresta"
BIN="$HOME/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"

for program in beresta-app beresta; do
    if [ ! -x "$FROM/$program" ]; then
        echo "install: $FROM/$program is not there" >&2
        exit 1
    fi
done

mkdir -p "$BIN" "$DATA/applications" "$DATA/$NAME"
install -m 755 "$FROM/beresta-app" "$BIN/beresta-app"
install -m 755 "$FROM/beresta" "$BIN/beresta"
cp "$FROM/icon.png" "$DATA/$NAME/icon.png"
cat > "$DATA/applications/$NAME.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=$TITLE
Comment=Write and read a vault of notes
Exec=$BIN/beresta-app %f
Icon=$DATA/$NAME/icon.png
Categories=Office;TextEditor;
DESKTOP

# A background sync already running is restarted on the new build.
if systemctl --user is-active --quiet org.beresta.sync.service 2>/dev/null; then
    systemctl --user restart org.beresta.sync.service
fi

echo "installed $BIN/beresta-app and $BIN/beresta"
case ":$PATH:" in
    *":$BIN:"*) ;;
    *) echo "add $BIN to your PATH to run beresta from a terminal" ;;
esac
