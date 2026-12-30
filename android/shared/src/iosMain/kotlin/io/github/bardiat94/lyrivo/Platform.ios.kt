@file:OptIn(ExperimentalForeignApi::class, BetaInteropApi::class)

package io.github.bardiat94.lyrivo

import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asSkiaBitmap
import androidx.compose.ui.graphics.toComposeImageBitmap
import kotlinx.cinterop.BetaInteropApi
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.allocArrayOf
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.usePinned
import org.jetbrains.skia.ColorAlphaType
import org.jetbrains.skia.ColorType
import org.jetbrains.skia.EncodedImageFormat
import org.jetbrains.skia.Image
import org.jetbrains.skia.ImageInfo
import platform.Foundation.NSBundle
import platform.Foundation.NSData
import platform.Foundation.NSLocale
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.Foundation.NSUserDefaults
import platform.Foundation.countryCode
import platform.Foundation.create
import platform.Foundation.dataWithContentsOfFile
import platform.Foundation.languageCode
import platform.Foundation.preferredLanguages
import platform.Foundation.scriptCode
import platform.Foundation.writeToURL
import platform.UIKit.UIAccessibilityIsReduceMotionEnabled
import platform.UIKit.UIActivityViewController
import platform.UIKit.UIApplication
import platform.UIKit.UIImage
import platform.UIKit.popoverPresentationController
import platform.darwin.dispatch_async
import platform.darwin.dispatch_get_main_queue
import platform.posix.memcpy

/** What Swift does for the screens: it can call the engine's C functions, `crates/mobile/src/ios.rs`. */
interface Bridge {
    fun ask(json: String)
    fun position(): Long
    fun side(pixels: Int): Int
    fun askCover(url: String, side: Int)
    fun light(theme: String, accent: String, glass: Int): NSData
    fun colors(theme: String, accent: String): String
    fun themes(): String
    fun languages(): String
}

/** Set by Swift before anything is shown. */
lateinit var bridge: Bridge

actual object Engine {
    actual fun ask(json: ByteArray) = bridge.ask(json.decodeToString())
    actual fun position() = bridge.position()
    actual fun side(pixels: Int) = bridge.side(pixels)
    actual fun askCover(url: String, side: Int) = bridge.askCover(url, side)
    actual fun light(theme: String, accent: String, glass: Int) = bridge.light(theme, accent, glass).copied()
    actual fun colors(theme: String, accent: String) = bridge.colors(theme, accent)
    actual fun themes() = bridge.themes()
    actual fun languages() = bridge.languages()
}

/** What the engine tells, which Swift hands on from a thread of its own; whether it is about what plays. */
fun news(json: NSData) = try {
    Now.tell(json.copied())
} catch (e: Exception) {
    println("news that cannot be read: $e")
    false
}

/** A cover that came, or did not. */
fun cover(url: String, side: Int, pixels: NSData?, gone: Boolean) = Covers.arrived(url, side, pixels?.copied(), gone)

internal fun NSData.copied(): ByteArray {
    val all = ByteArray(length.toInt())
    if (all.isNotEmpty()) all.usePinned { memcpy(it.addressOf(0), bytes, length) }
    return all
}

private fun ByteArray.data(): NSData = memScoped { NSData.create(bytes = allocArrayOf(this@data), length = size.toULong()) }

class Preferences : Keeper {
    private val file = NSUserDefaults.standardUserDefaults
    override fun text(name: String, other: String) = file.stringForKey(name) ?: other
    override fun number(name: String, other: Int) = if (file.objectForKey(name) == null) other else file.integerForKey(name).toInt()
    override fun flag(name: String, other: Boolean) = if (file.objectForKey(name) == null) other else file.boolForKey(name)
    override fun keep(name: String, value: String) = file.setObject(value, name)
    override fun keep(name: String, value: Int) = file.setInteger(value.toLong(), name)
    override fun keep(name: String, value: Boolean) = file.setBool(value, name)
}

actual fun tongues() = NSLocale.preferredLanguages.map { name -> NSLocale(localeIdentifier = name as String).run { Tongue(languageCode, scriptCode.orEmpty(), countryCode.orEmpty()) } }

actual fun onMain(what: () -> Unit) = dispatch_async(dispatch_get_main_queue(), what)

actual fun picture(pixels: ByteArray, width: Int, height: Int, from: Int): ImageBitmap {
    val one = if (from == 0 && pixels.size == width * height * 4) pixels else pixels.copyOfRange(from, from + width * height * 4)
    return Image.makeRaster(ImageInfo(width, height, ColorType.RGBA_8888, ColorAlphaType.OPAQUE), one, width * 4).toComposeImageBitmap()
}

/** A file that lies in the app beside the program. */
internal fun asset(file: String) = checkNotNull(NSData.dataWithContentsOfFile("${NSBundle.mainBundle.bundlePath}/assets/$file")) { "$file is not in the app" }.copied()

actual fun drawing(file: String) = Image.makeFromEncoded(asset(file)).toComposeImageBitmap()

actual val roomForCovers = 72L shl 20
actual val blurs = true
actual fun animates() = !UIAccessibilityIsReduceMotionEnabled()
actual val knowsAccounts = false

actual fun browse(url: String): Boolean {
    val address = NSURL.URLWithString(url) ?: return false
    UIApplication.sharedApplication.openURL(address, options = mapOf<Any?, Any>(), completionHandler = null)
    return true
}

private fun share(what: Any) {
    var over = UIApplication.sharedApplication.keyWindow?.rootViewController ?: return
    while (true) over = over.presentedViewController ?: break
    val sheet = UIActivityViewController(listOf(what), null)
    // An iPad wants to know where it comes from.
    sheet.popoverPresentationController?.sourceView = over.view
    over.presentViewController(sheet, true, null)
}

actual fun send(text: String) = share(NSURL.URLWithString(text) ?: text)

private fun ImageBitmap.png() = Image.makeFromBitmap(asSkiaBitmap()).encodeToData(EncodedImageFormat.PNG)?.bytes

/** The cover for the lock screen, once it is here. */
fun artwork(url: String, then: (UIImage?) -> Unit) = Covers.get(url, 544) { c -> then(c?.png()?.let { UIImage(data = it.data()) }) }

actual suspend fun send(picture: ImageBitmap, name: String): Boolean {
    val png = picture.png() ?: return false
    val file = NSURL.fileURLWithPath(NSTemporaryDirectory() + "$name.png")
    if (!png.data().writeToURL(file, true)) return false
    share(file)
    return true
}
