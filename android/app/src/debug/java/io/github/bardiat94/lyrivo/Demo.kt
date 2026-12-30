package io.github.bardiat94.lyrivo

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import java.io.File
import java.net.ServerSocket
import java.net.Socket
import java.nio.ByteBuffer
import kotlin.concurrent.thread

/** Only in the debug and bench builds: shows made-up songs from a file, as if the engine had told them. `tools/android-demo.py` makes it. */
class Demo : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val television = intent.getIntExtra("television", 0)
        if (television != 0) return relay(context.applicationContext, television)
        if (intent.getBooleanExtra("prepare", false)) return prepare(context.applicationContext)
        val file = File(context.getExternalFilesDir(null), "demo.json")
        if (!file.exists()) return
        Ask.engine = { Log.i("Lyrivo", "asked: ${String(it)}") }
        covers()
        thread {
            Now.tell(file.readBytes())
            val (deck, since) = Now.deck to SystemClock.elapsedRealtime()
            Now.clock = { deck.ms + if (deck.on) SystemClock.elapsedRealtime() - since else 0 }
        }
    }

    /** Has the player script `files/base.js` prepared as the engine would, and says how long it took. */
    private fun prepare(app: Context) = thread {
        val (from, to) = File(app.filesDir, "base.js") to File(app.filesDir, "ready.js")
        val since = SystemClock.elapsedRealtime()
        val r = runCatching { Host.prepare(File(app.filesDir, "rules").path, from.path, to.path) }
        Log.i("Lyrivo", "prepared ${to.length()} bytes after ${SystemClock.elapsedRealtime() - since} ms, ${r.exceptionOrNull()}")
    }.let {}

    /** A television in another emulator, whose port `adb forward` has on the computer, as if it were in this network. */
    private fun relay(app: Context, port: Int) {
        val door = ServerSocket(0)
        thread {
            while (true) {
                val here = door.accept()
                val there = Socket("10.0.2.2", port)
                for ((a, b) in listOf(here to there, there to here)) thread {
                    runCatching { a.getInputStream().copyTo(b.getOutputStream(), 1) }
                    runCatching { b.close() }
                }
            }
        }
        val info = NsdServiceInfo().apply { serviceName = "Living room"; serviceType = TELEVISIONS; setPort(door.localPort) }
        app.getSystemService(NsdManager::class.java).registerService(info, NsdManager.PROTOCOL_DNS_SD, object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(i: NsdServiceInfo) {}
            override fun onRegistrationFailed(i: NsdServiceInfo, error: Int) {}
            override fun onServiceUnregistered(i: NsdServiceInfo) {}
            override fun onUnregistrationFailed(i: NsdServiceInfo, error: Int) {}
        })
    }

    /** Plain shapes, one for each song. */
    private fun covers() {
        val colors = intArrayOf(0x6c8fb8, 0xc98b5e, 0x5f9e8f, 0xd0a13f, 0xa86f9c, 0x5d7f5a, 0x7e86c4, 0xb85f63, 0x7fa65a, 0xc4705a)
        for ((k, c) in colors.withIndex()) for (side in if (k % 2 == 0 && k < 4) intArrayOf(96, 192, 320, 544, Covers.LARGE) else intArrayOf(96, 192, 320, 544)) {
            val b = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
            Canvas(b).run {
                drawColor(c or (0xff shl 24))
                scale(side / 100f, side / 100f)
                val light = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x88ffffff.toInt() }
                val dark = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x8011111b.toInt() }
                if (k % 3 == 0) drawCircle(50f, 58f, 30f, light) else drawRect(24f, 24f, 60f + 5 * k, 100f, light)
                drawRect(0f, 70f, 100f, 100f, dark)
            }
            val bytes = ByteBuffer.allocate(b.byteCount).also(b::copyPixelsToBuffer).array()
            if (side == Covers.LARGE) Covers.large("made-up:$k") {} else Covers.slot("made-up:$k", side)
            Handler(Looper.getMainLooper()).postDelayed({ Covers.arrived("made-up:$k", side, bytes, false) }, 700)
        }
    }
}
