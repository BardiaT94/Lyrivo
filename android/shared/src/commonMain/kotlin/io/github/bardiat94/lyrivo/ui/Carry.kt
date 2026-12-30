package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onLongClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Playlist
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs

/**
 * Playlists that a finger carries to another place. Held and moved, one goes along; held and let
 * go where it was, its menu opens. The pinned ones stay among themselves, and so do the others.
 */
class Carry(val list: LazyListState, private val scope: CoroutineScope) {
    /** The one that is lifted, until it lies in its place again. */
    var id by mutableStateOf<String?>(null)
        private set

    /** Under the finger, not on its way down. */
    var held by mutableStateOf(false)
        private set

    /** The order while one is carried, and until the engine has taken it over. */
    var order by mutableStateOf<List<String>?>(null)

    /** Where the lifted one is seen, from the top of the list. */
    private var top by mutableFloatStateOf(0f)
    private var far = 0f
    private var moved = false

    private fun place(id: String) = list.layoutInfo.visibleItemsInfo.find { it.key == id }

    fun shown(all: List<Playlist>): List<Playlist> {
        val order = order ?: return all
        return all.sortedBy { l -> order.indexOf(l.id).let { if (it < 0) Int.MAX_VALUE else it } }
    }

    /** How far a row is drawn from its place. */
    fun by(of: String) = if (of == id) place(of)?.let { top - it.offset } ?: 0f else 0f

    fun lift(of: String) {
        val at = place(of) ?: return
        id = of
        held = true
        moved = false
        far = 0f
        top = at.offset.toFloat()
    }

    /** `slop`: a finger that is only held trembles by this much. */
    fun drag(by: Float, slop: Float) {
        val id = id ?: return
        far += by
        if (!moved) {
            if (abs(far) < slop) return
            moved = true
            // The default one stays the first: pulled at, it does nothing.
            order = if (id == Now.addList?.id) null else Now.library.lists.map { it.id }
        } else if (order != null) top += by
        settle()
    }

    /** Changes places with the one it lies over. */
    private fun settle() {
        val id = id ?: return
        val now = order ?: return
        val me = place(id) ?: return
        val middle = top + me.size / 2f
        val pinned = Now.library.lists.find { it.id == id }?.pinned
        val over = list.layoutInfo.visibleItemsInfo.find { i -> i.key != id && middle >= i.offset && middle < i.offset + i.size } ?: return
        val other = Now.library.lists.find { it.id == over.key } ?: return
        if (other.id == Now.addList?.id || other.pinned != pinned) return
        // The list holds on to its first row, and would go along with it.
        if (list.firstVisibleItemIndex in minOf(me.index, over.index)..maxOf(me.index, over.index)) list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
        order = now.toMutableList().apply { val at = indexOf(other.id); remove(id); add(at, id) }
    }

    /** Near an end of what is seen, the list moves on under the finger. `edge` and `cover` in pixels: how near, and what hides its lower end. */
    suspend fun roll(edge: Float, above: Float, below: Float) {
        while (held) {
            withFrameNanos {}
            val me = id?.let(::place) ?: continue
            if (!moved || order == null) continue
            val info = list.layoutInfo
            val up = info.viewportStartOffset + above + edge - top
            val down = top + me.size - (info.viewportEndOffset - below - edge)
            val by = if (up > 0) -minOf(up, edge) else if (down > 0) minOf(down, edge) else 0f
            if (by != 0f && list.scrollBy(by * 0.18f) != 0f) settle()
        }
    }

    /** Whether it was carried anywhere; if not, it was only held. */
    fun drop(): Boolean {
        val id = id ?: return true
        val went = moved
        held = false
        val now = order
        if (went && now != null) {
            // Its place among its own kind, as the engine counts.
            val lists = Now.library.lists
            val pinned = lists.find { it.id == id }?.pinned
            val kind = { l: String -> l != Now.addList?.id && lists.find { it.id == l }?.pinned == pinned }
            val to = now.filter(kind).indexOf(id)
            if (to != lists.map { it.id }.filter(kind).indexOf(id)) Ask.place(id, to)
        }
        scope.launch {
            val from = by(id)
            if (from != 0f) animate(from, 0f, animationSpec = spring(0.85f, 600f)) { v, _ -> if (!held) place(id)?.let { top = it.offset + v } }
            if (!held) this@Carry.id = null
        }
        return went
    }
}

@Composable
fun rememberCarry(above: Float, below: Float): Carry {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val carry = remember(list) { Carry(list, scope) }
    val edge = with(LocalDensity.current) { 56.dp.toPx() }
    LaunchedEffect(carry.held) { if (carry.held) carry.roll(edge, above, below) }
    // The engine's order takes over as soon as it is there, or when it does not come.
    LaunchedEffect(Now.library.lists, carry.held) {
        if (carry.held || carry.order == null) return@LaunchedEffect
        if (carry.shown(Now.library.lists).map { it.id } != Now.library.lists.map { it.id }) delay(1500)
        carry.order = null
    }
    return carry
}

/** A row that can be carried; `menu` opens when it was only held. It goes inside of what is pressed, so that letting go is no tap. */
fun Modifier.carried(carry: Carry, l: Playlist, menu: () -> Unit) = composed {
    val buzz = LocalHapticFeedback.current
    val open by rememberUpdatedState(menu)
    pointerInput(carry, l.id) {
        detectDragGesturesAfterLongPress(
            onDragStart = { buzz.performHapticFeedback(HapticFeedbackType.LongPress); carry.lift(l.id) },
            onDragEnd = { if (carry.id == l.id && !carry.drop()) open() },
            // Also called for a row that only leaves the screen, while another one is carried.
            onDragCancel = { if (carry.id == l.id) carry.drop() },
        ) { change, by ->
            change.consume()
            carry.drag(by.y, viewConfiguration.touchSlop)
        }
    }.semantics {
        onLongClick("More") { open(); true }
        // For those who cannot see where they carry it.
        val (at, count) = Now.place(l) ?: return@semantics
        customActions = listOfNotNull(
            if (at > 0) CustomAccessibilityAction("Move up") { Ask.place(l.id, at - 1); true } else null,
            if (at < count - 1) CustomAccessibilityAction("Move down") { Ask.place(l.id, at + 1); true } else null,
        )
    }
}

/** How the lifted row looks: over the others, a little larger. */
fun Modifier.lifted(carry: Carry, id: String) = zIndex(if (carry.id == id) 1f else 0f).graphicsLayer {
    translationY = carry.by(id)
    if (carry.held && carry.id == id) { scaleX = 1.02f; scaleY = 1.02f }
}
