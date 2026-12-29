package io.github.bardiat94.lyrivo

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.concurrent.thread

/** On the phone: the televisions in the home network that show a number, and signing in for one. */
class Televisions(private val app: Context) {
    data class One(val name: String, val host: String, val port: Int)

    /** How far it is. */
    enum class Step { Number, Asking, Google, Giving, Done }

    val found = mutableStateMapOf<String, One>()
    var step by mutableStateOf(Step.Number)
        private set
    var trouble by mutableStateOf<String?>(null)
        private set

    private val nsd = app.getSystemService(NsdManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private var looking: NsdManager.DiscoveryListener? = null
    private var gone = false

    fun look() {
        if (looking != null) return
        looking = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(i: NsdServiceInfo) = resolve(i)
            override fun onServiceLost(i: NsdServiceInfo) { main.post { found.remove(i.serviceName) } }
            override fun onDiscoveryStarted(type: String) {}
            override fun onDiscoveryStopped(type: String) {}
            override fun onStartDiscoveryFailed(type: String, error: Int) { main.post { trouble = "The network could not be searched. Is Wi-Fi on?" } }
            override fun onStopDiscoveryFailed(type: String, error: Int) {}
        }.also { nsd.discoverServices(TELEVISIONS, NsdManager.PROTOCOL_DNS_SD, it) }
    }

    @Suppress("DEPRECATION")
    private fun resolve(i: NsdServiceInfo): Unit = nsd.resolveService(i, object : NsdManager.ResolveListener {
        override fun onServiceResolved(i: NsdServiceInfo) {
            val host = i.host?.hostAddress ?: return
            main.post { found[i.serviceName] = One(i.serviceName, host, i.port) }
        }

        // Android looks up one at a time.
        override fun onResolveFailed(i: NsdServiceInfo, error: Int) { if (error == NsdManager.FAILURE_ALREADY_ACTIVE && !gone) main.postDelayed({ resolve(i) }, 500) }
    })

    /** The number, then Google's page on this phone, then the cookie goes over. This phone's own sign-in stays as it is. */
    fun signIn(tv: One, number: String) {
        trouble = null
        step = Step.Asking
        thread(name = "television") {
            val r = runCatching {
                Engine.tvLink(tv.host, tv.port, number)
                main.post { step = Step.Google }
                val cookie = SignInActivity.ask(app).get()
                if (cookie == null) {
                    Engine.tvGive(null)
                    return@runCatching false
                }
                main.post { step = Step.Giving }
                Engine.tvGive(cookie)
                true
            }
            main.post {
                step = if (r.getOrDefault(false)) Step.Done else Step.Number
                trouble = r.exceptionOrNull()?.let { (it.message ?: "The television did not answer").trimEnd('.') + "." }
            }
        }
    }

    fun close() {
        gone = true
        looking?.let { runCatching { nsd.stopServiceDiscovery(it) } }
        looking = null
    }
}
