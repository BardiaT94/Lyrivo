package io.github.bardiat94.lyrivo

import android.util.Log
import kotlin.concurrent.thread

/** Reads what the engine tells for as long as the process lives. `deck`: called after what plays changed; `loads`: after downloads did. */
fun follow(loads: () -> Unit, deck: () -> Unit) = thread(name = "news", isDaemon = true) {
    while (true) {
        try {
            val before = Now.downloads
            if (Now.tell(Engine.news())) deck()
            if (Now.downloads !== before) loads()
        } catch (e: Exception) {
            Log.e("Lyrivo", "news that cannot be read", e)
            Thread.sleep(500)
        }
        // Many small changes come at once: together they are one picture.
        Thread.sleep(12)
    }
}
