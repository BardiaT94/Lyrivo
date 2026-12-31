package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LongState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Deck
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Track
import kotlinx.coroutines.launch

const val NO_LYRICS = "No lyrics for this one. Hum along!"

/** The large player, which is the page of the lyrics. */
@Composable
fun Player(deck: Deck, height: Int) {
    val ui = LocalUi.current
    val song = deck.song ?: return
    val scope = rememberCoroutineScope()
    val down = Modifier.draggable(
        rememberDraggableState { d -> scope.launch { ui.player.snapTo((ui.player.value - d / height).coerceIn(0f, 1f)) } },
        Orientation.Vertical,
        onDragStopped = { speed -> ui.movePlayer(if (speed > 600) false else if (speed < -600) true else ui.player.value > 0.75f, -speed / height) },
    )
    // What lies under it does not feel the finger.
    Box(Modifier.fillMaxSize().pointerInput(Unit) {}) {
        Backdrop(Modifier.fillMaxSize())
        BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 20.dp).padding(bottom = 10.dp)) {
            val close = { scope.launch { ui.movePlayer(false) }.let {} }
            val (wide, high) = maxWidth to maxHeight
            // Side by side where the window is wide and low, or simply large.
            if (wide > 600.dp) {
                val cover = minOf(high - 250.dp, wide * 0.34f)
                Row(Modifier.fillMaxSize(), Arrangement.spacedBy(36.dp)) {
                    Column(Modifier.width(maxOf(wide * 0.42f, 300.dp)).then(down)) {
                        Top(song, close, false)
                        Spacer(Modifier.weight(1f))
                        // A phone on its side has room for the buttons or for a large cover.
                        val large = high > 470.dp
                        if (large) Cover(song.cover, cover, 26.dp, Modifier.enlarges(song.cover, 26.dp, song.title, song.by))
                        Named(song, if (large) 0.dp else 48.dp)
                        Spacer(Modifier.weight(1f))
                        Controls(deck, song)
                    }
                    Column(Modifier.weight(1f)) {
                        Tabs(Modifier.align(Alignment.CenterHorizontally).padding(top = 4.dp))
                        Middle(deck, song, Modifier.weight(1f), 0.dp)
                    }
                }
            } else {
                val low = high < 620.dp
                Column(Modifier.fillMaxSize()) {
                    Column(down) {
                        Top(song, close, true)
                        val none = ui.tab == Tab.Words && Now.lyrics == null && deck.lyricsRead
                        if (!none) Named(song, if (low) 48.dp else 60.dp)
                    }
                    Middle(deck, song, Modifier.weight(1f).padding(top = 4.dp), minOf(wide, high - 380.dp))
                    Controls(deck, song)
                }
            }
        }
    }
}

@Composable
private fun Top(song: Track, close: () -> Unit, tabs: Boolean) = Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).offset(x = (-10).dp).padding(end = 0.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
    val ui = LocalUi.current
    Round(Icons.Down, "Close", click = close)
    if (tabs) Tabs(Modifier)
    Round(Icons.More, "More about this song", Modifier.offset(x = 20.dp)) { ui.sheet = Sheet.Song(song) }
}

@Composable
private fun Tabs(modifier: Modifier) {
    val ui = LocalUi.current
    Choice(listOf("Lyrics", "Up next", "Comments"), ui.tab.ordinal, modifier, if (LocalDensity.current.fontScale > 1.3f) mapOf(0 to Icons.Words, 1 to Icons.Queue, 2 to Icons.Talk) else mapOf(2 to Icons.Talk)) { ui.tab = Tab.entries[it] }
}

@Composable
private fun Named(song: Track, cover: Dp) = Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    val ui = LocalUi.current
    val look = look
    if (cover > 0.dp) Cover(song.cover, cover, 15.dp, Modifier.enlarges(song.cover, 15.dp, song.title, song.by))
    Column(Modifier.weight(1f)) {
        BasicText(song.title, Modifier.basicMarquee(iterations = 2, initialDelayMillis = 2500), semi(20f).of(song.title).copy(color = look.text), maxLines = 1)
        // Each name leads to its page.
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            song.artists.firstOrNull()?.let { a -> Box(Modifier.weight(1f, false).clip(CircleShape).press(CircleShape, "Artist ${a.name}") { ui.artist(a) }.padding(vertical = 4.dp)) { Name(song.by, body(14f), look.sub) } }
            song.album?.let { a ->
                Words("  /  ", body(14f), look.sub, lines = 1)
                Box(Modifier.weight(1f, false).press(CircleShape, "Album ${a.name}") { ui.album(a) }.padding(vertical = 4.dp)) { Name(a.name, body(14f), look.sub) }
            }
        }
    }
    val liked = Now.ratings[song.id] == "like"
    Row {
        Round(if (liked) Icons.Liked else Icons.Like, if (liked) "Liked. Take it back" else "Like", color = if (liked) look.accentText else look.sub) { Ask.rate(song, if (liked) "none" else "like") }
        if (ui.tab == Tab.Words && !Now.lyrics?.lines.isNullOrEmpty()) {
            val on = Now.translation != null
            Round(Icons.Language, "Translate the words", Modifier.padding(start = 2.dp), if (on) look.accentText else look.sub, if (on) look.chosen else androidx.compose.ui.graphics.Color.Transparent) { ui.sheet = Sheet.Language }
        }
    }
}

@Composable
private fun Middle(deck: Deck, song: Track, modifier: Modifier, cover: Dp) {
    val ui = LocalUi.current
    if (ui.tab == Tab.Next) return UpNext(modifier)
    if (ui.tab == Tab.Talk) return Comments(song, modifier)
    val lyrics = Now.lyrics?.takeIf { it.lines.isNotEmpty() }
    if (lyrics != null) return LyricsView(lyrics, modifier.fillMaxWidth(), 28f)
    Column(modifier.fillMaxWidth(), Arrangement.Center, Alignment.CenterHorizontally) {
        if (deck.lyricsRead) {
            // The cover takes their place.
            if (cover > 90.dp) Cover(song.cover, minOf(cover, 420.dp), 30.dp, Modifier.padding(top = 10.dp).enlarges(song.cover, 30.dp, song.title, song.by))
            Words(NO_LYRICS, semi(18f), modifier = Modifier.padding(top = 20.dp, bottom = 14.dp))
            Spacer(Modifier.weight(1f))
            if (cover > 0.dp) Named(song, 0.dp)
        } else {
            Note("Looking for the words")
        }
    }
}

@Composable
private fun UpNext(modifier: Modifier) {
    val next = Now.next
    if (next.isEmpty()) return Box(modifier.fillMaxWidth()) { Note("Nothing comes after this song. Start mix finds more like it.") }
    LazyColumn(modifier.fillMaxWidth()) {
        itemsIndexed(next, key = { k, t -> "$k ${t.id}" }) { k, t -> SongRow(t) { Ask.jump(k) } }
    }
}

@Composable
private fun Controls(deck: Deck, song: Track) = Column(Modifier.fillMaxWidth().widthIn(max = 560.dp)) {
    val ui = LocalUi.current
    val look = look
    var held by remember { mutableStateOf<Long?>(null) }
    val ms = position(250)
    // The words of the line under the finger.
    val lyrics = Now.lyrics?.takeIf { it.timed }
    held?.let { h ->
        val line = lyrics?.lines?.lastOrNull { it.startMs <= h }?.takeIf { it.endMs >= h }?.text
        Box(Modifier.fillMaxWidth().padding(bottom = 4.dp), Alignment.Center) {
            Box(Modifier.background(look.text, RoundedCornerShape(16.dp)).padding(horizontal = 16.dp, vertical = 7.dp)) { Words(line ?: clock(h / 1000), semi(15f), look.base, lines = 1) }
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Place(ms, held)
        VerseLine(ms, 12.dp, 48.dp, Modifier.weight(1f)) { held = it }
        Words(if (deck.lengthMs > 0) clock(deck.lengthMs / 1000) else "", body(13f), look.sub, lines = 1)
    }
    Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Round(Icons.Shuffle, if (deck.shuffled) "Shuffle is on" else "Shuffle", color = if (deck.shuffled) look.accentText else look.sub, back = if (deck.shuffled) look.chosen else androidx.compose.ui.graphics.Color.Transparent) { Ask.shuffle(!deck.shuffled) }
        Round(Icons.Previous, "Previous", size = 56.dp, drawn = 30.dp) { Ask.previous() }
        PlayButton(deck, 72.dp) { Ask.toggle() }
        Round(Icons.Next, "Next", size = 56.dp, drawn = 30.dp) { Ask.next() }
        val (words, next) = when (deck.repeat) {
            "off" -> "Repeat" to "all"
            "all" -> "Repeating all" to "one"
            else -> "Repeating this song" to "off"
        }
        Box(contentAlignment = Alignment.TopEnd) {
            val on = deck.repeat != "off"
            Round(Icons.Repeat, words, color = if (on) look.accentText else look.sub, back = if (on) look.chosen else androidx.compose.ui.graphics.Color.Transparent) { Ask.repeat(next) }
            if (deck.repeat == "one") Words("1", semi(12f), look.accentText, Modifier.padding(end = 6.dp, top = 2.dp), 1)
        }
    }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp)) {
        // With large letters the short words, rather than half of the long ones.
        val big = LocalDensity.current.fontScale > 1.15f
        Pill(Icons.Mix, if (big) "Mix" else "Start mix", Modifier.weight(1f).semantics { contentDescription = "Start mix" }, filled = true) { Ask.mix(song) }
        val list = Now.addList
        val has = list?.songs?.contains(song.id) == true
        Row(Modifier.weight(1.35f).clip(CircleShape).background(look.veil(0.13f)), verticalAlignment = Alignment.CenterVertically) {
            val ink = if (has) look.accentText else look.text
            Row(Modifier.weight(1f).heightIn(min = 48.dp).press(CircleShape, list?.let { if (has) "Take out of ${it.title}" else "Add to ${it.title}" } ?: "Add to a playlist", deep = false) { ui.add(song) }.padding(start = 15.dp, end = 2.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
                Drawn(if (has) Icons.Added else Icons.Add, ink, 22.dp)
                Name(if (list == null || big && !has) "Add" else if (has) "In ${list.title}" else "Add to ${list.title}", semi(), ink, Modifier.weight(1f))
            }
            Spacer(Modifier.size(1.dp, 26.dp).background(look.veil(0.18f)))
            Round(Icons.Down, "Another playlist", drawn = 20.dp) { ui.pick(song) }
        }
    }
}

/** It changes once a second: only then is it written again. */
@Composable
private fun Place(ms: LongState, held: Long?) {
    val s by remember(ms, held) { derivedStateOf { (held ?: ms.longValue) / 1000 } }
    Words(clock(s), body(13f), look.sub, lines = 1)
}
