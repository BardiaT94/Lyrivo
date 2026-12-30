#!/bin/sh
# Builds the screens, `android/shared`, for iOS and puts them where the app finds them. On a Mac with Xcode and a
# JDK of 17 or newer; Kotlin's own compiler for Apple comes by itself the first time, about 1 GB in ~/.konan.
#
#     tools/ios-screens.sh                     # for an iPhone
#     tools/ios-screens.sh iphonesimulator     # for the simulator
set -e
cd "$(dirname "$0")/.."
[ $# -gt 0 ] || set -- iphoneos
for platform in "$@"; do
    case $platform in
        iphoneos) kind=IosArm64 folder=iosArm64 ;;
        iphonesimulator) kind=IosSimulatorArm64 folder=iosSimulatorArm64 ;;
        *) echo "not known: $platform" >&2; exit 1 ;;
    esac
    (cd android && ./gradlew ":shared:linkReleaseFramework$kind" --console=plain)
    mkdir -p "ios/engine/$platform"
    rm -rf "ios/engine/$platform/Screens.framework"
    cp -R "android/shared/build/bin/$folder/releaseFramework/Screens.framework" "ios/engine/$platform/"
done
