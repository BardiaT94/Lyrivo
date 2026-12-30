package io.github.bardiat94.lyrivo

import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.nio.ByteBuffer
import kotlin.math.sqrt

/** Covers in memory. The engine fetches them, keeps them on disk and makes them small. */
object Covers {
    private val MOST = (Runtime.getRuntime().maxMemory() / 6).coerceAtMost(72L shl 20)
    private const val AGAIN_MS = 60_000L
    const val LARGE = 1080

    /** One cover in one size, on its way or here. Only the main thread touches these. */
    class Slot(val url: String, val side: Int) {
        var bitmap: Bitmap? = null
        var picture by mutableStateOf<ImageBitmap?>(null)

        /** Goes up when it has to be asked for again. */
        var turn by mutableIntStateOf(0)
        var failed = 0L
        val waiting = mutableListOf<(Bitmap?) -> Unit>()
    }

    private val main = Handler(Looper.getMainLooper())
    private val slots = LinkedHashMap<Pair<String, Int>, Slot>(64, 0.75f, true)
    private var bytes = 0L

    /** The place for the cover at `url`, for a picture so many pixels wide. */
    fun slot(url: String, pixels: Int) = place(url, Engine.side(pixels))

    private fun place(url: String, side: Int): Slot {
        slots[url to side]?.let { s ->
            if (s.failed != 0L && SystemClock.elapsedRealtime() - s.failed > AGAIN_MS) ask(s)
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
    fun get(url: String, pixels: Int, then: (Bitmap?) -> Unit) = slot(url, pixels).wait(then)

    /** The same, larger than any place in the app: for a picture of a line. */
    fun large(url: String, then: (Bitmap?) -> Unit) = place(url, LARGE).wait(then)

    private fun Slot.wait(then: (Bitmap?) -> Unit) {
        if (bitmap != null || failed != 0L) then(bitmap) else waiting += then
    }

    /** From the engine's threads. */
    fun arrived(url: String, side: Int, pixels: ByteArray?, gone: Boolean) {
        val bitmap = pixels?.let {
            val n = sqrt(it.size / 4.0).toInt()
            Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(it)) }
        }
        val picture = bitmap?.asImageBitmap()
        main.post {
            val s = slots[url to side] ?: return@post
            when {
                bitmap != null -> {
                    s.bitmap = bitmap
                    s.picture = picture
                    bytes += bitmap.byteCount
                    trim()
                }
                // Its turn never came: whoever still shows its place asks again.
                gone && s.waiting.isEmpty() -> {
                    slots.remove(url to side)
                    s.turn++
                    return@post
                }
                gone -> return@post ask(s)
                else -> s.failed = SystemClock.elapsedRealtime()
            }
            s.waiting.toList().also { s.waiting.clear() }.forEach { it(bitmap) }
        }
    }

    private fun trim() {
        val oldest = slots.values.iterator()
        while (bytes > MOST && oldest.hasNext()) {
            val s = oldest.next()
            val b = s.bitmap ?: continue
            bytes -= b.byteCount
            oldest.remove()
        }
    }

    /** The app is out of sight and Android wants memory. */
    fun forget() = main.post {
        slots.values.removeAll { it.bitmap != null }
        bytes = 0
    }.let {}
}
