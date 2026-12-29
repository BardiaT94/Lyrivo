#!/bin/sh
# Builds the engine for Android and puts it where the app finds it.
#
#     tools/android-engine.sh                 # for phones and televisions
#     tools/android-engine.sh x86_64          # for the emulator
set -e
cd "$(dirname "$0")/.."
. tools/android-env.sh
[ $# -gt 0 ] || set -- arm64-v8a armeabi-v7a
for abi in "$@"; do
    case $abi in
        arm64-v8a) target=aarch64-linux-android ;;
        armeabi-v7a) target=armv7-linux-androideabi ;;
        x86_64) target=x86_64-linux-android ;;
        *) echo "not known: $abi" >&2; exit 1 ;;
    esac
    cargo build --locked --release --target $target -p mobile
    mkdir -p "android/app/src/main/jniLibs/$abi"
    cp "target/$target/release/liblyrivo_engine.so" "android/app/src/main/jniLibs/$abi/"
done
ls -la android/app/src/main/jniLibs/*
