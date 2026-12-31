package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import io.github.bardiat94.lyrivo.Engine
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.json
import io.github.bardiat94.lyrivo.picture
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable

/** A color as the engine gives it: red, green, blue. */
typealias Rgb = List<Int>

fun Rgb.color() = Color(this[0], this[1], this[2])

/** The colors of a theme by their jobs, from `crates/core/src/theme.rs`. */
@Serializable
private data class Colors(
    val dark: Boolean, val crust: Rgb, val mantle: Rgb, val base: Rgb, val text: Rgb, val sub: Rgb,
    val accent: Rgb, val mark: Rgb, val accentText: Rgb, val fill: Rgb, val ink: Rgb,
)

class Look private constructor(val name: String, c: Colors) {
    constructor(name: String, accent: String) : this(name, json.decodeFromString<Colors>(Engine.colors(name, accent)))

    val dark = c.dark

    /** The window behind everything. */
    val crust = c.crust.color()

    /** Floating panels. */
    val mantle = c.mantle.color()
    val base = c.base.color()
    val text = c.text.color()
    val sub = c.sub.color()
    val accent = c.accent.color()

    /** The accent where it has to be seen on a panel: the line of the song. */
    val mark = c.mark.color()

    /** The accent for icons and words. */
    val accentText = c.accentText.color()

    /** Filled buttons, with `ink` on them. */
    val fill = c.fill.color()
    val ink = c.ink.color()

    /** Text at part strength, for fills that work on any panel. */
    fun veil(a: Float) = text.copy(alpha = a)
    val chosen = accent.copy(alpha = 0.26f)

    /** The page in the color of something, as strong as the words on it allow. The same as `tinted` in the engine. */
    fun tinted(hue: Color): Color {
        val word = text.luminance() + 0.05f
        fun clear(c: Color) = (c.luminance() + 0.05f).let { maxOf(it, word) / minOf(it, word) } >= 4.5f
        return listOf(0.26f, 0.20f, 0.15f, 0.10f, 0.05f).map { blend(hue, it) }.firstOrNull(::clear) ?: base
    }

    /** `t` of a color in the page's own, as the engine mixes them. */
    fun blend(hue: Color, t: Float) = Color(base.red + (hue.red - base.red) * t, base.green + (hue.green - base.green) * t, base.blue + (hue.blue - base.blue) * t)
}

@Serializable data class ThemeCard(val name: String, val dark: Boolean, val bg: Rgb, val panel: Rgb, val raised: Rgb, val accent: Rgb, val text: Rgb)
@Serializable data class AccentDot(val name: String, val color: Rgb)
@Serializable data class AllThemes(val themes: List<ThemeCard>, val accents: List<AccentDot>, val gone: Map<String, String> = mapOf()) {
    /** The theme of this name; for one that is gone, the one that looks most like it. */
    fun known(name: String) = gone[name] ?: name
}

val allThemes by lazy { json.decodeFromString<AllThemes>(Engine.themes()) }

/** Exo 2, and Vazirmatn for Persian and Arabic; the other scripts from the system. */
class Fonts(val body: FontFamily, val semi: FontFamily, val bold: FontFamily)

expect fun fonts(): Fonts

/** The font with Persian and Arabic letters that goes with one of ours; itself where the system takes them from the right one alone. */
expect fun persian(font: FontFamily?): FontFamily?

/** The same style with a font that has the letters of these words. */
fun TextStyle.of(words: String) = if (words.any(::right)) copy(fontFamily = persian(fontFamily)) else this

/** On a television: no finger, but a remote that moves from thing to thing. */
val LocalTelevision = staticCompositionLocalOf { false }
val LocalLook = staticCompositionLocalOf<Look> { error("no theme") }
val LocalFonts = staticCompositionLocalOf<Fonts> { error("no fonts") }

val look @Composable get() = LocalLook.current

/** Every text: its own direction, but lists stay in line on the left. */
private fun style(f: FontFamily, size: TextUnit) =
    TextStyle(fontFamily = f, fontSize = size, lineHeight = size * 1.3f, textAlign = TextAlign.Left, textDirection = TextDirection.Content)

@Composable fun body(size: Float = 15f) = style(LocalFonts.current.body, size.sp)
@Composable fun semi(size: Float = 15f) = style(LocalFonts.current.semi, size.sp)
@Composable fun bold(size: Float = 30f) = style(LocalFonts.current.bold, size.sp)

@Composable
fun Themed(content: @Composable () -> Unit) {
    val dark = when (Settings.mode) {
        "dark" -> true
        "light" -> false
        else -> isSystemInDarkTheme()
    }
    val theme = allThemes.known(if (dark) Settings.dark else Settings.light)
    val accent = Settings.accent
    val look = remember(theme, accent) { Look(theme, accent) }
    val fonts = remember { fonts() }
    CompositionLocalProvider(LocalLook provides look, LocalFonts provides fonts, content = content)
}

/** The window lit by the cover, made by the engine so that text on it stays easy to read. */
private const val SIDE = 128

private suspend fun lit(theme: String, accent: String, glass: Int): ImageBitmap = withContext(Dispatchers.Default) {
    val all = Engine.light(theme, accent, glass)
    val one = SIDE * SIDE * 4
    // The third picture: what a page lets through.
    picture(all, SIDE, SIDE, 2 * one)
}

/** The light behind a page. A new song's comes slowly over the one before. */
@Composable
fun Backdrop(modifier: Modifier) {
    val look = look
    val (accent, glass, turn) = Triple(Settings.accent, Settings.glass, Now.light)
    var before by remember { mutableStateOf<ImageBitmap?>(null) }
    var now by remember { mutableStateOf<ImageBitmap?>(null) }
    val way = remember { Animatable(1f) }
    LaunchedEffect(look.name, accent, glass, turn) {
        val new = lit(look.name, accent, glass)
        before = now
        now = new
        way.snapTo(if (before == null) 1f else 0f)
        way.animateTo(1f, tween(500))
        before = null
    }
    Canvas(modifier) {
        drawRect(look.base)
        before?.let { whole(it, 1f) }
        now?.let { whole(it, way.value) }
    }
}

/** It stays a square, as on the desktop: the middle of it is seen, never the whole pulled long. */
private fun DrawScope.whole(i: ImageBitmap, alpha: Float) {
    val side = (1.24f * size.maxDimension).toInt()
    drawImage(i, dstOffset = IntOffset((size.width.toInt() - side) / 2, (size.height.toInt() - side) / 2), dstSize = IntSize(side, side), alpha = alpha, filterQuality = FilterQuality.High)
}

fun mix(a: Color, b: Color, t: Float) = lerp(a, b, t)

/** How large the window is. */
@Composable
fun window(): DpSize = LocalWindowInfo.current.containerSize.let { with(LocalDensity.current) { DpSize(it.width.toDp(), it.height.toDp()) } }
