package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import io.github.bardiat94.lyrivo.Covers
import io.github.bardiat94.lyrivo.Deck
import kotlin.math.roundToInt

fun rtl(s: String) = s.firstOrNull { it.isLetter() }?.let { Character.getDirectionality(it) in 1..2 } == true

@Composable
fun Words(text: String, style: TextStyle, color: Color = look.text, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) =
    BasicText(text, modifier, style.copy(color = color), maxLines = lines, overflow = TextOverflow.Ellipsis)

/** One line. A long name fades out at its end; one from the right gets three dots there. */
@Composable
fun Name(text: String, style: TextStyle, color: Color = look.text, modifier: Modifier = Modifier) {
    val right = remember(text) { rtl(text) }
    if (right) return Words(text, style, color, modifier, 1)
    var long by remember(text) { mutableStateOf(false) }
    val fade = if (!long) Modifier else Modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        drawRect(Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - 28.dp.toPx(), size.width), blendMode = BlendMode.DstIn)
    }
    BasicText(text, modifier.then(fade), style.copy(color = color), { if (it.hasVisualOverflow != long) long = it.hasVisualOverflow }, TextOverflow.Clip, false, 1)
}

@Composable
fun Drawn(icon: Icon, color: Color = look.text, size: Dp = 24.dp, modifier: Modifier = Modifier) = Spacer(
    modifier.size(size).drawBehind {
        scale(this.size.width / 24f, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            icon.lines?.let { drawPath(it, color, style = Stroke(1.8f, cap = StrokeCap.Round, join = StrokeJoin.Round)) }
            icon.filled?.let { drawPath(it, color) }
        }
    },
)

/** Wider than its place by `by` on both sides: the tint of a row reaches past its picture and words. */
fun Modifier.wider(by: Dp) = layout { m, c ->
    val more = by.roundToPx()
    val p = m.measure(c.copy(minWidth = c.maxWidth + 2 * more, maxWidth = c.maxWidth + 2 * more))
    layout(c.maxWidth, p.height) { p.place(-more, 0) }
}

/** Something to press: it gives way a little, and shows a ring for a keyboard or a remote. */
@OptIn(ExperimentalFoundationApi::class)
fun Modifier.press(shape: Shape, name: String? = null, role: Role = Role.Button, deep: Boolean = true, long: (() -> Unit)? = null, click: () -> Unit) = composed {
    val touch = remember { MutableInteractionSource() }
    val down by touch.collectIsPressedAsState()
    val focused by touch.collectIsFocusedAsState()
    val tv = LocalTelevision.current
    val size by animateFloatAsState(if (down && deep) 0.95f else if (tv && focused) if (deep) 1.07f else 1.02f else 1f, spring(0.6f, 900f), label = "press")
    val warm by animateFloatAsState(if (down) 0.10f else 0f, label = "warm")
    val look = look
    zIndex(if (tv && focused) 1f else 0f).graphicsLayer { scaleX = size; scaleY = size }
        .then(if (focused) Modifier.border(if (tv) 3.dp else 2.dp, if (tv) look.text else look.accentText, shape) else Modifier)
        .clip(shape)
        .drawWithContent { drawContent(); if (warm > 0f) drawRect(look.veil(warm)) }
        .combinedClickable(touch, null, role = role, onLongClick = long, onLongClickLabel = if (long != null) "More" else null, onClickLabel = null, onClick = click)
        .then(if (name != null) Modifier.semantics { contentDescription = name } else Modifier)
}

/** A round button with an icon: always 48 points to the finger. */
@Composable
fun Round(icon: Icon, name: String, modifier: Modifier = Modifier, color: Color = look.text, back: Color = Color.Transparent, size: Dp = 48.dp, drawn: Dp = 24.dp, click: () -> Unit) =
    Box(modifier.size(size).press(CircleShape, name, click = click).background(back), Alignment.Center) { Drawn(icon, color, drawn) }

/** Play and pause: a circle at rest, a rounded square while it plays. */
@Composable
fun PlayButton(deck: Deck, size: Dp, click: () -> Unit) {
    val round by animateFloatAsState(if (deck.on) 0.32f else 0.5f, spring(0.55f, 500f), label = "play")
    val shape = RoundedCornerShape((round * 100).roundToInt())
    val look = look
    // Its ring has the color of the button itself: with the remote on it, it takes the accent.
    var there by remember { mutableStateOf(false) }
    val lit = there && LocalTelevision.current
    Box(Modifier.size(size).onFocusChanged { there = it.isFocused }.press(shape, if (deck.on) "Pause" else "Play", click = click).background(if (lit) look.fill else look.text), Alignment.Center) {
        Drawn(if (deck.on) Icons.Pause else Icons.Play, if (lit) look.ink else look.base, size * 0.42f)
    }
}

/** A button with words. */
@Composable
fun Pill(icon: Icon?, words: String, modifier: Modifier = Modifier, filled: Boolean = false, on: Boolean = false, click: () -> Unit) {
    val look = look
    val (back, ink) = if (filled) look.fill to look.ink else look.veil(0.13f) to if (on) look.accentText else look.text
    Row(
        modifier.heightIn(min = 48.dp).press(CircleShape, click = click).background(back).padding(start = if (icon == null) 20.dp else 16.dp, end = 20.dp),
        Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        icon?.let { Drawn(it, ink, 22.dp) }
        Name(words, semi(if (LocalTelevision.current) 17f else 15f), ink, Modifier.weight(1f, false))
    }
}

@Composable
fun Chip(words: String, icon: Icon? = null, click: () -> Unit) {
    val look = look
    Row(Modifier.heightIn(min = 48.dp).press(CircleShape, click = click).background(look.veil(0.09f)).padding(horizontal = 18.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        icon?.let { Drawn(it, look.sub, 20.dp) }
        Words(words, body(if (LocalTelevision.current) 17f else 15f), lines = 1)
    }
}

/** One of a few, side by side. Those in `icons` are drawn, where the words would be too many. */
@Composable
fun Choice(names: List<String>, now: Int, modifier: Modifier = Modifier, icons: Map<Int, Icon> = mapOf(), pick: (Int) -> Unit) {
    val look = look
    Row(modifier.background(look.veil(0.08f), CircleShape).padding(4.dp), Arrangement.spacedBy(2.dp)) {
        names.forEachIndexed { k, n ->
            val on = k == now
            Box(
                Modifier.weight(1f, false).heightIn(min = 40.dp).press(CircleShape, n.takeIf { k in icons }, Role.Tab) { pick(k) }.semantics { stateDescriptionOf(on) }
                    .background(if (on) look.accent.copy(alpha = 0.32f) else Color.Transparent).padding(horizontal = 14.dp),
                Alignment.Center,
            ) { icons[k]?.let { Drawn(it, if (on) look.text else look.sub, 20.dp) } ?: Words(n, semi(14f), if (on) look.text else look.sub, lines = 1) }
        }
    }
}

private fun androidx.compose.ui.semantics.SemanticsPropertyReceiver.stateDescriptionOf(on: Boolean) {
    this[androidx.compose.ui.semantics.SemanticsProperties.Selected] = on
}

/** A cover, or its empty place while it is on its way. */
@Composable
fun Cover(url: String?, size: Dp, radius: Dp, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(radius)
    val place = modifier.size(size).clip(shape)
    val look = look
    if (url == null) return Box(place.background(look.veil(0.08f)))
    val px = with(LocalDensity.current) { size.toPx().roundToInt() }
    var slot by remember(url, px) { mutableStateOf(Covers.slot(url, px)) }
    val turn = slot.turn
    LaunchedEffect(turn) { if (turn > 0) slot = Covers.slot(url, px) }
    val picture = slot.picture
    if (picture != null) Image(picture, null, place, contentScale = ContentScale.Crop) else Box(place.background(look.veil(0.08f)))
}

@Composable
fun Title(words: String, modifier: Modifier = Modifier) = Words(words, bold(), modifier = modifier.semantics { heading() }, lines = 3)

@Composable
fun Heading(words: String, more: String? = null, icon: Icon? = null, click: () -> Unit = {}) = Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(top = 14.dp), verticalAlignment = Alignment.CenterVertically) {
    Words(words, semi(19f), modifier = Modifier.weight(1f).semantics { heading() }, lines = 2)
    if (more != null) {
        Row(Modifier.heightIn(min = 48.dp).press(CircleShape, "$words, $more", click = click).padding(horizontal = 14.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
            icon?.let { Drawn(it, look.sub, 18.dp) }
            Words(more, semi(14f), look.sub, lines = 1)
        }
    }
}

/** A quiet line, for what is on its way or not there. */
@Composable
fun Note(words: String, modifier: Modifier = Modifier) = Words(words, body(), look.sub, modifier.padding(vertical = 14.dp))

/** What went wrong, and a button to try again. */
@Composable
fun Trouble(why: String, again: () -> Unit) = Column(Modifier.padding(vertical = 14.dp), Arrangement.spacedBy(12.dp)) {
    Words(why, body())
    Pill(null, "Try again", click = again)
}

/** A title and a quieter line under it. */
@Composable
fun RowScope.Two(title: String, under: String, size: Float = 15f, color: Color = look.text) = Column(Modifier.weight(1f), Arrangement.spacedBy(1.dp)) {
    Name(title, semi(size), color)
    if (under.isNotEmpty()) Name(under, body(13f), look.sub)
}

@Composable
fun Field(hint: String, text: String, icon: Icon, modifier: Modifier = Modifier, done: () -> Unit = {}, action: ImeAction = ImeAction.Search, end: @Composable () -> Unit = {}, change: (String) -> Unit) {
    val look = look
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp).background(look.veil(0.10f), CircleShape).padding(start = 18.dp, end = 4.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Drawn(icon, look.sub, 22.dp)
        Box(Modifier.weight(1f).padding(vertical = 10.dp)) {
            if (text.isEmpty()) Words(hint, body(16f), look.sub, lines = 1)
            BasicTextField(
                text, change, Modifier.fillMaxWidth().semantics { contentDescription = hint }, textStyle = body(16f).copy(color = look.text), singleLine = true,
                cursorBrush = SolidColor(look.mark), keyboardOptions = KeyboardOptions(imeAction = action), keyboardActions = KeyboardActions { done() },
            )
        }
        end()
        Spacer(Modifier.width(6.dp))
    }
}

/** 3:42, or 1:02:03. */
fun clock(s: Long) = if (s >= 3600) "%d:%02d:%02d".format(java.util.Locale.ROOT, s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(java.util.Locale.ROOT, s / 60, s % 60)

fun thousands(n: Int) = "%,d".format(java.util.Locale.US, n)

/** What stands under a playlist's name: how many songs, where YouTube says it. */
fun about(subtitle: String, read: Int?): String {
    val said = subtitle.substringAfterLast('•').trim()
    val count = Regex("([0-9,.]+) (tracks?|songs?)").matchEntire(said)?.groupValues?.get(1) ?: return subtitle
    val n = read?.let(::thousands) ?: count
    return if (n == "1") "1 song" else "$n songs"
}

/** A moment in the past, the shorter the nearer: "Today", "3 days ago", "Dec 14". */
fun day(seconds: Long, now: java.time.ZonedDateTime = java.time.ZonedDateTime.now()): String {
    val then = java.time.Instant.ofEpochSecond(seconds).atZone(now.zone)
    return when (val days = java.time.temporal.ChronoUnit.DAYS.between(then.toLocalDate(), now.toLocalDate())) {
        in Long.MIN_VALUE..0 -> "Today"
        1L -> "Yesterday"
        in 2L..6L -> "$days days ago"
        else -> then.format(java.time.format.DateTimeFormatter.ofPattern(if (then.year == now.year) "MMM d" else "MMM d, yyyy", java.util.Locale.US))
    }
}
