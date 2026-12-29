package io.github.bardiat94.lyrivo

import android.content.Context

/** The engine in Rust, `crates/mobile`. Every call waits: never on the main thread. */
object Engine {
    init {
        System.loadLibrary("lyrivo_engine")
    }

    @JvmStatic external fun start(context: Context, dir: String): String
    @JvmStatic external fun signIn(cookie: String): String
    @JvmStatic external fun check(): String
    @JvmStatic external fun play(song: String): String
    @JvmStatic external fun stop(): String
    @JvmStatic external fun status(): String
}
