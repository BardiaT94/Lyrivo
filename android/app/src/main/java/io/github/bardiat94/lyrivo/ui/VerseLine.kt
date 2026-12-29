package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.LongState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Lyrics
import io.github.bardiat94.lyrivo.Now
import kotlinx.coroutines.delay

/** Where the song is, looked at every `every` ms while it plays and somebody can see it. 0: for each picture. */
@Composable
fun position(every: Long): LongState {
    val ms = remember { mutableLongStateOf(Now.clock()) }
    val deck = Now.deck
    val life = LocalLifecycleOwner.current
    LaunchedEffect(deck, every) {
        ms.longValue = Now.clock()
        if (deck.going == "yes") {
            life.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (true) {
                    if (every == 0L) withFrameMillis {} else delay(every)
                    ms.longValue = Now.clock()
                }
            }
        }
    }
    return ms
}

/** A piece of the line: a line that is sung, or a rest. */
class Piece(val from: Long, var to: Long, val line: Int?, val verse: Boolean)

/** Shorter rests than this belong to the line before them. */
private const val REST_MS = 1500

/** The same as `pieces` in `crates/app/src/verses.rs`. */
fun pieces(lyrics: Lyrics?, length: Long): List<Piece> {
    val all = mutableListOf<Piece>()
    var at = 0L
    lyrics?.takeIf { it.timed }?.lines?.forEachIndexed { k, l ->
        val (from, to) = maxOf(l.startMs.toLong(), at) to minOf(l.endMs.toLong(), length)
        if (to <= from) return@forEachIndexed
        if (from - at >= REST_MS || all.isEmpty() && from > 0) all += Piece(at, from, null, false) else all.lastOrNull()?.to = from
        all += Piece(from, to, k, l.verse && all.isNotEmpty())
        at = to
    }
    if (all.isEmpty()) return listOf(Piece(0, maxOf(length, 1), null, false))
    if (length - at >= REST_MS) all += Piece(at, length, null, false) else all.last().to = length
    return all
}

/** Each piece with where it starts and ends, from 0 to `width`. */
class Laid(all: List<Piece>, length: Long, width: Float, gap: Float, verse: Float, least: Float) {
    class Place(val piece: Piece, val a: Float, val b: Float)

    val places: List<Place>

    init {
        val verses = all.count { it.verse }
        var found: List<Place>? = null
        for ((g, v) in listOf(gap to verse, gap / 3 to verse / 2)) {
            val room = width - g * (all.size - 1) - v * verses
            if (room / all.size < least && all.size > 1) continue
            val scale = maxOf(room, 0f) / maxOf(length, 1)
            var x = 0f
            found = all.mapIndexed { k, p ->
                x += (if (k > 0) g else 0f) + if (p.verse) v else 0f
                val a = x
                x += (p.to - p.from) * scale
                Place(p, a, x)
            }
            break
        }
        // Too many for the room: then it says nothing about the lines.
        places = found ?: listOf(Place(Piece(0, maxOf(length, 1), null, false), 0f, width))
    }

    fun at(ms: Long) = places.indexOfLast { it.piece.from <= ms }.coerceAtLeast(0)

    fun x(ms: Long) = places[at(ms)].run { a + (b - a) * ((ms - piece.from).toFloat() / maxOf(piece.to - piece.from, 1)).coerceIn(0f, 1f) }

    /** A gap belongs to the piece after it. */
    fun ms(x: Float) = (places.firstOrNull { x < it.b } ?: places.last()).run { piece.from + ((piece.to - piece.from) * ((x - a) / maxOf(b - a, 0.001f)).coerceIn(0f, 1f)).toLong() }
}

/**
 * The song's own lines as its seek bar: one piece for each line that is sung, a thin one where
 * nobody sings, a wider gap before each verse. `thick`: of the piece that is on. With `seek`,
 * a finger can move it; `held` hears the place under the finger, or null once it is gone.
 */
@Composable
fun VerseLine(position: LongState, thick: Dp, tall: Dp, modifier: Modifier = Modifier, seek: Boolean = true, held: (Long?) -> Unit = {}) {
    val look = look
    val lyrics = Now.lyrics
    val deck = Now.deck
    val length = deck.lengthMs
    val all = remember(lyrics, length) { pieces(lyrics, length) }
    var finger by remember { mutableStateOf<Long?>(null) }
    val laid = remember(all) { arrayOfNulls<Laid>(1) }
    val hold by rememberUpdatedState(held)
    val gesture = if (!seek) Modifier else Modifier.pointerInput(all) {
        awaitEachGesture {
            val down = awaitFirstDown()
            fun place(x: Float) = laid[0]?.ms(x.coerceIn(0f, size.width.toFloat())).also { finger = it; hold(it) }
            place(down.position.x)
            down.consume()
            var last = down
            while (true) {
                val e = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                last = e
                e.consume()
                if (!e.pressed) break
                place(e.position.x)
            }
            if (!last.pressed) finger?.let(Ask::seek)
            finger = null
            hold(null)
        }
    }
    val spoken = if (!seek) Modifier else Modifier.semantics {
        contentDescription = "Place in the song"
        val ms = position.longValue
        stateDescription = "${clock(ms / 1000)} of ${clock(length / 1000)}"
        progressBarRangeInfo = ProgressBarRangeInfo(if (length > 0) ms.toFloat() / length else 0f, 0f..1f)
        setProgress { Ask.seek((it * length).toLong()); true }
    }
    Box(modifier.height(tall).then(spoken).then(gesture), Alignment.Center) {
        Canvas(Modifier.fillMaxWidth().height(tall)) {
            val l = Laid(all, length, size.width, 3.dp.toPx(), 5.dp.toPx(), 2.dp.toPx()).also { laid[0] = it }
            val ms = (finger ?: position.longValue).coerceIn(0, maxOf(length, 1))
            val (now, done) = l.at(ms) to if (length > 0) l.x(ms) else 0f
            val one = l.places.size == 1
            fun draw(color: androidx.compose.ui.graphics.Color, last: Int) {
                for (k in 0..last) {
                    val p = l.places[k]
                    val h = when {
                        one -> thick * 0.45f
                        p.piece.line == null -> thick * 0.18f
                        k == now -> thick
                        else -> thick * 0.45f
                    }.toPx()
                    drawRoundRect(color, Offset(p.a, (size.height - h) / 2), Size(maxOf(p.b - p.a, 1f), h), CornerRadius(h / 2))
                }
            }
            draw(look.veil(0.28f), l.places.lastIndex)
            clipRect(right = done) { draw(look.mark, now) }
        }
    }
}
