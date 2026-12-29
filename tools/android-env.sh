# The compilers of the Android NDK, for cargo: `. tools/android-env.sh`, then
# `cargo build --target aarch64-linux-android ...`. Phones are aarch64, many televisions
# armv7, and the emulator on a PC x86_64.
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
ndk=${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* | sort -V | tail -1)}
llvm=$ndk/toolchains/llvm/prebuilt/$(uname -s | tr '[:upper:]' '[:lower:]')-x86_64/bin
export ANDROID_NDK_HOME="$ndk" ANDROID_NDK_ROOT="$ndk"
for both in aarch64-linux-android:aarch64-linux-android armv7-linux-androideabi:armv7a-linux-androideabi x86_64-linux-android:x86_64-linux-android; do
    rust=${both%%:*} clang=${both#*:}
    name=$(echo "$rust" | tr - _)
    big=$(echo "$name" | tr '[:lower:]' '[:upper:]')
    # Android 8 and newer: the first with the sound system the player uses.
    export "CC_$name=$llvm/${clang}26-clang" "CXX_$name=$llvm/${clang}26-clang++" "AR_$name=$llvm/llvm-ar" "RANLIB_$name=$llvm/llvm-ranlib"
    export "CARGO_TARGET_${big}_LINKER=$llvm/${clang}26-clang"
    # Newer phones have memory pages of 16 KB.
    export "CARGO_TARGET_${big}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
    # For the bindings of the JavaScript engine.
    export "BINDGEN_EXTRA_CLANG_ARGS_$name=--sysroot=${llvm%/bin}/sysroot --target=${clang}26"
done
