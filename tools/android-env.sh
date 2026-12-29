# The compilers of the Android NDK, for cargo: `. tools/android-env.sh`, then
# `cargo build --target aarch64-linux-android ...`.
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
ndk=${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* | sort -V | tail -1)}
llvm=$ndk/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin
# Android 8 and newer: the first with the sound system the player uses.
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
export CC_aarch64_linux_android="$llvm/aarch64-linux-android26-clang" CXX_aarch64_linux_android="$llvm/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$llvm/llvm-ar" RANLIB_aarch64_linux_android="$llvm/llvm-ranlib"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$llvm/aarch64-linux-android26-clang"
# Newer phones have memory pages of 16 KB.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
# For the bindings of the JavaScript engine.
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=${llvm%/bin}/sysroot --target=aarch64-linux-android26"
