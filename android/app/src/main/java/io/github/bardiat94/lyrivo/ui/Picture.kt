package io.github.bardiat94.lyrivo.ui

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import io.github.bardiat94.lyrivo.Covers
import io.github.bardiat94.lyrivo.Lyrics
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.Track
import io.github.bardiat94.lyrivo.Translation
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import java.io.File
import kotlin.coroutines.resume
import kotlin.math.exp
import kotlin.math.roundToInt

/*
 * The picture of a few lines of a song, as the desktop makes it (`crates/app/src/picture.rs`):
 * the same three looks and the same sizes, which are counted in hundredths of the width.
 */

private const val WIDTH = 1080
private const val HEIGHT = 1350
private const val U = WIDTH / 100f
private const val EDGE = 8.5f

/** So many lines fit into it. */
private const val MOST = 4
private val NIGHT = Color(0xff0b0b12)

/** `Light`: the light of the cover. `Verses`: its color only, and the song's lines as a bar. */
enum class PictureLook { Light, Cover, Verses }

/** The look chosen last, for as long as the app runs. */
private var chosen by mutableStateOf(PictureLook.Light)

/** A line of the song in the bar. */
private class Bar(val long: Float, val verse: Boolean, val on: Boolean)

/** A cover, its light behind white letters, and its color. */
private class Lit(val cover: ImageBitmap?, val light: ImageBitmap?, val color: Color)

private class Written(val text: TextLayoutResult, val above: Float, val seen: Float)

/** Everything laid out at the full size; what is on the screen is the same, drawn smaller. */
private class Picture(val look: PictureLook, val lit: Lit, val lines: List<List<Written>>, val title: TextLayoutResult, val by: TextLayoutResult, val name: TextLayoutResult, val bar: List<Bar>)

private fun toward(a: Color, b: Color, t: Float) = Color(a.red + (b.red - a.red) * t, a.green + (b.green - a.green) * t, a.blue + (b.blue - a.blue) * t)

private val LINE = Density(1f, 1f)

private fun TextMeasurer.laid(words: String, f: FontFamily, size: Float, high: Float, right: Boolean = false, room: Float = 100 - 2 * EDGE, one: Boolean = false) = measure(
    words, TextStyle(fontFamily = f, fontSize = (size * U).sp, lineHeight = (size * U * high).sp, textAlign = if (right) TextAlign.Right else TextAlign.Left, textDirection = TextDirection.Content, lineBreak = LineBreak.Heading),
    if (one) TextOverflow.Ellipsis else TextOverflow.Clip, !one, if (one) 1 else Int.MAX_VALUE,
    constraints = if (one) Constraints(maxWidth = (room * U).toInt()) else Constraints.fixedWidth((room * U).toInt()), layoutDirection = LayoutDirection.Ltr, density = LINE,
)

private fun tall(lines: List<List<Written>>) = lines.sumOf { l -> l.sumOf { (it.above + it.text.size.height).toDouble() } }.toFloat() + 3 * U * (lines.size - 1).coerceAtLeast(0)

/** The lines as large as they can be: few and short ones are larger. */
private fun fitting(m: TextMeasurer, fonts: Fonts, look: PictureLook, lines: List<Pair<String, String?>>, room: Float): List<List<Written>> {
    val two = lines.any { it.second != null }
    val sizes = when {
        look == PictureLook.Cover && two -> listOf(6.6f, 5.6f, 4.6f, 4.6f)
        look == PictureLook.Cover -> listOf(9.6f, 8f, 6.6f, 5.6f)
        two -> listOf(7.6f, 7.6f, 6.2f, 6.2f)
        else -> listOf(11.5f, 9.4f, 8f, 7f)
    }
    var size = sizes[lines.size.coerceIn(1, MOST) - 1]
    while (true) {
        val all = lines.map { (large, small) ->
            val right = rtl(large)
            listOfNotNull(Written(m.laid(large, fonts.bold, size, 1.2f, right), 0f, 1f), small?.let { Written(m.laid(it, fonts.semi, size * 0.56f, 1.3f, right), size * U * 0.14f, 0.8f) })
        }
        // A word wider than the picture is broken in two: smaller letters keep it whole.
        val whole = lines.zip(all).all { (l, s) -> s[0].text.run { (0 until lineCount - 1).all { r -> l.first.getOrNull(getLineEnd(r) - 1)?.isWhitespace() != false } } }
        if (whole && tall(all) <= room * U || size < 2.6f) return all
        size *= 0.94f
    }
}

private fun picture(m: TextMeasurer, fonts: Fonts, look: PictureLook, lit: Lit, song: Track, lines: List<Pair<String, String?>>, bar: List<Bar>): Picture {
    val name = m.laid("Lyrivo", fonts.bold, 3.7f, 1.25f, one = true)
    val room = 100 - 2 * EDGE - name.size.width / U - 5.6f - 1.4f - 3f - if (look == PictureLook.Cover || lit.cover == null) 0f else 17.4f
    return Picture(look, lit, fitting(m, fonts, look, lines, when (look) { PictureLook.Light -> 90f; PictureLook.Cover -> 53f; PictureLook.Verses -> 79f }), m.laid(song.title, fonts.bold, 4.5f, 1.25f, room = room, one = true), m.laid(song.by, fonts.body, 3.7f, 1.25f, room = room, one = true), name, bar)
}

/** Draws it into a place of 1080 by 1350. */
private fun DrawScope.draw(p: Picture) {
    val whole = Size(WIDTH.toFloat(), HEIGHT.toFloat())
    val bright = toward(Color.White, p.lit.color, 0.45f)
    if (p.look == PictureLook.Light && p.lit.light != null) drawImage(p.lit.light, dstSize = IntSize(WIDTH, HEIGHT), filterQuality = FilterQuality.High) else drawRect(toward(NIGHT, p.lit.color, 0.34f), size = whole)
    if (p.look == PictureLook.Cover) p.lit.cover?.let { c ->
        val high = (70 * U).toInt()
        val part = (c.height * 0.7f).toInt()
        drawIntoCanvas { it.saveLayer(Rect(0f, 0f, whole.width, high.toFloat()), Paint()) }
        drawImage(c, IntOffset(0, (c.height - part) / 2), IntSize(c.width, part), dstSize = IntSize(WIDTH, high), filterQuality = FilterQuality.High)
        drawRect(Brush.verticalGradient(0.62f to Color.Black, 1f to Color.Transparent, endY = high.toFloat()), size = Size(whole.width, high.toFloat()), blendMode = BlendMode.DstIn)
        drawIntoCanvas { it.restore() }
    }
    val high = tall(p.lines)
    var y = when (p.look) {
        PictureLook.Light -> 8 * U + (90 * U - high) / 2
        PictureLook.Cover -> 99 * U - high
        PictureLook.Verses -> 10 * U
    }
    for (l in p.lines) {
        for (s in l) {
            drawText(s.text, if (p.look == PictureLook.Verses) bright else Color.White, Offset(EDGE * U, y + s.above), s.seen)
            y += s.above + s.text.size.height
        }
        y += 3 * U
    }
    if (p.look == PictureLook.Verses) bar(p.bar, bright)
    foot(p)
}

/** The song as a bar of its lines, the ones in the picture lit. */
private fun DrawScope.bar(all: List<Bar>, bright: Color) {
    val whole = 100 - 2 * EDGE
    val gap = (whole / all.size.coerceAtLeast(1) * 0.3f).coerceAtMost(1.1f)
    val verses = all.drop(1).count { it.verse }
    val wider = minOf(gap * 1.5f, whole * 0.2f / verses.coerceAtLeast(1))
    val room = whole - gap * (all.size - 1) - wider * verses
    val long = all.sumOf { it.long.toDouble() }.toFloat().coerceAtLeast(0.001f)
    var x = EDGE
    all.forEachIndexed { k, b ->
        if (k > 0) x += gap + if (b.verse) wider else 0f
        val wide = b.long / long * room
        val high = if (b.on) 4.2f else 1.7f
        val round = minOf(high, wide) / 2 * U
        drawRoundRect(if (b.on) bright else Color.White.copy(alpha = 0.24f), Offset(x * U, HEIGHT - (30.5f + high / 2) * U), Size(wide * U, high * U), CornerRadius(round))
        x += wide
    }
}

/** Whose song it is, and where the picture is from. */
private fun DrawScope.foot(p: Picture) {
    val middle = HEIGHT - 14.5f * U
    var x = EDGE * U
    val side = 14 * U
    if (p.look != PictureLook.Cover) p.lit.cover?.let { c ->
        val round = Path().apply { addRoundRect(RoundRect(Rect(Offset(x, middle - side / 2), Size(side, side)), CornerRadius(3 * U))) }
        clipPath(round) { drawImage(c, dstOffset = IntOffset(x.roundToInt(), (middle - side / 2).roundToInt()), dstSize = IntSize(side.roundToInt(), side.roundToInt()), filterQuality = FilterQuality.High) }
        x += side + 3.4f * U
    }
    drawText(p.title, Color.White, Offset(x, middle - p.title.size.height))
    drawText(p.by, Color.White, Offset(x, middle), 0.85f)
    val right = WIDTH - EDGE * U - p.name.size.width
    drawText(p.name, Color.White, Offset(right, middle - p.name.size.height / 2f), 0.9f)
    val mark = 5.6f * U
    translate(right - mark - 1.4f * U, middle - mark / 2) {
        scale(mark / 24, Offset.Zero) { Icons.Words.lines?.let { drawPath(it, Color.White, 0.9f, Stroke(2.8f, cap = StrokeCap.Round)) } }
    }
}

/** The light of a cover: very soft, and dark enough for white letters on every spot. */
private fun lit(cover: Bitmap?): Lit {
    val none = Color(0.42f, 0.45f, 0.56f)
    if (cover == null) return Lit(null, null, none)
    val side = 128
    val small = Bitmap.createScaledBitmap(cover, side, side, true)
    val pixels = IntArray(side * side).also { small.getPixels(it, 0, side, 0, 0, side, side) }
    var now = FloatArray(side * side * 3) { (pixels[it / 3] shr (16 - 8 * (it % 3)) and 0xff) / 255f }
    val reach = 14
    val weights = FloatArray(2 * reach + 1) { exp(-(it - reach) * (it - reach) / (2 * 4.6f * 4.6f)) }.let { w -> val sum = w.sum(); FloatArray(w.size) { w[it] / sum } }
    for (step in intArrayOf(1, side)) {
        val from = now
        now = FloatArray(from.size) { i ->
            val k = i / 3
            val at = if (step == 1) k % side else k / side
            var sum = 0f
            for (w in weights.indices) sum += weights[w] * from[(k + ((at + w - reach).coerceIn(0, side - 1) - at) * step) * 3 + i % 3]
            sum
        }
    }
    fun gray(r: Float, g: Float, b: Float) = 0.2126f * r + 0.7152f * g + 0.0722f * b
    val all = FloatArray(3)
    // A middle part of it: the picture is taller than the cover.
    val (left, wide) = (side * 0.12f).toInt() to (side * 0.76f).toInt()
    val out = IntArray(wide * side)
    for (y in 0 until side) for (x in 0 until side) {
        val i = (y * side + x) * 3
        val g = gray(now[i], now[i + 1], now[i + 2])
        val c = FloatArray(3) { (g + (now[i + it] - g) * 1.35f).coerceIn(0f, 1f) }
        for (k in 0..2) all[k] += c[k] / (side * side)
        if (x !in left until left + wide) continue
        val dark = toward(Color(c[0], c[1], c[2]), NIGHT, 0.40f + 0.26f * y / side)
        val by = (0.44f / gray(dark.red, dark.green, dark.blue).coerceAtLeast(0.001f)).coerceAtMost(1f)
        out[y * wide + x - left] = Color(dark.red * by, dark.green * by, dark.blue * by).toArgb()
    }
    return Lit(cover.asImageBitmap(), Bitmap.createBitmap(out, wide, side, Bitmap.Config.ARGB_8888).asImageBitmap(), Color(all[0].coerceAtMost(1f), all[1].coerceAtMost(1f), all[2].coerceAtMost(1f)))
}

/** The lines of the picture after a tap on line `n`. They stay next to each other: one further away begins anew. */
fun picked(now: IntRange, n: Int): IntRange {
    if (n in now) return if (now.first == now.last) now else if (n == now.first) n + 1..now.last else now.first until n
    val all = minOf(now.first, n)..maxOf(now.last, n)
    return if (all.last - all.first < MOST) all else n..n
}

private fun send(context: Context, file: File) {
    val uri = FileProvider.getUriForFile(context, context.packageName + ".pictures", file)
    val send = Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    // With it, the list of apps shows the picture.
    send.clipData = ClipData.newRawUri(null, uri)
    context.startActivity(Intent.createChooser(send, null))
}

/** Whole, as a file that other apps may read. The one before it goes. */
private fun file(context: Context, p: Picture, title: String): File {
    val whole = ImageBitmap(WIDTH, HEIGHT)
    CanvasDrawScope().draw(LINE, LayoutDirection.Ltr, androidx.compose.ui.graphics.Canvas(whole), Size(WIDTH.toFloat(), HEIGHT.toFloat())) { draw(p) }
    val folder = File(context.cacheDir, "pictures").apply { deleteRecursively(); mkdirs() }
    val name = title.replace(Regex("[\\p{Cntrl}<>:\"/\\\\|?*]+"), " ").trim(' ', '.').take(60).ifEmpty { "Lyrics" }
    return File(folder, "$name.png").apply { outputStream().use { whole.asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) } }
}

/** Makes a picture of the lines of the song that is on, from `line` on. */
@Composable
fun PictureSheet(song: Track, line: Int?) {
    val ui = LocalUi.current
    // The song may go on meanwhile.
    val lyrics: Lyrics? = remember { Now.lyrics }
    if (lyrics == null || lyrics.lines.isEmpty()) return LaunchedEffect(Unit) { ui.sheet = null }
    val translation: Translation? = remember { Now.translation?.takeIf { it.lines.size == lyrics.lines.size } }
    val first = remember { (line ?: if (lyrics.timed) lyrics.lines.indexOfLast { it.startMs <= Now.clock() } else 0).coerceIn(lyrics.lines.indices) }
    var lines by remember { mutableStateOf(first..first) }
    var lit by remember { mutableStateOf<Lit?>(null) }
    LaunchedEffect(song.cover) {
        val cover = song.cover?.let { url -> suspendCancellableCoroutine { go -> Covers.large(url) { if (go.isActive) go.resume(it) } } }
        lit = withContext(Dispatchers.Default) { lit(cover) }
    }
    val measurer = rememberTextMeasurer(0)
    val fonts = LocalFonts.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val look = look
    val style = chosen
    val picture = remember(lines, style, lit) {
        val texts = lines.map { k ->
            val own = lyrics.lines[k].text
            val other = translation?.lines?.get(k)?.takeIf { it.isNotEmpty() && !it.equals(own, true) }
            if (other == null) own to null else if (Settings.originalLarge) own to other else other to own
        }
        // Without times, a line is as long as its words.
        val bar = lyrics.lines.mapIndexed { k, l -> Bar(if (lyrics.timed) (l.endMs - l.startMs).coerceAtLeast(1).toFloat() else l.text.length.coerceAtLeast(1).toFloat(), l.verse, k in lines) }
        lit?.let { picture(measurer, fonts, style, it, song, texts, bar) }
    }
    val shape = RoundedCornerShape(18.dp)
    Column(Modifier.fillMaxHeight(0.9f), horizontalAlignment = Alignment.CenterHorizontally) {
        val wide = (LocalConfiguration.current.screenHeightDp * 0.27f).coerceAtMost(224f).dp
        val spoken = "The picture: " + lines.joinToString(", ") { lyrics.lines[it].text }
        Box(Modifier.width(wide).aspectRatio(WIDTH / HEIGHT.toFloat()).clip(shape).background(look.veil(0.08f)).semantics { contentDescription = spoken }) {
            if (picture != null) Canvas(Modifier.matchParentSize()) { scale(size.width / WIDTH, Offset.Zero) { draw(picture) } }
        }
        Choice(PictureLook.entries.map { it.name }, style.ordinal, Modifier.padding(vertical = 12.dp)) { chosen = PictureLook.entries[it] }
        val list = rememberLazyListState((first - 2).coerceAtLeast(0))
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), list, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            itemsIndexed(lyrics.lines) { k, l ->
                val on = k in lines
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).press(RoundedCornerShape(18.dp), role = Role.Checkbox, deep = false) { lines = picked(lines, k) }.semantics { selected = on }
                        .background(if (on) look.chosen else Color.Transparent).padding(horizontal = 12.dp, vertical = 8.dp),
                    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
                ) {
                    Words(l.text, body(16f), modifier = Modifier.weight(1f))
                    if (on) Drawn(Icons.Tick, look.accentText, 22.dp)
                }
            }
        }
        var sending by remember { mutableStateOf(false) }
        Pill(Icons.Share, "Send the picture", Modifier.fillMaxWidth().padding(top = 10.dp), filled = true) {
            if (picture != null && !sending) {
                sending = true
                scope.launch {
                    val file = runCatching { withContext(Dispatchers.Default) { file(context, picture, song.title) } }.getOrNull()
                    sending = false
                    ui.sheet = null
                    if (file == null) ui.said = "The picture could not be made" else send(context, file)
                }
            }
        }
    }
}
