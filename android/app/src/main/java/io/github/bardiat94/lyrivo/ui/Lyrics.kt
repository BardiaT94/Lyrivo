package io.github.bardiat94.lyrivo.ui

import android.animation.ValueAnimator
import android.os.Build
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalGraphicsContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Lyrics
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import kotlinx.coroutines.delay
import kotlin.math.abs

/** The line that is sung is this much larger. */
private const val GROWN = 1.06f

/** Seconds: one line's way to its place, and how much later than the one above it starts. */
private const val MOVE = 0.62f
private const val AFTER = 0.045f

/** A line is sung for this part of its time; the rest is breath. */
private const val SUNG = 0.86f
private const val WAITING = 0.58f
private const val FADE = 0.35f

/** Out fast, a little too far, and back. */
private val SPRING = CubicBezierEasing(0.22f, 1.25f, 0.36f, 1f)

private class Word(val box: Rect, val row: Int)
private class Row(val left: Float, val right: Float, val letters: Int, val before: Int)

private class Verse(val text: TextLayoutResult, val top: Float, val right: Boolean) {
    val height = text.size.height.toFloat()
    val rows = buildList {
        var before = 0
        for (r in 0 until text.lineCount) {
            val n = text.getLineEnd(r, true) - text.getLineStart(r)
            add(Row(text.getLineLeft(r), text.getLineRight(r), maxOf(n, 1), before))
            before += n
        }
    }
    val letters = rows.sumOf { it.letters }
    val words = Regex("\\S+").findAll(text.layoutInput.text).map {
        val row = text.getLineForOffset(it.range.first)
        Word(text.getPathForRange(it.range.first, it.range.last + 1).getBounds().let { b -> Rect(b.left, text.getLineTop(row), b.right, text.getLineBottom(row)) }, row)
    }.toList()
}

/** The words where they stand and how they move. */
private class Score(val lyrics: Lyrics, val verses: List<Verse>, val height: Float, val stand: Float) {
    /** Bumped for a new picture. */
    val turn = mutableLongStateOf(0)

    /** Moved by hand to here; the words do not follow the song then. */
    var free by mutableStateOf(if (lyrics.timed) null else 0f)
    var line = 0
    private val way = FloatArray(verses.size)
    private val lit = FloatArray(verses.size)
    private var since = 0f
    private var clock = 0f
    var ms = 0L
    val last = verses.lastOrNull()?.top ?: 0f

    init {
        at(Now.clock())
        line = sung() ?: 0
        sung()?.let { lit[it] = 1f }
    }

    fun at(ms: Long) { this.ms = ms }

    /** The line that is sung, or was last; null before the first. */
    fun sung(): Int? = if (!lyrics.timed) null else (lyrics.lines.binarySearchBy(ms.toInt()) { it.startMs }.let { if (it >= 0) it else -it - 2 }).takeIf { it >= 0 }

    fun lit(k: Int) = lit[k]
    fun scroll() = free ?: verses.getOrNull(line)?.top ?: 0f

    /** Sends every line on its way to where it stands now, `by` further up. */
    private fun travel(by: Float, moving: Boolean) {
        val far = height * 0.6f
        val left = FloatArray(way.size) { shift(it) }
        for (k in way.indices) way[k] = if (moving) left[k] + by.coerceIn(-far, far) else 0f
        since = clock
    }

    fun shift(k: Int): Float {
        if (way[k] == 0f) return 0f
        val late = (k + 1 - line).coerceIn(0, 12) * AFTER
        return way[k] * (1f - SPRING.transform(((clock - since - late) / MOVE).coerceIn(0f, 1f)))
    }

    fun move(by: Float) {
        way.fill(0f)
        free = (scroll() + by).coerceIn(0f, last)
    }

    fun back(moving: Boolean) {
        val from = free ?: return
        free = null
        travel((verses.getOrNull(line)?.top ?: 0f) - from, moving)
    }

    /** One picture further; whether there is anything new to draw. */
    fun step(dt: Float, moving: Boolean): Boolean {
        clock += dt
        val on = sung()
        val n = on ?: 0
        if (n != line) {
            val by = verses[n].top - verses[line].top
            line = n
            if (free == null) travel(by, moving)
        }
        var fading = false
        for (k in lit.indices) {
            val goal = if (k == on) 1f else 0f
            if (lit[k] == goal) continue
            fading = true
            lit[k] = if (!moving) goal else if (goal > lit[k]) minOf(lit[k] + dt / FADE, 1f) else maxOf(lit[k] - dt / FADE, 0f)
        }
        val l = on?.let { lyrics.lines[it] }
        val singing = moving && l != null && ms < l.startMs + (l.endMs - l.startMs) * SUNG
        return fading || singing || clock - since < MOVE + AFTER * 14
    }
}

private fun measured(lyrics: Lyrics, m: TextMeasurer, style: TextStyle, width: Int, pad: Float, gap: Float): List<Verse> {
    var top = 0f
    val room = (width / GROWN).toInt()
    return lyrics.lines.mapIndexed { k, l ->
        val right = rtl(l.text)
        val text = m.measure(l.text.ifBlank { "♪" }, style.copy(textAlign = if (right) TextAlign.Right else TextAlign.Left), constraints = Constraints.fixedWidth(maxOf(room, 1)))
        if (l.verse && k > 0) top += gap
        Verse(text, top, right).also { top += it.height + 2 * pad }
    }
}

/**
 * The words of the song that is on. They follow it line by line, one after another, until
 * somebody moves them. `size`: of the letters in sp. `touch`: off on a television.
 */
@Composable
fun LyricsView(lyrics: Lyrics, modifier: Modifier, size: Float, stand: Float = 0.30f, touch: Boolean = true) = BoxWithConstraints(modifier) {
    val look = look
    val moving = Settings.moving && lyrics.timed && ValueAnimator.areAnimatorsEnabled()
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer(0)
    val style = semi(if (lyrics.timed) size else size * 0.72f)
    val (width, height) = constraints.maxWidth to constraints.maxHeight.toFloat()
    val score = remember(lyrics, width, height, style, density) {
        with(density) { Score(lyrics, measured(lyrics, measurer, style, width, (if (lyrics.timed) 9 else 3).dp.toPx(), (if (lyrics.timed) 24 else 18).dp.toPx()), height, stand) }
    }
    val context = LocalGraphicsContext.current
    val layers = remember(score, look) { arrayOfNulls<GraphicsLayer>(score.verses.size) }
    DisposableEffect(layers) { onDispose { layers.forEach { it?.let(context::releaseGraphicsLayer) } } }
    val soft = touch && moving && Build.VERSION.SDK_INT >= 31

    val life = LocalLifecycleOwner.current
    val going = Now.deck.going
    LaunchedEffect(score, moving, going, Now.deck.ms) {
        life.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var before = withFrameNanos { it }
            while (true) {
                score.at(Now.clock())
                val now = withFrameNanos { it }
                val more = score.step((now - before) / 1e9f, moving)
                before = now
                score.turn.longValue++
                // At rest nothing is drawn until something changes.
                if (!more) {
                    if (going != "yes") break
                    val next = lyrics.lines.firstOrNull { it.startMs > score.ms }?.startMs ?: break
                    delay((next - score.ms).coerceIn(10, 500))
                    before = withFrameNanos { it }
                }
            }
        }
    }

    val hand = if (!touch) Modifier else Modifier
        .scrollable(rememberScrollableState { d -> score.move(-d); score.turn.longValue++; d }, Orientation.Vertical)
        .pointerInput(score) {
            if (lyrics.timed) detectTapGestures { at ->
                val y = at.y - height * stand + score.scroll()
                score.verses.indexOfLast { it.top <= y }.takeIf { it >= 0 }?.let {
                    Ask.seek(lyrics.lines[it].startMs.toLong())
                    score.back(moving)
                }
            }
        }
    val source = "Lyrics from ${if (lyrics.from == "lrclib") "LRCLIB" else "YouTube Music"}" + if (lyrics.timed) "" else ", without the times they are sung at"
    val small = body(13f)
    val sourceText = remember(source, small, width) { measurer.measure(source, small, constraints = Constraints(maxWidth = width)) }
    val spoken = remember(lyrics) { lyrics.lines.joinToString("\n") { it.text } }
    Canvas(Modifier.fillMaxSize().then(hand).semantics { contentDescription = spoken }.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen; clip = true }) {
        score.turn.longValue
        val origin = height * stand - score.scroll()
        val on = score.sung()
        val lift = 3.dp.toPx()
        val edge = 14.dp.toPx()
        val room = 12.dp.toPx()
        score.verses.forEachIndexed { k, v ->
            val y = origin + v.top + score.shift(k)
            if (y + v.height < 0 || y > height) return@forEachIndexed
            val lit = score.lit(k)
            val anchor = Offset(if (v.right) this.size.width else 0f, y + v.height / 2)
            val x = if (v.right) this.size.width - v.text.size.width else 0f
            scale(1f + (GROWN - 1f) * if (moving) lit * lit * (3 - 2 * lit) else 0f, anchor) {
                if (k == on && moving) {
                    val l = lyrics.lines[k]
                    val sung = ((score.ms - l.startMs) / (maxOf(l.endMs - l.startMs, 1) * SUNG)).coerceIn(0f, 1f)
                    translate(x, y) { singing(v, sung, lit, look.text, lift, edge) }
                } else {
                    val layer = layers[k] ?: context.createGraphicsLayer().also { g ->
                        layers[k] = g
                        g.record(density, layoutDirection, IntSize((v.text.size.width + 2 * room).toInt(), (v.height + 2 * room).toInt())) {
                            drawText(v.text, look.text, Offset(room, room))
                        }
                    }
                    layer.alpha = if (lyrics.timed) WAITING + (1 - WAITING) * lit else 0.85f
                    if (soft) {
                        val far = if (score.free != null) 0f else abs(k - score.line).coerceAtMost(5) * 0.42f * (1 - lit) * this.density
                        layer.renderEffect = if (far > 0.4f) BlurEffect(far, far, TileMode.Decal) else null
                    }
                    layer.topLeft = IntOffset.Zero
                    translate(x - room, y - room) { drawLayer(layer) }
                }
            }
        }
        val end = origin + (score.verses.lastOrNull()?.let { it.top + it.height } ?: 0f) + 30.dp.toPx()
        if (end < height) drawText(sourceText, look.sub, Offset(0f, end))
        // They fade out at the top, and before they reach what is under them.
        drawRect(Brush.verticalGradient(0f to Color.Transparent, 0.10f to Color.Black, 0.78f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
    }
    if (touch && lyrics.timed && score.free != null) {
        Box(Modifier.fillMaxSize().padding(bottom = 10.dp), Alignment.BottomCenter) {
            Pill(Icons.Words, "Back to the song", filled = true) { score.back(moving) }
        }
    }
}

/** The line that is sung: lit up to where the voice is, the word being sung a little higher. */
private fun DrawScope.singing(v: Verse, sung: Float, lit: Float, color: Color, lift: Float, edge: Float) {
    val done = color.copy(alpha = WAITING + (1 - WAITING) * lit)
    // What is not sung yet is quieter than the lines around it.
    val waits = color.copy(alpha = WAITING - 0.2f * lit)
    val fronts = v.rows.map { r -> ((sung * v.letters - r.before) / r.letters).coerceIn(0f, 1.05f) * (r.right - r.left + edge) }
    for (w in v.words) {
        val r = v.rows[w.row]
        val front = fronts[w.row]
        val at = if (v.right) r.right - front else r.left + front
        val brush = if (v.right) {
            Brush.horizontalGradient(0f to waits, 1f to done, startX = at, endX = at + edge)
        } else {
            Brush.horizontalGradient(0f to done, 1f to waits, startX = at - edge, endX = at)
        }
        // How far the voice is through this word.
        val from = if (v.right) r.right - w.box.right else w.box.left - r.left
        val part = (front - from) / maxOf(w.box.width, 1f)
        val up = lift * smooth(0f, 0.3f, part) * (1 - smooth(1f, 1.7f, part))
        translate(0f, -up) {
            clipRect(w.box.left - 2, w.box.top - lift * 2, w.box.right + 2, w.box.bottom + lift * 2) { drawText(v.text, brush) }
        }
    }
}

private fun smooth(from: Float, to: Float, x: Float): Float {
    val t = ((x - from) / (to - from)).coerceIn(0f, 1f)
    return t * t * (3 - 2 * t)
}
