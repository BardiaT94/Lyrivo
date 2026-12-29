package io.github.bardiat94.lyrivo

import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.Process

/**
 * Prepares YouTube's player script in a process of its own. That takes some hundred megabytes
 * for a few seconds, all of which go back when the process ends.
 */
class PrepareService : Service() {
    override fun onBind(intent: Intent?): IBinder = object : Binder() {
        override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
            if (code != FIRST_CALL_TRANSACTION) return super.onTransact(code, data, reply, flags)
            val (rules, from, to) = List(3) { data.readString().orEmpty() }
            val trouble = runCatching { Engine.prepare(rules, from, to) }.exceptionOrNull()
            reply?.writeString(trouble?.let { it.message ?: it.toString() })
            return true
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        Process.killProcess(Process.myPid())
    }
}
