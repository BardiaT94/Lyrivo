package io.github.bardiat94.lyrivo

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.LocaleList
import android.os.Looper
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.nio.ByteBuffer

/** The app itself, from its first moment on. */
@SuppressLint("StaticFieldLeak")
lateinit var application: Context

/** The engine in Rust, `crates/mobile/src/android.rs`. */
actual object Engine {
    init {
        System.loadLibrary("lyrivo_engine")
    }

    /** `host`: the class whose functions the engine calls. */
    @JvmStatic external fun start(context: Context, host: Class<*>, cache: String, data: String, config: String)

    /** Waits until something is new, and gives it as JSON. */
    @JvmStatic external fun news(): ByteArray
    @JvmStatic actual external fun ask(json: ByteArray)
    @JvmStatic actual external fun position(): Long
    @JvmStatic actual external fun side(pixels: Int): Int
    @JvmStatic actual external fun askCover(url: String, side: Int)
    @JvmStatic actual external fun light(theme: String, accent: String, glass: Int): ByteArray
    @JvmStatic actual external fun colors(theme: String, accent: String): String
    @JvmStatic actual external fun themes(): String
    @JvmStatic actual external fun languages(): String

    // Signing in on a television through the phone: `crates/mobile/src/pair.rs`.
    @JvmStatic external fun tvOpen(): String
    @JvmStatic external fun tvNext(): String?
    @JvmStatic external fun tvClose()
    @JvmStatic external fun tvLink(host: String, port: Int, number: String)
    @JvmStatic external fun tvGive(cookie: String?)

    /** In a process of its own. */
    @JvmStatic external fun prepare(rules: String, from: String, to: String)
}

class Preferences(app: Context) : Keeper {
    private val file = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
    override fun text(name: String, other: String) = file.getString(name, other) ?: other
    override fun number(name: String, other: Int) = file.getInt(name, other)
    override fun flag(name: String, other: Boolean) = file.getBoolean(name, other)
    override fun keep(name: String, value: String) = file.edit().putString(name, value).apply()
    override fun keep(name: String, value: Int) = file.edit().putInt(name, value).apply()
    override fun keep(name: String, value: Boolean) = file.edit().putBoolean(name, value).apply()
}

actual fun tongues() = LocaleList.getDefault().let { all -> List(all.size()) { all[it].run { Tongue(language, script, country) } } }

private val main = Handler(Looper.getMainLooper())

actual fun onMain(what: () -> Unit) { main.post(what) }

actual fun picture(pixels: ByteArray, width: Int, height: Int, from: Int) =
    Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(ByteBuffer.wrap(pixels, from, width * height * 4).slice()) }.asImageBitmap()

actual fun drawing(file: String) = application.assets.open(file).use { BitmapFactory.decodeStream(it) }.asImageBitmap()

actual val roomForCovers = (Runtime.getRuntime().maxMemory() / 6).coerceAtMost(72L shl 20)
actual val blurs = Build.VERSION.SDK_INT >= 31
actual fun animates() = ValueAnimator.areAnimatorsEnabled()
actual val knowsAccounts = true

private fun open(i: Intent) = application.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

actual fun browse(url: String) = runCatching { open(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }.isSuccess

actual fun send(text: String) = open(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null))

/** As a file that other apps may read. The one before it goes. */
actual suspend fun send(picture: ImageBitmap, name: String): Boolean {
    val file = runCatching {
        withContext(Dispatchers.Default) {
            val folder = File(application.cacheDir, "pictures").apply { deleteRecursively(); mkdirs() }
            File(folder, "$name.png").apply { outputStream().use { picture.asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) } }
        }
    }.getOrNull() ?: return false
    val uri = FileProvider.getUriForFile(application, application.packageName + ".pictures", file)
    val send = Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    // With it, the list of apps shows the picture.
    send.clipData = ClipData.newRawUri(null, uri)
    open(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
    return true
}
