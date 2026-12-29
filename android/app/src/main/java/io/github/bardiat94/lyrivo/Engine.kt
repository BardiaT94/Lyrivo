package io.github.bardiat94.lyrivo

import android.content.Context

/** The engine in Rust, `crates/mobile/src/android.rs`. */
object Engine {
    init {
        System.loadLibrary("lyrivo_engine")
    }

    @JvmStatic external fun start(context: Context, host: Class<Host>, cache: String, data: String, config: String)

    /** Waits until something is new, and gives it as JSON. */
    @JvmStatic external fun news(): ByteArray
    @JvmStatic external fun ask(json: ByteArray)

    /** Where the song is, in ms. */
    @JvmStatic external fun position(): Long
    @JvmStatic external fun side(pixels: Int): Int
    @JvmStatic external fun askCover(url: String, side: Int)
    @JvmStatic external fun light(theme: String, accent: String, glass: Int): ByteArray
    @JvmStatic external fun colors(theme: String, accent: String): String
    @JvmStatic external fun themes(): String
    @JvmStatic external fun languages(): String

    // Signing in on a television through the phone: `crates/mobile/src/pair.rs`.
    @JvmStatic external fun tvOpen(): String
    @JvmStatic external fun tvNext(): String?
    @JvmStatic external fun tvClose()
    @JvmStatic external fun tvLink(host: String, port: Int, number: String)
    @JvmStatic external fun tvGive(cookie: String?)

    /** In the process of [PrepareService]. */
    @JvmStatic external fun prepare(rules: String, from: String, to: String)
}
