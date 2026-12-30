package io.github.bardiat94.lyrivo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import kotlin.math.sqrt

/** Covers in memory. The engine fetches them, keeps them on disk and makes them small. */
object Covers {
    private const val AGAIN_MS = 60_000L
    const val LARGE = 1080

    /** One cover in one size, on its way or here. Only the main thread touches these. */
    class Slot(val url: String, val side: Int) {
        var picture by mutableStateOf<ImageBitmap?>(null)

        /** Goes up when it has to be asked for again. */
        var turn by mutableIntStateOf(0)
        var failed = 0L
        val waiting = mutableListOf<(ImageBitmap?) -> Unit>()
    }

    /** The one that was looked at last stands last. */
    private val slots = LinkedHashMap<Pair<String, Int>, Slot>()
    private var bytes = 0L

    /** The place for the cover at `url`, for a picture so many pixels wide. */
    fun slot(url: String, pixels: Int) = place(url, Engine.side(pixels))

    private fun place(url: String, side: Int): Slot {
        slots.remove(url to side)?.let { s ->
            slots[url to side] = s
            if (s.failed != 0L && millis() - s.failed > AGAIN_MS) ask(s)
            return s
        }
        return Slot(url, side).also {
            slots[url to side] = it
            ask(it)
        }
    }

    private fun ask(s: Slot) {
        s.failed = 0
        Engine.askCover(s.url, s.side)
    }

    /** Calls `then` on the main thread with the cover, once it is here, or with null. */
    fun get(url: String, pixels: Int, then: (ImageBitmap?) -> Unit) = slot(url, pixels).wait(then)

    /** The same, larger than any place in the app: for a picture of a line. */
    fun large(url: String, then: (ImageBitmap?) -> Unit) = place(url, LARGE).wait(then)

    private fun Slot.wait(then: (ImageBitmap?) -> Unit) {
        if (picture != null || failed != 0L) then(picture) else waiting += then
    }

    /** From the engine's threads. */
    fun arrived(url: String, side: Int, pixels: ByteArray?, gone: Boolean) {
        val picture = pixels?.let {
            val n = sqrt(it.size / 4.0).toInt()
            picture(it, n, n)
        }
        onMain {
            val s = slots[url to side] ?: return@onMain
            when {
                picture != null -> {
                    bytes += picture.bytes - (s.picture?.bytes ?: 0)
                    s.picture = picture
                    trim()
                }
                // Its turn never came: whoever still shows its place asks again.
                gone && s.waiting.isEmpty() -> {
                    slots.remove(url to side)
                    s.turn++
                    return@onMain
                }
                gone -> return@onMain ask(s)
                else -> s.failed = millis()
            }
            s.waiting.toList().also { s.waiting.clear() }.forEach { it(picture) }
        }
    }

    private val ImageBitmap.bytes get() = width * height * 4L

    private fun trim() {
        for ((key, s) in slots.toList()) {
            if (bytes <= roomForCovers) return
            bytes -= (s.picture ?: continue).bytes
            slots.remove(key)
        }
    }

    /** The app is out of sight and the system wants memory. */
    fun forget() = onMain {
        slots.filter { it.value.picture != null }.keys.forEach { slots.remove(it) }
        bytes = 0
    }
}
