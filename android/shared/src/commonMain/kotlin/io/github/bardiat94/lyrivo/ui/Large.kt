package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.PredictiveBackHandler
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Covers
import kotlin.math.abs
import kotlinx.coroutines.CancellationException

/** A cover somebody looks at, and the place in the window it came from. */
class Large(val url: String, val title: String, val by: String, val from: Rect)

/** A cover: a tap shows it large. */
fun Modifier.enlarges(url: String?, radius: Dp, title: String, by: String = "") = if (url == null) this else composed {
    val ui = LocalUi.current
    var at by remember { mutableStateOf(Rect.Zero) }
    onGloballyPositioned { at = it.boundsInRoot() }.press(RoundedCornerShape(radius), "Look at the cover") { ui.large = Large(url, title, by, at) }
}

/** The cover as large as the window allows. It grows out of its place; a tap, a pull and Back send it there again. */
@Composable
fun LargeCover() {
    val ui = LocalUi.current
    val now = ui.large
    var shown by remember { mutableStateOf<Large?>(null) }
    val way = remember { Animatable(0f) }
    var pulled by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(now) {
        if (now != null) {
            shown = now
            pulled = 0f
            way.animateTo(1f, spring(0.84f, 380f))
        } else {
            way.animateTo(0f, tween(210))
            shown = null
        }
    }
    val large = shown ?: return
    var whole by remember(large.url) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(large.url) { Covers.large(large.url) { whole = it } }
    PredictiveBackHandler(now != null) { go ->
        try {
            go.collect { way.snapTo(1f - it.progress * 0.25f) }
            ui.large = null
        } catch (_: CancellationException) {
            way.animateTo(1f)
        }
    }
    val far = with(LocalDensity.current) { 110.dp.toPx() }
    val pull = Modifier.draggable(rememberDraggableState { pulled += it }, Orientation.Vertical, onDragStopped = { speed -> if (abs(pulled) > far || abs(speed) > 1400) ui.large = null else pulled = 0f })
    BoxWithConstraints(
        Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { ui.large = null } }.then(pull).semantics { contentDescription = "The cover of ${large.title}"; onClick("Close") { ui.large = null; true } },
        Alignment.Center,
    ) {
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = (way.value * (1f - 0.5f * (abs(pulled) / (far * 3)).coerceAtMost(1f))).coerceIn(0f, 1f) }.background(Color.Black.copy(alpha = 0.93f)))
        val side = minOf(maxWidth - 32.dp, maxHeight - 220.dp, 900.dp).coerceAtLeast(80.dp)
        val high = maxHeight
        Box(
            Modifier.size(side).graphicsLayer {
                val left = 1f - way.value
                val small = 1f + (large.from.width / size.width - 1f) * left
                scaleX = small
                scaleY = small
                translationX = (large.from.center.x - constraints.maxWidth / 2f) * left
                translationY = (large.from.center.y - constraints.maxHeight / 2f) * left + pulled * way.value
            }.clip(RoundedCornerShape(24.dp)),
        ) {
            // The one that is there already, until the large one is.
            whole?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } ?: Cover(large.url, side, 0.dp)
        }
        Column(Modifier.align(Alignment.TopCenter).offset(y = (high + side) / 2 + 22.dp).fillMaxWidth().padding(horizontal = 24.dp).graphicsLayer { alpha = ((way.value - 0.6f) / 0.4f).coerceIn(0f, 1f) }, Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally) {
            Words(large.title, bold(20f).copy(textAlign = TextAlign.Center), Color.White, lines = 2)
            if (large.by.isNotEmpty()) Words(large.by, body(15f).copy(textAlign = TextAlign.Center), Color.White.copy(alpha = 0.72f), lines = 1)
        }
    }
}
