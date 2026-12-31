package io.github.bardiat94.lyrivo.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.PredictiveBackHandler
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Track
import io.github.bardiat94.lyrivo.browse
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A phone and everything larger that is touched: a page, the bar over it, and the player that comes up from it. */
@Composable
fun Phone(ui: Ui) = CompositionLocalProvider(LocalUi provides ui) {
    val under = rememberGraphicsLayer()
    val deck = Now.deck
    val scope = rememberCoroutineScope()
    var height by remember { mutableIntStateOf(1) }
    var dock by remember { mutableIntStateOf(0) }
    val holder = rememberSaveableStateHolder()
    val bars = WindowInsets.systemBars.asPaddingValues()
    LaunchedEffect(deck.on) { if (deck.on) ui.sounded = true }
    LaunchedEffect(Unit) { ui.arrived() }
    LaunchedEffect(Now.downloads) { ui.answered() }
    // What was opened before the window was there is not opened again.
    val opened = remember { mutableLongStateOf(Now.opens?.number ?: 0) }
    LaunchedEffect(Now.opens?.number) {
        val o = Now.opens ?: return@LaunchedEffect
        if (o.number <= opened.longValue) return@LaunchedEffect
        opened.longValue = o.number
        if (!browse(o.url)) ui.said = "No browser could be opened"
    }
    LaunchedEffect(ui.playerOpen, deck.song == null) { ui.movePlayer(ui.playerOpen && deck.song != null) }

    val keyboard = WindowInsets.ime.asPaddingValues().calculateBottomPadding()
    val typing = keyboard > 0.dp
    PredictiveBackHandler(ui.canGoBack && !ui.playerOpen && ui.sheet == null) { way ->
        try {
            way.collect {}
            ui.back()
        } catch (_: CancellationException) {
        }
    }
    Box(Modifier.fillMaxSize().onSizeChanged { height = it.height }) {
        Box(Modifier.fillMaxSize().under(under)) {
            Backdrop(Modifier.fillMaxSize())
            // Nothing of it is seen under the open player: it need not be drawn.
            val (top, bottom) = with(LocalDensity.current) { (bars.calculateTopPadding() + 6.dp).toPx() to (bars.calculateBottomPadding() + 14.dp).toPx() }
            Box(Modifier.graphicsLayer { alpha = if (ui.player.value > 0.995f) 0f else 1f; compositingStrategy = CompositingStrategy.Offscreen }.fading(top, bottom)) {
                val side = WindowInsets.safeDrawing.asPaddingValues()
                val room = PaddingValues(
                    start = 16.dp + side.calculateLeftPadding(androidx.compose.ui.unit.LayoutDirection.Ltr),
                    end = 16.dp + side.calculateRightPadding(androidx.compose.ui.unit.LayoutDirection.Ltr),
                    top = bars.calculateTopPadding() + 12.dp,
                    bottom = if (typing) keyboard + 16.dp else with(LocalDensity.current) { dock.toDp() } + bars.calculateBottomPadding() + 32.dp,
                )
                AnimatedContent(ui.page, transitionSpec = { fadeIn(tween(210, 60)) togetherWith fadeOut(tween(90)) }, label = "page") { page ->
                    holder.SaveableStateProvider(page.toString()) { PageOf(page, room) }
                }
            }
        }
        if (!typing) {
            Box(Modifier.align(Alignment.BottomCenter).padding(bottom = bars.calculateBottomPadding()).graphicsLayer { alpha = 1f - (ui.player.value * 3).coerceIn(0f, 1f) }) {
                Dock(under, Modifier.onSizeChanged { dock = it.height }, height)
            }
        }
        if (deck.song != null && (ui.playerOpen || ui.player.value > 0f)) {
            PredictiveBackHandler(ui.playerOpen && ui.sheet == null) { way ->
                try {
                    way.collect { ui.player.snapTo(1f - it.progress * 0.25f) }
                    ui.playerOpen = false
                } catch (_: CancellationException) {
                    scope.launch { ui.movePlayer(true) }
                }
            }
            Box(Modifier.fillMaxSize().offset { IntOffset(0, ((1f - ui.player.value) * height).roundToInt()) }) { Player(deck, height) }
        }
        Sheets(under)
        LargeCover()
        News(Modifier.align(Alignment.BottomCenter).padding(bottom = bars.calculateBottomPadding() + with(LocalDensity.current) { dock.toDp() } + 22.dp))
    }
}

/** What scrolls goes out of sight before it reaches the clock, and the edge under the bar. */
private fun Modifier.fading(top: Float, bottom: Float) = drawWithContent {
    drawContent()
    drawRect(Brush.verticalGradient(0.55f to Color.Transparent, 1f to Color.Black, endY = top), size = Size(size.width, top), blendMode = BlendMode.DstIn)
    val from = size.height - bottom
    drawRect(Brush.verticalGradient(0f to Color.Black, 0.7f to Color.Transparent, startY = from, endY = size.height), Offset(0f, from), Size(size.width, bottom), blendMode = BlendMode.DstIn)
}

/** The song that is on, and the four parts of the app. */
@Composable
private fun Dock(under: GraphicsLayer, modifier: Modifier, height: Int) {
    val ui = LocalUi.current
    val deck = Now.deck
    val look = look
    val scope = rememberCoroutineScope()
    val shape = RoundedCornerShape(30.dp)
    // Up opens the player, sideways goes to another song.
    val up = Modifier.draggable(
        rememberDraggableState { d -> scope.launch { ui.player.snapTo((ui.player.value - d / height).coerceIn(0f, 1f)) } },
        Orientation.Vertical,
        onDragStarted = { ui.playerOpen = true },
        onDragStopped = { speed -> ui.movePlayer(if (speed < -600) true else if (speed > 600) false else ui.player.value > 0.25f, -speed / height) },
    )
    val low = with(LocalDensity.current) { height.toDp() } < 520.dp
    val whole = modifier.padding(horizontal = 10.dp).padding(bottom = 8.dp).widthIn(max = if (low) 860.dp else 640.dp).glass(under, shape).padding(horizontal = 6.dp)
    val line = Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 5.dp)
    // A phone on its side has no height to give away: everything is in one row.
    if (low) return Column(whole) {
        if (deck.song != null) VerseLine(position(500), 6.dp, 12.dp, line, seek = false)
        Row(verticalAlignment = Alignment.CenterVertically) {
            deck.song?.let { Box(Modifier.weight(1f).then(up)) { Mini(it, scope) } }
            Parts(Modifier.width(304.dp))
        }
    }
    Column(whole) {
        AnimatedVisibility(deck.song != null) {
            Column(up) {
                VerseLine(position(500), 6.dp, 12.dp, line, seek = false)
                deck.song?.let { Mini(it, scope) }
            }
        }
        if (deck.song != null) Spacer(Modifier.fillMaxWidth().height(1.dp).background(look.veil(0.09f)))
        Parts(Modifier.fillMaxWidth())
    }
}

/** Home, Search, New and Playlists. */
@Composable
private fun Parts(modifier: Modifier) = Row(modifier.padding(vertical = 6.dp), Arrangement.SpaceEvenly) {
    val ui = LocalUi.current
    val look = look
    for ((page, icon, name) in listOf(Triple(Page.Home, Icons.Home, "Home"), Triple(Page.Search, Icons.Search, "Search"), Triple(Page.New, Icons.New, "New"), Triple(Page.Lists, Icons.Lists, "Playlists"))) {
        val on = ui.root == page
        Column(
            Modifier.weight(1f).heightIn(min = 52.dp).press(RoundedCornerShape(20.dp), role = Role.Tab) { ui.root(page) }.semantics { selected = on },
            Arrangement.Center, Alignment.CenterHorizontally,
        ) {
            Box(Modifier.clip(CircleShape).background(if (on) look.accent.copy(alpha = 0.34f) else Color.Transparent).padding(horizontal = 18.dp, vertical = 3.dp)) {
                Drawn(icon, if (on) look.text else look.sub, 24.dp)
            }
            // Four names side by side have no room to grow to twice their size: the icons say it too.
            val d = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(d.density, minOf(d.fontScale, 1.6f))) { Words(name, semi(12.5f), if (on) look.text else look.sub, lines = 1) }
        }
    }
}

@Composable
private fun Mini(song: Track, scope: kotlinx.coroutines.CoroutineScope) {
    val ui = LocalUi.current
    val look = look
    var way by remember(song.id) { mutableStateOf(0f) }
    val far = with(LocalDensity.current) { 72.dp.toPx() }
    val sideways = Modifier.draggable(
        rememberDraggableState { way = (way + it).coerceIn(-far * 1.6f, far * 1.6f) },
        Orientation.Horizontal,
        onDragStopped = {
            if (way < -far) Ask.next() else if (way > far) Ask.previous()
            way = 0f
        },
    )
    Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 2.dp, top = 2.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).heightIn(min = 52.dp).press(RoundedCornerShape(18.dp), deep = false) { scope.launch { ui.movePlayer(true) } }.then(sideways).graphicsLayer { translationX = way; alpha = 1f - kotlin.math.abs(way) / (far * 2.4f) },
            Arrangement.spacedBy(11.dp), Alignment.CenterVertically,
        ) {
            Cover(song.cover, 46.dp, 13.dp)
            Two(song.title, song.by)
        }
        AddButton(song)
        Round(Icons.Mix, "Start mix", Modifier.padding(horizontal = 2.dp), look.ink, look.fill, 48.dp, 23.dp) { Ask.mix(song) }
        PlayButton(Now.deck, 48.dp) { Ask.toggle() }
    }
}

/** One tap puts the song into the default playlist, a second one takes it out. */
@Composable
fun AddButton(song: Track, quiet: Boolean = false) {
    val ui = LocalUi.current
    val list = Now.addList
    val has = list?.songs?.contains(song.id) == true
    val name = if (list == null) "Add to a playlist" else if (has) "Take out of ${list.title}" else "Add to ${list.title}"
    Round(if (has) Icons.Added else Icons.Add, name, color = if (has) look.accentText else if (quiet) look.sub else look.text) { ui.add(song) }
}

/** Words about what just happened, and Undo. */
@Composable
private fun News(modifier: Modifier) {
    val ui = LocalUi.current
    val said = Now.said
    val own = ui.said
    var shown by remember { mutableStateOf<Pair<String, Boolean>?>(null) }
    // What was said before the window opened is old.
    val heard = remember { mutableLongStateOf(said?.number ?: 0) }
    LaunchedEffect(said?.number) {
        if (said == null || said.number <= heard.longValue) return@LaunchedEffect
        heard.longValue = said.number
        shown = said.text to said.undo
        delay(if (said.undo) 7000 else 3500)
        shown = null
    }
    LaunchedEffect(own) {
        if (own == null) return@LaunchedEffect
        shown = own to false
        delay(2500)
        shown = null
        ui.said = null
    }
    val look = look
    var last by remember { mutableStateOf("" to false) }
    shown?.let { last = it }
    AnimatedVisibility(shown != null, modifier.padding(horizontal = 16.dp), slideInVertically { it / 2 } + fadeIn(), slideOutVertically { it / 2 } + fadeOut()) {
        Row(
            Modifier.widthIn(max = 560.dp).background(look.text, RoundedCornerShape(26.dp)).padding(start = 20.dp, end = if (last.second) 6.dp else 20.dp).heightIn(min = 52.dp).semantics { liveRegion = LiveRegionMode.Polite },
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Words(last.first, semi(14.5f), look.base, Modifier.weight(1f, false).padding(vertical = 10.dp), 3)
            if (last.second) {
                Box(Modifier.heightIn(min = 48.dp).press(CircleShape) { Ask.undo(); shown = null }.padding(4.dp), Alignment.Center) {
                    Box(Modifier.background(look.base.copy(alpha = 0.16f), CircleShape).padding(horizontal = 16.dp, vertical = 9.dp)) { Words("Undo", semi(14.5f), look.base, lines = 1) }
                }
            }
        }
    }
}
