package io.github.bardiat94.lyrivo

import androidx.compose.ui.graphics.ImageBitmap
import kotlin.time.TimeSource

// What the screens need of the system they run on: Android's side is in `androidMain`, Apple's in `iosMain`.

/** The engine in Rust. */
expect object Engine {
    fun ask(json: ByteArray)

    /** Where the song is, in ms. */
    fun position(): Long

    /** The size a cover comes in for a place so many pixels wide. */
    fun side(pixels: Int): Int

    /** Sends for a cover, which arrives at [Covers.arrived]. */
    fun askCover(url: String, side: Int)
    fun light(theme: String, accent: String, glass: Int): ByteArray
    fun colors(theme: String, accent: String): String
    fun themes(): String
    fun languages(): String
}

/** A few small things that stay between runs. */
interface Keeper {
    fun text(name: String, other: String): String
    fun number(name: String, other: Int): Int
    fun flag(name: String, other: Boolean): Boolean
    fun keep(name: String, value: String)
    fun keep(name: String, value: Int)
    fun keep(name: String, value: Boolean)
}

/** A language of the device: "zh", "Hant", "TW". */
class Tongue(val language: String, val script: String, val country: String)

expect fun tongues(): List<Tongue>

expect fun onMain(what: () -> Unit)

/** A picture from its pixels: red, green, blue and alpha, from the byte at `from` on. */
expect fun picture(pixels: ByteArray, width: Int, height: Int, from: Int = 0): ImageBitmap

/** One of the files of `crates/app/assets`, as a picture. */
expect fun drawing(file: String): ImageBitmap

/** How many bytes of covers may be in memory. */
expect val roomForCovers: Long

/** Whether the system can blur what lies under glass. */
expect val blurs: Boolean

/** Whether things may move: somebody can turn that off for the whole device. */
expect fun animates(): Boolean

/** The device has accounts of its own to choose from before Google's page. */
expect val knowsAccounts: Boolean

/** Opens an address in the browser, or in the app that is there for it; whether something could. */
expect fun browse(url: String): Boolean

/** Hands words, or a picture under a name, to another app that somebody picks. */
expect fun send(text: String)
expect suspend fun send(picture: ImageBitmap, name: String): Boolean

private val start = TimeSource.Monotonic.markNow()

/** Goes on evenly, whatever the clock says. */
fun millis() = start.elapsedNow().inWholeMilliseconds + 1
