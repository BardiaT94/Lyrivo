package io.github.bardiat94.lyrivo

import android.content.Context
import android.content.Intent
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Bundle
import android.provider.Settings.Global
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.bardiat94.lyrivo.ui.PairScreen
import io.github.bardiat94.lyrivo.ui.Themed
import java.util.concurrent.CompletableFuture
import kotlin.concurrent.thread

/** How a television is found in the home network. */
const val TELEVISIONS = "_lyrivo._tcp"

/** On a television: a number to type into Lyrivo on the phone, which signs in for it. */
class PairActivity : ComponentActivity() {
    companion object {
        @Volatile
        private var answer: CompletableFuture<String?>? = null

        /** Opens it, and gives the cookie, or null when somebody went back. */
        fun ask(from: Context): CompletableFuture<String?> {
            answer?.complete(null)
            val a = CompletableFuture<String?>()
            answer = a
            from.startActivity(Intent(from, PairActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return a
        }
    }

    private val mine = answer
    private var number by mutableStateOf("")
    private var linked by mutableStateOf(false)
    private var seen: NsdManager.RegistrationListener? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState != null || mine == null) return finish()
        setContent { Themed { PairScreen(number, linked) { finish() } } }
        val (port, first) = Engine.tvOpen().split(" ")
        number = first
        show(port.toInt())
        thread(name = "pairing") {
            while (true) {
                val said = Engine.tvNext() ?: break
                val (what, rest) = said.substringBefore(' ') to said.substringAfter(' ', "")
                runOnUiThread {
                    when (what) {
                        "number" -> number = rest
                        "linked" -> linked = true
                        "lost" -> linked = false
                    }
                }
                if (what == "cookie") {
                    mine.complete(rest)
                    runOnUiThread(::finish)
                    break
                }
            }
        }
    }

    /** Lets phones in the same network find it, by the television's own name. */
    private fun show(port: Int) {
        val name = Global.getString(contentResolver, Global.DEVICE_NAME) ?: Build.MODEL
        val info = NsdServiceInfo().apply {
            serviceName = name
            serviceType = TELEVISIONS
            setPort(port)
        }
        seen = object : NsdManager.RegistrationListener {
            override fun onServiceRegistered(i: NsdServiceInfo) {}
            override fun onRegistrationFailed(i: NsdServiceInfo, error: Int) {}
            override fun onServiceUnregistered(i: NsdServiceInfo) {}
            override fun onUnregistrationFailed(i: NsdServiceInfo, error: Int) {}
        }.also { getSystemService(NsdManager::class.java).registerService(info, NsdManager.PROTOCOL_DNS_SD, it) }
    }

    override fun onDestroy() {
        super.onDestroy()
        seen?.let { runCatching { getSystemService(NsdManager::class.java).unregisterService(it) } }
        if (mine != null) Engine.tvClose()
        mine?.complete(null)
    }
}
