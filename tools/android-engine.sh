#!/bin/sh
# Builds the engine for Android and puts it where the app finds it.
set -e
cd "$(dirname "$0")/.."
. tools/android-env.sh
cargo build --locked --release --target aarch64-linux-android -p mobile "$@"
to=android/app/src/main/jniLibs/arm64-v8a
mkdir -p $to
cp target/aarch64-linux-android/release/liblyrivo_engine.so $to/
ls -la $to
