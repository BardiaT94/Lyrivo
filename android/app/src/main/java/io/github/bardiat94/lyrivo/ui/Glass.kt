package io.github.bardiat94.lyrivo.ui

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Settings

/** Draws the content, and remembers it in `layer` for the glass over it. */
fun Modifier.under(layer: GraphicsLayer) = drawWithContent {
    layer.record { this@drawWithContent.drawContent() }
    drawLayer(layer)
}

/**
 * Glass: what lies under it blurred, and the panel's own color over that. Plain where it is
 * off, or where Android cannot blur.
 */
fun Modifier.glass(under: GraphicsLayer?, shape: Shape) = composed {
    val look = look
    val rim = Modifier.border(1.dp, look.veil(0.11f), shape)
    if (under == null || Settings.glass == 0 || Build.VERSION.SDK_INT < 31) return@composed background(look.mantle, shape).then(rim)
    val soft = rememberGraphicsLayer()
    var at by remember { mutableStateOf(Offset.Zero) }
    val strong = Settings.glass == 2
    val radius = with(LocalDensity.current) { (if (strong) 26.dp else 16.dp).toPx() }
    // Text on it stays easy to read over anything: most of it is the panel's own color.
    val own = look.mantle.copy(alpha = if (strong) 0.74f else 0.86f)
    onGloballyPositioned { at = it.positionInRoot() }.clip(shape).drawBehind {
        soft.renderEffect = BlurEffect(radius, radius, TileMode.Clamp)
        soft.record { translate(-at.x, -at.y) { drawLayer(under) } }
        drawLayer(soft)
        drawRect(own)
    }.then(rim)
}
