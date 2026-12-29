#!/usr/bin/env bash
# Builds the iPad app from this clone and installs it on the iPad, connected by cable or on the same network, as
# Xcode's Run does but from the shell: `make install-ipad`. The iPad is the one paired and available, or the one whose
# id `IPAD` names (`xcrun devicectl list devices` lists them). The build goes to its own folder under target/, so the
# app installed is always the one just built.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
derived="$root/target/apple/derived"
app="$derived/Build/Products/Debug-iphoneos/Beresta.app"

device="${IPAD:-$(xcrun devicectl list devices 2>/dev/null \
    | awk '/iPad/ && /physical/ && / available/' \
    | grep -oE '[0-9A-F]{8}-[0-9A-F]{16}' | head -n 1 || true)}"
if [[ -z "$device" ]]; then
    echo "No iPad is available: connect it and unlock it, or name it with IPAD=<id>." >&2
    exit 1
fi

cd "$root/platforms/apple"
xcodegen generate --quiet
# Debug signs and installs as Xcode's Run does; the engine inside is built for release on the iPad whatever the
# configuration, by build-engine.sh.
xcodebuild -scheme beresta -configuration Debug -destination "id=$device" -derivedDataPath "$derived" \
    -allowProvisioningUpdates -quiet build

# The connection to the iPad drops now and then mid-install, so the install is tried a few times.
installed=false
for attempt in 1 2 3 4 5; do
    if [[ "$installed" == false ]]; then
        said="$(xcrun devicectl device install app --device "$device" "$app" 2>&1 || true)"
        if [[ "$said" == *"App installed"* ]]; then
            installed=true
        else
            echo "The install did not finish (attempt $attempt); trying again." >&2
            sleep 5
        fi
    fi
done

if [[ "$installed" == true ]]; then
    echo "Installed Beresta on the iPad."
else
    echo "Beresta could not be installed on the iPad; see xcrun devicectl's own message by running it alone." >&2
    exit 1
fi
