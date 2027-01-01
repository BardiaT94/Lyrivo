package io.github.bardiat94.lyrivo

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.net.ConnectivityManager
import android.os.IBinder
import android.os.Parcel
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

/**
 * What the engine needs of Android. It calls these from threads of its own, by their names:
 * `crates/mobile/src/android.rs`. All but [cover] may take their time.
 */
object Host {
    lateinit var app: Context

    /** Google's page on a phone; on a television the phone does it. Null: nobody signed in. */
    @JvmStatic
    fun signIn(): String? = (if (isTelevision(app)) PairActivity.ask(app) else SignInActivity.ask(app)).get()

    @JvmStatic fun load(id: String): ByteArray? = Secrets.load(app, id)
    @JvmStatic fun save(id: String, session: ByteArray) = Secrets.save(app, id, session)
    @JvmStatic fun delete(id: String) = Secrets.delete(app, id)

    /** Whether this internet is paid by what goes through it. */
    @JvmStatic fun metered(): Boolean = app.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

    /** Before the microphone opens: whether it may. Somebody is asked the first time. */
    @JvmStatic fun hear(): Boolean = MainActivity.mayHear(app)

    /** Has the player script prepared in the process of [PrepareService]. */
    @JvmStatic
    fun prepare(rules: String, from: String, to: String) {
        val there = CompletableFuture<IBinder>()
        val line = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, binder: IBinder) = there.complete(binder).let {}
            override fun onServiceDisconnected(name: ComponentName) {}
            override fun onNullBinding(name: ComponentName) = there.cancel(true).let {}
        }
        check(app.bindService(Intent(app, PrepareService::class.java), line, Context.BIND_AUTO_CREATE)) { "Android did not start the helper" }
        val (data, reply) = Parcel.obtain() to Parcel.obtain()
        try {
            val binder = there.get(20, TimeUnit.SECONDS)
            for (s in arrayOf(rules, from, to)) data.writeString(s)
            check(binder.transact(IBinder.FIRST_CALL_TRANSACTION, data, reply, 0)) { "the helper did not answer" }
            reply.readString()?.let { error(it) }
        } finally {
            data.recycle()
            reply.recycle()
            app.unbindService(line)
        }
    }

    @JvmStatic fun cover(url: String, side: Int, pixels: ByteArray?, gone: Boolean) = Covers.arrived(url, side, pixels, gone)
}
