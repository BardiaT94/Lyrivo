package io.github.bardiat94.lyrivo.ui

import android.animation.ValueAnimator
import android.os.Build
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalGraphicsContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.LineBreak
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
import io.github.bardiat94.lyrivo.Translation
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

/** The second text of a line, beside the first one's size. Small letters need more light to be read. */
private const val SECOND = 0.6f
private const val WAITING_SECOND = 0.66f

/** Seconds: a line's two texts change places, and how much later than one nearer to the line that is sung. */
private const val TURN = 0.46f
private const val TURN_AFTER = 0.028f

/** Out fast, a little too far, and back. */
private val SPRING = CubicBezierEasing(0.22f, 1.25f, 0.36f, 1f)

private class Word(val box: Rect, val row: Int)
private class Row(val left: Float, val right: Float, val letters: Int, val before: Int)

/** One text of a line. `top`: from the top of the line. `second`: the smaller one of two. */
private class Script(val text: TextLayoutResult, val top: Float, val rtl: Boolean, val second: Boolean) {
    val height = text.size.height.toFloat()
    val wide = (0 until text.lineCount).maxOf { text.getLineRight(it) - text.getLineLeft(it) }
    val size = text.layoutInput.style.fontSize.value
    val waiting = if (second) WAITING_SECOND else WAITING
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

/** A line; it stands on the `right` when its large text runs from there. */
private class Verse(val original: Script, val translated: Script?, val top: Float, val height: Float, val right: Boolean)

/** Where a text still is on its way, and how much of it is there. */
private class Way(val scale: Float, val x: Float, val y: Float, val seen: Float)

private val THERE = Way(1f, 0f, 0f, 1f)

/** The words where they stand and how they move. */
private class Score(val lyrics: Lyrics, val width: Int, val verses: List<Verse>, val height: Float, val stand: Float) {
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

    // The words had another look before: where each line's original was from its place now, in
    // that look's size and on its side.
    private var before: Score? = null
    private var by = FloatArray(0)
    private val turning get() = before != null

    /** Takes over from the same words in another language. What is seen at that height stays there. */
    fun follow(old: Score, moving: Boolean) {
        line = old.line
        old.lit.copyInto(lit)
        val from = old.scroll()
        free = old.free?.let { at ->
            val k = old.verses.indexOfLast { it.top <= at }.coerceAtLeast(0)
            verses[k].top + (at - old.verses[k].top) / maxOf(old.verses[k].height, 1f) * verses[k].height
        }
        if (!moving) return
        val to = scroll()
        by = FloatArray(verses.size) { (old.verses[it].top + old.verses[it].original.top - from) - (verses[it].top + verses[it].original.top - to) }
        before = old
    }

    /** Where line `k`'s original is on its way to its place, and its translation. */
    fun ways(k: Int): Pair<Way, Way> {
        val old = before ?: return THERE to THERE
        val gone = clock - minOf(abs(k - line), 8) * TURN_AFTER
        val left = 1f - SPRING.transform((gone / TURN).coerceIn(0f, 1f))
        val (a, b) = old.verses[k] to verses[k]
        val was = a.original.size / b.original.size
        // From one side to the other: its near edge goes there.
        val across = if (a.right == b.right) 0f else (width - b.original.wide * was) * if (b.right) -1 else 1
        val new = ((gone - 0.09f) / 0.38f).coerceIn(0f, 1f).let { 1 - (1 - it) * (1 - it) * (1 - it) }
        return Way(1f + (was - 1f) * left, across * left, by[k] * left, 1f) to Way(1f, 0f, (1 - new) * 0.4f * b.original.height, new)
    }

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
        if (clock > TURN + TURN_AFTER * 9) before = null
        val l = on?.let { lyrics.lines[it] }
        val singing = moving && l != null && ms < l.startMs + (l.endMs - l.startMs) * SUNG
        return fading || singing || turning || clock - since < MOVE + AFTER * 14
    }
}

private fun measured(lyrics: Lyrics, translation: Translation?, originalLarge: Boolean, m: TextMeasurer, style: TextStyle, width: Int, pad: Float, gap: Float): List<Verse> {
    var top = 0f
    val room = maxOf((width / GROWN).toInt(), 1)
    fun piece(words: String, at: Float, right: Boolean, second: Boolean): Script {
        val look = style.copy(textAlign = if (right) TextAlign.Right else TextAlign.Left, fontSize = style.fontSize * if (second) SECOND else 1f, lineHeight = style.lineHeight * if (second) SECOND else 1f, lineBreak = LineBreak.Heading)
        return Script(m.measure(words.ifBlank { "♪" }, look, constraints = Constraints.fixedWidth(room)), at, rtl(words), second)
    }
    return lyrics.lines.mapIndexed { k, l ->
        val other = translation?.lines?.get(k)?.takeIf { it.isNotEmpty() && !it.equals(l.text, true) }
        val large = if (originalLarge || other == null) l.text else other
        val right = rtl(large)
        if (l.verse && k > 0) top += gap
        val first = piece(large, pad, right, false)
        val second = other?.let { piece(if (originalLarge) it else l.text, first.top + first.height + pad * 0.3f, right, true) }
        // Pairs stand a little further apart than lines alone.
        val height = pad + if (second == null) first.top + first.height else second.top + second.height + pad * 0.3f
        val (original, translated) = if (second == null || originalLarge) first to second else second to first
        Verse(original, translated, top, height, right).also { top += height }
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
    val translation = Now.translation?.takeIf { it.lines.size == lyrics.lines.size }
    val originalLarge = Settings.originalLarge && translation != null
    val turns = Settings.moving && ValueAnimator.areAnimatorsEnabled()
    val last = remember { arrayOfNulls<Score>(1) }
    val score = remember(lyrics, translation, originalLarge, width, height, style, density) {
        val verses = with(density) { measured(lyrics, translation, originalLarge, measurer, style, width, (if (lyrics.timed) 9 else 3).dp.toPx(), (if (lyrics.timed) 24 else 18).dp.toPx()) }
        val new = Score(lyrics, width, verses, height, stand)
        last[0]?.takeIf { it.lyrics === lyrics && it.width == width }?.let { new.follow(it, turns) }
        last[0] = new
        new
    }
    val context = LocalGraphicsContext.current
    val layers = remember(score, look) { arrayOfNulls<GraphicsLayer>(score.verses.size * 2) }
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

    val ui = LocalUi.current
    val buzz = LocalHapticFeedback.current
    val hand = if (!touch) Modifier else Modifier
        .scrollable(rememberScrollableState { d -> score.move(-d); score.turn.longValue++; d }, Orientation.Vertical)
        .pointerInput(score) {
            fun at(p: Offset) = score.verses.indexOfLast { it.top <= p.y - height * stand + score.scroll() }.takeIf { it >= 0 }
            detectTapGestures(onLongPress = { p ->
                val song = Now.deck.song
                val line = at(p)
                if (song != null && line != null) {
                    buzz.performHapticFeedback(HapticFeedbackType.LongPress)
                    ui.sheet = Sheet.Picture(song, line)
                }
            }) { p ->
                if (lyrics.timed) at(p)?.let {
                    Ask.seek(lyrics.lines[it].startMs.toLong())
                    score.back(moving)
                }
            }
        }
    val source = "Lyrics from ${if (lyrics.from == "lrclib") "LRCLIB" else "YouTube Music"}" + (if (lyrics.timed) "" else ", without the times they are sung at") + if (translation == null) "" else ". Translated by Google"
    val small = body(13f)
    val sourceText = remember(source, small, width) { measurer.measure(source, small, constraints = Constraints(maxWidth = width)) }
    val spoken = remember(lyrics, translation) { (translation?.lines ?: lyrics.lines.map { it.text }).joinToString("\n") }
    Canvas(Modifier.fillMaxSize().then(hand).semantics { contentDescription = spoken }.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen; clip = true }) {
        score.turn.longValue
        val origin = height * stand - score.scroll()
        val on = score.sung()
        val lift = 3.dp.toPx()
        val edge = 14.dp.toPx()
        val room = 12.dp.toPx()
        score.verses.forEachIndexed { k, v ->
            val y = origin + v.top + score.shift(k)
            val (way, new) = score.ways(k)
            if (y + v.height + maxOf(way.y, 0f) < 0 || y + minOf(way.y, 0f) > height) return@forEachIndexed
            val lit = score.lit(k)
            val anchor = Offset(if (v.right) this.size.width else 0f, y + v.height / 2)
            val grown = 1f + (GROWN - 1f) * if (moving) lit * lit * (3 - 2 * lit) else 0f

            // Nobody sings the translation word by word: it lights up as a whole.
            fun piece(p: Script, w: Way, sings: Boolean, layerAt: Int) {
                val top = y + p.top
                val x = if (v.right) this.size.width - p.text.size.width else 0f
                translate(w.x, w.y) { scale(w.scale, Offset(anchor.x, top)) { scale(grown, anchor) {
                    if (sings) {
                        val l = lyrics.lines[k]
                        val sung = ((score.ms - l.startMs) / (maxOf(l.endMs - l.startMs, 1) * SUNG)).coerceIn(0f, 1f)
                        translate(x, top) { singing(p, sung, lit, look.text, if (p.second) lift * SECOND else lift, edge) }
                    } else {
                        val layer = layers[layerAt] ?: context.createGraphicsLayer().also { g ->
                            layers[layerAt] = g
                            g.record(density, layoutDirection, IntSize((p.text.size.width + 2 * room).toInt(), (p.height + 2 * room).toInt())) {
                                drawText(p.text, look.text, Offset(room, room))
                            }
                        }
                        layer.alpha = w.seen * if (lyrics.timed) p.waiting + (1 - p.waiting) * lit else 0.85f
                        if (soft) {
                            val far = if (score.free != null) 0f else abs(k - score.line).coerceAtMost(5) * 0.42f * (1 - lit) * this.density
                            layer.renderEffect = if (far > 0.4f) BlurEffect(far, far, TileMode.Decal) else null
                        }
                        layer.topLeft = IntOffset.Zero
                        translate(x - room, top - room) { drawLayer(layer) }
                    }
                } } }
            }
            piece(v.original, way, k == on && moving, 2 * k)
            v.translated?.let { piece(it, new, false, 2 * k + 1) }
        }
        val end = origin + (score.verses.lastOrNull()?.let { it.top + it.height } ?: 0f) + 30.dp.toPx()
        if (end < height) drawText(sourceText, look.sub, Offset(0f, end))
        // They fade out at the top, and before they reach what is under them.
        drawRect(Brush.verticalGradient(0f to Color.Transparent, 0.10f to Color.Black, 0.78f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
    }
    if (!touch) return@BoxWithConstraints
    val deck = Now.deck
    // Nothing is said of one that is there at once.
    var waits by remember(deck.translating) { mutableStateOf(false) }
    LaunchedEffect(deck.translating) { if (deck.translating != null) { delay(400); waits = true } }
    Box(Modifier.fillMaxSize().padding(bottom = 10.dp), Alignment.BottomCenter) {
        if (deck.untranslated != null) Pill(Icons.Language, if (density.fontScale > 1.15f) "No answer. Try again" else "Google did not answer. Try again", filled = true) { Ask.translate(deck.untranslated) }
        else if (waits) Box(Modifier.background(look.text, RoundedCornerShape(24.dp)).padding(horizontal = 18.dp, vertical = 12.dp)) { Words("Translating", semi(15f), look.base, lines = 1) }
        else if (lyrics.timed && score.free != null) Pill(Icons.Words, "Back to the song", filled = true) { score.back(moving) }
    }
}

/** The line that is sung: lit up to where the voice is, the word being sung a little higher. */
private fun DrawScope.singing(v: Script, sung: Float, lit: Float, color: Color, lift: Float, edge: Float) {
    val done = color.copy(alpha = v.waiting + (1 - v.waiting) * lit)
    // What is not sung yet is quieter than the lines around it.
    val waits = color.copy(alpha = v.waiting - 0.2f * lit)
    val fronts = v.rows.map { r -> ((sung * v.letters - r.before) / r.letters).coerceIn(0f, 1.05f) * (r.right - r.left + edge) }
    for (w in v.words) {
        val r = v.rows[w.row]
        val front = fronts[w.row]
        val at = if (v.rtl) r.right - front else r.left + front
        val brush = if (v.rtl) {
            Brush.horizontalGradient(0f to waits, 1f to done, startX = at, endX = at + edge)
        } else {
            Brush.horizontalGradient(0f to done, 1f to waits, startX = at - edge, endX = at)
        }
        // How far the voice is through this word.
        val from = if (v.rtl) r.right - w.box.right else w.box.left - r.left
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
