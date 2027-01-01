package io.github.bardiat94.lyrivo.ui

import androidx.compose.foundation.Image
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.bardiat94.lyrivo.Added
import io.github.bardiat94.lyrivo.Artist
import io.github.bardiat94.lyrivo.Ask
import io.github.bardiat94.lyrivo.Card
import io.github.bardiat94.lyrivo.From
import io.github.bardiat94.lyrivo.Mood
import io.github.bardiat94.lyrivo.Now
import io.github.bardiat94.lyrivo.Paper
import io.github.bardiat94.lyrivo.Playlist
import io.github.bardiat94.lyrivo.Songs
import io.github.bardiat94.lyrivo.Track
import io.github.bardiat94.lyrivo.browse
import io.github.bardiat94.lyrivo.drawing
import io.github.bardiat94.lyrivo.knowsAccounts
import kotlinx.coroutines.delay

@Composable
fun PageOf(page: Page, room: PaddingValues) = when (page) {
    Page.Home -> HomePage(room)
    Page.Search -> SearchPage(room)
    Page.Lists -> ListsPage(room)
    Page.New -> NewPage(room)
    Page.Concerts -> ConcertsPage(room)
    Page.Settings -> SettingsPage(room)
    Page.Themes -> ThemesPage(room)
    Page.Television -> televisionPage?.invoke(room) ?: Unit
    Page.Recent -> RecentPage(room)
    Page.Charts -> ChartsPage(room)
    is Page.List -> ListPage(page.id, room)
    is Page.Artist -> ArtistPage(page.id, room)
    is Page.Album -> AlbumPage(page.id, room)
    is Page.Mood -> MoodPage(page.id, page.name, room)
}

/** Signs in on a television from here, where that can be done. */
var televisionPage: (@Composable (PaddingValues) -> Unit)? = null

// ---- parts of pages

/** A song. A tap plays it, or opens the player if it plays already; held, it opens its menu. */
@Composable
fun SongRow(t: Track, list: String? = null, shared: Boolean = false, play: () -> Unit) {
    val ui = LocalUi.current
    val look = look
    val deck = Now.deck
    val on = deck.song?.id == t.id
    val shape = RoundedCornerShape(18.dp)
    Row(Modifier.wider(8.dp).background(if (on) look.accent.copy(alpha = 0.22f) else Color.Transparent, shape), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).heightIn(min = 64.dp).press(shape, deep = false, long = { ui.sheet = Sheet.Song(t, list) }) { if (!on) play() else if (deck.on) ui.playerOpen = true else Ask.toggle() }.padding(start = 8.dp, top = 6.dp, bottom = 6.dp),
            Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
        ) {
            Cover(t.cover, 48.dp, 10.dp)
            Column(Modifier.weight(1f)) {
                Name(t.title, semi())
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Name(t.by, body(13f), look.sub, Modifier.weight(1f, false))
                    if (shared) Who(t.added)
                }
            }
        }
        AddButton(t, true)
        Round(Icons.More, "More about ${t.title}", color = look.sub) { ui.sheet = Sheet.Song(t, list) }
    }
}

/** Who put a song into a shared playlist, and when: a small face and the day. */
@Composable
private fun Who(a: Added) = Row(Modifier.semantics { a.by?.let { contentDescription = "Added by ${it.name}" } }, Arrangement.spacedBy(5.dp), Alignment.CenterVertically) {
    a.by?.let { Face(it.name, it.picture, 16.dp) }
    a.at?.let { Words(day(it), body(12.5f), look.sub, lines = 1) }
}

@Composable
fun Face(name: String, picture: String?, size: Dp) = if (picture != null) Cover(picture, size, size / 2) else {
    Box(Modifier.size(size).background(look.accent.copy(alpha = 0.34f), CircleShape), Alignment.Center) { Words(name.take(1).uppercase(), semi(size.value * 0.44f), lines = 1) }
}

/** Cards side by side, out to the edges of the window. */
@Composable
private fun Strip(cards: List<Card>, room: PaddingValues) {
    val ui = LocalUi.current
    LazyRow(horizontalArrangement = Arrangement.spacedBy(14.dp), contentPadding = sides(room)) {
        itemsIndexed(cards, key = { k, c -> "$k ${c.id}" }) { _, c ->
            val round = c.kind == "artist"
            Column(Modifier.width(132.dp).press(RoundedCornerShape(20.dp), c.title) { ui.open(c) }.padding(bottom = 8.dp)) {
                Box(contentAlignment = Alignment.BottomEnd) {
                    Cover(c.cover, 132.dp, if (round) 66.dp else 18.dp)
                    // Its cover is that of the song the mix begins with.
                    if (c.startsMix) Box(Modifier.padding(8.dp).size(34.dp).background(look.fill, CircleShape), Alignment.Center) { Drawn(Icons.Mix, look.ink, 18.dp) }
                }
                Spacer(Modifier.size(7.dp))
                // Clear of the round corners, which would cut the first letter.
                Column(Modifier.padding(horizontal = 4.dp)) {
                    Name(c.title, semi(14.5f))
                    Name(c.subtitle, body(13f), look.sub)
                }
            }
        }
    }
}

@Composable
private fun sides(room: PaddingValues) = LocalLayoutDirection.current.let { PaddingValues(start = room.calculateStartPadding(it), end = room.calculateEndPadding(it)) }

/** A page that scrolls: its parts keep the margins, strips of cards do not. */
@Composable
fun Scroll(room: PaddingValues, state: LazyListState = rememberLazyListState(), parts: LazyListScope.(PaddingValues) -> Unit) {
    val side = sides(room)
    LazyColumn(Modifier.fillMaxSize(), state, contentPadding = PaddingValues(top = room.calculateTopPadding(), bottom = room.calculateBottomPadding())) { parts(side) }
}

fun LazyListScope.part(side: PaddingValues, key: Any? = null, what: @Composable () -> Unit) = item(key) { Box(Modifier.fillMaxWidth().padding(side)) { what() } }

/**
 * A page that scrolls under a large head, its second part. Once that is gone, a small one stays at the top: the way
 * back, the name, and Play.
 */
@Composable
private fun Headed(room: PaddingValues, name: String, under: String, cover: String?, play: ((shuffled: Boolean) -> Unit)?, parts: LazyListScope.(PaddingValues) -> Unit) {
    val ui = LocalUi.current
    val state = rememberLazyListState()
    val small by remember {
        derivedStateOf {
            val head = state.layoutInfo.visibleItemsInfo.find { it.index == 1 }
            state.firstVisibleItemIndex > 1 || state.firstVisibleItemIndex == 1 && head != null && head.offset + head.size < head.size / 3
        }
    }
    val there by animateFloatAsState(if (small) 1f else 0f, tween(180), label = "head")
    val top = room.calculateTopPadding()
    val d = LocalDensity.current
    val (from, to) = with(d) { (top + SMALL_HEAD - 4.dp).toPx() to (top + SMALL_HEAD + 10.dp).toPx() }
    Box(Modifier.fillMaxSize()) {
        // What passes under the small head is not seen through it.
        val fading = if (there == 0f) Modifier else Modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
            drawContent()
            drawRect(Color.Black.copy(alpha = 1f - there), size = Size(size.width, from), blendMode = BlendMode.DstIn)
            drawRect(Brush.verticalGradient(0f to Color.Black.copy(alpha = 1f - there), 1f to Color.Black, startY = from, endY = to), Offset(0f, from), Size(size.width, to - from), blendMode = BlendMode.DstIn)
        }
        Box(fading) { Scroll(room, state, parts) }
        if (small) Row(
            // A tap beside its buttons does not reach the songs below.
            Modifier.fillMaxWidth().graphicsLayer { alpha = there }.pointerInput(Unit) { detectTapGestures {} }.padding(sides(room)).padding(top = top).height(SMALL_HEAD),
            Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
        ) {
            Round(Icons.Back, "Back", Modifier.offset(x = (-12).dp)) { ui.back() }
            Cover(cover, 44.dp, 10.dp, Modifier.offset(x = (-12).dp))
            Two(name, under, 16f)
            if (play != null) {
                Round(Icons.Shuffle, "Shuffle") { play(true) }
                Round(Icons.Play, "Play", color = look.ink, back = look.fill) { play(false) }
            }
        }
    }
}

private val SMALL_HEAD = 60.dp

private fun LazyListScope.strip(side: PaddingValues, title: String, cards: List<Card>, room: PaddingValues) {
    if (cards.isEmpty()) return
    part(side, "head $title") { Heading(title) }
    item("strip $title") { Strip(cards, room) }
}

private fun LazyListScope.songs(side: PaddingValues, name: String, songs: List<Track>, from: From, most: Int = Int.MAX_VALUE, shared: Boolean = false) =
    items(minOf(songs.size, most), key = { "$name $it ${songs[it].id}" }, contentType = { "song" }) { k ->
        Box(Modifier.padding(side)) { SongRow(songs[k], from.id.takeIf { from.kind == "list" }, shared) { Ask.play(from, k) } }
    }

@Composable
fun Back(title: String? = null, end: (@Composable () -> Unit)? = null) {
    val ui = LocalUi.current
    Row(Modifier.offset(x = (-12).dp).padding(bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Round(Icons.Back, "Back") { ui.back() }
        title?.let { Title(it) }
        end?.let { Spacer(Modifier.weight(1f)); Box(Modifier.offset(x = 24.dp)) { it() } }
    }
}

// ---- Home

@Composable
private fun HomePage(room: PaddingValues) {
    val ui = LocalUi.current
    val home = Now.home
    val who = Now.who
    val song = Now.deck.song
    val own = Now.library.lists.filter { it.adds }.take(10)
    var around by rememberSaveable { mutableStateOf("") }
    val pick = who.state == "someone" && Now.addList == null && !Now.library.noDefault && own.isNotEmpty()
    Scroll(room) { side ->
        part(side, "top") {
            Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                val hour = remember { hour() }
                val greeting = if (hour in 5..11) "Good morning" else if (hour in 12..17) "Good afternoon" else "Good evening"
                Title(who.account?.first?.let { "$greeting, $it" } ?: greeting, Modifier.weight(1f))
                Box(Modifier.size(48.dp).press(CircleShape, "Settings and account") { ui.go(Page.Settings) }, Alignment.Center) {
                    val a = who.account
                    if (a != null) Face(a.name, a.picture, 36.dp) else Drawn(Icons.Settings, look.sub)
                }
            }
        }
        Now.update?.let { new ->
            part(side, "newer") {
                Row(Modifier.padding(bottom = 14.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { Way(Icons.Update, "Lyrivo ${new.version} is out", "What is new, and how to install it", 0.dp) { if (!browse(new.url)) ui.said = "No browser could be opened" } }
                    Round(Icons.Close, "Not now", color = look.sub) { Ask.hideUpdate() }
                }
            }
        }
        if (who.state == "nobody" || who.state == "signing_in") part(side, "welcome") { Welcome(who.state == "signing_in") }
        else Now.library.trouble?.let { why -> part(side, "trouble") { Trouble(why) { Ask.refresh() } } }
        if (pick) part(side, "pick") { FirstList(own.map { it.id to it.title }) }
        if (song != null && !ui.sounded) part(side, "go on") { GoOn(song) }
        strip(side, "Mixes for you", home.mixes, room)
        if (home.recent.isNotEmpty()) {
            part(side, "head recent") { Heading("Played recently", "All") { ui.go(Page.Recent) } }
            songs(side, "recent", home.recent, From.Recent, 5)
        }
        // One shelf at a time: all of them would hide what somebody came for.
        val shelf = home.around.find { it.title == around } ?: home.around.firstOrNull()
        if (shelf != null) {
            part(side, "head around") { Heading(if (home.around.size > 1) "Look around" else shelf.title) }
            if (home.around.size > 1) item("names around") {
                LazyRow(Modifier.padding(bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), contentPadding = sides(room)) { items(home.around, key = { it.title }) { OneOf(it.title, it.title == shelf.title) { around = it.title } } }
            }
            item("around") { androidx.compose.runtime.key(shelf.title) { Strip(shelf.cards, room) } }
        }
        if (home.shelves.isEmpty()) {
            home.trouble?.let { why -> part(side, "no home") { Trouble(why) { Ask.home() } } }
            if (home.reading) part(side, "reading") { Note("Reading what YouTube Music suggests") }
        }
        Now.concerts.home?.let { c -> part(side, "concerts") { Way(Icons.Concerts, c.title, c.next) { ui.go(Page.Concerts) } } }
        Now.charts.it?.let { c -> part(side, "charts") { Way(Icons.Charts, "Charts", "Now: ${c.country}") { ui.go(Page.Charts) } } }
    }
}

/** A line that leads to a page. */
@Composable
private fun Way(icon: Icon, title: String, under: String, above: Dp = 18.dp, click: () -> Unit) =
    Row(Modifier.fillMaxWidth().padding(top = above).heightIn(min = 64.dp).press(RoundedCornerShape(24.dp), click = click).background(look.veil(0.08f)).padding(start = 18.dp, end = 14.dp, top = 10.dp, bottom = 10.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Drawn(icon, look.accentText)
        Two(title, under)
        Drawn(Icons.Forward, look.sub, 22.dp)
    }

/** The song from last time. */
@Composable
private fun GoOn(song: Track) {
    val look = look
    val at = position(1000).longValue
    Column(Modifier.fillMaxWidth().background(look.veil(0.09f), RoundedCornerShape(28.dp)).padding(14.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(song.cover, 112.dp, 18.dp)
            Column {
                Words(song.title, bold(21f), lines = 2)
                Words(song.by, body(), look.sub, lines = 1)
                if (at >= 3000) Words("You stopped at ${clock(at / 1000)}", body(), look.sub, lines = 1)
            }
        }
        Row(Modifier.padding(top = 14.dp), Arrangement.spacedBy(10.dp)) {
            Pill(Icons.Play, if (at >= 3000) "Go on" else "Play", Modifier.weight(1f), filled = true) { Ask.toggle() }
            Pill(Icons.Mix, "Start mix", Modifier.weight(1f)) { Ask.mix(song) }
        }
    }
}

@Composable
fun ownIcon(): ImageBitmap {
    return remember { drawing("icon/256.png") }
}

/** The first start, or after somebody signed out. */
@Composable
private fun Welcome(waiting: Boolean) = Column(Modifier.fillMaxWidth().padding(vertical = 14.dp), Arrangement.spacedBy(12.dp)) {
    Image(ownIcon(), null, Modifier.size(112.dp))
    Words("Welcome to Lyrivo", bold(26f))
    Words("Sign in for your playlists, likes and mixes. ${if (knowsAccounts) "You choose an account of this phone, and Google asks for its password once." else "Google asks for your address and password once, on its own page."} Without an account you can search and look around.", body(), look.sub)
    Now.library.trouble?.let { Words(it, body()) }
    Pill(null, if (waiting) "Google's page is open" else "Sign in with Google", Modifier.fillMaxWidth(), filled = true) { Ask.signIn() }
}

/** Signed in, but Add does not know yet where to put songs. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FirstList(lists: List<Pair<String, String>>) = Column {
    Heading("Where should one tap on Add put songs?")
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { lists.forEach { (id, title) -> Chip(title, Icons.Star) { Ask.addHere(id) } } }
}

@Composable
private fun RecentPage(room: PaddingValues) {
    val songs = Now.home.recent
    val albums = Now.home.albums
    Scroll(room) { side ->
        part(side) { Back("Played recently") }
        if (albums.isNotEmpty()) {
            strip(side, "Albums", albums, room)
            part(side, "head recent") { Heading("Songs") }
        }
        songs(side, "recent", songs, From.Recent)
    }
}

@Composable
private fun ChartsPage(room: PaddingValues) {
    val ui = LocalUi.current
    val charts = Now.charts
    Scroll(room) { side ->
        part(side, "back") { Back("Charts") { charts.it?.let { Box(Modifier.padding(end = 24.dp)) { Chip(it.country, Icons.Place) { ui.sheet = Sheet.Countries } } } } }
        val c = charts.it ?: return@Scroll notHere(side, charts, "Reading the charts") { Ask.home() }
        strip(side, "Top lists", c.lists, room)
        strip(side, "Top albums", c.albums, room)
        strip(side, "Top artists", c.artists, room)
    }
}

// ---- what came out lately

@Composable
private fun NewPage(room: PaddingValues) {
    val new = Now.releases
    val nothing = new.yours.isEmpty() && new.others.isEmpty() && new.songs.isEmpty()
    Scroll(room) { side ->
        part(side, "top") { Title("New") }
        new.trouble?.let { why -> part(side, "trouble") { Trouble(if (nothing) why else "$why This is from last time.") { Ask.releases() } } }
        if (nothing) {
            if (new.trouble == null) part(side, "reading") { Note("Looking for what came out lately") }
            return@Scroll
        }
        if (new.yours.isEmpty()) part(side, "nobody") {
            Column {
                Heading("From artists you know")
                Note("Nothing now. Lyrivo knows them from the artists you follow, and from the playlists you open here.")
            }
        }
        strip(side, "From artists you know", new.yours, room)
        strip(side, "From others", new.others, room)
        if (new.songs.isNotEmpty()) {
            part(side, "head songs") { Heading("New songs for you", "Play", Icons.Play) { Ask.play(From.Releases, 0) } }
            songs(side, "new", new.songs, From.Releases)
        }
    }
}

// ---- search

val FEELINGS = listOf("Calm, no words, for studying", "80s pop", "Metal", "ویگن و آهنگ‌های قدیمی", "For a night drive", "Something to sleep to")
val MOODS = listOf("Focus", "Chill", "Commute", "Party", "Romance", "Sad", "Workout", "Jazz", "Classical", "Decades", "Hip-hop", "Folk")

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SearchPage(room: PaddingValues) {
    val ui = LocalUi.current
    val keyboard = LocalSoftwareKeyboardController.current
    var mood by rememberSaveable { mutableStateOf(false) }
    var allOwn by rememberSaveable { mutableStateOf(false) }
    val text = ui.searched
    val words = text.trim()
    val look = Now.look
    LaunchedEffect(text) {
        if (look.words != text) Ask.look(text)
        // YouTube is asked once nobody typed for a moment: a request for every letter would
        // soon look like a robot's.
        if (words.length < 2 || look.asked == words) return@LaunchedEffect
        delay(700)
        Ask.search(words)
    }
    val hearing = Now.hearing
    LaunchedEffect(hearing.number) {
        if (hearing.number <= ui.heard) return@LaunchedEffect
        ui.heard = hearing.number
        mood = false
        ui.searched = hearing.words
    }
    val found = look.found.it
    // Large letters need the whole width.
    val across = (window().width.value / (165 * LocalDensity.current.fontScale.coerceAtLeast(1f))).toInt().coerceIn(1, 6)
    Scroll(room) { side ->
        part(side, "field") {
            Field("A song, an artist, a line, or a mood", text, Icons.Search, done = { if (words.isNotEmpty()) Ask.search(words); keyboard?.hide() }, end = {
                if (text.isNotEmpty()) Round(Icons.Close, "Clear", color = Now.let { io.github.bardiat94.lyrivo.ui.look.sub }) { ui.searched = ""; mood = false }
                else EarButton { keyboard?.hide() }
            }) { ui.searched = it; mood = false; allOwn = false; if (hearing.state != "no" && hearing.state != "found") Ask.hearNoMore() }
        }
        if (hearing.state == "listening" || hearing.state == "nothing" || hearing.state == "failed") {
            part(side, "ear") { Ear(hearing) }
            return@Scroll
        }
        if (hearing.state == "found" && hearing.words == words) part(side, "heard") { HeardSong(hearing) }
        if (words.isEmpty()) {
            part(side, "feelings") { Chips("Say what you feel like", FEELINGS) { keyboard?.hide(); ui.search(it); mood = true } }
            val groups = Now.moods.it.orEmpty()
            // Without YouTube's own moods, words for the search.
            if (groups.isEmpty()) part(side, "moods") { Chips("Or pick one", MOODS) { keyboard?.hide(); ui.search("$it music"); mood = true } }
            for (g in groups) {
                part(side, "moods ${g.title}") { Heading(g.title) }
                val rows = g.all.chunked(across)
                items(rows.size, key = { "${g.title} $it" }, contentType = { "moods" }) { k ->
                    Row(Modifier.fillMaxWidth().padding(side).padding(bottom = 10.dp).height(IntrinsicSize.Min), Arrangement.spacedBy(10.dp)) {
                        rows[k].forEach { m -> MoodTile(m, Modifier.weight(1f).fillMaxHeight()) { keyboard?.hide(); ui.go(Page.Mood(m.id, m.name)) } }
                        repeat(across - rows[k].size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
            return@Scroll
        }
        found?.best?.takeIf { it.kind == "artist" && !mood }?.let { best -> part(side, "best") { Best(best) } }
        if (look.own.isNotEmpty()) {
            val few = look.own.size > 5 && !allOwn
            part(side, "head own") { Heading("In your playlists", if (few) "All ${look.own.size}" else null) { allOwn = true } }
            songs(side, "own", look.own, From.Own, if (few) 5 else Int.MAX_VALUE)
        }
        if (found == null) {
            val why = look.found.trouble
            part(side, "wait") { if (why != null) Trouble(why) { Ask.search(words) } else if (words.length > 1) Note("Searching YouTube Music") }
            return@Scroll
        }
        if (mood) strip(side, "Ready to play", found.playlists, room)
        if (found.songs.isNotEmpty()) {
            part(side, "head songs") { Heading(if (mood) "Songs like that" else "On YouTube Music", if (look.allSongs) null else "More") { Ask.moreSongs() } }
            songs(side, "found", found.songs, From.Found, if (look.allSongs) Int.MAX_VALUE else 5)
        }
        if (found.videos.isNotEmpty()) {
            part(side, "head videos") { Heading("YouTube videos", if (look.allVideos) null else "More") { Ask.moreVideos() } }
            songs(side, "videos", found.videos, From.Videos, if (look.allVideos) Int.MAX_VALUE else 5)
        }
        strip(side, "Albums", found.albums, room)
        strip(side, "Artists", found.artists, room)
        if (!mood) strip(side, "Playlists", found.playlists, room)
        if (found.songs.isEmpty() && found.videos.isEmpty() && found.playlists.isEmpty() && found.best == null) part(side, "none") { Note("YouTube Music found nothing. Try fewer words, or the name of the artist.") }
    }
}

/** Words that are searched for, each with the sign of the search. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Chips(title: String, all: List<String>, click: (String) -> Unit) = Column {
    Heading(title)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { all.forEach { Chip(it, Icons.Search) { click(it) } } }
}

/** A mood is a stack of playlists: in its own color, with two sleeves that lie on each other. */
@Composable
private fun MoodTile(m: Mood, modifier: Modifier, click: () -> Unit) {
    val look = look
    val hue = m.color.color()
    val (back, sleeve, under) = remember(look, hue) { Triple(look.tinted(hue), look.blend(hue, 0.80f), look.blend(hue, 0.50f)) }
    Row(
        modifier.heightIn(min = 64.dp).press(RoundedCornerShape(16.dp), "${m.name}, playlists", click = click).background(back).padding(start = 16.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        Words(m.name, semi(15f), modifier = Modifier.weight(1f), lines = 2)
        Spacer(Modifier.size(46.dp).drawBehind {
            val side = size.width * 0.66f
            val at = Offset((size.width - side) / 2, (size.height - side) / 2)
            val round = CornerRadius(side * 0.2f)
            rotate(14f) { drawRoundRect(under, at + Offset(side * 0.13f, 0f), Size(side, side), round) }
            rotate(-7f) {
                val front = at - Offset(side * 0.10f, 0f)
                drawRoundRect(sleeve, front, Size(side, side), round)
                // The lines of a list.
                for ((k, long) in listOf(0.56f, 0.56f, 0.34f).withIndex()) {
                    drawRoundRect(back, front + Offset(side * 0.22f, side * (0.27f + k * 0.19f)), Size(side * long, side * 0.085f), CornerRadius(side))
                }
            }
        })
    }
}

/** The playlists YouTube has for a mood. */
@Composable
private fun MoodPage(id: String, name: String, room: PaddingValues) {
    val paper = Now.mood[id]
    Scroll(room) { side ->
        part(side, "back") { Back(name) }
        val shelves = paper?.it
        if (shelves == null) notHere(side, paper, "Looking for playlists") { Ask.mood(id) }
        // Two shelves of one name would be one key twice.
        else shelves.distinctBy { it.title }.forEach { strip(side, it.title, it.cards, room) }
    }
}

/** The artist who was meant, as YouTube thinks. */
@Composable
private fun Best(c: Card) {
    val ui = LocalUi.current
    Row(Modifier.fillMaxWidth().padding(top = 14.dp).press(RoundedCornerShape(24.dp)) { ui.open(c) }.background(look.veil(0.08f)).padding(10.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Cover(c.cover, 60.dp, 30.dp)
        Two(c.title, "Artist, ${c.subtitle}", 17f)
        Drawn(Icons.Forward, look.sub, 22.dp)
    }
}

// ---- playlists

@Composable
private fun ListsPage(room: PaddingValues) {
    val ui = LocalUi.current
    val library = Now.library
    val carry = with(LocalDensity.current) { rememberCarry(room.calculateTopPadding().toPx(), room.calculateBottomPadding().toPx()) }
    val lists = carry.shown(library.lists)
    val look = look
    Scroll(room, carry.list) { side ->
        part(side, "top") {
            Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Title("Playlists", Modifier.weight(1f))
                if (Now.who.state == "someone") Round(Icons.Plus, "New playlist") { ui.sheet = Sheet.NewList }
            }
        }
        library.trouble?.let { why -> part(side, "trouble") { Trouble(why) { Ask.refresh() } } }
        when {
            Now.who.state == "nobody" -> part(side, "nobody") { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { Note("Your playlists are here once you are signed in."); Pill(null, "Sign in with Google", filled = true) { Ask.signIn() } } }
            lists.isEmpty() && library.reading -> part(side, "reading") { Note("Reading your playlists") }
            lists.isEmpty() && library.trouble == null -> part(side, "none") { Note("You have no playlists yet. Add a song to a new one with the button beside it.") }
        }
        itemsIndexed(lists, key = { _, l -> l.id }) { _, l ->
            val up = carry.held && carry.id == l.id
            // The others make room; the lifted one is where the finger is.
            val place = if (carry.id == l.id) Modifier else Modifier.animateItem(fadeInSpec = null, fadeOutSpec = null)
            Row(place.lifted(carry, l.id).padding(side).wider(8.dp).press(RoundedCornerShape(20.dp), deep = false) { ui.go(Page.List(l.id)) }.carried(carry, l) { ui.sheet = Sheet.List(l.id) }.background(if (up) look.mantle else Color.Transparent).background(if (up) look.chosen else Color.Transparent).padding(8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                Cover(l.cover, 60.dp, 14.dp)
                Two(l.title, songsOf(l), 16f)
                Mark(l)
            }
        }
    }
}

/** The star of the playlist that gets songs with one tap, or the pin of one that is kept at the top. */
@Composable
fun Mark(l: Playlist) {
    if (l.id == Now.addList?.id) Drawn(Icons.Starred, look.accentText, 22.dp) else if (l.pinned) Drawn(Icons.Pin, look.sub, 22.dp)
}

/** The large picture and name of a playlist, an album or an artist, and what can be done with it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Head(name: String, cover: String?, round: Boolean, under: @Composable () -> Unit, buttons: @Composable () -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
    val radius = if (round) 88.dp else 26.dp
    Cover(cover, 176.dp, radius, Modifier.enlarges(cover, radius, name))
    Spacer(Modifier.size(4.dp))
    Words(name, bold(if (name.length > 34) 21f else 27f).copy(textAlign = TextAlign.Center), lines = 3)
    under()
    FlowRow(Modifier.padding(vertical = 12.dp), Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), Arrangement.spacedBy(8.dp)) { buttons() }
}

@Composable
private fun ListPage(id: String, room: PaddingValues) {
    val list = Now.library.lists.find { it.id == id }
    val songs = Now.songs[id] ?: Songs(reading = true)
    val here = songs.tracks.size
    val total = songs.total ?: here
    val default = Now.addList?.id == id
    val ui = LocalUi.current
    // Who added a song is only worth its place where several people do.
    val shared = remember(songs.tracks) { songs.tracks.mapNotNull { it.added.by?.id }.distinct().size > 1 }
    val count = when {
        here == 0 && songs.reading -> "Reading the songs"
        here == 0 -> about(list?.subtitle.orEmpty(), null)
        here < total -> "${thousands(here)} of ${thousands(total)} songs so far"
        here == 1 -> "1 song"
        else -> "${thousands(here)} songs"
    }
    val play = { shuffled: Boolean -> Ask.play(From.list(id), if (shuffled) null else 0) }
    Headed(room, songs.title.ifEmpty { list?.title.orEmpty() }, count, list?.cover ?: songs.cover, play.takeIf { here > 0 }) { side ->
        part(side, "back") { Back { if (list != null) Round(Icons.More, "More") { ui.sheet = Sheet.List(id) } } }
        part(side, "head") {
            Head(songs.title.ifEmpty { list?.title.orEmpty() }, list?.cover ?: songs.cover, false, {
                list?.people?.takeIf { it.isNotEmpty() }?.let { Words(it, semi(), look.sub) }
                Words(if (default && here > 0) "$count. Add puts songs here." else count, body(), look.sub)
            }) {
                if (here > 0) {
                    Pill(Icons.Play, "Play", filled = true) { Ask.play(From.list(id), 0) }
                    Pill(Icons.Shuffle, "Shuffle") { Ask.play(From.list(id), null) }
                    Round(Icons.Mix, "Start mix", back = look.veil(0.13f)) { Ask.mixList(id) }
                    val d = Now.downloads[id]
                    if (d != null) Pill(if (d.state == "here" || d.state == "enough") Icons.Tick else Icons.Keep, when (d.state) {
                        "coming" -> "${thousands(d.here)} of ${thousands(d.all)}"
                        "here" -> "Downloaded"
                        "enough" -> "${thousands(d.here)} downloaded"
                        "wifi" -> "Waits for Wi-Fi"
                        "large" -> "Waits for you"
                        else -> "Waits"
                    }) { ui.sheet = Sheet.Download(id) }
                    else if (list != null && canDownload) Round(Icons.Keep, "Download", back = look.veil(0.13f)) { ui.download(id) }
                }
            }
        }
        songs.trouble?.let { why -> part(side, "trouble") { Trouble(if (here > 0) "$why These are the songs from last time." else why) { Ask.open(id) } } }
        songs(side, "songs", songs.tracks, From.list(id), shared = shared)
    }
}

// ---- artists and albums

val SHELVES = listOf("Albums" to "Albums", "Singles & EPs" to "Singles and EPs", "Live performances" to "Live", "Featured on" to "In these playlists", "Fans might also like" to "Similar artists")

private fun <T> LazyListScope.notHere(side: PaddingValues, paper: Paper<T>?, reading: String, again: () -> Unit) = part(side, "wait") { paper?.trouble?.let { Trouble(it, again) } ?: Note(reading) }

@Composable
private fun ArtistPage(id: String, room: PaddingValues) {
    val ui = LocalUi.current
    val paper = Now.artists[id]
    val a = paper?.it
    val someone = Now.who.state == "someone"
    val columns = columns()
    Scroll(room) { side ->
        part(side, "back") { Back() }
        if (a == null) return@Scroll notHere(side, paper, "Reading about the artist") { Ask.artist(id) }
        part(side, "head") {
            Head(a.name, a.picture, true, { Words(a.knownBy, body(), look.sub) }) {
                a.mix?.let { m -> Pill(Icons.Mix, "Artist mix", filled = true) { Ask.mixNamed(m, a.name) } }
                val all = a.allSongs?.let { Card("playlist", it, a.name) }
                if (a.songs.isNotEmpty()) {
                    Pill(Icons.Play, "Play") { all?.let { Ask.play(it) } ?: Ask.play(From.artist(id), 0) }
                    Pill(Icons.Shuffle, "Shuffle") { all?.let { Ask.play(it, true) } ?: Ask.play(From.artist(id), null) }
                }
                if (a.channel != null && someone) Pill(if (a.followed) Icons.Tick else Icons.Artist, if (a.followed) "Following" else "Follow", on = a.followed) { Ask.follow(id, !a.followed) }
            }
        }
        if (a.songs.isNotEmpty()) {
            part(side, "head songs") { Heading("Popular songs", a.allSongs?.let { "All" }) { a.allSongs?.let { ui.go(Page.List(it)) } } }
            songs(side, "popular", a.songs, From.artist(id))
        }
        Now.tours[id]?.takeIf { it.all.isNotEmpty() }?.let { t ->
            part(side, "head concerts") { Heading("Concerts") }
            tickets(side, "concerts", t, columns)
        }
        for ((theirs, ours) in SHELVES) a.shelves.find { it.title == theirs }?.let { strip(side, ours, it.cards, room) }
        if (a.about.isNotEmpty()) part(side, "about") { AboutArtist(a) }
    }
}

@Composable
private fun AboutArtist(a: Artist) = Column {
    var whole by rememberSaveable { mutableStateOf(false) }
    val long = a.about.length > 480
    Heading("About")
    val text = if (long && !whole) a.about.take(400).substringBeforeLast(' ').trimEnd(',', '.', ';') + "…" else a.about
    Words(text, body(), modifier = Modifier.padding(bottom = 8.dp))
    if (long) Pill(null, if (whole) "Less" else "Read all of it") { whole = !whole }
    if (a.fromWikipedia) Words("From Wikipedia, through YouTube. License: CC BY-SA", body(13f), look.sub, Modifier.padding(top = 10.dp))
}

@Composable
private fun AlbumPage(id: String, room: PaddingValues) {
    val ui = LocalUi.current
    val paper = Now.albums[id]
    val a = paper?.it
    val play = { shuffled: Boolean -> Ask.play(From.album(id), if (shuffled) null else 0) }
    Headed(room, a?.title.orEmpty(), a?.artists.orEmpty().joinToString(", ") { it.name }, a?.cover, play.takeIf { a?.songs.orEmpty().isNotEmpty() }) { side ->
        part(side, "back") { Back() }
        if (a == null) return@Headed notHere(side, paper, "Reading the album") { Ask.album(id) }
        part(side, "head") {
            Head(a.title, a.cover, false, {
                a.artists.firstOrNull()?.let { by -> Box(Modifier.heightIn(min = 40.dp).press(CircleShape, "Artist ${by.name}") { ui.artist(by) }.padding(horizontal = 12.dp), Alignment.Center) { Words(a.artists.joinToString(", ") { it.name }, semi(), look.accentText, lines = 1) } }
                Words(a.about + if (a.songs.size == 1) ", 1 song" else ", ${a.songs.size} songs", body(), look.sub)
            }) {
                if (a.songs.isNotEmpty()) {
                    Pill(Icons.Play, "Play", filled = true) { Ask.play(From.album(id), 0) }
                    Pill(Icons.Shuffle, "Shuffle") { Ask.play(From.album(id), null) }
                    a.list?.let { l -> Round(Icons.Mix, "Start mix", back = look.veil(0.13f)) { Ask.mixNamed("RDAMPL$l", a.title) } }
                }
            }
        }
        songs(side, "songs", a.songs, From.album(id))
    }
}
