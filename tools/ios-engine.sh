#!/bin/sh
# Builds the engine for iOS, on a Mac with Xcode, and puts it where the app finds it.
#
#     tools/ios-engine.sh                     # for an iPhone
#     tools/ios-engine.sh iphonesimulator     # for the simulator
#
# Then, for an app that is not signed yet:
#     xcodebuild -project ios/Lyrivo.xcodeproj -scheme Lyrivo -sdk iphoneos -configuration Release CODE_SIGNING_ALLOWED=NO
set -e
cd "$(dirname "$0")/.."
# Without it the C parts are built for the newest iOS only, and do not link.
export IPHONEOS_DEPLOYMENT_TARGET=17.0
[ $# -gt 0 ] || set -- iphoneos
for platform in "$@"; do
    case $platform in
        iphoneos) target=aarch64-apple-ios ;;
        iphonesimulator) target=aarch64-apple-ios-sim ;;
        *) echo "not known: $platform" >&2; exit 1 ;;
    esac
    cargo rustc --locked --release --target $target -p mobile --crate-type staticlib
    mkdir -p "ios/engine/$platform"
    cp "${CARGO_TARGET_DIR:-target}/$target/release/liblyrivo_engine.a" "ios/engine/$platform/"
done
