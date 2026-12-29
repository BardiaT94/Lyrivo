package io.github.bardiat94.lyrivo

import android.accounts.AccountManager
import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.concurrent.thread

/** The proof: Google's page signs in, and a song plays, also with the screen off. */
class MainActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var said: TextView
    private lateinit var now: TextView
    private lateinit var page: LinearLayout
    private var web: WebView? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        said = TextView(this).apply { textSize = 15f; text = "Starting" }
        now = TextView(this).apply { textSize = 15f }
        page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            val p = (20 * resources.displayMetrics.density).toInt()
            setPadding(p, p * 3, p, p)
            // The app is drawn under the bars of the system: keep clear of them and the camera.
            setOnApplyWindowInsetsListener { v, i ->
                @Suppress("DEPRECATION")
                v.setPadding(p, p + i.systemWindowInsetTop, p, p + i.systemWindowInsetBottom)
                i
            }
            addView(button("1. Sign in with Google") { signIn() })
            addView(button("1b. Sign in with an account of this phone") { chooseAccount() })
            addView(button("2. Is the sign-in still good?") { ask { Engine.check() } })
            addView(button("3. Play a song") { play() })
            addView(button("Stop") { stop() })
            addView(said)
            addView(now)
        }
        setContentView(page)
        if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 1)
        ask { Engine.start(applicationContext, filesDir.path) }
        val tick = object : Runnable {
            override fun run() {
                thread { Engine.status().let { s -> main.post { now.text = s } } }
                main.postDelayed(this, 2000)
            }
        }
        main.postDelayed(tick, 2000)
    }

    private fun button(name: String, click: () -> Unit) = Button(this).apply {
        text = name
        isAllCaps = false
        setOnClickListener { click() }
    }

    private fun ask(what: () -> String) {
        said.text = "Working"
        thread { what().let { s -> main.post { said.text = s } } }
    }

    private fun play() {
        startForegroundService(Intent(this, PlayService::class.java))
        ask { Engine.play("9qnqYL0eNNI") }
    }

    private fun stop() {
        stopService(Intent(this, PlayService::class.java))
        ask { Engine.stop() }
    }

    /** The phone's own list of accounts, so that only the password is left to type. */
    @Suppress("DEPRECATION")
    private fun chooseAccount() {
        startActivityForResult(AccountManager.newChooseAccountIntent(null, null, arrayOf("com.google"), null, null, null, null), 7)
    }

    @Deprecated("Enough for the proof")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(request, result, data)
        val name = data?.getStringExtra(AccountManager.KEY_ACCOUNT_NAME)
        if (request != 7 || name == null) return
        // Android gives a link for signing in without a password only to Google's own apps
        // (tried 2026-12-29: "token unsupported"). The address at least need not be typed.
        signIn(name)
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun signIn(email: String? = null) {
        val cookies = CookieManager.getInstance()
        cookies.removeAllCookies(null)
        val home = "https://music.youtube.com/"
        web = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            // Google turns away pages inside of apps, which it knows by these words.
            settings.userAgentString = settings.userAgentString.replace("; wv", "").replace(Regex("Version/[0-9.]+ "), "")
            cookies.setAcceptThirdPartyCookies(this, true)
            webViewClient = object : WebViewClient() {
                override fun onPageFinished(view: WebView, url: String) {
                    val all = cookies.getCookie(home).orEmpty()
                    if (url.startsWith(home) && all.split("; ").any { it.startsWith("SAPISID=") }) {
                        close()
                        ask { Engine.signIn(all) }
                    }
                }
            }
            val hint = email?.let { "&Email=" + android.net.Uri.encode(it) }.orEmpty()
            loadUrl("https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F$hint")
        }
        // Google's page as well: its top must not lie under the status bar, nor its fields
        // under the keyboard.
        setContentView(android.widget.FrameLayout(this).apply {
            addView(web)
            setOnApplyWindowInsetsListener { v, i ->
                @Suppress("DEPRECATION")
                v.setPadding(0, i.systemWindowInsetTop, 0, i.systemWindowInsetBottom)
                i
            }
        })
    }

    /** Back to the buttons. The page forgets: the session belongs to the engine alone. */
    private fun close() {
        val old = web ?: return
        web = null
        (old.parent as? android.view.ViewGroup)?.removeView(old)
        setContentView(page)
        page.visibility = View.VISIBLE
        old.stopLoading()
        CookieManager.getInstance().removeAllCookies(null)
        WebStorage.getInstance().deleteAllData()
        old.destroy()
    }

    @Deprecated("The proof has only this one way back")
    override fun onBackPressed() {
        if (web != null) close() else @Suppress("DEPRECATION") super.onBackPressed()
    }
}
