#!/bin/bash
# Builds the engine for the iPad, or its simulator, as a static library, and
# generates its Swift bindings beside the app's sources. Xcode runs this
# before it compiles the app; `make apple` runs it for the simulator so the
# project can be generated before Xcode first builds.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
platform="${PLATFORM_NAME:-iphonesimulator}"
configuration="${CONFIGURATION:-Debug}"

case "$platform" in
    iphoneos) target="aarch64-apple-ios" ;;
    iphonesimulator) target="aarch64-apple-ios-sim" ;;
    *) echo "error: beresta builds for the iPad, not $platform" >&2; exit 1 ;;
esac

# On the iPad itself the engine is always built for release: unoptimized,
# a frame takes ten times as long, and scrolling stutters.
if [ "$configuration" = "Release" ] || [ "$platform" = "iphoneos" ]; then
    profile="release"
    flags=(--release)
else
    profile="debug"
    flags=()
fi

# The C the engine compiles targets the app's oldest iPadOS, as Xcode's own
# builds do.
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"

# rustup's toolchain carries the iPad's targets, whatever cargo the PATH
# finds first.
cargo=("$HOME/.cargo/bin/rustup" run stable cargo)

cd "$root"
"${cargo[@]}" build -p beresta-swift --lib --target "$target" ${flags[@]+"${flags[@]}"}

library="$root/target/$target/$profile/libberesta_swift.a"
destination="$root/target/apple/$platform"
mkdir -p "$destination"
cp "$library" "$destination/libberesta_swift.a"

# The bindings are generated on the Mac, so the generator is built for it,
# free of the iPad's settings that Xcode puts in the environment.
env -u SDKROOT -u IPHONEOS_DEPLOYMENT_TARGET -u PLATFORM_NAME \
    "${cargo[@]}" run -q -p beresta-swift --bin uniffi-bindgen -- \
    generate --library "$library" --language swift --out-dir "$here/Generated"
