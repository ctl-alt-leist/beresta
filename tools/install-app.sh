#!/bin/sh
# Builds the app and installs it.
#
# On macOS it assembles Beresta.app and installs it to /Applications, replacing
# the contents of the copy there rather than the copy, so a Dock item that
# points at it keeps working and opens the new build. A running copy is asked
# to quit first (it saves on closing) and is reopened afterwards.
#
# On Linux it installs the program to ~/.local/bin with a desktop entry and
# the icon, so it appears among the applications.
#
# The beresta command goes in beside the app, so the background sync, which
# runs it, has the same build as the app.
#
# Usage: tools/install-app.sh [--no-build]
set -e
cd "$(dirname "$0")/.."

NAME="beresta"
# The name a person reads: the bundle in /Applications, the menu bar, the
# desktop entry. The rest is code and stays lowercase.
TITLE="Beresta"
EXECUTABLE="beresta-app"
BUILT="target/release/$EXECUTABLE"
COMMAND="target/release/beresta"
ICON_DIR="src/programs/app/icon"
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)

if [ "$1" != "--no-build" ]; then
    cargo build --release -p beresta-app -p beresta-cli
fi
if [ ! -x "$BUILT" ] || [ ! -x "$COMMAND" ]; then
    echo "install: no build at $BUILT; build first" >&2
    exit 1
fi

install_macos() {
    BUNDLE="target/release/bundle/$TITLE.app"
    TARGET="/Applications/$TITLE.app"

    rm -rf "$BUNDLE"
    mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"
    cp "$BUILT" "$BUNDLE/Contents/MacOS/$EXECUTABLE"
    cp "$COMMAND" "$BUNDLE/Contents/MacOS/beresta"
    # The icon, compiled to the asset catalog macOS 26 reads and an icon set
    # for the systems before it, by actool, which comes with Xcode.
    # actool takes its paths from where it was started, not from here.
    if xcrun --find actool > /dev/null 2>&1; then
        xcrun actool "$PWD/$ICON_DIR/AppIcon.icon" --compile "$PWD/$BUNDLE/Contents/Resources" \
            --platform macosx --minimum-deployment-target 11.0 --app-icon AppIcon \
            --output-partial-info-plist "$PWD/target/release/bundle/icon.plist" > /dev/null
    else
        # Without Xcode, the flat picture, as an icon set every macOS reads.
        ICONSET="target/release/bundle/AppIcon.iconset"
        rm -rf "$ICONSET"
        mkdir -p "$ICONSET"
        for SIZE in 16 32 128 256 512; do
            DOUBLE=$((SIZE * 2))
            sips -z "$SIZE" "$SIZE" "$ICON_DIR/icon.png" \
                --out "$ICONSET/icon_${SIZE}x${SIZE}.png" > /dev/null
            sips -z "$DOUBLE" "$DOUBLE" "$ICON_DIR/icon.png" \
                --out "$ICONSET/icon_${SIZE}x${SIZE}@2x.png" > /dev/null
        done
        iconutil -c icns "$ICONSET" -o "$BUNDLE/Contents/Resources/AppIcon.icns"
    fi
    cat > "$BUNDLE/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>$TITLE</string>
    <key>CFBundleDisplayName</key>
    <string>$TITLE</string>
    <key>CFBundleIdentifier</key>
    <string>org.beresta.app</string>
    <key>CFBundleExecutable</key>
    <string>$EXECUTABLE</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIconName</key>
    <string>AppIcon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.productivity</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
    # A bundle changed after linking must be signed again to run. macOS
    # keeps a permission given to the app, to iCloud Drive or to Documents,
    # against what its signature requires: signed by a developer identity,
    # that is the identifier and the team, which every build shares, so the
    # permission is given once; signed ad hoc, it is that one build, and each
    # install is asked again. The command is signed as the app, since the
    # background sync runs it and needs the permissions the app was given.
    IDENTITY="${BERESTA_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning \
        | awk '/"Apple Development/ { print $2; exit }')}"
    if [ -z "$IDENTITY" ]; then
        IDENTITY="-"
        echo "install: no Apple Development identity; signing ad hoc, so macOS" \
            "will ask for its permissions again" >&2
    fi
    codesign --force --sign "$IDENTITY" --identifier org.beresta.app \
        "$BUNDLE/Contents/MacOS/beresta"
    codesign --force --sign "$IDENTITY" "$BUNDLE"

    WAS_RUNNING=0
    if pgrep -xq "$EXECUTABLE"; then
        WAS_RUNNING=1
        osascript -e "tell application \"$TITLE\" to quit" > /dev/null 2>&1 || true
        for _ in 1 2 3 4 5 6 7 8 9 10; do
            pgrep -xq "$EXECUTABLE" || break
            sleep 0.5
        done
        if pgrep -xq "$EXECUTABLE"; then
            echo "install: $TITLE is still running; quit it and run again" >&2
            exit 1
        fi
    fi

    # Replace the bundle's contents rather than the bundle, keeping its path.
    mkdir -p "$TARGET"
    rsync -a --delete "$BUNDLE/" "$TARGET/"
    # Tell Finder and the Dock that the bundle, and its icon, changed.
    touch "$TARGET"
    /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$TARGET"
    echo "installed $TARGET ($(git rev-parse --short HEAD)$(git diff --quiet || echo '+changes'))"

    # The background sync, if it runs, starts again on the new build.
    if [ -f "$HOME/Library/LaunchAgents/org.beresta.sync.plist" ]; then
        launchctl kickstart -k "gui/$(id -u)/org.beresta.sync" > /dev/null 2>&1 || true
    fi

    if [ "$WAS_RUNNING" = 1 ]; then
        open "$TARGET"
    fi
}

install_linux() {
    # The same script the Linux download carries, given the build's folder.
    STAGE="target/release/linux"
    rm -rf "$STAGE"
    mkdir -p "$STAGE"
    cp "$BUILT" "$COMMAND" "$ICON_DIR/icon.png" "$STAGE/"
    platforms/linux/install.sh "$STAGE"
}

case "$(uname -s)" in
    Darwin) install_macos ;;
    Linux) install_linux ;;
    *) echo "install: no installer for $(uname -s)" >&2; exit 1 ;;
esac
