package io.github.bardiat94.lyrivo

import android.accounts.AccountManager
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.WindowInsets
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import java.util.concurrent.CompletableFuture

/**
 * Google's own sign-in page. First the phone's list of accounts, so that only the password
 * is left to type. The page forgets everything afterwards: the session is the engine's alone.
 */
class SignInActivity : Activity() {
    companion object {
        private const val HOME = "https://music.youtube.com/"
        private const val CHOOSE = 7

        @Volatile
        private var answer: CompletableFuture<String?>? = null

        /** Opens it, and gives the cookie, or null when the user went back. */
        fun ask(from: Context): CompletableFuture<String?> {
            answer?.complete(null)
            val a = CompletableFuture<String?>()
            answer = a
            from.startActivity(Intent(from, SignInActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return a
        }
    }

    private lateinit var frame: FrameLayout
    private var web: WebView? = null
    private val mine = answer

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        frame = FrameLayout(this).apply {
            // Google's page is white. Its top must not lie under the status bar, nor its
            // fields under the keyboard.
            setBackgroundColor(Color.WHITE)
            setOnApplyWindowInsetsListener { v, i ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val s = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
                    v.setPadding(s.left, s.top, s.right, s.bottom)
                } else {
                    @Suppress("DEPRECATION")
                    v.setPadding(0, i.systemWindowInsetTop, 0, i.systemWindowInsetBottom)
                }
                i
            }
        }
        setContentView(frame)
        if (state != null || mine == null) return finish()
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(AccountManager.newChooseAccountIntent(null, null, arrayOf("com.google"), null, null, null, null), CHOOSE)
        } catch (e: ActivityNotFoundException) {
            // A phone without Google's services.
            page(null)
        }
    }

    @Deprecated("The platform's own way; the app has no other results")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(request, result, data)
        if (request != CHOOSE) return
        val name = data?.getStringExtra(AccountManager.KEY_ACCOUNT_NAME)
        if (result == RESULT_OK && name != null) page(name) else finish()
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun page(email: String?) {
        val cookies = CookieManager.getInstance()
        cookies.removeAllCookies(null)
        web = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            // Google turns away pages inside of apps, which it knows by these words.
            settings.userAgentString = settings.userAgentString.replace("; wv", "").replace(Regex("Version/[0-9.]+ "), "")
            cookies.setAcceptThirdPartyCookies(this, true)
            webViewClient = object : WebViewClient() {
                override fun onPageFinished(view: WebView, url: String) {
                    val all = cookies.getCookie(HOME).orEmpty()
                    if (url.startsWith(HOME) && all.split("; ").any { it.startsWith("SAPISID=") }) {
                        mine?.complete(all)
                        finish()
                    }
                }
            }
            val hint = email?.let { "&Email=" + Uri.encode(it) }.orEmpty()
            loadUrl("https://accounts.google.com/ServiceLogin?service=youtube&continue=" + Uri.encode(HOME) + hint)
        }
        frame.addView(web)
    }

    @Deprecated("The page has its own way back")
    @SuppressLint("GestureBackNavigation")
    override fun onBackPressed() {
        val w = web
        if (w != null && w.canGoBack()) w.goBack() else @Suppress("DEPRECATION") super.onBackPressed()
    }

    override fun onDestroy() {
        super.onDestroy()
        web?.run {
            stopLoading()
            (parent as? FrameLayout)?.removeView(this)
            destroy()
        }
        web = null
        CookieManager.getInstance().removeAllCookies(null)
        WebStorage.getInstance().deleteAllData()
        mine?.complete(null)
    }
}
