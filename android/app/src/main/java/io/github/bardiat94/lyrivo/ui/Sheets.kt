package io.github.bardiat94.lyrivo.ui

import android.content.Intent
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Deck
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Settings
import io.github.bardiat94.lyrivo.Track
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

/** What comes up from below, over everything. A tap beside it, a pull and Back put it away. */
@Composable
fun Sheets(under: GraphicsLayer) {
    val ui = LocalUi.current
    val now = ui.sheet
    var shown by remember { mutableStateOf<Sheet?>(null) }
    val way = remember { Animatable(0f) }
    var tall by remember { mutableIntStateOf(1) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(now) {
        if (now != null) {
            shown = now
            way.animateTo(1f, spring(0.9f, 500f))
        } else {
            way.animateTo(0f, tween(170))
            shown = null
        }
    }
    val sheet = shown ?: return
    val look = look
    PredictiveBackHandler(now != null) { go ->
        try {
            go.collect { way.snapTo(1f - it.progress * 0.2f) }
            ui.sheet = null
        } catch (_: CancellationException) {
            way.animateTo(1f)
        }
    }
    val pull = Modifier.draggable(
        rememberDraggableState { d -> scope.launch { way.snapTo((way.value - d / tall).coerceIn(0f, 1f)) } },
        Orientation.Vertical,
        onDragStopped = { speed -> if (speed > 800 || way.value < 0.7f) ui.sheet = null else way.animateTo(1f) },
    )
    Box(Modifier.fillMaxSize(), Alignment.BottomCenter) {
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = way.value }.background(Color.Black.copy(alpha = 0.5f)).pointerInput(Unit) { detectTapGestures { ui.sheet = null } }.semantics { onClick("Close") { ui.sheet = null; true } })
        Column(
            Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(top = 60.dp).offset { IntOffset(0, ((1f - way.value) * tall).roundToInt()) }.onSizeChanged { tall = maxOf(it.height, 1) }
                .background(look.base, RoundedCornerShape(topStart = 32.dp, topEnd = 32.dp)).pointerInput(Unit) { detectTapGestures {} }.then(pull)
                .windowInsetsPadding(WindowInsets.navigationBars).imePadding().padding(horizontal = 14.dp).padding(bottom = 12.dp),
        ) {
            Box(Modifier.fillMaxWidth().padding(vertical = 10.dp), Alignment.Center) { Spacer(Modifier.size(36.dp, 4.dp).background(look.veil(0.4f), CircleShape)) }
            when (sheet) {
                is Sheet.Song -> SongSheet(sheet.song, sheet.list)
                is Sheet.Pick -> PickSheet(sheet.song)
                is Sheet.Details -> DetailsSheet(sheet.song)
                Sheet.Sleep -> SleepSheet()
                Sheet.Language -> LanguageSheet()
                Sheet.Keep -> KeepSheet()
                Sheet.Forget -> ForgetSheet()
                Sheet.AddList -> AddListSheet()
                Sheet.Countries -> CountriesSheet()
                Sheet.NewList -> Column { SheetTitle("New playlist"); NewList(null) }
            }
        }
    }
}

@Composable
private fun Item(icon: Icon?, words: String, what: String? = null, on: Boolean = false, click: () -> Unit) {
    val look = look
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).press(RoundedCornerShape(18.dp), deep = false, click = click).padding(horizontal = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        icon?.let { Drawn(it, look.sub) }
        Row(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
            what?.let { Words(it, body(16f), look.sub, lines = 1) }
            Name(words, body(16f), modifier = Modifier.weight(1f))
        }
        if (on) Drawn(Icons.Tick, look.accentText, 22.dp)
    }
}

@Composable
private fun SheetTitle(words: String, note: String? = null) = Column(Modifier.padding(horizontal = 12.dp).padding(bottom = 8.dp)) {
    Words(words, bold(20f))
    note?.let { Words(it, body(14f), look.sub) }
}

@Composable
private fun SongSheet(song: Track, list: String?) = Column(Modifier.verticalScroll(rememberScrollState())) {
    val ui = LocalUi.current
    val look = look
    val context = LocalContext.current
    val playing = Now.deck.song?.id == song.id
    val rating = Now.ratings[song.id]
    fun done(what: () -> Unit) {
        ui.sheet = null
        what()
    }
    Row(Modifier.padding(horizontal = 6.dp).padding(bottom = 12.dp), Arrangement.spacedBy(13.dp), Alignment.CenterVertically) {
        Cover(song.cover, 54.dp, 14.dp)
        Two(song.title, song.by, 17f)
    }
    Pill(Icons.Mix, "Start mix", Modifier.fillMaxWidth(), filled = true) { done { Ask.mix(song) } }
    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
        val share = {
            val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "https://music.youtube.com/watch?v=${song.id}")
            context.startActivity(Intent.createChooser(send, null))
        }
        val three = listOf(
            Triple(if (rating == "like") Icons.Liked else Icons.Like, "Like", rating == "like") to { Ask.rate(song, if (rating == "like") "none" else "like") },
            Triple(Icons.Dislike, "Dislike", rating == "dislike") to { Ask.rate(song, if (rating == "dislike") "none" else "dislike") },
            Triple(Icons.Share, "Share", false) to share,
        )
        for ((shown, press) in three) {
            val (icon, name, on) = shown
            Column(Modifier.weight(1f).press(RoundedCornerShape(18.dp)) { done(press) }.background(if (on) look.chosen else look.veil(0.08f)).padding(vertical = 11.dp), Arrangement.spacedBy(3.dp), Alignment.CenterHorizontally) {
                Drawn(icon, if (on) look.accentText else look.text)
                Words(name, body(14f), lines = 1)
            }
        }
    }
    if (!playing) Item(Icons.Queue, "Play after this song") { done { Ask.after(song) } }
    Item(Icons.Add, "Add to a playlist") { ui.pick(song) }
    Now.library.lists.find { it.own && it.id == list }?.let { l -> Item(Icons.TakeOut, "Take out of ${l.title}") { done { Ask.takeOut(song.id, l.id) } } }
    song.artists.take(2).forEach { a -> Item(Icons.Artist, a.name, "Artist") { ui.artist(a) } }
    song.album?.let { a -> Item(Icons.Album, a.name, "Album") { ui.album(a) } }
    if (playing) Item(Icons.Moon, stopsIn(Now.deck)?.let { "Sleep timer, stops $it" } ?: "Sleep timer") { ui.sheet = Sheet.Sleep }
    Item(Icons.Info, "Song details") { ui.sheet = Sheet.Details(song) }
}

@Composable
private fun PickSheet(song: Track) = Column {
    val ui = LocalUi.current
    val look = look
    val lists = Now.lists.filter { it.own }
    val holding = Now.holding?.takeIf { it.song == song.id }?.lists.orEmpty()
    val pinned = Now.addList?.id
    var new by remember { mutableStateOf(false) }
    SheetTitle("Add to", "The pinned list gets songs with one tap.")
    LazyColumn(Modifier.weight(1f, false)) {
        items(lists, key = { it.id }) { l ->
            val has = l.id in holding
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Row(
                    Modifier.weight(1f).heightIn(min = 56.dp).press(RoundedCornerShape(18.dp), deep = false) { if (has) Ask.takeOut(song.id, l.id) else Ask.add(song, l.id); ui.sheet = null }.padding(horizontal = 10.dp, vertical = 6.dp),
                    Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
                ) {
                    Cover(l.cover, 44.dp, 11.dp)
                    Name(l.title, body(16f), modifier = Modifier.weight(1f))
                    if (has) Drawn(Icons.Tick, look.accentText, 22.dp)
                }
                Round(Icons.Pin, if (l.id == pinned) "One tap on Add puts songs here" else "Add here with one tap from now on", color = if (l.id == pinned) look.accentText else look.sub) { if (l.id != pinned) Ask.addHere(l.id) }
            }
        }
    }
    if (new) NewList(song) else Item(Icons.Plus, "New playlist") { new = true }
}

/** The name of a new playlist, and the song that is to be its first. */
@Composable
private fun NewList(song: Track?) {
    val ui = LocalUi.current
    var name by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val make = { if (name.isNotBlank()) { Ask.newList(name.trim(), song); ui.sheet = null } }
    Field("Its name", name, Icons.Plus, Modifier.padding(top = 6.dp).focusRequester(focus), make, ImeAction.Done, { Pill(null, "Make", filled = true, click = make) }) { name = it }
}

@Composable
private fun AddListSheet() = Column {
    val ui = LocalUi.current
    val lists = Now.lists.filter { it.own }
    SheetTitle("Add list", if (lists.isEmpty()) "You have no playlist of your own yet." else "One tap on Add puts songs there.")
    LazyColumn(Modifier.weight(1f, false)) { items(lists, key = { it.id }) { l -> Item(Icons.Pin, l.title, on = l.id == Now.addList?.id) { Ask.addHere(l.id); ui.sheet = null } } }
}

/** "in 12 min", or "after this song", when the music stops by itself. */
fun stopsIn(d: Deck): String? = when {
    d.stopsAfterSong -> "after this song"
    d.stopsIn == null -> null
    d.stopsIn < 60 -> "in ${d.stopsIn} s"
    else -> "in ${(d.stopsIn + 59) / 60} min"
}

@Composable
private fun SleepSheet() = Column {
    val ui = LocalUi.current
    val deck = Now.deck
    SheetTitle("Stop the music", stopsIn(deck)?.let { "It stops $it." } ?: "It fades out and stops.")
    val all = listOf("In 15 minutes" to { Ask.sleepIn(15) }, "In 30 minutes" to { Ask.sleepIn(30) }, "In an hour" to { Ask.sleepIn(60) }, "After this song" to { Ask.sleepAfterSong() }, "Never" to { Ask.sleepNever() })
    all.forEachIndexed { k, (name, press) -> Item(null, name, on = k == 3 && deck.stopsAfterSong || k == 4 && stopsIn(deck) == null) { press(); ui.sheet = null } }
}

@Composable
private fun KeepSheet() = Column(Modifier.verticalScroll(rememberScrollState())) {
    val ui = LocalUi.current
    val room = Now.room ?: return@Column
    SheetTitle("Keep at most", "Now: ${room.used}. The songs heard longest ago go first.")
    room.choices.forEach { c -> Item(null, c.name, on = c.mb == room.mostMb) { Ask.keepSongs(c.mb); ui.sheet = null } }
}

@Composable
private fun ForgetSheet() = Column {
    val ui = LocalUi.current
    SheetTitle("Delete all songs kept here?", Now.room?.used)
    Item(Icons.Tick, "Delete them") { Ask.forgetSongs(); ui.sheet = null }
    Item(Icons.Close, "Leave them here") { ui.sheet = null }
}

@Composable
private fun LanguageSheet() {
    val ui = LocalUi.current
    val look = look
    val now = Now.translation
    // They keep their places while the sheet is open.
    val all = remember { languages() }
    LazyColumn(Modifier.fillMaxHeight(0.72f)) {
        item {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).press(RoundedCornerShape(18.dp), deep = false) { Ask.translate(null); ui.sheet = null }.background(look.chosen).padding(horizontal = 12.dp, vertical = 8.dp),
                Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
            ) {
                Drawn(Icons.Words, look.accentText)
                Column(Modifier.weight(1f)) {
                    Words("Original words", semi(16f))
                    Words(sungIn(now), body(13f))
                }
                if (now == null) Drawn(Icons.Tick, look.accentText, 22.dp)
            }
        }
        if (now != null) item {
            // With large letters the choice goes under its name.
            FlowRow(Modifier.fillMaxWidth().padding(start = 12.dp, top = 12.dp), Arrangement.SpaceBetween, Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                Words("Large text", semi(16f), lines = 1)
                Choice(listOf("Translation", "Original"), if (Settings.originalLarge) 1 else 0) { Settings.originalLarge(it == 1) }
            }
        }
        item {
            Column(Modifier.padding(horizontal = 12.dp).padding(top = 16.dp, bottom = 8.dp)) {
                Words("Translate this song to", semi(19f))
                Words("Its words go to Google Translate for that.", body(14f), look.sub)
            }
        }
        items(all, key = { it.code }) { l -> Item(null, l.name, on = l.code == now?.lang) { translate(l); ui.sheet = null } }
    }
}

@Composable
private fun CountriesSheet() = Column(Modifier.fillMaxHeight(0.8f)) {
    val ui = LocalUi.current
    val charts = Now.charts.it ?: return@Column
    var wanted by remember { mutableStateOf("") }
    // The whole world first, the others by name.
    val all = remember(charts) { charts.countries.sortedWith(compareBy({ it.code != "ZZ" }, { it.name })) }.filter { it.name.contains(wanted.trim(), true) }
    SheetTitle("Charts of")
    Field("Find a country", wanted, Icons.Search) { wanted = it }
    LazyColumn(Modifier.weight(1f).padding(top = 8.dp)) {
        items(all, key = { it.code }) { c -> Item(null, c.name, on = c.name == charts.country) { Ask.charts(c.code); ui.sheet = null } }
        if (all.isEmpty()) item { Note("YouTube has no charts for a country with this name.", Modifier.padding(horizontal = 12.dp)) }
    }
}

@Composable
private fun DetailsSheet(song: Track) = Column(Modifier.padding(horizontal = 12.dp).verticalScroll(rememberScrollState())) {
    Words(song.title, bold(20f), modifier = Modifier.padding(bottom = 10.dp))
    val added = song.added.at?.let { DateTimeFormatter.ofPattern("MMM d, yyyy, h:mm a", Locale.US).format(Instant.ofEpochSecond(it).atZone(ZoneId.systemDefault())) }
    val all = listOf("Artist" to song.by, "Album" to song.album?.name, "Length" to song.durationS?.let { clock(it.toLong()) }, "Added by" to song.added.by?.name, "Added" to added)
    for ((what, value) in all) {
        if (value.isNullOrEmpty()) continue
        Row(Modifier.fillMaxWidth().padding(vertical = 7.dp), Arrangement.spacedBy(12.dp)) {
            Words(what, body(16f), look.sub, Modifier.weight(0.32f))
            Words(value, body(16f), modifier = Modifier.weight(0.68f))
        }
    }
}
